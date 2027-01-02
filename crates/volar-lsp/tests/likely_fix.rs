//! T3521: the quick fix of a missing file's mark puts in the likely name that
//! the message gives (T3520), as its line needs it.

use std::path::{Path, PathBuf};

use lsp_types::{CodeAction, Diagnostic, Uri};
use volar_io::avl::parse_avl;
use volar_lsp::diagnostics::{avl_diagnostics, path_to_uri};
use volar_lsp::side_file::{side_diagnostics, side_fixes};

const POD: &str = "Pod\n4 0\n2 0.3\n0 0\n2 -0.3\n4 0\n";
const POLAR: &str = "re,mach,alpha,cl,cd,cm\n1e6,0,-2,-0.2,0.01,0\n1e6,0,2,0.2,0.01,0\n";

fn folder(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-likely-fix-{tag}-{}",
        volar_testdata::test_id()
    ));
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// `text` after `fix`, whose edits are each on one line of ASCII, and how many
/// they are.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn made(text: &str, fix: &CodeAction) -> (String, usize) {
    let changes = fix.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let mut edits: Vec<_> = changes.values().flatten().collect();
    // The last first, so that the places of the others stay.
    edits.sort_by_key(|e| std::cmp::Reverse((e.range.start.line, e.range.start.character)));
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    for edit in &edits {
        let (start, end) = (edit.range.start, edit.range.end);
        assert_eq!(start.line, end.line);
        lines[start.line as usize].replace_range(
            start.character as usize..end.character as usize,
            &edit.new_text,
        );
    }
    (lines.join("\n"), edits.len())
}

/// The fix of all missing files at once (T3522), which is the last one.
fn all_at_once(fixes: &[CodeAction]) -> Option<&CodeAction> {
    let all = |f: &&CodeAction| f.title.starts_with("Change all ");
    let found = fixes.iter().find(all);
    assert_eq!(found, fixes.last().filter(all));
    found
}

/// The marks of `text` that name a likely file.
fn likely(marks: &[Diagnostic]) -> Vec<&str> {
    let all = marks.iter().map(|d| d.message.as_str());
    all.filter(|m| m.contains("; there is ")).collect()
}

/// `text` once every fix is made that its marks of missing files have, each
/// the preferred one of its line, and how many there were.
fn mended(
    mut text: String,
    marks: &dyn Fn(&str) -> Vec<Diagnostic>,
    fixes: &dyn Fn(&str, &[Diagnostic]) -> Vec<CodeAction>,
) -> (String, usize) {
    let mut once = None;
    for n in 0..10 {
        let now = marks(&text);
        let named = likely(&now);
        if named.is_empty() {
            assert_eq!(once, Some((text.clone(), n)));
            return (text, n);
        }
        let got = fixes(&text, &now);
        let fix = got.iter().find(|f| f.is_preferred == Some(true)).unwrap();
        let name = fix.title.strip_prefix("Change to `").unwrap();
        let name = name.strip_suffix('`').unwrap();
        // It is the name of its own mark.
        let own = fix.diagnostics.as_ref().unwrap();
        let there = format!("; there is {name}");
        assert!(own.iter().any(|d| d.message.contains(&there)), "{own:?}");
        if n == 0 {
            // T3522: all in one step comes to the same text.
            let all = all_at_once(&got).unwrap();
            let marks = all.diagnostics.as_ref().unwrap();
            assert_eq!(likely(marks), named);
            assert_eq!(marks.len(), named.len());
            assert_eq!(all.is_preferred, None);
            let (at_once, count) = made(&text, all);
            assert_eq!(
                all.title,
                format!("Change all {count} names of missing files")
            );
            once = Some((at_once, count));
        }
        text = made(&text, fix).0;
    }
    panic!("still marked: {text}");
}

#[test]
fn airfoils_and_bodies() {
    let foil = "foil\n1 0\n0.5 0.1\n0 0\n0.5 -0.1\n1 0\n";
    let files = [
        ("w/foils/a.dat", foil),
        ("w/my foils/b.dat", foil),
        ("w/D.dat", foil),
        ("w/foils/pod.dat", POD),
        ("c.dat", foil),
    ];
    let dir = folder("avl", &files).join("w");
    // From y -1 on: a wing, not half of one (T4047).
    let section =
        |x: i32, name: &str| format!("SECTION\r\n0 {} 0 1 0\r\nAFILE\r\n{name}\r\n", x - 1);
    let text = |a: &str, b: &str, c: &str, d: &str, pod: &str| {
        let foils = [(0, a), (1, b), (2, c), (3, d)].map(|(x, name)| section(x, name));
        format!(
            "T\r\n0\r\n0 0 0\r\n1 1 1\r\n0 0 0\r\nSURFACE\r\nWing\r\n1 1 3 1\r\n{}\
             BODY\r\nPod\r\n4 1\r\nBFILE\r\n{pod}\r\n",
            foils.concat()
        )
    };
    let uri: Uri = path_to_uri(&dir.join("w.avl")).unwrap();
    let marks = |text: &str| avl_diagnostics(text, Some(&dir.join("w.avl")));
    let fixes = |text: &str, marks: &[Diagnostic]| {
        volar_lsp::links::avl_file_fixes(text, &uri, &dir, (0, 99), marks)
    };
    // A name in quotes keeps them; `D.dat` is only missing where capitals count.
    let linux = cfg!(target_os = "linux");
    let before = text("a.dat", "\"b.dat\"", "c.dat", "d.dat", "pod.dat");
    let d = if linux { "D.dat" } else { "d.dat" };
    let after = text(
        "foils/a.dat",
        "\"my foils/b.dat\"",
        "../c.dat",
        d,
        "foils/pod.dat",
    );
    let (got, n) = mended(before, &marks, &fixes);
    assert_eq!((got.as_str(), n), (after.as_str(), 4 + usize::from(linux)));
    // Nothing is alike, so no fix.
    let none = text("another.dat", "foils/a.dat", "../c.dat", d, "foils/pod.dat");
    let now = marks(&none);
    assert_eq!((likely(&now).len(), now.len()), (0, 1), "{now:?}");
    assert!(fixes(&none, &now).is_empty());
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn polars() {
    let files = [
        ("polars/a.csv", POLAR),
        ("polars/b.csv", POLAR),
        ("my polars/c.csv", POLAR),
    ];
    let dir = folder("polars", &files);
    let source = "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n1 1 1 1\nSECTION\n0 0 0 1 0\n\
                  CONTROL\nflap 1 0.7 0 1 0 1\nSECTION\n0 1 0 1 0\nCONTROL\nflap 1 0.7 0 1 0 1\n";
    let model = parse_avl(source).unwrap();
    let avl = dir.join("w.avl");
    let side = dir.join("w.polars");
    let uri = path_to_uri(&side).unwrap();
    let marks = |text: &str| side_diagnostics(text, &side, Some((&avl, source)));
    let fixes = |text: &str, _: &[Diagnostic]| side_fixes(text, &uri, &dir, Some(&model), (0, 99));
    let before = "Wing, 1, a.csv\r\nWing, 2,  c.csv \r\nflap flap, 0 = a.csv; 10=b.csv\r\n";
    let after = "Wing, 1, polars/a.csv\r\nWing, 2,  my polars/c.csv \r\n\
                 flap flap, 0 = polars/a.csv; 10=polars/b.csv\r\n";
    let (got, n) = mended(before.to_string(), &marks, &fixes);
    assert_eq!((got.as_str(), n), (after, 4));
    let none = "Wing, 1, another.csv\r\n";
    assert_eq!(marks(none).len(), 1);
    assert!(fixes(none, &[]).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_sweeps_files() {
    let files = [
        (
            "models/w.avl",
            "T\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nW\n1 1\nSECTION\n0 0 0 1 0\nSECTION\n0 1 0 1 0\n",
        ),
        ("models/w.mass", "Lunit = 1 m\n"),
        ("models/w.run", " Run case  1:  a\n\n alpha -> alpha = 1\n"),
        ("models/w.polars", "swept\n"),
    ];
    let dir = folder("sweep", &files);
    let path = dir.join("s.sweep.toml");
    let uri = path_to_uri(&path).unwrap();
    let text = |folder: &str| {
        let keys = [
            ("model", "avl"),
            ("mass", "mass"),
            ("run", "run"),
            ("polars", "polars"),
        ];
        let named = keys.map(|(key, ext)| format!("{key} = \"{folder}w.{ext}\" # it\n"));
        let head = format!(
            "[sweep]\n{}\n[[parameter]]\npath = \"alpha\"\n",
            named.concat()
        );
        head + "values = [0]\n\n[output]\ncolumns = [\"CL\"]\n"
    };
    let marks = |text: &str| volar_lsp::sweep::sweep_diagnostics_at(text, Some(Path::new(&path)));
    let fixes = |text: &str, _: &[Diagnostic]| {
        volar_lsp::sweep::sweep_fixes(text, &uri, Some(&path), 0, 99)
    };
    let (got, n) = mended(text(""), &marks, &fixes);
    assert_eq!((got.as_str(), n), (text("models/").as_str(), 4));
    // A name that another file is near to: the likely one comes before it.
    std::fs::write(dir.join("w2.avl"), files[0].1).unwrap();
    let titles: Vec<String> = fixes(&text(""), &[]).into_iter().map(|f| f.title).collect();
    let of = |ext: &str| format!("Change to `models/w.{ext}`");
    let near = "Change to `w2.avl`".to_string();
    assert_eq!(
        titles,
        [
            of("avl"),
            near,
            of("mass"),
            of("run"),
            of("polars"),
            "Change all 4 names of missing files".to_string()
        ]
    );
    // The four, and all of them (T3522).
    assert_eq!(fixes(&text("no/"), &[]).len(), 4 + 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3522: supra.avl without its folder: its sections name four airfoils again
/// and again, and its body a fifth file.
#[test]
fn every_airfoil_of_supra() {
    let runs = volar_testdata::workspace_root().join("reference/avl-3.52/runs");
    let foils = ["ag40d.dat", "ag41d.dat", "ag42d.dat", "ag43d.dat"];
    let read = |name: &str| volar_testdata::doc_text(&format!("reference/avl-3.52/runs/{name}"));
    let shapes = [&foils[..], &["fuseSupra.dat"]].concat();
    let files: Vec<(String, String)> = shapes
        .iter()
        .map(|n| {
            (
                format!("shapes/{n}"),
                std::fs::read_to_string(runs.join(n)).unwrap(),
            )
        })
        .collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    let dir = folder("supra", &files);
    let uri = path_to_uri(&dir.join("supra.avl")).unwrap();
    let marks = |text: &str| avl_diagnostics(text, Some(&dir.join("supra.avl")));
    let fixes =
        |text: &str, lines| volar_lsp::links::avl_file_fixes(text, &uri, &dir, lines, &marks(text));
    let text = read("supra.avl");
    let named: Vec<u32> = (0..)
        .zip(text.lines())
        .filter(|(_, l)| shapes.contains(&l.trim()))
        .map(|(k, _)| k)
        .collect();
    assert!(named.len() > 6, "{named:?}");
    assert_eq!(likely(&marks(&text)).len(), named.len());
    for &line in &named {
        let got = fixes(&text, (line, line));
        // The one of the line, and all.
        assert_eq!(got.len(), 2, "{got:?}");
        let (after, n) = made(&text, all_at_once(&got).unwrap());
        assert_eq!(n, named.len());
        assert!(likely(&marks(&after)).is_empty());
        assert_eq!(after.matches("shapes/").count(), n);
        assert_eq!(after.replace("shapes/", ""), text);
    }
    // Not on another line, nor for the only one that is missing.
    assert!(fixes(&text, (0, named[0] - 1)).is_empty());
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    for &line in &named[1..] {
        lines[line as usize].insert_str(0, "shapes/");
    }
    let got = fixes(&lines.join("\n"), (0, 9999));
    assert_eq!(got.len(), 1);
    assert!(all_at_once(&got).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}
