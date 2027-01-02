//! T3864: what the VS Code extension writes into new files, as `volar check`
//! sees it: the starter sweep, the started section polars file, the airfoil
//! files and (T3871) the new mass file. None of them may start with a warning.
//! (The keyword snippets of the `.avl` files are read in volar-lsp's
//! completion.rs; the extension has no template of a run file.)

use std::path::Path;
use std::process::Command;

use volar_testdata::{runs_dir, test_id, workspace_root};

/// The exit code and both streams of `volar check ARGS` in `dir`.
fn check(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .arg("check")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

/// A folder with a copy of every sample file of AVL's.
fn samples(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-editor-files-{tag}-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for entry in std::fs::read_dir(runs_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, dir.join(path.file_name().unwrap())).unwrap();
        }
    }
    dir
}

/// The samples that `volar check` loads, by name without `.avl`, sorted.
fn models(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().into_string().unwrap();
            name.strip_suffix(".avl").map(str::to_string)
        })
        .collect();
    names.sort();
    names.retain(|n| check(dir, &[&format!("{n}.avl")]).0 == Some(0));
    names
}

#[test]
fn the_starter_sweep_of_every_sample_checks_without_a_warning() {
    let dir = samples("sweep");
    let page = workspace_root().join("crates/volar-lsp/tests/sweep/starter.sweep.toml");
    let starter = std::fs::read_to_string(page).unwrap().replace("\r\n", "\n");
    let mut trimmed = Vec::new();
    let names = models(&dir);
    assert!(names.len() > 40, "{names:?}");
    for name in &names {
        let file = format!("{name}.sweep.toml");
        std::fs::write(dir.join(&file), starter.replace("vanilla", name)).unwrap();
        let (code, out, err) = check(&dir, &[&file]);
        assert_eq!(code, Some(0), "{name}: {err}");
        assert!(
            out.starts_with(&format!("{file}: sweep file OK, 8 points\n")),
            "{out}"
        );
        // Only what the sweep does with a trim of the run case, no complaint.
        let note = "volar check: note: Run case 1 trims alpha; at each point the sweep sets \
                    alpha directly instead, so that trim is dropped.\n";
        if err == note {
            trimmed.push(name.as_str());
        } else {
            assert_eq!(err, "", "{name}");
        }
    }
    let want = "b737 bd bd2 bdc greff plane supergee supra0 suprad vanilla w";
    assert_eq!(trimmed.join(" "), want);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_started_polars_file_changes_nothing_of_the_check() {
    let dir = samples("polars");
    let mut started = 0;
    for name in models(&dir) {
        let model = format!("{name}.avl");
        let bytes = std::fs::read(dir.join(&model)).unwrap();
        let avl = volar_io::avl::parse_avl(&volar_io::text::decode(&bytes).text).unwrap();
        if avl.surfaces.is_empty() {
            continue;
        }
        let side = format!("{name}.polars");
        let text = volar_lsp::side_file::start_text(&avl, &model);
        std::fs::write(dir.join(&side), text).unwrap();
        let without = check(&dir, &[&model]);
        assert_eq!(check(&dir, &[&model, "--polars", &side]), without, "{name}");
        started += 1;
    }
    assert!(started > 40, "{started}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The program's exit code and output (its messages after it) in `dir`.
fn volar(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_volar"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    (out.status.code(), text(&out.stdout) + &text(&out.stderr))
}

#[test]
fn a_new_mass_file_checks_without_a_warning_and_changes_no_force() {
    let dir = samples("mass");
    let names = models(&dir);
    let (mut own, mut made) = (Vec::new(), 0);
    for name in &names {
        let (model, mass) = (format!("{name}.avl"), format!("{name}.mass"));
        // As if the samples that have one had none.
        let _ = std::fs::remove_file(dir.join(&mass));
        let read = |file: &str| {
            let bytes = std::fs::read(dir.join(file)).ok()?;
            Some(volar_io::text::decode(&bytes).text.into_owned())
        };
        let (avl, run) = (read(&model).unwrap(), read(&format!("{name}.run")));
        let got = volar_lsp::new_mass::mass_file(&dir.join(&model), &avl, run.as_deref(), "ft");
        let of_run = got["run"].is_string();
        let forces = of_run.then(|| volar(&dir, &["solve", "-q", &model]));
        std::fs::write(dir.join(&mass), got["text"].as_str().unwrap()).unwrap();
        let (code, out, err) = check(&dir, &[&model]);
        assert_eq!(code, Some(0), "{name}: {err}");
        let line = out.lines().find(|l| l.starts_with(&mass));
        assert!(
            line.unwrap().ends_with(", 1 item, 0 warnings"),
            "{name}: {out}"
        );
        if let Some(forces) = forces {
            assert_eq!(forces.0, Some(0), "{name}");
            assert_eq!(volar(&dir, &["solve", "-q", &model]), forces, "{name}");
            let (code, text) = volar(&dir, &["modes", "-q", &model]);
            assert_eq!(code, Some(0), "{name}: {text}");
            assert!(!text.contains("NaN"), "{name}: {text}");
            own.push(name.as_str());
        } else {
            made += 1;
        }
    }
    let want = "b737 bd bd2 bdc plane supergee supra supra0 suprad vanilla";
    assert_eq!(own.join(" "), want);
    assert_eq!(made, names.len() - 10);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn made_up_masses_fly() {
    // Models without a run case of their own mass, at a speed for their size.
    let dir = samples("fly");
    for (name, speed) in [("sample", "30"), ("test", "20"), ("allegro", "60")] {
        let model = format!("{name}.avl");
        let _ = std::fs::remove_file(dir.join(format!("{name}.mass")));
        let avl = std::fs::read(dir.join(&model)).unwrap();
        let avl = volar_io::text::decode(&avl).text.into_owned();
        let got = volar_lsp::new_mass::mass_file(&dir.join(&model), &avl, None, "ft");
        let text = got["text"].as_str().unwrap();
        std::fs::write(dir.join(format!("{name}.mass")), text).unwrap();
        // What "add the mass file's values" gives a run case.
        let file = volar_io::mass::parse_mass(text);
        use volar_io::run::tables::Parameter::*;
        let wanted = [Gravity, Density, Mass, Ixx, Iyy, Izz, XCg, YCg, ZCg];
        let mut run = format!(
            "\n Run case  1:  a\n\n alpha -> alpha = 2.0\n beta -> beta = 0.0\n pb/2V -> pb/2V = 0.0\n \
             qc/2V -> qc/2V = 0.0\n rb/2V -> rb/2V = 0.0\n velocity = {speed}\n"
        );
        for c in volar_io::avl::parse_avl(&avl).unwrap().control_names() {
            run += &format!(" {c} -> {c} = 0.0\n");
        }
        for (p, v) in volar_io::run::mass::given_by(&file, &wanted) {
            run += &format!(" {} = {v}\n", String::from_utf8_lossy(&p.name()).trim_end());
        }
        std::fs::write(dir.join(format!("{name}.run")), run).unwrap();
        let (_, out, err) = check(&dir, &[&model]);
        assert!(!err.contains("mass"), "{name}: {out}{err}");
        let (code, text) = volar(&dir, &["modes", "-q", &model]);
        assert_eq!(code, Some(0), "{name}: {text}");
        let modes = text
            .lines()
            .filter(|l| l.trim_start().starts_with("1 "))
            .count();
        assert!(modes == 8 && !text.contains("NaN"), "{name}: {text}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_airfoil_file_loads_without_a_warning() {
    let dir = std::env::temp_dir().join(format!("volar-editor-files-naca-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for digits in ["0001", "0012", "2412", "4440", "23012", "23112"] {
        for closed in [false, true] {
            let mut volar = Command::new(env!("CARGO_BIN_EXE_volar"));
            volar.args(["airfoil", digits, "--force", "-o", "s.dat"]);
            if closed {
                volar.arg("--closed-te");
            }
            assert!(volar.current_dir(&dir).output().unwrap().status.success());
            let section = "0 1 0.0\nAFILE\ns.dat\n";
            let text = format!(
                "T\n0\n0 0 0\n2 1 2\n0 0 0\nSURFACE\nW\n8 1 12 1\nSECTION\n0 -1 {section}SECTION\n0 1 {section}"
            );
            std::fs::write(dir.join("m.avl"), text).unwrap();
            let (code, out, err) = check(&dir, &["m.avl"]);
            assert_eq!((code, err.as_str()), (Some(0), ""), "{digits}");
            assert!(out.ends_with(", 0 warnings\n"), "{digits}: {out}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
