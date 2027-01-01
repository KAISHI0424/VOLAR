//! T1245: `sweep::sweep_file_csv` solves a sweep file's run-case points:
//! each row equal to `solve_grid` of the same points bit for bit (sub over
//! alpha and elevator; testdes over a design variable, one solve per
//! design set), the `[output]` columns in file order (derivatives
//! included), a failed state's error, and an unknown column refused.

mod common;

use common::load_case;
use volar_aero::exec::{AxisOptions, CaseValues, operating_point, references};
use volar_aero::sweep::{
    DERIVATIVES, OUTPUTS, SweepFileError, row_with_derivatives, solve_grid, sweep_file_csv,
};
use volar_io::sweep::parse_sweep;

fn base_of(name: &str) -> (volar_io::case::Case, volar_geom::mesh::Mesh, CaseValues) {
    let (case, mesh) = load_case(name);
    let n = case.avl.control_names().len();
    let p = operating_point(&case.run, &case.avl.header, n, 0, AxisOptions::default()).unwrap();
    let dtr = std::f64::consts::PI / 180.0;
    let v = CaseValues {
        alpha: p.alpha / dtr,
        beta: p.beta / dtr,
        pb2v: 0.0,
        qc2v: 0.0,
        rb2v: 0.0,
        controls: p.delcon.clone(),
        mach: p.mach,
        xyz_ref: p.xyz_ref,
        cdo: p.cdref,
    };
    (case, mesh, v)
}

#[test]
fn rows_equal_solve_grid() {
    let (case, mesh, base) = base_of("sub");
    let controls = case.avl.control_names();
    let elevator = controls[controls.len() - 1];
    let f = parse_sweep(&format!(
        "[sweep]\nmodel='sub.avl'\n[[parameter]]\npath='alpha'\nvalues=[-2, 3]\n\
         [[parameter]]\npath='{elevator}'\nvalues=[-4, 0, 4]\n\
         [[parameter]]\npath='Mach'\nvalues=[0, 1]\n\
         [output]\ncolumns=['Cm', 'CLa', 'CL']\n"
    ))
    .unwrap();
    let axes = AxisOptions::default();
    let text = sweep_file_csv(&f, &case.avl, &mesh, &base, &[], axes, false).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], format!("alpha,{elevator},Mach,Cm,CLa,CL,error"));
    assert_eq!(lines.len(), 1 + 12);
    let dtr = std::f64::consts::PI / 180.0;
    let mut k = 1;
    let mut failed = 0;
    for a in [-2.0, 3.0] {
        for e in [-4.0, 0.0, 4.0] {
            for m in [0.0, 1.0] {
                let mut v = base.clone();
                v.alpha = a;
                *v.controls.last_mut().unwrap() = e;
                v.mach = m;
                let p = v.point(&case.avl.header, axes);
                assert_eq!(p.alpha, a * dtr);
                let (r, _) = solve_grid(&case.avl, &mesh, std::slice::from_ref(&p), &[], false);
                let row = row_with_derivatives(&p, &r[0], references(&case.avl.header), axes);
                let want = match &row.result {
                    Ok(o) => {
                        let d = row.derivatives.unwrap();
                        let cm = OUTPUTS.iter().position(|c| *c == "Cm").unwrap();
                        let cl = OUTPUTS.iter().position(|c| *c == "CL").unwrap();
                        let cla = DERIVATIVES.iter().position(|c| *c == "CLa").unwrap();
                        format!("{a},{e},{m},{},{},{},", o[cm], d[cla], o[cl])
                    }
                    Err(msg) => {
                        failed += 1;
                        format!("{a},{e},{m},,,,{msg}")
                    }
                };
                assert_eq!(lines[k], want, "row {k}");
                k += 1;
            }
        }
    }
    // Mach 1 has no Prandtl-Glauert factor: those six states fail.
    assert_eq!(failed, 6);
}

#[test]
fn designs_are_solved_per_set() {
    let (case, mesh, base) = base_of("testdes");
    let designs = case.avl.design_names();
    let f = parse_sweep(&format!(
        "[sweep]\nmodel='testdes.avl'\nsampling='zip'\n\
         [[parameter]]\npath='{}'\nvalues=[0, 2, 0, 2]\n\
         [[parameter]]\npath='alpha'\nvalues=[1, 1, 3, 3]\n",
        designs[0]
    ))
    .unwrap();
    let axes = AxisOptions::default();
    let bd = vec![0.0; designs.len()];
    let text = sweep_file_csv(&f, &case.avl, &mesh, &base, &bd, axes, true).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[0],
        format!("{},alpha,{},error", designs[0], OUTPUTS.join(","))
    );
    for (k, (d, a)) in [(0.0, 1.0), (2.0, 1.0), (0.0, 3.0), (2.0, 3.0)]
        .into_iter()
        .enumerate()
    {
        let mut v = base.clone();
        v.alpha = a;
        let p = v.point(&case.avl.header, axes);
        let mut dd = bd.clone();
        dd[0] = d;
        let (r, _) = solve_grid(&case.avl, &mesh, std::slice::from_ref(&p), &dd, true);
        let row = volar_aero::sweep::row(&p, &r[0]);
        let o = row.result.unwrap();
        let cells: Vec<String> = o.iter().map(f64::to_string).collect();
        assert_eq!(
            lines[k + 1],
            format!("{d},{a},{},", cells.join(",")),
            "row {k}"
        );
    }
    assert_ne!(lines[1].split(',').nth(2), lines[2].split(',').nth(2));
}

#[test]
fn unknown_column_and_name() {
    let (case, mesh, base) = base_of("sub");
    let axes = AxisOptions::default();
    let f = parse_sweep(
        "[sweep]\nmodel='m'\n[[parameter]]\npath='alpha'\nvalues=[1]\n\
         [output]\ncolumns=['CL', 'Lift']\n",
    )
    .unwrap();
    let e = sweep_file_csv(&f, &case.avl, &mesh, &base, &[], axes, false).unwrap_err();
    assert_eq!(
        e,
        SweepFileError::Column {
            name: "Lift".into(),
            line: 7
        }
    );
    // T1755: the message names every column the CLI accepts.
    assert_eq!(
        e.to_string(),
        "line 7: [output] column `Lift` is none of CL, CD, CY, Cl, Cm, Cn, CLff, CDff, CYff, e, \
         CLa, CYb, Clp, Cmq, Cnr, Cma, Cl_std, Cl_stab, Cn_std, Cn_stab, past_mcr, CL_mesh_error, CDind_mesh_error, stall_margin, stalled_strips, made_up_strips, CLb, CLp, CLq, CLr, CYa, CYp, CYq, CYr, CDa, CDb, CDp, CDq, CDr, Cla, Clb, Clq, Clr, Cmb, Cmp, Cmr, Cna, Cnb, Cnp, Cnq, neutral_point, static_margin, maneuver_point, maneuver_margin, downwash(SURFACE), shear(SURFACE), bending(SURFACE), CLa(SURFACE) to Cnr(SURFACE), CLd(CONTROL) to Cnd(CONTROL), per_g(CONTROL), margin(CX_u) to margin(Cn_r) and the mode columns short_period.re, short_period.im, \
         short_period.zeta, short_period.wn, short_period.cond, phugoid.re, phugoid.im, \
         phugoid.zeta, phugoid.wn, phugoid.cond, dutch_roll.re, dutch_roll.im, dutch_roll.zeta, \
         dutch_roll.wn, dutch_roll.cond, roll.re, roll.im, roll.zeta, roll.wn, roll.cond, \
         spiral.re, spiral.im, spiral.zeta, spiral.wn, spiral.cond, roll_spiral.re, roll_spiral.im, roll_spiral.zeta, roll_spiral.wn, roll_spiral.cond, n_alpha, cap, sp_level, \
         dutch_roll.phi_beta, dutch_roll.omega2_phi_beta, dutch_roll_level, \
         phugoid_level, roll_level, spiral_level, roll_spiral_level"
    );
    let g = parse_sweep("[sweep]\nmodel='m'\n[[parameter]]\npath='flapz'\nvalues=[1]\n").unwrap();
    let e = sweep_file_csv(&g, &case.avl, &mesh, &base, &[], axes, false).unwrap_err();
    assert_eq!(
        e.to_string(),
        "line 3: `flapz` is not a run-case variable, control or design variable"
    );
}

/// T2930: an unknown column's refusal ends in the column meant: AVL's own
/// label for it, another case or a letter or two off; none when two are as
/// near.
#[test]
fn an_unknown_column_names_the_one_meant() {
    use volar_aero::sweep::{DERIVATIVES, OUTPUTS, PRINTED_MOMENTS};
    let refused = |name: &str| {
        SweepFileError::Column {
            name: name.into(),
            line: 7,
        }
        .to_string()
    };
    for (name, meant) in [
        ("CLtot", "CL"),
        ("CDtot", "CD"),
        ("CYtot", "CY"),
        ("Cmtot", "Cm"),
        ("Cltot", "Cl_std"),
        ("Cntot", "Cn_std"),
        ("Cl'tot", "Cl_stab"),
        ("Cn'tot", "Cn_stab"),
    ] {
        assert!(refused(name).ends_with(&format!("roll_spiral_level; did you mean `{meant}`?")));
        let known = [&OUTPUTS[..], &DERIVATIVES, &PRINTED_MOMENTS].concat();
        assert!(known.contains(&meant), "{meant}");
    }
    for (name, meant) in [
        ("cd", "CD"),
        ("clfff", "CLff"),
        ("Cl_satb", "Cl_stab"),
        ("spiral.zta", "spiral.zeta"),
        ("dutchroll.wn", "dutch_roll.wn"),
        ("past_mrc", "past_mcr"),
        ("n_alhpa", "n_alpha"),
    ] {
        let e = refused(name);
        assert!(e.ends_with(&format!("; did you mean `{meant}`?")), "{e}");
    }
    // `cl` is the lift or the roll moment; the others are near to nothing.
    for name in ["cl", "CLF", "Cl_stb", "cltot", "Lift", "", "alpha", "drag"] {
        let e = refused(name);
        assert!(e.ends_with(", roll_spiral_level"), "{name}: {e}");
    }
}
