//! T861: Etkin's mode approximations (`volar_dyn::approx`) on the 39 run
//! cases with `sys.txt` dumps, for SYSMAT's and APPMAT's systems:
//!
//! 1. each closed form equals the eigenvalues of the block it comes from
//!    (faer's eigensolver) to 1e-9 of the root's size, and the lateral
//!    polynomial's coefficients equal the block's determinant and
//!    principal-minor sums to 1e-12;
//! 2. how close each approximation comes to the named mode of the full
//!    system (`mode_infos`), pinned as plane's table in
//!    `tests/data/approximations/plane.txt` (`VOLAR_UPDATE_SNAPSHOTS=1`
//!    writes it again), with plane's bounds asserted (short period, roll
//!    and spiral within 1 %, phugoid frequency within 1 %, Dutch roll
//!    within 15 %). Other samples are less conventional (on bd's run
//!    cases 4 to 7 the mode named phugoid is real while the reduced form
//!    oscillates), so they are only reported;
//! 3. the phugoid with the lag of the fast states (T3779): its definition,
//!    its order, and its gap to the mode beside the reduced form's;
//! 4. the same of the Dutch roll with the airplane's roll (T3783);
//! 5. how many of the 39 run cases each form serves (T3787);
//! 6. which of two oscillations of one name comes first (T3796).

mod common;

use common::inputs_of;
use faer::Mat;
use faer::linalg::solvers::DenseSolveCore;
use volar_dyn::approx::{
    approximation_of, char_poly4, mode_approximations, nearer_form_of, nearest_first,
    quadratic_roots,
};
use volar_dyn::eigen::{Eigenvalue, eigenmodes};
use volar_dyn::names::{ModeName, mode_infos};
use volar_dyn::sysmat::{NSYS, appmat, ip, je, sysmat};
use volar_testdata::{GLIBC_MATH, SYS_CASES, sys_dump, workspace_root};

/// A labelled system: (label, A, speed, bref, unitl).
type System = (String, [[f64; NSYS]; NSYS], f64, f64, f64);

/// Every system, SYSMAT's and APPMAT's of each run case.
fn systems() -> Vec<System> {
    let mut out = Vec::new();
    for name in SYS_CASES {
        for s in sys_dump(name).unwrap() {
            let inp = inputs_of(&s.state);
            let (vee, bref, unitl) = (inp.parval[ip::VEE], inp.bref, inp.unitl);
            out.push((
                format!("{name} run {} SYSMAT", s.run),
                sysmat(&inp).unwrap().a,
                vee,
                bref,
                unitl,
            ));
            let before: [f64; NSYS] = s.sysmat.r.clone().try_into().unwrap();
            let app = appmat(&inputs_of(&s.app_state), before).unwrap();
            out.push((
                format!("{name} run {} APPMAT", s.run),
                app.a,
                vee,
                bref,
                unitl,
            ));
        }
    }
    out
}

/// faer's eigenvalues of a small block, sorted as `quadratic_roots` sorts
/// a pair.
fn block_roots(m: &[Vec<f64>]) -> Vec<Eigenvalue> {
    let n = m.len();
    let mat = Mat::<f64>::from_fn(n, n, |i, j| m[i][j]);
    let mut v: Vec<Eigenvalue> = mat
        .eigenvalues()
        .unwrap()
        .into_iter()
        .map(|c| Eigenvalue { re: c.re, im: c.im })
        .collect();
    v.sort_by(|x, y| y.re.total_cmp(&x.re).then(y.im.total_cmp(&x.im)));
    v
}

fn det(m: &[Vec<f64>]) -> f64 {
    let n = m.len();
    Mat::<f64>::from_fn(n, n, |i, j| m[i][j]).determinant()
}

fn sub(a: &[[f64; NSYS]; NSYS], idx: &[usize]) -> Vec<Vec<f64>> {
    idx.iter()
        .map(|&i| idx.iter().map(|&j| a[i][j]).collect())
        .collect()
}

fn close(what: &str, got: Eigenvalue, want: Eigenvalue) {
    let size = want.re.hypot(want.im).max(1e-300);
    let d = (got.re - want.re).hypot(got.im - want.im);
    assert!(d <= 1e-9 * size, "{what}: {got:?} vs {want:?}");
}

#[test]
fn closed_forms_equal_their_blocks() {
    let mut n = 0;
    for (what, a, ..) in systems() {
        let ap = mode_approximations(&a);
        let (u, w, q, th) = (je::U, je::W, je::Q, je::TH);
        let (v, p, r, ph) = (je::V, je::P, je::R, je::PH);
        let pair = |name: &str, got: [Eigenvalue; 2], want: Vec<Eigenvalue>| {
            assert_eq!(want.len(), 2);
            close(&format!("{what} {name} 1"), got[0], want[0]);
            close(&format!("{what} {name} 2"), got[1], want[1]);
        };
        pair(
            "short period",
            ap.short_period,
            block_roots(&sub(&a, &[w, q])),
        );
        pair("Dutch roll", ap.dutch_roll, block_roots(&sub(&a, &[v, r])));
        // The reduced phugoid: the Schur complement of the w, q block,
        // formed here with faer's inverse.
        let f = sub(&a, &[w, q]);
        let fi = Mat::<f64>::from_fn(2, 2, |i, j| f[i][j])
            .partial_piv_lu()
            .inverse();
        let slow = [u, th];
        let fast = [w, q];
        let red: Vec<Vec<f64>> = (0..2)
            .map(|i| {
                (0..2)
                    .map(|j| {
                        let mut x = a[slow[i]][slow[j]];
                        for k in 0..2 {
                            for l in 0..2 {
                                x -= a[slow[i]][fast[k]] * fi[(k, l)] * a[fast[l]][slow[j]];
                            }
                        }
                        x
                    })
                    .collect()
            })
            .collect();
        pair("phugoid", ap.phugoid, block_roots(&red));
        assert_eq!(
            ap.roll,
            Eigenvalue {
                re: a[p][p],
                im: 0.0
            },
            "{what}"
        );
        // Lateral polynomial: c0 = det, c1 = -(3 by 3 principal minors),
        // c2 = 2 by 2 principal minors, c3 = -trace.
        let lat = [v, p, r, ph];
        let m4 = sub(&a, &lat);
        let m: [[f64; 4]; 4] = std::array::from_fn(|i| std::array::from_fn(|j| m4[i][j]));
        let c = char_poly4(&m);
        let minors = |k: usize| -> f64 {
            let mut s = 0.0;
            for mask in 0u32..16 {
                if mask.count_ones() as usize == k {
                    let idx: Vec<usize> = (0..4).filter(|&i| mask & (1 << i) != 0).collect();
                    s += det(&sub(&a, &idx.iter().map(|&i| lat[i]).collect::<Vec<_>>()));
                }
            }
            s
        };
        let want = [det(&m4), -minors(3), minors(2), -minors(1)];
        let scale = want.iter().fold(0.0f64, |x, y| x.max(y.abs()));
        for k in 0..4 {
            assert!(
                (c[k] - want[k]).abs() <= 1e-12 * scale.max(c[k].abs()),
                "{what} c{k}: {} vs {}",
                c[k],
                want[k]
            );
        }
        close(
            &format!("{what} spiral"),
            ap.spiral,
            Eigenvalue {
                re: -c[0] / c[1],
                im: 0.0,
            },
        );
        n += 1;
    }
    assert_eq!(n, 78);
}

#[test]
fn quadratic_roots_cover_every_kind() {
    // (trace, det) -> roots
    let e = |re: f64, im: f64| Eigenvalue { re, im };
    assert_eq!(quadratic_roots(-2.0, 5.0), [e(-1.0, 2.0), e(-1.0, -2.0)]);
    assert_eq!(quadratic_roots(-3.0, 2.0), [e(-1.0, 0.0), e(-2.0, 0.0)]);
    assert_eq!(quadratic_roots(1.0, -2.0), [e(2.0, 0.0), e(-1.0, 0.0)]);
    assert_eq!(quadratic_roots(0.0, 0.0), [e(0.0, 0.0), e(0.0, 0.0)]);
    assert_eq!(quadratic_roots(-2.0, 1.0), [e(-1.0, 0.0), e(-1.0, 0.0)]);
    // No cancellation: roots 1e8 and 1e-8.
    let [big, small] = quadratic_roots(1e8 + 1e-8, 1.0);
    assert_eq!(big.re, 1e8);
    assert!((small.re - 1e-8).abs() <= 1e-22, "{small:?}");
}

/// The full system's eigenvalue (positive imaginary part for a pair) of
/// each named mode.
fn named(a: &[[f64; NSYS]; NSYS], vee: f64, bref: f64, unitl: f64) -> Vec<(ModeName, Eigenvalue)> {
    let modes = eigenmodes(a, vee, bref, unitl).unwrap();
    mode_infos(&modes, vee)
        .into_iter()
        .zip(&modes)
        .filter(|(_, m)| m.value.im >= 0.0)
        .map(|(i, m)| (i.name, m.value))
        .collect()
}

fn rel(a: Eigenvalue, b: Eigenvalue) -> f64 {
    (a.re - b.re).hypot(a.im - b.im) / b.re.hypot(b.im)
}

#[test]
fn approximations_against_the_full_modes() {
    let mut text = String::from(
        "# system, mode, full re, full im, approximation re, approximation im, relative distance\n",
    );
    let mut worst = std::collections::BTreeMap::<&str, f64>::new();
    for (what, a, vee, bref, unitl) in systems() {
        let ap = mode_approximations(&a);
        for (name, full) in named(&a, vee, bref, unitl) {
            let got = approximation_of(&ap, name, full);
            let d = rel(got, full);
            let e = worst.entry(name.label()).or_insert(0.0);
            *e = e.max(d);
            if what.starts_with("plane ") {
                // The textbook picture on a conventional airplane: short
                // period, roll and spiral within 1 %, the phugoid's
                // frequency within 1 % (its damping is the reduced form's
                // known weak point), the Dutch roll within 15 % (roll
                // coupling left out).
                let bound = match name {
                    ModeName::DutchRoll => 0.15,
                    ModeName::Phugoid => {
                        assert!((got.im - full.im).abs() <= 0.01 * full.im, "{what}");
                        0.05
                    }
                    _ => 0.01,
                };
                assert!(d <= bound, "{what} {}: {d:e}", name.label());
                text += &format!(
                    "{what}, {}, {:.6e}, {:.6e}, {:.6e}, {:.6e}, {:.3e}\n",
                    name.label(),
                    full.re,
                    full.im,
                    got.re,
                    got.im,
                    d
                );
            }
        }
    }
    eprintln!("worst relative distance per mode: {worst:?}");
    let path = workspace_root().join("tests/data/approximations/plane.txt");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    if GLIBC_MATH {
        assert_eq!(text, want);
    } else {
        assert_eq!(text.lines().count(), want.lines().count());
    }
}

/// The four longitudinal states' block of `a`, the fast rows (`w`, `q`)
/// times `s`.
fn longitudinal(a: &[[f64; NSYS]; NSYS], s: f64) -> [[f64; NSYS]; NSYS] {
    let mut out = [[0.0; NSYS]; NSYS];
    for i in [je::U, je::W, je::Q, je::TH] {
        for j in [je::U, je::W, je::Q, je::TH] {
            let fast = i == je::W || i == je::Q;
            out[i][j] = a[i][j] * if fast { s } else { 1.0 };
        }
    }
    out
}

/// T3779: `phugoid_with_lag` equals the roots of its definition, formed with
/// faer's inverses, and leaves out what is of second order in the fast
/// states' lag: from rates 100 times as fast to 1000 times (the reduced form
/// is the same then) its distance to the slow roots of the block falls 100
/// times, that of the reduced form 10 times.
#[test]
fn the_lag_is_the_next_term() {
    let near = |c: &[Eigenvalue; 2], to: Eigenvalue| rel(c[0], to).min(rel(c[1], to));
    let mut checked = 0;
    for (what, a, ..) in systems() {
        let ap = mode_approximations(&a);
        let (slow, fast) = ([je::U, je::TH], [je::W, je::Q]);
        let of = |rows: [usize; 2], cols: [usize; 2]| {
            Mat::<f64>::from_fn(2, 2, |i, j| a[rows[i]][cols[j]])
        };
        let inverse = of(fast, fast).partial_piv_lu().inverse();
        let lag = &inverse * &inverse * of(fast, slow);
        let left = Mat::<f64>::identity(2, 2) + of(slow, fast) * lag;
        let reduced = of(slow, slow) - of(slow, fast) * &inverse * of(fast, slow);
        let m = left.partial_piv_lu().inverse() * reduced;
        let rows: Vec<Vec<f64>> = (0..2).map(|i| vec![m[(i, 0)], m[(i, 1)]]).collect();
        for (got, want) in ap.phugoid_with_lag.iter().zip(block_roots(&rows)) {
            close(&format!("{what} with lag"), *got, want);
        }

        let distances = |s: f64| {
            let block = longitudinal(&a, s);
            let ap = mode_approximations(&block);
            close(
                &format!("{what} times {s}"),
                ap.phugoid[0],
                mode_approximations(&a).phugoid[0],
            );
            let order = [je::U, je::W, je::Q, je::TH];
            let mut roots = block_roots(&sub(&block, &order));
            roots.sort_by(|x, y| x.re.hypot(x.im).total_cmp(&y.re.hypot(y.im)));
            let worst = |c: &[Eigenvalue; 2]| near(c, roots[0]).max(near(c, roots[1]));
            [worst(&ap.phugoid), worst(&ap.phugoid_with_lag)]
        };
        let (slower, faster) = (distances(100.0), distances(1000.0));
        for (k, falls) in [(0, 10.0), (1, 100.0)] {
            // Below this the roots' own rounding shows.
            if faster[k] > 1e-9 {
                let ratio = slower[k] / faster[k];
                assert!(
                    (ratio / falls - 1.0).abs() < 0.1,
                    "{what} {k}: {slower:?} {faster:?}"
                );
                checked += 1;
            }
        }
    }
    eprintln!("{checked} falls checked");
    assert!(checked > 100, "{checked}");
}

/// How near the textbook's form and the nearer one come to the mode `name` (of
/// two real roots or two pairs of that name, the farther one), in
/// `tests/data/approximations/<file>.txt`; of the decoupled systems the nearer
/// one is off by less than `share` of what the textbook's is. The rows of docs/dynamics.md are those of each
/// sample's first run case; gives how many the page has.
fn against_the_mode(name: ModeName, file: &str, head: &str, share: f64) -> usize {
    let mut text = format!(
        "# system, full re, full im, reduced re, reduced im, distance, \
         {head} re, {head} im, distance\n",
    );
    let page = volar_testdata::doc_text("docs/dynamics.md");
    let mut in_page = 0;
    for (what, a, vee, bref, unitl) in systems() {
        let ap = mode_approximations(&a);
        let roots = named(&a, vee, bref, unitl);
        let pairs = roots.iter().filter(|(n, _)| *n == name).map(|&(_, full)| {
            let x = approximation_of(&ap, name, full);
            let y = nearer_form_of(&ap, name, full).unwrap();
            (full, x, rel(x, full), y, rel(y, full))
        });
        let Some((full, x, dx, y, dy)) = pairs.max_by(|p, q| p.2.total_cmp(&q.2)) else {
            continue;
        };
        text += &format!(
            "{what}, {:.6e}, {:.6e}, {:.6e}, {:.6e}, {dx:.3e}, {:.6e}, {:.6e}, {dy:.3e}\n",
            full.re, full.im, x.re, x.im, y.re, y.im
        );
        if what.ends_with("APPMAT") && dx > 1e-3 {
            assert!(dy < share * dx, "{what}: {dx} {dy}");
        }
        if what.ends_with("run 1 SYSMAT") {
            let zeta = |e: Eigenvalue| -e.re / e.re.hypot(e.im);
            let row = format!(
                "| {} | {:.4} | {:.4} | {:.4} | {:.1} % | {:.1} % |",
                what.split(' ').next().unwrap(),
                zeta(full),
                zeta(x),
                zeta(y),
                100.0 * dx,
                100.0 * dy
            );
            if !page.contains(&row) {
                eprintln!("not in docs/dynamics.md: {row}");
            }
            in_page += usize::from(page.contains(&row));
        }
    }
    let path = workspace_root().join(format!("tests/data/approximations/{file}.txt"));
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    if GLIBC_MATH {
        assert_eq!(text, want);
    } else {
        assert_eq!(text.lines().count(), want.lines().count());
    }
    in_page
}

/// T3779.
#[test]
fn the_phugoid_with_the_lag_against_the_mode() {
    assert_eq!(
        against_the_mode(ModeName::Phugoid, "phugoid", "with lag", 0.5),
        9
    );
}

/// T3783.
#[test]
fn the_dutch_roll_with_the_roll_against_the_mode() {
    assert_eq!(
        against_the_mode(ModeName::DutchRoll, "dutch-roll", "with roll", 0.6),
        9
    );
}

/// T3783: `dutch_roll_with_roll` equals the roots of its definition, formed with
/// faer, less the spiral; and with a roll rate that settles 100 and 1000 times
/// as fast its distance to the block's own Dutch roll falls 100 times, so that
/// it leaves out what is of second order in the lag.
#[test]
fn the_roll_with_its_lag_is_the_next_term() {
    let mut checked = 0;
    for (what, a, ..) in systems() {
        let (slow, p) = ([je::V, je::R, je::PH], je::P);
        let form = |a: &[[f64; NSYS]; NSYS]| {
            let of = |i: usize, j: usize| a[slow[i]][p] * a[p][slow[j]] / a[p][p];
            let left = Mat::<f64>::from_fn(3, 3, |i, j| f64::from(i == j) + of(i, j) / a[p][p]);
            let right = Mat::<f64>::from_fn(3, 3, |i, j| a[slow[i]][slow[j]] - of(i, j));
            let m = left.partial_piv_lu().inverse() * right;
            let rows: Vec<Vec<f64>> = (0..3)
                .map(|i| (0..3).map(|j| m[(i, j)]).collect())
                .collect();
            without_the_spiral(block_roots(&rows))
        };
        let got = mode_approximations(&a).dutch_roll_with_roll;
        for (g, w) in got.iter().zip(form(&a)) {
            close(&format!("{what} with roll"), *g, w);
        }
        let distance = |s: f64| {
            let mut faster = a;
            faster[p] = faster[p].map(|x| x * s);
            let near = mode_approximations(&faster).dutch_roll_with_roll[0];
            let mut roots = block_roots(&sub(&faster, &[je::V, je::P, je::R, je::PH]));
            // The roll mode is the farthest from zero.
            roots.sort_by(|x, y| x.re.hypot(x.im).total_cmp(&y.re.hypot(y.im)));
            roots.pop();
            rel(near, without_the_spiral(roots)[0])
        };
        let (slower, faster) = (distance(100.0), distance(1000.0));
        if faster > 1e-9 {
            assert!(
                (slower / faster / 100.0 - 1.0).abs() < 0.1,
                "{what}: {slower:e} {faster:e}"
            );
            checked += 1;
        }
    }
    eprintln!("{checked} falls checked");
    assert!(checked > 30, "{checked}");
}

/// Three roots less the real one beside a pair, or less the nearest to zero;
/// sorted as `block_roots` sorts.
fn without_the_spiral(mut roots: Vec<Eigenvalue>) -> Vec<Eigenvalue> {
    let pair = roots.iter().any(|r| r.im != 0.0);
    let size = |r: &Eigenvalue| {
        if pair && r.im != 0.0 {
            f64::INFINITY
        } else {
            r.re.abs()
        }
    };
    let k = (0..3)
        .min_by(|&i, &j| size(&roots[i]).total_cmp(&size(&roots[j])))
        .unwrap();
    roots.remove(k);
    roots.sort_by(|x, y| y.re.total_cmp(&x.re).then(y.im.total_cmp(&x.im)));
    roots
}

/// T3787: docs/dynamics.md, "When a formula will do": over the systems of
/// `volar modes`, how many of each mode's (the farther of two of its name) a
/// form gives within 5 and 20 %, and that those outside are the page's.
#[test]
fn how_often_a_formula_will_do() {
    let page = volar_testdata::doc_text("docs/dynamics.md");
    let own = systems().into_iter().filter(|s| s.0.ends_with(" SYSMAT"));
    let own: Vec<System> = own.collect();
    assert_eq!(own.len(), 39);
    let mut outside = Vec::new();
    for (name, called) in [
        (ModeName::ShortPeriod, "short period"),
        (ModeName::Phugoid, "phugoid"),
        (ModeName::Roll, "roll"),
        (ModeName::Spiral, "spiral"),
        (ModeName::DutchRoll, "Dutch roll"),
    ] {
        let mut off: Vec<[f64; 2]> = Vec::new();
        for (what, a, vee, bref, unitl) in &own {
            let ap = mode_approximations(a);
            let of = named(a, *vee, *bref, *unitl).into_iter();
            let worst = of
                .filter(|(n, _)| *n == name)
                .map(|(_, full)| {
                    let textbook = approximation_of(&ap, name, full);
                    let nearer = nearer_form_of(&ap, name, full).unwrap_or(textbook);
                    [rel(textbook, full), rel(nearer, full)]
                })
                .reduce(|a, b| [a[0].max(b[0]), a[1].max(b[1])]);
            let Some(worst) = worst else { continue };
            if worst[1] > 0.2 {
                outside.push(format!("{} {called}", what.trim_end_matches(" SYSMAT")));
            }
            off.push(worst);
        }
        let within = |k: usize, most: f64| off.iter().filter(|o| o[k] <= most).count();
        let row = format!(
            "| {called} | {} | {} | {} | {} | {} |",
            off.len(),
            within(0, 0.05),
            within(0, 0.2),
            within(1, 0.05),
            within(1, 0.2)
        );
        assert!(page.contains(&row), "not in docs/dynamics.md: {row}");
    }
    assert_eq!(
        outside,
        [
            "bd2 run 7 short period",
            "bdc run 7 short period",
            "bd run 3 phugoid",
            "bd run 4 phugoid",
            "bd run 5 phugoid",
            "bd run 6 phugoid",
            "bd run 7 phugoid",
            "bd2 run 7 phugoid",
            "bdc run 7 phugoid",
            "bd run 2 spiral",
            "bd run 3 spiral",
        ]
    );
}

/// T3796: of two oscillations of one name the one that the closed form is
/// nearest to comes first of them and the rest keeps its order; no order
/// changes where every name has one. The samples have no such case, so the
/// phugoid is called Dutch roll here, before the Dutch roll and after it.
#[test]
fn nearest_first_of_two_with_one_name() {
    let (mut moved, mut stayed) = (0, 0);
    for (what, a, vee, bref, unitl) in systems() {
        let mut modes = eigenmodes(&a, vee, bref, unitl).unwrap();
        for faster_first in [false, true] {
            let size = |m: &volar_dyn::eigen::Mode| m.value.re.hypot(m.value.im);
            modes.sort_by(|x, y| match faster_first {
                true => size(y).total_cmp(&size(x)),
                false => size(x).total_cmp(&size(y)),
            });
            let infos = mode_infos(&modes, vee);
            let of = |infos: &[volar_dyn::ModeInfo], name: ModeName| -> Vec<usize> {
                let all = 0..modes.len();
                all.filter(|&k| infos[k].name == name && modes[k].value.im > 0.0)
                    .collect()
            };
            let (same, names) = nearest_first(modes.clone(), infos.clone(), &a);
            assert_eq!((&same, &names), (&modes, &infos), "{what}");

            let (slow, dutch) = (
                of(&infos, ModeName::Phugoid),
                of(&infos, ModeName::DutchRoll),
            );
            let ([slow], [dutch]) = (&slow[..], &dutch[..]) else {
                continue;
            };
            let mut called = infos.clone();
            for i in called.iter_mut().filter(|i| i.name == ModeName::Phugoid) {
                i.name = ModeName::DutchRoll;
            }
            let (got, names) = nearest_first(modes.clone(), called.clone(), &a);
            let ap = mode_approximations(&a);
            let off = |k: usize| {
                let full = modes[k].value;
                rel(
                    nearer_form_of(&ap, ModeName::DutchRoll, full).unwrap(),
                    full,
                )
            };
            assert!(
                off(*dutch) < off(*slow),
                "{what}: {} {}",
                off(*dutch),
                off(*slow)
            );
            // By hand: the Dutch roll's half goes where the name stood first.
            let first = called.iter().position(|i| i.name == ModeName::DutchRoll);
            let mut want: Vec<usize> = (0..modes.len()).filter(|k| k != dutch).collect();
            want.insert(first.unwrap(), *dutch);
            for (at, &k) in want.iter().enumerate() {
                assert_eq!(got[at], modes[k], "{what}");
                assert_eq!(names[at], called[k], "{what}");
            }
            if first == Some(*dutch) {
                stayed += 1;
            } else {
                moved += 1;
            }
        }
    }
    assert!(moved > 30 && stayed > 30, "{moved} {stayed}");
}
