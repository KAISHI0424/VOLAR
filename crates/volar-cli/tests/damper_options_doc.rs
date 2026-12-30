//! T3186: docs/dynamics.md's section on what AVL's force options do to a
//! damper: every number of its table and its notes is the program's.

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{doc_text, runs_dir};

const OPTIONS: [&[&str]; 3] = [&[], &["--trailing-legs"], &["--body-velocity"]];

fn volar(args: &[&str]) -> Value {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(args)
        .args(["--degrees", "--json", "-q"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {said}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The margins of the loop `state`=-0.5 through `control` with `option`: each
/// of `list`'s `key`.
fn margins(sample: &str, [control, state]: [&str; 2], option: &[&str], list: &str) -> Vec<f64> {
    let file = format!("{sample}.avl");
    let (control, state) = (
        format!("--control={control}"),
        format!("--loop={state}=-0.5"),
    );
    let v = volar(&[&["bode", &file, &control, &state], option].concat());
    let key = if list == "gain_margins" {
        "factor"
    } else {
        "degrees"
    };
    let rows = v[list].as_array().unwrap().iter();
    rows.map(|m| m[key].as_f64().unwrap()).collect()
}

/// The section's text, its lines joined.
fn section() -> (String, String) {
    let page = doc_text("docs/dynamics.md");
    let start = page
        .find("### What AVL's force options do to a damper")
        .unwrap();
    let text = &page[start..];
    let text = text[..text[4..].find("\n### ").unwrap() + 4].to_string();
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (text, joined)
}

#[test]
fn the_table_is_the_programs() {
    let (text, _) = section();
    let rows = text
        .lines()
        .filter(|l| l.starts_with("| ") && !l.contains("sample"));
    let mut seen = Vec::new();
    let mut most: f64 = 0.0;
    for row in rows {
        let cells: Vec<&str> = row.trim_matches('|').split('|').map(str::trim).collect();
        let sample = cells[0];
        let all = OPTIONS.map(|o| margins(sample, ["rudder", "r"], o, "phase_margins"));
        let slowest = all.iter().map(|m| m[0]);
        let fastest = all.iter().map(|m| m[m.len() - 1]);
        let want: Vec<f64> = slowest.chain(fastest).collect();
        let printed: Vec<String> = want.iter().map(|m| format!("{m:.2}")).collect();
        assert_eq!(cells[1..], printed, "{sample}");
        for k in [0, 3] {
            most = most.max((want[k + 1] - want[k]).abs());
            most = most.max((want[k + 2] - want[k]).abs());
        }
        seen.push(sample.to_string());
    }
    assert_eq!(seen, ["plane", "b737", "supra", "bd"]);
    assert!(
        (2.5..3.0).contains(&most),
        "the text says 3 degrees: {most}"
    );
}

#[test]
fn the_notes_are_the_programs() {
    let (_, text) = section();
    let says = |what: String| assert!(text.contains(&what), "{what}");
    // plane's limit of the yaw damper's gain.
    let [by_default, legs] = [0, 1].map(|k| {
        let factors = margins("plane", ["rudder", "r"], OPTIONS[k], "gain_margins");
        assert_eq!(factors.len(), 1);
        factors[0]
    });
    says(format!(
        "take {by_default:.1} times this gain, and {legs:.1} times with"
    ));
    // vanilla's gain that turns the Dutch roll stable.
    let [by_default, legs] = [0, 1].map(|k| {
        let args = [
            "locus",
            "vanilla.avl",
            "--control=rudder",
            "--loop=r=0:-1:5",
            "--crossings",
        ];
        let v = volar(&[&args[..], OPTIONS[k]].concat());
        let [c] = &v["crossings"].as_array().unwrap()[..] else {
            panic!("{v}")
        };
        assert_eq!([&c["name"], &c["turns"]], ["dutch_roll", "stable"]);
        -c["value"].as_f64().unwrap()
    });
    says(format!("stable at {by_default:.3} degrees per degree"));
    says(format!("at {legs:.3} with the trailing legs"));
    says(format!(", {:.0} % more", 100.0 * (legs / by_default - 1.0)));
    // What the legs change most: the rolling moment of a sideslip.
    let clb = |sample: &str, option: &[&str]| {
        let args = [&["derivs", sample, "--case=1", "--json", "-q"], option].concat();
        let mut c = Command::cargo_bin("volar").unwrap();
        let out = c.current_dir(runs_dir()).args(args).output().unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        v["cases"][0]["derivatives"]["Clb"].as_f64().unwrap()
    };
    let from_to = |sample: &str| {
        let [own, legs] = [0, 1].map(|k| clb(sample, OPTIONS[k]));
        format!("from {own:.3} to {legs:.3} on ")
    };
    says(format!(
        "`Clb` goes {}plane and {}vanilla.",
        from_to("plane.avl"),
        from_to("vanilla.avl")
    ));
    // The pitch dampers.
    let mut most: f64 = 0.0;
    for sample in ["plane", "b737", "supra", "bd"] {
        let [own, legs, bodies] =
            OPTIONS.map(|o| margins(sample, ["elevator", "q"], o, "phase_margins"));
        assert_eq!(own.len(), legs.len());
        assert_eq!(own.len(), bodies.len());
        for k in 0..own.len() {
            assert!((own[k] - legs[k]).abs() < 1e-3, "{sample}");
            most = most.max((own[k] - bodies[k]).abs());
        }
    }
    assert!(
        (0.25..0.3).contains(&most),
        "the text says 0.3 degrees: {most}"
    );
}
