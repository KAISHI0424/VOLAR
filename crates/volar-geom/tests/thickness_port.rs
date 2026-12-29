//! T275: MAKESURF's thickness nodes (AVL's `USE_CPOML` block) against AVL's
//! own. Probe `cpoml_input` runs AVL 3.52's INPUT, one process per file, on
//! the files of probe `encalc_input`, and prints per printed vortex the
//! aft-panel nodes `XYN1`, `XYN2` and the lower and upper z at both strip
//! edges (`ZLON1`, `ZUPN1`, `ZLON2`, `ZUPN2`).
//!
//! VOLAR's `surface_thickness_nodes` must match bit for bit on Linux (1e-10
//! of the surface's size elsewhere) on every printed vortex of the files'
//! own surfaces, and `image_thickness_nodes` on their `YDUPLICATE`
//! images (T270). Includes the `thickness` scenario
//! files: flat-to-NACA, NACA-to-flat, NACA-to-NACA and AIRFOIL intervals.

use std::collections::BTreeMap;

use volar_geom::section::section_shape;
use volar_geom::strips::{
    image_strips, image_thickness_nodes, outline_slots, surface_thickness_nodes,
};
use volar_io::avl::parse_avl_in;
use volar_testdata::{probe_text, workspace_root};

struct Surf {
    imags: i32,
    jfrst: usize,
    nj: usize,
}

#[derive(Default)]
struct FileRun {
    label: String,
    name: String,
    surfs: Vec<Surf>,
    /// Strip j -> (IJFRST, NVSTRP).
    strips: BTreeMap<usize, (usize, usize)>,
    /// Vortex i -> XYN1, XYN2, ZLON1, ZUPN1, ZLON2, ZUPN2.
    nodes: BTreeMap<usize, [f64; 8]>,
}

fn runs() -> (usize, Vec<FileRun>) {
    let text = probe_text("cpoml_input").unwrap();
    let mut tried = 0;
    let mut out: Vec<FileRun> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let n = |k: usize| f[k].parse::<usize>().unwrap();
        match f.first() {
            Some(&"TRY") => tried += 1,
            Some(&"FILE") => {
                assert_eq!(f[2], "0", "{line}");
                let (label, name) = f[1].split_once('/').unwrap();
                out.push(FileRun {
                    label: label.to_string(),
                    name: name.to_string(),
                    ..Default::default()
                });
            }
            Some(&"SURF") => {
                let r = out.last_mut().unwrap();
                assert_eq!(n(1), r.surfs.len() + 1);
                r.surfs.push(Surf {
                    imags: f[2].parse().unwrap(),
                    jfrst: n(3),
                    nj: n(4),
                });
            }
            Some(&"A") => {
                assert_eq!(f.len(), 4, "{line}");
                let r = out.last_mut().unwrap();
                assert!(r.strips.insert(n(1), (n(2), n(3))).is_none(), "{line}");
            }
            Some(&"C") => {
                assert_eq!(f.len(), 10, "{line}");
                let r = out.last_mut().unwrap();
                let mut v = [0.0; 8];
                for (k, x) in f[2..10].iter().enumerate() {
                    v[k] = x.parse().unwrap();
                }
                assert!(r.nodes.insert(n(1), v).is_none(), "{line}");
            }
            _ => {}
        }
    }
    (tried, out)
}

fn same(a: f64, b: f64, tol: f64) -> bool {
    if a.is_nan() || b.is_nan() {
        a.is_nan() && b.is_nan()
    } else if volar_testdata::GLIBC_MATH {
        a.to_bits() == b.to_bits()
    } else {
        (a - b).abs() <= tol
    }
}

fn dir_of(label: &str) -> std::path::PathBuf {
    match label {
        "runs" => workspace_root().join("reference/avl-3.52/runs"),
        l => workspace_root().join("tests/data/avl-quirks").join(l),
    }
}

const NAMES: [&str; 8] = [
    "XYN1x", "XYN1y", "XYN2x", "XYN2y", "ZLON1", "ZUPN1", "ZLON2", "ZUPN2",
];

#[test]
fn every_thickness_node_matches_avl() {
    let (tried, runs) = runs();
    assert_eq!((tried, runs.len()), (152, 139));
    let mut by_kind: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut bad: Vec<String> = Vec::new();
    let (mut thick, mut nan, mut leftover_sections) = (0, 0, 0);
    let (mut images, mut image_vortices) = (0, 0);
    for r in &runs {
        let dir = dir_of(&r.label);
        let src = std::fs::read_to_string(dir.join(&r.name))
            .unwrap()
            .replace("\r\n", "\n");
        let file = parse_avl_in(&src, &dir).unwrap();
        let all_shapes: Vec<Vec<_>> = file
            .surfaces
            .iter()
            .map(|s| {
                s.sections
                    .iter()
                    .map(|sec| section_shape(sec, &dir).unwrap())
                    .collect()
            })
            .collect();
        let slots = outline_slots(&all_shapes);
        let mut real = file.surfaces.iter().zip(all_shapes.iter().zip(&slots));
        let mut last = None;
        for avl in &r.surfs {
            let (strips, got, shapes) = if avl.imags == 1 {
                let (s, (shapes, slot)) = real.next().unwrap();
                let strips = volar_geom::strips::surface_strips(s).unwrap();
                let got = surface_thickness_nodes(s, shapes, slot).unwrap();
                for (isec, sh) in shapes.iter().enumerate() {
                    leftover_sections += usize::from(slot[isec].x_lower.len() > sh.x_lower.len());
                }
                last = Some((s.y_duplicate, strips.clone(), got.clone(), shapes));
                (strips, got, shapes)
            } else {
                let (ydup, strips, got, shapes) = last.take().unwrap();
                let y = ydup.unwrap();
                images += 1;
                (
                    image_strips(&strips, y),
                    image_thickness_nodes(&got, y),
                    shapes,
                )
            };
            assert_eq!(got.len(), avl.nj, "{}", r.name);
            let size = strips
                .iter()
                .flat_map(|t| [t.le1.x.abs(), t.le1.y.abs(), t.le1.z.abs(), t.chord1.abs()])
                .filter(|x| x.is_finite())
                .fold(1.0f64, f64::max);
            for (k, (strip, per)) in strips.iter().zip(&got).enumerate() {
                let j = avl.jfrst + k;
                let Some(&(ijfrst, nv)) = r.strips.get(&j) else {
                    continue;
                };
                assert_eq!(nv, per.len(), "{} strip {j}", r.name);
                let (nl, nr) = (
                    shapes[strip.section].stations(),
                    shapes[strip.section + 1].stations(),
                );
                let kind = match nl.cmp(&nr) {
                    std::cmp::Ordering::Equal => "equal",
                    std::cmp::Ordering::Less => "left fewer",
                    std::cmp::Ordering::Greater => "left more",
                };
                for (iv, p) in per.iter().enumerate() {
                    let Some(w) = r.nodes.get(&(ijfrst + iv)) else {
                        continue;
                    };
                    let g = [
                        p.xy1[0], p.xy1[1], p.xy2[0], p.xy2[1], p.z1[0], p.z1[1], p.z2[0], p.z2[1],
                    ];
                    let e = by_kind.entry(kind).or_default();
                    e.0 += 1;
                    image_vortices += usize::from(avl.imags == -1);
                    thick += usize::from(w[5] != w[4] && w[7] != w[6]);
                    nan += usize::from(w.iter().any(|x| x.is_nan()));
                    let wrong: Vec<usize> = (0..8)
                        .filter(|&m| !same(g[m], w[m], 1e-10 * size))
                        .collect();
                    if !wrong.is_empty() {
                        e.1 += 1;
                        if bad.len() < 20 {
                            bad.push(format!(
                                "{} strip {j} vortex {} ({kind}): {}",
                                r.name,
                                iv + 1,
                                wrong
                                    .iter()
                                    .map(|&m| format!("{} {:e} vs AVL {:e}", NAMES[m], g[m], w[m]))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    let printed: usize = runs
        .iter()
        .map(|r| {
            r.surfs
                .iter()
                .flat_map(|s| s.jfrst..s.jfrst + s.nj)
                .filter_map(|j| r.strips.get(&j))
                .map(|&(i0, nv)| (i0..i0 + nv).filter(|i| r.nodes.contains_key(i)).count())
                .sum::<usize>()
        })
        .sum();
    assert_eq!(by_kind.values().map(|v| v.0).sum::<usize>(), printed);
    // AIRFOIL, AFILE and NACA sections all have AVL's resampled point
    // count; only a flat section (2 points) next to one makes the counts
    // differ (the thickness scenario files t01 and t02, and samples).
    let count = |k: &str| by_kind.get(k).map_or(0, |v| v.0);
    assert!(count("equal") > 6000, "{by_kind:?}");
    assert!(count("left fewer") >= 24, "{by_kind:?}");
    assert!(count("left more") >= 48, "{by_kind:?}");
    assert!(thick > 800, "{thick}");
    assert!(images > 80, "{images}");
    assert!(image_vortices > 1000, "{image_vortices}");
    // Sections whose slot holds an earlier surface's longer outline.
    assert!(leftover_sections > 5, "{leftover_sections}");
    // Zero-width strips give NaN nodes in AVL and here.
    assert!(nan > 0, "{nan}");
}

/// T277: `thickness_leftover_warnings` warns on exactly the sections whose
/// thickness nodes differ from what fresh (zeroed) section slots would give,
/// on every file of probe `cpoml_input` (whose nodes match AVL's above), on
/// the section's `SECTION` line, with the exact text.
#[test]
fn leftover_warnings_mark_exactly_the_changed_intervals() {
    let (_, runs) = runs();
    let (mut warned, mut files) = (0, Vec::new());
    for r in &runs {
        let dir = dir_of(&r.label);
        let src = std::fs::read_to_string(dir.join(&r.name))
            .unwrap()
            .replace("\r\n", "\n");
        let file = parse_avl_in(&src, &dir).unwrap();
        let all_shapes: Vec<Vec<_>> = file
            .surfaces
            .iter()
            .map(|s| {
                s.sections
                    .iter()
                    .map(|sec| section_shape(sec, &dir).unwrap())
                    .collect()
            })
            .collect();
        let slots = outline_slots(&all_shapes);
        let mut changed = std::collections::BTreeSet::new();
        for ((s, shapes), slot) in file.surfaces.iter().zip(&all_shapes).zip(&slots) {
            let fresh = outline_slots(std::slice::from_ref(shapes));
            let strips = volar_geom::strips::surface_strips(s).unwrap();
            let a = surface_thickness_nodes(s, shapes, slot).unwrap();
            let b = surface_thickness_nodes(s, shapes, &fresh[0]).unwrap();
            for ((st, x), y) in strips.iter().zip(&a).zip(&b) {
                let differ = x.iter().zip(y).any(|(p, q)| {
                    p.z2.iter()
                        .zip(&q.z2)
                        .any(|(u, v)| u.to_bits() != v.to_bits())
                });
                if differ {
                    changed.insert(s.sections[st.section + 1].line);
                }
                // The first edge never reads leftovers.
                assert!(
                    x.iter()
                        .zip(y)
                        .all(|(p, q)| p.z1 == q.z1 || p.z1[0].is_nan())
                );
            }
        }
        let w = volar_geom::input::thickness_leftover_warnings(&file, &dir);
        let lines: std::collections::BTreeSet<usize> = w.iter().map(|w| w.line).collect();
        assert_eq!(lines, changed, "{}", r.name);
        assert_eq!(lines.len(), w.len(), "{}", r.name);
        warned += w.len();
        if !w.is_empty() {
            files.push(r.name.clone());
        }
        if r.name == "t07_leftover_naca.avl" {
            assert_eq!(w.len(), 1);
            assert_eq!(w[0].line, 25);
            assert_eq!(
                w[0].message,
                "surface 'Tail' section 2: AVL 3.52 reads this section's outline with section \
                 1's 50 points, so its thickness nodes use points 3-50 left over from an \
                 earlier surface's section 2; VOLAR does the same. Only the surface \
                 pressures (CPOML) use that outline: the lattice, and so the forces, take a flat \
                 plate here"
            );
        }
    }
    files.sort();
    assert_eq!(
        files,
        [
            "d81.avl",
            "d81t.avl",
            "t07_leftover_naca.avl",
            "t08_leftover_three.avl",
            "t09_leftover_ydup.avl"
        ]
    );
    assert_eq!(warned, 5);
}
