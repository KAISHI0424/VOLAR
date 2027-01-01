//! T1554: mode columns in sweep files. Each point is trimmed and its
//! system built as `volar modes` builds it (the mass file's units), so
//! every row's `MODE.re`, `.im`, `.zeta`, `.wn` and (T1888) `.cond` equal
//! `volar modes --json --conditions` of that state (a copy of the case whose run file holds the
//! row's values) to 1e-12, on plane and b737; a sweep without a mass file
//! is refused with the column's line.

use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::{AtomicUsize, Ordering};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// A fresh folder holding `files` copied from the samples folder (the
/// run file with `edits` applied: each a whole line and its new text).
fn folder(tag: &str, name: &str, extra: &[&str], edits: &[(&str, &str)]) -> PathBuf {
    // Two tests check the same sample at the same time: each its own folder.
    static N: AtomicUsize = AtomicUsize::new(0);
    // Options in the tag (`Wing:Stab`): Windows allows no `:` in a name.
    let tag = tag.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    let d = std::env::temp_dir().join(format!(
        "volar-sweep-modes-{tag}-{}-{}",
        volar_testdata::test_id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let runs = runs_dir();
    for f in [format!("{name}.avl"), format!("{name}.mass")]
        .iter()
        .chain(
            extra
                .iter()
                .map(|s| (*s).to_string())
                .collect::<Vec<_>>()
                .iter(),
        )
    {
        std::fs::copy(runs.join(f), d.join(f)).unwrap();
    }
    if name == "b737" {
        // Every check is between commands: a coarser b737 is a tenth of the
        // work (T2725).
        let text = std::fs::read_to_string(d.join("b737.avl")).unwrap();
        let coarse = volar_testdata::with_chordwise(&text, 2);
        std::fs::write(d.join("b737.avl"), coarse).unwrap();
    }
    let mut run = std::fs::read_to_string(runs.join(format!("{name}.run"))).unwrap();
    for (old, new) in edits {
        let line = run
            .lines()
            .find(|l| l.trim_start().starts_with(old))
            .unwrap_or_else(|| panic!("{old}"))
            .to_string();
        run = run.replacen(&line, new, 1);
    }
    std::fs::write(d.join(format!("{name}.run")), run).unwrap();
    d
}

const MODES: [&str; 5] = ["short_period", "phugoid", "dutch_roll", "roll", "spiral"];
const QUANTITIES: [&str; 5] = ["re", "im", "zeta", "wn", "cond"];

fn columns() -> Vec<String> {
    MODES
        .iter()
        .flat_map(|m| QUANTITIES.map(|q| format!("{m}.{q}")))
        .collect()
}

/// `volar modes --json` of case 1 in `dir`: for each mode name the first
/// mode of that name with a non-negative imaginary part, as
/// `[re, im, damping ratio, natural frequency, condition number]`.
fn modes_json(dir: &Path, name: &str, flags: &[&str]) -> Vec<Option<[f64; 5]>> {
    let avl = format!("{name}.avl");
    let mut args = vec!["modes", &avl, "--json", "--conditions", "--case", "1"];
    args.extend(flags);
    let out = volar(dir, &args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let modes = v["cases"][0]["modes"].as_array().unwrap();
    assert!(modes.len() >= 8, "{v}");
    MODES
        .iter()
        .map(|m| {
            modes
                .iter()
                .find(|x| x["name"] == *m && x["im"].as_f64().unwrap() >= 0.0)
                .map(|x| {
                    [
                        "re",
                        "im",
                        "damping_ratio",
                        "natural_frequency",
                        "condition",
                    ]
                    .map(|k| x[k].as_f64().unwrap_or_else(|| panic!("{k} {x}")))
                })
        })
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
}

/// A swept parameter: its path, its values, the start of the run-file
/// line its value goes on and that line's text for a value.
type Param<'a> = (&'a str, &'a [f64], &'a str, &'a dyn Fn(f64) -> String);

/// Sweeps `name` over `params` (path, values, the run-file line each
/// value goes on) and checks every row against `volar modes --json`.
fn check(name: &str, extra: &[&str], params: &[Param<'_>]) {
    check_with(name, extra, params, "", &[]);
}

/// [`check`] with `output` added to the `[output]` table (T1603) and
/// `flags` to `volar modes`; the CSV.
fn check_with(
    name: &str,
    extra: &[&str],
    params: &[Param<'_>],
    output: &str,
    flags: &[&str],
) -> String {
    let tag = format!("{name}{}", flags.concat());
    let cols = columns();
    let quoted: Vec<String> = cols.iter().map(|c| format!("{c:?}")).collect();
    let mut toml = format!("[sweep]\nmodel = \"{name}.avl\"\ncase = 1\n\n");
    for (path, values, _, _) in params {
        let v: Vec<String> = values.iter().map(|x| format!("{x:?}")).collect();
        toml.push_str(&format!(
            "[[parameter]]\npath = {path:?}\nvalues = [{}]\n\n",
            v.join(", ")
        ));
    }
    toml.push_str(&format!(
        "[output]\ncolumns = [\"CL\", {}]\n{output}",
        quoted.join(", ")
    ));
    let dir = folder(&format!("{tag}-sweep"), name, extra, &[]);
    std::fs::write(dir.join("s.toml"), &toml).unwrap();
    let out = volar(&dir, &["sweep", "s.toml"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let at = |c: &str| header.iter().position(|h| *h == c).unwrap();
    assert_eq!(header.last(), Some(&"error"));
    // The mode columns follow the trim columns, in the order asked.
    let first = at("short_period.re");
    assert_eq!(
        header[first..first + cols.len()],
        cols.iter().map(String::as_str).collect::<Vec<_>>()[..]
    );
    let mut rows = 0;
    let mut named = 0;
    for line in lines {
        let cells: Vec<&str> = line.split(',').collect();
        assert_eq!(cells.last(), Some(&""), "{line}");
        let edits: Vec<(&str, String)> = params
            .iter()
            .enumerate()
            .map(|(k, (_, _, key, fmt))| (*key, fmt(cells[k].parse().unwrap())))
            .collect();
        let edits: Vec<(&str, &str)> = edits.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let d = folder(&format!("{tag}-{rows}"), name, extra, &edits);
        let want = modes_json(&d, name, flags);
        let _ = std::fs::remove_dir_all(&d);
        for (m, w) in MODES.iter().zip(&want) {
            let got: Vec<&str> = QUANTITIES
                .iter()
                .map(|q| cells[at(&format!("{m}.{q}"))])
                .collect();
            match w {
                None => assert_eq!(got, ["NaN"; 5], "{name} {m} {line}"),
                Some(w) => {
                    named += 1;
                    for (g, w) in got.iter().zip(w) {
                        let g: f64 = g.parse().unwrap();
                        assert!(close(g, *w), "{name} {m}: {g} vs {w} ({line})");
                    }
                }
            }
        }
        rows += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(rows, params.iter().map(|p| p.1.len()).product::<usize>());
    // Most modes are found on every row.
    assert!(named >= 4 * rows, "{named} of {rows} rows");
    text
}

/// T1603: `[output]` `approximate`, `rate_terms` and `lag` build each
/// point's system as `volar modes` does with those options, alone and
/// together; each choice gives other modes, and a key at its default the
/// same text as no key.
#[test]
fn mode_options_equal_volar_modes() {
    let params: [Param<'_>; 2] = [
        ("beta", &[0.0, 2.0], "beta         ->", &|x| {
            format!(" beta         ->  beta        =   {x}")
        }),
        ("Mach", &[0.0, 0.3], "Mach      =", &|x| {
            format!(" Mach      =   {x}")
        }),
    ];
    let run = |output: &str, flags: &[&str]| check_with("plane", &[], &params, output, flags);
    let plain = run("", &[]);
    let texts = [
        plain.clone(),
        run("approximate = true\n", &["--approximate"]),
        run("rate_terms = true\n", &["--rate-terms"]),
        run(
            "lag = \"along\"\nrate_terms = true\n",
            &["--rate-terms", "--lag", "along"],
        ),
        run(
            "approximate = true\nrate_terms = true\nlag = \"along\"\n",
            &["--approximate", "--rate-terms", "--lag", "along"],
        ),
    ];
    for (i, a) in texts.iter().enumerate() {
        for (j, b) in texts.iter().enumerate().skip(i + 1) {
            assert_ne!(a, b, "{i} {j}");
        }
        // The options leave the point itself alone: only mode cells move.
        for (x, y) in plain.lines().zip(a.lines()) {
            assert_eq!(
                x.split(',').take(3).collect::<Vec<_>>(),
                y.split(',').take(3).collect::<Vec<_>>()
            );
        }
    }
    assert_eq!(run("approximate = false\nrate_terms = false\n", &[]), plain);
    assert_eq!(
        run("rate_terms = true\nlag = \"x\"\n", &["--rate-terms"]),
        texts[2]
    );
}

#[test]
fn plane_rows_equal_volar_modes() {
    check(
        "plane",
        &[],
        &[
            ("beta", &[0.0, 2.0], "beta         ->", &|x| {
                format!(" beta         ->  beta        =   {x}")
            }),
            ("Mach", &[0.0, 0.3], "Mach      =", &|x| {
                format!(" Mach      =   {x}")
            }),
        ],
    );
}

#[test]
fn b737_rows_equal_volar_modes() {
    check(
        "b737",
        &["a1.dat"],
        &[("Mach", &[0.5, 0.7], "Mach      =", &|x| {
            format!(" Mach      =   {x}")
        })],
    );
}

/// T2764: `lag_pairs` lags the named surfaces, as `volar modes
/// --rate-terms --lag-pairs`: b737's surfaces share one `COMPONENT`, so the
/// rate terms alone change nothing.
#[test]
fn lag_pairs_equal_volar_modes() {
    let params: [Param<'_>; 1] = [("Mach", &[0.5, 0.7], "Mach      =", &|x| {
        format!(" Mach      =   {x}")
    })];
    let run =
        |output: &str, flags: &[&str]| check_with("b737", &["a1.dat"], &params, output, flags);
    let plain = run("", &[]);
    assert_eq!(run("rate_terms = true\n", &["--rate-terms"]), plain);
    let texts = [
        plain,
        run(
            "rate_terms = true\nlag_pairs = [\"Wing:Stab\"]\n",
            &["--rate-terms", "--lag-pairs", "Wing:Stab"],
        ),
        run(
            "lag_pairs = [\"Wing:Stab\",\n  \"Wing:Fin\"]\nrate_terms = true\n",
            &["--rate-terms", "--lag-pairs", "Wing:Stab,Wing:Fin"],
        ),
        run(
            "rate_terms = true\nlag_pairs = [\"Wing (YDUP):Stab\"]\n",
            &["--rate-terms", "--lag-pairs", "Wing (YDUP):Stab"],
        ),
        run(
            "approximate = true\nrate_terms = true\nlag_pairs = [\"Wing:Stab\"]\n",
            &["--approximate", "--rate-terms", "--lag-pairs", "Wing:Stab"],
        ),
    ];
    for (i, a) in texts.iter().enumerate() {
        for (j, b) in texts.iter().enumerate().skip(i + 1) {
            assert_ne!(a, b, "{i} {j}");
        }
    }
}

/// T2765: rate terms on b737, whose surfaces share one `COMPONENT`, find no
/// wake lag: `volar sweep`, its dry run and `volar check` each say so once;
/// not with --quiet, with `lag_pairs` or without the rate terms.
#[test]
fn rate_terms_without_a_wake_lag_are_noted() {
    let dir = folder("lagnote", "b737", &["a1.dat"], &[]);
    let note = "note: all 11 surfaces of the model share COMPONENT 1, so rate_terms finds no \
                wake lag between them; add lag_pairs = [\"Wing:Stab\", \"Wing:Fin\"]";
    let notes = |options: &str, args: &[&str]| -> Vec<String> {
        std::fs::write(
            dir.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"b737.avl\"\ncase = 1\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n\n\
                 [output]\ncolumns = [\"roll.re\"]\n{options}"
            ),
        )
        .unwrap();
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        stderr
            .lines()
            .filter(|l| l.contains("wake lag"))
            .map(str::to_string)
            .collect()
    };
    let rates = "rate_terms = true\n";
    let sweep = [format!("volar sweep: {note}")];
    assert_eq!(notes(rates, &["sweep", "s.toml"]), sweep);
    assert_eq!(notes(rates, &["sweep", "s.toml", "--dry-run"]), sweep);
    assert_eq!(
        notes(rates, &["check", "s.toml"]),
        [format!("volar check: {note}")]
    );
    let none: [String; 0] = [];
    assert_eq!(notes(rates, &["sweep", "s.toml", "--quiet"]), none);
    assert_eq!(notes("rate_terms = false\n", &["check", "s.toml"]), none);
    let pairs = "rate_terms = true\nlag_pairs = [\"Wing:Stab\"]\n";
    for args in [
        &["sweep", "s.toml"][..],
        &["sweep", "s.toml", "--dry-run"],
        &["check", "s.toml"],
    ] {
        assert_eq!(notes(pairs, args), none);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2764: a name no surface has is refused with its line, with mode columns
/// or without.
#[test]
fn an_unknown_lag_pair_is_refused() {
    let dir = folder("lagname", "b737", &["a1.dat"], &[]);
    for columns in ["\"CL\", \"roll.re\"", "\"CL\""] {
        std::fs::write(
            dir.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"b737.avl\"\ncase = 1\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0.5]\n\n\
                 [output]\ncolumns = [{columns}]\nrate_terms = true\nlag_pairs = [\"Wing:Stab\",\n  \"Wing:Tail\"]\n"
            ),
        )
        .unwrap();
        let out = volar(&dir, &["sweep", "s.toml"]);
        assert_eq!(out.status.code(), Some(1), "{columns}");
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            "volar sweep: line 13: lag pair `Wing:Tail`: no surface is named `Tail` (the model \
             has Wing, Stab, Fin, Fuselage H, Fuselage V Bottom, Fuselage V Top, Nacelle)\n",
            "{columns}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mode_columns_need_a_mass_file() {
    let dir = folder("nomass", "plane", &[], &[]);
    std::fs::remove_file(dir.join("plane.mass")).unwrap();
    std::fs::write(
        dir.join("s.toml"),
        "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n\
         [output]\ncolumns = [\"CL\",\n  \"roll.re\"]\n",
    )
    .unwrap();
    let out = volar(&dir, &["sweep", "s.toml"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar sweep: line 11: mode column `roll.re` needs a mass file (the system's mass and inertia)\n"
    );
}

/// T3941: a run case without a speed, a mass or an inertia of its own fails at
/// every point, whatever the mass file has (AVL takes that in at `MSET` alone):
/// refused before the sweep runs, by the dry run and the check too.
#[test]
fn mode_columns_need_the_run_cases_own_mass() {
    let all = ["mass", "Ixx", "Iyy", "Izz"];
    let gone = |lines: &[&'static str]| {
        let mut out: Vec<(&str, &str)> = lines.iter().map(|l| (*l, "")).collect();
        out.sort_unstable();
        out
    };
    let set = "which AVL's `MSET 0` writes into the run cases";
    let none = "run case 1 of plane.run has no";
    for (lines, columns, want) in [
        (
            gone(&all),
            "\"CL\",\n  \"roll.re\"",
            format!(
                "line 11: mode column `roll.re`: {none} mass, Ixx, Iyy and Izz above zero; \
                 plane.mass gives mass, Ixx, Iyy and Izz, {set}"
            ),
        ),
        (
            gone(&["Iyy", "velocity"]),
            "\"margin(Cm_q)\",\n  \"cap\"",
            format!(
                "line 10: mode column `margin(Cm_q)`: {none} velocity and Iyy above zero; \
                 plane.mass gives Iyy, {set}"
            ),
        ),
        (
            vec![("velocity", " velocity  = -64.5396     ft/s")],
            "\"n_alpha\"",
            format!("line 10: mode column `n_alpha`: {none} velocity above zero"),
        ),
        // A zero gravity or density is only odd, and no column of these asks for the modes.
        (vec![("grav.acc.", "")], "\"roll.re\"", String::new()),
        (
            gone(&all),
            "\"CL\", \"Cma\", \"static_margin\"",
            String::new(),
        ),
    ] {
        let dir = folder("ownmass", "plane", &[], &lines);
        let text = format!(
            "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n\
             [output]\ncolumns = [{columns}]\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        for (command, name) in [
            (&["sweep", "s.toml"][..], "sweep"),
            (&["sweep", "--dry-run", "s.toml"], "sweep"),
            (&["check", "s.toml"], "check"),
        ] {
            let out = volar(&dir, command);
            let said = String::from_utf8(out.stderr).unwrap();
            if want.is_empty() {
                assert!(out.status.success(), "{command:?} {columns}: {said}");
                assert!(!said.contains("line 1"), "{command:?} {columns}: {said}");
                continue;
            }
            assert_eq!(out.status.code(), Some(1), "{command:?} {columns}");
            assert!(out.stdout.is_empty());
            assert_eq!(said, format!("volar {name}: {want}\n"), "{command:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    // No run file at all.
    let dir = folder("norun", "plane", &[], &[]);
    std::fs::remove_file(dir.join("plane.run")).unwrap();
    std::fs::write(
        dir.join("s.toml"),
        "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n\
         [output]\ncolumns = [\"spiral_level\", \"spiral.re\"]\nhq_category = \"A\"\nhq_class = \"I\"\n",
    )
    .unwrap();
    let out = volar(&dir, &["sweep", "s.toml"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar sweep: line 9: mode column `spiral_level` takes the speed, the mass and the \
         inertias of a run case of a .run file, and plane.avl has none (plane.run can't be read)\n"
    );
}

/// T1897: a failed point's mode cells are empty (the reason in `error`),
/// not `NaN`; plane's solved points find every mode (no `NaN`). At Sref
/// 1200 plane's trim fails (as crates/volar-aero/tests/sweep_trimmed.rs
/// has it).
#[test]
fn failed_points_leave_mode_cells_empty() {
    let dir = folder("failed", "plane", &[], &[]);
    let cols = columns();
    let quoted: Vec<String> = cols.iter().map(|c| format!("{c:?}")).collect();
    std::fs::write(
        dir.join("s.toml"),
        format!(
            "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"Sref\"\n\
             values = [12, 1200]\n\n[output]\ncolumns = [{}]\n",
            quoted.join(", ")
        ),
    )
    .unwrap();
    let out = volar(&dir, &["sweep", "s.toml", "--no-summary"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.len(), 2);
    let at: Vec<usize> = cols
        .iter()
        .map(|c| header.iter().position(|h| h == c).unwrap())
        .collect();
    let error = header.iter().position(|h| *h == "error").unwrap();
    assert_eq!(rows[0][error], "");
    for &k in &at {
        assert!(
            rows[0][k].parse::<f64>().unwrap().is_finite(),
            "{}",
            header[k]
        );
    }
    assert!(!rows[1][error].is_empty());
    for &k in &at {
        assert_eq!(rows[1][k], "", "{}", header[k]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1900: the summary a run prints on stderr is `volar sweep --summary` of
/// the CSV it wrote, with the `; N rows NaN` note (T1898) on a mode
/// column whose mode no point has: bd's case 4 has no spiral mode.
#[test]
fn run_summary_notes_nan_mode_cells() {
    let dir = folder(
        "bd-nan",
        "bd",
        &["ag35.dat", "ag36.dat", "ag37.dat", "fuseBD.dat"],
        &[],
    );
    std::fs::write(
        dir.join("s.toml"),
        "[sweep]\nmodel = \"bd.avl\"\ncase = 4\n\n[[parameter]]\npath = \"beta\"\n\
         values = [0, 1]\n\n[output]\ncolumns = [\"CL\", \"spiral.re\", \"roll.re\"]\n",
    )
    .unwrap();
    let out = volar(&dir, &["sweep", "s.toml", "-q", "-o", "out.csv"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = String::from_utf8(out.stderr).unwrap();
    let out = volar(&dir, &["sweep", "--summary", "out.csv"]);
    assert_eq!(out.status.code(), Some(0));
    let summary = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        run,
        summary.replacen(
            "\n",
            &format!("; wrote {}\n", Path::new("out.csv").display()),
            1
        )
    );
    let spiral = summary
        .lines()
        .find(|l| l.trim_start().starts_with("spiral.re"))
        .unwrap();
    if volar_testdata::GLIBC_MATH {
        assert!(spiral.ends_with("no values; 2 rows NaN"), "{spiral}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1283: the handling-qualities columns. `cap` is
/// `volar_dyn::hq::control_anticipation` of the row's own `short_period.wn`
/// and `n_alpha` (bit for bit), and `n_alpha` is the row's `CLa / CL` (the
/// level-flight load factor per angle of attack) to 1e-12, on plane and
/// b737.
#[test]
fn cap_and_n_alpha_columns() {
    for (name, extra, values) in [
        ("plane", &[][..], "[0, 0.1, 0.2]"),
        ("b737", &["a1.dat"][..], "[0.5, 0.7]"),
    ] {
        let dir = folder(&format!("{name}-cap"), name, extra, &[]);
        std::fs::write(
            dir.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"{name}.avl\"\ncase = 1\n\n[[parameter]]\npath = \"Mach\"\n\
                 values = {values}\n\n[output]\ncolumns = [\"CL\", \"CLa\", \"short_period.wn\", \
                 \"n_alpha\", \"cap\"]\n"
            ),
        )
        .unwrap();
        let out = volar(&dir, &["sweep", "s.toml", "-q", "--no-summary"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).unwrap();
        let mut lines = text.lines();
        let header: Vec<&str> = lines.next().unwrap().split(',').collect();
        let at = |c: &str| header.iter().position(|h| *h == c).unwrap();
        let mut rows = 0;
        for line in lines {
            let cells: Vec<&str> = line.split(',').collect();
            assert_eq!(cells[at("error")], "", "{line}");
            let v = |c: &str| cells[at(c)].parse::<f64>().unwrap();
            let want = volar_dyn::hq::control_anticipation(v("short_period.wn"), v("n_alpha"));
            assert_eq!(v("cap").to_bits(), want.to_bits(), "{name}: {line}");
            let ratio = v("CLa") / v("CL");
            assert!(
                (v("n_alpha") - ratio).abs() <= 1e-12 * ratio.abs(),
                "{name}: {} vs {ratio}",
                v("n_alpha")
            );
            assert!(v("cap") > 0.0, "{name}: {line}");
            rows += 1;
        }
        assert_eq!(rows, values.matches(',').count() + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The columns of each row of the sweep `[[parameter]]` over `path`'s
/// `values`, run in `dir` on `name`'s case 1.
fn swept(
    dir: &Path,
    name: &str,
    (path, values): (&str, &[f64]),
    columns: &[&str],
) -> Vec<Vec<f64>> {
    std::fs::write(
        dir.join("s.toml"),
        format!(
            "[sweep]\nmodel = \"{name}.avl\"\ncase = 1\n\n[[parameter]]\npath = \"{path}\"\n\
             values = {values:?}\n\n[output]\ncolumns = {columns:?}\n"
        ),
    )
    .unwrap();
    let out = volar(dir, &["sweep", "s.toml", "-q", "--no-summary"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let at = |c: &&str| header.iter().position(|h| h == c).unwrap();
    let rows: Vec<Vec<f64>> = lines
        .map(|l| {
            let cells: Vec<&str> = l.split(',').collect();
            columns
                .iter()
                .map(|c| cells[at(c)].parse().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(rows.len(), values.len());
    rows
}

/// T3371: supra in air five times as dense, with its fin higher and higher:
/// the Dutch roll stops oscillating on the way. Its `wn` and `zeta` columns
/// are the mode's own while it oscillates and then those of the two real
/// roots as one motion, `sqrt(a b)` and `-(a + b) / (2 sqrt(a b))` of the
/// roots `volar modes --json` gives, and `wn` runs on without a jump, which
/// one root's own size would make. The short period is two real roots
/// everywhere.
#[test]
fn a_split_pair_has_the_columns_of_one_motion() {
    let dat = [
        "fuseSupra.dat",
        "ag40d.dat",
        "ag41d.dat",
        "ag42d.dat",
        "ag43d.dat",
    ];
    let edits = [("density", " density   =   6.00000     kg/m^3")];
    let dir = folder("split-pair", "supra", &dat, &edits);
    let heights: Vec<f64> = (0..16).map(|k| 0.5 + 0.1 * f64::from(k)).collect();
    let columns = [
        "dutch_roll.wn",
        "dutch_roll.zeta",
        "short_period.wn",
        "short_period.zeta",
        "dutch_roll.re",
    ];
    let rows = swept(&dir, "supra", ("Fin.scale_z", &heights), &columns);
    let split = rows.iter().filter(|r| r[1] > 1.0).count();
    assert!((3..=13).contains(&split), "{split}");
    for r in rows.windows(3) {
        let step = r[1][0] - r[0][0];
        let bend = r[2][0] - 2.0 * r[1][0] + r[0][0];
        assert!(step > 0.0 && bend.abs() < 0.15 * step, "{step} {bend}");
        assert!((r[1][1] - r[0][1]).abs() < 0.1);
    }

    let own = std::fs::read_to_string(dir.join("supra.avl")).unwrap();
    for (height, row) in heights.iter().zip(&rows).step_by(5) {
        let scale = "1.15 1.15 1.1";
        assert_eq!(own.matches(scale).count(), 1);
        let edited = own.replace(scale, &format!("1.15 1.15 {height}"));
        std::fs::write(dir.join("supra.avl"), edited).unwrap();
        let out = volar(&dir, &["modes", "supra.avl", "--case", "1", "--json", "-q"]);
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        for (k, name) in ["dutch_roll", "short_period"].into_iter().enumerate() {
            let f = |m: &Value, key: &str| m[key].as_f64().unwrap();
            let its: Vec<&Value> = (v["cases"][0]["modes"].as_array().unwrap().iter())
                .filter(|m| m["name"] == name)
                .collect();
            let [a, b] = [f(its[0], "re"), f(its[1], "re")];
            let want = if f(its[0], "im") == 0.0 {
                let w = (a * b).sqrt();
                (w, -(a + b) / (2.0 * w))
            } else {
                let w = a.hypot(f(its[0], "im"));
                (w, -a / w)
            };
            for (got, want) in [(row[2 * k], want.0), (row[2 * k + 1], want.1)] {
                let off = (got / want - 1.0).abs();
                assert!(off < 1e-10, "{height} {name}: {got} {want}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);

    // Past the maneuver point one root of plane's short period grows: the two
    // have no frequency, as `volar modes --json`'s `pair_frequency`.
    let dir = folder("split-pair", "plane", &[], &[]);
    let columns = ["short_period.wn", "short_period.zeta", "short_period.re"];
    let rows = swept(&dir, "plane", ("X_cg", &[0.6, 0.8]), &columns);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(rows[0][0] > 0.0 && rows[0][1] > 1.0, "{rows:?}");
    assert!(rows[1][0].is_nan() && rows[1][1].is_nan() && rows[1][2] < 0.0);
}

/// T1905: `sp_level` is the short period's MIL-F-8785C level
/// (`short_period_pair_level` of each row's own `short_period.zeta`,
/// `short_period.wn` and `n_alpha`) for `[output]`'s category and class,
/// as 1, 2, 3 or 4 (worse); on plane case 1 it equals `volar modes --json
/// --levels`'s `pair_level`. Without the category and class the column is
/// refused before any point runs.
#[test]
fn sp_level_column() {
    use volar_dyn::hq::{AircraftClass as K, Category as C, Level};
    let dir = folder("sp-level", "plane", &[], &[]);
    for (cat, class, c, k) in [
        ("A", "IIL", C::A, K::IIL),
        ("B", "I", C::B, K::I),
        ("C", "IV", C::C, K::IV),
        ("C", "IIC", C::C, K::IIC),
    ] {
        std::fs::write(
            dir.join("s.toml"),
            format!(
                "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"Mach\"\n\
                 values = [0, 0.1, 0.2]\n\n[output]\ncolumns = [\"short_period.zeta\", \
                 \"short_period.wn\", \"n_alpha\", \"sp_level\"]\nhq_category = \"{cat}\"\n\
                 hq_class = \"{class}\"\n"
            ),
        )
        .unwrap();
        let out = volar(&dir, &["sweep", "s.toml", "-q", "--no-summary"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).unwrap();
        let mut lines = text.lines();
        let header: Vec<&str> = lines.next().unwrap().split(',').collect();
        let at = |c: &str| header.iter().position(|h| *h == c).unwrap();
        let mut rows = Vec::new();
        for line in lines {
            let cells: Vec<&str> = line.split(',').collect();
            assert_eq!(cells[at("error")], "", "{line}");
            let v = |c: &str| cells[at(c)].parse::<f64>().unwrap();
            let want = match volar_dyn::hq::short_period_pair_level(
                v("short_period.zeta"),
                v("short_period.wn"),
                v("n_alpha"),
                c,
                k,
            ) {
                Level::One => "1",
                Level::Two => "2",
                Level::Three => "3",
                Level::Worse => "4",
            };
            assert_eq!(cells[at("sp_level")], want, "{cat},{class}: {line}");
            rows.push(want.to_string());
        }
        assert_eq!(rows.len(), 3);
        // The first point is case 1 as it is (Mach 0): volar modes' pair level.
        let out = volar(
            &dir,
            &[
                "modes",
                "plane.avl",
                "--case",
                "1",
                "--json",
                "--quiet",
                "--levels",
                &format!("{cat},{class}"),
            ],
        );
        assert_eq!(out.status.code(), Some(0));
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        let sp = v["cases"][0]["modes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["name"] == "short_period")
            .unwrap()
            .clone();
        let named = ["one", "two", "three", "worse"][rows[0].parse::<usize>().unwrap() - 1];
        assert_eq!(sp["pair_level"], named, "{cat},{class}");
    }
    std::fs::write(
        dir.join("s.toml"),
        "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n\
         [output]\ncolumns = [\"CL\",\n  \"sp_level\"]\n",
    )
    .unwrap();
    let out = volar(&dir, &["sweep", "s.toml"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar sweep: line 11: mode column `sp_level` needs [output] `hq_category` and `hq_class` (such as \"A\" and \"IIL\")\n"
    );
}

/// T2733: `dutch_roll.phi_beta` and `dutch_roll_level` are the Dutch roll's
/// `roll_sideslip` (to 1e-12, as the sweep's modes are the command's) and
/// `level` of `volar modes --json --levels` on suprad's five run cases (the
/// last one's ratio raises the limits), a bd case, b737 and plane (Level 2 for A,I); at
/// other Mach numbers the level is `dutch_roll_ratio_level` of the row's own
/// numbers, also where the mode's other columns are not asked for.
#[test]
fn dutch_roll_columns() {
    use volar_dyn::hq::{AircraftClass as K, Category as C, Level, dutch_roll_ratio_level};
    let dir = folder("dutch-roll", "suprad", &["a1.dat"], &[]);
    for name in ["b737", "bd", "plane"] {
        for end in ["avl", "mass", "run"] {
            let f = format!("{name}.{end}");
            std::fs::copy(runs_dir().join(&f), dir.join(&f)).unwrap();
        }
    }
    let row =
        |name: &str, mach: f64, case: usize, columns: &str, hq: (&str, &str)| -> Vec<Vec<f64>> {
            let text = format!(
                "[sweep]\nmodel = \"{name}.avl\"\ncase = {case}\n\n[[parameter]]\npath = \"Mach\"\n\
             values = [{mach}, 0.3]\n\n[output]\ncolumns = [{columns}]\nhq_category = \"{}\"\n\
             hq_class = \"{}\"\n",
                hq.0, hq.1
            );
            std::fs::write(dir.join("s.toml"), text).unwrap();
            let out = volar(&dir, &["sweep", "s.toml", "-q", "--no-summary"]);
            let err = String::from_utf8(out.stderr).unwrap();
            assert_eq!(out.status.code(), Some(0), "{err}");
            let text = String::from_utf8(out.stdout).unwrap();
            let mut lines = text.lines();
            // After the trimmed variables' columns.
            let wanted = columns.replace(['"', ' '], "");
            let head = lines.next().unwrap();
            assert!(head.starts_with("Mach,"), "{head}");
            assert!(head.ends_with(&format!("),{wanted},error")), "{head}");
            let n = wanted.split(',').count();
            lines
                .map(|l| {
                    let cells: Vec<&str> = l.split(',').collect();
                    assert_eq!(cells.last(), Some(&""), "{l}");
                    let at = cells.len() - 1 - n;
                    let own = cells[at..at + n].iter();
                    let row = std::iter::once(&cells[0]).chain(own);
                    row.map(|c| c.parse().unwrap()).collect()
                })
                .collect()
        };
    let all = "\"dutch_roll_level\", \"dutch_roll.phi_beta\", \"dutch_roll.zeta\", \
               \"dutch_roll.wn\", \"dutch_roll.omega2_phi_beta\"";
    let mut seen = std::collections::BTreeSet::new();
    let mut largest = 0.0_f64;
    let cases = (1..=5).map(|case| ("suprad", 0.0, case));
    for (name, mach, case) in cases.chain([("b737", 0.7, 1), ("bd", 0.0, 2), ("plane", 0.0, 1)]) {
        for (cat, class, c, k) in [
            ("A", "I", C::A, K::I),
            ("B", "IIL", C::B, K::IIL),
            ("C", "III", C::C, K::III),
        ] {
            // The big sample is slow: only its Level 2.
            if name == "b737" && cat != "A" {
                continue;
            }
            let at = format!("{name} case {case}, {cat},{class}");
            let rows = row(name, mach, case, all, (cat, class));
            assert_eq!(rows.len(), 2, "{at}");
            for r in &rows {
                let want = match dutch_roll_ratio_level(r[3], r[4], r[2], c, k) {
                    Level::One => 1.0,
                    Level::Two => 2.0,
                    Level::Three => 3.0,
                    Level::Worse => 4.0,
                };
                assert_eq!(r[1], want, "{at}: {r:?}");
                // T2741: the product of the row's own numbers.
                assert_eq!(r[5], r[4] * r[4] * r[2], "{at}: {r:?}");
                largest = largest.max(r[5]);
                seen.insert(want as i32);
            }
            // Alone, the same numbers.
            let alone = row(name, mach, case, "\"dutch_roll_level\"", (cat, class));
            assert_eq!(alone[1], rows[1][..2], "{at}");
            // The first point is the case as it is.
            let levels = format!("{cat},{class}");
            let n = case.to_string();
            let args = [
                "modes",
                &format!("{name}.avl"),
                "--case",
                &n,
                "--json",
                "-q",
            ];
            let out = volar(&dir, &[&args[..], &["--levels", &levels]].concat());
            assert_eq!(out.status.code(), Some(0), "{at}");
            let v: Value = serde_json::from_slice(&out.stdout).unwrap();
            let modes = v["cases"][0]["modes"].as_array().unwrap();
            let roll = modes.iter().find(|m| m["name"] == "dutch_roll").unwrap();
            let ratio = roll["roll_sideslip"].as_f64().unwrap();
            assert!(close(ratio, rows[0][2]), "{at}: {ratio} {:?}", rows[0]);
            let product = roll["omega2_phi_beta"].as_f64().unwrap();
            assert!(close(product, rows[0][5]), "{at}: {product} {:?}", rows[0]);
            let word = ["one", "two", "three", "worse"][rows[0][1] as usize - 1];
            assert_eq!(roll["level"], word, "{at}");
        }
    }
    assert!(largest > 20.0, "{largest}");
    assert!(seen.len() >= 2, "{seen:?}");
    // Without the category and class the level is refused, the ratio not.
    let text = "[sweep]\nmodel = \"suprad.avl\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"dutch_roll.phi_beta\",\n  \"dutch_roll_level\"]\n";
    std::fs::write(dir.join("s.toml"), text).unwrap();
    for args in [&["sweep", "s.toml"][..], &["sweep", "s.toml", "--dry-run"]] {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            "volar sweep: line 10: mode column `dutch_roll_level` needs [output] `hq_category` \
             and `hq_class` (such as \"A\" and \"IIL\")\n"
        );
    }
    let ratio = text.replace(",\n  \"dutch_roll_level\"", "");
    std::fs::write(dir.join("s.toml"), ratio).unwrap();
    assert_eq!(volar(&dir, &["sweep", "s.toml"]).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T2754: with the rate terms the short period of supergee and of suprad's
/// cases 3 to 5 is two real roots, judged as one motion: `volar modes`'
/// `cap` and `pair_level` (the same on both) are of the frequency
/// `sqrt(a b)` and damping `-(a + b) / (2 sqrt(a b))`, and the sweep's
/// `cap` and `sp_level` are those. Without the terms the pair oscillates
/// and its CAP is within 11 % (either root's own frequency would be up to
/// twice off). Moving plane's reference point aft across the point where the pair
/// splits, the CAP goes on falling evenly.
#[test]
fn overdamped_short_period_is_one_motion() {
    use volar_dyn::hq::{AircraftClass, Category, Level, short_period_pair_level};
    let dir = folder("overdamped", "suprad", &[], &[]);
    let copy = |f: &str| std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let f = f.unwrap().file_name().into_string().unwrap();
        if f.ends_with(".dat") || f.starts_with("supergee.") || f.starts_with("plane.") {
            copy(&f);
        }
    }
    // The short period's roots, CAP, n/alpha and pair level (both modes').
    let modes = |name: &str, case: usize, flags: &[&str]| -> (Vec<[f64; 2]>, f64, f64, String) {
        let (n, model) = (case.to_string(), format!("{name}.avl"));
        let args = ["modes", &model, "--case", &n, "--json", "-q"];
        let out = volar(&dir, &[&args[..], &["--levels", "A,IIL"], flags].concat());
        assert_eq!(out.status.code(), Some(0), "{name} {case}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        let modes = v["cases"][0]["modes"].as_array().unwrap();
        let sp: Vec<&Value> = (modes.iter())
            .filter(|m| m["name"] == "short_period")
            .collect();
        assert_eq!(sp.len(), 2, "{name} {case}");
        for key in ["cap", "n_alpha", "pair_level"] {
            assert_eq!(sp[0][key], sp[1][key], "{name} {case} {key}");
        }
        let f = |m: &Value, k: &str| m[k].as_f64().unwrap();
        (
            sp.iter().map(|m| [f(m, "re"), f(m, "im")]).collect(),
            f(sp[0], "cap"),
            f(sp[0], "n_alpha"),
            sp[0]["pair_level"].as_str().unwrap().to_string(),
        )
    };
    let word = |l: Level| match l {
        Level::One => ("one", "1"),
        Level::Two => ("two", "2"),
        Level::Three => ("three", "3"),
        Level::Worse => ("worse", "4"),
    };
    for (name, case) in [("supergee", 1), ("suprad", 3), ("suprad", 4), ("suprad", 5)] {
        let at = format!("{name} case {case}");
        let (roots, cap, n_alpha, level) = modes(name, case, &["--rate-terms"]);
        let ([a, 0.0], [b, 0.0]) = (roots[0], roots[1]) else {
            panic!("{at}: {roots:?}");
        };
        let w = (a * b).sqrt();
        assert!(close(cap, a * b / n_alpha), "{at}: {cap}");
        let zeta = -(a + b) / (2.0 * w);
        let want = short_period_pair_level(zeta, w, n_alpha, Category::A, AircraftClass::IIL);
        assert_eq!(level, word(want).0, "{at}");
        let (plain, without, ..) = modes(name, case, &[]);
        assert!(plain[0][1] != 0.0, "{at}: {plain:?}");
        assert!((cap / without - 1.0).abs() < 0.11, "{at}: {cap} {without}");
        let text = format!(
            "[sweep]\nmodel = \"{name}.avl\"\ncase = {case}\n\n[[parameter]]\npath = \"Mach\"\n\
             values = [0]\n\n[output]\ncolumns = [\"cap\", \"sp_level\"]\nrate_terms = true\n\
             hq_category = \"A\"\nhq_class = \"IIL\"\n"
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        let out = volar(&dir, &["sweep", "s.toml", "-q", "--no-summary"]);
        assert_eq!(out.status.code(), Some(0), "{at}");
        let text = String::from_utf8(out.stdout).unwrap();
        let cells: Vec<&str> = text.lines().last().unwrap().split(',').collect();
        let n = cells.len();
        assert!(close(cells[n - 3].parse().unwrap(), cap), "{at}: {text}");
        assert_eq!(cells[n - 2], word(want).1, "{at}");
    }
    // Even steps of plane's reference point: the CAP falls by nearly even steps.
    let run = std::fs::read_to_string(dir.join("plane.run")).unwrap();
    let mass = std::fs::read_to_string(dir.join("plane.mass")).unwrap();
    let mut real = Vec::new();
    let caps: Vec<f64> = [0.40, 0.42, 0.44, 0.46, 0.48, 0.50]
        .iter()
        .map(|x| {
            for (end, text, from) in [("run", &run, "0.246300E-01"), ("mass", &mass, "0.02463")] {
                assert_eq!(text.matches(from).count(), 1);
                let text = text.replace(from, &format!("{x:.2}"));
                std::fs::write(dir.join(format!("plane.{end}")), text).unwrap();
            }
            let (roots, cap, ..) = modes("plane", 1, &[]);
            real.push(roots[0][1] == 0.0);
            cap
        })
        .collect();
    assert_eq!(real, [false, false, false, true, true, true]);
    let steps: Vec<f64> = caps.windows(2).map(|c| c[0] - c[1]).collect();
    let _ = std::fs::remove_dir_all(&dir);
    let mean = steps.iter().sum::<f64>() / 5.0;
    assert!(mean > 0.1, "{steps:?}");
    assert!(
        steps.iter().all(|s| (s / mean - 1.0).abs() < 0.03),
        "{steps:?}"
    );
}

/// T2750: `phugoid_level`, `roll_level` and `spiral_level` are the levels
/// `volar modes --json --levels` gives the modes of those names, the worst
/// where two have one (bd2's phugoid as two real roots, one growing) and
/// `NaN` where none has it (bd's case 4 has no spiral), for three flight
/// phase categories and classes. `heavy` is plane with 30 times the roll
/// inertia, for a slow roll mode. Each column is refused without the
/// category and class.
#[test]
fn other_mode_level_columns() {
    const COLUMNS: [&str; 3] = ["phugoid_level", "roll_level", "spiral_level"];
    let dir = folder("other-levels", "suprad", &[], &[]);
    // The samples' airfoils and body shapes.
    for f in std::fs::read_dir(runs_dir()).unwrap() {
        let f = f.unwrap();
        if f.path().extension().is_some_and(|e| e == "dat") {
            std::fs::copy(f.path(), dir.join(f.file_name())).unwrap();
        }
    }
    for name in ["bd", "bd2", "plane", "supergee", "supra0"] {
        for end in ["avl", "mass", "run"] {
            let f = format!("{name}.{end}");
            std::fs::copy(runs_dir().join(&f), dir.join(&f)).unwrap();
        }
    }
    for (end, from, to) in [
        ("avl", "", ""),
        ("mass", "  1.350  ", "  40.50  "),
        ("run", " 1.35000 ", " 40.5000 "),
    ] {
        let text = std::fs::read_to_string(dir.join(format!("plane.{end}"))).unwrap();
        assert!(end == "avl" || text.matches(from).count() == 1);
        let text = if end == "avl" {
            text
        } else {
            text.replace(from, to)
        };
        std::fs::write(dir.join(format!("heavy.{end}")), text).unwrap();
    }
    let sweep = |name: &str, case: usize, hq: &str| {
        let text = format!(
            "[sweep]\nmodel = \"{name}.avl\"\ncase = {case}\n\n[[parameter]]\npath = \"Mach\"\n\
             values = [0]\n\n[output]\ncolumns = [\"{}\"]\n{hq}",
            COLUMNS.join("\", \"")
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        volar(&dir, &["sweep", "s.toml", "-q", "--no-summary"])
    };
    // Which levels each column took.
    let mut seen = [const { std::collections::BTreeSet::new() }; 3];
    let cases = [
        ("plane", 1),
        ("supergee", 1),
        ("suprad", 5),
        ("supra0", 1),
        ("supra0", 3),
        ("supra0", 4),
        ("bd", 4),
        ("bd2", 4),
        ("heavy", 1),
    ];
    for (name, case) in cases {
        for (cat, class) in [("A", "IV"), ("B", "IIL"), ("C", "III")] {
            let at = format!("{name} case {case}, {cat},{class}");
            let hq = format!("hq_category = \"{cat}\"\nhq_class = \"{class}\"\n");
            let out = sweep(name, case, &hq);
            let err = String::from_utf8(out.stderr).unwrap();
            assert_eq!(out.status.code(), Some(0), "{at}: {err}");
            let text = String::from_utf8(out.stdout).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(lines.len(), 2, "{at}: {text}");
            assert!(lines[0].ends_with(&format!("),{},error", COLUMNS.join(","))));
            let cells: Vec<&str> = lines[1].split(',').collect();
            let own = &cells[cells.len() - 4..cells.len() - 1];
            let (n, levels) = (case.to_string(), format!("{cat},{class}"));
            let model = format!("{name}.avl");
            let args = ["modes", &model, "--case", &n, "--json", "-q"];
            let out = volar(&dir, &[&args[..], &["--levels", &levels]].concat());
            assert_eq!(out.status.code(), Some(0), "{at}");
            let v: Value = serde_json::from_slice(&out.stdout).unwrap();
            let modes = v["cases"][0]["modes"].as_array().unwrap();
            for (k, column) in COLUMNS.iter().enumerate() {
                let mode = column.strip_suffix("_level").unwrap();
                let of = |m: &Value| match m["level"].as_str().unwrap() {
                    "one" => "1",
                    "two" => "2",
                    "three" => "3",
                    "worse" => "4",
                    other => panic!("{at}: {other}"),
                };
                let own_modes = modes.iter().filter(|m| m["name"] == mode);
                let want = own_modes.map(of).max().unwrap_or("NaN");
                assert_eq!(own[k], want, "{at}: {column}");
                seen[k].insert(want);
            }
        }
    }
    assert_eq!(
        seen.map(Vec::from_iter),
        [
            vec!["1", "2", "4"],
            vec!["1", "2", "3"],
            vec!["1", "2", "3", "4", "NaN"],
        ]
    );
    for (k, column) in COLUMNS.iter().enumerate() {
        let text = format!(
            "[sweep]\nmodel = \"plane.avl\"\n\n[[parameter]]\npath = \"Mach\"\nvalues = [0]\n\n\
             [output]\ncolumns = [\"roll.re\",\n{}\"{column}\"]\n",
            " ".repeat(k)
        );
        std::fs::write(dir.join("s.toml"), text).unwrap();
        for args in [&["sweep", "s.toml"][..], &["sweep", "s.toml", "--dry-run"]] {
            let out = volar(&dir, args);
            assert_eq!(out.status.code(), Some(1));
            assert_eq!(
                String::from_utf8(out.stderr).unwrap(),
                format!(
                    "volar sweep: line 10: mode column `{column}` needs [output] `hq_category` \
                     and `hq_class` (such as \"A\" and \"IIL\")\n"
                )
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T1921: a dry run refuses `sp_level` without the levels exactly as a
/// run does (message, line, exit 1, nothing on stdout), and its JSON names
/// the levels when given; without a mass file the run names that first.
#[test]
fn dry_run_checks_sp_level() {
    let dir = folder("sp-level-dry", "plane", &[], &[]);
    let text = "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"beta\"\nvalues = [0]\n\n\
                [output]\ncolumns = [\"CL\",\n  \"sp_level\"]\n";
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let want = "volar sweep: line 11: mode column `sp_level` needs [output] `hq_category` and `hq_class` (such as \"A\" and \"IIL\")\n";
    for args in [
        &["sweep", "s.toml"][..],
        &["sweep", "s.toml", "--dry-run"],
        &["sweep", "s.toml", "--dry-run", "--json"],
    ] {
        let out = volar(&dir, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert_eq!(String::from_utf8(out.stderr).unwrap(), want, "{args:?}");
    }
    std::fs::write(
        dir.join("s.toml"),
        format!("{text}hq_category = \"B\"\nhq_class = \"IV\"\n"),
    )
    .unwrap();
    let out = volar(&dir, &["sweep", "s.toml", "--dry-run", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["levels"],
        serde_json::json!({"category": "B", "class": "IV"})
    );
    // Without levels in the file, no key.
    std::fs::write(dir.join("s.toml"), text.replace(",\n  \"sp_level\"", "")).unwrap();
    let out = volar(&dir, &["sweep", "s.toml", "--dry-run", "--json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v.get("levels").is_none());
    // No mass file: the mass message comes first, as before.
    std::fs::write(dir.join("s.toml"), text).unwrap();
    std::fs::remove_file(dir.join("plane.mass")).unwrap();
    let out = volar(&dir, &["sweep", "s.toml"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "volar sweep: line 11: mode column `sp_level` needs a mass file (the system's mass and inertia)\n"
    );
}

/// T3102: without gravity plane's bank angle turns nothing, so its spiral is
/// neutral: AVL's list leaves the eigenvalue of zero out, and each of the
/// spiral's cells is `NaN` in the CSV, which the summary counts and `--best`
/// passes over. With gravity the same points have a spiral.
#[test]
fn a_neutral_mode_has_no_cells() {
    let page = volar_testdata::doc_text("docs/sweep.md");
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(page.contains("a spiral that is neutral at one point of a sweep has `NaN` there"));
    for (g, neutral) in [("0.00000", true), ("32.1740", false)] {
        let dir = folder("neutral", "plane", &[], &[]);
        let run = std::fs::read_to_string(dir.join("plane.run")).unwrap();
        let lines = run.lines().map(|l| match l.split_whitespace().next() {
            Some("grav.acc.") => format!(" grav.acc. = {g} ft/s^2\n"),
            _ => format!("{l}\n"),
        });
        std::fs::write(dir.join("plane.run"), lines.collect::<String>()).unwrap();
        let sweep = "[sweep]\nmodel = \"plane.avl\"\ncase = 1\n\n[[parameter]]\npath = \"CL\"\n\
                     values = [0.3, 0.4]\n\n[output]\ncolumns = [\"CL\", \"spiral.re\", \
                     \"spiral.zeta\", \"spiral.wn\", \"spiral.cond\", \"roll.zeta\"]\n";
        std::fs::write(dir.join("s.toml"), sweep).unwrap();
        let out = volar(&dir, &["sweep", "s.toml", "-q", "-o", "out.csv"]);
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(0), "{err}");
        let csv = std::fs::read_to_string(dir.join("out.csv")).unwrap();
        let mut rows = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
        let header = rows.next().unwrap();
        let at = |n: &str| header.iter().position(|h| *h == n).unwrap();
        let mut count = 0;
        for row in rows {
            for name in ["spiral.re", "spiral.zeta", "spiral.wn", "spiral.cond"] {
                assert_eq!(row[at(name)] == "NaN", neutral, "{name}: {csv}");
            }
            assert_eq!(row[at("roll.zeta")], "1", "{csv}");
            count += 1;
        }
        assert_eq!(count, 2);
        let noted = err.contains("no values; 2 rows NaN");
        assert_eq!(noted, neutral, "{err}");
        let out = volar(
            &dir,
            &["sweep", "--summary", "out.csv", "--best", "spiral.re"],
        );
        assert_eq!(out.status.code(), Some(0));
        let best = String::from_utf8(out.stdout).unwrap();
        let best: Vec<&str> = best.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(best[0], header.join(","));
        assert_eq!(best.len(), if neutral { 1 } else { 2 }, "{best:?}");
        assert!(neutral || csv.lines().any(|l| l == best[1]), "{best:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
