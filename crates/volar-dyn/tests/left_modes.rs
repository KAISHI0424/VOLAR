//! T866: left eigenvectors and participation factors of SYSMAT's system
//! for every run case of the 9 samples with `sys.txt` dumps:
//! `w^H A = lambda w^H`, `w^H v_j = 0` for the other modes, `w^H v = 1`,
//! and participation factors that add up to 1.

// Index loops kept: they read like the matrix formulas they check.
#![allow(clippy::needless_range_loop)]

use volar_dyn::eigen::{Complex, eigenmodes, left_modes};
use volar_dyn::sysmat::{NSYS, SysInputs, ip, sysmat};
use volar_testdata::{SYS_CASES, SysState, sys_dump};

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

/// `w^H x` for complex vectors.
fn dot_h(w: &[Complex; NSYS], x: &[Complex; NSYS]) -> (f64, f64) {
    w.iter().zip(x).fold((0.0, 0.0), |(r, i), (w, x)| {
        (r + w.re * x.re + w.im * x.im, i + w.re * x.im - w.im * x.re)
    })
}

fn norm(x: &[Complex; NSYS]) -> f64 {
    x.iter()
        .map(|c| c.re * c.re + c.im * c.im)
        .sum::<f64>()
        .sqrt()
}

#[test]
fn left_eigenvectors_of_every_sample_run_case() {
    let (mut seen, mut worst_res, mut worst_orth, mut worst_sum) = (0, 0.0f64, 0.0f64, 0.0f64);
    for name in SYS_CASES {
        for s in sys_dump(name).unwrap() {
            let inp = inputs_of(&s.state);
            let a = sysmat(&inp).unwrap().a;
            let (vee, bref, unitl) = (inp.parval[ip::VEE], inp.bref, inp.unitl);
            let modes = eigenmodes(&a, vee, bref, unitl).unwrap();
            let left = left_modes(&a, &modes).unwrap();
            assert_eq!(left.len(), modes.len());
            let anorm = a.iter().flatten().map(|x| x * x).sum::<f64>().sqrt();
            for (i, (m, l)) in modes.iter().zip(&left).enumerate() {
                let what = format!("{name} run {} mode {i}", s.run);
                let wn = norm(&l.vector);
                // w^H A - lambda w^H, column by column.
                let mut res = 0.0f64;
                for j in 0..NSYS {
                    let (mut re, mut im) = (0.0, 0.0);
                    for (k, w) in l.vector.iter().enumerate() {
                        re += w.re * a[k][j];
                        im -= w.im * a[k][j];
                    }
                    let (lr, li, wr, wi) =
                        (m.value.re, m.value.im, l.vector[j].re, -l.vector[j].im);
                    re -= lr * wr - li * wi;
                    im -= lr * wi + li * wr;
                    res = res.max(re.hypot(im));
                }
                let rel = res / (anorm * wn);
                assert!(rel <= 1e-10, "{what}: residual {rel:e}");
                worst_res = worst_res.max(rel);
                // Normalization and orthogonality to the other modes.
                let (dr, di) = dot_h(&l.vector, &m.vector);
                assert!(
                    (dr - 1.0).abs() <= 1e-12 && di.abs() <= 1e-12,
                    "{what}: w^H v = {dr} {di}"
                );
                for (j, other) in modes.iter().enumerate().filter(|&(j, _)| j != i) {
                    let (r, im) = dot_h(&l.vector, &other.vector);
                    let o = r.hypot(im) / wn;
                    assert!(o <= 1e-10, "{what}: w^H v_{j} = {o:e}");
                    worst_orth = worst_orth.max(o);
                }
                // Participation factors add up to 1.
                let (sr, si) = l
                    .participation
                    .iter()
                    .fold((0.0, 0.0), |(r, i), p| (r + p.re, i + p.im));
                let scale = l
                    .participation
                    .iter()
                    .map(|p| p.re.hypot(p.im))
                    .sum::<f64>()
                    .max(1.0);
                let e = (sr - 1.0).hypot(si) / scale;
                assert!(e <= 1e-12, "{what}: participation sum {sr} {si}");
                worst_sum = worst_sum.max(e);
                seen += 1;
            }
        }
    }
    assert_eq!(seen, 312);
    eprintln!("residual {worst_res:e}, orthogonality {worst_orth:e}, sum {worst_sum:e}");
}

#[test]
fn a_diagonal_system_has_unit_participation_on_its_own_state() {
    // A diagonal (decoupled) system: each mode lives in one state only, so
    // its left and right eigenvectors are both that unit vector.
    let mut a = [[0.0; NSYS]; NSYS];
    for (i, row) in a.iter_mut().enumerate() {
        row[i] = -1.0 - i as f64;
    }
    let modes = eigenmodes(&a, 1.0, 1.0, 1.0).unwrap();
    assert_eq!(modes.len(), NSYS);
    let left = left_modes(&a, &modes).unwrap();
    for (m, l) in modes.iter().zip(&left) {
        let k = (-m.value.re - 1.0).round() as usize;
        for (j, p) in l.participation.iter().enumerate() {
            let want = if j == k { 1.0 } else { 0.0 };
            assert!(
                (p.re - want).abs() <= 1e-15 && p.im.abs() <= 1e-15,
                "state {j} of mode {k}: {p:?}"
            );
        }
    }
}

#[test]
fn a_rotation_pair_has_conjugate_left_vectors() {
    // An undamped oscillator in states 0 and 1 (lambda = +-2i) and fast real
    // decays elsewhere: the pair's left vectors are conjugates, and each
    // oscillator state takes half the mode.
    let mut a = [[0.0; NSYS]; NSYS];
    a[0][1] = 2.0;
    a[1][0] = -2.0;
    for (i, row) in a.iter_mut().enumerate().skip(2) {
        row[i] = -3.0 - i as f64;
    }
    let modes = eigenmodes(&a, 1.0, 1.0, 1.0).unwrap();
    let left = left_modes(&a, &modes).unwrap();
    let pair: Vec<usize> = (0..modes.len())
        .filter(|&i| modes[i].value.im != 0.0)
        .collect();
    assert_eq!(pair.len(), 2);
    let (p, q) = (&left[pair[0]], &left[pair[1]]);
    for k in 0..NSYS {
        assert!((p.vector[k].re - q.vector[k].re).abs() <= 1e-14);
        assert!((p.vector[k].im + q.vector[k].im).abs() <= 1e-14);
    }
    for l in [p, q] {
        for c in &l.participation[..2] {
            assert!((c.re - 0.5).abs() <= 1e-14 && c.im.abs() <= 1e-14, "{c:?}");
        }
        assert!(
            l.participation[2..]
                .iter()
                .all(|c| c.re.abs() <= 1e-14 && c.im.abs() <= 1e-14)
        );
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

    /// Random 12x12 matrices: every left vector is normalised against its
    /// mode, orthogonal to the other modes, and the participation factors
    /// add up to 1.
    #[test]
    fn random_matrices_left_vectors(
        r in proptest::collection::vec(-1.0f64..1.0, NSYS * NSYS),
    ) {
        let a: [[f64; NSYS]; NSYS] =
            std::array::from_fn(|i| std::array::from_fn(|j| r[i * NSYS + j]));
        let modes = eigenmodes(&a, 1.0, 1.0, 1.0).unwrap();
        let left = left_modes(&a, &modes).unwrap();
        for (i, (m, l)) in modes.iter().zip(&left).enumerate() {
            let (dr, di) = dot_h(&l.vector, &m.vector);
            proptest::prop_assert!((dr - 1.0).abs() <= 1e-12 && di.abs() <= 1e-12);
            let wn = norm(&l.vector);
            for other in modes.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, o)| o) {
                let (r, im) = dot_h(&l.vector, &other.vector);
                proptest::prop_assert!(r.hypot(im) / wn <= 1e-10, "{:e}", r.hypot(im) / wn);
            }
            let (sr, si) = l
                .participation
                .iter()
                .fold((0.0, 0.0), |(r, i), p| (r + p.re, i + p.im));
            let scale = l.participation.iter().map(|p| p.re.hypot(p.im)).sum::<f64>().max(1.0);
            proptest::prop_assert!((sr - 1.0).hypot(si) / scale <= 1e-12);
        }
    }
}

/// T3229: without gravity nothing but the positions depends on the angles.
/// Straight flight's turn rates are round-off, and with them how bank and
/// pitch turn into each other and into the heading: a mode's vectors come out
/// as they do without that round-off. (Balanced as if it were the angles'
/// size, it left vectors `v` with `A v` nowhere near `lambda v`.) A turn that
/// is real, however slow, stays.
#[test]
fn round_off_turns_leave_the_vectors_alone_without_gravity() {
    use volar_dyn::eigen::Mode;
    use volar_dyn::sysmat::je;
    let rel_residual = |a: &[[f64; NSYS]; NSYS], l: &Complex, v: &[Complex; NSYS], left: bool| {
        let anorm = a.iter().flatten().map(|x| x * x).sum::<f64>().sqrt();
        let mut res = 0.0f64;
        for i in 0..NSYS {
            let (mut re, mut im) = (0.0, 0.0);
            for (k, x) in v.iter().enumerate() {
                let entry = if left { a[k][i] } else { a[i][k] };
                re += x.re * entry;
                im += x.im * entry;
            }
            re -= l.re * v[i].re - l.im * v[i].im;
            im -= l.re * v[i].im + l.im * v[i].re;
            res = res.max(re.hypot(im));
        }
        res / (anorm * norm(v))
    };
    let mut seen = 0;
    for name in SYS_CASES {
        for s in sys_dump(name).unwrap() {
            let mut inp = inputs_of(&s.state);
            inp.parval[ip::GEE] = 0.0;
            let mut still = sysmat(&inp).unwrap().a;
            for i in [je::TH, je::PH, je::PS] {
                for j in [je::TH, je::PH, je::PS] {
                    still[i][j] = 0.0;
                }
            }
            let (vee, bref, unitl) = (inp.parval[ip::VEE], inp.bref, inp.unitl);
            let modes_of = |a: &[[f64; NSYS]; NSYS]| -> Vec<Mode> {
                let mut modes = eigenmodes(a, vee, bref, unitl).unwrap();
                modes.sort_by(|p, q| {
                    let (p, q) = (p.value, q.value);
                    p.re.total_cmp(&q.re).then(p.im.total_cmp(&q.im))
                });
                modes
            };
            let plain = modes_of(&still);
            for turn in [0.0, 1e-300, 3.9e-34, 1e-25, 1e-20, 1e-17] {
                let mut a = still;
                a[je::TH][je::PH] = turn;
                a[je::PH][je::TH] = -turn;
                a[je::PS][je::PH] = -0.3 * turn;
                let modes = modes_of(&a);
                let what = format!("{name} run {} turn {turn:e}", s.run);
                assert_eq!(modes.len(), plain.len(), "{what}");
                let left = left_modes(&a, &modes).unwrap();
                for ((m, l), p) in modes.iter().zip(&left).zip(&plain) {
                    let (value, was) = (m.value, p.value);
                    assert_eq!((value.re, value.im), (was.re, was.im), "{what}");
                    let l_value = Complex {
                        re: value.re,
                        im: value.im,
                    };
                    let r = rel_residual(&a, &l_value, &m.vector, false);
                    assert!(r <= 1e-12, "{what}: {value:?} residual {r:e}");
                    // `conj(w)` is the row vector of `w^H A = lambda w^H`.
                    let w = l.vector.map(|c| Complex {
                        re: c.re,
                        im: -c.im,
                    });
                    let r = rel_residual(&a, &l_value, &w, true);
                    assert!(r <= 1e-10, "{what}: {value:?} left residual {r:e}");
                    seen += 1;
                }
            }
            // A turn of 0.001 1/s swings bank and pitch round each other.
            let mut a = still;
            a[je::TH][je::PH] = 1e-3;
            a[je::PH][je::TH] = -1e-3;
            let swing = eigenmodes(&a, vee, bref, unitl).unwrap();
            let is =
                |m: &&Mode| m.value.re.abs() < 1e-12 && (m.value.im.abs() - 1e-3).abs() < 1e-12;
            let expect = if 1e-3 >= 1e-5 * vee / (bref * unitl) {
                2
            } else {
                0
            };
            assert_eq!(
                swing.iter().filter(is).count(),
                expect,
                "{name} run {}",
                s.run
            );
        }
    }
    assert!(seen > 1000, "{seen}");
}
