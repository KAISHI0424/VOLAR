//! T193: `volar check --json <file.avl>`, run as a user runs it, on every
//! sample and scenario file: the JSON object says what the text output says
//! (status, warnings with their lines, the Latin-1 note, surface and body
//! counts, the error with its line and column), standard error stays empty,
//! and the exit code is the same.
//!
//! T1519: suprabad.avl's dropped-body warning is the JSON's one
//! `warnings` entry, equal to the text report's line, with stderr empty.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::workspace_root;

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

/// The text output as text: UTF-8, or the Latin-1 bytes `volar check`
/// prints for a Latin-1 file (T236), one character per byte.
fn shown(b: &[u8]) -> String {
    volar_io::text::decode(b).text.into_owned()
}

/// T4049, T4051: a note on a reference value.
fn is_reference(note: &str) -> bool {
    let name = note.split(' ').next().unwrap();
    ["Sref", "Bref", "Xref", "Yref", "Zref"].contains(&name)
}

fn without_run_lines(name: &str, txt: &str) -> String {
    let run = format!("{}.run: ", name.strip_suffix(".avl").unwrap_or(name));
    let run_line = format!("{}.run:", name.strip_suffix(".avl").unwrap_or(name));
    // And the .mass file's lines (T298), which the JSON's `mass` holds.
    let mass_line = format!("{}.mass:", name.strip_suffix(".avl").unwrap_or(name));
    txt.lines()
        .filter(|l| !l.starts_with(&run) && !l.starts_with(&run_line) && !l.starts_with(&mass_line))
        .filter(|l| *l != volar_cli::check::NOTES_LINE)
        .filter(|l| !l.starts_with(&format!("{name}: note: all ")))
        .filter(|l| !l.starts_with(&format!("{name}: note: the wake of ")))
        .filter(|l| !l.starts_with(&format!("{name}: note: the strips of ")))
        .filter(|l| !l.starts_with(&format!("{name}: note: iYsym and ")))
        // T2777: the JSON's `summary` has the 0 strips and vortices.
        .filter(|l| !l.starts_with(&format!("{name}: note: no surface has ")))
        .filter(|l| !l.starts_with(&format!("{name}: note: surface `")))
        .filter(|l| {
            let note = l.strip_prefix(&format!("{name}: note: "));
            !note.is_some_and(is_reference)
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

fn avl_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            avl_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "avl") {
            out.push(p);
        }
    }
}

/// The number before `word` in the text summary line.
fn count_before(line: &str, words: &[&str]) -> u64 {
    let toks: Vec<&str> = line.split([' ', ',']).filter(|t| !t.is_empty()).collect();
    let i = toks.iter().position(|t| words.contains(t)).unwrap();
    toks[i - 1].parse().unwrap()
}

/// Compare `volar check --json` with `volar check` for `name` in `dir`.
/// Returns whether the file loaded.
fn compare(dir: &Path, name: &str) -> bool {
    let plain = run(dir, &["check", name]);
    let json = run(dir, &["check", "--json", name]);
    assert_eq!(json.status.code(), plain.status.code(), "{name}");
    assert_eq!(text(&json.stderr), "", "{name}");
    let out = text(&json.stdout);
    assert!(
        out.ends_with('\n') && out.matches('\n').count() == 1,
        "{name}: {out}"
    );
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["file"], name, "{name}");
    // T2761: `no_wake_lag` says what the text's note line does, and is there
    // with it only.
    let lag = v.get("no_wake_lag").map(|l| {
        let pairs: Vec<String> = l["lag_pairs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| format!("{}:{}", p[0].as_str().unwrap(), p[1].as_str().unwrap()))
            .collect();
        let pairs = pairs.join(",");
        let quote = if pairs.contains(' ') { "\"" } else { "" };
        format!(
            "{name}: note: all {} surfaces share COMPONENT {}, so --rate-terms finds no wake lag \
             between them; add --lag-pairs {quote}{pairs}{quote}",
            l["surfaces"], l["component"]
        )
    });
    let all = shown(&plain.stdout);
    let note = all.lines().find(|l| l.contains(": note: all "));
    assert_eq!(note, lag.as_deref(), "{name}");
    // T3085: a line for each of `empty_surfaces`.
    let none = &Value::Array(Vec::new());
    let empty = v.get("empty_surfaces").unwrap_or(none).as_array().unwrap();
    let start = format!("{name}: note: surface `");
    let noted = all.lines().filter_map(|l| l.strip_prefix(&start));
    // T4049: a line for each of `reference_doubts`.
    let start = format!("{name}: note: ");
    let sizes = all.lines().filter_map(|l| l.strip_prefix(&start));
    let sizes: Vec<&str> = sizes.filter(|l| is_reference(l)).collect();
    let doubts = v
        .get("reference_doubts")
        .unwrap_or(none)
        .as_array()
        .unwrap();
    let doubts: Vec<&str> = (doubts.iter())
        .map(|d| d["message"].as_str().unwrap())
        .collect();
    assert_eq!(sizes, doubts, "{name}");
    // T4047: a line for each of `lone_halves`, with its side and its place.
    let (halves, noted): (Vec<&str>, Vec<&str>) = noted.partition(|l| l.contains(" side only ("));
    let half = v.get("lone_halves").unwrap_or(none).as_array().unwrap();
    assert_eq!(halves.len(), half.len(), "{name}");
    for (note, h) in halves.iter().zip(half) {
        let text = |key: &str| h[key].as_str().unwrap();
        let start = format!(
            "{}` is on the {} side only (y ",
            text("surface"),
            text("side")
        );
        assert!(note.starts_with(&start), "{name}: {note}");
        let y = [&h["y"][0], &h["y"][1]].map(|y| y.as_f64().unwrap());
        assert!(if text("side") == "right" {
            y[0] >= 0.0
        } else {
            y[1] <= 0.0
        });
    }
    let noted = noted.into_iter();
    let (bares, noted): (Vec<&str>, Vec<&str>) = noted.partition(|l| l.contains("`: the section"));
    let noted: Vec<&str> = (noted.iter())
        .map(|l| l.split('`').next().unwrap())
        .collect();
    assert_eq!(noted, *empty, "{name}");
    // T3631: a line for each of `bare_sections`, with its lines.
    let bare = v.get("bare_sections").unwrap_or(none).as_array().unwrap();
    assert_eq!(bares.len(), bare.len(), "{name}");
    for (note, b) in bares.iter().zip(bare) {
        let lines = b["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(ToString::to_string);
        let lines = volar_io::run::read::listed(lines);
        let start = format!("{}`: the section", b["surface"].as_str().unwrap());
        assert!(note.starts_with(&start), "{name}: {note}");
        assert!(note.contains(&format!(" {lines} ha")), "{name}: {note}");
    }
    // T3215: a line for each of `idle_controls`.
    let idle = v.get("idle_controls").unwrap_or(none).as_array().unwrap();
    let start = format!("{name}: note: control `");
    let noted = all.lines().filter_map(|l| l.strip_prefix(&start));
    let (idles, misread): (Vec<&str>, Vec<&str>) = noted.partition(|l| l.contains("` moves "));
    let named = |l: Vec<&str>| -> Vec<String> {
        let name = |l: &str| l.split('`').next().unwrap().to_string();
        l.into_iter().map(name).collect()
    };
    assert_eq!(named(idles), *idle, "{name}");
    // T3573: a line for each of `misread_controls`.
    let all_misread = v.get("misread_controls").unwrap_or(none);
    let all_misread = all_misread.as_array().unwrap().iter();
    let names: Vec<&str> = all_misread
        .map(|c| c["control"].as_str().unwrap())
        .collect();
    assert_eq!(named(misread), names, "{name}");
    // T3129: a line that names `slopes_off`.
    let off = v.get("slopes_off").map(|s| {
        let names = s.as_array().unwrap().iter().map(|n| n.as_str().unwrap());
        let names: Vec<String> = names.map(|n| format!("{n}*")).collect();
        format!(" ({}) are off, ", names.join(", "))
    });
    let note = all.lines().find(|l| l.contains(": note: iYsym and "));
    assert_eq!(note.is_some(), off.is_some(), "{name}");
    assert!(note.is_none_or(|l| l.contains(&off.unwrap())), "{name}");
    // T2675: a line for each of `wake_cores`.
    let cores = v
        .get("wake_cores")
        .map_or(&[][..], |c| c.as_array().unwrap());
    let notes = all.lines().filter(|l| l.contains(": note: the wake of "));
    let notes: Vec<&str> = notes.collect();
    assert_eq!(notes.len(), cores.len(), "{name}");
    for (note, c) in notes.iter().zip(cores) {
        let [up, down] = ["upstream", "downstream"].map(|k| c[k].as_str().unwrap());
        let start = format!("{name}: note: the wake of {up} passes ");
        assert!(note.starts_with(&start), "{note}");
        assert!(
            note.contains(&format!(" from {down}, inside its")),
            "{note}"
        );
    }
    // T3968: the text has a note per pair of `uneven_joints`.
    let uneven = v["uneven_joints"].as_array().map_or(&[][..], |j| j);
    let notes: Vec<&str> = (all.lines())
        .filter(|l| l.contains(" times as wide as those of "))
        .collect();
    assert_eq!(notes.len(), uneven.len(), "{name}");
    for (note, j) in notes.iter().zip(uneven) {
        let [fine, wide] = [0, 1].map(|k| j["surfaces"][k].as_str().unwrap());
        let more = match j.get("strips") {
            Some(n) => format!("; `Nspan` {n} on {wide}, or "),
            None => format!("; more strips on {wide}, or "),
        };
        assert!(note.contains(&more), "{note}");
        assert!(
            note.starts_with(&format!("{name}: note: the strips of {wide} are "))
                && note.contains(&format!(" as those of {fine} where ")),
            "{note}"
        );
    }
    // T3321: `run` when `<name>.run` is beside the file (its lines:
    // check_run.rs).
    let beside = format!("{}.run", name.strip_suffix(".avl").unwrap_or(name));
    let there = dir.join(&beside).is_file() && v["status"] == "loaded";
    assert_eq!(
        v["run"]["file"].as_str(),
        there.then_some(&*beside),
        "{name}"
    );
    let keys: Vec<&String> = v
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| {
            let some = [
                "no_wake_lag",
                "wake_cores",
                "split_wings",
                "uneven_joints",
                "empty_surfaces",
                "idle_controls",
                "misread_controls",
                "bare_sections",
                "turned_fins",
                "lone_halves",
                "reference_doubts",
                "slopes_off",
                "run",
            ];
            !some.contains(&k.as_str())
        })
        .collect();
    match v["status"].as_str().unwrap() {
        "loaded" => {
            assert_eq!(plain.status.code(), Some(0), "{name}");
            // T298: `mass` when `<name>.mass` is beside the file: what
            // `volar mass --json` prints for it.
            let mass = format!("{}.mass", name.strip_suffix(".avl").unwrap_or(name));
            if dir.join(&mass).is_file() {
                assert_eq!(
                    keys,
                    [
                        "bodies", "file", "latin1", "mass", "status", "summary", "surfaces",
                        "warnings"
                    ],
                    "{name}"
                );
                let m = run(dir, &["mass", "--json", &mass, "--avl", name]);
                let m: Value = serde_json::from_slice(&m.stdout).unwrap();
                assert_eq!(v["mass"], m, "{name}");
            } else {
                assert_eq!(
                    keys,
                    [
                        "bodies", "file", "latin1", "status", "summary", "surfaces", "warnings"
                    ],
                    "{name}"
                );
            }
            // T628: the .run file's lines come after the .avl report.
            let txt = without_run_lines(name, &shown(&plain.stdout));
            let warn_prefix = format!("{name}:");
            let want: Vec<(u64, String)> = txt
                .lines()
                .filter_map(|l| {
                    let rest = l.strip_prefix(&warn_prefix)?;
                    let (line, msg) = rest.split_once(": warning: ")?;
                    Some((line.parse().ok()?, msg.to_string()))
                })
                .collect();
            let got: Vec<(u64, String)> = v["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| {
                    (
                        w["line"].as_u64().unwrap(),
                        w["message"].as_str().unwrap().to_string(),
                    )
                })
                .collect();
            assert_eq!(got, want, "{name}");
            let note = txt.contains(&format!("{name}: note: read as Latin-1"));
            assert_eq!(v["latin1"].as_bool(), Some(note), "{name}");
            // T3573: the notes on the controls come after it.
            let after = v
                .get("misread_controls")
                .map_or(0, |c| c.as_array().unwrap().len());
            let last = txt.lines().nth_back(after).unwrap();
            assert!(last.starts_with(&format!("{name}: loaded, ")), "{name}");
            assert_eq!(
                v["surfaces"].as_u64(),
                Some(count_before(last, &["surface", "surfaces"])),
                "{name}"
            );
            assert_eq!(
                v["bodies"].as_u64(),
                Some(count_before(last, &["body", "bodies"])),
                "{name}"
            );
            assert_eq!(
                got.len() as u64,
                count_before(last, &["warning", "warnings"]),
                "{name}"
            );
            WIDE.fetch_add(
                summary_matches_text(name, &v["summary"], &txt),
                std::sync::atomic::Ordering::Relaxed,
            );
            true
        }
        "error" => {
            assert_eq!(plain.status.code(), Some(1), "{name}");
            assert_eq!(keys, ["error", "file", "status"], "{name}");
            let e = &v["error"];
            // The first line; the source snippet under it is checked in
            // check.rs (T610).
            let first = shown(&plain.stderr);
            let first = first.split_inclusive('\n').next().unwrap();
            assert_eq!(
                first,
                format!(
                    "{name}:{}:{}: error: {}\n",
                    e["line"].as_u64().unwrap(),
                    e["column"].as_u64().unwrap(),
                    e["message"].as_str().unwrap()
                ),
                "{name}"
            );
            false
        }
        s => panic!("{name}: status {s}"),
    }
}

/// Counts AVL printed as `****` (over 9999), seen by `compare`.
static WIDE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The JSON `summary` (T271) says what AVL's summary lines in the text
/// output say (which `load_summary.rs` pins to the reference AVL): every
/// count exactly, Mach and Zsym to the 4 decimals AVL prints, and the
/// symmetry lines present exactly when `iysym`/`izsym` are nonzero.
fn summary_matches_text(name: &str, s: &Value, txt: &str) -> usize {
    let keys: Vec<&String> = s.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "bodies", "controls", "designs", "iysym", "izsym", "mach", "strips", "surfaces",
            "vortices", "ysym", "zsym"
        ],
        "{name}"
    );
    let line_with = |tail: &str| -> Option<&str> {
        txt.lines()
            .find(|l| !l.starts_with(&format!("{name}:")) && l.ends_with(tail))
    };
    // AVL's I4: '****' past 9999.
    let count = |tail: &str| -> Option<u64> {
        let t = line_with(tail)
            .unwrap_or_else(|| panic!("{name}: no '{tail}' line"))
            .trim_end_matches(tail)
            .trim();
        if t == "****" {
            None
        } else {
            Some(t.parse().unwrap())
        }
    };
    let mut wide = 0;
    for (key, tail) in [
        ("bodies", " Bodies"),
        ("surfaces", " Solid surfaces"),
        ("strips", " Strips"),
        ("vortices", " Vortices"),
        ("controls", " Control variables"),
        ("designs", " Design parameters"),
    ] {
        match count(tail) {
            Some(n) => assert_eq!(s[key].as_u64(), Some(n), "{name}: {key}"),
            None => {
                assert!(s[key].as_u64().unwrap() > 9999, "{name}: {key}");
                wide += 1;
            }
        }
    }
    // F10.4: '**********' when the number needs more than 10 columns.
    let f4 = |v: &Value, printed: &str| {
        let x = v.as_f64().unwrap();
        let want = format!("{x:.4}");
        if printed == "*".repeat(10) {
            assert!(want.len() > 10, "{name}: {x} fits F10.4");
        } else {
            assert_eq!(want, printed.trim(), "{name}: {x} vs '{printed}'");
        }
    };
    let mach = txt.lines().find_map(|l| l.strip_prefix(" Mach =")).unwrap();
    f4(&s["mach"], mach);
    let y = txt.lines().find(|l| l.starts_with(" Y Symmetry: "));
    match s["iysym"].as_i64().unwrap() {
        0 => assert!(y.is_none(), "{name}"),
        1 => assert!(y.unwrap().contains("Wall plane"), "{name}"),
        -1 => assert!(y.unwrap().contains("Free surface"), "{name}"),
        k => panic!("{name}: iysym {k}"),
    }
    if let Some(y) = y {
        f4(&s["ysym"], y.split_once('=').unwrap().1);
    }
    assert_eq!(s["ysym"].as_f64(), Some(0.0), "{name}");
    let z = txt.lines().find(|l| l.starts_with(" Z Symmetry: "));
    match s["izsym"].as_i64().unwrap() {
        0 => assert!(z.is_none(), "{name}"),
        1 => assert!(z.unwrap().contains("Ground plane"), "{name}"),
        -1 => assert!(z.unwrap().contains("Free surface"), "{name}"),
        k => panic!("{name}: izsym {k}"),
    }
    if let Some(z) = z {
        f4(&s["zsym"], z.split_once('=').unwrap().1);
    }
    wide
}

#[test]
fn every_sample_and_scenario_file_matches_the_text_output() {
    let mut files = Vec::new();
    avl_files(&workspace_root().join("tests/data/avl-quirks"), &mut files);
    avl_files(
        &workspace_root().join("reference/avl-3.52/runs"),
        &mut files,
    );
    files.sort();
    let (mut loaded, mut refused) = (0, 0);
    for path in &files {
        let dir = path.parent().unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        if compare(dir, name) {
            loaded += 1;
        } else {
            refused += 1;
        }
    }
    // The 606 scenario files of `check.rs` and the 55 samples.
    assert_eq!(files.len(), 661);
    assert_eq!((loaded, refused), (404 + 55, 202));
    // Summary counts past AVL's I4 field, checked as over 9999.
    assert_eq!(WIDE.load(std::sync::atomic::Ordering::Relaxed), 2);
}

#[test]
fn exact_json_on_samples_and_scenarios() {
    // Three samples (controls, Mach, designs, both symmetry planes) and two
    // scenario files (a free-surface Y plane, a Z free surface), whole.
    let runs = workspace_root().join("reference/avl-3.52/runs");
    let sym = workspace_root().join("tests/data/avl-quirks/symmetry");
    let loaded = |dir: &Path, file: &str, surfaces: u32, summary: &str| {
        // T298: the mass file beside it, as `volar mass --json` prints it.
        let mass = format!("{}.mass", file.strip_suffix(".avl").unwrap());
        let mass = if dir.join(&mass).is_file() {
            let m = run(dir, &["mass", "--json", &mass, "--avl", file]);
            format!("\"mass\":{},", text(&m.stdout).trim_end())
        } else {
            String::new()
        };
        // T2761: b737's surfaces share one COMPONENT.
        let lag = if file == "b737.avl" {
            "\"no_wake_lag\":{\"component\":1,\"lag_pairs\":[[\"Wing\",\"Stab\"],\
             [\"Wing\",\"Fin\"]],\"surfaces\":11},"
        } else {
            ""
        };
        // T2675: the numbers of vanilla's wing wake over its tail.
        let cores = if file == "vanilla.avl" {
            let avl = volar_io::case::load(&dir.join(file)).unwrap().avl;
            let mesh = volar_geom::mesh::Mesh::from_avl(&avl, dir, false).unwrap();
            let [w] = &mesh.wake_cores(avl.header.core_used())[..] else {
                panic!("one pair");
            };
            let n = |x: f64| serde_json::json!(x).to_string();
            format!(
                "\"wake_cores\":[{{\"core\":[0.0,{},1.0],\"downstream\":\"H-stab\",\
                 \"height\":{},\"radius\":{},\"strip_width\":{},\"upstream\":\"Wing\"}}],",
                n(w.clear.width_factor),
                n(w.height),
                n(w.radius),
                n(w.strip_width.unwrap())
            )
        } else {
            String::new()
        };
        // T3129: greff has both planes, and controls.
        let off = if file == "greff.avl" {
            "\"slopes_off\":[\"CDffd\",\"ed\"],"
        } else {
            ""
        };
        // T3321: the run-case file beside it.
        let beside = match file {
            "vanilla.avl" => Some(5),
            "b737.avl" | "greff.avl" => Some(1),
            _ => None,
        };
        let beside = beside.map_or(String::new(), |n| {
            format!(
                "\"run\":{{\"cases\":{n},\"file\":\"{}\",\"left_out\":[],\"warnings\":[]}},",
                file.replace(".avl", ".run")
            )
        });
        format!(
            "{{\"bodies\":0,\"file\":\"{file}\",\"latin1\":false,{mass}{lag}{beside}{off}\"status\":\"loaded\",\
             \"summary\":{{\"bodies\":0,{summary}}},\"surfaces\":{surfaces},{cores}\"warnings\":[]}}\n"
        )
    };
    for (dir, file, surfaces, summary) in [
        (
            &runs,
            "vanilla.avl",
            5,
            "\"controls\":4,\"designs\":0,\"iysym\":0,\"izsym\":0,\"mach\":0.0,\"strips\":41,\
             \"surfaces\":5,\"vortices\":294,\"ysym\":0.0,\"zsym\":0.0",
        ),
        (
            &runs,
            "b737.avl",
            11,
            "\"controls\":5,\"designs\":0,\"iysym\":0,\"izsym\":0,\"mach\":0.78,\"strips\":137,\
             \"surfaces\":11,\"vortices\":1505,\"ysym\":0.0,\"zsym\":0.0",
        ),
        (
            &runs,
            "greff.avl",
            1,
            "\"controls\":3,\"designs\":0,\"iysym\":1,\"izsym\":1,\"mach\":0.0,\"strips\":96,\
             \"surfaces\":1,\"vortices\":384,\"ysym\":0.0,\"zsym\":-0.05",
        ),
        (
            &sym,
            "s02_iysym_m5.avl",
            1,
            "\"controls\":0,\"designs\":0,\"iysym\":-1,\"izsym\":1,\"mach\":0.3,\"strips\":6,\
             \"surfaces\":1,\"vortices\":24,\"ysym\":0.0,\"zsym\":-1.25",
        ),
        (
            &sym,
            "s01_iysym3.avl",
            1,
            "\"controls\":0,\"designs\":0,\"iysym\":1,\"izsym\":-1,\"mach\":0.3,\"strips\":6,\
             \"surfaces\":1,\"vortices\":24,\"ysym\":0.0,\"zsym\":0.3",
        ),
    ] {
        let out = run(dir, &["check", "--json", file]);
        assert_eq!(
            text(&out.stdout),
            loaded(dir, file, surfaces, summary),
            "{file}"
        );
    }
    let out = run(&runs, &["check", "--json", "supra.avl"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (
            v["summary"]["designs"].as_u64(),
            v["summary"]["bodies"].as_u64()
        ),
        (Some(1), Some(1))
    );
    let dir = workspace_root().join("tests/data/avl-quirks/utf8-names");
    let out = run(&dir, &["check", "--json", "l01_latin1.avl"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["latin1"], true);
    let out = run(&dir, &["check", "--json", "u04_surface_split.avl"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["latin1"], false);
    let w = v["warnings"].as_array().unwrap();
    // The cut name and the body without a shape file (no non-ASCII
    // warning since T278).
    let lines: Vec<u64> = w.iter().map(|w| w["line"].as_u64().unwrap()).collect();
    assert_eq!(lines, [11, 19]);
    assert!(
        w[0]["message"]
            .as_str()
            .unwrap()
            .contains("cuts it inside '\u{e9}'")
    );
    assert!(
        w[1]["message"]
            .as_str()
            .unwrap()
            .starts_with("body 'Pod' has no usable BFILE")
    );
}

#[test]
fn unreadable_file_is_a_json_error() {
    let dir = workspace_root();
    let out = run(&dir, &["check", "--json", "no-such-file.avl"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stderr), "");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["status"], "error");
    assert_eq!(v["error"]["line"], Value::Null);
    assert_eq!(v["error"]["column"], Value::Null);
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("can't read no-such-file.avl: ")
    );
    // The text form says the same on standard error.
    let plain = run(&dir, &["check", "no-such-file.avl"]);
    assert_eq!(
        text(&plain.stderr),
        format!("volar check: {}\n", v["error"]["message"].as_str().unwrap())
    );
}

#[test]
fn suprabad_warning_is_in_the_json() {
    let dir = volar_testdata::runs_dir();
    let out = run(&dir, &["check", "suprabad.avl", "--json"]);
    assert_eq!(text(&out.stderr), "");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let w = v["warnings"].as_array().unwrap();
    assert_eq!(w.len(), 1, "{w:?}");
    let plain = run(&dir, &["check", "suprabad.avl"]);
    let line = format!(
        "suprabad.avl:{}: warning: {}",
        w[0]["line"],
        w[0]["message"].as_str().unwrap()
    );
    assert!(
        line.starts_with("suprabad.avl:20: warning: body \"Fuse pod\" dropped"),
        "{line}"
    );
    let all = text(&plain.stdout) + &text(&plain.stderr);
    assert_eq!(all.lines().filter(|l| *l == line).count(), 1, "{all}");
}
