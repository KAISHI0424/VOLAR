//! The `volar` command line: its arguments, subcommands and `--version`
//! text, shared by the program and the generator of its shell completions
//! and man pages (`volar-xtask`, T132).

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// The AVL version VOLAR ports (`VERSION` in AVL's `avl.f`), as a literal
/// for `concat!`.
macro_rules! avl_version {
    () => {
        "3.52"
    };
}

/// `--version` text (T156): VOLAR's version, the AVL version it ports and
/// the license, in the GNU style.
pub const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\nRust port of AVL ",
    avl_version!(),
    " (Mark Drela and Harold Youngren, MIT)",
    "\nLicense ",
    env!("CARGO_PKG_LICENSE"),
    ": GNU GPL version 3 or later <https://gnu.org/licenses/gpl.html>.",
    "\nThis is free software: you are free to change and redistribute it.",
    "\nThere is NO WARRANTY, to the extent permitted by law."
);

/// `--wave-drag`'s help on the polar commands (T1433: one text, so the
/// copies cannot drift).
const WAVE_DRAG_HELP: &str = "Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number, to its profile drag (with --polars); KAPPA is Korn's technology factor, 0.87 conventional, 0.95 supercritical (VOLAR's own); with --json, cdw is its share of CD";

/// `--karman-tsien`'s help on the commands with `--polars` (T1435).
const KARMAN_TSIEN_HELP: &str = "With --polars: the polar tables were measured at Mach 0; read them with the Karman-Tsien rule at the case's Mach number (each strip's cl taken back to Mach 0, cm corrected; VOLAR's own)";

/// `--kappa`'s help on the commands with `--karman-tsien` (T1434).
const KAPPA_HELP: &str = "With --karman-tsien: the technology factor of the critical Mach checks (the warnings and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own)";

/// `--karman-tsien`'s help on `volar stall`, which always has polars
/// (T2734).
const KARMAN_TSIEN_STALL_HELP: &str = "The polar tables were measured at Mach 0; take them to the case's Mach number with the Karman-Tsien rule (lift and moment at the same angle; VOLAR's own)";

/// `--kappa`'s help on `volar stall` (T2734).
const KAPPA_STALL_HELP: &str = "With --karman-tsien: the technology factor of the critical Mach check at the largest lift (the warnings and the JSON's strip lists; default 0.87, a conventional section; VOLAR's own)";

/// `--kappa`'s help on `volar solve`, `volar trim` and `volar grid`, which
/// also have `--critical-mach` (T1338, T2678, T2939).
const KAPPA_SOLVE_HELP: &str = "With --karman-tsien or --critical-mach: the technology factor of the critical Mach checks (the warnings, the table and the JSON's strip lists) without --wave-drag (default 0.87, a conventional section; VOLAR's own)";

/// `--wave-drag`'s longer help on `volar solve` and `volar trim`.
const EXTEND_POLARS_SOLVE_HELP: &str = "With --decamber: carry every section polar that ends past stall on to 90 degrees, as `volar stall --extend-polars` does, so that a strip past its table's last row has a margin too; the other listings read the tables as they are, a line on stderr says from which angles the polars are made up, and the block's last line how many strips see such an angle; with --json, extended_polars and each decambered's made_up";
const WAVE_DRAG_SOLVE_HELP: &str = "With --polars: add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn critical Mach number (its cl, thickness ratio and quarter-chord sweep), to its profile drag; KAPPA is Korn's technology factor, 0.87 for a conventional section and 0.95 for a supercritical one (VOLAR's own); with --json, cdw is its share of CD";

#[derive(Debug, Parser)]
#[command(
    name = "volar",
    // Usage lines say `volar`, not the file name (`volar.exe` on Windows).
    bin_name = "volar",
    version = env!("CARGO_PKG_VERSION"),
    long_version = LONG_VERSION,
    about = "VOLAR (VOrtex LAttice in Rust): a port of MIT's AVL (Drela and Youngren)",
    long_about = "VOLAR (VOrtex LAttice in Rust): a port of MIT's AVL 3.52 (Mark Drela and Harold Youngren), \
                  a vortex-lattice program for aerodynamics and flight dynamics.",
    propagate_version = true,
    subcommand_required = true,
    arg_required_else_help = true
)]
pub struct Cli {
    /// The subcommand to run.
    #[command(subcommand)]
    pub command: Command,
}

/// OPER's force options, for the commands that print or export a state's
/// forces (T2782), or what comes from them (T3189) or from a trim (T3190).
#[derive(Debug, Clone, Copy, Default, clap::Args)]
pub struct ForceArgs {
    /// Count the forces on the vortices' trailing legs along the surfaces
    /// too (AVL's option T in OPER's O menu, off there as here); a note on
    /// stderr says so, since AVL's listings have no line for it
    #[arg(long)]
    pub trailing_legs: bool,
    /// Leave out the strips' profile drag, the .avl file's CDCL polars
    /// (AVL's option V switched off); the run case's CDo stays
    // Every command's own `--polars` conflicts with it: two of them have none.
    #[arg(long)]
    pub no_profile_drag: bool,
    /// Let the bound legs see the bodies' velocity as well as the
    /// vortices' (AVL's option N); without bodies nothing changes
    #[arg(long)]
    pub body_velocity: bool,
}

impl ForceArgs {
    /// The options as the solver takes them.
    #[must_use]
    pub fn options(self) -> volar_aero::ForceOptions {
        volar_aero::ForceOptions {
            trailing_legs: self.trailing_legs,
            viscous: !self.no_profile_drag,
            near_field: if self.body_velocity {
                volar_aero::NearField::Total
            } else {
                volar_aero::NearField::Horseshoes
            },
        }
    }
}

/// The targets of `volar trim`, for the commands that trim a run case and
/// print something of it (T3199).
#[derive(Debug, Clone, Default, clap::Args)]
pub struct TrimArgs {
    /// Trim alpha to this lift coefficient (CL) instead of the run
    /// case's alpha constraint
    #[arg(long, value_name = "X", value_parser = finite, allow_negative_numbers = true)]
    pub cl: Option<f64>,
    /// Trim for level flight at this velocity (in the .mass file's
    /// units), as OPER's C1 menu does after V: the CL from the run
    /// case's mass, gravity and density, the rates zero (a run case
    /// of a .run file)
    #[arg(long, value_name = "V", value_parser = positive, conflicts_with = "cl")]
    pub velocity: Option<f64>,
    /// Trim for a pull-up from level flight with the lift at N times the
    /// weight (below 1 a push-over), wings level: the CL is N times that of
    /// level flight and the pitch rate (N - 1) g / V, at --velocity or the
    /// run case's speed (VOLAR's own; AVL's C2 menu turns at N g / V, a loop
    /// without the weight)
    #[arg(long = "load-factor", value_name = "N", value_parser = finite, allow_negative_numbers = true, conflicts_with = "cl")]
    pub load_factor: Option<f64>,
    /// Trim this control to zero pitching moment (Cm), as a .run line
    /// `NAME -> Cm pitchmom = 0` does; may be given once per control
    #[arg(long = "cm-zero", value_name = "CONTROL")]
    pub cm_zero: Vec<String>,
    /// Trim this control to zero rolling moment (Cl), as a .run line
    /// `NAME -> Cl roll mom = 0` does; may be given once per control
    #[arg(long = "roll-zero", value_name = "CONTROL")]
    pub roll_zero: Vec<String>,
    /// Trim this control to zero yawing moment (Cn), as a .run line
    /// `NAME -> Cn yaw mom = 0` does; may be given once per control
    #[arg(long = "yaw-zero", value_name = "CONTROL")]
    pub yaw_zero: Vec<String>,
    /// Put the center of gravity at this x (in the .avl file's lengths), as
    /// the run case's X_cg does, and trim there; the mass and the inertia
    /// stay
    #[arg(long = "cg", value_name = "X", value_parser = finite, allow_negative_numbers = true)]
    pub x_cg: Option<f64>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Load a configuration (.avl) as AVL does and report its problems
    Check {
        /// The .avl file, or - to read it from standard input (AFILE and
        /// BFILE files are then found from the current folder); a .toml
        /// sweep file gets the checks `volar sweep` makes before solving,
        /// and takes no other option but --json. Several files are checked
        /// in turn, each under a line with its name, and the exit code is
        /// the worst of theirs
        #[arg(required = true, value_name = "FILE")]
        files: Vec<PathBuf>,
        /// Print the result as one JSON object, or for several files an
        /// array of them (see docs/cli-json.md)
        #[arg(long)]
        json: bool,
        /// After the report, print AVL's variable/constraint table with the
        /// D1 ... Dn control variables, as OPER first shows it (with --json:
        /// a "controls" list)
        #[arg(long)]
        controls: bool,
        /// After the report, list each DESIGN line: its design variable,
        /// surface, section and weight (with --json: a "designs_used" list)
        #[arg(long)]
        designs: bool,
        /// After the report, list each section's airfoil: its NACA number or
        /// file, and its largest thickness and camber with their places
        /// along the chord (with --json: an "airfoils" list)
        #[arg(long)]
        airfoils: bool,
        /// After the report, print the file's counts against AVL 3.52's array
        /// limits (with --json: a "limits" list)
        #[arg(long)]
        limits: bool,
        /// Before the report, list the surfaces and bodies (and their
        /// YDUPLICATE images) as AVL's LOAD prints them ("Building surface:
        /// ..."); text output only
        #[arg(long)]
        names: bool,
        /// Then also solve every run case as `volar solve --case all` does
        /// (trimmed from a fresh session) and report a failed trim (exit
        /// code 1) or a solver warning as a diagnostic line, with a
        /// summary line (text output only)
        #[arg(long, conflicts_with = "json")]
        solve: bool,
        /// Also check a section-polar side file against the .avl file
        /// (its lines and polar CSVs, as volar solve --polars reads them):
        /// every line that is refused as a diagnostic line (exit code 1),
        /// else how many sections
        /// have a polar and each section's table; with --solve
        /// the run cases are solved with the polars (swept when the side
        /// file has the swept line, which the summary line then names);
        /// with --json, a polars
        /// object; for one .avl file
        /// [default: NAME.polars beside the .avl file, if any]
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        polars: Option<PathBuf>,
        /// Print the text AVL 3.52 prints while it loads the file, byte for
        /// byte, instead of the report, to compare with AVL's screen (exit
        /// code 2 for a file whose text VOLAR does not have in full); for
        /// one .avl file
        #[arg(
            long,
            conflicts_with_all = ["json", "controls", "designs", "airfoils", "limits", "names",
                                  "solve", "polars"]
        )]
        avl_text: bool,
    },
    /// Print the mass summary of a mass file (.mass), as AVL's MASS command does
    Mass {
        /// The .mass file, or - to read it from standard input
        file: PathBuf,
        /// The .avl file whose reference point (Xref Yref Zref) the summary
        /// prints [default: NAME.avl beside the mass file NAME.mass, if any]
        #[arg(long, value_parser = named_file())]
        avl: Option<PathBuf>,
        /// Print the summary as one JSON object (see docs/cli-json.md)
        #[arg(long)]
        json: bool,
        /// Also print the apparent mass and inertia of the air around the
        /// .avl file's configuration after the summary, as AVL's start-up
        /// does; with --json, `apparent`, with each surface's share
        #[arg(long)]
        apparent: bool,
        /// With --apparent: also print each surface's share of it in
        /// percent, and all of it over the airplane's own mass and inertia
        /// (VOLAR's own; an image counts with its surface)
        #[arg(long, requires = "apparent")]
        by_surface: bool,
    },
    /// Print a configuration (.avl) rewritten in VOLAR's layout (every value
    /// AVL reads is kept; comments and spacing are not)
    Fmt {
        /// The .avl file, or - to read it from standard input (AFILE and
        /// BFILE files are then found from the current folder)
        file: PathBuf,
        /// Print nothing but whether the file would change; exit code 1 if
        /// it would
        #[arg(long, conflicts_with = "write")]
        check: bool,
        /// Rewrite the file in place, first saving the original as
        /// FILE.bak (refused if that exists); an unchanged file is left
        /// alone
        #[arg(long)]
        write: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// List the run cases of a run-case file (.run) as AVL reads them, in
    /// the layout AVL saves them in (OPER, S)
    Runcases {
        /// The .run file, or - to read it from standard input (which needs
        /// --avl)
        file: PathBuf,
        /// The .avl file whose controls the run cases name [default:
        /// NAME.avl for the run-case file NAME.run]
        #[arg(long, value_parser = named_file())]
        avl: Option<PathBuf>,
        /// Print the run cases as one JSON object (see docs/cli-json.md)
        #[arg(long)]
        json: bool,
        /// Also note on stderr each run case that needs trim, with the
        /// constraints that drive its variables (JSON always lists them)
        #[arg(long, conflicts_with = "json")]
        needs_trim: bool,
        /// Print them as AVL's MSET 0 changes them: with the mass, inertias,
        /// center of gravity, density and gravity of the .mass file beside
        /// the .avl file in every case, as a new .run file to save
        #[arg(long)]
        mset: bool,
        /// The run cases to print, from 1, or all (the default), or a
        /// list of cases and ranges such as 1,3 or 2-4
        #[arg(long, value_name = "N|all", default_value = "all", value_parser = case_arg)]
        case: CaseArg,
    },
    /// Write the surfaces (with airfoil thickness) and bodies of a
    /// configuration (.avl) as one STL, OBJ or VTK file, a named solid each
    Stl {
        /// The .avl file
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The file to write [default: FILE with the format's extension]
        #[arg(short, long, value_name = "OUT", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// The file format: stl, obj (Wavefront OBJ, a group per solid) or
        /// vtk (VTK legacy PolyData for ParaView, a solid_id per cell)
        #[arg(long, value_enum, default_value_t = Format::Stl)]
        format: Format,
        /// Write ASCII STL (a `solid NAME` block per solid, numbers that
        /// read back exactly) instead of binary
        #[arg(long)]
        ascii: bool,
        /// Resample every wing section to N points along the chord, on
        /// each of the upper and lower surfaces (cosine spacing, dense at
        /// the edges) [default: each airfoil's own points]
        #[arg(long, value_name = "N", value_parser = at_least::<2>)]
        chord_points: Option<usize>,
        /// Close every blunt trailing edge whose gap is at most FRACTION of
        /// the chord (both edge points move to their midpoint), so the thin
        /// edge strip of sliver triangles goes away [default: keep every
        /// edge as the airfoil gives it]
        #[arg(long, value_name = "FRACTION", value_parser = fraction)]
        sharp_te: Option<f64>,
        /// Give sections that have no thickness (no airfoil in the .avl
        /// file, or only a camber line) the thickness of a NACA 4-digit
        /// section, FRACTION of the chord at its thickest, so flat tails
        /// and fins are written too [default: leave such surfaces out]
        #[arg(long, value_name = "FRACTION", value_parser = flat_thickness)]
        flat_thickness: Option<f64>,
        /// Leave out the surface or body NAME (as the .avl file names it,
        /// in any case) and its YDUPLICATE image; may be given again
        #[arg(long, value_name = "NAME")]
        skip: Vec<String>,
        /// Points around each body ring
        #[arg(long, value_name = "N", default_value_t = 24, value_parser = at_least::<3>)]
        body_points: usize,
        /// Multiply every coordinate by K, or give m to convert to metres
        /// with the Lunit of FILE's .mass file (FILE with the extension
        /// .mass; units m, cm, mm, ft, in)
        #[arg(long, value_name = "K|m", value_parser = scale)]
        scale: Option<Scale>,
        /// Also print each solid's triangle count, area, enclosed volume,
        /// bounding box, shortest and longest triangle edge, thinnest section
        /// and longest edge at a wing's nose (after any scaling) and each
        /// section's airfoil on stderr, and name the pairs of solids that
        /// overlap
        #[arg(long)]
        info: bool,
        /// With --info, print it all, the notes and the warnings too, as
        /// one JSON object on standard output instead
        #[arg(long, requires = "info")]
        json: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Compare two MRF files (AVL's machine-readable output) as VOLAR's tests
    /// do: equal text and layout, numbers within a tolerance
    DiffMrf {
        /// The MRF file to check
        #[arg(value_parser = named_file())]
        a: PathBuf,
        /// The reference MRF file (AVL's, for instance)
        #[arg(value_parser = named_file())]
        b: PathBuf,
        /// The largest difference allowed between two numbers, relative to
        /// the largest number on B's line (at least 1)
        #[arg(long, value_name = "X", default_value_t = 1e-6, value_parser = tolerance)]
        tol: f64,
    },
    /// Compare the results of two `volar solve --json` files, such as two
    /// versions of an airplane's: each number of both and its change; or two
    /// tables of `volar grid` or `volar sweep` at the same inputs: each
    /// output's largest change and its row
    Compare {
        /// The file whose changes are shown
        #[arg(value_parser = named_file())]
        first: PathBuf,
        /// The file it is compared with
        #[arg(value_parser = named_file())]
        second: PathBuf,
        /// Compare this run case only (without it, every case that both files
        /// have; two files of one case each are compared whatever its
        /// number); not for tables
        #[arg(long, value_name = "N", value_parser = at_least::<1>)]
        case: Option<usize>,
        /// Print each strip's coefficients too, strips matched by their place
        /// on the surface; not for tables
        #[arg(long)]
        strips: bool,
        /// Leave out every line whose two numbers are the same as printed
        #[arg(long, conflicts_with = "json")]
        changed: bool,
        /// Print the comparison as JSON, at full precision
        #[arg(long)]
        json: bool,
        /// Write two tables' differences to this CSV file too: the inputs,
        /// then for every output of both the first's number minus the second's
        /// in each row; an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace an existing --output file
        #[arg(long, requires = "output")]
        force: bool,
    },
    /// Run one run case of a configuration (.avl, with the .run file beside
    /// it) and print AVL's total forces (the FT listing)
    #[command(after_help = SOLVE_EXAMPLES, group(clap::ArgGroup::new("critical_checks").args(["karman_tsien", "critical_mach"]).multiple(true)), group(clap::ArgGroup::new("files").args(["output", "mrf"]).multiple(true)))]
    Solve {
        /// The .avl file
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case to run, from 1 (without a .run file, AVL's one
        /// default case), or all: every run case in order, skipping (and
        /// naming) those whose trim fails; or a list of cases and ranges
        /// such as 1,3 or 2-4, run in that order
        #[arg(long, value_name = "N|all", default_value = "1", value_parser = case_arg)]
        case: CaseArg,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Set alpha directly to this angle (degrees), as a .run file's
        /// `alpha -> alpha = DEG` line does
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        alpha: Option<f64>,
        /// Set beta directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Use this Mach number instead of the run case's
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set a control's deflection directly (degrees); may be given
        /// once per control
        #[arg(long = "control", value_name = "NAME=DEG", value_parser = control_arg)]
        controls: Vec<(String, f64)>,
        #[command(flatten)]
        forces: ForceArgs,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// ADES/DESIGN lines scale) for the solve; may be given once per
        /// design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// Take each strip's profile drag and section moment from section
        /// polar tables instead of the .avl file's CDCL (VOLAR's own): FILE
        /// has one `surface, section, polar.csv` line per section with a
        /// polar, the CSV paths relative to FILE; the strips' Reynolds
        /// numbers come from the run case's velocity and its density's ISA
        /// altitude. Strips read past a table's edge are named on stderr.
        /// Run cases that need trim are trimmed with the polars
        #[arg(long, value_name = "FILE", conflicts_with = "no_profile_drag", value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_SOLVE_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "critical_checks", conflicts_with = "wave_drag", help = KAPPA_SOLVE_HELP)]
        kappa: Option<f64>,
        /// Also print each strip's critical Mach number from Korn's
        /// equation (its cl, thickness ratio and quarter-chord sweep, a
        /// conventional section or --kappa's or --wave-drag's factor;
        /// VOLAR's own), marking the strips past it and those within 0.05
        /// below it; with --json, each strip gains "t_c", "sweep" and "mcr"
        #[arg(long = "critical-mach")]
        critical_mach: bool,
        /// Also print which strips stall (VOLAR's own): each strip's lift by
        /// decambering onto its section polar, its effective angle, its
        /// section's stall angle and the margin left; the other listings
        /// stay the lattice's (see docs/decambering.md); with --json, each
        /// case's `decambered`
        #[arg(long, requires = "polars", conflicts_with_all = ["trailing_legs", "body_velocity"])]
        decamber: bool,
        #[arg(long = "extend-polars", requires = "decamber", help = EXTEND_POLARS_SOLVE_HELP)]
        extend_polars: bool,
        /// Also print how far CL and CDind are from their values on an
        /// endlessly fine mesh, estimated (Richardson) by solving each
        /// case's state once more with twice the vortices along the chord
        /// and the span (VOLAR's own; a setup of four times the vortices);
        /// with --json, each case's `convergence`; with --polars, that mesh's
        /// strips take the polars too
        #[arg(long, conflicts_with_all = ["trailing_legs", "no_profile_drag", "body_velocity"])]
        convergence: bool,
        /// Also print each case's totals with its controls (and design
        /// variables) turned by their whole angles, beside AVL's, which
        /// takes each deflection as a straight-line change (VOLAR's own; the
        /// state is held, so a trimmed case shows what is left of its
        /// moments, and `volar trim --whole-angles` trims it again; see
        /// docs/trim.md); with --json, each case's `whole_angles`; with
        /// --polars, both take the polars, and with --decamber the strips
        /// that stall come for both too
        #[arg(long = "whole-angles")]
        whole_angles: bool,
        /// Also print the forces of each surface (AVL's FN listing)
        #[arg(long)]
        surfaces: bool,
        /// Also print the forces of each strip (AVL's FS listing)
        #[arg(long)]
        strips: bool,
        /// Also print the vortex strengths and loads of each element (AVL's
        /// FE listing); with --json, each strip gains its vortices' Delta Cp
        /// as "dcp" and their places along the chord as "x_c", and with
        /// --elements=gamma,force also their circulations over the flight
        /// speed as "gamma" and their forces [x, y, z] per unit dynamic
        /// pressure in geometry axes as "force". --elements=normalwash
        /// prints instead what the flow at each surface behind another one
        /// comes from (each other surface, the bodies, the flight speed, the
        /// controls), as angles: a tail's downwash; with --json, that flow
        /// through each control point. With --json,
        /// --elements=pressure gives each strip the pressure coefficients of
        /// volar pressures on the lower and the upper side of its panels
        #[arg(
            long,
            value_name = "VALUES",
            num_args = 0..=1,
            require_equals = true,
            default_missing_value = "dcp",
            value_parser = crate::solve_json::Elements::parse
        )]
        elements: Option<crate::solve_json::Elements>,
        /// Also print the forces of each body (AVL's FB listing)
        #[arg(long)]
        bodies: bool,
        /// Print the state, total forces, and each surface's and strip's
        /// forces as one JSON object instead (see docs/cli-json.md)
        #[arg(long, conflicts_with_all = ["surfaces", "strips", "bodies"])]
        json: bool,
        /// Also write AVL's machine-readable files of each solved case
        /// (ft-N.txt, st-N.txt, sb-N.txt, sm-N.txt, fn-N.txt and
        /// fs-N.txt for run case N) into this folder, made if missing
        #[arg(long, value_name = "DIR", conflicts_with = "json", value_parser = file_to_write())]
        mrf: Option<PathBuf>,
        /// Before the totals of a run case that needs trim, print AVL's
        /// listing of its Newton steps (iteration, the change of each
        /// variable)
        #[arg(long, conflicts_with = "json")]
        trace: bool,
        /// Print on stderr how long each stage of each run case took: the
        /// setup (AIC, LU, unit solutions, velocity matrices) and the
        /// solve at the state (GAMSUM, VELSUM, forces), or EXEC's whole
        /// trim, then the listings and the case's total; a run case at the
        /// last one's Mach number and reference point takes its setup, and
        /// its line says so
        #[arg(long, conflicts_with = "json")]
        timing: bool,
        /// Print this listing of each solved case instead of the default
        /// ones, as AVL's command of that name writes it (ST, SM and SB
        /// start with the totals); may be given more than once, printed in
        /// the order given
        #[arg(
            long,
            value_name = "CMD",
            value_parser = listing_arg(),
            conflicts_with_all = ["surfaces", "strips", "elements", "bodies", "json", "trace"]
        )]
        listing: Vec<volar_aero::Listing>,
        /// Write the listing (or JSON) to this file instead of stdout;
        /// an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace existing --output and --mrf files
        #[arg(long, requires = "files")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Run one run case of a configuration and print AVL's total forces and
    /// stability-axis derivatives (the ST listing), or the geometry-axis
    /// derivatives (SB) with --body
    #[command(after_help = DERIVS_EXAMPLES, group(clap::ArgGroup::new("files").args(["output", "mrf"]).multiple(true)))]
    Derivs {
        /// The .avl file
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case to run, from 1 (without a .run file, AVL's one
        /// default case), or all: every run case in order, skipping (and
        /// naming) those whose trim fails; or a list of cases and ranges
        /// such as 1,3 or 2-4, run in that order
        #[arg(long, value_name = "N|all", default_value = "1", value_parser = case_arg)]
        case: CaseArg,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Set alpha directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["cl", "velocity", "load_factor"])]
        alpha: Option<f64>,
        /// Set beta directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Use this Mach number instead of the run case's
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set the roll rate p'b/2V (stability axes) directly, as a .run
        /// file's `pb/2V -> pb/2V = P` line does (a run case of a .run file)
        #[arg(long, value_name = "P", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["velocity", "load_factor"])]
        roll_rate: Option<f64>,
        /// Set the pitch rate qc/2V directly, as a .run file's `qc/2V ->
        /// qc/2V = Q` line does (a run case of a .run file)
        #[arg(long, value_name = "Q", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["velocity", "load_factor"])]
        pitch_rate: Option<f64>,
        /// Set the yaw rate r'b/2V (stability axes) directly, as a .run
        /// file's `rb/2V -> rb/2V = R` line does (a run case of a .run file)
        #[arg(long, value_name = "R", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["velocity", "load_factor"])]
        yaw_rate: Option<f64>,
        /// Set a control's deflection directly (degrees); may be given
        /// once per control
        #[arg(long = "control", value_name = "NAME=DEG", value_parser = control_arg)]
        controls: Vec<(String, f64)>,
        /// Run at the state that `volar trim --json` wrote to this file for
        /// the --case (one case): its alpha, beta, nonzero rates p'b/2V,
        /// qc/2V, r'b/2V and every control deflection, as the options of
        /// those names set them; - reads it from standard input
        #[arg(
            long = "state-from",
            value_name = "FILE",
            conflicts_with_all = ["alpha", "beta", "roll_rate", "pitch_rate", "yaw_rate", "controls", "cl", "velocity", "load_factor", "cm_zero", "roll_zero", "yaw_zero"]
        )]
        state_from: Option<PathBuf>,
        /// Put the center of gravity where the trim has this static margin, in
        /// percent of Cref ahead of its neutral point (negative: behind it);
        /// each run case gets its own place
        #[arg(long = "static-margin", value_name = "PERCENT", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["x_cg", "state_from"])]
        static_margin: Option<f64>,
        #[command(flatten)]
        targets: TrimArgs,
        #[command(flatten)]
        forces: ForceArgs,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// ADES/DESIGN lines scale) for the solve; may be given once per
        /// design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// Print the geometry-axis derivatives (AVL's SB listing) instead
        /// of the stability-axis ones (ST)
        #[arg(long)]
        body: bool,
        /// Print the stability-axis forces with body-axis moments (AVL's SM
        /// listing) instead of the stability-axis derivatives (ST)
        #[arg(long, conflicts_with = "body")]
        mixed: bool,
        /// Also print what each surface (with its mirror image) and each body
        /// adds to every derivative, a table per coefficient, and how far it
        /// moves the neutral point (VOLAR's own; with --json, each case's
        /// by_surface list)
        #[arg(long = "by-surface", conflicts_with = "body")]
        by_surface: bool,
        /// Also print how many degrees each control turns for one g more in a
        /// pull-up, and the maneuver point, the place of the center of gravity
        /// where it needs no turn, from this state's derivatives and the run
        /// case's mass and speed, or at the speed V, with a trim for another
        /// speed that --state-from reads (VOLAR's own; with --json, each case's
        /// per_g object)
        #[arg(long = "per-g", value_name = "V", num_args = 0..=1, require_equals = true, value_parser = positive, conflicts_with = "body")]
        per_g: Option<Option<f64>>,
        /// Where the vortex cores of a surface's wake reach another surface
        /// (the note of volar check), also solve each case without cores, as
        /// with a `CORE` line of 0 0, and print its neutral point and static
        /// margin beside the listing's: how far a finer mesh can still move
        /// them (VOLAR's own; with --json, each case's wake_cores object)
        #[arg(long = "wake-cores", conflicts_with = "body")]
        wake_cores: bool,
        /// With both symmetry planes on (iYsym and iZsym), also print the
        /// slopes of CDff and e with each control and design variable as
        /// CDff and e really change: AVL's listing has them wrong there (the
        /// note of volar check). Refused for a file with one plane or none,
        /// whose listed slopes are right (VOLAR's own; with --json, each
        /// case's trefftz_slopes object)
        #[arg(long = "trefftz-slopes", conflicts_with = "body")]
        trefftz_slopes: bool,
        /// Also print VOLAR's alpha-dot and beta-dot derivatives (CL, CY,
        /// CD, Cl', Cm, Cn' per alpha-dot Cref/2V and per beta-dot Bref/2V,
        /// from the lagged wake; not in AVL) after the ST listing, as
        /// OPER's ST prints them with the O menu's AD switch on (with
        /// --json, each case's alpha_dot object)
        #[arg(long = "alpha-dot", conflicts_with_all = ["body", "mixed"])]
        alpha_dot: bool,
        /// How --alpha-dot measures the wake lag: x (Etkin's tail lag, the
        /// default) or along the freestream at the case's alpha and beta
        #[arg(long, value_name = "AXIS", value_enum, default_value_t = LagAxis::X, requires = "alpha_dot")]
        lag: LagAxis,
        /// With --alpha-dot: lag these surfaces behind those, by name
        /// (UPSTREAM:DOWNSTREAM, comma-separated, each name's YDUPLICATE
        /// image included), whatever their COMPONENTs, instead of every
        /// surface behind those of other components (lags in x; VOLAR's own)
        #[arg(
            long = "lag-pairs",
            value_name = "UP:DOWN,...",
            value_delimiter = ',',
            value_parser = lag_pair,
            requires = "alpha_dot",
            conflicts_with = "lag"
        )]
        lag_pairs: Vec<(String, String)>,
        /// Also write AVL's machine-readable file of the listing printed
        /// (ST, SB or SM) into this file (with --case all, every case's in
        /// order)
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        mrf: Option<PathBuf>,
        /// Solve (and trim) with each strip's profile drag and section
        /// moment from section polar tables instead of the .avl file's
        /// CDCL (VOLAR's own), as volar solve --polars reads them
        #[arg(long, value_name = "FILE", conflicts_with = "no_profile_drag", value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", conflicts_with = "wave_drag", help = KAPPA_HELP)]
        kappa: Option<f64>,
        /// Print the derivatives of each case as one JSON object instead
        /// (see docs/cli-json.md)
        #[arg(long, conflicts_with = "mrf")]
        json: bool,
        /// Write the listing (or JSON) to this file instead of stdout;
        /// an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace existing --output and --mrf files
        #[arg(long, requires = "files")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Run one run case of a configuration and print AVL's control hinge
    /// moment table (the HM listing)
    #[command(after_help = HINGE_EXAMPLES, group(clap::ArgGroup::new("files").args(["output", "mrf"]).multiple(true)))]
    Hinge {
        /// The .avl file
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case to run, from 1 (without a .run file, AVL's one
        /// default case), or all: every run case in order, skipping (and
        /// naming) those whose trim fails; or a list of cases and ranges
        /// such as 1,3 or 2-4, run in that order
        #[arg(long, value_name = "N|all", default_value = "1", value_parser = case_arg)]
        case: CaseArg,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Set alpha directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["cl", "velocity", "load_factor"])]
        alpha: Option<f64>,
        /// Set beta directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Use this Mach number instead of the run case's
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set a control's deflection directly (degrees); may be given
        /// once per control
        #[arg(long = "control", value_name = "NAME=DEG", value_parser = control_arg)]
        controls: Vec<(String, f64)>,
        #[command(flatten)]
        targets: TrimArgs,
        #[command(flatten)]
        forces: ForceArgs,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// ADES/DESIGN lines scale) for the solve; may be given once per
        /// design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// Also write AVL's machine-readable HM file into this file (with
        /// --case all, every case's in order)
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        mrf: Option<PathBuf>,
        /// Solve (and trim) with each strip's profile drag and section
        /// moment from section polar tables instead of the .avl file's
        /// CDCL (VOLAR's own), as volar solve --polars reads them
        #[arg(long, value_name = "FILE", conflicts_with = "no_profile_drag", value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", conflicts_with = "wave_drag", help = KAPPA_HELP)]
        kappa: Option<f64>,
        /// Print the hinge moments of each case as one JSON object
        /// instead (see docs/cli-json.md)
        #[arg(long, conflicts_with = "mrf")]
        json: bool,
        /// Write the listing (or JSON) to this file instead of stdout;
        /// an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace existing --output and --mrf files
        #[arg(long, requires = "files")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Trim every run case of a configuration as AVL's session does before
    /// its MODE menu, and print the eigenvalues of each case's dynamics as
    /// AVL's eigenvalue file (eig.txt) holds them
    #[command(group(clap::ArgGroup::new("written").multiple(true).args(["output", "eig", "locus", "system", "animate"])))]
    #[command(group(clap::ArgGroup::new("listed").multiple(true).args(["json", "table"])))]
    Modes {
        /// The .avl file (with the .run file, and the .mass file for the
        /// length unit, beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case to print, from 1, or all (the default), or a list
        /// of cases and ranges such as 1,3 or 2-4; every case is still
        /// trimmed in order, as the session does
        #[arg(long, value_name = "N|all", default_value = "all", value_parser = case_arg)]
        case: CaseArg,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Print each case's eigenvalues and state as one JSON object
        /// instead (see docs/cli-json.md)
        #[arg(long)]
        json: bool,
        /// Also write AVL's eigenvalue file (what the MODE menu's W
        /// command writes; the text output) into this file; with swept
        /// --polars its blank second line names them, which AVL still reads
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        eig: Option<PathBuf>,
        /// Also write the root-locus points the MODE menu's plot draws
        /// after N into this file, as CSV (case, sigma, omega): each case's
        /// eigenvalues with omega >= -1e-4, in the listing's order (a VOLAR
        /// addition, for plotting elsewhere); with --approximate or
        /// --rate-terms a fourth column, system, names whose roots they are
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        locus: Option<PathBuf>,
        /// Also write each case's state-space matrices A and B into this
        /// file, as the MODE menu's S command prints them (its SC command
        /// with --approximate), after a "Run case N..." line when there are
        /// several cases; with --json each case holds them at full
        /// precision too (matrices)
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        system: Option<PathBuf>,
        /// Print each case's modes as a table instead: name, eigenvalue,
        /// natural frequency, damping ratio, period and time to half or
        /// double amplitude (a VOLAR addition); with --polars a footer names
        /// the side file and the strips clamped at the trimmed state, and
        /// with --karman-tsien also counts those past Korn's critical Mach
        #[arg(long, conflicts_with = "json")]
        table: bool,
        /// With --table or --json: each mode's eigenvalue condition number
        /// (how far the eigenvalue can move per unit change of the system
        /// matrix; a VOLAR addition), as a table column or a JSON field
        #[arg(long, requires = "listed")]
        conditions: bool,
        /// With --table or --json: each named mode's MIL-F-8785C level for a
        /// flight-phase category and aircraft class (CAT,CLASS such as A,IIL:
        /// CAT A, B or C; CLASS I, IIL, IIC, III or IV), and the short
        /// period's control anticipation parameter, n/alpha and pair level (a
        /// VOLAR addition)
        #[arg(long, value_name = "CAT,CLASS", value_parser = levels, requires = "listed")]
        levels: Option<Levels>,
        /// With --json: each mode's eigenvalue change per unit of the mass,
        /// the principal inertias and the products of inertia (a VOLAR
        /// addition, volar_dyn::eigen::mass_sensitivities), in the mass
        /// file's units
        #[arg(long, requires = "json", conflicts_with = "table")]
        mass_sensitivities: bool,
        /// With --table or --json: how far aft each case's CG can move, its
        /// trim held by a couple, before the number of its unstable modes
        /// changes, and which mode turns there, looked for up to one Cref (a
        /// VOLAR addition)
        #[arg(long = "cg-margin", requires = "listed", conflicts_with_all = ["approximate", "rate_terms"])]
        cg_margin: bool,
        /// With --table or --json: how far each of the 36 force and moment
        /// derivatives of a case can be scaled before a mode crosses neutral
        /// stability, and which mode, the first crossing on the way from one scale to the
        /// other in 40 steps (1,3 as the derivatives grow, 1,0 as they
        /// shrink), and the same for the mass, Ixx, Iyy and Izz (a VOLAR
        /// addition)
        #[arg(long, value_name = "FROM,TO", value_parser = scale_range, allow_hyphen_values = true, requires = "listed", conflicts_with_all = ["approximate", "rate_terms"])]
        margins: Option<(f64, f64)>,
        /// With --table or --json: each mode's shape, the amplitude and
        /// phase of every state over the pitch angle's (short period,
        /// phugoid) or the bank angle's (Dutch roll, roll, spiral), with the
        /// velocities over the speed, the rates over the mode's frequency
        /// and the positions over the speed by that frequency (a VOLAR
        /// addition)
        #[arg(long, requires = "listed")]
        shapes: bool,
        /// With --table or --json: each mode beside its textbook closed form
        /// (Etkin and Reid, Dynamics of Flight, sections 6.3 and 6.4), made
        /// of a few terms of the case's system, and how far off that is; the
        /// phugoid also beside a form that counts the lag of the angle of
        /// attack and the pitch rate, the Dutch roll beside one that counts
        /// the airplane's roll (a VOLAR addition)
        #[arg(long = "closed-forms", requires = "listed")]
        closed_forms: bool,
        /// Take the air's apparent inertia about each case's CG, as its own
        /// inertia is, instead of about the .avl file's origin as AVL does
        /// (a VOLAR addition; on the b737 sample it moves the short period
        /// by 6 percent)
        #[arg(long = "apparent-about-cg", conflicts_with_all = ["approximate", "cg_margin"])]
        apparent_about_cg: bool,
        /// The order of each case's eigenvalues (in the text, --table and
        /// --json): real (by real part, then imaginary part from the top;
        /// the default) or eispack (EISPACK RG's order, as AVL's MODE
        /// menu lists them after N)
        #[arg(long, value_name = "ORDER", value_enum, default_value_t = ModeOrder::Real)]
        order: ModeOrder,
        /// Take each case's dynamics by Etkin's approximate expressions
        /// (decoupled longitudinal and lateral equations, principal
        /// inertias, no apparent mass), as the MODE menu's C command
        /// builds them, instead of the full system of its N command
        #[arg(long)]
        approximate: bool,
        /// Add VOLAR's alpha-dot and beta-dot terms (from the lagged wake;
        /// not in AVL) to each case's system, as the MODE menu's N and C
        /// build it with the O menu's RT switch on; --table then also lists
        /// each mode's damping without and with them
        #[arg(long = "rate-terms")]
        rate_terms: bool,
        /// How --rate-terms measures the wake lag: x (Etkin's tail lag, the
        /// default) or along the freestream at each case's alpha and beta
        #[arg(long, value_name = "AXIS", value_enum, default_value_t = LagAxis::X, requires = "rate_terms")]
        lag: LagAxis,
        /// With --rate-terms: lag these surfaces behind those, by name
        /// (UPSTREAM:DOWNSTREAM, comma-separated, as for volar derivs),
        /// whatever their COMPONENTs (lags in x; VOLAR's own)
        #[arg(
            long = "lag-pairs",
            value_name = "UP:DOWN,...",
            value_delimiter = ',',
            value_parser = lag_pair,
            requires = "rate_terms",
            conflicts_with = "lag"
        )]
        lag_pairs: Vec<(String, String)>,
        /// Trim each run case with section polar tables (as volar trim
        /// --polars reads them and trims, from a fresh session) before its
        /// system is built, so the polars' drag and moments shape the modes
        #[arg(long, value_name = "FILE", conflicts_with_all = ["no_profile_drag", "approximate", "rate_terms"], value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", conflicts_with = "wave_drag", help = KAPPA_HELP)]
        kappa: Option<f64>,
        /// Trim alpha of each case to this lift coefficient (CL) instead of
        /// its alpha constraint, as volar trim --cl does, before its system
        /// is built
        #[arg(long, value_name = "X", value_parser = finite, allow_negative_numbers = true)]
        cl: Option<f64>,
        /// Trim each case for level flight at this velocity (in the .mass
        /// file's units), as volar trim --velocity does (OPER's C1, then V)
        #[arg(long, value_name = "V", value_parser = positive, conflicts_with = "cl")]
        velocity: Option<f64>,
        /// Trim this control of each case to zero pitching moment (Cm), as
        /// volar trim --cm-zero does; may be repeated
        #[arg(long = "cm-zero", value_name = "CONTROL")]
        cm_zero: Vec<String>,
        /// Trim this control of each case to zero rolling moment, as volar
        /// trim --roll-zero does; may be repeated
        #[arg(long = "roll-zero", value_name = "CONTROL")]
        roll_zero: Vec<String>,
        /// Trim this control of each case to zero yawing moment, as volar
        /// trim --yaw-zero does; may be repeated
        #[arg(long = "yaw-zero", value_name = "CONTROL")]
        yaw_zero: Vec<String>,
        /// Put each case's center of gravity at this x, as volar trim --cg
        /// does (the run case's X_cg); the mass and the inertia stay
        #[arg(long = "cg", value_name = "X", value_parser = finite, allow_negative_numbers = true)]
        x_cg: Option<f64>,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale), as OPER's DE command does before MODE; may
        /// be given once per design variable (they are zero otherwise, as
        /// in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        #[command(flatten)]
        forces: ForceArgs,
        /// Trim each run case from a session of its own (a VOLAR addition).
        /// Without it the cases share one session, as in AVL, where the
        /// bodies' part of the rate derivatives stays about the first case's
        /// centre of gravity when a later case moves it. --polars always
        /// trims so
        #[arg(long, conflicts_with = "polars")]
        fresh: bool,
        /// Instead, write each mode's animation frames of the one run case
        /// asked for (time, position and angles, as CSV for a viewer) into
        /// DIR as NAME_mode1.csv, NAME_mode2.csv, ..., the case trimmed
        /// from a fresh session as MODE's N does, and list the files with
        /// each mode's name (a VOLAR addition)
        #[arg(long, value_name = "DIR", conflicts_with_all = ["json", "table", "eig", "locus", "system", "approximate", "rate_terms", "polars", "cl", "velocity", "cm_zero", "roll_zero", "yaw_zero", "x_cg", "apparent_about_cg", "fresh"], value_parser = file_to_write())]
        animate: Option<PathBuf>,
        /// With --animate: the time between two frames, seconds (the MODE
        /// menu's T value DTMOVIE)
        #[arg(
            long,
            value_name = "SECONDS",
            default_value_t = 0.05,
            requires = "animate",
            allow_negative_numbers = true
        )]
        dt_frame: f64,
        /// With --animate: the length of the animation, seconds (the MODE
        /// menu's T value TMOVIE)
        #[arg(
            long,
            value_name = "SECONDS",
            default_value_t = 10.0,
            requires = "animate",
            allow_negative_numbers = true
        )]
        movie_time: f64,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
        /// Write the output (text or JSON) into this file instead of
        /// standard output; an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace an existing --output, --eig, --locus or --system file, or
        /// --animate's files (AVL's W and S commands ask before they
        /// overwrite one)
        #[arg(long, requires = "written")]
        force: bool,
    },
    /// Trim one run case of a configuration with AVL's Newton loop (EXEC,
    /// as OPER's X command does, also for a case that needs no trim) and
    /// print its iteration listing and the total forces (FT)
    #[command(after_help = TRIM_EXAMPLES, group(clap::ArgGroup::new("critical_checks").args(["karman_tsien", "critical_mach"]).multiple(true)), group(clap::ArgGroup::new("files").args(["output", "mrf"]).multiple(true)))]
    Trim {
        /// The .avl file
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case to trim, from 1 (without a .run file, AVL's one
        /// default case), or all: every run case in order, skipping (and
        /// naming) those whose trim fails; or a list of cases and ranges
        /// such as 1,3 or 2-4, run in that order
        #[arg(long, value_name = "N|all", default_value = "1", value_parser = case_arg)]
        case: CaseArg,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Set alpha directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["cl", "velocity", "load_factor"])]
        alpha: Option<f64>,
        /// Set beta directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Use this Mach number instead of the run case's
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set a control's deflection directly (degrees); may be given
        /// once per control
        #[arg(long = "control", value_name = "NAME=DEG", value_parser = control_arg)]
        controls: Vec<(String, f64)>,
        #[command(flatten)]
        forces: ForceArgs,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// ADES/DESIGN lines scale) for the solve; may be given once per
        /// design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// The most Newton iterations EXEC may take before it gives up
        /// (AVL's 20 by default)
        #[arg(long, value_name = "N", value_parser = at_least::<1>)]
        max_iterations: Option<usize>,
        /// Trim with each strip's profile drag and section moment from
        /// section polar tables instead of the .avl file's CDCL (VOLAR's
        /// own), as volar solve --polars reads them
        #[arg(long, value_name = "FILE", conflicts_with = "no_profile_drag", value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_SOLVE_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "critical_checks", conflicts_with = "wave_drag", help = KAPPA_SOLVE_HELP)]
        kappa: Option<f64>,
        /// Also print each strip's critical Mach number at the trimmed
        /// state, as `volar solve --critical-mach` does (VOLAR's own);
        /// with --json, each strip gains "t_c", "sweep" and "mcr"
        #[arg(long = "critical-mach")]
        critical_mach: bool,
        /// Also print which strips stall at each trimmed state, as `volar
        /// solve --decamber` does (VOLAR's own; see docs/decambering.md):
        /// the trim itself stays the lattice's; with --json, each case's
        /// `decambered`
        #[arg(long, requires = "polars", conflicts_with_all = ["trailing_legs", "body_velocity"])]
        decamber: bool,
        #[arg(long = "extend-polars", requires = "decamber", help = EXTEND_POLARS_SOLVE_HELP)]
        extend_polars: bool,
        /// Put the center of gravity where the trim has this static margin, in
        /// percent of Cref ahead of its neutral point (negative: behind it);
        /// each run case gets its own place
        #[arg(long = "static-margin", value_name = "PERCENT", value_parser = finite, allow_negative_numbers = true, conflicts_with = "x_cg")]
        static_margin: Option<f64>,
        #[command(flatten)]
        targets: TrimArgs,
        /// Also print how far each trimmed case's CL and CDind are from
        /// their values on an endlessly fine mesh, as `volar solve
        /// --convergence` does (VOLAR's own): the mesh with twice the
        /// vortices is solved at the trimmed state (the same angles, rates
        /// and deflections), not trimmed again; with --json, each case's
        /// `convergence`; with --polars, that mesh's strips take the polars too
        #[arg(long, conflicts_with_all = ["trailing_legs", "no_profile_drag", "body_velocity"])]
        convergence: bool,
        /// Also print how far each case's trimmed alpha, beta, rates and
        /// deflections are from those on an endlessly fine mesh, estimated
        /// (Richardson) by trimming the case to the same targets on the mesh
        /// with twice the vortices along the chord and the span (VOLAR's own);
        /// with --json, each case's `trim_convergence`; with --polars, that
        /// mesh is trimmed with the polars too
        #[arg(long)]
        trim_convergence: bool,
        /// Also trim each case again with its controls (and design
        /// variables) turned by their whole angles, where AVL takes each
        /// deflection as a straight-line change (VOLAR's own; see
        /// docs/trim.md), and print the angles, deflections and totals
        /// beside AVL's; with --json, each case's `whole_angle_trim`; with
        /// --polars, both trims take the polars, and with --decamber the
        /// strips that stall come for both too
        #[arg(long = "whole-angles")]
        whole_angles: bool,
        /// Also print the vortex strengths and loads of each element (AVL's
        /// FE listing) after each trimmed case; with --json, each strip
        /// gains its vortices' Delta Cp as "dcp" and their places along the
        /// chord as "x_c", and with --elements=gamma,force also their
        /// circulations over the flight speed as "gamma" and their forces
        /// [x, y, z] per unit dynamic pressure in geometry axes as "force".
        /// --elements=normalwash prints instead what the flow at each surface
        /// behind another one comes from (each other surface, the bodies, the
        /// flight speed, the controls), as angles: a tail's downwash; with
        /// --json, that flow through each control point. With --json,
        /// --elements=pressure gives each strip the pressure coefficients of
        /// volar pressures on the lower and the upper side of its panels
        #[arg(
            long,
            value_name = "VALUES",
            num_args = 0..=1,
            require_equals = true,
            default_missing_value = "dcp",
            value_parser = crate::solve_json::Elements::parse
        )]
        elements: Option<crate::solve_json::Elements>,
        /// Also write AVL's machine-readable files of each trimmed case
        /// (ft-N.txt, st-N.txt, sb-N.txt, sm-N.txt, fn-N.txt and
        /// fs-N.txt for run case N) into this folder, made if missing, as
        /// `volar solve --mrf` does
        #[arg(long, value_name = "DIR", value_parser = file_to_write())]
        mrf: Option<PathBuf>,
        /// Print each trimmed case (its state, Newton steps, totals and
        /// forces) as one JSON object instead, as `volar solve --json`
        /// does (see docs/cli-json.md)
        #[arg(long, conflicts_with = "mrf")]
        json: bool,
        /// Write the listing (or JSON) to this file instead of stdout;
        /// an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace existing --output and --mrf files
        #[arg(long, requires = "files")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Run one run case of a configuration and print AVL's shear force and
    /// bending moment along the span of each surface (the VM listing)
    #[command(after_help = SHEAR_EXAMPLES, group(clap::ArgGroup::new("files").args(["output", "mrf"]).multiple(true)))]
    Shear {
        /// The .avl file
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case to run, from 1 (without a .run file, AVL's one
        /// default case), or all: every run case in order, skipping (and
        /// naming) those whose trim fails; or a list of cases and ranges
        /// such as 1,3 or 2-4, run in that order
        #[arg(long, value_name = "N|all", default_value = "1", value_parser = case_arg)]
        case: CaseArg,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Set alpha directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["cl", "velocity", "load_factor"])]
        alpha: Option<f64>,
        /// Set beta directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Use this Mach number instead of the run case's
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set a control's deflection directly (degrees); may be given
        /// once per control
        #[arg(long = "control", value_name = "NAME=DEG", value_parser = control_arg)]
        controls: Vec<(String, f64)>,
        #[command(flatten)]
        targets: TrimArgs,
        #[command(flatten)]
        forces: ForceArgs,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// ADES/DESIGN lines scale) for the solve; may be given once per
        /// design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// Also write AVL's machine-readable VM file into this file (with
        /// --case all, every case's in order)
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        mrf: Option<PathBuf>,
        /// Solve (and trim) with each strip's profile drag and section
        /// moment from section polar tables instead of the .avl file's
        /// CDCL (VOLAR's own), as volar solve --polars reads them
        #[arg(long, value_name = "FILE", conflicts_with = "no_profile_drag", value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", conflicts_with = "wave_drag", help = KAPPA_HELP)]
        kappa: Option<f64>,
        /// Add each station's torsional moment about the strips' elastic
        /// axis to the text or the JSON (VOLAR's own): of what the surface
        /// carries outboard, positive nose up on a wing
        #[arg(long, conflicts_with = "mrf")]
        torsion: bool,
        /// With --torsion: the elastic axis's fraction of the chord behind
        /// the leading edge [default: 0.25]
        #[arg(
            long,
            value_name = "X/C",
            requires = "torsion",
            value_parser = finite,
            allow_negative_numbers = true
        )]
        at: Option<f64>,
        /// Print each case's shear and bending-moment curves as one JSON
        /// object instead (see docs/cli-json.md)
        #[arg(long, conflicts_with = "mrf")]
        json: bool,
        /// Write the listing (or JSON) to this file instead of stdout;
        /// an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace existing --output and --mrf files
        #[arg(long, requires = "files")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Run every run case of a run-case file (.run) on its configuration
    /// and print AVL's total forces (FT) of each, as `volar solve --case
    /// all --run FILE` does (cases whose trim fails are named on stderr)
    Run {
        /// The .run file
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The configuration [default: NAME.avl for the run-case file
        /// NAME.run]
        #[arg(long, value_parser = named_file())]
        avl: Option<PathBuf>,
        /// Print the run cases' forces as one JSON object instead (as
        /// `volar solve --json`; see docs/cli-json.md)
        #[arg(long)]
        json: bool,
        /// Solve (and trim) each run case with section polar tables, as
        /// volar solve --polars reads them
        #[arg(long, value_name = "FILE", conflicts_with = "no_profile_drag", value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", conflicts_with = "wave_drag", help = KAPPA_HELP)]
        kappa: Option<f64>,
        #[command(flatten)]
        forces: ForceArgs,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale) for every run case; may be given once per
        /// design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// Write the output into this file instead of standard output
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace an existing --output file
        #[arg(long, requires = "output")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Write the aerodynamic load of every vortex, strip drag polar and
    /// body segment of a run case's solved (or trimmed) state as CSV, for
    /// a structural model (see docs/loads.md)
    Loads {
        /// The .avl file (with the .run file beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case, from 1; or all, or a list of cases and ranges such
        /// as 1,3 or 2-4, each written as NAME_caseK.csv (K the case) into the folder
        /// --output names (cases whose trim fails are named on stderr)
        #[arg(long, value_name = "N|all", default_value = "1", value_parser = case_arg)]
        case: CaseArg,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Set alpha directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["cl", "velocity", "load_factor"])]
        alpha: Option<f64>,
        /// Set beta directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Use this Mach number instead of the run case's
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set a control's deflection directly (degrees); may be given
        /// once per control
        #[arg(long = "control", value_name = "NAME=DEG", value_parser = control_arg)]
        controls: Vec<(String, f64)>,
        #[command(flatten)]
        targets: TrimArgs,
        /// The dynamic pressure that multiplies each force: 1 gives the
        /// forces per unit dynamic pressure; in pascals with the geometry
        /// in metres the forces are in newtons
        #[arg(
            long,
            value_name = "PA",
            default_value_t = 1.0,
            value_parser = dynamic_pressure,
            allow_negative_numbers = true
        )]
        q: f64,
        /// Solve (and trim) with section polar tables (as volar solve
        /// --polars reads them): the viscous loads then hold each strip's
        /// polar drag
        #[arg(long, value_name = "FILE", conflicts_with = "no_profile_drag", value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", conflicts_with = "wave_drag", help = KAPPA_HELP)]
        kappa: Option<f64>,
        #[command(flatten)]
        forces: ForceArgs,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale); may be given once per design variable
        /// (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// Print the loads as one JSON object instead of the CSV (see
        /// docs/cli-json.md); with several run cases, NAME_caseK.json files
        #[arg(long)]
        json: bool,
        /// Also print on stderr the summed force of each kind of load
        /// (surface, viscous, body; with --polars the section couples too)
        /// and in all, with its moment about the run case's reference point,
        /// then the total as coefficients (`CX CY CZ Cl Cm Cn`, AVL's body
        /// axes, with the run case's `CDo`)
        #[arg(long)]
        resultant: bool,
        /// With --polars, also write one couple line per strip: its section
        /// pitching moment (at the quarter-chord point, the moment vector
        /// in the force columns; see docs/loads.md)
        #[arg(long, requires = "polars")]
        couples: bool,
        /// Sum the loads strip by strip, for a beam model: one row per strip
        /// with its force and its moment about the strip's quarter-chord
        /// point (with --couples its section moment too), then the body
        /// loads
        #[arg(long = "per-strip")]
        per_strip: bool,
        /// With --per-strip: take the moments about this fraction of each
        /// strip's chord behind its leading edge, such as a beam model's
        /// elastic axis [default: 0.25]
        #[arg(
            long,
            value_name = "X/C",
            requires = "per_strip",
            value_parser = finite,
            allow_negative_numbers = true
        )]
        at: Option<f64>,
        /// Write the CSV into this file instead of standard output; with
        /// several run cases, the folder for their files (made if missing)
        #[arg(short, long, value_name = "FILE|DIR", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace an existing --output file (or case files in the folder)
        #[arg(long, requires = "output")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Print the flow's velocity at points off the configuration for a run
    /// case's solved (or trimmed) state, as AVL's OB menu lists its
    /// off-body flow survey: the velocity over the freestream speed, its
    /// size, the Mach number, the flow angles and the pressure coefficient
    #[command(group(clap::ArgGroup::new("asked").args(["points", "line", "grid"]).required(true).multiple(true)))]
    Survey {
        /// The .avl file (with the .run file beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case, from 1; or all, or a list of cases and ranges such
        /// as 1,3 or 2-4, each written as NAME_caseK.EXT (K the case) into
        /// the folder --output names (cases whose trim fails are named on
        /// stderr)
        #[arg(long, value_name = "N|all", default_value = "1", value_parser = case_arg)]
        case: CaseArg,
        /// Read the points from this file: x y z on each line, apart by
        /// blanks or commas (`!` and `#` start a comment), or - to read
        /// them from standard input; may be given more than once
        #[arg(long, value_name = "FILE")]
        points: Vec<PathBuf>,
        /// COUNT points evenly from one point to another; may be given
        /// more than once
        #[arg(
            long,
            value_name = "X,Y,Z:X,Y,Z:COUNT",
            value_parser = crate::survey::line_arg,
            allow_hyphen_values = true
        )]
        line: Vec<crate::survey::Line>,
        /// A patch of points with these four corners, in order around it:
        /// N from corner 1 to 2 by M from corner 2 to 3; may be given more
        /// than once
        #[arg(
            long,
            value_name = "P1:P2:P3:P4:N:M",
            value_parser = crate::survey::grid_arg,
            allow_hyphen_values = true
        )]
        grid: Vec<crate::survey::Patch>,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Set alpha directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["cl", "velocity", "load_factor"])]
        alpha: Option<f64>,
        /// Set beta directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Use this Mach number instead of the run case's
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set a control's deflection directly (degrees); may be given
        /// once per control
        #[arg(long = "control", value_name = "NAME=DEG", value_parser = control_arg)]
        controls: Vec<(String, f64)>,
        /// Run at the state that `volar trim --json` or `volar solve --json`
        /// wrote to this file for the --case: its alpha, beta, nonzero
        /// rates p'b/2V, qc/2V, r'b/2V and every control deflection; -
        /// reads it from standard input
        #[arg(
            long = "state-from",
            value_name = "FILE",
            conflicts_with_all = ["alpha", "beta", "controls", "cl", "velocity", "load_factor", "cm_zero", "roll_zero", "yaw_zero"]
        )]
        state_from: Option<PathBuf>,
        #[command(flatten)]
        targets: TrimArgs,
        #[command(flatten)]
        forces: ForceArgs,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale); may be given once per design variable
        /// (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// Print the points as CSV with every digit instead of AVL's
        /// listing
        #[arg(long, conflicts_with = "json")]
        csv: bool,
        /// Print the state, the reference values and the points as one
        /// JSON object instead (see docs/cli-json.md)
        #[arg(long)]
        json: bool,
        /// Print a VTK file for ParaView instead: the points of each
        /// --line joined, those of each --grid as a surface, with the
        /// velocity, the Mach number, the flow angles and cp0
        #[arg(long, conflicts_with_all = ["csv", "json"])]
        vtk: bool,
        /// Write the listing (CSV, JSON or VTK) to this file instead of stdout; an
        /// existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace an existing --output file
        #[arg(long, requires = "output")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Print the pressure coefficients on the wing's real upper and lower
    /// surfaces for a run case's solved (or trimmed) state, as AVL's CPOM
    /// finds them: each vortex element's load, half on either side, and the
    /// pressure from the airfoil's thickness
    Pressures {
        /// The .avl file (with the .run file beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case, from 1; or all, or a list of cases and ranges such
        /// as 1,3 or 2-4, each written as NAME_caseK.EXT (K the case) into
        /// the folder --output names (cases whose trim fails are named on
        /// stderr)
        #[arg(long, value_name = "N|all", default_value = "1", value_parser = case_arg)]
        case: CaseArg,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Set alpha directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true, conflicts_with_all = ["cl", "velocity", "load_factor"])]
        alpha: Option<f64>,
        /// Set beta directly to this angle (degrees)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Use this Mach number instead of the run case's
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set a control's deflection directly (degrees); may be given
        /// once per control
        #[arg(long = "control", value_name = "NAME=DEG", value_parser = control_arg)]
        controls: Vec<(String, f64)>,
        #[command(flatten)]
        targets: TrimArgs,
        #[command(flatten)]
        forces: ForceArgs,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale); may be given once per design variable
        /// (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// What to print: one CSV row per vortex element, AVL's
        /// cpoml.dat (the surfaces' grids, then the elements' centres and
        /// pressures, the lower and upper pressures swapped as AVL 3.52
        /// has them), or a VTK file of the two surfaces for ParaView
        #[arg(long, value_enum, default_value_t = PressureFormat::Csv)]
        format: PressureFormat,
        /// Print the state, the reference values and the elements'
        /// pressures as one JSON object instead (see docs/cli-json.md)
        #[arg(long, conflicts_with = "format")]
        json: bool,
        /// Write the pressures to this file instead of stdout; an existing
        /// file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace an existing --output file
        #[arg(long, requires = "output")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Solve a full-factorial grid of states about a run case's state (a
    /// VOLAR addition): every combination of the --vary values, as a CSV
    /// table of the inputs (angles in radians), forces, moments and
    /// Trefftz-plane values
    #[command(
        group(clap::ArgGroup::new("grid_files").args(["output", "parquet"]).multiple(true)),
        group(clap::ArgGroup::new("critical_checks").args(["karman_tsien", "critical_mach"]).multiple(true))
    )]
    Grid {
        /// The .avl file (with the .run file beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case whose state (trimmed when the case needs it) the
        /// grid varies, from 1
        #[arg(long, value_name = "N", default_value_t = 1, value_parser = at_least::<1>)]
        case: usize,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Set a design variable (AVL's DELDES) for the case's state and
        /// every state of the grid; may be given once per design variable
        /// (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        #[command(flatten)]
        targets: TrimArgs,
        /// A variable and its values: alpha or beta (degrees), wx, wy or wz
        /// (the rotation rate in geometry axes, per unit speed and length),
        /// mach, xref, a control's name (degrees) or a design variable's
        /// (its own unit; the run case is trimmed once, with --design's
        /// values, and the table has a column gK for the file's K-th); give
        /// one --vary per variable, the first changing slowest
        #[arg(
            long,
            value_name = "VAR=FROM:TO:COUNT",
            required_unless_present = "states",
            value_parser = vary_arg
        )]
        vary: Vec<(String, Sweep)>,
        /// Instead of --vary, solve the states a table written by volar
        /// grid lists (their alpha, beta, rotation rate and deflections,
        /// their Mach numbers if the table has a mach column and their
        /// design variables if it has a gK column; else the Mach number is
        /// the run case's, as is the reference point)
        #[arg(long, value_name = "TABLE.csv", conflicts_with = "vary")]
        states: Option<PathBuf>,
        /// Solve the states in batches with a shared setup (equal to
        /// round-off) instead of each alone; not with --polars, whose
        /// states each get their own exact solve
        #[arg(long)]
        fast: bool,
        /// Solve each state with the section polars this side file names
        /// (its lines and polar CSVs, as volar solve --polars reads them):
        /// their drag and moments at each strip's Reynolds number; with
        /// --json each row also holds clamped, critical_mach_strips,
        /// near_critical_strips and, with --wave-drag, cdw
        #[arg(long, value_name = "FILE", conflicts_with_all = ["fast", "no_profile_drag"], value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "critical_checks", conflicts_with = "wave_drag", help = KAPPA_SOLVE_HELP)]
        kappa: Option<f64>,
        /// Add a column past_mcr: how many strips are past their critical
        /// Mach number at each state, from Korn's equation (each strip's
        /// cl, thickness ratio and quarter-chord sweep, a conventional
        /// section or --kappa's or --wave-drag's factor; VOLAR's own);
        /// with --json each row names them in critical_mach_strips and
        /// those within 0.05 below in near_critical_strips
        #[arg(long = "critical-mach")]
        critical_mach: bool,
        #[command(flatten)]
        forces: ForceArgs,
        /// Add the stability derivatives CLa, CYb, Clp, Cmq, Cnr and Cma
        #[arg(long)]
        derivatives: bool,
        /// Add the roll and yaw moments with the signs AVL prints: Cl_std
        /// and Cn_std in body axes (Cltot, Cntot), Cl_stab and Cn_stab in
        /// stability axes (Cl'tot, Cn'tot); the table's Cl and Cn have the
        /// opposite sign
        #[arg(long = "printed-moments")]
        printed_moments: bool,
        /// Print the table as one JSON object instead (see
        /// docs/cli-json.md)
        #[arg(long)]
        json: bool,
        /// Print the points solved so far on stderr as the grid runs
        #[arg(long)]
        progress: bool,
        /// Print on stderr how many states and factorized setups the grid
        /// took, and how long each stage took
        #[arg(long)]
        timing: bool,
        /// Write the table into this file instead of standard output
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Also write the table as a Parquet file (one column per CSV
        /// column, null outputs in failed rows, an error column)
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        parquet: Option<PathBuf>,
        /// Replace an existing --output or --parquet file
        #[arg(long, requires = "grid_files")]
        force: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Print the time history of a run case's linear dynamics (the
    /// state-space system `volar modes` uses, about the case trimmed as
    /// AVL's session does) after a control step or doublet, or a step
    /// gust, from rest, as CSV: the time, then the twelve states
    ///
    /// With --json the series are the CSV's numbers bit for bit, and with
    /// --degrees the angle and rate columns carry _deg in columns too
    #[command(group(clap::ArgGroup::new("moved").args(["control", "gust"]).required(true)))]
    Response {
        /// The .avl file (with the .run file, and the .mass file for the
        /// length unit and the mass, beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case, from 1; every case before it is still trimmed
        /// in order, as the session does
        #[arg(long, value_name = "N", default_value_t = 1, value_parser = at_least::<1>)]
        case: usize,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Deflect this control (its name in the .avl file)
        #[arg(long, value_name = "NAME")]
        control: Option<String>,
        /// Instead, a step gust along this body axis
        #[arg(long, value_name = "AXIS", value_parser = ["u", "v", "w"])]
        gust: Option<String>,
        /// The control's deflection (its units, degrees for AVL's
        /// controls) or the gust's air velocity (the run case's speed
        /// units)
        #[arg(long, value_name = "SIZE", value_parser = finite, allow_negative_numbers = true)]
        step: f64,
        /// Make the control input a doublet: the step for HALF seconds,
        /// its negative for HALF seconds, then zero
        #[arg(long, value_name = "HALF", value_parser = positive, conflicts_with = "gust")]
        doublet: Option<f64>,
        /// Put a damper to work, the loop of volar bode --loop: besides the
        /// input, CONTROL (its name in the .avl file) moves by minus GAIN
        /// times this state (u, w, q, theta, v, p, r, phi, x, y, z or psi; an
        /// angle or rate in degrees with --degrees, else in radians), such as
        /// rudder:r=-20. A gain of zero is the airplane alone. The damper
        /// feels how the airplane moves, not how the air of --gust does. A
        /// last column, damper, is how far it has turned its control, in the
        /// control's units; the step of --control comes on top
        #[arg(
            long,
            value_name = "CONTROL:STATE=GAIN",
            value_parser = damper_arg,
            allow_hyphen_values = true
        )]
        damper: Option<(String, usize, f64)>,
        /// With --damper: a washout filter in its loop, T s / (T s + 1) with
        /// this time constant T in seconds, as for volar locus: the damper
        /// lets a lasting state through
        #[arg(long, value_name = "T", value_parser = positive, requires = "damper")]
        washout: Option<f64>,
        /// With --damper: the control follows it with the lag of a servo,
        /// 1 / (S s + 1) with this time constant S in seconds; the input of
        /// --control has none
        #[arg(long, value_name = "S", value_parser = positive, requires = "damper")]
        servo: Option<f64>,
        /// The last time, seconds
        #[arg(long, value_name = "END", default_value_t = 10.0, value_parser = positive)]
        time: f64,
        /// The time step, seconds
        #[arg(long, value_name = "DT", default_value_t = 0.1, value_parser = positive)]
        dt: f64,
        /// Write the angles (theta, phi, psi) and rates (p, q, r) in
        /// degrees and degrees per second instead of radians
        #[arg(long)]
        degrees: bool,
        /// Use the dynamics by Etkin's approximate expressions (decoupled
        /// longitudinal and lateral equations, principal inertias, no
        /// apparent mass), as the MODE menu's C command builds them
        #[arg(long)]
        approximate: bool,
        /// Add VOLAR's alpha-dot and beta-dot terms (from the lagged wake;
        /// not in AVL) to the system, as the MODE menu's N and C build it
        /// with the O menu's RT switch on
        #[arg(long = "rate-terms")]
        rate_terms: bool,
        /// How --rate-terms measures the wake lag: x (Etkin's tail lag, the
        /// default) or along the freestream at the case's alpha and beta
        #[arg(long, value_name = "AXIS", value_enum, default_value_t = LagAxis::X, requires = "rate_terms")]
        lag: LagAxis,
        /// With --rate-terms: lag these surfaces behind those, by name
        /// (UPSTREAM:DOWNSTREAM, comma-separated, as for volar derivs),
        /// whatever their COMPONENTs (lags in x; VOLAR's own)
        #[arg(
            long = "lag-pairs",
            value_name = "UP:DOWN,...",
            value_delimiter = ',',
            value_parser = lag_pair,
            requires = "rate_terms",
            conflicts_with = "lag"
        )]
        lag_pairs: Vec<(String, String)>,
        /// Trim the run case with section polar tables (as volar trim
        /// --polars reads them and trims, from a fresh session) before its
        /// system is built, as volar modes --polars does
        #[arg(long, value_name = "FILE", conflicts_with_all = ["no_profile_drag", "approximate", "rate_terms"], value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", conflicts_with = "wave_drag", help = KAPPA_HELP)]
        kappa: Option<f64>,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale), as volar modes --design does; may be given
        /// once per design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        #[command(flatten)]
        forces: ForceArgs,
        /// Print one JSON object instead of the CSV: the file, run file and
        /// case, the CSV's column names in order (columns) and each
        /// column's values (series), and with --polars the side file and
        /// the strips clamped at the trimmed state (clamped)
        #[arg(long)]
        json: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
        /// Write the output (text or JSON) into this file instead of
        /// standard output; an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace an existing --output file
        #[arg(long, requires = "output")]
        force: bool,
    },
    /// Print how a run case's linear dynamics (the state-space system
    /// `volar modes` uses, about the case trimmed as AVL's session does)
    /// answer a sine of a control or of the air, as CSV: the frequency
    /// (rad/s), then the gain and the phase (degrees) of each of the twelve
    /// states (a VOLAR addition)
    ///
    /// A gain is the state's change per unit of the input (per degree for
    /// AVL's controls, or per unit of the air's velocity); a phase runs on
    /// past 180 degrees rather than jumping back, and is empty for a state
    /// that only rounding moves. With --json the series
    /// are the CSV's numbers bit for bit
    #[command(group(clap::ArgGroup::new("moved").args(["control", "gust"]).required(true)))]
    Bode {
        /// The .avl file (with the .run file, and the .mass file for the
        /// length unit and the mass, beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case, from 1; every case before it is still trimmed
        /// in order, as the session does
        #[arg(long, value_name = "N", default_value_t = 1, value_parser = at_least::<1>)]
        case: usize,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Move this control in a sine (its name in the .avl file)
        #[arg(long, value_name = "NAME")]
        control: Option<String>,
        /// Instead, a sine of the air's velocity along this body axis
        #[arg(long, value_name = "AXIS", value_parser = ["u", "v", "w"])]
        gust: Option<String>,
        /// The frequencies, rad/s: numbers above zero and ranges
        /// FROM:TO:COUNT, evenly spaced in log, comma-separated
        #[arg(long, value_name = "LIST", default_value = "0.01:100:41", value_parser = frequencies_arg)]
        frequency: FrequencyList,
        /// Write the gains in decibels, 20 log10 of each (-inf for a state
        /// that does not move)
        #[arg(long)]
        db: bool,
        /// Write a row per state instead of one per frequency: its gain at
        /// the slowest frequency, its largest gain and where that is, and
        /// the bandwidth, the lowest frequency where the gain is 3 dB below
        /// the slowest one's (empty where it does not fall that far). They
        /// are found between the frequencies, not only on them, and are
        /// left empty for a state that only rounding moves (a gain below
        /// 1e-8 of what a gust gives it)
        #[arg(long)]
        summary: bool,
        /// Write the margins of a damper's loop instead: the control moves
        /// by minus GAIN times this state (u, w, q, theta, v, p, r, phi, x,
        /// y, z or psi; an angle or rate in degrees with --degrees, else in
        /// radians). A row per frequency where the loop's phase passes -180
        /// degrees, with what the gain has to be multiplied by for an
        /// oscillation that neither grows nor decays (gain_factor, or
        /// gain_db with --db), then one per frequency where its gain passes
        /// one, with the phase above -180 degrees there (phase, degrees).
        /// They are found between the frequencies, not only on them. A last
        /// row, closed_loop, is the least damped mode of the airplane with
        /// the loop closed at this gain, among those that the loop moves:
        /// its frequency (0 for a mode that does not oscillate) and its real
        /// part in 1/s, below zero when the loop is stable
        #[arg(
            long = "loop",
            value_name = "STATE=GAIN",
            value_parser = loop_arg,
            allow_hyphen_values = true,
            conflicts_with_all = ["summary", "gust"]
        )]
        feedback: Option<(usize, f64)>,
        /// With --loop: a washout filter in the loop, T s / (T s + 1) with
        /// this time constant T in seconds, as for volar locus: the damper
        /// lets a lasting state through. The filter's own mode is one of
        /// those that the loop moves
        #[arg(long, value_name = "T", value_parser = positive, requires = "feedback", conflicts_with_all = ["summary", "gust"])]
        washout: Option<f64>,
        /// With --loop: the control follows the damper with the lag of a
        /// servo, 1 / (S s + 1) with this time constant S in seconds, whose own
        /// mode is one of those that the loop moves
        #[arg(long, value_name = "S", value_parser = positive, requires = "feedback", conflicts_with_all = ["summary", "gust"])]
        servo: Option<f64>,
        /// Take the angles (theta, phi, psi) and rates (p, q, r) in degrees
        /// and degrees per second instead of radians
        #[arg(long)]
        degrees: bool,
        /// Use the dynamics by Etkin's approximate expressions (decoupled
        /// longitudinal and lateral equations, principal inertias, no
        /// apparent mass), as the MODE menu's C command builds them
        #[arg(long)]
        approximate: bool,
        /// Add VOLAR's alpha-dot and beta-dot terms (from the lagged wake;
        /// not in AVL) to the system, as the MODE menu's N and C build it
        /// with the O menu's RT switch on
        #[arg(long = "rate-terms")]
        rate_terms: bool,
        /// How --rate-terms measures the wake lag: x (Etkin's tail lag, the
        /// default) or along the freestream at the case's alpha and beta
        #[arg(long, value_name = "AXIS", value_enum, default_value_t = LagAxis::X, requires = "rate_terms")]
        lag: LagAxis,
        /// With --rate-terms: lag these surfaces behind those, by name
        /// (UPSTREAM:DOWNSTREAM, comma-separated, as for volar derivs),
        /// whatever their COMPONENTs (lags in x; VOLAR's own)
        #[arg(
            long = "lag-pairs",
            value_name = "UP:DOWN,...",
            value_delimiter = ',',
            value_parser = lag_pair,
            requires = "rate_terms",
            conflicts_with = "lag"
        )]
        lag_pairs: Vec<(String, String)>,
        /// Trim the run case with section polar tables (as volar trim
        /// --polars reads them and trims, from a fresh session) before its
        /// system is built, as volar modes --polars does
        #[arg(long, value_name = "FILE", conflicts_with_all = ["no_profile_drag", "approximate", "rate_terms"], value_parser = named_file())]
        polars: Option<PathBuf>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", conflicts_with = "wave_drag", help = KAPPA_HELP)]
        kappa: Option<f64>,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale), as volar modes --design does; may be given
        /// once per design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        #[command(flatten)]
        forces: ForceArgs,
        /// Print one JSON object instead of the CSV: the file, run file and
        /// case, the CSV's column names in order (columns) and each
        /// column's values (series; with --summary the range of the
        /// frequencies and a row per state instead), and with --polars the
        /// side file and the strips clamped at the trimmed state (clamped)
        #[arg(long)]
        json: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
        /// Write the output (text or JSON) into this file instead of
        /// standard output; an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace an existing --output file
        #[arg(long, requires = "output")]
        force: bool,
    },
    /// Print the root locus of a run case (a VOLAR addition): the
    /// eigenvalues of its dynamics (as `volar modes` builds them) over a
    /// sweep of the flight speed, the mass, the center of gravity or a damper's
    /// gain, each mode followed from row to row, one column pair (real,
    /// imaginary) per mode
    ///
    /// A row prints - for a mode with no eigenvalue in it (next to zero, where
    /// AVL's MODE leaves it out); --json writes null there. Where a complex
    /// pair splits, its two columns go on with the two real modes,
    /// the larger where the imaginary part was positive
    #[command(group(clap::ArgGroup::new("locus_files").args(["output", "eig"]).multiple(true)))]
    #[command(group(clap::ArgGroup::new("swept").args(["speed", "mass", "cg", "feedback"]).required(true)))]
    Locus {
        /// The .avl file (with the .run file, and the .mass file for the
        /// length unit and the mass, beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case, from 1; every case before it is still trimmed
        /// in order, as the session does
        #[arg(long, value_name = "N", default_value_t = 1, value_parser = at_least::<1>)]
        case: usize,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file (--mass is
        /// the sweep of the mass here)
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass_file: Option<PathBuf>,
        /// Sweep the flight speed (the run case's velocity units) at the
        /// case's density, or in level flight with --level; the trimmed
        /// state stays, so that without --level the lift is the weight at the
        /// case's own speed only (docs/dynamics.md says which limit to
        /// believe)
        #[arg(long, value_name = "FROM:TO:COUNT", value_parser = sweep_arg)]
        speed: Option<Sweep>,
        /// Sweep the speed in level flight: each row's density makes lift
        /// equal weight at the run case's trimmed CL
        #[arg(long, requires = "speed", conflicts_with_all = ["mass", "cg", "feedback"])]
        level: bool,
        /// Instead, sweep the mass (the .mass file's units), scaling the
        /// inertias with it (the radii of gyration kept)
        #[arg(long, value_name = "FROM:TO:COUNT", value_parser = sweep_arg)]
        mass: Option<Sweep>,
        /// Instead, sweep the place of the center of gravity along x (the run
        /// case's X_cg, in the .avl file's lengths): each row is the case
        /// trimmed again there, as volar modes gives it for a .run file with
        /// that X_cg; the mass and the inertia stay
        #[arg(long, value_name = "FROM:TO:COUNT", value_parser = sweep_arg, allow_hyphen_values = true)]
        cg: Option<Sweep>,
        /// With --loop: the control that the damper moves (its name in the
        /// .avl file)
        #[arg(long, value_name = "NAME", requires = "feedback", conflicts_with_all = ["speed", "mass", "cg"])]
        control: Option<String>,
        /// Instead, sweep the gain of a damper, the loop of volar bode
        /// --loop: --control moves by minus the gain times this state (u,
        /// w, q, theta, v, p, r, phi, x, y, z or psi; an angle or rate in
        /// degrees with --degrees, else in radians), such as q=-1:0:11
        #[arg(
            long = "loop",
            value_name = "STATE=FROM:TO:COUNT",
            value_parser = loop_sweep_arg,
            allow_hyphen_values = true,
            requires = "control"
        )]
        feedback: Option<(usize, Sweep)>,
        /// With --loop: take the angles (theta, phi, psi) and rates (p, q,
        /// r) in degrees and degrees per second instead of radians
        #[arg(long, requires = "feedback", conflicts_with_all = ["speed", "mass", "cg"])]
        degrees: bool,
        /// With --loop: a washout filter in the loop, T s / (T s + 1) with
        /// this time constant T in seconds: the damper lets a lasting state
        /// through, such as the yaw rate of a steady turn, and acts on its
        /// changes only. The filter has a mode of its own in the table
        #[arg(long, value_name = "T", value_parser = positive, requires = "feedback", conflicts_with_all = ["speed", "mass", "cg"])]
        washout: Option<f64>,
        /// With --loop: the control follows the damper with the lag of a
        /// servo, 1 / (S s + 1) with this time constant S in seconds. The servo
        /// has a mode of its own in the table
        #[arg(long, value_name = "S", value_parser = positive, requires = "feedback", conflicts_with_all = ["speed", "mass", "cg"])]
        servo: Option<f64>,
        /// Use the dynamics by Etkin's approximate expressions (decoupled
        /// longitudinal and lateral equations, principal inertias, no
        /// apparent mass), as the MODE menu's C command builds them
        #[arg(long)]
        approximate: bool,
        /// Add VOLAR's alpha-dot and beta-dot terms (from the lagged wake;
        /// not in AVL, those of the run case's trimmed state) to each
        /// row's system
        #[arg(long = "rate-terms")]
        rate_terms: bool,
        /// How --rate-terms measures the wake lag: x (Etkin's tail lag, the
        /// default) or along the freestream at the case's alpha and beta
        #[arg(long, value_name = "AXIS", value_enum, default_value_t = LagAxis::X, requires = "rate_terms")]
        lag: LagAxis,
        /// With --rate-terms: lag these surfaces behind those, by name
        /// (UPSTREAM:DOWNSTREAM, comma-separated, as for volar derivs),
        /// whatever their COMPONENTs (lags in x; VOLAR's own)
        #[arg(
            long = "lag-pairs",
            value_name = "UP:DOWN,...",
            value_delimiter = ',',
            value_parser = lag_pair,
            requires = "rate_terms",
            conflicts_with = "lag"
        )]
        lag_pairs: Vec<(String, String)>,
        /// Trim the run case with section polar tables (as volar trim
        /// --polars reads them and trims, from a fresh session) before its
        /// system is built, as volar modes --polars does
        #[arg(long, value_name = "FILE", conflicts_with_all = ["no_profile_drag", "approximate", "rate_terms"], value_parser = named_file())]
        polars: Option<PathBuf>,
        /// With --polars and --speed: trim each row again with the polars at
        /// its own speed and density, whose Reynolds numbers they read,
        /// instead of keeping the run case's trimmed state (slower: a trim
        /// a row; --cg always does)
        #[arg(long = "trim-each", requires = "polars", conflicts_with_all = ["mass", "cg", "feedback"])]
        trim_each: bool,
        /// Under the table, the swept values at which a mode turns unstable,
        /// or stable again, found between the two rows by solving there, with
        /// the mode's name and frequency (crossings in the JSON), and those at
        /// which an oscillation parts into two real modes or two join into
        /// one, with their root (meetings); with --levels also those at which
        /// a mode changes its level (level_changes)
        #[arg(long, conflicts_with = "trim_each")]
        crossings: bool,
        /// Under the table, each mode's MIL-F-8785C level along the sweep for
        /// a flight-phase category and aircraft class (CAT,CLASS as for volar
        /// modes --levels, such as A,IIL), so that it shows between which
        /// values a mode changes it (levels and mode_levels in the JSON)
        #[arg(long, value_name = "CAT,CLASS", value_parser = levels)]
        levels: Option<Levels>,
        #[arg(long = "karman-tsien", requires = "polars", help = KARMAN_TSIEN_HELP)]
        karman_tsien: bool,
        #[arg(long = "wave-drag", value_name = "KAPPA", requires = "polars", value_parser = positive, help = WAVE_DRAG_HELP)]
        wave_drag: Option<f64>,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", conflicts_with = "wave_drag", help = KAPPA_HELP)]
        kappa: Option<f64>,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale), as volar modes --design does; may be given
        /// once per design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        #[command(flatten)]
        forces: ForceArgs,
        /// Print one JSON object instead of the table: the file, run file,
        /// case and swept parameter, the column names in order (columns)
        /// and each column's values at full precision (series; null where
        /// the table prints -), and with --polars the side file and the
        /// strips clamped at the trimmed state (clamped)
        #[arg(long)]
        json: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
        /// Write the output (text or JSON) into this file instead of
        /// standard output; an existing file is refused unless --force
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Also write the rows as AVL's eigenvalue file, each row a run
        /// case of its own, into this file: the MODE menu's D command draws
        /// them over its root-locus plot, the first 25 as AVL has no more
        /// run cases
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        eig: Option<PathBuf>,
        /// Replace an existing --output or --eig file
        #[arg(long, requires = "locus_files")]
        force: bool,
    },
    /// Write each strip's polar over an alpha sweep (a VOLAR addition): the
    /// run case's state solved with the section polars beside the .avl
    /// file (NAME.polars) at each alpha, every strip's Reynolds and Mach
    /// number, alpha, cl, cd and cm with its table's cd and cm at that cl,
    /// as CSV
    #[command(group(clap::ArgGroup::new("polars_files").args(["output", "parquet"]).multiple(true)))]
    Polars {
        /// The .avl file (with NAME.polars, the .run file, and the .mass
        /// file for the units, beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case, from 1; its other variables stay at its state
        /// (trimmed from a fresh session when it needs trim). Or all, or a
        /// list of cases and ranges such as 1,3 or 2-4, each written as
        /// NAME_caseK.csv (K the case; .json with --json) into the folder
        /// --output names
        #[arg(long, value_name = "N|all", default_value = "1", value_parser = case_arg)]
        case: CaseArg,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Read the section polars from this side file instead of
        /// NAME.polars beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        polars: Option<PathBuf>,
        /// Trim a run case that needs it with the section polars, as volar
        /// trim --polars does, so that the sweep is about that state;
        /// without it the case is trimmed with the .avl file's own drag
        /// (VOLAR's own)
        #[arg(long = "trim-with-polars")]
        trim_with_polars: bool,
        /// Read the section polars (the side file beside the .avl file or
        /// --polars FILE) with the Karman-Tsien rule at each strip's Mach
        /// number: the tables were measured at Mach 0 (VOLAR's own)
        #[arg(long = "karman-tsien")]
        karman_tsien: bool,
        /// Add Lock's wave drag, 20 (M - M_cr)^4 above each strip's Korn
        /// critical Mach number, to its profile drag; KAPPA is
        /// Korn's technology factor, 0.87 conventional, 0.95 supercritical
        /// (VOLAR's own); with --json, each alpha's cdw is its share of CD
        #[arg(long = "wave-drag", value_name = "KAPPA", value_parser = positive)]
        wave_drag: Option<f64>,
        /// Add a last column mcr: each row's critical Mach number from
        /// Korn's equation (its cl, the strip's thickness ratio and
        /// quarter-chord sweep, a conventional section or --wave-drag's
        /// kappa; VOLAR's own); with --wave-drag also a column cdw, each
        /// row's Lock wave drag
        #[arg(long = "critical-mach")]
        critical_mach: bool,
        /// The technology factor of --critical-mach's mcr column without
        /// --wave-drag (default 0.87, a conventional section; 0.95 for a
        /// supercritical one; VOLAR's own)
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "critical_mach", conflicts_with = "wave_drag")]
        kappa: Option<f64>,
        /// Only these strips' rows (numbers from 1 and ranges, such as
        /// 1-3,7), in the order given
        #[arg(long, value_name = "LIST", value_parser = strips_arg)]
        strips: Option<StripList>,
        /// The angles of attack (degrees), comma-separated
        #[arg(
            long,
            value_name = "DEG,...",
            required = true,
            value_delimiter = ',',
            value_parser = finite,
            allow_negative_numbers = true
        )]
        alpha: Vec<f64>,
        /// Use this Mach number instead of the run case's (the strips'
        /// Mach numbers for the polar lookups, and the trim)
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set every point's sideslip to this angle (degrees) instead of
        /// the run case's (a trimmed case keeps its other trimmed
        /// variables)
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Set a control's deflection on every point (degrees) instead of
        /// the run case's; may be given once per control
        #[arg(long = "control", value_name = "NAME=DEG", value_parser = control_arg)]
        controls: Vec<(String, f64)>,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale) on every point and in the trim; may be given
        /// once per design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// Print on stderr how long each case's trim (when it needs one, else
        /// its setup) and sweep took
        #[arg(long)]
        timing: bool,
        /// Write the CSV (or the JSON) into this file instead of standard
        /// output; with several run cases, the folder for their files
        /// (made if missing)
        #[arg(short, long, value_name = "FILE|DIR", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Also write one run case's CSV as a Parquet file (one column per
        /// CSV column, null where its cell is empty)
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        parquet: Option<PathBuf>,
        /// Replace an existing --output or --parquet file (or case files in
        /// the folder)
        #[arg(long, requires = "polars_files")]
        force: bool,
        /// Write the sweep as JSON instead of CSV: one object per alpha
        /// with its strips (docs/schema/polars.schema.json)
        #[arg(long)]
        json: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// The lift curve past stall (a VOLAR addition, docs/stall.md):
    /// every strip's lift held to its section polar by decambering, at each
    /// angle of attack in turn, as CSV: alpha, CL, the lattice's own CL, the
    /// profile drag, the pitching moment and the count of stalled strips
    ///
    /// The largest CL and the angle where stall starts, found to 0.01
    /// degrees between the angles given, follow on stderr. Each state starts
    /// from the one before, so angles that go up past stall and back down
    /// follow the stalled wing on the way down.
    Stall {
        /// The .avl file (with NAME.polars, the .run file, and the .mass
        /// file for the units, beside it)
        #[arg(value_parser = named_file())]
        file: PathBuf,
        /// The run case, from 1; its other variables stay at its state
        /// (trimmed from a fresh session when it needs trim)
        #[arg(long, value_name = "N", default_value_t = 1, value_parser = at_least::<1>)]
        case: usize,
        /// Read the run cases from this .run file instead of the one
        /// beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        run: Option<PathBuf>,
        /// Read the mass, inertia, gravity, density and units from this
        /// .mass file instead of the one beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        mass: Option<PathBuf>,
        /// Read the section polars from this side file instead of
        /// NAME.polars beside the .avl file
        #[arg(long, value_name = "FILE", value_parser = named_file())]
        polars: Option<PathBuf>,
        /// Trim a run case that needs it with the section polars, as volar
        /// trim --polars does, so that the curve is about that state;
        /// without it the case is trimmed with the .avl file's own drag
        #[arg(long = "trim-with-polars")]
        trim_with_polars: bool,
        #[arg(long = "karman-tsien", help = KARMAN_TSIEN_STALL_HELP)]
        karman_tsien: bool,
        #[arg(long, value_name = "KAPPA", value_parser = positive, requires = "karman_tsien", help = KAPPA_STALL_HELP)]
        kappa: Option<f64>,
        /// The angles of attack (degrees) in the order solved: numbers and
        /// ranges FROM:TO:COUNT, comma-separated, such as 0:20:21 or
        /// 0:20:41,20:0:41 for up and back down; start below stall
        #[arg(
            long,
            value_name = "LIST",
            required = true,
            value_parser = angles_arg,
            allow_hyphen_values = true
        )]
        alpha: AngleList,
        /// Use this Mach number instead of the run case's
        #[arg(long, value_name = "M", value_parser = finite, allow_negative_numbers = true)]
        mach: Option<f64>,
        /// Set the sideslip to this angle (degrees) instead of the run
        /// case's
        #[arg(long, value_name = "DEG", value_parser = finite, allow_negative_numbers = true)]
        beta: Option<f64>,
        /// Set a control's deflection (degrees) instead of the run case's;
        /// may be given once per control. One control may have several, as
        /// --alpha takes them, such as flap=0:20:5 or flap=0,10,25: the
        /// table then has a row per deflection with the largest CL, its
        /// angle and the angle where stall starts
        #[arg(long = "control", value_name = "NAME=LIST", value_parser = control_list_arg)]
        controls: Vec<(String, AngleList)>,
        /// Set a design variable (AVL's DELDES, which the geometry's
        /// DESIGN lines scale) on every state and in the trim; may be given
        /// once per design variable (they are zero otherwise, as in AVL)
        #[arg(long = "design", value_name = "NAME=VAL", value_parser = design_arg)]
        designs: Vec<(String, f64)>,
        /// Add the induced drag of the strips' lift at every angle, CDind,
        /// from their wake in the Trefftz plane: past stall the lift along
        /// the span is another one and this drag may be several times the
        /// lattice's at the same CL. With CDvis it is the drag of the lifting
        /// surfaces, and a line on standard error gives their best glide,
        /// the largest CL/CD of the angles. In a table over deflections or
        /// --cg each row has its own, and with a mass and a gravity its least
        /// sink rate
        #[arg(long)]
        induced_drag: bool,
        /// Count the drag of what has no strips, such as a fuselage or a
        /// landing gear, in the best glide too: the run case's CDo, or CD, on
        /// Sref, the same at every angle. Leave out of it what the sections'
        /// polars have; CDvis and CDind stay as they are
        #[arg(long, value_name = "CD", num_args = 0..=1, require_equals = true, value_parser = drag, requires = "induced_drag")]
        other_drag: Option<Option<f64>>,
        /// Add the speed of the steady glide at every angle and its sink rate,
        /// the columns speed and sink, with the run case's mass, gravity and
        /// density or the mass file's: a glider's speed polar, in the units
        /// of the run case. Empty where no lift carries the weight. With
        /// several deflections or places only --json has them
        #[arg(long, requires = "induced_drag")]
        speed_polar: bool,
        /// Read each angle's polars at the Reynolds numbers of the speed that
        /// the airplane flies at there, a steady glide that carries its
        /// weight, instead of the run case's velocity; the column own_speed
        /// has that speed. An angle that carries no weight keeps the run
        /// case's. Needs its velocity, mass, gravity and density. For a side
        /// file with polars at several Reynolds numbers, or Mach numbers: at
        /// those of the speeds too, while the lattice keeps the run case's.
        /// Others don't change
        #[arg(long)]
        own_speed: bool,
        /// Add the roll damping Clp and each control's rolling moment per
        /// degree, Cl_d(NAME), at every angle, in the stability axes of
        /// volar derivs: past stall both fall as strips stall. Then the
        /// yawing moments of the same roll and controls, Cnp and Cn_d(NAME),
        /// with the strips' drag, and both moments of a yaw rate, Clr and
        /// Cnr. For a whole airplane (iYsym 0); with several deflections or
        /// places only with --json
        #[arg(long)]
        damping: bool,
        /// Add the steady roll rate p'b/2V that a dropped wing settles at
        /// (autorotation), at every angle, for the right wing dropped and for
        /// the left, the rate from which the roll drives itself, and the
        /// yawing moment in that roll (Cn_right, Cn_left; nose right
        /// positive); no value where every roll dies out. Quasi-steady: a steady roll at a
        /// constant angle, without a section's stall lag or a yaw rate. For
        /// a whole airplane (iYsym 0); with several deflections or places
        /// only with --json
        #[arg(long)]
        autorotation: bool,
        /// Have this control hold the pitching moment (Cm, about the run
        /// case's reference point) at zero at every angle, instead of staying
        /// at its deflection: the largest CL is then one that the airplane
        /// can hold. The deflection is the column trim(CONTROL); an angle
        /// where none up to 60 degrees does it has a message. With the
        /// control's stops, as in elevator=-25:15 (degrees), a line also
        /// tells the angles that it holds within them and the largest CL there
        #[arg(long, value_name = "CONTROL[=MIN:MAX]")]
        cm_zero: Option<String>,
        /// Put the center of gravity at this x (in the .avl file's lengths),
        /// as the run case's X_cg does, for the trim, the moments and
        /// --cm-zero; the mass and the inertia stay. Several, as --alpha
        /// takes them, such as 0.2:0.5:4: the table then has a row per place
        /// with the largest CL, its angle and the angle where stall starts
        #[arg(long = "cg", value_name = "LIST", value_parser = angles_arg, allow_hyphen_values = true)]
        x_cg: Option<AngleList>,
        /// Carry every section polar that ends past stall on to 90 degrees,
        /// with Viterna and Corrigan's formulas to a flat plate's lift and
        /// drag, so that an angle past the table's last row solves too. The
        /// rows of the tables stay, and a line on stderr says from which
        /// angle the polars are made up
        #[arg(long = "extend-polars")]
        extend_polars: bool,
        /// Also look for the largest CL (or the first peak, where the lift
        /// climbs again past it) in steps of 0.05 deg about where the angles
        /// have it, so that it hardly depends on their step; the rows stay
        /// those of --alpha, and the number comes on stderr, in --json and in
        /// the tables over deflections or --cg. With the stops of --cm-zero
        /// also the largest CL that the control holds between them, with a
        /// stall upside down the least CL, and with --induced-drag the best
        /// glide and the least sink rate
        #[arg(long)]
        refine: bool,
        /// Also look for the angle of attack at which the strips on their
        /// polars carry this lift coefficient, between the angles of --alpha:
        /// the one nearest to 0, so before the stall. It comes on stderr and in
        /// --json with the drag, the moment, how many strips stall and the
        /// deflection of --cm-zero's control there. Several, as --alpha takes
        /// them, such as 0.4,0.6,0.8 for several speeds: a line for each, and
        /// a list in --json
        #[arg(long = "at-cl", value_name = "LIST", value_parser = angles_arg, allow_hyphen_values = true)]
        at_cl: Option<AngleList>,
        /// Also look for the angle of attack that carries the airplane in
        /// level flight at this speed (in the .mass file's units), as --at-cl
        /// does for the lift coefficient there: it comes from the run case's
        /// mass, gravity, density and bank angle, as volar trim --velocity
        /// takes them. The polars are read at the speed's own Reynolds
        /// numbers, and Mach number where they have several. Several, as --alpha takes them, such as 20:40:5: a line
        /// for each, and a list in --json
        #[arg(long = "at-speed", value_name = "LIST", value_parser = speeds_arg, allow_hyphen_values = true)]
        at_speed: Option<AngleList>,
        /// Write the table (or the JSON) into this file instead of standard
        /// output
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Replace an existing --output file
        #[arg(long, requires = "output")]
        force: bool,
        /// Write JSON instead of CSV, with each state's stalled strips, the
        /// largest CL and the start of stall
        /// (docs/schema/stall.schema.json)
        #[arg(long)]
        json: bool,
        /// Leave out the .avl, .run and .polars files' warnings on stderr
        /// (errors and the summary, with the angles that have no solution,
        /// are still printed)
        #[arg(short, long)]
        quiet: bool,
    },
    /// Run a sweep file (a VOLAR addition, docs/sweep.md): every point of
    /// its parameters (run-case values, controls, design variables and
    /// model paths such as WING.section2.chord) solved about its base run
    /// case, as CSV: the parameters, the output columns and an error
    /// column
    ///
    /// The CSV goes to --output, else to the sweep file's csv key (beside
    /// the sweep file), else to standard output. A summary (points solved
    /// and failed, each column's range) follows on stderr. The sweep
    /// file's mass key names the mass file (there is no --mass here).
    #[command(group(clap::ArgGroup::new("json_of").args(["summary", "dry_run", "rerun_failed", "sensitivities"])))]
    #[command(group(clap::ArgGroup::new("failed_of").args(["summary"])))]
    #[command(group(clap::ArgGroup::new("picked").args(["best", "first"])))]
    Sweep {
        /// The sweep file (TOML); its model, mass and run files are read
        /// relative to its folder
        #[arg(required_unless_present = "summary", value_parser = named_file())]
        file: Option<PathBuf>,
        /// Instead of running a sweep, print the summary of a CSV it or
        /// volar grid wrote (points solved and failed, each column's range) on standard
        /// output, without solving again; - reads the CSV from standard input
        #[arg(long, value_name = "CSV", conflicts_with_all = ["file", "fast", "exact", "progress", "output", "parquet", "force", "no_summary"])]
        summary: Option<PathBuf>,
        /// With --summary, --dry-run, --sensitivities or --rerun-failed
        /// (whose CSV then goes to a file): print it as one JSON object
        /// (see docs/cli-json.md)
        #[arg(long, requires = "json_of")]
        json: bool,
        /// With --summary: of the CSV's rows only those that fit this
        /// condition, a column (or row, its number), one of < <= = >= >
        /// and a number, such as "Mach = 0.3"; several times: that fit all
        /// of them. --failed, --best and --first then look at these alone
        #[arg(long = "where", value_name = "CONDITION", requires = "failed_of")]
        conditions: Vec<volar_aero::sweep_where::Condition>,
        /// With --summary: print only the CSV's failed rows (its header
        /// line and those lines, as in the file) instead of the summary
        #[arg(long, requires = "failed_of", conflicts_with = "json")]
        failed: bool,
        /// With --summary: print only the row with this output's least
        /// value (the CSV's header line and that line, as in the file)
        /// instead of the summary; the first of equal rows
        #[arg(
            long,
            value_name = "COLUMN",
            requires = "failed_of",
            conflicts_with = "failed"
        )]
        best: Option<String>,
        /// With --best: the greatest value instead of the least
        #[arg(long, requires = "best", conflicts_with = "first")]
        greatest: bool,
        /// With --summary: print only the first row where this output
        /// reaches the value (equals it, or lies on the other side of it
        /// than the first solved row), such as past_mcr=0
        #[arg(
            long,
            value_name = "COLUMN=VALUE",
            requires = "failed_of",
            conflicts_with = "failed",
            allow_hyphen_values = true,
            value_parser = crate::sweep_best::parse_first
        )]
        first: Option<(String, f64)>,
        /// With --first: print the parameter's value where a straight line
        /// from the row before meets the output's value, instead of the row
        /// (as CSV; --json gives both); with --best: where the parabola
        /// through the row and the two beside it is least or greatest, and
        /// the output there; one parameter must vary
        #[arg(long, requires = "picked")]
        between: bool,
        /// With --best or --first: one row for each value of this parameter
        /// column
        #[arg(long, value_name = "PARAMETER", requires = "picked")]
        per: Option<String>,
        /// Solve each geometry's states in batches with a shared setup
        /// (equal to round-off) instead of each alone; overrides the
        /// file's fast key. Where the run case trims, or with section
        /// polars, every point is trimmed exactly and the sensitivities
        /// alone are fast
        #[arg(long, conflicts_with = "exact")]
        fast: bool,
        /// Solve each state alone (bit for bit volar solve's); overrides
        /// the file's fast key
        #[arg(long)]
        exact: bool,
        /// Print the points solved so far on stderr as the sweep runs
        #[arg(long)]
        progress: bool,
        /// Write the CSV into this file instead of the sweep file's csv
        /// key or standard output
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Also write the results as a Parquet file (one column per CSV
        /// column, null outputs in failed rows, an error column)
        #[arg(long, value_name = "FILE", value_parser = file_to_write())]
        parquet: Option<PathBuf>,
        /// Replace an existing output file
        #[arg(long)]
        force: bool,
        /// Leave out the summary on stderr (errors are still printed)
        #[arg(long)]
        no_summary: bool,
        /// Leave out the .avl and .run files' warnings on stderr (errors
        /// are still printed)
        #[arg(short, long, conflicts_with_all = ["summary", "dry_run", "failed_parameters"])]
        quiet: bool,
        /// Check the sweep file and print its points (a CSV of the
        /// parameters) and the files it reads, without solving
        #[arg(long, conflicts_with_all = ["summary", "fast", "exact", "progress", "output", "parquet", "force", "no_summary"])]
        dry_run: bool,
        /// Write each geometry of the points as an .avl file (model-1.avl,
        /// ...) into this folder, with its airfoil, mass and run files, so
        /// that AVL opens it, and models.csv naming every point's model,
        /// without solving
        #[arg(long, value_name = "DIR", conflicts_with_all = ["summary", "dry_run", "rerun_failed", "failed_parameters", "sensitivities", "fast", "exact", "progress", "output", "parquet", "no_summary", "json", "quiet"], value_parser = file_to_write())]
        models: Option<PathBuf>,
        /// Solve again only the failed rows of a CSV this sweep file wrote
        /// and write the whole table with those rows replaced (to --output,
        /// the csv key with --force, or standard output); - reads the CSV
        /// from standard input
        #[arg(long, value_name = "CSV", conflicts_with_all = ["summary", "dry_run"])]
        rerun_failed: Option<PathBuf>,
        /// Print the failed points of a CSV this sweep file wrote as
        /// `[[parameter]]` tables (zip value lists) to paste into a sweep
        /// file, without solving; - reads the CSV from standard input
        #[arg(long, value_name = "CSV", conflicts_with_all = ["summary", "dry_run", "rerun_failed", "fast", "exact", "progress", "output", "parquet", "force", "no_summary", "json"])]
        failed_parameters: Option<PathBuf>,
        /// Instead of running the sweep, print how the base run case's
        /// outputs change with these model paths (WING.section2.chord),
        /// as CSV: each path's value and step, then every output's
        /// derivative and its error bound. A case that trims is trimmed
        /// again on each side, and its trimmed variables follow. The word
        /// all takes every path of the model, and shape those that change
        /// the airplane's shape (not the references, spacings or gains).
        /// A path that moves few of the vortices is solved from the
        /// unedited model's factors, equal to round-off; --exact, or
        /// fast = false in the file, solves every one anew
        #[arg(long, value_name = "PATH,...", value_delimiter = ',', conflicts_with_all = ["summary", "dry_run", "rerun_failed", "failed_parameters", "progress", "parquet", "no_summary"])]
        sensitivities: Vec<String>,
        /// With --sensitivities: halve each path's step until every error
        /// bound is within this fraction of its output (at most 8 times);
        /// without it the file's sensitivity_tol, or 1e-6
        #[arg(long, value_name = "TOL", value_parser = positive, requires = "sensitivities")]
        tol: Option<f64>,
        /// With --sensitivities: print only these outputs' derivatives and
        /// bounds, in this order
        #[arg(
            long,
            value_name = "NAME,...",
            value_delimiter = ',',
            requires = "sensitivities"
        )]
        columns: Vec<String>,
        /// With --sensitivities: the paths by how much this output changes
        /// for the same relative change of each path's value, the
        /// strongest first; a path at zero and one that failed come last
        #[arg(long, value_name = "NAME", requires = "sensitivities")]
        sort: Option<String>,
        /// With --sort: print only the N strongest paths
        #[arg(long, value_name = "N", requires = "sort")]
        top: Option<std::num::NonZeroUsize>,
        /// With --sensitivities: each derivative and bound also at twice
        /// the model's vortex counts, beside the one at its own; where the
        /// two differ much, the number is the mesh's more than the
        /// airplane's (a surface with more than 25 vortices along the chord,
        /// or 250 strips, is refused)
        #[arg(long, requires = "sensitivities")]
        doubled: bool,
    },
    /// Feed an AVL keystroke file (what one types after starting avl
    /// FILE) through VOLAR's replays of AVL's OPER and MODE menus and print
    /// their terminal text (a VOLAR addition); a command VOLAR does not
    /// replay stops it with exit code 2
    ///
    /// The mass file is the one beside the .avl file; the keystrokes' MASS
    /// command reads another, as in AVL (there is no --mass here).
    /// LOAD reads another .avl file and keeps the run cases and the mass
    /// file. A line the main menu has no command for is answered as AVL
    /// does, and a note on stderr gives the first one's number: a blank
    /// line too many in a menu sends the rest of the file there.
    Replay {
        /// The .avl file (with the .run and .mass files beside it). Without
        /// a .run file, or with one that reads no run case, the replay
        /// starts from AVL's default run case, which takes the mass file's
        /// mass, inertia, gravity and density
        file: PathBuf,
        /// The keystroke file: oper and mode enter those menus, quit ends;
        /// - reads standard input
        keys: PathBuf,
        /// Name the files the menus save and read (OPER's S, F, W and
        /// listings to files, MODE's D, W and S) from this folder, made if
        /// missing, instead of the current one
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
        /// Take the section polars of FILE into the forces of OPER's X and
        /// XX and of MODE from the start, as if the keystrokes had turned the
        /// O menu's PO switch on (VOLAR's own), and read them from FILE instead
        /// of NAME.polars beside the .avl file
        #[arg(long, value_name = "FILE", conflicts_with = "check", value_parser = named_file())]
        polars: Option<PathBuf>,
        /// Compare the text with AVL's terminal log of the same keystrokes
        /// (from its first top-level prompt; from its first line with
        /// --start-up) and report the first difference (exit code 1)
        #[arg(long, value_name = "LOG")]
        check: Option<PathBuf>,
        /// Print AVL's own start-up text first: its banner, what it says as
        /// it loads the .avl, .mass and .run files, and its top-level menu.
        /// Where AVL stops at a limit VOLAR does not have, or writes past
        /// its arrays, this stops with exit code 2
        #[arg(long)]
        start_up: bool,
        /// With --check: let a line differ in round-off numbers (below 1e-9
        /// on both sides, one unit in AVL's last printed digit, or 15-digit
        /// numbers within 1e-12 relative); everything else stays exact
        #[arg(long, requires = "check")]
        round_off: bool,
        /// With --check: let the numbers of MODE's eigenvector lines (the
        /// four lines after each "mode N:" line) differ, since an
        /// eigenvector's scale and sign are not unique; their labels stay
        /// exact. Eigenvalue lines stay exact, so two real modes listed in
        /// the other order (bd2 and bdc's later run cases) still differ
        #[arg(long, requires = "check")]
        skip_mode_shapes: bool,
        /// With --check: print the verdict as one JSON object on standard
        /// output instead of the menus' text (docs/schema/replay.schema.json)
        #[arg(long, requires = "check")]
        json: bool,
        /// Print the commands (keystroke lines) read so far on stderr as
        /// the replay runs, a line for each whole percent
        #[arg(long)]
        progress: bool,
    },
    /// Write a NACA 4- or 5-digit airfoil's coordinates, for an AFILE line
    /// of a .avl file (AVL's own NACA line knows 4 digits only) (a VOLAR
    /// addition)
    Airfoil {
        /// The section's digits: 2412, 23012, or 23112 (reflexed)
        #[arg(value_name = "DIGITS")]
        designation: String,
        /// Thickness in percent of the chord (above 0, at most 40), in
        /// place of the last two digits', for a section between two
        /// numbered ones
        #[arg(long, value_name = "PERCENT", value_parser = finite, allow_negative_numbers = true)]
        thickness: Option<f64>,
        /// Write the coordinates into this file instead of standard output
        #[arg(short, long, value_name = "FILE", value_parser = file_to_write())]
        output: Option<PathBuf>,
        /// Points on each of the upper and lower surfaces, cosine-spaced
        /// (2 to 150: AVL reads at most 300 in all)
        #[arg(long, value_name = "N", default_value_t = 100,
              value_parser = clap::value_parser!(u16).range(2..=150))]
        points: u16,
        /// Close the trailing edge; the published sections are open there,
        /// by 0.25 % of the chord for a 12 % section
        #[arg(long)]
        closed_te: bool,
        /// Replace an existing output file
        #[arg(long, requires = "output")]
        force: bool,
    },
    /// Print a completion script for a shell: volar's subcommands, options and
    /// their values, and the controls, design variables, surfaces, run
    /// cases and sweep columns of the files on the line (docs/cli-recipes.md
    /// has the lines that install it)
    Completions {
        /// The shell: bash, elvish, fish, powershell or zsh
        shell: clap_complete::Shell,
    },
}

/// One of AVL's listing commands by its lower-case name, for
/// `volar solve --listing` (T748).
fn listing_arg() -> impl clap::builder::TypedValueParser<Value = volar_aero::Listing> {
    use clap::builder::TypedValueParser;
    clap::builder::PossibleValuesParser::new(volar_aero::Listing::ALL.map(|l| l.command())).map(
        |name| {
            volar_aero::Listing::ALL
                .into_iter()
                .find(|l| l.command() == name)
                .expect("a possible value")
        },
    )
}

/// A finite number, for `volar solve --alpha`, `--beta` and `--mach`.
/// `UPSTREAM:DOWNSTREAM` surface names for `volar derivs --lag-pairs`.
fn lag_pair(s: &str) -> Result<(String, String), String> {
    match s.split_once(':') {
        Some((a, b)) if !a.is_empty() && !b.is_empty() && !b.contains(':') => {
            Ok((a.to_string(), b.to_string()))
        }
        _ => Err("must be UPSTREAM:DOWNSTREAM surface names".into()),
    }
}

fn finite(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err("must be a finite number".into()),
    }
}

/// T3589: a file that a command reads by its name. `-` alone is refused: only
/// the commands that need nothing beside one file read standard input.
fn named_file() -> impl clap::builder::TypedValueParser<Value = PathBuf> {
    clap::builder::TypedValueParser::try_map(clap::builder::PathBufValueParser::new(), |path| {
        if crate::input::is_stdin(&path) {
            Err("this needs a file's name (./- is a file named -); \
                 volar check, fmt, mass, replay and runcases read standard input")
        } else {
            Ok(path)
        }
    })
}

/// T3584: a file or a folder that an option writes. `-` alone is refused:
/// other programs mean standard output with it, and it would become a file
/// of that name, which `./-` still names.
fn file_to_write() -> impl clap::builder::TypedValueParser<Value = PathBuf> {
    clap::builder::TypedValueParser::try_map(clap::builder::PathBufValueParser::new(), |path| {
        if crate::input::is_stdin(&path) {
            Err("this option writes a file, never standard output (./- is a file named -)")
        } else {
            Ok(path)
        }
    })
}

/// `FROM:TO:COUNT`: `COUNT` evenly spaced values from `FROM` to `TO`
/// (both included), for `volar locus`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sweep {
    /// The first value.
    pub from: f64,
    /// The last value.
    pub to: f64,
    /// How many values, 2 or more.
    pub count: usize,
}

impl Sweep {
    /// The values: `from + (to - from) k / (count - 1)` for `k` from 0,
    /// the last one exactly `to`.
    #[must_use]
    pub fn values(&self) -> Vec<f64> {
        #[allow(clippy::cast_precision_loss)]
        let last = (self.count - 1) as f64;
        (0..self.count)
            .map(|k| {
                if k + 1 == self.count {
                    self.to
                } else {
                    #[allow(clippy::cast_precision_loss)]
                    let f = k as f64 / last;
                    self.from + (self.to - self.from) * f
                }
            })
            .collect()
    }
}

/// Parses `FROM:TO:COUNT` (see [`Sweep`]).
///
/// # Errors
/// The message when it is not three fields, a field is not a finite
/// number, or the count is not a whole number from 2 up.
pub fn sweep_arg(s: &str) -> Result<Sweep, String> {
    let parts: Vec<&str> = s.split(':').collect();
    let [from, to, count] = parts[..] else {
        return Err("must be FROM:TO:COUNT, such as 10:30:21".into());
    };
    let num = |x: &str| {
        finite(x).map_err(|_| format!("must be FROM:TO:COUNT: {x:?} is not a finite number"))
    };
    let (from, to) = (num(from)?, num(to)?);
    let count = at_least::<2>(count).map_err(|_| {
        format!("must be FROM:TO:COUNT: the count {count:?} must be a whole number from 2 up")
    })?;
    Ok(Sweep { from, to, count })
}

/// `volar stall --alpha`'s angles, in the order given.
#[derive(Debug, Clone, PartialEq)]
pub struct AngleList(pub Vec<f64>);

/// Numbers and ranges `FROM:TO:COUNT`, comma-separated, for `volar stall
/// --alpha` (T2712).
fn angles_arg(s: &str) -> Result<AngleList, String> {
    let mut out = Vec::new();
    for item in s.split(',') {
        if item.contains(':') {
            out.extend(sweep_arg(item)?.values());
        } else {
            out.push(finite(item).map_err(|_| {
                format!("{item:?} is neither a finite number nor a range FROM:TO:COUNT")
            })?);
        }
    }
    Ok(AngleList(out))
}

/// Speeds above zero, as [`angles_arg`] takes its numbers, for `volar stall
/// --at-speed` (T3788).
fn speeds_arg(s: &str) -> Result<AngleList, String> {
    let speeds = angles_arg(s)?;
    match speeds.0.iter().find(|v| **v <= 0.0) {
        Some(v) => Err(format!("{v}: a speed must be above zero")),
        None => Ok(speeds),
    }
}

/// `volar bode --frequency`'s frequencies (rad/s), in the order given.
#[derive(Debug, Clone, PartialEq)]
pub struct FrequencyList(pub Vec<f64>);

/// Numbers above zero and ranges `FROM:TO:COUNT` of them, evenly spaced in
/// log, comma-separated, for `volar bode --frequency` (T3054).
fn frequencies_arg(s: &str) -> Result<FrequencyList, String> {
    let above = |w: f64, item: &str| match w > 0.0 {
        true => Ok(w),
        false => Err(format!("{item}: a frequency must be above zero")),
    };
    let mut out = Vec::new();
    for item in s.split(',') {
        if item.contains(':') {
            let range = sweep_arg(item)?;
            let (from, to) = (above(range.from, item)?, above(range.to, item)?);
            out.extend(volar_dyn::response::log_frequencies(from, to, range.count));
        } else {
            let w = finite(item).map_err(|_| {
                format!("{item:?} is neither a finite number nor a range FROM:TO:COUNT")
            })?;
            out.push(above(w, item)?);
        }
    }
    Ok(FrequencyList(out))
}

/// `NAME=DEG`, or `NAME=` and a list as `--alpha`'s, for `volar stall
/// --control` (T3049).
fn control_list_arg(s: &str) -> Result<(String, AngleList), String> {
    if let Some((name, list)) = s.rsplit_once('=')
        && !name.is_empty()
        && list.contains([',', ':'])
    {
        return match angles_arg(list) {
            Ok(list) => Ok((name.to_string(), list)),
            Err(e) => Err(format!("must be NAME=DEG or NAME=LIST: {e}")),
        };
    }
    control_arg(s).map(|(name, deg)| (name, AngleList(vec![deg])))
}

/// `VAR=FROM:TO:COUNT`, for `volar grid --vary` (T950).
fn vary_arg(s: &str) -> Result<(String, Sweep), String> {
    let Some((name, range)) = s.split_once('=') else {
        return Err("must be VAR=FROM:TO:COUNT, such as alpha=0:10:11".into());
    };
    if name.is_empty() {
        return Err("must be VAR=FROM:TO:COUNT: the variable name is missing".into());
    }
    sweep_arg(range)
        .map(|r| (name.to_string(), r))
        .map_err(|e| {
            e.replace(
                "must be FROM:TO:COUNT, such as 10:30:21",
                "must be VAR=FROM:TO:COUNT, such as alpha=0:10:11",
            )
            .replace("must be FROM:TO:COUNT:", "must be VAR=FROM:TO:COUNT:")
        })
}

/// `NAME=VAL`, for `--design` (T917).
fn design_arg(s: &str) -> Result<(String, f64), String> {
    let Some((name, value)) = s.rsplit_once('=') else {
        return Err("must be NAME=VAL (a design variable name and its value)".into());
    };
    if name.is_empty() {
        return Err("must be NAME=VAL: the design variable name is missing".into());
    }
    finite(value)
        .map(|v| (name.to_string(), v))
        .map_err(|_| format!("must be NAME=VAL: {value:?} is not a finite number"))
}

/// The index of the state of this name among SYSMAT's twelve.
fn state_index(name: &str) -> Option<usize> {
    let names = &volar_dyn::response::CSV_HEADER[1..];
    names.iter().position(|n| *n == name)
}

/// `STATE=GAIN`, for `volar bode --loop` (T3169): the state's index and the
/// gain, not zero.
fn loop_arg(s: &str) -> Result<(usize, f64), String> {
    let Some((name, gain)) = s.split_once('=') else {
        return Err("must be STATE=GAIN, such as q=-0.5".into());
    };
    let Some(state) = state_index(name) else {
        return Err(format!(
            "must be STATE=GAIN: {name:?} is none of {}",
            volar_dyn::response::CSV_HEADER[1..].join(", ")
        ));
    };
    match finite(gain) {
        Ok(k) if k != 0.0 => Ok((state, k)),
        Ok(_) => Err("must be STATE=GAIN: a gain of zero makes no loop".into()),
        Err(_) => Err(format!(
            "must be STATE=GAIN: {gain:?} is not a finite number"
        )),
    }
}

/// `CONTROL:STATE=GAIN`, for `volar response --damper` (T3355): the control's
/// name, the state's index and the gain, which may be zero.
fn damper_arg(s: &str) -> Result<(String, usize, f64), String> {
    let parts = s
        .rsplit_once('=')
        .and_then(|(at, gain)| at.rsplit_once(':').map(|(name, state)| (name, state, gain)));
    let Some((control, name, gain)) = parts else {
        return Err("must be CONTROL:STATE=GAIN, such as rudder:r=-20".into());
    };
    if control.is_empty() {
        return Err("must be CONTROL:STATE=GAIN: the control's name is missing".into());
    }
    let Some(state) = state_index(name) else {
        return Err(format!(
            "must be CONTROL:STATE=GAIN: {name:?} is none of {}",
            volar_dyn::response::CSV_HEADER[1..].join(", ")
        ));
    };
    match finite(gain) {
        Ok(k) => Ok((control.to_string(), state, k)),
        Err(_) => Err(format!(
            "must be CONTROL:STATE=GAIN: {gain:?} is not a finite number"
        )),
    }
}

/// `STATE=FROM:TO:COUNT`, for `volar locus --loop` (T3174): the state's index
/// and the gains.
fn loop_sweep_arg(s: &str) -> Result<(usize, Sweep), String> {
    let Some((name, gains)) = s.split_once('=') else {
        return Err("must be STATE=FROM:TO:COUNT, such as q=-1:0:11".into());
    };
    let Some(state) = state_index(name) else {
        return Err(format!(
            "must be STATE=FROM:TO:COUNT: {name:?} is none of {}",
            volar_dyn::response::CSV_HEADER[1..].join(", ")
        ));
    };
    Ok((state, sweep_arg(gains)?))
}

/// A finite number above zero, for `volar response`'s times.
/// A flight-phase category and aircraft class (`volar modes --levels`,
/// T1613).
pub type Levels = (volar_dyn::hq::Category, volar_dyn::hq::AircraftClass);

/// Parses `--margins FROM,TO` (T3126): two finite scales that differ.
///
/// # Errors
/// The message clap prints for anything else.
pub fn scale_range(s: &str) -> Result<(f64, f64), String> {
    let number = |t: &str| t.trim().parse::<f64>().ok().filter(|x| x.is_finite());
    let ends = s.split_once(',').map(|(a, b)| (number(a), number(b)));
    match ends {
        Some((Some(from), Some(to))) if from != to => Ok((from, to)),
        _ => Err(format!(
            "expected FROM,TO, two different scales such as 1,3, not `{s}`"
        )),
    }
}

/// Parses `--levels CAT,CLASS` (T1613): `A`, `B` or `C`, a comma, then
/// `I`, `IIL`, `IIC`, `III` or `IV` (`II-L` and `II-C` too, as the JSON
/// writes them).
///
/// # Errors
/// The message clap prints for anything else.
pub fn levels(s: &str) -> Result<Levels, String> {
    use volar_dyn::hq::{AircraftClass as K, Category as C};
    let bad = || {
        format!(
            "expected CAT,CLASS such as A,IIL (CAT A, B or C; CLASS I, IIL, IIC, III or IV), not `{s}`"
        )
    };
    let (cat, class) = s.split_once(',').ok_or_else(bad)?;
    let cat = match cat.trim() {
        "A" => C::A,
        "B" => C::B,
        "C" => C::C,
        _ => return Err(bad()),
    };
    let class = match class.trim() {
        "I" => K::I,
        "IIL" | "II-L" => K::IIL,
        "IIC" | "II-C" => K::IIC,
        "III" => K::III,
        "IV" => K::IV,
        _ => return Err(bad()),
    };
    Ok((cat, class))
}

fn positive(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => Ok(v),
        _ => Err("must be a finite number above zero".into()),
    }
}

/// A drag coefficient, for `volar stall --other-drag`.
fn drag(s: &str) -> Result<f64, String> {
    let cd = finite(s).ok().filter(|cd| *cd >= 0.0);
    cd.ok_or_else(|| "must be a finite number of zero or more".into())
}

/// A finite number of zero or more, for `volar loads --q`: what
/// `volar_aero::loads::scaled` accepts, with its message.
fn dynamic_pressure(s: &str) -> Result<f64, String> {
    let q = s
        .parse::<f64>()
        .map_err(|_| format!("{s:?} is not a number"))?;
    if q.is_finite() && q >= 0.0 {
        Ok(q)
    } else {
        Err(volar_aero::loads::ScaleError::DynamicPressure(q).to_string())
    }
}

/// `NAME=DEG`, for `volar solve --control`.
fn control_arg(s: &str) -> Result<(String, f64), String> {
    let Some((name, deg)) = s.rsplit_once('=') else {
        return Err("must be NAME=DEG (a control name and a deflection in degrees)".into());
    };
    if name.is_empty() {
        return Err("must be NAME=DEG: the control name is missing".into());
    }
    finite(deg)
        .map(|d| (name.to_string(), d))
        .map_err(|_| format!("must be NAME=DEG: {deg:?} is not a finite number"))
}

/// `volar solve --help`'s examples (task T911), each run by a test.
const SOLVE_EXAMPLES: &str = "Examples:\n  volar solve vanilla.avl\n      Trim run case 1 of vanilla.avl (vanilla.run beside it) and print AVL's total forces\n  volar solve vanilla.avl --case all --surfaces\n      Every run case, each with the forces of each surface\n  volar solve b737.avl --alpha 4 --control elevator=-2\n      Run case 1 at alpha 4 degrees and elevator -2 degrees, without trim\n  volar solve vanilla.avl --case 2-4 --json --output vanilla.json\n      Run cases 2 to 4 as JSON, written to vanilla.json\n  volar solve plane.avl --mrf plane-mrf\n      Also write AVL's machine-readable files into the folder plane-mrf\n";

/// `volar derivs --help`'s examples (task T911), each run by a test.
const DERIVS_EXAMPLES: &str = "Examples:\n  volar derivs vanilla.avl\n      The stability-axis derivatives (ST) of run case 1\n  volar derivs vanilla.avl --body --case 2,3\n      The body-axis derivatives (SB) of run cases 2 and 3\n  volar derivs test.avl --json\n      The derivatives as JSON\n";

/// `volar hinge --help`'s examples (task T911), each run by a test.
const HINGE_EXAMPLES: &str = "Examples:\n  volar hinge b737.avl\n      The control hinge moments (HM) of run case 1\n  volar hinge vanilla.avl --case all --mrf hinges.txt\n      Every run case's, also into AVL's machine-readable file hinges.txt\n";

/// `volar shear --help`'s examples (task T911), each run by a test.
const SHEAR_EXAMPLES: &str = "Examples:\n  volar shear test.avl\n      The shear force and bending moment along each surface (VM)\n  volar shear vanilla.avl --case 3 --json\n      Run case 3's as JSON\n";

/// `volar trim --help`'s examples (task T911), each run by a test.
const TRIM_EXAMPLES: &str = "Examples:\n  volar trim plane.avl\n      Trim run case 1 of plane.avl with its Newton steps\n  volar trim bd.avl --case 2 --max-iterations 10\n      Run case 2, giving up after 10 Newton steps\n  volar trim vanilla.avl --case all --mrf trimmed\n      Every run case, also writing AVL's machine-readable files into trimmed\n";

/// The examples of a subcommand's `--help` (task T911): each
/// `(command line, what it does)` of its "Examples:" text, where a
/// command line is indented by 2 and its description by 6.
pub fn examples(cmd: &clap::Command) -> Vec<(String, String)> {
    let Some(text) = cmd.get_after_help() else {
        return Vec::new();
    };
    let text = text.to_string();
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines().skip_while(|l| *l != "Examples:").skip(1) {
        if let Some(d) = line.strip_prefix("      ") {
            let last = out.last_mut().expect("a description after a command");
            if !last.1.is_empty() {
                last.1.push(' ');
            }
            last.1.push_str(d.trim());
        } else if let Some(c) = line.strip_prefix("  ") {
            out.push((c.to_string(), String::new()));
        }
    }
    out
}

/// `volar solve --case` (tasks T350, T704, T907).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaseArg {
    /// One run case, from 1.
    One(usize),
    /// Every run case, in order.
    All,
    /// A list of cases and ranges (`1,3`, `2-4`), in the order given.
    List(Vec<usize>),
}

/// `all`, a whole number from 1 up, or a comma-separated list of such
/// numbers and ranges `A-B` with A <= B, for `volar solve --case`.
fn case_arg(s: &str) -> Result<CaseArg, String> {
    if s == "all" {
        return Ok(CaseArg::All);
    }
    if !s.contains([',', '-']) {
        return at_least::<1>(s).map(CaseArg::One).map_err(|_| {
            "must be a whole number from 1 up, all, or a list such as 1,3 or 2-4".into()
        });
    }
    let number = |t: &str| {
        at_least::<1>(t).map_err(|_| {
            format!("{t:?} is not a run case number: must be a whole number from 1 up")
        })
    };
    let mut cases = Vec::new();
    for item in s.split(',') {
        if item.is_empty() {
            return Err(format!("the list {s:?} has an empty item"));
        }
        let (a, b) = item.split_once('-').unwrap_or((item, item));
        let (a, b) = (number(a)?, number(b)?);
        if a > b {
            return Err(format!("the range {item} goes down (write {b}-{a})"));
        }
        cases.extend(a..=b);
    }
    Ok(CaseArg::List(cases))
}

/// `volar polars --strips` (task T1177): strip numbers from 1, in the order
/// given (one value, so clap keeps the list whole).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripList(pub Vec<usize>);

/// A whole number from 1 up or a comma-separated list of such numbers and
/// ranges `A-B` with A <= B, for `volar polars --strips` (task T1177): the
/// strips in the order given.
fn strips_arg(s: &str) -> Result<StripList, String> {
    if s == "all" {
        return Err("must be strip numbers from 1 up, such as 3 or 1-3,7".into());
    }
    match case_arg(s) {
        Ok(CaseArg::One(k)) => Ok(StripList(vec![k])),
        Ok(CaseArg::List(ks)) => Ok(StripList(ks)),
        Ok(CaseArg::All) => unreachable!("refused above"),
        Err(e) => Err(e.replace("run case number", "strip number").replace(
            "from 1 up, all, or a list such as 1,3 or 2-4",
            "from 1 up, or a list such as 1-3,7",
        )),
    }
}

/// `volar derivs --lag` (task T1315).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum LagAxis {
    // Plain comments: see `Format`.
    // The lag in x, as in Etkin's tail-lag model.
    #[default]
    X,
    // The lag along the freestream (lag_distances_along/_toward).
    Along,
}

/// `volar modes --order` (task T1302).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum ModeOrder {
    // Plain comments: see `Format`.
    // By real part, then imaginary part from the top.
    #[default]
    Real,
    // EISPACK RG's order (volar_dyn::eigen::eigenmodes_rg_order).
    Eispack,
}

/// `volar pressures --format` (task T2799).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum PressureFormat {
    // Plain comments: see `Format`.
    // One row per vortex element.
    Csv,
    // AVL's cpoml.dat, its two pressures swapped as there.
    Avl,
    // VTK legacy PolyData for ParaView (task T2800).
    Vtk,
}

/// `volar stl --format` (task T669).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    // Plain comments, not doc comments: clap would show a help line per
    // value and switch `--help` to its long layout.
    // STL: binary, or ASCII with `--ascii`.
    Stl,
    // Wavefront OBJ: shared corners, a group per solid.
    Obj,
    // VTK legacy PolyData: shared points, a `solid_id` per cell.
    Vtk,
}

impl Format {
    /// The file extension, which is also the format's name on the command
    /// line.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Stl => "stl",
            Format::Obj => "obj",
            Format::Vtk => "vtk",
        }
    }

    /// The format's name in messages: STL, OBJ or VTK.
    pub fn label(self) -> &'static str {
        match self {
            Format::Stl => "STL",
            Format::Obj => "OBJ",
            Format::Vtk => "VTK",
        }
    }
}

/// `volar stl --scale`: a factor, or metres from the `.mass` file's `Lunit`
/// (task T636).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scale {
    /// Multiply every coordinate by this positive number.
    Factor(f64),
    /// Convert to metres with the `.mass` file's `Lunit`.
    Metres,
}

/// A finite number from 0 up, for `--sharp-te`.
fn fraction(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(f) if f.is_finite() && f >= 0.0 => Ok(f),
        _ => Err("must be a finite number from 0 up (a fraction of the chord)".into()),
    }
}

/// A number above 0 and at most 1, for `--flat-thickness`.
fn flat_thickness(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(t) if t > 0.0 && t <= 1.0 => Ok(t),
        _ => Err("must be a number above 0 and at most 1 (a fraction of the chord)".into()),
    }
}

/// A finite number from 0 up, for `volar diff-mrf --tol`.
fn tolerance(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(t) if t.is_finite() && t >= 0.0 => Ok(t),
        _ => Err("must be a finite number from 0 up".into()),
    }
}

/// `m`, or a positive finite number, for `--scale`.
fn scale(s: &str) -> Result<Scale, String> {
    if s == "m" {
        return Ok(Scale::Metres);
    }
    match s.parse::<f64>() {
        Ok(k) if k.is_finite() && k > 0.0 => Ok(Scale::Factor(k)),
        _ => Err("must be a positive number, or m for metres from the .mass file's Lunit".into()),
    }
}

/// A whole number from `MIN` up, for a count option.
fn at_least<const MIN: usize>(s: &str) -> Result<usize, String> {
    match s.parse::<usize>() {
        Ok(n) if n >= MIN => Ok(n),
        _ => Err(format!("must be a whole number from {MIN} up")),
    }
}

impl Command {
    /// `--mass FILE` (T1671): the `.mass` file a command reads instead of
    /// the one beside its `.avl` file, if it was given.
    #[must_use]
    pub fn mass_file(&self) -> Option<&PathBuf> {
        match self {
            Self::Solve { mass, .. }
            | Self::Derivs { mass, .. }
            | Self::Hinge { mass, .. }
            | Self::Modes { mass, .. }
            | Self::Trim { mass, .. }
            | Self::Shear { mass, .. }
            | Self::Loads { mass, .. }
            | Self::Survey { mass, .. }
            | Self::Pressures { mass, .. }
            | Self::Grid { mass, .. }
            | Self::Polars { mass, .. }
            | Self::Stall { mass, .. }
            | Self::Response { mass, .. }
            | Self::Bode { mass, .. } => mass.as_ref(),
            // `--mass` sweeps the mass there (T3140).
            Self::Locus { mass_file, .. } => mass_file.as_ref(),
            _ => None,
        }
    }

    /// For a subcommand not implemented yet: its name and the task that will
    /// implement it.
    pub fn pending_task(&self) -> Option<(&'static str, &'static str)> {
        match self {
            Command::Check { .. }
            | Command::Mass { .. }
            | Command::Fmt { .. }
            | Command::Stl { .. }
            | Command::Runcases { .. }
            | Command::DiffMrf { .. }
            | Command::Solve { .. }
            | Command::Derivs { .. }
            | Command::Hinge { .. }
            | Command::Shear { .. }
            | Command::Completions { .. }
            | Command::Response { .. }
            | Command::Bode { .. }
            | Command::Run { .. }
            | Command::Loads { .. }
            | Command::Survey { .. }
            | Command::Pressures { .. }
            | Command::Locus { .. }
            | Command::Polars { .. }
            | Command::Stall { .. }
            | Command::Grid { .. }
            | Command::Sweep { .. }
            | Command::Replay { .. }
            | Command::Trim { .. }
            | Command::Modes { .. }
            | Command::Airfoil { .. }
            | Command::Compare { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        // Building the whole command tree overflowed the test thread's
        // 2 MiB stack in debug builds (CI on #708); `volar` itself runs on
        // a 64 MiB thread (main.rs), so check it on one too.
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(|| Cli::command().debug_assert())
            .expect("spawn the check thread")
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e));
    }

    #[test]
    fn version_names_avl_and_the_license() {
        let lines: Vec<&str> = LONG_VERSION.lines().collect();
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], env!("CARGO_PKG_VERSION"));
        assert_eq!(
            lines[1],
            "Rust port of AVL 3.52 (Mark Drela and Harold Youngren, MIT)"
        );
        assert_eq!(
            lines[2],
            "License GPL-3.0-or-later: GNU GPL version 3 or later <https://gnu.org/licenses/gpl.html>."
        );
    }

    /// The AVL version named is the pinned reference source's own.
    #[test]
    fn avl_version_is_the_reference_sources() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let avl = std::fs::read_to_string(root.join(concat!(
            "reference/avl-",
            avl_version!(),
            "/src/avl.f"
        )))
        .unwrap();
        let set: Vec<&str> = avl
            .lines()
            .filter(|l| l.trim_start().starts_with("VERSION ="))
            .collect();
        assert_eq!(set, [concat!("      VERSION = ", avl_version!())]);
    }

    #[test]
    fn pending_subcommands_name_their_task() {
        let names: Vec<String> = Cli::command()
            .get_subcommands()
            .map(|c| c.get_name().to_string())
            .collect();
        assert_eq!(
            names,
            [
                "check",
                "mass",
                "fmt",
                "runcases",
                "stl",
                "diff-mrf",
                "compare",
                "solve",
                "derivs",
                "hinge",
                "modes",
                "trim",
                "shear",
                "run",
                "loads",
                "survey",
                "pressures",
                "grid",
                "response",
                "bode",
                "locus",
                "polars",
                "stall",
                "sweep",
                "replay",
                "airfoil",
                "completions"
            ]
        );
        let cli = Cli::try_parse_from(["volar", "diff-mrf", "a", "b"]).unwrap();
        assert_eq!(cli.command.pending_task(), None);
        assert!(matches!(cli.command, Command::DiffMrf { tol, .. } if tol == 1e-6));
        let cli = Cli::try_parse_from(["volar", "solve", "a.avl"]).unwrap();
        assert_eq!(cli.command.pending_task(), None);
        assert!(matches!(
            cli.command,
            Command::Solve {
                case: CaseArg::One(1),
                ..
            }
        ));
        let cli = Cli::try_parse_from(["volar", "solve", "a.avl", "--case", "all"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Solve {
                case: CaseArg::All,
                ..
            }
        ));
        // T907: lists and ranges, in the order given.
        let cli = Cli::try_parse_from(["volar", "trim", "a.avl", "--case", "5,2-3,1"]).unwrap();
        let Command::Trim { case, .. } = cli.command else {
            panic!("not trim")
        };
        assert_eq!(case, CaseArg::List(vec![5, 2, 3, 1]));
        assert_eq!(case_arg("3-3"), Ok(CaseArg::List(vec![3])));
        assert_eq!(case_arg("7"), Ok(CaseArg::One(7)));
        for bad in [
            "", "0", "-1", "1-", "-", ",", "1,", "3-2", "1-2-3", "1.5", "all,1",
        ] {
            assert!(case_arg(bad).is_err(), "{bad:?}");
        }
        let cli = Cli::try_parse_from([
            "volar",
            "solve",
            "a.avl",
            "--alpha",
            "-2.5",
            "--control",
            "flap=3",
            "--control",
            "a=b=-1",
        ])
        .unwrap();
        let Command::Solve {
            alpha, controls, ..
        } = cli.command
        else {
            panic!()
        };
        assert_eq!(alpha, Some(-2.5));
        assert_eq!(
            controls,
            [("flap".to_string(), 3.0), ("a=b".to_string(), -1.0)]
        );
        let cli = Cli::try_parse_from(["volar", "fmt", "a.avl", "--check"]).unwrap();
        assert_eq!(cli.command.pending_task(), None);
        let cli = Cli::try_parse_from(["volar", "stl", "a.avl", "-o", "a.stl"]).unwrap();
        assert_eq!(cli.command.pending_task(), None);
        let cli = Cli::try_parse_from(["volar", "mass", "a.mass"]).unwrap();
        assert_eq!(cli.command.pending_task(), None);
        let cli = Cli::try_parse_from(["volar", "check", "a.avl"]).unwrap();
        assert_eq!(cli.command.pending_task(), None);
    }

    #[test]
    fn check_takes_json_before_or_after_the_file() {
        for args in [
            ["volar", "check", "--json", "a.avl"],
            ["volar", "check", "a.avl", "--json"],
        ] {
            let cli = Cli::try_parse_from(args).unwrap();
            assert!(matches!(cli.command, Command::Check { json: true, .. }));
        }
        let cli = Cli::try_parse_from(["volar", "check", "a.avl"]).unwrap();
        assert!(matches!(cli.command, Command::Check { json: false, .. }));
        assert!(Cli::try_parse_from(["volar", "check", "--json"]).is_err());
        // T296: `volar mass` takes --json too.
        for args in [
            ["volar", "mass", "--json", "a.mass"],
            ["volar", "mass", "a.mass", "--json"],
        ] {
            let cli = Cli::try_parse_from(args).unwrap();
            assert!(matches!(cli.command, Command::Mass { json: true, .. }));
        }
        let cli = Cli::try_parse_from(["volar", "mass", "a.mass"]).unwrap();
        assert!(matches!(cli.command, Command::Mass { json: false, .. }));
    }

    #[test]
    fn check_controls_flag_alone_and_with_json() {
        for args in [
            ["volar", "check", "--controls", "a.avl"],
            ["volar", "check", "a.avl", "--controls"],
        ] {
            let cli = Cli::try_parse_from(args).unwrap();
            assert!(matches!(
                cli.command,
                Command::Check {
                    controls: true,
                    json: false,
                    ..
                }
            ));
        }
        let cli = Cli::try_parse_from(["volar", "check", "a.avl"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Check {
                controls: false,
                ..
            }
        ));
        let cli = Cli::try_parse_from(["volar", "check", "--controls", "--json", "a.avl"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Check {
                controls: true,
                json: true,
                ..
            }
        ));
        assert!(Cli::try_parse_from(["volar", "mass", "--controls", "a.mass"]).is_err());
    }

    /// T1436: every subcommand with `--polars` (but `volar check`, which
    /// only checks the side file, and `volar stall`, which uses the polars'
    /// lift alone, T2712, and has the other two with its own texts, T2734)
    /// has `--karman-tsien`, `--wave-drag` and
    /// `--kappa` with the shared help texts (T1433-T1435);
    /// `volar polars` (a sweep of the strips' polars, not a solve's) has its
    /// own texts.
    #[test]
    fn polar_commands_share_the_option_help() {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(|| {
                let cli = Cli::command();
                let help = |c: &clap::Command, id: &str| -> Option<String> {
                    c.get_arguments()
                        .find(|a| a.get_long() == Some(id))
                        .map(|a| a.get_help().map(ToString::to_string).unwrap_or_default())
                };
                let mut with = Vec::new();
                let mut side_file_only = Vec::new();
                for c in cli.get_subcommands() {
                    if help(c, "polars").is_none() {
                        continue;
                    }
                    let name = c.get_name();
                    // `volar polars` has its own texts (below).
                    if name == "polars" {
                        continue;
                    }
                    // `volar stall` has no drag to correct (T2734).
                    if name == "stall" {
                        assert_eq!(help(c, "wave-drag"), None);
                        let own = Some(KARMAN_TSIEN_STALL_HELP);
                        assert_eq!(help(c, "karman-tsien").as_deref(), own);
                        assert_eq!(help(c, "kappa").as_deref(), Some(KAPPA_STALL_HELP));
                        continue;
                    }
                    // `volar check --polars` only checks the side file, and
                    // `volar replay --polars` (T3771) takes it as OPER's PO
                    // does, which has no such options.
                    if help(c, "karman-tsien").is_none() {
                        side_file_only.push(name.to_string());
                        continue;
                    }
                    with.push(name.to_string());
                    let wave = if matches!(name, "solve" | "trim") {
                        WAVE_DRAG_SOLVE_HELP
                    } else {
                        WAVE_DRAG_HELP
                    };
                    assert_eq!(help(c, "wave-drag").as_deref(), Some(wave), "{name}");
                    let kappa = if matches!(name, "solve" | "grid" | "trim") {
                        KAPPA_SOLVE_HELP
                    } else {
                        KAPPA_HELP
                    };
                    assert_eq!(help(c, "kappa").as_deref(), Some(kappa), "{name}");
                    assert_eq!(
                        help(c, "karman-tsien").as_deref(),
                        Some(KARMAN_TSIEN_HELP),
                        "{name}"
                    );
                }
                assert_eq!(side_file_only, ["check", "replay"]);
                with.sort();
                assert_eq!(
                    with,
                    [
                        "bode", "derivs", "grid", "hinge", "loads", "locus", "modes", "response",
                        "run", "shear", "solve", "trim"
                    ]
                );
                let polars = cli.find_subcommand("polars").expect("volar polars");
                for id in ["wave-drag", "kappa", "karman-tsien"] {
                    let h = help(polars, id).expect(id);
                    assert!(
                        ![
                            WAVE_DRAG_HELP,
                            WAVE_DRAG_SOLVE_HELP,
                            KAPPA_HELP,
                            KAPPA_SOLVE_HELP,
                            KARMAN_TSIEN_HELP
                        ]
                        .contains(&h.as_str()),
                        "{id}"
                    );
                }
            })
            .expect("spawn the check thread")
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e));
    }
}

/// T1716: why `--mass` is refused on the command line `args` (without the
/// program name), for the commands whose mass file comes from elsewhere:
/// `volar sweep` (the sweep file's mass key) and `volar replay` (the one
/// beside the .avl file, or the keystrokes' MASS command). Checked before
/// clap parses, so the message says where the mass file comes from
/// instead of clap's "unexpected argument".
#[must_use]
pub fn refused_mass<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> Option<&'static str> {
    let words: Vec<&std::ffi::OsStr> = args.iter().map(AsRef::as_ref).collect();
    let sub = words
        .iter()
        .position(|w| !w.to_string_lossy().starts_with('-'))?;
    let mass = words[sub + 1..].iter().any(|w| {
        let w = w.to_string_lossy();
        w == "--mass" || w.starts_with("--mass=")
    });
    if !mass {
        return None;
    }
    match words[sub].to_str() {
        Some("sweep") => Some(
            "volar sweep: --mass is not an option here: the sweep file's mass key names the mass file (docs/sweep.md)",
        ),
        Some("replay") => Some(
            "volar replay: --mass is not an option here: the mass file is the one beside the .avl file, \
             and a MASS command in the keystrokes reads another, as in AVL",
        ),
        _ => None,
    }
}

#[cfg(test)]
mod refused_mass_tests {
    use super::refused_mass;

    #[test]
    fn only_sweep_and_replay_refuse_it() {
        let sweep = refused_mass(&["sweep", "a.toml", "--mass", "m"]).unwrap();
        assert!(sweep.starts_with("volar sweep: --mass is not an option here"));
        assert_eq!(refused_mass(&["sweep", "--mass=m"]), Some(sweep));
        let replay = refused_mass(&["replay", "a.avl", "k", "--mass", "m"]).unwrap();
        assert!(replay.starts_with("volar replay: --mass is not an option here"));
        // Commands that take --mass, a --mass before the subcommand (clap's
        // to refuse), look-alikes and no subcommand: nothing.
        for args in [
            &["solve", "a.avl", "--mass", "m"][..],
            &["--mass", "m"][..],
            &["sweep", "--massive"][..],
            &["sweep", "--mas"][..],
            &["replay", "a.avl", "k"][..],
            &[][..],
            &["--help"][..],
        ] {
            assert_eq!(refused_mass(args), None, "{args:?}");
        }
    }
}
