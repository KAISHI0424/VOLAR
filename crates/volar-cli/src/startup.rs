//! AVL's start-up text (T1056): what `avl FILE` prints before its first
//! ` AVL   c>` prompt, for `volar replay --start-up`.

use std::path::Path;

use volar_geom::mesh::Mesh;
use volar_io::text::latin1_bytes;

/// AVL's banner (avl.f FORMAT 1005).
const BANNER: &str = "\n ===================================================\n  Athena Vortex Lattice  Program      Version  3.52\n  Copyright (C) 2002   Mark Drela, Harold Youngren\n\n  This software comes with ABSOLUTELY NO WARRANTY,\n    subject to the GNU General Public License.\n\n  Caveat computor\n ===================================================\n";

/// The line before each companion file.
const RULE: &str = "\n ---------------------------------------------------------------\n";

/// A mass file as `volar replay` shows it: as every command reads it, but
/// byte by byte when the session prints its texts so (`latin1`) or when AVL
/// cuts a unit name inside a character, whose first bytes AVL's listings and
/// menus then print (T1550).
pub fn mass_file(bytes: &[u8], latin1: bool) -> volar_io::mass::MassFile {
    let file = volar_io::mass::parse_mass_bytes(bytes);
    if latin1 || file.unit_partial_bytes.iter().any(|&k| k > 0) {
        return volar_io::mass::parse_mass_bytewise(bytes);
    }
    file
}

/// `text` with a character for each of its UTF-8 bytes, as a session of
/// bytes holds its texts.
pub fn a_character_per_byte(text: &str) -> String {
    text.bytes().map(char::from).collect()
}

/// T3203: the run cases' titles of a session in UTF-8 that is one of bytes
/// from here on: AVL keeps the bytes each title was read or typed with.
pub fn titles_as_bytes(tables: &mut volar_io::run::read::RunTables) {
    for t in tables.titles.iter_mut().flatten() {
        *t = a_character_per_byte(t);
    }
}

/// T3208: the names of a configuration read as UTF-8 text, in a session of
/// bytes: its title and those of its surfaces, bodies, controls and design
/// variables, in the file and in the lattice made of it.
pub fn names_as_bytes(avl: &mut volar_io::avl::AvlFile, mesh: &mut Mesh) {
    let to_bytes = |name: &mut String| *name = a_character_per_byte(name);
    to_bytes(&mut avl.header.title);
    for s in &mut avl.surfaces {
        to_bytes(&mut s.name);
        for section in &mut s.sections {
            section
                .controls
                .iter_mut()
                .for_each(|c| to_bytes(&mut c.name));
            section
                .designs
                .iter_mut()
                .for_each(|d| to_bytes(&mut d.name));
        }
    }
    avl.bodies.iter_mut().for_each(|b| to_bytes(&mut b.name));
    mesh.surfaces.iter_mut().for_each(|s| to_bytes(&mut s.name));
    mesh.bodies.iter_mut().for_each(|b| to_bytes(&mut b.name));
}

/// T3208: the unit names of a mass file read as UTF-8 text, in a session of
/// bytes.
pub fn units_as_bytes(mass: &mut volar_io::mass::MassFile) {
    if !mass.latin1 {
        for q in [
            &mut mass.length_unit,
            &mut mass.mass_unit,
            &mut mass.time_unit,
        ] {
            q.unit = a_character_per_byte(&q.unit);
        }
        mass.latin1 = true;
    }
}

/// AVL's messages about a mass file's bad rows (MASGET's FORMAT 1500): the
/// line's first 80 characters, padded (T1548).
///
/// AVL prints nothing for VOLAR's other mass warnings (T1549: text past a
/// column, more than ten numbers, a short row, a value set again) or for a
/// unit name cut at 32 bytes, recorded in tests/data/masscmd.
// Ported from AVL 3.52 amass.f: MASGET (WRITE 1500)
pub fn bad_mass_rows(bytes: &[u8], file: &volar_io::mass::MassFile) -> Vec<u8> {
    let mut text = Vec::new();
    let decoded: std::borrow::Cow<str> = if file.latin1 {
        bytes.iter().map(|&b| char::from(b)).collect()
    } else {
        volar_io::text::decode(bytes).text
    };
    let rows: Vec<&str> = decoded.split('\n').collect();
    let bad = |w: &&volar_io::Warning| w.message.starts_with("bad data line ignored");
    for w in file.warnings.iter().filter(bad) {
        let row = rows
            .get(w.line - 1)
            .map_or("", |r| r.trim_end_matches('\r'));
        let row: String = row.chars().take(80).collect();
        let msg = format!(" * Bad data line{:5}  ignored:  {row:<80}\n", w.line);
        match latin1_bytes(&msg).filter(|_| file.latin1) {
            Some(b) => text.extend(b),
            None => text.extend_from_slice(msg.as_bytes()),
        }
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
