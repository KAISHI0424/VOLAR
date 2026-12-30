//! T637: `volar stl --info`.
//!
//! - vanilla's text is exact (pinned below; off glibc, each number to
//!   `volar_testdata::exact_match_tol` of its quantity's size), and on every sample each line
//!   carries the library's `SolidInfo` of the solid written (count, area,
//!   volume, bounding box), in the STL's names and order.
//! - A surface's line ends with its thinnest section and that section's
//!   thickness, and the section with the longest edge at its nose (T3120), the
//!   library's times the scale; a body's doesn't (T2976).
//! - The shortest and longest edge (T2983) are those of the triangles read
//!   back from the OBJ file of every sample, after a scale too.
//! - After them comes a line per section with its airfoil, `volar check
//!   --airfoils`' own words (T2585), on every sample; not for a surface
//!   left out by `--skip`.
//! - Last comes a note per pair of solids that overlap (T2563), and
//!   none for supra's wings, which only share a section.
//! - `--scale 2` multiplies every area by exactly 4, volume by 8 and bound
//!   by 2 (the sums scale exactly with a power of two).
//! - `--info` doesn't change the file, and prints nothing when no file is
//!   written.
//! - `--info --json` (T2698) gives the same facts, notes and warnings as one
//!   JSON object on stdout, with nothing on stderr.
//! - A generated prolate ellipsoid body (semi-axes 5 and 1) converges to the
//!   analytic area and volume at second order as the body's nodes and ring
//!   points double together.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_geom::loft::{MeshOptions, coarsest_nose, thinnest_section};
use volar_geom::overlap::strictly_inside;
use volar_geom::solids::{CaseSolids, SolidKind, case_solids};
use volar_testdata::runs_dir;

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

fn scratch(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("volar-stlinfo-{}-{tag}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn samples() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(runs_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".avl"))
        .collect();
    names.sort();
    names
}

fn expected(name: &str) -> CaseSolids {
    let dir = runs_dir();
    let bytes = std::fs::read(dir.join(name)).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
    case_solids(&file, &dir, latin1, 24)
        .unwrap()
        .with_touching_pairs_merged(&file)
}

fn run_stl(dir: &Path, name: &str, args: &[&str], out: &Path) -> (Option<Vec<u8>>, String, i32) {
    let _ = std::fs::remove_file(out);
    let o = out.display().to_string();
    let mut all = vec!["stl", name];
    all.extend_from_slice(args);
    all.extend_from_slice(&["-o", &o]);
    let r = volar(dir, &all);
    assert!(r.stdout.is_empty());
    (
        std::fs::read(out).ok(),
        text(&r.stderr),
        r.status.code().unwrap(),
    )
}

/// What an airfoil line starts with (T2585).
const AIRFOIL: &str = "volar stl: airfoil: surface ";

/// `volar check FILE --airfoils`' lines, as `volar stl` prefixes them.
fn check_airfoils(name: &str) -> Vec<String> {
    let out = volar(&runs_dir(), &["check", name, "--airfoils"]);
    text(&out.stdout)
        .lines()
        .filter_map(|l| l.strip_prefix(&format!("{name}: airfoil: ")))
        .map(|l| format!("volar stl: airfoil: {l}"))
        .collect()
}

/// One parsed info line: name, triangles, area, volume, [lo, hi].
#[derive(Debug, PartialEq)]
struct Line {
    name: String,
    triangles: usize,
    area: f64,
    volume: f64,
    bounds: [[f64; 3]; 2],
    /// The shortest and longest edge (T2983).
    edges: [f64; 2],
    /// The thinnest section and its thickness (T2976).
    thinnest: Option<(usize, f64)>,
    /// The section with the coarsest nose and its longest edge there (T3120).
    nose: Option<(usize, f64)>,
}

/// The info lines of `volar stl --info`'s stderr (those after the summary,
/// without the airfoils and the overlap notes).
fn info(err: &str) -> Vec<Line> {
    let mut lines = err.lines();
    for l in lines.by_ref() {
        if l.starts_with("volar stl: wrote ") {
            break;
        }
    }
    lines
        .filter(|l| !l.starts_with("volar stl: note: ") && !l.starts_with(AIRFOIL))
        .map(|l| {
            let rest = l.strip_prefix("volar stl: ").unwrap();
            let (name, rest) = rest.split_once(": ").unwrap();
            let parts: Vec<&str> = rest.split(", ").collect();
            assert!(parts.len() == 7 || parts.len() == 9, "{l}");
            let section = |part: usize, of: &str| {
                parts.get(part).map(|p| {
                    let (k, t) = p.strip_prefix(of).unwrap().split_once(": ").unwrap();
                    (k.parse().unwrap(), t.parse().unwrap())
                })
            };
            let thinnest = section(7, "thinnest section ");
            let nose = section(8, "coarsest nose section ");
            let (n, word) = parts[0].split_once(' ').unwrap();
            let triangles: usize = n.parse().unwrap();
            assert_eq!(
                word,
                if triangles == 1 {
                    "triangle"
                } else {
                    "triangles"
                }
            );
            let num = |p: &str, key: &str| -> f64 { p.strip_prefix(key).unwrap().parse().unwrap() };
            let range = |p: &str, axis: &str| -> (f64, f64) {
                let r = p.strip_prefix(axis).unwrap();
                let (a, b) = r.split_once(" to ").unwrap();
                (a.parse().unwrap(), b.parse().unwrap())
            };
            let (x0, x1) = range(parts[3], "x ");
            let (y0, y1) = range(parts[4], "y ");
            let (z0, z1) = range(parts[5], "z ");
            let (short, long) = range(parts[6], "edges ");
            Line {
                name: name.to_string(),
                triangles,
                area: num(parts[1], "area "),
                volume: num(parts[2], "volume "),
                bounds: [[x0, y0, z0], [x1, y1, z1]],
                edges: [short, long],
                thinnest,
                nose,
            }
        })
        .collect()
}

#[test]
fn vanilla_exact() {
    let dir = scratch("vanilla");
    let out = dir.join("v.stl");
    let (bytes, err, code) = run_stl(&runs_dir(), "vanilla.avl", &["--info"], &out);
    assert_eq!(code, 0);
    let want = format!(
        "volar stl: skipped surface H-stab: section at line 72: section has no thickness\n\
         volar stl: skipped surface V-stab: section at line 96: section has no thickness\n\
         volar stl: wrote {}: 1 solid, 590 triangles\n\
         volar stl: Wing: 590 triangles, area 16.58116515224191, volume 0.398339163006274, \
         x -0.000004601479952246578 to 0.9994084099850742, y -5 to 5, \
         z -0.035400265309508704 to 1.0387460003713498, \
         edges 0.0006029346160151137 to 5.1061926543513, \
         thinnest section 2: 0.05545725579780401, \
         coarsest nose section 1: 0.03132677279442176\n\
         volar stl: airfoil: surface 1 (Wing), section 1: AFILE sd7037.dat: \
         thickness 9.24 % at 28 % of the chord, camber 3.03 % at 42 % of the chord\n\
         volar stl: airfoil: surface 1 (Wing), section 2: AFILE sd7037.dat: \
         thickness 9.24 % at 28 % of the chord, camber 3.03 % at 42 % of the chord\n\
         volar stl: airfoil: surface 2 (H-stab), section 1: no airfoil: flat\n\
         volar stl: airfoil: surface 2 (H-stab), section 2: no airfoil: flat\n\
         volar stl: airfoil: surface 3 (V-stab), section 1: no airfoil: flat\n\
         volar stl: airfoil: surface 3 (V-stab), section 2: no airfoil: flat\n",
        out.display()
    );
    match volar_testdata::exact_match_tol() {
        // glibc's libm (as on the Linux these numbers came from): exact.
        None => assert_eq!(err, want),
        // Elsewhere the geometry's sines and cosines may round apart:
        // the same text up to the numbers, each within the tolerance of
        // its quantity's size.
        Some(tol) => {
            let (got, want_lines) = (info(&err), info(&want));
            assert_eq!(err.lines().count(), want.lines().count());
            assert_eq!(
                err.lines().take(3).collect::<Vec<_>>(),
                want.lines().take(3).collect::<Vec<_>>()
            );
            let airfoils = |t: &str| -> Vec<String> {
                let lines = t.lines().filter(|l| l.starts_with(AIRFOIL));
                lines.map(str::to_string).collect()
            };
            assert_eq!(airfoils(&err), airfoils(&want));
            for (g, w) in got.iter().zip(&want_lines) {
                assert_eq!((&g.name, g.triangles), (&w.name, w.triangles));
                assert!((g.area - w.area).abs() <= tol * w.area, "{g:?}");
                assert!((g.volume - w.volume).abs() <= tol * w.volume, "{g:?}");
                for (g, w) in [(g.thinnest, w.thinnest), (g.nose, w.nose)] {
                    let (gt, wt) = (g.unwrap(), w.unwrap());
                    assert_eq!(gt.0, wt.0);
                    assert!((gt.1 - wt.1).abs() <= tol * wt.1, "{g:?}");
                }
                for (a, b) in g.edges.iter().zip(&w.edges) {
                    assert!((a - b).abs() <= tol * w.edges[1], "{g:?}");
                }
                let peak = w
                    .bounds
                    .iter()
                    .flatten()
                    .fold(0.0f64, |m, x| m.max(x.abs()));
                for (a, b) in g.bounds.iter().flatten().zip(w.bounds.iter().flatten()) {
                    assert!((a - b).abs() <= tol * peak, "{g:?}");
                }
            }
        }
    }
    // The file is the one written without --info.
    let (plain, _, _) = run_stl(&runs_dir(), "vanilla.avl", &[], &out);
    assert_eq!(bytes, plain);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_sample_is_the_librarys() {
    let dir = scratch("all");
    let out = dir.join("a.stl");
    let (mut solids, mut wings, mut sections) = (0, 0, 0);
    for name in samples() {
        let c = expected(&name);
        let (bytes, err, code) = run_stl(&runs_dir(), &name, &["--info"], &out);
        let (plain, plain_err, plain_code) = run_stl(&runs_dir(), &name, &[], &out);
        assert_eq!((&bytes, code), (&plain, plain_code), "{name}");
        if c.solids.is_empty() {
            // Nothing written: no info.
            assert_eq!(err, plain_err, "{name}");
            continue;
        }
        assert!(err.starts_with(&plain_err), "{name}");
        // Between the solids and the notes, the airfoils in one block.
        let after = &err[plain_err.len()..];
        let airfoils: Vec<&str> = after
            .lines()
            .skip(c.solids.len())
            .take_while(|l| !l.starts_with("volar stl: note: "))
            .collect();
        assert_eq!(airfoils, check_airfoils(&name), "{name}");
        sections += airfoils.len();
        let got = info(&err);
        let names = c.stl_solids();
        assert_eq!(got.len(), c.solids.len(), "{name}");
        let bytes_in = std::fs::read(runs_dir().join(&name)).unwrap();
        let file = volar_geom::input::load_avl_bytes(&bytes_in, &runs_dir()).unwrap();
        for ((g, s), n) in got.iter().zip(&c.solids).zip(&names) {
            let i = s.info();
            let (thinnest, nose) = match s.kind {
                SolidKind::Surface { index } | SolidKind::SurfaceImage { index } => {
                    let s = &file.surfaces[index];
                    let from_one = |(k, t): (usize, f64)| (k + 1, t);
                    let thin = thinnest_section(s, &runs_dir(), None).map(from_one);
                    let nose = coarsest_nose(s, &runs_dir(), &MeshOptions::default());
                    (thin, nose.map(from_one))
                }
                _ => (None, None),
            };
            wings += usize::from(thinnest.is_some());
            assert_eq!(nose.is_some(), thinnest.is_some(), "{name}");
            let want = Line {
                name: n.name.clone(),
                triangles: i.triangles,
                area: i.area,
                volume: i.volume,
                bounds: i.bounds.unwrap(),
                edges: i.edges.unwrap(),
                thinnest,
                nose,
            };
            assert_eq!(g, &want, "{name}");
            assert!(g.volume > 0.0 && g.area > 0.0, "{name} {}", g.name);
            solids += 1;
        }

        // Twice the size: areas 4x, volumes 8x, bounds 2x, exactly.
        let (_, err2, code2) = run_stl(&runs_dir(), &name, &["--info", "--scale", "2"], &out);
        assert_eq!(code2, 0, "{name}");
        for (g2, g) in info(&err2).iter().zip(&got) {
            assert_eq!(g2.triangles, g.triangles, "{name}");
            assert_eq!(g2.area, 4.0 * g.area, "{name} {}", g.name);
            assert_eq!(g2.volume, 8.0 * g.volume, "{name} {}", g.name);
            assert_eq!(g2.bounds, g.bounds.map(|p| p.map(|x| 2.0 * x)), "{name}");
            assert_eq!(g2.edges, g.edges.map(|x| 2.0 * x), "{name} {}", g.name);
            let twice = |(k, t): (usize, f64)| (k, 2.0 * t);
            assert_eq!(g2.thinnest, g.thinnest.map(twice), "{name}");
            assert_eq!(g2.nose, g.nose.map(twice), "{name}");
        }
    }
    assert_eq!((solids, wings, sections), (46, 37, 360));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The shortest and longest edge of each group (`g`) of an OBJ file.
fn obj_edges(obj: &str) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut groups: Vec<[f64; 2]> = Vec::new();
    let three = |rest: &str| -> [f64; 3] {
        let all: Vec<f64> = rest.split(' ').map(|w| w.parse().unwrap()).collect();
        all.try_into().unwrap()
    };
    for line in obj.lines() {
        match line.split_once(' ') {
            Some(("v", rest)) => points.push(three(rest)),
            Some(("g", _)) => groups.push([f64::INFINITY, 0.0]),
            Some(("f", rest)) => {
                let corners = three(rest).map(|k| points[k as usize - 1]);
                let [short, long] = groups.last_mut().unwrap();
                for k in 0..3 {
                    let (a, b) = (corners[k], corners[(k + 1) % 3]);
                    let d: f64 = (0..3).map(|i| (b[i] - a[i]) * (b[i] - a[i])).sum();
                    *short = short.min(d.sqrt());
                    *long = long.max(d.sqrt());
                }
            }
            _ => {}
        }
    }
    groups
}

#[test]
fn the_edges_are_the_written_files() {
    let dir = scratch("edges");
    let out = dir.join("a.obj");
    let mut solids = 0;
    for name in samples() {
        for scale in ["1", "0.3048"] {
            let args = ["--info", "--format", "obj", "--scale", scale];
            let (bytes, err, _) = run_stl(&runs_dir(), &name, &args, &out);
            // Flat surfaces alone: nothing written.
            let Some(bytes) = bytes else { continue };
            let from_file = obj_edges(&text(&bytes));
            let said: Vec<[f64; 2]> = info(&err).iter().map(|l| l.edges).collect();
            assert_eq!(said, from_file, "{name} times {scale}");
            assert!(said.iter().all(|[a, b]| 0.0 < *a && a < b), "{name}");
            solids += said.len();
        }
    }
    assert_eq!(solids, 2 * 46);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Writes a prolate ellipsoid body (x from 0 to 10, radius 1) with `nodes`
/// cosine-spaced nodes, meshes it at `points` around, and returns the
/// relative errors of its area and volume.
fn ellipsoid_errors(dir: &Path, nodes: usize, points: usize) -> (f64, f64) {
    let (a, b) = (5.0f64, 1.0f64);
    let m = 161;
    let mut shape = String::from("Ellipse\n");
    let pt = |i: usize, sign: f64| {
        let t = std::f64::consts::PI * i as f64 / (m - 1) as f64;
        format!("{:.15} {:.15}\n", a * (1.0 + t.cos()), sign * b * t.sin())
    };
    for i in 0..m {
        shape += &pt(i, 1.0);
    }
    for i in (0..m - 1).rev() {
        shape += &pt(i, -1.0);
    }
    std::fs::write(dir.join("ell.dat"), shape).unwrap();
    std::fs::write(
        dir.join("e.avl"),
        format!(
            "Ellipsoid\n0.0\n0 0 0.0\n1.0 1.0 1.0\n0.0 0.0 0.0\nBODY\nEll\n{nodes} 1.0\nBFIL\nell.dat\n"
        ),
    )
    .unwrap();
    let p = points.to_string();
    let out = dir.join("e.stl");
    let (_, err, code) = run_stl(dir, "e.avl", &["--info", "--body-points", &p], &out);
    assert_eq!(code, 0, "{err}");
    let got = info(&err);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].name, "Ell");
    let e = (1.0 - b * b / (a * a)).sqrt();
    let volume = 4.0 / 3.0 * std::f64::consts::PI * a * b * b;
    let area = 2.0 * std::f64::consts::PI * b * b * (1.0 + a / (b * e) * e.asin());
    // The bounding box: the nose and tail on the axis, the widest ring
    // within the radius.
    let [lo, hi] = got[0].bounds;
    assert!(
        (lo[0] - 0.0).abs() < 1e-9 && (hi[0] - 10.0).abs() < 1e-9,
        "{lo:?} {hi:?}"
    );
    assert!(hi[1] <= 1.0 + 1e-9 && lo[1] >= -1.0 - 1e-9, "{lo:?} {hi:?}");
    (
        (got[0].area - area) / area,
        (got[0].volume - volume) / volume,
    )
}

#[test]
fn ellipsoid_converges_at_second_order() {
    let dir = scratch("ellipsoid");
    let errors: Vec<(f64, f64)> = [(10, 12), (20, 24), (40, 48), (80, 96)]
        .iter()
        .map(|&(n, p)| ellipsoid_errors(&dir, n, p))
        .collect();
    for (k, w) in errors.windows(2).enumerate() {
        let (ra, rv) = (w[0].0 / w[1].0, w[0].1 / w[1].1);
        // Inscribed polyhedra: always below the analytic values.
        assert!(w[1].0 < 0.0 && w[1].1 < 0.0, "{errors:?}");
        assert!(
            (3.5..4.5).contains(&ra),
            "area ratio {ra} at step {k}: {errors:?}"
        );
        assert!(
            (3.5..4.5).contains(&rv),
            "volume ratio {rv} at step {k}: {errors:?}"
        );
    }
    // At 80 nodes and 96 points both are within 0.12 %.
    let last = errors[3];
    assert!(last.0.abs() < 1.2e-3 && last.1.abs() < 1.2e-3, "{last:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2977: the last note where solids overlap.
const ADVICE: &str = "volar stl: note: OpenFOAM's snappyHexMesh joins solids that overlap; for a \
                      mesher that wants one closed surface join them in CAD first";

/// T2563: the pairs of solids that overlap, by the notes on stderr.
fn overlaps(name: &str, args: &[&str]) -> Vec<(String, String)> {
    let dir = scratch(&format!("over-{name}"));
    let out = dir.join("s.stl");
    let (_, err, code) = run_stl(&runs_dir(), name, args, &out);
    assert_eq!(code, 0, "{name}: {err}");
    std::fs::remove_dir_all(&dir).unwrap();
    let mut notes: Vec<&str> = err
        .lines()
        .skip_while(|l| !l.starts_with("volar stl: note: "))
        .collect();
    // T2977: after any pair, once, what a mesher does with them.
    if !notes.is_empty() {
        assert_eq!(notes.pop(), Some(ADVICE), "{name}");
        assert!(!notes.is_empty(), "{name}");
    }
    notes
        .iter()
        .map(|l| {
            let pair = l
                .strip_prefix("volar stl: note: ")
                .and_then(|l| l.strip_suffix(" overlap"))
                .unwrap();
            let (a, b) = pair.split_once(" and ").unwrap();
            (a.to_string(), b.to_string())
        })
        .collect()
}

/// The pairs where a grid point of the shared part of their boxes is
/// strictly inside both: found by counting points, not by triangles.
fn overlaps_by_points(c: &CaseSolids) -> Vec<(String, String)> {
    let names = c.stl_solids();
    let mut out = Vec::new();
    for i in 0..c.solids.len() {
        for j in i + 1..c.solids.len() {
            let [a, b] = [i, j].map(|k| c.solids[k].info().bounds.unwrap());
            let lo: [f64; 3] = std::array::from_fn(|k| a[0][k].max(b[0][k]));
            let hi: [f64; 3] = std::array::from_fn(|k| a[1][k].min(b[1][k]));
            if (0..3).any(|k| lo[k] >= hi[k]) {
                continue;
            }
            const N: usize = 16;
            let hit = (0..N * N * N).any(|m| {
                let at = [m % N, m / N % N, m / N / N];
                let p = std::array::from_fn(|k| {
                    lo[k] + (hi[k] - lo[k]) * (at[k] as f64 + 0.5) / N as f64
                });
                [i, j]
                    .iter()
                    .all(|&k| strictly_inside(p, &c.solids[k].triangles))
            });
            if hit {
                out.push((names[i].name.clone(), names[j].name.clone()));
            }
        }
    }
    out
}

/// T2977: the numbers of docs/stl-export.md, "Solids that cross": the volume of
/// the tail and the fin joined, from their formula, and the box without the
/// cells that OpenFOAM made.
#[test]
fn the_page_on_solids_that_cross() {
    let page = volar_testdata::doc_text("docs/stl-export.md");
    let part = page.split("## Solids that cross\n").nth(1).unwrap();
    let part = part.split("\n## ").next().unwrap();
    let line = part.split("$ volar stl ").nth(1).unwrap().lines().next();
    let args: Vec<&str> = line.unwrap().split(' ').collect();
    let dir = scratch("cross");
    let out = dir.join("tail.stl");
    let [name, options @ .., "-o", _] = &args[..] else {
        panic!("{args:?}")
    };
    let options = [options, &["--info"]].concat();
    let (_, err, code) = run_stl(&runs_dir(), name, &options, &out);
    assert_eq!(code, 0, "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
    let solids = info(&err);
    let names: Vec<&str> = solids.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["STAB", "FIN"]);
    // The fin stands on the tail's middle, both 12 % thick on a chord of 0.4:
    // half the tail's thickness times the fin's whole one, along the chord.
    let half = |x: f64| {
        let p = 0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x.powi(2) + 0.2843 * x.powi(3);
        0.4 * 0.6 * (p - 0.1015 * x.powi(4))
    };
    const N: usize = 100_000;
    let square = |k: usize| half((k as f64 + 0.5) / N as f64).powi(2);
    let shared = 2.0 * 0.4 * (0..N).map(square).sum::<f64>() / N as f64;
    let both: f64 = solids.iter().map(|s| s.volume).sum();
    let mut rows = part.lines().filter(|l| l.starts_with("| `STAB`"));
    for (volume, removed) in [
        (solids[0].volume, 10.368 - 10.32758706),
        (both - shared, 10.368 - 10.31773431),
        (both - shared, 10.368 - 10.31773429),
    ] {
        let row = rows.next().unwrap();
        assert!(
            row.contains(&format!("| {volume:.5} | {removed:.5} | 1 |")),
            "{row}"
        );
    }
    assert!(part.contains(&format!("volumes add up to {both:.5}")));
}

#[test]
fn overlapping_solids_are_named() {
    let pairs = |v: &[(&str, &str)]| -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    };
    let flat = ["--info", "--flat-thickness", "0.12"];
    assert_eq!(
        overlaps("b737.avl", &flat),
        pairs(&[
            ("Wing", "Fuselage_V_Bottom"),
            ("Wing", "Fuselage_V_Top"),
            ("Wing_YDUP", "Fuselage_V_Bottom"),
            ("Wing_YDUP", "Fuselage_V_Top"),
            ("Stab", "Fin"),
            ("Stab", "Fuselage_V_Top"),
            ("Fuselage_H", "Fuselage_V_Bottom"),
            ("Fuselage_H", "Fuselage_V_Top"),
        ])
    );
    assert_eq!(overlaps("plane.avl", &flat), pairs(&[("STAB", "FIN")]));
    assert_eq!(overlaps("bd.avl", &flat), []);
    // Without --info nothing is said.
    assert_eq!(overlaps("plane.avl", &flat[1..]), []);
    // Every pair whose insides share a grid point is named.
    for name in ["b737.avl", "plane.avl", "bd.avl"] {
        let dir = runs_dir();
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
        let options = MeshOptions {
            flat_thickness: Some(0.12),
            ..MeshOptions::default()
        };
        let c = case_solids(&file, &dir, false, 24)
            .unwrap()
            .with_flat_thickness(&file, &dir, false, &options)
            .unwrap()
            .with_touching_pairs_merged(&file);
        let named = overlaps(name, &flat);
        let found = overlaps_by_points(&c);
        assert_eq!(found.is_empty(), name == "bd.avl", "{name}: {found:?}");
        for p in found {
            assert!(named.contains(&p), "{name}: {p:?}");
        }
    }
    // No sample's own solids overlap; supra's wings share a section.
    for name in samples() {
        if !expected(&name).solids.is_empty() {
            assert_eq!(overlaps(&name, &["--info"]), [], "{name}");
        }
    }
}

/// T2585: asondnaca's airfoils, from a file and from a NACA number; the
/// tail's go when `--skip` leaves it out, in any case of the name.
#[test]
fn asondnaca_airfoils_exact() {
    let dir = scratch("airfoils");
    let out = dir.join("a.stl");
    let wing = "AFILE sd7037.dat: thickness 9.24 % at 28 % of the chord, \
                camber 3.03 % at 42 % of the chord";
    let tail = "NACA 2412: thickness 12.00 % at 30 % of the chord, \
                camber 2.00 % at 40 % of the chord";
    let lines = |surface: usize, name: &str, sections: usize, words: &str| -> Vec<String> {
        (1..=sections)
            .map(|k| format!("{AIRFOIL}{surface} ({name}), section {k}: {words}"))
            .collect()
    };
    let (wing, tail) = (lines(1, "Wing", 3, wing), lines(2, "Tail", 2, tail));
    for (args, want) in [
        (&["--info"][..], [wing.clone(), tail].concat()),
        (&["--info", "--skip", " tAIL "], wing),
        (&[], vec![]),
    ] {
        let (_, err, code) = run_stl(&runs_dir(), "asondnaca.avl", args, &out);
        assert_eq!(code, 0, "{err}");
        let got: Vec<&str> = err.lines().filter(|l| l.contains("airfoil: ")).collect();
        assert_eq!(got, want, "{args:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `volar stl NAME ARGS --info --json`'s object and the file it wrote; its
/// stderr is empty.
fn run_json(name: &str, args: &[&str], out: &Path) -> (serde_json::Value, Vec<u8>) {
    let o = out.display().to_string();
    let mut all = vec!["stl", name, "--info", "--json", "-o", &o];
    all.extend_from_slice(args);
    let r = volar(&runs_dir(), &all);
    assert_eq!(text(&r.stderr), "", "{name} {args:?}");
    assert_eq!(r.status.code(), Some(0), "{name} {args:?}");
    let stdout = text(&r.stdout);
    assert_eq!(stdout.lines().count(), 1);
    let v = serde_json::from_str(&stdout).unwrap();
    (v, std::fs::read(out).unwrap())
}

/// T2698: what `--info --json` prints is what `--info` prints, line by line.
#[test]
fn json_says_what_the_lines_say() {
    let dir = scratch("json");
    let out = dir.join("a.stl");
    let o = out.display().to_string();
    let flat = ["--flat-thickness", "0.12"];
    let few = ["--format", "obj", "--scale", "0.3048", "--skip", " wing "];
    let small = ["--scale", "1e-46"];
    let (mut solids, mut skipped, mut overlaps, mut collapsed, mut warned) = (0, 0, 0, 0, 0);
    for name in samples() {
        for args in [&[][..], &flat, &few, &small, &["-q"]] {
            let (_, err, code) = run_stl(&runs_dir(), &name, &[&["--info"], args].concat(), &out);
            if code != 0 {
                // Nothing to write: the same words on stderr, no JSON.
                let mut all = vec!["stl", &name, "--info", "--json", "-o", &o];
                all.extend_from_slice(args);
                let r = volar(&runs_dir(), &all);
                assert_eq!((r.status.code(), r.stdout.len()), (Some(1), 0), "{name}");
                let notes: Vec<&str> = err.lines().filter(|l| l.starts_with("volar ")).collect();
                assert_eq!(text(&r.stderr).lines().collect::<Vec<_>>(), notes, "{name}");
                assert!(!out.exists());
                continue;
            }
            let plain = std::fs::read(&out).unwrap();
            let (v, bytes) = run_json(&name, args, &out);
            assert!(bytes == plain, "{name} {args:?}: the file differs");
            assert_eq!(v["file"], *name);
            assert_eq!(v["output"], *o);
            assert_eq!(v["replaced"], true);
            assert_eq!(v["format"], if args == few { "obj" } else { "stl" });
            let scale = match args {
                a if a == few => 0.3048,
                a if a == small => 1e-46,
                _ => 1.0,
            };
            assert_eq!(v["scale"], scale);

            // The lines, written from the object.
            let list = |key: &str| v[key].as_array().unwrap().clone();
            let word = |x: &serde_json::Value| x.as_str().unwrap().to_string();
            let mut lines = Vec::new();
            for w in list("warnings") {
                warned += 1;
                if args != ["-q"] {
                    lines.push(format!(
                        "{name}:{}: warning: {}",
                        w["line"],
                        word(&w["message"])
                    ));
                }
            }
            for s in list("skipped") {
                skipped += 1;
                let (kind, name, why) = (word(&s["kind"]), word(&s["name"]), word(&s["reason"]));
                lines.push(format!("volar stl: skipped {kind} {name}: {why}"));
            }
            for s in list("solids") {
                let n = s["collapsed"].as_u64().unwrap();
                if n > 0 {
                    collapsed += 1;
                    lines.push(format!(
                        "volar stl: warning: {n} triangles of {} collapse in the STL's f32 coordinates",
                        word(&s["name"])
                    ));
                }
            }
            let of = |s: &serde_json::Value| s["triangles"].as_u64().unwrap();
            let triangles: u64 = list("solids").iter().map(of).sum();
            let count = list("solids").len();
            lines.push(format!(
                "volar stl: wrote {o}: {count} solid{}, {triangles} triangles",
                if count == 1 { "" } else { "s" }
            ));
            for s in list("solids") {
                solids += 1;
                let num = |x: &serde_json::Value| x.as_f64().unwrap();
                let mut line = format!(
                    "volar stl: {}: {} triangles, area {}, volume {}",
                    word(&s["name"]),
                    of(&s),
                    num(&s["area"]),
                    num(&s["volume"])
                );
                for axis in ["x", "y", "z"] {
                    let r = &s["bounds"][axis];
                    line += &format!(", {axis} {} to {}", num(&r[0]), num(&r[1]));
                }
                let edges = &s["edges"];
                line += &format!(", edges {} to {}", num(&edges[0]), num(&edges[1]));
                let thin = &s["thinnest"];
                if !thin.is_null() {
                    let t = num(&thin["thickness"]);
                    line += &format!(", thinnest section {}: {t}", thin["section"]);
                    // Every tail has a thickness here, given or its own.
                    assert!(t > 0.0, "{name} {args:?}: {thin}");
                }
                let nose = &s["nose"];
                assert_eq!(nose.is_null(), thin.is_null());
                if !nose.is_null() {
                    let edge = num(&nose["edge"]);
                    line += &format!(", coarsest nose section {}: {edge}", nose["section"]);
                    assert!(edge > 0.0, "{name} {args:?}: {nose}");
                }
                lines.push(line);
            }
            for p in list("overlaps") {
                overlaps += 1;
                lines.push(format!(
                    "volar stl: note: {} and {} overlap",
                    word(&p[0]),
                    word(&p[1])
                ));
            }
            // The object has the pairs alone.
            if !list("overlaps").is_empty() {
                lines.push(ADVICE.to_string());
            }
            // The note on collapsed triangles has the names as AVL gives them.
            let in_file = |l: &str| -> Option<String> {
                let (head, rest) = l.split_once(" triangles of ")?;
                let (name, tail) = rest.split_once(" collapse in ")?;
                let safe = |c: char| c.is_ascii_alphanumeric() || "_-.".contains(c);
                let parts: Vec<&str> = name.split(|c| !safe(c)).filter(|p| !p.is_empty()).collect();
                let name = parts.join("_");
                Some(format!("{head} triangles of {name} collapse in {tail}"))
            };
            let got: Vec<String> = err
                .lines()
                .filter(|l| !l.starts_with(AIRFOIL))
                .map(|l| in_file(l).unwrap_or_else(|| l.to_string()))
                .collect();
            assert_eq!(lines, got, "{name} {args:?}");

            // The airfoils: `volar check --airfoils --json`'s, without the skipped surface's.
            let check = volar(&runs_dir(), &["check", &name, "--airfoils", "--json"]);
            let check: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
            let mut want = check["airfoils"].as_array().unwrap().clone();
            if args == few {
                want.retain(|a| {
                    a["surface_name"].as_str().unwrap().trim().to_lowercase() != "wing"
                });
            }
            assert_eq!(list("airfoils"), want, "{name} {args:?}");
        }
    }
    assert_eq!(
        (solids, skipped, overlaps, collapsed, warned),
        (284, 151, 27, 46, 13)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T2698: a new file, `--scale m`'s factor, and `--json` without `--info`.
#[test]
fn json_scale_and_use() {
    let dir = scratch("json-use");
    let out = dir.join("new.vtk");
    let (v, _) = run_json("bd.avl", &["--scale", "m", "--format", "vtk"], &out);
    assert_eq!(
        (&v["replaced"], &v["format"]),
        (&false.into(), &"vtk".into())
    );
    let factor = volar_geom::solids::mass_file_metres(&runs_dir().join("bd.mass")).unwrap();
    assert_eq!(v["scale"], factor);
    let c = expected("bd.avl").scaled(factor).unwrap();
    assert_eq!(v["solids"][0]["area"], c.solids[0].info().area);
    let r = volar(&runs_dir(), &["stl", "bd.avl", "--json", "-o", "x.stl"]);
    assert_eq!((r.status.code(), r.stdout.len()), (Some(2), 0));
    assert!(text(&r.stderr).contains("--info"), "{}", text(&r.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}
