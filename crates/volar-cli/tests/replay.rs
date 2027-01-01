//! T1058: `volar replay FILE.avl KEYS` feeds an AVL keystroke file through
//! OPER's and MODE's replays and prints their text.
//!
//! - The recorded sessions of `tests/data/operxfail` (plane, a failed `X`)
//!   and `tests/data/modenc` (plane `N` then `C`, supra `N` on all cases
//!   then case 2, supra with an ill-posed case) replayed from the CLI equal,
//!   byte for byte, the text of `oper_session` and `mode_session` driven
//!   here as the library tests (`oper_x_fail.rs`, `mode_nc.rs`) drive them,
//!   and hold what AVL's logs show (the failed trim, 16, 48 and 32 modes,
//!   the skipped case).
//! - A command VOLAR does not replay (in OPER, in MODE, at the top level)
//!   exits with code 2 and its name, after the text before it; keystrokes
//!   that end inside a menu exit 1; missing files exit 1.
//! - T959: `--check LOG`: supra's S/F session matches its log; a changed
//!   byte is reported at its line with both texts; a log without a prompt
//!   is refused; `check_log`'s rules on small logs.
//! - T1056: `--start-up`: AVL's text from its banner to its first prompt,
//!   for odd files, for every recorded session, and where VOLAR lacks it.
//! - T956: `--dir` names the menus' files from a folder: supra's recorded
//!   `S`/`F` session prints AVL's text and saves AVL's files there.
//! - T1525: MODE's `W` from the CLI: the recorded `tests/data/modew`
//!   plane session (W before N, an `n` and a `No` to the overwrite
//!   question, `y` and a blank answer that overwrite, a folder that does
//!   not exist) prints the text of `mode_session_with_files` driven with a
//!   folder of its own, byte for byte, and leaves the same `plane.eig` and
//!   `other.eig` (whose header lines equal AVL's; `mode_w.rs` checks the
//!   library against AVL's files); "Eigenvalues not saved." twice.
//! - T1526: OPER's `W` from the CLI: the recorded `tests/data/operw`
//!   plane session prints the library's text byte for byte and writes the
//!   library's `out.txt` and `out2.txt` into `--dir`; an old `out.txt`
//!   there is rewritten without a question, as AVL's `OPEN` with
//!   `STATUS='UNKNOWN'` does (W never calls LOWRIT).
//! - T1529: `--check LOG --round-off`: the recorded plane sessions of
//!   `operw`, `operlistfile` and `opermrf` match their logs apart from
//!   round-off numbers and fail without the option; `modew` still fails,
//!   at a mode-shape line (another eigenvector sign), not at round-off;
//!   `same_apart_from_round_off`'s rule on single lines.
//! - T1530: `--skip-mode-shapes` (with `--round-off`): recorded MODE
//!   sessions of plane and supra (`modew`, `modenc`, `modes`) match their
//!   logs; modew's plane session needs both options; the rule's labels
//!   stay exact.
//! - T1531: bd2's and bdc's recorded MODE sessions still stop under both
//!   options, at an eigenvalue line where two real modes are listed in
//!   the other order (T1018's swap, `mode_nc.rs`); the line is pinned
//!   with glibc's math only, as `mode_nc.rs` pins the swapped listings.
//! - T1532: the other recorded MODE sessions under both options: the
//!   eigenvalue overlays (`D`, with the `.eig` files they read placed in
//!   `--dir`), supra's session and plane's `S` match their logs; plane
//!   without a `.run` file matches too, now that the replay's default run
//!   case takes the mass file's mass, inertia, gravity and density as
//!   AVL's `RUNINI` case does (it printed density 1.000 before).
//! - T1533: OPER on plane without a `.run` file (`tests/data/opernorun`:
//!   `M`, `v 20`, `X`, `FT`) matches AVL's log with `--round-off`, the
//!   `M` menu showing the mass file's density, mass and inertia.
//! - T1534: a `.run` file that reads no case (a value that is not a
//!   number) gives the same start as no `.run` file: AVL's start-up calls
//!   `RUNINI` on `RUNGET`'s error (avl.f, after "Trying to read file"),
//!   whose case takes the mass file's `GEE0`, `RHO0`, `RMASS0`, `RINER0`.
//! - T1535: `volar replay --help` says what a replay without a usable
//!   `.run` file starts from and which menus' files `--dir` holds.
//! - T1538: every recorded session in `tests/data` (a `.keys` file with
//!   its `.log`, for a sample in `reference/avl-3.52/runs`) checked with
//!   `--check --json --round-off --skip-mode-shapes` from a folder of its
//!   own: the sessions that do not match are a pinned list, each with why
//!   (with glibc's math; elsewhere each of them still fails). T1539: the
//!   sessions recorded with other files (no `plane.run`, a bad one, the
//!   `.run` and `.eig` files `F` and `D` read, trimsing's own `.avl`) are
//!   set up as their READMEs say, and match.
//! - T1540: the top-level `MSET i` stores the mass file's values in run
//!   case i (all for 0) as AVL's MASPUT does; out of range it does nothing;
//!   without a number it stops the replay (AVL asks).
//! - T1541: `MSET` without a number asks as AVL's READI does
//!   (`tests/data/msetask`, byte for byte: an abort, a bad answer asked
//!   again, an index past the cases, a blank answer that keeps 0); the
//!   keystrokes ending inside the question stop with exit code 1.
//! - T1542: the top-level `CINI` (RUNINI's message, one default case
//!   with the mass file's values, IRUN 1) and `?` (the menu), against a
//!   recorded plane session byte for byte (`tests/data/cini`).
//! - T3137: what `CINI`, `MASS`, `MSET`, `NAME`, `CASE` and `LOAD` leave of
//!   the solution of bd and supra (`tests/data/menuflags`): the bodies keep the
//!   first `X`'s reference point until `LOAD`.
//! - T1543: the top-level `NAME s` and `NAME` asked: the listings and
//!   MODE's W file show the new title, against a recorded plane session
//!   (`tests/data/name`, with round-off and mode-shape numbers let
//!   through) and AVL's `.eig` file's header.
//! - T1544: the top-level `MSHO` against recorded plane and supra
//!   sessions byte for byte (`tests/data/msho`), its text equal to
//!   `volar mass --avl --apparent`'s; T1545: vanilla without a mass file
//!   shows AVL's internal defaults.
//! - T1546: the top-level `CASE f` and `CASE` asked (RUNGET's messages,
//!   format 1025's titles, an open error, a read error leaving no case,
//!   the last name kept on a blank answer) against recorded plane
//!   sessions byte for byte (`tests/data/casecmd`).
//! - T1547: the top-level `MASS f` and `MASS` asked (MASGET, the mass and
//!   apparent-mass report in the new units, MSHO, MSET and OPER's `M`
//!   using the new file, open errors) against a recorded plane session
//!   byte for byte (`tests/data/masscmd`).
//! - T1548: `MASS` of a file with rows AVL skips prints MASGET's
//!   "* Bad data line" messages (`plane-badmass`, byte for byte).
//! - T1549: `MASS` prints nothing for VOLAR's other mass warnings
//!   (`plane-masswarn`, byte for byte).
//! - T1550: a unit name cut inside a character, a Latin-1 mass file and the
//!   derived names of both (`plane-splitunit`, `plane-splitstart`, byte for
//!   byte, with the run case files saved).
//! - T3209: names cut inside a letter (`tests/data/cut-names`, byte for
//!   byte; `accents.rs` has the session started on such a model).
//! - T3128: `PLOP`, the plot options' menu (`tests/data/plop`, byte for
//!   byte; volar-aero's `plop_menu.rs` has each command).
//! - T1528: OPER's listings to files (`GETFILE`) from the CLI: the
//!   recorded `tests/data/operlistfile` plane session (new file, append,
//!   overwrite, cancels, a name asked, a missing folder) prints the
//!   library's text byte for byte and leaves the library's files in
//!   `--dir`.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_aero::oper::{OperContext, RunFiles, oper_session};
use volar_aero::operx::OperSolver;
use volar_aero::options::OperOptions;
use volar_aero::refmenu::References;
use volar_dyn::modemenu::{
    EigFolder, EigSave, ModeContext, ModeSession, mode_session, mode_session_with_files,
};
use volar_geom::mesh::Mesh;
use volar_io::case::RunFile;
use volar_io::run::mass::MassValues;
use volar_io::run::tables::UnitNames;
use volar_testdata::{runs_dir, workspace_root};

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-replay-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn replay(dir: &Path, avl: &Path, keys: &Path) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("replay")
        .arg(avl)
        .arg(keys)
        .output()
        .unwrap()
}

/// The text the library's replays give for `keys` on sample `name`,
/// driven as the library tests drive them: OPER with its full context,
/// MODE with OPER's solver, sharing the run cases.
fn library_text(name: &str, keys: &str) -> Vec<u8> {
    library_text_in(name, keys, Path::new("."))
}

/// [`library_text`] with OPER's files (`S`, `F`, `W`) in `dir`.
fn library_text_in(name: &str, keys: &str, dir: &Path) -> Vec<u8> {
    let path = runs_dir().join(format!("{name}.avl"));
    let case = volar_io::case::load(&path).unwrap();
    let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), latin1).unwrap();
    let RunFile::Read { mut tables, .. } = case.run.clone() else {
        panic!("{name} has a .run file");
    };
    let units = UnitNames::from_mass(case.mass.as_ref().unwrap());
    let mass = MassValues::from_file(case.mass.as_ref());
    let mut options = OperOptions::new(&case.avl);
    let mut references = References::new(&case.avl);
    let mut files = RunFiles {
        misread: Vec::new(),
        dir: dir.to_path_buf(),
        default_name: format!("{name}.run"),
    };
    let avl = case.avl.clone();
    let mut solver = OperSolver::new(case, mesh);
    let mut session = ModeSession::default();
    let (mut irun, mut irune) = (1, 0);
    let mut out = Vec::new();
    let mut lines = keys.lines();
    loop {
        match lines.next() {
            Some("oper") => {
                let mut cx = OperContext {
                    file: &avl,
                    tables: &mut tables,
                    irun: &mut irun,
                    irune: &mut irune,
                    units: &units,
                    latin1,
                    files: Some(&mut files),
                    mass: Some(&mass),
                    options: Some(&mut options),
                    references: Some(&mut references),
                    solver: Some(&mut solver),
                };
                let (text, end) = oper_session(&mut cx, lines.by_ref());
                assert_eq!(end, Ok(()), "{name}");
                out.extend(text);
            }
            Some("mode") => {
                let mut cx = ModeContext {
                    tables: &mut tables,
                    irun: &mut irun,
                    units: &units,
                    fildef: name,
                    solver: Some(&mut solver),
                };
                let (text, end) =
                    mode_session(&mut session, &mut cx, lines.by_ref(), |_| unreachable!());
                assert_eq!(end, Ok(()), "{name}");
                out.extend(text.into_bytes());
            }
            Some("quit") => break,
            other => panic!("{name}: {other:?}"),
        }
    }
    assert_eq!(lines.next(), None);
    out
}

/// Replays a recorded session from the CLI; checks it against the
/// library's text and returns it.
fn recorded(name: &str, keys: &str) -> String {
    let keys_path = workspace_root().join("tests/data").join(keys);
    let dir = scratch(&keys.replace('/', "-"));
    let out = replay(&dir, &runs_dir().join(format!("{name}.avl")), &keys_path);
    assert!(
        out.status.success(),
        "{keys}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty(), "{keys}");
    let expected = library_text(name, &std::fs::read_to_string(&keys_path).unwrap());
    assert!(out.stdout == expected, "{keys}: differs from the library");
    // Nothing written beside the run.
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "{keys}");
    String::from_utf8(out.stdout).unwrap()
}

fn mode_lines(text: &str) -> usize {
    text.lines().filter(|l| l.starts_with("  mode")).count()
}

#[test]
fn plane_failed_trim_equals_the_library() {
    let text = recorded("plane", "operxfail/plane-xfail.keys");
    assert_eq!(
        text.matches(" Cannot trim.  Alpha too large.  a =").count(),
        1
    );
    assert_eq!(text.matches("* Execute flow calculation first!").count(), 1);
    assert_eq!(
        text.matches("Vortex Lattice Output -- Total Forces")
            .count(),
        2
    );
    assert_eq!(text.matches(" Operation of run case").count(), 7);
}

#[test]
fn mode_sessions_equal_the_library() {
    let text = recorded("plane", "modenc/plane-nc.keys");
    assert_eq!(mode_lines(&text), 16);
    // N's roll mode, then C's (AVL's log prints the same digits; VOLAR
    // lists the modes in its eigenvalue solver's order).
    let roll = |v: &str| {
        text.lines()
            .filter(|l| l.starts_with("  mode") && l[9..].trim_start().starts_with(v))
            .count()
    };
    assert_eq!((roll("-12.9031 "), roll("-13.6514 ")), (1, 1), "{text}");
    assert_eq!(mode_lines(&recorded("supra", "modenc/supra-n.keys")), 48);
    let skip = recorded("supra", "modenc/supra-skip.keys");
    assert_eq!(mode_lines(&skip), 32);
    assert_eq!(skip.matches("** Skipping ill-posed run case").count(), 1);
}

fn stopped(keys: &str, tag: &str) -> Output {
    let dir = scratch(tag);
    let k = dir.join("keys.txt");
    std::fs::write(&k, keys).unwrap();
    replay(&dir, &runs_dir().join("plane.avl"), &k)
}

/// T3135: a blank line too many sends the rest to the main menu, which AVL
/// answers line by line: a note on stderr says where that began.
#[test]
fn lines_the_main_menu_does_not_have_get_a_note() {
    let note = |keys: &str, tag: &str| -> String {
        let out = stopped(keys, tag);
        assert!(!out.stdout.is_empty(), "{keys:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    let name = |tag: &str| scratch(tag).join("keys.txt").display().to_string();
    // The blank line after `a a 5` leaves OPER, so `fs` is the main menu's.
    let rest = "a blank line too many leaves OPER or MODE early\n";
    assert_eq!(
        note("oper\na a 5\n\nfs 1\nquit\n", "unknown-one"),
        format!(
            "volar replay: note: {}: line 4: the main menu has no command \"fs 1\"; {rest}",
            name("unknown-one")
        )
    );
    assert_eq!(
        note(
            "oper\r\na a 5\r\n\r\n  ft\r\n\r\nst\r\noper\r\n\r\nfs\r\nquit\r\n",
            "unknown-three"
        ),
        format!(
            "volar replay: note: {}: line 4: the main menu has no command \"ft\" (the first of 3 \
             such lines); {rest}",
            name("unknown-three")
        )
    );
    // Before the reason of a stop, and none for what the menus answer.
    let stop = note("oper\n\nxyz\nmset 1.5\n", "unknown-stop");
    let lines: Vec<&str> = stop.lines().collect();
    assert_eq!(lines.len(), 2, "{stop}");
    assert!(lines[0].contains("line 3: the main menu has no command \"xyz\""));
    assert!(lines[1].contains("\"MSET\""), "{stop}");
    for (keys, tag) in [
        ("oper\nnosuch\n\n\nmset 9\nquit\n", "unknown-oper"),
        ("quit\nfs\n", "unknown-after"),
    ] {
        let dir = scratch(tag);
        let k = dir.join("keys.txt");
        std::fs::write(&k, keys).unwrap();
        let out = replay(&dir, &runs_dir().join("plane.avl"), &k);
        assert!(out.stderr.is_empty(), "{keys:?}");
    }
}

/// T3211: Windows' programs save text with a byte order mark, or as UTF-16.
/// AVL reads a UTF-8 mark as part of the first command, so the replay does
/// too, with a note that names it; UTF-16 is no text to AVL and is refused,
/// as keystrokes and as `--check`'s log, whose own mark is passed over.
#[test]
fn byte_order_marks() {
    let dir = scratch("marks");
    let write = |name: &str, bytes: &[u8]| {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    };
    let plane = runs_dir().join("plane.avl");
    let err = |out: &Output| String::from_utf8(out.stderr.clone()).unwrap();
    let keys = "oper\nft\n\nmsho\nquit\n";
    let plain = replay(&dir, &plane, &write("plain.keys", keys.as_bytes()));
    assert!(plain.status.success() && plain.stderr.is_empty());

    // The first line's command is unknown: OPER is not entered, and `ft` is
    // the main menu's. Only the mark is named, not a blank line too many.
    let marked = [&b"\xef\xbb\xbf"[..], keys.as_bytes()].concat();
    let k = write("marked.keys", &marked);
    let out = replay(&dir, &plane, &k);
    assert_eq!(out.status.code(), Some(0));
    let unknown = |com: &[u8]| {
        [
            b" ",
            com,
            b" command not recognized.  Type a \"?\" for list\n",
        ]
        .concat()
    };
    let start = [unknown(b"\xef\xbb\xbfO"), unknown(b"FT  ")].concat();
    assert!(out.stdout.starts_with(&start), "{}", err(&out));
    assert!(plain.stdout.ends_with(&out.stdout[start.len()..]));
    assert_eq!(
        err(&out),
        format!(
            "volar replay: note: {} starts with a UTF-8 byte order mark, which AVL reads as part \
             of the first command; save it without one\n",
            k.display()
        )
    );

    // UTF-16, of either order, with exit code 1 and nothing printed.
    let reason = "is UTF-16 text (Windows PowerShell's > and Notepad's \"UTF-16\" write it), \
                  which AVL can't read: save it as UTF-8 without a byte order mark\n";
    let both = |text: &str| {
        let units = || std::iter::once(0xfeff).chain(text.encode_utf16());
        [
            units().flat_map(u16::to_le_bytes).collect::<Vec<u8>>(),
            units().flat_map(u16::to_be_bytes).collect(),
        ]
    };
    for wide in both(keys) {
        let k = write("wide.keys", &wide);
        let out = replay(&dir, &plane, &k);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert_eq!(err(&out), format!("volar replay: {} {reason}", k.display()));
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .arg("replay")
            .arg(&plane)
            .arg("-")
            .write_stdin(wide)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(err(&out), format!("volar replay: standard input {reason}"));
    }

    // The log of a session, as AVL wrote it, with a mark, and in UTF-16.
    let data = workspace_root().join("tests/data/topunknown");
    let log = std::fs::read(data.join("plane-unknown.log")).unwrap();
    let check = |log: &Path| {
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .arg("replay")
            .arg(runs_dir().join("plane"))
            .arg(data.join("plane-unknown.keys"))
            .args(["--start-up", "--round-off", "--check"])
            .arg(log)
            .output()
            .unwrap()
    };
    let marked = write("marked.log", &[&b"\xef\xbb\xbf"[..], &log].concat());
    assert_eq!(check(&marked).status.code(), Some(0));
    let text = String::from_utf8(log).unwrap();
    for wide in both(&text) {
        let l = write("wide.log", &wide);
        let out = check(&l);
        assert_eq!(out.status.code(), Some(1));
        let name = l.display();
        assert!(
            err(&out).ends_with(&format!("volar replay: --check {name}: {name} {reason}")),
            "{}",
            err(&out)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unsupported_commands_exit_2_with_their_name() {
    for (keys, tag, msg, before) in [
        (
            "oper\ng\n",
            "oper-g",
            "OPER command \"G\" is not replayed by VOLAR",
            " Operation of run case",
        ),
        (
            "oper\nt\n",
            "oper-t",
            "OPER command \"T\" is not replayed by VOLAR",
            " Operation of run case",
        ),
        (
            // X on a plot waits for the cursor (T1055).
            "mode\nn\nx\n",
            "mode-x",
            "MODE command \"X\" is not replayed by VOLAR",
            "Run-case parameters for eigenmode analyses",
        ),
        (
            // An index AVL would round.
            "oper\n\nmset 1.5\n",
            "top",
            "the top-level command \"MSET\" is not replayed by VOLAR",
            " Operation of run case",
        ),
    ] {
        let out = stopped(keys, tag);
        assert_eq!(out.status.code(), Some(2), "{keys:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.starts_with("volar replay: "), "{err}");
        assert!(err.trim_end().ends_with(msg), "{keys:?}: {err}");
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains(before),
            "{keys:?}"
        );
    }
}

#[test]
fn keystrokes_ending_in_a_menu_exit_1() {
    for (keys, menu) in [("oper\n", "OPER"), ("mode\n", "MODE")] {
        let out = stopped(keys, &format!("ended-{menu}"));
        assert_eq!(out.status.code(), Some(1), "{keys:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.trim_end().ends_with(&format!(
                "{menu} stopped: the keystrokes end inside the menu (a blank line leaves it)"
            )),
            "{err}"
        );
    }
    // The end of the file at the top level is a normal end.
    let out = stopped("oper\n\n", "top-end");
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn missing_files_exit_1() {
    let dir = scratch("missing");
    let out = replay(&dir, &runs_dir().join("plane.avl"), &dir.join("none.keys"));
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("volar replay: can't read "));
    let k = dir.join("keys.txt");
    std::fs::write(&k, "quit\n").unwrap();
    let out = replay(&dir, &dir.join("none.avl"), &k);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}

/// T945: KEYS `-` reads standard input.
#[test]
fn keystrokes_from_standard_input() {
    let keys_path = workspace_root().join("tests/data/operxfail/plane-xfail.keys");
    let avl = runs_dir().join("plane.avl");
    let dir = scratch("stdin");
    let from_file = replay(&dir, &avl, &keys_path);
    assert!(from_file.status.success());
    let piped = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(&avl)
        .arg("-")
        .write_stdin(std::fs::read(&keys_path).unwrap())
        .output()
        .unwrap();
    assert!(piped.status.success());
    assert!(piped.stdout == from_file.stdout);
    assert!(piped.stderr.is_empty());
    // Empty input ends at the top level.
    let empty = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["replay", avl.to_str().unwrap(), "-"])
        .write_stdin("")
        .output()
        .unwrap();
    assert_eq!(empty.status.code(), Some(0));
    assert!(empty.stdout.is_empty() && empty.stderr.is_empty());
    // A menu left open names standard input.
    let open = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["replay", avl.to_str().unwrap(), "-"])
        .write_stdin("oper\n")
        .output()
        .unwrap();
    assert_eq!(open.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&open.stderr),
        "volar replay: standard input: OPER stopped: the keystrokes end inside the menu (a blank line leaves it)\n"
    );
    // FILE.avl can't be `-` (whatever KEYS is).
    for keys in ["-", keys_path.to_str().unwrap()] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["replay", "-", keys])
            .write_stdin("quit\n")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "volar replay: FILE.avl can't be standard input (-): the replay reads the .run and .mass files beside it; give the keystrokes as - instead\n"
        );
    }
}

/// T956: `--dir` names the menus' files from that folder: supra's
/// recorded `S` and `F` session (tests/data/operfile) prints AVL's text
/// byte for byte and saves AVL's files there, and nothing lands in the
/// current directory.
#[test]
fn files_go_into_dir() {
    let data = workspace_root().join("tests/data/operfile");
    let cwd = scratch("dir-cwd");
    let dir = scratch("dir-files").join("made");
    // F reads supra.run, warn.run and bad.run from the folder, as AVL
    // read them from its own.
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("supra.run"), dir.join("supra.run")).unwrap();
    for f in ["bad.run", "warn.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&cwd)
        .arg("replay")
        .arg(runs_dir().join("supra.avl"))
        .arg(data.join("supra-file.keys"))
        .arg("--dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let log = std::fs::read(data.join("supra-file.log")).unwrap();
    let mark = b" AVL   c>  ";
    let start = log.windows(mark.len()).position(|w| w == mark).unwrap() + mark.len();
    let text = &out.stdout;
    assert!(log.len() >= start + text.len());
    assert!(&log[start..start + text.len()] == text.as_slice());
    assert!(log[start + text.len()..].starts_with(b"\n AVL   c>  "));
    for f in ["new1", "new2"] {
        assert_eq!(
            std::fs::read(dir.join(format!("{f}.run"))).unwrap(),
            std::fs::read(data.join(format!("{f}-avl.run"))).unwrap(),
            "{f}.run"
        );
    }
    assert_eq!(std::fs::read_dir(&cwd).unwrap().count(), 0);
    // A folder that can't be made.
    let file = cwd.join("plain");
    std::fs::write(&file, "").unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&cwd)
        .arg("replay")
        .arg(runs_dir().join("supra.avl"))
        .arg(data.join("supra-file.keys"))
        .arg("--dir")
        .arg(file.join("sub"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).starts_with(&format!(
        "volar replay: can't make {}: ",
        file.join("sub").display()
    )));
}

/// T959: `--check LOG` compares the text with AVL's log, command by
/// command from its first top-level prompt.
#[test]
fn check_against_avls_log() {
    let data = workspace_root().join("tests/data/operfile");
    let cwd = scratch("check");
    let dir = cwd.join("files");
    // Each run starts from the files AVL's session had (its S commands
    // ask before overwriting).
    let check = |log: &Path| {
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(runs_dir().join("supra.run"), dir.join("supra.run")).unwrap();
        for f in ["bad.run", "warn.run"] {
            std::fs::copy(data.join(f), dir.join(f)).unwrap();
        }
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&cwd)
            .arg("replay")
            .arg(runs_dir().join("supra.avl"))
            .arg(data.join("supra-file.keys"))
            .args(["--dir", "files", "--check"])
            .arg(log)
            .output()
            .unwrap()
    };
    let log_path = data.join("supra-file.log");
    let out = check(&log_path);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "volar replay: --check {}: the text matches AVL's log (2 top-level commands)\n",
            log_path.display()
        )
    );
    // One byte changed inside OPER's text: its line, both texts.
    let log = std::fs::read(&log_path).unwrap();
    let at = log
        .windows(b"Run cases not saved".len())
        .position(|w| w == b"Run cases not saved")
        .unwrap();
    let mut changed = log.clone();
    changed[at] = b'r';
    let line = log[..at].iter().filter(|&&b| b == b'\n').count() + 1;
    let bad = cwd.join("changed.log");
    std::fs::write(&bad, &changed).unwrap();
    let out = check(&bad);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "volar replay: --check {}: differs at line {line} of the log (top-level command 1):\n  \
             AVL:   run cases not saved\n  VOLAR:  Run cases not saved\n",
            bad.display()
        )
    );
    // The text on stdout is the replay's all the same.
    assert_eq!(&out.stdout[..], &check(&log_path).stdout[..]);
    // No prompt.
    let none = cwd.join("none.log");
    std::fs::write(&none, "no prompt here\n").unwrap();
    let out = check(&none);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "volar replay: --check {}: the log has no top-level prompt (\" AVL   c>  \")\n",
            none.display()
        )
    );
    // A log that ends inside the first command.
    let start = log.windows(11).position(|w| w == b" AVL   c>  ").unwrap();
    let short = cwd.join("short.log");
    std::fs::write(&short, &log[..start + 200]).unwrap();
    let out = check(&short);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("differs at line"), "{err}");
}

/// T1056: `--start-up` on files of odd lines (`tests/data/startup/files`,
/// recorded as `avl odd`: Latin-1 names, misplaced and unknown lines, files
/// that can't be opened, bad quotes, a `CLAF` out of range, a polar per
/// surface and per section, a bad mass row, unknown run case names) equals
/// AVL's log from its first byte, as does the `TIME` command.
#[test]
fn start_up_text_of_odd_files_equals_avls() {
    let cwd = scratch("start-up");
    let data = workspace_root().join("tests/data/startup/files");
    let run = |args: &[&str], file: &Path| {
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&cwd)
            .arg("replay")
            .arg(file)
            .arg(data.join("odd.keys"))
            .args(args)
            .output()
            .unwrap()
    };
    let log_path = data.join("odd.log");
    let log = std::fs::read(&log_path).unwrap();
    let first = log.windows(11).position(|w| w == b" AVL   c>  ").unwrap();
    let out = run(&["--start-up"], &data.join("odd"));
    assert_eq!(out.status.code(), Some(0));
    if volar_testdata::GLIBC_MATH {
        // The log's prompt starts on a new line.
        assert_eq!(&out.stdout[..first - 1], &log[..first - 1]);
        let out = run(
            &["--start-up", "--check", log_path.to_str().unwrap()],
            &data.join("odd"),
        );
        assert_eq!(out.status.code(), Some(0));
    }
    // The commands' text is what the replay prints without the option.
    let bare = run(&[], &data.join("odd"));
    assert_eq!(&out.stdout[first - 1..], &bare.stdout[..]);
    // Given with its .avl, AVL opens it at once: line 12 of the log is not
    // printed, and the check names the start-up text.
    let out = run(
        &[
            "--start-up",
            "--round-off",
            "--json",
            "--check",
            log_path.to_str().unwrap(),
        ],
        &data.join("odd.avl"),
    );
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (&v["line"], &v["command"], &v["avl"], &v["volar"]),
        (
            &12.into(),
            &0.into(),
            &" ** Open error on file: odd".into(),
            &" Reading file: odd.avl  ...".into()
        )
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).lines().next().unwrap(),
        format!(
            "volar replay: --check {}: differs at line 12 of the log (AVL's start-up text):",
            log_path.display()
        )
    );
    let _ = std::fs::remove_dir_all(&cwd);
}

/// T1056: every sample's own AVL log (`reference/outputs`) starts with
/// `--start-up`'s text: the `.avl` file's, the masses', the run cases' and
/// the menu.
#[test]
fn start_up_text_of_every_sample_equals_avls() {
    let cwd = scratch("start-up-samples");
    std::fs::write(cwd.join("k.keys"), "").unwrap();
    let mut n = 0;
    for entry in std::fs::read_dir(workspace_root().join("reference/outputs")).unwrap() {
        let folder = entry.unwrap().path();
        let log = folder.join("avl.log");
        if !log.exists() {
            continue;
        }
        let sample = folder.file_name().unwrap().to_str().unwrap().to_string();
        let mut run = Command::cargo_bin("volar").unwrap();
        run.current_dir(&cwd)
            .arg("replay")
            .arg(runs_dir().join(format!("{sample}.avl")))
            .args(["k.keys", "--start-up", "--check"])
            .arg(&log);
        if !volar_testdata::GLIBC_MATH {
            // The apparent mass's round-off numbers.
            run.arg("--round-off");
        }
        let out = run.output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{sample}: {err}");
        assert!(out.stdout.len() > 1500, "{sample}");
        n += 1;
    }
    assert_eq!(n, 55);
    let _ = std::fs::remove_dir_all(&cwd);
}

/// T1056: where AVL prints something VOLAR does not repeat, `--start-up`
/// stops with exit code 2 and the reason, before any text.
#[test]
fn start_up_text_volar_does_not_have_exits_2() {
    let cwd = scratch("start-up-2");
    std::fs::write(cwd.join("k.keys"), "quit\n").unwrap();
    let run = |file: &Path, args: &[&str]| {
        Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&cwd)
            .arg("replay")
            .arg(file)
            .arg("k.keys")
            .args(args)
            .output()
            .unwrap()
    };
    let file = workspace_root().join("tests/data/avl-quirks/point-limits/p_airfoil_300.avl");
    let out = run(&file, &["--start-up"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(out.stdout, b"");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with(&format!(
            "volar replay: {}: AVL's start-up text is not printed by VOLAR here: line 11: \
             AIRFOIL has 300 points; AVL 3.52 stops on 300 or more",
            file.display()
        )),
        "{err}"
    );
    // Without the option the replay runs as before.
    assert_eq!(run(&file, &[]).status.code(), Some(0));
    // Neither NAME nor NAME.avl.
    let out = run(&cwd.join("missing"), &["--start-up"]);
    assert_eq!(out.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&cwd);
}

/// T1056: the start-up text in `check_log_from_start`: compared from the
/// log's first byte, as command 0.
#[test]
fn check_log_with_the_start_up_text() {
    use volar_cli::logcheck::{CheckError, Rules, check_log_from_start};
    let log = b"ban\xe9\r\nmenu\n AVL   c>  one\n AVL   c>  ";
    let segs = vec![b"one".to_vec()];
    let check = |start: &[u8], segs: &[Vec<u8>]| {
        check_log_from_start(log, Some(start), segs, Rules::default())
    };
    assert_eq!(check(b"ban\xe9\nmenu", &segs), Ok(0));
    assert_eq!(
        check(b"ban\xe8\nmenu", &segs),
        Err(CheckError::Differs {
            line: 1,
            command: 0,
            avl: "ban\u{fffd}".into(),
            volar: "ban\u{fffd}".into(),
        })
    );
    assert!(matches!(
        check(b"ban\xe9\nmenu\n", &segs),
        Err(CheckError::Differs { command: 0, .. })
    ));
    assert!(matches!(
        check(b"ban\xe9\nmenu", &[b"two".to_vec()]),
        Err(CheckError::Differs {
            line: 3,
            command: 1,
            ..
        })
    ));
    assert_eq!(
        check_log_from_start(b"ban", Some(b"ban"), &segs, Rules::default()),
        Err(CheckError::NoPrompt)
    );
}

/// The comparison itself on small logs.
#[test]
fn check_log_rules() {
    use volar_cli::logcheck::check_log;
    let log = b"banner\n AVL   c>  one\ntwo\n AVL   c>  \n AVL   c>  three\n AVL   c>  ";
    let segs = |s: &[&str]| s.iter().map(|t| t.as_bytes().to_vec()).collect::<Vec<_>>();
    assert_eq!(check_log(log, &segs(&["one\ntwo", "", "three"])), Ok(()));
    assert_eq!(check_log(log, &segs(&["one\ntwo"])), Ok(()));
    assert_eq!(
        check_log(log, &segs(&["one\ntwX"])),
        Err(
            "differs at line 3 of the log (top-level command 1):\n  AVL:  two\n  VOLAR: twX".into()
        )
    );
    assert_eq!(
        check_log(log, &segs(&["one\ntwo", "", "three", "four"])),
        Err("the log ends before top-level command 4".into())
    );
    let crlf = b"x\r\n AVL   c>  a\r\nb\r\n AVL   c>  ";
    assert_eq!(check_log(crlf, &segs(&["a\nb"])), Ok(()));
}

#[test]
fn mode_w_writes_and_asks_as_the_library() {
    let keys_path = workspace_root().join("tests/data/modew/plane-w.keys");
    let keys = std::fs::read_to_string(&keys_path)
        .unwrap()
        .replace("\r\n", "\n");
    let dir = scratch("mode-w-cli");
    let out = replay(&dir, &runs_dir().join("plane.avl"), &keys_path);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    // The library, with a folder of its own.
    let lib_dir = scratch("mode-w-lib");
    let path = runs_dir().join("plane.avl");
    let case = volar_io::case::load(&path).unwrap();
    let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), latin1).unwrap();
    let RunFile::Read { mut tables, .. } = case.run.clone() else {
        panic!("plane has a .run file");
    };
    let units = UnitNames::from_mass(case.mass.as_ref().unwrap());
    let title = case.avl.header.title.clone();
    let mut solver = OperSolver::new(case, mesh);
    let mut lines = keys.lines();
    assert_eq!(lines.next(), Some("mode"));
    let mut irun = 1;
    let mut files = EigFolder(lib_dir.clone());
    let (text, end) = {
        let mut cx = ModeContext {
            tables: &mut tables,
            irun: &mut irun,
            units: &units,
            fildef: "plane",
            solver: Some(&mut solver),
        };
        let save = EigSave {
            title: &title,
            files: &mut files,
        };
        let here = lib_dir.clone();
        mode_session_with_files(
            &mut ModeSession::default(),
            &mut cx,
            lines.by_ref(),
            |p| std::fs::read_to_string(here.join(p)),
            Some(save),
        )
    };
    assert_eq!(end, Ok(()));
    assert_eq!(lines.next(), Some("quit"));
    assert!(out.stdout == text.as_bytes(), "differs from the library");
    assert_eq!(text.matches("Eigenvalues not saved.").count(), 2);
    let avl = workspace_root().join("tests/data/modew");
    let header = |t: &str| -> Vec<String> {
        t.lines()
            .filter(|l| l.starts_with('#'))
            .map(String::from)
            .collect()
    };
    for (name, recorded) in [("plane.eig", "plane-w.eig"), ("other.eig", "other-w.eig")] {
        let cli = std::fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(
            cli,
            std::fs::read_to_string(lib_dir.join(name)).unwrap(),
            "{name}"
        );
        let avl_text = std::fs::read_to_string(avl.join(recorded))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(header(&cli), header(&avl_text), "{name}");
        assert_eq!(cli.lines().count(), avl_text.lines().count(), "{name}");
    }
    // Only the two eigenvalue files are left (nodir/x.eig was not made).
    let mut left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["other.eig", "plane.eig"]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&lib_dir);
}

/// T1526: OPER's `W` in `volar replay` writes the forces files into
/// `--dir` as the library does, rewriting an old file without asking.
#[test]
fn oper_w_writes_as_the_library() {
    let data = workspace_root().join("tests/data/operw");
    let keys_path = data.join("plane-w.keys");
    let keys = std::fs::read_to_string(&keys_path)
        .unwrap()
        .replace("\r\n", "\n");
    let cwd = scratch("oper-w-cwd");
    let dir = scratch("oper-w-cli");
    let lib_dir = scratch("oper-w-lib");
    // An old out.txt in both folders: W rewrites it (STATUS='UNKNOWN').
    for d in [&dir, &lib_dir] {
        std::fs::write(d.join("out.txt"), "stale forces\n").unwrap();
    }
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&cwd)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(&keys_path)
        .arg("--dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    let text = library_text_in("plane", &keys, &lib_dir);
    assert!(out.stdout == text, "differs from the library");
    let shown = String::from_utf8_lossy(&out.stdout);
    assert_eq!(shown.matches("No action taken.").count(), 1);
    assert_eq!(shown.matches("Enter forces output file:").count(), 5);
    assert!(!shown.contains("overwrite"), "W asks nothing");
    for name in ["out.txt", "out2.txt"] {
        let cli = std::fs::read(dir.join(name)).unwrap();
        assert_eq!(cli, std::fs::read(lib_dir.join(name)).unwrap(), "{name}");
        let cli = String::from_utf8(cli).unwrap();
        assert!(!cli.contains("stale"), "{name} was rewritten");
        let avl_text = std::fs::read_to_string(data.join(name))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(cli.lines().count(), avl_text.lines().count(), "{name}");
    }
    let mut left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["out.txt", "out2.txt"]);
    assert_eq!(std::fs::read_dir(&cwd).unwrap().count(), 0);
    for d in [&cwd, &dir, &lib_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// T1528: OPER's listing commands to files in `volar replay` (GETFILE's
/// append, overwrite and cancel) leave the library's files in `--dir`.
#[test]
fn listing_files_go_into_dir_as_the_library() {
    let data = workspace_root().join("tests/data/operlistfile");
    let keys_path = data.join("plane-file.keys");
    let keys = std::fs::read_to_string(&keys_path)
        .unwrap()
        .replace("\r\n", "\n");
    let cwd = scratch("listfile-cwd");
    let dir = scratch("listfile-cli");
    let lib_dir = scratch("listfile-lib");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&cwd)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(&keys_path)
        .arg("--dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    let text = library_text_in("plane", &keys, &lib_dir);
    assert!(out.stdout == text, "differs from the library");
    let shown = String::from_utf8_lossy(&out.stdout);
    assert_eq!(shown.matches("* Data not written").count(), 2);
    assert_eq!(shown.matches("* Filename error *").count(), 1);
    let listing = |d: &Path| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    };
    assert_eq!(listing(&dir), ["out1.txt", "out2.txt"]);
    assert_eq!(listing(&dir), listing(&lib_dir));
    for name in ["out1.txt", "out2.txt"] {
        let cli = std::fs::read(dir.join(name)).unwrap();
        assert!(!cli.is_empty(), "{name}");
        assert_eq!(cli, std::fs::read(lib_dir.join(name)).unwrap(), "{name}");
    }
    // `hm` overwrote out1.txt (the `fn` answers cancelled); out2.txt holds `fs`.
    let avl_lines = |f: &str| {
        std::fs::read_to_string(data.join(f))
            .unwrap()
            .replace("\r\n", "\n")
            .lines()
            .count()
    };
    let lines = |f: &str| {
        std::fs::read_to_string(dir.join(f))
            .unwrap()
            .lines()
            .count()
    };
    assert_eq!(lines("out1.txt"), avl_lines("hm-overwritten.txt"));
    assert_eq!(lines("out2.txt"), avl_lines("fs.txt"));
    assert_eq!(std::fs::read_dir(&cwd).unwrap().count(), 0);
    for d in [&cwd, &dir, &lib_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// T1529: `--check --round-off` on AVL's recorded plane sessions.
#[test]
fn check_round_off_on_recorded_sessions() {
    let run = |set: &str, keys: &str, round_off: bool| -> Output {
        let data = workspace_root().join("tests/data").join(set);
        let cwd = scratch(&format!("round-off-{set}-{round_off}"));
        let mut cmd = Command::cargo_bin("volar").unwrap();
        cmd.current_dir(&cwd)
            .arg("replay")
            .arg(runs_dir().join("plane.avl"))
            .arg(data.join(format!("{keys}.keys")))
            .arg("--check")
            .arg(data.join(format!("{keys}.log")));
        if round_off {
            cmd.arg("--round-off");
        }
        let out = cmd.output().unwrap();
        let _ = std::fs::remove_dir_all(&cwd);
        out
    };
    for (set, keys, commands) in [
        ("operw", "plane-w", 1),
        ("operlistfile", "plane-file", 1),
        ("opermrf", "plane-mrf", 3),
    ] {
        let out = run(set, keys, true);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{set}: {err}");
        let s = if commands == 1 { "" } else { "s" };
        let head =
            format!("the text matches AVL's log ({commands} top-level command{s}, apart from ");
        let at = err.find(&head).unwrap_or_else(|| panic!("{set}: {err}")) + head.len();
        let n: usize = err[at..].split(' ').next().unwrap().parse().unwrap();
        assert!(n > 0, "{set}");
        assert!(err.ends_with(" round-off numbers)\n"), "{set}: {err}");
        // Byte for byte, the trim's first step differs.
        let out = run(set, keys, false);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{set}: {err}");
        assert!(err.contains(": differs at line "), "{set}: {err}");
    }
    // MODE's W session: a mode shape differs by more than round-off.
    let out = run("modew", "plane-w", true);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    let avl_line = err.lines().find(|l| l.starts_with("  AVL:")).unwrap();
    assert!(
        avl_line.contains(" u  :") && avl_line.contains(" v  :"),
        "{err}"
    );
    // Without --check the option is refused.
    let cwd = scratch("round-off-alone");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&cwd)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(workspace_root().join("tests/data/operw/plane-w.keys"))
        .arg("--round-off")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--check <LOG>"));
    assert_eq!(std::fs::read_dir(&cwd).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&cwd);
}

/// T1529: the round-off rule on single lines, and in `check_log_with`.
#[test]
fn round_off_rules() {
    use volar_cli::logcheck::{Rules, same_apart_from_round_off as same};
    let check_log_with = |log: &[u8], segs: &[Vec<u8>], rules: Rules| {
        volar_cli::logcheck::check_log_with(log, segs, rules).map_err(|e| e.to_string())
    };
    let on = Rules {
        round_off: true,
        skip_mode_shapes: false,
    };
    assert_eq!(same("  CL = 0.1234", "  CL = 0.1234"), Some(0));
    // Both below 1e-9.
    assert_eq!(
        same(" -0.782E-34  0.187E-18", "  0.547E-33  0.468E-19"),
        Some(2)
    );
    // One unit of the last printed digit, not two.
    assert_eq!(same("  CL =   0.12345", "  CL =   0.12346"), Some(1));
    assert_eq!(same("  CL =   0.12345", "  CL =   0.12347"), None);
    assert_eq!(same(" 0.123E-04", " 0.124E-04"), Some(1));
    assert_eq!(same(" 0.123E-04", " 0.125E-04"), None);
    // `=` touching a number.
    assert_eq!(same(" x=-0.11337E-35", " x=-0.21337E-35"), Some(1));
    // Full precision: 1e-12 relative.
    assert_eq!(
        same(" 1.234567890123456E+00", " 1.234567890123457E+00"),
        Some(1)
    );
    assert_eq!(
        same(" 1.234567890123456E+00", " 1.234567890133456E+00"),
        None
    );
    // Touching fixed-width fields.
    assert_eq!(
        same(" -0.558E-01-0.335E-14", " -0.558E-01-0.912E-15"),
        Some(1)
    );
    // Words and lengths stay exact.
    assert_eq!(same("  CL = 0.1234", "  CD = 0.1234"), None);
    assert_eq!(same("  CL = 0.1234", "  CL = 0.12345"), None);
    assert_eq!(same("  CL =  0.1234", "  CL = 0.1234 "), None);
    // T1532: a blank may move inside a differing number only.
    assert_eq!(same(" a  0.2427E-34  b", " a  0.000       b"), Some(1));
    assert_eq!(same(" a  0.2427E-34  b", " a  0.000      b "), None);
    // A sign takes a blank.
    assert_eq!(same("  x  0.1E-20", "  x -0.3E-20"), Some(1));
    // In a log: the number of round-off numbers, and the first line that
    // is not round-off named as without the option.
    let log = b"x\n AVL   c>  a 0.1234\nb 0.111E-20\n AVL   c>  ";
    let segs = |s: &str| vec![s.as_bytes().to_vec()];
    assert_eq!(
        check_log_with(log, &segs("a 0.1235\nb 0.222E-20"), on),
        Ok(2)
    );
    assert!(check_log_with(log, &segs("a 0.1235\nb 0.222E-20"), Rules::default()).is_err());
    assert_eq!(
        check_log_with(log, &segs("a 0.1235\nc 0.111E-20"), on),
        Err("differs at line 3 of the log (top-level command 1):\n  AVL:  b 0.111E-20\n  VOLAR: c 0.111E-20".into())
    );
    assert_eq!(
        check_log_with(log, &segs("a 0.1237\nb 0.111E-20"), on),
        Err("differs at line 2 of the log (top-level command 1):\n  AVL:  a 0.1234\n  VOLAR: a 0.1237".into())
    );
    assert_eq!(
        check_log_with(log, &segs("a 0.1234\nb 0.111E-20"), on),
        Ok(0)
    );
}

/// T1530: `--check --round-off --skip-mode-shapes` on recorded MODE
/// sessions.
#[test]
fn check_mode_sessions_skipping_mode_shapes() {
    let run = |set: &str, keys: &str, flags: &[&str]| -> Output {
        let data = workspace_root().join("tests/data").join(set);
        let sample = keys.split('-').next().unwrap();
        let cwd = scratch(&format!("shapes-{set}-{keys}-{}", flags.len()));
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&cwd)
            .arg("replay")
            .arg(runs_dir().join(format!("{sample}.avl")))
            .arg(data.join(format!("{keys}.keys")))
            .arg("--check")
            .arg(data.join(format!("{keys}.log")))
            .args(flags)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&cwd);
        out
    };
    let both = ["--round-off", "--skip-mode-shapes"];
    for (set, keys) in [
        ("modew", "plane-w"),
        ("modew", "plane-cw"),
        ("modew", "supra-w"),
        ("modenc", "plane-nc"),
        ("modenc", "supra-n"),
        ("modes", "supra-s"),
    ] {
        let out = run(set, keys, &both);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{set}/{keys}: {err}");
        assert!(
            err.contains(" round-off or mode-shape numbers)"),
            "{set}/{keys}: {err}"
        );
    }
    // Each option alone stops modew's plane session: round-off trim
    // steps without --round-off, a mode shape without --skip-mode-shapes.
    let err_of = |flags: &[&str]| {
        let out = run("modew", "plane-w", flags);
        assert_eq!(out.status.code(), Some(1));
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let shapes = err_of(&["--skip-mode-shapes"]);
    let avl = shapes.lines().find(|l| l.starts_with("  AVL:")).unwrap();
    assert!(avl.contains("-0.145E+00"), "{shapes}");
    let round = err_of(&["--round-off"]);
    let avl = round.lines().find(|l| l.starts_with("  AVL:")).unwrap();
    assert!(avl.contains(" u  :") && avl.contains(" v  :"), "{round}");
    // Without --check the option is refused.
    let cwd = scratch("shapes-alone");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&cwd)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(workspace_root().join("tests/data/modew/plane-w.keys"))
        .arg("--skip-mode-shapes")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert_eq!(std::fs::read_dir(&cwd).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&cwd);
}

/// T1530: the mode-shape rule: the four lines after `  mode N:` may
/// differ in numbers only; labels, other lines and a fifth line stay
/// exact.
#[test]
fn mode_shape_rules() {
    use volar_cli::logcheck::Rules;
    let check_log_with = |log: &[u8], segs: &[Vec<u8>], rules: Rules| {
        volar_cli::logcheck::check_log_with(log, segs, rules).map_err(|e| e.to_string())
    };
    let skip = Rules {
        round_off: false,
        skip_mode_shapes: true,
    };
    let block = |v: &str, last: &str| {
        format!(
            "  mode 1:  -12.9031       0.00000    \n u  :     0.0000      v  :    {v}\n w  :  1.0\n q  :  1.0\n the:  1.0\n{last}"
        )
    };
    let log = format!(" AVL   c>  {}\n AVL   c>  ", block("0.4632", "after 1"));
    let segs = |s: String| vec![s.into_bytes()];
    assert_eq!(
        check_log_with(log.as_bytes(), &segs(block("-0.4332", "after 1")), skip),
        Ok(1)
    );
    assert!(
        check_log_with(
            log.as_bytes(),
            &segs(block("-0.4332", "after 1")),
            Rules::default()
        )
        .is_err()
    );
    // A label is not a number.
    let relabelled = block("-0.4332", "after 1").replace(" v  :", " r  :");
    assert!(check_log_with(log.as_bytes(), &segs(relabelled), skip).is_err());
    // The line after the four vector lines is compared exactly.
    assert_eq!(
        check_log_with(log.as_bytes(), &segs(block("0.4632", "after 2")), skip),
        Err(
            "differs at line 6 of the log (top-level command 1):\n  AVL:  after 1\n  VOLAR: after 2"
                .into()
        )
    );
    // So is the eigenvalue line.
    let moved = block("0.4632", "after 1").replace("-12.9031", "-12.9032");
    assert!(check_log_with(log.as_bytes(), &segs(moved), skip).is_err());
}

/// T1531: bd2 and bdc stop at a swapped pair of real modes.
#[test]
fn swapped_real_modes_stop_the_check() {
    for (name, line) in [("bd2", 405), ("bdc", 363)] {
        let data = workspace_root().join("tests/data/modenc");
        let cwd = scratch(&format!("swap-{name}"));
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&cwd)
            .arg("replay")
            .arg(runs_dir().join(format!("{name}.avl")))
            .arg(data.join(format!("{name}-n.keys")))
            .arg("--check")
            .arg(data.join(format!("{name}-n.log")))
            .args(["--round-off", "--skip-mode-shapes"])
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&cwd);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {err}");
        if volar_testdata::GLIBC_MATH {
            assert!(
                err.contains(&format!("differs at line {line} of the log")),
                "{name}: {err}"
            );
        }
        let pick = |tag: &str| {
            let l = err.lines().find(|l| l.starts_with(tag)).unwrap();
            let words: Vec<&str> = l.split_whitespace().collect();
            // `AVL: mode k: re im`
            assert_eq!(words[1], "mode", "{name}: {l}");
            (
                words[2].to_string(),
                words[3].to_string(),
                words[4].to_string(),
            )
        };
        let (avl_k, avl_re, avl_im) = pick("  AVL:");
        let (volar_k, volar_re, volar_im) = pick("  VOLAR:");
        assert_eq!(avl_k, volar_k, "{name}");
        // Both real, and AVL's eigenvalue is one VOLAR lists elsewhere in
        // the same listing: a swap, not a wrong value.
        assert_eq!(
            (avl_im.as_str(), volar_im.as_str()),
            ("0.00000", "0.00000"),
            "{name}"
        );
        assert_ne!(avl_re, volar_re, "{name}");
        let text = String::from_utf8_lossy(&out.stdout);
        let at = text
            .find(&format!("  mode {avl_k}  {volar_re} "))
            .or_else(|| text.find(&format!("  mode {avl_k} {volar_re} ")))
            .unwrap_or_else(|| panic!("{name}: VOLAR's line"));
        let listing = &text[..at];
        let start = listing.rfind("  mode 1:").unwrap();
        // The listing ends where the next one's first mode begins.
        let end = text[at..].find("  mode 1:").map_or(text.len(), |e| e + at);
        let same_listing = &text[start..end];
        assert!(
            same_listing
                .lines()
                .any(|l| l.starts_with("  mode")
                    && l.split_whitespace().nth(2) == Some(avl_re.as_str())),
            "{name}: {avl_re} not in VOLAR's listing"
        );
    }
}

/// T1532: the remaining recorded MODE sessions, and plane without a
/// `.run` file (the default run case takes the mass file's values).
#[test]
fn other_mode_sessions_match_their_logs() {
    let both = ["--round-off", "--skip-mode-shapes"];
    let check = |cwd: &Path, avl: &Path, set: &str, keys: &str, dir: Option<&Path>| -> Output {
        let data = workspace_root().join("tests/data").join(set);
        let mut cmd = Command::cargo_bin("volar").unwrap();
        cmd.current_dir(cwd)
            .arg("replay")
            .arg(avl)
            .arg(data.join(format!("{keys}.keys")))
            .arg("--check")
            .arg(data.join(format!("{keys}.log")))
            .args(both);
        if let Some(d) = dir {
            cmd.arg("--dir").arg(d);
        }
        cmd.output().unwrap()
    };
    // `D` reads plane.eig and supra.eig from the folder, and
    // ../../../tests/data/modeoverlay/bad.eig from it as AVL did from
    // reference/avl-3.52/runs.
    let root = scratch("other-modes");
    let dir = root.join("a/b/c");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(root.join("tests/data/modeoverlay")).unwrap();
    for f in ["plane.eig", "supra.eig"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    std::fs::copy(
        workspace_root().join("tests/data/modeoverlay/bad.eig"),
        root.join("tests/data/modeoverlay/bad.eig"),
    )
    .unwrap();
    for (set, keys, sample, commands) in [
        ("modeoverlay", "plane-overlay", "plane", 2),
        ("modesession", "supra-session", "supra", 2),
        ("modes", "plane-s", "plane", 1),
    ] {
        let out = check(
            &root,
            &runs_dir().join(format!("{sample}.avl")),
            set,
            keys,
            Some(&dir),
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{keys}: {err}");
        let s = if commands == 1 { "" } else { "s" };
        assert!(
            err.contains(&format!("({commands} top-level command{s}, apart from ")),
            "{keys}: {err}"
        );
    }
    // The overlays only read; plane's S wrote plane.sys (mode_s.rs
    // checks its numbers against AVL's).
    let mut left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["plane.eig", "plane.sys", "supra.eig"]);
    // Plane without a .run file, as AVL was started for modenorun.
    let norun = root.join("norun");
    std::fs::create_dir_all(&norun).unwrap();
    for f in ["plane.avl", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), norun.join(f)).unwrap();
    }
    let out = check(
        &norun,
        Path::new("plane.avl"),
        "modenorun",
        "plane-norun-n",
        None,
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("  D  air dens. = 0.2378E-02  slug/ft^3"),
        "{text}"
    );
    assert!(!text.contains("air dens. =  1.000"));
    let _ = std::fs::remove_dir_all(&root);
}

/// T1533: OPER without a `.run` file starts from AVL's `RUNINI` case with
/// the mass file's values.
#[test]
fn oper_without_a_run_file_matches_avl() {
    let dir = scratch("oper-norun");
    for f in ["plane.avl", "plane.mass"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let data = workspace_root().join("tests/data/opernorun");
    let run = |round_off: bool| {
        let mut cmd = Command::cargo_bin("volar").unwrap();
        cmd.current_dir(&dir)
            .arg("replay")
            .arg("plane.avl")
            .arg(data.join("plane-norun-x.keys"))
            .arg("--check")
            .arg(data.join("plane-norun-x.log"));
        if round_off {
            cmd.arg("--round-off");
        }
        cmd.output().unwrap()
    };
    let out = run(true);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(err.contains("(1 top-level command, apart from "), "{err}");
    let text = String::from_utf8_lossy(&out.stdout);
    for line in [
        "      D  air dens. = 0.2378E-02  slug/ft^3",
        "      M  mass      = 0.1773      slug",
        "      IXX Ixx      =  1.350      slug-ft^2",
    ] {
        assert!(text.contains(line), "{line}");
    }
    // Byte for byte only the trim step's signed zeros differ.
    let out = run(false);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("-0.000E+00"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1534: a bad `.run` file starts the replay from `RUNINI`'s case, as a
/// missing one does.
#[test]
fn bad_run_file_starts_like_no_run_file() {
    let keys = "oper\nm\n\n\nquit\n";
    let text_in = |tag: &str, run: Option<&Path>| {
        let dir = scratch(tag);
        for f in ["plane.avl", "plane.mass"] {
            std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
        }
        if let Some(r) = run {
            std::fs::copy(r, dir.join("plane.run")).unwrap();
        }
        std::fs::write(dir.join("m.keys"), keys).unwrap();
        let out = replay(&dir, Path::new("plane.avl"), Path::new("m.keys"));
        assert!(
            out.status.success(),
            "{tag}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let _ = std::fs::remove_dir_all(&dir);
        String::from_utf8(out.stdout).unwrap()
    };
    let bad = workspace_root().join("tests/data/operfile/bad.run");
    let with_bad = text_in("bad-run", Some(&bad));
    let without = text_in("no-run", None);
    assert_eq!(with_bad, without);
    for line in [
        "      D  air dens. = 0.2378E-02  slug/ft^3",
        "      M  mass      = 0.1773      slug",
    ] {
        assert!(with_bad.contains(line), "{line}");
    }
    // With plane.run itself the menu starts from its own case.
    let with_run = text_in("plane-run", Some(&runs_dir().join("plane.run")));
    assert_ne!(with_run, without);
}

/// T1535: the help names the default run case and the `--dir` files.
#[test]
fn help_names_the_default_case_and_dir_files() {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args(["replay", "--help"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let help = String::from_utf8(out.stdout).unwrap();
    let flat = help.split_whitespace().collect::<Vec<_>>().join(" ");
    for phrase in [
        "Without a .run file, or with one that reads no run case, the replay starts from AVL's \
         default run case, which takes the mass file's mass, inertia, gravity and density",
        "(OPER's S, F, W and listings to files, MODE's D, W and S)",
    ] {
        assert!(flat.contains(phrase), "{phrase}\n{help}");
    }
}

/// T1538: the recorded sessions that `--check` can't match, with the
/// reason and the log's line (`None`: the replay stops before `quit`, so
/// there is no verdict).
const KNOWN_MISMATCHES: [(&str, Option<usize>, &str); 6] = [
    (
        "conset/plane-shared",
        None,
        "a shared constraint makes the trim singular: VOLAR stops where AVL goes on with NaN (T767)",
    ),
    (
        "modenc/bd2-n",
        Some(405),
        "two real modes listed in the other order (T1018, T1531)",
    ),
    (
        "modenc/bdc-n",
        Some(363),
        "two real modes listed in the other order (T1018, T1531)",
    ),
    (
        "operspan/supra-s",
        Some(521),
        "the C.P. of a strip whose loads are round-off (noise C.P.)",
    ),
    (
        "refreset/bd-re-y",
        Some(156),
        "AVL prints OPER's unset local YREF; VOLAR starts it at 0 (T779)",
    ),
    (
        "trimsing/plane-g0",
        None,
        "the aileron moves nothing, so the Newton system is singular: VOLAR stops where AVL goes on with NaN (T767)",
    ),
];

/// T1539: a recorded session's folder as its README describes: `cwd`
/// gets the files AVL had beside the `.avl` file, `files` (the `--dir`
/// folder) those the menus read. Returns the `.avl` file to replay.
fn set_up(name: &str, sample: &str, cwd: &Path, files: &Path) -> PathBuf {
    let data = workspace_root().join("tests/data");
    std::fs::create_dir_all(files).unwrap();
    let copy = |from: PathBuf, to: PathBuf| {
        std::fs::copy(&from, &to).unwrap_or_else(|e| panic!("{}: {e}", from.display()));
    };
    let own_plane = |run: Option<PathBuf>| {
        for f in ["plane.avl", "plane.mass"] {
            copy(runs_dir().join(f), cwd.join(f));
        }
        if let Some(r) = run {
            copy(r, cwd.join("plane.run"));
        }
        cwd.join("plane.avl")
    };
    match name {
        "modenorun/plane-norun-n"
        | "norunparams/plane-norun"
        | "norunparams/plane-mset"
        | "opernorun/plane-norun-x" => own_plane(None),
        "force-options/plane-nodrag" => {
            let avl = own_plane(Some(runs_dir().join("plane.run")));
            copy(data.join("force-options/plane-cdcl.avl"), avl.clone());
            avl
        }
        "norunparams/plane-badrun" => own_plane(Some(data.join("norunparams/plane-bad.run"))),
        "trimsing/plane-g0" => data.join("trimsing/plane-g0.avl"),
        "designoptions/supra-case" => {
            copy(runs_dir().join("supra.run"), files.join("supra.run"));
            runs_dir().join("supra.avl")
        }
        "operfile/supra-file" => {
            copy(runs_dir().join("supra.run"), files.join("supra.run"));
            for f in ["bad.run", "warn.run"] {
                copy(data.join("operfile").join(f), files.join(f));
            }
            runs_dir().join("supra.avl")
        }
        "casecmd/plane-case" | "casecmd/plane-case-ask" => {
            for f in ["machs.run", "bad.run"] {
                copy(data.join("casecmd").join(f), files.join(f));
            }
            copy(runs_dir().join("plane.run"), files.join("plane.run"));
            runs_dir().join("plane.avl")
        }
        "casecmd/plane-norun" | "casecmd/plane-unset" => {
            // T3219, T3220: bad.run leaves no run case.
            for f in [
                "plane.avl",
                "plane.mass",
                "plane.run",
                "vanilla.avl",
                "sd7037.dat",
            ] {
                copy(runs_dir().join(f), files.join(f));
            }
            copy(data.join("casecmd/bad.run"), files.join("bad.run"));
            files.join("plane.avl")
        }
        "changelistings/plane-fetch" => {
            copy(runs_dir().join("plane.run"), files.join("plane.run"));
            runs_dir().join("plane.avl")
        }
        _ if name.starts_with("loadcmd/") || name == "designoptions/testdes-load" => {
            for f in std::fs::read_dir(runs_dir()).unwrap() {
                let f = f.unwrap().path();
                if f.extension()
                    .is_some_and(|x| x == "avl" || x == "dat" || x == "mass")
                {
                    copy(f.clone(), files.join(f.file_name().unwrap()));
                }
            }
            copy(data.join("loadcmd/late.avl"), files.join("late.avl"));
            runs_dir().join(format!("{sample}.avl"))
        }
        _ if name.starts_with("menuflags/") => {
            for f in std::fs::read_dir(runs_dir()).unwrap() {
                let f = f.unwrap().path();
                let own = f.file_stem().is_some_and(|s| s == sample);
                if own || f.extension().is_some_and(|x| x == "dat") {
                    copy(f.clone(), files.join(f.file_name().unwrap()));
                }
            }
            runs_dir().join(format!("{sample}.avl"))
        }
        "masscmd/plane-mass" => {
            copy(runs_dir().join("supra.mass"), files.join("supra.mass"));
            runs_dir().join("plane.avl")
        }
        "masscmd/plane-badmass" => {
            copy(data.join("masscmd/bad.mass"), files.join("bad.mass"));
            runs_dir().join("plane.avl")
        }
        "masscmd/plane-masswarn" => {
            for f in ["past", "eleven", "short", "again", "unitcut"] {
                let name = format!("{f}.mass");
                copy(data.join("masscmd").join(&name), files.join(&name));
            }
            runs_dir().join("plane.avl")
        }
        "masscmd/plane-splitunit" => {
            for name in ["splitunit.mass", "latin.mass", "unitcut.mass"] {
                copy(data.join("masscmd").join(name), files.join(name));
            }
            runs_dir().join("plane.avl")
        }
        "masscmd/plane-splitstart" => {
            // The file beside plane.avl has the cut unit name.
            for name in ["plane.avl", "plane.run"] {
                copy(runs_dir().join(name), files.join(name));
            }
            copy(
                data.join("masscmd/splitunit.mass"),
                files.join("plane.mass"),
            );
            files.join("plane.avl")
        }
        "accents/plane-latin1" | "accents/plane-utf8" | "accents/plane-mixed" => {
            let folder = if name.ends_with("utf8") {
                "utf8"
            } else {
                "latin1"
            };
            let from = data.join("accents").join(folder);
            for f in ["plane.avl", "plane.mass", "plane.run", "rumpf.dat"] {
                copy(from.join(f), files.join(f));
            }
            files.join("plane.avl")
        }
        "marks/plane-marks" => {
            // T3213: the files it loads start with a byte order mark.
            for f in std::fs::read_dir(data.join("marks")).unwrap() {
                let f = f.unwrap().path();
                copy(f.clone(), files.join(f.file_name().unwrap()));
            }
            runs_dir().join("plane.avl")
        }
        "accents/plane-midway-mass" | "accents/plane-midway-load" => {
            // The first Latin-1 file comes after names typed in UTF-8.
            let midway = data.join("accents/midway");
            for f in ["plane.avl", "plane.mass", "plane.run"] {
                copy(runs_dir().join(f), files.join(f));
            }
            copy(midway.join("wing.avl"), files.join("fl\u{fc}gel.avl"));
            copy(
                midway.join("units.mass"),
                files.join("gr\u{f6}\u{df}e.mass"),
            );
            let plain = runs_dir().join("plane.mass");
            copy(plain, files.join("gr\u{f6}\u{df}er.mass"));
            files.join("plane.avl")
        }
        "accents/plane-run-start" | "accents/plane-run-case" => {
            // T3845: a run case file whose title is Latin-1.
            let from = data.join("accents");
            for f in ["plane.avl", "plane.mass", "plane.run", "rumpf.dat"] {
                copy(from.join("utf8").join(f), files.join(f));
            }
            copy(from.join("latin1/plane.run"), files.join("plain.run"));
            let start = name.ends_with("start");
            let to = if start { "plane.run" } else { "title.run" };
            copy(from.join("midway/title.run"), files.join(to));
            files.join("plane.avl")
        }
        "accents/plane-model-names" => {
            // A Latin-1 mass file beside a model with UTF-8 names.
            for f in ["plane.avl", "plane.mass", "plane.run", "rumpf.dat"] {
                copy(data.join("accents/utf8").join(f), files.join(f));
            }
            copy(
                data.join("accents/midway/units.mass"),
                files.join("units.mass"),
            );
            files.join("plane.avl")
        }
        "accents/plane-model-units" => {
            // A Latin-1 model loaded beside a mass file's UTF-8 units.
            for f in ["plane.avl", "plane.mass", "plane.run"] {
                copy(runs_dir().join(f), files.join(f));
            }
            let midway = data.join("accents/midway");
            copy(midway.join("units-utf8.mass"), files.join("whole.mass"));
            copy(midway.join("wing.avl"), files.join("fl\u{fc}gel.avl"));
            files.join("plane.avl")
        }
        "cut-names/plane-load" => {
            for f in ["cut.avl", "cut.run", "rumpf.dat"] {
                copy(data.join("cut-names").join(f), files.join(f));
            }
            for f in ["plane.avl", "plane.mass", "plane.run"] {
                copy(runs_dir().join(f), files.join(f));
            }
            files.join("plane.avl")
        }
        "accents/plane-names-latin1" | "accents/plane-names-utf8" => {
            // `MASS`, `LOAD` and `CASE` read files with accented names.
            let from = data.join("accents/latin1");
            for (f, copies) in [
                ("plane.avl", &["plane.avl", "fl\u{fc}gel.avl"][..]),
                ("plane.mass", &["plane.mass", "gr\u{f6}\u{df}e.mass"]),
                ("plane.run", &["plane.run", "f\u{e4}lle.run"]),
                ("rumpf.dat", &["rumpf.dat"]),
            ] {
                for to in copies {
                    copy(from.join(f), files.join(to));
                }
            }
            files.join("plane.avl")
        }
        "opermach/plane-machs" => {
            copy(data.join("opermach/machs.run"), files.join("machs.run"));
            runs_dir().join("plane.avl")
        }
        "modeoverlay/plane-overlay" | "modesession/supra-session" => {
            // `D` reads ../../../tests/data/modeoverlay/bad.eig too.
            for f in ["plane.eig", "supra.eig"] {
                copy(runs_dir().join(f), files.join(f));
            }
            let up = files.join("../../../tests/data/modeoverlay");
            std::fs::create_dir_all(&up).unwrap();
            copy(data.join("modeoverlay/bad.eig"), up.join("bad.eig"));
            runs_dir().join(format!("{sample}.avl"))
        }
        "names-in-names/wing" => {
            for f in ["wing.avl", "wing.run"] {
                copy(data.join("names-in-names").join(f), files.join(f));
            }
            files.join("wing.avl")
        }
        "runchk/supra-shared" => {
            // Its `W` writes /tmp/runchk.eig, which AVL found absent when
            // the log was recorded; an old copy would add VOLAR's
            // overwrite question.
            let _ = std::fs::remove_file("/tmp/runchk.eig");
            runs_dir().join("supra.avl")
        }
        _ => runs_dir().join(format!("{sample}.avl")),
    }
}

#[test]
fn every_recorded_session_matches_or_is_known() {
    let data = workspace_root().join("tests/data");
    let mut sessions = Vec::new();
    for set in std::fs::read_dir(&data).unwrap() {
        let set = set.unwrap().path();
        if !set.is_dir() {
            continue;
        }
        for f in std::fs::read_dir(&set).unwrap() {
            let keys = f.unwrap().path();
            if keys.extension().is_none_or(|x| x != "keys") || !keys.with_extension("log").exists()
            {
                continue;
            }
            let stem = keys.file_stem().unwrap().to_string_lossy().into_owned();
            let sample = stem.split('-').next().unwrap().to_string();
            if runs_dir().join(format!("{sample}.avl")).exists() {
                let name = format!("{}/{stem}", set.file_name().unwrap().to_string_lossy());
                sessions.push((name, sample, keys));
            }
        }
    }
    sessions.sort();
    let root = scratch("every-session");
    let mut without_avl = 0;
    let mut failed: Vec<(String, Option<usize>)> = Vec::new();
    for (k, (name, sample, keys)) in sessions.iter().enumerate() {
        let cwd = root.join(k.to_string());
        let files = cwd.join("a/b/c");
        std::fs::create_dir_all(&cwd).unwrap();
        // T1056: most sessions were started as `avl plane`, which AVL says
        // it can't open before it tries plane.avl.
        let mut avl = set_up(name, sample, &cwd, &files);
        let log = std::fs::read(keys.with_extension("log")).unwrap();
        let typed = b"\n ** Open error on file: ";
        if log.windows(typed.len()).any(|w| w == typed) {
            avl.set_extension("");
            without_avl += 1;
        }
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&cwd)
            .arg("replay")
            .arg(avl)
            .arg(keys)
            .arg("--dir")
            .arg(&files)
            .arg("--check")
            .arg(keys.with_extension("log"))
            .args(["--start-up", "--json", "--round-off", "--skip-mode-shapes"])
            .output()
            .unwrap();
        // T3135: these sessions type what the main menu does not have, and
        // T3211: one starts with a byte order mark, which its note names.
        assert_eq!(
            String::from_utf8_lossy(&out.stderr).contains(": the main menu has no command"),
            name.starts_with("topunknown/") && name != "topunknown/plane-mark",
            "{name}"
        );
        // T3575, T3580: every run file they save reads back, and only one
        // session's says what AVL takes for something else.
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!err.contains("does not read back"), "{name}");
        assert_eq!(
            err.contains(" is read as "),
            name == "names-in-names/wing",
            "{name}"
        );
        if out.stdout.is_empty() {
            assert_ne!(out.status.code(), Some(0), "{name}");
            failed.push((name.clone(), None));
            continue;
        }
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        if v["matched"] == true {
            assert_eq!(out.status.code(), Some(0), "{name}");
        } else {
            assert_eq!(out.status.code(), Some(1), "{name}");
            let line = v["line"].as_u64().map(|l| usize::try_from(l).unwrap());
            failed.push((name.clone(), line));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    let known: Vec<(String, Option<usize>)> = KNOWN_MISMATCHES
        .iter()
        .map(|(n, l, _)| ((*n).to_string(), *l))
        .collect();
    let names =
        |v: &[(String, Option<usize>)]| v.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    for (n, _) in &known {
        assert!(
            sessions.iter().any(|(s, _, _)| s == n),
            "{n} is not recorded"
        );
    }
    if volar_testdata::GLIBC_MATH {
        assert_eq!((sessions.len(), without_avl), (207, 175));
        assert_eq!(failed, known);
    } else {
        // Each known mismatch still fails, whatever the last digits.
        let f = names(&failed);
        for n in names(&known) {
            assert!(f.contains(&n), "{n} matches off glibc");
        }
    }
}

/// T3908: each way that keystrokes stop a menu is told in a sentence.
#[test]
fn every_stop_is_a_sentence() {
    let dir = scratch("sentences");
    let crash =
        " ---------------------------------------------\n Run case  1:  a\n\n alpha -> CL =\n";
    std::fs::write(dir.join("crash.run"), crash).unwrap();
    let plane = runs_dir().join("plane.avl");
    let singular = workspace_root().join("tests/data/trimsing/plane-g0.avl");
    let mach = "AVL never ends after an MN line with a Mach number outside its range (MN alone asks \
                for it again)";
    let cut = "line 4 of the run case file ends before its number, where AVL ends with \"Fortran \
               runtime error: End of file\"";
    for (model, keys, menu, says) in [
        (&plane, "oper\nm\nmn 5\n", "OPER", mach),
        (&plane, "mode\nm\nmn 5\n", "MODE", mach),
        (&plane, "oper\nf\ncrash.run\n", "OPER", cut),
        (&plane, "case crash.run\n", "CASE", cut),
        (
            &singular,
            "oper\na c 0.5\nd1 rm 0\nx\n",
            "OPER",
            "the trim can't be solved (matrix is singular: zero pivot in column 6), where AVL goes \
             on with NaN",
        ),
        (
            &singular,
            "oper\na c 0.5\nd1 rm 0\nxx\n",
            "OPER",
            "the trim can't be solved (matrix is singular: zero pivot in column 6), where AVL goes \
             on with NaN",
        ),
    ] {
        std::fs::write(dir.join("t.keys"), keys).unwrap();
        let out = replay(&dir, model, Path::new("t.keys"));
        assert_eq!(out.status.code(), Some(1), "{keys:?}");
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        let want = format!("volar replay: t.keys: {menu} stopped: {says}");
        assert_eq!(err.lines().last(), Some(want.as_str()), "{keys:?}");
    }
}

/// T3909: so is a run case file that stops AVL as it starts.
#[test]
fn a_start_up_that_stops_is_a_sentence() {
    let dir = scratch("start-stop");
    std::fs::copy(runs_dir().join("plane.avl"), dir.join("plane.avl")).unwrap();
    let crash =
        " ---------------------------------------------\n Run case  1:  a\n\n alpha -> CL =\n";
    std::fs::write(dir.join("plane.run"), crash).unwrap();
    std::fs::write(dir.join("t.keys"), "quit\n").unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .args(["replay", "plane.avl", "t.keys", "--start-up"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(
        err.lines().last(),
        Some(
            "volar replay: plane.avl: plane.run: line 4: a blank value or run-case index; AVL \
             3.52 stops with \"Fortran runtime error: End of file\""
        ),
        "{err}"
    );
}

/// T3906: a NaN state that OPER left ends MODE's `N`, where AVL's eigenvalue
/// solver never ends; after OPER's `I` it goes on.
#[test]
fn mode_stops_at_a_nan_state() {
    let dir = scratch("mode-nan");
    let run = |clear: &str, command: &str| {
        let keys = format!("oper\na a nan\nx\na a 2\n{clear}\nmode\n{command}\n\nquit\n");
        std::fs::write(dir.join("t.keys"), keys).unwrap();
        let out = replay(&dir, &runs_dir().join("plane.avl"), Path::new("t.keys"));
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.code(), text(&out.stdout), text(&out.stderr))
    };
    let (code, out, err) = run("", "n");
    assert_eq!(code, Some(1));
    assert!(out.ends_with(" Trim convergence failed\n"), "{out}");
    assert_eq!(
        err.lines().last(),
        Some(
            "volar replay: t.keys: MODE stopped: the state of run case 1 is NaN, which an \
             earlier trim left: AVL's eigenvalue solver never ends on it (OPER's I command \
             clears the state)"
        )
    );
    let (code, out, err) = run("i\n", "n");
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("  mode 1:"), "{out}");
}

/// T2791: the files `OB` reads and writes (points, and `OUTOB`'s listings),
/// byte for byte AVL's.
#[test]
fn the_survey_files_are_avls() {
    let data = workspace_root().join("tests/data/offbody/files");
    let dir = scratch("survey-files");
    let read = |p: std::path::PathBuf| String::from_utf8(std::fs::read(p).unwrap()).unwrap();
    std::fs::copy(data.join("pts.txt"), dir.join("pts.txt")).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("vanilla.avl"))
        .arg(data.join("vanilla-files.keys"))
        .arg("--check")
        .arg(data.join("vanilla-files.log"))
        .args(["--start-up", "--round-off"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    for name in ["new.txt", "out.txt", "two.txt"] {
        let (ours, avl) = (read(dir.join(name)), read(data.join(name)));
        if volar_testdata::GLIBC_MATH || name == "new.txt" {
            assert_eq!(ours, avl, "{name}");
        } else {
            assert_eq!(ours.lines().count(), avl.lines().count(), "{name}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2791: running the survey sets the body's strengths about the reference
/// point of that moment (`OBAIC` calls `SRDSET`): the next `X` has the body
/// forces AVL recorded, and others without the survey.
#[test]
fn a_survey_sets_the_body_strengths_again() {
    let keys = workspace_root().join("tests/data/offbody/bd-sources.keys");
    let dir = scratch("survey-sources");
    let typed = std::fs::read_to_string(&keys).unwrap().replace('\r', "");
    let survey = "ob\nx\nf\n\n\n";
    assert_eq!(typed.matches(survey).count(), 1);
    std::fs::write(dir.join("without.keys"), typed.replace(survey, "")).unwrap();
    let body = |keys: &Path| -> Vec<String> {
        let out = replay(&dir, &runs_dir().join("bd.avl"), keys);
        assert!(out.status.success());
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.lines()
            .filter(|l| l.ends_with("Fuse pod") && l.starts_with("    1 "))
            .map(|l| l.split_whitespace().nth(6).unwrap().to_string())
            .collect()
    };
    assert_eq!(body(&keys), ["-0.013005", "-0.017219"]);
    assert_eq!(body(Path::new("without.keys")), ["-0.013005", "-0.017220"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2783: what OPER's `O` and `RE` menus were left with reaches MODE's trims,
/// also without an `X` in between: each recorded session (all replayed by
/// [`every_recorded_session_matches_or_is_known`]) has its own eigenvalues.
#[test]
fn mode_follows_the_oper_menus() {
    let data = workspace_root().join("tests/data/modeoptions");
    let dir = scratch("mode-options");
    let modes = |text: &[u8]| -> Vec<String> {
        String::from_utf8_lossy(text)
            .lines()
            .filter(|l| l.starts_with("  mode "))
            .map(|l| l.trim_end().to_string())
            .collect()
    };
    let mut seen: Vec<(&str, Vec<String>)> = Vec::new();
    for name in [
        "std", "rates", "geom", "both", "bref", "refs", "core", "ground",
    ] {
        let keys = data.join(format!("plane-{name}.keys"));
        let out = replay(&dir, &runs_dir().join("plane.avl"), &keys);
        assert!(out.status.success(), "{name}");
        let ours = modes(&out.stdout);
        assert_eq!(ours.len(), 8, "{name}");
        if volar_testdata::GLIBC_MATH {
            let avl = std::fs::read(keys.with_extension("log")).unwrap();
            assert_eq!(ours, modes(&avl), "{name}");
        }
        for (other, theirs) in &seen {
            assert_ne!(theirs, &ours, "{other} and {name}");
        }
        seen.push((name, ours));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1540: `MSET i` at the top level.
#[test]
fn mset_stores_the_mass_file() {
    let dir = scratch("mset");
    let text_of = |first: &str| -> Output {
        let keys = format!("{first}oper\nm\n\n\nquit\n");
        std::fs::write(dir.join("k.keys"), keys).unwrap();
        replay(&dir, &runs_dir().join("plane.avl"), Path::new("k.keys"))
    };
    let plain = text_of("");
    let all = text_of("mset 0\n");
    let one = text_of("mset 1\n");
    let past = text_of("mset 2\n");
    for out in [&plain, &all, &one, &past] {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    // plane.run's density against plane.mass's.
    let (p, a) = (
        String::from_utf8_lossy(&plain.stdout),
        String::from_utf8_lossy(&all.stdout),
    );
    assert!(p.contains("      D  air dens. = 0.5846E-03  slug/ft^3"));
    assert!(a.contains("      D  air dens. = 0.2378E-02  slug/ft^3"));
    // MASPUT stores RINER0's off-diagonals, negated products of zero.
    assert!(a.contains("      IXY Ixy      = -0.000      slug-ft^2"));
    assert_eq!(all.stdout, one.stdout, "one case: 0 and 1 are the same");
    assert_eq!(past.stdout, plain.stdout, "out of range: nothing");
    // A number that is not whole: AVL's GETINT fails; the replay stops.
    let half = text_of("mset 1.5\n");
    assert_eq!(half.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&half.stderr)
            .contains("the top-level command \"MSET\" is not replayed")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1541: `MSET`'s question, against AVL's recorded session.
#[test]
fn mset_asks_as_avl_does() {
    let data = workspace_root().join("tests/data/msetask");
    let dir = scratch("mset-ask");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(data.join("plane-mset-ask.keys"))
        .arg("--check")
        .arg(data.join("plane-mset-ask.log"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(
        err.contains("the text matches AVL's log (5 top-level commands)"),
        "{err}"
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        text.matches(" Enter index of target run case (0=all, -1=abort):  0\n")
            .count(),
        4
    );
    let dens: Vec<&str> = text.lines().filter(|l| l.contains("air dens.")).collect();
    assert_eq!(
        dens,
        [
            "      D  air dens. = 0.5846E-03  slug/ft^3",
            "      D  air dens. = 0.2378E-02  slug/ft^3"
        ]
    );
    // The keystrokes end inside the question.
    std::fs::write(dir.join("end.keys"), "mset\nx\n").unwrap();
    let out = replay(&dir, &runs_dir().join("plane.avl"), Path::new("end.keys"));
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout)
            .matches("Enter index of target run case")
            .count(),
        2
    );
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("MSET stopped: the keystrokes end inside the menu")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1542: `CINI` and `?` against AVL's recorded session.
#[test]
fn cini_and_menu_as_avl() {
    let data = workspace_root().join("tests/data/cini");
    let dir = scratch("cini");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(data.join("plane-cini.keys"))
        .arg("--check")
        .arg(data.join("plane-cini.log"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(
        err.contains("the text matches AVL's log (4 top-level commands)"),
        "{err}"
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.matches("\n Initializing run cases...\n").count(), 1);
    let after = &text[text.find("Initializing run cases").unwrap()..];
    assert!(after.contains(" Operation of run case 1/1:   -unnamed-"));
    assert!(after.contains("      D  air dens. = 0.2378E-02  slug/ft^3"));
    assert!(text.ends_with("   NAME s  Specify new configuration name\n"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3137: what `CINI`, `MASS`, `MSET`, `NAME`, `CASE` and `LOAD` leave of a
/// solution of a configuration with a body: `LOAD` alone builds the matrices
/// anew, and until then the bodies' part of the rate derivatives keeps the
/// reference point of the session's first `X`.
#[test]
fn the_main_menu_keeps_the_bodies_reference_as_avl() {
    let data = workspace_root().join("tests/data/menuflags");
    for (sample, first, after_mset) in [
        ("bd", "-12.192474", ["-12.079108", "-12.079592"]),
        ("supra", "-17.020278", ["-16.941260", "-16.942037"]),
    ] {
        let dir = scratch(&format!("menuflags-{sample}"));
        for ext in ["avl", "run", "mass"] {
            let file = format!("{sample}.{ext}");
            std::fs::copy(runs_dir().join(&file), dir.join(&file)).unwrap();
        }
        for f in std::fs::read_dir(runs_dir()).unwrap() {
            let f = f.unwrap();
            if f.path().extension().is_some_and(|e| e == "dat") {
                std::fs::copy(f.path(), dir.join(f.file_name())).unwrap();
            }
        }
        let cmq = |text: &str| -> Vec<String> {
            let lines = text.lines().filter_map(|l| l.split_once("Cmq ="));
            lines
                .map(|(_, rest)| rest.split_whitespace().next().unwrap().to_string())
                .collect()
        };
        let avl = dir.join(format!("{sample}.avl"));
        let session = |keys: &Path, log: &[&std::ffi::OsStr]| -> String {
            let mut c = Command::cargo_bin("volar").unwrap();
            c.current_dir(&dir).arg("replay").arg(&avl).arg(keys);
            let out = c.args(log).output().unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{sample}: {err}");
            String::from_utf8(out.stdout).unwrap()
        };
        let log = data.join(format!("{sample}-flags.log"));
        let options = ["--round-off".as_ref(), "--check".as_ref(), log.as_os_str()];
        let text = session(&data.join(format!("{sample}-flags.keys")), &options);
        for built in [
            "Building normalwash AIC matrix...",
            "Building source+doublet strength",
        ] {
            assert_eq!(text.matches(built).count(), 2, "{sample} {built}");
        }
        let load = text.rfind(" Building body: ").unwrap();
        assert!(load < text.rfind("Building normalwash AIC matrix...").unwrap());
        // Two cases, then after CINI, MASS, MSET, NAME, CASE and LOAD.
        let kept = cmq(&text);
        assert_eq!(kept.len(), 8, "{kept:?}");
        assert_eq!([&kept[0], &kept[6], &kept[7]], [first; 3]);
        assert_eq!(kept[2], kept[3]);
        assert_eq!([&kept[4], &kept[5]], [after_mset[0]; 2]);
        // Without an `X` before them the point is the mass file's.
        let keys = format!("CINI\nMASS {sample}.mass\nMSET 0\nOPER\nX\nST\n\n\n\nQUIT\n");
        std::fs::write(dir.join("fresh.keys"), keys).unwrap();
        assert_eq!(cmq(&session(Path::new("fresh.keys"), &[])), [after_mset[1]]);
        // docs/avl-session-state.md's column of the sample.
        let page = volar_testdata::doc_text("docs/avl-session-state.md");
        let rows = ["solved once before", "not solved before"];
        for (row, value) in rows.iter().zip(after_mset) {
            let start = format!("| {row} |");
            let line = page.lines().find(|l| l.starts_with(&start)).unwrap();
            let column = if sample == "bd" { 2 } else { 3 };
            assert_eq!(line.split('|').nth(column).unwrap().trim(), value);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// T1543: `NAME` against AVL's recorded session and `.eig` file.
#[test]
fn name_as_avl() {
    let data = workspace_root().join("tests/data/name");
    let dir = scratch("name");
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(data.join("plane-name.keys"))
        .args(["--round-off", "--skip-mode-shapes", "--check"])
        .arg(data.join("plane-name.log"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(
        err.contains("the text matches AVL's log (4 top-level commands, apart from "),
        "{err}"
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.matches(" Configuration: My Plane ").count(), 2);
    assert_eq!(text.matches("\nEnter new name   s>  ").count(), 1);
    let eig = std::fs::read_to_string(dir.join("plane.eig")).unwrap();
    let avl = std::fs::read_to_string(data.join("plane-name.eig"))
        .unwrap()
        .replace("\r\n", "\n");
    let head = |t: &str| t.lines().take(3).map(String::from).collect::<Vec<_>>();
    assert_eq!(head(&eig), head(&avl));
    assert!(eig.starts_with("# Other "));
    assert_eq!(eig.lines().count(), avl.lines().count());
    // Keystrokes that end at the question.
    std::fs::write(dir.join("end.keys"), "name\n").unwrap();
    let out = replay(&dir, &runs_dir().join("plane.avl"), Path::new("end.keys"));
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"\nEnter new name   s>  ");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1544: `MSHO` against AVL's recorded sessions.
#[test]
fn msho_as_avl() {
    let data = workspace_root().join("tests/data/msho");
    let dir = scratch("msho");
    for sample in ["plane", "supra"] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .arg("replay")
            .arg(runs_dir().join(format!("{sample}.avl")))
            .arg(data.join(format!("{sample}-msho.keys")))
            .arg("--check")
            .arg(data.join(format!("{sample}-msho.log")))
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        if volar_testdata::GLIBC_MATH {
            assert_eq!(out.status.code(), Some(0), "{sample}: {err}");
            assert!(err.contains("(3 top-level commands)"), "{sample}: {err}");
        } else {
            same_or_only_noise(out.status.code(), &err);
        }
        // The same text as `volar mass --avl --apparent`, twice.
        let mass = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(runs_dir())
            .arg("mass")
            .arg(format!("{sample}.mass"))
            .arg("--avl")
            .arg(format!("{sample}.avl"))
            .arg("--apparent")
            .output()
            .unwrap();
        assert!(mass.status.success());
        let text = String::from_utf8_lossy(&out.stdout);
        let report = String::from_utf8_lossy(&mass.stdout);
        assert!(report.contains(" Apparent mass, inertia"));
        assert_eq!(text.matches(report.as_ref()).count(), 2, "{sample}");
    }
    // T1545: vanilla has no mass file: AVL's internal defaults, with
    // products of inertia printed as +0 and no apparent mass.
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("vanilla.avl"))
        .arg(data.join("vanilla-msho.keys"))
        .arg("--check")
        .arg(data.join("vanilla-msho.log"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(" Ixx -Ixy -Ixz   |    1.000       0.000       0.000      |"));
    assert!(!text.contains("-0.000"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1546: `CASE` against AVL's recorded sessions.
#[test]
fn case_as_avl() {
    let data = workspace_root().join("tests/data/casecmd");
    let dir = scratch("case");
    for f in ["machs.run", "bad.run"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    // The asked form reads plane.run first, from the same folder.
    std::fs::copy(runs_dir().join("plane.run"), dir.join("plane.run")).unwrap();
    for (keys, commands) in [("plane-case", 5), ("plane-case-ask", 4)] {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .arg("replay")
            .arg(runs_dir().join("plane.avl"))
            .arg(data.join(format!("{keys}.keys")))
            .arg("--dir")
            .arg(&dir)
            .arg("--check")
            .arg(data.join(format!("{keys}.log")))
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{keys}: {err}");
        assert!(
            err.contains(&format!("({commands} top-level commands)")),
            "{keys}: {err}"
        );
        let text = String::from_utf8_lossy(&out.stdout);
        if keys == "plane-case" {
            assert_eq!(text.matches("\n\n Run cases read  ...\n").count(), 1);
            assert!(text.contains("\n Run case file  missing.run  open error\n"));
            assert!(text.contains(" Operation of run case 1/0:"));
        } else {
            assert_eq!(text.matches(" Enter run case filename: ").count(), 3);
            assert_eq!(text.matches("\n\n Run cases read  ...\n").count(), 3);
        }
    }
    // The keystrokes end at the question.
    std::fs::write(dir.join("end.keys"), "case\n").unwrap();
    let out = replay(&dir, &runs_dir().join("plane.avl"), Path::new("end.keys"));
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b" Enter run case filename: plane.run\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1547: `MASS` against AVL's recorded session.
#[test]
fn mass_as_avl() {
    let data = workspace_root().join("tests/data/masscmd");
    let dir = scratch("mass");
    std::fs::copy(runs_dir().join("supra.mass"), dir.join("supra.mass")).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(data.join("plane-mass.keys"))
        .arg("--dir")
        .arg(&dir)
        .arg("--check")
        .arg(data.join("plane-mass.log"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(err.contains("(7 top-level commands)"), "{err}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.matches("\n Mass distribution read ...\n").count(), 1);
    assert_eq!(
        text.matches("\n Mass file  missing.mass  open error\n")
            .count(),
        2
    );
    assert!(text.contains(" Enter mass filename: missing.mass\n"));
    assert_eq!(text.matches(" Mass        =    1.358      kg").count(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1550: a unit name AVL cuts inside a character prints the character's
/// first bytes, in `MASS`'s and `MSHO`'s text, OPER's `M` menu and a saved
/// run case file, and so do the names of a Latin-1 mass file and the derived
/// names cut at 32 bytes, as AVL recorded them (`plane-splitunit`; the same
/// from start-up on in `plane-splitstart`, which
/// `every_recorded_session_matches_or_is_known` checks with this one's text).
#[test]
fn unit_names_cut_inside_a_character_print_avls_bytes() {
    let data = workspace_root().join("tests/data/masscmd");
    let dir = scratch("splitunit");
    for f in ["splitunit.mass", "latin.mass", "unitcut.mass"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(data.join("plane-splitunit.keys"))
        .arg("--round-off")
        .arg("--check")
        .arg(data.join("plane-splitunit.log"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    if volar_testdata::GLIBC_MATH {
        assert_eq!(out.status.code(), Some(0), "{err}");
        assert!(err.contains("(13 top-level commands"), "{err}");
    } else {
        same_or_only_noise(out.status.code(), &err);
    }
    let count = |what: &[u8]| {
        out.stdout
            .windows(what.len())
            .filter(|w| *w == what)
            .count()
    };
    let cut = [b"a".as_slice(), &[0xe2, 0x82, 0xac].repeat(10), &[0xe2]].concat();
    // The mass alone and as the start of each derived name.
    assert!(count(&cut) > 20);
    assert_eq!(count(&[cut.as_slice(), b"/ft^3"].concat()), 0);
    assert!(count(&[b"a".as_slice(), &[0xb0; 11], b"/ft^3\n"].concat()) > 0);
    for name in ["split", "latin"] {
        let lf = |p: std::path::PathBuf| {
            let mut b = std::fs::read(p).unwrap();
            b.retain(|c| *c != b'\r');
            b
        };
        let want = lf(data.join(format!("plane-splitunit-{name}.run")));
        assert!(
            want.windows(2)
                .any(|w| w == [b'a', if name == "split" { 0xe2 } else { 0xb0 }])
        );
        assert_eq!(lf(dir.join(format!("{name}.run"))), want, "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1550, T3203, T3208: such unit names beside UTF-8 text (a surface's name or
/// the title), whichever file is read first, at start-up, at `MASS` or at
/// `LOAD`: each text keeps its own bytes, as in AVL, which knows no letters.
#[test]
fn unit_names_of_bytes_beside_utf8_text_keep_their_bytes() {
    let data = workspace_root().join("tests/data/masscmd");
    let dir = scratch("encodings");
    let plane = std::fs::read_to_string(runs_dir().join("plane.avl")).unwrap();
    let named = |name: &str, old: &str, t: &[u8]| {
        let (a, b) = plane.split_once(old).unwrap();
        std::fs::write(dir.join(name), [a.as_bytes(), t, b.as_bytes()].concat()).unwrap();
    };
    let utf8 = "Fl\u{fc}gel".as_bytes();
    for (name, old, t) in [
        ("surface.avl", "WING", utf8),
        ("surfacestart.avl", "WING", utf8),
        ("title.avl", "Plane Vanilla", utf8),
        ("titlestart.avl", "Plane Vanilla", utf8),
        ("latin.avl", "Plane Vanilla", b"Fl\xfcgel"),
        ("plain.avl", "Plane Vanilla", b"Wing"),
    ] {
        named(name, old, t);
    }
    for f in ["splitunit.mass", "latin.mass", "short.mass"] {
        std::fs::copy(data.join(f), dir.join(f)).unwrap();
    }
    for f in ["surfacestart.mass", "titlestart.mass"] {
        std::fs::copy(data.join("latin.mass"), dir.join(f)).unwrap();
    }
    // UTF-8 names that AVL does not cut stay UTF-8 text.
    let short = std::fs::read_to_string(data.join("short.mass")).unwrap();
    std::fs::write(dir.join("whole.mass"), short.replace(" slug", " \u{b5}g")).unwrap();
    let listings = "msho\noper\nx\nft\n\nfn\n\n\n";
    // AVL's 60 columns of the title are bytes, two of them the letter's.
    let title = |t: &[u8]| {
        let mut line = [b"\n Configuration: ", t].concat();
        line.resize(line.len() + 60 - t.len(), b' ');
        line.push(b'\n');
        line
    };
    // A surface's name ends its row of `FN`.
    let row = [b"   ", utf8, b"\n"].concat();
    let split = [b"a".as_slice(), &[0xe2, 0x82, 0xac].repeat(10), &[0xe2]].concat();
    let latin = [b"a".as_slice(), &[0xb0; 11]].concat();
    let whole = "  \u{b5}g\n".as_bytes().to_vec();
    let latin1_title = title(b"Fl\xfcgel");
    for (file, keys, shown) in [
        ("surface.avl", "mass splitunit.mass", [&split, &row]),
        ("surface.avl", "mass latin.mass", [&latin, &row]),
        ("surfacestart.avl", "msho", [&latin, &row]),
        (
            "plain.avl",
            "mass latin.mass\nload surface.avl\nmass latin.mass",
            [&latin, &row],
        ),
        ("title.avl", "mass latin.mass", [&latin, &title(utf8)]),
        ("titlestart.avl", "msho", [&latin, &title(utf8)]),
        (
            "plain.avl",
            "mass latin.mass\nload title.avl",
            [&latin, &title(utf8)],
        ),
        (
            "plain.avl",
            "mass whole.mass\nload latin.avl",
            [&whole, &latin1_title],
        ),
        ("surface.avl", "mass whole.mass", [&whole, &row]),
        (
            "latin.avl",
            "mass whole.mass\nmass splitunit.mass",
            [&split, &latin1_title],
        ),
        (
            "plain.avl",
            "mass latin.mass\nload plain.avl\nload latin.avl",
            [&latin, &latin1_title],
        ),
        (
            "plain.avl",
            "mass short.mass\nload latin.avl",
            [&latin1_title, &latin1_title],
        ),
    ] {
        std::fs::write(dir.join("a.keys"), format!("{keys}\n{listings}quit\n")).unwrap();
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["replay", file, "a.keys"])
            .output()
            .unwrap();
        let what = format!("{file} {keys}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{what}");
        assert_eq!(out.status.code(), Some(0), "{what}");
        for text in shown {
            let there = out.stdout.windows(text.len()).any(|w| w == text.as_slice());
            assert!(there, "{what}: {}", String::from_utf8_lossy(text));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1548: MASGET's messages for skipped rows, against AVL's recording.
#[test]
fn mass_bad_rows_as_avl() {
    let data = workspace_root().join("tests/data/masscmd");
    let dir = scratch("badmass");
    std::fs::copy(data.join("bad.mass"), dir.join("bad.mass")).unwrap();
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(data.join("plane-badmass.keys"))
        .arg("--check")
        .arg(data.join("plane-badmass.log"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    let text = String::from_utf8_lossy(&out.stdout);
    let bad: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with(" * Bad data line"))
        .collect();
    assert_eq!(bad.len(), 2);
    assert!(bad[0].starts_with(" * Bad data line   25  ignored:    1.0  2.0  abc"));
    assert_eq!(bad[1].len(), " * Bad data line   26  ignored:  ".len() + 80);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1549: VOLAR's other mass warnings (text past column 128, more than ten
/// numbers, a short row, a value set again) and a unit name past 32 bytes
/// (cut without a warning): AVL prints nothing for them, against its
/// recording.
#[test]
fn mass_warnings_print_nothing_as_avl() {
    let data = workspace_root().join("tests/data/masscmd");
    let dir = scratch("masswarn");
    for f in ["past", "eleven", "short", "again", "unitcut"] {
        let name = format!("{f}.mass");
        std::fs::copy(data.join(&name), dir.join(&name)).unwrap();
        let file = volar_io::mass::parse_mass_bytes(&std::fs::read(data.join(&name)).unwrap());
        if f == "unitcut" {
            // No warning: the name is cut at 32 bytes, as AVL prints it.
            assert_eq!(file.mass_unit.unit, format!("slug{}", "x".repeat(28)));
            continue;
        }
        assert!(!file.warnings.is_empty(), "{name} gives no warning");
        assert!(
            file.warnings
                .iter()
                .all(|w| !w.message.starts_with("bad data line ignored")),
            "{name}"
        );
    }
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(&dir)
        .arg("replay")
        .arg(runs_dir().join("plane.avl"))
        .arg(data.join("plane-masswarn.keys"))
        .arg("--check")
        .arg(data.join("plane-masswarn.log"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    if volar_testdata::GLIBC_MATH {
        assert_eq!(out.status.code(), Some(0), "{err}");
        assert!(err.contains("(10 top-level commands)"), "{err}");
    } else {
        same_or_only_noise(out.status.code(), &err);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Off glibc, a `--check` that stops only where the apparent mass's
/// round-off entries print other noise (volar-geom's `apparent_report`
/// test): the AVL and VOLAR lines keep AVL's labels and units.
fn same_or_only_noise(code: Option<i32>, err: &str) {
    if code == Some(0) {
        return;
    }
    assert_eq!(code, Some(1), "{err}");
    let line = |tag: &str| -> String {
        err.lines()
            .find_map(|l| l.strip_prefix(tag))
            .unwrap_or_else(|| panic!("no {tag} line: {err}"))
            .to_string()
    };
    let (avl, volar) = (line("  AVL:  "), line("  VOLAR: "));
    let label = |t: &str| {
        let parts: Vec<&str> = t.split('|').collect();
        (parts[0].to_string(), parts.last().unwrap().to_string())
    };
    assert!(avl.contains('|'), "{err}");
    assert_eq!(label(&avl), label(&volar), "{err}");
}

/// The numbers of a `cpoml.dat` line of 23-column fields.
fn oml_numbers(line: &str) -> Option<Vec<f64>> {
    let n = line.len() / 23;
    if 23 * n != line.len() || n < 6 {
        return None;
    }
    (0..n)
        .map(|k| line[23 * k..23 * (k + 1)].trim().parse().ok())
        .collect()
}

/// T2797: OPER's `CPOM`: before the first solution, twice with the loads of
/// a run case since changed, after a trim that failed (the loads of the
/// state it stopped at), after MODE's trims (the last case's loads), on a
/// wing with nine sections, and refused for a part of an airfoil. Text and
/// `cpoml.dat` as AVL 3.52 recorded them.
#[test]
fn cpom_writes_avls_file() {
    let data = workspace_root().join("tests/data/cpoml");
    let mut seen = 0;
    for (sample, name) in [
        ("vanilla", "before"),
        ("bd", "stale"),
        ("plane", "failed"),
        ("plane", "mode"),
        ("many", "image"),
        ("part-range", "refused"),
    ] {
        let id = format!("{sample}-{name}");
        let dir = scratch(&format!("cpom-{id}"));
        let own = data.join(format!("files/{sample}.avl"));
        let avl = if own.is_file() {
            own
        } else {
            runs_dir().join(format!("{sample}.avl"))
        };
        let of = |ext: &str| data.join(format!("sessions/{id}.{ext}"));
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .arg("replay")
            .args([&avl, &of("keys")])
            .arg("--check")
            .arg(of("log"))
            .args(["--start-up", "--round-off", "--skip-mode-shapes"])
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{id}: {err}");
        let ours = std::fs::read_to_string(dir.join("cpoml.dat"));
        if !of("dat").is_file() {
            assert_eq!(id, "part-range-refused");
            assert!(ours.is_err(), "{id} wrote a file");
            continue;
        }
        let (ours, avl) = (ours.unwrap(), std::fs::read_to_string(of("dat")).unwrap());
        assert_eq!(ours.lines().count(), avl.lines().count(), "{id}");
        for (k, (g, w)) in ours.lines().zip(avl.lines()).enumerate() {
            let at = format!("{id}, line {}", k + 1);
            let Some(w) = oml_numbers(w) else {
                assert_eq!(g, w, "{at}");
                continue;
            };
            let g = oml_numbers(g).expect(&at);
            assert_eq!(g.len(), w.len(), "{at}");
            for (g, w) in g.iter().zip(&w) {
                assert!((g - w).abs() <= 1e-12 * w.abs().max(1.0), "{at}: {g} {w}");
            }
            seen += usize::from(w.len() == 8);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert_eq!(seen, 1070);
}

/// T2798: AVL's solutions after a `CPOM` use spoiled pivots
/// (docs/avl-session-state.md); VOLAR's are those AVL gives without it. The
/// page's table is the recorded logs'.
#[test]
fn cpom_leaves_later_solutions_alone() {
    let data = workspace_root().join("tests/data/cpoml/pivots");
    let page = volar_testdata::doc_text("docs/avl-session-state.md");
    let dir = scratch("cpom-pivots");
    // The last FT block's CLtot, CYtot, Cmtot, CDind and e, as printed.
    let values = |text: &str| -> Vec<String> {
        let last = |label: &str| {
            let (_, rest) = text.rsplit_once(label).unwrap();
            let v = rest.split_whitespace().next().unwrap();
            let zero = v.trim_start_matches(['-', '0', '.']).is_empty();
            v.trim_start_matches(if zero { "-" } else { "" })
                .to_string()
        };
        ["CLtot =", "CYtot =", "Cmtot =", "CDind =", " e ="]
            .map(last)
            .to_vec()
    };
    for sample in ["d81", "b737"] {
        let avl = |kind: &str| {
            let log = std::fs::read_to_string(data.join(format!("{sample}-{kind}.log"))).unwrap();
            values(&log)
        };
        let (with, without) = (avl("with"), avl("without"));
        assert_ne!(with, without, "{sample}");
        for (kind, v) in [("without", &without), ("after", &with)] {
            let row = format!("| {sample}, AVL {kind} `CPOM` | {} |\n", v.join(" | "));
            assert!(page.contains(&row), "want {row}");
        }
        for kind in ["with", "without"] {
            let keys = data.join(format!("{sample}-{kind}.keys"));
            let avl_file = runs_dir().join(format!("{sample}.avl"));
            let out = replay(&dir, &avl_file, &keys);
            assert!(out.status.success(), "{sample}-{kind}");
            let ours = String::from_utf8(out.stdout).unwrap();
            assert_eq!(ours.matches("CLtot =").count(), 3, "{sample}-{kind}");
            assert_eq!(values(&ours), without, "{sample}-{kind}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3132: `S` in the `O` menu puts the design changes in the normals, so AVL
/// counts them twice (docs/avl-session-state.md). The page's table is the
/// recorded log's, step by step, and VOLAR's replay gives the same.
#[test]
fn the_o_menu_counts_design_changes_twice() {
    let keys = workspace_root().join("tests/data/designoptions/testdes-axis.keys");
    let page = volar_testdata::doc_text("docs/avl-session-state.md");
    // CLtot and e of every listing, a state listed twice once.
    let steps = |text: &str| -> Vec<[String; 2]> {
        let mut v: Vec<[String; 2]> = text
            .split(" Vortex Lattice Output -- Total Forces")
            .skip(1)
            .map(|ft| {
                ["CLtot =", " e ="].map(|label| {
                    let rest = ft.split_once(label).expect(label).1;
                    rest.split_whitespace().next().unwrap().to_string()
                })
            })
            .collect();
        v.dedup();
        v
    };
    let avl = steps(&String::from_utf8_lossy(
        &std::fs::read(keys.with_extension("log")).unwrap(),
    ));
    let dir = scratch("design-options");
    let out = replay(&dir, &runs_dir().join("testdes.avl"), &keys);
    assert!(out.status.success());
    assert_eq!(steps(&String::from_utf8(out.stdout).unwrap()), avl);
    let _ = std::fs::remove_dir_all(&dir);
    let labels = [
        "`DE`: Des1 2, Des3 -1.5, `X`",
        "`O`, `S 0.25` (the value it has), `X`",
        "`DE`: both 0, `X`",
        "`O`, `S 0.7`, `X`",
    ];
    assert_eq!(avl.len(), labels.len());
    for (label, v) in labels.iter().zip(&avl) {
        let row = format!("| {label} | {} |\n", v.join(" | "));
        assert!(page.contains(&row), "want {row}");
    }
}

/// T2815: `--progress` counts the keystroke lines on stderr as they are
/// read, a line for each whole percent; standard output is the same.
#[test]
fn progress_counts_the_commands() {
    let dir = scratch("progress");
    let run = |avl: &str, keys: &Path, more: &[&str]| {
        // An empty folder each time: the menus ask before they write over a file.
        let files = dir.join("files");
        let _ = std::fs::remove_dir_all(&files);
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .arg("replay")
            .arg(runs_dir().join(avl))
            .arg(keys)
            .arg("--dir")
            .arg(&files)
            .args(more)
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        let err = err.lines().map(str::to_string).collect::<Vec<_>>();
        (out.status.code(), out.stdout, err)
    };
    let line = |n: usize, m: usize| format!("volar replay: {n} of {m} commands");
    // A recorded session of under 100 lines: one line for each.
    let keys = workspace_root().join("tests/data/offbody/bd-moves.keys");
    let count = std::fs::read_to_string(&keys).unwrap().lines().count();
    assert_eq!(count, 72);
    let (code, text, quiet) = run("bd.avl", &keys, &[]);
    assert_eq!((code, quiet), (Some(0), vec![]));
    let (code, same, err) = run("bd.avl", &keys, &["--progress"]);
    assert_eq!((code, same == text), (Some(0), true));
    assert_eq!(err, (1..=72).map(|n| line(n, 72)).collect::<Vec<_>>());

    // A long one: 100 lines, the last with all of them.
    let long = dir.join("long.keys");
    std::fs::write(&long, format!("{}quit\n", "\n".repeat(399))).unwrap();
    let (code, _, err) = run("plane.avl", &long, &["--progress"]);
    assert_eq!((code, err.len()), (Some(0), 100));
    assert_eq!((&err[0], &err[99]), (&line(4, 400), &line(400, 400)));

    // It ends where the replay does: at a command it doesn't have, whose
    // words come after the count, and at `quit` before the file's end.
    let stops = dir.join("stops.keys");
    std::fs::write(&stops, "oper\n\nmset 1.5\nquit\n").unwrap();
    let (code, _, err) = run("plane.avl", &stops, &["--progress"]);
    assert_eq!((code, err.len()), (Some(2), 4), "{err:?}");
    assert_eq!(err[..3], [line(1, 4), line(2, 4), line(3, 4)]);
    assert!(err[3].contains("\"MSET\""), "{err:?}");
    std::fs::write(&stops, "oper\n\nquit\nleft\n").unwrap();
    let (code, _, err) = run("plane.avl", &stops, &["--progress"]);
    assert_eq!(
        (code, err),
        (Some(0), vec![line(1, 4), line(2, 4), line(3, 4)])
    );
    let _ = std::fs::remove_dir_all(&dir);
}
