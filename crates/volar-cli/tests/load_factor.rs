//! T3893: `--load-factor N` of `volar trim` and the commands that take its
//! targets: a pull-up from level flight at N times the weight.
//!
//! - The state is the one of a `.run` file whose lines hold CL = N W / (q S)
//!   and qc/2V = (N - 1) g Cref / (2 V^2), worked out here from the mass
//!   file's numbers: b737 (feet and m/s) and bd (inches), at the run case's
//!   speed and at `--velocity`, also below 1 and from a banked run case.
//! - At 1 it is `--velocity`'s level flight, byte for byte.
//! - The pitch rate is (N - 1)/N of the one AVL's C2 menu sets for the same
//!   lift, which loops without the weight.
//! - A run case without a speed, and two options that set the same thing, are
//!   refused with the reason.

use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use volar_io::run::flight::{FlightReferences, looping_flight};
use volar_io::run::mass::MassValues;
use volar_io::run::tables::{Constraint, IPTOT, Parameter};
use volar_testdata::{runs_dir, test_id};

fn volar(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let out = volar(dir, args);
    let why = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {why}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A folder with the sample files, for this test alone.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-load-factor-{name}-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), dir.join(e.file_name())).unwrap();
        }
    }
    dir
}

/// `run` (from a sample) with run case `case`'s lines of these variables
/// driven by these constraints, written to `edited.run` with every digit.
fn write_run(dir: &Path, run: &str, case: usize, lines: &[(&str, &str, f64)]) {
    let text = std::fs::read_to_string(dir.join(run)).unwrap();
    let mut left = lines.to_vec();
    let mut at = 0;
    let rows: Vec<String> = (text.lines())
        .map(|row| {
            at += usize::from(row.trim_start().starts_with("Run case"));
            let name = row.split("->").next().unwrap().trim();
            let hit = (at == case && row.contains("->"))
                .then(|| left.iter().position(|l| l.0 == name))
                .flatten();
            hit.map_or(row.to_string(), |k| {
                let (variable, constraint, value) = left.remove(k);
                format!(" {variable:<12} ->  {constraint:<12}=   {value:.17e}")
            })
        })
        .collect();
    assert!(left.is_empty(), "{left:?}");
    std::fs::write(dir.join("edited.run"), rows.join("\n") + "\n").unwrap();
}

/// Every number of `a` and `b`, at the same places, within 1e-11 of each other
/// or of the largest number beside it.
fn assert_same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>());
            for (k, v) in x {
                assert_same(v, &y[k], &format!("{at}/{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}");
            for (k, (v, w)) in x.iter().zip(y).enumerate() {
                assert_same(v, w, &format!("{at}/{k}"));
            }
        }
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-11 * (1.0 + x.abs()), "{at}: {x} {y}");
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

/// The mass, gravity, density and speed of a sample's run case, the length
/// unit in its mass file's units, and Sref, Cref and Bref.
struct Sample {
    name: &'static str,
    case: usize,
    mass: f64,
    gravity: f64,
    density: f64,
    speed: f64,
    unit: f64,
    refs: [f64; 3],
}

const B737: Sample = Sample {
    name: "b737",
    case: 1,
    mass: 77146.0,
    gravity: 9.81,
    density: 0.38,
    speed: 250.0,
    unit: 0.3048,
    refs: [1260.0, 11.0, 113.0],
};

impl Sample {
    /// CL = N W / (q S) and qc/2V = (N - 1) g Cref / (2 V^2) at `speed`.
    fn pull_up(&self, n: f64, speed: f64) -> (f64, f64) {
        let area = self.refs[0] * self.unit * self.unit;
        let pressure = 0.5 * self.density * speed * speed;
        let cl = n * self.mass * self.gravity / (pressure * area);
        let chord = self.refs[1] * self.unit;
        (cl, (n - 1.0) * self.gravity * chord / (2.0 * speed * speed))
    }

    /// `--load-factor n` (at `--velocity`) beside the `.run` file's lines.
    fn check(&self, dir: &Path, n: f64, velocity: Option<f64>) {
        let (cl, q) = self.pull_up(n, velocity.unwrap_or(self.speed));
        let zero = [("pb/2V", "pb/2V", 0.0), ("rb/2V", "rb/2V", 0.0)];
        let mut lines = vec![("alpha", "CL", cl), ("qc/2V", "qc/2V", q)];
        lines.extend(zero);
        write_run(dir, &format!("{}.run", self.name), self.case, &lines);
        let model = format!("{}.avl", self.name);
        let case = format!("--case={}", self.case);
        let factor = format!("--load-factor={n}");
        let speed = velocity.map(|v| format!("--velocity={v}"));
        let plain = ["trim", &model, &case, "--json", "-q"];
        let mut asked = plain.to_vec();
        asked.push(&factor);
        asked.extend(speed.as_deref());
        let got = json(dir, &asked);
        let want = json(dir, &[&plain[..], &["--run=edited.run"]].concat());
        let state = &got["cases"][0]["state"];
        assert!((got["cases"][0]["totals"]["CL"].as_f64().unwrap() - cl).abs() < 1e-9);
        assert!(state["alpha"].is_number(), "{state}");
        assert_same(&got["cases"], &want["cases"], &format!("{} {n}", self.name));
    }
}

#[test]
fn a_pull_up_is_the_run_files_lines() {
    let dir = folder("lines");
    B737.check(&dir, 2.0, None);
    B737.check(&dir, -0.5, None);
    B737.check(&dir, 0.0, Some(220.0));
    B737.check(&dir, 1.3, Some(200.0));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_banked_run_case_pulls_up_with_its_wings_level() {
    let dir = folder("banked");
    let bd = Sample {
        name: "bd",
        case: 6,
        mass: 0.9195,
        gravity: 9.81,
        density: 1.225,
        speed: 7.04475,
        unit: 0.0254,
        refs: [1000.0, 10.0, 116.6],
    };
    bd.check(&dir, 1.0, None);
    bd.check(&dir, 1.5, None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn at_one_it_is_level_flight() {
    let dir = folder("level");
    let speed = "--velocity=230";
    for command in ["trim", "derivs", "hinge", "shear", "loads", "pressures"] {
        let args = [command, "b737.avl", speed, "-q"];
        let level = volar(&dir, &args);
        let same = volar(&dir, &[&args[..], &["--load-factor=1"]].concat());
        assert_eq!(level.status.code(), Some(0), "{command}");
        assert!(level.stdout == same.stdout, "{command}");
        let more = volar(&dir, &[&args[..], &["--load-factor=2"]].concat());
        assert_eq!(more.status.code(), Some(0), "{command}");
        assert!(more.stdout != level.stdout, "{command}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// AVL's C2 menu turns at V / R with R = m / (rho S CL / 2), as if the lift
/// had no weight to carry: N g / V where the pull-up has (N - 1) g / V.
#[test]
fn the_pitch_rate_beside_avls_loop() {
    for n in [1.25, 2.0, 3.8] {
        let (cl, q) = B737.pull_up(n, B737.speed);
        let mut p = [0.0; IPTOT];
        for (k, value) in [
            (Parameter::Cl, cl),
            (Parameter::Velocity, B737.speed),
            (Parameter::Density, B737.density),
            (Parameter::Gravity, B737.gravity),
            (Parameter::Mass, B737.mass),
        ] {
            p[k as usize] = value;
        }
        let mass = MassValues {
            length_unit: B737.unit,
            ..MassValues::default()
        };
        let [sref, cref, bref] = B737.refs;
        let refs = FlightReferences { sref, cref, bref };
        let (mut icon, mut conval) = ([0; 12], [0.0; 12]);
        looping_flight(&mut icon, &mut conval, &mut p, 1, refs, &mass);
        assert!((p[Parameter::LoadFactor as usize] - n).abs() < 1e-12 * n);
        let loop_rate = conval[Constraint::PitchRate.index() - 1];
        let want = loop_rate * (n - 1.0) / n;
        assert!((q - want).abs() < 1e-13 * loop_rate, "{n}: {q} {want}");
    }
}

#[test]
fn refused_with_the_reason() {
    let dir = folder("refused");
    let refused = |args: &[&str], code: i32| -> String {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        String::from_utf8(out.stderr).unwrap().replace("\r\n", "\n")
    };
    // test.run's cases have no speed.
    let said = refused(&["trim", "test.avl", "--load-factor=2", "-q"], 1);
    assert_eq!(
        said,
        "volar trim: --load-factor 2: run case 1 of test.run has no velocity above zero; give \
         one with --velocity\n"
    );
    let speed = [
        "derivs",
        "test.avl",
        "--load-factor=2",
        "--velocity=30",
        "-q",
    ];
    assert_eq!(volar(&dir, &speed).status.code(), Some(0));
    // No run cases at all.
    std::fs::remove_file(dir.join("test.run")).unwrap();
    let said = refused(&["loads", "test.avl", "--load-factor=2", "-q"], 1);
    assert_eq!(
        said,
        "volar loads: --load-factor changes a run case of a .run file, and test.avl has none \
         (test.run can't be read)\n"
    );
    // Weightless: the mass file's gravity of zero stands where the run case has none.
    let run = std::fs::read_to_string(dir.join("b737.run")).unwrap();
    let mass = std::fs::read_to_string(dir.join("b737.mass")).unwrap();
    let edit = |text: &str, key: &str| -> String {
        let row = text
            .lines()
            .find(|l| l.trim_start().starts_with(key))
            .unwrap();
        text.replace(row, &format!(" {key} = 0.0"))
    };
    std::fs::write(dir.join("b737.run"), edit(&run, "grav.acc.")).unwrap();
    std::fs::write(dir.join("b737.mass"), edit(&mass, "g ")).unwrap();
    let said = refused(&["trim", "b737.avl", "--load-factor=-1.5", "-q"], 1);
    assert_eq!(
        said,
        "volar trim: --load-factor -1.5: run case 1 of b737.run has no gravity above zero\n"
    );
    // Two options for one thing.
    for (command, other) in [
        ("trim", "--cl=0.5"),
        ("trim", "--alpha=1"),
        ("derivs", "--pitch-rate=0.01"),
        ("grid", "--cl=0.5"),
    ] {
        let said = refused(&[command, "b737.avl", "--load-factor=2", other], 2);
        assert!(
            said.contains("cannot be used with") && said.contains("--load-factor <N>"),
            "{said}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
