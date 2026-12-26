//! T3213: model files that start with a byte order mark, as Windows'
//! programs save them. AVL reads UTF-8's mark as text and nothing of a
//! UTF-16 file; what it makes of each file of `tests/data/marks` is
//! recorded there (`plane-marks.log`, which `replay.rs` replays). Here:
//! `volar check` names the mark, at its place, and says what it does.

use std::path::{Path, PathBuf};

use volar_testdata::workspace_root;

fn marks() -> PathBuf {
    workspace_root().join("tests/data/marks")
}

fn volar(args: &[&str]) -> (i32, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(marks())
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
    (
        out.status.code().unwrap(),
        text(out.stdout),
        text(out.stderr),
    )
}

const TITLE: &str = "expected a number, found 'Marked'; the file starts with a UTF-8 byte order \
                     mark, so AVL takes line 1 for the title: save it without one";
const UTF8: &str = "the file starts with a UTF-8 byte order mark, which AVL reads as text of its \
                    first line: save it without one";
const UTF16: &str = "the file is UTF-16 text (Windows PowerShell's > and Notepad's \"UTF-16\" \
                     write it), which AVL can't read: save it as UTF-8 without a byte order mark";
const POINT: &str = "airfoil file foil.dat starts with a UTF-8 byte order mark, so AVL takes its \
                     first line of numbers for a name and leaves that point out: save it without \
                     one";

/// The lines of `volar check`'s two streams that hold a warning or an error.
fn found(name: &str) -> (i32, Vec<String>) {
    let (code, out, err) = volar(&["check", name]);
    let mark = |l: &&str| l.contains(": warning: ") || l.contains(": error: ");
    let lines = out.lines().chain(err.lines()).filter(mark);
    (code, lines.map(str::to_string).collect())
}

#[test]
fn check_names_the_mark_of_each_file() {
    for (name, code, want) in [
        (
            "comment.avl",
            1,
            vec![format!("comment.avl:2:1: error: {TITLE}")],
        ),
        ("wide.avl", 1, vec![format!("wide.avl:2:1: error: {UTF16}")]),
        (
            "title.avl",
            0,
            vec![
                format!("title.avl:1: warning: {UTF8}"),
                format!("title.mass:1: warning: {UTF8}"),
                format!("title.run:1: warning: {UTF8}"),
            ],
        ),
        (
            "note.avl",
            0,
            vec![
                format!("note.mass:1: warning: {UTF8}"),
                "note.mass:1: warning: bad data line ignored: expected a number, found \
                 '\u{feff}#'"
                    .to_string(),
                format!("note.run:1: warning: {UTF8}"),
            ],
        ),
        (
            "foil.avl",
            0,
            vec![
                format!("foil.avl:12: warning: {POINT}"),
                format!("foil.avl:16: warning: {POINT}"),
            ],
        ),
        (
            "widemass.avl",
            0,
            vec![format!("widemass.mass:1: warning: {UTF16}")],
        ),
    ] {
        let mut want = want;
        let (got_code, mut got) = found(name);
        want.sort();
        got.sort();
        assert_eq!((got_code, got), (code, want), "{name}");
    }
    let (code, got) = found("widerun.avl");
    assert_eq!(code, 0);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0], format!("widerun.run:1: warning: {UTF16}"));
    assert!(got[1].starts_with("widerun.run:2: error: not a number: "));
    let (code, got) = found("widefoil.avl");
    assert_eq!((code, got.len()), (0, 2), "{got:?}");
    let why = format!("(line 2, column 1: {UTF16} (AVL: File READ error))");
    for (line, k) in got.iter().zip([12, 16]) {
        assert_eq!(
            *line,
            format!(
                "widefoil.avl:{k}: warning: airfoil file not found: widefoil.dat {why}; AVL 3.52 \
                 uses its default zero-camber airfoil"
            )
        );
    }
}

/// The same files without their marks: nothing is said, and the marked
/// title and run file change no number, the marked airfoil does.
#[test]
fn the_files_without_their_marks() {
    let dir = std::env::temp_dir().join(format!("volar-marks-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(marks()).unwrap() {
        let f = f.unwrap().path();
        let bytes = std::fs::read(&f).unwrap();
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        std::fs::write(dir.join(f.file_name().unwrap()), bytes).unwrap();
    }
    let path = |d: &Path, n: &str| d.join(n).display().to_string();
    for name in ["comment.avl", "title.avl", "note.avl", "foil.avl"] {
        let (code, got) = found(&path(&dir, name));
        assert_eq!((code, got), (0, vec![]), "{name}");
    }
    let lift = |d: &Path, n: &str| -> f64 {
        let (code, out, err) = volar(&["solve", &path(d, n), "--json"]);
        assert_eq!(code, 0, "{n}: {err}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        v["cases"][0]["totals"]["CL"].as_f64().unwrap()
    };
    for name in ["title.avl", "note.avl"] {
        assert_eq!(lift(&marks(), name), lift(&dir, name), "{name}");
    }
    let (marked, whole) = (lift(&marks(), "foil.avl"), lift(&dir, "foil.avl"));
    assert!((marked - whole).abs() > 0.1, "{marked} {whole}");
    let _ = std::fs::remove_dir_all(&dir);
}
