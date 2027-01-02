//! T3667, T3668: the `[output]` columns `stall_margin` and `stalled_strips` of
//! a sweep file with section polars.
//!
//! - test.avl over the angle of attack and the flap, over the lift
//!   coefficient, and over the angle alone with nothing to trim: both cells of
//!   each point are the least margin and the count of the stalled strips of
//!   `volar trim --decamber --json` or `volar solve --decamber --json` at that
//!   state, bit for bit, before and past the stall;
//! - a changed geometry is solved as its edited `.avl` file, and a design
//!   variable as `volar solve --design`;
//! - flap tables in the side file count, and are refused without a stall column;
//!   a flap without one is said (T3770);
//! - a point whose polars end too early leaves `NaN` in the two cells, where
//!   `volar trim --decamber` fails, and keeps the rest of its row;
//! - `extend_polars = true` (T3674) carries the polars on as `volar trim
//!   --decamber --extend-polars` does, for these two columns alone, and is
//!   refused without one of them and for polars that can't go on; the column
//!   `made_up_strips` (T3694) counts the strips of its `made_up`;
//! - without section polars the column is refused at its line, by a dry run too.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str], code: i32) -> (String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(code), "{args:?}: {err}");
    (String::from_utf8(out.stdout).unwrap(), err)
}

/// test.avl with a run case that trims Cm with the elevator, and two sets of
/// polars: `stall.polars` from -20 to 36 deg and `deep.polars` to 20 deg.
fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-stall-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for name in ["test.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(name), d.join(name)).unwrap();
    }
    let polars = workspace_root().join("tests/data/polars");
    for name in [
        "test.run",
        "stall.polars",
        "stall.csv",
        "deep.polars",
        "deep.csv",
    ] {
        std::fs::copy(polars.join(name), d.join(name)).unwrap();
    }
    d
}

const COLUMNS: &str = "[output]\ncolumns = [\"stall_margin\", \"CL\", \"stalled_strips\"]\n";

/// The sweep file of `parameters` (`path`, `values`) with `keys` in `[sweep]`,
/// run: its header and its rows' cells.
fn sweep(d: &Path, keys: &str, parameters: &[(&str, &str)]) -> (String, Vec<Vec<String>>) {
    let tables: String = parameters
        .iter()
        .map(|(path, values)| format!("[[parameter]]\npath = \"{path}\"\nvalues = [{values}]\n\n"))
        .collect();
    let text = format!("[sweep]\n{keys}\n{tables}{COLUMNS}");
    std::fs::write(d.join("s.toml"), text).unwrap();
    let (csv, _) = volar(d, &["sweep", "s.toml", "--no-summary"], 0);
    let mut lines = csv.lines();
    let head = lines.next().unwrap().to_string();
    let cells = |l: &str| l.split(',').map(str::to_string).collect();
    (head, lines.map(cells).collect())
}

/// The least margin, the lift coefficient and the count of the stalled strips
/// of `volar COMMAND ... --decamber --json`, as a sweep writes them.
fn state(d: &Path, command: &[&str], polars: &str) -> [String; 3] {
    let more = ["--polars", polars, "--decamber", "--json"];
    let (out, _) = volar(d, &[command, &more].concat(), 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    let case = &v["cases"][0];
    let of = &case["decambered"];
    let strips = of["strips"].as_array().unwrap();
    let least = strips
        .iter()
        .filter_map(|s| s["margin"].as_f64())
        .fold(f64::INFINITY, f64::min);
    assert!(least.is_finite());
    [
        least.to_string(),
        case["totals"]["CL"].as_f64().unwrap().to_string(),
        of["stalled"].as_array().unwrap().len().to_string(),
    ]
}

/// The place of `name` in the header `head`.
fn at(head: &str, name: &str) -> usize {
    let mut names = head.split(',');
    names.position(|c| c == name).unwrap()
}

/// A row's cells as [`state`] has them.
fn found(head: &str, row: &[String]) -> [String; 3] {
    ["stall_margin", "CL", "stalled_strips"].map(|c| row[at(head, c)].clone())
}

const STALL: &str = "model = \"test.avl\"\npolars = \"stall.polars\"\n";

#[test]
fn trimmed_points_equal_volar_trim() {
    let d = folder("trim");
    let (alphas, flaps) = (["-4", "0", "10", "11", "15"], ["0", "3"]);
    let (head, rows) = sweep(
        &d,
        STALL,
        &[("alpha", &alphas.join(", ")), ("flap", &flaps.join(", "))],
    );
    assert_eq!(
        head,
        "alpha,flap,CL,iterations,trim(elevator),clamped,stall_margin,stalled_strips,error"
    );
    assert_eq!(rows.len(), 10);
    let mut counts = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let alpha = format!("--alpha={}", alphas[k / 2]);
        let flap = format!("--control=flap={}", flaps[k % 2]);
        let want = state(&d, &["trim", "test.avl", &alpha, &flap], "stall.polars");
        assert_eq!(found(&head, row), want, "{alpha} {flap}");
        assert_eq!(row.last().unwrap(), "");
        let margin: f64 = want[0].parse().unwrap();
        assert_eq!(margin < 0.0, want[2] != "0", "{alpha} {flap}");
        counts.push(want[2].parse::<usize>().unwrap());
    }
    // From attached to stalled, and the flap stalls the wing a degree sooner.
    assert_eq!(counts[..5], [0, 0, 0, 0, 0]);
    assert!(counts[5..].iter().all(|n| *n > 0), "{counts:?}");

    // T3668: a trimmed lift, where alpha follows it; one that no angle reaches
    // keeps its error and has no margin.
    let lifts = ["0.4", "1.9", "60"];
    let run = std::fs::read_to_string(d.join("test.run")).unwrap();
    let lift = run.replacen(
        "alpha        ->  alpha       =   4.0",
        "alpha        ->  CL          =   0.4",
        1,
    );
    assert_ne!(lift, run);
    std::fs::write(d.join("lift.run"), lift).unwrap();
    let keys = format!("{STALL}run = \"lift.run\"\n");
    let (head, rows) = sweep(&d, &keys, &[("CL", &lifts.join(", "))]);
    assert!(head.starts_with("target(CL),CL,iterations,trim(alpha),trim(elevator),clamped,"));
    for (row, lift) in rows.iter().zip(lifts).take(2) {
        let cl = format!("--cl={lift}");
        let want = state(&d, &["trim", "test.avl", &cl], "stall.polars");
        assert_eq!(found(&head, row), want, "{cl}");
    }
    assert_eq!(found(&head, &rows[2]), ["", "", ""]);
    let error = rows[2].last().unwrap();
    assert!(
        error.starts_with("Cannot trim.  Alpha too large."),
        "{error}"
    );
}

#[test]
fn untrimmed_points_equal_volar_solve() {
    let d = folder("solve");
    let run = std::fs::read_to_string(d.join("test.run")).unwrap();
    let free = run.replace(
        "elevator     ->  Cm pitchmom =",
        "elevator     ->  elevator    =",
    );
    assert_ne!(free, run);
    std::fs::write(d.join("free.run"), free).unwrap();
    let keys = format!("{STALL}run = \"free.run\"\n");
    let alphas = ["-3.5", "0", "8.25", "14"];
    let (head, rows) = sweep(&d, &keys, &[("alpha", &alphas.join(", "))]);
    assert!(!head.contains("trim("), "{head}");
    for (row, alpha) in rows.iter().zip(alphas) {
        let alpha = format!("--alpha={alpha}");
        let solve = ["solve", "test.avl", "--run", "free.run", &alpha];
        assert_eq!(
            found(&head, row),
            state(&d, &solve, "stall.polars"),
            "{alpha}"
        );
    }
    assert_eq!(found(&head, &rows[1])[2], "0");
    assert_ne!(found(&head, &rows[3])[2], "0");
}

/// The wing's chord at its root changed, and testdes.avl's design variable.
#[test]
fn geometries_and_designs_are_solved_as_their_own() {
    let d = folder("geometry");
    let chords = ["0.9", "1.1", "1.2"];
    let (head, rows) = sweep(
        &d,
        STALL,
        &[
            ("Wing.section1.chord", &chords.join(", ")),
            ("alpha", "4, 11"),
        ],
    );
    let text = std::fs::read_to_string(d.join("test.avl")).unwrap();
    let file = volar_io::avl::parse_avl(&text).unwrap();
    std::fs::create_dir(d.join("one")).unwrap();
    for f in ["sd7037.dat", "test.run", "stall.polars", "stall.csv"] {
        std::fs::copy(d.join(f), d.join("one").join(f)).unwrap();
    }
    for (k, row) in rows.iter().enumerate() {
        let mut edited = file.clone();
        let chord = chords[k / 2].parse().unwrap();
        volar_io::avl::set_model_value(&mut edited, "Wing.section1.chord", chord).unwrap();
        std::fs::write(
            d.join("one/test.avl"),
            volar_io::avl::write_avl(&edited).unwrap(),
        )
        .unwrap();
        let alpha = format!("--alpha={}", ["4", "11"][k % 2]);
        let want = state(
            &d.join("one"),
            &["trim", "test.avl", &alpha],
            "stall.polars",
        );
        // The setup moved from the last geometry's is equal to rounding.
        for (got, want) in found(&head, row).iter().zip(&want) {
            let (a, b): (f64, f64) = (got.parse().unwrap(), want.parse().unwrap());
            assert!(
                (a - b).abs() <= 1e-9 * b.abs().max(1.0),
                "{chord} {alpha}: {a} {b}"
            );
        }
    }

    std::fs::copy(runs_dir().join("testdes.avl"), d.join("testdes.avl")).unwrap();
    std::fs::write(
        d.join("wing.polars"),
        "WING, 1, stall.csv\nWING, 2, stall.csv\n",
    )
    .unwrap();
    // test.run's case without the lines of its controls.
    let run = std::fs::read_to_string(d.join("test.run")).unwrap();
    let controls = [" flap ", " aileron ", " elevator ", " rudder "];
    let mine = |l: &&str| !controls.iter().any(|c| l.starts_with(c));
    let run: Vec<&str> = run.lines().filter(mine).collect();
    let run = run.join("\n") + "\n";
    std::fs::write(d.join("testdes.run"), run).unwrap();
    let keys = "model = \"testdes.avl\"\npolars = \"wing.polars\"\n";
    let (head, rows) = sweep(&d, keys, &[("Des1", "-2, 0, 3"), ("alpha", "12")]);
    for (row, design) in rows.iter().zip(["-2", "0", "3"]) {
        let design = format!("--design=Des1={design}");
        let solve = ["solve", "testdes.avl", "--alpha=12", &design];
        assert_eq!(
            found(&head, row),
            state(&d, &solve, "wing.polars"),
            "{design}"
        );
    }
    assert_ne!(found(&head, &rows[0])[0], found(&head, &rows[2])[0]);
}

/// tests/data/flap-tables' wing: each deflection's own polar counts for the
/// stall, and a sweep without a stall column refuses the table.
#[test]
fn flap_tables_count_for_the_stall() {
    let d = folder("flaps");
    let data = workspace_root().join("tests/data/flap-tables");
    for e in std::fs::read_dir(data).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, d.join(p.file_name().unwrap())).unwrap();
    }
    let keys = "model = \"wing.avl\"\npolars = \"wing.polars\"\n";
    let flaps = ["0", "5", "17.5"];
    let (head, rows) = sweep(&d, keys, &[("flap", &flaps.join(", ")), ("alpha", "6, 14")]);
    for (k, row) in rows.iter().enumerate() {
        let flap = format!("--control=flap={}", flaps[k / 2]);
        let alpha = format!("--alpha={}", ["6", "14"][k % 2]);
        let want = state(&d, &["solve", "wing.avl", &flap, &alpha], "wing.polars");
        assert_eq!(found(&head, row), want, "{flap} {alpha}");
    }
    let text = std::fs::read_to_string(d.join("s.toml")).unwrap();
    let plain = text.replace(COLUMNS, "[output]\ncolumns = [\"CL\"]\n");
    std::fs::write(d.join("s.toml"), plain).unwrap();
    let (_, err) = volar(&d, &["sweep", "s.toml"], 1);
    assert!(err.starts_with("volar sweep: line 3: "), "{err}");
    assert!(err.contains("line 4: "), "{err}");
}

/// T3770: a flap without a flap table is said by the run, the dry run and the
/// check, once and in the same words, when the sweep or its run case turns a
/// strip with a polar by a degree or more.
#[test]
fn a_flap_without_a_table_is_said() {
    let d = folder("bare");
    let data = workspace_root().join("tests/data/flap-tables");
    for e in std::fs::read_dir(data).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, d.join(p.file_name().unwrap())).unwrap();
    }
    let side = std::fs::read_to_string(d.join("wing.polars")).unwrap();
    let (sections, _) = side.split_once("flap ").unwrap();
    std::fs::write(d.join("bare.polars"), sections).unwrap();
    // Only the root, which the flap doesn't turn.
    std::fs::write(d.join("root.polars"), "Wing, 1, up.csv\n").unwrap();
    // The run case's own flap: set, and trimmed for no pitching moment.
    let run = std::fs::read_to_string(d.join("wing.run")).unwrap();
    let own = "flap         ->  flap        =   0.00000";
    for (name, to) in [
        ("set.run", "flap         ->  flap        =   -12.500"),
        ("trims.run", "flap         ->  Cm pitchmom =   0.00000"),
    ] {
        assert!(run.contains(own));
        std::fs::write(d.join(name), run.replace(own, to)).unwrap();
    }
    let flap = |values: &str| format!("[[parameter]]\npath = \"flap\"\nvalues = [{values}]\n");
    let alpha = "[[parameter]]\npath = \"alpha\"\nvalues = [2, 6]\n";
    let count = "stalled_strips";
    for (polars, more, tables, column, most) in [
        (
            "bare",
            "",
            &*flap("0, 17.5, 5"),
            "stall_margin",
            Some("17.5"),
        ),
        ("bare", "", &flap("-20, 1"), count, Some("20")),
        ("bare", "", &flap("0, 1"), count, Some("1")),
        ("bare", "", &flap("0, 0.99"), count, None),
        ("bare", "run = \"set.run\"", alpha, count, Some("12.5")),
        // The sweep's own values take the run case's place.
        ("bare", "run = \"set.run\"", &flap("0, 0.5"), count, None),
        ("bare", "run = \"trims.run\"", alpha, count, None),
        ("bare", "", alpha, count, None),
        ("bare", "", &flap("0, 17.5"), "CL", None),
        ("wing", "", &flap("0, 17.5"), count, None),
        ("root", "", &flap("0, 17.5"), count, None),
    ] {
        let text = format!(
            "[sweep]\nmodel = \"wing.avl\"\npolars = \"{polars}.polars\"\n{more}\n{tables}\
             [output]\ncolumns = [\"{column}\"]\n"
        );
        std::fs::write(d.join("s.toml"), &text).unwrap();
        let want = most.map(|most| {
            format!(
                "the side file has no flap table for flap, turned by up to {most} deg: the strips \
                 it turns stall as the section as drawn does, so the stall columns aren't those \
                 of the flapped wing; see https://github.com/KAISHI0424/VOLAR/blob/main/docs/\
                 stall.md#without-a-flap-table"
            )
        });
        for (args, who) in [
            (&["sweep", "s.toml", "--no-summary"][..], "sweep"),
            (&["sweep", "s.toml", "--dry-run"], "sweep"),
            (&["check", "s.toml"], "check"),
        ] {
            let (_, err) = volar(&d, args, 0);
            let said: Vec<&str> = err.lines().filter(|l| l.contains("flap table")).collect();
            let line = want.as_ref().map(|w| format!("volar {who}: note: {w}"));
            assert_eq!(said, line.iter().collect::<Vec<_>>(), "{args:?} {text}");
        }
        let (_, quiet) = volar(&d, &["sweep", "s.toml", "-q"], 0);
        assert!(!quiet.contains("flap table"), "{quiet}");
        for args in [
            &["sweep", "s.toml", "--dry-run", "--json"][..],
            &["check", "s.toml", "--json"],
        ] {
            let v: Value = serde_json::from_str(&volar(&d, args, 0).0).unwrap();
            let json = want
                .as_ref()
                .map(|w| serde_json::json!({"controls": ["flap"], "note": w}));
            assert_eq!(v.get("no_flap_table"), json.as_ref(), "{args:?} {text}");
        }
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// deep.polars ends at 20 deg: a strip at a higher angle has no solution.
#[test]
fn polars_that_end_too_early_leave_no_number() {
    let d = folder("short");
    let keys = "model = \"test.avl\"\npolars = \"deep.polars\"\n";
    let (head, rows) = sweep(&d, keys, &[("alpha", "4, 12")]);
    let want = state(&d, &["trim", "test.avl", "--alpha=4"], "deep.polars");
    assert_eq!(found(&head, &rows[0]), want);
    let trim = ["trim", "test.avl", "--alpha=12", "--polars", "deep.polars"];
    let (_, err) = volar(&d, &[&trim[..], &["--decamber"]].concat(), 1);
    assert!(err.contains(" is outside its polar's range "), "{err}");
    let [margin, cl, stalled] = found(&head, &rows[1]);
    assert_eq!([&margin[..], &stalled], ["NaN", "NaN"]);
    let (json, _) = volar(&d, &[&trim[..], &["--json"]].concat(), 0);
    let v: Value = serde_json::from_str(&json).unwrap();
    let want = v["cases"][0]["totals"]["CL"].as_f64().unwrap();
    assert_eq!(cl, want.to_string());
    assert_eq!(rows[1].last().unwrap(), "");
    // The table reads back: `--summary` takes it.
    let out = ["sweep", "s.toml", "-o", "out.csv", "--no-summary"];
    let (_, said) = volar(&d, &out, 0);
    // T4022: a note says which row has no number, in the words of `volar trim`.
    let gaps = |said: &str| -> Vec<String> {
        let of = said.lines().filter(|l| l.contains(" no stall state, "));
        of.map(str::to_string).collect()
    };
    let why = err.split_once("--decamber: ").unwrap().1;
    let why = why.lines().next().unwrap();
    let hint = "; extend_polars = true in the sweep file carries polars that end past stall on to \
                90 degrees";
    let note = |rows: &str| {
        format!(
            "volar sweep: note: {rows} no stall state, hence NaN in stall_margin, stalled_strips; "
        )
    };
    let one = format!("{}row 2, {why}{hint}", note("1 row has"));
    assert_eq!(gaps(&said), [one], "{said}");
    let (_, silent) = volar(&d, &[&out[..], &["--force", "-q"]].concat(), 0);
    assert_eq!(silent, "");
    let (summary, _) = volar(&d, &["sweep", "--summary", "out.csv"], 0);
    assert!(
        summary.contains("2 points: 2 solved, 0 failed"),
        "{summary}"
    );
    assert!(summary.contains("stall_margin"), "{summary}");

    // Several, in a grid: the first of them is named, whatever row is solved first.
    let text = std::fs::read_to_string(d.join("s.toml")).unwrap();
    let several = text.replace("values = [4, 12]", "values = [4, 14, 2, 12, 13, 3]");
    assert_ne!(several, text);
    std::fs::write(d.join("s.toml"), &several).unwrap();
    let (csv, said) = volar(&d, &["sweep", "s.toml", "--no-summary"], 0);
    let without = |l: &str| l.contains(",NaN,");
    let at: Vec<usize> = (csv.lines().enumerate())
        .filter(|(_, l)| without(l))
        .map(|(k, _)| k)
        .collect();
    assert_eq!(at, [2, 4, 5]);
    let trim = ["trim", "test.avl", "--alpha=14", "--polars", "deep.polars"];
    let (_, err) = volar(&d, &[&trim[..], &["--decamber"]].concat(), 1);
    let why = err.split_once("--decamber: ").unwrap().1;
    let why = why.lines().next().unwrap();
    let three = format!("{}the first, row 2, {why}{hint}", note("3 rows have"));
    assert_eq!(gaps(&said), [three], "{said}");
    // Polars carried on leave no gap, and so nothing to say.
    let on = several.replace(
        "\"deep.polars\"\n",
        "\"deep.polars\"\nextend_polars = true\n",
    );
    assert_ne!(on, several);
    std::fs::write(d.join("s.toml"), on).unwrap();
    let (csv, said) = volar(&d, &["sweep", "s.toml", "--no-summary"], 0);
    assert!(!csv.lines().any(without), "{csv}");
    assert_eq!(gaps(&said), [""; 0], "{said}");
    std::fs::remove_dir_all(&d).unwrap();
}

/// T3674: each point's cells are those of `volar trim --decamber
/// --extend-polars`, the other columns those of the tables as they are.
#[test]
fn polars_carried_on_past_stall() {
    let d = folder("extend");
    let plain = "model = \"test.avl\"\npolars = \"deep.polars\"\n";
    let on = format!("{plain}extend_polars = true\n");
    let angles = ["0", "9", "12", "26", "40"];
    let given = [("alpha", &*angles.join(", "))];
    let (head, rows) = sweep(&d, &on, &given);
    let (_, err) = volar(&d, &["sweep", "s.toml", "--no-summary"], 0);
    let note = "note: above 20 deg and below -20 deg the polars are made up, by Viterna and \
                Corrigan's formulas to a flat plate's at 90 deg\n";
    assert_eq!(err, format!("volar sweep: {note}"));
    let (_, err) = volar(&d, &["sweep", "s.toml", "--no-summary", "--quiet"], 0);
    assert_eq!(err, "");
    let (_, err) = volar(&d, &["check", "s.toml"], 0);
    assert_eq!(err, format!("volar check: {note}"));
    let (_, err) = volar(&d, &["sweep", "--dry-run", "s.toml"], 0);
    assert!(err.ends_with(&format!("volar sweep: {note}")), "{err}");
    for (row, angle) in rows.iter().zip(angles) {
        let alpha = format!("--alpha={angle}");
        let trim = ["trim", "test.avl", &alpha, "--extend-polars"];
        assert_eq!(
            found(&head, row),
            state(&d, &trim, "deep.polars"),
            "{angle}"
        );
    }
    let (as_is, short) = sweep(&d, plain, &given);
    assert_eq!(head, as_is);
    let ours = ["stall_margin", "stalled_strips"].map(|c| at(&head, c));
    let mut unsolved = 0;
    for (a, b) in rows.iter().zip(&short) {
        unsolved += usize::from(b[ours[0]] == "NaN");
        for k in (0..a.len()).filter(|k| !ours.contains(k) || b[*k] != "NaN") {
            assert_eq!(a[k], b[k], "{head}: {k}");
        }
    }
    assert!((1..5).contains(&unsolved), "{unsolved}");

    // T3694: and how many strips read what is made up, as that command names
    // them: none of the polars as they are, and `NaN` where these end too early.
    let three = COLUMNS.replace("\"CL\"", "\"made_up_strips\"");
    let of = |keys: &str| -> Vec<Vec<String>> {
        let text = std::fs::read_to_string(d.join("s.toml")).unwrap();
        let text = text.replace(plain, keys).replace(COLUMNS, &three);
        std::fs::write(d.join("m.toml"), text).unwrap();
        let (csv, _) = volar(&d, &["sweep", "m.toml", "--no-summary"], 0);
        let (head, rest) = csv.split_once('\n').unwrap();
        assert!(head.ends_with(",clamped,stall_margin,made_up_strips,stalled_strips,error"));
        let k = ["stall_margin", "made_up_strips", "stalled_strips"].map(|c| at(head, c));
        let cells = |l: &str| k.map(|k| l.split(',').nth(k).unwrap().to_string()).to_vec();
        rest.lines().map(cells).collect()
    };
    let mut counts = Vec::new();
    for (row, (all, angle)) in of(&on).iter().zip(rows.iter().zip(angles)) {
        assert_eq!(
            [&row[0], &row[2]],
            [&all[ours[0]], &all[ours[1]]],
            "{angle}"
        );
        let alpha = format!("--alpha={angle}");
        let args = ["trim", "test.avl", &alpha, "--polars", "deep.polars"];
        let args = [&args[..], &["--decamber", "--extend-polars", "--json"]].concat();
        let v: Value = serde_json::from_str(&volar(&d, &args, 0).0).unwrap();
        let made_up = v["cases"][0]["decambered"]["made_up"].as_array().unwrap();
        assert_eq!(row[1], made_up.len().to_string(), "{angle}");
        counts.push(made_up.len());
    }
    // None before the wing stalls, and more strips the higher it goes.
    assert_eq!(counts, [0, 0, 14, 20, 22]);
    for (row, all) in of(plain).iter().zip(&short) {
        let want = if all[ours[0]] == "NaN" { "NaN" } else { "0" };
        assert_eq!(row[1], want);
    }

    // Carried on for no column, or with nothing to carry on.
    let text = std::fs::read_to_string(d.join("s.toml")).unwrap();
    let text = text.replace(plain, &on);
    let idle = text.replace(COLUMNS, "[output]\ncolumns = [\"CL\"]\n");
    std::fs::write(d.join("s.toml"), idle).unwrap();
    for (command, args) in [
        ("volar sweep", &["sweep", "s.toml"][..]),
        ("volar sweep", &["sweep", "s.toml", "--dry-run"]),
        ("volar check", &["check", "s.toml"]),
    ] {
        let (_, err) = volar(&d, args, 1);
        let want = "line 4: `extend_polars` needs one of the [output] columns `stall_margin`, \
                    `stalled_strips` and `made_up_strips`\n";
        assert_eq!(err, format!("{command}: {want}"), "{args:?}");
    }
    let table = std::fs::read_to_string(d.join("deep.csv")).unwrap();
    let below = |l: &&str| {
        let alpha = l.split(',').nth(2).unwrap().trim().parse::<f64>();
        alpha.is_err() || alpha.is_ok_and(|a| a.abs() <= 6.0)
    };
    let cut: String = table
        .lines()
        .filter(below)
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(d.join("deep.csv"), cut).unwrap();
    std::fs::write(d.join("s.toml"), text).unwrap();
    let (_, err) = volar(&d, &["sweep", "s.toml"], 1);
    let want = "line 4: `extend_polars`: no polar ends past its section's stall and before 90 deg, \
                so none can be carried on\n";
    assert_eq!(err, format!("volar sweep: {want}"));
}

#[test]
fn without_polars_the_columns_are_refused() {
    let d = folder("none");
    for column in ["stall_margin", "stalled_strips", "made_up_strips"] {
        let text = format!(
            "[sweep]\nmodel = \"test.avl\"\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n\
             [output]\ncolumns = [\"CL\",\n  \"{column}\"]\n"
        );
        std::fs::write(d.join("s.toml"), text).unwrap();
        let want = format!(
            "volar sweep: line 10: column `{column}` needs section polars ([sweep] `polars`)\n"
        );
        for more in [&[][..], &["--dry-run"]] {
            let (_, err) = volar(&d, &[&["sweep", "s.toml"], more].concat(), 1);
            assert_eq!(err, want, "{more:?}");
        }
    }
}
