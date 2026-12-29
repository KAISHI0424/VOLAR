//! T1051: mesh convergence on request (`volar_aero::convergence`). On the
//! elliptic wing of aspect ratio 8 of reference/theory/validation (at a
//! coarse 2 x 16 vortices per side here, so the 4x mesh stays small),
//! the first-order Richardson estimate from the 1x and 2x meshes brackets
//! the 4x mesh's CL and CDind: each lies within the estimated error of the
//! 2x value. (Recorded 2026-12-20: CL 0.333198, 0.333265, 0.333229 at 1x,
//! 2x, 4x, error estimate 6.7e-5. The lift does not converge
//! monotonically here: AVL's spanwise spacing is adjusted to the 13
//! sections at each count.) `refined` multiplies every count and nothing
//! else.

use volar_aero::convergence::{Doubled, Estimate, check, doubled, refined};
use volar_aero::exec::{OperatingPoint, solve};
use volar_geom::Vec3;
use volar_io::avl::parse_avl;
use volar_testdata::workspace_root;

fn coarse() -> volar_io::avl::AvlFile {
    let text = std::fs::read_to_string(
        workspace_root().join("reference/theory/validation/elliptic-ar8.avl"),
    )
    .unwrap()
    .replace("\r\n", "\n")
    .replace("8 1.0 40 -2.0", "2 1.0 16 -2.0");
    parse_avl(&text).unwrap()
}

fn point() -> OperatingPoint {
    OperatingPoint {
        alpha: 4f64.to_radians(),
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: Vec::new(),
        mach: 0.0,
        xyz_ref: [std::f64::consts::FRAC_1_PI, 0.0, 0.0],
        cdref: 0.0,
    }
}

#[test]
fn the_estimate_brackets_the_4x_mesh() {
    let dir = std::path::Path::new(".");
    let f = coarse();
    let c = check(&f, dir, &point()).unwrap();
    let four = check(&refined(&f, 2), dir, &point()).unwrap();
    // check's coarse value at 2x is the 2x value.
    assert_eq!(four.cl.coarse, c.cl.fine);
    let cl4 = four.cl.fine;
    eprintln!("CL {:?}, 4x {cl4}", c.cl);
    eprintln!("CDi {:?}, 4x {}", c.cdi, four.cdi.fine);
    // The 4x value lies within the 2x value's estimated error band.
    assert!((cl4 - c.cl.fine).abs() <= c.cl.error, "CL");
    assert!((four.cdi.fine - c.cdi.fine).abs() <= c.cdi.error, "CDi");
    // And the band is tight: below 0.1 % of CL.
    assert!(c.cl.error > 0.0 && c.cl.error < 1e-3 * c.cl.fine);
}

#[test]
fn refined_multiplies_the_counts() {
    let f = coarse();
    let r = refined(&f, 3);
    assert_eq!(r.surfaces[0].n_chord, 6);
    assert_eq!(r.surfaces[0].span.unwrap().n_span, 48);
    assert_eq!(r.surfaces[0].c_space, f.surfaces[0].c_space);
    let mut back = r.clone();
    back.surfaces[0].n_chord = 2;
    back.surfaces[0].span.as_mut().unwrap().n_span = 16;
    assert_eq!(back, f);
}

/// T3398: the doubled model, and the counts at which AVL would not build it:
/// more than 50 vortices along the chord, and 500 strips, whose first control
/// point it misplaces.
#[test]
fn a_model_too_fine_to_double_is_refused() {
    use volar_io::avl::SpanSpacing;
    let mut f = coarse();
    f.surfaces[0].sections.truncate(2);
    assert_eq!(doubled(&f).unwrap(), refined(&f, 2));
    let name = f.surfaces[0].name.clone();
    let with = |chord: i32, span: Option<i32>, sections: [i32; 2]| {
        let mut f = f.clone();
        let s = &mut f.surfaces[0];
        s.n_chord = chord;
        let of = |n_span| SpanSpacing {
            n_span,
            s_space: 1.0,
        };
        s.span = span.map(of);
        for (c, n) in s.sections.iter_mut().zip(sections) {
            c.span = Some(of(n));
        }
        f
    };
    let why = |what: &str| Err(format!("surface '{name}': twice its {what}"));
    for (file, want) in [
        (with(25, Some(8), [0, 0]), Ok(())),
        (
            with(26, Some(250), [0, 0]),
            why("Nchordwise is 52, over AVL's 50"),
        ),
        (with(1, Some(249), [0, 0]), Ok(())),
        (
            with(1, Some(250), [0, 0]),
            why("Nspanwise is 500, over AVL's 499"),
        ),
        // The surface's count wins; without one the sections' but the last.
        (with(1, Some(8), [300, 300]), Ok(())),
        (with(1, None, [249, 300]), Ok(())),
        (with(1, Some(0), [249, 300]), Ok(())),
        (
            with(1, None, [251, 0]),
            why("Nspanwise is 502, over AVL's 499"),
        ),
    ] {
        assert_eq!(doubled(&file).map(|_| ()), want);
    }
    // The estimate says so too; with one strip fewer it is a small one.
    let dir = std::path::Path::new(".");
    let e = check(&with(1, Some(250), [0, 0]), dir, &point()).unwrap_err();
    assert_eq!(
        e.to_string(),
        format!(
            "mesh: {}",
            why("Nspanwise is 500, over AVL's 499").unwrap_err()
        )
    );
    let c = check(&with(1, Some(249), [0, 0]), dir, &point()).unwrap();
    assert!(c.cl.error < 0.02 * c.cl.fine, "{c:?}");
}

#[test]
fn estimate_arithmetic() {
    let e = Estimate::new(1.0, 1.5);
    assert_eq!((e.extrapolated, e.error), (2.0, 0.5));
    let e = Estimate::new(0.5, 0.25);
    assert_eq!((e.extrapolated, e.error), (0.0, 0.25));
}

/// T2829: one setup is for one Mach number.
#[test]
#[should_panic(expected = "the setup is for another Mach number or reference point")]
fn a_doubled_setup_refuses_another_mach_number() {
    let dir = std::path::Path::new(".");
    let (f, p) = (coarse(), point());
    let doubled = Doubled::new(&f, (dir, false), p.mach + 0.1, p.xyz_ref).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&f, dir, false).unwrap();
    let totals = solve(&f, &mesh, &p, &[]).unwrap().totals;
    let _ = doubled.check(&p, &[], &totals);
}

/// T3582: several states in one pass are each a kept setup's own solve of
/// the doubled mesh, bit for bit, with bodies, controls and design
/// variables; one with a deflection too many fails alone.
#[test]
fn states_of_a_doubled_setup_in_one_pass() {
    let dir = volar_testdata::runs_dir();
    let (mut designs, mut bodies) = (0, 0);
    for name in ["plane", "bd", "testdes"] {
        let text = std::fs::read_to_string(dir.join(format!("{name}.avl"))).unwrap();
        let file = parse_avl(&text).unwrap();
        let mesh = volar_geom::mesh::Mesh::from_avl(&file, &dir, false).unwrap();
        let fine = doubled(&file).unwrap();
        let finer = volar_geom::mesh::Mesh::from_avl_past_limits(&fine, &dir, false).unwrap();
        (designs, bodies) = (designs + mesh.n_designs, bodies + file.bodies.len());
        let xyz = file.header.xyz_ref;
        let setup = Doubled::new(&file, (&dir, false), 0.2, xyz).unwrap();
        let kept = volar_aero::Prepared::new(&fine, &finer, 0.2, xyz, xyz).unwrap();
        let states: Vec<(OperatingPoint, Vec<f64>)> = (0..6)
            .map(|k| {
                let x = f64::from(k);
                let extra = usize::from(k == 2);
                let point = OperatingPoint {
                    alpha: 0.03 * x - 0.04,
                    beta: 0.01 * x,
                    wrot: Vec3::new(0.001 * x, -0.002, 0.003),
                    delcon: vec![1.5 * x; mesh.n_controls + extra],
                    mach: 0.2,
                    xyz_ref: xyz,
                    cdref: 0.01 * x,
                };
                (point, vec![0.5 * x; mesh.n_designs])
            })
            .collect();
        let totals = |(p, d): &(OperatingPoint, Vec<f64>)| {
            let solved = solve(&file, &mesh, p, d);
            solved.map(|s| s.totals)
        };
        let own: Vec<_> = states.iter().map(totals).collect();
        assert!(own[2].is_err() && own.iter().filter(|t| t.is_ok()).count() == 5);
        let own: Vec<_> = own
            .iter()
            .map(|t| t.as_ref().unwrap_or(own[0].as_ref().unwrap()))
            .collect();
        let asked: Vec<_> = (states.iter().zip(&own))
            .map(|((p, d), t)| (p, &d[..], *t))
            .collect();
        let got = setup.check_states(&asked);
        assert_eq!(got.len(), states.len());
        for (k, (got, (p, d, own))) in got.iter().zip(&asked).enumerate() {
            let Ok(got) = got else {
                assert_eq!(k, 2, "{name}");
                let want = kept.solve(&fine, &finer, p, d).unwrap_err();
                let e = got.as_ref().unwrap_err().to_string();
                assert_eq!(e, format!("solve: {want}"));
                continue;
            };
            let fine = kept.solve(&fine, &finer, p, d).unwrap().totals;
            let bits = |e: &Estimate| [e.coarse, e.fine].map(f64::to_bits);
            let cdi = |t: &volar_aero::totals::Totals| (t.loads.cd - t.cdv).to_bits();
            assert_eq!(
                bits(&got.cl),
                [own.loads.cl, fine.loads.cl].map(f64::to_bits),
                "{name} {k}"
            );
            assert_eq!(bits(&got.cdi), [cdi(own), cdi(&fine)], "{name} {k}");
        }
        assert!(setup.check_states(&[]).is_empty());
    }
    assert!(designs > 0 && bodies > 0);
}
