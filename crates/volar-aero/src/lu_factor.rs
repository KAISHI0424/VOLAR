//! `faer`'s partially pivoted LU factorization on every processor core
//! (T3399). `faer` factors on one core unless it is built with threads of its
//! own, which don't share this program's; so the outer levels of its recursion
//! (`faer::linalg::lu::partial_pivoting::factor`) are done here, their
//! products, triangular solves and row swaps split over `rayon`'s threads,
//! and `faer` factors the blocks at the end of it. The parts do not depend on
//! the number of threads, and each number goes through the same operations in
//! the same order as in `faer`'s own recursion, so the factors are bit for bit
//! `PartialPivLu`'s.

use faer::dyn_stack::{MemBuffer, MemStack};
use faer::linalg::lu::partial_pivoting::{factor, solve};
use faer::linalg::matmul::matmul;
use faer::linalg::triangular_solve::solve_unit_lower_triangular_in_place;
use faer::perm::Perm;
use faer::prelude::*;
use faer::{Accum, Conj, Mat, MatMut, MatRef, Par};
use rayon::prelude::*;

/// At most this many columns are factored by `faer` alone.
const ALONE: usize = 256;
/// The columns and the rows of a part of a product, the last part taking what
/// is left over too: `faer` multiplies a few columns or rows another way, with
/// other last digits.
const PART_COLS: usize = 128;
const PART_ROWS: usize = 256;

/// The LU factors with partial pivoting of a square matrix, in one matrix: L
/// (its unit diagonal left out) below the diagonal, U on and above it.
#[derive(Debug, Clone)]
pub(crate) struct Factors {
    lu: Mat<f64>,
    perm: Perm<usize>,
}

impl Factors {
    /// The factors of the square matrix `a`, which it overwrites.
    pub(crate) fn new(mut a: Mat<f64>) -> Self {
        let n = a.nrows();
        let mut forward = vec![0; n];
        factor_columns(a.as_mut(), &mut forward);
        let mut inverse = vec![0; n];
        for (i, &p) in forward.iter().enumerate() {
            inverse[p] = i;
        }
        Self {
            lu: a,
            perm: Perm::new_checked(forward.into(), inverse.into(), n),
        }
    }

    /// U's diagonal entry `j`.
    pub(crate) fn pivot(&self, j: usize) -> f64 {
        self.lu[(j, j)]
    }

    /// Solves `A X = B` in place.
    pub(crate) fn solve_in_place(&self, b: MatMut<'_, f64>) {
        let (n, k) = (self.lu.nrows(), b.ncols());
        let size = solve::solve_in_place_scratch::<usize, f64>(n, k, Par::Seq);
        solve::solve_in_place_with_conj(
            self.lu.as_ref(),
            self.lu.as_ref(),
            self.perm.as_ref(),
            Conj::No,
            b,
            Par::Seq,
            MemStack::new(&mut MemBuffer::new(size)),
        );
    }

    /// Solves `A^T X = B` in place.
    pub(crate) fn solve_transpose_in_place(&self, b: MatMut<'_, f64>) {
        let (n, k) = (self.lu.nrows(), b.ncols());
        let size = solve::solve_transpose_in_place_scratch::<usize, f64>(n, k, Par::Seq);
        solve::solve_transpose_in_place_with_conj(
            self.lu.as_ref(),
            self.lu.as_ref(),
            self.perm.as_ref(),
            Conj::No,
            b,
            Par::Seq,
            MemStack::new(&mut MemBuffer::new(size)),
        );
    }
}

/// `a`'s columns, `width` at a time (see [`PART_COLS`]).
fn columns(mut a: MatMut<'_, f64>, width: usize) -> Vec<MatMut<'_, f64>> {
    let mut parts = Vec::with_capacity(a.ncols() / width + 1);
    while a.ncols() >= 2 * width {
        let (part, rest) = a.split_at_col_mut(width);
        parts.push(part);
        a = rest;
    }
    parts.push(a);
    parts
}

/// `a`'s rows, `height` at a time (see [`PART_COLS`]).
fn rows(mut a: MatMut<'_, f64>, height: usize) -> Vec<MatMut<'_, f64>> {
    let mut parts = Vec::with_capacity(a.nrows() / height + 1);
    while a.nrows() >= 2 * height {
        let (part, rest) = a.split_at_row_mut(height);
        parts.push(part);
        a = rest;
    }
    parts.push(a);
    parts
}

/// Row `perm[i]` of `a` moves to row `i`.
fn permute(a: MatMut<'_, f64>, perm: &[usize]) {
    columns(a, PART_COLS).into_par_iter().for_each(|part| {
        let mut moved = vec![0.0; perm.len()];
        for mut col in part.col_iter_mut() {
            for (m, &p) in moved.iter_mut().zip(perm) {
                *m = col[p];
            }
            for (i, &m) in moved.iter().enumerate() {
                col[i] = m;
            }
        }
    });
}

/// `faer`'s `lu_in_place_recursion` of the whole of `a`, which has at least as
/// many rows as columns: `perm` gets the row that ends up in each place.
fn factor_columns(mut a: MatMut<'_, f64>, perm: &mut [usize]) {
    let (m, n) = (a.nrows(), a.ncols());
    if n <= ALONE {
        let size = factor::lu_in_place_scratch::<usize, f64>(m, n, Par::Seq, Default::default());
        let _ = factor::lu_in_place(
            a,
            perm,
            &mut vec![0; m],
            Par::Seq,
            MemStack::new(&mut MemBuffer::new(size)),
            Default::default(),
        );
        return;
    }
    // Where `faer` cuts the columns: its products must be the same ones.
    let half = n / 2;
    let cut = half.next_multiple_of(half.next_power_of_two().min(16));
    factor_columns(a.rb_mut().subcols_mut(0, cut), perm);
    permute(a.rb_mut().subcols_mut(cut, n - cut), perm);
    {
        let (top_left, top, left, rest) = a.rb_mut().split_at_mut(cut, cut);
        let (top_left, left) = (top_left.rb(), left.rb());
        columns(top, PART_COLS)
            .into_par_iter()
            .zip(columns(rest, PART_COLS))
            .for_each(|(mut top, rest)| {
                solve_unit_lower_triangular_in_place(top_left, top.rb_mut(), Par::Seq);
                subtract_product(rest, left, top.rb());
            });
    }
    let mut below = vec![0; m - cut];
    let (mut left, mut right) = a.subrows_mut(cut, m - cut).split_at_col_mut(cut);
    factor_columns(right.rb_mut(), &mut below);
    permute(left.rb_mut(), &below);
    let before = perm[cut..].to_vec();
    for (p, &b) in perm[cut..].iter_mut().zip(&below) {
        *p = before[b];
    }
}

/// `c -= a b`, a part of the rows at a time.
fn subtract_product(c: MatMut<'_, f64>, a: MatRef<'_, f64>, b: MatRef<'_, f64>) {
    (rows(c, PART_ROWS).into_par_iter().enumerate()).for_each(|(k, c)| {
        let a = a.subrows(k * PART_ROWS, c.nrows());
        matmul(c, Accum::Add, a, b, -1.0, Par::Seq);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use faer::linalg::solvers::{PartialPivLu, Solve};

    /// Entries that fall off from the diagonal as an AIC matrix's do, small
    /// enough there that rows are swapped, and some rows far larger.
    fn matrix(n: usize, seed: u64) -> Mat<f64> {
        let mut s = seed;
        let mut next = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        Mat::from_fn(n, n, |i, j| {
            let scale = if i % 97 == 5 { 1e6 } else { 1.0 };
            let near = if i == j { 0.1 } else { 0.0 };
            scale * (next() / (1.0 + (i as f64 - j as f64).abs()) + near)
        })
    }

    fn assert_faers(a: &Mat<f64>, what: &str) {
        let n = a.nrows();
        let want: PartialPivLu<f64> = a.partial_piv_lu();
        for threads in [1, 3, 8] {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
            let got = pool.build().unwrap().install(|| Factors::new(a.clone()));
            assert_eq!(got.perm.arrays(), want.P().arrays(), "{what}: the rows");
            for j in 0..n {
                for i in 0..n {
                    let w = if i > j {
                        want.L()[(i, j)]
                    } else {
                        want.U()[(i, j)]
                    };
                    let g = got.lu[(i, j)];
                    assert_eq!(g.to_bits(), w.to_bits(), "{what} ({i}, {j}): {g} {w}");
                }
            }
            for k in [1, 5] {
                let b = Mat::from_fn(n, k, |i, j| ((i * 7 + j * 3) % 11) as f64 - 4.0);
                let (mut x, mut y) = (b.clone(), b.clone());
                got.solve_in_place(x.as_mut());
                want.solve_in_place(y.as_mut());
                assert!(x == y, "{what}: {k} right-hand sides");
                let (mut x, mut y) = (b.clone(), b);
                got.solve_transpose_in_place(x.as_mut());
                want.solve_transpose_in_place(y.as_mut());
                assert!(x == y, "{what}: {k} right-hand sides, transposed");
            }
        }
    }

    /// Sizes around every cut: the block `faer` factors alone, twice it, and
    /// parts of one row or column.
    #[test]
    fn the_factors_are_faers_bit_for_bit() {
        for n in [
            0, 1, 2, 17, 255, 256, 257, 258, 300, 383, 384, 385, 511, 512, 513, 640, 777, 1025,
        ] {
            assert_faers(&matrix(n, 1 + n as u64), &format!("{n}"));
        }
    }

    /// Ties between pivots, whole rows of zeros left of the diagonal, and
    /// numbers near the ends of the range.
    #[test]
    fn the_factors_of_awkward_matrices_are_faers_too() {
        let n = 600;
        let ties = Mat::from_fn(n, n, |i, j| {
            f64::from(u8::from((i * j) % 7 == 3)) + if i == j { 2.0 } else { 0.0 }
        });
        assert_faers(&ties, "ties");
        let backwards = Mat::from_fn(n, n, |i, j| {
            if i + j >= n - 1 {
                1.0 + (i % 5) as f64
            } else {
                0.0
            }
        });
        assert_faers(&backwards, "backwards");
        let mut wide = matrix(n, 99);
        for j in 0..n {
            for i in 0..n {
                wide[(i, j)] *= if j % 2 == 0 { 1e-150 } else { 1e140 };
            }
        }
        assert_faers(&wide, "wide");
    }

    /// Factoring inside a parallel loop, as a sweep's setups are.
    #[test]
    fn inside_a_parallel_loop() {
        let a = matrix(700, 3);
        let want = Factors::new(a.clone());
        (0..12).into_par_iter().for_each(|_| {
            let got = Factors::new(a.clone());
            assert!(got.lu == want.lu && got.perm.arrays() == want.perm.arrays());
        });
    }
}
