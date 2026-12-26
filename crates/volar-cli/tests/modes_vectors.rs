//! T857: `volar modes --json` gives each case's modes with their unit-norm
//! eigenvectors, named by AVL's state names.
//!
//! - plane (8 modes), b737 and supra (five cases): every mode's eigenvalue
//!   and eigenvector component equals `volar_dyn::eigen::eigenmodes` of the
//!   system `volar_cli::dynamics::session_systems` builds, to the last bit,
//!   in the eigenvalues' order (by real part, then the positive imaginary
//!   part first).
//! - T742: each mode's name and time scales equal `mode_infos` of those
//!   modes to the last bit (`null` where a mode has none); plane's modes
//!   are roll, short period (2), Dutch roll (2), phugoid (2) and spiral;
//!   each number printed as `volar modes --table` prints it is the table's.
//! - The vectors: twelve components named `u w q the v p r phi x y z psi`,
//!   unit 2-norm, `A v = lambda v`, conjugate pairs with conjugate vectors;
//!   each mode's eigenvalue is its `eigenvalues` entry.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_cli::dynamics::{CaseSystem, Loaded, Outcome, session_systems};
use volar_dyn::eigen::eigenmodes;
use volar_dyn::names::mode_infos;
use volar_dyn::sysmat::NSYS;
use volar_geom::mesh::Mesh;
use volar_io::case::{RunFile, companion_path};
use volar_io::run::names::RunNames;
use volar_io::run::read::{RunTables, read_run_bytes};
use volar_testdata::runs_dir;

const NAMES: [&str; 12] = [
    "u", "w", "q", "the", "v", "p", "r", "phi", "x", "y", "z", "psi",
];

fn sample(name: &str) -> PathBuf {
    runs_dir().join(name)
}

/// The configuration as `volar response` reads it, built here from the
/// library's own readers.
fn loaded(path: &Path) -> Loaded {
    let bytes = std::fs::read(path).unwrap();
    let dir = path.parent().unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, dir).unwrap();
    let run_path = companion_path(path, "run");
    let controls = file.control_name_bytes();
    let mut tables = RunTables::zeroed(controls.len());
    let report = read_run_bytes(
        &std::fs::read(&run_path).unwrap(),
        &RunNames::new(&controls),
        &mut tables,
    );
    assert!(report.error.is_none());
    let mesh = Mesh::from_avl(&file, dir, latin1).unwrap();
    Loaded {
        file,
        mesh,
        run: RunFile::Read { tables, report },
        run_name: run_path.display().to_string(),
        unitl: Loaded::unitl_for(path),
        designs: Vec::new(),
        forces: volar_aero::ForceOptions::default(),
    }
}

fn case_system(path: &Path, case: usize) -> CaseSystem {
    let l = loaded(path);
    let mut out = session_systems(&l, &[case]).unwrap();
    assert_eq!(out.len(), 1);
    match out.remove(0) {
        (c, Outcome::System(cs)) => {
            assert_eq!(c, case);
            *cs
        }
        (_, Outcome::Skipped(lines)) => panic!("{lines:?}"),
    }
}

fn json(path: &Path) -> Value {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .args(["modes", "--json", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("{v}"))
}

#[test]
fn modes_equal_the_library_bit_for_bit() {
    let mut total = 0;
    for (file, n_cases) in [("plane.avl", 1), ("b737.avl", 1), ("supra.avl", 5)] {
        let path = sample(file);
        let v = json(&path);
        let cases = v["cases"].as_array().unwrap();
        assert_eq!(cases.len(), n_cases, "{file}");
        for c in cases {
            let k = usize::try_from(c["case"].as_u64().unwrap()).unwrap();
            let cs = case_system(&path, k);
            let inp = &cs.inputs;
            let mut want = eigenmodes(
                &cs.system.a,
                inp.parval[volar_dyn::sysmat::ip::VEE],
                inp.bref,
                inp.unitl,
            )
            .unwrap();
            want.sort_by(|a, b| {
                a.value
                    .re
                    .total_cmp(&b.value.re)
                    .then(b.value.im.total_cmp(&a.value.im))
            });
            let infos = mode_infos(&want, inp.parval[volar_dyn::sysmat::ip::VEE]);
            let modes = c["modes"].as_array().unwrap();
            for (m, info) in modes.iter().zip(&infos) {
                assert_eq!(
                    m["name"],
                    serde_json::to_value(info.name).unwrap(),
                    "{file} {k}"
                );
                let bits = |v: &Value| v.as_f64().map(f64::to_bits);
                assert_eq!(
                    bits(&m["natural_frequency"]),
                    Some(info.natural_frequency.to_bits())
                );
                assert_eq!(
                    bits(&m["damping_ratio"]),
                    Some(info.damping_ratio.to_bits())
                );
                for (key, v) in [
                    ("period", info.period),
                    ("time_to_half", info.time_to_half),
                    ("time_to_double", info.time_to_double),
                ] {
                    assert_eq!(bits(&m[key]), v.map(f64::to_bits), "{file} {k} {key}");
                    assert_eq!(m[key].is_null(), v.is_none(), "{file} {k} {key}");
                }
            }
            if file == "plane.avl" {
                let names: Vec<&str> = modes.iter().map(|m| m["name"].as_str().unwrap()).collect();
                assert_eq!(
                    names,
                    [
                        "roll",
                        "short_period",
                        "short_period",
                        "dutch_roll",
                        "dutch_roll",
                        "phugoid",
                        "phugoid",
                        "spiral"
                    ]
                );
            }
            // The table prints the same numbers (`{:.4e}`, damping `{:.4}`).
            let table = Command::cargo_bin("volar")
                .unwrap()
                .args([
                    "modes",
                    path.to_str().unwrap(),
                    "--table",
                    "--case",
                    &k.to_string(),
                ])
                .output()
                .unwrap();
            let table = String::from_utf8(table.stdout).unwrap();
            let rows: Vec<&str> = table.lines().skip(2).collect();
            assert_eq!(rows.len(), modes.len(), "{file} {k}");
            for (row, m) in rows.iter().zip(modes) {
                let e = |key: &str| {
                    m[key]
                        .as_f64()
                        .map_or_else(|| "-".to_string(), |x| format!("{x:.4e}"))
                };
                let want_cells = [
                    e("re"),
                    e("im"),
                    e("natural_frequency"),
                    format!("{:.4}", f(&m["damping_ratio"])),
                    e("period"),
                    e("time_to_half"),
                    e("time_to_double"),
                ];
                let cells: Vec<&str> = row.split_whitespace().collect();
                let n = cells.len();
                assert_eq!(
                    cells[n - 7..],
                    want_cells.each_ref().map(String::as_str),
                    "{file} {k}: {row}"
                );
            }
            let values = c["eigenvalues"].as_array().unwrap();
            assert_eq!(modes.len(), want.len(), "{file} {k}");
            assert_eq!(modes.len(), values.len(), "{file} {k}");
            if file == "plane.avl" {
                assert_eq!(modes.len(), 8);
            }
            let a = &cs.system.a;
            let anorm = a.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
            for (i, (m, w)) in modes.iter().zip(&want).enumerate() {
                let at = format!("{file} case {k} mode {}", i + 1);
                assert_eq!(f(&m["re"]).to_bits(), w.value.re.to_bits(), "{at}");
                assert_eq!(f(&m["im"]).to_bits(), w.value.im.to_bits(), "{at}");
                // The same eigenvalue as the eigenvalue list (another
                // faer routine) to round-off.
                let (er, ei) = (f(&values[i]["re"]), f(&values[i]["im"]));
                let size = w.value.re.hypot(w.value.im);
                assert!(
                    (er - w.value.re).hypot(ei - w.value.im) <= 1e-12 * size,
                    "{at}"
                );
                let vector = m["vector"].as_array().unwrap();
                assert_eq!(vector.len(), NSYS, "{at}");
                let mut x = [(0.0, 0.0); NSYS];
                for (j, comp) in vector.iter().enumerate() {
                    assert_eq!(comp["state"], NAMES[j], "{at}");
                    let (re, im) = (f(&comp["re"]), f(&comp["im"]));
                    assert_eq!(re.to_bits(), w.vector[j].re.to_bits(), "{at} {}", NAMES[j]);
                    assert_eq!(im.to_bits(), w.vector[j].im.to_bits(), "{at} {}", NAMES[j]);
                    x[j] = (re, im);
                }
                let norm: f64 = x.iter().map(|(r, i)| r * r + i * i).sum::<f64>().sqrt();
                assert!((norm - 1.0).abs() <= 1e-14, "{at}: {norm}");
                // A x = lambda x.
                let (lr, li) = (w.value.re, w.value.im);
                for (row, ar) in a.iter().enumerate() {
                    let (mut sr, mut si) = (0.0, 0.0);
                    for (aij, (xr, xi)) in ar.iter().zip(&x) {
                        sr += aij * xr;
                        si += aij * xi;
                    }
                    let (er, ei) = (lr * x[row].0 - li * x[row].1, lr * x[row].1 + li * x[row].0);
                    assert!(
                        (sr - er).hypot(si - ei) <= 1e-10 * (anorm + size),
                        "{at} row {row}"
                    );
                }
                total += 1;
            }
            // Conjugate pairs: neighbours with opposite imaginary parts
            // have conjugate vectors.
            for p in modes.windows(2) {
                if f(&p[0]["im"]) > 0.0 && f(&p[1]["im"]) == -f(&p[0]["im"]) {
                    for (c0, c1) in p[0]["vector"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .zip(p[1]["vector"].as_array().unwrap())
                    {
                        assert_eq!(f(&c0["re"]), f(&c1["re"]), "{file} {k}");
                        assert_eq!(f(&c0["im"]), -f(&c1["im"]), "{file} {k}");
                    }
                }
            }
        }
    }
    assert!(total >= 8 + 8 + 5 * 8, "{total}");
}
