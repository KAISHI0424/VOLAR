//! T3864: what the VS Code extension writes into new files, as `volar check`
//! sees it: the starter sweep, the started section polars file and the airfoil
//! files. None of them may start with a warning. (The keyword snippets of the
//! `.avl` files are read in volar-lsp's completion.rs; the extension has no
//! template of a mass or run file.)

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
                "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n8 1 12 1\nSECTION\n0 0 {section}SECTION\n0 1 {section}"
            );
            std::fs::write(dir.join("m.avl"), text).unwrap();
            let (code, out, err) = check(&dir, &["m.avl"]);
            assert_eq!((code, err.as_str()), (Some(0), ""), "{digits}");
            assert!(out.ends_with(", 0 warnings\n"), "{digits}: {out}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
