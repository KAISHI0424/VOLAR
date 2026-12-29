//! T1456 (Kaishi's choice, 2026-12-20): every `--polars` read honours the
//! side file's `swept` line. On a copy of b737 (a swept wing) with one
//! table on every section: `volar solve --polars swept.polars --json` trims
//! run case 1 as `trim_case_with_polars` does with the same file as
//! b737.polars (simple sweep theory on) to 1e-12; without the line the
//! numbers differ; no "ignored" note is printed; every polar command runs
//! with the swept file.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_aero::polar::{case_polars_swept, trim_case_with_polars};
use volar_aero::{AxisOptions, Prepared, TRIM_ITERATIONS, TrimOptions};
use volar_geom::mesh::Mesh;

const TABLE: &str = "re,mach,alpha,cl,cd,cm\n\
     1e6,0,-8,-0.6,0.0105,-0.045\n1e6,0,0,0.25,0.0062,-0.05\n1e6,0,12,1.45,0.017,-0.05\n\
     1e8,0,-8,-0.6,0.007,-0.045\n1e8,0,0,0.25,0.004,-0.05\n1e8,0,12,1.45,0.011,-0.05\n";

/// [`whole`]'s folder with two vortices along each chord (T2725): the
/// commands and the library are compared on the same model, whose solve then
/// takes a tenth of the time.
fn b737(test: &str) -> PathBuf {
    let d = whole(test);
    let text = std::fs::read_to_string(d.join("b737.avl")).unwrap();
    let coarse = volar_testdata::with_chordwise(&text, 2);
    std::fs::write(d.join("b737.avl"), coarse).unwrap();
    d
}

/// b737 copied into a fresh folder with section.csv, plain.polars (every
/// section on it) and swept.polars (the same with the `swept` line). With b737's own
/// vortices, for the tests of its numbers.
fn whole(test: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-polars-swept-{}-{test}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let src = volar_testdata::sample_path("b737.avl");
    for e in std::fs::read_dir(src.parent().unwrap()).unwrap() {
        let p = e.unwrap().path();
        let n = p.file_name().unwrap().to_string_lossy().into_owned();
        if n.starts_with("b737") {
            std::fs::copy(&p, d.join(&n)).unwrap();
        }
    }
    std::fs::write(d.join("section.csv"), TABLE).unwrap();
    let case = volar_io::case::load(&d.join("b737.avl")).unwrap();
    let mut lines = String::new();
    for s in &case.avl.surfaces {
        for k in 1..=s.sections.len() {
            lines.push_str(&format!("{}, {k}, section.csv\n", s.name));
        }
    }
    std::fs::write(d.join("plain.polars"), &lines).unwrap();
    std::fs::write(d.join("swept.polars"), format!("swept\n{lines}")).unwrap();
    d
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn json(out: &Output) -> serde_json::Value {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn close(got: f64, want: f64, what: &str) {
    assert!(
        (got - want).abs() <= 1e-12 * want.abs().max(1e-3),
        "{what}: {got} vs {want}"
    );
}

/// b737 with `swept.polars` copied to b737.polars, as the library reads
/// it (T1472): its case, mesh, swept session (`PolarSession::for_case`),
/// prepared setup at run case 1 and that case's constraints.
struct Swept {
    case: volar_io::case::Case,
    mesh: Mesh,
    session: volar_aero::polar::PolarSession,
    prep: Prepared,
    run: volar_aero::exec::RunConstraints,
    deldes: Vec<f64>,
}

impl Swept {
    fn new(d: &Path) -> Self {
        std::fs::copy(d.join("swept.polars"), d.join("b737.polars")).unwrap();
        let path = d.join("b737.avl");
        let case = volar_io::case::load(&path).unwrap();
        let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
        let mesh = Mesh::from_avl(&case.avl, d, latin1).unwrap();
        let session = volar_aero::polar::PolarSession::for_case(&case, &mesh, 0)
            .unwrap()
            .unwrap();
        assert!(session.sweep_cos.is_some());
        let run =
            volar_aero::case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
        let prep = Prepared::new(&case.avl, &mesh, run.mach, run.xyz_ref, run.xyz_ref).unwrap();
        let deldes = vec![0.0; mesh.n_designs];
        Self {
            case,
            mesh,
            session,
            prep,
            run,
            deldes,
        }
    }

    /// Run case 1 trimmed by the session from a fresh start (every
    /// variable zero, as `volar solve` trims it).
    fn trim(&self) -> volar_aero::Trimmed {
        let start = volar_aero::OperatingPoint {
            alpha: 0.0,
            beta: 0.0,
            wrot: volar_geom::Vec3::ZERO,
            delcon: vec![0.0; self.mesh.n_controls],
            mach: self.run.mach,
            xyz_ref: self.run.xyz_ref,
            cdref: self.run.cdref,
        };
        self.session
            .trim(
                &self.prep,
                &self.case.avl,
                &self.mesh,
                &self.run.icon,
                &self.run.conval,
                &start,
                &self.deldes,
                TRIM_ITERATIONS,
                AxisOptions::default(),
                TrimOptions::default(),
            )
            .unwrap()
            .0
    }
}

#[test]
fn solve_honours_the_swept_line() {
    let d = b737("solve");
    let swept = volar(
        &d,
        &["solve", "b737.avl", "--polars", "swept.polars", "--json"],
    );
    let plain = volar(
        &d,
        &["solve", "b737.avl", "--polars", "plain.polars", "--json"],
    );
    for out in [&swept, &plain] {
        assert!(
            !String::from_utf8_lossy(&out.stderr).contains("swept line"),
            "no note"
        );
    }
    let (s, p) = (json(&swept), json(&plain));
    let total = |v: &serde_json::Value, k: &str| v["cases"][0]["totals"][k].as_f64().unwrap();
    assert!((total(&s, "CDvis") - total(&p, "CDvis")).abs() > 1e-3);

    // The library's trim of run case 1 with swept.polars as b737.polars.
    std::fs::copy(d.join("swept.polars"), d.join("b737.polars")).unwrap();
    let path = d.join("b737.avl");
    let case = volar_io::case::load(&path).unwrap();
    assert!(case_polars_swept(&case).unwrap());
    let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
    let mesh = Mesh::from_avl(&case.avl, &d, latin1).unwrap();
    let run =
        volar_aero::case_constraints(&case.run, &case.avl.header, mesh.n_controls, 0).unwrap();
    let prep = Prepared::new(&case.avl, &mesh, run.mach, run.xyz_ref, run.xyz_ref).unwrap();
    let t = trim_case_with_polars(
        &prep,
        &case,
        &mesh,
        0,
        AxisOptions::default(),
        TrimOptions::default(),
        &vec![0.0; mesh.n_designs],
        TRIM_ITERATIONS,
    )
    .unwrap();
    close(total(&s, "CDvis"), t.solution.totals.cdv, "CDvis");
    let alpha = s["cases"][0]["state"]["alpha"].as_f64().unwrap();
    close(alpha, t.point.alpha.to_degrees(), "alpha");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn every_polar_command_runs_with_the_swept_file() {
    let d = b737("commands");
    for args in [
        &["trim", "b737.avl", "--polars", "swept.polars"][..],
        &["derivs", "b737.avl", "--polars", "swept.polars"],
        &["loads", "b737.avl", "--polars", "swept.polars", "--json"],
        &[
            "grid",
            "b737.avl",
            "--polars",
            "swept.polars",
            "--vary",
            "alpha=0:4:2",
        ],
        &["modes", "b737.avl", "--polars", "swept.polars"],
    ] {
        let out = volar(&d, args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!String::from_utf8_lossy(&out.stderr).contains("swept line"));
    }
    std::fs::remove_dir_all(d).unwrap();
}

/// T1457: `volar polars --polars swept.polars` gives the same JSON as with
/// the file copied to b737.polars (only the `polars` name differs), and
/// differs from the plain file's.
#[test]
fn polars_given_with_the_flag_sweep_like_name_polars() {
    let d = whole("polars");
    let sweep = |side: Option<&str>| {
        let mut args = vec!["polars", "b737.avl", "--alpha", "0,4", "--json"];
        if let Some(s) = side {
            args.extend(["--polars", s]);
        }
        let mut v = json(&volar(&d, &args));
        v["polars"] = serde_json::Value::Null;
        v
    };
    let given = sweep(Some("swept.polars"));
    let plain = sweep(Some("plain.polars"));
    std::fs::copy(d.join("swept.polars"), d.join("b737.polars")).unwrap();
    let beside = sweep(None);
    assert_eq!(given, beside);
    assert_ne!(given, plain);
    // The clamp notes come from the swept lookups too: at alpha 4 two
    // nacelle strips ask past the table's largest cl only when swept.
    let note = |side: &str| {
        let out = volar(
            &d,
            &["polars", "b737.avl", "--polars", side, "--alpha", "0,4"],
        );
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let cl = "at alpha 4: section polars read past their tables' edges (lift coefficient on strips 98, 103;";
    assert!(note("swept.polars").contains(cl));
    assert!(!note("plain.polars").contains("lift coefficient"));
    std::fs::remove_dir_all(d).unwrap();
}

/// T1459: every JSON output made with `--polars` holds `swept`, true for
/// the swept side file and false for the plain one (and `volar polars
/// --json` always).
#[test]
fn json_outputs_say_whether_the_polars_were_swept() {
    let d = b737("json");
    for args in [
        &["solve", "b737.avl", "--json"][..],
        &["trim", "b737.avl", "--json"],
        &["derivs", "b737.avl", "--json"],
        &["hinge", "b737.avl", "--json"],
        &["shear", "b737.avl", "--json"],
        &["loads", "b737.avl", "--json"],
        &["grid", "b737.avl", "--json", "--vary", "alpha=0:2:2"],
        &["modes", "b737.avl", "--json"],
        &[
            "response",
            "b737.avl",
            "--json",
            "--control",
            "elevator",
            "--step",
            "1",
            "--time",
            "1",
        ],
        &["bode", "b737.avl", "--json", "--control", "elevator"],
        &["locus", "b737.avl", "--json", "--speed", "200:240:2"],
        &["polars", "b737.avl", "--json", "--alpha", "0"],
    ] {
        for (side, want) in [("swept.polars", true), ("plain.polars", false)] {
            let mut a = args.to_vec();
            a.extend(["--polars", side]);
            let v = json(&volar(&d, &a));
            assert_eq!(v["swept"], want, "{a:?}");
        }
    }
    std::fs::remove_dir_all(d).unwrap();
}

/// T1460: `volar check --polars FILE --solve` on b737: the summary line
/// names the sweep for the swept file only, and the run case passes as it
/// does in `volar solve --polars` with the same file.
#[test]
fn check_solve_on_b737_names_the_sweep() {
    let d = b737("check");
    for (side, summary) in [
        (
            "swept.polars",
            "b737.avl: solved 1 run case, with simple sweep theory, 0 failed, 0 warnings\n",
        ),
        (
            "plain.polars",
            "b737.avl: solved 1 run case, 0 failed, 0 warnings\n",
        ),
    ] {
        let checked = volar(&d, &["check", "b737.avl", "--polars", side, "--solve"]);
        let solved = volar(&d, &["solve", "b737.avl", "--polars", side, "-q"]);
        assert_eq!(checked.status.code(), Some(0), "{side}");
        assert_eq!(solved.status.code(), checked.status.code(), "{side}");
        let out = String::from_utf8_lossy(&checked.stdout);
        assert!(out.ends_with(summary), "{side}: {out}");
        assert_eq!(
            out.matches("simple sweep theory on (swept)").count(),
            usize::from(side == "swept.polars")
        );
    }
    std::fs::remove_dir_all(d).unwrap();
}

/// T1462: `volar check --json` reports the line as its polars object's
/// `swept` (T1437); `--solve` refuses `--json`, so docs/cli-json.md says a
/// script reads `swept` there and the text summary names the solve's sweep.
#[test]
fn check_json_reports_the_line_and_solve_is_text_only() {
    let d = b737("check-json");
    let v = json(&volar(
        &d,
        &["check", "b737.avl", "--polars", "swept.polars", "--json"],
    ));
    assert_eq!(v["polars"]["swept"], true);
    let both = volar(
        &d,
        &[
            "check",
            "b737.avl",
            "--polars",
            "swept.polars",
            "--solve",
            "--json",
        ],
    );
    assert_eq!(
        both.status.code(),
        Some(2),
        "clap refuses --solve with --json"
    );
    let page = volar_testdata::doc_text("docs/cli-json.md").replace('\n', " ");
    assert!(page.contains(
        "which every command reading the file uses, T1456; `--solve` is text only and names it in its summary line, T1458"
    ));
    std::fs::remove_dir_all(d).unwrap();
}

/// T1463: docs/polars.md's b737 numbers are `volar solve --json`'s CDvis
/// for the swept and the plain side file, to five decimals.
#[test]
fn polars_doc_b737_numbers_are_the_solves() {
    let d = whole("doc");
    let cdvis = |side: &str| {
        let v = json(&volar(
            &d,
            &["solve", "b737.avl", "--polars", side, "--json"],
        ));
        v["cases"][0]["totals"]["CDvis"].as_f64().unwrap()
    };
    let (s, p) = (cdvis("swept.polars"), cdvis("plain.polars"));
    let page = volar_testdata::doc_text("docs/polars.md").replace('\n', " ");
    let want = format!("trims run case 1 to CDvis {s:.5}, against {p:.5} with the same file");
    assert!(page.contains(&want), "{want}");
    std::fs::remove_dir_all(d).unwrap();
}

/// T1467: `volar polars --polars swept.polars --wave-drag 0.87 --json` on
/// b737: each strip's `mach` is the run case's times the strip's
/// quarter-chord sweep cosine (the plain file's is the run case's), and
/// the swept wing's lower normal Mach numbers leave no wave drag at alpha
/// 8, where the plain file has some.
#[test]
fn polars_swept_strips_carry_the_normal_mach_number() {
    let d = whole("mach");
    let run = |side: &str| {
        json(&volar(
            &d,
            &[
                "polars",
                "b737.avl",
                "--polars",
                side,
                "--wave-drag",
                "0.87",
                "--alpha",
                "0,8",
                "--json",
            ],
        ))
    };
    let (s, p) = (run("swept.polars"), run("plain.polars"));
    let path = d.join("b737.avl");
    let case = volar_io::case::load(&path).unwrap();
    let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
    let mesh = Mesh::from_avl(&case.avl, &d, latin1).unwrap();
    let mach = 0.7;
    for alpha in [&s["alphas"][1], &p["alphas"][1]] {
        assert_eq!(alpha["alpha"], 8.0);
    }
    for (j, strip) in s["alphas"][1]["strips"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let c = volar_aero::polar::quarter_chord_sweep_cos(&mesh.strips[j]);
        assert_eq!(
            strip["mach"].as_f64().unwrap().to_bits(),
            (mach * c).to_bits(),
            "strip {}",
            j + 1
        );
    }
    for strip in p["alphas"][1]["strips"].as_array().unwrap() {
        assert_eq!(strip["mach"], mach);
    }
    assert_eq!(s["alphas"][1]["cdw"], 0.0);
    assert!(p["alphas"][1]["cdw"].as_f64().unwrap() > 0.0);
    std::fs::remove_dir_all(d).unwrap();
}

/// T1468: `volar solve --polars swept.polars --wave-drag 0.75 --json` on
/// b737: the case's `cdw` and trimmed alpha equal the library's swept
/// session (`PolarSession::for_case` with the file as b737.polars, Lock's
/// wave drag at kappa 0.75) trimmed from a fresh start, then
/// `PolarSession::wave_drag_share` there, to 1e-12.
#[test]
fn solve_swept_wave_drag_share_is_the_sessions() {
    use volar_aero::polar::WaveDrag;
    let d = b737("cdw");
    let v = json(&volar(
        &d,
        &[
            "solve",
            "b737.avl",
            "--polars",
            "swept.polars",
            "--wave-drag",
            "0.75",
            "--json",
        ],
    ));
    let cdw = v["cases"][0]["cdw"].as_f64().unwrap();
    assert!(cdw > 1e-4, "{cdw}");
    let mut b = Swept::new(&d);
    b.session.polars.wave_drag = Some(WaveDrag::new(&b.case.avl, &b.mesh, &d, 0.75).unwrap());
    let trimmed = b.trim();
    let alpha = v["cases"][0]["state"]["alpha"].as_f64().unwrap();
    close(alpha, trimmed.point.alpha.to_degrees(), "alpha");
    let share = b
        .session
        .wave_drag_share(&b.prep, &b.case.avl, &b.mesh, &trimmed.point, &b.deldes)
        .unwrap();
    close(cdw, share, "cdw");
    std::fs::remove_dir_all(d).unwrap();
}

/// T1469: `volar grid --polars swept.polars --vary alpha=0:4:3 --json` on
/// b737: each row's CL and CD equal the library's swept session
/// (`PolarSession::for_case` with the file as b737.polars) solved at the
/// row's state, to 1e-12; the plain file's rows differ.
#[test]
fn grid_rows_are_the_swept_sessions_solves() {
    use volar_aero::OperatingPoint;
    let d = b737("grid");
    let grid = |side: &str| {
        json(&volar(
            &d,
            &[
                "grid",
                "b737.avl",
                "--polars",
                side,
                "--vary",
                "alpha=0:4:3",
                "--json",
            ],
        ))
    };
    let (s, p) = (grid("swept.polars"), grid("plain.polars"));
    let b = Swept::new(&d);
    let f = |v: &serde_json::Value| v.as_f64().unwrap();
    let rows = s["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (row, plain) in rows.iter().zip(p["rows"].as_array().unwrap()) {
        let w = row["wrot"].as_array().unwrap();
        let point = OperatingPoint {
            alpha: f(&row["alpha"]),
            beta: f(&row["beta"]),
            wrot: volar_geom::Vec3::new(f(&w[0]), f(&w[1]), f(&w[2])),
            delcon: row["delcon"].as_array().unwrap().iter().map(f).collect(),
            mach: b.run.mach,
            xyz_ref: b.run.xyz_ref,
            cdref: b.run.cdref,
        };
        let sol = b
            .session
            .solve(&b.prep, &b.case.avl, &b.mesh, &point, &b.deldes)
            .unwrap();
        close(f(&row["outputs"]["CL"]), sol.totals.loads.cl, "CL");
        close(f(&row["outputs"]["CD"]), sol.totals.loads.cd, "CD");
        assert!((f(&plain["outputs"]["CD"]) - f(&row["outputs"]["CD"])).abs() > 1e-4);
    }
    std::fs::remove_dir_all(d).unwrap();
}

/// T1470: `volar modes --polars swept.polars --json` on b737 trims run
/// case 1 where the library's swept session trims it (alpha to 1e-12),
/// and its eigenvalues differ from the plain file's.
#[test]
fn modes_trim_with_the_swept_polars() {
    let d = b737("modes");
    let modes = |side: &str| {
        json(&volar(
            &d,
            &["modes", "b737.avl", "--polars", side, "--json"],
        ))
    };
    let (s, p) = (modes("swept.polars"), modes("plain.polars"));
    assert_ne!(s["cases"][0]["eigenvalues"], p["cases"][0]["eigenvalues"]);
    let trimmed = Swept::new(&d).trim();
    let alpha = s["cases"][0]["state"]["alpha"].as_f64().unwrap();
    close(alpha, trimmed.point.alpha.to_degrees(), "alpha");
    std::fs::remove_dir_all(d).unwrap();
}

/// T1471: `volar loads --polars swept.polars --json` on b737: every strip's
/// viscous load equals the library's swept session's
/// (`PolarSession::loads`) at the session's trimmed state, to 1e-12 of
/// the largest; the plain file's differ.
#[test]
fn loads_viscous_forces_are_the_swept_sessions() {
    use volar_aero::loads::Load;
    let d = b737("loads");
    let viscous = |side: &str| -> Vec<[f64; 3]> {
        let v = json(&volar(
            &d,
            &["loads", "b737.avl", "--polars", side, "--json"],
        ));
        assert_eq!(v["q"], 1.0);
        v["loads"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|l| l["kind"] == "viscous")
            .map(|l| {
                let f = l["force"].as_array().unwrap();
                [0, 1, 2].map(|i| f[i].as_f64().unwrap())
            })
            .collect()
    };
    let (s, p) = (viscous("swept.polars"), viscous("plain.polars"));
    assert_ne!(s, p);
    let b = Swept::new(&d);
    let trimmed = b.trim();
    let want: Vec<[f64; 3]> = b
        .session
        .loads(&b.prep, &b.mesh, &trimmed.point, &b.deldes)
        .unwrap()
        .into_iter()
        .filter_map(|l| match l {
            Load::Viscous(v) => Some([v.force.x, v.force.y, v.force.z]),
            _ => None,
        })
        .collect();
    assert_eq!(s.len(), want.len());
    assert!(!want.is_empty());
    let peak = want.iter().flatten().fold(0.0f64, |m, x| m.max(x.abs()));
    for (j, (got, want)) in s.iter().zip(&want).enumerate() {
        for i in 0..3 {
            assert!(
                (got[i] - want[i]).abs() <= 1e-12 * peak,
                "viscous load {j}, component {i}: {} vs {}",
                got[i],
                want[i]
            );
        }
    }
    std::fs::remove_dir_all(d).unwrap();
}

/// T1473: docs/polars-method.md's Tests section names this file and each command
/// it cross-checks.
#[test]
fn polars_doc_lists_the_swept_checks() {
    let page = volar_testdata::doc_text("docs/polars-method.md");
    let tests = &page[page.find("\n## Tests\n").expect("Tests section")..];
    let para = tests
        .split("\n\n")
        .find(|p| p.contains("polars_swept_cli.rs"))
        .expect("a paragraph naming polars_swept_cli.rs")
        .replace('\n', " ");
    for cmd in ["solve", "grid", "modes", "loads", "polars", "check"] {
        assert!(para.contains(&format!("`volar {cmd}")), "{cmd}");
    }
    assert!(para.contains("--wave-drag"));
}

/// T1474: `volar locus --polars swept.polars --speed 240:260:3 --json` on
/// b737 holds, at the run case's own speed (250), the eigenvalues of
/// `volar modes --polars swept.polars` (bit for bit: the same trim and
/// system); `volar response` with the swept file differs from the plain
/// file's.
#[test]
fn locus_and_response_use_the_swept_system() {
    let d = b737("locus");
    let f = |v: &serde_json::Value| v.as_f64().unwrap();
    let locus = json(&volar(
        &d,
        &[
            "locus",
            "b737.avl",
            "--polars",
            "swept.polars",
            "--speed",
            "240:260:3",
            "--json",
        ],
    ));
    let modes = json(&volar(
        &d,
        &["modes", "b737.avl", "--polars", "swept.polars", "--json"],
    ));
    let series = &locus["series"];
    assert_eq!(series["velocity"][1], 250.0);
    let mut at_250: Vec<(u64, u64)> = (1..=8)
        .map(|i| {
            let re = f(&series[format!("re{i}")][1]);
            let im = f(&series[format!("im{i}")][1]);
            (re.to_bits(), im.to_bits())
        })
        .collect();
    let mut want: Vec<(u64, u64)> = modes["cases"][0]["eigenvalues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (f(&e["re"]).to_bits(), f(&e["im"]).to_bits()))
        .collect();
    at_250.sort_unstable();
    want.sort_unstable();
    assert_eq!(at_250, want);
    let response = |side: &str| {
        json(&volar(
            &d,
            &[
                "response",
                "b737.avl",
                "--polars",
                side,
                "--control",
                "elevator",
                "--step",
                "1",
                "--time",
                "1",
                "--json",
            ],
        ))["series"]
            .clone()
    };
    assert_ne!(response("swept.polars"), response("plain.polars"));
    std::fs::remove_dir_all(d).unwrap();
}

/// T1475: `volar derivs --polars swept.polars --json` on b737: CLa, CDa
/// and Cma equal central differences (+-0.01 degree) of `volar grid`'s CL,
/// CD and Cm about the trimmed state (alpha and elevator of `volar solve
/// --json`), to 1e-6 relative, so the swept lookups' slopes reach the
/// derivatives; the plain file's CDa differs.
#[test]
fn derivs_slopes_match_the_swept_grid() {
    let d = b737("derivs");
    let f = |v: &serde_json::Value| v.as_f64().unwrap();
    let solved = json(&volar(
        &d,
        &["solve", "b737.avl", "--polars", "swept.polars", "--json"],
    ));
    let case = &solved["cases"][0];
    let alpha = f(&case["state"]["alpha"]);
    let elevator = case["controls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "elevator")
        .map(|c| f(&c["deflection"]))
        .unwrap();
    let h = 0.01;
    let vary_alpha = format!("alpha={}:{}:3", alpha - h, alpha + h);
    let vary_elevator = format!("elevator={elevator}:{elevator}:2");
    let grid = json(&volar(
        &d,
        &[
            "grid",
            "b737.avl",
            "--polars",
            "swept.polars",
            "--vary",
            &vary_alpha,
            "--vary",
            &vary_elevator,
            "--json",
        ],
    ));
    let rows = grid["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    let (lo, hi) = (&rows[0]["outputs"], &rows[5]["outputs"]);
    let step = f(&rows[5]["alpha"]) - f(&rows[0]["alpha"]);
    let derivs = |side: &str| {
        json(&volar(
            &d,
            &["derivs", "b737.avl", "--polars", side, "--json"],
        ))["cases"][0]["derivatives"]
            .clone()
    };
    let der = derivs("swept.polars");
    for (key, out) in [("CLa", "CL"), ("CDa", "CD"), ("Cma", "Cm")] {
        let fd = (f(&hi[out]) - f(&lo[out])) / step;
        let got = f(&der[key]);
        assert!((fd - got).abs() <= 1e-6 * got.abs(), "{key}: {got} vs {fd}");
    }
    let plain = derivs("plain.polars");
    assert!((f(&plain["CDa"]) - f(&der["CDa"])).abs() > 1e-4);
    std::fs::remove_dir_all(d).unwrap();
}

/// T1476: `volar hinge --polars swept.polars --json` on b737: every
/// control's `chinge` equals the library's swept session solved at its own
/// trimmed state (`Solution::hinges`), to 1e-12 of the largest; `volar
/// hinge` and `volar shear` with the swept file differ from the plain
/// file's (another trimmed state).
#[test]
fn hinge_and_shear_use_the_swept_trim() {
    let d = b737("hinge");
    let f = |v: &serde_json::Value| v.as_f64().unwrap();
    let run =
        |cmd: &str, side: &str| json(&volar(&d, &[cmd, "b737.avl", "--polars", side, "--json"]));
    let hinge = run("hinge", "swept.polars");
    assert_ne!(hinge, run("hinge", "plain.polars"));
    assert_ne!(run("shear", "swept.polars"), run("shear", "plain.polars"));
    let b = Swept::new(&d);
    let trimmed = b.trim();
    let sol = b
        .session
        .solve(&b.prep, &b.case.avl, &b.mesh, &trimmed.point, &b.deldes)
        .unwrap();
    let got: Vec<f64> = hinge["cases"][0]["hinges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| f(&h["chinge"]))
        .collect();
    assert_eq!(got.len(), sol.hinges.len());
    let peak = sol.hinges.iter().fold(0.0f64, |m, h| m.max(h.value.abs()));
    assert!(peak > 1e-3);
    for (g, h) in got.iter().zip(&sol.hinges) {
        assert!((g - h.value).abs() <= 1e-12 * peak, "{g} vs {}", h.value);
    }
    std::fs::remove_dir_all(d).unwrap();
}

/// T1477: `volar run b737.run --polars swept.polars --json` gives
/// `volar solve b737.avl --polars swept.polars --json`'s cases (the same
/// swept trim), and differs from the plain file's.
#[test]
fn run_uses_the_swept_polars_as_solve_does() {
    let d = b737("run");
    let run = |side: &str| json(&volar(&d, &["run", "b737.run", "--polars", side, "--json"]));
    let solve = json(&volar(
        &d,
        &[
            "solve",
            "b737.avl",
            "--polars",
            "swept.polars",
            "--case",
            "all",
            "--json",
        ],
    ));
    let swept = run("swept.polars");
    assert_eq!(swept["cases"], solve["cases"]);
    assert_eq!(swept["swept"], true);
    assert_ne!(swept["cases"], run("plain.polars")["cases"]);
    std::fs::remove_dir_all(d).unwrap();
}

/// T1478: `volar solve --polars swept.polars --karman-tsien --json` on
/// b737 trims where the library's swept session with `karman_tsien` set
/// trims (alpha and CDvis to 1e-12): the two options combine, the
/// Karman-Tsien rule taken at each strip's swept Mach number.
#[test]
fn karman_tsien_combines_with_the_sweep() {
    let d = b737("kt");
    let f = |v: &serde_json::Value| v.as_f64().unwrap();
    let solve = |side: &str| {
        json(&volar(
            &d,
            &[
                "solve",
                "b737.avl",
                "--polars",
                side,
                "--karman-tsien",
                "--json",
            ],
        ))
    };
    let v = solve("swept.polars");
    assert_eq!(v["karman_tsien"], true);
    assert_ne!(v["cases"], solve("plain.polars")["cases"]);
    let mut b = Swept::new(&d);
    b.session.polars.karman_tsien = true;
    let trimmed = b.trim();
    let case = &v["cases"][0];
    close(
        f(&case["state"]["alpha"]),
        trimmed.point.alpha.to_degrees(),
        "alpha",
    );
    close(
        f(&case["totals"]["CDvis"]),
        trimmed.solution.totals.cdv,
        "CDvis",
    );
    std::fs::remove_dir_all(d).unwrap();
}

/// T1461: a text listing solved with swept polars opens with one line
/// naming the side file and the sweep; the same listing with plain
/// polars, and without polars, has no such line (AVL's listing from its
/// first line). `volar derivs` equals `volar solve --listing st` byte for
/// byte with the line, `--case all` prints it once, and `--output` writes
/// it too.
#[test]
fn swept_listings_name_the_sweep() {
    let d = b737("listing");
    let out = |args: &[&str]| {
        let o = volar(&d, args);
        assert_eq!(
            o.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    let header = "Section polars: swept.polars (simple sweep theory)\n";
    let swept = out(&["solve", "b737.avl", "--polars", "swept.polars"]);
    let plain = out(&["solve", "b737.avl", "--polars", "plain.polars"]);
    let none = out(&["solve", "b737.avl"]);
    let body = swept.strip_prefix(header).expect("the header line first");
    assert!(!body.contains("Section polars"));
    let first = |t: &str| t.lines().next().unwrap().to_string();
    assert_eq!(first(body), first(&none));
    assert_eq!(first(&plain), first(&none));
    assert!(!plain.contains("Section polars") && !none.contains("Section polars"));
    // The sweep changes the numbers, not the listing's shape.
    assert_ne!(body, plain);
    assert_eq!(body.lines().count(), plain.lines().count());
    let derivs = out(&["derivs", "b737.avl", "--polars", "swept.polars"]);
    let st = out(&[
        "solve",
        "b737.avl",
        "--polars",
        "swept.polars",
        "--listing",
        "st",
    ]);
    assert_eq!(derivs, st);
    assert!(derivs.starts_with(header));
    let plain_derivs = out(&["derivs", "b737.avl", "--polars", "plain.polars"]);
    assert!(!plain_derivs.contains("Section polars"));
    let all = out(&[
        "solve",
        "b737.avl",
        "--polars",
        "swept.polars",
        "--case",
        "all",
    ]);
    assert!(all.starts_with(header));
    assert_eq!(all.matches("Section polars").count(), 1);
    out(&[
        "solve",
        "b737.avl",
        "--polars",
        "swept.polars",
        "--output",
        "listing.txt",
    ]);
    assert_eq!(
        std::fs::read_to_string(d.join("listing.txt")).unwrap(),
        swept
    );
    std::fs::remove_dir_all(d).unwrap();
}

/// T1481: `volar modes --table` and `volar locus` with the swept file open
/// with T1461's line (locus as a `#` comment, like its table's own head),
/// and `volar modes`' eigenvalues hold it in their second line (T2631); with plain polars the outputs carry no
/// such line, and the rest is the same shape. `volar response` stays a
/// bare CSV.
#[test]
fn modes_and_locus_name_the_sweep() {
    let d = b737("modes-header");
    let out = |args: &[&str]| {
        let o = volar(&d, args);
        assert_eq!(
            o.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    let header = "Section polars: swept.polars (simple sweep theory)\n";
    for extra in [&[][..], &["--table"]] {
        let run = |side: &str| {
            let mut a = vec!["modes", "b737.avl", "--polars", side];
            a.extend_from_slice(extra);
            out(&a)
        };
        let (swept, plain) = (run("swept.polars"), run("plain.polars"));
        // T2631: the eigenvalue text keeps AVL's three header lines.
        let body = if extra.is_empty() {
            assert_eq!(
                swept.lines().nth(1),
                Some(&*format!("# {}", header.trim_end()))
            );
            swept.replacen(&format!("# {header}"), "# \n", 1)
        } else {
            swept
                .strip_prefix(header)
                .expect("the header line first")
                .to_string()
        };
        assert!(!plain.contains("Section polars"), "{extra:?}");
        assert_eq!(swept.matches("Section polars").count(), 1, "{extra:?}");
        assert_eq!(body.lines().count(), plain.lines().count(), "{extra:?}");
        assert_ne!(body, plain, "{extra:?}");
    }
    let locus = |side: &str| {
        out(&[
            "locus",
            "b737.avl",
            "--polars",
            side,
            "--speed",
            "200:240:2",
        ])
    };
    let (swept, plain) = (locus("swept.polars"), locus("plain.polars"));
    let body = swept
        .strip_prefix(&format!("# {header}"))
        .expect("the comment line first");
    assert!(body.starts_with("# root locus over"));
    assert!(plain.starts_with("# root locus over"));
    assert_eq!(body.lines().count(), plain.lines().count());
    let response = out(&[
        "response",
        "b737.avl",
        "--polars",
        "swept.polars",
        "--control",
        "elevator",
        "--step",
        "1",
    ]);
    assert!(!response.contains("Section polars"));
    std::fs::remove_dir_all(d).unwrap();
}

/// T1483: `volar modes --eig` with the swept file names it in the second
/// header line, the one AVL leaves blank, so AVL's reader (EIGINP, which
/// skips three lines) still finds the same eigenvalues; a line more would
/// be a read error. The file is the text output, byte for byte, with
/// swept (T2631) and with plain polars.
#[test]
fn the_eigenvalue_file_names_the_sweep() {
    let d = b737("modes-eig-header");
    let run = |side: &str| {
        let o = volar(
            &d,
            &[
                "modes", "b737.avl", "--polars", side, "--eig", "b737.eig", "--force",
            ],
        );
        assert_eq!(o.status.code(), Some(0), "{side}");
        let eig = std::fs::read_to_string(d.join("b737.eig")).unwrap();
        (String::from_utf8(o.stdout).unwrap(), eig)
    };
    let line = "Section polars: swept.polars (simple sweep theory)\n";
    let (text, eig) = run("swept.polars");
    assert_eq!(eig, text);
    assert_eq!(
        eig.lines().nth(1).unwrap(),
        format!("# {}", line.trim_end())
    );
    let body = &eig.replacen(&format!("# {line}"), "# \n", 1);
    assert_ne!(&eig, body);
    // AVL's reader: the same numbers as without the words.
    let read = |t: &str| volar_dyn::eigen::read_eig_file(t).unwrap();
    let data = read(&eig);
    assert!(!data.read_error);
    assert!(data.runs[0].len() >= 8, "{data:?}");
    assert_eq!(data, read(body));
    // A fourth header line would stop it before the first number.
    let four = read(&format!("# {line}{body}"));
    assert!(four.read_error && four.runs.iter().all(Vec::is_empty));
    let (text, eig) = run("plain.polars");
    assert_eq!(eig, text);
    std::fs::remove_dir_all(d).unwrap();
}

/// T1493: docs/polars.md's "Choosing the Reynolds numbers to run" gives
/// b737's range too: the strips with a polar (one table per section, the
/// swept side file above) of run case 1, as `volar solve --json` reports
/// it in `re_range`, both numbers as the page prints them.
#[test]
fn polars_page_gives_b737s_range() {
    let d = b737("re-range");
    let v = json(&volar(
        &d,
        &["solve", "b737.avl", "--polars", "swept.polars", "--json"],
    ));
    let range = &v["cases"][0]["re_range"];
    let (lo, hi) = (range[0].as_f64().unwrap(), range[1].as_f64().unwrap());
    let page = volar_testdata::doc_text("docs/polars.md")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    // The page's two numbers after "the strips run from".
    let at = page
        .find("the strips run from Re ")
        .expect("docs/polars.md: b737's range");
    let words: Vec<&str> = page[at..].split_whitespace().collect();
    let num = |w: &str| w.trim_end_matches([';', ',', '.']).to_string();
    let (plo, phi) = (num(words[5]), num(words[8]));
    if volar_testdata::GLIBC_MATH {
        // As printed, digit for digit.
        assert_eq!(
            (plo.as_str(), phi.as_str()),
            (lo.to_string().as_str(), hi.to_string().as_str())
        );
    } else {
        // The sweep angle's cosine comes from the system's libm.
        for (p, x) in [(&plo, lo), (&phi, hi)] {
            let p: f64 = p.parse().unwrap();
            assert!((p - x).abs() <= 1e-12 * x, "{p} vs {x}");
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}
