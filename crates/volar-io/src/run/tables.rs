//! Run-case tables from AVL's `avl.f` (task T057): the operating variables,
//! the constraints that drive them and the run-case parameters, with their
//! names (`PARSET`), unit names (`PARNSET`) and defaults (`RUNINI`).
//!
//! Names are the exact text AVL stores, blank-padded to the length of the
//! Fortran variable (`VARNAM`, `CONNAM`, `VARKEY`: 12, `CONKEY`: 3,
//! `PARNAM`: 10), so that `INDEX` lookups and printed tables can match AVL
//! byte for byte. Control variables follow the five fixed variables (`D1`,
//! `D2`, ...); their names come from the `.avl` file (see
//! `volar_geom::input::control_rows`).

use crate::mass::MassFile;

/// Number of fixed variables (`IVTOT`).
pub const IVTOT: usize = 5;
/// Number of fixed constraints (`ICTOT`).
pub const ICTOT: usize = 10;
/// Number of parameters (`IPTOT`).
pub const IPTOT: usize = 30;

/// Pad `s` with blanks (or cut it) to `N` bytes, as a Fortran assignment to a
/// `CHARACTER*N` variable does.
fn fixed<const N: usize>(s: &[u8]) -> [u8; N] {
    let mut out = [b' '; N];
    let n = s.len().min(N);
    out[..n].copy_from_slice(&s[..n]);
    out
}

/// An operating variable that a run case drives (`IV`, `AINDEX.INC`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Variable {
    /// Angle of attack (`IVALFA`).
    Alpha,
    /// Sideslip (`IVBETA`).
    Beta,
    /// Roll rate `pb/2V` (`IVROTX`).
    RollRate,
    /// Pitch rate `qc/2V` (`IVROTY`).
    PitchRate,
    /// Yaw rate `rb/2V` (`IVROTZ`).
    YawRate,
}

impl Variable {
    /// All fixed variables in AVL's order.
    pub const ALL: [Variable; IVTOT] = [
        Variable::Alpha,
        Variable::Beta,
        Variable::RollRate,
        Variable::PitchRate,
        Variable::YawRate,
    ];

    /// AVL's 1-based index `IV`.
    pub fn index(self) -> usize {
        self as usize + 1
    }

    /// `VARNAM(IV)` (`CHARACTER*12`).
    // Ported from AVL 3.52 avl.f: PARSET (VARNAM, VARKEY, CONNAM, CONKEY, PARNAM)
    pub fn name(self) -> [u8; 12] {
        fixed(match self {
            Variable::Alpha => b"alpha ",
            Variable::Beta => b"beta  ",
            Variable::RollRate => b"pb/2V ",
            Variable::PitchRate => b"qc/2V ",
            Variable::YawRate => b"rb/2V ",
        })
    }

    /// `VARKEY(IV)` (`CHARACTER*12`): the OPER menu key (first letter) and
    /// the rest of the word.
    pub fn key(self) -> [u8; 12] {
        fixed(match self {
            Variable::Alpha => b"A lpha".as_slice(),
            Variable::Beta => b"B eta",
            Variable::RollRate => b"R oll  rate",
            Variable::PitchRate => b"P itch rate",
            Variable::YawRate => b"Y aw   rate",
        })
    }

    /// The constraint each variable has in a new run case (`RUNINI`): its
    /// own value.
    pub fn default_constraint(self) -> Constraint {
        Constraint::ALL[self as usize]
    }
}

/// A constraint that fixes a variable (`IC`, `AINDEX.INC`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Constraint {
    /// `alpha` given (`ICALFA`).
    Alpha,
    /// `beta` given (`ICBETA`).
    Beta,
    /// `pb/2V` given (`ICROTX`).
    RollRate,
    /// `qc/2V` given (`ICROTY`).
    PitchRate,
    /// `rb/2V` given (`ICROTZ`).
    YawRate,
    /// Lift coefficient (`ICCL`).
    Cl,
    /// Side-force coefficient (`ICCY`).
    Cy,
    /// Rolling moment `Cl` (`ICMOMX`).
    RollMoment,
    /// Pitching moment `Cm` (`ICMOMY`).
    PitchMoment,
    /// Yawing moment `Cn` (`ICMOMZ`).
    YawMoment,
}

impl Constraint {
    /// All fixed constraints in AVL's order.
    pub const ALL: [Constraint; ICTOT] = [
        Constraint::Alpha,
        Constraint::Beta,
        Constraint::RollRate,
        Constraint::PitchRate,
        Constraint::YawRate,
        Constraint::Cl,
        Constraint::Cy,
        Constraint::RollMoment,
        Constraint::PitchMoment,
        Constraint::YawMoment,
    ];

    /// AVL's 1-based index `IC`.
    pub fn index(self) -> usize {
        self as usize + 1
    }

    /// `CONNAM(IC)` (`CHARACTER*12`).
    pub fn name(self) -> [u8; 12] {
        fixed(match self {
            Constraint::Alpha => b"alpha ".as_slice(),
            Constraint::Beta => b"beta  ",
            Constraint::RollRate => b"pb/2V ",
            Constraint::PitchRate => b"qc/2V ",
            Constraint::YawRate => b"rb/2V ",
            Constraint::Cl => b"CL    ",
            Constraint::Cy => b"CY    ",
            Constraint::RollMoment => b"Cl roll mom",
            Constraint::PitchMoment => b"Cm pitchmom",
            Constraint::YawMoment => b"Cn yaw  mom",
        })
    }

    /// `CONKEY(IC)` (`CHARACTER*3`): the key typed in the OPER menu.
    pub fn key(self) -> [u8; 3] {
        fixed(match self {
            Constraint::Alpha => b"A ".as_slice(),
            Constraint::Beta => b"B ",
            Constraint::RollRate => b"R ",
            Constraint::PitchRate => b"P ",
            Constraint::YawRate => b"Y ",
            Constraint::Cl => b"C ",
            Constraint::Cy => b"S ",
            Constraint::RollMoment => b"RM",
            Constraint::PitchMoment => b"PM",
            Constraint::YawMoment => b"YM",
        })
    }
}

/// `CONKEY` of control constraint `n` (from 1): `D<n>`, blank-padded.
pub fn control_constraint_key(n: usize) -> [u8; 3] {
    fixed(format!("D{n}").as_bytes())
}

/// A run-case parameter (`IP`, `AINDEX.INC`): the flight condition, mass
/// properties and viscous corrections of a run case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Parameter {
    /// `IPALFA`, deg.
    Alpha,
    /// `IPBETA`, deg.
    Beta,
    /// `IPROTX`.
    RollRate,
    /// `IPROTY`.
    PitchRate,
    /// `IPROTZ`.
    YawRate,
    /// `IPCL`.
    Cl,
    /// `IPCD0`: profile drag `CDo`.
    Cd0,
    /// `IPPHI`: bank angle, deg.
    Bank,
    /// `IPTHE`: elevation angle, deg.
    Elevation,
    /// `IPPSI`: heading angle, deg.
    Heading,
    /// `IPMACH`.
    Mach,
    /// `IPVEE`: velocity.
    Velocity,
    /// `IPRHO`: air density.
    Density,
    /// `IPGEE`: gravity.
    Gravity,
    /// `IPRAD`: turn radius.
    TurnRadius,
    /// `IPFAC`: load factor.
    LoadFactor,
    /// `IPXCG`.
    XCg,
    /// `IPYCG`.
    YCg,
    /// `IPZCG`.
    ZCg,
    /// `IPMASS`.
    Mass,
    /// `IPIXX`.
    Ixx,
    /// `IPIYY`.
    Iyy,
    /// `IPIZZ`.
    Izz,
    /// `IPIXY`.
    Ixy,
    /// `IPIYZ`.
    Iyz,
    /// `IPIZX`.
    Izx,
    /// `IPCLA`: viscous `CL_a` correction.
    ViscClA,
    /// `IPCLU`: viscous `CL_u` correction.
    ViscClU,
    /// `IPCMA`: viscous `CM_a` correction.
    ViscCmA,
    /// `IPCMU`: viscous `CM_u` correction.
    ViscCmU,
}

impl Parameter {
    /// All parameters in AVL's order.
    pub const ALL: [Parameter; IPTOT] = [
        Parameter::Alpha,
        Parameter::Beta,
        Parameter::RollRate,
        Parameter::PitchRate,
        Parameter::YawRate,
        Parameter::Cl,
        Parameter::Cd0,
        Parameter::Bank,
        Parameter::Elevation,
        Parameter::Heading,
        Parameter::Mach,
        Parameter::Velocity,
        Parameter::Density,
        Parameter::Gravity,
        Parameter::TurnRadius,
        Parameter::LoadFactor,
        Parameter::XCg,
        Parameter::YCg,
        Parameter::ZCg,
        Parameter::Mass,
        Parameter::Ixx,
        Parameter::Iyy,
        Parameter::Izz,
        Parameter::Ixy,
        Parameter::Iyz,
        Parameter::Izx,
        Parameter::ViscClA,
        Parameter::ViscClU,
        Parameter::ViscCmA,
        Parameter::ViscCmU,
    ];

    /// AVL's 1-based index `IP`.
    pub fn index(self) -> usize {
        self as usize + 1
    }

    /// `PARNAM(IP)` (`CHARACTER*10`).
    pub fn name(self) -> [u8; 10] {
        use Parameter::*;
        fixed(match self {
            Alpha => b"alpha    ".as_slice(),
            Beta => b"beta     ",
            RollRate => b"pb/2V    ",
            PitchRate => b"qc/2V    ",
            YawRate => b"rb/2V    ",
            Cl => b"CL       ",
            Cd0 => b"CDo      ",
            Bank => b"bank     ",
            Elevation => b"elevation",
            Heading => b"heading  ",
            Mach => b"Mach     ",
            Velocity => b"velocity ",
            Density => b"density  ",
            Gravity => b"grav.acc.",
            TurnRadius => b"turn_rad.",
            LoadFactor => b"load_fac.",
            XCg => b"X_cg     ",
            YCg => b"Y_cg     ",
            ZCg => b"Z_cg     ",
            Mass => b"mass     ",
            Ixx => b"Ixx      ",
            Iyy => b"Iyy      ",
            Izz => b"Izz      ",
            Ixy => b"Ixy      ",
            Iyz => b"Iyz      ",
            Izx => b"Izx      ",
            ViscClA => b"visc CL_a",
            ViscClU => b"visc CL_u",
            ViscCmA => b"visc CM_a",
            ViscCmU => b"visc CM_u",
        })
    }

    /// `PARUNCH(IP)` (`CHARACTER*32`, set by `PARNSET`) for the session's
    /// unit names, without its padding blanks.
    ///
    /// AVL gives the CG position the unit `Lunit` whatever the length unit
    /// is (its "bug 21 Feb 13" change), and VOLAR keeps that.
    // Ported from AVL 3.52 avl.f: PARNSET
    pub fn unit(self, units: &UnitNames) -> String {
        use Parameter::*;
        let name = match self {
            Alpha | Beta | Bank | Elevation | Heading => "deg",
            Velocity => units.velocity.as_str(),
            Density => units.density.as_str(),
            Gravity => units.acceleration.as_str(),
            TurnRadius => units.length.as_str(),
            XCg | YCg | ZCg => "Lunit",
            Mass => units.mass.as_str(),
            Ixx | Iyy | Izz | Ixy | Iyz | Izx => units.inertia.as_str(),
            _ => "",
        };
        if units.latin1 {
            let name: String = name.chars().take(32).collect();
            return name.trim_end_matches(' ').to_string();
        }
        let bytes = &name.as_bytes()[..name.len().min(32)];
        String::from_utf8_lossy(bytes)
            .trim_end_matches(' ')
            .to_string()
    }
}

/// The unit names `PARNSET` uses: AVL's `UNCHL`, `UNCHM`, `UNCHV`, `UNCHD`,
/// `UNCHA` and `UNCHI`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitNames {
    /// Length (`UNCHL`).
    pub length: String,
    /// Mass (`UNCHM`).
    pub mass: String,
    /// Velocity (`UNCHV`).
    pub velocity: String,
    /// Density (`UNCHD`).
    pub density: String,
    /// Acceleration (`UNCHA`).
    pub acceleration: String,
    /// Moment of inertia (`UNCHI`).
    pub inertia: String,
    /// The names hold a byte per character ([`MassFile::latin1`]): a run case
    /// file is written with those bytes.
    pub latin1: bool,
}

impl UnitNames {
    /// The names a mass file sets: its `Lunit`, `Munit` and the units that
    /// `UNITSET` derives from them and `Tunit`, cut at 32 bytes as AVL's are.
    pub fn from_mass(mass: &MassFile) -> Self {
        Self {
            length: mass.length_unit.unit.clone(),
            mass: mass.mass_unit.unit.clone(),
            velocity: mass.avl_velocity_unit(),
            density: mass.avl_density_unit(),
            acceleration: mass.avl_acceleration_unit(),
            inertia: mass.avl_inertia_unit(),
            latin1: mass.latin1,
        }
    }
}

impl Default for UnitNames {
    /// AVL's names with no mass file (`DEFINI`: `Lunit`, `Munit`, `Tunit`).
    fn default() -> Self {
        Self::from_mass(&MassFile::default())
    }
}

/// A variable's constraint or a constraint value: one of the fixed ones, or
/// that of control `D<n>` (`n` from 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot<T> {
    /// A fixed variable or constraint.
    Fixed(T),
    /// Control `D<n>`, from 1.
    Control(usize),
}

/// The values from the `.avl` (and `.mass`) files that `RUNINI` copies into
/// every new run case.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaseDefaults {
    /// `MACH0`: the `.avl` file's Mach.
    pub mach: f64,
    /// `XYZREF0`: the `.avl` file's reference point (the CG default).
    pub xyz_ref: [f64; 3],
    /// `CDREF0`: the `.avl` file's `CDp`.
    pub cd_ref: f64,
    /// `GEE0`: gravity (1 without a mass file).
    pub gravity: f64,
    /// `RHO0`: air density (1 without a mass file).
    pub density: f64,
    /// `RMASS0`: mass (1 without a mass file).
    pub mass: f64,
    /// `RINER0`: inertia tensor (identity without a mass file).
    pub inertia: [[f64; 3]; 3],
    /// `DCL_A0`, `DCL_U0`, `DCM_A0`, `DCM_U0`: viscous corrections.
    pub visc: [f64; 4],
}

impl Default for CaseDefaults {
    /// AVL's values before any file sets them: Mach 0, reference point at
    /// the origin, `CDp` 0, and `MASINI`'s unit gravity, density, mass and
    /// inertia.
    fn default() -> Self {
        Self {
            mach: 0.0,
            xyz_ref: [0.0; 3],
            cd_ref: 0.0,
            gravity: 1.0,
            density: 1.0,
            mass: 1.0,
            inertia: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            visc: [0.0; 4],
        }
    }
}

/// One run case as `RUNINI` sets it up.
#[derive(Debug, Clone, PartialEq)]
pub struct RunCase {
    /// `RTITLE` (`CHARACTER*40`), without its padding blanks.
    pub title: String,
    /// `ICON`: the constraint of each variable, the fixed variables first,
    /// then one per control.
    pub constraints: Vec<Slot<Constraint>>,
    /// `CONVAL`: the value of each constraint, the fixed constraints first,
    /// then one per control.
    pub constraint_values: Vec<f64>,
    /// `PARVAL`, in [`Parameter::ALL`] order.
    pub parameters: [f64; IPTOT],
    /// `ITRIM`: trim type (0 = none).
    pub trim: i32,
}

/// Title of a new run case (`RTITLE = ' -unnamed- '`, padding dropped).
pub const UNNAMED: &str = " -unnamed-";

impl RunCase {
    /// A new run case for a model with `n_controls` controls.
    // Ported from AVL 3.52 avl.f: RUNINI
    pub fn initial(n_controls: usize, d: &CaseDefaults) -> Self {
        let mut constraints: Vec<Slot<Constraint>> = Variable::ALL
            .iter()
            .map(|v| Slot::Fixed(v.default_constraint()))
            .collect();
        constraints.extend((1..=n_controls).map(Slot::Control));
        let mut p = [0.0; IPTOT];
        let mut set = |k: Parameter, v: f64| p[k as usize] = v;
        set(Parameter::Mach, d.mach);
        set(Parameter::Gravity, d.gravity);
        set(Parameter::Density, d.density);
        set(Parameter::XCg, d.xyz_ref[0]);
        set(Parameter::YCg, d.xyz_ref[1]);
        set(Parameter::ZCg, d.xyz_ref[2]);
        set(Parameter::Mass, d.mass);
        set(Parameter::Ixx, d.inertia[0][0]);
        set(Parameter::Iyy, d.inertia[1][1]);
        set(Parameter::Izz, d.inertia[2][2]);
        set(Parameter::Ixy, d.inertia[0][1]);
        set(Parameter::Iyz, d.inertia[1][2]);
        set(Parameter::Izx, d.inertia[2][0]);
        set(Parameter::Cd0, d.cd_ref);
        set(Parameter::ViscClA, d.visc[0]);
        set(Parameter::ViscClU, d.visc[1]);
        set(Parameter::ViscCmA, d.visc[2]);
        set(Parameter::ViscCmU, d.visc[3]);
        Self {
            title: UNNAMED.to_string(),
            constraints,
            constraint_values: vec![0.0; ICTOT + n_controls],
            parameters: p,
            trim: 0,
        }
    }

    /// The value of parameter `k`.
    pub fn parameter(&self, k: Parameter) -> f64 {
        self.parameters[k as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices_follow_aindex_inc() {
        assert_eq!(Variable::YawRate.index(), IVTOT);
        assert_eq!(Constraint::YawMoment.index(), ICTOT);
        assert_eq!(Parameter::ViscCmU.index(), IPTOT);
        assert_eq!(Parameter::Mach.index(), 11);
        assert_eq!(Parameter::Mass.index(), 20);
        assert_eq!(Constraint::Cl.index(), 6);
    }

    #[test]
    fn control_keys() {
        assert_eq!(&control_constraint_key(1), b"D1 ");
        assert_eq!(&control_constraint_key(12), b"D12");
    }
}
