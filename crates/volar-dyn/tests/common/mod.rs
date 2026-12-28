//! Shared helpers of the volar-dyn tests that read AVL's mode listings:
//! SYSMAT's inputs from a `sys.txt` state and the listings of the
//! reference session logs.

#![allow(dead_code)]

pub mod loops;

use volar_dyn::eigen::{Complex, Eigenvalue, Mode};
use volar_dyn::sysmat::{NSYS, SysInputs, je};
use volar_testdata::{SysState, outputs_dir};

/// SYSMAT's inputs from a state of a `sys.txt` dump.
pub fn inputs_of(st: &SysState) -> SysInputs {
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

/// One run case's listing in a log: its number, title bytes, the text
/// (from the blank line before "Run case" to the last mode's psi line)
/// and AVL's printed modes.
pub struct Listed {
    pub ir: usize,
    pub title: Vec<u8>,
    pub text: String,
    pub modes: Vec<Mode>,
}

/// The order the listing prints the states in: (label, state) by line.
pub const ROWS: [[usize; 3]; 4] = [
    [je::U, je::V, je::X],
    [je::W, je::P, je::Y],
    [je::Q, je::R, je::Z],
    [je::TH, je::PH, je::PS],
];

pub fn listings(log: &str) -> Vec<Listed> {
    let lines: Vec<&str> = log.split_inclusive('\n').collect();
    let mut out = Vec::new();
    for (k, l) in lines.iter().enumerate() {
        let Some(rest) = l.strip_prefix(" Run case") else {
            continue;
        };
        if !lines.get(k + 2).is_some_and(|n| n.starts_with("  mode")) {
            continue;
        }
        let ir: usize = rest[..3].trim().parse().unwrap();
        let title = rest[6..].trim_end_matches('\n').as_bytes().to_vec();
        let mut end = k + 1;
        let mut modes = Vec::new();
        while end + 5 < lines.len() + 1
            && lines.get(end + 1).is_some_and(|m| m.starts_with("  mode"))
        {
            let head: Vec<&str> = lines[end + 1]
                .split(':')
                .nth(1)
                .unwrap()
                .split_whitespace()
                .collect();
            let value = Eigenvalue {
                re: head[0].parse().unwrap(),
                im: head[1].parse().unwrap(),
            };
            let mut vector = [Complex { re: 0.0, im: 0.0 }; NSYS];
            for (r, row) in ROWS.iter().enumerate() {
                let parts: Vec<&str> = lines[end + 2 + r].split(':').collect();
                for (c, &j) in row.iter().enumerate() {
                    let t: Vec<&str> = parts[c + 1].split_whitespace().collect();
                    vector[j] = Complex {
                        re: t[0].parse().unwrap(),
                        im: t[1].parse().unwrap(),
                    };
                }
            }
            modes.push(Mode { value, vector });
            end += 6;
        }
        out.push(Listed {
            ir,
            title,
            text: lines[k - 1..end].concat(),
            modes,
        });
    }
    out
}

pub fn logged(name: &str) -> Vec<Listed> {
    let log = std::fs::read_to_string(outputs_dir().join(name).join("avl.log"))
        .unwrap()
        .replace("\r\n", "\n");
    listings(&log)
}

/// The half unit of the last printed digit of `v` in column `c` (F11.4
/// for the first two, G12.4 for the third).
pub fn printed_half_unit(v: f64, c: usize) -> f64 {
    if c < 2 || v == 0.0 {
        5e-5
    } else {
        5e-5 * 10f64.powf(v.abs().log10().floor() + 1.0)
    }
}
