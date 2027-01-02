//! T919: every command in `docs/cli-recipes.md` runs. The ```console
//! blocks are read in order: a line starting `$ ` is a command, the lines
//! after it (up to the next command or the block's end) its shown stdout.
//! Each command runs, in a copy of the sample folder (the recipes write
//! files there), with exit code 0; where output is shown it equals the
//! real stdout. The replay recipe's keystroke file (T948) is copied
//! in from `tests/data/operxfail`, the polar recipe's files (T1103) from
//! `tests/data/polars`. T1520: a command with `-q` leaves stderr empty,
//! and with `--json` its stdout is JSON. T1536: the `--check` recipe
//! (keystrokes and log from `tests/data/modew`) reports a match.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

/// The page's commands, each with its shown output (possibly empty).
fn recipes(page: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut in_block = false;
    for line in page.lines() {
        if line == "```console" {
            in_block = true;
        } else if line == "```" {
            in_block = false;
        } else if in_block {
            if let Some(cmd) = line.strip_prefix("$ ") {
                out.push((cmd.to_string(), String::new()));
            } else {
                let last = out.last_mut().expect("output after a command");
                last.1 += line;
                last.1.push('\n');
            }
        }
    }
    out
}

fn sample_copy() -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-cli-recipes-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), d.join(e.file_name())).unwrap();
        }
    }
    d
}

/// T3248: the numbers of the three checks are those of the recipes that each
/// row names, and the lines those that the listings end with.
fn three_checks(page: &str, ran: &Ran) {
    let part = page.split("## Three checks before").nth(1).unwrap();
    let part = part.split("\n## ").next().unwrap();
    let listing = |line: &str| String::from_utf8(ran[line].stdout.clone()).unwrap();
    let row = |start: &str| part.lines().find(|l| l.starts_with(start)).unwrap();
    for (start, file, command, name) in [
        (
            "| Is the mesh",
            "bd.avl: `CDind` is off by ",
            "volar solve bd.avl --convergence",
            "  CDind ",
        ),
        (
            "| Is my flap",
            "b737.avl with 10 degrees of flap: `CLtot` is off by ",
            "volar solve b737.avl --alpha 4 --control flap=10 --whole-angles",
            "  CLtot ",
        ),
    ] {
        let text = listing(command);
        let block = text.split("VOLAR's own)").nth(1).unwrap();
        let line = block.lines().find(|l| l.starts_with(name)).unwrap();
        let percent = line.split(['(', ')']).nth(1).unwrap();
        assert!(row(start).contains(&format!("{file}{percent} |")), "{line}");
    }
    let shown = part.split("```text\n").nth(1).unwrap();
    let shown: Vec<&str> = shown.split("```").next().unwrap().lines().collect();
    let commands: Vec<&str> = part.lines().filter_map(|l| l.strip_prefix("$ ")).collect();
    assert_eq!((shown.len(), commands.len()), (4, 4));
    for (command, want) in commands.iter().zip(&shown) {
        let text = listing(command);
        assert_eq!(text.trim_end().lines().last(), Some(*want), "{command}");
    }
    let (past, _) = shown[0].trim().split_once(" past ").unwrap();
    assert!(row("| Is there a shock").contains(&format!("{past} are past it")));
}

/// T2667: the beam recipes' files. One `strip` row per strip, the body rows
/// after them with no moment, the nodes at 40 % of the chord, and the
/// section moments in the strips' only with `--couples`.
fn beam_loads(dir: &Path) {
    let rows = |file: &str| -> Vec<(String, Vec<f64>)> {
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        assert_eq!(
            text.lines().next(),
            Some(volar_aero::loads::STRIP_CSV_HEADER)
        );
        text.lines()
            .skip(1)
            .map(|l| {
                let (kind, rest) = l.split_once(',').unwrap();
                let rest = rest.split(',').map(|x| x.parse().unwrap()).collect();
                (kind.to_string(), rest)
            })
            .collect()
    };
    let (one, three) = (rows("beam/bd_case1.csv"), rows("beam/bd_case3.csv"));
    assert_ne!(one, three);
    for r in [&one, &three] {
        let n = r.iter().filter(|r| r.0 == "strip").count();
        assert_eq!(n, 83);
        assert!(r.len() > n);
        assert!(r[..n].iter().all(|r| r.0 == "strip"));
        assert!(r[n..].iter().all(|r| r.0 == "body" && r.1[8..] == [0.0; 3]));
    }
    // T3893: the pull-up's lift is 2.5 times that of level flight.
    let pull = rows("pull-up.csv");
    let level = "volar loads b737.avl --load-factor 1 --q 11875 --per-strip -o level.csv --force";
    assert_eq!(run(dir, level).status.code(), Some(0));
    let lift = |rows: &[(String, Vec<f64>)]| rows.iter().map(|r| r.1[7]).sum::<f64>();
    let ratio = lift(&pull) / lift(&rows("level.csv"));
    assert!((ratio - 2.5).abs() < 0.02, "{ratio}");
    // The recipe's own command without `--at` and without `--couples`.
    let again = |more: &str| {
        let line = format!(
            "volar loads test-polars.avl --polars wing-stab.polars --q 551.25 --per-strip {more} -o beam-again.csv --force"
        );
        let out = run(dir, &line);
        assert_eq!(out.status.code(), Some(0), "{line}");
        rows("beam-again.csv")
    };
    let beam = rows("test-beam.csv");
    assert_eq!(beam.len(), 41);
    let quarter = again("--couples");
    let plain = again("--at 0.4");
    let edge = again("--couples --at 0");
    let mut couples = 0;
    for (((b, q), p), e) in beam.iter().zip(&quarter).zip(&plain).zip(&edge) {
        // 0.4 of the chord from the 0 and 0.25 points.
        let chord = 4.0 * (q.1[2] - e.1[2]);
        assert!(chord > 0.0);
        assert!((b.1[2] - (e.1[2] + 0.4 * chord)).abs() <= 1e-12 * chord.max(1.0));
        assert_eq!(b.1[..8], p.1[..8]);
        assert_eq!(b.1[5..8], q.1[5..8]);
        couples += usize::from(b.1[9] != p.1[9]);
    }
    // The wing's and stabilizer's strips have a section moment.
    assert!((20..41).contains(&couples), "{couples}");
}

/// T3158: what the page says of the options it shows in one place only.
fn options_shown_once(ran: &Ran, page: &str, dir: &Path) {
    let out = |line: &str| String::from_utf8(ran[line].stdout.clone()).unwrap();
    // `NAME = value` in a listing, where it stands last.
    let value = |text: &str, name: &str| -> f64 {
        let at = text.rfind(&format!(" {name} ")).expect(name);
        let rest = text[at..].split_once('=').unwrap().1;
        rest.split_whitespace().next().unwrap().parse().unwrap()
    };
    let slip = out(
        "volar trim plane.avl --cl 0.5 --beta 5 --cm-zero elevator --roll-zero aileron --yaw-zero rudder",
    );
    assert!(page.contains("it takes 3.9 degrees of rudder and 0.3 of aileron"));
    assert_eq!(format!("{:.1}", value(&slip, "rudder").abs()), "3.9");
    assert_eq!(format!("{:.1}", value(&slip, "aileron").abs()), "0.3");
    for moment in ["Cl'tot", "Cmtot", "Cn'tot"] {
        assert_eq!(value(&slip, moment), 0.0, "{moment}");
    }

    // The survey at the taken-over state is that at the trimmed run case.
    let taken =
        out("volar survey bd.avl --case 2 --state-from bd-turn.json --line 40,0,-5:40,0,5:5");
    let own = run(dir, "volar survey bd.avl --case 2 --line 40,0,-5:40,0,5:5");
    let rows = |text: &str| -> Vec<Vec<f64>> {
        text.lines()
            .map(|l| l.split_whitespace().map_while(|w| w.parse().ok()).collect())
            .filter(|r: &Vec<f64>| r.len() > 8)
            .collect()
    };
    let (taken, own) = (rows(&taken), rows(&String::from_utf8(own.stdout).unwrap()));
    assert_eq!((taken.len(), own.len()), (5, 5));
    for (a, b) in taken.iter().flatten().zip(own.iter().flatten()) {
        assert!((a - b).abs() <= 2e-6, "{a} {b}");
    }

    let traced = out("volar solve bd.avl --trace --bodies");
    assert!(traced.contains(" iter d(alpha)") && traced.contains(" Body Forces "));
    let two = out("volar solve b737.avl --listing fn --listing hm");
    assert!(two.contains(" Surface Forces ") && two.contains(" Control Hinge Moments"));
    assert!(!two.contains(" Vortex Lattice Output"));

    // The three switches each change what they say they do.
    let plain = |line: &str, option: &str| {
        let o = run(dir, &line.replace(option, ""));
        String::from_utf8(o.stdout).unwrap()
    };
    for (line, option, changed) in [
        (
            "volar solve bd.avl --alpha 5 --body-velocity",
            " --body-velocity",
            "CLtot",
        ),
        (
            "volar solve bd.avl --alpha 5 --beta 5 --trailing-legs",
            " --trailing-legs",
            "CYtot",
        ),
        (
            "volar solve testcdcl_surface.avl --alpha 5 --no-profile-drag",
            " --no-profile-drag",
            "CDvis",
        ),
    ] {
        let (with, without) = (out(line), plain(line, option));
        assert_ne!(value(&with, changed), value(&without, changed), "{line}");
        if changed == "CDvis" {
            assert_eq!(value(&with, changed), 0.0);
        }
    }

    let ballast = std::fs::read_to_string(dir.join("plane-ballast.json")).unwrap();
    let ballast: serde_json::Value = serde_json::from_str(&ballast).unwrap();
    for m in ballast["cases"][0]["modes"].as_array().unwrap() {
        assert!(m["mass_sensitivities"]["mass"]["re"].is_f64(), "{m}");
    }

    // The rap: up for half a second, down for the next, then over. The
    // pitch rate turns with it, and no phugoid is left to speak of.
    let rap = out(
        "volar response plane.avl --control elevator --step 1 --doublet 0.5 --dt 0.05 --time 3",
    );
    let q: Vec<(f64, f64)> = rap
        .lines()
        .skip(1)
        .map(|l| {
            let x: Vec<f64> = l.split(',').map(|x| x.parse().unwrap()).collect();
            (x[0], x[3])
        })
        .collect();
    assert_eq!(q.len(), 61);
    let largest = |from: f64, to: f64| {
        let within = q.iter().filter(|r| r.0 > from && r.0 <= to);
        within.fold(0.0f64, |m, r| m.max(r.1.abs()))
    };
    assert!(largest(1.5, 3.0) < 0.1 * largest(0.0, 1.0));

    // The phugoid (the slowest pair) at each speed.
    let phugoid = |line: &str| -> Vec<(f64, f64)> {
        rows(&out(line))
            .iter()
            .map(|r| {
                let pairs = r[1..].chunks(2).filter(|c| c[1] > 0.0);
                let slow = pairs.min_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
                (r[0], slow[0])
            })
            .collect()
    };
    let held = phugoid("volar locus plane.avl --speed 50:75:6");
    let level = phugoid("volar locus plane.avl --speed 50:75:6 --level --mass-file plane.mass");
    assert_eq!((held.len(), level.len()), (6, 6));
    assert!(page.contains("phugoid grows at 50 and 55 feet per second"));
    assert!(
        held.iter().all(|&(v, re)| (re > 0.0) == (v <= 55.0)),
        "{held:?}"
    );
    assert!(level.iter().all(|r| r.1 < 0.0), "{level:?}");

    // The largest value of the column, and AVL's signs beside the table's.
    let table = |text: &str| -> Vec<std::collections::HashMap<String, String>> {
        let mut lines = text.lines();
        let head: Vec<&str> = lines.next().unwrap().split(',').collect();
        let row = |l: &str| {
            let cells = head.iter().zip(l.split(','));
            cells.map(|(k, v)| (k.to_string(), v.to_string())).collect()
        };
        lines.map(row).collect()
    };
    let best = table(&out("volar sweep --summary carpet.csv --best e --greatest"));
    let carpet = table(&std::fs::read_to_string(dir.join("carpet.csv")).unwrap());
    let e = |r: &std::collections::HashMap<String, String>| r["e"].parse::<f64>().unwrap();
    assert_eq!(best.len(), 1);
    assert_eq!(e(&best[0]), carpet.iter().map(e).fold(f64::MIN, f64::max));
    let slip = table(&std::fs::read_to_string(dir.join("sideslip.csv")).unwrap());
    assert_eq!(slip.len(), 3);
    for r in &slip {
        for (own, avl) in [("Cl", "Cl_std"), ("Cn", "Cn_std")] {
            let x = |k: &str| r[k].parse::<f64>().unwrap();
            assert_eq!(x(own), -x(avl));
        }
    }

    let peak = &ran["volar stall test-polars.avl --polars stall.polars --alpha 0:16:17 \
                     --control elevator=0 --refine -o test-peak.csv"];
    let said = String::from_utf8_lossy(&peak.stderr);
    assert!(page.contains("CL of 1.23973 at 12.85 degrees, not 1.23951 at 13:"));
    assert!(
        said.contains("the largest CL is 1.23973 at 12.8500 deg"),
        "{said}"
    );
    assert!(
        said.contains("largest CL 1.23951 at alpha 13.0000 deg"),
        "{said}"
    );
}

/// T3217: the build job's workflow. Its check passes on two good models and
/// fails once either is broken, with the other's report still whole.
fn build_job(page: &str, dir: &Path) {
    let start = page.find("```yaml\n").expect("the workflow");
    let yaml = &page[start..start + page[start..].find("\n```\n").unwrap()];
    let runs: Vec<&str> = yaml
        .lines()
        .filter_map(|l| l.strip_prefix("      - run: "))
        .collect();
    let [install, check] = runs[..] else {
        panic!("{runs:?}");
    };
    // What it installs is this program, from this repository.
    let manifest = std::fs::read_to_string(workspace_root().join("Cargo.toml")).unwrap();
    let repository = "https://github.com/KAISHI0424/VOLAR";
    assert!(manifest.contains(&format!("repository = \"{repository}\"")));
    assert_eq!(
        install,
        format!(
            "cargo install --locked --git {repository} {}",
            env!("CARGO_PKG_NAME")
        )
    );
    // The shell's own reading of `models/*.avl`: the names in order.
    let names = ["bd", "vanilla"];
    let shown = "models/*.avl";
    assert!(check.ends_with(shown), "{check}");
    let line = check.replace(shown, &names.map(|n| format!("models/{n}.avl")).join(" "));
    let models = dir.join("models");
    std::fs::create_dir(&models).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().into_string().unwrap();
        if name.ends_with(".dat") || names.iter().any(|n| name.starts_with(&format!("{n}."))) {
            std::fs::copy(e.path(), models.join(name)).unwrap();
        }
    }
    let report = |out: &std::process::Output| -> Vec<String> {
        let text = String::from_utf8(out.stdout.clone()).unwrap();
        text.split("==> ").skip(1).map(str::to_string).collect()
    };
    let good = run(dir, &line);
    assert_eq!(good.status.code(), Some(0), "{line}");
    let whole = report(&good);
    assert_eq!(whole.len(), 2);
    for (k, broken) in names.iter().enumerate() {
        let path = models.join(format!("{broken}.avl"));
        let text = std::fs::read(&path).unwrap();
        // The file ends in the middle of its header.
        let cut = text.iter().position(|b| *b == b'\n').unwrap() + 1;
        std::fs::write(&path, &text[..cut]).unwrap();
        let bad = run(dir, &line);
        assert_eq!(bad.status.code(), Some(1), "{broken}");
        let parts = report(&bad);
        assert_eq!(parts.len(), 2, "{broken}");
        assert_eq!(parts[1 - k].trim_end(), whole[1 - k].trim_end());
        assert_ne!(parts[k], whole[k]);
        std::fs::write(&path, text).unwrap();
    }
    assert_eq!(run(dir, &line).status.code(), Some(0));
}

fn run(dir: &Path, line: &str) -> std::process::Output {
    // A shell needs quotes around a column like `margin(Cm_q)`; no word that
    // the page quotes holds a space.
    let words = line.split_whitespace();
    let words: Vec<&str> = words.map(|w| w.trim_matches('"')).collect();
    assert_eq!(words[0], "volar", "{line}");
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(&words[1..])
        .output()
        .unwrap()
}

/// T3426: the page's two slowest commands, which read the samples alone and
/// whose files no other command reads: they run beside the others.
const SLOW: [&str; 2] = [
    "volar locus b737.avl --cg 64:72:5 --crossings",
    "volar stall dropped-wing/wing.avl --alpha 0:28:57 --autorotation -o dropped-wing.csv",
];

/// What each of the page's commands gave, by its line.
///
/// Sorted, so that a search through it finds the same line on every run
/// (T4013): a `HashMap`'s order changes from run to run.
type Ran = std::collections::BTreeMap<String, std::process::Output>;

#[test]
fn every_recipe_runs() {
    // Windows checks text files out with CRLF line ends.
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let list = recipes(&page);
    assert_eq!(list.len(), 224);
    let dir = sample_copy();
    // T948: the replay recipe's keystrokes.
    std::fs::copy(
        workspace_root().join("tests/data/operxfail/plane-xfail.keys"),
        dir.join("plane-xfail.keys"),
    )
    .unwrap();
    // T1536: the --check recipe's keystrokes and AVL's log.
    for f in ["plane-w.keys", "plane-w.log"] {
        std::fs::copy(
            workspace_root().join("tests/data/modew").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    // T1103: the polar recipe's run case, side file and polars.
    for f in [
        "section.run",
        "section.polars",
        "root.csv",
        "tip.csv",
        "stall.polars",
        "stall.csv",
        // T3477: the polar that ends past its stall.
        "deep.polars",
        "deep.csv",
        "plane-switches.keys",
        "plane-switches-la.keys",
    ] {
        std::fs::copy(
            workspace_root().join("tests/data/polars").join(f),
            dir.join(f),
        )
        .unwrap();
    }
    // T1119: the listings recipe's copy of test.avl with its run case
    // beside it, and the side file.
    std::fs::copy(dir.join("test.avl"), dir.join("test-polars.avl")).unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.run"),
        dir.join("test-polars.run"),
    )
    .unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.polars"),
        dir.join("wing-stab.polars"),
    )
    .unwrap();
    // T1167: `volar polars` reads the side file beside the .avl file.
    std::fs::copy(dir.join("wing-stab.polars"), dir.join("test-polars.polars")).unwrap();
    // T1215: test-polars.avl with a design variable on the wing tip.
    // Windows checks the samples out with CRLF line ends.
    let avl = std::fs::read_to_string(dir.join("test-polars.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    let tip = "0.2     5.0    1.0     0.6     0.0   0          0\n";
    assert_eq!(avl.matches(tip).count(), 1);
    std::fs::write(
        dir.join("test-design.avl"),
        avl.replace(tip, &format!("{tip}DESIGN\ntwist 1.0\n")),
    )
    .unwrap();
    for ext in ["run", "polars"] {
        std::fs::copy(
            dir.join(format!("test-polars.{ext}")),
            dir.join(format!("test-design.{ext}")),
        )
        .unwrap();
    }
    // T1365: the b737 drag-rise recipe's side file (not b737.polars: a
    // side file beside b737.avl would join its `volar check` report).
    std::fs::copy(
        workspace_root().join("tests/data/polars-b737/b737.polars"),
        dir.join("b737-wing.polars"),
    )
    .unwrap();
    // T4005: the glider whose polars change with the Reynolds number.
    std::fs::copy(dir.join("test.avl"), dir.join("glider.avl")).unwrap();
    for f in ["glider.run", "glider.polars", "glider.csv"] {
        let from = workspace_root().join("tests/data/recipes").join(f);
        std::fs::copy(from, dir.join(f)).unwrap();
    }
    // T3403: the wing that keeps rolling past its stall.
    let from = workspace_root().join("tests/data/dropped-wing");
    std::fs::create_dir(dir.join("dropped-wing")).unwrap();
    for f in ["wing.avl", "wing.run", "wing.polars", "polar.csv"] {
        std::fs::copy(from.join(f), dir.join("dropped-wing").join(f)).unwrap();
    }
    // T3673: the wing with a polar for each flap setting.
    let from = workspace_root().join("tests/data/flap-tables");
    std::fs::create_dir(dir.join("flap-wing")).unwrap();
    for f in std::fs::read_dir(from).unwrap() {
        let f = f.unwrap();
        std::fs::copy(f.path(), dir.join("flap-wing").join(f.file_name())).unwrap();
    }
    // T2591: the trimmed polar's sweep file, the one the page shows.
    let sweep =
        std::fs::read_to_string(workspace_root().join("tests/data/recipes/trimmed-polar.toml"))
            .unwrap();
    assert!(page.contains(&format!("```toml\n{sweep}```\n")));
    std::fs::write(dir.join("trimmed-polar.toml"), sweep).unwrap();
    // T2600: the flap settings' polars.
    let sweep =
        std::fs::read_to_string(workspace_root().join("tests/data/recipes/flap-polars.toml"))
            .unwrap()
            .replace("\r\n", "\n");
    assert!(page.contains(&format!("```toml\n{sweep}```\n")));
    std::fs::write(dir.join("flap-polars.toml"), sweep).unwrap();
    // T2603: the dimensions that cut the trimmed drag.
    let sweep =
        std::fs::read_to_string(workspace_root().join("tests/data/recipes/drag-dimensions.toml"))
            .unwrap()
            .replace("\r\n", "\n");
    assert!(page.contains(&format!("```toml\n{sweep}```\n")));
    std::fs::write(dir.join("drag-dimensions.toml"), sweep).unwrap();
    // T2619: the strongest dimension's sweep.
    let sweep = std::fs::read_to_string(workspace_root().join("tests/data/recipes/wing-span.toml"))
        .unwrap()
        .replace("\r\n", "\n");
    assert!(page.contains(&format!("```toml\n{sweep}```\n")));
    std::fs::write(dir.join("wing-span.toml"), sweep).unwrap();
    // T2688: the straight wing, its run case and the sweep of its tip.
    for (f, kind) in [
        ("swept-wing.avl", "text"),
        ("swept-wing.run", "text"),
        ("sweep-angle.toml", "toml"),
        // T3282: the height of the fin.
        ("fin-height.toml", "toml"),
        // T3312: the static margin.
        ("static-margin.toml", "toml"),
        // T3301: the elevator at 1 g and at 2 g.
        ("maneuver.toml", "toml"),
        // T3776: the damping that must stay.
        ("damping-margin.toml", "toml"),
        // T3394: a design variable, and its angles.
        ("tip-twist.toml", "toml"),
        ("tip-angles.toml", "toml"),
        // T3962: what the twist spares the spar.
        ("tip-bending.toml", "toml"),
        // T3673: the stall margin with the flap.
        ("flap-stall.toml", "toml"),
    ] {
        let text = std::fs::read_to_string(workspace_root().join("tests/data/recipes").join(f))
            .unwrap()
            .replace("\r\n", "\n");
        assert!(page.contains(&format!("```{kind}\n{text}```\n")), "{f}");
        std::fs::write(dir.join(f), text).unwrap();
    }
    swept_wing(&dir, "swept-wing-28", 2.8);
    // The side files and keystrokes shown on the page are the ones used.
    // (Not test.polars: a side file beside test.avl would join its
    // `volar check` report, T1132.)
    for f in [
        "section.polars",
        "plane-switches.keys",
        "plane-switches-la.keys",
        "wing-stab.polars",
        "b737-wing.polars",
    ] {
        let shown = std::fs::read_to_string(dir.join(f)).unwrap();
        assert!(page.contains(&format!("```text\n{shown}```\n")), "{f}");
    }
    let mut shown = 0;
    let mut quiet = 0;
    let mut checked = 0;
    // T3426: the commands in the page's order, but the slow ones on threads.
    let mut ran = Ran::new();
    std::thread::scope(|s| {
        let slow = SLOW.map(|line| (line, s.spawn(|| run(&dir, line))));
        let others = list.iter().filter(|(l, _)| !SLOW.contains(&&**l));
        for (line, _) in others {
            ran.insert(line.clone(), run(&dir, line));
        }
        for (line, out) in slow {
            assert!(list.iter().any(|(l, _)| l == line), "{line}");
            ran.insert(line.to_string(), out.join().unwrap());
        }
    });
    for (line, want) in &list {
        let out = &ran[line];
        assert_eq!(
            out.status.code(),
            Some(0),
            "{line}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        // T1520: the quiet recipes.
        let words: Vec<&str> = line.split_whitespace().collect();
        // T1536: the check recipe passes with its numbers let through.
        if words.contains(&"--check") && words.contains(&"--round-off") {
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(
                err.contains("the text matches AVL's log (1 top-level command, apart from ")
                    && err.contains(" round-off or mode-shape numbers)"),
                "{line}: {err}"
            );
            checked += 1;
        }
        if words.contains(&"-q") {
            assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{line}");
            if words.contains(&"--json") {
                let _: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            }
            quiet += 1;
        }
        if !want.is_empty() {
            // Windows prints the folder's separator as a backslash.
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).replace('\\', "/"),
                *want,
                "{line}"
            );
            shown += 1;
        }
    }
    assert_eq!(shown, 6);
    assert_eq!(quiet, 10);
    options_shown_once(&ran, &page, &dir);
    assert_eq!(checked, 1);
    // T2591: every point of the trimmed polar flies at its CL, with the
    // elevator that balances it there.
    let polar = std::fs::read_to_string(dir.join("trimmed-polar.csv")).unwrap();
    let polar = volar_aero::sweep::read_sweep_file_csv(&polar).unwrap();
    assert_eq!(polar.parameters, ["target(CL)"]);
    assert_eq!(
        polar.outputs,
        [
            "CL",
            "CD",
            "CDff",
            "e",
            "iterations",
            "trim(alpha)",
            "trim(aileron)",
            "trim(elevator)",
            "trim(rudder)"
        ]
    );
    assert_eq!(polar.rows.len(), 10);
    let column = |k: usize| -> Vec<f64> {
        let row = |r: &volar_aero::sweep::SweepFileRow| r.result.as_ref().unwrap()[k];
        polar.rows.iter().map(row).collect()
    };
    for (k, (row, cl)) in polar.rows.iter().zip(column(0)).enumerate() {
        assert!((row.values[0] - (k + 1) as f64 / 10.0).abs() < 1e-15);
        assert!((cl - row.values[0]).abs() < 1e-9, "{cl}");
    }
    // Alpha rises and the elevator goes trailing edge up with lift, steadily.
    assert!(column(5).windows(2).all(|w| w[1] > w[0]));
    assert!(column(7).windows(2).all(|w| w[1] < w[0]));
    three_checks(&page, &ran);
    flap_polars(&page, &dir);
    drag_dimensions(&page, &dir);
    strongest_dimension(&page, &dir);
    least_sweep_angle(&page, &dir);
    stall_margin_of_flaps(&page, &dir);
    fin_height(&page, &dir);
    tip_twist(&page, &dir);
    tip_bending(&page, &dir);
    dropped_wing(&page, &dir, &ran);
    ailerons_past_stall(&page, &dir);
    held_lift(&page, &dir);
    approach_speed(&page, &ran);
    neutral_point_without_cores(&page, &dir, &ran);
    far_past_the_stall(&page, &dir, &ran);
    aft_center_of_gravity(&page, &dir, &ran);
    elevator_per_g(&page, &dir, &ran);
    lost_damping(&page, &dir, &ran);
    yaw_damper(&page, &dir);
    beam_loads(&dir);
    build_job(&page, &dir);
    // T1215: the twist changes the strips' polars of the same sweep.
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
    let (plain, twisted) = (
        read("test-strip-polars.csv"),
        read("test-design-polars.csv"),
    );
    assert_eq!(plain.lines().count(), twisted.lines().count());
    assert_ne!(plain, twisted);
    // T1260: the loads with the twist, one line per load after the header.
    let loads = read("test-design-loads.csv");
    assert_eq!(loads.lines().next(), Some(volar_aero::loads::CSV_HEADER));
    assert!(loads.lines().count() > 1);
    // T1268: the summed loads name each kind present, then the total
    // (T1271: with the polars, the section couples' line too).
    let out = run(
        &dir,
        "volar loads test-polars.avl --polars wing-stab.polars --resultant -o test-loads-again.csv",
    );
    let kinds: Vec<String> = String::from_utf8(out.stderr)
        .unwrap()
        .lines()
        .filter_map(|l| l.strip_prefix("volar loads: case 1: "))
        .map(|l| l.split(' ').next().unwrap().to_string())
        .collect();
    // T1301: then the total as coefficients.
    assert_eq!(
        kinds,
        ["surface", "viscous", "couple", "total", "coefficients"]
    );
    // T1263: the run file's cases with the twist set.
    let cases: serde_json::Value = serde_json::from_str(&read("test-design-run.json")).unwrap();
    assert!(!cases["cases"].as_array().unwrap().is_empty());
    for file in [
        "plane-cl.json",
        "alpha-4.json",
        "cases.json",
        "supra-eig.txt",
        "b737-loads.csv",
        "loads/vanilla_case5.csv",
        "frames/plane_mode8.csv",
        "carpet.csv",
        "mach.csv",
        "carpet-fast.csv",
        "pitch.csv",
        "designs.csv",
        "carpet.json",
        "pitch-derivatives.csv",
        "section-polars.txt",
        "section-polar.csv",
        "test-loads.csv",
        "test-strip-polars.csv",
        "section-clamps.json",
        "test-strip-polars-20.csv",
        "test-root-tip.csv",
        "test-flap.csv",
        "test-polars.json",
        "vanilla-loads.json",
        "test-beam.csv",
    ] {
        assert!(dir.join(file).is_file(), "{file}");
    }
    // T1114: the polar grid's rows are the polar solves': its CD column
    // differs from the CDCL grid's at every state.
    let polar = std::fs::read_to_string(dir.join("section-polar.csv")).unwrap();
    let plain = run(
        &dir,
        "volar grid testcdcl-section.avl --run section.run --vary alpha=-2:10:7",
    );
    let plain = String::from_utf8(plain.stdout).unwrap();
    let cd = |t: &str| -> Vec<String> {
        let mut lines = t.lines();
        let k = lines
            .next()
            .unwrap()
            .split(',')
            .position(|h| h == "CD")
            .unwrap();
        lines
            .map(|l| l.split(',').nth(k).unwrap().to_string())
            .collect()
    };
    let (a, b) = (cd(&polar), cd(&plain));
    assert_eq!(a.len(), 7);
    assert!(a.iter().zip(&b).all(|(x, y)| x != y), "{a:?} {b:?}");
    // T1119: the trimmed elevator the page names, with and without the
    // polars.
    let elevator = |line: &str| {
        let out = String::from_utf8(run(&dir, line).stdout).unwrap();
        let row = out
            .lines()
            .find(|l| l.trim_start().starts_with("elevator"))
            .unwrap()
            .to_string();
        row.split_whitespace().nth(2).unwrap().to_string()
    };
    assert_eq!(
        elevator("volar hinge test-polars.avl --polars wing-stab.polars"),
        "10.90"
    );
    assert_eq!(elevator("volar hinge test-polars.avl"), "9.286");
    // T1167: the strip polar sweep holds every strip at each of the three
    // alphas, in order.
    let csv = std::fs::read_to_string(dir.join("test-strip-polars.csv")).unwrap();
    let mut lines = csv.lines();
    assert_eq!(
        lines.next(),
        Some("strip,re,mach,alpha,cl,cd,cm,table_cd,table_cm")
    );
    let alphas: Vec<&str> = lines.map(|l| l.split(',').nth(3).unwrap()).collect();
    assert_eq!(alphas.len() % 3, 0);
    let strips = alphas.len() / 3;
    assert!(strips > 0);
    for (k, a) in alphas.iter().enumerate() {
        assert_eq!(*a, ["0", "4", "8"][k % 3], "row {k}");
    }
    // T1175: the grid's states up to 6 degrees have no clamped strips,
    // the higher ones (14, 22, 30 degrees) do, as the page says; `volar
    // polars` notes the strips on stderr.
    let grid: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("section-clamps.json")).unwrap())
            .unwrap();
    let counts: Vec<usize> = grid["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["clamped"].as_array().unwrap().len())
        .collect();
    assert_eq!(counts.len(), 5);
    assert!(counts[..2].iter().all(|&n| n == 0), "{counts:?}");
    assert!(counts[2..].iter().all(|&n| n > 0), "{counts:?}");
    let out = run(
        &dir,
        "volar polars test-polars.avl --alpha 0,20 -o test-strip-polars-21.csv",
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.lines().any(|l| l.starts_with(
            "volar polars: warning: run case 1 of test-polars.avl at alpha 20: section polars read past their tables' edges (lift coefficient on strips"
        )),
        "{err}"
    );
    // T1204: the root and tip rows are the full sweep's rows of strips 1
    // and 12, three alphas each; the JSON's numbers are the CSV's.
    let full = std::fs::read_to_string(dir.join("test-strip-polars.csv")).unwrap();
    let picked = std::fs::read_to_string(dir.join("test-root-tip.csv")).unwrap();
    let rows_of = |j: &str| -> Vec<&str> {
        full.lines()
            .skip(1)
            .filter(|l| l.split(',').next() == Some(j))
            .collect()
    };
    let mut want = vec![full.lines().next().unwrap()];
    want.extend(rows_of("1"));
    want.extend(rows_of("12"));
    assert_eq!(picked.lines().collect::<Vec<_>>(), want);
    assert_eq!(want.len(), 7);
    let flap = std::fs::read_to_string(dir.join("test-flap.csv")).unwrap();
    assert!(
        flap.lines()
            .skip(1)
            .all(|l| l.split(',').nth(2) == Some("0.2"))
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("test-polars.json")).unwrap())
            .unwrap();
    assert_eq!(json["polars"], "wing-stab.polars");
    assert_eq!(json["alphas"].as_array().unwrap().len(), 3);
    // T1212: the loads JSON holds the CSV's loads of run case 5.
    let loads: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("vanilla-loads.json")).unwrap())
            .unwrap();
    assert_eq!(loads["case"], 5);
    let csv = std::fs::read_to_string(dir.join("loads/vanilla_case5.csv")).unwrap();
    assert_eq!(
        loads["loads"].as_array().unwrap().len(),
        csv.lines().count() - 1
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_reader() {
    let page = "text\n```console\n$ volar a\nout 1\nout 2\n$ volar b\n```\n```sh\n$ no\n```\n";
    assert_eq!(
        recipes(page),
        [
            ("volar a".to_string(), "out 1\nout 2\n".to_string()),
            ("volar b".to_string(), String::new()),
        ]
    );
}

/// T1209: every subcommand docs/cli.md lists with a `--polars` option has
/// a recipe that uses it (`volar polars` reads the side file beside the
/// .avl file, so any of its recipes counts).
#[test]
fn every_polars_subcommand_has_a_recipe() {
    let cli = volar_testdata::doc_text("docs/cli.md");
    let mut current = String::new();
    let mut with = Vec::new();
    for line in cli.lines() {
        if let Some(h) = line.strip_prefix("## `volar ") {
            current = h.trim_end_matches('`').to_string();
        } else if line.starts_with("| `--polars` |") {
            with.push(current.clone());
        }
    }
    assert!(with.len() >= 10, "{with:?}");
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let list = recipes(&page);
    for sub in &with {
        let head = format!("volar {sub} ");
        assert!(
            list.iter().any(|(line, _)| line.starts_with(&head)
                && (sub == "polars" || line.contains(" --polars "))),
            "no --polars recipe for volar {sub}"
        );
    }
}

/// T1395: the numbers the JSON plot recipe quotes: theta after 1 s of the
/// elevator step and the third eigenvalue at speed 30, to the
/// printed digits.
#[test]
fn json_plot_recipe_numbers() {
    let dir = std::env::temp_dir().join(format!(
        "volar-cli-recipes-json-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(runs_dir().join("test.avl"), dir.join("test-polars.avl")).unwrap();
    std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
    std::fs::copy(
        workspace_root().join("tests/data/polars/test.run"),
        dir.join("test-polars.run"),
    )
    .unwrap();
    let json = |line: &str| -> serde_json::Value {
        let out = run(&dir, line);
        assert_eq!(out.status.code(), Some(0), "{line}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let r = json("volar response test-polars.avl --control elevator --step 1 --time 1 --json -q");
    let t = r["series"]["t"].as_array().unwrap();
    assert_eq!(t.last().unwrap().as_f64(), Some(1.0));
    let theta = r["series"]["theta"].as_array().unwrap().last().unwrap();
    assert_eq!(format!("{:.4}", theta.as_f64().unwrap()), "-0.0865");
    let l = json("volar locus test-polars.avl --speed 20:40:3 --json -q");
    assert_eq!(l["series"]["velocity"][1].as_f64(), Some(30.0));
    assert_eq!(
        format!("{:.2}", l["series"]["re5"][1].as_f64().unwrap()),
        "-86.36"
    );
    assert_eq!(
        format!("{:.2}", l["series"]["im5"][1].as_f64().unwrap()),
        "0.00"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// T1411: every `tools/...` path docs/cli-recipes.md names exists, and the
/// JSON plot recipe names tools/plot/plot_json.py with a response and a
/// locus command line.
#[test]
fn recipe_tools_paths_exist() {
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let mut paths: Vec<&str> = Vec::new();
    for (k, _) in page.match_indices("tools/") {
        if k > 0 && page.as_bytes()[k - 1].is_ascii_alphanumeric() {
            continue;
        }
        let end = page[k..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || "/_.-".contains(c)))
            .map_or(page.len(), |e| k + e);
        paths.push(page[k..end].trim_end_matches('.'));
    }
    assert!(paths.contains(&"tools/plot/plot_json.py"), "{paths:?}");
    for p in &paths {
        assert!(workspace_root().join(p).exists(), "{p} is missing");
    }
    let runs = |args: &str| {
        page.lines()
            .any(|l| l == format!("python3 tools/plot/plot_json.py {args}"))
    };
    assert!(runs("r.json theta q") && runs("l.json"));
    assert!(page.contains("--json -q > r.json") && page.contains("--json -q > l.json"));
}

/// T1414, T2762: each plot script's usage text shows the same command
/// lines, in the same order, as docs/cli-recipes.md's plot block of it (the
/// ```text block that runs the script), `--save` among them.
#[test]
fn plot_script_usage_matches_the_recipe() {
    for script in ["plot_json.py", "plot_modes_locus.py"] {
        usage_matches_the_recipe(script);
    }
}

fn usage_matches_the_recipe(script: &str) {
    let script = format!("tools/plot/{script}");
    let read = |rel: &str| {
        std::fs::read_to_string(workspace_root().join(rel))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let page = read("docs/cli-recipes.md");
    let block: Vec<&str> = page
        .split("```text\n")
        .skip(1)
        .map(|b| &b[..b.find("```").unwrap()])
        .find(|b| b.contains(&script))
        .expect("the plot block")
        .lines()
        .collect();
    let script = read(&script);
    let doc = &script[..script[3..].find("\"\"\"\n").unwrap()];
    let usage: Vec<&str> = doc
        .lines()
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| l.starts_with("volar ") || l.starts_with("python3 "))
        .collect();
    assert_eq!(usage, block);
    assert!(block.iter().any(|l| l.contains(" --save ")));
}

/// T2600: the flap polars' table on the page is the CSV's (for each CL the
/// flap setting with the least CD, that CD and the one at no flap), and
/// three points equal `volar trim --json` bit for bit.
fn flap_polars(page: &str, dir: &Path) {
    let csv = std::fs::read_to_string(dir.join("flap-polars.csv")).unwrap();
    let t = volar_aero::sweep::read_sweep_file_csv(&csv).unwrap();
    assert_eq!(t.parameters, ["flap", "target(CL)"]);
    assert_eq!(t.outputs[..4], ["CL", "CD", "CDff", "e"]);
    assert_eq!(t.rows.len(), 20);
    let cd = |r: &volar_aero::sweep::SweepFileRow| r.result.as_ref().unwrap()[1];
    let line = "volar sweep --summary flap-polars.csv --best CD --per CL";
    assert!(page.contains(&format!("$ {line}\n")));
    let out = run(dir, line);
    let found = volar_aero::sweep::read_sweep_file_csv(&String::from_utf8(out.stdout).unwrap())
        .unwrap()
        .rows;
    assert_eq!(found.len(), 5);
    for cl in [0.2, 0.4, 0.6, 0.8, 1.0] {
        let rows: Vec<_> = t.rows.iter().filter(|r| r.values[1] == cl).collect();
        assert_eq!(rows.len(), 4);
        let best = rows.iter().min_by(|a, b| cd(a).total_cmp(&cd(b))).unwrap();
        let none = rows.iter().find(|r| r.values[0] == 0.0).unwrap();
        let line = format!(
            "| {cl} | {} | {:.6} | {:.6} |\n",
            best.values[0],
            cd(best),
            cd(none)
        );
        assert!(page.contains(&line), "{line}");
        // T2601: `--best` finds the same row.
        let same = |r: &&volar_aero::sweep::SweepFileRow| {
            r.values == best.values && r.result == best.result
        };
        assert_eq!(found.iter().filter(same).count(), 1, "{cl}");
        // The rest of CD is the run case's CDo, the same at every point.
        for r in rows {
            let v = r.result.as_ref().unwrap();
            assert!((v[1] - v[2] - 0.015).abs() < 1.5e-3, "{v:?}");
        }
    }
    for k in [0, 11, 19] {
        let (flap, cl) = (t.rows[k].values[0], t.rows[k].values[1]);
        let out = run(
            dir,
            &format!("volar trim supra.avl --case 2 --cl {cl} --control=flap={flap} --json"),
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let totals = &v["cases"][0]["totals"];
        let got = t.rows[k].result.as_ref().unwrap();
        for (name, x) in [("CL", got[0]), ("CD", got[1])] {
            let want = totals[name].as_f64().unwrap_or_else(|| panic!("{totals}"));
            assert_eq!(x.to_bits(), want.to_bits(), "row {k} {name}: {x} {want}");
        }
    }
    // T3283: between the settings, and a sweep in steps of 0.05 about each.
    let line = "volar sweep --summary flap-polars.csv --best CD --per CL --between";
    let out = run(dir, line);
    let text = String::from_utf8(out.stdout).unwrap();
    let flaps: Vec<f64> = (text.lines().skip(1))
        .map(|l| l.split(',').nth(1).unwrap().parse().unwrap())
        .collect();
    assert_eq!((flaps.len(), flaps[0], flaps[4]), (5, -3.0, 6.0));
    let notes = String::from_utf8(out.stderr).unwrap();
    assert_eq!(notes.matches("at an end of `flap`").count(), 2, "{notes}");
    let sweep = std::fs::read_to_string(dir.join("flap-polars.toml")).unwrap();
    let mut fine = Vec::new();
    for (flap, cl) in flaps[1..4].iter().zip([0.4, 0.6, 0.8]) {
        let near = 20.0 * flap;
        let steps: Vec<String> = (-3..=3)
            .map(|k| ((near.round() + f64::from(k)) / 20.0).to_string())
            .collect();
        let text = sweep
            .replace("[-3, 0, 3, 6]", &format!("[{}]", steps.join(", ")))
            .replace("[0.2, 0.4, 0.6, 0.8, 1]", &format!("[{cl}]"));
        std::fs::write(dir.join("flap-fine.toml"), text).unwrap();
        let made = run(dir, "volar sweep flap-fine.toml -o flap-fine.csv --force");
        assert!(made.status.success(), "{made:?}");
        let out = run(dir, "volar sweep --summary flap-fine.csv --best CD");
        let best = String::from_utf8(out.stdout).unwrap();
        let best = best.lines().nth(1).unwrap().split(',').next().unwrap();
        let least: f64 = best.parse().unwrap();
        assert!((flap - least).abs() < 0.03, "{flap} {least}");
        fine.push(least);
    }
    let said = format!(
        "It gives {:.2}, {:.2} and {:.2} degrees at the three lift coefficients in the\n\
         middle, and a sweep in steps of 0.05 degrees finds the least drag at {}, {}\nand {}.",
        flaps[1], flaps[2], flaps[3], fine[0], fine[1], fine[2]
    );
    assert!(page.contains(&said), "{said}");
    // T3811: the lift without elevator at no flap, here and in finer steps.
    let line = "volar sweep --summary flap-polars.csv --where \"flap=0\" \
                --first \"trim(elevator)=0\" --between";
    assert!(page.contains(&format!("$ {line}\n")));
    let steps: Vec<String> = (0..=20)
        .map(|k| (0.4 + 0.005 * f64::from(k)).to_string())
        .collect();
    let text = sweep.replace("[-3, 0, 3, 6]", "[0]").replace(
        "[0.2, 0.4, 0.6, 0.8, 1]",
        &format!("[{}]", steps.join(", ")),
    );
    std::fs::write(dir.join("flap-fine.toml"), text).unwrap();
    let made = run(dir, "volar sweep flap-fine.toml -o flap-fine.csv --force");
    assert!(made.status.success(), "{made:?}");
    let level = |csv: &str, more: &[&str]| -> f64 {
        let out = Command::new(env!("CARGO_BIN_EXE_volar"))
            .current_dir(dir)
            .args(["sweep", "--summary", csv, "--first=trim(elevator)=0"])
            .arg("--between")
            .args(more)
            .output()
            .unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let row = text.lines().nth(1).unwrap_or_else(|| panic!("{text}"));
        row.split(',').next().unwrap().parse().unwrap()
    };
    let said = format!(
        "It gives {:.2}, and a sweep in steps of 0.005 gives {:.2}.\n",
        level("flap-polars.csv", &["--where=flap=0"]),
        level("flap-fine.csv", &[])
    );
    assert!(page.contains(&said), "{said}");
}

/// T2603: the page's table of drag sensitivities is the CSV's, so are the
/// numbers in the text below it, and the tail arm's derivative at CL = 1 is
/// the difference of two `volar trim` runs on edited files.
fn drag_dimensions(page: &str, dir: &Path) {
    let csv = std::fs::read_to_string(dir.join("drag-dimensions.csv")).unwrap();
    let t = volar_aero::sweep::read_sweep_file_csv(&csv).unwrap();
    assert_eq!(t.parameters, ["target(CL)"]);
    let cell = |k: usize, name: &str| {
        let at = t.outputs.iter().position(|o| o == name).unwrap();
        t.rows[k].result.as_ref().unwrap()[at]
    };
    let cl = [0.4, 0.7, 1.0];
    assert_eq!(t.rows.len(), cl.len());
    for (k, cl) in cl.into_iter().enumerate() {
        assert_eq!(t.rows[k].values, [cl]);
        let d = |path: &str| 1e6 * cell(k, &format!("d(CD)/d({path})"));
        let (chord, arm, angle) = (
            d("Outer Wing.section5.chord"),
            d("Stab.translate_x"),
            d("Stab.angle"),
        );
        let line = format!("| {cl} | {chord:.3} | {arm:.3} | {angle:.3} |\n");
        assert!(page.contains(&line), "{line}");
        // The elevator gives back what the tail angle adds, and the lift
        // stays the target.
        let elevator = cell(k, "d(trim(elevator))/d(Stab.angle)");
        assert!((elevator + 1.01).abs() < 0.005, "{elevator}");
        assert!(cell(k, "d(CL)/d(Stab.translate_x)").abs() < 1e-9);
    }
    let arm = 1e6 * cell(2, "d(CD)/d(Stab.translate_x)");
    let chord = 1e6 * cell(2, "d(CD)/d(Outer Wing.section5.chord)");
    assert_eq!(
        (format!("{:.0}", -10.0 * arm), format!("{:.0}", -chord)),
        ("29".into(), "11".into())
    );

    let text = std::fs::read_to_string(dir.join("supra.avl"))
        .unwrap()
        .replace("\r\n", "\n");
    for ext in ["run", "mass"] {
        std::fs::copy(
            dir.join(format!("supra.{ext}")),
            dir.join(format!("supra-edit.{ext}")),
        )
        .unwrap();
    }
    let trimmed_cd = |old: &str, new: &str| {
        assert_eq!(text.matches(old).count(), 1, "{old}");
        std::fs::write(dir.join("supra-edit.avl"), text.replace(old, new)).unwrap();
        let out = run(dir, "volar trim supra-edit.avl --case 2 --cl 1 --json");
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        v["cases"][0]["totals"]["CD"].as_f64().unwrap()
    };
    let tail = "\n37.5 0.0  2.1";
    let cd = |x: f64| trimmed_cd(tail, &format!("\n{x} 0.0  2.1"));
    // The page's two large changes.
    let base = cd(37.5);
    assert_eq!(base.to_bits(), cell(2, "CD").to_bits());
    let tip = trimmed_cd("35.50        2.3 ", "35.50        3.3 ");
    let saved = |cd: f64| format!("{:.0}", 1e6 * (base - cd));
    assert_eq!((saved(cd(47.5)), saved(tip)), ("18".into(), "13".into()));
    // The same step as the sweep's, 1e-4 of the value.
    let (up, down) = (37.5 + 37.5e-4, 37.5 - 37.5e-4);
    let want = cd(up) - cd(down);
    let got = cell(2, "d(CD)/d(Stab.translate_x)") * (up - down);
    assert!(want.abs() > 1e-8, "{want}");
    assert!((got - want).abs() < 1e-14, "{got} {want}");
}

/// T2619: the ranking's rows and the span sweep's changes are the page's,
/// and the sweep's two rows beside the file's own span give the ranking's
/// slope back within the curvature a 1 % step leaves.
fn strongest_dimension(page: &str, dir: &Path) {
    let csv = std::fs::read_to_string(dir.join("strongest.csv")).unwrap();
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("path,value,step,d(CD),bound(CD),error"));
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.len(), 5);
    let number = |s: &str| s.parse::<f64>().unwrap();
    let percents: Vec<f64> = rows
        .iter()
        .map(|r| 1e4 * number(r[3]) * number(r[1]))
        .collect();
    let table: String = rows
        .iter()
        .zip(&percents)
        .map(|(r, p)| format!("| `{}` | {} | {p:.1} |\n", r[0], r[1]))
        .collect();
    assert!(page.contains(&table), "{table}");
    assert!(
        percents.windows(2).all(|p| p[0].abs() > p[1].abs()),
        "{percents:?}"
    );

    let csv = std::fs::read_to_string(dir.join("wing-span.csv")).unwrap();
    let t = volar_aero::sweep::read_sweep_file_csv(&csv).unwrap();
    let at = t.outputs.iter().position(|o| o == "CD").unwrap();
    let cd: Vec<f64> = t
        .rows
        .iter()
        .map(|r| r.result.as_ref().unwrap()[at])
        .collect();
    let slope = number(rows[0][3]);
    // "-0.0" reads as "0.0" on the page.
    let millionths = |x: f64| format!("{:.1}", 1e6 * x + 0.0);
    let mut table = String::new();
    for (r, cd_at) in t.rows.iter().zip(&cd) {
        let scale = r.values[0];
        let (change, promise) = (millionths(cd_at - cd[1]), millionths(slope * (scale - 1.0)));
        table += &format!("| {scale} | {cd_at:.6} | {change} | {promise} |\n");
    }
    assert!(page.contains(&table), "{table}");
    let one = (cd[2] - cd[1]) / (0.01 * slope);
    let ten = (cd[4] - cd[1]) / (0.1 * slope);
    assert!((one - 1.0).abs() < 0.02, "{one}");
    assert_eq!(format!("{:.0}", 100.0 * ten), "87");
    let central = (cd[2] - cd[0]) / 0.02;
    assert!((central / slope - 1.0).abs() < 3e-4, "{central} {slope}");
}

/// T2688: writes swept-wing.avl with its tip leading edge at `xle`, and its
/// run file, as NAME.avl and NAME.run.
fn swept_wing(dir: &Path, name: &str, xle: f64) {
    let avl = std::fs::read_to_string(dir.join("swept-wing.avl")).unwrap();
    let tip = "SECTION\n0 5 0 1 0\n";
    assert_eq!(avl.matches(tip).count(), 1);
    std::fs::write(
        dir.join(format!("{name}.avl")),
        avl.replace(tip, &format!("SECTION\n{xle} 5 0 1 0\n")),
    )
    .unwrap();
    std::fs::copy(dir.join("swept-wing.run"), dir.join(format!("{name}.run"))).unwrap();
}

/// T3307: the most aft center of gravity of the b737 by its modes is the
/// neutral point of the airplane trimmed there, and the page's numbers are
/// those that the two commands print.
fn aft_center_of_gravity(page: &str, dir: &Path, ran: &Ran) {
    let said = |line: &str| {
        let out = run(dir, line);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    // The number after `key` in the one line of `text` that has it, and that line.
    let number = |text: &str, key: &str| -> (f64, String) {
        let lines: Vec<&str> = text.lines().filter(|l| l.contains(key)).collect();
        let [line] = lines[..] else {
            panic!("{key}: {lines:?}")
        };
        let after = line.split_once(key).unwrap().1.trim_start();
        let word = after.split([' ', ',']).next().unwrap();
        (word.parse().unwrap(), format!("```text\n{line}\n```\n"))
    };
    let (own, line) = number(&said("volar derivs b737.avl"), "Xnp =");
    assert!(page.contains(&line), "{line}");
    let locus = &ran["volar locus b737.avl --cg 64:72:5 --crossings"].stdout;
    let locus = String::from_utf8(locus.clone()).unwrap();
    let (last, line) = number(&locus, "turns unstable at X_cg");
    assert!(page.contains(&line), "{line}");
    let rows = (locus.lines().filter(|l| !l.starts_with('#')))
        .map(|l| l.split_whitespace().next().unwrap().parse::<f64>().unwrap());
    assert_eq!(rows.collect::<Vec<_>>(), [64., 66., 68., 70., 72.]);
    // T3164: and docs/dynamics.md's words on where its modes part and join.
    let met: Vec<(&str, String)> = (locus.lines())
        .filter_map(|l| l.strip_prefix("# ")?.split_once(" at X_cg "))
        .filter(|(what, _)| what.contains("two real modes"))
        .map(|(what, l)| (what, l.split(',').next().unwrap().parse::<f64>().unwrap()))
        .map(|(what, x)| (what, format!("{x:.2}")))
        .collect();
    let [(short, a), (phugoid, b), (joined, c)] = &met[..] else {
        panic!("{met:?}")
    };
    assert!(short.starts_with("the short period parts"), "{short}");
    assert!(phugoid.starts_with("the phugoid parts"), "{phugoid}");
    let want = "two real modes, short period and phugoid, join as the phugoid";
    assert_eq!(*joined, want);
    let dynamics = volar_testdata::doc_text("docs/dynamics.md");
    let dynamics = dynamics.split_whitespace().collect::<Vec<_>>().join(" ");
    let words = format!(
        "the short period parts at {a}, just ahead of the neutral point, the phugoid at {b}, and \
         at {c} one real root of each join as a new, slow oscillation"
    );
    assert!(dynamics.contains(&words), "{words}");

    // The room behind the .run file's place, also in parts of Cref.
    let case = std::fs::read_to_string(dir.join("b737.run")).unwrap();
    let (x_cg, _) = number(&case, "X_cg      =");
    let room = last - x_cg;
    for words in [
        format!("at {x_cg:.2}\nfeet, so it can go aft by {room:.2} feet, a quarter of the 11 feet"),
        format!("are {:.3} feet apart", own - last),
        format!("place found, `volar derivs` says {last:.4} as well"),
        format!("$ volar derivs b737.avl --cg {last:.4}\n"),
    ] {
        assert!(page.contains(&words), "{words}");
    }
    assert!((room / 11.0 - 0.25).abs() < 0.01, "{room}");

    // Trimmed at the place found, the neutral point is that place: Cma is zero.
    let there = |x: f64| number(&said(&format!("volar derivs b737.avl --cg {x}")), "Xnp =").0;
    let xnp = there(last);
    assert!((xnp - last).abs() < 2e-5, "{xnp} {last}");
    // At the file's own place it is the one that the page shows first.
    assert_eq!(there(x_cg), own);

    // T3312: the place for a margin of 10 %.
    let table = said("volar sweep --summary static-margin.csv --first static_margin=0.1 --between");
    let at = table.lines().nth(1).unwrap().split(',').next().unwrap();
    let at: f64 = at.parse().unwrap();
    assert!(
        page.contains(&format!("The answer is {at:.2} feet: 10 %")),
        "{at}"
    );
    assert!((there(at) - at - 1.1).abs() < 1e-3, "{at}");
}

/// T3301: the elevator of the b737 at 1 g and at 2 g over the place of its
/// weight: the page's table is the sweep's, a row is what `volar trim` says of
/// a .run file with its numbers, the sweep's step from 1 g to 2 g is the one
/// of the derivatives at 1 g, and the maneuver point lies behind the neutral
/// point by what the pitch damping gives.
fn elevator_per_g(page: &str, dir: &Path, ran: &Ran) {
    let flat = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let csv = std::fs::read_to_string(dir.join("maneuver.csv")).unwrap();
    let lines: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
    let column = |name: &str| lines[0].iter().position(|h| *h == name).unwrap();
    let at = ["X_cg", "target(CL)", "qc2V", "trim(elevator)"].map(column);
    let rows: Vec<[f64; 4]> = (lines[1..].iter())
        .map(|r| at.map(|k| r[k].parse().unwrap()))
        .collect();
    // 9.81 m/s^2, 250 m/s and the 11 feet of the run case and the model.
    let turn: f64 = 9.81 * 11.0 * 0.3048 / (2.0 * 250.0 * 250.0);
    assert!((turn - 2.631e-4).abs() < 1e-7, "{turn}");
    let two = |x: f64| format!("{x:.2}").replace("-0.00", "0.00");
    let mut table = Vec::new();
    let mut per_g = Vec::new();
    for pair in rows.chunks(2) {
        let ([x, cl, 0.0, one], [same, twice, q, up]) = (pair[0], pair[1]) else {
            panic!("{pair:?}")
        };
        assert_eq!((same, cl, twice, q), (x, 0.5444, 1.0888, 2.631e-4));
        per_g.push((x, up - one));
        table.push(format!(
            "| {x} | {} | {} | {} |\n",
            two(one),
            two(up),
            two(up - one)
        ));
    }
    assert_eq!(table.len(), 5);
    assert!(page.contains(&table.concat()), "{}", table.concat());

    // The pull-up at 66 feet as a run case of its own.
    let run_file = std::fs::read_to_string(dir.join("b737.run")).unwrap();
    let mut edits = vec![
        ("alpha        ->  CL          =", "1.0888"),
        ("qc/2V        ->  qc/2V       =", "0.0002631"),
        ("X_cg      =", "66.0"),
    ];
    let edited: Vec<String> = (run_file.lines())
        .map(|line| {
            let hit = (edits.iter()).position(|(key, _)| line.trim_start().starts_with(key));
            hit.map_or(line.to_string(), |k| {
                let (key, value) = edits.remove(k);
                format!(" {key}  {value}")
            })
        })
        .collect();
    assert_eq!(edits, []);
    std::fs::write(dir.join("pull-up.run"), edited.join("\n") + "\n").unwrap();
    let json = |line: &str| -> serde_json::Value {
        let out = run(dir, line);
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let trimmed = json("volar trim b737.avl --run pull-up.run --json -q");
    let controls = trimmed["cases"][0]["controls"].as_array().unwrap();
    let elevator = controls.iter().find(|c| c["name"] == "elevator").unwrap();
    let elevator = elevator["deflection"].as_f64().unwrap();
    assert!(
        (elevator - rows[5][3]).abs() < 1e-9,
        "{elevator} {:?}",
        rows[5]
    );

    // T3943: one place's slope by `--per-g`, as the page shows it.
    let out = run(dir, "volar derivs b737.avl --cg 66 --per-g -q");
    let text = String::from_utf8(out.stdout).unwrap();
    let at = text.find("  one control degrees per g").unwrap();
    assert!(
        page.contains(&format!("```text\n{}```", &text[at..])),
        "{}",
        &text[at..]
    );
    assert!(flat.contains("The elevator's step to 2 g, -2.00 degrees in the table"));

    // The two equations of the lift and the moment, with the derivatives of
    // the first state and of the second: the mean of their answers is the step
    // (each alone is up to 5 % off, as `Cma` grows with the angle of attack).
    for (x, step) in &per_g {
        let slope = |cl: f64, turn: &str| -> f64 {
            let place = format!("volar derivs b737.avl --cg {x} --cl {cl}{turn} --json -q");
            let answer = json(&place);
            let case = &answer["cases"][0];
            let of = |key: &str| case["derivatives"][key].as_f64().unwrap();
            let controls = case["controls"].as_array().unwrap();
            let power = controls.iter().find(|c| c["name"] == "elevator").unwrap();
            let [lift, moment] = ["CL", "Cm"].map(|key| power[key].as_f64().unwrap());
            let more = 0.5444 - of("CLq") * 2.631e-4;
            let balance = -of("Cmq") * 2.631e-4;
            (of("CLa") * balance - of("Cma") * more) / (of("CLa") * moment - of("Cma") * lift)
        };
        let ends = [slope(0.5444, ""), slope(1.0888, " --pitch-rate 0.0002631")];
        let want = f64::midpoint(ends[0], ends[1]);
        assert!((step - want).abs() < 0.02, "{x}: {step} {want} {ends:?}");
    }

    // The two ends that the page gives.
    let first = "volar sweep --summary maneuver.csv --where \"qc2V=0.0002631\" --first \"trim(elevator)=-5\" --between";
    let first = String::from_utf8(ran[first].stdout.clone()).unwrap();
    let front: f64 = (first.lines().nth(1).unwrap().split(',').next().unwrap())
        .parse()
        .unwrap();
    assert!(
        flat.contains(&format!("must stay behind {front:.2} feet")),
        "{front}"
    );
    // T3893: and `--load-factor`'s own lift and pitch rate put it there too.
    let own = String::from_utf8(
        ran["volar trim b737.avl --cg 63.01 --load-factor 2"]
            .stdout
            .clone(),
    )
    .unwrap();
    let row = own.lines().find(|l| l.trim_start().starts_with("elevator"));
    let turned: f64 = row
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .parse()
        .unwrap();
    assert!((turned + 5.0).abs() < 0.02, "{turned}");
    let ((a, before), (b, after)) = (per_g[3], per_g[4]);
    assert!(before < 0.0 && after > 0.0);
    let maneuver = a - before * (b - a) / (after - before);
    let still = 68.0937;
    let words = format!(
        "goes through zero at {maneuver:.2} feet. That is the maneuver point, where a pull-up \
         needs no elevator at all. It lies {:.2} feet behind the place where the airplane stops \
         being stable, {still:.2} feet",
        maneuver - still
    );
    assert!(flat.contains(&words), "{words}");

    // T3944: the sweep's own columns at 1 g and at 2 g: the maneuver point of the
    // step is between theirs, and so is the step, which the slope at 1 g also puts
    // at the forward end to within 0.2 feet.
    let at = ["per_g(elevator)", "maneuver_margin"].map(column);
    let own: Vec<[f64; 2]> = (lines[1..].iter())
        .map(|r| at.map(|k| r[k].parse().unwrap()))
        .collect();
    for (pair, (x, step)) in own.chunks(2).zip(&per_g) {
        let [low, high] = [pair[0][0], pair[1][0]];
        assert!(high < *step && *step < low, "{x}: {low} {step} {high}");
    }
    let zero = |from: usize, of: &dyn Fn(usize) -> f64| {
        let (a, b) = (of(from), of(from + 2));
        assert!(a * b < 0.0, "{a} {b}");
        rows[from][0] - a * (rows[from + 2][0] - rows[from][0]) / (b - a)
    };
    let [one, two] = [6, 7].map(|k| zero(k, &|k| own[k][1]));
    assert!(one < maneuver && maneuver < two, "{one} {maneuver} {two}");
    let words = format!("That is {one:.2} feet, and the rows at 2 g give {two:.2} feet.");
    assert!(flat.contains(&words), "{words}");
    let line = "volar sweep --summary maneuver.csv --where \"qc2V=0\" --first \"maneuver_margin=0\" --between";
    let told = String::from_utf8(ran[line].stdout.clone()).unwrap();
    let told = told.lines().nth(1).unwrap().split(',').next().unwrap();
    assert!((told.parse::<f64>().unwrap() - one).abs() < 1e-9, "{told}");
    let end = zero(0, &|k| rows[k][3] + own[k][0] + 5.0);
    assert!((end - front).abs() < 0.2, "{end} {front}");
}

/// T3776: the place that the page gives for half of the pitch damping has that
/// margin by `volar modes --margins` as well, and what the page says of the
/// others is what the sweep holds.
fn lost_damping(page: &str, dir: &Path, ran: &Ran) {
    let text = |line: &str| String::from_utf8(ran[line].stdout.clone()).unwrap();
    let found = "volar sweep --summary damping-margin.csv --first \"margin(Cm_q)=0.5\" --between";
    let found = text(found);
    let (head, row) = found.trim_end().split_once('\n').unwrap();
    assert_eq!(head, "X_cg,margin(Cm_q)");
    let at: f64 = row.strip_suffix(",0.5").unwrap().parse().unwrap();
    let words = format!("The answer is {at:.2} inches: ahead of it more than half");
    assert!(page.contains(&words), "{words}");

    // `volar modes` there, and the lines that the page shows of it.
    let modes = text(&format!(
        "volar modes bd.avl --case 1 --cg {at:.4} --table --margins 1,0"
    ));
    let (_, shown) = page
        .split_once(&format!("--cg {at:.4} --table --margins 1,0\n"))
        .unwrap();
    let shown = shown.split("```text\n").nth(1).unwrap();
    let shown = shown.split("```").next().unwrap();
    assert_eq!(shown.lines().count(), 3);
    for line in shown.lines() {
        assert!(modes.lines().any(|l| l == line), "{line}\n{modes}");
    }
    let scale = |modes: &str, name: &str| -> f64 {
        let line = modes.lines().find(|l| l.trim_start().starts_with(name));
        let cells: Vec<&str> = line.unwrap().split_whitespace().collect();
        assert_eq!(cells[5], "unstable");
        cells[2].parse().unwrap()
    };
    // A straight line between two rows a quarter of an inch apart.
    assert!((scale(&modes, "Cm_q") - 0.5).abs() < 1e-3);
    let there = |x: f64| {
        let line = format!("volar modes bd.avl --case 1 --cg {x} --table --margins 1,0");
        String::from_utf8(run(dir, &line).stdout).unwrap()
    };
    assert!(scale(&there(at - 0.2), "Cm_q") > 0.5 && scale(&there(at + 0.2), "Cm_q") < 0.5);

    // The two ends of the sweep, each number as `volar modes` prints it.
    let csv = std::fs::read_to_string(dir.join("damping-margin.csv")).unwrap();
    let rows: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.len(), 12);
    let column = |name: &str| rows[0].iter().position(|h| *h == name).unwrap();
    let ends = |name: &str| -> [f64; 2] {
        [&rows[1], &rows[11]].map(|r| r[column(name)].parse().unwrap())
    };
    assert_eq!(ends("X_cg"), [2.0, 4.5]);
    let (pitch, yaw) = (ends("margin(Cm_q)"), ends("margin(Cn_r)"));
    for (k, x) in [2.0, 4.5].into_iter().enumerate() {
        let modes = there(x);
        assert!((scale(&modes, "Cm_q") - pitch[k]).abs() < 1e-4, "{x}");
        assert!((scale(&modes, "Cn_r") - yaw[k]).abs() < 1e-4, "{x}");
    }
    let steady = ends("static_margin");
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    for words in [
        format!(
            "At 2 inches {:.2} of it is needed and at 4.5 inches {:.2}.",
            pitch[0], pitch[1]
        ),
        format!(
            "static margin is {:.2} at 2 inches and {:.2} at 4.5.",
            steady[0], steady[1]
        ),
        format!(
            "{:.2} of it is needed at 2 inches and {:.2} at 4.5.",
            yaw[0], yaw[1]
        ),
    ] {
        assert!(page.contains(&words), "{words}");
    }

    // At the neutral point nothing is left to lose.
    let derivs = String::from_utf8(run(dir, "volar derivs bd.avl").stdout).unwrap();
    let xnp: f64 = derivs.split("Xnp =").nth(1).unwrap().trim_start()[..8]
        .parse()
        .unwrap();
    let words = format!("at the neutral point, {xnp:.2} inches, has no such reserve");
    assert!(page.contains(&words), "{words}");
    let modes = there(xnp);
    let mut parts = modes.lines().filter(|l| l.contains(" Cm_q "));
    assert!(parts.next().unwrap().ends_with("none"), "{modes}");
}

/// T3340: the gain of the yaw damper that the page gives is the one at which the
/// Dutch roll's damping ratio is Level 1's 0.19, and what the page says of the
/// levels is what the commands print.
fn yaw_damper(page: &str, dir: &Path) {
    let said = |line: &str| {
        let out = run(dir, line);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let locus = "volar locus b737.avl --control rudder --degrees --levels A,III --crossings";
    let text = said(&format!("{locus} --loop r=0:-1:2"));
    let changes: Vec<&str> = text.lines().filter(|l| l.contains(" goes from ")).collect();
    let [line] = changes[..] else {
        panic!("{changes:?}")
    };
    assert!(page.contains(&format!("```text\n{line}\n```\n")), "{line}");
    assert!(text.contains("# no mode turns unstable or stable\n"));
    let gain: f64 = line.rsplit(' ').next().unwrap().parse().unwrap();
    assert!(page.contains(&format!("So {:.3} degrees of rudder", -gain)));

    // T3344: with a washout filter.
    let slow = said(&format!("{locus} --loop r=0:-0.5:2 --washout 4"));
    let goes = |text: &str| -> Vec<String> {
        let lines = text.lines().filter(|l| l.contains(" goes from "));
        lines.map(String::from).collect()
    };
    let [washed] = &goes(&slow)[..] else {
        panic!("{slow}")
    };
    assert!(
        page.contains(&format!("```text\n{washed}\n```\n")),
        "{washed}"
    );
    let its: f64 = washed.rsplit(' ').next().unwrap().parse().unwrap();
    assert!((its / gain - 1.0).abs() < 0.03, "{its} {gain}");
    assert!(slow.contains("# the washout filter's own mode: re"));
    let fast = said(&format!("{locus} --loop r=0:-1:11 --washout 0.3"));
    assert_eq!(goes(&fast), [] as [String; 0]);
    assert!(fast.contains("# the Dutch roll: level 2 (acceptable) from 0.000000e0 to -1.000000e0"));

    // T3355: what is left of a gust's yaw and roll rates.
    let gust = "volar response b737.avl --gust v --step 10 --degrees --time 20";
    let left = |more: &str| {
        let v = said(&format!("{gust}{more} --json"));
        let v: serde_json::Value = serde_json::from_str(&v).unwrap();
        let column = |c: &str| -> Vec<f64> {
            let cells = v["series"][c].as_array().unwrap();
            cells.iter().map(|x| x.as_f64().unwrap()).collect()
        };
        let t = column("t");
        let most = v["series"].get("damper").map_or(0.0, |_| {
            let turned = column("damper").into_iter();
            turned.fold(0.0, |m: f64, x| m.max(x.abs()))
        });
        let rates = ["r_deg", "p_deg"].map(|c| {
            let late = column(c).into_iter().zip(&t).filter(|(_, t)| **t >= 5.95);
            late.fold(0.0, |m: f64, (x, _)| m.max(x.abs()))
        });
        (rates, most)
    };
    let ((alone, none), (damped, most)) = (left(""), left(" --damper rudder:r=-0.5 --washout 4"));
    let page_line = page.replace('\n', " ");
    for want in [
        format!("up to {:.2} degrees per second without", alone[0]),
        format!("rolls at up to {:.2} (`p_deg`)", alone[1]),
        format!("With it that is {:.2} and {:.2}.", damped[0], damped[1]),
        format!("the rudder by at most {most:.2} degrees."),
    ] {
        assert!(page_line.contains(&want), "{want}");
    }
    assert_eq!(none, 0.0);

    // T3361: the phase margin with a servo and without it.
    let margin = |more: &str| -> (f64, f64) {
        let bode = "volar bode b737.avl --control rudder --loop r=-0.5 --degrees --washout 4";
        let v = said(&format!("{bode}{more} --json"));
        let v: serde_json::Value = serde_json::from_str(&v).unwrap();
        let last = v["phase_margins"].as_array().unwrap().last().unwrap();
        (
            last["frequency"].as_f64().unwrap(),
            last["degrees"].as_f64().unwrap(),
        )
    };
    let (servo, without) = (margin(" --servo 0.1"), margin(""));
    let want = format!(
        "at {:.1} rad/s is {:.0} degrees, and {:.0} without the lag.",
        servo.0, servo.1, without.1
    );
    assert!(page_line.contains(&want), "{want}");

    // T3362: the gain that Level 1 takes with a servo.
    let needs = |servo: &str| -> f64 {
        let text = said(&format!("{locus} --loop r=0:-0.5:2 --servo {servo}"));
        let changes = goes(&text);
        let line = changes
            .iter()
            .find(|l| l.contains("the Dutch roll"))
            .unwrap();
        line.rsplit(' ').next().unwrap().parse().unwrap()
    };
    let (fast, slow) = (needs("0.1"), needs("0.5"));
    let want = format!(
        "Level 1 takes a gain of {fast:.4} instead of {gain:.4}. With a slow servo of 0.5 seconds it is {slow:.4}, twice"
    );
    assert!(page_line.contains(&want), "{want}");
    assert!((slow / fast - 2.0).abs() < 0.2);

    // The Dutch roll's damping ratio and level at the gains of a sweep.
    let rolls = |sweep: &str| -> Vec<(f64, String)> {
        let v = said(&format!("{locus} --json --loop r={sweep}"));
        let v: serde_json::Value = serde_json::from_str(&v).unwrap();
        let k = (v["names"].as_array().unwrap().iter())
            .position(|n| n[0] == "dutch_roll")
            .unwrap();
        let part =
            |c: &str, row: usize| v["series"][format!("{c}{}", k + 1)][row].as_f64().unwrap();
        (0..v["names"][k].as_array().unwrap().len())
            .map(|row| {
                let (re, im) = (part("re", row), part("im", row));
                let level = v["mode_levels"][k][row].as_str().unwrap().to_string();
                (-re / re.hypot(im), level)
            })
            .collect()
    };
    let at = rolls(&format!("0:{gain}:2"));
    assert!((at[1].0 - 0.19).abs() < 1e-6, "{at:?}");
    let ratio = format!("ratio is {:.3}, up from {:.3}", at[1].0, at[0].0);
    assert!(page.replace('\n', " ").contains(&ratio), "{ratio}");
    let levels = |sweep: &str| rolls(sweep).into_iter().map(|r| r.1).collect::<Vec<_>>();
    assert_eq!(levels("0:-1:2"), ["two", "one"]);
    assert_eq!(levels("0:1:2"), ["two", "worse"]);
}

/// T3282: the table of the fin's height, the parts' sum, and the two heights
/// that `--first --between` gives, tried on the model itself.
fn fin_height(page: &str, dir: &Path) {
    let read = |file: &str| {
        let csv = std::fs::read_to_string(dir.join(file)).unwrap();
        volar_aero::sweep::read_sweep_file_csv(&csv).unwrap()
    };
    let t = read("fin-height.csv");
    let column = |t: &volar_aero::sweep::SweepFileTable, name: &str| -> Vec<f64> {
        let k = t.outputs.iter().position(|o| o == name).unwrap();
        (t.rows.iter())
            .map(|r| r.result.as_ref().unwrap()[k])
            .collect()
    };
    let (cnb, fin) = (column(&t, "Cnb"), column(&t, "Cnb(Fin)"));
    assert_eq!(cnb.len(), 11);
    let mut table = String::new();
    for k in (0..11).step_by(2) {
        let scale = t.rows[k].values[0];
        table += &format!(
            "| {scale:.1} | {:.0} | {:.4} | {:.4} | {:.4} |\n",
            25.0 * scale,
            cnb[k],
            fin[k],
            cnb[k] - fin[k]
        );
    }
    assert!(page.contains(&format!("-|\n{table}\n")), "{table}");
    let gain = format!("{:.2} times the moment", fin[10] / fin[6]);
    assert!(page.contains(&gain), "{gain}");

    // The fin and every other part are the whole.
    let parts = [
        "Wing",
        "Stab",
        "Fin",
        "Fuselage H",
        "Fuselage V Bottom",
        "Fuselage V Top",
        "Nacelle",
    ]
    .map(|p| format!("Cnb({p})"));
    let sweep = std::fs::read_to_string(dir.join("fin-height.toml")).unwrap();
    let all = format!("[\"Cnb\", \"{}\"]", parts.join("\", \""));
    let sweep = sweep.replace("[\"Cnb\", \"Cnb(Fin)\"]", &all);
    std::fs::write(dir.join("fin-parts.toml"), sweep).unwrap();
    let out = run(dir, "volar sweep fin-parts.toml -o fin-parts.csv");
    assert!(out.status.success(), "{out:?}");
    let whole = read("fin-parts.csv");
    assert_eq!(column(&whole, "Cnb"), cnb);
    for (k, cnb) in cnb.iter().enumerate() {
        let sum: f64 = parts.iter().map(|p| column(&whole, p)[k]).sum();
        assert!((sum - cnb).abs() < 1e-12, "{sum} {cnb}");
    }

    // The heights, and the model with each typed in.
    let model = std::fs::read_to_string(dir.join("b737.avl")).unwrap();
    let model = model.replace("\r\n", "\n");
    let at = model.find("SURFACE\nFin\n").unwrap();
    let old = "SCALE\n1.0   1.0  1.0\n";
    let at = at + model[at..].find(old).unwrap();
    std::fs::copy(dir.join("b737.run"), dir.join("b737-fin.run")).unwrap();
    std::fs::copy(dir.join("b737.mass"), dir.join("b737-fin.mass")).unwrap();
    for (wanted, scale, feet, cnb) in [
        ("0", "0.513", "12.8", None),
        ("0.2", "0.924", "23.1", Some("0.1998")),
    ] {
        let line = format!("volar sweep --summary fin-height.csv --first Cnb={wanted} --between");
        let text = String::from_utf8(run(dir, &line).stdout).unwrap();
        let (head, row) = text.trim_end().split_once('\n').unwrap();
        assert_eq!(head, "Fin.scale_z,Cnb");
        let (found, value) = row.split_once(',').unwrap();
        assert_eq!(value, wanted);
        let number: f64 = found.parse().unwrap();
        assert_eq!(format!("{number:.3}"), scale);
        assert_eq!(format!("{:.1}", 25.0 * number), feet);
        assert!(page.contains(scale) && page.contains(&format!("{feet} feet")));
        let edited = format!(
            "{}SCALE\n1.0   1.0  {found}\n{}",
            &model[..at],
            &model[at + old.len()..]
        );
        std::fs::write(dir.join("b737-fin.avl"), edited).unwrap();
        let out = run(dir, "volar derivs b737-fin.avl --json");
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let own = v["cases"][0]["derivatives"]["Cnb"].as_f64().unwrap();
        assert!((own - wanted.parse::<f64>().unwrap()).abs() < 1e-3, "{own}");
        if let Some(cnb) = cnb {
            assert_eq!(format!("{own:.4}"), cnb);
            assert!(page.contains(&format!("a `Cnb` of {cnb}")));
        }
    }
}

/// T3394: what the page says of the outer wing's twist: the lift that a grid's
/// twist adds, the drag at equal lift, the best twists and how near the turned
/// sections come.
fn tip_twist(page: &str, dir: &Path) {
    let read = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap();
    let grid = read("tip-twist-grid.csv");
    let mut lines = grid.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let at = |name: &str| head.iter().position(|h| *h == name).unwrap();
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    let column = |name: &str| -> Vec<f64> {
        let k = at(name);
        rows.iter().map(|r| r[k].parse().unwrap()).collect()
    };
    assert_eq!(column("g1"), [-3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0]);
    let (cl, drag, e) = (column("CL"), column("CDff"), column("e"));
    let lifts = format!("from {:.3} to {:.3}", cl[0], cl[6]);
    assert!(page.contains(&lifts), "{lifts}");
    assert!(drag.windows(2).all(|d| d[0] < d[1]), "{drag:?}");
    assert!(e[2] < e[3] && e[3] > e[4], "{e:?}");

    let swept = |file: &str| -> Vec<f64> {
        let t = volar_aero::sweep::read_sweep_file_csv(&read(file)).unwrap();
        let k = t.outputs.iter().position(|o| o == "CDff").unwrap();
        (t.rows.iter())
            .map(|r| r.result.as_ref().unwrap()[k])
            .collect()
    };
    let (twist, angles) = (swept("tip-twist.csv"), swept("tip-angles.csv"));
    assert_eq!((twist.len(), angles.len()), (21, 21));
    let mut table = String::new();
    for (k, row) in twist.chunks(3).enumerate() {
        let percent = |j: usize| {
            // "-0.0" reads as "0.0" on the page.
            let text = format!("{:.1}", 100.0 * (row[j] / twist[9 + j] - 1.0));
            if text == "-0.0" { "0.0".into() } else { text }
        };
        let cells = [percent(0), percent(1), percent(2)].join(" | ");
        table += &format!("| {} | {cells} |\n", k as i32 - 3);
    }
    assert!(page.contains(&format!("-|\n{table}\n")), "{table}");
    let apart = twist.iter().zip(&angles).map(|(t, a)| (a / t - 1.0).abs());
    let apart = apart.fold(0.0, f64::max);
    assert!(apart < 0.003 && apart > 0.002, "{apart}");

    let line = "volar sweep --summary tip-twist.csv --best CDff --per CL --between";
    let text = String::from_utf8(run(dir, line).stdout).unwrap();
    let best: Vec<String> = (text.lines().skip(1))
        .map(|l| l.split(',').nth(1).unwrap().parse::<f64>().unwrap())
        .map(|t| format!("{t:.2}"))
        .collect();
    let said = format!(
        "at {}, {} and {} degrees of twist",
        best[0], best[1], best[2]
    );
    assert!(page.contains(&said), "{said}");
}

/// T3962: the page's table of what the twist spares the spar in a pull-up, its
/// units and the sentences about it, from the run case and the sweep.
fn tip_bending(page: &str, dir: &Path) {
    let says = |text: String| assert!(page.contains(&text), "{text}");
    let read = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap();
    let t = volar_aero::sweep::read_sweep_file_csv(&read("tip-bending.csv")).unwrap();
    let column = |name: &str| -> Vec<f64> {
        let k = t.outputs.iter().position(|o| o == name).unwrap();
        (t.rows.iter())
            .map(|r| r.result.as_ref().unwrap()[k])
            .collect()
    };
    // The run case's speed and density, and the lengths in meters.
    let run = read("supra.run");
    let fifth = run.split("Run case").nth(5).unwrap();
    let number = |key: &str| -> f64 {
        let line = fifth
            .lines()
            .find(|l| l.trim_start().starts_with(key))
            .unwrap();
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    let (v, rho) = (number("velocity"), number("density"));
    let inch = 0.0254;
    let force = 0.5 * rho * v * v * 1034.0 * inch * inch;
    let moment = force * 133.86 * inch;
    says(format!("{rho} kg/m^3 at {v} m/s"));
    says(format!(
        "a `bending` of 1 is\n{moment:.1} N m and a `shear` of 1 is {force:.1} N"
    ));
    assert!((column("CL")[3] - 0.7).abs() < 1e-3);

    let joint = column("bending(Outer Wing)");
    let center: Vec<f64> = (joint.iter().zip(column("bending(Inner Wing)")))
        .zip(column("shear(Outer Wing)"))
        .map(|((outer, inner), shear)| inner + outer + shear * 31.5 / 133.86)
        .collect();
    let drag = column("CDff");
    let percent = |of: &[f64], k: usize| {
        let text = format!("{:.1}", 100.0 * (of[k] / of[3] - 1.0));
        if text == "-0.0" { "0.0".into() } else { text }
    };
    let mut table = String::new();
    for k in 0..7 {
        let row = [
            (k as i32 - 3).to_string(),
            format!("{:.2}", joint[k] * moment),
            percent(&joint, k),
            format!("{:.1}", center[k] * moment),
            percent(&center, k),
            percent(&drag, k),
        ];
        table += &format!("| {} |\n", row.join(" | "));
    }
    assert!(page.contains(&format!("-|\n{table}\n")), "{table}");
    // Every degree takes the same off the joint; the drag's curve is the twist's square.
    let steps: Vec<f64> = joint.windows(2).map(|w| (w[1] - w[0]) / joint[3]).collect();
    assert!(steps.iter().all(|s| (s - 0.06).abs() < 0.001), "{steps:?}");
    let curve: Vec<f64> = (drag.windows(3))
        .map(|d| d[0] - 2.0 * d[1] + d[2])
        .collect();
    assert!(
        curve.iter().all(|c| (c / curve[2] - 1.0).abs() < 0.02),
        "{curve:?}"
    );
    says(format!("it costs {} percent", percent(&drag, 2)));
    let level = volar_aero::sweep::read_sweep_file_csv(&read("tip-twist.csv")).unwrap();
    let k = level.outputs.iter().position(|o| o == "CDff").unwrap();
    let at = |row: usize| level.rows[row].result.as_ref().unwrap()[k];
    says(format!(
        "has {:.1} percent for it at a `CL` of 0.3",
        100.0 * (at(6) / at(9) - 1.0)
    ));

    // The joint is where the two surfaces meet.
    let avl = read("supra.avl");
    assert!(avl.contains(" 0.25     31.5     31.5 "));
}

/// T3403: the page's angles, table, warning margins and spread of rates of
/// the dropped wing, from its command's table and messages.
fn dropped_wing(page: &str, dir: &Path, ran: &Ran) {
    let csv = std::fs::read_to_string(dir.join("dropped-wing.csv")).unwrap();
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    let column = |name: &str| -> Vec<Option<f64>> {
        let k = head.iter().position(|h| *h == name).unwrap();
        rows.iter().map(|r| r[k].parse().ok()).collect()
    };
    let all = |name| -> Vec<f64> { column(name).into_iter().map(Option::unwrap).collect() };
    let (alpha, cl) = (all("alpha"), all("CL"));
    let (rate, from) = (column("p'b/2V_right"), column("from_right"));
    let yaw = column("Cn_right");
    let says = |text: String| assert!(page.contains(&text), "{text}");

    // No row before 17.5 degrees has a rate, every one after it has.
    for (a, r) in alpha.iter().zip(&rate) {
        assert_eq!(r.is_some(), *a > 17.25, "{a}");
    }
    let mut table = String::new();
    for want in [17.5, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0] {
        let k = alpha.iter().position(|a| (a - want).abs() < 1e-9).unwrap();
        let (p, from) = (rate[k].unwrap(), from[k].unwrap());
        let turn = (p * 2.0 * 15.0 / 8.0).to_degrees();
        table += &format!(
            "| {want} | {:.2} | {p:.2} | {from:.2} | {turn:.0} | {:.4} |\n",
            cl[k],
            yaw[k].unwrap()
        );
    }
    says(format!("-|\n{table}\n"));

    let line = "volar stall dropped-wing/wing.avl --alpha 0:28:57 --json";
    let v: serde_json::Value = serde_json::from_slice(&run(dir, line).stdout).unwrap();
    let start = v["onset"]["alpha"].as_f64().unwrap();
    // T3417: and the message on stderr.
    says("They also name 17.5 degrees as".to_string());
    let said = String::from_utf8(ran[SLOW[1]].stderr.clone()).unwrap();
    let words = ", and at every angle given from alpha 17.5000 deg on\n";
    assert!(said.contains(words), "{said}");
    // T3722: which way the nose turns, in every row; stall_autorotation.rs has
    // the flat plate's drag.
    assert!(yaw.iter().flatten().all(|cn| *cn < 0.0));
    assert!(
        said.contains(" turns the nose away from that wing)"),
        "{said}"
    );
    let polar = std::fs::read_to_string(dir.join("dropped-wing/polar.csv")).unwrap();
    assert!(
        polar
            .lines()
            .skip(1)
            .all(|l| l.split(',').nth(4) == Some("0.01"))
    );
    says("at every angle above it is negative and turns the nose away".to_string());
    says("a drag of 0.01 at every angle".to_string());
    says(format!("the first strip stalls at {start:.2} degrees"));
    let peak = (0..cl.len())
        .max_by(|a, b| cl[*a].total_cmp(&cl[*b]))
        .unwrap();
    says(format!("`CL`, {:.3}, comes at {}.", cl[peak], alpha[peak]));
    let warned = cl[peak] / (1.05 * 1.05);
    says(format!("{:.3} / 1.05² = {warned:.3}", cl[peak]));
    let k = cl.iter().position(|c| *c > warned).unwrap();
    let part = (warned - cl[k - 1]) / (cl[k] - cl[k - 1]);
    let at = alpha[k - 1] + part * (alpha[k] - alpha[k - 1]);
    says(format!("which is {at:.1} degrees in the table"));
    let (strip, roll) = (start - at, 17.5 - at);
    says(format!(
        "That leaves {strip:.1}\ndegrees to the first stalled strip and {roll:.1} to"
    ));

    let spread = |from: f64, to: f64| {
        let of = alpha.iter().zip(&rate);
        let of = of.filter(|(a, _)| (from..to).contains(*a));
        let all: Vec<f64> = of.map(|(_, r)| r.unwrap()).collect();
        let least = all.iter().copied().fold(f64::MAX, f64::min);
        (least, all.iter().copied().fold(0.0, f64::max))
    };
    let (low, high) = (spread(17.4, 25.6), spread(25.9, 28.1));
    says(format!("jump between {:.2} and {:.2} from", low.0, low.1));
    says(format!("stay between {:.2} and\n{:.2}.", high.0, high.1));
}

/// T3707: the ailerons' moments past stall: the page's table, the angle where
/// the roll changes its sign and the yaw doesn't, the command's two lines
/// (T3708), and the rudder's column.
fn ailerons_past_stall(page: &str, dir: &Path) {
    let line = "volar stall test-polars.avl --polars stall.polars --alpha 0:20:21 \
                --control elevator=0 --damping -o ailerons-again.csv";
    let err = String::from_utf8(run(dir, line).stderr).unwrap();
    let lines = err.lines().filter(|l| l.contains(" deg on, but for one "));
    let lines: Vec<&str> = lines.collect();
    assert_eq!(lines.len(), 2);
    assert!(page.contains(&format!("```text\n{}\n```", lines.join("\n"))));
    let says = |text: String| assert!(page.contains(&text), "{text}");
    let csv = std::fs::read_to_string(dir.join("ailerons.csv")).unwrap();
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let at = |name: &str| head.iter().position(|h| *h == name).unwrap();
    let rows: Vec<Vec<f64>> = lines
        .map(|l| {
            let cells: Vec<&str> = l.split(',').collect();
            let names = ["alpha", "CL", "stalled", "Cl_d(aileron)", "Cn_d(aileron)"];
            let of = names.iter().chain(&["Cn_d(rudder)"]);
            of.map(|n| cells[at(n)].parse().unwrap()).collect()
        })
        .collect();
    assert_eq!(rows.len(), 21);
    let mut table = String::new();
    for k in [0, 5, 8, 10, 11, 12, 14, 17, 20] {
        let r = &rows[k];
        table += &format!("| {} | {:.2} | {} | ", r[0], r[1], r[2]);
        table += &format!("{:.5} | {:.5} |\n", r[3], r[4]);
    }
    says(format!("-|\n{table}\n"));
    let same: Vec<usize> = (0..21).filter(|&k| rows[k][3] * rows[k][4] > 0.0).collect();
    assert_eq!(same, (12..=20).collect::<Vec<_>>());
    says("Up to 11 degrees the two have opposite signs".to_string());
    let turned: Vec<usize> = (0..21).filter(|&k| rows[k][4] > 0.0).collect();
    assert_eq!(turned, [16]);
    says("At 16 degrees both signs are the other way round".to_string());
    let most = rows.iter().max_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
    says(format!(
        "a degree before the largest `CL` at {} degrees,",
        most[0]
    ));
    assert_eq!(most[0], 13.0);
    says(format!(
        "\n{:.5} per degree at 0 degrees and {:.5} at 20.",
        rows[0][5], rows[20][5]
    ));
}

/// T3453: the page's table, largest lifts, speeds and elevator stop of the
/// two places of the center of gravity, from its commands' tables.
fn held_lift(page: &str, dir: &Path) {
    let says = |text: String| assert!(page.contains(&text), "{text}");
    let read = |name: &str| -> Vec<[f64; 3]> {
        let csv = std::fs::read_to_string(dir.join(name)).unwrap();
        let mut lines = csv.lines();
        let head: Vec<&str> = lines.next().unwrap().split(',').collect();
        let at = ["alpha", "CL", "trim(elevator)"]
            .map(|name| head.iter().position(|h| *h == name).unwrap());
        lines
            .map(|l| l.split(',').collect::<Vec<_>>())
            .map(|row| at.map(|k| row[k].parse().unwrap()))
            .collect()
    };
    let (fore, aft) = (read("held-fore.csv"), read("held-aft.csv"));
    assert_eq!((fore.len(), aft.len()), (17, 17));
    let mut table = String::new();
    for k in [0, 4, 8, 10, 12, 16] {
        let ([alpha, cl, trim], [_, aft_cl, aft_trim]) = (fore[k], aft[k]);
        table += &format!("| {alpha} | {cl:.3} | {trim:.1} | {aft_cl:.3} | {aft_trim:.1} |\n");
    }
    says(format!("-|\n{table}\n"));
    let top = |rows: &[[f64; 3]]| {
        let most = rows.iter().max_by(|a, b| a[1].total_cmp(&b[1]));
        *most.unwrap()
    };
    let (f, a) = (top(&fore), top(&aft));
    says(format!("falls from\n{:.3} to {:.3}.", a[1], f[1]));
    let faster = 100.0 * ((a[1] / f[1]).sqrt() - 1.0);
    says(format!("at that lift is {faster:.1} percent faster"));
    says(format!("the largest lift takes {:.1}\ndegrees", f[2]));
    let held = fore.iter().rfind(|row| row[2] >= -10.0).unwrap();
    says(format!(
        "the last row it can hold is {} degrees, at a `CL` of {:.3}.",
        held[0], held[1]
    ));
    // T3480: and by the stops themselves.
    says("`--cm-zero\nelevator=-10:15` gives the command both stops".into());
    let line = "volar stall test-polars.avl --polars stall.polars --alpha 0:16:17 \
                --cm-zero elevator=-10:15 --cg 0.2 --json";
    let v: serde_json::Value = serde_json::from_slice(&run(dir, line).stdout).unwrap();
    assert_eq!(v["stops"]["to"], held[0]);
    assert_eq!(v["stops"]["CLmax"]["CL"], held[1]);
}

/// T3016: the neutral point without vortex cores: the page's block, and the
/// listing's own on finer meshes, which goes to it.
fn neutral_point_without_cores(page: &str, dir: &Path, ran: &Ran) {
    let says = |text: String| assert!(page.contains(&text), "{text}");
    let told = String::from_utf8_lossy(&ran["volar derivs vanilla.avl --wake-cores"].stdout);
    let told = told.replace("\r\n", "\n");
    let block = told.find(" Vortex cores of the wakes").unwrap();
    says(format!("```text\n{}```", &told[block..]));

    // The sample with `times` the strips on every surface.
    let avl = std::fs::read(dir.join("vanilla.avl")).unwrap();
    let avl = volar_io::text::decode(&avl).text.replace("\r\n", "\n");
    let finer = |times: usize| -> [f64; 3] {
        let mut lines: Vec<String> = Vec::new();
        for line in avl.lines() {
            let counts = lines.last().is_some_and(|l| l.starts_with("#Nchordwise"));
            let mut words: Vec<String> = line.split_whitespace().map(String::from).collect();
            lines.push(if counts {
                words[2] = (words[2].parse::<usize>().unwrap() * times).to_string();
                words.join(" ")
            } else {
                line.to_string()
            });
        }
        let name = format!("vanilla-{times}");
        std::fs::write(dir.join(format!("{name}.avl")), lines.join("\n") + "\n").unwrap();
        std::fs::copy(dir.join("vanilla.run"), dir.join(format!("{name}.run"))).unwrap();
        let out = run(dir, &format!("volar derivs {name}.avl --wake-cores --json"));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let case = &v["cases"][0];
        [
            &case["neutral_point"],
            &case["wake_cores"]["neutral_point"],
            &case["wake_cores"]["static_margin"],
        ]
        .map(|n| n.as_f64().unwrap())
    };
    let [one, four, six] = [1, 4, 6].map(finer);
    says(format!(
        "with four times the strips the listing's own\nneutral point is {:.3}, and with six times {:.3}, on its way to {:.3}.",
        four[0], six[0], six[1]
    ));
    says(format!(
        "Without\ncores it is {:.3} and {:.3} on those meshes.",
        four[1], six[1]
    ));
    let gaps = [one, four, six].map(|m| m[1] - m[0]);
    assert!(gaps[0] > 2.0 * gaps[1] && gaps[1] > 2.0 * gaps[2] && gaps[2] > 0.0);
    let percent = [six, one].map(|m| (100.0 * m[2]).round());
    says(format!(
        "a static margin\nof {} or {} % of the chord, not 3 %",
        percent[0], percent[1]
    ));
    assert_eq!((100.0 * (one[0] - 0.65) / 0.9).round(), 3.0);
}

/// T3752: the approach at 1.3 times the stall speed: the page's numbers from
/// the two commands' messages, and by the lift that the weight asks for.
fn approach_speed(page: &str, ran: &Ran) {
    let says = |text: String| assert!(page.contains(&text), "{text}");
    let slow = "volar stall test-polars.avl --polars stall.polars --alpha=-4:16:21 \
                --cm-zero elevator --cg 0.2";
    let said = |line: &str| {
        let out = &ran[line];
        assert_eq!(out.status.code(), Some(0), "{line}");
        String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n")
    };
    // The number after `words` on the message that has `line`.
    let number = |text: &str, line: &str, words: &str| -> f64 {
        let on = text.lines().find(|l| l.contains(line)).expect(line);
        let after = on.split_once(words).expect(words).1;
        let end = after.find([' ', ',']).unwrap_or(after.len());
        after[..end].parse().unwrap()
    };
    let first = said(&format!("{slow} -o slow.csv"));
    let top = |words| number(&first, "largest CL", words);
    let [most, stall, up] = [top("largest CL "), top("alpha "), top("elevator ")];
    says(format!(
        "It is {most:.3}, at {stall} degrees with the elevator at {up:.1}."
    ));
    let cl = most / (1.3 * 1.3);
    says(format!("Over 1.69 that is {cl:.3}."));
    let line = format!("{slow} --induced-drag --at-cl {cl:.3} -o approach.csv");
    says(format!("$ {line}\n"));
    let second = said(&line);
    let head = format!("volar stall: CL {cl:.3}0 at ");
    let message = second.lines().find(|l| l.starts_with(&head)).expect(&head);
    says(format!("```text\n{message}\n```"));
    let at = |words| number(&second, &head, words);
    let [alpha, trim, vis, ind] = [at("alpha "), at("elevator "), at("CDvis "), at("CDind ")];
    says(format!("the nose is {:.1} degrees lower", stall - alpha));
    says(format!("the elevator moves {:.1}\ndegrees", trim - up));
    let weight = 450.0 * 9.81;
    let speed = |cl: f64| (2.0 * weight / (1.225 * 8.0 * cl)).sqrt();
    says(format!(
        "the stall is at {:.1} m/s and the approach at\n{:.1} m/s",
        speed(most),
        speed(cl)
    ));
    assert!((speed(cl) / speed(most) - 1.3).abs() < 1e-12);
    says(format!(
        "The drag there is {:.0} N",
        weight * (vis + ind) / cl
    ));
}

/// T3477: the lift far past the stall, from the two commands' tables and the
/// first one's messages.
fn far_past_the_stall(page: &str, dir: &Path, ran: &Ran) {
    let says = |text: String| assert!(page.contains(&text), "{text}");
    let read = |file: &str, last: &str| -> Vec<[f64; 5]> {
        let csv = std::fs::read_to_string(dir.join(file)).unwrap();
        let head: Vec<&str> = csv.lines().next().unwrap().split(',').collect();
        let at = ["alpha", "CL", "CDvis", "Cm", last]
            .map(|name| head.iter().position(|h| *h == name).unwrap());
        (csv.lines().skip(1))
            .map(|l| l.split(',').collect::<Vec<_>>())
            .map(|row| at.map(|k| row[k].parse().unwrap()))
            .collect()
    };
    let (free, held) = (
        read("far.csv", "Cm"),
        read("far-held.csv", "trim(elevator)"),
    );
    assert_eq!((free.len(), held.len()), (31, 31));
    let mut table = String::new();
    for k in [0, 7, 9, 12, 20, 30] {
        let ([alpha, cl, cd, ..], [_, held_cl, _, _, trim]) = (free[k], held[k]);
        assert!((alpha - k as f64).abs() < 1e-9);
        table += &format!("| {k} | {cl:.3} | {cd:.3} | {held_cl:.3} | {trim:.1} |\n");
    }
    says(format!("-|\n{table}\n"));

    // Down from the peak to 12 degrees, and up again to more.
    let most = |rows: &[[f64; 5]]| {
        let of = rows.iter().enumerate();
        of.max_by(|a, b| a.1[1].total_cmp(&b.1[1])).unwrap().0
    };
    let least = (7..31).min_by(|a, b| free[*a][1].total_cmp(&free[*b][1]));
    assert_eq!((most(&free[..13]), least, most(&free)), (7, Some(12), 27));
    says(format!(
        "at 7 degrees, at a `CL` of {:.3}. Its lift falls",
        free[7][1]
    ));
    says(format!(
        "the largest `CL`, {:.3}, and the\nfirst peak",
        free[27][1]
    ));
    says(format!(
        "with {:.0} times\nthe drag",
        free[27][2] / free[7][2]
    ));
    let command = "volar stall test-polars.avl --polars deep.polars --alpha 0:30:31 \
                   --extend-polars --cg 0.2 -o far.csv";
    let said = String::from_utf8_lossy(&ran[command].stderr).replace("\r\n", "\n");
    for words in [
        format!(
            "largest CL {:.5} at alpha 27.0000 deg, after a first peak of",
            free[27][1]
        ),
        format!("{:.5} at 7.0000 deg", free[7][1]),
        "states rest on made-up polars, between alpha 11.0000 and 30.0000 deg".into(),
    ] {
        assert!(said.contains(&words), "{words}: {said}");
    }
    // Without the option.
    let line = "volar stall test-polars.avl --polars deep.polars --alpha 0:30:31 --cg 0.2 --json";
    let v: serde_json::Value = serde_json::from_slice(&run(dir, line).stdout).unwrap();
    for (k, p) in v["points"].as_array().unwrap().iter().enumerate() {
        assert_eq!(p["CL"].is_null(), k > 10, "{k}");
    }

    // The elevator that holds the airplane there.
    says(format!(
        "the elevator has to go to {:.1}, and held",
        held[20][4]
    ));
    assert_eq!(most(&held), 6);
    assert!(held[..17].iter().all(|r| r[4] > -25.0) && held[20][4] < -25.0);
}

/// T3673: the page's table is the sweep's, `--first` finds the first row past
/// the stall at each setting, and `volar stall` has the stall between that row
/// and the one before it.
fn stall_margin_of_flaps(page: &str, dir: &Path) {
    let csv = std::fs::read_to_string(dir.join("flap-stall.csv")).unwrap();
    let t = volar_aero::sweep::read_sweep_file_csv(&csv).unwrap();
    assert_eq!(
        (t.rows.len(), &t.parameters[..]),
        (57, &["flap".to_string(), "alpha".into()][..])
    );
    let at = |name: &str| t.outputs.iter().position(|o| o == name).unwrap();
    let (cl, margin) = (at("CL"), at("stall_margin"));
    let row = |flap: usize, alpha: usize| t.rows[19 * flap + alpha].result.as_ref().unwrap();
    let mut table = String::new();
    for alpha in [0, 8, 13, 14, 15, 16, 17] {
        table += &format!("| {alpha} |");
        for flap in 0..3 {
            let r = row(flap, alpha);
            table += &format!(" {:.3} | {:.1} |", r[cl], r[margin]);
        }
        table += "\n";
    }
    assert!(page.contains(&format!("{table}\n")), "{table}");
    let out = run(
        dir,
        "volar sweep --summary flap-stall.csv --first stall_margin=0 --per flap",
    );
    let first: Vec<String> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .skip(1)
        .map(|l| l.split(',').take(2).collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(first, ["0 17", "10 16", "20 15"]);
    // T3675, T3676: the stall between two rows, by the line through the last
    // two rows before it, and the one across it.
    let line = "volar sweep --summary flap-stall.csv --first stall_margin=0 --per flap --between";
    let between: Vec<f64> = String::from_utf8(run(dir, line).stdout)
        .unwrap()
        .lines()
        .skip(1)
        .map(|l| l.split(',').nth(1).unwrap().parse().unwrap())
        .collect();
    assert_eq!(between.len(), 3);
    let mut ways = String::new();
    for (flap, past) in [(0, 17), (10, 16), (20, 15)] {
        let line = format!(
            "volar stall flap-wing/wing.avl --alpha 0:18:19 --control flap={flap} -o flap-stall-{flap}-again.csv"
        );
        let said = String::from_utf8(run(dir, &line).stderr).unwrap();
        let (_, after) = said.split_once("stall starts at alpha ").expect("an onset");
        let onset: f64 = after.split_once(" deg").unwrap().0.parse().unwrap();
        assert!(
            onset > f64::from(past - 1) && onset <= f64::from(past),
            "{flap}: {onset}"
        );
        let k = usize::try_from(past).unwrap();
        let j = usize::try_from(flap / 10).unwrap();
        assert!(row(j, k)[margin] < 0.0 && row(j, k - 1)[margin] > 0.0);
        let (a, b, c) = (
            row(j, k - 2)[margin],
            row(j, k - 1)[margin],
            row(j, k)[margin],
        );
        let across = f64::from(past - 1) + b / (b - c);
        let before = f64::from(past - 1) + b / (a - b);
        assert!(
            (before - onset).abs() < 0.02,
            "{flap}: {before} for {onset}"
        );
        assert!(onset - across > 0.15, "{flap}: {across} for {onset}");
        assert!((between[j] - before).abs() < 1e-12, "{flap}: {between:?}");
        ways += &format!("| {flap} | {onset:.2} | {before:.2} | {across:.2} |\n");
        if flap == 20 {
            assert!(page.contains(&format!("the first stalled strip at {onset:.2} degrees")));
        }
    }
    assert!(page.contains(&format!("|\n{ways}\n")), "{ways}");
}

/// T2688: the least sweep angle the page names is the first row of the sweep
/// with no strip past, for good; `volar solve --critical-mach` on the edited
/// wing agrees on both sides of it, and says which strips are last.
fn least_sweep_angle(page: &str, dir: &Path) {
    let csv = std::fs::read_to_string(dir.join("sweep-angle.csv")).unwrap();
    let t = volar_aero::sweep::read_sweep_file_csv(&csv).unwrap();
    assert_eq!(t.rows.len(), 71);
    let column = |name: &str| -> Vec<f64> {
        let k = t.outputs.iter().position(|o| o == name).unwrap();
        t.rows
            .iter()
            .map(|r| r.result.as_ref().unwrap()[k])
            .collect()
    };
    let (cl, cdff, past) = (column("CL"), column("CDff"), column("past_mcr"));
    assert!(cl.iter().all(|c| (c - 0.5).abs() < 1e-12), "{cl:?}");
    // The count never rises again as the wing sweeps.
    assert!(past.windows(2).all(|p| p[1] <= p[0]), "{past:?}");
    let degrees = |k: usize| (t.rows[k].values[0] / 5.0).atan().to_degrees();
    let first = past.iter().position(|p| *p == 0.0).unwrap();
    let mut table = String::new();
    for xle in [0.0, 1.5, 2.0, 2.5, 2.75, 2.8, 2.85, 3.5] {
        let k = t
            .rows
            .iter()
            .position(|r| (r.values[0] - xle).abs() < 1e-9)
            .unwrap();
        table += &format!(
            "| {xle:.2} | {:.1} | {} | {:.5} |\n",
            degrees(k),
            past[k],
            cdff[k]
        );
    }
    assert!(page.contains(&format!("{table}\n")), "{table}");
    assert!((t.rows[first].values[0] - 2.85).abs() < 1e-9);
    // `--first past_mcr=0` prints that row's line.
    let out = run(
        dir,
        "volar sweep --summary sweep-angle.csv --first past_mcr=0",
    );
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("{}\n{}\n", lines[0], lines[first + 1])
    );
    assert!(page.contains(&format!("about {:.1} degrees", degrees(first))));
    assert_eq!(
        format!("{:.0}", 100.0 * (cdff[first] / cdff[0] - 1.0)),
        "10"
    );

    // The strips past, by surface and number, from the program's listing.
    let listed = |name: &str, kappa: &str| -> Vec<(usize, usize)> {
        let line = format!("volar solve {name}.avl --critical-mach --kappa {kappa}");
        let out = run(dir, &line);
        assert_eq!(out.status.code(), Some(0), "{line}");
        let text = String::from_utf8(out.stdout).unwrap();
        let text = &text[text.find("Critical Mach number of each strip").unwrap()..];
        let mut surface = 0;
        let mut strips = Vec::new();
        for l in text.lines() {
            let words: Vec<&str> = l.split_whitespace().collect();
            if words.first() == Some(&"Surface") {
                surface = words[2].parse().unwrap();
            } else if words.last() == Some(&"past") {
                assert!(!l.contains("strips"), "{l}");
                strips.push((surface, words[0].parse().unwrap()));
            }
        }
        strips
    };
    swept_wing(dir, "swept-wing-285", 2.85);
    assert_eq!(
        listed("swept-wing-28", "0.95"),
        [(1, 10), (1, 11), (2, 30), (2, 31)]
    );
    assert_eq!(listed("swept-wing-285", "0.95"), []);
    assert_eq!(listed("swept-wing-285", "0.87").len(), 40);
    // The first strips to clear are the tips (the last strip of each half).
    swept_wing(dir, "swept-wing-150", 1.5);
    let past = listed("swept-wing-150", "0.95");
    let clear: Vec<usize> = (1..=40)
        .filter(|k| past.iter().all(|(_, strip)| strip != k))
        .collect();
    assert_eq!(clear, [20, 40]);
}

/// The Python program of this machine: `python3`, or `python` as Windows
/// has it (whose `python3` may only open the store).
fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|p| {
        let out = Command::new(p).args(["-c", "print(3)"]).output();
        out.is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"3"))
    })
}

/// T2973: the mesh recipe's script gives the page's answers for the page's
/// three pipelines, and finds a collapsed triangle and a file with no solid.
/// GitHub's machines all have Python; one without it checks the page's
/// `volar stl` lines only.
#[test]
fn mesh_check_recipe() {
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let part = page
        .split("\n## ")
        .find(|s| s.starts_with("Check a mesh before a CFD run"))
        .unwrap();
    let block = |k: usize, start: &str| -> &str {
        let b = part.split(start).nth(k + 1).unwrap();
        &b[..b.find("```").unwrap()]
    };
    let dir = sample_copy();
    std::fs::write(dir.join("check_mesh.py"), block(0, "```python\n")).unwrap();
    let python = python();
    assert!(python.is_some() || std::env::var_os("CI").is_none());
    let check = |json: &[u8], args: &str| {
        let out = Command::new(python?)
            .current_dir(&dir)
            .arg("check_mesh.py")
            .args(args.split(' '))
            .write_stdin(json)
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap().replace("\r\n", "\n");
        Some((out.status.code(), text(&out.stdout), text(&out.stderr)))
    };
    let mut answers = Vec::new();
    for k in 0..6 {
        let line = block(k, "```sh\n").trim_end();
        let (volar, script) = line.split_once(" | ").unwrap();
        let out = run(&dir, volar);
        assert!(out.status.success(), "{volar}");
        let args = script.strip_prefix("python3 check_mesh.py ").unwrap();
        let want = block(k, "```text\n").to_string();
        let want = match k {
            0 => (Some(0), want, String::new()),
            _ => (Some(1), String::new(), want),
        };
        let got = check(&out.stdout, args);
        if let Some(got) = got {
            assert_eq!(got, want, "{line}");
        }
        answers.push(out.stdout);
    }
    let edited = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut v: serde_json::Value = serde_json::from_slice(&answers[0]).unwrap();
        edit(&mut v);
        check(v.to_string().as_bytes(), "3.4")
    };
    let stops = |text: &str| Some((Some(1), String::new(), text.to_string()));
    let collapsed = edited(&|v| v["solids"][1]["collapsed"] = 2.into());
    let none = edited(&|v| v["solids"] = serde_json::json!([]));
    if python.is_some() {
        assert_eq!(collapsed, stops("Outer_Wing: 2 triangles collapse\n"));
        assert_eq!(none, stops("the span is 0, not 3.4\n"));
        // T2980: cells that fit, as the page says, and the limit itself; a
        // body (no thinnest section) is left alone.
        let passes = || Some((Some(0), block(0, "```text\n").to_string(), String::new()));
        assert_eq!(check(&answers[0], "3.4 0.0002"), passes());
        let at = |t: f64| {
            let mut v: serde_json::Value = serde_json::from_slice(&answers[0]).unwrap();
            for s in v["solids"].as_array_mut().unwrap() {
                s["thinnest"] = serde_json::Value::Null;
            }
            v["solids"][0]["thinnest"] = serde_json::json!({ "section": 2, "thickness": t });
            check(v.to_string().as_bytes(), "3.4 0.25")
        };
        assert_eq!(at(2.5), passes());
        assert_eq!(
            at(2.45),
            stops("Inner_Wing: section 2 is only 9.8 cells thick\n")
        );
        // T3109: a body's edge, 10 cells still pass, and T3120: a wing's nose,
        // 50 still pass; the edge across its trailing edge doesn't count.
        let edge = |solid: usize, key: &str, e: f64| {
            let mut v: serde_json::Value = serde_json::from_slice(&answers[0]).unwrap();
            for s in v["solids"].as_array_mut().unwrap() {
                if !s["thinnest"].is_null() {
                    s["thinnest"]["thickness"] = 99.0.into();
                }
            }
            let of = &mut v["solids"][solid];
            match key {
                "nose" => of[key]["edge"] = e.into(),
                _ => of[key][0] = e.into(),
            }
            check(v.to_string().as_bytes(), "3.4 0.25")
        };
        assert_eq!(edge(5, "edges", 2.5), passes());
        assert_eq!(
            edge(5, "edges", 2.55),
            stops("Fuse_pod: its shortest edge is 10.2 cells long, give --body-points more\n")
        );
        assert_eq!(edge(0, "edges", 99.0), passes());
        assert_eq!(edge(0, "nose", 12.5), passes());
        assert_eq!(
            edge(0, "nose", 12.75),
            stops("Inner_Wing: an edge at its nose is 51 cells long, give --chord-points more\n")
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3411: which sensitivities the mesh decides: the page's lines from its own
/// command and script, and the script's words at the edges of its rules.
#[test]
fn mesh_decides_recipe() {
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let part = page
        .split("\n## ")
        .find(|s| s.starts_with("Which of those numbers does the mesh decide?"))
        .unwrap();
    let block = |start: &str| -> &str {
        let b = part.split(start).nth(1).unwrap();
        &b[..b.find("```").unwrap()]
    };
    let dir = sample_copy();
    let sweep = workspace_root().join("tests/data/recipes/wing-span.toml");
    std::fs::copy(sweep, dir.join("wing-span.toml")).unwrap();
    std::fs::write(dir.join("mesh_decides.py"), block("```python\n")).unwrap();
    let (volar, script) = block("```sh\n").trim().split_once(" | python3 ").unwrap();
    assert_eq!(script, "mesh_decides.py");
    let out = run(&dir, volar);
    assert!(out.status.success(), "{volar}");
    // T3415: the note of the same command without the JSON.
    let note = part.split("```text\n").nth(2).unwrap();
    let note = &note[..note.find("```").unwrap()];
    let table = run(&dir, volar.strip_suffix(" --json").unwrap());
    assert_eq!(String::from_utf8_lossy(&table.stderr), note);
    let python = python();
    assert!(python.is_some() || std::env::var_os("CI").is_none());
    if let Some(python) = python {
        let said = |json: &[u8]| {
            let out = Command::new(python)
                .current_dir(&dir)
                .arg("mesh_decides.py")
                .write_stdin(json)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n")
        };
        let lines = said(&out.stdout);
        assert_eq!(lines, block("```text\n"));
        // T3415: the note counts what the script says.
        let count = |what: &str| lines.lines().filter(|l| l.ends_with(what)).count();
        let counts = format!(
            " {} of {} numbers changes sign and {} more ",
            count("the sign is the mesh's"),
            lines.lines().count(),
            count(" apart")
        );
        assert!(note.contains(&counts), "{counts}");
        let verdict = |own: f64, twice: f64| {
            let path = serde_json::json!({
                "path": "W.angle",
                "derivatives": { "CL": own },
                "doubled": { "derivatives": { "CL": twice } },
            });
            let line = said(
                serde_json::json!({ "paths": [path] })
                    .to_string()
                    .as_bytes(),
            );
            line.trim_end().rsplit("  ").next().unwrap().to_string()
        };
        assert_eq!(verdict(1.0, 0.9), "holds");
        assert_eq!(verdict(-1.0, -0.89), "11 % apart");
        assert_eq!(verdict(0.89, 1.0), "11 % apart");
        assert_eq!(verdict(1.0, -1.0), "the sign is the mesh's");
        assert_eq!(verdict(0.0, 1.0), "100 % apart");
        assert_eq!(verdict(0.0, 0.0), "holds");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2996: the same Mach numbers from one sweep file at three lift
/// coefficients: the page's lines, whose `CL` 0.5 is the loop's answer, a
/// row that failed is left out, and a curve without a rise says so.
#[test]
fn drag_divergence_sweep_recipe() {
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let part = page
        .split("\n## ")
        .find(|s| s.starts_with("The Mach number where the drag takes off"))
        .unwrap();
    let block = |k: usize, start: &str| -> &str {
        let b = part.split(start).nth(k).unwrap();
        &b[..b.find("```").unwrap()]
    };
    let dir = sample_copy();
    let data = workspace_root().join("tests/data");
    let polars = data.join("polars-b737/b737.polars");
    std::fs::copy(polars, dir.join("b737-wing.polars")).unwrap();
    std::fs::copy(data.join("polars/root.csv"), dir.join("root.csv")).unwrap();
    let toml = block(1, "```toml\n");
    std::fs::write(dir.join("b737-takeoff.toml"), toml).unwrap();
    std::fs::write(dir.join("takeoff.py"), block(2, "```python\n")).unwrap();
    let line = block(2, "```sh\n").trim();
    let (volar, script) = line.split_once(" | python3 ").unwrap();
    assert_eq!(script, "takeoff.py");
    let out = run(&dir, volar);
    assert!(out.status.success(), "{out:?}");
    let csv = String::from_utf8(out.stdout).unwrap();
    // The loop's Mach numbers, and its table's CD and wave drag at CL 0.5.
    let table: Vec<String> = csv
        .lines()
        .skip(1)
        .map(|l| l.split(',').collect::<Vec<_>>())
        .filter(|c| c[1] == "0.5")
        .map(|c| {
            let n = |k: usize| -> f64 { c[k].parse().unwrap() };
            format!("{:.2}  {:.5}  {:.5}", n(0), n(2), n(6))
        })
        .collect();
    let want: Vec<&str> = block(1, "```text\n").lines().collect();
    assert_eq!(table, want[1..want.len() - 1]);
    let lines = block(2, "```text\n");
    let mach = want[want.len() - 1].rsplit(' ').next().unwrap();
    assert!(lines.contains(&format!("CL 0.5: drag divergence at Mach {mach}\n")));
    let python = python();
    assert!(python.is_some() || std::env::var_os("CI").is_none());
    if let Some(python) = python {
        let script = |csv: &str| {
            let out = Command::new(python)
                .current_dir(&dir)
                .arg("takeoff.py")
                .write_stdin(csv.to_string())
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n")
        };
        assert_eq!(script(&csv), lines);
        let rows: Vec<&str> = csv.lines().collect();
        let head = format!("{}\n", rows[0]);
        let commas = rows[0].matches(',').count() - 2;
        let failed = format!("{head}0.68,0.5{}no trim\n", ",".repeat(commas + 1));
        assert_eq!(
            failed.lines().nth(1).unwrap().matches(',').count(),
            commas + 2
        );
        assert_eq!(script(&csv.replacen(&head, &failed, 1)), lines);
        // Up to Mach 0.74 no drag rises that fast.
        let low = rows[..10].join("\n") + "\n";
        let none = "drag divergence not between these Mach numbers";
        assert_eq!(
            script(&low),
            format!("CL 0.4: {none}\nCL 0.5: {none}\nCL 0.6: {none}\n")
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2998: the glide recipe's script gives the page's table for the page's
/// command, and the words are the table's.
#[test]
fn glide_recipe() {
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let part = page
        .split("\n## ")
        .find(|s| s.starts_with("How far does it glide"))
        .unwrap();
    let block = |start: &str| -> &str {
        let b = part.split(start).nth(1).unwrap();
        &b[..b.find("```").unwrap()]
    };
    let dir = sample_copy();
    std::fs::copy(dir.join("test.avl"), dir.join("test-polars.avl")).unwrap();
    let polars = workspace_root().join("tests/data/polars");
    for (from, to) in [
        ("test.run", "test-polars.run"),
        ("stall.polars", "stall.polars"),
        ("stall.csv", "stall.csv"),
    ] {
        std::fs::copy(polars.join(from), dir.join(to)).unwrap();
    }
    std::fs::write(dir.join("glide.py"), block("```python\n")).unwrap();
    let line = block("```console\n").trim().strip_prefix("$ ").unwrap();
    let out = run(&dir, line);
    assert!(out.status.success());
    // T3744: the page's words of the best glide are the command's own, and the
    // numbers its JSON's.
    let told = String::from_utf8(out.stderr).unwrap();
    let json = run(&dir, &line.replace("-o glide.csv", "--json -q"));
    let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let best = &json["best_glide"];
    let number = |v: &serde_json::Value, k: &str| v[k].as_f64().unwrap();
    let words = part.split_whitespace().collect::<Vec<_>>().join(" ");
    let (glide, alpha) = (number(best, "CL/CD"), number(best, "alpha"));
    let given = format!("`CL/CD`: {glide:.2} at {alpha} degrees of the angles given");
    assert!(words.contains(&given), "{given}");
    let best = &best["refined"];
    let (glide, alpha) = (number(best, "CL/CD"), number(best, "alpha"));
    let said = format!("the best glide CL/CD is {glide:.2} at {alpha:.4} deg");
    assert!(
        told.contains(&said) && words.contains(&format!("`{said}`")),
        "{said}"
    );
    let path = (1.0 / glide).atan().to_degrees();
    let path = format!("That is a path {path:.2} degrees down.");
    assert!(words.contains(&path), "{path}");
    // T3972: with a fuselage's drag, here and in docs/stall.md.
    let other = part.split("```console\n").nth(2).unwrap();
    let other = other.lines().next().unwrap().strip_prefix("$ ").unwrap();
    let json = run(&dir, &other.replace("-o glide.csv --force", "--json -q"));
    let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let less = &json["best_glide"]["refined"];
    assert_eq!(json["best_glide"]["other_drag"], 0.02);
    let (less, at) = (number(less, "CL/CD"), number(less, "alpha"));
    let said = format!("glides {less:.2} to 1 instead of {glide:.2}");
    assert!(words.contains(&said), "{said}");
    let said = format!("at {at} degrees instead of {alpha}:");
    assert!(words.contains(&said), "{said}");
    let said = format!("says {less:.2} at {at:.4} deg.");
    let stall = volar_testdata::doc_text("docs/stall.md");
    assert!(stall.contains(&said), "{said}");
    let python = python();
    assert!(python.is_some() || std::env::var_os("CI").is_none());
    if let Some(python) = python {
        let args = block("```sh\n").trim().split(' ').skip(1);
        let out = Command::new(python)
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap().replace("\r\n", "\n");
        assert_eq!(text(&out.stderr), "");
        assert_eq!(text(&out.stdout), block("```text\n"));
    }

    // The words, from the table.
    let rows: Vec<Vec<f64>> = block("```text\n")
        .lines()
        .skip(1)
        .map(|l| {
            let of = l.split_whitespace().take(7);
            of.map(|w| w.parse().unwrap()).collect()
        })
        .collect();
    let at = |alpha: f64| rows.iter().find(|r| r[0] == alpha).unwrap();
    let (best, most, last) = (at(-2.0), at(13.0), at(20.0));
    assert!(rows.iter().all(|r| r[4] <= best[4] && r[1] <= most[1]));
    let said = format!("glide is {} to 1, at {} degrees", best[4], best[0]);
    assert!(part.contains(&said), "{said}");
    assert!((1.95..2.05).contains(&(most[5] / best[5])));
    assert!((3.7..4.0).contains(&(last[5] / best[5])));
    assert!(last[2] > most[2] && last[3] > most[3]);
    // stall.md's table says 0.0240 for the formula at 20 degrees.
    assert!((0.47..0.51).contains(&(0.0240 / last[3])));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2989: the drag divergence recipe's script gives the page's table and Mach
/// number for the page's loop, the supercritical section's too, stands
/// between the least critical Mach number and the last one solved, and says
/// so when the slope never reaches 0.1.
#[test]
fn drag_divergence_recipe() {
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let part = page
        .split("\n## ")
        .find(|s| s.starts_with("The Mach number where the drag takes off"))
        .unwrap();
    let block = |start: &str| -> &str {
        let b = part.split(start).nth(1).unwrap();
        &b[..b.find("```").unwrap()]
    };
    let dir = sample_copy();
    let data = workspace_root().join("tests/data");
    std::fs::copy(
        data.join("polars-b737/b737.polars"),
        dir.join("b737-wing.polars"),
    )
    .unwrap();
    std::fs::copy(data.join("polars/root.csv"), dir.join("root.csv")).unwrap();
    std::fs::write(dir.join("drag_divergence.py"), block("```python\n")).unwrap();
    let mut lines = block("```sh\n").lines().map(str::trim);
    let machs: Vec<&str> = lines
        .next()
        .and_then(|l| l.strip_prefix("for m in ")?.strip_suffix("; do"))
        .unwrap()
        .split(' ')
        .collect();
    let volar = lines.next().unwrap();
    assert_eq!(
        lines.collect::<Vec<_>>(),
        ["done | python3 drag_divergence.py"]
    );
    // The loop's lines, solved side by side.
    let trims = |machs: &[&str], line: &str| -> Vec<Vec<u8>> {
        std::thread::scope(|s| {
            let runs: Vec<_> = machs
                .iter()
                .map(|m| {
                    let line = line.replace("$m", m);
                    s.spawn(|| run(&dir, &{ line }))
                })
                .collect();
            runs.into_iter()
                .map(|r| {
                    let out = r.join().unwrap();
                    assert!(out.status.success(), "{out:?}");
                    out.stdout
                })
                .collect()
        })
    };
    let python = python();
    assert!(python.is_some() || std::env::var_os("CI").is_none());
    let script = |lines: &[Vec<u8>]| {
        let out = Command::new(python?)
            .current_dir(&dir)
            .arg("drag_divergence.py")
            .write_stdin(lines.concat())
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap().replace("\r\n", "\n");
        Some((out.status.code(), text(&out.stdout), text(&out.stderr)))
    };
    let answers = trims(&machs, volar);
    let want = block("```text\n");
    if let Some(got) = script(&answers) {
        assert_eq!(got, (Some(0), want.to_string(), String::new()));
        // Below the rise there is no answer: the table and the reason.
        let (code, table, why) = script(&answers[..3]).unwrap();
        assert_eq!(code, Some(1));
        assert_eq!(
            table,
            want.lines()
                .take(4)
                .fold(String::new(), |t, l| t + l + "\n")
        );
        assert_eq!(why, "dCD/dM doesn't reach 0.1 between these Mach numbers\n");
        // A better section's drag takes off later, as the page says.
        let later = volar.replace("0.87", "0.95");
        assert_ne!(later, volar);
        let later = trims(
            &["0.78", "0.80", "0.82", "0.84", "0.86", "0.88", "0.90"],
            &later,
        );
        let (code, text, _) = script(&later).unwrap();
        assert_eq!(code, Some(0));
        assert!(
            text.ends_with("\nDrag divergence at Mach 0.867\n"),
            "{text}"
        );
        assert!(part.contains("Mach 0.867 (seven runs from 0.78 to 0.90)"));
    }
    let number =
        |text: &str| -> f64 { text.trim_end().rsplit(' ').next().unwrap().parse().unwrap() };
    let divergence = number(want);
    let critical = trims(&["0.78"], &format!("{volar} --critical-mach"));
    let v: serde_json::Value = serde_json::from_slice(&critical[0]).unwrap();
    let least = v["cases"][0]["surfaces"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["strips"].as_array().unwrap())
        .map(|s| s["mcr"].as_f64().unwrap())
        .fold(f64::INFINITY, f64::min);
    assert!(least < divergence && divergence < number(machs[machs.len() - 1]));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3270: the downwash slope recipe: the table the page shows is the end of
/// `volar compare`'s text, its slope is the one of two solves closer together,
/// and what is left of the tail's own part is what is left of its lift slope
/// beside the same tail without the wing.
#[test]
fn downwash_slope_recipe() {
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let dir = sample_copy();
    let run = |args: &[&str]| {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let bd = std::fs::read_to_string(dir.join("bd.avl")).unwrap();
    let bd = bd.replace("\r\n", "\n");
    let wing = bd.find("SURFACE\nWING\n").unwrap();
    let next = wing + 8 + bd[wing + 8..].find("SURFACE\n").unwrap();
    std::fs::write(dir.join("tail.avl"), [&bd[..wing], &bd[next..]].concat()).unwrap();
    std::fs::copy(dir.join("bd.run"), dir.join("tail.run")).unwrap();
    let solve = |model: &str, alpha: &str| {
        let file = format!("{model}{alpha}.json");
        let (avl, elevator) = (format!("{model}.avl"), "--control=elevator=0");
        let args = ["solve", &avl, "--alpha", alpha, elevator, "-q", "--json"];
        run(&[&args[..], &["--elements=normalwash", "--output", &file]].concat());
        file
    };
    // A comparison: its text, the change of each source's average, and of
    // the tail's `CL_surface`.
    let slopes = |model: &str, high: &str, low: &str| {
        let (high, low) = (solve(model, high), solve(model, low));
        let v: serde_json::Value =
            serde_json::from_str(&run(&["compare", &high, &low, "--json"])).unwrap();
        let c = &v["cases"][0];
        let by_source: Vec<(String, f64)> = (c["downwash"].as_array().unwrap().iter())
            .map(|r| {
                let of = format!("{} from {}", r["surface"], r["from"]).replace('"', "");
                (of, r["change"].as_f64().unwrap())
            })
            .collect();
        let tail = c["surfaces"].as_array().unwrap().iter();
        let tail = tail.clone().find(|s| s["name"] == "Horizontal tail");
        let lift = tail.unwrap()["CL_surface"]["change"].as_f64().unwrap();
        (run(&["compare", &high, &low]), by_source, lift)
    };
    let of = |rows: &[(String, f64)], from: &str| {
        let name = format!("Horizontal tail from {from}");
        rows.iter().find(|(n, _)| *n == name).unwrap().1
    };
    let (text, rows, lift) = slopes("bd", "3", "2");
    let table = &text[text.find("Downwash by source").unwrap()..];
    assert!(page.contains(&format!("```text\n{table}```\n")), "{table}");
    assert_eq!(rows.len(), 3);

    let wing = of(&rows, "WING");
    let (_, close, _) = slopes("bd", "2.75", "2.25");
    let center = 2.0 * of(&close, "WING");
    assert!(
        (wing - center).abs() < 2e-4 * center.abs(),
        "{wing} {center}"
    );
    // The flow through the tail is 0: its own part takes the rest.
    assert!(rows.iter().map(|r| r.1).sum::<f64>().abs() < 1e-3);
    let kept = -of(&rows, "itself") / of(&rows, "the flight speed");
    assert!((kept - (1.0 + wing / of(&rows, "the flight speed"))).abs() < 1e-3);

    let (_, alone, lift_alone) = slopes("tail", "3", "2");
    assert!(alone.is_empty());
    assert!(
        (lift / lift_alone - kept).abs() < 0.005,
        "{lift} {lift_alone}"
    );
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let says = [
        format!("grows by {:.2} degrees per degree", -wing),
        format!("the tail keeps {kept:.2} of the change"),
        format!("`CL_surface` grows by {lift:.4} in this comparison, and by {lift_alone:.4}"),
    ];
    for say in says {
        assert!(page.contains(&say), "{say}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
