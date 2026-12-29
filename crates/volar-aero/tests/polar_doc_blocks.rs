//! T1853: the polar CSV example of docs/polars.md (its first ```text
//! block) is a table `read_polar_csv` reads, and the Rust example further
//! down the page (a doc test of volar-aero) reads the same table, so the
//! page's two copies can't drift apart.

use volar_io::polar::read_polar_csv;
use volar_testdata::doc_blocks;

/// The text of the Rust string literal that starts at `"` in `src`:
/// `\n` escapes and `\` line continuations (which skip the next line's
/// leading blanks), as rustc reads them.
fn rust_literal(src: &str) -> String {
    let body = &src[src.find('"').unwrap() + 1..];
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => return out,
            '\\' => match chars.next().unwrap() {
                'n' => out.push('\n'),
                '\n' => {
                    while chars.peek().is_some_and(|c| c.is_whitespace()) {
                        chars.next();
                    }
                }
                other => panic!("escape \\{other} not expected"),
            },
            _ => out.push(c),
        }
    }
    panic!("unterminated literal")
}

#[test]
fn the_csv_example_reads_and_the_rust_example_uses_it() {
    let csv = doc_blocks("docs/polars.md", "text")
        .into_iter()
        .find(|b| b.starts_with("re,mach,alpha,cl,cd,cm\n"))
        .expect("the CSV example");
    let sets = read_polar_csv(&csv).unwrap();
    // Two Reynolds numbers, two points each.
    assert_eq!(sets.len(), 2, "{sets:?}");
    let rust = doc_blocks("docs/polars-method.md", "rust");
    let code = rust
        .iter()
        .find(|b| b.contains("read_polar_csv("))
        .expect("the Rust example");
    let at = code.find("read_polar_csv(").unwrap();
    let literal = rust_literal(&code[at..]);
    assert_eq!(literal, csv);
    assert_eq!(read_polar_csv(&literal).unwrap(), sets);
}

#[test]
fn rust_literal_reads_continuations() {
    assert_eq!(rust_literal("f(\"a\\n\\\n     b\\n\")"), "a\nb\n");
    assert_eq!(rust_literal("\"x\""), "x");
}

/// T1854: the page's first side-file example (`Wing, 1, root.csv` ...) is
/// a side file `read_side_file` reads for a three-section wing: sections 1
/// and 2 share root.csv (the page's CSV example), section 3 gets tip.csv.
#[test]
fn the_side_file_example_reads() {
    let side = doc_blocks("docs/polars.md", "text")
        .into_iter()
        .find(|b| b.starts_with("# surface, section"))
        .expect("the side-file example");
    let csv = doc_blocks("docs/polars.md", "text")
        .into_iter()
        .find(|b| b.starts_with("re,mach,alpha,cl,cd,cm\n"))
        .unwrap();
    let d = std::env::temp_dir().join(format!(
        "volar-polar-doc-blocks-{}",
        volar_testdata::test_id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("root.csv"), &csv).unwrap();
    std::fs::write(
        d.join("tip.csv"),
        "re,mach,alpha,cl,cd,cm\n1e6,0,-4,-0.2,0.010,0.01\n1e6,0,8,0.7,0.020,-0.01\n",
    )
    .unwrap();
    let avl = volar_io::avl::parse_avl(
        "Side\n0.0\n0 0 0.0\n6.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
         SURFACE\nWing\n4 1.0 8 1.0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0.2 2 0 0.7 0\nSECTION\n0.5 4 0 0.4 0\n",
    )
    .unwrap();
    let polars = volar_aero::polar::read_side_file(&side, &avl, &d).unwrap();
    assert_eq!(polars.sections, vec![vec![Some(0), Some(0), Some(1)]]);
    assert_eq!(polars.tables.len(), 2);
    assert_eq!(polars.tables[0], read_polar_csv(&csv).unwrap());
    // A surface the model lacks is refused.
    let wrong = side.replace("Wing, 3", "Fin, 3");
    assert!(volar_aero::polar::read_side_file(&wrong, &avl, &d).is_err());
    std::fs::remove_dir_all(&d).unwrap();
}
