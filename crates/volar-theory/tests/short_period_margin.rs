//! T468, T2673 and T3025: the short period and the phugoid of the wing-tail pair of
//! T416 against its static margin.
//!
//! T416's wing (AR 6, span 2 m, chord c = 1/3 m) and tail (chord 0.45 c, AR
//! 5.3) at tail arm 4 c, 0.6 c above the wing, with an all-moving tail and a
//! mass table whose nose weight sets the CG, trimmed in level flight at
//! 20 m/s in free air. The short period among the modes of SYSMAT's 12-state
//! system against Etkin and Reid's two degrees of freedom (alpha and q,
//! *Dynamics of Flight*, 3rd ed., section 6.3) from the lattice's own
//! `CL_α`, `CL_q`, `Cm_α`, `Cm_q` and `CD`.
//!
//! Findings, at static margins of 31.2%, 21.1% and 11.0% of the chord:
//! - The mode slows down and damps more as the margin shrinks: 6.80, 6.20
//!   and 5.45 rad/s, damping ratio 0.669, 0.728 and 0.821.
//! - The approximation is 2.1% high in frequency and 0.03% to 0.3% in
//!   damping ratio (the row's 5% holds).
//! - The frequency is high because SYSMAT also carries AVL's apparent mass
//!   (0.231 kg on 7.2) and inertia (0.043 kg m² on about 2.6). With them
//!   in the formula it is 0.3% to 0.4% low, more at the smaller margins,
//!   where the mode is slow enough for the speed and the pitch angle to
//!   take a small part.
//!
//! The phugoid of the same three trims (T2673), with a parasite drag `CDp`
//! of 0, 0.02 and 0.05, against Lanchester's `ω = √2 g/V` and Etkin and
//! Reid's two degrees of freedom of speed and pitch angle at a fixed angle
//! of attack, which has the same `ω` and `ζ = CD/(√2 CL)`:
//! - The mode is slower than Lanchester's 0.694 rad/s by 22%, 28% and 40%,
//!   more as the margin shrinks: 0.544, 0.500 and 0.418 rad/s at `CDp` 0
//!   and at most 0.4% slower at 0.05.
//! - The fixed angle of attack is what fails. On the curved path the
//!   airplane pitches, and `Cm_q`'s moment takes a change of alpha to
//!   balance. That multiplies `ω²` by the static margin over the manoeuvre
//!   margin (`static margin - Cm_q ρ S c/(4m)`: 53.3%, 42.0% and 31.0%).
//!   With it the frequency is 0.4% to 2.4% low.
//! - The damping ratio follows the drag, but is not the formula's: -0.010,
//!   -0.009 and 0.003 at `CDp` 0 (0.016 by the formula, so the mode grows
//!   slowly at the two larger margins), 0.031 to 0.057 at 0.02 (0.049) and
//!   0.094 to 0.138 at 0.05 (0.098).
//!
//! Where that damping ratio comes from (T3025), at the 31% margin without
//! parasite drag, 0.027 under the formula:
//! - On the curved path the angle of attack is lower where the airplane
//!   pitches up (`Cm_q` against `Cm_α`), so the path is steeper than the pitch
//!   angle: +0.036. The drag there is lower too (`CD_α`): -0.018.
//! - The pitch rate comes after the lift that turns the path: by the time that
//!   change of alpha takes, -0.023, and by the time the inertia in pitch takes
//!   (the short period's lag), -0.030.
//! - The formula's own drag over the slower mode adds 0.005, the drag of the
//!   pitch rate 0.002. The six leave 0.0007 at any of the margins, 3% to 5.2% of
//!   the gap; the apparent mass is worth 0.0006 or less.
//! - The path's part grows fastest as the margin shrinks (+0.071 at 11%), which
//!   is why that mode damps more. With all of them taken out of SYSMAT's
//!   inputs the mode is the formula's, to 4e-6.

use std::path::Path;

use volar_aero::{
    OperatingPoint, References, Solution, force_derivatives, moment_derivatives, references, solve,
    stability_rates, vinfab,
};
use volar_dyn::names::{phugoid, short_period};
use volar_dyn::sysmat::{NSYS, ip};
use volar_dyn::{SysInputs, eigenmodes, sysmat};
use volar_geom::Vec3;
use volar_geom::apparent::{ApparentMass, apparent_mass};
use volar_geom::mesh::Mesh;
use volar_io::avl::{AvlFile, parse_avl};
use volar_io::mass::parse_mass;

/// Wing chord (T416: AR 6, span 2).
const C: f64 = 2.0 / 6.0;
const TAIL_CHORD: f64 = 0.15;
const TAIL_SEMISPAN: f64 = 0.4;
/// Tail arm between the quarter chords and tail height, wing chords.
const ARM: f64 = 4.0;
const HEIGHT: f64 = 0.6;
/// Flight speed, m/s.
const VEE: f64 = 20.0;

/// The airplane's masses: a nose weight at `x_nose`, the wing and the tail.
fn mass_table(x_nose: f64) -> String {
    format!(
        "Lunit = 1.0 m
Munit = 1.0 kg
Tunit = 1.0 s
g = 9.81
rho = 1.225
# mass x y z Ixx Iyy Izz
3.0 {x_nose} 0.0 0.0 0.0 0.01 0.01 ! nose
1.0 0.45 0.0 0.0 0.02 2.0 2.0 ! fuselage
3.0 0.15 0.0 0.0 1.0 0.03 1.03 ! wing
0.2 1.4 0.0 0.2 0.01 0.0004 0.0104 ! tail
"
    )
}

/// The pair of T416 with an all-moving tail (`elevator`), moments about `cg`.
fn pair(cg: [f64; 3]) -> (AvlFile, Mesh) {
    let xt = C / 4.0 + ARM * C - TAIL_CHORD / 4.0;
    let z = HEIGHT * C;
    let text = format!(
        "WT\n0.0\n0 0 0.0\n{} {C} 2.0\n{} {} {}\n\
         SURFACE\nWing\n8 1.0 32 1.0\nYDUPLICATE\n0.0\n\
         SECTION\n0.0 0.0 0.0 {C} 0.0\nSECTION\n0.0 1.0 0.0 {C} 0.0\n\
         SURFACE\nTail\n6 1.0 12 1.0\nYDUPLICATE\n0.0\n\
         SECTION\n{xt} 0.0 {z} {TAIL_CHORD} 0.0\nCONTROL\nelevator 1.0 0.0 0 1 0 1.0\n\
         SECTION\n{xt} {TAIL_SEMISPAN} {z} {TAIL_CHORD} 0.0\nCONTROL\nelevator 1.0 0.0 0 1 0 1.0\n",
        2.0 * C,
        cg[0],
        cg[1],
        cg[2],
    );
    let f = parse_avl(&text).unwrap();
    let mesh = Mesh::from_avl(&f, Path::new("."), false).unwrap();
    (f, mesh)
}

/// The pair trimmed to `cl` with no pitching moment, by Newton steps in
/// `(alpha, elevator)`.
fn trimmed(f: &AvlFile, mesh: &Mesh, cl: f64, cdref: f64) -> (OperatingPoint, Solution) {
    let mut op = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![0.0],
        mach: 0.0,
        xyz_ref: f.header.xyz_ref,
        cdref,
    };
    let residual = |s: &Solution| [s.totals.loads.cl - cl, s.totals.loads.cm.y];
    for _ in 0..8 {
        let s = solve(f, mesh, &op, &[]).unwrap();
        let r = residual(&s);
        if r[0].abs() < 1e-12 && r[1].abs() < 1e-12 {
            return (op, s);
        }
        let (da, de) = (1e-4, 1e-2);
        let mut at = op.clone();
        at.alpha += da;
        let ra = residual(&solve(f, mesh, &at, &[]).unwrap());
        let mut at = op.clone();
        at.delcon[0] += de;
        let re = residual(&solve(f, mesh, &at, &[]).unwrap());
        let (a, c) = ((ra[0] - r[0]) / da, (ra[1] - r[1]) / da);
        let (b, d) = ((re[0] - r[0]) / de, (re[1] - r[1]) / de);
        let det = a * d - b * c;
        op.alpha -= (d * r[0] - b * r[1]) / det;
        op.delcon[0] -= (a * r[1] - c * r[0]) / det;
    }
    panic!("no trim");
}

/// Frequency `|λ|` and damping ratio of a complex pair from the trace and
/// determinant of its 2 by 2 matrix.
fn pair_of(trace: f64, det: f64) -> [f64; 2] {
    assert!(trace * trace < 4.0 * det, "no oscillation");
    [det.sqrt(), -trace / (2.0 * det.sqrt())]
}

/// Level flight at `VEE`: the masses, the trimmed solution and SYSMAT's
/// 12-state system.
struct Level {
    m: f64,
    inertia: [[f64; 3]; 3],
    rho: f64,
    g: f64,
    qs: f64,
    refs: References,
    op: OperatingPoint,
    s: Solution,
    app: ApparentMass,
    inputs: SysInputs,
    a: [[f64; NSYS]; NSYS],
}

/// The pair with its nose weight at `x_nose` and the parasite drag `cdref`.
fn level(x_nose: f64, cdref: f64) -> Level {
    let file = parse_mass(&mass_table(x_nose));
    assert!(file.warnings.is_empty(), "{:?}", file.warnings);
    let p = file.properties().unwrap();
    let (m, inertia) = (p.mass, p.tensor());
    let (rho, g) = (file.density.value, file.gravity.value);
    let (f, mesh) = pair(p.cg);
    let refs = references(&f.header);
    let qs = 0.5 * rho * VEE * VEE * refs.sref;
    let cl = m * g / qs;
    let (op, s) = trimmed(&f, &mesh, cl, cdref);
    let app = apparent_mass(&mesh, 1.0);

    // VOLAR's full mode: SYSMAT's 12-state system in level flight.
    let mut parval = [0.0; ip::TOT];
    parval[ip::ALFA] = op.alpha.to_degrees();
    parval[ip::THE] = op.alpha.to_degrees();
    parval[ip::VEE] = VEE;
    parval[ip::RHO] = rho;
    parval[ip::GEE] = g;
    parval[ip::MASS] = m;
    for (k, (i, j)) in [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0)]
        .into_iter()
        .enumerate()
    {
        parval[ip::IXX + k] = inertia[i][j];
    }
    parval[ip::XCG..ip::XCG + 3].copy_from_slice(&p.cg);
    let v3 = |x: Vec3| [x.x, x.y, x.z];
    let t = &s.totals;
    let inputs = SysInputs {
        parval,
        unitl: 1.0,
        sref: refs.sref,
        cref: refs.cref,
        bref: refs.bref,
        amass: app.mass,
        ainer: app.inertia,
        vinf: v3(s.flow.vinf),
        wrot: v3(s.flow.wrot),
        cftot: v3(t.loads.cf),
        cmtot: v3(t.loads.cm),
        cftot_u: std::array::from_fn(|u| v3(t.derivs.u[u].cf)),
        cmtot_u: std::array::from_fn(|u| v3(t.derivs.u[u].cm)),
        cftot_d: t.derivs.d.iter().map(|d| v3(d.cf)).collect(),
        cmtot_d: t.derivs.d.iter().map(|d| v3(d.cm)).collect(),
    };
    let a = sysmat(&inputs).unwrap().a;
    Level {
        m,
        inertia,
        rho,
        g,
        qs,
        refs,
        op,
        s,
        app,
        inputs,
        a,
    }
}

#[test]
fn short_period_against_the_static_margin() {
    // (nose weight x, [static margin, ωn rad/s and ζ of the full mode, of the
    // two degrees of freedom, and of those with the apparent mass])
    let cases = [
        (
            -0.12,
            [0.3118, 6.79665, 0.66858, 6.94039, 0.66877, 6.77713, 0.66805],
        ),
        (
            -0.04,
            [0.2111, 6.19899, 0.72788, 6.32707, 0.72883, 6.17630, 0.72804],
        ),
        (
            0.04,
            [0.1105, 5.45106, 0.82066, 5.56244, 0.82317, 5.42847, 0.82226],
        ),
    ];
    println!("margin   mode wn, zeta     two DOF wn, zeta   with apparent mass");
    let mut last: Option<[f64; 2]> = None;
    for (x_nose, want) in cases {
        let Level {
            m,
            inertia,
            rho,
            qs,
            refs,
            op,
            s,
            app,
            a,
            ..
        } = level(x_nose, 0.0);
        let t = &s.totals;
        let modes = eigenmodes(&a, VEE, refs.bref, 1.0).unwrap();
        let k = short_period(&modes, VEE).expect("a short period");
        let l = modes[k].value;
        let wn = l.re.hypot(l.im);
        let full = [wn, -l.re / wn];

        // Etkin and Reid's two degrees of freedom, alpha and q.
        let rates = stability_rates(Vec3::ZERO, op.alpha, -1.0);
        let v = vinfab(op.alpha, 0.0);
        let fd = force_derivatives(t, &v, &rates, refs);
        let md = moment_derivatives(t, &v, &rates, op.alpha, -1.0, refs);
        let half = refs.cref / (2.0 * VEE);
        let two_dof = |mz: f64, iy: f64| {
            let za = -qs * (fd.cl.alpha + t.loads.cd) / (mz * VEE);
            let zq = (m * VEE - qs * fd.cl.q * half) / (mz * VEE);
            let ma = qs * refs.cref * md.cm.alpha / iy;
            let mq = qs * refs.cref * md.cm.q * half / iy;
            pair_of(za + mq, za * mq - zq * ma)
        };
        let plain = two_dof(m, inertia[1][1]);
        let with_app = two_dof(
            m + rho * app.mass[2][2],
            inertia[1][1] + rho * app.inertia[1][1],
        );
        let margin = -md.cm.alpha / fd.cl.alpha;
        println!(
            "{margin:.4}   {:.4} {:.4}     {:.4} {:.4}      {:.4} {:.4}",
            full[0], full[1], plain[0], plain[1], with_app[0], with_app[1]
        );
        let got = [
            vec![margin],
            full.to_vec(),
            plain.to_vec(),
            with_app.to_vec(),
        ]
        .concat();
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-4, "{x_nose}: {got:?}");
        }
        for i in 0..2 {
            // The row's 5%, and what is left with the apparent mass.
            assert!((plain[i] / full[i] - 1.0).abs() < 0.05, "{x_nose}: {got:?}");
            assert!(
                (with_app[i] / full[i] - 1.0).abs() < 5e-3,
                "{x_nose}: {got:?}"
            );
        }
        // A smaller margin gives a slower mode with more damping.
        if let Some([wn, zeta]) = last {
            assert!(full[0] < wn && full[1] > zeta, "{x_nose}: {got:?}");
        }
        last = Some(full);
        // The apparent mass and inertia of the findings.
        assert!((rho * app.mass[2][2] - 0.23112).abs() < 1e-5);
        assert!((rho * app.inertia[1][1] - 0.04294).abs() < 1e-5);
        assert!((m - 7.2).abs() < 1e-12);
    }
}

/// T2673: the slow mode of the same three trims.
#[test]
fn phugoid_against_the_static_margin() {
    // (CDp, nose weight x, [ωn rad/s and ζ of the full mode, ζ of speed and
    // pitch angle alone, manoeuvre margin])
    let cases = [
        (0.0, -0.12, [0.54359, -0.01038, 0.01628, 0.53265]),
        (0.0, -0.04, [0.49990, -0.00918, 0.01621, 0.42037]),
        (0.0, 0.04, [0.41765, 0.00254, 0.01626, 0.30992]),
        (0.02, -0.12, [0.54303, 0.03119, 0.04899, 0.53265]),
        (0.02, -0.04, [0.49930, 0.03598, 0.04892, 0.42037]),
        (0.02, 0.04, [0.41702, 0.05660, 0.04897, 0.30992]),
        (0.05, -0.12, [0.54220, 0.09371, 0.09804, 0.53265]),
        (0.05, -0.04, [0.49840, 0.10393, 0.09797, 0.42037]),
        (0.05, 0.04, [0.41608, 0.13798, 0.09802, 0.30992]),
    ];
    println!("CDp    margin   mode wn, zeta      Lanchester wn, zeta   with the margins wn");
    let mut last = f64::INFINITY;
    for (cdref, x_nose, want) in cases {
        let Level {
            m,
            rho,
            g,
            qs,
            refs,
            op,
            s,
            a,
            ..
        } = level(x_nose, cdref);
        let t = &s.totals;
        let modes = eigenmodes(&a, VEE, refs.bref, 1.0).unwrap();
        let l = modes[phugoid(&modes, VEE).expect("a phugoid")].value;
        let wn = l.re.hypot(l.im);
        let full = [wn, -l.re / wn];

        // Etkin and Reid's speed and pitch angle at a fixed angle of attack:
        // the lift balances the weight's turn, the drag alone damps.
        let xu = -2.0 * qs * t.loads.cd / (m * VEE);
        let zu = -2.0 * qs * t.loads.cl / (m * VEE);
        let two = pair_of(xu, -g * zu / VEE);
        let lanchester = 2f64.sqrt() * g / VEE;
        assert!((two[0] / lanchester - 1.0).abs() < 1e-12);
        assert!((two[1] / (t.loads.cd / (2f64.sqrt() * t.loads.cl)) - 1.0).abs() < 1e-12);

        // Pitching along the path takes `Cm_q`'s moment, which only a change
        // of alpha balances: the smaller the margin, the larger the change.
        let rates = stability_rates(Vec3::ZERO, op.alpha, -1.0);
        let v = vinfab(op.alpha, 0.0);
        let fd = force_derivatives(t, &v, &rates, refs);
        let md = moment_derivatives(t, &v, &rates, op.alpha, -1.0, refs);
        let margin = -md.cm.alpha / fd.cl.alpha;
        let manoeuvre = margin - md.cm.q * rho * refs.sref * refs.cref / (4.0 * m);
        let with_margins = lanchester * (margin / manoeuvre).sqrt();
        println!(
            "{cdref:.2}   {margin:.4}   {:.5} {:.5}   {:.5} {:.5}   {with_margins:.5}",
            full[0], full[1], two[0], two[1]
        );
        let got = [full[0], full[1], two[1], manoeuvre];
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-4, "{cdref} {x_nose}: {got:?}");
        }
        // The gap to Lanchester falls as the margin grows (each CDp starts
        // with the largest), and the drag hardly moves the frequency.
        let gap = 1.0 - full[0] / lanchester;
        assert!((0.21..0.41).contains(&gap), "{cdref} {x_nose}: {gap}");
        if x_nose > -0.12 {
            assert!(gap > last + 0.05, "{cdref} {x_nose}: {gap} after {last}");
        }
        last = gap;
        // The two margins account for all but 2.5% of the frequency.
        let left = full[0] / with_margins - 1.0;
        assert!((0.0..0.025).contains(&left), "{cdref} {x_nose}: {left}");
        // Without parasite drag the mode of the two larger margins grows,
        // which the formula cannot show.
        assert!(two[1] > 0.0);
        assert_eq!(full[1] < 0.0, cdref == 0.0 && x_nose < 0.0, "{got:?}");
    }
}

/// What the phugoid's formula leaves out, taken out of SYSMAT's inputs.
#[derive(Clone, Copy)]
enum Off {
    /// The apparent mass and inertia.
    ApparentMass,
    /// The inertia in pitch: what makes the short period lag.
    PitchInertia,
    /// The moments of a pitch rate, `Cm_q`.
    PitchDamping,
    /// The forces of a pitch rate, `CL_q` and `CD_q`.
    PitchForces,
    /// `CD_α`.
    DragSlope,
}

fn without(level: &Level, off: &[Off]) -> SysInputs {
    let mut x = level.inputs.clone();
    let (sin, cos) = level.op.alpha.sin_cos();
    // The wind's direction and its derivative by alpha.
    let (v, up) = ([cos, 0.0, sin], [-sin, 0.0, cos]);
    for off in off {
        match off {
            Off::ApparentMass => {
                x.amass = [[0.0; 3]; 3];
                x.ainer = [[0.0; 3]; 3];
            }
            // Not zero, or SYSMAT has no pitching motion.
            Off::PitchInertia => {
                x.parval[ip::IXX + 1] *= 1e-6;
                x.ainer = [[0.0; 3]; 3];
            }
            Off::PitchDamping => x.cmtot_u[4] = [0.0; 3],
            Off::PitchForces => x.cftot_u[4] = [0.0; 3],
            Off::DragSlope => {
                let mut cd_a = 0.0;
                for k in 0..3 {
                    cd_a += x.cftot[k] * up[k];
                    cd_a += (0..3).map(|u| x.cftot_u[u][k] * up[u]).sum::<f64>() * v[k];
                }
                for (slope, up) in x.cftot_u.iter_mut().zip(up) {
                    for (slope, v) in slope.iter_mut().zip(v) {
                        *slope -= cd_a * up * v;
                    }
                }
            }
        }
    }
    x
}

/// T3025: where the damping of the same phugoids comes from.
#[test]
fn what_the_phugoids_formula_leaves_out() {
    use Off::{ApparentMass, DragSlope, PitchDamping, PitchForces, PitchInertia};
    // (CDp, nose weight x, [ζ less the formula's, and the six parts of it])
    let cases = [
        (
            0.0,
            -0.12,
            [
                -0.02666, 0.0045, 0.03642, -0.01785, -0.02276, -0.02978, 0.0021,
            ],
        ),
        (
            0.0,
            -0.04,
            [
                -0.02539, 0.00629, 0.04685, -0.02314, -0.02487, -0.03308, 0.00189,
            ],
        ),
        (
            0.0,
            0.04,
            [
                -0.01372, 0.01075, 0.07127, -0.03547, -0.02657, -0.03596, 0.00154,
            ],
        ),
        (
            0.05,
            -0.12,
            [
                -0.00434, 0.02739, 0.03633, -0.0178, -0.0226, -0.02989, 0.00209,
            ],
        ),
        (
            0.05,
            -0.04,
            [
                0.00595, 0.03838, 0.04671, -0.02307, -0.02466, -0.03315, 0.00188,
            ],
        ),
        (
            0.05,
            0.04,
            [
                0.03995, 0.0654, 0.071, -0.03533, -0.02629, -0.03595, 0.00154,
            ],
        ),
    ];
    println!("CDp    nose x    gap    slower   path    CD_a    late q  inertia  CD_q     left");
    for (cdref, x_nose, want) in cases {
        let at = level(x_nose, cdref);
        // `[ωn, 2 ζ ωn]` of the phugoid with these inputs off.
        let mode = |off: &[Off]| {
            let a = sysmat(&without(&at, off)).unwrap().a;
            let modes = eigenmodes(&a, VEE, at.refs.bref, 1.0).unwrap();
            let l = modes[phugoid(&modes, VEE).expect("a phugoid")].value;
            [l.re.hypot(l.im), -2.0 * l.re]
        };
        let [wn, damping] = mode(&[]);
        let (qs, refs, op) = (at.qs, at.refs, &at.op);
        let t = &at.s.totals;
        let (cl, cd) = (t.loads.cl, t.loads.cd);
        let lanchester = 2f64.sqrt() * at.g / VEE;
        // The drag's own: the formula's `2 ζ ω`.
        let drag = 2.0 * qs * cd / (at.m * VEE);

        // With everything off the mode is Lanchester's, damped by the drag.
        let all = [
            ApparentMass,
            PitchInertia,
            PitchDamping,
            PitchForces,
            DragSlope,
        ];
        let bare = mode(&all);
        assert!((bare[0] / lanchester - 1.0).abs() < 1e-7, "{bare:?}");
        assert!((bare[1] / drag - 1.0).abs() < 1e-5, "{bare:?} {drag}");

        let rates = stability_rates(Vec3::ZERO, op.alpha, -1.0);
        let v = vinfab(op.alpha, 0.0);
        let fd = force_derivatives(t, &v, &rates, refs);
        let md = moment_derivatives(t, &v, &rates, op.alpha, -1.0, refs);
        let half = refs.cref / (2.0 * VEE);
        let mz = at.m + at.rho * at.app.mass[2][2];
        let iy = at.inertia[1][1] + at.rho * at.app.inertia[1][1];
        // In a steady turn of the path at the rate q the angle of attack is
        // `k q` lower; a pitching acceleration takes `1/ma` of it more.
        let k = md.cm.q * half / md.cm.alpha;
        let ma = -qs * refs.cref * md.cm.alpha / iy;
        // The path's turn per angle of attack and per pitch rate, and with
        // them how much more the path turns than q of the fixed angle.
        let la = qs * (fd.cl.alpha + cd) / (mz * VEE);
        let turn = 1.0 + la * k - qs * fd.cl.q * half / (mz * VEE);
        let w2 = wn * wn;
        let parts = [
            // The formula's drag over a slower mode.
            drag / wn - drag / lanchester,
            // The path is steeper than the pitch angle by `k q`: the weight
            // along it damps.
            w2 * k / wn,
            // The drag at that lower angle of attack.
            -w2 * k * fd.cd.alpha / cl / wn,
            // The pitch rate comes late by the time of the change of alpha...
            -w2 * k / turn / wn,
            // ... and by the time the inertia in pitch takes.
            -w2 * la / ma / turn / wn,
            // The drag of the pitch rate.
            w2 * fd.cd.q * half / cl / wn,
        ]
        .map(|p| 0.5 * p);
        let gap = 0.5 * (damping / wn - drag / lanchester);
        let sum: f64 = parts.iter().sum();
        print!("{cdref:.2}   {x_nose:>5}  {gap:.5}");
        parts.iter().for_each(|p| print!(" {p:.5}"));
        println!("  {:.5}", gap - sum);
        let got: Vec<f64> = std::iter::once(gap).chain(parts).collect();
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-5, "{cdref} {x_nose}: {got:?}");
        }
        // What is left, of terms of higher order.
        let sums = format!("{cdref} {x_nose}: {sum} {gap}");
        assert!((gap - sum).abs() < 8e-4, "{sums}");
        assert!((sum / gap - 1.0).abs() < 0.053, "{sums}");

        // The two parts that one input alone holds, by taking it out.
        for (off, part) in [(DragSlope, parts[2]), (PitchInertia, parts[4])] {
            let change = (damping - mode(&[off])[1]) / (2.0 * wn);
            assert!((change / part - 1.0).abs() < 0.05, "{change} {part}");
        }
        // The apparent mass alone hardly matters.
        let change = (damping - mode(&[ApparentMass])[1]) / (2.0 * wn);
        println!("  apparent mass {change:.5}");
        assert!(change.abs() < 1e-3);
    }
}
