//! T628: `volar check` also reads `<name>.run` beside the `.avl` file, as
//! AVL's start-up does, and prints its warnings and a one-line run-case
//! summary after the file's report.
//!
//! - b737 (with a `.run`): the output is the stdin run's (which pairs no
//!   `.run`) plus `b737.run: 1 run case, 0 warnings`.
//! - vanilla without its `.run` (a scratch copy): no run line at all.
//! - Scratch copies of vanilla with a bad `.run` line (exact warning), a
//!   value that is not a number (AVL's default cases; exit 0) and a blank
//!   value (AVL stops; exit 1), each with its exact text.
//! - Every `.avl` with a `.run` beside it (samples and test data): the run
//!   lines are `volar runcases`' warnings plus the count of the cases it
//!   writes, so they rest on the same reader T626 checks against AVL; the
//!   cases that no command can trim (T3566) are pinned.
//! - `--json` output is unchanged by the `.run` file.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str], stdin: Option<Vec<u8>>) -> Output {
    let mut c = Command::cargo_bin("volar").unwrap();
    c.current_dir(dir).args(args);
    if let Some(b) = stdin {
        c.write_stdin(b);
    }
    c.output().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// A scratch folder holding vanilla.avl and its airfoil, without a `.run`.
fn vanilla_scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-check-run-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    dir
}

/// vanilla.run with every line equal to `from` (without its trailing blanks
/// and the NUL bytes AVL's RUNSAV wrote) replaced by `to`.
fn vanilla_run_with(from: &str, to: &str) -> String {
    let run = std::fs::read_to_string(runs_dir().join("vanilla.run"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut n = 0;
    let out: String = run
        .split_inclusive('\n')
        .map(|l| {
            if l.trim_end_matches([' ', '\0', '\n']) == from {
                n += 1;
                format!("{to}\n")
            } else {
                l.to_string()
            }
        })
        .collect();
    assert!(n > 0, "{from:?} not in vanilla.run");
    out
}

const VANILLA_LOADED: &str = "vanilla.avl: loaded, 5 surfaces and 0 bodies (images included), 0 warnings\n\
     vanilla.avl: note: the wake of Wing passes 0.0908 from H-stab, inside its vortex cores \
     (radius up to 1.06), so the downwash there depends on the mesh; strips of Wing no wider than \
     0.045 or `CORE` 0 0.22 1 keep them apart\n\
     What these notes mean: https://github.com/KAISHI0424/VOLAR/blob/main/docs/model-notes.md\n";

#[test]
fn b737_lists_its_run_cases() {
    let dir = runs_dir();
    let out = volar(&dir, &["check", "b737.avl"], None);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stderr), "");
    let bytes = std::fs::read(dir.join("b737.avl")).unwrap();
    let stdin = volar(&dir, &["check", "-"], Some(bytes));
    // From stdin there is no b737.mass beside it (T298), nor a .run file.
    let mass = "b737.mass: mass 77146 kg, C.G. 19.8939 0 0.355272 m, 11 items, 0 warnings\n";
    let want = text(&stdin.stdout).replace("-:", "b737.avl:")
        + mass
        + "b737.run: 1 run case, 0 warnings\n";
    assert_eq!(text(&out.stdout), want);
    assert!(text(&out.stdout).ends_with(&format!(
        "b737.avl: loaded, 11 surfaces and 0 bodies (images included), 0 warnings\n\
         b737.avl: note: all 11 surfaces share COMPONENT 1, so --rate-terms finds no wake lag \
         between them; add --lag-pairs Wing:Stab,Wing:Fin\n\
         {}\n{mass}b737.run: 1 run case, 0 warnings\n",
        volar_cli::check::NOTES_LINE
    )));
}

#[test]
fn no_run_file_no_run_lines() {
    let dir = vanilla_scratch("none");
    let out = volar(&dir, &["check", "vanilla.avl"], None);
    assert_eq!(out.status.code(), Some(0));
    let got = text(&out.stdout);
    assert!(got.ends_with(VANILLA_LOADED), "{got}");
    assert!(!got.contains(".run"), "{got}");
    // With the sample's .run it gains exactly one line.
    std::fs::copy(runs_dir().join("vanilla.run"), dir.join("vanilla.run")).unwrap();
    let with = volar(&dir, &["check", "vanilla.avl"], None);
    assert_eq!(with.status.code(), Some(0));
    assert_eq!(
        text(&with.stdout),
        got + "vanilla.run: 5 run cases, 0 warnings\n"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn bad_lines_read_errors_and_crashes() {
    let dir = vanilla_scratch("bad");
    let cases: [(&str, &str, &str, i32); 3] = [
        (
            " alpha     =   8.24035",
            " zzzz      =   1.0",
            "vanilla.run:15: warning: Ignoring unrecognized parameter: zzzz\n\
             vanilla.run: 5 run cases, 1 warning\n",
            0,
        ),
        (
            " beta      =   0.00000",
            " beta      =   abc",
            "vanilla.run:16: error: not a number: beta      =   abc; AVL 3.52 reads no \
             run cases from the file and uses its default ones\n",
            0,
        ),
        (
            " beta      =   0.00000",
            " beta      =",
            "vanilla.run:16: error: a blank value or run-case index; AVL 3.52 stops with \
             \"Fortran runtime error: End of file\"\n",
            1,
        ),
    ];
    for (from, to, tail, code) in cases {
        std::fs::write(dir.join("vanilla.run"), vanilla_run_with(from, to)).unwrap();
        let out = volar(&dir, &["check", "vanilla.avl"], None);
        assert_eq!(out.status.code(), Some(code), "{to}");
        assert_eq!(text(&out.stderr), "", "{to}");
        let got = text(&out.stdout);
        assert!(
            got.ends_with(&format!("{VANILLA_LOADED}{tail}")),
            "{to}: {got}"
        );
        // T3321: the JSON says the same.
        let lines = got.split_inclusive('\n');
        let lines: String = lines.filter(|l| l.starts_with("vanilla.run:")).collect();
        assert_eq!(json_lines(&dir, "vanilla.avl", code), lines, "{to}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3321: `volar check --json`'s `run` for `name` in `dir`, written as the
/// text report's lines about the `.run` file; the exit code is `code`.
fn json_lines(dir: &Path, name: &str, code: i32) -> String {
    let out = volar(dir, &["check", "--json", name], None);
    assert_eq!(out.status.code(), Some(code), "{name}");
    assert_eq!(text(&out.stderr), "", "{name}");
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let run = &v["run"];
    let file = run["file"].as_str().unwrap();
    let line = |v: &serde_json::Value, kind: &str| {
        let message = v["message"].as_str().unwrap();
        format!("{file}:{}: {kind}: {message}\n", v["line"])
    };
    let list = |key: &str| run[key].as_array().unwrap().clone();
    let warnings = list("warnings");
    let mut out: String = warnings.iter().map(|w| line(w, "warning")).collect();
    match run.get("error") {
        Some(e) => {
            assert_eq!((&run["cases"], list("left_out").len()), (&0.into(), 0));
            out += &line(e, "error");
        }
        None => {
            let s = |n: usize| if n == 1 { "" } else { "s" };
            let (n, w) = (run["cases"].as_u64().unwrap() as usize, warnings.len());
            out += &format!("{file}: {n} run case{}, {w} warning{}\n", s(n), s(w));
        }
    }
    for c in list("left_out") {
        out += &line(&c, "note");
        let message = c["message"].as_str().unwrap();
        assert!(message.starts_with(&format!("run case {} has no ", c["case"])));
        for (name, value) in c["parameters"].as_object().unwrap() {
            assert!(message.contains(name) && message.contains(&value.to_string()));
        }
    }
    // T3855: only there when no case has the .mass file's masses.
    let other = run.get("other_mass").map(|c| {
        let message = c["message"].as_str().unwrap();
        let (of_run, of_file) = message.split_once(", not ").unwrap();
        let [mine, theirs] = ["parameters", "mass_file"].map(|k| c[k].as_object().unwrap());
        assert!(!mine.is_empty() && mine.keys().eq(theirs.keys()));
        for (name, value) in mine {
            let value = value.as_f64().unwrap();
            assert!(of_run.contains(&format!("{name} {value}")), "{message}");
            // The message has six digits.
            let six = format!("{:.5e}", theirs[name].as_f64().unwrap());
            let six: f64 = six.parse().unwrap();
            assert!(of_file.contains(&six.to_string()), "{message}: {six}");
        }
        line(c, "note")
    });
    // T3842: only there when a case lacks something.
    if let Some(cases) = run.get("not_for_modes") {
        assert!(!cases.as_array().unwrap().is_empty());
        for c in cases.as_array().unwrap() {
            out += &line(c, "note");
            let names: Vec<&str> = c["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap())
                .collect();
            let message = c["message"].as_str().unwrap();
            // T3949: one without any, beside a mass file.
            if names.ends_with(&["mass", "Ixx", "Iyy", "Izz"]) {
                let start = format!("run case {} has no ", c["case"]);
                assert!(message.starts_with(&start) && v.get("mass").is_some());
                assert!(names.iter().all(|n| message.contains(n)));
                continue;
            }
            assert_eq!(
                message,
                format!(
                    "run case {} has a mass or an inertia, but no {} line, which `volar modes` \
                     needs too; AVL 3.52 takes 0 there",
                    c["case"],
                    names.join(", ")
                )
            );
        }
    }
    // T3938: only there when a case has one.
    if let Some(cases) = run.get("far_centers") {
        assert!(!cases.as_array().unwrap().is_empty());
        for c in cases.as_array().unwrap() {
            let message = c["message"].as_str().unwrap();
            assert!(message.starts_with(&format!("run case {}: ", c["case"])));
            out += &line(c, "note");
        }
    }
    // T3935: only there when a case has one.
    if let Some(cases) = run.get("odd_inertias") {
        assert!(!cases.as_array().unwrap().is_empty());
        for c in cases.as_array().unwrap() {
            let message = c["message"].as_str().unwrap();
            assert!(message.starts_with(&format!("run case {}: I", c["case"])));
            out += &line(c, "note");
        }
    }
    out + &other.unwrap_or_default()
}

/// T3938: a run case, and a mass file, whose center of gravity lies farther
/// outside the airplane than it is long gets a note, in the text and the JSON.
#[test]
fn a_center_far_outside_the_airplane_is_noted() {
    let dir = std::env::temp_dir().join(format!("volar-run-far-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["plane.avl", "plane.mass", "plane.run"] {
        std::fs::copy(runs_dir().join(name), dir.join(name)).unwrap();
    }
    let read = |name: &str| -> String {
        let text = std::fs::read_to_string(runs_dir().join(name)).unwrap();
        text.replace("\r\n", "\n")
    };
    let said = || -> Vec<String> {
        let got = text(&volar(&dir, &["check", "plane.avl"], None).stdout);
        let lines = got.split_inclusive('\n');
        let of_run: String = lines.filter(|l| l.starts_with("plane.run:")).collect();
        assert_eq!(json_lines(&dir, "plane.avl", 0), of_run);
        let far = got.lines().filter(|l| l.contains("far outside"));
        far.map(str::to_string).collect()
    };
    assert_eq!(said(), [""; 0]);
    let json = |at: &str| -> serde_json::Value {
        let out = volar(&dir, &["check", "--json", "plane.avl"], None);
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        v.pointer(at).cloned().unwrap_or_default()
    };
    assert_eq!(json("/mass/far_center"), serde_json::Value::Null);
    assert_eq!(json("/run/far_centers"), serde_json::Value::Null);
    // The run case's place in mm, and the mass file's.
    let run: String = (read("plane.run").lines())
        .map(|l| match l.split('=').next().unwrap().trim() {
            "X_cg" => " X_cg = 24.63\n".into(),
            "Z_cg" => " Z_cg = 223.9\n".into(),
            _ => format!("{l}\n"),
        })
        .collect();
    std::fs::write(dir.join("plane.run"), &run).unwrap();
    let mass = read("plane.mass").replace("0.02463", "24.63");
    assert_ne!(mass, read("plane.mass"));
    std::fs::write(dir.join("plane.mass"), mass).unwrap();
    let header = run.lines().position(|l| l.contains("Run case  1")).unwrap() + 1;
    let got = said();
    let [of_mass, of_run] = &got[..] else {
        panic!("{got:?}")
    };
    let x = "which lies between x = -0.25 and 6.3";
    let units = "in other units than the .avl file's?";
    assert_eq!(
        of_mass,
        &format!(
            "plane.mass: note: C.G. x 24.63 Lunit is far outside the airplane, {x}: is it {units}"
        )
    );
    let message = format!(
        "run case 1: X_cg 24.63 and Z_cg 223.9 are far outside the airplane, {x} and z = 0 and \
         1.5: are they {units}"
    );
    assert_eq!(of_run, &format!("plane.run:{header}: note: {message}"));
    assert_eq!(
        json("/mass/far_center"),
        of_mass["plane.mass: note: ".len()..]
    );
    assert_eq!(
        json("/run/far_centers"),
        serde_json::json!([{"line": header, "case": 1, "message": message}])
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3935: a run case whose inertias no solid body has gets a note at its
/// header, in the text and in the JSON's `run.odd_inertias`; one with a line
/// too few, without a mass or at the limit does not.
#[test]
fn a_run_case_with_the_inertias_of_no_body_is_noted() {
    let dir = std::env::temp_dir().join(format!("volar-run-odd-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("plane.avl"), dir.join("plane.avl")).unwrap();
    let run = std::fs::read_to_string(runs_dir().join("plane.run")).unwrap();
    let run = run.replace("\r\n", "\n");
    // Two cases, the second with the lines of `second` for its masses.
    let of = |second: [&str; 4]| {
        let names = ["mass", "Ixx", "Iyy", "Izz"];
        let changed = run.lines().filter_map(|l| {
            let name = l.split('=').next().unwrap().trim();
            match names.iter().position(|n| *n == name) {
                Some(k) if second[k].is_empty() => None,
                Some(k) => Some(format!(" {name} = {}\n", second[k])),
                None => Some(l.replace("Run case  1", "Run case  2") + "\n"),
            }
        });
        let out = format!("{run}{}", changed.collect::<String>());
        std::fs::write(dir.join("plane.run"), &out).unwrap();
        let header = out.lines().position(|l| l.contains("Run case  2")).unwrap() + 1;
        let got = text(&volar(&dir, &["check", "plane.avl"], None).stdout);
        let lines = got.split_inclusive('\n');
        let lines: String = lines.filter(|l| l.starts_with("plane.run:")).collect();
        assert_eq!(json_lines(&dir, "plane.avl", 0), lines);
        let notes = lines
            .lines()
            .filter(|l| l.contains(", which no body's is") || l.contains("no body has"));
        let start = format!("plane.run:{header}: note: run case 2: ");
        let notes: Vec<_> = notes
            .map(|l| l.strip_prefix(&start).unwrap().to_string())
            .collect();
        notes
    };
    let why =
        ", which no body's is: are two of them exchanged, or is one missing or in other units?";
    let over = |what: &str| vec![format!("{what}{why}")];
    assert_eq!(
        of(["1", "1", "4", "2"]),
        over("Iyy 4 is over Ixx + Izz = 3")
    );
    assert_eq!(
        of(["1", "1", "2", "9"]),
        over("Izz 9 is over Ixx + Iyy = 3")
    );
    assert_eq!(
        of(["1", "0.5", "0", "0"]),
        over("Ixx 0.5 is over Iyy + Izz = 0")
    );
    assert_eq!(
        of(["1", "1", "2", "-3"]),
        ["Izz is -3, but no body has a negative moment of inertia"]
    );
    for fine in [
        ["1", "1", "2", "3"],
        ["1", "1", "2", "3.14"],
        ["1", "0", "0", "0"],
        // Without a mass, or a line for one: 0 in AVL.
        ["0", "1", "2", "9"],
        ["", "1", "2", "9"],
        ["1", "", "2", "9"],
    ] {
        assert_eq!(of(fine), [""; 0], "{fine:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

fn avl_with_run(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            avl_with_run(&p, out);
        } else if p.extension().is_some_and(|x| x == "avl") && p.with_extension("run").exists() {
            out.push(p);
        }
    }
}

#[test]
fn run_lines_equal_runcases_report() {
    let mut files = Vec::new();
    avl_with_run(&runs_dir(), &mut files);
    avl_with_run(&workspace_root().join("tests/data"), &mut files);
    files.sort();
    let mut checked = 0;
    for avl in &files {
        let dir = avl.parent().unwrap();
        let name = avl.file_name().unwrap().to_str().unwrap();
        let stem = name.strip_suffix(".avl").unwrap();
        let run = format!("{stem}.run");
        let check = volar(dir, &["check", name], None);
        if check.status.code() != Some(0) && !text(&check.stdout).contains(&format!("{run}:")) {
            // The .avl itself is refused: nothing about the .run.
            continue;
        }
        let mine = |l: &&str| l.starts_with(&format!("{run}:"));
        // T3319: `volar check`'s own notes, of the three files that have any.
        let note = |l: &str| l.contains(": note: ");
        let stdout = text(&check.stdout);
        let lines = || stdout.split_inclusive('\n').filter(mine);
        let notes: String = lines().filter(|l| note(l)).collect();
        let (cases, what, values): (&[_], _, _) =
            match avl.strip_prefix(workspace_root().join("tests/data")) {
                Ok(p) if p == Path::new("marks/note.avl") => (&[2], "X_cg line", "0.25"),
                Ok(p) if p == Path::new("marks/title.avl") => (&[1], "X_cg line", "0.25"),
                Ok(p) if p == Path::new("startup/files/odd.avl") => {
                    (&[3, 17], "Mach and X_cg lines", "0.1 and 0.25")
                }
                _ => (&[], "", ""),
            };
        let left_out: String = (1..)
            .zip(cases)
            .map(|(case, line)| {
                format!(
                    "{run}:{line}: note: run case {case} has no {what}; AVL 3.52 takes 0 there, \
                     not the .avl file's {values}\n"
                )
            })
            .collect();
        // T3949: the three without masses beside a mass file, by what each
        // case lacks besides; the mass file gives all but the speed.
        let lacks: &[&str] = match stem {
            "note" | "title" => &["grav.acc."],
            "odd" => &["density, grav.acc.", "velocity, density, grav.acc."],
            _ => &[],
        };
        let bare: String = (1..)
            .zip(cases.iter().zip(lacks))
            .map(|(case, (line, lacks))| {
                let gives = lacks.trim_start_matches("velocity, ");
                format!(
                    "{run}:{line}: note: run case {case} has no {lacks}, mass, Ixx, Iyy and Izz \
                     lines, which `volar modes` needs; AVL 3.52 takes 0 there; {stem}.mass gives \
                     {gives}, mass, Ixx, Iyy and Izz, which AVL's `MSET 0` writes into the run \
                     cases\n"
                )
            })
            .collect();
        // T3855: the samples saved before their mass file's last change, and
        // the cases of tests/data/mset, whose run file is another model's.
        let vanilla = "mass 100, Ixx 400, Iyy 200 and Izz 600";
        let supra = "mass 1.2502, Ixx 0.474178, Iyy 0.0957865 and Izz 0.566328";
        let other = match stem {
            "supra" | "supra0" | "suprad" => (supra, "1.35785, 0.485764, 0.10082 and 0.582879"),
            "m01_units" => (vanilla, "0.0095, 0.0000465364, 0.000422266 and 0.000432979"),
            "m05_repeated_units" => (vanilla, "9.5, 7.21221, 61.503 and 63.2315"),
            _ => ("", ""),
        };
        let other = match other {
            (_, "") => String::new(),
            (mine, theirs) => format!(
                "{run}:3: note: run case 1 has {mine}, not {stem}.mass's {theirs}; AVL 3.52 uses the \
                 run case's until `MSET 0`\n"
            ),
        };
        // T3935: a recorded session's own, for AVL's MODE at odd values.
        let odd = match stem {
            "zero" if avl.ends_with("modezero/zero.avl") => {
                "zero.run:89: note: run case 3: Izz is -1, but no body has a negative moment of inertia\n"
            }
            _ => "",
        };
        assert_eq!(notes, left_out + &bare + odd + &other, "{}", avl.display());
        // T3566: the files whose cases (at these header lines) lack a
        // constraint; test data for the reader alone, no samples.
        let untrimmed: &[usize] = match stem {
            "odd" => &[3, 17],
            // Its case 1 has no header: the first one left out is case 2's.
            "r08_utf8_wide_prefix" => &[3, 3],
            "r06_latin1_two_cases" => &[1, 5],
            "r01_latin1_short"
            | "r02_latin1_long"
            | "r03_utf8_short"
            | "r04_utf8_split"
            | "r05_utf8_many"
            | "r09_latin1_unknown_name"
            | "r10_latin1_control_match"
            | "r11_utf8_avl_latin1_run"
            | "r12_utf8_control_match" => &[1],
            // T3573: a control that its line can't name.
            "wing" if avl.ends_with("names-in-names/wing.avl") => &[2],
            _ => &[],
        };
        let trims = |l: &&str| l.contains(" can't be trimmed: ");
        let headers: Vec<usize> = lines()
            .filter(trims)
            .map(|l| l.split(':').nth(1).unwrap().parse().unwrap())
            .collect();
        assert_eq!(headers, untrimmed, "{}", avl.display());
        let got: String = lines().filter(|l| !note(l)).collect();
        let rc = volar(dir, &["runcases", &run, "--avl", name], None);
        let rc_err = text(&rc.stderr);
        let want = match rc.status.code() {
            Some(0) => {
                let n = text(&rc.stdout).matches(" Run case ").count();
                let warns = rc_err.matches(": warning: ").count();
                let lines: String = rc_err
                    .split_inclusive('\n')
                    .filter(|l| l.contains(": warning: "))
                    .collect();
                format!(
                    "{lines}{run}: {n} run case{}, {warns} warning{}\n",
                    if n == 1 { "" } else { "s" },
                    if warns == 1 { "" } else { "s" }
                )
            }
            _ => rc_err
                .split_inclusive('\n')
                .filter(|l| l.starts_with(&format!("{run}:")))
                .collect(),
        };
        assert_eq!(got, want, "{}", avl.display());
        let crashed = want.contains("Fortran runtime error");
        assert_eq!(json_lines(dir, name, i32::from(crashed)), got + &notes);
        assert_eq!(
            check.status.code(),
            Some(i32::from(crashed)),
            "{}",
            avl.display()
        );
        checked += 1;
    }
    assert!(checked >= 30, "{checked}");
}

/// T3566: a warning at the header of each case that no command can trim: a
/// variable without a constraint, two that hold the same thing, a line that
/// AVL ignores; and the commands do stop at each, and at no other.
#[test]
fn a_case_that_nothing_can_trim_has_a_warning() {
    let dir = vanilla_scratch("ill-posed");
    let run = std::fs::read_to_string(runs_dir().join("vanilla.run"))
        .unwrap()
        .replace("\r\n", "\n");
    // What to do to the lines of each case that start so; the third and the fifth are as they were.
    let mut lines: Vec<String> = Vec::new();
    let mut case = 0;
    let mut headers = Vec::new();
    let mut ignored = 0;
    for l in run.lines() {
        if l.starts_with(" Run case") {
            case += 1;
            headers.push(lines.len() + 1);
        }
        let starts = |name: &str| l.starts_with(&format!(" {name:<12} ->"));
        match case {
            1 if starts("pb/2V") || starts("flap") => {}
            2 if starts("rudder") => {
                lines.push(" rudder       ->  Cl roll mom =   0.00000".into());
            }
            4 if starts("elevator") => {
                ignored = lines.len() + 1;
                lines.push(l.replacen("elevator ", "elevetor ", 1));
            }
            _ => lines.push(l.to_string()),
        }
    }
    assert_eq!((case, headers.len(), ignored > 0), (5, 5, true));
    std::fs::write(dir.join("vanilla.run"), lines.join("\n") + "\n").unwrap();
    let mut want = vec![
        (
            headers[0],
            "run case 1 can't be trimmed: add `pb/2V -> pb/2V = 0`, `flap -> flap = 0` to the run \
             case"
                .to_string(),
        ),
        (
            headers[1],
            "run case 2 can't be trimmed: `aileron` and `rudder` both hold `Cl roll mom`"
                .to_string(),
        ),
        (
            headers[3],
            format!(
                "run case 4 can't be trimmed: without the ignored line {ignored}, `elevator` has \
                 no constraint"
            ),
        ),
        (
            ignored,
            "Ignoring unrecognized variable: elevetor".to_string(),
        ),
    ];
    let said = |want: &[(usize, String)]| -> String {
        let lines = want
            .iter()
            .map(|(n, m)| format!("vanilla.run:{n}: warning: {m}\n"));
        lines.collect::<String>() + &format!("vanilla.run: 5 run cases, {} warnings\n", want.len())
    };
    let out = volar(&dir, &["check", "vanilla.avl"], None);
    assert_eq!((out.status.code(), text(&out.stderr)), (Some(0), "".into()));
    let got = text(&out.stdout);
    assert!(
        got.ends_with(&format!("{VANILLA_LOADED}{}", said(&want))),
        "{got}"
    );
    assert_eq!(json_lines(&dir, "vanilla.avl", 0), said(&want));
    // T3571: `volar runcases` warns of the same, on stderr and in its JSON.
    let out = volar(&dir, &["runcases", "vanilla.run"], None);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out.stderr) + "vanilla.run: 5 run cases, 4 warnings\n",
        said(&want)
    );
    assert_eq!(text(&out.stdout).matches(" Run case ").count(), 5);
    let out = volar(&dir, &["runcases", "vanilla.run", "--json"], None);
    assert_eq!((out.status.code(), text(&out.stderr)), (Some(0), "".into()));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let listed: Vec<serde_json::Value> = want
        .iter()
        .map(|(line, message)| serde_json::json!({"line": line, "message": message}))
        .collect();
    assert_eq!(v["warnings"], serde_json::Value::Array(listed));
    for case in 1..=5 {
        let solved = volar(
            &dir,
            &["solve", "vanilla.avl", "--case", &case.to_string()],
            None,
        );
        assert_eq!(
            solved.status.success(),
            matches!(case, 3 | 5),
            "{case}: {}",
            text(&solved.stderr)
        );
    }

    // Cases that the headers jump over: 6 and 7 here.
    std::fs::write(
        dir.join("vanilla.run"),
        lines.join("\n") + "\n Run case  8:  far\n flap         ->  flap        =   1.00000\n",
    )
    .unwrap();
    let out = text(&volar(&dir, &["runcases", "vanilla.run"], None).stderr);
    let far: Vec<&str> = out.lines().skip(want.len()).collect();
    let row = lines.len() + 1;
    assert_eq!(far.len(), 3, "{out}");
    for (case, l) in (6..=7).zip(&far) {
        let why = "can't be trimmed: the file has no header for it";
        assert_eq!(
            *l,
            format!("vanilla.run:{row}: warning: run case {case} {why}")
        );
    }
    assert!(far[2].contains(&format!(
        ":{row}: warning: run case 8 can't be trimmed: add `alpha -> "
    )));

    // A case with a second header goes on where it was: its first one has
    // the warning, and the line it lacked may come there.
    lines.push(" Run case  1:  more".into());
    lines.push(" flap         ->  flap        =   1.00000".into());
    std::fs::write(dir.join("vanilla.run"), lines.join("\n") + "\n").unwrap();
    want[0].1 = "run case 1 can't be trimmed: add `pb/2V -> pb/2V = 0` to the run case".into();
    assert_eq!(json_lines(&dir, "vanilla.avl", 0), said(&want));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3319: under the summary line, a note for each run case that leaves out
/// what the `.avl` file gives.
#[test]
fn a_case_without_its_center_of_gravity_has_a_note() {
    let dir = vanilla_scratch("leftout");
    let before = text(&volar(&dir, &["check", "vanilla.avl"], None).stdout);
    let run = std::fs::read(runs_dir().join("vanilla.run")).unwrap();
    let kept: Vec<&[u8]> = run
        .split_inclusive(|&b| b == b'\n')
        .filter(|l| !l.starts_with(b" X_cg"))
        .collect();
    std::fs::write(dir.join("vanilla.run"), kept.concat()).unwrap();
    let out = volar(&dir, &["check", "vanilla.avl"], None);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stderr), "");
    let headers: Vec<usize> = (1..)
        .zip(&kept)
        .filter(|(_, l)| l.starts_with(b" Run case"))
        .map(|(n, _)| n)
        .collect();
    assert_eq!(headers.len(), 5);
    let notes: String = (1..)
        .zip(headers)
        .map(|(case, line)| {
            format!(
                "vanilla.run:{line}: note: run case {case} has no X_cg line; AVL 3.52 takes 0 \
                 there, not the .avl file's 0.5\n"
            )
        })
        .collect();
    assert_eq!(
        text(&out.stdout),
        format!("{before}vanilla.run: 5 run cases, 0 warnings\n{notes}")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3949: run cases without a mass or an inertia have a note only beside a
/// `.mass` file that has masses, in the text and in the JSON.
#[test]
fn a_case_without_masses_is_noted_beside_a_mass_file() {
    let dir = vanilla_scratch("nomasses");
    let run = std::fs::read_to_string(runs_dir().join("vanilla.run"))
        .unwrap()
        .replace("\r\n", "\n");
    // Without its second case's mass and inertias.
    let mut case = 0;
    let kept: String = run
        .split_inclusive('\n')
        .filter(|l| {
            case += usize::from(l.starts_with(" Run case"));
            case != 2
                || ![" mass", " Ixx", " Iyy", " Izz"]
                    .iter()
                    .any(|n| l.starts_with(n))
        })
        .collect();
    assert_eq!(kept.lines().count() + 4, run.lines().count());
    std::fs::write(dir.join("vanilla.run"), &kept).unwrap();
    let row = kept
        .lines()
        .enumerate()
        .filter(|(_, l)| l.starts_with(" Run case"));
    let row = 1 + row.map(|(i, _)| i).nth(1).unwrap();
    let summary = "vanilla.run: 5 run cases, 0 warnings\n";
    let all_of_it = format!(
        "{summary}vanilla.run:{row}: note: run case 2 has no mass, Ixx, Iyy and Izz lines, which \
         `volar modes` needs; AVL 3.52 takes 0 there; vanilla.mass gives mass, Ixx, Iyy and Izz, \
         which AVL's `MSET 0` writes into the run cases\n"
    );
    let check = || {
        let out = volar(&dir, &["check", "vanilla.avl"], None);
        assert_eq!(out.status.code(), Some(0));
        let all = text(&out.stdout);
        all[all.find(summary).unwrap()..].to_string()
    };
    assert_eq!(check(), summary);
    assert_eq!(json_lines(&dir, "vanilla.avl", 0), summary);
    for (mass, note) in [
        ("g = 10\nrho = 0.2\n", false),
        // The other cases' values, 100 kg with 400, 200 and 600.
        ("g = 10\nrho = 0.2\n100 0.5 0 0 400 200 600\n", true),
    ] {
        std::fs::write(dir.join("vanilla.mass"), mass).unwrap();
        let want = if note { &all_of_it } else { summary };
        assert!(check().starts_with(want), "{}", check());
        assert_eq!(check().contains("which `volar modes` needs"), note);
        assert_eq!(json_lines(&dir, "vanilla.avl", 0), want);
    }
}

/// T3842: a run case with a mass but without a density line has a note under
/// the summary line, in the text and in the JSON, with either line ends; and
/// `volar modes` says of the same case that its density is zero.
#[test]
fn a_case_with_a_mass_names_what_the_modes_lack() {
    let dir = vanilla_scratch("notformodes");
    let run = std::fs::read_to_string(runs_dir().join("vanilla.run"))
        .unwrap()
        .replace("\r\n", "\n");
    // Without its second case's density.
    let mut case = 0;
    let kept: String = run
        .split_inclusive('\n')
        .filter(|l| {
            case += usize::from(l.starts_with(" Run case"));
            case != 2 || !l.starts_with(" density")
        })
        .collect();
    assert_eq!(kept.lines().count() + 1, run.lines().count());
    let header = 1
        + (0..)
            .zip(kept.lines())
            .filter(|(_, l)| l.starts_with(" Run case"))
            .nth(1)
            .unwrap()
            .0;
    let want = format!(
        "vanilla.run: 5 run cases, 0 warnings\nvanilla.run:{header}: note: run case 2 has a mass \
         or an inertia, but no density line, which `volar modes` needs too; AVL 3.52 takes 0 there\n"
    );
    for text_of in [kept.clone(), kept.replace('\n', "\r\n")] {
        std::fs::write(dir.join("vanilla.run"), text_of).unwrap();
        let out = volar(&dir, &["check", "vanilla.avl"], None);
        assert_eq!(out.status.code(), Some(0));
        assert!(text(&out.stdout).ends_with(&want), "{}", text(&out.stdout));
        assert_eq!(json_lines(&dir, "vanilla.avl", 0), want);
    }
    let modes = |case: &str| {
        let out = volar(
            &dir,
            &["modes", "--table", "--case", case, "vanilla.avl"],
            None,
        );
        assert_eq!(out.status.code(), Some(0));
        text(&out.stderr).contains("its density is zero")
    };
    assert_eq!([modes("1"), modes("2")], [false, true]);
    std::fs::remove_dir_all(&dir).unwrap();
}
