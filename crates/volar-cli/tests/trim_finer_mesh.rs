//! T3212: `volar trim --trim-convergence`, how far a trim's own angles, rates
//! and deflections are from those on an endlessly fine mesh: the case trimmed
//! to the same targets on the mesh with twice the vortices.

use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::{Value, json};
use volar_testdata::{exact_match_tol, runs_dir, test_id, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .arg("trim")
        .args(args)
        .arg("-q")
        .output()
        .unwrap()
}

/// The output of a run that succeeds with nothing on stderr.
fn text(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success() && err.is_empty(), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

/// The cases of `--json`.
fn cases(dir: &Path, args: &[&str]) -> Vec<Value> {
    let all = [args, &["--json"]].concat();
    let mut v: Value = serde_json::from_str(&text(dir, &all)).unwrap();
    serde_json::from_value(v["cases"].take()).unwrap()
}

/// `text`, an `.avl` file, with every count of vortices and nodes doubled: the
/// first and third number after a surface's name, the first after a body's,
/// and the sixth after `SECTION`.
fn doubled_by_hand(text: &str) -> String {
    let twice = |line: &str, at: &[usize]| -> String {
        let of = |(k, n): (usize, &str)| match at.contains(&k) {
            true => format!("{}", 2.0 * n.parse::<f64>().unwrap()),
            false => n.to_string(),
        };
        let line = line.split(['!', '#']).next().unwrap();
        let all: Vec<String> = line.split_whitespace().enumerate().map(of).collect();
        all.join(" ")
    };
    let mut out = Vec::new();
    // Lines with something on them until the numbers, and which to double.
    let mut wait: Option<(usize, &[usize])> = None;
    for line in text.lines() {
        let bare = line.trim_start();
        if bare.is_empty() || bare.starts_with(['#', '!']) {
            out.push(line.to_string());
            continue;
        }
        let word: String = bare.chars().take(4).collect::<String>().to_uppercase();
        out.push(match wait.take() {
            Some((1, at)) => twice(line, at),
            Some((n, at)) => {
                wait = Some((n - 1, at));
                line.to_string()
            }
            None => {
                wait = match &*word {
                    "SURF" => Some((2, &[0, 2])),
                    "BODY" => Some((2, &[0])),
                    "SECT" => Some((1, &[5])),
                    _ => None,
                };
                line.to_string()
            }
        });
    }
    out.join("\n") + "\n"
}

/// A folder of its own with `name`.avl, .run and the airfoils, and `twice.avl`
/// with `twice.run`, its counts doubled by hand.
fn folder(tag: &str, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-trim-finer-{tag}-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        let file = e.file_name().into_string().unwrap();
        if file.starts_with(&format!("{name}.")) || file.ends_with(".dat") {
            std::fs::copy(e.path(), dir.join(file)).unwrap();
        }
    }
    for (to, from) in [
        ("twice.avl", "avl"),
        ("twice.run", "run"),
        ("twice.mass", "mass"),
    ] {
        let from = dir.join(format!("{name}.{from}"));
        if to == "twice.avl" {
            let text = std::fs::read_to_string(&from)
                .unwrap()
                .replace("\r\n", "\n");
            std::fs::write(dir.join(to), doubled_by_hand(&text)).unwrap();
        } else if from.is_file() {
            std::fs::copy(from, dir.join(to)).unwrap();
        }
    }
    dir
}

/// `case`'s value of a name of `trim_convergence`.
fn value(case: &Value, name: &str) -> f64 {
    let state = ["alpha", "beta", "p'b/2V", "qc/2V", "r'b/2V"];
    let of = |v: &Value| v.as_f64().unwrap();
    match name {
        "CL" | "CDind" => of(&case["totals"][name]),
        _ if state.contains(&name) => of(&case["state"][name]),
        _ => {
            let all = case["controls"].as_array().unwrap();
            of(&all.iter().find(|c| c["name"] == name).unwrap()["deflection"])
        }
    }
}

/// Checks `got`'s `trim_convergence` against the trims `one` on the file's mesh
/// and `two` on the finer one, and takes it out; the names that move.
fn checked(got: &mut Value, one: &Value, two: &Value, what: &str) -> Vec<String> {
    let of = got.as_object_mut().unwrap().remove("trim_convergence");
    let of = of.unwrap();
    assert_eq!(got, one, "{what}: the trim is as without it");
    let moved = of["moved"].as_array().unwrap().iter();
    let moved = moved.map(|m| (m["name"].as_str().unwrap(), m));
    let mut names = Vec::new();
    for (name, m) in moved.chain([("CL", &of["CL"]), ("CDind", &of["CDind"])]) {
        let f = |k: &str| m[k].as_f64().unwrap();
        assert_eq!(f("mesh"), value(one, name), "{what} {name}");
        let want = value(two, name);
        match exact_match_tol() {
            None => assert_eq!(f("twice"), want, "{what} {name}"),
            Some(tol) => {
                let peak = want.abs().max(1.0);
                assert!((f("twice") - want).abs() <= tol * peak, "{what} {name}");
            }
        }
        assert_eq!(f("extrapolated"), f("twice") + (f("twice") - f("mesh")));
        assert_eq!(f("error"), f("mesh") - f("extrapolated"));
        names.push(name.to_string());
    }
    names.truncate(names.len() - 2);
    names
}

/// Each number is that of `volar trim` of the file with its counts doubled by
/// hand, bit for bit, trimmed to a lift, to no moment, to a speed and with a
/// Mach number; bodies, sections with their own counts and designs included.
#[test]
fn twice_is_the_trim_of_the_doubled_file() {
    let all = ["alpha", "aileron", "elevator", "rudder"];
    let moment = ["--cl=0.4", "--cm-zero=elevator"];
    let rows: [(&str, &[&str], &[&str]); 9] = [
        ("plane", &moment, &all),
        ("vanilla", &moment, &all),
        ("vanilla", &["--case=1-5"], &all),
        ("plane", &["--alpha=3"], &all[1..]),
        ("plane", &["--velocity=30", "--mach=0.3"], &all),
        ("vanilla", &["--cl=0.4", "--trailing-legs"], &all),
        (
            "bd",
            &["--case=1,3"],
            &["alpha", "beta", "elevator", "rudder"],
        ),
        ("supra", &["--design=twist=1.5"], &all[1..]),
        // Nothing is trimmed: the state is held.
        ("testdes", &["--alpha=4"], &[]),
    ];
    for (k, (name, args, moves)) in rows.into_iter().enumerate() {
        let dir = folder(&format!("same{k}"), name);
        let model = format!("{name}.avl");
        let one = cases(&dir, &[&[&*model], args].concat());
        let two = cases(&dir, &[&["twice.avl"], args].concat());
        let got = cases(&dir, &[&[&*model], args, &["--trim-convergence"]].concat());
        assert_eq!((one.len(), two.len()), (got.len(), got.len()));
        for (mut got, (one, two)) in got.into_iter().zip(one.iter().zip(&two)) {
            let what = format!("{name} {args:?} case {}", one["case"]);
            assert_eq!(checked(&mut got, one, two, &what), moves, "{what}");
            // The finer mesh is another one.
            assert!(value(one, "CDind") != value(two, "CDind"), "{what}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// With `--polars` the finer mesh is trimmed with them too: each of its strips
/// has its own sweep and wave drag.
#[test]
fn with_polars_too() {
    let dir = folder("polars", "test");
    let data = workspace_root().join("tests/data/polars");
    for e in std::fs::read_dir(&data).unwrap() {
        let e = e.unwrap();
        let file = e.file_name().into_string().unwrap();
        if file.ends_with(".csv") {
            std::fs::copy(e.path(), dir.join(file)).unwrap();
        }
    }
    for to in ["test.run", "twice.run"] {
        std::fs::copy(data.join("test.run"), dir.join(to)).unwrap();
    }
    let plain = std::fs::read_to_string(data.join("test.polars")).unwrap();
    std::fs::write(dir.join("plain.polars"), &plain).unwrap();
    std::fs::write(dir.join("swept.polars"), format!("{plain}\nswept\n")).unwrap();
    let mut drags = Vec::new();
    for args in [
        &["--polars=plain.polars"][..],
        &["--polars=swept.polars"],
        &["--polars=plain.polars", "--wave-drag=0.75", "--mach=0.7"],
    ] {
        let args = [args, &["--cl=0.4", "--cm-zero=elevator"]].concat();
        // The case and the warnings on stderr, such as strips past their
        // polar's lowest Reynolds number.
        let run = |more: &[&str]| -> (Value, String) {
            let out = volar(&dir, &[more, &args, &["--json"]].concat());
            let err = String::from_utf8(out.stderr).unwrap();
            assert!(out.status.success(), "{args:?}: {err}");
            let mut v: Value = serde_json::from_slice(&out.stdout).unwrap();
            (v["cases"][0].take(), err)
        };
        let ((one, said), (two, _)) = (run(&["test.avl"]), run(&["twice.avl"]));
        let (mut got, again) = run(&["test.avl", "--trim-convergence"]);
        assert_eq!(again, said, "the finer mesh gives no warnings of its own");
        let names = checked(&mut got, &one, &two, &format!("{args:?}"));
        assert_eq!(names, ["alpha", "elevator"]);
        drags.push(one["totals"]["CD"].as_f64().unwrap());
    }
    drags.dedup();
    assert_eq!(drags.len(), 3, "each option changes the trim: {drags:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The block follows the case's listing and `--convergence`'s, with the JSON's
/// numbers; a zero has no sign.
#[test]
fn the_block_has_the_same_numbers() {
    let dir = runs_dir();
    let args = ["vanilla.avl", "--case=1", "--cl=0.4", "--cm-zero=elevator"];
    let plain = text(&dir, &[&args[..], &["--convergence"]].concat());
    let both = [&args[..], &["--convergence", "--trim-convergence"]].concat();
    let all = text(&dir, &both);
    let block = all.strip_prefix(&*plain).expect("the listings first");
    assert_eq!(
        block,
        " ---------------------------------------------------------------
 Trim of run case 1 on finer meshes (Richardson, first order; VOLAR's own)

               this mesh   twice the counts   extrapolated    this mesh is off by
  alpha       -0.7001035         -0.6890043     -0.6779050             -0.0221985
  aileron      0.0000000          0.0000000      0.0000000              0.0000000
  elevator     7.7081634          6.8881084      6.0680534              1.6401100
  rudder       0.0000000          0.0000000      0.0000000              0.0000000
  CLtot        0.4000000          0.4000000      0.4000000              0.0000000
  CDind        0.0046269          0.0041682      0.0037094              0.0009174
"
    );
    // And the page of recipes shows it.
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let shown = block.split_once('\n').unwrap().1;
    assert!(page.contains(&format!("```text\n{shown}```\n")));
    let of = cases(&dir, &both).remove(0)["trim_convergence"].take();
    let numbers = of["moved"].as_array().unwrap().iter();
    let numbers = numbers.chain([&of["CL"], &of["CDind"]]);
    for (line, v) in block.lines().skip(4).zip(numbers) {
        let shown: Vec<f64> = (line.split_whitespace().skip(1))
            .map(|n| n.parse().unwrap())
            .collect();
        let keys = ["mesh", "twice", "extrapolated", "error"];
        assert_eq!(shown.len(), 4, "{line}");
        for (n, k) in shown.iter().zip(keys) {
            assert!((n - v[k].as_f64().unwrap()).abs() <= 5.1e-8, "{line} {k}");
        }
    }
    // Nothing to trim.
    let still = text(&dir, &["testdes.avl", "--alpha=4", "--trim-convergence"]);
    let end = "\n  No target moves an angle, a rate or a control of this case.\n";
    assert!(still.ends_with(end), "{still}");
    assert!(!all.contains("No target moves"));
}

/// A trim that only the finer mesh fails says that it was that one, in the
/// text and among the JSON's `skipped`; so does a mesh that can't be doubled.
#[test]
fn failures_name_the_finer_mesh() {
    let dir = runs_dir();
    let args = ["bd.avl", "--case=1", "--cl=4.267"];
    assert_eq!(cases(&dir, &args).len(), 1, "this mesh trims");
    let why = "run case 1 of bd.run: --trim-convergence: with twice the vortices: \
               Trim convergence failed";
    let args = [&args[..], &["--trim-convergence"]].concat();
    let out = volar(&dir, &args);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(err, format!("volar trim: {why}\n"));
    let out = volar(&dir, &[&args[..], &["--json"]].concat());
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["cases"], json!([]));
    assert_eq!(v["skipped"], json!([{"case": 1, "message": why}]));

    let out = volar(&dir, &["d81.avl", "--trim-convergence"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar trim: run case 1 of d81.run: --trim-convergence: mesh: surface 'Fuselage': twice \
         its Nchordwise is 64, over AVL's 50\n"
    );
}
