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
        let out = volar(&["solve", "v.avl", "--alpha=2", "--beta=3", "--json"]);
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
