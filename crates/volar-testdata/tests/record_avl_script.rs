//! T3204: tools/record_avl.sh, which feeds the reference AVL a keystroke file,
//! on shell scripts in place of AVL and of xvfb-run. Linux only, as AVL's
//! recordings are.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};
use volar_testdata::{test_id, workspace_root, write_program};

/// Stands in for AVL: tells its process id, what it was started with and each
/// line it reads, quits at `quit`, stops with code 2 at `fail`, and at the end
/// of the lines asks again for ever, as some of AVL's menus do.
const AVL: &str = r#"#!/bin/sh
echo $$ > pid
echo "started with [$*] unbuffered $GFORTRAN_UNBUFFERED_ALL"
while read -r line; do
    echo "got $line"
    case "$line" in quit) exit 0 ;; fail) echo stopped >&2; exit 2 ;; esac
done
while :; do sleep 0.05; done
"#;

/// A folder with the stand-ins and `keys`.
fn folder(name: &str, keys: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-record-{}-{name}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    write_program(&dir.join("avl"), AVL);
    // Like the real one, it stays beside the program it starts.
    let display = "#!/bin/sh\n[ \"$1\" = -a ] || exit 9\nshift\nDISPLAY=:77 \"$@\"\n";
    write_program(&dir.join("bin/xvfb-run"), display);
    std::fs::write(dir.join("a.keys"), keys).unwrap();
    dir
}

/// The script in `dir`, with a display or under the stand-in for xvfb-run.
fn command(dir: &Path, display: bool, args: &[&str]) -> Command {
    let path = std::env::var("PATH").unwrap();
    let mut c = Command::new("bash");
    c.arg(workspace_root().join("tools/record_avl.sh"))
        .args(args)
        .current_dir(dir)
        .env("AVL", dir.join("avl"))
        // No replay, whatever is built here.
        .env("VOLAR", "")
        .env("PATH", format!("{}:{path}", dir.join("bin").display()));
    if display {
        c.env("DISPLAY", ":99");
    } else {
        c.env_remove("DISPLAY");
    }
    c
}

fn said(out: &Output) -> (Option<i32>, String, String) {
    let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

/// Whether the stand-in for AVL still runs (a moment is allowed for its end).
fn left_behind(dir: &Path) -> bool {
    let pid = std::fs::read_to_string(dir.join("pid")).unwrap();
    let stat = Path::new("/proc").join(pid.trim()).join("stat");
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        // A process that ended and that nobody waited for is a "Z".
        let runs = std::fs::read_to_string(&stat).is_ok_and(|s| !s.contains(") Z "));
        if !runs || Instant::now() > until {
            return runs;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_session_that_quits_is_recorded() {
    for display in [true, false] {
        let dir = folder(&format!("quits-{display}"), "oper\nx\nquit\nmore\n");
        let out = command(&dir, display, &["plane", "a.keys", "a.log"])
            .output()
            .unwrap();
        assert_eq!(said(&out), (Some(0), String::new(), String::new()));
        assert_eq!(
            std::fs::read_to_string(dir.join("a.log")).unwrap(),
            "started with [plane] unbuffered y\ngot oper\ngot x\ngot quit\n"
        );
        assert!(!left_behind(&dir));
        // Without a sample AVL gets no argument.
        let out = command(&dir, display, &["", "a.keys", "a.log"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
        let log = std::fs::read_to_string(dir.join("a.log")).unwrap();
        assert!(log.starts_with("started with [] "), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Stands in for `volar`: keeps what it was started with and the files it
/// finds, and matches a log without the word `new`.
const VOLAR: &str = r#"#!/bin/sh
echo "$@" > "$SEEN/args"
ls > "$SEEN/files"
echo "the menus' text"
while [ "$1" != --check ]; do shift; done
if grep -q new "$2"; then echo "volar replay: line 3 differs" >&2; exit 1; fi
echo "volar replay: the text matches" >&2
"#;

/// T3210: a session that quit is replayed in a copy of the files from before
/// it, and the README's lines are printed.
#[test]
fn a_recording_is_checked_at_once() {
    let dir = folder("checked", "oper\nx\nquit\n");
    // An AVL that also writes a file.
    let writes = AVL.replace("echo $$ > pid", "echo $$ > pid\necho forces > out.txt");
    write_program(&dir.join("avl"), &writes);
    let session = dir.join("w");
    let (temp, seen) = (dir.join("temp"), dir.join("seen"));
    for d in [&session, &temp, &seen] {
        std::fs::create_dir(d).unwrap();
    }
    std::fs::write(session.join("plane.avl"), "plane\n").unwrap();
    std::fs::write(session.join("plane-x.keys"), "oper\nx\nquit\n").unwrap();
    std::fs::write(session.join("plane-new.keys"), "new\nquit\n").unwrap();
    std::fs::write(session.join("menu.keys"), "oper\nfail\n").unwrap();
    write_program(&dir.join("bin/volar"), VOLAR);
    let run = |args: &[&str]| {
        let mut c = command(&dir, true, args);
        c.current_dir(&session)
            .env("VOLAR", "../bin/volar")
            .env("TMPDIR", &temp)
            .env("SEEN", &seen);
        let said = said(&c.output().unwrap());
        // The copy goes.
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0, "{args:?}");
        said
    };
    let seen = |name: &str| std::fs::read_to_string(seen.join(name)).unwrap();
    let lines = |name: &str, matches: &str| {
        format!(
            "Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy\n\
             of `reference/avl-3.52/runs`, with the keystrokes in `{name}.keys`;\n\
             `{name}.log` is the terminal text. {matches}\n\n\
             ```\n\
             <repo>/tools/record_avl.sh plane <here>/{name}.keys <here>/{name}.log\n\
             ```\n"
        )
    };

    let (code, out, err) = run(&["plane", "plane-x.keys", "plane-x.log"]);
    assert_eq!(
        (code, err.as_str()),
        (Some(0), "volar replay: the text matches\n")
    );
    let same = "`volar replay` prints the same text, round-off aside.";
    assert_eq!(out, lines("plane-x", same));
    assert_eq!(
        seen("files"),
        "menu.keys\nplane-new.keys\nplane-x.keys\nplane.avl\n",
        "neither the log nor what AVL wrote"
    );
    let whole = std::fs::canonicalize(&session).unwrap();
    let whole = whole.display();
    assert_eq!(
        seen("args"),
        format!(
            "replay plane {whole}/plane-x.keys --start-up --round-off --skip-mode-shapes \
             --check {whole}/plane-x.log\n"
        )
    );

    // Another text than AVL's: the recording is good all the same.
    let (code, out, err) = run(&["plane", "plane-new.keys", "plane-new.log"]);
    assert_eq!(
        (code, err.as_str()),
        (Some(0), "volar replay: line 3 differs\n")
    );
    let other = "`volar replay` does not print the same text yet.";
    assert_eq!(out, lines("plane-new", other));

    // Names that no test would find.
    for (sample, keys, log, note) in [
        ("plane", "plane-x.keys", "x.log", "NAME.keys and NAME.log"),
        (
            "glider",
            "plane-x.keys",
            "plane-x.log",
            "glider.avl is no sample of",
        ),
        (
            "vanilla.avl",
            "plane-x.keys",
            "plane-x.log",
            "vanilla-WHAT.keys and vanilla-WHAT.log",
        ),
    ] {
        let (code, _, err) = run(&[sample, keys, log]);
        assert_eq!(code, Some(0), "{err}");
        let notes: Vec<&str> = err.lines().filter(|l| l.starts_with("note: ")).collect();
        assert_eq!(notes.len(), 1, "{err}");
        assert!(notes[0].contains(note), "{err}");
    }

    // Nothing to check: no model, no log, a session that did not quit.
    for (args, code) in [
        (["", "plane-x.keys", "a.log"], 0),
        (["plane", "plane-x.keys", "/dev/null"], 0),
        (["plane", "menu.keys", "a.log"], 1),
    ] {
        let (got, out, err) = run(&args);
        assert_eq!((got, out.as_str()), (Some(code), ""), "{args:?}: {err}");
        assert!(!err.contains("volar replay"), "{args:?}: {err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn keystrokes_that_end_in_a_menu_leave_no_avl() {
    for display in [true, false] {
        let dir = folder(&format!("ends-{display}"), "oper\n");
        let args = ["--seconds", "1", "plane", "a.keys", "a.log"];
        let out = command(&dir, display, &args).output().unwrap();
        let (code, _, err) = said(&out);
        assert_eq!(code, Some(124), "{err}");
        assert!(
            err.contains("AVL still ran after 1 s and was ended"),
            "{err}"
        );
        assert!(!left_behind(&dir), "display {display}");
        let log = std::fs::read_to_string(dir.join("a.log")).unwrap();
        assert!(log.contains("got oper\n"), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn an_interrupted_recording_leaves_no_avl() {
    for display in [true, false] {
        let dir = folder(&format!("interrupted-{display}"), "oper\n");
        let mut child = command(&dir, display, &["plane", "a.keys", "a.log"])
            .spawn()
            .unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while !std::fs::read_to_string(dir.join("a.log")).is_ok_and(|t| t.contains("oper")) {
            assert!(Instant::now() < until, "AVL did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        let id = child.id().to_string();
        assert!(Command::new("kill").arg(&id).status().unwrap().success());
        assert_eq!(child.wait().unwrap().code(), Some(143));
        assert!(!left_behind(&dir), "display {display}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn what_goes_wrong_is_said() {
    let dir = folder("wrong", "oper\nfail\n");
    let run = |args: &[&str]| said(&command(&dir, true, args).output().unwrap());
    let (code, _, err) = run(&["plane", "a.keys", "a.log"]);
    assert_eq!(code, Some(1));
    assert!(err.contains("AVL stopped with code 2"), "{err}");
    let log = std::fs::read_to_string(dir.join("a.log")).unwrap();
    assert!(log.ends_with("got fail\nstopped\n"), "{log}");

    let (code, _, err) = run(&["plane", "no.keys", "b.log"]);
    assert_eq!(
        (code, err.as_str()),
        (Some(1), "error: no keystroke file no.keys\n")
    );
    for args in [
        &["plane", "a.keys"][..],
        &[],
        &["--seconds", "0", "plane", "a.keys", "b.log"],
        &["--seconds", "soon", "plane", "a.keys", "b.log"],
        &["plane", "a.keys", "b.log", "more"],
    ] {
        let (code, _, err) = run(args);
        assert_eq!(code, Some(1), "{args:?}");
        assert!(
            err.starts_with("usage: tools/record_avl.sh "),
            "{args:?}: {err}"
        );
    }
    std::fs::remove_file(dir.join("avl")).unwrap();
    let (code, _, err) = run(&["plane", "a.keys", "b.log"]);
    assert_eq!(code, Some(1));
    assert!(err.contains("not built; run tools/build_avl.sh"), "{err}");
    assert!(!dir.join("b.log").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
