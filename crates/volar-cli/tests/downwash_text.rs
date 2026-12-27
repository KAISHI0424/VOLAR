//! T3255: `volar solve --elements=normalwash` and `volar trim`'s as text: the
//! "Downwash by source" block, which is the VS Code extension's table (T3250).

use assert_cmd::Command;
use std::path::{Path, PathBuf};
use volar_testdata::{runs_dir, workspace_root};

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-downwash-{}-{tag}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn volar(dir: &Path, args: &[&str]) -> String {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

/// The lines under the block's heading, the heading's own checked.
fn block(text: &str, case: usize) -> Vec<String> {
    let head = format!(
        " {}\n Downwash by source of run case {case} (degrees along the surface's normal; VOLAR's own)\n\n",
        "-".repeat(63)
    );
    let (_, after) = text.split_once(&head).expect("the block's heading");
    after.lines().map(String::from).collect()
}

/// The rows of a block: the name, and the three numbers as text.
fn rows(lines: &[String]) -> Vec<(String, [String; 3])> {
    let mut lines = lines.iter();
    let heads: Vec<&str> = lines.next().unwrap().split_whitespace().collect();
    assert_eq!(heads, ["average", "lowest", "highest"]);
    lines
        .map(|l| {
            // The numbers stand in columns of 11.
            let (name, cells) = l.split_at(l.len() - 33);
            let cell = |k: usize| cells[11 * k..11 * (k + 1)].trim().to_string();
            (name.trim().to_string(), [cell(0), cell(1), cell(2)])
        })
        .collect()
}

/// The table of the extension's test, made by its own TypeScript from the same
/// run: b737's case 1 with two vortices along the chord.
#[test]
fn the_block_is_the_panels_table() {
    let dir = folder("panel");
    for f in ["b737.run", "b737.mass", "a1.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let avl = std::fs::read_to_string(runs_dir().join("b737.avl")).unwrap();
    std::fs::write(
        dir.join("b737.avl"),
        volar_testdata::with_chordwise(&avl, 2),
    )
    .unwrap();
    let got = volar(&dir, &["solve", "b737.avl", "-q", "--elements=normalwash"]);
    let panel = workspace_root().join("editors/vscode/src/unit-test/results/b737-downwash.txt");
    let panel = std::fs::read_to_string(panel).unwrap();
    let want: Vec<(String, [String; 3])> = (panel.lines().skip(3))
        .map(|l| {
            let cells: Vec<&str> = l.split(" | ").collect();
            (
                cells[0].to_string(),
                [1, 2, 3].map(|k| cells[k].to_string()),
            )
        })
        .collect();
    assert_eq!(want.len(), 11);
    assert_eq!(rows(&block(&got, 1)), want);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// bd in a sideslip, solved and trimmed: each number against plain sums over
/// the JSON's vortices; both halves of the tail and the fin have rows.
#[test]
fn a_sideslip_is_the_jsons_averages() {
    let dir = runs_dir();
    for (command, case, extra) in [
        ("solve", 1, &["--beta", "5"][..]),
        ("trim", 2, &["--cl", "0.5", "--beta", "3"]),
    ] {
        let number = case.to_string();
        let args = [command, "bd.avl", "--case", &number, "-q"];
        let args = [&args, extra, &["--elements=normalwash"]].concat();
        let got = rows(&block(&volar(&dir, &args), case));
        let json = volar(&dir, &[&args[..], &["--json"]].concat());
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let surfaces = v["cases"][0]["surfaces"].as_array().unwrap();
        let number = |v: &serde_json::Value| v.as_f64().unwrap();
        // The strips' averages of one source at surface `at`, by area.
        let at_strips = |at: usize, lists: &dyn Fn(&serde_json::Value) -> Vec<f64>| {
            let strips = surfaces[at]["strips"].as_array().unwrap();
            let degrees: Vec<f64> = strips
                .iter()
                .map(|t| {
                    let n = t["x_c"].as_array().unwrap().len() as f64;
                    lists(&t["normalwash"]).iter().sum::<f64>() / n * 180.0 / std::f64::consts::PI
                })
                .collect();
            let areas: Vec<f64> = strips.iter().map(|t| number(&t["area"])).collect();
            let sum: f64 = degrees.iter().zip(&areas).map(|(d, a)| d * a).sum();
            let low = degrees.iter().copied().fold(f64::INFINITY, f64::min);
            let high = degrees.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            [sum / areas.iter().sum::<f64>(), low, high]
        };
        let list = |v: &serde_json::Value| -> Vec<f64> {
            v.as_array().unwrap().iter().map(number).collect()
        };
        let names = ["WING", "Horizontal tail", "Vertical tail"];
        let ours = |name: &str| -> Vec<usize> {
            (0..surfaces.len())
                .filter(|&k| {
                    let own = surfaces[k]["name"].as_str().unwrap();
                    own.strip_suffix(" (YDUP)").unwrap_or(own) == name
                })
                .collect()
        };
        let mut seen = 0;
        for at in [2, 3, 4] {
            let own = surfaces[at]["name"].as_str().unwrap();
            let base = own.strip_suffix(" (YDUP)").unwrap_or(own);
            let mut total = 0.0;
            let mut check = |source: &str, want: [f64; 3]| {
                total += want[0];
                let name = format!("{own} from {source}");
                match got.iter().find(|(n, _)| *n == name) {
                    None => assert!(want.iter().all(|w| w.abs() < 5.001e-4), "{name}: {want:?}"),
                    Some((_, cells)) => {
                        seen += 1;
                        for (cell, want) in cells.iter().zip(want) {
                            let x: f64 = cell.parse().unwrap();
                            assert!((x - want).abs() < 5.001e-4, "{name}: {cells:?} {want}");
                        }
                    }
                }
            };
            check("the flight speed", at_strips(at, &|w| list(&w["onset"])));
            check("the controls", at_strips(at, &|w| list(&w["controls"])));
            check("the bodies", at_strips(at, &|w| list(&w["bodies"])));
            for name in names {
                let of = |w: &serde_json::Value| -> Vec<f64> {
                    let lists = ours(name).into_iter().flat_map(|k| list(&w["surfaces"][k]));
                    lists.collect()
                };
                let source = if name == base { "itself" } else { name };
                check(source, at_strips(at, &of));
            }
            assert!(total.abs() < 1e-9, "{own}: {total}");
        }
        // T3258: the JSON's own `downwash` is the block with every digit.
        let told = v["cases"][0]["downwash"].as_array().unwrap();
        let told: Vec<(String, [String; 3])> = (told.iter())
            .map(|s| {
                let word = |k: &str| s[k].as_str().unwrap().to_string();
                let cells = ["average", "lowest", "highest"].map(|k| {
                    let v = number(&s[k]);
                    format!("{:.3}", if v.abs() < 5e-4 { 0.0 } else { v })
                });
                (format!("{} from {}", word("surface"), word("from")), cells)
            })
            .collect();
        assert_eq!(told, got, "{command}");
        // Every row was one of those, and the wing has none.
        assert_eq!(seen, got.len(), "{command}");
        assert!(got.len() >= 14, "{got:?}");
    }
}

/// The FE listing comes with `dcp`, the block with `normalwash`, both with
/// both; nothing else of the text changes.
#[test]
fn the_listing_and_the_block_are_apart() {
    let dir = runs_dir();
    for command in ["solve", "trim"] {
        let text = |more: &[&str]| volar(&dir, &[&[command, "vanilla.avl", "-q"], more].concat());
        let plain = text(&[]);
        let listing = text(&["--elements"]);
        let wash = text(&["--elements=normalwash"]);
        let both = text(&["--elements=dcp,normalwash"]);
        let own = wash.strip_prefix(&plain).expect("the plain text first");
        assert!(own.contains("H-stab from Wing"), "{own}");
        assert!(!listing.contains("Downwash") && listing.len() > plain.len());
        assert_eq!(both, format!("{listing}{own}"), "{command}");
        assert_eq!(text(&["--elements=dcp"]), listing);
    }
}

/// A model of one surface has nothing upstream; a fin behind a wing sees
/// nothing without a sideslip.
#[test]
fn nothing_to_tell() {
    let got = volar(
        &runs_dir(),
        &["solve", "wing.avl", "-q", "--elements=normalwash"],
    );
    let nothing = "  Nothing upstream: no surface of this model lies behind another one";
    assert_eq!(block(&got, 1), [nothing]);

    let dir = folder("fin");
    let wing =
        "SURFACE\nWing\n4 1.0 6 1.0\nYDUPLICATE\n0.0\nSECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n";
    let fin = "SURFACE\nFin\n4 1.0 4 1.0\nSECTION\n5 0 0 1 0\nSECTION\n5 0 1 1 0\n";
    let avl = format!("Fin\n0.0\n0 0 0.0\n8 1 8\n0.25 0 0\n{wing}{fin}");
    std::fs::write(dir.join("fin.avl"), avl).unwrap();
    let ask = |beta: &str| {
        let args = ["solve", "fin.avl", "--alpha", "3", "--beta", beta];
        block(
            &volar(&dir, &[&args[..], &["--elements=normalwash"]].concat()),
            1,
        )
    };
    let zero = "  Every source reads 0 at the surfaces that lie behind another one";
    assert_eq!(ask("0"), [zero]);
    let slipping = rows(&ask("2"));
    let names: Vec<&str> = slipping.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names[0], "Fin from the flight speed");
    assert_eq!(*names.last().unwrap(), "Fin from itself");
    std::fs::remove_dir_all(&dir).unwrap();
}
