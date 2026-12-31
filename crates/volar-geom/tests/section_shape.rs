//! T203: one section-shape type. AVL's default flat section is checked
//! against the assignments in AVL's own source (ainput.f, at `SECTION`), and
//! both other kinds convert with every field unchanged, bit for bit.

use proptest::prelude::*;
use volar_geom::airfoil::section_airfoil;
use volar_geom::naca::naca4;
use volar_geom::section::{SectionKind, SectionShape};
use volar_io::coords::read_coordinates;
use volar_testdata::workspace_root;

/// The `default section` block of AVL 3.52's INPUT: each assignment
/// `NAME(I,ISEC) = value` and `NASEC(ISEC) = n`, read from the source.
fn avl_default_block() -> (usize, Vec<(String, usize, f64)>) {
    let src = std::fs::read_to_string(workspace_root().join("reference/avl-3.52/src/ainput.f"))
        .unwrap()
        .replace("\r\n", "\n");
    let start = src.find("C------ default section...").unwrap();
    let end = start + src[start..].find("C    ...copy polar data").unwrap();
    let (mut nasec, mut values) = (None, Vec::new());
    for line in src[start..end].lines() {
        let line = line.trim();
        if line.starts_with('C') || line.starts_with("cc") || line.is_empty() {
            continue;
        }
        let (lhs, rhs) = line.split_once('=').unwrap();
        let (name, idx) = lhs.trim().trim_end_matches(')').split_once('(').unwrap();
        if name == "NASEC" {
            assert_eq!(idx, "ISEC");
            nasec = Some(rhs.trim().parse().unwrap());
        } else {
            let (i, isec) = idx.split_once(',').unwrap();
            assert_eq!(isec, "ISEC");
            values.push((
                name.to_string(),
                i.parse().unwrap(),
                rhs.trim().parse().unwrap(),
            ));
        }
    }
    (nasec.unwrap(), values)
}

#[test]
fn flat_section_is_avls_default() {
    let (nasec, values) = avl_default_block();
    let flat = SectionShape::flat();
    assert_eq!(flat.kind, SectionKind::Flat);
    assert_eq!(flat.stations(), nasec);
    assert_eq!(nasec, 2);
    // AVL sets all 7 arrays at both stations.
    assert_eq!(values.len(), 7 * 2);
    for (name, i, v) in values {
        let field = match name.as_str() {
            "XASEC" => &flat.x,
            "SASEC" => &flat.slope,
            "TASEC" => &flat.thickness,
            "XLASEC" => &flat.x_lower,
            "ZLASEC" => &flat.z_lower,
            "XUASEC" => &flat.x_upper,
            "ZUASEC" => &flat.z_upper,
            _ => panic!("unexpected array {name}"),
        };
        assert_eq!(field.len(), nasec, "{name}");
        assert_eq!(field[i - 1].to_bits(), v.to_bits(), "{name}({i})");
    }
}

fn same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.to_bits() == q.to_bits())
}

#[test]
fn airfoil_sections_convert_unchanged() {
    let mut n = 0;
    for name in ["sd7037", "ag35", "n2412", "b737a", "whitcomb"] {
        let path = workspace_root().join(format!("reference/avl-3.52/runs/{name}.dat"));
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let f = read_coordinates(&text).unwrap();
        let (x, y): (Vec<f64>, Vec<f64>) = f.points.iter().map(|p| (p[0], p[1])).unzip();
        for range in [[0.0, 1.0], [0.2, 0.7]] {
            let a = section_airfoil(&x, &y, range).unwrap();
            let s = SectionShape::from(a.clone());
            assert_eq!(s.kind, SectionKind::Airfoil);
            assert_eq!(s.stations(), 50);
            assert!(same(&s.x, &a.x) && same(&s.slope, &a.slope));
            assert!(same(&s.thickness, &a.thickness));
            assert!(same(&s.x_lower, &a.x_lower) && same(&s.z_lower, &a.z_lower));
            assert!(same(&s.x_upper, &a.x_upper) && same(&s.z_upper, &a.z_upper));
            n += 1;
        }
    }
    assert_eq!(n, 10);
}

proptest! {
    /// Every NACA 4-digit section over any range converts unchanged.
    #[test]
    fn naca_sections_convert_unchanged(des in 0i32..10000, a in 0.0f64..1.0, b in 0.0f64..1.0) {
        let n = naca4(des, [a, b]);
        let s = SectionShape::from(n.clone());
        prop_assert_eq!(s.kind, SectionKind::Naca);
        prop_assert_eq!(s.stations(), n.x.len());
        prop_assert!(same(&s.x, &n.x) && same(&s.slope, &n.slope));
        prop_assert!(same(&s.thickness, &n.thickness));
        prop_assert!(same(&s.x_lower, &n.x_lower) && same(&s.z_lower, &n.z_lower));
        prop_assert!(same(&s.x_upper, &n.x_upper) && same(&s.z_upper, &n.z_upper));
    }
}

/// T3206: the short names of a section's airfoil, for labels.
#[test]
fn airfoil_names() {
    use volar_geom::section::airfoil_name;
    use volar_io::avl::Airfoil;
    let file = |name: &str| airfoil_name(&Airfoil::File(name.into()));
    assert_eq!(file("sd7037.dat"), "sd7037.dat");
    assert_eq!(file("foils/ag 35.dat"), "ag 35.dat");
    assert_eq!(file(r"..\foils\ag35.dat "), "ag35.dat");
    assert_eq!(file(""), "");
    assert_eq!(airfoil_name(&Airfoil::Naca(12)), "NACA 0012");
    assert_eq!(airfoil_name(&Airfoil::Naca(2412)), "NACA 2412");
    let points = Airfoil::Coordinates(vec![[1.0, 0.0], [0.0, 0.0]]);
    assert_eq!(airfoil_name(&points), "AIRFOIL points");
}
