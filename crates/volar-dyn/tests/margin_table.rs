//! T1238: `listing::margin_table` for b737 over scales -1 to 3: each row
//! equal to its own `stability_margin` call at the printed digits, pinned
//! in `tests/data/sensitivity/b737-margins.txt` (`VOLAR_UPDATE_SNAPSHOTS=1`
//! writes it again); refusals pass through.

mod common;

use common::inputs_of;
use volar_dyn::eigen::{Derivative, MarginError, stability_margin};
use volar_dyn::listing::{margin_rows, margin_table};
use volar_dyn::sysmat::{SysInputs, ip};
use volar_testdata::{GLIBC_MATH, sys_dump, workspace_root};

fn rounded(x: f64) -> f64 {
    format!("{x:.4e}").parse().unwrap()
}

#[test]
fn rows_are_margins() {
    let inp = inputs_of(&sys_dump("b737").unwrap()[0].state);
    let scales: Vec<f64> = (0..41).map(|i| -1.0 + 0.1 * f64::from(i)).collect();
    // T3152: a mode is missing at 2.4 and back at 2.5; the range that ends
    // there has nothing to go on with.
    let (_, untracked) = rows_of(&inp, &scales[..35]);
    assert!(untracked > 0, "the range drops a mode at its end");
    let (text, untracked) = rows_of(&inp, &scales);
    assert_eq!(untracked, 0);
    let path = workspace_root().join("tests/data/sensitivity/b737-margins.txt");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    if GLIBC_MATH {
        assert_eq!(text, want);
    } else {
        assert_eq!(text.lines().count(), want.lines().count());
    }
}

/// The table over `scales`, each row checked, and how many are untracked.
fn rows_of(inp: &SysInputs, scales: &[f64]) -> (String, usize) {
    let text = margin_table(inp, scales).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2 + 40);
    assert_eq!(
        lines[0],
        " Neutral-stability margins (derivative times scale)"
    );
    let (mut crossing, mut untracked) = (0, 0);
    for (d, line) in Derivative::all().iter().zip(&lines[2..]) {
        let w: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(w[0], d.name());
        let value = if d.moment {
            inp.cmtot_u[d.component][d.axis]
        } else {
            inp.cftot_u[d.component][d.axis]
        };
        assert_eq!(w[1].parse::<f64>().unwrap(), rounded(value));
        match stability_margin(inp, *d, scales) {
            Err(MarginError::Tracking(e)) => {
                untracked += 1;
                let want = format!(
                    "untracked: scale {:.4e} has {} modes, not {}",
                    scales[e.index], e.found, e.expected
                );
                assert!(line.ends_with(&want), "{line}");
            }
            Err(e) => panic!("{e}"),
            Ok(Some(m)) => {
                crossing += 1;
                let nums: Vec<f64> = w[2..5].iter().map(|t| t.parse().unwrap()).collect();
                assert_eq!(
                    nums,
                    [rounded(m.scale), rounded(m.value), rounded(m.frequency)]
                );
                assert_eq!(
                    w[5],
                    if m.destabilizing {
                        "unstable"
                    } else {
                        "stable"
                    }
                );
                let name = m.mode.expect("each crossing mode has a name").label();
                assert_eq!(w[6..].join(" "), name, "{line}");
            }
            Ok(None) => assert_eq!(w[2..], ["none"], "{line}"),
        }
    }
    // T3834: the mass and the inertias, as `margin_csv` has them.
    let rows = margin_rows(inp, scales).unwrap();
    for (r, line) in rows[36..].iter().zip(&lines[38..]) {
        let w: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(w[0], r.derivative);
        assert_eq!(w[1].parse::<f64>().unwrap(), rounded(r.value));
        match (r.margin, r.stop) {
            (Some(m), _) => {
                let nums: Vec<f64> = w[2..5].iter().map(|t| t.parse().unwrap()).collect();
                let want = [m.scale, m.value, m.frequency].map(rounded);
                assert_eq!(nums, want);
                assert_eq!(w[5] == "unstable", m.destabilizing);
                assert_eq!(w[6..].join(" "), m.mode.unwrap().label());
            }
            (None, Some(s)) => {
                let from = format!("untracked: scale {s:.4e} has ");
                assert!(line.contains(&from), "{line}");
            }
            (None, None) => assert_eq!(w[2..], ["none"], "{line}"),
        }
    }
    // Zero derivatives never cross; Cm_w does.
    assert!(
        crossing > 0 && crossing + untracked < 36,
        "{crossing} {untracked}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.trim_start().starts_with("Cm_w") && !l.ends_with("none"))
    );
    (text, untracked)
}

#[test]
fn refusals_pass_through() {
    let mut inp = inputs_of(&sys_dump("b737").unwrap()[0].state);
    inp.parval[ip::VEE] = 0.0;
    let e = margin_table(&inp, &[1.0, 2.0]).unwrap_err();
    assert!(matches!(e, MarginError::State(_)), "{e:?}");
    assert_eq!(
        e.to_string(),
        "state 1: SYSMAT refused it: the velocity must be above 0"
    );
}
