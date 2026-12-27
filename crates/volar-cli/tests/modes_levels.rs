//! T1613: `volar modes --levels CAT,CLASS` adds each named mode's
//! MIL-F-8785C level (`volar_dyn::hq::mode_level`) and the short period's
//! control anticipation parameter, n/alpha and pair level to `--table` (a
//! block under the table) and `--json` (fields per mode).
//!
//! - plane and b737 run case 1, every category with a class each: the JSON
//!   fields equal the library's from `lift_and_slope` and `mode_infos` of
//!   the case's own system (bit for bit), and each table line holds the
//!   same levels.
//! - A bad category or class is refused with clap's exact message; the
//!   option needs `--table` or `--json`.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_cli::dynamics::{CaseSystem, Loaded, Outcome, session_systems};
use volar_dyn::eigen::{Mode, eigenmodes};
use volar_dyn::names::mode_infos;
use volar_dyn::sysmat::ip;
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::runs_dir;

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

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
    match out.remove(0) {
        (_, Outcome::System(cs)) => *cs,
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

/// Case 1's modes in the text order.
fn library(path: &Path) -> (CaseSystem, Vec<Mode>) {
    let cs = case_system(path, 1);
    let vee = cs.inputs.parval[ip::VEE];
    let mut modes = eigenmodes(&cs.system.a, vee, cs.inputs.bref, cs.inputs.unitl).unwrap();
    modes.sort_by(|a, b| {
        a.value
            .re
            .total_cmp(&b.value.re)
            .then(b.value.im.total_cmp(&a.value.im))
    });
    (cs, modes)
}

use volar_dyn::ModeName;
use volar_dyn::hq::{
    AircraftClass, Category, Level, control_anticipation, lift_and_slope, load_factor_per_alpha,
    mode_level, short_period_pair_level,
};

fn level_json(l: Level) -> serde_json::Value {
    serde_json::to_value(l).unwrap()
}

fn level_text(l: Level) -> &'static str {
    match l {
        Level::One => "1",
        Level::Two => "2",
        Level::Three => "3",
        Level::Worse => "worse",
    }
}

/// T2236: what each level means, as the sweep summary words it.
fn meaning(l: Level) -> &'static str {
    match l {
        Level::One => "satisfactory",
        Level::Two => "acceptable",
        Level::Three => "controllable",
        Level::Worse => "worse than Level 3",
    }
}

#[test]
fn level_meanings_are_the_sweep_words() {
    let words: Vec<&str> = [Level::One, Level::Two, Level::Three, Level::Worse]
        .into_iter()
        .map(meaning)
        .collect();
    assert_eq!(words, volar_aero::sweep::LEVEL_WORDS);
}

#[test]
fn levels_equal_the_library() {
    let mut kinds = std::collections::BTreeSet::new();
    for (name, class, arg_class) in [
        ("plane", AircraftClass::I, "I"),
        ("b737", AircraftClass::III, "III"),
        ("bd", AircraftClass::I, "I"),
    ] {
        let path = sample(&format!("{name}.avl"));
        let p = path.to_str().unwrap();
        let (cs, modes) = library(&path);
        let vee = cs.inputs.parval[ip::VEE];
        let infos = mode_infos(&modes, vee);
        let (cl, cl_a) = lift_and_slope(&cs.inputs);
        let n_alpha = load_factor_per_alpha(cl, cl_a);
        for (cat, arg_cat) in [(Category::A, "A"), (Category::B, "B"), (Category::C, "C")] {
            let arg = format!("{arg_cat},{arg_class}");
            let out = volar(&["modes", p, "--json", "--levels", &arg, "--case", "1", "-q"]);
            assert_eq!(out.status.code(), Some(0), "{name} {arg}");
            let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            let js = v["cases"][0]["modes"].as_array().unwrap();
            assert_eq!(js.len(), modes.len());
            let mut short = 0;
            for (m, info) in js.iter().zip(&infos) {
                assert_eq!(
                    m["level"],
                    level_json(mode_level(info, cat, class)),
                    "{name} {arg}"
                );
                // T2238: the level's meaning, as the table prints it.
                let words = match mode_level(info, cat, class) {
                    Level::One => "satisfactory",
                    Level::Two => "acceptable",
                    Level::Three => "controllable",
                    Level::Worse => "worse than Level 3",
                };
                assert_eq!(m["level_words"].as_str(), Some(words), "{name} {arg}");
                // T1993: the requirement the level was judged by.
                assert_eq!(
                    m["requirement"].as_str(),
                    Some(volar_dyn::hq::requirement(info.name))
                );
                if info.name == ModeName::ShortPeriod {
                    let w = info.natural_frequency;
                    assert_eq!(m["cap"].as_f64().unwrap(), control_anticipation(w, n_alpha));
                    assert_eq!(m["n_alpha"].as_f64().unwrap(), n_alpha);
                    assert_eq!(
                        m["pair_level"],
                        level_json(short_period_pair_level(
                            info.damping_ratio,
                            w,
                            n_alpha,
                            cat,
                            class
                        ))
                    );
                    short += 1;
                } else {
                    assert!(m.get("cap").is_none() && m.get("pair_level").is_none());
                }
                // T2749: the roll mode's time constant.
                if info.name == ModeName::Roll {
                    let tau = info.time_to_half.map(|t| t / std::f64::consts::LN_2);
                    assert!(tau.is_some(), "{name}: it decays");
                    assert_eq!(m["time_constant"], serde_json::json!(tau));
                } else {
                    assert!(m.get("time_constant").is_none());
                }
                // T2732: the Dutch roll's ratio; nothing raised here.
                if info.name == ModeName::DutchRoll {
                    assert_eq!(m["roll_sideslip"], serde_json::json!(info.roll_sideslip));
                    let w = info.natural_frequency;
                    let product = w * w * info.roll_sideslip.unwrap(); // T2741
                    assert_eq!(m["omega2_phi_beta"], serde_json::json!(product));
                    let none = serde_json::json!([0.0, 0.0, 0.0]);
                    assert_eq!(m["damping_frequency_rise"], none);
                } else {
                    let keys = ["roll_sideslip", "omega2_phi_beta", "damping_frequency_rise"];
                    assert!(keys.iter().all(|k| m.get(k).is_none()));
                }
            }
            assert_eq!(short, 2, "{name}");
            // The table: one line per named mode, a pair once.
            let out = volar(&["modes", p, "--table", "--levels", &arg, "--case", "1", "-q"]);
            assert_eq!(out.status.code(), Some(0));
            let text = String::from_utf8(out.stdout).unwrap();
            let at = text
                .find("   MIL-F-8785C levels, category ")
                .expect("the block");
            let block: Vec<&str> = text[at..].lines().collect();
            let class_name = serde_json::to_value(class).unwrap();
            assert_eq!(
                block[0],
                format!(
                    "   MIL-F-8785C levels, category {arg_cat}, class {}:",
                    class_name.as_str().unwrap()
                )
            );
            let want: Vec<String> = modes
                .iter()
                .zip(&infos)
                .filter(|(m, _)| m.value.im >= 0.0)
                .map(|(_, info)| {
                    // T2236: the level with what it means.
                    let l = mode_level(info, cat, class);
                    format!(
                        "   {:<14}  level {} ({})",
                        info.name.label(),
                        level_text(l),
                        meaning(l)
                    )
                })
                .collect();
            assert_eq!(block.len(), want.len() + 1, "{text}");
            for ((line, w), info) in block[1..]
                .iter()
                .zip(&want)
                .zip(infos.iter().zip(&modes).filter(|(_, m)| m.value.im >= 0.0))
            {
                assert!(line.starts_with(w.as_str()), "{line} vs {w}");
                // T1990: each line ends with the requirement it was judged by.
                let req = volar_dyn::hq::requirement(info.0.name);
                let tail = if info.0.name == ModeName::ShortPeriod {
                    format!(" (level by {req})")
                } else if info.0.name == ModeName::DutchRoll {
                    // T2732: the ratio before it; both samples are under 20.
                    let ratio = info.0.roll_sideslip.unwrap();
                    let product = info.0.natural_frequency.powi(2) * ratio;
                    assert!(product < 20.0);
                    // T2743: the product, which raises nothing here.
                    format!(
                        "; |phi/beta| {ratio:.4e}, omega^2 |phi/beta| {product:.4e} (rad/s)^2 \
                         up to 20 raises no limit (level by {req})"
                    )
                } else {
                    // T2746: the number the level was judged by.
                    let i = info.0;
                    let double = i
                        .time_to_double
                        .map(|t| format!("time to double {t:.4e} s"));
                    let number = match (i.name, double) {
                        (ModeName::Roll, _) => {
                            let tau = i.time_to_half.unwrap() / std::f64::consts::LN_2;
                            assert!((tau * info.1.value.re + 1.0).abs() < 1e-12);
                            format!("time constant {tau:.4e} s")
                        }
                        (ModeName::Spiral, Some(d)) => d,
                        (ModeName::Spiral, None) => "no time to double (it does not grow)".into(),
                        (_, Some(d)) => format!("damping ratio {:.4e}, {d}", i.damping_ratio),
                        (_, None) => format!("damping ratio {:.4e}", i.damping_ratio),
                    };
                    kinds.insert((i.name.label(), i.time_to_double.is_some()));
                    format!("; {number} (level by {req})")
                };
                assert!(line.ends_with(&tail), "{line}");
            }
        }
    }
    // A growing spiral (plane) and a decaying one (b737, bd).
    let seen: Vec<_> = kinds.into_iter().collect();
    let want = [
        ("phugoid", false),
        ("roll", false),
        ("spiral", false),
        ("spiral", true),
    ];
    assert_eq!(seen, want);
}

/// T2732: suprad's run case 5 has the one Dutch roll of the samples past
/// Table VI's 20 (rad/s)^2: its line and its JSON give the raised limits.
#[test]
fn a_ratio_past_twenty_names_the_raised_limits() {
    let p = sample("suprad.avl");
    let p = p.to_str().unwrap();
    let args = ["modes", p, "--levels", "B,II-L", "--case", "5", "-q"];
    let out = volar(&[&args[..], &["--json"]].concat());
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let modes = v["cases"][0]["modes"].as_array().unwrap();
    let roll = modes.iter().find(|m| m["name"] == "dutch_roll").unwrap();
    let num = |v: &serde_json::Value| v.as_f64().unwrap();
    let ratio = num(&roll["roll_sideslip"]);
    let product = num(&roll["natural_frequency"]).powi(2) * ratio;
    assert!((product - 28.611).abs() < 0.001, "{product}");
    assert_eq!(num(&roll["omega2_phi_beta"]), product); // T2741
    for (k, per) in [0.014, 0.009, 0.004].into_iter().enumerate() {
        let rise = num(&roll["damping_frequency_rise"][k]);
        assert!((rise - per * (product - 20.0)).abs() <= 1e-15, "{rise}");
    }
    let out = volar(&[&args[..], &["--table"]].concat());
    let text = String::from_utf8(out.stdout).unwrap();
    let line = text.lines().find(|l| l.contains("Dutch roll      level"));
    let rise = |k: usize| num(&roll["damping_frequency_rise"][k]);
    let want = format!(
        "   Dutch roll      level 1 (satisfactory); |phi/beta| {ratio:.4e}, omega^2 |phi/beta| \
         {product:.4e} (rad/s)^2 over 20 raises the damping times frequency limits of Levels 1, 2 \
         and 3 by {:.4e}, {:.4e} and {:.4e} rad/s (level by {})",
        rise(0),
        rise(1),
        rise(2),
        volar_dyn::hq::requirement(ModeName::DutchRoll)
    );
    assert_eq!(line, Some(want.as_str()));
}

#[test]
fn bad_levels_are_refused() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    for bad in ["D,IIL", "A", "A,II", "a,I"] {
        let out = volar(&["modes", p, "--json", "--levels", bad]);
        assert_eq!(out.status.code(), Some(2), "{bad}");
        assert!(out.stdout.is_empty());
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            err.starts_with(&format!(
                "error: invalid value '{bad}' for '--levels <CAT,CLASS>': expected CAT,CLASS such as A,IIL \
                 (CAT A, B or C; CLASS I, IIL, IIC, III or IV), not `{bad}`\n"
            )),
            "{err}"
        );
    }
    let out = volar(&["modes", p, "--levels", "A,IIL"]);
    assert_eq!(out.status.code(), Some(2));
    // II-L and II-C as the JSON writes them are accepted too.
    let out = volar(&["modes", p, "--json", "--levels", "C,II-C", "-q"]);
    assert_eq!(out.status.code(), Some(0));
}

/// T1914: `--json --levels` names the category and class at the top, as
/// the option names them (`II-L` given reads as `IIL`); without the option
/// the key is absent.
#[test]
fn json_names_the_levels() {
    let path = sample("plane.avl");
    let p = path.to_str().unwrap();
    let json = |extra: &[&str]| {
        let mut args = vec!["modes", p, "--json", "--case", "1", "-q"];
        args.extend(extra);
        let out = volar(&args);
        assert_eq!(out.status.code(), Some(0), "{extra:?}");
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    for cat in ["A", "B", "C"] {
        for class in ["I", "IIL", "IIC", "III", "IV"] {
            let v = json(&["--levels", &format!("{cat},{class}")]);
            assert_eq!(
                v["levels"],
                serde_json::json!({"category": cat, "class": class}),
                "{cat},{class}"
            );
        }
    }
    assert_eq!(
        json(&["--levels", "C,II-C"])["levels"],
        serde_json::json!({"category": "C", "class": "IIC"})
    );
    assert!(json(&[]).get("levels").is_none());
}

/// T2237: docs/dynamics.md's levels example is `volar modes --table
/// --levels A,I` for plane case 1, exactly with glibc's math (the printed
/// numbers are pinned there, as the reference outputs are); off glibc the
/// words and the count of numbers are exact.
#[test]
fn the_docs_example_is_the_output() {
    let page = volar_testdata::doc_text("docs/dynamics.md");
    let at = page
        .find("```text\n   MIL-F-8785C levels")
        .expect("the example")
        + "```text\n".len();
    let doc = &page[at..at + page[at..].find("```").unwrap()];
    let p = sample("plane.avl");
    let out = volar(&[
        "modes",
        p.to_str().unwrap(),
        "--table",
        "--levels",
        "A,I",
        "--case",
        "1",
        "-q",
    ]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    let got = &text[text.find("   MIL-F-8785C levels").unwrap()..];
    if volar_testdata::GLIBC_MATH {
        assert_eq!(got, doc);
        return;
    }
    let split = |s: &str| -> (Vec<String>, Vec<f64>) {
        let mut words = Vec::new();
        let mut nums = Vec::new();
        for w in s.split_whitespace() {
            match w.trim_end_matches([',', ';']).parse::<f64>() {
                Ok(x) if w.contains('e') => nums.push(x),
                _ => words.push(w.to_string()),
            }
        }
        (words, nums)
    };
    let (gw, gn) = split(got);
    let (dw, dn) = split(doc);
    assert_eq!(gw, dw);
    assert_eq!(gn.len(), dn.len());
}

/// T2756: the short period's `--table --levels` lines say when it is two
/// real roots: supergee with the rate terms (both lines, with the one
/// motion's frequency and damping ratio), not without them.
#[test]
fn two_real_roots_are_named_in_the_table() {
    let p = sample("supergee.avl");
    let args = ["modes", p.to_str().unwrap(), "--levels", "A,IIL", "-q"];
    let run = |extra: &[&str]| {
        let out = volar(&[&args[..], extra].concat());
        assert_eq!(out.status.code(), Some(0), "{extra:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let v: serde_json::Value = serde_json::from_str(&run(&["--rate-terms", "--json"])).unwrap();
    let roots: Vec<f64> = (v["cases"][0]["modes"].as_array().unwrap().iter())
        .filter(|m| m["name"] == "short_period")
        .map(|m| m["re"].as_f64().unwrap())
        .collect();
    let w = (roots[0] * roots[1]).sqrt();
    let want = format!(
        ", pair level 3 (controllable), its two real roots judged as one motion: frequency \
         {w:.4e} rad/s, damping ratio {:.4e} (level by {})",
        -(roots[0] + roots[1]) / (2.0 * w),
        volar_dyn::hq::requirement(ModeName::ShortPeriod)
    );
    let text = run(&["--rate-terms", "--table"]);
    let lines: Vec<&str> = (text.lines())
        .filter(|l| l.starts_with("   short period    level"))
        .collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines.iter().all(|l| l.ends_with(&want)), "{lines:?}");
    assert!(!run(&["--table"]).contains("real roots"));

    // T3026: the pair without the levels, in JSON and under the table.
    let pair = |v: &serde_json::Value| -> Vec<Option<(f64, f64)>> {
        let of = |m: &serde_json::Value, k: &str| m.get(k).map(|x| x.as_f64().unwrap());
        (v["cases"][0]["modes"].as_array().unwrap().iter())
            .map(|m| Some((of(m, "pair_frequency")?, of(m, "pair_damping_ratio")?)))
            .collect()
    };
    let modes = v["cases"][0]["modes"].as_array().unwrap();
    for (m, pair) in modes.iter().zip(pair(&v)) {
        let short = m["name"] == "short_period";
        assert_eq!(pair.is_some(), short);
        if let Some((frequency, zeta)) = pair {
            assert!((frequency / w - 1.0).abs() < 4e-15, "{frequency} {w}");
            let want = -(roots[0] + roots[1]) / (2.0 * w);
            assert!((zeta / want - 1.0).abs() < 4e-15 && zeta > 1.0);
        }
    }
    let plain = |extra: &[&str]| {
        let args = [&["modes", args[1], "-q"], extra].concat();
        String::from_utf8(volar(&args).stdout).unwrap()
    };
    let without = serde_json::from_str(&plain(&["--json"])).unwrap();
    assert!(pair(&without).iter().all(Option::is_none));
    let told = format!(
        "\n   short period: two real roots, as one motion: frequency {w:.4e} rad/s, damping \
         ratio {:.4e}\n",
        -(roots[0] + roots[1]) / (2.0 * w)
    );
    let text = plain(&["--rate-terms", "--table"]);
    assert_eq!(text.matches(&told).count(), 1, "{text}");
    assert!(!plain(&["--table"]).contains("real roots"));
}

/// T3370: supra in air 20 times as dense, which damps its yawing as a
/// strong rudder damper would: its Dutch roll is two real roots, and the
/// table, with and without the levels, and the JSON tell the frequency and
/// damping ratio of the two as one motion, `sqrt(a b)` and `-(a + b) / (2
/// sqrt(a b))`. In its own air the Dutch roll oscillates and nothing is said.
#[test]
fn a_dutch_roll_of_two_real_roots_is_named_in_the_table() {
    let dir = std::env::temp_dir().join(format!("volar-thick-air-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let from = sample("supra.avl");
    for file in std::fs::read_dir(from.parent().unwrap()).unwrap() {
        let file = file.unwrap().path();
        let end = file.extension().and_then(|e| e.to_str());
        if end == Some("dat") || file.file_stem() == from.file_stem() {
            std::fs::copy(&file, dir.join(file.file_name().unwrap())).unwrap();
        }
    }
    let model = dir.join("supra.avl");
    let run = |extra: &[&str]| {
        let args = [
            &["modes", model.to_str().unwrap(), "--case", "1", "-q"],
            extra,
        ]
        .concat();
        let out = volar(&args);
        assert_eq!(out.status.code(), Some(0), "{extra:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let json = |extra: &[&str]| -> Vec<serde_json::Value> {
        let v: serde_json::Value =
            serde_json::from_str(&run(&[&["--json"], extra].concat())).unwrap();
        v["cases"][0]["modes"].as_array().unwrap().clone()
    };
    let levels = ["--levels", "A,I"];
    for extra in [&[][..], &levels] {
        assert!(
            json(extra)
                .iter()
                .all(|m| m.get("pair_frequency").is_none())
        );
        assert!(!run(&[&["--table"], extra].concat()).contains("two real roots"));
    }

    let own = std::fs::read_to_string(dir.join("supra.run")).unwrap();
    let thick = own.replace("density   =   1.22500 ", "density   =   24.5000 ");
    assert_ne!(own, thick);
    std::fs::write(dir.join("supra.run"), thick).unwrap();
    let f = |m: &serde_json::Value, key: &str| m[key].as_f64().unwrap();
    for extra in [&[][..], &levels] {
        let modes = json(extra);
        let halves: Vec<_> = (modes.iter())
            .filter(|m| m["name"] == "dutch_roll")
            .collect();
        assert_eq!(halves.len(), 2);
        let [a, b] = [f(halves[0], "re"), f(halves[1], "re")];
        assert!(a < 0.0 && b < 0.0 && a != b, "{a} {b}");
        let (w, zeta) = ((a * b).sqrt(), -(a + b) / (2.0 * (a * b).sqrt()));
        for m in &modes {
            let half = m["name"] == "dutch_roll";
            // The dense air makes two real roots of the short period too.
            let pair = half || m["name"] == "short_period";
            assert_eq!(m.get("pair_frequency").is_some(), pair);
            assert_eq!(m.get("pair_damping_ratio").is_some(), pair);
            assert!(!pair || f(m, "im") == 0.0);
            if half {
                assert!((f(m, "pair_frequency") / w - 1.0).abs() < 4e-15);
                assert!((f(m, "pair_damping_ratio") / zeta - 1.0).abs() < 4e-15);
            }
        }
        let text = run(&[&["--table"], extra].concat());
        let told = format!(
            "\n   Dutch roll: two real roots, as one motion: frequency {w:.4e} rad/s, damping \
             ratio {zeta:.4e}\n"
        );
        assert_eq!(text.matches(&told).count(), 1, "{text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2755: plane with its reference point 0.60 to 1.00 ft aft (it is
/// unstable there): in every case two modes are the short period and two the
/// phugoid, both halves of an oscillation have one name, and from 0.70 on,
/// where the slow short period root and a phugoid root have met and
/// oscillate, that oscillation is the phugoid at every step and the short
/// period, one of its roots growing, is below Level 3.
#[test]
fn an_aft_center_of_gravity_names_whole_oscillations() {
    let dir = std::env::temp_dir().join(format!("volar-aft-cg-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(sample("plane.avl"), dir.join("aft.avl")).unwrap();
    for x in ["0.60", "0.70", "0.75", "0.80", "0.90", "1.00"] {
        for (end, from) in [("run", "0.246300E-01"), ("mass", "0.02463")] {
            let text = std::fs::read_to_string(sample(&format!("plane.{end}"))).unwrap();
            assert_eq!(text.matches(from).count(), 1);
            std::fs::write(dir.join(format!("aft.{end}")), text.replace(from, x)).unwrap();
        }
        let model = dir.join("aft.avl");
        let args = [
            "modes",
            model.to_str().unwrap(),
            "--json",
            "-q",
            "--levels",
            "A,I",
        ];
        let out = volar(&args);
        assert_eq!(out.status.code(), Some(0), "{x}");
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let modes = v["cases"][0]["modes"].as_array().unwrap();
        let of = |name: &str| -> Vec<(f64, f64)> {
            (modes.iter())
                .filter(|m| m["name"] == name)
                .map(|m| (m["re"].as_f64().unwrap(), m["im"].as_f64().unwrap()))
                .collect()
        };
        let (short, phugoid) = (of("short_period"), of("phugoid"));
        assert_eq!(
            (short.len(), phugoid.len()),
            (2, 2),
            "{x}: {short:?} {phugoid:?}"
        );
        assert!(short.iter().all(|r| r.1 == 0.0), "{x}: {short:?}");
        let split = x == "0.60";
        assert_eq!(phugoid[0].1 == 0.0, split, "{x}: {phugoid:?}");
        assert_eq!(phugoid[0].1, -phugoid[1].1, "{x}: {phugoid:?}");
        assert_eq!(short.iter().any(|r| r.0 > 0.0), !split, "{x}: {short:?}");
        let pair: Vec<&serde_json::Value> = (modes.iter())
            .filter(|m| m["name"] == "short_period")
            .map(|m| &m["pair_level"])
            .collect();
        assert_eq!(pair, [if split { "one" } else { "worse" }; 2], "{x}");
        let cap = modes.iter().find(|m| m["name"] == "short_period").unwrap();
        assert_eq!(cap["cap"] == "NaN", !split, "{x}");
        // T2756: the table says so.
        let table = [
            "modes",
            model.to_str().unwrap(),
            "--table",
            "-q",
            "--levels",
            "A,I",
        ];
        let text = String::from_utf8(volar(&table).stdout).unwrap();
        let grows = "CAP NaN (rad/s)^2/g, n/alpha ";
        let end = ", pair level worse (worse than Level 3), one of its two real roots grows \
                   (past the maneuver point): no frequency (level by ";
        let told = (text.lines()).filter(|l| l.contains(grows) && l.contains(end));
        assert_eq!(told.count(), if split { 0 } else { 2 }, "{x}: {text}");
        assert_eq!(
            text.matches("judged as one motion").count(),
            if split { 2 } else { 0 }
        );
        // T3026: without the levels one line says it, and the JSON has no
        // frequency.
        let plain = String::from_utf8(volar(&table[..4]).stdout).unwrap();
        let grows = "\n   short period: two real roots, one of which grows (past the maneuver \
                     point): no frequency\n";
        assert_eq!(plain.contains(grows), !split, "{x}: {plain}");
        for key in ["pair_frequency", "pair_damping_ratio"] {
            assert_eq!(cap[key] == "NaN", !split, "{x}");
            assert_eq!(cap[key].is_f64(), split, "{x}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
