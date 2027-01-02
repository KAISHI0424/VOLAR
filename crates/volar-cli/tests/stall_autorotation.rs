//! T3382: `volar stall --autorotation`, the roll rate that a dropped wing
//! settles at, on a rectangular wing whose polar stalls at 14 deg and is flat
//! past 30 (tests/data/dropped-wing): the table's and the JSON's numbers are
//! `volar_aero::autorotation::autorotation`'s bit for bit, worked out here
//! with the library's own calls; states without a solution and rolls without
//! an end; the lines on stderr; the refusals; the page's table. T3705: the
//! yawing moment in every roll is that of the strips' forces, summed here.
//! T3724: `Cnr` in every roll is that moment's difference between two states
//! solved with a small yaw rate to each side.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use rayon::prelude::*;
use serde_json::{Value, json};
use volar_aero::autorotation::{
    Autorotation, AutorotationSearch, autorotation, autorotation_beyond,
};
use volar_aero::decamber::StripSection;
use volar_aero::decamber::{DecamberOptions, lattice_slope, stall_sweep};
use volar_aero::polar::{SpanPolars, strip_weights};
use volar_aero::strip_sections::strip_sections;
use volar_aero::{OperatingPoint, Prepared};
use volar_cli::decambered::strip_induced_drag;
use volar_geom::mesh::{Mesh, Strip};
use volar_testdata::workspace_root;

const COLUMNS: [&str; 6] = [
    "p'b/2V_right",
    "from_right",
    "p'b/2V_left",
    "from_left",
    "Cn_right",
    "Cn_left",
];

fn wing() -> PathBuf {
    workspace_root().join("tests/data/dropped-wing")
}

/// A new folder with these files of [`wing`].
fn scratch(tag: &str, files: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-spin-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in files {
        std::fs::copy(wing().join(f), dir.join(f)).unwrap();
    }
    dir
}

fn stall(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("stall")
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// [`stall`] with `--json`: the output and stderr.
fn json_and_lines(dir: &Path, args: &[&str]) -> (Value, String) {
    let (_, text, err) = stall(dir, &[args, &["--json"]].concat());
    let v = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {err}"));
    (v, err)
}

fn json_of(dir: &Path, args: &[&str]) -> Value {
    json_and_lines(dir, args).0
}

/// A side's search, the faster rates past its own and the yawing moment in
/// each of the rolls ([`yaw_of_the_strips`]), its own first.
type Found = (AutorotationSearch, Vec<Autorotation>, Vec<f64>);

/// The yawing moment (T3705) of the flat wing in the roll `a` at the angle
/// `alpha` (radians), its strips' forces written out in the stability axes x
/// aft, y right and z up: the wing going down meets the wind from below, its
/// lift leans forward by as much, and each strip's drag goes along the wind it
/// meets. Nose right positive.
fn yaw_of_the_strips(
    (file, mesh): (&volar_io::avl::AvlFile, &Mesh),
    sections: &[Option<StripSection>],
    alpha: f64,
    a: &Autorotation,
) -> f64 {
    let header = &file.header;
    let (cl, delta) = (&a.solution.cl, &a.solution.delta);
    let induced = strip_induced_drag((file, mesh), cl, 0.0);
    let k = 2.0 * a.rate / header.bref;
    let strip = |(i, s): (usize, &Strip)| {
        assert_eq!((s.trefftz_normal_y, s.trefftz_normal_z), (0.0, 1.0));
        let section = sections[i].as_ref().unwrap();
        let sees = section.sees(cl[i], delta[i]).to_degrees();
        let cd = induced[i] + section.polar.at_alpha(sees).unwrap().cd;
        let aft = s.le.x + 0.25 * s.chord - header.xyz_ref[0];
        let (y, z) = (s.le.y - header.xyz_ref[1], s.le.z - header.xyz_ref[2]);
        let x = aft * alpha.cos() + z * alpha.sin();
        let up = z * alpha.cos() - aft * alpha.sin();
        let wind = [1.0, -k * up, k * y];
        let force = [cd * wind[0] - cl[i] * wind[2], cd * wind[1]];
        s.chord * s.width * (y * force[0] - x * force[1])
    };
    let sum: f64 = mesh.strips.iter().enumerate().map(strip).sum();
    sum / (header.sref * header.bref)
}

/// The searches at `alphas` (degrees), right and left, with the aileron at
/// `aileron` degrees, of the wing in `dir`; `None` for a state without a
/// solution.
fn library(dir: &Path, alphas: &[f64], aileron: f64) -> Vec<Option<[Found; 2]>> {
    let case = volar_io::case::load(&dir.join("wing.avl")).unwrap();
    let file = &case.avl;
    let mesh = Mesh::from_avl(file, dir, false).unwrap();
    let csv = std::fs::read_to_string(dir.join("polar.csv")).unwrap();
    let polars = SpanPolars {
        tables: vec![volar_io::polar::read_polar_csv(&csv).unwrap()],
        sections: vec![vec![Some(0); 2]],
        karman_tsien: false,
        wave_drag: None,
        sweep_cos: None,
    };
    let re = vec![1e6; mesh.strips.len()];
    let weights = strip_weights(file).unwrap();
    let slopes: Vec<f64> = (0..mesh.strips.len())
        .map(|j| lattice_slope(&mesh, j))
        .collect();
    let sections = strip_sections(&polars, &weights, &re, 0.0, &slopes)
        .unwrap()
        .sections;
    let xyz = file.header.xyz_ref;
    let base = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: volar_geom::Vec3::ZERO,
        delcon: vec![aileron],
        mach: 0.0,
        xyz_ref: xyz,
        cdref: 0.0,
    };
    let prep = Prepared::new(file, &mesh, 0.0, xyz, xyz).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let radians: Vec<f64> = alphas.iter().map(|a| a.to_radians()).collect();
    let options = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let sweep = stall_sweep(&prep, &mesh, &camber, &base, &radians, &sections, options);
    let search = |p: &volar_aero::decamber::StallPoint| {
        let solution = p.solution.as_ref().ok()?;
        let at = OperatingPoint {
            alpha: p.alpha,
            ..base.clone()
        };
        let model = (file, &mesh);
        Some([true, false].map(|right| {
            let first = autorotation(
                &prep, model, &camber, &at, &sections, solution, options, right,
            );
            // T3511: and every one past it.
            let next = |a: &Autorotation| {
                autorotation_beyond(&prep, model, &camber, &at, &sections, a, options, right).found
            };
            let faster = std::iter::successors(first.found.as_ref().and_then(next), next);
            let faster: Vec<Autorotation> = faster.collect();
            let all = first.found.iter().chain(&faster);
            let yaw = all.map(|a| yaw_of_the_strips(model, &sections, p.alpha, a));
            let yaw = yaw.collect();
            (first, faster, yaw)
        }))
    };
    sweep.points.par_iter().map(search).collect()
}

/// The cells of `columns` in every row, by the header's names.
fn cells<'a>(csv: &'a str, columns: &[&str]) -> Vec<Vec<&'a str>> {
    let mut lines = csv.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let at = |c: &&str| header.iter().position(|h| h == c).unwrap();
    let at: Vec<usize> = columns.iter().map(at).collect();
    lines
        .map(|l| {
            let row: Vec<&str> = l.splitn(header.len(), ',').collect();
            at.iter().map(|&i| row[i]).collect()
        })
        .collect()
}

/// What the summary says of the yawing moment `into` the fastest roll (T3721).
fn nose(into: f64) -> String {
    let way = if into > 0.0 { "towards" } else { "away from" };
    let size = into.abs();
    assert!(size > 1e-3);
    format!(" (its yawing moment, {size:.4}, turns the nose {way} that wing)")
}

/// Takes the yawing moments out of a side's search in the JSON: its own roll's
/// and the faster ones'.
fn without_yaw(side: &mut Value) -> Vec<f64> {
    let take = |v: &mut Value| {
        let v = v.as_object_mut().unwrap();
        // T3724's, checked in the_yaw_damping_is_the_differences.
        assert!(v.remove("Cnr").is_some());
        v.remove("Cn").unwrap()
    };
    let own = take(side);
    let faster = side["faster"].as_array_mut().unwrap().iter_mut();
    let more = faster.map(take);
    let more: Vec<f64> = more.map(|x| x.as_f64().unwrap()).collect();
    assert_eq!(own.is_null(), side["rate"].is_null());
    own.as_f64().into_iter().chain(more).collect()
}

/// Every number of the table and the JSON is the function's, for both sides,
/// with the aileron up, down and at zero.
#[test]
fn the_rates_are_the_functions() {
    let case = volar_io::case::load(&wing().join("wing.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &wing(), false).unwrap();
    let [mut settled, mut none, mut jumps, mut faster] = [0; 4];
    for aileron in ["0", "3", "-3"] {
        // At 22 deg, reached in steps of a degree, the moment jumps.
        let alphas = match aileron {
            "0" => (14..=28).map(f64::from).collect(),
            _ => vec![0.0, 8.0, 14.0, 17.0, 20.0, 23.0, 25.0, 28.0, 40.0],
        };
        let list: Vec<String> = alphas.iter().map(f64::to_string).collect();
        let list = list.join(",");
        let control = format!("--control=aileron={aileron}");
        let args = ["wing.avl", "--alpha", &list, &control, "--autorotation"];
        let (code, csv, err) = stall(&wing(), &args);
        assert_eq!(code, Some(0), "{err}");
        let (v, lines) = json_and_lines(&wing(), &args);
        assert_eq!(lines, err);
        let want = library(&wing(), &alphas, aileron.parse().unwrap());
        let mut fastest = (0.0, 0.0, 0.0);
        for (k, row) in cells(&csv, &COLUMNS).iter().enumerate() {
            let sides = want[k].as_ref().unwrap();
            let got = &v["points"][k]["autorotation"];
            assert_eq!(got.as_object().unwrap().len(), 2);
            for (i, side) in ["right", "left"].iter().enumerate() {
                let (s, more, yaw) = &sides[i];
                let one = |a: &Autorotation| {
                    let moment = a.moment + 0.0;
                    json!({"rate": a.rate, "from": a.from, "moment": moment, "Clp": a.damping})
                };
                faster += more.len();
                let found = s.found.as_ref();
                let rate = found.map(|a| a.rate);
                let what = format!("aileron {aileron}, {} deg, {side}", alphas[k]);
                let cell = |j: usize| row[2 * i + j].parse::<f64>().ok();
                assert_eq!([cell(0), cell(1)], [rate, s.driven_from], "{what}");
                let empty = row[2 * i].is_empty();
                assert!(empty == rate.is_none() && row[2 * i + 1] != "-0", "{what}");
                // T4023: with the strip's surface and place.
                let message = s.stopped.as_ref().map(|e| {
                    e.with_strips(&|j| {
                        let y = mesh.strips[j].le.y;
                        let side = if y < 0.0 { " (YDUP)" } else { "" };
                        format!("strip {} (Wing{side}, y {y:.4})", j + 1)
                    })
                });
                let want = json!({
                    "rate": rate,
                    "from": s.driven_from,
                    "moment": found.map(|a| a.moment + 0.0),
                    "Clp": found.and_then(|a| a.damping),
                    "faster": more.iter().map(one).collect::<Vec<_>>(),
                    "to": s.to,
                    "message": message,
                });
                let mut rest = got[*side].clone();
                let printed = without_yaw(&mut rest);
                assert_eq!(rest, want, "{what}");
                // T3705: the strips' forces written out.
                assert_eq!(printed.len(), yaw.len(), "{what}");
                for (got, want) in printed.iter().zip(yaw) {
                    assert!((got - want).abs() <= 1e-14, "{what}: {got} {want}");
                }
                let cell = row[4 + i].parse::<f64>().ok();
                assert_eq!(cell, printed.first().copied(), "{what}");
                assert_eq!(row[4 + i].is_empty(), cell.is_none(), "{what}");
                if let Some(a) = found {
                    settled += 1;
                    jumps += usize::from(a.damping.is_none());
                    assert_eq!(a.rate > 0.0, i == 0, "{what}");
                    if a.rate.abs() > fastest.0 {
                        fastest = (a.rate.abs(), alphas[k], yaw[0] * a.rate.signum());
                    }
                } else {
                    none += 1;
                }
            }
        }
        // T3417: the least angle from which on every row has a rate.
        let calm = (0..alphas.len())
            .filter(|&k| {
                want[k]
                    .as_ref()
                    .is_none_or(|s| s.iter().all(|s| s.0.found.is_none()))
            })
            .map(|k| alphas[k])
            .fold(f64::MIN, f64::max);
        // The aileron alone rolls the wing at any angle.
        let from = alphas.iter().copied().find(|a| *a > calm);
        let least = if aileron == "0" {
            14.0..=20.0
        } else {
            0.0..=0.0
        };
        assert!(from.is_some());
        assert_eq!(v["autorotation_from"], json!(from));
        let on = from.map_or(String::new(), |a| {
            assert!(least.contains(&a), "{a}");
            format!(", and at every angle given from alpha {a:.4} deg on")
        });
        let line = format!(
            "volar stall: a dropped wing keeps rolling at a p'b/2V of up to {:.4}, at alpha \
             {:.4} deg{}{on}\n",
            fastest.0,
            fastest.1,
            nose(fastest.2),
        );
        assert!(err.ends_with(&line), "{line}{err}");
    }
    assert!(
        settled >= 20 && none >= 10 && jumps >= 1 && faster >= 10,
        "{settled} {none} {jumps} {faster}"
    );
}

/// T3724: `Cnr` in every steady roll, slow and fast, is the central difference
/// of the yawing moment between two states at the same roll rate with a small
/// yaw rate to each side, each solved again: a strip in a faster wind holds its
/// circulation to its polar times that speed, its induced drag goes with the
/// circulation and its profile drag with the square of the speed. Null where
/// there is no roll.
#[test]
fn the_yaw_damping_is_the_differences() {
    let alphas: Vec<f64> = (0..9).map(|k| f64::from(12 + 2 * k)).collect();
    let args = ["wing.avl", "--alpha", "12:28:9", "--autorotation"];
    let v = json_of(&wing(), &args);
    let found = library(&wing(), &alphas, 0.0);
    let case = volar_io::case::load(&wing().join("wing.avl")).unwrap();
    let file = &case.avl;
    let mesh = Mesh::from_avl(file, &wing(), false).unwrap();
    let csv = std::fs::read_to_string(wing().join("polar.csv")).unwrap();
    let polars = SpanPolars {
        tables: vec![volar_io::polar::read_polar_csv(&csv).unwrap()],
        sections: vec![vec![Some(0); 2]],
        karman_tsien: false,
        wave_drag: None,
        sweep_cos: None,
    };
    let weights = strip_weights(file).unwrap();
    let re = vec![1e6; mesh.strips.len()];
    let slopes: Vec<f64> = (0..mesh.strips.len())
        .map(|j| lattice_slope(&mesh, j))
        .collect();
    let sections = strip_sections(&polars, &weights, &re, 0.0, &slopes)
        .unwrap()
        .sections;
    let (xyz, bref) = (file.header.xyz_ref, file.header.bref);
    let prep = Prepared::new(file, &mesh, 0.0, xyz, xyz).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let tight = DecamberOptions {
        tolerance: 1e-13,
        ..DecamberOptions::default()
    };
    // The yawing moment, written out for a flat wing in the stability axes x
    // aft, y right and z up, at the roll rate `p` and the yaw rate `r`.
    let yaw = |alpha: f64, start: &[f64], p: f64, r: f64| -> f64 {
        let (sa, ca) = alpha.sin_cos();
        let (p, r) = (2.0 * p / bref, 2.0 * r / bref);
        let place = |s: &Strip| {
            let aft = s.le.x + 0.25 * s.chord - xyz[0];
            let (y, z) = (s.le.y - xyz[1], s.le.z - xyz[2]);
            [aft * ca + z * sa, y, z * ca - aft * sa]
        };
        // The wind that each strip meets, and its speed along the flight. With
        // the nose going right the left wing goes ahead.
        let wind = |[x, y, z]: [f64; 3]| [1.0 - r * y, r * x - p * z, p * y];
        let u: Vec<f64> = mesh.strips.iter().map(|s| 1.0 - r * place(s)[1]).collect();
        let point = OperatingPoint {
            alpha,
            beta: 0.0,
            wrot: volar_geom::Vec3::new(-p * ca + r * sa, 0.0, -p * sa - r * ca),
            delcon: vec![0.0],
            mach: 0.0,
            xyz_ref: xyz,
            cdref: 0.0,
        };
        let at_speed = |(s, u): (&Option<StripSection>, &f64)| {
            let s = s.as_ref()?;
            let (mut polar, mut curve) = (s.polar.clone(), s.curve);
            polar.cl.iter_mut().for_each(|cl| *cl *= u);
            curve.slope *= u;
            Some(StripSection::with_curve(polar, curve).unwrap())
        };
        let own: Vec<_> = sections.iter().zip(&u).map(at_speed).collect();
        let cl0 = prep.strip_cl0(&mesh, &point, &[]);
        let s = camber.matrix(&mesh, volar_aero::vinfab(alpha, 0.0).v, point.wrot);
        let d = volar_aero::decamber::decamber(&cl0, &s, &own, start, tight).unwrap();
        let profile = volar_cli::decambered::strip_drag(&own, &weights, &d);
        let induced = strip_induced_drag((file, &mesh), &d.cl, 0.0);
        let strip = |(i, s): (usize, &Strip)| {
            let at = place(s);
            let [wx, wy, wz] = wind(at);
            let cd = profile[i].unwrap() * u[i] + induced[i] / u[i];
            // The lift at a right angle to the wind and to the span.
            let force = [cd * wx - d.cl[i] * wz, cd * wy];
            s.chord * s.width * (at[1] * force[0] - at[0] * force[1])
        };
        let sum: f64 = mesh.strips.iter().enumerate().map(strip).sum();
        sum / (file.header.sref * bref)
    };
    let mut checked = 0;
    for (k, sides) in found.iter().enumerate() {
        let alpha = alphas[k].to_radians();
        for (side, name) in sides.as_ref().unwrap().iter().zip(["right", "left"]) {
            let got = &v["points"][k]["autorotation"][name];
            let what = format!("{} deg, {name}", alphas[k]);
            if side.0.found.is_none() {
                assert!(got["Cnr"].is_null(), "{what}");
            }
            let faster = got["faster"].as_array().unwrap();
            let all = side.0.found.iter().chain(&side.1);
            for (a, got) in all.zip(std::iter::once(got).chain(faster)) {
                let at = |r: f64| yaw(alpha, &a.solution.delta, a.rate, r);
                assert!(
                    (at(0.0) - got["Cn"].as_f64().unwrap()).abs() < 1e-10,
                    "{what}"
                );
                let h = 1e-5;
                let want = (at(h) - at(-h)) / (2.0 * h);
                let cnr = got["Cnr"].as_f64().unwrap();
                assert!(
                    (cnr - want).abs() <= 1e-6 * want.abs(),
                    "{what}: {cnr} {want}"
                );
                // The yaw damps itself in every roll of this wing.
                assert!(cnr < 0.0, "{what}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 20);
    // docs/stall.md's estimate at 18 deg.
    let of = |k: usize| {
        let right = &v["points"][k]["autorotation"]["right"];
        ["Cn", "Cnr"].map(|key| right[key].as_f64().unwrap())
    };
    let ([cn, cnr], [fast, slope]) = (of(3), of(7));
    let line = format!(
        "At 18 deg `Cn` is {cn:.4} and `Cnr` {cnr:.4}, so a r'b/2V of {:.2}, the nose to the left",
        -cn / cnr
    );
    let page = volar_testdata::doc_text("docs/stall.md");
    assert!(page.contains(&line), "{line}");
    let line = format!("such as the {:.2} at 26 deg", -fast / slope);
    assert!(page.contains(&line), "{line}");
}

/// The other columns are those without the option, `--damping`'s come first,
/// and without it neither the table nor the JSON has a trace of it.
#[test]
fn the_other_columns_stay() {
    let args = ["wing.avl", "--alpha", "0,20", "--damping"];
    let (_, plain, _) = stall(&wing(), &args);
    let (_, csv, _) = stall(&wing(), &[&args[..], &["--autorotation"]].concat());
    let start = "alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,Clp,Cl_d(aileron),Cnp,Cn_d(aileron),Clr,Cnr,";
    let header = format!("{start}{},message", COLUMNS.join(","));
    assert_eq!(csv.lines().next(), Some(&*header));
    for (with, without) in csv.lines().zip(plain.lines()) {
        let with: Vec<&str> = with.split(',').collect();
        assert_eq!([&with[..13], &with[19..]].concat().join(","), without);
    }
    let v = json_of(&wing(), &[&args[..], &["--autorotation"]].concat());
    let mut bare = v.clone();
    let from = bare.as_object_mut().unwrap().remove("autorotation_from");
    assert_eq!(from, Some(json!(20.0)));
    for p in bare["points"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("autorotation").unwrap();
    }
    assert_eq!(bare, json_of(&wing(), &args));
}

/// Below stall every roll dies out: empty cells, null, and a line. A state
/// without a solution has empty cells and one null. A polar that ends too
/// early leaves the rate out but not the one the roll starts at, and a warning
/// says where the search ended.
#[test]
fn the_empty_cells() {
    let args = ["wing.avl", "--alpha", "0,8", "--autorotation"];
    let (code, csv, err) = stall(&wing(), &args);
    assert_eq!(code, Some(0));
    assert_eq!(cells(&csv, &COLUMNS), [[""; 6]; 2]);
    let line = "volar stall: a dropped wing's roll dies out at the angles given\n";
    assert!(
        err.ends_with(line) && !err.contains("no steady roll"),
        "{err}"
    );
    let v = json_of(&wing(), &args);
    let left = &v["points"][1]["autorotation"]["left"];
    assert_eq!((&left["rate"], &left["from"]), (&Value::Null, &Value::Null));
    assert_eq!(v.get("autorotation_from"), Some(&Value::Null));

    let dir = scratch("spin", &["wing.avl", "wing.run", "wing.polars"]);
    // The polar's rows to 30 deg only.
    let csv = std::fs::read_to_string(wing().join("polar.csv")).unwrap();
    let kept: Vec<&str> = csv.lines().filter(|l| !l.contains(",0,60,")).collect();
    assert_eq!(kept.len() + 1, csv.lines().count());
    std::fs::write(dir.join("polar.csv"), kept.join("\n") + "\n").unwrap();
    let args = ["wing.avl", "--alpha", "22,60,22", "--autorotation"];
    let (code, csv, err) = stall(&dir, &args);
    assert_eq!(code, Some(1));
    let rows = cells(&csv, &COLUMNS);
    assert_eq!(rows[1], [""; 6], "{csv}");
    assert_eq!(
        [rows[0][0], rows[0][1], rows[2][2]],
        ["", "0.06", ""],
        "{csv}"
    );
    let v = json_of(&dir, &args);
    let points = &v["points"];
    assert_eq!(points[1]["autorotation"], Value::Null);
    let right = &points[0]["autorotation"]["right"];
    assert!(right["rate"].is_null() && right["Clp"].is_null() && right["moment"].is_null());
    assert_eq!(right["from"], json!(0.06));
    let (to, why) = (
        right["to"].as_f64().unwrap(),
        right["message"].as_str().unwrap(),
    );
    assert!(
        to > 0.06 && why.contains("outside its polar's range"),
        "{why}"
    );
    let note = format!(
        "volar stall: warning: no steady roll found at alpha 22 deg and at 1 more angle, where \
         the roll still drives itself at the search's end: past p'b/2V {to:.2}, {why}\n"
    );
    assert!(err.contains(&note), "{note}{err}");
    let line = "volar stall: a dropped wing drives its roll on, but no rate where it settles was \
                found\nvolar stall: no solution at alpha 60: strip 1 (Wing, y 0.0171): effective \
                alpha 37.5068 deg is outside its polar's range -40 to 30 deg\nvolar stall: 1 of 3 states did not solve; for angles past a \
                polar's end see https://github.com/KAISHI0424/VOLAR/blob/main/docs/stall.md\
                #past-the-end-of-the-polars\n";
    assert!(err.ends_with(line), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3417: the angle from which on every state has a rate, whatever the order of
/// the angles: a state without a rate, or without a solution, moves it past
/// its own, and with none after it there is no such angle.
#[test]
fn the_angle_from_which_every_state_rolls() {
    let of = |alphas: &str| {
        let args = ["wing.avl", "--alpha", alphas, "--autorotation"];
        let (v, err) = json_and_lines(&wing(), &args);
        let said = err
            .lines()
            .find_map(|l| l.split_once(", and at every angle given from alpha "))
            .map(|(_, a)| a.strip_suffix(" deg on").unwrap().parse::<f64>().unwrap());
        assert_eq!(v["autorotation_from"].as_f64(), said, "{alphas}");
        said
    };
    assert_eq!(of("0,8,20,25,28"), Some(20.0));
    assert_eq!(of("28,25,8,0"), Some(25.0));
    // From the first one on, and twice at one angle.
    assert_eq!(of("25"), Some(25.0));
    assert_eq!(of("0,25,28,25"), Some(25.0));
    // The last angle has none: 88 degrees are past the search's reach.
    assert_eq!(of("0,8"), None);
    let args = ["wing.avl", "--alpha", "0,25,88", "--autorotation"];
    let (last, err) = json_and_lines(&wing(), &args);
    let end = &last["points"][2]["autorotation"];
    let rate = |side: &str| end[side]["rate"].is_number();
    assert!(!rate("right") && !rate("left"), "{end}");
    assert_eq!(last["autorotation_from"], Value::Null);
    assert!(err.contains("keeps rolling") && !err.contains("every angle"));
}

/// T3424: a wing with the polar turned upside down has the numbers of the other
/// one with their signs turned: its least lift, the angle it is at and the one
/// from which on down it rolls. A sweep that ends at its least lift, or that
/// stays above it, says nothing of it.
/// T3561: a table over deflections has each one's least lift and the refined
/// one, those of the sweep solved alone, and no cell of them where there is none;
/// without such a row, or without `--refine`, not their columns.
fn the_least_lifts_of_a_table(dir: &Path) {
    let table = |controls: &str, more: &[&str]| {
        let given = ["wing.avl", "--alpha=0,-12,-16,-20", controls];
        let args = [&given[..], more].concat();
        let (_, csv, _) = stall(dir, &args);
        let rows: Vec<Vec<String>> = csv
            .lines()
            .map(|l| l.split(',').map(str::to_string).collect())
            .collect();
        (rows, json_of(dir, &args))
    };
    let (rows, all) = table("--control=aileron=0,3,8", &["--refine"]);
    let own = [
        "CLmin",
        "alpha_CLmin",
        "refined_least",
        "alpha_refined_least",
    ];
    assert_eq!(rows[0][5..9], own);
    let mut with = 0;
    for (row, deg) in rows[1..].iter().zip(["0", "3", "8"]) {
        let alone = table(&format!("--control=aileron={deg}"), &["--refine"]).1;
        let of = &all["deflections"][with_index(deg)];
        for (key, cells) in [("CLmin", &row[5..7]), ("refined_least", &row[7..9])] {
            assert_eq!(of.get(key), alone.get(key), "{deg} {key}");
            let want = alone.get(key).map(|v| {
                let text = |k: &str| v[k].as_f64().unwrap().to_string();
                [text("CL"), text("alpha")]
            });
            assert_eq!(cells, want.unwrap_or_default(), "{deg} {key}");
        }
        with += usize::from(alone.get("CLmin").is_some());
    }
    assert!((1..3).contains(&with), "{with}");
    let (coarse, _) = table("--control=aileron=0,8", &[]);
    assert_eq!(coarse[0][3..5], own[..2]);
    assert!(!coarse[0].iter().any(|name| name.contains("refined")));
    let (none, _) = table("--control=aileron=8,9", &["--refine"]);
    assert_eq!(none[0][3..6], ["refined", "alpha_refined", "alpha_stall"]);
}

/// The place of the aileron's deflection `deg` in the table.
fn with_index(deg: &str) -> usize {
    ["0", "3", "8"].iter().position(|d| *d == deg).unwrap()
}

/// Writes the wing's polar turned upside down into `dir`.
fn upside_down_polar(dir: &Path) {
    let csv = std::fs::read_to_string(wing().join("polar.csv")).unwrap();
    let (head, rows) = csv.split_once('\n').unwrap();
    let turned = |row: &str| {
        let mut cells: Vec<String> = row.split(',').map(str::to_string).collect();
        for cell in &mut cells[2..4] {
            *cell = (-cell.parse::<f64>().unwrap()).to_string();
        }
        cells.join(",") + "\n"
    };
    let rows: String = rows.lines().rev().map(turned).collect();
    std::fs::write(dir.join("polar.csv"), format!("{head}\n{rows}")).unwrap();
}

/// T3712: with `--damping` too the wing turned upside down has the numbers of the
/// other one: the angles from which a roll drives itself and the ailerons roll the
/// other way, in the JSON and in words, in both orders of the angles. The
/// upright wing's answer has nothing of the other side, nor has one below stall.
#[test]
fn the_rolls_turn_round_upside_down() {
    let dir = scratch("reversed-down", &["wing.avl", "wing.run", "wing.polars"]);
    upside_down_polar(&dir);
    let sweep = |dir: &Path, alphas: &str| {
        let alphas = format!("--alpha={alphas}");
        let (v, said) = json_and_lines(dir, &["wing.avl", &alphas, "--damping"]);
        let about = |l: &&str| l.contains("drives itself") || l.contains("rolls the other way");
        let said: Vec<String> = said.lines().filter(about).map(str::to_string).collect();
        (v, said)
    };
    let none = json!({"Clp": null, "Cl_d": {}});
    for (above, below) in [
        ("0:28:15", "0:-28:15"),
        ("28:0:15", "-28:0:15"),
        ("28:-10:20", "-28:10:20"),
    ] {
        let ((up, said_up), (down, said)) = (sweep(&wing(), above), sweep(&dir, below));
        assert_eq!(up.get("roll_reversals_down"), None);
        assert_eq!(down["roll_reversals"], none);
        let (there, here) = (&up["roll_reversals"], &down["roll_reversals_down"]);
        // From the points' own numbers, from 0 deg down.
        let alpha = |p: &Value| p["alpha"].as_f64().unwrap();
        let mut points = down["points"].as_array().unwrap().clone();
        points.retain(|p| alpha(p) <= 0.0);
        points.sort_by(|p, q| alpha(q).total_cmp(&alpha(p)));
        let turned = |sign: f64, name: &str| {
            let roll = |p: &Value| p["Cl_d"][name].as_f64().unwrap();
            let other = |p: &Value| match name {
                "Clp" => p["Clp"].as_f64().unwrap() > 0.0,
                _ => roll(p) * roll(&points[0]) < 0.0,
            };
            let from = points.iter().position(other).unwrap();
            let except = points[from..].iter().filter(|p| !other(p)).count();
            json!({"alpha": sign * alpha(&points[from]), "except": except})
        };
        for (sign, got) in [(-1.0, there), (1.0, here)] {
            let want =
                json!({"Clp": turned(sign, "Clp"), "Cl_d": {"aileron": turned(sign, "aileron")}});
            assert_eq!(*got, want, "{below}");
        }
        assert!(there["Clp"]["alpha"].as_f64().unwrap() > 10.0, "{there}");
        assert_eq!((said_up.len(), said.len()), (2, 2));
        for (up, down) in said_up.iter().zip(&said) {
            let want = up.replace("from alpha ", "from alpha -");
            let want = want.replace(" deg on", " deg on down");
            assert_eq!(*down, want.replace(" larger ", " lower "));
        }
    }
    let (v, words) = sweep(&dir, "0:-10:6");
    assert_eq!((v.get("roll_reversals_down"), words), (None, vec![]));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_wing_that_stalls_upside_down() {
    let dir = scratch("upside-down", &["wing.avl", "wing.run", "wing.polars"]);
    upside_down_polar(&dir);

    let sweep = |dir: &Path, alphas: &str| {
        let alphas = format!("--alpha={alphas}");
        json_and_lines(dir, &["wing.avl", &alphas, "--autorotation"])
    };
    let near = |a: &Value, b: &Value| {
        let (a, b) = (a.as_f64().unwrap(), -b.as_f64().unwrap());
        assert!((a - b).abs() <= 1e-12, "{a} {b}");
    };
    let ((up, said_up), (down, said)) = (sweep(&wing(), "0:28:15"), sweep(&dir, "0:-28:15"));
    near(&down["CLmin"]["CL"], &up["CLmax"]["CL"]);
    assert_eq!(down["CLmin"]["alpha"], json!(-16.0));
    assert_eq!(up["CLmax"]["alpha"], json!(16.0));
    assert_eq!(down["autorotation_down_from"], json!(-18.0));
    assert_eq!(up["autorotation_from"], json!(18.0));
    assert_eq!(down["autorotation_from"], Value::Null);
    let points = |v: &Value| v["points"].as_array().unwrap().clone();
    let mut rolls = 0;
    for (down, up) in points(&down).iter().zip(&points(&up)) {
        near(&down["CL"], &up["CL"]);
        // What drops the right wing upside down drops the left one here.
        let rate = |v: &Value, side: &str| v["autorotation"][side]["rate"].clone();
        for (side, other) in [("right", "left"), ("left", "right")] {
            assert_eq!(rate(down, side).is_null(), rate(up, other).is_null());
            if !rate(down, side).is_null() {
                near(&rate(down, side), &rate(up, other));
                // T3705: the mirror image yaws the same way.
                let yaw = |v: &Value| v["autorotation"][side]["Cn"].clone();
                near(&yaw(down), &yaw(up));
                rolls += 1;
            }
        }
    }
    assert_eq!(rolls, 12);
    let cl = up["CLmax"]["CL"].as_f64().unwrap();
    let line = format!(
        "\nvolar stall: the wing stalls upside down: least CL -{cl:.5} at alpha -16.0000 deg\n\
         volar stall: no strip passes its polar's largest lift at the angles given\n"
    );
    assert!(said.contains(&line), "{line}{said}");
    // T3552: the same strips stall, and the stall starts where it does there.
    for (down, up) in points(&down).iter().zip(&points(&up)) {
        assert_eq!(down["stalled_down"], up["stalled"]);
        assert_eq!(down["stalled"], json!([]));
        assert!(up.get("stalled_down").is_none());
    }
    let (start, other) = (&down["onset_down"], &up["onset"]);
    near(&start["alpha"], &other["alpha"]);
    near(&start["below"], &other["below"]);
    assert_eq!(start["at"], other["at"]);
    assert_eq!(
        (&start["message"], &down["onset"]),
        (&Value::Null, &Value::Null)
    );
    assert!(up.get("onset_down").is_none());
    let (at, strip) = (other["alpha"].as_f64().unwrap(), &other["at"]);
    let line = format!(
        "\nvolar stall: a stall upside down starts at alpha -{at:.4} deg, on strip {} (Wing, y \
         {:.4})\n",
        strip["strip"],
        strip["y"].as_f64().unwrap()
    );
    assert!(said.contains(&line), "{line}{said}");
    // T3721: away from the wing that falls, as upright.
    let nose = nose(-0.0508);
    assert!(said_up.contains(&nose), "{said_up}");
    let line = format!(
        ", at alpha -28.0000 deg{nose}, and at every angle given from alpha -18.0000 deg down\n"
    );
    assert!(said.ends_with(&line), "{said}");
    let traces = |v: &Value, said: &str| {
        [
            v.get("CLmin").is_some(),
            v.get("autorotation_down_from").is_some(),
            said.contains("upside down"),
            said.contains("deg down"),
        ]
    };
    assert_eq!(traces(&up, &said_up), [false; 4]);

    // T3560: between the angles the least lift is the largest one of the upright wing.
    let refined = |dir: &Path, alphas: &str| {
        let alphas = format!("--alpha={alphas}");
        json_and_lines(dir, &["wing.avl", &alphas, "--refine"])
    };
    let ((up, _), (down, said)) = (refined(&wing(), "0:28:15"), refined(&dir, "0:-28:15"));
    let (most, least) = (&up["refined"], &down["refined_least"]);
    for key in ["CL", "alpha", "from", "to"] {
        near(&least[key], &most[key]);
    }
    assert_eq!(
        (&most["of"], &least["of"]),
        (&json!("CLmax"), &json!("CLmin"))
    );
    assert!(least.get("from_stalled").is_none() && most.get("from_stalled").is_none());
    let (cl, coarse) = (&least["CL"].as_f64().unwrap(), down["CLmin"]["CL"].as_f64());
    assert!(*cl < coarse.unwrap() - 1e-4, "{least} {coarse:?}");
    let of = |key: &str| least[key].as_f64().unwrap();
    let line = format!(
        "\nvolar stall: in steps of 0.05 deg from alpha {:.4} to {:.4} deg the least CL is \
         {cl:.5} at {:.4} deg\n",
        of("from"),
        of("to"),
        of("alpha")
    );
    assert!(said.contains(&line), "{line}{said}");
    // Nothing of it where the least lift is the last, or the wing stalls upright only.
    assert!(up.get("refined_least").is_none());
    assert_eq!(down["refined"]["alpha"], json!(0.0));
    assert!(refined(&dir, "8:-16:4").0.get("refined_least").is_none());
    // Stalled from its first angle on: the line says so.
    let (late, said) = refined(&dir, "-15.8,-16.65,-16.8");
    assert_eq!(late["refined_least"]["from_stalled"], json!(true));
    let hint = "(strips are stalled at the first of these already: give larger angles too)\n";
    assert!(said.contains(hint), "{said}");

    the_least_lifts_of_a_table(&dir);

    // Either way round, and with both stalls in one sweep.
    let (v, _) = sweep(&dir, "-28,-20,-16,0,8");
    assert_eq!(traces(&v, ""), [true, true, false, false]);
    assert_eq!(v["CLmin"]["alpha"], json!(-16.0));
    assert_eq!(v["autorotation_down_from"], json!(-20.0));
    // The least lift at the end, and lift that is the same all the way.
    let from = "stalled upside down from the first state on, alpha -20.0000 deg, most on strip ";
    for (alphas, says) in [
        ("8:-16:4", "starts at alpha -15."),
        ("0", ""),
        ("-20", from),
    ] {
        let (v, said) = sweep(&dir, alphas);
        let (some, onset) = (!says.is_empty(), v.get("onset_down").is_some());
        assert_eq!(traces(&v, &said), [false, false, some, false], "{alphas}");
        assert_eq!((onset, said.contains(says)), (some, true), "{said}");
    }
    // Every angle rolls: `autorotation_from` tells of them all.
    let (v, said) = sweep(&dir, "-20,-26");
    assert_eq!(v["autorotation_from"], json!(-26.0));
    assert_eq!(traces(&v, &said), [false, false, true, false]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Half an airplane and a table over several deflections are refused.
#[test]
fn the_refusals() {
    let args = [
        "wing.avl",
        "--alpha=20",
        "--control=aileron=0,1",
        "--autorotation",
    ];
    let (code, out, err) = stall(&wing(), &args);
    let want = "volar stall: --autorotation needs one deflection of aileron: the table over 2 has \
                no column for it, but --json does\n";
    assert_eq!((code, &*out, &*err), (Some(1), "", want));

    let dir = scratch("half", &["wing.run", "wing.polars", "polar.csv"]);
    let text = std::fs::read_to_string(wing().join("wing.avl")).unwrap();
    let half = text
        .replace("\n0 0 0.0\n", "\n1 0 0.0\n")
        .replace("YDUPLICATE\n0.0\n", "");
    assert_eq!(half.len() + 15, text.len());
    std::fs::write(dir.join("wing.avl"), half).unwrap();
    let (code, out, err) = stall(&dir, &["wing.avl", "--alpha=20", "--autorotation", "-q"]);
    let want = "volar stall: run case 1 of wing.avl: autorotation needs both halves of the \
                airplane, and the file has one and its image (iYsym 1)\n";
    assert_eq!((code, &*out, &*err), (Some(1), "", want));
    // T4001: said once for several deflections or places too.
    for several in ["--control=aileron=0,1", "--cg=0.2,0.3"] {
        let args = ["wing.avl", "--alpha=20", "--autorotation", "-q", "--json"];
        let (code, out, err) = stall(&dir, &[&args[..], &[several]].concat());
        assert_eq!((code, &*out, &*err), (Some(1), "", want), "{several}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4001: with `--json` several deflections of a control, or places of the
/// center of gravity, each have the roll damping and the steady rolls of their
/// own answer, and its lines and its warning on stderr.
#[test]
fn the_rolls_of_each_deflection_and_place() {
    let base = ["wing.avl", "--alpha=0,18,22", "--damping", "--autorotation"];
    for (list, rows, values, one, at) in [
        (
            "--control=aileron=0,2",
            "deflections",
            ["0", "2"],
            "--control=aileron=",
            ("aileron ", " deg"),
        ),
        (
            "--cg=0.2,0.4",
            "places",
            ["0.2", "0.4"],
            "--cg=",
            ("X_cg ", ""),
        ),
    ] {
        let (all, lines) = json_and_lines(&wing(), &[&base[..], &[list]].concat());
        let all = all[rows].as_array().unwrap();
        assert_eq!(all.len(), 2);
        for (row, value) in all.iter().zip(values) {
            let alone = format!("{one}{value}");
            let (own, said) = json_and_lines(&wing(), &[&base[..], &[&alone]].concat());
            for key in ["points", "roll_reversals", "autorotation_from", "CLmax"] {
                assert!(!own[key].is_null(), "{alone} {key}");
                assert_eq!(row[key], own[key], "{alone} {key}");
            }
            let left = row["points"][1]["autorotation"]["left"]["rate"].as_f64();
            assert!(left.unwrap() < -0.05, "{left:?}");
            // Every line about a roll, with the deflection or the place before it.
            let rolls = |l: &&str| l.contains("roll");
            let mut count = 0;
            for line in said.lines().filter(rolls) {
                let line = line.strip_prefix("volar stall: ").unwrap();
                let line = line.strip_prefix("warning: ").unwrap_or(line);
                let want = format!("{}{value}{}: {line}", at.0, at.1);
                let whole = format!("volar stall: warning: {line}");
                assert!(
                    lines.contains(&want) || lines.contains(&whole),
                    "{want}\n{lines}"
                );
                count += 1;
            }
            assert!(count >= 1, "{said}");
        }
    }
}

/// The wing of [`wing`] in a new folder, whose polar has a flat plate's drag
/// past the lift's peak at 14 deg: the section's force stands at a right angle
/// to its chord, `cl tan(alpha)` behind the lift (T3705).
fn plate_wing(tag: &str) -> PathBuf {
    let dir = scratch(tag, &["wing.avl", "wing.run", "wing.polars"]);
    let csv = std::fs::read_to_string(wing().join("polar.csv")).unwrap();
    let row = |l: &str| {
        let mut c: Vec<String> = l.split(',').map(str::to_string).collect();
        if let (Ok(alpha), Ok(cl)) = (c[2].parse::<f64>(), c[3].parse::<f64>())
            && alpha.abs() > 14.0
        {
            c[4] = (0.01 + cl * alpha.to_radians().tan()).to_string();
        }
        c.join(",") + "\n"
    };
    std::fs::write(
        dir.join("polar.csv"),
        csv.lines().map(row).collect::<String>(),
    )
    .unwrap();
    dir
}

/// T3705: the drag of the dropped wing's strips turns the nose towards it,
/// their lift, which leans forward, away; the rates are the lift's alone.
/// Mirrored for the left wing.
#[test]
fn the_yaw_in_a_steady_roll() {
    let alphas: Vec<f64> = (16..=28).step_by(2).map(f64::from).collect();
    let list: Vec<String> = alphas.iter().map(f64::to_string).collect();
    let dir = plate_wing("yaw");
    let args = ["wing.avl", "--alpha", &list.join(","), "--autorotation"];
    let (drag, lines) = json_and_lines(&dir, &args);
    let (plain, plain_lines) = json_and_lines(&wing(), &args);
    // T3721: the summary's fastest roll, at 28 deg.
    let on = ", and at every angle given from alpha 18.0000 deg on\n";
    for (v, lines, into) in [(&drag, &lines, 1.0), (&plain, &plain_lines, -1.0)] {
        let yaw = v["points"][6]["autorotation"]["right"]["Cn"]
            .as_f64()
            .unwrap();
        assert!(yaw * into > 0.0);
        assert!(
            lines.ends_with(&format!("28.0000 deg{}{on}", nose(yaw))),
            "{lines}"
        );
    }
    let want = library(&dir, &alphas, 0.0);
    let mut seen = 0;
    for (k, want) in want.iter().enumerate() {
        let of = |v: &Value, side: &str| {
            let mut side = v["points"][k]["autorotation"][side].clone();
            let yaw = without_yaw(&mut side);
            (side, yaw)
        };
        let (right, left) = (of(&drag, "right"), of(&drag, "left"));
        let bare = of(&plain, "right");
        assert_eq!(right.0, bare.0);
        let wanted = &want.as_ref().unwrap()[0].2;
        assert_eq!(right.1.len(), wanted.len());
        assert_eq!(right.1.len(), left.1.len());
        for (i, yaw) in right.1.iter().enumerate() {
            assert!((yaw - wanted[i]).abs() <= 1e-14, "{} {}", yaw, wanted[i]);
            assert!((yaw + left.1[i]).abs() <= 1e-12, "{} {}", yaw, left.1[i]);
            assert!(*yaw > 0.0 && bare.1[i] < 0.0, "{} {}", yaw, bare.1[i]);
            seen += 1;
        }
    }
    assert!(seen >= 9, "{seen}");

    // T3722: docs/cli-recipes.md's angles, where some slow rolls turn it away.
    let (_, csv, _) = stall(&dir, &["wing.avl", "--alpha", "0:28:57", "--autorotation"]);
    let rolls = cells(&csv, &["p'b/2V_right", "Cn_right"]);
    let rolls = rolls.iter().filter(|r| !r[0].is_empty());
    let rolls: Vec<[f64; 2]> = rolls
        .map(|r| [0, 1].map(|i| r[i].parse().unwrap()))
        .collect();
    let (fast, slow): (Vec<[f64; 2]>, Vec<_>) = rolls.iter().partition(|r| r[0] > 0.15);
    assert!(
        fast.len() >= 8 && fast.iter().all(|r| r[1] > 0.0),
        "{fast:?}"
    );
    let away = slow.iter().filter(|r| r[1] < 0.0);
    assert!((1..slow.len()).contains(&away.clone().count()));
    assert!(away.clone().all(|r| r[1] > -0.004));
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    assert!(page.contains("every roll faster than a p'b/2V of 0.15 has a positive\n"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The page's table is the command's.
#[test]
fn the_page() {
    let args = ["wing.avl", "--alpha", "12:28:9", "--autorotation"];
    let v = json_of(&wing(), &args);
    // T3705: the same wing with a plate's drag past the polar's peak.
    let dir = plate_wing("page");
    let plate = json_of(&dir, &args);
    std::fs::remove_dir_all(&dir).unwrap();
    let points = |v: &Value| v["points"].as_array().unwrap().clone();
    let mut table = String::new();
    for (p, plate) in points(&v).iter().zip(points(&plate)) {
        let right = &p["autorotation"]["right"];
        let plate = &plate["autorotation"]["right"];
        assert_eq!(right["rate"], plate["rate"]);
        let yaw = |side: &Value| {
            let x = side["Cn"].as_f64();
            x.map_or("none".to_string(), |x| format!("{x:.4}"))
        };
        let cell = |key: &str| {
            let x = right[key].as_f64();
            x.map_or("none".to_string(), |x| format!("{x:.2}"))
        };
        let (alpha, rate) = (p["alpha"].as_f64().unwrap(), cell("rate"));
        table += &format!(
            "| {alpha:.0} | {rate} | {} | {} | {} |\n",
            cell("from"),
            yaw(right),
            yaw(plate)
        );
    }
    let page = volar_testdata::doc_text("docs/stall.md");
    assert!(page.contains(&table), "{table}");
    // T3511: every faster one is named, and there are no others.
    let mut pushes = Vec::new();
    for p in v["points"].as_array().unwrap() {
        for a in p["autorotation"]["right"]["faster"].as_array().unwrap() {
            let [alpha, from, rate] = [&p["alpha"], &a["from"], &a["rate"]];
            let [alpha, from, rate] = [alpha, from, rate].map(|x| x.as_f64().unwrap());
            pushes.push(format!("{alpha:.0} {from:.2} {rate:.2}"));
        }
    }
    assert_eq!(
        pushes,
        [
            "18 0.07 0.09",
            "20 0.10 0.13",
            "20 0.14 0.19",
            "24 0.09 0.28"
        ]
    );
    let said = "a push past 0.07 at 18 deg makes the wing settle at 0.09, one past 0.10 at \
                20 deg at 0.13 and one past 0.14 there at 0.19, and one past 0.09 at 24 deg \
                at 0.28.";
    assert!(page.contains(said));
    assert!(page.contains("quasi-steady"));
}
