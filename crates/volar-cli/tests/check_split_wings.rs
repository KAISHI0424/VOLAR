//! T3964: `volar check` notes surfaces that meet at their ends but stand in
//! different components (`Mesh::split_wings`), and what the note says to do
//! gives the wing its load back.
//!
//! - A wing in three panels without `COMPONENT` lines: the note and the JSON
//!   beside it, which the schema takes and refuses when changed.
//! - The joined panels have the lift and the induced drag of the same wing in
//!   one surface to 1e-9, and so do vortices without cores, where the plain
//!   ones miss 26 % of the lift.
//! - None for the joined ones, nor with `CORE` 0 0.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};

fn volar(dir: &Path, args: &[&str]) -> String {
    let out = (Command::cargo_bin("volar").unwrap())
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

fn parsed(dir: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&volar(dir, args)).unwrap()
}

/// A wing of half span 5 in panels of (name, first and last y), ten strips a
/// unit of span, each with the lines `own`; `core` stands before them.
fn wing(core: &str, own: &str, panels: &[(&str, f64, f64)]) -> String {
    let mut s = format!("M\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0 0 0\n{core}");
    for (name, from, to) in panels {
        let strips = 10.0 * (to - from);
        write!(
            s,
            "SURFACE\n{name}\n4 1.0 {strips} 0.0\n{own}YDUPLICATE\n0.0\n\
             SECTION\n0 {from} 0 1 2\nSECTION\n0 {to} 0 1 2\n"
        )
        .unwrap();
    }
    s
}

const PANELS: [(&str, f64, f64); 3] = [("Root", 0., 2.), ("Mid", 2., 4.), ("Tip", 4., 5.)];

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volar-split-wings-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in [
        ("plain", wing("", "", &PANELS)),
        ("joined", wing("", "COMPONENT\n1\n", &PANELS)),
        ("lines", wing("CORE\n0 0 1\n", "", &PANELS)),
        ("one", wing("", "", &[("Wing", 0., 5.)])),
    ] {
        std::fs::write(dir.join(format!("{name}.avl")), text).unwrap();
    }
    dir
}

#[test]
fn the_note_and_its_json() {
    let dir = folder();
    let notes = |name: &str| -> Vec<String> {
        let all = volar(&dir, &["check", name]);
        (all.lines().filter(|l| l.contains(": note: ")))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(
        notes("plain.avl"),
        [
            "plain.avl: note: Root, Mid and Tip meet at their ends but stand in components 1, 3 \
             and 5, so AVL's vortex cores weaken what they do to each other there; `COMPONENT` 1 \
             in each joins them"
        ]
    );
    let v = parsed(&dir, &["check", "--json", "plain.avl"]);
    assert_eq!(
        v["split_wings"],
        json!([{"surfaces": ["Root", "Mid", "Tip"], "components": [1, 3, 5], "component": 1}])
    );
    for name in ["joined.avl", "lines.avl", "one.avl"] {
        assert!(!notes(name).iter().any(|n| n.contains("meet")), "{name}");
        let v = parsed(&dir, &["check", "--json", name]);
        assert_eq!(v.get("split_wings"), None, "{name}");
    }
}

#[test]
fn the_named_component_gives_the_wing_its_load_back() {
    let dir = folder();
    let totals = |name: &str| {
        let v = parsed(&dir, &["solve", "--json", "--alpha=4", name]);
        let t = &v["cases"][0]["totals"];
        ["CL", "CDind"].map(|k| t[k].as_f64().unwrap())
    };
    let [one, joined, plain, lines] =
        ["one.avl", "joined.avl", "plain.avl", "lines.avl"].map(totals);
    for (j, o) in joined.into_iter().zip(one) {
        assert!((j / o - 1.).abs() < 1e-9, "{joined:?} {one:?}");
    }
    for (l, o) in lines.into_iter().zip(one) {
        assert!((l / o - 1.).abs() < 1e-9, "{lines:?} {one:?}");
    }
    // docs/cli-recipes.md says 26 %.
    assert!(
        (1. - plain[0] / one[0] - 0.2619).abs() < 1e-4,
        "{plain:?} {one:?}"
    );
}

/// The wing of the recipe: inner panel to y = 3 with 30 strips, and an outer one
/// of 2 at `dihedral` degrees with `strips` strips, a flap over its chord's last
/// quarter.
fn with_outer_panel(dihedral: f64, strips: u32) -> String {
    let (z, y) = dihedral.to_radians().sin_cos();
    let (y, z) = (3.0 + 2.0 * y, 2.0 * z);
    let flap = "CONTROL\nflap 1 0.75 0 0 0 1\n";
    let of = |name: &str, n: u32, lines: &str| {
        format!("SURFACE\n{name}\n6 1 {n} 0\nCOMPONENT\n1\nYDUPLICATE\n0\n{lines}")
    };
    format!(
        "W\n0\n0 0 0\n10 1 10\n0 0 0\n{}{}",
        of("In", 30, "SECTION\n0 0 0 1 2\nSECTION\n0 3 0 1 2\n"),
        of(
            "Out",
            strips,
            &format!("SECTION\n0 3 0 1 2\n{flap}SECTION\n0 {y} {z} 1 2\n{flap}")
        )
    )
}

/// T3968: the two numbers of the recipe's paragraph on the strips at a joint,
/// and that the note and its JSON come with the wide strips and not with the
/// even ones.
#[test]
fn uneven_strips_at_a_joint_cost_what_the_recipe_says() {
    let dir = folder();
    let solved = |dihedral: f64, strips: u32, flap: &str| {
        std::fs::write(dir.join("j.avl"), with_outer_panel(dihedral, strips)).unwrap();
        let v = parsed(&dir, &["check", "--json", "j.avl"]);
        let said = volar(&dir, &["check", "j.avl"]);
        let uneven = v.get("uneven_joints").map(|j| j[0].clone());
        assert_eq!(said.contains(" times as wide as "), uneven.is_some());
        if let Some(j) = &uneven {
            assert_eq!(j["surfaces"], json!(["In", "Out"]));
            let widths = [0, 1].map(|k| j["widths"][k].as_f64().unwrap());
            assert!((widths[0] - 0.1).abs() < 1e-12 && (widths[1] - 0.5).abs() < 1e-12);
            let note = "j.avl: note: the strips of Out are 5.0 times as wide as those of In where \
                        the two meet (0.5 and 0.1), which puts the load beside the joint off";
            // T3975: 2 over strips of 0.1.
            assert_eq!(j["strips"], json!(20));
            assert!(
                said.contains(&format!("{note}; `Nspan` 20 on Out, or a ")),
                "{said}"
            );
        }
        assert_eq!(uneven.is_some(), strips == 4);
        let c = parsed(&dir, &["solve", "j.avl", "--alpha=3", flap, "--json", "-q"]);
        let c = c.get("cases").map_or(c.clone(), |all| all[0].clone());
        let last = c["surfaces"][0]["strips"]
            .as_array()
            .unwrap()
            .last()
            .unwrap();
        let of = |v: &Value| v.as_f64().unwrap();
        (of(&c["totals"]["CL"]), of(&last["c_cl"]))
    };
    let page = volar_testdata::doc_text("docs/cli-recipes.md");
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    // A winglet: the load of the wing's last strip.
    let less = 1.0 - solved(80.0, 4, "--control=flap=0").1 / solved(80.0, 20, "--control=flap=0").1;
    let words = format!("the wing's last strip carries {:.0} % less", 100.0 * less);
    assert!(page.contains(&words), "{words}");
    // A flapped outer panel: the wing's lift.
    let more = solved(0.0, 4, "--control=flap=10").0 / solved(0.0, 20, "--control=flap=10").0 - 1.0;
    let words = format!("the wing has {:.0} % more lift", 100.0 * more);
    assert!(page.contains(&words), "{words}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// T3976: two panels whose sections set their strips one by one: the strips at
/// the joint count, not those of the other end nor how many there are, and the
/// note gives no `Nspan`, for the SURFACE line has none to raise.
#[test]
fn strips_that_sections_set_are_judged_at_the_joint() {
    let dir = folder();
    let model = |inner: [u32; 2], outer: [u32; 2]| {
        let panel = |name: &str, ys: [f64; 3], n: [u32; 2]| {
            let (a, b, c) = (ys[0], ys[1], ys[2]);
            format!(
                "SURFACE\n{name}\n4 1.0\nSECTION\n0 {a} 0 1 2 {} 0\nSECTION\n0 {b} 0 1 2 {} 0\n\
                 SECTION\n0 {c} 0 1 2\n",
                n[0], n[1]
            )
        };
        let wing = panel("In", [0., 1.5, 3.], inner) + &panel("Out", [3., 4., 5.], outer);
        format!("M\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0 0 0\n{wing}")
    };
    // The two widths at the joint are 1.5 over In's second count and 1 over
    // Out's first.
    for (inner, outer, wide) in [
        // Even there, though the far strips are 15 times as wide, or Out has 2
        // strips to In's 32.
        ([1, 15], [10, 1], None),
        ([1, 15], [10, 20], None),
        ([30, 2], [1, 1], None),
        // Three times as wide is the most that is said nothing of.
        ([3, 10], [20, 20], None),
        ([3, 10], [21, 21], Some("In")),
        // Like numbers of strips, uneven at the joint, either way round.
        ([2, 15], [2, 15], Some("Out")),
        ([15, 2], [15, 2], Some("In")),
    ] {
        let text = model(inner, outer);
        std::fs::write(dir.join("s.avl"), &text).unwrap();
        let avl = volar_io::avl::parse_avl(&text).unwrap();
        let mesh = volar_geom::mesh::Mesh::from_avl(&avl, Path::new(""), false).unwrap();
        let [last, first] = [mesh.surface_strips(0).end - 1, mesh.surface_strips(1).start];
        let [a, b] = [last, first].map(|k| mesh.strips[k].width);
        assert!((a - 1.5 / f64::from(inner[1])).abs() < 1e-12, "{a}");
        assert!((b - 1.0 / f64::from(outer[0])).abs() < 1e-12, "{b}");
        let v = parsed(&dir, &["check", "--json", "s.avl"]);
        let said = volar(&dir, &["check", "s.avl"]);
        let Some(wide) = wide else {
            assert_eq!(v.get("uneven_joints"), None, "{inner:?} {outer:?}");
            assert!(!said.contains("times as wide as"), "{said}");
            continue;
        };
        let fine = if wide == "Out" { "In" } else { "Out" };
        let found = v["uneven_joints"].as_array().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["surfaces"], json!([fine, wide]));
        assert_eq!(found[0]["widths"], json!([a.min(b), a.max(b)]));
        assert_eq!(found[0].get("strips"), None, "{}", found[0]);
        let note = format!(
            "s.avl: note: the strips of {wide} are {:.1} times as wide as those of {fine} where \
             the two meet",
            a.max(b) / a.min(b)
        );
        assert_eq!(said.matches(&note).count(), 1, "{said}");
        assert!(said.contains(&format!("more strips on {wide}")), "{said}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
