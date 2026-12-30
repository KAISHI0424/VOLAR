//! T3019: `volar stall --damping`'s column of a control with a flap table,
//! whose deflection changes the strips' polars too: the rolling moment of
//! solves with the control a little to each side, on the polars there, to
//! 1e-6; and the yawing moment's (T3703), with the drag of the polars there.
//!
//! The wing of tests/data/flap-tables with its flap as an aileron (`SgnDup`
//! -1) and its table carried on to -20 deg, each polar the mirror image of the
//! one of the opposite deflection. Inside an interval of the table, below
//! stall and past it, the column is the central difference; at a deflection
//! of the table, where the polars bend, the mean of the two sides'; at the
//! table's end the side that is there.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use volar_aero::autorotation::stability_roll;
use volar_aero::decamber::{DecamberOptions, decamber};
use volar_aero::polar::strip_weights;
use volar_aero::side_flaps::read_side_file_with_flaps;
use volar_aero::strip_stall::{polars_of_strips, raised_to};
use volar_aero::{OperatingPoint, Prepared};
use volar_cli::decambered::{strip_drag, strip_induced_drag};
use volar_cli::stall_yaw::stability_moments;
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_testdata::workspace_root;

/// The folder with the aileron's model.
fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "volar-stall-flap-damping-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let from = workspace_root().join("tests/data/flap-tables");
    let read = |name: &str| std::fs::read_to_string(from.join(name)).unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    let model = read("wing.avl");
    let aileron = model.replace("flap 1.0 0.75 0 0 0 1", "flap 1.0 0.75 0 0 0 -1");
    assert_ne!(aileron, model);
    write("wing.avl", &aileron);
    write("wing.run", &read("wing.run"));
    // The polars go from -20 to 30 deg: held at their first lift down to -30
    // deg, so that each has its mirror image's angles.
    let rows = |name: &str| -> Vec<[f64; 4]> {
        let text = read(&format!("{name}.csv"));
        let of = |l: &str| {
            let c: Vec<f64> = l.split(',').map(|x| x.parse().unwrap()).collect();
            [c[2], c[3], c[4], c[5]]
        };
        let own: Vec<[f64; 4]> = text.lines().skip(1).map(of).collect();
        assert_eq!((own[0][0], own[own.len() - 1][0]), (-20.0, 30.0));
        let held = (21..=30).rev().map(|a| {
            let [_, cl, cd, cm] = own[0];
            [-f64::from(a), cl, cd, cm]
        });
        held.chain(own.iter().copied()).collect()
    };
    let csv = |name: &str, rows: &[[f64; 4]]| {
        let line = |r: &[f64; 4]| format!("1000000,0,{},{},{},{}\n", r[0], r[1], r[2], r[3]);
        let rows: String = rows.iter().map(line).collect();
        write(name, &format!("Re,Mach,alpha,cl,cd,cm\n{rows}"));
    };
    for name in ["up", "ten", "twenty"] {
        let own = rows(name);
        csv(&format!("{name}.csv"), &own);
        let mirrored = own.iter().rev().map(|r| [-r[0], -r[1], r[2], -r[3]]);
        csv(&format!("{name}-down.csv"), &mirrored.collect::<Vec<_>>());
    }
    let table = "flap flap, -20 = twenty-down.csv; -10 = ten-down.csv; 0 = up.csv; \
                 10 = ten.csv; 20 = twenty.csv\n";
    let sections = "Wing, 1, up.csv\nWing, 2, up.csv\nWing, 3, up.csv\n";
    write("wing.polars", &format!("{sections}{table}"));
    dir
}

/// The command's cells of `Clp`, `Cl_d(flap)` and `Cn_d(flap)` and its count of stalled
/// strips at each angle.
fn printed(dir: &Path, alphas: &str, flap: f64) -> Vec<[f64; 4]> {
    let args = [
        "stall",
        "wing.avl",
        &format!("--alpha={alphas}"),
        &format!("--control=flap={flap}"),
        "--damping",
    ];
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{err}");
    assert!(!err.contains("Cl_d"), "{err}");
    let csv = String::from_utf8(out.stdout).unwrap();
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let at = ["Clp", "Cl_d(flap)", "Cn_d(flap)", "stalled"];
    let at = at.map(|c| head.iter().position(|h| *h == c).unwrap());
    let cells = |l: &str| at.map(|k| l.split(',').nth(k).unwrap().parse().unwrap());
    lines.map(cells).collect()
}

#[test]
fn the_column_is_the_moment_of_nearby_deflections() {
    let dir = folder();
    let text = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let file = volar_io::avl::parse_avl(&text("wing.avl")).unwrap();
    let mesh = Mesh::from_avl(&file, &dir, false).unwrap();
    let (span, flaps) = read_side_file_with_flaps(&text("wing.polars"), &file, &dir).unwrap();
    let xyz = file.header.xyz_ref;
    let prep = Prepared::new(&file, &mesh, 0.0, xyz, xyz).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let weights = strip_weights(&file).unwrap();
    let tight = DecamberOptions {
        tolerance: 1e-13,
        ..DecamberOptions::default()
    };
    let reynolds = vec![1e6; mesh.strips.len()];
    let sections = |flap: f64| {
        let at = (0.0, &[flap][..]);
        let found = polars_of_strips((&file, &mesh), (&span, &flaps), &reynolds, at);
        found.unwrap().sections
    };
    let (mut seen, mut past) = (0, 0);
    let alphas = [0.0_f64, 6.0, 12.0, 17.0, 19.0];
    for flap in [0.0, 4.0, -7.0, 10.0, 13.0, 20.0, -20.0] {
        // A degree at a time, as `raised_to` gets to each angle.
        let rows = printed(&dir, "0:19:20", flap);
        let rows = alphas.map(|a| rows[a as usize]);
        for (alpha, [clp, cell, yaw, stalled]) in alphas.iter().zip(rows) {
            assert!(clp.is_finite());
            let point = |flap: f64| OperatingPoint {
                alpha: alpha.to_radians(),
                beta: 0.0,
                wrot: Vec3::ZERO,
                delcon: vec![flap],
                mach: 0.0,
                xyz_ref: xyz,
                cdref: 0.0,
            };
            let own = raised_to(&prep, (&mesh, &camber), &sections(flap), &point(flap));
            let start = own.unwrap().0.delta;
            let moments = |flap: f64| {
                let at = point(flap);
                let cl0 = prep.strip_cl0(&mesh, &at, &[]);
                let flow = volar_aero::vinfab(at.alpha, 0.0).v;
                let s = camber.matrix(&mesh, flow, at.wrot);
                let sections = sections(flap);
                let d = decamber(&cl0, &s, &sections, &start, tight).unwrap();
                let model = (&file, &mesh);
                let cd = strip_induced_drag(model, &d.cl, 0.0).into_iter();
                let cd = cd.zip(strip_drag(&sections, &weights, &d));
                let cd: Vec<f64> = cd.map(|(i, p)| i + p.unwrap()).collect();
                [
                    stability_roll(model, &d.cl, at.alpha, xyz),
                    stability_moments(model, (&d.cl, &cd), &at)[1],
                ]
            };
            // Over a step and over half of it: at a bend and at the table's end
            // the difference's error goes with the step.
            let over = |h: f64| {
                let (low, high) = ((flap - h).max(-20.0), (flap + h).min(20.0));
                let (above, below) = (moments(high), moments(low));
                [0, 1].map(|i| (above[i] - below[i]) / (high - low))
            };
            let (one, two) = (over(1e-3), over(2e-3));
            for (i, cell) in [cell, yaw].into_iter().enumerate() {
                let want = 2.0 * one[i] - two[i];
                assert!(
                    (cell - want).abs() <= 1e-6 * want.abs().max(1e-3),
                    "flap {flap}, alpha {alpha}, column {i}: {cell} {want}"
                );
            }
            seen += 1;
            past += usize::from(stalled > 0.0);
        }
    }
    assert_eq!((seen, past), (35, 14));
    std::fs::remove_dir_all(&dir).unwrap();
}
