# VOLAR's pages

Start with [VOLAR from Python, step by step](python.md) or the command line's [recipes](cli-recipes.md), or see your airplane in VS Code with [the extension](../editors/vscode/README.md).

## Use VOLAR

| Page | What it tells |
|---|---|
| [Python, step by step](python.md) | from installing the package to a solve, a polar, a trim, modes and a sweep |
| [Recipes](cli-recipes.md) | worked examples of common jobs on the command line, each run by a test |
| [Notes on a model](model-notes.md) | what `volar check` finds odd in a model, what it costs and what puts it right |
| [Every command](cli.md) | the options of each `volar` command |
| [Exit codes](cli-exit-codes.md) | what 0, 1 and 2 mean for each command |
| [JSON output](cli-json.md) | the keys of every `--json`, for scripts |
| [Sweep files](sweep.md) | a parametric study written down in one TOML file |
| [Parametric sweeps](sweeps.md) | many states of one geometry fast, with `volar grid` or the library |
| [Run files](run-files.md) | the speed, trim and masses of a run case: write one by hand or from a mass file |
| [Trim](trim.md) | how a run case's constraints are met |
| [Design variables](designs.md) | twisting sections with `DESIGN` lines |
| [Section polars](polars.md) | drag and moments from XFOIL's or measured polars |
| [The lift curve past stall](stall.md) | the largest lift, trim, flaps and roll past stall |
| [Flight dynamics](dynamics.md) | modes, time responses and dampers |
| [Ground effect](ground-effect.md) | flying close to the ground |
| [Element loads](loads.md) | the load of each vortex for a structural model |
| [STL export](stl-export.md) | the airplane as closed solids for CFD or printing |

## Coming from AVL

| Page | What it tells |
|---|---|
| [AVL's listings](listings.md) | which command prints each of AVL's texts |
| [AVL's plots](avl-plots.md) | where each of AVL's plots is in VS Code |
| [AVL's limits](avl-limits.md) | what VOLAR does where AVL's arrays are full |
| [AVL's session state](avl-session-state.md) | what AVL carries from one file or case to the next, and VOLAR does not |
| [Machine-readable files](mrf-format.md) | the format of AVL's `MRF` files |
| [Non-ASCII text](non-ascii.md) | names with accents and other scripts |

## How it works

| Page | What it tells |
|---|---|
| [Theory](theory/README.md) | the physics, checked against textbooks and measurements |
| [Section polars: the method](polars-method.md) | how a strip gets its drag and moment, and the library's functions |
| [Stall by decambering](decambering.md) | how a strip's lift is held to its polar |
| [Solver time](performance.md) | the seconds of each stage beside AVL's |

## Work on VOLAR

| Page | What it tells |
|---|---|
| [Porting map](porting-map.md) | each AVL subroutine and its Rust item |
| [The solver dump](solver-dump.md) | AVL's own numbers that the tests compare with |
| [How far the solver's numbers move](solver-conditioning.md) | Condition numbers, and why results differ in their last digits between systems |
| [Merging pull requests](merging.md) | stacks of branches and their order |
| [The coverage job](ci.md) | its time and disk, tests with Windows' line ends, and the jobs and tests that failed |
| [The Mac jobs GitHub drops](ci-mac-jobs.md) | how often, and what is done about it |
| [The model tree's JSON](vscode-model.md) | what the language server answers to VS Code |
| [GUI look and feel](gui-look.md) | the decisions on how the extension looks |
| [Feedback on the extension](vscode-feedback.md) | what people found, and what was done |
