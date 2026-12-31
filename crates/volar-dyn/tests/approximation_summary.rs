//! T888: the mode-approximation table: snapshots for every run case of
//! plane, b737 and supra (`tests/data/approximation-summary/<name>.txt`,
//! `VOLAR_UPDATE_SNAPSHOTS=1` writes them again), every number read back
//! equal to `mode_approximations`/`mode_infos` to the printed digits, and
//! the columns lined up.

mod common;

use common::inputs_of;
use volar_dyn::approx::{
    Approximations, approximation_of, approximation_summary, mode_approximations,
};
use volar_dyn::eigen::{Eigenvalue, Mode, eigenmodes};
use volar_dyn::names::{ModeInfo, ModeName, mode_infos};
use volar_dyn::sysmat::{ip, sysmat};
use volar_testdata::{GLIBC_MATH, sys_dump, workspace_root};

/// Each run case's modes, infos and approximations.
type Cases = Vec<(Vec<Mode>, Vec<ModeInfo>, Approximations)>;

fn summaries(name: &str) -> (String, Cases) {
    let mut text = String::new();
    let mut all = Vec::new();
    for s in sys_dump(name).unwrap() {
        let inp = inputs_of(&s.state);
        let vee = inp.parval[ip::VEE];
        let a = sysmat(&inp).unwrap().a;
        let modes = eigenmodes(&a, vee, inp.bref, inp.unitl).unwrap();
        let infos = mode_infos(&modes, vee);
        let ap = mode_approximations(&a);
        text.push_str(&approximation_summary(s.run, name, &modes, &infos, &ap));
        all.push((modes, infos, ap));
    }
    (text, all)
}

/// Whether `printed` (`{:.4e}`) is `v` to half a unit of its last digit.
fn close(printed: &str, v: f64) -> bool {
    let p: f64 = printed.parse().unwrap();
    let half = 5e-5
        * 10f64
            .powi(v.abs().log10().floor() as i32)
            .max(f64::MIN_POSITIVE);
    (p - v).abs() <= half * (1.0 + 1e-9)
}

#[test]
fn snapshots_and_printed_numbers() {
    for name in ["plane", "b737", "supra"] {
        let (text, all) = summaries(name);
        let path = workspace_root().join(format!("tests/data/approximation-summary/{name}.txt"));
        if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let want = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        if GLIBC_MATH {
            assert_eq!(text, want, "{name}");
        } else {
            assert_eq!(text.lines().count(), want.lines().count(), "{name}");
        }
        let mut lines = text.lines();
        for (modes, infos, ap) in &all {
            assert!(lines.next().unwrap().starts_with(" Run case "));
            let header = lines.next().unwrap();
            for (m, i) in modes.iter().zip(infos) {
                let l = lines.next().unwrap();
                assert_eq!(l.len(), header.len(), "{name}:\n{header}\n{l}");
                assert_eq!(l[3..16].trim_end(), i.name.label());
                let f: Vec<&str> = l[16..].split_whitespace().collect();
                assert_eq!(f.len(), 5, "{l}");
                let a = approximation_of(ap, i.name, m.value);
                let d = (a.re - m.value.re).hypot(a.im - m.value.im) / m.value.re.hypot(m.value.im);
                for (t, v) in f.iter().zip([m.value.re, m.value.im, a.re, a.im, d]) {
                    assert!(close(t, v), "{l}: {t} vs {v}");
                }
            }
        }
        assert!(lines.next().is_none());
    }
}

#[test]
fn a_pair_takes_its_nearest_root() {
    let e = |re: f64, im: f64| Eigenvalue { re, im };
    let ap = Approximations {
        short_period: [e(-2.0, 3.0), e(-2.0, -3.0)],
        phugoid: [e(-0.01, 0.2), e(-0.01, -0.2)],
        phugoid_with_lag: [e(-0.01, 0.2), e(-0.01, -0.2)],
        dutch_roll_with_roll: [e(-0.3, 2.0), e(-0.3, -2.0)],
        roll: e(-5.0, 0.0),
        spiral: e(0.02, 0.0),
        dutch_roll: [e(-0.3, 1.5), e(-0.3, -1.5)],
    };
    let mode = |re: f64, im: f64| Mode {
        value: e(re, im),
        vector: [volar_dyn::eigen::Complex { re: 0.0, im: 0.0 }; volar_dyn::sysmat::NSYS],
    };
    let info = |name| ModeInfo {
        name,
        natural_frequency: 1.0,
        damping_ratio: 0.5,
        period: None,
        time_to_half: None,
        time_to_double: None,
        roll_sideslip: None,
    };
    let modes = [mode(-2.2, -3.3), mode(-4.0, 0.0), mode(0.025, 0.0)];
    let infos = [
        info(ModeName::ShortPeriod),
        info(ModeName::Roll),
        info(ModeName::Spiral),
    ];
    assert_eq!(
        approximation_of(&ap, ModeName::ShortPeriod, modes[0].value),
        e(-2.0, -3.0)
    );
    // T3048: a joined roll mode and spiral's is the nearer of the two.
    for (re, want) in [(-3.0, -5.0), (-1.0, 0.02), (0.5, 0.02)] {
        let got = approximation_of(&ap, ModeName::RollSpiral, e(re, 0.1));
        assert_eq!(got, e(want, 0.0), "{re}");
    }
    let text = approximation_summary(2, "test", &modes, &infos, &ap);
    let want = " Run case 2: test
   mode                 real        imag approx real approx imag    distance
   short period    -2.2000e0   -3.3000e0   -2.0000e0   -3.0000e0   9.0909e-2
   roll            -4.0000e0    0.0000e0   -5.0000e0    0.0000e0   2.5000e-1
   spiral          2.5000e-2    0.0000e0   2.0000e-2    0.0000e0   2.0000e-1
";
    assert_eq!(text, want);
}
