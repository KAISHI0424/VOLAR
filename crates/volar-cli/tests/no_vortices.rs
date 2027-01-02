//! T2777: a model whose surfaces have no vortex elements (`Nchordwise` 0).
//! `volar check` says so in a note, the solving commands print AVL's text
//! (`volar-aero`'s `empty_strips_listings` compares the listings), and the
//! commands that need modes, where AVL stops with a segmentation fault,
//! refuse in one line. A model with a vortex, or with bodies only, gets none
//! of it. T3085: a surface without one beside others that have some has a
//! note of its own, also with an image and for a negative number, and
//! `volar check --json` names every such surface; none of AVL's samples.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const HEAD: &str = "T\n0.0\n0 0 0.0\n4.0 1.0 4.0\n0.0 0.0 0.0\n";
const WING: &str = "SURFACE\nWing\n4 1.0 6 1.0\nSECTION\n0.0 0.0 0 1 0\nSECTION\n0.1 2.0 0 0.6 0\n";
const BODY: &str = "BODY\nFuse\n12 1.0\nBFILE\nb.dat\n";
const IDLE: &str = "control `elevator` moves nothing: its surface `Tail` has no vortex elements";
const WHAT: &str = "no surface has vortex elements (Nchordwise is 0)";

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

/// `empty.avl` (the recorded `all-empty` tail), the same with a wing or a
/// body or both, a body alone, and each one's `.run` file.
fn set_up(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-no-vortices-{name}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let root = volar_testdata::workspace_root();
    let tail = std::fs::read_to_string(root.join("tests/data/empty-strips/all-empty.avl")).unwrap();
    assert!(tail.starts_with(HEAD));
    let run = std::fs::read_to_string(root.join("tests/data/polars/section.run")).unwrap();
    let run = run.replace("\r\n", "\n");
    let rate = " rb/2V        ->  rb/2V       =   0.00000    \n";
    assert!(run.contains(rate));
    let with_control = run.replace(
        rate,
        &format!("{rate} elevator     ->  elevator    =   2.00000    \n"),
    );
    let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
    for (stem, avl, run) in [
        ("empty", tail.clone(), &with_control),
        ("wing", format!("{tail}{WING}"), &with_control),
        ("both", format!("{tail}{BODY}"), &with_control),
        ("body", format!("{HEAD}{BODY}"), &run),
    ] {
        write(&format!("{stem}.avl"), &avl);
        write(&format!("{stem}.run"), run);
    }
    write("b.dat", "fuse\n1 0\n0.5 0.1\n0 0\n0.5 -0.1\n1 0\n");
    dir
}

#[test]
fn check_notes_it() {
    let dir = set_up("check");
    for (stem, noted) in [
        ("empty", true),
        ("both", true),
        ("wing", false),
        ("body", false),
    ] {
        let out = volar(&dir, &["check", &format!("{stem}.avl")]);
        assert_eq!(out.status.code(), Some(0), "{stem}: {}", text(&out.stderr));
        let out = text(&out.stdout);
        let note = format!(
            "{stem}.avl: note: {WHAT}: the surfaces carry no load and the far field is NaN, as in AVL\n"
        );
        assert_eq!(out.matches(&note).count(), usize::from(noted), "{out}");
        assert_eq!(out.contains(WHAT), noted, "{out}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The text's notes on empty surfaces, and the JSON's names.
fn noted(dir: &Path, file: &str) -> (Vec<String>, Option<serde_json::Value>) {
    let out = volar(dir, &["check", file]);
    assert_eq!(out.status.code(), Some(0), "{file}: {}", text(&out.stderr));
    let out = String::from_utf8_lossy(&out.stdout).into_owned();
    let notes = out.lines().filter(|l| l.contains("carr"));
    let notes = notes.map(str::to_string).collect();
    let out = volar(dir, &["check", "--json", file]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    (notes, v.get("empty_surfaces").cloned())
}

#[test]
fn check_names_each_empty_surface() {
    let dir = set_up("each");
    let one = |file: &str, name: &str| {
        format!(
            "{file}: note: surface `{name}` has no vortex elements (Nchordwise is below 1): \
             it carries no load, as in AVL"
        )
    };
    let all = |file: &str| {
        format!(
            "{file}: note: {WHAT}: the surfaces carry no load and the far field is NaN, as in AVL"
        )
    };
    let wing = |name: &str, spacing: &str| {
        WING.replace("Wing", name)
            .replace("4 1.0 6 1.0\n", &format!("{spacing}\n"))
    };
    let mirrored = "-3 1.0 6 1.0\nYDUPLICATE\n0.0";
    let (full, none) = ("4 1.0 6 1.0", "0 1.0 6 1.0");
    let cases = [
        ("full.avl", [full, full], vec![], vec![]),
        (
            "fin.avl",
            [full, none],
            vec![one("fin.avl", "Fin")],
            vec!["Fin"],
        ),
        (
            "left.avl",
            [mirrored, full],
            vec![one("left.avl", "Wing")],
            vec!["Wing"],
        ),
        (
            "two.avl",
            [none, mirrored],
            vec![all("two.avl")],
            vec!["Wing", "Fin"],
        ),
    ];
    for (file, [a, b], notes, names) in cases {
        let avl = format!("{HEAD}{}{}", wing("Wing", a), wing("Fin", b));
        std::fs::write(dir.join(file), avl).unwrap();
        let json = (!names.is_empty()).then(|| serde_json::json!(names));
        assert_eq!(noted(&dir, file), (notes, json), "{file}");
    }
    // Two empty ones beside a third: a line each, in the file's order.
    let avl = [HEAD, &wing("A", none), &wing("B", full), &wing("C", none)].concat();
    std::fs::write(dir.join("three.avl"), avl).unwrap();
    let notes = vec![one("three.avl", "A"), one("three.avl", "C")];
    let names = serde_json::json!(["A", "C"]);
    assert_eq!(noted(&dir, "three.avl"), (notes, Some(names)));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn no_sample_has_an_empty_surface() {
    let dir = volar_testdata::runs_dir();
    let names = std::fs::read_dir(&dir).unwrap();
    let names = names.map(|e| e.unwrap().file_name().into_string().unwrap());
    let mut files: Vec<String> = names.filter(|n| n.ends_with(".avl")).collect();
    files.sort();
    assert!(files.len() > 20);
    for file in &files {
        assert_eq!(noted(&dir, file), (vec![], None), "{file}");
    }
}

#[test]
fn modes_are_refused() {
    let dir = set_up("modes");
    let commands: [(&str, &[&str]); 6] = [
        ("modes", &[]),
        ("modes", &["--json"]),
        ("modes", &["--approximate"]),
        ("locus", &["--speed", "10:20:2"]),
        ("bode", &["--control", "elevator"]),
        ("response", &["--step", "1", "--control", "elevator"]),
    ];
    for (command, args) in commands {
        for stem in ["empty", "both"] {
            let file = format!("{stem}.avl");
            let out = volar(&dir, &[&[command, file.as_str()], args].concat());
            assert_eq!(out.status.code(), Some(1), "{command} {stem} {args:?}");
            assert_eq!(text(&out.stdout), "", "{command} {stem} {args:?}");
            assert_eq!(
                text(&out.stderr),
                format!("volar {command}: {WHAT}, so there are no modes\n"),
                "{stem} {args:?}"
            );
        }
        let out = volar(&dir, &[&[command, "wing.avl"], args].concat());
        assert_eq!(
            out.status.code(),
            Some(0),
            "{command} {args:?}: {}",
            text(&out.stderr)
        );
        assert!(!text(&out.stdout).contains("NaN"), "{command} {args:?}");
    }
    let out = volar(&dir, &["modes", "body.avl"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(dir);
}

/// The solving commands still run, with a zero derivative for the control.
#[test]
fn solves_run() {
    let dir = set_up("solve");
    for command in ["solve", "derivs", "hinge", "shear", "loads"] {
        for json in [false, true] {
            let args = [
                &[command, "empty.avl"][..],
                if json { &["--json"] } else { &[] },
            ]
            .concat();
            let out = volar(&dir, &args);
            assert_eq!(
                out.status.code(),
                Some(0),
                "{args:?}: {}",
                text(&out.stderr)
            );
        }
    }
    let out = text(&volar(&dir, &["derivs", "empty.avl"]).stdout);
    assert!(
        out.contains(" z' force CL |   CLd01 =   0.000000\n"),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// Surfaces without a single strip have a note of their own: AVL's far field
/// is 0 then, not NaN.
#[test]
fn no_strips_at_all() {
    let quirks = volar_testdata::workspace_root().join("tests/data/avl-quirks");
    let file = "n06_zero_strip_surface.avl";
    let dir = std::fs::read_dir(quirks)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.join(file).is_file())
        .unwrap();
    let out = text(&volar(&dir, &["check", file]).stdout);
    let note = "note: no surface has strips: the surfaces carry no load, as in AVL\n";
    // T4047's note follows: the file's surface is half a wing.
    let notes: Vec<&str> = out
        .split_inclusive('\n')
        .filter(|l| l.contains(": note: "))
        .collect();
    let [first, half] = notes[..] else {
        panic!("{out}")
    };
    assert_eq!(first, format!("{file}: {note}"));
    assert!(
        half.contains("surface `Wing` is on the right side only"),
        "{half}"
    );
    let end = format!("{first}{half}{}\n", volar_cli::check::NOTES_LINE);
    assert!(out.ends_with(&end), "{out}");
    let out = text(&volar(&dir, &["solve", file]).stdout);
    assert!(out.contains("  CLtot =   0.00000\n"), "{out}");
    assert!(out.contains("CDff  = 0.0000000"), "{out}");
}

/// T3114: the commands that solve say on stderr which surface carries no
/// load, in `volar check`'s words, once, and nothing with `--quiet`; what
/// they print is the same. Commands that solve nothing don't, nor does any
/// for a model whose surfaces all have vortices.
#[test]
fn solving_commands_note_each_empty_surface() {
    let dir = set_up("notes");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    // The recorded tail beside a wing, with a mass for the modes.
    let mass = |stem: &str| {
        let run = std::fs::read_to_string(dir.join(format!("{stem}.run"))).unwrap();
        let run: Vec<String> = run
            .lines()
            .map(|l| {
                let to = |v: &str| format!("{} = {v}", l.split('=').next().unwrap());
                match l.split('=').next().unwrap().trim() {
                    "velocity" => to("20.0"),
                    "density" => to("1.225"),
                    "grav.acc." => to("9.81"),
                    "mass" => to("5.0"),
                    "Ixx" | "Iyy" | "Izz" => to("2.0"),
                    _ => l.to_string(),
                }
            })
            .collect();
        write(&format!("{stem}.run"), &(run.join("\n") + "\n"));
    };
    mass("wing");
    let model = std::fs::read_to_string(dir.join("wing.avl")).unwrap();
    let full = model.replacen("\n0 1.0 4 1.0\n", "\n2 1.0 4 1.0\n", 1);
    assert_ne!(model, full);
    write("full.avl", &full);
    let run = std::fs::read_to_string(dir.join("wing.run")).unwrap();
    write("full.run", &run);
    for stem in ["wing", "full", "empty"] {
        write(
            &format!("{stem}.polars"),
            "Wing, 1, p.csv\nWing, 2, p.csv\n",
        );
        write(
            &format!("{stem}.toml"),
            &format!(
                "[sweep]\nmodel = \"{stem}.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [1, 2]\n"
            ),
        );
    }
    write(
        "p.csv",
        "re,mach,alpha,cl,cd,cm\n1e6,0,-10,-1.0,0.02,0\n1e6,0,0,0,0.01,0\n1e6,0,10,1.0,0.02,0\n1e6,0,20,0.8,0.1,0\n",
    );
    let tail = "surface `Tail` has no vortex elements (Nchordwise is below 1): it carries no load, \
                as in AVL";
    let solving: [(&str, &[&str]); 18] = [
        ("solve", &[]),
        ("solve", &["--json"]),
        ("trim", &[]),
        ("derivs", &[]),
        ("hinge", &[]),
        ("shear", &[]),
        ("loads", &[]),
        ("survey", &["--line", "0,0,1:0,1,1:3"]),
        ("pressures", &[]),
        ("run", &[]),
        ("grid", &["--vary", "alpha=0:2:2"]),
        ("modes", &[]),
        ("response", &["--step", "1", "--control", "elevator"]),
        ("bode", &["--control", "elevator"]),
        ("locus", &["--speed", "18:22:2"]),
        ("polars", &["--alpha", "1,2"]),
        ("stall", &["--alpha", "1,2"]),
        ("sweep", &["--no-summary"]),
    ];
    for (command, args) in solving {
        let ext = match command {
            "sweep" => "toml",
            "run" => "run",
            _ => "avl",
        };
        let of = |stem: &str, more: &[&str]| {
            let file = format!("{stem}.{ext}");
            let out = volar(&dir, &[&[command, file.as_str()], args, more].concat());
            assert_eq!(
                out.status.code(),
                Some(0),
                "{command} {stem}: {}",
                text(&out.stderr)
            );
            (out.stdout, text(&out.stderr))
        };
        let (plain, err) = of("wing", &[]);
        let (quiet, silent) = of("wing", &["--quiet"]);
        assert_eq!(plain, quiet, "{command}");
        let note = format!("wing.avl: note: {tail}\n");
        assert_eq!(err.matches(&note).count(), 1, "{command}: {err}");
        // T3215: the elevator is on the tail alone.
        let note = format!("wing.avl: note: {IDLE}\n");
        assert_eq!(err.matches(&note).count(), 1, "{command}: {err}");
        assert!(!silent.contains("moves nothing"), "{command}: {silent}");
        assert!(!silent.contains("carr"), "{command}: {silent}");
        let full = of("full", &[]).1;
        assert!(
            !full.contains("carr") && !full.contains("moves nothing"),
            "{command}"
        );
    }
    // Every surface empty: the note for all, but where the command refuses
    // the model in those words (`modes_are_refused_in_one_line`).
    let out = text(&volar(&dir, &["solve", "empty.avl"]).stderr);
    assert_eq!(
        out,
        format!(
            "empty.avl: note: {WHAT}: the surfaces carry no load and the far field is NaN, as in \
             AVL\n"
        )
    );
    for args in [
        &["fmt", "wing.avl"][..],
        &["runcases", "wing.run"],
        &["stl", "wing.avl", "-o", "wing.stl"],
    ] {
        let err = text(&volar(&dir, args).stderr);
        assert!(!err.contains("vortex elements"), "{args:?}: {err}");
    }
    // `volar check --solve` says it in its own text, once.
    let out = volar(&dir, &["check", "wing.avl", "--solve"]);
    let all = text(&out.stdout) + &text(&out.stderr);
    assert_eq!(all.matches(tail).count(), 1, "{all}");
    let _ = std::fs::remove_dir_all(dir);
}

/// T3215: a control on empty surfaces alone, in `volar check`, and why a run
/// case that sets it by a force or moment has no solution, in the commands
/// that trim.
#[test]
fn a_control_that_moves_nothing() {
    let dir = set_up("idle");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    let idle = |file: &str| -> (Vec<String>, Option<serde_json::Value>) {
        let out = volar(&dir, &["check", file]);
        assert_eq!(out.status.code(), Some(0), "{file}: {}", text(&out.stderr));
        let out = text(&out.stdout);
        let start = format!("{file}: note: control ");
        let notes = out.lines().filter_map(|l| l.strip_prefix(&start));
        let notes = notes.map(str::to_string).collect();
        let out = volar(&dir, &["check", "--json", file]);
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        (notes, v.get("idle_controls").cloned())
    };
    // A surface with controls, by name, on each of its two sections.
    let surface = |name: &str, n: i32, first: &[&str], second: &[&str]| {
        let lines = |c: &[&str]| -> String {
            let line = |c: &&str| format!("CONTROL\n{c} 1 0.7 0 0 0 1\n");
            c.iter().map(line).collect()
        };
        format!(
            "SURFACE\n{name}\n{n} 1.0 6 1.0\nSECTION\n0 0 0 1 0\n{}SECTION\n0.1 2 0 0.6 0\n{}",
            lines(first),
            lines(second)
        )
    };
    let both = ["flap", "tab"];
    let long = "a-name-of-20-letters";
    type Case<'a> = (
        &'a str,
        [String; 3],
        &'a [&'a str],
        Option<serde_json::Value>,
    );
    let cases: [Case; 6] = [
        (
            "one.avl",
            [
                surface("A", 4, &["flap"], &["flap"]),
                surface("B", 0, &both, &["tab"]),
                surface("C", 0, &[], &["fin", "flap"]),
            ],
            &[
                "`tab` moves nothing: its surface `B` has no vortex elements",
                "`fin` moves nothing: its surface `C` has no vortex elements",
            ],
            Some(serde_json::json!(["tab", "fin"])),
        ),
        (
            "two.avl",
            [
                surface("A", 0, &["tab"], &both),
                surface("B", 2, &[], &[]),
                surface("C", -1, &["tab"], &[]),
            ],
            &[
                "`tab` moves nothing: its surfaces `A`, `C` have no vortex elements",
                "`flap` moves nothing: its surface `A` has no vortex elements",
            ],
            Some(serde_json::json!(["tab", "flap"])),
        ),
        (
            // An empty surface without a control, a control that works.
            "none.avl",
            [
                surface("A", 4, &both, &both),
                surface("B", 0, &[], &[]),
                surface("C", 1, &[], &["fin"]),
            ],
            &[],
            None,
        ),
        (
            // The one note for all says more.
            "all.avl",
            [
                surface("A", 0, &both, &both),
                surface("B", 0, &[], &[]),
                surface("C", 0, &[], &["fin"]),
            ],
            &[],
            None,
        ),
        (
            "full.avl",
            [
                surface("A", 1, &both, &both),
                surface("B", 1, &[], &[]),
                surface("C", 1, &[], &["fin"]),
            ],
            &[],
            None,
        ),
        (
            // AVL keeps 16 bytes and takes each line for a control.
            "long.avl",
            [
                surface("A", 1, &[], &[]),
                surface("B", 0, &[long], &[long]),
                surface("C", 1, &[long], &[]),
            ],
            &[
                "`a-name-of-20-let` moves nothing: its surface `B` has no vortex elements",
                "`a-name-of-20-let` moves nothing: its surface `B` has no vortex elements",
                // T3573: a run file's line reaches the first one.
                "`a-name-of-20-let` can't be set in a run file: AVL 3.52 takes its line for \
                 that of the first control `a-name-of-20-let`; another name avoids it",
                "`a-name-of-20-let` can't be set in a run file: AVL 3.52 takes its line for \
                 that of the first control `a-name-of-20-let`; another name avoids it",
            ],
            Some(serde_json::json!(["a-name-of-20-let", "a-name-of-20-let"])),
        ),
    ];
    for (file, surfaces, notes, names) in cases {
        write(file, &format!("{HEAD}{}", surfaces.concat()));
        let notes = notes.iter().map(|s| (*s).to_string()).collect();
        assert_eq!(idle(file), (notes, names), "{file}");
    }

    // The elevator holds a moment, a force, or another variable does.
    let run = |alpha: &str, elevator: &str| {
        let text = std::fs::read_to_string(dir.join("wing.run")).unwrap();
        let text: Vec<String> = text
            .lines()
            .map(|l| match l.split_whitespace().next() {
                Some("alpha") => format!(" alpha -> {alpha}"),
                Some("elevator") => format!(" elevator -> {elevator}"),
                _ => l.to_string(),
            })
            .collect();
        write("wing.run", &(text.join("\n") + "\n"));
    };
    for (alpha, elevator, held) in [
        ("CL = 0.3", "Cm pitchmom = 0", Some("Cm pitchmom")),
        ("alpha = 1", "Cl roll mom = 0", Some("Cl roll mom")),
        ("alpha = 1", "CL = 0.3", Some("CL")),
        ("Cm pitchmom = 0", "elevator = 2", None),
    ] {
        run(alpha, elevator);
        for command in ["solve", "trim", "derivs", "loads", "modes"] {
            let out = volar(&dir, &[command, "wing.avl"]);
            let err = text(&out.stderr);
            let reason = held.map(|h| format!(" ({IDLE}, so it can't hold {h})\n"));
            let last = err.lines().last().unwrap_or_default().to_string() + "\n";
            match reason {
                Some(r) => {
                    assert_eq!(out.status.code(), Some(1), "{command} {elevator}: {err}");
                    let start = format!("volar {command}: run case 1 of wing.run: ");
                    assert!(last.starts_with(&start), "{command} {elevator}: {err}");
                    assert!(last.ends_with(&r), "{command} {elevator}: {err}");
                }
                None => assert!(!err.contains("can't hold"), "{command}: {err}"),
            }
        }
    }

    // T3221: every other way to trim a run case.
    write(
        "p.toml",
        "[sweep]\nmodel = \"wing.avl\"\n[[parameter]]\npath = \"CL\"\nvalues = [0.1, 0.2]\n\
         [output]\ncolumns = [\"CL\"]\n",
    );
    write(
        "wing.csv",
        "re,mach,alpha,cl,cd,cm\n1e6,0,-10,-1,0.02,0\n1e6,0,0,0,0.01,0\n1e6,0,10,1,0.02,0\n",
    );
    write("wing.polars", "Wing, 1, wing.csv\nWing, 2, wing.csv\n");
    let ways: [&[&str]; 9] = [
        &["run", "wing.run"],
        &["grid", "wing.avl", "--vary", "alpha=0:2:2"],
        &[
            "response",
            "wing.avl",
            "--step",
            "1",
            "--control",
            "elevator",
        ],
        &["bode", "wing.avl", "--control", "elevator"],
        &["locus", "wing.avl", "--speed", "18:22:2"],
        &["shear", "wing.avl"],
        &["trim", "wing.avl", "--polars", "wing.polars"],
        &["modes", "wing.avl", "--polars", "wing.polars"],
        &["modes", "wing.avl", "--case", "1", "--animate", "frames"],
    ];
    let reason = format!(" ({IDLE}, so it can't hold Cm pitchmom)");
    for (elevator, held) in [("Cm pitchmom = 0", true), ("elevator = 2", false)] {
        run("CL = 0.3", elevator);
        for args in ways {
            let out = volar(&dir, args);
            let err = text(&out.stderr);
            let want = if held { Some(1) } else { Some(0) };
            assert_eq!(out.status.code(), want, "{args:?}: {err}");
            let said = err.matches("can't hold").count();
            assert_eq!(said, usize::from(held), "{args:?}: {err}");
            if held {
                let line = err.lines().find(|l| l.contains("can't hold"));
                let line = line.unwrap();
                assert!(line.starts_with(&format!("volar {}: ", args[0])), "{line}");
                assert!(line.contains("run case 1 of wing.run: "), "{line}");
                assert!(line.ends_with(&reason), "{line}");
            }
        }
        // A sweep's row says it in its `error` cell, once.
        let out = volar(&dir, &["sweep", "p.toml"]);
        let table = text(&out.stdout);
        let rows: Vec<&str> = table.lines().skip(1).collect();
        assert_eq!(rows.len(), 2, "{table}");
        for row in rows {
            assert_eq!(row.ends_with(&reason), held, "{row}");
            assert_eq!(
                row.matches("can't hold").count(),
                usize::from(held),
                "{row}"
            );
        }
    }

    // T3222: a command told to move it says why its answer doesn't change.
    write(
        "e.toml",
        "[sweep]\nmodel = \"wing.avl\"\n[[parameter]]\npath = \"elevator\"\nvalues = [0, 2]\n",
    );
    let moved: [&[&str]; 13] = [
        &[
            "response",
            "wing.avl",
            "--step",
            "1",
            "--control",
            "elevator",
        ],
        &["bode", "wing.avl", "--control", "elevator"],
        &[
            "locus",
            "wing.avl",
            "--control",
            "elevator",
            "--loop",
            "q=0:1:3",
        ],
        &["solve", "wing.avl", "--control", "elevator=2"],
        &["trim", "wing.avl", "--control", "elevator=2"],
        &["derivs", "wing.avl", "--control", "elevator=2"],
        &["loads", "wing.avl", "--control", "elevator=2"],
        &["hinge", "wing.avl"],
        &["grid", "wing.avl", "--vary", "elevator=0:2:2"],
        &["run", "wing.run"],
        &["polars", "wing.avl", "--alpha", "0"],
        &[
            "stall",
            "wing.avl",
            "--polars",
            "wing.polars",
            "--alpha",
            "1",
            "--control",
            "elevator=2",
        ],
        &["sweep", "e.toml"],
    ];
    for args in moved {
        let out = volar(&dir, args);
        let err = text(&out.stderr);
        // No loop can be closed with it.
        let code = i32::from(args[0] == "locus");
        assert_eq!(out.status.code(), Some(code), "{args:?}: {err}");
        let note = format!("wing.avl: note: {IDLE}");
        assert_eq!(
            err.lines().filter(|l| *l == note).count(),
            1,
            "{args:?}: {err}"
        );
    }
    // With vortices on the tail there is none, and the answer changes.
    let full = std::fs::read_to_string(dir.join("wing.avl")).unwrap();
    let full = full.replace("\n0 1.0 ", "\n2 1.0 ");
    write("wing.avl", &full);
    for args in moved {
        let out = volar(&dir, args);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
        assert!(!err.contains("moves nothing"), "{args:?}: {err}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
