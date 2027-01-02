//! T4004: `stall_sweep_flown`, where every state has the strips' polars at the
//! speed that it flies at itself: on `test.avl` each state is that of a sweep
//! with the polars at its one speed, with the elevator at rest and holding the
//! moment, and without a dependence on the speed the sweep is the plain one
//! bit for bit.

use volar_aero::decamber::{
    DecamberError, DecamberOptions, Decambered, HeldMoment, OwnSpeed, StripCamber, StripSection,
    decamber, stall_onset, stall_onset_down, stall_sweep, stall_sweep_flown, stall_sweep_held,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_aero::vinfab;
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::polar::PolarSet;
use volar_testdata::runs_dir;

/// `cl = 2 pi sin(alpha)` less a part that grows with the angle's square to
/// `less` at 15 deg, then a fall of 0.05 a degree to 0.6.
fn section(less: f64) -> StripSection {
    let straight = |a: i32| {
        let lost = less * (f64::from(a) / 15.0).powi(2);
        2.0 * std::f64::consts::PI * f64::from(a).to_radians().sin() * (1.0 - lost)
    };
    let past = |a: i32| (straight(15) - 0.05 * f64::from(a - 15)).max(0.6);
    let cl = |a: i32| match a {
        ..-15 => -past(-a),
        -15..=15 => straight(a),
        _ => past(a),
    };
    let rows = || -40..=60;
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

struct Model {
    mesh: Mesh,
    prep: Prepared,
    camber: StripCamber,
    base: OperatingPoint,
    elevator: usize,
}

const TOLERANCE: f64 = 1e-7;

fn opts() -> DecamberOptions {
    DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    }
}

fn model() -> Model {
    let case = volar_io::case::load(&runs_dir().join("test.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let names = case.avl.control_names();
    let elevator = names.iter().position(|n| *n == "elevator").unwrap();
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
    Model {
        mesh,
        prep,
        camber,
        base,
        elevator,
    }
}

fn near(a: &[f64], b: &[f64], within: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < within)
}

impl Model {
    fn all(&self, less: f64) -> Vec<Option<StripSection>> {
        vec![Some(section(less)); self.mesh.strips.len()]
    }

    /// The strips' mean lift.
    fn lift(&self, d: &Decambered) -> f64 {
        let strips = self.mesh.strips.iter();
        let area: Vec<f64> = strips.map(|s| s.chord * s.width).collect();
        let all: f64 = d.cl.iter().zip(&area).map(|(c, a)| c * a).sum();
        all / area.iter().sum::<f64>()
    }

    /// The strips' pitching moment about a point 0.6 aft, which the elevator
    /// can hold.
    fn moment(&self, d: &Decambered) -> f64 {
        let strips = self.mesh.strips.iter().zip(&d.cl);
        strips
            .map(|(s, cl)| -cl * s.chord * s.width * (s.le[0] + 0.25 * s.chord - 0.6))
            .sum::<f64>()
            / 8.0
    }

    fn sweep(
        &self,
        alphas: &[f64],
        of: &[Option<StripSection>],
    ) -> volar_aero::decamber::StallSweep {
        let (prep, mesh) = (&self.prep, &self.mesh);
        stall_sweep(prep, mesh, &self.camber, &self.base, alphas, of, opts())
    }
}

fn radians(degrees: impl IntoIterator<Item = i32>) -> Vec<f64> {
    let degrees = degrees.into_iter().map(f64::from);
    degrees.map(f64::to_radians).collect()
}

/// What a section loses at `speed`: more at a smaller Reynolds number.
fn of_speed(speed: f64) -> f64 {
    (0.15 - 0.2 * speed.ln()).clamp(0.0, 0.3)
}

#[test]
fn each_state_is_that_of_a_sweep_at_its_own_speed() {
    let m = model();
    let sections = |v: f64| Ok(m.all(of_speed(v)));
    let speed = |_: &OperatingPoint, d: &Decambered, _: &[Option<StripSection>]| {
        let cl = m.lift(d);
        (cl > 0.01).then(|| 0.9 / cl.sqrt())
    };
    let own = OwnSpeed {
        sections: &sections,
        speed: &speed,
    };
    let moment = |_: &OperatingPoint, d: &Decambered, _: &[Option<StripSection>]| m.moment(d);
    let held = HeldMoment {
        control: m.elevator,
        moment: &moment,
        table: None,
    };
    let alphas = radians((-12..=14).step_by(2));
    let (prep, mesh, camber, base) = (&m.prep, &m.mesh, &m.camber, &m.base);
    for held in [None, Some(&held)] {
        let (got, speeds) = stall_sweep_flown(
            prep,
            mesh,
            camber,
            base,
            &alphas,
            opts(),
            held,
            &own,
            TOLERANCE,
        );
        assert_eq!(
            (got.sections.len(), speeds.len()),
            (alphas.len(), alphas.len())
        );
        // Where stall starts a strip is at its section's peak at the speed there.
        let onset = got.onset.unwrap().unwrap();
        assert!(
            onset.alpha > alphas[8] && onset.alpha <= alphas[11],
            "{onset:?}"
        );
        assert_eq!(got.onset_down.unwrap(), None);
        let (mut flown, mut still, mut past) = (0, 0, 0);
        for (k, p) in got.sweep.points.iter().enumerate() {
            let d = p.solution.as_ref().unwrap();
            let v = speeds[k].unwrap_or(1.0);
            // The speed is the state's own, and its sections are those there.
            match speeds[k] {
                Some(v) => {
                    let own = 0.9 / m.lift(d).sqrt();
                    assert!((own / v - 1.0).abs() <= 1e-10, "{k}: {own} {v}");
                    flown += 1;
                }
                None => {
                    assert!(m.lift(d) <= 0.01);
                    still += 1;
                }
            }
            assert_eq!(got.sections[k], m.all(of_speed(v)), "{k}");
            // It is a solution with those sections: Newton's steps stay there.
            let mut p = base.clone();
            p.alpha = alphas[k];
            if let Some(of) = got.deflections[k] {
                p.delcon[m.elevator] = of;
            }
            let cl0 = prep.strip_cl0(mesh, &p, &vec![0.0; mesh.n_designs]);
            let s = camber.matrix(mesh, vinfab(p.alpha, p.beta).v, p.wrot);
            let again = decamber(&cl0, &s, &got.sections[k], &d.delta, opts()).unwrap();
            assert!(again.iterations <= 2, "{k}: {}", again.iterations);
            assert!(near(&d.cl, &again.cl, 1e-8), "{k}");
            // Up to the stall, where there is only one, a sweep with those
            // sections alone comes to it too.
            if alphas[k] > onset.alpha {
                past += 1;
                continue;
            }
            let (to, of) = (&alphas[..=k], &got.sections[k]);
            let (want, deflection) = match held {
                None => (m.sweep(to, of), None),
                Some(held) => {
                    let all =
                        stall_sweep_held(prep, mesh, camber, base, to, of, opts(), held, TOLERANCE);
                    (all.sweep, all.deflections[k])
                }
            };
            let want = want.points[k].solution.as_ref().unwrap();
            assert!(near(&d.cl, &want.cl, 1e-8), "{k}");
            match (got.deflections[k], deflection) {
                (None, None) => {}
                (Some(a), Some(b)) => assert!((a - b).abs() < 1e-5, "{k}: {a} {b}"),
                other => panic!("{other:?}"),
            }
        }
        assert!(
            flown >= 9 && still >= 2 && past >= 3,
            "{flown} {still} {past}"
        );
        // Slow states have less lift than the sweep's own polars give, fast ones more.
        let plain = m.sweep(&alphas, &m.all(of_speed(1.0)));
        let cl = |p: &volar_aero::decamber::StallPoint| m.lift(p.solution.as_ref().unwrap());
        if held.is_none() {
            for (k, v) in speeds.iter().enumerate().take(9).skip(4) {
                let Some(v) = v else { continue };
                let more = cl(&got.sweep.points[k]) - cl(&plain.points[k]);
                assert!(more * (v - 1.0) > 0.0, "{k}: {more} at {v}");
            }
        }
        if held.is_none() {
            let to = [alphas[8], onset.alpha];
            let (there, v) =
                stall_sweep_flown(prep, mesh, camber, base, &to, opts(), None, &own, TOLERANCE);
            let of = m.all(of_speed(v[1].unwrap()));
            assert_eq!(there.sections[1], of);
            let fine = m.sweep(&alphas, &of);
            let fixed = stall_onset(prep, mesh, camber, base, &of, opts(), &fine, TOLERANCE);
            let fixed = fixed.unwrap().unwrap();
            assert!(
                (fixed.alpha - onset.alpha).abs() < 4.0 * TOLERANCE,
                "{fixed:?} {onset:?}"
            );
            assert_eq!(fixed.strip, onset.strip);
        }
    }
}

#[test]
fn polars_without_a_reynolds_number_give_the_plain_sweep() {
    let m = model();
    let of = m.all(0.1);
    let sections = |_: f64| Ok(of.clone());
    let speed = |_: &OperatingPoint, d: &Decambered, _: &[Option<StripSection>]| {
        let cl = m.lift(d);
        (cl > 0.0).then(|| 1.0 / cl.sqrt())
    };
    let own = OwnSpeed {
        sections: &sections,
        speed: &speed,
    };
    let moment = |_: &OperatingPoint, d: &Decambered, _: &[Option<StripSection>]| m.moment(d);
    let held = HeldMoment {
        control: m.elevator,
        moment: &moment,
        table: None,
    };
    let (prep, mesh, camber, base) = (&m.prep, &m.mesh, &m.camber, &m.base);
    // Up past the stall and back, and down past the one upside down.
    for degrees in [vec![-4, 2, 8, 14, 8], vec![0, -16, -26, -30]] {
        let alphas = radians(degrees);
        let (got, speeds) = stall_sweep_flown(
            prep,
            mesh,
            camber,
            base,
            &alphas,
            opts(),
            None,
            &own,
            TOLERANCE,
        );
        let want = m.sweep(&alphas, &of);
        assert_eq!(got.sweep, want);
        let onset = stall_onset(prep, mesh, camber, base, &of, opts(), &want, TOLERANCE);
        let down = stall_onset_down(prep, mesh, camber, base, &of, opts(), &want, TOLERANCE);
        assert_eq!((&got.onset, &got.onset_down), (&onset, &down));
        assert!(matches!((onset, down), (Ok(Some(_)), _) | (_, Ok(Some(_)))));
        for (v, p) in speeds.iter().zip(&want.points) {
            let cl = p.solution.as_ref().map(|d| m.lift(d));
            let own = cl.ok().filter(|cl| *cl > 0.0).map(|cl| 1.0 / cl.sqrt());
            assert_eq!(*v, own);
        }
        let (got, _) = stall_sweep_flown(
            prep,
            mesh,
            camber,
            base,
            &alphas,
            opts(),
            Some(&held),
            &own,
            TOLERANCE,
        );
        let want = stall_sweep_held(
            prep,
            mesh,
            camber,
            base,
            &alphas,
            &of,
            opts(),
            &held,
            TOLERANCE,
        );
        assert_eq!(got.sweep, want.sweep);
        assert_eq!(got.deflections, want.deflections);
        assert_eq!((got.onset, got.onset_down), (want.onset, want.onset_down));
    }
}

/// More lift at a higher speed is a slower state: with a jump between the two
/// there is no speed that is the state's own.
#[test]
fn a_speed_that_does_not_settle() {
    let m = model();
    let jump = |v: f64| if v >= 1.0 { 0.0 } else { 0.3 };
    let sections = |v: f64| Ok(m.all(jump(v)));
    // 1 between the speeds of the two lifts at 2 deg, and on one side of both
    // at the others.
    let alphas = radians([-6, 2, 6]);
    let plain = m.sweep(&alphas, &m.all(0.15));
    let middle = m.lift(plain.points[1].solution.as_ref().unwrap());
    let speed = |_: &OperatingPoint, d: &Decambered, _: &[Option<StripSection>]| {
        Some((middle / m.lift(d)).sqrt())
    };
    let own = OwnSpeed {
        sections: &sections,
        speed: &speed,
    };
    let (prep, mesh, camber, base) = (&m.prep, &m.mesh, &m.camber, &m.base);
    let (got, speeds) = stall_sweep_flown(
        prep,
        mesh,
        camber,
        base,
        &alphas,
        opts(),
        None,
        &own,
        TOLERANCE,
    );
    let Err(DecamberError::SpeedLeft { read, flown }) = got.sweep.points[1].solution else {
        panic!("{:?}", got.sweep.points[1]);
    };
    assert!(
        (read - 1.0) * (flown - 1.0) <= 0.0 && read != flown,
        "{read} {flown}"
    );
    let said = DecamberError::SpeedLeft {
        read: 1.0,
        flown: 0.9,
    };
    assert_eq!(
        said.to_string(),
        "the speed does not settle: with the polars read at 1.0000 times the run case's it is \
         0.9000 times that"
    );
    assert!(speeds[0].unwrap() > 1.0 && speeds[1].is_none() && speeds[2].unwrap() < 1.0);
    assert!(got.sections[1].is_empty());
    assert_eq!(got.sections[0], m.all(0.0));
    assert_eq!(got.sections[2], m.all(0.3));
    // The sweep goes on from the state before.
    assert_eq!(got.sweep.points[2].from, Some(alphas[0]));
}
