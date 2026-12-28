# Validation cases (T1598, improvement plan V1)

Each `*.toml` file is one case: a `[case]` table naming the model (an
`.avl` file in this folder), its kind (`analytic`: a formula; `computed`:
another method's converged numbers; `measured`), its source, the angles of
attack (degrees) to solve, and optionally the improved models to compare
too (`options`: `alpha_dot`, `body_velocity`) and the numbers of vortices
along the chord to solve again with (`chordwise`, rising); and one `[[expect]]` table
per checked quantity (`CLa` and `Cma` per radian, `e` the Trefftz span
efficiency, `Xnp` the neutral point, `Cmq+Cmad` the pitch damping of an
oscillating model), with the expected value, a relative band, and
optionally a source of its own. Every case names its
source; the files are read by `volar_io::validation::read_case`. A quantity
outside its band stays in its case: the page lists it as a difference.
