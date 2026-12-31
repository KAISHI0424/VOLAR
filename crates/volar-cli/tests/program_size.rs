//! T3790: the released programs come without the names of their functions, a
//! fifth of what `volar` weighs, and a crash still names its file and line.
//!
//! - Both workspaces' release profiles leave the symbols out, and docs/ci.md
//!   says how much that is.
//! - Built for release on Linux, `volar` has no symbol table.
//! - A panic's place is part of the code, not of the symbols.

use volar_testdata::{doc_text, workspace_root};

/// The lines of `[name]` in the text of a Cargo.toml.
fn section<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let head = format!("[{name}]");
    let after = text.lines().skip_while(|l| *l != head).skip(1);
    after.take_while(|l| !l.starts_with('[')).collect()
}

#[test]
fn both_release_profiles_leave_the_symbols_out() {
    for file in ["Cargo.toml", "python/volar-py/Cargo.toml"] {
        let text = std::fs::read_to_string(workspace_root().join(file)).unwrap();
        let profile = section(&text, "profile.release");
        assert!(profile.contains(&"strip = \"symbols\""), "{file}");
    }
    let page = doc_text("docs/ci.md");
    let row = page.lines().find(|l| l.starts_with("| `volar` |")).unwrap();
    let cells: Vec<f64> = (row.split('|').skip(2))
        .filter_map(|c| c.trim().parse().ok())
        .collect();
    let [with, without, one_unit] = cells[..] else {
        panic!("{row}");
    };
    assert!(without < 0.8 * with && one_unit < without, "{row}");
}

/// The section types of a 64-bit little-endian ELF file.
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn section_types(file: &[u8]) -> Vec<u32> {
    let int = |at: usize, len: usize| {
        let bytes = &file[at..at + len];
        (bytes.iter().rev()).fold(0_u64, |n, b| (n << 8) | u64::from(*b))
    };
    let at = |x: u64| usize::try_from(x).unwrap();
    assert_eq!(&file[..6], b"\x7fELF\x02\x01");
    let (table, size, count) = (at(int(0x28, 8)), at(int(0x3a, 2)), at(int(0x3c, 2)));
    (0..count)
        .map(|k| u32::try_from(int(table + k * size + 4, 4)).unwrap())
        .collect()
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[test]
fn a_released_program_has_no_symbol_table() {
    const SYMTAB: u32 = 2;
    let program = std::fs::read(env!("CARGO_BIN_EXE_volar")).unwrap();
    let types = section_types(&program);
    assert!(types.len() > 10, "{types:?}");
    // Built for debugging it keeps the names, so the reader above can tell.
    assert_eq!(types.contains(&SYMTAB), cfg!(debug_assertions), "{types:?}");
}

#[test]
fn a_crash_names_its_file_and_line() {
    use std::sync::{Arc, Mutex};
    let said = Arc::new(Mutex::new(String::new()));
    let to = Arc::clone(&said);
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        *to.lock().unwrap() = info.location().map_or(String::new(), ToString::to_string);
    }));
    let line = line!() + 1;
    let crashed = std::panic::catch_unwind(|| panic!("on purpose"));
    std::panic::set_hook(before);
    assert!(crashed.is_err());
    let said = said.lock().unwrap().replace('\\', "/");
    let want = format!("crates/volar-cli/tests/program_size.rs:{line}:");
    assert!(said.contains(&want), "{said}");
}
