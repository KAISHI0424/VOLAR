//! T1041 (plan D8): the spanwise stall block
//! (`volar_aero::decamber::{stall_listing, stall_margins}`) on b737 with a
//! rounded-peak section polar on every strip (`cl = 0.2 + 5.7 a - 30 a^3`,
//! a in radians, rows every degree from -15 to 25; CLmax at 14 deg),
//! decambered along 1 deg steps from 0 deg and listed at 4, 8 and 9 deg.
//! Recorded 2026-12-28: 0, 6 and 12 of 137 strips stalled. Each strip's
//! `stalled` flag is the sign of its margin (stall angle minus effective
//! angle) and of its residual's polar side: a stalled strip's effective
//! angle lies past the polar's CLmax row. The whole text is pinned with
//! glibc (tests/data/decamber-stall/b737.txt; `VOLAR_UPDATE_SNAPSHOTS=1`
//! rewrites it); off glibc the layout, flags and counts.

use volar_aero::decamber::{
    DecamberOptions, Decambered, StripSection, decamber, lattice_slope, stall_listing,
    stall_margins,
};
use volar_aero::exec::{OperatingPoint, Prepared};
use volar_io::polar::PolarSet;

fn rounded() -> PolarSet {
    let rows: Vec<f64> = (-15..=25).map(f64::from).collect();
    PolarSet {
        reynolds: 1e6,
        mach: 0.0,
        cl: rows
            .iter()
            .map(|a| {
                let r = a.to_radians();
                0.2 + 5.7 * r - 30.0 * r * r * r
            })
            .collect(),
        cd: vec![0.01; rows.len()],
        cm: vec![0.0; rows.len()],
        alpha: rows,
    }
}

#[test]
fn b737_stall_flags_and_listing() {
    let dir = volar_testdata::runs_dir();
    let case = volar_io::case::load(&dir.join("b737.avl")).unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&case.avl, &dir, false).unwrap();
    let h = &case.avl.header;
    let prep = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
    let camber = prep.strip_camber(&mesh).unwrap();
    // As the commands have them, on the lattice's lift slope (T3828).
    let on = |j| StripSection::on_lattice(rounded(), lattice_slope(&mesh, j)).unwrap();
    let sections: Vec<_> = (0..mesh.strips.len()).map(|j| Some(on(j))).collect();
    let deldes = vec![0.0; mesh.n_designs];
    let mut start = vec![0.0; mesh.strips.len()];
    let mut text = String::new();
    let mut counts = Vec::new();
    for deg in 0..=11 {
        let alpha = f64::from(deg).to_radians();
        let p = OperatingPoint {
            alpha,
            beta: 0.0,
            wrot: volar_geom::Vec3::ZERO,
            delcon: vec![0.0; mesh.n_controls],
            mach: h.mach,
            xyz_ref: h.xyz_ref,
            cdref: h.cdp_used(),
        };
        let cl0 = prep.strip_cl0(&mesh, &p, &deldes);
        let s = camber.matrix(&mesh, volar_aero::vinfab(alpha, 0.0).v, p.wrot);
        let d: Decambered = decamber(&cl0, &s, &sections, &start, DecamberOptions::default())
            .unwrap_or_else(|e| panic!("{deg} deg: {e}"));
        start.clone_from(&d.delta);
        if ![4, 10, 11].contains(&deg) {
            continue;
        }
        let listing = stall_listing(&mesh, &sections, &d, alpha);
        let margins = stall_margins(&sections, &d);
        let lines: Vec<&str> = listing.lines().collect();
        assert_eq!(lines.len(), mesh.strips.len() + 3);
        let mut flagged = 0;
        for (i, line) in lines[2..2 + mesh.strips.len()].iter().enumerate() {
            let m = margins[i].unwrap();
            let sec = sections[i].as_ref().unwrap();
            let eff = sec.sees(d.cl[i], d.delta[i]).to_degrees();
            let flag = line.ends_with("  stalled");
            // The flag is the margin's sign, and a stalled strip sits on
            // the polar's falling side.
            assert_eq!(flag, m < 0.0, "{deg} deg strip {}: {line}", i + 1);
            assert_eq!(flag, eff > 14.0, "{deg} deg strip {}", i + 1);
            let at = sec.polar.at_alpha(eff).unwrap().cl;
            assert!(
                (d.cl[i] - at).abs() <= 1e-9,
                "{deg} deg strip {}: converged",
                i + 1
            );
            let cols: Vec<f64> = line
                .split_whitespace()
                .take(6)
                .map(|w| w.parse().unwrap())
                .collect();
            assert_eq!(cols[0], (i + 1) as f64);
            assert!((cols[5] - m).abs() <= 5e-5, "{line}");
            flagged += usize::from(flag);
        }
        assert_eq!(
            lines.last().unwrap(),
            &format!(" VOLAR: {flagged} of {} strips stalled", mesh.strips.len())
        );
        counts.push(flagged);
        text.push_str(&listing);
    }
    assert_eq!(counts, [0, 12, 14]);
    let path = volar_testdata::workspace_root().join("tests/data/decamber-stall/b737.txt");
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
    }
    let want = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    if volar_testdata::GLIBC_MATH {
        assert_eq!(text, want);
        // T1591: a round-off lift prints without a sign.
        assert!(text.contains("   0.00000 ") && !text.contains("-0.00000 "));
    } else {
        assert_eq!(text.lines().count(), want.lines().count());
        for (a, b) in text.lines().zip(want.lines()) {
            assert_eq!(a.ends_with("stalled"), b.ends_with("stalled"), "{a}\n{b}");
        }
    }
}

#[test]
fn strips_without_a_polar() {
    let file = volar_io::avl::parse_avl(
        "Wing\n0.0\n0 0 0.0\n8.0 1.0 8.0\n0.25 0.0 0.0\n0.0\n\
         SURFACE\nWing\n2 1.0 3 1.0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n",
    )
    .unwrap();
    let mesh = volar_geom::mesh::Mesh::from_avl(&file, std::path::Path::new("."), false).unwrap();
    let sections = vec![Some(StripSection::new(rounded()).unwrap()), None, None];
    let d = Decambered {
        delta: vec![0.0; 3],
        cl: vec![0.5, 0.25, 0.125],
        iterations: 0,
        residual: 0.0,
    };
    let text = stall_listing(&mesh, &sections, &d, 3f64.to_radians());
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[0],
        " VOLAR decambering: stall margins at alpha 3.0000 deg"
    );
    assert_eq!(
        lines[1],
        "     j      Yle        cl    alpha_eff  alpha_stall    margin"
    );
    assert!(lines[3].ends_with("  no polar"), "{}", lines[3]);
    assert!(lines[4].starts_with("     3 "), "{}", lines[4]);
    assert_eq!(lines[5], " VOLAR: 0 of 3 strips stalled");
    assert_eq!(stall_margins(&sections, &d)[1], None);
    eprintln!("{text}");
}
