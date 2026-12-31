//! T1256: `sweep::read_sweep_file_csv` reads `sweep_file_csv`'s text back:
//! on tests/data/sweepfile's sweep, a sub sweep with failed states (Mach 1)
//! and a testdes design sweep, every number bit for bit and every failed
//! row's error text, so writing the table again gives the text byte for
//! byte; a ragged row, an unknown header, a number that does not read
//! and a failed row with values are refused with their line.

mod common;

use common::load_case;
use std::path::Path;
use volar_aero::exec::{AxisOptions, CaseValues, operating_point};
use volar_aero::sweep::{
    SweepCsvError, SweepFileTable, read_sweep_file_csv, run_sweep_file, sweep_file_csv,
};
use volar_io::sweep::parse_sweep;

fn base_of(name: &str) -> (volar_io::case::Case, volar_geom::mesh::Mesh, CaseValues) {
    let (case, mesh) = load_case(name);
    let n = case.avl.control_names().len();
    let p = operating_point(&case.run, &case.avl.header, n, 0, AxisOptions::default()).unwrap();
    let dtr = std::f64::consts::PI / 180.0;
    let v = CaseValues {
        alpha: p.alpha / dtr,
        beta: p.beta / dtr,
        pb2v: 0.0,
        qc2v: 0.0,
        rb2v: 0.0,
        controls: p.delcon.clone(),
        mach: p.mach,
        xyz_ref: p.xyz_ref,
        cdo: p.cdref,
    };
    (case, mesh, v)
}

/// The table written as `sweep_file_csv` writes it.
fn write(t: &SweepFileTable) -> String {
    use volar_io::text::csv_number;
    let mut head: Vec<String> = t.parameters.clone();
    head.extend(t.outputs.iter().cloned());
    head.push("error".into());
    let mut s = head.join(",") + "\n";
    for r in &t.rows {
        let mut cells: Vec<String> = r.values.iter().map(|&x| csv_number(x)).collect();
        match &r.result {
            Ok(v) => {
                cells.extend(v.iter().map(|&x| csv_number(x)));
                cells.push(String::new());
            }
            Err(e) => {
                cells.extend(t.outputs.iter().map(|_| String::new()));
                cells.push(e.clone());
            }
        }
        s += &(cells.join(",") + "\n");
    }
    s
}

/// Reads `text`, checks the numbers against the text's cells bit for bit,
/// and that writing gives the text back.
fn round_trip(text: &str) -> SweepFileTable {
    let t = read_sweep_file_csv(text).unwrap();
    for (r, line) in t.rows.iter().zip(text.lines().skip(1)) {
        let cells: Vec<&str> = line.split(',').collect();
        for (k, v) in r.values.iter().enumerate() {
            assert_eq!(v.to_bits(), cells[k].parse::<f64>().unwrap().to_bits());
        }
        if let Ok(o) = &r.result {
            for (k, v) in o.iter().enumerate() {
                let c = cells[t.parameters.len() + k].parse::<f64>().unwrap();
                assert_eq!(v.to_bits(), c.to_bits());
            }
        }
    }
    assert_eq!(write(&t), text);
    assert_eq!(t.rows.len(), text.lines().count() - 1);
    t
}

#[test]
fn the_sweepfile_sweep_reads_back() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/sweepfile/sweep.toml");
    let text = run_sweep_file(&path, AxisOptions::default(), Some(false)).unwrap();
    let t = round_trip(&text);
    assert_eq!(t.parameters, ["alpha", "rudder"]);
    assert_eq!(t.outputs, ["CL", "Cn", "CYb"]);
    assert_eq!(t.rows.len(), 6);
    assert!(t.rows.iter().all(|r| r.result.is_ok()));
    assert_eq!(t.rows[5].values, [4.0, 3.0]);
    // T3562: a Cn that is zero but for the round-off has an exponent; the
    // digits that VOLAR wrote before read as the same numbers.
    let tiny = |c: &&str| c.contains('e') && c.parse::<f64>().is_ok();
    let cells: Vec<&str> = text.split([',', '\n']).filter(tiny).collect();
    assert_eq!(cells.len(), 3, "{cells:?}");
    let mut before = text.clone();
    for c in cells {
        let digits = c.parse::<f64>().unwrap().to_string();
        assert!(
            digits
                .trim_start_matches('-')
                .starts_with("0.000000000000000")
        );
        before = before.replace(c, &digits);
    }
    assert_ne!(before, text);
    assert_eq!(read_sweep_file_csv(&before).unwrap(), t);
}

#[test]
fn failed_rows_keep_their_error_text() {
    let (case, mesh, base) = base_of("sub");
    let controls = case.avl.control_names();
    let elevator = controls[controls.len() - 1];
    let f = parse_sweep(&format!(
        "[sweep]\nmodel='sub.avl'\n[[parameter]]\npath='alpha'\nvalues=[-2, 3]\n\
         [[parameter]]\npath='{elevator}'\nvalues=[-4, 0, 4]\n\
         [[parameter]]\npath='Mach'\nvalues=[0, 1]\n\
         [output]\ncolumns=['Cm', 'CLa', 'CL']\n"
    ))
    .unwrap();
    let text = sweep_file_csv(
        &f,
        &case.avl,
        &mesh,
        &base,
        &[],
        AxisOptions::default(),
        false,
    )
    .unwrap();
    let t = round_trip(&text);
    assert_eq!(t.parameters, ["alpha", elevator, "Mach"]);
    assert_eq!(t.outputs, ["Cm", "CLa", "CL"]);
    let failed: Vec<&String> = t
        .rows
        .iter()
        .filter_map(|r| r.result.as_ref().err())
        .collect();
    assert_eq!(failed.len(), 6);
    for (r, line) in t.rows.iter().zip(text.lines().skip(1)) {
        if let Err(e) = &r.result {
            assert!(line.ends_with(&format!(",,,,{e}")));
            assert_eq!(r.values[2], 1.0);
        }
    }
}

#[test]
fn a_design_sweep_reads_back() {
    let (case, mesh, base) = base_of("testdes");
    let designs = case.avl.design_names();
    let f = parse_sweep(&format!(
        "[sweep]\nmodel='testdes.avl'\nsampling='zip'\n\
         [[parameter]]\npath='{}'\nvalues=[0, 2, 0, 2]\n\
         [[parameter]]\npath='alpha'\nvalues=[1, 1, 3, 3]\n",
        designs[0]
    ))
    .unwrap();
    let bd = vec![0.0; designs.len()];
    let text = sweep_file_csv(
        &f,
        &case.avl,
        &mesh,
        &base,
        &bd,
        AxisOptions::default(),
        true,
    )
    .unwrap();
    let t = round_trip(&text);
    assert_eq!(t.parameters, [designs[0], "alpha"]);
    assert_eq!(t.outputs, volar_aero::sweep::OUTPUTS);
    assert_eq!(t.rows.len(), 4);
}

#[test]
fn an_error_text_with_commas_is_kept() {
    let t = round_trip("alpha,CL,error\n1,0.5,\n2,,no, it failed\n");
    assert_eq!(t.rows[1].result, Err("no, it failed".to_string()));
}

#[test]
fn bad_texts_are_refused_with_their_line() {
    let err = |text: &str| read_sweep_file_csv(text).unwrap_err();
    let e = |line: usize, message: &str| SweepCsvError {
        line,
        message: message.to_string(),
    };
    assert_eq!(err(""), e(1, "no header line"));
    assert_eq!(
        err("alpha,CL\n1,2\n"),
        e(1, "the header's last column is not 'error'")
    );
    assert_eq!(
        err("alpha,beta,error\n"),
        e(1, "no output column before 'error'")
    );
    assert_eq!(
        err("alpha,CL,Bogus,error\n"),
        e(1, "no output column before 'error'")
    );
    assert_eq!(err("CL,error\n"), e(1, "no output column before 'error'"));
    assert_eq!(
        err("alpha,CL,error\n1,2,\n3\n"),
        e(3, "1 fields, expected 3")
    );
    // A solved row with a field too many reads as an error text with
    // output values beside it.
    assert_eq!(
        err("alpha,CL,error\n1,2,,\n"),
        e(2, "a failed row with output values")
    );
    assert_eq!(err("alpha,CL,error\nx,2,\n"), e(2, "not a number: 'x'"));
    assert_eq!(
        err("alpha,CL,error\n1,2,failed\n"),
        e(2, "a failed row with output values")
    );
    assert_eq!(
        err("alpha,CL,error\n1\n").to_string(),
        "line 2: 1 fields, expected 3"
    );
}

/// T3579: numbers from 1e16 on have an exponent, and these, the infinities and
/// `NaN` read back; a file with all the digits, as older ones have them, too.
#[test]
fn very_large_numbers_read_back() {
    let text = "alpha,e,CL,error\n0,1e300,-1.5e16,\n1,inf,NaN,\n2,-inf,9999999999999998,\n";
    let t = round_trip(&text.replace("NaN", "0"));
    assert_eq!(t.rows[0].result, Ok(vec![1e300, -1.5e16]));
    let t = read_sweep_file_csv(text).unwrap();
    assert_eq!(write(&t), text);
    let nan = t.rows[1].result.as_ref().unwrap();
    assert!(nan[0] == f64::INFINITY && nan[1].is_nan());
    let old = text
        .replace("1e300", &format!("{}", 1e300))
        .replace("-1.5e16", "-15000000000000000");
    assert!(old.len() > 300);
    assert_eq!(write(&read_sweep_file_csv(&old).unwrap()), text);
}
