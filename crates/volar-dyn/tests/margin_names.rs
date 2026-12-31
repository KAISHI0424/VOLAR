//! T3832: the name of the mode that crosses in `volar modes --margins`
//! (`StabilityMargin::mode`), for plane, bd's cases and b737 down to nothing
//! and up to three times each derivative.
//!
//! - Each crossing mode has the name that `mode_infos` gives it among AVL's own
//!   list of modes (`eigenmodes`) a little before and past the crossing (0.001 to
//!   0.03 of the value), and it is the mode that changes sides.
//! - It is the name that `locus_crossings` gives the same place.
//! - plane: the phugoid with `Cm_q`, the spiral with `Cl_r` and `Cn_v`.
//! - A name reads back from its label.

mod common;

use common::inputs_of;
use volar_dyn::eigen::{Derivative, eigenmodes};
use volar_dyn::listing::{MarginRow, margin_rows, margin_scales};
use volar_dyn::locus::locus_crossings;
use volar_dyn::names::{ModeName, mode_infos};
use volar_dyn::sysmat::{SysInputs, ip, sysmat};
use volar_testdata::sys_dump;

fn scaled(inp: &SysInputs, d: Derivative, s: f64) -> SysInputs {
    let mut p = inp.clone();
    let t = if d.moment {
        &mut p.cmtot_u
    } else {
        &mut p.cftot_u
    };
    t[d.component][d.axis] *= s;
    p
}

/// The name and real part of the mode nearest to `i w` in AVL's list.
fn nearest(p: &SysInputs, w: f64) -> (ModeName, f64) {
    let vee = p.parval[ip::VEE];
    let modes = eigenmodes(&sysmat(p).unwrap().a, vee, p.bref, p.unitl).unwrap();
    let infos = mode_infos(&modes, vee);
    let far = |k: usize| modes[k].value.re.hypot(modes[k].value.im - w);
    let k = (0..modes.len())
        .min_by(|&a, &b| far(a).total_cmp(&far(b)))
        .unwrap();
    (infos[k].name, modes[k].value.re)
}

fn rows(inp: &SysInputs, range: (f64, f64)) -> Vec<MarginRow> {
    margin_rows(inp, &margin_scales(range)).unwrap()
}

#[test]
fn the_name_is_that_of_the_mode_that_crosses() {
    let mut seen: Vec<(String, usize)> = Vec::new();
    for sample in ["plane", "bd", "b737"] {
        for dump in sys_dump(sample).unwrap() {
            let inp = inputs_of(&dump.state);
            for range in [(1.0, 0.0), (1.0, 3.0)] {
                let way = f64::signum(range.1 - range.0);
                for (d, r) in Derivative::all().into_iter().zip(rows(&inp, range)) {
                    let Some(m) = r.margin else { continue };
                    let at = format!("{sample} {range:?} {} at {}", r.derivative, m.scale);
                    let name = m.mode.unwrap_or_else(|| panic!("no name: {at}"));
                    let sides = |h: f64| {
                        [-h, h].map(|h| nearest(&scaled(&inp, d, m.scale + h), m.frequency))
                    };
                    // AVL's list leaves out a mode as slow as the spiral next to
                    // its crossing: as far from there as it takes to be in it.
                    let steps = [1e-3, 3e-3, 1e-2, 3e-2].map(|h| h * way);
                    let h = steps.into_iter().find(|&h| {
                        let [a, b] = sides(h);
                        a.1 * b.1 < 0.0
                    });
                    let h = h.unwrap_or_else(|| panic!("{at}: {:?}", sides(1e-2)));
                    let [(before, a), (past, b)] = sides(h);
                    assert_eq!((before, past), (name, name), "{at}");
                    assert!(a < 0.0 || b < 0.0, "{at}: {a} to {b}");
                    assert_eq!(b > 0.0, m.destabilizing, "{at}");

                    let system = |s: f64| {
                        let p = scaled(&inp, d, s);
                        Ok((sysmat(&p).unwrap().a, p))
                    };
                    let around = [m.scale - h, m.scale + h];
                    let crossings = locus_crossings(&around, system).unwrap();
                    assert_eq!(crossings.len(), 1, "{at}");
                    assert_eq!(crossings[0].name, Some(name), "{at}");

                    let key = name.label().to_string();
                    match seen.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, n)) => *n += 1,
                        None => seen.push((key, 1)),
                    }
                }
            }
        }
    }
    println!("{seen:?}");
    let count = |n: ModeName| {
        let of = seen.iter().find(|(k, _)| k == n.label());
        of.map_or(0, |(_, n)| *n)
    };
    for name in [ModeName::Phugoid, ModeName::Spiral, ModeName::DutchRoll] {
        assert!(count(name) > 5, "{seen:?}");
    }
}

#[test]
fn planes_phugoid_and_spiral() {
    let inp = inputs_of(&sys_dump("plane").unwrap()[0].state);
    let down = rows(&inp, (1.0, 0.0));
    let of = |name: &str| {
        let row = down.iter().find(|r| r.derivative == name).unwrap();
        row.margin.unwrap().mode
    };
    assert_eq!(of("Cm_q"), Some(ModeName::Phugoid));
    assert_eq!(of("Cl_r"), Some(ModeName::Spiral));
    assert_eq!(of("Cn_v"), Some(ModeName::Spiral));
}

#[test]
fn a_label_reads_back() {
    use ModeName::*;
    for name in [
        ShortPeriod,
        Phugoid,
        DutchRoll,
        Roll,
        Spiral,
        RollSpiral,
        Filter,
        Servo,
    ] {
        assert_eq!(ModeName::from_label(name.label()), Some(name));
    }
    for text in ["", "Phugoid", "dutch roll", "short_period", "spiral "] {
        assert_eq!(ModeName::from_label(text), None, "{text:?}");
    }
}
