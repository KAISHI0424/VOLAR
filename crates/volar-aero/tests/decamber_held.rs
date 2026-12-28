//! T3499: `stall_sweep_held` solves a deflection close to the one tried just
//! before from that one's solution. On `test.avl` with a polar that stalls at
//! 15 deg and the elevator holding the moment, every state past stall is still
//! the one that the paths from the branch find at its deflection, and most of
//! them are found without following those paths once more.

use volar_aero::decamber::{
    DecamberOptions, Decambered, HeldMoment, StripSection, decamber, stall_sweep_held,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_aero::vinfab;
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::polar::PolarSet;
use volar_testdata::runs_dir;

/// `cl = 2 pi sin(alpha)` to 15 deg, then a fall of 0.05 a degree to 0.6.
fn section() -> StripSection {
    let lift = |a: i32| 2.0 * std::f64::consts::PI * f64::from(a).to_radians().sin();
    let past = |a: i32| (lift(15) - 0.05 * f64::from(a - 15)).max(0.6);
    let rows = || -40..=60;
    let cl = |a: i32| match a {
        ..-15 => -past(-a),
        -15..=15 => lift(a),
        _ => past(a),
    };
    let flat = |v: f64| rows().map(|_| v).collect::<Vec<_>>();
    StripSection::new(PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        alpha: rows().map(f64::from).collect(),
        cl: rows().map(cl).collect(),
        cd: flat(0.01),
        cm: flat(0.0),
    })
    .unwrap()
}

#[test]
fn a_deflection_beside_the_last_has_the_paths_own_state() {
    let case = volar_io::case::load(&runs_dir().join("test.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let elevator = case
        .avl
        .control_names()
        .iter()
        .position(|n| *n == "elevator");
    let elevator = elevator.unwrap();
    let r = case.avl.header.xyz_ref;
    let prep = Prepared::new(&case.avl, &mesh, 0.0, r, r).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let base = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: 0.0,
        xyz_ref: r,
        cdref: 0.0,
    };
    let sections = vec![Some(section()); mesh.strips.len()];
    // Each strip's lift at its quarter chord, about a point ahead of the
    // reference point, so that the elevator has little to do, and a part that
    // grows with its square, so that the search takes more than two steps.
    let moment = |_: &OperatingPoint, d: &Decambered, _: &[Option<StripSection>]| {
        let strips = mesh.strips.iter().zip(&d.cl);
        strips
            .map(|(s, cl)| {
                let arm = r[0] - 0.1 - s.le.x - 0.25 * s.chord;
                (cl * arm + 0.2 * cl * cl) * s.chord * s.width
            })
            .sum::<f64>()
            / (case.avl.header.sref * case.avl.header.cref)
    };
    let held = HeldMoment {
        control: elevator,
        moment: &moment,
        table: None,
    };
    let opts = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let alphas: Vec<f64> = (0..=220)
        .map(|k| (0.1 * f64::from(k)).to_radians())
        .collect();
    let found = stall_sweep_held(
        &prep, &mesh, &camber, &base, &alphas, &sections, opts, &held, 1e-4,
    );
    let mut start = vec![0.0; mesh.strips.len()];
    let (mut off, mut short) = (0, 0);
    for (p, deflection) in found.sweep.points.iter().zip(&found.deflections) {
        let deg = p.alpha.to_degrees();
        let (Ok(d), Some(deflection)) = (&p.solution, deflection) else {
            continue;
        };
        let mut at = OperatingPoint {
            alpha: p.alpha,
            ..base.clone()
        };
        at.delcon[elevator] = *deflection;
        assert!(moment(&at, d, &sections).abs() <= 1e-9, "{deg}");
        if p.on_branch {
            start.clone_from(&d.delta);
            continue;
        }
        off += 1;
        let cl0 = prep.strip_cl0(&mesh, &at, &vec![0.0; mesh.n_designs]);
        let s = camber.matrix(&mesh, vinfab(p.alpha, 0.0).v, Vec3::ZERO);
        let want = decamber(&cl0, &s, &sections, &start, opts).unwrap();
        for (j, (a, b)) in d.delta.iter().zip(&want.delta).enumerate() {
            assert!((a - b).abs() < 1e-8, "{deg}: strip {j}: {a} {b}");
        }
        // Newton's steps from the state beside take a few, the paths hundreds.
        short += usize::from(d.iterations * 5 < want.iterations);
    }
    assert!(off >= 8 && short * 4 >= off * 3, "{short} of {off}");
}
