//! T3126: `volar modes --margins FROM,TO`: how far each force and moment
//! derivative of a case can be scaled before a mode crosses neutral
//! stability.
//!
//! - Below each case's table, `volar_dyn::listing::margin_table`'s text for
//!   the case; in the JSON `margin_rows`' numbers bit for bit and its mode's name (T3832); all else
//!   unchanged. On plane, b737 and bd's seven cases, over three ranges.
//! - Each margin found is one: the eigenvalues of the system with the
//!   derivative scaled 1e-6 less and 1e-6 more have a different
//!   number of unstable modes.
//! - The recipe's numbers; the refusals.

use assert_cmd::Command;
use serde_json::Value;
use volar_cli::dynamics::{Loaded, Outcome, session_systems};
use volar_cli::modes_json::margin_scales;
use volar_dyn::eigen::Derivative;
use volar_dyn::eispack::rg_eigenvalues;
use volar_dyn::listing::{MARGIN_MASSES, MarginRow, margin_rows, margin_table};
use volar_dyn::names::ModeName;
use volar_dyn::sysmat::{SysInputs, sysmat};
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::runs_dir;

fn loaded(name: &str) -> Loaded {
    let path = &runs_dir().join(format!("{name}.avl"));
    let bytes = std::fs::read(path).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, &runs_dir()).unwrap();
    let run_path = companion_path(path, "run");
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(
        &std::fs::read(&run_path).unwrap_or_default(),
        &RunNames::new(&controls),
        &mut tables,
    );
    Loaded {
        mesh: Mesh::from_avl(&file, &runs_dir(), latin1).unwrap(),
        file,
        run: RunFile::Read { tables, report },
        run_name: String::new(),
        unitl: Loaded::unitl_for(path),
        designs: Vec::new(),
        forces: volar_aero::ForceOptions::default(),
    }
}

fn volar(args: &[&str]) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(runs_dir())
        .args(args)
        .output()
        .unwrap()
}

fn stdout(args: &[&str]) -> String {
    let out = volar(args);
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn inputs(name: &str, count: usize) -> Vec<SysInputs> {
    let l: Loaded = loaded(name);
    let cases: Vec<usize> = (1..=count).collect();
    let systems = session_systems(&l, &cases).unwrap();
    let of = |o| match o {
        Outcome::System(cs) => cs.inputs,
        Outcome::Skipped(why) => panic!("{why:?}"),
    };
    systems.into_iter().map(|(_, o)| of(o)).collect()
}

/// `(--margins=TEXT, its two scales)`.
const RANGES: [(&str, (f64, f64)); 3] = [
    ("--margins=1,0", (1.0, 0.0)),
    ("--margins=1,3", (1.0, 3.0)),
    ("--margins=-1, 2.5", (-1.0, 2.5)),
];

const SAMPLES: [(&str, usize); 3] = [("plane", 1), ("b737", 1), ("bd", 7)];

#[test]
fn the_scales_are_41_with_exact_ends() {
    for (_, (from, to)) in RANGES {
        let s = margin_scales((from, to));
        assert_eq!((s.len(), s[0], s[40]), (41, from, to));
        let step = (to - from) / 40.0;
        for w in s.windows(2) {
            assert!((w[1] - w[0] - step).abs() < 1e-15 * 4.0, "{w:?}");
        }
    }
    assert_eq!(margin_scales((1.0, 0.0))[10], 0.75);
}

#[test]
fn the_librarys_margins_in_both_outputs() {
    let mut found = 0;
    for (name, count) in SAMPLES {
        let file = format!("{name}.avl");
        let inputs = inputs(name, count);
        let plain_table = stdout(&["modes", &file, "--table", "-q"]);
        let plain_json: Value =
            serde_json::from_str(&stdout(&["modes", &file, "--json", "-q"])).unwrap();
        for (option, range) in RANGES {
            let scales = margin_scales(range);
            let text = stdout(&["modes", &file, "--table", "-q", option]);
            let mut rest = text.as_str();
            let mut without = String::new();
            for inp in &inputs {
                let table = margin_table(inp, &scales).unwrap();
                let at = rest
                    .find(&table)
                    .unwrap_or_else(|| panic!("{text}\n{table}"));
                without += &rest[..at];
                rest = &rest[at + table.len()..];
            }
            assert_eq!(without + rest, plain_table, "{name} {option}");

            let mut v: Value =
                serde_json::from_str(&stdout(&["modes", &file, "--json", "-q", option])).unwrap();
            let cases = v["cases"].as_array_mut().unwrap();
            assert_eq!(cases.len(), count);
            for (c, inp) in cases.iter_mut().zip(&inputs) {
                let got = c.as_object_mut().unwrap().remove("margins").unwrap();
                let rows = margin_rows(inp, &scales).unwrap();
                assert_eq!(got.as_array().unwrap().len(), 40);
                for (g, r) in got.as_array().unwrap().iter().zip(&rows) {
                    same(g, r);
                    found += usize::from(r.margin.is_some());
                }
            }
            assert_eq!(v, plain_json, "{name} {option}");
        }
    }
    assert!(found > 100, "{found}");
}

fn same(got: &Value, r: &MarginRow) {
    let bits = |k: &str| got[k].as_f64().map(f64::to_bits);
    let want = |x: Option<f64>| x.map(f64::to_bits);
    assert_eq!(got["derivative"], r.derivative);
    assert_eq!(bits("value"), Some(r.value.to_bits()));
    let m = r.margin.as_ref();
    assert_eq!(bits("scale"), want(m.map(|m| m.scale)));
    assert_eq!(bits("at_value"), want(m.map(|m| m.value)));
    assert_eq!(bits("frequency"), want(m.map(|m| m.frequency)));
    assert_eq!(bits("stop_scale"), want(r.stop));
    let turns = m.map(|m| {
        if m.destabilizing {
            "unstable"
        } else {
            "stable"
        }
    });
    assert_eq!(got["turns"].as_str(), turns);
    let mode = m.map(|m| m.mode.unwrap_or_else(|| panic!("no name: {r:?}")));
    assert_eq!(got["mode"], serde_json::to_value(mode).unwrap());
    assert_eq!(got.as_object().unwrap().len(), 8);
}

/// The unstable modes with derivative `d` times `s`, by AVL's own reduction
/// and without its tolerance.
fn unstable(inp: &SysInputs, d: Derivative, s: f64) -> usize {
    let mut p = inp.clone();
    let t = if d.moment {
        &mut p.cmtot_u
    } else {
        &mut p.cftot_u
    };
    t[d.component][d.axis] *= s;
    let a = sysmat(&p).unwrap().a;
    let rows: Vec<Vec<f64>> = a.iter().map(|r| r.to_vec()).collect();
    let values = rg_eigenvalues(&rows).unwrap();
    values.iter().filter(|v| v.0 > 0.0).count()
}

#[test]
fn a_mode_crosses_at_each_margin() {
    let mut checked = 0;
    for (name, count) in SAMPLES {
        for inp in inputs(name, count) {
            for (_, range) in RANGES {
                let way = (range.1 - range.0).signum();
                let rows = margin_rows(&inp, &margin_scales(range)).unwrap();
                for (d, r) in Derivative::all().into_iter().zip(&rows) {
                    let Some(m) = &r.margin else { continue };
                    let [before, after] =
                        [-1e-6, 1e-6].map(|h| unstable(&inp, d, m.scale + h * way));
                    let more = after > before;
                    assert_ne!(before, after, "{name} {range:?} {}", r.derivative);
                    assert_eq!(more, m.destabilizing, "{name} {range:?} {}", r.derivative);
                    assert_eq!(m.value.to_bits(), (r.value * m.scale).to_bits());
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 100, "{checked}");
}

/// T3834: the mass and the principal inertias, the last four rows.
#[test]
fn a_mode_crosses_at_each_mass_margin() {
    let mut found = Vec::new();
    for (name, count) in SAMPLES {
        for (case, inp) in inputs(name, count).into_iter().enumerate() {
            for (_, range) in RANGES {
                let way = (range.1 - range.0).signum();
                // `1,0` ends at no mass, where there is no motion: the scales
                // above zero alone, without an error.
                let rows = margin_rows(&inp, &margin_scales(range)).unwrap();
                for ((p, label), r) in MARGIN_MASSES.into_iter().zip(&rows[36..]) {
                    assert_eq!(r.derivative, label);
                    let Some(m) = &r.margin else { continue };
                    let growing = |s: f64| {
                        let mut q = inp.clone();
                        q.parval[p.index()] *= s;
                        let rows = sysmat(&q).unwrap().a.map(|r| r.to_vec());
                        let values = rg_eigenvalues(&rows).unwrap();
                        values.iter().filter(|v| v.0 > 0.0).count()
                    };
                    let at = format!("{name} {} {range:?} {label}", case + 1);
                    let [before, after] = [-1e-6, 1e-6].map(|h| growing(m.scale + h * way));
                    assert_ne!(before, after, "{at}");
                    assert_eq!(after > before, m.destabilizing, "{at}");
                    assert_eq!(m.value.to_bits(), (r.value * m.scale).to_bits());
                    found.push((name, case + 1, range.1, label, m.scale, m.mode));
                }
            }
        }
    }
    assert_eq!(found.len(), 23, "{found:?}");
    let scale = |name: &str, case: usize, to: f64, label: &str| {
        let of =
            |f: &&(&str, usize, f64, &str, f64, _)| (f.0, f.1, f.2, f.3) == (name, case, to, label);
        let f = found.iter().find(of).unwrap();
        assert_eq!(f.5, Some(ModeName::Phugoid), "{name} {case} {label}");
        f.4
    };
    // The recipe's: plane with 1.6 times the mass or the pitch inertia, bd in
    // its turn at 50 degrees of bank with 4 percent more.
    assert!((scale("plane", 1, 3.0, "mass") - 1.60).abs() < 0.005);
    assert!((scale("plane", 1, 3.0, "Iyy") - 1.60).abs() < 0.005);
    assert!((scale("bd", 6, 3.0, "mass") - 1.04).abs() < 0.005);
}

/// T3835: bd's turns of 0 to 60 degrees of bank: docs/dynamics.md's table of the
/// phugoid and of the masses' nearest margins, and its words about the 50 degrees.
#[test]
fn a_steep_turn_makes_the_phugoid_grow() {
    let of = |range: &str| -> Vec<Value> {
        let args = ["modes", "bd.avl", "--case", "all", "--json", "-q"];
        let v: Value =
            serde_json::from_str(&stdout(&[&args[..], &[range, "--levels", "B,I"]].concat()))
                .unwrap();
        v["cases"].as_array().unwrap().clone()
    };
    let (down, up) = (of("--margins=1,0"), of("--margins=1,3"));
    let phugoid = |case: &Value| -> Value {
        let modes = case["modes"].as_array().unwrap().iter();
        let mut found = modes.filter(|m| m["name"] == "phugoid" && m["im"].as_f64().unwrap() > 0.0);
        let one = found.next().unwrap().clone();
        assert!(found.next().is_none());
        one
    };
    let margin = |case: &Value, key: &str| -> Option<(f64, String)> {
        let rows = case["margins"].as_array().unwrap().iter();
        let row = rows.into_iter().find(|r| r["derivative"] == key).unwrap();
        let mode = row["mode"].as_str()?.to_string();
        Some((row["scale"].as_f64().unwrap(), mode))
    };
    let mut table = String::new();
    let mut growth = Vec::new();
    for (k, (d, u)) in down.iter().zip(&up).enumerate() {
        let m = phugoid(u);
        let re = m["re"].as_f64().unwrap();
        growth.push(re);
        let ratio = m["damping_ratio"].as_f64().unwrap();
        table += &format!("| {} | {re:.4} | {ratio:.4} |", 10 * k);
        for key in ["mass", "Ixx", "Iyy", "Izz"] {
            let near: Vec<String> = [margin(d, key), margin(u, key)]
                .into_iter()
                .flatten()
                .map(|(scale, mode)| match mode.as_str() {
                    "phugoid" => format!("{scale:.3}"),
                    "dutch_roll" => format!("{scale:.3} (Dutch roll)"),
                    _ => panic!("{key} {mode}"),
                })
                .collect();
            table += &if near.is_empty() {
                " |".into()
            } else {
                format!(" {} |", near.join(", "))
            };
        }
        table += "\n";
    }
    let page = volar_testdata::doc_text("docs/dynamics.md");
    assert!(page.contains(&format!("---:|\n{table}\n")), "\n{table}");
    // The page's words about 50 degrees.
    let at = |case: usize, key: &str| phugoid(&up[case])[key].clone();
    let levels: Vec<Value> = (0..7).map(|k| at(k, "level")).collect();
    assert_eq!(
        levels,
        ["one", "one", "one", "one", "two", "three", "worse"]
    );
    assert!((at(5, "time_to_double").as_f64().unwrap() / 60.0 - 10.0).abs() < 0.5);
    let keys: Vec<&str> = (up[5]["margins"].as_array().unwrap().iter())
        .map(|r| r["derivative"].as_str().unwrap())
        .collect();
    let within = |key: &&&str| {
        margin(&down[5], key).is_some() || margin(&up[5], key).is_some_and(|(s, _)| s <= 2.0)
    };
    assert_eq!((keys.iter().filter(within).count(), keys.len()), (36, 40));
    let nearest = |key: &&&str| {
        [&down[5], &up[5]].map(|c| margin(c, key).map_or(f64::MAX, |(s, _)| (s - 1.0).abs()))
    };
    let least = |key: &&&str| nearest(key).into_iter().fold(f64::MAX, f64::min);
    let strongest = keys
        .iter()
        .min_by(|a, b| least(a).total_cmp(&least(b)))
        .unwrap();
    assert_eq!(*strongest, "Cl_v");
    let per_percent = growth[5] / least(&strongest) / 100.0;
    assert!((per_percent - 0.0026).abs() < 5e-5, "{per_percent}");
    let per_degree = [5, 6].map(|k| (growth[k] - growth[k - 1]) / 10.0);
    assert!((per_degree[0] - 0.008).abs() < 5e-4 && (per_degree[1] - 0.005).abs() < 5e-4);
}

#[test]
fn the_recipes_numbers() {
    let doc = volar_testdata::doc_text("docs/cli-recipes.md");
    let text = "On this airplane the phugoid turns unstable once `Cm_q`, the pitch damping, is\n\
                down to 0.698 of its value, and the spiral, unstable as it is, turns stable\n\
                with `Cl_r` or `Cn_v` at 0.714 of theirs (with `1,3`, with `Cl_v` or `Cn_r` at\n\
                1.4 times).";
    assert!(doc.contains(text));
    // T3834; `a_mode_crosses_at_each_mass_margin` has the numbers.
    let text = "The last four rows are the mass and the inertias `Ixx`, `Iyy` and `Izz` in the\n\
                same way: with `1,3` plane's phugoid turns unstable at 1.6 times its mass or its\n\
                `Iyy`, and that of bd in its turn at 50 degrees of bank (`--case 6`) with 4 percent\n\
                more mass.";
    assert!(doc.contains(text));
    let up = margin_rows(&inputs("plane", 1)[0], &margin_scales((1.0, 3.0))).unwrap();
    for name in ["Cl_v", "Cn_r"] {
        let row = up.iter().find(|r| r.derivative == name).unwrap();
        let m = row.margin.as_ref().unwrap();
        assert!((m.scale - 1.4).abs() < 0.005 && !m.destabilizing, "{name}");
        assert_eq!(m.mode, Some(ModeName::Spiral), "{name}");
    }
    let rows = margin_rows(&inputs("plane", 1)[0], &margin_scales((1.0, 0.0))).unwrap();
    for (name, scale, destabilizing) in [
        ("Cm_q", 0.698, true),
        ("Cl_r", 0.714, false),
        ("Cn_v", 0.714, false),
    ] {
        let row = rows.iter().find(|r| r.derivative == name).unwrap();
        let m = row.margin.as_ref().unwrap();
        assert!((m.scale - scale).abs() < 5e-4, "{name}: {}", m.scale);
        assert_eq!(m.destabilizing, destabilizing, "{name}");
        let of = if destabilizing {
            ModeName::Phugoid
        } else {
            ModeName::Spiral
        };
        assert_eq!(m.mode, Some(of), "{name}");
        // The phugoid's 0.52 rad/s, and the spiral's real root.
        assert_eq!(m.frequency > 0.5, destabilizing, "{name}");
    }
}

#[test]
fn refusals() {
    for (more, why) in [
        (&["--margins=1,3"][..], "required arguments"),
        (
            &["--margins=1,3", "--table", "--approximate"],
            "'--approximate'",
        ),
        (
            &["--margins=1,3", "--json", "--rate-terms"],
            "'--rate-terms'",
        ),
        (
            &["--table", "--margins=1"],
            "expected FROM,TO, two different scales such as 1,3, not `1`",
        ),
        (&["--table", "--margins=2,2"], "not `2,2`"),
        (&["--table", "--margins=1,x"], "not `1,x`"),
        (&["--table", "--margins=1,inf"], "not `1,inf`"),
        (&["--table", "--margins=NaN,1"], "not `NaN,1`"),
        (&["--table", "--margins=1,2,3"], "not `1,2,3`"),
        (&["--table", "--margins="], "expected FROM,TO"),
    ] {
        let out = volar(&[&["modes", "plane.avl"], more].concat());
        assert_eq!(out.status.code(), Some(2), "{more:?}");
        assert!(out.stdout.is_empty());
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains(why), "{more:?}: {err}");
    }
}
