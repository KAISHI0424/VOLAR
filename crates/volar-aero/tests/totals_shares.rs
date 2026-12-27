//! T3272: `Solution::shares`, the totals by the surface or body they come
//! from.
//!
//! - every sample that solves, at 3 degrees, in a sideslip and turning: each
//!   number of the totals and each derivative is the sum of the shares' to
//!   1e-12 of their sizes (the samples with a `CDp` but for its drag);
//! - each surface's share of the slopes with alpha, beta and the pitch rate is
//!   the difference of that surface's own loads between two solves, and a
//!   body's too, but for the turn of its force with alpha that AVL leaves out;
//! - a `NOLOAD` surface has no share, an image goes with its original, and a
//!   half model's shares are doubled as its totals are.

mod common;

use common::load_case;
use volar_aero::sfforc::{Loads, LoadsDeriv};
use volar_aero::{
    AxisOptions, OperatingPoint, Share, Solution, Totals, force_derivatives, moment_derivatives,
    references, solve, stability_rates, variable_derivatives, vinfab,
};
use volar_geom::Vec3;
use volar_geom::mesh::Mesh;
use volar_io::avl::AvlFile;
use volar_io::case::load;
use volar_testdata::runs_dir;

/// The sample `name` at `alpha` and `beta` with the body rates `wrot` and
/// every control turned, about its header's reference point.
fn point(name: &str, alpha: f64, beta: f64, wrot: [f64; 3]) -> (AvlFile, Mesh, OperatingPoint) {
    let (case, mesh) = load_case(name);
    let p = OperatingPoint {
        alpha,
        beta,
        wrot: Vec3::new(wrot[0], wrot[1], wrot[2]),
        delcon: (0..mesh.n_controls).map(|k| 1.0 + k as f64).collect(),
        mach: case.avl.header.mach,
        xyz_ref: case.avl.header.xyz_ref,
        cdref: case.avl.header.cdp.unwrap_or(0.0),
    };
    (case.avl, mesh, p)
}

fn solved(avl: &AvlFile, mesh: &Mesh, p: &OperatingPoint) -> Solution {
    solve(avl, mesh, p, &vec![0.5; mesh.n_designs]).unwrap()
}

/// Every number of the totals: the loads, then each sensitivity.
fn numbers(t: &Totals) -> Vec<f64> {
    let l = &t.loads;
    let mut out = vec![
        l.cf.x, l.cf.y, l.cf.z, l.cm.x, l.cm.y, l.cm.z, l.cl, l.cd, l.cy, l.cl_a, l.cd_a, l.cy_a,
        t.cdv,
    ];
    for d in t.derivs.u.iter().chain(&t.derivs.d).chain(&t.derivs.g) {
        out.extend([
            d.cf.x, d.cf.y, d.cf.z, d.cm.x, d.cm.y, d.cm.z, d.cl, d.cd, d.cy,
        ]);
    }
    out
}

/// The listing's derivatives: the forces' and moments' by the angles and
/// rates, then by each control and design variable.
fn derivatives(avl: &AvlFile, p: &OperatingPoint, t: &Totals) -> Vec<f64> {
    let (refs, dir) = (references(&avl.header), AxisOptions::default().dir());
    let fs = vinfab(p.alpha, p.beta);
    let rates = stability_rates(p.wrot, p.alpha, dir);
    let f = force_derivatives(t, &fs, &rates, refs);
    let m = moment_derivatives(t, &fs, &rates, p.alpha, dir, refs);
    let mut out = Vec::new();
    for d in [f.cl, f.cy, f.cd, m.cl, m.cm, m.cn] {
        out.extend([d.alpha, d.beta, d.p, d.q, d.r]);
    }
    let (controls, designs) = variable_derivatives(t, p.alpha, dir);
    for c in controls.iter().chain(&designs) {
        out.extend([c.cl, c.cy, c.cd, c.roll, c.pitch, c.yaw]);
    }
    out
}

/// Checks that `parts` add up to `total`, number by number.
fn add_up(total: &[f64], parts: &[Vec<f64>], what: &str) {
    for (k, want) in total.iter().enumerate() {
        let sum: f64 = parts.iter().map(|p| p[k]).sum();
        let size: f64 = parts.iter().map(|p| p[k].abs()).sum();
        let tol = 1e-12 * size.max(1.0);
        assert!(
            (sum - want).abs() <= tol,
            "{what} {k}: {sum:e} for {want:e}"
        );
    }
}

#[test]
fn the_shares_add_up() {
    let (mut samples, mut with_bodies, mut with_drag) = (0, 0, 0);
    let mut names: Vec<String> = std::fs::read_dir(runs_dir())
        .unwrap()
        .filter_map(|e| {
            Some(
                e.unwrap()
                    .file_name()
                    .to_str()?
                    .strip_suffix(".avl")?
                    .into(),
            )
        })
        .collect();
    names.sort();
    for name in &names {
        let path = runs_dir().join(format!("{name}.avl"));
        let usable = load(&path).is_ok_and(|c| Mesh::from_avl(&c.avl, &runs_dir(), false).is_ok());
        if !usable {
            continue;
        }
        let (avl, mesh, p) = point(name, 0.05, 0.03, [0.02, 0.01, -0.03]);
        let s = solved(&avl, &mesh, &p);
        let shares = s.shares(&avl.header, &mesh);
        // The baseline drag turns with the wind: it is in no derivative.
        let all: Vec<_> = (shares.iter())
            .map(|(_, t)| derivatives(&avl, &p, t))
            .collect();
        add_up(&derivatives(&avl, &p, &s.totals), &all, name);
        with_drag += usize::from(p.cdref != 0.0);
        // Without it the loads add up too.
        let mut q = p.clone();
        q.cdref = 0.0;
        let bare = solved(&avl, &mesh, &q);
        assert_eq!(bare.shares(&avl.header, &mesh), shares, "{name}");
        let all: Vec<Vec<f64>> = shares.iter().map(|(_, t)| numbers(t)).collect();
        add_up(&numbers(&bare.totals), &all, name);

        // A share per surface of the file and per body, in order.
        let own = (0..mesh.surfaces.len()).filter(|&k| mesh.image_of(k).is_none());
        let own = own.filter(|&k| mesh.surfaces[k].in_total_loads);
        let want: Vec<Share> = (own.map(Share::Surface))
            .chain((0..mesh.bodies.len()).map(Share::Body))
            .collect();
        assert_eq!(
            shares.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            want,
            "{name}"
        );
        with_bodies += usize::from(!mesh.bodies.is_empty());
        samples += 1;
    }
    eprintln!("{samples} samples, {with_bodies} with bodies, {with_drag} with CDp");
    assert!(samples >= 20 && with_bodies >= 3 && with_drag >= 2);
}

/// The loads of a share's own surfaces and bodies in `s`.
fn own_loads(mesh: &Mesh, s: &Solution, share: Share) -> [f64; 4] {
    let mut out = [0.0; 4];
    let mut add = |x: [f64; 4]| out.iter_mut().zip(x).for_each(|(a, v)| *a += v);
    match share {
        Share::Body(k) => {
            let b = &s.bodies[k];
            add([b.cl, b.cy, b.cd, b.cm.y]);
        }
        Share::Surface(k) => {
            let of = |s: usize| mesh.image_of(s).unwrap_or(s) == k;
            for (_, l) in s.surfaces.iter().enumerate().filter(|&(i, _)| of(i)) {
                let l: &Loads = l;
                add([l.cl, l.cy, l.cd, l.cm.y]);
            }
        }
    }
    out
}

/// Which slope of CL, CY, CD and Cm a step of the state gives.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Alpha,
    Beta,
    Pitch,
}

#[test]
fn each_share_is_its_own_surfaces_slope() {
    for name in ["bd", "b737", "vanilla", "supra"] {
        let (avl, mesh, p) = point(name, 0.04, 0.02, [0.0; 3]);
        let refs = references(&avl.header);
        let shares = solved(&avl, &mesh, &p).shares(&avl.header, &mesh);
        for step in [Step::Alpha, Step::Beta, Step::Pitch] {
            let h = 1e-3;
            let at = |x: f64| {
                let mut q = p.clone();
                match step {
                    Step::Alpha => q.alpha += x,
                    Step::Beta => q.beta += x,
                    // Per qc/2V.
                    Step::Pitch => q.wrot.y += x * 2.0 / refs.cref,
                }
                solved(&avl, &mesh, &q)
            };
            let (low, high) = (at(-h), at(h));
            for (share, t) in &shares {
                let d = derivatives(&avl, &p, t);
                // The columns are alpha, beta, p, q, r of CL, CY, CD, Cl, Cm.
                let column = match step {
                    Step::Alpha => 0,
                    Step::Beta => 1,
                    Step::Pitch => 3,
                };
                let mut got = [0, 1, 2, 4].map(|row| d[5 * row + column]);
                if let (Share::Body(_), Step::Alpha) = (share, step) {
                    // BDFORC has no alpha derivative at a fixed force.
                    let own = own_loads(&mesh, &solved(&avl, &mesh, &p), *share);
                    got[0] -= own[2];
                    got[2] += own[0];
                }
                let (a, b) = (
                    own_loads(&mesh, &low, *share),
                    own_loads(&mesh, &high, *share),
                );
                for k in 0..4 {
                    let want = (b[k] - a[k]) / (2.0 * h);
                    let off = (got[k] - want).abs();
                    assert!(
                        off < 2e-6 * want.abs().max(1.0),
                        "{name} {share:?} {step:?} {k}: {} {want}",
                        got[k]
                    );
                }
            }
        }
    }
}

#[test]
fn half_models_and_surfaces_without_loads() {
    // A half model: its share is its totals, doubled and symmetric.
    let (avl, mesh, p) = point("circle", 0.05, 0.0, [0.0; 3]);
    assert_eq!(avl.header.iysym, 1);
    let s = solved(&avl, &mesh, &p);
    let shares = s.shares(&avl.header, &mesh);
    let mut sum = [0.0; 2];
    for (share, t) in &shares {
        let own = own_loads(&mesh, &s, *share);
        assert_eq!((t.loads.cl, t.loads.cy), (2.0 * own[0], 0.0));
        assert!(
            t.derivs
                .u
                .iter()
                .all(|u: &LoadsDeriv| u.cy == 0.0 && u.cm.x == 0.0)
        );
        sum[0] += t.loads.cl;
        sum[1] += t.loads.cm.y;
    }
    let want = [s.totals.loads.cl, s.totals.loads.cm.y];
    assert!(
        sum.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-14),
        "{sum:?} {want:?}"
    );
    assert!(want[0].abs() > 0.01);

    // bd with the loads of its tail left out of the totals.
    let (_, mut mesh, p) = point("bd", 0.05, 0.0, [0.0; 3]);
    let (case, _) = load_case("bd");
    let all = solved(&case.avl, &mesh, &p).shares(&case.avl.header, &mesh);
    let tail = |m: &Mesh, k: usize| m.surfaces[k].name.starts_with("Horizontal tail");
    for k in 0..mesh.surfaces.len() {
        if tail(&mesh, k) {
            mesh.surfaces[k].in_total_loads = false;
        }
    }
    let s = solved(&case.avl, &mesh, &p);
    let left = s.shares(&case.avl.header, &mesh);
    let kept = |share: &Share| !matches!(share, Share::Surface(k) if tail(&mesh, *k));
    let want: Vec<_> = all.iter().filter(|(k, _)| kept(k)).cloned().collect();
    assert_eq!((left.len(), all.len()), (want.len(), want.len() + 1));
    assert_eq!(left, want);
}
