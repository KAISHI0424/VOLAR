//! T633: `volar stl <file.avl> -o out.stl`.
//!
//! On every sample: the file written is, byte for byte, the binary STL of
//! the case's solids (24 points per body ring, touching surface/image
//! pairs merged); stderr is exact (the file's warnings, one note per
//! skipped surface or body, the summary); the STL reads back with the
//! solid names in its header and the right triangle count, and every
//! solid, sliced from the read-back triangles (f32 corners), passes the
//! watertight checker with one closed shell; the names and triangle counts
//! equal `tests/data/stl-cli.txt` (regenerate with
//! `VOLAR_UPDATE_SNAPSHOTS=1`). A case with nothing to mesh, a refused file,
//! a missing file and an unwritable output give exact errors and write no
//! file; without `-o` the STL goes beside the `.avl` file.

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
use volar_geom::solids::{CaseSolids, SolidKind, case_solids};
use volar_geom::watertight::check;
use volar_testdata::{runs_dir, workspace_root};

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
    let dir = std::env::temp_dir().join(format!("volar-stl-{}-{tag}", volar_testdata::test_id()));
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

/// What `volar stl` should write for a sample: the merged case solids.
fn expected_solids(name: &str) -> (CaseSolids, bool, Vec<u8>) {
    let dir = runs_dir();
    let bytes = std::fs::read(dir.join(name)).unwrap();
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, &dir).unwrap();
    let c = case_solids(&file, &dir, latin1, 24)
        .unwrap()
        .with_touching_pairs_merged(&file);
    // The file's warnings as `volar check` prints them.
    let check = volar(&dir, &["check", name]);
    let mut warnings = Vec::new();
    for line in check.stdout.split_inclusive(|&b| b == b'\n') {
        if line.windows(11).any(|w| w == b": warning: ") {
            warnings.extend_from_slice(line);
        }
    }
    (c, latin1, warnings)
}

fn skip_lines(c: &CaseSolids) -> String {
    c.skipped
        .iter()
        .map(|s| {
            let kind = match s.kind {
                SolidKind::Surface { .. } | SolidKind::SurfaceImage { .. } => "surface",
                SolidKind::Body { .. } | SolidKind::BodyImage { .. } => "body",
            };
            // T3333: the samples h.avl and longwing.avl have one flat section each.
            let gives = if s.reason.contains(" has no thickness, unlike ") {
                "; --flat-thickness gives it one"
            } else {
                ""
            };
            format!(
                "volar stl: skipped {kind} {}: {}{gives}\n",
                s.name, s.reason
            )
        })
        .collect()
}

#[test]
fn every_sample() {
    let out_dir = scratch("all");
    let mut lines = Vec::new();
    let (mut written, mut empty) = (0, 0);
    for name in samples() {
        let (c, _, warnings) = expected_solids(&name);
        let out_path = out_dir.join(name.replace(".avl", ".stl"));
        let out_arg = out_path.display().to_string();
        let out = volar(&runs_dir(), &["stl", &name, "-o", &out_arg]);
        assert!(out.stdout.is_empty(), "{name}");
        let mut want_err = text(&warnings) + &skip_lines(&c);
        if c.solids.is_empty() {
            want_err += &format!("volar stl: nothing in {name} can be meshed; no STL written\n");
            assert_eq!(out.status.code(), Some(1), "{name}");
            assert_eq!(text(&out.stderr), want_err, "{name}");
            assert!(!out_path.exists(), "{name}");
            lines.push(format!("{name}: nothing to mesh"));
            empty += 1;
            continue;
        }
        assert_eq!(out.status.code(), Some(0), "{name}: {}", text(&out.stderr));
        assert!(c.f32_collapsed().is_empty(), "{name}");
        let triangles: usize = c.solids.iter().map(|s| s.triangles.len()).sum();
        let plural =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        want_err += &format!(
            "volar stl: wrote {out_arg}: {}, {}\n",
            plural(c.solids.len(), "solid", "solids"),
            plural(triangles, "triangle", "triangles")
        );
        assert_eq!(text(&out.stderr), want_err, "{name}");

        let bytes = std::fs::read(&out_path).unwrap();
        assert_eq!(bytes, c.binary_stl().unwrap(), "{name}");
        let back = volar_io::stl::read_binary(&bytes).unwrap();
        assert_eq!(back.facets.len(), triangles, "{name}");
        let stl_names: Vec<String> = c.stl_solids().into_iter().map(|s| s.name).collect();
        assert_eq!(
            back.volar_name(),
            Some(volar_geom::solids::binary_header_name(&stl_names).as_str()),
            "{name}"
        );
        // Each solid, as the STL stores it, is closed.
        let mut at = 0;
        for (s, stl_name) in c.solids.iter().zip(&stl_names) {
            let n = s.triangles.len();
            let tris: Vec<_> = back.facets[at..at + n].iter().map(|f| f.triangle).collect();
            let w = check(&tris).unwrap_or_else(|e| panic!("{name} {stl_name}: {e}"));
            assert_eq!(w.euler(), 2, "{name} {stl_name}");
            assert!(w.volume > 0.0, "{name} {stl_name}");
            lines.push(format!("{name}: {stl_name} {n}"));
            at += n;
        }
        written += 1;
    }
    println!("{written} written, {empty} with nothing to mesh");
    // 31 samples have no surface with thickness and no body (flat default
    // sections only; T661 will give those plates).
    assert_eq!((written, empty), (24, 31));
    let snapshot = lines.join("\n") + "\n";
    let path = workspace_root().join("tests/data/stl-cli.txt");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &snapshot).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(snapshot, want, "tests/data/stl-cli.txt");
    std::fs::remove_dir_all(&out_dir).unwrap();
}

/// Without `-o` the STL is `<file>.stl` beside the `.avl` file.
#[test]
fn default_output_beside_the_file() {
    let dir = scratch("default");
    for f in ["vanilla.avl", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let out = volar(&dir, &["stl", "vanilla.avl"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out.stderr),
        "volar stl: skipped surface H-stab: section at line 72: section has no thickness\n\
         volar stl: skipped surface V-stab: section at line 96: section has no thickness\n\
         volar stl: wrote vanilla.stl: 1 solid, 590 triangles\n"
    );
    let (c, _, _) = expected_solids("vanilla.avl");
    assert_eq!(
        std::fs::read(dir.join("vanilla.stl")).unwrap(),
        c.binary_stl().unwrap()
    );
    // The same command again replaces it with the same bytes, and says so
    // (T2695), by its default name or with -o; another file is new.
    std::fs::write(dir.join("vanilla.stl"), "old").unwrap();
    let first = text(&out.stderr);
    for (args, says) in [
        (&["stl", "vanilla.avl"][..], "replaced vanilla.stl"),
        (
            &["stl", "vanilla.avl", "--output", "vanilla.stl"],
            "replaced vanilla.stl",
        ),
        (&["stl", "vanilla.avl", "-o", "new.stl"], "wrote new.stl"),
    ] {
        let again = volar(&dir, args);
        assert_eq!(again.status.code(), Some(0));
        assert_eq!(
            text(&again.stderr),
            first.replace("wrote vanilla.stl", says)
        );
        assert_eq!(
            std::fs::read(dir.join("vanilla.stl")).unwrap(),
            c.binary_stl().unwrap()
        );
    }
    // A folder of that name is neither: it can't be written.
    std::fs::create_dir(dir.join("d.stl")).unwrap();
    let folder = volar(&dir, &["stl", "vanilla.avl", "-o", "d.stl"]);
    assert_eq!(folder.status.code(), Some(1));
    let err = text(&folder.stderr);
    assert!(err.contains("volar stl: can't write d.stl: "), "{err}");
    assert!(!err.contains("replaced") && !err.contains("wrote"), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3333: a wing with an airfoil on two sections of three, one and none:
/// the note names the lines of the flat ones and the option.
#[test]
fn flat_sections_beside_others() {
    let dir = scratch("some-flat");
    let model = |sections: [&str; 3]| {
        let mut text =
            String::from("Test\n0.0\n0 0 0.0\n10 2 5\n0 0 0\nSURFACE\nWing\n8 1.0 10 1.0\n");
        for (y, airfoil) in sections.iter().enumerate() {
            text.push_str(&format!("SECTION\n0 {y} 0 2 0\n{airfoil}"));
        }
        // A second surface, so that there is something to write.
        text.push_str("SURFACE\nFin\n8 1.0 10 1.0\nSECTION\n5 0 0 1 0\nNACA\n0009\nSECTION\n5 0 2 1 0\nNACA\n0009\n");
        std::fs::write(dir.join("w.avl"), text).unwrap();
    };
    let missing = "(is an AFILE or NACA line missing?)";
    let naca = "NACA\n0012\n";
    let run = |args: &[&str]| {
        let out = volar(&dir, &[&["stl", "w.avl", "-o", "w.stl"], args].concat());
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        text(&out.stderr)
    };
    let cases = [
        (
            [naca, naca, ""],
            format!(
                "section at line 18 has no thickness, unlike the surface's other sections \
                 {missing}; --flat-thickness gives it one"
            ),
        ),
        (
            ["", naca, ""],
            format!(
                "sections at lines 10 and 16 have no thickness, unlike the surface's other section \
                 {missing}; --flat-thickness gives them one"
            ),
        ),
        (
            ["", "", ""],
            "section at line 10: section has no thickness".to_string(),
        ),
    ];
    for (sections, why) in cases {
        model(sections);
        let said = run(&[]);
        let first = said.lines().next().unwrap();
        assert_eq!(first, format!("volar stl: skipped surface Wing: {why}"));
        let given = run(&["--flat-thickness=0.12"]);
        assert!(!given.contains("skipped"), "{given}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn errors() {
    let dir = runs_dir();
    // A missing file.
    let os = std::fs::read(dir.join("no-such-file.avl"))
        .unwrap_err()
        .to_string();
    let out = volar(&dir, &["stl", "no-such-file.avl", "-o", "x.stl"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        format!("volar stl: can't read no-such-file.avl: {os}\n")
    );
    assert!(!dir.join("x.stl").exists());

    // A file AVL refuses: check's own error.
    let quirks = workspace_root().join("tests/data/avl-quirks");
    let mut refused = None;
    'find: for sub in std::fs::read_dir(&quirks).unwrap() {
        let sub = sub.unwrap().path();
        if !sub.is_dir() {
            continue;
        }
        let mut names: Vec<_> = std::fs::read_dir(&sub)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".avl"))
            .collect();
        names.sort();
        for n in names {
            if !volar(&sub, &["check", &n]).status.success() {
                refused = Some((sub.clone(), n));
                break 'find;
            }
        }
    }
    let (sub, n) = refused.unwrap();
    let scratch_dir = scratch("refused");
    let target = scratch_dir.join("r.stl").display().to_string();
    let out = volar(&sub, &["stl", &n, "-o", &target]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stderr, volar(&sub, &["check", &n]).stderr);
    assert!(!scratch_dir.join("r.stl").exists());

    // An output folder that doesn't exist.
    let target = scratch_dir.join("no-folder/v.stl");
    let os = std::fs::write(&target, b"").unwrap_err().to_string();
    let target = target.display().to_string();
    let out = volar(&dir, &["stl", "vanilla.avl", "-o", &target]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "volar stl: skipped surface H-stab: section at line 72: section has no thickness\n\
         volar stl: skipped surface V-stab: section at line 96: section has no thickness\n"
            .to_string()
            + &format!("volar stl: can't write {target}: {os}\n")
    );
    std::fs::remove_dir_all(&scratch_dir).unwrap();

    // Usage.
    let out = volar(&dir, &["stl"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        text(&out.stderr),
        "error: the following required arguments were not provided:\n  <FILE>\n\n\
         Usage: volar stl <FILE>\n\nFor more information, try '--help'.\n"
    );
}
