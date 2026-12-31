//! T1286: the compressibility options against AVL's Prandtl-Glauert
//! chain, on T363's solver dumps of vanilla at Mach 0.3, 0.6 and 0.8
//! (`reference/outputs/vanilla-m0{3,6,8}/solver.txt`, the dump's second
//! state `S2TOT`).
//!
//! - Options off (a polar solve with no tables, no Karman-Tsien, no wave
//!   drag) gives the plain solve bit for bit on every system, and the
//!   plain solve gives AVL's totals to 1e-12 of the row's peak (as
//!   second_state.rs checks every dump).
//! - Karman-Tsien on: the rule acts on the section polars' lookups only,
//!   so without tables nothing changes (bit for bit). With one polar table
//!   on every section the change in CL and CD that switching the rule on
//!   makes is pinned per Mach in docs/polars-method.md's second table.
//! - The rule's lift against Prandtl-Glauert's at the dumps' CL (the
//!   incompressible lift `CL beta` through `karman_tsien`): pinned per
//!   Mach in docs/polars-method.md's first table, which this test reads.
//! - The lattice itself by the rule, by decambering (T1596): the third table.

use volar_aero::compress::karman_tsien;
use volar_aero::exec::{OperatingPoint, Prepared, Solution};
use volar_aero::polar::{SpanPolars, solve_batch_with_polars};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_testdata::{reference_solver, solver_case_dir};

const CASES: [(&str, f64); 3] = [
    ("vanilla-m03", 0.3),
    ("vanilla-m06", 0.6),
    ("vanilla-m08", 0.8),
];

struct Case {
    file: volar_io::avl::AvlFile,
    mesh: Mesh,
    prep: Prepared,
    point: OperatingPoint,
    deldes: Vec<f64>,
    dump: volar_testdata::SolverDump,
}

fn case(name: &str) -> Case {
    let dir = solver_case_dir(name);
    let bytes = std::fs::read(dir.join(format!("{name}.avl"))).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, latin1).unwrap();
    let dump = reference_solver(name).unwrap();
    let s = dump.second.as_ref().unwrap();
    let point = OperatingPoint {
        alpha: s.state.alpha,
        beta: s.state.beta,
        wrot: Vec3::new(s.state.wrot[0], s.state.wrot[1], s.state.wrot[2]),
        delcon: dump.delcon.clone(),
        mach: dump.mach,
        xyz_ref: dump.xyzref,
        cdref: 0.0,
    };
    let prep = Prepared::new(&file, &mesh, point.mach, point.xyz_ref, point.xyz_ref).unwrap();
    let deldes = dump.deldes.clone();
    Case {
        file,
        mesh,
        prep,
        point,
        deldes,
        dump,
    }
}

fn polars(c: &Case, tables: bool, karman_tsien: bool) -> SpanPolars {
    let table = volar_io::polar::read_polar_csv(
        "re,mach,alpha,cl,cd,cm\n\
         1e5,0,-10,-0.8,0.03,-0.02\n1e5,0,15,1.4,0.05,-0.08\n\
         1e7,0,-10,-0.9,0.02,-0.03\n1e7,0,15,1.5,0.03,-0.09\n",
    )
    .unwrap();
    SpanPolars {
        tables: if tables { vec![table] } else { Vec::new() },
        sections: c
            .file
            .surfaces
            .iter()
            .map(|s| vec![tables.then_some(0); s.sections.len()])
            .collect(),
        karman_tsien,
        wave_drag: None,
        sweep_cos: None,
    }
}

fn polar_solve(c: &Case, p: &SpanPolars) -> Solution {
    let re = vec![1e6; c.mesh.strips.len()];
    solve_batch_with_polars(
        &c.prep,
        &c.file,
        &c.mesh,
        std::slice::from_ref(&c.point),
        &c.deldes,
        Some(p),
        &re,
    )
    .pop()
    .unwrap()
    .unwrap()
}

/// CF, CM, CL, CD, CY of a solution, in the dump's row order.
fn totals(s: &Solution) -> [f64; 9] {
    let l = &s.totals.loads;
    [
        l.cf.x, l.cf.y, l.cf.z, l.cm.x, l.cm.y, l.cm.z, l.cl, l.cd, l.cy,
    ]
}

#[test]
fn options_off_are_avls_prandtl_glauert_chain() {
    for (name, mach) in CASES {
        let c = case(name);
        assert_eq!(c.point.mach, mach);
        let plain = c.prep.solve(&c.file, &c.mesh, &c.point, &c.deldes).unwrap();
        for kt in [false, true] {
            let off = polar_solve(&c, &polars(&c, false, kt));
            assert_eq!(totals(&off), totals(&plain), "{name} kt {kt}");
        }
        let avl = c.dump.second.as_ref().unwrap().total.unwrap().force;
        let want = [
            avl.cf[0], avl.cf[1], avl.cf[2], avl.cm[0], avl.cm[1], avl.cm[2], avl.cl, avl.cd,
            avl.cy,
        ];
        let got = totals(&plain);
        // As second_state.rs checks every dump's S2TOT row: 1e-12 of the
        // row's peak (VOLAR sums in another order than AERO).
        let peak = want.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        for (g, w) in got.iter().zip(&want) {
            assert!((g - w).abs() <= 1e-12 * peak, "{name}: {g:e} vs {w:e}");
        }
    }
}

#[test]
fn karman_tsien_changes_per_mach() {
    assert_eq!(doc_changes().len(), 3);
    for (k, (name, mach)) in CASES.into_iter().enumerate() {
        assert_eq!(doc_changes()[k].0, mach);
        let c = case(name);
        let pg = polar_solve(&c, &polars(&c, true, false));
        let kt = polar_solve(&c, &polars(&c, true, true));
        let (dcl, dcd) = (
            kt.totals.loads.cl - pg.totals.loads.cl,
            kt.totals.loads.cd - pg.totals.loads.cd,
        );
        let (_, want_cl, want_cd) = doc_changes()[k];
        assert!((dcl - want_cl).abs() <= 1e-9, "{name}: dCL {dcl:e}");
        assert!((dcd - want_cd).abs() <= 1e-9, "{name}: dCD {dcd:e}");
        assert!(dcd < 0.0 && dcl < 0.0, "{name}");
    }
}

/// The number rows of the docs/polars-method.md table under `head`.
fn doc_rows(head: &str) -> Vec<Vec<f64>> {
    let text = volar_testdata::doc_text("docs/polars-method.md");
    let at = text.find(head).expect("the table");
    text[at..]
        .lines()
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|l| {
            l.split('|')
                .filter(|x| !x.trim().is_empty())
                .map(|x| x.trim().parse().unwrap())
                .collect()
        })
        .collect()
}

/// (Mach, CL, KT/PG) rows of docs/polars-method.md's first table.
fn doc_table() -> Vec<(f64, f64, f64)> {
    doc_rows("| Mach | CL (Prandtl-Glauert) | CL0 = CL beta | Karman-Tsien CL | ratio |")
        .into_iter()
        .map(|c| (c[0], c[1], c[4]))
        .collect()
}

/// (Mach, change in CL, change in CD) rows of docs/polars-method.md's second
/// table.
fn doc_changes() -> Vec<(f64, f64, f64)> {
    doc_rows("| Mach | change in CL | change in CD |")
        .into_iter()
        .map(|c| (c[0], c[1], c[2]))
        .collect()
}

#[test]
fn the_rules_lift_ratio_per_mach_is_documented() {
    let table = doc_table();
    assert_eq!(table.len(), 3);
    for ((name, mach), (m, cl_doc, ratio_doc)) in CASES.into_iter().zip(table) {
        let c = case(name);
        let cl = c
            .prep
            .solve(&c.file, &c.mesh, &c.point, &c.deldes)
            .unwrap()
            .totals
            .loads
            .cl;
        let beta = (1.0 - mach * mach).sqrt();
        let kt = karman_tsien(cl * beta, mach);
        let ratio = kt / cl;
        eprintln!(
            "{mach}: CL {cl:.6}, CL0 {:.6}, KT {kt:.6}, ratio {ratio:.6}",
            cl * beta
        );
        assert_eq!(m, mach);
        assert!((cl - cl_doc).abs() <= 6e-7, "{name}: CL {cl}");
        assert!((ratio - ratio_doc).abs() <= 6e-7, "{name}: ratio {ratio}");
        // The rule lifts less than Prandtl-Glauert at positive lift.
        assert!(ratio < 1.0);
    }
}

/// T1596: the lattice's own lift by the rule. Decambering onto section polars
/// of Mach 0 that the rule takes to the case's Mach number gives each strip
/// `karman_tsien(cl0, M)`, `cl0` the section's lift at Mach 0 at the angle it
/// sees, with the wake of that lift; with the lattice's own section (`2 pi sin
/// alpha`, by Prandtl-Glauert) nothing changes.
#[test]
fn decambering_onto_the_rule_gives_the_lattice_its_lift() {
    use volar_aero::compress::karman_tsien_polar;
    use volar_aero::decamber::{DecamberOptions, StripSection, stall_sweep};
    use volar_io::polar::PolarSet;
    // A section as steep as the lattice's at Mach 0.
    let section = |alpha: f64| std::f64::consts::TAU * alpha.to_radians().sin();
    let alpha: Vec<f64> = (-300..=300).map(|k| f64::from(k) / 20.0).collect();
    let still = PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        cl: alpha.iter().map(|&a| section(a)).collect(),
        cd: vec![0.0; alpha.len()],
        cm: vec![0.0; alpha.len()],
        alpha,
    };
    let table = doc_rows("| Mach | CL (Prandtl-Glauert) | CL (the sections by the rule) | ratio |");
    assert_eq!(table.len(), 3);
    let mut whole = Vec::new();
    for ((name, mach), row) in CASES.into_iter().zip(table) {
        // The dump's controls are far apart: 5 deg without them instead.
        let mut c = case(name);
        c.point.alpha = 5_f64.to_radians();
        c.point.beta = 0.0;
        c.point.wrot = Vec3::ZERO;
        c.point.delcon.fill(0.0);
        c.deldes.fill(0.0);
        let beta = (1.0 - mach * mach).sqrt();
        let camber = c.prep.strip_camber(&c.mesh).unwrap();
        let solved = |set: PolarSet| {
            let sections = vec![Some(StripSection::new(set).unwrap()); c.mesh.strips.len()];
            let (options, at) = (DecamberOptions::default(), [c.point.alpha]);
            let sweep = stall_sweep(&c.prep, &c.mesh, &camber, &c.point, &at, &sections, options);
            let state = sweep.points[0].solution.clone().unwrap();
            (state, sections)
        };
        let lift = |cl: &[f64]| {
            let strips = || cl.iter().zip(&c.mesh.strips);
            let area = |s: &volar_geom::mesh::Strip| s.chord * s.width;
            let sum: f64 = strips()
                .map(|(cl, s)| cl * area(s) * s.trefftz_normal_z)
                .sum();
            sum / c.file.header.sref_used()
        };
        let lattice = c.prep.strip_cl0(&c.mesh, &c.point, &c.deldes);
        let mut scaled = still.clone();
        scaled.cl.iter_mut().for_each(|cl| *cl /= beta);
        let (same, _) = solved(scaled);
        for (a, b) in same.cl.iter().zip(&lattice) {
            assert!((a - b).abs() < 1e-5, "{name}: {a} {b}");
        }
        let (ruled, sections) = solved(karman_tsien_polar(&still, mach).unwrap());
        for (j, sec) in sections.iter().enumerate() {
            let sees = sec.as_ref().unwrap().sees(ruled.cl[j], ruled.delta[j]);
            let want = karman_tsien(section(sees.to_degrees()), mach);
            assert!(
                (ruled.cl[j] - want).abs() < 1e-5,
                "{name} strip {}: {} {want}",
                j + 1,
                ruled.cl[j]
            );
        }
        let (pg, kt) = (lift(&lattice), lift(&ruled.cl));
        eprintln!("| {mach} | {pg:.6} | {kt:.6} | {:.6} |", kt / pg);
        whole.push(karman_tsien(pg * beta, mach) / pg);
        assert!(*whole.last().unwrap() < kt / pg && kt < pg);
        assert_eq!(row[0], mach);
        for (got, want) in [pg, kt, kt / pg].into_iter().zip(&row[1..]) {
            assert!((got - want).abs() <= 6e-7, "{name}: {got} {want}");
        }
    }
    let said = format!(
        "The rule for the airplane's CL at once would give {:.3}, {:.3} and {:.3}:",
        whole[0], whole[1], whole[2]
    );
    let page = volar_testdata::doc_text("docs/polars-method.md");
    assert!(page.contains(&said), "{said}");
}
