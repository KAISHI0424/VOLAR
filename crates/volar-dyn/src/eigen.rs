//! Eigenvalues of the state-space system (replaces AVL's `EIGSOL` and its
//! EISPACK `RG` call with `faer`'s general eigensolver).

use crate::names::ModeName;
use crate::sysmat::{NSYS, je};
use volar_math::Portable;

/// AVL's tolerance on eigenvalue size (`ETOL` in the MODE menu): an
/// eigenvalue smaller than `ETOL * V / Bref` (in dimensional units) is a
/// neutral mode of the position and heading states and is not kept.
pub const ETOL: f64 = 1.0e-5;

/// A complex eigenvalue: real part (1/s) and imaginary part (rad/s).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Eigenvalue {
    /// Real part, 1/s.
    pub re: f64,
    /// Imaginary part, rad/s.
    pub im: f64,
}

/// Why the eigenvalues could not be computed.
#[derive(Debug, Clone, PartialEq)]
pub struct EigenError(pub String);

/// The eigenvalues of `a` that AVL keeps: those with
/// `re^2 + im^2 >= (ETOL * vee / (bref * unitl))^2`, as `EIGSOL` filters
/// them. States that stand alone (the position and the heading) are taken
/// off first, as `RG`'s balancing does. The order is `faer`'s, not
/// EISPACK's; complex pairs come with both signs of the imaginary part.
///
/// `a` can hold more states than the airplane's own, as
/// [`crate::response::washed_loop`]'s has: those come after them.
///
/// # Errors
/// When `faer`'s eigensolver does not converge.
// Ported from AVL 3.52 amode.f: EIGSOL (eigenvalues; EISPACK RG replaced by faer)
pub fn eigenvalues<const N: usize>(
    a: &[[f64; N]; N],
    vee: f64,
    bref: f64,
    unitl: f64,
) -> Result<Vec<Eigenvalue>, EigenError> {
    let parts = Isolated::of(a);
    let mut values: Vec<Eigenvalue> = scaled(parts.active_block(a))
        .0
        .eigenvalues()
        .map_err(|_| EigenError("the eigenvalues did not converge".to_string()))?
        .into_iter()
        .map(|c| Eigenvalue { re: c.re, im: c.im })
        .collect();
    values.extend(parts.isolated().map(|j| Eigenvalue {
        re: a[j][j],
        im: 0.0,
    }));
    values.retain(|e| above_tolerance(e, vee, bref, unitl));
    Ok(values)
}

/// The eigenvalue that decays slowest or grows fastest, the one with the
/// largest real part; of a pair the one with the positive frequency (T3170).
/// The system is stable when its real part is below zero. `None` when there
/// is none.
#[must_use]
pub fn least_damped(values: &[Eigenvalue]) -> Option<Eigenvalue> {
    let e = values.iter().max_by(|p, q| p.re.total_cmp(&q.re))?;
    Some(Eigenvalue {
        re: e.re,
        im: e.im.abs(),
    })
}

/// Whether `EIGSOL` keeps an eigenvalue: its size against [`ETOL`].
fn above_tolerance(e: &Eigenvalue, vee: f64, bref: f64, unitl: f64) -> bool {
    let brefd = bref * unitl;
    let etolsq = (ETOL * vee / brefd) * (ETOL * vee / brefd);
    e.re * e.re + e.im * e.im >= etolsq
}

/// The states whose eigenvalues stand on the matrix' diagonal, as the
/// permutations of `RG`'s balancing (`BALANC`) take them off before the
/// iteration, and the others.
///
/// The position and heading states are such: nothing depends on them. With
/// them left in, their zero eigenvalues and the bank angle's form a chain
/// and come out of an iteration as a root of round-off, 1e-5 to 1e-4 1/s,
/// above AVL's tolerance for some models, and a spiral mode of that size
/// has as large an error (T3123).
struct Isolated {
    /// The states no other state's equation holds (among those left when
    /// each was taken off), in the order taken off.
    free: Vec<usize>,
    /// The states whose own equation holds no other state (likewise).
    own: Vec<usize>,
    /// The other states, in ascending order.
    active: Vec<usize>,
}

impl Isolated {
    fn of<const N: usize>(a: &[[f64; N]; N]) -> Self {
        // T3229: how an angle turns another one, in 1/s, is what a steady
        // turn gives, or round-off (1e-34) in straight flight. Without
        // gravity nothing else depends on the angles, and that round-off
        // alone would hold them in the active block, whose balancing then
        // takes it for their size: the block's vectors came out as noise.
        let angle = |i: usize| [je::TH, je::PH, je::PS].contains(&i);
        let fastest = (0..N).map(|i| a[i][i].abs()).fold(0.0, f64::max);
        let held = |i: usize, j: usize| {
            let x = a[i][j];
            x != 0.0 && !(angle(i) && angle(j) && x.abs() <= 1e-12 * fastest)
        };
        let (mut free, mut own) = (Vec::new(), Vec::new());
        let mut active: Vec<usize> = (0..N).collect();
        loop {
            let alone = |entry: &dyn Fn(usize, usize) -> bool| {
                active
                    .iter()
                    .position(|&j| active.iter().all(|&i| i == j || !entry(i, j)))
            };
            if let Some(k) = alone(&|i, j| held(i, j)) {
                free.push(active.remove(k));
            } else if let Some(k) = alone(&|i, j| held(j, i)) {
                own.push(active.remove(k));
            } else {
                return Self { free, own, active };
            }
        }
    }

    fn isolated(&self) -> impl Iterator<Item = usize> {
        self.free.iter().chain(&self.own).copied()
    }

    fn active_block<const N: usize>(&self, a: &[[f64; N]; N]) -> faer::Mat<f64> {
        let n = self.active.len();
        faer::Mat::from_fn(n, n, |i, j| a[self.active[i]][self.active[j]])
    }

    /// The whole system's eigenvector for the eigenvalue `value` of the
    /// active block from the block's vector: a state of `own` doesn't move,
    /// one of `free` follows from its equation, the last taken off first.
    fn whole_vector<const N: usize>(
        &self,
        a: &[[f64; N]; N],
        value: Eigenvalue,
        block: impl Fn(usize) -> Complex,
    ) -> [Complex; N] {
        let mut v = [Complex { re: 0.0, im: 0.0 }; N];
        for (i, &state) in self.active.iter().enumerate() {
            v[state] = block(i);
        }
        for &j in self.free.iter().rev() {
            let sum = |f: fn(&Complex) -> f64| -> f64 {
                let terms = a[j].iter().zip(&v).enumerate();
                terms
                    .filter(|(k, (x, _))| *k != j && **x != 0.0)
                    .map(|(_, (x, c))| x * f(c))
                    .sum()
            };
            let (re, im) = (sum(|c| c.re), sum(|c| c.im));
            let (dr, di) = (value.re - a[j][j], value.im);
            let d2 = dr * dr + di * di;
            v[j] = Complex {
                re: (re * dr + im * di) / d2,
                im: (im * dr - re * di) / d2,
            };
        }
        v
    }
}

/// `m` with its rows and columns brought to like sizes, `D^-1 m D`, and the
/// diagonal of `D`: the scaling of `RG`'s balancing (`BALANC`), which
/// `faer`'s eigensolver leaves out. The states' units are far apart (a
/// speed beside an angle), and an iteration's round-off goes with the
/// largest entry: unscaled, a slow mode loses two digits (T3139). `D` holds
/// powers of two, so the scaling itself rounds nothing. An eigenvector `y`
/// of the result is `D^-1 x` of `m`'s `x`.
fn scaled(mut m: faer::Mat<f64>) -> (faer::Mat<f64>, Vec<f64>) {
    let n = m.nrows();
    let mut scale = vec![1.0; n];
    loop {
        let mut changed = false;
        for i in 0..n {
            let others = || (0..n).filter(|&j| j != i);
            let c: f64 = others().map(|j| m[(j, i)].abs()).sum();
            let r: f64 = others().map(|j| m[(i, j)].abs()).sum();
            // A state that stands alone, or one with an entry that is no
            // number: the eigensolver says what it makes of it.
            if c == 0.0 || r == 0.0 || !(c + r).is_finite() {
                continue;
            }
            // The column takes the factor f and the row 1/f.
            let (mut f, mut c2) = (1.0, c);
            while c2 < r / 2.0 {
                f *= 2.0;
                c2 *= 4.0;
            }
            while c2 >= r * 2.0 {
                f /= 2.0;
                c2 /= 4.0;
            }
            if (c2 + r) / f >= 0.95 * (c + r) {
                continue;
            }
            changed = true;
            scale[i] *= f;
            for j in 0..n {
                m[(i, j)] /= f;
            }
            for j in 0..n {
                m[(j, i)] *= f;
            }
        }
        if !changed {
            return (m, scale);
        }
    }
}

/// A complex number (an eigenvector component).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Complex {
    /// Real part.
    pub re: f64,
    /// Imaginary part.
    pub im: f64,
}

/// A kept eigenvalue and its eigenvector (state order of `sysmat::je`).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Mode {
    /// The eigenvalue.
    pub value: Eigenvalue,
    /// Its eigenvector, of unit 2-norm. The two modes of a conjugate pair
    /// have conjugate vectors, as `EIGSOL` stores them (it builds both
    /// from RG's one real/imaginary column pair).
    pub vector: [Complex; NSYS],
}

/// The eigenvalues AVL keeps (as [`eigenvalues`] filters them) with their
/// eigenvectors, as `EIGSOL` stores `EVAL` and `EVEC`. The vectors are
/// scaled to unit 2-norm (EISPACK's RG leaves them unscaled, so AVL's
/// scale differs by a complex factor per mode). Order as `faer` returns
/// the eigenvalues.
///
/// # Errors
/// When `faer`'s eigensolver does not converge or returns a zero vector.
// Ported from AVL 3.52 amode.f: EIGSOL (eigenvectors; EISPACK RG replaced by faer)
pub fn eigenmodes(
    a: &[[f64; NSYS]; NSYS],
    vee: f64,
    bref: f64,
    unitl: f64,
) -> Result<Vec<Mode>, EigenError> {
    let found = modes_where(a, |e| above_tolerance(e, vee, bref, unitl))?;
    Ok(as_modes(found))
}

/// [`eigenmodes`] without AVL's tolerance: every mode but those exactly at
/// zero, such as the position's and the heading's. For following a mode
/// to neutral stability, where the tolerance would drop it (T3124).
pub(crate) fn moving_modes(a: &[[f64; NSYS]; NSYS]) -> Result<Vec<Mode>, EigenError> {
    Ok(as_modes(modes_where(a, |e| e.re != 0.0 || e.im != 0.0)?))
}

/// The modes of the airplane's own states.
fn as_modes(found: Vec<(Eigenvalue, [Complex; NSYS])>) -> Vec<Mode> {
    let mode = |(value, vector)| Mode { value, vector };
    found.into_iter().map(mode).collect()
}

/// [`eigenmodes`] of a system that has other states after the airplane's
/// ([`crate::response::washed_loop`]), with `all` as [`moving_modes`]: each
/// mode's vector is the airplane's part of its own, to unit norm. `other` says
/// of an eigenvalue that its mode is one of those states' own, which may hold
/// nothing of the airplane: it is left out.
pub(crate) fn airplane_modes<const N: usize>(
    a: &[[f64; N]; N],
    (vee, bref, unitl): (f64, f64, f64),
    all: bool,
    other: impl Fn(&Eigenvalue) -> bool,
) -> Result<Vec<Mode>, EigenError> {
    let keep = |e: &Eigenvalue| {
        if all {
            e.re != 0.0 || e.im != 0.0
        } else {
            above_tolerance(e, vee, bref, unitl)
        }
    };
    modes_where(a, |e| keep(e) && !other(e))?
        .into_iter()
        .map(|(value, vector)| {
            let vector = unit(std::array::from_fn(|i| vector[i]))?;
            Ok(Mode { value, vector })
        })
        .collect()
}

/// The eigenvalues of `a` that `keep` keeps, each with its unit eigenvector.
fn modes_where<const N: usize>(
    a: &[[f64; N]; N],
    keep: impl Fn(&Eigenvalue) -> bool,
) -> Result<Vec<(Eigenvalue, [Complex; N])>, EigenError> {
    let parts = Isolated::of(a);
    let mut modes = Vec::new();
    if !parts.active.is_empty() {
        let (block, scale) = scaled(parts.active_block(a));
        let evd = block
            .eigen()
            .map_err(|_| EigenError("the eigenvectors did not converge".to_string()))?;
        let (u, s) = (evd.U(), evd.S().column_vector());
        let value = |j: usize| Eigenvalue {
            re: s[j].re,
            im: s[j].im,
        };
        let column = |j: usize| {
            let block = |i: usize| Complex {
                re: u[(i, j)].re * scale[i],
                im: u[(i, j)].im * scale[i],
            };
            unit(parts.whole_vector(a, value(j), block))
        };
        for j in 0..parts.active.len() {
            let value = value(j);
            if !keep(&value) {
                continue;
            }
            let mut vector = column(j)?;
            if value.im == 0.0 {
                real_vector(&mut vector);
            } else if value.im < 0.0 {
                // EIGSOL builds the negative-frequency vector as the
                // conjugate of its partner's.
                let partner = |k: &usize| s[*k].re == value.re && s[*k].im == -value.im;
                if let Some(k) = (0..parts.active.len()).find(partner) {
                    vector = column(k)?.map(|c| Complex {
                        re: c.re,
                        im: -c.im,
                    });
                }
            }
            modes.push((value, vector));
        }
    }
    for j in parts.isolated() {
        let value = Eigenvalue {
            re: a[j][j],
            im: 0.0,
        };
        if keep(&value) {
            let vector = inverse_iteration(a, value.re)?;
            modes.push((value, vector));
        }
    }
    Ok(modes)
}

/// The vector scaled to unit 2-norm.
fn unit<const N: usize>(mut vector: [Complex; N]) -> Result<[Complex; N], EigenError> {
    let norm = vector
        .iter()
        .map(|c| c.re * c.re + c.im * c.im)
        .sum::<f64>()
        .sqrt();
    if !(norm > 0.0 && norm.is_finite()) {
        return Err(EigenError(format!("an eigenvector has norm {norm}")));
    }
    for c in &mut vector {
        c.re /= norm;
        c.im /= norm;
    }
    Ok(vector)
}

/// Turns the vector of a real eigenvalue so its largest component is real,
/// then drops the round-off left in the imaginary parts: `EIGSOL` stores
/// `RG`'s real vector.
fn real_vector<const N: usize>(vector: &mut [Complex; N]) {
    let big = vector
        .iter()
        .copied()
        .max_by(|x, y| x.re.phypot(x.im).total_cmp(&y.re.phypot(y.im)))
        .unwrap_or(Complex { re: 1.0, im: 0.0 });
    let r = big.re.phypot(big.im);
    let (pr, pi) = (big.re / r, -big.im / r);
    for c in vector {
        *c = Complex {
            re: c.re * pr - c.im * pi,
            im: 0.0,
        };
    }
}

/// The unit vector of an eigenvalue on the diagonal ([`Isolated`]), by
/// inverse iteration.
fn inverse_iteration<const N: usize>(
    a: &[[f64; N]; N],
    value: f64,
) -> Result<[Complex; N], EigenError> {
    let size = a.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
    // A shift of round-off's size keeps the matrix from being singular to
    // the last bit.
    let shift = value + f64::EPSILON * size;
    let lu = faer::Mat::<f64>::from_fn(N, N, |i, j| a[i][j] - if i == j { shift } else { 0.0 })
        .partial_piv_lu();
    let mut vector: [Complex; N] = std::array::from_fn(|i| Complex {
        re: 1.0 + i as f64 / N as f64,
        im: 0.0,
    });
    // The other states' parts grow by 1e4 or so a step, the mode's by 1e14.
    for _ in 0..6 {
        let x = faer::Mat::<f64>::from_fn(N, 1, |i, _| vector[i].re);
        let x = faer::linalg::solvers::Solve::solve(&lu, &x);
        vector = unit(std::array::from_fn(|i| Complex {
            re: x[(i, 0)],
            im: 0.0,
        }))?;
    }
    Ok(vector)
}

/// [`eigenmodes`] in the order of AVL's EISPACK `RG` (T1018): the
/// diagonal positions of RG's real Schur form
/// ([`crate::eispack::rg_order`]), the order the MODE menu's `N` listing
/// and `W` file have. `faer`'s order stays when RG's iteration does not
/// converge.
///
/// # Errors
/// As [`eigenmodes`].
// Ported from AVL 3.52 amode.f: EIGSOL (the order of RG's WR, WI)
pub fn eigenmodes_rg_order(
    a: &[[f64; NSYS]; NSYS],
    vee: f64,
    bref: f64,
    unitl: f64,
) -> Result<Vec<Mode>, EigenError> {
    let modes = eigenmodes(a, vee, bref, unitl)?;
    let rows: Vec<Vec<f64>> = a.iter().map(|r| r.to_vec()).collect();
    let values: Vec<(f64, f64)> = modes.iter().map(|m| (m.value.re, m.value.im)).collect();
    let Some(order) = crate::eispack::rg_order(&rows, &values) else {
        return Ok(modes);
    };
    let mut slots: Vec<Option<Mode>> = modes.into_iter().map(Some).collect();
    Ok(order
        .into_iter()
        .map(|j| slots[j].take().expect("each mode once"))
        .collect())
}

/// The text of AVL's eigenvalue file (`EIGOUT`, the MODE menu's `W`
/// command): `# <title>` (the title padded to AVL's 80 bytes), `# `,
/// `#   Run case     Eigenvalue`, then one line `I7, 2G18.8` per
/// eigenvalue, run case by run case in the order given.
// Ported from AVL 3.52 amode.f: EIGOUT
pub fn eig_file(title: &str, runs: &[(usize, Vec<Eigenvalue>)]) -> String {
    use volar_io::fortran_fmt::{fortran_g, fortran_i};
    let title = volar_io::text::byte_field(title, 80);
    let mut out = format!("# {title}\n# \n#   Run case     Eigenvalue\n");
    for (run, values) in runs {
        for e in values {
            out.push(' ');
            out.push_str(&fortran_i(*run as i64, 7));
            out.push_str(&fortran_g(e.re, 18, 8));
            out.push_str(&fortran_g(e.im, 18, 8));
            out.push('\n');
        }
    }
    out
}

/// Run cases an eigenvalue data file can fill (AVL's `NRMAX`).
pub const NRMAX: usize = 25;

/// What [`read_eig_file`] read: AVL's `NEIGENDAT` and `EVALDAT`.
#[derive(Debug, Clone, PartialEq)]
pub struct EigData {
    /// The eigenvalues of run cases 1 to [`NRMAX`] (`runs[0]` is run case
    /// 1), at most [`NSYS`] each, in file order.
    pub runs: Vec<Vec<Eigenvalue>>,
    /// `true` when a line could not be read: AVL prints "File READ error"
    /// and keeps the eigenvalues read before it.
    pub read_error: bool,
}

/// Why [`read_eig_file`] read nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EigFileError {
    /// Fewer than the 3 header lines: AVL's `READ` has no `END=` there, so
    /// AVL stops with a Fortran runtime error.
    ShortHeader {
        /// The lines the file has.
        lines: usize,
    },
}

/// Reads an eigenvalue data file as AVL's `EIGINP` does (MODE's `D`
/// overlay data, a file `W` wrote): 3 header lines of any content, then
/// list-directed reads of `IR, SIGMA, OMEGA` until the end of the file. A
/// read may span lines (blank lines are skipped), the rest of a line after
/// its last value is ignored, and a null value (`,,` or `/`) keeps the
/// previous read's value. Run cases outside 1 to [`NRMAX`] are skipped,
/// and values past the [`NSYS`]th of a run case dropped. A value that is
/// not a number (or a run case that is not a whole number) stops the
/// reading with [`EigData::read_error`]; a read cut short by the end of
/// the file stores nothing.
///
/// # Errors
/// [`EigFileError::ShortHeader`] for a file of fewer than 3 lines.
// Ported from AVL 3.52 amode.f: EIGINP
pub fn read_eig_file(text: &str) -> Result<EigData, EigFileError> {
    use volar_io::userio::{Item, RecordsError, read_items_from_records};
    let mut records: Vec<&str> = text.split('\n').collect();
    if records.last() == Some(&"") {
        records.pop();
    }
    if records.len() < 3 {
        return Err(EigFileError::ShortHeader {
            lines: records.len(),
        });
    }
    let mut data = EigData {
        runs: vec![Vec::new(); NRMAX],
        read_error: false,
    };
    // IR, SIGMA and OMEGA keep their values from read to read (a null
    // value leaves them); before the first read they are taken as zero.
    let mut values = [0.0f64; 3];
    let mut at = 3;
    let items = [Item::Integer, Item::Real, Item::Real];
    loop {
        match read_items_from_records(&records[at..], &items) {
            Ok((fields, used)) => {
                for (v, f) in values.iter_mut().zip(&fields) {
                    if let Some(x) = f.value {
                        *v = x;
                    }
                }
                at += used.max(1);
                let ir = values[0];
                if ir >= 1.0 && ir <= NRMAX as f64 {
                    let run = &mut data.runs[ir as usize - 1];
                    if run.len() < NSYS {
                        run.push(Eigenvalue {
                            re: values[1],
                            im: values[2],
                        });
                    }
                }
            }
            Err(RecordsError::End) => break,
            Err(RecordsError::NotANumber { .. }) => {
                data.read_error = true;
                break;
            }
        }
    }
    Ok(data)
}

/// Computed eigenvalues matched with reference data (MODE's `D` overlay
/// shows both on the root-locus plot; this pairs them for a table).
#[derive(Debug, Clone, PartialEq)]
pub struct Pairing {
    /// (index in `computed`, index in `data`, distance |computed - data|),
    /// in the order they were paired: closest first.
    pub pairs: Vec<(usize, usize, f64)>,
    /// Computed eigenvalues left without a data value.
    pub unpaired_computed: Vec<usize>,
    /// Data values left without a computed eigenvalue.
    pub unpaired_data: Vec<usize>,
}

/// Pairs each computed eigenvalue with a data value (one run case's, as
/// [`read_eig_file`] reads them), closest pair first: the two values at
/// the smallest distance are paired and set aside, and so on until one of
/// the lists runs out (ties go to the lower indices). Not in AVL.
pub fn pair_with_data(computed: &[Eigenvalue], data: &[Eigenvalue]) -> Pairing {
    let mut free_c = vec![true; computed.len()];
    let mut free_d = vec![true; data.len()];
    let mut pairs = Vec::new();
    for _ in 0..computed.len().min(data.len()) {
        let mut best: Option<(usize, usize, f64)> = None;
        for (i, c) in computed.iter().enumerate().filter(|(i, _)| free_c[*i]) {
            for (j, d) in data.iter().enumerate().filter(|(j, _)| free_d[*j]) {
                let dist = (c.re - d.re).phypot(c.im - d.im);
                if best.is_none_or(|b| dist < b.2) {
                    best = Some((i, j, dist));
                }
            }
        }
        let (i, j, dist) = best.expect("both lists have free values");
        free_c[i] = false;
        free_d[j] = false;
        pairs.push((i, j, dist));
    }
    Pairing {
        pairs,
        unpaired_computed: (0..computed.len()).filter(|&i| free_c[i]).collect(),
        unpaired_data: (0..data.len()).filter(|&j| free_d[j]).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::{ETOL, eigenvalues};
    use crate::sysmat::NSYS;

    /// A block-diagonal system: a damped oscillator (-1 +- 2i), real
    /// values 3 and -0.5, and zeros. The zeros and a value just below
    /// AVL's tolerance are dropped; one just above it is kept.
    #[test]
    fn known_values_and_the_tolerance() {
        let (vee, bref, unitl) = (40.0, 8.0, 0.5);
        let tol = ETOL * vee / (bref * unitl);
        let mut a = [[0.0; NSYS]; NSYS];
        a[0][0] = -1.0;
        a[0][1] = 2.0;
        a[1][0] = -2.0;
        a[1][1] = -1.0;
        a[2][2] = 3.0;
        a[3][3] = -0.5;
        a[4][4] = 0.99 * tol;
        a[5][5] = -1.01 * tol;
        let mut got: Vec<(f64, f64)> = eigenvalues(&a, vee, bref, unitl)
            .unwrap()
            .iter()
            .map(|e| (e.re, e.im))
            .collect();
        got.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.total_cmp(&y.1)));
        let want = [
            (-1.0, -2.0),
            (-1.0, 2.0),
            (-0.5, 0.0),
            (-1.01 * tol, 0.0),
            (3.0, 0.0),
        ];
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (g, w) in got.iter().zip(want) {
            assert!(
                (g.0 - w.0).abs() <= 1e-14 && (g.1 - w.1).abs() <= 1e-14,
                "{got:?}"
            );
        }
    }
}

/// The left eigenvector of a mode and its participation factors.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LeftMode {
    /// The left eigenvector `w` (`w^H A = lambda w^H`), scaled so that
    /// `w^H v = 1` for the mode's (right) eigenvector `v`.
    pub vector: [Complex; NSYS],
    /// Participation factors `conj(w_k) v_k` of the states (state order of
    /// `sysmat::je`): how much each state takes part in the mode. They add
    /// up to 1.
    pub participation: [Complex; NSYS],
}

/// The condition number of each eigenvalue of `modes` (as [`eigenmodes`]
/// returns them for `a`): the norm of its left eigenvector scaled to
/// `w^H v = 1` with `v` of unit norm ([`left_modes`]). To first order a
/// change `E` of `A` moves the eigenvalue by at most this number times
/// the 2-norm of `E`, so a saved system printed to a few digits (MODE's
/// `S` file) or a perturbed model tells how far each eigenvalue can move.
/// AVL has no such output; this is a VOLAR addition.
///
/// # Errors
/// As [`left_modes`].
pub fn condition_numbers(a: &[[f64; NSYS]; NSYS], modes: &[Mode]) -> Result<Vec<f64>, EigenError> {
    Ok(left_modes(a, modes)?
        .iter()
        .map(|l| {
            l.vector
                .iter()
                .map(|c| c.re * c.re + c.im * c.im)
                .sum::<f64>()
                .sqrt()
        })
        .collect())
}

/// The left eigenvectors and participation factors of `modes` (as
/// [`eigenmodes`] returns them for `a`), one per mode in the same order.
/// AVL has no such output; this is a VOLAR addition for mode analysis.
/// Each left eigenvector is the conjugate of the eigenvector of `A^T` whose
/// eigenvalue lies nearest to the mode's.
///
/// # Errors
/// When `faer`'s eigensolver does not converge on `A^T`, or a mode's left
/// and right eigenvectors are orthogonal (a defective eigenvalue).
pub fn left_modes(a: &[[f64; NSYS]; NSYS], modes: &[Mode]) -> Result<Vec<LeftMode>, EigenError> {
    let right: Vec<_> = modes.iter().map(|m| (m.value, m.vector)).collect();
    let of = |(vector, (_, right)): ([Complex; NSYS], &(_, [Complex; NSYS]))| LeftMode {
        participation: std::array::from_fn(|k| {
            let (w, v) = (vector[k], right[k]);
            Complex {
                re: w.re * v.re + w.im * v.im,
                im: w.re * v.im - w.im * v.re,
            }
        }),
        vector,
    };
    let left = left_vectors(a, &right)?;
    Ok(left.into_iter().zip(&right).map(of).collect())
}

/// The left eigenvectors of [`left_modes`] from the eigenvalues and the right
/// ones, of a system of any size.
fn left_vectors<const N: usize>(
    a: &[[f64; N]; N],
    modes: &[(Eigenvalue, [Complex; N])],
) -> Result<Vec<[Complex; N]>, EigenError> {
    let (m, scale) = scaled(faer::Mat::from_fn(N, N, |i, j| a[j][i]));
    let evd = m
        .eigen()
        .map_err(|_| EigenError("the left eigenvectors did not converge".to_string()))?;
    let (vectors, s) = (evd.U(), evd.S().column_vector());
    let u = |k: usize, j: usize| Complex {
        re: vectors[(k, j)].re * scale[k],
        im: vectors[(k, j)].im * scale[k],
    };
    modes
        .iter()
        .map(|(l, right)| {
            let j = (0..N)
                .min_by(|&p, &q| {
                    let d = |k: usize| (s[k].re - l.re).phypot(s[k].im - l.im);
                    d(p).total_cmp(&d(q))
                })
                .unwrap_or(0);
            // w = conj(u), so w^H v = sum u_k v_k.
            let (mut dr, mut di) = (0.0, 0.0);
            for (k, v) in right.iter().enumerate() {
                let c = u(k, j);
                dr += c.re * v.re - c.im * v.im;
                di += c.re * v.im + c.im * v.re;
            }
            let d2 = dr * dr + di * di;
            if !(d2 > 0.0 && d2.is_finite()) {
                return Err(EigenError(format!(
                    "left and right eigenvectors of ({}, {}) are orthogonal",
                    l.re, l.im
                )));
            }
            // u / d, then w = conj(u / d).
            Ok(std::array::from_fn(|k| {
                let c = u(k, j);
                let (qr, qi) = ((c.re * dr + c.im * di) / d2, (c.im * dr - c.re * di) / d2);
                Complex { re: qr, im: -qi }
            }))
        })
        .collect()
}

/// The derivative of a mode's eigenvalue with respect to each entry of
/// the system matrix: `d lambda / d A_ij = conj(w_i) v_j`, with `w` the
/// left eigenvector scaled to `w^H v = 1` ([`left_modes`]) and `v` the
/// mode's eigenvector. Row `i`, column `j` as A's; [`eigenvalue_change`]
/// of a `da` is the sum of these times `da`'s entries. A VOLAR addition.
#[must_use]
pub fn entry_sensitivities(mode: &Mode, left: &LeftMode) -> [[Complex; NSYS]; NSYS] {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let (w, v) = (left.vector[i], mode.vector[j]);
            // conj(w) * v
            Complex {
                re: w.re * v.re + w.im * v.im,
                im: w.re * v.im - w.im * v.re,
            }
        })
    })
}

/// First-order change of a mode's eigenvalue for a change `da` of the
/// system matrix: `w^H dA v` (with `w^H v = 1`, as [`left_modes`] scales
/// `w`). Divide `da` by the change of a stability derivative to get the
/// eigenvalue's derivative with respect to it. A VOLAR addition (AVL has no
/// such output).
#[must_use]
pub fn eigenvalue_change(mode: &Mode, left: &LeftMode, da: &[[f64; NSYS]; NSYS]) -> Eigenvalue {
    change(&mode.vector, &left.vector, da)
}

/// The eigenvalues of `a` that AVL keeps, each with its change
/// ([`eigenvalue_change`]) for the change `da` of `a`, of a system of any size.
///
/// # Errors
/// As [`left_modes`].
pub(crate) fn changes<const N: usize>(
    a: &[[f64; N]; N],
    da: &[[f64; N]; N],
    (vee, bref, unitl): (f64, f64, f64),
) -> Result<Vec<(Eigenvalue, Eigenvalue)>, EigenError> {
    let modes = modes_where(a, |e| above_tolerance(e, vee, bref, unitl))?;
    let left = left_vectors(a, &modes)?;
    let of = |((value, right), left): (&(Eigenvalue, _), _)| (*value, change(right, left, da));
    Ok(modes.iter().zip(&left).map(of).collect())
}

/// `w^H dA v`.
fn change<const N: usize>(
    right: &[Complex; N],
    left: &[Complex; N],
    da: &[[f64; N]; N],
) -> Eigenvalue {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, row) in da.iter().enumerate() {
        // (dA v)_i
        let (mut xr, mut xi) = (0.0, 0.0);
        for (d, v) in row.iter().zip(right) {
            xr += d * v.re;
            xi += d * v.im;
        }
        // conj(w_i) * (dA v)_i
        let w = left[i];
        re += w.re * xr + w.im * xi;
        im += w.re * xi - w.im * xr;
    }
    Eigenvalue { re, im }
}

/// How strongly each control excites each mode: `|w^H b_j|` for each left
/// eigenvector `w` ([`left_modes`], scaled so `w^H v = 1`) and each
/// column `b_j` of the control matrix `b` (one row per state). With unit
/// right eigenvectors these are the magnitudes of the modal coordinates
/// of `B`'s columns. One row per mode, one column per control. A VOLAR
/// addition.
///
/// # Panics
/// When `b` does not have `NSYS` rows of equal length.
#[must_use]
pub fn control_participation(left: &[LeftMode], b: &[Vec<f64>]) -> Vec<Vec<f64>> {
    assert_eq!(b.len(), NSYS, "b needs one row per state");
    let nc = b[0].len();
    assert!(b.iter().all(|r| r.len() == nc), "b rows differ in length");
    left.iter()
        .map(|l| {
            (0..nc)
                .map(|j| {
                    let (mut re, mut im) = (0.0, 0.0);
                    for (w, row) in l.vector.iter().zip(b) {
                        // conj(w_i) b_ij
                        re += w.re * row[j];
                        im -= w.im * row[j];
                    }
                    re.phypot(im)
                })
                .collect()
        })
        .collect()
}

/// First-order changes of an oscillatory mode's damping ratio
/// `zeta = -Re(lambda) / |lambda|` and natural frequency
/// `omega_n = |lambda|` (rad/s), as [`damping_change`] gives them.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DampingChange {
    /// Change of the damping ratio.
    pub damping_ratio: f64,
    /// Change of the natural frequency, rad/s.
    pub natural_frequency: f64,
}

/// [`damping_change`] refuses a real eigenvalue: its damping ratio is
/// fixed at 1 or -1, so it has no first-order change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RealMode(pub Eigenvalue);

impl std::fmt::Display for RealMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "eigenvalue {} is real: a real mode has no damping-ratio change",
            self.0.re
        )
    }
}

impl std::error::Error for RealMode {}

/// The first-order changes of an oscillatory mode's damping ratio and
/// natural frequency for the eigenvalue change `change` of the eigenvalue
/// `value` (from [`eigenvalue_change`]): with `omega = |lambda|`,
/// `d omega = (Re lambda d Re + Im lambda d Im) / omega` and
/// `d zeta = (-d Re + Re lambda d omega / omega) / omega`. A VOLAR
/// addition.
///
/// # Errors
/// [`RealMode`] when `value` has no imaginary part.
pub fn damping_change(value: Eigenvalue, change: Eigenvalue) -> Result<DampingChange, RealMode> {
    if value.im == 0.0 {
        return Err(RealMode(value));
    }
    let omega = value.re.phypot(value.im);
    let d_omega = (value.re * change.re + value.im * change.im) / omega;
    let d_zeta = (-change.re + value.re * d_omega / omega) / omega;
    Ok(DampingChange {
        damping_ratio: d_zeta,
        natural_frequency: d_omega,
    })
}

/// A stability derivative of SYSMAT's inputs: a force (`CX`, `CY`, `CZ`)
/// or moment (`Cl`, `Cm`, `Cn`) coefficient's derivative with respect to
/// one of the six velocity and rate components (`u`, `v`, `w`, `p`, `q`,
/// `r`), as `SysInputs::cftot_u` and `SysInputs::cmtot_u` hold them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Derivative {
    /// `false` for a force, `true` for a moment.
    pub moment: bool,
    /// The coefficient's axis: 0, 1, 2 for x, y, z (`CX`/`Cl` ...).
    pub axis: usize,
    /// The component: 0 to 5 for `u`, `v`, `w`, `p`, `q`, `r`.
    pub component: usize,
}

impl Derivative {
    /// All 36, forces first, each by axis then component.
    #[must_use]
    pub fn all() -> Vec<Self> {
        let mut out = Vec::with_capacity(36);
        for moment in [false, true] {
            for axis in 0..3 {
                for component in 0..6 {
                    out.push(Self {
                        moment,
                        axis,
                        component,
                    });
                }
            }
        }
        out
    }

    /// Its name, e.g. `CZ_w` or `Cm_q`.
    #[must_use]
    pub fn name(self) -> String {
        let coef = if self.moment {
            ["Cl", "Cm", "Cn"][self.axis]
        } else {
            ["CX", "CY", "CZ"][self.axis]
        };
        format!("{coef}_{}", ["u", "v", "w", "p", "q", "r"][self.component])
    }

    /// The change of SYSMAT's `A` per unit of this derivative: SYSMAT is
    /// affine in it, so the difference of the systems at the value plus
    /// and minus one half.
    ///
    /// # Errors
    /// When SYSMAT refuses the inputs.
    pub fn matrix_change(
        self,
        inp: &crate::sysmat::SysInputs,
    ) -> Result<[[f64; NSYS]; NSYS], Vec<crate::sysmat::Missing>> {
        let moved = |d: f64| {
            let mut p = inp.clone();
            let table = if self.moment {
                &mut p.cmtot_u
            } else {
                &mut p.cftot_u
            };
            table[self.component][self.axis] += d;
            crate::sysmat::sysmat(&p).map(|s| s.a)
        };
        let (a1, a0) = (moved(0.5)?, moved(-0.5)?);
        Ok(std::array::from_fn(|i| {
            std::array::from_fn(|j| a1[i][j] - a0[i][j])
        }))
    }
}

/// Each mode's change of `w^H b_n` (the modal coordinate of control `n`'s
/// column of B, whose size [`control_participation`] gives) per unit of
/// that control's force (`moment` false) or moment derivative about
/// `axis`, from [`crate::sysmat::control_entries`]; the same for every
/// control. A VOLAR addition.
///
/// # Errors
/// When SYSMAT refuses the inputs.
pub fn control_sensitivity(
    inp: &crate::sysmat::SysInputs,
    left: &[LeftMode],
    moment: bool,
    axis: usize,
) -> Result<Vec<Complex>, Vec<crate::sysmat::Missing>> {
    let entries = crate::sysmat::control_entries(inp, moment, axis)?;
    Ok(left
        .iter()
        .map(|l| {
            let (mut re, mut im) = (0.0, 0.0);
            for &(i, x) in &entries {
                // conj(w_i) * x
                re += l.vector[i].re * x;
                im -= l.vector[i].im * x;
            }
            Complex { re, im }
        })
        .collect())
}

/// A mass property of SYSMAT's inputs (`PARVAL`), for
/// [`mass_sensitivities`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MassParameter {
    /// The mass.
    Mass,
    /// The roll inertia `Ixx`.
    Ixx,
    /// The pitch inertia `Iyy`.
    Iyy,
    /// The yaw inertia `Izz`.
    Izz,
    /// The product of inertia `Ixy` (T1228).
    Ixy,
    /// The product of inertia `Iyz` (T1228).
    Iyz,
    /// The product of inertia `Izx` (T1228).
    Izx,
}

impl MassParameter {
    /// The seven, in this order: mass, `Ixx`, `Iyy`, `Izz`, then (T1228)
    /// the products `Ixy`, `Iyz`, `Izx` (AVL's `PARVAL` order).
    #[must_use]
    pub fn all() -> [Self; 7] {
        [
            Self::Mass,
            Self::Ixx,
            Self::Iyy,
            Self::Izz,
            Self::Ixy,
            Self::Iyz,
            Self::Izx,
        ]
    }

    /// The size a relative step of this parameter is taken of (T1228):
    /// its own value; for a product of inertia the larger of its value
    /// and the largest principal inertia, as products are zero or round-off
    /// small on most samples (supra's `Ixy` is 7e-10 of an `Izz` of 0.57).
    #[must_use]
    pub fn scale(self, parval: &[f64]) -> f64 {
        use crate::sysmat::ip;
        let own = parval[self.index()].abs();
        match self {
            Self::Ixy | Self::Iyz | Self::Izx => parval[ip::IXX..ip::IXX + 3]
                .iter()
                .fold(own, |m, x| m.max(x.abs())),
            _ => own,
        }
    }

    /// Its index in `SysInputs::parval`.
    #[must_use]
    pub fn index(self) -> usize {
        use crate::sysmat::ip;
        match self {
            Self::Mass => ip::MASS,
            Self::Ixx => ip::IXX,
            Self::Iyy => ip::IXX + 1,
            Self::Izz => ip::IXX + 2,
            Self::Ixy => ip::IXX + 3,
            Self::Iyz => ip::IXX + 4,
            Self::Izx => ip::IXX + 5,
        }
    }
}

/// Each mode's eigenvalue change per unit of the mass, each principal
/// inertia and (T1228) each product of inertia ([`MassParameter::all`]
/// order): `w^H (dA/dp) v`, with `dA/dp` from central differences of
/// SYSMAT (A is not affine in them), step `1e-4` of
/// [`MassParameter::scale`] (the value itself; for a product at least the
/// largest principal inertia), Richardson-extrapolated. A VOLAR addition.
///
/// # Errors
/// When SYSMAT refuses the inputs, or the inputs moved by a step.
pub fn mass_sensitivities(
    inp: &crate::sysmat::SysInputs,
    modes: &[Mode],
    left: &[LeftMode],
) -> Result<Vec<(MassParameter, Vec<Eigenvalue>)>, Vec<crate::sysmat::Missing>> {
    crate::sysmat::sysmat(inp)?;
    MassParameter::all()
        .into_iter()
        .map(|p| {
            let k = p.index();
            let h = 1e-4 * p.scale(&inp.parval);
            let a_at = |x: f64| {
                let mut q = inp.clone();
                q.parval[k] += x;
                crate::sysmat::sysmat(&q).map(|s| s.a)
            };
            let diff = |h: f64| -> Result<[[f64; NSYS]; NSYS], Vec<crate::sysmat::Missing>> {
                let (a1, a0) = (a_at(h)?, a_at(-h)?);
                Ok(std::array::from_fn(|i| {
                    std::array::from_fn(|j| (a1[i][j] - a0[i][j]) / (2.0 * h))
                }))
            };
            let (d1, d2) = (diff(h)?, diff(0.5 * h)?);
            let da: [[f64; NSYS]; NSYS] =
                std::array::from_fn(|i| std::array::from_fn(|j| (4.0 * d2[i][j] - d1[i][j]) / 3.0));
            Ok((
                p,
                modes
                    .iter()
                    .zip(left)
                    .map(|(m, l)| eigenvalue_change(m, l, &da))
                    .collect(),
            ))
        })
        .collect()
}

/// The `n` derivatives that move mode `mode`'s eigenvalue most per unit in
/// a sensitivity table ([`sensitivity_table`] or
/// [`sparse_sensitivity_table`]), largest `|d lambda|` first, ties in the
/// table's order; at most the table's length. A VOLAR addition.
///
/// # Panics
/// When a row has no entry `mode`.
#[must_use]
pub fn top_sensitivities(
    table: &[(Derivative, Vec<Eigenvalue>)],
    mode: usize,
    n: usize,
) -> Vec<(Derivative, Eigenvalue)> {
    let mut all: Vec<_> = table.iter().map(|(d, r)| (*d, r[mode])).collect();
    // A stable sort keeps the table's order among equal sizes.
    all.sort_by(|a, b| b.1.re.phypot(b.1.im).total_cmp(&a.1.re.phypot(a.1.im)));
    all.truncate(n);
    all
}

/// The damping-ratio and natural-frequency changes of a sensitivity
/// table ([`sensitivity_table`] or [`sparse_sensitivity_table`]): each
/// entry through [`damping_change`] with its mode's eigenvalue, `None` for
/// a real mode (its damping ratio has no first-order change). One row per
/// derivative, one entry per mode, in the table's order. A VOLAR addition.
#[must_use]
pub fn damping_table(
    modes: &[Mode],
    table: &[(Derivative, Vec<Eigenvalue>)],
) -> Vec<(Derivative, Vec<Option<DampingChange>>)> {
    table
        .iter()
        .map(|(d, row)| {
            (
                *d,
                modes
                    .iter()
                    .zip(row)
                    .map(|(m, e)| damping_change(m.value, *e).ok())
                    .collect(),
            )
        })
        .collect()
}

/// [`sensitivity_table`] without dense products: each derivative's
/// [`crate::sysmat::derivative_pattern`] has at most three nonzero entries
/// ([`crate::sysmat::derivative_entries`]) (one
/// column, three rows), so each entry is three products with the mode's
/// [`entry_sensitivities`]. Equal to [`sensitivity_table`] up to round-off
/// (the patterns are built directly, not as SYSMAT differences). A VOLAR
/// addition.
///
/// # Errors
/// When SYSMAT refuses the inputs.
pub fn sparse_sensitivity_table(
    inp: &crate::sysmat::SysInputs,
    modes: &[Mode],
    left: &[LeftMode],
) -> Result<Vec<(Derivative, Vec<Eigenvalue>)>, Vec<crate::sysmat::Missing>> {
    let all = Derivative::all();
    let list: Vec<_> = all
        .iter()
        .map(|d| (d.moment, d.axis, d.component))
        .collect();
    let nonzeros = crate::sysmat::derivative_entries(inp, &list)?;
    let sens: Vec<_> = modes
        .iter()
        .zip(left)
        .map(|(m, l)| entry_sensitivities(m, l))
        .collect();
    Ok(all
        .into_iter()
        .zip(&nonzeros)
        .map(|(d, nz)| {
            let row = sens
                .iter()
                .map(|s| {
                    let (mut re, mut im) = (0.0, 0.0);
                    for &(i, j, x) in nz {
                        re += x * s[i][j].re;
                        im += x * s[i][j].im;
                    }
                    Eigenvalue { re, im }
                })
                .collect();
            (d, row)
        })
        .collect())
}

/// The sensitivity table: for each of the 36 derivatives ([`Derivative::all`]
/// order), the change of each mode's eigenvalue per unit of it
/// ([`eigenvalue_change`]). `modes` and `left` as [`left_modes`] pairs them.
///
/// # Errors
/// When SYSMAT refuses the inputs.
pub fn sensitivity_table(
    inp: &crate::sysmat::SysInputs,
    modes: &[Mode],
    left: &[LeftMode],
) -> Result<Vec<(Derivative, Vec<Eigenvalue>)>, Vec<crate::sysmat::Missing>> {
    Derivative::all()
        .into_iter()
        .map(|d| {
            let da = d.matrix_change(inp)?;
            Ok((
                d,
                modes
                    .iter()
                    .zip(left)
                    .map(|(m, l)| eigenvalue_change(m, l, &da))
                    .collect(),
            ))
        })
        .collect()
}

/// One state of [`sensitivity_sweep`]: its modes, their left
/// eigenvectors and its [`sparse_sensitivity_table`].
#[derive(Debug, Clone, PartialEq)]
pub struct SweepSensitivities {
    /// The modes ([`eigenmodes`]).
    pub modes: Vec<Mode>,
    /// Their left eigenvectors ([`left_modes`]).
    pub left: Vec<LeftMode>,
    /// The sensitivity table ([`sparse_sensitivity_table`]).
    pub table: Vec<(Derivative, Vec<Eigenvalue>)>,
}

/// Why [`sensitivity_sweep`] stopped: the state (from 0) and the reason.
#[derive(Debug, Clone, PartialEq)]
pub enum SensitivitySweepError {
    /// SYSMAT refused the state's inputs.
    Refused {
        /// The state, from 0.
        index: usize,
        /// What SYSMAT found missing.
        missing: Vec<crate::sysmat::Missing>,
    },
    /// The eigensolver failed.
    Eigen {
        /// The state, from 0.
        index: usize,
        /// The solver's error.
        error: EigenError,
    },
}

impl std::fmt::Display for SensitivitySweepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused { index, missing } => {
                write!(
                    f,
                    "state {}: SYSMAT refused it: {}",
                    index + 1,
                    crate::sysmat::not_positive(missing)
                )
            }
            Self::Eigen { index, error } => write!(f, "state {}: {}", index + 1, error.0),
        }
    }
}

impl std::error::Error for SensitivitySweepError {}

/// The modes and sparse sensitivity table of each state of a sweep (one
/// SYSMAT, [`eigenmodes`] and [`left_modes`] each), stopping at the first
/// state that fails. A VOLAR addition.
///
/// # Errors
/// [`SensitivitySweepError`] with the failing state's index.
pub fn sensitivity_sweep(
    inputs: &[crate::sysmat::SysInputs],
) -> Result<Vec<SweepSensitivities>, SensitivitySweepError> {
    use crate::sysmat::ip;
    inputs
        .iter()
        .enumerate()
        .map(|(index, inp)| {
            let refused = |missing| SensitivitySweepError::Refused { index, missing };
            let eigen = |error| SensitivitySweepError::Eigen { index, error };
            let a = crate::sysmat::sysmat(inp).map_err(refused)?.a;
            let modes = eigenmodes(&a, inp.parval[ip::VEE], inp.bref, inp.unitl).map_err(eigen)?;
            let left = left_modes(&a, &modes).map_err(eigen)?;
            let table = sparse_sensitivity_table(inp, &modes, &left).map_err(refused)?;
            Ok(SweepSensitivities { modes, left, table })
        })
        .collect()
}

/// Why [`track_modes`] could not follow the modes: the state (from 0)
/// whose mode count differs from the first state's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeCountChanged {
    /// The state, from 0.
    pub index: usize,
    /// Its number of modes.
    pub found: usize,
    /// The first state's.
    pub expected: usize,
}

impl std::fmt::Display for ModeCountChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "state {} has {} modes, the first state {}",
            self.index + 1,
            self.found,
            self.expected
        )
    }
}

impl std::error::Error for ModeCountChanged {}

/// Follows the modes of a sweep from state to state: `order[s][k]` is the
/// index of state `s`'s mode on track `k` (track `k` starts at the first
/// state's mode `k`). Each state's modes are matched to the previous
/// state's by eigenvector overlap `|v_prev^H v|` (unit vectors), the
/// largest pair first, each mode used once. A VOLAR addition.
///
/// A conjugate pair stays together (T2819): its two tracks go on to one
/// pair, each with the sign of its imaginary part, or, where the pair
/// splits, to two real modes, the larger of them on the track that had the
/// positive imaginary part. Two real tracks that meet become a pair the
/// same way round. (The overlap can't tell a pair's halves apart there:
/// both have the same with a real vector.)
///
/// # Errors
/// [`ModeCountChanged`] when a state has another number of modes.
pub fn track_modes(states: &[Vec<Mode>]) -> Result<Vec<Vec<usize>>, ModeCountChanged> {
    let Some(first) = states.first() else {
        return Ok(Vec::new());
    };
    let n = first.len();
    let mut order: Vec<Vec<usize>> = vec![(0..n).collect()];
    for (index, modes) in states.iter().enumerate().skip(1) {
        if modes.len() != n {
            return Err(ModeCountChanged {
                index,
                found: modes.len(),
                expected: n,
            });
        }
        let prev_modes = &states[index - 1];
        let prev = &order[index - 1];
        // Overlap of track k (previous state's mode prev[k]) with mode j.
        let mut pairs: Vec<(f64, usize, usize)> = Vec::with_capacity(n * n);
        for (k, &pk) in prev.iter().enumerate() {
            let v = &prev_modes[pk].vector;
            for (j, m) in modes.iter().enumerate() {
                let (mut re, mut im) = (0.0, 0.0);
                for (a, b) in v.iter().zip(&m.vector) {
                    // conj(a) * b
                    re += a.re * b.re + a.im * b.im;
                    im += a.re * b.im - a.im * b.re;
                }
                pairs.push((re.phypot(im), k, j));
            }
        }
        // Largest first; ties keep track and mode order (stable sort).
        pairs.sort_by(|x, y| y.0.total_cmp(&x.0));
        let from: Vec<Eigenvalue> = prev.iter().map(|&p| prev_modes[p].value).collect();
        let to: Vec<Eigenvalue> = modes.iter().map(|m| m.value).collect();
        order.push(matched(&pairs, &from, &to));
    }
    Ok(order)
}

/// Each complex value's conjugate among `values`; `None` for a real one
/// (or one without).
fn conjugates(values: &[Eigenvalue]) -> Vec<Option<usize>> {
    let mut of = vec![None; values.len()];
    for (i, a) in values.iter().enumerate() {
        if a.im <= 0.0 {
            continue;
        }
        let gap = |j: usize| (values[j].re - a.re).phypot(values[j].im + a.im);
        let free = (0..values.len()).filter(|&j| values[j].im < 0.0 && of[j].is_none());
        if let Some(j) = free.min_by(|&x, &y| gap(x).total_cmp(&gap(y))) {
            of[i] = Some(j);
            of[j] = Some(i);
        }
    }
    of
}

/// [`track_modes`]' step: the mode of values `to` each track of values
/// `from` goes on to, `pairs` being the overlaps of (track, mode), largest
/// first.
fn matched(pairs: &[(f64, usize, usize)], from: &[Eigenvalue], to: &[Eigenvalue]) -> Vec<usize> {
    const FREE: usize = usize::MAX;
    let (tracks, targets) = (conjugates(from), conjugates(to));
    let mut next = vec![FREE; from.len()];
    let mut used = vec![false; to.len()];
    for &(_, k, j) in pairs {
        if next[k] != FREE || used[j] {
            continue;
        }
        // The track and the mode that go along: a conjugate, or for a real
        // one beside a pair the free real one with the next largest overlap.
        let (k2, j2) = match (tracks[k], targets[j]) {
            (None, None) => {
                next[k] = j;
                used[j] = true;
                continue;
            }
            (Some(k2), Some(j2)) => (k2, j2),
            (Some(k2), None) => {
                let other = |&&(_, a, b): &&(f64, usize, usize)| {
                    a == k && b != j && !used[b] && targets[b].is_none()
                };
                match pairs.iter().find(other) {
                    Some(&(_, _, j2)) => (k2, j2),
                    // The last real mode is a real track's.
                    None => continue,
                }
            }
            (None, Some(j2)) => {
                let other = |&&(_, a, b): &&(f64, usize, usize)| {
                    b == j && a != k && next[a] == FREE && tracks[a].is_none()
                };
                match pairs.iter().find(other) {
                    Some(&(_, k2, _)) => (k2, j2),
                    None => continue,
                }
            }
        };
        // The upper half, or the larger real value, first.
        let upper = |v: &[Eigenvalue], a: usize, b: usize| {
            let (x, y) = (v[a], v[b]);
            if (x.im, x.re) >= (y.im, y.re) {
                [a, b]
            } else {
                [b, a]
            }
        };
        for (k, j) in upper(from, k, k2).into_iter().zip(upper(to, j, j2)) {
            next[k] = j;
            used[j] = true;
        }
    }
    next
}

/// A sign change of a tracked mode's real part between two neighbouring
/// states of a sweep ([`crossings`]).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Crossing {
    /// The track ([`track_modes`]), from 0.
    pub track: usize,
    /// The first of the two states, from 0.
    pub state: usize,
    /// The sweep parameter where the real part is zero, interpolated
    /// linearly between the two states.
    pub parameter: f64,
    /// The imaginary part there, interpolated the same way, rad/s.
    pub frequency: f64,
    /// True when the mode becomes unstable (real part from negative to
    /// positive along the sweep).
    pub destabilizing: bool,
}

/// The stability boundary along a tracked sweep: every sign change of a
/// track's real part between neighbouring states (`order` from
/// [`track_modes`], `parameters` the sweep's value at each state), by
/// state then track. A real part of exactly zero counts as positive.
/// A VOLAR addition.
///
/// # Panics
/// When `states`, `order` and `parameters` differ in length.
#[must_use]
pub fn crossings(states: &[Vec<Mode>], order: &[Vec<usize>], parameters: &[f64]) -> Vec<Crossing> {
    assert_eq!(states.len(), order.len(), "one order per state");
    assert_eq!(states.len(), parameters.len(), "one parameter per state");
    let mut out = Vec::new();
    for s in 1..states.len() {
        for (track, (&j0, &j1)) in order[s - 1].iter().zip(&order[s]).enumerate() {
            let (a, b) = (states[s - 1][j0].value, states[s][j1].value);
            if (a.re < 0.0) == (b.re < 0.0) {
                continue;
            }
            let t = a.re / (a.re - b.re);
            out.push(Crossing {
                track,
                state: s - 1,
                parameter: parameters[s - 1] + t * (parameters[s] - parameters[s - 1]),
                frequency: a.im + t * (b.im - a.im),
                destabilizing: a.re < 0.0,
            });
        }
    }
    out
}

/// [`refine_crossing`]'s answer: where the tracked mode's real part is
/// zero, and how many times it called the closure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RefinedCrossing {
    /// The parameter.
    pub parameter: f64,
    /// The mode's imaginary part there, rad/s.
    pub frequency: f64,
    /// The closure's calls.
    pub solves: usize,
}

/// Why [`refine_crossing`] stopped: the tracked mode's real part has the
/// same sign at `lo` and `hi`, or jumps over zero between them (T3124; the
/// real parts are then those beside the jump).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoCrossing {
    /// The real part at `lo`.
    pub at_lo: f64,
    /// The real part at `hi`.
    pub at_hi: f64,
}

impl std::fmt::Display for NoCrossing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the mode does not cross: real part {:e} at one end and {:e} at the other",
            self.at_lo, self.at_hi
        )
    }
}

impl std::error::Error for NoCrossing {}

/// Refines a [`Crossing`] between the parameters `lo` and `hi` (the two
/// states it lies between): `modes_at` gives the modes at a parameter,
/// the tracked mode is the eigenvalue nearest to the last one found
/// (starting from the crossing's), and the Illinois variant of the false
/// position method narrows the bracket until it is shorter than `tol` or
/// the real part is exactly zero. A VOLAR addition.
///
/// # Errors
/// [`NoCrossing`] when the tracked mode's real part has the same sign at
/// `lo` and `hi`, or jumps from one sign to the other, since a pair splits
/// into two real roots between them.
pub fn refine_crossing(
    mut modes_at: impl FnMut(f64) -> Vec<Mode>,
    crossing: &Crossing,
    lo: f64,
    hi: f64,
    tol: f64,
) -> Result<RefinedCrossing, NoCrossing> {
    let mut solves = 0;
    let mut last = Eigenvalue {
        re: 0.0,
        im: crossing.frequency,
    };
    let mut at = |p: f64, last: &mut Eigenvalue, solves: &mut usize| {
        *solves += 1;
        let e = modes_at(p)
            .iter()
            .map(|m| m.value)
            .min_by(|a, b| {
                let d = |e: &Eigenvalue| (e.re - last.re).phypot(e.im - last.im);
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(Eigenvalue {
                re: f64::NAN,
                im: f64::NAN,
            });
        *last = e;
        e
    };
    let (mut a, mut b) = (lo, hi);
    let mut fa = at(a, &mut last.clone(), &mut solves);
    let mut fb = at(b, &mut last.clone(), &mut solves);
    if !((fa.re < 0.0) != (fb.re < 0.0)) {
        return Err(NoCrossing {
            at_lo: fa.re,
            at_hi: fb.re,
        });
    }
    let ends = fa.re.abs() + fb.re.abs();
    let (mut wa, mut wb) = (1.0, 1.0);
    let mut side = 0;
    let mut best = if fa.re.abs() < fb.re.abs() {
        (a, fa)
    } else {
        (b, fb)
    };
    while (b - a).abs() > tol && best.1.re != 0.0 {
        let p = (a * wb * fb.re - b * wa * fa.re) / (wb * fb.re - wa * fa.re);
        last = Eigenvalue {
            re: 0.0,
            im: best.1.im,
        };
        let fp = at(p, &mut last, &mut solves);
        if fp.re.abs() < best.1.re.abs() {
            best = (p, fp);
        }
        if (fp.re < 0.0) == (fa.re < 0.0) {
            a = p;
            fa = fp;
            wa = 1.0;
            // Illinois: halve the weight of an end kept twice in a row.
            if side == -1 {
                wb *= 0.5;
            }
            side = -1;
        } else {
            b = p;
            fb = fp;
            wb = 1.0;
            if side == 1 {
                wa *= 0.5;
            }
            side = 1;
        }
        if solves > 200 {
            break;
        }
    }
    // Another mode was followed on each side of the last bracket (a pair
    // that splits into two real roots there): no mode is at zero. Next to a
    // double root the real part goes as the root of the distance, 1e-5 for
    // a bracket of 1e-10, so a jump is far above that.
    if best.1.re.abs() > 1e-3 * ends {
        return Err(NoCrossing {
            at_lo: fa.re,
            at_hi: fb.re,
        });
    }
    Ok(RefinedCrossing {
        parameter: best.0,
        frequency: best.1.im,
        solves,
    })
}

/// Where a derivative sweep first turns a mode across neutral stability
/// ([`stability_margin`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StabilityMargin {
    /// The scale of the derivative (its value over the input's) there.
    pub scale: f64,
    /// The derivative's value there.
    pub value: f64,
    /// The crossing mode's imaginary part there, rad/s.
    pub frequency: f64,
    /// True when the mode turns unstable as the scale grows.
    pub destabilizing: bool,
    /// The mode's name there ([`crate::names::mode_infos`], T3832). `None` where the
    /// system next to the crossing has none.
    pub mode: Option<ModeName>,
}

/// Why [`stability_margin`] stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum MarginError {
    /// A state of the sweep failed (index into `scales`).
    State(SensitivitySweepError),
    /// The number of modes changed along the sweep.
    Tracking(ModeCountChanged),
}

impl std::fmt::Display for MarginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::State(e) => e.fmt(f),
            Self::Tracking(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for MarginError {}

/// How far one force or moment derivative can be scaled before a mode
/// crosses neutral stability: the inputs with the derivative times each
/// of `scales` (in sweep order), their modes tracked ([`track_modes`]),
/// the first crossing ([`crossings`]: lowest state, then track) refined
/// to `1e-10` in the scale ([`refine_crossing`]). `None` when no mode
/// crosses over the range. The refinement leaves out AVL's tolerance
/// ([`ETOL`]), which would drop a slow mode beside its crossing (T3124),
/// unless a mode is smaller than it at the ends of the bracket already. A
/// slow mode that drops under it at some of the states and is back after
/// them is looked for without it in between (T3152). A VOLAR addition.
///
/// # Errors
/// [`MarginError`]: a state SYSMAT or the eigensolver refuses, or a mode
/// count that changes and isn't back before the end, or with a mode exactly
/// at zero or round-off of it on the way.
pub fn stability_margin(
    inp: &crate::sysmat::SysInputs,
    derivative: Derivative,
    scales: &[f64],
) -> Result<Option<StabilityMargin>, MarginError> {
    margin(inp, derivative, scales, false).map(|(m, _)| m)
}

/// [`stability_margin`] that follows the sweep only up to the first state
/// whose number of modes changes (a mode dropped under AVL's size filter
/// or a new one) with nothing leading across: the margin found before it, and that state's scale
/// (`None` when every state has the first state's count, the answer then
/// being [`stability_margin`]'s).
///
/// # Errors
/// A state SYSMAT or the eigensolver refuses ([`MarginError::State`]).
pub fn stability_margin_until_drop(
    inp: &crate::sysmat::SysInputs,
    derivative: Derivative,
    scales: &[f64],
) -> Result<(Option<StabilityMargin>, Option<f64>), MarginError> {
    margin(inp, derivative, scales, true).map(|(m, stop)| (m, stop.map(|i| scales[i])))
}

fn margin(
    inp: &crate::sysmat::SysInputs,
    derivative: Derivative,
    scales: &[f64],
    cut_at_drop: bool,
) -> Result<(Option<StabilityMargin>, Option<usize>), MarginError> {
    let scaled = |s: f64| {
        let mut p = inp.clone();
        let t = if derivative.moment {
            &mut p.cmtot_u
        } else {
            &mut p.cftot_u
        };
        t[derivative.component][derivative.axis] *= s;
        p
    };
    let base = if derivative.moment {
        inp.cmtot_u[derivative.component][derivative.axis]
    } else {
        inp.cftot_u[derivative.component][derivative.axis]
    };
    margin_by(scaled, base, scales, cut_at_drop)
}

/// Like [`stability_margin_until_drop`] for the mass or a principal
/// inertia ([`MassParameter`]) times each of `scales`: the first crossing
/// before the mode count changes, refined to `1e-10` in the scale, and the
/// scale where the count changed. `value` in the answer is the scaled
/// mass property. A VOLAR addition.
///
/// # Errors
/// A state SYSMAT or the eigensolver refuses ([`MarginError::State`]),
/// such as a scale of zero.
pub fn mass_margin(
    inp: &crate::sysmat::SysInputs,
    parameter: MassParameter,
    scales: &[f64],
) -> Result<(Option<StabilityMargin>, Option<f64>), MarginError> {
    mass_margin_by(inp, parameter, scales, true).map(|(m, stop)| (m, stop.map(|i| scales[i])))
}

/// [`mass_margin`], or with `cut_at_drop` false an error where the number of
/// modes changes ([`MarginError::Tracking`]).
pub(crate) fn mass_margin_by(
    inp: &crate::sysmat::SysInputs,
    parameter: MassParameter,
    scales: &[f64],
    cut_at_drop: bool,
) -> Result<(Option<StabilityMargin>, Option<usize>), MarginError> {
    let k = parameter.index();
    let scaled = |s: f64| {
        let mut p = inp.clone();
        p.parval[k] *= s;
        p
    };
    margin_by(scaled, inp.parval[k], scales, cut_at_drop)
}

/// How far the CG can move before the stability changes: the CG moved aft
/// by each of `offsets` in turn (along x, the length unit of the `.avl`
/// file; [`crate::sysmat::SysInputs::with_cg_moved`]), trimmed back by a
/// couple ([`crate::sysmat::SysInputs::with_moments_held`]), until the
/// number of unstable modes changes, that offset refined to `1e-6` of
/// `CREF` (a real root so close to zero is in the round-off of the
/// position and heading, whose four roots are zero); `None` when it never does. `scale` in the answer is the offset,
/// `value` the CG's x there, `frequency` that of the mode on the imaginary
/// axis (0 for a real root, the static limit, next to the neutral point),
/// `destabilizing` whether there are more unstable modes past it and `mode`
/// that mode's name. A VOLAR addition (T1242).
///
/// It counts modes instead of following them as [`mass_margin`] does: near
/// the neutral point the phugoid splits into two real roots.
///
/// # Errors
/// A state SYSMAT or the eigensolver refuses ([`MarginError::State`], the
/// index of its offset, or of the one after it while refining).
pub fn cg_margin(
    inp: &crate::sysmat::SysInputs,
    offsets: &[f64],
) -> Result<Option<StabilityMargin>, MarginError> {
    use crate::sysmat::ip;
    let modes = |index: usize, x: f64, all: bool| -> Result<Vec<Eigenvalue>, MarginError> {
        let p = inp
            .with_cg_moved([x, 0.0, 0.0])
            .with_moments_held(inp.cmtot);
        let a = crate::sysmat::sysmat(&p)
            .map_err(|missing| SensitivitySweepError::Refused { index, missing })
            .map_err(MarginError::State)?
            .a;
        let vee = if all { 0.0 } else { p.parval[ip::VEE] };
        let mut values = eigenvalues(&a, vee, p.bref, p.unitl)
            .map_err(|error| MarginError::State(SensitivitySweepError::Eigen { index, error }))?;
        values.retain(|e| e.re != 0.0 || e.im != 0.0);
        Ok(values)
    };
    if let [only] = offsets {
        modes(0, *only, false)?;
    }
    for (index, w) in offsets.windows(2).enumerate() {
        let state = |x: f64| if x == w[0] { index } else { index + 1 };
        // Without AVL's tolerance where it drops no mode at either end, as
        // in `margin_by`: a slow mode counts up to its crossing (T3125).
        let mut all = true;
        for x in [w[0], w[1]] {
            let kept = modes(state(x), x, false)?.len();
            all &= modes(state(x), x, true)?.len() == kept;
        }
        let at = |x: f64| modes(state(x), x, all);
        if let Some((scale, frequency, destabilizing)) =
            count_change(at, w[0], w[1], 1e-6 * inp.cref)?
        {
            return Ok(Some(StabilityMargin {
                scale,
                value: inp.parval[ip::XCG] + scale,
                frequency,
                destabilizing,
                // T3833: a ten thousandth of `CREF` past it, where the mode is
                // far larger than what the round-off of the position's zeros is.
                mode: {
                    let past = scale + (1e-4 * inp.cref).copysign(w[1] - w[0]);
                    let p = inp.with_cg_moved([past, 0.0, 0.0]);
                    crossing_name(&p.with_moments_held(inp.cmtot), frequency)
                },
            }));
        }
    }
    Ok(None)
}

/// The name ([`crate::names::mode_infos`]) of the mode of the inputs `p` whose
/// eigenvalue is next to `frequency` on the imaginary axis, `p` being so little
/// beside the place where it crosses that no other can be as close. Every mode counts,
/// slow as it may be, but not the round-off of the position's and the heading's
/// zeros. `None` when none is there.
fn crossing_name(p: &crate::sysmat::SysInputs, frequency: f64) -> Option<ModeName> {
    use crate::sysmat::ip;
    let mut modes = moving_modes(&crate::sysmat::sysmat(p).ok()?.a).ok()?;
    let vee = p.parval[ip::VEE];
    let limit = ETOL * vee / (p.bref * p.unitl);
    let size = |e: Eigenvalue| e.re.phypot(e.im);
    modes.retain(|m| size(m.value) >= 1e-6 * limit);
    let off = |k: &usize| {
        let e = modes[*k].value;
        e.re.phypot(e.im - frequency)
    };
    let k = (0..modes.len()).min_by(|a, b| off(a).total_cmp(&off(b)))?;
    Some(crate::names::mode_infos(&modes, vee)[k].name)
}

fn margin_by(
    scaled: impl Fn(f64) -> crate::sysmat::SysInputs,
    base: f64,
    scales: &[f64],
    cut_at_drop: bool,
) -> Result<(Option<StabilityMargin>, Option<usize>), MarginError> {
    use crate::sysmat::ip;
    let solve = |index: usize, s: f64, all: bool| -> Result<Vec<Mode>, SensitivitySweepError> {
        let p = scaled(s);
        let a = crate::sysmat::sysmat(&p)
            .map_err(|missing| SensitivitySweepError::Refused { index, missing })?
            .a;
        let modes = if all {
            moving_modes(&a)
        } else {
            eigenmodes(&a, p.parval[ip::VEE], p.bref, p.unitl)
        };
        modes.map_err(|error| SensitivitySweepError::Eigen { index, error })
    };
    let states = scales
        .iter()
        .enumerate()
        .map(|(i, &s)| solve(i, s, false))
        .collect::<Result<Vec<_>, _>>()
        .map_err(MarginError::State)?;
    let Some(count) = states.first().map(Vec::len) else {
        return Ok((None, None));
    };
    // Without the tolerance, if that adds no mode there: one that is
    // round-off of zero has no sign to follow.
    let same = |i: usize| solve(i, scales[i], true).is_ok_and(|m| m.len() == states[i].len());
    let values = |i: usize| {
        move |s: f64| {
            let m = solve(i, s, true).map_err(MarginError::State)?;
            Ok(m.iter().map(|m| m.value).collect::<Vec<_>>())
        }
    };
    // The runs of states with as many modes as the first, up to a change
    // that nothing leads across (`stop`). T3152: a slow mode drops under
    // AVL's tolerance as it goes through zero; where every mode is there
    // without it, and none that is round-off of zero, the search goes on at
    // the state where the count is back.
    let changed = |i: &usize| states[*i].len() != count;
    let mut runs: Vec<std::ops::Range<usize>> = Vec::new();
    let (mut from, mut stop) = (0, None);
    while from < states.len() {
        let end = (from..states.len()).find(changed);
        runs.push(from..end.unwrap_or(states.len()));
        let Some(end) = end else { break };
        let back = (end..states.len()).find(|i| !changed(i)).filter(|&back| {
            let whole = |i: usize| solve(i, scales[i], true).is_ok_and(|m| m.len() == count);
            (end - 1..=back).all(whole)
        });
        match back {
            Some(back) => from = back,
            None => {
                stop = Some(end);
                break;
            }
        }
    }
    if let (Some(index), false) = (stop, cut_at_drop) {
        return Err(MarginError::Tracking(ModeCountChanged {
            index,
            expected: count,
            found: states[index].len(),
        }));
    }
    // T3832: the name is read a little past the crossing, where the mode is a
    // motion and not one that stands still.
    let beside = 1e-6 * (scales[scales.len() - 1] - scales[0]);
    let at = |scale: f64, frequency: f64, destabilizing: bool| {
        Some(StabilityMargin {
            scale,
            value: base * scale,
            frequency,
            destabilizing,
            mode: crossing_name(&scaled(scale + beside), frequency),
        })
    };
    for (r, run) in runs.iter().enumerate() {
        // From the last state before the count changed to this one.
        if r > 0 {
            let before = runs[r - 1].end - 1;
            let (lo, hi) = (scales[before], scales[run.start]);
            if let Some((s, w, turns)) = count_change(values(before), lo, hi, 1e-10)? {
                return Ok((at(s, w, turns), stop));
            }
        }
        let (states, scales) = (&states[run.clone()], &scales[run.clone()]);
        let order = track_modes(states).map_err(MarginError::Tracking)?;
        for c in crossings(states, &order, scales) {
            let (lo, hi) = (scales[c.state], scales[c.state + 1]);
            let first = run.start + c.state;
            let all = same(first) && same(first + 1);
            let modes = |s: f64| solve(first, s, all).unwrap_or_default();
            match refine_crossing(modes, &c, lo, hi, 1e-10) {
                Ok(r) => return Ok((at(r.parameter, r.frequency, c.destabilizing), stop)),
                // T2816: a pair splits into two real roots (or two meet)
                // inside the bracket, and the root nearest the crossing at
                // each end is not the one that crosses.
                Err(_) => {
                    let values = |s: f64| {
                        let m = solve(first, s, all).map_err(MarginError::State)?;
                        Ok(m.iter().map(|m| m.value).collect::<Vec<_>>())
                    };
                    // `None`: as many at both ends, two tracks swapped and
                    // neither crosses.
                    if let Some((s, w, turns)) = count_change(values, lo, hi, 1e-10)? {
                        return Ok((at(s, w, turns), stop));
                    }
                }
            }
        }
    }
    Ok((None, stop))
}

fn unstable(modes: &[Eigenvalue]) -> usize {
    modes.iter().filter(|e| e.re > 0.0).count()
}

/// Where between `lo` and `hi` the number of unstable modes first differs
/// from `lo`'s, bisected to `tol`: that parameter, the imaginary part of the
/// mode nearest the imaginary axis there, and whether there are more past
/// it. `None` when `hi` has as many as `lo`.
fn count_change(
    modes_at: impl Fn(f64) -> Result<Vec<Eigenvalue>, MarginError>,
    mut lo: f64,
    mut hi: f64,
    tol: f64,
) -> Result<Option<(f64, f64, bool)>, MarginError> {
    let start = unstable(&modes_at(lo)?);
    let mut at_hi = modes_at(hi)?;
    if unstable(&at_hi) == start {
        return Ok(None);
    }
    while (hi - lo).abs() > tol {
        let mid = 0.5 * (lo + hi);
        let m = modes_at(mid)?;
        if unstable(&m) == start {
            lo = mid;
        } else {
            (hi, at_hi) = (mid, m);
        }
    }
    let on_axis = at_hi
        .iter()
        .min_by(|a, b| a.re.abs().total_cmp(&b.re.abs()))
        .map_or(f64::NAN, |e| e.im.abs());
    Ok(Some((hi, on_axis, unstable(&at_hi) > start)))
}
