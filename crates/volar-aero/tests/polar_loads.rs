//! T1140: element loads with section polars (`Prepared::loads_with_polars`,
//! `PolarSession::loads`). On a temp wing: with no polar answer the loads
//! equal `Prepared::loads` bit for bit; with a session's polars the loads
//! add to the session solve's total force (CFTOT times Sref) to 1e-12 of
//! its largest component, one profile-drag load per strip. T1141: written
//! with `loads::write_csv`, the polar loads read back exactly. T1142: the
//! loads of a polar-trimmed plane add to the trim's totals. T1143: with
//! section moments, `PolarSession::section_couples` closes the moment.

use volar_aero::exec::{OperatingPoint, Prepared};
use volar_aero::loads::Load;
use volar_aero::polar::{PolarSession, SpanPolars, StripConditions};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::read_polar_csv;

const AVL: &str = "Loads\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                   SURFACE\nWing\n5 1.0 10 1.0\nYDUPLICATE\n0.0\n\
                   SECTION\n0 0 0 1 0\nSECTION\n0.3 4 0.2 0.6 0\n";
const CSV: &str = "re,mach,alpha,cl,cd,cm\n\
                   1e6,0,-6,-0.5,0.012,-0.02\n1e6,0,0,0.1,0.008,-0.04\n\
                   1e6,0,6,0.7,0.011,-0.05\n1e6,0,14,1.3,0.030,-0.06\n";

fn point(alpha: f64, beta: f64) -> OperatingPoint {
    OperatingPoint {
        alpha,
        beta,
        wrot: Vec3::new(0.02, -0.01, 0.005),
        delcon: Vec::new(),
        mach: 0.0,
        xyz_ref: [0.25, 0.0, 0.0],
        cdref: 0.0,
    }
}

#[test]
fn loads_with_section_polars() {
    let file = parse_avl(AVL).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let xyz = [0.25, 0.0, 0.0];
    let p = Prepared::new(&file, &mesh, 0.0, xyz, xyz).unwrap();
    let n = mesh.strips.len();
    let polars = SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![read_polar_csv(CSV).unwrap()],
        sections: vec![vec![Some(0), Some(0)]],
    };
    let conditions = StripConditions {
        reynolds: vec![1e6; n],
        mach: vec![0.0; n],
    };
    let session = PolarSession::new(polars, &file, &mesh, conditions).unwrap();
    for (alpha, beta) in [(0.03, 0.0), (0.09, 0.05)] {
        let pt = point(alpha, beta);
        // No polar answer: AVL's loads.
        let none = |_: usize, _: f64| None;
        assert_eq!(
            p.loads_with_polars(&mesh, &pt, &[], &none).unwrap(),
            p.loads(&mesh, &pt, &[]).unwrap()
        );
        // The session's polars.
        let loads = session.loads(&p, &mesh, &pt, &[]).unwrap();
        let sol = session.solve(&p, &file, &mesh, &pt, &[]).unwrap();
        let v = volar_aero::vinfab(alpha, beta).v;
        let total = loads.iter().fold(Vec3::ZERO, |f, l| {
            let g = match l {
                Load::Surface(e) => e.force,
                Load::Viscous(e) => e.force,
                Load::Body(e) => e.force,
                Load::Couple(_) => panic!("the session's loads hold no couples"),
            };
            Vec3::new(f.x + g.x, f.y + g.y, f.z + g.z)
        });
        // The loads add to the solve's total force (no CDREF here, no
        // y symmetry plane: the mesh holds both halves).
        let cf = sol.totals.loads.cf;
        let sref = file.header.sref;
        let (got, want) = (
            [total.x / sref, total.y / sref, total.z / sref],
            [cf.x, cf.y, cf.z],
        );
        let peak = want.iter().fold(0.0f64, |a, x| a.max(x.abs()));
        for k in 0..3 {
            assert!(
                (got[k] - want[k]).abs() <= 1e-12 * peak,
                "alpha {alpha} item {k}: {:e} vs {:e}",
                got[k],
                want[k]
            );
        }
        // One profile-drag load per strip, its force along the strip's
        // own wind as the solve's profile drag.
        let visc: Vec<_> = loads
            .iter()
            .filter_map(|l| match l {
                Load::Viscous(e) => Some(*e),
                _ => None,
            })
            .collect();
        assert_eq!(visc.len(), n);
        let cdv: f64 = visc
            .iter()
            .map(|e| e.force.x * v.x + e.force.y * v.y + e.force.z * v.z)
            .sum::<f64>()
            / file.header.sref;
        assert!(
            (cdv - sol.totals.cdv).abs() <= 1e-12 * sol.totals.cdv,
            "{cdv} vs {}",
            sol.totals.cdv
        );
    }
}

/// T1141: the polar loads written with `loads::write_csv` read back equal
/// to `PolarSession::loads` bit for bit; beside the plain file (the wing
/// has no `CDCL`) the surface rows are the same lines and the viscous
/// rows, one per strip, are only in the polar file.
#[test]
fn polar_loads_csv() {
    use volar_aero::loads::{read_csv, write_csv};
    let file = parse_avl(AVL).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let xyz = [0.25, 0.0, 0.0];
    let p = Prepared::new(&file, &mesh, 0.0, xyz, xyz).unwrap();
    let n = mesh.strips.len();
    let polars = SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![read_polar_csv(CSV).unwrap()],
        sections: vec![vec![Some(0), Some(0)]],
    };
    let conditions = StripConditions {
        reynolds: vec![2e6; n],
        mach: vec![0.0; n],
    };
    let session = PolarSession::new(polars, &file, &mesh, conditions).unwrap();
    let pt = point(0.06, 0.02);
    let with = session.loads(&p, &mesh, &pt, &[]).unwrap();
    let plain = p.loads(&mesh, &pt, &[]).unwrap();
    let (tw, tp) = (write_csv(&with), write_csv(&plain));
    assert_eq!(read_csv(&tw).unwrap(), with);
    assert_eq!(read_csv(&tp).unwrap(), plain);
    let rows = |t: &str, kind: &str| {
        t.lines()
            .filter(|l| l.starts_with(&format!("{kind},")))
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(rows(&tw, "surface"), rows(&tp, "surface"));
    assert_eq!(rows(&tw, "surface").len(), mesh.vortices.len());
    assert_eq!(rows(&tw, "viscous").len(), n);
    assert!(rows(&tp, "viscous").is_empty());
    assert_eq!(tw.lines().count(), 1 + mesh.vortices.len() + n);
}

/// T1142: the loads of a state trimmed with drag-only section polars
/// (cm 0, so no section couples): plane's run case 1 (CL with alpha, Cm 0
/// with the elevator) trimmed through `PolarSession::trim`, then
/// `PolarSession::loads` at the trimmed point: the loads' force and
/// moment about the reference point equal the trim's CFTOT (less the
/// run case's CDo, which no load carries) and CMTOT (times Sref and Sref
/// Bref/Cref/Bref) to 1e-12 of the largest term,
/// and the pitching moment is the trim's zero to 1e-10.
#[test]
fn loads_of_a_polar_trim() {
    let drag_only = "re,mach,alpha,cl,cd,cm\n\
                     1e5,0,-10,-1.0,0.012,0\n1e5,0,0,0.2,0.008,0\n1e5,0,15,1.6,0.030,0\n\
                     1e7,0,-10,-1.0,0.009,0\n1e7,0,0,0.2,0.006,0\n1e7,0,15,1.6,0.022,0\n";
    let (got, want, cm) = plane_polar_trim(drag_only, false);
    close(&got, &want);
    assert!(cm.abs() <= 1e-10, "trimmed Cm {cm}");
}

/// T1143: with section moments (cm = -0.03 - 0.05 cl) the loads' moment
/// misses the strips' section couples; adding
/// `PolarSession::section_couples` gives the trim's CMTOT again to 1e-12
/// of the largest term, while without them the pitching moment is off.
#[test]
fn section_couples_close_the_moment() {
    let cm_polar = "re,mach,alpha,cl,cd,cm\n\
                    1e5,0,-10,-1.0,0.012,0.02\n1e5,0,15,1.6,0.030,-0.11\n\
                    1e7,0,-10,-1.0,0.009,0.02\n1e7,0,15,1.6,0.022,-0.11\n";
    let (got, want, _) = plane_polar_trim(cm_polar, true);
    close(&got, &want);
    let (bare, want, _) = plane_polar_trim(cm_polar, false);
    let peak = want.iter().fold(0.0f64, |a, x| a.max(x.abs()));
    assert!((bare[4] - want[4]).abs() > 1e-6 * peak, "{bare:?} {want:?}");
}

/// T1144: `PolarSession::loads_with_couples` gives the loads and the
/// section couples in one list: summed (couples as moments) they equal
/// the trim's CFTOT (less CDo) and CMTOT to 1e-12; the list writes to a
/// loads CSV and reads back bit for bit; its couples are
/// `section_couples`' bit for bit, one per strip at its quarter chord.
#[test]
fn loads_with_couples_close_the_moment_in_one_file() {
    let cm_polar = "re,mach,alpha,cl,cd,cm\n\
                    1e5,0,-10,-1.0,0.012,0.02\n1e5,0,15,1.6,0.030,-0.11\n\
                    1e7,0,-10,-1.0,0.009,0.02\n1e7,0,15,1.6,0.022,-0.11\n";
    let (got, want, _) = plane_polar_trim_with(cm_polar, Couples::InLoads);
    close(&got, &want);
}

fn close(got: &[f64; 6], want: &[f64; 6]) {
    let peak = want.iter().fold(0.0f64, |a, x| a.max(x.abs()));
    for k in 0..6 {
        assert!(
            (got[k] - want[k]).abs() <= 1e-12 * peak,
            "item {k}: {:e} vs {:e}",
            got[k],
            want[k]
        );
    }
}

/// plane's run case 1 trimmed with one section polar `csv` on every
/// section; returns the loads' and the trim's force and moment terms
/// (CDo taken out of the trim's), adding the section couples to the
/// loads' moment when `couples`, and the trimmed Cm.
fn plane_polar_trim(csv: &str, couples: bool) -> ([f64; 6], [f64; 6], f64) {
    plane_polar_trim_with(
        csv,
        if couples {
            Couples::Separate
        } else {
            Couples::None
        },
    )
}

/// Where [`plane_polar_trim_with`] takes the section couples from.
#[derive(Clone, Copy, PartialEq)]
enum Couples {
    None,
    Separate,
    InLoads,
}

fn plane_polar_trim_with(csv: &str, couples: Couples) -> ([f64; 6], [f64; 6], f64) {
    use volar_aero::polar::{strip_conditions_in_units, unit_scales};
    use volar_aero::{AxisOptions, TRIM_ITERATIONS, TrimOptions, case_constraints, references};
    use volar_io::case::RunFile;
    let path = volar_testdata::runs_dir().join("plane.avl");
    let case = volar_io::case::load(&path).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &volar_testdata::runs_dir(), false).unwrap();
    let RunFile::Read { tables, .. } = &case.run else {
        panic!("plane has a .run file");
    };
    let conditions = strip_conditions_in_units(
        &mesh,
        &tables.parval[0],
        unit_scales(case.mass.as_ref()).unwrap(),
    )
    .unwrap();
    let polars = SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![read_polar_csv(csv).unwrap()],
        sections: case
            .avl
            .surfaces
            .iter()
            .map(|s| vec![Some(0); s.sections.len()])
            .collect(),
    };
    let session = PolarSession::new(polars, &case.avl, &mesh, conditions).unwrap();
    let run = case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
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
    let deldes = vec![0.0; mesh.n_designs];
    let (t, _) = session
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
    assert!(t.solution.totals.cdv > 0.0);
    let loads = if couples == Couples::InLoads {
        let l = session
            .loads_with_couples(&p, &mesh, &t.point, &deldes)
            .unwrap();
        // The file round trip, and the couples are section_couples'.
        let text = volar_aero::loads::write_csv(&l);
        assert_eq!(volar_aero::loads::read_csv(&text).unwrap(), l);
        let c = session
            .section_couples(&p, &mesh, &t.point, &deldes)
            .unwrap();
        let mine: Vec<_> = l
            .iter()
            .filter_map(|x| match x {
                Load::Couple(k) => Some(k),
                _ => None,
            })
            .collect();
        assert_eq!(mine.len(), mesh.strips.len());
        for k in &mine {
            let s = &mesh.strips[k.strip];
            assert_eq!(Some(k.moment), c[k.strip]);
            assert_eq!(k.point, Vec3::new(s.le.x + 0.25 * s.chord, s.le.y, s.le.z));
            assert!(mesh.surface_strips(k.surface).contains(&k.strip));
        }
        assert_eq!(
            l.len() - mine.len(),
            session.loads(&p, &mesh, &t.point, &deldes).unwrap().len()
        );
        l
    } else {
        session.loads(&p, &mesh, &t.point, &deldes).unwrap()
    };
    let r0 = t.point.xyz_ref;
    let (mut f, mut m) = ([0.0f64; 3], [0.0f64; 3]);
    for l in &loads {
        let (pt, g) = match l {
            Load::Surface(e) => (e.point, e.force),
            Load::Viscous(e) => (e.point, e.force),
            Load::Body(e) => (e.point, e.force),
            Load::Couple(c) => {
                assert!(
                    couples == Couples::InLoads,
                    "the session's loads hold no couples"
                );
                m[0] += c.moment.x;
                m[1] += c.moment.y;
                m[2] += c.moment.z;
                continue;
            }
        };
        let r = [pt.x - r0[0], pt.y - r0[1], pt.z - r0[2]];
        let g = [g.x, g.y, g.z];
        for k in 0..3 {
            f[k] += g[k];
        }
        m[0] += r[1] * g[2] - r[2] * g[1];
        m[1] += r[2] * g[0] - r[0] * g[2];
        m[2] += r[0] * g[1] - r[1] * g[0];
    }
    if couples == Couples::Separate {
        let c = session
            .section_couples(&p, &mesh, &t.point, &deldes)
            .unwrap();
        assert!(c.iter().all(Option::is_some));
        for v in c.into_iter().flatten() {
            m[0] += v.x;
            m[1] += v.y;
            m[2] += v.z;
        }
    }
    let refs = references(&case.avl.header);
    let tl = &t.solution.totals.loads;
    let s = refs.sref;
    // The run case's baseline drag CDo (0.00835) is in CFTOT along the
    // freestream and in no load (nor in any moment): take it out.
    assert_eq!(run.cdref, 0.00835);
    let v = volar_aero::vinfab(t.point.alpha, t.point.beta).v;
    let cd0 = run.cdref * s;
    let want = [
        tl.cf.x * s - cd0 * v.x,
        tl.cf.y * s - cd0 * v.y,
        tl.cf.z * s - cd0 * v.z,
        tl.cm.x * s * refs.bref,
        tl.cm.y * s * refs.cref,
        tl.cm.z * s * refs.bref,
    ];
    let got = if case.avl.header.iysym == 1 {
        [2.0 * f[0], 0.0, 2.0 * f[2], 0.0, 2.0 * m[1], 0.0]
    } else {
        [f[0], f[1], f[2], m[0], m[1], m[2]]
    };
    (got, want, tl.cm.y)
}

/// T1579: test.avl with one polar for every section at eight states, one of them with a
/// deflection too few: the batch gives each state's list bit for bit as the
/// serial call, in order, and that state's error alone.
#[test]
fn a_batch_is_the_serial_loop() {
    let dir = volar_testdata::runs_dir();
    let case = volar_io::case::load(&dir.join("test.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, &dir, false).unwrap();
    let h = &case.avl.header;
    let csv = "re,mach,alpha,cl,cd,cm\n\
               1e5,0,-10,-1.0,0.012,0.02\n1e5,0,15,1.6,0.030,-0.11\n\
               1e7,0,-10,-1.0,0.009,0.02\n1e7,0,15,1.6,0.022,-0.11\n";
    let polars = SpanPolars {
        sweep_cos: None,
        karman_tsien: false,
        wave_drag: None,
        tables: vec![read_polar_csv(csv).unwrap()],
        sections: case
            .avl
            .surfaces
            .iter()
            .map(|s| vec![Some(0); s.sections.len()])
            .collect(),
    };
    let volar_io::case::RunFile::Read { tables, .. } = &case.run else {
        panic!("test has a .run file");
    };
    let conditions = volar_aero::polar::strip_conditions_in_units(
        &mesh,
        &tables.parval[0],
        volar_aero::polar::unit_scales(case.mass.as_ref()).unwrap(),
    )
    .unwrap();
    let session = PolarSession::new(polars, &case.avl, &mesh, conditions).unwrap();
    let prepared = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
    let mut points: Vec<OperatingPoint> = (0..8)
        .map(|k| {
            let x = f64::from(k);
            OperatingPoint {
                alpha: 0.02 * x - 0.05,
                beta: 0.01 * x,
                wrot: Vec3::new(0.001 * x, -0.002 * x, 0.0),
                delcon: vec![1.5 * x - 4.0; mesh.n_controls],
                mach: h.mach,
                xyz_ref: h.xyz_ref,
                cdref: 0.0,
            }
        })
        .collect();
    points[3].delcon.pop();
    let deldes = vec![0.0; mesh.n_designs];
    let got = session.loads_with_couples_batch(&prepared, &mesh, &points, &deldes);
    let text = |l: &[Load]| volar_aero::loads::write_csv(l);
    assert_eq!(got.len(), 8);
    let mut lists = Vec::new();
    for (k, (got, p)) in got.iter().zip(&points).enumerate() {
        let want = session.loads_with_couples(&prepared, &mesh, p, &deldes);
        assert_eq!(got.is_err(), k == 3, "{k}");
        assert_eq!(got, &want, "{k}");
        if let Ok(l) = got {
            let couples = l.iter().filter(|x| matches!(x, Load::Couple(_))).count();
            assert_eq!(couples, mesh.strips.len(), "{k}");
            lists.push(text(l));
        }
    }
    // No two states have the same loads.
    lists.sort();
    lists.dedup();
    assert_eq!(lists.len(), 7);
    assert!(
        session
            .loads_with_couples_batch(&prepared, &mesh, &[], &deldes)
            .is_empty()
    );
}
