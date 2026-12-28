//! T1587, T1590: `DecamberOptions::follow`, the states Newton's steps leave
//! unsolved past stall and inside a sharp stall's jump.
//!
//! - The rectangular wing of T1036 with its stalling polar, up to 30 deg in
//!   1 deg steps, and T1039's sharp stall up to 25 deg and back in 0.5 deg
//!   steps: every state solves (without the option 9 and 10 of them do not),
//!   the solution meets every strip's polar to 1e-10, and the states that
//!   solved without it are the same bit for bit, with the same branch and
//!   warning. A state found on a path is marked, its warning says so, and
//!   the sweep goes on from the state before it.
//! - One strip: every solution of a random polar's lift curve is known
//!   piece by piece; the one found is the first in the direction in which
//!   the strip's equation comes closer to zero from the start.
//! - Two and three strips: the solution found is one of all of them, found
//!   by solving every combination of the polars' pieces.
//! - Nothing found: Newton's own error.

use proptest::prelude::*;
use volar_aero::decamber::{
    DecamberError, DecamberOptions, LiftCurve, StallSweep, StripSection, branch_warning, decamber,
    residuals, stall_alpha, stall_sweep, stall_sweep_while,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::PolarSet;

const AVL: &str = "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                   SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
                   SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n";

fn polar(rows: &[(f64, f64)]) -> PolarSet {
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        alpha: rows.iter().map(|r| r.0).collect(),
        cl: rows.iter().map(|r| r.1).collect(),
        cd: vec![0.01; rows.len()],
        cm: vec![0.0; rows.len()],
    }
}

/// `cl = 2 pi alpha` from -10 deg to `last`, then `stalled`.
fn stalling(last: i32, stalled: &[(f64, f64)]) -> StripSection {
    let two_pi = 2.0 * std::f64::consts::PI;
    let mut rows: Vec<(f64, f64)> = (-10..=last)
        .map(f64::from)
        .map(|a| (a, two_pi * a.to_radians()))
        .collect();
    rows.extend(stalled);
    StripSection::new(polar(&rows)).unwrap()
}

/// The rectangular wing swept over `degrees` with `section` on every strip,
/// without the option and with it.
fn sweeps(degrees: &[f64], section: &StripSection) -> (StallSweep, StallSweep) {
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
    let alphas: Vec<f64> = degrees.iter().map(|a| a.to_radians()).collect();
    let sections = vec![Some(section.clone()); mesh.strips.len()];
    let sweep = |follow| {
        let opts = DecamberOptions {
            follow,
            ..DecamberOptions::default()
        };
        stall_sweep(&prep, &mesh, &camber, &base, &alphas, &sections, opts)
    };
    (sweep(false), sweep(true))
}

/// What every sweep with the option must hold; the angles (degrees) it
/// solves and the plain sweep does not.
fn gaps_filled(section: &StripSection, plain: &StallSweep, followed: &StallSweep) -> Vec<f64> {
    let mut filled = Vec::new();
    let mut last: Option<f64> = None;
    for (a, b) in plain.points.iter().zip(&followed.points) {
        let deg = (a.alpha.to_degrees() * 1e6).round() / 1e6;
        assert_eq!(b.from, last, "{deg} deg");
        let d = b
            .solution
            .as_ref()
            .unwrap_or_else(|e| panic!("{deg} deg: {e}"));
        let sections = vec![Some(section.clone()); d.cl.len()];
        let worst = residuals(&d.cl, &d.delta, &sections)
            .unwrap()
            .iter()
            .fold(0.0_f64, |m, x| m.max(x.abs()));
        assert!(worst <= 1e-10 && d.residual == worst, "{deg} deg: {worst}");
        if a.solution.is_ok() {
            // Bit for bit, the branch and the warning too.
            assert_eq!(a, b, "{deg} deg");
            assert!(a.on_branch);
            last = Some(a.alpha);
            continue;
        }
        filled.push(deg);
        assert!(!b.on_branch, "{deg} deg");
        let past = (0..d.cl.len())
            .filter(|&i| {
                section.sees(d.cl[i], d.delta[i]).to_degrees() > stall_alpha(&section.polar)
            })
            .count();
        let want = (past > 0).then(|| {
            branch_warning(b.alpha, past, d.cl.len(), last).replace(
                "continues the branch from",
                "is the nearest found to the branch from",
            )
        });
        assert_eq!(b.warning, want, "{deg} deg");
    }
    filled
}

/// T1587: 1 deg steps to 30 deg, 16 deg past the section's peak.
#[test]
fn far_past_stall_every_state_solves() {
    let section = stalling(
        10,
        &[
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
        ],
    );
    let degrees: Vec<f64> = (0..=30).map(f64::from).collect();
    let (plain, followed) = sweeps(&degrees, &section);
    let filled = gaps_filled(&section, &plain, &followed);
    if volar_testdata::GLIBC_MATH {
        assert_eq!(
            filled,
            [21.0, 22.0, 23.0, 25.0, 26.0, 27.0, 28.0, 29.0, 30.0]
        );
    }
    assert!(filled.contains(&21.0), "{filled:?}");
    // Past stall the lift stays between the section's floor and the peak.
    for p in &followed.points[19..] {
        let cl = p.cl.unwrap();
        assert!((0.75..1.1).contains(&cl), "{}: {cl}", p.alpha.to_degrees());
    }
}

/// T1590: up through the jump of a sharp stall and back down.
#[test]
fn inside_a_sharp_stalls_jump_every_state_solves() {
    let section = stalling(14, &[(15.0, 0.9), (20.0, 0.85), (30.0, 0.8), (40.0, 0.8)]);
    let degrees: Vec<f64> = (0..=50)
        .chain((0..50).rev())
        .map(|h| f64::from(h) * 0.5)
        .collect();
    let (plain, followed) = sweeps(&degrees, &section);
    let filled = gaps_filled(&section, &plain, &followed);
    if volar_testdata::GLIBC_MATH {
        assert_eq!(
            filled,
            [17.0, 17.5, 18.0, 16.0, 15.5, 15.0, 13.0, 12.5, 12.0, 11.5]
        );
    }
    assert!(filled.len() >= 3, "{filled:?}");
    assert_eq!(plain.clmax, followed.clmax);
}

/// One strip's equation `F(e) = P(e) - cl0 - s delta(e)` at the method's angle
/// `e` (radians) of its polar's rows.
fn equation(section: &StripSection, cl0: f64, s: f64) -> Vec<(f64, f64)> {
    let c = section.curve;
    let rows = section.turned().alpha.iter().zip(&section.polar.cl);
    rows.map(|(a, cl)| {
        let e = a.to_radians();
        (e, cl - cl0 - s * (cl / c.slope + c.zero_lift - e))
    })
    .collect()
}

/// The equation's value at `e` and its slope there, between the rows.
fn value(rows: &[(f64, f64)], e: f64) -> (f64, f64) {
    let k = rows.partition_point(|r| r.0 <= e).clamp(1, rows.len() - 1);
    let ((a, f), (b, g)) = (rows[k - 1], rows[k]);
    let slope = (g - f) / (b - a);
    (f + slope * (e - a), slope)
}

/// Every angle that solves the equation.
fn one_strip(rows: &[(f64, f64)]) -> Vec<f64> {
    rows.windows(2)
        .filter(|w| w[0].1 * w[1].1 <= 0.0 && w[0].1 != w[1].1)
        .map(|w| w[0].0 + (w[1].0 - w[0].0) * w[0].1 / (w[0].1 - w[1].1))
        .collect()
}

/// No Newton steps: the path's solution alone.
const PATH_ONLY: DecamberOptions = DecamberOptions {
    tolerance: 1e-9,
    max_iterations: 0,
    max_step: 0.02,
    follow: true,
};

/// A polar with rows every 4 deg from -20 to 40 deg, `cl` 2 pi alpha up to
/// 8 deg and the given lifts after.
fn ragged(after: &[f64]) -> StripSection {
    let two_pi = 2.0 * std::f64::consts::PI;
    let mut rows: Vec<(f64, f64)> = (-5..=2)
        .map(|k| f64::from(k) * 4.0)
        .map(|a| (a, two_pi * a.to_radians()))
        .collect();
    for (k, cl) in (3..).zip(after) {
        rows.push((f64::from(k) * 4.0, *cl));
    }
    let curve = LiftCurve {
        slope: two_pi,
        zero_lift: 0.0,
    };
    StripSection::with_curve(polar(&rows), curve).unwrap()
}

/// Every solution of the strips by solving each combination of pieces with
/// Cramer's rule or elimination (up to three strips).
fn every_solution(sections: &[StripSection], cl0: &[f64], s: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = sections.len();
    let pieces: Vec<usize> = sections.iter().map(|s| s.polar.alpha.len() - 1).collect();
    let total: usize = pieces.iter().product();
    let mut out = Vec::new();
    for combination in 0..total {
        let mut rest = combination;
        // Each strip's lift and decambering as `value + slope e`.
        let mut lift = Vec::new();
        let mut camber = Vec::new();
        let mut range = Vec::new();
        for (sec, &count) in sections.iter().zip(&pieces) {
            let k = rest % count;
            rest /= count;
            let rows = &sec.turned().alpha;
            let (a, b) = (rows[k].to_radians(), rows[k + 1].to_radians());
            let p = (sec.polar.cl[k + 1] - sec.polar.cl[k]) / (b - a);
            let v = sec.polar.cl[k] - p * a;
            lift.push((v, p));
            camber.push((
                v / sec.curve.slope + sec.curve.zero_lift,
                p / sec.curve.slope - 1.0,
            ));
            range.push((a, b));
        }
        // lift - S camber = cl0, by elimination with pivoting.
        let mut m: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                let mut row: Vec<f64> = (0..n)
                    .map(|j| (if i == j { lift[i].1 } else { 0.0 }) - s[i][j] * camber[j].1)
                    .collect();
                let known: f64 = (0..n).map(|j| s[i][j] * camber[j].0).sum();
                row.push(cl0[i] - lift[i].0 + known);
                row
            })
            .collect();
        for c in 0..n {
            let pivot = (c..n)
                .max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))
                .unwrap();
            m.swap(c, pivot);
            let row = m[c].clone();
            for (_, other) in m.iter_mut().enumerate().filter(|(r, _)| *r != c) {
                let f = other[c] / row[c];
                for (x, y) in other.iter_mut().zip(&row) {
                    *x -= f * y;
                }
            }
        }
        let e: Vec<f64> = (0..n).map(|i| m[i][n] / m[i][i]).collect();
        if (0..n).all(|i| (range[i].0 - 1e-9..=range[i].1 + 1e-9).contains(&e[i])) {
            out.push((0..n).map(|i| camber[i].0 + camber[i].1 * e[i]).collect());
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// One strip's path from the start runs one way along its lift curve
    /// and takes the first solution there; without one that way, another
    /// path takes one of the rest.
    #[test]
    fn one_strip_takes_the_first_solution_on_its_way(
        after in prop::collection::vec(0.3f64..1.6, 8),
        cl0 in -0.5f64..3.0,
        s in 1.0f64..6.0,
        start in -0.4f64..0.1,
    ) {
        let section = ragged(&after);
        let rows = equation(&section, cl0, s);
        let all = one_strip(&rows);
        let e = section.curve.effective_alpha(cl0 + s * start, start);
        prop_assume!((-20.0..=40.0).contains(&e.to_degrees()) && !all.is_empty());
        let d = decamber(&[cl0], &[vec![s]], &[Some(section.clone())], &[start], PATH_ONLY).unwrap();
        let got = section.curve.effective_alpha(d.cl[0], d.delta[0]);
        let (f, slope) = value(&rows, e);
        prop_assume!(f.abs() > 1e-6 && slope.abs() > 1e-6);
        let way = -(f * slope).signum();
        let first = all
            .iter()
            .filter(|x| (*x - e) * way >= 0.0)
            .min_by(|a, b| (*a - e).abs().total_cmp(&(*b - e).abs()));
        match first {
            Some(x) => prop_assert!((got - x).abs() < 1e-7, "{got} of {all:?} from {e}, way {way}"),
            None => prop_assert!(all.iter().any(|x| (got - x).abs() < 1e-7), "{got} of {all:?}"),
        }
    }

    /// Two and three strips: what is found is one of all solutions.
    #[test]
    fn more_strips_find_one_of_all_solutions(
        after in prop::collection::vec(prop::collection::vec(0.3f64..1.6, 8), 2..=3),
        cl0 in prop::collection::vec(0.2f64..2.0, 3),
        own in 2.0f64..5.0,
        other in -0.6f64..0.0,
        alike in any::<bool>(),
    ) {
        let n = after.len();
        // Alike strips pass their rows together, as a symmetric wing's do.
        let sections: Vec<StripSection> = (0..n).map(|i| ragged(&after[if alike { 0 } else { i }])).collect();
        let cl0: Vec<f64> = (0..n).map(|i| cl0[if alike { 0 } else { i }]).collect();
        let s: Vec<Vec<f64>> = (0..n)
            .map(|i| (0..n).map(|j| if i == j { own } else { other }).collect())
            .collect();
        let some: Vec<Option<StripSection>> = sections.iter().cloned().map(Some).collect();
        let start = vec![0.0; n];
        prop_assume!(residuals(&cl0, &start, &some).is_ok());
        let all = every_solution(&sections, &cl0, &s);
        prop_assume!(!all.is_empty());
        let d = decamber(&cl0, &s, &some, &start, PATH_ONLY);
        prop_assert!(d.is_ok(), "{d:?} of {all:?}");
        let d = d.unwrap();
        let off = all
            .iter()
            .map(|x| x.iter().zip(&d.delta).fold(0.0_f64, |m, (a, b)| m.max((a - b).abs())))
            .fold(f64::INFINITY, f64::min);
        prop_assert!(off < 1e-8, "{:?} is none of {all:?}", d.delta);
    }
}

/// T2717: a sweep that ends at its first unsolved state has the full
/// sweep's points up to and with that one, whether the last angle solves,
/// the middle one does not, or none is asked for.
#[test]
fn a_sweep_ends_where_it_is_told() {
    let section = stalling(14, &[(15.0, 0.9), (20.0, 0.85), (30.0, 0.8), (40.0, 0.8)]);
    let sections = |n| vec![Some(section.clone()); n];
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
    let sections = sections(mesh.strips.len());
    let opts = DecamberOptions::default();
    // 17 deg does not solve without the option, 18.5 deg does.
    for (degrees, points) in [
        (&[4.0, 10.0, 16.5, 17.0, 17.5, 18.5][..], 4),
        (&[4.0, 10.0, 16.5], 3),
        (&[], 0),
    ] {
        let alphas: Vec<f64> = degrees.iter().map(|a: &f64| a.to_radians()).collect();
        let full = stall_sweep(&prep, &mesh, &camber, &base, &alphas, &sections, opts);
        assert_eq!(full.points.len(), degrees.len());
        let mut asked = 0;
        let part = stall_sweep_while(
            &prep,
            &mesh,
            &camber,
            &base,
            &alphas,
            &sections,
            opts,
            |p| {
                asked += 1;
                p.solution.is_ok()
            },
        );
        assert_eq!((part.points.len(), asked), (points, points));
        assert_eq!(part.points, full.points[..points]);
        if points == 4 {
            assert!(part.points[3].solution.is_err() && full.points[5].solution.is_ok());
        }
    }
}

/// A lift no piece of the polar reaches: Newton's error, not a made-up
/// state; without the option the same.
#[test]
fn nothing_found_gives_newtons_error() {
    let curve = LiftCurve {
        slope: 6.0,
        zero_lift: 0.0,
    };
    let polar = polar(&[(-10.0, -1.0), (0.0, 0.0), (10.0, 1.0)]);
    let section = StripSection::with_curve(polar, curve).unwrap();
    for follow in [false, true] {
        let opts = DecamberOptions {
            follow,
            ..PATH_ONLY
        };
        // The strip needs an angle past 10 deg.
        let e = decamber(
            &[1.02],
            &[vec![0.1]],
            &[Some(section.clone())],
            &[0.0],
            opts,
        );
        assert!(
            matches!(e, Err(DecamberError::NotConverged { iterations: 0, .. })),
            "{e:?}"
        );
    }
}
