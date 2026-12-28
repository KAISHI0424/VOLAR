//! T1588: the angle where stall starts, found between a sweep's states
//! (`volar_aero::decamber::stall_onset`), on `decamber_stall.rs`'s
//! rectangular and tapered wings and stalling section polar: inside the
//! sweep's interval, a state on each side of it to check, and the same to
//! 0.01 deg from sweeps of 0.5, 1, 1.4 and 2 deg steps.

use volar_aero::decamber::{
    DecamberError, DecamberOptions, StallOnset, StallSweep, StripCamber, StripSection, stall_alpha,
    stall_margins, stall_onset, stall_sweep,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::PolarSet;

const TOL: f64 = 0.01;

struct Wing {
    mesh: Mesh,
    prep: Prepared,
    camber: StripCamber,
    base: OperatingPoint,
    sections: Vec<Option<StripSection>>,
}

fn stalling() -> PolarSet {
    let two_pi = 2.0 * std::f64::consts::PI;
    let mut rows: Vec<(f64, f64)> = (-10..=10)
        .map(f64::from)
        .map(|a| (a, two_pi * a.to_radians()))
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
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        alpha: rows.iter().map(|r| r.0).collect(),
        cl: rows.iter().map(|r| r.1).collect(),
        cd: vec![0.01; rows.len()],
        cm: vec![0.0; rows.len()],
    }
}

impl Wing {
    fn new(tip_x: f64, tip_chord: f64) -> Self {
        Self::with(tip_x, tip_chord, stalling())
    }

    fn with(tip_x: f64, tip_chord: f64, polar: PolarSet) -> Self {
        let text = format!(
            "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
             SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
             SECTION\n0 0 0 1 0\nSECTION\n{tip_x} 4 0 {tip_chord} 0\n"
        );
        let file = parse_avl(&text).unwrap();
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
        let section = StripSection::new(polar).unwrap();
        let sections = vec![Some(section); mesh.strips.len()];
        Self {
            mesh,
            prep,
            camber,
            base,
            sections,
        }
    }

    fn sweep(&self, degrees: &[f64]) -> StallSweep {
        self.sweep_with(degrees, DecamberOptions::default())
    }

    fn sweep_with(&self, degrees: &[f64], opts: DecamberOptions) -> StallSweep {
        let alphas: Vec<f64> = degrees.iter().map(|a| a.to_radians()).collect();
        stall_sweep(
            &self.prep,
            &self.mesh,
            &self.camber,
            &self.base,
            &alphas,
            &self.sections,
            opts,
        )
    }

    fn onset(&self, sweep: &StallSweep, tol: f64) -> Result<Option<StallOnset>, DecamberError> {
        self.onset_with(sweep, tol, DecamberOptions::default())
    }

    fn onset_with(
        &self,
        sweep: &StallSweep,
        tol: f64,
        opts: DecamberOptions,
    ) -> Result<Option<StallOnset>, DecamberError> {
        stall_onset(
            &self.prep,
            &self.mesh,
            &self.camber,
            &self.base,
            &self.sections,
            opts,
            sweep,
            tol.to_radians(),
        )
    }

    /// The strip's distance from the plane of symmetry over the semi-span.
    fn station(&self, j: usize) -> f64 {
        self.mesh.strips[j].le.y.abs() / 4.0
    }
}

fn steps(step: f64, last: f64) -> Vec<f64> {
    let mut out = vec![0.0];
    while out[out.len() - 1] < last {
        out.push(out[out.len() - 1] + step);
    }
    out
}

#[test]
fn the_onset_does_not_depend_on_the_step() {
    for (name, tip_x, tip_chord, inboard) in [
        ("rectangular", 0.0, 1.0, true),
        ("tapered", 0.175, 0.3, false),
    ] {
        let wing = Wing::new(tip_x, tip_chord);
        let mut found = Vec::new();
        for step in [0.5, 1.0, 1.4, 2.0] {
            let sweep = wing.sweep(&steps(step, 18.0));
            let (coarse, _) = sweep.onset.unwrap();
            let got = wing.onset(&sweep, TOL).unwrap().unwrap();
            let (alpha, below) = (got.alpha.to_degrees(), got.below.unwrap().to_degrees());
            // Inside the sweep's interval, both ends 0.01 deg apart.
            let coarse = coarse.to_degrees();
            assert!(
                below < alpha && alpha - below <= TOL,
                "{name}: {below} {alpha}"
            );
            assert!(
                coarse - step <= below && alpha <= coarse,
                "{name} {step}: {alpha}"
            );
            // A sweep that ends on the two states: the first unstalled, the
            // second stalled, on the strip named.
            let ends = wing.sweep(&[below - 1.0, below, alpha]);
            // The two sides tie to round-off: always the first, the right one.
            let (_, strip) = ends.onset.unwrap();
            assert_eq!(strip, got.strip, "{name}");
            assert!(wing.mesh.strips[strip].le.y > 0.0, "{name}: {strip}");
            let margin = |k: usize| {
                let m = stall_margins(&wing.sections, ends.points[k].solution.as_ref().unwrap());
                m.iter().flatten().copied().fold(f64::MAX, f64::min)
            };
            assert!(margin(1) >= 0.0 && margin(2) < 0.0, "{name}");
            // The margin crosses zero there: it is small on both sides.
            assert!(margin(1) < 0.1 && margin(2) > -0.1, "{name}");
            let station = wing.station(got.strip);
            assert_eq!(station < 0.25, inboard, "{name}: {station}");
            found.push(alpha);
        }
        eprintln!("{name}: onset {found:?}");
        let (lo, hi) = found
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), &a| (l.min(a), h.max(a)));
        assert!(hi - lo <= TOL, "{name}: {found:?}");
        // Finer: a bracket inside every coarser one.
        let sweep = wing.sweep(&steps(0.7, 18.0));
        let fine = wing.onset(&sweep, 5e-3).unwrap().unwrap();
        for alpha in found {
            let off = alpha - fine.alpha.to_degrees();
            assert!((-5e-3..=TOL).contains(&off), "{name}: {off}");
        }
    }
}

/// The gap at the peak: a sweep whose middle state falls in it still gives
/// the onset, a tolerance narrower than it the solver's error.
#[test]
fn a_middle_state_that_does_not_solve() {
    let wing = Wing::new(0.0, 1.0);
    let gap = 15.779;
    let sweep = wing.sweep(&[14.0, gap - 0.5, gap, gap + 0.5]);
    let error = sweep.points[2].solution.clone().unwrap_err();
    assert!(
        matches!(error, DecamberError::NotConverged { .. }),
        "{error}"
    );
    let onset = wing.onset(&sweep, TOL).unwrap().unwrap();
    let (alpha, below) = (onset.alpha.to_degrees(), onset.below.unwrap().to_degrees());
    assert!(
        below < gap && gap < alpha && alpha - below <= TOL,
        "{below} {alpha}"
    );
    let error = wing.onset(&sweep, 1e-4).unwrap_err();
    assert!(
        matches!(error, DecamberError::NotConverged { .. }),
        "{error}"
    );
}

/// `cl = 2 pi alpha` to 12 deg, then a drop to a third within 1 deg.
fn sharp() -> PolarSet {
    let two_pi = 2.0 * std::f64::consts::PI;
    let mut rows: Vec<(f64, f64)> = (-10..=12)
        .map(f64::from)
        .map(|a| (a, two_pi * a.to_radians()))
        .collect();
    rows.extend([(13.0, 0.45), (20.0, 0.45), (40.0, 0.5)]);
    PolarSet {
        alpha: rows.iter().map(|r| r.0).collect(),
        cl: rows.iter().map(|r| r.1).collect(),
        cd: vec![0.01; rows.len()],
        cm: vec![0.0; rows.len()],
        ..stalling()
    }
}

/// T2718: with `DecamberOptions::follow` the peak has no gap, so any
/// tolerance is reached: the angle is the same to 1e-6 deg from sweeps of
/// every step, for the rounded polar and one that drops sharply, where the
/// plain search stops short.
#[test]
fn following_the_paths_reaches_any_tolerance() {
    let follow = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    for (name, tip_x, tip_chord, polar, gap) in [
        ("rounded, rectangular", 0.0, 1.0, stalling(), true),
        ("rounded, tapered", 0.175, 0.3, stalling(), false),
        ("sharp, rectangular", 0.0, 1.0, sharp(), true),
        ("sharp, tapered", 0.175, 0.3, sharp(), true),
    ] {
        let wing = Wing::with(tip_x, tip_chord, polar);
        let sweep = |step: f64| wing.sweep_with(&steps(step, 18.0), follow);
        let onset = |step: f64, tol: f64| {
            let found = wing.onset_with(&sweep(step), tol, follow);
            found.unwrap_or_else(|e| panic!("{name}: {e}")).unwrap()
        };
        let fine = onset(0.7, 1e-7);
        for step in [0.5, 1.0, 1.4, 2.0] {
            let got = onset(step, 1e-6);
            let (alpha, below) = (got.alpha.to_degrees(), got.below.unwrap().to_degrees());
            assert!(below < alpha && alpha - below <= 1e-6 + 1e-12, "{name}");
            let off = alpha - fine.alpha.to_degrees();
            assert!((-1e-7..=1e-6).contains(&off), "{name} {step}: {off:e}");
            assert_eq!(got.strip, fine.strip, "{name} {step}");
        }
        // The state below has no strip past its peak, the one above has, by
        // hardly more than the tolerance where the lift does not jump.
        let ends = [fine.below.unwrap().to_degrees(), fine.alpha.to_degrees()];
        // Right below a jump another state has a strip just past its peak, and
        // a long step ends there: these shrink tenfold.
        let before = [0.1, 1e-2, 1e-3, 1e-4, 1e-5, 1e-6].map(|d| ends[0] - d);
        let last = before.len();
        let ends = wing.sweep_with(&[&before[..], &ends].concat(), follow);
        let margin = |k: usize| {
            let m = stall_margins(&wing.sections, ends.points[k].solution.as_ref().unwrap());
            m.iter().flatten().copied().fold(f64::MAX, f64::min)
        };
        for below in 0..=last {
            assert!(margin(below) >= 0.0, "{name}: {below} {}", margin(below));
        }
        assert!(margin(last) < 1e-5, "{name}: {}", margin(last));
        assert!(margin(last + 1) < 0.0, "{name}: {}", margin(last + 1));
        // The plain search stops at the gap where there is one.
        let plain = wing.onset(&wing.sweep(&steps(1.0, 18.0)), 1e-6);
        assert_eq!(plain.is_err(), gap, "{name}: {plain:?}");
    }
}

/// No stalled state: none. A sweep whose first state is stalled: that state,
/// nothing below it. An angle no polar reaches: the solve's error.
#[test]
fn sweeps_without_a_state_on_each_side() {
    let mut wing = Wing::new(0.0, 1.0);
    let sweep = wing.sweep(&[0.0, 5.0, 10.0]);
    assert_eq!((sweep.onset, wing.onset(&sweep, TOL)), (None, Ok(None)));

    let sweep = wing.sweep(&[17.5, 18.0]);
    let (alpha, strip) = sweep.onset.unwrap();
    let got = wing.onset(&sweep, TOL).unwrap().unwrap();
    let want = StallOnset {
        alpha,
        below: None,
        strip,
    };
    assert_eq!(got, want);

    // Strips without a section never stall.
    let sweep = wing.sweep(&steps(1.0, 18.0));
    let onset = wing.onset(&sweep, TOL).unwrap().unwrap();
    assert_eq!(stall_alpha(&stalling()), 14.0);
    assert!(onset.alpha.to_degrees() > 14.0);
    wing.sections.fill(None);
    let sweep = wing.sweep(&steps(1.0, 18.0));
    assert_eq!(wing.onset(&sweep, TOL), Ok(None));
}

#[test]
#[should_panic(expected = "a tolerance above zero")]
fn a_tolerance_of_zero_is_refused() {
    let wing = Wing::new(0.0, 1.0);
    let sweep = wing.sweep(&[0.0]);
    let _ = wing.onset(&sweep, 0.0);
}
