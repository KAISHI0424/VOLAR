//! T3726: `volar stall --induced-drag`, the induced drag of the decambered
//! strips' lift, `CDind`: on a flat wing the wake's downwash summed here over
//! the strips' horseshoes, below stall and past it; with polars of the
//! lattice's own lift the solve's `CDff`; the other columns unchanged; both
//! halves of a wing with `iYsym`; and the table with a row per
//! deflection.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_aero::side_flaps::read_side_file_with_flaps;
use volar_aero::{OperatingPoint, Prepared};
use volar_cli::stall_table::{StallWanted, stall_table};
use volar_geom::mesh::{Mesh, Strip};
use volar_testdata::workspace_root;

fn volar(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

fn json_of(dir: &Path, args: &[&str]) -> Value {
    let (_, out, err) = volar(dir, &[args, &["--json"]].concat());
    serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {err}"))
}

fn wing() -> PathBuf {
    workspace_root().join("tests/data/dropped-wing")
}

fn new_folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-stall-induced-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// test.avl with its run case, without a mass so that the best glide has no
/// speed (T3981), and a polar of the lattice's own lift, in a new folder.
fn line_model(tag: &str) -> PathBuf {
    let dir = new_folder(tag);
    let runs = workspace_root().join("reference/avl-3.52/runs");
    let polars = workspace_root().join("tests/data/polars");
    std::fs::copy(runs.join("test.avl"), dir.join("test.avl")).unwrap();
    std::fs::copy(runs.join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let run = std::fs::read_to_string(polars.join("test.run")).unwrap();
    let mass = " mass      =   1.00000     Munit";
    assert_eq!(run.matches(mass).count(), 1);
    std::fs::write(dir.join("test.run"), run.replace(mass, " mass      =   0")).unwrap();
    std::fs::copy(polars.join("stall.polars"), dir.join("test.polars")).unwrap();
    let rows = (-30..=30).map(|a| {
        let cl = 2.0 * std::f64::consts::PI * f64::from(a).to_radians();
        format!("1e6,0,{a},{cl},0.01,0\n")
    });
    let csv = "re,mach,alpha,cl,cd,cm\n".to_string() + &rows.collect::<String>();
    std::fs::write(dir.join("stall.csv"), csv).unwrap();
    dir
}

/// Every state of the flat wing: each strip's lift is a horseshoe whose legs
/// run far behind, and half the downwash there of all of them turns its lift
/// back.
#[test]
fn the_wakes_downwash_of_a_flat_wing() {
    let dir = wing();
    let case = volar_io::case::load(&dir.join("wing.avl")).unwrap();
    let file = &case.avl;
    let mesh = Mesh::from_avl(file, &dir, false).unwrap();
    let xyz = file.header.xyz_ref;
    let point = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: volar_geom::Vec3::ZERO,
        delcon: vec![0.0],
        mach: 0.0,
        xyz_ref: xyz,
        cdref: 0.0,
    };
    let prep = Prepared::new(file, &mesh, 0.0, xyz, xyz).unwrap();
    let text = std::fs::read_to_string(dir.join("wing.polars")).unwrap();
    let (span, flaps) = read_side_file_with_flaps(&text, file, &dir).unwrap();
    let alphas: Vec<f64> = (0..10).map(|k| -8.0 + 4.0 * f64::from(k)).collect();
    let radians: Vec<f64> = alphas.iter().map(|a| a.to_radians()).collect();
    let re = vec![1e6; mesh.strips.len()];
    let wanted = StallWanted {
        induced: true,
        ..StallWanted::default()
    };
    let table = stall_table(
        &prep,
        (file, &mesh),
        (&span, &flaps),
        &re,
        &point,
        &radians,
        wanted,
    )
    .unwrap();
    let args = ["stall", "wing.avl", "--alpha=-8:28:10", "--induced-drag"];
    let v = json_of(&dir, &args);
    let printed = v["points"].as_array().unwrap();
    assert_eq!(printed.len(), alphas.len());
    let given = table.cdind.as_ref().unwrap();
    let mut past = 0;
    for (k, p) in table.sweep.points.iter().enumerate() {
        let of = &p.solution.as_ref().unwrap().cl;
        let turned = |s: &Strip, cl: f64| {
            let down = |(o, cl): (&Strip, &f64)| {
                let (left, right) = (o.le_left.y, o.le_right.y);
                let strength = 0.5 * cl * o.chord / (2.0 * std::f64::consts::PI);
                // A pair of legs pushes the air between them down.
                strength * (1.0 / (s.le.y - left) + 1.0 / (right - s.le.y))
            };
            let down: f64 = mesh.strips.iter().zip(of).map(down).sum();
            0.5 * cl * down * s.chord * s.width
        };
        let strips = mesh.strips.iter().zip(of);
        let want = strips.map(|(s, cl)| turned(s, *cl)).sum::<f64>() / file.header.sref;
        let got = given[k].unwrap();
        let alpha = alphas[k];
        assert!((got - want).abs() <= 1e-13, "{alpha}: {got} {want}");
        assert_eq!(printed[k]["CDind"].as_f64(), Some(got), "{alpha}");
        past += usize::from(!table.stalled(k).unwrap().is_empty());
    }
    assert!(past >= 3, "{past}");
}

/// A polar with the lattice's own lift leaves the strips' as the solve has it.
#[test]
fn without_stall_it_is_the_solves() {
    let dir = line_model("line");
    let v = json_of(
        &dir,
        &[
            "stall",
            "test.avl",
            "--alpha",
            "0,1,2",
            "--induced-drag",
            "--control=elevator=0",
        ],
    );
    for p in v["points"].as_array().unwrap() {
        let alpha = p["alpha"].to_string();
        let args = [
            "solve",
            "test.avl",
            "--alpha",
            &alpha,
            "--control",
            "elevator=0",
        ];
        let solved = &json_of(&dir, &args)["cases"][0]["totals"];
        let (got, want) = (
            p["CDind"].as_f64().unwrap(),
            solved["CDff"].as_f64().unwrap(),
        );
        let (cl, own) = (p["CL"].as_f64().unwrap(), solved["CLff"].as_f64().unwrap());
        // The lattice's lift goes with sin(alpha) and the polar's with alpha.
        assert!((cl / own - 1.0).abs() < 0.02, "{cl} {own}");
        let (got, want) = (got / (cl * cl), want / (own * own));
        assert!((got / want - 1.0).abs() < 0.01, "{alpha}: {got} {want}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The column stands after the trim's and before the damping's; without the
/// option nothing has it, and the rest is the same.
#[test]
fn the_other_columns_stay() {
    let dir = wing();
    let args = ["stall", "wing.avl", "--alpha", "0,20,88", "--damping"];
    let (code, plain, _) = volar(&dir, &args);
    let (same, csv, _) = volar(&dir, &[&args[..], &["--induced-drag"]].concat());
    assert_eq!((code, same), (Some(1), Some(1)));
    let head: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    let at = head.iter().position(|h| *h == "CDind").unwrap();
    assert_eq!((head[at - 1], head[at + 1]), ("on_branch", "Clp"));
    let mut cells = Vec::new();
    for (with, without) in csv.lines().zip(plain.lines()).skip(1) {
        let mut row: Vec<&str> = with.split(',').collect();
        cells.push(row.remove(at));
        assert_eq!(row.join(","), without);
    }
    let v = json_of(&dir, &[&args[..], &["--induced-drag"]].concat());
    let points = v["points"].as_array().unwrap();
    for (cell, p) in cells.iter().zip(points) {
        assert_eq!(cell.parse::<f64>().ok(), p["CDind"].as_f64());
        assert_eq!(cell.is_empty(), p["CDind"].is_null());
    }
    assert_eq!(cells.iter().filter(|c| c.is_empty()).count(), 1);
    let mut bare = v.clone();
    bare.as_object_mut().unwrap().remove("best_glide").unwrap();
    for p in bare["points"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("CDind").unwrap();
    }
    assert_eq!(bare, json_of(&dir, &args));
}

/// Half a wing with its image has the whole one's drag, stalled or not.
#[test]
fn half_a_wing() {
    let dir = new_folder("half");
    for f in ["wing.avl", "wing.run", "wing.polars", "polar.csv"] {
        std::fs::copy(wing().join(f), dir.join(f)).unwrap();
    }
    let whole = std::fs::read_to_string(dir.join("wing.avl")).unwrap();
    let half = whole
        .replacen("\n0 0 0.0\n", "\n1 0 0.0\n", 1)
        .replace("YDUPLICATE\n0.0\n", "");
    std::fs::write(dir.join("half.avl"), half).unwrap();
    std::fs::copy(dir.join("wing.run"), dir.join("half.run")).unwrap();
    std::fs::copy(dir.join("wing.polars"), dir.join("half.polars")).unwrap();
    let of = |name: &str| {
        let args = ["stall", name, "--alpha", "0:28:8", "--induced-drag"];
        let v = json_of(&dir, &args);
        let points = v["points"].as_array().unwrap().iter();
        points
            .map(|p| p["CDind"].as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    let (half, whole) = (of("half.avl"), of("wing.avl"));
    assert_eq!((half.len(), whole[0]), (8, 0.0));
    for (half, whole) in half.iter().zip(&whole) {
        assert!((half - whole).abs() <= 1e-10, "{half} {whole}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3734: the best glide is the largest `CL / (CDvis + CDind)` of the angles,
/// in the JSON and as a line, which says so where a better one may lie beyond
/// the angles; nothing without the option.
#[test]
fn the_best_glide() {
    let dir = line_model("glide");
    let polar = workspace_root().join("tests/data/polars/stall.csv");
    std::fs::copy(polar, dir.join("stall.csv")).unwrap();
    let run = |alphas: &str, more: &[&str]| {
        let alphas = format!("--alpha={alphas}");
        let args = [&["stall", "test.avl", &alphas][..], more].concat();
        let (_, _, err) = volar(&dir, &args);
        let lines = err.lines().filter(|l| l.contains("glide"));
        let lines: Vec<String> = lines.map(str::to_string).collect();
        (json_of(&dir, &args), lines)
    };
    let level = &["--control", "elevator=0", "--induced-drag"][..];
    for (alphas, end, words) in [
        ("-6:20:27", Value::Null, ""),
        ("20:-6:27", Value::Null, ""),
        (
            "0:20:11",
            json!("least"),
            ", at the least angle given: it may be better below it",
        ),
        (
            "-6:-3:4",
            json!("largest"),
            ", at the largest angle given: it may be better past it",
        ),
        (
            "4",
            json!("only"),
            ", at the only angle given: it may be better at another",
        ),
    ] {
        let (v, lines) = run(alphas, level);
        let ratio = |p: &Value| {
            let [cl, cdvis, cdind] = ["CL", "CDvis", "CDind"].map(|n| p[n].as_f64().unwrap());
            cl / (cdvis + cdind)
        };
        let points = v["points"].as_array().unwrap();
        let most = points.iter().map(ratio).fold(f64::NEG_INFINITY, f64::max);
        let at = points.iter().find(|p| ratio(p) == most).unwrap();
        let want = json!({"CL/CD": most, "alpha": at["alpha"], "at_end": end});
        assert_eq!(v["best_glide"], want, "{alphas}");
        let alpha = at["alpha"].as_f64().unwrap();
        let line =
            format!("volar stall: best glide CL/CD {most:.2} at alpha {alpha:.4} deg{words}");
        assert_eq!(lines, [line], "{alphas}");
    }

    // docs/stall.md has the first one.
    let page = volar_testdata::doc_text("docs/stall.md");
    let command = "volar stall test.avl --alpha=-6:20:27 --control elevator=0 --induced-drag";
    let (_, lines) = run("-6:20:27", level);
    let line = lines[0].strip_prefix("volar stall: ").unwrap();
    assert!(
        page.contains(&format!("`{command}` says `{line}`")),
        "{line}"
    );

    // With the moment held, that curve's glide and the control's deflection there.
    let (v, lines) = run("-6:12:10", &["--cm-zero=elevator", "--induced-drag"]);
    let best = &v["best_glide"];
    let points = v["points"].as_array().unwrap();
    let at = points.iter().find(|p| p["alpha"] == best["alpha"]).unwrap();
    let deg = at["trim"].as_f64().unwrap();
    assert!(
        lines[0].contains(&format!(" deg, held by elevator {deg:.4} deg")),
        "{lines:?}"
    );

    // No angle lifts, a state without a solution, and no option.
    let (v, lines) = run("-20:-14:3", level);
    assert!(v["points"][0]["CL"].as_f64().unwrap() < 0.0);
    assert_eq!((&v["best_glide"], lines), (&Value::Null, vec![]));
    let (v, lines) = run("-6:20:27", &["--control", "elevator=0"]);
    assert_eq!((v.get("best_glide"), lines), (None, vec![]));
    let v = json_of(
        &wing(),
        &["stall", "wing.avl", "--alpha", "10,88", "--induced-drag"],
    );
    assert!(v["points"][1]["CL"].is_null());
    assert_eq!(v["best_glide"]["at_end"], json!("least"));
    assert_eq!(v["best_glide"]["no_solution"], json!("above"));
    // Noise is no lift: a flat wing's at next to no angle, as other math
    // libraries give it at 0 itself (main's Mac wheel after #780).
    let least = |to: &str| {
        let alphas = format!("--alpha=-4,{to}");
        let v = json_of(&wing(), &["stall", "wing.avl", &alphas, "--induced-drag"]);
        let cl = v["points"][1]["CL"].as_f64().unwrap();
        (cl, v["best_glide"].clone())
    };
    let (cl, best) = least("1e-14");
    assert!(cl > 0.0 && cl < 1e-14, "{cl}");
    assert_eq!(best, Value::Null);
    let (cl, best) = least("1e-6");
    assert!(cl > 1e-8 && cl < 1e-6, "{cl}");
    assert!(best["CL/CD"].as_f64().unwrap() > 0.0, "{best}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3735: with `--refine` the best glide in steps of 0.05 degrees: the largest
/// of a sweep given in those steps, the same from coarse and fine angles, with
/// the moment held too; none at an end of the angles or without either option.
#[test]
fn the_best_glide_between_the_angles() {
    let dir = line_model("fine-glide");
    let polar = workspace_root().join("tests/data/polars/stall.csv");
    std::fs::copy(polar, dir.join("stall.csv")).unwrap();
    let run = |alphas: &str, more: &[&str]| {
        let alphas = format!("--alpha={alphas}");
        let args = [&["stall", "test.avl", &alphas, "--induced-drag"][..], more].concat();
        let (_, _, err) = volar(&dir, &args);
        let lines = err.lines().filter(|l| l.contains("glide"));
        let lines: Vec<String> = lines.map(str::to_string).collect();
        (json_of(&dir, &args)["best_glide"].clone(), lines)
    };
    let of = |v: &Value, key: &str| v[key].as_f64().unwrap();
    let near = |a: f64, b: f64| assert!((a - b).abs() <= 1e-9 * b.abs(), "{a} {b}");
    for how in ["--control=elevator=0", "--cm-zero=elevator"] {
        // The angles from -7 to 1 themselves in steps of 0.05 degrees.
        let (every, _) = run("-7:1:161", &[how]);
        assert_eq!(every["at_end"], Value::Null);
        for alphas in ["-6:20:14", "-7:8:6", "20:-6:27"] {
            let (best, lines) = run(alphas, &[how, "--refine"]);
            let fine = &best["refined"];
            near(of(fine, "CL/CD"), of(&every, "CL/CD"));
            near(of(fine, "alpha"), of(&every, "alpha"));
            assert!(of(fine, "CL/CD") >= of(&best, "CL/CD"), "{best}");
            assert!(of(fine, "from") < of(fine, "alpha") && of(fine, "alpha") < of(fine, "to"));
            assert_eq!(fine.get("from_stalled"), None, "{best}");
            let trim = fine.get("trim").map_or(String::new(), |deg| {
                format!(", held by elevator {:.4} deg", deg.as_f64().unwrap())
            });
            assert_eq!(trim.is_empty(), how != "--cm-zero=elevator");
            let line = format!(
                "volar stall: in steps of 0.05 deg from alpha {:.4} to {:.4} deg the best \
                 glide CL/CD is {:.2} at {:.4} deg{trim}",
                of(fine, "from"),
                of(fine, "to"),
                of(fine, "CL/CD"),
                of(fine, "alpha"),
            );
            assert_eq!(lines[1..], [line], "{alphas}");
            // The other numbers are those without it.
            let (plain, first) = run(alphas, &[how]);
            assert_eq!((plain.get("refined"), &first[..]), (None, &lines[..1]));
            let mut without = best.clone();
            without.as_object_mut().unwrap().remove("refined").unwrap();
            assert_eq!(without, plain);
        }
    }
    // The moment held needs its own deflection there.
    let (best, _) = run("-6:20:14", &["--cm-zero=elevator", "--refine"]);
    let at = format!("{}", of(&best["refined"], "alpha"));
    let trim = of(&best["refined"], "trim");
    let alone = json_of(
        &dir,
        &[
            "stall",
            "test.avl",
            &format!("--alpha={at}"),
            "--cm-zero=elevator",
        ],
    );
    assert!((of(&alone["points"][0], "trim") - trim).abs() < 1e-7);
    // At an end of the angles there is none.
    let (best, lines) = run("0:20:11", &["--control=elevator=0", "--refine"]);
    assert_eq!((best.get("refined"), lines.len()), (None, 1));
    // docs/stall.md has the line of its angles.
    let (_, lines) = run("-6:20:27", &["--control=elevator=0", "--refine"]);
    let line = lines[1].strip_prefix("volar stall: ").unwrap();
    assert!(
        volar_testdata::doc_text("docs/stall.md").contains(&format!("`{line}`")),
        "{line}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3989: with `--refine` the least sink rate in steps of 0.05 degrees too:
/// the least of a sweep given in those steps, the same from coarse and fine
/// angles, with other drag and with the moment held; none at an end of the
/// angles, and none without a weight or `--refine`.
#[test]
fn the_least_sink_between_the_angles() {
    let dir = line_model("fine-sink");
    let data = workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("stall.csv"), dir.join("stall.csv")).unwrap();
    std::fs::copy(data.join("test.run"), dir.join("test.run")).unwrap();
    let run = |alphas: &str, more: &[&str]| {
        let alphas = format!("--alpha={alphas}");
        let args = [&["stall", "test.avl", &alphas, "--induced-drag"][..], more].concat();
        let (_, _, err) = volar(&dir, &args);
        let lines = err.lines().filter(|l| l.contains("stays up longest"));
        let lines: Vec<String> = lines.map(str::to_string).collect();
        (json_of(&dir, &args)["least_sink"].clone(), lines)
    };
    let of = |v: &Value, key: &str| v[key].as_f64().unwrap();
    let near = |a: f64, b: f64| assert!((a - b).abs() <= 1e-9 * b.abs(), "{a} {b}");
    for (how, cd) in [
        ("--control=elevator=0", "--other-drag=0"),
        ("--control=elevator=0", "--other-drag=0.02"),
        ("--cm-zero=elevator", "--other-drag=0"),
    ] {
        // The angles from -3 to 9 themselves in steps of 0.05 degrees.
        let (every, _) = run("-3:9:241", &[how, cd]);
        assert_eq!(every["at_end"], Value::Null);
        // Down from past the stall the wing of the table is stalled at the
        // angles of the least sink rate, so the fine ones go on up to them.
        for alphas in ["-6:20:14", "-7:11:7", "16:-6:23", "16:-6:12"] {
            let (least, lines) = run(alphas, &[how, cd, "--refine"]);
            let fine = &least["refined"];
            for key in ["sink", "speed", "alpha", "CL/CD"] {
                near(of(fine, key), of(&every, key));
            }
            assert!(of(fine, "sink") <= of(&least, "sink"), "{least}");
            assert!(of(fine, "from") < of(fine, "alpha") && of(fine, "alpha") < of(fine, "to"));
            assert_eq!(fine.get("from_stalled"), None, "{least}");
            let trim = fine.get("trim").map_or(String::new(), |deg| {
                format!(", held by elevator {:.4} deg", deg.as_f64().unwrap())
            });
            assert_eq!(trim.is_empty(), how != "--cm-zero=elevator");
            let line = format!(
                "volar stall: in steps of 0.05 deg from alpha {:.4} to {:.4} deg it stays up \
                 longest at speed {}, sinking at {} at {:.4} deg{trim}",
                of(fine, "from"),
                of(fine, "to"),
                volar_io::text::six_digits(of(fine, "speed")),
                volar_io::text::six_digits(of(fine, "sink")),
                of(fine, "alpha"),
            );
            assert_eq!(lines[1..], [line], "{alphas}");
            // The other numbers are those without it.
            let (plain, first) = run(alphas, &[how, cd]);
            assert_eq!((plain.get("refined"), &first[..]), (None, &lines[..1]));
            let mut without = least.clone();
            without.as_object_mut().unwrap().remove("refined").unwrap();
            assert_eq!(without, plain);
        }
    }
    let refine = ["--control=elevator=0", "--refine"];
    // docs/stall.md has the line of its angles.
    let (_, lines) = run("-6:20:27", &refine);
    let line = lines[1].strip_prefix("volar stall: ").unwrap();
    let page = volar_testdata::doc_text("docs/stall.md");
    assert!(page.contains(&format!("`{line}`")), "{line}");
    // At an end of the angles there is none, where the best glide has one.
    let args = ["stall", "test.avl", "--alpha=-6:-1:6", "--induced-drag"];
    let v = json_of(&dir, &[&args[..], &refine].concat());
    assert!(v["best_glide"]["refined"].is_object(), "{v}");
    assert_eq!(v["least_sink"].get("refined"), None);
    assert_eq!(run("-6:-1:6", &refine).1.len(), 1);
    // Without a weight there is neither.
    let text = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let mass = " mass      =   1.00000     Munit";
    std::fs::write(dir.join("test.run"), text.replace(mass, " mass      =   0")).unwrap();
    assert_eq!(run("-6:20:27", &refine), (Value::Null, Vec::new()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3992: over several deflections, or places of the center of gravity, each
/// row's best glide and least sink rate are those of a run with that one alone,
/// in the JSON, in the CSV's columns and on stderr; columns that no row fills
/// are left out, and the speed of each angle has none.
#[test]
fn the_glides_of_each_deflection_and_place() {
    let dir = line_model("glides");
    let data = workspace_root().join("tests/data/polars");
    std::fs::copy(data.join("stall.csv"), dir.join("stall.csv")).unwrap();
    let weightless = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let weight = std::fs::read_to_string(data.join("test.run")).unwrap();
    assert!(weight.contains("X_cg"));
    let names = |refined: bool, sinks: bool| {
        let all = [
            ("best_glide", true),
            ("refined_glide", refined),
            ("least_sink", sinks),
            ("refined_sink", refined && sinks),
        ];
        let all = all.into_iter().filter(|(_, shown)| *shown);
        all.flat_map(|(name, _)| [name.to_string(), format!("alpha_{name}")])
            .collect::<Vec<_>>()
    };
    let base = ["stall", "test.avl", "--alpha=-6:8:8", "--induced-drag"];
    let mut full = 0;
    for (run, sinks) in [(&weightless, false), (&weight, true)] {
        std::fs::write(dir.join("test.run"), run).unwrap();
        for (values, unit, rows, more) in [
            (
                "--control=flap=0,5",
                "deg",
                "deflections",
                &["--refine"][..],
            ),
            ("--control=flap=0,5", "deg", "deflections", &[]),
            (
                "--cg=0.3,0.5",
                "",
                "places",
                &["--cm-zero=elevator", "--other-drag=0.02", "--refine"],
            ),
        ] {
            let (option, list) = values.rsplit_once('=').unwrap();
            let args = [&base[..], &[values], more].concat();
            let v = json_of(&dir, &args);
            let (code, csv, err) = volar(&dir, &args);
            assert_eq!(code, Some(0), "{err}");
            let mut lines = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
            let header = lines.next().unwrap();
            let refined = more.contains(&"--refine");
            let glides: Vec<&str> = (header.iter().copied())
                .filter(|name| name.contains("glide") || name.contains("sink"))
                .collect();
            assert_eq!(glides, names(refined, sinks));
            assert_eq!(header[header.len() - 4], "alpha_stall");
            for ((value, cells), row) in
                (list.split(',').zip(lines)).zip(v[rows].as_array().unwrap())
            {
                let one = format!("{option}={value}");
                let args = [&base[..], &[&one], more].concat();
                let alone = json_of(&dir, &args);
                for key in ["best_glide", "least_sink"] {
                    assert_eq!(row.get(key), alone.get(key), "{args:?}");
                }
                let name = option.rsplit('=').next().unwrap();
                let name = if unit.is_empty() { "X_cg" } else { name };
                let at = format!("volar stall: {name} {value} {unit}")
                    .trim_end()
                    .to_string();
                let (_, _, lone) = volar(&dir, &args);
                let mut told = lone
                    .lines()
                    .filter(|l| l.contains("glide") || l.contains("stays"));
                let count = told.clone().count();
                assert!(told.all(|line| {
                    let line = line.strip_prefix("volar stall: ").unwrap();
                    err.lines().any(|l| l == format!("{at}: {line}"))
                }));
                let of_row = err.lines().filter(|l| l.starts_with(&format!("{at}: ")));
                let of_row = of_row.filter(|l| l.contains("glide") || l.contains("stays"));
                assert_eq!((of_row.count(), count > 0), (count, true));
                for name in &glides {
                    let (angle, name) = match name.strip_prefix("alpha_") {
                        Some(name) => (true, name),
                        None => (false, *name),
                    };
                    let of = if name.ends_with("glide") {
                        "best_glide"
                    } else {
                        "least_sink"
                    };
                    let of = &alone[of];
                    let of = if name.starts_with("refined") {
                        &of["refined"]
                    } else {
                        of
                    };
                    let value = if name.ends_with("glide") {
                        "CL/CD"
                    } else {
                        "sink"
                    };
                    let k = header.iter().position(|h| {
                        h.strip_prefix("alpha_").map_or((false, *h), |h| (true, h)) == (angle, name)
                    });
                    // An end of the angles has nothing between them.
                    let cell = cells[k.unwrap()].parse::<f64>().ok();
                    let want = of[if angle { "alpha" } else { value }].as_f64();
                    full += usize::from(cell.is_some());
                    assert_eq!(cell, want, "{name}");
                }
            }
        }
    }
    assert!(full > 40, "{full}");
    // The recipe's flap and its three numbers.
    let wing = workspace_root().join("tests/data/flap-tables");
    let args = [
        "stall",
        "wing.avl",
        "--alpha=-4:14:19",
        "--control=flap=0:10:3",
        "--induced-drag",
    ];
    let v = json_of(&wing, &args);
    let best = v["deflections"].as_array().unwrap().iter();
    let best: Vec<String> = best
        .map(|row| format!("{:.1}", row["best_glide"]["CL/CD"].as_f64().unwrap()))
        .collect();
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let [up, half, down] = &best[..] else {
        panic!("{best:?}");
    };
    let words = format!("from {up} with the flap up to {half} at 5 degrees and {down} at 10,");
    assert!(page.contains(&words), "{words}");
    // The note on the run case's CDo comes once, and a row without any lift
    // has empty cells.
    std::fs::write(
        dir.join("test.run"),
        weight.replace(" CDo       =   0.00000", " CDo       =   0.01000"),
    )
    .unwrap();
    let args = [&base[..], &["--control=flap=0,-60"]].concat();
    let args: Vec<&str> = args
        .iter()
        .map(|a| if *a == base[2] { "--alpha=-5:-3:3" } else { a })
        .collect();
    let (_, csv, err) = volar(&dir, &args);
    assert_eq!(
        err.matches("the run case's CDo of 0.01 is not counted")
            .count(),
        1,
        "{err}"
    );
    let last = csv.lines().last().unwrap();
    assert!(
        csv.lines().next().unwrap().contains("best_glide") && last.contains(",,,,"),
        "{csv}"
    );
    let (code, out, err) = volar(
        &dir,
        &[&base[..], &["--control=flap=0,5", "--speed-polar"]].concat(),
    );
    let want = "volar stall: --speed-polar needs one deflection of flap: the table over 2 has no \
                column for it, but --json does\n";
    assert_eq!((code, &*out, &*err), (Some(1), "", want));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3999: in the JSON of several deflections or places each state has its
/// speed and sink rate, every number of a row as that deflection's own answer.
#[test]
fn the_speed_polar_of_each_deflection_and_place() {
    let dir = line_model("speed-polar-rows");
    let base = [
        "stall",
        "test.avl",
        "--alpha=-8:20:8",
        "--induced-drag",
        "--other-drag=0.02",
        "--refine",
        "--speed-polar",
    ];
    let of = |more: &str| json_of(&dir, &[&base[..], &[more]].concat());
    // Without a weight the same words as for one deflection.
    let refused = |more: &str| {
        let (code, out, err) = volar(&dir, &[&base[..], &["--json", more]].concat());
        assert_eq!((code, &*out), (Some(1), ""), "{more}");
        err
    };
    let want = refused("--control=flap=0");
    assert!(want.contains("needs the airplane's mass and gravity"));
    assert_eq!(refused("--control=flap=0,10"), want);
    assert_eq!(refused("--cg=0.3,0.5"), want);
    let mass = "g = 9.81\nrho = 0.9\n3.5 0 0 0 1 2 2.5\n";
    std::fs::write(dir.join("test.mass"), mass).unwrap();
    for (list, rows, values, one) in [
        (
            "--control=flap=0,5,10",
            "deflections",
            &["0", "5", "10"][..],
            "--control=flap=",
        ),
        ("--cg=0.3,0.5", "places", &["0.3", "0.5"][..], "--cg="),
    ] {
        let all = of(list);
        let all = all[rows].as_array().unwrap();
        assert_eq!(all.len(), values.len());
        let mut flown = 0;
        for (row, value) in all.iter().zip(values) {
            let own = of(&format!("{one}{value}"));
            for key in ["points", "best_glide", "least_sink", "CLmax", "onset"] {
                assert!(key == "onset" || !own[key].is_null(), "{key}");
                assert_eq!(row[key], own[key], "{list} {value} {key}");
            }
            for p in row["points"].as_array().unwrap() {
                let p = p.as_object().unwrap();
                assert!(p.contains_key("speed") && p.contains_key("sink"));
                flown += usize::from(p["sink"].as_f64().is_some_and(|v| v > 0.0));
            }
        }
        assert!(flown >= 5 * values.len(), "{flown}");
        // The table on standard output has no column for them.
        let (code, out, err) = volar(&dir, &[&base[..], &[list]].concat());
        assert_eq!((code, &*out), (Some(1), ""));
        assert!(
            err.ends_with("has no column for it, but --json does\n"),
            "{err}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// docs/stall.md's table, with `volar solve`'s `e` for its last column.
#[test]
fn the_page() {
    let dir = line_model("page");
    let polar = workspace_root().join("tests/data/polars/stall.csv");
    std::fs::copy(polar, dir.join("stall.csv")).unwrap();
    let page = volar_testdata::doc_text("docs/stall.md");
    let line = "volar stall test.avl --alpha 0:20:21 --control elevator=0 --induced-drag";
    assert!(page.contains(&format!("(`{line}`)")));
    let args: Vec<&str> = line.split(' ').skip(1).collect();
    let v = json_of(&dir, &args);
    let (_, solved, _) = volar(
        &dir,
        &[
            "solve",
            "test.avl",
            "--alpha",
            "4",
            "--control",
            "elevator=0",
        ],
    );
    assert!(solved.contains(" e =    0.9977 ") && page.contains("`e` of 0.9977"));
    let mut table = String::new();
    for k in [0, 4, 8, 10, 12, 16, 20] {
        let p = &v["points"][k];
        let [cl, cdvis, cdind] = ["CL", "CDvis", "CDind"].map(|n| p[n].as_f64().unwrap());
        // Bref 10 and Sref 8.
        let formula = cl * cl / (std::f64::consts::PI * 100.0 / 8.0 * 0.9977);
        table += &format!("| {k} | {cl:.3} | {cdvis:.4} | {cdind:.4} | {formula:.4} |\n");
        let far = cdind / formula - 1.0;
        // Well below stall, just before it at 10 deg, and past it.
        let within = match k {
            0..=8 => 0.0..0.055,
            10 => 0.055..0.08,
            _ => 0.1..2.0,
        };
        assert!(within.contains(&far), "{k}: {far}");
        assert_eq!(p["stalled"] == json!([]), k <= 10, "{k}");
    }
    assert!(page.contains(&format!("|\n{table}\n")), "{table}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3972: `--other-drag` adds a drag of its own to the best glide's, the run
/// case's `CDo` or the number given: the curve without it with that added by
/// hand, in fine steps too; the table stays, and a zero changes the words only.
#[test]
fn the_best_glide_with_the_drag_of_what_has_no_strips() {
    let dir = line_model("other-drag");
    let polar = workspace_root().join("tests/data/polars/stall.csv");
    std::fs::copy(polar, dir.join("stall.csv")).unwrap();
    let run_file = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let cdo = |cd: &str| {
        let (head, rest) = run_file.split_once(" CDo       =").unwrap();
        let rest = rest.split_once('\n').unwrap().1;
        let text = format!("{head} CDo       =   {cd}\n{rest}");
        std::fs::write(dir.join("test.run"), text).unwrap();
    };
    cdo("0.0175");
    let run = |more: &[&str]| {
        let args = [&["stall", "test.avl", "--induced-drag"][..], more].concat();
        let (_, _, err) = volar(&dir, &args);
        let lines = err.lines().filter(|l| l.contains("glide"));
        let lines: Vec<String> = lines.map(str::to_string).collect();
        (json_of(&dir, &args), lines)
    };
    let of = |v: &Value, key: &str| v[key].as_f64().unwrap();
    for (how, held) in [
        ("--control=elevator=0", false),
        ("--cm-zero=elevator", true),
    ] {
        let given = &["--alpha=-6:20:27", how, "--refine"];
        let (mut plain, mut plain_lines) = run(given);
        // T3978: without the option the run case's `CDo` is left out, and
        // that is said once.
        let left = plain["best_glide"]
            .as_object_mut()
            .unwrap()
            .remove("left_out_CDo");
        assert_eq!(left, Some(json!(0.0175)));
        assert_eq!(plain_lines.len(), 3, "{plain_lines:?}");
        assert_eq!(
            plain_lines.pop().unwrap(),
            "volar stall: the run case's CDo of 0.0175 is not counted in the best glide: --other-drag counts it"
        );
        // Every state of the fine steps about any of the glides here.
        let (fine, _) = run(&["--alpha=-4:6:201", how]);
        let most = |points: &Value, other: f64| {
            let of = |p: &Value| {
                let [cl, cdvis, cdind] = ["CL", "CDvis", "CDind"].map(|n| of(p, n));
                (cl / (cdvis + cdind + other), of(p, "alpha"))
            };
            let glides = points.as_array().unwrap().iter().map(of);
            glides.reduce(|a, b| if b.0 > a.0 { b } else { a }).unwrap()
        };
        let mut angles = vec![of(&plain["best_glide"], "alpha")];
        for (option, cd, text) in [
            ("--other-drag", 0.0175, "0.0175"),
            ("--other-drag=0.05", 0.05, "0.05"),
            ("--other-drag=0", 0.0, "0"),
        ] {
            let (mut v, lines) = run(&[&given[..], &[option]].concat());
            let best = v["best_glide"].clone();
            let (glide, alpha) = most(&plain["points"], cd);
            assert_eq!((of(&best, "CL/CD"), of(&best, "alpha")), (glide, alpha));
            assert_eq!(of(&best, "other_drag"), cd);
            let (glide, alpha) = most(&fine["points"], cd);
            let between = &best["refined"];
            assert!(
                (of(between, "CL/CD") / glide - 1.0).abs() < 1e-9,
                "{option}"
            );
            assert!((of(between, "alpha") - alpha).abs() < 1e-9, "{option}");
            let words = format!(" deg, with a CD of {text} for what has no strips");
            assert!(lines[0].ends_with(&words) || held && lines[0].contains(&words[4..]));
            assert_eq!((lines.len(), lines[1].contains("no strips")), (2, false));
            if cd == 0.0 {
                let said = lines[0].replace(&words[4..], "");
                assert_eq!([&said, &lines[1]], [&plain_lines[0], &plain_lines[1]]);
                v["best_glide"]
                    .as_object_mut()
                    .unwrap()
                    .remove("other_drag");
                assert_eq!(v, plain);
            } else {
                angles.push(alpha);
            }
            v["best_glide"] = plain["best_glide"].clone();
            assert_eq!(v, plain);
        }
        // The more of it, the slower the best glide.
        assert!(angles.is_sorted() && angles[0] < angles[2], "{angles:?}");
    }
    // Without the drag there is no glide, and nowhere lifting neither.
    let silent = |more: &[&str]| {
        let (_, _, err) = volar(&dir, &[&["stall", "test.avl"][..], more].concat());
        assert!(!err.contains("CDo"), "{err}");
    };
    silent(&["--alpha=-6:20:27"]);
    silent(&["--alpha=-20:-14:3", "--induced-drag"]);
    // A run case without one.
    cdo("0");
    let (v, lines) = run(&["--alpha=-6:20:27"]);
    assert_eq!(v["best_glide"].get("left_out_CDo"), None);
    assert!(lines.len() == 1 && !lines[0].contains("CDo"), "{lines:?}");
    let (v, _) = run(&["--alpha=-6:20:27", "--other-drag"]);
    assert_eq!(v["best_glide"]["other_drag"], json!(0.0));
    // Nowhere lifting there is no glide.
    let (v, lines) = run(&["--alpha=-20:-14:3", "--other-drag"]);
    assert_eq!((&v["best_glide"], lines.len()), (&Value::Null, 0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3981: the best glide's speed carries the weight by lift and drag together,
/// and it sinks as steeply as `CD/CL`; the weight is the run case's or the
/// mass file's, in its units, and without one there is no speed.
#[test]
fn the_speed_of_the_best_glide() {
    let dir = line_model("glide-speed");
    let run_file = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let with = |values: &[(&str, &str)]| {
        let mut text = run_file.clone();
        for (name, value) in values {
            let at = text.find(&format!(" {name}")).unwrap();
            let end = at + text[at..].find('\n').unwrap();
            text.replace_range(at..end, &format!(" {name:<10}=   {value}"));
        }
        std::fs::write(dir.join("test.run"), text).unwrap();
    };
    let sweep = [
        "stall",
        "test.avl",
        "--alpha=-6:20:27",
        "--control=elevator=0",
    ];
    let of = |v: &Value, key: &str| v[key].as_f64().unwrap();
    let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-12, "{a} {b}");
    let flies = |err: &str| {
        let lines = err.lines().filter(|l| l.contains("flies that best glide"));
        lines.map(str::to_string).collect::<Vec<_>>()
    };
    // The weight, the density and the length unit that it is flown with.
    let check = |weight: f64, rho: f64, unit: f64| {
        for more in [&[][..], &["--refine"], &["--refine", "--other-drag=0.03"]] {
            let args = [&sweep[..], &["--induced-drag"], more].concat();
            let v = json_of(&dir, &args);
            let best = &v["best_glide"];
            let (_, _, err) = volar(&dir, &args);
            let other = best["other_drag"].as_f64().unwrap_or(0.0);
            // The state of the table, and the refined one solved on its own.
            let mut states = vec![(best, v["points"].clone())];
            if let Some(fine) = best.get("refined") {
                let angle = format!("--alpha={:?}", of(fine, "alpha"));
                let v = json_of(
                    &dir,
                    &["stall", "test.avl", &angle, sweep[3], "--induced-drag"],
                );
                states.push((fine, v["points"].clone()));
            }
            for (at, points) in &states {
                let [alpha, speed, sink] = ["alpha", "speed", "sink"].map(|key| of(at, key));
                let mut points = points.as_array().unwrap().iter();
                let p = (points.find(|p| (of(p, "alpha") - alpha).abs() < 1e-9)).unwrap();
                let (cl, cd) = (of(p, "CL"), of(p, "CDvis") + of(p, "CDind") + other);
                // test.avl's Sref is 8.
                let force = 0.5 * rho * speed * speed * 8.0 * unit * unit;
                let (lift, drag) = (force * cl, force * cd);
                assert!(((lift.powi(2) + drag.powi(2)).sqrt() / weight - 1.0).abs() < 1e-9);
                assert!((sink / speed / (drag / weight) - 1.0).abs() < 1e-9);
                assert!((sink / speed / (1.0 / of(at, "CL/CD")).atan().sin() - 1.0).abs() < 1e-12);
            }
            // T3984: of all rows the one that loses height the most slowly.
            let rows = v["points"].as_array().unwrap().iter();
            let glides = rows.filter(|p| of(p, "CL") > 1e-9).map(|p| {
                let (cl, cd) = (of(p, "CL"), of(p, "CDvis") + of(p, "CDind") + other);
                let force = cl.hypot(cd);
                let speed = (2.0 * weight / (rho * 8.0 * unit * unit * force)).sqrt();
                (speed * cd / force, speed, of(p, "alpha"), cl / cd)
            });
            let slowest = glides.reduce(|a, b| if b.0 < a.0 { b } else { a }).unwrap();
            let least = &v["least_sink"];
            near(of(least, "sink"), slowest.0);
            near(of(least, "speed"), slowest.1);
            assert_eq!(of(least, "alpha"), slowest.2);
            near(of(least, "CL/CD"), slowest.3);
            assert_eq!(least["at_end"], Value::Null);
            assert!(slowest.0 < of(best, "sink") && slowest.1 < of(best, "speed"));
            assert!(slowest.2 > of(best, "alpha"));
            let longest: Vec<&str> = err.lines().filter(|l| l.contains("stays up")).collect();
            let [speed, sink] = [slowest.1, slowest.0].map(volar_io::text::six_digits);
            let line = format!(
                "volar stall: it stays up longest at speed {speed}, sinking at {sink} at alpha \
                 {:.4} deg",
                slowest.2
            );
            assert_eq!(longest[0], line);
            // T3989: with --refine the one between the angles too.
            let fine = least.get("refined").is_some();
            assert_eq!(fine, more.contains(&"--refine"));
            assert_eq!(longest.len(), 1 + usize::from(fine));
            // One line, of the better of the two.
            let last = states.last().unwrap().0;
            let [speed, sink] =
                ["speed", "sink"].map(|key| volar_io::text::six_digits(of(last, key)));
            let line = format!(
                "volar stall: the run case's weight flies that best glide at speed {speed} and \
                 sinks at {sink}"
            );
            assert_eq!(flies(&err), [line]);
        }
    };
    let none = || {
        let args = [&sweep[..], &["--induced-drag", "--refine"]].concat();
        let best = json_of(&dir, &args)["best_glide"].clone();
        assert!(json_of(&dir, &args).get("least_sink").is_none());
        assert!(!volar(&dir, &args).2.contains("stays up"));
        for at in [&best, &best["refined"]] {
            assert!(at["CL/CD"].is_f64() && at.get("speed").is_none() && at.get("sink").is_none());
        }
        assert!(flies(&volar(&dir, &args).2).is_empty());
    };
    with(&[("mass", "2.5"), ("grav.acc.", "9.81")]);
    check(2.5 * 9.81, 1.225, 1.0);
    // At a CL of 1 it is `--at-speed`'s speed of level flight.
    let args = [&sweep[..], &["--induced-drag"]].concat();
    let best = json_of(&dir, &args)["best_glide"].clone();
    let steep = (1.0 + of(&best, "CL/CD").powi(-2)).sqrt();
    let at = format!("--at-speed={:?}", of(&best, "speed"));
    let level = json_of(&dir, &[&args[..], &[&at]].concat());
    let p = level["points"].as_array().unwrap().iter();
    let p = p.clone().find(|p| p["alpha"] == best["alpha"]).unwrap();
    near(of(&level["at_speed"], "CL"), of(p, "CL") * steep);
    // At an end of the angles it may be less past it.
    for (angles, end, beyond) in [
        ("--alpha=-6:-1:6", "largest", "past it"),
        ("--alpha=9:12:4", "least", "below it"),
        ("--alpha=3", "only", "at another"),
    ] {
        let args = ["stall", "test.avl", angles, sweep[3], "--induced-drag"];
        assert_eq!(json_of(&dir, &args)["least_sink"]["at_end"], end);
        let (_, _, err) = volar(&dir, &args);
        let words = format!(" deg, at the {end} angle given: it may be less {beyond}");
        let line = err.lines().find(|l| l.contains("stays up")).unwrap();
        assert!(line.ends_with(&words), "{line}");
    }
    // Where no angle lifts there is none.
    let down = [
        "stall",
        "test.avl",
        "--alpha=-20:-14:3",
        sweep[3],
        "--induced-drag",
    ];
    assert!(json_of(&dir, &down).get("least_sink").is_none());
    // Without the drag there is no glide and no speed.
    let plain = json_of(&dir, &sweep);
    assert!(plain.get("best_glide").is_none() && plain.get("least_sink").is_none());
    assert!(flies(&volar(&dir, &sweep).2).is_empty());
    // No mass, and no gravity.
    with(&[("mass", "0"), ("grav.acc.", "9.81")]);
    none();
    with(&[("mass", "2.5"), ("grav.acc.", "0")]);
    none();
    // The mass file's, in its length unit, where the run case has none.
    let mass = "Lunit = 0.3048 m\ng = 9.5\nrho = 0.9\n3.5 0 0 0 1 2 2.5\n";
    std::fs::write(dir.join("test.mass"), mass).unwrap();
    check(2.5 * 9.5, 1.225, 0.3048);
    with(&[("mass", "0"), ("grav.acc.", "9.81")]);
    check(3.5 * 9.81, 1.225, 0.3048);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3985: every row's glide with its speed and sink rate, which carry the weight
/// with the row's own numbers; the other columns stay.
#[test]
fn the_speed_polar() {
    let dir = line_model("speed-polar");
    let with = |more: &[&'static str]| {
        let args = ["stall", "test.avl", "--alpha=-10:20:16", "--induced-drag"];
        [&args[..], more].concat()
    };
    let (code, out, err) = volar(&dir, &with(&["--speed-polar"]));
    let want = "volar stall: --speed-polar: the speed of a glide needs the airplane's mass and \
                gravity: run case 1 of test.run has no mass above zero and there is no mass file \
                test.mass\n";
    assert_eq!((code, &*out, &*err), (Some(1), "", want));
    let mass = "g = 9.81\nrho = 0.9\n3.5 0 0 0 1 2 2.5\n";
    std::fs::write(dir.join("test.mass"), mass).unwrap();
    // The run case's own gravity of 1.
    let (weight, rho) = (3.5, 1.225);
    for more in [
        &[][..],
        &["--other-drag=0.03", "--cm-zero=elevator", "--damping"],
    ] {
        let (code, plain, _) = volar(&dir, &with(more));
        let (same, csv, _) = volar(&dir, &with(&[more, &["--speed-polar"]].concat()));
        assert_eq!((code, same), (Some(0), Some(0)));
        let v = json_of(&dir, &with(&[more, &["--speed-polar"]].concat()));
        let head: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
        let of = |name: &str| head.iter().position(|h| *h == name).unwrap();
        let at = of("speed");
        assert_eq!((head[at - 1], head[at + 1]), ("CDind", "sink"));
        let other = if more.is_empty() { 0.0 } else { 0.03 };
        let points = v["points"].as_array().unwrap();
        assert_eq!(csv.lines().count(), points.len() + 1);
        let (mut flown, mut still) = (0, 0);
        for ((with, without), p) in csv.lines().zip(plain.lines()).skip(1).zip(points) {
            let mut row: Vec<&str> = with.split(',').collect();
            let [cl, cdvis, cdind] =
                ["CL", "CDvis", "CDind"].map(|n| row[of(n)].parse::<f64>().unwrap());
            let cells: Vec<&str> = row.drain(at..at + 2).collect();
            assert_eq!(row.join(","), without);
            let [speed, sink] = [0, 1].map(|k| cells[k].parse::<f64>().ok());
            assert_eq!([speed, sink], [p["speed"].as_f64(), p["sink"].as_f64()]);
            let Some((speed, sink)) = speed.zip(sink) else {
                assert!(
                    cl < 0.0 && cells == ["", ""] && p["speed"].is_null() && p["sink"].is_null()
                );
                still += 1;
                continue;
            };
            let force = 0.5 * rho * speed * speed * 8.0;
            let (lift, drag) = (force * cl, force * (cdvis + cdind + other));
            assert!((lift.hypot(drag) / weight - 1.0).abs() < 1e-12, "{speed}");
            assert!(
                (sink * weight / (speed * drag) - 1.0).abs() < 1e-12,
                "{sink}"
            );
            flown += 1;
        }
        assert!(flown > 10 && still >= 1, "{flown} {still}");
        // The glides that the command names are rows.
        let named = [&v["best_glide"], &v["least_sink"]];
        for one in named {
            let p = points.iter().find(|p| p["alpha"] == one["alpha"]).unwrap();
            assert_eq!([&p["speed"], &p["sink"]], [&one["speed"], &one["sink"]]);
        }
        let sinks = points.iter().filter_map(|p| p["sink"].as_f64());
        assert_eq!(sinks.reduce(f64::min), v["least_sink"]["sink"].as_f64());
        // The answer without the option is the same otherwise.
        let mut bare = v.clone();
        for p in bare["points"].as_array_mut().unwrap() {
            let p = p.as_object_mut().unwrap();
            assert!(p.remove("speed").is_some() && p.remove("sink").is_some());
        }
        assert_eq!(bare, json_of(&dir, &with(more)));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_other_drag_refuses() {
    let of = |more: &[&str]| {
        let args = [&["stall", "wing.avl", "--alpha", "0"][..], more].concat();
        let (code, out, err) = volar(&wing(), &args);
        assert_eq!((code, &out[..]), (Some(2), ""), "{more:?}");
        err
    };
    assert!(of(&["--other-drag"]).contains("--induced-drag"));
    for bad in ["-0.01", "nan", "inf", "a"] {
        let err = of(&["--induced-drag", &format!("--other-drag={bad}")]);
        assert!(
            err.contains("must be a finite number of zero or more"),
            "{err}"
        );
    }
}
