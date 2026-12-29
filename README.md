# VOLAR

VOLAR (**VO**rtex **LA**ttice in **R**ust) is a modern Rust rewrite of the AVL vortex-lattice
aerodynamics and flight-dynamics program. Until December 2026 it was called RAVL.

It is a port of [AVL](https://web.mit.edu/drela/Public/web/avl/) 3.52 by Mark Drela and
Harold Youngren (MIT).

## Use it

- From Python: `pip install volar`, then [VOLAR from Python, step by
  step](docs/python.md).
- On the command line: the `volar` program, with [recipes](docs/cli-recipes.md) and
  [every command](docs/cli.md).
- In VS Code: the [extension](editors/vscode/README.md) shows the model in 3D, runs its
  cases and draws the results.

[All pages](docs/README.md) are listed by what they are for.

## Status

Tasks in [`TASKS.md`](TASKS.md) by roadmap phase. Generated: run
`cargo run -p volar-testdata --bin readme-status` after changing `TASKS.md`
(a test fails while this table is out of date).

<!-- status:start -->
| Section | Done | Open | Blocked | Split | Total |
|---|---:|---:|---:|---:|---:|
| Phase 0: Setup and reference data | 26 | 0 | 0 | 0 | 26 |
| Phase 1: Reading input files | 83 | 0 | 0 | 3 | 86 |
| Phase 2: Geometry and mesh | 99 | 0 | 0 | 9 | 108 |
| Phase 3: Aerodynamic solver | 276 | 0 | 0 | 8 | 284 |
| Phase 4: Trim and stability derivatives | 78 | 0 | 0 | 3 | 81 |
| Phase 5: Flight dynamics | 16 | 0 | 0 | 3 | 19 |
| Phase 6: CLI release v0.1 | 168 | 0 | 0 | 0 | 168 |
| Phase 7: GUI to v1.0 | 9 | 0 | 0 | 0 | 9 |
| Phase 7a: VS Code extension | 19 | 1 | 0 | 0 | 20 |
| Phase 8b: Theory cross-check | 230 | 2 | 0 | 0 | 232 |
| Phase 9: Bridge to CFD and FEM (STL export) | 41 | 0 | 0 | 2 | 43 |
| Phase 10: Fast iteration (improvement plan, Wave B) | 26 | 0 | 0 | 4 | 30 |
| Phase 11: Accuracy (improvement plan, Wave A) | 870 | 4 | 2 | 7 | 883 |
| Phase 12: Follow-ups | 1295 | 91 | 0 | 21 | 1407 |
| Things only Kaishi can provide | 6 | 0 | 0 | 0 | 6 |
| **All** | **3242** | **98** | **2** | **60** | **3402** |
<!-- status:end -->

## License

VOLAR is free software, licensed under the GNU General Public License, version 3 (GPL-3.0).
See [`LICENSE`](LICENSE). AVL itself is released under the GNU GPL (version 2 or later),
which allows this GPL-3.0 port.
