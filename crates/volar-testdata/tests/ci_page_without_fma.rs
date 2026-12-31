//! T2946: docs/ci.md's table of the tests that hold what glibc gives on a
//! processor with FMA names tests that exist, each file once, and as many as
//! the page says.

use volar_testdata::{doc_text, workspace_root};

#[test]
fn the_page_names_tests_that_exist() {
    let page = doc_text("docs/ci.md");
    let (_, section) = page.split_once("## On a processor without FMA\n").unwrap();
    let section = section.split("\n## ").next().unwrap();
    let rows: Vec<Vec<&str>> = (section.lines())
        .filter(|l| l.starts_with("| `"))
        .map(|l| l.trim_matches('|').split(" | ").map(str::trim).collect())
        .collect();
    let mut files: Vec<&str> = rows.iter().map(|r| r[0].trim_matches('`')).collect();
    let mut named = 0;
    for (file, row) in files.iter().zip(&rows) {
        let path = workspace_root().join("crates").join(file);
        let code = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        for test in row[1].split(", ") {
            let test = format!("fn {}(", test.trim_matches('`'));
            assert!(code.contains(&test), "{file}: no {test}");
            named += 1;
        }
    }
    let said = section.split_once(" tests ").unwrap().1;
    let said: usize = said.split_once(' ').unwrap().0.parse().unwrap();
    assert_eq!(named, said);
    files.sort_unstable();
    files.dedup();
    assert_eq!(files.len(), rows.len());
}
