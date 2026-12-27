//! T1001: full-factorial sweep grids. The count is the product of the
//! value-list lengths; on a 2x3x2 grid (alpha, a control by name, R) the
//! order has the first axis slowest; an unknown control name gives the
//! exact error; a property test checks each state differs from the base
//! only in the swept variables, and the grid solves on plane.

mod common;

use common::load_case;
use proptest::prelude::*;
use volar_aero::sweep::{GridError, SweepAxis, SweepVariable, grid, grid_designs};
use volar_aero::{OperatingPoint, Prepared};
use volar_geom::Vec3;

fn base() -> OperatingPoint {
    OperatingPoint {
        alpha: 0.01,
        beta: -0.02,
        wrot: Vec3::new(0.001, 0.002, 0.003),
        delcon: vec![1.0, 2.0, 3.0],
        mach: 0.1,
        xyz_ref: [0.1, 0.0, 0.2],
        cdref: 0.01,
    }
}

const NAMES: [&str; 3] = ["aileron", "elevator", "rudder"];

#[test]
fn order_and_count() {
    let axes = [
        SweepAxis {
            variable: SweepVariable::Alpha,
            values: vec![0.1, 0.2],
        },
        SweepAxis {
            variable: SweepVariable::Control("elevator".into()),
            values: vec![-5.0, 0.0, 5.0],
        },
        SweepAxis {
            variable: SweepVariable::R,
            values: vec![0.0, 0.05],
        },
    ];
    let g = grid(&base(), &axes, &NAMES).unwrap();
    assert_eq!(g.len(), 12);
    let key: Vec<(f64, f64, f64)> = g.iter().map(|p| (p.alpha, p.delcon[1], p.wrot.z)).collect();
    let mut want = Vec::new();
    for a in [0.1, 0.2] {
        for e in [-5.0, 0.0, 5.0] {
            for r in [0.0, 0.05] {
                want.push((a, e, r));
            }
        }
    }
    assert_eq!(key, want);
    for p in &g {
        assert_eq!((p.beta, p.wrot.x, p.wrot.y), (-0.02, 0.001, 0.002));
        assert_eq!((p.delcon[0], p.delcon[2]), (1.0, 3.0));
        assert_eq!((p.mach, p.xyz_ref, p.cdref), (0.1, [0.1, 0.0, 0.2], 0.01));
    }
    // No axes: the base alone; an empty list: no state.
    assert_eq!(grid(&base(), &[], &NAMES).unwrap(), vec![base()]);
    let empty = [SweepAxis {
        variable: SweepVariable::Beta,
        values: vec![],
    }];
    assert!(grid(&base(), &empty, &NAMES).unwrap().is_empty());
}

#[test]
fn unknown_control() {
    let axes = [SweepAxis {
        variable: SweepVariable::Control("flap".into()),
        values: vec![1.0],
    }];
    let e = grid(&base(), &axes, &NAMES).unwrap_err();
    assert_eq!(e, GridError::UnknownControl("flap".into()));
    assert_eq!(e.to_string(), "no control is named \"flap\"");
}

/// T3379: design variables among the axes set each state's own changes, and
/// nothing of its operating point.
#[test]
fn design_variables() {
    let axis = |variable, values: &[f64]| SweepAxis {
        variable,
        values: values.to_vec(),
    };
    let twist = SweepVariable::Design("twist".into());
    let axes = [
        axis(twist.clone(), &[-1.0, 4.0]),
        axis(SweepVariable::Control("rudder".into()), &[7.0, 8.0, 9.0]),
    ];
    let designs = ["camber", "twist"];
    let deldes = [0.5, 0.25];
    let base = base();
    let got = grid_designs((&base, &deldes), &axes, &NAMES, &designs).unwrap();
    assert_eq!(got.len(), 6);
    for (k, (p, g)) in got.iter().enumerate() {
        let mut want = base.clone();
        want.delcon[2] = [7.0, 8.0, 9.0][k % 3];
        assert_eq!(*p, want);
        assert_eq!(*g, [0.5, [-1.0, 4.0][k / 3]]);
    }
    // Without such an axis the changes are the base's, and the states `grid`'s.
    let plain = grid_designs((&base, &deldes), &axes[1..], &NAMES, &designs).unwrap();
    assert!(plain.iter().all(|(_, g)| *g == deldes));
    let points: Vec<_> = plain.into_iter().map(|(p, _)| p).collect();
    assert_eq!(points, grid(&base, &axes[1..], &NAMES).unwrap());
    // A name that is not there, one without a value, and `grid` itself.
    let unknown = Err(GridError::UnknownDesign("twist".into()));
    let refused = |deldes: &[f64], designs: &[&str]| {
        grid_designs((&base, deldes), &axes, &NAMES, designs).map(|_| ())
    };
    assert_eq!(refused(&deldes, &["camber", "Twist"]), unknown);
    assert_eq!(refused(&deldes[..1], &designs), unknown);
    let e = grid(&base, &axes, &NAMES).unwrap_err();
    assert_eq!(e.to_string(), "no design variable is named \"twist\"");
}

#[test]
fn a_grid_solves() {
    let (case, mesh) = load_case("plane");
    let h = &case.avl.header;
    let names = case.avl.control_names();
    let base = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::new(0.0, 0.0, 0.0),
        delcon: vec![0.0; mesh.n_controls],
        mach: h.mach,
        xyz_ref: h.xyz_ref,
        cdref: h.cdp_used(),
    };
    let axes = [
        SweepAxis {
            variable: SweepVariable::Alpha,
            values: vec![0.0, 0.05, 0.1],
        },
        SweepAxis {
            variable: SweepVariable::Control(names[1].to_string()),
            values: vec![-2.0, 2.0],
        },
    ];
    let g = grid(&base, &axes, &names).unwrap();
    let prep = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
    let sols = prep.solve_batch(&case.avl, &mesh, &g, &[]);
    assert!(sols.iter().all(Result::is_ok));
    let cl = |k: usize| sols[k].as_ref().unwrap().totals.loads.cl;
    // CL grows with alpha at each elevator setting.
    assert!(cl(0) < cl(2) && cl(2) < cl(4));
    assert!(cl(1) < cl(3) && cl(3) < cl(5));
}

fn variable() -> impl Strategy<Value = SweepVariable> {
    prop_oneof![
        Just(SweepVariable::Alpha),
        Just(SweepVariable::Beta),
        Just(SweepVariable::P),
        Just(SweepVariable::Q),
        Just(SweepVariable::R),
        (0usize..3).prop_map(|k| SweepVariable::Control(NAMES[k].to_string())),
    ]
}

proptest! {
    #[test]
    fn only_swept_variables_change(
        axes in proptest::collection::vec(
            (variable(), proptest::collection::vec(-1.0..1.0f64, 0..4)),
            0..4,
        ),
    ) {
        let axes: Vec<SweepAxis> = axes
            .into_iter()
            .map(|(variable, values)| SweepAxis { variable, values })
            .collect();
        let g = grid(&base(), &axes, &NAMES).unwrap();
        let count: usize = axes.iter().map(|a| a.values.len()).product();
        prop_assert_eq!(g.len(), count);
        let swept = |v: &SweepVariable| axes.iter().any(|a| &a.variable == v);
        let b = base();
        for p in &g {
            if !swept(&SweepVariable::Alpha) { prop_assert_eq!(p.alpha, b.alpha); }
            if !swept(&SweepVariable::Beta) { prop_assert_eq!(p.beta, b.beta); }
            if !swept(&SweepVariable::P) { prop_assert_eq!(p.wrot.x, b.wrot.x); }
            if !swept(&SweepVariable::Q) { prop_assert_eq!(p.wrot.y, b.wrot.y); }
            if !swept(&SweepVariable::R) { prop_assert_eq!(p.wrot.z, b.wrot.z); }
            for (k, name) in NAMES.iter().enumerate() {
                if !swept(&SweepVariable::Control((*name).to_string())) {
                    prop_assert_eq!(p.delcon[k], b.delcon[k]);
                }
            }
            prop_assert_eq!((p.mach, p.xyz_ref, p.cdref), (b.mach, b.xyz_ref, b.cdref));
        }
    }
}
