# Design variables on the command line

An AVL configuration can name **design variables**: a `DESIGN` line under a
section gives a name and a weight, and the section's incidence (`Ainc`)
moves by the weight times the variable's value (AVL's `DELDES`, in
degrees). AVL sets them in OPER's `D` menu; they are zero until then. VOLAR's
commands take them with `--design NAME=VAL`, once per variable; the others
stay zero, as in AVL. A name the configuration doesn't have is refused with
one line that lists its design variables (exit code 1, see
[cli-exit-codes.md](cli-exit-codes.md)).

## Subcommands

These subcommands take `--design`:

- `volar solve`
- `volar derivs`
- `volar hinge`
- `volar trim`
- `volar shear`
- `volar run`
- `volar loads`
- `volar modes`
- `volar response`
- `volar bode`
- `volar locus`
- `volar survey`
- `volar pressures`
- `volar grid`
- `volar polars`
- `volar stall`

The design variables apply to every state the command solves. When a run
case needs trim, the trim is done with them too, so the trimmed controls
and angles are those of the changed geometry. `volar grid` holds them at
the values given in every state of the grid, unless a `--vary` names one
(T3379): `--vary Des2=-3:3:7` gives each state its own value. The run case is
still trimmed once, with `--design`'s values, so that the states differ in
nothing else; every state is solved from the one setup. Where the case trims
alpha, `CL` then changes along the grid with the variable, and a note says so
on stderr (T3416; also for a `--vary` of a control). To compare designs at one
`CL`, let a sweep file trim each point (docs/cli-recipes.md, "How much twist
should the wing tips have?").

## Examples

`testdes.avl` (AVL's sample) has five design variables, `Des1` to `Des5`.
Its default run case is solved without trim:

```console
$ volar solve testdes.avl --design Des2=3
$ volar derivs testdes.avl --design Des1=2 --design Des3=-1
$ volar loads testdes.avl --design Des2=3 -o testdes-loads.csv
$ volar grid testdes.avl --vary alpha=0:4:3 --design Des2=3 -o testdes-grid.csv
$ volar grid testdes.avl --vary Des2=-3:3:7 -o testdes-des2.csv
```

`volar check --designs` lists where each design variable acts (each DESIGN
line's surface, section and weight):

```console
$ volar check testdes.avl --designs
```

## How exact are the design changes

AVL doesn't rebuild the airplane for a design variable: it solves once for
the circulation's slope with each variable and adds slope times value. VOLAR
does the same, so its numbers are AVL's. For a solve without that
approximation the library turns the lattice's normals themselves
(`Mesh::set_design_deflections`) and solves again with every variable at
zero. Changing `Ainc` in the `.avl` file by the weight times the value gives
the same to 3e-6 in the totals at 5 degrees (between two sections AVL
interpolates the incidence through its sine and cosine, and moves a design
variable's strips by the slope of that at zero).

At zero both are the same, bit for bit. Away from it they differ for two
reasons:

- The angle's sine and cosine aren't linear. On a flat wing (`testdes.avl`)
  this is all there is, and it grows with the cube of the angle.
- AVL's slope counts only the freestream, the rotation and the bodies along
  the turned normal, not the velocity the vortices themselves give there
  (asetup.f's `GUCALC`). On a flat wing they give none along the surface. On
  the cambered `supra.avl` they do, so AVL's slope with `twist` is itself
  off, by 0.7 % of the largest circulation slope.

The table shows AVL's CL, the exact CL, and the exact totals minus AVL's, at
4 degrees of alpha with one variable set (in degrees) and the controls at
zero:

| Sample | Variable | Value | CL (AVL) | CL (exact) | CL difference | CD difference | Cm difference |
| --- | --- | --- | --- | --- | --- | --- | --- |
| testdes | Des1 | 1 | 0.32669 | 0.32669 | 1.2e-6 | 3.4e-8 | -4.1e-7 |
| testdes | Des1 | 2 | 0.34968 | 0.34969 | 9.5e-6 | 3.2e-7 | -3.3e-6 |
| testdes | Des1 | 5 | 0.41860 | 0.41875 | 1.5e-4 | 7.5e-6 | -5.2e-5 |
| testdes | Des2 | 1 | 0.33673 | 0.33674 | 1.6e-6 | 4.9e-8 | -1.0e-6 |
| testdes | Des2 | 2 | 0.36977 | 0.36978 | 1.3e-5 | 4.6e-7 | -8.4e-6 |
| testdes | Des2 | 5 | 0.46880 | 0.46900 | 2.0e-4 | 1.0e-5 | -1.3e-4 |
| testdes | Des3 | 1 | 0.31860 | 0.31860 | 7.1e-7 | 2.9e-8 | -6.8e-7 |
| testdes | Des3 | 2 | 0.33351 | 0.33351 | 5.7e-6 | 2.7e-7 | -5.5e-6 |
| testdes | Des3 | 5 | 0.37818 | 0.37827 | 8.9e-5 | 5.9e-6 | -8.6e-5 |
| testdes | Des4 | 1 | 0.30795 | 0.30795 | 2.0e-7 | 9.7e-9 | -2.2e-7 |
| testdes | Des4 | 2 | 0.31220 | 0.31220 | 1.6e-6 | 8.8e-8 | -1.7e-6 |
| testdes | Des4 | 5 | 0.32495 | 0.32497 | 2.5e-5 | 1.9e-6 | -2.7e-5 |
| testdes | Des5 | 1 | 0.30421 | 0.30421 | 1.9e-8 | 8.9e-10 | -2.2e-8 |
| testdes | Des5 | 2 | 0.30472 | 0.30472 | 1.5e-7 | 7.7e-9 | -1.7e-7 |
| testdes | Des5 | 5 | 0.30625 | 0.30626 | 2.4e-6 | 1.5e-7 | -2.7e-6 |
| supra | twist | 1 | 0.76027 | 0.76050 | 2.3e-4 | 7.2e-6 | -1.1e-5 |
| supra | twist | 2 | 0.78374 | 0.78424 | 5.0e-4 | 1.8e-5 | -2.4e-5 |
| supra | twist | 5 | 0.85412 | 0.85579 | 1.7e-3 | 8.8e-5 | -6.0e-5 |

So small design changes are safe to read from one solve; for a large twist of
a cambered wing, sweep `Ainc` instead (`path = "WING.section2.ainc"` in a
[sweep file](sweep.md)). `crates/volar-aero/tests/exact_designs.rs` makes the
table and checks both reasons.

## JSON

With `--json`, `volar solve` and `volar run` give each case a `designs`
array (each variable's `name` and its value as `deflection`). `volar polars --json`,
`volar loads --json` and `volar stall --json` give a `designs` object, every design variable of the
configuration with its value, empty when there are none (see
[cli-json.md](cli-json.md)).
