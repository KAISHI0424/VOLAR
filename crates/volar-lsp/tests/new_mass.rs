//! T3871: the `volar/massFile` request behind "New Mass File": the units, the
//! gravity and density and the one line of a new `.mass` file, from the run
//! case's own numbers or made up from the model's size.

use std::path::Path;

use lsp_server::{Notification, Request, RequestId};
use serde_json::{Value, json};
use volar_io::avl::parse_avl;
use volar_io::mass::{MassFile, parse_mass};
use volar_io::run::mass::{MassValues, given_by};
use volar_io::run::tables::Parameter;
use volar_lsp::Server;
use volar_lsp::diagnostics::{path_to_uri, uri_to_path};
use volar_lsp::new_mass::{LENGTHS, made_up, mass_file, of_run, start_text};

/// A wing of 4 square metres and an 8 m span, 2 m chord, and a tail that ends
/// 5 m behind its leading edge; `k` is how many units a metre has.
fn model(k: f64) -> String {
    format!(
        "w\n0\n0 0 0\n{} {} {}\n{} 0 {}\n\
         SURFACE\nWing\n4 1 4 1\nSECTION\n0 0 0 {} 0\nSECTION\n0 {} 0 {} 0\n\
         SURFACE\nTail\n4 1 4 1\nSCALE\n2 1 1\nTRANSLATE\n{} 0 0\nSECTION\n0 0 0 {} 0\nSECTION\n0 {} 0 {} 0\n",
        4.0 * k * k,
        0.5 * k,
        8.0 * k,
        0.25 * k,
        0.5 * k,
        0.5 * k,
        4.0 * k,
        0.5 * k,
        4.0 * k,
        0.5 * k,
        k,
        0.5 * k,
    )
}

/// The file `text`, which must read without a warning.
fn read(text: &str) -> MassFile {
    let file = parse_mass(text);
    assert!(file.warnings.is_empty(), "{text} {:?}", file.warnings);
    assert!(file.not_set().is_empty(), "{text}");
    file
}

#[test]
fn made_up_numbers_are_the_airplanes_in_any_unit() {
    // 10 kg for a square metre: 4^1.5 times that; radii 1 m and 0.95 m.
    let avl = parse_avl(&model(1.0)).unwrap();
    let w = made_up(&avl, 1.0);
    assert_eq!((w.mass, w.cg), (80.0, [0.25, 0.0, 0.5]));
    assert_eq!(w.inertia, [80.0, 72.0, 150.0, 0.0, 0.0, 0.0]);
    assert_eq!((w.gravity, w.density), (9.80665, 1.225));
    for (name, unit) in LENGTHS {
        let avl = parse_avl(&model(1.0 / unit)).unwrap();
        let file = read(&start_text("w.avl", &made_up(&avl, unit), None));
        assert_eq!(file.length_unit.value, unit);
        let p = file.properties().unwrap();
        // Two digits each: within a twentieth.
        let near = |got: f64, want: f64| assert!((got / want - 1.0).abs() < 0.05, "{name} {got}");
        near(p.mass, 80.0);
        near(p.cg[0], 0.25);
        near(p.cg[2], 0.5);
        let t = p.tensor();
        near(t[0][0], 80.0);
        near(t[1][1], 72.2);
        near(t[2][2], 152.2);
    }
}

#[test]
fn a_model_without_sizes_gets_numbers_too() {
    // AVL takes a reference of zero for 1; there is no surface to measure.
    for refs in ["0 0 0", "-1 -1 -1"] {
        let avl = parse_avl(&format!("w\n0\n0 0 0\n{refs}\n0 0 0\n")).unwrap();
        let w = made_up(&avl, 1.0);
        assert_eq!(
            (w.mass, w.inertia[..3].to_vec()),
            (10.0, vec![0.16, 0.36, 0.52]),
            "{refs}"
        );
        read(&start_text("w.avl", &w, None));
    }
}

#[test]
fn the_text() {
    let avl = parse_avl(&model(1.0)).unwrap();
    let head = "\
# The mass, CG and inertias of w.avl, for its trims and eigenmodes.
";
    let units = "
# One unit of w.avl's lengths in metres (0.3048 for feet, 0.0254 for inches),
# and one unit of the masses below in kilograms (0.001 for grams).
Lunit = 0.3048 m
Munit = 1 kg
Tunit = 1 s

# Gravity and the air's density, in the units named above.
g   = 9.80665
rho = 1.225

# A line for each part, or one for the whole airplane: its mass, its own CG
# (x aft, y to the right, z up, from the .avl file's origin, in its lengths),
# and its moments and products of inertia about that CG (Munit times Lunit^2).
#   mass         x         y         z       Ixx       Iyy       Izz       Ixy       Ixz       Iyz
      2.3      0.25         0       0.5       2.3       2.1       4.4         0         0         0  ! whole airplane
";
    let whole = made_up(&avl, 0.3048);
    assert_eq!(
        start_text("w.avl", &whole, None),
        format!(
            "{head}# The mass and the inertias are MADE UP from the model's size: put in your own.\n{units}"
        )
    );
    assert_eq!(
        start_text("w.avl", &whole, Some("w.run")),
        format!(
            "{head}\
# The numbers are those of the first run case of w.run: the forces stay as they are, and
# the eigenmodes get the air's apparent mass, which AVL adds with any mass file.
{units}"
        )
    );
}

/// Every sample with a run file: what its first case has comes back from the
/// new file to the last digit; the ones AVL wrote without a mass file have none.
#[test]
fn a_run_cases_own_numbers_come_back() {
    let wanted = [
        Parameter::Gravity,
        Parameter::Density,
        Parameter::Mass,
        Parameter::Ixx,
        Parameter::Iyy,
        Parameter::Izz,
        Parameter::Ixy,
        Parameter::Iyz,
        Parameter::Izx,
        Parameter::XCg,
        Parameter::YCg,
        Parameter::ZCg,
    ];
    let mut taken = Vec::new();
    let mut without = Vec::new();
    let text = |p: &Path| {
        volar_io::text::decode(&std::fs::read(p).unwrap())
            .text
            .into_owned()
    };
    let mut runs: Vec<_> = (std::fs::read_dir(volar_testdata::runs_dir()).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "run"))
        .collect();
    runs.sort();
    for run in runs {
        let name = run.file_stem().unwrap().to_str().unwrap().to_string();
        let avl = parse_avl(&text(&run.with_extension("avl"))).unwrap();
        let Some(whole) = of_run(&avl, &text(&run)) else {
            without.push(name);
            continue;
        };
        let file = read(&start_text("x.avl", &whole, Some("x.run")));
        let got = given_by(&file, &wanted);
        assert_eq!(got.len(), wanted.len(), "{name}");
        let case = text(&run);
        for (p, v) in got {
            // The first line of that name in the file is the first case's.
            let key = String::from_utf8_lossy(&p.name()).trim_end().to_string();
            let line = case
                .lines()
                .find(|l| l.trim_start().starts_with(&format!("{key} ")));
            let line = line.unwrap_or_else(|| panic!("{name} {key}"));
            let mut words = line.split('=').nth(1).unwrap().split_whitespace();
            let want: f64 = words.next().unwrap().parse().unwrap();
            // To round-off: AVL adds the mass's own moment about the origin
            // to the inertias and takes it off again.
            let about = whole.mass * whole.cg.iter().map(|x| x * x).sum::<f64>();
            assert!(
                (v - want).abs() <= 1e-15 * (want.abs() + 4.0 * about),
                "{name} {key}: {v} {want}"
            );
        }
        taken.push(name);
    }
    assert_eq!(
        taken.join(" "),
        "b737 bd bd2 bdc plane supergee supra supra0 suprad vanilla"
    );
    assert_eq!(without.join(" "), "circle greff square test ttest w");
}

#[test]
fn a_run_case_without_whole_numbers_is_left_alone() {
    let avl = parse_avl(&model(1.0)).unwrap();
    let case = |mass: &str, ixx: &str, rho: &str| {
        format!(
            "\n ---------------------------------------------\n Run case  1:  a\n\n \
             density   = {rho}\n grav.acc. = 9.8\n mass      = {mass}\n Ixx       = {ixx}\n \
             Iyy       = 1.0\n Izz       = 1.0\n"
        )
    };
    assert!(of_run(&avl, &case("2.0", "1.0", "1.2")).is_some());
    for (mass, ixx, rho) in [
        // What AVL writes without a mass file.
        ("1.0", "1.0", "1.0"),
        ("0.0", "1.0", "1.2"),
        ("-2.0", "1.0", "1.2"),
        ("2.0", "0.0", "1.2"),
        ("2.0", "1.0", "0.0"),
    ] {
        assert_eq!(
            of_run(&avl, &case(mass, ixx, rho)),
            None,
            "{mass} {ixx} {rho}"
        );
    }
    assert_eq!(of_run(&avl, ""), None);
    // A mass and no inertias.
    assert_eq!(of_run(&avl, "\n Run case  1:  a\n mass = 2.0\n"), None);
}

#[test]
fn the_request() {
    let dir = std::env::temp_dir().join(format!("volar-new-mass-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("w.avl");
    let uri = path_to_uri(&path).unwrap().as_str().to_string();
    let mut s = Server::new();
    let open = |s: &mut Server, uri: &str, language: &str, text: &str| {
        s.handle_notification(Notification::new(
            "textDocument/didOpen".to_string(),
            json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}),
        ));
    };
    let ask = |s: &mut Server, params: Value| {
        s.handle_request(Request::new(
            RequestId::from(3),
            "volar/massFile".into(),
            params,
        ))
        .response_result
    };
    let of = |uri: &str| json!({"textDocument": {"uri": uri}});
    // Not open.
    assert_eq!(ask(&mut s, of(&uri)).unwrap(), Value::Null);
    let text = model(1.0);
    open(&mut s, &uri, "avl", &text);
    let avl = parse_avl(&text).unwrap();
    let got = ask(&mut s, of(&uri)).unwrap();
    // The model's folder as its address reads: with `/` on Windows.
    let beside = uri_to_path(&path_to_uri(&path).unwrap()).unwrap();
    let beside = beside.with_file_name("w.mass");
    let made = |unit| json!(start_text("w.avl", &made_up(&avl, unit), None));
    assert_eq!(
        got,
        json!({"file": "w.mass", "path": beside.to_string_lossy(), "text": made(1.0), "run": null})
    );
    let mut feet = of(&uri);
    feet["unit"] = json!("ft");
    assert_eq!(ask(&mut s, feet.clone()).unwrap()["text"], made(0.3048));
    // The run file's numbers, from its editor before the disk, whatever the unit asked for.
    let run = |mass: &str| {
        format!(
            "\n Run case  1:  a\n mass = {mass}\n Ixx = 3.0\n Iyy = 4.0\n Izz = 5.0\n Izx = 0.5\n \
             density = 1.2\n grav.acc. = 9.8\n X_cg = 0.3\n"
        )
    };
    std::fs::write(dir.join("w.run"), run("2.0")).unwrap();
    let mass = |got: &Value| {
        assert_eq!(got["run"], "w.run");
        MassValues::from_file(Some(&read(got["text"].as_str().unwrap())))
    };
    let saved = mass(&ask(&mut s, feet.clone()).unwrap());
    assert_eq!(
        (saved.mass, saved.length_unit, saved.cg),
        (2.0, 1.0, [0.3, 0.0, 0.0])
    );
    for (row, want) in saved
        .inertia
        .iter()
        .zip([[3.0, 0.0, 0.5], [0.0, 4.0, 0.0], [0.5, 0.0, 5.0]])
    {
        for (v, w) in row.iter().zip(want) {
            assert!((v - w).abs() < 1e-15 * 4.0, "{:?}", saved.inertia);
        }
    }
    let run_uri = path_to_uri(&dir.join("w.run")).unwrap();
    open(&mut s, run_uri.as_str(), "avl-run", &run("7.0"));
    assert_eq!(mass(&ask(&mut s, feet).unwrap()).mass, 7.0);
    assert!(!dir.join("w.mass").exists(), "the server writes nothing");
    // There already: no text to write over it, even with a broken model.
    std::fs::write(dir.join("w.mass"), "# mine\n").unwrap();
    assert_eq!(ask(&mut s, of(&uri)).unwrap()["text"], Value::Null);
    assert_eq!(mass_file(&path, "w\n", None, "m")["text"], Value::Null);
    std::fs::remove_file(dir.join("w.mass")).unwrap();
    let broken = mass_file(&path, "w\n0\n", None, "m");
    let error = broken["error"].as_str().unwrap();
    assert!(error.starts_with("w.avl can't be read: "), "{error}");

    open(&mut s, "untitled:u.avl", "avl", &text);
    assert_eq!(ask(&mut s, of("untitled:u.avl")).unwrap(), Value::Null);
    assert_eq!(ask(&mut s, of(run_uri.as_str())).unwrap(), Value::Null);
    let e = ask(&mut s, json!({})).unwrap_err();
    assert_eq!(
        (e.code, e.message.as_str()),
        (-32602, "bad volar/massFile parameters")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
