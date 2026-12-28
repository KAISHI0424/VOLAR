//! Dense LU factor and solve on `faer`, replacing AVL's `LUDCMP` and `BAKSUB`
//! (`matrix.f`).
//!
//! AVL factors the influence matrix once with `LUDCMP` (Crout LU with partial
//! pivoting and implicit row scaling, from Numerical Recipes) and then solves
//! one right-hand side at a time with `BAKSUB`. VOLAR uses `faer`'s partially
//! pivoted LU instead, which is much faster on large lattices, on every core
//! (`lu_factor.rs`, T3399: the same bits as on one). The pivot order
//! can differ from AVL's, so solutions agree to rounding (about 1e-12 relative
//! on well-conditioned systems), not bit for bit.
//!
//! Unlike AVL, which divides by zero on a singular matrix and carries on with
//! infinities, [`Lu::new`] reports an exactly zero pivot as [`LuError::Singular`].

use std::fmt;

use faer::linalg::solvers::Solve;
use faer::{Mat, MatMut, MatRef};
use rayon::prelude::*;

use crate::lu_factor::Factors;

/// Why a matrix could not be factored or a system not solved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LuError {
    /// The matrix is not square.
    NotSquare { rows: usize, cols: usize },
    /// A matrix entry (0-based `row`, `col`) is NaN or infinite.
    NonFinite { row: usize, col: usize },
    /// Factoring met an exactly zero pivot in (0-based) `column`.
    Singular { column: usize },
    /// A right-hand side does not have one value per matrix row.
    RhsLength { expected: usize, got: usize },
}

impl fmt::Display for LuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            LuError::NotSquare { rows, cols } => {
                write!(
                    f,
                    "matrix is {rows} x {cols}; an LU solve needs a square matrix"
                )
            }
            LuError::NonFinite { row, col } => write!(
                f,
                "matrix entry ({}, {}) is not a finite number",
                row + 1,
                col + 1
            ),
            LuError::Singular { column } => {
                write!(f, "matrix is singular: zero pivot in column {}", column + 1)
            }
            LuError::RhsLength { expected, got } => write!(
                f,
                "right-hand side has {got} values; the matrix has {expected} rows"
            ),
        }
    }
}

impl std::error::Error for LuError {}

/// The LU factors of a square matrix, ready to solve any number of
/// right-hand sides (AVL's `LUDCMP` result).
#[derive(Debug, Clone)]
pub struct Lu {
    lu: Factors,
    n: usize,
    /// Estimate of the 1-norm condition number (see [`Lu::condition_estimate`]).
    cond: f64,
    /// The triangular-pair solves the estimate took.
    cond_solves: usize,
}

/// The condition number above which [`Lu::warning`] warns.
pub const CONDITION_WARNING: f64 = 1e12;

/// VOLAR's warning that a factored matrix is nearly singular (AVL solves such
/// systems silently).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConditionWarning {
    /// The estimated 1-norm condition number.
    pub condition: f64,
}

impl fmt::Display for ConditionWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the influence matrix is nearly singular (condition number about {:.1e}); \
             the solution may be inaccurate",
            self.condition
        )
    }
}

impl Lu {
    /// The bytes the factors hold: L and U in one matrix.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.n * self.n * std::mem::size_of::<f64>()
    }

    /// Factor the square matrix `a` (and estimate its condition number, see
    /// [`Lu::condition_estimate`]).
    // Replaces AVL 3.52 matrix-lapackdp.f: LUDCMP (and the original matrix.f one)
    pub fn new(a: MatRef<'_, f64>) -> Result<Self, LuError> {
        let (mut out, norm1) = Self::factors(a)?;
        let (inv, solves) = out.inverse_norm1_estimate();
        out.cond = norm1 * inv;
        out.cond_solves = solves;
        Ok(out)
    }

    /// `x` with `A x = b` for the matrix stored row by row in `rows`, bit
    /// for bit [`Lu::solve`]'s, without the condition estimate, which takes
    /// longer than one solution (T3041).
    ///
    /// # Panics
    /// If `rows.len()` is not `b.len()` squared.
    pub fn solve_once(rows: &[f64], b: &[f64]) -> Result<Vec<f64>, LuError> {
        let n = b.len();
        assert_eq!(rows.len(), n * n, "solve_once needs n * n values");
        let (lu, _) = Self::factors(MatRef::from_row_major_slice(rows, n, n))?;
        lu.solve(b)
    }

    /// The factors, with no condition estimate yet, and the 1-norm of `a`.
    fn factors(a: MatRef<'_, f64>) -> Result<(Self, f64), LuError> {
        let (rows, cols) = (a.nrows(), a.ncols());
        if rows != cols {
            return Err(LuError::NotSquare { rows, cols });
        }
        let (copy, sums) = copied(a)?;
        let lu = Factors::new(copy);
        if let Some(column) = (0..rows).find(|&j| lu.pivot(j) == 0.0) {
            return Err(LuError::Singular { column });
        }
        let lu = Self {
            lu,
            n: rows,
            cond: 0.0,
            cond_solves: 0,
        };
        Ok((lu, sums.into_iter().fold(0.0, f64::max)))
    }

    /// Factor the `n` x `n` matrix stored row by row in `rows`
    /// (`rows[i * n + j]` is entry (i, j)).
    ///
    /// # Panics
    /// If `rows.len()` is not `n * n`.
    pub fn from_rows(n: usize, rows: &[f64]) -> Result<Self, LuError> {
        assert_eq!(rows.len(), n * n, "from_rows needs n * n values");
        Self::new(MatRef::from_row_major_slice(rows, n, n))
    }

    /// Number of rows (and columns) of the factored matrix.
    pub fn dim(&self) -> usize {
        self.n
    }

    /// Solve `A x = b`, overwriting `b` with `x`.
    // Replaces AVL 3.52 matrix-lapackdp.f: BAKSUB (and the original matrix.f one)
    pub fn solve_in_place(&self, b: &mut [f64]) -> Result<(), LuError> {
        self.check_len(b.len())?;
        let rhs = faer::MatMut::from_column_major_slice_mut(b, self.n, 1);
        self.lu.solve_in_place(rhs);
        Ok(())
    }

    /// Solve `A X = B` for all columns of `b` at once (blocked; each
    /// column agrees with [`Lu::solve`] to rounding, not bit for bit).
    pub(crate) fn solve_block_in_place(&self, b: MatMut<'_, f64>) -> Result<(), LuError> {
        self.check_len(b.nrows())?;
        self.lu.solve_in_place(b);
        Ok(())
    }

    /// Solve `A x = b` and return `x`.
    pub fn solve(&self, b: &[f64]) -> Result<Vec<f64>, LuError> {
        let mut x = b.to_vec();
        self.solve_in_place(&mut x)?;
        Ok(x)
    }

    /// Solve `A X = B` for every column of `b`, overwriting `b` with `X`.
    ///
    /// Columns are solved one at a time, as AVL's `BAKSUB` does, so each
    /// column's result is bit-identical to [`Lu::solve`] on that column
    /// whatever the number of columns.
    pub fn solve_many_in_place(&self, mut b: MatMut<'_, f64>) -> Result<(), LuError> {
        self.check_len(b.nrows())?;
        let mut col = vec![0.0; self.n];
        for j in 0..b.ncols() {
            for (i, v) in col.iter_mut().enumerate() {
                *v = b[(i, j)];
            }
            self.solve_in_place(&mut col)?;
            for (i, v) in col.iter().enumerate() {
                b[(i, j)] = *v;
            }
        }
        Ok(())
    }

    /// An estimate of the 1-norm condition number `|A|_1 |A^-1|_1` (Hager's
    /// method as in LAPACK's `DLACON`: a few solves with A and its transpose).
    /// It is a lower bound, nearly always within a factor of 3. 0 for an
    /// empty matrix.
    pub fn condition_estimate(&self) -> f64 {
        self.cond
    }

    /// How many solves with the factors (each one forward and one back
    /// substitution, O(n^2), with A or its transpose) the condition
    /// estimate took: at most 11, next to the factorization's O(n^3).
    pub fn condition_solves(&self) -> usize {
        self.cond_solves
    }

    /// Hager's estimate of `|A^-1|_1` computed again from the factors, and
    /// the solves it took (for benchmarks; [`Lu::condition_estimate`] keeps
    /// the value from the factorization).
    pub fn inverse_norm1(&self) -> (f64, usize) {
        self.inverse_norm1_estimate()
    }

    /// A warning when [`Lu::condition_estimate`] exceeds
    /// [`CONDITION_WARNING`] (1e12): solutions then lose most of their digits.
    pub fn warning(&self) -> Option<ConditionWarning> {
        (self.cond > CONDITION_WARNING).then_some(ConditionWarning {
            condition: self.cond,
        })
    }

    /// Hager's estimate of `|A^-1|_1`, and the solves it took.
    fn inverse_norm1_estimate(&self) -> (f64, usize) {
        let n = self.n;
        if n == 0 {
            return (0.0, 0);
        }
        let mut solves = 0;
        let mut x = vec![1.0 / n as f64; n];
        let mut est = 0.0;
        for _ in 0..5 {
            let mut y = x.clone();
            self.lu
                .solve_in_place(faer::MatMut::from_column_major_slice_mut(&mut y, n, 1));
            solves += 1;
            est = y.iter().map(|v| v.abs()).sum::<f64>();
            let mut z: Vec<f64> = y
                .iter()
                .map(|&v| if v >= 0.0 { 1.0 } else { -1.0 })
                .collect();
            self.lu
                .solve_transpose_in_place(faer::MatMut::from_column_major_slice_mut(&mut z, n, 1));
            solves += 1;
            let (j, zmax) = z.iter().enumerate().fold((0, -1.0), |(bj, bm), (j, v)| {
                if v.abs() > bm { (j, v.abs()) } else { (bj, bm) }
            });
            let ztx: f64 = z.iter().zip(&x).map(|(a, b)| a * b).sum();
            if zmax <= ztx {
                break;
            }
            x = vec![0.0; n];
            x[j] = 1.0;
        }
        // LAPACK's alternative estimate guards against unlucky cases.
        let mut alt: Vec<f64> = (0..n)
            .map(|i| {
                let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
                sign * (1.0 + i as f64 / (n as f64 - 1.0).max(1.0))
            })
            .collect();
        self.lu
            .solve_in_place(faer::MatMut::from_column_major_slice_mut(&mut alt, n, 1));
        solves += 1;
        let alt_est = 2.0 * alt.iter().map(|v| v.abs()).sum::<f64>() / (3.0 * n as f64);
        (est.max(alt_est), solves)
    }

    fn check_len(&self, got: usize) -> Result<(), LuError> {
        if got == self.n {
            Ok(())
        } else {
            Err(LuError::RhsLength {
                expected: self.n,
                got,
            })
        }
    }
}

/// `a` column by column, as it is factored, and the sum of the magnitudes in
/// each column. The columns are read some at a time, on every core but for a
/// matrix with at most `ALONE` of them, which is read before another thread
/// wakes (T3410): a matrix stored by rows is slow to read along them.
fn copied(a: MatRef<'_, f64>) -> Result<(Mat<f64>, Vec<f64>), LuError> {
    const COLS: usize = 32;
    const ALONE: usize = 160;
    let (n, cols) = a.shape();
    let mut out = Mat::<f64>::zeros(n, cols);
    let mut parts = Vec::with_capacity(cols.div_ceil(COLS));
    let mut rest = out.as_mut();
    while rest.ncols() > 0 {
        let width = rest.ncols().min(COLS);
        let (part, more) = rest.split_at_col_mut(width);
        parts.push(part);
        rest = more;
    }
    let one = |(k, mut part): (usize, MatMut<'_, f64>)| {
        let from = a.subcols(k * COLS, part.ncols());
        for i in 0..n {
            for j in 0..from.ncols() {
                part[(i, j)] = from[(i, j)];
            }
        }
        let mut sums = Vec::with_capacity(part.ncols());
        for j in 0..part.ncols() {
            let mut sum = 0.0;
            for i in 0..n {
                sum += part[(i, j)].abs();
            }
            sums.push(sum);
        }
        sums
    };
    let sums: Vec<Vec<f64>> = if cols <= ALONE {
        parts.into_iter().enumerate().map(one).collect()
    } else {
        parts.into_par_iter().enumerate().map(one).collect()
    };
    let sums = sums.concat();
    // A sum over finite numbers may still overflow, so look at the entries.
    for (col, _) in sums.iter().enumerate().filter(|(_, s)| !s.is_finite()) {
        if let Some(row) = (0..n).find(|&row| !out[(row, col)].is_finite()) {
            return Err(LuError::NonFinite { row, col });
        }
    }
    Ok((out, sums))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn exact_errors() {
        let e = |r: Result<Lu, LuError>| r.unwrap_err();
        let not_square = e(Lu::new(Mat::<f64>::zeros(2, 3).as_ref()));
        assert_eq!(not_square, LuError::NotSquare { rows: 2, cols: 3 });
        assert_eq!(
            not_square.to_string(),
            "matrix is 2 x 3; an LU solve needs a square matrix"
        );
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let err = e(Lu::from_rows(2, &[1.0, 0.0, bad, 1.0]));
            assert_eq!(err, LuError::NonFinite { row: 1, col: 0 });
            assert_eq!(
                err.to_string(),
                "matrix entry (2, 1) is not a finite number"
            );
        }
        let zero = e(Lu::from_rows(3, &[0.0; 9]));
        assert_eq!(zero, LuError::Singular { column: 0 });
        assert_eq!(
            zero.to_string(),
            "matrix is singular: zero pivot in column 1"
        );
        // Rank one: the second pivot cancels to exactly zero.
        let rank1 = e(Lu::from_rows(2, &[1.0, 2.0, 2.0, 4.0]));
        assert_eq!(rank1, LuError::Singular { column: 1 });
        assert_eq!(
            rank1.to_string(),
            "matrix is singular: zero pivot in column 2"
        );
        // A zero last column.
        let last = e(Lu::from_rows(
            3,
            &[1.0, 2.0, 0.0, 3.0, 5.0, 0.0, 7.0, 1.0, 0.0],
        ));
        assert_eq!(last, LuError::Singular { column: 2 });

        let lu = Lu::from_rows(2, &[2.0, 0.0, 0.0, 4.0]).unwrap();
        let len = lu.solve(&[1.0, 2.0, 3.0]).unwrap_err();
        assert_eq!(
            len,
            LuError::RhsLength {
                expected: 2,
                got: 3
            }
        );
        assert_eq!(
            len.to_string(),
            "right-hand side has 3 values; the matrix has 2 rows"
        );
        let mut many = Mat::<f64>::zeros(1, 4);
        assert_eq!(
            lu.solve_many_in_place(many.as_mut()),
            Err(LuError::RhsLength {
                expected: 2,
                got: 1
            })
        );
    }

    #[test]
    fn small_exact_solutions() {
        // Every step is exact in binary, so the answers are exact.
        let lu = Lu::from_rows(1, &[-4.0]).unwrap();
        assert_eq!(lu.dim(), 1);
        assert_eq!(lu.solve(&[2.0]).unwrap(), vec![-0.5]);
        let swap = Lu::from_rows(2, &[0.0, 1.0, 1.0, 0.0]).unwrap();
        assert_eq!(swap.solve(&[3.0, -5.0]).unwrap(), vec![-5.0, 3.0]);
        let diag = Lu::from_rows(3, &[2.0, 0.0, 0.0, 0.0, 0.25, 0.0, 0.0, 0.0, -8.0]).unwrap();
        assert_eq!(
            diag.solve(&[1.0, 1.0, 1.0]).unwrap(),
            vec![0.5, 4.0, -0.125]
        );
        let upper = Lu::from_rows(2, &[2.0, 1.0, 0.0, 4.0]).unwrap();
        assert_eq!(upper.solve(&[5.0, 8.0]).unwrap(), vec![1.5, 2.0]);
        // A zero right-hand side gives an exactly zero solution.
        let x = upper.solve(&[0.0, 0.0]).unwrap();
        assert!(x.iter().all(|&v| v == 0.0), "{x:?}");
    }

    #[test]
    fn empty_system() {
        let lu = Lu::from_rows(0, &[]).unwrap();
        assert_eq!(lu.dim(), 0);
        assert_eq!(lu.solve(&[]).unwrap(), Vec::<f64>::new());
    }

    /// The exact 1-norm condition number, from the inverse built column by column.
    fn true_condition(n: usize, a: &[f64]) -> f64 {
        let lu = Lu::from_rows(n, a).unwrap();
        let norm1 = |cols: &dyn Fn(usize) -> Vec<f64>| {
            (0..n)
                .map(|j| cols(j).iter().map(|v| v.abs()).sum::<f64>())
                .fold(0.0, f64::max)
        };
        let a_norm = norm1(&|j| (0..n).map(|i| a[i * n + j]).collect());
        let inv_norm = norm1(&|j| {
            let mut e = vec![0.0; n];
            e[j] = 1.0;
            lu.solve(&e).unwrap()
        });
        a_norm * inv_norm
    }

    fn hilbert(n: usize) -> Vec<f64> {
        (0..n * n)
            .map(|k| 1.0 / ((k / n + k % n + 1) as f64))
            .collect()
    }

    #[test]
    fn condition_estimate_is_within_a_factor_3() {
        // Hager's estimate is a lower bound; it must be within a factor 3 of
        // the exact value, on Hilbert matrices and 50 random ones.
        let check = |what: &str, n: usize, a: &[f64]| {
            let est = Lu::from_rows(n, a).unwrap().condition_estimate();
            let exact = true_condition(n, a);
            assert!(
                est <= exact * (1.0 + 1e-6) && est >= exact / 3.0,
                "{what}: estimate {est:e}, exact {exact:e}"
            );
        };
        for n in 1..=9 {
            check(&format!("Hilbert {n}"), n, &hilbert(n));
        }
        let mut state = 271_828u64;
        let mut rnd = || {
            state = state * 48271 % 2_147_483_647;
            2.0 * state as f64 / 2_147_483_647.0 - 1.0
        };
        for k in 0..50 {
            let n = 2 + k % 19;
            let mut a: Vec<f64> = (0..n * n).map(|_| rnd()).collect();
            if k % 5 == 0 {
                // Make one column tiny: badly conditioned on purpose.
                for i in 0..n {
                    a[i * n + k % n] *= 1e-8;
                }
            }
            check(&format!("random {k} (n = {n})"), n, &a);
        }
    }

    #[test]
    fn condition_solves_are_counted() {
        // T159: the estimate's solves: 3 to 11 (one or more Hager rounds of
        // two, plus the alternative), the same when computed again, and the
        // estimate itself the factorization's bit for bit.
        let mut state = 314_159u64;
        let mut rnd = || {
            state = state * 48271 % 2_147_483_647;
            2.0 * state as f64 / 2_147_483_647.0 - 1.0
        };
        for n in [1, 2, 5, 30, 120] {
            let a: Vec<f64> = (0..n * n).map(|_| rnd()).collect();
            let lu = Lu::from_rows(n, &a).unwrap();
            let solves = lu.condition_solves();
            assert!(
                (3..=11).contains(&solves) && solves % 2 == 1,
                "{solves} at n = {n}"
            );
            let (inv, again) = lu.inverse_norm1();
            assert_eq!(again, solves);
            let norm1 = (0..n)
                .map(|j| (0..n).map(|i| a[i * n + j].abs()).sum::<f64>())
                .fold(0.0, f64::max);
            assert_eq!((norm1 * inv).to_bits(), lu.condition_estimate().to_bits());
        }
        let empty = Lu::from_rows(0, &[]).unwrap();
        assert_eq!(
            (empty.condition_solves(), empty.inverse_norm1()),
            (0, (0.0, 0))
        );
    }

    #[test]
    fn condition_warning() {
        let id = Lu::from_rows(3, &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]).unwrap();
        assert_eq!(id.condition_estimate(), 1.0);
        assert_eq!(id.warning(), None);
        assert_eq!(Lu::from_rows(0, &[]).unwrap().condition_estimate(), 0.0);
        // Hilbert 12 has a condition number near 1e16: VOLAR warns.
        let h = Lu::from_rows(12, &hilbert(12)).unwrap();
        let w = h.warning().expect("Hilbert 12 should warn");
        assert!(w.condition > 1e15, "{w:?}");
        // Hilbert 6 (about 3e7) does not.
        assert_eq!(Lu::from_rows(6, &hilbert(6)).unwrap().warning(), None);
        assert_eq!(
            ConditionWarning {
                condition: 1.2345e13
            }
            .to_string(),
            "the influence matrix is nearly singular (condition number about 1.2e13); \
             the solution may be inaccurate"
        );
    }

    /// Decambering's sizes, where the factors are made in blocks, and the
    /// matrices neither function solves.
    #[test]
    fn once_and_positive_at_a_wings_size() {
        let n = 137;
        let of = |i: usize, j: usize| {
            let near = 1.0 / (1.0 + (i as f64 - j as f64).powi(2));
            near + ((i * 31 + j * 17) % 7) as f64 * 0.01 + if i == j { 2.0 } else { 0.0 }
        };
        let rows: Vec<f64> = (0..n * n).map(|k| of(k / n, k % n)).collect();
        let b: Vec<f64> = (0..n).map(|i| (i % 11) as f64 - 4.0).collect();
        let want = Lu::from_rows(n, &rows).unwrap().solve(&b).unwrap();
        assert_eq!(Lu::solve_once(&rows, &b).unwrap(), want);
        let a = Mat::from_fn(n, n, of);
        let p = a.transpose() * &a;
        let want = Lu::new(p.as_ref()).unwrap().solve(&b).unwrap();
        let got = solve_positive(p.as_ref(), &b).unwrap();
        for (x, y) in got.iter().zip(&want) {
            assert!((x - y).abs() <= 1e-12 * max_abs(&want), "{x} {y}");
        }
        // Only the lower triangle counts.
        let lower = Mat::from_fn(n, n, |i, j| if i >= j { p[(i, j)] } else { f64::NAN });
        assert_eq!(solve_positive(lower.as_ref(), &b), Some(got));

        let two = |a: [f64; 4]| Mat::from_fn(2, 2, |i, j| a[2 * i + j]);
        for bad in [
            [1.0, 2.0, 2.0, 1.0],
            [0.0; 4],
            [f64::NAN, 0.0, 0.0, 1.0],
            [-1.0, 0.0, 0.0, 1.0],
        ] {
            assert_eq!(solve_positive(two(bad).as_ref(), &[1.0, 1.0]), None);
        }
        let singular = Lu::solve_once(&[0.0; 4], &[1.0, 1.0]);
        assert_eq!(singular, Err(LuError::Singular { column: 0 }));
        assert_eq!(solve_positive(Mat::zeros(0, 0).as_ref(), &[]), Some(vec![]));
    }

    fn system() -> impl Strategy<Value = (usize, Vec<f64>, Vec<f64>)> {
        (1usize..=24).prop_flat_map(|n| {
            (
                Just(n),
                proptest::collection::vec(-1.0f64..1.0, n * n),
                proptest::collection::vec(-1.0f64..1.0, n),
            )
        })
    }

    /// Make a random matrix diagonally dominant, like an AIC matrix.
    fn dominant(n: usize, mut a: Vec<f64>) -> Vec<f64> {
        for i in 0..n {
            a[i * n + i] += 4.0_f64.copysign(a[i * n + i]);
        }
        a
    }

    fn max_abs(v: &[f64]) -> f64 {
        v.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        #[test]
        fn recovers_known_solution((n, a, x) in system()) {
            let a = dominant(n, a);
            let b: Vec<f64> = (0..n)
                .map(|i| (0..n).map(|j| a[i * n + j] * x[j]).sum())
                .collect();
            let got = Lu::from_rows(n, &a).unwrap().solve(&b).unwrap();
            let err: Vec<f64> = got.iter().zip(&x).map(|(g, e)| g - e).collect();
            prop_assert!(max_abs(&err) <= 1e-13 * max_abs(&x).max(1e-300),
                "error {} for |x| {}", max_abs(&err), max_abs(&x));
        }

        /// AIC-like diagonally dominant matrices are well conditioned: the
        /// estimate stays small and there is no warning.
        #[test]
        fn dominant_matrices_do_not_warn((n, a, _x) in system()) {
            let a: Vec<f64> = a.iter().enumerate()
                .map(|(k, v)| if k / n == k % n { v + (n as f64 + 1.0).copysign(*v) } else { *v })
                .collect();
            let lu = Lu::from_rows(n, &a).unwrap();
            prop_assert!(lu.condition_estimate() >= 1.0 - 1e-12);
            prop_assert!(lu.condition_estimate() < 100.0, "{}", lu.condition_estimate());
            prop_assert_eq!(lu.warning(), None);
        }

        #[test]
        fn power_of_two_scaling_is_exact((n, a, b) in system(), k in -20i32..=20) {
            // Scaling A by 2^k scales every rounding step exactly, so the
            // solution scales by exactly 2^-k.
            let a = dominant(n, a);
            let s = 2.0f64.powi(k);
            let scaled: Vec<f64> = a.iter().map(|v| v * s).collect();
            let x = Lu::from_rows(n, &a).unwrap().solve(&b).unwrap();
            let y = Lu::from_rows(n, &scaled).unwrap().solve(&b).unwrap();
            for (xi, yi) in x.iter().zip(&y) {
                prop_assert_eq!((xi / s).to_bits(), yi.to_bits());
            }
        }

        #[test]
        fn many_matches_one_at_a_time((n, a, b) in system()) {
            let a = dominant(n, a);
            let lu = Lu::from_rows(n, &a).unwrap();
            let mut many = Mat::from_fn(n, 3, |i, j| b[i] * (j as f64 - 1.0));
            lu.solve_many_in_place(many.as_mut()).unwrap();
            for j in 0..3 {
                let rhs: Vec<f64> = b.iter().map(|v| v * (j as f64 - 1.0)).collect();
                let one = lu.solve(&rhs).unwrap();
                for i in 0..n {
                    prop_assert_eq!(many[(i, j)].to_bits(), one[i].to_bits());
                }
            }
        }

        /// T3041: the factors without a condition estimate are the same.
        #[test]
        fn solved_once_is_the_factors_solution((n, a, b) in system()) {
            let whole = Lu::from_rows(n, &a).and_then(|lu| lu.solve(&b));
            prop_assert_eq!(Lu::solve_once(&a, &b), whole);
        }

        /// T3041: `A'A + mu diag(A'A)`, as decambering's steps solve it.
        #[test]
        fn positive_definite_systems_solve((n, a, b) in system(), k in -6i32..=6) {
            let a = Mat::from_fn(n, n, |i, j| a[i * n + j]);
            let mut p = a.transpose() * &a;
            for d in 0..n {
                p[(d, d)] *= 1.0 + 4.0_f64.powi(k);
            }
            let x = solve_positive(p.as_ref(), &b).unwrap();
            let lu = Lu::new(p.as_ref()).unwrap();
            let y = lu.solve(&b).unwrap();
            // Both to rounding, which the matrix's condition magnifies.
            let bound = 1e-14 * lu.condition_estimate() * max_abs(&y);
            for (x, y) in x.iter().zip(&y) {
                prop_assert!((x - y).abs() <= bound, "{} {} {}", x, y, bound);
            }
        }

        #[test]
        fn new_matches_from_rows((n, a, b) in system()) {
            let a = dominant(n, a);
            let m = Mat::from_fn(n, n, |i, j| a[i * n + j]);
            let x = Lu::new(m.as_ref()).unwrap().solve(&b).unwrap();
            let y = Lu::from_rows(n, &a).unwrap().solve(&b).unwrap();
            prop_assert_eq!(x, y);
        }
    }
}

/// Why a [`BorderedLu`] could not be built or updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderError {
    /// A moving index is not below the matrix size `n`.
    Index { index: usize, n: usize },
    /// A moving index is given twice.
    Repeated { index: usize },
    /// The matrix has `got` entries; `n * n` = `expected` were wanted.
    Size { expected: usize, got: usize },
    /// The fixed block of an updated matrix differs from the factored one
    /// at (0-based) `row`, `col` (indices of the whole matrix).
    FixedChanged { row: usize, col: usize },
    /// The fixed block can't be factored.
    Fixed(LuError),
    /// The Schur complement of an updated matrix can't be factored.
    Schur(LuError),
}

impl fmt::Display for BorderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Index { index, n } => {
                write!(f, "moving index {} is past the matrix size {n}", index + 1)
            }
            Self::Repeated { index } => write!(f, "moving index {} is given twice", index + 1),
            Self::Size { expected, got } => {
                write!(f, "matrix has {got} entries; {expected} were wanted")
            }
            Self::FixedChanged { row, col } => write!(
                f,
                "entry ({}, {}) of the fixed block changed; refactor instead",
                row + 1,
                col + 1
            ),
            Self::Fixed(e) => write!(f, "fixed block: {e}"),
            Self::Schur(e) => write!(f, "Schur complement: {e}"),
        }
    }
}

impl std::error::Error for BorderError {}

/// `x` with `A x = b` for a symmetric positive definite `a`, by Cholesky's
/// factors: without the pivots and the condition estimate of [`Lu`], a
/// quarter of its time for 137 unknowns (T3041). `None` when `a` is not
/// positive definite or holds a NaN. Only `a`'s lower triangle is read.
///
/// # Panics
/// If `a` is not square with one row per entry of `b`.
#[must_use]
pub fn solve_positive(a: MatRef<'_, f64>, b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    assert_eq!((a.nrows(), a.ncols()), (n, n), "a square matrix, as `b`");
    let factors = a.llt(faer::Side::Lower).ok()?;
    let mut x = b.to_vec();
    factors.solve_in_place(MatMut::from_column_major_slice_mut(&mut x, n, 1));
    x.iter().all(|x| x.is_finite()).then_some(x)
}

/// The LU factors of the fixed block of a matrix whose `moving` rows and
/// columns change while the rest stays (T1607, improvement plan B8b: a
/// moved surface's vortices): `A_FF` (the rows and columns not in
/// `moving`, in order) factored once. [`BorderedLu::update`] takes a matrix
/// with the same fixed block and gives a [`BorderedSolve`] through the
/// Schur complement `S = A_MM - A_MF A_FF^-1 A_FM`, which costs `m`
/// solves with the fixed factors and an `m` x `m` factorization instead
/// of a full one. The pivots stay inside each block, so solutions agree
/// with a full [`Lu`] to rounding of the blocks' conditioning, not bit for
/// bit.
#[derive(Debug, Clone)]
pub struct BorderedLu {
    n: usize,
    /// The moving indices, in the order given.
    moving: Vec<usize>,
    /// The fixed indices, increasing.
    fixed: Vec<usize>,
    /// The fixed block, row-major over `fixed` x `fixed`.
    a_ff: Vec<f64>,
    lu_ff: Lu,
}

/// A matrix's solver through a [`BorderedLu`] (see
/// [`BorderedLu::update`]).
#[derive(Debug, Clone)]
pub struct BorderedSolve<'a> {
    base: &'a BorderedLu,
    /// `A_MF` (moving x fixed).
    a_mf: Mat<f64>,
    /// `Y = A_FF^-1 A_FM` (fixed x moving).
    y: Mat<f64>,
    lu_s: Lu,
}

impl BorderedLu {
    /// Factors the fixed block of the `n` x `n` matrix `rows` (row-major)
    /// for the moving indices `moving`.
    ///
    /// # Errors
    /// A bad index or size, or a fixed block that can't be factored.
    pub fn new(n: usize, rows: &[f64], moving: &[usize]) -> Result<Self, BorderError> {
        if rows.len() != n * n {
            return Err(BorderError::Size {
                expected: n * n,
                got: rows.len(),
            });
        }
        let mut is_moving = vec![false; n];
        for &index in moving {
            if index >= n {
                return Err(BorderError::Index { index, n });
            }
            if is_moving[index] {
                return Err(BorderError::Repeated { index });
            }
            is_moving[index] = true;
        }
        let fixed: Vec<usize> = (0..n).filter(|&i| !is_moving[i]).collect();
        let nf = fixed.len();
        let mut a_ff = Vec::with_capacity(nf * nf);
        for &i in &fixed {
            a_ff.extend(fixed.iter().map(|&j| rows[i * n + j]));
        }
        let lu_ff =
            Lu::from_rows(nf, &a_ff).map_err(|e| BorderError::Fixed(fixed_error(e, &fixed)))?;
        Ok(Self {
            n,
            moving: moving.to_vec(),
            fixed,
            a_ff,
            lu_ff,
        })
    }

    /// The matrix size.
    #[must_use]
    pub fn dim(&self) -> usize {
        self.n
    }

    /// The moving indices.
    #[must_use]
    pub fn moving(&self) -> &[usize] {
        &self.moving
    }

    /// The solver of the `n` x `n` matrix `rows` (row-major), whose fixed
    /// block must equal the factored one bit for bit.
    ///
    /// # Errors
    /// Another size, a changed fixed entry, or a singular Schur complement.
    pub fn update(&self, rows: &[f64]) -> Result<BorderedSolve<'_>, BorderError> {
        let n = self.n;
        if rows.len() != n * n {
            return Err(BorderError::Size {
                expected: n * n,
                got: rows.len(),
            });
        }
        let nf = self.fixed.len();
        for (a, &i) in self.fixed.iter().enumerate() {
            for (b, &j) in self.fixed.iter().enumerate() {
                if rows[i * n + j].to_bits() != self.a_ff[a * nf + b].to_bits() {
                    return Err(BorderError::FixedChanged { row: i, col: j });
                }
            }
        }
        let m = self.moving.len();
        // Y = A_FF^-1 A_FM, all columns in one blocked solve.
        let mut y = Mat::<f64>::from_fn(nf, m, |a, k| rows[self.fixed[a] * n + self.moving[k]]);
        if nf > 0 && m > 0 {
            self.lu_ff
                .solve_block_in_place(y.as_mut())
                .map_err(BorderError::Fixed)?;
        }
        let a_mf = Mat::<f64>::from_fn(m, nf, |r, a| rows[self.moving[r] * n + self.fixed[a]]);
        // S = A_MM - A_MF Y.
        let a_mm = Mat::<f64>::from_fn(m, m, |r, k| rows[self.moving[r] * n + self.moving[k]]);
        let s = if nf > 0 { &a_mm - &a_mf * &y } else { a_mm };
        let lu_s = Lu::new(s.as_ref()).map_err(BorderError::Schur)?;
        Ok(BorderedSolve {
            base: self,
            a_mf,
            y,
            lu_s,
        })
    }
}

/// `e` with its column in whole-matrix indices.
fn fixed_error(e: LuError, fixed: &[usize]) -> LuError {
    match e {
        LuError::Singular { column } => LuError::Singular {
            column: fixed[column],
        },
        LuError::NonFinite { row, col } => LuError::NonFinite {
            row: fixed[row],
            col: fixed[col],
        },
        other => other,
    }
}

impl BorderedSolve<'_> {
    /// Solves the updated matrix for the right-hand side `b` (one value
    /// per row), in place: `z = A_FF^-1 b_F`, `x_M = S^-1 (b_M - A_MF z)`,
    /// `x_F = z - Y x_M`.
    ///
    /// # Errors
    /// A right-hand side of another length.
    pub fn solve_in_place(&self, b: &mut [f64]) -> Result<(), LuError> {
        let mut cols = vec![b.to_vec()];
        self.solve_many_in_place(&mut cols)?;
        b.copy_from_slice(&cols[0]);
        Ok(())
    }

    /// [`BorderedSolve::solve_in_place`] for every vector of `cols` at
    /// once (blocked solves and products).
    ///
    /// # Errors
    /// A right-hand side of another length.
    pub fn solve_many_in_place(&self, cols: &mut [Vec<f64>]) -> Result<(), LuError> {
        let base = self.base;
        if let Some(c) = cols.iter().find(|c| c.len() != base.n) {
            return Err(LuError::RhsLength {
                expected: base.n,
                got: c.len(),
            });
        }
        let (nf, m, k) = (base.fixed.len(), base.moving.len(), cols.len());
        let mut z = Mat::<f64>::from_fn(nf, k, |a, c| cols[c][base.fixed[a]]);
        if nf > 0 && k > 0 {
            base.lu_ff.solve_block_in_place(z.as_mut())?;
        }
        let bm = Mat::<f64>::from_fn(m, k, |r, c| cols[c][base.moving[r]]);
        let mut xm = if nf > 0 { &bm - &self.a_mf * &z } else { bm };
        if m > 0 && k > 0 {
            self.lu_s.solve_block_in_place(xm.as_mut())?;
        }
        let xf = if m > 0 { &z - &self.y * &xm } else { z };
        for (c, col) in cols.iter_mut().enumerate() {
            for (a, &i) in base.fixed.iter().enumerate() {
                col[i] = xf[(a, c)];
            }
            for (r, &i) in base.moving.iter().enumerate() {
                col[i] = xm[(r, c)];
            }
        }
        Ok(())
    }

    /// [`BorderedSolve::solve_in_place`] into a new vector.
    ///
    /// # Errors
    /// As [`BorderedSolve::solve_in_place`].
    pub fn solve(&self, b: &[f64]) -> Result<Vec<f64>, LuError> {
        let mut x = b.to_vec();
        self.solve_in_place(&mut x)?;
        Ok(x)
    }
}
