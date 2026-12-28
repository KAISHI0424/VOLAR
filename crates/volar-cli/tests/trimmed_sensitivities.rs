//! T1557: `volar_aero::geomsens::trimmed_sensitivities` on plane.run's case
//! 1 is the difference of two `volar trim --json` runs on edited copies of
//! plane.avl over the difference of the edited values.

use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;
use volar_aero::geomsens::{trimmed_columns, trimmed_sensitivities};
use volar_aero::{AxisOptions, case_constraints};
use volar_testdata::runs_dir;

/// `volar trim --case 1 --json` of plane with the wing tip's chord at
/// `chord`: CL, CD, alpha and the elevator.
fn trim(dir: &Path, chord: f64) -> [f64; 4] {
    let text = std::fs::read_to_string(runs_dir().join("plane.avl")).unwrap();
    let old = "-0.175  7.5    0.5     0.700 ";
    assert_eq!(text.matches(old).count(), 1);
    let new = format!("-0.175  7.5    0.5     {chord:?} ");
    std::fs::write(dir.join("plane.avl"), text.replace(old, &new)).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["trim", "plane.avl", "--case", "1", "--json", "-q"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let c = &v["cases"][0];
    let elevator = &c["controls"][1];
    assert_eq!(elevator["name"], "elevator");
    [
        &c["totals"]["CL"],
        &c["totals"]["CD"],
        &c["state"]["alpha"],
        &elevator["deflection"],
    ]
    .map(|x| x.as_f64().unwrap_or_else(|| panic!("{c}")))
}

#[test]
fn a_trimmed_sensitivity_is_the_difference_of_two_trims() {
    let dir = std::env::temp_dir().join(format!("volar-trimsens-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.run", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let case = volar_io::case::load(&runs_dir().join("plane.avl")).unwrap();
    let controls = case.avl.control_names();
    let base = case_constraints(&case.run, &case.avl.header, controls.len(), 0).unwrap();
    let names = trimmed_columns(&base, &controls);
    for h in [1e-4, 0.05] {
        let s = trimmed_sensitivities(
            &case.avl,
            &runs_dir(),
            false,
            &base,
            &[],
            &[("WING.section2.chord".to_string(), Some(h))],
            None,
            AxisOptions::default(),
            false,
        )
        .unwrap()
        .remove(0);
        assert_eq!((s.value, s.step), (0.7, h));
        let (up, down) = (0.7 + h, 0.7 - h);
        let (plus, minus) = (trim(&dir, up), trim(&dir, down));
        let d = s.derivatives.unwrap();
        for (k, name) in ["CL", "CD", "trim(alpha)", "trim(elevator)"]
            .iter()
            .enumerate()
        {
            let at = names.iter().position(|n| n == name).unwrap();
            let want = plus[k] - minus[k];
            assert!(
                (d[at] * (up - down) - want).abs() < 1e-14,
                "h {h} {name}: {} {want}",
                d[at] * (up - down)
            );
            assert!(k == 0 || want.abs() > 1e-9, "h {h} {name} does not move");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
