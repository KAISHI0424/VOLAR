//! T634: `volar stl` options `--ascii`, `--chord-points N` and
//! `--body-points N`.
//!
//! - `--ascii` writes the library's ASCII STL byte for byte on every sample,
//!   and vanilla at 5 chord points equals the snapshot
//!   `tests/data/stl-vanilla-low.stl` (regenerate with
//!   `VOLAR_UPDATE_SNAPSHOTS=1`).
//! - `--chord-points N`: every sample's file equals the library's solids
//!   with the wings resampled; each wing solid gains exactly `4 I + 4`
//!   triangles per added point (`I` lofted intervals: a surface's sections
//!   less one, doubled for a surface merged with its image), and vanilla's
//!   merged wing has `12 N - 10` triangles for every N from 2 to 40.
//! - `--body-points N`: each body solid has a fixed multiple of N
//!   triangles (`2 (M - 1)` per ring interval less one per pointed end,
//!   plus one fan per flat end), for N from 3 to 40; `--body-points 24`
//!   is the default byte for byte.
//! - Bad counts are usage errors (exit 2) with the exact text.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_geom::loft::MeshOptions;
use volar_geom::solids::{CaseSolids, SolidKind, case_solids};
use volar_testdata::{exact_match_tol, runs_dir, workspace_root};

fn volar(dir: &Path, args: &[&str]) -> Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// `got` equals `want` word by word, except that words that read as numbers
/// may differ by `tol` of the largest number in `want`.
fn assert_close_text(got: &str, want: &str, tol: f64) {
    let g: Vec<&str> = got.split_whitespace().collect();
    let w: Vec<&str> = want.split_whitespace().collect();
    assert_eq!(g.len(), w.len());
    let peak = w
        .iter()
        .filter_map(|x| x.parse::<f64>().ok())
        .fold(0.0f64, |m, v| m.max(v.abs()));
    for (a, b) in g.iter().zip(&w) {
        match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(x), Ok(y)) => assert!((x - y).abs() <= tol * peak, "{a} vs {b}"),
            _ => assert_eq!(a, b),
        }
    }
    // Same line layout too.
    assert_eq!(got.lines().count(), want.lines().count());
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

fn scratch(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("volar-stlopt-{}-{tag}", volar_testdata::test_id()));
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

fn load(name: &str) -> (volar_io::avl::AvlFile, bool) {
    let bytes = std::fs::read(runs_dir().join(name)).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    (
        volar_geom::input::load_avl_bytes(&bytes, &runs_dir()).unwrap(),
        latin1,
    )
}

/// The solids `volar stl` should write, built from the library directly.
fn expected(name: &str, chord_points: Option<usize>, body_points: usize) -> CaseSolids {
    let (file, latin1) = load(name);
    let dir = runs_dir();
    let mut c = case_solids(&file, &dir, latin1, body_points).unwrap();
    if chord_points.is_some() {
        let o = MeshOptions {
            chord_points,
            ..MeshOptions::default()
        };
        c = c.with_wing_options(&file, &dir, &o).unwrap();
    }
    c.with_touching_pairs_merged(&file)
}

/// Runs `volar stl NAME ARGS -o OUT` in the samples' folder; the written
/// bytes (None when nothing was written) and stderr.
fn run_stl(name: &str, args: &[&str], out: &Path) -> (Option<Vec<u8>>, String, i32) {
    let _ = std::fs::remove_file(out);
    let o = out.display().to_string();
    let mut all = vec!["stl", name];
    all.extend_from_slice(args);
    all.extend_from_slice(&["-o", &o]);
    let r = volar(&runs_dir(), &all);
    assert!(r.stdout.is_empty());
    (
        std::fs::read(out).ok(),
        text(&r.stderr),
        r.status.code().unwrap(),
    )
}

/// (name, triangle count) of each solid of an ASCII STL.
fn ascii_counts(bytes: &[u8]) -> Vec<(String, usize)> {
    volar_io::stl::read_ascii(&text(bytes))
        .unwrap()
        .into_iter()
        .map(|s| (s.name, s.facets.len()))
        .collect()
}

#[test]
fn ascii_every_sample() {
    let dir = scratch("ascii");
    let out = dir.join("a.stl");
    let mut written = 0;
    for name in samples() {
        let c = expected(&name, None, 24);
        let (bytes, err, code) = run_stl(&name, &["--ascii"], &out);
        // The notes and summary are the binary run's.
        let (_, bin_err, bin_code) = run_stl(&name, &[], &out);
        assert_eq!((err.as_str(), code), (bin_err.as_str(), bin_code), "{name}");
        if c.solids.is_empty() {
            assert_eq!((bytes, code), (None, 1), "{name}");
            continue;
        }
        assert_eq!(code, 0, "{name}");
        let bytes = bytes.unwrap();
        assert_eq!(text(&bytes), c.ascii_stl().unwrap(), "{name}");
        // Read back: the solids' names and exact corners.
        let back = volar_io::stl::read_ascii(&text(&bytes)).unwrap();
        let want = c.stl_solids();
        assert_eq!(back.len(), want.len(), "{name}");
        for (b, w) in back.iter().zip(&want) {
            assert_eq!(b.name, w.name, "{name}");
            let corners: Vec<_> = b.facets.iter().map(|t| t.triangle.vertices).collect();
            let want: Vec<_> = w.triangles.iter().map(|t| t.vertices).collect();
            assert_eq!(corners, want, "{name} {}", w.name);
        }
        written += 1;
    }
    assert_eq!(written, 24);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ascii_vanilla_low_snapshot() {
    let dir = scratch("snap");
    let out = dir.join("v.stl");
    let (bytes, err, code) = run_stl("vanilla.avl", &["--ascii", "--chord-points", "5"], &out);
    assert_eq!(code, 0);
    assert_eq!(
        err,
        format!(
            "volar stl: skipped surface H-stab: section at line 72: section has no thickness\n\
             volar stl: skipped surface V-stab: section at line 96: section has no thickness\n\
             volar stl: wrote {}: 1 solid, 50 triangles\n",
            out.display()
        )
    );
    let bytes = bytes.unwrap();
    let path = workspace_root().join("tests/data/stl-vanilla-low.stl");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    // The snapshot was written with glibc's libm (Linux), where it must be
    // equal byte for byte; elsewhere the cosine spacing may move a last
    // digit, so numbers may differ by 1e-12 of the file's largest
    // (Kaishi's exact-match rule, 2026-12-07) and all other text must not.
    match exact_match_tol() {
        None => assert_eq!(text(&bytes), want),
        Some(tol) => assert_close_text(&text(&bytes), &want, tol),
    }
    assert_eq!(
        text(&bytes),
        expected("vanilla.avl", Some(5), 24).ascii_stl().unwrap()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Lofted intervals of each wing solid of `c`, by solid index.
fn intervals(name: &str, c: &CaseSolids) -> Vec<Option<usize>> {
    let (file, _) = load(name);
    c.solids
        .iter()
        .map(|s| match s.kind {
            SolidKind::Surface { index } | SolidKind::SurfaceImage { index } => {
                let k = file.surfaces[index].sections.len() - 1;
                let merged = matches!(s.kind, SolidKind::Surface { .. })
                    && file.surfaces[index].y_duplicate.is_some()
                    && !c
                        .solids
                        .iter()
                        .any(|o| o.kind == SolidKind::SurfaceImage { index });
                Some(if merged { 2 * k } else { k })
            }
            _ => None,
        })
        .collect()
}

#[test]
fn chord_points_every_sample() {
    let dir = scratch("chord");
    let out = dir.join("c.stl");
    let mut wings = 0;
    for name in samples() {
        let base = expected(&name, None, 24);
        if base.solids.is_empty() {
            continue;
        }
        let mut counts = Vec::new();
        for n in [8, 9, 10] {
            let c = expected(&name, Some(n), 24);
            let arg = n.to_string();
            let (bytes, err, code) = run_stl(&name, &["--chord-points", &arg], &out);
            assert_eq!(code, 0, "{name} {n}: {err}");
            assert_eq!(bytes.unwrap(), c.binary_stl().unwrap(), "{name} {n}");
            assert!(c.f32_collapsed().is_empty(), "{name} {n}");
            let (ascii, _, _) = run_stl(&name, &["--ascii", "--chord-points", &arg], &out);
            counts.push(ascii_counts(&ascii.unwrap()));
        }
        let iv = intervals(&name, &expected(&name, Some(8), 24));
        for (i, inter) in iv.iter().enumerate() {
            let t: Vec<usize> = counts.iter().map(|c| c[i].1).collect();
            match inter {
                Some(k) => {
                    assert_eq!(t[1] - t[0], 4 * k + 4, "{name} solid {i}");
                    assert_eq!(t[2] - t[1], 4 * k + 4, "{name} solid {i}");
                    wings += 1;
                }
                // Bodies don't change.
                None => assert!(t[0] == t[1] && t[1] == t[2], "{name} solid {i}"),
            }
        }
    }
    assert_eq!(wings, 37);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn vanilla_wing_formula() {
    let dir = scratch("formula");
    let out = dir.join("v.stl");
    for n in 2..=40usize {
        let arg = n.to_string();
        let (bytes, _, code) = run_stl("vanilla.avl", &["--ascii", "--chord-points", &arg], &out);
        assert_eq!(code, 0, "{n}");
        // Two intervals (wing and image merged), sharp leading edge, blunt
        // trailing edge: 4 (N - 1) per interval on the surfaces, 2 per
        // interval on the trailing edge strip, 2 N - 3 per tip cap.
        assert_eq!(
            ascii_counts(&bytes.unwrap()),
            [("Wing".to_string(), 12 * n - 10)],
            "{n}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn body_points() {
    let dir = scratch("body");
    let out = dir.join("b.stl");
    let mut bodies = 0;
    for name in samples() {
        let base = expected(&name, None, 24);
        let is_body =
            |k: SolidKind| matches!(k, SolidKind::Body { .. } | SolidKind::BodyImage { .. });
        if !base.solids.iter().any(|s| is_body(s.kind)) {
            continue;
        }
        // The default is 24.
        let (default, _, _) = run_stl(&name, &[], &out);
        let (with24, _, _) = run_stl(&name, &["--body-points", "24"], &out);
        assert_eq!(default, with24, "{name}");
        let per_point: Vec<Option<usize>> = base
            .solids
            .iter()
            .map(|s| {
                is_body(s.kind).then(|| {
                    assert_eq!(s.triangles.len() % 24, 0, "{name} {}", s.name);
                    s.triangles.len() / 24
                })
            })
            .collect();
        for p in [3usize, 4, 5, 7, 16, 40] {
            let arg = p.to_string();
            let c = expected(&name, None, p);
            let (bytes, err, code) = run_stl(&name, &["--body-points", &arg], &out);
            assert_eq!(code, 0, "{name} {p}: {err}");
            assert_eq!(bytes.unwrap(), c.binary_stl().unwrap(), "{name} {p}");
            let (ascii, _, _) = run_stl(&name, &["--ascii", "--body-points", &arg], &out);
            let counts = ascii_counts(&ascii.unwrap());
            for (i, k) in per_point.iter().enumerate() {
                match k {
                    Some(k) => assert_eq!(counts[i].1, k * p, "{name} {p} solid {i}"),
                    None => assert_eq!(
                        counts[i].1,
                        base.solids[i].triangles.len(),
                        "{name} {p} solid {i}"
                    ),
                }
            }
        }
        bodies += per_point.iter().flatten().count();
    }
    assert_eq!(bodies, 9);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn bad_counts_are_usage_errors() {
    let dir = scratch("bad");
    let out = dir.join("x.stl");
    for (flag, value, min) in [
        ("--chord-points", "1", 2),
        ("--chord-points", "0", 2),
        ("--chord-points", "-3", 2),
        ("--chord-points", "x", 2),
        ("--chord-points", "2.5", 2),
        ("--chord-points", "", 2),
        ("--body-points", "2", 3),
        ("--body-points", "0", 3),
        ("--body-points", "1e3", 3),
    ] {
        // `--flag=value`, so clap doesn't read `-3` as an option.
        let arg = format!("{flag}={value}");
        let (bytes, err, code) = run_stl("vanilla.avl", &[&arg], &out);
        assert_eq!(code, 2, "{flag} {value}");
        assert_eq!(bytes, None, "{flag} {value}");
        let shown = if flag == "--chord-points" {
            "--chord-points <N>"
        } else {
            "--body-points <N>"
        };
        assert_eq!(
            err,
            format!(
                "error: invalid value '{value}' for '{shown}': must be a whole number from {min} up\n\n\
                 For more information, try '--help'.\n"
            ),
            "{flag} {value}"
        );
    }
    // The smallest counts work.
    let (_, _, code) = run_stl(
        "bd.avl",
        &["--chord-points", "2", "--body-points", "3"],
        &out,
    );
    assert_eq!(code, 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn help_text() {
    let r = volar(&runs_dir(), &["stl", "--help"]);
    assert_eq!(r.status.code(), Some(0));
    assert_eq!(
        text(&r.stdout),
        "Write the surfaces (with airfoil thickness) and bodies of a configuration (.avl) as one STL, OBJ or VTK file, a named solid each\n\
         \n\
         Usage: volar stl [OPTIONS] <FILE>\n\
         \n\
         Arguments:\n\
         \x20 <FILE>  The .avl file\n\
         \n\
         Options:\n\
         \x20 -o, --output <OUT>               The file to write [default: FILE with the format's extension]\n\
         \x20     --format <FORMAT>            The file format: stl, obj (Wavefront OBJ, a group per solid) or vtk (VTK legacy PolyData for ParaView, a solid_id per cell) [default: stl] [possible values: stl, obj, vtk]\n\
         \x20     --ascii                      Write ASCII STL (a `solid NAME` block per solid, numbers that read back exactly) instead of binary\n\
         \x20     --chord-points <N>           Resample every wing section to N points along the chord, on each of the upper and lower surfaces (cosine spacing, dense at the edges) [default: each airfoil's own points]\n\
         \x20     --sharp-te <FRACTION>        Close every blunt trailing edge whose gap is at most FRACTION of the chord (both edge points move to their midpoint), so the thin edge strip of sliver triangles goes away [default: keep every edge as the airfoil gives it]\n\
         \x20     --flat-thickness <FRACTION>  Give sections that have no thickness (no airfoil in the .avl file, or only a camber line) the thickness of a NACA 4-digit section, FRACTION of the chord at its thickest, so flat tails and fins are written too [default: leave such surfaces out]\n\
         \x20     --skip <NAME>                Leave out the surface or body NAME (as the .avl file names it, in any case) and its YDUPLICATE image; may be given again\n\
         \x20     --body-points <N>            Points around each body ring [default: 24]\n\
         \x20     --scale <K|m>                Multiply every coordinate by K, or give m to convert to metres with the Lunit of FILE's .mass file (FILE with the extension .mass; units m, cm, mm, ft, in)\n\
         \x20     --info                       Also print each solid's triangle count, area, enclosed volume, bounding box, shortest and longest triangle edge, thinnest section and longest edge at a wing's nose (after any scaling) and each section's airfoil on stderr, and name the pairs of solids that overlap\n\
         \x20     --json                       With --info, print it all, the notes and the warnings too, as one JSON object on standard output instead\n\
         \x20 -q, --quiet                      Leave out the .avl and .run files' warnings on stderr (errors are still printed)\n\
         \x20 -h, --help                       Print help\n\
         \x20 -V, --version                    Print version\n"
    );
}
