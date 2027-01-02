//! T2727: a side file's flap tables in `volar stall`, `volar solve
//! --decamber` and `volar check`.
//!
//! tests/data/flap-tables: a flat wing of span 8 and chord 1 with a flap on
//! its outer panels, and a side file with one polar for every section and a
//! flap table at 0, 10 and 20 deg whose polars gain 0.045 of lift and lose
//! 0.2 deg of stall angle per degree. The table of `volar stall` is
//! `stall_sweep`'s on `flapped_sections`' polars bit for bit, and `volar
//! solve --decamber`'s strips lie on the polar of their own deflection to
//! 1e-9. Every command that has no use for the tables refuses them.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use volar_aero::Prepared;
use volar_aero::decamber::{
    DecamberOptions, FlapTable, StripSection, flapped_sections, lattice_slope, stall_margins,
    stall_sweep,
};
use volar_geom::mesh::Mesh;
use volar_io::polar::PolarSet;
use volar_testdata::workspace_root;

fn data() -> PathBuf {
    workspace_root().join("tests/data/flap-tables")
}

/// T3185: docs/stall.md's table of the wing with its flap table and with the
/// polars of the section as drawn alone: below stall one lift, two moments;
/// past it the largest lift grows with the flap in one and falls in the other.
#[test]
fn without_a_flap_table() {
    let dir = scratch("bare");
    let side = std::fs::read_to_string(dir.join("wing.polars")).unwrap();
    let bare: Vec<&str> = side.lines().filter(|l| !l.starts_with("flap ")).collect();
    assert_eq!(bare.len() + 1, side.lines().count());
    std::fs::write(dir.join("bare.polars"), bare.join("\n") + "\n").unwrap();
    let run = |side: &str, flap: i32| -> Value {
        let polars = format!("--polars={side}.polars");
        let control = format!("--control=flap={flap}");
        let args = ["stall", "wing.avl", "--alpha=0:20:11", &polars, &control];
        let (code, out, err) = volar(&dir, &[&args[..], &["--json", "-q"]].concat());
        assert_eq!(code, Some(0), "{err}");
        let v: Value = serde_json::from_str(&out).unwrap();
        let points = v["points"].as_array().unwrap();
        // As the page says, without the table one angle has a state only on the
        // way back from the next one (T4033), with much less lift than beside it.
        let back: Vec<usize> = (0..points.len())
            .filter(|k| {
                let warning = points[*k]["warning"].as_str().unwrap_or_default();
                warning.contains(" comes back along the branch from alpha 16.000 deg")
            })
            .collect();
        let want: &[usize] = if side == "bare" && flap == 20 {
            &[7]
        } else {
            &[]
        };
        assert_eq!(back, want, "{side} {flap}");
        for k in back {
            let cl = |k: usize| points[k]["CL"].as_f64().unwrap();
            assert!((points[k]["alpha"].as_f64().unwrap() - 14.0).abs() < 1e-9);
            assert!(cl(k) < 0.5 * cl(k - 1) && cl(k) < 0.5 * cl(k + 1));
        }
        v
    };
    let page = volar_testdata::doc_text("docs/stall.md");
    let mut largest = Vec::new();
    for flap in [0, 5, 10, 15, 20] {
        let both = [run("wing", flap), run("bare", flap)];
        let of = |v: &Value, k: &str| v["points"][4][k].as_f64().unwrap();
        let [with, without] = &both;
        assert_eq!(of(with, "alpha").round(), 8.0);
        for v in &both {
            assert_eq!(v["points"][4]["stalled"], json!([]));
            // The moment is the same at every angle that has a solution.
            for p in v["points"].as_array().unwrap() {
                if let Some(cm) = p["Cm"].as_f64() {
                    assert!((cm - of(v, "Cm")).abs() < 1e-12, "{p}");
                }
            }
        }
        // The polars' own departure from the straight line, 3e-6 at most.
        assert!((of(with, "CL") - of(without, "CL")).abs() < 5e-6);
        // Half of the wing has the flap.
        let flap = f64::from(flap);
        assert!((of(with, "Cm") + 0.5 * 0.01 * flap).abs() < 1e-9);
        assert!((of(without, "Cm") + 0.5 * 0.0109 * flap).abs() < 0.5 * 5e-5 * flap + 1e-12);
        let two = |f: &dyn Fn(&Value) -> f64, digits: usize| {
            format!("{:.digits$} | {:.digits$}", f(with), f(without))
        };
        let cl_max = |v: &Value| v["CLmax"]["CL"].as_f64().unwrap();
        let row = format!(
            "| {flap} | {} | {} | {} |\n",
            two(&cl_max, 3),
            two(&|v| v["onset"]["alpha"].as_f64().unwrap(), 1),
            two(&|v| of(v, "Cm") + 0.0, 4),
        );
        assert!(page.contains(&row), "{row}");
        largest.push([cl_max(with), cl_max(without)]);
    }
    assert!(largest[4][0] > largest[0][0] + 0.2 && largest[4][1] < largest[0][1] - 0.1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T3768: `volar stall` warns when strips that stall by the largest lift are
/// turned by a control without a flap table, once over several deflections; the
/// JSON's `no_flap_table` has the same sentence.
#[test]
fn a_flap_without_a_table_is_told() {
    let dir = scratch("told");
    let side = std::fs::read_to_string(dir.join("wing.polars")).unwrap();
    let bare: Vec<&str> = side.lines().filter(|l| !l.starts_with("flap ")).collect();
    std::fs::write(dir.join("bare.polars"), bare.join("\n") + "\n").unwrap();
    let note = "the side file has no flap table for flap: the strips it turns stall as the \
                section as drawn does, so the largest CL isn't the flapped wing's; see \
                https://github.com/KAISHI0424/VOLAR/blob/main/docs/stall.md#without-a-flap-table";
    let run = |side: &str, flap: &str, more: &[&str]| {
        let polars = format!("--polars={side}.polars");
        let control = format!("--control=flap={flap}");
        let args = ["stall", "wing.avl", &polars, &control];
        volar(&dir, &[&args[..], more].concat())
    };
    let all = "--alpha=0:20:11";
    for (side, flap, alphas, told) in [
        ("wing", "10", all, false),
        ("bare", "0", all, false),
        ("bare", "10", all, true),
        ("bare", "-5", all, true),
        // Only strips inboard of the flap (1-8) stall by 20 deg.
        ("bare", "-10", all, false),
        // Less than a degree.
        ("bare", "0.9", all, false),
        // Nothing stalls.
        ("bare", "10", "--alpha=0:8:5", false),
        ("wing", "0,10,20", all, false),
        ("bare", "0,10,20", all, true),
    ] {
        let what = format!("{side} {flap} {alphas}");
        let (_, csv, err) = run(side, flap, &[alphas]);
        let lines = err.lines().filter(|l| l.contains("flap table"));
        let want = format!("volar stall: warning: {note}");
        assert_eq!(lines.collect::<Vec<_>>(), vec![want; told.into()], "{what}");
        // `-q` keeps this command's warnings.
        let (_, quiet, again) = run(side, flap, &[alphas, "-q"]);
        assert_eq!((quiet, again), (csv, err), "{what}");
        let (_, json, _) = run(side, flap, &[alphas, "--json", "-q"]);
        let v: Value = serde_json::from_str(&json).unwrap();
        let key = json!({"controls": ["flap"], "note": note});
        let rows = match v.get("deflections") {
            Some(rows) => rows.as_array().unwrap().clone(),
            None => vec![v.clone()],
        };
        for (k, row) in rows.iter().enumerate() {
            let here = told && (rows.len() == 1 || k > 0);
            assert_eq!(
                row.get("no_flap_table"),
                here.then_some(&key),
                "{what} row {k}"
            );
        }
        assert!(rows.len() == 1 || v.get("no_flap_table").is_none());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A copy of the data's folder.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "volar-stall-flaps-{tag}-{}",
        volar_testdata::test_id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for e in std::fs::read_dir(data()).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, d.join(p.file_name().unwrap())).unwrap();
    }
    d
}

fn volar(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::cargo_bin("volar")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

fn polar(name: &str) -> PolarSet {
    let csv = std::fs::read_to_string(data().join(name)).unwrap();
    let mut sets = volar_io::polar::read_polar_csv(&csv).unwrap();
    assert_eq!(sets.len(), 1, "{name}");
    sets.remove(0)
}

/// The polar at `flap` degrees, row by row between the table's.
fn polar_at(flap: f64) -> PolarSet {
    let (lo, hi, t) = if flap <= 10.0 {
        (polar("up.csv"), polar("ten.csv"), flap / 10.0)
    } else {
        (polar("ten.csv"), polar("twenty.csv"), (flap - 10.0) / 10.0)
    };
    let mid = |a: &[f64], b: &[f64]| -> Vec<f64> {
        a.iter().zip(b).map(|(a, b)| a + t * (b - a)).collect()
    };
    PolarSet {
        cl: mid(&lo.cl, &hi.cl),
        cd: mid(&lo.cd, &hi.cd),
        cm: mid(&lo.cm, &hi.cm),
        ..lo
    }
}

fn mesh() -> (volar_io::avl::AvlFile, Mesh) {
    let file = volar_io::case::load(&data().join("wing.avl")).unwrap().avl;
    let mesh = Mesh::from_avl(&file, &data(), false).unwrap();
    (file, mesh)
}

/// The strips whose middle is on an outer panel (|y| > 2), which the flap
/// moves.
fn outer(mesh: &Mesh) -> Vec<bool> {
    mesh.strips
        .iter()
        .map(|s| (s.le.y + 0.5 * s.width).abs() > 2.0)
        .collect()
}

#[test]
fn volar_stall_is_the_librarys_sweep_on_the_flapped_polars() {
    let d = scratch("sweep");
    let (file, mesh) = mesh();
    let xyz = file.header.xyz_ref;
    let prep = Prepared::new(&file, &mesh, 0.0, xyz, xyz).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    let on = |j| StripSection::on_lattice(polar("up.csv"), lattice_slope(&mesh, j)).unwrap();
    let base: Vec<_> = (0..mesh.strips.len()).map(|j| Some(on(j))).collect();
    let table = FlapTable::new(
        vec![0.0, 10.0, 20.0],
        vec![polar("up.csv"), polar("ten.csv"), polar("twenty.csv")],
    )
    .unwrap();
    let alphas: Vec<f64> = (0..=10).map(|k| 2.0 * f64::from(k)).collect();
    let radians: Vec<f64> = alphas.iter().map(|a| a.to_radians()).collect();
    let mut largest = Vec::new();
    for flap in [0.0, 5.0, 10.0, 17.5] {
        let state = volar_aero::OperatingPoint {
            alpha: 0.0,
            beta: 0.0,
            wrot: volar_geom::Vec3::ZERO,
            delcon: vec![flap],
            mach: 0.0,
            xyz_ref: xyz,
            cdref: 0.0,
        };
        let sections = flapped_sections(&mesh, &base, 0, &table, &[flap]).unwrap();
        let opts = DecamberOptions {
            follow: true,
            ..DecamberOptions::default()
        };
        let sweep = stall_sweep(&prep, &mesh, &camber, &state, &radians, &sections, opts);
        let control = format!("flap={flap}");
        let args = ["stall", "wing.avl", "--alpha=0:20:11", "--control"];
        let args = [&args[..], &[&control, "--json", "-q"]].concat();
        let (code, out, err) = volar(&d, &args);
        assert_eq!(code, Some(0), "{flap}: {err}");
        assert!(err.starts_with("volar stall: warning: section polars read past"));
        let v: Value = serde_json::from_str(&out).unwrap();
        let points = v["points"].as_array().unwrap();
        assert_eq!(points.len(), alphas.len());
        let mut most = 0;
        for (k, p) in points.iter().enumerate() {
            let at = format!("flap {flap}, alpha {}", alphas[k]);
            let want = sweep.points[k].solution.as_ref().unwrap();
            // A flat wing: its strips' lift over Sref.
            let lift = want.cl.iter().zip(&mesh.strips);
            let lift: f64 = lift.map(|(cl, s)| cl * (s.chord * s.width)).sum();
            let cl = lift / file.header.sref;
            assert_eq!(p["alpha"], json!(alphas[k]), "{at}");
            assert_eq!(p["CL"], json!(cl), "{at}");
            let past: Vec<usize> = stall_margins(&sections, want)
                .iter()
                .enumerate()
                .filter(|(_, m)| m.is_some_and(|m| m < 0.0))
                .map(|(j, _)| j + 1)
                .collect();
            assert_eq!(p["stalled"], json!(past), "{at}");
            most = most.max(past.len());
        }
        assert!(most > 10, "flap {flap}: at most {most} strips stall");
        largest.push(v["CLmax"]["CL"].as_f64().unwrap());
        // Without its flap lines the side file gives the flapped strips the
        // unflapped polar: the same lattice, another lift past stall.
        std::fs::write(
            d.join("plain.polars"),
            "Wing, 1, up.csv\nWing, 2, up.csv\nWing, 3, up.csv\n",
        )
        .unwrap();
        let (_, plain, _) = volar(&d, &[&args[..], &["--polars=plain.polars"]].concat());
        let plain: Value = serde_json::from_str(&plain).unwrap();
        let last = |v: &Value, key: &str| v["points"][10][key].clone();
        assert_eq!(last(&v, "CL_lattice"), last(&plain, "CL_lattice"));
        assert_eq!(last(&v, "CL") == last(&plain, "CL"), flap == 0.0, "{flap}");
    }
    assert!(largest[1] > largest[0] && largest[2] > largest[1]);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn volar_solve_puts_each_strip_on_its_deflections_polar() {
    let d = scratch("solve");
    let (_, mesh) = mesh();
    let outer = outer(&mesh);
    assert_eq!(outer.iter().filter(|o| **o).count(), mesh.strips.len() / 2);
    for (alpha, flap) in [
        (6.0, 0.0),
        (6.0, 5.0),
        (18.0, 5.0),
        (16.0, 10.0),
        // Reached by way of states with a little more or less lift (T2729).
        (16.4, 10.0),
        (17.0, 10.0),
        (18.0, 10.0),
        (15.0, 17.5),
    ] {
        let at = format!("alpha {alpha}, flap {flap}");
        let (alpha_arg, control) = (format!("--alpha={alpha}"), format!("--control=flap={flap}"));
        let args = [
            "solve",
            "wing.avl",
            &alpha_arg,
            &control,
            "--polars=wing.polars",
        ];
        let (code, out, _) = volar(&d, &[&args[..], &["--decamber", "--json"]].concat());
        assert_eq!(code, Some(0), "{at}");
        let v: Value = serde_json::from_str(&out).unwrap();
        let strips = v["cases"][0]["decambered"]["strips"].as_array().unwrap();
        assert_eq!(strips.len(), mesh.strips.len());
        for (j, s) in strips.iter().enumerate() {
            let here = polar_at(if outer[j] { flap } else { 0.0 });
            let num = |key: &str| s[key].as_f64().unwrap();
            let on = here.at_alpha(num("alpha_eff")).unwrap().cl;
            let off = num("cl") - on;
            assert!(off.abs() <= 1e-9, "{at}: strip {}: {off:e} off", j + 1);
            // The rows' largest lift: 14 deg less 0.2 per degree of flap, on
            // the table's rows of whole degrees.
            if outer[j] && [0.0, 5.0, 10.0].contains(&flap) {
                let peak = 14.0 - 0.2 * flap;
                let got = num("alpha_stall");
                assert!((got - peak).abs() <= 1.0, "{at}: strip {}: {got}", j + 1);
            } else if !outer[j] {
                assert_eq!(num("alpha_stall"), 14.0, "{at}: strip {}", j + 1);
            }
        }
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// T2729: between the stalls of a flapped strip and the one beside it, a
/// state is reached by way of the states around it, so every angle of these
/// sweeps solves.
#[test]
fn every_angle_between_two_strips_stalls_solves() {
    for (flap, alphas, points) in [
        ("flap=10", "0:20:21", 21),
        ("flap=15", "0:15:16,15:19:17", 33),
    ] {
        let args = ["stall", "wing.avl", "--alpha", alphas, "--control", flap];
        let (code, out, err) = volar(&data(), &[&args[..], &["--json"]].concat());
        assert_eq!(code, Some(0), "{flap}: {err}");
        assert!(!err.contains("did not solve"), "{flap}: {err}");
        let v: Value = serde_json::from_str(&out).unwrap();
        let rows = v["points"].as_array().unwrap();
        assert_eq!(rows.len(), points, "{flap}");
        for r in rows {
            assert!(r["CL"].is_f64(), "{flap}: {r}");
        }
    }
}

/// T2735: of the solutions past the peak the one with the least change of
/// decambering counts, so no angle's lift falls out of line with the angles
/// beside it (it did by up to 1.09 of CL), and both halves of the wing stall
/// alike. That holds up to 18.75 deg. From there on the polars, which fall
/// faster with every degree, leave no state near the last one, and the lift
/// jumps (T3492).
#[test]
fn no_angle_past_stall_falls_out_of_line() {
    // The largest step of CL between angles 0.25 deg apart: its bound up to
    // 18.75 deg, and the one found up to 20 deg.
    for (flap, bound, far) in [
        ("flap=0", 0.06, 0.234),
        ("flap=5", 0.18, 0.301),
        ("flap=10", 0.13, 0.121),
        ("flap=15", 0.21, 0.542),
    ] {
        let args = ["stall", "wing.avl", "--alpha", "13:20:29", "--control"];
        let (code, out, err) = volar(&data(), &[&args[..], &[flap, "--json"]].concat());
        assert_eq!(code, Some(0), "{flap}: {err}");
        let v: Value = serde_json::from_str(&out).unwrap();
        let rows = v["points"].as_array().unwrap();
        let cl: Vec<f64> = rows.iter().map(|r| r["CL"].as_f64().unwrap()).collect();
        let mut largest = 0.0_f64;
        for (pair, row) in cl.windows(2).zip(&rows[1..]) {
            let (step, at) = ((pair[1] - pair[0]).abs(), row["alpha"].as_f64().unwrap());
            assert!(step <= bound || at > 18.76, "{flap}: {step} to {at}");
            largest = largest.max(step);
        }
        assert!((largest - far).abs() < 1e-3, "{flap}: {largest}");
        // Newton's steps alone do not get to all of them.
        assert!(rows.iter().any(|r| r["on_branch"] == false), "{flap}");
        for r in rows {
            let strips = r["stalled"].as_array().unwrap().iter();
            let mut strips: Vec<u64> = strips.map(|s| s.as_u64().unwrap()).collect();
            // Strips 1 to 16 are the right half, 17 to 32 their images.
            let mut images: Vec<u64> = strips.iter().map(|s| (s + 15) % 32 + 1).collect();
            strips.sort_unstable();
            images.sort_unstable();
            assert_eq!(strips, images, "{flap}, alpha {}", r["alpha"]);
        }
        if flap == "flap=10" {
            // 16.5 deg, where the largest change of any strip chose 1.07.
            let at = rows.iter().position(|r| r["alpha"] == json!(16.5)).unwrap();
            for beside in [cl[at - 1], cl[at + 1]] {
                assert!((cl[at] - beside).abs() < 0.05, "{} by {beside}", cl[at]);
            }
        }
    }
}

/// T3042: `volar solve --decamber` goes up from 0 deg a degree at a time, so
/// past the peak too it gives `volar stall`'s lift and stalled strips at the
/// same angles in whole degrees from 0, bit for bit.
#[test]
fn volar_solve_is_volar_stall_in_whole_degrees() {
    for (flap, first) in [("flap=0", 17), ("flap=10", 16)] {
        let args = ["stall", "wing.avl", "--alpha=0:20:21", "--control", flap];
        let (code, out, _) = volar(&data(), &[&args[..], &["--json", "-q"]].concat());
        assert_eq!(code, Some(0), "{flap}");
        let stall: Value = serde_json::from_str(&out).unwrap();
        for alpha in [8, 16, 17, 18, 19, 20] {
            let at = format!("{flap}, alpha {alpha}");
            let state = [format!("--alpha={alpha}"), format!("--control={flap}")];
            let args = ["solve", "wing.avl", "--polars=wing.polars", "--decamber"];
            let more = [&*state[0], &*state[1], "--json", "-q"];
            let (code, out, err) = volar(&data(), &[&args[..], &more].concat());
            assert_eq!(code, Some(0), "{at}: {err}");
            let v: Value = serde_json::from_str(&out).unwrap();
            let solved = &v["cases"][0]["decambered"];
            let point = &stall["points"][alpha];
            assert!(point["CL"].is_f64() && solved["CL"] == point["CL"], "{at}");
            assert_eq!(solved["stalled"], point["stalled"], "{at}");
            let past = point["stalled"].as_array().unwrap();
            assert_eq!(past.is_empty(), alpha < first, "{at}");
        }
    }
}

/// docs/stall.md's example is what the program prints.
#[test]
fn the_page_shows_the_commands_output() {
    let page = volar_testdata::doc_text("docs/stall.md");
    let at = page.find("--control flap=10` finds:").unwrap();
    let block = page[at..].split("```text\n").nth(1).unwrap();
    let block = block.split("```").next().unwrap();
    let args = ["stall", "wing.avl", "--alpha", "0:20:11", "--control"];
    let mut shown = String::new();
    for flap in ["flap=0", "flap=10"] {
        let (code, _, err) = volar(&data(), &[&args[..], &[flap]].concat());
        assert_eq!(code, Some(0));
        let lines: Vec<&str> = err.lines().skip(1).collect();
        shown.push_str(&format!("{flap}\n{}\n", lines.join("\n")));
    }
    assert_eq!(block, shown);
}

/// T2711: with `--karman-tsien` the tables are measured at Mach 0: each strip
/// lies on its table's rows taken to the case's Mach number by the rule, the
/// flap table's too; at Mach 0 the option changes no strip.
#[test]
fn mach_zero_tables_with_the_karman_tsien_rule() {
    use volar_aero::compress::karman_tsien;
    let d = scratch("karman");
    let (_, mesh) = mesh();
    let outer = outer(&mesh);
    let solve = |args: &[&str]| -> Value {
        let base = ["solve", "wing.avl", "--polars=wing.polars", "--decamber"];
        let (code, out, err) = volar(&d, &[&base[..], &["--json", "-q"], args].concat());
        assert_eq!(code, Some(0), "{args:?}: {err}");
        let mut v: Value = serde_json::from_str(&out).unwrap();
        v["cases"][0]["decambered"].take()
    };
    for (alpha, flap) in [(4.0, 0.0), (4.0, 10.0), (13.5, 0.0)] {
        let at = format!("alpha {alpha}, flap {flap}");
        let state = [format!("--alpha={alpha}"), format!("--control=flap={flap}")];
        let with = |more: &[&str]| solve(&[&[&*state[0], &*state[1]], more].concat());
        let got = with(&["--mach=0.5", "--karman-tsien"]);
        let mut most = 0.0_f64;
        for (j, s) in got["strips"].as_array().unwrap().iter().enumerate() {
            let mut here = polar_at(if outer[j] { flap } else { 0.0 });
            let raw = here.clone();
            here.cl.iter_mut().for_each(|c| *c = karman_tsien(*c, 0.5));
            let num = |key: &str| s[key].as_f64().unwrap();
            let on = |p: &PolarSet| p.at_alpha(num("alpha_eff")).unwrap().cl;
            let off = num("cl") - on(&here);
            assert!(off.abs() <= 1e-9, "{at}: strip {}: {off:e} off", j + 1);
            most = most.max((num("cl") - on(&raw)).abs());
        }
        assert!(most > 0.02, "{at}: the rule moves the polars by {most}");
        assert_ne!(got, with(&["--mach=0.5"]), "{at}");
        assert_eq!(
            with(&["--mach=0", "--karman-tsien"]),
            with(&["--mach=0"]),
            "{at}"
        );
    }
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_deflection_outside_the_table() {
    let d = scratch("outside");
    let (_, mesh) = mesh();
    let first = outer(&mesh).iter().position(|o| *o).unwrap() + 1;
    // T4023: with the strip's surface and place.
    let y = mesh.strips[first - 1].le.y;
    assert!(y > 0.0, "{y}");
    let why = |flap: &str| {
        format!(
            "strip {first} (Wing, y {y:.4}): flap deflection {flap} deg is outside its flap \
             table's 0 to 20 deg"
        )
    };
    for flap in ["20.5", "-1"] {
        let control = format!("--control=flap={flap}");
        let (code, out, err) = volar(&d, &["stall", "wing.avl", "--alpha=0", &control]);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{flap}");
        let want = format!("volar stall: run case 1 of wing.avl: {}\n", why(flap));
        assert_eq!(err, want);
        let args = ["solve", "wing.avl", "--alpha=0", &control, "--decamber"];
        let (code, out, err) = volar(&d, &[&args[..], &["--polars=wing.polars", "-q"]].concat());
        assert_eq!((code, out.as_str()), (Some(1), ""), "{flap}");
        let want = format!(
            "volar solve: run case 1 of wing.avl: --decamber: {}",
            why(flap)
        );
        assert_eq!(err.lines().last(), Some(want.as_str()));
    }
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn the_other_commands_refuse_flap_tables() {
    let d = scratch("refused");
    let why = "wing.polars: line 4: flap tables are only read by `volar stall`, `volar solve \
               --decamber` and `volar check`";
    for args in [
        &["solve", "wing.avl"][..],
        &["solve", "wing.avl", "--json"],
        &["derivs", "wing.avl"],
        &["hinge", "wing.avl"],
        &["shear", "wing.avl"],
        &["trim", "wing.avl", "--cl=0.3"],
        &["grid", "wing.avl", "--vary=alpha=0:1:2"],
        &["polars", "wing.avl", "--alpha=0"],
    ] {
        let (code, out, err) = volar(&d, &[args, &["--polars=wing.polars"]].concat());
        assert_eq!((code, out.as_str()), (Some(1), ""), "{args:?}: {err}");
        assert!(err.trim_end().ends_with(why), "{args:?}: {err}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// T2728: without a run file the message says what the run cases are for:
/// the Reynolds numbers here, the eigenvalues in `volar modes`; a missing
/// `--run` file is named the same way by all three.
#[test]
fn a_model_without_a_run_file() {
    let d = scratch("no-run");
    std::fs::remove_file(d.join("wing.run")).unwrap();
    let page = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md";
    let reynolds = "the strips' Reynolds numbers need its run cases (velocity, density)";
    let eigenvalues = "the eigenvalues need its run cases (mass, inertia, velocity)";
    for (args, why) in [
        (&["stall", "wing.avl", "--alpha=0"][..], reynolds),
        (
            &["polars", "wing.avl", "--alpha=0", "--polars=wing.polars"],
            reynolds,
        ),
        (&["modes", "wing.avl"], eigenvalues),
    ] {
        let verb = args[0];
        let (code, out, err) = volar(&d, args);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{verb}");
        let want =
            format!("volar {verb}: wing.run: can't be read; {why}; how to write one: {page}\n");
        assert_eq!(err, want);
        let (code, out, err) = volar(&d, &[args, &["--run=none.run"]].concat());
        assert_eq!((code, out.as_str()), (Some(1), ""), "{verb}");
        let want = format!("volar {verb}: can't read none.run: ");
        assert!(err.starts_with(&want), "{err}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn volar_check_names_the_tables() {
    let d = scratch("check");
    let (code, with, err) = volar(&d, &["check", "wing.avl"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    let line = "wing.polars: flap table: control flap, 3 deflections from 0 to 20 deg\n";
    assert!(with.contains(line), "{with}");
    let (_, json_with, _) = volar(&d, &["check", "wing.avl", "--polars=wing.polars", "--json"]);

    let side = std::fs::read_to_string(d.join("wing.polars")).unwrap();
    let plain: String = side.split_inclusive('\n').take(3).collect();
    std::fs::write(d.join("wing.polars"), &plain).unwrap();
    let (_, without, _) = volar(&d, &["check", "wing.avl"]);
    assert_eq!(with.replace(line, ""), without);
    let (_, json_without, _) = volar(&d, &["check", "wing.avl", "--polars=wing.polars", "--json"]);
    let parse = |t: &str| -> Value { serde_json::from_str(t).unwrap() };
    let mut v = parse(&json_with);
    let flaps = v["polars"].as_object_mut().unwrap().remove("flaps");
    let want = json!([{"control": "flap", "deflections": [0.0, 10.0, 20.0]}]);
    assert_eq!(flaps, Some(want));
    assert_eq!(v, parse(&json_without));

    // One deflection is a table too.
    std::fs::write(
        d.join("wing.polars"),
        format!("{plain}flap flap, 2.5 = up.csv\n"),
    )
    .unwrap();
    let (_, one, _) = volar(&d, &["check", "wing.avl"]);
    assert!(
        one.contains("control flap, 1 deflection from 2.5 to 2.5 deg\n"),
        "{one}"
    );

    // What is wrong with a flap line stops the check at that line.
    for (text, problem) in [
        (
            format!("{plain}flap slat, 0 = up.csv\n"),
            "wing.polars:4: error: ",
        ),
        (
            format!("swept\n{side}"),
            "wing.polars:5: error: flap tables don't go with the `swept` line\n",
        ),
    ] {
        std::fs::write(d.join("wing.polars"), text).unwrap();
        let (code, out, _) = volar(&d, &["check", "wing.avl"]);
        assert_eq!(code, Some(1));
        assert!(out.contains(problem), "{out}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// T3006: a trim reads no flap tables, so `--trim-with-polars` refuses a
/// side file that has them, for a case that needs no trim too.
#[test]
fn a_trim_with_flap_tables_is_refused() {
    let d = scratch("trim");
    let args = ["stall", "wing.avl", "--alpha=0", "-q"];
    assert_eq!(volar(&d, &args).0, Some(0));
    let (code, out, err) = volar(&d, &[&args[..], &["--trim-with-polars"]].concat());
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert_eq!(
        err,
        "volar stall: a trim with the polars can't read the side file's flap tables\n"
    );
    std::fs::remove_dir_all(&d).unwrap();
}

/// T3715: docs/stall.md's dropped wing: the lines and every number of its
/// table are the program's, in steps of 2, 1 and 0.1 deg.
#[test]
fn the_page_shows_what_the_ailerons_do() {
    let page = volar_testdata::doc_text("docs/stall.md");
    let part = page.split("### A wing drops").nth(1).unwrap();
    let block = part.split("```text\n").nth(1).unwrap();
    let block = block.split("```").next().unwrap();
    let rows: Vec<Vec<&str>> = part
        .lines()
        .skip_while(|l| !l.starts_with("|----"))
        .skip(1)
        .take_while(|l| l.starts_with('|'))
        .map(|l| l.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    assert_eq!(rows.len(), 5);
    let dir = volar_testdata::workspace_root().join("tests/data/dropped-wing");
    let sweep = |alphas: &str| {
        let alphas = format!("--alpha={alphas}");
        let (code, out, err) = volar(&dir, &["stall", "wing.avl", &alphas, "--damping"]);
        assert_eq!(code, Some(0), "{err}");
        (out, err)
    };
    let sweeps = [("2", "0:18:10"), ("1", "0:18:19"), ("0.1", "0:18:181")]
        .map(|(step, alphas)| (step, sweep(alphas)));
    let told = sweeps[0].1.1.lines().skip(2);
    let told: Vec<&str> = told
        .map(|l| l.strip_prefix("volar stall: ").unwrap())
        .collect();
    assert_eq!(block.lines().collect::<Vec<_>>(), told);
    for row in rows {
        let (_, (out, _)) = sweeps.iter().find(|(step, _)| *step == row[1]).unwrap();
        let mut lines = out.lines().map(|l| l.split(',').collect::<Vec<_>>());
        let head = lines.next().unwrap();
        let at: f64 = row[0].parse().unwrap();
        let state = lines
            .find(|l| (l[0].parse::<f64>().unwrap() - at).abs() < 1e-9)
            .unwrap();
        for (name, shown) in ["Clp", "Cl_d(aileron)", "Cn_d(aileron)"]
            .iter()
            .zip(&row[2..])
        {
            let k = head.iter().position(|h| h == name).unwrap();
            let decimals = shown.split('.').nth(1).unwrap().len();
            let value: f64 = state[k].parse().unwrap();
            assert_eq!(format!("{value:.decimals$}"), *shown, "{row:?} {name}");
        }
    }
}
