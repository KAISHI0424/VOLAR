//! The model tree (T505): the `volar/model` request's answer, a JSON view of
//! an `.avl` file for the extension's VOLAR Model tree.
//!
//! The tree's items come from the outline ([`crate::outline`]), so they show
//! while the file has an error; the header values and AVL's load summary are
//! added when the file loads. The JSON shape is documented in
//! `docs/vscode-model.md`. Lines are 0-based, as everywhere in LSP.

use std::path::Path;

use lsp_types::DocumentSymbol;
use serde_json::{Value, json};

use crate::outline::{self, avl_symbols};

/// The method name of the request.
pub const METHOD: &str = "volar/model";

/// The version of the JSON shape; bumped on any incompatible change.
pub const SCHEMA_VERSION: u32 = 1;

/// The model of an `.avl` file's text at `path` (if it has one on disk).
pub fn avl_model(text: &str, path: Option<&Path>) -> Value {
    let symbols = avl_symbols(text);
    let dir = path.and_then(Path::parent).unwrap_or(Path::new(""));
    let loaded =
        volar_geom::input::load_avl_bytes(&crate::diagnostics::load_bytes(text, path), dir);

    let line = |s: &DocumentSymbol| s.selection_range.start.line;
    let end = |s: &DocumentSymbol| s.range.end.line;
    let children = |s: &DocumentSymbol| s.children.clone().unwrap_or_default();

    // AVL's variable number of each control and design use, per surface and
    // section, when the file loads (AVL's own grouping rules: exact names for
    // controls, prefixes for design variables).
    let surface_symbols: Vec<&DocumentSymbol> = symbols
        .iter()
        .filter(|s| s.kind == outline::SURFACE_KIND)
        .collect();
    // Use them only when the outline has exactly the parser's surfaces,
    // sections, controls and design variables (so the numbers line up).
    let count = |sec: &DocumentSymbol, kind| {
        sec.children
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter(|c| c.kind == kind)
            .count()
    };
    let same_shape = |f: &volar_io::avl::AvlFile| {
        f.surfaces.len() == surface_symbols.len()
            && f.surfaces.iter().zip(&surface_symbols).all(|(m, s)| {
                let secs = s.children.as_deref().unwrap_or(&[]);
                m.sections.len() == secs.len()
                    && m.sections.iter().zip(secs).all(|(ms, ss)| {
                        ms.controls.len() == count(ss, outline::CONTROL_KIND)
                            && ms.designs.len() == count(ss, outline::DESIGN_KIND)
                    })
            })
    };
    let numbers = loaded.as_ref().ok().filter(|f| same_shape(f)).map(|f| {
        [
            volar_geom::input::control_numbers(f),
            volar_geom::input::design_numbers(f),
        ]
    });

    // T2584: a section's airfoil in words, as `volar check --airfoils` says
    // it; none for a flat section.
    let outlined = loaded.as_ref().ok().filter(|f| same_shape(f));
    let airfoil = |surface: usize, section: usize| {
        let section = outlined?.surfaces.get(surface)?.sections.get(section)?;
        section.airfoil.as_ref()?;
        let shape = volar_geom::section::solid_shape(section, dir).ok()?;
        Some(volar_geom::section::airfoil_words(section, &shape))
    };

    // T2971: whether a section has no thickness, as `volar stl` judges it.
    let flat = |surface: usize, section: usize| {
        outlined
            .and_then(|f| f.surfaces.get(surface)?.sections.get(section))
            .and_then(|s| volar_geom::section::solid_shape(s, dir).ok())
            .is_some_and(|shape| shape.has_no_thickness())
    };

    // T3087: what the editor's note says of a surface without vortex elements.
    let empty = outlined.map(|f| (f, volar_geom::input::EmptySurfaces::of(f)));
    let no_vortices = |k| empty.as_ref().and_then(|(f, e)| e.note(f, k));
    // T4048: and of one that is half a wing or a turned fin.
    let doubts = outlined.map_or(Vec::new(), |f| crate::lone_halves::surface_doubts(f, dir));

    let mut surfaces = Vec::new();
    let mut bodies = Vec::new();
    let mut title = None;
    // Controls and design variables grouped by AVL variable (or by name when
    // the file does not load), in order of first use.
    #[derive(PartialEq)]
    enum Key {
        Number(usize),
        Name(String),
    }
    let mut groups: [Vec<(Key, String, Vec<Value>)>; 2] = [Vec::new(), Vec::new()];
    for s in &symbols {
        if s.kind == outline::HEADER_KIND {
            title = Some(json!({"name": s.name, "line": line(s), "endLine": end(s)}));
        } else if s.kind == outline::BODY_KIND {
            bodies.push(
                json!({"name": s.name, "detail": s.detail, "line": line(s), "endLine": end(s)}),
            );
        } else if s.kind == outline::SURFACE_KIND {
            let si = surface_symbols
                .iter()
                .position(|x| std::ptr::eq(*x, s))
                .unwrap_or(0);
            let mut sections = Vec::new();
            let mut no_thickness = Vec::new();
            for (k, sec) in children(s).iter().enumerate() {
                let mut items: [Vec<Value>; 2] = [Vec::new(), Vec::new()];
                for c in children(sec) {
                    let g = usize::from(c.kind == outline::DESIGN_KIND);
                    let n_in_section = items[g].len();
                    items[g].push(json!({"name": c.name, "line": line(&c)}));
                    let key = numbers
                        .as_ref()
                        .and_then(|nums| nums[g].get(si)?.get(k)?.get(n_in_section).copied())
                        .map_or_else(|| Key::Name(c.name.clone()), Key::Number);
                    let use_ = json!({"surface": s.name, "section": k + 1, "line": line(&c)});
                    match groups[g].iter_mut().find(|(n, _, _)| *n == key) {
                        Some((_, _, uses)) => uses.push(use_),
                        None => groups[g].push((key, c.name.clone(), vec![use_])),
                    }
                }
                let [controls, designs] = items;
                if flat(si, k) {
                    no_thickness.push(k + 1);
                }
                sections.push(json!({
                    "index": k + 1,
                    "detail": sec.detail,
                    "airfoil": airfoil(si, k),
                    "line": line(sec),
                    "endLine": end(sec),
                    "controls": controls,
                    "designs": designs,
                }));
            }
            let mut surface = json!({
                "name": s.name,
                "detail": s.detail,
                "line": line(s),
                "endLine": end(s),
                "noThickness": no_thickness,
                "sections": sections,
            });
            if let Some(note) = no_vortices(si) {
                surface["noVortices"] = note.into();
            }
            if let Some(doubts) = doubts.get(si).filter(|d| !d.is_empty()) {
                surface["doubts"] = doubts.clone().into();
            }
            surfaces.push(surface);
        }
    }
    let [controls, designs] = groups.map(|g| {
        g.into_iter()
            .map(|(_, name, uses)| json!({"name": name, "uses": uses}))
            .collect::<Vec<_>>()
    });

    let (status, error, warnings, header, summary) = match &loaded {
        Ok(f) => {
            let h = &f.header;
            let summary = volar_geom::input::LoadSummary::of(f).ok().map(|s| {
                json!({
                    "bodies": s.bodies, "surfaces": s.surfaces, "strips": s.strips,
                    "vortices": s.vortices, "controls": s.controls, "designs": s.designs,
                })
            });
            (
                "loaded",
                Value::Null,
                f.warnings.len(),
                json!({
                    "title": h.title, "mach": h.mach, "iysym": h.iysym, "izsym": h.izsym,
                    "zsym": h.zsym, "sref": h.sref, "cref": h.cref, "bref": h.bref,
                    "xyzRef": h.xyz_ref, "cdp": h.cdp,
                }),
                summary,
            )
        }
        Err(e) => (
            "error",
            json!({"line": e.line.saturating_sub(1), "column": e.column, "message": e.message}),
            0,
            Value::Null,
            None,
        ),
    };
    json!({
        "schema": SCHEMA_VERSION,
        "status": status,
        "error": error,
        "warnings": warnings,
        "title": title,
        "header": header,
        "summary": summary,
        "surfaces": surfaces,
        "bodies": bodies,
        "controls": controls,
        "designs": designs,
    })
}
