//! T1338, T2939: `volar solve` and `volar trim --critical-mach` list each strip's critical Mach
//! number (Korn's equation), VOLAR's own.
//!
//! On b737 case 1 at Mach 0.78 (one 9.6% thick airfoil on the wing, flat
//! fuselage, tail and nacelles) and test.avl with section polars:
//!
//! - each strip's value is `compress::critical_mach` of the cl the JSON
//!   gives it, its thickness ratio and its quarter-chord sweep, bit for
//!   bit in the JSON and to the printed digits in the table;
//! - a strip is marked `past` when the Mach number is above its value,
//!   `near` within 0.05 below, and the JSON's two lists and the table's
//!   last line hold the same strips;
//! - the factor is 0.87, `--kappa`'s or `--wave-drag`'s;
//! - what the command prints without the option comes first, unchanged,
//!   and its JSON has none of the new keys.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_aero::compress::{critical_mach, quarter_chord_sweep, strip_thickness_ratios};
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_testdata::{runs_dir, workspace_root};

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-critical-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap().to_string();
        if name == "test.avl" || name.starts_with("b737") || name.ends_with(".dat") {
            std::fs::copy(&p, d.join(name)).unwrap();
        }
    }
    let data = workspace_root().join("tests/data/polars");
    for f in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(f), d.join(f)).unwrap();
    }
    d
}

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

fn stdout(dir: &Path, args: &[&str]) -> String {
    let (code, out, err) = run(dir, args);
    assert_eq!(code, Some(0), "{args:?}: {err}");
    out
}

/// The table's strip lines: the strip, its five numbers as printed, and
/// its mark.
fn table(text: &str) -> Vec<(usize, Vec<String>, String)> {
    let start = text.find("Critical Mach number of each strip").unwrap();
    text[start..]
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let strip: usize = f.first()?.parse().ok()?;
            if f.len() < 6 || f[1].parse::<f64>().is_err() {
                return None;
            }
            let numbers = f[1..6].iter().map(ToString::to_string).collect();
            Some((strip, numbers, f[6..].join(" ")))
        })
        .collect()
}

fn list(v: &Value) -> Vec<usize> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_u64().unwrap() as usize)
        .collect()
}

/// Checks text and JSON of `volar COMMAND ARGS --critical-mach EXTRA` at
/// Mach `mach` against the library with technology factor `kappa`;
/// returns the strips past and near.
fn check(
    dir: &Path,
    args: &[&str],
    extra: &[&str],
    mach: f64,
    kappa: f64,
) -> (Vec<usize>, Vec<usize>) {
    check_command("solve", dir, args, extra, mach, kappa)
}

fn check_command(
    command: &str,
    dir: &Path,
    args: &[&str],
    extra: &[&str],
    mach: f64,
    kappa: f64,
) -> (Vec<usize>, Vec<usize>) {
    let args = [&[command, "-q"], args, extra].concat();
    let with = [&args[..], &["--critical-mach"]].concat();
    let text = stdout(dir, &with);
    let v: Value = serde_json::from_str(&stdout(dir, &[&with[..], &["--json"]].concat())).unwrap();
    assert_eq!(v["kappa"].as_f64().unwrap(), kappa, "{args:?}");
    let case = &v["cases"][0];
    assert_eq!(case["state"]["Mach"].as_f64().unwrap(), mach);

    let avl_path = dir.join(args[2]);
    let avl = parse_avl(&std::fs::read_to_string(&avl_path).unwrap()).unwrap();
    let mesh = Mesh::from_avl(&avl, dir, false).unwrap();
    let t = strip_thickness_ratios(&avl, dir).unwrap();
    let strips: Vec<&Value> = case["surfaces"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["strips"].as_array().unwrap())
        .collect();
    let rows = table(&text);
    assert_eq!(strips.len(), mesh.strips.len());
    assert_eq!(rows.len(), mesh.strips.len());
    let (mut past, mut near) = (Vec::new(), Vec::new());
    for (j, (s, (strip, printed, mark))) in strips.iter().zip(&rows).enumerate() {
        assert_eq!(
            (s["number"].as_u64().unwrap() as usize, *strip),
            (j + 1, j + 1)
        );
        let f = |k: &str| s[k].as_f64().unwrap();
        let sweep = quarter_chord_sweep(&mesh.strips[j]);
        let mcr = critical_mach(f("cl"), t[j], sweep, kappa);
        assert_eq!(f("mcr"), mcr, "strip {strip}");
        assert_eq!(f("t_c"), t[j], "strip {strip}");
        assert_eq!(f("sweep"), sweep.to_degrees(), "strip {strip}");
        let want = [
            format!("{:.4}", f("cl")),
            format!("{:.4}", t[j]),
            format!("{:.3}", sweep.to_degrees()),
            format!("{mcr:.4}"),
            format!("{:.4}", mach - mcr),
        ];
        assert_eq!(printed[..], want, "strip {strip}");
        let want = if mach > mcr {
            past.push(j + 1);
            "past"
        } else if mach > mcr - 0.05 {
            near.push(j + 1);
            "near"
        } else {
            ""
        };
        assert_eq!(mark, want, "strip {strip}");
    }
    assert_eq!(list(&case["critical_mach_strips"]), past);
    assert_eq!(list(&case["near_critical_strips"]), near);
    let last = format!(
        "  {} of {} strips past their critical Mach number, {} within 0.05 below it",
        past.len(),
        rows.len(),
        near.len()
    );
    assert_eq!(text.lines().last(), Some(last.as_str()));
    assert!(text.contains(&format!("  Mach = {mach:.4}    kappa = {kappa:.4}\n")));

    // Without the option: the same listing, without the table.
    // (--kappa needs it, and changes nothing else.)
    let plain: Vec<&str> = match args.iter().position(|a| *a == "--kappa") {
        Some(k) => [&args[..k], &args[k + 2..]].concat(),
        None => args,
    };
    let plain = stdout(dir, &plain);
    assert_eq!(&text[..plain.len()], plain);
    assert!(text[plain.len()..].starts_with(" -----"));
    (past, near)
}

#[test]
fn b737_strips_against_the_library() {
    let d = scratch("b737");
    let args = ["b737.avl", "--mach", "0.78"];
    let (past, near) = check(&d, &args, &[], 0.78, 0.87);
    println!("0.87: {past:?} {near:?}");
    let (super_past, super_near) = check(&d, &args, &["--kappa", "0.95"], 0.78, 0.95);
    println!("0.95: {super_past:?} {super_near:?}");
    // A better section has a higher critical Mach number: fewer strips.
    assert!(super_past.len() < past.len());
    assert!(super_past.iter().all(|j| past.contains(j)));
    // Far below every strip's: none.
    let low = check(&d, &["b737.avl", "--mach", "0.2"], &[], 0.2, 0.87);
    assert_eq!(low, (vec![], vec![]));
    // Beside the other listings, and after the ones --listing asks for: the
    // table is the same.
    let table = |extra: &[&str]| {
        let args = [&["solve", "-q"], &args[..], extra].concat();
        let plain = stdout(&d, &args);
        let text = stdout(&d, &[&args[..], &["--critical-mach"]].concat());
        assert_eq!(&text[..plain.len()], plain, "{extra:?}");
        text[plain.len()..].to_string()
    };
    let alone = table(&[]);
    assert_eq!(table(&["--strips", "--surfaces", "--bodies"]), alone);
    assert_eq!(table(&["--listing", "fn", "--listing", "fs"]), alone);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn with_section_polars_the_rules_kappa_counts() {
    let d = scratch("polars");
    let base = ["test.avl", "--polars", "test.polars", "--mach", "0.6"];
    let tsien = check(&d, &base, &["--karman-tsien"], 0.6, 0.87);
    check(&d, &base, &["--wave-drag", "0.95"], 0.6, 0.95);
    // The lists are the ones --karman-tsien gives by itself; the strips'
    // own keys come with the option only.
    let v: Value = serde_json::from_str(&stdout(
        &d,
        &[&["solve", "-q", "--json", "--karman-tsien"], &base[..]].concat(),
    ))
    .unwrap();
    let case = &v["cases"][0];
    let lists = ["critical_mach_strips", "near_critical_strips"].map(|k| list(&case[k]));
    assert_eq!((lists[0].clone(), lists[1].clone()), tsien);
    assert_eq!(v.get("kappa"), None);
    let v: Value = serde_json::from_str(&stdout(
        &d,
        &[&["solve", "-q", "--json"], &base[..]].concat(),
    ))
    .unwrap();
    let case = &v["cases"][0];
    assert_eq!(case.get("critical_mach_strips"), None);
    for key in ["t_c", "sweep", "mcr"] {
        assert_eq!(case["surfaces"][0]["strips"][0].get(key), None, "{key}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T2939: `volar trim` prints the same table at the state it trimmed to:
/// the strips' own cl, and `volar solve`'s numbers at that state.
#[test]
fn a_trimmed_state_has_the_table_too() {
    let d = scratch("trim");
    let targets = ["b737.avl", "--mach", "0.78", "--cl", "0.9"];
    let zero = [&targets[..], &["--cm-zero", "elevator"]].concat();
    let low = check_command("trim", &d, &targets[..3], &[], 0.78, 0.87);
    for args in [&targets[..], &zero[..]] {
        let (past, near) = check_command("trim", &d, args, &[], 0.78, 0.87);
        assert!(
            past.len() > low.0.len(),
            "{near:?}: a higher CL, more strips past"
        );
        let (super_past, _) = check_command("trim", &d, args, &["--kappa", "0.95"], 0.78, 0.95);
        assert!(super_past.len() < past.len());

        let json = |args: &[&str]| -> Value {
            let args = [args, &["-q", "--json", "--critical-mach"]].concat();
            serde_json::from_str(&stdout(&d, &args)).unwrap()
        };
        let trimmed = json(&[&["trim"], args].concat());
        let got = &trimmed["cases"][0];
        assert!((got["totals"]["CL"].as_f64().unwrap() - 0.9).abs() < 1e-9);
        let alpha = format!("--alpha={}", got["state"]["alpha"]);
        let mut solve = vec![
            "solve".to_string(),
            "b737.avl".into(),
            "--mach=0.78".into(),
            alpha,
        ];
        for c in got["controls"].as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            solve.push(format!("--control={name}={}", c["deflection"]));
        }
        let solve: Vec<&str> = solve.iter().map(String::as_str).collect();
        let solved = json(&solve);
        let strips = |v: &Value| -> Vec<f64> {
            let surfaces = v["cases"][0]["surfaces"].as_array().unwrap();
            let strips = surfaces
                .iter()
                .flat_map(|s| s["strips"].as_array().unwrap());
            strips.map(|s| s["mcr"].as_f64().unwrap()).collect()
        };
        let (a, b) = (strips(&trimmed), strips(&solved));
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            assert!((a - b).abs() <= 1e-12, "{a} {b}");
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn kappa_needs_a_critical_mach_option() {
    let d = scratch("refused");
    for command in ["solve", "trim"] {
        let (code, out, err) = run(&d, &[command, "b737.avl", "--kappa", "0.95"]);
        assert_eq!((code, out.as_str()), (Some(2), ""));
        assert!(
            err.contains("--karman-tsien") && err.contains("--critical-mach"),
            "{err}"
        );
    }
    let both = ["solve", "b737.avl", "--critical-mach", "--kappa"];
    for bad in ["0", "-1", "nan", "thick"] {
        let (code, _, err) = run(&d, &[&both[..], &[bad]].concat());
        assert_eq!(code, Some(2), "{bad}: {err}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// T3818: every strip of a solved model has a critical Mach number, so the
/// 3D view coloured by M - Mcr leaves none grey: on every sample model, flat
/// strips included; and a model with a strip without chord isn't solved.
#[test]
fn every_strip_of_a_solved_model_has_one() {
    let dir =
        std::env::temp_dir().join(format!("volar-critical-all-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut models = Vec::new();
    // Without the run files, whose cases may not trim.
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap().to_string();
        if name.ends_with(".avl") || name.ends_with(".dat") {
            std::fs::copy(&p, dir.join(&name)).unwrap();
            if name.ends_with(".avl") {
                models.push(name);
            }
        }
    }
    let at = ["--alpha=2", "--mach=0.3", "--critical-mach", "--json", "-q"];
    let count = |m: &String| {
        let mut strips = 0;
        let out = stdout(&dir, &[&["solve", m.as_str()], &at[..]].concat());
        let v: Value = serde_json::from_str(&out).unwrap();
        for s in v["cases"][0]["surfaces"].as_array().unwrap() {
            for (k, p) in s["strips"].as_array().unwrap().iter().enumerate() {
                assert!(
                    p["mcr"].is_f64(),
                    "{m}, {}, strip {}: {}",
                    s["name"],
                    k + 1,
                    p["mcr"]
                );
                strips += 1;
            }
        }
        strips
    };
    // A share of the models on each of four threads.
    let strips: usize = std::thread::scope(|scope| {
        let shares = models.chunks(models.len().div_ceil(4));
        let work: Vec<_> = shares
            .map(|share| scope.spawn(move || share.iter().map(count).sum::<usize>()))
            .collect();
        work.into_iter().map(|w| w.join().unwrap()).sum()
    });
    assert_eq!((models.len(), strips), (55, 3668));

    let section = |y: f64, chord: f64| format!("SECTION\n0 {y} 0 {chord} 0\n");
    let model = |tip: f64| {
        let head = "wing\n0\n0 0 0\n1 1 2\n0 0 0\nSURFACE\nWing\n4 1 4 1\n";
        [
            head.to_string(),
            section(0.0, 1.0),
            section(1.0, tip),
            section(2.0, 0.0),
        ]
        .concat()
    };
    std::fs::write(dir.join("tapered.avl"), model(0.5)).unwrap();
    std::fs::write(dir.join("bare.avl"), model(0.0)).unwrap();
    let args = |m: &'static str| [&["solve", m][..], &at[..]].concat();
    let v: Value = serde_json::from_str(&stdout(&dir, &args("tapered.avl"))).unwrap();
    assert!(v["cases"][0]["surfaces"][0]["strips"][3]["mcr"].is_f64());
    let (code, out, err) = run(&dir, &args("bare.avl"));
    assert_eq!((code, out.as_str()), (Some(1), ""), "{err}");
    assert!(err.contains("is not a finite number"), "{err}");

    let words = |page| {
        volar_testdata::doc_text(page)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert!(
        words("docs/cli-json.md").contains(
            "(a number for every strip: a model with a strip without chord is not solved)"
        )
    );
    assert!(
        words("editors/vscode/README.md")
            .contains("No strip is grey: each strip of a solved model has a critical Mach number.")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
