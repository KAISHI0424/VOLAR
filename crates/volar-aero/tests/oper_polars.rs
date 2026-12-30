//! T1120, T1092: OPER's `O` menu VOLAR item `PO` makes `X`, `XX` and MODE
//! take the section polars of the case's side file.
//!
//! - Off (the default), and turned on and off again, every text is AVL's.
//! - On, `X`'s state and forces are `PolarSession::trim`'s bit for bit, and
//!   `XX`'s are those of trims that each start where the last one ended.
//! - The menu's `S` sums the forces again with the polars.
//! - MODE's `N` lists the eigenvalues of SYSMAT at `PolarSession::trim`'s
//!   state, which the polars' drag and moment slopes move.
//! - Without a side file, or with one that can't be used, a VOLAR line says
//!   so and the numbers are AVL's.

mod common;

use std::path::PathBuf;
use volar_aero::exec::{AxisOptions, OperatingPoint, Prepared, TRIM_ITERATIONS, TrimOptions};
use volar_aero::modeanim::MODE_ITERATIONS;
use volar_aero::oper::{OperContext, oper_session};
use volar_aero::operx::OperSolver;
use volar_aero::options::{OperOptions, options_listing, options_menu};
use volar_aero::polar::PolarSession;
use volar_aero::{Trimmed, case_constraints, sys_inputs};
use volar_dyn::eigen::eigenmodes;
use volar_dyn::modemenu::{ModeContext, ModeSession, mode_session};
use volar_dyn::sysmat::{ip, sysmat};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, load};
use volar_io::run::tables::UnitNames;
use volar_testdata::{runs_dir, workspace_root};

const NOTE: &str = " VOLAR note: ";

/// tests/data/polars' model in a folder of its own, with two run cases: the
/// second one holds a lift coefficient of 0.6 and rolls.
fn folder(test: &str, side: Option<&str>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-oper-po-{}-{test}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    let data = workspace_root().join("tests/data/polars");
    for name in ["root.csv", "tip.csv"] {
        std::fs::copy(data.join(name), dir.join(name)).unwrap();
    }
    let run = std::fs::read_to_string(data.join("test.run")).unwrap();
    let second = run
        .replace("Run case  1", "Run case  2")
        .replace(
            "alpha        ->  alpha       =   4.00000",
            "alpha        ->  CL          =   0.60000",
        )
        .replace(
            "pb/2V        ->  pb/2V       =   0.00000",
            "pb/2V        ->  pb/2V       =   0.02000",
        );
    assert_eq!(
        second.matches("0.60000").count() + second.matches("0.02000").count(),
        2
    );
    std::fs::write(dir.join("test.run"), run + &second).unwrap();
    if let Some(side) = side {
        std::fs::write(dir.join("test.polars"), side).unwrap();
    }
    dir
}

fn side_file() -> String {
    std::fs::read_to_string(workspace_root().join("tests/data/polars/test.polars")).unwrap()
}

/// OPER with `keys`, then MODE with `mode_keys` where there are any: both
/// texts, and the solver.
fn session(dir: &std::path::Path, keys: &str, mode_keys: &str) -> (String, String, OperSolver) {
    let case = load(&dir.join("test.avl")).unwrap();
    let mesh = Mesh::from_avl(&case.avl, dir, false).unwrap();
    let RunFile::Read { mut tables, .. } = case.run.clone() else {
        panic!("a run file");
    };
    let units = UnitNames::default();
    let mut options = OperOptions::new(&case.avl);
    let mut solver = OperSolver::new(case.clone(), mesh);
    let (mut irun, mut irune) = (1, 0);
    let mut cx = OperContext {
        file: &case.avl,
        tables: &mut tables,
        irun: &mut irun,
        irune: &mut irune,
        units: &units,
        latin1: false,
        files: None,
        mass: None,
        options: Some(&mut options),
        references: None,
        solver: Some(&mut solver),
    };
    let (oper, end) = oper_session(&mut cx, keys.lines());
    assert_eq!(end, Ok(()), "{keys:?}");
    let mut mode = String::new();
    if !mode_keys.is_empty() {
        let mut cx = ModeContext {
            tables: &mut tables,
            irun: &mut irun,
            units: &units,
            fildef: "test",
            solver: Some(&mut solver),
        };
        let mut s = ModeSession::default();
        let (text, end) = mode_session(&mut s, &mut cx, mode_keys.lines(), |_| unreachable!());
        assert_eq!(end, Ok(()), "{mode_keys:?}");
        mode = text;
    }
    (String::from_utf8(oper).unwrap(), mode, solver)
}

/// `PolarSession::trim` of run case `ir` (from 1) from `start`, and whether
/// its lookups left a table.
fn trimmed(
    s: &OperSolver,
    ir: usize,
    start: Option<&OperatingPoint>,
    n: usize,
) -> (Trimmed, usize) {
    let (file, mesh) = (&s.case.avl, &s.mesh);
    let run = case_constraints(&s.case.run, &file.header, mesh.n_controls, ir - 1).unwrap();
    let at = start.cloned().unwrap_or_else(|| OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: run.mach,
        xyz_ref: run.xyz_ref,
        cdref: run.cdref,
    });
    let p = Prepared::new(file, mesh, run.mach, run.xyz_ref, run.xyz_ref).unwrap();
    let polars = PolarSession::for_case(&s.case, mesh, ir - 1)
        .unwrap()
        .unwrap();
    let (axes, opts) = (AxisOptions::default(), TrimOptions::default());
    let (t, clamps) = polars
        .trim(
            &p,
            file,
            mesh,
            &run.icon,
            &run.conval,
            &at,
            &s.deldes,
            n,
            axes,
            opts,
        )
        .unwrap();
    (t, clamps.len())
}

fn same(got: &Trimmed, want: &Trimmed) {
    assert_eq!(got.point, want.point);
    assert_eq!(got.solution, want.solution);
    assert_eq!(got.steps, want.steps);
}

#[test]
fn x_and_xx_are_the_librarys_trims() {
    let dir = folder("x", Some(&side_file()));
    let (plain, _, avl) = session(&dir, "x\n\n", "");
    let (text, _, s) = session(&dir, "o\npo\n\nx\n\n", "");
    let (first, clamped) = trimmed(&s, 1, None, TRIM_ITERATIONS);
    let got = &s.last.as_ref().unwrap().0;
    same(got, &first);
    // The section moment turns the elevator, the polars' drag is there.
    let of = |s: &OperSolver| s.last.as_ref().unwrap().0.clone();
    assert!((of(&avl).point.delcon[2] - got.point.delcon[2]).abs() > 0.1);
    assert_eq!(of(&avl).solution.totals.cdv, 0.0);
    assert!(got.solution.totals.cdv > 0.005);
    assert!(got.solution.totals.loads.cm.y.abs() < 1e-9);
    let printed = format!("  CDvis =   {:.5}", got.solution.totals.cdv);
    assert!(text.contains(&printed), "{printed}: {text}");
    let note = format!("{NOTE}section polars read past their tables' edges on {clamped} strips\n");
    assert_eq!(text.contains(&note), clamped > 0);
    assert_eq!(text.matches(NOTE).count(), usize::from(clamped > 0));

    // XX: the second case starts where the first one ended.
    let (_, _, s) = session(&dir, "o\npo\n\nxx\n\n", "");
    let (second, _) = trimmed(&s, 2, Some(&first.point), TRIM_ITERATIONS);
    same(&s.last.as_ref().unwrap().0, &second);
    assert!((second.solution.totals.loads.cl - 0.6).abs() < 1e-9);

    // On and off again: AVL's text from there on.
    let (again, _, back) = session(&dir, "o\npo\npo\n\nx\n\n", "");
    let from_x = |t: &str| t[t.find(" Building normalwash").unwrap()..].to_string();
    assert_eq!(from_x(&again), from_x(&plain));
    assert!(!again.contains(NOTE));
    same(&back.last.unwrap().0, &avl.last.unwrap().0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `S` moves the strips' axis and sums the forces again, as a solve with the
/// polars at the same state does; the total forces don't depend on the axis.
#[test]
fn the_axis_item_keeps_the_polars() {
    let dir = folder("s", Some(&side_file()));
    let (_, _, before) = session(&dir, "o\npo\n\nx\n\n", "");
    let (_, _, after) = session(&dir, "o\npo\n\nx\no\ns 0.4\n\n\n", "");
    let [a, b] = [&before, &after].map(|s| s.last.as_ref().unwrap().0.clone());
    let [x, y] = [&a, &b].map(|t| t.solution.totals.clone());
    assert!(x.cdv > 0.005);
    assert!((x.cdv - y.cdv).abs() < 1e-12 && (x.loads.cl - y.loads.cl).abs() < 1e-12);
    let p = Prepared::new(
        &after.case.avl,
        &after.mesh,
        0.0,
        b.point.xyz_ref,
        b.point.xyz_ref,
    );
    let polars = PolarSession::for_case(&after.case, &after.mesh, 0)
        .unwrap()
        .unwrap();
    let want = polars
        .solve(
            &p.unwrap(),
            &after.case.avl,
            &after.mesh,
            &b.point,
            &after.deldes,
        )
        .unwrap();
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} {b}");
    near(want.totals.cdv, y.cdv);
    near(want.totals.loads.cm.y, y.loads.cm.y);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The eigenvalues of MODE's listing as printed.
fn printed(text: &str) -> Vec<(f64, f64)> {
    let modes = text.lines().filter(|l| l.starts_with("  mode"));
    let numbers = modes.map(|l| {
        let mut n = l[9..].split_whitespace().map(|t| t.parse().unwrap());
        (n.next().unwrap(), n.next().unwrap())
    });
    numbers.collect()
}

#[test]
fn mode_takes_the_polars_slopes() {
    let dir = folder("mode", Some(&side_file()));
    let (_, plain, _) = session(&dir, "\n", "n\n\n");
    let (_, text, s) = session(&dir, "o\npo\n\n\n", "n\n\n");
    assert!(!plain.contains(NOTE));
    let RunFile::Read { tables, .. } = &s.case.run else {
        panic!("a run file");
    };
    let rows = [printed(&plain), printed(&text)];
    let mut moved = 0.0_f64;
    let mut n = 0;
    for ir in 1..=2 {
        let (t, _) = trimmed(&s, ir, None, MODE_ITERATIONS);
        let inp = sys_inputs(
            &s.case.avl,
            &s.mesh,
            tables.parval[ir - 1],
            None,
            &t.solution,
        );
        let system = sysmat(&inp).unwrap();
        let modes = eigenmodes(&system.a, inp.parval[ip::VEE], inp.bref, inp.unitl).unwrap();
        n += modes.len();
        for m in &modes {
            let near = |rows: &[(f64, f64)]| {
                let apart = |(re, im): &(f64, f64)| (re - m.value.re).hypot(im - m.value.im);
                rows.iter().map(apart).fold(f64::INFINITY, f64::min)
            };
            let size = m.value.re.hypot(m.value.im);
            assert!(
                near(&rows[1]) <= 1e-4 * size.max(1.0),
                "{:?} {text}",
                m.value
            );
            moved = moved.max(near(&rows[0]) / size.max(1.0));
        }
    }
    assert_eq!((rows[1].len(), rows[0].len()), (n, n));
    assert!(moved > 0.01, "{moved}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_side_file_that_cant_be_used_is_told() {
    let missing = "there is no test.polars";
    for (test, side, why) in [
        ("none", None, missing),
        (
            "bad",
            Some("Wing, 1, nothing.csv\n"),
            "test.polars: line 1: ",
        ),
    ] {
        let dir = folder(test, side);
        let (plain, plain_modes, avl) = session(&dir, "x\n\n", "n\n\n");
        let (text, modes, s) = session(&dir, "o\npo\n\nx\n\n", "n\n\n");
        let head = format!("{NOTE}solved without section polars: ");
        let lines = |t: &str| -> Vec<String> {
            let note = |l: &str| l.find(NOTE).map(|k| l[k..].to_string());
            t.lines().filter_map(note).collect()
        };
        let (told, told_modes) = (lines(&text), lines(&modes));
        assert_eq!((told.len(), told_modes.len()), (1, 2), "{told:?}");
        assert!(
            told[0].starts_with(&head) && told[0].contains(why),
            "{told:?}"
        );
        assert_eq!(told_modes, vec![told[0].clone(); 2]);
        // Without the line AVL's text.
        let without = |t: &str| t.replace(&format!("{}\n", told[0]), "");
        let from_x = |t: &str| t[t.find(" Building normalwash").unwrap()..].to_string();
        assert_eq!(from_x(&without(&text)), from_x(&plain));
        assert_eq!(without(&modes), plain_modes);
        assert_eq!(s.last.is_none(), avl.last.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn the_menu_lists_it_only_while_it_is_on() {
    let (case, _) = common::load_case("plane");
    let mut o = OperOptions::new(&case.avl);
    let avl = options_listing(&o);
    let mut out = String::new();
    options_menu(&mut o, &mut ["po", ""].into_iter(), &mut out).unwrap();
    assert!(out.contains("c>   VOLAR: forces will include the section polars\n"));
    let on = "    PO section polars in the forces (VOLAR):  T\n";
    assert_eq!(options_listing(&o), avl.clone() + on);
    // A LOAD keeps it, as VOLAR's other switches.
    o.load(&case.avl);
    assert!(o.polars);
    let mut out = String::new();
    options_menu(&mut o, &mut ["PO", ""].into_iter(), &mut out).unwrap();
    assert!(out.contains("c>   VOLAR: forces will not include the section polars\n"));
    assert_eq!(options_listing(&o), avl);
}
