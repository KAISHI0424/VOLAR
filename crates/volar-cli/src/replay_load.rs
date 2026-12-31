//! The top-level `LOAD f` of `volar replay` (T2786): the file name AVL
//! asks for, INPUT's text, and what the run cases keep.

use std::path::{Path, PathBuf};

use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::run::read::RunTables;
use volar_io::run::tables::{ICTOT, IVTOT};
use volar_io::text::typed_file_name;

/// What `RUNINI` says as it sets up the default run case.
pub const RUNINI: &[u8] = b"\n Initializing run cases...\n";

/// A configuration `LOAD` read.
pub struct Loaded {
    pub avl: AvlFile,
    pub mesh: Mesh,
    pub path: PathBuf,
    pub latin1: bool,
}

/// Why the replay stops at a `LOAD`.
pub enum Stop {
    /// The keystrokes end where AVL asks for the name.
    Ended,
    /// What AVL does here VOLAR does not repeat.
    Unlike(String),
}

/// One run case's constraint indices and values of the controls past the
/// configuration's last.
type Spare = (Vec<usize>, Vec<f64>);

/// What `LOAD` keeps from one use to the next.
pub struct Loads {
    /// `FILDEF`: the last name, also of a file that could not be opened.
    name: String,
    /// Whether a configuration was loaded.
    any: bool,
    /// Whether only the `.run` file set the run cases up: `RUNINI` gives
    /// every control AVL has room for its own constraint, `RUNGET` only the
    /// ones the file names.
    from_file: bool,
    /// Per run case, what the arrays hold of the controls that the
    /// configuration loaded now does not have.
    spare: Vec<Spare>,
}

impl Loads {
    /// Start-up loaded the configuration `name`; `from_file` when it read
    /// the run cases.
    pub fn new(name: String, from_file: bool) -> Self {
        Self {
            name,
            any: false,
            from_file,
            spare: Vec::new(),
        }
    }

    /// `RUNINI` set the run cases up (`CINI`).
    pub fn run_cases_set_up(&mut self) {
        self.from_file = false;
        self.spare.clear();
    }

    /// T3203: the session holds its texts as bytes from here on.
    pub fn as_bytes(&mut self) {
        self.name = crate::startup::a_character_per_byte(&self.name);
    }

    /// The configuration's name up to its first point, from which MODE
    /// makes its `.eig` file's.
    pub fn stem(&self) -> String {
        self.name.split('.').next().unwrap_or("").to_string()
    }

    /// The command with its argument `arg` (of a session of bytes: `latin1`);
    /// `answer` gives the next keystroke line, files are named from `dir` (AVL's current folder)
    /// `nrun` is the number of run cases there are,
    /// and AVL's text goes to `text`. `None`: no file by that name (AVL
    /// says so and keeps the configuration), or no name at all.
    // Ported from AVL 3.52 avl.f: AVL (the LOAD command)
    pub fn read<'a>(
        &mut self,
        (arg, latin1): (&str, bool),
        answer: impl FnOnce() -> Option<&'a str>,
        (dir, nrun): (&Path, usize),
        text: &mut Vec<u8>,
    ) -> Result<Option<Loaded>, Stop> {
        let arg = arg.trim_matches(' ');
        if arg.is_empty() {
            let shown = if self.name.is_empty() {
                " "
            } else {
                &self.name
            };
            text.extend(crate::check::file_text(
                &format!(" Enter input filename: {shown}\n"),
                latin1,
            ));
            let answer: String = answer().ok_or(Stop::Ended)?.chars().take(256).collect();
            let answer = answer.trim_matches(' ');
            if !answer.is_empty() {
                self.name = answer.to_string();
            } else if self.name.is_empty() {
                return Ok(None);
            }
        } else {
            self.name = arg.to_string();
        }
        let mut path = dir.join(&*typed_file_name(&self.name, latin1));
        if !path.is_file() {
            let first = self.name.clone();
            self.name.push_str(".avl");
            let name = &self.name;
            text.extend(crate::check::file_text(
                &format!("\n ** Open error on file: {first}\n    Trying alternative: {name}\n"),
                latin1,
            ));
            path = dir.join(&*typed_file_name(name, latin1));
            if !path.is_file() {
                text.extend(crate::check::file_text(
                    &format!(
                        "\n ** Open error on file: {name}\n ** File not processed. Current \
                         geometry may be corrupted.\n"
                    ),
                    latin1,
                ));
                return Ok(None);
            }
        }
        let name = &self.name;
        let shown = typed_file_name(name, latin1);
        let unlike = |why: String| Stop::Unlike(format!("{shown}: {why}"));
        let bytes = std::fs::read(&path).map_err(|e| unlike(e.to_string()))?;
        // AVL names the airfoil and body files from its current folder.
        let load = || volar_geom::input::load_avl_text(&bytes, dir, name);
        let (mut avl, load) = volar_io::text::with_latin1_widths(latin1, load)
            .map_err(|e| unlike(format!("AVL does not load the file: {e}")))?;
        if let Some(w) = load.more {
            return Err(unlike(format!("line {}: {}", w.line, w.message)));
        }
        // T3209: a name AVL cuts inside a character keeps its bytes.
        let latin1 = volar_io::avl::keep_cut_names(&mut avl, &bytes, dir)
            || volar_io::text::decode(&bytes).latin1;
        let mesh = Mesh::from_avl(&avl, dir, latin1)
            .map_err(|e| unlike(format!("can't build the vortex lattice: {e}")))?;
        text.extend(load.bytes);
        // T3219: with no run case left (a `CASE` file AVL could not read)
        // the caller sets up the default one, as RUNINI.
        text.extend_from_slice(if nrun == 0 {
            RUNINI
        } else {
            b"\n Existing run cases will be used.\n Issue CASE or CINI command if necessary.\n"
        });
        self.any = true;
        Ok(Some(Loaded {
            avl,
            mesh,
            path,
            latin1,
        }))
    }

    /// The run cases of a configuration with `old` controls for one with
    /// `new`: AVL's arrays have room for every control, so a control keeps
    /// what its number last had.
    pub fn follow_controls(&mut self, tables: &mut RunTables, old: usize, new: usize) {
        let cases = tables.icon.len();
        self.spare.resize(cases, (Vec::new(), Vec::new()));
        for ir in 0..cases {
            let (icon, conval) = (&mut tables.icon[ir], &mut tables.conval[ir]);
            let (spare_icon, spare_conval) = &mut self.spare[ir];
            let mut icons = icon.split_off(IVTOT + old.min(new));
            let mut values = conval.split_off(ICTOT + old.min(new));
            icons.append(spare_icon);
            values.append(spare_conval);
            for n in old.min(new) + 1..=new {
                let k = n - old.min(new) - 1;
                if k >= icons.len() {
                    icons.push(if self.from_file { 0 } else { ICTOT + n });
                    values.push(0.0);
                }
            }
            *spare_icon = icons.split_off(new - old.min(new));
            *spare_conval = values.split_off(new - old.min(new));
            icon.append(&mut icons);
            conval.append(&mut values);
        }
    }

    /// Why OPER and MODE can't go on after a `LOAD`: a run case has a
    /// variable without a constraint, or on that of a control the
    /// configuration does not have (AVL prints "Illegal constraint index"
    /// and trims to NaN, or uses what its arrays hold there).
    pub fn unusable_case(&self, tables: &RunTables, controls: usize) -> Option<String> {
        if !self.any {
            return None;
        }
        for (ir, icon) in tables.icon.iter().enumerate().take(tables.nrun) {
            for (iv, &ic) in icon.iter().enumerate() {
                if ic == 0 || ic > ICTOT + controls {
                    let variable = if iv < IVTOT {
                        format!("variable {}", iv + 1)
                    } else {
                        format!("control {}", iv + 1 - IVTOT)
                    };
                    return Some(format!(
                        "run case {} has no constraint of {} for {variable} (CASE or CINI after \
                         LOAD sets the run cases up)",
                        ir + 1,
                        typed_file_name(&self.name, true)
                    ));
                }
            }
        }
        None
    }
}
