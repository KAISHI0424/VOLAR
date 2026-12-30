//! T3624: run cases at one Mach number share the solver's setup, or (T3628) the
//! influence matrix alone where their reference points differ, in `volar modes --polars`, `--fresh` and `--rate-terms`, in a locus
//! over speeds with polars, and a trim shares its own with the sweep of `volar
//! polars`, with each case's numbers as they are alone, bit for bit. One test
//! in its own binary, as the count of setups is per process.

use volar_aero::full_assemblies;
use volar_cli::dynamics::{
    LagModel, Loaded, Outcome, fresh_systems_model, polar_row_systems, polar_systems,
    session_systems_model,
};
use volar_cli::modes_json::load_quiet;
use volar_cli::strip_polars::{file_case_csv, read_polars};
use volar_dyn::sysmat::ip;
use volar_io::case::RunFile;
use volar_io::run::tables::Parameter;
use volar_testdata::{runs_dir, workspace_root};

/// What `f` gives, and how many setups it built.
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = full_assemblies();
    let got = f();
    (got, full_assemblies() - before)
}

const MACH: usize = Parameter::Mach as usize;

type Systems = Vec<(usize, Outcome)>;

/// The rate terms of case `k` of all seven.
fn rates(all: &Systems, k: usize) -> &volar_dyn::lagterms::RateTerms {
    let Outcome::System(s) = &all[k - 1].1 else {
        panic!("case {k} has a system");
    };
    s.rate_terms.as_ref().unwrap()
}

/// `systems` of all seven cases, against each one's of a call of its own;
/// how many setups the first took.
fn as_alone(systems: impl Fn(&[usize]) -> Systems) -> usize {
    let all: Vec<usize> = (1..=7).collect();
    let (got, built) = counted(|| systems(&all));
    let alone: Systems = all.iter().flat_map(|k| systems(&[*k])).collect();
    assert!(got.iter().all(|(_, o)| matches!(o, Outcome::System(_))));
    // Rust prints every f64 with the digits that give it back.
    assert_eq!(format!("{got:?}"), format!("{alone:?}"));
    built
}

fn set(l: &mut Loaded, case: usize, parameter: usize, value: f64) {
    let RunFile::Read { tables, .. } = &mut l.run else {
        panic!("no run cases");
    };
    tables.parval[case - 1][parameter] = value;
}

#[test]
fn cases_share_the_setup() {
    let dir =
        std::env::temp_dir().join(format!("volar-shared-setups-{}", volar_testdata::test_id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["bd.avl", "bd.run", "bd.mass"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    for f in ["fuseBD.dat", "ag35.dat", "ag36.dat", "ag37.dat", "ag38.dat"] {
        std::fs::copy(runs_dir().join(f), dir.join(f)).unwrap();
    }
    let table = workspace_root().join("tests/data/polars/root.csv");
    std::fs::copy(table, dir.join("root.csv")).unwrap();
    let side: String = (1..=5).map(|i| format!("WING, {i}, root.csv\n")).collect();
    std::fs::write(dir.join("bd.polars"), side).unwrap();
    let path = dir.join("bd.avl");

    // The seven cases of bd.run; then the fourth about another point; then at
    // another Mach number, so that a matrix is built for it and again for the
    // fifth.
    let mut l = load_quiet(&path, "volar modes").unwrap();
    let polars = read_polars(&dir.join("bd.polars"), &l.file, &path).unwrap();
    let polars = (&polars.span, polars.scales);
    for (other, setups) in [(None, 1), (Some((ip::XCG, 3.6)), 1), (Some((MACH, 0.1)), 3)] {
        if let Some((parameter, value)) = other {
            set(&mut l, 4, parameter, value);
        }
        assert_eq!(as_alone(|k| polar_systems(&l, k, polars).unwrap()), setups);
        let fresh = |rates: bool| {
            let lag = LagModel::X;
            as_alone(|k| fresh_systems_model(&l, k, false, rates, &lag).unwrap())
        };
        assert_eq!(fresh(false), setups);
        assert_eq!(fresh(true), setups);
    }

    set(&mut l, 4, MACH, 0.0);

    // AVL's own session keeps the bodies about the first case's point: the
    // rate terms of the fourth case take a setup about its own.
    let whole: Vec<usize> = (1..=7).collect();
    let session = |l: &Loaded| {
        counted(|| session_systems_model(l, &whole, false, true, &LagModel::X).unwrap())
    };
    let (moved, built) = session(&l);
    let alone = fresh_systems_model(&l, &whole, false, true, &LagModel::X).unwrap();
    set(&mut l, 4, ip::XCG, 3.4);
    let (same, once) = session(&l);
    assert_eq!([built, once], [1, 1]);
    // Its trim is about AVL's kept point and so a little off the case's own.
    let (a, b) = (rates(&moved, 4), rates(&alone, 4));
    for (a, b) in [(a.cf_alpha, b.cf_alpha), (a.cm_alpha, b.cm_alpha)] {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5));
    }
    assert!((rates(&same, 4).cm_alpha[1] - a.cm_alpha[1]).abs() > 0.01);

    // A row per speed, each trimmed again.
    let one = polar_systems(&l, &[2], polars).unwrap();
    let [(_, Outcome::System(at))] = &one[..] else {
        panic!("case 2 has a system");
    };
    let speeds = [5.0, 6.5, 8.0];
    let rows = speeds.map(|v| {
        let mut inputs = at.inputs.clone();
        inputs.parval[ip::VEE] = v;
        (v, inputs)
    });
    let (got, built) = counted(|| polar_row_systems(&l, 2, &rows, polars).unwrap());
    assert_eq!(built, 1);
    for ((v, row), speed) in got.iter().zip(speeds) {
        assert_eq!(*v, speed);
        set(&mut l, 2, ip::VEE, speed);
        let alone = polar_systems(&l, &[2], polars).unwrap();
        let [(_, Outcome::System(alone))] = &alone[..] else {
            panic!("a system at {speed}");
        };
        assert_eq!(format!("{row:?}"), format!("{alone:?}"));
    }

    // The trim's setup is the sweep's, with the polars in the trim or without.
    for with in [false, true] {
        let how = (false, None, None);
        let csv = || file_case_csv(&path, &[0.0, 4.0], 2, None, how, &[], with).unwrap();
        assert_eq!(counted(csv).1, 1);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
