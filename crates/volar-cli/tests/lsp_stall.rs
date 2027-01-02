//! T3009: the VS Code extension's stall curve plot: `volar/stall` is `volar
//! stall --json` of the run case with the NAME.polars beside the file, and
//! the run the extension's unit tests draw (tests/data/plots/test/stall.json,
//! written again with `VOLAR_UPDATE_SNAPSHOTS=1`) is what it gives.

use std::path::{Path, PathBuf};
use std::process::Command;

use lsp_server::{Notification, Request, RequestId};
use serde_json::{Value, json};
use volar_lsp::Server;
use volar_lsp::diagnostics::path_to_uri;
use volar_testdata::runs_dir;

const VOLAR: &str = env!("CARGO_BIN_EXE_volar");

/// A folder with test.avl, its run file and stall.polars as test.polars.
struct Model(PathBuf);

impl Model {
    fn new(tag: &str) -> Model {
        let dir = std::env::temp_dir().join(format!(
            "volar-lsp-stall-{tag}-{}",
            volar_testdata::test_id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/polars");
        for (from, to) in [
            (data.join("stall.polars"), "test.polars"),
            (data.join("stall.csv"), "stall.csv"),
            (data.join("test.run"), "test.run"),
            (runs_dir().join("test.avl"), "test.avl"),
            (runs_dir().join("sd7037.dat"), "sd7037.dat"),
        ] {
            std::fs::copy(from, dir.join(to)).unwrap();
        }
        Model(dir)
    }

    /// `volar stall test.avl --json --quiet` with `args`: its JSON, null for none, and its messages.
    fn cli(&self, args: &[&str]) -> (Value, String) {
        let out = Command::new(VOLAR)
            .current_dir(&self.0)
            .args(["stall", "test.avl", "--json", "--quiet"])
            .args(args)
            .output()
            .unwrap();
        (
            serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
            String::from_utf8_lossy(&out.stderr).trim_end().to_string(),
        )
    }

    fn open(&self, s: &mut Server, file: &str, language: &str, text: &str) -> String {
        let uri = path_to_uri(&self.0.join(file))
            .unwrap()
            .as_str()
            .to_string();
        s.handle_notification(Notification::new(
            "textDocument/didOpen".to_string(),
            json!({"textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}),
        ));
        s.take_outbox();
        uri
    }

    /// A server with the saved test.avl open, and its URI.
    fn server(&self) -> (Server, String) {
        let mut s = Server::default();
        s.set_cli(Some(VOLAR.into()));
        let text = std::fs::read_to_string(self.0.join("test.avl")).unwrap();
        let uri = self.open(&mut s, "test.avl", "avl", &text);
        (s, uri)
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn request(s: &mut Server, params: Value) -> Result<Value, String> {
    s.handle_request(Request::new(
        RequestId::from(1),
        volar_lsp::run::STALL_METHOD.to_string(),
        params,
    ))
    .response_result
    .map_err(|e| e.message)
}

fn got_clp(answer: &Value) -> Option<&Value> {
    answer["result"]["points"][0].get("Clp")
}

/// The commands get the full path, which their JSON names.
fn named(mut v: Value) -> Value {
    for key in ["file", "run"] {
        let name = Path::new(v[key].as_str().unwrap()).file_name().unwrap();
        v[key] = json!(name.to_str().unwrap());
    }
    v
}

/// T4042: what the program says about the side file without `--quiet` stands
/// before the curve's own words, in its order and its words: no mark of the
/// `.avl` file has it.
#[test]
fn what_the_polars_cant_be_is_said() {
    let m = Model::new("doubts");
    let file = |name: &str| m.0.join(name);
    let good = std::fs::read_to_string(file("stall.csv")).unwrap();
    // A cambered section on the fin, its drag in counts.
    let counts: String = (good.lines().enumerate())
        .map(|(k, line)| {
            let cells: Vec<&str> = line.split(',').collect();
            match k {
                0 => format!("{line}\n"),
                _ => {
                    let counts = 1e4 * cells[4].parse::<f64>().unwrap();
                    format!("{},{counts:.0},-0.05\n", cells[..4].join(","))
                }
            }
        })
        .collect();
    std::fs::write(file("fin.csv"), counts).unwrap();
    let side = std::fs::read_to_string(file("test.polars")).unwrap();
    let fin = "V-stab, 1, fin.csv\nV-stab, 2, fin.csv\n";
    std::fs::write(file("test.polars"), format!("{side}{fin}")).unwrap();
    let (mut s, uri) = m.server();
    let asked = json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:4:2"});
    let got = request(&mut s, asked.clone()).unwrap();
    let whole = Command::new(VOLAR)
        .current_dir(&m.0)
        .args(["stall", "test.avl", "--json", "--alpha=0:4:2"])
        .output()
        .unwrap();
    let whole = String::from_utf8_lossy(&whole.stderr)
        .trim_end()
        .to_string();
    assert_eq!(got["error"], json!(whole));
    let (_, quiet) = m.cli(&["--alpha=0:4:2"]);
    let more: Vec<&str> = whole.strip_suffix(&quiet).unwrap().lines().collect();
    assert_eq!(more.len(), 2, "{whole}");
    for (line, words) in more.iter().zip(["surface V-stab ", "drag counts"]) {
        assert!(
            line.starts_with("volar stall: warning: test.polars:"),
            "{line}"
        );
        assert!(line.contains(words), "{line}");
    }
    // Put right, nothing more than the curve's words.
    std::fs::write(file("test.polars"), side).unwrap();
    let got = request(&mut s, asked).unwrap();
    assert_eq!(got["error"], json!(m.cli(&["--alpha=0:4:2"]).1));
}

#[test]
fn the_curve_is_volar_stall_json() {
    let m = Model::new("curve");
    let (mut s, uri) = m.server();
    let ask = |s: &mut Server, alphas: &str, polars: bool| {
        request(
            s,
            json!({"textDocument": {"uri": uri}, "case": 1, "alphas": alphas, "sectionPolars": polars}),
        )
        .unwrap()
    };
    let got = ask(&mut s, "0:12:4, 11", false);
    let (want, said) = m.cli(&["--alpha", "0:12:4,11"]);
    assert_eq!(
        (&got["schema"], &got["ok"], &got["stale"]),
        (&json!(1), &json!(true), &json!(false)),
        "{got}"
    );
    assert_eq!(named(got["result"].clone()), want);
    assert_eq!(want["points"].as_array().unwrap().len(), 5);
    assert_eq!(want["polars"], "test.polars");
    let controls = ["flap", "aileron", "elevator", "rudder"];
    assert_eq!(got["controls"], json!(controls));
    // The command's own words, with the three numbers.
    assert_eq!(got["error"], json!(said));
    for words in ["largest CL ", "stall starts at alpha ", " on strip "] {
        assert!(said.contains(words), "{said}");
    }

    // Case 1 trimmed: with the runs' polars it is trimmed with them.
    let run = std::fs::read_to_string(m.0.join("test.run")).unwrap();
    let trimmed: String = run
        .lines()
        .map(|l| match l.trim_start().starts_with("alpha        ->") {
            true => " alpha        ->  CL          =  0.500000    \n".to_string(),
            false => format!("{l}\n"),
        })
        .collect();
    assert_ne!(trimmed, run);
    std::fs::write(m.0.join("test.run"), &trimmed).unwrap();
    let alphas = "--alpha=0:4:2";
    for (polars, args) in [
        (false, &[alphas][..]),
        (true, &[alphas, "--trim-with-polars"][..]),
    ] {
        let got = ask(&mut s, "0:4:2", polars);
        assert_eq!(named(got["result"].clone()), m.cli(args).0);
        assert_eq!(
            got["result"].get("trim_with_polars").is_some(),
            polars,
            "{got}"
        );
    }

    // T3020: the roll damping, only when asked for.
    let damped = request(
        &mut s,
        json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:4:2", "damping": true}),
    )
    .unwrap();
    assert_eq!(
        named(damped["result"].clone()),
        m.cli(&[alphas, "--damping"]).0
    );
    assert!(damped["result"]["points"][0]["Clp"].is_number(), "{damped}");
    assert_eq!(got_clp(&ask(&mut s, "0:4:2", false)), None);
    // T3401: the steady rolls, with the damping or alone.
    for (damping, args) in [
        (true, &["--damping", "--autorotation"][..]),
        (false, &["--autorotation"][..]),
    ] {
        let params = json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:10:2",
            "damping": damping, "autorotation": true});
        let got = request(&mut s, params).unwrap();
        let want = m.cli(&[&["--alpha=0:10:2"][..], args].concat()).0;
        assert_eq!(named(got["result"].clone()), want);
        let sides = &got["result"]["points"][1]["autorotation"];
        assert!(sides["right"]["from"].is_number(), "{got}");
        assert_eq!(got_clp(&got).is_some(), damping);
    }

    // T3727: the drag of the wake, alone and with the damping.
    for (damping, args) in [
        (false, &["--induced-drag"][..]),
        (true, &["--damping", "--induced-drag"][..]),
    ] {
        let params = json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:4:2",
            "damping": damping, "inducedDrag": true});
        let got = request(&mut s, params).unwrap();
        assert_eq!(
            named(got["result"].clone()),
            m.cli(&[&[alphas][..], args].concat()).0
        );
        for p in got["result"]["points"].as_array().unwrap() {
            assert!(p["CDind"].as_f64().unwrap() > 0.0, "{p}");
        }
        assert_eq!(got_clp(&got).is_some(), damping);
    }
    let without = ask(&mut s, "0:4:2", false);
    assert_eq!(without["result"]["points"][0].get("CDind"), None);

    // T3451: the curve with the elevator holding the moment, and a control
    // that can't.
    let held = |s: &mut Server, name: &str| {
        let params =
            json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:4:2", "cmZero": name});
        request(s, params).unwrap()
    };
    let got = held(&mut s, "elevator");
    assert_eq!(
        named(got["result"].clone()),
        m.cli(&[alphas, "--cm-zero=elevator"]).0
    );
    assert!(got["result"]["points"][1]["trim"].is_number(), "{got}");
    // T3481: with its stops, and ones that are none.
    let got = held(&mut s, "elevator=-25:15");
    let want = m.cli(&[alphas, "--cm-zero=elevator=-25:15"]);
    assert_eq!(named(got["result"].clone()), want.0);
    assert_eq!(got["result"]["stops"]["min"], json!(-25.0));
    assert_eq!(got["error"], json!(want.1));
    let got = held(&mut s, "elevator=up:15");
    assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
    let error = got["error"].as_str().unwrap();
    assert!(
        error.contains("--cm-zero elevator=up:15: the stops must be MIN:MAX"),
        "{error}"
    );
    let got = held(&mut s, "elevatr");
    assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
    let error = got["error"].as_str().unwrap();
    assert!(error.contains("did you mean `elevator`?"), "{error}");

    // T3456: the center of gravity elsewhere, and a text that is no number.
    let moved = |s: &mut Server, cg: &str| {
        let params = json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:4:2",
            "cmZero": "elevator", "cg": cg});
        request(s, params).unwrap()
    };
    let got = moved(&mut s, " 0.2 ");
    let args = [alphas, "--cm-zero=elevator", "--cg=0.2"];
    assert_eq!(named(got["result"].clone()), m.cli(&args).0);
    assert_eq!(got["result"]["X_cg"], json!(0.2));
    let got = moved(&mut s, "aft");
    assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
    let words = "The center of gravity's x must be a number, not \"aft\".";
    assert_eq!(got["error"], words);

    // T3058: a curve per deflection of a control, one alone, and texts that
    // the program refuses, in its words.
    let turned = |s: &mut Server, control: &str| {
        let params =
            json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:4:2", "control": control});
        request(s, params).unwrap()
    };
    let got = turned(&mut s, "flap=0, 10 ,20");
    let want = m.cli(&[alphas, "--control=flap=0,10,20"]);
    assert_eq!(named(got["result"].clone()), want.0);
    assert_eq!((&got["ok"], &got["error"]), (&json!(true), &json!(want.1)));
    let deflections = got["result"]["deflections"].as_array().unwrap();
    let to: Vec<f64> = (deflections.iter())
        .map(|d| d["deflection"].as_f64().unwrap())
        .collect();
    assert_eq!(to, [0.0, 10.0, 20.0]);
    let got = turned(&mut s, "flap=10");
    let one = m.cli(&[alphas, "--control=flap=10"]).0;
    assert_eq!(named(got["result"].clone()), one);
    assert_eq!(one["points"], want.0["deflections"][1]["points"]);
    for (bad, words) in [
        ("flap=5,x", "\"x\" is neither a finite number nor a range"),
        ("flap", "must be NAME=DEG"),
        ("slat=0,10", "test.avl has no control named \"slat\""),
    ] {
        let got = turned(&mut s, bad);
        assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
        let said = got["error"].as_str().unwrap();
        assert!(said.contains(words), "{bad}: {said}");
    }

    // T3751: the angle that carries a lift, a lift that no angle has, and a
    // text that is no number.
    let lifted = |s: &mut Server, cl: &str, more: Value| {
        let mut params =
            json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:4:2", "atCl": cl});
        let more = more.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        request(s, params).unwrap()
    };
    for (cl, more, args) in [
        (" 0.9 ", json!({}), &["--at-cl=0.9"][..]),
        (
            "0.9",
            json!({"cmZero": "elevator"}),
            &["--at-cl=0.9", "--cm-zero=elevator"],
        ),
        ("-9", json!({}), &["--at-cl=-9"]),
    ] {
        let got = lifted(&mut s, cl, more);
        let want = m.cli(&[&[alphas], args].concat());
        assert_eq!(named(got["result"].clone()), want.0);
        assert_eq!((&got["ok"], &got["error"]), (&json!(true), &json!(want.1)));
        assert!(want.1.contains("volar stall: CL "), "{}", want.1);
        assert_eq!(want.0["at_CL"]["alpha"].is_number(), cl != "-9");
    }
    let got = lifted(&mut s, "much", json!({}));
    assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
    let words = "The lift coefficient must be a number, not \"much\".";
    assert_eq!(got["error"], words);
    // T3757: several, one of which no angle has.
    for (cl, more, args) in [
        (" 0.9, 1 ,-9", json!({}), &["--at-cl=0.9,1,-9"][..]),
        (
            "0.9:1:3",
            json!({"cmZero": "elevator"}),
            &["--at-cl=0.9:1:3", "--cm-zero=elevator"],
        ),
    ] {
        let got = lifted(&mut s, cl, more);
        let want = m.cli(&[&[alphas], args].concat());
        assert_eq!(named(got["result"].clone()), want.0);
        assert_eq!((&got["ok"], &got["error"]), (&json!(true), &json!(want.1)));
        let carried: Vec<bool> = (want.0["at_CL"].as_array().unwrap().iter())
            .map(|at| at["alpha"].is_number())
            .collect();
        assert_eq!(carried, [true, true, !cl.contains("-9")]);
    }
    // T3813: the speeds, beside a lift too.
    let mut flown = |params: Value| {
        let mut all = json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:4:2"});
        let more = params.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(more);
        request(&mut s, all).unwrap()
    };
    for (params, args) in [
        (json!({"atSpeed": " 0.48 "}), &["--at-speed=0.48"][..]),
        (
            json!({"atSpeed": "0.48, 0.45 ,0.2", "atCl": "0.9", "cmZero": "elevator"}),
            &[
                "--at-speed=0.48,0.45,0.2",
                "--at-cl=0.9",
                "--cm-zero=elevator",
            ],
        ),
    ] {
        let got = flown(params);
        let want = m.cli(&[&[alphas], args].concat());
        assert_eq!(named(got["result"].clone()), want.0);
        assert_eq!((&got["ok"], &got["error"]), (&json!(true), &json!(want.1)));
        assert!(
            want.1
                .contains("volar stall: at speed 0.48: CL 0.8858 at alpha ")
        );
        let at = &want.0["at_speed"];
        let found = |at: &Value| at["alpha"].is_number();
        match at.as_array() {
            None => assert!(found(at) && args.len() == 1, "{at}"),
            Some(all) => {
                let found: Vec<bool> = all.iter().map(found).collect();
                assert_eq!(found, [true, true, false]);
                assert!(want.0["at_CL"].is_object());
            }
        }
    }
    // T3987: each angle's speed and sink rate, with the wake's drag alone.
    let got = flown(json!({"inducedDrag": true, "speedPolar": true}));
    let want = m.cli(&[alphas, "--induced-drag", "--speed-polar"]);
    assert!(want.0["points"][0]["sink"].is_number());
    assert_eq!(named(got["result"].clone()), want.0);
    assert_eq!((&got["ok"], &got["error"]), (&json!(true), &json!(want.1)));
    let got = flown(json!({"speedPolar": true}));
    assert_eq!(named(got["result"].clone()), m.cli(&[alphas]).0);
    // T3980: the drag of what has no strips, a number or the run case's CDo.
    for (typed, option) in [
        (" 0.02 ", "--other-drag=0.02"),
        ("0", "--other-drag=0"),
        ("CDo", "--other-drag"),
        ("cdo", "--other-drag"),
    ] {
        let got = flown(json!({"inducedDrag": true, "otherDrag": typed}));
        let want = m.cli(&[alphas, "--induced-drag", option]);
        assert_eq!(named(got["result"].clone()), want.0);
        assert!(want.0["best_glide"]["other_drag"].is_number(), "{typed}");
        assert_eq!((&got["ok"], &got["error"]), (&json!(true), &json!(want.1)));
    }
    for typed in ["much", "-0.02", "nan", "inf", ""] {
        let got = flown(json!({"inducedDrag": true, "otherDrag": typed}));
        assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
        let words = format!(
            "The other drag must be a number of zero or more, or CDo for the run case's, not \
             {typed:?}."
        );
        assert_eq!(got["error"], json!(words));
    }
    // Without the wake's drag there is no glide that it could count in.
    let got = flown(json!({"otherDrag": "0.02"}));
    assert_eq!(named(got["result"].clone()), m.cli(&[alphas]).0);
    for (speed, words) in [
        ("fast", "The speed must be a number, not \"fast\"."),
        (
            "0.5,fast",
            "\"fast\" is neither a finite number nor a range",
        ),
        ("0", "0: a speed must be above zero"),
        ("0.5,-1", "-1: a speed must be above zero"),
    ] {
        let got = flown(json!({"atSpeed": speed}));
        assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
        let said = got["error"].as_str().unwrap();
        assert!(said.contains(words), "{speed}: {said}");
    }
    for (cl, words) in [
        (
            "0.9, much",
            "\"much\" is neither a finite number nor a range",
        ),
        ("0.9,", "\"\" is neither a finite number nor a range"),
        (",", "\"\" is neither a finite number nor a range"),
    ] {
        let got = lifted(&mut s, cl, json!({}));
        assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
        let said = got["error"].as_str().unwrap();
        assert!(said.contains(words), "{cl}: {said}");
    }

    // T3466: the polars carried on, alone and with the elevator holding the
    // moment; the note on what is made up is in `error`.
    let deep = |more: Value| {
        let mut params = json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:30:16",
            "extendPolars": true});
        let more = more.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        params
    };
    for (more, args) in [
        (json!({}), &[][..]),
        (json!({"cmZero": "elevator"}), &["--cm-zero=elevator"]),
    ] {
        let got = request(&mut s, deep(more)).unwrap();
        let (want, said) = m.cli(&[&["--alpha=0:30:16", "--extend-polars"], args].concat());
        assert_eq!(named(got["result"].clone()), want);
        assert_eq!(got["error"], json!(said));
        assert!(said.contains(" the polars are made up, "), "{said}");
        assert!(got["result"]["points"][0]["made_up"].is_array(), "{got}");
    }
    assert!(request(&mut s, deep(json!({"extendPolars": "yes"}))).is_err());

    // T3489: the largest lift between the angles, alone and with the elevator
    // holding the moment; its line is in `error`.
    for (more, args) in [
        (json!({"refine": true}), &[][..]),
        (
            json!({"refine": true, "cmZero": "elevator"}),
            &["--cm-zero=elevator"],
        ),
    ] {
        let got = request(&mut s, deep(more)).unwrap();
        let args = [&["--alpha=0:30:16", "--extend-polars", "--refine"], args].concat();
        let (want, said) = m.cli(&args);
        assert_eq!(named(got["result"].clone()), want);
        assert_eq!(got["error"], json!(said));
        assert!(said.contains(" in steps of 0.05 deg from "), "{said}");
        assert!(got["result"]["refined"]["CL"].is_number(), "{got}");
    }
    let off = request(&mut s, deep(json!({"refine": false}))).unwrap();
    assert!(off["result"].get("refined").is_none());
    assert!(request(&mut s, deep(json!({"refine": 1}))).is_err());

    // T4008: each angle's polars at its own speed: with polars at two Reynolds
    // numbers and a weight that the glide flies slowly with.
    let recipes = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/recipes");
    for (from, to) in [
        ("glider.run", "test.run"),
        ("glider.polars", "test.polars"),
        ("glider.csv", "glider.csv"),
    ] {
        std::fs::copy(recipes.join(from), m.0.join(to)).unwrap();
    }
    let mut glides = |more: Value| {
        let mut params = json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0:10:3"});
        let more = more.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        request(&mut s, params)
    };
    let plain = glides(json!({"ownSpeed": false})).unwrap();
    assert_eq!(named(plain["result"].clone()), m.cli(&["--alpha=0:10:3"]).0);
    for (more, args) in [
        (json!({"ownSpeed": true}), &[][..]),
        (
            json!({"ownSpeed": true, "cmZero": "elevator", "refine": true}),
            &["--cm-zero=elevator", "--refine"],
        ),
        (
            json!({"ownSpeed": true, "control": "flap=0,10"}),
            &["--control=flap=0,10"],
        ),
    ] {
        let got = glides(more).unwrap();
        let (want, said) = m.cli(&[&["--alpha=0:10:3", "--own-speed"], args].concat());
        assert_eq!(named(got["result"].clone()), want);
        assert_eq!((&got["ok"], &got["error"]), (&json!(true), &json!(said)));
        // A line per deflection has no room for its speeds.
        let words = "polars read at each state's own speed, from ";
        assert_eq!(said.contains(words), want["points"].is_array(), "{said}");
        if args.is_empty() {
            let points = want["points"].as_array().unwrap();
            for (own, plain) in points
                .iter()
                .zip(plain["result"]["points"].as_array().unwrap())
            {
                let speed = own["own_speed"].as_f64().unwrap();
                assert!(speed > 9.0 && speed < 20.0, "{own}");
                assert_ne!(own["CDvis"], plain["CDvis"]);
            }
        }
    }
    assert!(glides(json!({"ownSpeed": "yes"})).is_err());
    // Without a weight there is no such speed, as the program says.
    std::fs::write(
        m.0.join("test.run"),
        (std::fs::read_to_string(recipes.join("glider.run")).unwrap())
            .replace(" mass      =   80.0000 ", " mass      =   0.00000 "),
    )
    .unwrap();
    let got = glides(json!({"ownSpeed": true})).unwrap();
    assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
    let (_, said) = m.cli(&["--alpha=0:10:3", "--own-speed"]);
    assert!(said.contains("--own-speed: "), "{said}");
    let error = got["error"].as_str().unwrap();
    assert!(error.contains("--own-speed: "), "{error}");
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/polars");
    std::fs::copy(data.join("stall.polars"), m.0.join("test.polars")).unwrap();

    // An unsaved .run editor is read in place of the file.
    m.open(&mut s, "test.run", "avl-run", &run);
    let got = ask(&mut s, "0:4:2", false);
    assert_eq!((&got["ok"], &got["stale"]), (&json!(true), &json!(true)));
    std::fs::write(m.0.join("test.run"), &run).unwrap();
    assert_eq!(got["result"]["points"], m.cli(&[alphas]).0["points"]);
    assert!(!std::fs::read_dir(&m.0).unwrap().any(|e| {
        let name = e.unwrap().file_name();
        name.to_string_lossy().starts_with(".volar-unsaved-")
    }));
}

#[test]
fn without_a_curve_the_error_says_why() {
    let m = Model::new("refused");
    let (mut s, uri) = m.server();
    let asked = |alphas: &str, case: usize| json!({"textDocument": {"uri": uri}, "case": case, "alphas": alphas});
    // The option's own reason, without the usage lines.
    let got = request(&mut s, asked("0:x:5", 1)).unwrap();
    assert_eq!(
        (&got["ok"], &got["result"], &got["error"]),
        (
            &json!(false),
            &Value::Null,
            &json!("must be FROM:TO:COUNT: \"x\" is not a finite number")
        )
    );
    let got = request(&mut s, asked("0,5", 9)).unwrap();
    assert_eq!(got["ok"], json!(false));
    let error = got["error"].as_str().unwrap();
    assert!(error.ends_with("test.run has 1 run case, not 9"), "{error}");
    for bad in [
        json!({"case": 1, "alphas": "0"}),
        json!({"textDocument": {"uri": uri}, "case": 0, "alphas": "0"}),
        json!({"textDocument": {"uri": uri}, "alphas": "0"}),
        json!({"textDocument": {"uri": uri}, "case": 1}),
        json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0", "sectionPolars": 1}),
        json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0", "damping": "yes"}),
        json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0", "autorotation": 1}),
        json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0", "inducedDrag": "yes"}),
        json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0", "cmZero": true}),
        json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0", "cg": 0.2}),
        json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0", "control": 10}),
        json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "0", "atCl": 0.8}),
    ] {
        assert_eq!(
            request(&mut s, bad).unwrap_err(),
            "bad volar/stall parameters"
        );
    }
    let run = std::fs::read_to_string(m.0.join("test.run")).unwrap();
    let run_uri = m.open(&mut s, "test.run", "avl-run", &run);
    assert_eq!(
        request(
            &mut s,
            json!({"textDocument": {"uri": run_uri}, "case": 1, "alphas": "0"})
        ),
        Ok(Value::Null)
    );
    // T3020: half an airplane has no roll, as the program says.
    let whole = std::fs::read_to_string(m.0.join("test.avl")).unwrap();
    let half = whole
        .replace("\r\n", "\n")
        .replace("\n 0       0       0.0\n", "\n 1       0       0.0\n")
        .replace("\nYDUPLICATE\n0.0\n", "\n");
    std::fs::write(m.0.join("half.avl"), &half).unwrap();
    std::fs::copy(m.0.join("test.polars"), m.0.join("half.polars")).unwrap();
    std::fs::copy(m.0.join("test.run"), m.0.join("half.run")).unwrap();
    let half_uri = m.open(&mut s, "half.avl", "avl", &half);
    let got = request(
        &mut s,
        json!({"textDocument": {"uri": half_uri}, "case": 1, "alphas": "0", "damping": true}),
    )
    .unwrap();
    assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
    let error = got["error"].as_str().unwrap();
    assert!(
        error.contains("the roll damping needs both halves of the"),
        "{error}"
    );
    // No side file: which one to write, where, and what goes in it.
    std::fs::remove_file(m.0.join("test.polars")).unwrap();
    let got = request(&mut s, asked("0,5", 1)).unwrap();
    assert_eq!((&got["ok"], &got["result"]), (&json!(false), &Value::Null));
    assert_eq!(
        got["error"],
        "The stall curve needs the airfoils' polars. Write test.polars beside test.avl, with a line \
         \"SURFACE, SECTION, POLAR.csv\" for each section, and the polar files it names (alpha, cl, \
         cd and cm past the largest cl). Both formats: https://github.com/KAISHI0424/VOLAR/blob/main/docs/polars.md"
    );
    // T3059: the page offers to start it.
    assert_eq!(got["needsPolars"], "test.polars");
    s.set_cli(None);
    let got = request(&mut s, asked("0,5", 1)).unwrap();
    assert!(
        got["error"].as_str().unwrap().contains("volar program"),
        "{got}"
    );
}

/// The numbers of the extension's unit tests, to 9 decimals.
#[test]
fn the_plots_input_is_what_volar_gives() {
    fn same(at: &str, got: &Value, want: &Value) {
        match (got, want) {
            (Value::Number(a), Value::Number(b)) => {
                let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
                assert!((a - b).abs() <= 2e-9, "{at}: {a} now, {b} in the file");
            }
            (Value::Array(a), Value::Array(b)) => {
                assert_eq!(a.len(), b.len(), "{at}");
                for (k, (a, b)) in a.iter().zip(b).enumerate() {
                    same(&format!("{at}[{k}]"), a, b);
                }
            }
            (Value::Object(a), Value::Object(b)) => {
                assert!(a.keys().eq(b.keys()), "{at}: {:?}", a.keys());
                for (k, a) in a {
                    same(&format!("{at}.{k}"), a, &b[k]);
                }
            }
            // A message's words, its numbers as the others: another math
            // library has other last digits.
            (Value::String(a), Value::String(b)) if a != b => {
                assert_eq!(a.split(' ').count(), b.split(' ').count(), "{at}: {a}");
                for (a, b) in a.split(' ').zip(b.split(' ')) {
                    let number = |w: &str| w.trim_matches(['(', ')', ',']).parse::<f64>();
                    match (number(a), number(b)) {
                        (Ok(a), Ok(b)) => assert!((a - b).abs() <= 2e-9, "{at}: {a} now, {b}"),
                        _ => assert_eq!(a, b, "{at}"),
                    }
                }
            }
            _ => assert_eq!(got, want, "{at}"),
        }
    }
    fn rounded(v: Value) -> Value {
        match v {
            Value::Number(n) if n.is_f64() => {
                json!((n.as_f64().unwrap() * 1e9).round() / 1e9 + 0.0)
            }
            Value::Array(a) => a.into_iter().map(rounded).collect(),
            Value::Object(o) => o.into_iter().map(|(k, v)| (k, rounded(v))).collect(),
            v => v,
        }
    }
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data");
    let kept = |got: Value, name: &str, file: &str, states: usize| {
        let file = data.join("plots").join(name).join(file);
        if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
            std::fs::write(&file, format!("{got}\n")).unwrap();
        }
        let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        same(name, &got, &want);
        let several = got["deflections"].as_array();
        for curve in several.map_or(vec![&got], |d| d.iter().collect()) {
            assert_eq!(curve["points"].as_array().unwrap().len(), states);
        }
    };
    let m = Model::new("fixture");
    let got = rounded(m.cli(&["--alpha", "0:20:5", "--damping"]).0);
    kept(got, "test", "stall.json", 5);
    // T3727: the same angles with the drag of the wake.
    let got = rounded(m.cli(&["--alpha", "0:20:5", "--induced-drag"]).0);
    kept(got, "test", "stall-drag.json", 5);
    // T3058: the same angles at three deflections of the flap.
    let got = rounded(m.cli(&["--alpha", "0:20:5", "--control=flap=0,10,20"]).0);
    kept(got, "test", "stall-flaps.json", 5);
    // T3998: and with the drag of the wake, T4000: and each glide's speed.
    let flaps = [
        "--alpha",
        "0:20:5",
        "--control=flap=0,10,20",
        "--induced-drag",
        "--speed-polar",
    ];
    let got = rounded(m.cli(&flaps).0);
    kept(got, "test", "stall-flaps-drag.json", 5);
    // T3751: the angle that carries a lift, with the elevator as it is and
    // holding the moment.
    let got = rounded(m.cli(&["--alpha", "0:20:5", "--at-cl=1"]).0);
    kept(got, "test", "stall-lift.json", 5);
    let got = rounded(
        m.cli(&["--alpha", "0:20:5", "--at-cl=1", "--cm-zero=elevator"])
            .0,
    );
    kept(got, "test", "stall-held-lift.json", 5);
    // T3757: three lifts, one of which no angle has.
    let lifts = "--at-cl=0.9,1.2,9";
    let got = rounded(m.cli(&["--alpha", "0:20:5", lifts]).0);
    kept(got, "test", "stall-lifts.json", 5);
    let got = rounded(m.cli(&["--alpha", "0:20:5", lifts, "--cm-zero=elevator"]).0);
    kept(got, "test", "stall-held-lifts.json", 5);
    // T3813: three speeds, one of them below the stall speed.
    let speeds = "--at-speed=0.48,0.45,0.2";
    let got = rounded(m.cli(&["--alpha", "0:20:5", speeds]).0);
    kept(got, "test", "stall-speeds.json", 5);
    let got = rounded(
        m.cli(&["--alpha", "0:20:5", speeds, "--cm-zero=elevator"])
            .0,
    );
    kept(got, "test", "stall-held-speeds.json", 5);
    // T3451: the same angles with the elevator holding the moment.
    let got = rounded(m.cli(&["--alpha", "0:20:5", "--cm-zero=elevator"]).0);
    kept(got, "test", "stall-held.json", 5);
    // T3481: with stops that take some of that lift.
    let got = rounded(m.cli(&["--alpha", "0:20:5", "--cm-zero=elevator=5:15"]).0);
    kept(got, "test", "stall-held-stops.json", 5);
    // T3489: both with the largest lift between the angles.
    let refined = |more: &[&str]| {
        rounded(
            m.cli(&[&["--alpha", "0:20:5", "--refine"], more].concat())
                .0,
        )
    };
    kept(refined(&[]), "test", "stall-refined.json", 5);
    let held = refined(&["--cm-zero=elevator"]);
    kept(held, "test", "stall-held-refined.json", 5);
    // T3493: and with those stops.
    let held = refined(&["--cm-zero=elevator=5:15"]);
    kept(held, "test", "stall-held-stops-refined.json", 5);
    // T3457: both at 21 angles, for the picture in the extension's guide.
    let fine = |more: &str| rounded(m.cli(&["--alpha", "0:20:21", more]).0);
    kept(fine("--damping"), "test", "stall-fine.json", 21);
    kept(
        fine("--cm-zero=elevator"),
        "test",
        "stall-held-fine.json",
        21,
    );
    // T3466: past the polars' ends, both carried on.
    let on = |more: &[&str]| {
        rounded(
            m.cli(&[&["--alpha", "0:28:8", "--extend-polars"], more].concat())
                .0,
        )
    };
    kept(on(&[]), "test", "stall-on.json", 8);
    let held = on(&["--cm-zero=elevator"]);
    kept(held, "test", "stall-held-on.json", 8);
    // T3401: the rates that a dropped wing settles at.
    let dropped = |more: &[&str]| {
        let out = Command::new(VOLAR)
            .current_dir(data.join("dropped-wing"))
            .args(["stall", "wing.avl", "--json", "--quiet"])
            .args(["--alpha=0:28:8", "--damping", "--autorotation"])
            .args(more)
            .output()
            .unwrap();
        rounded(serde_json::from_slice(&out.stdout).unwrap())
    };
    kept(dropped(&[]), "dropped-wing", "stall.json", 8);
    // T4002: and with the ailerons turned.
    let turned = dropped(&["--control=aileron=0,2"]);
    kept(turned, "dropped-wing", "stall-ailerons.json", 8);
}

/// T4060: an area or a span that is not the model's scales the whole curve: the
/// plot's words begin with the program's notes on them, which `--quiet` leaves
/// out, before those on the side file.
#[test]
fn whose_the_reference_size_is_is_said() {
    let m = Model::new("size");
    let avl = m.0.join("test.avl");
    let own = std::fs::read_to_string(&avl).unwrap();
    let row = "8.0     1.0     10.0";
    assert_eq!(own.matches(row).count(), 1);
    let lift = |curve: &Value| curve["CLmax"]["CL"].as_f64().unwrap();
    let mut largest = Vec::new();
    for (size, count) in [(row, 0), ("4 1 10", 1), ("4 1 5", 2)] {
        std::fs::write(&avl, own.replace(row, size)).unwrap();
        let (mut s, uri) = m.server();
        for asked in [
            json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "12:18:2"}),
            json!({"textDocument": {"uri": uri}, "case": 1, "alphas": "4,8", "control": "flap=0,5"}),
        ] {
            let several = asked.get("control").is_some();
            let got = request(&mut s, asked).unwrap();
            let args: &[&str] = match several {
                true => &["--alpha=4,8", "--control=flap=0,5"],
                false => &["--alpha=12:18:2"],
            };
            let whole = Command::new(VOLAR)
                .current_dir(&m.0)
                .args(["stall", "test.avl", "--json"])
                .args(args)
                .output()
                .unwrap();
            let whole = String::from_utf8_lossy(&whole.stderr);
            let (curve, quiet) = m.cli(args);
            let notes = (whole.trim_end().strip_suffix(&quiet).unwrap().lines())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>();
            assert_eq!(notes.len(), count, "{size}: {whole}");
            assert!(notes.iter().all(|l| l.starts_with("test.avl: note: ")));
            let said = got["error"].as_str().unwrap_or("").lines();
            let all: Vec<&str> = notes.iter().copied().chain(quiet.lines()).collect();
            assert_eq!(said.collect::<Vec<_>>(), all, "{size}");
            let of_check = Command::new(VOLAR)
                .current_dir(&m.0)
                .args(["check", "--json", "test.avl"])
                .output()
                .unwrap();
            let of_check: Value = serde_json::from_slice(&of_check.stdout).unwrap();
            assert_eq!(
                curve.get("reference_doubts"),
                of_check.get("reference_doubts")
            );
            if !several {
                largest.push(lift(&curve));
            }
        }
    }
    assert!((largest[1] / largest[0] - 2.0).abs() < 1e-9, "{largest:?}");
}
