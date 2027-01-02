//! T190: `volar check <file.avl>`, run as a user runs it.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_cli::check::NOTES_LINE;
use volar_io::avl::{AvlFile, parse_avl_in};
use volar_testdata::{outputs_dir, sample_cases, sample_path, workspace_root};

/// Run `volar check <name>` in `dir`.
fn check(dir: &Path, name: &str) -> std::process::Output {
    Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(["check", name])
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

/// The first line of `volar check`'s error output (T610), with its line end,
/// after checking the snippet under it: a header naming
/// `name:line:column`, the file's lines around the error as the file's own
/// bytes (the error's line itself where it exists and has no tab), and the
/// closing line.
fn error_line(stderr: &[u8], name: &str, src: &[u8]) -> String {
    let lossy = String::from_utf8_lossy(stderr).into_owned();
    let cut = stderr
        .iter()
        .position(|&b| b == b'\n')
        .expect("an error line")
        + 1;
    let (first, rest) = stderr.split_at(cut);
    let first = String::from_utf8_lossy(first).into_owned();
    let loc = first
        .strip_prefix(&format!("{name}:"))
        .and_then(|r| r.split(": error: ").next())
        .unwrap_or_else(|| panic!("{lossy}"));
    let (line, _) = loc.split_once(':').unwrap();
    let line: usize = line.parse().unwrap();
    let header = format!(",-[{name}:{loc}]\n");
    let head_end = rest.iter().position(|&b| b == b'\n').unwrap() + 1;
    let head = String::from_utf8_lossy(&rest[..head_end]);
    assert!(
        head.trim_start_matches(' ') == header && head.starts_with("   "),
        "{lossy}"
    );
    assert!(rest.ends_with(b"`----\n"), "{lossy}");
    let source = src.split(|&b| b == b'\n').nth(line - 1);
    if let Some(l) = source.map(|l| l.strip_suffix(b"\r").unwrap_or(l))
        && !l.is_empty()
        && !l.contains(&b'\t')
        && !l.contains(&b'\r')
    {
        let want = [&b" | "[..], l, b"\n"].concat();
        assert!(
            rest.windows(want.len()).any(|w| w == want),
            "{name}: line {line} not shown:\n{lossy}"
        );
    }
    first
}

/// The surface and body counts AVL prints, images included.
fn counts(f: &AvlFile) -> (usize, usize) {
    let s = f
        .surfaces
        .iter()
        .map(|s| 1 + usize::from(s.y_duplicate.is_some()))
        .sum();
    let b = f
        .bodies
        .iter()
        .map(|b| 1 + usize::from(b.y_duplicate.is_some()))
        .sum();
    (s, b)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What `volar check` must print for a UTF-8 file that loads.
fn expected_report(dir: &Path, name: &str, f: &AvlFile) -> String {
    String::from_utf8(expected_report_read(dir, name, f, false)).unwrap()
}

/// The file's text as `volar check` prints it: Latin-1 bytes for a file
/// read as Latin-1 (T236), unless the text has a character past U+00FF.
fn file_bytes(text: &str, latin1: bool) -> Vec<u8> {
    volar_io::text::latin1_bytes(text)
        .filter(|_| latin1)
        .unwrap_or_else(|| text.as_bytes().to_vec())
}

/// [`expected_report`] for a file read as Latin-1 when `latin1`, as bytes.
fn expected_report_read(dir: &Path, name: &str, f: &AvlFile, latin1: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for w in &f.warnings {
        out.extend(format!("{name}:{}: warning: ", w.line).bytes());
        out.extend(file_bytes(&w.message, latin1));
        out.push(b'\n');
    }
    let mut tail = String::new();
    // T3573: the controls that a run file can't name (misread_controls.rs).
    let misread = volar_geom::input::MisreadControl::of(f);
    let misread = misread.iter().map(ToString::to_string);
    // T3631: the sections without an airfoil among cambered ones
    // (volar-geom's bare_sections.rs).
    let bare = volar_geom::bare_sections::BareSections::of(f, dir);
    let notes: String = misread
        .chain(bare.iter().map(ToString::to_string))
        // T4046, T4047 (volar-geom's turned_fins.rs and lone_halves.rs; no
        // sample has one).
        .chain(
            volar_geom::turned_fins::TurnedFin::of(f, dir)
                .iter()
                .map(ToString::to_string),
        )
        .chain(
            volar_geom::lone_halves::LoneHalf::of(f)
                .iter()
                .map(ToString::to_string),
        )
        // T4049, T4051 (volar-geom's reference_size.rs).
        .chain(
            volar_geom::reference_size::ReferenceDoubt::of(f, dir)
                .iter()
                .map(ToString::to_string),
        )
        .map(|c| format!("{name}: note: {c}\n"))
        .collect();
    if latin1 {
        tail += &format!("{name}: note: read as Latin-1: the file is not UTF-8\n");
    }
    tail += &volar_geom::input::LoadSummary::of(f).unwrap().avl_text();
    let (s, b) = counts(f);
    tail += &format!(
        "{name}: loaded, {} and {} (images included), {}\n",
        plural(s, "surface", "surfaces"),
        plural(b, "body", "bodies"),
        plural(f.warnings.len(), "warning", "warnings"),
    );
    // T2777: surfaces without a strip.
    if !f.surfaces.is_empty() && volar_geom::input::LoadSummary::of(f).unwrap().strips == 0 {
        tail += &format!(
            "{name}: note: no surface has strips: the surfaces carry no load, as in AVL\n"
        );
    } else {
        // T3085: each surface without vortex elements (no scenario file is
        // without any: `no_vortices.rs`).
        for s in f.surfaces.iter().filter(|s| s.n_chord <= 0) {
            tail += &format!(
                "{name}: note: surface `{}` has no vortex elements (Nchordwise is below 1): it \
                 carries no load, as in AVL\n",
                s.name
            );
        }
    }
    let bare = tail.ends_with(" as in AVL\n");
    out.extend(tail.bytes());
    out.extend(file_bytes(&notes, latin1));
    // T4066: the page on them, once.
    if bare || !notes.is_empty() {
        out.extend(format!("{NOTES_LINE}\n").bytes());
    }
    out
}

/// AVL's own summary after `LOAD` of a scenario file (`<folder>/<name>`),
/// from `tests/data/load-summary.txt` (T254).
fn avl_summary(key: &str) -> String {
    let text = std::fs::read_to_string(workspace_root().join("tests/data/load-summary.txt"))
        .unwrap()
        .replace("\r\n", "\n");
    let start = text
        .find(&format!("\n== {key}\n"))
        .unwrap_or_else(|| panic!("no AVL summary for {key}"))
        + key.len()
        + 5;
    let end = text[start..]
        .find("\n== ")
        .map_or(text.len(), |e| start + e + 1);
    let block = &text[start..end];
    assert!(block.starts_with(" Mach ="), "{key}: {block}");
    block.to_string()
}

fn avl_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            avl_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "avl") {
            out.push(p);
        }
    }
}

/// `f` with its file-name warnings as `volar check` prints them when run in
/// the file's folder `dir` with a bare file name: the shape file tried is
/// then relative, in the current folder (T622), not under `dir`.
fn as_run_in_folder(mut f: volar_io::avl::AvlFile, dir: &Path) -> volar_io::avl::AvlFile {
    let dir: PathBuf = dir.components().collect();
    let prefix = format!("tried {}{}", dir.display(), std::path::MAIN_SEPARATOR);
    let folder = format!(", in folder {}", dir.display());
    for w in &mut f.warnings {
        w.message = w
            .message
            .replace(&prefix, "tried ")
            .replace(&folder, ", in the current folder");
    }
    f
}

/// Every scenario file checked against AVL in `tests/data/avl-quirks/`:
/// output and exit code exactly as the library's result says.
#[test]
fn every_scenario_file() {
    let mut files = Vec::new();
    avl_files(&workspace_root().join("tests/data/avl-quirks"), &mut files);
    files.sort();
    let (mut loaded, mut refused, mut notes) = (0, 0, 0);
    // Outputs that quote a Latin-1 file's own (non-UTF-8) bytes (T236).
    let mut latin1_bytes_out = 0;
    for path in &files {
        let dir = path.parent().unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        let src = std::fs::read(path).unwrap();
        let out = check(dir, name);
        match volar_geom::input::load_avl_bytes(&src, dir) {
            Ok(f) => {
                let f = as_run_in_folder(f, dir);
                assert_eq!(out.status.code(), Some(0), "{name}");
                let latin1 = volar_io::text::decode(&src).latin1;
                notes += usize::from(latin1);
                let want = expected_report_read(dir, name, &f, latin1);
                assert_eq!(
                    out.stdout,
                    want,
                    "{name}:\n{}",
                    String::from_utf8_lossy(&out.stdout)
                );
                latin1_bytes_out += usize::from(std::str::from_utf8(&out.stdout).is_err());
                assert_eq!(text(&out.stderr), "", "{name}");
                loaded += 1;
            }
            Err(e) => {
                assert_eq!(out.status.code(), Some(1), "{name}");
                assert_eq!(text(&out.stdout), "", "{name}");
                let latin1 = volar_io::text::decode(&src).latin1;
                let mut want = format!("{name}:{}:{}: error: ", e.line, e.column).into_bytes();
                want.extend(file_bytes(&e.message, latin1));
                want.push(b'\n');
                let cut = out.stderr.iter().position(|&b| b == b'\n').unwrap() + 1;
                assert_eq!(
                    &out.stderr[..cut],
                    &want[..],
                    "{name}: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
                error_line(&out.stderr, name, &src);
                latin1_bytes_out += usize::from(std::str::from_utf8(&out.stderr).is_err());
                refused += 1;
            }
        }
    }
    // All scenario files so far (T175, T177-T179, T186-T189, T194, T197, T211, T214, T217, T218, T219, T222, T223, T196, T202, T231, T226, T229, T230, T237, T221, T224, T238, T241, T246, T254, T260, T267, T263, T275, T276, T274, T272, T255, T278, T259).
    assert_eq!(files.len(), 606);
    assert_eq!((loaded, refused), (404, 202));
    // The 5 Latin-1 files of T196 (T228), and the 10 files of T237 with an
    // NBSP or 0x85 byte that load, T260's Latin-1 image name, T274's and
    // T278's.
    assert_eq!(notes, 18);
    assert_eq!(latin1_bytes_out, LATIN1_BYTES_OUT);
}

/// Scenario files whose `volar check` output (report or error) holds bytes
/// of a Latin-1 file that are not UTF-8, six of them in T3573's note on a
/// control's name and six more in T4047's on half a wing.
const LATIN1_BYTES_OUT: usize = 40;

/// The first number on the AVL log line that ends with `label`, if AVL
/// printed it once.
fn avl_count(log: &str, label: &str) -> Option<usize> {
    let counts: Vec<usize> = log
        .lines()
        .filter_map(|l| l.trim().strip_suffix(label))
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match counts.as_slice() {
        [n] => Some(*n),
        _ => None,
    }
}

/// Every sample loads, and the counts equal AVL's own summary lines.
#[test]
fn every_sample_loads_with_avls_counts() {
    let runs = sample_path("");
    let mut compared = 0;
    for case in sample_cases() {
        let name = format!("{case}.avl");
        let out = check(&runs, &name);
        assert_eq!(out.status.code(), Some(0), "{name}: {}", text(&out.stderr));
        let stdout = text(&out.stdout);
        // The run-case file's lines come last (T628).
        let run = format!("{case}.run");
        let has_run = runs.join(&run).is_file();
        let mut lines = stdout.lines();
        let mut last_line = lines.next_back().unwrap();
        // T3855: with the one note of a run file that the samples have.
        if ["supra", "supra0", "suprad"].contains(&&*case) {
            let note = format!("{run}:3: note: run case 1 has mass 1.2502, Ixx ");
            assert!(last_line.starts_with(&note), "{name}: {last_line}");
            last_line = lines.next_back().unwrap();
        }
        assert_eq!(
            last_line.starts_with(&format!("{run}: ")),
            has_run,
            "{name}: {last_line}"
        );
        // Before them, the mass file's lines (T298), when there is one.
        let mass = format!("{case}.mass");
        assert_eq!(
            stdout
                .lines()
                .any(|l| l.starts_with(&format!("{mass}: mass "))),
            runs.join(&mass).is_file(),
            "{name}"
        );
        // T2761: the note on surfaces of one COMPONENT follows the summary.
        let noted = ["b737", "d81", "ellip2", "hers-gp10"].contains(&&*case);
        let head = format!("{name}: note: all ");
        assert_eq!(
            stdout.lines().filter(|l| l.starts_with(&head)).count(),
            usize::from(noted),
            "{name}"
        );
        // T3129: the one sample with both symmetry planes and controls.
        let planes = format!("{name}: note: iYsym and ");
        let count = stdout.lines().filter(|l| l.starts_with(&planes)).count();
        assert_eq!(count, usize::from(case == "greff"), "{name}");
        // T2675: then the wake whose vortex cores reach the tail.
        let near = [
            "al",
            "allegro",
            "asond",
            "asondnaca",
            "bd",
            "bd2",
            "bdc",
            "ow",
            "plane",
            "sample",
            "supergee",
            "supra-big",
            "supra",
            "supra0",
            "suprabad",
            "suprad",
            "test",
            "ttest",
            "ttest0cam",
            "vanilla",
            "vanilla2",
        ];
        // T3631: a section without an airfoil among cambered ones.
        let bare = format!("{name}: note: surface `");
        assert_eq!(
            stdout.lines().filter(|l| l.starts_with(&bare)).count(),
            usize::from(["d81", "d81t", "h"].contains(&&*case)),
            "{name}"
        );
        // T3968: the fin's strips on a fuselage of wide ones.
        let uneven = format!("{name}: note: the strips of ");
        assert_eq!(
            stdout.lines().filter(|l| l.starts_with(&uneven)).count(),
            usize::from(["d81", "d81t"].contains(&&*case)),
            "{name}"
        );
        let wake = format!("{name}: note: the wake of ");
        assert_eq!(
            stdout.lines().filter(|l| l.starts_with(&wake)).count(),
            usize::from(near.contains(&&*case)),
            "{name}"
        );
        let last = stdout
            .lines()
            .rfind(|l| {
                !l.starts_with(&format!("{run}:"))
                    && !l.starts_with(&format!("{mass}:"))
                    && *l != NOTES_LINE
                    && !l.starts_with(&head)
                    && !l.starts_with(&planes)
                    && !l.starts_with(&wake)
                    && !l.starts_with(&uneven)
                    && !l.starts_with(&bare)
            })
            .unwrap();
        assert!(last.starts_with(&format!("{name}: loaded, ")), "{last}");
        let Ok(log) = std::fs::read_to_string(outputs_dir().join(&case).join("avl.log")) else {
            continue;
        };
        let (s, b) = (avl_count(&log, "Solid surfaces"), avl_count(&log, "Bodies"));
        let (s, b) = (s.unwrap(), b.unwrap());
        assert!(
            last.starts_with(&format!(
                "{name}: loaded, {} and {} (images included), ",
                plural(s, "surface", "surfaces"),
                plural(b, "body", "bodies")
            )),
            "{name}: AVL has {s} surfaces and {b} bodies; VOLAR: {last}"
        );
        compared += 1;
    }
    assert_eq!(compared, 55);
}

#[test]
fn unreadable_file() {
    let out = check(&workspace_root(), "no-such-file.avl");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    let err = text(&out.stderr);
    assert!(
        err.starts_with("volar check: can't read no-such-file.avl: "),
        "{err}"
    );
    assert!(err.ends_with("(os error 2)\n"), "{err}");
}

/// T4047's note on a model of half a wing: its surface `name` from y 0 to `to`.
fn half_note(file: &str, name: &str, to: f64) -> String {
    format!(
        "{file}: note: surface `{name}` is on the right side only (y 0 to {to}), with no surface \
         across from it (is a YDUPLICATE missing, or iYsym 1?)\n"
    )
}

/// Body files are read relative to the `.avl` file's folder, not the
/// current one.
#[test]
fn body_files_are_found_next_to_the_avl_file() {
    let dir = workspace_root().join("tests/data/avl-quirks");
    let out = check(&dir, "bfile/b01_good.avl");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out.stdout),
        format!(
            "{}bfile/b01_good.avl: loaded, 1 surface and 1 body (images included), 0 warnings\n{}\
             {NOTES_LINE}\n",
            avl_summary("bfile/b01_good.avl"),
            half_note("bfile/b01_good.avl", "Wing", 5.0)
        )
    );
}

/// T211: a body over AVL's 101-node limit. Every file in `klmax/` was run
/// through AVL 3.52 (`klmax.txt`): `volar check` warns once per body for which
/// AVL printed its MAKEBODY overflow message, in the same order, quoting it
/// exactly, and counts the bodies AVL counts. No warning at exactly 101 nodes,
/// for an image body, or for a body AVL dropped.
#[test]
fn klmax_scenarios_warn_like_avl() {
    let dir = workspace_root().join("tests/data/avl-quirks/klmax");
    let log = std::fs::read_to_string(dir.with_file_name("klmax.txt")).unwrap();
    let mut said: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut bodies = std::collections::BTreeMap::new();
    for line in log.lines().filter(|l| !l.starts_with('#')) {
        let line = line.trim_end_matches('\r');
        let (name, rest) = line.split_once(' ').unwrap();
        if let Some(msg) = rest.strip_prefix("say ") {
            said.entry(name.to_string())
                .or_default()
                .push(msg.to_string());
        } else {
            let n: usize = rest.strip_prefix("bodies ").unwrap().parse().unwrap();
            bodies.insert(name.to_string(), n);
        }
    }
    assert_eq!(bodies.len(), 8);
    assert_eq!(said.values().map(Vec::len).sum::<usize>(), 7);
    for (name, n_bodies) in &bodies {
        let file = format!("{name}.avl");
        let out = check(&dir, &file);
        assert!(out.status.success(), "{name}");
        let stdout = text(&out.stdout);
        let warned: Vec<&str> = stdout.lines().filter(|l| l.contains("MAKEBODY")).collect();
        let expected = said.get(name).cloned().unwrap_or_default();
        assert_eq!(warned.len(), expected.len(), "{name}: {stdout}");
        for (w, avl) in warned.iter().zip(&expected) {
            // `<file>:<Nbody line>: warning: Nbody N is over ...`, quoting AVL.
            let n: i32 = avl.rsplit(' ').next().unwrap().parse().unwrap();
            let src = std::fs::read_to_string(dir.join(&file)).unwrap();
            let line = src
                .lines()
                .position(|l| l.trim_start().starts_with(&format!("{n} ")))
                .unwrap()
                + 1;
            assert_eq!(
                *w,
                format!(
                    "{file}:{line}: warning: Nbody {n} is over AVL's limit of 101 nodes; \
                     AVL 3.52 prints \"{avl}\" and, like VOLAR, uses 101"
                ),
                "{name}"
            );
        }
        // `volar check` also runs the checks after parsing (T238 warns about
        // k08's body without BFILE).
        let f = volar_geom::input::load_avl_bytes(&std::fs::read(dir.join(&file)).unwrap(), &dir)
            .unwrap();
        let f = as_run_in_folder(f, &dir);
        assert_eq!(counts(&f).1, *n_bodies, "{name}");
        assert_eq!(stdout, expected_report(&dir, &file, &f), "{name}");
    }
}

/// T214: a surface over AVL's chordwise (50) or spanwise (500) vortex limit.
/// Every file in `kcmax/` was run through AVL 3.52 (`kcmax.txt`): `volar
/// check` warns once for each message AVL printed, in the same order, on the
/// surface's `Nchordwise` line, quoting it exactly; none at the limits or for
/// a `YDUPLICATE` image.
#[test]
fn kcmax_scenarios_warn_like_avl() {
    let dir = workspace_root().join("tests/data/avl-quirks/kcmax");
    let log = std::fs::read_to_string(dir.with_file_name("kcmax.txt")).unwrap();
    let mut said: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut surfaces = std::collections::BTreeMap::new();
    for line in log.lines().filter(|l| !l.starts_with('#')) {
        let line = line.trim_end_matches('\r');
        let (name, rest) = line.split_once(' ').unwrap();
        if let Some(msg) = rest.strip_prefix("say ") {
            said.entry(name.to_string())
                .or_default()
                .push(msg.to_string());
        } else {
            let n: usize = rest.strip_prefix("surfaces ").unwrap().parse().unwrap();
            surfaces.insert(name.to_string(), n);
        }
    }
    assert_eq!(surfaces.len(), 9);
    assert_eq!(said.values().map(Vec::len).sum::<usize>(), 9);
    for (name, n_surfaces) in &surfaces {
        let file = format!("{name}.avl");
        let src = std::fs::read_to_string(dir.join(&file)).unwrap();
        let out = check(&dir, &file);
        assert!(out.status.success(), "{name}");
        let stdout = text(&out.stdout);
        let warned: Vec<&str> = stdout.lines().filter(|l| l.contains("MAKESURF")).collect();
        let expected = said.get(name).cloned().unwrap_or_default();
        assert_eq!(warned.len(), expected.len(), "{name}: {stdout}");
        // The Nchordwise lines: the line after each surface name.
        let lines: Vec<&str> = src.lines().collect();
        let surface_lines: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.starts_with("SURFACE"))
            .map(|(i, _)| i + 3)
            .collect();
        let mut k = 0;
        for (w, avl) in warned.iter().zip(&expected) {
            let n: i32 = avl.rsplit(' ').next().unwrap().parse().unwrap();
            let (what, limit) = if avl.contains("KCMAX") {
                ("Nchordwise", 50)
            } else {
                ("Nspanwise", 500)
            };
            // Which surface: the first one at or after the last match whose
            // count is n (rounded as AVL rounds it).
            let line = *surface_lines[k..]
                .iter()
                .find(|&&l| {
                    let f: Vec<f64> = lines[l - 1]
                        .split_whitespace()
                        .map(|x| x.parse().unwrap())
                        .collect();
                    let i = usize::from(what == "Nspanwise") * 2;
                    f.get(i).is_some_and(|v| (v + 0.001).trunc() as i32 == n)
                })
                .unwrap();
            k = surface_lines.iter().position(|&l| l == line).unwrap();
            assert_eq!(
                *w,
                format!(
                    "{file}:{line}: warning: {what} {n} is over AVL's limit of {limit}; \
                     AVL 3.52 prints \"{avl}\" and uses {limit}"
                ),
                "{name}"
            );
        }
        // `volar check` also runs the checks after parsing (T241 warns about
        // s08's 1010 strips).
        let f = volar_geom::input::load_avl_bytes(src.as_bytes(), &dir).unwrap();
        assert_eq!(counts(&f).0, *n_surfaces, "{name}");
        assert_eq!(stdout, expected_report(&dir, &file, &f), "{name}");
    }
}

/// T219: a surface whose `Nspanwise` is too few for its sections. Every file
/// in `nspan-surface/` was run through AVL 3.52 (`nspan-surface.txt`): `volar
/// check` refuses exactly the files AVL stops on, on the surface's line,
/// quoting both of AVL's lines, and loads the others with AVL's counts.
#[test]
fn nspan_surface_scenarios_stop_like_avl() {
    let dir = workspace_root().join("tests/data/avl-quirks/nspan-surface");
    let log = std::fs::read_to_string(dir.with_file_name("nspan-surface.txt")).unwrap();
    let (mut stops, mut loads) = (0, 0);
    for line in log.lines().filter(|l| !l.starts_with('#')) {
        let line = line.trim_end_matches('\r');
        let (name, rest) = line.split_once(' ').unwrap();
        let file = format!("{name}.avl");
        let src = std::fs::read_to_string(dir.join(&file)).unwrap();
        let out = check(&dir, &file);
        if let Some(msg) = rest.strip_prefix("stops ") {
            let (first, second) = msg.split_once(" | ").unwrap();
            let surface = first.rsplit(' ').next().unwrap();
            // The surface's Nchordwise line: two lines after its SURFACE line.
            let lines: Vec<&str> = src.lines().collect();
            let at = lines
                .iter()
                .enumerate()
                .position(|(i, l)| l.starts_with("SURFACE") && lines[i + 1] == surface)
                .unwrap();
            // The count as AVL reads it, INT(x + 0.001): -3 becomes -2.
            let n_span: f64 = lines[at + 2]
                .split_whitespace()
                .nth(2)
                .unwrap()
                .parse()
                .unwrap();
            let n_span = (n_span + 0.001).trunc() as i32;
            assert_eq!(out.status.code(), Some(1), "{name}");
            assert_eq!(text(&out.stdout), "", "{name}");
            assert_eq!(
                error_line(&out.stderr, &file, src.as_bytes()),
                format!(
                    "{file}:{}:1: error: surface '{surface}': Nspanwise {n_span} is too few for \
                     its sections; AVL 3.52 prints \"{first} {second}\" and stops\n",
                    at + 3
                ),
                "{name}"
            );
            stops += 1;
        } else {
            let n: usize = rest.strip_prefix("loads ").unwrap().parse().unwrap();
            assert_eq!(out.status.code(), Some(0), "{name}: {}", text(&out.stderr));
            let f = parse_avl_in(&src, &dir).unwrap();
            assert_eq!(counts(&f).0, n, "{name}");
            loads += 1;
        }
    }
    assert_eq!((stops, loads), (6, 8));
}

/// T223: AVL stops on a surface while it reads the file, so the spanwise
/// stop (T219) comes before an error on a later line. Every file in
/// `stop-order/` was run through AVL 3.52 (`stop-order.txt`).
#[test]
fn stops_come_in_avls_order() {
    let dir = workspace_root().join("tests/data/avl-quirks/stop-order");
    let log = std::fs::read_to_string(dir.with_file_name("stop-order.txt")).unwrap();
    let mut n = 0;
    for line in log.lines().filter(|l| !l.starts_with('#')) {
        let line = line.trim_end_matches('\r');
        let (name, rest) = line.split_once(' ').unwrap();
        let file = format!("{name}.avl");
        let out = check(&dir, &file);
        assert_eq!(out.status.code(), Some(1), "{name}");
        assert_eq!(text(&out.stdout), "", "{name}");
        let src = std::fs::read(dir.join(&file)).unwrap();
        let err = error_line(&out.stderr, &file, &src);
        if rest == "stops spanwise" {
            assert_eq!(
                err,
                format!(
                    "{file}:8:1: error: surface 'Wing': Nspanwise 1 is too few for its sections; \
                     AVL 3.52 prints \"*** Cannot adjust spanwise spacing at section  2, on \
                     surface Wing *** Insufficient number of spanwise vortices to work with\" and \
                     stops\n"
                ),
                "{name}"
            );
        } else {
            let at: usize = rest.strip_prefix("read-error ").unwrap().parse().unwrap();
            assert!(err.starts_with(&format!("{file}:{at}:")), "{name}: {err}");
        }
        n += 1;
    }
    assert_eq!(n, 5);
}

/// T202: AVL's GETCAM messages, stops and hangs, as `volar check` prints them.
#[test]
fn shape_messages_print_like_this() {
    let dir = workspace_root().join("tests/data/avl-quirks/shape-warn");
    let lefind = "AVL 3.52 prints \"** LEFIND: Leading edge not found.  Continuing...\" and \
                  uses the end of the outline's first stretch of falling x as the leading edge";
    let sinvrt = "AVL 3.52 prints \"SINVRT: spline inversion failed.  Continuing...\" 1 time \
                  while it samples the camber line";
    let out = check(&dir, "s18_mixed.avl");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out.stdout),
        format!(
            "s18_mixed.avl:11: warning: airfoil: {lefind}\n\
             s18_mixed.avl:17: warning: airfoil: {sinvrt}\n\
             s18_mixed.avl:22: warning: body shape: {lefind}\n\
             s18_mixed.avl:22: warning: body 'Fuse' has zero volume as AVL builds it (length \
             1): its shape has no thickness, so AVL 3.52 gives it no forces\n\
             s18_mixed.avl:29: warning: airfoil: {sinvrt}\n\
             s18_mixed.avl:31: warning: surface 'Tail' section 2: AVL 3.52 reads this \
             section's outline with section 1's 50 points, so its thickness nodes use points \
             3-50 left over from an earlier surface's section 2; VOLAR does the same. Only the \
             surface pressures (CPOML) use that outline: the lattice, and so the forces, take a \
             flat plate here\n{}\
             s18_mixed.avl: loaded, 2 surfaces and 1 body (images included), 6 warnings\n\
             s18_mixed.avl: note: surface `Tail`: the section at line 31 has no airfoil, though \
             the surface has cambered ones: AVL takes a flat plate there, and the camber fades \
             away towards it (is an AFILE or NACA line missing?)\n{}{}{NOTES_LINE}\n",
            avl_summary("shape-warn/s18_mixed.avl"),
            half_note("s18_mixed.avl", "Wing", 1.0),
            half_note("s18_mixed.avl", "Tail", 1.0)
        )
    );
    let out = check(&dir, "s09_vertical.avl");
    assert_eq!(out.status.code(), Some(1));
    let src = |f: &str| std::fs::read(dir.join(f)).unwrap();
    assert_eq!(
        error_line(&out.stderr, "s09_vertical.avl", &src("s09_vertical.avl")),
        "s09_vertical.avl:11:1: error: airfoil: its camber line is not a number where AVL \
         interpolates it (no usable leading edge); AVL 3.52 hangs on it (AKIMA loops for ever)\n"
    );
    let out = check(&dir, "s10_first_dup.avl");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        error_line(&out.stderr, "s10_first_dup.avl", &src("s10_first_dup.avl")),
        "s10_first_dup.avl:11:1: error: airfoil: first input point duplicated; AVL 3.52 prints \
         \"SEGSPL:  First input point duplicated\" and stops\n"
    );
}

/// T228: the Latin-1 note, exactly, on a Latin-1 scenario file.
#[test]
fn latin1_files_get_a_note() {
    let dir = workspace_root().join("tests/data/avl-quirks/latin1");
    let out = check(&dir, "l01_short.avl");
    assert_eq!(out.status.code(), Some(0));
    // The name in the file's own bytes, in T4047's note.
    let name = "Aile \u{e9}tendue";
    let said = volar_io::text::decode(&out.stdout);
    assert!(said.latin1);
    assert_eq!(
        said.text,
        format!(
            "l01_short.avl: note: read as Latin-1: the file is not UTF-8\n{}\
             l01_short.avl: loaded, 1 surface and 1 body (images included), 0 warnings\n{}\
             {NOTES_LINE}\n",
            avl_summary("latin1/l01_short.avl"),
            half_note("l01_short.avl", name, 1.0)
        )
    );
    // A UTF-8 file with the same names: no note, and no warning (the
    // non-ASCII warning is gone since T278).
    let out = check(&dir, "u01_utf8_short.avl");
    let stdout = text(&out.stdout);
    let half = half_note("u01_utf8_short.avl", name, 1.0);
    assert_eq!(stdout.matches("note:").count(), 1, "{stdout}");
    assert!(!stdout.contains("warning:"), "{stdout}");
    let end = format!("0 warnings\n{half}{NOTES_LINE}\n");
    assert!(stdout.ends_with(&end), "{stdout}");
}

/// T236: a Latin-1 file's names print in the file's own bytes, as AVL
/// prints them. `latin1.txt` holds the surface and body names AVL 3.52
/// printed ("Building surface: ", "Building body: ") for each `latin1/`
/// file; every name `volar check` quotes from a Latin-1 file ("AVL keeps
/// only '...'") equals AVL's bytes.
#[test]
fn latin1_names_print_avls_bytes() {
    let dir = workspace_root().join("tests/data/avl-quirks/latin1");
    let log = std::fs::read_to_string(dir.with_file_name("latin1.txt")).unwrap();
    let hex = |h: &str| -> Vec<u8> {
        (0..h.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
            .collect()
    };
    let mut avl: std::collections::BTreeMap<(String, String), Vec<u8>> = Default::default();
    for l in log.lines().filter(|l| !l.starts_with('#')) {
        let mut w = l.trim_end_matches('\r').split(' ');
        let (file, kind, h) = (w.next().unwrap(), w.next().unwrap(), w.next().unwrap());
        avl.insert((file.to_string(), kind.to_string()), hex(h));
    }
    let mut compared = 0;
    for ((file, kind), want) in &avl {
        if !file.starts_with('l') {
            continue; // UTF-8 files print as before
        }
        let out = check(&dir, &format!("{file}.avl"));
        assert_eq!(out.status.code(), Some(0), "{file}");
        let marker =
            format!(": warning: the {kind} name is longer than 40 bytes; AVL keeps only '");
        let Some(line) = out
            .stdout
            .split(|&b| b == b'\n')
            .find(|l| l.windows(marker.len()).any(|w| w == marker.as_bytes()))
        else {
            // A name that fits prints no warning (l01, l02).
            assert!(want.len() <= 40, "{file} {kind}");
            continue;
        };
        let start = line
            .windows(marker.len())
            .position(|w| w == marker.as_bytes())
            .unwrap()
            + marker.len();
        let quoted = &line[start..line.len() - 1];
        assert_eq!(quoted, want.as_slice(), "{file} {kind}");
        assert!(
            std::str::from_utf8(quoted).is_err() || quoted.is_ascii(),
            "{file} {kind}"
        );
        compared += 1;
    }
    // l03, l04 and l05: surface and body each.
    assert_eq!(compared, 6);
}

/// T195: `volar check` names each body that has no usable `BFILE` (none, or
/// one with bad quotes), on its `BODY` name line, with the exact text; of
/// the 28 `bfile` scenario files only b23, b24 and b25 get it (AVL prints
/// CLtot = NaN for exactly those, `no-bfile.txt`; a missing, short or
/// unreadable `BFILE` is a different message).
#[test]
fn shapeless_body_named_on_bfile_scenarios() {
    const NAN: &str = "has no usable BFILE: AVL 3.52 builds it with all its nodes at one \
                       point, and its zero-length segments make AVL's whole solution NaN";
    let dir = workspace_root().join("tests/data/avl-quirks/bfile");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".avl"))
        .collect();
    names.sort();
    assert_eq!(names.len(), 28);
    let expected = [
        ("b23_no_bfile.avl", vec![(15, "Pod")]),
        ("b24_no_bfile_after_good_body.avl", vec![(22, "Ghost")]),
        ("b25_bad_quotes.avl", vec![(15, "Pod")]),
    ];
    for name in &names {
        let out = check(&dir, name);
        // Only b27 is refused (AVL can't duplicate a body on the plane).
        assert_eq!(out.status.success(), !name.starts_with("b27"), "{name}");
        let stdout = text(&out.stdout);
        let got: Vec<&str> = stdout
            .lines()
            .filter(|l| l.contains("has no usable BFILE"))
            .collect();
        let want: Vec<String> = expected
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| {
                v.iter()
                    .map(|(line, body)| format!("{name}:{line}: warning: body '{body}' {NAN}"))
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(got, want, "{name}");
    }
}
