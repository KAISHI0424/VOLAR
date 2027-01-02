//! T4033: an angle that has no solution from the states below it, but has one
//! from the next solved angle above: `test.avl` with its flap down and polars
//! that end at -16 deg, which the downwash of the flap's edge drives one strip
//! of the tail past.
//!
//! - Every state that a sweep without the second way has is the same bit for
//!   bit, and so is every error that stays.
//! - Those it adds solve the equations to 1e-10, name the angle above that they
//!   came from, are off the branch, and stand right under it.
//! - So do the sweeps that hold the moment and that read the polars at each
//!   state's own speed, each state at its own deflection and speed.
//! - Without `follow`, nothing is tried again.
//! - T4034: `raised_to` a single angle has the state of the sweep that goes
//!   three degrees further, also where none of those below it leads there.

use volar_aero::decamber::{
    DecamberOptions, Decambered, HeldMoment, HeldSweep, OwnSpeed, StallPoint, StallSweep,
    StripCamber, StripSection, branch_warning, residuals, stall_sweep, stall_sweep_flown,
    stall_sweep_held, stall_sweep_while,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_aero::polar::{SpanPolars, read_side_file};
use volar_aero::strip_stall::{polars_of_strips, raised_to};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_testdata::{runs_dir, workspace_root};

struct Glider {
    case: volar_io::case::Case,
    mesh: Mesh,
    prep: Prepared,
    camber: StripCamber,
    polars: SpanPolars,
}

fn opts(follow: bool) -> DecamberOptions {
    DecamberOptions {
        follow,
        ..DecamberOptions::default()
    }
}

fn glider() -> Glider {
    let case = volar_io::case::load(&runs_dir().join("test.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), false).unwrap();
    let r = case.avl.header.xyz_ref;
    let prep = Prepared::new(&case.avl, &mesh, 0.0, r, r).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let recipes = workspace_root().join("tests/data/recipes");
    let text = std::fs::read_to_string(recipes.join("glider.polars")).unwrap();
    let polars = read_side_file(&text, &case.avl, &recipes).unwrap();
    Glider {
        case,
        mesh,
        prep,
        camber,
        polars,
    }
}

impl Glider {
    fn control(&self, name: &str) -> usize {
        let names = self.case.avl.control_names();
        names.iter().position(|n| *n == name).unwrap()
    }

    fn with_flap(&self, deg: f64) -> OperatingPoint {
        let mut delcon = vec![0.0; self.mesh.n_controls];
        delcon[self.control("flap")] = deg;
        OperatingPoint {
            alpha: 0.0,
            beta: 0.0,
            wrot: Vec3::ZERO,
            delcon,
            mach: 0.0,
            xyz_ref: self.case.avl.header.xyz_ref,
            cdref: 0.0,
        }
    }

    /// The strips' sections at a Reynolds number of `re` for a chord of 1.
    fn sections(&self, re: f64, delcon: &[f64]) -> Vec<Option<StripSection>> {
        let re: Vec<f64> = self.mesh.strips.iter().map(|s| re * s.chord).collect();
        let model = (&self.case.avl, &self.mesh);
        polars_of_strips(model, (&self.polars, &[]), &re, (0.0, delcon))
            .unwrap()
            .sections
    }

    fn lift(&self, d: &Decambered) -> f64 {
        let (mut lift, mut total) = (0.0, 0.0);
        for (s, cl) in self.mesh.strips.iter().zip(&d.cl) {
            lift += cl * s.chord * s.width;
            total += s.chord * s.width;
        }
        lift / total
    }
}

fn radians(degrees: impl IntoIterator<Item = i32>) -> Vec<f64> {
    let degrees = degrees.into_iter().map(f64::from);
    degrees.map(f64::to_radians).collect()
}

/// What `both` must have beside `one`, the sweep without the second way where
/// there is one: the angles (degrees) it has more.
fn more(
    g: &Glider,
    one: Option<&StallSweep>,
    both: &StallSweep,
    of: &dyn Fn(usize) -> Vec<Option<StripSection>>,
) -> Vec<i32> {
    let mut filled = Vec::new();
    let solved = |p: &StallPoint| p.solution.is_ok();
    for (k, b) in both.points.iter().enumerate() {
        let degrees = (b.alpha.to_degrees()).round() as i32;
        let back = (b.from).is_some_and(|from| from > b.alpha);
        if let Some(a) = one.map(|one| &one.points[k]) {
            if solved(a) || !solved(b) {
                // Bit for bit, or the same error.
                assert_eq!(a, b, "{degrees} deg");
                continue;
            }
            assert!(back, "{degrees} deg");
        }
        let Ok(d) = &b.solution else {
            // None from the angle above it either.
            continue;
        };
        let sections = of(k);
        let left = residuals(&d.cl, &d.delta, &sections).unwrap();
        let worst = left.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        assert!(worst <= 1e-10, "{degrees} deg: {worst}");
        if !back {
            continue;
        }
        filled.push(degrees);
        // From the angle right above, and off the branch of those below.
        let above = &both.points[k + 1];
        assert!(solved(above) && b.from == Some(above.alpha) && !b.on_branch);
        let lift = g.lift(d);
        assert!((b.cl.unwrap() - lift).abs() <= 1e-14, "{degrees} deg");
        let past = (sections.iter().zip(&d.cl).zip(&d.delta)).filter(|((s, cl), delta)| {
            let of = |s: &StripSection| {
                s.sees(**cl, **delta).to_degrees() > volar_aero::decamber::stall_alpha(&s.polar)
            };
            s.as_ref().is_some_and(of)
        });
        let past = past.count();
        let want = (past > 0).then(|| {
            branch_warning(b.alpha, past, d.cl.len(), b.from).replace(
                "continues the branch from",
                "comes back along the branch from",
            )
        });
        assert_eq!(b.warning, want, "{degrees} deg");
    }
    // The largest lift and the start of stall count them too.
    let lifts = || both.points.iter().filter_map(|p| Some((p.cl?, p.alpha)));
    let most = lifts().fold((f64::NEG_INFINITY, 0.0), |m, p| match p.0 > m.0 {
        true => p,
        false => m,
    });
    assert_eq!(both.clmax, Some(most));
    let stalled = both.points.iter().find(|p| p.warning.is_some());
    assert_eq!(both.onset.map(|o| o.0), stalled.map(|p| p.alpha));
    filled
}

#[test]
fn a_gap_is_filled_from_above() {
    let g = glider();
    // The flap, the Reynolds number of a chord of 1, and the angles from -1 to
    // 12 deg that only the way back finds.
    let cases: [(f64, f64, &[i32]); 4] = [
        (0.0, 6e5, &[]),
        (5.0, 6e5, &[]),
        (5.0, 2e5, &[2]),
        (10.0, 6e5, &[2, 7, 8]),
    ];
    for (flap, re, want) in cases {
        let base = g.with_flap(flap);
        let of = g.sections(re, &base.delcon);
        let alphas = radians(-1..=12);
        let m = (&g.prep, &g.mesh, &g.camber);
        let sweep = |follow| stall_sweep(m.0, m.1, m.2, &base, &alphas, &of, opts(follow));
        let one = |follow| {
            let opts = opts(follow);
            stall_sweep_while(m.0, m.1, m.2, &base, &alphas, &of, opts, |_| true)
        };
        let filled = more(&g, Some(&one(true)), &sweep(true), &|_| of.clone());
        assert_eq!(filled, want, "flap {flap}, {re}");
        assert_eq!(one(false), sweep(false), "flap {flap}, {re}");
    }
}

#[test]
fn and_where_each_state_has_its_own_speed_or_trim() {
    let g = glider();
    let m = (&g.prep, &g.mesh, &g.camber);
    let base = g.with_flap(10.0);
    let elevator = g.control("elevator");
    let moment = |_: &OperatingPoint, d: &Decambered, _: &[Option<StripSection>]| {
        let strips = g.mesh.strips.iter().zip(&d.cl);
        let about = |s: &volar_geom::mesh::Strip| s.le[0] + 0.25 * s.chord - 0.6;
        strips
            .map(|(s, cl)| -cl * s.chord * s.width * about(s))
            .sum::<f64>()
            / 8.0
    };
    let held = HeldMoment {
        control: elevator,
        moment: &moment,
        table: None,
    };
    let sections = |v: f64| Ok(g.sections(6e5 * v, &base.delcon));
    let speed = |_: &OperatingPoint, d: &Decambered, _: &[Option<StripSection>]| {
        let cl = g.lift(d);
        (cl > 0.01).then(|| 1.0 / cl.sqrt())
    };
    let own = OwnSpeed {
        sections: &sections,
        speed: &speed,
    };
    let alphas = radians(0..=6);
    let plain = g.sections(6e5, &base.delcon);
    // No moment is left at any state's own deflection, which changes by less
    // than 3 deg from angle to angle, those from above too.
    let holds = |answer: &HeldSweep, of: &dyn Fn(usize) -> Vec<Option<StripSection>>| {
        let degrees = answer.deflections.iter().map(|d| d.unwrap());
        let degrees: Vec<f64> = degrees.collect();
        assert!(
            degrees
                .windows(2)
                .all(|w| (-3.0..-0.5).contains(&(w[1] - w[0]))),
            "{degrees:?}"
        );
        for (k, p) in answer.sweep.points.iter().enumerate() {
            let d = p.solution.as_ref().unwrap();
            assert!(moment(&base, d, &[]).abs() <= 1e-9, "{k}");
            // The state is the one of that deflection: its lattice's lift and
            // the strips' decambering give the strips' lift.
            let mut at = OperatingPoint {
                alpha: p.alpha,
                ..base.clone()
            };
            at.delcon[elevator] = degrees[k];
            let cl0 = m.0.strip_cl0(m.1, &at, &vec![0.0; g.mesh.n_designs]);
            let s =
                m.2.matrix(m.1, volar_aero::vinfab(at.alpha, 0.0).v, at.wrot);
            for (i, row) in s.iter().enumerate() {
                let cl: f64 = cl0[i] + row.iter().zip(&d.delta).map(|(s, d)| s * d).sum::<f64>();
                assert!(
                    (cl - d.cl[i]).abs() <= 1e-10,
                    "{k}, strip {i}: {cl} {}",
                    d.cl[i]
                );
            }
            assert!(of(k).len() == d.cl.len());
        }
    };
    let t = 1e-7;
    let trimmed = stall_sweep_held(m.0, m.1, m.2, &base, &alphas, &plain, opts(true), &held, t);
    let fills = more(&g, None, &trimmed.sweep, &|_| plain.clone());
    assert_eq!(fills, [0, 1, 2]);
    holds(&trimmed, &|_| plain.clone());
    for held in [None, Some(&held)] {
        let (answer, speeds) =
            stall_sweep_flown(m.0, m.1, m.2, &base, &alphas, opts(true), held, &own, t);
        let fills = more(&g, None, &answer.sweep, &|k| answer.sections[k].clone());
        let wanted: &[i32] = if held.is_some() { &[0, 1, 2] } else { &[2] };
        assert_eq!(fills, wanted);
        // Each at its own speed, and with the sections of that one.
        for (k, p) in answer.sweep.points.iter().enumerate() {
            let Ok(d) = &p.solution else {
                assert!(speeds[k].is_none() && answer.sections[k].is_empty(), "{k}");
                continue;
            };
            let read = speeds[k].unwrap();
            let flies = speed(&base, d, &[]).unwrap();
            assert!((flies - read).abs() <= 1e-10 * read, "{k}: {flies} {read}");
            assert_eq!(answer.sections[k], sections(read).unwrap(), "{k}");
        }
        match held {
            Some(_) => holds(&answer, &|k| answer.sections[k].clone()),
            None => assert!(answer.deflections.iter().all(Option::is_none)),
        }
    }
}

#[test]
fn a_single_state_is_the_sweep_s() {
    let g = glider();
    let m = (&g.prep, &g.mesh, &g.camber);
    let mut back = 0;
    for (flap, re) in [(10.0, 6e5), (12.0, 2e5)] {
        let base = g.with_flap(flap);
        let of = g.sections(re, &base.delcon);
        for degrees in 2..=9 {
            let alphas = radians(0..=degrees + 3);
            let sweep = stall_sweep(m.0, m.1, m.2, &base, &alphas, &of, opts(true));
            let wanted = &sweep.points[usize::try_from(degrees).unwrap()];
            let point = OperatingPoint {
                alpha: wanted.alpha,
                ..base.clone()
            };
            let what = format!("flap {flap}, {degrees} deg");
            match (raised_to(m.0, (m.1, m.2), &of, &point), &wanted.solution) {
                (Ok((found, warning)), Ok(d)) => {
                    assert_eq!(&found, d, "{what}");
                    let (own, all) = (warning.unwrap(), wanted.warning.as_ref().unwrap());
                    let rest = own.strip_prefix(all.as_str());
                    let rest = rest.unwrap_or_else(|| panic!("{what}: {own}"));
                    let way = "; on the way from 0 there is no solution at ";
                    assert!(rest.is_empty() || rest.starts_with(way), "{what}: {own}");
                    back += usize::from(own.contains("comes back along the branch from"));
                }
                (Err(e), Err(own)) => {
                    let words = format!("alpha {degrees}.000 deg");
                    assert!(e.contains(&words), "{what}: {e} {own}");
                }
                (got, want) => panic!("{what}: {got:?} {want:?}"),
            }
        }
    }
    // 2, 7 and 8 deg, and 5 and 6.
    assert_eq!(back, 5);
}
