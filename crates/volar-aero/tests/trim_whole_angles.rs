//! T3235: trims with the normals turned by the whole deflections
//! (`volar_aero::whole_angles::trim_whole_angles`) against AVL's own trims.
//! docs/trim.md's third table is how far apart the deflections are.

mod common;

use common::load_case;
use volar_aero::whole_angles::{WHOLE_ANGLE_TRIM_TOL, solve_whole_angles, trim_whole_angles};
use volar_aero::{
    AxisOptions, ForceOptions, OperatingPoint, TRIM_ITERATIONS, TrimError, TrimLimit, Trimmed,
    constraint_residuals, exec, references,
};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::case::Case;
use volar_io::run::tables::Constraint::{
    self, Alpha, Beta, Cl, PitchMoment as Cm, RollMoment as Cll, RollRate, YawMoment as Cn,
};

struct Trim {
    case: Case,
    mesh: Mesh,
    icon: Vec<usize>,
    conval: Vec<f64>,
}

impl Trim {
    /// `sample` with each variable (the five of flight, then the controls) on
    /// its own constraint at 0, but for `set`: the variable's or control's
    /// name, its constraint and the value.
    fn new(sample: &str, set: &[(&str, Constraint, f64)]) -> Self {
        Self::of(load_case(sample), set)
    }

    fn of((case, mesh): (Case, Mesh), set: &[(&str, Constraint, f64)]) -> Self {
        let names = case.avl.control_names();
        let n = names.len();
        // The controls' own constraints follow the ten fixed ones.
        let mut icon: Vec<usize> = (1..=5).chain((0..n).map(|k| 11 + k)).collect();
        let mut conval = vec![0.0; 10 + n];
        for &(name, c, value) in set {
            let of = match name {
                "alpha" => 0,
                "beta" => 1,
                "roll rate" => 2,
                name => 5 + names.iter().position(|c| *c == name).unwrap(),
            };
            icon[of] = c.index();
            conval[c.index() - 1] = value;
        }
        Self {
            case,
            mesh,
            icon,
            conval,
        }
    }

    /// The same with control `name` held at `degrees`.
    fn holding(mut self, name: &str, degrees: f64) -> Self {
        let names = self.case.avl.control_names();
        self.conval[10 + names.iter().position(|c| *c == name).unwrap()] = degrees;
        self
    }

    fn start(&self) -> OperatingPoint {
        let h = &self.case.avl.header;
        OperatingPoint {
            alpha: 0.0,
            beta: 0.0,
            wrot: Vec3::ZERO,
            delcon: vec![0.0; self.mesh.n_controls],
            mach: h.mach,
            xyz_ref: h.xyz_ref,
            cdref: h.cdp_used(),
        }
    }

    fn avl(&self) -> Trimmed {
        let start = self.start();
        let none = vec![0.0; self.mesh.n_designs];
        exec(
            &self.case.avl,
            &self.mesh,
            &self.icon,
            &self.conval,
            &start,
            &none,
            TRIM_ITERATIONS,
            AxisOptions::default(),
            start.xyz_ref,
        )
        .unwrap()
    }

    fn whole(&self, start: &OperatingPoint) -> Result<Trimmed, TrimError> {
        trim_whole_angles(
            &self.case.avl,
            &self.mesh,
            &self.icon,
            &self.conval,
            start,
            &vec![0.0; self.mesh.n_designs],
            AxisOptions::default(),
            ForceOptions::default(),
        )
    }

    /// The largest constraint residual at `p` of a solve with the normals
    /// turned.
    fn left(&self, p: &OperatingPoint) -> f64 {
        let none = vec![0.0; self.mesh.n_designs];
        let (file, forces) = (&self.case.avl, ForceOptions::default());
        let s = solve_whole_angles(file, &self.mesh, p, &none, forces).unwrap();
        let left = constraint_residuals(
            &self.icon,
            &self.conval,
            p,
            &s.totals.loads,
            &references(&file.header),
            AxisOptions::default(),
        );
        left.unwrap().iter().fold(0.0, |m, r| m.max(r.abs()))
    }
}

/// `CL` by alpha, `Cm` 0 by the elevator.
fn level(cl: f64) -> Vec<(&'static str, Constraint, f64)> {
    vec![("alpha", Cl, cl), ("elevator", Cm, 0.0)]
}

/// [`level`] at `beta` degrees, no rolling or yawing moment.
fn slip(cl: f64, beta: f64) -> Vec<(&'static str, Constraint, f64)> {
    let mut set = level(cl);
    set.extend([
        ("beta", Beta, beta),
        ("aileron", Cll, 0.0),
        ("rudder", Cn, 0.0),
    ]);
    set
}

/// [`level`] in a steady roll at `pb/2V`.
fn roll(cl: f64, rate: f64) -> Vec<(&'static str, Constraint, f64)> {
    let mut set = level(cl);
    set.extend([("roll rate", RollRate, rate), ("aileron", Cll, 0.0)]);
    set
}

/// The trims of the page: a sample, what is trimmed in words, its
/// constraints.
fn trims() -> Vec<(&'static str, &'static str, Trim)> {
    vec![
        ("plane", "`CL` 1", Trim::new("plane", &level(1.0))),
        (
            "plane",
            "`CL` 0.6, beta 5",
            Trim::new("plane", &slip(0.6, 5.0)),
        ),
        (
            "plane",
            "`CL` 0.6, `pb/2V` 0.05",
            Trim::new("plane", &roll(0.6, 0.05)),
        ),
        ("supra", "`CL` 1", Trim::new("supra", &level(1.0))),
        (
            "supra",
            "`CL` 0.6, `pb/2V` 0.05",
            Trim::new("supra", &roll(0.6, 0.05)),
        ),
        ("b737", "`CL` 1", Trim::new("b737", &level(1.0))),
        (
            "b737",
            "`CL` 1, flap 10",
            Trim::new("b737", &level(1.0)).holding("flap", 10.0),
        ),
        (
            "b737",
            "`CL` 0.6, beta 5",
            Trim::new("b737", &slip(0.6, 5.0)),
        ),
        (
            "b737",
            "`CL` 0.6, `pb/2V` 0.05",
            Trim::new("b737", &roll(0.6, 0.05)),
        ),
    ]
}

/// docs/trim.md's third table: alpha and the controls that trim, AVL's and
/// with the normals turned. Every constraint of it is met with the normals
/// turned; at AVL's own state it isn't.
#[test]
fn the_page_has_the_table_of_whole_angle_trims() {
    let mut table = String::new();
    let (mut fewest, mut most) = (99, 0);
    for (sample, words, t) in trims() {
        let what = format!("{sample} {words}");
        let avl = t.avl();
        let whole = t.whole(&avl.point).unwrap();
        assert!(t.left(&whole.point) < WHOLE_ANGLE_TRIM_TOL, "{what}");
        assert!(t.left(&avl.point) > 5e-5, "{what}");
        let n = whole.steps.len();
        (fewest, most) = (fewest.min(n), most.max(n));
        // The solution is the one of the state.
        let none = vec![0.0; t.mesh.n_designs];
        let (file, forces) = (&t.case.avl, ForceOptions::default());
        let again = solve_whole_angles(file, &t.mesh, &whole.point, &none, forces);
        assert_eq!(whole.solution, again.unwrap(), "{what}");
        let mut row = |name: &str, a: f64, w: f64| {
            table += &format!(
                "| {sample} | {words} | {name} | {a:.3} | {w:.3} | {:.3} |\n",
                (a - w).abs()
            );
        };
        let (a, w) = (&avl.point, &whole.point);
        row("alpha", a.alpha.to_degrees(), w.alpha.to_degrees());
        for (n, control) in t.case.avl.control_names().iter().enumerate() {
            if t.icon[5 + n] == 11 + n {
                // Held where the run case says.
                assert_eq!(w.delcon[n], t.conval[10 + n], "{what} {control}");
            } else {
                row(control, a.delcon[n], w.delcon[n]);
            }
        }
    }
    let page = volar_testdata::doc_text("docs/trim.md");
    assert!(page.contains(&table), "docs/trim.md should have:\n{table}");
    let steps = format!("({fewest} to {most} steps on these samples");
    assert!(page.contains(&steps), "docs/trim.md should have: {steps}");
}

/// The state found doesn't depend on the start, and a sideslip to the other
/// side has the other lateral deflections.
#[test]
fn any_start_and_either_side() {
    let t = Trim::new("plane", &slip(0.6, 5.0));
    let near = t.whole(&t.avl().point).unwrap().point;
    let far = t.whole(&t.start()).unwrap().point;
    let other = Trim::new("plane", &slip(0.6, -5.0));
    let other = other.whole(&other.start()).unwrap().point;
    assert!((near.alpha - far.alpha).abs() < 1e-9);
    assert!((near.alpha - other.alpha).abs() < 1e-9);
    let names = t.case.avl.control_names();
    for (n, name) in names.iter().enumerate() {
        let (near, far, other) = (near.delcon[n], far.delcon[n], other.delcon[n]);
        assert!(near.abs() > 0.1, "{name} {near}");
        assert!((near - far).abs() < 2e-8, "{name} {near} {far}");
        let side = if *name == "elevator" { 1.0 } else { -1.0 };
        assert!((near - side * other).abs() < 2e-8, "{name} {near} {other}");
    }
}

/// A wing and a rectangular tail that turns as a whole, its incidence
/// `ainc` degrees.
fn all_moving(ainc: f64) -> (Case, Mesh) {
    all_moving_by(ainc, 1.0)
}

/// [`all_moving`] with a tail that turns `gain` degrees per degree of its
/// control.
fn all_moving_by(ainc: f64, gain: f64) -> (Case, Mesh) {
    let control = &format!("CONTROL\nelevator {gain} 0.0 0. 1. 0. 1.0\n");
    let text = format!(
        "t\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0.0 0.0 0.0\n\
         SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\nANGLE\n2.0\n\
         SECTION\n0.0 0.0 0.0 1.2 0.0\nSECTION\n0.2 5.0 0.4 0.8 0.0\n\
         SURFACE\nTail\n6 1.0 8 1.0\nYDUPLICATE\n0.0\n\
         SECTION\n5.0 0.0 0.5 0.7 {ainc}\n{control}SECTION\n5.0 1.5 0.5 0.7 {ainc}\n{control}"
    );
    let dir = std::env::temp_dir().join(format!("volar-t3235-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.avl"), text).unwrap();
    let case = volar_io::case::load(&dir.join("t.avl")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &dir, false).unwrap();
    (case, mesh)
}

/// On a tail that turns as a whole the deflection found is the incidence
/// that trims the model, which AVL can solve without a control: `Cm` is 0
/// there and `CL` the target, by AVL's own solve. AVL's trim by the control
/// is off.
#[test]
fn an_all_moving_tail_trims_at_its_incidence() {
    let mut worst = 0.0_f64;
    for cl in [0.2, 0.6, 1.1] {
        let t = Trim::of(all_moving(0.0), &level(cl));
        let of = |trim: &Trimmed| {
            let degrees = trim.point.delcon[0];
            let fixed = Trim::of(all_moving(degrees), &[]);
            let mut p = trim.point.clone();
            p.delcon = vec![0.0];
            let ready = volar_aero::Prepared::new(
                &fixed.case.avl,
                &fixed.mesh,
                p.mach,
                p.xyz_ref,
                p.xyz_ref,
            );
            let totals = ready
                .unwrap()
                .solve(&fixed.case.avl, &fixed.mesh, &p, &[])
                .unwrap()
                .totals;
            (degrees, totals.loads.cl - cl, totals.loads.cm.y)
        };
        let (degrees, lift, moment) = of(&t.whole(&t.start()).unwrap());
        assert!(lift.abs() < 1e-10 && moment.abs() < 1e-10, "{cl}");
        let (avl, _, moment) = of(&t.avl());
        assert!((degrees - avl).abs() > 1e-4, "{cl}: {degrees} {avl}");
        worst = worst.max(moment.abs());
    }
    assert!(worst > 1e-3, "{worst}");
}

/// Without a constraint to solve for, the state is the run case's and the
/// solution [`solve_whole_angles`]'s.
#[test]
fn a_held_state_is_only_solved() {
    let t = Trim::new("plane", &[("alpha", Alpha, 3.0), ("beta", Beta, -2.0)])
        .holding("elevator", 7.0)
        .holding("aileron", -4.0);
    let got = t.whole(&t.start()).unwrap();
    let p = &got.point;
    assert_eq!(p.alpha, 3.0 * (std::f64::consts::PI / 180.0));
    assert_eq!(p.beta, -2.0 * (std::f64::consts::PI / 180.0));
    let want: Vec<f64> = t.conval[10..].to_vec();
    assert_eq!(p.delcon, want);
    assert_eq!(got.steps.len(), 1);
}

/// What can't be trimmed stops as `exec` does.
#[test]
fn what_cannot_be_trimmed_says_so() {
    let t = Trim::of(all_moving(0.0), &level(50.0));
    assert!(t.whole(&t.start()).is_err());
    let t = Trim::of(all_moving(0.0), &[("alpha", Cl, 50.0)]);
    let e = t.whole(&t.start()).unwrap_err();
    let TrimError::TooLarge { limit, .. } = &e else {
        panic!("{e:?}");
    };
    assert_eq!(*limit, TrimLimit::Alpha);
    // The elevator can hardly hold the roll of a sideslip: it would stand
    // upright. A control held past 90 degrees is only solved.
    let by_elevator = [
        ("alpha", Alpha, 4.0),
        ("beta", Beta, 5.0),
        ("elevator", Cll, 0.0),
    ];
    let t = Trim::new("plane", &by_elevator);
    let e = t.whole(&t.start()).unwrap_err();
    let TrimError::TooLarge { limit, value, .. } = &e else {
        panic!("{e:?}");
    };
    assert_eq!(*limit, TrimLimit::Control(1));
    // 30, 60 and 75 degrees, then half of the rest each time.
    assert!((value.abs() - (90.0 - 30.0 / 32.0)).abs() < 1e-9, "{value}");
    let says = " Cannot trim.  Control 2 too large.  d =";
    assert!(e.message().starts_with(says), "{}", e.message());
    let held = Trim::of(all_moving(0.0), &[]).holding("elevator", 100.0);
    assert_eq!(held.whole(&held.start()).unwrap().point.delcon, [100.0]);
    // Alpha and beta both on `Cm`: two equal rows.
    let twice = [("alpha", Cm, 0.0), ("beta", Cm, 0.0)];
    let t = Trim::of(all_moving(0.0), &twice);
    let e = t.whole(&t.start()).unwrap_err();
    assert!(matches!(e, TrimError::Singular { .. }), "{e:?}");
    // One control too many.
    let mut t = Trim::of(all_moving(0.0), &level(0.5));
    t.icon.push(12);
    let e = t.whole(&t.start()).unwrap_err();
    assert!(matches!(e, TrimError::Constraint(_)), "{e:?}");
    // A NaN target: the normals can't be turned by a NaN.
    let t = Trim::of(all_moving(0.0), &level(f64::NAN));
    let e = t.whole(&t.start()).unwrap_err();
    assert!(matches!(e, TrimError::Solve(_)), "{e:?}");
}

/// T3247: plane with its center of gravity 3 chords ahead needs its
/// elevator at 30 to 46 degrees, where AVL's straight-line columns are far
/// off (without the correction from the steps 18 steps, 32, and none
/// found in 40). The elevator found is where a scan at the target `CL` has
/// `Cm` change sign.
#[test]
fn large_deflections_in_few_steps() {
    for (cl, low, high) in [
        (0.6, -35.0, -25.0),
        (0.8, -45.0, -35.0),
        (1.0, -50.0, -45.0),
    ] {
        let mut t = Trim::new("plane", &level(cl));
        t.case.avl.header.xyz_ref[0] -= 3.0;
        let got = t.whole(&t.start()).unwrap();
        assert!(t.left(&got.point) < WHOLE_ANGLE_TRIM_TOL, "{cl}");
        assert!(got.steps.len() <= 8, "{cl}: {}", got.steps.len());
        let names = t.case.avl.control_names();
        let elevator = names.iter().position(|c| *c == "elevator").unwrap();
        let found = got.point.delcon[elevator];
        assert!(low < found && found < high, "{cl}: {found}");
        // `Cm` with the elevator held and alpha trimming `CL`.
        let cm = |degrees: f64| {
            let mut held = Trim::new("plane", &[("alpha", Cl, cl)]).holding("elevator", degrees);
            held.case.avl.header.xyz_ref[0] -= 3.0;
            let p = held.whole(&held.start()).unwrap();
            p.solution.totals.loads.cm.y
        };
        assert!(cm(low) > 0.0 && cm(high) < 0.0, "{cl}");
        assert!(cm(found).abs() < 1e-9, "{cl}: {}", cm(found));
    }
}

/// T3247: the farther ahead the center of gravity, the more elevator, up to
/// 73 degrees, from AVL's own trim (its elevator at -184 degrees by then) as
/// from no deflection. Without a limit on the steps some of these ended
/// whole turns away.
#[test]
fn a_far_center_of_gravity_takes_no_whole_turns() {
    let mut last = -45.0;
    for ahead in [3.5, 4.5, 5.0, 5.5, 6.0, 6.5, 7.0, 7.5] {
        let mut t = Trim::new("plane", &level(1.0));
        t.case.avl.header.xyz_ref[0] -= ahead;
        let from_avl = t.whole(&t.avl().point).unwrap().point;
        let from_zero = t.whole(&t.start()).unwrap().point;
        let names = t.case.avl.control_names();
        let elevator = names.iter().position(|c| *c == "elevator").unwrap();
        let (a, z) = (from_avl.delcon[elevator], from_zero.delcon[elevator]);
        assert!((a - z).abs() < 1e-6, "{ahead}: {a} {z}");
        assert!(-90.0 < a && a < last, "{ahead}: {a} after {last}");
        last = a;
    }
    assert!((last + 72.597).abs() < 1e-3, "{last}");
}

/// The limits are on how far a surface turns, not on the control's number: a
/// tail that turns half a degree per degree is at twice the deflection, past
/// 90 too, and one of 1000 degrees per degree at a thousandth.
#[test]
fn the_limits_are_on_the_turn_of_the_surface() {
    let tail = |gain: f64| {
        let mut t = Trim::of(all_moving_by(0.0, gain), &level(0.6));
        t.case.avl.header.xyz_ref[0] -= 5.0;
        t
    };
    let one = tail(1.0);
    let turn = one.whole(&one.start()).unwrap().point.delcon[0];
    assert!(turn.abs() > 1.0 && turn.abs() < 90.0, "{turn}");
    for gain in [0.01, 0.5, -2.0, 1000.0] {
        let t = tail(gain);
        let d = t.whole(&t.start()).unwrap().point.delcon[0];
        assert!((d * gain - turn).abs() < 1e-6, "{gain}: {d} {turn}");
    }
}
