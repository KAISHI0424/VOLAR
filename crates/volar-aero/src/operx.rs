//! OPER's `X` command: execute the current run case in a solver session
//! and print what AVL prints (the setup messages when the influence
//! matrices are built, the trim steps, and the default outputs the `O`
//! menu's print flags choose).

use std::sync::Arc;
use volar_math::Portable;

use crate::exec::{
    AxisOptions, Prepared, Session, TRIM_ITERATIONS, TrimError, Trimmed, case_constraints,
    references, store_converged, table_constraints, trim_listing,
};
use crate::listings::{Listing, SolvedState};
use crate::offbody::Survey;
use crate::options::OperOptions;
use crate::polar::PolarSession;
use crate::refmenu::References;
use crate::sfforc::ForceOptions;
use volar_geom::apparent::ApparentMass;
use volar_geom::leftover::ControlArrays;
use volar_geom::mesh::Mesh;
use volar_io::avl::VortexCore;
use volar_io::case::{Case, RunFile};
use volar_io::run::read::{RunGetReport, RunTables};
use volar_io::run::tables::{ICTOT, IVTOT};

/// What `X` solves with: the configuration (a copy whose run cases and
/// reference quantities follow the OPER session), its mesh, and the
/// session state `EXEC` keeps between cases.
#[derive(Debug)]
pub struct OperSolver {
    /// The case `X` solves; its run file is replaced by OPER's run cases
    /// at each `X`.
    pub case: Case,
    /// The vortex lattice of `case`.
    pub mesh: Mesh,
    /// `ALFA`, `BETA`, `WROT`, `DELCON` and the kept setup.
    pub session: Session,
    /// The last solution and its axes while it is valid (`LSOL`): the
    /// listing commands print it.
    pub last: Option<(Trimmed, AxisOptions)>,
    /// `SAXFR`: the spanwise axis `mesh` is built with (AVL's 0.25 until
    /// OPER's `O` menu `S` moves it).
    pub span_axis: f64,
    /// The setup the last `X` used, kept after a reset to tell which of
    /// AVL's `SETUP` messages the next `X` prints.
    pub last_setup: Option<Arc<Prepared>>,
    /// `RSYS` as MODE's last `N` or `C` left it (`APPMAT` keeps most of
    /// its rows).
    pub rsys: [f64; volar_dyn::sysmat::NSYS],
    /// `DELDES`: the design-variable changes OPER's `DE` sets and `X`
    /// solves with (zeroed by `I`).
    pub deldes: Vec<f64>,
    /// The points and velocities of OPER's `OB` (T2791).
    pub survey: Survey,
    /// `CDREF` as the last `EXEC` or OPER's `RE` left it, which the `O`
    /// menu's `S` sums the forces with (T2785).
    pub cdref: f64,
    /// `DCP` as the last `EXEC` left it (also a failed one, OPER's or
    /// MODE's), which `CPOM` writes whether or not that solution is still
    /// valid: each vortex element's load, all zero before the first.
    pub dcp: Vec<f64>,
    /// `LNASA_SA` and `LSA_RATES` as OPER's `O` menu left them: MODE's trims
    /// take them (T2783), as they take the menu's symmetry plane, core
    /// sizes, spanwise axis and force options, also without an `X` between.
    pub axes: AxisOptions,
    /// The apparent mass a top-level `LOAD` left (T2786): AVL's `LOAD` does
    /// not compute it again, so MODE goes on with the one of the
    /// configuration the mass file was read for. `None`: that of `mesh`.
    pub apparent: Option<ApparentMass>,
    /// AVL's control and design arrays once a `LOAD` read a configuration
    /// over another (T2786).
    leftover: Option<ControlArrays>,
    /// `DELDES` when `ENCALC` last ran: the design changes in the normals of
    /// `mesh`. Zero but after an `O` menu item that runs it (T3132) or a
    /// `LOAD` (T2786).
    turned: Vec<f64>,
    /// VOLAR's own (T1065): MODE's `N` and `C` add the alpha-dot and
    /// beta-dot terms to the system; OPER copies
    /// [`OperOptions::rate_terms`] here.
    pub rate_terms: bool,
    /// VOLAR's own (T1318): the alpha-dot block and the rate terms use the
    /// lags along the freestream; OPER copies
    /// [`OperOptions::lag_along`] here.
    pub lag_along: bool,
    /// VOLAR's own (T1334): the alpha-dot block and the rate terms use the
    /// lags of these named surface pairs when not empty; OPER copies
    /// [`OperOptions::lag_pairs`] here.
    pub lag_pairs: Vec<(String, String)>,
    /// VOLAR's own (T1120): `X` solves with the side file's section polars,
    /// and MODE trims with them and takes their slopes (T1092); OPER copies [`OperOptions::polars`] here.
    pub polars: bool,
    /// The side file that they come from (T3771): `None` for the one beside the
    /// model.
    pub side_file: Option<std::path::PathBuf>,
    /// What the `O` menu's `T`, `V` and `N` make the forces include: with
    /// section polars the profile drag is there also with `V` off.
    forces: ForceOptions,
    /// The section polars of the last `EXEC`, where it had some.
    sections: Option<PolarSession>,
    /// The texts of `case` hold a byte per character (T1550): the listings
    /// `X` prints are written so. OPER copies
    /// [`crate::oper::OperContext::latin1`] here.
    pub latin1: bool,
}

impl OperSolver {
    /// A fresh session on `case` and its mesh.
    // Ported from AVL 3.52 avl.f: VARINI (DELDES)
    #[must_use]
    pub fn new(case: Case, mesh: Mesh) -> Self {
        let n_designs = mesh.n_designs;
        let dcp = vec![0.0; mesh.vortices.len()];
        Self {
            case,
            mesh,
            session: Session::new(),
            last: None,
            span_axis: 0.25,
            last_setup: None,
            rsys: [0.0; volar_dyn::sysmat::NSYS],
            deldes: vec![0.0; n_designs],
            survey: Survey::default(),
            cdref: 0.0,
            dcp,
            axes: AxisOptions::default(),
            apparent: None,
            leftover: None,
            turned: vec![0.0; n_designs],
            rate_terms: false,
            lag_along: false,
            lag_pairs: Vec::new(),
            polars: false,
            side_file: None,
            forces: ForceOptions::default(),
            sections: None,
            latin1: false,
        }
    }

    /// AVL's top-level `LOAD` of the configuration `avl`, read from `path`,
    /// with its vortex lattice `mesh` (T2786): the state, the solution, the
    /// setup and the design changes are gone; the options `options` (after
    /// [`OperOptions::load`]), the mass file, the apparent mass, the
    /// survey's points, the run cases and what the new surfaces leave of
    /// the old ones' control data ([`ControlArrays`]) stay.
    // Ported from AVL 3.52 avl.f: AVL (the LOAD command)
    pub fn load(
        &mut self,
        avl: volar_io::avl::AvlFile,
        path: std::path::PathBuf,
        mut mesh: Mesh,
        options: &OperOptions,
    ) {
        if self.apparent.is_none() {
            let unitl = self.case.mass.as_ref().map(|m| m.length_unit.value);
            self.apparent = Some(ApparentMass::at_start_up(&self.mesh, unitl));
        }
        let arrays = self.leftover.get_or_insert_with(|| {
            let mut first = ControlArrays::default();
            first.read(&self.case.avl, &mut self.mesh.clone());
            first
        });
        arrays.read(&avl, &mut mesh);
        self.turned = arrays.design_changes(&self.deldes, mesh.n_designs);
        mesh.set_design_deflections(&self.turned);
        self.case.avl = avl;
        self.case.avl_path = path;
        self.deldes = vec![0.0; mesh.n_designs];
        self.dcp.resize(mesh.vortices.len(), 0.0);
        self.mesh = mesh;
        self.session = Session::new();
        self.last = None;
        self.last_setup = None;
        self.span_axis = 0.25;
        self.survey.reset();
        apply_options(self, options);
    }

    /// A fresh session on `case` and its mesh with the run cases OPER's
    /// and MODE's sessions start from ([`crate::startup_tables`]: the run
    /// tables, or `RUNINI`'s one case with the mass file's values when
    /// the case has no `.run` file AVL could read).
    #[must_use]
    pub fn for_case(case: Case, mesh: Mesh) -> (Self, volar_io::run::read::RunTables) {
        let tables = crate::modeinputs::startup_tables(&case, mesh.n_controls);
        (Self::new(case, mesh), tables)
    }
}

/// The lines `SETUP` prints when it builds the influence matrices
/// (`LAIC`, `LSRD`, `LVEL` false).
pub const SETUP_MESSAGES: &str = "  Building normalwash AIC matrix...
  Factoring normalwash AIC matrix...
  Building source+doublet strength AIC matrix...
  Building source+doublet velocity AIC matrix...
  Building bound-vortex velocity matrix...
";

/// The part of [`SETUP_MESSAGES`] `SETUP` prints for the flags
/// (`LAIC`, `LSRD`, `LVEL`) that were reset.
// Ported from AVL 3.52 asetup.f: SETUP (its messages)
#[must_use]
pub fn setup_messages(rebuilt: [bool; 3]) -> String {
    let lines: Vec<&str> = SETUP_MESSAGES.lines().collect();
    let mut out = String::new();
    for (on, part) in rebuilt
        .iter()
        .zip([&lines[0..2], &lines[2..4], &lines[4..5]])
    {
        if *on {
            for l in part {
                out += l;
                out.push('\n');
            }
        }
    }
    out
}

/// Give the solver's case OPER's run cases (and `RE`'s reference
/// quantities).
pub(crate) fn follow(s: &mut OperSolver, tables: &RunTables, refs: Option<&References>) {
    let report = match &s.case.run {
        RunFile::Read { report, .. } => report.clone(),
        _ => RunGetReport {
            messages: Vec::new(),
            warnings: Vec::new(),
            error: None,
            latin1: false,
        },
    };
    s.case.run = RunFile::Read {
        tables: tables.clone(),
        report,
    };
    if let Some(r) = refs {
        set_references(s, r);
    }
}

/// `RE`'s `S`, `C` and `B` for the solver's next `EXEC`, also MODE's
/// (T2783).
pub(crate) fn set_references(s: &mut OperSolver, r: &References) {
    let h = &mut s.case.avl.header;
    h.sref = r.sref;
    h.cref = r.cref;
    h.bref = r.bref;
}

/// OPER's `X` on run case `irun` (from 1): the reference point and `CDo`
/// from the run case, `EXEC` from the state the session holds, the
/// converged values stored in the run case (label 191), then `OUTTOT`,
/// `OUTSURF`, `OUTSTRP`, `OUTELE` and `OUTHINGE` as the print flags say
/// (AVL's defaults without `options`: the totals only). The setup
/// messages print whenever the session builds a new setup (AVL prints
/// only the parts it rebuilds; VOLAR rebuilds them all). A nearly singular
/// AIC matrix adds a line `" VOLAR note: <warning>"` after the listings
/// (`Solution::warnings`; AVL prints nothing).
///
/// # Errors
/// The trim's [`TrimError`]. For "Cannot trim" and "Trim convergence
/// failed" the steps and AVL's message are already in `out` and the
/// session keeps the state the trim left (no solution, AVL's `LSOL`
/// false); `oper_session` shows the prompt again, as AVL does.
// Ported from AVL 3.52 aoper.f: OPER (command X)
pub fn execute(
    s: &mut OperSolver,
    tables: &mut RunTables,
    irun: usize,
    options: Option<&OperOptions>,
    refs: Option<&References>,
    out: &mut Vec<u8>,
) -> Result<Trimmed, TrimError> {
    execute_case(s, tables, irun, irun, options, refs, out)
}

/// OPER's `XX`: every run case in order as the next case of the session.
/// A case whose variables share a constraint prints
/// `volar_geom::input::shared_constraint_message` and is skipped; the
/// others go through `EXEC` and print what [`execute`] prints. AVL quirk
/// kept: the outputs show OPER's current run case `irun`'s title and
/// values (`RTITLE(IRUN)`), not the executed case's.
///
/// A trim that fails with "Cannot trim" or "Trim convergence failed"
/// prints its steps and message, and the next case follows, as in AVL.
///
/// # Errors
/// The first case's other [`TrimError`] (a missing constraint, a solver
/// error, or a singular Newton system, where AVL goes on with NaN).
// Ported from AVL 3.52 aoper.f: OPER (command XX)
pub fn execute_all(
    s: &mut OperSolver,
    tables: &mut RunTables,
    irun: usize,
    options: Option<&OperOptions>,
    refs: Option<&References>,
    out: &mut Vec<u8>,
) -> Result<(), TrimError> {
    let nv = IVTOT + s.mesh.n_controls;
    for ir in 1..=tables.nrun {
        let icon = &tables.icon[ir - 1];
        if !volar_geom::input::shared_constraints(&icon[..nv.min(icon.len())]).is_empty() {
            out.extend_from_slice(volar_geom::input::shared_constraint_message(ir).as_bytes());
            continue;
        }
        match execute_case(s, tables, ir, irun, options, refs, out) {
            // AVL prints the message and goes on with the next case.
            Err(TrimError::TooLarge { .. } | TrimError::NotConverged { .. }) | Ok(_) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// `EXEC` on `run` with `iterations` from the state the session holds,
/// and what AVL prints for it: the setup messages of the parts `SETUP`
/// builds again, then a blank line and the steps, or after a failure the
/// steps taken (if any) and AVL's message.
///
/// # Errors
/// The trim's [`TrimError`]; the session keeps the state the trim left.
// Ported from AVL 3.52 aoper.f: EXEC (INFO = 1 output)
pub fn exec_with_text(
    s: &mut OperSolver,
    run: &crate::exec::RunConstraints,
    iterations: usize,
    axes: AxisOptions,
    out: &mut Vec<u8>,
) -> Result<Trimmed, TrimError> {
    // `RE`'s X, Y, Z clear LSRD, also when the point stays the same (T3628).
    let bodies_again = s.session.body_reference().is_none();
    let mut clamped = 0;
    let r = match &s.sections {
        None => (s.session).exec(&s.case.avl, &s.mesh, run, &s.deldes, iterations, axes),
        Some(p) => {
            let session = &mut s.session;
            let r = p.exec_in(
                session,
                &s.case.avl,
                &s.mesh,
                run,
                &s.deldes,
                iterations,
                axes,
            );
            r.map(|(t, clamps)| {
                clamped = clamps.len();
                t
            })
        }
    };
    s.cdref = run.cdref;
    s.survey.executed(
        run.mach,
        run.xyz_ref,
        matches!(r, Ok(_) | Err(TrimError::NotConverged { .. })),
    );
    let after = s.session.kept_setup();
    let mut rebuilt = match (&s.last_setup, &after) {
        (Some(a), Some(b)) if Arc::ptr_eq(a, b) => [false; 3],
        (Some(a), Some(b)) => a.avl_rebuilds(b),
        _ => [true; 3],
    };
    rebuilt[1] |= bodies_again;
    if after.is_some() {
        out.extend_from_slice(setup_messages(rebuilt).as_bytes());
        s.last_setup = after;
    }
    // AERO ran at the state each step ended with.
    match &r {
        Ok(t) => s.dcp.clone_from(&t.solution.dcp),
        Err(e) => {
            if let (Some(p), Some(f)) = (e.point(), &s.last_setup) {
                let f = Arc::clone(f);
                let solved = f.solve(&s.case.avl, &s.mesh, p, &s.deldes);
                s.dcp = solved.map_or_else(|_| vec![f64::NAN; s.dcp.len()], |x| x.dcp);
            }
        }
    }
    let t = match r {
        Ok(t) => t,
        Err(e) => {
            if !e.steps().is_empty() {
                out.push(b'\n');
                out.extend(trim_listing(&s.case.avl.control_name_bytes(), e.steps()));
                out.extend_from_slice(e.message().as_bytes());
                out.push(b'\n');
            }
            return Err(e);
        }
    };
    out.push(b'\n');
    out.extend(trim_listing(&s.case.avl.control_name_bytes(), &t.steps));
    if clamped > 0 {
        out.extend_from_slice(
            format!(
                " VOLAR note: section polars read past their tables' edges on {clamped} strips\n"
            )
            .as_bytes(),
        );
    }
    Ok(t)
}

/// [`exec_with_text`] on a run case with variables that have no constraint
/// (`ICON` 0, as `+` leaves them after a `CASE` file AVL could not read,
/// T3220): AVL says so for each of them before each step and goes on with a row
/// of zeros in its Newton system, which makes every step NaN. What a NaN as
/// every variable's own target gives is the same.
///
/// AVL divides a residual that it never set by zero for the last such variable:
/// that column of a first step can be an infinity instead, by what the memory
/// held.
// Ported from AVL 3.52 aoper.f: EXEC (Illegal constraint index)
fn exec_without_constraint(
    s: &mut OperSolver,
    run: &crate::exec::RunConstraints,
    axes: AxisOptions,
    out: &mut Vec<u8>,
) -> Result<Trimmed, TrimError> {
    let own = |iv: usize| {
        if iv < IVTOT {
            iv + 1
        } else {
            iv + 1 - IVTOT + ICTOT
        }
    };
    let nan = crate::exec::RunConstraints {
        icon: (0..run.icon.len()).map(own).collect(),
        conval: vec![f64::NAN; run.conval.len()],
        ..run.clone()
    };
    let said: Vec<u8> = (run.icon.iter())
        .filter(|&&ic| ic == 0)
        .flat_map(|ic| format!(" ? Illegal constraint index: {ic:12}\n").into_bytes())
        .collect();
    let mut text = Vec::new();
    let r = exec_with_text(s, &nan, TRIM_ITERATIONS, axes, &mut text);
    // The blank line and the header of the steps, after what SETUP said.
    let header = b"\n iter ";
    let Some(at) = text.windows(header.len()).position(|w| w == header) else {
        out.extend(text);
        return r;
    };
    out.extend_from_slice(&text[..at]);
    out.extend_from_slice(&said);
    let steps = r.as_ref().map_or_else(|e| e.steps(), |t| &t.steps).len();
    // The blank line, the header and a first step, then a line per step.
    for (k, line) in text[at..].split_inclusive(|&b| b == b'\n').enumerate() {
        if (3..steps + 2).contains(&k) {
            out.extend_from_slice(&said);
        }
        out.extend_from_slice(line);
    }
    r
}

/// With the `PO` switch on (T1120) the section polars for run case `ir`, from
/// the case's side file; without any, or with one that can't be used, a VOLAR
/// line says so and the case is solved as AVL solves it.
pub(crate) fn take_sections(s: &mut OperSolver, ir: usize, out: &mut Vec<u8>) {
    s.sections = None;
    s.session.set_force_options(s.forces);
    if !s.polars {
        return;
    }
    let sections = match &s.side_file {
        Some(side) => PolarSession::for_case_with(&s.case, &s.mesh, ir - 1, side).map(Some),
        None => PolarSession::for_case(&s.case, &s.mesh, ir - 1),
    };
    let why = match sections {
        Ok(Some(sections)) => {
            s.sections = Some(sections);
            let viscous = true;
            (s.session).set_force_options(ForceOptions {
                viscous,
                ..s.forces
            });
            return;
        }
        Ok(None) => {
            let path = volar_io::case::companion_path(&s.case.avl_path, "polars");
            let name = path.file_name().unwrap_or_default();
            format!("there is no {}", name.display())
        }
        Err(e) => e.to_string(),
    };
    out.extend_from_slice(
        format!(" VOLAR note: solved without section polars: {why}\n").as_bytes(),
    );
}

/// What OPER's `O` menu changes for the solver's next `EXEC`: the symmetry
/// plane and the core sizes (a change builds a new setup), the spanwise axis
/// (the mesh is built again, the setup kept) and what the forces include
/// (T991).
// Ported from AVL 3.52 aoper.f: OPTGET (Z, CC, CW, CS, S, T, V, N)
fn apply_options(s: &mut OperSolver, o: &OperOptions) {
    let h = &mut s.case.avl.header;
    h.izsym = o.izsym;
    h.zsym = o.zsym;
    h.core = Some(VortexCore {
        chord_factor: o.cores[0],
        width_factor: o.cores[1],
        source_factor: o.cores[2],
    });
    // S: ENCALC again with the moved axis; the setup is kept.
    if o.span_axis.to_bits() != s.span_axis.to_bits() {
        let path = &s.case.avl_path;
        let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
        // T3208: a session of bytes holds a UTF-8 file's names a byte per character too.
        let latin1 = volar_io::text::latin1_widths()
            || std::fs::read(path).is_ok_and(|b| volar_io::text::decode(&b).latin1);
        let mut mesh = Mesh::from_avl_with_span_axis(&s.case.avl, dir, latin1, o.span_axis)
            .expect("the mesh built before builds again");
        if let Some(arrays) = &mut s.leftover {
            arrays.read(&s.case.avl, &mut mesh);
        }
        mesh.set_design_deflections(&s.turned);
        s.session.keep_setup_for(&mesh);
        s.mesh = mesh;
        s.span_axis = o.span_axis;
    }
    s.forces = o.force_options();
    s.session.set_force_options(s.forces);
}

/// OPER's `O` menu left with `o`: the solver takes its options for the next
/// `EXEC`, of `X` or of MODE. The solution already found is listed in the
/// menu's axes from now on, and `S` computed its forces again (AVL's `AERO`:
/// the same circulation with the moved strip axes and the force options of
/// that moment, T2784). `S`, `CC`, `CW` and `CS` make the normals again with
/// the design changes of `DE` in them, which `X` adds a second time (T3132);
/// `Z`, `CC`, `CW` and `CS` drop the setup and the solution.
// Ported from AVL 3.52 aoper.f: OPTGET (S: ENCALC and AERO; CC, CW, CS: ENCALC; Z, CC, CW, CS: LAIC, LSOL; A, R)
pub(crate) fn leave_options(s: &mut OperSolver, o: &mut OperOptions) {
    let again = o.axis_forces.take();
    apply_options(s, o);
    if std::mem::take(&mut o.normals_again) {
        // ENCALC puts DELDES in the normals; GAMSUM adds it once more.
        s.turned.clone_from(&s.deldes);
        s.mesh.set_design_deflections(&s.turned);
        s.session.keep_setup_for(&s.mesh);
    }
    if std::mem::take(&mut o.setup_again) {
        s.session.reset_setup();
        s.last = None;
        s.last_setup = None;
    }
    // CW leaves LOBAIC: the survey goes on with its old cores (T3133).
    if std::mem::take(&mut o.survey_again) {
        s.survey.reset();
    }
    s.axes = o.axis_options();
    let Some((t, axes)) = &mut s.last else {
        return;
    };
    *axes = s.axes;
    if let Some(mut forces) = again
        && let Some(setup) = &s.last_setup
        && setup.serves(&t.point)
    {
        // AERO takes XYZREF and CDREF as a later `RE` left them (T2785).
        forces.viscous |= s.sections.is_some();
        let t = t.clone();
        let mut point = t.point.clone();
        point.xyz_ref = s.survey.xyz_ref;
        point.cdref = s.cdref;
        let setup = (**setup)
            .clone()
            .with_force_options(forces)
            .summed_about(point.xyz_ref);
        if let Ok(solution) = solve_as_last(s, &setup, &point) {
            s.last = Some((
                Trimmed {
                    solution,
                    point,
                    ..t
                },
                s.axes,
            ));
            s.last_setup = Some(Arc::new(setup));
        }
    }
}

/// The state at `point` with the section polars of the last `EXEC`, if any.
pub(crate) fn solve_as_last(
    s: &OperSolver,
    setup: &Prepared,
    point: &crate::exec::OperatingPoint,
) -> Result<crate::exec::Solution, String> {
    let (file, mesh, deldes) = (&s.case.avl, &s.mesh, &s.deldes);
    match &s.sections {
        None => (setup.solve(file, mesh, point, deldes)).map_err(|e| format!("{e:?}")),
        Some(p) => (p.solve(setup, file, mesh, point, deldes)).map_err(|e| e.to_string()),
    }
}

/// `EXEC` on run case `ir` and the outputs, which show run case `shown`.
fn execute_case(
    s: &mut OperSolver,
    tables: &mut RunTables,
    ir: usize,
    shown: usize,
    options: Option<&OperOptions>,
    refs: Option<&References>,
    out: &mut Vec<u8>,
) -> Result<Trimmed, TrimError> {
    let irun = ir;
    follow(s, tables, refs);
    if let Some(o) = options {
        apply_options(s, o);
    }
    s.last = None;
    let axes = options.map_or_else(AxisOptions::default, OperOptions::axis_options);
    let n = s.mesh.n_controls;
    let run = match &s.case.run {
        RunFile::Read { tables, .. } => table_constraints(tables, n, irun - 1),
        run => case_constraints(run, &s.case.avl.header, n, irun - 1),
    }
    .map_err(TrimError::Constraint)?;
    take_sections(s, irun, out);
    let t = if run.icon.contains(&0) {
        exec_without_constraint(s, &run, axes, out)?
    } else {
        exec_with_text(s, &run, TRIM_ITERATIONS, axes, out)?
    };
    let r = references(&s.case.avl.header);
    store_converged(&t, &r, &mut tables.parval[irun - 1]);
    follow(s, tables, refs);
    let default = [true, false, false, false];
    let (print, hinges) = options.map_or((default, false), |o| (o.print, o.print_hinges));
    for (on, l) in print
        .iter()
        .zip([Listing::Ft, Listing::Fn, Listing::Fs, Listing::Fe])
        .chain(std::iter::once((&hinges, Listing::Hm)))
    {
        if *on {
            let mut text = solved_text(s, &t, shown, axes, l);
            if l == Listing::Ft {
                text = with_symmetry(&text, &symmetry_lines(&s.case.avl, options));
            }
            out.extend(crate::oper::text_bytes(&text, s.latin1));
        }
    }
    // VOLAR's own notes after AVL's text (AVL is silent).
    for w in &t.solution.warnings {
        out.extend_from_slice(format!(" VOLAR note: {w}\n").as_bytes());
    }
    s.last = Some((t.clone(), axes));
    Ok(t)
}

/// VOLAR's own block after OPER's `ST` listing (T1063; printed when the
/// options' `AD` switch is on, [`OperOptions::alpha_dot`]): the
/// alpha-dot and beta-dot derivatives of the last solution (with the
/// lags along the freestream when [`OperSolver::lag_along`], T1318)
/// ([`crate::lag::alpha_dot_derivatives`],
/// [`crate::lag::beta_dot_derivatives`], T1110) with the setup the last
/// `X` used (a new one when that no longer serves the state), as
/// [`alpha_dot_text`] prints them. `None` without a solution; a failed
/// solve gives one VOLAR line saying so.
#[must_use]
pub fn alpha_dot_listing(s: &OperSolver) -> Option<String> {
    let (t, axes) = s.last.as_ref()?;
    let p = &t.point;
    let fail = |e: &dyn std::fmt::Display| format!(" VOLAR: no alpha-dot derivatives: {e}\n");
    let fresh;
    let prep: &Prepared = match &s.last_setup {
        Some(a) if a.serves(p) => a,
        _ => {
            fresh = Prepared::new(&s.case.avl, &s.mesh, p.mach, p.xyz_ref, p.xyz_ref)
                .map(|f| f.with_force_options(s.session.force_options()));
            match &fresh {
                Ok(f) => f,
                Err(e) => return Some(fail(e)),
            }
        }
    };
    let (file, mesh) = (&s.case.avl, &s.mesh);
    if !s.lag_pairs.is_empty() {
        let pairs = match named_pairs(mesh, &s.lag_pairs) {
            Ok(p) => p,
            Err(e) => return Some(fail(&e)),
        };
        let both = crate::lag::alpha_dot_derivatives_with(prep, file, mesh, p, &s.deldes, &pairs)
            .and_then(|a| {
                crate::lag::beta_dot_derivatives_with(prep, file, mesh, p, &s.deldes, &pairs)
                    .map(|b| (a, b))
            });
        return Some(match both {
            Ok((a, b)) => alpha_dot_text_named(&a, &b, p.alpha, axes.dir()),
            Err(e) => fail(&e),
        });
    }
    let both = if s.lag_along {
        crate::lag::alpha_dot_derivatives_along(prep, file, mesh, p, &s.deldes).and_then(|a| {
            crate::lag::beta_dot_derivatives_along(prep, file, mesh, p, &s.deldes).map(|b| (a, b))
        })
    } else {
        crate::lag::alpha_dot_derivatives(prep, file, mesh, p, &s.deldes).and_then(|a| {
            crate::lag::beta_dot_derivatives(prep, file, mesh, p, &s.deldes).map(|b| (a, b))
        })
    };
    Some(match both {
        Ok((a, b)) => alpha_dot_text_with(&a, &b, p.alpha, axes.dir(), s.lag_along),
        Err(e) => fail(&e),
    })
}

/// The alpha-dot block (T1063) in `ST`'s layout and axes, with a
/// beta-dot column (T1110): CL, CY and CD as
/// [`crate::lag::LagDerivatives`] holds them, and the moments turned
/// into stability axes at `alpha` with `ST`'s sign `dir` for roll and
/// yaw (`Cl' = dir (Cl cos a + Cn sin a)`, `Cn' = dir (Cn cos a - Cl
/// sin a)`, as DERMATS turns its rate derivatives); `a` per unit
/// `alpha_hat = alpha_dot Cref / 2V`, `b` per unit
/// `beta_hat = beta_dot Bref / 2V`.
#[must_use]
pub fn alpha_dot_text(
    a: &crate::lag::LagDerivatives,
    b: &crate::lag::LagDerivatives,
    alpha: f64,
    dir: f64,
) -> String {
    let [col_a, col_b] = alpha_dot_columns(a, b, alpha, dir);
    let heads = [
        (" z' force CL |", "CL"),
        (" y  force CY |", "CY"),
        (" x  force CD |", "CD"),
        (" x' mom.  Cl'|", "Cl"),
        (" y  mom.  Cm |", "Cm"),
        (" z' mom.  Cn'|", "Cn"),
    ];
    let mut out = String::from(
        "\n VOLAR: alpha-dot and beta-dot derivatives (lagged wake, not in AVL)...\n\n\
         \x20                       alpha-dot             beta-dot\n\
         \x20                 ----------------     ----------------\n",
    );
    for ((head, name), (va, vb)) in heads.iter().zip(col_a.into_iter().zip(col_b)) {
        out += &format!("{head}   {name}ad ={va:11.6}    {name}bd ={vb:11.6}\n");
    }
    out
}

/// [`alpha_dot_text`], or with `along` (T1318) the same block whose
/// heading says the lags are along the freestream
/// ([`crate::lag::alpha_dot_derivatives_along`]).
#[must_use]
pub fn alpha_dot_text_with(
    a: &crate::lag::LagDerivatives,
    b: &crate::lag::LagDerivatives,
    alpha: f64,
    dir: f64,
    along: bool,
) -> String {
    let text = alpha_dot_text(a, b, alpha, dir);
    if along {
        text.replacen(
            "(lagged wake, not in AVL)...",
            "(lagged wake along the freestream, not in AVL)...",
            1,
        )
    } else {
        text
    }
}

/// [`alpha_dot_text`] with its heading naming lags from named surface
/// pairs (T1331, T1334).
#[must_use]
pub fn alpha_dot_text_named(
    a: &crate::lag::LagDerivatives,
    b: &crate::lag::LagDerivatives,
    alpha: f64,
    dir: f64,
) -> String {
    alpha_dot_text(a, b, alpha, dir).replacen(
        "(lagged wake, not in AVL)...",
        "(lagged wake of the named pairs, not in AVL)...",
        1,
    )
}

/// The lag pairs of `names` on `mesh` ([`crate::lag::lag_distances_named`]
/// with owned names).
///
/// # Errors
/// The first name no surface has.
pub fn named_pairs(
    mesh: &volar_geom::mesh::Mesh,
    names: &[(String, String)],
) -> Result<Vec<crate::lag::LagPair>, String> {
    let refs: Vec<(&str, &str)> = names
        .iter()
        .map(|(u, d)| (u.as_str(), d.as_str()))
        .collect();
    crate::lag::lag_distances_named(mesh, &refs)
}

/// The numbers of [`alpha_dot_text`]'s two columns (T1115): for `a` and
/// then `b`, CL, CY, CD, Cl', Cm and Cn' in `ST`'s axes at `alpha` with
/// `ST`'s sign `dir`.
#[must_use]
pub fn alpha_dot_columns(
    a: &crate::lag::LagDerivatives,
    b: &crate::lag::LagDerivatives,
    alpha: f64,
    dir: f64,
) -> [[f64; 6]; 2] {
    let (ca, sa) = (alpha.pcos(), alpha.psin());
    let column = |d: &crate::lag::LagDerivatives| {
        let [mx, my, mz] = d.cm;
        [
            d.cl,
            d.cy,
            d.cd,
            dir * (mx * ca + mz * sa),
            my,
            dir * (mz * ca - mx * sa),
        ]
    };
    [column(a), column(b)]
}

/// The symmetry lines `OUTTOT` writes to the screen (unit `*`, whatever
/// its own unit) after the head: the `.avl` file's Y symmetry (`YSYM` is
/// always 0) and the Z symmetry the options hold (the file's without
/// them). Empty without symmetry.
// Ported from AVL 3.52 aoutput.f: OUTTOT (formats 2034-2037)
#[must_use]
pub fn symmetry_lines(file: &volar_io::avl::AvlFile, options: Option<&OperOptions>) -> String {
    let h = &file.header;
    let (izsym, zsym) = options.map_or((h.izsym, h.zsym), |o| (o.izsym, o.zsym));
    let f = |v: f64| volar_io::fortran_fmt::fortran_f(v, 10, 4);
    let mut out = String::new();
    match h.iysym.signum() {
        1 => out += &format!(" Y Symmetry: Wall plane   at Ysym ={}\n", f(0.0)),
        -1 => out += &format!(" Y Symmetry: Free surface at Ysym ={}\n", f(0.0)),
        _ => {}
    }
    match izsym.signum() {
        1 => out += &format!(" Z Symmetry: Ground plane at Zsym ={}\n", f(zsym)),
        -1 => out += &format!(" Z Symmetry: Free surface at Zsym ={}\n", f(zsym)),
        _ => {}
    }
    out
}

/// An `FT` text as the screen shows it when `OUTTOT` writes to the
/// screen: `sym` ([`symmetry_lines`]) after the `# Vortices` line.
// Ported from AVL 3.52 aoutput.f: OUTTOT (where the screen lines land)
#[must_use]
pub fn with_symmetry(text: &str, sym: &str) -> String {
    let mark = "     # Vortices =";
    match text
        .find(mark)
        .and_then(|i| text[i..].find('\n').map(|j| i + j + 1))
    {
        Some(end) if !sym.is_empty() => format!("{}{sym}{}", &text[..end], &text[end..]),
        _ => text.to_string(),
    }
}

fn solved_state<'a>(
    s: &'a OperSolver,
    t: &'a Trimmed,
    irun: usize,
    axes: AxisOptions,
) -> SolvedState<'a> {
    SolvedState {
        case: &s.case,
        mesh: &s.mesh,
        point: &t.point,
        solution: &t.solution,
        run_case: irun - 1,
        axes,
    }
}

fn solved_text(s: &OperSolver, t: &Trimmed, irun: usize, axes: AxisOptions, l: Listing) -> String {
    solved_state(s, t, irun, axes).text_with_designs(l, &s.deldes)
}

/// The listing a command of OPER prints for the last solution (`LSOL`),
/// with run case `irun`'s title and values; `None` when there is none
/// ("* Execute flow calculation first!").
#[must_use]
pub fn last_listing(
    s: &mut OperSolver,
    tables: &RunTables,
    irun: usize,
    refs: Option<&References>,
    which: Listing,
) -> Option<String> {
    last_listing_as(s, tables, irun, refs, which, false)
}

/// [`last_listing`], or with `mrf` (OPER's `USEMRF` after its `MRF`
/// command) the listing's machine-readable file where AVL has one (`FSB`
/// stays text).
#[must_use]
pub fn last_listing_as(
    s: &mut OperSolver,
    tables: &RunTables,
    irun: usize,
    refs: Option<&References>,
    which: Listing,
    mrf: bool,
) -> Option<String> {
    let (t, axes) = s.last.clone()?;
    follow(s, tables, refs);
    let state = solved_state(s, &t, irun, axes);
    // `XYZREF` as the last `EXEC` or `RE` left it (T2785).
    Some(state.build(which, mrf && which.has_mrf(), &s.deldes, s.survey.xyz_ref))
}
