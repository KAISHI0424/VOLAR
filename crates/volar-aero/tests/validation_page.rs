//! T1048: the validation runner (`volar_aero::validation`) on every case of
//! `reference/theory/validation/`, and the committed page
//! docs/theory/validation.md equal to a fresh run
//! (`VOLAR_UPDATE_SNAPSHOTS=1` rewrites it).

use volar_aero::dermats::{moment_derivatives, stability_rates};
use volar_aero::exec::{OperatingPoint, Prepared, Solution, references, solve};
use volar_aero::lag::alpha_dot_derivatives;
use volar_aero::validation::{Outcome, page, run_all, run_case};
use volar_aero::{ForceOptions, NearField};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_testdata::{runs_dir, workspace_root};

#[test]
fn the_page_equals_a_fresh_run() {
    let results = run_all(&workspace_root().join("reference/theory/validation")).unwrap();
    assert!(!results.is_empty());
    let text = page(&results);
    let path = workspace_root().join("docs/theory/validation.md");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let want = volar_testdata::doc_text("docs/theory/validation.md");
    assert_eq!(text, want);
}

/// The elliptic wing: e within 0.5 % of 1 and CLa within 3 % of
/// Helmbold's value; a vortex lattice gives CLa a little below lifting
/// line (recorded 2026-12-20: e 0.9982, CLa 4.779, -2.6 %).
#[test]
fn the_elliptic_wing_is_inside_its_bands() {
    let results = run_all(&workspace_root().join("reference/theory/validation")).unwrap();
    let r = results
        .iter()
        .find(|r| r.file == "elliptic-ar8.toml")
        .unwrap();
    for o in &r.outcomes {
        assert!(o.within(), "{o:?}");
    }
    let cla = &r.outcomes[1];
    assert_eq!(cla.quantity, "CLa");
    assert!(cla.avl_mode < cla.expected);
    let e = &r.outcomes[0];
    assert!(e.avl_mode < 1.0 && e.avl_mode > 0.995);
}

/// T1599: the Warren-12 wing agrees with the report to its own digits: Xnp
/// 0.751 for 0.751; and T3434 with the four digits of a second source: CLa
/// 2.7466 for 2.743 and Cma -3.093 for -3.10.
#[test]
fn the_warren_wing_is_inside_its_bands() {
    let file = workspace_root().join("reference/theory/validation/warren-12.toml");
    let r = run_case(&file).unwrap();
    let off: Vec<(&str, f64)> = (r.outcomes.iter())
        .map(|o| (o.quantity.as_str(), o.deviation().abs()))
        .collect();
    assert_eq!(off.len(), 4);
    for (q, d) in off {
        assert!(d < 0.0025, "{q}: {d}");
    }
}

/// T3420: the rectangular wing of aspect ratio 2 agrees with the kernel
/// function to its last digit but one: CLa 2.4743 for 2.4744, Xnp 0.20941 for
/// 0.20939; with more vortices to the last (2.4744 and 0.20938 at 16 by 40,
/// recorded 2026-12-28).
#[test]
fn the_rectangular_wing_is_inside_its_bands() {
    let file = workspace_root().join("reference/theory/validation/rectangular-ar2.toml");
    let r = run_case(&file).unwrap();
    let off: Vec<(&str, f64)> = (r.outcomes.iter())
        .map(|o| (o.quantity.as_str(), o.deviation().abs()))
        .collect();
    assert_eq!(off.len(), 4);
    for (q, d) in off {
        let most = if q == "e" { 1e-3 } else { 1.5e-4 };
        assert!(d < most, "{q}: {d}");
    }
}

/// T1049: the swept wing in the tunnel: the lift slope to the report's two
/// digits; the neutral point 2.0 % (2.5 % of the mean chord) ahead of the
/// measured place, outside the band, which the page lists.
#[test]
fn the_swept_wing_in_the_tunnel() {
    let dir = workspace_root().join("reference/theory/validation");
    let r = run_case(&dir.join("swept-46.toml")).unwrap();
    let [cla, xnp] = &r.outcomes[..] else {
        panic!("{:?}", r.outcomes)
    };
    assert_eq!(
        (cla.quantity.as_str(), xnp.quantity.as_str()),
        ("CLa", "Xnp")
    );
    let per_degree = cla.avl_mode.to_radians();
    assert_eq!(format!("{per_degree:.3}"), "0.054");
    assert!(cla.within() && !xnp.within());
    let gap = xnp.deviation();
    assert!((-0.0198..-0.0193).contains(&gap), "{gap}");
    let text = page(&run_all(&dir).unwrap());
    let found = part(&text, "## Differences found\n\n", "\n## References");
    assert_eq!(
        found,
        format!(
            "- {}: Xnp is {:+.1} % from the expected value, past its band of 0.8 %.\n",
            r.case.name,
            100.0 * gap
        )
    );
    // Without that case there is nothing to list.
    let rest: Vec<_> = (run_all(&dir).unwrap().into_iter())
        .filter(|c| c.file != "swept-46.toml")
        .collect();
    assert_eq!(
        part(&page(&rest), "## Differences found\n\n", "\n## References"),
        "None found.\n"
    );
}

/// The text between `start` and the next `end`.
fn part<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    text.split_once(start).unwrap().1.split_once(end).unwrap().0
}

/// T3431: a computed case at half and twice its vortex counts: the
/// rectangular wing's numbers go to the kernel function's, the Warren wing's
/// stay about the report's; each mesh is a model's with those counts, and a
/// case of another kind has none.
#[test]
fn a_computed_case_has_three_meshes() {
    let dir = workspace_root().join("reference/theory/validation");
    let r = run_case(&dir.join("rectangular-ar2.toml")).unwrap();
    let counts: Vec<usize> = r.meshes.iter().map(|m| m.0).collect();
    assert_eq!(counts, [2 * 4 * 10, 2 * 8 * 20, 2 * 16 * 40]);
    for (k, o) in r.outcomes.iter().enumerate() {
        assert_eq!(r.meshes[1].1[k].to_bits(), o.avl_mode.to_bits());
        let off: Vec<f64> = (r.meshes.iter())
            .map(|m| (m.1[k] - o.expected).abs())
            .collect();
        // The report gives three decimals of K, e's inverse.
        if o.quantity != "e" {
            assert!(
                off[1] < 0.5 * off[0] && off[2] < off[1],
                "{} {off:?}",
                o.quantity
            );
        }
    }
    // The finest one is the file's with its counts changed by hand.
    let text = std::fs::read_to_string(dir.join("rectangular-ar2.avl")).unwrap();
    assert_eq!(text.matches("8 1.0 20 -2.0").count(), 1);
    let file = volar_io::avl::parse_avl(&text.replace("8 1.0 20 -2.0", "16 1.0 40 -2.0")).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    let cl = |a: f64| {
        let s = solve(&file, &mesh, &at(a, &file, &mesh), &[]).unwrap();
        s.totals.loads.cl
    };
    let cla = (cl(0.1) - cl(0.0)) / f64::to_radians(0.1);
    assert_eq!(r.outcomes[0].quantity, "CLa");
    close(r.meshes[2].1[0], cla, "CLa");

    let r = run_case(&dir.join("warren-12.toml")).unwrap();
    assert_eq!(r.meshes.len(), 3);
    for (n, values) in &r.meshes {
        for (o, v) in r.outcomes.iter().zip(values) {
            let off = (v - o.expected) / o.expected;
            assert!(off.abs() < 0.004, "{} at {n}: {off}", o.quantity);
        }
    }
    let r = run_case(&dir.join("elliptic-ar8.toml")).unwrap();
    assert!(r.meshes.is_empty());
}

/// T3435: the swept wing by its vortices along the chord: up to eight of them
/// move the neutral point aft, by less each time, and leave the gap to the
/// tunnel's. Its own count gives its own numbers.
#[test]
fn the_swept_wing_by_its_chordwise_vortices() {
    let dir = workspace_root().join("reference/theory/validation");
    let r = run_case(&dir.join("swept-46.toml")).unwrap();
    let counts: Vec<usize> = r.chordwise.iter().map(|m| m.0).collect();
    assert_eq!(counts, [1, 2, 4, 8, 16]);
    let k = r.outcomes.iter().position(|o| o.quantity == "Xnp").unwrap();
    for (o, v) in r.outcomes.iter().zip(&r.chordwise[3].1) {
        assert_eq!(v.to_bits(), o.avl_mode.to_bits(), "{}", o.quantity);
    }
    // Of the mean chord, behind its leading edge.
    let of_chord = |x: f64| (x - 0.772_526) / 0.765_625;
    let xnp: Vec<f64> = r.chordwise.iter().map(|m| of_chord(m.1[k])).collect();
    let steps: Vec<f64> = xnp.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(steps[..3].iter().all(|&s| s > 0.0), "{xnp:?}");
    assert!(steps[1] < 0.5 * steps[0] && steps[2] < 0.5 * steps[1]);
    // Past eight it stands still: the mesh explains none of the 2.5 % of the
    // chord to the measured 27 %. One vortex along the chord is 2.6 % ahead of
    // the report's own one-vortex theory (26 %).
    assert!(steps[3].abs() < 2e-4, "{xnp:?}");
    assert!((xnp[4] - 0.245).abs() < 5e-4, "{xnp:?}");
    assert!((xnp[0] - 0.234).abs() < 5e-4, "{xnp:?}");
    // The table is the file's with its count changed by hand.
    let text = std::fs::read_to_string(dir.join("swept-46.avl")).unwrap();
    assert_eq!(text.matches("8 1.0 20 -2.0").count(), 1);
    let file = volar_io::avl::parse_avl(&text.replace("8 1.0 20 -2.0", "2 1.0 20 -2.0")).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    let cl = |a: f64| {
        let point = OperatingPoint {
            mach: 0.13,
            ..at(a, &file, &mesh)
        };
        let s = solve(&file, &mesh, &point, &[]).unwrap();
        s.totals.loads.cl
    };
    assert_eq!(r.outcomes[0].quantity, "CLa");
    close(
        r.chordwise[1].1[0],
        (cl(2.0) - cl(0.0)) / f64::to_radians(2.0),
        "CLa",
    );
    let r = run_case(&dir.join("elliptic-ar8.toml")).unwrap();
    assert!(r.chordwise.is_empty());
}

/// T3431: a computed case that has no half, or no double that AVL would build.
#[test]
fn a_computed_case_without_a_mesh() {
    let dir = std::env::temp_dir().join(format!("volar-meshes-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let from = workspace_root().join("reference/theory/validation");
    std::fs::copy(from.join("rectangular-ar2.toml"), dir.join("a.toml")).unwrap();
    let avl = std::fs::read_to_string(from.join("rectangular-ar2.avl")).unwrap();
    let run = |counts: &str| {
        let text = avl.replace("8 1.0 20 -2.0", counts);
        std::fs::write(dir.join("rectangular-ar2.avl"), text).unwrap();
        run_case(&dir.join("a.toml")).map(|r| r.meshes.len())
    };
    assert_eq!(run("4 1.0 6 -2.0"), Ok(3));
    let odd = "a.toml: a computed case needs even vortex counts";
    assert_eq!(run("5 1.0 6 -2.0"), Err(odd.to_string()));
    assert_eq!(run("4 1.0 7 -2.0"), Err(odd.to_string()));
    let over = "a.toml: surface 'Wing': twice its Nchordwise is 52, over AVL's 50";
    assert_eq!(run("26 1.0 6 -2.0"), Err(over.to_string()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T1600: a wing and a tail behind it, in components of their own.
const WING_TAIL: &str = "Wing and tail\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
    SURFACE\nWing\n6 1.0 10 1.0\nCOMPONENT\n1\nYDUPLICATE\n0.0\n\
    SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n\
    SURFACE\nTail\n4 1.0 6 1.0\nCOMPONENT\n2\nYDUPLICATE\n0.0\n\
    SECTION\n4 0 0.3 0.5 0\nSECTION\n4 1.5 0.3 0.5 0\n";

/// The outcomes of a case about `quantities` of `model` at 1 and 3 deg with
/// `options`, and the page of its folder; each expected value 1, band 0.1.
fn outcomes(model: &str, options: &str, quantities: &[&str]) -> (Vec<Outcome>, String) {
    let dir = std::env::temp_dir().join(format!("volar-improved-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("wing-tail.avl"), WING_TAIL).unwrap();
    for f in ["bd.avl", "fuseBD.dat", "ag35.dat", "ag36.dat", "ag37.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let mut text = format!(
        "[case]\nname = \"n\"\nmodel = \"{model}\"\nkind = \"analytic\"\nsource = \"s\"\n\
         alpha = [1, 3]\noptions = [{options}]\n"
    );
    for q in quantities {
        text += &format!("[[expect]]\nquantity = \"{q}\"\nvalue = 1\nband = 0.1\n");
    }
    std::fs::write(dir.join("a.toml"), text).unwrap();
    let r = run_case(&dir.join("a.toml")).unwrap();
    let page = page(&run_all(&dir).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
    (r.outcomes, page)
}

fn close(a: f64, b: f64, what: &str) {
    assert!(
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()),
        "{what}: {a} {b}"
    );
}

fn at(alpha: f64, file: &AvlFile, mesh: &Mesh) -> OperatingPoint {
    OperatingPoint {
        alpha: f64::to_radians(alpha),
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0; mesh.n_controls],
        mach: 0.0,
        xyz_ref: file.header.xyz_ref,
        cdref: 0.0,
    }
}

/// T1600: `alpha_dot` adds the lag's own derivative to `Cmq`, which is the
/// one AVL's DERMATS gives, and changes nothing else.
#[test]
fn alpha_dot_adds_the_lag() {
    let what = ["Cmq+Cmad", "CLa", "Cma", "e", "Xnp"];
    let (got, text) = outcomes("wing-tail.avl", "\"alpha_dot\"", &what);
    let file = volar_io::avl::parse_avl(WING_TAIL).unwrap();
    let mesh = Mesh::from_avl(&file, &runs_dir(), false).unwrap();
    let p = at(1.0, &file, &mesh);
    let s = solve(&file, &mesh, &p, &[]).unwrap();
    let fs = volar_aero::freestream::vinfab(p.alpha, p.beta);
    let rates = stability_rates(p.wrot, p.alpha, -1.0);
    let refs = references(&file.header);
    let cmq = moment_derivatives(&s.totals, &fs, &rates, p.alpha, -1.0, refs)
        .cm
        .q;
    let prep = Prepared::new(&file, &mesh, 0.0, p.xyz_ref, p.xyz_ref).unwrap();
    let lag = alpha_dot_derivatives(&prep, &file, &mesh, &p, &[]).unwrap();
    let (avl, improved) = (got[0].avl_mode, got[0].improved.unwrap());
    close(avl, cmq, "Cmq");
    close(improved, cmq + lag.cm[1], "Cmq + Cmad");
    // The tail feels the wing's wash late, which damps the pitching.
    assert!(improved < 1.1 * avl && avl < 0.0, "{avl} {improved}");
    for (o, q) in got.iter().zip(what).skip(1) {
        close(o.avl_mode, o.improved.unwrap(), q);
    }
    let row = format!(
        "| Cmq+Cmad | 1.0000 | 10.0 % | {avl:.4} | {:+.2} % | {improved:.4} ({:+.2} %) | no |",
        100.0 * (avl - 1.0),
        100.0 * (improved - 1.0)
    );
    assert!(text.contains(&row), "{row}\n{text}");
}

/// T1600: `body_velocity` gives the numbers of a setup that has it, on a
/// model with a body; without options there is no improved value.
#[test]
fn body_velocity_is_the_solves_own() {
    let bytes = std::fs::read(runs_dir().join("bd.avl")).unwrap();
    let file = volar_geom::input::load_avl_bytes(&bytes, &runs_dir()).unwrap();
    let mesh = Mesh::from_avl(&file, &runs_dir(), false).unwrap();
    let points = [1.0, 3.0].map(|a| at(a, &file, &mesh));
    let deldes = vec![0.0; mesh.n_designs];
    let xref = file.header.xyz_ref;
    let base = Prepared::new(&file, &mesh, 0.0, xref, xref).unwrap();
    for (options, near_field) in [
        ("", NearField::Horseshoes),
        ("\"body_velocity\"", NearField::Total),
    ] {
        let (got, _) = outcomes("bd.avl", options, &["CLa", "Cma"]);
        let prep = base.clone().with_force_options(ForceOptions {
            near_field,
            ..ForceOptions::default()
        });
        let own = [0, 1].map(|k| prep.solve(&file, &mesh, &points[k], &deldes).unwrap());
        let da = 2.0_f64.to_radians();
        let slope = |f: fn(&Solution) -> f64| (f(&own[1]) - f(&own[0])) / da;
        let own = [slope(|s| s.totals.loads.cl), slope(|s| s.totals.loads.cm.y)];
        for (o, want) in got.iter().zip(own) {
            let what = format!("{} with {options}", o.quantity);
            if options.is_empty() {
                assert_eq!(o.improved, None);
                close(o.avl_mode, want, &what);
            } else {
                let improved = o.improved.unwrap();
                close(improved, want, &what);
                assert!((improved - o.avl_mode).abs() > 1e-3, "{what}: {improved}");
            }
        }
    }
}

/// T1600: the band is the improved mode's where there is one.
#[test]
fn the_band_follows_the_mode() {
    let o = |avl_mode, improved| Outcome {
        quantity: "e".into(),
        expected: -2.0,
        band: 0.05,
        avl_mode,
        improved,
    };
    assert!(o(-1.95, None).within() && !o(-1.8, None).within());
    assert!(o(-1.0, Some(-2.05)).within() && !o(-2.0, Some(-2.2)).within());
    assert_eq!(o(-1.0, Some(-3.0)).improved_deviation(), Some(-0.5));
    assert_eq!(o(-1.0, None).improved_deviation(), None);
}

#[test]
fn refusals_name_the_file() {
    let dir = std::env::temp_dir().join(format!("volar-validation-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.toml"), "x = 1\n").unwrap();
    assert_eq!(
        run_all(&dir).unwrap_err(),
        "a.toml: line 1: unknown key `x` in the file"
    );
    std::fs::write(
        dir.join("a.toml"),
        "[case]\nname = \"n\"\nmodel = \"none.avl\"\nkind = \"analytic\"\nsource = \"s\"\n\
         alpha = [0, 1]\n[[expect]]\nquantity = \"e\"\nvalue = 1\nband = 0.1\n",
    )
    .unwrap();
    assert!(run_all(&dir).unwrap_err().starts_with("a.toml: "));
    let _ = std::fs::remove_dir_all(&dir);
}
