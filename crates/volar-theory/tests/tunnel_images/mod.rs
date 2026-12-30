//! The elliptic wing (AR 6, span 2, incidence 2 degrees) in a closed
//! rectangular tunnel built from explicit image wings: AVL's lattice and the
//! lifting line's images, for `tunnel_rect_3d.rs` (T478) and
//! `tunnel_delta_span.rs` (T2005).

use std::f64::consts::PI;
use std::path::Path;

use volar_aero::{OperatingPoint, solve};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_theory::analytic::{lifting_line_downwash, lifting_line_load};
use volar_theory::wings::EllipticWing;

pub const AR: f64 = 6.0;

pub fn ellipse(eta: f64) -> f64 {
    (1.0 - eta * eta).max(0.0).sqrt()
}

/// The wing (incidence 2°, half wing with y symmetry) and its images:
/// columns 0..=`cols` at y = jB (full wings for j ≥ 1), rows ±`rows` at
/// z = kH with incidence (−1)^k · 2°.
pub fn text(width: f64, height: f64, cols: i32, rows: i32, intervals: usize, nc: u32) -> String {
    let w = EllipticWing {
        aspect_ratio: AR,
        span: 2.0,
        intervals,
        n_span: 1,
        n_chord: nc,
        ..Default::default()
    };
    let t = w.avl_text().unwrap();
    let head = format!("SURFACE\nWing\n#Nchordwise Cspace\n{nc} 1\n");
    assert!(t.contains(&head) && t.contains(" 0.0 1 0\n"), "{t}");
    let t =
        t.replace(" 0.0 1 0\n", " 2.0 1 0\n")
            .replacen(&head, &format!("{head}COMPONENT\n1\n"), 1);
    let surface = t[t.find("SURFACE").unwrap()..].to_string();
    let mut out = t.clone();
    for k in -rows..=rows {
        for j in 0..=cols {
            if j == 0 && k == 0 {
                continue;
            }
            let ainc = if k % 2 == 0 { "2.0" } else { "-2.0" };
            let (y, z) = (f64::from(j) * width, f64::from(k) * height);
            let dup = if j == 0 {
                String::new()
            } else {
                format!("YDUPLICATE\n{y}\n")
            };
            out += &surface
                .replacen("SURFACE\nWing\n", &format!("SURFACE\nImage{j}_{k}\n"), 1)
                .replace(" 2.0 1 0\n", &format!(" {ainc} 1 0\n"))
                .replacen(
                    "COMPONENT\n1\n",
                    &format!("COMPONENT\n1\n{dup}TRANSLATE\n0.0 {y} {z}\n"),
                    1,
                );
        }
    }
    out
}

pub fn lift(text: &str) -> f64 {
    let f = parse_avl(text).unwrap();
    let mesh = Mesh::from_avl(&f, Path::new("."), false).unwrap();
    let op = OperatingPoint {
        alpha: 0.0,
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![],
        mach: 0.0,
        xyz_ref: f.header.xyz_ref,
        cdref: 0.0,
    };
    let s = solve(&f, &mesh, &op, &[]).unwrap();
    println!("   vortices {}", mesh.vortices.len());
    s.surfaces[0].cl
}

/// Lifting-line lift gain with the images' downwash at the Pistolesi point
/// (half a chord behind the quarter-chord line), span 1: columns up to
/// `cols` either way, and as many rows either way as `weights` has numbers
/// above the wing's own (`weights[0]`), each counted so much. The wing is cut
/// into `m` horseshoes.
pub fn lifting_line_gain(width: f64, height: f64, cols: i32, weights: &[f64], m: usize) -> f64 {
    let root_chord = 4.0 / (PI * AR);
    let twist = |eta: f64| {
        let x = 0.5 * root_chord * ellipse(eta);
        let mut up = 0.0;
        for (k, weight) in weights.iter().enumerate() {
            let z = k as f64 * height / 2.0;
            let mut row = 0.0;
            for j in (-cols..=cols).filter(|&j| j != 0 || k != 0) {
                let p = [x, (eta - f64::from(j) * width) / 2.0, z];
                row += lifting_line_downwash(ellipse, AR, p, 30, m);
            }
            // The row above and its twin below, on the walls' other sides.
            let (sign, twins) = (
                if k % 2 == 0 { 1.0 } else { -1.0 },
                if k == 0 { 1.0 } else { 2.0 },
            );
            up += weight * sign * twins * row;
        }
        1.0 - up
    };
    let (with, _) = lifting_line_load(ellipse, AR, twist, 30);
    let (alone, _) = lifting_line_load(ellipse, AR, |_| 1.0, 30);
    with / alone - 1.0
}
