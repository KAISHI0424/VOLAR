# How far the solver's numbers move, and why

With Linux's math library (glibc) VOLAR's velocities equal AVL's bit for bit
where both start from the same circulation. With another one (Windows',
macOS', musl) `atan`, `sin`, `cos` and `tan` differ in their last bit (`sqrt`
never does), so the lattice's points move by about 1e-16 of their size, and the
results by more. The tests allow 1e-12 of the largest number there, and 1e-11
for `d81`, `d81t` and `gap` (`crates/volar-aero/tests/velsum_port.rs`).

This page asks whether the sample's equations explain those three: a badly
conditioned influence matrix would magnify such differences in the solve.
**They don't.** Every sample is well conditioned: the largest condition number
is 3e4, which costs four or five digits of sixteen at worst, and the solve's
own differences stay below 1e-13. The two samples that move most, `gap` and
`supra-big`, move as much when the solve is left out and AVL's own circulation
is used. The three with the largest condition numbers are `d81t`, `hers-gp10`
and `gap`, and `d81` is tenth.

What the movement follows is the **steepest velocity**: how much a velocity at
a control point changes, as a share of the largest velocity of the sample, when
the point moves by a share of the span. Close to a vortex the velocity grows as
one over the distance, so it is large where one surface lies just above
another (`gap`), or where strips are very narrow. The rounding error of a
number, 2.2e-16, times this column is more than the movement for each sample
here. A rule for a tolerance would have to rest on this number, not on the
condition number.

- **Condition number:** of the influence matrix in the 1-norm, as estimated by
  `Lu::condition_estimate` (the one that `volar solve` warns of past 1e12).
- **Steepest velocity:** the largest `|w|² |Γ|` over all vortices and control
  points, times the span and over the largest velocity, `w` being the
  velocity from a vortex of unit strength.
- **Whole chain:** the largest difference of a velocity (`VEL` of the
  [solver dump](solver-dump.md)) from AVL's, over the largest velocity, with
  VOLAR's own matrix and solve.
- **`VELSUM` alone:** the same from AVL's circulation. With glibc it is zero
  for the samples without bodies.

The columns off glibc are recorded with musl's math library. macOS moved
`d81` by 1e-12 when it was measured in December 2026, four times what its
steepest velocity explains; that was not looked into.

| Sample | Vortices | Condition number | Steepest velocity | Whole chain, glibc | Whole chain, off glibc | `VELSUM` alone, off glibc |
|---|---|---|---|---|---|---|
| `d81t` | 1618 | 3.0e4 | 1.2e3 | 9e-15 | 2e-14 | 2e-14 |
| `hers-gp10` | 1550 | 1.3e4 | 7.5e3 | 1e-14 | 1e-14 | 6e-15 |
| `gap` | 1080 | 6.4e3 | 2.6e4 | 1e-14 | 1e-12 | 2e-12 |
| `b737` | 1505 | 3.5e3 | 1.2e3 | 5e-14 | 7e-14 | 2e-13 |
| `ttest0cam` | 774 | 3.4e3 | 2.4e2 | 5e-15 | 6e-15 | 5e-15 |
| `ttest` | 774 | 3.4e3 | 2.5e2 | 6e-15 | 6e-15 | 5e-15 |
| `supra-big` | 1398 | 3.0e3 | 2.0e4 | 1e-14 | 6e-13 | 6e-13 |
| `h03` | 500 | 1.3e3 | 5.0e3 | 2e-14 | 2e-14 | 3e-15 |
| `h` | 768 | 1.3e3 | 2.0e3 | 1e-14 | 1e-14 | 7e-15 |
| `d81` | 1038 | 9.1e2 | 1.2e3 | 8e-15 | 2e-14 | 2e-14 |
| `h6` | 768 | 7.6e2 | 1.1e3 | 7e-15 | 8e-15 | 1e-14 |
| `bd` | 484 | 6.2e2 | 3.1e3 | 1e-14 | 1e-14 | 8e-15 |
| `circle` | 72 | 5.9e2 | 1.1e3 | 1e-15 | 1e-15 | 0e0 |
| `h05` | 50 | 4.8e2 | 1.1e4 | 8e-15 | 6e-15 | 3e-15 |
| `ow` | 660 | 3.7e2 | 8.2e2 | 4e-15 | 5e-15 | 9e-15 |
| `supra` | 604 | 3.6e2 | 2.0e3 | 8e-15 | 7e-14 | 7e-14 |
| `suprabad` | 604 | 3.6e2 | 2.0e3 | 7e-15 | 7e-14 | 7e-14 |
| `al` | 410 | 3.4e2 | 2.2e3 | 5e-15 | 6e-15 | 1e-15 |
| `allegro` | 410 | 3.4e2 | 2.2e3 | 5e-15 | 6e-15 | 1e-15 |
| `h10` | 50 | 2.7e2 | 8.9e3 | 8e-15 | 8e-15 | 3e-15 |
| `hers-zimg05` | 100 | 2.7e2 | 7.3e3 | 4e-15 | 4e-15 | 6e-15 |
| `hers-zsym05` | 50 | 2.7e2 | 7.5e3 | 7e-15 | 7e-15 | 6e-15 |
| `square` | 128 | 2.6e2 | 1.1e2 | 8e-15 | 8e-15 | 0e0 |
| `hers` | 50 | 2.4e2 | 7.4e3 | 5e-15 | 6e-15 | 6e-15 |
| `hershey` | 50 | 2.4e2 | 7.1e3 | 3e-15 | 3e-15 | 5e-15 |
| `vanilla-m08` | 294 | 2.1e2 | 3.8e2 | 8e-15 | 8e-15 | 6e-15 |
| `longwing` | 640 | 2.0e2 | 3.3e3 | 6e-15 | 6e-15 | 0e0 |
| `testdes` | 128 | 1.9e2 | 7.6e2 | 6e-15 | 6e-15 | 0e0 |
| `vanilla-m06` | 294 | 1.7e2 | 2.7e2 | 5e-15 | 7e-15 | 5e-15 |
| `ellipg` | 960 | 1.6e2 | 2.6e3 | 6e-15 | 6e-15 | 0e0 |
| `h0` | 50 | 1.5e2 | 7.0e3 | 4e-15 | 2e-14 | 2e-14 |
| `vanilla-m03` | 294 | 1.4e2 | 2.3e2 | 4e-15 | 6e-15 | 5e-15 |
| `h20` | 50 | 1.4e2 | 6.8e3 | 3e-15 | 4e-15 | 4e-15 |
| `test` | 294 | 1.4e2 | 2.6e2 | 4e-15 | 6e-15 | 5e-15 |
| `vanilla` | 294 | 1.4e2 | 2.2e2 | 4e-15 | 6e-15 | 5e-15 |
| `wing` | 192 | 1.4e2 | 2.5e2 | 5e-15 | 5e-15 | 4e-15 |
| `btest2` | 44 | 1.3e2 | 3.2e3 | 4e-15 | 4e-15 | 2e-15 |
| `plane` | 56 | 1.3e2 | 1.7e3 | 3e-15 | 3e-15 | 4e-16 |
| `asondnaca` | 352 | 1.2e2 | 3.2e2 | 4e-15 | 4e-15 | 4e-16 |
| `asond` | 352 | 1.2e2 | 3.2e2 | 3e-15 | 4e-15 | 3e-16 |
| `sample` | 285 | 1.1e2 | 4.3e2 | 7e-15 | 9e-15 | 9e-15 |
| `sweeptest` | 288 | 9.1e1 | 7.3e2 | 2e-15 | 3e-14 | 3e-14 |
| `vanilla2` | 198 | 8.7e1 | 2.1e2 | 2e-15 | 3e-15 | 3e-15 |
| `ellip2` | 96 | 7.6e1 | 4.2e2 | 5e-15 | 6e-15 | 1e-15 |
| `sub` | 100 | 5.0e1 | 4.8e2 | 2e-15 | 4e-15 | 4e-15 |
| `ellip` | 96 | 3.7e1 | 1.9e3 | 1e-14 | 1e-14 | 2e-14 |
| `btest` | 44 | 1.6e1 | 1.5e3 | 2e-15 | 2e-15 | 6e-15 |
| `har` | 50 | 1.5e1 | 2.3e3 | 3e-15 | 3e-15 | 9e-16 |

The table is written by a test (`crates/volar-aero/tests/conditioning.rs`),
which works out the condition numbers and the steepest velocities anew on every
system, and each other column with its math library.
