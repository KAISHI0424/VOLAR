//! T3618: `volar_aero::whole_angles` with the strips' drag and moments from
//! section polars. Without a deflection it is the plain solve with them, bit
//! for bit; a tail that turns as a whole is the tail with that incidence, in a
//! solve and in a trim, where the sections' moments move the elevator; the
//! polars change no lift; a trim with nothing to find is the solve.

use volar_aero::polar::{SpanPolars, read_side_file};
use volar_aero::whole_angles::{
    solve_whole_angles_with, trim_whole_angles_with, with_strip_polars,
};
use volar_aero::{AxisOptions, ForceOptions, OperatingPoint, Prepared, Solution, Trimmed};
use volar_geom::{Vec3, mesh::Mesh};
use volar_io::avl::AvlFile;
use volar_testdata::{runs_dir, workspace_root};

struct Model {
    file: AvlFile,
    mesh: Mesh,
    polars: SpanPolars,
    reynolds: Vec<f64>,
}

impl Model {
    fn new(text: &[u8], side: &str) -> Self {
        let file = volar_geom::input::load_avl_bytes(text, &runs_dir()).unwrap();
        let mesh = Mesh::from_avl(&file, &runs_dir(), false).unwrap();
        let data = workspace_root().join("tests/data/polars");
        let polars = read_side_file(side, &file, &data).unwrap();
        // Inside the tables' 5e5 to 2e6.
        let n = mesh.strips.len();
        let reynolds = (0..n).map(|j| 6.0e5 + 1.3e6 * j as f64 / n as f64);
        let reynolds = reynolds.collect();
        Self {
            file,
            mesh,
            polars,
            reynolds,
        }
    }

    fn test_avl() -> Self {
        let text = std::fs::read(runs_dir().join("test.avl")).unwrap();
        let side = workspace_root().join("tests/data/polars/test.polars");
        Self::new(&text, &std::fs::read_to_string(side).unwrap())
    }

    /// A wing and a rectangular tail that turns as a whole, its incidence
    /// `ainc` degrees, with a polar at every section.
    fn all_moving(ainc: f64) -> Self {
        let control = "CONTROL\nelevator 1.0 0.0 0. 1. 0. 1.0\n";
        let text = format!(
            "t\n0.0\n0 0 0.0\n10.0 1.0 10.0\n0.0 0.0 0.0\n\
             SURFACE\nWing\n6 1.0 12 1.0\nYDUPLICATE\n0.0\nANGLE\n2.0\n\
             SECTION\n0.0 0.0 0.0 1.2 0.0\nSECTION\n0.2 5.0 0.4 0.8 0.0\n\
             SURFACE\nTail\n6 1.0 8 1.0\nYDUPLICATE\n0.0\n\
             SECTION\n5.0 0.0 0.5 0.7 {ainc}\n{control}SECTION\n5.0 1.5 0.5 0.7 {ainc}\n{control}"
        );
        let side = "Wing, 1, root.csv\nWing, 2, tip.csv\nTail, 1, tip.csv\nTail, 2, root.csv\n";
        Self::new(text.as_bytes(), side)
    }

    fn at(&self, alpha: f64, beta: f64, deflection: f64) -> OperatingPoint {
        OperatingPoint {
            alpha: alpha.to_radians(),
            beta: beta.to_radians(),
            wrot: Vec3::new(0.01 * beta, -0.002 * alpha, 0.0),
            delcon: vec![deflection; self.mesh.n_controls],
            mach: 0.0,
            xyz_ref: [0.5, 0.0, 0.1],
            cdref: 0.01,
        }
    }

    fn none(&self) -> Vec<f64> {
        vec![0.0; self.mesh.n_designs]
    }

    /// AVL's way of turning the controls, with the polars or without.
    fn plain(&self, p: &OperatingPoint, polars: bool) -> Solution {
        let prep = Prepared::new(&self.file, &self.mesh, p.mach, p.xyz_ref, p.xyz_ref).unwrap();
        let none = self.none();
        self.read(p.mach, polars, |polars| match polars {
            None => prep.solve(&self.file, &self.mesh, p, &none),
            Some((d, m)) => prep.solve_with_polar_moments(&self.file, &self.mesh, p, &none, d, m),
        })
        .unwrap()
    }

    fn read<T>(
        &self,
        mach: f64,
        polars: bool,
        f: impl FnOnce(Option<volar_aero::whole_angles::StripPolars<'_>>) -> T,
    ) -> T {
        let polars = polars.then_some((&self.polars, &self.reynolds[..]));
        with_strip_polars(&self.file, polars, mach, f).unwrap()
    }

    fn whole(&self, p: &OperatingPoint, polars: bool) -> Solution {
        let forces = ForceOptions::default();
        self.read(p.mach, polars, |polars| {
            solve_whole_angles_with(&self.file, &self.mesh, p, &self.none(), forces, polars)
        })
        .unwrap()
    }

    /// Trimmed to `icon` (the variables' constraints) and their values.
    fn trim(&self, icon: &[usize], conval: &[f64], polars: bool) -> Trimmed {
        let start = self.at(0.0, 0.0, 0.0);
        self.read(start.mach, polars, |polars| {
            trim_whole_angles_with(
                &self.file,
                &self.mesh,
                icon,
                conval,
                &start,
                &self.none(),
                AxisOptions::default(),
                ForceOptions::default(),
                polars,
            )
        })
        .unwrap()
    }
}

/// The totals and the strips' drag and moment.
fn numbers(s: &Solution) -> Vec<f64> {
    let l = &s.totals.loads;
    let mut v = vec![
        l.cl,
        l.cd,
        s.totals.cdv,
        l.cf.x,
        l.cf.y,
        l.cf.z,
        l.cm.x,
        l.cm.y,
        l.cm.z,
    ];
    v.extend(s.strips.iter().flat_map(|s| [s.cf.x, s.cm_c4.y]));
    v
}

#[test]
fn no_deflection_is_the_plain_solve() {
    let m = Model::test_avl();
    for alpha in [-6.0, 0.0, 4.0, 21.0] {
        for beta in [0.0, 6.0] {
            let p = m.at(alpha, beta, 0.0);
            let (plain, whole) = (m.plain(&p, true), m.whole(&p, true));
            assert_eq!(numbers(&plain), numbers(&whole), "{alpha} {beta}");
            assert_ne!(numbers(&whole), numbers(&m.whole(&p, false)));
        }
    }
}

/// The turned tail reads its polars where the tail with that incidence does,
/// and AVL's straight-line change does not.
#[test]
fn a_whole_tail_is_its_incidence() {
    let m = Model::all_moving(0.0);
    for (alpha, beta) in [(0.0, 0.0), (3.0, 0.0), (5.0, 4.0), (-2.0, -3.0)] {
        for degrees in [-9.0, -1.0, 0.5, 6.0] {
            let turned = m.at(alpha, beta, degrees);
            let fixed = Model::all_moving(degrees).plain(&m.at(alpha, beta, 0.0), true);
            let (whole, want) = (numbers(&m.whole(&turned, true)), numbers(&fixed));
            let off = |got: &[f64]| {
                let each = got.iter().zip(&want).map(|(a, b)| (a - b).abs());
                each.fold(0.0, f64::max)
            };
            assert!(off(&whole) < 1e-12, "{alpha} {degrees}: {}", off(&whole));
            assert!(off(&numbers(&m.plain(&turned, true))) > 1e-6);
            // The polars add drag and pitching moments, and no lift.
            let without = numbers(&m.whole(&turned, false));
            assert!(whole[2] > turned.cdref + 1e-3 && (whole[7] - without[7]).abs() > 1e-3);
            let bare = m.whole(&turned, false);
            assert!(bare.strip_cdv.iter().all(|cd| *cd == 0.0));
            assert_eq!(m.whole(&turned, true).dcp, bare.dcp);
        }
    }
}

/// The trim finds the incidence that trims the model with its polars; the
/// sections' moments put it elsewhere than without them.
#[test]
fn a_whole_tail_trims_at_its_incidence() {
    let m = Model::all_moving(0.0);
    // Alpha on CL, the elevator on Cm, the others held at 0.
    let icon = [6, 2, 3, 4, 5, 9];
    for cl in [0.2, 0.6] {
        let mut conval = vec![0.0; 11];
        conval[5] = cl;
        let t = m.trim(&icon, &conval, true);
        let degrees = t.point.delcon[0];
        let mut p = t.point.clone();
        p.delcon = vec![0.0];
        let l = Model::all_moving(degrees).plain(&p, true).totals.loads;
        assert!((l.cl - cl).abs() < 1e-10, "{cl}: {}", l.cl);
        assert!(l.cm.y.abs() < 1e-10, "{cl}: {}", l.cm.y);
        let without = m.trim(&icon, &conval, false).point.delcon[0];
        assert!((degrees - without).abs() > 0.1, "{degrees} {without}");
    }
}

/// With every variable held the trim is the solve, bit for bit.
#[test]
fn a_held_state_is_only_solved() {
    let m = Model::all_moving(0.0);
    let mut conval = vec![0.0; 11];
    (conval[0], conval[10]) = (3.0, -5.0);
    let t = m.trim(&[1, 2, 3, 4, 5, 11], &conval, true);
    assert_eq!(t.point.delcon, [-5.0]);
    assert_eq!(numbers(&t.solution), numbers(&m.whole(&t.point, true)));
}
