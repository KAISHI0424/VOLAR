//! T924: MODE's `W` command (`save_command`) on its own, without a flow
//! solver: the default name and the one `D` left, `LOWRIT`'s name up to
//! its first blank, the answers that keep or overwrite a file, `IRUNE`
//! choosing the run cases (none for a case never computed), and a write
//! that fails. The recorded AVL sessions are checked in
//! `crates/volar-aero/tests/mode_w.rs`.

use std::collections::BTreeMap;

use volar_dyn::eigen::{Complex, Eigenvalue, Mode, eig_file};
use volar_dyn::modemenu::{EigFiles, EigFolder, EigSave, ModeSession, ModeStop, save_command};
use volar_dyn::sysmat::NSYS;

/// Files in memory; a name starting with `bad/` cannot be written.
#[derive(Debug, Default)]
struct Memory(BTreeMap<String, String>);

impl EigFiles for Memory {
    fn exists(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    fn write(&mut self, name: &str, text: &str) -> std::io::Result<()> {
        if name.starts_with("bad/") {
            return Err(std::io::Error::other("no folder"));
        }
        self.0.insert(name.to_string(), text.to_string());
        Ok(())
    }
}

fn mode(re: f64, im: f64) -> Mode {
    Mode {
        value: Eigenvalue { re, im },
        vector: [Complex { re: 0.0, im: 0.0 }; NSYS],
    }
}

/// Runs `W` with `input`; returns the text and the result.
fn w(
    s: &mut ModeSession,
    files: &mut Memory,
    nrun: usize,
    input: &[&str],
) -> (String, Result<(), ModeStop>) {
    let mut save = EigSave {
        title: "Test title",
        files,
    };
    let mut out = String::new();
    let r = save_command(
        s,
        nrun,
        "x.avl",
        &mut save,
        &mut input.iter().copied(),
        &mut out,
    );
    (out, r)
}

#[test]
fn names_and_overwrite_answers() {
    let mut s = ModeSession::default();
    let mut files = Memory::default();
    // Default from FILDEF up to its dot; W before N writes the header.
    let (text, r) = w(&mut s, &mut files, 2, &[""]);
    assert_eq!(r, Ok(()));
    assert_eq!(text, " Enter eigenvalue save filename: x.eig\n");
    assert_eq!(
        files.0["x.eig"],
        eig_file("Test title", &[(1, vec![]), (2, vec![])])
    );
    assert_eq!(files.0["x.eig"].lines().count(), 3);
    // Answers starting with N or n keep the file; others overwrite it.
    s.modes = vec![vec![mode(-1.0, 2.0)], vec![mode(-3.0, 0.0)]];
    for (answer, kept) in [
        ("n", true),
        ("No", true),
        ("N", true),
        ("", false),
        ("y", false),
        (" n", false),
        ("x", false),
    ] {
        files.0.insert("x.eig".into(), "old".into());
        let (text, r) = w(&mut s, &mut files, 2, &["", answer]);
        assert_eq!(r, Ok(()));
        let question =
            " Enter eigenvalue save filename: x.eig\n File  x.eig  exists.  Overwrite?  Y\n";
        if kept {
            assert_eq!(
                text,
                format!("{question} Eigenvalues not saved.\n"),
                "{answer:?}"
            );
            assert_eq!(files.0["x.eig"], "old");
        } else {
            assert_eq!(text, question, "{answer:?}");
            assert_eq!(
                files.0["x.eig"],
                eig_file(
                    "Test title",
                    &[
                        (1, vec![Eigenvalue { re: -1.0, im: 2.0 }]),
                        (2, vec![Eigenvalue { re: -3.0, im: 0.0 }])
                    ]
                )
            );
        }
    }
}

#[test]
fn shown_names_and_kept_names() {
    let mut s = ModeSession::default();
    let mut files = Memory::default();
    files.0.insert("my file.eig".into(), "old".into());
    // LOWRIT shows the name up to and with its first blank.
    let (text, r) = w(&mut s, &mut files, 1, &["my file.eig", "n"]);
    assert_eq!(r, Ok(()));
    assert_eq!(
        text,
        " Enter eigenvalue save filename: x.eig\n File  my  exists.  Overwrite?  Y\n Eigenvalues not saved.\n"
    );
    // The typed name is the next default, even after "not saved".
    let (text, r) = w(&mut s, &mut files, 1, &["", "y"]);
    assert_eq!(r, Ok(()));
    assert!(
        text.starts_with(" Enter eigenvalue save filename: my file.eig\n"),
        "{text}"
    );
    // A name starting with a blank is replaced by the default (AVL tests
    // FEVDEF(1:1)), as is D's.
    s.overlay.file = " y.eig".into();
    let (text, r) = w(&mut s, &mut files, 1, &[""]);
    assert_eq!(r, Ok(()));
    assert!(
        text.starts_with(" Enter eigenvalue save filename: x.eig\n"),
        "{text}"
    );
    // A failed write prints nothing and keeps the name.
    let (text, r) = w(&mut s, &mut files, 1, &["bad/z.eig"]);
    assert_eq!(
        (text.as_str(), r),
        (" Enter eigenvalue save filename: x.eig\n", Ok(()))
    );
    assert_eq!(s.overlay.file, "bad/z.eig");
    assert!(!files.0.contains_key("bad/z.eig"));
}

#[test]
fn run_cases_and_missing_input() {
    let mut s = ModeSession {
        modes: vec![
            vec![mode(-1.0, 0.0)],
            vec![],
            vec![mode(-2.0, 1.0), mode(-2.0, -1.0)],
        ],
        ..ModeSession::default()
    };
    let mut files = Memory::default();
    // IRUNE 0: every case of nrun (case 4 never computed, beyond modes).
    assert_eq!(w(&mut s, &mut files, 4, &["all.eig"]).1, Ok(()));
    let e = |re, im| Eigenvalue { re, im };
    assert_eq!(
        files.0["all.eig"],
        eig_file(
            "Test title",
            &[
                (1, vec![e(-1.0, 0.0)]),
                (2, vec![]),
                (3, vec![e(-2.0, 1.0), e(-2.0, -1.0)]),
                (4, vec![])
            ]
        )
    );
    assert_eq!(files.0["all.eig"].lines().count(), 6);
    // IRUNE 3: that case only.
    s.irune = 3;
    assert_eq!(w(&mut s, &mut files, 4, &["three.eig"]).1, Ok(()));
    assert_eq!(
        files.0["three.eig"],
        eig_file("Test title", &[(3, vec![e(-2.0, 1.0), e(-2.0, -1.0)])])
    );
    // The input ends at the name, then at the question.
    let (text, r) = w(&mut s, &mut files, 4, &[]);
    assert_eq!(
        (text.as_str(), r),
        (
            " Enter eigenvalue save filename: three.eig\n",
            Err(ModeStop::InputEnded)
        )
    );
    let (text, r) = w(&mut s, &mut files, 4, &[""]);
    assert_eq!(r, Err(ModeStop::InputEnded));
    assert!(
        text.ends_with(" File  three.eig  exists.  Overwrite?  Y\n"),
        "{text}"
    );
}

#[test]
fn folder_files() {
    let dir = std::env::temp_dir().join(format!("volar-mode-save-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut f = EigFolder(dir.clone());
    assert!(!f.exists("a.eig"));
    f.write("a.eig", "one\n").unwrap();
    assert!(f.exists("a.eig"));
    f.write("a.eig", "2\n").unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("a.eig")).unwrap(), "2\n");
    // A folder is not a file; a missing folder cannot be written.
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    assert!(!f.exists("sub"));
    assert!(f.write("none/b.eig", "x").is_err());
    let _ = std::fs::remove_dir_all(dir);
}
