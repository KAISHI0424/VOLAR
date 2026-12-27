//! T3054: `volar bode FILE.avl` writes, number for number, the Bode tables
//! of `volar_dyn::response::bode` (a control or a gust; gains or decibels;
//! radians or degrees) for the system `volar modes` prints the eigenvalues
//! of, and refuses bad input with exact messages. T3169: `--loop` writes the
//! margins of `volar_dyn::response::loop_margins`, with `--washout` (T3345)
//! those of `washed_loop_margins`.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_cli::dynamics::{CaseSystem, Loaded, Outcome, session_systems};
use volar_dyn::StateSpace;
use volar_dyn::eigen::eigenvalues;
use volar_dyn::response::{
    CSV_HEADER, CSV_HEADER_DEG, bode, bode_summary, decibels, gust_inputs, lagged_loop_margins,
    lagged_loop_mode, log_frequencies, loop_margins, washed_loop_margins, washed_loop_mode,
};
use volar_dyn::sysmat::ip;
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::runs_dir;

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

/// The configuration as `volar bode` reads it, built here from the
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

fn system(path: &Path, case: usize) -> StateSpace {
    case_system(path, case).system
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

fn control_index(path: &Path, name: &str) -> usize {
    loaded(path)
        .file
        .control_names()
        .iter()
        .position(|c| *c == name)
        .unwrap()
}

const STATES: usize = 12;
/// The pitch rate among them.
const Q: usize = 2;
/// The angles and rates among the states: q, theta, p, r, phi, psi.
const ANGLES: [usize; 6] = [2, 3, 5, 6, 7, 11];

/// The CSV's header and its rows, an empty cell as NaN.
fn table(csv: &str) -> (Vec<String>, Vec<Vec<f64>>) {
    let mut lines = csv.lines();
    let names = lines.next().unwrap().split(',').map(str::to_owned);
    let names: Vec<String> = names.collect();
    let rows: Vec<Vec<f64>> = lines
        .map(|l| {
            let cell = |x: &str| match x {
                "" => f64::NAN,
                x => x.parse().unwrap(),
            };
            l.split(',').map(cell).collect()
        })
        .collect();
    assert!(!csv.contains("NaN"), "{csv}");
    assert!(rows.iter().all(|r| r.len() == names.len()));
    (names, rows)
}

/// Every number of `got` is the library's, bit for bit: the same system,
/// built by the same code in this process and in the program's.
fn same(got: &str, sys: (&StateSpace, &[Vec<f64>], usize), w: &[f64], what: &str) {
    let (a, b, column) = (&sys.0.a, sys.1, sys.2);
    let (names, rows) = table(got);
    let summary = bode_summary(a, b, column, w);
    assert_eq!(names.len(), 1 + 2 * STATES, "{what}");
    assert_eq!(rows.len(), w.len(), "{what}");
    for (row, w) in rows.iter().zip(w) {
        assert_eq!(row[0].to_bits(), w.to_bits(), "{what}");
    }
    for state in 0..STATES {
        assert_eq!(
            names[1 + 2 * state],
            format!("{}_gain", CSV_HEADER[1 + state])
        );
        assert_eq!(
            names[2 + 2 * state],
            format!("{}_phase", CSV_HEADER[1 + state])
        );
        for (row, p) in rows.iter().zip(bode(a, b, state, column, w)) {
            let at = format!("{what}: state {state} at {}", row[0]);
            assert_eq!(row[1 + 2 * state].to_bits(), p.gain.to_bits(), "{at}");
            // T3223, T3224: no phase where nothing but rounding moves it.
            let still = p.gain == 0.0 || summary[state].peak_frequency.is_none();
            let phase = if still { f64::NAN } else { p.phase_deg };
            assert_eq!(row[2 + 2 * state].to_bits(), phase.to_bits(), "{at}");
        }
    }
}

#[test]
fn rows_are_the_librarys_table() {
    // The default: 41 frequencies from 0.01 to 100 rad/s.
    let w = log_frequencies(0.01, 100.0, 41);
    assert_eq!((w.len(), w[0], w[40]), (41, 0.01, 100.0));
    for (file, control) in [
        ("plane.avl", "elevator"),
        ("plane.avl", "aileron"),
        ("plane.avl", "rudder"),
        ("b737.avl", "elevator"),
        ("supra.avl", "rudder"),
    ] {
        let path = sample(file);
        let sys = system(&path, 1);
        let column = control_index(&path, control);
        let got = stdout_of(&["bode", path.to_str().unwrap(), "--control", control, "-q"]);
        same(
            &got,
            (&sys, &sys.b, column),
            &w,
            &format!("{file} {control}"),
        );
        // These airplanes are symmetric: the elevator moves none of v, p, r,
        // phi, y and psi, the others none of u, w, q, theta, x and z.
        let still = match control {
            "elevator" => [4, 5, 6, 7, 9, 11],
            _ => [0, 1, 2, 3, 8, 10],
        };
        for row in table(&got).1 {
            let empty = (0..STATES).filter(|s| row[2 + 2 * s].is_nan());
            assert_eq!(empty.collect::<Vec<_>>(), still, "{file} {control}");
        }
    }
}

#[test]
fn gusts_cases_and_lists_of_frequencies() {
    let path = sample("bd.avl");
    let p = path.to_str().unwrap();
    // Numbers and ranges, in the order given.
    let mut w = vec![20.0];
    w.extend(log_frequencies(0.1, 10.0, 3));
    w.push(0.5);
    for case in [1, 2] {
        let sys = system(&path, case);
        let air = gust_inputs(&sys.a);
        for (axis, name) in ["u", "v", "w"].into_iter().enumerate() {
            let got = stdout_of(&[
                "bode",
                p,
                "--gust",
                name,
                "--case",
                &case.to_string(),
                "--frequency",
                "20,0.1:10:3,0.5",
                "-q",
            ]);
            same(
                &got,
                (&sys, &air, axis),
                &w,
                &format!("case {case}, {name}"),
            );
        }
    }
}

#[test]
fn decibels_and_degrees() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let base = [
        "bode",
        p,
        "--control=elevator",
        "--frequency=0.1:50:9",
        "-q",
    ];
    let (_, plain) = table(&stdout_of(&base));
    for (extra, degrees, db) in [
        (&["--degrees"][..], true, false),
        (&["--db"][..], false, true),
        (&["--db", "--degrees"][..], true, true),
    ] {
        let (names, rows) = table(&stdout_of(&[&base[..], extra].concat()));
        let header = if degrees {
            &CSV_HEADER_DEG
        } else {
            &CSV_HEADER
        };
        let mut moving = 0;
        for state in 0..STATES {
            let (g, f) = (1 + 2 * state, 2 + 2 * state);
            let kind = if db { "db" } else { "gain" };
            assert_eq!(names[g], format!("{}_{kind}", header[1 + state]));
            assert_eq!(names[f], format!("{}_phase", header[1 + state]));
            for (row, before) in rows.iter().zip(&plain) {
                assert_eq!(row[f].to_bits(), before[f].to_bits(), "a phase stays");
                let scale = match degrees && ANGLES.contains(&state) {
                    true => 180.0 / std::f64::consts::PI,
                    false => 1.0,
                };
                let want = before[g] * scale;
                // Back from decibels: a relative error of an ulp of the
                // decibels' size.
                let got = if db {
                    10f64.powf(row[g] / 20.0)
                } else {
                    row[g]
                };
                assert!(
                    (got - want).abs() <= 1e-13 * want,
                    "{}: {got} {want}",
                    names[g]
                );
                moving += usize::from(want > 1e-6);
            }
        }
        assert!(moving > 40, "{moving}");
    }
}

/// `--approximate`, `--rate-terms` and `--design` change the system as
/// they do for `volar response`; and for a sine this fast the gain of a
/// rate is the input's own row over the frequency, `B / w`.
#[test]
fn a_fast_sine_meets_only_the_inputs_row() {
    let path = sample("supra.avl");
    let p = path.to_str().unwrap();
    let sys = system(&path, 1);
    let column = control_index(&path, "elevator");
    let w = 1e6;
    let q = |extra: &[&str]| {
        let base = ["bode", p, "--control=elevator", "--frequency=1e6", "-q"];
        table(&stdout_of(&[&base[..], extra].concat())).1[0][5]
    };
    let want = sys.b[2][column].abs() / w;
    let plain = q(&[]);
    assert!((plain - want).abs() <= 1e-6 * want, "{plain} {want}");
    let others = [
        q(&["--approximate"]),
        q(&["--rate-terms"]),
        q(&["--design", "twist=5"]),
    ];
    for (k, x) in others.iter().enumerate() {
        assert!((x / plain - 1.0).abs() > 1e-6, "{k}: {x} {plain}");
        assert!((x / plain - 1.0).abs() < 0.5, "{k}: {x} {plain}");
    }
}

#[test]
fn refusals() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    for (args, code, said) in [
        (
            &["--control", "Elevator"][..],
            1,
            format!(
                "volar bode: {p} has no control named \"Elevator\" (its controls: aileron, \
                 elevator, rudder); did you mean `elevator`?\n"
            ),
        ),
        (
            &["--gust", "w", "--case", "3"],
            1,
            format!(
                "volar bode: {} has 1 run case, not 3\n",
                companion_path(&path, "run").display()
            ),
        ),
    ] {
        let out = volar(&[&["bode", p, "-q"][..], args].concat());
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert_eq!(String::from_utf8(out.stderr).unwrap(), said);
    }
    for (args, said) in [
        (
            &["--gust=w", "--frequency=0,1"][..],
            "0: a frequency must be above zero",
        ),
        (
            &["--gust=w", "--frequency=-1:2:3"],
            "-1:2:3: a frequency must be above zero",
        ),
        (
            &["--gust=w", "--frequency=1:0:3"],
            "1:0:3: a frequency must be above zero",
        ),
        (
            &["--gust=w", "--frequency=1,"],
            "\"\" is neither a finite number nor a range FROM:TO:COUNT",
        ),
        (
            &["--gust=w", "--frequency=nan"],
            "\"nan\" is neither a finite number nor a range FROM:TO:COUNT",
        ),
        (
            &["--gust=w", "--frequency=1:2"],
            "must be FROM:TO:COUNT, such as 10:30:21",
        ),
        (
            &["--gust=w", "--control=elevator"],
            "the argument '--gust <AXIS>' cannot be used with '--control <NAME>'",
        ),
        (
            &["--loop=q=1", "--gust=w"],
            "the argument '--loop <STATE=GAIN>' cannot be used with '--gust <AXIS>'",
        ),
        (
            &["--loop=q=1"],
            "error: the following required arguments were not provided:
  <--control <NAME>|--gust <AXIS>>

Usage: volar bode",
        ),
        (&["--gust=q"], "possible values: u, v, w"),
        (
            &[],
            "error: the following required arguments were not provided:
  <--control <NAME>|--gust <AXIS>>

Usage: volar bode",
        ),
        (
            &["--gust=w", "--polars=x", "--approximate"],
            "cannot be used with",
        ),
    ] {
        let out = volar(&[&["bode", p][..], args].concat());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains(said), "{args:?}: {err}");
    }
}

/// T3075: `--summary` writes the library's summary of the same system, and
/// its peak of plane.avl's pitch rate is above every row of a table of 2,000
/// frequencies around it by less than 1e-6 of it.
#[test]
fn a_summary_of_each_state() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let sys = system(&path, 1);
    let column = control_index(&path, "elevator");
    let base = ["bode", p, "--control=elevator", "-q"];
    let want = bode_summary(&sys.a, &sys.b, column, &log_frequencies(0.01, 100.0, 41));
    for (extra, header, unit) in [
        (&[][..], CSV_HEADER, "gain"),
        (&["--degrees"][..], CSV_HEADER_DEG, "gain"),
        (&["--degrees", "--db"][..], CSV_HEADER_DEG, "db"),
    ] {
        let got = stdout_of(&[&base[..], &["--summary"], extra].concat());
        let mut lines = got.lines();
        assert_eq!(
            lines.next().unwrap(),
            format!("state,slowest_{unit},peak_{unit},peak_frequency,bandwidth")
        );
        for state in 0..STATES {
            let mut s = want[state];
            if !extra.is_empty() && ANGLES.contains(&state) {
                s = s.to_degrees();
            }
            let gain = |g: f64| if unit == "db" { 20.0 * g.log10() } else { g };
            let cells: Vec<&str> = lines.next().unwrap().split(',').collect();
            assert_eq!((cells.len(), cells[0]), (5, header[1 + state]));
            for (cell, g) in cells[1..3].iter().zip([s.slowest_gain, s.peak_gain]) {
                let (got, want) = (cell.parse::<f64>().unwrap(), gain(g));
                assert!((got - want).abs() <= 1e-12 * want.abs(), "{got} {want}");
            }
            for (cell, w) in cells[3..].iter().zip([s.peak_frequency, s.bandwidth]) {
                assert_eq!(*cell, w.map_or(String::new(), |w| w.to_string()));
            }
        }
        assert_eq!(lines.next(), None);
    }
    // The elevator moves the longitudinal states alone (T3080).
    let moved = want.map(|s| s.peak_frequency.is_some());
    let still = want.iter().filter(|s| s.peak_frequency.is_none());
    assert_eq!(moved.map(u8::from), [1, 1, 1, 1, 0, 0, 0, 0, 1, 0, 1, 0]);
    assert!(still.clone().all(|s| s.bandwidth.is_none()));
    let peak = &want[Q];
    let near = "--frequency=0.5:0.54:2000";
    let (_, rows) = table(&stdout_of(&[&base[..], &[near]].concat()));
    let most = rows.iter().map(|r| r[1 + 2 * Q]).fold(0.0, f64::max);
    assert!(most <= peak.peak_gain, "{most} {peak:?}");
    assert!(most > peak.peak_gain * (1.0 - 1e-6), "{most} {peak:?}");
}

/// T3169: `--loop` writes the library's margins of the same loop, bit for
/// bit, with an angle or rate and the gain's factor in the units asked for;
/// at each gain margin the closed loop has a mode of no damping at that
/// frequency. T3170: the last row is the closed loop's least damped mode.
#[test]
fn margins_of_a_loop() {
    let list = log_frequencies(0.01, 100.0, 41);
    let mut gains = 0;
    // The loops that are unstable, and those that are stable.
    let mut sides = [0; 2];
    for (file, control, name, state, gain) in [
        ("plane.avl", "elevator", "q", Q, 0.5),
        ("plane.avl", "elevator", "q", Q, -0.5),
        ("plane.avl", "rudder", "r", 6, 20.0),
        ("b737.avl", "elevator", "theta", 3, 1.0),
        ("b737.avl", "elevator", "w", 1, -0.3),
        ("b737.avl", "rudder", "r", 6, 20.0),
    ] {
        let path = sample(file);
        let sys = system(&path, 1);
        let column = control_index(&path, control);
        let control = format!("--control={control}");
        let asked = format!("--loop={name}={gain}");
        let base = ["bode", path.to_str().unwrap(), &control, &asked, "-q"];
        for (extra, unit) in [
            (&[][..], "factor"),
            (&["--db"], "db"),
            (&["--degrees"], "factor"),
        ] {
            let turned = extra.contains(&"--degrees") && ANGLES.contains(&state);
            let k = if turned { f64::to_degrees(gain) } else { gain };
            let want = loop_margins(&sys.a, &sys.b, (state, column), k, &list);
            assert!(!want.phase.is_empty(), "{base:?} {extra:?}");
            let mut lines = vec!["margin,frequency,value".to_owned()];
            for m in &want.gain {
                let value = match unit {
                    "db" => decibels(m.factor),
                    _ => m.factor,
                };
                lines.push(format!("gain_{unit},{},{value}", m.w));
                let mut closed = sys.a;
                for (row, b) in closed.iter_mut().zip(&sys.b) {
                    row[state] -= m.factor * k * b[column];
                }
                let near = eigenvalues(&closed, 0.0, 1.0, 1.0).unwrap();
                let near = near.iter().map(|e| e.re.hypot(e.im - m.w));
                let near = near.fold(f64::INFINITY, f64::min);
                assert!(near <= 1e-6 * m.w.max(1.0), "{base:?}: {m:?} {near:e}");
                gains += 1;
            }
            for m in &want.phase {
                lines.push(format!("phase,{},{}", m.w, m.degrees));
            }
            let mut closed = sys.a;
            for (row, b) in closed.iter_mut().zip(&sys.b) {
                row[state] -= k * b[column];
            }
            // Of a symmetric airplane: the modes in the loop's own plane.
            let lateral = [4, 5, 6, 7];
            let own = if lateral.contains(&state) {
                lateral
            } else {
                [0, 1, 2, 3]
            };
            for (i, row) in closed.iter_mut().enumerate() {
                for (j, x) in row.iter_mut().enumerate() {
                    if !(own.contains(&i) && own.contains(&j)) {
                        *x = 0.0;
                    }
                }
            }
            let least = eigenvalues(&closed, 1.0, 1.0, 1.0).unwrap();
            let least = least.iter().max_by(|p, q| p.re.total_cmp(&q.re)).unwrap();
            sides[usize::from(least.re < 0.0)] += 1;
            let got = stdout_of(&[&base[..], extra].concat());
            let mut got: Vec<&str> = got.lines().collect();
            let last = got.pop().unwrap();
            assert_eq!(got, lines, "{base:?} {extra:?}");
            let row: Vec<&str> = last.split(',').collect();
            assert_eq!((row.len(), row[0]), (3, "closed_loop"), "{last}");
            let (im, re): (f64, f64) = (row[1].parse().unwrap(), row[2].parse().unwrap());
            let apart = (re - least.re).hypot(im - least.im.abs());
            assert!(apart <= 1e-9, "{base:?} {extra:?}: {last} {least:?}");
        }
    }
    assert!(gains >= 9, "{gains}");
    assert!(sides[0] >= 3 && sides[1] >= 3, "{sides:?}");
}

/// T3345: `--washout` puts the filter into the loop, and T3361 `--servo` a
/// servo's lag: the rows are the library's of that loop bit for bit, and the
/// JSON has their time constants.
#[test]
fn margins_of_a_washed_loop() {
    let list = log_frequencies(0.01, 100.0, 41);
    let mut differ = 0;
    for (file, control, name, state, gain, time, servo) in [
        ("plane.avl", "elevator", "q", Q, 0.5, Some(1.0), None),
        ("b737.avl", "rudder", "r", 6, 20.0, Some(4.0), None),
        ("b737.avl", "rudder", "r", 6, -20.0, Some(0.3), None),
        ("b737.avl", "rudder", "r", 6, -20.0, Some(4.0), Some(0.1)),
        ("plane.avl", "elevator", "q", Q, 0.5, None, Some(0.05)),
    ] {
        let path = sample(file);
        let cs = case_system(&path, 1);
        let (sys, inp) = (&cs.system, &cs.inputs);
        let at = (state, control_index(&path, control));
        let control = format!("--control={control}");
        let asked = format!("--loop={name}={gain}");
        let mut lags: Vec<String> = Vec::new();
        lags.extend(time.map(|t: f64| format!("--washout={t}")));
        lags.extend(servo.map(|s: f64| format!("--servo={s}")));
        let lags: Vec<&str> = lags.iter().map(String::as_str).collect();
        let p = path.to_str().unwrap();
        let base = ["bode", p, &control, &asked, "-q", "--degrees"];
        let k = f64::to_degrees(gain);
        let both = (time.unwrap_or(f64::INFINITY), servo.unwrap_or(0.0));
        let want = match servo {
            Some(_) => lagged_loop_margins(&sys.a, &sys.b, at, (k, both), &list),
            None => washed_loop_margins(&sys.a, &sys.b, at, (k, both.0), &list),
        };
        let mut lines = vec!["margin,frequency,value".to_owned()];
        lines.extend((want.gain.iter()).map(|m| format!("gain_factor,{},{}", m.w, m.factor)));
        lines.extend(
            want.phase
                .iter()
                .map(|m| format!("phase,{},{}", m.w, m.degrees)),
        );
        let units = (inp.parval[ip::VEE], inp.bref, inp.unitl);
        let mode = match servo {
            Some(_) => lagged_loop_mode(&sys.a, &sys.b, at, (k, both), units),
            None => washed_loop_mode(&sys.a, &sys.b, at, (k, both.0), units),
        };
        let mode = mode.unwrap().unwrap();
        lines.push(format!("closed_loop,{},{}", mode.im, mode.re));
        let got = stdout_of(&[&base[..], &lags].concat());
        assert_eq!(got.lines().collect::<Vec<_>>(), lines, "{base:?}");
        differ += usize::from(got != stdout_of(&base));
        let v = stdout_of(&[&base[..], &lags, &["--json"]].concat());
        let v: serde_json::Value = serde_json::from_str(&v).unwrap();
        let state = format!("{name}_deg");
        let mut own = serde_json::json!({"state": state, "gain": gain});
        for (key, t) in [("washout", time), ("servo", servo)] {
            if let Some(t) = t {
                own[key] = serde_json::json!(t);
            }
        }
        assert_eq!(v["loop"], own);
        assert_eq!(v["closed_loop"]["re"], serde_json::json!(mode.re));
    }
    assert_eq!(differ, 5);
}

#[test]
fn a_loop_refused() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let elevator = ["bode", p, "--control=elevator", "-q"];
    // The elevator of a symmetric airplane moves no lateral state (T3080).
    let out = volar(&[&elevator[..], &["--loop", "r=1"]].concat());
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!("volar bode: {p}: the control \"elevator\" does not move r, so there is no loop\n")
    );
    for (args, said) in [
        (&["--loop", "q"][..], "must be STATE=GAIN, such as q=-0.5"),
        (
            &["--loop", "q_deg=1"],
            "must be STATE=GAIN: \"q_deg\" is none of u, w, q, theta, v, p, r, phi, x, y, z, psi",
        ),
        (&["--loop", "t=1"], "must be STATE=GAIN: \"t\" is none of"),
        (&["--loop", "=1"], "must be STATE=GAIN: \"\" is none of"),
        (
            &["--loop", "q=0"],
            "must be STATE=GAIN: a gain of zero makes no loop",
        ),
        (
            &["--loop", "q=-0"],
            "must be STATE=GAIN: a gain of zero makes no loop",
        ),
        (
            &["--loop", "q="],
            "must be STATE=GAIN: \"\" is not a finite number",
        ),
        (
            &["--loop", "q=inf"],
            "must be STATE=GAIN: \"inf\" is not a finite number",
        ),
        (&["--loop", "q=1", "--summary"], "cannot be used with"),
        (&["--washout", "1"], "--loop <STATE=GAIN>"),
        (&["--servo", "1"], "--loop <STATE=GAIN>"),
        (
            &["--loop", "q=1", "--servo", "0"],
            "invalid value '0' for '--servo <S>': must be a finite number above zero",
        ),
        (
            &["--loop", "q=1", "--washout", "0"],
            "invalid value '0' for '--washout <T>': must be a finite number above zero",
        ),
    ] {
        let out = volar(&[&elevator[..], args].concat());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains(said), "{args:?}: {err}");
    }
    let out = volar(&["bode", p, "--gust=w", "--loop=q=1"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("cannot be used with"), "{err}");
}

/// T3223: a control on a surface without vortices moves no state: each gain
/// is 0 (`-inf` dB), and each phase is empty in the CSV and null in the JSON.
#[test]
fn a_gain_of_zero_has_no_phase() {
    let dir = std::env::temp_dir().join(format!("volar-bode-still-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let from = volar_testdata::workspace_root().join("tests/data/empty-strips/tail-last.avl");
    let avl = dir.join("t.avl");
    std::fs::copy(from, &avl).unwrap();
    let mut run = String::from(" Run case  1:  t\n\n alpha -> CL = 0.4\n");
    for line in [
        "beta -> beta = 0",
        "pb/2V -> pb/2V = 0",
        "qc/2V -> qc/2V = 0",
        "rb/2V -> rb/2V = 0",
        "elevator -> elevator = 0",
        "velocity = 20 m/s",
        "density = 1.225 kg/m^3",
        "grav.acc. = 9.81",
        "mass = 5",
        "Ixx = 2",
        "Iyy = 2",
        "Izz = 2",
    ] {
        run += &format!(" {line}\n");
    }
    std::fs::write(dir.join("t.run"), run).unwrap();
    let base = ["bode", avl.to_str().unwrap(), "--frequency", "1,10", "-q"];
    for (extra, gain, json) in [
        (&[][..], "0", serde_json::json!(0.0)),
        (&["--db", "--degrees"][..], "-inf", "-Infinity".into()),
    ] {
        let args = [&base[..], &["--control", "elevator"], extra].concat();
        let csv = stdout_of(&args);
        let rows: Vec<&str> = csv.lines().skip(1).collect();
        let still = format!(",{gain},").repeat(STATES);
        assert_eq!(rows, [format!("1{still}"), format!("10{still}")]);
        let v: serde_json::Value =
            serde_json::from_str(&stdout_of(&[&args[..], &["--json"]].concat())).unwrap();
        for (name, column) in v["series"].as_object().unwrap() {
            let want = match name.rsplit_once('_') {
                Some((_, "phase")) => serde_json::json!([null, null]),
                Some(_) => serde_json::json!([json, json]),
                None => serde_json::json!([1.0, 10.0]),
            };
            assert_eq!(column, &want, "{name}");
        }
    }
    // A gust moves the wing, and so the states it reaches have a phase.
    let csv = stdout_of(&[&base[..], &["--gust", "w"]].concat());
    let (_, rows) = table(&csv);
    for row in rows {
        for state in [0, 1, Q, 3] {
            assert!(row[1 + 2 * state] > 0.0 && row[2 + 2 * state].is_finite());
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}
