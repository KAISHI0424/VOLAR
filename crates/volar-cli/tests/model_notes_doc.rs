//! T4061: docs/model-notes.md has every note of `volar check` on a model in the
//! words of the program, each made by a small change of AVL's vanilla.avl, with
//! its key of the JSON; and the table's numbers are those of the changed models.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use volar_testdata::{doc_text, runs_dir};

/// The one place of each `from` in `text` made `to`.
fn edited(text: &str, edits: &[(&str, &str)]) -> String {
    edits.iter().fold(text.to_string(), |text, (from, to)| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text.replace(from, to)
    })
}

/// vanilla.avl's wing between the span stations `a` and `b`.
fn panel(name: &str, (a, b): (f64, f64), strips: usize, own: &str) -> String {
    let section = |y: f64| {
        let (x, z, chord) = (0.04 * y, 0.2 * y, 1.0 - 0.08 * y);
        format!("SECTION\n{x:.6} {y:.6} {z:.6} {chord:.6} 0\nAFILE\nsd7037.dat\n")
    };
    format!(
        "SURFACE\n{name}\n8 1 {strips} 0\n{own}YDUPLICATE\n0\nANGLE\n2\n{}{}",
        section(a),
        section(b)
    )
}

/// The models: vanilla.avl itself (`own`), with each mistake, and what the
/// wings of two panels are compared with.
fn models() -> BTreeMap<&'static str, String> {
    let own = std::fs::read_to_string(runs_dir().join("vanilla.avl")).unwrap();
    let own = own.replace("\r\n", "\n");
    let size = " 9.0     0.9     10.0";
    let point = "0.50     0.0     0.0\n";
    let (head, rest) = own.split_once("SURFACE \nWing").unwrap();
    let tails = &rest[rest.find("SURFACE\nH-stab").unwrap()..];
    let panels = |strips: [usize; 2], own: &str| {
        let root = panel("Root", (0.0, 2.5), strips[0], own);
        let tip = panel("Tip", (2.5, 5.0), strips[1], own);
        format!("{head}{root}{tip}{tails}")
    };
    let joined = "COMPONENT\n1\n";
    let with = |edits: &[(&str, &str)]| edited(&own, edits);
    let wing = "YDUPLICATE\n0.0\n#\nANGLE";
    let fin = "TRANSLATE \n4.0 0.0 0.0\n";
    let tip = "0.2     5.0    1.0     0.6     0.0   0          0\n\nAFILE\nsd7037.dat\n";
    let one = format!("COMPONENT\n1\n{fin}");
    BTreeMap::from([
        ("half", with(&[(wing, "ANGLE")])),
        ("fin", with(&[(fin, "TRANSLATE \n4.0 0.0 0.0\nANGLE\n1\n")])),
        ("bare", with(&[(tip, tip.split_once("AFILE").unwrap().0)])),
        ("area", with(&[(size, "4 0.9 10")])),
        ("span", with(&[(size, "9 0.9 5")])),
        ("units", with(&[(size, "90000 90 1000")])),
        ("far", with(&[(point, "50 0 0\n")])),
        ("split", panels([10, 10], "")),
        ("joined", panels([10, 10], joined)),
        ("uneven", panels([20, 4], joined)),
        ("even", panels([20, 20], joined)),
        (
            "core",
            with(&[(point, &format!("{point}CORE\n0 0.22 1\n"))]),
        ),
        (
            "empty",
            with(&[("\n 6           1.0      6 ", "\n 0 1 6 ")]),
        ),
        (
            "lag",
            with(&[(fin, &one)]).replace("#\nYDUPLICATE\n", &format!("{joined}YDUPLICATE\n")),
        ),
        (
            "misread",
            own.replace("flap     1.0", "yawflap  1.0")
                .replace("aileron  -1.0", "flap     -1.0"),
        ),
        (
            "planes",
            with(&[("\n 0       0       0.0\n", "\n 1 1 -2\n")]).replace("YDUPLICATE\n0.0\n", ""),
        ),
        ("own", own),
    ])
}

struct Models(PathBuf);

impl Models {
    fn new(tag: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("volar-notes-{tag}-{}", volar_testdata::test_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(runs_dir().join("sd7037.dat"), dir.join("sd7037.dat")).unwrap();
        for (name, text) in models() {
            std::fs::write(dir.join(format!("{name}.avl")), text).unwrap();
        }
        Self(dir)
    }

    fn volar(&self, args: &[&str]) -> String {
        let mut volar = Command::cargo_bin("volar").unwrap();
        let out = volar.current_dir(&self.0).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }
}

impl Drop for Models {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(Path::new(&self.0));
    }
}

/// The page's sections with a note: the heading's anchor, the notes and the
/// keys after `JSON:`.
fn sections(page: &str) -> Vec<(String, Vec<String>, Vec<String>)> {
    let of = |section: &str| {
        let (heading, body) = section.split_once('\n').unwrap();
        let anchor: String = (heading.to_lowercase().chars())
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .map(|c| if c == ' ' { '-' } else { c })
            .collect();
        let notes = body.split("```text\n").skip(1);
        let notes = notes.map(|n| n.split_once("\n```").unwrap().0.to_string());
        let keys = body.rsplit_once("JSON: ").expect(heading).1;
        let keys = keys.split('`').skip(1).step_by(2).map(String::from);
        (anchor, notes.collect(), keys.collect())
    };
    page.split("\n## ").skip(1).map(of).collect()
}

/// The notes of each section in order, each of the model that has it.
const MADE_BY: [&[&str]; 12] = [
    &["half"],
    &["fin"],
    &["bare"],
    &["area", "span", "units"],
    &["far"],
    &["split"],
    &["uneven"],
    &["own"],
    &["empty", "empty"],
    &["lag"],
    &["misread"],
    &["planes"],
];

#[test]
fn every_note_stands_on_the_page_in_the_programs_words() {
    let models = Models::new("words");
    let page = doc_text("docs/model-notes.md");
    let sections = sections(&page);
    assert_eq!(sections.len(), MADE_BY.len());
    let mut keys = BTreeSet::new();
    for ((anchor, notes, own), made_by) in sections.iter().zip(MADE_BY) {
        assert_eq!(notes.len(), made_by.len(), "{anchor}");
        for (note, model) in notes.iter().zip(made_by) {
            let file = format!("{model}.avl");
            let said = models.volar(&["check", &file]);
            let line = format!("{file}: note: {note}");
            assert!(said.lines().any(|l| l == line), "{anchor}:\n{note}\n{said}");
            // T4066: once after them, the page's address.
            let address = "What these notes mean: \
                https://github.com/KAISHI0424/VOLAR/blob/main/docs/model-notes.md\n";
            let last = said.rfind(": note: ").unwrap();
            let (_, after) = said[last..].split_once('\n').unwrap();
            assert_eq!((after, said.matches(address).count()), (address, 1));
            let json: Value =
                serde_json::from_str(&models.volar(&["check", "--json", &file])).unwrap();
            for key in own {
                assert!(json[key].is_array() || json[key].is_object(), "{key}");
            }
        }
        keys.extend(own.iter().cloned());
    }
    // A new note needs its section: every other key of a model that loads.
    let schema: Value = serde_json::from_str(&doc_text("docs/schema/check.schema.json")).unwrap();
    let known = schema["$defs"]["loaded"]["properties"].as_object().unwrap();
    let known: BTreeSet<&str> = known.keys().map(String::as_str).collect();
    let others = [
        "file",
        "status",
        "latin1",
        "warnings",
        "surfaces",
        "bodies",
        "summary",
        "controls",
        "airfoils",
        "designs_used",
        "limits",
        "mass",
        "run",
        "polars",
    ];
    let notes: BTreeSet<&str> = known.difference(&BTreeSet::from(others)).copied().collect();
    assert_eq!(
        keys.iter().map(String::as_str).collect::<BTreeSet<_>>(),
        notes
    );
    // The model as it is has the note on the wake alone.
    let said = models.volar(&["check", "own.avl"]);
    assert_eq!(said.matches(" note: ").count(), 1);
    // And one without a note has no address.
    let said = models.volar(&["check", "core.avl"]);
    assert!(!said.contains("note"), "{said}");
}

/// T4062: each note's mark in the editor links to its section of the page; the
/// marks for what AVL warns of or refuses have no link.
#[test]
fn each_mark_in_the_editor_links_to_its_section() {
    use lsp_types::{DiagnosticSeverity, NumberOrString};
    let models = Models::new("links");
    let page = doc_text("docs/model-notes.md");
    let marks = |name: &str, text: &str| {
        let path = models.0.join(format!("{name}.avl"));
        volar_lsp::diagnostics::avl_diagnostics(text, Some(&path))
    };
    let texts = self::models();
    for ((anchor, notes, _), made_by) in sections(&page).iter().zip(MADE_BY) {
        for (note, model) in notes.iter().zip(made_by) {
            let all = marks(model, &texts[model]);
            let code = NumberOrString::String(anchor.clone());
            let own = all.iter().filter(|d| d.message == *note);
            let own: Vec<_> = own.collect();
            assert!(!own.is_empty(), "{anchor}: {note}\n{all:?}");
            for d in own {
                assert_eq!(d.code.as_ref(), Some(&code), "{note}");
                let to = d.code_description.as_ref().unwrap().href.as_str();
                let base = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/model-notes.md";
                assert_eq!(to, format!("{base}#{anchor}"));
            }
            // Nothing that is only a note is without its link.
            for d in &all {
                let plain = d.severity == Some(DiagnosticSeverity::WARNING);
                assert_eq!(d.code.is_none(), plain, "{d:?}");
                assert_eq!(d.code_description.is_none(), plain, "{d:?}");
            }
        }
    }
    let odd = format!("{}\nWHAT\n", texts["own"]);
    let unread = odd.replace(" 9.0     0.9     10.0", " nine 0.9 10.0");
    for (text, severity) in [
        (odd, DiagnosticSeverity::WARNING),
        (unread, DiagnosticSeverity::ERROR),
    ] {
        let all = marks("own", &text);
        let mut of = all.iter().filter(|d| d.severity == Some(severity));
        let first = of.next().unwrap();
        assert!(first.code.is_none() && first.code_description.is_none());
    }
}

#[test]
fn the_table_has_what_each_mistake_costs() {
    let models = Models::new("costs");
    let value = |model: &str, name: &str| -> f64 {
        let file = format!("{model}.avl");
        let of = |command: &str| -> Value {
            let text = models.volar(&[command, &file, "--alpha=4", "--json", "-q"]);
            serde_json::from_str::<Value>(&text).unwrap()["cases"][0].clone()
        };
        let found = match name {
            "Xnp" => of("derivs")["neutral_point"].clone(),
            "Cma" | "Cnb" => of("derivs")["derivatives"][name].clone(),
            _ => of("solve")["totals"][name].clone(),
        };
        found.as_f64().unwrap()
    };
    let page = doc_text("docs/model-notes.md");
    let table = page
        .split_once("| As meant | With the mistake |\n")
        .unwrap()
        .1;
    let rows: Vec<Vec<&str>> = (table.lines().skip(1))
        .take_while(|l| l.starts_with("| "))
        .map(|l| l.trim_matches('|').split(" | ").map(str::trim).collect())
        .collect();
    let anchors: Vec<String> = sections(&page).into_iter().map(|s| s.0).collect();
    let pairs = [
        ("own", "half"),
        ("own", "half"),
        ("own", "fin"),
        ("own", "bare"),
        ("own", "area"),
        ("own", "span"),
        ("own", "far"),
        ("joined", "split"),
        ("even", "uneven"),
        ("core", "own"),
        ("own", "empty"),
    ];
    assert_eq!(rows.len(), pairs.len());
    for (row, (meant, mistaken)) in rows.iter().zip(pairs) {
        let name = row[1].trim_matches('`');
        for (cell, model) in row[2..].iter().zip([meant, mistaken]) {
            let shown = format!("{:.4}", value(model, name)).replace("-0.0000", "0.0000");
            assert_eq!(*cell, shown, "{row:?}");
        }
        let anchor = row[0].split_once("](#").unwrap().1.trim_end_matches(')');
        let at = anchors.iter().position(|a| a == anchor).expect(anchor);
        // The wake's section is made by the sample as it is.
        assert!(MADE_BY[at].contains(&mistaken), "{row:?}");
    }
}
