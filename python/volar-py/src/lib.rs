//! `volar`, VOLAR from Python (T805, improvement plan B7a): load a
//! configuration, prepare a setup (one factorization per Mach number and
//! reference point), evaluate states on it one by one or as a batch.
//!
//! ```python
//! import volar
//! model = volar.load("plane.avl")          # with plane.run beside it
//! setup = model.prepare(case=1)            # the run case's Mach, CG, CDo
//! out = setup.evaluate(alpha=0.05)         # radians
//! out["CL"], out["Cm"]
//! ```
//!
//! The numbers are `volar_aero::Prepared::solve`'s (`solve_batch`'s for a
//! batch) bit for bit: the same calls the `volar` program makes, so
//! `volar grid`'s table holds the same values.

use std::sync::Arc;

use pyo3::exceptions::{PyIndexError, PyOSError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;
use volar_aero::exec::{
    AxisOptions, DirectError, OperatingPoint, Prepared as RustPrepared, RunConstraints, Session,
    Solution, SolveError, TRIM_ITERATIONS, TrimError, TrimStep, Trimmed, case_constraints,
    exec_with_setup, operating_point,
};
use volar_aero::polar::{
    PolarReading, PolarSolveError, StripClamps, polar_reading, solve_with_span_polars_clamps,
};
use volar_aero::{ForceOptions, NearField};
use volar_cli::stall_table::StallWanted;
use volar_cli::strip_polars::{
    PolarTrimError, Polars, ReRange, add_drag_sources_json, add_state_json, case_reynolds,
    clamp_note, exec_with_side_polars, polar_loads, read_polars, read_polars_with_flaps,
};
use volar_cli::trim_edit::{
    TrimTargets, control_index, edit_case, edit_default_constraints, edit_default_point,
    resolve_zero_moments,
};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::case::{Case, RunFile};
use volar_io::run::tables::{Constraint, Variable};

/// The names of a solved state's outputs, in [`outputs`]' order (as
/// `volar_aero::sweep::OUTPUTS` and `volar grid`'s columns).
const OUTPUTS: [&str; 10] = volar_aero::sweep::OUTPUTS;

/// A loaded configuration: the .avl file, its mesh and its run cases.
struct Loaded {
    case: Case,
    mesh: Mesh,
    /// The design variables' values (AVL's DELDES): zero, or `designs=`.
    deldes: Vec<f64>,
    /// T3182: OPER's force options of every setup made of it.
    forces: ForceOptions,
}

impl Loaded {
    /// The design variables' values with those `designs` names, zero for the
    /// rest; a ValueError with the program's words for one the configuration
    /// at `path` doesn't have.
    fn design_values(
        &self,
        path: &std::path::Path,
        designs: &[(String, f64)],
    ) -> PyResult<Vec<f64>> {
        all_finite(designs.iter().map(|(n, v)| (n.as_str(), *v)))?;
        let (name, names) = (path.display().to_string(), self.case.avl.design_names());
        volar_cli::names::design_values(&name, &names, designs)
            .map_err(|(_, _, why)| PyValueError::new_err(why))
    }

    /// Run case `case` (from 1): its constraints, Mach number, reference
    /// point and `CDo`.
    fn run_case(&self, case: usize) -> PyResult<RunConstraints> {
        if case == 0 {
            return Err(PyIndexError::new_err("run cases count from 1"));
        }
        let avl = &self.case.avl;
        case_constraints(&self.case.run, &avl.header, self.mesh.n_controls, case - 1)
            .map_err(|e| PyIndexError::new_err(e.to_string()))
    }
}

/// A configuration loaded by `volar.load`.
#[pyclass(frozen, module = "volar")]
struct Model {
    inner: Arc<Loaded>,
}

/// A setup about one Mach number and reference point
/// (`volar_aero::Prepared`), made by `Model.prepare`.
#[pyclass(frozen, module = "volar")]
#[derive(Clone)]
struct Prepared {
    model: Arc<Loaded>,
    prepared: Arc<RustPrepared>,
    /// The design variables' values every state has.
    deldes: Vec<f64>,
    /// The run case (from 1) `Model.prepare` was given.
    case: usize,
    mach: f64,
    xyz_ref: [f64; 3],
    cdref: f64,
}

// T3182.
/// `trailing_legs=`, `profile_drag=` and `body_velocity=` as OPER's force
/// options, checked as `--trailing-legs`, `--no-profile-drag` and
/// `--body-velocity` are; `polars` is whether section polars give the drag.
fn force_options(
    (trailing_legs, profile_drag, body_velocity): (bool, bool, bool),
    polars: bool,
) -> PyResult<ForceOptions> {
    if polars && !profile_drag {
        return Err(PyValueError::new_err(NO_DRAG_WITH_POLARS));
    }
    Ok(ForceOptions {
        trailing_legs,
        viscous: profile_drag,
        near_field: if body_velocity {
            NearField::Total
        } else {
            NearField::Horseshoes
        },
    })
}

const NO_DRAG_WITH_POLARS: &str = "profile_drag=False can't go with polars";

/// `designs=`: design variables' values by name.
type Designs = std::collections::BTreeMap<String, f64>;

fn solve_err(e: &SolveError) -> PyErr {
    PyValueError::new_err(e.to_string())
}

/// The chord fraction `at`, 0.25 unless given: a ValueError without the
/// option `needs` it belongs to (`on`), or for one that is not finite.
fn chord_fraction(at: Option<f64>, on: bool, needs: &str) -> PyResult<f64> {
    if at.is_some() && !on {
        return Err(PyValueError::new_err(format!("at needs {needs}")));
    }
    let at = at.unwrap_or(0.25);
    if !at.is_finite() {
        return Err(PyValueError::new_err("at must be a finite number"));
    }
    Ok(at)
}

/// An OSError in the program's words when the side file `side` can't be
/// opened.
fn side_opens(side: &std::path::Path) -> PyResult<()> {
    std::fs::File::open(side)
        .map(|_| ())
        .map_err(|e| PyOSError::new_err(format!("can't read {}: {e}", side.display())))
}

// T2630, T2641.
/// The section polars of the side file `side` for the configuration `m`: a
/// file that isn't there or can't be opened is an OSError, one whose
/// contents are refused a ValueError, each with the program's message.
/// T3933: its warnings in the program's words are UserWarnings.
fn read_side(py: Python<'_>, m: &Loaded, side: &std::path::Path) -> PyResult<Polars> {
    side_opens(side)?;
    let polars = on_mesh(m, read_polars(side, &m.case.avl, &m.case.avl_path))?;
    warn_all(py, polars.warnings(side, &m.case.avl))?;
    Ok(polars)
}

/// [`read_side`] of a side file that may hold flap tables too.
fn read_side_with_flaps(py: Python<'_>, m: &Loaded, side: &std::path::Path) -> PyResult<Polars> {
    side_opens(side)?;
    let polars = read_polars_with_flaps(side, &m.case.avl, &m.case.avl_path);
    let polars = on_mesh(m, polars)?;
    warn_all(py, polars.warnings(side, &m.case.avl))?;
    Ok(polars)
}

/// The polars read, on the configuration's mesh; a ValueError with the
/// program's message.
fn on_mesh(m: &Loaded, polars: Result<Polars, String>) -> PyResult<Polars> {
    polars
        .map(|p| p.with_mesh(&m.mesh))
        .map_err(PyValueError::new_err)
}

/// Each strip's Reynolds number in run case `case` for `polars`.
fn side_reynolds(m: &Loaded, case: usize, polars: &Polars) -> PyResult<Vec<f64>> {
    case_reynolds(&m.mesh, &m.case.run, case, polars.scales).map_err(|why| {
        let name = m.case.avl_path.display();
        PyValueError::new_err(format!("run case {case} of {name}: polars needs {why}"))
    })
}

/// [`side_reynolds`] for the stall functions, which take a run case with
/// velocity 0 as `volar stall` does (T3537): every Reynolds number is then 0,
/// each table is read at its lowest, and the table's note says so.
fn stall_reynolds(m: &Loaded, case: usize, polars: &Polars) -> PyResult<Vec<f64>> {
    let velocity = volar_io::run::tables::Parameter::Velocity as usize;
    let still = match &m.case.run {
        RunFile::Read { tables, .. } => tables.parval[case - 1][velocity] == 0.0,
        _ => false,
    };
    if still {
        return Ok(vec![0.0; m.mesh.strips.len()]);
    }
    side_reynolds(m, case, polars)
}

/// The range of `reynolds` over the strips with a polar and whose tables
/// its ends read, for `re_range` and `re_range_at`.
fn re_range(file: &AvlFile, polars: &Polars, reynolds: &[f64]) -> PyResult<ReRange> {
    let weights = volar_aero::polar::strip_weights(file)
        .map_err(|e| PyValueError::new_err(format!("spanwise spacing: {e}")))?;
    Ok(ReRange::new(file, &polars.span, &weights, reynolds))
}

/// A UserWarning in the program's words naming the strips read past a
/// table's edge, when there are any.
fn warn_clamped(py: Python<'_>, m: &Loaded, case: usize, clamps: &StripClamps) -> PyResult<()> {
    if clamps.is_empty() {
        return Ok(());
    }
    let (name, note) = (m.case.avl_path.display(), clamp_note(clamps));
    warn(py, format!("run case {case} of {name}: {note}"))
}

/// Load `path` (an .avl file) with the .run and .mass files beside it, as
/// the `volar` program does, and build its mesh. Warns where surfaces that
/// meet, such as a wing's panels, have different COMPONENT numbers: AVL then
/// weakens what they do to each other, and the wing loses lift
/// (`volar.check` has them as `split_wings`). And where `Sref` or `Bref` is that
/// of half the wing or in other units than the model, which scales every
/// coefficient (`reference_doubts`).
#[pyfunction]
fn load(py: Python<'_>, path: std::path::PathBuf) -> PyResult<Model> {
    let case = volar_io::case::load(&path).map_err(|e| PyOSError::new_err(e.to_string()))?;
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new(""));
    let mesh =
        Mesh::from_avl(&case.avl, dir, false).map_err(|e| PyValueError::new_err(e.to_string()))?;
    warn_model(py, &case.avl, &mesh, &path)?;
    Ok(Model {
        inner: Arc::new(Loaded {
            case,
            deldes: vec![0.0; mesh.n_designs],
            mesh,
            forces: ForceOptions::default(),
        }),
    })
}

#[pymethods]
impl Model {
    /// The configuration's title (the .avl file's first line).
    #[getter]
    fn title(&self) -> String {
        self.inner.case.avl.header.title.clone()
    }

    /// The control variables' names, in the order `delcon` takes them.
    #[getter]
    fn controls(&self) -> Vec<String> {
        self.inner
            .case
            .avl
            .control_names()
            .iter()
            .map(|s| (*s).to_string())
            .collect()
    }

    /// The design variables' names, which `designs=` takes.
    #[getter]
    fn designs(&self) -> Vec<String> {
        let names = self.inner.case.avl.design_names();
        names.iter().map(|s| (*s).to_string()).collect()
    }

    /// How many run cases the .run file holds (0 without one).
    #[getter]
    fn n_cases(&self) -> usize {
        match &self.inner.case.run {
            RunFile::Read { tables, .. } => tables.nrun,
            _ => 0,
        }
    }

    /// A setup about run case `case`'s (from 1) Mach number, reference
    /// point and CDo, each of which `mach`, `xyz_ref` and `cdref` replace
    /// when given. `designs`, a dict of values by name, sets design variables
    /// for everything the setup solves (zero for the rest), as the programs'
    /// `--design`. Every state and trim of the setup takes AVL's force
    /// options (OPER's `O` menu): `trailing_legs=True` counts the forces on
    /// the trailing legs too, `profile_drag=False` leaves out the `CDCL`
    /// polars' drag and `body_velocity=True` lets the bound legs see the
    /// bodies' velocity, as `--trailing-legs`, `--no-profile-drag` and
    /// `--body-velocity` do.
    #[pyo3(signature = (case = 1, *, mach = None, xyz_ref = None, cdref = None, designs = None, trailing_legs = false, profile_drag = true, body_velocity = false))]
    #[allow(clippy::too_many_arguments)]
    fn prepare(
        &self,
        case: usize,
        mach: Option<f64>,
        xyz_ref: Option<[f64; 3]>,
        cdref: Option<f64>,
        designs: Option<Designs>,
        trailing_legs: bool,
        profile_drag: bool,
        body_velocity: bool,
    ) -> PyResult<Prepared> {
        let forces = force_options((trailing_legs, profile_drag, body_velocity), false)?;
        self.setup(case, mach, (xyz_ref, cdref), designs, forces)
    }
}

impl Model {
    /// [`Self::prepare`] with the force options `forces`.
    fn setup(
        &self,
        case: usize,
        mach: Option<f64>,
        (xyz_ref, cdref): (Option<[f64; 3]>, Option<f64>),
        designs: Option<Designs>,
        forces: ForceOptions,
    ) -> PyResult<Prepared> {
        let m = &self.inner;
        let deldes = match designs {
            None => m.deldes.clone(),
            Some(d) => m.design_values(&m.case.avl_path, &d.into_iter().collect::<Vec<_>>())?,
        };
        let run = m.run_case(case)?;
        let mach = mach.unwrap_or(run.mach);
        let xyz_ref = xyz_ref.unwrap_or(run.xyz_ref);
        let prepared = RustPrepared::new(&m.case.avl, &m.mesh, mach, xyz_ref, xyz_ref)
            .map_err(|e| solve_err(&e))?
            .with_force_options(forces);
        Ok(Prepared {
            model: Arc::clone(m),
            prepared: Arc::new(prepared),
            deldes,
            case,
            mach,
            xyz_ref,
            cdref: cdref.unwrap_or(run.cdref),
        })
    }
}

/// A state's outputs (`OUTPUTS`) as a dict of floats.
fn outputs<'py>(py: Python<'py>, s: &Solution) -> PyResult<Bound<'py, PyDict>> {
    let (t, ff) = (&s.totals.loads, &s.far_field.value);
    let values = [
        t.cl, t.cd, t.cy, t.cm.x, t.cm.y, t.cm.z, ff.cl, ff.cd, ff.cy, ff.spanef,
    ];
    let d = PyDict::new(py);
    for (k, v) in OUTPUTS.iter().zip(values) {
        d.set_item(*k, v)?;
    }
    Ok(d)
}

impl Prepared {
    /// This setup about each of the `places` (T3738), with its design
    /// variables. The solutions without a rotation are the same about every
    /// place; for one that is `turning` each place has a setup of its own, for
    /// a moved one is that to rounding only.
    fn about(&self, places: &[[f64; 3]], turning: bool) -> Result<Vec<RustPrepared>, SolveError> {
        let (file, mesh) = (&self.model.case.avl, &self.model.mesh);
        let of = |&place: &[f64; 3]| {
            let setup = if turning {
                RustPrepared::new(file, mesh, self.mach, place, place)
            } else {
                self.prepared.moved_to(file, mesh, place)
            };
            let setup = setup?;
            Ok(match self.deldes.iter().all(|&d| d == 0.0) {
                true => setup,
                false => setup.twisted(&self.deldes),
            })
        };
        places.iter().map(of).collect()
    }

    fn point(
        &self,
        alpha: f64,
        beta: f64,
        wrot: [f64; 3],
        delcon: Option<Vec<f64>>,
    ) -> PyResult<OperatingPoint> {
        let n = self.model.mesh.n_controls;
        let delcon = delcon.unwrap_or_else(|| vec![0.0; n]);
        if delcon.len() != n {
            return Err(PyValueError::new_err(format!(
                "delcon holds {} values; the configuration has {n} controls",
                delcon.len()
            )));
        }
        Ok(OperatingPoint {
            alpha,
            beta,
            wrot: Vec3::new(wrot[0], wrot[1], wrot[2]),
            delcon,
            mach: self.mach,
            xyz_ref: self.xyz_ref,
            cdref: self.cdref,
        })
    }

    fn deldes(&self) -> Vec<f64> {
        self.deldes.clone()
    }

    // T3029.
    /// This setup with the design variables `designs` names at its values,
    /// the others as they are.
    fn with_designs(&self, designs: Option<Designs>) -> PyResult<Self> {
        let mut setup = self.clone();
        let m = &self.model;
        let names = m.case.avl.design_names();
        for (name, value) in designs.into_iter().flatten() {
            m.design_values(&m.case.avl_path, &[(name.clone(), value)])?;
            let at = names.iter().position(|n| *n == name);
            setup.deldes[at.expect("the name was found")] = value;
        }
        Ok(setup)
    }

    /// EXEC on `run` from a fresh state, about this setup.
    fn trimmed(&self, py: Python<'_>, run: &RunConstraints) -> Result<Trimmed, TrimError> {
        let m = &self.model;
        let start = Session::new().start(run, m.mesh.n_controls);
        py.detach(|| {
            exec_with_setup(
                &self.prepared,
                &m.case.avl,
                &m.mesh,
                &run.icon,
                &run.conval,
                &start,
                &self.deldes(),
                TRIM_ITERATIONS,
                AxisOptions::default(),
            )
        })
    }

    /// [`Self::trimmed`] with the section polars `polars` at the strips'
    /// Reynolds numbers `reynolds` (T2630).
    fn trimmed_with_polars(
        &self,
        py: Python<'_>,
        run: &RunConstraints,
        polars: &Polars,
        reynolds: &[f64],
    ) -> Result<Trimmed, PolarTrimError> {
        let m = &self.model;
        let start = Session::new().start(run, m.mesh.n_controls);
        py.detach(|| {
            exec_with_side_polars(
                &self.prepared,
                &m.case.avl,
                &m.mesh,
                run,
                &start,
                &self.deldes(),
                TRIM_ITERATIONS,
                (&polars.span, reynolds),
            )
        })
    }

    /// The state `point` solved with section polars, and the strips read
    /// past a table's edge there.
    fn solve_with_polars(
        &self,
        py: Python<'_>,
        point: &OperatingPoint,
        polars: &Polars,
        reynolds: &[f64],
    ) -> Result<(Solution, StripClamps), PolarSolveError> {
        let m = &self.model;
        py.detach(|| {
            solve_with_span_polars_clamps(
                &self.prepared,
                &m.case.avl,
                &m.mesh,
                point,
                &self.deldes(),
                Some(&polars.span),
                reynolds,
            )
        })
    }

    /// What the strips of `solution`, this setup's at `point` with these
    /// polars, read from them.
    fn reading(
        &self,
        point: &OperatingPoint,
        solution: &Solution,
        polars: &Polars,
        reynolds: &[f64],
    ) -> Result<PolarReading, PolarSolveError> {
        let m = &self.model;
        let forces = self.prepared.force_options();
        let (file, mesh) = (&m.case.avl, &m.mesh);
        polar_reading(forces, file, mesh, point, solution, &polars.span, reynolds)
    }

    /// The side file of `args` read for this setup, at the Reynolds numbers
    /// of run case `case`; not with `fast`, which has no section polars
    /// (T2653).
    fn side(
        &self,
        py: Python<'_>,
        args: SideArgs,
        case: usize,
        fast: bool,
    ) -> PyResult<Option<StateSide>> {
        let Some(file) = &args.file else {
            return Ok(None);
        };
        if fast {
            return Err(PyValueError::new_err("give either fast or polars"));
        }
        if !self.prepared.force_options().viscous {
            return Err(PyValueError::new_err(NO_DRAG_WITH_POLARS));
        }
        let m = &self.model;
        let polars = args.read(py, m, file)?;
        let reynolds = side_reynolds(m, case, &polars)?;
        let re = re_range(&m.case.avl, &polars, &reynolds)?;
        Ok(Some(StateSide {
            polars,
            reynolds,
            re,
            case,
            kappa: args.kappa,
        }))
    }

    /// One state, exact (`Prepared::solve`) or `fast` (`solve_fast`).
    fn solve(&self, p: &OperatingPoint, fast: bool) -> Result<Solution, SolveError> {
        let m = &self.model;
        let deldes = self.deldes();
        if fast {
            self.prepared.solve_fast(&m.case.avl, &m.mesh, p, &deldes)
        } else {
            self.prepared.solve(&m.case.avl, &m.mesh, p, &deldes)
        }
    }
}

/// A side file's section polars for states of one setup (T2653).
struct StateSide {
    polars: Polars,
    /// Each strip's Reynolds number in run case `case`.
    reynolds: Vec<f64>,
    re: ReRange,
    case: usize,
    /// The technology factor of the critical Mach numbers (T2705).
    kappa: f64,
}

impl StateSide {
    /// With Lock's wave drag its share of CD in `solution`, `setup`'s at
    /// `point` (T2988).
    fn cdw(
        &self,
        setup: &Prepared,
        point: &OperatingPoint,
        solution: &Solution,
    ) -> Result<Option<f64>, PolarSolveError> {
        setup
            .reading(point, solution, &self.polars, &self.reynolds)
            .map(|r| r.wave_share)
    }

    /// Adds to a state's dict `d` its `clamped`, `re_range`, `re_range_at`
    /// and `swept`, and with the Karman-Tsien rule `karman_tsien`,
    /// `critical_mach_strips` and `near_critical_strips`, and with Lock's
    /// wave drag `wave_drag` and its share `cdw`, as the program's
    /// JSON has them; the strips read past a table's edge and those lists
    /// are named in UserWarnings that start with `head`.
    fn add_to(
        &self,
        py: Python<'_>,
        d: &Bound<'_, PyDict>,
        m: &Loaded,
        (point, solution, cdw): (&OperatingPoint, &Solution, Option<f64>),
        clamps: &StripClamps,
        head: &str,
    ) -> PyResult<()> {
        let mut v = serde_json::json!({});
        add_state_json(&mut v, clamps, &self.re);
        v["swept"] = self.polars.swept.into();
        let mut notes = Vec::new();
        if !clamps.is_empty() {
            notes.push(clamp_note(clamps));
        }
        if self.polars.span.karman_tsien {
            let rows = criticals(m, self.case, (point, solution), self.kappa)?;
            volar_cli::critical::add_lists_json(&mut v, &rows, point.mach);
            v["karman_tsien"] = true.into();
            let machs: Vec<f64> = rows.iter().map(|r| r.mach).collect();
            notes.extend(volar_cli::critical::critical_notes(&machs, point.mach));
        }
        add_wave_drag(&mut v, &self.polars, cdw);
        for (key, v) in v.as_object().into_iter().flatten() {
            d.set_item(key, json_loads(py, v)?)?;
        }
        notes
            .into_iter()
            .try_for_each(|note| warn(py, format!("{head}: {note}")))
    }
}

/// The share a state's dict gets, or the solve's error.
fn state_cdw(cdw: Result<Option<f64>, PolarSolveError>) -> PyResult<Option<f64>> {
    cdw.map_err(|e| PyValueError::new_err(e.to_string()))
}

/// Adds `wave_drag`, the technology factor of `polars`' wave drag, and
/// `cdw`, its share of CD, to `value` (T2707).
fn add_wave_drag(value: &mut serde_json::Value, polars: &Polars, cdw: Option<f64>) {
    if let (Some(wave), Some(cdw)) = (&polars.span.wave_drag, cdw) {
        value["wave_drag"] = wave.kappa.into();
        value["cdw"] = cdw.into();
    }
}

#[pymethods]
impl Prepared {
    /// The setup's Mach number.
    #[getter]
    fn mach(&self) -> f64 {
        self.mach
    }

    /// The setup's reference point (x, y, z in the .avl file's length unit).
    #[getter]
    fn xyz_ref(&self) -> [f64; 3] {
        self.xyz_ref
    }

    /// The baseline drag added to CD (the run case's CDo).
    #[getter]
    fn cdref(&self) -> f64 {
        self.cdref
    }

    /// Solve one state: `alpha` and `beta` in radians, `wrot` the rotation
    /// rate in geometry axes per unit speed and length (AVL's WROT),
    /// `delcon` the control deflections in degrees (zero when left out).
    /// `designs`, a dict by name, sets design variables for this state, the
    /// others being the setup's.
    /// Returns a dict of CL, CD, CY, Cl, Cm, Cn, CLff, CDff, CYff, e (the
    /// moments in geometry axes, as `volar grid` writes them). `CL` is the
    /// lift of the forces on the vortices, which goes with the moments, and
    /// `CLff` that of the wake far behind, which goes with `CDff` and `e`.
    /// With `fast`, the velocities come from the stored unit velocities
    /// (`Prepared::solve_fast`, equal to round-off, as `volar grid --fast`).
    /// `polars` names a side file of section polars: the state is then
    /// solved with their drag and moments, as `volar grid --polars` does,
    /// at the Reynolds numbers of the setup's run case, and the dict also
    /// has `clamped`, `re_range`, `re_range_at` and `swept`, as `trim` gives
    /// them (the strips read past a table's edge are named in a UserWarning
    /// too). Not with `fast`. `karman_tsien=True` (with `kappa=`) and
    /// `wave_drag=KAPPA` go with it as in `trim`.
    #[pyo3(signature = (alpha = 0.0, beta = 0.0, wrot = [0.0, 0.0, 0.0], delcon = None, *, designs = None, fast = false, polars = None, karman_tsien = false, kappa = None, wave_drag = None))]
    #[allow(clippy::too_many_arguments)]
    fn evaluate<'py>(
        &self,
        py: Python<'py>,
        alpha: f64,
        beta: f64,
        wrot: [f64; 3],
        delcon: Option<Vec<f64>>,
        designs: Option<Designs>,
        fast: bool,
        polars: Option<std::path::PathBuf>,
        karman_tsien: bool,
        kappa: Option<f64>,
        wave_drag: Option<f64>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let args = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
        let setup = self.with_designs(designs)?;
        let p = setup.point(alpha, beta, wrot, delcon)?;
        if let Some(side) = setup.side(py, args, setup.case, fast)? {
            let (s, clamps) = setup
                .solve_with_polars(py, &p, &side.polars, &side.reynolds)
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
            let cdw = state_cdw(side.cdw(&setup, &p, &s))?;
            let d = outputs(py, &s)?;
            side.add_to(py, &d, &setup.model, (&p, &s, cdw), &clamps, "state")?;
            return Ok(d);
        }
        let s = py
            .detach(|| setup.solve(&p, fast))
            .map_err(|e| solve_err(&e))?;
        outputs(py, &s)
    }

    // T806.
    /// `evaluate`'s state as numpy arrays: a dict of each strip's
    /// `le` (N, 3) and `chord`, `area`, `c_cl`, `ai`, `cl_norm`, `cl`,
    /// `cd`, `cdv`, `cm_c4`, `cm_LE`, `xcp` (N), as `volar solve --json`
    /// names them per strip, `surface` (N, the strip's surface from 0)
    /// and, one per vortex, `dcp`, `gamma` (the circulation over the
    /// flight speed), `vortex_point` (N, 3), its bound leg's midpoint, and
    /// `vortex_force` (N, 3), the force there per unit dynamic pressure
    /// (`volar loads`' surface loads), plus `outputs`, `evaluate`'s dict.
    /// `designs`, `polars`, `karman_tsien`, `kappa` and `wave_drag` as for `evaluate`:
    /// the strips' `cd`, `cdv` and moments then hold the section polars', and the dict has the same keys more.
    #[pyo3(signature = (alpha = 0.0, beta = 0.0, wrot = [0.0, 0.0, 0.0], delcon = None, *, designs = None, fast = false, polars = None, karman_tsien = false, kappa = None, wave_drag = None))]
    #[allow(clippy::too_many_arguments)]
    fn evaluate_arrays<'py>(
        &self,
        py: Python<'py>,
        alpha: f64,
        beta: f64,
        wrot: [f64; 3],
        delcon: Option<Vec<f64>>,
        designs: Option<Designs>,
        fast: bool,
        polars: Option<std::path::PathBuf>,
        karman_tsien: bool,
        kappa: Option<f64>,
        wave_drag: Option<f64>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let args = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
        let setup = self.with_designs(designs)?;
        let p = setup.point(alpha, beta, wrot, delcon)?;
        let (mesh, deldes) = (&setup.model.mesh, setup.deldes());
        let side = setup.side(py, args, setup.case, fast)?;
        let with_side = side
            .as_ref()
            .map(|side| setup.solve_with_polars(py, &p, &side.polars, &side.reynolds))
            .transpose()
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        let (s, clamps) = with_side.unzip();
        // The elements' circulations and forces hold no profile drag.
        let (s, gamma, forces) = py
            .detach(|| {
                let forces = if fast {
                    setup.prepared.vortex_forces_fast(mesh, &p, &deldes)?
                } else {
                    setup.prepared.vortex_forces(mesh, &p, &deldes)?
                };
                let gamma = setup.prepared.circulations(mesh, &p, &deldes)?;
                let s = s.map_or_else(|| setup.solve(&p, fast), Ok)?;
                Ok((s, gamma, forces))
            })
            .map_err(|e| solve_err(&e))?;
        let d = arrays(py, &setup.model, &s, setup.xyz_ref)?;
        let rows = |v: Vec<Vec<f64>>| {
            numpy::PyArray2::from_vec2(py, &v).map_err(|e| PyValueError::new_err(e.to_string()))
        };
        let vec = |v: Vec3| vec![v.x, v.y, v.z];
        let points = mesh.vortices.iter().map(|v| vec(v.center)).collect();
        d.set_item("gamma", numpy::PyArray1::from_vec(py, gamma))?;
        d.set_item("vortex_point", rows(points)?)?;
        d.set_item(
            "vortex_force",
            rows(forces.iter().map(|f| vec(f.force)).collect())?,
        )?;
        d.set_item("outputs", outputs(py, &s)?)?;
        if let (Some(side), Some(clamps)) = (side, clamps) {
            let cdw = state_cdw(side.cdw(&setup, &p, &s))?;
            side.add_to(py, &d, &setup.model, (&p, &s, cdw), &clamps, "state")?;
        }
        Ok(d)
    }

    // T1581.
    /// Trim run case `case` (from 1; the setup's own when left out) from
    /// a fresh state, as `volar solve` does: EXEC's Newton loop moves
    /// alpha, beta, the rates and the controls until each constraint of
    /// the run case holds, at the setup's Mach number, reference point
    /// and CDo. Returns a dict of `state` (`alpha`, `beta`, `wrot` and
    /// `delcon`, `evaluate`'s keywords), `outputs` (`evaluate`'s dict at
    /// that state) and `iterations`, the Newton steps taken. A trim that
    /// stops raises ValueError with AVL's message.
    /// `cl` or `alpha` (radians), one of them, replaces what the run case
    /// drives alpha by, as `volar trim --cl` does.
    /// `polars` names a side file of section polars: the trim then
    /// feels their drag and moments, as `volar trim --polars` trims, at
    /// the Reynolds numbers of the run case's velocity and density, and
    /// the dict has `clamped`, a dict per strip read past a table's edge
    /// (`strip` from 1, `cl`, `reynolds`, `mach`: which edge), named in a
    /// UserWarning too, and `re_range`, `re_range_at` and `swept` (the
    /// strips' smallest and largest Reynolds number, whose tables they read,
    /// and whether simple sweep theory was on, as `volar.solve` gives them).
    /// A side file that can't be read raises OSError.
    /// `karman_tsien=True` (with `kappa=`) goes with `polars` as in
    /// `volar.solve`, adds the same keys and gives the same warnings; so does
    /// `wave_drag=KAPPA`.
    #[pyo3(signature = (case = None, *, cl = None, alpha = None, polars = None, karman_tsien = false, kappa = None, wave_drag = None))]
    #[allow(clippy::too_many_arguments)]
    fn trim<'py>(
        &self,
        py: Python<'py>,
        case: Option<usize>,
        cl: Option<f64>,
        alpha: Option<f64>,
        polars: Option<std::path::PathBuf>,
        karman_tsien: bool,
        kappa: Option<f64>,
        wave_drag: Option<f64>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let m = &self.model;
        let case = case.unwrap_or(self.case);
        let mut run = RunConstraints {
            mach: self.mach,
            xyz_ref: self.xyz_ref,
            cdref: self.cdref,
            ..m.run_case(case)?
        };
        // T2615: the target instead of the run case's.
        let target = match (cl, alpha) {
            (Some(_), Some(_)) => {
                return Err(PyValueError::new_err("trim takes cl or alpha, not both"));
            }
            (Some(cl), None) => Some(("cl", Constraint::Cl, cl)),
            (None, Some(a)) => Some(("alpha", Constraint::Alpha, a.to_degrees())),
            (None, None) => None,
        };
        if let Some((name, constraint, value)) = target {
            if !value.is_finite() {
                return Err(PyValueError::new_err(format!("{name} must be finite")));
            }
            run.icon[Variable::Alpha as usize] = constraint.index();
            run.conval[constraint.index() - 1] = value;
        }
        if let Some(why) = volar_cli::modes_json::held_twice(&m.case.avl, &run.icon) {
            return Err(PyValueError::new_err(format!("run case {case}: {why}")));
        }
        let stopped = |e: TrimError| {
            let why = trim_why(&e, m, &run);
            PyValueError::new_err(format!("run case {case}: {why}"))
        };
        let name = m.case.avl_path.display();
        let args = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
        let (t, clamps) = match self.side(py, args, case, false)? {
            None => (self.trimmed(py, &run).map_err(stopped)?, None),
            Some(side) => {
                let t = self
                    .trimmed_with_polars(py, &run, &side.polars, &side.reynolds)
                    .map_err(|e| match e {
                        PolarTrimError::Trim(e) => stopped(e),
                        PolarTrimError::Spacing(e) => PyValueError::new_err(format!("{name}: {e}")),
                    })?;
                let clamps = self
                    .reading(&t.point, &t.solution, &side.polars, &side.reynolds)
                    .map_err(|e| {
                        PyValueError::new_err(format!("can't solve run case {case} of {name}: {e}"))
                    })?
                    .clamps;
                (t, Some((side, clamps)))
            }
        };
        let p = &t.point;
        let state = PyDict::new(py);
        state.set_item("alpha", p.alpha)?;
        state.set_item("beta", p.beta)?;
        state.set_item("wrot", [p.wrot.x, p.wrot.y, p.wrot.z])?;
        state.set_item("delcon", &p.delcon)?;
        let d = PyDict::new(py);
        d.set_item("state", state)?;
        d.set_item("outputs", outputs(py, &t.solution)?)?;
        d.set_item("iterations", t.steps.len())?;
        if let Some((side, clamps)) = clamps {
            let head = format!("run case {case} of {name}");
            let cdw = state_cdw(side.cdw(self, p, &t.solution))?;
            side.add_to(py, &d, m, (p, &t.solution, cdw), &clamps, &head)?;
        }
        Ok(d)
    }

    // T2634.
    /// The stability and control derivatives at `evaluate`'s state, without
    /// a run case or a trim: `volar.derivatives`' dict (its `case` is the
    /// setup's own run case), `axes` as there. At `trim()["state"]` it is
    /// what `volar.derivatives` returns for the case. `polars` (with
    /// `karman_tsien` and `kappa`) solves with a side file's section polars
    /// and adds the same keys as `evaluate`'s; not with `fast`.
    #[pyo3(signature = (alpha = 0.0, beta = 0.0, wrot = [0.0, 0.0, 0.0], delcon = None, *, designs = None, axes = "stability", fast = false, polars = None, karman_tsien = false, kappa = None, wave_drag = None))]
    #[allow(clippy::too_many_arguments)]
    fn derivatives<'py>(
        &self,
        py: Python<'py>,
        alpha: f64,
        beta: f64,
        wrot: [f64; 3],
        delcon: Option<Vec<f64>>,
        designs: Option<Designs>,
        axes: &str,
        fast: bool,
        polars: Option<std::path::PathBuf>,
        karman_tsien: bool,
        kappa: Option<f64>,
        wave_drag: Option<f64>,
    ) -> PyResult<Bound<'py, PyAny>> {
        use volar_cli::derivs_json::derivs_json;
        let kind = derivative_axes(axes)?;
        let args = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
        let setup = self.with_designs(designs)?;
        let p = setup.point(alpha, beta, wrot, delcon)?;
        let m = &setup.model;
        if let Some(side) = setup.side(py, args, setup.case, fast)? {
            let (s, clamps) = setup
                .solve_with_polars(py, &p, &side.polars, &side.reynolds)
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
            let v = json_loads(py, &derivs_json(&m.case.avl, kind, setup.case, &p, &s))?;
            let cdw = state_cdw(side.cdw(&setup, &p, &s))?;
            side.add_to(py, v.cast::<PyDict>()?, m, (&p, &s, cdw), &clamps, "state")?;
            return Ok(v);
        }
        let s = py
            .detach(|| setup.solve(&p, fast))
            .map_err(|e| solve_err(&e))?;
        json_loads(py, &derivs_json(&m.case.avl, kind, setup.case, &p, &s))
    }

    // T2710.
    /// The lift curve past stall, as `volar stall` sweeps it: every strip's
    /// lift held to its section polar by decambering, at each angle of
    /// attack of `alpha` (radians; one or several, in the order given, each
    /// state started from the one before, so begin below stall). `beta`,
    /// `wrot` and `delcon` are `evaluate`'s, and `polars` names the side file
    /// of section polars, read at the Reynolds numbers of the setup's run
    /// case; with its flap tables the strips a control moves stall on their
    /// deflection's polar. Returns a dict of numpy arrays, angles in radians: per angle
    /// `alpha`, `CL` (the airplane's from the decambered strips, on `Sref`),
    /// `CL_lattice` (the lattice's own, a solve's `CLff`), `CDvis` (the strips' profile drag), `Cm`
    /// (the pitching moment about the setup's reference point, from the
    /// strips' lift, drag and polars' cm) and `on_branch` (False for the nearest solution found,
    /// off the branch of the state before, and for one from the next solved angle), and
    /// `from_alpha`, the angle of the state that each was solved from (a later one where it
    /// comes back from the next solved angle; NaN from the strips as drawn and without a
    /// solution); per angle and strip `cl`, `cd`
    /// (its polar's at the angle its section sees, or its `CDCL`'s; NaN with
    /// neither), `decambering`, `alpha_eff` (the angle the section sees) and `stalled`;
    /// per strip `alpha_stall`, the angle of its polar's largest lift. A
    /// strip without a polar has NaN in `alpha_eff` and `alpha_stall`; an
    /// angle without a solution has NaN and False, and its reason in the
    /// list `message` (None otherwise). The list `warning` says past stall
    /// which of several possible solutions a state is. `CLmax` is a dict of
    /// the largest `CL` and its `alpha`, `first_peak` one of the peak at the
    /// stall where the lift climbs past that again (None elsewhere),
    /// `CLmin` one of the least `CL` of a wing that stalls upside down, with an
    /// angle past it among those given (None elsewhere),
    /// `CLmax_at_end` "least", "largest" or "only" where the largest lift is at
    /// that one of the angles given and may be larger beyond (None elsewhere),
    /// and `onset` one of where stall
    /// starts: `alpha`, `below` (the largest angle found with no strip
    /// stalled; None where the first state is stalled already, or with a
    /// `message` where no state nearer the start solves), `strip` (from 1) and
    /// `message`; None when no state is solved or stalled. `stalled_down` and `onset_down` are those of the
    /// strips stalled upside down, past their polar's least lift, on a wing in
    /// inverted flight or a tail with a download. Strips outside a polar table's Reynolds or Mach
    /// numbers give a UserWarning; with the run case's velocity 0 each table is
    /// read at its lowest Reynolds number. `karman_tsien=True` takes polars measured
    /// at Mach 0 to the setup's Mach number by the Karman-Tsien rule; the
    /// dict then has `karman_tsien`, and at the largest `CL` the strips (from
    /// 1) past their Korn critical Mach number, `critical_mach_strips`, and
    /// near it, `near_critical_strips`, with a UserWarning naming each kind
    /// (`kappa=` sets the technology factor, 0.87 when left out).
    /// `induced_drag=True` adds `CDind`, the airplane's induced drag coefficient
    /// from the strips' lift and their wake, and `best_glide`, the largest
    /// `CL / (CDvis + CDind)` as a dict of `CL/CD`, `alpha` and `at_end`
    /// ("least", "largest" or "only" where that is an end of the angles
    /// given, else None), with `no_solution` ("below", "above" or "both") where
    /// the next angle given on that side has none, so that the glide may be
    /// better there, or None where no angle lifts; with `refine=True` it
    /// has `refined` too, between the angles given: the best `CL/CD` in steps
    /// of 0.05 degrees, its `alpha`, `from`, `to`, `trim` and `from_stalled` as
    /// in the dict of the same name. `other_drag=CD` counts the drag coefficient
    /// of what has no strips, such as a fuselage, in these `CL/CD` too, and
    /// stands in the dict (`volar stall --other-drag`); without it,
    /// `left_out_CDo` is the run case's `CDo` where that is not zero. Where the
    /// run case or the mass file gives a mass, a gravity and a density, `speed`
    /// is that of the steady glide there and `sink` how fast it loses height,
    /// in the units of the run case; `refined` has its own two. Then
    /// `least_sink` is a dict of the glide that loses height the most slowly:
    /// `sink`, `speed`, `alpha`, `CL/CD` and `at_end`, and with `refine=True`
    /// its own `refined`. `speed_polar=True` adds
    /// both at every angle, the arrays `speed` and `sink` (`volar stall
    /// --speed-polar`), NaN where the wing does not lift.
    /// `own_speed=True` reads the polars of each angle at the Reynolds
    /// numbers of the speed that the airplane flies at there, a steady glide
    /// that carries its weight, instead of the run case's (`volar stall
    /// --own-speed`), for a side file with polars at several, and where they
    /// have several Mach numbers at that speed's: the array
    /// `own_speed` has these speeds, NaN where the wing does not lift and the
    /// run case's velocity stands in.
    /// `damping=True` adds per angle the roll damping `Clp` about the
    /// stability axis and each control's rolling moment per degree,
    /// `Cl_d(NAME)`, and the yawing moments of the same roll and controls
    /// with the strips' drag, `Cnp` and `Cn_d(NAME)`, and both moments of a
    /// yaw rate, `Clr` and `Cnr`; NaN without a solution. With a flap table for the control the change of its
    /// strips' polars counts. `roll_reversals` then says from which angles on
    /// the rolls turn round past stall: a dict of `Clp`, where a roll drives
    /// itself, or None, and `Cl_d`, a dict of the controls that roll the other
    /// way than below stall; each is a dict of `alpha`, the least such angle,
    /// and `except`, at how many larger ones it does not hold.
    /// `roll_reversals_down` is the same going down, for a wing that stalls
    /// upside down, or None.
    /// `autorotation=True` adds the steady roll rate p'b/2V that a dropped
    /// wing settles at, quasi-steady, with the right wing dropped,
    /// `p'b/2V_right`, and the left, `p'b/2V_left`, and the rates from which
    /// the roll drives itself, `from_right` and `from_left`; NaN where every
    /// roll dies out. A roll whose steady rate was not found has only the
    /// second, and a UserWarning says why. `Cn_right` and `Cn_left` are the
    /// yawing moments in those two rolls, positive for the nose to the right.
    /// `autorotation_from` is then the least
    /// angle from which on every angle given has such a rate, or None, and
    /// `autorotation_down_from`, for a wing that stalls upside down, the largest
    /// from which on down every one has.
    /// `autorotation="all"` also gives the faster rates that a harder push
    /// takes the wing to, `faster_right` and `faster_left`: per angle a list
    /// of pairs, the rate that the push has to pass and the one the wing then
    /// settles at; `faster_Cn_right` and `faster_Cn_left` list the yawing
    /// moments in those rolls.
    /// `cm_zero="elevator"` has that control hold the pitching moment at zero
    /// at every angle, from its deflection in `delcon` on, and adds its
    /// deflection (degrees) as `trim(elevator)`, NaN without a solution; a
    /// UserWarning then says between which angles it holds the moment and why
    /// not further, and another names a second deflection that holds it with
    /// more lift. With
    /// a flap table for it a strip that it moves has another polar at each
    /// angle, and NaN in `alpha_stall`. `cm_zero=("elevator", -25, 15)` gives
    /// its stops too (degrees), and adds `stops`, a dict with them, `min` and
    /// `max`, the largest lift that it holds between them, `CLmax` (as the
    /// largest lift of all is given), and the angles about that one, `from`
    /// and `to`, where it stays between them; None where it does at no angle.
    /// `extend_polars=True` carries every polar that ends past stall on to 90
    /// degrees with Viterna and Corrigan's formulas, and a UserWarning says
    /// from which angles the polars are made up; per angle and strip `made_up`
    /// is then True where a section sees an angle past its own polar's end.
    /// `refine=True` also looks for the largest lift (or the first peak, where
    /// there is one) in steps of 0.05 degrees about where the angles have it,
    /// as `volar stall --refine` does, and adds `refined`: a dict with its `CL`
    /// and `alpha`, the ends of that search, `from` and `to`, `of` ("CLmax" or
    /// "first_peak"), with `cm_zero` the control's deflection, `trim`, and
    /// `from_stalled`, True, where strips are stalled at `from` already, so that
    /// smaller angles may have more lift; None where there is no angle on both
    /// sides. `refined_least` is the same for `CLmin`, from the larger angle to
    /// the smaller, or None without one.
    /// `deflections={"flap": [0, 10, 20]}` sweeps `alpha` once for each of
    /// these deflections of one control (degrees, in place of the one in
    /// `delcon`), side by side, and returns a list with the dict of each.
    /// Its warnings and errors name the deflection.
    /// `xyz_ref=[[0.2, 0, 0], [0.4, 0, 0]]` does the same for each of these
    /// places of the center of gravity, in place of the setup's own: the lift
    /// stays, the moment and what holds it change. A list too, and not with
    /// `deflections`.
    /// `at_cl=0.8` also looks for the angle that carries this lift, between
    /// the angles of `alpha` and from the one nearest to 0 on, so before the
    /// stall, as `volar stall --at-cl` does. `at_CL` is then a dict with that
    /// `CL`, `alpha`, `CDvis`, `Cm` and how many strips are `stalled` there,
    /// with `induced_drag` `CDind`, with `cm_zero` the control's deflection,
    /// `trim`, and `message`, None; where no angle carries it `alpha` is None
    /// and `message` says why. For a list of lifts it is a list of such
    /// dicts.
    #[pyo3(signature = (alpha, beta = 0.0, wrot = [0.0, 0.0, 0.0], delcon = None, *, polars, karman_tsien = false, kappa = None, induced_drag = false, other_drag = None, speed_polar = false, own_speed = false, damping = false, autorotation = Rolls::None, cm_zero = None, extend_polars = false, refine = false, deflections = None, at_cl = None, xyz_ref = None))]
    #[allow(clippy::too_many_arguments)]
    fn stall<'py>(
        &self,
        py: Python<'py>,
        alpha: Alphas,
        beta: f64,
        wrot: [f64; 3],
        delcon: Option<Vec<f64>>,
        polars: std::path::PathBuf,
        karman_tsien: bool,
        kappa: Option<f64>,
        induced_drag: bool,
        other_drag: Option<f64>,
        speed_polar: bool,
        own_speed: bool,
        damping: bool,
        autorotation: Rolls,
        cm_zero: Option<Held>,
        extend_polars: bool,
        refine: bool,
        deflections: Option<std::collections::HashMap<String, Alphas>>,
        at_cl: Option<Alphas>,
        xyz_ref: Option<Vec<[f64; 3]>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let mut args = SideArgs::new(Some(polars.clone()), karman_tsien, (kappa, None), None)?;
        args.extended = extend_polars;
        let at_cl = lifts(at_cl)?;
        check_other_drag(induced_drag, other_drag)?;
        let unit_lift_speed = (induced_drag || own_speed)
            .then(|| volar_cli::stall_at_speed::unit_lift_speed(&self.model.case, self.case))
            .flatten();
        check_speed_polar(speed_polar, induced_drag)?;
        if speed_polar && unit_lift_speed.is_none() {
            return Err(lacks_speed(&self.model.case, self.case));
        }
        let own_speed = own_speeds(&self.model.case, self.case, own_speed)?;
        let one = xyz_ref.is_none() && deflections.is_none();
        if self.prepared.force_options() != ForceOptions::default() {
            return Err(PyValueError::new_err(
                "stall takes a setup without force options (trailing_legs, profile_drag, \
                 body_velocity)",
            ));
        }
        let alphas = alpha.list()?;
        let m = &self.model;
        let point = self.point(0.0, beta, wrot, delcon)?;
        // The search takes no design variables of its own.
        let twisted;
        let prep = if self.deldes.iter().all(|&d| d == 0.0) {
            &*self.prepared
        } else {
            twisted = RustPrepared::clone(&self.prepared).twisted(&self.deldes);
            &twisted
        };
        let name = m.case.avl_path.display().to_string();
        let (cm_zero, stops) = held_control(&m.case.avl, &name, cm_zero)?;
        let wanted = StallWanted {
            induced: induced_drag,
            other_drag,
            unit_lift_speed,
            own_speed,
            damping,
            autorotation: autorotation != Rolls::None,
            faster_rolls: autorotation == Rolls::All,
            cm_zero,
            stops,
            also_held: true,
            refine,
            at_cl: &at_cl.0,
            at_speed: &[],
        };
        let states = match (&deflections, &xyz_ref) {
            (None, None) => vec![(String::new(), point)],
            (Some(of), None) => at_deflections(&m.case.avl, &name, (of, cm_zero), &point)?,
            (None, Some(places)) => about(places, &point)?,
            (Some(_), Some(_)) => {
                return Err(PyValueError::new_err(
                    "only one of deflections and xyz_ref may be given",
                ));
            }
        };
        let turning = damping || autorotation != Rolls::None || wrot != [0.0; 3];
        let setups = match &xyz_ref {
            None => Vec::new(),
            Some(places) => py
                .detach(|| self.about(places, turning))
                .map_err(|e| solve_err(&e))?,
        };
        let prep = match &setups[..] {
            [] => vec![prep; states.len()],
            setups => setups.iter().collect(),
        };
        let tables = stall_tables(
            py, m, &prep, self.case, &states, &alphas, &polars, &args, wanted,
        )?;
        let dicts = tables.into_iter().map(|(mut table, critical)| {
            table.speed_polar = speed_polar;
            stall_items(py, &table, critical, &alphas, (refine, at_cl.1))
        });
        let mut dicts = dicts.collect::<PyResult<Vec<_>>>()?;
        if one {
            return Ok(dicts.remove(0).into_any());
        }
        Ok(pyo3::types::PyList::new(py, dicts)?.into_any())
    }

    /// Solve many states at once, in parallel over the states, each as
    /// `evaluate` solves it (bit for bit; with `fast`, as
    /// `Prepared::solve_batch`): `states` is a list of dicts with any of
    /// `evaluate`'s state keywords, or one dict of arrays over the states
    /// (`{"alpha": alphas, "delcon": rows}`; a number, or one row, is the
    /// same for all; `designs` is a dict of such by name). Returns one dict per state, in order;
    /// a state that fails raises ValueError naming its index. With `polars`
    /// (and `karman_tsien` and `kappa`) each is solved with the side file's
    /// section polars as `evaluate` does, its warnings naming its index.
    /// `columns=["CL", "CD"]` returns instead a dict of those outputs, each a
    /// numpy array with a number per state.
    #[pyo3(signature = (states, *, fast = false, polars = None, karman_tsien = false, kappa = None, wave_drag = None, columns = None))]
    #[allow(clippy::too_many_arguments)]
    fn evaluate_batch<'py>(
        &self,
        py: Python<'py>,
        states: StateList<'py>,
        fast: bool,
        polars: Option<std::path::PathBuf>,
        karman_tsien: bool,
        kappa: Option<f64>,
        wave_drag: Option<f64>,
        columns: Option<Vec<String>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let args = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
        let states = self.states(py, &states)?;
        let side = self.side(py, args, self.case, fast)?;
        let answer = |k: usize, (s, with_side): &SolvedState, told: bool| {
            let d = outputs(py, s)?;
            if told {
                self.add_side_of(py, &d, (k, &states[k].point, s), side.as_ref(), with_side)?;
            }
            Ok(d)
        };
        self.batch(py, &states, side.as_ref(), fast, columns.as_deref(), answer)
    }

    // T2708.
    /// `derivatives` at many states, solved in parallel as `evaluate_batch`
    /// solves them: `states` is its list of dicts or dict of arrays, and each state's dict,
    /// in order, is what `derivatives` gives there (bit for bit; with
    /// `fast`, as `Prepared::solve_batch`), for a stability table over
    /// many angles. A state that fails raises ValueError naming its index.
    /// `axes`, `polars`, `karman_tsien`, `kappa` and `wave_drag` are
    /// `derivatives`', the warnings naming the state's index.
    /// `columns=["CLa", "Cma"]` returns instead a dict of those derivatives,
    /// each a numpy array with a number per state (NaN where the dict has
    /// None); `neutral_point`, `static_margin` and `spiral` are columns too, and `CL_d(NAME)`
    /// and `CL_g(NAME)` a control's and a design variable's.
    #[pyo3(signature = (states, *, axes = "stability", fast = false, polars = None, karman_tsien = false, kappa = None, wave_drag = None, columns = None))]
    #[allow(clippy::too_many_arguments)]
    fn derivatives_batch<'py>(
        &self,
        py: Python<'py>,
        states: StateList<'py>,
        axes: &str,
        fast: bool,
        polars: Option<std::path::PathBuf>,
        karman_tsien: bool,
        kappa: Option<f64>,
        wave_drag: Option<f64>,
        columns: Option<Vec<String>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        use volar_cli::derivs_json::derivs_json;
        let kind = derivative_axes(axes)?;
        let args = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
        let states = self.states(py, &states)?;
        let side = self.side(py, args, self.case, fast)?;
        let answer = |k: usize, (s, with_side): &SolvedState, told: bool| {
            let file = &self.model.case.avl;
            let v = json_loads(py, &derivs_json(file, kind, self.case, &states[k].point, s))?;
            let d = v.cast_into::<PyDict>()?;
            if told {
                self.add_side_of(py, &d, (k, &states[k].point, s), side.as_ref(), with_side)?;
            }
            Ok(d)
        };
        self.batch(py, &states, side.as_ref(), fast, columns.as_deref(), answer)
    }
}

/// The states of `evaluate_batch`: a dict of arrays, or a list of dicts.
#[derive(FromPyObject)]
enum StateList<'py> {
    #[pyo3(transparent)]
    Arrays(Bound<'py, PyDict>),
    #[pyo3(transparent)]
    Dicts(Vec<Bound<'py, PyDict>>),
}

/// Refuses a key that no state has, the message after `head`.
fn state_keys(state: &Bound<'_, PyDict>, head: &str) -> PyResult<()> {
    let known = ["alpha", "beta", "wrot", "delcon", "designs"];
    for key in state.keys() {
        let key: String = key.extract()?;
        if !known.contains(&key.as_str()) {
            let hint = volar_io::sweep::name_hint(&key, &known);
            let message = format!("{head}unknown key {key:?}{hint}");
            return Err(PyValueError::new_err(message));
        }
    }
    Ok(())
}

/// The numbers of a state's dict by the names `columns=` takes: its own
/// (None is NaN), its `derivatives`, and those of each control `NAME` as
/// `CL_d(NAME)` and each design variable as `CL_g(NAME)`.
fn state_numbers(d: &Bound<'_, PyDict>) -> PyResult<Vec<(String, f64)>> {
    let mut numbers = Vec::new();
    let mut add = |of: &Bound<'_, PyDict>, end: &str| -> PyResult<()> {
        for (key, value) in of {
            if value.is_none() || value.is_instance_of::<pyo3::types::PyFloat>() {
                let value = if value.is_none() {
                    f64::NAN
                } else {
                    value.extract()?
                };
                numbers.push((format!("{key}{end}"), value));
            }
        }
        Ok(())
    };
    add(d, "")?;
    if let Some(of) = d.get_item("derivatives")? {
        add(of.cast::<PyDict>()?, "")?;
    }
    for (list, letter) in [("controls", 'd'), ("designs", 'g')] {
        let Some(list) = d.get_item(list)? else {
            continue;
        };
        for of in list.try_iter()? {
            let of = of?.cast_into::<PyDict>()?;
            let name = of.get_item("name")?;
            let name: String = name.map_or(Ok(String::new()), |n| n.extract())?;
            add(&of, &format!("_{letter}({name})"))?;
        }
    }
    Ok(numbers)
}

/// A state of `evaluate_batch`, and the setup with its design variables.
struct State {
    setup: Prepared,
    point: OperatingPoint,
}

/// A state's solution, and with a side file the strips read past a table's
/// edge and the wave drag's share of CD.
type SolvedState = (Solution, Option<(StripClamps, Option<f64>)>);

impl Prepared {
    // T2993.
    /// `answer` of each of `states` solved: a list of their dicts, or
    /// with `columns` a dict of those numbers' arrays. `answer` takes the
    /// state's index, its solution and whether to add the side file's keys
    /// and give its warnings. A name that is no column is refused after the
    /// first state, before the others are solved.
    fn batch<'py>(
        &self,
        py: Python<'py>,
        states: &[State],
        side: Option<&StateSide>,
        fast: bool,
        columns: Option<&[String]>,
        answer: impl Fn(usize, &SolvedState, bool) -> PyResult<Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let wave = side.is_some_and(|s| s.polars.span.wave_drag.is_some());
        if let (Some(columns), Some(first)) = (columns, states.get(..1)) {
            let numbers = state_numbers(&answer(
                0,
                &Self::solve_states(py, first, side, fast)?[0],
                false,
            )?)?;
            let cdw = wave.then_some("cdw");
            let known: Vec<&str> = numbers.iter().map(|(n, _)| n.as_str()).chain(cdw).collect();
            if let Some(name) = columns.iter().find(|c| !known.contains(&c.as_str())) {
                let hint = volar_io::sweep::name_hint(name, &known);
                return Err(PyValueError::new_err(format!(
                    "columns: {name:?} is none of {}{hint}",
                    known.join(", ")
                )));
            }
        }
        let solved = Self::solve_states(py, states, side, fast)?;
        let answers = solved.iter().enumerate();
        let Some(columns) = columns else {
            let list = pyo3::types::PyList::empty(py);
            for (k, s) in answers {
                list.append(answer(k, s, true)?)?;
            }
            return Ok(list.into_any());
        };
        let mut values = vec![Vec::with_capacity(states.len()); columns.len()];
        for (k, s) in answers {
            let numbers: std::collections::HashMap<String, f64> =
                state_numbers(&answer(k, s, true)?)?.into_iter().collect();
            for (column, name) in values.iter_mut().zip(columns) {
                column.push(numbers.get(name).copied().unwrap_or(f64::NAN));
            }
        }
        let d = PyDict::new(py);
        for (name, column) in columns.iter().zip(values) {
            d.set_item(name, numpy::PyArray1::from_vec(py, column))?;
        }
        Ok(d.into_any())
    }

    /// The states `evaluate_batch` is given, a message naming the first that
    /// is wrong.
    fn states(&self, py: Python<'_>, states: &StateList<'_>) -> PyResult<Vec<State>> {
        let states = match states {
            StateList::Dicts(states) => states,
            StateList::Arrays(table) => return self.state_arrays(py, table),
        };
        let mut solved = Vec::with_capacity(states.len());
        for (k, s) in states.iter().enumerate() {
            let head = format!("state {k}: ");
            state_keys(s, &head)?;
            let get = |key: &str| -> PyResult<Option<Bound<'_, PyAny>>> { s.get_item(key) };
            let alpha = get("alpha")?
                .map(|v| v.extract())
                .transpose()?
                .unwrap_or(0.0);
            let beta = get("beta")?
                .map(|v| v.extract())
                .transpose()?
                .unwrap_or(0.0);
            let wrot = get("wrot")?
                .map(|v| v.extract())
                .transpose()?
                .unwrap_or([0.0; 3]);
            let delcon = get("delcon")?.map(|v| v.extract()).transpose()?;
            let designs: Option<Designs> = get("designs")?.map(|v| v.extract()).transpose()?;
            let named = |e: PyErr| PyValueError::new_err(format!("{head}{}", e.value(py)));
            solved.push(State {
                point: self.point(alpha, beta, wrot, delcon).map_err(named)?,
                setup: self.with_designs(designs).map_err(named)?,
            });
        }
        Ok(solved)
    }

    // T3034.
    /// The states of a dict of arrays: `alpha` and `beta` a number each or
    /// one per state, as each of `designs`' values, `wrot` and `delcon` a row
    /// of numbers or one per state.
    fn state_arrays(&self, py: Python<'_>, table: &Bound<'_, PyDict>) -> PyResult<Vec<State>> {
        state_keys(table, "states: ")?;
        let refuse = |why: String| Err(PyValueError::new_err(format!("states: {why}")));
        let named = |e: PyErr| PyValueError::new_err(format!("states: {}", e.value(py)));
        let asarray = py.import("numpy")?.getattr("asarray")?;
        // Each key's rows, and whether it is one row for every state.
        let mut columns = Vec::<(String, bool, Vec<Vec<f64>>)>::new();
        let mut values = Vec::new();
        for (key, width) in [
            ("alpha", None),
            ("beta", None),
            ("wrot", Some(3)),
            ("delcon", Some(self.model.mesh.n_controls)),
        ] {
            if let Some(value) = table.get_item(key)? {
                values.push((key.to_string(), width, value));
            }
        }
        let designs = table.get_item("designs")?;
        let designs: std::collections::BTreeMap<String, Bound<'_, PyAny>> =
            designs.map_or_else(|| Ok(Default::default()), |d| d.extract())?;
        let names: Vec<String> = designs.keys().cloned().collect();
        let of_design = |name: &str| format!("designs[{name:?}]");
        // An unknown name is refused also when there is no state.
        let zeros = names.iter().map(|n| (n.clone(), 0.0)).collect();
        self.with_designs(Some(zeros)).map_err(named)?;
        for (name, value) in designs {
            values.push((of_design(&name), None, value));
        }
        for (key, width, value) in values {
            let value = asarray.call1((value, "float64"))?;
            let mut shape: Vec<usize> = value.getattr("shape")?.extract()?;
            if let Some(width) = width {
                match shape.pop() {
                    None => return refuse(format!("{key} is a number, not rows of {width}")),
                    Some(n) if n != width => {
                        return refuse(format!("{key} has rows of {n} numbers, not {width}"));
                    }
                    Some(_) => {}
                }
            }
            let rows = match shape[..] {
                [] => vec![value.call_method0("ravel")?.extract()?],
                [_] if width.is_some() => value.call_method0("tolist")?.extract()?,
                [_] => {
                    let numbers: Vec<f64> = value.extract()?;
                    numbers.into_iter().map(|x| vec![x]).collect()
                }
                _ => {
                    let n = shape.len();
                    return refuse(format!("{key} has {n} dimensions for the states, not one"));
                }
            };
            columns.push((key, shape.is_empty(), rows));
        }
        let mut lengths = columns
            .iter()
            .filter(|c| !c.1)
            .map(|c| (c.0.as_str(), c.2.len()));
        let count = lengths.next();
        if let (Some((first, n)), Some((key, m))) =
            (count, lengths.find(|l| Some(l.1) != count.map(|c| c.1)))
        {
            return refuse(format!(
                "the lengths of {first} ({n}) and {key} ({m}) differ"
            ));
        }
        let row = |key: &str, k: usize| {
            let (_, constant, rows) = columns.iter().find(|c| c.0 == key)?;
            Some(&rows[if *constant { 0 } else { k }])
        };
        (0..count.map_or(1, |c| c.1))
            .map(|k| {
                let number = |key: &str| row(key, k).map_or(0.0, |r| r[0]);
                let wrot = row("wrot", k).map_or([0.0; 3], |r| [r[0], r[1], r[2]]);
                let delcon = row("delcon", k).cloned();
                let value = |name: &String| (name.clone(), number(&of_design(name)));
                let designs = names.iter().map(value).collect();
                Ok(State {
                    point: self.point(number("alpha"), number("beta"), wrot, delcon)?,
                    setup: self.with_designs(Some(designs)).map_err(named)?,
                })
            })
            .collect()
    }

    /// Every one of `states` solved in parallel, with `side`'s section
    /// polars or without (`fast` or exact); a ValueError names the first
    /// state that fails.
    fn solve_states(
        py: Python<'_>,
        states: &[State],
        side: Option<&StateSide>,
        fast: bool,
    ) -> PyResult<Vec<SolvedState>> {
        use rayon::prelude::*;
        let solved: Vec<Result<SolvedState, String>> = py.detach(|| {
            if let Some(side) = side {
                let polars = Some(&side.polars.span);
                let solve = |State { setup, point }: &State| {
                    let m = &setup.model;
                    let (s, clamps) = solve_with_span_polars_clamps(
                        &setup.prepared,
                        &m.case.avl,
                        &m.mesh,
                        point,
                        &setup.deldes(),
                        polars,
                        &side.reynolds,
                    )?;
                    let cdw = side.cdw(setup, point, &s)?;
                    Ok((s, Some((clamps, cdw))))
                };
                let solve = |s| solve(s).map_err(|e: PolarSolveError| e.to_string());
                return states.par_iter().map(solve).collect();
            }
            if let (true, Some(first)) = (fast, states.first()) {
                // Built once, before the states race for them.
                let _ = first.setup.prepared.unit_velocities();
            }
            let solve = |s: &State| s.setup.solve(&s.point, fast).map(|s| (s, None));
            let solve = |s| solve(s).map_err(|e| e.to_string());
            states.par_iter().map(solve).collect()
        });
        let failed = |(k, e)| PyValueError::new_err(format!("state {k}: {e}"));
        solved
            .into_iter()
            .enumerate()
            .map(|(k, r)| r.map_err(|e| failed((k, e))))
            .collect()
    }

    /// What `side` adds to the dict `d` of state `k`, solved at `point`.
    fn add_side_of(
        &self,
        py: Python<'_>,
        d: &Bound<'_, PyDict>,
        (k, point, solution): (usize, &OperatingPoint, &Solution),
        side: Option<&StateSide>,
        with_side: &Option<(StripClamps, Option<f64>)>,
    ) -> PyResult<()> {
        let (Some(side), Some((clamps, cdw))) = (side, with_side) else {
            return Ok(());
        };
        let head = format!("state {k}");
        side.add_to(py, d, &self.model, (point, solution, *cdw), clamps, &head)
    }
}

/// The lift curves past stall at the angles `alphas` (radians) about each of
/// the `states`, each with its setup of `prepared`, of run case `case` (T3072: with its name for messages, empty
/// or like `flap 10 deg: `), with the side file `side`, and with the
/// Karman-Tsien rule the lists of the strips past and near their critical
/// Mach number at the largest lift. Its notes are UserWarnings.
#[allow(clippy::too_many_arguments)]
fn stall_tables(
    py: Python<'_>,
    m: &Loaded,
    prepared: &[&RustPrepared],
    case: usize,
    states: &[(String, OperatingPoint)],
    alphas: &[f64],
    side: &std::path::Path,
    args: &SideArgs,
    wanted: StallWanted,
) -> PyResult<
    Vec<(
        volar_cli::stall_table::StallTable,
        Option<serde_json::Value>,
    )>,
> {
    let mut polars = read_side_with_flaps(py, m, side)?;
    polars.span.karman_tsien = args.karman_tsien;
    let reynolds = stall_reynolds(m, case, &polars)?;
    let head = format!("run case {case} of {}", m.case.avl_path.display());
    let own = args.extended.then(|| polars.clone());
    args.extend(py, &mut polars, &head)?;
    use volar_cli::stall_table::{other_speed_note, own_mach_note};
    let solved = |((_, point), prepared): (&(String, OperatingPoint), &&RustPrepared)| {
        let model = (&m.case.avl, &m.mesh);
        let mut table = volar_cli::stall_table::stall_table(
            prepared,
            model,
            (&polars.span, &polars.flaps),
            &reynolds,
            point,
            alphas,
            wanted,
        )?;
        if let Some(own) = &own {
            let at = (point.mach, &point.delcon[..]);
            let own = (&own.span, &own.flaps[..]);
            table.carried_on(model, own, &reynolds, at)?;
        }
        Ok::<_, String>(table)
    };
    // T3072: side by side.
    use rayon::prelude::*;
    let tables: Vec<_> = py.detach(|| states.par_iter().zip(prepared).map(solved).collect());
    let degrees: Vec<f64> = alphas.iter().map(|a| a.to_degrees()).collect();
    let mut out = Vec::with_capacity(states.len());
    // T4009: what `own_speed=True` would read the polars with, where it can.
    let velocity = own_speeds(&m.case, case, true).ok().flatten();
    for (table, (at, point)) in tables.into_iter().zip(states) {
        let table = table.map_err(|e| PyValueError::new_err(format!("{head}: {at}{e}")))?;
        let notes = [
            table.clamp_note(),
            table.speed_clamp_note(),
            table.bare_flap_note(),
            velocity.and_then(|v| other_speed_note([&table], v, "own_speed=True")),
            own_mach_note([&table], point.mach),
            table.spin_note(&degrees),
            table.held_line(),
            table.other_line(),
        ];
        for note in notes.into_iter().flatten() {
            warn(py, format!("{head}: {at}{note}"))?;
        }
        if !args.karman_tsien {
            out.push((table, None));
            continue;
        }
        use volar_cli::critical::{add_lists_json, critical_notes, thickness_ratios};
        let t = thickness_ratios(&m.case.avl, &m.case.avl_path)
            .map_err(|e| PyValueError::new_err(format!("{head}: {e}")))?;
        let rows = table.criticals_at_clmax(&m.mesh, &t, args.kappa);
        let mut v = serde_json::json!({"karman_tsien": true});
        add_lists_json(&mut v, &rows, point.mach);
        let machs: Vec<f64> = rows.iter().map(|r| r.mach).collect();
        for note in critical_notes(&machs, point.mach) {
            warn(py, format!("{head}: {at}at the largest CL, {note}"))?;
        }
        out.push((table, Some(v)));
    }
    Ok(out)
}

/// The states of `Prepared.stall`'s `deflections` (T3072): `point` with each
/// deflection of the one control in turn, with its name for messages.
fn at_deflections(
    file: &volar_io::avl::AvlFile,
    name: &str,
    (deflections, cm_zero): (&std::collections::HashMap<String, Alphas>, Option<usize>),
    point: &OperatingPoint,
) -> PyResult<Vec<(String, OperatingPoint)>> {
    let refused = |message: String| Err(PyValueError::new_err(message));
    let mut of = deflections.iter();
    let (Some((control, list)), None) = (of.next(), of.next()) else {
        let n = deflections.len();
        return refused(format!("deflections needs one control, not {n}"));
    };
    let i = control_index(&file.control_names(), control, name).map_err(PyValueError::new_err)?;
    if cm_zero == Some(i) {
        return refused(format!(
            "cm_zero: deflections sets the deflection of {control}"
        ));
    }
    let list = match list {
        Alphas::One(deg) => std::slice::from_ref(deg),
        Alphas::Many(list) => &list[..],
    };
    if list.is_empty() {
        return refused(format!("deflections: the list of {control} is empty"));
    }
    if list.iter().any(|deg| !deg.is_finite()) {
        return refused(format!("deflections: {control} must be finite"));
    }
    let at = |&deg: &f64| {
        let mut point = point.clone();
        point.delcon[i] = deg;
        (format!("{control} {deg} deg: "), point)
    };
    Ok(list.iter().map(at).collect())
}

/// The states of `Prepared.stall`'s `xyz_ref` (T3738): `point` about each of
/// the places, with the place for messages.
fn about(places: &[[f64; 3]], point: &OperatingPoint) -> PyResult<Vec<(String, OperatingPoint)>> {
    if places.is_empty() {
        return Err(PyValueError::new_err(
            "xyz_ref: the list of places is empty",
        ));
    }
    if places.iter().flatten().any(|x| !x.is_finite()) {
        return Err(PyValueError::new_err("xyz_ref must be finite"));
    }
    let at = |&place: &[f64; 3]| {
        let mut point = point.clone();
        point.xyz_ref = place;
        let [x, y, z] = place;
        (format!("about [{x}, {y}, {z}]: "), point)
    };
    Ok(places.iter().map(at).collect())
}

/// `Prepared.stall`'s dict of a table at the angles `alphas` (radians), with
/// what [`stall_tables`] gave beside it and with `refine` the largest lift
/// between the angles.
fn stall_items<'py>(
    py: Python<'py>,
    table: &volar_cli::stall_table::StallTable,
    critical: Option<serde_json::Value>,
    alphas: &[f64],
    (refine, several_lifts): (bool, bool),
) -> PyResult<Bound<'py, PyDict>> {
    let d = stall_dict(py, table)?;
    roll_items(py, &d, table)?;
    if let Some(stops) = stops_dict(py, table, |a| a, alphas)? {
        d.set_item("stops", stops)?;
    }
    if refine {
        refined_items(py, &d, table, |a| a)?;
    }
    at_cl_item(py, &d, table, several_lifts, |a| a)?;
    // T3714: from which angles the rolls turn round, and going down.
    if table.roll.is_some() {
        let found = table.roll_reversals();
        for (key, down) in [("roll_reversals", false), ("roll_reversals_down", true)] {
            let side: Vec<_> = found.iter().filter(|r| r.down == down).collect();
            if down && side.is_empty() {
                d.set_item(key, py.None())?;
                continue;
            }
            let (of, controls) = (PyDict::new(py), PyDict::new(py));
            of.set_item(volar_cli::stall_table::DAMPING, py.None())?;
            for r in side {
                let at = PyDict::new(py);
                at.set_item("alpha", alphas[r.from])?;
                at.set_item("except", r.except)?;
                match &r.control {
                    None => of.set_item(volar_cli::stall_table::DAMPING, at)?,
                    Some(name) => controls.set_item(name, at)?,
                }
            }
            of.set_item("Cl_d", controls)?;
            d.set_item(key, of)?;
        }
    }
    // T3417: the least angle with a steady roll from there on.
    if table.spins.is_some() {
        d.set_item("autorotation_from", table.rolls_from().map(|k| alphas[k]))?;
        // T3551: and going down, for a wing that stalls upside down.
        let down = table.rolls_down_from().map(|k| alphas[k]);
        d.set_item("autorotation_down_from", down)?;
    }
    if let Some(v) = critical {
        for (key, v) in v.as_object().into_iter().flatten() {
            d.set_item(key, json_loads(py, v)?)?;
        }
    }
    Ok(d)
}

/// What `volar.stall_polar` has a row for.
enum StallRows<'a> {
    /// Each deflection of a control (T3052).
    Control(&'a str, &'a [f64]),
    /// Each place of the center of gravity (T3465): its state and solutions,
    /// or why its run case does not trim.
    Places(
        &'a [f64],
        &'a [Result<(OperatingPoint, RustPrepared), String>],
    ),
}

/// `volar.stall_polar` with a row for each deflection of a control, about the
/// state `point`, or for each place of the center of gravity: `volar stall
/// --control NAME=LIST`'s and `--cg LIST`'s columns.
#[allow(clippy::too_many_arguments)]
fn stall_deflections<'py>(
    py: Python<'py>,
    m: &Loaded,
    prepared: &RustPrepared,
    case: usize,
    point: &OperatingPoint,
    alphas: &[f64],
    side: &std::path::Path,
    args: &SideArgs,
    rows: StallRows<'_>,
    (cm_zero, stops): (Option<usize>, Option<(f64, f64)>),
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::PyArray1;
    use volar_cli::critical::{critical_notes, thickness_ratios};
    use volar_cli::stall_deflections::StallDeflections;
    use volar_cli::stall_table::StallTable;
    let name = m.case.avl_path.display().to_string();
    let index = match rows {
        StallRows::Control(control, _) => {
            control_index(&m.case.avl.control_names(), control, &name)
                .map_err(PyValueError::new_err)?
        }
        StallRows::Places(..) => 0,
    };
    let mut polars = read_side_with_flaps(py, m, side)?;
    polars.span.karman_tsien = args.karman_tsien;
    let reynolds = stall_reynolds(m, case, &polars)?;
    let head = format!("run case {case} of {name}");
    // T4003: what the curves of each setting have and the table has no column for.
    let wanted = args.each.clone().unwrap_or_default();
    let (damping, rolls) = (wanted.damping, wanted.rolls);
    let half = volar_cli::stall_table::half_refusal(&m.case.avl, damping, rolls != Rolls::None);
    if let Some(why) = half {
        return Err(PyValueError::new_err(format!("{head}: {why}")));
    }
    let own = args.extended.then(|| polars.clone());
    args.extend(py, &mut polars, &head)?;
    let radians: Vec<f64> = alphas.iter().map(|a| a.to_radians()).collect();
    let unit_lift_speed = volar_cli::stall_at_speed::unit_lift_speed(&m.case, case);
    let sweep = |prepared: &RustPrepared, point: &OperatingPoint| {
        let mut table = volar_cli::stall_table::stall_table(
            prepared,
            (&m.case.avl, &m.mesh),
            (&polars.span, &polars.flaps),
            &reynolds,
            point,
            &radians,
            StallWanted {
                damping,
                autorotation: rolls != Rolls::None,
                faster_rolls: rolls == Rolls::All,
                cm_zero,
                stops,
                refine: args.refined,
                induced: args.glide.is_some(),
                other_drag: args.glide.flatten(),
                unit_lift_speed,
                own_speed: args.own_speed,
                at_cl: &wanted.at_cl.0,
                at_speed: &wanted.at_speed.0,
                ..StallWanted::default()
            },
        )?;
        table.speed_polar = args.speed_polar;
        if let Some(own) = &own {
            let at = (point.mach, &point.delcon[..]);
            let own = (&own.span, &own.flaps[..]);
            table.carried_on((&m.case.avl, &m.mesh), own, &reynolds, at)?;
        }
        Ok(table)
    };
    let all = py.detach(|| match rows {
        StallRows::Control(control, deflections) => {
            StallDeflections::sweep(control, deflections, |deg| {
                let mut point = point.clone();
                point.delcon[index] = deg;
                sweep(prepared, &point)
            })
        }
        StallRows::Places(places, states) => StallDeflections::over_places(places, |k| {
            let (point, prepared) = states[k].as_ref().map_err(String::clone)?;
            sweep(prepared, point)
        }),
    });
    let mut notes = all.notes(StallTable::clamp_note);
    notes.extend(all.notes(StallTable::speed_clamp_note));
    notes.extend(all.bare_flap_note());
    let velocity = own_speeds(&m.case, case, true).ok().flatten();
    notes.extend(velocity.and_then(|v| all.other_speed_note(v, "own_speed=True")));
    notes.extend(all.own_mach_note(point.mach));
    notes.extend(all.notes(|table| table.spin_note(alphas)));
    if args.karman_tsien {
        let t = thickness_ratios(&m.case.avl, &m.case.avl_path)
            .map_err(|e| PyValueError::new_err(format!("{head}: {e}")))?;
        notes.extend(all.notes_at_clmax(|table| {
            let rows = table.criticals_at_clmax(&m.mesh, &t, args.kappa);
            let machs: Vec<f64> = rows.iter().map(|r| r.mach).collect();
            critical_notes(&machs, point.mach)
        }));
    }
    for note in notes {
        warn(py, format!("{head}: {note}"))?;
    }
    let rows = all.rows(alphas);
    let column = |of: &dyn Fn(&volar_cli::stall_deflections::DeflectionRow) -> Option<f64>| {
        let cells = rows.iter().map(|r| of(r).unwrap_or(f64::NAN));
        PyArray1::from_vec(py, cells.collect())
    };
    let d = PyDict::new(py);
    d.set_item(
        &all.control,
        PyArray1::from_vec(py, all.deflections.clone()),
    )?;
    d.set_item("CLmax", column(&|r| r.clmax.map(|c| c.0)))?;
    d.set_item("alpha_CLmax", column(&|r| r.clmax.map(|c| c.1)))?;
    if rows.iter().any(|r| r.first_peak.is_some()) {
        d.set_item("first_peak", column(&|r| r.first_peak.map(|c| c.0)))?;
        d.set_item("alpha_first_peak", column(&|r| r.first_peak.map(|c| c.1)))?;
    }
    if args.refined {
        d.set_item("refined", column(&|r| r.refined.map(|c| c.0)))?;
        d.set_item("alpha_refined", column(&|r| r.refined.map(|c| c.1)))?;
    }
    // T3561: only with a row whose wing stalls upside down.
    if rows.iter().any(|r| r.clmin.is_some()) {
        d.set_item("CLmin", column(&|r| r.clmin.map(|c| c.0)))?;
        d.set_item("alpha_CLmin", column(&|r| r.clmin.map(|c| c.1)))?;
    }
    if rows.iter().any(|r| r.refined_least.is_some()) {
        d.set_item("refined_least", column(&|r| r.refined_least.map(|c| c.0)))?;
        d.set_item(
            "alpha_refined_least",
            column(&|r| r.refined_least.map(|c| c.1)),
        )?;
    }
    if stops.is_some() {
        d.set_item("CLmax_stops", column(&|r| r.within_stops.map(|c| c.0)))?;
        d.set_item(
            "alpha_CLmax_stops",
            column(&|r| r.within_stops.map(|c| c.1)),
        )?;
    }
    if args.refined && stops.is_some() {
        d.set_item("refined_stops", column(&|r| r.refined_stops.map(|c| c.0)))?;
        d.set_item(
            "alpha_refined_stops",
            column(&|r| r.refined_stops.map(|c| c.1)),
        )?;
    }
    // T3996: with a row that has one, as the program's columns.
    for (k, name) in volar_cli::stall_deflections::GLIDES.iter().enumerate() {
        if rows.iter().any(|r| r.glides[k].is_some()) {
            d.set_item(name, column(&|r| r.glides[k].map(|g| g.0)))?;
            d.set_item(
                format!("alpha_{name}"),
                column(&|r| r.glides[k].map(|g| g.1)),
            )?;
        }
    }
    d.set_item("alpha_stall", column(&|r| r.start.map(|s| s.0)))?;
    d.set_item("strip", column(&|r| r.start.map(|s| s.1 as f64)))?;
    d.set_item("failed", column(&|r| r.failed.map(|n| n as f64)))?;
    let why: Vec<Option<String>> = rows.iter().map(|r| r.message.clone()).collect();
    d.set_item("message", why)?;
    if stops.is_some() {
        let each = all.tables.iter().map(|table| match table {
            Ok(table) => stops_dict(py, table, f64::to_degrees, alphas),
            Err(_) => Ok(None),
        });
        d.set_item("stops", each.collect::<PyResult<Vec<_>>>()?)?;
    }
    if args.each.is_some() {
        let each = all.tables.iter().map(|table| match table {
            Ok(table) => {
                let d = curve_dict(py, table, alphas, args.refined)?;
                at_lift_items(py, &d, table, (wanted.at_cl.1, wanted.at_speed.1))?;
                Ok(Some(d))
            }
            Err(_) => Ok(None),
        });
        d.set_item("each", each.collect::<PyResult<Vec<_>>>()?)?;
    }
    Ok(d)
}

/// What the curve of each setting of `stall_polar`'s `each` has and the table
/// over them has no column for.
#[derive(Clone, Default)]
struct Each {
    damping: bool,
    rolls: Rolls,
    /// `at_cl` (T4020), and whether it came as a list.
    at_cl: (Vec<f64>, bool),
    /// `at_speed` the same.
    at_speed: (Vec<volar_cli::stall_at_speed::AtSpeed>, bool),
}

/// `autorotation` of the stall functions: False, True or "all" (T3513).
#[derive(Clone, Copy, Default, PartialEq)]
enum Rolls {
    #[default]
    None,
    First,
    All,
}

impl<'a, 'py> FromPyObject<'a, 'py> for Rolls {
    type Error = PyErr;

    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(on) = ob.extract::<bool>() {
            return Ok(if on { Rolls::First } else { Rolls::None });
        }
        if ob.extract::<String>().is_ok_and(|text| text == "all") {
            return Ok(Rolls::All);
        }
        Err(pyo3::exceptions::PyTypeError::new_err(format!(
            "argument 'autorotation': expected True, False or \"all\", not {}",
            ob.repr()?
        )))
    }
}

/// `per_g` of `derivatives`: False, True or (T3950) a speed, any number: the
/// function refuses one that is none.
#[derive(Clone, Copy, Default, PartialEq)]
enum PullUps {
    #[default]
    No,
    AtOwnSpeed,
    At(f64),
}

impl<'a, 'py> FromPyObject<'a, 'py> for PullUps {
    type Error = PyErr;

    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(on) = ob.extract::<bool>() {
            return Ok(if on { PullUps::AtOwnSpeed } else { PullUps::No });
        }
        match ob.extract::<f64>() {
            Ok(v) => Ok(PullUps::At(v)),
            Err(_) => Err(pyo3::exceptions::PyTypeError::new_err(format!(
                "argument 'per_g': expected True, False or a speed, not {}",
                ob.repr()?
            ))),
        }
    }
}

impl PullUps {
    /// The speed given by hand.
    fn speed(self) -> Option<f64> {
        match self {
            PullUps::At(v) => Some(v),
            _ => None,
        }
    }
}

/// `cm_zero` of the stall functions: a control's name, or that with its stops
/// (T3482).
enum Held {
    Name(String),
    WithStops(String, f64, f64),
}

impl<'a, 'py> FromPyObject<'a, 'py> for Held {
    type Error = PyErr;

    // The message names the argument itself: PyO3 does so in a note, which
    // Python has from 3.11 on.
    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(name) = ob.extract::<String>() {
            return Ok(Held::Name(name));
        }
        if let Ok((name, least, most)) = ob.extract::<(String, f64, f64)>() {
            return Ok(Held::WithStops(name, least, most));
        }
        Err(pyo3::exceptions::PyTypeError::new_err(format!(
            "argument 'cm_zero': expected a control's name (a str) or a tuple of it and its two \
             stops in degrees, as in (\"elevator\", -25, 15), not {}",
            ob.repr()?
        )))
    }
}

/// The control (from 0) of `file`, called `model`, that `cm_zero` names
/// (T3450), and its stops (degrees).
#[allow(clippy::type_complexity)]
fn held_control(
    file: &AvlFile,
    model: &str,
    cm_zero: Option<Held>,
) -> PyResult<(Option<usize>, Option<(f64, f64)>)> {
    let (name, stops) = match cm_zero {
        None => return Ok((None, None)),
        Some(Held::Name(name)) => (name, None),
        Some(Held::WithStops(name, least, most)) => (name, Some((least, most))),
    };
    let index = control_index(&file.control_names(), &name, model)
        .map_err(|e| PyValueError::new_err(format!("cm_zero: {e}")))?;
    if let Some((least, most)) = stops
        && !(least.is_finite() && least < most && most.is_finite())
    {
        return Err(PyValueError::new_err(format!(
            "cm_zero: the stops must be two deflections in degrees, the lower one first, as in \
             (\"{name}\", -25, 15)"
        )));
    }
    Ok((Some(index), stops))
}

/// What the control that holds the moment does between its stops, as `volar
/// stall --json` has it (T3480), or `None` without stops. `angle` turns the
/// largest lift's angle from radians to the unit of `alphas`, the angles given.
fn stops_dict<'py>(
    py: Python<'py>,
    table: &volar_cli::stall_table::StallTable,
    angle: impl Fn(f64) -> f64,
    alphas: &[f64],
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let stops = table.trimmed.as_ref().and_then(|t| t.stops);
    let (Some(within), Some((least, most))) = (table.within_stops(), stops) else {
        return Ok(None);
    };
    let d = PyDict::new(py);
    d.set_item("min", least)?;
    d.set_item("max", most)?;
    let clmax = within.map(|w| {
        let d = PyDict::new(py);
        d.set_item("CL", w.clmax.0)?;
        d.set_item("alpha", angle(w.clmax.1))?;
        PyResult::Ok(d)
    });
    d.set_item("CLmax", clmax.transpose()?)?;
    d.set_item("from", within.map(|w| alphas[w.states.0]))?;
    d.set_item("to", within.map(|w| alphas[w.states.1]))?;
    if let Some(r) = table.trimmed.as_ref().and_then(|t| t.refined) {
        d.set_item("refined", peak_dict(py, &r, &angle)?)?;
    }
    Ok(Some(d))
}

/// In `d` the largest lift in fine steps, as `volar stall --json` has it
/// (T3487), and the least one of a wing that stalls upside down (T3560), or
/// `None` where nothing was searched. `angle` turns radians to the caller's
/// unit.
fn refined_items(
    py: Python<'_>,
    d: &Bound<'_, PyDict>,
    table: &volar_cli::stall_table::StallTable,
    angle: impl Fn(f64) -> f64,
) -> PyResult<()> {
    let peak = |r| peak_dict(py, &r, &angle);
    d.set_item("refined", table.refined.map(peak).transpose()?)?;
    d.set_item("refined_least", table.refined_least.map(peak).transpose()?)
}

/// With `induced_drag=True` in `d`: `best_glide` and `least_sink` (T3734,
/// T3984), as `volar stall --json` has them, `angle` turning their angles from
/// radians into the caller's.
fn glide_items(
    py: Python<'_>,
    d: &Bound<'_, PyDict>,
    table: &volar_cli::stall_table::StallTable,
    angle: impl Fn(f64) -> f64,
) -> PyResult<()> {
    if table.cdind.is_none() {
        return Ok(());
    }
    let points = &table.sweep.points;
    let flown = |d: &Bound<'_, PyDict>, cl: Option<f64>, glide: f64| {
        if let Some((speed, sink)) = cl.and_then(|cl| table.glide_speed(cl, glide)) {
            d.set_item("speed", speed)?;
            d.set_item("sink", sink)?;
        }
        PyResult::Ok(())
    };
    let refined = |r: &volar_cli::stall_table::RefinedGlide| {
        let fine = PyDict::new(py);
        fine.set_item("CL/CD", r.best.0)?;
        fine.set_item("alpha", angle(r.best.1))?;
        fine.set_item("from", angle(r.range.0))?;
        fine.set_item("to", angle(r.range.1))?;
        flown(&fine, Some(r.cl), r.best.0)?;
        if let Some(trim) = r.trim {
            fine.set_item("trim", trim)?;
        }
        if r.stalled {
            fine.set_item("from_stalled", true)?;
        }
        PyResult::Ok(fine)
    };
    let best = table.best_glide().map(|(k, glide, end)| {
        let d = PyDict::new(py);
        d.set_item("CL/CD", glide)?;
        d.set_item("alpha", angle(points[k].alpha))?;
        d.set_item("at_end", end)?;
        if let Some(side) = table.unsolved_beside(k) {
            d.set_item("no_solution", side)?;
        }
        flown(&d, table.cl[k], glide)?;
        if let Some(cd) = table.other_drag {
            d.set_item("other_drag", cd)?;
        }
        if let Some(cd) = table.left_out_cdo {
            d.set_item("left_out_CDo", cd)?;
        }
        if let Some(r) = &table.refined_glide {
            d.set_item("refined", refined(r)?)?;
        }
        PyResult::Ok(d)
    });
    d.set_item("best_glide", best.transpose()?)?;
    if let Some(least) = table.least_sink() {
        let d_sink = PyDict::new(py);
        d_sink.set_item("sink", least.sink)?;
        d_sink.set_item("speed", least.speed)?;
        d_sink.set_item("alpha", angle(points[least.state].alpha))?;
        d_sink.set_item("CL/CD", least.glide)?;
        d_sink.set_item("at_end", least.end)?;
        if let Some(side) = table.unsolved_beside(least.state) {
            d_sink.set_item("no_solution", side)?;
        }
        if let Some(r) = &table.refined_sink {
            d_sink.set_item("refined", refined(r)?)?;
        }
        d.set_item("least_sink", d_sink)?;
    }
    Ok(())
}

/// The refusals of `other_drag=` (T3979).
fn check_other_drag(induced_drag: bool, other_drag: Option<f64>) -> PyResult<()> {
    match other_drag {
        Some(_) if !induced_drag => {
            Err(PyValueError::new_err("other_drag needs induced_drag=True"))
        }
        Some(cd) if !(cd.is_finite() && cd >= 0.0) => Err(PyValueError::new_err(
            "other_drag must be a finite number of zero or more",
        )),
        _ => Ok(()),
    }
}

/// With `at_cl=` in `d` the state that carries that lift (T3750), as `volar
/// stall --at-cl --json` has it, or a `list` of them (T3756).
fn at_cl_item(
    py: Python<'_>,
    d: &Bound<'_, PyDict>,
    table: &volar_cli::stall_table::StallTable,
    list: bool,
    angle: impl Fn(f64) -> f64,
) -> PyResult<()> {
    at_lift_item(py, d, ("at_CL", &table.at_cl), list, angle)
}

/// The states of `at` as the item `key` of `d`, one or a `list` of them.
/// `angle` turns radians to the caller's unit.
fn at_lift_item(
    py: Python<'_>,
    d: &Bound<'_, PyDict>,
    (key, at): (&str, &[volar_cli::stall_at_cl::AtLift]),
    list: bool,
    angle: impl Fn(f64) -> f64,
) -> PyResult<()> {
    let all = at.iter().map(|at| at_cl_dict(py, at, &angle));
    let mut all = all.collect::<PyResult<Vec<_>>>()?;
    match all.pop() {
        None => Ok(()),
        Some(one) if !list => d.set_item(key, one),
        Some(last) => {
            all.push(last);
            d.set_item(key, all)
        }
    }
}

/// A lift asked for and the state that carries it, for [`at_lift_item`].
fn at_cl_dict<'py>(
    py: Python<'py>,
    at: &volar_cli::stall_at_cl::AtLift,
    angle: impl Fn(f64) -> f64,
) -> PyResult<Bound<'py, PyDict>> {
    let of = PyDict::new(py);
    if let Some(speed) = at.speed {
        of.set_item("speed", speed)?;
    }
    of.set_item("CL", at.cl)?;
    match &at.found {
        Ok(at) => {
            of.set_item("alpha", angle(at.alpha))?;
            of.set_item("CDvis", at.cdvis)?;
            of.set_item("Cm", at.cm)?;
            of.set_item("stalled", at.stalled)?;
            of.set_item("message", py.None())?;
            if let Some(cd) = at.cdind {
                of.set_item("CDind", cd)?;
            }
            if let Some(trim) = at.trim {
                of.set_item("trim", trim)?;
            }
        }
        Err(why) => {
            of.set_item("alpha", py.None())?;
            of.set_item("message", why)?;
        }
    }
    Ok(of)
}

/// `r` as `volar stall --json` has it.
fn peak_dict<'py>(
    py: Python<'py>,
    r: &volar_cli::stall_table::Refined,
    angle: impl Fn(f64) -> f64,
) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("of", r.of)?;
    d.set_item("CL", r.cl.0)?;
    d.set_item("alpha", angle(r.cl.1))?;
    d.set_item("from", angle(r.range.0))?;
    d.set_item("to", angle(r.range.1))?;
    if let Some(trim) = r.trim {
        d.set_item("trim", trim)?;
    }
    if r.stalled {
        d.set_item("from_stalled", true)?;
    }
    Ok(d)
}

/// With `cm_zero` the array `trim(NAME)` in `d`, with `induced_drag` `CDind`, with `speed_polar` `speed` and `sink`, with `own_speed` the array of that name, with `damping` `Clp`, `Cl_d(NAME)` per control,
/// `Cnp`, `Cn_d(NAME)` per control, `Clr` and `Cnr` in `d`, and
/// with `autorotation` the rates of [`AUTOROTATION`] and the moments of [`SPIN_YAW`]: NaN for a state without
/// them. With all of them (T3513) also the lists `faster_right` and `faster_left`, and
/// (T3723) `faster_Cn_right` and `faster_Cn_left`.
fn roll_items(
    py: Python<'_>,
    d: &Bound<'_, PyDict>,
    table: &volar_cli::stall_table::StallTable,
) -> PyResult<()> {
    use numpy::PyArray1;
    use volar_cli::stall_table::{
        AUTOROTATION, DAMPING, INDUCED, OWN_SPEED, RollDerivatives, SPEED_POLAR, SPIN_YAW, YAW,
        YAW_RATE, control_column, trim_column, yaw_column,
    };
    if let Some(trimmed) = &table.trimmed {
        let cells = trimmed.deflections.iter().map(|x| x.unwrap_or(f64::NAN));
        let name = trim_column(&trimmed.control);
        d.set_item(name, PyArray1::from_vec(py, cells.collect()))?;
    }
    if let Some(induced) = &table.cdind {
        let cells = induced.iter().map(|x| x.unwrap_or(f64::NAN));
        d.set_item(INDUCED, PyArray1::from_vec(py, cells.collect()))?;
    }
    if table.speed_polar {
        let flown = (0..table.sweep.points.len()).map(|k| table.flown(k));
        let (speed, sink): (Vec<f64>, Vec<f64>) =
            flown.map(|x| x.unwrap_or((f64::NAN, f64::NAN))).unzip();
        for (name, cells) in SPEED_POLAR.into_iter().zip([speed, sink]) {
            d.set_item(name, PyArray1::from_vec(py, cells))?;
        }
    }
    if let Some(own) = &table.own_speeds {
        let cells = (0..own.over.len()).map(|k| own.at(k).unwrap_or(f64::NAN));
        d.set_item(OWN_SPEED, PyArray1::from_vec(py, cells.collect()))?;
    }
    if let Some(roll) = &table.roll {
        let column = |of: &dyn Fn(&RollDerivatives) -> f64| {
            let cell = |s: &Option<RollDerivatives>| s.as_ref().map_or(f64::NAN, of);
            PyArray1::from_vec(py, roll.states.iter().map(cell).collect())
        };
        d.set_item(DAMPING, column(&|s| s.clp))?;
        for (i, name) in roll.names.iter().enumerate() {
            d.set_item(control_column(name), column(&|s| s.controls[i]))?;
        }
        d.set_item(YAW, column(&|s| s.cnp))?;
        for (i, name) in roll.names.iter().enumerate() {
            d.set_item(yaw_column(name), column(&|s| s.yaw[i]))?;
        }
        for (i, name) in YAW_RATE.into_iter().enumerate() {
            d.set_item(name, column(&|s| s.yaw_rate[i]))?;
        }
    }
    if let Some(spins) = &table.spins {
        for (i, name) in AUTOROTATION.split(',').enumerate() {
            let cells = spins.iter().map(|sides| {
                let search = &sides.as_ref()?[i / 2];
                match i % 2 {
                    0 => search.found.as_ref().map(|a| a.rate),
                    _ => search.driven_from,
                }
            });
            let cells: Vec<f64> = cells.map(|x| x.unwrap_or(f64::NAN)).collect();
            d.set_item(name, PyArray1::from_vec(py, cells))?;
        }
        for (side, name) in SPIN_YAW.into_iter().enumerate() {
            let cells = (0..spins.len()).map(|k| table.spin_yaw(k, side).unwrap_or(f64::NAN));
            d.set_item(name, PyArray1::from_vec(py, cells.collect()))?;
        }
    }
    if let Some(faster) = &table.faster_rolls {
        for (side, name) in ["faster_right", "faster_left"].into_iter().enumerate() {
            let pairs = faster.iter().map(|sides| -> Vec<(f64, f64)> {
                let all = sides.iter().flat_map(|sides| &sides[side]);
                all.map(|a| (a.from + 0.0, a.rate + 0.0)).collect()
            });
            d.set_item(name, pairs.collect::<Vec<_>>())?;
        }
        // The first of each side is the roll of `SPIN_YAW`.
        for (side, name) in ["faster_Cn_right", "faster_Cn_left"]
            .into_iter()
            .enumerate()
        {
            let yaw = table.spin_yaw.iter().flatten().map(|sides| -> Vec<f64> {
                let all = sides.iter().flat_map(|sides| sides[side].iter().skip(1));
                all.map(|yaw| yaw.cn + 0.0).collect()
            });
            d.set_item(name, yaw.collect::<Vec<_>>())?;
        }
    }
    Ok(())
}

/// `Prepared.stall`'s dict.
fn stall_dict<'py>(
    py: Python<'py>,
    table: &volar_cli::stall_table::StallTable,
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::{PyArray1, PyArray2};
    let points = &table.sweep.points;
    let n = table.sections.len();
    let (mut cl, mut delta, mut eff, mut stalled) = (vec![], vec![], vec![], vec![]);
    let cd: Vec<Vec<f64>> = table
        .strip_cd
        .iter()
        .map(|cd| {
            let strip = |j| cd.get(j).copied().flatten().unwrap_or(f64::NAN);
            (0..n).map(strip).collect()
        })
        .collect();
    for (k, p) in points.iter().enumerate() {
        let mut past = vec![false; n];
        for strip in table.stalled(k).unwrap_or_default() {
            past[strip - 1] = true;
        }
        stalled.push(past);
        let Ok(d) = &p.solution else {
            for rows in [&mut cl, &mut delta, &mut eff] {
                rows.push(vec![f64::NAN; n]);
            }
            continue;
        };
        let sees = table
            .sections_at(k)
            .iter()
            .enumerate()
            .map(|(i, s)| s.as_ref().map_or(f64::NAN, |s| s.sees(d.cl[i], d.delta[i])));
        eff.push(sees.collect());
        cl.push(d.cl.clone());
        delta.push(d.delta.clone());
    }
    let d = PyDict::new(py);
    let column = |values: Vec<f64>| PyArray1::from_vec(py, values);
    let rows = |rows: &[Vec<f64>]| {
        PyArray2::from_vec2(py, rows).map_err(|e| PyValueError::new_err(e.to_string()))
    };
    d.set_item("alpha", column(points.iter().map(|p| p.alpha).collect()))?;
    let lift = table.cl.iter().map(|c| c.unwrap_or(f64::NAN)).collect();
    d.set_item("CL", column(lift))?;
    d.set_item("CL_lattice", column(table.lattice.clone()))?;
    let drag = table.cdvis.iter().map(|c| c.unwrap_or(f64::NAN)).collect();
    d.set_item("CDvis", column(drag))?;
    let pitch = table.cm.iter().map(|c| c.unwrap_or(f64::NAN)).collect();
    d.set_item("Cm", column(pitch))?;
    let on = points.iter().map(|p| p.solution.is_ok() && p.on_branch);
    d.set_item("on_branch", PyArray1::from_iter(py, on))?;
    let from = |p: &volar_aero::decamber::StallPoint| p.from.filter(|_| p.solution.is_ok());
    let from = points.iter().map(|p| from(p).unwrap_or(f64::NAN));
    d.set_item("from_alpha", column(from.collect()))?;
    d.set_item("cl", rows(&cl)?)?;
    d.set_item("cd", rows(&cd)?)?;
    d.set_item("decambering", rows(&delta)?)?;
    d.set_item("alpha_eff", rows(&eff)?)?;
    let past = PyArray2::from_vec2(py, &stalled);
    d.set_item(
        "stalled",
        past.map_err(|e| PyValueError::new_err(e.to_string()))?,
    )?;
    // T3557: those stalled upside down.
    let below = |k| {
        let strips = table.stalled_down(k).unwrap_or_default();
        (1..=n).map(|j| strips.contains(&j)).collect()
    };
    let below: Vec<Vec<bool>> = (0..points.len()).map(below).collect();
    let below = PyArray2::from_vec2(py, &below);
    d.set_item(
        "stalled_down",
        below.map_err(|e| PyValueError::new_err(e.to_string()))?,
    )?;
    // T3471: the strips on a made-up part of their polar.
    if table.own_ends.is_some() {
        let made = |k| {
            let strips = table.made_up(k).unwrap_or_default();
            (1..=n).map(|j| strips.contains(&j)).collect()
        };
        let made: Vec<Vec<bool>> = (0..points.len()).map(made).collect();
        let made = PyArray2::from_vec2(py, &made);
        let made = made.map_err(|e| PyValueError::new_err(e.to_string()))?;
        d.set_item("made_up", made)?;
    }
    let peaks = table.sections.iter().enumerate().map(|(i, s)| {
        // T3452: a flap table under the control that holds the moment gives
        // the strip another polar at each angle.
        let own = |held: &Vec<_>| held.get(i).is_some_and(|h| h != s);
        match s {
            Some(s) if !table.held_sections.iter().any(own) => {
                volar_aero::decamber::stall_alpha(&s.polar).to_radians()
            }
            _ => f64::NAN,
        }
    });
    d.set_item("alpha_stall", column(peaks.collect()))?;
    let why =
        |p: &volar_aero::decamber::StallPoint| p.solution.as_ref().err().map(|e| table.why(e));
    d.set_item("message", points.iter().map(why).collect::<Vec<_>>())?;
    let warnings: Vec<_> = points.iter().map(|p| p.warning.clone()).collect();
    d.set_item("warning", warnings)?;
    let clmin = table
        .clmin()
        .map(|k| (table.cl[k].unwrap_or(f64::NAN), points[k].alpha));
    for (key, peak) in [
        ("CLmax", table.clmax),
        ("first_peak", table.first_peak),
        ("CLmin", clmin),
    ] {
        let peak = peak.map(|(cl, alpha)| {
            let d = PyDict::new(py);
            d.set_item("CL", cl)?;
            d.set_item("alpha", alpha)?;
            PyResult::Ok(d)
        });
        d.set_item(key, peak.transpose()?)?;
    }
    let onset = match (&table.onset, table.sweep.onset) {
        (Ok(Some(o)), _) => Some((o.alpha, o.below, o.strip, None)),
        (Err(e), Some((alpha, strip))) => Some((alpha, None, strip, Some(e))),
        _ => None,
    };
    let onset = onset.map(|(alpha, below, strip, message)| (alpha, below, strip, message.cloned()));
    let down = table
        .starts_down()
        .map(|(o, message)| (o.alpha, o.below, o.strip, message.map(str::to_string)));
    for (key, onset) in [("onset", onset), ("onset_down", down)] {
        let onset = onset.map(|(alpha, below, strip, message)| {
            let d = PyDict::new(py);
            d.set_item("alpha", alpha)?;
            d.set_item("below", below)?;
            d.set_item("strip", strip + 1)?;
            d.set_item("message", message)?;
            PyResult::Ok(d)
        });
        d.set_item(key, onset.transpose()?)?;
    }
    d.set_item("CLmax_at_end", table.clmax_at_end())?;
    glide_items(py, &d, table, |a| a)?;
    Ok(d)
}

/// The strip keys of `Prepared.evaluate_arrays`, as `volar solve --json`
/// names a strip's values (T806).
const STRIP_KEYS: [&str; 12] = [
    "chord", "area", "c_cl", "ai", "cl_norm", "cl", "cd", "cdv", "cm_c4", "cm_LE", "xcp", "surface",
];

/// A solved state's arrays (T806): each strip's values in strip order
/// (`volar_aero::outsurf::strip_force_blocks`, the numbers `volar solve
/// --json` writes per strip), `le` as an (N, 3) array, `surface` the
/// strip's surface (from 0), and `dcp`, each vortex's loading (SFFORC's
/// DCP) in vortex order.
fn arrays<'py>(
    py: Python<'py>,
    model: &Loaded,
    s: &Solution,
    xyz_ref: [f64; 3],
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::{PyArray1, PyArray2};
    let blocks = volar_aero::outsurf::strip_force_blocks(
        &model.mesh,
        s,
        xyz_ref,
        volar_aero::exec::AxisOptions::default().dir(),
    );
    let n = model.mesh.strips.len();
    let mut le: Vec<Vec<f64>> = Vec::with_capacity(n);
    let mut cols: Vec<Vec<f64>> = vec![Vec::with_capacity(n); STRIP_KEYS.len() - 1];
    let mut surface: Vec<i64> = Vec::with_capacity(n);
    for (k, b) in blocks.iter().enumerate() {
        for t in &b.strips {
            le.push(t.le.to_vec());
            let v = [
                t.chord,
                t.area,
                t.cnc,
                t.dwwake,
                t.cl_perp,
                t.cl,
                t.cd,
                t.cdv,
                t.cm_c4,
                t.cm_le,
                t.xcp_raw(),
            ];
            for (c, x) in cols.iter_mut().zip(v) {
                c.push(x);
            }
            surface.push(i64::try_from(k).expect("surface count fits i64"));
        }
    }
    let d = PyDict::new(py);
    d.set_item(
        "le",
        PyArray2::from_vec2(py, &le).map_err(|e| PyValueError::new_err(e.to_string()))?,
    )?;
    for (key, c) in STRIP_KEYS.iter().zip(cols) {
        d.set_item(*key, PyArray1::from_vec(py, c))?;
    }
    d.set_item("surface", PyArray1::from_vec(py, surface))?;
    d.set_item("dcp", PyArray1::from_slice(py, &s.dcp))?;
    Ok(d)
}

/// A UserWarning at the caller's line.
fn warn(py: Python<'_>, text: String) -> PyResult<()> {
    let text = std::ffi::CString::new(text).map_err(|e| PyValueError::new_err(e.to_string()))?;
    PyErr::warn(
        py,
        &py.get_type::<pyo3::exceptions::PyUserWarning>(),
        &text,
        1,
    )
}

/// A UserWarning where surfaces that meet, such as a wing's panels, stand in
/// different components (T3967), and where `Sref` or `Bref` belongs to half the
/// wing or to other units (T4055), in `volar check`'s words.
fn warn_model(
    py: Python<'_>,
    avl: &volar_io::avl::AvlFile,
    mesh: &Mesh,
    path: &std::path::Path,
) -> PyResult<()> {
    let splits = mesh.split_wings(avl.header.core_used());
    let sizes = volar_geom::reference_size::ReferenceDoubt::of_size(avl);
    warn_all(py, model_notes(path, &splits, &sizes))
}

/// What [`warn_model`] says of the model at `path`.
fn model_notes(
    path: &std::path::Path,
    splits: &[volar_geom::split_wings::SplitWing],
    sizes: &[volar_geom::reference_size::ReferenceDoubt],
) -> Vec<String> {
    let splits = splits.iter().map(ToString::to_string);
    let notes = splits.chain(sizes.iter().map(ToString::to_string));
    notes.map(|n| format!("{}: {n}", path.display())).collect()
}

/// A UserWarning for each of `texts`.
fn warn_all(py: Python<'_>, texts: Vec<String>) -> PyResult<()> {
    texts.into_iter().try_for_each(|text| warn(py, text))
}

/// [`read_side`]'s warnings about `side`, when there is one, for the functions
/// that leave reading it to the program's library.
fn warn_side_file(
    py: Python<'_>,
    avl_path: &std::path::Path,
    side: Option<&std::path::Path>,
) -> PyResult<()> {
    let texts = side.map(|side| volar_cli::strip_polars::side_file_warnings(avl_path, side));
    warn_all(py, texts.unwrap_or_default())
}

/// T2211: a UserWarning `point N: ...` for each point whose `Mach`
/// value the solve refuses, as `volar sweep` prints it (T2206, T2213).
fn warn_mach(
    py: Python<'_>,
    sweep: &volar_io::sweep::SweepFile,
    rows: &[Vec<f64>],
) -> PyResult<()> {
    let Some(k) = sweep.parameters.iter().position(|p| p.path == "Mach") else {
        return Ok(());
    };
    for (i, p) in rows.iter().enumerate() {
        if let Err(e) = volar_aero::mach::prandtl_glauert(p[k]) {
            warn(py, format!("point {}: {e}", i + 1))?;
        }
    }
    Ok(())
}

/// `volar.modes`'s `case`: one run case or a list of them.
enum Cases {
    One(usize),
    Many(Vec<usize>),
}

impl<'a, 'py> FromPyObject<'a, 'py> for Cases {
    type Error = PyErr;

    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        // A string is a sequence too; refuse it before trying a list.
        if !ob.is_instance_of::<pyo3::types::PyString>() {
            if let Ok(c) = ob.extract::<usize>() {
                return Ok(Cases::One(c));
            }
            if let Ok(cs) = ob.extract::<Vec<usize>>() {
                return Ok(Cases::Many(cs));
            }
        }
        let kind = ob.get_type().name()?;
        Err(pyo3::exceptions::PyTypeError::new_err(format!(
            "argument 'case': expected a run case number (an int from 1 up), a list of them or None, not {kind}"
        )))
    }
}

/// The modes of run case `case` (from 1) of the configuration at `path`,
/// as `volar modes FILE --json -q --case N` gives that case: a dict with
/// `case`, `state` (`alpha`, `beta`, `velocity`, `mass`), `eigenvalues`
/// (`re`, `im` each) and `modes` (each mode's eigenvalue, eigenvector,
/// name and time scales). `levels` ("A,IIL" and the like) adds each named
/// mode's MIL-F-8785C level, `mass_sensitivities=True` each mode's
/// eigenvalue change per unit of each mass property, `conditions=True`
/// each eigenvalue's condition number and `eispack=True` EISPACK RG's
/// order. `polars` names a side file of section polars: each case is then
/// trimmed with their drag and moments, as `volar modes --polars` trims
/// it, its dict also has `clamped`, `re_range`, `re_range_at` and `swept`,
/// and strips read past a table's edge give a UserWarning.
/// `karman_tsien=True` (with `kappa=`) goes with it as in `volar.solve`,
/// adds the same keys and gives the same warnings; so does
/// `wave_drag=KAPPA`. `velocity` trims
/// each case for level flight at that speed (in the .mass file's units) and
/// `cl` trims its alpha to that lift coefficient first, as `volar modes
/// --velocity` and `--cl` do; give one of them. `cm_zero`, `roll_zero` and
/// `yaw_zero` name the control, or a list of controls, trimmed to zero
/// pitching, rolling or yawing moment, as the options of those names.
/// `cg` puts each case's center of gravity at that x, as `volar modes --cg`
/// does; the mass and the inertia stay.
/// `designs`, a dict of values by name, sets design variables, as `--design`
/// does (zero for the rest); the dict then has them all, `designs`.
/// `rate_terms=True` adds the alpha-dot and beta-dot terms of the lagged
/// wake, `lag="along"` measuring the lags along the freestream instead of x
/// and `lag_pairs=[("WING", "STAB")]` between those surfaces, and
/// `approximate=True` takes Etkin's approximate equations, as `volar modes`'
/// options do; neither goes with `polars`. `matrices=True` adds the
/// system's `matrices`, as `volar modes --system FILE --json` gives them:
/// `states` and `controls` name the rows and columns of the lists `a` and
/// `b` of `x' = A x + B d` (deflections in degrees). `cg_margin=True` adds
/// the case's `cg_margin`, how far aft its CG can move before the number of
/// its unstable modes changes and which `mode` turns there, or None, as `volar modes --cg-margin` finds
/// it (not with `rate_terms` or `approximate`). `margins=(1, 3)` adds the
/// case's `margins`, how far each force and moment derivative, and then the
/// `mass`, `Ixx`, `Iyy` and `Izz`, can be scaled
/// on the way from the first scale to the second before a mode crosses
/// neutral stability, and which `mode`, as `volar modes --margins 1,3` finds it (with neither
/// of those either). `apparent_about_cg=True`
/// takes the air's apparent inertia about the case's CG instead of the
/// `.avl` file's origin (where AVL takes it), as `volar modes
/// --apparent-about-cg` does (not with `approximate` or `cg_margin`).
/// `fresh=True` trims each case from a session of its own, as `volar modes
/// --fresh` does: without it a later case keeps the first case's reference
/// point in the bodies' rate derivatives, as in AVL (not with `polars`,
/// which always trims so). `shapes=True` adds each mode's `shape`, the size
/// and the phase of every state over those of the pitch or the bank angle,
/// as `volar modes --shapes` gives it. `closed_forms=True` adds each mode's
/// `closed_form`, the eigenvalue by the textbook's formula for a mode of its
/// name (`re`, `im`) and its distance from the mode's over that one's size
/// (`off_by`); the phugoid's has `with_lag` too, those of a formula that counts
/// the lag of the angle of attack and the pitch rate, and the Dutch roll's
/// `with_roll`, of one that counts the airplane's roll, as `volar modes
/// --closed-forms` gives them.
/// `case=None` gives every run case's dict, in a list, and a list
/// of cases (`case=[1, 3]`, or a tuple or range) their dicts, each case once
/// in run-file order as `volar modes --case 3,1` lists them. Raises
/// ValueError when the file can't be loaded, a case is not in the run file
/// or has no modes (the message `volar modes` prints).
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options (OPER's `O` menu, T, V and N), as `--trailing-legs`,
/// `--no-profile-drag` (not with `polars`) and `--body-velocity` switch them:
/// count the forces on the vortices' trailing legs too, leave out the `CDCL`
/// polars' drag, and let the bound legs see the bodies' velocity.
/// `skip=True` leaves out of a list each case that can't be trimmed, with a
/// UserWarning that says why (a ValueError when none is left).
/// Where the vortex cores of a wing's wake reach the tail they can move the
/// neutral point, and the short period with it. `volar modes` says so on
/// stderr; this function doesn't, because it would have to solve the case
/// twice: `volar.derivatives(path, case, wake_cores=True)` has the numbers.
#[pyfunction]
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
#[pyo3(signature = (path, case = Some(Cases::One(1)), *, levels = None, mass_sensitivities = false, conditions = false, eispack = false, polars = None, karman_tsien = false, kappa = None, wave_drag = None, velocity = None, cl = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, designs = None, rate_terms = false, lag = None, lag_pairs = None, approximate = false, matrices = false, cg_margin = false, margins = None, apparent_about_cg = false, fresh = false, shapes = false, closed_forms = false, trailing_legs = false, profile_drag = true, body_velocity = false, skip = false))]
fn modes<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: Option<Cases>,
    levels: Option<&str>,
    mass_sensitivities: bool,
    conditions: bool,
    eispack: bool,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    velocity: Option<f64>,
    cl: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    designs: Option<Designs>,
    rate_terms: bool,
    lag: Option<&str>,
    lag_pairs: Option<Vec<(String, String)>>,
    approximate: bool,
    matrices: bool,
    cg_margin: bool,
    margins: Option<(f64, f64)>,
    apparent_about_cg: bool,
    fresh: bool,
    shapes: bool,
    closed_forms: bool,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    skip: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let refuse = |text: &str| Err(PyValueError::new_err(text.to_string()));
    let lag = lag_model(rate_terms, lag, lag_pairs)?;
    if polars.is_some() && (rate_terms || approximate) {
        return refuse("polars can't go with rate_terms or approximate");
    }
    if polars.is_some() && fresh {
        return refuse(
            "fresh can't go with polars, whose cases always have a session of their own",
        );
    }
    if cg_margin && (rate_terms || approximate) {
        return refuse("cg_margin can't go with rate_terms or approximate");
    }
    if margins.is_some() && (rate_terms || approximate) {
        return refuse("margins can't go with rate_terms or approximate");
    }
    if margins.is_some_and(|(a, b)| !(a.is_finite() && b.is_finite() && a != b)) {
        return refuse("margins needs two different finite scales, such as (1, 3)");
    }
    if apparent_about_cg && (approximate || cg_margin) {
        return refuse("apparent_about_cg can't go with approximate or cg_margin");
    }
    let forces = force_options(
        (trailing_legs, profile_drag, body_velocity),
        polars.is_some(),
    )?;
    let args = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
    check_trim(None, (cl, velocity))?;
    let designs: Vec<(String, f64)> = designs.unwrap_or_default().into_iter().collect();
    all_finite(designs.iter().map(|(n, v)| (n.as_str(), *v)))?;
    all_finite(cg.map(|x| ("cg", x)).into_iter())?;
    let targets = TrimTargets {
        cl,
        velocity,
        x_cg: cg,
        ..TrimTargets::default()
    };
    let zero_moments = zero_moments([cm_zero, roll_zero, yaw_zero]);
    let levels = levels
        .map(volar_cli::cli::levels)
        .transpose()
        .map_err(PyValueError::new_err)?;
    let o = volar_cli::modes_json::CaseOptions {
        eispack,
        conditions,
        levels,
        mass_sensitivities,
        cg_margin,
        margins,
        shapes,
        closed_forms,
    };
    // Without a case, every case of the run file, as a list.
    let (wanted, one) = match case {
        Some(Cases::One(c)) => (vec![c], true),
        Some(Cases::Many(cs)) if cs.is_empty() => {
            return Err(PyValueError::new_err("the list of run cases is empty"));
        }
        Some(Cases::Many(cs)) => (cs, false),
        None => (Vec::new(), false),
    };
    if let Some(side) = &args.file {
        side_opens(side)?;
    }
    let setup = volar_cli::modes_json::CaseSetup {
        karman_tsien: args.karman_tsien.then_some(args.kappa),
        wave_drag: args.wave_drag,
        polars: args.file,
        targets,
        zero_moments,
        designs,
        approximate,
        rate_terms: lag,
        apparent_about_cg,
        fresh,
        matrices,
        forces,
    };
    let cases = py
        .detach(|| volar_cli::modes_json::file_cases_json_with(&path, &wanted, &o, &setup))
        .map_err(PyValueError::new_err)?;
    warn_side_file(py, &path, setup.polars.as_deref())?;
    let mut texts = Vec::with_capacity(cases.len());
    let mut skipped = Skipped::new(skip && !one);
    for c in cases {
        let (v, notes) = match c {
            Ok(c) => c,
            Err(why) => {
                skipped.leave_out(py, PyValueError::new_err(why))?;
                continue;
            }
        };
        let name = path.display();
        for note in notes {
            warn(py, format!("run case {} of {name}: {note}", v["case"]))?;
        }
        texts.push(v.to_string());
    }
    skipped.tell(py, !texts.is_empty())?;
    let loads = py.import("json")?.getattr("loads")?;
    if one {
        return loads.call1((texts.pop().expect("one case asked for"),));
    }
    let list = pyo3::types::PyList::empty(py);
    for t in texts {
        list.append(loads.call1((t,))?)?;
    }
    Ok(list.into_any())
}

/// `rate_terms`, `lag` and `lag_pairs` as one choice: `None` without the rate
/// terms.
fn lag_model(
    rate_terms: bool,
    lag: Option<&str>,
    lag_pairs: Option<Vec<(String, String)>>,
) -> PyResult<Option<volar_cli::dynamics::LagModel>> {
    use volar_cli::dynamics::LagModel;
    let refuse = |text: &str| Err(PyValueError::new_err(text.to_string()));
    if !rate_terms && lag.is_some() {
        return refuse("lag needs rate_terms=True");
    }
    if !rate_terms && lag_pairs.is_some() {
        return refuse("lag_pairs needs rate_terms=True");
    }
    let model = match (lag, lag_pairs) {
        (Some(_), Some(_)) => return refuse("give either lag or lag_pairs"),
        (None, Some(pairs)) if pairs.is_empty() => return refuse("lag_pairs is empty"),
        (None, Some(pairs)) => LagModel::Named(pairs),
        (None | Some("x"), None) => LagModel::X,
        (Some("along"), None) => LagModel::Along,
        (Some(other), None) => {
            return refuse(&format!("lag must be \"x\" or \"along\", not {other:?}"));
        }
    };
    Ok(rate_terms.then_some(model))
}

/// The keywords that say how a run case's system is built.
struct SystemArgs {
    designs: Option<Designs>,
    approximate: bool,
    lag: Option<volar_cli::dynamics::LagModel>,
    side: SideArgs,
    /// `trailing_legs=`, `profile_drag=` and `body_velocity=` (T3183).
    forces: (bool, bool, bool),
}

impl SystemArgs {
    /// The keywords checked, as the program's own setup of a case.
    fn setup(self) -> PyResult<volar_cli::modes_json::CaseSetup> {
        use volar_cli::modes_json::CaseSetup;
        if self.side.file.is_some() && (self.lag.is_some() || self.approximate) {
            return Err(PyValueError::new_err(
                "polars can't go with rate_terms or approximate",
            ));
        }
        let forces = force_options(self.forces, self.side.file.is_some())?;
        let designs: Vec<(String, f64)> = self.designs.unwrap_or_default().into_iter().collect();
        all_finite(designs.iter().map(|(n, v)| (n.as_str(), *v)))?;
        if let Some(side) = &self.side.file {
            side_opens(side)?;
        }
        Ok(CaseSetup {
            karman_tsien: self.side.karman_tsien.then_some(self.side.kappa),
            wave_drag: self.side.wave_drag,
            polars: self.side.file,
            designs,
            approximate: self.approximate,
            rate_terms: self.lag,
            forces,
            ..CaseSetup::default()
        })
    }

    /// Run case `case` (from 1) of the configuration at `path`, trimmed as
    /// `volar modes` trims it, with its system; the warnings about its polars
    /// are UserWarnings.
    fn of_case(
        self,
        py: Python<'_>,
        path: &std::path::Path,
        case: usize,
    ) -> PyResult<volar_cli::modes_json::FileCase> {
        let setup = self.setup()?;
        let built = py
            .detach(|| volar_cli::modes_json::file_case_system(path, case, &setup))
            .map_err(PyValueError::new_err)?;
        warn_side_file(py, path, setup.polars.as_deref())?;
        warn_notes(py, path, case, &built)?;
        Ok(built)
    }
}

/// The warnings about the polars of run case `case` as UserWarnings.
fn warn_notes(
    py: Python<'_>,
    path: &std::path::Path,
    case: usize,
    built: &volar_cli::modes_json::FileCase,
) -> PyResult<()> {
    for note in &built.notes {
        warn(py, format!("run case {case} of {}: {note}", path.display()))?;
    }
    Ok(())
}

/// The column of the system's `b` of the control `name`.
fn control_column(
    built: &volar_cli::modes_json::FileCase,
    path: &std::path::Path,
    name: &str,
) -> PyResult<usize> {
    let names: Vec<&str> = built.controls.iter().map(String::as_str).collect();
    names.iter().position(|c| *c == name).ok_or_else(|| {
        let file = path.display().to_string();
        PyValueError::new_err(volar_cli::names::no_control(&file, name, &names))
    })
}

/// The row of the state called `state` among the system's twelve.
fn state_row(state: &str) -> PyResult<usize> {
    let names = &volar_dyn::response::CSV_HEADER[1..];
    names.iter().position(|n| *n == state).ok_or_else(|| {
        PyValueError::new_err(format!(
            "state must be one of {}, not {state:?}",
            names.join(", ")
        ))
    })
}

/// Refuses the time constant of a washout filter or a servo that is none, and
/// one without a damper, which `needs` gives.
fn lag_times(
    washout: Option<f64>,
    servo: Option<f64>,
    (damped, needs): (bool, &str),
) -> PyResult<()> {
    for (name, time) in [("washout", washout), ("servo", servo)] {
        let Some(t) = time else { continue };
        if !damped {
            return Err(PyValueError::new_err(format!("{name} needs {needs}")));
        }
        if !(t.is_finite() && t > 0.0) {
            let said = format!("{name} must be a finite number above zero");
            return Err(PyValueError::new_err(said));
        }
    }
    Ok(())
}

/// That `control` does not move `state` in the system of the file at `path`.
fn no_loop(path: &std::path::Path, control: &str, state: &str) -> PyErr {
    PyValueError::new_err(format!(
        "{}: the control {control:?} does not move {state}, so there is no loop",
        path.display()
    ))
}

/// The eigenvalues of run case `case` over a sweep of the flight speed, the
/// mass, the center of gravity or a damper's gain, as `volar locus` follows them: a dict with
/// `velocity`, `mass`, `X_cg` or `gain`, the values given, and `eigenvalues`, a complex128 array of a row per value
/// and a column per mode, each mode followed from row to row; NaN where a
/// mode has no eigenvalue in a row (one next to zero, which AVL's MODE leaves
/// out), and a complex pair that splits goes on as two real modes in its two columns, the larger where the imaginary part was positive, as `volar.track_modes` has them; `names` has a list per row with each column's mode as
/// `volar.modes` names it, None where there is none. Give one of `speed`, the speeds at the case's density (with
/// `level=True` in level flight: each row's density makes the lift equal the
/// weight at the case's trimmed CL), `mass`, the masses, the inertias
/// scaled with them (numbers in the units of the .mass file), `cg`, the places
/// of the center of gravity along x (the run case's X_cg, in the .avl file's
/// lengths), at each of which the case is trimmed again, as `volar.modes` gives it
/// for a .run file with that X_cg, and `gain`, the
/// gains of the loop in which `control` moves by minus the gain times `state`,
/// as `volar.loop_margins` has it (an angle or a rate in radians, or with
/// `degrees=True` in degrees), with `washout=T` through a washout filter
/// `T s / (T s + 1)` of T seconds, whose own mode is named `filter`, and with
/// `servo=S` the control follows it with a lag, `1 / (S s + 1)` of S seconds,
/// whose own mode is named `servo`. The other
/// keywords are those of `volar.response`. With polars, every row keeps the
/// case's trim; `trim_each=True` trims each speed again with them, as their
/// Reynolds numbers change, and adds `trims`, a dict per row with the
/// `clamped` strips and the `re_range` of that trim, as `cg` with polars does. `crossings=True` adds
/// `crossings`, a dict per place along the sweep where a mode turns unstable or
/// stable (not with `trim_each`): the `value` there, found by solving between
/// the two rows, the mode's `name`, its `frequency` in rad/s (0 for a real root)
/// and what it `turns`; and `meetings`, a dict per place where an oscillation
/// parts into two real modes or two real modes join into one: the `value`, the
/// root `re` that they share there (1/s), the name of the `oscillation` and the
/// two of the `reals` next to it, and what it `does`. `levels` ("A,IIL" and the like, as `volar.modes` takes
/// it) adds `levels`, a list per row with each column's MIL-F-8785C level ("one",
/// "two", "three" or "worse"), None where `names` is and for a filter's own mode; with both, `level_changes`
/// is a dict per place where a mode changes its level: the `value`, the mode's
/// `name` and the levels it goes `from` and `to`. `eig=PATH` also writes the
/// rows as AVL's eigenvalue file, a run case per row, which AVL's MODE menu lays
/// over its root plot (its `D`), as `volar locus --eig` does; a file there
/// already is kept (FileExistsError) unless `force=True`. Raises ValueError with
/// the program's message when the file or the case is refused, or a row gets no
/// eigenvalues.
/// Where the vortex cores of a wake reach the tail, they move its short period:
/// `volar.derivatives(path, case, wake_cores=True)` says how far (see `volar.modes`).
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (path, case = 1, *, speed = None, mass = None, cg = None, gain = None, control = None, state = None, degrees = false, washout = None, servo = None, level = false, designs = None, approximate = false, rate_terms = false, lag = None, lag_pairs = None, polars = None, karman_tsien = false, kappa = None, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false, trim_each = false, crossings = false, levels = None, eig = None, force = false))]
fn locus<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: usize,
    speed: Option<Vec<f64>>,
    mass: Option<Vec<f64>>,
    cg: Option<Vec<f64>>,
    gain: Option<Vec<f64>>,
    control: Option<&str>,
    state: Option<&str>,
    degrees: bool,
    washout: Option<f64>,
    servo: Option<f64>,
    level: bool,
    designs: Option<Designs>,
    approximate: bool,
    rate_terms: bool,
    lag: Option<&str>,
    lag_pairs: Option<Vec<(String, String)>>,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    trim_each: bool,
    crossings: bool,
    levels: Option<&str>,
    eig: Option<std::path::PathBuf>,
    force: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::{Complex64, PyArray1, PyArray2};
    use volar_cli::locus_rows::{
        GainSweep, Swept, crossings_json, level_changes_json, locus_rows, meetings_json,
        row_levels, sweep_crossings, sweep_level_changes, sweep_meetings, trims_json,
    };
    let refuse = |text: String| Err(PyValueError::new_err(text));
    let (name, values) = match (speed, mass, cg, gain) {
        (None, None, None, None) => return refuse("give speed, mass, cg or gain".into()),
        (Some(v), None, None, None) => ("speed", v),
        (None, Some(m), None, None) => ("mass", m),
        (None, None, Some(x), None) => ("cg", x),
        (None, None, None, Some(k)) => ("gain", k),
        _ => return refuse("give only one of speed, mass, cg and gain".into()),
    };
    if level && name != "speed" {
        return refuse("level needs speed".into());
    }
    if trim_each && name != "speed" {
        return refuse("trim_each needs speed".into());
    }
    if trim_each && crossings {
        return refuse("crossings can't go with trim_each".into());
    }
    let levels = levels
        .map(volar_cli::cli::levels)
        .transpose()
        .map_err(PyValueError::new_err)?;
    // Before any work, as `volar locus` does.
    if let Some(eig) = &eig
        && !force
        && std::fs::symlink_metadata(eig).is_ok()
    {
        return Err(exists_err(eig));
    }
    // The control and the state's row of a damper.
    let damper = match (name, control, state) {
        ("gain", Some(control), Some(state)) => Some((control, state, state_row(state)?)),
        ("gain", ..) => return refuse("gain needs control and state".into()),
        (_, None, None) if !degrees => None,
        _ => return refuse("control, state and degrees need gain".into()),
    };
    lag_times(washout, servo, (name == "gain", "gain"))?;
    if values.is_empty() {
        return refuse(format!("{name} is empty"));
    }
    all_finite(values.iter().map(|v| (name, *v)))?;
    let mut swept = match (name, level) {
        ("cg", _) => None,
        ("mass", _) => Some(Swept::Mass(values.clone())),
        // The control's column is known once the file is read.
        ("gain", _) => Some(Swept::Gain(GainSweep {
            control: 0,
            state: damper.map_or(0, |(_, _, row)| row),
            gains: values.clone(),
            degrees,
            washout,
            servo,
        })),
        (_, true) => Some(Swept::LevelSpeed(values.clone())),
        (_, false) => Some(Swept::Speed(values.clone())),
    };
    let side = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
    if side.file.is_some() && approximate {
        return refuse("polars can't go with rate_terms or approximate".into());
    }
    if side.file.is_none() && trim_each {
        return refuse("trim_each needs polars".into());
    }
    let args = SystemArgs {
        designs,
        // The case itself is built by SYSMAT, as the program does.
        approximate: false,
        lag: lag_model(rate_terms, lag, lag_pairs)?,
        side,
        forces: (trailing_legs, profile_drag, body_velocity),
    };
    let side_file = args.side.file.clone();
    let label = swept
        .as_ref()
        .map_or(volar_cli::dynamics::X_CG, Swept::label);
    let (title, rows, trims, (found, met, changes)) = match swept.as_mut() {
        None => {
            let setup = args.setup()?;
            let asked = (approximate, crossings, levels);
            let of = || volar_cli::modes_json::file_cg_locus(&path, case, &setup, &values, asked);
            let locus = py.detach(of).map_err(PyValueError::new_err)?;
            warn_side_file(py, &path, side_file.as_deref())?;
            warn_notes(py, &path, case, &locus.case)?;
            let trims = side_file.is_some().then(|| trims_json(&locus.trimmed));
            let found = (locus.crossings, locus.meetings, locus.level_changes);
            (locus.case.title, locus.rows, trims, found)
        }
        Some(swept) if trim_each => {
            let setup = args.setup()?;
            let (built, rows, trims) = py
                .detach(|| volar_cli::modes_json::file_trimmed_locus(&path, case, &setup, swept))
                .map_err(PyValueError::new_err)?;
            warn_side_file(py, &path, side_file.as_deref())?;
            warn_notes(py, &path, case, &built)?;
            (
                built.title,
                rows,
                Some(trims_json(&trims)),
                (None, None, None),
            )
        }
        Some(swept) => {
            let built = args.of_case(py, &path, case)?;
            if let (Swept::Gain(s), Some((control, state, _))) = (&mut *swept, damper) {
                s.control = control_column(&built, &path, control)?;
                if !s.is_loop(&built.case.system) {
                    return Err(no_loop(&path, control, state));
                }
            }
            let rows = py
                .detach(|| locus_rows(&built.case, &built.run_name, swept, approximate))
                .map_err(PyValueError::new_err)?;
            let find = || sweep_crossings(&built.case, &built.run_name, swept, approximate);
            let found = crossings.then(|| py.detach(find)).transpose();
            let found = found.map_err(PyValueError::new_err)?;
            let meet = || sweep_meetings(&built.case, &built.run_name, swept, approximate);
            let met = crossings.then(|| py.detach(meet)).transpose();
            let met = met.map_err(PyValueError::new_err)?;
            let changes = levels.filter(|_| crossings).map(|l| {
                let (case, run) = (&built.case, &built.run_name);
                py.detach(|| sweep_level_changes(case, run, swept, approximate, l))
            });
            let changes = changes.transpose().map_err(PyValueError::new_err)?;
            (built.title, rows, None, (found, met, changes))
        }
    };
    if let Some(eig) = &eig {
        let swept_polars = side_file.filter(|p| volar_cli::strip_polars::side_swept(p));
        let bytes =
            volar_cli::locus_rows::eig_file(&path, &title, label, &rows, swept_polars.as_deref());
        write_file(eig, &bytes, force)?;
        let most = volar_dyn::eigen::NRMAX;
        if rows.len() > most {
            let (name, n) = (eig.display(), rows.len());
            warn(
                py,
                format!(
                    "{name}: {n} rows, and AVL reads the first {most} run cases of an eigenvalue \
                     file"
                ),
            )?;
        }
    }
    let missing = Complex64::new(f64::NAN, f64::NAN);
    let table: Vec<Vec<Complex64>> = rows
        .iter()
        .map(|r| {
            let of = r.eigenvalues.iter();
            of.map(|e| e.as_ref().map_or(missing, |e| Complex64::new(e.re, e.im)))
                .collect()
        })
        .collect();
    let d = PyDict::new(py);
    d.set_item(label, PyArray1::from_vec(py, values))?;
    d.set_item(
        "eigenvalues",
        PyArray2::from_vec2(py, &table).map_err(|e| PyValueError::new_err(e.to_string()))?,
    )?;
    let names: serde_json::Value = rows.iter().map(|r| serde_json::json!(r.names)).collect();
    d.set_item("names", json_loads(py, &names)?)?;
    if let Some(trims) = trims {
        d.set_item("trims", json_loads(py, &trims)?)?;
    }
    if let Some(found) = found {
        d.set_item("crossings", json_loads(py, &crossings_json(&found))?)?;
    }
    if let Some(met) = met {
        d.set_item("meetings", json_loads(py, &meetings_json(&met))?)?;
    }
    if let Some(l) = levels {
        d.set_item("levels", json_loads(py, &row_levels(&rows, l))?)?;
    }
    if let Some(changes) = changes {
        let changes = level_changes_json(&changes);
        d.set_item("level_changes", json_loads(py, &changes)?)?;
    }
    Ok(d)
}

/// The body axis (0 = u, 1 = v, 2 = w) of `gust`, or `None` for `control`;
/// one of the two must be given.
fn gust_axis(control: Option<&str>, gust: Option<&str>) -> PyResult<Option<usize>> {
    let refuse = |text: String| Err(PyValueError::new_err(text));
    match (control, gust) {
        (Some(_), Some(_)) => refuse("give either control or gust".into()),
        (None, None) => refuse("give control or gust".into()),
        (Some(_), None) => Ok(None),
        (None, Some(axis)) => match ["u", "v", "w"].iter().position(|a| *a == axis) {
            Some(i) => Ok(Some(i)),
            None => refuse(format!("gust must be \"u\", \"v\" or \"w\", not {axis:?}")),
        },
    }
}

/// `volar.frequency_response`'s `frequencies`: one or a list.
#[derive(FromPyObject)]
enum Frequencies {
    One(f64),
    Many(Vec<f64>),
}

impl Frequencies {
    /// The frequencies as a list, refused when there is none or one is not
    /// above zero.
    fn checked(self) -> PyResult<Vec<f64>> {
        let list = match self {
            Self::One(w) => vec![w],
            Self::Many(ws) => ws,
        };
        if list.is_empty() {
            return Err(PyValueError::new_err("the list of frequencies is empty"));
        }
        if !list.iter().all(|w| w.is_finite() && *w > 0.0) {
            return Err(PyValueError::new_err(
                "each frequency must be a finite number above zero",
            ));
        }
        Ok(list)
    }
}

/// The input columns of a sine and the one asked for: the controls', or the
/// air's along the body axes.
fn sine_inputs(
    built: &volar_cli::modes_json::FileCase,
    path: &std::path::Path,
    (control, axis): (Option<&str>, Option<usize>),
) -> PyResult<(Vec<Vec<f64>>, usize)> {
    let system = &built.case.system;
    Ok(match (control, axis) {
        (Some(name), _) => (system.b.clone(), control_column(built, path, name)?),
        (None, axis) => (
            volar_dyn::response::gust_inputs(&system.a),
            axis.expect("a control or a gust"),
        ),
    })
}

/// Each state's largest gain to a sine of a control or of the air, and its
/// bandwidth, as `volar bode --summary` writes them: a dict by the state's
/// name (`u`, `w`, `q`, ... as `volar.frequency_response` has them) of
/// `slowest_gain`, the gain at the slowest of `frequencies` (rad/s; by
/// default 0.01 to 100), `peak_gain`, the largest gain, `peak_frequency`,
/// where it is (None for a state that does not move, or that only rounding
/// moves: a gain below 1e-8 of what a gust gives it), and `bandwidth`, the
/// lowest frequency where the gain is 3 dB below the slowest one's (None
/// where it never falls that far). They are found between the frequencies,
/// not only on them. A gain is the state's change (radians) per degree of
/// `control`'s deflection, or per unit of the air's velocity along the body
/// axis `gust` ("u", "v" or "w"). The other keywords are those of
/// `volar.response`. Raises ValueError with the program's message when the
/// file, the case or the control is refused.
/// Where the vortex cores of a wake reach the tail, they move its short period:
/// `volar.derivatives(path, case, wake_cores=True)` says how far (see `volar.modes`).
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (path, frequencies = None, case = 1, *, control = None, gust = None, designs = None, approximate = false, rate_terms = false, lag = None, lag_pairs = None, polars = None, karman_tsien = false, kappa = None, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false))]
fn frequency_summary<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    frequencies: Option<Frequencies>,
    case: usize,
    control: Option<&str>,
    gust: Option<&str>,
    designs: Option<Designs>,
    approximate: bool,
    rate_terms: bool,
    lag: Option<&str>,
    lag_pairs: Option<Vec<(String, String)>>,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use volar_dyn::response::{CSV_HEADER, bode_summary, log_frequencies};
    let axis = gust_axis(control, gust)?;
    let frequencies = match frequencies {
        Some(list) => list.checked()?,
        // The program's own.
        None => log_frequencies(0.01, 100.0, 41),
    };
    let args = SystemArgs {
        designs,
        approximate,
        lag: lag_model(rate_terms, lag, lag_pairs)?,
        side: SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?,
        forces: (trailing_legs, profile_drag, body_velocity),
    };
    let built = args.of_case(py, &path, case)?;
    let (inputs, column) = sine_inputs(&built, &path, (control, axis))?;
    let a = &built.case.system.a;
    let states = py.detach(|| bode_summary(a, &inputs, column, &frequencies));
    let d = PyDict::new(py);
    for (name, s) in CSV_HEADER[1..].iter().zip(&states) {
        let row = PyDict::new(py);
        row.set_item("slowest_gain", s.slowest_gain)?;
        row.set_item("peak_gain", s.peak_gain)?;
        row.set_item("peak_frequency", s.peak_frequency)?;
        row.set_item("bandwidth", s.bandwidth)?;
        d.set_item(*name, row)?;
    }
    Ok(d)
}

/// The gain and phase margins of the loop in which `control` moves by minus
/// `gain` times the state `state` (a pitch or yaw damper), as `volar bode
/// --loop STATE=GAIN` gives them: `loop` (`state` and `gain`),
/// `gain_margins`, a row per `frequency` (rad/s) where the loop's phase
/// passes -180 degrees with the `factor` that takes the gain to an
/// oscillation that neither grows nor decays, `phase_margins`, a row per
/// `frequency` where the loop's gain passes one with the `degrees` of its
/// phase above -180, `closed_loop`, the least damped mode (`re`, 1/s, and
/// `im`, rad/s) of those that the loop moves and whether it is `stable`, and
/// `frequencies`, the slowest and the fastest of the keyword of that name
/// (rad/s; by default 0.01 to 100), between which the margins are found.
/// `gain` is the control's degrees per unit of the state, whose angles and
/// rates are in radians, or in degrees with `degrees=True` (`loop` then has
/// `q_deg` for `q`). `washout=T` puts a washout filter `T s / (T s + 1)` of T
/// seconds into the loop, as `volar bode --washout` does; `loop` then has
/// `washout` too, and the filter's own mode is one that the loop moves.
/// `servo=S` does the same with the lag of the control, `1 / (S s + 1)`. The other keywords are those of `volar.response`.
/// Raises ValueError with the program's message when the file, the case or
/// the control is refused, or the control does not move the state.
/// Where the vortex cores of a wake reach the tail, they move its short period:
/// `volar.derivatives(path, case, wake_cores=True)` says how far (see `volar.modes`).
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (path, control, state, gain, case = 1, *, frequencies = None, degrees = false, washout = None, servo = None, designs = None, approximate = false, rate_terms = false, lag = None, lag_pairs = None, polars = None, karman_tsien = false, kappa = None, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false))]
fn loop_margins<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    control: &str,
    state: &str,
    gain: f64,
    case: usize,
    frequencies: Option<Frequencies>,
    degrees: bool,
    washout: Option<f64>,
    servo: Option<f64>,
    designs: Option<Designs>,
    approximate: bool,
    rate_terms: bool,
    lag: Option<&str>,
    lag_pairs: Option<Vec<(String, String)>>,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use volar_dyn::response::{
        ANGLE_STATES, CSV_HEADER, CSV_HEADER_DEG, bode_summary, closed_loop_mode,
        lagged_loop_margins, lagged_loop_mode, log_frequencies, loop_margins, washed_loop_margins,
        washed_loop_mode,
    };
    let refuse = |text: String| Err(PyValueError::new_err(text));
    let at = state_row(state)?;
    all_finite([("gain", gain)].into_iter())?;
    if gain == 0.0 {
        return refuse("a gain of zero makes no loop".into());
    }
    lag_times(washout, servo, (true, ""))?;
    let frequencies = match frequencies {
        Some(list) => list.checked()?,
        // The program's own.
        None => log_frequencies(0.01, 100.0, 41),
    };
    let args = SystemArgs {
        designs,
        approximate,
        lag: lag_model(rate_terms, lag, lag_pairs)?,
        side: SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?,
        forces: (trailing_legs, profile_drag, body_velocity),
    };
    let built = args.of_case(py, &path, case)?;
    let (b, column) = sine_inputs(&built, &path, (Some(control), None))?;
    let (a, inputs) = (&built.case.system.a, &built.case.inputs);
    // The control's degrees per degree of the state.
    let k = if degrees && ANGLE_STATES.contains(&at) {
        gain.to_degrees()
    } else {
        gain
    };
    let vee = built.case.parval[volar_dyn::sysmat::ip::VEE];
    let (still, margins, mode) = py.detach(|| {
        let still = bode_summary(a, &b, column, &frequencies)[at].peak_frequency;
        let (at, units) = ((at, column), (vee, inputs.bref, inputs.unitl));
        let (margins, mode) = match (washout, servo) {
            (t, Some(servo)) => {
                let lags = (t.unwrap_or(f64::INFINITY), servo);
                (
                    lagged_loop_margins(a, &b, at, (k, lags), &frequencies),
                    lagged_loop_mode(a, &b, at, (k, lags), units),
                )
            }
            (Some(t), None) => (
                washed_loop_margins(a, &b, at, (k, t), &frequencies),
                washed_loop_mode(a, &b, at, (k, t), units),
            ),
            (None, None) => (
                loop_margins(a, &b, at, k, &frequencies),
                closed_loop_mode(a, &b, at, k, units),
            ),
        };
        (still.is_none(), margins, mode)
    });
    if still {
        return Err(no_loop(&path, control, state));
    }
    let mode = mode.map_err(|e| PyValueError::new_err(format!("{}: {}", path.display(), e.0)))?;
    let row = |one: (&str, f64), two: (&str, f64)| {
        let row = PyDict::new(py);
        row.set_item(one.0, one.1)?;
        row.set_item(two.0, two.1)?;
        PyResult::Ok(row)
    };
    let d = PyDict::new(py);
    let ends = |f: fn(f64, f64) -> f64| frequencies.iter().copied().reduce(f);
    d.set_item("frequencies", vec![ends(f64::min), ends(f64::max)])?;
    let header = if degrees {
        &CSV_HEADER_DEG[1..]
    } else {
        &CSV_HEADER[1..]
    };
    let asked = PyDict::new(py);
    asked.set_item("state", header[at])?;
    asked.set_item("gain", gain)?;
    if let Some(t) = washout {
        asked.set_item("washout", t)?;
    }
    if let Some(s) = servo {
        asked.set_item("servo", s)?;
    }
    d.set_item("loop", asked)?;
    let gains = margins.gain.iter();
    let gains = gains.map(|m| row(("frequency", m.w), ("factor", m.factor)));
    d.set_item("gain_margins", gains.collect::<PyResult<Vec<_>>>()?)?;
    let phases = margins.phase.iter();
    let phases = phases.map(|m| row(("frequency", m.w), ("degrees", m.degrees)));
    d.set_item("phase_margins", phases.collect::<PyResult<Vec<_>>>()?)?;
    if let Some(e) = mode {
        let closed = row(("re", e.re), ("im", e.im))?;
        closed.set_item("stable", e.re < 0.0)?;
        d.set_item("closed_loop", closed)?;
    }
    Ok(d)
}

/// How the states of run case `case` answer a sine of a control or of the
/// air: a dict of `frequency` (rad/s, as given) and a complex128 array per
/// state (`u`, `w`, `q`, `theta`, `v`, `p`, `r`, `phi`, `x`, `y`, `z`,
/// `psi`; radians), the state's change per degree of `control`'s deflection,
/// or per unit of the air's velocity along the body axis `gust` ("u", "v" or
/// "w"), at each of `frequencies` (one or a list, above zero): its `abs` is
/// the gain and `numpy.angle` of it the phase. The system is the one
/// `volar.modes(path, case, matrices=True)` gives, `x' = A x + B d`, and the
/// answer `(i w I - A)^-1 B`. The other keywords are those of
/// `volar.response`. Raises ValueError with the program's message when the
/// file, the case or the control is refused.
/// Where the vortex cores of a wake reach the tail, they move its short period:
/// `volar.derivatives(path, case, wake_cores=True)` says how far (see `volar.modes`).
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (path, frequencies, case = 1, *, control = None, gust = None, designs = None, approximate = false, rate_terms = false, lag = None, lag_pairs = None, polars = None, karman_tsien = false, kappa = None, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false))]
fn frequency_response<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    frequencies: Frequencies,
    case: usize,
    control: Option<&str>,
    gust: Option<&str>,
    designs: Option<Designs>,
    approximate: bool,
    rate_terms: bool,
    lag: Option<&str>,
    lag_pairs: Option<Vec<(String, String)>>,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::{Complex64, PyArray1};
    use volar_dyn::response::{CSV_HEADER, frequency_response};
    let axis = gust_axis(control, gust)?;
    let frequencies = frequencies.checked()?;
    let args = SystemArgs {
        designs,
        approximate,
        lag: lag_model(rate_terms, lag, lag_pairs)?,
        side: SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?,
        forces: (trailing_legs, profile_drag, body_velocity),
    };
    let built = args.of_case(py, &path, case)?;
    let system = &built.case.system;
    let (inputs, column) = sine_inputs(&built, &path, (control, axis))?;
    // The one input asked for.
    let input: Vec<Vec<f64>> = inputs.iter().map(|row| vec![row[column]]).collect();
    let answers = py.detach(|| {
        let at = |w: &f64| frequency_response(&system.a, &input, *w);
        frequencies.iter().map(at).collect::<Vec<_>>()
    });
    let d = PyDict::new(py);
    d.set_item("frequency", PyArray1::from_vec(py, frequencies))?;
    for (i, name) in CSV_HEADER[1..].iter().enumerate() {
        let value =
            |x: &Vec<Vec<volar_dyn::eigen::Complex>>| Complex64::new(x[i][0].re, x[i][0].im);
        let values = answers.iter().map(value).collect();
        d.set_item(*name, PyArray1::from_vec(py, values))?;
    }
    Ok(d)
}

/// The time history of run case `case` after a control step, a doublet or a
/// step gust, from the case's trimmed state, as `volar response` writes it:
/// a dict of float64 arrays by the CSV's column names, `t` (seconds) and the
/// changes of the twelve states (`u`, `w`, `q`, `theta`, `v`, `p`, `r`,
/// `phi`, `x`, `y`, `z`, `psi`; radians, or with `degrees=True` degrees,
/// named `q_deg` and so on). Give either `control`, a control's name, or
/// `gust`, "u", "v" or "w": the body axis the air moves along. `step` is the
/// deflection (degrees) or the air's velocity (the run case's units).
/// `doublet=HALF` deflects the control by `step` for so many seconds, by its
/// negative for as many, and then not at all. `time` is the last time and
/// `dt` the step between two, in seconds. `damper=(CONTROL, STATE, GAIN)` puts
/// the damper of `volar.loop_margins` to work: besides the input, the control
/// moves by minus the gain times the state (one of the twelve names above; an
/// angle or rate in degrees with `degrees=True`), and a last column, `damper`,
/// is how far, in degrees. `washout=T` puts a washout filter of that time
/// constant (seconds) into its loop, and with `servo=S` the control follows the
/// damper with a lag of that one. `approximate`, `rate_terms`, `lag`,
/// `lag_pairs`, `polars`, `karman_tsien`, `kappa`, `wave_drag`, `designs`,
/// `trailing_legs`, `profile_drag` and `body_velocity` are those of
/// `volar.modes`. Raises ValueError with the program's message when the file,
/// the case or the control is refused.
/// Where the vortex cores of a wake reach the tail, they move its short period:
/// `volar.derivatives(path, case, wake_cores=True)` says how far (see `volar.modes`).
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (path, case = 1, *, step, control = None, gust = None, doublet = None, time = 10.0, dt = 0.1, degrees = false, damper = None, washout = None, servo = None, designs = None, approximate = false, rate_terms = false, lag = None, lag_pairs = None, polars = None, karman_tsien = false, kappa = None, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false))]
fn response<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: usize,
    step: f64,
    control: Option<&str>,
    gust: Option<&str>,
    doublet: Option<f64>,
    time: f64,
    dt: f64,
    degrees: bool,
    damper: Option<(String, String, f64)>,
    washout: Option<f64>,
    servo: Option<f64>,
    designs: Option<Designs>,
    approximate: bool,
    rate_terms: bool,
    lag: Option<&str>,
    lag_pairs: Option<Vec<(String, String)>>,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use volar_dyn::response::{
        CSV_HEADER, CSV_HEADER_DEG, Damper, doublet_response, gust_inputs, step_response,
    };
    let refuse = |text: String| Err(PyValueError::new_err(text));
    let axis = gust_axis(control, gust)?;
    if doublet.is_some() && gust.is_some() {
        return refuse("doublet needs control".into());
    }
    all_finite([("step", step)].into_iter())?;
    for (name, value) in [
        ("doublet", doublet.unwrap_or(1.0)),
        ("time", time),
        ("dt", dt),
    ] {
        if !(value.is_finite() && value > 0.0) {
            return refuse(format!("{name} must be a finite number above zero"));
        }
    }
    lag_times(washout, servo, (damper.is_some(), "damper"))?;
    let mut damper = match damper {
        Some((control, state, gain)) => {
            all_finite([("gain", gain)].into_iter())?;
            let sweep = volar_cli::locus_rows::GainSweep {
                // Known once the file is read.
                control: 0,
                state: state_row(&state)?,
                gains: vec![gain],
                degrees,
                washout,
                servo,
            };
            Some((control, sweep))
        }
        None => None,
    };
    let args = SystemArgs {
        designs,
        approximate,
        lag: lag_model(rate_terms, lag, lag_pairs)?,
        side: SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?,
        forces: (trailing_legs, profile_drag, body_velocity),
    };
    let built = args.of_case(py, &path, case)?;
    let system = &built.case.system;
    let column = control
        .map(|c| control_column(&built, &path, c))
        .transpose()?;
    if let Some((control, sweep)) = &mut damper {
        sweep.control = control_column(&built, &path, control)?;
        if !sweep.is_loop(system) {
            return Err(no_loop(&path, control, sweep.state_name()));
        }
    }
    let times = volar_cli::dynamics::times(time, dt);
    let (states, turned) = py.detach(|| {
        let (inputs, i) = match (column, axis) {
            (Some(i), _) => (system.b.clone(), i),
            (None, axis) => (gust_inputs(&system.a), axis.expect("a control or a gust")),
        };
        let mut u = vec![0.0; inputs[0].len()];
        u[i] = step;
        match (&damper, doublet) {
            (Some((_, sweep)), _) => {
                let at_work = Damper {
                    state: sweep.state,
                    control: sweep.control,
                    gain: sweep.per_unit(sweep.gains[0]),
                    washout,
                    servo,
                };
                let plant = (&system.a, &system.b[..]);
                let answer = at_work.response(plant, (&inputs, &u), doublet, &times);
                (answer.states, Some(answer.moved))
            }
            (None, Some(half)) => (doublet_response(&system.a, &inputs, &u, half, &times), None),
            (None, None) => (step_response(&system.a, &inputs, &u, &times), None),
        }
    });
    let names = if degrees { CSV_HEADER_DEG } else { CSV_HEADER };
    let d = PyDict::new(py);
    d.set_item(names[0], numpy::PyArray1::from_vec(py, times))?;
    for (i, name) in names[1..].iter().enumerate() {
        let value = |x: &[f64; volar_dyn::sysmat::NSYS]| match name.ends_with("_deg") {
            true => x[i].to_degrees(),
            false => x[i],
        };
        let values = states.iter().map(value).collect();
        d.set_item(*name, numpy::PyArray1::from_vec(py, values))?;
    }
    if let Some(turned) = turned {
        d.set_item("damper", numpy::PyArray1::from_vec(py, turned))?;
    }
    Ok(d)
}

/// One control's name, or a list of them.
struct Names(Vec<String>);

impl<'a, 'py> FromPyObject<'a, 'py> for Names {
    type Error = PyErr;

    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(n) = ob.extract::<String>() {
            return Ok(Names(vec![n]));
        }
        ob.extract::<Vec<String>>().map(Names).map_err(|_| {
            let kind = ob.get_type();
            pyo3::exceptions::PyTypeError::new_err(format!(
                "expected a control's name (a str) or a list of them, not {}",
                kind.name()
                    .map_or_else(|_| "that".into(), |n| n.to_string())
            ))
        })
    }
}

/// `volar.sensitivities`'s `paths`: one model path (or "all" or "shape")
/// or a list.
enum Paths {
    One(String),
    Many(Vec<String>),
}

impl<'a, 'py> FromPyObject<'a, 'py> for Paths {
    type Error = PyErr;

    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(p) = ob.extract::<String>() {
            return Ok(Paths::One(p));
        }
        if let Ok(ps) = ob.extract::<Vec<String>>() {
            return Ok(Paths::Many(ps));
        }
        let kind = ob.get_type().name()?;
        Err(pyo3::exceptions::PyTypeError::new_err(format!(
            "argument 'paths': expected a model path (a str) or a list of them, not {kind}"
        )))
    }
}

/// How the outputs of the sweep file at `path`'s base run case change with
/// the model paths `paths` (one, a list, "all" for every path of the
/// model but the header values the run case has its own of, or "shape" for those that change the airplane's shape), as
/// `volar sweep FILE --sensitivities PATH,... --json` gives them: a dict
/// with `case`, `columns` (the outputs' names) and `paths`, one dict per
/// path with `path`, its `value` and the `step` used,
/// `derivatives` and `bounds` (each output's derivative and its error
/// bound, by name), `relative_error` and `error` (the message of a path
/// whose sides can't be solved, its numbers None). `tol` halves each step
/// until every bound is within that fraction of its output, `columns`
/// keeps only those outputs, `sort` puts the path first that changes that
/// output most for the same relative change of its value, and `top` keeps
/// so many of the sorted paths. `fast=False` solves every path anew, bit
/// for bit as `volar solve` does, where a path that moves few of the
/// vortices is otherwise solved from the unedited model's factors (equal to
/// round-off; without `fast` the file's own key counts); the dict's `fast`
/// says which. `doubled=True` adds to each path `doubled`, its numbers at
/// twice the model's vortex counts: where the two differ much, they are the
/// mesh's more than the airplane's. The dict's `mesh_decides` then counts
/// them: of `numbers`, `signs` have another sign at twice the counts and
/// `apart` more differ by over a tenth. Raises ValueError when the file, a path or
/// an output's name is refused (the message `volar sweep` prints).
#[pyfunction]
#[pyo3(signature = (path, paths, *, tol = None, columns = None, sort = None, top = None, fast = None, doubled = false))]
#[allow(clippy::too_many_arguments)]
fn sensitivities<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    paths: Paths,
    tol: Option<f64>,
    columns: Option<Vec<String>>,
    sort: Option<String>,
    top: Option<usize>,
    fast: Option<bool>,
    doubled: bool,
) -> PyResult<Bound<'py, PyAny>> {
    use volar_cli::sensitivities::{Options, Refused, table, table_json};
    let refused = |m: &str| Err(PyValueError::new_err(m.to_string()));
    let paths = match paths {
        Paths::One(p) => vec![p],
        Paths::Many(ps) if ps.is_empty() => return refused("the list of paths is empty"),
        Paths::Many(ps) => ps,
    };
    if tol.is_some_and(|t| !(t > 0.0 && t.is_finite())) {
        return refused("tol must be a finite number above zero");
    }
    match top {
        Some(_) if sort.is_none() => return refused("top needs sort"),
        Some(0) => return refused("top must be at least 1"),
        _ => {}
    }
    let options = Options {
        tol,
        columns: columns.unwrap_or_default(),
        sort,
        top,
        fast,
        doubled,
    };
    let text = py
        .detach(|| table(&path, &paths, &options).map(|t| table_json(&path, &t).to_string()))
        .map_err(|e| {
            PyValueError::new_err(match e {
                Refused::Sweep(m) | Refused::Paths(m) => m,
                Refused::Sort(m) => format!("sort: {m}"),
                Refused::Columns(m) => format!("columns: {m}"),
            })
        })?;
    py.import("json")?.getattr("loads")?.call1((text,))
}

/// `volar.strip_polars`' and `Prepared.stall`'s `alpha`: one angle or
/// several.
#[derive(FromPyObject)]
enum Alphas {
    One(f64),
    Many(Vec<f64>),
}

impl Alphas {
    /// The angles; a ValueError without any, or for one that is not finite.
    fn list(self) -> PyResult<Vec<f64>> {
        let alphas = match self {
            Alphas::One(a) => vec![a],
            Alphas::Many(a) if a.is_empty() => {
                return Err(PyValueError::new_err("the list of alphas is empty"));
            }
            Alphas::Many(a) => a,
        };
        if alphas.iter().any(|a| !a.is_finite()) {
            return Err(PyValueError::new_err("alpha must be finite"));
        }
        Ok(alphas)
    }
}

/// The lifts of `at_cl=`, none without it, and whether they came as a list
/// (T3756); a ValueError for an empty list, or for one that is not finite.
fn lifts(at_cl: Option<Alphas>) -> PyResult<(Vec<f64>, bool)> {
    let (lifts, list) = match at_cl {
        None => (Vec::new(), false),
        Some(Alphas::One(cl)) => (vec![cl], false),
        Some(Alphas::Many(all)) if all.is_empty() => {
            return Err(PyValueError::new_err("the list of lifts at_cl is empty"));
        }
        Some(Alphas::Many(all)) => (all, true),
    };
    all_finite(lifts.iter().map(|cl| ("at_cl", *cl)))?;
    Ok((lifts, list))
}

/// The speeds of `at_speed=` (T3809) as [`lifts`] takes `at_cl=`; a
/// ValueError for one that is not above zero too, as `volar stall
/// --at-speed` refuses it.
fn speeds(at_speed: Option<Alphas>) -> PyResult<(Vec<f64>, bool)> {
    let (speeds, list) = match at_speed {
        None => (Vec::new(), false),
        Some(Alphas::One(v)) => (vec![v], false),
        Some(Alphas::Many(all)) if all.is_empty() => {
            return Err(PyValueError::new_err(
                "the list of speeds at_speed is empty",
            ));
        }
        Some(Alphas::Many(all)) => (all, true),
    };
    all_finite(speeds.iter().map(|v| ("at_speed", *v)))?;
    match speeds.iter().find(|v| **v <= 0.0) {
        Some(v) => Err(PyValueError::new_err(format!(
            "at_speed: {v}: a speed must be above zero"
        ))),
        None => Ok((speeds, list)),
    }
}

/// `volar.stall_polar`'s `cg`: one place, or several (T3465).
#[derive(FromPyObject)]
enum Places {
    One(f64),
    Many(Vec<f64>),
}

impl Places {
    /// The places; a ValueError without any, or for one that is not finite.
    fn list(self) -> PyResult<Vec<f64>> {
        let list = match self {
            Self::One(x) => vec![x],
            Self::Many(list) if list.is_empty() => {
                return Err(PyValueError::new_err("the list of places cg is empty"));
            }
            Self::Many(list) => list,
        };
        all_finite(list.iter().map(|x| ("cg", *x)))?;
        Ok(list)
    }
}

/// A control's deflection in `volar.stall_polar`'s `controls`: one, or
/// several (T3052).
#[derive(FromPyObject)]
enum Deflections {
    One(f64),
    Many(Vec<f64>),
}

impl Deflections {
    /// The deflections; a ValueError without any, or for one of `name`'s that
    /// is not finite.
    fn list(self, name: &str) -> PyResult<Vec<f64>> {
        let list = match self {
            Self::One(d) => vec![d],
            Self::Many(list) if list.is_empty() => {
                let why = format!("the list of deflections of {name} is empty");
                return Err(PyValueError::new_err(why));
            }
            Self::Many(list) => list,
        };
        all_finite(list.iter().map(|d| (name, *d)))?;
        Ok(list)
    }
}

/// Each strip's section polar over an alpha sweep (degrees) about a run
/// case's state, as `volar polars FILE --alpha A,B,... --case N` prints it:
/// a dict of numpy arrays under the CSV's column names, one entry per strip
/// and alpha. `strip` holds integers from 1; `re`, `mach`, `alpha`, `cl`,
/// `cd`, `cm` and the section table's `table_cd` and `table_cm` at that cl
/// are float64, NaN where the CSV's cell is empty (a strip without a
/// section polar). `polars` names the side file, NAME.polars beside the
/// .avl file when left out. Each alpha at which strips read their tables
/// past an edge gives a UserWarning with the words `volar polars` prints.
/// `karman_tsien=True` reads the tables, measured at Mach 0, with the
/// Karman-Tsien rule, as `volar polars --karman-tsien` does.
/// `critical_mach=True` adds the column `mcr`, each row's Korn critical Mach
/// number, `kappa` its technology factor (0.87 when left out).
/// `wave_drag=KAPPA` adds Lock's wave drag with that technology factor to
/// each strip's `cd`, as `volar polars --wave-drag` does; with
/// `critical_mach` the critical Mach numbers use it too and the column `cdw`
/// holds the part added. `designs` (a
/// dict of names and values) sets design variables, as `--design` does.
/// `trim_with_polars=True` trims a case that needs it with the section
/// polars, as `volar polars --trim-with-polars` does.
/// Raises OSError when a file is missing, and ValueError with `volar
/// polars`' message when a file, the run case or a state is refused.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (path, alpha, case = 1, *, polars = None, karman_tsien = false, critical_mach = false, kappa = None, wave_drag = None, designs = None, trim_with_polars = false))]
fn strip_polars<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    alpha: Alphas,
    case: usize,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    critical_mach: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    designs: Option<Designs>,
    trim_with_polars: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::PyArray1;
    use volar_cli::strip_polars::{Refused, file_case_csv};
    let alphas = alpha.list()?;
    let designs: Vec<(String, f64)> = designs.unwrap_or_default().into_iter().collect();
    all_finite(designs.iter().map(|(n, v)| (n.as_str(), *v)))?;
    check_wave_drag(wave_drag, kappa)?;
    let kappa = critical_kappa(critical_mach, kappa)?;
    let critical = critical_mach.then_some(kappa);
    let (csv, warnings) = py
        .detach(|| {
            file_case_csv(
                &path,
                &alphas,
                case,
                polars.as_deref(),
                (karman_tsien, critical, wave_drag),
                &designs,
                trim_with_polars,
            )
        })
        .map_err(|e| match e {
            Refused::File(m) => PyOSError::new_err(m),
            Refused::Case(m) => PyValueError::new_err(m),
        })?;
    let side = polars.unwrap_or_else(|| volar_io::case::companion_path(&path, "polars"));
    warn_side_file(py, &path, Some(&side))?;
    warn_all(py, warnings)?;
    let mut lines = csv.lines();
    let names: Vec<&str> = lines.next().unwrap_or_default().split(',').collect();
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    let bad = |cell: &str| PyValueError::new_err(format!("`{cell}` is not a number"));
    let d = PyDict::new(py);
    for (k, name) in names.iter().enumerate() {
        let cells = rows.iter().map(|r| r[k]);
        if k == 0 {
            let column = cells
                .map(|c| c.parse::<i64>().map_err(|_| bad(c)))
                .collect::<PyResult<Vec<_>>>()?;
            d.set_item(*name, PyArray1::from_vec(py, column))?;
            continue;
        }
        let column = cells
            .map(|c| match c {
                "" => Ok(f64::NAN),
                c => c.parse::<f64>().map_err(|_| bad(c)),
            })
            .collect::<PyResult<Vec<_>>>()?;
        d.set_item(*name, PyArray1::from_vec(py, column))?;
    }
    Ok(d)
}

// T2726.
/// The lift curve past stall of run case `case` of the .avl file at `path`,
/// the table `volar stall FILE --alpha A,B,... --case N` prints, as a dict of
/// numpy arrays ready for pandas.DataFrame: one row per angle of attack of
/// `alpha` (degrees, one or several, solved in the order given, so begin
/// below stall). `alpha`, `CL` (the airplane's from the strips held to their
/// section polars, on `Sref`), `CL_lattice` (the lattice's own, a solve's
/// `CLff`), `CDvis` (the strips' profile
/// drag, from their polars), `Cm` (the pitching moment about the run case's
/// reference point, from the strips' lift, drag and polars' cm) and `stalled` (how many strips are past their polar's largest lift, and in `stalled_down`
/// how many past its least, where a strip is) are float64; `on_branch` is False for
/// the nearest solution found, off the branch of the row before, and for one that
/// comes back from the next solved angle. An angle without a solution has NaN and False, and its reason in the list
/// `message` (None otherwise).
/// A run case that trims is trimmed first, and its trimmed controls, rates
/// and sideslip hold at every angle; `beta` and `controls` (a dict of names
/// and deflections), in degrees, replace them, and `mach` its Mach number.
/// `designs` (a dict too) sets design variables, for the trim as well.
/// `polars` names the side file, NAME.polars beside the .avl file when left
/// out, and `trim_with_polars=True` trims a case that needs it with them, as
/// `volar stall --trim-with-polars` does. `karman_tsien=True` and `kappa` are `Prepared.stall`'s, which also
/// gives each strip's numbers and where stall starts; the strips past or near
/// their critical Mach number are named in a UserWarning only, as those read
/// past a table's edge are. `induced_drag=True` adds `CDind`, the induced drag of
/// the strips' lift (`volar stall --induced-drag`), and the dicts `best_glide` and
/// (with a mass, a gravity and a density) `least_sink` of `Prepared.stall`, their angles in
/// degrees; `other_drag=CD` counts the drag coefficient of what has no strips
/// in them. In the tables below they are the columns `best_glide` and
/// `least_sink`, with `refine=True` also `refined_glide` and `refined_sink`,
/// and their angles `alpha_best_glide` and so on, where a row has them.
/// `speed_polar=True` adds the speed and the sink rate of the steady glide at every
/// angle, the arrays `speed` and `sink` (`volar stall --speed-polar`), NaN where
/// the wing does not lift; it needs `induced_drag=True` and a weight.
/// `own_speed=True` reads the polars of each angle at the speed that the
/// airplane flies at there, as `Prepared.stall` does (`volar stall
/// --own-speed`), and adds these speeds as `own_speed`; the tables below are
/// then of such angles. `damping=True` adds `volar stall --damping`'s
/// columns: the roll damping `Clp` and each control's rolling moment per
/// degree, `Cl_d(NAME)`, the yawing moments `Cnp` and `Cn_d(NAME)` of the
/// same roll and controls, `Clr` and `Cnr` of a yaw rate, and `autorotation=True` those of `volar stall
/// --autorotation`: the steady roll rate that a dropped wing settles at,
/// `p'b/2V_right` and `p'b/2V_left`, and the one from which the roll drives
/// itself, `from_right` and `from_left`, and `Cn_right` and `Cn_left`, the
/// yawing moments in those rolls. `autorotation="all"` also gives the
/// faster rates that a harder push takes the wing to, as `volar stall
/// --autorotation --json` does, `faster_right` and `faster_left`: per angle a
/// list of pairs, the rate that the push has to pass and the one the wing then
/// settles at, and the yawing moments in those rolls, `faster_Cn_right` and
/// `faster_Cn_left`. `cm_zero="elevator"` is `volar stall
/// --cm-zero elevator`: that control holds `Cm` at zero at every angle, and
/// `trim(elevator)` is its deflection, NaN without a solution (a UserWarning
/// then says between which angles it does and why not further, and another names
/// a second deflection that does it with more lift). With its stops,
/// `cm_zero=("elevator", -25, 15)` (degrees), the dict also has `stops`: a dict
/// with them, `min` and `max`, the largest lift that it holds between them and
/// its angle, `CLmax`, and the angles about that one, `from` and `to`, where it
/// stays between them; None where it does at no angle, and a list with one per
/// row in the tables over deflections and places below, with that lift also in
/// the columns `CLmax_stops` and `alpha_CLmax_stops`. `cg=0.2` puts
/// the center of gravity at that x, in the file's lengths, as `volar stall
/// --cg` does. `extend_polars=True` is `volar stall --extend-polars`: every
/// polar that ends past stall goes on to 90 degrees, and a UserWarning says
/// from which angles they are made up; `made_up` counts at each angle the
/// strips past their own polar's end. `refine=True` is `volar stall --refine`:
/// the largest lift, or the first peak where the lift climbs again past it, in
/// steps of 0.05 degrees about where the angles have it, as the dict `refined`
/// with `CL`, `alpha`, `from`, `to`, `of`, with `cm_zero` `trim`, and with
/// strips stalled at `from` already `from_stalled`, with `refined_least` the
/// same of the least lift of a wing that stalls upside down, and in the
/// tables below as the columns `refined` and `alpha_refined` (with a row whose
/// wing stalls upside down also `CLmin`, `alpha_CLmin`, `refined_least` and
/// `alpha_refined_least`); with the stops also
/// the largest lift between them, as `refined` in `stops` and the columns
/// `refined_stops` and `alpha_refined_stops`. `at_cl=0.8` is `volar stall
/// --at-cl 0.8`: the angle that carries this lift, with the drag and the
/// moment there, as the dict `at_CL` of `Prepared.stall`, in degrees, or a
/// list of them for a list of lifts; not in the tables below, but in each of `each`. `at_speed=30`
/// is `volar stall --at-speed 30`: the same at the lift coefficient of level
/// flight at that speed (at the run case's bank angle), from the mass, gravity
/// and density of the run case or the mass file and in the mass file's units,
/// as the item `at_speed` with the `speed`; its polars are read at that speed's
/// Reynolds numbers. With a list of deflections for one of `controls`, the dict has a row per deflection instead, as `volar stall --control
/// NAME=A,B,...` prints it: the deflections under the control's name,
/// `CLmax` and its angle `alpha_CLmax`, where some row's lift climbs again past
/// its peak at the stall that `first_peak` and `alpha_first_peak`, the angle `alpha_stall` where stall
/// starts and the `strip` (from 1) it starts on, how many angles `failed`,
/// and which and why in `message`; NaN where there is none, and in every
/// column for a deflection outside a flap table. A list of places for `cg`
/// gives a row per place in the same way, as `volar stall --cg X,Y,...` prints
/// it, with the places under `X_cg`; one where the run case does not trim has
/// NaN and its `message`. `each=True` adds the list `each` to either table: per
/// row the dict that one call for that setting alone gives, an array per
/// angle, or None for a row without a curve; `damping`, `autorotation`, `speed_polar`,
/// `at_cl` and `at_speed` are then allowed too. Raises OSError when a file
/// is missing, and ValueError with `volar stall`'s message when a file, the run case or a
/// name is refused.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (path, alpha, case = 1, *, polars = None, mach = None, beta = None, controls = None, designs = None, karman_tsien = false, kappa = None, trim_with_polars = false, induced_drag = false, other_drag = None, speed_polar = false, own_speed = false, damping = false, autorotation = Rolls::None, cm_zero = None, cg = None, extend_polars = false, refine = false, at_cl = None, at_speed = None, each = false))]
fn stall_polar<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    alpha: Alphas,
    case: usize,
    polars: Option<std::path::PathBuf>,
    mach: Option<f64>,
    beta: Option<f64>,
    controls: Option<std::collections::BTreeMap<String, Deflections>>,
    designs: Option<Designs>,
    karman_tsien: bool,
    kappa: Option<f64>,
    trim_with_polars: bool,
    induced_drag: bool,
    other_drag: Option<f64>,
    speed_polar: bool,
    own_speed: bool,
    damping: bool,
    autorotation: Rolls,
    cm_zero: Option<Held>,
    cg: Option<Places>,
    extend_polars: bool,
    refine: bool,
    at_cl: Option<Alphas>,
    at_speed: Option<Alphas>,
    each: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use volar_cli::strip_polars::{no_side_file, session, stall_state};
    let degrees = alpha.list()?;
    let controls = controls.unwrap_or_default().into_iter();
    let controls = controls
        .map(|(name, d)| d.list(&name).map(|list| (name, list)))
        .collect::<PyResult<Vec<_>>>()?;
    let designs: Vec<(String, f64)> = designs.unwrap_or_default().into_iter().collect();
    let cg = cg.map(Places::list).transpose()?.unwrap_or_default();
    let numbers = [("mach", mach), ("beta", beta)];
    all_finite(numbers.iter().filter_map(|(n, v)| Some((*n, (*v)?))))?;
    let at_cl = lifts(at_cl)?;
    let at_speed = speeds(at_speed)?;
    check_other_drag(induced_drag, other_drag)?;
    check_speed_polar(speed_polar, induced_drag)?;
    // T3052: the control with several deflections.
    let mut several = controls.iter().filter(|(_, list)| list.len() > 1);
    let varied = several.next();
    if let (Some((first, _)), Some((other, _))) = (varied, several.next()) {
        return Err(PyValueError::new_err(format!(
            "{other}: only one control may have several deflections, and {first} has them"
        )));
    }
    let one_only = [
        (damping && !each, "damping"),
        (autorotation != Rolls::None && !each, "autorotation"),
        (speed_polar && !each, "speed_polar"),
        (!at_cl.0.is_empty() && !each, "at_cl"),
        (!at_speed.0.is_empty() && !each, "at_speed"),
    ];
    let one_only = one_only
        .into_iter()
        .find(|(on, _)| *on)
        .map(|(_, what)| what);
    if let (Some((name, list)), Some(what)) = (varied, one_only) {
        return Err(PyValueError::new_err(format!(
            "{what} needs one deflection of {name}: the table over {} has no column for it, \
             but each=True gives every curve",
            list.len()
        )));
    }
    // T3465: the places of the center of gravity, when there are several.
    let places = Some(&cg[..]).filter(|places| places.len() > 1);
    if let Some(places) = places {
        if let Some((name, list)) = varied {
            return Err(PyValueError::new_err(format!(
                "only one of cg and controls may have several values: cg has {}, and {name} has {}",
                places.len(),
                list.len()
            )));
        }
        if let Some(what) = one_only {
            return Err(PyValueError::new_err(format!(
                "{what} needs one cg: the table over {} places has no column for it, \
                 but each=True gives every curve",
                places.len()
            )));
        }
    }
    if each && varied.is_none() && places.is_none() {
        return Err(PyValueError::new_err(
            "each needs several deflections of one of controls, or several places for cg",
        ));
    }
    let side = match polars {
        Some(side) => side,
        None => {
            let side = volar_io::case::companion_path(&path, "polars");
            if !side.is_file() {
                return Err(PyOSError::new_err(no_side_file(&path)));
            }
            side
        }
    };
    let mut args = SideArgs::new(Some(side.clone()), karman_tsien, (kappa, None), None)?;
    args.extended = extend_polars;
    args.refined = refine;
    args.glide = induced_drag.then_some(other_drag);
    std::fs::File::open(&path)
        .map_err(|e| PyOSError::new_err(format!("can't read {}: {e}", path.display())))?;
    let loaded =
        volar_cli::modes_json::load_quiet(&path, "stall").map_err(PyValueError::new_err)?;
    warn_model(py, &loaded.file, &loaded.mesh, &path)?;
    let run_name = loaded.run_name;
    let n = match &loaded.run {
        RunFile::Read { tables, .. } => tables.nrun,
        _ => 0,
    };
    if case == 0 {
        return Err(PyValueError::new_err("run cases count from 1"));
    }
    let mass_path = volar_cli::mass_file::path_for(&path);
    let m = &mut Loaded {
        case: Case {
            avl_path: path.clone(),
            avl: loaded.file,
            mass: volar_io::mass::read_mass_file(&mass_path).ok(),
            mass_path,
            run_path: volar_io::case::companion_path(&path, "run"),
            run: loaded.run,
        },
        deldes: Vec::new(),
        forces: ForceOptions::default(),
        mesh: loaded.mesh,
    };
    m.deldes = m.design_values(&path, &designs)?;
    let one = volar_cli::cli::CaseArg::One(case);
    volar_cli::modes_json::wanted_cases(one, n, &run_name).map_err(PyValueError::new_err)?;
    args.own_speed = own_speeds(&m.case, case, own_speed)?;
    args.speed_polar = speed_polar;
    if speed_polar && volar_cli::stall_at_speed::unit_lift_speed(&m.case, case).is_none() {
        return Err(lacks_speed(&m.case, case));
    }
    let names = m.case.avl.control_names();
    let name = path.display().to_string();
    let deflections = controls
        .iter()
        .map(|(wanted, list)| Ok((control_index(&names, wanted, &name)?, list[0])))
        .collect::<Result<Vec<_>, String>>()
        .map_err(PyValueError::new_err)?;
    let (cm_zero, stops) = held_control(&m.case.avl, &name, cm_zero)?;
    if let Some(i) = cm_zero
        && controls.iter().any(|(set, _)| set == names[i])
    {
        return Err(PyValueError::new_err(format!(
            "cm_zero: controls sets the deflection of {}",
            names[i]
        )));
    }
    if let RunFile::Read { tables, .. } = &mut m.case.run {
        use volar_io::run::tables::Parameter;
        for (parameter, value) in [
            (Parameter::Mach, mach),
            (Parameter::XCg, cg.first().copied()),
        ] {
            if let Some(value) = value {
                tables.parval[case - 1][parameter as usize] = value;
            }
        }
    }
    let with = if trim_with_polars {
        side_opens(&side)?;
        let polars = read_polars_with_flaps(&side, &m.case.avl, &m.case.avl_path);
        let mut polars = polars.map_err(PyValueError::new_err)?;
        polars.span.karman_tsien = karman_tsien;
        let s = session(&m.case, &m.mesh, case, &run_name, Some(&polars));
        let s = s.map_err(PyValueError::new_err)?;
        Some((polars, s))
    } else {
        None
    };
    // The state of `of` with the sideslip and the deflections, and its
    // solutions.
    let state_of = |of: &Case| -> Result<(OperatingPoint, RustPrepared), String> {
        let with = with.as_ref().map(|(p, s)| (p, s));
        // A trim's setup is the curve's (T3624).
        let last = volar_cli::last_setup::LastSetup::default();
        let mut point = stall_state(of, &m.mesh, case, &run_name, &m.deldes, with, &last)?;
        if let Some(beta) = beta {
            point.beta = beta.to_radians();
        }
        for (i, deg) in &deflections {
            point.delcon[*i] = *deg;
        }
        let of = (&m.case.avl, &m.mesh, ForceOptions::default());
        let prepared = (last.into_setup(of, point.mach, point.xyz_ref))
            .map_err(|e| format!("run case {case} of {name}: {e}"))?
            .twisted(&m.deldes);
        Ok((point, prepared))
    };
    let level = volar_cli::stall_at_speed::case_lifts(&at_speed.0, &m.case, case, &run_name)
        .map_err(|e| PyValueError::new_err(e.replacen("--at-speed", "at_speed", 1)))?;
    if each {
        args.each = Some(Each {
            damping,
            rolls: autorotation,
            at_cl: at_cl.clone(),
            at_speed: (level.clone(), at_speed.1),
        });
    }
    if let Some(places) = places {
        let states: Vec<_> = py.detach(|| {
            let states = places.iter().map(|&x| {
                let mut of = m.case.clone();
                if let RunFile::Read { tables, .. } = &mut of.run {
                    tables.parval[case - 1][volar_io::run::tables::Parameter::XCg as usize] = x;
                }
                state_of(&of)
            });
            states.collect()
        });
        // The Mach number is the same at every place that trims.
        let first = states.iter().position(Result::is_ok).unwrap_or(0);
        let (point, prepared) =
            (states[first].as_ref()).map_err(|e| PyValueError::new_err(e.clone()))?;
        let rows = StallRows::Places(places, &states);
        let held = (cm_zero, stops);
        return stall_deflections(
            py, m, prepared, case, point, &degrees, &side, &args, rows, held,
        );
    }
    let (point, prepared) = py
        .detach(|| state_of(&m.case))
        .map_err(PyValueError::new_err)?;
    if let Some((name, list)) = varied {
        let rows = StallRows::Control(name, list);
        let held = (cm_zero, stops);
        return stall_deflections(
            py, m, &prepared, case, &point, &degrees, &side, &args, rows, held,
        );
    }
    let radians: Vec<f64> = degrees.iter().map(|a| a.to_radians()).collect();
    let wanted = StallWanted {
        induced: induced_drag,
        other_drag,
        unit_lift_speed: volar_cli::stall_at_speed::unit_lift_speed(&m.case, case),
        own_speed: args.own_speed,
        damping,
        autorotation: autorotation != Rolls::None,
        faster_rolls: autorotation == Rolls::All,
        cm_zero,
        stops,
        also_held: true,
        refine,
        at_cl: &at_cl.0,
        at_speed: &level,
    };
    let state = [(String::new(), point)];
    let tables = stall_tables(
        py,
        m,
        &[&prepared],
        case,
        &state,
        &radians,
        &side,
        &args,
        wanted,
    )?;
    let (mut table, _) = tables.into_iter().next().expect("one state has one table");
    table.speed_polar = speed_polar;
    let d = curve_dict(py, &table, &degrees, refine)?;
    at_lift_items(py, &d, &table, (at_cl.1, at_speed.1))?;
    Ok(d)
}

/// `at_CL` and `at_speed` of `volar.stall_polar`'s `table`, where they were
/// asked for; whether each was asked for as a list.
fn at_lift_items(
    py: Python<'_>,
    d: &Bound<'_, PyDict>,
    table: &volar_cli::stall_table::StallTable,
    (cls, speeds): (bool, bool),
) -> PyResult<()> {
    at_cl_item(py, d, table, cls, f64::to_degrees)?;
    let level = ("at_speed", &table.at_speed[..]);
    at_lift_item(py, d, level, speeds, f64::to_degrees)
}

/// `volar.stall_polar`'s dict of `table` at the angles `degrees`, without the
/// lifts looked for: of one state, or (T4003) of each in a table of several.
fn curve_dict<'py>(
    py: Python<'py>,
    table: &volar_cli::stall_table::StallTable,
    degrees: &[f64],
    refine: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::PyArray1;
    let points = &table.sweep.points;
    let d = PyDict::new(py);
    let lift = table.cl.iter().map(|c| c.unwrap_or(f64::NAN)).collect();
    let drag = table.cdvis.iter().map(|c| c.unwrap_or(f64::NAN)).collect();
    let pitch = table.cm.iter().map(|c| c.unwrap_or(f64::NAN)).collect();
    let stalled = (0..points.len())
        .map(|k| table.stalled(k).map_or(f64::NAN, |s| s.len() as f64))
        .collect();
    for (name, values) in [
        ("alpha", degrees.to_vec()),
        ("CL", lift),
        ("CL_lattice", table.lattice.clone()),
        ("CDvis", drag),
        ("Cm", pitch),
        ("stalled", stalled),
    ] {
        d.set_item(name, PyArray1::from_vec(py, values))?;
    }
    // T3557: where a strip is stalled upside down.
    if table.starts_down().is_some() {
        let strips = |k| table.stalled_down(k).map_or(f64::NAN, |s| s.len() as f64);
        let strips = (0..points.len()).map(strips).collect();
        d.set_item("stalled_down", PyArray1::from_vec(py, strips))?;
    }
    let on = points.iter().map(|p| p.solution.is_ok() && p.on_branch);
    d.set_item("on_branch", PyArray1::from_iter(py, on))?;
    if table.own_ends.is_some() {
        let strips = |k| table.made_up(k).map_or(f64::NAN, |s| s.len() as f64);
        let strips = (0..points.len()).map(strips).collect();
        d.set_item("made_up", PyArray1::from_vec(py, strips))?;
    }
    roll_items(py, &d, table)?;
    let why = points
        .iter()
        .map(|p| p.solution.as_ref().err().map(|e| table.why(e)));
    d.set_item("message", why.collect::<Vec<_>>())?;
    if let Some(stops) = stops_dict(py, table, f64::to_degrees, degrees)? {
        d.set_item("stops", stops)?;
    }
    if refine {
        refined_items(py, &d, table, f64::to_degrees)?;
    }
    glide_items(py, &d, table, f64::to_degrees)?;
    Ok(d)
}

/// T2437: `levels` (`category` and `class`) in `d` when `sweep` has
/// `hq_category` and `hq_class`.
fn levels_item(
    py: Python<'_>,
    d: &Bound<'_, PyDict>,
    sweep: &volar_io::sweep::SweepFile,
) -> PyResult<()> {
    if let Some((category, class)) = &sweep.hq {
        let l = PyDict::new(py);
        l.set_item("category", category)?;
        l.set_item("class", class)?;
        d.set_item("levels", l)?;
    }
    Ok(())
}

/// The `uses` item (T3084, T3089): what the sweep file at `path` uses, as the
/// program's JSON has it.
fn uses_item(
    py: Python<'_>,
    d: &Bound<'_, PyDict>,
    path: &std::path::Path,
    sweep: &volar_io::sweep::SweepFile,
    files: (&std::path::Path, &std::path::Path, &std::path::Path),
) -> PyResult<()> {
    let uses = volar_cli::sweep_trims::uses_json(path, sweep, files);
    let loads = py.import("json")?.getattr("loads")?;
    d.set_item("uses", loads.call1((uses.to_string(),))?)
}

/// The sweep's `no_wake_lag` item (T2766), when its rate terms find no wake
/// lag in the model, as the program's JSON has it.
fn no_wake_lag_item(
    py: Python<'_>,
    d: &Bound<'_, PyDict>,
    sweep: &volar_io::sweep::SweepFile,
    model: &std::path::Path,
) -> PyResult<()> {
    if let Some(n) = volar_cli::sweep_trims::no_wake_lag_json(sweep, model) {
        let loads = py.import("json")?.getattr("loads")?;
        d.set_item("no_wake_lag", loads.call1((n.to_string(),))?)?;
    }
    Ok(())
}

/// The sweep's `idle_fast` item (T3406), when its `fast` key changes nothing.
fn idle_fast_item(
    d: &Bound<'_, PyDict>,
    sweep: &volar_io::sweep::SweepFile,
    model: &std::path::Path,
    run: &std::path::Path,
) -> PyResult<()> {
    if let Some(n) = volar_cli::sweep_trims::idle_fast(sweep, None, model, run) {
        d.set_item("idle_fast", n)?;
    }
    Ok(())
}

/// The warnings about the section polars of the sweep file at `path` (T3934).
fn sweep_polar_warnings(path: &std::path::Path) -> Vec<String> {
    volar_aero::sweep::checked_sweep_file(path).map_or_else(
        |_| Vec::new(),
        |(sweep, model, ..)| volar_cli::strip_polars::sweep_file_warnings(path, &sweep, &model),
    )
}

/// The sweep's `extended_polars` item (T3679), when it carries its polars on,
/// its `no_flap_table` item (T3770), when its stall columns lack one, and its
/// `polar_warnings` (T3934), when there are any.
fn stall_column_items(d: &Bound<'_, PyDict>, path: &std::path::Path) -> PyResult<()> {
    if let Some(found) = volar_aero::sweep::extended_polars(path) {
        let e = PyDict::new(d.py());
        e.set_item("above", found.above)?;
        e.set_item("below", found.below)?;
        e.set_item("left", found.left)?;
        d.set_item("extended_polars", e)?;
    }
    if let Some(found) = volar_aero::sweep::bare_flaps(path) {
        let e = PyDict::new(d.py());
        let note = found.note();
        e.set_item("controls", found.controls)?;
        e.set_item("note", note)?;
        d.set_item("no_flap_table", e)?;
    }
    let warnings = sweep_polar_warnings(path);
    if !warnings.is_empty() {
        d.set_item("polar_warnings", warnings)?;
    }
    Ok(())
}

/// The sweep's `case_notes` item (T3940), when its base run case is odd, and its
/// `left_out` item (T3324), when that case leaves out what
/// the model gives, as the program's JSON has it; T3969: and `split_wings`,
/// when surfaces of the model that meet stand in different components, and
/// `reference_doubts` (T4058), when its `Sref` or `Bref` belongs to half the
/// wing or to other units.
fn left_out_item(
    d: &Bound<'_, PyDict>,
    sweep: &volar_io::sweep::SweepFile,
    model: &std::path::Path,
    run: &std::path::Path,
) -> PyResult<()> {
    if let Some((line, message)) = volar_geom::input::sweep_left_out(sweep, model, run) {
        let n = PyDict::new(d.py());
        n.set_item("line", line)?;
        n.set_item("message", message)?;
        d.set_item("left_out", n)?;
    }
    let odd = pyo3::types::PyList::empty(d.py());
    for (line, message) in volar_aero::sweep::base_case_notes(sweep, model, run) {
        let n = PyDict::new(d.py());
        n.set_item("line", line)?;
        n.set_item("message", message)?;
        odd.append(n)?;
    }
    if !odd.is_empty() {
        d.set_item("case_notes", odd)?;
    }
    let splits = volar_geom::split_wings::SplitWing::read(model);
    if !splits.is_empty() {
        let splits = volar_cli::wake_cores::splits_json(&splits);
        d.set_item("split_wings", json_loads(d.py(), &splits)?)?;
    }
    let doubts = volar_geom::reference_size::ReferenceDoubt::read_size(model);
    if !doubts.is_empty() {
        let doubts = volar_cli::wake_cores::doubts_json(&doubts);
        d.set_item("reference_doubts", json_loads(d.py(), &doubts)?)?;
    }
    Ok(())
}

/// A model file's checks before solving, as `volar check --json FILE.avl`
/// prints them: a dict with `file` (the path as given), `status` ("loaded",
/// or "error" with `error`, a dict with `line`, `column` and `message`), and
/// for a file that loads `latin1`, `warnings` (a dict with `line` and
/// `message` each, and with `likely`, the file that is likely meant, for an
/// airfoil or body file that is missing but there in another folder), the counts `surfaces` and `bodies` (images included) and
/// `summary` (AVL's own after LOAD). Only when they apply: `empty_surfaces`
/// (the names of the surfaces without vortex elements, whose loads are all
/// 0), `idle_controls` (the names of the controls on such surfaces alone,
/// which move nothing), `bare_sections` (the surfaces with cambered sections
/// that have others without an airfoil, where AVL takes a flat plate:
/// `surface` and `lines`), `turned_fins` (the surfaces in the plane of
/// symmetry that are cambered or set at an angle: `surface` and `sections`,
/// each with `line`, `camber` and `angle`), `lone_halves` (the surfaces on one
/// side only, where a `YDUPLICATE` may be missing: `surface`, `side` and `y`),
/// `reference_doubts` (`Sref` or `Bref` of half the wing or in other units, a
/// reference point far outside the model: `values` and `message`),
/// `misread_controls` (the controls that a run file
/// can't name, as AVL finds their names inside others' or splits their lines), `mass` (the
/// .mass file beside it), `run` (the .run file beside it: `file`, `cases`,
/// `warnings`, `left_out`, the cases that leave out the center of gravity or
/// the Mach number the model gives, where AVL takes 0, `not_for_modes`, only
/// when a case with a mass or an inertia lacks another value that `volar
/// modes` needs, or a case beside a .mass file with masses gives neither,
/// `far_centers`, only when a case's center of gravity lies far outside the airplane, `odd_inertias`, only when no solid body has a case's Ixx, Iyy
/// and Izz, `other_mass`, only when no run case has the .mass file's mass
/// and inertias, and `error` when AVL reads no case from it), `polars` (the side file `polars`, or the one of
/// the model's name beside it), `no_wake_lag` (the surfaces share one
/// COMPONENT), `wake_cores` (a list of the tails that lie inside the
/// vortex cores of a wing's wake, so that the downwash there depends on the
/// mesh: `upstream`, `downstream`, `height`, `radius`, `strip_width` and
/// `core`, the CORE numbers that keep them apart), `uneven_joints` (a list of the
/// surfaces that meet with strips more than three times apart in width:
/// `surfaces` and `widths`, the narrow ones first, and `strips`, the `Nspan`
/// that evens the other) and `split_wings` (a list
/// of the surfaces that meet at their ends but stand in different components,
/// so that AVL weakens what they do to each other: `surfaces`, `components`
/// and `component`, the number that joins them).
/// The functions that solve don't repeat these warnings and notes, but for
/// `split_wings` and those of `Sref` and `Bref` in `reference_doubts`, each a
/// UserWarning of `volar.load` and of those that load a path.
/// Never raises for a refused file; the dict says why.
#[pyfunction]
#[pyo3(signature = (path, *, polars=None))]
fn check<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    polars: Option<std::path::PathBuf>,
) -> PyResult<Bound<'py, PyAny>> {
    let (text, _) = volar_cli::check::file_json(&path, Default::default(), polars.as_deref());
    py.import("json")?.getattr("loads")?.call1((text,))
}

/// A mass file's summary, as `volar mass --json` prints it: a dict with
/// `file` (the path as given), `status` ("loaded"), `avl` (the model file
/// that gave the reference point: `avl`, or the one of the mass file's name
/// beside it; None without one), `mass`, `cg` and `inertia` (a dict with
/// `ixx`, `iyy`, `izz`, `ixy`, `ixz` and `iyz`, about the center of gravity)
/// in the file's named units, `reference_point`, `units` and `derived_units`
/// (a dict with `name`, `name_bytes` and `value` for each quantity), `latin1`
/// and `warnings` (a dict with `line` and `message` for each line AVL skips).
/// With `apparent=True` also `apparent`, the apparent mass and inertia of the
/// air around the model about the model file's origin: `mass`, `inertia` and
/// `surfaces`, each surface's share. Raises ValueError for a file that can't
/// be read.
#[pyfunction]
#[pyo3(signature = (path, *, avl=None, apparent=false))]
fn mass<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    avl: Option<std::path::PathBuf>,
    apparent: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let text = volar_cli::mass::file_json(&path, avl.as_deref(), apparent).map_err(|e| {
        PyValueError::new_err(
            e.replacen("--apparent needs", "apparent=True needs", 1)
                .replace("give --avl FILE", "give avl=FILE"),
        )
    })?;
    py.import("json")?.getattr("loads")?.call1((text,))
}

/// A sweep file's checks before solving, as `volar check --json FILE.toml`
/// prints them: a dict with `file` (the path as given), `status` ("ok" or
/// "error"), `points` (the point count; None when refused), `error`
/// (None, or a dict with `line`, from the message's "line N: " or None,
/// and `message`, the rest, and with `likely`, the file that is likely meant,
/// where a missing one is there in another folder), `errors` (`error`, and then every other
/// refused parameter and derived table, in the same form; empty when the
/// checks pass), `mach_warnings` (a dict with `point` and
/// `message` for each point whose Mach value lies outside 0 <= Mach < 1)
/// and `dropped_trims` (a dict with `path` and `message` for each swept
/// variable whose trim in the base run case the sweep drops), and for a
/// sweep that passes `uses`, a dict with what it reads: the `model`, `mass`
/// and `run` files (None for a companion that does not exist), the base run
/// `case`, its `load_factor` (None without), `polars` (None, or a dict with `file`, `karman_tsien`,
/// `wave_drag` and `extend_polars`) and `mode_system` (a dict with `approximate`, `rate_terms`,
/// `lag` and `lag_pairs`), and
/// `levels` (a dict with `category` and `class`) only when a sweep that
/// passes has `hq_category` and `hq_class`, and `no_wake_lag` (a dict with
/// `component`, `surfaces`, the `lag_pairs` to give and the `message`) only
/// when its `rate_terms` find no wake lag in the model, and `left_out` (a dict
/// with the run file's `line` and the `message`) only when the base run case
/// has no line for a value that the model gives and the sweep does not set,
/// and `idle_fast` (a sentence) only when the file has `fast = true` and
/// nothing to use it for: every point is trimmed or solved exactly, and there
/// are no sensitivities, and `extended_polars` (a dict with `above` and
/// `below`, the angles in degrees past which a section polar is made up or
/// None, and `left`, how many polars stay as they are) only when it has
/// `extend_polars = true`, and `no_flap_table` (a dict with `controls` and
/// `note`) only when a stall column is asked for and the sweep turns a flap
/// by a degree or more that the side file has no flap table for.
/// Never raises for a refused file; the dict says why.
#[pyfunction]
fn check_sweep(py: Python<'_>, path: std::path::PathBuf) -> PyResult<Bound<'_, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("file", path.display().to_string())?;
    let refused = |message: String| -> PyResult<Bound<'_, PyDict>> {
        let e = PyDict::new(py);
        match message
            .strip_prefix("line ")
            .and_then(|r| r.split_once(": "))
        {
            Some((n, rest)) if n.parse::<usize>().is_ok() => {
                e.set_item("line", n.parse::<usize>().unwrap_or(0))?;
                e.set_item("message", rest)?;
            }
            _ => {
                e.set_item("line", py.None())?;
                e.set_item("message", &message)?;
            }
        }
        if let Some(likely) = volar_io::text::likely_in(&message) {
            e.set_item("likely", likely)?;
        }
        Ok(e)
    };
    let checked = volar_aero::sweep::checked_sweep_file(&path)
        .map_err(|e| e.to_string())
        .and_then(|(s, model, mass, run)| {
            // T2780: whatever else the run refuses before its first point.
            volar_aero::sweep::sweep_file_refusal(&path).map_err(|e| e.to_string())?;
            Ok((s, model, mass, run))
        });
    match checked {
        Ok((s, model, mass, run)) => {
            let rows = s.points();
            d.set_item("status", "ok")?;
            d.set_item("points", rows.len())?;
            d.set_item("error", py.None())?;
            d.set_item("errors", pyo3::types::PyList::empty(py))?;
            let warned = pyo3::types::PyList::empty(py);
            if let Some(k) = s.parameters.iter().position(|p| p.path == "Mach") {
                for (i, p) in rows.iter().enumerate() {
                    if let Err(e) = volar_aero::mach::prandtl_glauert(p[k]) {
                        let w = PyDict::new(py);
                        w.set_item("point", i + 1)?;
                        w.set_item("message", e.to_string())?;
                        warned.append(w)?;
                    }
                }
            }
            d.set_item("mach_warnings", warned)?;
            // T2364: the base case's trims the sweep drops.
            let dropped = pyo3::types::PyList::empty(py);
            for (p, m) in volar_cli::sweep_trims::dropped_trims(&s, &model, &run) {
                let w = PyDict::new(py);
                w.set_item("path", p)?;
                w.set_item("message", m)?;
                dropped.append(w)?;
            }
            d.set_item("dropped_trims", dropped)?;
            // T3084: what the sweep uses.
            uses_item(py, &d, &path, &s, (&model, &mass, &run))?;
            levels_item(py, &d, &s)?;
            no_wake_lag_item(py, &d, &s, &model)?;
            left_out_item(&d, &s, &model, &run)?;
            idle_fast_item(&d, &s, &model, &run)?;
            stall_column_items(&d, &path)?;
        }
        Err(message) => {
            d.set_item("status", "error")?;
            d.set_item("points", py.None())?;
            // T3078: with every other refused table.
            let all = volar_cli::sweep_trims::every_refusal(&path, message);
            let errors = all.into_iter().map(refused).collect::<PyResult<Vec<_>>>()?;
            d.set_item("error", &errors[0])?;
            d.set_item("errors", errors)?;
            d.set_item("mach_warnings", pyo3::types::PyList::empty(py))?;
            d.set_item("dropped_trims", pyo3::types::PyList::empty(py))?;
        }
    }
    Ok(d)
}

/// Solve `f` without Python's lock, its reports of done points passed to
/// the callable `progress`. What the callable raises, or Ctrl-C between two
/// reports, stops the sweep there: the solver has no way to be told, so the
/// report unwinds through it to here (no panic message is printed).
fn with_progress<T: Send>(
    py: Python<'_>,
    progress: Option<Py<PyAny>>,
    f: impl FnOnce(&mut dyn FnMut(usize, usize)) -> T + Send,
) -> PyResult<T> {
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
    if let Some(p) = &progress
        && !p.bind(py).is_callable()
    {
        let message = "progress must be a callable of (done, total)";
        return Err(pyo3::exceptions::PyTypeError::new_err(message));
    }
    let mut report = move |done: usize, total: usize| {
        let answer = Python::attach(|py| {
            py.check_signals()?;
            match &progress {
                Some(p) => p.call1(py, (done, total)).map(drop),
                None => Ok(()),
            }
        });
        if let Err(e) = answer {
            resume_unwind(Box::new(e));
        }
    };
    // Nothing of the stopped sweep is used again.
    let run = || catch_unwind(AssertUnwindSafe(|| f(&mut report)));
    match py.detach(run) {
        Ok(v) => Ok(v),
        Err(why) => match why.downcast::<PyErr>() {
            Ok(e) => Err(*e),
            Err(panic) => resume_unwind(panic),
        },
    }
}

// T807.
/// A sweep file's CSV, what `volar sweep FILE` writes, byte for byte
/// (`volar_aero::sweep::run_sweep_file`). `fast` overrides the file's
/// `fast` key when given.
/// With `points` (a list of points, one value per parameter in the file's
/// order) only those points run, in order, as a zip sweep over them.
/// Without `points`, each point whose `Mach` value lies outside
/// 0 <= Mach < 1 gives a UserWarning `point N: ...` first, as `volar sweep`
/// prints it; that point's row fails. A sweep file with
/// `extend_polars = true` gives a UserWarning that says past which angles the
/// section polars are made up, and a model whose surfaces meet but have different
/// COMPONENT numbers one that names them, as `volar.load` gives it.
/// `progress`, a callable, is called with the points done so far and their
/// total whenever a set of points is solved, as `volar sweep --progress`
/// counts them; an exception it raises stops the sweep and comes out of
/// this call, as Ctrl-C does with or without it.
#[pyfunction]
#[pyo3(signature = (path, *, fast = None, points = None, progress = None))]
fn sweep_csv(
    py: Python<'_>,
    path: std::path::PathBuf,
    fast: Option<bool>,
    points: Option<Vec<Vec<f64>>>,
    progress: Option<Py<PyAny>>,
) -> PyResult<String> {
    // T1789: `points`.
    let axes = volar_aero::exec::AxisOptions::default();
    if let Some(p) = &points {
        let (sweep, ..) = volar_aero::sweep::checked_sweep_file(&path)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        let n = sweep.parameters.len();
        if p.is_empty() {
            return Err(PyValueError::new_err("points: give at least one point"));
        }
        if let Some(k) = p.iter().position(|q| q.len() != n) {
            return Err(PyValueError::new_err(format!(
                "points: point {} has {} values, the sweep file has {n} parameters",
                k + 1,
                p[k].len()
            )));
        }
    }
    // T2214: the refused Mach points warn before solving, as `volar sweep`
    // does (T2213); they still run and fail in the CSV.
    if points.is_none()
        && let Ok((sweep, ..)) = volar_aero::sweep::checked_sweep_file(&path)
    {
        warn_mach(py, &sweep, &sweep.points())?;
    }
    // T3679: what `extend_polars` makes up.
    if let Some(found) = volar_aero::sweep::extended_polars(&path) {
        warn(py, found.note())?;
    }
    // T3770: the flaps whose strips stall as if they weren't turned.
    if let Some(found) = volar_aero::sweep::bare_flaps(&path) {
        warn(py, found.note())?;
    }
    warn_all(py, sweep_polar_warnings(&path))?;
    // T3969: the model's surfaces that meet but stand in different components;
    // T4055: its doubtful `Sref` and `Bref`.
    if let Ok((_, model, ..)) = volar_aero::sweep::checked_sweep_file(&path) {
        let splits = volar_geom::split_wings::SplitWing::read(&model);
        let sizes = volar_geom::reference_size::ReferenceDoubt::read_size(&model);
        warn_all(py, model_notes(&model, &splits, &sizes))?;
    }
    let points = points.as_deref();
    let (text, gaps) = with_progress(py, progress, |report| {
        volar_aero::sweep::run_sweep_file_noted(&path, axes, fast, points, report)
    })?
    .map_err(|e| PyValueError::new_err(e.to_string()))?;
    // T4022: the rows without a stall state.
    if let Some(gaps) = gaps {
        warn(py, gaps.note())?;
    }
    Ok(text)
}

// T1789.
/// The text of a CSV the sweep file at `path` wrote (`csv`, a path) with
/// its failed rows solved again, every other line as in the file: what
/// `volar sweep FILE --rerun-failed CSV` writes. Raises OSError when the
/// CSV can't be read and ValueError with `volar sweep`'s message when it
/// is not this sweep's CSV or the sweep is refused. `progress` is that of
/// `sweep_csv`, over the failed points.
#[pyfunction]
#[pyo3(signature = (path, csv, *, fast = None, progress = None))]
fn rerun_failed(
    py: Python<'_>,
    path: std::path::PathBuf,
    csv: std::path::PathBuf,
    fast: Option<bool>,
    progress: Option<Py<PyAny>>,
) -> PyResult<String> {
    let bytes = std::fs::read(&csv).map_err(|e| {
        pyo3::exceptions::PyOSError::new_err(format!("can't read {}: {e}", csv.display()))
    })?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let axes = volar_aero::exec::AxisOptions::default();
    with_progress(py, progress, |report| {
        volar_aero::sweep::rerun_failed_csv(&path, &text, axes, fast, report)
    })?
    .map_err(|e| match e {
        volar_aero::sweep::RerunError::Sweep(e) => PyValueError::new_err(e.to_string()),
        other => PyValueError::new_err(format!("{}: {other}", csv.display())),
    })
}

/// `d[name]` of an answer of `volar.modes` or of a part of it.
fn answer_key<'py>(d: &Bound<'py, PyDict>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    d.get_item(name)?
        .ok_or_else(|| PyValueError::new_err(format!("no {name:?} in an answer")))
}

/// The `re` and `im` of `d`, a mode or an eigenvalue of `volar.modes`.
fn root(d: &Bound<'_, PyDict>) -> PyResult<volar_dyn::eigen::Eigenvalue> {
    Ok(volar_dyn::eigen::Eigenvalue {
        re: answer_key(d, "re")?.extract()?,
        im: answer_key(d, "im")?.extract()?,
    })
}

// T3266.
/// Writes the eigenvalues of answers of `volar.modes` (one, or a list such as
/// a loop over CG places gives) as AVL's eigenvalue file at `path`, which
/// AVL's MODE menu lays over its root plot (its `D`): the file of `volar modes
/// --eig` for the same cases when `title` is the airplane's. The answers keep
/// their own run case numbers when these all differ, and are run cases 1, 2,
/// 3, ... in the order given otherwise. The header says when an answer was
/// trimmed with swept section polars. A file there already is kept
/// (FileExistsError) unless `force=True`, and a run case past AVL's 25 brings
/// a UserWarning. Raises ValueError for what is no such answer and OSError
/// when the file can't be written.
#[pyfunction]
#[pyo3(signature = (answers, path, *, title = "", force = false))]
fn write_eig(
    py: Python<'_>,
    answers: &Bound<'_, PyAny>,
    path: std::path::PathBuf,
    title: &str,
    force: bool,
) -> PyResult<()> {
    let refuse = |text: &str| Err(PyValueError::new_err(text.to_string()));
    let answers: Vec<Bound<'_, PyDict>> = match answers.cast::<PyDict>() {
        Ok(one) => vec![one.clone()],
        Err(_) => answers.extract()?,
    };
    if answers.is_empty() {
        return refuse("no answers");
    }
    if title.contains(['\n', '\r']) {
        return refuse("the title is more than one line");
    }
    let mut runs = Vec::with_capacity(answers.len());
    let mut swept = false;
    for a in &answers {
        let values: Vec<Bound<'_, PyDict>> = answer_key(a, "eigenvalues")?.extract()?;
        let values = values.iter().map(root).collect::<PyResult<Vec<_>>>()?;
        if values
            .iter()
            .any(|v| !v.re.is_finite() || !v.im.is_finite())
        {
            return refuse("an eigenvalue is not finite");
        }
        runs.push((answer_key(a, "case")?.extract::<usize>()?, values));
        swept |= a
            .get_item("swept")?
            .is_some_and(|s| s.is_truthy().is_ok_and(|s| s));
    }
    let own: std::collections::BTreeSet<usize> = runs.iter().map(|(k, _)| *k).collect();
    if own.len() < runs.len() {
        for (k, run) in runs.iter_mut().enumerate() {
            run.0 = k + 1;
        }
    }
    let mut text = volar_dyn::eigen::eig_file(title, &runs);
    if swept {
        let says = "\n# Section polars (simple sweep theory)\n";
        text = text.replacen("\n# \n", says, 1);
    }
    write_file(&path, text.as_bytes(), force)?;
    let (most, last) = (volar_dyn::eigen::NRMAX, runs.iter().map(|r| r.0).max());
    if let Some(last) = last.filter(|&k| k > most) {
        let name = path.display();
        warn(
            py,
            format!(
                "{name}: run cases up to {last}, and AVL reads the first {most} of an eigenvalue \
                 file"
            ),
        )?;
    }
    Ok(())
}

// T3145.
/// Follows the modes of a list of answers of `volar.modes` (a range of
/// speeds or CG places, each step a dict with `modes`), so that a root-locus
/// plot joins the right points: `track_modes(answers)[s][k]` is the place in
/// `answers[s]["modes"]` of the mode on track `k`; track `k` starts at the
/// first answer's mode `k`. Modes go together by their eigenvectors, and a
/// complex pair stays together: where it splits into two real modes, the
/// larger one is on the track that had the positive `im`, and two real
/// modes meet the same way round. Raises ValueError when an answer has
/// another number of modes than the first one.
#[pyfunction]
fn track_modes(answers: Vec<Bound<'_, PyDict>>) -> PyResult<Vec<Vec<usize>>> {
    use volar_dyn::eigen::{Complex, Mode};
    use volar_dyn::sysmat::NSYS;
    let number = |d: &Bound<'_, PyDict>, name: &str| answer_key(d, name)?.extract::<f64>();
    let mode = |m: Bound<'_, PyDict>| -> PyResult<Mode> {
        let parts: Vec<Bound<'_, PyDict>> = answer_key(&m, "vector")?.extract()?;
        if parts.len() != NSYS {
            let text = format!("a vector has {} components, not {NSYS}", parts.len());
            return Err(PyValueError::new_err(text));
        }
        let mut vector = [Complex { re: 0.0, im: 0.0 }; NSYS];
        for (v, p) in vector.iter_mut().zip(&parts) {
            *v = Complex {
                re: number(p, "re")?,
                im: number(p, "im")?,
            };
        }
        let value = root(&m)?;
        Ok(Mode { value, vector })
    };
    let states = answers
        .iter()
        .map(|a| {
            let modes: Vec<Bound<'_, PyDict>> = answer_key(a, "modes")?.extract()?;
            modes.into_iter().map(mode).collect::<PyResult<Vec<_>>>()
        })
        .collect::<PyResult<Vec<_>>>()?;
    volar_dyn::eigen::track_modes(&states).map_err(|e| {
        PyValueError::new_err(format!(
            "answers[{}] has {} modes, the first answer {}",
            e.index, e.found, e.expected
        ))
    })
}

// T2809.
/// Writes the model of each geometry of a sweep file's points into the folder
/// `folder`, as `volar sweep --models` does, so that AVL opens them:
/// `model-1.avl`, ... with copies of the sweep's mass and run files under the
/// same names, the airfoil and body files they name, and `models.csv`, which
/// lists the points. Solves nothing. Returns a dict with `columns` (the
/// parameters and derived values), `points` (a float64 numpy array, one row
/// per point) and `models` (each point's model, a file name in `folder`).
/// Raises ValueError with `volar sweep`'s message for a sweep it refuses,
/// NotADirectoryError without the folder, FileExistsError for a file that is
/// there with other contents (`force=True` replaces it; before that nothing is
/// written), and OSError when a file can't be written.
#[pyfunction]
#[pyo3(signature = (path, folder, *, force = false))]
fn sweep_models<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    folder: std::path::PathBuf,
    force: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::PyArrayMethods;
    use pyo3::exceptions::{PyFileExistsError, PyNotADirectoryError, PyOSError};
    use volar_cli::sweep_models::WriteError;
    let w = volar_cli::sweep_models::write(&path, &folder, force).map_err(|e| match &e {
        WriteError::Sweep(m) => PyValueError::new_err(m.clone()),
        WriteError::NoFolder(_) => PyNotADirectoryError::new_err(e.to_string()),
        WriteError::Exists(p) => PyFileExistsError::new_err(format!(
            "{} exists; give force=True to replace it",
            p.display()
        )),
        WriteError::System(..) => PyOSError::new_err(e.to_string()),
    })?;
    let d = PyDict::new(py);
    let shape = [w.points.len(), w.columns.len()];
    d.set_item("columns", w.columns)?;
    let flat: Vec<f64> = w.points.into_iter().flatten().collect();
    let array = numpy::PyArray1::from_vec(py, flat)
        .reshape(shape)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    d.set_item("points", array)?;
    d.set_item("models", w.files)?;
    Ok(d)
}

// T1802.
/// The failed points of the CSV the sweep file at `path` wrote (`csv`, a
/// path; the sweep file's `csv` key when not given) as `[[parameter]]`
/// TOML tables to paste into a sweep file, as the VS Code sweep editor's
/// "Copy as parameters" copies them; "" when no point failed. Raises
/// OSError when the CSV can't be read and ValueError when it is not this
/// sweep's CSV, the file names no CSV, or the sweep file is refused.
#[pyfunction]
#[pyo3(signature = (path, csv = None))]
fn failed_parameters(
    path: std::path::PathBuf,
    csv: Option<std::path::PathBuf>,
) -> PyResult<String> {
    let csv = match csv {
        Some(c) => c,
        None => {
            let text = std::fs::read_to_string(&path).map_err(|e| {
                pyo3::exceptions::PyOSError::new_err(format!("can't read {}: {e}", path.display()))
            })?;
            let sweep = volar_io::sweep::parse_sweep(&text)
                .map_err(|e| PyValueError::new_err(format!("{}: {e}", path.display())))?;
            let name = sweep.csv.ok_or_else(|| {
                PyValueError::new_err(format!("{}: the sweep file has no csv key", path.display()))
            })?;
            path.parent().unwrap_or(std::path::Path::new("")).join(name)
        }
    };
    let bytes = std::fs::read(&csv).map_err(|e| {
        pyo3::exceptions::PyOSError::new_err(format!("can't read {}: {e}", csv.display()))
    })?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    volar_aero::sweep::failed_parameters(&path, &text).map_err(|e| match e {
        volar_aero::sweep::RerunError::Sweep(e) => PyValueError::new_err(e.to_string()),
        other => PyValueError::new_err(format!("{}: {other}", csv.display())),
    })
}

/// A sweep's or grid's table as a dict of columns: each parameter and
/// output under its CSV name as a float64 array (NaN in the outputs of a
/// failed row), then `error`, a list.
fn table_columns<'py>(
    py: Python<'py>,
    table: &volar_aero::sweep::SweepFileTable,
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::PyArray1;
    let d = PyDict::new(py);
    for (k, name) in table.parameters.iter().enumerate() {
        let col: Vec<f64> = table.rows.iter().map(|r| r.values[k]).collect();
        d.set_item(name, PyArray1::from_vec(py, col))?;
    }
    for (k, name) in table.outputs.iter().enumerate() {
        let col: Vec<f64> = table
            .rows
            .iter()
            .map(|r| r.result.as_ref().map_or(f64::NAN, |v| v[k]))
            .collect();
        d.set_item(name, PyArray1::from_vec(py, col))?;
    }
    let errors: Vec<Option<String>> = table
        .rows
        .iter()
        .map(|r| r.result.as_ref().err().cloned())
        .collect();
    d.set_item("error", errors)?;
    Ok(d)
}

// T807; T1778 added `summary`.
/// A sweep file's results as columns, ready for
/// `pandas.DataFrame(...)`: each parameter and output column of
/// `sweep_csv`'s table under its CSV name as a float64 numpy array (NaN
/// in the outputs of a failed point), then `error`, a list holding each
/// failed point's message and None for a solved one. The numbers equal
/// the CSV's bit for bit. With `summary=True` it returns the pair
/// `(columns, summary)`, `summary` being `sweep_summary`'s dict of the
/// same points (the columns dict stays ready for pandas; with pandas
/// installed a level column (such as `sp_level`) is then an ordered
/// `pandas.Categorical` of the levels 1 to 4; without pandas it stays a
/// float64 array).
/// `progress` is that of `sweep_csv`.
#[pyfunction]
#[pyo3(signature = (path, *, fast = None, summary = false, progress = None))]
fn sweep<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    fast: Option<bool>,
    summary: bool,
    progress: Option<Py<PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let text = sweep_csv(py, path, fast, None, progress)?;
    let table = volar_aero::sweep::read_sweep_file_csv(&text)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    let d = table_columns(py, &table)?;
    if !summary {
        return Ok(d.into_any());
    }
    let s = volar_aero::sweep::sweep_summary(&text)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    // T1920: with pandas, a level column becomes an ordered categorical
    // of the levels 1 to 4 (NaN: no level), so value_counts gives the
    // summary's level_counts.
    for level in volar_aero::sweep::LEVEL_COLUMNS {
        if let (Some(col), Ok(pd)) = (d.get_item(level)?, py.import("pandas")) {
            let kw = PyDict::new(py);
            kw.set_item("categories", vec![1.0_f64, 2.0, 3.0, 4.0])?;
            kw.set_item("ordered", true)?;
            let levels = pd.getattr("Categorical")?.call((col,), Some(&kw))?;
            d.set_item(level, levels)?;
        }
    }
    let pair = pyo3::types::PyTuple::new(py, [d.into_any(), summary_dict(py, s)?.into_any()])?;
    Ok(pair.into_any())
}

// T1768; T1891 added geometries and design_sets; T1934 the derived check;
// T2362 dropped_trims.
/// A sweep file's points and files, as `volar sweep --dry-run`
/// gives them, without solving: a dict with `parameters` (the paths),
/// `points` (a float64 numpy array, one row per point, one column per
/// parameter), `model`, `mass` and `run` (the paths `volar sweep` reads;
/// None for a companion file that does not exist), and `geometries` and
/// `design_sets` (how many geometries and design-variable settings the
/// points make) and `mach_warnings`
/// (a dict with `point` and `message` for each point whose Mach value
/// lies outside 0 <= Mach < 1, as the dry run's JSON lists them) and
/// `dropped_trims` (a dict with `path` and `message` for each swept path
/// whose trim in the base run case the sweep drops), `uses` (what
/// `volar.check_sweep` gives under that key), and `levels` (a dict
/// with `category` and `class`) only when `[output]` has `hq_category`
/// and `hq_class`, and `derived` (a dict with `paths` and `points`, a
/// float64 array with one row per point and one column per path) only when
/// the sweep has `[[derived]]` tables, and `no_wake_lag`, `left_out`,
/// `idle_fast`, `extended_polars` and `no_flap_table` as `volar.check_sweep`
/// gives them.
/// Raises ValueError with
/// `volar sweep`'s message for a sweep it would refuse before solving
/// (a path, column or run case the model does not have, and also a `[[derived]]` expression that divides by zero at a point,
/// `line N: ...`). Each point whose `Mach` value lies outside
/// 0 <= Mach < 1 gives a UserWarning `point N: ...` with the message the
/// dry run prints.
#[pyfunction]
fn sweep_points<'py>(py: Python<'py>, path: std::path::PathBuf) -> PyResult<Bound<'py, PyDict>> {
    use numpy::PyArrayMethods;
    let (sweep, model, mass, run) = volar_aero::sweep::checked_sweep_file(&path)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    let rows = sweep.points();
    // T1934, T2781: whatever the run refuses before its first point, as
    // `--dry-run` refuses it.
    volar_aero::sweep::sweep_file_refusal(&path)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    // T2211: each point whose Mach value the solve refuses is a warning,
    // as `volar sweep --dry-run` prints it (T2206).
    warn_mach(py, &sweep, &rows)?;
    let d = PyDict::new(py);
    let names: Vec<&str> = sweep.parameters.iter().map(|p| p.path.as_str()).collect();
    d.set_item("parameters", names)?;
    let width = sweep.parameters.len();
    let flat: Vec<f64> = rows.iter().flatten().copied().collect();
    let array = numpy::PyArray1::from_vec(py, flat)
        .reshape([rows.len(), width])
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    d.set_item("points", array)?;
    // T2593: the derived values, as the dry run's JSON has them.
    if !sweep.derived.is_empty() {
        let l = PyDict::new(py);
        let paths: Vec<&str> = sweep.derived.iter().map(|d| d.path.as_str()).collect();
        l.set_item("paths", paths)?;
        let flat: Vec<f64> = rows
            .iter()
            .flat_map(|p| volar_aero::sweep::input_values(&sweep, p).split_off(width))
            .collect();
        let array = numpy::PyArray1::from_vec(py, flat)
            .reshape([rows.len(), sweep.derived.len()])
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        l.set_item("points", array)?;
        d.set_item("derived", l)?;
    }
    let shown = |p: &std::path::Path| std::fs::read(p).is_ok().then(|| p.to_path_buf());
    d.set_item("model", &model)?;
    d.set_item("mass", shown(&mass))?;
    d.set_item("run", shown(&run))?;
    // T1891: the geometries and design sets, as `--dry-run --json` gives them.
    let groups = volar_aero::sweep::dry_run_groups(&sweep, &model);
    d.set_item("geometries", groups.as_ref().map(|g| g.geometries))?;
    d.set_item("design_sets", groups.as_ref().map(|g| g.design_sets))?;
    // The refused Mach points, as the dry run's JSON lists them.
    let warned = pyo3::types::PyList::empty(py);
    if let Some(k) = sweep.parameters.iter().position(|p| p.path == "Mach") {
        for (i, p) in rows.iter().enumerate() {
            if let Err(e) = volar_aero::mach::prandtl_glauert(p[k]) {
                let w = PyDict::new(py);
                w.set_item("point", i + 1)?;
                w.set_item("message", e.to_string())?;
                warned.append(w)?;
            }
        }
    }
    d.set_item("mach_warnings", warned)?;
    // T2362: the base case's trims the sweep drops, as the dry run's JSON
    // lists them (T2354).
    let dropped = pyo3::types::PyList::empty(py);
    for (p, m) in volar_cli::sweep_trims::dropped_trims(&sweep, &model, &run) {
        let w = PyDict::new(py);
        w.set_item("path", p)?;
        w.set_item("message", m)?;
        dropped.append(w)?;
    }
    d.set_item("dropped_trims", dropped)?;
    // T3089: what the sweep uses, as `check_sweep` gives it.
    uses_item(py, &d, &path, &sweep, (&model, &mass, &run))?;
    // T2435: the level columns' category and class, when given, as the
    // dry run's JSON has them (T1921).
    levels_item(py, &d, &sweep)?;
    no_wake_lag_item(py, &d, &sweep, &model)?;
    left_out_item(&d, &sweep, &model, &run)?;
    idle_fast_item(&d, &sweep, &model, &run)?;
    stall_column_items(&d, &path)?;
    Ok(d)
}

// T1776; T1777 added `text=`.
/// The summary of a CSV `volar sweep` wrote, as `volar sweep
/// --summary CSV --json` prints it: a dict with `solved`, `failed`,
/// `failed_rows` (rows from 1) and `columns`, a list of dicts with `name`,
/// `least` and `greatest`, each a `(value, row)` tuple or None for a
/// column without values; a column with `missing` counts its solved rows
/// without a value, and a level column (such as `sp_level`) has `level_counts`, its rows
/// at levels 1 to 4 (MIL-F-8785C: 1 satisfactory, 2 acceptable, 3
/// controllable, 4 worse than Level 3), its `least` and `greatest` being
/// those level numbers. Raises OSError when the file can't be read and
/// ValueError with `volar sweep`'s message for a file that is not a sweep
/// CSV. `text=` summarises the CSV text itself (what `sweep_csv`
/// returns) instead of a file; give one of the two (TypeError otherwise).
/// In place of the path it takes the columns `volar.sweep` or `volar.grid`
/// returned. `where` is a condition such as `"Mach = 0.3"` (`--where`: a
/// column or `row`, one of `<`, `<=`, `=`, `>=`, `>`, and a number) or a list
/// of them: only the rows that fit all of them count, by their numbers in the
/// file (ValueError when none does).
#[pyfunction]
#[pyo3(signature = (path=None, *, text=None, r#where=None))]
fn sweep_summary<'py>(
    py: Python<'py>,
    path: Option<TableSource<'py>>,
    text: Option<String>,
    r#where: Option<Bound<'_, PyAny>>,
) -> PyResult<Bound<'py, PyDict>> {
    let (table, _) = csv_table(path, text, r#where)?;
    summary_dict(py, volar_aero::sweep::table_summary(&table))
}

/// The rows of a CSV `volar sweep` wrote with the least value of the
/// output `column` (with `greatest=True` the greatest), as `volar sweep
/// --summary CSV --best COLUMN --json` prints them: a dict with `column`,
/// `greatest`, `per` and `rows`, each a dict with `row` (from 1),
/// `parameters` and `outputs` (values by column name, None for NaN). `per`
/// names a parameter: one row for each of its values. Failed rows and NaN
/// take no part; the first of equal rows is taken. With `between=True`
/// (`--between`) each row also has `between`, the least or greatest point of
/// the parabola through it and the two rows beside it: a dict with
/// `parameter`, the one that varies, `at`, its value there, `value`, the
/// output's, and `beside`, those two rows, or None where there is no
/// parabola, `at` and `value` are the row's own and `why` says the reason.
/// `text=` reads the CSV
/// text itself instead of a file, and in place of the path it takes the
/// columns `volar.sweep` or `volar.grid` returned. Raises OSError when the
/// file can't be read, and ValueError with `volar sweep`'s message for a file that is
/// not a sweep CSV, a name that is no column of it, or `between` with more
/// than one varying parameter. `where` as in `sweep_summary`: only the rows
/// that fit are compared.
#[pyfunction]
#[pyo3(signature = (path=None, column=None, *, text=None, greatest=false, per=None, between=false, r#where=None))]
#[allow(clippy::too_many_arguments)]
fn sweep_best<'py>(
    py: Python<'py>,
    path: Option<TableSource<'py>>,
    column: Option<&str>,
    text: Option<String>,
    greatest: bool,
    per: Option<&str>,
    between: bool,
    r#where: Option<Bound<'_, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let (table, name) = csv_table(path, text, r#where)?;
    let Some(column) = column else {
        return Err(pyo3::exceptions::PyTypeError::new_err(
            "give the output column to compare",
        ));
    };
    let refused = |e: String| PyValueError::new_err(format!("{name}{e}"));
    let found = volar_aero::sweep::best_rows(&table, column, greatest, per).map_err(refused)?;
    let mut json = volar_cli::sweep_best::best_json(&table, column, greatest, &found);
    if between {
        let top = volar_aero::sweep::best_between(&table, column, &found).map_err(refused)?;
        volar_cli::sweep_best::add_vertex_json(&mut json, &table, (column, greatest), &top);
    }
    py.import("json")?
        .getattr("loads")?
        .call1((json.to_string(),))
}

/// The first row of a CSV `volar sweep` wrote where the output `column`
/// reaches `value` (equals it, or lies on the other side of it than the
/// first solved row), as `volar sweep --summary CSV --first COLUMN=VALUE
/// --json` prints it: a dict with `column`, `value`, `per`, `rows` (as
/// `sweep_best` gives them) and `unreached`. `per` names a parameter: one
/// row for each of its values, and in `unreached` a dict for each value
/// whose rows never reach it, with `at` (that value) and the output's
/// `least` and `greatest` there (None without a solved row). Failed rows
/// and NaN take no part. With `between=True` (`--between`) each row also
/// has `between`: a dict with `parameter`, the one that varies, `at`, its
/// value where a straight line from the row before meets `value` (for
/// `stall_margin` through the last two rows before the stall; None when
/// the output is infinite in one of the two), and `before`, that row (None
/// when the row found has the value itself). `text=` reads the CSV text itself instead of a
/// file, and in place of the path it takes the columns `volar.sweep` or
/// `volar.grid` returned. Raises OSError when the file can't be read, and ValueError with
/// `volar sweep`'s message when no row at all reaches the value, for a file
/// that is not a sweep CSV, a name that is no column of it, or `between`
/// with more than one varying parameter. `where` as in `sweep_summary`: only
/// the rows that fit are looked at.
#[pyfunction]
#[pyo3(signature = (path=None, column=None, value=None, *, text=None, per=None, between=false, r#where=None))]
#[allow(clippy::too_many_arguments)]
fn sweep_first<'py>(
    py: Python<'py>,
    path: Option<TableSource<'py>>,
    column: Option<&str>,
    value: Option<f64>,
    text: Option<String>,
    per: Option<&str>,
    between: bool,
    r#where: Option<Bound<'_, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let (table, name) = csv_table(path, text, r#where)?;
    let (Some(column), Some(value)) = (column, value) else {
        return Err(pyo3::exceptions::PyTypeError::new_err(
            "give the output column and the value to reach",
        ));
    };
    if !value.is_finite() {
        return Err(PyValueError::new_err(format!(
            "`{value}` is not a finite number"
        )));
    }
    let refused = |e: String| PyValueError::new_err(format!("{name}{e}"));
    let found = volar_cli::sweep_best::first_found(&table, column, value, per).map_err(refused)?;
    let mut json = volar_cli::sweep_best::first_json(&table, column, value, &found);
    if between {
        let line =
            volar_aero::sweep::between_rows(&table, column, value, &found).map_err(refused)?;
        volar_cli::sweep_best::add_between_json(&mut json, &table, &line);
    }
    py.import("json")?
        .getattr("loads")?
        .call1((json.to_string(),))
}

/// The columns of a CSV that `volar sweep`, `volar grid` or
/// `volar.write_csv` wrote, as `volar.sweep` and `volar.grid` return them: a
/// dict of numpy arrays of float64, NaN for a failed row's outputs, and
/// `error`, a list with each failed row's message and None for the others.
/// `text=` reads the CSV text itself instead of a file. Raises OSError when
/// the file can't be read and ValueError when it is not a sweep's CSV.
#[pyfunction]
#[pyo3(signature = (path=None, *, text=None))]
fn read_csv<'py>(
    py: Python<'py>,
    path: Option<std::path::PathBuf>,
    text: Option<String>,
) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
    let (table, _) = csv_table(path.map(TableSource::Path), text, None)?;
    table_columns(py, &table)
}

/// Writes the columns that `volar.sweep` or `volar.grid` returned, as their
/// dict or a pandas DataFrame of it, into a CSV file at `path`: the text
/// `volar sweep` and `volar grid` write, every digit kept, so that
/// `volar sweep --summary`, `volar.sweep_best` and a spreadsheet read it. A
/// file there already is kept (FileExistsError) unless `force=True`. Raises
/// OSError when the file can't be written and ValueError when `columns` is no
/// sweep's table.
#[pyfunction]
#[pyo3(signature = (columns, path, *, force = false))]
fn write_csv(columns: &Bound<'_, PyAny>, path: std::path::PathBuf, force: bool) -> PyResult<()> {
    write_file(&path, columns_text(columns)?.as_bytes(), force)
}

/// That a file is there already, which a writer keeps without `force=True`.
fn exists_err(path: &std::path::Path) -> PyErr {
    let name = path.display();
    pyo3::exceptions::PyFileExistsError::new_err(format!(
        "{name} exists; give force=True to replace it"
    ))
}

/// Writes `bytes` as the file `path`, a new one unless with `force`.
fn write_file(path: &std::path::Path, bytes: &[u8], force: bool) -> PyResult<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if force {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    options
        .open(path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, bytes))
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                exists_err(path)
            } else {
                let name = path.display();
                pyo3::exceptions::PyOSError::new_err(format!("can't write {name}: {e}"))
            }
        })
}

/// Where a sweep's table comes from: its CSV's path, or the columns that
/// `volar.sweep` and `volar.grid` return, as their dict or a pandas
/// DataFrame of it.
#[derive(FromPyObject)]
enum TableSource<'py> {
    #[pyo3(transparent)]
    Path(std::path::PathBuf),
    #[pyo3(transparent)]
    Columns(Bound<'py, PyAny>),
}

/// The CSV text of a dict of columns, `error` last: what `volar.sweep` and
/// `volar.grid` read their dict from.
fn columns_text(columns: &Bound<'_, PyAny>) -> PyResult<String> {
    let refuse = |e: String| PyValueError::new_err(e);
    let (mut names, mut values) = (Vec::new(), Vec::<Vec<f64>>::new());
    let mut errors: Option<Vec<Option<String>>> = None;
    let items = columns.call_method0("items").map_err(|_| {
        pyo3::exceptions::PyTypeError::new_err("give a CSV path or the columns of a sweep")
    })?;
    for item in items.try_iter()? {
        let (name, column): (String, Bound<'_, PyAny>) = item?.extract()?;
        if name == "error" {
            // pandas writes a missing message as NaN.
            let message = |m: PyResult<Bound<'_, PyAny>>| {
                let m = m?;
                let none = m.is_none() || m.extract::<f64>().is_ok_and(f64::is_nan);
                if none { Ok(None) } else { m.extract() }
            };
            errors = Some(column.try_iter()?.map(message).collect::<PyResult<_>>()?);
            continue;
        }
        if name.contains([',', '\n', '\r']) {
            return Err(refuse(format!("`{name}` is no column of a sweep")));
        }
        let column = column
            .extract()
            .map_err(|_| refuse(format!("the column `{name}` is not a list of numbers")))?;
        names.push(name);
        values.push(column);
    }
    let rows = values.first().map_or(0, Vec::len);
    let errors = errors.unwrap_or_else(|| vec![None; rows]);
    let lengths = values.iter().map(Vec::len).chain([errors.len()]);
    if let Some((k, n)) = lengths.enumerate().find(|&(_, n)| n != rows) {
        let (first, name) = (&names[0], names.get(k).map_or("error", |n| n));
        return Err(refuse(format!(
            "the column `{name}` has {n} rows and `{first}` has {rows}"
        )));
    }
    let head = names.join(",");
    let table = volar_aero::sweep::read_sweep_file_csv(&format!("{head},error\n"))
        .map_err(|e| refuse(e.message))?;
    let inputs = table.parameters.len();
    // `volar grid` writes a whole number as 2.0 but for its count, `volar
    // sweep` as 2.
    let grid = head.starts_with("alpha,beta,wx,wy,wz,");
    let cell = |k: usize, x: f64| match grid && names[k] != volar_aero::sweep::PAST_MCR {
        true => format!("{x:?}"),
        false => volar_io::text::csv_number(x),
    };
    let mut text = format!("{head},error\n");
    for (row, error) in errors.iter().enumerate() {
        for (k, column) in values.iter().enumerate() {
            // A failed row's outputs are empty in the CSV, NaN in the dict.
            if error.is_none() || k < inputs {
                text += &cell(k, column[row]);
            }
            text.push(',');
        }
        text += &error
            .as_deref()
            .unwrap_or_default()
            .replace(['\n', '\r'], " ");
        text.push('\n');
    }
    Ok(text)
}

/// A sweep's CSV text, from its file, its columns or the text itself, and
/// what goes in front of a message about it (`PATH: `, or nothing).
fn table_text(source: Option<TableSource<'_>>, text: Option<String>) -> PyResult<(String, String)> {
    use pyo3::exceptions::{PyOSError, PyTypeError};
    match (source, text) {
        (Some(_), Some(_)) => Err(PyTypeError::new_err("give a CSV path or text=, not both")),
        (None, None) => Err(PyTypeError::new_err("give a CSV path or text=")),
        (None, Some(t)) => Ok((t, String::new())),
        (Some(TableSource::Columns(c)), None) => Ok((columns_text(&c)?, String::new())),
        (Some(TableSource::Path(path)), None) => {
            let bytes = std::fs::read(&path)
                .map_err(|e| PyOSError::new_err(format!("can't read {}: {e}", path.display())))?;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            Ok((text, format!("{}: ", path.display())))
        }
    }
}

/// The conditions of `where=` (T3824): one text such as `Mach = 0.3`, or
/// several. Taken as it comes, since pyo3 would call the argument `r#where`
/// in its message.
fn conditions(
    given: Option<Bound<'_, PyAny>>,
) -> PyResult<Vec<volar_aero::sweep_where::Condition>> {
    let Some(given) = given else {
        return Ok(Vec::new());
    };
    let texts = match given.extract::<String>() {
        Ok(one) => vec![one],
        Err(_) => given.extract::<Vec<String>>().map_err(|_| {
            pyo3::exceptions::PyTypeError::new_err(
                "where must be a condition such as \"Mach = 0.3\", or a list of them",
            )
        })?,
    };
    let read = |c: &String| {
        c.parse()
            .map_err(|e| PyValueError::new_err(format!("where {c:?}: {e}")))
    };
    texts.iter().map(read).collect()
}

/// [`table_text`]'s table with the rows that fit `kept`, and what goes in
/// front of a message about it.
fn csv_table(
    source: Option<TableSource<'_>>,
    text: Option<String>,
    kept: Option<Bound<'_, PyAny>>,
) -> PyResult<(volar_aero::sweep::SweepFileTable, String)> {
    let conditions = conditions(kept)?;
    let (text, name) = table_text(source, text)?;
    let refused = |e: String| PyValueError::new_err(format!("{name}{e}"));
    let table =
        volar_aero::sweep::read_sweep_file_csv(&text).map_err(|e| refused(e.to_string()))?;
    let table = volar_aero::sweep_where::rows_where(&table, &conditions).map_err(refused)?;
    Ok((table, name))
}

/// The `sweep_summary` dict of a summary (T1776).
fn summary_dict(py: Python<'_>, s: volar_aero::sweep::SweepSummary) -> PyResult<Bound<'_, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("solved", s.solved)?;
    d.set_item("failed", s.failed)?;
    d.set_item("failed_rows", s.failed_rows)?;
    let columns = s
        .columns
        .into_iter()
        .map(|c| {
            let col = PyDict::new(py);
            col.set_item("name", c.name)?;
            col.set_item("least", c.least)?;
            col.set_item("greatest", c.greatest)?;
            // T1898: as the CLI's JSON, only when some solved row is NaN.
            if c.missing > 0 {
                col.set_item("missing", c.missing)?;
            }
            // T1915: a level column's rows at each level.
            if let Some(n) = c.level_counts {
                col.set_item("level_counts", n.to_vec())?;
            }
            Ok(col)
        })
        .collect::<PyResult<Vec<_>>>()?;
    d.set_item("columns", columns)?;
    Ok(d)
}

/// A run case [`solved_case`] solved: its setup, the case's constraints
/// and its state. `solved.steps` is empty for a case that needs no trim.
struct SolvedRun {
    setup: Prepared,
    run: RunConstraints,
    solved: Trimmed,
    side: Option<SideRun>,
    /// What it was trimmed and set to besides the run file's own.
    targets: TrimTargets,
}

impl SolvedRun {
    /// `volar derivs --trefftz-slopes`' object (T3777) of run case `case` of `m`.
    fn trefftz_slopes(
        &self,
        path: &std::path::Path,
        m: &Loaded,
        case: usize,
    ) -> PyResult<serde_json::Value> {
        use volar_cli::trefftz_slopes::{json, refused};
        let (file, name) = (&m.case.avl, path.display());
        if let Some(why) = refused(file) {
            let text = format!("trefftz_slopes: {name}: {why}");
            return Err(PyValueError::new_err(text));
        }
        let (setup, point) = (&self.setup.prepared, &self.solved.point);
        let own = setup.far_field_with_own_slopes(file, &m.mesh, point, &m.deldes);
        let own = own.map_err(|e| {
            PyValueError::new_err(format!("run case {case} of {name}: trefftz_slopes: {e}"))
        })?;
        Ok(json(file, &own))
    }

    /// `volar derivs --wake-cores`' object (T3754) of run case `case` of `m`:
    /// the case solved again, as this one was, without vortex cores.
    fn wake_cores(
        &self,
        py: Python<'_>,
        path: &std::path::Path,
        m: &Loaded,
        case: usize,
    ) -> PyResult<serde_json::Value> {
        use volar_cli::wake_cores::{Neutral, json, without_cores};
        let cores = m.mesh.wake_cores(m.case.avl.header.core_used());
        if cores.is_empty() {
            return Ok(json(&cores, None));
        }
        let mut files = m.case.clone();
        files.avl = without_cores(&files.avl);
        let bare = Model {
            inner: Arc::new(Loaded {
                case: files,
                mesh: m.mesh.clone(),
                deldes: m.deldes.clone(),
                forces: m.forces,
            }),
        };
        let polars = self.side.as_ref().map(|s| &s.polars);
        let r = solved_case(py, path, &bare, case, None, &self.targets, polars)?;
        let header = &bare.inner.case.avl.header;
        let (kind, t) = (volar_cli::derivs_json::Derivs::Stability, &r.solved);
        let totals = &t.solution.totals;
        let d = volar_cli::derivs_json::stability_parts(header, kind, &t.point, totals);
        let cref = volar_aero::references(header).cref;
        let neutral = Neutral::of(&d.summary, t.point.xyz_ref[0], cref);
        Ok(json(&cores, Some(neutral)))
    }
}

impl SolvedRun {
    /// `volar trim --trim-convergence`'s object (T3767) of run case `case` of
    /// `m`: the case trimmed again, as this one was, on the mesh with twice the
    /// vortices.
    fn trim_convergence(
        &self,
        py: Python<'_>,
        path: &std::path::Path,
        m: &Loaded,
        case: usize,
    ) -> PyResult<serde_json::Value> {
        use volar_cli::trim_convergence::TrimConvergence;
        let name = run_name(path, &m.case.run);
        let because = |why: &str| {
            PyValueError::new_err(format!(
                "run case {case} of {name}: trim_convergence: {why}"
            ))
        };
        let mesh_error = |why: String| because(&format!("mesh: {why}"));
        let dir = path.parent().unwrap_or(std::path::Path::new(""));
        let mut files = m.case.clone();
        files.avl = volar_aero::convergence::doubled(&m.case.avl).map_err(mesh_error)?;
        let mesh = Mesh::from_avl_past_limits(&files.avl, dir, false)
            .map_err(|e| mesh_error(e.to_string()))?;
        let polars = (self.side.as_ref())
            .map(|s| s.polars.on_mesh(&files.avl, &mesh, dir))
            .transpose()
            .map_err(mesh_error)?
            .map(Arc::new);
        let finer = Model {
            inner: Arc::new(Loaded {
                case: files,
                mesh,
                deldes: m.deldes.clone(),
                forces: m.forces,
            }),
        };
        let r = solved_case(py, path, &finer, case, None, &self.targets, polars.as_ref());
        let r = r.map_err(|e| {
            let why = e.value(py).to_string();
            let own = format!("run case {case} of {name}: ");
            let why = why.strip_prefix(&own).unwrap_or(&why);
            because(&format!("with twice the vortices: {why}"))
        })?;
        let refs = volar_aero::references(&m.case.avl.header);
        let of = |t: &Trimmed| {
            volar_aero::total_force_values(&t.point, &t.solution, refs, AxisOptions::default())
        };
        let (a, b) = (of(&self.solved), of(&r.solved));
        Ok(TrimConvergence::new(
            &self.run.icon,
            &m.case.avl.control_names(),
            (&a, &self.solved.point.delcon),
            (&b, &r.solved.point.delcon),
        )
        .json())
    }
}

/// The section polars a run case was solved with (T2641), its strips'
/// Reynolds numbers and those read past a table's edge at its state.
struct SideRun {
    polars: Arc<Polars>,
    reynolds: Vec<f64>,
    clamps: StripClamps,
}

/// `polars=` with `karman_tsien=` and `kappa=` (T2704), as `--polars
/// FILE [--karman-tsien [--kappa]]`, and with `wave_drag=` (T2707), as
/// `--wave-drag`.
#[derive(Default)]
struct SideArgs {
    file: Option<std::path::PathBuf>,
    /// Read the tables with the Karman-Tsien rule at the case's Mach number.
    karman_tsien: bool,
    /// The technology factor of the critical Mach numbers listed then.
    kappa: f64,
    /// Lock's wave drag with this technology factor over the tables' drag.
    wave_drag: Option<f64>,
    /// The stall functions' `extend_polars` (T3462).
    extended: bool,
    /// Their `refine` in a table over deflections or places (T3488).
    refined: bool,
    /// And their `induced_drag` there, with its `other_drag` (T3996).
    glide: Option<Option<f64>>,
    /// Their `own_speed` (T4006): the run case's velocity.
    own_speed: Option<f64>,
    /// And their `speed_polar` (T4019).
    speed_polar: bool,
    /// `stall_polar`'s `each` (T4003): every setting's own curve too.
    each: Option<Each>,
    /// `solve`'s `decamber` (T3640), which reads the side file's flap tables.
    decamber: bool,
}

impl SideArgs {
    /// `kappa` belongs to `karman_tsien`, or to `critical_mach` where the
    /// function has one; `wave_drag` takes its place, and the critical Mach
    /// numbers use its technology factor.
    fn new(
        file: Option<std::path::PathBuf>,
        karman_tsien: bool,
        (kappa, wave_drag): (Option<f64>, Option<f64>),
        critical_mach: Option<bool>,
    ) -> PyResult<Self> {
        check_wave_drag(wave_drag, kappa)?;
        if karman_tsien && file.is_none() {
            return Err(PyValueError::new_err("karman_tsien needs polars"));
        }
        if wave_drag.is_some() && file.is_none() {
            return Err(PyValueError::new_err("wave_drag needs polars"));
        }
        if kappa.is_some() && !karman_tsien && critical_mach != Some(true) {
            return Err(PyValueError::new_err(match critical_mach {
                Some(_) => "kappa needs critical_mach=True or karman_tsien=True",
                None => "kappa needs karman_tsien=True",
            }));
        }
        Ok(Self {
            file,
            karman_tsien,
            kappa: critical_kappa(true, wave_drag.or(kappa))?,
            wave_drag,
            extended: false,
            refined: false,
            glide: None,
            own_speed: None,
            speed_polar: false,
            each: None,
            decamber: false,
        })
    }

    /// With `extended`, `polars` carried on to 90 degrees as `volar stall
    /// --extend-polars` does; what is made up is a UserWarning.
    fn extend(&self, py: Python<'_>, polars: &mut Polars, head: &str) -> PyResult<()> {
        if self.extended {
            let on = volar_cli::extend_polars::extended((&polars.span, &polars.flaps));
            let (span, flaps, found) =
                on.map_err(|e| PyValueError::new_err(format!("{head}: extend_polars: {e}")))?;
            (polars.span, polars.flaps) = (span, flaps);
            warn(py, format!("{head}: {}", found.note()))?;
        }
        Ok(())
    }

    /// The side file's section polars for the configuration `m`, with these
    /// corrections; the file must be given.
    fn read(&self, py: Python<'_>, m: &Loaded, side: &std::path::Path) -> PyResult<Polars> {
        let mut polars = if self.decamber {
            read_side_with_flaps(py, m, side)?
        } else {
            read_side(py, m, side)?
        };
        polars.span.karman_tsien = self.karman_tsien;
        if let Some(kappa) = self.wave_drag {
            polars.span.wave_drag = Some(lock_wave_drag(m, kappa)?);
        }
        Ok(polars)
    }
}

/// `wave_drag` is a technology factor, and given in place of `kappa`.
fn check_wave_drag(wave_drag: Option<f64>, kappa: Option<f64>) -> PyResult<()> {
    if wave_drag.is_some_and(|k| !(k.is_finite() && k > 0.0)) {
        return Err(PyValueError::new_err(
            "wave_drag must be a finite number above zero",
        ));
    }
    if wave_drag.is_some() && kappa.is_some() {
        return Err(PyValueError::new_err("give either wave_drag or kappa"));
    }
    Ok(())
}

/// Why the trim of `run` stopped, as the command line says it: the trim's
/// own message and any control that moves nothing.
fn trim_why(e: &TrimError, m: &Loaded, run: &RunConstraints) -> String {
    let idle = volar_cli::modes_json::trim_reason(&m.case.avl, &run.icon);
    format!("{}{idle}", e.to_string().trim_end())
}

/// Lock's wave drag of the configuration's strips with the technology
/// factor `kappa`.
fn lock_wave_drag(m: &Loaded, kappa: f64) -> PyResult<volar_aero::polar::WaveDrag> {
    let dir = m.case.avl_path.parent();
    let dir = dir.unwrap_or(std::path::Path::new(""));
    volar_aero::polar::WaveDrag::new(&m.case.avl, &m.mesh, dir, kappa)
        .map_err(|e| PyValueError::new_err(format!("wave_drag: {e}")))
}

/// Every strip's critical Mach number at the state `point` of run case
/// `case`, solved as `solution`.
fn criticals(
    m: &Loaded,
    case: usize,
    (point, solution): (&OperatingPoint, &Solution),
    kappa: f64,
) -> PyResult<Vec<volar_aero::compress::StripCritical>> {
    let files = (&m.case.avl, &m.mesh, m.case.avl_path.as_path());
    volar_cli::critical::strip_criticals(files, point, solution, kappa)
        .map_err(|e| PyValueError::new_err(format!("run case {case}: {e}")))
}

/// Polars and flap tables carried on to 90 degrees, and what is made up.
type Carried = (
    volar_aero::polar::SpanPolars,
    Vec<volar_aero::side_flaps::SideFlap>,
    volar_cli::extend_polars::Extended,
);

impl SolvedRun {
    /// `volar solve --json`'s `trim`: EXEC's steps, a direct case's one
    /// step too.
    fn steps(&self, py: Python<'_>) -> Result<Vec<TrimStep>, TrimError> {
        if !self.solved.steps.is_empty() {
            return Ok(self.solved.steps.clone());
        }
        let Some(side) = &self.side else {
            return Ok(self.setup.trimmed(py, &self.run)?.steps);
        };
        let r = (self.setup).trimmed_with_polars(py, &self.run, &side.polars, &side.reynolds);
        match r {
            Ok(t) => Ok(t.steps),
            Err(PolarTrimError::Trim(e)) => Err(e),
            // The solve at the state stopped on the strips' spacing.
            Err(PolarTrimError::Spacing(_)) => Ok(Vec::new()),
        }
    }

    /// With Lock's wave drag its share of the case's CD.
    fn cdw(&self) -> PyResult<Option<f64>> {
        let Some(side) = &self.side else {
            return Ok(None);
        };
        let (point, solution) = (&self.solved.point, &self.solved.solution);
        (self.setup)
            .reading(point, solution, &side.polars, &side.reynolds)
            .map(|r| r.wave_share)
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    /// What the section polars add to a case's JSON, as `volar solve
    /// --polars --json` and its listings have it: `clamped`, `re_range`,
    /// the strips' Reynolds number range (null when no strip has a polar),
    /// and `re_range_at`, whose tables its ends read; and `swept`, which
    /// the program gives once for the whole file. With the Karman-Tsien
    /// rule also `karman_tsien`, true (once for the file too), and the
    /// case's `critical_mach_strips` and `near_critical_strips`, with
    /// `kappa` (T2704). With Lock's wave drag its kappa, `wave_drag` (once
    /// for the file too), and its share of CD, `cdw` (T2707).
    fn add_side(&self, m: &Loaded, kappa: f64, value: &mut serde_json::Value) -> PyResult<()> {
        let Some(side) = &self.side else {
            return Ok(());
        };
        let re = re_range(&m.case.avl, &side.polars, &side.reynolds)?;
        add_state_json(value, &side.clamps, &re);
        value["swept"] = side.polars.swept.into();
        if side.polars.span.karman_tsien {
            let rows = criticals(
                m,
                self.setup.case,
                (&self.solved.point, &self.solved.solution),
                kappa,
            )?;
            volar_cli::critical::add_lists_json(value, &rows, self.solved.point.mach);
            value["karman_tsien"] = true.into();
        }
        add_wave_drag(value, &side.polars, self.cdw()?);
        Ok(())
    }

    /// A UserWarning naming the strips that leave their polars' tables in the
    /// solve `turned` with the controls turned by their whole angles, and not
    /// in the case's own (T3625).
    fn warn_turned(
        &self,
        py: Python<'_>,
        m: &Loaded,
        case: usize,
        (point, turned): (&OperatingPoint, &Solution),
    ) -> PyResult<()> {
        let Some(side) = &self.side else {
            return Ok(());
        };
        let forces = self.setup.prepared.force_options();
        let (span, reynolds) = (&side.polars.span, &side.reynolds);
        let read = volar_aero::polar::polar_reading(
            forces,
            &m.case.avl,
            &m.mesh,
            point,
            turned,
            span,
            reynolds,
        )
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
        match volar_cli::strip_polars::turned_clamp_note(&side.clamps, &read.clamps) {
            None => Ok(()),
            Some(note) => {
                let name = m.case.avl_path.display();
                warn(py, format!("run case {case} of {name}: {note}"))
            }
        }
    }

    // T3655.
    /// `extend_polars`: the side file's polars carried on to 90 degrees, with
    /// a UserWarning that says what is made up in them; `None` without it.
    fn carried(
        &self,
        py: Python<'_>,
        m: &Loaded,
        case: usize,
        wanted: bool,
    ) -> PyResult<Option<Carried>> {
        let Some(side) = self.side.as_ref().filter(|_| wanted) else {
            return Ok(None);
        };
        let polars = (&side.polars.span, &side.polars.flaps[..]);
        let on = volar_cli::extend_polars::extended(polars)
            .map_err(|e| PyValueError::new_err(format!("run case {case}: extend_polars: {e}")))?;
        let name = m.case.avl_path.display();
        warn(py, format!("run case {case} of {name}: {}", on.2.note()))?;
        Ok(Some(on))
    }

    // T3640.
    /// `decamber`: the state `point` with its strips decambered onto the side
    /// file's polars, as `volar solve --decamber --json` gives it, or with
    /// the controls turned by their `whole` angles (`--whole-angles` too).
    /// Past stall a UserWarning says which branch it follows. With `carried`
    /// polars it reads those and names the strips on their made-up part.
    fn decambered(
        &self,
        py: Python<'_>,
        m: &Loaded,
        case: usize,
        (point, whole): (&OperatingPoint, bool),
        carried: Option<&Carried>,
    ) -> PyResult<serde_json::Value> {
        use volar_cli::decambered::{decambered_state, decambered_whole_angles};
        let side = self.side.as_ref().expect("decamber needs polars");
        let deldes = self.setup.deldes();
        let what = if whole {
            "whole_angles, decamber"
        } else {
            "decamber"
        };
        let state = py.detach(|| {
            let model = (&m.case.avl, &m.mesh);
            let own = (&side.polars.span, &side.polars.flaps[..]);
            let polars = carried.map_or(own, |(span, flaps, _)| (span, flaps));
            let state = if whole {
                decambered_whole_angles(model, polars, &side.reynolds, point, &deldes)
            } else {
                let twisted = RustPrepared::clone(&self.setup.prepared).twisted(&deldes);
                decambered_state(&twisted, model, polars, &side.reynolds, point)
            }?;
            if carried.is_none() {
                return Ok(state);
            }
            let at = (point.mach, &point.delcon[..]);
            let ends = volar_cli::extend_polars::own_ends(model, own, &side.reynolds, at)?;
            Ok::<_, String>(state.with_own_ends(&ends))
        });
        let state =
            state.map_err(|e| PyValueError::new_err(format!("run case {case}: {what}: {e}")))?;
        if let Some(w) = &state.warning {
            let name = m.case.avl_path.display();
            warn(py, format!("run case {case} of {name}: {what}: {w}"))?;
        }
        Ok(state.json())
    }
}

/// Why no glide of run case `k` (from 1) has a speed (T3988), as `volar stall
/// --speed-polar` says it; without a density there are no Reynolds numbers
/// either, which the command refuses before.
fn lacks_speed(case: &volar_io::case::Case, k: usize) -> PyErr {
    let name = run_name(&case.avl_path, &case.run);
    let needs = "speed_polar: the speed of a glide needs the airplane's";
    let lacks = volar_cli::stall_at_speed::lacks_weight(case, k, &name);
    PyValueError::new_err(lacks.map_or_else(
        || {
            format!(
                "{needs} mass, gravity and a density above zero: run case {k} of {name} lacks one"
            )
        },
        |lacks| format!("{needs} mass and gravity: {lacks}"),
    ))
}

/// Refuses `speed_polar` without `induced_drag`: no glide is known then.
fn check_speed_polar(speed_polar: bool, induced_drag: bool) -> PyResult<()> {
    if speed_polar && !induced_drag {
        return Err(PyValueError::new_err("speed_polar needs induced_drag=True"));
    }
    Ok(())
}

/// With `wanted` the velocity of run case `k` (from 1) for `own_speed`
/// (T4006); a ValueError where it or a weight is missing.
fn own_speeds(case: &volar_io::case::Case, k: usize, wanted: bool) -> PyResult<Option<f64>> {
    let name = run_name(&case.avl_path, &case.run);
    let velocity = wanted.then(|| volar_cli::stall_at_speed::own_speed(case, k, &name));
    (velocity.transpose()).map_err(|why| PyValueError::new_err(format!("own_speed: {why}")))
}

/// How messages name the run cases of the model at `path`: by its run file,
/// or as AVL's default case.
fn run_name(path: &std::path::Path, run: &RunFile) -> String {
    match run {
        RunFile::Read { .. } => volar_io::case::companion_path(path, "run")
            .display()
            .to_string(),
        _ => format!(
            "{} (no run-case file read: AVL's one default case)",
            path.display()
        ),
    }
}

/// Run case `case` (from 1) of `model`, read from `path`, solved as `volar
/// solve` and its listings solve it: directly when the case sets every
/// variable itself, else trimmed from a fresh state. `earlier` is another
/// case's setup, used again when this case has its Mach number and
/// reference point. `targets` change AVL's default case; a run file's
/// cases come edited ([`Overrides::apply`]). Raises ValueError with the message those commands
/// print for a case that is not there or can't be solved.
fn solved_case(
    py: Python<'_>,
    path: &std::path::Path,
    model: &Model,
    case: usize,
    earlier: Option<&Prepared>,
    targets: &TrimTargets,
    polars: Option<&Arc<Polars>>,
) -> PyResult<SolvedRun> {
    if case == 0 {
        return Err(PyValueError::new_err("run cases count from 1"));
    }
    let (file, run_file) = (&model.inner.case.avl, &model.inner.case.run);
    let n_controls = model.inner.mesh.n_controls;
    let run_name = run_name(path, run_file);
    let mut run = case_constraints(run_file, &file.header, n_controls, case - 1)
        .map_err(|e| PyValueError::new_err(format!("{run_name}: {e}")))?;
    let mut direct = operating_point(
        run_file,
        &file.header,
        n_controls,
        case - 1,
        AxisOptions::default(),
    );
    if !matches!(run_file, RunFile::Read { .. }) {
        edit_default_constraints(&mut run, targets);
        if targets.cl.is_some() {
            // The lift drives alpha: no longer a direct case.
            direct = Err(DirectError::Trimmed {
                variable: Variable::Alpha as usize,
                constraint: Constraint::Cl.index(),
            });
        }
        if let Ok(p) = &mut direct {
            edit_default_point(p, targets);
        }
    }
    if let Some(why) = volar_cli::modes_json::held_twice(&model.inner.case.avl, &run.icon) {
        return Err(PyValueError::new_err(format!(
            "run case {case} of {run_name}: {why}"
        )));
    }
    let same = |s: &&Prepared| {
        s.mach.to_bits() == run.mach.to_bits()
            && s.xyz_ref.map(f64::to_bits) == run.xyz_ref.map(f64::to_bits)
    };
    let setup = match earlier.filter(same) {
        Some(s) => Prepared {
            model: Arc::clone(&s.model),
            prepared: Arc::clone(&s.prepared),
            deldes: s.deldes.clone(),
            case,
            mach: s.mach,
            xyz_ref: s.xyz_ref,
            cdref: run.cdref,
        },
        None => model.setup(case, Some(run.mach), (None, None), None, model.inner.forces)?,
    };
    let name = path.display();
    let not_solved =
        |e: String| PyValueError::new_err(format!("can't solve run case {case} of {name}: {e}"));
    let not_trimmed = |e: TrimError| {
        let why = trim_why(&e, &model.inner, &run);
        PyValueError::new_err(format!("run case {case} of {run_name}: {why}"))
    };
    if let Some(polars) = polars {
        let reynolds = side_reynolds(&model.inner, case, polars)?;
        let at = |point: &OperatingPoint| {
            setup
                .solve_with_polars(py, point, polars, &reynolds)
                .map_err(|e| not_solved(e.to_string()))
        };
        let (solved, clamps) = match direct {
            Ok(point) => {
                let (solution, clamps) = at(&point)?;
                let steps = Vec::new();
                (
                    Trimmed {
                        point,
                        solution,
                        steps,
                    },
                    clamps,
                )
            }
            Err(DirectError::Trimmed { .. } | DirectError::Unset { .. }) => {
                let t = setup
                    .trimmed_with_polars(py, &run, polars, &reynolds)
                    .map_err(|e| match e {
                        PolarTrimError::Trim(e) => not_trimmed(e),
                        PolarTrimError::Spacing(e) => PyValueError::new_err(format!("{name}: {e}")),
                    })?;
                let read = setup
                    .reading(&t.point, &t.solution, polars, &reynolds)
                    .map_err(|e| not_solved(e.to_string()))?;
                (t, read.clamps)
            }
            Err(e) => return Err(PyValueError::new_err(format!("{run_name}: {e}"))),
        };
        let side = Some(SideRun {
            polars: Arc::clone(polars),
            reynolds,
            clamps,
        });
        return Ok(SolvedRun {
            setup,
            run,
            solved,
            side,
            targets: targets.clone(),
        });
    }
    let solved = match direct {
        Ok(point) => {
            let solution = py
                .detach(|| setup.solve(&point, false))
                .map_err(|e| not_solved(e.to_string()))?;
            Trimmed {
                point,
                solution,
                steps: Vec::new(),
            }
        }
        Err(DirectError::Trimmed { .. } | DirectError::Unset { .. }) => {
            setup.trimmed(py, &run).map_err(not_trimmed)?
        }
        Err(e) => return Err(PyValueError::new_err(format!("{run_name}: {e}"))),
    };
    Ok(SolvedRun {
        setup,
        run,
        solved,
        side: None,
        targets: targets.clone(),
    })
}

/// A ValueError naming the first of `numbers` that is not finite.
fn all_finite<'a>(mut numbers: impl Iterator<Item = (&'a str, f64)>) -> PyResult<()> {
    match numbers.find(|(_, value)| !value.is_finite()) {
        Some((name, _)) => Err(PyValueError::new_err(format!("{name} must be finite"))),
        None => Ok(()),
    }
}

/// The lift `cl` and the speed `velocity` to trim for are numbers `volar
/// trim` takes, and only one thing sets the angle of attack.
fn check_trim(alpha: Option<f64>, (cl, velocity): (Option<f64>, Option<f64>)) -> PyResult<()> {
    let refuse = |why: &str| Err(PyValueError::new_err(why.to_string()));
    match (alpha, cl, velocity) {
        (_, Some(_), Some(_)) => refuse("give either velocity or cl"),
        (Some(_), Some(_), None) => refuse("give either alpha or cl"),
        (Some(_), None, Some(_)) => refuse("give either alpha or velocity"),
        (_, _, Some(v)) if !(v.is_finite() && v > 0.0) => {
            refuse("velocity must be a finite number above zero")
        }
        (_, Some(c), _) if !c.is_finite() => refuse("cl must be finite"),
        _ => Ok(()),
    }
}

/// `cm_zero=`, `roll_zero=` and `yaw_zero=` as
/// [`volar_cli::trim_edit::resolve_zero_moments`] takes them.
fn zero_moments(names: [Option<Names>; 3]) -> Vec<(Constraint, String, &'static str)> {
    let moments = [
        (Constraint::PitchMoment, "cm_zero"),
        (Constraint::RollMoment, "roll_zero"),
        (Constraint::YawMoment, "yaw_zero"),
    ];
    let each = names.into_iter().zip(moments);
    each.flat_map(|(names, (moment, option))| {
        let names = names.map_or_else(Vec::new, |n| n.0);
        names.into_iter().map(move |n| (moment, n, option))
    })
    .collect()
}

// T2646.
/// `volar solve`'s `--alpha`, `--beta`, `--mach`, `--control` and
/// `--design`: angles and deflections in degrees.
#[derive(Default)]
struct Overrides {
    alpha: Option<f64>,
    beta: Option<f64>,
    mach: Option<f64>,
    controls: Vec<(String, f64)>,
    /// T2686: `volar trim`'s `--cl`, `--velocity` and `--cm-zero`,
    /// `--roll-zero` and `--yaw-zero`.
    cl: Option<f64>,
    velocity: Option<f64>,
    /// T3952: `--load-factor`.
    load_factor: Option<f64>,
    zero_moments: Vec<(Constraint, String, &'static str)>,
    /// T3315: `--cg`.
    cg: Option<f64>,
    /// T3915: `--static-margin`, in percent of Cref.
    static_margin: Option<f64>,
    designs: Vec<(String, f64)>,
    /// T2641: `--polars`, a side file of section polars.
    side: SideArgs,
    forces: ForceOptions,
    /// T3945: whether the cases need a speed and a weight, for `--per-g`, and
    /// (T3950) the speed if it isn't theirs.
    per_g: PullUps,
}

impl Overrides {
    fn new(
        alpha: Option<f64>,
        beta: Option<f64>,
        mach: Option<f64>,
        controls: Option<std::collections::BTreeMap<String, f64>>,
    ) -> Self {
        Self {
            alpha,
            beta,
            mach,
            controls: controls.unwrap_or_default().into_iter().collect(),
            ..Self::default()
        }
    }

    /// These with the trim targets `cl` and `velocity`, the center of gravity
    /// at `cg` and the controls trimmed to zero pitching, rolling and yawing moment.
    fn with_trim(
        self,
        (cl, velocity, load_factor, cg): (Option<f64>, Option<f64>, Option<f64>, Option<f64>),
        zero: [Option<Names>; 3],
    ) -> PyResult<Self> {
        check_trim(self.alpha, (cl, velocity))?;
        if let Some(n) = load_factor {
            let other = if cl.is_some() {
                "give either load_factor or cl"
            } else if self.alpha.is_some() {
                "give either alpha or load_factor"
            } else if n.is_finite() {
                ""
            } else {
                "load_factor must be finite"
            };
            if !other.is_empty() {
                return Err(PyValueError::new_err(other));
            }
        }
        Ok(Self {
            cl,
            velocity,
            load_factor,
            cg,
            zero_moments: zero_moments(zero),
            ..self
        })
    }

    /// T3915: these with each case's center of gravity at the static margin
    /// `percent`, in percent of Cref; call it after [`Self::with_trim`].
    fn with_margin(self, percent: Option<f64>) -> PyResult<Self> {
        all_finite(percent.map(|m| ("static_margin", m)).into_iter())?;
        if percent.is_some() && self.cg.is_some() {
            return Err(PyValueError::new_err(
                "give only one of cg and static_margin",
            ));
        }
        Ok(Self {
            static_margin: percent,
            ..self
        })
    }

    /// Run case `case` of `model`, edited by [`Self::apply`] to `targets`,
    /// solved with its center of gravity where its static margin is
    /// [`Self::static_margin`], if that is set: `volar trim
    /// --static-margin`'s search.
    fn solved(
        &self,
        py: Python<'_>,
        (path, model): (&std::path::Path, &mut Model),
        case: usize,
        earlier: Option<&Prepared>,
        targets: &TrimTargets,
        polars: Option<&Arc<Polars>>,
    ) -> PyResult<SolvedRun> {
        use volar_cli::derivs_json::{Derivs, stability_parts};
        use volar_io::run::tables::Parameter;
        let Some(percent) = self.static_margin else {
            return solved_case(py, path, model, case, earlier, targets, polars);
        };
        let own = match (case, model.inner.run_case(case.max(1))) {
            (1.., Ok(run)) => run.xyz_ref[0],
            // It says why there is no such case.
            _ => return solved_case(py, path, model, case, earlier, targets, polars),
        };
        let header = model.inner.case.avl.header.clone();
        let refs = volar_aero::references(&header);
        let mut at = |x: f64| {
            let loaded = Arc::get_mut(&mut model.inner).expect("no answer holds the model yet");
            if let RunFile::Read { tables, .. } = &mut loaded.case.run
                && (1..=tables.nrun).contains(&case)
            {
                tables.parval[case - 1][Parameter::XCg as usize] = x;
            }
            let targets = TrimTargets {
                x_cg: Some(x),
                ..targets.clone()
            };
            solved_case(py, path, model, case, None, &targets, polars)
        };
        let neutral_point = |x: f64| {
            let t = at(x)?.solved;
            let d = stability_parts(&header, Derivs::Stability, &t.point, &t.solution.totals);
            Ok::<_, PyErr>(d.summary.neutral_point)
        };
        let x = volar_cli::trim_edit::place_at_margin(percent, refs.cref, own, neutral_point)?
            .map_err(|why| {
                let name = path.display();
                PyValueError::new_err(format!(
                    "static_margin {percent}: run case {case} of {name}: {why}"
                ))
            })?;
        at(x)
    }

    /// These with the design variables `designs`.
    fn with_designs(self, designs: Option<Designs>) -> Self {
        let designs = designs.unwrap_or_default().into_iter().collect();
        Self { designs, ..self }
    }

    /// These with a side file's section polars.
    fn with_side(self, side: SideArgs) -> Self {
        Self { side, ..self }
    }

    /// These with the force options `trailing_legs`, `profile_drag` and
    /// `body_velocity`; call it after [`Self::with_side`].
    fn with_forces(self, options: (bool, bool, bool)) -> PyResult<Self> {
        let forces = force_options(options, self.side.file.is_some())?;
        Ok(Self { forces, ..self })
    }

    /// The overrides by control index, with the run file's cases `cases`
    /// of `model`, just read from `path`, edited for them.
    fn apply(
        &self,
        model: &mut Model,
        path: &std::path::Path,
        cases: &[usize],
    ) -> PyResult<TrimTargets> {
        let numbers = [
            ("alpha", self.alpha),
            ("beta", self.beta),
            ("mach", self.mach),
            ("cg", self.cg),
        ];
        let numbers = numbers.iter().filter_map(|(n, v)| Some((*n, (*v)?)));
        let controls = self.controls.iter().map(|(n, v)| (n.as_str(), *v));
        all_finite(numbers.chain(controls))?;
        let loaded = Arc::get_mut(&mut model.inner).expect("a model just read has one owner");
        let names = loaded.case.avl.control_names();
        let name = path.display().to_string();
        let index = |(wanted, deg): &(String, f64)| {
            let i = control_index(&names, wanted, &name).map_err(PyValueError::new_err)?;
            Ok((i, *deg))
        };
        let controls: Vec<(usize, f64)> =
            self.controls.iter().map(index).collect::<PyResult<_>>()?;
        let moment_zero = resolve_zero_moments(&self.zero_moments, &controls, &names, &name)
            .map_err(|e| {
                PyValueError::new_err(e.replace("--control already", "controls already"))
            })?;
        if let Some(option) = (self.velocity.map(|_| "velocity"))
            .or(self.load_factor.map(|_| "load_factor"))
            .or(self.zero_moments.first().map(|z| z.2))
            .filter(|_| !matches!(loaded.case.run, RunFile::Read { .. }))
        {
            let run = volar_io::case::companion_path(path, "run");
            return Err(PyValueError::new_err(format!(
                "{option} changes a run case of a .run file, and {name} has none ({} can't be read)",
                run.display()
            )));
        }
        let per_g = self.per_g != PullUps::No;
        if per_g && !matches!(loaded.case.run, RunFile::Read { .. }) {
            let run = volar_io::case::companion_path(path, "run");
            return Err(PyValueError::new_err(format!(
                "per_g takes the speed and the weight of a run case of a .run file, and {name} has none ({} can't be read)",
                run.display()
            )));
        }
        let targets = TrimTargets {
            alpha: self.alpha,
            cl: self.cl,
            beta: self.beta,
            mach: self.mach,
            controls,
            moment_zero,
            velocity: self.velocity,
            load_factor: self.load_factor,
            x_cg: self.cg,
            ..TrimTargets::default()
        };
        loaded.deldes = loaded.design_values(path, &self.designs)?;
        loaded.forces = self.forces;
        let r = volar_aero::references(&loaded.case.avl.header);
        let refs = volar_io::run::flight::FlightReferences {
            sref: r.sref,
            cref: r.cref,
            bref: r.bref,
        };
        // Only a velocity target and a pull-up read the masses.
        let pulls_up = match self.load_factor {
            Some(n) => Some(format!("load_factor {n}")),
            None => per_g.then(|| "per_g".to_string()),
        };
        let mass_file = (self.velocity.is_some() || pulls_up.is_some())
            .then(|| volar_io::mass::read_mass_file(&volar_cli::mass_file::path_for(path)).ok())
            .flatten();
        let mass = volar_io::run::mass::MassValues::from_file(mass_file.as_ref());
        if let RunFile::Read { tables, .. } = &mut loaded.case.run {
            for &case in cases.iter().filter(|c| **c > 0) {
                edit_case(tables, case, &targets, refs, &mass);
                if let Some(option) = &pulls_up
                    && case <= tables.nrun
                    && let Some(what) = pull_up_of(tables, case, &mass, self.per_g).lacks()
                {
                    let give = match what {
                        "velocity" => "; give one with velocity",
                        _ => "",
                    };
                    let run = volar_io::case::companion_path(path, "run");
                    return Err(PyValueError::new_err(format!(
                        "{option}: run case {case} of {} has no {what} above zero{give}",
                        run.display()
                    )));
                }
            }
        }
        Ok(targets)
    }
}

/// T3945: the speed and the weight of run case `case` in a pull-up, the speed
/// that of `per_g` if it gives one.
fn pull_up_of(
    tables: &volar_io::run::read::RunTables,
    case: usize,
    mass: &volar_io::run::mass::MassValues,
    per_g: PullUps,
) -> volar_io::run::pull_up::PullUp {
    let mut of = volar_io::run::pull_up::PullUp::of(tables, case, mass);
    of.velocity = per_g.speed().unwrap_or(of.velocity);
    of
}

/// The UserWarnings of a run case solved with section polars: the lookups
/// that went past a table's edge, and with the Karman-Tsien rule the strips
/// past their critical Mach number (at `kappa`) and near it.
fn warn_side(py: Python<'_>, m: &Loaded, case: usize, r: &SolvedRun, kappa: f64) -> PyResult<()> {
    let Some(side) = &r.side else { return Ok(()) };
    warn_clamped(py, m, case, &side.clamps)?;
    if side.polars.span.karman_tsien {
        let rows = criticals(m, case, (&r.solved.point, &r.solved.solution), kappa)?;
        let machs: Vec<f64> = rows.iter().map(|r| r.mach).collect();
        let name = m.case.avl_path.display();
        for note in volar_cli::critical::critical_notes(&machs, r.solved.point.mach) {
            warn(py, format!("run case {case} of {name}: {note}"))?;
        }
    }
    Ok(())
}

// T2640.
/// `answer` of each run case `cases` names of the configuration at `path`:
/// of one case its own value, of several (each once, in run-file order) or
/// of `None`, every run case, a list. `overrides` change each case first.
/// With `skip` (T3018) a list leaves out each case of the run file that can't
/// be solved, with a UserWarning, unless none is left.
fn of_cases<'py>(
    py: Python<'py>,
    path: &std::path::Path,
    cases: Option<Cases>,
    (overrides, skip): (&Overrides, bool),
    answer: impl Fn(&Loaded, usize, &SolvedRun) -> PyResult<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let empty = matches!(&cases, Some(Cases::Many(cs)) if cs.is_empty());
    if empty {
        return Err(PyValueError::new_err("the list of run cases is empty"));
    }
    let mut model = load(py, path.to_path_buf())?;
    let polars = match &overrides.side.file {
        Some(side) => Some(Arc::new(overrides.side.read(py, &model.inner, side)?)),
        None => None,
    };
    let polars = polars.as_ref();
    let wanted = match cases {
        Some(Cases::One(case)) => {
            let targets = overrides.apply(&mut model, path, &[case])?;
            let r = overrides.solved(py, (path, &mut model), case, None, &targets, polars)?;
            warn_side(py, &model.inner, case, &r, overrides.side.kappa)?;
            return answer(&model.inner, case, &r);
        }
        Some(Cases::Many(mut cs)) => {
            cs.sort_unstable();
            cs.dedup();
            cs
        }
        None => {
            let n = match &model.inner.case.run {
                RunFile::Read { tables, .. } => tables.nrun,
                _ => 1,
            };
            if n == 0 {
                let run = volar_io::case::companion_path(path, "run");
                let message = volar_cli::modes_json::no_run_cases(&run.display().to_string());
                return Err(PyValueError::new_err(message));
            }
            (1..=n).collect()
        }
    };
    let targets = overrides.apply(&mut model, path, &wanted)?;
    let list = pyo3::types::PyList::empty(py);
    let mut earlier: Option<Prepared> = None;
    let mut skipped = Skipped::new(skip);
    for case in wanted {
        let at = (path, &mut model);
        let r = match overrides.solved(py, at, case, earlier.as_ref(), &targets, polars) {
            Ok(r) => r,
            // A case that isn't in the file is a mistake of the call.
            Err(e) if model.inner.run_case(case).is_ok() => {
                skipped.leave_out(py, e)?;
                continue;
            }
            Err(e) => return Err(e),
        };
        warn_side(py, &model.inner, case, &r, overrides.side.kappa)?;
        list.append(answer(&model.inner, case, &r)?)?;
        // Cases at a static margin have a place each, and move it in the model.
        earlier = overrides.static_margin.is_none().then_some(r.setup);
    }
    skipped.tell(py, !list.is_empty())?;
    Ok(list.into_any())
}

/// The cases a list leaves out with `skip=True` (T3018), each by its
/// exception.
struct Skipped {
    skip: bool,
    errors: Vec<PyErr>,
}

impl Skipped {
    fn new(skip: bool) -> Self {
        let errors = Vec::new();
        Self { skip, errors }
    }

    /// Leaves out a case that failed with `e`; without `skip`, or for
    /// another exception (Ctrl-C), `e` itself.
    fn leave_out(&mut self, py: Python<'_>, e: PyErr) -> PyResult<()> {
        if !self.skip || !e.is_instance_of::<PyValueError>(py) {
            return Err(e);
        }
        self.errors.push(e);
        Ok(())
    }

    /// A UserWarning for each case left out, or the first one's exception
    /// when no case is `left`.
    fn tell(self, py: Python<'_>, left: bool) -> PyResult<()> {
        for e in self.errors {
            if !left {
                return Err(e);
            }
            warn(py, e.value(py).to_string())?;
        }
        Ok(())
    }
}

/// A JSON value as Python's `json.loads` gives it.
fn json_loads<'py>(py: Python<'py>, value: &serde_json::Value) -> PyResult<Bound<'py, PyAny>> {
    py.import("json")?
        .getattr("loads")?
        .call1((value.to_string(),))
}

/// `solve`'s `elements`: whether to give the element values, or the names
/// of those wanted.
#[derive(FromPyObject)]
enum ElementsArg {
    Flag(bool),
    Names(String),
}

impl ElementsArg {
    fn wanted(&self) -> PyResult<Option<volar_cli::solve_json::Elements>> {
        use volar_cli::solve_json::Elements;
        match self {
            Self::Flag(on) => Ok(on.then(Elements::default)),
            Self::Names(names) => Elements::parse(names)
                .map(Some)
                .map_err(PyValueError::new_err),
        }
    }
}

/// One run case solved, as `volar solve FILE --json --case N` gives that
/// case: a dict of `state` (`alpha` and `beta` in degrees, `Mach`, the
/// rates), `totals` (`CL`, `CD`, `Cm`, ...), `controls` and `designs`
/// (each with its `name` and `deflection`), `surfaces` with their
/// `strips`, `reference`, `counts`, `trim` (the Newton steps) and
/// `warnings`. With `elements=True` each strip also has its vortices'
/// `dcp` and `x_c`, as `--elements` gives them; `elements="gamma,force"`
/// (or one of the two) adds their circulations over the flight speed,
/// `gamma`, and their forces `[x, y, z]` per unit dynamic pressure in
/// geometry axes, `force`; `elements="normalwash"` adds `normalwash`, the
/// flow through each control point by its source: a list per surface
/// (`surfaces`), `bodies`, `onset` (the flight speed) and `controls`, over
/// the flight speed and along the normal, and `downwash`, the averages of the
/// same over each surface that lies behind another one: a dict per source with
/// `surface`, `from` and in degrees `average`, `lowest` and `highest` (None when
/// no surface does); `elements="pressure"` adds `pressure`, the pressure
/// coefficients on the `lower` and the `upper` side of each vortex's panel, as
/// `volar.pressures` gives them (None on a model it refuses, with a
/// UserWarning). A case that is not there or can't be solved raises
/// ValueError with the message `volar solve` prints.
/// `case=None` gives every run case's dict, in a list, and a list of cases
/// (`case=[1, 3]`, or a tuple or range) theirs, each once in run-file
/// order; cases of one Mach number and reference point share one setup.
/// Its `totals` hold two lifts: `CL`, of the forces on the vortices, which
/// goes with the moments, and `CLff`, of the wake far behind, which goes with
/// `CDff` and `e`.
/// `alpha` and `beta` (degrees), `mach` and `controls` (a dict of
/// deflections in degrees by name) set those of each case directly, as
/// `volar solve`'s options of those names.
/// `cl` trims the angle of attack of each case to that lift coefficient
/// (not with `alpha`), and `velocity` the case to level flight at that speed
/// in the .mass file's units, with the lift from the run case's mass, gravity
/// and density and the rates zero (not with `alpha` or `cl`). `load_factor=N` trims
/// it for a pull-up from level flight with the lift at N times the weight (below 1 a
/// push-over) at the speed of `velocity` or the run case's own, wings level, as
/// `volar trim --load-factor` does (not with `alpha` or `cl`). `cm_zero`,
/// `roll_zero` and `yaw_zero`, a control's name or a list of them, trim
/// those controls to zero pitching, rolling or yawing moment. They are
/// `volar trim`'s options, and its answer; `velocity`, `load_factor` and the moments need a
/// `.run` file. `cg` puts the center of gravity at that x, in the `.avl`
/// file's lengths, as the run case's `X_cg` does, and trims there.
/// `static_margin=10` instead puts it where the trimmed case has that margin,
/// in percent of Cref ahead of its neutral point (negative: behind it), as
/// `volar trim --static-margin` does; each run case gets its own place, which
/// its `reference` has.
/// `designs`, a dict of values by name, sets design variables, as `--design`
/// does.
/// `polars` names a side file of section polars: each case is solved (or
/// trimmed) with their drag and moments, as `volar solve --polars` does, and
/// its dict has `clamped` (a dict per strip read past a table's edge:
/// `strip` from 1, `cl`, `reynolds`, `mach`: which edge), `re_range`,
/// the strips' smallest and largest Reynolds number (None when no strip
/// has a polar), `re_range_at`, whose tables those two read (`low` and
/// `high`, each a dict of `strip`, `surface` and `sections`, from 1), and
/// `swept`, whether the side file has the `swept` line, so simple sweep
/// theory was on; a UserWarning names the clamped strips too.
/// `critical_mach=True` adds each strip's critical Mach number from Korn's
/// equation, `mcr`, with its thickness ratio `t_c` and quarter-chord
/// `sweep` (degrees), as `--critical-mach` gives them, and to the case's
/// dict `critical_mach_strips` (the strips, from 1, whose critical Mach
/// number the case passes), `near_critical_strips` (those within 0.05
/// below it) and `kappa`, the technology factor used: `kappa=`, or 0.87.
/// `karman_tsien=True` with `polars` reads the side file's tables as
/// measured at Mach 0, with the Karman-Tsien rule at the case's Mach number
/// (`--karman-tsien`), and adds `karman_tsien`, true, and the same two
/// lists of strips; a UserWarning names each, as the rule no longer holds
/// past a strip's critical Mach number.
/// `wave_drag=KAPPA` with `polars` adds Lock's wave drag with that
/// technology factor to each strip's profile drag (`--wave-drag`), and to
/// the case's dict `wave_drag`, the factor, and `cdw`, the wave drag's share
/// of `CD`; critical Mach numbers use the factor too, in place of `kappa`.
/// `decamber=True` with `polars` bends each strip's lift onto its section
/// polar, past its peak too, and adds `decambered`, as `volar solve
/// --decamber` does: `CL`, `CDvis`, `CDind` and `Cm`, the airplane's from the
/// strips (`CDind` the induced drag of their lift), the
/// `stalled` strips (from 1), the `warning` past stall (or None; a
/// UserWarning too) and `strips`, a dict each of `strip`, `cl`, `cd` and in
/// degrees `decambering`, `alpha_eff` (the angle the section sees),
/// `alpha_stall` and the `margin` left (None without a polar). With
/// `whole_angles=True` too, `whole_angles_decambered` has the same for that
/// solve, and `whole_angle_trim`'s dict a `decambered` of its own.
/// `extend_polars=True` with `decamber` carries every polar that ends past
/// stall on to 90 degrees for it, as `volar solve --extend-polars` does: the
/// case's dict gains `extended_polars` (`above` and `below`, the angles past
/// which a polar is made up, or None, and `left`, how many stay as they are),
/// each `decambered` the strips that see such an angle, `made_up`, and a
/// UserWarning says so.
/// `convergence=True` solves each case once more with twice the vortices
/// along the chord and the span and adds `convergence`, as `volar solve
/// --convergence` does: for `CL` and `CDind` the value on the file's `mesh`,
/// at `twice` its counts and `extrapolated` to an endlessly fine mesh, and
/// the `error` of the file's own (with `polars`, that mesh's strips take them
/// too).
/// `trim_convergence=True` trims each case again to the same targets on that
/// mesh and adds `trim_convergence`, as `volar trim --trim-convergence` does:
/// `moved`, a dict like `convergence`'s with a `name` for each angle, rate and
/// control that a target moves (angles in degrees), and `CL` and `CDind` (with
/// `polars` too).
/// `whole_angles=True` solves each case's state once more with the controls
/// and design variables turned by their whole angles, where AVL takes a
/// deflection as a straight-line change, and adds `whole_angles`, a dict with
/// the keys of `totals`, as `volar solve --whole-angles` does (with `polars`,
/// both solves take them). `whole_angle_trim=True` trims each case again that way and adds
/// `whole_angle_trim`, a dict with the `state`, `controls` and `totals` found,
/// as `volar trim --whole-angles` does (with `polars` too).
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options (OPER's `O` menu, T, V and N), as `--trailing-legs`,
/// `--no-profile-drag` (not with `polars`) and `--body-velocity` switch them:
/// count the forces on the vortices' trailing legs too, leave out the `CDCL`
/// polars' drag, and let the bound legs see the bodies' velocity.
/// `skip=True` leaves out of a list each case that can't be trimmed, with a
/// UserWarning that says why (a ValueError when none is left).
#[pyfunction]
#[pyo3(signature = (path, case = Some(Cases::One(1)), *, elements = ElementsArg::Flag(false), alpha = None, beta = None, mach = None, controls = None, cl = None, velocity = None, load_factor = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, static_margin = None, designs = None, polars = None, critical_mach = false, kappa = None, karman_tsien = false, wave_drag = None, decamber = false, extend_polars = false, convergence = false, trim_convergence = false, whole_angles = false, whole_angle_trim = false, trailing_legs = false, profile_drag = true, body_velocity = false, skip = false))]
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn solve<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: Option<Cases>,
    elements: ElementsArg,
    alpha: Option<f64>,
    beta: Option<f64>,
    mach: Option<f64>,
    controls: Option<std::collections::BTreeMap<String, f64>>,
    cl: Option<f64>,
    velocity: Option<f64>,
    load_factor: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    static_margin: Option<f64>,
    designs: Option<Designs>,
    polars: Option<std::path::PathBuf>,
    critical_mach: bool,
    kappa: Option<f64>,
    karman_tsien: bool,
    wave_drag: Option<f64>,
    decamber: bool,
    extend_polars: bool,
    convergence: bool,
    trim_convergence: bool,
    whole_angles: bool,
    whole_angle_trim: bool,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    skip: bool,
) -> PyResult<Bound<'py, PyAny>> {
    use volar_cli::solve_json::{
        SolvedCase, convergence_json, run_title, solve_json, state_json, totals_json,
    };
    if convergence && (trailing_legs || !profile_drag || body_velocity) {
        return Err(PyValueError::new_err(
            "convergence can't go with trailing_legs, profile_drag=False or body_velocity",
        ));
    }
    if decamber && polars.is_none() {
        return Err(PyValueError::new_err("decamber needs polars"));
    }
    if extend_polars && !decamber {
        return Err(PyValueError::new_err("extend_polars needs decamber=True"));
    }
    if decamber && (trailing_legs || body_velocity) {
        return Err(PyValueError::new_err(
            "decamber can't go with trailing_legs or body_velocity",
        ));
    }
    let dir = path.parent().unwrap_or(std::path::Path::new("")).to_owned();
    let mut side = SideArgs::new(
        polars,
        karman_tsien,
        (kappa, wave_drag),
        Some(critical_mach),
    )?;
    side.decamber = decamber;
    let kappa = side.kappa;
    let elements = elements.wanted()?;
    let overrides = Overrides::new(alpha, beta, mach, controls)
        .with_trim(
            (cl, velocity, load_factor, cg),
            [cm_zero, roll_zero, yaw_zero],
        )?
        .with_margin(static_margin)?
        .with_designs(designs)
        .with_side(side)
        .with_forces((trailing_legs, profile_drag, body_velocity))?;
    of_cases(py, &path, case, (&overrides, skip), |m, case, r| {
        let steps = r.steps(py).map_err(|e| {
            PyValueError::new_err(format!("run case {case}: {}", e.to_string().trim_end()))
        })?;
        let solved = SolvedCase {
            case,
            title: &run_title(&m.case.run, case),
            point: &r.solved.point,
            solution: &r.solved.solution,
            steps: &steps,
            deldes: &r.setup.deldes(),
            elements: elements.is_some(),
        };
        let mut value = solve_json(&m.case.avl, &m.mesh, &solved);
        if let Some(e) = elements.filter(|e| e.adds()) {
            let (prep, at) = (&r.setup.prepared, (&r.solved.point, &r.solved.solution));
            let deldes = r.setup.deldes();
            volar_cli::solve_json::add_elements_json(&mut value, e, &m.mesh, prep, at, &deldes)
                .map_err(|e| solve_err(&e))?;
        }
        if elements.is_some_and(|e| e.pressure) {
            let dcp = &r.solved.solution.dcp;
            volar_cli::solve_json::add_pressures_json(&mut value, &m.mesh, dcp);
            let name = m.case.avl_path.display().to_string();
            let note = volar_cli::survey::pressure_note(&name, &m.case.avl, &m.mesh, dcp);
            if let Some(note) = note {
                warn(py, format!("run case {case} of {note}"))?;
            }
        }
        r.add_side(m, kappa, &mut value)?;
        if let Some(side) = &r.side {
            add_drag_sources_json(&mut value, &m.case.avl, &side.polars.span)
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
        }
        if critical_mach {
            use volar_cli::critical::{add_lists_json, add_strips_json};
            let rows = criticals(m, case, (&r.solved.point, &r.solved.solution), kappa)?;
            add_strips_json(&mut value, &rows);
            add_lists_json(&mut value, &rows, r.solved.point.mach);
            value["kappa"] = kappa.into();
        }
        let carried = r.carried(py, m, case, extend_polars)?;
        let carried = carried.as_ref();
        if let Some((.., found)) = carried {
            value["extended_polars"] = volar_cli::extend_polars::extended_json(found);
        }
        if decamber {
            let at = (&r.solved.point, false);
            value["decambered"] = r.decambered(py, m, case, at, carried)?;
        }
        if convergence {
            let (point, solution) = (&r.solved.point, &r.solved.solution);
            let deldes = r.setup.deldes();
            let base = r.side.as_ref().map(|s| s.polars.base(&m.case.run, case));
            let base = base.transpose().map_err(|why| {
                PyValueError::new_err(format!("run case {case}: polars needs {why}"))
            })?;
            let c = py
                .detach(|| {
                    use volar_aero::convergence::{check_solved, check_solved_with_polars};
                    let (avl, dir, totals) =
                        (&m.case.avl, (dir.as_path(), false), &solution.totals);
                    match &base {
                        Some(p) => check_solved_with_polars(avl, dir, point, &deldes, totals, p),
                        None => check_solved(avl, dir, point, &deldes, totals),
                    }
                })
                .map_err(|e| PyValueError::new_err(format!("run case {case}: convergence: {e}")))?;
            value["convergence"] = convergence_json(&c);
        }
        if trim_convergence {
            value["trim_convergence"] = r.trim_convergence(py, &path, m, case)?;
        }
        let polars = r.side.as_ref().map(|s| (&s.polars.span, &s.reynolds[..]));
        let spacing =
            |e| PyValueError::new_err(volar_aero::polar::PolarSolveError::Spacing(e).to_string());
        if whole_angles {
            let (point, deldes) = (&r.solved.point, r.setup.deldes());
            let forces = r.setup.prepared.force_options();
            let whole = py
                .detach(|| {
                    use volar_aero::whole_angles::{solve_whole_angles_with, with_strip_polars};
                    with_strip_polars(&m.case.avl, polars, point.mach, |polars| {
                        solve_whole_angles_with(
                            &m.case.avl,
                            &m.mesh,
                            point,
                            &deldes,
                            forces,
                            polars,
                        )
                    })
                })
                .map_err(spacing)?
                .map_err(|e| solve_err(&e))?;
            r.warn_turned(py, m, case, (point, &whole))?;
            value["whole_angles"] = totals_json(&m.case.avl, point, &whole);
            if decamber {
                value["whole_angles_decambered"] =
                    r.decambered(py, m, case, (point, true), carried)?;
            }
        }
        if whole_angle_trim {
            let (point, deldes) = (&r.solved.point, r.setup.deldes());
            let forces = r.setup.prepared.force_options();
            let t = py
                .detach(|| {
                    use volar_aero::whole_angles::{trim_whole_angles_with, with_strip_polars};
                    with_strip_polars(&m.case.avl, polars, point.mach, |polars| {
                        trim_whole_angles_with(
                            &m.case.avl,
                            &m.mesh,
                            &r.run.icon,
                            &r.run.conval,
                            point,
                            &deldes,
                            AxisOptions::default(),
                            forces,
                            polars,
                        )
                    })
                })
                .map_err(spacing)?
                .map_err(|e| {
                    let e = e.to_string();
                    PyValueError::new_err(format!(
                        "run case {case}: whole_angle_trim: {}",
                        e.trim_end()
                    ))
                })?;
            r.warn_turned(py, m, case, (&t.point, &t.solution))?;
            value["whole_angle_trim"] = state_json(&m.case.avl, &t.point, &t.solution);
            if decamber {
                value["whole_angle_trim"]["decambered"] =
                    r.decambered(py, m, case, (&t.point, true), carried)?;
            }
        }
        json_loads(py, &value)
    })
}

/// One side of `compare`: a case's dict or a list of them (as `solve` gives
/// them), or the path of a `volar solve --json` file; and whether it is one
/// dict. `name` is the argument's, for the errors.
fn compared_cases(
    py: Python<'_>,
    name: &str,
    side: &Bound<'_, PyAny>,
) -> PyResult<(Vec<serde_json::Value>, bool)> {
    let one = side.is_instance_of::<PyDict>();
    if !one && !side.is_instance_of::<pyo3::types::PyList>() {
        let path: std::path::PathBuf = side.extract()?;
        let name = path.display().to_string();
        let text = std::fs::read_to_string(&path)
            .map_err(|e| pyo3::exceptions::PyOSError::new_err(format!("can't read {name}: {e}")))?;
        let cases = volar_cli::compare::cases_of(&name, &text).map_err(PyValueError::new_err)?;
        return Ok((cases, false));
    }
    let text: String = py
        .import("json")?
        .getattr("dumps")?
        .call1((side,))?
        .extract()?;
    let not = || PyValueError::new_err(format!("{name} is not what volar.solve gives"));
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| not())?;
    let cases = match value {
        serde_json::Value::Array(cases) => cases,
        case => vec![case],
    };
    if cases.is_empty() {
        return Err(PyValueError::new_err(format!(
            "{name} holds no solved run case"
        )));
    }
    if !volar_cli::compare::are_solved(&cases) {
        return Err(not());
    }
    Ok((cases, one))
}

// T2965.
/// The differences of two results, such as two versions of an airplane's, as
/// `volar compare --json` gives them: each number of the first, the second's
/// and the change from the second to the first. `first` and `second` are what
/// `volar.solve` returns (a run case's dict, or a list of them) or the path of
/// a `volar solve --json` file. Two dicts give one comparison, a dict, whatever
/// their case numbers; otherwise a list holds one for each pair of cases of
/// the same number, or of the one case each side has. `case` picks that run
/// case of both (from 1). A comparison holds `first` and `second` (`case`,
/// `configuration` and `title`), `state` and `totals` (dicts by name),
/// `controls` and `designs` (lists with each `name`), `surfaces` (those of
/// both, matched by name, with `strip_counts`), and `only_first` and
/// `only_second`, the names of the others. Each number is a dict of `first`,
/// `second` and `change`, None where there is none. `strips=True` adds each
/// strip's `cl`, `c_cl`, `cd` and `cm_c4` to the surfaces with as many strips
/// in both. Raises OSError when a file can't be read, and ValueError when a
/// side is no such result or the two have no case in common.
#[pyfunction]
#[pyo3(signature = (first, second, case = None, *, strips = false))]
fn compare<'py>(
    py: Python<'py>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
    case: Option<usize>,
    strips: bool,
) -> PyResult<Bound<'py, PyAny>> {
    use volar_cli::compare::{compared, pairs};
    let (a, one) = compared_cases(py, "first", first)?;
    let (b, other) = compared_cases(py, "second", second)?;
    let mut found: Vec<serde_json::Value> = pairs(&a, &b, case)
        .map_err(PyValueError::new_err)?
        .into_iter()
        .map(|(i, j)| compared(&a[i], &b[j], strips))
        .collect();
    if one && other {
        return json_loads(py, &found.remove(0));
    }
    json_loads(py, &found.into())
}

/// The differences of two tables of `volar.grid` or `volar.sweep` whose
/// rows are at the same inputs, such as those of two versions of an
/// airplane, as `volar compare --json` gives them: a dict with `rows`,
/// `inputs` (the columns both have the same numbers in), `outputs`, a list
/// with each output's `name`, how many `rows` have a number in both and
/// `largest`, and the rows that failed (`failed_in_first`,
/// `failed_in_second`, `failed_in_both`) and outputs of one table alone
/// (`only_first`, `only_second`). `largest` is the largest change: its `row`
/// (from 1), `at`, a list with the `name` and `value` of each input that the
/// table varies, and `first`, `second` and `change`, the first minus the
/// second; None when no row has a number in both. Each side is the dict
/// that those functions return, a pandas DataFrame of it, or a CSV's path.
/// Raises OSError when a file can't be read, and ValueError when a side is
/// no such table or its rows are at other inputs than the other's.
#[pyfunction]
fn compare_tables<'py>(
    py: Python<'py>,
    first: TableSource<'py>,
    second: TableSource<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let (a, _) = csv_table(Some(first), None, None)?;
    let (b, _) = csv_table(Some(second), None, None)?;
    let compared = volar_cli::compare_tables::compared(&a, &b).map_err(PyValueError::new_err)?;
    json_loads(py, &compared)
}

// T2599.
/// What `volar grid` writes for run case `case` of the configuration at
/// `path`, as columns (as `volar.sweep` gives a sweep file's): the states,
/// the outputs and `error`, None for a state that solved. `vary` is a dict
/// of values by variable (`alpha`, `beta` in degrees, `wx`, `wy`, `wz`,
/// `mach`, `xref`, a control's name, in degrees, or a design variable's,
/// whose column is `gK` for the K-th of the file) and the table holds
/// every combination, the first name changing slowest; or `states` names a
/// table `volar grid` wrote, whose states are solved. The table's own
/// `alpha` and `beta` are in radians, as the CSV's. `derivatives`,
/// `printed_moments`, `critical_mach` (with `kappa`) and `fast` are the
/// program's options. `polars` names a side file of section polars whose
/// drag and moments each state is solved with, as `volar grid --polars`
/// does (not with `fast`); a UserWarning names the strips read past a
/// table's edge at any state. With `polars`, `karman_tsien=True` reads the
/// tables as measured at Mach 0 and `wave_drag` adds Lock's wave drag with
/// that technology factor (which `critical_mach` then uses too), as the
/// options of those names. `designs` (a dict of values by name) sets design
/// variables for every state, but where `vary` sets one. The numbers equal the CSV's bit for bit.
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options (OPER's `O` menu, T, V and N), as `--trailing-legs`,
/// `--no-profile-drag` (not with `polars`) and `--body-velocity` switch them:
/// count the forces on the vortices' trailing legs too, leave out the `CDCL`
/// polars' drag, and let the bound legs see the bodies' velocity.
/// `progress` is that of `sweep_csv`, called with the states done so far
/// and their total.
/// `cl`, `velocity`, `load_factor`, `cm_zero`, `roll_zero` and `yaw_zero` trim the run
/// case the states start from, as in `volar.solve`: what `vary` or `states`
/// does not set stays as trimmed. A UserWarning says so when `vary` names a
/// control or a design variable but not `alpha`, which the case trims: `CL`
/// and the moments then change from state to state. `cg` moves its center of gravity first.
#[pyfunction]
#[pyo3(signature = (path, vary = None, *, states = None, case = 1, derivatives = false, printed_moments = false, critical_mach = false, kappa = None, fast = false, polars = None, karman_tsien = false, wave_drag = None, cl = None, velocity = None, load_factor = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, designs = None, trailing_legs = false, profile_drag = true, body_velocity = false, progress = None))]
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn grid<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    vary: Option<&Bound<'py, pyo3::types::PyMapping>>,
    states: Option<std::path::PathBuf>,
    case: usize,
    derivatives: bool,
    printed_moments: bool,
    critical_mach: bool,
    kappa: Option<f64>,
    fast: bool,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    wave_drag: Option<f64>,
    cl: Option<f64>,
    velocity: Option<f64>,
    load_factor: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    designs: Option<Designs>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    progress: Option<Py<PyAny>>,
) -> PyResult<Bound<'py, PyDict>> {
    use volar_cli::grid_table::{
        Columns, critical_lists, one_trim_note, polar_grid, rows, shared_names, table_states,
        vary_states,
    };
    let refuse = |e: String| PyValueError::new_err(e);
    if polars.is_none() && (karman_tsien || wave_drag.is_some()) {
        let option = if karman_tsien {
            "karman_tsien"
        } else {
            "wave_drag"
        };
        return Err(refuse(format!("{option} needs polars")));
    }
    let forces = force_options(
        (trailing_legs, profile_drag, body_velocity),
        polars.is_some(),
    )?;
    check_wave_drag(wave_drag, kappa)?;
    let kappa = critical_kappa(critical_mach, kappa)?;
    let kappa = wave_drag.unwrap_or(kappa);
    let mut axes: Vec<(String, Vec<f64>)> = Vec::new();
    // The dict's own order: its first name changes slowest.
    let items = vary.map(PyMappingMethods::items).transpose()?;
    for item in items.into_iter().flatten() {
        let (name, values): (String, Vec<f64>) = item.extract()?;
        if values.is_empty() || !values.iter().all(|v| v.is_finite()) {
            return Err(refuse(format!(
                "vary: {name} needs at least one value, each a finite number"
            )));
        }
        axes.push((name, values));
    }
    if axes.is_empty() == states.is_none() {
        return Err(refuse("give either vary or states".into()));
    }
    if fast && polars.is_some() {
        return Err(refuse("give either fast or polars".into()));
    }
    let mut model = load(py, path.clone())?;
    let targets = Overrides {
        forces,
        ..Overrides::default()
            .with_trim(
                (cl, velocity, load_factor, cg),
                [cm_zero, roll_zero, yaw_zero],
            )?
            .with_designs(designs)
    }
    .apply(&mut model, &path, &[case])?;
    let polars = polars
        .map(|side| {
            let m = &model.inner;
            let mut p = read_side(py, m, &side)?;
            p.span.karman_tsien = karman_tsien;
            if let Some(kappa) = wave_drag {
                p.span.wave_drag = Some(lock_wave_drag(m, kappa)?);
            }
            Ok::<_, PyErr>(Arc::new(p))
        })
        .transpose()?;
    let base = solved_case(py, &path, &model, case, None, &targets, polars.as_ref())?;
    let (m, point) = (&model.inner, &base.solved.point);
    let name = path.display().to_string();
    let named = (&m.case.avl, name.as_str());
    let deldes = base.setup.deldes();
    let about = (point, deldes.as_ref());
    let states = match &states {
        Some(table) => {
            side_opens(table)?;
            table_states(named, about, table).map_err(refuse)?
        }
        None => vary_states(named, about, &axes).map_err(|e| refuse(format!("vary: {e}")))?,
    };
    for text in shared_names(named, "vary", &axes) {
        warn(py, text)?;
    }
    // T3422: a grid of the one trimmed alpha.
    if let Some(note) = one_trim_note(&m.case.avl, case, &base.run.icon, &axes) {
        warn(py, note)?;
    }
    let points = &states.points;
    let (file, mesh) = (&m.case.avl, &m.mesh);
    let total = points.len();
    let results = if let Some(side) = &base.side {
        let (span, reynolds) = (&side.polars.span, &side.reynolds);
        let (results, _, clamps, ..) = with_progress(py, progress, |report| {
            let mut report = |done| report(done, total);
            polar_grid(
                file,
                mesh,
                (points, &states.deldes),
                span,
                reynolds,
                (false, forces),
                &mut report,
            )
        })?
        .map_err(|e| refuse(format!("can't solve run case {case} of {name}: {e}")))?;
        warn_clamped(py, m, case, &clamps)?;
        results
    } else {
        with_progress(py, progress, |report| {
            let mut report = |done| report(done, total);
            let how = (fast, forces);
            let deldes = |k: usize| states.deldes[k].as_slice();
            volar_aero::sweep::solve_states(file, mesh, points, &deldes, how, &mut report)
        })?
        .0
    };
    let critical = if critical_mach {
        let t = volar_cli::critical::thickness_ratios(&m.case.avl, &path)
            .map_err(|e| refuse(format!("run case {case} of {name}: {e}")))?;
        critical_lists((&m.mesh, &t), points, &results, kappa)
    } else {
        Vec::new()
    };
    let columns = Columns {
        derivatives,
        printed_moments,
        past_mcr: critical_mach,
    };
    let rows = rows(&m.case.avl, &states, &results, &critical, columns);
    let table = volar_aero::sweep::table_csv(&rows)
        .map_err(|e| e.to_string())
        .and_then(|csv| volar_aero::sweep::read_sweep_file_csv(&csv).map_err(|e| e.to_string()))
        .map_err(refuse)?;
    table_columns(py, &table)
}

/// The technology factor `kappa` of an option `critical_mach`, Korn's
/// conventional one unless given.
fn critical_kappa(critical_mach: bool, kappa: Option<f64>) -> PyResult<f64> {
    if kappa.is_some() && !critical_mach {
        return Err(PyValueError::new_err("kappa needs critical_mach=True"));
    }
    let kappa = kappa.unwrap_or(volar_aero::compress::KAPPA_CONVENTIONAL);
    if !(kappa.is_finite() && kappa > 0.0) {
        return Err(PyValueError::new_err(
            "kappa must be a finite number above zero",
        ));
    }
    Ok(kappa)
}

// T2644.
/// The run cases of the configuration at `path` as one table, a row per
/// case, ready for pandas: a dict of numpy columns with `case`, then
/// `volar.solve`'s `state` (`alpha`, `beta`, `Mach`, the rates) and
/// `totals` (`CL`, `CD`, ...) by name, and `deflection(NAME)` for each
/// control. `case=None` (the default) takes every run case, a list those
/// cases, each once in run-file order. A case that is not there or can't
/// be solved raises ValueError with the message `volar solve` prints.
/// `alpha` and `beta` (degrees), `mach` and `controls` (a dict of
/// deflections in degrees by name) set those of each case directly, as
/// `volar solve`'s options of those names.
/// `cl`, `velocity`, `load_factor`, `cm_zero`, `roll_zero` and `yaw_zero` trim
/// each case to a lift coefficient, to level flight at a speed, to a pull-up and
/// controls to zero moment, as in `volar.solve`. `cg` moves the center of gravity first.
/// `designs`, a dict of values by name, sets design variables, as `--design`
/// does.
/// `polars` names a side file of section polars: each case is solved (or
/// trimmed) with their drag and moments, as `volar solve --polars` does, and
/// a UserWarning names the strips read past a table's edge;
/// `karman_tsien=True` reads its tables with the Karman-Tsien rule, and
/// `wave_drag=KAPPA` adds Lock's wave drag, with its share of `CD` in the
/// column `cdw`.
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options (OPER's `O` menu, T, V and N), as `--trailing-legs`,
/// `--no-profile-drag` (not with `polars`) and `--body-velocity` switch them:
/// count the forces on the vortices' trailing legs too, leave out the `CDCL`
/// polars' drag, and let the bound legs see the bodies' velocity.
/// `skip=True` leaves out of a list each case that can't be trimmed, with a
/// UserWarning that says why (a ValueError when none is left).
#[pyfunction]
#[pyo3(signature = (path, case = None, *, alpha = None, beta = None, mach = None, controls = None, cl = None, velocity = None, load_factor = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, designs = None, polars = None, karman_tsien = false, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false, skip = false))]
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn solve_table<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: Option<Cases>,
    alpha: Option<f64>,
    beta: Option<f64>,
    mach: Option<f64>,
    controls: Option<std::collections::BTreeMap<String, f64>>,
    cl: Option<f64>,
    velocity: Option<f64>,
    load_factor: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    designs: Option<Designs>,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    skip: bool,
) -> PyResult<Bound<'py, PyDict>> {
    use numpy::PyArray1;
    use volar_cli::solve_json::{SolvedCase, solve_json};
    let rows = std::cell::RefCell::new((Vec::<i64>::new(), Vec::<Vec<(String, f64)>>::new()));
    let side = SideArgs::new(polars, karman_tsien, (None, wave_drag), None)?;
    let overrides = Overrides::new(alpha, beta, mach, controls)
        .with_trim(
            (cl, velocity, load_factor, cg),
            [cm_zero, roll_zero, yaw_zero],
        )?
        .with_designs(designs)
        .with_side(side)
        .with_forces((trailing_legs, profile_drag, body_velocity))?;
    of_cases(py, &path, case, (&overrides, skip), |m, case, r| {
        let solved = SolvedCase {
            case,
            title: "",
            point: &r.solved.point,
            solution: &r.solved.solution,
            steps: &[],
            deldes: &r.setup.deldes(),
            elements: false,
        };
        let v = solve_json(&m.case.avl, &m.mesh, &solved);
        // A null or a word is a number JSON can't hold.
        let number = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN);
        let mut row = Vec::new();
        for part in ["state", "totals"] {
            let part = v[part].as_object().into_iter().flatten();
            row.extend(part.map(|(name, value)| (name.clone(), number(value))));
        }
        for c in v["controls"].as_array().into_iter().flatten() {
            let name = c["name"].as_str().unwrap_or_default();
            row.push((format!("deflection({name})"), number(&c["deflection"])));
        }
        row.extend(r.cdw()?.map(|cdw| ("cdw".to_string(), cdw)));
        let mut rows = rows.borrow_mut();
        rows.0.push(case as i64);
        rows.1.push(row);
        Ok(py.None().into_bound(py))
    })?;
    let (cases, rows) = rows.into_inner();
    let d = PyDict::new(py);
    d.set_item("case", PyArray1::from_vec(py, cases))?;
    for (k, (name, _)) in rows[0].iter().enumerate() {
        let column = rows.iter().map(|row| row[k].1).collect();
        d.set_item(name, PyArray1::from_vec(py, column))?;
    }
    Ok(d)
}

/// One run case's hinge moments, as `volar hinge FILE --json --case N`
/// gives that case: the case (from 1) is trimmed from a fresh state, and
/// the dict holds `case`, `Sref`, `Cref`, the run case's `density` and
/// `velocity`, and `hinges`, one dict per control with its `name`,
/// `chinge` (AVL's coefficient about the hinge line over Sref Cref),
/// `deflection` (degrees) and `moment` (`chinge` times the dynamic
/// pressure, Sref and Cref; None where AVL prints no moment). A case that
/// is not there or can't be trimmed raises ValueError with the message
/// `volar hinge` prints.
/// `case=None` gives every run case's dict, in a list, and a list of cases
/// (`case=[1, 3]`, or a tuple or range) theirs, each once in run-file
/// order; cases of one Mach number and reference point share one setup.
/// `alpha` and `beta` (degrees), `mach` and `controls` (a dict of
/// deflections in degrees by name) set those of each case directly, as
/// `volar hinge`'s options of those names.
/// `cl`, `velocity`, `load_factor`, `cm_zero`, `roll_zero` and `yaw_zero` trim
/// each case to a lift coefficient, to level flight at a speed, to a pull-up and
/// controls to zero moment, as in `volar.solve`. `cg` moves the center of gravity first.
/// `designs`, a dict of values by name, sets design variables, as `--design`
/// does.
/// `polars` names a side file of section polars: each case is solved (or
/// trimmed) with their drag and moments, as `volar hinge --polars` does, and
/// its dict has `clamped` (a dict per strip read past a table's edge:
/// `strip` from 1, `cl`, `reynolds`, `mach`: which edge), `re_range`,
/// the strips' smallest and largest Reynolds number (None when no strip
/// has a polar), `re_range_at`, whose tables those two read (`low` and
/// `high`, each a dict of `strip`, `surface` and `sections`, from 1), and
/// `swept`, whether the side file has the `swept` line, so simple sweep
/// theory was on; a UserWarning names the clamped strips too.
/// `karman_tsien=True` (with `kappa=`) goes with `polars` as in
/// `volar.solve`, adds the same keys and gives the same warnings; so does
/// `wave_drag=KAPPA`.
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options (OPER's `O` menu, T, V and N), as `--trailing-legs`,
/// `--no-profile-drag` (not with `polars`) and `--body-velocity` switch them:
/// count the forces on the vortices' trailing legs too, leave out the `CDCL`
/// polars' drag, and let the bound legs see the bodies' velocity.
/// `skip=True` leaves out of a list each case that can't be trimmed, with a
/// UserWarning that says why (a ValueError when none is left).
#[pyfunction]
#[pyo3(signature = (path, case = Some(Cases::One(1)), *, alpha = None, beta = None, mach = None, controls = None, cl = None, velocity = None, load_factor = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, designs = None, polars = None, karman_tsien = false, kappa = None, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false, skip = false))]
#[allow(clippy::too_many_arguments)]
fn hinge_moments<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: Option<Cases>,
    alpha: Option<f64>,
    beta: Option<f64>,
    mach: Option<f64>,
    controls: Option<std::collections::BTreeMap<String, f64>>,
    cl: Option<f64>,
    velocity: Option<f64>,
    load_factor: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    designs: Option<Designs>,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    skip: bool,
) -> PyResult<Bound<'py, PyAny>> {
    use volar_cli::hinge_json::{density_velocity, hinge_json};
    let side = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
    let kappa = side.kappa;
    let overrides = Overrides::new(alpha, beta, mach, controls)
        .with_trim(
            (cl, velocity, load_factor, cg),
            [cm_zero, roll_zero, yaw_zero],
        )?
        .with_designs(designs)
        .with_side(side)
        .with_forces((trailing_legs, profile_drag, body_velocity))?;
    of_cases(py, &path, case, (&overrides, skip), |m, case, r| {
        let (c, t) = (&m.case, &r.solved);
        let air = density_velocity(&c.run, case);
        let mut value = hinge_json(&c.avl, air, case, &t.point, &t.solution);
        r.add_side(m, kappa, &mut value)?;
        json_loads(py, &value)
    })
}

/// One run case's shear force and bending moment along each surface, as
/// `volar shear FILE --json --case N` gives that case: the case (from 1)
/// is trimmed from a fresh state, and the dict holds `case`, `title`,
/// `Mach`, `alpha` and `beta` (degrees), `CL`, `Sref`, `Bref` and
/// `surfaces`, one dict per surface (images included) with its `name`,
/// `y_min`, `y_max` and `stations`: numpy columns `y` (2Y/Bref), `shear`
/// (Vz/(q Sref)) and `moment` (Mx/(q Bref Sref)) from the root to the
/// tip. `torsion=True` adds a column `torsion` (T/(q Bref Sref)), the
/// torsional moment about the elastic axis at the fraction `at` of the
/// chord (0.25 unless given), as `volar shear --torsion --at` does; it is
/// positive nose up on a wing. A case that is not there or can't be trimmed raises ValueError
/// with the message `volar shear` prints.
/// `case=None` gives every run case's dict, in a list, and a list of cases
/// (`case=[1, 3]`, or a tuple or range) theirs, each once in run-file
/// order; cases of one Mach number and reference point share one setup.
/// `alpha` and `beta` (degrees), `mach` and `controls` (a dict of
/// deflections in degrees by name) set those of each case directly, as
/// `volar shear`'s options of those names.
/// `cl`, `velocity`, `load_factor`, `cm_zero`, `roll_zero` and `yaw_zero` trim
/// each case to a lift coefficient, to level flight at a speed, to a pull-up and
/// controls to zero moment, as in `volar.solve`. `cg` moves the center of gravity first.
/// `designs`, a dict of values by name, sets design variables, as `--design`
/// does.
/// `polars` names a side file of section polars: each case is solved (or
/// trimmed) with their drag and moments, as `volar shear --polars` does, and
/// its dict has `clamped` (a dict per strip read past a table's edge:
/// `strip` from 1, `cl`, `reynolds`, `mach`: which edge), `re_range`,
/// the strips' smallest and largest Reynolds number (None when no strip
/// has a polar), `re_range_at`, whose tables those two read (`low` and
/// `high`, each a dict of `strip`, `surface` and `sections`, from 1), and
/// `swept`, whether the side file has the `swept` line, so simple sweep
/// theory was on; a UserWarning names the clamped strips too.
/// `karman_tsien=True` (with `kappa=`) goes with `polars` as in
/// `volar.solve`, adds the same keys and gives the same warnings; so does
/// `wave_drag=KAPPA`.
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options (OPER's `O` menu, T, V and N), as `--trailing-legs`,
/// `--no-profile-drag` (not with `polars`) and `--body-velocity` switch them:
/// count the forces on the vortices' trailing legs too, leave out the `CDCL`
/// polars' drag, and let the bound legs see the bodies' velocity.
/// `skip=True` leaves out of a list each case that can't be trimmed, with a
/// UserWarning that says why (a ValueError when none is left).
#[pyfunction]
#[pyo3(signature = (path, case = Some(Cases::One(1)), *, alpha = None, beta = None, mach = None, controls = None, cl = None, velocity = None, load_factor = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, designs = None, polars = None, torsion = false, at = None, karman_tsien = false, kappa = None, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false, skip = false))]
#[allow(clippy::too_many_arguments)]
fn shear<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: Option<Cases>,
    alpha: Option<f64>,
    beta: Option<f64>,
    mach: Option<f64>,
    controls: Option<std::collections::BTreeMap<String, f64>>,
    cl: Option<f64>,
    velocity: Option<f64>,
    load_factor: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    designs: Option<Designs>,
    polars: Option<std::path::PathBuf>,
    torsion: bool,
    at: Option<f64>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    skip: bool,
) -> PyResult<Bound<'py, PyAny>> {
    use numpy::PyArray1;
    use volar_cli::shear_json::shear_json;
    let at = chord_fraction(at, torsion, "torsion")?;
    let names = ["y", "shear", "moment", "torsion"];
    let names = &names[..if torsion { 4 } else { 3 }];
    let side = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
    let kappa = side.kappa;
    let overrides = Overrides::new(alpha, beta, mach, controls)
        .with_trim(
            (cl, velocity, load_factor, cg),
            [cm_zero, roll_zero, yaw_zero],
        )?
        .with_designs(designs)
        .with_side(side)
        .with_forces((trailing_legs, profile_drag, body_velocity))?;
    of_cases(py, &path, case, (&overrides, skip), |m, case, r| {
        let t = &r.solved;
        let mut value = shear_json(
            &m.case.avl,
            &m.mesh,
            case,
            &t.point,
            &t.solution,
            torsion.then_some(at),
        );
        r.add_side(m, kappa, &mut value)?;
        let mut columns = Vec::new();
        for surface in value["surfaces"].as_array_mut().into_iter().flatten() {
            let stations = surface["stations"].take();
            let d = PyDict::new(py);
            for &name in names {
                // A null is a number JSON can't hold: NaN in the array.
                let column = stations.as_array().into_iter().flatten();
                let column = column.map(|s| s[name].as_f64().unwrap_or(f64::NAN));
                d.set_item(name, PyArray1::from_vec(py, column.collect()))?;
            }
            columns.push(d);
        }
        let loaded = json_loads(py, &value)?;
        for (surface, d) in loaded.get_item("surfaces")?.try_iter()?.zip(columns) {
            surface?.set_item("stations", d)?;
        }
        Ok(loaded)
    })
}

/// The loads of one run case, as `volar loads FILE --json --case N` gives
/// them, for a structural model: the case (from 1) is solved (or trimmed
/// from a fresh state), and the dict holds `case`, `q` (the dynamic
/// pressure the forces are multiplied by) and one entry per load in numpy
/// columns: `kind` ("surface", "viscous", "body" or "couple"), `surface_or_body`,
/// `strip_or_segment` and `vortex` (from 0; -1 for a load that is not a
/// vortex's), `point` and `force` (N, 3) in geometry axes. A case that is
/// not there or can't be trimmed raises ValueError with the message
/// `volar loads` prints.
/// `case=None` gives every run case's dict, in a list, and a list of cases
/// (`case=[1, 3]`, or a tuple or range) theirs, each once in run-file
/// order; cases of one Mach number and reference point share one setup.
/// `alpha` and `beta` (degrees), `mach` and `controls` (a dict of
/// deflections in degrees by name) set those of each case directly, as
/// `volar loads`' options of those names.
/// `cl`, `velocity`, `load_factor`, `cm_zero`, `roll_zero` and `yaw_zero` trim
/// each case to a lift coefficient, to level flight at a speed, to a pull-up and
/// controls to zero moment, as in `volar.solve`. `cg` moves the center of gravity first.
/// `designs`, a dict of values by name, sets design variables, as `--design`
/// does.
/// `polars` names a side file of section polars: the case is solved (or
/// trimmed) with them and the viscous loads hold their drag, as `volar
/// loads --polars` does; with `couples=True` a "couple" entry per strip
/// follows, its section moment in the force column.
/// `per_strip=True` sums the loads strip by strip for a beam model, as
/// `volar loads --per-strip` does: one "strip" entry per strip with its
/// `force` and its `moment` (N, 3) about `point`, the fraction `at` of the
/// strip's chord (0.25 unless given), the couples in the moment; then the "body" entries with a zero
/// moment. The dict then has no `vortex`.
/// With `polars` the dict has `clamped` too, a dict per strip read past a
/// table's edge (`strip` from 1, `cl`, `reynolds`, `mach`: which edge),
/// named in a UserWarning too, and `re_range`, `re_range_at` and `swept`
/// (the strips' smallest and largest Reynolds number, whose tables they
/// read, and whether simple sweep theory was on, as `volar.solve` gives
/// them).
/// `karman_tsien=True` (with `kappa=`) goes with `polars` as in
/// `volar.solve`, adds the same keys and gives the same warnings; so does
/// `wave_drag=KAPPA`.
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options (OPER's `O` menu, T, V and N), as `--trailing-legs`,
/// `--no-profile-drag` (not with `polars`) and `--body-velocity` switch them:
/// count the forces on the vortices' trailing legs too, leave out the `CDCL`
/// polars' drag, and let the bound legs see the bodies' velocity.
/// `skip=True` leaves out of a list each case that can't be trimmed, with a
/// UserWarning that says why (a ValueError when none is left).
#[pyfunction]
#[pyo3(signature = (path, case = Some(Cases::One(1)), *, q = 1.0, alpha = None, beta = None, mach = None, controls = None, cl = None, velocity = None, load_factor = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, designs = None, polars = None, couples = false, per_strip = false, at = None, karman_tsien = false, kappa = None, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false, skip = false))]
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn loads<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: Option<Cases>,
    q: f64,
    alpha: Option<f64>,
    beta: Option<f64>,
    mach: Option<f64>,
    controls: Option<std::collections::BTreeMap<String, f64>>,
    cl: Option<f64>,
    velocity: Option<f64>,
    load_factor: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    designs: Option<Designs>,
    polars: Option<std::path::PathBuf>,
    couples: bool,
    per_strip: bool,
    at: Option<f64>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    skip: bool,
) -> PyResult<Bound<'py, PyAny>> {
    use numpy::{PyArray1, PyArray2};
    use volar_aero::loads::{Load, strip_loads};
    if !(q.is_finite() && q >= 0.0) {
        return Err(PyValueError::new_err(
            "q must be a finite number of zero or more",
        ));
    }
    if couples && polars.is_none() {
        return Err(PyValueError::new_err("couples needs polars"));
    }
    let at = chord_fraction(at, per_strip, "per_strip")?;
    let side = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
    let kappa = side.kappa;
    let overrides = Overrides::new(alpha, beta, mach, controls)
        .with_trim(
            (cl, velocity, load_factor, cg),
            [cm_zero, roll_zero, yaw_zero],
        )?
        .with_designs(designs)
        .with_side(side)
        .with_forces((trailing_legs, profile_drag, body_velocity))?;
    of_cases(py, &path, case, (&overrides, skip), |m, case, r| {
        let (prepared, point) = (&r.setup.prepared, &r.solved.point);
        let deldes = r.setup.deldes();
        let found = match &r.side {
            None => prepared
                .loads(&m.mesh, point, &deldes)
                .map_err(|e| e.to_string()),
            Some(side) => {
                let (file, mesh, span) = (&m.case.avl, &m.mesh, &side.polars.span);
                let reynolds = &side.reynolds;
                polar_loads(
                    prepared, file, mesh, point, &deldes, span, reynolds, couples,
                )
                .map_err(|e| e.to_string())
            }
        };
        let found = found.map_err(|e| {
            let name = path.display();
            PyValueError::new_err(format!(
                "can't compute the loads of run case {case} of {name}: {e}"
            ))
        })?;
        // Times q first, as the program does.
        let times = |v: Vec3| Vec3::new(q * v.x, q * v.y, q * v.z);
        let mut found = found;
        for load in &mut found {
            match load {
                Load::Surface(l) => l.force = times(l.force),
                Load::Viscous(l) => l.force = times(l.force),
                Load::Body(l) => l.force = times(l.force),
                // Only the section polars give couples.
                Load::Couple(l) => l.moment = times(l.moment),
            }
        }
        let mut kinds = Vec::with_capacity(found.len());
        let mut index = [const { Vec::<i64>::new() }; 3];
        let (mut points, mut forces) = (Vec::new(), Vec::new());
        let mut add =
            |kind: &'static str, at: [usize; 2], vortex: i64, point: Vec3, force: Vec3| {
                kinds.push(kind);
                for (column, value) in index.iter_mut().zip([at[0] as i64, at[1] as i64, vortex]) {
                    column.push(value);
                }
                points.push(vec![point.x, point.y, point.z]);
                forces.push(vec![force.x, force.y, force.z]);
            };
        let mut moments = Vec::new();
        if per_strip {
            for s in strip_loads(&m.mesh, &found, at) {
                add("strip", [s.surface, s.strip], -1, s.point, s.force);
                moments.push(vec![s.moment.x, s.moment.y, s.moment.z]);
            }
        }
        for load in &found {
            match load {
                Load::Body(l) => {
                    add("body", [l.body, l.segment], -1, l.point, l.force);
                    moments.push(vec![0.0; 3]);
                }
                // Already in its strip's sum.
                _ if per_strip => {}
                Load::Surface(l) => {
                    let vortex = l.vortex as i64;
                    add("surface", [l.surface, l.strip], vortex, l.point, l.force);
                }
                Load::Viscous(l) => add("viscous", [l.surface, l.strip], -1, l.point, l.force),
                Load::Couple(l) => add("couple", [l.surface, l.strip], -1, l.point, l.moment),
            }
        }
        let rows = |v: &[Vec<f64>]| {
            PyArray2::from_vec2(py, v).map_err(|e| PyValueError::new_err(e.to_string()))
        };
        let d = PyDict::new(py);
        d.set_item("case", case)?;
        d.set_item("q", q)?;
        d.set_item("kind", py.import("numpy")?.call_method1("array", (kinds,))?)?;
        for (name, column) in ["surface_or_body", "strip_or_segment", "vortex"]
            .into_iter()
            .zip(index)
        {
            if !(per_strip && name == "vortex") {
                d.set_item(name, PyArray1::from_vec(py, column))?;
            }
        }
        d.set_item("point", rows(&points)?)?;
        d.set_item("force", rows(&forces)?)?;
        if per_strip {
            d.set_item("moment", rows(&moments)?)?;
        }
        let mut side = serde_json::json!({});
        r.add_side(m, kappa, &mut side)?;
        for (key, v) in side.as_object().into_iter().flatten() {
            d.set_item(key, json_loads(py, v)?)?;
        }
        Ok(d.into_any())
    })
}

/// The derivative listing `axes=` names.
fn derivative_axes(axes: &str) -> PyResult<volar_cli::derivs_json::Derivs> {
    use volar_cli::derivs_json::Derivs;
    match axes {
        "stability" => Ok(Derivs::Stability),
        "mixed" => Ok(Derivs::Mixed),
        "body" => Ok(Derivs::Body),
        _ => Err(PyValueError::new_err(format!(
            "axes must be \"stability\", \"mixed\" or \"body\", not {axes:?}"
        ))),
    }
}

/// One run case's stability and control derivatives, as `volar derivs FILE
/// --json --case N` gives that case: the case (from 1) is trimmed from a
/// fresh state, and the dict holds `case`, `listing`, `derivatives` (AVL's
/// names, `CLa` to `Cnr`), one dict per control in `controls` and per
/// design variable in `designs` (each with its `name`), `neutral_point`
/// (Xnp) and `spiral` (Clb Cnr / Clr Cnb), None where AVL prints neither.
/// `static_margin` is how far the center of gravity is ahead of the neutral
/// point, over Cref: negative where the airplane is unstable in pitch.
/// `axes` picks AVL's listing: "stability" (ST), "mixed" (SM: stability
/// axis forces, body axis moments) or "body" (SB: `CXu` to `Cnr`, no
/// neutral point or spiral ratio). A case that is not there or can't be
/// trimmed raises ValueError with the message `volar derivs` prints.
/// `case=None` gives every run case's dict, in a list, and a list of cases
/// (`case=[1, 3]`, or a tuple or range) theirs, each once in run-file
/// order; cases of one Mach number and reference point share one setup.
/// `alpha` and `beta` (degrees), `mach` and `controls` (a dict of
/// deflections in degrees by name) set those of each case directly, as
/// `volar derivs`'s options of those names.
/// `cl`, `velocity`, `load_factor`, `cm_zero`, `roll_zero` and `yaw_zero` trim
/// each case to a lift coefficient, to level flight at a speed, to a pull-up and
/// controls to zero moment, as in `volar.solve`. `cg` moves the center of gravity first.
/// `static_margin=10` instead puts it where the case's own trim has that
/// margin, in percent of Cref ahead of its neutral point, as `volar derivs
/// --static-margin` does; each run case gets its own place.
/// `designs`, a dict of values by name, sets design variables, as `--design`
/// does.
/// `by_surface=True` adds `by_surface`, a list of dicts: what each surface (with its
/// mirror image) and then each body adds to them: its `name`, its `kind`
/// ("surface" or "body") and its share of `derivatives`, `controls` and
/// `designs`, and `neutral_point_without`, the neutral point that is left
/// without its lift and moment slopes, as `volar derivs --by-surface` does
/// (not with `axes="body"`).
/// `per_g=True` adds `per_g`, a dict of what one g more in a pull-up asks for at the
/// run case's speed and weight: `CL` and `pitch_rate` (`qc/2V`), how much more of
/// each, `controls`, a dict per control of its `name` and the `deflection` and
/// `alpha` in degrees that give it (None for one that turns next to no pitching
/// moment), and `maneuver_point`, the x of the center of gravity where a pull-up
/// needs no deflection, with `maneuver_margin`, how far the case's own is ahead
/// of it, over Cref, as `volar derivs --per-g` does (not with `axes="body"`). A
/// case without a speed or a weight, and a model without a run file, raise
/// ValueError. `per_g=V`, a number, takes the speed V instead of the run case's, for
/// a state given by hand (`volar derivs --per-g=V`); it can't go with `velocity` or
/// `load_factor`, whose speed `per_g=True` takes.
/// `wake_cores=True` adds `wake_cores`, a dict: `pairs`, a list of the surfaces
/// that the vortex cores of another one's wake reach (`upstream`,
/// `downstream`, `height`, `radius`), and the `neutral_point` and
/// `static_margin` of the case solved without cores, None where there are no
/// such surfaces, as `volar derivs --wake-cores` does (not with `axes="body"`).
/// `trefftz_slopes=True`, for a file with both symmetry planes on, adds
/// `trefftz_slopes`, a dict: `controls` and `designs`, each a list of dicts of
/// `name`, `CDff` and `e`, the slopes of the two as they change, which AVL's
/// listing (and so the case's own `controls` and `designs`) has wrong there, as
/// `volar derivs --trefftz-slopes` does (not with `axes="body"`); a file with one
/// plane or none, whose own slopes are right, raises ValueError.
/// `polars` names a side file of section polars: each case is solved (or
/// trimmed) with their drag and moments, as `volar derivs --polars` does, and
/// its dict has `clamped` (a dict per strip read past a table's edge:
/// `strip` from 1, `cl`, `reynolds`, `mach`: which edge), `re_range`,
/// the strips' smallest and largest Reynolds number (None when no strip
/// has a polar), `re_range_at`, whose tables those two read (`low` and
/// `high`, each a dict of `strip`, `surface` and `sections`, from 1), and
/// `swept`, whether the side file has the `swept` line, so simple sweep
/// theory was on; a UserWarning names the clamped strips too.
/// `karman_tsien=True` (with `kappa=`) goes with `polars` as in
/// `volar.solve`, adds the same keys and gives the same warnings; so does
/// `wave_drag=KAPPA`.
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options (OPER's `O` menu, T, V and N), as `--trailing-legs`,
/// `--no-profile-drag` (not with `polars`) and `--body-velocity` switch them:
/// count the forces on the vortices' trailing legs too, leave out the `CDCL`
/// polars' drag, and let the bound legs see the bodies' velocity.
/// `skip=True` leaves out of a list each case that can't be trimmed, with a
/// UserWarning that says why (a ValueError when none is left).
#[pyfunction]
#[pyo3(signature = (path, case = Some(Cases::One(1)), *, axes = "stability", by_surface = false, per_g = PullUps::No, wake_cores = false, trefftz_slopes = false, alpha = None, beta = None, mach = None, controls = None, cl = None, velocity = None, load_factor = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, static_margin = None, designs = None, polars = None, karman_tsien = false, kappa = None, wave_drag = None, trailing_legs = false, profile_drag = true, body_velocity = false, skip = false))]
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn derivatives<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: Option<Cases>,
    axes: &str,
    by_surface: bool,
    per_g: PullUps,
    wake_cores: bool,
    trefftz_slopes: bool,
    alpha: Option<f64>,
    beta: Option<f64>,
    mach: Option<f64>,
    controls: Option<std::collections::BTreeMap<String, f64>>,
    cl: Option<f64>,
    velocity: Option<f64>,
    load_factor: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    static_margin: Option<f64>,
    designs: Option<Designs>,
    polars: Option<std::path::PathBuf>,
    karman_tsien: bool,
    kappa: Option<f64>,
    wave_drag: Option<f64>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    skip: bool,
) -> PyResult<Bound<'py, PyAny>> {
    use volar_cli::derivs_json::derivs_json;
    let kind = derivative_axes(axes)?;
    for (name, given) in [
        ("by_surface", by_surface),
        ("per_g", per_g != PullUps::No),
        ("wake_cores", wake_cores),
        ("trefftz_slopes", trefftz_slopes),
    ] {
        if given && kind == volar_cli::derivs_json::Derivs::Body {
            let text = format!("{name} can't go with axes=\"body\"");
            return Err(PyValueError::new_err(text));
        }
    }
    if per_g.speed().is_some_and(|v| !v.is_finite() || v <= 0.0) {
        return Err(PyValueError::new_err(
            "per_g must be True, False or a speed: a finite number above zero",
        ));
    }
    let level = (velocity.map(|_| "velocity")).or(load_factor.map(|_| "load_factor"));
    if let (Some(v), Some(option)) = (per_g.speed(), level) {
        return Err(PyValueError::new_err(format!(
            "per_g={v} gives a speed for a state given by hand; with {option} per_g=True takes the \
             speed of the trim"
        )));
    }
    let side = SideArgs::new(polars, karman_tsien, (kappa, wave_drag), None)?;
    let kappa = side.kappa;
    let overrides = Overrides::new(alpha, beta, mach, controls)
        .with_trim(
            (cl, velocity, load_factor, cg),
            [cm_zero, roll_zero, yaw_zero],
        )?
        .with_margin(static_margin)?
        .with_designs(designs)
        .with_side(side)
        .with_forces((trailing_legs, profile_drag, body_velocity))?;
    let overrides = Overrides { per_g, ..overrides };
    of_cases(py, &path, case, (&overrides, skip), |m, case, r| {
        let t = &r.solved;
        let file = &m.case.avl;
        let mut value = derivs_json(file, kind, case, &t.point, &t.solution);
        if by_surface {
            use volar_cli::by_surface::{json, parts};
            let parts = parts(file, &m.mesh, kind, &t.point, &t.solution);
            value["by_surface"] = json(file, &parts);
        }
        if per_g != PullUps::No
            && let RunFile::Read { tables, .. } = &m.case.run
        {
            use volar_aero::pull_up::Pull;
            let mass = volar_io::run::mass::MassValues::from_file(m.case.mass.as_ref());
            let own = pull_up_of(tables, case, &mass, per_g);
            let pull = Pull::new(&own, &file.header);
            let found = volar_aero::pull_up::per_g(&file.header, &t.point, &t.solution, pull);
            value["per_g"] = volar_cli::per_g::json(file, &found);
        }
        if wake_cores {
            value["wake_cores"] = r.wake_cores(py, &path, m, case)?;
        }
        if trefftz_slopes {
            value["trefftz_slopes"] = r.trefftz_slopes(&path, m, case)?;
        }
        r.add_side(m, kappa, &mut value)?;
        json_loads(py, &value)
    })
}

/// `state` of a dict: the solved angles in degrees and the Mach number.
fn state_dict<'py>(py: Python<'py>, p: &OperatingPoint) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    let degrees = |a: f64| a / (std::f64::consts::PI / 180.0);
    d.set_item("alpha", degrees(p.alpha))?;
    d.set_item("beta", degrees(p.beta))?;
    d.set_item("Mach", p.mach)?;
    Ok(d)
}

/// The flow's velocity at points off the configuration, as `volar survey`
/// and AVL's OB menu give it: the case (from 1) is solved (or trimmed from
/// a fresh state) once, and `points` is an array of x, y, z in its last
/// axis, of any shape before it: `(N, 3)`, or `(ny, nz, 3)` for a plane
/// across the wake. The dict holds `case`, `state` (the solved `alpha` and
/// `beta` in degrees and `Mach`) and numpy arrays of the points' shape:
/// `velocity` (x, y, z in geometry axes over the freestream speed, in the
/// last axis), `speed` (its size), `mach`, the flow angles `alpha_deg` and
/// `beta_deg`, and `cp0`, the incompressible pressure coefficient
/// `1 - speed**2`. The velocity is that of the air in axes that do not turn
/// with a rolling or pitching aircraft, as in AVL. A case that is not there
/// or can't be trimmed raises ValueError with the message `volar survey`
/// prints.
/// `case=None` gives every run case's dict, in a list, and a list of cases
/// (`case=[1, 3]`, or a tuple or range) theirs, each once in run-file
/// order; cases of one Mach number and reference point share one setup.
/// `alpha` and `beta` (degrees), `mach` and `controls` (a dict of
/// deflections in degrees by name) set those of each case directly, as
/// `volar survey`'s options of those names.
/// `cl`, `velocity`, `load_factor`, `cm_zero`, `roll_zero` and `yaw_zero` trim
/// each case to a lift coefficient, to level flight at a speed, to a pull-up and
/// controls to zero moment, as in `volar.solve`. `cg` moves the center of gravity first.
/// `designs`, a dict of values by name, sets design variables, as `--design`
/// does.
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options, as in `volar.solve`: the flow at given angles is the
/// same with them, the angles and deflections of a trimmed case are not.
/// `skip=True` leaves out of a list each case that can't be trimmed, with a
/// UserWarning that says why (a ValueError when none is left).
#[pyfunction]
#[pyo3(signature = (path, points, case = Some(Cases::One(1)), *, alpha = None, beta = None, mach = None, controls = None, cl = None, velocity = None, load_factor = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, designs = None, trailing_legs = false, profile_drag = true, body_velocity = false, skip = false))]
#[allow(clippy::too_many_arguments)]
fn survey<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    points: &Bound<'py, PyAny>,
    case: Option<Cases>,
    alpha: Option<f64>,
    beta: Option<f64>,
    mach: Option<f64>,
    controls: Option<std::collections::BTreeMap<String, f64>>,
    cl: Option<f64>,
    velocity: Option<f64>,
    load_factor: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    designs: Option<Designs>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    skip: bool,
) -> PyResult<Bound<'py, PyAny>> {
    use numpy::{PyArray1, PyArrayMethods};
    let np = py.import("numpy")?;
    let points = np.call_method1("asarray", (points, "float64"))?;
    let shape: Vec<usize> = points.getattr("shape")?.extract()?;
    if shape.last() != Some(&3) {
        return Err(PyValueError::new_err(
            "points needs x, y and z in its last axis",
        ));
    }
    let flat = points.call_method1("reshape", (-1,))?;
    let flat = flat.cast_into::<PyArray1<f64>>()?.to_vec()?;
    if !flat.iter().all(|x| x.is_finite()) {
        return Err(PyValueError::new_err("points must be finite"));
    }
    let at: Vec<Vec3> = flat
        .chunks_exact(3)
        .map(|p| Vec3::new(p[0], p[1], p[2]))
        .collect();
    let overrides = Overrides::new(alpha, beta, mach, controls)
        .with_trim(
            (cl, velocity, load_factor, cg),
            [cm_zero, roll_zero, yaw_zero],
        )?
        .with_designs(designs)
        .with_forces((trailing_legs, profile_drag, body_velocity))?;
    of_cases(py, &path, case, (&overrides, skip), |m, case, r| {
        let (prepared, point) = (&r.setup.prepared, &r.solved.point);
        let deldes = r.setup.deldes();
        let v = volar_cli::survey::velocities(prepared, &m.case.avl, &m.mesh, point, &deldes, &at);
        let v = v.map_err(|e| {
            let name = path.display();
            PyValueError::new_err(format!(
                "can't compute the flow survey of run case {case} of {name}: {e}"
            ))
        })?;
        let rows: Vec<[f64; 11]> = at
            .iter()
            .zip(&v)
            .map(|(p, v)| volar_aero::offbody::survey_row(point.mach, *p, v))
            .collect();
        let d = PyDict::new(py);
        d.set_item("case", case)?;
        d.set_item("state", state_dict(py, point)?)?;
        let velocity = rows.iter().flat_map(|r| r[3..6].to_vec()).collect();
        let velocity = PyArray1::<f64>::from_vec(py, velocity);
        d.set_item("velocity", velocity.call_method1("reshape", (&shape,))?)?;
        let names = ["speed", "mach", "alpha_deg", "beta_deg", "cp0"];
        for (k, name) in names.into_iter().enumerate() {
            let column = PyArray1::from_vec(py, rows.iter().map(|r| r[6 + k]).collect());
            let lead = pyo3::types::PyTuple::new(py, &shape[..shape.len() - 1])?;
            d.set_item(name, column.call_method1("reshape", (lead,))?)?;
        }
        Ok(d.into_any())
    })
}

/// The pressure coefficients on the wing's real lower and upper surface, as
/// `volar pressures` and AVL's CPOM find them: half of each vortex element's
/// load on either side and the pressure from the airfoil's thickness (AVL's
/// file has the two sides swapped, this has not). The case (from 1) is
/// solved (or trimmed from a fresh state), and the dict holds `case`,
/// `state` (the solved `alpha` and `beta` in degrees and `Mach`),
/// `surfaces` (their names) and one entry per vortex element in numpy
/// columns, in the order of `volar.loads`: `surface`, `strip` and `vortex`
/// (from 0), `point_lower` and `point_upper` (N, 3), the element's centre on
/// each side in geometry axes, and `cp_lower` and `cp_upper`. A case that is
/// not there or can't be trimmed, or a surface built from a part of its
/// airfoils' x range, raises ValueError with the message `volar pressures`
/// prints. Strips whose outline has no numbers (NaN, as AVL gives them) are
/// named in a UserWarning.
/// `case=None` gives every run case's dict, in a list, and a list of cases
/// (`case=[1, 3]`, or a tuple or range) theirs, each once in run-file
/// order; cases of one Mach number and reference point share one setup.
/// `alpha` and `beta` (degrees), `mach` and `controls` (a dict of
/// deflections in degrees by name) set those of each case directly, as
/// `volar pressures`' options of those names.
/// `cl`, `velocity`, `load_factor`, `cm_zero`, `roll_zero` and `yaw_zero` trim
/// each case to a lift coefficient, to level flight at a speed, to a pull-up and
/// controls to zero moment, as in `volar.solve`. `cg` moves the center of gravity first.
/// `designs`, a dict of values by name, sets design variables, as `--design`
/// does.
/// `trailing_legs=True`, `profile_drag=False` and `body_velocity=True` are
/// AVL's force options, as in `volar.solve`: at given angles only
/// `body_velocity` changes the pressures, and all three can move the angles
/// and deflections of a trimmed case.
/// `skip=True` leaves out of a list each case that can't be trimmed, with a
/// UserWarning that says why (a ValueError when none is left).
#[pyfunction]
#[pyo3(signature = (path, case = Some(Cases::One(1)), *, alpha = None, beta = None, mach = None, controls = None, cl = None, velocity = None, load_factor = None, cm_zero = None, roll_zero = None, yaw_zero = None, cg = None, designs = None, trailing_legs = false, profile_drag = true, body_velocity = false, skip = false))]
#[allow(clippy::too_many_arguments)]
fn pressures<'py>(
    py: Python<'py>,
    path: std::path::PathBuf,
    case: Option<Cases>,
    alpha: Option<f64>,
    beta: Option<f64>,
    mach: Option<f64>,
    controls: Option<std::collections::BTreeMap<String, f64>>,
    cl: Option<f64>,
    velocity: Option<f64>,
    load_factor: Option<f64>,
    cm_zero: Option<Names>,
    roll_zero: Option<Names>,
    yaw_zero: Option<Names>,
    cg: Option<f64>,
    designs: Option<Designs>,
    trailing_legs: bool,
    profile_drag: bool,
    body_velocity: bool,
    skip: bool,
) -> PyResult<Bound<'py, PyAny>> {
    use numpy::PyArray1;
    let overrides = Overrides::new(alpha, beta, mach, controls)
        .with_trim(
            (cl, velocity, load_factor, cg),
            [cm_zero, roll_zero, yaw_zero],
        )?
        .with_designs(designs)
        .with_forces((trailing_legs, profile_drag, body_velocity))?;
    of_cases(py, &path, case, (&overrides, skip), |m, case, r| {
        let surfaces =
            volar_aero::oml::oml_surfaces(&m.mesh, &r.solved.solution.dcp).map_err(|_| {
                let name = path.display().to_string();
                PyValueError::new_err(volar_cli::survey::no_pressures(&name, &m.mesh))
            })?;
        if let Some(note) = volar_cli::survey::nan_note(&m.case.avl, &m.mesh, &surfaces) {
            let name = m.case.avl_path.display();
            warn(py, format!("run case {case} of {name}: {note}"))?;
        }
        let mut rows: Vec<([usize; 3], [f64; 8])> = Vec::with_capacity(m.mesh.vortices.len());
        for (k, s) in surfaces.iter().enumerate() {
            let ids = s.ids.iter().zip(&s.elements);
            rows.extend(ids.map(|(i, e)| ([k, i[0], i[1]], *e)));
        }
        rows.sort_by_key(|r| r.0[2]);
        let d = PyDict::new(py);
        d.set_item("case", case)?;
        d.set_item("state", state_dict(py, &r.solved.point)?)?;
        let names: Vec<&str> = surfaces.iter().map(|s| s.name.trim()).collect();
        d.set_item("surfaces", names)?;
        for (k, name) in ["surface", "strip", "vortex"].into_iter().enumerate() {
            let column = rows.iter().map(|r| r.0[k] as i64).collect();
            d.set_item(name, PyArray1::from_vec(py, column))?;
        }
        for (side, name) in ["point_lower", "point_upper"].into_iter().enumerate() {
            let point = rows.iter().flat_map(|r| [0, 2, 4].map(|c| r.1[c + side]));
            let point = PyArray1::from_vec(py, point.collect());
            d.set_item(name, point.call_method1("reshape", ((-1, 3),))?)?;
        }
        for (side, name) in ["cp_lower", "cp_upper"].into_iter().enumerate() {
            let cp = rows.iter().map(|r| r.1[6 + side]).collect();
            d.set_item(name, PyArray1::from_vec(py, cp))?;
        }
        Ok(d.into_any())
    })
}

#[pymodule]
fn volar(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(load, m)?)?;
    m.add_function(wrap_pyfunction!(sweep_csv, m)?)?;
    m.add_function(wrap_pyfunction!(sweep, m)?)?;
    m.add_function(wrap_pyfunction!(sweep_points, m)?)?;
    m.add_function(wrap_pyfunction!(sweep_models, m)?)?;
    m.add_function(wrap_pyfunction!(track_modes, m)?)?;
    m.add_function(wrap_pyfunction!(check, m)?)?;
    m.add_function(wrap_pyfunction!(check_sweep, m)?)?;
    m.add_function(wrap_pyfunction!(mass, m)?)?;
    m.add_function(wrap_pyfunction!(modes, m)?)?;
    m.add_function(wrap_pyfunction!(response, m)?)?;
    m.add_function(wrap_pyfunction!(frequency_response, m)?)?;
    m.add_function(wrap_pyfunction!(frequency_summary, m)?)?;
    m.add_function(wrap_pyfunction!(loop_margins, m)?)?;
    m.add_function(wrap_pyfunction!(locus, m)?)?;
    m.add_function(wrap_pyfunction!(derivatives, m)?)?;
    m.add_function(wrap_pyfunction!(solve, m)?)?;
    m.add_function(wrap_pyfunction!(solve_table, m)?)?;
    m.add_function(wrap_pyfunction!(compare, m)?)?;
    m.add_function(wrap_pyfunction!(compare_tables, m)?)?;
    m.add_function(wrap_pyfunction!(grid, m)?)?;
    m.add_function(wrap_pyfunction!(hinge_moments, m)?)?;
    m.add_function(wrap_pyfunction!(shear, m)?)?;
    m.add_function(wrap_pyfunction!(loads, m)?)?;
    m.add_function(wrap_pyfunction!(survey, m)?)?;
    m.add_function(wrap_pyfunction!(pressures, m)?)?;
    m.add_function(wrap_pyfunction!(sensitivities, m)?)?;
    m.add_function(wrap_pyfunction!(strip_polars, m)?)?;
    m.add_function(wrap_pyfunction!(stall_polar, m)?)?;
    m.add_function(wrap_pyfunction!(sweep_summary, m)?)?;
    m.add_function(wrap_pyfunction!(sweep_best, m)?)?;
    m.add_function(wrap_pyfunction!(sweep_first, m)?)?;
    m.add_function(wrap_pyfunction!(write_csv, m)?)?;
    m.add_function(wrap_pyfunction!(write_eig, m)?)?;
    m.add_function(wrap_pyfunction!(read_csv, m)?)?;
    m.add_function(wrap_pyfunction!(rerun_failed, m)?)?;
    m.add_function(wrap_pyfunction!(failed_parameters, m)?)?;
    m.add_class::<Model>()?;
    m.add_class::<Prepared>()?;
    // T3261: as `pip show volar` tells it.
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add("OUTPUTS", OUTPUTS.to_vec())?;
    // T1894: the run-case names a sweep parameter may set (besides the
    // model's controls, design variables and model paths).
    m.add("RUN_CASE_NAMES", volar_aero::sweep::RUN_CASE_NAMES.to_vec())?;
    // T1895: the sweep's mode columns (`MODE.QUANTITY`).
    m.add("MODE_COLUMNS", volar_aero::sweep::MODE_COLUMNS.to_vec())?;
    // T2598: the roll and yaw moment columns with AVL's printed signs.
    m.add(
        "PRINTED_MOMENTS",
        volar_aero::sweep::PRINTED_MOMENTS.to_vec(),
    )?;
    // T1987: what each level number means.
    let levels = PyDict::new(m.py());
    for (k, w) in volar_aero::sweep::LEVEL_WORDS.iter().enumerate() {
        levels.set_item(k + 1, *w)?;
    }
    m.add("LEVELS", levels)?;
    // T1992: the MIL-F-8785C requirement each named mode's level is judged by.
    let reqs = PyDict::new(m.py());
    for (key, name) in [
        ("short_period", volar_dyn::ModeName::ShortPeriod),
        ("phugoid", volar_dyn::ModeName::Phugoid),
        ("dutch_roll", volar_dyn::ModeName::DutchRoll),
        ("roll", volar_dyn::ModeName::Roll),
        ("spiral", volar_dyn::ModeName::Spiral),
        ("roll_spiral", volar_dyn::ModeName::RollSpiral),
    ] {
        reqs.set_item(key, volar_dyn::hq::requirement(name))?;
    }
    m.add("REQUIREMENTS", reqs)?;
    Ok(())
}
