//! T2792: `volar survey`, the off-body flow survey as a command.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_testdata::{runs_dir, workspace_root};

fn scratch(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("volar-survey-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn survey(dir: &Path, sample: &str, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("survey")
        .arg(runs_dir().join(sample))
        .arg("--quiet")
        .args(args)
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

/// The CSV's numbers, row by row.
fn rows(csv: &str) -> Vec<Vec<f64>> {
    let mut lines = csv.lines();
    assert_eq!(
        lines.next(),
        Some("x,y,z,vx,vy,vz,v,mach,alpha_deg,beta_deg,cp0")
    );
    lines
        .map(|l| l.split(',').map(|n| n.parse().unwrap()).collect())
        .collect()
}

/// The listing is the one AVL recorded in `OB` for the same points, with
/// the points from a file, a line and a grid.
#[test]
fn it_is_the_listing_of_ob() {
    let dir = scratch("ob");
    let data = workspace_root().join("tests/data/offbody");
    let recorded = |name: &str| -> String {
        let log = std::fs::read_to_string(data.join(name)).unwrap();
        let rule = " ---------------------------------------------------------------\n";
        let at = log.find("\n**** AVL Off-Body Flow Survey ****\n").unwrap();
        let end = at + log[at..].find(rule).unwrap() + rule.len();
        format!("{rule}{}", &log[at..end])
    };
    std::fs::write(dir.join("bd.txt"), "0 0 5\n10 -20 3\n-20.0,0.0,0.0\n").unwrap();
    std::fs::write(
        dir.join("three.txt"),
        "1.1 .5 .2\n2.6\t-1 .05 ! aft\n\n.1 3 -5e-2\n",
    )
    .unwrap();
    let bd = text(&survey(&dir, "bd.avl", &["--points", "bd.txt"]));
    // `T` moved AVL's points by (0.1, 0, -0.05) after they were made.
    let vanilla = text(&survey(
        &dir,
        "vanilla.avl",
        &[
            "--points",
            "three.txt",
            "--line=-0.9,0,0.45:3.1,0,0.45:5",
            "--grid=1.1,-2,-0.55:1.1,2,-0.55:1.1,2,0.45:1.1,-2,0.45:3:2",
        ],
    ));
    let plain = |s: &str| {
        s.replace("-0.000000", " 0.000000")
            .replace("-0.0000 ", " 0.0000 ")
    };
    for (ours, log) in [(bd, "bd-moves.log"), (vanilla, "vanilla-survey.log")] {
        let avl = recorded(log);
        assert_eq!(ours.lines().count(), avl.lines().count(), "{log}");
        if volar_testdata::GLIBC_MATH {
            assert_eq!(plain(&ours), plain(&avl), "{log}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The CSV holds the listing's numbers with every digit, reads back as a
/// points file, and goes to `--output`.
#[test]
fn the_csv_has_the_listings_numbers() {
    let dir = scratch("csv");
    let args = ["--case", "2", "--mach", "0.3", "--line=-2,1,1:6,1,1:9"];
    let listing = text(&survey(&dir, "vanilla.avl", &args));
    let csv = text(&survey(
        &dir,
        "vanilla.avl",
        &[&args[..], &["--csv"]].concat(),
    ));
    let numbers = rows(&csv);
    let listed: Vec<Vec<f64>> = listing
        .lines()
        .filter(|l| l.len() > 100 && !l.contains("Vx"))
        .map(|l| {
            let mut n = l.split_whitespace().map(|n| n.parse().unwrap());
            n.next();
            n.collect()
        })
        .collect();
    assert_eq!((numbers.len(), listed.len()), (9, 9));
    for (a, b) in numbers.iter().flatten().zip(listed.iter().flatten()) {
        assert!((a - b).abs() <= 0.500_001e-6, "{a} {b}");
    }
    for r in &numbers {
        let v = (r[3] * r[3] + r[4] * r[4] + r[5] * r[5]).sqrt();
        assert!((r[6] - v).abs() < 1e-15 && (r[7] - 0.3 * v).abs() < 1e-15);
        assert!((r[10] - (1.0 - v * v)).abs() < 1e-15);
    }
    let o = survey(
        &dir,
        "vanilla.avl",
        &[&args[..], &["--csv", "-o", "s.csv"]].concat(),
    );
    assert_eq!(text(&o), "");
    assert_eq!(std::fs::read_to_string(dir.join("s.csv")).unwrap(), csv);
    let again = ["--case", "2", "--mach", "0.3", "--csv", "--points", "s.csv"];
    assert_eq!(text(&survey(&dir, "vanilla.avl", &again)), csv);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A point's velocity does not depend on how many others there are, also
/// for as many points as the sample has vortices (294), where AVL's `OB`
/// uses the cores meant for control points, and past a thousand.
#[test]
fn a_point_stands_for_itself() {
    let dir = scratch("alone");
    let of = |spec: &str| rows(&text(&survey(&dir, "vanilla.avl", &["--csv", spec])));
    let all = of("--grid=0.6,-3,0.02:0.6,3,0.02:1.2,3,0.02:1.2,-3,0.02:49:6");
    assert_eq!(all.len(), 294);
    let more = of("--grid=0.6,-3,0.02:0.6,3,0.02:1.2,3,0.02:1.2,-3,0.02:241:6");
    assert_eq!(more.len(), 1446);
    for (i, row) in all.iter().enumerate() {
        let same = &more[(i / 6) * 5 * 6 + i % 6];
        for (a, b) in row.iter().zip(same) {
            assert!((a - b).abs() < 1e-9 * (1.0 + a.abs()), "{i}: {a} {b}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What is refused, and that a bad line of a file is named.
#[test]
fn refusals() {
    let dir = scratch("bad");
    for (name, body, why) in [
        (
            "two.txt",
            "x,y,z\n1 2 3\n4 5\n",
            "two.txt:3: a point needs three numbers x y z, not 2",
        ),
        (
            "word.txt",
            "1 2 3\n1 b 3\n",
            "word.txt:2: 'b' is not a number",
        ),
        (
            "head.txt",
            "1 2 3\nx y z\n",
            "head.txt:2: 'x' is not a number",
        ),
        (
            "inf.txt",
            "\n# far\n1 2 inf\n",
            "inf.txt:3: 'inf' is not finite",
        ),
        ("none.txt", "# nothing\n\n", "none.txt holds no points"),
    ] {
        std::fs::write(dir.join(name), body).unwrap();
        let out = survey(&dir, "vanilla.avl", &["--points", name]);
        assert_eq!(out.status.code(), Some(1), "{name}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            format!("volar survey: {why}\n")
        );
        assert!(out.stdout.is_empty());
    }
    let out = survey(&dir, "vanilla.avl", &["--points", "missing.txt"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("can't read missing.txt: "));
    for args in [
        &[][..],
        &["--line=0,0,0:1,1,1:1"],
        &["--grid=0,0,0:1,1,1:3"],
    ] {
        assert_eq!(
            survey(&dir, "vanilla.avl", args).status.code(),
            Some(2),
            "{args:?}"
        );
    }
    let out = survey(
        &dir,
        "vanilla.avl",
        &["--case", "9", "--line=0,0,0:1,1,1:2"],
    );
    assert_eq!(out.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--vtk` (T2803), read back strictly: the CSV's numbers, a vertex per
/// point of a file, a line per `--line` and the quads of two `--grid`s,
/// whose areas add up to the patches'.
#[test]
fn the_vtk_file_has_the_csvs_numbers_and_the_shapes() {
    let dir = scratch("vtk");
    std::fs::write(dir.join("p.txt"), "0 0 2\n-1 .5 2.5\n1 -.5 3\n").unwrap();
    let args = [
        "--alpha=4",
        "--beta=-3",
        "--mach=0.3",
        "--grid=6,-6,3:6,6,3:9,6,3:9,-6,3:5:4",
        "--line=-1,0,4:4,0,4:6",
        "--points=p.txt",
        "--grid=0,0,5:0,2,5:0,2,8:0,0,8:2:3",
        "--line=0,0,6:0,1,6:2",
    ];
    let run = |f: &str| text(&survey(&dir, "vanilla.avl", &[&args[..], &[f]].concat()));
    let (vtk, csv) = (run("--vtk"), rows(&run("--csv")));
    let n = 3 + 6 + 2 + 20 + 6;
    assert_eq!(csv.len(), n);
    let mut lines = vtk.lines();
    let mut take = |k: usize| -> Vec<&str> {
        let some: Vec<&str> = lines.by_ref().take(k).collect();
        assert_eq!(some.len(), k, "the file ends early");
        some
    };
    assert_eq!(
        take(5),
        [
            "# vtk DataFile Version 3.0",
            "VOLAR flow survey",
            "ASCII",
            "DATASET POLYDATA",
            "POINTS 37 double"
        ]
    );
    let real = |l: &str| -> Vec<f64> { l.split(' ').map(|x| x.parse().unwrap()).collect() };
    let points: Vec<Vec<f64>> = take(n).into_iter().map(real).collect();
    for (p, row) in points.iter().zip(&csv) {
        assert_eq!(p[..], row[..3]);
    }
    let cells = |l: Vec<&str>| -> Vec<Vec<usize>> {
        l.into_iter()
            .map(|l| {
                let v: Vec<usize> = l.split(' ').map(|x| x.parse().unwrap()).collect();
                assert_eq!(v[0], v.len() - 1);
                v[1..].to_vec()
            })
            .collect()
    };
    assert_eq!(take(1), ["VERTICES 3 6"]);
    assert_eq!(cells(take(3)), [[0], [1], [2]]);
    assert_eq!(take(1), ["LINES 2 10"]);
    assert_eq!(cells(take(2)), [vec![3, 4, 5, 6, 7, 8], vec![9, 10]]);
    // (5 - 1) (4 - 1) and (2 - 1) (3 - 1).
    assert_eq!(take(1), ["POLYGONS 14 70"]);
    let quads = cells(take(14));
    let area = |q: &Vec<usize>| -> [f64; 3] {
        let d = |a: usize, b: usize| [0, 1, 2].map(|i| points[q[b]][i] - points[q[a]][i]);
        let (u, v) = (d(0, 2), d(1, 3));
        [
            0.5 * (u[1] * v[2] - u[2] * v[1]),
            0.5 * (u[2] * v[0] - u[0] * v[2]),
            0.5 * (u[0] * v[1] - u[1] * v[0]),
        ]
    };
    for (part, first, size, normal) in [
        (&quads[..12], 11, 3.0, [0.0, 0.0, -1.0]),
        (&quads[12..], 31, 3.0, [1.0, 0.0, 0.0]),
    ] {
        for q in part {
            assert!(q.iter().all(|&i| i >= first), "{q:?}");
            for (a, n) in area(q).iter().zip(normal) {
                assert!((a - n * size).abs() < 1e-12, "{q:?}: {:?}", area(q));
            }
        }
    }
    assert_eq!(take(2), ["POINT_DATA 37", "VECTORS velocity double"]);
    for (l, row) in take(n).into_iter().zip(&csv) {
        assert_eq!(real(l)[..], row[3..6]);
    }
    let names = ["speed", "mach", "alpha_deg", "beta_deg", "cp0"];
    for (k, name) in names.iter().enumerate() {
        let head = format!("SCALARS {name} double 1");
        assert_eq!(take(2), [head.as_str(), "LOOKUP_TABLE default"]);
        for (l, row) in take(n).into_iter().zip(&csv) {
            assert_eq!(real(l), [row[6 + k]], "{name}");
        }
    }
    assert_eq!(lines.next(), None);
    // Only the kinds of cells there are.
    let one = survey(&dir, "vanilla.avl", &["--points=p.txt", "--vtk"]);
    let one = text(&one);
    assert!(one.contains("\nVERTICES 3 6\n"));
    assert!(!one.contains("LINES") && !one.contains("POLYGONS"));
    for other in ["--csv", "--json"] {
        let out = survey(&dir, "vanilla.avl", &["--points=p.txt", "--vtk", other]);
        assert_eq!(out.status.code(), Some(2), "{other}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2855: `--state-from` surveys the state another command's JSON holds:
/// the run case's own solved state (a banked turn, with its rates) gives the
/// run case's own flow, and another trim's state gives the flow of the
/// options it stands for, but for its rates, which have none.
#[test]
fn a_state_from_another_command_is_surveyed() {
    let dir = scratch("state");
    let state = |args: &[&str]| -> serde_json::Value {
        let out = Command::cargo_bin("volar")
            .unwrap()
            .current_dir(volar_testdata::runs_dir())
            .args(args)
            .args(["--case", "2", "--json", "--quiet"])
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let file = dir.join("state.json");
    let own = [
        "--case",
        "2",
        "--csv",
        "--grid=60,-20,-5:60,20,-5:60,20,10:60,-20,10:4:3",
    ];
    let flow = |extra: &[&str]| -> Vec<Vec<f64>> {
        let out = survey(&dir, "bd.avl", &[&own[..], extra].concat());
        rows(&text(&out))
    };
    let at = |json: &serde_json::Value| {
        std::fs::write(&file, json.to_string()).unwrap();
        flow(&["--state-from", file.to_str().unwrap()])
    };
    let largest = |a: &[Vec<f64>], b: &[Vec<f64>]| {
        assert_eq!((a.len(), b.len()), (12, 12));
        a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f64::max)
    };
    let solved = state(&["solve", "bd.avl"]);
    assert!(solved["cases"][0]["state"]["r'b/2V"].as_f64().unwrap() > 1e-3);
    // The angles are printed in degrees: a last digit of them, no more.
    let same = largest(&at(&solved), &flow(&[]));
    assert!(same <= 1e-12, "{same:e}");

    let mut trim = state(&["trim", "bd.avl", "--velocity", "7"]);
    let turning = at(&trim);
    for key in ["p'b/2V", "qc/2V", "r'b/2V"] {
        trim["cases"][0]["state"][key] = serde_json::json!(0.0);
    }
    let c = &trim["cases"][0];
    let mut options = vec![
        format!("--alpha={}", c["state"]["alpha"]),
        format!("--beta={}", c["state"]["beta"]),
    ];
    for k in c["controls"].as_array().unwrap() {
        options.push(format!(
            "--control={}={}",
            k["name"].as_str().unwrap(),
            k["deflection"]
        ));
    }
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    // Without rates in the state, the run case's own stay, as with options.
    let still = at(&trim);
    assert_eq!(flow(&options), still);
    assert!(largest(&turning, &still) > 1e-3);

    let refused = survey(
        &dir,
        "bd.avl",
        &[&own[..], &["--state-from", "none.json"]].concat(),
    );
    assert_eq!(refused.status.code(), Some(1));
    let why = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(
        why.starts_with("volar survey: can't read none.json: "),
        "{why}"
    );
    let both = survey(
        &dir,
        "bd.avl",
        &[&own[..], &["--state-from", "s.json", "--alpha", "1"]].concat(),
    );
    assert_eq!(both.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T3187: without points the program names the three options that give them;
/// together they are taken in turn.
#[test]
fn the_options_that_give_points() {
    let path = workspace_root().join("reference/avl-3.52/runs/plane.avl");
    let volar = |args: &[&str]| {
        assert_cmd::Command::cargo_bin("volar")
            .unwrap()
            .arg("survey")
            .arg(&path)
            .args(args)
            .output()
            .unwrap()
    };
    let out = volar(&[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let said = String::from_utf8(out.stderr).unwrap();
    let given = "<--points <FILE>|--line <X,Y,Z:X,Y,Z:COUNT>|--grid <P1:P2:P3:P4:N:M>>";
    let want = format!(
        "error: the following required arguments were not provided:\n  {given}\n\nUsage: volar \
         survey {given} <FILE>\n"
    );
    assert!(said.starts_with(&want), "{said}");
    let (line, grid) = ("--line=9,0,0:9,1,0:3", "--grid=9,0,1:9,1,1:9,1,2:9,0,2:2:2");
    let rows = |args: &[&str]| -> Vec<String> {
        let out = volar(args);
        assert!(out.status.success(), "{args:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        text.lines().skip(1).map(str::to_string).collect()
    };
    let both = rows(&["--csv", line, grid]);
    assert_eq!(both.len(), 7);
    assert_eq!(
        both,
        [rows(&["--csv", line]), rows(&["--csv", grid])].concat()
    );
}
