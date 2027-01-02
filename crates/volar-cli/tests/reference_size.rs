//! T4049: what `volar check` says of reference values that belong to half the
//! wing or to other units, in words and as JSON (the sizes are tested in
//! volar-geom's reference_size.rs), and what such values do to the forces.

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_testdata::runs_dir;

#[test]
fn check_names_the_reference_values() {
    let dir = std::env::temp_dir().join(format!("volar-refs-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let volar = |args: &[&str]| -> String {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let text = std::fs::read_to_string(runs_dir().join("vanilla.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let own = " 9.0     0.9     10.0";
    assert_eq!(text.matches(own).count(), 1);
    let area = "Sref is 4, half the area of surface `Wing` (8, both sides): with half the area, \
                every coefficient comes out twice as large";
    let span = "Bref is 5, half the span of the surfaces (10): with half the span, every rolling \
                and yawing moment coefficient comes out twice as large";
    let units = "Sref 900 and Bref 100 belong to a wing 10.0000 times larger than the model's \
                 (area 8, span 10): are they in other units?";
    let mut lift = Vec::new();
    for (values, want) in [
        ("9.0 0.9 10.0", vec![]),
        ("8.0 0.9 10.0", vec![]),
        ("4.0 0.9 10.0", vec![(json!(["Sref"]), area)]),
        ("9.0 0.9 5.0", vec![(json!(["Bref"]), span)]),
        (
            "4.0 0.9 5.0",
            vec![(json!(["Sref"]), area), (json!(["Bref"]), span)],
        ),
        ("900 9 100", vec![(json!(["Sref", "Bref"]), units)]),
    ] {
        std::fs::write(dir.join("v.avl"), text.replace(own, values)).unwrap();
        let said = volar(&["check", "v.avl"]);
        let notes: Vec<&str> = (said.lines())
            .filter_map(|l| l.strip_prefix("v.avl: note: "))
            .filter(|l| l.contains("ref "))
            .collect();
        let words: Vec<&str> = want.iter().map(|w| w.1).collect();
        assert_eq!(notes, words, "{values}");
        let v: Value = serde_json::from_str(&volar(&["check", "--json", "v.avl"])).unwrap();
        let listed: Vec<Value> = (want.iter())
            .map(|(values, message)| json!({"values": values, "message": message}))
            .collect();
        let listed = (!want.is_empty()).then_some(Value::Array(listed));
        assert_eq!(v.get("reference_doubts"), listed.as_ref(), "{values}");
        let out = volar(&["solve", "v.avl", "-q", "--alpha=2", "--beta=3", "--json"]);
        let v: Value = serde_json::from_str(&out).unwrap();
        let of = |name: &str| v["cases"][0]["totals"][name].as_f64().unwrap();
        lift.push((of("CL"), of("Cl")));
    }
    // And so it is: half the area or half the span doubles them.
    let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-9, "{a} {b}");
    near(lift[2].0, 2.0 * lift[1].0);
    near(lift[3].0, lift[0].0);
    near(lift[3].1, 2.0 * lift[0].1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4051: a reference point given in millimeters for meters. Cm about it is
/// Cm about the right point, moved by the normal force: ten chords and more.
#[test]
fn check_names_a_far_reference_point() {
    let dir = std::env::temp_dir().join(format!("volar-refp-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    let text = std::fs::read_to_string(runs_dir().join("vanilla.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let own = "\n0.50     0.0     0.0";
    assert_eq!(text.matches(own).count(), 1, "{text}");
    let mut moments = Vec::new();
    for (x, doubt) in [(0.5, false), (500.0, true)] {
        let new = format!("\n {x} 0.0 0.0");
        std::fs::write(dir.join("v.avl"), text.replace(own, &new)).unwrap();
        let volar = |args: &[&str]| -> String {
            let mut c = Command::cargo_bin("volar").unwrap();
            let out = c.current_dir(&dir).args(args).output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{args:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let note = "Xref is 500, 495.3 behind the model (x 0 to 4.7), and every moment is about \
                    that point: is it in other units?";
        let said = volar(&["check", "v.avl"]);
        assert_eq!(said.contains(&format!("v.avl: note: {note}\n")), doubt);
        let v: Value = serde_json::from_str(&volar(&["check", "--json", "v.avl"])).unwrap();
        let want = doubt.then(|| json!([{"values": ["Xref"], "message": note}]));
        assert_eq!(v.get("reference_doubts"), want.as_ref());
        let out = volar(&["solve", "v.avl", "--alpha=2", "--json"]);
        let v: Value = serde_json::from_str(&out).unwrap();
        let of = |name: &str| v["cases"][0]["totals"][name].as_f64().unwrap();
        let (sin, cos) = 2.0_f64.to_radians().sin_cos();
        moments.push((of("Cm"), of("CL") * cos + of("CD") * sin));
    }
    let [(cm, normal), (far, _)] = moments[..] else {
        unreachable!()
    };
    let want = cm + normal * (500.0 - 0.5) / 0.9;
    assert!((far / want - 1.0).abs() < 1e-9, "{far} {want}");
    assert!(cm.abs() < 1.0 && far > 100.0, "{cm} {far}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T4054: the commands that solve say it on stderr, once, and not with `-q`;
/// their answers are the same. A run case's own center of gravity stands in
/// for the file's point, so the point is named only without one.
#[test]
fn the_commands_that_solve_name_them_too() {
    let dir = std::env::temp_dir().join(format!("volar-refc-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["sd7037.dat", "vanilla.run"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    let polars = volar_testdata::workspace_root().join("tests/data/polars");
    for name in ["stall.csv", "stall.polars"] {
        std::fs::copy(polars.join(name), dir.join(name)).unwrap();
    }
    let text = std::fs::read_to_string(runs_dir().join("vanilla.avl")).unwrap();
    let text = text.replace("\r\n", "\n");
    let half = text.replace(" 9.0     0.9     10.0", "4 0.9 10");
    let both = half.replace("\n0.50     0.0     0.0", "\n500 0 0");
    assert!(half != text && both != half);
    std::fs::write(dir.join("good.avl"), text).unwrap();
    std::fs::write(dir.join("half.avl"), half).unwrap();
    std::fs::write(dir.join("both.avl"), both).unwrap();
    std::fs::write(
        dir.join("s.toml"),
        "[sweep]\nmodel = \"half.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [0, 2]\n",
    )
    .unwrap();
    let run = |args: &[&str]| -> (Vec<u8>, Vec<String>) {
        let mut c = Command::cargo_bin("volar").unwrap();
        let out = c.current_dir(&dir).args(args).output().unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
        let notes = err
            .lines()
            .filter(|l| l.contains(": Sref ") || l.contains(": Xref "));
        (out.stdout, notes.map(str::to_string).collect())
    };
    let size = "note: Sref is 4, half the area of surface `Wing` (8, both sides): with half the \
                area, every coefficient comes out twice as large";
    let point = "both.avl: note: Xref is 500, 495.3 behind the model (x 0 to 4.7), and every \
                 moment is about that point: is it in other units?";
    let stall = ["--polars=stall.polars", "--alpha=0,2"];
    let mut seen = 0;
    for command in [
        &["solve"][..],
        &["derivs"],
        &["hinge"],
        &["trim"],
        &["shear"],
        &["modes"],
        &["stall", stall[0], stall[1]],
    ] {
        for (model, with_run) in [
            ("good", false),
            ("good", true),
            ("half", false),
            ("both", false),
            ("both", true),
        ] {
            let file = format!("{model}.avl");
            let mut args: Vec<&str> = command.to_vec();
            args.insert(1, &file);
            // These two need a run case.
            let needs = ["modes", "stall"].contains(&command[0]);
            if needs && !with_run {
                continue;
            }
            if command[0] == "trim" {
                args.push("--cl=0.4");
            }
            if with_run {
                args.push("--run=vanilla.run");
            }
            let (out, notes) = run(&args);
            let mut want = Vec::new();
            if model != "good" {
                want.push(format!("{file}: {size}"));
            }
            if model == "both" && !with_run {
                want.push(point.to_string());
            }
            assert_eq!(notes, want, "{args:?}");
            args.push("-q");
            assert_eq!(run(&args), (out, vec![]), "{args:?}");
            seen += 1;
        }
    }
    assert_eq!(seen, 29);
    // An option that moves the center of gravity stands in for the point too.
    let (_, notes) = run(&["trim", "both.avl", "--cl=0.4", "--cg=0.5"]);
    assert_eq!(notes, [format!("both.avl: {size}")]);
    let (_, notes) = run(&["sweep", "s.toml", "-o", "s.csv"]);
    assert_eq!(notes, [format!("half.avl: {size}")]);
    let (_, notes) = run(&["sweep", "s.toml", "-o", "q.csv", "-q"]);
    assert_eq!(notes, [""; 0]);
    std::fs::remove_dir_all(&dir).unwrap();
}
