//! T1033 (plan P8), T1442: tools/polars/xfoil_to_csv.py's sample output
//! (tests/data/polars-xfoil/naca2412.csv, written from the two XFOIL-format
//! files beside it) reads with `read_polar_csv` into the same sets, bit for
//! bit, as reading each XFOIL file; the tool's README names both licences.

use std::path::PathBuf;
use volar_io::polar::{read_polar_csv, read_xfoil_polar};

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn script_output_reads_as_the_xfoil_files() {
    let dir = "tests/data/polars-xfoil";
    let sets = read_polar_csv(&read(&format!("{dir}/naca2412.csv"))).unwrap();
    let files = ["naca2412_re5e5.pol", "naca2412_re1e6.pol"];
    assert_eq!(sets.len(), files.len());
    for (set, file) in sets.iter().zip(files) {
        let polar = read_xfoil_polar(&read(&format!("{dir}/{file}"))).unwrap();
        let want = polar.to_set().unwrap();
        assert_eq!(set, &want, "{file}");
        assert_eq!(set.alpha.len(), 7, "{file}");
    }
    assert_eq!(sets[0].reynolds, 5e5);
    assert_eq!(sets[1].reynolds, 1e6);
}

#[test]
fn readme_names_the_licences() {
    let readme = read("tools/polars/README.md");
    for name in [
        "XFOIL (Mark Drela, MIT): GPL-2",
        "NeuralFoil (Peter Sharpe): MIT licence",
        "xfoil_to_csv.py",
        "polar_xfoil_csv.rs",
    ] {
        assert!(readme.contains(name), "README lacks {name:?}");
    }
    assert!(repo("tools/polars/xfoil_to_csv.py").is_file());
}

/// T1442: docs/polars.md names the script and its sample output, and both
/// paths exist.
#[test]
fn polars_doc_names_the_script() {
    let doc = ["docs/polars.md", "docs/polars-method.md"]
        .map(read)
        .concat();
    for path in [
        "tools/polars/xfoil_to_csv.py",
        "tests/data/polars-xfoil/naca2412.csv",
    ] {
        assert!(doc.contains(&format!("`{path}`")), "polars.md lacks {path}");
        assert!(repo(path).is_file(), "{path} is missing");
    }
    assert!(doc.contains("`polar_xfoil_csv.rs`"));
}

/// The text of the README's first fenced block of `kind` after `after`.
fn block<'a>(text: &'a str, after: &str, kind: &str) -> &'a str {
    let rest = &text[text.find(after).expect("heading")..];
    let open = format!("```{kind}\n");
    let start = rest.find(&open).expect("block") + open.len();
    let end = start + rest[start..].find("```").expect("block end");
    &rest[start..end]
}

/// T1443: the README's refused-rows example gives, with `read_polar_csv`,
/// the very message the README says the script prints.
#[test]
fn readme_refusal_is_read_polar_csvs_message() {
    let readme = read("tools/polars/README.md").replace("\r\n", "\n");
    let rows = block(&readme, "## Refused rows", "csv");
    let printed = block(&readme, "## Refused rows", "text").trim_end();
    let error = read_polar_csv(rows).unwrap_err().to_string();
    assert_eq!(
        printed,
        format!("xfoil_to_csv.py: {error}; VOLAR would refuse the CSV")
    );
    let script = read("tools/polars/xfoil_to_csv.py");
    assert!(script.contains("VOLAR would refuse the CSV"));
}

/// T1444: the README's range message is the script's `RANGE_ERROR`
/// template filled in with the README's option and range.
#[test]
fn readme_range_message_is_the_scripts() {
    let readme = read("tools/polars/README.md").replace("\r\n", "\n");
    let printed = block(&readme, "## NeuralFoil ranges", "text").trim_end();
    let script = read("tools/polars/xfoil_to_csv.py").replace("\r\n", "\n");
    let start = script.find("RANGE_ERROR = \"").expect("RANGE_ERROR") + 15;
    let template = &script[start..start + script[start..].find('"').unwrap()];
    let filled = template
        .replace("{option}", "--alpha")
        .replace("{text}", "8:-4:2");
    assert_eq!(printed, filled);
    assert!(script.contains("RANGE_ERROR.format(option=option, text=text)"));
}

/// T1445: a CRLF copy of an XFOIL file (as XFOIL writes on Windows) reads
/// into the same set, bit for bit, as the LF file and as the script's CSV.
#[test]
fn crlf_xfoil_file_reads_the_same() {
    let dir = "tests/data/polars-xfoil";
    let crlf = read(&format!("{dir}/naca2412_re5e5_crlf.pol"));
    let lf = read(&format!("{dir}/naca2412_re5e5.pol"));
    assert!(crlf.contains("\r\n"), "the CRLF file lost its CRs");
    assert!(!lf.contains('\r'));
    assert_eq!(crlf.replace("\r\n", "\n"), lf);
    let set = |text: &str| read_xfoil_polar(text).unwrap().to_set().unwrap();
    assert_eq!(set(&crlf), set(&lf));
    let csv = read_polar_csv(&read(&format!("{dir}/naca2412.csv"))).unwrap();
    assert_eq!(set(&crlf), csv[0]);
    let readme = read("tools/polars/README.md");
    assert!(readme.contains("CRLF line endings"));
}

/// T1446, T1447: every edge-case XFOIL file the README lists reads, or is
/// refused, with `read_xfoil_polar` and `to_set` exactly as it says (the
/// script prints the same messages).
#[test]
fn readme_edge_cases_are_the_readers() {
    let readme = read("tools/polars/README.md").replace("\r\n", "\n");
    let listed = block(&readme, "## XFOIL files cut short or damaged", "text");
    let dir = repo("tests/data/polars-xfoil/edge");
    let mut names = Vec::new();
    for line in listed.lines() {
        let (name, said) = line.split_once(": ").expect("NAME: outcome");
        let text = read(&format!("tests/data/polars-xfoil/edge/{name}"));
        let got = match read_xfoil_polar(&text) {
            Err(e) => e.to_string(),
            Ok(polar) => match polar.to_set() {
                Err(e) => e.to_string(),
                Ok(set) => format!(
                    "{} rows, Re {}, Mach {}",
                    set.alpha.len(),
                    set.reynolds,
                    set.mach
                ),
            },
        };
        assert_eq!(said, got, "{name}");
        names.push(name.to_string());
    }
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    names.sort();
    assert_eq!(files, names, "every file in edge/ is listed once");
}

/// T1448: the README's rows with one Reynolds number written three ways
/// read into one set.
#[test]
fn reynolds_text_forms_join_one_set() {
    let readme = read("tools/polars/README.md").replace("\r\n", "\n");
    let rows = block(&readme, "## One Reynolds number written two ways", "csv");
    let sets = read_polar_csv(rows).unwrap();
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].reynolds, 5e5);
    assert_eq!(sets[0].mach, 0.0);
    assert_eq!(sets[0].alpha, [-2.0, 2.0, 4.0]);
    assert!(readme.contains("reads as one set of three rows at Re 500000"));
}

/// T1449: the README's overlap example (naca2412_re5e5.pol followed by a
/// copy written `Re = 500000`) is refused with `read_polar_csv`'s message
/// for the CSV the script would write.
#[test]
fn readme_overlap_refusal_is_read_polar_csvs() {
    let readme = read("tools/polars/README.md").replace("\r\n", "\n");
    let printed = block(&readme, "Two files of one Reynolds number", "text").trim_end();
    let sample = read("tests/data/polars-xfoil/naca2412.csv").replace("\r\n", "\n");
    let first: Vec<&str> = sample.lines().take(8).collect();
    let copy: Vec<String> = first[1..]
        .iter()
        .map(|l| l.replacen("0.500e6", "500000", 1))
        .collect();
    let csv = format!("{}\n{}\n", first.join("\n"), copy.join("\n"));
    let error = read_polar_csv(&csv).unwrap_err().to_string();
    assert_eq!(
        printed,
        format!("xfoil_to_csv.py: {error}; VOLAR would refuse the CSV")
    );
}
