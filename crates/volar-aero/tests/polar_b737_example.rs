//! T1083: the worked example of docs/polars-method.md. b737's run case 1 (CL
//! 0.544 with alpha, Cm 0 with the elevator, Mach 0.7, 250 m/s, density
//! 0.38) trimmed as AVL does (b737 has no CDCL polars) and with one
//! NACA-like section polar on every section at the strips' own Reynolds
//! numbers (`strip_conditions_in_units`); the trimmed state and the
//! short-period and phugoid eigenvalues of both, printed in the doc's
//! table, which this test reads back (drift above 1e-6 fails). Zero-cd,
//! zero-cm polars give the trim of b737 with flat sections bit for bit. T1131: the doc's second table
//! (sweep theory on b737) and the wing strips' sweep cosines.

mod common;

use common::load_case;
use volar_aero::polar::{PolarSession, SpanPolars, strip_conditions_in_units, unit_scales};
use volar_aero::{
    AxisOptions, OperatingPoint, Prepared, Session, TRIM_ITERATIONS, TrimOptions, Trimmed,
    case_constraints, sys_inputs,
};
use volar_dyn::eigen::{Mode, eigenmodes};
use volar_dyn::names::{ModeName, mode_infos};
use volar_dyn::sysmat::{ip, sysmat};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::case::RunFile;
use volar_io::polar::read_polar_csv;

/// One NACA-like section polar: Reynolds numbers 1e6, 1e7 and 1e8 at
/// Mach 0 and 0.8 (lower drag at higher Reynolds number, more at Mach
/// 0.8), cm about -0.05.
fn table() -> String {
    let rows = [
        (-8.0, -0.60, 0.0105, -0.045),
        (-4.0, -0.17, 0.0068, -0.048),
        (0.0, 0.25, 0.0062, -0.050),
        (4.0, 0.68, 0.0074, -0.052),
        (8.0, 1.10, 0.0105, -0.054),
        (12.0, 1.45, 0.0170, -0.050),
    ];
    let mut text = String::from("re,mach,alpha,cl,cd,cm\n");
    for (re, fre) in [(1e6, 1.0), (1e7, 0.8), (1e8, 0.65)] {
        for (mach, fm) in [(0.0, 1.0), (0.8, 1.1)] {
            for (a, cl, cd, cm) in rows {
                text += &format!("{re:e},{mach},{a},{cl},{},{cm}\n", cd * fre * fm);
            }
        }
    }
    text
}

/// The surfaces in b737's plane of symmetry: they get [`SYMMETRIC`].
const IN_PLANE: [&str; 3] = ["Fin", "Fuselage V Bottom", "Fuselage V Top"];

/// A symmetric section polar (cm 0, cl odd in alpha, cd even in cl) at
/// Reynolds numbers 1e6 and 1e8, for the surfaces in the plane of
/// symmetry (T1159).
const SYMMETRIC: &str = "re,mach,alpha,cl,cd,cm\n\
                         1e6,0,-8,-0.8,0.0105,0\n1e6,0,0,0,0.0062,0\n1e6,0,8,0.8,0.0105,0\n\
                         1e8,0,-8,-0.8,0.007,0\n1e8,0,0,0,0.004,0\n1e8,0,8,0.8,0.007,0\n";

/// The doc's polars: [`table`] on every section of the wing, stab,
/// horizontal fuselage and nacelles, [`SYMMETRIC`] on [`IN_PLANE`].
fn example_polars(file: &volar_io::avl::AvlFile) -> SpanPolars {
    SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![
            read_polar_csv(&table()).unwrap(),
            read_polar_csv(SYMMETRIC).unwrap(),
        ],
        sections: file
            .surfaces
            .iter()
            .map(|s| {
                let k = usize::from(IN_PLANE.contains(&s.name.trim()));
                vec![Some(k); s.sections.len()]
            })
            .collect(),
    }
}

fn mode_of(modes: &[Mode], vee: f64, name: ModeName) -> (f64, f64) {
    let infos = mode_infos(modes, vee);
    let k = (0..modes.len())
        .filter(|&k| infos[k].name == name && modes[k].value.im >= 0.0)
        .max_by(|&a, &b| modes[a].value.im.total_cmp(&modes[b].value.im))
        .unwrap_or_else(|| panic!("a {name:?} mode"));
    (modes[k].value.re, modes[k].value.im)
}

/// The doc table's values: alpha and elevator (deg), CL, CD, Cm, then
/// the short period's and phugoid's real and imaginary parts.
fn values(t: &Trimmed, modes: &[Mode], vee: f64) -> [f64; 9] {
    let l = &t.solution.totals.loads;
    let sp = mode_of(modes, vee, ModeName::ShortPeriod);
    // T1155: the picker by eigenvector content finds the same mode.
    let k = volar_dyn::names::short_period(modes, vee).expect("a short period");
    assert_eq!((modes[k].value.re, modes[k].value.im), sp);
    // The phugoid: the slowest oscillation of mostly speed (with the
    // polars' drag it carries bank angle and side drift, and `mode_infos`
    // names it a Dutch roll; T1155 picks it by eigenvector content).
    let ph = volar_dyn::names::phugoid(modes, vee)
        .map(|k| (modes[k].value.re, modes[k].value.im))
        .expect("a phugoid");
    [
        t.point.alpha.to_degrees(),
        t.point.delcon[3],
        l.cl,
        l.cd,
        l.cm.y,
        sp.0,
        sp.1,
        ph.0,
        ph.1,
    ]
}

const LABELS: [&str; 9] = [
    "alpha (deg)",
    "elevator (deg)",
    "CL",
    "CD",
    "Cm",
    "short period, real (1/s)",
    "short period, imaginary (rad/s)",
    "phugoid, real (1/s)",
    "phugoid, imaginary (rad/s)",
];

/// T1153/T1154: the Dutch roll and the roll mode picked by eigenvector
/// content (`volar_dyn::names::dutch_roll`, `roll_mode`; with the polars'
/// drag `mode_infos` alone mislabels the phugoid): Dutch roll real and
/// imaginary parts, roll mode's eigenvalue.
fn lateral(modes: &[Mode], vee: f64) -> [f64; 3] {
    let dr = &modes[volar_dyn::names::dutch_roll(modes, vee).expect("a Dutch roll")];
    let roll = &modes[volar_dyn::names::roll_mode(modes, vee).expect("a roll mode")];
    [dr.value.re, dr.value.im, roll.value.re]
}

const LATERAL_LABELS: [&str; 3] = [
    "Dutch roll, real (1/s)",
    "Dutch roll, imaginary (rad/s)",
    "roll mode (1/s)",
];

#[test]
fn b737_trim_and_modes_with_polars() {
    let (case, mesh) = load_case("b737");
    let RunFile::Read { tables, .. } = &case.run else {
        panic!("b737 has a .run file");
    };
    let parval = tables.parval[0];
    let mass = case.mass.as_ref().expect("b737.mass");
    let unitl = mass.length_unit.value;
    let run = case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
    let axes = AxisOptions::default();
    let deldes = vec![0.0; mesh.n_designs];
    let plain = Session::new()
        .exec(&case.avl, &mesh, &run, &deldes, TRIM_ITERATIONS, axes)
        .unwrap();
    let p = Prepared::new(&case.avl, &mesh, run.mach, run.xyz_ref, run.xyz_ref).unwrap();
    let start = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: run.mach,
        xyz_ref: run.xyz_ref,
        cdref: run.cdref,
    };
    let conditions =
        strip_conditions_in_units(&mesh, &parval, unit_scales(Some(mass)).unwrap()).unwrap();
    let all = |t: Vec<volar_io::polar::PolarSet>| SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![t],
        sections: case
            .avl
            .surfaces
            .iter()
            .map(|s| vec![Some(0); s.sections.len()])
            .collect(),
    };
    let trim = |polars: SpanPolars| {
        let s = PolarSession::new(polars, &case.avl, &mesh, conditions.clone()).unwrap();
        s.trim(
            &p,
            &case.avl,
            &mesh,
            &run.icon,
            &run.conval,
            &start,
            &deldes,
            TRIM_ITERATIONS,
            axes,
            TrimOptions::default(),
        )
        .unwrap()
    };
    // Zero-cd, zero-cm polars on b737 with flat sections: AVL's trim bit
    // for bit. With its airfoils the polars' cm, 0, takes the place of the
    // camber's nose-down moment (T3171): the trim needs less up elevator.
    let zero = read_polar_csv(
        "re,mach,alpha,cl,cd,cm\n1e6,0,-10,-1,0,0\n1e6,0,15,1.6,0,0\n1e8,0,-10,-1,0,0\n1e8,0,15,1.6,0,0\n",
    )
    .unwrap();
    let (t0, _) = trim(all(zero.clone()));
    let up = t0.point.delcon[3] - plain.point.delcon[3];
    assert!((0.8..1.0).contains(&up), "elevator {up} deg");
    let mut flat = case.avl.clone();
    for s in &mut flat.surfaces {
        for section in &mut s.sections {
            section.airfoil = None;
        }
    }
    let flat_mesh = Mesh::from_avl(&flat, &volar_testdata::runs_dir(), false).unwrap();
    let flat_plain = Session::new()
        .exec(&flat, &flat_mesh, &run, &deldes, TRIM_ITERATIONS, axes)
        .unwrap();
    let q = Prepared::new(&flat, &flat_mesh, run.mach, run.xyz_ref, run.xyz_ref).unwrap();
    let (flat_zero, _) = PolarSession::new(all(zero), &flat, &flat_mesh, conditions.clone())
        .unwrap()
        .trim(
            &q,
            &flat,
            &flat_mesh,
            &run.icon,
            &run.conval,
            &start,
            &deldes,
            TRIM_ITERATIONS,
            axes,
            TrimOptions::default(),
        )
        .unwrap();
    assert_eq!(flat_zero, flat_plain);

    let (t1, clamps) = trim(example_polars(&case.avl));
    let vee = parval[ip::VEE];
    let modes_of = |sol: &volar_aero::Solution| {
        let inputs = sys_inputs(&case.avl, &mesh, parval, unitl, sol);
        eigenmodes(&sysmat(&inputs).unwrap().a, vee, inputs.bref, inputs.unitl).unwrap()
    };
    let a = values(&plain, &modes_of(&plain.solution), vee);
    let b = values(&t1, &modes_of(&t1.solution), vee);
    // T1159: the trim is symmetric and `mode_infos` names the phugoid the
    // picker finds.
    let cm = t1.solution.totals.loads.cm;
    assert!(cm.x.abs() < 1e-12 && cm.z.abs() < 1e-12, "{cm:?}");
    let modes = modes_of(&t1.solution);
    let k = volar_dyn::names::phugoid(&modes, vee).unwrap();
    assert_eq!(mode_infos(&modes, vee)[k].name, ModeName::Phugoid);
    let re = &conditions.reynolds;
    let (lo, hi) = re
        .iter()
        .fold((f64::INFINITY, 0.0f64), |(l, h), &r| (l.min(r), h.max(r)));
    eprintln!("Re {lo:e} to {hi:e}; {} clamped strips", clamps.len());
    for k in 0..9 {
        eprintln!(
            "| {} | {:.6} | {:.6} | {:.6} |",
            LABELS[k],
            a[k],
            b[k],
            b[k] - a[k]
        );
    }
    // The doc's table.
    let doc = volar_testdata::doc_text("docs/polars-method.md");
    let doc = doc.replace("\r\n", "\n");
    for k in 0..9 {
        let line = doc
            .lines()
            .find(|l| l.starts_with(&format!("| {} |", LABELS[k])))
            .unwrap_or_else(|| panic!("docs/polars-method.md: no row {}", LABELS[k]));
        let cells: Vec<f64> = line
            .split('|')
            .skip(2)
            .filter(|c| !c.trim().is_empty())
            .map(|c| c.trim().parse().unwrap())
            .collect();
        assert_eq!(cells.len(), 3, "{line}");
        for (got, want) in cells.iter().zip([a[k], b[k], b[k] - a[k]]) {
            assert!((got - want).abs() <= 1e-6, "{}: {got} vs {want}", LABELS[k]);
        }
    }
}

/// T1131: simple sweep theory on b737. Each wing strip's
/// `quarter_chord_sweep_cos` equals the cosine of its section interval's
/// quarter-chord sweep computed from the `.avl` sections (with the
/// surface's SCALE) to 1e-12; at AVL's trimmed state of run case 1 the
/// polar session solved with and without `PolarSession::swept` gives the
/// profile drag and the moment of the doc's second table (drift above
/// 1e-6 fails).
#[test]
fn b737_sweep_theory() {
    use volar_aero::polar::{quarter_chord_sweep_cos, strip_weights};
    let (case, mesh) = load_case("b737");
    let RunFile::Read { tables, .. } = &case.run else {
        panic!("b737 has a .run file");
    };
    let parval = tables.parval[0];
    let mass = case.mass.as_ref().expect("b737.mass");
    // The wing strips' cosines from the sections.
    let weights = strip_weights(&case.avl).unwrap();
    let wing = &case.avl.surfaces[0];
    assert_eq!(wing.name.trim(), "Wing");
    let mut wing_strips = 0;
    for (j, w) in weights.iter().enumerate() {
        if w.surface != 0 {
            continue;
        }
        wing_strips += 1;
        let (a, b) = (&wing.sections[w.section], &wing.sections[w.section + 1]);
        let sc = wing.scale;
        let c4 = |s: &volar_io::avl::Section| s.xle[0] * sc[0] + 0.25 * s.chord * sc[0];
        let dx = c4(b) - c4(a);
        let dyz = ((b.xle[1] - a.xle[1]) * sc[1]).hypot((b.xle[2] - a.xle[2]) * sc[2]);
        let want = 1.0 / (dx / dyz).mul_add(dx / dyz, 1.0).sqrt();
        let got = quarter_chord_sweep_cos(&mesh.strips[j]);
        assert!((got - want).abs() <= 1e-12, "strip {j}: {got} vs {want}");
    }
    assert!(wing_strips > 0);
    // Plain and swept polar sessions at AVL's trimmed state.
    let run = case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
    let deldes = vec![0.0; mesh.n_designs];
    let trimmed = Session::new()
        .exec(
            &case.avl,
            &mesh,
            &run,
            &deldes,
            TRIM_ITERATIONS,
            AxisOptions::default(),
        )
        .unwrap();
    let p = Prepared::new(&case.avl, &mesh, run.mach, run.xyz_ref, run.xyz_ref).unwrap();
    let conditions =
        strip_conditions_in_units(&mesh, &parval, unit_scales(Some(mass)).unwrap()).unwrap();
    let polars = example_polars(&case.avl);
    let plain = PolarSession::new(polars, &case.avl, &mesh, conditions).unwrap();
    let swept = plain.clone().swept(&mesh);
    let at = |s: &PolarSession| {
        let sol = s
            .solve(&p, &case.avl, &mesh, &trimmed.point, &deldes)
            .unwrap();
        let l = &sol.totals.loads;
        [sol.totals.cdv, l.cd, l.cl, l.cm.y]
    };
    let (a, b) = (at(&plain), at(&swept));
    const SWEEP_LABELS: [&str; 4] = ["profile CD", "total CD", "total CL", "total Cm"];
    for k in 0..4 {
        eprintln!(
            "| {} | {:.6} | {:.6} | {:.6} |",
            SWEEP_LABELS[k],
            a[k],
            b[k],
            b[k] - a[k]
        );
    }
    let doc = volar_testdata::doc_text("docs/polars-method.md");
    let doc = doc.replace("\r\n", "\n");
    for k in 0..4 {
        let line = doc
            .lines()
            .find(|l| l.starts_with(&format!("| {} |", SWEEP_LABELS[k])))
            .unwrap_or_else(|| panic!("docs/polars-method.md: no row {}", SWEEP_LABELS[k]));
        let cells: Vec<f64> = line
            .split('|')
            .skip(2)
            .filter(|c| !c.trim().is_empty())
            .map(|c| c.trim().parse().unwrap())
            .collect();
        assert_eq!(cells.len(), 3, "{line}");
        for (got, want) in cells.iter().zip([a[k], b[k], b[k] - a[k]]) {
            assert!(
                (got - want).abs() <= 1e-6,
                "{}: {got} vs {want}",
                SWEEP_LABELS[k]
            );
        }
    }
}

/// T1145: the swept trim on b737. Run case 1 trimmed through the polar
/// session with and without `PolarSession::swept` (the same polars); the
/// swept trim meets CL and Cm to 1e-10, and the doc's third table (rows
/// "swept ...") holds both trims' values and the change (drift above 1e-6
/// fails).
#[test]
fn b737_swept_trim() {
    let (case, mesh) = load_case("b737");
    let RunFile::Read { tables, .. } = &case.run else {
        panic!("b737 has a .run file");
    };
    let parval = tables.parval[0];
    let mass = case.mass.as_ref().expect("b737.mass");
    let unitl = mass.length_unit.value;
    let run = case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
    let axes = AxisOptions::default();
    let deldes = vec![0.0; mesh.n_designs];
    let p = Prepared::new(&case.avl, &mesh, run.mach, run.xyz_ref, run.xyz_ref).unwrap();
    let start = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: run.mach,
        xyz_ref: run.xyz_ref,
        cdref: run.cdref,
    };
    let conditions =
        strip_conditions_in_units(&mesh, &parval, unit_scales(Some(mass)).unwrap()).unwrap();
    let polars = example_polars(&case.avl);
    let plain = PolarSession::new(polars, &case.avl, &mesh, conditions).unwrap();
    let swept = plain.clone().swept(&mesh);
    let trim = |s: &PolarSession| {
        s.trim(
            &p,
            &case.avl,
            &mesh,
            &run.icon,
            &run.conval,
            &start,
            &deldes,
            TRIM_ITERATIONS,
            axes,
            TrimOptions::default(),
        )
        .unwrap()
        .0
    };
    let (t1, t2) = (trim(&plain), trim(&swept));
    // The swept trim meets its constraints: CL (run case 1's value) and Cm.
    // AVL's ICCL is 6: alpha (variable 1) holds constraint 6, whose value
    // is CONVAL(6).
    assert_eq!(run.icon[0], 6, "run case 1 trims CL with alpha");
    let cl_target = run.conval[5];
    let l = &t2.solution.totals.loads;
    assert!(
        (l.cl - cl_target).abs() <= 1e-10,
        "CL {} vs {cl_target}",
        l.cl
    );
    assert!(l.cm.y.abs() <= 1e-10, "Cm {}", l.cm.y);
    let vee = parval[ip::VEE];
    let modes_of = |sol: &volar_aero::Solution| {
        let inputs = sys_inputs(&case.avl, &mesh, parval, unitl, sol);
        eigenmodes(&sysmat(&inputs).unwrap().a, vee, inputs.bref, inputs.unitl).unwrap()
    };
    let (ma, mb) = (modes_of(&t1.solution), modes_of(&t2.solution));
    let a = values(&t1, &ma, vee);
    let b = values(&t2, &mb, vee);
    let (la, lb) = (lateral(&ma, vee), lateral(&mb, vee));
    let labels: Vec<&str> = LABELS.iter().chain(&LATERAL_LABELS).copied().collect();
    let a: Vec<f64> = a.iter().chain(&la).copied().collect();
    let b: Vec<f64> = b.iter().chain(&lb).copied().collect();
    for k in 0..labels.len() {
        eprintln!(
            "| swept {} | {:.6} | {:.6} | {:.6} |",
            labels[k],
            a[k],
            b[k],
            b[k] - a[k]
        );
    }
    let doc = volar_testdata::doc_text("docs/polars-method.md");
    let doc = doc.replace("\r\n", "\n");
    for k in 0..labels.len() {
        let line = doc
            .lines()
            .find(|l| l.starts_with(&format!("| swept {} |", labels[k])))
            .unwrap_or_else(|| panic!("docs/polars-method.md: no row swept {}", labels[k]));
        let cells: Vec<f64> = line
            .split('|')
            .skip(2)
            .filter(|c| !c.trim().is_empty())
            .map(|c| c.trim().parse().unwrap())
            .collect();
        assert_eq!(cells.len(), 3, "{line}");
        for (got, want) in cells.iter().zip([a[k], b[k], b[k] - a[k]]) {
            assert!((got - want).abs() <= 1e-6, "{}: {got} vs {want}", labels[k]);
        }
    }
}

/// T1157: why the phugoid carries bank angle and side drift with the
/// doc's polars. The one cambered polar (cm about -0.05) is also on the
/// surfaces in the plane of symmetry (Fin, Fuselage V Bottom, Fuselage V
/// Top), whose spanwise axes have no y part: their section moments are
/// rolling and yawing moments, so the trim is not symmetric (Cl and Cn
/// about -0.02 and -0.04 with b737's run case trimming only CL and Cm)
/// and SYSMAT's A couples the longitudinal and lateral states. With a
/// symmetric polar (cm 0, cl odd in alpha, cd even; with or without a
/// point at cl 0, T1158) on those three surfaces the trim is symmetric to round-off, the
/// coupling entries of A vanish (below 1e-12) and the phugoid is
/// longitudinal again (lateral share below 1e-6, and `mode_infos` names
/// it).
#[test]
fn b737_polar_coupling_source() {
    use volar_dyn::names::{lateral_share, phugoid};
    use volar_dyn::sysmat::je;
    let (case, mesh) = load_case("b737");
    let RunFile::Read { tables, .. } = &case.run else {
        panic!("b737 has a .run file");
    };
    let parval = tables.parval[0];
    let mass = case.mass.as_ref().expect("b737.mass");
    let unitl = mass.length_unit.value;
    let run = case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
    let deldes = vec![0.0; mesh.n_designs];
    let p = Prepared::new(&case.avl, &mesh, run.mach, run.xyz_ref, run.xyz_ref).unwrap();
    let start = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: run.mach,
        xyz_ref: run.xyz_ref,
        cdref: run.cdref,
    };
    let conditions =
        strip_conditions_in_units(&mesh, &parval, unit_scales(Some(mass)).unwrap()).unwrap();
    let in_plane = ["Fin", "Fuselage V Bottom", "Fuselage V Top"];
    // A symmetric polar with a point at cl 0 (T1158: the lookup's slope
    // there is the mean of the two segments', zero here) and one without.
    let with_zero = "re,mach,alpha,cl,cd,cm\n\
                     1e6,0,-8,-0.8,0.0105,0\n1e6,0,0,0,0.0062,0\n1e6,0,8,0.8,0.0105,0\n\
                     1e8,0,-8,-0.8,0.007,0\n1e8,0,0,0,0.004,0\n1e8,0,8,0.8,0.007,0\n";
    let without_zero = "re,mach,alpha,cl,cd,cm\n\
                     1e6,0,-8,-0.8,0.0105,0\n1e6,0,-4,-0.4,0.0068,0\n\
                     1e6,0,4,0.4,0.0068,0\n1e6,0,8,0.8,0.0105,0\n\
                     1e8,0,-8,-0.8,0.007,0\n1e8,0,-4,-0.4,0.0045,0\n\
                     1e8,0,4,0.4,0.0045,0\n1e8,0,8,0.8,0.007,0\n";
    let polars = |fix: Option<&str>| SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![
            read_polar_csv(&table()).unwrap(),
            read_polar_csv(fix.unwrap_or(with_zero)).unwrap(),
        ],
        sections: case
            .avl
            .surfaces
            .iter()
            .map(|s| {
                let k = usize::from(fix.is_some() && in_plane.contains(&s.name.trim()));
                vec![Some(k); s.sections.len()]
            })
            .collect(),
    };
    let vee = parval[ip::VEE];
    let lon = [je::U, je::W, je::Q, je::TH];
    let lat = [je::V, je::P, je::R, je::PH];
    let study = |fix: Option<&str>| {
        let s = PolarSession::new(polars(fix), &case.avl, &mesh, conditions.clone()).unwrap();
        let (t, _) = s
            .trim(
                &p,
                &case.avl,
                &mesh,
                &run.icon,
                &run.conval,
                &start,
                &deldes,
                TRIM_ITERATIONS,
                AxisOptions::default(),
                TrimOptions::default(),
            )
            .unwrap();
        let inputs = sys_inputs(&case.avl, &mesh, parval, unitl, &t.solution);
        let a = sysmat(&inputs).unwrap().a;
        let coupling = lon
            .iter()
            .flat_map(|&i| lat.iter().map(move |&j| (i, j)))
            .flat_map(|(i, j)| [a[i][j].abs(), a[j][i].abs()])
            .fold(0.0f64, f64::max);
        let modes = eigenmodes(&a, vee, inputs.bref, inputs.unitl).unwrap();
        let k = phugoid(&modes, vee).expect("a phugoid");
        let names = mode_infos(&modes, vee);
        let cm = t.solution.totals.loads.cm;
        (cm, coupling, lateral_share(&modes[k], vee), names[k].name)
    };
    let (cm, coupling, share, _) = study(None);
    eprintln!(
        "all cambered: Cl {} Cn {} coupling {coupling:e} share {share}",
        cm.x, cm.z
    );
    assert!(cm.x.abs() > 0.01 && cm.z.abs() > 0.01, "{cm:?}");
    assert!(coupling > 1e-3, "{coupling}");
    assert!(share > 0.9, "{share}");
    for fix in [with_zero, without_zero] {
        let (cm, coupling, share, name) = study(Some(fix));
        eprintln!(
            "symmetric in-plane polars: Cl {} Cn {} coupling {coupling:e} share {share:e}",
            cm.x, cm.z
        );
        assert!(cm.x.abs() < 1e-12 && cm.z.abs() < 1e-12, "{cm:?}");
        assert!(coupling < 1e-12, "{coupling}");
        assert!(share < 1e-6, "{share}");
        assert_eq!(name, ModeName::Phugoid);
    }
}
