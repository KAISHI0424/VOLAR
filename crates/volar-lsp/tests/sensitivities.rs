//! T3377: `volar/sweepSensitivities` without the `volar` program, and with
//! programs that never end or say nothing in its place. What the real
//! program answers is tested in crates/volar-cli/tests/lsp_sensitivities.rs.

use serde_json::json;
use volar_lsp::sensitivities::{Asked, Stop, answer};

fn asked(cli: Option<&std::path::Path>) -> Asked {
    // Not a file on disk: the text is run from a copy beside it.
    let dir = std::env::temp_dir().join(format!(
        "volar-lsp-sensitivities-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Asked {
        cli: cli.map(Into::into),
        path: dir.join("s.sweep.toml"),
        text: "[sweep]\n".into(),
        paths: Vec::new(),
    }
}

/// Nothing is left in the folder, which is removed.
fn clean(a: &Asked) {
    std::fs::remove_dir(a.path.parent().unwrap()).unwrap();
}

#[test]
fn without_the_program_the_answer_says_so() {
    let a = asked(None);
    assert_eq!(
        answer(&a, &Stop::default()),
        Some(json!({"sensitivities": null, "error": volar_lsp::run::NO_CLI}))
    );
    let mut a = asked(None);
    a.cli = Some(a.path.with_file_name("no-program"));
    let said = answer(&a, &Stop::default()).unwrap();
    let error = said["error"].as_str().unwrap();
    assert!(error.starts_with("can't run ") && error.contains("no-program"));
    // One that was stopped before it began has no answer.
    let stop = Stop::default();
    stop.stop();
    assert_eq!(answer(&a, &stop), None);
    clean(&a);
}

#[cfg(unix)]
mod with_scripts {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    /// `asked` with a shell script as the program.
    fn script(body: &str) -> (Asked, std::path::PathBuf) {
        let mut a = asked(None);
        let file = std::env::temp_dir().join(format!(
            "volar-lsp-sensitivities-{}.sh",
            volar_testdata::test_id()
        ));
        std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        a.cli = Some(file.clone());
        (a, file)
    }

    #[test]
    fn a_stop_ends_a_program_that_would_go_on() {
        // Its process id, then ten minutes in the same process.
        let (a, file) = script("echo $$ > \"$0.pid\"\nexec sleep 600");
        let pid = file.with_extension("sh.pid");
        let stop = Stop::default();
        let started = Instant::now();
        let run = std::thread::spawn({
            let (a, stop) = (a.clone(), stop.clone());
            move || answer(&a, &stop)
        });
        let id = loop {
            match std::fs::read_to_string(&pid) {
                Ok(id) if id.ends_with('\n') => break id,
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        assert!(!run.is_finished());
        stop.stop();
        assert_eq!(run.join().unwrap(), None);
        assert!(started.elapsed() < Duration::from_mins(5));
        // The process is gone, not only left behind.
        let alive = std::process::Command::new("sh")
            .args(["-c", &format!("kill -0 {} 2>/dev/null", id.trim())])
            .status()
            .unwrap();
        assert!(!alive.success());
        for f in [file, pid] {
            std::fs::remove_file(f).unwrap();
        }
        clean(&a);
    }

    /// Both outputs are read at once, so a program that fills one before it
    /// writes the other ends; and one without a word is told of.
    #[test]
    fn long_and_empty_outputs() {
        let (a, file) = script("head -c 300000 /dev/zero | tr '\\0' x >&2\necho '{\"paths\": []}'");
        assert_eq!(
            answer(&a, &Stop::default()),
            Some(json!({"sensitivities": {"paths": []}, "error": null}))
        );
        std::fs::remove_file(file).unwrap();
        clean(&a);
        let (a, file) = script("exit 3");
        let error = format!("{} gave no answer", file.display());
        assert_eq!(
            answer(&a, &Stop::default()),
            Some(json!({"sensitivities": null, "error": error}))
        );
        std::fs::remove_file(file).unwrap();
        clean(&a);
    }
}
