//! T1038: derivatives with respect to alpha at a stalled, decambered
//! state (`volar_aero::decamber::alpha_derivative`), from the converged
//! Newton system by the chain rule, against central differences of the
//! decambered solve itself (`decamber` at alpha +- h, started from the
//! converged decambering) on the rectangular wing of T1037 at three
//! angles past stall onset (16, 17 and 17.9 deg; onset at 16 deg). The
//! section polar is piecewise linear, so away from its rows the residual
//! is linear in alpha and the differences carry only round-off: the
//! check is 1e-6 of the largest strip derivative, per strip and for the
//! wing.

use volar_aero::decamber::{
    DecamberOptions, Decambered, LiftCurve, StateDerivative, StateVariable, StripSection,
    alpha_derivative, decamber, state_derivative, strip_lift_moment,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::PolarSet;

const AVL: &str = "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                   SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
                   SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n";

/// A flat plate's lift, `2 pi sin a`, to 10 deg, which is the lattice's own
/// at every angle (T3464), and a stall.
fn stalling() -> StripSection {
    let two_pi = 2.0 * std::f64::consts::PI;
    let mut rows: Vec<(f64, f64)> = (-10..=10)
        .map(f64::from)
        .map(|a| (a, two_pi * a.to_radians().sin()))
        .collect();
    rows.extend([
        (11.0, 1.17),
        (12.0, 1.21),
        (13.0, 1.24),
        (14.0, 1.25),
        (15.0, 1.23),
        (16.0, 1.18),
        (18.0, 1.05),
        (20.0, 0.95),
        (25.0, 0.85),
        (30.0, 0.80),
        (40.0, 0.80),
    ]);
    let polar = PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        alpha: rows.iter().map(|r| r.0).collect(),
        cl: rows.iter().map(|r| r.1).collect(),
        cd: vec![0.01; rows.len()],
        cm: vec![0.0; rows.len()],
    };
    let curve = LiftCurve {
        slope: two_pi,
        zero_lift: 0.0,
    };
    StripSection::with_curve(polar, curve).unwrap()
}

/// T1589: every variable (alpha, beta and the three rotations) at a stalled
/// state in sideslip and rotating, on the rectangular wing and on a swept one
/// with dihedral, against central differences of the decambered solve to 1e-6
/// of the largest strip derivative.
#[test]
fn state_derivatives_past_stall_match_central_differences() {
    let swept = AVL.replace("0 4 0 1 0", "1.5 4 0.6 0.7 0");
    assert_ne!(swept, AVL);
    for (name, text) in [("rectangular", AVL), ("swept", swept.as_str())] {
        let file = parse_avl(text).unwrap();
        let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
        let r = [0.25, 0.0, 0.0];
        let prep = Prepared::new(&file, &mesh, 0.0, r, r).unwrap();
        let camber = prep.strip_camber(&mesh).unwrap();
        let sec = stalling();
        // The tip strips have no polar: they keep the lattice's lift.
        let mut sections = vec![Some(sec.clone()); mesh.strips.len()];
        sections[11] = None;
        // Alpha, beta (radians) and the rotation.
        let at = |x: [f64; 5]| OperatingPoint {
            alpha: x[0],
            beta: x[1],
            wrot: Vec3::new(x[2], x[3], x[4]),
            delcon: Vec::new(),
            mach: 0.0,
            xyz_ref: r,
            cdref: 0.0,
        };
        let tight = DecamberOptions {
            tolerance: 1e-14,
            ..DecamberOptions::default()
        };
        let solve = |x: [f64; 5], start: &[f64]| -> Decambered {
            let p = at(x);
            let cl0 = prep.strip_cl0(&mesh, &p, &vec![0.0; mesh.n_designs]);
            let s = camber.matrix(&mesh, volar_aero::vinfab(p.alpha, p.beta).v, p.wrot);
            // The rectangular wing's strips jump on the way, at 16 deg.
            let follow = DecamberOptions {
                follow: true,
                ..tight
            };
            decamber(&cl0, &s, &sections, start, tight)
                .or_else(|_| decamber(&cl0, &s, &sections, start, follow))
                .unwrap()
        };
        let mut start = vec![0.0; mesh.strips.len()];
        let mut x = [0.0, 4f64.to_radians(), 0.012, -0.004, 0.006];
        for deg in 0..=17 {
            x[0] = f64::from(deg).to_radians();
            start = solve(x, &start).delta;
        }
        let sol = solve(x, &start);
        let stalled: Vec<bool> = (0..mesh.strips.len())
            .map(|i| {
                let eff = sec.sees(sol.cl[i], sol.delta[i]);
                sections[i].is_some() && eff.to_degrees() > 14.0
            })
            .collect();
        assert!(
            stalled.contains(&true) && stalled.contains(&false),
            "{name}"
        );
        let h = 1e-5;
        for (k, variable) in StateVariable::ALL.into_iter().enumerate() {
            let d = state_derivative(&prep, &mesh, &camber, &at(x), &sections, &sol, variable);
            let d = d.unwrap();
            let moved = |h: f64| {
                let mut y = x;
                y[k] += h;
                solve(y, &sol.delta)
            };
            let (up, down) = (moved(h), moved(-h));
            let peak = d.cl.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
            assert!(peak > 0.01, "{name} {variable:?}: peak {peak}");
            for i in 0..mesh.strips.len() {
                for (what, got, u, l) in [
                    ("cl", d.cl[i], up.cl[i], down.cl[i]),
                    ("delta", d.delta[i], up.delta[i], down.delta[i]),
                ] {
                    let fd = (u - l) / (2.0 * h);
                    assert!(
                        (got - fd).abs() <= 1e-6 * peak,
                        "{name} {variable:?} strip {i} {what}: {got} vs {fd} (peak {peak})"
                    );
                }
            }
            assert_eq!(d.wing, wing_cl(&mesh, &d.cl));
            assert_eq!(d.delta[11], 0.0);
            moment_is_the_differences(&mesh, &d, (&up, &down, h));
            if variable == StateVariable::Alpha {
                let same = alpha_derivative(&prep, &mesh, &camber, &at(x), &sections, &sol);
                assert_eq!(same.unwrap(), d);
            }
        }
    }
}

/// T2713: the controls at a stalled state in sideslip and rolling, on a wing
/// with an outer flap and ailerons deflected opposite on the two sides,
/// against central differences of the decambered solve with the control moved
/// to 1e-6 of the largest strip derivative; per degree, the section polars
/// held.
#[test]
fn control_derivatives_past_stall_match_central_differences() {
    let text = "Flapped wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
                SECTION\n0 0 0 1 0\nCONTROL\nflap 1.0 0.75 0 0 0 1\n\
                SECTION\n0.3 2 0.1 1 0\nCONTROL\nflap 1.0 0.75 0 0 0 1\n\
                CONTROL\naileron 1.5 0.7 0 0 0 -1\n\
                SECTION\n0.6 4 0.2 0.8 0\nCONTROL\naileron 1.5 0.7 0 0 0 -1\n";
    let file = parse_avl(text).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    assert_eq!(mesh.n_controls, 2);
    let r = [0.25, 0.0, 0.0];
    let prep = Prepared::new(&file, &mesh, 0.0, r, r).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let sec = stalling();
    let mut sections = vec![Some(sec.clone()); mesh.strips.len()];
    // One strip without a polar.
    sections[3] = None;
    let at = |alpha: f64, delcon: [f64; 2]| OperatingPoint {
        alpha,
        beta: 3f64.to_radians(),
        wrot: Vec3::new(0.01, 0.0, 0.004),
        delcon: delcon.to_vec(),
        mach: 0.0,
        xyz_ref: r,
        cdref: 0.0,
    };
    let tight = DecamberOptions {
        tolerance: 1e-14,
        ..DecamberOptions::default()
    };
    let solve = |p: &OperatingPoint, start: &[f64]| -> Decambered {
        let cl0 = prep.strip_cl0(&mesh, p, &[]);
        let s = camber.matrix(&mesh, volar_aero::vinfab(p.alpha, p.beta).v, p.wrot);
        decamber(&cl0, &s, &sections, start, tight).unwrap()
    };
    let controls = [2.0, 1.5];
    let mut start = vec![0.0; mesh.strips.len()];
    for deg in 0..=15 {
        start = solve(&at(f64::from(deg).to_radians(), controls), &start).delta;
    }
    let point = at(15f64.to_radians(), controls);
    let sol = solve(&point, &start);
    let past = |i: usize| {
        let eff = sec.sees(sol.cl[i], sol.delta[i]);
        sections[i].is_some() && eff.to_degrees() > 14.0
    };
    let stalled = (0..mesh.strips.len()).filter(|&i| past(i)).count();
    assert!(stalled > 0 && stalled < mesh.strips.len(), "{stalled}");
    let h = 1e-3;
    for k in 0..2 {
        let control = StateVariable::Control(k);
        let d = state_derivative(&prep, &mesh, &camber, &point, &sections, &sol, control).unwrap();
        let moved = |h: f64| {
            let mut c = controls;
            c[k] += h;
            solve(&at(point.alpha, c), &sol.delta)
        };
        let (up, down) = (moved(h), moved(-h));
        let peak = d.cl.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
        assert!(peak > 1e-3, "control {k}: peak {peak}");
        for i in 0..mesh.strips.len() {
            for (what, got, u, l) in [
                ("cl", d.cl[i], up.cl[i], down.cl[i]),
                ("delta", d.delta[i], up.delta[i], down.delta[i]),
            ] {
                let fd = (u - l) / (2.0 * h);
                assert!(
                    (got - fd).abs() <= 1e-6 * peak,
                    "control {k} strip {i} {what}: {got} vs {fd} (peak {peak})"
                );
            }
        }
        assert_eq!(d.wing, wing_cl(&mesh, &d.cl));
        assert_eq!(d.delta[3], 0.0);
        moment_is_the_differences(&mesh, &d, (&up, &down, h));
        // The unit solutions' change is the difference of two deflections'.
        let units = |deg: f64| {
            let mut c = [0.0; 2];
            c[k] = deg;
            prep.unit_gammas_at(&at(point.alpha, c), &[])
        };
        let (one, none) = (units(1.0), units(0.0));
        for (u, own) in prep.control_gammas(k).iter().enumerate() {
            let top = one[u].iter().fold(0.0_f64, |m, x| m.max(x.abs()));
            for (i, x) in own.iter().enumerate() {
                assert!((x - (one[u][i] - none[u][i])).abs() <= 1e-14 * top.max(1e-300));
            }
        }
    }
}

/// T2722: the moment's derivative about two points against the central
/// difference of the moments of the strips `up` and `down`, to 1e-6 of the
/// moment that the largest strip change on the whole wing would have.
fn moment_is_the_differences(
    mesh: &Mesh,
    d: &StateDerivative,
    (up, down, h): (&Decambered, &Decambered, f64),
) {
    let peak = d.cl.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
    for r in [[0.25, 0.0, 0.0], [1.0, -0.5, 0.3]] {
        let got = d.moment(mesh, r);
        let (u, l) = (
            strip_lift_moment(mesh, &up.cl, r),
            strip_lift_moment(mesh, &down.cl, r),
        );
        for (axis, got, u, l) in [
            ("x", got.x, u.x, l.x),
            ("y", got.y, u.y, l.y),
            ("z", got.z, u.z, l.z),
        ] {
            let fd = (u - l) / (2.0 * h);
            assert!(
                (got - fd).abs() <= 1e-6 * peak * 4.0,
                "{axis}: {got} vs {fd} (peak {peak})"
            );
        }
    }
}

/// T2722: without stall the pitching moment's slope, the roll damping and
/// the ailerons' roll are the lattice's own within 0.3% (the strips' lift
/// leaves out its tilt and the load's place along the chord), on a wing with
/// ailerons, sweep and dihedral. The pitch damping of the wing alone lacks
/// its own strips' moment about their quarter chords, a quarter of it; with
/// a tail four chords behind, 3%.
#[test]
fn the_moments_without_stall_are_the_lattices() {
    let tail = "SURFACE\nTail\n6 1.0 8 1.0\nYDUPLICATE\n0.0\n\
                SECTION\n4 0 0.5 0.6 0\nSECTION\n4.1 1.5 0.5 0.5 0\n";
    for (tail, damping) in [("", 0.26), (tail, 0.03)] {
        moments_against_the_lattice(tail, damping);
    }
}

fn moments_against_the_lattice(tail: &str, damping: f64) {
    let text = "Aileron wing\n0.0\n0 0 0.0\n7.2 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
                SECTION\n0 0 0 1 0\nSECTION\n0.3 2 0.1 0.9 0\n\
                CONTROL\naileron 1.0 0.7 0 0 0 -1\n\
                SECTION\n0.6 4 0.2 0.8 0\nCONTROL\naileron 1.0 0.7 0 0 0 -1\n";
    let file = parse_avl(&format!("{text}{tail}")).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let r = [0.25, 0.0, 0.0];
    let prep = Prepared::new(&file, &mesh, 0.0, r, r).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    // The strips keep the lattice's lift, or have a polar whose slope is
    // the lattice section's own, 2 pi.
    let line = stalling();
    let alpha = 2f64.to_radians();
    let base = [alpha, 0.0, 0.0, 0.0];
    let at = |x: [f64; 4]| OperatingPoint {
        alpha: x[0],
        beta: 0.0,
        wrot: Vec3::new(x[1], x[2], 0.0),
        delcon: vec![x[3]],
        mach: 0.0,
        xyz_ref: r,
        cdref: 0.0,
    };
    let area: f64 = mesh.strips.iter().map(|s| s.chord * s.width).sum();
    let h = file.header.sref / area;
    let lattice = |x: [f64; 4]| {
        let t = prep.solve(&file, &mesh, &at(x), &[]).unwrap().totals.loads;
        // Lengths over the strips' area, as `strip_lift_moment`.
        let (b, c) = (file.header.bref, file.header.cref);
        Vec3::new(t.cm.x * b * h, t.cm.y * c * h, t.cm.z * b * h)
    };
    for sections in [
        vec![None; mesh.strips.len()],
        vec![Some(line); mesh.strips.len()],
    ] {
        let point = at(base);
        let cl0 = prep.strip_cl0(&mesh, &point, &[]);
        let s = camber.matrix(&mesh, volar_aero::vinfab(alpha, 0.0).v, point.wrot);
        let start = vec![0.0; mesh.strips.len()];
        let sol = decamber(&cl0, &s, &sections, &start, DecamberOptions::default()).unwrap();
        for (k, variable, margin) in [
            (0, StateVariable::Alpha, 0.003),
            (1, StateVariable::RotationX, 0.003),
            (2, StateVariable::RotationY, damping),
            (3, StateVariable::Control(0), 0.003),
        ] {
            let d = state_derivative(&prep, &mesh, &camber, &point, &sections, &sol, variable);
            let got = d.unwrap().moment(&mesh, r);
            let step = 1e-3;
            let moved = |h: f64| {
                let mut y = base;
                y[k] += h;
                lattice(y)
            };
            let (u, l) = (moved(step), moved(-step));
            let fd = |u: f64, l: f64| (u - l) / (2.0 * step);
            // Roll for the roll rate and the ailerons, pitch for the rest.
            let (got, want) = if k % 2 == 1 {
                (got.x, fd(u.x, l.x))
            } else {
                (got.y, fd(u.y, l.y))
            };
            assert!(
                (got / want - 1.0).abs() <= margin,
                "{variable:?}: {got} vs {want}"
            );
        }
    }
}

fn wing_cl(mesh: &Mesh, cl: &[f64]) -> f64 {
    let area: Vec<f64> = mesh.strips.iter().map(|s| s.chord * s.width).collect();
    cl.iter().zip(&area).map(|(c, a)| c * a).sum::<f64>() / area.iter().sum::<f64>()
}

#[test]
fn alpha_derivatives_past_stall_match_central_differences() {
    let file = parse_avl(AVL).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let r = [0.25, 0.0, 0.0];
    let prep = Prepared::new(&file, &mesh, 0.0, r, r).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let sec = stalling();
    let sections = vec![Some(sec.clone()); mesh.strips.len()];
    let deldes = vec![0.0; mesh.n_designs];
    let point = |alpha: f64| OperatingPoint {
        alpha,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: Vec::new(),
        mach: 0.0,
        xyz_ref: r,
        cdref: 0.0,
    };
    let tight = DecamberOptions {
        tolerance: 1e-14,
        ..DecamberOptions::default()
    };
    let solve = |alpha: f64, start: &[f64]| -> Decambered {
        let p = point(alpha);
        let cl0 = prep.strip_cl0(&mesh, &p, &deldes);
        let s = camber.matrix(&mesh, volar_aero::vinfab(alpha, 0.0).v, Vec3::ZERO);
        decamber(&cl0, &s, &sections, start, tight).unwrap()
    };
    // Continuation from 0 deg in 1 deg steps.
    let mut start = vec![0.0; mesh.strips.len()];
    let h = 1e-5;
    let mut checked = 0;
    let mut damping = Vec::new();
    for deg in (0..=17).map(f64::from).chain([17.9]) {
        let alpha = f64::to_radians(deg);
        let sol = solve(alpha, &start);
        start.clone_from(&sol.delta);
        let rolling = StateVariable::RotationX;
        let p = point(alpha);
        let d = state_derivative(&prep, &mesh, &camber, &p, &sections, &sol, rolling);
        damping.push(d.unwrap().moment(&mesh, r).x);
        if deg < 16.0 {
            continue;
        }
        // Past onset: some strip's effective angle beyond 14 deg.
        let stalled =
            (0..mesh.strips.len()).any(|i| sec.sees(sol.cl[i], sol.delta[i]).to_degrees() > 14.0);
        assert!(stalled, "{deg} deg is past onset");
        let d = alpha_derivative(&prep, &mesh, &camber, &point(alpha), &sections, &sol).unwrap();
        let up = solve(alpha + h, &sol.delta);
        let down = solve(alpha - h, &sol.delta);
        let peak = d.cl.iter().fold(0.0_f64, |m, c| m.max(c.abs()));
        assert!(peak > 0.1, "{deg} deg: peak {peak}");
        for i in 0..mesh.strips.len() {
            let fd = (up.cl[i] - down.cl[i]) / (2.0 * h);
            assert!(
                (d.cl[i] - fd).abs() <= 1e-6 * peak,
                "{deg} deg strip {i}: chain rule {} vs differences {fd}",
                d.cl[i]
            );
            let fdd = (up.delta[i] - down.delta[i]) / (2.0 * h);
            assert!(
                (d.delta[i] - fdd).abs() <= 1e-6 * peak,
                "{deg} deg strip {i}: d delta {} vs {fdd}",
                d.delta[i]
            );
        }
        let fd_wing = (wing_cl(&mesh, &up.cl) - wing_cl(&mesh, &down.cl)) / (2.0 * h);
        assert!(
            (d.wing - fd_wing).abs() <= 1e-6 * peak,
            "{deg} deg: wing {} vs {fd_wing}",
            d.wing
        );
        assert_eq!(d.wing, wing_cl(&mesh, &d.cl));
        eprintln!("{deg} deg: dCL/dalpha {} (differences {fd_wing})", d.wing);
        checked += 1;
    }
    assert_eq!(checked, 3);
    // T2722: the roll damping is the same at every angle up to the end of
    // the polar's straight part, and falls from angle to angle once the wing
    // begins to stall, by 40 % at the onset. Past it the strips' stalls
    // alternate and the damping goes with their pattern.
    let linear = damping[0];
    assert!(linear < 0.0, "{linear}");
    for (deg, m) in damping.iter().enumerate() {
        let part = m / linear;
        if deg <= 11 {
            assert!((part - 1.0).abs() < 1e-9, "{deg} deg: {part}");
        } else if deg <= 16 {
            assert!(part < damping[deg - 1] / linear, "{deg} deg: {part}");
        }
    }
    assert!(damping[16] / linear < 0.6, "{damping:?}");
}
