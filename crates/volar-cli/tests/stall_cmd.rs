//! T2712: `volar stall`, the lift curve past stall.
//!
//! test.avl with a polar that stalls at 19 deg on its wing and stabilizer
//! (tests/data/polars/stall.polars), up to 20 deg and back: every number of
//! the table and of the JSON is `stall_sweep`'s, `stall_onset`'s and the
//! lattice's bit for bit, worked out here from the files with the library's
//! own calls. The options change the state as they say; states without a
//! solution keep their row; every refusal's message.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_aero::Prepared;
use volar_aero::decamber::{
    DecamberOptions, StallOnset, StallSweep, StripSection, lattice_slope, stall_margins,
    stall_onset, stall_sweep,
};
use volar_aero::polar::strip_weights;
use volar_aero::strip_sections::strip_sections;
use volar_cli::decambered::{airplane_drag, strip_induced_drag};
use volar_cli::stall_table::StallWanted;
use volar_geom::mesh::Mesh;
use volar_testdata::{GLIBC_MATH, runs_dir, workspace_root};

/// A folder with test.avl, its run file and airfoils, and the side files
/// `stall.polars` (also as test.polars) and `short.polars`, whose rows end
/// at 8 deg.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-stall-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap().to_string();
        if ["test.avl", "test.run"].contains(&name.as_str()) || name.ends_with(".dat") {
            std::fs::copy(&p, d.join(name)).unwrap();
        }
    }
    let data = workspace_root().join("tests/data/polars");
    for (from, to) in [
        ("stall.csv", "stall.csv"),
        ("stall.polars", "stall.polars"),
        ("stall.polars", "test.polars"),
        ("root.csv", "root.csv"),
        ("tip.csv", "tip.csv"),
        ("test.polars", "short.polars"),
    ] {
        std::fs::copy(data.join(from), d.join(to)).unwrap();
    }
    d
}

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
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

/// What the library gives for `alphas` (degrees) at the state of test.avl's
/// run case 1 (everything zero) with `mach`, `beta` (degrees) and the first
/// control at `flap` degrees.
struct Want {
    sections: Vec<Option<StripSection>>,
    sweep: StallSweep,
    onset: Option<StallOnset>,
    /// The lattice's own strips at each angle.
    lattice: Vec<Vec<f64>>,
    mach: f64,
    xyz: [f64; 3],
    cref: f64,
    mesh: Mesh,
    sref: f64,
}

fn library(dir: &Path, alphas: &[f64], mach: f64, beta: f64, flap: f64) -> Want {
    library_with(dir, alphas, mach, beta, flap, false)
}

/// [`library`], with simple sweep theory on the polars when `swept`.
fn library_with(dir: &Path, alphas: &[f64], mach: f64, beta: f64, flap: f64, swept: bool) -> Want {
    let case = volar_io::case::load(&dir.join("test.avl")).unwrap();
    let file = &case.avl;
    let mesh = Mesh::from_avl(file, dir, false).unwrap();
    // The side file puts one table on both sections of the wing and of the
    // stabilizer, and none on the fin.
    let csv = std::fs::read_to_string(dir.join("stall.csv")).unwrap();
    let on = |name: &str| (name.trim() != "V-stab").then_some(0);
    let polars = volar_aero::polar::SpanPolars {
        tables: vec![volar_io::polar::read_polar_csv(&csv).unwrap()],
        sections: file
            .surfaces
            .iter()
            .map(|s| vec![on(&s.name); s.sections.len()])
            .collect(),
        karman_tsien: false,
        wave_drag: None,
        sweep_cos: None,
    };
    let polars = if swept { polars.swept(&mesh) } else { polars };
    let weights = strip_weights(file).unwrap();
    // One Reynolds number in the table: which one a strip has changes nothing.
    let slopes: Vec<f64> = (0..mesh.strips.len())
        .map(|j| lattice_slope(&mesh, j))
        .collect();
    let sections = strip_sections(
        &polars,
        &weights,
        &vec![1e6; mesh.strips.len()],
        mach,
        &slopes,
    )
    .unwrap()
    .sections;
    let xyz = file.header.xyz_ref;
    let mut delcon = vec![0.0; mesh.n_controls];
    delcon[0] = flap;
    let base = volar_aero::OperatingPoint {
        alpha: 0.0,
        beta: beta.to_radians(),
        wrot: volar_geom::Vec3::ZERO,
        delcon,
        mach,
        xyz_ref: xyz,
        cdref: 0.0,
    };
    let prep = Prepared::new(file, &mesh, mach, xyz, xyz).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let radians: Vec<f64> = alphas.iter().map(|a| a.to_radians()).collect();
    let opts = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let sweep = stall_sweep(&prep, &mesh, &camber, &base, &radians, &sections, opts);
    let tolerance = 0.01_f64.to_radians();
    let onset = stall_onset(
        &prep, &mesh, &camber, &base, &sections, opts, &sweep, tolerance,
    )
    .unwrap();
    let lattice = radians
        .iter()
        .map(|&alpha| {
            let at = volar_aero::OperatingPoint {
                alpha,
                ..base.clone()
            };
            prep.strip_cl0(&mesh, &at, &[])
        })
        .collect();
    Want {
        sections,
        sweep,
        onset,
        lattice,
        sref: file.header.sref,
        cref: file.header.cref,
        xyz,
        mach,
        mesh,
    }
}

impl Want {
    /// T2999: the strips' lift `cl` over their areas seen from above, on Sref.
    fn lift(&self, cl: &[f64]) -> f64 {
        let mut sum = 0.0;
        for (c, s) in cl.iter().zip(&self.mesh.strips) {
            sum += c * (s.chord * s.width * s.trefftz_normal_z);
        }
        sum / self.sref
    }

    /// [`Want::lift`] of state `k`'s decambered strips.
    fn cl(&self, k: usize) -> f64 {
        self.lift(&self.sweep.points[k].solution.as_ref().unwrap().cl)
    }

    /// The largest [`Want::cl`] and its angle in degrees.
    fn clmax(&self) -> (f64, f64) {
        let all = (0..self.sweep.points.len()).map(|k| (self.cl(k), k));
        let (cl, k) = all.max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        (cl, self.sweep.points[k].alpha.to_degrees())
    }

    /// T2736: the strips' profile drag at state `k`, their polars' at the
    /// angles their sections see, on Sref; the fin, without a polar or a
    /// `CDCL` line, adds none.
    fn drag(&self, k: usize) -> f64 {
        let d = self.sweep.points[k].solution.as_ref().unwrap();
        let mut sum = 0.0;
        for (i, strip) in self.mesh.strips.iter().enumerate() {
            if let Some(s) = &self.sections[i] {
                let sees = s.sees(d.cl[i], d.delta[i]).to_degrees();
                sum += s.polar.at_alpha(sees).unwrap().cd * strip.chord * strip.width;
            }
        }
        sum / self.sref
    }

    /// T3060: the pitching moment at state `k`: every strip's lift, profile
    /// drag and induced drag times their arms from its quarter chord to the
    /// reference point, and its polar's cm.
    fn pitch(&self, k: usize) -> f64 {
        let p = &self.sweep.points[k];
        let d = p.solution.as_ref().unwrap();
        let (sin, cos) = p.alpha.sin_cos();
        let mut sum = 0.0;
        for (i, strip) in self.mesh.strips.iter().enumerate() {
            let (mut cd, mut cm) = (self.induced(&d.cl, i), 0.0);
            if let Some(s) = &self.sections[i] {
                let sees = s.sees(d.cl[i], d.delta[i]).to_degrees();
                let at = s.polar.at_alpha(sees).unwrap();
                (cd, cm) = (cd + at.cd, at.cm);
            }
            let (x, z) = (
                strip.le.x + strip.chord / 4.0 - self.xyz[0],
                strip.le.z - self.xyz[2],
            );
            let lift = d.cl[i] * strip.trefftz_normal_z;
            let area = strip.chord * strip.width;
            sum += area * lift * (-x * cos - z * sin);
            sum += area * cd * (z * cos - x * sin);
            sum += area * cm * strip.chord * strip.trefftz_normal_z;
        }
        sum / (self.sref * self.cref)
    }

    /// Strip `j`'s induced drag coefficient: its lift times the downwash of
    /// every strip's two trailing vortices halfway between its own, seen from
    /// far behind, with AVL's core for another component's.
    fn induced(&self, cl: &[f64], j: usize) -> f64 {
        let trace = volar_aero::trefftz_trace(&self.mesh, self.mach);
        let part = |i: usize| self.mesh.surfaces[self.mesh.strips[i].surface].component;
        let at = &trace[j].rtc;
        let mut down = 0.0;
        for (i, t) in trace.iter().enumerate() {
            let strength = cl[i] * self.mesh.strips[i].chord / 2.0;
            let far = (t.rt2.y - t.rt1.y).hypot(t.rt2.z - t.rt1.z);
            // AVL's own core is twice the strip's width.
            let core = if part(i) == part(j) { 0.0 } else { 2.0 * far };
            for (end, sign) in [(&t.rt1, 1.0), (&t.rt2, -1.0)] {
                let (y, z) = (at.y - end.y, at.z - end.z);
                let square = (y * y + z * z).hypot(core * core);
                let turn = sign * strength / (2.0 * std::f64::consts::PI * square);
                down -= trace[j].ny * turn * z - trace[j].nz * turn * y;
            }
        }
        cl[j] * down / 2.0
    }

    /// The strips (from 1) past their polar's largest lift at state `k`.
    fn stalled(&self, k: usize) -> Vec<usize> {
        let d = self.sweep.points[k].solution.as_ref().unwrap();
        let margins = stall_margins(&self.sections, d);
        (1..=margins.len())
            .filter(|j| margins[j - 1].is_some_and(|m| m < 0.0))
            .collect()
    }
}

/// Up past stall and back down, in degrees.
const UP_DOWN: [f64; 16] = [
    0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 16.0, 12.0, 8.0, 4.0, 0.0,
];
const LIST: &str = "0:20:11,16:0:5";

#[test]
fn the_table_is_the_librarys_bit_for_bit() {
    let dir = scratch("table");
    let want = library(&dir, &UP_DOWN, 0.0, 0.0, 0.0);
    let (code, csv, err) = run(&dir, &["test.avl", "--alpha", LIST]);
    assert_eq!(code, Some(0), "{err}");
    let mut lines = csv.lines();
    assert_eq!(
        lines.next(),
        Some("alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,message")
    );
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.len(), UP_DOWN.len());
    let mut kinds = [0; 2];
    for (k, row) in rows.iter().enumerate() {
        let p = &want.sweep.points[k];
        let bits = |i: usize| row[i].parse::<f64>().unwrap().to_bits();
        assert_eq!(row.len(), 8);
        assert_eq!(bits(0), UP_DOWN[k].to_bits());
        assert_eq!(bits(1), want.cl(k).to_bits(), "{row:?}");
        let lattice = want.lift(&want.lattice[k]);
        assert_eq!(bits(2), lattice.to_bits(), "{row:?}");
        let (cd, sum): (f64, f64) = (row[3].parse().unwrap(), want.drag(k));
        assert!((cd - sum).abs() <= 1e-12 * sum, "{cd} {sum}");
        let cm: f64 = row[4].parse().unwrap();
        assert!((cm - want.pitch(k)).abs() <= 1e-12, "{cm}");
        assert_eq!(row[5], want.stalled(k).len().to_string(), "{row:?}");
        assert_eq!(row[6], if p.on_branch { "yes" } else { "no" });
        assert_eq!(row[7], "");
        kinds[usize::from(p.on_branch)] += 1;
    }
    // The sweep holds what the columns are for: both kinds of state, and
    // another lift on the way down than on the way up.
    assert!(kinds[0] > 0 && kinds[1] > 0, "{kinds:?}");
    assert_ne!(rows[8][1], rows[11][1], "16 deg, up and down");
    assert_ne!(rows[8][4], rows[11][4], "16 deg, up and down");

    let (cl, at) = want.clmax();
    let onset = want.onset.as_ref().unwrap();
    let below = onset.below.unwrap();
    let step = (onset.alpha - below).to_degrees();
    assert!(step > 0.0 && step <= 0.01 + 1e-12, "{step}");
    let strip = &want.mesh.strips[onset.strip];
    let said: Vec<&str> = err
        .lines()
        .filter(|l| !l.starts_with("volar stall: warning: "))
        .collect();
    assert_eq!(
        said,
        [
            format!("volar stall: largest CL {cl:.5} at alpha {at:.4} deg"),
            format!(
                "volar stall: stall starts at alpha {:.4} deg, on strip {} (Wing, y {:.4})",
                onset.alpha.to_degrees(),
                onset.strip + 1,
                strip.le.y
            ),
        ]
    );
    // The polar has one Reynolds number: every strip with it is outside.
    assert!(err.contains(
        "volar stall: warning: section polars read past their tables' edges \
         (Reynolds or Mach number on strips 1-"
    ));

    // The side file named, and a file for the table.
    let named = ["test.avl", "--alpha", LIST, "--polars", "stall.polars"];
    assert_eq!(run(&dir, &named).1, csv);
    let into = [&named[..], &["-o", "t.csv", "-q"]].concat();
    let (code, out, _) = run(&dir, &into);
    assert_eq!((code, out.as_str()), (Some(0), ""));
    assert_eq!(std::fs::read_to_string(dir.join("t.csv")).unwrap(), csv);
    let (code, out, err) = run(&dir, &into);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert_eq!(
        err,
        "volar stall: t.csv exists; add --force to replace it\n"
    );
    std::fs::write(dir.join("t.csv"), "old").unwrap();
    assert_eq!(run(&dir, &[&into[..], &["--force"]].concat()).0, Some(0));
    assert_eq!(std::fs::read_to_string(dir.join("t.csv")).unwrap(), csv);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3007: the side file's `swept` line turns the polars with simple sweep
/// theory, on a wing whose tip is 2.2 behind its root over a half span of 5: every number is
/// the library's with [`volar_aero::polar::SpanPolars::swept`], and another
/// than without the line.
#[test]
fn the_swept_line_is_honoured() {
    let dir = scratch("swept");
    let avl = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let tip = "\n0.2     5.0    1.0 ";
    assert!(avl.contains(tip), "the wing's tip section");
    std::fs::write(
        dir.join("test.avl"),
        avl.replacen(tip, "\n2.2     5.0    1.0 ", 1),
    )
    .unwrap();
    let side = std::fs::read_to_string(dir.join("stall.polars")).unwrap();
    std::fs::write(dir.join("turned.polars"), format!("swept\n{side}")).unwrap();
    let alphas = [0.0, 4.0, 8.0, 12.0];
    let mut lifts = Vec::new();
    for (mach, name, swept) in [
        ("0", "stall.polars", false),
        ("0", "turned.polars", true),
        ("0.4", "turned.polars", true),
    ] {
        let at = format!("{name}, Mach {mach}");
        let want = library_with(&dir, &alphas, mach.parse().unwrap(), 0.0, 0.0, swept);
        let (code, out, err) = run(
            &dir,
            &[
                "test.avl",
                "--alpha=0:12:4",
                "--polars",
                name,
                "--mach",
                mach,
                "--json",
            ],
        );
        assert_eq!(code, Some(0), "{at}: {err}");
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["swept"], json!(swept), "{at}");
        let points = v["points"].as_array().unwrap();
        assert_eq!(points.len(), alphas.len());
        for (k, p) in points.iter().enumerate() {
            assert_eq!(p["alpha"], json!(alphas[k]));
            assert_eq!(p["CL"], json!(want.cl(k)), "{at}, state {k}");
            assert_eq!(p["stalled"], json!(want.stalled(k)), "{at}, state {k}");
            let (cd, sum) = (p["CDvis"].as_f64().unwrap(), want.drag(k));
            assert!((cd - sum).abs() <= 1e-12 * sum, "{at}: {cd} {sum}");
            let (cm, sum) = (p["Cm"].as_f64().unwrap(), want.pitch(k));
            assert!((cm - sum).abs() <= 1e-12, "{at}: {cm} {sum}");
        }
        let onset = want.onset.as_ref().unwrap().alpha.to_degrees();
        assert_eq!(v["onset"]["alpha"], json!(onset), "{at}");
        lifts.push(want.cl(2));
    }
    // The line changes the answer: the test would not pass without it.
    assert!((lifts[0] - lifts[1]).abs() > 1e-4, "{lifts:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3008: a run case without a velocity gives every strip the Reynolds
/// number 0: the warning says so, once, with the numbers of the table's only
/// Reynolds number; with a velocity it doesn't.
#[test]
fn a_run_case_without_velocity() {
    let dir = scratch("velocity");
    let text = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let still = " velocity  =   0.00000";
    assert_eq!(text.matches(still).count(), 1);
    let fast = text.replace(still, " velocity  =   30.0000");
    std::fs::write(dir.join("fast.run"), fast).unwrap();
    let args = ["test.avl", "--alpha=0,6,12", "--run"];
    let (code, zero, said) = run(&dir, &[&args[..], &["test.run"]].concat());
    assert_eq!(code, Some(0), "{said}");
    let why =
        "; the run case's velocity is 0, so each table is read at its lowest Reynolds number\n";
    assert_eq!(said.matches(why).count(), 1, "{said}");
    let (code, moving, quiet) = run(&dir, &[&args[..], &["fast.run"]].concat());
    assert_eq!(code, Some(0), "{quiet}");
    assert!(!quiet.contains("velocity"), "{quiet}");
    assert_eq!(moving, zero, "one Reynolds number in the table");
    // Nothing else on stderr changes.
    assert_eq!(said.replace(why, "\n"), quiet);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3006: with `--trim-with-polars` the curve is about the state `volar trim
/// --polars` finds: at its angle the lattice's lift is the trim's `CLff`,
/// whether alpha or CL is given, with a swept side file and the
/// Karman-Tsien rule too. Without the option it is another state.
#[test]
fn the_trim_with_the_polars() {
    let dir = scratch("trim");
    let volar = |args: &[&str]| -> Value {
        let mut cmd = Command::cargo_bin("volar").unwrap();
        let out = cmd.current_dir(&dir).args(args).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let side = std::fs::read_to_string(dir.join("stall.polars")).unwrap();
    std::fs::write(dir.join("turned.polars"), format!("swept\n{side}")).unwrap();
    // The elevator trims Cm to zero at 4 deg, or at a lift.
    let level = workspace_root().join("tests/data/polars/test.run");
    let level = std::fs::read_to_string(level).unwrap();
    let alpha = " alpha        ->  alpha       =   4.00000";
    let lift = " alpha        ->  CL          =   0.90000";
    assert_eq!(level.matches(alpha).count(), 1);
    std::fs::write(dir.join("level.run"), &level).unwrap();
    std::fs::write(dir.join("cl.run"), level.replace(alpha, lift)).unwrap();
    for (run, side, rule) in [
        ("level.run", "stall.polars", &[][..]),
        ("cl.run", "stall.polars", &[]),
        ("level.run", "turned.polars", &["--karman-tsien"]),
    ] {
        let at = format!("{run} {side}");
        let common = [
            &["test.avl", "--run", run, "--polars", side, "--json"],
            rule,
        ]
        .concat();
        let trimmed = volar(&[&["trim"], &common[..]].concat());
        let case = &trimmed["cases"][0];
        let clff = case["totals"]["CLff"].as_f64().unwrap();
        let angle = format!("--alpha={}", case["state"]["alpha"]);
        let with = volar(&[&["stall", &angle, "--trim-with-polars"], &common[..]].concat());
        assert_eq!(with["trim_with_polars"], json!(true), "{at}");
        let got = with["points"][0]["CL_lattice"].as_f64().unwrap();
        assert!((got - clff).abs() <= 1e-12 * clff, "{at}: {got} {clff}");
        assert_eq!(with["points"][0]["stalled"], json!([]), "{at}");
        let plain = volar(&[&["stall", &angle], &common[..]].concat());
        assert_eq!(plain.get("trim_with_polars"), None, "{at}");
        let own = plain["points"][0]["CL_lattice"].as_f64().unwrap();
        assert!((own - clff).abs() > 1e-4, "{at}: {own} {clff}");
    }

    // A state given directly needs no trim: the same bytes with the option.
    let args = ["test.avl", "--alpha=0,6,12"];
    let plain = run(&dir, &args);
    assert_eq!(plain.0, Some(0), "{}", plain.2);
    let with = run(&dir, &[&args[..], &["--trim-with-polars"]].concat());
    assert_eq!(with, plain);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_json_has_the_same_numbers() {
    let dir = scratch("json");
    let want = library(&dir, &UP_DOWN, 0.0, 0.0, 0.0);
    let (code, text, err) = run(&dir, &["test.avl", "--alpha", LIST, "--json"]);
    assert_eq!(code, Some(0), "{err}");
    let v: Value = serde_json::from_str(&text).unwrap();
    for (key, is) in [
        ("file", json!("test.avl")),
        ("run", json!("test.run")),
        ("case", json!(1)),
        ("polars", json!("test.polars")),
        ("Mach", json!(0.0)),
        ("beta", json!(0.0)),
        ("designs", json!({})),
    ] {
        assert_eq!(v[key], is, "{key}");
    }
    let points = v["points"].as_array().unwrap();
    assert_eq!(points.len(), UP_DOWN.len());
    let bits = |x: &Value| x.as_f64().unwrap().to_bits();
    for (k, row) in points.iter().enumerate() {
        let p = &want.sweep.points[k];
        assert_eq!(bits(&row["alpha"]), UP_DOWN[k].to_bits());
        assert_eq!(bits(&row["CL"]), want.cl(k).to_bits());
        let lattice = want.lift(&want.lattice[k]);
        assert_eq!(bits(&row["CL_lattice"]), lattice.to_bits());
        let (cd, sum) = (row["CDvis"].as_f64().unwrap(), want.drag(k));
        assert!((cd - sum).abs() <= 1e-12 * sum, "{cd} {sum}");
        let (cm, sum) = (row["Cm"].as_f64().unwrap(), want.pitch(k));
        assert!((cm - sum).abs() <= 1e-12, "{cm} {sum}");
        assert_eq!(row["stalled"], json!(want.stalled(k)));
        assert_eq!(row["on_branch"], json!(p.on_branch));
        let from = p.from.map(|a| a.to_degrees().round());
        assert_eq!(row["from"], json!(from));
        assert_eq!(row["warning"], json!(p.warning));
        assert_eq!(row["message"], Value::Null);
    }
    let (cl, at) = want.clmax();
    assert_eq!(v["CLmax"], json!({"CL": cl, "alpha": at}));
    let onset = want.onset.as_ref().unwrap();
    assert_eq!(
        v["onset"],
        json!({
            "alpha": onset.alpha.to_degrees(),
            "below": onset.below.unwrap().to_degrees(),
            "at": {
                "strip": onset.strip + 1,
                "surface": "Wing",
                "y": want.mesh.strips[onset.strip].le.y,
            },
            "message": null,
        })
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2999: `CL_lattice` is the solve's lift in the Trefftz plane, `CLff`, on
/// the file's `Sref`: with a tail, a fin and dihedral, in sideslip, at a Mach
/// number, and with half the airplane and its mirror image (`iYsym` 1).
#[test]
fn the_lattices_lift_is_the_solves() {
    let dir = scratch("clff");
    let text = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let half = text.replace("\n 0       0       0.0\n", "\n 1       0       0.0\n");
    assert_ne!(half, text);
    let half = half.replace("\nYDUPLICATE\n0.0\n", "\n");
    assert!(!half.contains("YDUPLICATE"), "{half}");
    std::fs::write(dir.join("half.avl"), half).unwrap();
    std::fs::copy(dir.join("test.run"), dir.join("half.run")).unwrap();
    std::fs::copy(dir.join("test.polars"), dir.join("half.polars")).unwrap();
    let mut whole = None;
    for (file, more) in [
        ("test.avl", &["--mach=0.4"][..]),
        ("test.avl", &["--beta=6"]),
        ("test.avl", &[]),
        ("half.avl", &[]),
    ] {
        let at = format!("{file} {more:?}");
        let args = [&[file, "--control=elevator=0", "--json"][..], more].concat();
        let (code, text, err) = run(&dir, &[&args[..], &["--alpha=0,5"]].concat());
        assert_eq!(code, Some(0), "{at}: {err}");
        let v: Value = serde_json::from_str(&text).unwrap();
        for (k, deg) in ["0", "5"].iter().enumerate() {
            let out = Command::cargo_bin("volar")
                .unwrap()
                .current_dir(&dir)
                .arg("solve")
                .args(&args)
                .args(["--alpha", deg])
                .output()
                .unwrap();
            let solved: Value = serde_json::from_slice(&out.stdout).unwrap();
            let clff = solved["cases"][0]["totals"]["CLff"].as_f64().unwrap();
            let cl = v["points"][k]["CL_lattice"].as_f64().unwrap();
            assert!((cl - clff).abs() <= 1e-12 * clff.abs(), "{at}: {cl} {clff}");
        }
        let largest = v["CLmax"]["CL"].as_f64().unwrap();
        let drag = v["points"][1]["CDvis"].as_f64().unwrap();
        if file == "half.avl" {
            let (cl, cd): (f64, f64) = whole.unwrap();
            assert!((largest - cl).abs() <= 1e-9 * cl, "{largest} {cl}");
            assert!((drag - cd).abs() <= 1e-9 * cd, "{drag} {cd}");
        }
        whole = Some((largest, drag));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2736: past the lift peak `CDvis` keeps rising where the lift falls, as
/// the polar's own cd does with the angle, and a fin with a `CDCL` line adds
/// that line's drag at the fin's lift (none without sideslip).
#[test]
fn the_profile_drag_past_stall() {
    let dir = scratch("drag");
    let numbers = |name: &str| -> Vec<(f64, f64)> {
        let args = [name, "--polars", "stall.polars", "--alpha", "0:24:13"];
        let (code, csv, err) = run(&dir, &args);
        assert_eq!(code, Some(0), "{err}");
        let cell = |l: &str, k: usize| l.split(',').nth(k).unwrap().parse().unwrap();
        csv.lines()
            .skip(1)
            .map(|l| (cell(l, 1), cell(l, 3)))
            .collect()
    };
    let plain = numbers("test.avl");
    assert!(plain.windows(2).all(|w| w[1].1 > w[0].1), "{plain:?}");
    let ((peak, least), (cl, cd)) = (plain[6], plain[12]);
    assert!(cl < 0.8 * peak && cd > 2.0 * least, "{plain:?}");

    let text = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let fin = text.find("V-stab").unwrap();
    let (before, after) = text.split_at(fin);
    assert_eq!(after.matches("\nSECTION\n").count(), 2);
    // A CDCL line after each of the fin's sections' own lines of numbers.
    let mut out = before.to_string();
    let mut numbers_of = None;
    for line in after.lines() {
        out += line;
        out += "\n";
        if line == "SECTION" {
            numbers_of = Some(());
        } else if numbers_of.is_some() && !line.starts_with('#') && !line.trim().is_empty() {
            out += "CDCL\n-1.0 0.05 0.0 0.02 1.0 0.05\n";
            numbers_of = None;
        }
    }
    std::fs::write(dir.join("fin.avl"), out).unwrap();
    std::fs::copy(dir.join("test.run"), dir.join("fin.run")).unwrap();
    let Want { mesh, sref, .. } = library(&dir, &[0.0], 0.0, 0.0, 0.0);
    let mut of_fin = 0.0;
    for s in &mesh.strips {
        if mesh.surfaces[s.surface].name.trim() == "V-stab" {
            of_fin += s.chord * s.width;
        }
    }
    let more = 0.02 * of_fin / sref;
    assert!(more > 1e-4);
    for ((cl, cd), (with_cl, with_cd)) in plain.iter().zip(numbers("fin.avl")) {
        assert_eq!(cl.to_bits(), with_cl.to_bits());
        assert!((with_cd - cd - more).abs() < 1e-14, "{with_cd} {cd} {more}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `--mach`, `--beta` and `--control` change the state for every angle, and
/// `--case`/`--run` pick it.
#[test]
fn the_options_set_the_state() {
    let dir = scratch("state");
    let alphas = [0.0, 6.0, 12.0];
    let cl = |args: &[&str]| -> Vec<u64> {
        let (code, csv, err) = run(
            &dir,
            &[&["test.avl", "--alpha", "0,6:12:2"][..], args].concat(),
        );
        assert_eq!(code, Some(0), "{args:?}: {err}");
        csv.lines()
            .skip(1)
            .map(|l| {
                let cell = l.split(',').nth(1).unwrap();
                cell.parse::<f64>().unwrap().to_bits()
            })
            .collect()
    };
    let want = |mach: f64, beta: f64, flap: f64| -> Vec<u64> {
        let w = library(&dir, &alphas, mach, beta, flap);
        (0..alphas.len()).map(|k| w.cl(k).to_bits()).collect()
    };
    let plain = want(0.0, 0.0, 0.0);
    assert_eq!(cl(&[]), plain);
    for (args, state) in [
        (&["--mach", "0.4"][..], want(0.4, 0.0, 0.0)),
        (&["--beta=-5"], want(0.0, -5.0, 0.0)),
        (&["--control", "flap=3"], want(0.0, 0.0, 3.0)),
        (
            &["--mach=0.3", "--beta=4", "--control=flap=-2"],
            want(0.3, 4.0, -2.0),
        ),
    ] {
        assert_ne!(state, plain, "{args:?}");
        assert_eq!(cl(args), state, "{args:?}");
    }
    // A second run case at 5 deg of sideslip.
    let text = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let text = text.replace("\r\n", "\n");
    let second = text.replace("Run case  1:", "Run case  2:").replace(
        " beta         ->  beta        =   0.00000",
        " beta         ->  beta        =   5.00000",
    );
    assert_ne!(second, text);
    std::fs::write(dir.join("two.run"), format!("{text}{second}")).unwrap();
    let two = want(0.0, 5.0, 0.0);
    assert_eq!(cl(&["--run", "two.run"]), plain);
    assert_eq!(cl(&["--run", "two.run", "--case", "2"]), two);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A state without a solution keeps its row, with the message; the others
/// are as without it, and the exit code is 1.
#[test]
fn a_state_without_a_solution_keeps_its_row() {
    let dir = scratch("unsolved");
    let (code, csv, err) = run(&dir, &["test.avl", "--alpha", "0,10,28,0"]);
    assert_eq!(code, Some(1));
    let want = library(&dir, &[0.0, 10.0, 28.0, 0.0], 0.0, 0.0, 0.0);
    let e = want.sweep.points[2].solution.as_ref().unwrap_err();
    let rows: Vec<&str> = csv.lines().skip(1).collect();
    assert_eq!(rows.len(), 4);
    let lattice = want.lift(&want.lattice[2]);
    assert_eq!(rows[2], format!("28,,{lattice},,,,,\"{e}\""));
    assert!(rows[3].ends_with(",0,yes,"), "{}", rows[3]);
    assert!(
        err.ends_with("volar stall: 1 of 4 states did not solve\n"),
        "{err}"
    );
    let (code, text, _) = run(&dir, &["test.avl", "--alpha", "0,10,28,0", "--json"]);
    assert_eq!(code, Some(1));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["points"][2],
        json!({
            "alpha": 28.0,
            "CL": null,
            "CL_lattice": lattice,
            "CDvis": null,
            "Cm": null,
            "stalled": null,
            "on_branch": null,
            "from": null,
            "warning": null,
            "message": e.to_string(),
        })
    );

    // No state solved at all: no summary, null in the JSON.
    let none = ["test.avl", "--polars", "short.polars", "--alpha", "20,30"];
    let (code, _, err) = run(&dir, &none);
    assert_eq!(code, Some(1));
    let last: Vec<&str> = err.lines().filter(|l| !l.contains("warning")).collect();
    assert_eq!(
        last,
        [
            "volar stall: no state solved",
            "volar stall: no solution at alpha 20, 30: strip 1 (Wing, y 0.0214): effective alpha \
             22.0626 deg is outside its polar's range -4 to 8 deg",
            "volar stall: 2 of 2 states did not solve; for angles past a \
             polar's end see https://github.com/KAISHI0424/VOLAR/blob/main/docs/stall.md\
             #past-the-end-of-the-polars"
        ]
    );
    // T4031: more than three angles in a row by their ends, one alone by itself.
    let said = |alphas: &str, more: &[&str]| {
        let (_, _, err) = run(&dir, &[&["test.avl", "--alpha", alphas], more].concat());
        let line = err.lines().find(|l| l.contains(": no solution at "));
        let line = line?.strip_prefix("volar stall: no solution at alpha ")?;
        Some(line.split_once(": ")?.0.to_string())
    };
    let at = |angles: &str| Some(angles.to_string());
    assert_eq!(said("0,28,29,30.5,32", &[]), at("28 to 32"));
    assert_eq!(said("28,29,30,0,34", &[]), at("28, 29, 30, 34"));
    assert_eq!(said("34,32,0,28,30,32,34", &[]), at("34, 32, 28 to 34"));
    // T4039: `-q` leaves out the files' warnings alone.
    assert_eq!(said("28,30", &["-q"]), at("28, 30"));
    assert_eq!(said("0,10", &[]), None);
    let (_, text, _) = run(&dir, &[&none[..], &["--json"]].concat());
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((&v["CLmax"], &v["onset"]), (&Value::Null, &Value::Null));

    // Below stall, and stalled from the first state on.
    let (code, _, err) = run(&dir, &["test.avl", "--alpha", "0,4"]);
    assert_eq!(code, Some(0));
    assert!(
        err.ends_with("volar stall: no strip stalls at the angles given\n"),
        "{err}"
    );
    let (code, _, err) = run(&dir, &["test.avl", "--alpha", "14"]);
    assert_eq!(code, Some(0));
    assert!(
        err.contains(
            "volar stall: stalled from the first state on, alpha 14.0000 deg, most on strip "
        ),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// docs/stall.md's table and stderr lines are the command's on
/// test.avl, and the page names every column.
#[test]
fn the_page_shows_the_commands_output() {
    let dir = scratch("page");
    let page = volar_testdata::doc_text("docs/stall.md");
    let page = page.replace("\r\n", "\n");
    assert!(page.contains("`volar stall test.avl --alpha 0:20:5`"));
    let (code, csv, err) = run(&dir, &["test.avl", "--alpha", "0:20:5"]);
    assert_eq!(code, Some(0), "{err}");
    let head = csv.lines().next().unwrap();
    for column in head.split(',').skip(1) {
        assert!(page.contains(&format!("`{column}`")), "{column}");
    }
    let start = page.find(&format!("```\n{head}\n")).expect("the table") + 4;
    let block = &page[start..start + page[start..].find("```").unwrap()];
    if GLIBC_MATH {
        assert_eq!(block, csv);
    } else {
        // Newton's iterations end 1e-10 or less from the polars.
        assert_eq!(block.lines().count(), csv.lines().count());
        let drag = |l: &str| l.split(',').nth(3).unwrap().parse::<f64>().unwrap();
        let peak = csv.lines().skip(1).map(drag).fold(0.0, f64::max);
        for (a, b) in block.lines().zip(csv.lines()).skip(1) {
            let (x, y) = (drag(a), drag(b));
            assert!((x - y).abs() <= 1e-12 * peak, "CDvis {x} {y}");
            let (a, b): (Vec<&str>, Vec<&str>) = (a.split(',').collect(), b.split(',').collect());
            assert_eq!((a[0], &a[5..]), (b[0], &b[5..]));
            for i in [1, 2, 4] {
                let (x, y): (f64, f64) = (a[i].parse().unwrap(), b[i].parse().unwrap());
                assert!((x - y).abs() <= 1e-9, "{x} {y}");
            }
        }
    }
    let said: String = err
        .lines()
        .filter(|l| !l.contains("warning"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(page.contains(&format!("```\n{said}```\n")), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn refusals() {
    let dir = scratch("refused");
    std::fs::copy(dir.join("test.avl"), dir.join("bare.avl")).unwrap();
    std::fs::copy(dir.join("test.run"), dir.join("bare.run")).unwrap();
    for (args, want) in [
        (
            &["bare.avl", "--alpha", "1"][..],
            "volar stall: bare.avl has no side file bare.polars beside it; how to write \
             one: https://github.com/KAISHI0424/VOLAR/blob/main/docs/polars.md\n",
        ),
        (
            &["test.avl", "--alpha", "1", "--control", "slat=1"],
            "volar stall: --control slat=1: test.avl has no control named \"slat\" \
             (its controls: flap, aileron, elevator, rudder)\n",
        ),
        (
            &["test.avl", "--alpha", "1", "--control", "Flap=1"],
            "volar stall: --control Flap=1: test.avl has no control named \"Flap\" \
             (its controls: flap, aileron, elevator, rudder); did you mean `flap`?\n",
        ),
    ] {
        let (code, out, err) = run(&dir, args);
        assert_eq!((code, out.as_str(), err.as_str()), (Some(1), "", want));
    }
    for args in [
        &["test.avl", "--alpha", "1", "--polars", "none.polars"][..],
        &["test.avl", "--alpha", "1", "--case", "3"],
        &["none.avl", "--alpha", "1"],
        &["test.avl", "--alpha", "1", "-o", "no-folder/t.csv"],
    ] {
        let (code, out, err) = run(&dir, args);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{args:?}");
        assert!(err.contains("volar"), "{args:?}: {err}");
    }
    // Usage errors.
    for (args, want) in [
        (&["test.avl"][..], "--alpha <LIST>"),
        (
            &["test.avl", "--alpha", "1,x"],
            "\"x\" is neither a finite number nor a range FROM:TO:COUNT",
        ),
        (&["test.avl", "--alpha", ""], "is neither a finite number"),
        (
            &["test.avl", "--alpha", "inf"],
            "\"inf\" is neither a finite number",
        ),
        (
            &["test.avl", "--alpha", "0:20"],
            "must be FROM:TO:COUNT, such as 10:30:21",
        ),
        (
            &["test.avl", "--alpha", "0:20:1"],
            "must be a whole number from 2 up",
        ),
        (&["test.avl", "--alpha", "1", "--case", "0"], "--case <N>"),
        (&["test.avl", "--alpha", "1", "--force"], "--output <FILE>"),
        (&["test.avl", "--alpha", "1", "--mach", "nan"], "--mach <M>"),
    ] {
        let (code, out, err) = run(&dir, args);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{args:?}");
        assert!(err.contains(want), "{args:?}: {err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Each row's cells of `csv`, from the column `name` up to the one before `to`.
fn cells_from(csv: &str, name: &str, to: &str) -> Vec<Vec<String>> {
    let head: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
    let [first, end] = [name, to].map(|name| head.iter().position(|c| *c == name).unwrap());
    let row = |l: &str| l.split(',').map(str::to_string).collect::<Vec<_>>();
    csv.lines()
        .skip(1)
        .map(|l| row(l)[first..end].to_vec())
        .collect()
}

/// T3010: with polars of the lattice sections' own lift, and none past stall,
/// `--damping`'s columns are `volar derivs`' `Clp` and controls' `Cl` within
/// 0.1% at 0 deg, and 0.3% in sideslip with the controls at an angle. Past that
/// AVL's near field has the downwash at a right angle to its wake along the x
/// axis, not to the freestream, so it takes some of the lift there: up to 1.3%
/// (1.9%) at 6 deg and 3.5% (4.4%) at 12 deg.
///
/// The yawing moment's (T3703): `Cnp` within 0.9%, and the controls' within
/// 0.00013 per degree (the rudder's is 0.0009), in sideslip 1.1% and 0.00021, for the strips have the induced
/// drag of the Trefftz plane, which AVL's near field spreads otherwise over a
/// swept wing.
#[test]
fn the_damping_below_stall_is_the_derivatives() {
    let dir = scratch("damping");
    let mut line = "re,mach,alpha,cl,cd,cm\n".to_string();
    for deg in -30..=60_i32 {
        // A flat plate's 2 pi sin(alpha) up to 50 deg, then a fall.
        let a = f64::from(if deg > 50 { 100 - deg } else { deg });
        let cl = 2.0 * std::f64::consts::PI * a.to_radians().sin();
        line += &format!("1e6,0,{deg},{cl},0.01,0\n");
    }
    std::fs::write(dir.join("line.csv"), line).unwrap();
    let side = std::fs::read_to_string(dir.join("stall.polars")).unwrap();
    std::fs::write(
        dir.join("line.polars"),
        side.replace("stall.csv", "line.csv"),
    )
    .unwrap();
    for (more, bounds, (of_cnp, of_controls)) in [
        (
            &["--control=elevator=0"][..],
            [0.001, 0.013, 0.035],
            (0.009, 1.3e-4),
        ),
        (
            &["--control=elevator=-4", "--control=flap=6", "--beta=5"],
            [0.0031, 0.019, 0.044],
            (0.011, 2.1e-4),
        ),
    ] {
        let args = [
            &["test.avl", "--polars=line.polars", "--alpha=0,6,12"][..],
            &["--damping"],
            more,
        ];
        let (code, csv, err) = run(&dir, &args.concat());
        assert_eq!(code, Some(0), "{err}");
        assert_eq!(
            csv.lines().next().unwrap(),
            "alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,Clp,Cl_d(flap),Cl_d(aileron),\
             Cl_d(elevator),Cl_d(rudder),Cnp,Cn_d(flap),Cn_d(aileron),Cn_d(elevator),\
             Cn_d(rudder),Clr,Cnr,message"
        );
        let yaws = cells_from(&csv, "Cnp", "Clr");
        for (((cells, deg), bound), yaw) in cells_from(&csv, "Clp", "Cnp")
            .iter()
            .zip([0, 6, 12])
            .zip(bounds)
            .zip(&yaws)
        {
            let out = Command::cargo_bin("volar")
                .unwrap()
                .current_dir(&dir)
                .args(["derivs", "test.avl", "--json"])
                .arg(format!("--alpha={deg}"))
                .args(more)
                .output()
                .unwrap();
            let v: Value = serde_json::from_slice(&out.stdout).unwrap();
            let case = &v["cases"][0];
            let yaw: Vec<f64> = yaw.iter().map(|c| c.parse().unwrap()).collect();
            let cnp = case["derivatives"]["Cnp"].as_f64().unwrap();
            assert!(
                (yaw[0] - cnp).abs() <= of_cnp * cnp.abs(),
                "{deg}: {yaw:?} {cnp}"
            );
            for (got, c) in yaw[1..].iter().zip(case["controls"].as_array().unwrap()) {
                let want = c["Cn"].as_f64().unwrap();
                assert!(
                    (got - want).abs() <= of_controls,
                    "{more:?} {deg}: {got} {want}"
                );
            }
            assert_eq!(yaw.len(), 5);
            let mut want = vec![case["derivatives"]["Clp"].as_f64().unwrap()];
            for c in case["controls"].as_array().unwrap() {
                want.push(c["Cl"].as_f64().unwrap());
            }
            assert_eq!(cells.len(), want.len());
            // Per degree: of the ailerons', the strongest.
            let peak = want[1..].iter().fold(0.0_f64, |m, x| m.max(x.abs()));
            for (i, (got, want)) in cells.iter().zip(&want).enumerate() {
                let got: f64 = got.parse().unwrap();
                let scale = if i == 0 { want.abs() } else { peak };
                let off = (got - want).abs() / scale;
                assert!(
                    off <= bound,
                    "{more:?} {deg} deg, column {i}: {got} {want} {off:.5}"
                );
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3010: from 0 deg to past stall, `Clp` and the controls' columns are the central differences of the
/// rolling moment of the strips' lift, solved again at roll rates and
/// deflections of both signs, worked out here from the forces' vectors about
/// the stability axis; the JSON has the CSV's numbers. So are `Cnp` and the
/// `Cn_d` columns (T3703) those of the yawing moment, with the strips' profile
/// and induced drag along the flow that each strip meets in the roll and its
/// lift at a right angle to that flow.
#[test]
fn the_damping_past_stall_is_the_differences() {
    let dir = scratch("autorotation");
    let args = ["test.avl", "--alpha", "0:20:11", "--damping"];
    let (code, csv, err) = run(&dir, &args);
    assert_eq!(code, Some(0), "{err}");
    let (_, text, _) = run(&dir, &[&args[..], &["--json"]].concat());
    let v: Value = serde_json::from_str(&text).unwrap();
    // The other columns are those without the option.
    let (_, plain, _) = run(&dir, &args[..3]);
    for (with, without) in csv.lines().zip(plain.lines()) {
        let with: Vec<&str> = with.split(',').collect();
        assert_eq!([&with[..7], &with[19..]].concat().join(","), without);
    }

    let alphas: Vec<f64> = (0..11).map(|k| f64::from(2 * k)).collect();
    let want = library(&dir, &alphas, 0.0, 0.0, 0.0);
    let case = volar_io::case::load(&dir.join("test.avl")).unwrap();
    let (file, mesh) = (&case.avl, &want.mesh);
    let xyz = file.header.xyz_ref;
    let prep = Prepared::new(file, mesh, 0.0, xyz, xyz).unwrap();
    let camber = prep.strip_camber(mesh).unwrap();
    let tight = DecamberOptions {
        tolerance: 1e-13,
        ..DecamberOptions::default()
    };
    let names = ["flap", "aileron", "elevator", "rudder"];
    let mut signs = [0; 2];
    let mut checked = 0;
    let weights = strip_weights(file).unwrap();
    let mut with_roll = Vec::new();
    let yaws = cells_from(&csv, "Cnp", "Clr");
    for (k, (cells, yaw)) in cells_from(&csv, "Clp", "Cnp").iter().zip(&yaws).enumerate() {
        let row = &v["points"][k];
        let cells: Vec<f64> = cells.iter().map(|c| c.parse().unwrap()).collect();
        assert_eq!(row["Clp"].as_f64(), Some(cells[0]));
        assert_eq!(row["Cl_d"].as_object().unwrap().len(), 4);
        for (name, cell) in names.iter().zip(&cells[1..]) {
            assert_eq!(row["Cl_d"][name].as_f64(), Some(*cell));
        }
        let yaw: Vec<f64> = yaw.iter().map(|c| c.parse().unwrap()).collect();
        assert_eq!(row["Cnp"].as_f64(), Some(yaw[0]));
        assert_eq!(row["Cn_d"].as_object().unwrap().len(), 4);
        for (name, cell) in names.iter().zip(&yaw[1..]) {
            assert_eq!(row["Cn_d"][name].as_f64(), Some(*cell));
        }
        let start = &want.sweep.points[k].solution.as_ref().unwrap().delta;
        let alpha = alphas[k].to_radians();
        let (sa, ca) = alpha.sin_cos();
        // The stability axes in the file's: along the wind, and the lift's.
        let (xs, zs) = ([ca, 0.0, sa], [-sa, 0.0, ca]);
        let moments = |rate: f64, control: Option<usize>, deg: f64| -> Option<[f64; 2]> {
            let w = -2.0 * rate / file.header.bref;
            let mut delcon = vec![0.0; mesh.n_controls];
            if let Some(c) = control {
                delcon[c] = deg;
            }
            let at = volar_aero::OperatingPoint {
                alpha,
                beta: 0.0,
                wrot: volar_geom::Vec3::new(w * xs[0], 0.0, w * xs[2]),
                delcon,
                mach: 0.0,
                xyz_ref: xyz,
                cdref: 0.0,
            };
            let cl0 = prep.strip_cl0(mesh, &at, &[]);
            let s = camber.matrix(mesh, volar_aero::vinfab(alpha, 0.0).v, at.wrot);
            let d = volar_aero::decamber::decamber(&cl0, &s, &want.sections, start, tight).ok()?;
            let profile = volar_cli::decambered::strip_drag(&want.sections, &weights, &d);
            let induced = volar_cli::decambered::strip_induced_drag((file, mesh), &d.cl, 0.0);
            let (mut sum, mut turn) = (0.0, 0.0);
            for (i, (cl, s)) in d.cl.iter().zip(&mesh.strips).enumerate() {
                let lift = cl * s.chord * s.width;
                let (ny, nz) = (s.trefftz_normal_y, s.trefftz_normal_z);
                let f = [0, 1, 2].map(|i| lift * (nz * zs[i] + if i == 1 { ny } else { 0.0 }));
                let r = [
                    s.le.x + 0.25 * s.chord - xyz[0],
                    s.le.y - xyz[1],
                    s.le.z - xyz[2],
                ];
                let m = [r[1] * f[2] - r[2] * f[1], r[0] * f[1] - r[1] * f[0]];
                sum += m[0] * xs[0] + m[1] * xs[2];
                // The roll turns the flow by w (r x xs): the lift, still at a
                // right angle to it, leans along the wind by as much as the
                // flow comes along the lift's own direction.
                let away =
                    [r[1] * xs[2], r[2] * xs[0] - r[0] * xs[2], -r[1] * xs[0]].map(|x| w * x);
                let normal = [0, 1, 2].map(|i| nz * zs[i] + if i == 1 { ny } else { 0.0 });
                let lean: f64 = (0..3).map(|i| away[i] * normal[i]).sum();
                let cd = induced[i] + profile[i].unwrap_or(0.0);
                let area = s.chord * s.width;
                let f = [0, 1, 2]
                    .map(|i| area * (cl * (normal[i] - lean * xs[i]) + cd * (xs[i] + away[i])));
                let (mx, mz) = (r[1] * f[2] - r[2] * f[1], r[0] * f[1] - r[1] * f[0]);
                turn += mx * zs[0] + mz * zs[2];
            }
            Some([sum, turn].map(|m| -m / (file.header.sref * file.header.bref)))
        };
        let difference = |h: f64, at: &dyn Fn(f64) -> Option<[f64; 2]>| {
            let (more, less) = (at(h)?, at(-h)?);
            Some([0, 1].map(|i| (more[i] - less[i]) / (2.0 * h)))
        };
        let clp = difference(1e-5, &|h| moments(h, None, 0.0));
        let mut all = vec![clp];
        all.extend((0..4).map(|c| difference(1e-3, &|h| moments(0.0, Some(c), h))));
        let all: Vec<_> = all.into_iter().enumerate().collect();
        let all = all
            .into_iter()
            .map(|(i, both)| both.unwrap_or_else(|| panic!("{} deg, {i}: no solution", alphas[k])));
        let all: Vec<[f64; 2]> = all.collect();
        with_roll.push(cells[2] * yaw[2] > 0.0);
        let most = yaw[1..].iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        for (i, (got, want)) in yaw.iter().zip(&all).enumerate() {
            let scale = if i == 0 { got.abs().max(0.1) } else { most };
            assert!(
                (got - want[1]).abs() <= 1e-6 * scale,
                "{} deg, yaw column {i}: {got} {}",
                alphas[k],
                want[1]
            );
            checked += 1;
        }
        // Of the state's stronger controls.
        let peak = cells[1..].iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        for (i, (got, [want, _])) in cells.iter().zip(all).enumerate() {
            let scale = if i == 0 { got.abs().max(0.1) } else { peak };
            assert!(
                (got - want).abs() <= 1e-6 * scale,
                "{} deg, column {i}: {got} {want}",
                alphas[k]
            );
            checked += 1;
        }
        signs[usize::from(cells[0] > 0.0)] += 1;
    }
    assert_eq!(checked, 110);
    // Up to 10 deg the ailerons turn the nose away from the roll they give. Past
    // stall, but at 16 deg, they roll the other way and turn the nose as before,
    // so towards the wing that drops: the start of a spin.
    let spin: Vec<bool> = (0..11).map(|k| k >= 6 && k != 8).collect();
    assert_eq!(with_roll, spin);
    assert!(signs[0] >= 5 && signs[1] >= 2, "{signs:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3706: `Clr` and `Cnr` are the central differences of the strips' moments,
/// solved again at yaw rates of both signs: a strip in a faster wind holds its
/// circulation to its polar times that speed, its lift and induced drag go with
/// the circulation and its profile drag with the square of the speed. Up and
/// down the stall, and the yaw damps itself at every angle.
#[test]
fn the_yaw_rates_moments_are_the_differences() {
    let dir = scratch("yaw-rate");
    let args = ["test.avl", "--alpha", "0:20:11", "--damping"];
    let (code, csv, err) = run(&dir, &args);
    assert_eq!(code, Some(0), "{err}");
    let (_, text, _) = run(&dir, &[&args[..], &["--json"]].concat());
    let v: Value = serde_json::from_str(&text).unwrap();
    let alphas: Vec<f64> = (0..11).map(|k| f64::from(2 * k)).collect();
    let want = library(&dir, &alphas, 0.0, 0.0, 0.0);
    let case = volar_io::case::load(&dir.join("test.avl")).unwrap();
    let (file, mesh) = (&case.avl, &want.mesh);
    let xyz = file.header.xyz_ref;
    let prep = Prepared::new(file, mesh, 0.0, xyz, xyz).unwrap();
    let camber = prep.strip_camber(mesh).unwrap();
    let weights = strip_weights(file).unwrap();
    let tight = DecamberOptions {
        tolerance: 1e-13,
        ..DecamberOptions::default()
    };
    type V = [f64; 3];
    let cross = |a: V, b: V| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let rows = cells_from(&csv, "Clr", "message");
    assert_eq!(rows.len(), 11);
    for (k, cells) in rows.iter().enumerate() {
        let cells: Vec<f64> = cells.iter().map(|c| c.parse().unwrap()).collect();
        assert_eq!(cells.len(), 2);
        for (name, cell) in ["Clr", "Cnr"].iter().zip(&cells) {
            assert_eq!(v["points"][k][name].as_f64(), Some(*cell));
        }
        let start = &want.sweep.points[k].solution.as_ref().unwrap().delta;
        let alpha = alphas[k].to_radians();
        let (sa, ca) = alpha.sin_cos();
        let (xs, zs) = ([ca, 0.0, sa], [-sa, 0.0, ca]);
        let moments = |rate: f64| -> [f64; 2] {
            // The nose goes right: a turn about the axis down.
            let turn = zs.map(|z| -2.0 * rate / file.header.bref * z);
            let arm = |s: &volar_geom::mesh::Strip| {
                [
                    s.le.x + 0.25 * s.chord - xyz[0],
                    s.le.y - xyz[1],
                    s.le.z - xyz[2],
                ]
            };
            let flow = |s: &volar_geom::mesh::Strip| {
                let away = cross(arm(s), turn);
                [0, 1, 2].map(|i| xs[i] + away[i])
            };
            let speeds: Vec<f64> = (mesh.strips.iter())
                .map(|s| dot(flow(s), flow(s)).sqrt())
                .collect();
            let at = volar_aero::OperatingPoint {
                alpha,
                beta: 0.0,
                wrot: volar_geom::Vec3::new(turn[0], turn[1], turn[2]),
                delcon: vec![0.0; mesh.n_controls],
                mach: 0.0,
                xyz_ref: xyz,
                cdref: 0.0,
            };
            // Each polar at its strip's speed.
            let sections: Vec<Option<StripSection>> = (want.sections.iter().zip(&speeds))
                .map(|(section, u)| {
                    let section = section.as_ref()?;
                    let (mut polar, mut curve) = (section.polar.clone(), section.curve);
                    polar.cl.iter_mut().for_each(|cl| *cl *= u);
                    curve.slope *= u;
                    Some(StripSection::with_curve(polar, curve).unwrap())
                })
                .collect();
            let cl0 = prep.strip_cl0(mesh, &at, &[]);
            let s = camber.matrix(mesh, volar_aero::vinfab(alpha, 0.0).v, at.wrot);
            let d = volar_aero::decamber::decamber(&cl0, &s, &sections, start, tight).unwrap();
            let profile = volar_cli::decambered::strip_drag(&sections, &weights, &d);
            let induced = strip_induced_drag((file, mesh), &d.cl, 0.0);
            let (mut roll, mut yaw) = (0.0, 0.0);
            for (i, s) in mesh.strips.iter().enumerate() {
                let (u, r, flow) = (speeds[i], arm(s), flow(s));
                let (ny, nz) = (s.trefftz_normal_y, s.trefftz_normal_z);
                let span = [ny * sa, nz, -ny * ca];
                let area = s.chord * s.width;
                let lift = cross(flow, span).map(|x| x * d.cl[i] * area);
                let cd = profile[i].unwrap_or(0.0) * u + induced[i] / u;
                let drag = flow.map(|x| x * cd * area);
                roll += dot(cross(r, lift), xs);
                yaw += dot(cross(r, lift), zs) + dot(cross(r, drag), zs);
            }
            [roll, yaw].map(|m| -m / (file.header.sref * file.header.bref))
        };
        let h = 1e-5;
        let (more, less) = (moments(h), moments(-h));
        for (i, got) in cells.iter().enumerate() {
            let want = (more[i] - less[i]) / (2.0 * h);
            assert!(
                (got - want).abs() <= 1e-6 * want.abs(),
                "{} deg, column {i}: {got} {want}",
                alphas[k]
            );
        }
        assert!(cells[0] > 0.0 && cells[1] < 0.0, "{cells:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3708: the least angle past which `Clp` is above 0 and the ailerons roll the
/// other way than below stall, and at how many larger angles they do not, from
/// the printed columns: the lines on stderr and the JSON. A rudder, whose weak
/// roll changes its sign without stall, has no line, nor has a sweep below
/// stall; the order of the angles changes nothing.
#[test]
fn the_angles_where_the_rolls_turn_round() {
    let dir = scratch("reversals");
    let reversals = |alphas: &str| {
        let args = ["test.avl", alphas, "--control=elevator=0", "--damping"];
        let (_, csv, err) = run(&dir, &args);
        let (_, text, _) = run(&dir, &[&args[..], &["--json"]].concat());
        let v: Value = serde_json::from_str(&text).unwrap();
        let said: Vec<String> = err
            .lines()
            .filter(|l| l.contains("drives itself") || l.contains("rolls the other way"))
            .map(|l| l.strip_prefix("volar stall: ").unwrap().to_string())
            .collect();
        (csv, said, v["roll_reversals"].clone())
    };
    let (csv, said, json) = reversals("--alpha=0:20:21");
    let column = |name: &str| -> Vec<f64> {
        let head: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
        let at = head.iter().position(|h| *h == name).unwrap();
        let rows = csv.lines().skip(1);
        rows.map(|l| l.split(',').nth(at).unwrap().parse().unwrap())
            .collect()
    };
    let turned = |name: &str, below: f64| -> Value {
        let other: Vec<bool> = column(name).iter().map(|x| x * below < 0.0).collect();
        let from = other.iter().position(|o| *o).unwrap();
        let except = other[from..].iter().filter(|o| !**o).count();
        json!({"alpha": from as f64, "except": except})
    };
    let (damping, aileron) = (turned("Clp", -1.0), turned("Cl_d(aileron)", 1.0));
    assert_eq!(damping, json!({"alpha": 13.0, "except": 1}));
    assert_eq!(aileron, json!({"alpha": 12.0, "except": 1}));
    let want = json!({"Clp": damping, "Cl_d": {"aileron": aileron}});
    assert_eq!(json, want);
    // The rudder's does change its sign, below stall.
    let rudder = column("Cl_d(rudder)");
    assert!(rudder[0] < 0.0 && rudder[8] > 0.0);
    let lines = [
        "a roll drives itself (Clp above 0) from alpha 13.0000 deg on, but for one larger angle \
         given",
        "aileron rolls the other way than below stall from alpha 12.0000 deg on, but for one \
         larger angle given",
    ];
    assert_eq!(said, lines);

    // Every larger angle agrees; one state from below is enough.
    let (_, said, json) = reversals("--alpha=0:14:15");
    assert_eq!(json["Clp"], json!({"alpha": 13.0, "except": 0}));
    assert!(
        said.len() == 2 && said.iter().all(|l| l.ends_with(" deg on")),
        "{said:?}"
    );
    // The same angles on the way back down.
    let (_, back, turned) = reversals("--alpha=0:14:15,13:0:14");
    assert_eq!(turned["Cl_d"]["aileron"]["alpha"], json!(12.0));
    assert_eq!(back.len(), 2);
    // Below stall, and from a stalled angle on alone: nothing to say.
    for alphas in ["--alpha=0:10:11", "--alpha=14:16:3"] {
        let (_, said, json) = reversals(alphas);
        assert_eq!(
            (said, json),
            (vec![], json!({"Clp": null, "Cl_d": {}})),
            "{alphas}"
        );
    }
    let (_, text, err) = run(&dir, &["test.avl", "--alpha=0:14:15", "--json"]);
    assert!(
        !text.contains("roll_reversals") && !err.contains("Clp"),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3706: without stall and with polars of the lattice's own lift and no drag
/// `Clr` and `Cnr` are `volar derivs`', whose near field has the downwash at
/// another angle: 0.2% and 1.8% at 0 deg, 1.9% and 3.9% at 12 deg.
#[test]
fn the_yaw_rate_below_stall_is_the_derivatives() {
    let dir = scratch("yaw-rate-below");
    let mut line = "re,mach,alpha,cl,cd,cm\n".to_string();
    for deg in -30..=60_i32 {
        let a = f64::from(if deg > 50 { 100 - deg } else { deg });
        let cl = 2.0 * std::f64::consts::PI * a.to_radians().sin();
        line += &format!("1e6,0,{deg},{cl},0,0\n");
    }
    std::fs::write(dir.join("line.csv"), line).unwrap();
    let side = std::fs::read_to_string(dir.join("stall.polars")).unwrap();
    let side = side.replace("stall.csv", "line.csv");
    std::fs::write(dir.join("line.polars"), side).unwrap();
    let held = "--control=elevator=0";
    let args = ["test.avl", "--polars=line.polars", "--alpha=0,6,12", held];
    let (code, csv, err) = run(&dir, &[&args[..], &["--damping"]].concat());
    assert_eq!(code, Some(0), "{err}");
    let rows = cells_from(&csv, "Clr", "message");
    let bounds = [[0.002, 0.018], [0.008, 0.019], [0.019, 0.039]];
    for ((cells, deg), bounds) in rows.iter().zip([0, 6, 12]).zip(bounds) {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["derivs", "test.avl", "--json", held])
            .arg(format!("--alpha={deg}"))
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        for ((name, cell), bound) in ["Clr", "Cnr"].iter().zip(cells).zip(bounds) {
            let want = v["cases"][0]["derivatives"][name].as_f64().unwrap();
            let off = (cell.parse::<f64>().unwrap() / want - 1.0).abs();
            assert!(off <= bound, "{name} at {deg} deg: {cell} {want} {off:.5}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3010: an unsolved state's cells are empty (null in the JSON), a control
/// with a flap table has its column too (T3019), half an airplane is
/// refused, and the page's numbers are the command's.
#[test]
fn the_dampings_edges() {
    let dir = scratch("damping-edges");
    let args = ["test.avl", "--alpha", "0,28,0", "--damping"];
    let (code, csv, _) = run(&dir, &args);
    assert_eq!(code, Some(1));
    let row = csv.lines().nth(2).unwrap();
    let start = row.find(",\"").unwrap();
    assert!(
        row.starts_with("28,,") && row[..start].ends_with(",,,,,,,,,,,,,,,"),
        "{row}"
    );
    assert_eq!(row[..start].matches(',').count(), 18);
    let (_, text, _) = run(&dir, &[&args[..], &["--json"]].concat());
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["points"][1]["Clp"], Value::Null);
    let none = json!({"aileron": null, "elevator": null, "flap": null, "rudder": null});
    assert_eq!(v["points"][1]["Cl_d"], none);
    assert_eq!(v["points"][1]["Cnp"], Value::Null);
    assert_eq!(v["points"][1]["Cn_d"], none);
    assert!(v["points"][1]["Clr"].is_null() && v["points"][1]["Cnr"].is_null());
    assert!(v["points"][2]["Clp"].as_f64().unwrap() < -0.5);

    // The flap table's own model: a flap that moves both sides rolls nothing.
    let flaps = workspace_root().join("tests/data/flap-tables");
    let args = ["wing.avl", "--alpha", "0,5", "--damping"];
    let (code, csv, err) = run(&flaps, &args);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(
        csv.lines().next(),
        Some(
            "alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,Clp,Cl_d(flap),Cnp,Cn_d(flap),Clr,Cnr,message"
        )
    );
    assert!(!err.contains("Cl_d"), "{err}");
    let (_, text, _) = run(&flaps, &[&args[..], &["--json"]].concat());
    let v: Value = serde_json::from_str(&text).unwrap();
    let rolls = v["points"][1]["Cl_d"]["flap"].as_f64().unwrap();
    assert!(rolls.abs() < 1e-14, "{rolls}");
    let yaws = v["points"][1]["Cn_d"]["flap"].as_f64().unwrap();
    assert!(yaws.abs() < 1e-14, "{yaws}");
    assert!(v["points"][1]["Clp"].as_f64().unwrap() < 0.0);

    let text = std::fs::read_to_string(dir.join("test.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    for sym in ["1", "-1"] {
        let new = format!("\n {sym}       0       0.0\n");
        let half = text.replace("\n 0       0       0.0\n", &new);
        assert_ne!(half, text);
        std::fs::write(
            dir.join("half.avl"),
            half.replace("\nYDUPLICATE\n0.0\n", "\n"),
        )
        .unwrap();
        std::fs::copy(dir.join("test.run"), dir.join("half.run")).unwrap();
        let args = [
            "half.avl",
            "--polars=stall.polars",
            "--alpha=0",
            "--damping",
            "-q",
        ];
        let (code, out, err) = run(&dir, &args);
        assert_eq!((code, out.as_str()), (Some(1), ""));
        assert_eq!(
            err,
            format!(
                "volar stall: run case 1 of half.avl: the roll damping needs both halves of the \
                 airplane, and the file has one and its image (iYsym {sym})\n"
            )
        );
    }

    let page = volar_testdata::doc_text("docs/stall.md");
    let args = ["test.avl", "--alpha", "0:20:5", "--damping"];
    let (_, csv, _) = run(&dir, &args);
    let mut table = String::new();
    let all = cells_from(&csv, "Clp", "Cnp");
    let all = all.iter().zip(cells_from(&csv, "Cnp", "Clr"));
    let rates = cells_from(&csv, "Clr", "message");
    for (k, ((cells, yaws), deg)) in all.zip([0, 5, 10, 15, 20]).enumerate() {
        let yaws = &yaws;
        let of = |cells: &[String]| [0, 2].map(|i| cells[i].parse::<f64>().unwrap());
        let ([clp, aileron], [cnp, yaw]) = (of(cells), of(yaws));
        let [clr, cnr] = [0, 1].map(|i| rates[k][i].parse::<f64>().unwrap());
        table += &format!("| {deg} | {clp:.3} | {aileron:.5} | {cnp:.3} | {yaw:.5} ");
        table += &format!("| {clr:.3} | {cnr:.3} |\n");
    }
    assert!(page.contains(&table), "{table}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3060, T3181: with polars of the lattice sections' own slope, `Cm` is
/// `volar solve --polars`' with the same side file to 0.004 of the moments'
/// scale (one Cref) up to 6 degrees and 0.008 at 12, whatever the polar's cm,
/// which both count once (T3171). With a cm in the polar every strip adds it,
/// and about another point the lift's and drag's arms are other ones (0.0085
/// and 0.0145 there). T3184: a deflected control's own section moment, which
/// `solve` keeps from the lattice, is in `stall`'s too, and so is the camber's
/// of a strip without a polar.
#[test]
fn the_pitching_moment_below_stall_is_the_lattices() {
    let dir = scratch("pitch");
    let side = std::fs::read_to_string(dir.join("stall.polars")).unwrap();
    for (name, cm) in [("flat", 0.0), ("nose", -0.05)] {
        let mut line = "re,mach,alpha,cl,cd,cm\n".to_string();
        for deg in -30..=60_i32 {
            let a = f64::from(if deg > 50 { 100 - deg } else { deg });
            let cl = 2.0 * std::f64::consts::PI * a.to_radians().sin();
            line += &format!("1e6,0,{deg},{cl},0,{cm}\n");
        }
        std::fs::write(dir.join(format!("{name}.csv")), line).unwrap();
        let side = side.replace("stall.csv", &format!("{name}.csv"));
        std::fs::write(dir.join(format!("{name}.polars")), side).unwrap();
    }
    // The sample's case with a velocity, for the strips' Reynolds numbers.
    let run_file = workspace_root().join("tests/data/polars/test.run");
    std::fs::copy(run_file, dir.join("test.run")).unwrap();
    let run_file = std::fs::read_to_string(dir.join("test.run")).unwrap();
    let run_file = run_file.replace("\r\n", "\n");
    assert!(
        run_file.contains("X_cg      =  0.500000") && run_file.contains("Z_cg      =   0.00000")
    );
    std::fs::write(
        dir.join("aft.run"),
        run_file
            .replace("X_cg      =  0.500000", "X_cg      =  0.900000")
            .replace("Z_cg      =   0.00000", "Z_cg      =   0.30000"),
    )
    .unwrap();
    let alphas = [-4.0, 0.0, 2.0, 6.0, 12.0];
    let mut all = Vec::new();
    // The near field's lift, which is not quite the far field's, has a longer
    // arm about the third point.
    for (more, bounds) in [
        (&["--control=elevator=0"][..], [0.004, 0.008]),
        (
            &["--control=elevator=-4", "--control=flap=6"],
            [0.004, 0.008],
        ),
        (
            &["--control=elevator=-4", "--control=flap=6", "--mach=0.5"],
            [0.005, 0.0095],
        ),
        (&["--control=elevator=0", "--run=aft.run"], [0.0085, 0.012]),
    ] {
        let stall = |side: &str| -> Vec<f64> {
            let args = [
                "test.avl",
                "--alpha=-4,0,2,6,12",
                "--json",
                "--polars",
                side,
            ];
            let (code, text, err) = run(&dir, &[&args[..], more].concat());
            assert_eq!(code, Some(0), "{err}");
            let v: Value = serde_json::from_str(&text).unwrap();
            let points = v["points"].as_array().unwrap().iter();
            points.map(|p| p["Cm"].as_f64().unwrap()).collect()
        };
        let (flat, nose) = (stall("flat.polars"), stall("nose.polars"));
        for (k, deg) in alphas.iter().enumerate() {
            let solve = |side: &[&str]| -> Value {
                let out = Command::cargo_bin("volar")
                    .unwrap()
                    .current_dir(&dir)
                    .args(["solve", "test.avl", "--json", "-q"])
                    .arg(format!("--alpha={deg}"))
                    .args(more)
                    .args(side)
                    .output()
                    .unwrap();
                let err = String::from_utf8_lossy(&out.stderr);
                assert_eq!(out.status.code(), Some(0), "{err}");
                let mut v: Value = serde_json::from_slice(&out.stdout).unwrap();
                v["cases"][0].take()
            };
            let cm = |case: &Value| case["totals"]["Cm"].as_f64().unwrap();
            let case = &solve(&[]);
            // Sref 8, Cref 1.
            let mut turned = 0.0;
            for s in case["surfaces"].as_array().unwrap() {
                let fin = s["name"].as_str().unwrap().contains("V-stab");
                for r in s["strips"].as_array().unwrap() {
                    let of = |key: &str| r[key].as_f64().unwrap();
                    let size = of("area") * of("chord") / 8.0;
                    turned += if fin { 0.0 } else { -0.05 * size };
                }
            }
            let what = format!("{more:?} {deg} deg");
            let bound = bounds[usize::from(*deg > 6.0)];
            for (stall, side) in [(&flat, "flat.polars"), (&nose, "nose.polars")] {
                let want = cm(&solve(&["--polars", side]));
                let off = (stall[k] - want).abs();
                assert!(off <= bound, "{what} {side}: {} {want}", stall[k]);
            }
            // The wing's dihedral takes 2% of the turn about the y axis.
            let added = nose[k] - flat[k];
            assert!(
                (added / turned - 1.0).abs() <= 0.02,
                "{what}: {added} {turned}"
            );
        }
        all.push(flat);
    }
    // The three states are far apart, so that the bound means something.
    for k in 0..alphas.len() {
        assert!((all[0][k] - all[1][k]).abs() > 0.1, "{all:?}");
        assert!((all[0][k] - all[2][k]).abs() > 0.1, "{all:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3188: a setup's force options change nothing of the table, as
/// docs/stall.md says, though they change the solve at the same state;
/// so `volar stall` takes none of them.
#[test]
fn the_force_options_do_not_apply() {
    use volar_aero::{ForceOptions, NearField};
    let dir = workspace_root().join("tests/data/flap-tables");
    let avl = dir.join("wing.avl");
    let file =
        volar_io::avl::parse_avl(&volar_testdata::doc_text("tests/data/flap-tables/wing.avl"))
            .unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    let side = dir.join("wing.polars");
    let read = volar_cli::strip_polars::read_polars_with_flaps(&side, &file, &avl).unwrap();
    let xyz = file.header.xyz_ref;
    let point = volar_aero::OperatingPoint {
        alpha: 0.1,
        beta: 0.0,
        wrot: volar_geom::Vec3::ZERO,
        delcon: vec![10.0],
        mach: 0.3,
        xyz_ref: xyz,
        cdref: 0.0,
    };
    let plain = Prepared::new(&file, &mesh, 0.3, xyz, xyz).unwrap();
    let options = ForceOptions {
        trailing_legs: true,
        viscous: false,
        near_field: NearField::Total,
    };
    let other = Prepared::new(&file, &mesh, 0.3, xyz, xyz)
        .unwrap()
        .with_force_options(options);
    // On this flat, untapered wing the forces of a vortex's two trailing
    // legs cancel but in a roll, which gives them different velocities.
    let rolling = volar_aero::OperatingPoint {
        wrot: volar_geom::Vec3::new(0.1, 0.0, 0.0),
        ..point.clone()
    };
    let solved = |p: &Prepared| p.solve(&file, &mesh, &rolling, &[]).unwrap();
    let [a, b] = [&plain, &other].map(|p| solved(p).totals.loads.cf[1]);
    assert!((a - b).abs() > 1e-4, "{a} {b}");
    let re = vec![1e6; mesh.strips.len()];
    let tables = [&plain, &other].map(|prep| {
        let (of, polars) = ((&file, &mesh), (&read.span, &read.flaps[..]));
        let alphas = [0.0, 0.1, 0.3];
        let all = StallWanted {
            induced: true,
            other_drag: None,
            unit_lift_speed: None,
            own_speed: None,
            damping: true,
            autorotation: true,
            faster_rolls: true,
            cm_zero: None,
            stops: None,
            also_held: false,
            refine: false,
            at_cl: &[],
            at_speed: &[],
        };
        let t = volar_cli::stall_table::stall_table(prep, of, polars, &re, &point, &alphas, all)
            .unwrap();
        t.csv(&alphas)
    });
    assert!(tables[0].lines().count() == 4 && tables[0] == tables[1]);
    for option in ["--trailing-legs", "--no-profile-drag", "--body-velocity"] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .args(["stall", avl.to_str().unwrap(), "--alpha=0", option])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        let said = String::from_utf8(out.stderr).unwrap();
        let want = format!("error: unexpected argument '{option}' found\n");
        assert!(said.starts_with(&want), "{said}");
    }
}

/// T3184: which strips' own moments `Cm` has beside the polars': on the wing
/// of tests/data/flap-tables with a cambered airfoil and its flap at 10
/// degrees, by hand to 1e-12, the flap's from the lattice where the side file
/// has no table for it, none where it has one, and a strip without a polar
/// its camber's too.
#[test]
fn a_flaps_moment_counts_once() {
    use volar_aero::camber::{camber_moment, control_moment};
    use volar_cli::decambered::{airplane_pitch, strip_drag, strip_moment};
    use volar_cli::stall_table::stall_table;
    let dir = workspace_root().join("tests/data/flap-tables");
    let text = std::fs::read_to_string(dir.join("wing.avl")).unwrap();
    let text = text
        .replace("\r\n", "\n")
        .replace("CONTROL\n", "NACA\n4412\nCONTROL\n");
    let file = volar_io::avl::parse_avl(&text).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    let read = volar_cli::strip_polars::read_polars_with_flaps(
        &dir.join("wing.polars"),
        &file,
        &dir.join("wing.avl"),
    )
    .unwrap();
    assert_eq!(read.flaps.len(), 1);
    let mach = 0.3;
    let xyz = file.header.xyz_ref;
    let point = volar_aero::OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: volar_geom::Vec3::ZERO,
        delcon: vec![10.0],
        mach,
        xyz_ref: xyz,
        cdref: 0.0,
    };
    let prep = Prepared::new(&file, &mesh, mach, xyz, xyz).unwrap();
    let reynolds = vec![1e6; mesh.strips.len()];
    let alphas = [0.0, 0.05, 0.1];
    let mut bare = read.span.clone();
    for sections in &mut bare.sections {
        sections.fill(None);
    }
    let beta = (1.0 - mach * mach).sqrt();
    let mut seen = Vec::new();
    for (span, flaps) in [
        (&read.span, &read.flaps[..]),
        (&read.span, &[]),
        (&bare, &[]),
    ] {
        let of = (&file, &mesh);
        let table = stall_table(
            &prep,
            of,
            (span, flaps),
            &reynolds,
            &point,
            &alphas,
            StallWanted::default(),
        )
        .unwrap();
        for (k, alpha) in alphas.iter().enumerate() {
            let d = table.sweep.points[k].solution.as_ref().unwrap();
            let induced = strip_induced_drag(of, &d.cl, mach);
            let weights = strip_weights(&file).unwrap();
            let profile = strip_drag(&table.sections, &weights, d);
            let drag: Vec<f64> = induced
                .iter()
                .zip(&profile)
                .map(|(i, p)| i + p.unwrap_or(0.0))
                .collect();
            let mut own = strip_moment(&table.sections, d);
            for (j, own) in own.iter_mut().enumerate() {
                if flaps.is_empty() {
                    *own += control_moment(&mesh, j, beta, &[10.0]);
                }
                if table.sections[j].is_none() {
                    assert_eq!(*own, control_moment(&mesh, j, beta, &[10.0]));
                    *own += camber_moment(&mesh, j, beta);
                }
            }
            let want = airplane_pitch(of, (&d.cl, &drag, &own), *alpha, xyz);
            let got = table.cm[k].unwrap();
            assert!((got - want).abs() <= 1e-12, "{k}: {got} {want}");
        }
        assert_eq!(
            table.sections.iter().all(Option::is_none),
            std::ptr::eq(span, &bare)
        );
        seen.push(table.cm[0].unwrap());
    }
    // The three differ by far more than round-off.
    assert!(
        (seen[0] - seen[1]).abs() > 0.005 && (seen[1] - seen[2]).abs() > 0.01,
        "{seen:?}"
    );
}

/// T3060: the strips' induced drag is the solve's `CDff`, on models with a
/// ground plane, half an airplane, several surfaces and a Mach number.
#[test]
fn the_induced_drag_is_the_far_fields() {
    for (name, mach) in [
        ("test", 0.0),
        ("b737", 0.6),
        ("vanilla", 0.0),
        ("supra", 0.0),
        ("half", 0.0),
        ("ground", 0.0),
    ] {
        let path = runs_dir().join(match name {
            "half" | "ground" => "vanilla.avl".to_string(),
            _ => format!("{name}.avl"),
        });
        let mut file = volar_io::case::load(&path).unwrap().avl;
        match name {
            "half" => {
                file.header.iysym = 1;
                for s in &mut file.surfaces {
                    s.y_duplicate = None;
                }
            }
            "ground" => (file.header.izsym, file.header.zsym) = (1, -2.0),
            _ => {}
        }
        let mesh = Mesh::from_avl(&file, &runs_dir(), false).unwrap();
        let xyz = file.header.xyz_ref;
        let point = volar_aero::OperatingPoint {
            alpha: 0.07,
            beta: 0.0,
            wrot: volar_geom::Vec3::ZERO,
            delcon: vec![0.0; mesh.n_controls],
            mach,
            xyz_ref: xyz,
            cdref: 0.0,
        };
        let prep = Prepared::new(&file, &mesh, mach, xyz, xyz).unwrap();
        let want = prep
            .solve(&file, &mesh, &point, &vec![0.0; mesh.n_designs])
            .unwrap()
            .far_field
            .value
            .cd;
        let cl = prep.strip_cl0(&mesh, &point, &vec![0.0; mesh.n_designs]);
        let cd = strip_induced_drag((&file, &mesh), &cl, mach);
        let cd: Vec<Option<f64>> = cd.into_iter().map(Some).collect();
        let got = airplane_drag((&file, &mesh), &cd);
        assert!(
            (got - want).abs() <= 1e-12 * want.abs(),
            "{name}: {got} {want}"
        );
        assert!(want > 1e-3, "{name}: {want}");
    }
}

/// T3485: the largest lift at the least, the largest or the only one of the
/// angles given is named on stderr and in the JSON, whatever their order, by
/// the largest CL of the table's own rows; not where the lift falls on both
/// sides of it, nor where the angle past it has no solution.
#[test]
fn the_largest_lift_at_an_end_of_the_angles() {
    let d = scratch("ends");
    let mut seen = Vec::new();
    for alphas in [
        "0:20:5",
        "0:8:5",
        "12:20:5",
        "8:0:5",
        "20:12:5",
        "0:8:5,6:0:4",
        "0:20:5,16:0:5",
        "4",
        "4,4",
        "-4:4:3",
        "0,8,60",
        "8,60",
    ] {
        let alphas = &*format!("--alpha={alphas}");
        let of = |more: &[&str]| run(&d, &[&["test.avl", alphas], more].concat());
        let (_, csv, err) = of(&[]);
        let rows: Vec<(f64, Option<f64>)> = (csv.lines().skip(1))
            .map(|l| {
                let mut cells = l.split(',').map(|c| c.parse().ok());
                (cells.next().unwrap().unwrap(), cells.next().unwrap())
            })
            .collect();
        let mut top = (0.0, f64::NEG_INFINITY);
        for (alpha, cl) in &rows {
            if let Some(cl) = cl.filter(|cl| *cl > top.1) {
                top = (*alpha, cl);
            }
        }
        let below = rows.iter().any(|r| r.0 < top.0);
        let past = rows.iter().any(|r| r.0 > top.0);
        let want = match (below, past) {
            (true, true) => None,
            (false, true) => Some(("least", "below it")),
            (true, false) => Some(("largest", "past it")),
            (false, false) => Some(("only", "at another")),
        };
        let lines: Vec<&str> = err
            .lines()
            .filter(|l| l.contains("may be larger"))
            .collect();
        let line = want.map(|(end, beyond)| {
            format!(
                "volar stall: the largest CL is at the {end} angle given and may be larger {beyond}"
            )
        });
        assert_eq!(lines, line.iter().collect::<Vec<_>>(), "{alphas}: {err}");
        let v: Value = serde_json::from_str(&of(&["--json"]).1).unwrap();
        let key = v.get("CLmax_at_end").and_then(Value::as_str);
        assert_eq!(key, want.map(|w| w.0), "{alphas}");
        seen.push(key.map(str::to_string));
    }
    let seen: Vec<Option<&str>> = seen.iter().map(Option::as_deref).collect();
    let (least, largest, only) = (Some("least"), Some("largest"), Some("only"));
    assert_eq!(
        seen,
        [
            None, largest, least, largest, least, largest, None, only, only, largest, None, least
        ]
    );
    let _ = std::fs::remove_dir_all(d);
}
