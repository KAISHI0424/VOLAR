//! T3016: `volar derivs --wake-cores`: the neutral point without vortex
//! cores beside the listing's, where a wake's cores reach another surface.
//!
//! - vanilla, supra and bd, ST and SM, direct and trimmed cases: the second
//!   number equals `volar derivs` on a copy of the file with a `CORE` line of
//!   `0 0 1`, digit for digit in the text and bit for bit in the JSON;
//! - a file's own third number of `CORE` stays;
//! - b737, whose surfaces no core reaches, has a line that says so and nulls;
//! - without the option the output stays, and with it the listing itself;
//!   `--body` is refused with it.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_testdata::{runs_dir, test_id};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(dir: &Path, args: &[&str]) -> String {
    let out = volar(dir, args);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{args:?}: {said}");
    String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n")
}

fn cases(dir: &Path, args: &[&str]) -> Vec<Value> {
    let args = [args, &["--json"]].concat();
    let v: Value = serde_json::from_str(&text(dir, &args)).unwrap();
    v["cases"].as_array().unwrap().clone()
}

/// A folder with the samples, and `NAME-core.avl` for each of `names`: the
/// file with the line `CORE` `core` before its first surface or body.
fn folder(names: &[&str], core: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-wake-cores-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let f = f.unwrap();
        if f.file_type().unwrap().is_file() {
            std::fs::copy(f.path(), dir.join(f.file_name())).unwrap();
        }
    }
    for name in names {
        let avl = std::fs::read(dir.join(format!("{name}.avl"))).unwrap();
        let avl = volar_io::text::decode(&avl).text.replace("\r\n", "\n");
        let starts = |l: &&str| l.trim_start().starts_with("SURF") || l.trim() == "BODY";
        let first = avl.lines().find(starts).unwrap();
        let at = avl.find(&format!("\n{first}")).unwrap() + 1;
        let with = format!("{}CORE\n{core}\n{}", &avl[..at], &avl[at..]);
        std::fs::write(dir.join(format!("{name}-core.avl")), with).unwrap();
        for ext in ["run", "mass"] {
            let from = dir.join(format!("{name}.{ext}"));
            if from.exists() {
                std::fs::copy(from, dir.join(format!("{name}-core.{ext}"))).unwrap();
            }
        }
    }
    dir
}

/// The block of the option, from its line of dashes on, and what is before it.
fn split(text: &str) -> (&str, &str) {
    let title = text
        .find(" Vortex cores of the wakes of run case ")
        .unwrap();
    text.split_at(text[..title - 1].rfind('\n').unwrap() + 1)
}

/// The numbers of the block's row that starts with `name`.
fn row(block: &str, name: &str) -> Vec<String> {
    let line = block.lines().find(|l| l.trim_start().starts_with(name));
    let rest = line.expect(name).trim_start()[name.len()..].split_whitespace();
    rest.map(str::to_string).collect()
}

const REACHED: [(&str, &str, &str); 3] = [
    ("vanilla", "Wing", "H-stab"),
    ("supra", "Inner Wing", "Stab"),
    ("bd", "WING", "Horizontal tail"),
];

#[test]
fn the_second_number_is_the_file_with_that_line() {
    let dir = folder(&REACHED.map(|(name, ..)| name), "0.0 0.0 1.0");
    for (name, upstream, downstream) in REACHED {
        let (own, bare) = (format!("{name}.avl"), format!("{name}-core.avl"));
        for more in [&[][..], &["--mixed"], &["--alpha=6"]] {
            let args = |file, option: &[&'static str]| -> Vec<&str> {
                [&["derivs", file, "-q", "--case", "1"][..], more, option].concat()
            };
            let got = cases(&dir, &args(&own, &["--wake-cores"]));
            let plain = cases(&dir, &args(&own, &[]));
            let want = cases(&dir, &args(&bare, &[]));
            let mut listed = got[0].clone();
            let cores = listed.as_object_mut().unwrap().remove("wake_cores");
            assert_eq!(listed, plain[0], "{name} {more:?}");
            let cores = cores.unwrap();
            for key in ["neutral_point", "static_margin"] {
                assert_eq!(cores[key], want[0][key], "{name} {more:?} {key}");
                assert!(cores[key].is_number());
                assert_ne!(cores[key], plain[0][key], "{name} {more:?} {key}");
            }
            let pairs = cores["pairs"].as_array().unwrap();
            let names = |p: &Value| p["upstream"] == upstream && p["downstream"] == downstream;
            assert!(pairs.iter().any(names), "{name}: {pairs:?}");
            for p in pairs {
                let of = |key: &str| p[key].as_f64().unwrap();
                assert!(0.0 < of("height") && of("height") < of("radius"), "{p}");
            }

            // The text: the listing as it is, and both numbers as printed.
            let whole = text(&dir, &args(&own, &["--wake-cores"]));
            let (before, block) = split(&whole);
            assert_eq!(before, text(&dir, &args(&own, &[])), "{name} {more:?}");
            let six = |v: &Value| format!("{:.6}", v.as_f64().unwrap());
            for (line, of) in [("as listed", &plain[0]), ("with CORE 0 0 1", &want[0])] {
                let both = ["neutral_point", "static_margin"].map(|key| six(&of[key]));
                assert_eq!(row(block, line), both, "{name} {more:?} {line}");
            }
            let printed = format!("Neutral point  Xnp = {:>10}", row(block, "as listed")[0]);
            assert!(before.contains(&printed), "{printed}");
            assert_eq!(block.matches("  The wake of ").count(), pairs.len());
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Each case of a file, whose trims differ, against the same case.
#[test]
fn every_case_has_its_own() {
    let dir = folder(&["vanilla"], "0.0 0.0 1.0");
    let of = |file: &str, option: &[&'static str]| {
        let base = ["derivs", file, "-q", "--case", "all"];
        cases(&dir, &[&base[..], option].concat())
    };
    let (got, want) = (
        of("vanilla.avl", &["--wake-cores"]),
        of("vanilla-core.avl", &[]),
    );
    assert!(got.len() > 2 && got.len() == want.len(), "{}", got.len());
    for (g, w) in got.iter().zip(&want) {
        assert_eq!(g["case"], w["case"]);
        assert_eq!(g["wake_cores"]["neutral_point"], w["neutral_point"]);
    }
    let of = |file: &str| {
        let all = text(
            &dir,
            &["derivs", file, "-q", "--case", "all", "--wake-cores"],
        );
        all.matches(" Vortex cores of the wakes of run case ")
            .count()
    };
    assert_eq!(of("vanilla.avl"), got.len());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The third number of `CORE` is of the bodies' sources: it is kept.
#[test]
fn the_bodies_keep_their_cores() {
    let dir = folder(&["bd"], "0.0 1.5 3.0");
    let avl = std::fs::read_to_string(dir.join("bd-core.avl")).unwrap();
    let bare = avl.replacen("CORE\n0.0 1.5 3.0\n", "CORE\n0.0 0.0 3.0\n", 1);
    assert_ne!(avl, bare);
    std::fs::write(dir.join("bd-bare.avl"), bare).unwrap();
    for ext in ["run", "mass"] {
        std::fs::copy(
            dir.join(format!("bd.{ext}")),
            dir.join(format!("bd-bare.{ext}")),
        )
        .unwrap();
    }
    let args = ["derivs", "bd-core.avl", "-q", "--wake-cores"];
    let got = cases(&dir, &args);
    let want = cases(&dir, &["derivs", "bd-bare.avl", "-q"]);
    let one = cases(&dir, &["derivs", "bd.avl", "-q", "--wake-cores"]);
    let of = |v: &[Value]| v[0]["wake_cores"]["neutral_point"].clone();
    assert_eq!(of(&got), want[0]["neutral_point"]);
    assert_ne!(of(&got), of(&one), "the sources' cores count");
    let whole = text(&dir, &args);
    assert_eq!(row(split(&whole).1, "with CORE 0 0 3").len(), 2);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn no_surface_within_them() {
    let dir = runs_dir();
    let got = cases(&dir, &["derivs", "b737.avl", "-q", "--wake-cores"]);
    assert_eq!(
        got[0]["wake_cores"],
        json!({"pairs": [], "neutral_point": null, "static_margin": null})
    );
    let whole = text(&dir, &["derivs", "b737.avl", "-q", "--wake-cores"]);
    let (before, block) = split(&whole);
    assert_eq!(before, text(&dir, &["derivs", "b737.avl", "-q"]));
    let want = "\n\n  No surface lies inside the vortex cores of another one's wake.\n";
    assert!(block.ends_with(want), "{block}");
    assert!(!block.contains("Xnp"));

    let out = volar(&dir, &["derivs", "b737.avl", "--wake-cores", "--body"]);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success());
    let words = "the argument '--wake-cores' cannot be used with '--body'";
    assert!(said.contains(words), "{said}");
}

/// The warnings of the case's own solve are given once.
#[test]
fn no_warning_is_given_twice() {
    let dir = folder(&[], "");
    let polars = volar_testdata::workspace_root().join("tests/data/polars");
    for (from, to) in [
        ("test.run", "test.run"),
        ("stall.polars", "test.polars"),
        ("stall.csv", "stall.csv"),
    ] {
        std::fs::copy(polars.join(from), dir.join(to)).unwrap();
    }
    let said = |more: &[&str]| {
        let base = [
            "derivs",
            "test.avl",
            "--polars",
            "test.polars",
            "--case",
            "1",
        ];
        let out = volar(&dir, &[&base[..], more].concat());
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let plain = said(&[]);
    assert!(plain.contains("warning"), "{plain}");
    assert_eq!(said(&["--wake-cores"]), plain);
    std::fs::remove_dir_all(&dir).unwrap();
}
