//! T057: the run-case tables equal AVL's: names and keys against the
//! assignments in `avl.f` (`PARSET`, `PARNSET`, `RUNINI`) and the indices in
//! `AINDEX.INC`, and parameter names and units against every sample `.run`
//! file (written by AVL's `RUNSAV`).

use std::collections::HashMap;
use volar_io::mass::read_mass_file;
use volar_io::run::tables::{
    CaseDefaults, Constraint, ICTOT, IPTOT, IVTOT, Parameter, RunCase, Slot, UNNAMED, UnitNames,
    Variable, control_constraint_key,
};
use volar_testdata::{AVL_VERSION, workspace_root};

fn src(file: &str) -> String {
    std::fs::read_to_string(
        workspace_root().join(format!("reference/avl-{AVL_VERSION}/src/{file}")),
    )
    .unwrap()
    .replace("\r\n", "\n")
}

/// The named constants of `AINDEX.INC` (`IVALFA = 1`, ...).
fn indices() -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for line in src("AINDEX.INC").lines() {
        let line = line.trim_start_matches([' ', '&']).trim();
        if let Some((name, value)) = line.split_once('=') {
            let value = value.trim().trim_end_matches([',', ')']).trim();
            if let Ok(v) = value.parse() {
                out.insert(name.trim().to_string(), v);
            }
        }
    }
    out
}

/// The body of subroutine `name` in `avl.f`, without comment lines.
fn routine(name: &str) -> Vec<String> {
    let text = src("avl.f");
    let start = text.find(&format!("      SUBROUTINE {name}\n")).unwrap();
    let end = start + text[start..].find(&format!("END ! {name}")).unwrap();
    text[start..end]
        .lines()
        .filter(|l| !l.starts_with(['C', 'c']))
        .map(str::to_string)
        .collect()
}

/// `ARRAY(INDEX) = 'text'` (or `= VALUE` when not quoted) assignments in
/// `lines`: index constant name -> right-hand side (quotes removed).
fn assignments(lines: &[String], array: &str, suffix: &str) -> Vec<(String, String)> {
    let head = format!("{array}(");
    let mut out = Vec::new();
    for l in lines {
        let t = l.trim();
        let Some(rest) = t.strip_prefix(&head) else {
            continue;
        };
        let Some((idx, rhs)) = rest.split_once(&format!("{suffix})")) else {
            continue;
        };
        let rhs = rhs.trim().strip_prefix('=').unwrap().trim();
        // A whole quoted literal loses its quotes; other right-hand sides
        // (variables, concatenations) are kept as they are.
        let quoted = rhs.len() >= 2
            && rhs.starts_with('\'')
            && rhs.ends_with('\'')
            && rhs[1..rhs.len() - 1].find('\'').is_none();
        let rhs = if quoted {
            rhs[1..rhs.len() - 1].to_string()
        } else {
            rhs.to_string()
        };
        out.push((idx.trim().to_string(), rhs));
    }
    out
}

fn pad<const N: usize>(s: &str) -> [u8; N] {
    let mut out = [b' '; N];
    let b = s.as_bytes();
    out[..b.len().min(N)].copy_from_slice(&b[..b.len().min(N)]);
    out
}

#[test]
fn table_sizes_match_aindex() {
    let ix = indices();
    assert_eq!(ix["IVTOT"], IVTOT);
    assert_eq!(ix["ICTOT"], ICTOT);
    assert_eq!(ix["IPTOT"], IPTOT);
    // Character lengths of the name arrays (AVL.INC).
    let inc = src("AVL.INC");
    for decl in [
        "CHARACTER*12 VARNAM, CONNAM",
        "CHARACTER*12 VARKEY",
        "CHARACTER*3  CONKEY",
        "CHARACTER*10 PARNAM",
        "CHARACTER*32 PARUNCH",
        "CHARACTER*40 STITLE, BTITLE, RTITLE",
    ] {
        assert!(inc.contains(decl), "{decl}");
    }
}

#[test]
fn names_and_keys_match_parset() {
    let ix = indices();
    let body = routine("PARSET");
    let check = |array: &str, want: usize, get: &dyn Fn(usize) -> Vec<u8>, n: usize| {
        let rows = assignments(&body, array, "");
        // Control rows use IV/IC; keep the fixed ones.
        let rows: Vec<_> = rows
            .into_iter()
            .filter(|(i, _)| ix.contains_key(i))
            .collect();
        assert_eq!(rows.len(), want, "{array}");
        for (idx, text) in rows {
            let k = ix[&idx];
            let mut padded = text.into_bytes();
            padded.resize(n.max(padded.len()), b' ');
            padded.truncate(n);
            assert_eq!(get(k), padded, "{array}({idx})");
        }
    };
    check(
        "VARNAM",
        IVTOT,
        &|k| Variable::ALL[k - 1].name().to_vec(),
        12,
    );
    check(
        "VARKEY",
        IVTOT,
        &|k| Variable::ALL[k - 1].key().to_vec(),
        12,
    );
    check(
        "CONNAM",
        ICTOT,
        &|k| Constraint::ALL[k - 1].name().to_vec(),
        12,
    );
    check(
        "CONKEY",
        ICTOT,
        &|k| Constraint::ALL[k - 1].key().to_vec(),
        3,
    );
    check(
        "PARNAM",
        IPTOT,
        &|k| Parameter::ALL[k - 1].name().to_vec(),
        10,
    );
    for (i, v) in Variable::ALL.iter().enumerate() {
        assert_eq!(v.index(), i + 1);
    }
    for (i, p) in Parameter::ALL.iter().enumerate() {
        assert_eq!(p.index(), i + 1);
    }
    // Every name is distinct, so INDEX lookups (T181) can tell them apart.
    let mut names: Vec<_> = Parameter::ALL.iter().map(|p| p.name()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), IPTOT);
}

#[test]
fn control_keys_match_parset() {
    // CONKEY(IC) = 'D' // digits, in a CHARACTER*3.
    for n in 1..=20 {
        let want = pad::<3>(&format!("D{n}"));
        assert_eq!(control_constraint_key(n), want);
    }
    assert_eq!(&control_constraint_key(100), b"D10");
}

#[test]
fn units_match_parnset() {
    let ix = indices();
    let body = routine("PARNSET");
    let rows = assignments(&body, "PARUNCH", "");
    let rows: Vec<_> = rows
        .into_iter()
        .filter(|(i, _)| ix.contains_key(i))
        .collect();
    assert_eq!(rows.len(), 19);
    // Distinct markers show which unit name each parameter takes.
    let units = UnitNames {
        length: "L!".into(),
        mass: "M!".into(),
        velocity: "V!".into(),
        density: "D!".into(),
        acceleration: "A!".into(),
        inertia: "I!".into(),
        latin1: false,
    };
    let var = HashMap::from([
        ("UNCHL", "L!"),
        ("UNCHM", "M!"),
        ("UNCHV", "V!"),
        ("UNCHD", "D!"),
        ("UNCHA", "A!"),
        ("UNCHI", "I!"),
    ]);
    let mut set = [false; IPTOT];
    for (idx, rhs) in &rows {
        let p = Parameter::ALL[ix[idx] - 1];
        let want = var.get(rhs.as_str()).map_or(rhs.as_str(), |v| v);
        assert_eq!(p.unit(&units), want, "PARUNCH({idx})");
        set[ix[idx] - 1] = true;
    }
    for (k, p) in Parameter::ALL.iter().enumerate() {
        if !set[k] {
            assert_eq!(p.unit(&units), "", "{p:?} is blank");
        }
    }
    // Names longer than 32 bytes are cut, as PARUNCH is CHARACTER*32.
    let long = UnitNames {
        velocity: "v".repeat(40),
        ..UnitNames::default()
    };
    assert_eq!(Parameter::Velocity.unit(&long), "v".repeat(32));
    // The derived names, cut at 32 bytes whole and not at their unit names
    // (T1550): a character in the cut is left out, or of a file read byte
    // by byte its first bytes are kept.
    let name = format!("a{}", "\u{20ac}".repeat(11));
    let text = format!(
        "Munit = 1 {name}\nLunit = 1 {}\nTunit = 1 s\n",
        "y".repeat(31)
    );
    let whole = &name[..31];
    let n = UnitNames::from_mass(&volar_io::mass::parse_mass_bytes(text.as_bytes()));
    assert_eq!([&n.mass, &n.density, &n.inertia], [whole; 3]);
    assert_eq!(n.velocity, format!("{}/", "y".repeat(31)));
    assert_eq!(n.acceleration, n.velocity);
    assert!(!n.latin1);
    let n = UnitNames::from_mass(&volar_io::mass::parse_mass_bytewise(text.as_bytes()));
    assert!(n.latin1);
    for u in [&n.mass, &n.density, &n.inertia, &Parameter::Ixx.unit(&n)] {
        let bytes = volar_io::text::latin1_bytes(u).unwrap();
        assert_eq!(bytes, name.as_bytes()[..32]);
    }
    let n = UnitNames::from_mass(&volar_io::mass::parse_mass("Munit = 1 kg\n"));
    assert_eq!(n.density, "kg/Lunit^3");
    // AVL's defaults without a mass file.
    let d = UnitNames::default();
    let got: Vec<String> = Parameter::ALL.iter().map(|p| p.unit(&d)).collect();
    assert_eq!(got[Parameter::Velocity as usize], "Lunit/Tunit");
    assert_eq!(got[Parameter::Density as usize], "Munit/Lunit^3");
    assert_eq!(got[Parameter::Gravity as usize], "Lunit/Tunit^2");
    assert_eq!(got[Parameter::TurnRadius as usize], "Lunit");
    assert_eq!(got[Parameter::Mass as usize], "Munit");
    assert_eq!(got[Parameter::Izx as usize], "Munit-Lunit^2");
}

#[test]
fn defaults_match_runini() {
    let ix = indices();
    let body = routine("RUNINI");
    let d = CaseDefaults {
        mach: 0.5,
        xyz_ref: [1.25, -2.5, 3.75],
        cd_ref: 0.0125,
        gravity: 9.81,
        density: 1.225,
        mass: 7.0,
        inertia: [[11.0, 12.0, 13.0], [21.0, 22.0, 23.0], [31.0, 32.0, 33.0]],
        visc: [0.1, 0.2, 0.3, 0.4],
    };
    let value = |rhs: &str| -> f64 {
        match rhs {
            "0." => 0.0,
            "MACH0" => d.mach,
            "GEE0" => d.gravity,
            "RHO0" => d.density,
            "RMASS0" => d.mass,
            "CDREF0" => d.cd_ref,
            "DCL_A0" => d.visc[0],
            "DCL_U0" => d.visc[1],
            "DCM_A0" => d.visc[2],
            "DCM_U0" => d.visc[3],
            r if r.starts_with("XYZREF0(") => d.xyz_ref[r[8..9].parse::<usize>().unwrap() - 1],
            r if r.starts_with("RINER0(") => {
                let i: usize = r[7..8].parse().unwrap();
                let j: usize = r[9..10].parse().unwrap();
                d.inertia[i - 1][j - 1]
            }
            r => panic!("unknown default {r}"),
        }
    };
    let rows = assignments(&body, "PARVAL", ",IR");
    let rows: Vec<_> = rows
        .into_iter()
        .filter(|(i, _)| ix.contains_key(i))
        .collect();
    assert_eq!(rows.len(), 18);
    let case = RunCase::initial(3, &d);
    let mut want = [0.0; IPTOT];
    for (idx, rhs) in &rows {
        want[ix[idx] - 1] = value(rhs);
    }
    for (k, p) in Parameter::ALL.iter().enumerate() {
        assert_eq!(case.parameter(*p).to_bits(), want[k].to_bits(), "{p:?}");
    }
    // ICON(IVxxx,IR) = ICxxx.
    let icon = assignments(&body, "ICON", ",IR");
    let icon: Vec<_> = icon
        .into_iter()
        .filter(|(i, _)| ix.contains_key(i))
        .collect();
    assert_eq!(icon.len(), IVTOT);
    for (iv, ic) in icon {
        let v = Variable::ALL[ix[&iv] - 1];
        assert_eq!(
            case.constraints[v as usize],
            Slot::Fixed(Constraint::ALL[ix[&ic] - 1])
        );
        assert_eq!(v.default_constraint().index(), ix[&ic]);
    }
    assert_eq!(
        &case.constraints[IVTOT..],
        &[Slot::Control(1), Slot::Control(2), Slot::Control(3)]
    );
    assert_eq!(case.constraint_values, vec![0.0; ICTOT + 3]);
    assert_eq!(case.trim, 0);
    assert!(
        body.iter()
            .any(|l| l.contains("RTITLE(IR) = ' -unnamed- '"))
    );
    assert_eq!(case.title, UNNAMED);
    assert_eq!(RunCase::initial(0, &d).constraints.len(), IVTOT);

    // AVL's defaults before any file: mass 1, unit inertia, g = rho = 1.
    let fresh = RunCase::initial(0, &CaseDefaults::default());
    for p in Parameter::ALL {
        let want = match p {
            Parameter::Mass
            | Parameter::Ixx
            | Parameter::Iyy
            | Parameter::Izz
            | Parameter::Gravity
            | Parameter::Density => 1.0,
            _ => 0.0,
        };
        assert_eq!(fresh.parameter(p), want, "{p:?}");
    }
}

/// Every sample `.run` file (written by AVL's `RUNSAV`): each case lists the
/// five fixed variables first, then all 30 parameters in order with the
/// names VOLAR gives. The files written by AVL since its 2013 CG-unit change
/// (`X_cg ... Lunit`) also carry the units VOLAR gives (from the sample's
/// `.mass` file, or AVL's defaults without one); older files print the CG in
/// the length unit or have no units, so only their names are checked.
#[test]
fn sample_run_files_list_names_and_units() {
    let runs = workspace_root().join(format!("reference/avl-{AVL_VERSION}/runs"));
    let mut files = 0;
    let mut cases = 0;
    let mut with_units = Vec::new();
    for entry in std::fs::read_dir(&runs).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("run") {
            continue;
        }
        let mass = path.with_extension("mass");
        let units = if mass.exists() {
            UnitNames::from_mass(&read_mass_file(&mass).unwrap())
        } else {
            UnitNames::default()
        };
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let new_units = text
            .lines()
            .any(|l| l.starts_with(" X_cg") && l.trim_end().ends_with("Lunit"));
        if new_units {
            with_units.push(name.clone());
        }
        for block in text.split(" Run case").skip(1) {
            cases += 1;
            let lines: Vec<&str> = block.lines().collect();
            let vars: Vec<&str> = lines
                .iter()
                .copied()
                .filter(|l| l.contains(" ->  "))
                .collect();
            assert!(vars.len() >= IVTOT, "{name}");
            for (v, line) in Variable::ALL.iter().zip(&vars) {
                assert_eq!(&line.as_bytes()[1..13], v.name(), "{name}: {line}");
            }
            let params: Vec<&str> = lines
                .iter()
                .copied()
                .filter(|l| !l.contains("->") && l.len() > 11 && &l[11..12] == "=")
                .collect();
            assert_eq!(params.len(), IPTOT, "{name}");
            for (p, line) in Parameter::ALL.iter().zip(&params) {
                // 1X, PARNAM, '=', G14.6, 1X, PARUNCH
                assert_eq!(&line.as_bytes()[1..11], p.name(), "{name}: {line}");
                if new_units {
                    assert_eq!(line[27..].trim_end(), p.unit(&units), "{name}: {line}");
                }
            }
        }
        files += 1;
    }
    assert_eq!(files, 16);
    assert!(cases >= 30, "{cases}");
    with_units.sort();
    assert_eq!(
        with_units,
        [
            "b737.run",
            "circle.run",
            "greff.run",
            "square.run",
            "supra.run",
            "test.run",
            "ttest.run",
            "w.run"
        ]
    );
}
