//! AVL's start-up text (T1056): what `avl FILE` prints before its first
//! ` AVL   c>` prompt, for `volar replay --start-up`.

use std::path::Path;

/// AVL's banner (avl.f FORMAT 1005).
const BANNER: &str = "\n ===================================================\n  Athena Vortex Lattice  Program      Version  3.52\n  Copyright (C) 2002   Mark Drela, Harold Youngren\n\n  This software comes with ABSOLUTELY NO WARRANTY,\n    subject to the GNU General Public License.\n\n  Caveat computor\n ===================================================\n";

/// The line before each companion file.
const RULE: &str = "\n ---------------------------------------------------------------\n";

/// `text` with a character for each of its UTF-8 bytes, as a session of
/// bytes holds its texts.
pub fn a_character_per_byte(text: &str) -> String {
    text.bytes().map(char::from).collect()
}

/// T3208, T3209: the names of a configuration read from `bytes` in the folder
/// `dir`, as a session of bytes holds them: its title and those of its
/// surfaces, bodies, controls and design variables.
pub fn names_as_bytes(avl: &mut volar_io::avl::AvlFile, bytes: &[u8], dir: &Path) {
    if std::str::from_utf8(bytes).is_ok() && !volar_io::avl::keep_cut_names(avl, bytes, dir) {
        for name in volar_io::avl::names_mut(avl) {
            *name = a_character_per_byte(name);
        }
    }
}

/// AVL's messages about a mass file's bad rows (MASGET's FORMAT 1500): the
/// line's first 80 bytes, padded (T1548, T3213).
///
/// AVL prints nothing for VOLAR's other mass warnings (T1549: text past a
/// column, more than ten numbers, a short row, a value set again) or for a
/// unit name cut at 32 bytes, recorded in tests/data/masscmd.
// Ported from AVL 3.52 amass.f: MASGET (WRITE 1500)
pub fn bad_mass_rows(bytes: &[u8], file: &volar_io::mass::MassFile) -> Vec<u8> {
    let mut text = Vec::new();
    let rows: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
    let bad = |w: &&volar_io::Warning| w.message.starts_with("bad data line ignored");
    for w in file.warnings.iter().filter(bad) {
        let row = rows.get(w.line - 1).copied().unwrap_or_default();
        let row = row.strip_suffix(b"\r").unwrap_or(row);
        text.extend(format!(" * Bad data line{:5}  ignored:  ", w.line).bytes());
        text.extend(row.iter().copied().chain(std::iter::repeat(b' ')).take(80));
        text.push(b'\n');
    }
    text
}

/// What AVL prints from its banner to its top-level menu when it starts on
/// `path` (named without its folder) and the `.mass` and `.run` files
/// beside it. `typed` is the name given to AVL when it has no `.avl`: AVL
/// says that it can't open it and tries the name with `.avl`. `msho` is
/// MASSHO's and APPSHO's text for the mass file.
///
/// # Errors
/// Why VOLAR does not have the whole text: AVL prints a message of its own
/// that VOLAR does not repeat, or stops.
// Ported from AVL 3.52 avl.f: AVL (start-up)
pub fn text(
    path: &Path,
    typed: Option<&Path>,
    mass: Option<&volar_io::mass::MassFile>,
    msho: &[u8],
    menu: &str,
) -> Result<Vec<u8>, String> {
    let shown = |p: &Path| {
        p.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut out = BANNER.as_bytes().to_vec();
    if let Some(typed) = typed {
        out.extend(
            format!(
                "\n ** Open error on file: {}\n    Trying alternative: {}\n",
                shown(typed),
                shown(path)
            )
            .into_bytes(),
        );
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let (file, load) = volar_geom::input::load_avl_text(&bytes, dir, &shown(path))
        .map_err(|e| format!("AVL does not load the file: {e}"))?;
    if let Some(w) = load.more {
        return Err(format!("line {}: {}", w.line, w.message));
    }
    out.extend(load.bytes);

    let mass_path = volar_io::case::companion_path(path, "mass");
    out.extend(format!("{RULE} Trying to read file: {}  ...\n", shown(&mass_path)).into_bytes());
    match (mass, std::fs::read(&mass_path)) {
        (Some(mass), Ok(bytes)) => {
            out.extend(bad_mass_rows(&bytes, mass));
            out.extend_from_slice(b"\n Mass distribution read ...\n");
            out.extend_from_slice(msho);
        }
        _ => out.extend(
            format!(
                "\n Mass file  {}  open error\n Internal mass defaults used\n",
                shown(&mass_path)
            )
            .into_bytes(),
        ),
    }

    let run_path = volar_io::case::companion_path(path, "run");
    out.extend(format!("{RULE} Trying to read file: {}  ...\n", shown(&run_path)).into_bytes());
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let (text, read) =
        volar_aero::oper::start_up_run_file(&file, latin1, &shown(&run_path), &run_path)
            .map_err(|e| format!("{}: {e:?}", shown(&run_path)))?;
    out.extend(text);
    if !read {
        out.extend_from_slice(b" Internal run case defaults used\n\n Initializing run cases...\n");
    }
    out.extend_from_slice(menu.as_bytes());
    Ok(out)
}
