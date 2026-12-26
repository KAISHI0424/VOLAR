//! T3204: tools/record_avl.sh, which feeds the reference AVL a keystroke file,
//! on shell scripts in place of AVL and of xvfb-run. Linux only, as AVL's
//! recordings are.
#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};
use volar_testdata::{test_id, workspace_root};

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

fn program(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A folder with the stand-ins and `keys`.
fn folder(name: &str, keys: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-record-{}-{name}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    program(&dir.join("avl"), AVL);
    // Like the real one, it stays beside the program it starts.
    let display = "#!/bin/sh\n[ \"$1\" = -a ] || exit 9\nshift\nDISPLAY=:77 \"$@\"\n";
    program(&dir.join("bin/xvfb-run"), display);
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
