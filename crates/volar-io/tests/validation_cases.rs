//! T1598: the validation case files of `reference/theory/validation/`
//! (`volar_io::validation::parse_case`): every file parses, names a source,
//! and points at a model that loads; and the parser's refusals, each with
//! its exact line and message.

use volar_io::validation::{CaseError, Improvement, Kind, QUANTITIES, parse_case};
use volar_testdata::workspace_root;

#[test]
fn every_case_file_reads_and_names_its_source() {
    let dir = workspace_root().join("reference/theory/validation");
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    for path in &names {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let c = parse_case(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(c.source.len() > 40, "{}: a real source", path.display());
        let model = std::fs::read_to_string(dir.join(&c.model)).unwrap();
        volar_io::avl::parse_avl(&model).unwrap_or_else(|e| panic!("{}: {e:?}", c.model));
        for e in &c.expect {
            assert!(QUANTITIES.contains(&e.quantity.as_str()));
            assert!(e.band > 0.0 && e.band <= 0.1, "{}: {}", c.name, e.quantity);
        }
    }
    // The elliptic wing, as written.
    let text = std::fs::read_to_string(dir.join("elliptic-ar8.toml")).unwrap();
    let c = parse_case(&text.replace("\r\n", "\n")).unwrap();
    assert_eq!(c.kind, Kind::Analytic);
    assert_eq!(c.alpha, [0.0, 2.0]);
    let q: Vec<(&str, f64, f64)> = c
        .expect
        .iter()
        .map(|e| (e.quantity.as_str(), e.value, e.band))
        .collect();
    assert_eq!(q, [("e", 1.0, 0.005), ("CLa", 4.9058, 0.03)]);
    assert!(c.expect[0].source.is_none());
    assert!(c.expect[1].source.as_ref().unwrap().contains("Helmbold"));
    // Helmbold's value at A = 8, to the digits written.
    let a: f64 = 8.0;
    let helmbold = 2.0 * std::f64::consts::PI * a / (2.0 + (a * a + 4.0).sqrt());
    assert!((helmbold - 4.9058).abs() < 5e-5);
}

const GOOD: &str = "[case]\nname = \"W\"\nmodel = \"w.avl\"\nkind = \"measured\"\n\
                    source = \"S\"\nalpha = [0, 4]\n\n[[expect]]\nquantity = \"Cma\"\n\
                    value = -1\nband = 0.1\n";

fn err(text: &str) -> CaseError {
    parse_case(text).unwrap_err()
}

fn e(line: usize, message: &str) -> CaseError {
    CaseError {
        line,
        message: message.to_string(),
    }
}

#[test]
fn a_small_file() {
    let c = parse_case(GOOD).unwrap();
    assert_eq!(c.kind, Kind::Measured);
    assert_eq!(c.expect[0].line, 8);
    assert_eq!(c.expect[0].value, -1.0);
    assert_eq!(c.options, []);
}

/// T1600: the improved models a case asks for, in its order, and each
/// refusal at the line of the name, here in a list over several lines.
#[test]
fn options() {
    let with = |list: &str| {
        GOOD.replace(
            "alpha = [0, 4]\n",
            &format!("options = {list}\nalpha = [0, 4]\n"),
        )
    };
    let names = |list: &str| parse_case(&with(list)).unwrap().options;
    assert_eq!(names("[]"), []);
    assert_eq!(
        names("[\"body_velocity\", \"alpha_dot\"]"),
        [Improvement::BodyVelocity, Improvement::AlphaDot]
    );
    let known = "(known: alpha_dot, body_velocity)";
    assert_eq!(
        err(&with("[\n  \"alpha_dot\",\n  \"alpha-dot\"]")),
        e(8, &format!("unknown option \"alpha-dot\" {known}"))
    );
    assert_eq!(
        err(&with("[\"alpha_dot\", \"alpha_dot\"]")),
        e(6, "option \"alpha_dot\" given twice")
    );
    assert_eq!(
        err(&with("\"alpha_dot\"")),
        e(6, "`options` must be a list of names")
    );
    assert_eq!(
        err(&with("[1]")),
        e(6, "`options` must be a non-empty string")
    );
    assert_eq!(
        err(&GOOD.replace("value = -1", "options = []\nvalue = -1")),
        e(10, "unknown key `options` in [[expect]]")
    );
}

#[test]
fn refusals() {
    assert_eq!(err("x = 1\n"), e(1, "unknown key `x` in the file"));
    assert_eq!(
        err("[[expect]]\nquantity = \"e\"\nvalue = 1\nband = 0.1\n"),
        e(0, "missing [case] table")
    );
    assert_eq!(
        err(&GOOD.replace("model = \"w.avl\"\n", "")),
        e(1, "[case] needs `model`")
    );
    assert_eq!(
        err(&GOOD.replace("\"measured\"", "\"guess\"")),
        e(
            4,
            "`kind` must be \"analytic\" or \"measured\", not \"guess\""
        )
    );
    assert_eq!(
        err(&GOOD.replace("source = \"S\"", "source = \" \"")),
        e(5, "`source` must be a non-empty string")
    );
    assert_eq!(
        err(&GOOD.replace("[0, 4]", "[3]")),
        e(6, "`alpha` needs at least two angles")
    );
    assert_eq!(
        err(&GOOD.replace("[0, 4]", "[0, \"a\"]")),
        e(6, "`alpha` must be a finite number")
    );
    assert_eq!(
        err(&GOOD.replace("\"Cma\"", "\"CDo\"")),
        e(
            9,
            "unknown quantity \"CDo\" (known: CLa, Cma, e, Xnp, Cmq+Cmad)"
        )
    );
    assert_eq!(
        err(&GOOD.replace("band = 0.1", "band = 0")),
        e(11, "`band` must be above 0")
    );
    assert_eq!(
        err(&GOOD.replace("band = 0.1\n", "")),
        e(8, "[[expect]] needs `band`")
    );
    assert_eq!(
        err(&GOOD.replace("value = -1", "value = -1\nunit = 1")),
        e(11, "unknown key `unit` in [[expect]]")
    );
    let head = &GOOD[..GOOD.find("[[expect]]").unwrap()];
    assert_eq!(err(head), e(0, "no [[expect]] table"));
    assert_eq!(err("[case\n").line, 1);
}
