//! T3381: the steady roll rate that a stalled wing settles at
//! (`volar_aero::autorotation`), on the rectangular wing of T1037 with its
//! rounded polar carried on to both sides, at every degree from 0 to 28 and the half ones from 17.5 to 22.5: the
//! moment at the rate is zero and stops a faster roll, it drives the roll all
//! the way there from the rate it starts at, the left wing's rate is the right
//! one's mirrored, and below stall there is none. The rate that ailerons hold
//! on a wing whose polars do not stall is the linear one.

use volar_aero::autorotation::{
    Autorotation, AutorotationSearch, RATE_LIMIT, RATE_STEP, SMALLEST_RATE, autorotation,
    autorotation_beyond, roll_damping, rolling, stability_roll,
};
use volar_aero::decamber::{
    DecamberError, DecamberOptions, Decambered, LiftCurve, StripCamber, StripSection, decamber,
    stall_sweep,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::{AvlFile, parse_avl};
use volar_io::polar::PolarSet;

const AVL: &str = "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                   SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
                   SECTION\n0 0 0 1 0\nCONTROL\naileron 2.0 0.75 0 0 0 -1\n\
                   SECTION\n0 4 0 1 0\nCONTROL\naileron 2.0 0.75 0 0 0 -1\n";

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

/// The lattice's slope to 10 deg, a rounded peak at 14 and flat past 30.
fn stalling() -> PolarSet {
    let slope = std::f64::consts::TAU;
    let mut rows = vec![(-40.0, -1.2), (-14.0, -1.2)];
    rows.extend((-10..=10).map(|a| (f64::from(a), slope * f64::from(a).to_radians())));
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
        (60.0, 0.80),
    ]);
    polar(&rows)
}

struct Wing {
    file: AvlFile,
    mesh: Mesh,
    prepared: Prepared,
    camber: StripCamber,
    sections: Vec<Option<StripSection>>,
}

impl Wing {
    fn new(set: PolarSet) -> Self {
        Self::with(StripSection::new(set).unwrap())
    }

    fn with(section: StripSection) -> Self {
        let file = parse_avl(AVL).unwrap();
        let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
        let r = file.header.xyz_ref;
        let prepared = Prepared::new(&file, &mesh, 0.0, r, r).unwrap();
        let camber = prepared.strip_camber(&mesh).unwrap();
        let sections = vec![Some(section); mesh.strips.len()];
        Self {
            file,
            mesh,
            prepared,
            camber,
            sections,
        }
    }

    fn at(&self, degrees: f64, aileron: f64) -> OperatingPoint {
        OperatingPoint {
            alpha: degrees.to_radians(),
            beta: 0.0,
            wrot: Vec3::ZERO,
            delcon: vec![aileron],
            mach: 0.0,
            xyz_ref: self.file.header.xyz_ref,
            cdref: 0.0,
        }
    }

    fn solve(
        &self,
        p: &OperatingPoint,
        start: &[f64],
        follow: bool,
    ) -> Result<Decambered, DecamberError> {
        let cl0 = self.prepared.strip_cl0(&self.mesh, p, &[]);
        let vinf = volar_aero::vinfab(p.alpha, p.beta).v;
        let s = self.camber.matrix(&self.mesh, vinf, p.wrot);
        let options = DecamberOptions {
            follow,
            ..DecamberOptions::default()
        };
        let tight = DecamberOptions {
            tolerance: 1e-13,
            follow: false,
            ..options
        };
        let solve = |options| decamber(&cl0, &s, &self.sections, start, options);
        solve(tight)
            .or_else(|_| solve(DecamberOptions { follow, ..tight }))
            .or_else(|_| solve(options))
    }

    fn search(
        &self,
        p: &OperatingPoint,
        d: &Decambered,
        follow: bool,
        right: bool,
    ) -> AutorotationSearch {
        let options = DecamberOptions {
            follow,
            ..DecamberOptions::default()
        };
        let model = (&self.file, &self.mesh);
        let (prep, camber) = (&self.prepared, &self.camber);
        autorotation(prep, model, camber, p, &self.sections, d, options, right)
    }

    /// Every steady rate past `found` (T3511).
    fn beyond(&self, p: &OperatingPoint, found: &Autorotation, right: bool) -> Vec<Autorotation> {
        let options = DecamberOptions {
            follow: true,
            ..DecamberOptions::default()
        };
        let model = (&self.file, &self.mesh);
        let (prep, camber) = (&self.prepared, &self.camber);
        let next = |a: &Autorotation| {
            autorotation_beyond(prep, model, camber, p, &self.sections, a, options, right).found
        };
        std::iter::successors(next(found), next).collect()
    }

    fn roll(&self, p: &OperatingPoint, d: &Decambered) -> f64 {
        stability_roll((&self.file, &self.mesh), &d.cl, p.alpha, p.xyz_ref)
    }

    fn damping(&self, p: &OperatingPoint, d: &Decambered) -> f64 {
        let model = (&self.file, &self.mesh);
        roll_damping(&self.prepared, model, &self.camber, p, &self.sections, d).unwrap()
    }
}

#[test]
fn a_stalled_wing_settles_where_its_moment_is_zero() {
    let wing = Wing::new(stalling());
    let bref = 8.0;
    // Every half degree where the strips stall one by one.
    let degrees: Vec<f64> = (0..=56)
        .filter(|k| k % 2 == 0 || (35..=45).contains(k))
        .map(|k| 0.5 * f64::from(k))
        .collect();
    let alphas: Vec<f64> = degrees.iter().map(|d| d.to_radians()).collect();
    let options = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let sweep = stall_sweep(
        &wing.prepared,
        &wing.mesh,
        &wing.camber,
        &wing.at(0.0, 0.0),
        &alphas,
        &wing.sections,
        options,
    );
    let (mut slow, mut past) = (Vec::new(), Vec::new());
    let (mut steady, mut at_once, mut after_a_push, mut none) = (0, 0, 0, 0);
    for (state, &degrees) in sweep.points.iter().zip(&degrees) {
        let p = wing.at(degrees, 0.0);
        let d = state.solution.as_ref().unwrap();
        let right = wing.search(&p, d, true, true);
        let left = wing.search(&p, d, true, false);
        assert_eq!(right.stopped, None, "{degrees}");
        let clp = wing.damping(&p, d);
        let Some(found) = &right.found else {
            // Never driven: the moment stops the roll at every step.
            assert_eq!((right.driven_from, left.found), (None, None), "{degrees}");
            assert!((right.to - RATE_LIMIT).abs() < 1e-12, "{degrees}");
            assert!(clp < 0.0, "{degrees}: {clp}");
            let mut strips = d.clone();
            for k in 1..=(RATE_LIMIT / RATE_STEP).round() as i32 {
                let p = rolling(&p, RATE_STEP * f64::from(k), bref);
                strips = wing.solve(&p, &strips.delta, true).unwrap();
                assert!(wing.roll(&p, &strips) < 0.0, "{degrees} {k}");
            }
            none += 1;
            continue;
        };
        // docs/decambering.md's numbers.
        assert!(degrees > 16.0, "{degrees}");
        if degrees == 25.0 {
            assert!((0.30..0.31).contains(&found.rate), "{}", found.rate);
        }
        eprintln!("{degrees} deg: from {} to {:.4}", found.from, found.rate);
        assert_eq!(right.driven_from, Some(found.from));
        if found.rate < RATE_STEP {
            slow.push(degrees);
        }
        assert!(
            (0.0..found.rate).contains(&found.from),
            "{degrees} {found:?}"
        );
        // T3511: each faster one is a steady rate as well, set off past the
        // last one, and where the search from the last state in small steps
        // is driven from `from` on.
        let faster = wing.beyond(&p, found, true);
        let mut before = found;
        for a in &faster {
            let what = format!("{degrees}: {} after {}", a.rate, before.rate);
            assert!(before.rate <= a.from && a.from < a.rate, "{what}");
            let steps = (a.from / RATE_STEP).floor() as i32;
            let mut strips = before.solution.clone();
            for k in (before.rate / RATE_STEP).floor() as i32 + 1..=steps + 1 {
                let rate = RATE_STEP * f64::from(k);
                let at = rolling(&p, rate, bref);
                strips = wing.solve(&at, &strips.delta, true).unwrap();
                let driven = wing.roll(&at, &strips) > 0.0;
                assert_eq!(driven, rate > a.from + 1e-9, "{what}: {rate}");
            }
            let there = rolling(&p, a.rate, bref);
            let again = wing.solve(&there, &a.solution.delta, true).unwrap();
            assert!((wing.roll(&there, &again) - a.moment).abs() < 1e-11);
            match a.damping {
                Some(damping) => assert!(damping < 0.0 && a.moment.abs() < 1e-10, "{what}"),
                None => assert!(a.moment > 1e-10, "{what}"),
            }
            before = a;
        }
        // Its mirror image is the left wing's list.
        let others = wing.beyond(&p, left.found.as_ref().unwrap(), false);
        assert_eq!(others.len(), faster.len(), "{degrees}");
        for (a, b) in faster.iter().zip(&others) {
            assert!((a.rate + b.rate).abs() < 1e-9 && (a.from + b.from).abs() < 1e-9);
        }
        past.push(faster.len());
        // The other wing's drop is the mirror image.
        let other = left.found.unwrap();
        assert!((other.rate + found.rate).abs() < 1e-9, "{degrees}");
        assert_eq!(other.from + found.from, 0.0, "{degrees}");
        assert_eq!(other.damping.is_some(), found.damping.is_some());
        let n = wing.mesh.strips.len();
        for i in 0..n / 2 {
            let (a, b) = (found.solution.cl[i], other.solution.cl[i + n / 2]);
            assert!((a - b).abs() < 1e-8, "{degrees}: strip {i}: {a} {b}");
        }
        // It is the state it says: solved again from itself.
        let there = rolling(&p, found.rate, bref);
        let again = wing.solve(&there, &found.solution.delta, true).unwrap();
        assert!((wing.roll(&there, &again) - found.moment).abs() < 1e-11);
        if let Some(damping) = found.damping {
            assert!(found.moment.abs() < 1e-10, "{degrees}: {}", found.moment);
            assert!(damping < 0.0, "{degrees}: {damping}");
            let beside = |h: f64| {
                let p = rolling(&p, found.rate + h, bref);
                wing.roll(&p, &wing.solve(&p, &found.solution.delta, false).unwrap())
            };
            let h = 1e-6;
            let slope = (beside(h) - beside(-h)) / (2.0 * h);
            assert!(
                (slope - damping).abs() < 1e-5,
                "{degrees}: {slope} {damping}"
            );
            steady += 1;
        } else {
            // A jump: it still drives the roll here, and just past it no more.
            assert!(found.moment > 1e-10, "{degrees}: {}", found.moment);
            let past = rolling(&p, found.rate + 1e-9, bref);
            let beyond = wing.solve(&past, &found.solution.delta, true).unwrap();
            assert!(wing.roll(&past, &beyond) < 0.0, "{degrees}");
        }
        // In the last step before `from` the roll is not driven yet.
        if found.from > 0.0 {
            let mut strips = d.clone();
            for k in 1..=(found.from / RATE_STEP).round() as i32 {
                let p = rolling(&p, RATE_STEP * f64::from(k), bref);
                strips = wing.solve(&p, &strips.delta, true).unwrap();
                assert!(wing.roll(&p, &strips) <= 1e-11, "{degrees} {k}");
            }
        }
        if found.from == 0.0 {
            at_once += 1;
        } else {
            after_a_push += 1;
        }
    }
    eprintln!("{steady} steady, {at_once} at once, {after_a_push} after a push, {none} none");
    assert_eq!(slow, [17.5]);
    // How many faster ones each angle with a rate has.
    assert_eq!(past, [0, 0, 3, 2, 2, 0, 1, 1, 2, 1, 0, 1, 0, 1, 0, 0, 0]);
    assert_eq!(at_once + after_a_push + none, 35);
    assert!(steady >= 15 && at_once >= 5 && after_a_push >= 9 && none >= 16);
}

/// T3498: a roll that drives itself from rate zero and settles within the
/// first step of the search is found too, from [`SMALLEST_RATE`] on, where no
/// push sets off a faster one.
#[test]
fn a_slow_autorotation_is_found() {
    let wing = Wing::new(stalling());
    let degrees: Vec<f64> = (0..=16)
        .map(f64::from)
        .chain((0..=16).map(|k| 17.0 + 0.05 * f64::from(k)))
        .collect();
    let alphas: Vec<f64> = degrees.iter().map(|d| d.to_radians()).collect();
    let options = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    let zero = wing.at(0.0, 0.0);
    let (prep, camber) = (&wing.prepared, &wing.camber);
    let sweep = stall_sweep(
        prep,
        &wing.mesh,
        camber,
        &zero,
        &alphas,
        &wing.sections,
        options,
    );
    let (mut slow, mut pushed, mut none) = (Vec::new(), 0, 0);
    for (state, &degrees) in sweep.points.iter().zip(&degrees) {
        let p = wing.at(degrees, 0.0);
        let d = state.solution.as_ref().unwrap();
        let clp = wing.damping(&p, d);
        let right = wing.search(&p, d, true, true);
        let left = wing.search(&p, d, true, false);
        // The moment at a small rate is the damping's.
        let small = rolling(&p, 1e-6, 8.0);
        let push = wing.roll(&small, &wing.solve(&small, &d.delta, true).unwrap());
        assert!((push / 1e-6 - clp).abs() < 1e-3, "{degrees}: {push} {clp}");
        let Some(found) = right.found else {
            assert_eq!(left.found, None, "{degrees}");
            assert!(clp < 0.0, "{degrees}: {clp}");
            none += 1;
            continue;
        };
        if found.from > 0.0 {
            // Only a push sets this one off, past the first step.
            assert!(found.rate > RATE_STEP, "{degrees}: {}", found.rate);
            pushed += 1;
            continue;
        }
        assert!(clp > 0.0, "{degrees}: {clp}");
        assert!(found.rate < RATE_STEP, "{degrees}: {}", found.rate);
        assert_eq!((found.from, right.driven_from), (0.0, Some(0.0)));
        assert!((left.found.unwrap().rate + found.rate).abs() < 1e-9);
        assert!(found.rate > SMALLEST_RATE, "{degrees}: {}", found.rate);
        // The moment is zero there, or jumps through it.
        assert_eq!(found.moment < 1e-10, found.damping.is_some(), "{degrees}");
        assert!(found.moment > -1e-10, "{degrees}: {}", found.moment);
        assert!(found.damping.is_none_or(|d| d < 0.0), "{degrees}");
        // Half as fast it still drives itself on, a little faster no more.
        for (part, driven) in [(0.5, true), (1.01, false)] {
            let p = rolling(&p, part * found.rate, 8.0);
            let from = if driven { d } else { &found.solution };
            let strips = wing.solve(&p, &from.delta, true).unwrap();
            assert_eq!(wing.roll(&p, &strips) > 0.0, driven, "{degrees} {part}");
        }
        if slow.is_empty() {
            // docs/decambering.md's number, at 17.45 deg.
            assert!((found.rate - 0.0094).abs() < 5e-5, "{}", found.rate);
        }
        slow.push((degrees * 100.0).round());
    }
    eprintln!("{slow:?} slow, {pushed} after a push, {none} none");
    assert_eq!(slow, [1745.0, 1750.0, 1770.0]);
    assert_eq!((pushed, none), (8, 23));
}

/// Without stall the wing rolls as fast as its ailerons and its damping say,
/// `-Cl/Clp`, to the side they push, and not at all to the other.
#[test]
fn ailerons_hold_the_linear_rate() {
    // A flat plate's `2 pi sin a`, the lattice's own lift (T3464).
    let slope = std::f64::consts::TAU;
    let line = slope * 60f64.to_radians().sin();
    let curve = LiftCurve {
        slope,
        zero_lift: 0.0,
    };
    let set = polar(&[(-60.0, -line), (60.0, line)]);
    let wing = Wing::with(StripSection::with_curve(set, curve).unwrap());
    for (degrees, aileron) in [(0.0, 1.0), (4.0, -2.5), (10.0, 6.0)] {
        let p = wing.at(degrees, aileron);
        let d = wing.solve(&p, &vec![0.0; wing.mesh.strips.len()], false);
        let d = d.unwrap();
        let (roll, clp) = (wing.roll(&p, &d), wing.damping(&p, &d));
        assert!(roll.abs() > 1e-3 && clp < -0.3, "{roll} {clp}");
        let to = |right| wing.search(&p, &d, false, right);
        let found = to(roll > 0.0).found.unwrap();
        let want = -roll / clp;
        assert!(
            (found.rate - want).abs() < 1e-9,
            "{degrees}: {} {want}",
            found.rate
        );
        assert_eq!(found.from, 0.0);
        assert!((found.damping.unwrap() - clp).abs() < 1e-9);
        let other = to(roll < 0.0);
        assert_eq!((other.found, other.driven_from), (None, None));
    }
}

/// The search says how far it came where a state has no solution, and where
/// a tip's section leaves its polar.
#[test]
fn a_search_that_stops_says_why() {
    let wing = Wing::new(stalling());
    let mut strips = vec![0.0; wing.mesh.strips.len()];
    let mut last = None;
    for degrees in 0..=16 {
        let d = wing.solve(&wing.at(f64::from(degrees), 0.0), &strips, false);
        last = Some(d.unwrap());
        strips.clone_from(&last.as_ref().unwrap().delta);
    }
    let search = wing.search(&wing.at(16.0, 0.0), &last.unwrap(), false, true);
    assert!(
        matches!(search.stopped, Some(DecamberError::NotConverged { .. })),
        "{search:?}"
    );
    assert!(search.found.is_none() && search.to < RATE_LIMIT);

    let mut short = stalling();
    let keep = short.alpha.iter().position(|&a| a == 25.0).unwrap();
    for column in [
        &mut short.alpha,
        &mut short.cl,
        &mut short.cd,
        &mut short.cm,
    ] {
        column.truncate(keep + 1);
    }
    let wing = Wing::new(short);
    let p = wing.at(8.0, 0.0);
    let d = wing.solve(&p, &vec![0.0; wing.mesh.strips.len()], true);
    let search = wing.search(&p, &d.unwrap(), true, false);
    // The left tip goes down, to 25 deg and more past 17 deg of its own.
    assert!(search.stopped.is_some() && search.found.is_none());
    let tip = 8.0 + (-search.to - RATE_STEP).atan().to_degrees();
    assert!(tip > 25.0 && search.to > -RATE_LIMIT, "{}", search.to);
}
