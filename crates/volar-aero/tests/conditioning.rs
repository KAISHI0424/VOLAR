//! T1281: docs/solver-conditioning.md's table of how well the influence
//! matrix of each dumped sample is conditioned, beside how far the
//! velocities of the solver dump's flight state are from AVL's: with
//! VOLAR's whole chain, and with `VELSUM` alone from AVL's own circulation,
//! which no linear system touches. The columns "off glibc" are recorded with
//! musl's math library (`VOLAR_UPDATE_SNAPSHOTS=1` writes the columns of
//! the math library it runs with).

use volar_aero::linsolve::Lu;
use volar_aero::{
    Flow, body_velocities, control_unit_solutions, core_size, design_unit_solutions, gamsum,
    image_planes, normalwash_aic, prandtl_glauert, source_core, unit_solutions, velocity_matrices,
    velsum,
};
use volar_geom::Vec3;
use volar_geom::input::load_avl_bytes;
use volar_geom::mesh::Mesh;
use volar_testdata::{
    EXTRA_SOLVER_CASES, GLIBC_MATH, SOLVER_CASES, doc_text, reference_solver, workspace_root,
};

const PAGE: &str = "docs/solver-conditioning.md";
/// The table's first two lines.
const HEAD: &str = "| Sample | Vortices | Condition number | Steepest velocity | Whole chain, glibc | Whole chain, off glibc | `VELSUM` alone, off glibc |
|---|---|---|---|---|---|---|
";

/// A line of the table: condition number, the steepest velocity of
/// [`Measured::steepest`], the whole chain's largest
/// difference from AVL over the largest velocity with glibc and off it, and
/// `VELSUM`'s own off glibc.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    sample: String,
    vortices: usize,
    numbers: [f64; 5],
}

fn table() -> Vec<Line> {
    let text = doc_text(PAGE);
    let (_, rest) = text.split_once(HEAD).expect("the table");
    rest.lines()
        .take_while(|l| l.starts_with('|'))
        .map(|l| {
            let cells: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
            assert_eq!(cells.len(), 7, "{l}");
            Line {
                sample: cells[0].trim_matches('`').to_string(),
                vortices: cells[1].parse().unwrap(),
                numbers: std::array::from_fn(|k| cells[2 + k].parse().unwrap()),
            }
        })
        .collect()
}

/// What is measured of a sample.
struct Measured {
    sample: &'static str,
    vortices: usize,
    bodies: bool,
    condition: f64,
    /// The largest `|w|^2 |gamma|` of a vortex's velocity `w` (of unit
    /// circulation) at a control point, times the span and over the largest
    /// velocity: near a vortex `w` is about `1/r`, so this is how much a
    /// velocity changes, as a share of the largest, when a point moves by a
    /// share of the span.
    steepest: f64,
    /// The whole chain's difference, and `VELSUM`'s.
    off: [f64; 2],
}

fn measured() -> Vec<Measured> {
    (SOLVER_CASES.iter().chain(&EXTRA_SOLVER_CASES))
        .map(|case| {
            let d = reference_solver(case).unwrap();
            let st = d.state.unwrap();
            let v3 = |a: [f64; 3]| Vec3::new(a[0], a[1], a[2]);
            let flow = Flow {
                vinf: v3(st.vinf),
                wrot: v3(st.wrot),
            };
            let dir = volar_testdata::solver_case_dir(case);
            let bytes = std::fs::read(dir.join(format!("{case}.avl"))).unwrap();
            let latin1 = volar_io::text::decode(&bytes).latin1;
            let file = load_avl_bytes(&bytes, &dir).unwrap();
            let m = Mesh::from_avl(&file, &dir, latin1).unwrap();
            let beta = prandtl_glauert(file.header.mach).unwrap();
            let planes = image_planes(&file.header);
            let core = core_size(&file.header);
            let aic = normalwash_aic(&m, beta, &planes, &core);
            let condition = Lu::from_rows(aic.n, &aic.matrix)
                .unwrap()
                .condition_estimate();
            let r = file.header.xyz_ref;
            let bv = body_velocities(&m, beta, &planes, source_core(&file.header), v3(r));
            let bodies = (d.nbody > 0).then_some(&bv);
            let wc = bodies.map(|b| b.at_control.as_slice());
            let circ = gamsum(
                &unit_solutions(&m, &aic, r, wc).unwrap(),
                &control_unit_solutions(&m, &aic, r, wc).unwrap(),
                &design_unit_solutions(&m, &aic, r, wc).unwrap(),
                &d.delcon,
                &d.deldes,
                &flow,
            );
            let mats = velocity_matrices(&m, beta, &planes, &core);
            let mut avl = circ.clone();
            avl.gam = d.gam_state.iter().map(|g| g.0).collect();
            let all = |v: &([f64; 3], [f64; 3])| v.0.into_iter().chain(v.1);
            let peak = (d.vel.iter().flat_map(all)).fold(0.0f64, |a, x| a.max(x.abs()));
            let steepest = (mats.at_control.iter().enumerate())
                .map(|(k, w)| w.dot(*w) * avl.gam[k % mats.n].abs())
                .fold(0.0f64, f64::max);
            let off = [circ, avl].map(|c| {
                let v = velsum(&mats, &c, bodies, &flow).total;
                let ours = (v.control.iter().zip(&v.bound))
                    .flat_map(|(c, b)| [c.x, c.y, c.z, b.x, b.y, b.z]);
                let most = (ours.zip(d.vel.iter().flat_map(all)))
                    .fold(0.0f64, |a, (x, w)| a.max((x - w).abs()));
                most / peak
            });
            assert_eq!(d.vel.len(), mats.n);
            Measured {
                sample: case,
                vortices: d.nvor,
                bodies: d.nbody > 0,
                condition,
                steepest: steepest * file.header.bref / peak,
                off,
            }
        })
        .collect()
}

#[test]
fn the_table_holds_every_dumped_sample() {
    let now = measured();
    if std::env::var_os("VOLAR_UPDATE_SNAPSHOTS").is_some() {
        write(&now);
    }
    let lines = table();
    assert_eq!(lines.len(), 48);
    assert_eq!(now.len(), 48);
    assert!(lines.is_sorted_by(|a, b| in_order(a, b).is_lt()));
    for m in now {
        let line = lines.iter().find(|l| l.sample == m.sample).unwrap();
        assert_eq!(line.vortices, m.vortices, "{}", m.sample);
        let [condition, steepest, glibc, off_glibc, alone] = line.numbers;
        // Written with two digits.
        for (got, want) in [(m.condition, condition), (m.steepest, steepest)] {
            assert!((got / want - 1.0).abs() < 0.051, "{}: {got:e}", m.sample);
        }
        // The columns off glibc are musl's; velsum_port.rs has the others.
        if !GLIBC_MATH && !cfg!(target_env = "musl") {
            continue;
        }
        // Rounding noise, of a solver whose order of sums the processor picks.
        let [chain, velsum] = m.off;
        let want = if GLIBC_MATH { glibc } else { off_glibc };
        assert!(chain <= 4.0 * want.max(1e-14), "{}: {chain:e}", m.sample);
        // The bodies' part goes through atan2, to 1e-12 with glibc
        // (velsum_port.rs, which holds each sample to its own tolerance).
        let limit = match (GLIBC_MATH, m.bodies) {
            (true, false) => 0.0,
            (true, true) => 1e-12,
            (false, _) => 4.0 * alone.max(1e-14),
        };
        assert!(velsum <= limit, "{}: {velsum:e}", m.sample);
    }
}

/// What the page says of the table.
#[test]
fn the_steepest_velocity_and_not_the_condition_bounds_the_movement() {
    let lines = table();
    let name = |l: &Line| l.sample.clone();
    assert!(lines[0].numbers[0] < 1e5);
    for l in &lines {
        let [_, steepest, _, _, alone] = l.numbers;
        assert!(alone <= f64::EPSILON * steepest, "{l:?}");
    }
    let mut moved = lines.clone();
    moved.sort_by(|a, b| b.numbers[4].total_cmp(&a.numbers[4]));
    let mut steep = lines.clone();
    steep.sort_by(|a, b| b.numbers[1].total_cmp(&a.numbers[1]));
    let first: Vec<String> = moved.iter().take(2).map(name).collect();
    assert_eq!(first, ["gap", "supra-big"]);
    assert_eq!(first, steep.iter().take(2).map(name).collect::<Vec<_>>());
    let conditioned: Vec<String> = lines.iter().take(3).map(name).collect();
    assert_eq!(conditioned, ["d81t", "hers-gp10", "gap"]);
}

/// The table's order: the worst conditioned first, by the two digits printed,
/// and two alike by name.
fn in_order(a: &Line, b: &Line) -> std::cmp::Ordering {
    let printed = |l: &Line| format!("{:.1e}", l.numbers[0]).parse::<f64>().unwrap();
    (printed(b).total_cmp(&printed(a))).then_with(|| a.sample.cmp(&b.sample))
}

/// Writes the columns that this math library gives.
fn write(now: &[Measured]) {
    let old = table();
    let mut lines: Vec<Line> = (now.iter())
        .map(|m| {
            let before = old.iter().find(|l| l.sample == m.sample);
            let mut numbers = before.map_or([0.0; 5], |l| l.numbers);
            (numbers[0], numbers[1]) = (m.condition, m.steepest);
            if GLIBC_MATH {
                numbers[2] = m.off[0];
            } else {
                (numbers[3], numbers[4]) = (m.off[0], m.off[1]);
            }
            Line {
                sample: m.sample.to_string(),
                vortices: m.vortices,
                numbers,
            }
        })
        .collect();
    // By the number as printed, then by name (T3619): the digits left out
    // depend on the processor.
    lines.sort_by(in_order);
    let rows: String = (lines.iter())
        .map(|l| {
            let [c, s, a, b, v] = l.numbers;
            let (name, n) = (&l.sample, l.vortices);
            format!("| `{name}` | {n} | {c:.1e} | {s:.1e} | {a:.0e} | {b:.0e} | {v:.0e} |\n")
        })
        .collect();
    let text = doc_text(PAGE);
    let (before, rest) = text.split_once(HEAD).unwrap();
    let after = rest.trim_start_matches(|c| c != '\n');
    let mut after = after;
    while let Some(next) = after.strip_prefix("\n|") {
        after = next.trim_start_matches(|c| c != '\n');
    }
    let after = after.strip_prefix('\n').unwrap_or(after);
    let after = format!("\n{}", after.trim_start());
    std::fs::write(
        workspace_root().join(PAGE),
        format!("{before}{HEAD}{rows}{after}"),
    )
    .unwrap();
}
