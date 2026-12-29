//! T991: OPER's force options `T` (`LTRFORCE`, the trailing legs' forces),
//! `V` (`LVISC`), `N` (`LNFLD_WV`) and `B` (`LBFORCE`), against AVL
//! sessions recorded with them switched (`tests/data/force-options`, see its
//! README): the terminal text and every listing file, the full-precision
//! ones to 1e-12. The element loads sum to the totals with every option,
//! the wake-lag coefficients follow the control sensitivities, and a moved
//! setup keeps its options.

mod common;

use std::path::PathBuf;

use volar_aero::loads::{ElementLoad, Load, element_loads, resultant};
use volar_aero::oper::{OperContext, RunFiles, oper_session};
use volar_aero::operx::OperSolver;
use volar_aero::options::OperOptions;
use volar_aero::{ForceOptions, NearField, OperatingPoint, Prepared, Solution, references};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::case::RunFile;
use volar_io::run::tables::UnitNames;
use volar_testdata::workspace_root;

fn folder(name: &str) -> PathBuf {
    workspace_root().join("tests/data/force-options").join(name)
}

/// [`common::compare_file`], or for a full-precision file (`MRF`) the same
/// words apart from numbers within 1e-12 of AVL's, or 1e-14 for the round-off
/// a small number keeps of the terms of order 1 it is the difference of.
/// Returns how many numbers differ.
fn compare(avl: &[u8], ours: &[u8]) -> usize {
    let (a, o) = (
        String::from_utf8(avl.to_vec()).unwrap(),
        String::from_utf8(ours.to_vec()).unwrap(),
    );
    if a.lines().nth(1).is_none_or(|l| l.trim() != "VERSION 1.0") {
        return common::compare_file(avl, ours);
    }
    assert_eq!(a.lines().count(), o.lines().count());
    let mut noise = 0;
    for (k, (a, o)) in a.lines().zip(o.lines()).enumerate() {
        assert_eq!(a.len(), o.len(), "line {k}:\nAVL:  {a}\nVOLAR: {o}");
        let (wa, wo): (Vec<&str>, Vec<&str>) = (
            a.split_whitespace().collect(),
            o.split_whitespace().collect(),
        );
        assert_eq!(wa.len(), wo.len(), "line {k}:\nAVL:  {a}\nVOLAR: {o}");
        for (x, y) in wa.iter().zip(&wo).filter(|(x, y)| x != y) {
            let near = match (x.parse::<f64>(), y.parse::<f64>()) {
                (Ok(p), Ok(q)) => (p - q).abs() <= (1e-12 * p.abs()).max(1e-14),
                _ => false,
            };
            assert!(near, "line {k}: {x} vs {y}\nAVL:  {a}\nVOLAR: {o}");
            noise += 1;
        }
    }
    noise
}

/// Replays a recorded session (without a `.run` file) into a new folder and
/// compares its text and its listing files with AVL's. Returns the number of
/// files compared.
fn replay(name: &str) -> usize {
    let sample = name.split('-').next().unwrap();
    let read = |f: &str| std::fs::read(folder(name).join(f)).unwrap();
    let dir = std::env::temp_dir().join(format!(
        "volar-force-options-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (mut case, mesh) = common::load_case(sample);
    case.run = RunFile::Missing;
    let mut tables = common::runini_tables(&case.avl, mesh.n_controls);
    let units = UnitNames::default();
    let mut options = OperOptions::new(&case.avl);
    let mut files = RunFiles {
        misread: Vec::new(),
        dir: dir.clone(),
        default_name: format!("{sample}.run"),
    };
    let (mut irun, mut irune) = (1, 0);
    let mut solver = OperSolver::new(case.clone(), mesh);
    let keys = String::from_utf8(read(&format!("{name}.keys"))).unwrap();
    let mut lines = keys.lines();
    assert_eq!(lines.next(), Some("oper"));
    let (text, end) = {
        let mut cx = OperContext {
            file: &case.avl,
            tables: &mut tables,
            irun: &mut irun,
            irune: &mut irune,
            units: &units,
            latin1: false,
            files: Some(&mut files),
            mass: None,
            options: Some(&mut options),
            references: None,
            solver: Some(&mut solver),
        };
        oper_session(&mut cx, lines.by_ref())
    };
    assert_eq!(end, Ok(()));
    assert_eq!(lines.collect::<Vec<_>>(), ["quit"]);
    let mut noise = common::compare_replay(&read(&format!("{name}.log")), &text);
    let mut n = 0;
    for f in std::fs::read_dir(folder(name)).unwrap() {
        let f = f.unwrap().file_name().into_string().unwrap();
        if f.ends_with(".lst") || f.ends_with(".mrf") {
            eprintln!("{name}/{f}");
            let ours = std::fs::read(dir.join(&f)).unwrap();
            noise += compare(&read(&f), &ours);
            n += 1;
        }
    }
    eprintln!("{name}: {noise} round-off numbers differ");
    std::fs::remove_dir_all(&dir).unwrap();
    n
}

#[test]
fn vanilla_with_trailing_legs() {
    assert_eq!(replay("vanilla-legs"), 11);
}

#[test]
fn plane_with_trailing_legs() {
    assert_eq!(replay("plane-legs"), 12);
}

/// Design-variable changes and sensitivities, profile drag and a body.
#[test]
fn supra_with_trailing_legs_and_a_twist() {
    assert_eq!(replay("supra-design"), 11);
}

/// `V` off, `T` on without it, then both on, for a surface with a drag polar
/// and its mirror half, rolling.
#[test]
fn drag_polar_switched_off_and_on() {
    assert_eq!(replay("testcdcl_surface-drag"), 24);
}

/// Default, `N`, `N` and `T`, `T` alone (`V` turns on, but no strip has a
/// polar), and `B` off as well.
#[test]
fn bd_with_each_option() {
    assert_eq!(replay("bd-forces"), 36);
    let ft = |f: &str| std::fs::read_to_string(folder("bd-forces").join(f)).unwrap();
    // B changes nothing in AVL (it never reads LBFORCE), the others do.
    assert_eq!(ft("tv-ft.lst"), ft("tvb-ft.lst"));
    let all = [
        ft("d-ft.lst"),
        ft("n-ft.lst"),
        ft("nt-ft.lst"),
        ft("tv-ft.lst"),
    ];
    for (i, a) in all.iter().enumerate() {
        for b in &all[..i] {
            assert_ne!(a, b);
        }
    }
}

/// The eight combinations of the options.
fn combinations() -> Vec<ForceOptions> {
    let mut out = Vec::new();
    for trailing_legs in [false, true] {
        for viscous in [false, true] {
            for near_field in [NearField::Horseshoes, NearField::Total] {
                out.push(ForceOptions {
                    trailing_legs,
                    viscous,
                    near_field,
                });
            }
        }
    }
    out
}

/// Angles, rates and deflections that load everything.
fn state(avl: &AvlFile, mesh: &Mesh) -> (OperatingPoint, Vec<f64>) {
    let point = OperatingPoint {
        alpha: 0.07,
        beta: -0.05,
        wrot: Vec3::new(0.002, 0.001, -0.003),
        delcon: (0..mesh.n_controls).map(|k| 2.0 - k as f64).collect(),
        mach: 0.0,
        xyz_ref: avl.header.xyz_ref,
        cdref: 0.0,
    };
    let deldes = (0..mesh.n_designs).map(|k| 0.5 + k as f64).collect();
    (point, deldes)
}

/// Force and moment totals over `Sref` and the lengths.
fn total(avl: &AvlFile, s: &Solution) -> [f64; 6] {
    let r = references(&avl.header);
    let t = &s.totals.loads;
    [
        t.cf.x * r.sref,
        t.cf.y * r.sref,
        t.cf.z * r.sref,
        t.cm.x * r.sref * r.bref,
        t.cm.y * r.sref * r.cref,
        t.cm.z * r.sref * r.bref,
    ]
}

/// Asserts forces and moments equal, each to `tol` of the largest of its kind.
fn close(what: &str, got: [f64; 6], want: [f64; 6], tol: f64) {
    for k in [0, 3] {
        let peak = want[k..k + 3].iter().fold(0.0f64, |m, x| m.max(x.abs()));
        for i in k..k + 3 {
            assert!(
                (got[i] - want[i]).abs() <= tol * peak,
                "{what} {i}: {} vs {}",
                got[i],
                want[i]
            );
        }
    }
}

const SAMPLES: [&str; 5] = ["vanilla", "plane", "bd", "supra", "testcdcl_surface"];

#[test]
fn the_loads_sum_to_the_totals_with_every_option() {
    for name in SAMPLES {
        let (case, mesh) = common::load_case(name);
        assert!(mesh.surfaces.iter().all(|s| s.in_total_loads));
        let (p, deldes) = state(&case.avl, &mesh);
        let mut seen: Vec<[f64; 6]> = Vec::new();
        for o in combinations() {
            let what = format!("{name} {o:?}");
            let prep = Prepared::new(&case.avl, &mesh, p.mach, p.xyz_ref, p.xyz_ref)
                .unwrap()
                .with_force_options(o);
            assert_eq!(prep.force_options(), o);
            let sol = prep.solve(&case.avl, &mesh, &p, &deldes).unwrap();
            let want = total(&case.avl, &sol);
            let loads = prep.loads(&mesh, &p, &deldes).unwrap();
            let per_vortex = if o.trailing_legs { 3 } else { 1 };
            let count = |k: fn(&Load) -> bool| loads.iter().filter(|l| k(l)).count();
            assert_eq!(
                count(|l| matches!(l, Load::Surface(_))),
                per_vortex * mesh.vortices.len(),
                "{what}"
            );
            let viscous = mesh.strips.iter().filter(|s| s.viscous).count();
            assert_eq!(
                count(|l| matches!(l, Load::Viscous(_))),
                if o.viscous { viscous } else { 0 },
                "{what}"
            );
            let all: Vec<ElementLoad> = loads
                .iter()
                .map(|l| match l {
                    Load::Surface(l) => *l,
                    Load::Viscous(l) => (*l).into(),
                    Load::Body(l) => ElementLoad {
                        surface: usize::MAX,
                        strip: usize::MAX,
                        vortex: usize::MAX,
                        point: l.point,
                        force: l.force,
                    },
                    Load::Couple(_) => panic!("{what}: no polars, no couples"),
                })
                .collect();
            let (f, m) = resultant(&all, p.xyz_ref);
            let sum = if case.avl.header.iysym == 1 {
                // The mirror half.
                [2.0 * f.x, 0.0, 2.0 * f.z, 0.0, 2.0 * m.y, 0.0]
            } else {
                [f.x, f.y, f.z, m.x, m.y, m.z]
            };
            close(&what, sum, want, 1e-12);
            // The fast path gives the same solution to round-off.
            let fast = prep.solve_fast(&case.avl, &mesh, &p, &deldes).unwrap();
            close(&what, total(&case.avl, &fast), want, 1e-11);
            seen.push(want);
        }
        // Which options matter: T always, V with a drag polar, N with a body.
        let polar = mesh.strips.iter().any(|s| s.viscous);
        let body = !mesh.bodies.is_empty();
        assert_eq!(polar, name == "testcdcl_surface", "{name}");
        assert_eq!(body, matches!(name, "bd" | "supra"), "{name}");
        for i in 0..4 {
            assert_ne!(seen[i], seen[i + 4], "{name}: T");
        }
        for i in [0, 1, 4, 5] {
            assert_eq!(seen[i] == seen[i + 2], !polar, "{name}: V");
        }
        for i in [0, 2, 4, 6] {
            assert_eq!(seen[i] == seen[i + 1], !body, "{name}: N");
        }
    }
}

/// The legs run from the bound leg's ends straight aft to the trailing edge,
/// so their forces have no x component, and a flow along x alone gives none.
#[test]
fn a_leg_is_loaded_by_the_flow_across_it() {
    let (case, mesh) = common::load_case("plane");
    let (mut p, deldes) = state(&case.avl, &mesh);
    let legs = ForceOptions {
        trailing_legs: true,
        ..ForceOptions::default()
    };
    let prep = Prepared::new(&case.avl, &mesh, p.mach, p.xyz_ref, p.xyz_ref)
        .unwrap()
        .with_force_options(legs);
    let loads = element_loads(&mesh, &prep.vortex_forces(&mesh, &p, &deldes).unwrap());
    for l in loads.chunks(3) {
        let v = &mesh.vortices[l[0].vortex];
        let s = &mesh.strips[l[0].strip];
        assert_eq!(l[0].point, v.center);
        let edge = [
            (v.left, s.le_left.x + s.chord_left),
            (v.right, s.le_right.x + s.chord_right),
        ];
        for (leg, (end, te)) in l[1..].iter().zip(edge) {
            assert_eq!((leg.vortex, leg.strip), (l[0].vortex, l[0].strip));
            assert_eq!(leg.force.x, 0.0);
            assert!(leg.force.y != 0.0 && leg.force.z != 0.0);
            assert_eq!(leg.point, Vec3::new(0.5 * (end.x + te), end.y, end.z));
            assert!(end.x < leg.point.x && leg.point.x < te);
        }
    }
    p.alpha = 0.0;
    p.beta = 0.0;
    p.wrot = Vec3::ZERO;
    let loads = element_loads(&mesh, &prep.vortex_forces(&mesh, &p, &deldes).unwrap());
    let largest = |k: usize| {
        loads
            .iter()
            .skip(k)
            .step_by(3)
            .map(|l| l.force.x.abs().max(l.force.y.abs()).max(l.force.z.abs()))
            .fold(0.0, f64::max)
    };
    assert!(largest(0) > 1e-3);
    assert_eq!([largest(1), largest(2)], [0.0; 2]);
}

/// The coefficients a circulation change adds (the wake-lag derivatives'
/// building block) equal the control sensitivities for the circulation a
/// control adds, with every option.
#[test]
fn circulation_coefficients_follow_the_options() {
    let mut n = 0;
    for name in SAMPLES {
        let (case, mesh) = common::load_case(name);
        let (p, deldes) = state(&case.avl, &mesh);
        let vinf = volar_aero::vinfab(p.alpha, p.beta).v;
        let unit = [vinf.x, vinf.y, vinf.z, p.wrot.x, p.wrot.y, p.wrot.z];
        // Without profile drag, which circulation_coefficients leaves out.
        for o in combinations().into_iter().filter(|o| !o.viscous) {
            let prep = Prepared::new(&case.avl, &mesh, p.mach, p.xyz_ref, p.xyz_ref)
                .unwrap()
                .with_force_options(o);
            let sol = prep.solve(&case.avl, &mesh, &p, &deldes).unwrap();
            assert_eq!(sol.totals.derivs.d.len(), mesh.n_controls);
            for (k, d) in sol.totals.derivs.d.iter().enumerate() {
                let g = prep.control_gammas(k);
                let gam: Vec<f64> = (0..mesh.vortices.len())
                    .map(|i| (0..6).map(|u| g[u][i] * unit[u]).sum())
                    .collect();
                let (cf, cm) = prep
                    .circulation_coefficients(&case.avl, &mesh, &p, &deldes, &gam)
                    .unwrap();
                close(
                    &format!("{name} {o:?} control {k}"),
                    [cf[0], cf[1], cf[2], cm[0], cm[1], cm[2]],
                    [d.cf.x, d.cf.y, d.cf.z, d.cm.x, d.cm.y, d.cm.z],
                    1e-12,
                );
                n += 1;
            }
        }
    }
    assert_eq!(n, 4 * 13);
}

/// Setups made from one with options keep them.
#[test]
fn moved_setups_keep_the_options() {
    let o = ForceOptions {
        trailing_legs: true,
        viscous: false,
        near_field: NearField::Total,
    };
    for name in ["plane", "bd"] {
        let (case, mesh) = common::load_case(name);
        let r = case.avl.header.xyz_ref;
        let base = Prepared::new(&case.avl, &mesh, 0.0, r, r)
            .unwrap()
            .with_force_options(o);
        let to = [r[0] + 0.5, r[1], r[2] - 0.25];
        assert_eq!(
            base.moved_to(&case.avl, &mesh, to).unwrap().force_options(),
            o
        );
        let mut edited = case.avl.clone();
        edited.surfaces[0].sections[0].chord *= 1.01;
        let moved = Mesh::from_avl(&edited, &volar_testdata::runs_dir(), false).unwrap();
        let border = |m: &[usize]| base.bordered(m).unwrap();
        let every: Vec<usize> = volar_aero::aic::changed_vortices(&mesh, &moved).unwrap();
        let made = [
            base.with_moved(&mesh, &edited, &moved).unwrap(),
            base.with_moved_fast(&border(&every), &mesh, &edited, &moved)
                .unwrap(),
            base.with_moved_fast(&border(&every[..1]), &mesh, &edited, &moved)
                .unwrap(),
            base.clone().into_moved(&mesh, &edited, &moved).unwrap(),
            base.clone()
                .into_moved_fast(&border(&every), &mesh, &edited, &moved)
                .unwrap(),
        ];
        let (p, deldes) = state(&edited, &moved);
        let fresh = Prepared::new(&edited, &moved, 0.0, r, r)
            .unwrap()
            .with_force_options(o)
            .solve(&edited, &moved, &p, &deldes)
            .unwrap();
        for (k, m) in made.iter().enumerate() {
            assert_eq!(m.force_options(), o, "{name} {k}");
            let s = m.solve(&edited, &moved, &p, &deldes).unwrap();
            close(
                &format!("{name} {k}"),
                total(&edited, &s),
                total(&edited, &fresh),
                1e-10,
            );
        }
        // Another layout: a new setup, with the options.
        edited.surfaces.truncate(1);
        let other = Mesh::from_avl(&edited, &volar_testdata::runs_dir(), false).unwrap();
        for m in [
            base.with_moved(&mesh, &edited, &other).unwrap(),
            base.with_moved_fast(&border(&every), &mesh, &edited, &other)
                .unwrap(),
            base.clone().into_moved(&mesh, &edited, &other).unwrap(),
            base.clone()
                .into_moved_fast(&border(&every), &mesh, &edited, &other)
                .unwrap(),
        ] {
            assert_eq!(m.force_options(), o, "{name}");
        }
    }
}

/// `V` off also takes a polar table's drag away (VOLAR's own) and keeps its
/// section moments.
#[test]
fn no_profile_drag_from_polar_tables() {
    let (case, mesh) = common::load_case("plane");
    let (p, deldes) = state(&case.avl, &mesh);
    let prep = Prepared::new(&case.avl, &mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
    let off = prep.clone().with_force_options(ForceOptions {
        viscous: false,
        ..ForceOptions::default()
    });
    let drag = |_: usize, cl: f64| Some((0.01 + 0.02 * cl * cl, 0.04 * cl));
    let moment = |_: usize, cl: f64| Some((-0.05 + 0.01 * cl, 0.01));
    let none = |_: usize, _: f64| None;
    let solve = |s: &Prepared, d: &volar_aero::exec::StripPolarFn<'_>| {
        s.solve_with_polar_moments(&case.avl, &mesh, &p, &deldes, d, &moment)
            .unwrap()
    };
    let (with, without) = (solve(&prep, &drag), solve(&off, &drag));
    assert_eq!(
        total(&case.avl, &without),
        total(&case.avl, &solve(&prep, &none))
    );
    assert_eq!(without.totals.cdv, 0.0);
    assert!(with.totals.cdv > 0.01);
    let plain = prep.solve(&case.avl, &mesh, &p, &deldes).unwrap();
    assert_ne!(without.totals.loads.cm.y, plain.totals.loads.cm.y);
    let kinds = |s: &Prepared| {
        let loads = s
            .loads_with_polar_moments(&mesh, &p, &deldes, &drag, &moment)
            .unwrap();
        let count = |k: fn(&Load) -> bool| loads.iter().filter(|l| k(l)).count();
        (
            count(|l| matches!(l, Load::Viscous(_))),
            count(|l| matches!(l, Load::Couple(_))),
        )
    };
    let n = mesh.strips.len();
    assert_eq!(kinds(&prep), (n, n));
    assert_eq!(kinds(&off), (0, n));
}
