//! T1039: post-stall branches of `volar_aero::decamber::stall_sweep`. On
//! the rectangular wing of T1037 (span 8, chord 1) with a sharp stall
//! polar (linear to 14 deg, then a drop to 0.9 at 15 deg), a sweep from 0
//! to 25 deg and back down in 0.5 deg steps follows the attached branch
//! up and the stalled branch down: a hysteresis loop. Recorded 2026-12-20:
//! up, attached to 16.5 deg (CL 1.302); down, still stalled at 16.5 deg
//! (CL 0.888) and at 14 deg (1.013 against 1.109 up); the branches agree
//! below 11.5 deg and from 20 deg up. Some states inside the jump do not
//! converge (row T1590); the test only compares states solved both ways.
//! Each solved state names the state it continued from, and every solved
//! state with a strip past its section's CLmax carries the exact warning.

use volar_aero::decamber::{
    DecamberOptions, StallSweep, StripSection, branch_warning, stall_alpha, stall_sweep,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::PolarSet;

const AVL: &str = "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                   SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
                   SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n";

fn sharp() -> PolarSet {
    let two_pi = 2.0 * std::f64::consts::PI;
    let mut rows: Vec<(f64, f64)> = (-10..=14)
        .map(f64::from)
        .map(|a| (a, two_pi * a.to_radians()))
        .collect();
    rows.extend([(15.0, 0.9), (20.0, 0.85), (30.0, 0.8), (40.0, 0.8)]);
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        alpha: rows.iter().map(|r| r.0).collect(),
        cl: rows.iter().map(|r| r.1).collect(),
        cd: vec![0.01; rows.len()],
        cm: vec![0.0; rows.len()],
    }
}

/// Half-degree steps from 0 to 25 deg and back to 0 (in half degrees).
fn up_and_down() -> Vec<i32> {
    (0..=50).chain((0..50).rev()).collect()
}

fn sweep() -> (Mesh, Vec<Option<StripSection>>, StallSweep) {
    let file = parse_avl(AVL).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let r = [0.25, 0.0, 0.0];
    let prep = Prepared::new(&file, &mesh, 0.0, r, r).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let base = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: Vec::new(),
        mach: 0.0,
        xyz_ref: r,
        cdref: 0.0,
    };
    let alphas: Vec<f64> = up_and_down()
        .into_iter()
        .map(|h| (f64::from(h) * 0.5).to_radians())
        .collect();
    let sections = vec![Some(StripSection::new(sharp()).unwrap()); mesh.strips.len()];
    let out = stall_sweep(
        &prep,
        &mesh,
        &camber,
        &base,
        &alphas,
        &sections,
        DecamberOptions::default(),
    );
    (mesh, sections, out)
}

#[test]
fn sweeping_up_and_down_gives_a_hysteresis_loop() {
    let (_, _, out) = sweep();
    let halves = up_and_down();
    let n = halves.len();
    let mut widest = (0.0_f64, 0);
    for k in 0..=50 {
        let back = n - 1 - k;
        assert_eq!(halves[k], halves[back]);
        let (Some(up), Some(down)) = (out.points[k].cl, out.points[back].cl) else {
            continue;
        };
        let gap = up - down;
        if halves[k] <= 22 || halves[k] >= 40 {
            // The same (attached or fully stalled) branch both ways.
            assert!(
                gap.abs() < 1e-9,
                "{} deg: {up} vs {down}",
                f64::from(halves[k]) / 2.0
            );
        } else {
            // Up stays attached at least as long as down: never below it.
            assert!(
                gap > -1e-9,
                "{} deg: {up} vs {down}",
                f64::from(halves[k]) / 2.0
            );
        }
        if gap > widest.0 {
            widest = (gap, halves[k]);
        }
    }
    eprintln!(
        "widest gap {} at {} deg",
        widest.0,
        f64::from(widest.1) / 2.0
    );
    assert!(widest.0 > 0.3, "a hysteresis loop: {widest:?}");
    // Both branches solved at 14 and 16.5 deg, with the loop open there.
    for half in [28, 33] {
        let k = halves.iter().position(|&h| h == half).unwrap();
        let back = halves.iter().rposition(|&h| h == half).unwrap();
        let (up, down) = (out.points[k].cl.unwrap(), out.points[back].cl.unwrap());
        assert!(up - down > 0.09, "{half}: {up} vs {down}");
    }
}

#[test]
fn each_state_names_its_branch_and_warns_past_clmax() {
    let (mesh, sections, out) = sweep();
    let stall = stall_alpha(&sections[0].as_ref().unwrap().polar);
    assert_eq!(stall, 14.0);
    let mut last_solved: Option<f64> = None;
    let mut warned = 0;
    for p in &out.points {
        assert_eq!(p.from, last_solved, "{}", p.alpha.to_degrees());
        let Ok(d) = &p.solution else {
            assert_eq!(p.warning, None);
            continue;
        };
        let sec = sections[0].as_ref().unwrap();
        let past = (0..mesh.strips.len())
            .filter(|&i| sec.sees(d.cl[i], d.delta[i]).to_degrees() > stall)
            .count();
        let expected =
            (past > 0).then(|| branch_warning(p.alpha, past, mesh.strips.len(), last_solved));
        assert_eq!(p.warning, expected);
        warned += usize::from(past > 0);
        last_solved = Some(p.alpha);
    }
    assert!(warned > 10, "{warned} post-stall states");
    // No warning on the attached branch at low angles.
    assert_eq!(out.points[10].warning, None);
    assert_eq!(out.points[0].from, None);
}

#[test]
fn warning_text() {
    assert_eq!(
        branch_warning(17f64.to_radians(), 4, 24, Some(16.5f64.to_radians())),
        "alpha 17.000 deg: 4 of 24 strips past their section's CLmax; post-stall solutions \
         are not unique, this one continues the branch from alpha 16.500 deg"
    );
    assert_eq!(
        branch_warning(20f64.to_radians(), 24, 24, None),
        "alpha 20.000 deg: 24 of 24 strips past their section's CLmax; post-stall solutions \
         are not unique, this one continues the branch from zero decambering"
    );
}
