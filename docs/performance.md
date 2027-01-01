# Solver time per stage: AVL 3.52 and VOLAR on b737

AVL's `b737` sample (1,505 vortices, 5 controls, no bodies) on one
machine (Intel Xeon 2.30 GHz, 4 cores), 2026-12-12 (task T996):

- AVL: `tools/probes/stagetime/run.sh b737`, a probe that runs AVL's own
  routines (INPUT, ENCALC, SETUP's stages copied from `asetup.f`, GUCALC,
  GAMSUM, VELSUM, AERO) with a clock around each, built with the reference
  flags (`-O -fomit-frame-pointer -fdefault-real-8`). AVL runs on one
  core. Output: `tools/probes/stagetime/b737.txt`.
- VOLAR: `cargo bench -p volar-aero --bench kernels -- solve_chain_b737`
  (criterion medians, release build).

| Stage | AVL routine | AVL | VOLAR serial | VOLAR parallel |
|---|---|---:|---:|---:|
| Normalwash AIC | SETUP: VVOR + AICN | 173 ms | 168 ms | 80 ms |
| Factor the AIC | LUDCMP | 583 ms | 96 ms | 96 ms |
| Unit solutions (freestream, rotations, controls) | GUCALC | 47 ms | 360 ms | 33 ms |
| Bound-vortex velocity matrices | SETUP: VVOR (WV_GAM) + VSRD | 129 ms | 320 ms | 126 ms |
| Circulation at a state | GAMSUM | 0.05 ms | 0.07 ms | |
| Velocities at a state | VELSUM | 839 ms | 38 ms | |
| Forces at a state | AERO | 1.0 ms | | |
| Whole chain, one state | | 1.78 s | 0.98 s | 0.66 s |

AVL's whole chain is the sum of its stages; `X` on b737 calls GAMSUM,
VELSUM and AERO once per Newton iteration, so AVL's `X` takes about
5.5 s (`tools/bench/avl_b737.sh`). The timings vary by 10-50 % from run to
run on a shared machine (AVL's AIC took 173-306 ms in three runs).

What the table shows:

- **VELSUM** is AVL's most expensive stage per state (0.84 s): it sums
  the velocity matrices with the circulations at every call. VOLAR's
  VELSUM is 22 times faster, and VOLAR's fast path skips it for a state on a stored setup
  (`Prepared`, about 1 ms per state; tools/bench/budget.txt).
- **LU**: VOLAR's factoring (faer, blocked) is 6 times faster than AVL's
  LUDCMP. The table's is on one core: since T3399 (2026-12-28) the products
  in it are split over all of them (`lu_factor.rs`), the factors bit for bit
  those of one core whatever the number of threads. On four cores a matrix of
  1505 rows takes 24 ms instead of 46 and one of 6020 rows (b737 at twice its
  counts) 0.9 s instead of 2.5; the b737's `volar solve` 0.27 s instead of
  0.33.
- **Unit solutions**: VOLAR's separate functions (`unit_solutions`,
  `control_unit_solutions`) each factor the matrix again (360 ms, the
  serial column, benchmark `unit_solutions/separate`). A setup
  (`Prepared`) back-substitutes every right-hand side with the factors
  it already has, as AVL's GUCALC does, and solves them in parallel
  (`all_unit_solutions_from_lu`, T1292, 2026-12-20: 33 ms on 4 cores,
  benchmark `unit_solutions`), bit for bit the separate functions'
  vectors on any number of threads (`unit_solutions_once.rs`).
- **Decambering's strip camber solutions** (T1034, `Prepared::strip_camber`,
  VOLAR's own): six right-hand sides per strip, back-substituted with the
  setup's factors in blocks of 48, in parallel. b737 (137 strips, 822
  right-hand sides, 1505 vortices): 0.06 s on 4 cores once per geometry
  (`crates/volar-aero/tests/decamber_sensitivity.rs::b737_cost`,
  2026-12-23; 0.67 s until T1591, one at a time and refined once, which
  changes nothing above 1e-12 of the peak, T1585); the sensitivity matrix at a flight state then takes
  0.5 ms. A whole decambered state (strip lift, matrix and a warm-started
  Newton solve) took 0.77 ms on b737, 0.027 of an exact state, under
  the plan's 5 ms, and takes half of that since T3041 (2026-12-25: a Newton
  step without a condition estimate, and Levenberg and Marquardt's steps by
  Cholesky's factors in place of LU's; T1042; budgeted as `decamber_vs_exact` in
  `tools/bench/budget.txt`, run by `cargo run --release -p volar-aero
  --example budget`). A state Newton's steps don't reach is searched for
  along the polars' rows (`DecamberOptions::follow`); a piece of such a
  path took 80 to 140 microseconds on b737's 137 strips and takes 25 to 45
  since T2721 (2026-12-25: the strips' inverse kept by column, so its
  products run for all strips at once), and the whole state at 14, 17 and
  18 deg 0.21 to 0.31 s instead of 0.36 to 0.57 s.
- `volar stall --autorotation` on `tests/data/dropped-wing` (4 cores): 0.72 s
  for one angle past the peak and 5.2 s for the 15 from 14 to 28 deg, 1.8 and
  8.7 s before T3441 (2026-12-28). Where the rolling moment jumps, some 70 states a
  hair from the jump each need those paths: they are now followed once for
  both tolerances and side by side, and so are the two sides. The numbers are
  the same to the last bit.
- A `volar stall` sweep past the peak in small steps, 61 angles from 14 to
  20 deg on `tests/data/flap-tables` with the flap at 10 deg: 0.7 s, 6.8 s
  before T3044, T3041 and T3046 (2026-12-25, 4 cores). A path along the polars' rows that
  closes on itself went round until its 2000 pieces were used up, four pieces
  of five; now it stops when it is back at its start, and the states with a
  little more or less lift are tried side by side; and Newton's steps give up
  once 25 of them lower the residuals' sum of squares by less than 0.1%.
- **A moved surface** (T1604, T1605): `update_aic` recomputes only the
  moved vortices' AIC rows and columns, bit for bit the full matrix;
  after b737's fin moves (77 of 1505 vortices) that takes 3.9 ms instead
  of 51 ms (`aic_update_vs_full` in the budget). `Prepared::with_moved`
  builds the moved mesh's setup that way; the LU factorization and unit
  solutions are still built in full there (see `with_moved_fast` below).
  When no vortex moves at all (a hinge line, a section's lift slope), it
  shares the first setup's matrices and factors (T3039): 0.03 s on b737
  instead of 0.21 s (`hinge_setup_vs_fresh` in the budget).
- **Setups and shape sensitivities** (T3039, 2026-12-25, bit for bit the
  numbers before): AVL's `SETUP` computes the velocities at the control
  points twice, for the AIC matrix and for the forces; VOLAR takes the
  matrix from the forces' ones, which saves a quarter of a setup. The unit
  solutions' residuals and their velocities (`unit_velocities`) are summed
  for eight right-hand sides side by side, each in AVL's order: b737's take
  0.03 s instead of 0.12 s. `volar sweep --sensitivities` starts each edited
  model from the unedited one's setup. Every dimension of the shape, 4 cores:
  vanilla 4.5 s before and 2.3 s after, bd 10.1 and 5.8, supra 51 and 25;
  two of b737's 4.0 and 2.4.
- **Shape sensitivities from the base factors** (T3386, T3387, 2026-12-27):
  a dimension that moves at most half of the vortices takes its sides from
  the factors of the unedited model's matrix (`BorderedLu`), and a path's
  later sides change the matrices of the one before instead of copying the
  model's; equal to rounding, and `volar sweep --sensitivities ... --exact`
  solves each side anew. The solves
  and the unit solutions' velocities go through the matrix library's
  products, eight b737 rows at a time, and only at the bound legs, where the
  forces need them. b737's 350 shape dimensions at its trimmed first run
  case, 4 cores: 57 s, and 3 min 39 s with `--exact`
  (`sensitivities_vs_exact` in the budget).
- **Sensitivity columns of a sweep** (T1611, 2026-12-29, the same file byte
  for byte): the points of one geometry, Mach number and reference point share
  the setups of the model and of each path's two sides, which each point built
  anew. 8 angles of b737 with three paths, 4 cores: 5.4 s before and 1.1 s
  after, with `--fast` 4.1 and 1.0, with `sensitivity_tol = 1e-4` 8.3 and 1.7.
  Points that trim do so too (T3601): 8 lift coefficients of b737 with three
  paths, each side trimmed again, 10.6 s before and 4.0 s after, with
  `--fast` 6.5 and 1.9 (both ways beside other work on the machine). They
  start from the setup that solved the points (T3602), a tenth faster again,
  and a sweep holds the setup of one Mach number and reference point at a time
  (T3603, `sweep_sensitivity_memory.rs`). An airplane of 4016 vortices (b737
  with finer panels) with two paths and `--fast`: 4 angles in 12 s (34 s
  before T1611), three Mach numbers with two angles each in 25 s (66 s), both
  with 2.2 GB as before; 4 lift coefficients that trim in 11 s and 2.2 GB
  (28 s and 9.5 GB). Several geometries are solved side by side as far as 4 GB
  hold them (T3604): 4 chords of that airplane with three paths take 18 s and
  4.3 GB, 14 s and 8.4 GB before; b737's own fit all. Each place among them moves the
  setup of the geometry it solved last (T3605): 12 angles of the tail with one
  path 2.3 s instead of 2.9 s, with `--fast` 1.8 s instead of 2.4 s; 12 wing
  chords 3.1 s instead of 3.6 s, 2.6 s instead of 3.0 s. Geometries that trim
  are taken the same way since T3607: 12 tail angles 3.0 s instead of 4.1 s,
  1.9 s instead of 3.3 s with `--fast`; 12 wing chords with three paths 7.1 s
  instead of 7.9 s, 3.7 s instead of 5.2 s.
- **An exact state** (T3040, 2026-12-25): `velsum` sums the velocities of the
  state's circulation and its slopes (seven and one per control and design
  variable) eight at a time too, in AVL's order: 45 ms before and 15 ms
  after on b737, where a 25-alpha sweep with section polars takes 0.34 s
  instead of 1.15 s; the two b737 dimensions above 1.6 s.
- **No velocities where no force needs them** (T3396, 2026-12-28): the
  forces take the velocities at the bound legs only, so a solve no longer
  sums those at the control points, bit for bit the numbers before: a b737
  state 13 ms before and 6.7 ms after, a 25-alpha sweep 0.26 s and 0.12 s.
- **Bordered LU** (T1607): `BorderedLu` factors the AIC's fixed block
  once; after a move it solves through the Schur complement of the
  moved vortices (`m` fixed-block solves and an `m` x `m` factorization
  instead of a full one), to 1e-10 of a full solve, not bit for bit
  (the pivots stay inside each block), so only the fast path uses it.
  `Prepared::with_moved_fast` (T1608) solves a moved mesh's unit
  solutions through it and updates the velocity matrices' moved rows
  and columns (bit for bit, also in `with_moved`): after b737's fin moves
  a fresh setup takes 289 ms, `with_moved` 197 ms (bit for bit) and
  `with_moved_fast` 130 ms (to 1e-10).
- **Geometry sweeps** (T1606, T1609, T1610): a sweep of model paths chains the
  setups of each Mach number (until T3633 also of each reference point)
  (`Prepared::into_moved`, `into_moved_fast`, no copies of the
  matrices), and `BorderedSolve` solves all right-hand sides as one
  block: a 20-point fast sweep of b737's fin position takes 2.3 s
  against 7.6 s for 20 fresh setups (`moved_sweep_vs_fresh` 0.31 in the
  budget; T3438 takes a long fast chain in strands side by side, 1.45 s to
  0.86 s for `volar sweep` on four cores); exact, 3.6 s against 6.2 s. T3594 takes every untrimmed
  chain in strands, exact ones too, one for each geometry left where there are
  fewer than threads: b737's wing or fin at 8 angles 0.65 s instead of 0.9 s
  (294 MB instead of 245 at most), bd's wing at 40 angles 0.20 s instead of
  0.44 s. A trimmed sweep does the same
  (T2831): 12 places of the fin in 3.7 s and 209 MB, 4.6 s and 727 MB
  before; in strands of its own (T3611) 12 fin or wing angles take 1.1 s and 304 MB
  instead of 1.6 s and 174 MB. Eight fin angles at three centers of gravity
  with derivatives take 1.3 s and 284 MB instead of 1.9 s and 336 MB since one chain
  serves the three (T3633), trimmed 1.6 s instead of 2.3 s. The mesh error columns need the doubled mesh's setup of every
  geometry, 6020 vortices on b737, half of whose time was its factors; with
  `fast` they come from the first geometry's without the vortices that move
  (T3609, `convergence::Doubled::into_moved_fast`, `doubled_moved_fast.rs`):
  eight tail angles in 18 s instead of 25 s, eight wing chords in 22 s instead
  of 26 s, 1.3 GB either way.
- **Design sweeps** (T1280, T3238, T3239): a sweep over a design variable has
  one setup for all its points at one Mach number and reference point, as AVL's
  design changes are linear. What `volar sweep` takes for a twist of the wing,
  from its start to the written file (4 cores, 2027-01-01; b737 has 1505
  vortices, supra 604), and what each further point adds:

  | Points | b737 | b737 trimmed | b737 `fast` | supra | supra trimmed | supra `fast` |
  |---|---|---|---|---|---|---|
  | 1 | 177 ms | 213 ms | 174 ms | 36 ms | 47 ms | 35 ms |
  | 41 | 398 ms | 1031 ms | 204 ms | 77 ms | 191 ms | 44 ms |
  | each further one | 5.5 ms | 20 ms | 0.7 ms | 1.0 ms | 3.6 ms | 0.2 ms |

  So nearly all of a short sweep is its setup. With one for each point it would
  take as long as a sweep over Mach numbers: eight of those take 5 to 8 times one,
  eight twists 1.0 to 1.7 times (`eight_designs_*_vs_one` in the budget).
- **Memory** (T1062, `Prepared::memory`): b737's setup holds 145 MB, 64
  bytes per pair of vortices: 109 MB of velocity matrices, 18 MB of AIC
  and 18 MB of LU factors (L and U in one matrix since T3399). A setup
  moved to another reference point shares all of them, so a fast grid
  over many reference points holds one setup's matrices per Mach number,
  at most a thread's worth of Mach numbers at a time (eight reference
  points: 204 MB at the peak; 920 MB when each copied the velocities). Exact
  sweeps, grids and `volar grid --polars` share them too (T3632, bit for bit):
  b737 at five centers of gravity and two angles takes 0.29 s and 80 MB instead of 0.69 s
  and 281 MB, and with derivatives 0.5 s and 166 MB instead of 1.1 s and 720 MB. The AIC matrix is an
  eighth of a setup and moved surfaces start from it, so it is kept.
  Measured as Linux counts the program's memory in
  `crates/volar-aero/tests/setup_memory.rs`. A fast grid with one
  reference point per Mach number keeps none of the matrices and never holds
  the velocity ones (T2814): eight Mach numbers on 4 threads peak at 367 MB
  instead of 780 MB, the results among them, in the same time. An exact grid
  with one state per setup doesn't hold the velocity matrices either (T3118):
  312 MB instead of 746 MB (`crates/volar-aero/tests/grid_memory.rs`). Nor does
  one with up to 16 states per setup, whose velocities are summed in one pass
  over the pairs of vortices (`velsum_once_states`, T3583): `volar grid` over
  eight Mach numbers with three angles each takes 1.3 s and 382 MB instead of
  1.4 s and 584 MB, over two with 16 angles each 158 MB instead of 307 MB; with more
  angles the kept matrices are faster. A single solve
  (`exec::solve`, T2826) sums the velocity matrices row by row instead of
  holding them, bit for bit the same (`solve_memory.rs`): at b737's counts doubled (6020
  vortices, `volar solve --convergence`) the program peaks at 1.1 GB
  instead of 2.8 GB and is a quarter faster.
- **Velocity matrices** serial are slower in VOLAR than AVL's VVOR; VOLAR
  builds them in parallel, which brings them level.
