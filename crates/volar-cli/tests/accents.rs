//! T3167: a configuration with accented letters in its title and its
//! surface, body, control and run case names, as a Latin-1 file (a byte per
//! letter) and as UTF-8 (two bytes). AVL pads and cuts these texts by their
//! bytes, so the same listing has other blanks in each. The two recorded
//! sessions of `tests/data/accents` print every OPER listing on the terminal
//! and to files (plain and MRF), CPOM, MODE's `N`, `S` and `W`, `CASE` and
//! `NAME`: `volar replay` prints AVL's bytes and writes AVL's files.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::workspace_root;

fn data() -> PathBuf {
    workspace_root().join("tests/data/accents")
}

/// The model of `encoding` in a folder of its own.
fn model(encoding: &str, tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-accents-{tag}-{encoding}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["plane.avl", "plane.mass", "plane.run", "rumpf.dat"] {
        std::fs::copy(data().join(encoding).join(f), dir.join(f)).unwrap();
    }
    dir
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// A number of a listing and the unit of its last printed digit.
fn number(token: &str) -> Option<(f64, f64)> {
    let v: f64 = token.parse().ok()?;
    let (mantissa, exponent) = token.split_once(['E', 'e']).unwrap_or((token, "0"));
    let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len());
    let e = exponent.parse::<i32>().ok()? - i32::try_from(decimals).ok()?;
    Some((v, 10f64.powi(e)))
}

/// The lines have the same bytes but for numbers, which end at the same byte
/// and agree to 1e-9 of the line's largest (at least 1) or to one unit of
/// their last printed digit.
fn same_line(got: &[u8], want: &[u8]) -> Result<(), String> {
    let tokens = |line: &[u8]| -> Vec<(usize, String)> {
        let mut out = Vec::new();
        let mut at = 0;
        for t in line.split(|b| *b == b' ') {
            at += t.len() + 1;
            if !t.is_empty() {
                out.push((at, volar_io::text::decode(t).text.into_owned()));
            }
        }
        out
    };
    let (g, w) = (tokens(got), tokens(want));
    if got.len() != want.len() || g.len() != w.len() {
        return Err("another length".to_string());
    }
    let peak = w
        .iter()
        .filter_map(|(_, t)| number(t))
        .fold(1.0f64, |p, (v, _)| p.max(v.abs()));
    for ((gp, gt), (wp, wt)) in g.iter().zip(&w) {
        let same = match (number(gt), number(wt)) {
            (Some((a, _)), Some((b, unit))) => (a - b).abs() <= (1e-9 * peak).max(1.000_001 * unit),
            _ => gt == wt,
        };
        if gp != wp || !same {
            return Err(format!("{gt:?} is not {wt:?}"));
        }
    }
    Ok(())
}

fn same_text(got: &[u8], want: &[u8], what: &str) {
    let lines =
        |t: &[u8]| -> Vec<Vec<u8>> { t.split(|b| *b == b'\n').map(<[u8]>::to_vec).collect() };
    let (g, w) = (lines(got), lines(want));
    assert_eq!(g.len(), w.len(), "{what}: lines");
    for (k, (a, b)) in g.iter().zip(&w).enumerate() {
        if let Err(e) = same_line(a, b) {
            panic!(
                "{what} line {}: {e}\n  AVL:   {}\n  VOLAR: {}",
                k + 1,
                volar_io::text::decode(b).text,
                volar_io::text::decode(a).text
            );
        }
    }
}

#[test]
fn the_comparison_sees_a_missing_blank_and_another_letter() {
    let line = " Kl\u{f6}ppe           -0.6010E-02".as_bytes();
    assert_eq!(same_line(line, line), Ok(()));
    let less = " Kl\u{f6}ppe          -0.6010E-02".as_bytes();
    assert!(same_line(less, line).is_err());
    let moved = " Kl\u{f6}ppe          -0.6010E-02 ".as_bytes();
    assert!(same_line(moved, line).is_err());
    let other = " Kl\u{e4}ppe           -0.6010E-02".as_bytes();
    assert!(same_line(other, line).is_err());
    let digit = " Kl\u{f6}ppe           -0.6011E-02".as_bytes();
    assert_eq!(same_line(digit, line), Ok(()));
    let digits = " Kl\u{f6}ppe           -0.6012E-02".as_bytes();
    assert!(same_line(digits, line).is_err());
}

#[test]
fn a_session_prints_and_writes_avls_bytes() {
    for encoding in ["latin1", "utf8"] {
        let dir = model(encoding, "session");
        let name = format!("plane-{encoding}");
        let keys = data().join(format!("{name}.keys"));
        let log = data().join(format!("{name}.log"));
        let out = volar(
            &dir,
            &[
                "replay",
                "plane",
                keys.to_str().unwrap(),
                "--start-up",
                "--round-off",
                "--skip-mode-shapes",
                "--check",
                log.to_str().unwrap(),
            ],
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{encoding}: {err}");
        assert!(err.contains("(5 top-level commands"), "{encoding}: {err}");
        // The words are really there, in the session's own encoding.
        let shown: &[u8] = if encoding == "latin1" {
            b"Gr\xf6\xdfe"
        } else {
            "Gr\u{f6}\u{df}e".as_bytes()
        };
        assert!(out.stdout.windows(shown.len()).any(|w| w == shown));

        let mut files = 0;
        for f in std::fs::read_dir(data().join(encoding).join("avl")).unwrap() {
            let f = f.unwrap();
            let file = f.file_name().into_string().unwrap();
            let want = std::fs::read(f.path()).unwrap();
            let got =
                std::fs::read(dir.join(&file)).unwrap_or_else(|e| panic!("{encoding}/{file}: {e}"));
            same_text(&got, &want, &format!("{encoding}/{file}"));
            files += 1;
        }
        assert_eq!(files, 20, "{encoding}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// T3845: a Latin-1 run case file beside the UTF-8 model, at start-up, by
/// `CASE` and by OPER's `F`: its titles keep their bytes on the terminal and
/// in the saved file, and those typed in UTF-8 theirs.
#[test]
fn a_latin1_run_case_file_beside_utf8_names() {
    for (session, commands, typed) in [
        ("start", 4, "K\u{fc}rze"),
        ("case", 6, "\u{dc}berf\u{fc}hrung"),
    ] {
        let dir = model("utf8", &format!("run-{session}"));
        std::fs::copy(data().join("latin1/plane.run"), dir.join("plain.run")).unwrap();
        let to = if session == "start" {
            "plane.run"
        } else {
            "title.run"
        };
        std::fs::copy(data().join("midway/title.run"), dir.join(to)).unwrap();
        let keys = data().join(format!("plane-run-{session}.keys"));
        let log = data().join(format!("plane-run-{session}.log"));
        let out = volar(
            &dir,
            &[
                "replay",
                "plane",
                keys.to_str().unwrap(),
                "--start-up",
                "--round-off",
                "--skip-mode-shapes",
                "--check",
                log.to_str().unwrap(),
            ],
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{session}: {err}");
        let said = format!("({commands} top-level commands");
        assert!(err.contains(&said), "{session}: {err}");
        // The program's own words about the files are text.
        assert!(!err.contains('\u{c3}'), "{session}: {err}");
        let has = |t: &[u8]| out.stdout.windows(t.len()).any(|w| w == t);
        assert!(has(b":  0\xb0 Schr\xe4ge, gr\xf6\xdfer "), "{session}");
        assert!(has(typed.as_bytes()), "{session}");
        let want = std::fs::read(data().join(format!("midway/run-{session}.run"))).unwrap();
        let got = std::fs::read(dir.join("out.run")).unwrap();
        same_text(&got, &want, session);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// T3209: UTF-8 names that AVL cuts between the bytes of a letter (title,
/// surfaces, body, control, design variable and run case) keep the first of
/// them on the terminal and in the files, at start-up and after `LOAD`.
#[test]
fn names_cut_inside_a_letter_keep_its_first_byte() {
    let data = workspace_root().join("tests/data/cut-names");
    for (session, commands) in [("cut-start", 4), ("plane-load", 6)] {
        let dir = std::env::temp_dir().join(format!(
            "volar-cutnames-{session}-{}",
            volar_testdata::test_id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["cut.avl", "cut.mass", "cut.run", "rumpf.dat"] {
            std::fs::copy(data.join(f), dir.join(f)).unwrap();
        }
        for f in ["plane.avl", "plane.mass", "plane.run"] {
            std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
        }
        let keys = data.join(format!("{session}.keys"));
        let log = data.join(format!("{session}.log"));
        let out = volar(
            &dir,
            &[
                "replay",
                session.split('-').next().unwrap(),
                keys.to_str().unwrap(),
                "--start-up",
                "--round-off",
                "--skip-mode-shapes",
                "--check",
                log.to_str().unwrap(),
            ],
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{session}: {err}");
        let said = format!("({commands} top-level commands");
        assert!(err.contains(&said), "{session}: {err}");
        // The control's 16 bytes, the surface's 40 and the run case's 40.
        let control = ["Querruder_groo".as_bytes(), b"o\xc3="].concat();
        let surface = [
            "Tragfl\u{fc}gel ---------------------------".as_bytes(),
            b"\xc3",
        ]
        .concat();
        let case = ["-----------------------".as_bytes(), b"\xc3  "].concat();
        for shown in [&control, &surface, &case] {
            let n = out
                .stdout
                .windows(shown.len())
                .filter(|w| w == shown)
                .count();
            assert!(
                n > 1,
                "{session}: {n} of {}",
                String::from_utf8_lossy(shown)
            );
        }
        if session == "cut-start" {
            let mut files = 0;
            for f in std::fs::read_dir(data.join("avl")).unwrap() {
                let f = f.unwrap();
                let file = f.file_name().into_string().unwrap();
                let want = std::fs::read(f.path()).unwrap();
                let got = std::fs::read(dir.join(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
                same_text(&got, &want, &file);
                files += 1;
            }
            assert_eq!(files, 20);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// T3192: UTF-8 answers on the Latin-1 model. AVL keeps the bytes it was
/// given, so its listings and the saved files hold both, and the names of
/// files are the typed ones.
#[test]
fn utf8_answers_beside_latin1_names() {
    let dir = model("latin1", "mixed");
    let keys = data().join("plane-mixed.keys");
    let log = data().join("plane-mixed.log");
    let out = volar(
        &dir,
        &[
            "replay",
            "plane",
            keys.to_str().unwrap(),
            "--start-up",
            "--round-off",
            "--skip-mode-shapes",
            "--check",
            log.to_str().unwrap(),
        ],
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    let has = |t: &[u8]| out.stdout.windows(t.len()).any(|w| w == t);
    assert!(has("K\u{fc}rzer".as_bytes()));
    assert!(has(b"Gr\xf6\xdfe") || has(b"gr\xf6\xdfer"));

    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|f| !f.starts_with("plane.") && f != "rumpf.dat")
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "Kr\u{e4}fte.txt",
            "Schr\u{e4}ge.dat",
            "gr\u{f6}\u{df}e.run",
            "\u{dc}berf\u{fc}hrung.eig"
        ]
    );
    for (ours, avls) in [(0, "ft.txt"), (2, "out.run"), (3, "m.eig")] {
        let got = std::fs::read(dir.join(&names[ours])).unwrap();
        let want = std::fs::read(data().join("mixed").join(avls)).unwrap();
        same_text(&got, &want, avls);
    }
    assert!(std::fs::read(dir.join(&names[1])).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3200: the names typed for `MASS`, `LOAD` and `CASE`, of files that are
/// there and that are not, come back in AVL's messages and questions with
/// the bytes they were typed in, and name the same files in either encoding.
#[test]
fn typed_file_names_come_back_as_typed() {
    let copies = [
        ("plane.avl", "fl\u{fc}gel.avl"),
        ("plane.mass", "gr\u{f6}\u{df}e.mass"),
        ("plane.run", "f\u{e4}lle.run"),
    ];
    for encoding in ["latin1", "utf8"] {
        let dir = model("latin1", &format!("names-{encoding}"));
        for (from, to) in copies {
            std::fs::copy(dir.join(from), dir.join(to)).unwrap();
        }
        let keys = data().join(format!("plane-names-{encoding}.keys"));
        let log = data().join(format!("plane-names-{encoding}.log"));
        let out = volar(
            &dir,
            &[
                "replay",
                "plane",
                keys.to_str().unwrap(),
                "--start-up",
                "--round-off",
                "--skip-mode-shapes",
                "--check",
                log.to_str().unwrap(),
            ],
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{encoding}: {err}");
        let asked: &[u8] = if encoding == "latin1" {
            b"Enter input filename: fl\xfcgel.avl\n"
        } else {
            "Enter input filename: fl\u{fc}gel.avl\n".as_bytes()
        };
        assert!(out.stdout.windows(asked.len()).any(|w| w == asked));
        // MODE's `W` names its file after the configuration loaded last.
        assert!(dir.join("fl\u{fc}gel.eig").is_file(), "{encoding}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// T3203: a session in UTF-8 whose first Latin-1 file is read midway, by
/// `MASS` or by `LOAD`: the configuration's name, the run case's and the file
/// names typed before it keep their bytes in the listings, the questions and
/// the saved run cases, and so do those typed after it.
#[test]
fn a_latin1_file_read_midway_leaves_the_typed_names_alone() {
    let midway = data().join("midway");
    let runs = volar_testdata::runs_dir();
    for (tag, commands) in [("mass", 11), ("load", 9)] {
        let dir = std::env::temp_dir().join(format!(
            "volar-accents-midway-{tag}-{}",
            volar_testdata::test_id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (from, to) in [
            (runs.join("plane.avl"), "plane.avl"),
            (runs.join("plane.mass"), "plane.mass"),
            (runs.join("plane.run"), "plane.run"),
            (runs.join("plane.mass"), "gr\u{f6}\u{df}er.mass"),
            (midway.join("units.mass"), "gr\u{f6}\u{df}e.mass"),
            (midway.join("wing.avl"), "fl\u{fc}gel.avl"),
        ] {
            std::fs::copy(from, dir.join(to)).unwrap();
        }
        let keys = data().join(format!("plane-midway-{tag}.keys"));
        let log = data().join(format!("plane-midway-{tag}.log"));
        let out = volar(
            &dir,
            &[
                "replay",
                "plane",
                keys.to_str().unwrap(),
                "--start-up",
                "--round-off",
                "--skip-mode-shapes",
                "--check",
                log.to_str().unwrap(),
            ],
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{tag}: {err}");
        let said = format!("({commands} top-level commands");
        assert!(err.contains(&said), "{tag}: {err}");
        let has = |t: &[u8]| out.stdout.windows(t.len()).any(|w| w == t);
        // Typed before and after it, and the file's own.
        assert!(has("Gr\u{f6}\u{df}e Nr. 1".as_bytes()), "{tag}");
        assert!(has("K\u{fc}rzer".as_bytes()), "{tag}");
        let own: &[u8] = if tag == "mass" {
            b"sl\xfcg"
        } else {
            b"Tragfl\xfcgel"
        };
        assert!(has(own), "{tag}");
        let got = std::fs::read(dir.join("gr\u{f6}\u{df}e.run")).unwrap();
        let want = std::fs::read(midway.join(format!("{tag}.run"))).unwrap();
        same_text(&got, &want, tag);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// T3208: the model's own names in UTF-8 beside a Latin-1 mass file read
/// between two solves, and a mass file's UTF-8 units beside a Latin-1 model
/// loaded after it: every listing holds each text's own bytes, and the solve
/// goes on with the influence matrices it had, as AVL does.
#[test]
fn a_model_and_a_mass_file_in_two_encodings() {
    let midway = data().join("midway");
    for (tag, commands) in [("names", 6), ("units", 10)] {
        let dir = model("utf8", &format!("model-{tag}"));
        std::fs::copy(midway.join("units.mass"), dir.join("units.mass")).unwrap();
        if tag == "units" {
            for f in ["plane.avl", "plane.mass", "plane.run"] {
                std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
            }
            std::fs::copy(midway.join("units-utf8.mass"), dir.join("whole.mass")).unwrap();
            std::fs::copy(midway.join("wing.avl"), dir.join("fl\u{fc}gel.avl")).unwrap();
        }
        let keys = data().join(format!("plane-model-{tag}.keys"));
        let log = data().join(format!("plane-model-{tag}.log"));
        let out = volar(
            &dir,
            &[
                "replay",
                "plane",
                keys.to_str().unwrap(),
                "--start-up",
                "--round-off",
                "--skip-mode-shapes",
                "--check",
                log.to_str().unwrap(),
            ],
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{tag}: {err}");
        let said = format!("({commands} top-level commands");
        assert!(err.contains(&said), "{tag}: {err}");
        let count = |t: &[u8]| out.stdout.windows(t.len()).filter(|w| *w == t).count();
        let (latin1, utf8): (&[u8], &[u8]) = if tag == "names" {
            (b"sl\xfcg", "H\u{f6}he".as_bytes())
        } else {
            (b"H\xf6he", "\u{b5}g".as_bytes())
        };
        assert!(count(latin1) > 3 && count(utf8) > 3, "{tag}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The commands of the program print the listings of a Latin-1 file as text
/// (UTF-8), each letter with the blanks AVL's own file has.
#[test]
fn the_commands_pad_as_avl_does() {
    for encoding in ["latin1", "utf8"] {
        let dir = model(encoding, "commands");
        for (command, file) in [
            ("hinge", "hm.txt"),
            ("shear", "vm.txt"),
            ("derivs", "st.txt"),
        ] {
            let out = volar(&dir, &[command, "plane.avl"]);
            let err = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{command}: {err}");
            let want = std::fs::read(data().join(encoding).join("avl").join(file)).unwrap();
            let want = volar_io::text::decode(&want);
            assert_eq!(want.latin1, encoding == "latin1", "{file}");
            // Compared as letters: decode the program's text the same way.
            let got = String::from_utf8(out.stdout).unwrap();
            let bytes = |t: &str| {
                if want.latin1 {
                    volar_io::text::latin1_bytes(t).unwrap()
                } else {
                    t.as_bytes().to_vec()
                }
            };
            same_text(
                &bytes(&got),
                &bytes(&want.text),
                &format!("{encoding} volar {command}"),
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Answers of Latin-1 bytes: beside plain files and beside a model with UTF-8
/// names (T3208) the session prints them byte for byte.
#[test]
fn answers_of_bytes_beside_other_files() {
    let dir = model("utf8", "answers");
    std::fs::write(
        dir.join("a.keys"),
        b"name Gr\xf6\xdfe\noper\nn\nK\xfcrze\n\nquit\n",
    )
    .unwrap();
    let out = volar(&dir, &["replay", "plane.avl", "a.keys"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    let has = |t: &[u8]| out.stdout.windows(t.len()).any(|w| w == t);
    assert!(has(b":  K\xfcrze                                   \n"));
    assert!(has("  D3  H\u{f6}he     ->".as_bytes()));

    for f in ["plane.avl", "plane.mass", "plane.run"] {
        std::fs::copy(volar_testdata::runs_dir().join(f), dir.join(f)).unwrap();
    }
    let out = volar(&dir, &["replay", "plane.avl", "a.keys"]);
    assert_eq!(out.status.code(), Some(0));
    let has = |t: &[u8]| out.stdout.windows(t.len()).any(|w| w == t);
    assert!(has(b":  K\xfcrze                                   \n"));
    assert!(!has("\u{fc}".as_bytes()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3191: the files the commands write in AVL's formats hold the bytes AVL
/// writes for the model, in the model's own encoding.
#[test]
fn the_commands_write_avls_files() {
    for encoding in ["latin1", "utf8"] {
        let dir = model(encoding, "files");
        let run = |args: &[&str]| {
            let out = volar(&dir, args);
            let err = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
        };
        run(&[
            "modes",
            "plane.avl",
            "--order",
            "eispack",
            "--eig",
            "a.eig",
            "--system",
            "a.sys",
        ]);
        run(&["solve", "plane.avl", "--mrf", "mrf"]);
        run(&["derivs", "plane.avl", "--mrf", "a.st"]);
        run(&["hinge", "plane.avl", "--mrf", "a.hm"]);
        run(&["shear", "plane.avl", "--mrf", "a.vm"]);
        run(&[
            "pressures",
            "plane.avl",
            "--format",
            "avl",
            "--output",
            "a.cp",
        ]);
        for (ours, avls) in [
            ("a.eig", "m.eig"),
            ("a.sys", "sys.txt"),
            ("a.st", "mst.txt"),
            ("a.hm", "mhm.txt"),
            ("a.vm", "mvm.txt"),
            ("a.cp", "cpoml.dat"),
            ("mrf/ft-1.txt", "mft.txt"),
            ("mrf/st-1.txt", "mst.txt"),
            ("mrf/sb-1.txt", "msb.txt"),
            ("mrf/sm-1.txt", "msm.txt"),
            ("mrf/fn-1.txt", "mfn.txt"),
            ("mrf/fs-1.txt", "mfs.txt"),
        ] {
            let got = std::fs::read(dir.join(ours)).unwrap();
            let want = std::fs::read(data().join(encoding).join("avl").join(avls)).unwrap();
            assert_eq!(
                volar_io::text::decode(&got).latin1,
                encoding == "latin1",
                "{ours}"
            );
            same_text(&got, &want, &format!("{encoding} {ours}"));
        }
        // `volar locus --eig` has the same first line, then its own second.
        run(&["locus", "plane.avl", "--speed", "20:30:2", "--eig", "b.eig"]);
        let first = |p: PathBuf| {
            let b = std::fs::read(p).unwrap();
            b.split(|c| *c == b'\n').next().unwrap().to_vec()
        };
        assert_eq!(
            first(dir.join("b.eig")),
            first(data().join(encoding).join("avl/m.eig")),
            "{encoding}"
        );
        // Read back: `volar diff-mrf` finds the names equal in either file.
        let avl = data().join(encoding).join("avl/mst.txt");
        run(&["diff-mrf", "a.st", avl.to_str().unwrap()]);
        // The terminal gets text: the same roots, in UTF-8.
        let shown = volar(&dir, &["modes", "plane.avl", "--order", "eispack"]);
        let eig = std::fs::read(dir.join("a.eig")).unwrap();
        assert_eq!(
            String::from_utf8(shown.stdout).unwrap(),
            volar_io::text::decode(&eig).text,
            "{encoding}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The words of docs/non-ascii.md on the files that are no text.
const NOT_TEXT: [&str; 2] = [
    "the file is UTF-16 text: save it as UTF-8",
    "the file is not text",
];

/// T3850: a side file of section polars in either encoding, or with a UTF-8
/// byte order mark, beside the model in either encoding, gives each strip the
/// same polar, bit for bit; so do polar tables with an accented comment or
/// that mark. A UTF-16 file and one that is no text are refused by name.
#[test]
fn section_polars_in_either_encoding() {
    let latin1 = |text: &str| volar_io::text::latin1_bytes(text).unwrap();
    let marked = |text: &str| [volar_io::text::UTF8_MARK, text.as_bytes()].concat();
    let side = "swept\n# T\u{fc}rkische Fl\u{fc}gel\nTragfl\u{fc}gel, 1, h\u{f6}he.csv\n\
                Tragfl\u{fc}gel, 2, h\u{f6}he.csv\n";
    let table = "# gr\u{f6}\u{df}te\nre,mach,alpha,cl,cd,cm\n1e6,0,-9,-0.9,0.02,0\n1e6,0,3,0.4,0.01,-0.01\n\
                 1e6,0,12,1.1,0.03,0\n";
    let args = ["solve", "plane.avl", "--polars=p.polars", "--json"];
    let mut answers = Vec::new();
    for encoding in ["latin1", "utf8"] {
        let dir = model(encoding, "sides");
        let mut answers_here = Vec::new();
        for text in [side.as_bytes().to_vec(), latin1(side), marked(side)] {
            for csv in [table.as_bytes().to_vec(), latin1(table), marked(table)] {
                std::fs::write(dir.join("p.polars"), &text).unwrap();
                std::fs::write(dir.join("h\u{f6}he.csv"), &csv).unwrap();
                let out = volar(&dir, &args);
                let err = String::from_utf8_lossy(&out.stderr).into_owned();
                assert_eq!(out.status.code(), Some(0), "{err}");
                answers_here.push((String::from_utf8(out.stdout).unwrap(), err));
            }
        }
        let first = answers_here[0].clone();
        assert!(answers_here.iter().all(|a| *a == first), "{encoding}");
        let v: serde_json::Value = serde_json::from_str(&first.0).unwrap();
        assert_eq!(v["swept"], true);
        let case = &v["cases"][0];
        assert_eq!(case["clamped"].as_array().unwrap().len(), 8);
        assert_eq!(case["re_range_at"]["high"]["surface"], "Tragfl\u{fc}gel");
        answers.push(first.0);
        // What no editor saves as text.
        let utf16: Vec<u8> = "\u{feff}swept"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let binary = b"PK\x03\x04\x14\0\xe9".to_vec();
        for (bytes, words) in [utf16, binary].iter().zip(NOT_TEXT) {
            std::fs::write(dir.join("h\u{f6}he.csv"), bytes).unwrap();
            let out = volar(&dir, &args);
            let err = String::from_utf8(out.stderr).unwrap();
            assert_eq!(out.status.code(), Some(1), "{err}");
            assert!(
                err.contains("p.polars: line 3: ") && err.contains(words),
                "{err}"
            );
            std::fs::write(dir.join("h\u{f6}he.csv"), table).unwrap();
            std::fs::write(dir.join("p.polars"), bytes).unwrap();
            for command in [&args[..], &["check", "plane.avl", "--polars=p.polars"]] {
                let out = volar(&dir, command);
                let err = String::from_utf8(out.stderr).unwrap();
                assert_eq!(out.status.code(), Some(1), "{err}");
                assert!(
                    err.contains(&format!("can't read p.polars: {words}")),
                    "{err}"
                );
            }
            std::fs::write(dir.join("p.polars"), side).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
    assert_eq!(answers[0], answers[1]);
    let page = volar_testdata::doc_text("docs/non-ascii.md");
    for words in NOT_TEXT {
        assert!(page.contains(&format!("\n- `{words}`\n")), "{words}");
    }
}
