//! T950: `volar grid FILE.avl --vary VAR=FROM:TO:COUNT ...` solves every
//! combination of the values about a run case's state and writes
//! `volar_aero::sweep::table_csv`.
//!
//! - test (a direct case), plane and vanilla (trimmed cases, from a fresh
//!   session as `volar solve` trims them): the table equals, byte for byte,
//!   `table_csv` of `sweep::row` (or `row_with_derivatives`) of each state
//!   of `sweep::grid` solved alone by `volar_aero::solve`; `--fast` equals
//!   `solve_grid`'s fast results byte for byte; the first `--vary` changes
//!   slowest. A grid that varies the Mach number has its `mach` column
//!   (T1368).
//! - A state that fails (Mach 1.2) keeps its error in the table, with an
//!   exact summary on stderr and exit 1; an unknown variable gives the
//!   exact message (exit 1); a bad range exit 2; `--output` and `--force`.
//! - T954: rate axes `wx`, `wy`, `wz` set the rotation rate's geometry-axis
//!   components as given, with alpha too.
//! - T955: `--design` (testdes, the default case) and `--run` (a copy of
//!   plane.run; a missing file's exact error).
//! - T957: `--states TABLE.csv` re-solves a table written by `volar grid`
//!   byte for byte; malformed or foreign tables give exact errors;
//!   `--states` with `--vary` is refused.
//! - T3379: `--vary` of a design variable (testdes, supra): each row equals,
//!   bit for bit, that of the same state solved with `--design NAME=VALUE`;
//!   one setup; the table's `gK` columns read back by `--states`; a name that
//!   a control has too is the control's, with a warning; exact refusals.
//! - T3416: a note where a control or design variable varies and the case's
//!   one trimmed alpha stays (supra): its words, and where there is none.
//! - T953: `--timing` names the states and the setups `solve_grid` counts
//!   (2 on the fast path for plane's 2 Mach x 2 xref values, 4 without),
//!   then the stages; stdout is unchanged byte for byte.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_aero::sweep::{
    SweepAxis, SweepVariable, grid, row, row_with_derivatives, solve_grid, table_csv,
};
use volar_aero::{
    AxisOptions, OperatingPoint, Session, TRIM_ITERATIONS, case_constraints, exec, operating_point,
    references, solve,
};
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::case::RunFile;
use volar_testdata::runs_dir;

struct Model {
    file: AvlFile,
    mesh: Mesh,
    run: RunFile,
}

fn model(name: &str) -> Model {
    let path = runs_dir().join(format!("{name}.avl"));
    let case = volar_io::case::load(&path).unwrap();
    let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
    let mesh = Mesh::from_avl(&case.avl, &runs_dir(), latin1).unwrap();
    Model {
        file: case.avl,
        mesh,
        run: case.run,
    }
}

/// Run case 1's state as `volar solve` reaches it: the case's own state
/// when it is direct, else EXEC from a fresh session.
fn base(m: &Model) -> OperatingPoint {
    let n = m.file.control_names().len();
    let axes = AxisOptions::default();
    if let Ok(p) = operating_point(&m.run, &m.file.header, n, 0, axes) {
        return p;
    }
    let c = case_constraints(&m.run, &m.file.header, n, 0).unwrap();
    let start = Session::new().start(&c, n);
    let deldes = vec![0.0; m.mesh.n_designs];
    exec(
        &m.file,
        &m.mesh,
        &c.icon,
        &c.conval,
        &start,
        &deldes,
        TRIM_ITERATIONS,
        axes,
        c.xyz_ref,
    )
    .unwrap()
    .point
}

/// The table the library gives for `vary` (CLI units) about `base`.
fn expected(m: &Model, vary: &[(&str, &[f64])], fast: bool, derivatives: bool) -> String {
    expected_with(m, vary, fast, derivatives, &vec![0.0; m.mesh.n_designs])
}

/// [`expected`] with design values `deldes` (T955).
fn expected_with(
    m: &Model,
    vary: &[(&str, &[f64])],
    fast: bool,
    derivatives: bool,
    deldes: &[f64],
) -> String {
    let dtr = std::f64::consts::PI / 180.0;
    let axes: Vec<SweepAxis> = vary
        .iter()
        .map(|(name, values)| {
            let (variable, scale) = match *name {
                "alpha" => (SweepVariable::Alpha, dtr),
                "beta" => (SweepVariable::Beta, dtr),
                "mach" => (SweepVariable::Mach, 1.0),
                "xref" => (SweepVariable::Xref, 1.0),
                "wx" => (SweepVariable::P, 1.0),
                "wy" => (SweepVariable::Q, 1.0),
                "wz" => (SweepVariable::R, 1.0),
                c => (SweepVariable::Control(c.to_string()), 1.0),
            };
            SweepAxis {
                variable,
                values: values.iter().map(|v| v * scale).collect(),
            }
        })
        .collect();
    let points = grid(&base(m), &axes, &m.file.control_names()).unwrap();
    let results = if fast {
        solve_grid(&m.file, &m.mesh, &points, deldes, true).0
    } else {
        points
            .iter()
            .map(|p| solve(&m.file, &m.mesh, p, deldes))
            .collect()
    };
    let refs = references(&m.file.header);
    // T1368: a grid that varies the Mach number carries it in each row.
    let with_mach = vary.iter().any(|(name, _)| *name == "mach");
    let rows: Vec<_> = points
        .iter()
        .zip(&results)
        .map(|(p, r)| {
            let mut row = if derivatives {
                row_with_derivatives(p, r, refs, AxisOptions::default())
            } else {
                row(p, r)
            };
            if with_mach {
                row.mach = Some(p.mach);
            }
            row
        })
        .collect();
    table_csv(&rows).unwrap()
}

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .arg("grid")
        .args(args)
        .output()
        .unwrap()
}

fn table(args: &[&str]) -> String {
    let out = volar(&runs_dir(), args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn tables_equal_the_library() {
    let test = model("test");
    assert!(operating_point(&test.run, &test.file.header, 4, 0, AxisOptions::default()).is_ok());
    let got = table(&[
        "test.avl",
        "--vary",
        "alpha=-2:6:5",
        "--vary",
        "beta=0:4:3",
        "-q",
    ]);
    let alphas = [-2.0, 0.0, 2.0, 4.0, 6.0];
    let betas = [0.0, 2.0, 4.0];
    assert_eq!(
        got,
        expected(&test, &[("alpha", &alphas), ("beta", &betas)], false, false)
    );
    assert_eq!(got.lines().count(), 1 + 15);
    // The first --vary changes slowest.
    let first: Vec<&str> = got
        .lines()
        .skip(1)
        .map(|l| l.split(',').next().unwrap())
        .collect();
    assert_eq!(first[0], first[2]);
    assert_ne!(first[2], first[3]);

    let plane = model("plane");
    assert!(operating_point(&plane.run, &plane.file.header, 3, 0, AxisOptions::default()).is_err());
    let vary: &[(&str, &[f64])] = &[("alpha", &[0.0, 2.0, 4.0]), ("elevator", &[-2.0, 2.0])];
    let args = [
        "plane.avl",
        "--vary",
        "alpha=0:4:3",
        "--vary",
        "elevator=-2:2:2",
    ];
    assert_eq!(table(&args), expected(&plane, vary, false, false));
    let mut fast = args.to_vec();
    fast.push("--fast");
    assert_eq!(table(&fast), expected(&plane, vary, true, false));
    let mut derivs = args.to_vec();
    derivs.push("--derivatives");
    let d = table(&derivs);
    assert_eq!(d, expected(&plane, vary, false, true));
    assert!(d.starts_with("alpha,beta,wx,wy,wz,d1,d2,d3,CL,CD,CY,Cl,Cm,Cn,CLff,CDff,CYff,e,CLa,"));

    let vanilla = model("vanilla");
    let vary: &[(&str, &[f64])] = &[("mach", &[0.0, 0.3, 0.6]), ("xref", &[0.0, 1.0])];
    assert_eq!(
        table(&[
            "vanilla.avl",
            "--vary",
            "mach=0:0.6:3",
            "--vary",
            "xref=0:1:2"
        ]),
        expected(&vanilla, vary, false, false)
    );
}

#[test]
fn failed_states_stay_in_the_table() {
    let plane = model("plane");
    let out = volar(&runs_dir(), &["plane.avl", "--vary", "mach=0.5:1.2:2"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        expected(&plane, &[("mach", &[0.5, 1.2])], false, false)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "volar grid: 1 of 2 states failed to solve (see the table's error column)\n"
    );
}

#[test]
fn refusals() {
    let out = volar(&runs_dir(), &["plane.avl", "--vary", "flap=0:1:2"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "volar grid: --vary: no control is named \"flap\"; vary alpha, beta, wx, wy, wz, mach, \
         xref or a control of plane.avl (its controls: aileron, elevator, rudder)\n"
    );
    // T2931: the variable or control meant, in another case or a letter off;
    // none for a name of a control the airplane doesn't have.
    for (wrong, hint) in [
        ("Alpha", "; did you mean `alpha`?"),
        ("elevatr", "; did you mean `elevator`?"),
        ("betta", "; did you mean `beta`?"),
        ("WX", "; did you mean `wx`?"),
        ("wk", ""),
        ("spoiler", ""),
    ] {
        let out = volar(
            &runs_dir(),
            &["plane.avl", "--vary", &format!("{wrong}=0:1:2")],
        );
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            format!(
                "volar grid: --vary: no control is named \"{wrong}\"; vary alpha, beta, wx, wy, \
                 wz, mach, xref or a control of plane.avl (its controls: aileron, elevator, \
                 rudder){hint}\n"
            )
        );
    }
    for (arg, msg) in [
        (
            "alpha=0:1",
            "must be VAR=FROM:TO:COUNT, such as alpha=0:10:11",
        ),
        ("0:1:2", "must be VAR=FROM:TO:COUNT, such as alpha=0:10:11"),
        (
            "=0:1:2",
            "must be VAR=FROM:TO:COUNT: the variable name is missing",
        ),
        (
            "alpha=0:1:1",
            "must be VAR=FROM:TO:COUNT: the count \"1\" must be a whole number from 2 up",
        ),
    ] {
        let out = volar(&runs_dir(), &["plane.avl", "--vary", arg]);
        assert_eq!(out.status.code(), Some(2), "{arg}");
        assert!(out.stdout.is_empty());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(msg), "{arg}: {err}");
    }
    let out = volar(&runs_dir(), &["plane.avl"]);
    assert_eq!(out.status.code(), Some(2));
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("volar-grid-{tag}-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn output_file() {
    let dir = scratch("output");
    let f = dir.join("t.csv");
    let avl = runs_dir().join("test.avl");
    let args = [
        avl.to_str().unwrap(),
        "--vary",
        "alpha=0:2:2",
        "-o",
        f.to_str().unwrap(),
    ];
    let out = volar(&dir, &args);
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        expected(&model("test"), &[("alpha", &[0.0, 2.0])], false, false)
    );
    let again = volar(&dir, &args);
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&again.stderr),
        format!(
            "volar grid: {} exists; add --force to replace it\n",
            f.display()
        )
    );
    let mut forced = args.to_vec();
    forced.push("--force");
    assert!(volar(&dir, &forced).status.success());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T953: `--timing` names the states and the factorized setups
/// `solve_grid` built, then each stage; stdout is unchanged.
#[test]
fn timing_counts_the_setups() {
    let plane = model("plane");
    let base = base(&plane);
    let mut points = Vec::new();
    for mach in [0.0, 0.4] {
        for xref in [0.0, 1.0] {
            let mut p = base.clone();
            p.mach = mach;
            p.xyz_ref[0] = xref;
            points.push(p);
        }
    }
    let deldes = vec![0.0; plane.mesh.n_designs];
    for (fast, flag) in [(true, Some("--fast")), (false, None)] {
        let setups = solve_grid(&plane.file, &plane.mesh, &points, &deldes, fast).1;
        let mut args = vec![
            "plane.avl",
            "--vary",
            "mach=0:0.4:2",
            "--vary",
            "xref=0:1:2",
        ];
        args.extend(flag);
        let plain = volar(&runs_dir(), &args);
        args.push("--timing");
        let timed = volar(&runs_dir(), &args);
        assert!(timed.status.success());
        assert!(timed.stdout == plain.stdout, "{flag:?}");
        let err = String::from_utf8(timed.stderr).unwrap();
        let lines: Vec<&str> = err.lines().collect();
        assert_eq!(
            lines[0],
            format!(
                "volar grid: case 1: 4 states, {setups} factorized setup{}",
                if setups == 1 { "" } else { "s" }
            )
        );
        let stages: Vec<&str> = lines[1..]
            .iter()
            .map(|l| {
                let rest = l.strip_prefix("volar grid: case 1: ").unwrap();
                let (name, ms) = rest.rsplit_once(' ').unwrap();
                assert_eq!(ms, "ms", "{l}");
                let (name, value) = name.rsplit_once(' ').unwrap();
                assert!(value.parse::<f64>().unwrap() >= 0.0, "{l}");
                name
            })
            .collect();
        assert_eq!(
            stages,
            [
                "trim (EXEC: setup and Newton steps)",
                "grid (setups and solves of every state)",
                "listings",
                "total"
            ]
        );
    }
    // Without bodies the fast path factors once per Mach number.
    assert!(plane.mesh.bodies.is_empty());
    assert_eq!(
        solve_grid(&plane.file, &plane.mesh, &points, &deldes, true).1,
        2
    );
    assert_eq!(
        solve_grid(&plane.file, &plane.mesh, &points, &deldes, false).1,
        4
    );
}

/// T954: `wx`, `wy` and `wz` axes.
#[test]
fn rate_axes() {
    let plane = model("plane");
    let vary: &[(&str, &[f64])] = &[("alpha", &[0.0, 4.0]), ("wy", &[-0.02, 0.0, 0.02])];
    let got = table(&[
        "plane.avl",
        "--vary",
        "alpha=0:4:2",
        "--vary",
        "wy=-0.02:0.02:3",
    ]);
    assert_eq!(got, expected(&plane, vary, false, false));
    // The rate is the value given in every state, whatever alpha is.
    let wy: Vec<&str> = got
        .lines()
        .skip(1)
        .map(|l| l.split(',').nth(3).unwrap())
        .collect();
    assert_eq!(wy, ["-0.02", "0.0", "0.02", "-0.02", "0.0", "0.02"]);
    for axis in ["wx", "wz"] {
        let arg = format!("{axis}=0:0.01:2");
        assert_eq!(
            table(&["plane.avl", "--vary", &arg]),
            expected(&plane, &[(axis, &[0.0, 0.01])], false, false),
            "{axis}"
        );
    }
}

/// T955: `--design` and `--run`.
#[test]
fn designs_and_run_files() {
    let testdes = model("testdes");
    assert!(matches!(testdes.run, RunFile::Missing));
    let mut deldes = vec![0.0; testdes.mesh.n_designs];
    deldes[1] = 3.0;
    deldes[4] = -1.5;
    let vary: &[(&str, &[f64])] = &[("alpha", &[0.0, 2.0])];
    let got = table(&[
        "testdes.avl",
        "--vary",
        "alpha=0:2:2",
        "--design",
        "Des2=3",
        "--design=Des5=-1.5",
    ]);
    assert_eq!(got, expected_with(&testdes, vary, false, false, &deldes));
    assert_ne!(got, expected(&testdes, vary, false, false));
    let out = volar(
        &runs_dir(),
        &["testdes.avl", "--vary", "alpha=0:2:2", "--design", "X=1"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "volar grid: --design X=1: testdes.avl has no design variable named \"X\" (its design \
         variables: Des1, Des2, Des3, Des4, Des5)\n"
    );

    let dir = scratch("run");
    let copy = dir.join("other.run");
    std::fs::copy(runs_dir().join("plane.run"), &copy).unwrap();
    let avl = runs_dir().join("plane.avl");
    let args = [avl.to_str().unwrap(), "--vary", "alpha=0:2:2"];
    let plain = volar(&dir, &args);
    let mut with_run = args.to_vec();
    with_run.extend(["--run", copy.to_str().unwrap()]);
    let other = volar(&dir, &with_run);
    assert!(other.status.success());
    assert!(other.stdout == plain.stdout);
    let missing = dir.join("none.run");
    let mut bad = args.to_vec();
    bad.extend(["--run", missing.to_str().unwrap()]);
    let out = volar(&dir, &bad);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .starts_with(&format!("volar grid: can't read {}: ", missing.display())),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T957: `--states TABLE.csv` solves the states a table lists.
#[test]
fn states_from_a_table() {
    let dir = scratch("states");
    let avl = runs_dir().join("plane.avl");
    let p = avl.to_str().unwrap();
    let table = dir.join("t.csv");
    let t = table.to_str().unwrap();
    let first = volar(
        &dir,
        &[
            p,
            "--vary",
            "alpha=0:4:3",
            "--vary",
            "elevator=-2:2:2",
            "--vary",
            "wz=0:0.01:2",
            "-o",
            t,
        ],
    );
    assert!(first.status.success());
    let again = volar(&dir, &[p, "--states", t]);
    assert!(again.status.success());
    assert!(again.stdout == std::fs::read(&table).unwrap());
    // With derivatives, the same states.
    let d = volar(&dir, &[p, "--states", t, "--derivatives"]);
    let want = volar(
        &dir,
        &[
            p,
            "--vary",
            "alpha=0:4:3",
            "--vary",
            "elevator=-2:2:2",
            "--vary",
            "wz=0:0.01:2",
            "--derivatives",
        ],
    );
    assert!(d.stdout == want.stdout);
    // A malformed table, a table of another configuration, a missing file.
    let bad = dir.join("bad.csv");
    std::fs::write(&bad, "alpha,beta\n1,2\n").unwrap();
    let out = volar(&dir, &[p, "--states", bad.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "volar grid: {}: the first line is not a sweep table header\n",
            bad.display()
        )
    );
    let other = dir.join("other.csv");
    let test = runs_dir().join("test.avl");
    assert!(
        volar(
            &dir,
            &[
                test.to_str().unwrap(),
                "--vary",
                "alpha=0:1:2",
                "-q",
                "-o",
                other.to_str().unwrap()
            ]
        )
        .status
        .success()
    );
    let out = volar(&dir, &[p, "--states", other.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "volar grid: {}: state 0 has 4 control deflections, {p} has 3 controls\n",
            other.display()
        )
    );
    let out = volar(
        &dir,
        &[p, "--states", dir.join("none.csv").to_str().unwrap()],
    );
    assert_eq!(out.status.code(), Some(1));
    // --states and --vary don't go together.
    let out = volar(&dir, &[p, "--states", t, "--vary", "alpha=0:1:2"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A CSV's columns without the design variables' `gK`, and those columns.
fn split_designs(csv: &str) -> (String, Vec<Vec<String>>) {
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let is_design: Vec<bool> = head
        .iter()
        .map(|c| {
            c.strip_prefix('g')
                .is_some_and(|k| k.parse::<usize>().is_ok())
        })
        .collect();
    let mut plain = String::new();
    let mut designs = Vec::new();
    for line in csv.lines() {
        let cells: Vec<&str> = line.split(',').collect();
        assert_eq!(cells.len(), head.len());
        let of = |design: bool| -> Vec<&str> {
            cells
                .iter()
                .zip(&is_design)
                .filter(|(_, d)| **d == design)
                .map(|(c, _)| *c)
                .collect()
        };
        plain.push_str(&of(false).join(","));
        plain.push('\n');
        designs.push(of(true).iter().map(|c| (*c).to_string()).collect());
    }
    (plain, designs)
}

/// A sample, the design variable that varies, its column and values, the other
/// axis and the options.
type VaryDesign<'a> = (&'a str, &'a str, &'a str, &'a [f64], &'a str, &'a [&'a str]);

/// T3379: design variables among the axes.
#[test]
fn design_variables_vary() {
    let dir = scratch("vary-designs");
    let cases: [VaryDesign; 4] = [
        (
            "testdes",
            "Des2",
            "g2",
            &[-3.0, 0.0, 3.0],
            "alpha=0:4:2",
            &[],
        ),
        (
            "testdes",
            "Des5",
            "g5",
            &[-1.0, 1.0],
            "beta=0:5:2",
            &["--derivatives", "--printed-moments", "--design", "Des1=2"],
        ),
        (
            "supra",
            "twist",
            "g1",
            &[-2.0, 2.0],
            "elevator=-3:3:2",
            &["-q"],
        ),
        (
            "supra",
            "twist",
            "g1",
            &[-2.0, 2.0],
            "mach=0:0.3:2",
            &["-q", "--trailing-legs"],
        ),
    ];
    for (k, (sample, name, column, values, other, options)) in cases.into_iter().enumerate() {
        let avl = runs_dir().join(format!("{sample}.avl"));
        let avl = avl.to_str().unwrap();
        let (from, to, n) = (values[0], values[values.len() - 1], values.len());
        let range = format!("{name}={from}:{to}:{n}");
        let mut args = vec![avl, "--vary", &range, "--vary", other];
        args.extend(options);
        let out = volar(&dir, &args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let csv = String::from_utf8(out.stdout).unwrap();
        let (plain, designs) = split_designs(&csv);
        assert_eq!(designs[0], [column]);
        assert_eq!(designs.len(), 1 + 2 * n);
        // The states of one value, as a table without the design's column.
        let lines: Vec<&str> = plain.lines().collect();
        for (i, value) in values.iter().enumerate() {
            let rows = &lines[1 + 2 * i..][..2];
            for d in &designs[1 + 2 * i..][..2] {
                assert_eq!(d[0].parse::<f64>().unwrap().to_bits(), value.to_bits());
            }
            let table = dir.join(format!("s{k}-{i}.csv"));
            let want = format!("{}\n{}\n{}\n", lines[0], rows[0], rows[1]);
            std::fs::write(&table, &want).unwrap();
            let one = format!("--design={name}={value}");
            let mut args = vec![avl, "--states", table.to_str().unwrap(), &one];
            args.extend(options);
            let alone = volar(&dir, &args);
            assert!(alone.status.success());
            assert_eq!(
                String::from_utf8(alone.stdout).unwrap(),
                want,
                "{sample} {name}={value}"
            );
        }
        // The rows of two values differ, or the test shows nothing.
        let outputs = |line: &str| {
            line.split(',')
                .skip(9)
                .map(String::from)
                .collect::<Vec<_>>()
        };
        assert_ne!(outputs(lines[1]), outputs(lines[3]));
        // The table read back gives itself.
        let table = dir.join(format!("t{k}.csv"));
        std::fs::write(&table, &csv).unwrap();
        let mut args = vec![avl, "--states", table.to_str().unwrap()];
        args.extend(options);
        let again = volar(&dir, &args);
        assert_eq!(String::from_utf8(again.stdout).unwrap(), csv);
        // The fast path is close and has the same columns.
        let mut args = vec![avl, "--vary", &range, "--vary", other, "--fast"];
        args.extend(options);
        let fast = String::from_utf8(volar(&dir, &args).stdout).unwrap();
        for (a, b) in csv.lines().zip(fast.lines()) {
            for (a, b) in a.split(',').zip(b.split(',')) {
                match (a.parse::<f64>(), b.parse::<f64>()) {
                    (Ok(a), Ok(b)) => assert!((a - b).abs() <= 1e-10 * a.abs().max(1.0), "{a} {b}"),
                    _ => assert_eq!(a, b),
                }
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3416: with a design variable or a control on an axis, a case that trims
/// alpha says once on stderr that its one trim is kept and `CL` changes, which
/// it does; the table is the same bytes.
#[test]
fn a_kept_trim_is_noted() {
    let sweep = "a sweep file trims each state (volar sweep)";
    let kept = |case: usize, held: &str, turned: &str| {
        format!(
            "volar grid: note: run case {case} is trimmed once, so every state keeps its {held}, \
             and CL and the moments change with {turned}; {sweep}\n"
        )
    };
    let all = "alpha, aileron, elevator and rudder";
    let cases: [(&[&str], String); 11] = [
        (&["2", "--vary", "twist=-2:2:2"], kept(2, all, "twist")),
        (&["2", "--vary", "flap=0:3:2"], kept(2, all, "flap")),
        (
            &["2", "--vary", "elevator=-1:1:2"],
            kept(2, "alpha, aileron and rudder", "elevator"),
        ),
        (
            &["3", "--vary", "flap=0:3:2", "--vary", "twist=0:1:2"],
            kept(3, all, "flap and twist"),
        ),
        // Alpha is on an axis, or no axis moves a surface.
        (&["2", "--vary", "alpha=0:4:2"], String::new()),
        (&["2", "--vary", "mach=0:0.1:2"], String::new()),
        (
            &["2", "--vary", "twist=0:1:2", "--vary", "alpha=0:4:2"],
            String::new(),
        ),
        // Case 1 trims its moments at a given alpha, unless --cl trims it.
        (&["1", "--vary", "twist=0:1:2"], String::new()),
        (
            &["1", "--vary", "twist=0:1:2", "--cl", "0.4"],
            kept(1, all, "twist"),
        ),
        (&["2", "-q", "--vary", "twist=0:1:2"], String::new()),
        (
            &["2", "--json", "--vary", "twist=0:1:2"],
            kept(2, all, "twist"),
        ),
    ];
    for (args, want) in cases {
        let out = volar(&runs_dir(), &[&["supra.avl", "--case"], args].concat());
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(out.status.success(), "{args:?}: {err}");
        let notes: String = (err.split_inclusive('\n'))
            .filter(|l| l.starts_with("volar grid: note: "))
            .collect();
        assert_eq!(notes, want, "{args:?}");
        if want.is_empty() || args.contains(&"--json") {
            continue;
        }
        let text = String::from_utf8(out.stdout).unwrap();
        assert_eq!(
            table(&[&["supra.avl", "-q", "--case"], args].concat()),
            text
        );
        let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split(',').collect()).collect();
        let column = |name: &str| -> Vec<f64> {
            let k = rows[0].iter().position(|c| *c == name).unwrap();
            rows[1..].iter().map(|r| r[k].parse().unwrap()).collect()
        };
        let (alpha, cl) = (column("alpha"), column("CL"));
        assert!(alpha.iter().all(|a| *a == alpha[0]), "{args:?}");
        assert!((cl[1] - cl[0]).abs() > 1e-3, "{args:?}: {cl:?}");
    }
    // The first case of test.run trims nothing, and nor does a sample without
    // a run file.
    for args in [
        ["test.avl", "--vary", "elevator=0:1:2"],
        ["testdes.avl", "--vary", "Des2=0:1:2"],
    ] {
        let out = volar(&runs_dir(), &args);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(out.status.success(), "{args:?}: {err}");
        assert!(!err.contains("trimmed once"), "{args:?}: {err}");
    }
}

/// T3379: the columns come in the file's order whatever that of the axes is,
/// `--vary` goes before `--design`'s value of the same variable, all states
/// share one setup, and the JSON has the CSV's numbers.
#[test]
fn several_design_variables() {
    let args = [
        "testdes.avl",
        "--vary",
        "Des4=0:1:2",
        "--vary",
        "Des1=2:4:3",
    ];
    let csv = table(&args);
    let (_, designs) = split_designs(&csv);
    assert_eq!(designs[0], ["g1", "g4"]);
    let got: Vec<[f64; 2]> = designs[1..]
        .iter()
        .map(|d| [d[0].parse().unwrap(), d[1].parse().unwrap()])
        .collect();
    let want = [
        [2.0, 0.0],
        [3.0, 0.0],
        [4.0, 0.0],
        [2.0, 1.0],
        [3.0, 1.0],
        [4.0, 1.0],
    ];
    assert_eq!(got, want);
    let mut with = args.to_vec();
    with.push("--design=Des4=7");
    assert_eq!(table(&with), csv);
    with[5] = "--design=Des5=7";
    assert_ne!(table(&with), csv);
    let mut timed = args.to_vec();
    timed.push("--timing");
    let out = volar(&runs_dir(), &timed);
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        err.contains("volar grid: case 1: 6 states, 1 factorized setup\n"),
        "{err}"
    );
    let mut json = args.to_vec();
    json.push("--json");
    let v: serde_json::Value = serde_json::from_str(&table(&json)).unwrap();
    assert_eq!(v["designs"], serde_json::json!(["Des1", "Des4"]));
    for (row, want) in v["rows"].as_array().unwrap().iter().zip(want) {
        assert_eq!(row["deldes"], serde_json::json!(want));
    }
    // Without such an axis neither key nor column.
    let v = table(&[
        "testdes.avl",
        "--vary",
        "alpha=0:1:2",
        "--design=Des1=2",
        "--json",
    ]);
    assert!(!v.contains("designs") && !v.contains("deldes"), "{v}");
}

/// T3379: refusals, and a name that is a control's and a design variable's.
#[test]
fn names_of_design_variables() {
    let refused = |args: &[&str], dir: &Path| {
        let out = volar(dir, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty());
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let list = "vary alpha, beta, wx, wy, wz, mach, xref, a control or a design variable of";
    assert_eq!(
        refused(&["testdes.avl", "--vary", "des2=0:1:2"], &runs_dir()),
        format!(
            "volar grid: --vary: no control or design variable is named \"des2\"; {list} \
             testdes.avl (it has none; its design variables: Des1, Des2, Des3, Des4, Des5); did \
             you mean `Des2`?\n"
        )
    );
    assert_eq!(
        refused(&["supra.avl", "--vary", "slat=0:1:2"], &runs_dir()),
        format!(
            "volar grid: --vary: no control or design variable is named \"slat\"; {list} \
             supra.avl (its controls: flap, aileron, elevator, rudder; its design variables: \
             twist)\n"
        )
    );
    let dir = scratch("design-names");
    // A table with a design variable that the configuration doesn't have.
    let csv = table(&["testdes.avl", "--vary", "Des5=0:1:2"]);
    std::fs::write(dir.join("t.csv"), &csv).unwrap();
    for (n, plural) in [(4, "s"), (1, "")] {
        let mut text = std::fs::read_to_string(runs_dir().join("testdes.avl")).unwrap();
        for k in n + 1..=5 {
            text = text.replace(&format!("Des{k} "), "Des1 ");
        }
        std::fs::write(dir.join("few.avl"), text).unwrap();
        assert_eq!(
            refused(&["few.avl", "--states", "t.csv"], &dir),
            format!(
                "volar grid: t.csv: it has a column g5, few.avl has {n} design variable{plural}\n"
            )
        );
    }
    // Headers that no table has.
    for bad in ["g0", "g", "gx", "g+5", "g05"] {
        std::fs::write(
            dir.join("bad.csv"),
            csv.replacen(",g5,", &format!(",{bad},"), 1),
        )
        .unwrap();
        assert_eq!(
            refused(&["few.avl", "--states", "bad.csv"], &dir),
            "volar grid: bad.csv: the first line is not a sweep table header\n",
            "{bad}"
        );
    }
    // The name of a control and of a design variable: the control's, and a
    // warning says so.
    let text = std::fs::read_to_string(runs_dir().join("testdes.avl")).unwrap();
    let both = text.replacen(
        "DESIGN\nDes1 1.0",
        "DESIGN\nDes1 1.0\nCONTROL\nDes1 1.0 0.7 0 0 0 1",
        1,
    );
    let both = both.replacen(
        "DESIGN\r\nDes1 1.0",
        "DESIGN\nDes1 1.0\nCONTROL\nDes1 1.0 0.7 0 0 0 1",
        1,
    );
    assert_ne!(both, text);
    std::fs::write(dir.join("both.avl"), both).unwrap();
    let out = volar(&dir, &["both.avl", "--vary", "Des1=0:1:2"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    let warning = "volar grid: warning: Des1 is a control and a design variable of both.avl; \
                   --vary turns the control\n";
    assert_eq!(err.matches(warning).count(), 1, "{err}");
    let (_, designs) = split_designs(&String::from_utf8(out.stdout).unwrap());
    assert!(designs.iter().all(Vec::is_empty));
    let out = volar(&dir, &["both.avl", "--vary", "Des1=0:1:2", "--quiet"]);
    assert!(!String::from_utf8_lossy(&out.stderr).contains("Des1 is a control"));
    std::fs::remove_dir_all(&dir).unwrap();
}
