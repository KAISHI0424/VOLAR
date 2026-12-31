//! T1242: the CG moved in SYSMAT's inputs (`SysInputs::with_cg_moved`)
//! against VOLAR's solve about the moved reference point, and
//! `volar_dyn::eigen::cg_margin`, the CG travel to the first stability
//! crossing, against the hand chain and AVL's neutral point.

use volar_aero::{OperatingPoint, Prepared, references};
use volar_cli::dynamics::{Loaded, Outcome, session_systems};
use volar_cli::modes_json;
use volar_dyn::SysInputs;
use volar_dyn::eigen::{
    Eigenvalue, MarginError, SensitivitySweepError, StabilityMargin, cg_margin, eigenmodes,
};
use volar_dyn::eispack::rg_eigenvalues;
use volar_dyn::names::{ModeName, mode_infos};
use volar_dyn::sysmat::{Missing, ip, sysmat};
use volar_geom::Vec3;
use volar_geom::apparent::apparent_mass;
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::{outputs_dir, runs_dir};

fn loaded(name: &str) -> Loaded {
    let path = &runs_dir().join(format!("{name}.avl"));
    let bytes = std::fs::read(path).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, &runs_dir()).unwrap();
    let run_path = companion_path(path, "run");
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(
        &std::fs::read(&run_path).unwrap_or_default(),
        &RunNames::new(&controls),
        &mut tables,
    );
    Loaded {
        mesh: Mesh::from_avl(&file, &runs_dir(), latin1).unwrap(),
        file,
        run: RunFile::Read { tables, report },
        run_name: String::new(),
        unitl: Loaded::unitl_for(path),
        designs: Vec::new(),
        forces: volar_aero::ForceOptions::default(),
    }
}

/// SYSMAT's inputs at `point`, solved about its own reference point (the
/// masses made up: the shift must leave them alone).
fn solved(l: &Loaded, point: &OperatingPoint) -> SysInputs {
    let refs = references(&l.file.header);
    let app = apparent_mass(&l.mesh, l.length_unit());
    let r = point.xyz_ref;
    let s = Prepared::new(&l.file, &l.mesh, point.mach, r, r)
        .and_then(|p| p.solve(&l.file, &l.mesh, point, &vec![0.0; l.mesh.n_designs]))
        .unwrap();
    let v = |x: Vec3| [x.x, x.y, x.z];
    let mut parval: [f64; ip::TOT] = std::array::from_fn(|k| k as f64);
    parval[ip::CD0] = point.cdref;
    parval[ip::XCG..ip::XCG + 3].copy_from_slice(&r);
    let t = &s.totals;
    SysInputs {
        parval,
        unitl: l.length_unit(),
        sref: refs.sref,
        cref: refs.cref,
        bref: refs.bref,
        amass: app.mass,
        ainer: app.inertia,
        vinf: v(s.flow.vinf),
        wrot: v(s.flow.wrot),
        cftot: v(t.loads.cf),
        cmtot: v(t.loads.cm),
        cftot_u: std::array::from_fn(|u| v(t.derivs.u[u].cf)),
        cmtot_u: std::array::from_fn(|u| v(t.derivs.u[u].cm)),
        cftot_d: t.derivs.d.iter().map(|d| v(d.cf)).collect(),
        cmtot_d: t.derivs.d.iter().map(|d| v(d.cm)).collect(),
    }
}

/// Every number of `a` and `b` equal to 1e-12 of its group's peak; a rate
/// derivative grows by the airplane's size and the moments by the travel.
fn close(what: &str, a: &SysInputs, b: &SysInputs) {
    let same = |group: &str, x: &[f64], y: &[f64]| {
        let peak = x.iter().chain(y).fold(1.0_f64, |m, v| m.max(v.abs()));
        for (k, (p, q)) in x.iter().zip(y).enumerate() {
            assert!((p - q).abs() <= 1e-12 * peak, "{what} {group} {k}: {p} {q}");
        }
    };
    assert_eq!(a.parval.map(f64::to_bits), b.parval.map(f64::to_bits));
    assert_eq!((a.amass, a.ainer), (b.amass, b.ainer));
    same("VINF", &a.vinf, &b.vinf);
    same("WROT", &a.wrot, &b.wrot);
    same("CF", &a.cftot, &b.cftot);
    same("CM", &a.cmtot, &b.cmtot);
    for u in 0..6 {
        same(&format!("CF_U{u}"), &a.cftot_u[u], &b.cftot_u[u]);
        same(&format!("CM_U{u}"), &a.cmtot_u[u], &b.cmtot_u[u]);
    }
    same("CF_D", &a.cftot_d.concat(), &b.cftot_d.concat());
    same("CM_D", &a.cmtot_d.concat(), &b.cmtot_d.concat());
}

#[test]
fn a_moved_cg_equals_a_solve_about_it() {
    for name in ["plane", "b737", "bd", "vanilla", "supra", "ow"] {
        let l = loaded(name);
        let refs = references(&l.file.header);
        let base = OperatingPoint {
            alpha: 0.07,
            beta: 0.04,
            wrot: Vec3::ZERO,
            delcon: (0..l.mesh.n_controls).map(|k| k as f64 - 1.0).collect(),
            mach: 0.2,
            xyz_ref: l.file.header.xyz_ref,
            cdref: 0.021,
        };
        let c = refs.cref;
        let old = solved(&l, &base);
        assert_eq!(old.with_cg_moved([0.0; 3]), old);
        for d in [[0.3 * c, 0.0, 0.0], [-0.2 * c, 0.15 * c, 0.4 * c]] {
            let point = OperatingPoint {
                xyz_ref: std::array::from_fn(|k| base.xyz_ref[k] + d[k]),
                ..base.clone()
            };
            close(
                &format!("{name} {d:?}"),
                &old.with_cg_moved(d),
                &solved(&l, &point),
            );
        }
    }
}

/// With a rotation the air meets the moved CG at another speed: the solve
/// about it at that direction, its forces times the speed squared and its
/// derivatives times the speed (no strip drag polar, which would read cl
/// by the speed).
#[test]
fn a_moved_cg_of_a_turning_airplane() {
    for name in ["b737", "bd", "vanilla"] {
        let l = loaded(name);
        let refs = references(&l.file.header);
        let base = OperatingPoint {
            alpha: 0.07,
            beta: 0.04,
            wrot: Vec3::new(0.3, 0.1, -0.2) / refs.bref,
            delcon: vec![1.0; l.mesh.n_controls],
            mach: 0.0,
            xyz_ref: l.file.header.xyz_ref,
            cdref: 0.021,
        };
        let c = refs.cref;
        let d = [0.7 * c, 0.5 * c, -0.4 * c];
        let moved = solved(&l, &base).with_cg_moved(d);
        let v = Vec3::from(moved.vinf);
        let speed = v.length();
        assert!((speed - 1.0).abs() > 1e-3, "{speed}");
        // VINF = (cos a cos b, -sin b, sin a cos b) times the speed.
        let point = OperatingPoint {
            alpha: v.z.atan2(v.x),
            beta: -(v.y / speed).asin(),
            wrot: base.wrot / speed,
            xyz_ref: std::array::from_fn(|k| base.xyz_ref[k] + d[k]),
            ..base.clone()
        };
        let mut new = solved(&l, &point);
        let by = |x: &mut [f64; 3], s: f64| *x = x.map(|y| y * s);
        by(&mut new.vinf, speed);
        by(&mut new.wrot, speed);
        by(&mut new.cftot, speed * speed);
        by(&mut new.cmtot, speed * speed);
        for x in new.cftot_u.iter_mut().chain(&mut new.cmtot_u) {
            by(x, speed);
        }
        for x in new.cftot_d.iter_mut().chain(&mut new.cmtot_d) {
            by(x, speed * speed);
        }
        close(name, &moved, &new);
    }
}

/// The modes with the CG `x` further aft, trimmed by a couple.
fn modes_at(inp: &SysInputs, x: f64) -> Vec<Eigenvalue> {
    let p = inp
        .with_cg_moved([x, 0.0, 0.0])
        .with_moments_held(inp.cmtot);
    let a = sysmat(&p).unwrap().a;
    let modes = eigenmodes(&a, p.parval[ip::VEE], p.bref, p.unitl).unwrap();
    modes.iter().map(|m| m.value).collect()
}

/// The number before `label` in run case 1's ST file.
fn st_value(name: &str, label: &str) -> f64 {
    let path = outputs_dir().join(name).join("st-1.txt");
    let text = std::fs::read_to_string(path).unwrap();
    let line = text.lines().find(|l| l.contains(label)).unwrap();
    line.split_whitespace().next().unwrap().parse().unwrap()
}

#[test]
fn margins_are_the_first_change_and_near_avls_neutral_point() {
    for name in ["plane", "b737"] {
        let l = loaded(name);
        let Outcome::System(case) = session_systems(&l, &[1]).unwrap().remove(0).1 else {
            panic!("{name} trims");
        };
        let inp = case.inputs;
        let (c, xcg) = (inp.cref, inp.parval[ip::XCG]);
        let xnp = st_value(name, "Neutral point");
        let offsets: Vec<f64> = (0..=40).map(|k| f64::from(k) * 0.025 * c).collect();
        let m = cg_margin(&inp, &offsets).unwrap().unwrap();
        assert_eq!(m.value, xcg + m.scale);
        let unstable = |x: f64| modes_at(&inp, x).iter().filter(|e| e.re > 0.0).count();
        let start = unstable(0.0);
        for k in 0..=200 {
            let x = (m.scale - 1e-5 * c) * f64::from(k) / 200.0;
            assert_eq!(unstable(x), start, "{name} {x}");
        }
        for k in 0..=20 {
            let x = m.scale + (1e-5 + 0.001 * f64::from(k)) * c;
            assert_eq!(unstable(x), start + 1, "{name} {x}");
        }
        // The static limit: a real root through zero, a quarter of a
        // thousandth of the chord from the point where AVL's Cma is zero.
        assert_eq!(m.frequency, 0.0);
        assert!(m.destabilizing);
        assert!((m.value - xnp).abs() < 2.5e-4 * c, "{name}: {m:?} {xnp}");
        // From past the limit back: found from the other side.
        let back = cg_margin(&inp, &[0.5 * c, 0.0]).unwrap().unwrap();
        assert!((back.scale - m.scale).abs() < 1e-5 * c, "{back:?} {m:?}");
        assert!(!back.destabilizing);
        // No change before it, and nothing to look at.
        assert_eq!(cg_margin(&inp, &[0.0, 0.9 * m.scale]).unwrap(), None);
        assert_eq!(cg_margin(&inp, &[0.0]).unwrap(), None);
        assert_eq!(cg_margin(&inp, &[]).unwrap(), None);
        let mut still = inp.clone();
        still.parval[ip::MASS] = 0.0;
        let refused = MarginError::State(SensitivitySweepError::Refused {
            index: 0,
            missing: vec![Missing::Mass],
        });
        assert_eq!(cg_margin(&still, &offsets).unwrap_err(), refused);
    }
}

/// T3125: the margin is the change to its own resolution, 1e-6 of Cref: the
/// number of eigenvalues to the right of zero, from AVL's own reduction
/// without its tolerance, changes in the last step before it. With the
/// tolerance a slow real root kept the margin up to 1e-5 of Cref past it.
#[test]
fn margins_are_exact_for_slow_modes() {
    let mut margins = 0;
    for (name, count) in [("plane", 1), ("b737", 1), ("bd", 7), ("vanilla", 5)] {
        let cases: Vec<usize> = (1..=count).collect();
        for (k, outcome) in session_systems(&loaded(name), &cases).unwrap() {
            let Outcome::System(case) = outcome else {
                panic!("{name} {k} trims");
            };
            let inp = case.inputs;
            let growing = |x: f64| {
                let p = inp
                    .with_cg_moved([x, 0.0, 0.0])
                    .with_moments_held(inp.cmtot);
                let rows = sysmat(&p).unwrap().a.map(|r| r.to_vec());
                let values = rg_eigenvalues(&rows).unwrap();
                assert_eq!(values.iter().filter(|v| **v != (0.0, 0.0)).count(), 8);
                values.iter().filter(|v| v.0 > 0.0).count()
            };
            let offsets: Vec<f64> = (0..=40).map(|i| f64::from(i) * 0.025 * inp.cref).collect();
            let m = cg_margin(&inp, &offsets).unwrap().unwrap();
            let (before, after) = (growing(m.scale - 1.001e-6 * inp.cref), growing(m.scale));
            assert_eq!(growing(0.0), before, "{name} {k}: {m:?}");
            assert_ne!(before, after, "{name} {k}: {m:?}");
            assert_eq!(after > before, m.destabilizing, "{name} {k}: {m:?}");
            margins += 1;
        }
    }
    assert_eq!(margins, 14);
}

/// T3833: the mode that turns there, named, against AVL's own list of modes
/// (`eigenmodes` with its tolerance) with the CG a little further: the one whose
/// growth changes its sign, found by its growth and not by its name.
#[test]
fn margins_name_the_mode() {
    let mut seen = Vec::new();
    for (name, count) in [
        ("plane", 1),
        ("b737", 1),
        ("bd", 7),
        ("vanilla", 5),
        ("supra", 5),
    ] {
        let cases: Vec<usize> = (1..=count).collect();
        for (k, outcome) in session_systems(&loaded(name), &cases).unwrap() {
            let Outcome::System(case) = outcome else {
                panic!("{name} {k} trims");
            };
            let inp = case.inputs;
            let c = inp.cref;
            let offsets: Vec<f64> = (0..=40).map(|i| f64::from(i) * 0.025 * c).collect();
            let m = cg_margin(&inp, &offsets).unwrap().unwrap();
            let got = m.mode.unwrap_or_else(|| panic!("{name} {k}: {m:?}"));
            for h in [5e-5, 1e-4, 2e-4] {
                let p = inp
                    .with_cg_moved([m.scale + h * c, 0.0, 0.0])
                    .with_moments_held(inp.cmtot);
                let vee = p.parval[ip::VEE];
                let modes = eigenmodes(&sysmat(&p).unwrap().a, vee, p.bref, p.unitl).unwrap();
                let infos = mode_infos(&modes, vee);
                // Of the modes on the side it went to, with its frequency, the
                // one closest to the axis.
                let turned = |k: &usize| {
                    let e = modes[*k].value;
                    (e.re > 0.0) == m.destabilizing
                        && (e.im != 0.0) == (m.frequency != 0.0)
                        && e.im >= 0.0
                };
                let nearest = (0..modes.len()).filter(turned).min_by(|&a, &b| {
                    let re = |k: usize| modes[k].value.re.abs();
                    re(a).total_cmp(&re(b))
                });
                assert_eq!(infos[nearest.unwrap()].name, got, "{name} {k} {h}: {m:?}");
            }
            seen.push(got);
        }
    }
    // The static limit is one of the phugoid's halves in level flight.
    let of = |n: ModeName| seen.iter().filter(|s| **s == n).count();
    assert_eq!(seen[..3], [ModeName::Phugoid; 3]);
    assert_eq!(seen.len(), 19);
    assert_eq!(
        [ModeName::Phugoid, ModeName::Spiral, ModeName::DutchRoll].map(of),
        [11, 6, 2]
    );
}

fn volar(args: &[&str]) -> std::process::Output {
    assert_cmd::Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(args)
        .output()
        .unwrap()
}

/// T2817: `volar modes --cg-margin` prints the library's margin as a line
/// below each case's table and as the case's `cg_margin` in the JSON, with
/// the rest of both unchanged; plain eigenvalues, the approximate system
/// and the rate terms are refused.
#[test]
fn modes_prints_the_margin() {
    for (name, count) in [("plane", 1), ("b737", 1), ("bd", 7)] {
        let l = loaded(name);
        let file = format!("{name}.avl");
        let cases: Vec<usize> = (1..=count).collect();
        let want: Vec<_> = session_systems(&l, &cases)
            .unwrap()
            .into_iter()
            .map(|(_, o)| match o {
                Outcome::System(cs) => (modes_json::cg_margin(&cs).unwrap(), cs.inputs.cref),
                Outcome::Skipped(why) => panic!("{why:?}"),
            })
            .collect();
        let json = |more: &[&str]| -> serde_json::Value {
            let out = volar(&[&["modes", &file, "--json", "-q"], more].concat());
            assert_eq!(out.status.code(), Some(0));
            serde_json::from_slice(&out.stdout).unwrap()
        };
        let mut v = json(&["--cg-margin"]);
        for (c, (m, cref)) in v["cases"].as_array_mut().unwrap().iter_mut().zip(&want) {
            let m = m.unwrap();
            let got = c.as_object_mut().unwrap().remove("cg_margin").unwrap();
            let bits = |k: &str| got[k].as_f64().unwrap().to_bits();
            assert_eq!(bits("offset"), m.scale.to_bits());
            assert_eq!(bits("offset_cref"), (m.scale / cref).to_bits());
            assert_eq!(bits("xcg"), m.value.to_bits());
            assert_eq!(bits("frequency"), m.frequency.to_bits());
            assert_eq!(got["destabilizing"], m.destabilizing);
            assert_eq!(got["mode"], serde_json::to_value(m.mode).unwrap());
            assert!(got["mode"].is_string(), "{got}");
            assert_eq!(got.as_object().unwrap().len(), 6);
        }
        assert_eq!(v, json(&[]));

        let table = |more: &[&str]| {
            let out = volar(&[&["modes", &file, "--table", "-q"], more].concat());
            assert_eq!(out.status.code(), Some(0));
            String::from_utf8(out.stdout).unwrap()
        };
        let text = table(&["--cg-margin"]);
        let (lines, rest): (Vec<&str>, Vec<&str>) =
            text.lines().partition(|l| l.starts_with("   CG margin: "));
        assert_eq!(lines.len(), count);
        assert_eq!(rest, table(&[]).lines().collect::<Vec<_>>());
        if name == "plane" {
            assert_eq!(
                lines[0],
                "   CG margin: 0.443060 aft (0.4431 Cref), to Xcg = 0.467690; past it the phugoid is unstable"
            );
        }
    }
    for more in [
        &["--cg-margin"][..],
        &["--cg-margin", "--table", "--approximate"],
        &["--cg-margin", "--json", "--rate-terms"],
    ] {
        let out = volar(&[&["modes", "plane.avl"], more].concat());
        assert_eq!(out.status.code(), Some(2), "{more:?}");
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn the_margins_words() {
    let Outcome::System(cs) = session_systems(&loaded("plane"), &[1]).unwrap().remove(0).1 else {
        panic!("plane trims");
    };
    assert_eq!(
        modes_json::cg_margin_text(&cs, None),
        "   CG margin: no change in stability up to one Cref aft\n"
    );
    assert_eq!(
        modes_json::cg_margin_json(&cs, None),
        serde_json::Value::Null
    );
    let m = StabilityMargin {
        scale: 0.25,
        value: 1.5,
        frequency: 0.75,
        destabilizing: false,
        mode: None,
    };
    assert_eq!(
        modes_json::cg_margin_text(&cs, Some(m)),
        "   CG margin: 0.250000 aft (0.2500 Cref), to Xcg = 1.500000; past it one fewer oscillation is unstable\n"
    );
    // T3833: with the mode's name.
    for (mode, destabilizing, past) in [
        (ModeName::Phugoid, true, "the phugoid is unstable"),
        (ModeName::DutchRoll, false, "the Dutch roll is stable"),
    ] {
        let m = StabilityMargin {
            mode: Some(mode),
            destabilizing,
            ..m
        };
        let text = modes_json::cg_margin_text(&cs, Some(m));
        assert!(text.ends_with(&format!("; past it {past}\n")), "{text}");
    }
}
