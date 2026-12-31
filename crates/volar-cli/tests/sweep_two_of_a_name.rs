//! T3796: a sweep's mode columns where two oscillations of a point go by one
//! name: vanilla from 0 to 20 degrees of sideslip, whose phugoid is named Dutch
//! roll from 8 degrees on. The `dutch_roll.*` cells stay the one mode's that
//! `volar modes --json` says is nearest to its closed form (`same_name`), so
//! the columns have no jump; with one oscillation of the name they are its own.

use std::path::Path;
use std::process::Command;

use serde_json::Value;
use volar_testdata::{runs_dir, test_id};

fn volar(dir: &Path, args: &[&str]) -> String {
    let mut c = Command::new(env!("CARGO_BIN_EXE_volar"));
    let out = c.current_dir(dir).args(args).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {said}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_dutch_roll_columns_stay_on_one_motion() {
    let dir = std::env::temp_dir().join(format!("volar-sweep-two-names-{}", test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["vanilla.avl", "vanilla.run", "sd7037.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    // The mass and inertia of vanilla.run, in a file as a sweep needs it.
    let mass = "Lunit = 1.0 m\nMunit = 1.0 kg\nTunit = 1.0 s\ng = 10.0\nrho = 0.2\n\
                100.0 0.65 0.0 0.0 400.0 200.0 600.0\n";
    std::fs::write(dir.join("vanilla.mass"), mass).unwrap();
    let betas = ["0", "5", "7.5", "8", "10", "15", "20"];
    let names = ["re", "im", "zeta", "wn", "cond", "phi_beta"].map(|q| format!("dutch_roll.{q}"));
    let columns = [&names[..], &["phugoid.wn".to_string()]].concat();
    let text = format!(
        "[sweep]\nmodel = \"vanilla.avl\"\n[[parameter]]\npath = \"beta\"\nvalues = [{}]\n\
         [output]\ncolumns = {columns:?}\n",
        betas.join(", ")
    );
    std::fs::write(dir.join("s.toml"), text).unwrap();
    let csv = volar(&dir, &["sweep", "s.toml", "-q"]);
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let mut before: Option<f64> = None;
    let mut twice = 0;
    for (beta, line) in betas.iter().zip(lines) {
        let cells: Vec<&str> = line.split(',').collect();
        let cell = |name: &str| -> f64 {
            let at = head.iter().position(|h| *h == name).unwrap();
            cells[at].parse().unwrap()
        };
        // The run case with this sideslip.
        let run = std::fs::read_to_string(runs_dir().join("vanilla.run")).unwrap();
        let run = run.replace("\r\n", "\n");
        let set = "beta         ->  beta        =   0.00000";
        assert!(run.contains(set));
        let case = run.replacen(set, &format!("beta         ->  beta        =   {beta}"), 1);
        std::fs::write(dir.join("one.run"), case).unwrap();
        let args = [
            "modes",
            "vanilla.avl",
            "--run",
            "one.run",
            "--mass",
            "vanilla.mass",
        ];
        let v = volar(
            &dir,
            &[&args[..], &["--json", "--conditions", "-q"]].concat(),
        );
        let v: Value = serde_json::from_str(&v).unwrap();
        let case = &v["cases"][0];
        let modes = case["modes"].as_array().unwrap().iter();
        let own: Vec<&Value> = modes
            .filter(|m| m["name"] == "dutch_roll" && m["im"].as_f64().unwrap() > 0.0)
            .collect();
        let at = match case.get("same_name") {
            Some(same) => {
                twice += 1;
                usize::try_from(same[0]["nearest"].as_u64().unwrap()).unwrap() - 1
            }
            None => 0,
        };
        assert_eq!(
            own.len(),
            if case.get("same_name").is_some() {
                2
            } else {
                1
            }
        );
        for (column, key) in [
            ("re", "re"),
            ("im", "im"),
            ("zeta", "damping_ratio"),
            ("wn", "natural_frequency"),
            ("cond", "condition"),
        ] {
            let (got, want) = (
                cell(&format!("dutch_roll.{column}")),
                own[at][key].as_f64().unwrap(),
            );
            let near = (got - want).abs() <= 1e-6 * want.abs();
            assert!(near, "{column} at {beta} deg: {got} {want}");
        }
        assert!(cell("dutch_roll.phi_beta") > 0.0, "{beta}");
        let wn = cell("dutch_roll.wn");
        assert!(
            before.is_none_or(|b| (wn / b - 1.0).abs() < 0.05),
            "{wn} after {before:?}"
        );
        before = Some(wn);
        assert_eq!(cell("phugoid.wn").is_nan(), own.len() == 2, "{beta}");
    }
    assert_eq!(twice, 4);
    std::fs::remove_dir_all(&dir).unwrap();
}
