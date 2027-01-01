//! T3553: docs/run-files.md, the page that the messages about a missing run
//! file, mass or constraint name: its run file and its mass file give the
//! modes it says, its keystrokes write the same run case from the mass file,
//! the commands in its first table are those that need a run file, and each
//! message in its last one is what the program prints.

use std::path::{Path, PathBuf};
use volar_testdata::doc_blocks;

const PAGE: &str = "docs/run-files.md";
const ADDRESS: &str = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md";

/// A folder with the plane sample and its mass file, without a run file.
fn plane(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-run-files-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for name in ["plane.avl", "plane.mass"] {
        std::fs::copy(volar_testdata::runs_dir().join(name), d.join(name)).unwrap();
    }
    d
}

/// Exit code, standard output and stderr of `volar ARGS` in `dir`.
fn volar(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = assert_cmd::Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// Each mode's name, real and imaginary part from `volar modes --json`.
fn modes(dir: &Path, args: &[&str]) -> Vec<(String, f64, f64)> {
    let (code, out, err) = volar(dir, &[&["modes", "plane.avl", "--json"], args].concat());
    assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let modes = v["cases"][0]["modes"].as_array().unwrap();
    modes
        .iter()
        .map(|m| {
            (
                m["name"].as_str().unwrap().to_string(),
                m["re"].as_f64().unwrap(),
                m["im"].as_f64().unwrap(),
            )
        })
        .collect()
}

/// The largest difference of two lists of the same modes, over the largest
/// eigenvalue.
fn apart(a: &[(String, f64, f64)], b: &[(String, f64, f64)]) -> f64 {
    assert_eq!(a.len(), b.len());
    let top = a.iter().map(|m| m.1.hypot(m.2)).fold(0.0, f64::max);
    a.iter()
        .zip(b)
        .map(|(x, y)| {
            assert_eq!(x.0, y.0);
            (x.1 - y.1).hypot(x.2 - y.2) / top
        })
        .fold(0.0, f64::max)
}

#[test]
fn the_files_of_the_page_give_the_same_modes() {
    let blocks = doc_blocks(PAGE, "text");
    let [run, keys, mass, _, _, _, _, _] = &blocks[..] else {
        panic!("a run file, keystrokes, a mass file and four times what `volar check` says")
    };
    let d = plane("same");
    std::fs::write(d.join("hand.run"), run).unwrap();
    std::fs::write(d.join("run.keys"), keys).unwrap();
    std::fs::write(d.join("hand.mass"), mass).unwrap();
    let hand = modes(&d, &["--run=hand.run"]);
    let mut names: Vec<&str> = hand.iter().map(|m| m.0.as_str()).collect();
    names.dedup();
    assert_eq!(
        names,
        ["roll", "short_period", "dutch_roll", "phugoid", "spiral"]
    );
    // The page's mass file is the sample's.
    let own_mass = modes(&d, &["--run=hand.run", "--mass=hand.mass"]);
    assert_eq!(own_mass, hand);
    // The page's own commands, in their order: the second reads the file
    // that the first writes.
    let console = doc_blocks(PAGE, "console").concat();
    let commands: Vec<&str> = console.lines().map(|l| &l["$ volar ".len()..]).collect();
    assert_eq!(commands.len(), 2, "{commands:?}");
    for c in commands {
        let words: Vec<&str> = c.split_whitespace().collect();
        let (code, _, err) = volar(&d, &words);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{c}");
    }
    let saved = std::fs::read_to_string(d.join("plane.run")).unwrap();
    assert!(saved.contains("Run case  1:  cruise"), "{saved}");
    // Its speed is that of level flight, which the run file by hand rounds:
    // 23.901 instead of 23.9.
    let keyed = modes(&d, &[]);
    let gap = apart(&hand, &keyed);
    assert!(gap > 1e-6 && gap < 1e-4, "{gap}");
    // Without the mass file the air's apparent inertia is missing.
    std::fs::remove_file(d.join("plane.mass")).unwrap();
    let (code, out, err) = volar(&d, &["modes", "plane.avl", "--json"]);
    assert_eq!(code, Some(0));
    assert!(err.contains("no .mass file was read"), "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let roll = v["cases"][0]["modes"][0]["re"].as_f64().unwrap();
    assert!((roll / hand[0].1 - 1.24).abs() < 0.01, "{roll}");
    std::fs::remove_dir_all(&d).unwrap();
}

/// The rows of the page's table under the header `head`.
fn table(head: &str) -> Vec<(String, String)> {
    let page = volar_testdata::doc_text(PAGE);
    let at = page.find(head).expect("the table");
    page[at..]
        .lines()
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|l| {
            let mut cells = l.trim_matches('|').split(" | ");
            let first = cells.next().unwrap().trim().to_string();
            (first, cells.next().unwrap().trim().to_string())
        })
        .collect()
}

#[test]
fn the_commands_that_need_a_run_file() {
    let d = plane("need");
    std::fs::write(
        d.join("p.csv"),
        "re,mach,alpha,cl,cd,cm\n1e6,0,-4,-0.4,0.01,0\n1e6,0,8,0.8,0.02,0\n",
    )
    .unwrap();
    std::fs::write(d.join("p.polars"), "WING, 1, p.csv\nWING, 2, p.csv\n").unwrap();
    let named: Vec<String> = table("| Command | What it takes")
        .iter()
        .flat_map(|(names, _)| {
            names
                .split(", ")
                .map(|n| n.trim_matches('`').replace("volar ", ""))
                .collect::<Vec<_>>()
        })
        .collect();
    let more: [(&str, &[&str]); 6] = [
        ("modes", &[]),
        ("response", &["--control=elevator", "--step=1"]),
        ("bode", &["--control=elevator"]),
        ("locus", &["--speed=20:30:3"]),
        ("polars", &["--alpha=0", "--polars=p.polars"]),
        ("stall", &["--alpha=0", "--polars=p.polars"]),
    ];
    assert_eq!(named, more.map(|m| m.0));
    for (command, args) in more {
        let all = [&[command, "plane.avl"], args].concat();
        let (code, out, err) = volar(&d, &all);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{command}: {err}");
        let lead = format!("volar {command}: plane.run: can't be read; ");
        let end = format!("; how to write one: {ADDRESS}\n");
        assert!(err.starts_with(&lead) && err.ends_with(&end), "{err}");
    }
    // The three that the page says work without one.
    for command in ["solve", "trim", "derivs"] {
        let (code, _, err) = volar(&d, &[command, "plane.avl"]);
        assert_eq!(code, Some(0), "{command}: {err}");
        assert!(!err.contains(ADDRESS), "{command}: {err}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn each_message_of_the_page_is_printed() {
    let d = plane("messages");
    let run = &doc_blocks(PAGE, "text")[0];
    let without = |names: &[&str]| -> String {
        run.lines()
            .filter(|l| !names.iter().any(|n| l.trim_start().starts_with(n)))
            .map(|l| format!("{l}\n"))
            .collect()
    };
    let twice = run.replace("rudder   ->  Cn yaw  mom", "rudder   ->  Cl roll mom");
    assert_ne!(&twice, run);
    let cases = [
        None,
        Some(String::from("\n")),
        Some(without(&["pb/2V"])),
        Some(twice.clone()),
        Some(without(&["pb/2V", "qc/2V"])),
        Some(without(&["mass"])),
        Some(without(&["density"])),
        Some(without(&["velocity"])),
    ];
    let rows = table("| Message | What to do |");
    assert_eq!(rows.len(), cases.len());
    for ((message, _), text) in rows.iter().zip(cases) {
        let file = d.join("plane.run");
        match text {
            Some(t) => std::fs::write(&file, t).unwrap(),
            None => assert!(!file.exists()),
        }
        let (code, _, err) = volar(&d, &["modes", "plane.avl"]);
        // The other of the two is `a_run_case_without_density_or_gravity`'s.
        let (said, solved) = match message.split_once("` or `") {
            Some((density, _)) => (density, true),
            None => (message.as_str(), false),
        };
        assert_eq!(code, Some(i32::from(!solved)), "{message}: {err}");
        assert!(err.contains(said.trim_matches('`')), "{message}: {err}");
        assert_eq!(err.matches(ADDRESS).count(), 1, "{message}: {err}");
    }
    // T3566: what `volar check` says of the first, as the page has it.
    std::fs::write(d.join("plane.run"), without(&["pb/2V"])).unwrap();
    let (code, out, _) = volar(&d, &["check", "plane.avl"]);
    assert_eq!(code, Some(0));
    let warned: String = out
        .split_inclusive('\n')
        .filter(|l| l.contains(".run:") && l.contains(": warning: "))
        .collect();
    assert_eq!(warned, doc_blocks(PAGE, "text")[3]);
    // T3842: and of the one without its density.
    std::fs::write(d.join("plane.run"), without(&["density"])).unwrap();
    let (code, out, _) = volar(&d, &["check", "plane.avl"]);
    assert_eq!(code, Some(0));
    let notes: String = out
        .split_inclusive('\n')
        .filter(|l| l.starts_with("plane.run:") && l.contains(": note: "))
        .collect();
    assert_eq!(notes, doc_blocks(PAGE, "text")[4]);
    // T3855: and of AVL's own sample whose mass file is newer.
    let (_, out, _) = volar(&volar_testdata::runs_dir(), &["check", "supra.avl"]);
    assert!(out.ends_with(&format!(", 0 warnings\n{}", doc_blocks(PAGE, "text")[6])));
    // Two variables that hold the same thing are the other ill-posed case.
    std::fs::write(d.join("plane.run"), twice).unwrap();
    let (code, out, err) = volar(&d, &["modes", "plane.avl", "--json"]);
    assert_eq!(code, Some(1));
    let want = format!(
        "skipped ill-posed run case 1 of plane.run: `aileron` and `rudder` both hold \
         `Cl roll mom`; see {ADDRESS}"
    );
    assert_eq!(err, "");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["skipped"][0]["message"], want.as_str());
    std::fs::remove_dir_all(&d).unwrap();
}

/// T3565: without the density or gravity AVL has modes without a word, but not
/// those of flight; each command that builds them says so.
#[test]
fn a_run_case_without_density_or_gravity() {
    let d = plane("zero");
    let run = &doc_blocks(PAGE, "text")[0];
    let commands: [&[&str]; 4] = [
        &["modes", "plane.avl"],
        &["response", "plane.avl", "--control=elevator", "--step=1"],
        &["bode", "plane.avl", "--control=elevator"],
        &["locus", "plane.avl", "--speed=20:30:3"],
    ];
    for (name, more, what) in [
        ("density", "density", "density is"),
        ("grav.acc.", "grav.acc.", "gravity is"),
        ("density", "grav.acc.", "density and its gravity are"),
    ] {
        let text: String = run
            .lines()
            .filter(|l| ![name, more].iter().any(|n| l.trim_start().starts_with(n)))
            .map(|l| format!("{l}\n"))
            .collect();
        std::fs::write(d.join("plane.run"), text).unwrap();
        let left = modes(&d, &["-q"]);
        let swings = left.iter().any(|m| m.0 == "phugoid" && m.2 != 0.0);
        assert!(!swings, "{name}: {left:?}");
        for args in commands {
            let (code, out, err) = volar(&d, args);
            let note = format!(
                "volar {}: run case 1 of plane.run: its {what} zero, so this is not how the \
                 airplane flies; see {ADDRESS}\n",
                args[0]
            );
            assert_eq!((code, err), (Some(0), note), "{args:?}");
            // T3568: which of them, in the JSON.
            let (_, json, _) = volar(&d, &[args, &["--json", "-q"]].concat());
            let v: serde_json::Value = serde_json::from_str(&json).unwrap();
            let zero = v.get("zero").unwrap_or(&v["cases"][0]["zero"]);
            let mut want: Vec<&str> = Vec::new();
            want.extend(what.contains("density").then_some("density"));
            want.extend(what.contains("gravity").then_some("gravity"));
            assert_eq!(*zero, serde_json::json!(want), "{args:?}");
            let quiet = volar(&d, &[args, &["-q"]].concat());
            assert_eq!(quiet, (Some(0), out, String::new()), "{args:?}");
        }
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// T3936: each command that builds a run case's modes says when no solid body
/// has its inertias, in the words of `volar check` and the page, once for the
/// case and not with `-q`; also for another one in the same file.
#[test]
fn a_run_case_with_the_inertias_of_no_body() {
    let d = plane("odd");
    let fine = &doc_blocks(PAGE, "text")[0];
    let blocks = doc_blocks(PAGE, "text");
    let want = (blocks.iter())
        .find(|b| b.contains("no body"))
        .expect("the note");
    let odd = fine
        .replace(" Ixx       = 1.35", " Ixx       = 0.45")
        .replace(" Iyy       = 0.7509", " Iyy       = 2.095")
        .replace(" Izz       = 2.095", " Izz       = 0.75");
    std::fs::write(d.join("plane.run"), &odd).unwrap();
    let (_, out, _) = volar(&d, &["check", "plane.avl"]);
    let notes: String = (out.split_inclusive('\n'))
        // Not T3855's: these are not the mass file's.
        .filter(|l| l.starts_with("plane.run:") && !l.contains("plane.mass's"))
        .filter(|l| l.contains(": note: "))
        .collect();
    assert_eq!(&notes, want);
    let note = want
        .strip_prefix("plane.run:1: note: run case 1: ")
        .unwrap();
    let commands: [&[&str]; 5] = [
        &["modes", "plane.avl"],
        &["response", "plane.avl", "--control=elevator", "--step=1"],
        &["bode", "plane.avl", "--control=elevator"],
        &["locus", "plane.avl", "--speed=20:30:3"],
        &["locus", "plane.avl", "--mass=0.1:0.3:3"],
    ];
    for args in commands {
        std::fs::write(d.join("plane.run"), &odd).unwrap();
        let (code, out, err) = volar(&d, args);
        let said = format!("volar {}: run case 1 of plane.run: {note}", args[0]);
        assert_eq!((code, err), (Some(0), said), "{args:?}");
        let quiet = volar(&d, &[args, &["-q"]].concat());
        assert_eq!(quiet, (Some(0), out, String::new()), "{args:?}");
        // T3937: the same in the JSON, and no key with a body's inertias.
        let key = || -> serde_json::Value {
            let (_, json, _) = volar(&d, &[args, &["--json", "-q"]].concat());
            let v: serde_json::Value = serde_json::from_str(&json).unwrap();
            let of_case = v.get("odd_inertia").or(v["cases"][0].get("odd_inertia"));
            of_case.cloned().unwrap_or_default()
        };
        assert_eq!(key(), note.trim_end(), "{args:?}");
        std::fs::write(d.join("plane.run"), fine).unwrap();
        assert_eq!(key(), serde_json::Value::Null, "{args:?}");
        let (code, _, err) = volar(&d, args);
        assert_eq!((code, err), (Some(0), String::new()), "{args:?}");
    }
    // Two cases, the second with the inertias of no body: its name only.
    let second = odd.replace("Run case  1", "Run case  2");
    std::fs::write(d.join("plane.run"), format!("{fine}\n{second}")).unwrap();
    let (code, _, err) = volar(&d, &["modes", "plane.avl"]);
    let said = format!("volar modes: run case 2 of plane.run: {note}");
    assert_eq!((code, err), (Some(0), said));
    std::fs::remove_dir_all(&d).unwrap();
}

/// T3568: the extension's two copies of the note have the program's words.
#[test]
fn the_extensions_note_has_the_same_words() {
    let extension = volar_testdata::workspace_root().join("editors/vscode");
    for file in ["src/panels/results-tables.ts", "media/numbers.js"] {
        let text = std::fs::read_to_string(extension.join(file)).unwrap();
        let words = "zero, so this is not how the airplane flies; see ${RUN_PAGE}`";
        assert_eq!(text.matches(words).count(), 1, "{file}");
        let page = format!("const RUN_PAGE = \"{ADDRESS}\";");
        assert_eq!(text.matches(&page).count(), 1, "{file}");
    }
}

/// T3570: two variables that hold the same thing, by their names, in each
/// command that trims, before it tries: the matrix is singular but for
/// round-off, so that some of these cases had a solution that means nothing
/// (test.avl's elevator and rudder at the same rolling moment).
#[test]
fn two_variables_that_hold_the_same_thing_are_named() {
    let d = plane("twice");
    let runs = volar_testdata::runs_dir();
    for name in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs.join(name), d.join(name)).unwrap();
    }
    let polars = volar_testdata::workspace_root().join("tests/data/polars");
    for name in ["test.polars", "root.csv", "tip.csv"] {
        std::fs::copy(polars.join(name), d.join(name)).unwrap();
    }
    // `a` and `b` hold `what` in each case of the run file at `from`.
    let write = |from: &Path, to: &str, (a, b): (&str, &str), what: &str| {
        let text = std::fs::read_to_string(from).unwrap().replace("\r\n", "\n");
        let mut changed = 0;
        let lines = text.lines().map(|l| {
            let name = l.split("->").next().unwrap().trim();
            if l.contains("->") && (name == a || name == b) {
                changed += 1;
                format!(" {name:<12} ->  {what:<11} =   0.00000\n")
            } else {
                format!("{l}\n")
            }
        });
        std::fs::write(d.join(to), lines.collect::<String>()).unwrap();
        assert_eq!(changed, 2, "{a}, {b}");
    };
    std::fs::write(d.join("own.run"), &doc_blocks(PAGE, "text")[0]).unwrap();
    let own = d.join("own.run");
    let polar_run = polars.join("test.run");
    let said = |a: &str, b: &str, what: &str| format!("`{a}` and `{b}` both hold `{what}`");

    write(&own, "plane.run", ("aileron", "rudder"), "Cl roll mom");
    let why = said("aileron", "rudder", "Cl roll mom");
    for args in [
        &["solve", "plane.avl"][..],
        &["trim", "plane.avl"],
        &["derivs", "plane.avl"],
        &["hinge", "plane.avl"],
        &["shear", "plane.avl"],
        &["loads", "plane.avl"],
        &["pressures", "plane.avl"],
        &["survey", "plane.avl", "--line", "1,0,0:2,0,0:3"],
        &["grid", "plane.avl", "--vary", "beta=1:2:2"],
        &["modes", "plane.avl", "--animate", "frames"],
    ] {
        let (code, out, err) = volar(&d, args);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{args:?}");
        let command = args[0];
        let want = format!("volar {command}: run case 1 of plane.run: {why}; see {ADDRESS}\n");
        assert_eq!(err, want, "{args:?}");
    }
    let (_, _, err) = volar(&d, &["modes", "plane.avl"]);
    let skipped = "volar modes: skipped ill-posed run case 1 of plane.run: ";
    assert_eq!(err, format!("{skipped}{why}; see {ADDRESS}\n"));

    // An option that sets one of the two leaves nothing held twice.
    let (code, _, err) = volar(&d, &["solve", "plane.avl", "--control", "rudder=0"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));

    write(
        &polar_run,
        "test.run",
        ("elevator", "rudder"),
        "Cl roll mom",
    );
    let why = said("elevator", "rudder", "Cl roll mom");
    for args in [
        &["solve", "test.avl"][..],
        &["trim", "test.avl", "--polars", "test.polars"],
        &["solve", "test.avl", "--polars", "test.polars", "--decamber"],
        &["polars", "test.avl", "--alpha", "1,2"],
        &["stall", "test.avl", "--alpha", "1:3:3"],
    ] {
        let (code, out, err) = volar(&d, args);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{args:?}");
        let command = args[0];
        let want = format!("volar {command}: run case 1 of test.run: {why}; see {ADDRESS}\n");
        assert_eq!(err, want, "{args:?}");
    }
    // A sweep's rows, each for itself.
    std::fs::write(
        d.join("s.sweep.toml"),
        "[sweep]\nmodel = \"test.avl\"\n\n[[parameter]]\npath = \"beta\"\nvalues = [0.0, 1.0]\n\n\
         [output]\ncolumns = [\"CL\"]\n",
    )
    .unwrap();
    let (_, out, _) = volar(&d, &["sweep", "s.sweep.toml"]);
    assert_eq!(
        out.lines().filter(|l| l.ends_with(&why)).count(),
        2,
        "{out}"
    );

    // Every pair at every moment of every kind is refused.
    let names = [
        "alpha", "beta", "pb/2V", "qc/2V", "rb/2V", "aileron", "elevator", "rudder",
    ];
    for (k, a) in names.iter().enumerate() {
        for b in &names[k + 1..] {
            for what in ["CL", "CY", "Cl roll mom", "Cm pitchmom", "Cn yaw  mom"] {
                write(&own, "plane.run", (a, b), what);
                let (code, _, err) = volar(&d, &["solve", "plane.avl"]);
                assert_eq!(code, Some(1), "{a}, {b}, {what}");
                assert!(err.contains(" both hold `") && err.ends_with(&format!("{ADDRESS}\n")));
            }
        }
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// T3564: a variable without a constraint, by its name in the run file and
/// with the line to add, in each command that trims; `volar modes` skips a
/// case that lacks two as ill-posed and names both.
#[test]
fn a_variable_without_a_line_is_named() {
    let d = plane("named");
    let run = &doc_blocks(PAGE, "text")[0];
    let without = |names: &[&str]| {
        let kept = run
            .lines()
            .filter(|l| !names.iter().any(|n| l.trim_start().starts_with(n)));
        let text: String = kept.map(|l| format!("{l}\n")).collect();
        std::fs::write(d.join("plane.run"), text).unwrap();
    };
    let variables = [
        ("alpha", "alpha"),
        ("beta", "beta"),
        ("pb/2V", "pb/2V"),
        ("qc/2V", "qc/2V"),
        ("rb/2V", "rb/2V"),
        ("aileron", "control 1"),
        ("elevator", "control 2"),
        ("rudder", "control 3"),
    ];
    for (name, said) in variables {
        without(&[name]);
        for command in ["solve", "trim", "derivs", "modes"] {
            let (code, _, err) = volar(&d, &[command, "plane.avl"]);
            assert_eq!(code, Some(1), "{command}, {name}");
            let want = format!(
                "volar {command}: run case 1 of plane.run: ? {said} has no constraint \
                 (add `{name} -> {name} = 0` to the run case); see {ADDRESS}\n"
            );
            assert_eq!(err, want);
        }
    }
    without(&["qc/2V", "rudder"]);
    let two = "add `qc/2V -> qc/2V = 0`, `rudder -> rudder = 0` to the run case";
    let (_, _, err) = volar(&d, &["modes", "plane.avl"]);
    let skipped = "volar modes: skipped ill-posed run case 1 of plane.run: ";
    assert_eq!(err, format!("{skipped}{two}; see {ADDRESS}\n"));
    let (_, _, err) = volar(&d, &["trim", "plane.avl"]);
    let trim = "volar trim: run case 1 of plane.run: ? qc/2V has no constraint";
    assert_eq!(err, format!("{trim} ({two}); see {ADDRESS}\n"));
    std::fs::remove_dir_all(&d).unwrap();
}
