//! T377: root-locus tables over one run-case parameter: a one-point sweep
//! at the run case's own value is `eigenvalues` bit for bit, every row
//! holds that row's eigenvalues, modes are followed without swaps, a
//! refused row stops the sweep, the locus over a damper's gain (T3174) holds
//! the closed loop's eigenvalues, and plane's velocity sweep is pinned in
//! `tests/data/locus/plane-velocity.txt` (`VOLAR_UPDATE_SNAPSHOTS=1` writes
//! it again).

use volar_dyn::eigen::{Eigenvalue, eigenvalues};
use volar_dyn::locus::{LocusError, LocusRow, gain_locus, locus_table, root_locus};
use volar_dyn::response::{closed_loop, log_frequencies, loop_margins};
use volar_dyn::sysmat::{Missing, NSYS, SysInputs, ip, sysmat};
use volar_testdata::{GLIBC_MATH, SYS_CASES, SysState, sys_dump, workspace_root};

fn inputs_of(st: &SysState) -> SysInputs {
    let half = |v: &[f64; 6], m: usize| [v[3 * m], v[3 * m + 1], v[3 * m + 2]];
    SysInputs {
        parval: st.parval.clone().try_into().unwrap(),
        unitl: st.refs[0],
        sref: st.refs[1],
        cref: st.refs[2],
        bref: st.refs[3],
        amass: st.amass,
        ainer: st.ainer,
        vinf: st.vinf,
        wrot: st.wrot,
        cftot: half(&st.ftot, 0),
        cmtot: half(&st.ftot, 1),
        cftot_u: st.ftot_u.map(|r| half(&r, 0)),
        cmtot_u: st.ftot_u.map(|r| half(&r, 1)),
        cftot_d: st.ftot_d.iter().map(|r| half(r, 0)).collect(),
        cmtot_d: st.ftot_d.iter().map(|r| half(r, 1)).collect(),
    }
}

fn own(inp: &SysInputs, index: usize, value: f64) -> Vec<Eigenvalue> {
    let mut p = inp.clone();
    p.parval[index] = value;
    eigenvalues(&sysmat(&p).unwrap().a, p.parval[ip::VEE], p.bref, p.unitl).unwrap()
}

/// `v` in the order of a locus' first row (T3325): by real part, a pair's
/// positive imaginary part first, whatever order the eigensolver has them in.
fn listed(mut v: Vec<Eigenvalue>) -> Vec<Eigenvalue> {
    v.sort_by(|a, b| (a.re, -a.im).partial_cmp(&(b.re, -b.im)).unwrap());
    v
}

fn sorted(mut v: Vec<Eigenvalue>) -> Vec<(u64, u64)> {
    let mut k: Vec<(u64, u64)> = v
        .drain(..)
        .map(|e| (e.re.to_bits(), e.im.to_bits()))
        .collect();
    k.sort_unstable();
    k
}

#[test]
fn one_point_sweeps_equal_eigenvalues_bit_for_bit() {
    let mut systems = 0;
    for name in SYS_CASES {
        for s in sys_dump(name).unwrap() {
            let inp = inputs_of(&s.state);
            for index in [ip::VEE, ip::RHO, ip::MASS, ip::IXX] {
                let v = inp.parval[index];
                let rows = root_locus(&inp, index, &[v]).unwrap();
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].value.to_bits(), v.to_bits());
                let want = listed(own(&inp, index, v));
                let got: Vec<Eigenvalue> = rows[0].eigenvalues.iter().map(|e| e.unwrap()).collect();
                assert_eq!(got, want, "{name} run {} index {index}", s.run);
            }
            systems += 1;
        }
    }
    assert_eq!(systems, 39);
}

#[test]
fn rows_follow_the_sweep_and_hold_their_eigenvalues() {
    for name in SYS_CASES {
        for s in sys_dump(name).unwrap() {
            let inp = inputs_of(&s.state);
            let v0 = inp.parval[ip::VEE];
            // Up and back down, as a sweep may be given in any order.
            let values: Vec<f64> = [1.0, 1.1, 1.25, 1.5, 1.2, 0.9, 0.8]
                .iter()
                .map(|f| f * v0)
                .collect();
            let rows = root_locus(&inp, ip::VEE, &values).unwrap();
            assert_eq!(rows.len(), values.len());
            let width = rows[0].eigenvalues.len();
            for (r, &v) in rows.iter().zip(&values) {
                assert_eq!(r.value, v);
                assert_eq!(
                    r.eigenvalues.len(),
                    width,
                    "{name}: every row as wide as the table"
                );
                let got: Vec<Eigenvalue> = r.eigenvalues.iter().flatten().copied().collect();
                assert_eq!(
                    sorted(got),
                    sorted(own(&inp, ip::VEE, v)),
                    "{name} run {} at {v}",
                    s.run
                );
            }
        }
    }
}

#[test]
fn plane_modes_are_followed_without_swaps() {
    let inp = inputs_of(&sys_dump("plane").unwrap()[0].state);
    let v0 = inp.parval[ip::VEE];
    let values: Vec<f64> = (0..=40)
        .map(|k| v0 * (0.8 + 0.0125 * f64::from(k)))
        .collect();
    let rows = root_locus(&inp, ip::VEE, &values).unwrap();
    assert!(
        rows.iter()
            .all(|r| r.eigenvalues.iter().all(Option::is_some)),
        "plane keeps its 8 modes"
    );
    for w in rows.windows(2) {
        let (a, b) = (&w[0].eigenvalues, &w[1].eigenvalues);
        for (c, (x, y)) in a.iter().zip(b).enumerate() {
            let (x, y) = (x.unwrap(), y.unwrap());
            let step = (x.re - y.re).hypot(x.im - y.im);
            // The column's own step is smaller than the distance from its
            // old value to any other mode's new value.
            for (d, z) in b.iter().enumerate().filter(|&(d, _)| d != c) {
                let z = z.unwrap();
                assert!(
                    step < (x.re - z.re).hypot(x.im - z.im),
                    "column {c} swapped with {d} at {}",
                    w[1].value
                );
            }
        }
    }
}

#[test]
fn a_refused_row_stops_the_sweep() {
    let inp = inputs_of(&sys_dump("plane").unwrap()[0].state);
    let m = inp.parval[ip::MASS];
    let e = root_locus(&inp, ip::MASS, &[m, 0.5 * m, 0.0, m]).unwrap_err();
    assert_eq!(e, LocusError::Refused(0.0, vec![Missing::Mass]));
    assert_eq!(
        e.to_string(),
        "SYSMAT refused the row at 0: the mass must be above 0"
    );
    assert!(root_locus(&inp, ip::MASS, &[]).unwrap().is_empty());
}

#[test]
fn plane_velocity_table_snapshot() {
    let inp = inputs_of(&sys_dump("plane").unwrap()[0].state);
    let v0 = inp.parval[ip::VEE];
    let values: Vec<f64> = (0..=8).map(|k| v0 * (0.8 + 0.05 * f64::from(k))).collect();
    let text = locus_table("velocity", &root_locus(&inp, ip::VEE, &values).unwrap());
    assert_eq!(text.lines().count(), 2 + values.len());
    let path = workspace_root().join("tests/data/locus/plane-velocity.txt");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    if GLIBC_MATH {
        assert_eq!(text, want);
    } else {
        // Off glibc SYSMAT's cosines round differently: compare the numbers.
        for (g, w) in text.lines().zip(want.lines()).skip(2) {
            for (a, b) in g.split_whitespace().zip(w.split_whitespace()) {
                let (a, b): (f64, f64) = (a.parse().unwrap(), b.parse().unwrap());
                assert!((a - b).abs() <= 1e-6 * b.abs().max(1e-6), "{a} vs {b}");
            }
        }
    }
}

/// T3174: on every sample, control and state the rows over a gain hold the
/// closed loop's eigenvalues bit for bit, the one at zero the system's own;
/// at a gain margin a row has a pair on the imaginary axis at its frequency.
#[test]
fn gain_locus_holds_the_closed_loop() {
    let mut crossings = 0;
    for name in SYS_CASES {
        let s = &sys_dump(name).unwrap()[0];
        let inp = inputs_of(&s.state);
        let system = sysmat(&inp).unwrap();
        let found = |a: &[[f64; NSYS]; NSYS]| {
            eigenvalues(a, inp.parval[ip::VEE], inp.bref, inp.unitl).unwrap()
        };
        for control in 0..system.b[0].len() {
            for state in 0..8 {
                let at = (state, control);
                let list = log_frequencies(0.01, 100.0, 41);
                let margins = loop_margins(&system.a, &system.b, at, 1.0, &list);
                let mut gains = vec![0.0, -0.7, 3.0];
                gains.extend(margins.gain.iter().map(|m| m.factor));
                let rows = gain_locus(&system, &inp, at, &gains).unwrap();
                assert_eq!(rows.len(), gains.len());
                let width = rows[0].eigenvalues.len();
                for (row, gain) in rows.iter().zip(&gains) {
                    assert_eq!((row.value, row.eigenvalues.len()), (*gain, width));
                    let own: Vec<Eigenvalue> = row.eigenvalues.iter().flatten().copied().collect();
                    let closed = closed_loop(&system.a, &system.b, at, *gain);
                    assert_eq!(sorted(own), sorted(found(&closed)), "{name} {at:?} {gain}");
                }
                let first: Vec<Eigenvalue> =
                    rows[0].eigenvalues.iter().flatten().copied().collect();
                assert_eq!(first, listed(found(&system.a)), "{name} {at:?}");
                for (row, m) in rows[3..].iter().zip(&margins.gain) {
                    let near = row.eigenvalues.iter().flatten();
                    let near = near.map(|e| e.re.hypot(e.im - m.w));
                    let near = near.fold(f64::INFINITY, f64::min);
                    let size = m.w.max(1.0) * m.factor.max(1.0);
                    assert!(near <= 1e-6 * size, "{name} {at:?} {m:?}: {near:e}");
                    crossings += 1;
                }
            }
        }
    }
    assert!(crossings > 20, "{crossings}");
}

/// T3327: over few, wide steps the modes stay in the columns that a fine
/// sweep follows them to, bit for bit at the same speeds, from half to one
/// and a half times each system's own. Three rows are too few where the modes
/// move further than they are apart: b737's short period and Dutch roll, and
/// the third oscillation of bd2 and bdc that ends in two real roots.
#[test]
fn wide_steps_keep_the_modes_of_a_fine_sweep() {
    let mut swapped = Vec::new();
    let mut rows_seen = 0;
    for name in SYS_CASES {
        for s in sys_dump(name).unwrap() {
            let inp = inputs_of(&s.state);
            let v0 = inp.parval[ip::VEE];
            let values: Vec<f64> = (0..=64).map(|k| v0 * (0.5 + f64::from(k) / 64.0)).collect();
            let fine = root_locus(&inp, ip::VEE, &values).unwrap();
            for step in [32, 16, 8] {
                let few: Vec<f64> = values.iter().step_by(step).copied().collect();
                let rows = root_locus(&inp, ip::VEE, &few).unwrap();
                let same = |(a, b): (&LocusRow, &LocusRow)| {
                    a.eigenvalues == b.eigenvalues && a.names == b.names
                };
                if !rows.iter().zip(fine.iter().step_by(step)).all(same) {
                    swapped.push((name, s.run, few.len()));
                }
                rows_seen += rows.len();
            }
        }
    }
    assert_eq!(rows_seen, 39 * (3 + 5 + 9));
    assert_eq!(swapped, [("b737", 1, 3), ("bd2", 6, 3), ("bdc", 6, 3)]);
    // An oscillation stays whole over the widest step, as `volar locus` with
    // three rows did not show it on bd (T3327).
    let inp = inputs_of(&sys_dump("bd").unwrap()[0].state);
    let v0 = inp.parval[ip::VEE];
    let rows = root_locus(&inp, ip::VEE, &[0.5 * v0, v0, 1.5 * v0]).unwrap();
    for r in &rows {
        let im: Vec<f64> = r.eigenvalues.iter().map(|e| e.unwrap().im).collect();
        assert_eq!([im[0], im[5]], [0.0, 0.0]);
        assert!(
            [1, 3, 6]
                .iter()
                .all(|&k| im[k] > 0.0 && im[k] == -im[k + 1])
        );
    }
}
