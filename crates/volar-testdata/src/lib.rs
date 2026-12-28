//! Test helpers for VOLAR.
//!
//! - Locate the pinned AVL sample inputs in `reference/avl-3.52/runs/`.
//! - Load the reference outputs in `reference/outputs/<case>/` (written by
//!   `tools/gen_ref_outputs.sh`) into plain structs.
//! - Read the other OPER output commands of the solver samples' first run
//!   case in `reference/outputs/<case>/text/` and `mrf/` (written by
//!   `tools/run_avl_commands.sh`).
//! - Load the geometry dumps `reference/outputs/<case>/geom.txt` (AVL's own
//!   geometry arrays, written by `tools/gen_geom_dumps.sh`).
//! - Load AVL's system matrices `reference/outputs/<case>/sys.txt`
//!   (written by `tools/sysdump/run.sh`).
//! - Load the Fortran probe outputs in `tests/data/probes/` (written by
//!   `tools/probes/run.sh`).
//!
//! Only used by tests; never a dependency of the shipped crates.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

mod coarse;
mod commands;
mod geom;
mod mrf;
mod probes;
mod solver;
mod solver_write;
pub mod status;
mod sysmat;
pub mod tasks_lint;
mod trmset;

pub use coarse::with_chordwise;
pub use commands::{
    CASE2_CASES, CommandFormat, IMAGE_CASES, MRF_COMMANDS, SIDESLIP_CASES, SIDESLIP_MRF_COMMANDS,
    TEXT_COMMANDS, case2_output, command_output, command_output_path, sideslip_output,
};
pub use geom::{
    GeomBody, GeomDesignGain, GeomDump, GeomGain, GeomStrip, GeomSurface, GeomVortex, parse_geom,
    reference_geom,
};
pub use mrf::{Eigenvalue, LISTING_KINDS, MrfFile, MrfRow, fortran_number, parse_eig, parse_mrf};
pub use probes::{parse_probe, probe_rows, probe_text, probes_dir};
pub use solver::{
    DerivRow, EXTRA_SOLVER_CASES, FarFieldRow, FlightState, ForceRow, MACH_CASES, SOLVER_CASES,
    SecondState, SolverDump, SpanRow, SurfaceLocalRow, TotalRow, TraceRow, TraceVelRow,
    VISCOUS_CASES, VelRow, parse_solver, reference_solver, solver_keys, solver_rows,
};
pub use solver_write::{es25_16e3, write_solver};
pub use sysmat::{SYS_CASES, StateSystem, SysState, SystemMatrices, parse_sys, sys_dump};
pub use trmset::{TrimSetupState, looping_setup_states, parse_trim_setup, trim_setup_states};

/// AVL version the reference data comes from.
pub const AVL_VERSION: &str = "3.52";

/// Whether the math library is glibc's (Linux with the gnu C library).
/// AVL's reference outputs were made by gfortran on Linux, whose `cos` and
/// `sin` are glibc's. Rust calls the same ones there, so only on such a
/// system is VOLAR's mesh AVL's to the last digit, and only there can a
/// result that depends on the mesh be AVL's bit for bit.
pub const GLIBC_MATH: bool = cfg!(all(target_os = "linux", target_env = "gnu"));

/// What an exact-match test allows where the math library is not glibc's
/// (Windows, macOS, musl): this fraction of the compared array's peak.
/// Approved by Kaishi on 2026-12-07 (00:56 UTC) for every exact-match test.
pub const OFF_GLIBC_PEAK_TOL: f64 = 1e-12;

/// The tolerance of an exact-match test: `None` (bit for bit) with glibc's
/// math library, [`OFF_GLIBC_PEAK_TOL`] of the array's peak elsewhere.
pub const fn exact_match_tol() -> Option<f64> {
    if GLIBC_MATH {
        None
    } else {
        Some(OFF_GLIBC_PEAK_TOL)
    }
}

/// Kaishi's noise rule (T820, approved 2026-12-12): a unit or column whose
/// peak is below [`OFF_GLIBC_PEAK_TOL`] of the largest one's peak holds
/// only rounding noise (`h`'s side-velocity unit solution, about 1e-20), so
/// relative to its own peak it can never match off glibc. Such a part is
/// compared against an absolute floor of [`OFF_GLIBC_PEAK_TOL`] times the
/// largest peak: `Some(floor)` for it, `None` for a part with real values
/// (compared as before). Exact-match tests still compare it bit for bit
/// with glibc.
#[must_use]
pub fn noise_unit_floor(peak: f64, largest: f64) -> Option<f64> {
    let floor = OFF_GLIBC_PEAK_TOL * largest;
    (peak < floor).then_some(floor)
}

/// Error while finding or reading test data.
#[derive(Debug, Clone, PartialEq)]
pub struct DataError(pub String);

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DataError {}

/// Root of the VOLAR workspace.
pub fn workspace_root() -> PathBuf {
    // This crate lives in <root>/crates/volar-testdata.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crate is two levels below the workspace root")
        .to_path_buf()
}

/// The text of a page of the repository, such as `docs/sweep.md`, with LF
/// line ends: git checks the pages out with CRLF on Windows, where a test
/// that looks for a text across lines would miss it (T2807).
///
/// # Panics
/// When the page can't be read.
#[must_use]
pub fn doc_text(page: &str) -> String {
    std::fs::read_to_string(workspace_root().join(page))
        .unwrap_or_else(|e| panic!("{page}: {e}"))
        .replace("\r\n", "\n")
}

/// A name part for a test's temporary files, such as `1234-7`: the process
/// and the thread. The test runner gives each test a thread of its own, so
/// two tests running at the same time never share a folder, even when
/// their helper is given the same tag; within one test it stays the same,
/// so a path can be built twice. Every temporary path of the tests holds
/// it or a counter (tests/temporary_folders.rs).
///
/// What the test left in the temporary folder under such a name
/// (`volar...` with the id in it) is removed when its thread ends, unless a
/// panic was seen on it: a failed test's files stay to be looked at (T2632).
/// So a folder that other tests use too needs a name with a counter.
pub fn test_id() -> String {
    LEFTOVERS.with(|l| l.id.clone())
}

/// Writes the script `text` to `path` as a program that can be started at once
/// (T3479). `std::fs::write` can't: a program that another thread starts just
/// then holds the open file until it runs, and "Text file busy" is the answer
/// to whoever starts the script meanwhile. Here a shell of its own writes it,
/// so this process never has the file open.
///
/// # Panics
/// If the file can't be written.
#[cfg(unix)]
pub fn write_program(path: &std::path::Path, text: &str) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut shell = Command::new("/bin/sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("a shell");
    // Taken out of the shell: its end closes the pipe.
    let mut pipe = shell.stdin.take().expect("its input");
    pipe.write_all(text.as_bytes()).expect("the script");
    drop(pipe);
    let status = shell.wait().expect("the shell's end");
    assert!(status.success(), "{} can't be written", path.display());
}

thread_local! {
    static LEFTOVERS: Leftovers = Leftovers::new();
}

/// [`test_id`]'s name part, and the removal of the paths that hold it.
struct Leftovers {
    id: String,
    thread: std::thread::ThreadId,
}

/// The threads a panic was seen on.
static PANICKED: std::sync::Mutex<Vec<std::thread::ThreadId>> = std::sync::Mutex::new(Vec::new());

impl Leftovers {
    fn new() -> Self {
        // The test runner catches a test's panic, so its thread ends as any
        // other: the hook is what sees it.
        static HOOK: std::sync::Once = std::sync::Once::new();
        HOOK.call_once(|| {
            let before = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                if let Ok(mut p) = PANICKED.lock() {
                    p.push(std::thread::current().id());
                }
                before(info);
            }));
        });
        let thread = std::thread::current().id();
        let number: String = format!("{thread:?}")
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        Self {
            id: format!("{}-{number}", std::process::id()),
            thread,
        }
    }
}

impl Drop for Leftovers {
    fn drop(&mut self) {
        if PANICKED.lock().is_ok_and(|p| p.contains(&self.thread)) {
            return;
        }
        let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
            return;
        };
        for e in entries.flatten() {
            if !holds_id(&e.file_name().to_string_lossy(), &self.id) {
                continue;
            }
            // What can't be removed (a file still open on Windows) stays.
            let _ = match e.file_type() {
                Ok(t) if t.is_dir() => std::fs::remove_dir_all(e.path()),
                _ => std::fs::remove_file(e.path()),
            };
        }
    }
}

/// Whether `name` is a test's (`volar...`) with `id` in it, not as a part of
/// longer numbers.
fn holds_id(name: &str, id: &str) -> bool {
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    name.starts_with("volar")
        && name.match_indices(id).any(|(at, _)| {
            !digit(name[..at].chars().next_back()) && !digit(name[at + id.len()..].chars().next())
        })
}

/// The ```toml blocks of a page of the workspace (a path such as
/// `docs/sweep.md`), in page order, with `\n` line ends, so tests compare
/// against the page's own text instead of a copy of it.
///
/// # Panics
/// When the page can't be read or a block has no closing fence.
pub fn doc_toml_blocks(page: &str) -> Vec<String> {
    doc_blocks(page, "toml")
}

/// The fenced blocks of a page of the workspace whose fence names
/// `lang` (```` ```text ````, ```` ```rust ````, ...), as [`doc_toml_blocks`].
///
/// # Panics
/// When the page can't be read or a block has no closing fence.
pub fn doc_blocks(page: &str, lang: &str) -> Vec<String> {
    let text = std::fs::read_to_string(workspace_root().join(page))
        .unwrap_or_else(|e| panic!("{page}: {e}"))
        .replace("\r\n", "\n");
    let fence = format!("```{lang}\n");
    let mut blocks = Vec::new();
    let mut at = 0;
    while let Some(k) = text[at..].find(&fence) {
        let start = at + k + fence.len();
        let len = text[start..].find("```").expect("a closing fence");
        blocks.push(text[start..start + len].to_string());
        at = start + len + 3;
    }
    blocks
}

/// The failed-rows fragment of docs/sweep.md: the `[[parameter]]` tables
/// `volar sweep --failed-parameters` prints for rows 2 and 5 of the
/// tests/data/sweepfile sweep.
pub fn sweep_doc_failed_rows() -> String {
    doc_toml_blocks("docs/sweep.md")
        .into_iter()
        .find(|b| b.starts_with("[[parameter]]\n"))
        .expect("the failed-rows fragment of docs/sweep.md")
}

/// Folder with AVL's sample inputs (`.avl`, `.run`, `.mass`, airfoil and body files).
pub fn runs_dir() -> PathBuf {
    workspace_root()
        .join("reference")
        .join(format!("avl-{AVL_VERSION}"))
        .join("runs")
}

/// The folder holding a solver-dump sample's `.avl` file: AVL's sample
/// folder, or `tests/data/machdumps` for T363's copies of vanilla at other
/// Mach numbers ([`MACH_CASES`]).
#[must_use]
pub fn solver_case_dir(case: &str) -> PathBuf {
    if solver::MACH_CASES.contains(&case) {
        workspace_root().join("tests/data/machdumps")
    } else {
        runs_dir()
    }
}

/// Folder with the reference outputs, one subfolder per sample.
pub fn outputs_dir() -> PathBuf {
    workspace_root().join("reference").join("outputs")
}

/// Path of a sample file in the runs folder, e.g. `sample_path("vanilla.avl")`.
pub fn sample_path(name: &str) -> PathBuf {
    runs_dir().join(name)
}

/// Names (without extension) of every sample `.avl` file, sorted.
pub fn sample_cases() -> Vec<String> {
    let mut cases: Vec<String> = fs::read_dir(runs_dir())
        .expect("reference runs folder is readable")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "avl"))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    cases.sort();
    cases
}

/// Reference outputs of one sample.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceCase {
    /// Sample name, e.g. `vanilla`.
    pub name: String,
    /// Total forces (OPER > FT), one per run case, in run-case order.
    pub forces: Vec<MrfFile>,
    /// Stability derivatives (OPER > ST), one per run case, in run-case order.
    pub stability: Vec<MrfFile>,
    /// Eigenvalues of all run cases, if the sample has a mass file and AVL succeeded.
    pub eigenvalues: Option<Vec<Eigenvalue>>,
}

/// Load the reference outputs of one sample.
pub fn reference_case(name: &str) -> Result<ReferenceCase, DataError> {
    let dir = outputs_dir().join(name);
    if !dir.is_dir() {
        return Err(DataError(format!("no reference outputs for '{name}'")));
    }
    let load_series = |prefix: &str| -> Result<Vec<MrfFile>, DataError> {
        let mut found = BTreeMap::new();
        for entry in fs::read_dir(&dir).map_err(|e| DataError(e.to_string()))? {
            let file = entry.map_err(|e| DataError(e.to_string()))?.file_name();
            let file = file.to_string_lossy();
            if let Some(n) = file
                .strip_prefix(prefix)
                .and_then(|r| r.strip_suffix(".txt"))
                .and_then(|n| n.parse::<usize>().ok())
            {
                found.insert(n, dir.join(file.as_ref()));
            }
        }
        let mut out = Vec::new();
        for (i, (n, path)) in found.into_iter().enumerate() {
            if n != i + 1 {
                return Err(DataError(format!("{name}: {prefix}{} missing", i + 1)));
            }
            out.push(parse_mrf(&read(&path)?).map_err(|e| at(&path, e))?);
        }
        Ok(out)
    };
    let eig_path = dir.join("eig.txt");
    let eigenvalues = if eig_path.exists() {
        Some(parse_eig(&read(&eig_path)?).map_err(|e| at(&eig_path, e))?)
    } else {
        None
    };
    Ok(ReferenceCase {
        name: name.to_string(),
        forces: load_series("ft-")?,
        stability: load_series("st-")?,
        eigenvalues,
    })
}

fn read(path: &Path) -> Result<String, DataError> {
    fs::read_to_string(path).map_err(|e| DataError(format!("{}: {e}", path.display())))
}

fn at(path: &Path, e: DataError) -> DataError {
    DataError(format!("{}: {}", path.display(), e.0))
}

/// Words split further where a `+` or `-` follows a digit or a point, as
/// where two of AVL's fixed-width numbers touch (`-0.558E-01-0.335E-14`
/// is `-0.558E-01` and `-0.335E-14`); an exponent's sign (after `E`) and
/// words of text (`d(alpha)`, `x-y`) stay whole. Replay comparisons split
/// both sides with it.
#[must_use]
pub fn split_touching<'a>(words: &[&'a str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    for w in words {
        let b = w.as_bytes();
        let mut start = 0;
        for i in 1..b.len() {
            if (b[i] == b'-' || b[i] == b'+') && (b[i - 1].is_ascii_digit() || b[i - 1] == b'.') {
                out.push(&w[start..i]);
                start = i;
            }
        }
        out.push(&w[start..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_samples() {
        let cases = sample_cases();
        assert_eq!(cases.len(), 55);
        assert!(cases.contains(&"vanilla".to_string()));
        assert!(sample_path("sd7037.dat").is_file());
    }

    #[test]
    fn loads_vanilla_reference() {
        let case = reference_case("vanilla").unwrap();
        assert_eq!(case.forces.len(), 5);
        assert_eq!(case.stability.len(), 5);
        assert!(case.eigenvalues.is_none());
        let ft = &case.forces[0];
        assert_eq!(ft.kind, "TOT");
        assert_eq!(ft.title, "Plane Vanilla");
        assert_eq!(ft.scalar("Sref"), Some(9.0));
        assert_eq!(ft.scalar("CLtot"), Some(1.166_47));
        assert_eq!(ft.scalar("Alpha"), Some(8.253_581_622_260_846));
        assert_eq!(ft.controls.len(), 4);
        assert_eq!(
            ft.controls[2],
            ("elevator".to_string(), 8.498_723_626_682_951)
        );
        let st = &case.stability[0];
        assert_eq!(st.kind, "DERMATS");
        assert_eq!(st.scalar("CLa"), Some(4.770_992_030_640_923));
        assert_eq!(
            st.scalar("Neutral point Xnp"),
            Some(6.783_861_345_251_313e-1)
        );
        assert_eq!(st.vector("CLd*").map(<[f64]>::len), Some(4));
    }

    #[test]
    fn loads_eigenvalues() {
        let case = reference_case("plane").unwrap();
        let eig = case.eigenvalues.unwrap();
        assert_eq!(eig.len(), 8);
        assert_eq!(
            eig[1],
            Eigenvalue {
                run_case: 1,
                re: -0.249_252_05,
                im: 2.009_945_1
            }
        );
    }

    #[test]
    fn every_reference_case_loads() {
        for case in sample_cases() {
            let r = reference_case(&case).unwrap_or_else(|e| panic!("{e}"));
            assert!(!r.forces.is_empty(), "{case}");
            assert_eq!(r.forces.len(), r.stability.len(), "{case}");
        }
    }

    #[test]
    fn missing_case_is_an_error() {
        assert!(reference_case("no-such-case").is_err());
    }
}
