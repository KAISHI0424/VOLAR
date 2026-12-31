//! T3048: a roll mode and a spiral that meet and oscillate are named
//! "roll-spiral", not a second Dutch roll. The model is supra with six times
//! its inner wing's dihedral; its run case 1 is solved with a rising roll
//! inertia, which slows the roll mode until it meets the spiral (between 120
//! and 150 times supra's own Ixx).

use assert_cmd::Command;
use volar_testdata::{runs_dir, test_id};

/// The answer of `volar` in a folder with `sweep.toml` and supra's files, its
/// inner wing's dihedral `dihedral` and run case 1's Ixx `scale` times its own.
fn volar(dihedral: f64, scale: f64, sweep: &str, args: &[&str]) -> String {
    let dir = std::env::temp_dir().join(format!("volar-roll-spiral-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let read = |f: &str| {
        std::fs::read_to_string(runs_dir().join(f))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let avl = read("supra.avl");
    let line = "1.0  1.0  0.0437 ";
    assert_eq!(avl.matches(line).count(), 1);
    std::fs::write(
        dir.join("supra.avl"),
        avl.replace(line, &format!("1.0  1.0  {dihedral} ")),
    )
    .unwrap();
    let run = read("supra.run");
    let (first, rest) = run.split_at(run.find("Run case  2").unwrap());
    let own = "Ixx       =  0.474178 ";
    assert_eq!(first.matches(own).count(), 1);
    let first = first.replace(own, &format!("Ixx       =  {} ", 0.474178 * scale));
    std::fs::write(dir.join("supra.run"), first + rest).unwrap();
    std::fs::write(dir.join("sweep.toml"), sweep).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let f = f.unwrap().path();
        if f.extension().is_some_and(|e| e == "dat") || f.ends_with("supra.mass") {
            std::fs::copy(&f, dir.join(f.file_name().unwrap())).unwrap();
        }
    }
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(args)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// The answer of `volar modes supra.avl --case 1` with `args`, with six times
/// supra's dihedral.
fn modes(scale: f64, args: &[&str]) -> String {
    let own = ["modes", "supra.avl", "--case", "1", "-q"];
    volar(0.2622, scale, "", &[&own[..], args].concat())
}

/// A lateral mode with im >= 0: its name, eigenvalue and the size of its
/// sideslip velocity over that of its bank angle.
#[derive(Debug)]
struct Lateral {
    name: String,
    re: f64,
    im: f64,
    sideslip: f64,
}

fn lateral(scale: f64) -> Vec<Lateral> {
    let v: serde_json::Value = serde_json::from_str(&modes(scale, &["--json"])).unwrap();
    let size = |m: &serde_json::Value, state: &str| {
        let s = m["vector"].as_array().unwrap();
        let s = s.iter().find(|s| s["state"] == state).unwrap();
        s["re"].as_f64().unwrap().hypot(s["im"].as_f64().unwrap())
    };
    v["cases"][0]["modes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["im"].as_f64().unwrap() >= 0.0 && size(m, "phi") > size(m, "the"))
        .map(|m| Lateral {
            name: m["name"].as_str().unwrap().into(),
            re: m["re"].as_f64().unwrap(),
            im: m["im"].as_f64().unwrap(),
            sideslip: size(m, "v") / size(m, "phi"),
        })
        .collect()
}

#[test]
fn the_roll_mode_and_the_spiral_join_into_one_named_pair() {
    // Apart: the five classical modes.
    let apart = lateral(120.0);
    let names: Vec<&str> = apart.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["dutch_roll", "roll", "spiral"]);
    let (roll, spiral) = (&apart[1], &apart[2]);
    let mut dutch = apart[0].re.hypot(apart[0].im);
    // Joined, near where the two were (their mean, as they met), and the
    // Dutch roll goes on from its own place.
    let mean = 0.5 * (roll.re + spiral.re);
    for scale in [150.0, 200.0, 400.0] {
        let m = lateral(scale);
        let names: Vec<&str> = m.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["dutch_roll", "roll_spiral"], "{scale}");
        if scale == 150.0 {
            assert!((m[1].re / mean - 1.0).abs() < 0.25, "{m:?} {mean}");
        }
        assert!(m[1].re.hypot(m[1].im) < spiral.re.hypot(roll.re), "{m:?}");
        let size = m[0].re.hypot(m[0].im);
        assert!((size / dutch - 1.0).abs() < 0.03, "{m:?} {dutch}");
        dutch = size;
        // By the eigenvectors: a Dutch roll sideslips, a roll mode, a spiral
        // and the two joined bank with little sideslip.
        assert!(m[0].sideslip > 40.0 * m[1].sideslip, "{m:?}");
        assert!((1.5..4.0).contains(&m[1].sideslip), "{m:?}");
    }
    assert!((1.0..3.0).contains(&spiral.sideslip) && (1.0..3.0).contains(&roll.sideslip));
}

#[test]
fn the_table_judges_the_pair_by_its_own_requirement() {
    for (scale, cat, level) in [
        (150.0, "B", "3 (controllable)"),
        (150.0, "C", "3 (controllable)"),
        (150.0, "A", "worse (worse than Level 3)"),
        (200.0, "B", "worse (worse than Level 3)"),
    ] {
        let t = modes(scale, &["--table", "--levels", &format!("{cat},IIL")]);
        let rows = |name: &str| t.lines().filter(|l| l.starts_with(name)).count();
        // Two rows of the pair and its level line; the same of the Dutch roll.
        assert_eq!(rows("   roll-spiral "), 3, "{t}");
        assert_eq!(rows("   Dutch roll "), 3, "{t}");
        // Its spiral is there, joined: no note that one is missing.
        assert!(!t.contains("no mode named"), "{t}");
        let line = t
            .lines()
            .find(|l| l.starts_with("   roll-spiral     level "))
            .unwrap();
        let pair = lateral(scale);
        let product: f64 = line
            .split("damping times frequency ")
            .nth(1)
            .unwrap()
            .split(' ')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        // zeta omega is the decay rate itself.
        assert!((product / -pair[1].re - 1.0).abs() < 1e-4, "{line}");
        assert_eq!(
            line,
            format!(
                "   roll-spiral     level {level}; damping times frequency {product:.4e} rad/s (level by MIL-F-8785C 3.3.1.4: coupled roll-spiral damping times frequency (none in Category A))"
            )
        );
    }
}

/// T3162: a sweep over the dihedral through the meeting point: each row has
/// the two real modes or the pair, with the numbers and levels of `volar
/// modes --json` on a file with that dihedral, and `NaN` in the others'
/// columns.
#[test]
fn a_sweep_has_the_two_modes_or_the_pair() {
    const MODES: [&str; 3] = ["roll", "spiral", "roll_spiral"];
    const KEYS: [&str; 5] = [
        "re",
        "im",
        "damping_ratio",
        "natural_frequency",
        "condition",
    ];
    let dihedrals = [0.0437, 0.22, 0.24, 0.3];
    let columns: Vec<String> = MODES
        .iter()
        .flat_map(|m| ["re", "im", "zeta", "wn", "cond"].map(|q| format!("{m}.{q}")))
        .chain(MODES.iter().map(|m| format!("{m}_level")))
        .collect();
    let sweep = format!(
        "[sweep]\nmodel = \"supra.avl\"\n\n[[parameter]]\npath = \"Inner Wing.scale_z\"\n\
         values = {dihedrals:?}\n\n[output]\ncolumns = {columns:?}\nhq_category = \"B\"\n\
         hq_class = \"IIL\"\n"
    );
    let csv = volar(0.0437, 150.0, &sweep, &["sweep", "sweep.toml", "-q"]);
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let first = head.iter().position(|h| *h == "roll.re").unwrap();
    assert_eq!(head[first..head.len() - 1], columns);
    for (dihedral, joined) in dihedrals.into_iter().zip([false, false, true, true]) {
        let cells: Vec<f64> = lines.next().unwrap().split(',').collect::<Vec<_>>()
            [first..head.len() - 1]
            .iter()
            .map(|c| c.parse().unwrap())
            .collect();
        let answer = volar(
            dihedral,
            150.0,
            "",
            &[
                "modes",
                "supra.avl",
                "--case",
                "1",
                "-q",
                "--json",
                "--conditions",
                "--levels",
                "B,IIL",
            ],
        );
        let v: serde_json::Value = serde_json::from_str(&answer).unwrap();
        let modes = v["cases"][0]["modes"].as_array().unwrap();
        for (k, name) in MODES.iter().enumerate() {
            let mode = modes
                .iter()
                .find(|m| m["name"] == *name && m["im"].as_f64().unwrap() >= 0.0);
            assert_eq!(
                mode.is_some(),
                (*name == "roll_spiral") == joined,
                "{dihedral}"
            );
            let own = &cells[5 * k..5 * k + 5];
            let level = cells[5 * MODES.len() + k];
            let Some(mode) = mode else {
                assert!(own.iter().chain([&level]).all(|x| x.is_nan()), "{dihedral}");
                continue;
            };
            for (x, key) in own.iter().zip(KEYS) {
                let want = mode[key].as_f64().unwrap();
                assert!(
                    (x - want).abs() <= 1e-9 * want.abs(),
                    "{dihedral} {name} {key}: {x:e} {want:e}"
                );
            }
            let want = match mode["level"].as_str().unwrap() {
                "one" => 1.0,
                "two" => 2.0,
                "three" => 3.0,
                _ => 4.0,
            };
            assert_eq!(level, want, "{dihedral} {name}");
        }
    }
    assert_eq!(lines.next(), None);
}

/// T3164: over the speed the two part again, and `volar locus --crossings` says
/// where: at that speed the pair's two halves, or the two real roots, are one.
#[test]
fn the_locus_says_where_they_part() {
    let locus = |sweep: &str, more: &[&str]| -> serde_json::Value {
        let args = ["locus", "supra.avl", sweep, "--json", "-q"];
        let out = volar(0.2622, 120.0, "", &[&args[..], more].concat());
        serde_json::from_str(&out).unwrap()
    };
    let v = locus("--speed=3:60:12", &["--crossings"]);
    let all = v["meetings"].as_array().unwrap();
    let found = all.iter().find(|m| m["oscillation"] == "roll_spiral");
    let found = found.unwrap_or_else(|| panic!("{all:?}"));
    assert_eq!(found["reals"], serde_json::json!(["roll", "spiral"]));
    assert_eq!(found["does"], "parts");
    let (x, re) = (
        found["value"].as_f64().unwrap(),
        found["re"].as_f64().unwrap(),
    );
    let there = locus(&format!("--speed={x}:{}:2", x + 1.0), &[]);
    let at = |c: &str| there["series"][c][0].as_f64().unwrap();
    let mut far: Vec<f64> = (1..=there["names"].as_array().unwrap().len())
        .map(|k| (at(&format!("re{k}")) - re).hypot(at(&format!("im{k}"))))
        .collect();
    far.sort_by(f64::total_cmp);
    assert!(far[1] < 1e-6 && far[2] > 0.1, "{far:?}");
}
