//! T215: `body_layout`, the bodies of a loaded `.avl` file. Its agreement
//! with AVL's own INPUT on 45 files is checked in `build_bodies_port.rs`
//! (which now builds through it); these are the edge cases.

use volar_geom::airfoil::body_thread_line;
use volar_geom::body::{BodySpec, build_bodies};
use volar_geom::input::{BodyLayoutError, body_layout};
use volar_geom::spline::SplineError;
use volar_io::avl::{BodyShape, body_shapes, parse_avl, parse_avl_reading};

const HEAD: &str = "T\n0\n0 0 0\n1 1 1\n0 0 0\n";
const POD: &str = "Pod\n4 0\n2 0.3\n0 0\n2 -0.3\n4 0\n";

fn read(name: &str) -> Result<String, String> {
    match name {
        "pod.dat" => Ok(POD.to_string()),
        "two.dat" => Ok("Two\n1 0\n0 0\n".to_string()),
        "dup.dat" => Ok("Dup\n4 0\n4 0\n0 0\n4 0\n".to_string()),
        _ => Err("no such file".to_string()),
    }
}

fn pod_x_y() -> (Vec<f64>, Vec<f64>) {
    let p = [[4.0, 0.0], [2.0, 0.3], [0.0, 0.0], [2.0, -0.3], [4.0, 0.0]];
    p.iter().map(|q| (q[0], q[1])).unzip()
}

#[test]
fn same_as_building_by_hand() {
    let src = format!(
        "{HEAD}BODY\nA\n12 1.0\nSCALE\n1 2 3\nTRANSLATE\n1 -2 0.5\nYDUPLICATE\n1.0\nBFILE\npod.dat\n\
         BODY\nB\n7 -1.5\nBODY\nC\n150 0.5\nBFILE\npod.dat\n"
    );
    let f = parse_avl_reading(&src, read).unwrap();
    let shapes = body_shapes(&f, read);
    let got = body_layout(&f, &shapes).unwrap();
    let (x, y) = pod_x_y();
    let t = body_thread_line(&x, &y).unwrap();
    let want = build_bodies(&[
        BodySpec {
            name: "A",
            n_body: 12,
            b_space: 1.0,
            scale: [1.0, 2.0, 3.0],
            translate: [1.0, -2.0, 0.5],
            y_duplicate: Some(1.0),
            thread: Some(&t),
        },
        BodySpec {
            name: "B",
            n_body: 7,
            b_space: -1.5,
            scale: [1.0; 3],
            translate: [0.0; 3],
            y_duplicate: None,
            thread: None,
        },
        BodySpec {
            name: "C",
            n_body: 150,
            b_space: 0.5,
            scale: [1.0; 3],
            translate: [0.0; 3],
            y_duplicate: None,
            thread: Some(&t),
        },
    ]);
    assert_eq!(got, want);
    assert_eq!(got.bodies.len(), 4);
    assert_eq!(got.nodes.len(), 12 + 12 + 1 + 7 + 101);
    assert_eq!(got.capped, vec![(3, 150)]);
}

#[test]
fn dropped_bodies_are_left_out() {
    // Parsed without reading files, so the bad body is still in the list;
    // `body_shapes` marks it dropped, as AVL drops it.
    let src = format!("{HEAD}BODY\nGone\n10 1\nBFILE\ntwo.dat\nBODY\nKept\n10 1\nBFILE\npod.dat\n");
    let f = parse_avl(&src).unwrap();
    assert_eq!(f.bodies.len(), 2);
    let shapes = body_shapes(&f, read);
    assert!(matches!(shapes[0], BodyShape::Dropped(_)));
    let lay = body_layout(&f, &shapes).unwrap();
    assert_eq!(lay.bodies.len(), 1);
    assert_eq!(lay.bodies[0].name, "Kept");
    assert_eq!((lay.bodies[0].first_node, lay.nodes.len()), (0, 10));
    // The same file read as AVL reads it gives the same layout.
    let g = parse_avl_reading(&src, read).unwrap();
    assert_eq!(body_layout(&g, &body_shapes(&g, read)).unwrap(), lay);
}

#[test]
fn negative_and_zero_nbody_give_no_nodes() {
    for n in [-3, 0] {
        let src = format!("{HEAD}BODY\nP\n{n} 1\nBFILE\npod.dat\nBODY\nT\n5 1\nBFILE\npod.dat\n");
        let f = parse_avl_reading(&src, read).unwrap();
        let lay = body_layout(&f, &body_shapes(&f, read)).unwrap();
        assert_eq!(lay.bodies[0].n_nodes, 0, "{n}");
        assert_eq!(
            (
                lay.bodies[0].length,
                lay.bodies[0].surface_area,
                lay.bodies[0].volume
            ),
            (0.0, 0.0, 0.0)
        );
        assert_eq!((lay.bodies[1].first_node, lay.bodies[1].n_nodes), (0, 5));
        assert_eq!(lay.nodes.len(), 5);
    }
}

#[test]
fn errors() {
    let src = format!("{HEAD}BODY\nP\n5 1\nBFILE\npod.dat\n");
    let f = parse_avl_reading(&src, read).unwrap();
    assert_eq!(
        body_layout(&f, &[]),
        Err(BodyLayoutError::ShapeCount {
            bodies: 1,
            shapes: 0
        })
    );
    assert_eq!(
        body_layout(&f, &[BodyShape::Missing, BodyShape::Missing])
            .unwrap_err()
            .to_string(),
        "2 body shapes for 1 bodies"
    );
    // Duplicated first points: the spline can't be made, and AVL's GETCAM
    // would say "First input point duplicated".
    let src = format!("{HEAD}BODY\nOk\n5 1\nBFILE\npod.dat\nBODY\nDup\n5 1\nBFILE\ndup.dat\n");
    let f = parse_avl_reading(&src, read).unwrap();
    let e = body_layout(&f, &body_shapes(&f, read)).unwrap_err();
    assert_eq!(
        e,
        BodyLayoutError::Thread {
            body: 1,
            name: "Dup".into(),
            error: SplineError::FirstPointDuplicated
        }
    );
    assert_eq!(
        e.to_string(),
        "body 'Dup': no thread line from its BFILE (first input point duplicated)"
    );
}
