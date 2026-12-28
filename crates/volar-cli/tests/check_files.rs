//! T3097: `volar check FILE...` with several files: each one's text as
//! alone, under a line with its name, `--json` an array of the single
//! files' objects, and the exit code the worst of theirs.

use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use volar_testdata::{runs_dir, test_id};

fn check(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_volar"))
        .current_dir(dir)
        .arg("check")
        .args(args)
        .output()
        .unwrap()
}

/// Two models and a sweep file that pass (`plane.avl`, `vanilla.avl`,
/// `ok.toml`), a model AVL refuses, one whose run file AVL stops on, a
/// sweep file that is refused, and a name of no file.
const FILES: [&str; 7] = [
    "plane.avl",
    "ok.toml",
    "stops.avl",
    "vanilla.avl",
    "refused.avl",
    "bad.toml",
    "missing.avl",
];

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-check-files-{tag}-{}", test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in [
        "plane.avl",
        "plane.run",
        "plane.mass",
        "vanilla.avl",
        "vanilla.run",
        "sd7037.dat",
    ] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    let head = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n4 1 4 1\n";
    let wing = format!("{head}SECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n");
    write("refused.avl", &wing.replace("0 1 0 1 0", "0 1 x 1 0"));
    write("stops.avl", &wing);
    write(
        "stops.run",
        "\n Run case  1:  one\n\n alpha -> alpha = 1\n\n velocity =\n",
    );
    let sweep =
        "[sweep]\nmodel = \"plane.avl\"\n[[parameter]]\npath = \"alpha\"\nvalues = [1, 2]\n";
    write("ok.toml", sweep);
    write("bad.toml", &sweep.replace("plane.avl", "gone.avl"));
    dir
}

#[test]
fn the_text_of_each_file_under_its_name() {
    let dir = folder("text");
    let alone: Vec<Output> = FILES.iter().map(|f| check(&dir, &[f])).collect();
    let codes: Vec<_> = alone.iter().map(|o| o.status.code().unwrap()).collect();
    assert_eq!(codes, [0, 0, 1, 0, 1, 1, 1]);
    for picked in [&[0, 1, 2, 3, 4, 5, 6][..], &[3, 0, 1], &[4, 0], &[0, 0]] {
        let names: Vec<&str> = picked.iter().map(|&k| FILES[k]).collect();
        let got = check(&dir, &names);
        let (mut out, mut err) = (Vec::<u8>::new(), Vec::<u8>::new());
        for (n, &k) in picked.iter().enumerate() {
            let blank = if n == 0 { "" } else { "\n" };
            out.extend(format!("{blank}==> {} <==\n", FILES[k]).into_bytes());
            out.extend(&alone[k].stdout);
            err.extend(&alone[k].stderr);
        }
        assert_eq!(
            String::from_utf8_lossy(&got.stdout),
            String::from_utf8_lossy(&out),
            "{names:?}"
        );
        assert_eq!(got.stderr, err, "{names:?}");
        let worst = picked.iter().map(|&k| codes[k]).max();
        assert_eq!(got.status.code(), worst, "{names:?}");
    }
    // The options go to each model, --solve too.
    let of = |f: &str| check(&dir, &["--limits", "--solve", f]).stdout;
    let got = check(&dir, &["plane.avl", "--limits", "--solve", "vanilla.avl"]);
    let want = [
        &b"==> plane.avl <==\n"[..],
        &of("plane.avl"),
        b"\n==> vanilla.avl <==\n",
        &of("vanilla.avl"),
    ]
    .concat();
    assert_eq!(
        String::from_utf8_lossy(&got.stdout),
        String::from_utf8_lossy(&want)
    );
    assert_eq!(got.status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_json_is_an_array_of_the_files_objects() {
    let dir = folder("json");
    let json = |args: &[&str]| -> (Value, Option<i32>) {
        let out = check(&dir, &[&["--json"], args].concat());
        assert!(out.stderr.is_empty(), "{args:?}");
        assert_eq!(out.stdout.iter().filter(|b| **b == b'\n').count(), 1);
        (
            serde_json::from_slice(&out.stdout).unwrap(),
            out.status.code(),
        )
    };
    let (got, code) = json(&FILES);
    assert_eq!(code, Some(1));
    let got = got.as_array().unwrap();
    assert_eq!(got.len(), FILES.len());
    for (v, f) in got.iter().zip(FILES) {
        let (alone, _) = json(&[f]);
        assert!(alone.is_object(), "{f}: one file stays one object");
        assert_eq!(*v, alone, "{f}");
        assert_eq!(v["file"], f);
    }
    // T3321: AVL stops on stops.avl's run file, as for one file.
    let (v, code) = json(&["plane.avl", "ok.toml", "stops.avl"]);
    assert_eq!(code, Some(1));
    assert!(v[0]["run"]["error"].is_null() && v[2]["run"]["error"].is_object());
    assert_eq!(json(&["stops.avl"]).1, Some(1));
    assert_eq!(json(&["plane.avl", "ok.toml"]).1, Some(0));
    let (both, _) = json(&["plane.avl", "--limits", "vanilla.avl"]);
    for (k, f) in ["plane.avl", "vanilla.avl"].iter().enumerate() {
        assert_eq!(both[k], json(&["--limits", f]).0, "{f}");
        assert!(both[k]["limits"].is_array(), "{f}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What belongs to one model is refused with several, and nothing printed;
/// a sweep file still takes no model's option.
#[test]
fn what_several_files_do_not_take() {
    let dir = folder("refused");
    for (args, why) in [
        (
            &["--polars", "x.polars"][..],
            "--polars names the side file of one .avl file: check the others apart",
        ),
        (
            &["--avl-text"],
            "--avl-text prints the text of one .avl file",
        ),
        (
            &["-", "-"],
            "standard input (-) can be only one of the files",
        ),
    ] {
        let out = check(&dir, &[&["plane.avl", "vanilla.avl"], args].concat());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(err, format!("volar check: {why}\n"));
    }
    let only = "volar check: ok.toml is a sweep file: its check takes only --json\n";
    let out = check(&dir, &["--limits", "ok.toml", "plane.avl"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8(out.stderr).unwrap(), only);
    let plane = check(&dir, &["--limits", "plane.avl"]).stdout;
    assert!(out.stdout.ends_with(&plane));
    let out = check(&dir, &["--limits", "--json", "plane.avl", "ok.toml"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(String::from_utf8(out.stderr).unwrap(), only);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3520: a model, a side file and a sweep file whose named file is missing
/// say which one is likely meant, in the text and in the JSON.
#[test]
fn a_missing_file_has_its_likely_one() {
    let dir =
        std::env::temp_dir().join(format!("volar-check-likely-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("foils")).unwrap();
    let put = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    let head = "T\n0\n0 0 0\n1 1 1\n0 0 0\n";
    let wing = "SURFACE\nWing\n1 1 1 1\nSECTION\n0 0 0 1 0\nAFILE\nfoil.dat\nSECTION\n0 1 0 1 0\n";
    let body = "BODY\nPod\n4 1\nBFILE\npod.dat\n";
    put("w.avl", &format!("{head}{wing}{body}"));
    put("w.polars", "Wing, 1, wing.csv\n");
    let sweep = |model: &str| {
        format!(
            "[sweep]\nmodel = \"{model}\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
             [output]\ncolumns = [\"CL\"]\n"
        )
    };
    put("w.sweep.toml", &sweep("foils/w.avl"));
    let volar = |args: &[&str]| {
        let mut c = assert_cmd::Command::cargo_bin("volar").unwrap();
        let out = c.current_dir(&dir).args(args).output().unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let runs: [&[&str]; 5] = [
        &["check", "w.avl"],
        &["check", "w.avl", "--json"],
        &["check", "w.avl", "--polars", "w.polars"],
        &["check", "w.avl", "--polars", "w.polars", "--json"],
        &["check", "w.sweep.toml", "--json"],
    ];
    let said = |args: &[&str]| -> Vec<String> {
        let out = volar(args);
        let words = out.split("; there is ").skip(1);
        let end = |c: char| c.is_whitespace() || c == ')' || c == '"' || c == '\\';
        let words: std::collections::BTreeSet<&str> =
            words.map(|w| w.split(end).next().unwrap()).collect();
        words.into_iter().map(str::to_string).collect()
    };
    // The sweep file names the model in a folder it is not in.
    assert_eq!(said(runs[4]), ["w.avl"]);
    for args in &runs[..4] {
        assert_eq!(said(args), [""; 0], "{args:?}");
    }
    for name in ["foil.dat", "pod.dat", "wing.csv"] {
        put(&format!("foils/{name}"), "");
    }
    // The side file is read with or without its option.
    let all = ["foils/foil.dat", "foils/pod.dat", "foils/wing.csv"];
    for (args, likely) in runs.iter().zip([&all[..], &all, &all, &all, &["w.avl"]]) {
        assert_eq!(said(args), likely, "{args:?}: {}", volar(args));
    }
    // The name it gives is one that reads.
    put("w.sweep.toml", &sweep("w.avl"));
    assert_eq!(said(runs[4]), [""; 0]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3528: supra.avl without its folder, in which its airfoils and its body's
/// shape are: one note at the end says so of all five, for one it takes none.
#[test]
fn missing_files_in_another_folder_have_one_note() {
    let dir = std::env::temp_dir().join(format!("volar-check-moved-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("my shapes/more")).unwrap();
    let runs = volar_testdata::runs_dir();
    std::fs::copy(runs.join("supra.avl"), dir.join("supra.avl")).unwrap();
    let foils = ["ag40d.dat", "ag41d.dat", "ag42d.dat", "ag43d.dat"];
    for name in foils {
        std::fs::copy(runs.join(name), dir.join("my shapes").join(name)).unwrap();
    }
    let body = "fuseSupra.dat";
    std::fs::copy(runs.join(body), dir.join("my shapes/more").join(body)).unwrap();
    let notes = || -> Vec<String> {
        let out = assert_cmd::Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(["check", "supra.avl"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let text = String::from_utf8(out.stdout).unwrap();
        let lines = text.lines().filter(|l| l.contains("missing files"));
        lines.map(str::to_owned).collect()
    };
    assert_eq!(
        notes(),
        [
            "supra.avl: note: 5 missing files are in my shapes/ and my shapes/more/: copy them \
             beside the .avl file, or write their names as the warnings do"
        ]
    );
    for (k, name) in foils.iter().chain([&body]).enumerate() {
        std::fs::copy(runs.join(name), dir.join(name)).unwrap();
        let left = 4 - k;
        let got = notes();
        assert_eq!(got.len(), usize::from(left > 1), "{got:?}");
        assert!(
            got.iter()
                .all(|l| l.contains(&format!(" {left} missing files are in "))),
            "{got:?}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3529: the likely file of each missing one has a key of its own in the
/// JSON, as the message names it, and only there.
#[test]
fn the_json_has_the_likely_files() {
    let dir = std::env::temp_dir().join(format!("volar-check-key-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(dir.join("my foils (new)")).unwrap();
    let put = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    let section = |y: u32, name: &str| format!("SECTION\n0 {y} 0 1 0\nAFILE\n{name}\n");
    put(
        "w.avl",
        &format!(
            "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n1 1 2 1\n{}{}{}BODY\nPod\n4 1\nBFILE\npod.dat\n",
            section(0, "a.dat"),
            section(1, "none.dat"),
            section(2, "a.dat"),
        ),
    );
    put(
        "w.polars",
        "Wing, 1, a.csv\nWing, 2, none.csv\nWing, 3, a.csv\n",
    );
    put(
        "w.sweep.toml",
        "[sweep]\nmodel = \"x.avl\"\n\n[[parameter]]\npath = \"alpha\"\nvalues = [0]\n\n\
         [output]\ncolumns = [\"CL\"]\n",
    );
    for name in ["a.dat", "pod.dat", "a.csv", "x.avl"] {
        put(&format!("my foils (new)/{name}"), "");
    }
    let json = |file: &str| -> Value {
        let out = check(&dir, &[file, "--json"]);
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let likely = |list: &Value| -> Vec<Value> {
        let all = list.as_array().unwrap().iter();
        all.map(|said| {
            let message = said["message"].as_str().unwrap();
            assert_eq!(
                message.contains("; there is "),
                said.get("likely").is_some(),
                "{said}"
            );
            said["likely"].clone()
        })
        .collect()
    };
    let named = |name: &str| Value::from(format!("my foils (new)/{name}"));
    let model = json("w.avl");
    let mut foils = likely(&model["warnings"]);
    foils.sort_by_key(ToString::to_string);
    let none = Value::Null;
    assert_eq!(
        foils,
        [
            named("a.dat"),
            named("a.dat"),
            named("pod.dat"),
            none.clone()
        ]
    );
    let side = &model["polars"];
    assert_eq!(
        likely(&side["errors"]),
        [named("a.csv"), none, named("a.csv")]
    );
    assert_eq!(side["error"], side["errors"][0]);
    let sweep = json("w.sweep.toml");
    assert_eq!(likely(&sweep["errors"]), [named("x.avl")]);
    assert_eq!(sweep["error"], sweep["errors"][0]);
    std::fs::remove_dir_all(&dir).unwrap();
}
