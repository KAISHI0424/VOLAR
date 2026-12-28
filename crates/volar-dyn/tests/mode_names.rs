//! T108: mode names, frequencies, damping ratios and time scales on the 39
//! sample run cases (SYSMAT fed `sys.txt`'s inputs). Every case has the
//! five classical modes (short-period, phugoid and Dutch-roll pairs, a
//! roll and a spiral mode) when it flies straight and level (no bank, no
//! sideslip, no rotation: the longitudinal and lateral motions decouple),
//! the short period is faster than the phugoid, and the names of plane,
//! b737 and supra are pinned with their values. In banked turns the motions
//! couple and the names are the nearest classical ones.

use proptest::strategy::Strategy;
use volar_dyn::eigen::{Complex, Eigenvalue, Mode, eigenmodes};
use volar_dyn::locus::{LocusRow, gain_locus};
use volar_dyn::names::{ModeName, mode_info, mode_infos};
use volar_dyn::sysmat::{NSYS, SysInputs, ip, je, sysmat};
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

/// The named modes of every run case of `name`: (run case, name,
/// eigenvalue, straight and level).
fn named(name: &str) -> Vec<(usize, ModeName, Eigenvalue, bool)> {
    let mut out = Vec::new();
    for s in sys_dump(name).unwrap() {
        // Round-off (below 1e-9) of a zero counts as zero.
        let level = s.state.beta.abs() < 1e-9
            && s.state.wrot.iter().all(|w| w.abs() < 1e-9)
            && s.state.parval[ip::PHI].abs() < 1e-9;
        let inp = inputs_of(&s.state);
        let a = sysmat(&inp).unwrap().a;
        let vee = inp.parval[ip::VEE];
        let modes = eigenmodes(&a, vee, inp.bref, inp.unitl).unwrap();
        for (m, i) in modes.iter().zip(mode_infos(&modes, vee)) {
            out.push((s.run, i.name, m.value, level));
        }
    }
    out
}

#[test]
fn every_level_run_case_has_the_five_classical_modes() {
    use ModeName::*;
    let (mut cases, mut turns) = (0, 0);
    for name in SYS_CASES {
        let all = named(name);
        let runs: std::collections::BTreeSet<usize> = all.iter().map(|m| m.0).collect();
        for run in runs {
            let modes: Vec<_> = all.iter().filter(|m| m.0 == run).collect();
            let count = |n: ModeName| modes.iter().filter(|m| m.1 == n).count();
            let what = format!("{name} run {run}: {modes:?}");
            // Both modes of a conjugate pair get the same name.
            for m in &modes {
                if m.2.im != 0.0 {
                    let pair = modes.iter().find(|p| p.2.re == m.2.re && p.2.im == -m.2.im);
                    assert_eq!(pair.map(|p| p.1), Some(m.1), "{what}");
                }
            }
            // T3048: no sample's roll mode has met its spiral.
            assert_eq!(count(RollSpiral), 0, "{what}");
            if !modes[0].3 {
                turns += 1;
                continue;
            }
            assert_eq!(
                [ShortPeriod, Phugoid, DutchRoll, Roll, Spiral].map(count),
                [2, 2, 2, 1, 1],
                "{what}"
            );
            // The Dutch roll oscillates; the roll and spiral modes do not.
            // The short period and phugoid are a pair each, or (when
            // overdamped, as bd2's case 4) two real modes each.
            for m in &modes {
                match m.1 {
                    DutchRoll => assert_ne!(m.2.im, 0.0, "{what}"),
                    Roll | Spiral => assert_eq!(m.2.im, 0.0, "{what}"),
                    ShortPeriod | Phugoid | RollSpiral => {}
                    volar_dyn::ModeName::Filter | volar_dyn::ModeName::Servo => {
                        panic!("no damper in {name}")
                    }
                }
            }
            let sizes = |n: ModeName| {
                modes
                    .iter()
                    .filter(|m| m.1 == n)
                    .map(|m| m.2.re.hypot(m.2.im))
                    .fold((f64::INFINITY, 0.0f64), |(lo, hi), x| {
                        (lo.min(x), hi.max(x))
                    })
            };
            assert!(sizes(ShortPeriod).0 > sizes(Phugoid).1, "{what}");
            let size = |n: ModeName| sizes(n).1;
            assert!(size(Roll) > 10.0 * size(Spiral), "{what}");
            cases += 1;
        }
    }
    // 33 straight and level run cases and 6 turns (bd, bd2, bdc cases 4, 5).
    assert_eq!((cases, turns), (33, 6));
}

/// A mode name with AVL's eigenvalue (re, im).
type Named = (ModeName, f64, f64);

/// b737's run case 1 in eig.txt: short period, phugoid, Dutch roll (re,
/// im), roll, spiral.
const B737: [f64; 8] = [
    -0.69010101,
    1.6587398,
    -0.98895786e-3,
    0.51790617e-1,
    -0.29194212,
    1.8705108,
    -2.5698921,
    -0.17841780e-1,
];

/// supra's run case 1, in the same order.
const SUPRA: [f64; 8] = [
    -9.7225367,
    4.0133703,
    -0.15252555,
    1.0200592,
    -1.1031398,
    2.5795733,
    -17.421361,
    0.16770092e-1,
];

/// plane, b737 and supra run case 1: each name with AVL's eigenvalue (as
/// eig.txt prints it, positive imaginary part).
#[test]
fn names_of_plane_b737_and_supra() {
    use ModeName::*;
    let want: [(&str, [Named; 5]); 3] = [
        (
            "plane",
            [
                (ShortPeriod, -7.0555741, 6.7357809),
                (Phugoid, -0.64809432e-2, 0.52063909),
                (DutchRoll, -0.24925205, 2.0099451),
                (Roll, -12.903133, 0.0),
                (Spiral, 0.17024165e-1, 0.0),
            ],
        ),
        (
            "b737",
            [
                (ShortPeriod, B737[0], B737[1]),
                (Phugoid, B737[2], B737[3]),
                (DutchRoll, B737[4], B737[5]),
                (Roll, B737[6], 0.0),
                (Spiral, B737[7], 0.0),
            ],
        ),
        (
            "supra",
            [
                (ShortPeriod, SUPRA[0], SUPRA[1]),
                (Phugoid, SUPRA[2], SUPRA[3]),
                (DutchRoll, SUPRA[4], SUPRA[5]),
                (Roll, SUPRA[6], 0.0),
                (Spiral, SUPRA[7], 0.0),
            ],
        ),
    ];
    for (name, modes) in want {
        let got = named(name);
        for (n, re, im) in modes {
            let m = got
                .iter()
                .find(|m| m.0 == 1 && m.1 == n && m.2.im >= 0.0)
                .unwrap_or_else(|| panic!("{name}: no {n:?}"));
            let tol = 1e-6 * re.hypot(im);
            assert!(
                (m.2.re - re).abs() <= tol && (m.2.im - im).abs() <= tol,
                "{name} {n:?}: {:?}",
                m.2
            );
        }
    }
}

fn mode(re: f64, im: f64, states: &[(usize, f64)]) -> Mode {
    let mut vector = [Complex { re: 0.0, im: 0.0 }; NSYS];
    for &(j, x) in states {
        vector[j] = Complex { re: x, im: 0.0 };
    }
    Mode {
        value: Eigenvalue { re, im },
        vector,
    }
}

#[test]
fn frequencies_damping_and_time_scales() {
    let ln2 = std::f64::consts::LN_2;
    // A stable oscillation: -3 +- 4i (|lambda| = 5).
    let i = mode_info(&mode(-3.0, 4.0, &[(je::W, 10.0), (je::Q, 1.0)]), 20.0);
    assert_eq!(i.name, ModeName::ShortPeriod);
    assert_eq!(i.natural_frequency, 5.0);
    assert_eq!(i.damping_ratio, 0.6);
    assert_eq!(i.period, Some(2.0 * std::f64::consts::PI / 4.0));
    assert_eq!(i.time_to_half, Some(ln2 / 3.0));
    assert_eq!(i.time_to_double, None);
    // An unstable real lateral mode dominated by heading rate: spiral.
    let i = mode_info(&mode(0.02, 0.0, &[(je::R, 1.0), (je::PH, 0.01)]), 20.0);
    assert_eq!(i.name, ModeName::Spiral);
    assert_eq!(i.damping_ratio, -1.0);
    assert_eq!((i.period, i.time_to_half), (None, None));
    assert_eq!(i.time_to_double, Some(ln2 / 0.02));
    // Bank angle first: roll. Speed first: phugoid. Sideslip oscillation:
    // Dutch roll.
    let roll = mode_info(&mode(-8.0, 0.0, &[(je::PH, 1.0), (je::P, -8.0)]), 20.0);
    assert_eq!(roll.name, ModeName::Roll);
    let ph = mode_info(&mode(-0.01, 0.3, &[(je::U, 5.0), (je::TH, 0.1)]), 20.0);
    assert_eq!(ph.name, ModeName::Phugoid);
    let dr = mode_info(&mode(-0.3, 2.0, &[(je::V, 2.0), (je::R, 0.5)]), 20.0);
    assert_eq!(dr.name, ModeName::DutchRoll);
    assert_eq!(ModeName::DutchRoll.label(), "Dutch roll");
}

/// Longitudinal modes with eigenvalues `values` (their motion speed and
/// angle of attack by turns, which must not matter), among a Dutch roll, a
/// roll and a spiral mode.
fn with_lateral(values: &[(f64, f64)]) -> Vec<Mode> {
    let states = [(je::U, 5.0), (je::W, 5.0)];
    let mut out: Vec<Mode> = (values.iter().enumerate())
        .map(|(n, &(re, im))| mode(re, im, &[states[n % 2]]))
        .collect();
    out.push(mode(-0.3, 2.0, &[(je::V, 5.0)]));
    out.push(mode(-0.3, -2.0, &[(je::V, 5.0)]));
    out.push(mode(-9.0, 0.0, &[(je::PH, 1.0)]));
    out.push(mode(0.01, 0.0, &[(je::R, 1.0)]));
    out
}

/// T2755: an oscillation between two real roots is the phugoid, whole, and
/// the two real roots the short period, in any order; two oscillations and
/// four real roots are split by size as before.
#[test]
fn a_middle_oscillation_keeps_one_name() {
    use ModeName::{Phugoid as P, ShortPeriod as S};
    let names = |values: &[(f64, f64)]| -> Vec<ModeName> {
        let infos = mode_infos(&with_lateral(values), 20.0);
        let lateral: Vec<ModeName> = infos[4..].iter().map(|i| i.name).collect();
        assert_eq!(
            lateral,
            [
                ModeName::DutchRoll,
                ModeName::DutchRoll,
                ModeName::Roll,
                ModeName::Spiral
            ]
        );
        infos[..4].iter().map(|i| i.name).collect()
    };
    let (up, down) = ((-0.654, 1.061), (-0.654, -1.061));
    assert_eq!(names(&[(-12.8, 0.0), up, down, (0.96, 0.0)]), [S, P, P, S]);
    assert_eq!(names(&[up, (0.96, 0.0), down, (-12.8, 0.0)]), [P, S, P, S]);
    assert_eq!(names(&[down, up, (-0.5, 0.0), (-12.8, 0.0)]), [P, P, S, S]);
    // The oscillation slowest or fastest: by size.
    assert_eq!(names(&[(-12.8, 0.0), up, down, (1.3, 0.0)]), [S, P, P, S]);
    assert_eq!(names(&[(-0.2, 0.0), up, down, (0.1, 0.0)]), [P, S, S, P]);
    assert_eq!(names(&[(-7.0, 6.0), up, (-7.0, -6.0), down]), [S, P, S, P]);
    let real = [(-10.6, 0.0), (0.4, 0.0), (-2.4, 0.0), (-0.7, 0.0)];
    assert_eq!(names(&real), [S, P, S, P]);
    // Two real roots of opposite sign and like size are no oscillation.
    let real = [(-10.6, 0.0), (0.7, 0.0), (-0.7, 0.0), (0.1, 0.0)];
    assert_eq!(names(&real), [S, P, S, P]);
}

proptest::proptest! {
    /// T2755: whatever the four longitudinal eigenvalues, two modes are the
    /// phugoid and two the short period, and both halves of an oscillation
    /// have one name.
    #[test]
    fn halves_of_an_oscillation_are_named_alike(
        kind in 0_usize..3,
        x in proptest::array::uniform4(-20.0_f64..20.0),
        order in proptest::sample::subsequence(vec![0_usize, 1, 2, 3], 4).prop_shuffle(),
    ) {
        let real = |r: f64| (r, 0.0);
        let values = match kind {
            0 => [real(x[0]), real(x[1]), real(x[2]), real(x[3])],
            1 => [real(x[0]), (x[1], x[2]), (x[1], -x[2]), real(x[3])],
            _ => [(x[0], x[1]), (x[0], -x[1]), (x[2], x[3]), (x[2], -x[3])],
        };
        let values: Vec<(f64, f64)> = order.iter().map(|&k| values[k]).collect();
        let infos = mode_infos(&with_lateral(&values), 20.0);
        let count = |n| infos.iter().filter(|i| i.name == n).count();
        proptest::prop_assert_eq!(count(ModeName::Phugoid), 2);
        proptest::prop_assert_eq!(count(ModeName::ShortPeriod), 2);
        for (i, a) in values.iter().enumerate() {
            for (j, b) in values.iter().enumerate() {
                if a.1 != 0.0 && *a == (b.0, -b.1) {
                    proptest::prop_assert_eq!(infos[i].name, infos[j].name);
                }
            }
        }
    }
}

/// A mode of the given speeds (over V = 50) and angles whose rates turn the
/// angles, as in level flight: q = lambda theta, p = lambda phi and r =
/// lambda psi.
fn turning(value: Eigenvalue, [u, w, th, v, ph, ps]: [f64; 6]) -> Mode {
    let mut vector = [Complex { re: 0.0, im: 0.0 }; NSYS];
    for (j, x) in [
        (je::U, 50.0 * u),
        (je::W, 50.0 * w),
        (je::TH, th),
        (je::V, 50.0 * v),
        (je::PH, ph),
        (je::PS, ps),
    ] {
        vector[j].re = x;
    }
    for (j, x) in [(je::Q, th), (je::P, ph), (je::R, ps)] {
        vector[j] = Complex {
            re: value.re * x,
            im: value.im * x,
        };
    }
    Mode { value, vector }
}

/// T3090: the sizes of the eigenvalues that must not change a name.
const SIZES: [f64; 5] = [1e-300, 1e-30, 1e-9, 1.0, 1e30];

#[test]
fn a_slow_spiral_is_one_down_to_zero() {
    // Heading outweighs bank: the spiral; bank outweighs heading: roll.
    for (shape, name) in [
        ([0.0, 0.0, 0.0, 0.0, 0.1, 1.0], ModeName::Spiral),
        ([0.0, 0.0, 0.0, 0.0, 0.0, 1.0], ModeName::Spiral),
        ([0.0, 0.0, 0.0, 0.0, 1.0, 0.1], ModeName::Roll),
        ([0.9, 0.1, 1.0, 0.0, 0.0, 0.0], ModeName::Phugoid),
        ([0.1, 0.9, 1.0, 0.0, 0.0, 0.0], ModeName::ShortPeriod),
    ] {
        for re in [0.0, -1e-300, 1e-300, -1.0, 1.0] {
            let m = turning(Eigenvalue { re, im: 0.0 }, shape);
            assert_eq!(mode_info(&m, 50.0).name, name, "{shape:?} at {re}");
        }
    }
}

proptest::proptest! {
    /// T3090: a mode is named by its shape however small its eigenvalue.
    #[test]
    fn the_name_does_not_depend_on_the_eigenvalue_s_size(
        shape in proptest::array::uniform6(-1.0f64..1.0),
        angle in 0.0f64..std::f64::consts::TAU,
    ) {
        let [u, w, th, v, ph, ps] = shape;
        // Away from the borders between two names, where the last bit decides.
        let lon = u * u + w * w + 2.0 * th * th;
        let lat = v * v + 2.0 * ph * ph + ps * ps;
        proptest::prop_assume!((lon - lat).abs() > 1e-9);
        proptest::prop_assume!((u.abs() - w.abs()).abs() > 1e-9);
        proptest::prop_assume!((ph.abs() - ps.abs()).abs() > 1e-9);
        let real = if lon > lat {
            if u.abs() > w.abs() { ModeName::Phugoid } else { ModeName::ShortPeriod }
        } else if ph.abs() > ps.abs() {
            ModeName::Roll
        } else {
            ModeName::Spiral
        };
        for size in std::iter::once(0.0).chain(SIZES) {
            for re in [size, -size] {
                let m = turning(Eigenvalue { re, im: 0.0 }, shape);
                proptest::prop_assert_eq!(mode_info(&m, 50.0).name, real, "at {}", re);
                proptest::prop_assert_eq!(mode_infos(&[m], 50.0)[0].name, real, "at {}", re);
            }
            // An oscillation of the same shape: its two lateral names are one.
            let value = Eigenvalue { re: size * angle.cos(), im: size * angle.sin() };
            if value.im != 0.0 {
                let want = if lon > lat { real } else { ModeName::DutchRoll };
                let name = mode_info(&turning(value, shape), 50.0).name;
                proptest::prop_assert_eq!(name, want, "at {:?}", value);
            }
        }
    }
}

/// T3048: with two lateral oscillations and no real lateral mode, the slower
/// is the roll mode and the spiral joined, in every order of the modes and
/// whichever way each moves; with a real lateral mode, a third pair or two
/// pairs of one size, each keeps the name it has alone.
#[test]
fn the_slower_of_two_lateral_pairs_is_the_roll_spiral() {
    let shape = [0.0, 0.0, 0.0, 0.3, 1.0, 0.4];
    let pair = |re: f64, im: f64| {
        [
            turning(Eigenvalue { re, im }, shape),
            turning(Eigenvalue { re, im: -im }, shape),
        ]
    };
    let long = |re: f64, im: f64| {
        let s = [0.1, 0.9, 1.0, 0.0, 0.0, 0.0];
        [
            turning(Eigenvalue { re, im }, s),
            turning(Eigenvalue { re, im: -im }, s),
        ]
    };
    let names = |modes: &[Mode]| -> Vec<ModeName> {
        mode_infos(modes, 50.0).iter().map(|i| i.name).collect()
    };
    use ModeName::{DutchRoll as D, RollSpiral as R, Spiral as S};
    let (fast, slow) = (pair(-0.8, 1.5), pair(-0.12, 0.1));
    for re in [-0.12, 0.0, 0.12] {
        let slow = pair(re, 0.1);
        for (order, want) in [
            (
                [
                    fast[0].clone(),
                    fast[1].clone(),
                    slow[0].clone(),
                    slow[1].clone(),
                ],
                [D, D, R, R],
            ),
            (
                [
                    slow[0].clone(),
                    slow[1].clone(),
                    fast[0].clone(),
                    fast[1].clone(),
                ],
                [R, R, D, D],
            ),
            (
                [
                    slow[1].clone(),
                    fast[0].clone(),
                    slow[0].clone(),
                    fast[1].clone(),
                ],
                [R, D, R, D],
            ),
        ] {
            assert_eq!(names(&order), want, "{re}");
            // Longitudinal modes beside them change nothing.
            let l = long(-0.01, 0.02);
            let five = [
                order[0].clone(),
                l[0].clone(),
                order[1].clone(),
                order[2].clone(),
                l[1].clone(),
                order[3].clone(),
            ];
            let got = names(&five);
            assert_eq!([got[0], got[2], got[3], got[5]], want, "{re}");
        }
        // One pair alone is a Dutch roll however slow.
        assert_eq!(names(&slow), [D, D]);
    }
    // `mode_infos` keeps the numbers `mode_info` gives.
    let infos = mode_infos(
        &[
            fast[0].clone(),
            fast[1].clone(),
            slow[0].clone(),
            slow[1].clone(),
        ],
        50.0,
    );
    let alone = mode_info(&slow[0], 50.0);
    assert_eq!(alone.name, D);
    assert_eq!(infos[2].damping_ratio, alone.damping_ratio);
    assert_eq!(infos[2].natural_frequency, alone.natural_frequency);
    let real = turning(
        Eigenvalue { re: -0.1, im: 0.0 },
        [0.0, 0.0, 0.0, 0.0, 0.1, 1.0],
    );
    assert_eq!(
        names(&[
            fast[0].clone(),
            fast[1].clone(),
            slow[0].clone(),
            slow[1].clone(),
            real
        ]),
        [D, D, D, D, S]
    );
    let third = pair(-0.3, 0.4);
    assert_eq!(
        names(&[
            fast[0].clone(),
            fast[1].clone(),
            slow[0].clone(),
            slow[1].clone(),
            third[0].clone(),
            third[1].clone()
        ]),
        [D; 6]
    );
    let twin = pair(-0.8, 1.5);
    assert_eq!(
        names(&[
            fast[0].clone(),
            fast[1].clone(),
            twin[0].clone(),
            twin[1].clone()
        ]),
        [D; 4]
    );
}

proptest::proptest! {
    /// T3364: four real lateral modes are a roll mode, a spiral and the halves
    /// of a Dutch roll that no longer oscillates, which stand side by side, in
    /// any order of the modes: the halves are left of the spiral where they
    /// are stable, else right of it.
    #[test]
    fn the_halves_of_a_split_dutch_roll_keep_its_name(
        x in proptest::array::uniform4(-20.0_f64..20.0),
        shapes in proptest::array::uniform4((0.1_f64..1.0, 0.1_f64..1.0, 0.1_f64..1.0)),
        order in proptest::sample::subsequence(vec![0_usize, 1, 2, 3], 4).prop_shuffle(),
    ) {
        let mut sorted = x;
        sorted.sort_by(f64::total_cmp);
        proptest::prop_assume!(sorted.windows(2).all(|w| w[0] < w[1]) && sorted[2] != 0.0);
        let all: Vec<Mode> = (order.iter().zip(shapes))
            .map(|(&k, (v, ph, ps))| {
                turning(Eigenvalue { re: x[k], im: 0.0 }, [0.0, 0.0, 0.0, v, ph, ps])
            })
            .collect();
        use ModeName::{DutchRoll as D, Roll as R, Spiral as S};
        let want = if sorted[2] < 0.0 { [R, D, D, S] } else { [R, S, D, D] };
        for (mode, info) in all.iter().zip(mode_infos(&all, 50.0)) {
            let at = sorted.iter().position(|&re| re == mode.value.re).unwrap();
            proptest::prop_assert_eq!(info.name, want[at]);
            // Its limits are the Dutch roll's too.
            proptest::prop_assert_eq!(info.roll_sideslip.is_some(), info.name == D);
        }
    }
}

/// T3364: along the gain of a damper on each rate of every sample, up to ten
/// times what adds 1 1/s of damping and as much of the wrong sign, a mode
/// changes its name only at a gain where two real modes became an oscillation
/// or one parted (or where it is so slow that AVL's list leaves it out), never
/// alone. And a Dutch roll that parts stays the Dutch roll.
#[test]
fn a_name_changes_only_where_two_modes_met() {
    const STEPS: usize = 1500;
    let (mut met, mut split) = (0, 0);
    for name in SYS_CASES {
        let inp = inputs_of(&sys_dump(name).unwrap()[0].state);
        let system = sysmat(&inp).unwrap();
        for state in [je::Q, je::P, je::R] {
            let row = &system.b[state];
            let most = |a: &usize, b: &usize| row[*a].abs().total_cmp(&row[*b].abs());
            let Some(control) = (0..row.len()).max_by(most).filter(|&c| row[c] != 0.0) else {
                continue;
            };
            for sign in [1.0, -1.0] {
                let unit = sign / row[control];
                let gains: Vec<f64> = (0..=STEPS)
                    .map(|k| 10.0 * unit * k as f64 / STEPS as f64)
                    .collect();
                let rows = gain_locus(&system, &inp, (state, control), &gains).unwrap();
                for w in rows.windows(2) {
                    let pairs = |r: &LocusRow| {
                        let up = |e: &&Eigenvalue| e.im > 0.0;
                        r.eigenvalues.iter().flatten().filter(up).count()
                    };
                    let what = format!("{name} {state} gain {}", w[1].value);
                    let mut changed = 0;
                    for c in 0..w[0].names.len() {
                        let (Some(a), Some(b)) = (w[0].names[c], w[1].names[c]) else {
                            continue;
                        };
                        changed += usize::from(a != b);
                        // The halves on their own columns, one of them real now.
                        let im = |r: &LocusRow| r.eigenvalues[c].unwrap().im;
                        if a == ModeName::DutchRoll && im(&w[0]) != 0.0 && im(&w[1]) == 0.0 {
                            assert_eq!(b, ModeName::DutchRoll, "{what}");
                            split += 1;
                        }
                    }
                    if changed > 0 {
                        assert_ne!(pairs(&w[0]), pairs(&w[1]), "{what}: {:?}", w[1].names);
                        met += 1;
                    }
                }
            }
        }
    }
    println!("{met} meetings change a name, {split} halves of a Dutch roll");
    assert!(met >= 10 && split >= 16 && split % 2 == 0, "{met} {split}");
}
