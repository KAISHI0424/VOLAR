//! The validation runner (T1048, improvement plan V2): solves every case
//! of `reference/theory/validation/` ([`volar_io::validation`]) and writes
//! the page `docs/theory/validation.md`. A VOLAR addition, not in AVL.
//!
//! Each case is solved at its angles of attack (other state values zero,
//! controls at zero, Mach from the `.avl` file, reference point and
//! lengths from its header). From the first two angles: `CLa` and `Cma`
//! (per radian, the moment about the header's reference point), `Xnp =
//! Xref - Cref Cma / CLa`; at the last angle `e`, the Trefftz-plane span
//! efficiency; at the first angle `Cmq+Cmad`, the pitch damping that a
//! model oscillating in a tunnel shows (per `q c/2V`). "AVL mode" is the
//! default solve; "improved mode" (T1600) adds the improved models a case's
//! `options` ask for: AVL has no `Cmad`, so there `Cmq+Cmad` is its `Cmq`.
//!
//! A computed case, whose expected numbers are another method's converged
//! ones, is also solved at half and twice its vortex counts (T3431).

use std::path::Path;

use volar_io::avl::AvlFile;
use volar_io::validation::{Improvement, Kind, ValidationCase, parse_case};

use crate::convergence::doubled;
use crate::exec::{OperatingPoint, Prepared, Solution, solve};
use crate::sfforc::{ForceOptions, NearField};

/// One checked quantity of a case.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// The quantity's name.
    pub quantity: String,
    /// The expected value.
    pub expected: f64,
    /// The relative band.
    pub band: f64,
    /// VOLAR's value in AVL mode.
    pub avl_mode: f64,
    /// VOLAR's value with the case's options, where it has any.
    pub improved: Option<f64>,
}

impl Outcome {
    /// The relative deviation of `value` from the expected value.
    fn off(&self, value: f64) -> f64 {
        (value - self.expected) / self.expected.abs()
    }

    /// The relative deviation of AVL mode from the expected value.
    #[must_use]
    pub fn deviation(&self) -> f64 {
        self.off(self.avl_mode)
    }

    /// The relative deviation of the improved mode, where the case has one.
    #[must_use]
    pub fn improved_deviation(&self) -> Option<f64> {
        self.improved.map(|v| self.off(v))
    }

    /// Whether the deviation lies inside the band: the improved mode's
    /// where the case has one, since that is the answer the case is about.
    #[must_use]
    pub fn within(&self) -> bool {
        self.improved_deviation()
            .unwrap_or_else(|| self.deviation())
            .abs()
            <= self.band
    }
}

/// A case file's results.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseResult {
    /// The file name (without folder).
    pub file: String,
    /// The parsed case.
    pub case: ValidationCase,
    /// One per `[[expect]]`, in file order.
    pub outcomes: Vec<Outcome>,
    /// T3431: a computed case's meshes, half its vortex counts, its own and
    /// twice them: how many vortices each has (the images' too), and each of
    /// `outcomes`' quantities in AVL mode. Empty for the other kinds.
    pub meshes: Vec<(usize, Vec<f64>)>,
    /// T3435: the same at each of the case's `chordwise` counts.
    pub chordwise: Vec<(usize, Vec<f64>)>,
}

/// `file` with `n` vortices along the chord of every surface.
fn with_chord_count(file: &AvlFile, n: i32) -> AvlFile {
    let mut f = file.clone();
    for s in &mut f.surfaces {
        s.n_chord = n;
    }
    f
}

/// `file` at half its vortex counts; `None` when one is odd.
fn halved(file: &AvlFile) -> Option<AvlFile> {
    let mut f = file.clone();
    let counts = f.surfaces.iter_mut().flat_map(|s| {
        let spans = s.span.iter_mut();
        let spans = spans.chain(s.sections.iter_mut().filter_map(|c| c.span.as_mut()));
        std::iter::once(&mut s.n_chord).chain(spans.map(|p| &mut p.n_span))
    });
    for n in counts.chain(f.bodies.iter_mut().map(|b| &mut b.n_body)) {
        if *n % 2 != 0 {
            return None;
        }
        *n /= 2;
    }
    Some(f)
}

/// Solves one case file.
///
/// # Errors
/// A message naming the file when it cannot be read or parsed, its model
/// cannot be loaded, or a solve fails.
pub fn run_case(path: &Path) -> Result<CaseResult, String> {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let fail = |e: &dyn std::fmt::Display| format!("{name}: {e}");
    let text = std::fs::read_to_string(path).map_err(|e| fail(&e))?;
    let case = parse_case(&text.replace("\r\n", "\n")).map_err(|e| fail(&e))?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let bytes = std::fs::read(dir.join(&case.model)).map_err(|e| fail(&e))?;
    let latin1 = volar_io::text::decode(&bytes).latin1;
    let file = volar_geom::input::load_avl_bytes(&bytes, dir).map_err(|e| fail(&e))?;
    let mesh = volar_geom::mesh::Mesh::from_avl(&file, dir, latin1).map_err(|e| fail(&e))?;
    let h = &file.header;
    let points: Vec<OperatingPoint> = (case.alpha.iter())
        .map(|a| OperatingPoint {
            alpha: a.to_radians(),
            beta: 0.0,
            wrot: volar_geom::Vec3::ZERO,
            delcon: vec![0.0; mesh.n_controls],
            mach: h.mach,
            xyz_ref: h.xyz_ref,
            cdref: 0.0,
        })
        .collect();
    let deldes = vec![0.0; mesh.n_designs];
    let da = (case.alpha[1] - case.alpha[0]).to_radians();
    let value = |solved: &[Solution], cmad: f64, q: &str| {
        let (t0, t1) = (&solved[0].totals, &solved[1].totals);
        let cla = (t1.loads.cl - t0.loads.cl) / da;
        let cma = (t1.loads.cm.y - t0.loads.cm.y) / da;
        match q {
            "CLa" => cla,
            "Cma" => cma,
            "e" => solved[solved.len() - 1].far_field.value.spanef,
            "Cmq+Cmad" => t0.derivs.u[4].cm.y * 2.0 / h.cref_used() + cmad,
            _ => h.xyz_ref[0] - h.cref_used() * cma / cla,
        }
    };
    let avl_mode = (points.iter())
        .map(|p| solve(&file, &mesh, p, &deldes).map_err(|e| fail(&e)))
        .collect::<Result<Vec<_>, _>>()?;
    let quantities = |solved: &[Solution]| -> Vec<f64> {
        (case.expect.iter())
            .map(|e| value(solved, 0.0, &e.quantity))
            .collect()
    };
    let at_mesh = |file: &AvlFile| -> Result<(usize, Vec<f64>), String> {
        let mesh = volar_geom::mesh::Mesh::from_avl(file, dir, latin1).map_err(|e| fail(&e))?;
        let solved = (points.iter())
            .map(|p| solve(file, &mesh, p, &deldes).map_err(|e| fail(&e)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok((mesh.vortices.len(), quantities(&solved)))
    };
    let mut meshes = Vec::new();
    if case.kind == Kind::Computed {
        meshes.push((mesh.vortices.len(), quantities(&avl_mode)));
        let half =
            halved(&file).ok_or_else(|| fail(&"a computed case needs even vortex counts"))?;
        for (at, file) in [(0, half), (2, doubled(&file).map_err(|e| fail(&e))?)] {
            meshes.insert(at, at_mesh(&file)?);
        }
    }
    let chordwise = (case.chordwise.iter())
        .map(|&n| {
            Ok((
                n.unsigned_abs() as usize,
                at_mesh(&with_chord_count(&file, n))?.1,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let improved = if case.options.is_empty() {
        None
    } else {
        let on = |o| case.options.contains(&o);
        let forces = ForceOptions {
            near_field: if on(Improvement::BodyVelocity) {
                NearField::Total
            } else {
                NearField::default()
            },
            ..ForceOptions::default()
        };
        let prep = Prepared::new(&file, &mesh, h.mach, h.xyz_ref, h.xyz_ref)
            .map_err(|e| fail(&e))?
            .with_force_options(forces);
        let solved = (points.iter())
            .map(|p| prep.solve(&file, &mesh, p, &deldes).map_err(|e| fail(&e)))
            .collect::<Result<Vec<_>, _>>()?;
        let cmad = if on(Improvement::AlphaDot) {
            crate::lag::alpha_dot_derivatives(&prep, &file, &mesh, &points[0], &deldes)
                .map_err(|e| fail(&e))?
                .cm[1]
        } else {
            0.0
        };
        Some((solved, cmad))
    };
    let outcomes = case
        .expect
        .iter()
        .map(|e| Outcome {
            quantity: e.quantity.clone(),
            expected: e.value,
            band: e.band,
            avl_mode: value(&avl_mode, 0.0, &e.quantity),
            improved: improved
                .as_ref()
                .map(|(solved, cmad)| value(solved, *cmad, &e.quantity)),
        })
        .collect();
    Ok(CaseResult {
        file: name,
        case,
        outcomes,
        meshes,
        chordwise,
    })
}

/// Every `*.toml` case of `dir`, in file-name order.
///
/// # Errors
/// As [`run_case`], and a folder that cannot be read.
pub fn run_all(dir: &Path) -> Result<Vec<CaseResult>, String> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    paths.sort();
    paths.iter().map(|p| run_case(p)).collect()
}

/// The quantities outside their bands, a line each.
fn differences(results: &[CaseResult]) -> String {
    let mut out = String::new();
    for r in results {
        for o in r.outcomes.iter().filter(|o| !o.within()) {
            out += &format!(
                "- {}: {} is {:+.1} % from the expected value, past its band of {:.1} %.\n",
                r.case.name,
                o.quantity,
                100.0 * o.improved_deviation().unwrap_or_else(|| o.deviation()),
                100.0 * o.band
            );
        }
    }
    if out.is_empty() {
        out += "None found.\n";
    }
    out
}

/// The validation page (Markdown) for `results`, in the layout of
/// `docs/theory/template.md`.
#[must_use]
pub fn page(results: &[CaseResult]) -> String {
    use std::fmt::Write as _;
    let mut out = String::from(
        "# Validation against theory and data\n\n\
         VOLAR solves every case of `reference/theory/validation/` and compares \
         the results with the case's published values. This page is generated \
         by `volar_aero::validation` (T1048); a test checks that it equals a fresh run.\n\n\
         ## In short\n\n\
         Each case is a wing with a known answer: a formula (analytic), \
         the converged numbers of another method (computed) or wind-tunnel data (measured). VOLAR computes the same quantity and the table says how far \
         apart the two are and whether that is inside the band the case allows.\n\n\
         ## Theory\n\n\
         `CLa` and `Cma` are per radian, from the first two angles of attack \
         (finite difference of the solves); `Xnp = Xref - Cref Cma / CLa`; `e` is the \
         Trefftz-plane span efficiency at the last angle; `Cmq+Cmad` is the pitch damping \
         per `q c/2V` that a model oscillating in a tunnel shows, at the first angle. Each case names the \
         source of its expected values.\n\n\
         ## How AVL does it\n\n\
         AVL has no validation set; its `ST` command gives `CLa`, `Cma` and `Xnp` \
         from the unit solutions (`aoutput.f` OUTDERIV) and `FT` gives `e` \
         (`atpforc.f` TPFORC). It has no `Cmad`, so in AVL mode `Cmq+Cmad` is `ST`'s `Cmq` alone.\n\n\
         ## In VOLAR\n\n\
         `volar_io::validation::parse_case` reads a case file; \
         `volar_aero::validation::{run_case, run_all, page}` solves the cases and \
         writes this page. \"AVL mode\" is the default solve; \"improved mode\" adds \
         the improved models that a case's `options` name (T1600): `alpha_dot` (the \
         wake's lag, `volar_aero::lag::alpha_dot_derivatives`) and `body_velocity` (the \
         bodies' velocity at the wing's vortices, `volar_aero::ForceOptions`). The band is then for the \
         improved mode. A case without options has only AVL mode. A computed case is also \
         solved at half and twice its vortex counts (T3431), which shows how far \
         its numbers still move with the mesh; a case's `chordwise` counts give it again \
         with those numbers of vortices along the chord (T3435).\n\n\
         ## Checks\n\n\
         crates/volar-aero/tests/validation_page.rs checks that this page equals a \
         fresh run (`VOLAR_UPDATE_SNAPSHOTS=1` rewrites it).\n",
    );
    let (mut n, mut inside) = (0, 0);
    let mut refs = Vec::new();
    for r in results {
        let kind = match r.case.kind {
            Kind::Analytic => "analytic",
            Kind::Computed => "computed",
            Kind::Measured => "measured",
        };
        refs.push(r.case.source.clone());
        let _ = write!(
            out,
            "\n### {}\n\n`{}` ({kind}, model `{}`, alpha {} deg). Source: [{}].\n\n\
             | Quantity | Expected | Band | AVL mode | Deviation | Improved mode | Within band |\n\
             | --- | --- | --- | --- | --- | --- | --- |\n",
            r.case.name,
            r.file,
            r.case.model,
            r.case
                .alpha
                .iter()
                .map(|a| format!("{a}"))
                .collect::<Vec<_>>()
                .join(", "),
            refs.len()
        );
        let mut notes = String::new();
        for (o, e) in r.outcomes.iter().zip(&r.case.expect) {
            n += 1;
            inside += usize::from(o.within());
            let _ = writeln!(
                out,
                "| {} | {:.4} | {:.1} % | {:.4} | {:+.2} % | {} | {} |",
                o.quantity,
                o.expected,
                o.band * 100.0,
                o.avl_mode,
                o.deviation() * 100.0,
                o.improved.zip(o.improved_deviation()).map_or_else(
                    || "as AVL mode".to_string(),
                    |(v, d)| format!("{v:.4} ({:+.2} %)", d * 100.0)
                ),
                if o.within() { "yes" } else { "no" }
            );
            if let Some(s) = &e.source {
                refs.push(s.clone());
                let _ = write!(notes, "\n{}: source [{}].\n", o.quantity, refs.len());
            }
        }
        out.push_str(&notes);
        let by_mesh = [
            ("With a finer mesh", "Vortices", &r.meshes),
            (
                "By the number of vortices along the chord",
                "Along the chord",
                &r.chordwise,
            ),
        ];
        for (title, head, meshes) in by_mesh.into_iter().filter(|(.., m)| !m.is_empty()) {
            let names: Vec<&str> = r.outcomes.iter().map(|o| o.quantity.as_str()).collect();
            let _ = write!(
                out,
                "\n{title} (deviations in brackets):\n\n| {head} | {} |\n| ---{} |\n",
                names.join(" | "),
                " | ---".repeat(names.len())
            );
            for (n, values) in meshes {
                let cells: Vec<String> = (r.outcomes.iter().zip(values))
                    .map(|(o, v)| format!("{v:.5} ({:+.3} %)", o.off(*v) * 100.0))
                    .collect();
                let _ = writeln!(out, "| {n} | {} |", cells.join(" | "));
            }
        }
    }
    let _ = write!(
        out,
        "\n{inside} of {n} quantities lie within their bands.\n\n\
         ## Differences found\n\n{}\n## References\n\n",
        differences(results)
    );
    for (k, r) in refs.iter().enumerate() {
        let _ = writeln!(out, "{}. {r}", k + 1);
    }
    out
}
