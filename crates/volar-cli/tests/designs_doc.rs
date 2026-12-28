//! T1266: docs/designs.md lists exactly the subcommands that take
//! `--design` (read from the program's own argument definitions), the
//! recipes page links it, and each of its console commands runs (exit code
//! 0) in a copy of the sample folder.

use clap::CommandFactory;
use volar_cli::cli::Cli;
use volar_testdata::runs_dir;

#[test]
fn the_page_names_every_design_subcommand() {
    // Windows checks text files out with CRLF line ends.
    let page = volar_testdata::doc_text("docs/designs.md");
    let at = page.find("\n## Subcommands\n").unwrap();
    let section = &page[at..page[at + 1..]
        .find("\n## ")
        .map_or(page.len(), |e| at + 1 + e)];
    let mut listed: Vec<&str> = section
        .lines()
        .filter_map(|l| l.strip_prefix("- `volar ")?.strip_suffix('`'))
        .collect();
    listed.sort_unstable();
    let mut want: Vec<String> = Cli::command()
        .get_subcommands()
        .filter(|s| s.get_arguments().any(|a| a.get_long() == Some("design")))
        .map(|s| s.get_name().to_string())
        .collect();
    want.sort_unstable();
    assert_eq!(listed, want);
    // Windows checks text files out with CRLF line ends.
    let recipes = volar_testdata::doc_text("docs/cli-recipes.md");
    assert!(recipes.contains("[designs.md](designs.md)"));
}

#[test]
fn the_page_commands_run() {
    // Windows checks text files out with CRLF line ends.
    let page = volar_testdata::doc_text("docs/designs.md");
    let d = std::env::temp_dir().join(format!("volar-designs-doc-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(runs_dir()).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), d.join(e.file_name())).unwrap();
        }
    }
    let mut in_block = false;
    let mut ran = 0;
    for line in page.lines() {
        match line {
            "```console" => in_block = true,
            "```" => in_block = false,
            _ if in_block => {
                let cmd = line
                    .strip_prefix("$ ")
                    .expect("only commands, no output shown");
                let words: Vec<&str> = cmd.split_whitespace().collect();
                assert_eq!(words[0], "volar");
                let out = assert_cmd::Command::cargo_bin("volar")
                    .unwrap()
                    .current_dir(&d)
                    .args(&words[1..])
                    .output()
                    .unwrap();
                assert_eq!(
                    out.status.code(),
                    Some(0),
                    "{cmd}: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
                ran += 1;
            }
            _ => {}
        }
    }
    assert_eq!(ran, 6);
    let _ = std::fs::remove_dir_all(&d);
}
