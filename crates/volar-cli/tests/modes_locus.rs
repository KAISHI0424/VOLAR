//! T1291: `volar modes --locus FILE` writes the root-locus points the MODE
//! menu's plot draws after `N` (PLROOT: each case's eigenvalues with an
//! imaginary part of at least -1e-4) as CSV `case,sigma,omega`.
//!
//! - supra (five cases): the rows equal the `N` listings' eigenvalues in
//!   tests/data/modenc/supra-n.log with omega >= -1e-4, to the printed
//!   digits, and with `--order eispack` in the listing's order.
//! - Every row is an eigenvalue of the plain output (bit for bit, read
//!   back), and every such eigenvalue is a row.
//! - A case without modes writes no rows (supra-skip's ill-posed case 2).
//! - An existing file is refused without --force; --force replaces it;
//!   --locus can't go with --animate.
//! - T1578: with `--approximate` the rows are the roots of the MODE menu's
//!   `C` listing (tests/data/modenc/plane-nc.log), and with `--approximate`
//!   or `--rate-terms` a fourth column `system` names the system; plane's
//!   and supra's roots are the text output's of the same options, and the
//!   file without either option has three columns.

use std::collections::BTreeMap;
use std::path::PathBuf;

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

fn volar(args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .args(args)
        .output()
        .unwrap()
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-modes-locus-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The CSV's rows by case, in order.
fn rows(csv: &str) -> BTreeMap<usize, Vec<(f64, f64)>> {
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("case,sigma,omega"));
    let mut m: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
    for l in lines {
        let t: Vec<&str> = l.split(',').collect();
        assert_eq!(t.len(), 3, "{l}");
        m.entry(t[0].parse().unwrap())
            .or_default()
            .push((t[1].parse().unwrap(), t[2].parse().unwrap()));
    }
    m
}

/// Half a unit of the last digit of a printed number.
fn half_unit(x: &str) -> f64 {
    let (mantissa, exp) = match x.split_once(['E', 'e']) {
        Some((m, e)) => (m, e.parse::<i32>().unwrap()),
        None => (x, 0),
    };
    let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len());
    0.5 * 10f64.powi(exp - i32::try_from(decimals).unwrap())
}

/// supra-n.log's first `N` listing of each case.
fn listings() -> BTreeMap<usize, Vec<(String, String)>> {
    let log =
        std::fs::read_to_string(workspace_root().join("tests/data/modenc/supra-n.log")).unwrap();
    let mut all: BTreeMap<usize, Vec<(String, String)>> = BTreeMap::new();
    let mut current = None;
    for l in log.lines() {
        let case = l
            .trim_start()
            .strip_prefix("Run case")
            .and_then(|r| r.split_once(':'))
            .and_then(|(n, _)| n.trim().parse::<usize>().ok());
        if let Some(k) = case {
            current = (!all.contains_key(&k)).then(|| {
                all.insert(k, Vec::new());
                k
            });
        } else if let (true, Some(k)) = (l.starts_with("  mode"), current) {
            let v: Vec<&str> = l[9..].split_whitespace().collect();
            all.get_mut(&k)
                .unwrap()
                .push((v[0].to_string(), v[1].to_string()));
        }
    }
    all
}

fn supra() -> String {
    runs_dir().join("supra.avl").to_str().unwrap().to_string()
}

#[test]
fn supra_rows_are_the_listings_drawn_roots() {
    let d = temp("supra");
    let f = d.join("locus.csv");
    let fs = f.to_str().unwrap();
    let out = volar(&["modes", &supra(), "-q", "--order", "eispack", "--locus", fs]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ours = rows(&std::fs::read_to_string(&f).unwrap());
    let avl = listings();
    assert_eq!(avl.len(), 5);
    assert_eq!(ours.len(), 5);
    for (k, listing) in &avl {
        let drawn: Vec<&(String, String)> = listing
            .iter()
            .filter(|(_, im)| im.parse::<f64>().unwrap() >= -1.0e-4)
            .collect();
        // Conjugate pairs: only the upper root of each is drawn.
        assert!(drawn.len() < listing.len(), "case {k}");
        assert_eq!(ours[k].len(), drawn.len(), "case {k}");
        for ((a, b), (re, im)) in ours[k].iter().zip(drawn) {
            let (r, i) = (re.parse::<f64>().unwrap(), im.parse::<f64>().unwrap());
            assert!(
                (a - r).abs() <= 1.0001 * half_unit(re) && (b - i).abs() <= 1.0001 * half_unit(im),
                "case {k}: ours {a} {b}, AVL's {re} {im}"
            );
        }
    }
    // The stdout is the plain eigenvalue file, as without --locus.
    let plain = volar(&["modes", &supra(), "-q", "--order", "eispack"]);
    assert_eq!(out.stdout, plain.stdout);
}

#[test]
fn rows_are_the_plain_outputs_upper_eigenvalues() {
    for name in ["plane.avl", "supra.avl", "b737.avl"] {
        let d = temp(name);
        let f = d.join("locus.csv");
        let p = runs_dir().join(name);
        let p = p.to_str().unwrap();
        let out = volar(&["modes", p, "-q", "--json", "--locus", f.to_str().unwrap()]);
        assert!(out.status.success(), "{name}");
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let ours = rows(&std::fs::read_to_string(&f).unwrap());
        let mut n = 0;
        for c in v["cases"].as_array().unwrap() {
            let k = usize::try_from(c["case"].as_u64().unwrap()).unwrap();
            let want: Vec<(f64, f64)> = c["eigenvalues"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| (e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap()))
                .filter(|&(_, im)| im >= -1.0e-4)
                .collect();
            assert_eq!(ours[&k], want, "{name} case {k}");
            n += 1;
        }
        assert_eq!(ours.len(), n, "{name}");
    }
}

#[test]
fn a_case_without_modes_writes_no_rows() {
    // supra-skip's session drives case 2's beta by CL: an ill-posed case.
    let d = temp("skip");
    for f in ["supra.avl", "supra.mass"] {
        std::fs::copy(runs_dir().join(f), d.join(f)).unwrap();
    }
    let run = std::fs::read_to_string(runs_dir().join("supra.run")).unwrap();
    let mut out = String::new();
    let mut case = 0;
    for l in run.lines() {
        if l.trim_start().starts_with("Run case") {
            case += 1;
        }
        if case == 2 && l.trim_start().starts_with("beta") {
            out.push_str(&l.replacen("->  beta", "->  CL  ", 1));
        } else {
            out.push_str(l);
        }
        out.push('\n');
    }
    std::fs::write(d.join("supra.run"), &out).unwrap();
    let f = d.join("locus.csv");
    let p = d.join("supra.avl");
    let res = volar(&[
        "modes",
        p.to_str().unwrap(),
        "-q",
        "--locus",
        f.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(!res.status.success(), "{stderr}");
    let ours = rows(&std::fs::read_to_string(&f).unwrap());
    assert_eq!(
        ours.keys().copied().collect::<Vec<_>>(),
        [1, 3, 4, 5],
        "{stderr}"
    );
}

#[test]
fn existing_file_needs_force_and_animate_is_refused() {
    let d = temp("force");
    let f = d.join("locus.csv");
    std::fs::write(&f, "old").unwrap();
    let fs = f.to_str().unwrap();
    let out = volar(&["modes", &supra(), "-q", "--locus", fs]);
    assert!(!out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("volar modes: {fs} exists; add --force to replace it\n")
    );
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "old");
    let out = volar(&["modes", &supra(), "-q", "--locus", fs, "--force"]);
    assert!(out.status.success());
    assert!(
        std::fs::read_to_string(&f)
            .unwrap()
            .starts_with("case,sigma,omega\n")
    );
    let out = volar(&[
        "modes",
        &supra(),
        "--case",
        "1",
        "--animate",
        d.to_str().unwrap(),
        "--locus",
        fs,
    ]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot be used with"));
}

/// A `--locus` file's `(case, sigma, omega, system)` rows with `options`,
/// and the eigenvalues of the JSON the same run prints.
#[allow(clippy::type_complexity)]
fn with_system(
    name: &str,
    options: &[&str],
) -> (Vec<(usize, f64, f64, String)>, Vec<(usize, f64, f64)>) {
    let d = temp(&format!("system-{name}{}", options.concat()));
    let f = d.join("locus.csv");
    let p = runs_dir().join(name);
    let mut args = vec!["modes", p.to_str().unwrap(), "-q", "--json", "--locus"];
    args.push(f.to_str().unwrap());
    args.extend_from_slice(options);
    let out = volar(&args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let csv = std::fs::read_to_string(&f).unwrap();
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("case,sigma,omega,system"));
    let ours = lines
        .map(|l| {
            let t: Vec<&str> = l.split(',').collect();
            assert_eq!(t.len(), 4, "{l}");
            (
                t[0].parse().unwrap(),
                t[1].parse().unwrap(),
                t[2].parse().unwrap(),
                t[3].to_string(),
            )
        })
        .collect();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut json = Vec::new();
    for c in v["cases"].as_array().unwrap() {
        let k = usize::try_from(c["case"].as_u64().unwrap()).unwrap();
        for e in c["eigenvalues"].as_array().unwrap() {
            json.push((k, e["re"].as_f64().unwrap(), e["im"].as_f64().unwrap()));
        }
    }
    (ours, json)
}

/// T1578: the approximate system's rows are the roots MODE's `C` lists.
#[test]
fn approximate_rows_are_avls_c_listing() {
    let log =
        std::fs::read_to_string(workspace_root().join("tests/data/modenc/plane-nc.log")).unwrap();
    // The mode lines come in listings of N, then C.
    let mut all: Vec<Vec<(String, String)>> = Vec::new();
    for l in log.lines().filter(|l| l.starts_with("  mode")) {
        let (head, rest) = l.split_at(9);
        if head.contains(" 1:") {
            all.push(Vec::new());
        }
        let v: Vec<&str> = rest.split_whitespace().collect();
        all.last_mut()
            .unwrap()
            .push((v[0].to_string(), v[1].to_string()));
    }
    let drawn: Vec<&(String, String)> = all[1]
        .iter()
        .filter(|(_, im)| im.parse::<f64>().unwrap() >= -1.0e-4)
        .collect();
    assert_eq!((all[1].len(), drawn.len()), (8, 5));
    let near = |a: f64, b: f64, (re, im): &(String, String)| {
        (a - re.parse::<f64>().unwrap()).abs() <= 1.0001 * half_unit(re)
            && (b - im.parse::<f64>().unwrap()).abs() <= 1.0001 * half_unit(im)
    };
    let (ours, _) = with_system("plane.avl", &["--approximate"]);
    assert_eq!(ours.len(), drawn.len());
    for e in &drawn {
        let hits = ours
            .iter()
            .filter(|(k, a, b, s)| *k == 1 && s == "approximate" && near(*a, *b, e))
            .count();
        assert_eq!(hits, 1, "{e:?} in {ours:?}");
    }
    // N's roots are others: the C listing isn't met by the full system.
    let d = temp("full-is-other");
    let f = d.join("locus.csv");
    let p = runs_dir().join("plane.avl");
    let out = volar(&[
        "modes",
        p.to_str().unwrap(),
        "-q",
        "--locus",
        f.to_str().unwrap(),
    ]);
    assert!(out.status.success());
    let full = rows(&std::fs::read_to_string(&f).unwrap());
    assert!(
        drawn
            .iter()
            .any(|e| !full[&1].iter().any(|&(a, b)| near(a, b, e)))
    );
}

/// T1578: each system's rows are that system's upper eigenvalues, bit for
/// bit, under its own name.
#[test]
fn each_system_has_its_own_rows_and_name() {
    for name in ["plane.avl", "supra.avl"] {
        let mut seen: Vec<Vec<(usize, f64, f64)>> = Vec::new();
        for (options, system) in [
            (&["--approximate"][..], "approximate"),
            (&["--rate-terms"], "full+rate-terms"),
            (&["--approximate", "--rate-terms"], "approximate+rate-terms"),
        ] {
            let (ours, json) = with_system(name, options);
            assert!(ours.iter().all(|r| r.3 == system), "{name} {options:?}");
            let ours: Vec<(usize, f64, f64)> =
                ours.into_iter().map(|(k, a, b, _)| (k, a, b)).collect();
            let want: Vec<(usize, f64, f64)> =
                json.into_iter().filter(|r| r.2 >= -1.0e-4).collect();
            assert!(!want.is_empty());
            assert_eq!(ours, want, "{name} {options:?}");
            assert!(!seen.contains(&ours), "{name} {options:?}");
            seen.push(ours);
        }
    }
}

/// T2762: `tools/plot/plot_modes_locus.py --points` with `args`, in `dir`.
#[cfg(target_os = "linux")]
fn plot_points(dir: &std::path::Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = std::process::Command::new("python3")
        .current_dir(dir)
        .arg(workspace_root().join("tools/plot/plot_modes_locus.py"))
        .arg("--points")
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// T2762: the plot script's points are the files' rows, bit for bit, and a
/// file without the `system` column is the full system's.
#[test]
#[cfg(target_os = "linux")]
fn the_plot_script_draws_every_row() {
    let dir = temp("plot");
    let mut want = Vec::new();
    for (model, options, file) in [
        ("plane.avl", &[][..], "full.csv"),
        ("plane.avl", &["--approximate"][..], "approximate.csv"),
        ("supra.avl", &["--approximate", "--rate-terms"][..], "r.csv"),
    ] {
        let (avl, csv) = (runs_dir().join(model), dir.join(file));
        let mut args = vec!["modes", avl.to_str().unwrap(), "-q"];
        args.extend(["--locus", csv.to_str().unwrap()]);
        args.extend(options);
        assert!(volar(&args).status.success(), "{model}");
        let text = std::fs::read_to_string(csv).unwrap();
        let named = text.starts_with("case,sigma,omega,system\n");
        assert_eq!(named, !options.is_empty());
        for l in text.lines().skip(1) {
            let t: Vec<&str> = l.split(',').collect();
            let n = |k: usize| t[k].parse::<f64>().unwrap();
            let system = if named { t[3] } else { "full" };
            want.push(serde_json::json!({
                "case": t[0].parse::<usize>().unwrap(), "system": system,
                "sigma": n(1), "omega": n(2),
            }));
        }
    }
    let (code, out, err) = plot_points(&dir, &["full.csv", "approximate.csv", "r.csv"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    let got: Vec<serde_json::Value> = serde_json::from_str(&out).unwrap();
    assert_eq!(got, want);
    let systems: std::collections::BTreeSet<&str> =
        got.iter().map(|p| p["system"].as_str().unwrap()).collect();
    assert_eq!(
        Vec::from_iter(systems),
        ["approximate", "approximate+rate-terms", "full"]
    );
    // What is no such file is refused by name.
    for (text, message) in [
        ("t,u\n0,1\n", "not a file of volar modes --locus"),
        ("", "not a file of volar modes --locus"),
        ("case,sigma,omega\n1,2\n", "line 2: 2 values, not 3"),
        (
            "case,sigma,omega\n1,2,x\n",
            "line 2: could not convert string to float: 'x'",
        ),
    ] {
        std::fs::write(dir.join("bad.csv"), text).unwrap();
        let (code, out, err) = plot_points(&dir, &["full.csv", "bad.csv"]);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{text}");
        assert_eq!(err, format!("plot_modes_locus.py: bad.csv: {message}\n"));
    }
    assert_eq!(plot_points(&dir, &[]).0, Some(2));
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3100: the levels that the plot scripts shade the plane with are those of
/// `volar_dyn::hq`, on a grid and a hair to either side of every limit, for
/// every mode, category and class; another name is refused.
#[test]
#[cfg(target_os = "linux")]
fn the_plot_scripts_levels_are_the_programs() {
    use volar_dyn::hq::{
        AircraftClass as K, Category as C, Level, dutch_roll_level, short_period_level,
    };
    let script = workspace_root().join("tools/plot/hq_limits.py");
    let run = |args: &[String]| {
        let out = std::process::Command::new("python3")
            .arg(&script)
            .args(args)
            .output()
            .unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    };
    let near = |limits: &[f64]| -> Vec<f64> {
        limits
            .iter()
            .flat_map(|l| [l * (1.0 - 1e-9), l * (1.0 + 1e-9)])
            .collect()
    };
    let zetas = [
        near(&[0.02, 0.05, 0.08, 0.15, 0.19, 0.2, 0.25, 0.3, 0.35, 0.7]),
        vec![-0.5, -1e-9, 1e-9, 0.5, 1.0],
    ]
    .concat();
    let omegas = [near(&[0.4, 1.0]), vec![0.01, 0.6, 3.0, 40.0]].concat();
    // The least damping times frequency: at each damping ratio of the grid.
    let products = near(&[0.05, 0.10, 0.15, 0.35]);
    let mut points = Vec::new();
    for &z in &zetas {
        points.extend(omegas.iter().map(|&w| (z, w)));
        if z > 0.0 {
            // Not where that is a limit of the frequency itself, which the
            // root's size meets only to round-off.
            let apart = |w: &f64| [0.4, 1.0].iter().all(|l| (w / l - 1.0).abs() > 1e-12);
            let at = products.iter().map(|p| p / z).filter(apart);
            points.extend(at.map(|w| (z, w)));
        }
    }
    let roots: Vec<(f64, f64)> = points
        .iter()
        .map(|&(z, w)| (-z * w, w * (1.0 - z * z).sqrt()))
        .collect();
    let args: Vec<String> = roots.iter().map(|(s, w)| format!("{s},{w}")).collect();
    let mut seen = std::collections::HashSet::new();
    for (cat, c) in [("A", C::A), ("B", C::B), ("C", C::C)] {
        for (class, k) in [
            ("I", K::I),
            ("II-L", K::IIL),
            ("IIC", K::IIC),
            ("III", K::III),
            ("IV", K::IV),
        ] {
            for mode in ["short-period", "dutch-roll"] {
                let mut all = vec![format!("{mode},{cat},{class}")];
                all.extend(args.iter().cloned());
                let (code, out, err) = run(&all);
                assert_eq!((code, err.as_str()), (Some(0), ""), "{}", all[0]);
                let got: Vec<&str> = out.lines().collect();
                assert_eq!(got.len(), points.len());
                for (&(z, w), got) in points.iter().zip(got) {
                    let level = match mode {
                        "short-period" => short_period_level(z, c),
                        _ => dutch_roll_level(z, w, c, k),
                    };
                    let want = match level {
                        Level::One => "1",
                        Level::Two => "2",
                        Level::Three => "3",
                        Level::Worse => "4",
                    };
                    assert_eq!(got, want, "{} zeta {z} omega {w}", all[0]);
                    seen.insert((mode, want));
                }
            }
        }
    }
    assert_eq!(seen.len(), 8, "{seen:?}");
    for (text, why) in [
        (
            "x",
            "not MODE,CATEGORY,CLASS, such as dutch-roll,A,IV".to_string(),
        ),
        (
            "dutch-roll,D,I",
            "no category 'D', only A, B, C".to_string(),
        ),
        (
            "dutch-roll,A,II",
            "no class 'II', only I, II-L, II-C, III, IV".to_string(),
        ),
        (
            "roll,A,I",
            "no mode 'roll', only short-period, dutch-roll".to_string(),
        ),
    ] {
        let (code, out, err) = run(&[text.to_string()]);
        assert_eq!((code, out.as_str()), (Some(1), ""));
        assert_eq!(err, format!("hq_limits.py: --levels {text}: {why}\n"));
        // The plot scripts refuse it before they read a file.
        let (code, _, err) = plot_points(&std::env::temp_dir(), &["none.csv", "--levels", text]);
        assert_eq!(code, Some(2));
        assert_eq!(
            err,
            format!("plot_modes_locus.py: --levels {text}: {why}\n")
        );
    }
}
