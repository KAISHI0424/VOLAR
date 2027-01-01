//! T882: `volar locus FILE.avl` writes, byte for byte,
//! `volar_dyn::locus::locus_table` of `root_locus` (speed), `level_speed_locus`
//! (`--level`) and `mass_locus` (`--mass`) about the system
//! `volar_cli::dynamics::session_systems` builds (the one `volar modes` uses),
//! and refuses bad sweeps with exact messages. T3174: `--loop` writes the one
//! of `gain_locus`.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::json;
use volar_cli::cli::{Sweep, sweep_arg};
use volar_cli::dynamics::{CaseSystem, Loaded, Outcome, session_systems};
use volar_dyn::eigen::{eigenmodes, eigenvalues};
use volar_dyn::locus::{
    gain_locus, lagged_gain_locus, level_speed_locus, locus_table, mass_locus, root_locus,
    sweep_inputs, washed_gain_locus,
};
use volar_dyn::names::{ModeName, mode_infos};
use volar_dyn::sysmat::{appmat, ip, sysmat};
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_io::run::tables::Parameter;
use volar_testdata::runs_dir;

/// T3176: what the program says without a sweep: all four.
const NO_SWEEP: &str = "error: the following required arguments were not provided:
  <--speed <FROM:TO:COUNT>|--mass <FROM:TO:COUNT>|--cg <FROM:TO:COUNT>|--loop <STATE=FROM:TO:COUNT>>

Usage: volar locus";

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

/// The configuration as `volar response` reads it, built here from the
/// library's own readers.
fn loaded(path: &Path) -> Loaded {
    let bytes = std::fs::read(path).unwrap();
    let dir = path.parent().unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, dir).unwrap();
    let run_path = companion_path(path, "run");
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(
        &std::fs::read(&run_path).unwrap(),
        &RunNames::new(&controls),
        &mut tables,
    );
    assert!(report.error.is_none());
    let mesh = Mesh::from_avl(&file, dir, latin1).unwrap();
    Loaded {
        file,
        mesh,
        run: RunFile::Read { tables, report },
        run_name: run_path.display().to_string(),
        unitl: Loaded::unitl_for(path),
        designs: Vec::new(),
        forces: volar_aero::ForceOptions::default(),
    }
}

fn case_system(path: &Path, case: usize) -> CaseSystem {
    let l = loaded(path);
    let mut out = session_systems(&l, &[case]).unwrap();
    assert_eq!(out.len(), 1);
    match out.remove(0) {
        (c, Outcome::System(cs)) => {
            assert_eq!(c, case);
            *cs
        }
        (_, Outcome::Skipped(lines)) => panic!("{lines:?}"),
    }
}

fn volar(args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .args(args)
        .output()
        .unwrap()
}

fn stdout_of(args: &[&str]) -> String {
    let out = volar(args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn sweeps_parse_and_space_evenly() {
    let s = sweep_arg("10:30:5").unwrap();
    assert_eq!(
        s,
        Sweep {
            from: 10.0,
            to: 30.0,
            count: 5
        }
    );
    assert_eq!(s.values(), [10.0, 15.0, 20.0, 25.0, 30.0]);
    // The last value is exactly TO, also where the steps round.
    let v = sweep_arg("0.1:0.7:7").unwrap().values();
    assert_eq!(v.len(), 7);
    assert_eq!(v[0], 0.1);
    assert_eq!(v[6], 0.7);
    for w in v.windows(2) {
        assert!((w[1] - w[0] - 0.1).abs() < 1e-15, "{w:?}");
    }
    // Downward sweeps and equal ends are allowed.
    assert_eq!(sweep_arg("3:1:3").unwrap().values(), [3.0, 2.0, 1.0]);
    assert_eq!(sweep_arg("-2:-2:2").unwrap().values(), [-2.0, -2.0]);
    assert_eq!(sweep_arg("1e1:2.5e1:2").unwrap().values(), [10.0, 25.0]);
    for (bad, msg) in [
        ("10:30", "must be FROM:TO:COUNT, such as 10:30:21"),
        ("10:30:5:1", "must be FROM:TO:COUNT, such as 10:30:21"),
        ("", "must be FROM:TO:COUNT, such as 10:30:21"),
        (
            "a:30:5",
            "must be FROM:TO:COUNT: \"a\" is not a finite number",
        ),
        (
            "10:inf:5",
            "must be FROM:TO:COUNT: \"inf\" is not a finite number",
        ),
        (
            "10::5",
            "must be FROM:TO:COUNT: \"\" is not a finite number",
        ),
        (
            "10:30:1",
            "must be FROM:TO:COUNT: the count \"1\" must be a whole number from 2 up",
        ),
        (
            "10:30:2.5",
            "must be FROM:TO:COUNT: the count \"2.5\" must be a whole number from 2 up",
        ),
        (
            "10:30:-3",
            "must be FROM:TO:COUNT: the count \"-3\" must be a whole number from 2 up",
        ),
    ] {
        assert_eq!(sweep_arg(bad), Err(msg.to_string()), "{bad}");
    }
}

#[test]
fn the_inputs_are_the_systems() {
    for file in ["plane.avl", "b737.avl"] {
        let cs = case_system(&sample(file), 1);
        // EXEC's stored state: alpha and CL as trimmed.
        assert_eq!(cs.inputs.parval, cs.parval);
        // (alpha / (pi/180) there, alpha * (180/pi) here.)
        let alpha = cs.parval[Parameter::Alpha as usize];
        assert!(
            (alpha - cs.alpha).abs() <= 1e-15 * cs.alpha.abs(),
            "{file}: {alpha} {}",
            cs.alpha
        );
        assert!(cs.parval[ip::CL] > 0.0, "{file}");
        assert_eq!(sysmat(&cs.inputs).unwrap(), cs.system, "{file}");
    }
}

#[test]
fn tables_match_the_library() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let cs = case_system(&path, 1);
    let inp = &cs.inputs;
    let v0 = inp.parval[ip::VEE];
    let m0 = inp.parval[ip::MASS];
    let speeds = Sweep {
        from: 10.0,
        to: 30.0,
        count: 5,
    }
    .values();
    let masses = Sweep {
        from: 0.5,
        to: 2.0,
        count: 4,
    }
    .values();
    for (args, want) in [
        (
            vec!["locus", p, "--speed", "10:30:5"],
            locus_table("velocity", &root_locus(inp, ip::VEE, &speeds).unwrap()),
        ),
        (
            vec!["locus", p, "--speed", "10:30:5", "--level"],
            locus_table("velocity", &level_speed_locus(inp, &speeds).unwrap()),
        ),
        (
            vec!["locus", p, "--mass", "0.5:2:4", "--case", "1", "-q"],
            locus_table("mass", &mass_locus(inp, &masses).unwrap()),
        ),
    ] {
        let got = stdout_of(&args);
        assert_eq!(got, want, "{args:?}");
        // A header pair, then a row per value.
        let rows = if args.contains(&"--mass") { 4 } else { 5 };
        assert_eq!(got.lines().count(), 2 + rows, "{args:?}");
    }
    // A sweep starting at the case's own speed (mass) starts with the
    // eigenvalues `volar modes` prints, in their order, bit for bit.
    let mut own = eigenvalues(&cs.system.a, v0, inp.bref, inp.unitl).unwrap();
    own.sort_by(volar_cli::modes_json::order);
    for (flag, x0) in [("--speed", v0), ("--mass", m0)] {
        let arg = format!("{x0:e}:{}:2", 2.0 * x0);
        let got = stdout_of(&["locus", p, flag, &arg]);
        let row: Vec<&str> = got.lines().nth(2).unwrap().split_whitespace().collect();
        assert_eq!(row.len(), 1 + 2 * own.len(), "{flag}");
        for (k, e) in own.iter().enumerate() {
            assert_eq!(row[1 + 2 * k], format!("{:.7e}", e.re), "{flag} {k}");
            assert_eq!(row[2 + 2 * k], format!("{:.7e}", e.im), "{flag} {k}");
        }
    }
}

#[test]
fn b737_mass_sweep_matches_the_library() {
    let path = sample("b737.avl");
    let cs = case_system(&path, 1);
    let masses = sweep_arg("50000:110000:4").unwrap().values();
    let want = locus_table("mass", &mass_locus(&cs.inputs, &masses).unwrap());
    let got = stdout_of(&["locus", path.to_str().unwrap(), "--mass", "50000:110000:4"]);
    assert_eq!(got, want);
    assert_eq!(got.lines().count(), 6);
}

/// `volar ARGS --json`.
fn json_of(args: &[&str]) -> serde_json::Value {
    serde_json::from_str(&stdout_of(&[args, &["--json", "-q"]].concat())).unwrap()
}

/// The names at `row` of the locus `v`, each checked to be of the one mode of
/// `modes` (value and name) with its eigenvalue; how many there are.
fn named_as(v: &serde_json::Value, row: usize, modes: &[(f64, f64, String)], what: &str) -> usize {
    let names = v["names"].as_array().unwrap();
    assert_eq!(2 * names.len() + 1, v["columns"].as_array().unwrap().len());
    let mut used = vec![false; modes.len()];
    for (k, column) in names.iter().enumerate() {
        let at = |c: &str| v["series"][format!("{c}{}", k + 1)][row].as_f64();
        let what = format!("{what}, row {row}, mode {}", k + 1);
        let (Some(re), Some(im)) = (at("re"), at("im")) else {
            assert!(column[row].is_null(), "{what}: a name without a value");
            continue;
        };
        let far = |m: &(f64, f64, String)| (m.0 - re).hypot(m.1 - im);
        let near = (0..modes.len()).min_by(|&a, &b| far(&modes[a]).total_cmp(&far(&modes[b])));
        let near = near.unwrap();
        assert!(far(&modes[near]) <= 1e-7 * re.hypot(im), "{what}");
        assert!(!used[near], "{what}: two columns of one mode");
        used[near] = true;
        assert_eq!(column[row], *modes[near].2, "{what}");
    }
    assert!(
        used.iter().all(|u| *u),
        "{what}, row {row}: a mode is missing"
    );
    used.len()
}

/// T3289: at a case's own speed, mass and a gain of zero, the names of
/// `volar locus --json` are those `volar modes --json` gives.
#[test]
fn the_names_are_those_of_volar_modes() {
    for (file, control) in [("bd.avl", "rudder"), ("b737.avl", "rudder")] {
        let path = sample(file);
        let p = path.to_str().unwrap();
        let all = json_of(&["modes", p]);
        let all = all["cases"].as_array().unwrap();
        assert!(!all.is_empty());
        for (n, theirs) in all.iter().enumerate() {
            let case = (n + 1).to_string();
            let modes: Vec<(f64, f64, String)> = theirs["modes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| {
                    let x = |k: &str| m[k].as_f64().unwrap();
                    (x("re"), x("im"), m["name"].as_str().unwrap().to_string())
                })
                .collect();
            let cs = case_system(&path, n + 1);
            let own = |i: usize| cs.inputs.parval[i];
            let (v, m) = (own(ip::VEE), own(ip::MASS));
            let (rudder, speed) = (
                format!("--control={control}"),
                format!("{v:e}:{}:2", 2.0 * v),
            );
            let mass = format!("{}:{m:e}:2", 0.5 * m);
            for (sweep, row) in [
                (vec!["--speed", &speed], 0),
                (vec!["--mass", &mass], 1),
                (vec!["--loop=r=0:1:2", &rudder], 0),
            ] {
                let got = json_of(&[&["locus", p, "--case", &case], &sweep[..]].concat());
                assert_eq!(
                    named_as(&got, row, &modes, &format!("{file} {case} {sweep:?}")),
                    modes.len()
                );
            }
        }
    }
}

/// T3289: every row's names are `mode_infos`' of its own system, and null
/// where there is no eigenvalue; a column can change its name.
#[test]
fn every_row_names_its_own_modes() {
    // test.avl's own run file has no speeds.
    let dir = std::env::temp_dir().join(format!("volar-locus-names-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["test.avl", "sd7037.dat"] {
        std::fs::copy(sample(f), dir.join(f)).unwrap();
    }
    let run = volar_testdata::workspace_root().join("tests/data/polars/test.run");
    std::fs::copy(run, dir.join("test.run")).unwrap();
    let mut nulls = 0;
    let mut changes = 0;
    for (path, case, range) in [
        (sample("bd.avl"), 3, "3:12:7"),
        (sample("plane.avl"), 1, "5:60:9"),
        (dir.join("test.avl"), 1, "1:200:5"),
    ] {
        let p = path.to_str().unwrap();
        let got = json_of(&["locus", p, "--case", &case.to_string(), "--speed", range]);
        let inputs = case_system(&path, case).inputs;
        let speeds = sweep_arg(range).unwrap().values();
        for (row, (v, inp)) in sweep_inputs(&inputs, ip::VEE, &speeds).iter().enumerate() {
            let modes = eigenmodes(&sysmat(inp).unwrap().a, *v, inp.bref, inp.unitl).unwrap();
            let modes: Vec<(f64, f64, String)> = mode_infos(&modes, *v)
                .iter()
                .zip(&modes)
                .map(|(i, m)| {
                    let name = i.name.label().to_lowercase().replace([' ', '-'], "_");
                    (m.value.re, m.value.im, name)
                })
                .collect();
            named_as(&got, row, &modes, p);
        }
        for column in got["names"].as_array().unwrap() {
            let column = column.as_array().unwrap();
            nulls += column.iter().filter(|n| n.is_null()).count();
            let said = |w: &[serde_json::Value]| w[0].is_string() && w[1].is_string();
            changes += column
                .windows(2)
                .filter(|w| said(w) && w[0] != w[1])
                .count();
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(nulls > 0 && changes > 0, "{nulls} nulls, {changes} changes");
}

/// T3174: a damper's gain, with a rate in radians or degrees, of the full and
/// of Etkin's system; a velocity's gain has no degrees.
#[test]
fn a_dampers_gain_matches_the_library() {
    for (file, control, name, state, range, extra) in [
        ("plane.avl", "elevator", "q", 2, "-1:0.5:4", &[][..]),
        ("plane.avl", "elevator", "q", 2, "-1:0.5:4", &["--degrees"]),
        ("plane.avl", "elevator", "w", 1, "0:2:3", &["--degrees"]),
        ("b737.avl", "rudder", "r", 6, "0:20:5", &["--approximate"]),
    ] {
        let path = sample(file);
        let l = loaded(&path);
        let column = l.file.control_names().iter().position(|c| *c == control);
        let at = (state, column.unwrap());
        let cs = case_system(&path, 1);
        let system = match extra.contains(&"--approximate") {
            true => appmat(&cs.inputs, cs.system.r).unwrap(),
            false => cs.system.clone(),
        };
        let gains = sweep_arg(range).unwrap().values();
        let turned = extra.contains(&"--degrees") && name == "q";
        let k: Vec<f64> = match turned {
            true => gains.iter().map(|k| k.to_degrees()).collect(),
            false => gains.clone(),
        };
        let mut rows = gain_locus(&system, &cs.inputs, at, &k).unwrap();
        for (row, gain) in rows.iter_mut().zip(&gains) {
            row.value = *gain;
        }
        let (c, swept) = (format!("--control={control}"), format!("{name}={range}"));
        let base = ["locus", path.to_str().unwrap(), &c, "--loop", &swept, "-q"];
        let got = stdout_of(&[&base[..], extra].concat());
        assert_eq!(got, locus_table("gain", &rows), "{base:?} {extra:?}");
    }
    let p = sample("plane.avl");
    let p = p.to_str().unwrap();
    for (args, said) in [
        (
            ["--control=elevator", "--loop=r=0:1:2"],
            "the control \"elevator\" does not move r, so there is no loop",
        ),
        (
            ["--control=Elevator", "--loop=q=0:1:2"],
            "Elevator\" (its controls: aileron, elevator, rudder); did you mean `elevator`?",
        ),
    ] {
        let out = volar(&["locus", p, args[0], args[1]]);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty());
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.starts_with(&format!("volar locus: {p}")), "{err}");
        assert!(err.ends_with(&format!("{said}\n")), "{err}");
    }
}

/// T3344: `--washout` puts the filter into the loop: the table is the one of
/// `washed_gain_locus`, the line under it says where the filter's own mode is,
/// and the JSON names it, without a level.
#[test]
fn a_washed_dampers_gain_matches_the_library() {
    let mut lines = Vec::new();
    for (file, control, name, state, range, time, extra) in [
        (
            "b737.avl",
            "rudder",
            "r",
            6,
            "0:-1:6",
            4.0,
            &["--degrees"][..],
        ),
        ("plane.avl", "elevator", "q", 2, "-1:0.5:4", 0.3, &[]),
        ("supra.avl", "rudder", "r", 6, "0:-2:9", 1.0, &["--degrees"]),
        (
            "plane.avl",
            "rudder",
            "r",
            6,
            "0:-1:3",
            1e9,
            &["--approximate"],
        ),
    ] {
        let path = sample(file);
        let l = loaded(&path);
        let column = l.file.control_names().iter().position(|c| *c == control);
        let at = (state, column.unwrap());
        let cs = case_system(&path, 1);
        let system = match extra.contains(&"--approximate") {
            true => appmat(&cs.inputs, cs.system.r).unwrap(),
            false => cs.system.clone(),
        };
        let gains = sweep_arg(range).unwrap().values();
        let turned = extra.contains(&"--degrees");
        let k: Vec<f64> = (gains.iter())
            .map(|k| if turned { k.to_degrees() } else { *k })
            .collect();
        let mut rows = washed_gain_locus(&system, &cs.inputs, at, time, &k).unwrap();
        for (row, gain) in rows.iter_mut().zip(&gains) {
            row.value = *gain;
        }
        let (c, swept) = (format!("--control={control}"), format!("{name}={range}"));
        let (p, t) = (path.to_str().unwrap(), time.to_string());
        let base = ["locus", p, &c, "--loop", &swept, "--washout", &t, "-q"];
        let got = stdout_of(&[&base[..], extra].concat());
        let table = locus_table("gain", &rows);
        let line = got.strip_prefix(&table).expect("the library's table");
        lines.push(line.to_string());

        let base = &base[..base.len() - 1];
        let wanted = [base, extra, &["--levels=A,III"]].concat();
        let v = json_of(&wanted);
        assert_eq!(v["loop"]["washout"], json!(time));
        let mut filters = 0;
        for (c, names) in v["names"].as_array().unwrap().iter().enumerate() {
            for (n, name) in names.as_array().unwrap().iter().enumerate() {
                assert_eq!(*name, json!(rows[n].names[c]), "{file}");
                let filter = name == "filter";
                filters += usize::from(filter);
                let level = &v["mode_levels"][c][n];
                assert_eq!(level.is_null(), filter || name.is_null(), "{file} {name}");
            }
        }
        assert_eq!(filters > 0, time < 1e6, "{file}");
    }
    let head = "# the washout filter's own mode: ";
    assert_eq!(
        lines,
        [
            "re6 im6 from 0.000000e0 to -8.000000e-1, re4 im4 at -1.000000e0\n",
            "re4 im4 from -1.000000e0 to 5.000000e-1\n",
            "re6 im6 from 0.000000e0 to -2.000000e0\n",
            "none from 0.000000e0 to -1.000000e0\n",
        ]
        .map(|l| format!("{head}{l}"))
    );
}

/// T3362: `--servo` gives the control a lag, with a washout filter or
/// without: the table is the one of `lagged_gain_locus`, the lines under it
/// say where the filter's and the servo's own modes are, and the JSON names
/// them, without a level.
#[test]
fn a_dampers_servo_matches_the_library() {
    let mut lines = Vec::new();
    for (file, control, (name, state), range, (time, servo), extra) in [
        (
            "b737.avl",
            "rudder",
            ("r", 6),
            "0:-3:6",
            (Some(4.0), 0.1),
            &["--degrees"][..],
        ),
        (
            "plane.avl",
            "elevator",
            ("q", 2),
            "-1:0.5:4",
            (None, 0.3),
            &[],
        ),
        (
            "plane.avl",
            "rudder",
            ("r", 6),
            "0:-1:3",
            (Some(0.5), 0.5),
            &["--approximate"],
        ),
    ] {
        let path = sample(file);
        let l = loaded(&path);
        let column = l.file.control_names().iter().position(|c| *c == control);
        let at = (state, column.unwrap());
        let cs = case_system(&path, 1);
        let system = match extra.contains(&"--approximate") {
            true => appmat(&cs.inputs, cs.system.r).unwrap(),
            false => cs.system.clone(),
        };
        let gains = sweep_arg(range).unwrap().values();
        let turned = extra.contains(&"--degrees");
        let k: Vec<f64> = (gains.iter())
            .map(|k| if turned { k.to_degrees() } else { *k })
            .collect();
        let lags = (time.unwrap_or(f64::INFINITY), servo);
        let mut rows = lagged_gain_locus(&system, &cs.inputs, at, lags, &k).unwrap();
        for (row, gain) in rows.iter_mut().zip(&gains) {
            row.value = *gain;
        }
        let p = path.to_str().unwrap();
        let mut args: Vec<String> = ["locus", p].map(String::from).into();
        args.push(format!("--control={control}"));
        args.push(format!("--loop={name}={range}"));
        args.push(format!("--servo={servo}"));
        args.extend(time.map(|t| format!("--washout={t}")));
        args.extend(extra.iter().map(ToString::to_string));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let got = stdout_of(&[&args[..], &["-q"]].concat());
        let table = locus_table("gain", &rows);
        let under = got.strip_prefix(&table).expect("the library's table");
        lines.extend(under.lines().map(String::from));

        let v = json_of(&[&args[..], &["--levels=A,III"]].concat());
        assert_eq!(v["loop"]["servo"], json!(servo));
        assert_eq!(v["loop"].get("washout"), time.map(|t| json!(t)).as_ref());
        let (mut filters, mut servos) = (0, 0);
        for (c, names) in v["names"].as_array().unwrap().iter().enumerate() {
            for (n, name) in names.as_array().unwrap().iter().enumerate() {
                assert_eq!(*name, json!(rows[n].names[c]), "{file}");
                filters += usize::from(name == "filter");
                servos += usize::from(name == "servo");
                let level = &v["mode_levels"][c][n];
                let none = name == "filter" || name == "servo" || name.is_null();
                assert_eq!(level.is_null(), none, "{file} {name}");
            }
        }
        assert!(servos >= rows.len(), "{file}: {servos}");
        assert_eq!(filters > 0, time.is_some(), "{file}");
    }
    assert_eq!(
        lines,
        [
            "# the washout filter's own mode: re7 im7 from 0.000000e0 to -6.000000e-1, re5 im5 from -1.200000e0 to -3.000000e0",
            // T3785: in its column past its meeting with a mode of the airplane too.
            "# the servo's own mode: re1 im1 from 0.000000e0 to -3.000000e0",
            "# the servo's own mode: re4 im4 from -1.000000e0 to 5.000000e-1",
            "# the washout filter's own mode: re4 im4 from 0.000000e0 to -1.000000e0",
            "# the servo's own mode: re5 im5 from 0.000000e0 to -1.000000e0",
        ]
    );
}

/// T3344: with the filter the searches between the rows close the same loop:
/// the b737's Dutch roll gets to Level 1 at a gain of which the washed locus
/// has its damping ratio at the limit, and the filter has no level. T3362: and
/// so with a servo.
#[test]
fn searches_with_a_washout_filter() {
    let path = sample("b737.avl");
    let p = path.to_str().unwrap();
    let base = ["locus", p, "--control=rudder", "--degrees", "--washout=4"];
    let levels = ["--levels=A,III", "--crossings", "--loop=r=0:-0.5:2"];
    let asked = [&base[..], &levels].concat();
    let v = json_of(&asked);
    let changes = v["level_changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0]["name"], "dutch_roll");
    let gain = changes[0]["value"].as_f64().unwrap();
    let cs = case_system(&path, 1);
    let l = loaded(&path);
    let column = l.file.control_names().iter().position(|c| *c == "rudder");
    let at = (6, column.unwrap());
    let rows = washed_gain_locus(&cs.system, &cs.inputs, at, 4.0, &[gain.to_degrees()]).unwrap();
    let roll = rows[0].infos.iter().flatten();
    let roll = roll.filter(|i| i.name == ModeName::DutchRoll);
    let zeta: Vec<f64> = roll.map(|i| i.damping_ratio).collect();
    assert_eq!(zeta.len(), 2);
    assert!((zeta[0] - 0.19).abs() < 1e-10, "{zeta:?}");
    let text = stdout_of(&asked);
    assert!(!text.contains("the filter:"), "{text}");
    assert!(text.contains("# the spiral: level 1"), "{text}");

    let v = json_of(&[&asked[..], &["--servo=0.5"]].concat());
    let changes = v["level_changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    let slow = changes[0]["value"].as_f64().unwrap();
    assert!(slow / gain > 1.5, "{slow} {gain}");
    let k = [slow.to_degrees()];
    let rows = lagged_gain_locus(&cs.system, &cs.inputs, at, (4.0, 0.5), &k).unwrap();
    let roll = rows[0].infos.iter().flatten();
    let mut roll = roll.filter(|i| i.name == ModeName::DutchRoll);
    let zeta = roll.next().unwrap().damping_ratio;
    assert!((zeta - 0.19).abs() < 1e-10, "{zeta}");
}

#[test]
fn bad_input_gets_exact_messages() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let run = companion_path(&path, "run");

    let out = volar(&["locus", p, "--mass", "0:1:2"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!(
            "volar locus: run case 1 of {}: SYSMAT refused the row at 0: the mass, \
             Ixx, Iyy and Izz must be above 0\n",
            run.display()
        )
    );

    let out = volar(&["locus", p, "--case", "3", "--speed", "10:20:2"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!("volar locus: {} has 1 run case, not 3\n", run.display())
    );

    for (args, needle) in [
        (vec!["locus", p], NO_SWEEP),
        (vec!["locus", p, "--level"], NO_SWEEP),
        (
            vec!["locus", p, "--speed", "1:2:2", "--mass", "1:2:2"],
            "the argument '--speed <FROM:TO:COUNT>' cannot be used with '--mass <FROM:TO:COUNT>'",
        ),
        (
            vec!["locus", p, "--mass", "1:2:2", "--speed", "1:2:2"],
            "the argument '--mass <FROM:TO:COUNT>' cannot be used with '--speed <FROM:TO:COUNT>'",
        ),
        (vec!["locus", p, "--loop", "q=0:1:2"], "--control <NAME>"),
        (
            vec!["locus", p, "--speed", "1:2:2", "--control", "elevator"],
            "cannot be used with",
        ),
        (
            vec!["locus", p, "--speed", "1:2:2", "--washout", "1"],
            "cannot be used with",
        ),
        (
            vec!["locus", p, "--washout", "1"],
            "--loop <STATE=FROM:TO:COUNT>",
        ),
        (
            vec![
                "locus",
                p,
                "--loop=q=0:1:2",
                "--control=elevator",
                "--washout=0",
            ],
            "invalid value '0' for '--washout <T>': must be a finite number above zero",
        ),
        (
            vec![
                "locus",
                p,
                "--loop=q=0:1:2",
                "--control=elevator",
                "--washout=inf",
            ],
            "invalid value 'inf' for '--washout <T>': must be a finite number above zero",
        ),
        (
            vec!["locus", p, "--speed", "1:2:2", "--degrees"],
            "cannot be used with",
        ),
        (
            vec![
                "locus",
                p,
                "--loop=q=0:1:2",
                "--speed=1:2:2",
                "--control=elevator",
            ],
            "the argument '--loop <STATE=FROM:TO:COUNT>' cannot be used with '--speed <FROM:TO:COUNT>'",
        ),
        (
            vec![
                "locus",
                p,
                "--loop=q=0:1:2",
                "--mass=1:2:2",
                "--control=elevator",
            ],
            "the argument '--loop <STATE=FROM:TO:COUNT>' cannot be used with '--mass <FROM:TO:COUNT>'",
        ),
        (
            vec!["locus", p, "--control=elevator", "--loop=q"],
            "must be STATE=FROM:TO:COUNT, such as q=-1:0:11",
        ),
        (
            vec!["locus", p, "--control=elevator", "--loop=q_deg=0:1:2"],
            "must be STATE=FROM:TO:COUNT: \"q_deg\" is none of u, w, q, theta,",
        ),
        (
            vec!["locus", p, "--control=elevator", "--loop=q=0:1"],
            "must be FROM:TO:COUNT, such as 10:30:21",
        ),
        (
            vec!["locus", p, "--mass", "1:2:2", "--level"],
            "the argument '--mass <FROM:TO:COUNT>' cannot be used with '--level'",
        ),
        (
            vec!["locus", p, "--speed", "10:30"],
            "invalid value '10:30' for '--speed <FROM:TO:COUNT>': must be FROM:TO:COUNT, such as 10:30:21",
        ),
        (
            vec!["locus", p, "--mass", "1:2:1"],
            "the count \"1\" must be a whole number from 2 up",
        ),
        (
            vec!["locus", p, "--speed", "1:2:2", "--case", "0"],
            "must be a whole number from 1 up",
        ),
    ] {
        let out = volar(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains(needle), "{args:?}: {err}");
    }

    let out = volar(&["locus", "no-such.avl", "--speed", "1:2:2"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .starts_with("volar locus: can't read no-such.avl: "),
    );
}

/// T1396: `volar locus --help` says why a row prints `-` and what
/// `--json` writes there.
#[test]
fn help_explains_the_dashes() {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args(["locus", "--help"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let help = String::from_utf8(out.stdout).unwrap();
    assert!(
        help.contains(
            "A row prints - for a mode with no eigenvalue in it (next to zero, where AVL's MODE \
             leaves it out); --json writes null there. Where a complex pair splits, its two \
             columns go on with the two real modes"
        ),
        "{help}"
    );
}

/// T3764: a cell is empty only where a value next to zero is dropped. A
/// complex pair that splits, or two real modes that meet, stay in their two
/// columns; T3765: the larger real one in that of the positive frequency.
#[test]
fn a_split_pair_keeps_its_columns() {
    let (mut splits, mut meetings) = (0, 0);
    for (name, sweep, drops) in [
        ("plane", "--cg=0:0.6:13", false),
        ("plane", "--cg=0.6:0:13", false),
        ("vanilla", "--cg=0.4:1:25", false),
        ("b737", "--cg=60:74:15", false),
        ("supra", "--speed=5:60:23", false),
        ("test", "--speed=1:200:5", true),
    ] {
        let path = sample(&format!("{name}.avl"));
        let run = match name {
            "test" => volar_testdata::workspace_root().join("tests/data/polars/test.run"),
            _ => path.with_extension("run"),
        };
        let run = format!("--run={}", run.display());
        let v = json_of(&["locus", path.to_str().unwrap(), sweep, &run]);
        let columns = (v["columns"].as_array().unwrap().len() - 1) / 2;
        let series = |part: &str, c: usize| v["series"][format!("{part}{}", c + 1)].clone();
        let cells: Vec<Vec<Option<(f64, f64)>>> = (0..columns)
            .map(|c| {
                let (re, im) = (series("re", c), series("im", c));
                let both = re.as_array().unwrap().iter().zip(im.as_array().unwrap());
                both.map(|(r, i)| Some((r.as_f64()?, i.as_f64()?)))
                    .collect()
            })
            .collect();
        let rows = cells[0].len();
        let filled = |k: usize| cells.iter().filter(|c| c[k].is_some()).count();
        assert_eq!((0..rows).any(|k| filled(k) < columns), drops, "{name}");
        if drops {
            // Only a row with fewer values than another has an empty cell.
            assert!((0..rows).any(|k| filled(k) != filled(0)), "{name}");
            continue;
        }
        assert_eq!(columns, 8, "{name} {sweep}");
        for k in 1..rows {
            let at = |c: usize, k: usize| cells[c][k].unwrap();
            for a in (0..columns).filter(|&a| at(a, k - 1).1 > 0.0) {
                let (re, im) = at(a, k - 1);
                let b = (0..columns).find(|&b| at(b, k - 1) == (re, -im)).unwrap();
                let (x, y) = (at(a, k), at(b, k));
                let pair = x.0 == y.0 && x.1 == -y.1 && x.1 != 0.0;
                let real = x.1 == 0.0 && y.1 == 0.0;
                assert!(pair || real, "{name} {sweep} row {k}: {x:?} {y:?}");
                assert!(pair || x.0 >= y.0, "{name} {sweep} row {k}: {x:?} {y:?}");
                splits += usize::from(real);
            }
            let real = |c: &usize| at(*c, k - 1).1 == 0.0 && at(*c, k).1 > 0.0;
            for a in (0..columns).filter(real) {
                let (re, im) = at(a, k);
                let b = (0..columns).find(|&b| at(b, k) == (re, -im)).unwrap();
                let (x, y) = (at(a, k - 1), at(b, k - 1));
                assert!(x.0 >= y.0, "{name} {sweep} row {k}: {x:?} {y:?}");
                meetings += 1;
            }
        }
    }
    assert_eq!((splits, meetings), (5, 2));
}
