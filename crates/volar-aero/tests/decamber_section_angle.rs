//! T3464: a decambered strip sees the angle its section meets the flow at
//! (`volar_aero::decamber::StripSection::sees`), and has its polar's lift there.
//!
//! On a wing of aspect ratio 1000 a section away from the tips meets the flow
//! at the wing's own angle of attack `a`, whatever its lift, so that its lift
//! is the polar's at `a`: within 1 % at every degree to 85 where the polar is as
//! steep below stall as the lattice. What is left otherwise comes from the lattice's slope `s`, which is not quite the
//! polar's `a0`: its lift is `cl = s (sin a + delta cos a)`, as the
//! decambering turns the normals, and the method's angle, `cl / a0 - delta`,
//! `tan a + cl (1 / a0 - 1 / (s cos a))`, which every state has to 1e-5 rad
//! (the tips are 500 chords away). Until T3464 the strips took that for the
//! section's angle, 27 deg too much at 56 deg, and ran past the end of the
//! polar before 60.

use volar_aero::decamber::{DecamberOptions, StripSection, lattice_slope, stall_sweep};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::read_polar_csv;
use volar_io::polar_extend::PLATE_CD;
use volar_testdata::workspace_root;

#[test]
fn a_long_wings_sections_have_the_polars_lift_at_its_angle() {
    let text = "Wing\n0.0\n0 0 0.0\n1000.0 1.0 1000.0\n0.25 0.0 0.0\n0.0\n\
                SURFACE\nWing\n8 1.0 20 1.0\nYDUPLICATE\n0.0\n\
                SECTION\n0 0 0 1 0\nSECTION\n0 500 0 1 0\n";
    let file = parse_avl(text).unwrap();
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
    let csv = std::fs::read_to_string(workspace_root().join("tests/data/polars/deep.csv")).unwrap();
    let polar = read_polar_csv(&csv).unwrap()[0].extended(PLATE_CD).unwrap();
    let own = StripSection::new(polar.set.clone()).unwrap();
    let alphas: Vec<f64> = (0..=85).map(|k| f64::from(k).to_radians()).collect();
    let options = DecamberOptions {
        follow: true,
        ..DecamberOptions::default()
    };
    // The strip at the middle, on the right side.
    let j = (0..mesh.strips.len())
        .filter(|&j| mesh.strips[j].le.y > 0.0)
        .min_by(|&a, &b| mesh.strips[a].le.y.total_cmp(&mesh.strips[b].le.y))
        .unwrap();
    // The lattice's slope: 2 pi less a little for its few chordwise vortices.
    let two = OperatingPoint {
        alpha: 2f64.to_radians(),
        ..base.clone()
    };
    let s = prep.strip_cl0(&mesh, &two, &[])[j] / two.alpha.sin();
    assert!((6.2..6.29).contains(&s), "{s}");
    // The polar as it is, 4 % less steep than that, and as steep.
    let mut steep = polar.set;
    for cl in &mut steep.cl {
        *cl *= s / own.curve.slope;
    }
    for (sec, alike) in [(own, false), (StripSection::new(steep).unwrap(), true)] {
        let a0 = sec.curve.slope;
        assert_eq!((a0 / s - 1.0).abs() < 1e-12, alike);
        let sections = vec![Some(sec.clone()); mesh.strips.len()];
        let sweep = stall_sweep(&prep, &mesh, &camber, &base, &alphas, &sections, options);
        for p in &sweep.points {
            let (a, degrees) = (p.alpha, p.alpha.to_degrees());
            let solved = p.solution.as_ref();
            let d = solved.unwrap_or_else(|e| panic!("{degrees}: {e}"));
            let (cl, delta) = (d.cl[j], d.delta[j]);
            let method = a.tan() + cl * (1.0 / a0 - 1.0 / (s * a.cos()));
            let gap = sec.curve.effective_alpha(cl, delta) - method;
            assert!(gap.abs() < 1e-5, "{degrees:.0} deg: {gap}");
            let sees = sec.sees(cl, delta).to_degrees();
            let want = sec.polar.at_alpha(degrees).unwrap().cl;
            eprintln!("{alike} {degrees:.0} sees {sees:.4} cl {cl:.5} polar {want:.5}");
            // A slope 4 % off is 4 % of the angle below stall, at most; the
            // rest is the straight line between two rows.
            let off = if alike { 0.2 } else { 0.55 };
            assert!((sees - degrees).abs() < off, "{degrees:.0} deg: {sees}");
            if alike {
                let near = 0.01 * want.abs();
                assert!((cl - want).abs() <= near, "{degrees:.0} deg: {cl} {want}");
            }
        }
    }
}

/// T3827, T3828: a polar less steep than the lattice. With its own slope for
/// the angle of the lift ([`StripSection::new`]) the strips keep the lattice's
/// lift below stall and stall too early; with the lattice's, as `strip_sections`
/// makes them, a long wing's have the polar's lift. docs/decambering.md has
/// these numbers.
#[test]
fn a_less_steep_polar_needs_the_lattices_slope() {
    use volar_aero::decamber::{LiftCurve, stall_onset};
    use volar_aero::polar::{SpanPolars, strip_weights};
    use volar_aero::strip_sections::strip_sections;
    let wing = |span: f64| {
        let text = format!(
            "Wing\n0.0\n0 0 0.0\n{span} 1.0 {span}\n0.25 0.0 0.0\n0.0\n\
             SURFACE\nWing\n8 1.0 20 1.0\nYDUPLICATE\n0.0\n\
             SECTION\n0 0 0 1 0\nSECTION\n0 {} 0 1 0\n",
            span / 2.0
        );
        let file = parse_avl(&text).unwrap();
        Mesh::from_avl(&file, std::path::Path::new("."), false)
            .map(|mesh| (file, mesh))
            .unwrap()
    };
    let csv =
        std::fs::read_to_string(workspace_root().join("tests/data/polars/stall.csv")).unwrap();
    let polar = read_polar_csv(&csv).unwrap()[0].extended(PLATE_CD).unwrap();
    let own = LiftCurve::from_set(&polar.set).unwrap();
    let page = volar_testdata::doc_text("docs/decambering.md");
    let mut rows = Vec::new();
    for span in [1000.0, 8.0] {
        let (file, mesh) = wing(span);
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
        let alphas: Vec<f64> = (0..=24).map(|k| f64::from(k).to_radians()).collect();
        let options = DecamberOptions {
            follow: true,
            ..DecamberOptions::default()
        };
        let area: f64 = mesh.strips.iter().map(|s| s.chord * s.width).sum();
        let n = mesh.strips.len();
        let of = |sections: Vec<Option<StripSection>>| {
            let sweep = stall_sweep(&prep, &mesh, &camber, &base, &alphas, &sections, options);
            let d = sweep.points[10].solution.as_ref().unwrap();
            let strips = d.cl.iter().zip(&mesh.strips);
            let lift = strips.map(|(cl, s)| cl * s.chord * s.width).sum::<f64>() / area;
            let onset = stall_onset(
                &prep, &mesh, &camber, &base, &sections, options, &sweep, 1e-5,
            );
            [lift, onset.unwrap().unwrap().alpha.to_degrees()]
        };
        let polars = SpanPolars {
            tables: vec![vec![polar.set.clone()]],
            sections: vec![vec![Some(0); 2]],
            karman_tsien: false,
            wave_drag: None,
            sweep_cos: None,
        };
        let slopes: Vec<f64> = (0..n).map(|j| lattice_slope(&mesh, j)).collect();
        let weights = strip_weights(&file).unwrap();
        let volar = strip_sections(&polars, &weights, &vec![1e6; n], 0.0, &slopes).unwrap();
        let alone = StripSection::new(polar.set.clone()).unwrap();
        rows.push((span, of(vec![Some(alone); n]), of(volar.sections)));
    }
    let at = |alpha: f64| polar.set.at_alpha(alpha).unwrap().cl;
    let (_, [high, early], [lift, onset]) = rows[0];
    // The long wing: the polar's lift at 10 deg, and its peak at 19 deg.
    assert!((own.slope / std::f64::consts::TAU - 0.911).abs() < 1e-3);
    assert!((lift / at(10.0) - 1.0).abs() < 0.004, "{lift} {}", at(10.0));
    assert!((onset - 19.0).abs() < 0.03, "{onset}");
    assert!(
        (high / at(10.0) - 1.0) > 0.05 && early < 18.0,
        "{high} {early}"
    );
    for (span, [own, first], [lattice, then]) in rows {
        let row = format!("| {span} | {lattice:.3} | {own:.3} | {then:.1} | {first:.1} |\n");
        assert!(page.contains(&row), "{row}");
    }
}

/// T3828: the lattice's lift slope of a strip is `2 pi` times its `CLAF`, for
/// every number of vortices and spacing where AVL's lattice has it exactly
/// (`CLAF` 1, or equal spacing), and within 3 % of it elsewhere; it is the lift
/// that a long wing has, on a swept or folded strip of any chord it stays, and a
/// strip without vortices has the thin plate's.
#[test]
fn the_lattices_slope_is_two_pi_times_claf() {
    let mesh = |n: usize, space: f64, claf: [f64; 2], tip: &str| {
        let text = format!(
            "Wing\n0.0\n0 0 0.0\n1000.0 1.0 1000.0\n0.25 0.0 0.0\n0.0\n\
             SURFACE\nWing\n{n} {space} 6 1.0\nYDUPLICATE\n0.0\n\
             SECTION\n0 0 0 1 0\nCLAF\n{}\nSECTION\n{tip}\nCLAF\n{}\n",
            claf[0], claf[1]
        );
        let file = parse_avl(&text).unwrap();
        let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
        (file, mesh)
    };
    let flat = "0 500 0 1 0";
    let tau = std::f64::consts::TAU;
    for n in [1, 2, 5, 12] {
        for space in [0.0, 1.0, 2.0, -2.0, 3.0, 0.5] {
            for claf in [1.0, 0.9, 1.1] {
                for tip in [flat, "3 4 2 0.4 5"] {
                    let (_, mesh) = mesh(n, space, [claf; 2], tip);
                    let exact = claf == 1.0 || space == 0.0 || space == 3.0;
                    let near = if exact { 1e-12 } else { 0.03 };
                    for j in 0..mesh.strips.len() {
                        let off = lattice_slope(&mesh, j) / (tau * claf) - 1.0;
                        assert!(off.abs() < near, "{n} {space} {claf} {tip}: {off}");
                    }
                }
            }
        }
    }
    // From one CLAF to another along the span: between them.
    let (_, blend) = mesh(6, 0.0, [0.8, 1.2], flat);
    let along: Vec<f64> = (0..6).map(|j| lattice_slope(&blend, j) / tau).collect();
    assert!(along.windows(2).all(|w| w[0] < w[1]), "{along:?}");
    assert!(along[0] > 0.8 && along[5] < 1.2, "{along:?}");
    // The lift of a wing 1000 chords long, half way along a side, where the
    // slope isn't 2 pi either.
    for (n, space, claf) in [(1, 1.0, 1.1), (4, 2.0, 1.1), (8, 1.0, 1.0)] {
        let (file, mesh) = mesh(n, space, [claf; 2], flat);
        let r = [0.25, 0.0, 0.0];
        let prep = Prepared::new(&file, &mesh, 0.0, r, r).unwrap();
        let point = OperatingPoint {
            alpha: 1f64.to_radians(),
            beta: 0.0,
            wrot: Vec3::ZERO,
            delcon: Vec::new(),
            mach: 0.0,
            xyz_ref: r,
            cdref: 0.0,
        };
        let cl = prep.strip_cl0(&mesh, &point, &[])[0];
        let ratio = cl / point.alpha.sin() / lattice_slope(&mesh, 0);
        assert!((0.99..1.0).contains(&ratio), "{n} {space} {claf}: {ratio}");
    }
    let (_, mut none) = mesh(3, 1.0, [1.1; 2], flat);
    none.strips[0].n_vortices = 0;
    assert_eq!(lattice_slope(&none, 0), tau);
}

/// T3828: the lattice's slope at the polar's own Mach number, and the polar's
/// own slope where it has none.
#[test]
fn a_section_on_the_lattice_takes_its_slope_at_the_polars_mach() {
    let csv =
        std::fs::read_to_string(workspace_root().join("tests/data/polars/stall.csv")).unwrap();
    let mut set = read_polar_csv(&csv).unwrap()[0].clone();
    let own = StripSection::new(set.clone()).unwrap();
    for (mach, slope) in [
        (0.0, 6.0),
        (0.6, 7.5),
        (0.8, 10.0),
        (1.0, own.curve.slope),
        (1.3, own.curve.slope),
    ] {
        set.mach = mach;
        let s = StripSection::on_lattice(set.clone(), 6.0).unwrap();
        assert!(
            (s.curve.slope - slope).abs() < 1e-14 * slope,
            "{mach}: {}",
            s.curve.slope
        );
        assert_eq!(s.curve.zero_lift, own.curve.zero_lift);
        assert_eq!(s.polar.cl, own.polar.cl);
    }
    // Where the flow's angle is the polar's, so is the lift: on the lattice
    // `cl = slope (sin e + delta cos e)`.
    set.mach = 0.0;
    let s = StripSection::on_lattice(set.clone(), 6.0).unwrap();
    for alpha in [-6.0, 0.0, 3.5, 12.0, 21.0] {
        let e = f64::to_radians(alpha) - own.curve.zero_lift;
        let cl = s.polar.at_alpha(alpha).unwrap().cl;
        let delta = (cl / 6.0 - e.sin()) / e.cos();
        let sees = s.sees(cl, delta).to_degrees();
        // Between two rows a straight line stands for the turn.
        assert!((sees - alpha).abs() < 2e-3, "{alpha}: {sees}");
    }
}
