//! T1120, T1092: `volar replay` with OPER's `O` menu item `PO` (VOLAR's own,
//! off by default), which takes the section polars of the model's side file.
//!
//! - `X`'s totals are the text of `volar solve --polars`, byte for byte.
//! - MODE's `N` lists the eigenvalues of `volar modes --polars` to its digits.

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

#[test]
fn x_and_n_are_the_commands_with_polars() {
    let dir = std::env::temp_dir().join(format!("volar-replay-po-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for name in ["test.run", "test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(data.join(name), dir.join(name)).unwrap();
    }
    std::fs::write(dir.join("po.keys"), "oper\no\npo\n\nx\n\nmode\nn\n\nquit\n").unwrap();
    let volar = |args: &[&str]| {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output();
        let out = out.unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let replayed = volar(&["replay", "test.avl", "po.keys"]);
    let solved = volar(&["solve", "test.avl", "--polars=test.polars", "-q"]);
    let rule = "---------------------------------------------------------------";
    let of_x = solved.trim();
    assert!(
        of_x.starts_with(rule) && of_x.contains("  CDvis =   0.01"),
        "{solved}"
    );
    assert!(replayed.contains(of_x), "{replayed}");
    let plain = volar(&["solve", "test.avl", "-q"]);
    assert!(!replayed.contains(plain.trim()));

    let of_n = |text: &str| -> Vec<[f64; 2]> {
        let lines = text.lines().filter(|l| l.starts_with("  mode"));
        let two = lines.map(|l| {
            let n: Vec<f64> = l[9..]
                .split_whitespace()
                .map(|t| t.parse().unwrap())
                .collect();
            [n[0], n[1]]
        });
        two.collect()
    };
    let listed = of_n(&replayed);
    let modes = |more: &[&str]| -> Vec<[f64; 2]> {
        let json = volar(&[&["modes", "test.avl", "--json", "-q"], more].concat());
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let modes = v["cases"][0]["modes"].as_array().unwrap().clone();
        let of = |m: &serde_json::Value, k: &str| m[k].as_f64().unwrap();
        modes.iter().map(|m| [of(m, "re"), of(m, "im")]).collect()
    };
    let off = |want: &[[f64; 2]]| {
        let near = |w: &[f64; 2]| {
            let apart = |g: &[f64; 2]| (g[0] - w[0]).hypot(g[1] - w[1]);
            listed.iter().map(apart).fold(f64::INFINITY, f64::min) / w[0].hypot(w[1]).max(1.0)
        };
        want.iter().map(near).fold(0.0, f64::max)
    };
    let with = modes(&["--polars=test.polars"]);
    assert_eq!(listed.len(), with.len());
    assert!(off(&with) < 1e-4, "{listed:?} {with:?}");
    assert!(off(&modes(&[])) > 1e-2);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3771: `--polars FILE` is the `PO` switch turned on before the first
/// keystroke: the text after OPER's first prompt is, byte for byte, the one
/// after the prompt that `PO` in the `O` menu comes back to; also with the file
/// in a folder of its own, beside another one of the model's name, and after `LOAD`.
#[test]
fn the_option_is_the_switch_from_the_start() {
    let dir = std::env::temp_dir().join(format!("volar-replay-opt-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("wind-tunnel")).unwrap();
    for name in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for (name, to) in [
        ("test.run", "test.run"),
        ("test.polars", "test.polars"),
        ("root.csv", "root.csv"),
        ("tip.csv", "tip.csv"),
        ("stall.polars", "wind-tunnel/other.polars"),
        ("stall.csv", "wind-tunnel/stall.csv"),
    ] {
        std::fs::copy(data.join(name), dir.join(to)).unwrap();
    }
    let run = |keys: &str, more: &[&str]| {
        std::fs::write(dir.join("s.keys"), keys).unwrap();
        let mut c = Command::cargo_bin("volar").unwrap();
        c.current_dir(&dir).args(["replay", "test.avl", "s.keys"]);
        let out = c.args(more).output().unwrap();
        let [text, said] = [out.stdout, out.stderr].map(|b| String::from_utf8(b).unwrap());
        (out.status.code().unwrap(), text, said)
    };
    let rest = "x\n\nmode\nn\n\nquit\n";
    let text = |keys: &str, more: &[&str]| {
        let (code, text, said) = run(keys, more);
        assert_eq!((code, &*said), (0, ""), "{keys:?} {more:?}");
        text
    };
    let plain = text(&format!("oper\n{rest}"), &[]);
    let switched = text(&format!("oper\no\npo\n\n{rest}"), &[]);
    let own = text(&format!("oper\n{rest}"), &["--polars", "test.polars"]);
    let prompt = "c>  ";
    let after = |text: &str| {
        let at = text.find(prompt).unwrap() + prompt.len();
        (text[..at].to_string(), text[at..].to_string())
    };
    let (menu, solved) = after(&own);
    assert_eq!(menu, after(&plain).0);
    assert_eq!(menu, after(&switched).0);
    assert!(solved.contains("CDvis =   0.01") && solved.contains("mode 1:"));
    assert!(
        switched.ends_with(&format!("{prompt}{solved}")),
        "{switched}"
    );
    assert_ne!(solved, after(&plain).1);

    // Another file than the model's own, which the switch reads.
    let other = ["--polars", "wind-tunnel/other.polars"];
    let elsewhere = text(&format!("oper\n{rest}"), &other);
    assert_ne!(elsewhere, own);
    std::fs::copy(data.join("stall.polars"), dir.join("test.polars")).unwrap();
    std::fs::copy(data.join("stall.csv"), dir.join("stall.csv")).unwrap();
    let as_own = text(&format!("oper\no\npo\n\n{rest}"), &[]);
    assert!(as_own.ends_with(&after(&elsewhere).1));

    // The menu shows it on, and turns it off.
    let shown = text("oper\no\n\n\nquit\n", &other);
    assert!(shown.contains("    PO section polars in the forces (VOLAR):  T\n"));
    let off = text(&format!("oper\no\npo\n\n{rest}"), &other);
    assert!(off.ends_with(&after(&plain).1));
    // It stays after the same model is read again.
    let again = text(&format!("load test.avl\noper\n{rest}"), &other);
    let tail = |t: &str| t[t.rfind(" Vortex Lattice Output").unwrap()..].to_string();
    assert_eq!(tail(&again), tail(&elsewhere));

    // Refused before the first keystroke.
    std::fs::write(dir.join("bad.polars"), "Wing, 9, stall.csv\n").unwrap();
    for (more, code, why) in [
        (&["--polars", "none.polars"][..], 1, "none.polars: "),
        (&["--polars", "bad.polars"], 1, "bad.polars: line 1: "),
        (
            &["--polars", "test.polars", "--check", "s.keys"],
            2,
            "'--check",
        ),
    ] {
        let (got, text, said) = run("oper\n\nquit\n", more);
        assert_eq!((got, &*text), (code, ""), "{more:?}: {said}");
        assert!(said.contains(why), "{more:?}: {said}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
