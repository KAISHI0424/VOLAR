//! T2818: AVL takes the apparent inertia of the air (`APPGET`'s AINER)
//! about the .avl file's origin and adds it to the airplane's inertia about
//! the CG (`SYSMAT`). How much the modes change with it about the CG, as
//! docs/dynamics.md lists, and `volar modes --apparent-about-cg` (T2822).

use volar_cli::dynamics::{
    Loaded, Outcome, apparent_about_cg, session_systems, session_systems_opts,
};
use volar_cli::modes_json::{CaseOptions, CaseSetup, file_cases_json_with};
use volar_dyn::SysInputs;
use volar_dyn::eigen::{Mode, eigenmodes, eigenvalue_change, left_modes};
use volar_dyn::lagterms::with_rate_terms;
use volar_dyn::names::{ModeName, mode_infos};
use volar_dyn::sysmat::{ip, sysmat};
use volar_geom::apparent::{ApparentMass, apparent_mass};
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::{doc_text, runs_dir, test_id};

/// The samples whose run case 1 has modes.
const SAMPLES: [&str; 9] = [
    "plane", "b737", "bd", "bd2", "bdc", "supergee", "supra", "supra0", "suprad",
];

fn loaded(name: &str) -> Loaded {
    let path = &runs_dir().join(format!("{name}.avl"));
    let bytes = std::fs::read(path).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, &runs_dir()).unwrap();
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(
        &std::fs::read(companion_path(path, "run")).unwrap(),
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

/// `APPGET` about the point `c` (geometry units): of the airplane moved so
/// that `c` is the origin.
fn apparent_about(l: &Loaded, c: [f64; 3]) -> ApparentMass {
    moved_apparent(&l.mesh, l.length_unit(), c)
}

/// [`apparent_about`] of any lattice's strips.
fn moved_apparent(mesh: &Mesh, unitl: f64, c: [f64; 3]) -> ApparentMass {
    let mut mesh = mesh.clone();
    for s in &mut mesh.strips {
        s.le.x -= c[0];
        s.le.y -= c[1];
        s.le.z -= c[2];
    }
    apparent_mass(&mesh, unitl)
}

/// Run case 1's inputs of SYSMAT.
fn inputs(l: &Loaded) -> SysInputs {
    match session_systems(l, &[1]).unwrap().remove(0).1 {
        Outcome::System(s) => s.inputs,
        Outcome::Skipped(why) => panic!("{why:?}"),
    }
}

fn modes(inp: &SysInputs) -> Vec<Mode> {
    let a = sysmat(inp).unwrap().a;
    eigenmodes(&a, inp.parval[ip::VEE], inp.bref, inp.unitl).unwrap()
}

/// `inp`'s CG in geometry units.
fn cg(inp: &SysInputs) -> [f64; 3] {
    std::array::from_fn(|k| inp.parval[ip::XCG + k])
}

/// The inertia about `c` plus the one about `-c` is twice the one about the
/// origin plus twice the apparent mass carried by `c`: `[c]x M [c]x^T`. The
/// mass itself doesn't depend on the point, and about the origin it is
/// AVL's, bit for bit.
#[test]
fn the_moved_inertia_follows_the_parallel_axis_rule() {
    for name in SAMPLES {
        let l = loaded(name);
        let zero = apparent_mass(&l.mesh, l.length_unit());
        assert_eq!(apparent_about(&l, [0.0; 3]), zero, "{name}");
        for c in [[3.0, 0.0, 0.0], [0.0, -2.0, 0.5], [1.3, 0.7, -2.2]] {
            let (p, m) = (apparent_about(&l, c), apparent_about(&l, c.map(|x| -x)));
            assert_eq!((p.mass, m.mass), (zero.mass, zero.mass), "{name}");
            let x = [[0.0, -c[2], c[1]], [c[2], 0.0, -c[0]], [-c[1], c[0], 0.0]];
            let l2 = l.length_unit() * l.length_unit();
            for i in 0..3 {
                for j in 0..3 {
                    let mut carried = 0.0;
                    for a in 0..3 {
                        for b in 0..3 {
                            carried += x[i][a] * zero.mass[a][b] * x[j][b] * l2;
                        }
                    }
                    let (got, want) = (
                        p.inertia[i][j] + m.inertia[i][j],
                        2.0 * (zero.inertia[i][j] + carried),
                    );
                    let peak =
                        (0..3).fold(0.0, |s: f64, k| s.max(p.inertia[k][k]).max(m.inertia[k][k]));
                    assert!(
                        (got - want).abs() <= 1e-12 * peak,
                        "{name} {c:?} {i}{j}: {got} {want}"
                    );
                }
            }
        }
    }
}

/// How far `m` is from the nearest of `others`, over its own size, in
/// percent, and that mode.
fn change<'a>(m: &Mode, others: &'a [Mode]) -> (f64, &'a Mode) {
    let d = |n: &Mode| (n.value.re - m.value.re).hypot(n.value.im - m.value.im);
    let n = others
        .iter()
        .min_by(|p, q| d(p).total_cmp(&d(q)))
        .expect("modes");
    (100.0 * d(n) / m.value.re.hypot(m.value.im), n)
}

/// docs/dynamics.md's table: run case 1's modes with the air's inertia
/// about the CG instead of the origin. Every mode's change is its
/// first-order one (`w^H dA v`) to 15 percent of it, and the short period's is the
/// largest except on plane, whose origin is next to its CG.
#[test]
fn the_modes_with_the_inertia_about_the_cg() {
    let mut rows = Vec::new();
    for name in SAMPLES {
        let l = loaded(name);
        let inp = inputs(&l);
        assert_eq!(
            inp.ainer,
            apparent_mass(&l.mesh, l.length_unit()).inertia,
            "{name}"
        );
        let moved = SysInputs {
            ainer: apparent_about(&l, cg(&inp)).inertia,
            ..inp.clone()
        };
        let (before, after) = (modes(&inp), modes(&moved));
        assert_eq!(before.len(), after.len(), "{name}");
        let infos = mode_infos(&before, inp.parval[ip::VEE]);
        let (a, b) = (sysmat(&inp).unwrap().a, sysmat(&moved).unwrap().a);
        let da = std::array::from_fn(|i| std::array::from_fn(|j| b[i][j] - a[i][j]));
        let left = left_modes(&a, &before).unwrap();
        let of = |n: ModeName| {
            let k = infos.iter().position(|i| i.name == n).expect("named");
            change(&before[k], &after).0
        };
        let mut largest: f64 = 0.0;
        for (m, w) in before.iter().zip(&left) {
            let size = m.value.re.hypot(m.value.im);
            let first = eigenvalue_change(m, w, &da);
            let first = 100.0 * first.re.hypot(first.im) / size;
            let (exact, _) = change(m, &after);
            assert!(
                (first - exact).abs() <= 0.15 * exact + 1e-6,
                "{name}: {exact} {first}"
            );
            largest = largest.max(exact);
        }
        let (short, dutch) = (of(ModeName::ShortPeriod), of(ModeName::DutchRoll));
        assert_eq!(largest == short, name != "plane", "{name}");
        let rho = inp.parval[ip::RHO];
        rows.push(format!(
            "| {name} | {:.1} % | {:.1} % | {short:.2} % | {dutch:.2} % |",
            100.0 * inp.ainer[1][1] * rho / inp.parval[ip::IXX + 1],
            100.0 * moved.ainer[1][1] * rho / inp.parval[ip::IXX + 1],
        ));
    }
    let doc = doc_text("docs/dynamics.md");
    let table = rows.join("\n");
    assert!(
        doc.contains(&format!("|---|---|---|---|---|\n{table}\n")),
        "{table}"
    );
}

/// T2824, docs/dynamics.md's second table: what each surface of the b737
/// (its image with it) adds to the inertia about the origin beyond the one
/// about the CG, over the airplane's own about the same axis. The surfaces'
/// shares add up to the whole.
#[test]
fn the_shift_of_each_surface() {
    let l = loaded("b737");
    let inp = inputs(&l);
    let c = cg(&inp);
    let shift = |mesh: &Mesh| -> [f64; 3] {
        let about = [[0.0; 3], c].map(|p| moved_apparent(mesh, l.length_unit(), p).inertia);
        std::array::from_fn(|k| about[0][k][k] - about[1][k][k])
    };
    let own: [f64; 3] = std::array::from_fn(|k| inp.parval[ip::IXX + k]);
    let percent = |s: [f64; 3]| -> [f64; 3] {
        std::array::from_fn(|k| 100.0 * s[k] * inp.parval[ip::RHO] / own[k])
    };
    let whole = percent(shift(&l.mesh));
    let (mut rows, mut sum) = (Vec::new(), [0.0; 3]);
    let row = |name: &str, p: [f64; 3]| {
        // The CG is only a little above the origin: nothing to list in roll.
        assert!(p[0].abs() < 0.05, "{name}: {}", p[0]);
        format!("| {name} | {:.1} % | {:.1} % |", p[1], p[2])
    };
    let mut at = 0;
    for s in &l.file.surfaces {
        let mut mesh = l.mesh.clone();
        let n = 1 + usize::from(s.y_duplicate.is_some());
        let strips = l.mesh.surface_strips(at).start..l.mesh.surface_strips(at + n - 1).end;
        at += n;
        mesh.strips = l.mesh.strips[strips].to_vec();
        let part = percent(shift(&mesh));
        sum = std::array::from_fn(|k| sum[k] + part[k]);
        rows.push(row(&s.name, part));
    }
    assert_eq!(at, l.mesh.surfaces.len());
    for k in 0..3 {
        let peak = whole.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        assert!(
            (sum[k] - whole[k]).abs() <= 1e-12 * peak,
            "{sum:?} {whole:?}"
        );
    }
    rows.push(row("all", whole));
    let table = rows.join("\n");
    assert!(
        doc_text("docs/dynamics.md").contains(&format!("|---|---|---|\n{table}\n")),
        "{table}"
    );
}

/// `volar modes ... --case 1 ARGS` in `dir`: its output, stderr empty.
fn volar_modes(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(["modes", "-q", "--case", "1"])
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success() && err.is_empty(), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

/// `--json`'s object.
fn json(dir: &std::path::Path, args: &[&str]) -> serde_json::Value {
    let mut all = vec!["--json"];
    all.extend(args);
    serde_json::from_str(&volar_modes(dir, &all)).unwrap()
}

/// The eigenvalues of `--json`'s only case.
fn values(v: &serde_json::Value) -> Vec<(f64, f64)> {
    let list = v["cases"][0]["eigenvalues"].as_array().unwrap();
    let f = |x: &serde_json::Value| x.as_f64().unwrap();
    list.iter().map(|e| (f(&e["re"]), f(&e["im"]))).collect()
}

/// The largest difference of two cases' eigenvalues over the largest
/// eigenvalue's size (round-off in the matrix moves b737's slow spiral, a
/// hundredth of its roll mode, by as much as the others).
fn apart(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    assert_eq!(a.len(), b.len());
    let peak = a.iter().fold(0.0, |w: f64, p| w.max(p.0.hypot(p.1)));
    a.iter()
        .zip(b)
        .fold(0.0, |w: f64, (p, q)| w.max((p.0 - q.0).hypot(p.1 - q.1)))
        / peak
}

/// With the option the modes are those of the inertia about the CG, in
/// every output and in the library; without it nothing changes.
#[test]
fn the_option_takes_the_inertia_about_the_cg() {
    let dir = runs_dir();
    for name in ["plane", "b737", "supra"] {
        let l = loaded(name);
        let inp = inputs(&l);
        let moved = SysInputs {
            ainer: apparent_about(&l, cg(&inp)).inertia,
            ..inp.clone()
        };
        let avl = format!("{name}.avl");
        let on = json(&dir, &[&avl, "--apparent-about-cg"]);
        let off = json(&dir, &[&avl]);
        assert_eq!(on["apparent_about_cg"], true);
        assert!(off.get("apparent_about_cg").is_none());
        for (v, inp) in [(&off, &inp), (&on, &moved)] {
            let mut want: Vec<_> = modes(inp).iter().map(|m| m.value).collect();
            want.sort_by(|p, q| p.re.total_cmp(&q.re).then(q.im.total_cmp(&p.im)));
            let want: Vec<_> = want.iter().map(|v| (v.re, v.im)).collect();
            assert!(apart(&want, &values(v)) < 1e-9, "{name}");
        }
        let path = dir.join(&avl);
        let setup = CaseSetup {
            apparent_about_cg: true,
            ..CaseSetup::default()
        };
        let lib = file_cases_json_with(&path, &[1], &CaseOptions::default(), &setup).unwrap();
        assert_eq!(lib[0].as_ref().unwrap().0, on["cases"][0], "{name}");
        // The table says so below the modes; its rows are the JSON's.
        let table = volar_modes(&dir, &[&avl, "--table", "--apparent-about-cg"]);
        let line =
            "   the air's apparent inertia is about the CG (AVL's is about the file's origin)\n";
        assert!(table.ends_with(line), "{table}");
        assert!(!volar_modes(&dir, &[&avl, "--table"]).contains("apparent"));
    }
}

/// With the rate terms, whose moments the inertia divides, the system is
/// the one built from the moved inputs.
#[test]
fn the_rate_terms_see_the_moved_inertia() {
    let l = loaded("plane");
    let systems = session_systems_opts(&l, &[1], false, true).unwrap();
    let Outcome::System(before) = systems[0].1.clone() else {
        panic!("modes")
    };
    let Outcome::System(after) = apparent_about_cg(&l, systems).remove(0).1 else {
        panic!("modes")
    };
    let moved = SysInputs {
        ainer: apparent_about(&l, cg(&before.inputs)).inertia,
        ..before.inputs.clone()
    };
    let want = with_rate_terms(
        &sysmat(&moved).unwrap(),
        &moved,
        &before.rate_terms.unwrap(),
    )
    .unwrap();
    for (p, q) in after.system.a.iter().flatten().zip(want.a.iter().flatten()) {
        assert!((p - q).abs() <= 1e-12 * q.abs().max(1.0), "{p} {q}");
    }
    assert_ne!(before.system.a, after.system.a);
}

/// `--locus`'s last column names the system, so that files can be joined.
#[test]
fn the_locus_file_names_the_system() {
    let dir = std::env::temp_dir().join(format!("volar-about-cg-locus-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let plane = runs_dir().join("plane.avl").display().to_string();
    for (args, system) in [
        (&["--apparent-about-cg"][..], "full+apparent-about-cg"),
        (
            &["--apparent-about-cg", "--rate-terms"][..],
            "full+rate-terms+apparent-about-cg",
        ),
    ] {
        let mut all = vec![plane.as_str(), "--locus", "l.csv", "--force"];
        all.extend(args);
        volar_modes(&dir, &all);
        let text = std::fs::read_to_string(dir.join("l.csv")).unwrap();
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("case,sigma,omega,system"));
        assert!(lines.clone().count() > 3 && lines.all(|l| l.ends_with(&format!(",{system}"))));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The b737 with every surface, the reference point and the CG moved by the
/// same distance is the same airplane: its modes stay the same with the
/// inertia about the CG, and AVL's do not.
#[test]
fn only_the_inertia_about_the_cg_forgets_where_the_file_starts() {
    let here = runs_dir();
    let dir = std::env::temp_dir().join(format!("volar-about-cg-moved-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(&here).unwrap() {
        let f = f.unwrap();
        if f.path().is_file() {
            std::fs::copy(f.path(), dir.join(f.file_name())).unwrap();
        }
    }
    let read = |f: &str| {
        let b = std::fs::read(here.join(f)).unwrap();
        String::from_utf8_lossy(&b).replace("\r\n", "\n")
    };
    let (avl, run) = (read("b737.avl"), read("b737.run"));
    let at = |v: &serde_json::Value| values(v);
    let (off, on) = (["b737.avl"], ["b737.avl", "--apparent-about-cg"]);
    let (avl_modes, cg_modes) = (at(&json(&here, &off)), at(&json(&here, &on)));
    for dx in [100.0, -250.0] {
        // The number line after each TRANSLATE and the one of Xref.
        let (mut out, mut next, mut moved) = (String::new(), false, 0);
        for line in avl.lines() {
            if next && !line.starts_with('#') {
                let v: Vec<f64> = line
                    .split_whitespace()
                    .map(|x| x.parse().unwrap())
                    .collect();
                out += &format!("{} {} {}\n", v[0] + dx, v[1], v[2]);
                (next, moved) = (false, moved + 1);
            } else {
                next |= line.starts_with("TRANSLATE") || line.starts_with("#Xref");
                out += &format!("{line}\n");
            }
        }
        assert_eq!(moved, 1 + avl.matches("\nSURFACE").count(), "{dx}");
        assert!(!avl.contains("\nBODY"));
        std::fs::write(dir.join("b737.avl"), out).unwrap();
        let old = " X_cg      =   65.2686     Lunit";
        assert!(run.contains(old));
        let new = format!(" X_cg      =   {}     Lunit", 65.2686 + dx);
        std::fs::write(dir.join("b737.run"), run.replace(old, &new)).unwrap();
        let far = apart(&cg_modes, &at(&json(&dir, &on)));
        assert!(far < 1e-9, "{dx}: {far}");
        let far = apart(&avl_modes, &at(&json(&dir, &off)));
        assert!(far > 0.1, "{dx}: {far}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The approximate system has no apparent mass, and the CG margin moves the
/// CG alone.
#[test]
fn it_stands_alone() {
    let path = runs_dir().join("plane.avl");
    let margin = CaseOptions {
        cg_margin: true,
        ..CaseOptions::default()
    };
    for (approximate, o) in [(true, CaseOptions::default()), (false, margin)] {
        let setup = CaseSetup {
            apparent_about_cg: true,
            approximate,
            ..CaseSetup::default()
        };
        assert_eq!(
            file_cases_json_with(&path, &[1], &o, &setup).unwrap_err(),
            "the apparent inertia about the CG can't go with approximate or the CG margin"
        );
    }
}
