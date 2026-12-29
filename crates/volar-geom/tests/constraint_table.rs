//! T332: CONLST's variable/constraint table for every run case AVL showed
//! in the reference sessions. Each sample's `avl.log`
//! (`reference/outputs/<case>/avl.log`) prints the table under
//! " Operation of run case N/M:" every time the OPER menu comes up; the
//! first table of each run case (before anything is executed) must equal
//! `constraint_table` built from the sample's `.run` file byte for byte:
//! the variables' keys, the constraint names (controls driven by a moment
//! or another control), the values in G12.4 and the `**` of a constraint
//! two variables share.

use volar_geom::input::{NoConstraint, constraint_table, variable_table};
use volar_io::case::{RunFile, load};
use volar_testdata::{outputs_dir, runs_dir};

/// (samples, run-case tables compared, tables with a value not zero,
/// tables with a shared constraint).
const COUNTS: (usize, usize, usize, usize) = (55, 89, 48, 0);

/// The first table AVL printed for each run case: (case from 1, bytes).
/// A logged session as AVL wrote it: a Windows checkout turns its line
/// ends into CR LF, which AVL never printed.
fn lf(bytes: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        if !(b == b'\r' && bytes.get(i + 1) == Some(&b'\n')) {
            out.push(b);
        }
    }
    out
}

fn logged_tables(log: &[u8]) -> Vec<(usize, Vec<u8>)> {
    let lines: Vec<&[u8]> = log.split(|&b| b == b'\n').collect();
    let mut out: Vec<(usize, Vec<u8>)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let Some(rest) = l.strip_prefix(b" Operation of run case ") else {
            continue;
        };
        let n: usize = std::str::from_utf8(rest)
            .unwrap()
            .split('/')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        if out.iter().any(|(k, _)| *k == n) {
            continue;
        }
        let start = (i..lines.len())
            .find(|&j| lines[j].starts_with(b"  variable          constraint"))
            .unwrap();
        let rule = b"  ------------      ------------------------";
        let end = (start + 2..lines.len())
            .find(|&j| lines[j] == rule)
            .unwrap();
        let mut table = Vec::new();
        for l in &lines[start..=end] {
            table.extend_from_slice(l);
            table.push(b'\n');
        }
        out.push((n, table));
    }
    out
}

#[test]
fn every_logged_run_case_table_is_avls() {
    let (mut samples, mut tables, mut valued, mut shared) = (0, 0, 0, 0);
    let mut names: Vec<_> = std::fs::read_dir(outputs_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("avl.log").is_file())
        .collect();
    names.sort();
    for dir in names {
        let name = dir.file_name().unwrap().to_str().unwrap().to_string();
        let log = lf(std::fs::read(dir.join("avl.log")).unwrap());
        let logged = logged_tables(&log);
        assert!(!logged.is_empty(), "{name}: no table in the log");
        let case = load(&runs_dir().join(format!("{name}.avl")))
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        for (n, want) in &logged {
            let got = match &case.run {
                RunFile::Read { tables: t, .. } => {
                    constraint_table(&case.avl, &t.icon[n - 1], &t.conval[n - 1])
                        .unwrap_or_else(|e| panic!("{name} {n}: {e:?}"))
                }
                _ => {
                    assert_eq!(*n, 1, "{name}");
                    variable_table(&case.avl)
                }
            };
            assert_eq!(
                String::from_utf8_lossy(&got),
                String::from_utf8_lossy(want),
                "{name} run case {n}"
            );
            assert_eq!(&got, want, "{name} run case {n}: bytes");
            let text = String::from_utf8_lossy(want);
            valued += usize::from(
                text.lines()
                    .any(|l| l.contains("->") && !l.contains("=   0.000")),
            );
            shared += usize::from(text.contains("**"));
            tables += 1;
        }
        samples += 1;
    }
    assert_eq!((samples, tables, valued, shared), COUNTS);
}

/// No sample shares a constraint, so the `**` mark and the refusals are
/// checked by hand: alpha and a control both driven by CL, values in G12.4
/// (small and large numbers switch to the E form).
#[test]
fn shared_constraints_are_marked_and_unknown_ones_refused() {
    let src = "Two controls\n0.0\n0 0 0.0\n1 1 1\n0 0 0\n\
               SURFACE\nW\n2 1.0 2 1.0\n\
               SECTION\n0 0 0 1 0\nCONTROL\nflap 1.0 0.7 0 0 0 1\n\
               SECTION\n0 1 0 1 0\nCONTROL\nflap 1.0 0.7 0 0 0 1\n\
               CONTROL\nelevator 1.0 0.7 0 0 0 1\n";
    let file = volar_io::avl::parse_avl(src).unwrap();
    // alpha -> CL, beta, rates on themselves, flap -> CL, elevator -> Cm.
    let icon = [6, 2, 3, 4, 5, 6, 9];
    let mut conval = vec![0.0; 12];
    conval[5] = 0.5;
    conval[1] = -2.5e-5;
    conval[8] = 1234567.0;
    let got = String::from_utf8(constraint_table(&file, &icon, &conval).unwrap()).unwrap();
    let want = "  variable          constraint              \n\
                \x20 ------------      ------------------------\n\
                \x20 A lpha        ->  CL          =  0.5000     **  \n\
                \x20 B eta         ->  beta        = -0.2500E-04     \n\
                \x20 R oll  rate   ->  pb/2V       =   0.000         \n\
                \x20 P itch rate   ->  qc/2V       =   0.000         \n\
                \x20 Y aw   rate   ->  rb/2V       =   0.000         \n\
                \x20 D1  flap      ->  CL          =  0.5000     **  \n\
                \x20 D2  elevator  ->  Cm pitchmom =  0.1235E+07     \n\
                \x20 ------------      ------------------------\n";
    assert_eq!(got, want);
    // ICON 0 (never set) has twelve NUL bytes and 0, as AVL printed in
    // tests/data/names-in-names/wing.log.
    let mut bad = icon;
    bad[2] = 0;
    let got = String::from_utf8(constraint_table(&file, &bad, &conval).unwrap()).unwrap();
    let held = "R oll  rate   ->  pb/2V       =   0.000";
    let blank = "R oll  rate   ->  \0\0\0\0\0\0\0\0\0\0\0\0=   0.000";
    assert_eq!(got, want.replace(held, blank));
    assert_ne!(got, want);
    // Two of them share it, for AVL's `**`.
    bad[3] = 0;
    let got = String::from_utf8(constraint_table(&file, &bad, &conval).unwrap()).unwrap();
    for key in ["R oll  rate ", "P itch rate "] {
        let line = format!("  {key}  ->  \0\0\0\0\0\0\0\0\0\0\0\0=   0.000     **  \n");
        assert!(got.contains(&line), "{got}");
    }
    bad = icon;
    // Past the last control is refused.
    bad[2] = 13;
    assert_eq!(
        constraint_table(&file, &bad, &conval),
        Err(NoConstraint {
            variable: 3,
            icon: 13
        })
    );
}
