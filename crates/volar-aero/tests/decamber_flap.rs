//! T1040 (plan D7): decambering with a flap. A flat wing of span 8 and
//! chord 1 (three sections, at y = 0, 2 and 4) carries a flap (hinge at
//! 75 % chord, gain 1) on its outer panel only. The section polar
//! depends on the flap deflection through a flap table
//! (`volar_aero::decamber::FlapTable`) at 0, 10 and 20 deg: the lift
//! shifts by 0.045 per degree of flap and the stall angle comes 0.2 deg
//! earlier per degree. `flapped_sections` gives each strip the flap
//! moves the table's polar at its deflection, and the decambered state
//! puts each flapped strip's lift on that polar: at 10 deg (a table
//! entry) on the 10 deg polar itself, at 5 deg on the row-by-row blend of
//! the 0 and 10 deg polars, both to 1e-9 (the Newton tolerance is 1e-10).
//! Inner strips keep the unflapped polar.

use volar_aero::decamber::{
    DecamberError, DecamberOptions, Decambered, FlapTable, FlapTableProblem, StripSection,
    decamber, flapped_sections, strip_deflection,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::parse_avl;
use volar_io::polar::PolarSet;

const AVL: &str = "Flapped wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
                   SURFACE\nWing\n8 1.0 16 1.0\nYDUPLICATE\n0.0\n\
                   SECTION\n0 0 0 1 0\n\
                   SECTION\n0 2 0 1 0\nCONTROL\nflap 1.0 0.75 0 0 0 1\n\
                   SECTION\n0 4 0 1 0\nCONTROL\nflap 1.0 0.75 0 0 0 1\n";

/// The polar at flap deflection `d` (degrees) on rows every degree from
/// -20 to 30: linear (2 pi) up to the stall angle `14 - 0.2 d`, a
/// rounded fall after it, shifted up by `0.045 d`.
fn polar(d: f64) -> PolarSet {
    let two_pi = 2.0 * std::f64::consts::PI;
    let stall = 14.0 - 0.2 * d;
    let alpha: Vec<f64> = (-20..=30).map(f64::from).collect();
    let cl = alpha
        .iter()
        .map(|&a| {
            let lin = two_pi * a.min(stall).to_radians();
            let past = (a - stall).max(0.0);
            lin - 0.02 * past * past + 0.045 * d
        })
        .collect();
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        cd: vec![0.01; alpha.len()],
        cm: vec![-0.01 * d; alpha.len()],
        cl,
        alpha,
    }
}

fn table() -> FlapTable {
    FlapTable::new(
        vec![0.0, 10.0, 20.0],
        vec![polar(0.0), polar(10.0), polar(20.0)],
    )
    .unwrap()
}

struct Wing {
    mesh: Mesh,
    prep: Prepared,
    camber: volar_aero::decamber::StripCamber,
}

fn wing() -> Wing {
    let file = parse_avl(AVL).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let r = [0.25, 0.0, 0.0];
    let prep = Prepared::new(&file, &mesh, 0.0, r, r).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    Wing { mesh, prep, camber }
}

fn solve(w: &Wing, sections: &[Option<StripSection>], alpha_deg: f64, flap: f64) -> Decambered {
    let p = OperatingPoint {
        alpha: alpha_deg.to_radians(),
        beta: 0.0,
        wrot: Vec3::ZERO,
        delcon: vec![flap],
        mach: 0.0,
        xyz_ref: [0.25, 0.0, 0.0],
        cdref: 0.0,
    };
    let cl0 = w.prep.strip_cl0(&w.mesh, &p, &[]);
    let s = w
        .camber
        .matrix(&w.mesh, volar_aero::vinfab(p.alpha, 0.0).v, Vec3::ZERO);
    let start = vec![0.0; w.mesh.strips.len()];
    decamber(&cl0, &s, sections, &start, DecamberOptions::default()).unwrap()
}

/// The flapped strips: those on the outer panel (|y| > 2).
fn outer(w: &Wing, j: usize) -> bool {
    (w.mesh.strips[j].le.y + 0.5 * w.mesh.strips[j].width).abs() > 2.0
}

#[test]
fn flapped_strips_sit_on_their_deflections_polar() {
    let w = wing();
    let n = w.mesh.strips.len();
    let base = vec![Some(StripSection::new(polar(0.0)).unwrap()); n];
    let plain = solve(&w, &base, 6.0, 0.0);
    for (flap, want) in [(10.0, polar(10.0)), (5.0, table().polar_at(5.0).unwrap())] {
        let sections = flapped_sections(&w.mesh, &base, 0, &table(), &[flap]).unwrap();
        let d = solve(&w, &sections, 6.0, flap);
        let mut flapped = 0;
        for j in 0..n {
            let moved = outer(&w, j);
            let defl = strip_deflection(&w.mesh, j, 0, &[flap]);
            assert_eq!(defl, if moved { flap } else { 0.0 }, "strip {j}");
            let sec = sections[j].as_ref().unwrap();
            let polar_here = if moved {
                &want
            } else {
                &base[j].as_ref().unwrap().polar
            };
            assert_eq!(&sec.polar, polar_here, "strip {j}");
            let eff = sec.sees(d.cl[j], d.delta[j]).to_degrees();
            let on = polar_here.at_alpha(eff).unwrap().cl;
            assert!(
                (d.cl[j] - on).abs() <= 1e-9,
                "{flap}: strip {j}: {} vs {on}",
                d.cl[j]
            );
            if moved {
                flapped += 1;
                // The flap raises the strip's lift (least at the tip).
                assert!(
                    d.cl[j] > plain.cl[j] + 0.004 * flap,
                    "{flap}: strip {j}: {} vs {}",
                    d.cl[j],
                    plain.cl[j]
                );
            }
        }
        assert_eq!(flapped, n / 2);
    }
}

/// T1594: the same table and sections from a side file's flap line, written
/// and read back: equal bit for bit, the solved state too.
#[test]
fn the_table_from_files_is_the_one_in_code() {
    use volar_aero::side_flaps::{SideFlap, read_side_file_with_flaps, write_flap_line};
    let dir = std::env::temp_dir().join(format!("volar-flap-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let names = ["up.csv", "ten.csv", "twenty degrees.csv"];
    for (name, d) in names.iter().zip([0.0, 10.0, 20.0]) {
        let csv = volar_io::polar::write_polar_csv(&[polar(d)]);
        std::fs::write(dir.join(name), csv).unwrap();
    }
    let list = [(0.0, names[0]), (10.0, names[1]), (20.0, names[2])];
    let line = write_flap_line("flap", &list).unwrap();
    assert_eq!(
        line,
        "flap flap, 0 = up.csv; 10 = ten.csv; 20 = twenty degrees.csv\n"
    );
    let side = format!("Wing, 1, up.csv\n{line}Wing, 2, up.csv\n\nWing, 3, up.csv\n");
    let file = parse_avl(AVL).unwrap();
    let (polars, flaps) = read_side_file_with_flaps(&side, &file, &dir).unwrap();
    let want = SideFlap {
        control: 0,
        table: table(),
    };
    assert_eq!(flaps, [want]);
    assert_eq!(polars.sections, [[Some(0); 3]]);
    assert_eq!(polars.tables, [[polar(0.0)]]);

    let w = wing();
    let n = w.mesh.strips.len();
    let base = vec![Some(StripSection::new(polar(0.0)).unwrap()); n];
    for flap in [5.0, 10.0, 17.5] {
        let sections = flapped_sections(&w.mesh, &base, 0, &table(), &[flap]).unwrap();
        let read = &flaps[0];
        let from_files =
            flapped_sections(&w.mesh, &base, read.control, &read.table, &[flap]).unwrap();
        assert_eq!(from_files, sections, "{flap}");
        let (a, b) = (
            solve(&w, &sections, 6.0, flap),
            solve(&w, &from_files, 6.0, flap),
        );
        assert_eq!((a.cl, a.delta), (b.cl, b.delta), "{flap}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn blends_and_table_entries() {
    let t = table();
    assert_eq!(t.deflections(), [0.0, 10.0, 20.0]);
    assert_eq!(t.polar_at(20.0).unwrap(), polar(20.0));
    let mid = t.polar_at(15.0).unwrap();
    for k in 0..mid.alpha.len() {
        let (a, b) = (polar(10.0), polar(20.0));
        assert!((mid.cl[k] - 0.5 * (a.cl[k] + b.cl[k])).abs() <= 1e-15);
        assert!((mid.cm[k] - 0.5 * (a.cm[k] + b.cm[k])).abs() <= 1e-15);
    }
    assert_eq!(t.polar_at(-0.5), None);
    assert_eq!(t.polar_at(20.5), None);
    assert_eq!(t.polar_at(f64::NAN), None);
}

#[test]
fn errors() {
    let w = wing();
    let base = vec![Some(StripSection::new(polar(0.0)).unwrap()); w.mesh.strips.len()];
    let e = flapped_sections(&w.mesh, &base, 0, &table(), &[25.0]).unwrap_err();
    let first = (0..w.mesh.strips.len()).find(|&j| outer(&w, j)).unwrap();
    assert_eq!(
        e,
        DecamberError::FlapOutside {
            strip: first,
            deflection: 25.0,
            range: (0.0, 20.0)
        }
    );
    assert_eq!(
        e.to_string(),
        format!(
            "strip {}: flap deflection 25 deg is outside its flap table's 0 to 20 deg",
            first + 1
        )
    );
    let cases: [(Vec<f64>, Vec<PolarSet>, FlapTableProblem, &str); 5] = [
        (
            vec![],
            vec![],
            FlapTableProblem::Empty,
            "flap table: no deflections",
        ),
        (
            vec![0.0, 10.0],
            vec![polar(0.0)],
            FlapTableProblem::Counts {
                deflections: 2,
                polars: 1,
            },
            "flap table: 2 deflections but 1 polars",
        ),
        (
            vec![0.0, f64::NAN],
            vec![polar(0.0), polar(10.0)],
            FlapTableProblem::NotFinite,
            "flap table: a deflection is not a finite number",
        ),
        (
            vec![0.0, 10.0, 10.0],
            vec![polar(0.0), polar(10.0), polar(20.0)],
            FlapTableProblem::NotIncreasing {
                previous: 10.0,
                next: 10.0,
            },
            "flap table: deflections must increase: 10 after 10",
        ),
        (
            vec![0.0, 10.0],
            vec![polar(0.0), {
                let mut p = polar(10.0);
                p.alpha[3] += 0.5;
                p
            }],
            FlapTableProblem::AlphaRows {
                deflection: 10.0,
                first: 0.0,
            },
            "flap table: the polar at 10 deg has other alpha rows than the one at 0 deg",
        ),
    ];
    for (d, p, problem, text) in cases {
        let e = FlapTable::new(d, p).unwrap_err();
        assert_eq!(e, DecamberError::BadFlapTable(problem));
        assert_eq!(e.to_string(), text);
    }
}

/// With `SgnDup` -1 (an aileron) the image side reads the opposite
/// deflection; with +1 (the flap above) both sides read the same.
#[test]
fn aileron_images_read_opposite() {
    let text = AVL.replace("0 0 0 1\n", "0 0 0 -1\n");
    assert_eq!(text.matches("0 0 0 -1\n").count(), 2);
    let file = parse_avl(&text).unwrap();
    let mesh = Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let flap = wing().mesh;
    let mut seen = [0, 0];
    for j in 0..mesh.strips.len() {
        let image = mesh.surfaces[mesh.strips[j].surface].reflected;
        let a = strip_deflection(&mesh, j, 0, &[7.0]);
        let f = strip_deflection(&flap, j, 0, &[7.0]);
        if f == 0.0 {
            assert_eq!(a, 0.0);
            continue;
        }
        assert_eq!(f, 7.0, "strip {j}");
        assert_eq!(a, if image { -7.0 } else { 7.0 }, "strip {j}");
        seen[usize::from(image)] += 1;
    }
    assert_eq!(seen, [8, 8]);
}
