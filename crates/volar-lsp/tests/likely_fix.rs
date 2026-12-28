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

/// `text` after `fix`, whose one edit is on one line of ASCII.
#[allow(clippy::mutable_key_type)] // `Uri` as a key is lsp-types' choice.
fn made(text: &str, fix: &CodeAction) -> String {
    let changes = fix.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let edits: Vec<_> = changes.values().flatten().collect();
    let [edit] = edits[..] else {
        panic!("{edits:?}")
    };
    let (start, end) = (edit.range.start, edit.range.end);
    assert_eq!(start.line, end.line);
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    lines[start.line as usize].replace_range(
        start.character as usize..end.character as usize,
        &edit.new_text,
    );
    lines.join("\n")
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
    for n in 0..10 {
        let now = marks(&text);
        let named = likely(&now);
        if named.is_empty() {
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
        text = made(&text, fix);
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
    let section = |x: u32, name: &str| format!("SECTION\r\n0 {x} 0 1 0\r\nAFILE\r\n{name}\r\n");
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
        [of("avl"), near, of("mass"), of("run"), of("polars")]
    );
    assert_eq!(fixes(&text("no/"), &[]).len(), 4);
    std::fs::remove_dir_all(&dir).unwrap();
}
