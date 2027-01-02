# `volar` recipes

Worked examples of common jobs with the `volar` command line. Every command
on this page runs on AVL's sample files (`reference/avl-3.52/runs`); a test
(`crates/volar-cli/tests/cli_recipes.rs`) runs each block in order in a copy
of that folder and checks the output shown. Run `volar <command> --help` for
every option, and see [cli.md](cli.md) for the full reference and
[cli-json.md](cli-json.md) for the JSON output; [designs.md](designs.md)
says how the commands take design variables.

## Look at a configuration and its run cases

```console
$ volar check test.avl
 Mach =    0.0000

    0 Bodies
    5 Solid surfaces
   41 Strips
  294 Vortices

    4 Control variables
    0 Design parameters
test.avl: loaded, 5 surfaces and 0 bodies (images included), 0 warnings
test.avl: note: the wake of Wing passes 0.0908 from H-stab, inside its vortex cores (radius up to 1.06), so the downwash there depends on the mesh; strips of Wing no wider than 0.045 or `CORE` 0 0.22 1 keep them apart
What these notes mean: https://github.com/KAISHI0424/VOLAR/blob/main/docs/model-notes.md
test.run: 1 run case, 0 warnings
```

The design variables and the sections they twist (see
[designs.md](designs.md)):

```console
$ volar check testdes.avl --designs
 Mach =    0.0000

    0 Bodies
    1 Solid surfaces
   16 Strips
  128 Vortices

    0 Control variables
    5 Design parameters

 Y Symmetry: Wall plane   at Ysym =    0.0000
testdes.avl: loaded, 1 surface and 0 bodies (images included), 0 warnings
testdes.avl: design Des1: surface 1 (WING), section 1, weight 1
testdes.avl: design Des2: surface 1 (WING), section 2, weight 1
testdes.avl: design Des3: surface 1 (WING), section 3, weight 1
testdes.avl: design Des4: surface 1 (WING), section 4, weight 1
testdes.avl: design Des5: surface 1 (WING), section 5, weight 1
```

Which airfoil each section has, with its largest thickness and camber:

```console
$ volar check vanilla.avl --airfoils
```

Which run cases need trim, and which constraints drive them (the notes go
to stderr after the run cases):

```console
$ volar runcases vanilla.run --needs-trim
$ volar runcases vanilla.run --json --case 2
```

The run cases with the mass, inertias, center of gravity, density and gravity
of the `.mass` file in every one of them, after a change of that file (AVL's
`MSET 0`). It prints them; put `> new.run` behind it to keep them:

```console
$ volar runcases supra.run --mset
```

## Use a NACA 5-digit airfoil

A `NACA` line takes 4-digit sections only. AVL reads any other number as if
it were one: `NACA 23012` becomes 23 % camber at the leading edge, and VOLAR
does the same with a warning. Write the real section to a file and name that
file after `AFILE`:

```sh
$ volar airfoil 23012 -o naca23012.dat
```

```text
AFILE
naca23012.dat
```

An aspect-ratio 6 wing then has a lift coefficient of 0.084 at zero angle of
attack; with the line `NACA` `23012` it has 1.476, in AVL too.

`--thickness` gives a section between two numbered ones, and `--closed-te`
closes the trailing edge, which the published sections leave open; 4-digit
numbers work too:

```console
$ volar airfoil 23012 --thickness 13.5 --closed-te -o naca23012-13.dat
```

## Solve and trim

`volar solve` runs a run case as AVL's OPER menu does: directly when every
variable is set by its own value, else trimmed with AVL's Newton loop.
`volar trim` always goes through the Newton loop and prints its steps.

```console
$ volar solve vanilla.avl
$ volar trim plane.avl
$ volar trim bd.avl --case 2 --max-iterations 10
```

Trim to a lift coefficient instead of the run case's alpha constraint:

```console
$ volar trim plane.avl --cl 0.5
$ volar trim plane.avl --cl 0.5 --json --output plane-cl.json
```

A steady sideslip of 5 degrees, every moment taken out by its own control. On
this airplane it takes 3.9 degrees of rudder and 0.3 of aileron:

```console
$ volar trim plane.avl --cl 0.5 --beta 5 --cm-zero elevator --roll-zero aileron --yaw-zero rudder
```

`--state-from` takes the trimmed state, with its rates and deflections, to
another command. Here the flow behind the tail in a turn at 10 degrees of bank:

```console
$ volar trim bd.avl --case 2 --json -o bd-turn.json
$ volar survey bd.avl --case 2 --state-from bd-turn.json --line 40,0,-5:40,0,5:5
```

`volar derivs` takes rates by themselves too, as fractions of the flight speed
(`p'b/2V`, `qc/2V` and `r'b/2V`), without a trim:

```console
$ volar derivs vanilla.avl --alpha 4 --roll-rate 0.02 --pitch-rate 0.005 --yaw-rate 0.01
```

`--trace` adds the Newton steps to `volar solve`, `--bodies` the forces of each
body, and `--listing` prints AVL's listings of these names instead:

```console
$ volar solve bd.avl --trace --bodies
$ volar solve b737.avl --listing fn --listing hm
```

AVL's totals hold two lifts: `CLtot` from the forces on the vortices, `CLff` from
the wake far behind. They differ a little, more at a high angle of attack:
`b737.avl` at 8 degrees has 1.2617 and 1.2761, 1.1 % apart. Neither is wrong,
and no command warns of it. Take `CLff` with the induced drag `CDff` and `e`,
`CLtot` with the moments and the derivatives; what stands between the two is
in the [table of stall.md](stall.md#reading-the-table).

## What AVL leaves out of the forces

Three switches of OPER's `O` menu change which forces AVL counts: `T` adds those
on the vortices' trailing legs along the surfaces, `N` lets the bound legs feel
the flow around the bodies, and `V` switched off leaves out the drag of the
file's `CDCL` lines. Every command that solves has them as options:

```console
$ volar solve bd.avl --alpha 5 --body-velocity
$ volar solve bd.avl --alpha 5 --beta 5 --trailing-legs
$ volar solve testcdcl_surface.avl --alpha 5 --no-profile-drag
```

## Sweep alpha

Each `--alpha` (and `--beta`, `--mach`, `--control NAME=DEG`) sets that
variable directly for the case; run one command per point:

```console
$ volar solve test.avl --alpha 0
$ volar solve test.avl --alpha 2
$ volar solve test.avl --alpha 4 --json --output alpha-4.json
```

Several run cases of a file at once, as lists and ranges:

```console
$ volar solve vanilla.avl --case 2-4 --json --output cases.json
$ volar derivs vanilla.avl --body --case 1,3
```

## Which surface makes the airplane stable?

`volar derivs --by-surface` splits every derivative into what each surface
(with its mirror image) and each body adds, a table per coefficient under the
listing. The last one, `Cn'`, says on AVL's b737.avl that the fin alone turns
the airplane into the wind:

```console
$ volar derivs b737.avl --by-surface
```

```text
  Cn'                    alpha       beta      pb/2V      qc/2V      rb/2V       slat       flap    aileron   elevator     rudder
  Wing                0.000000  -0.004617  -0.039983   0.000000  -0.002428   0.000000   0.000000  -0.000106   0.000000   0.000000
  Stab                0.000000  -0.001463   0.004130   0.000000  -0.000740   0.000000   0.000000  -0.000013   0.000000  -0.000328
  Fin                 0.000000   0.376792   0.018918   0.000000  -0.375064   0.000000   0.000000   0.000151   0.000000   0.004550
  Fuselage H          0.000000   0.000002   0.000738   0.000000   0.000132   0.000000   0.000000   0.000000   0.000000   0.000000
  Fuselage V Bottom   0.000000  -0.082798  -0.005581   0.000000  -0.013250   0.000000   0.000000   0.000008   0.000000  -0.000007
  Fuselage V Top      0.000000  -0.007217  -0.008891   0.000000  -0.088868   0.000000   0.000000   0.000014   0.000000   0.000148
  Nacelle             0.000000  -0.037738   0.003848   0.000000  -0.008285   0.000000   0.000000   0.000001   0.000000  -0.000001
  all of them         0.000000   0.242960  -0.026822   0.000000  -0.488504   0.000000   0.000000   0.000054   0.000000   0.004362
```

By `beta`, the fuselage and the nacelles take a third of what the fin gives.
The `Cm` table shows the same for the pitch, and the end of the listing how
far each part moves the neutral point:

```text
  Neutral point 68.108782: where it is without each part's CLa and Cma, and how far aft the part moves it
                    Xnp without   moves aft   % of Cref
  Wing                74.841488   -6.732706      -61.21
  Stab                61.114053    6.994729       63.59
  Fin                 68.108782    0.000000        0.00
  Fuselage H          71.503869   -3.395087      -30.86
  Fuselage V Bottom   68.108782    0.000000        0.00
  Fuselage V Top      68.108782    0.000000        0.00
  Nacelle             69.289660   -1.180878      -10.74
```

The tail moves it aft by 64 % of the chord, the fuselage and the nacelles
move it forward by 31 and 11 %. With `--json` each
case has the parts as `by_surface`
([cli-json.md](cli-json.md#volar-derivs---json-fileavl-t735)).

## Write AVL's machine-readable files and compare them

`--mrf` writes the files AVL's MRF menu writes. `volar diff-mrf` compares
two such files number by number (here a direct solve against a trim of the
same case):

```console
$ volar solve plane.avl --mrf mrf
$ volar trim plane.avl --mrf trimmed
$ volar diff-mrf mrf/ft-1.txt trimmed/ft-1.txt
every number is equal
mrf/ft-1.txt and trimmed/ft-1.txt agree to 1e-6: 28 lines, 33 numbers
```

## Compare two versions of an airplane

`volar compare` puts the results of two `volar solve --json` files side by
side: each number of the first, the second's and the change from the second to
the first, surfaces matched by their names. Save the results before you change
the airplane and compare them with the new ones, or compare two run cases, as
here:

```console
$ volar solve vanilla.avl --case 1 --json --output before.json
$ volar solve vanilla.avl --case 2 --json --output after.json
$ volar compare after.json before.json
$ volar compare after.json before.json --strips
$ volar compare after.json before.json --changed
```

It compares two tables of `volar grid` or `volar sweep` too, when their rows
are at the same angles, deflections or parameters: for each output the largest
change and where it is. Here three degrees of twist at a section of the wing:

```console
$ volar grid testdes.avl --vary alpha=0:8:5 --output untwisted.csv
$ volar grid testdes.avl --vary alpha=0:8:5 --design Des2=3 --output twisted.csv
$ volar compare twisted.csv untwisted.csv
$ volar compare twisted.csv untwisted.csv --json
$ volar compare twisted.csv untwisted.csv --output change.csv
```

`change.csv` has every row: the same angles, and for each output the twisted
wing's number minus the other's, for a plot or a spreadsheet.

## Hinge moments, loads and eigenvalues

```console
$ volar hinge b737.avl
$ volar shear vanilla.avl --case 3 --json
$ volar modes supra.avl --case 1 --eig supra-eig.txt
$ volar modes supra.avl --case 1 --system supra-1.sys
```

`--system` writes the case's state-space matrices A and B as the MODE menu's
`S` command does (its `SC` with `--approximate`); with `--json` the output
holds them at full precision too, for a control design script.

## Check that every run case solves

`volar check --solve` runs the file checks, then solves every run case as
`volar solve --case all` does and adds a line for each failed trim or
solver warning, then a summary (exit code 1 when a trim fails):

```console
$ volar check vanilla.avl --solve
```

## Check every model of a repository in a build job

`volar check` takes several files: each file's report stands under a line
with its name (`==> supra.avl <==`), and the exit code is the worst of
theirs, so one broken model fails the job. Sweep files (`.toml`) can stand
among the models when no option but `--json` is given:

```console
$ volar check vanilla.avl supra.avl wing-span.toml
```

As a GitHub Actions workflow, `.github/workflows/models.yml` in the
repository that holds the models (here in its folder `models`):

```yaml
name: models
on: [push, pull_request]
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: cargo install --locked --git https://github.com/KAISHI0424/VOLAR volar-cli
      - run: volar check --solve models/*.avl
```

With `--solve` the job also fails when a run case no longer trims. The
install step builds VOLAR from its source, which takes a few minutes.

## Three checks before you trust a run

AVL's method is a lattice of flat panels in a flow without stall or shocks, and
it takes a deflection as a straight-line change. Three switches of `volar solve`
say how much that costs a run, one for each. In VS Code the first two are
**VOLAR: Check Mesh Convergence** and **VOLAR: Check Large Deflections** in a
run case's menu, and the third is a column of the Strips table.

| Ask | With | Example | If it is too much |
| --- | --- | --- | --- |
| Is the mesh fine enough? | [`--convergence`](#is-the-mesh-fine-enough) | bd.avl: `CDind` is off by +4.75 % | take the `extrapolated` column, or give the surfaces twice the strips |
| Is my flap still a straight line? | [`--whole-angles`](#is-a-large-deflection-still-a-straight-line) | b737.avl with 10 degrees of flap: `CLtot` is off by +1.69 % | take the `whole angles` column; with a section's polars, [`volar stall`](stall.md) says whether the flap still works |
| Is there a shock? | `--critical-mach` | b737.avl at its cruise: 44 of 137 strips are past it | the drag is too low: fly slower, sweep or thin the wing, or add [`--wave-drag`](#the-mach-number-where-the-drag-takes-off) |

What is too much is yours to say: a comparison of two wings bears more than a
range. The mesh comes first, since the other two are read on it. The last check
at the run case's Mach number, 0.7, at two lower ones, and at 0.7 with the
technology factor of a supercritical section:

```console
$ volar solve b737.avl --critical-mach
$ volar solve b737.avl --critical-mach --mach 0.65
$ volar solve b737.avl --critical-mach --mach 0.6
$ volar solve b737.avl --critical-mach --kappa 0.95
```

Each listing names every strip's own critical Mach number and ends with a line:

```text
  44 of 137 strips past their critical Mach number, 14 within 0.05 below it
  6 of 137 strips past their critical Mach number, 38 within 0.05 below it
  0 of 137 strips past their critical Mach number, 6 within 0.05 below it
  0 of 137 strips past their critical Mach number, 26 within 0.05 below it
```

The answer rests on the kind of airfoil as much as on the Mach number.

## Is the mesh fine enough?

`--convergence` solves each case's state once more with twice the vortices
along the chord and the span (a VOLAR addition) and says how far CL and the
induced drag are from their values on an endlessly fine mesh, by Richardson's
estimate for a lattice that converges about like one over its counts:

```console
$ volar solve bd.avl --convergence
```

```text
 Mesh convergence of run case 1 (Richardson, first order; VOLAR's own)

            this mesh   twice the counts   extrapolated    this mesh is off by
  CLtot     0.7000000          0.6912015      0.6824030    0.0175970 (+2.58 %)
  CDind     0.0113123          0.0110559      0.0107995    0.0005128 (+4.75 %)
```

The finer mesh has four times the vortices, more than AVL's arrays hold on
b737 (6020 against 5000): that takes about 8 seconds and 1.1 GB.

`volar trim --convergence` does the same at a trimmed state, such as
`volar trim bd.avl --cl 0.5 --convergence`. It keeps the trimmed angles and
deflections on the finer mesh, so the block says how much CL there is off
from the target. Both go with `--polars`, whose tables the finer mesh's strips
then read too.

`--trim-convergence` trims the case again on the finer mesh, to the same
targets, and says how far the angle and the deflections themselves are off:

```console
$ volar trim vanilla.avl --cl 0.4 --cm-zero elevator --trim-convergence
```

```text
 Trim of run case 1 on finer meshes (Richardson, first order; VOLAR's own)

               this mesh   twice the counts   extrapolated    this mesh is off by
  alpha       -0.7001035         -0.6890043     -0.6779050             -0.0221985
  aileron      0.0000000          0.0000000      0.0000000              0.0000000
  elevator     7.7081634          6.8881084      6.0680534              1.6401100
  rudder       0.0000000          0.0000000      0.0000000              0.0000000
  CLtot        0.4000000          0.4000000      0.4000000              0.0000000
  CDind        0.0046269          0.0041682      0.0037094              0.0009174
```

This elevator is off by more than a degree, for the reason below. The estimate
is a rough one: with four times the counts the elevator is 6.28 degrees here,
and on `plane.avl` it says 1.06 where eight times the counts give 1.01.

The strips along the span matter more where a tail lies near the wing's wake. AVL
smooths each vortex over a core twice as wide as its strip, and a tail inside
these cores feels too little of the downwash. `volar check` names such a tail,
and `--wake-cores` says what it does to the neutral point:

```console
$ volar derivs vanilla.avl --wake-cores
```

```text
 Vortex cores of the wakes of run case 1 (VOLAR's own)

  The wake of Wing passes 0.0908 from H-stab, inside its cores (radius up to 1.0560).

                            Xnp   static margin
  as listed            0.678386        0.031540
  with CORE 0 0 1      0.754901        0.116557

  The cores move the neutral point 0.076515 forward, 8.50 % of Cref.
```

The second number is the better one: with four times the strips the listing's own
neutral point is 0.734, and with six times 0.743, on its way to 0.751. Without
cores it is 0.752 and 0.751 on those meshes. So the airplane has a static margin
of 11 or 12 % of the chord, not 3 %. A line `CORE` with `0 0 1` under it in the
`.avl` file's header leaves the cores out of every command.

The same cores weaken a wing that is written as several `SURFACE`s, one per
panel: each panel without a `COMPONENT` line is a component of its own, and what
it feels from the next one is smoothed away. `volar check` names such panels, and
a winglet or the parts of a T-tail likewise; the same `COMPONENT` number in each
joins them, and the commands that solve say so on stderr. A wing of aspect ratio 10 in three panels has 26 % less lift without it.

Give such panels strips of much the same width where they meet, too. With strips
five times as wide on a winglet as on the wing, the wing's last strip carries 8 %
less than with even ones; with strips as wide on a wing's flapped outer panel, the
wing has 5 % more lift. `volar check` notes strips that differ by more than three
times, as on the fuselage under the fin of `d81.avl`.

## Is a large deflection still a straight line?

AVL takes each deflection as a straight-line change and leaves out part of it
([trim.md](trim.md)). `--whole-angles` solves the case's state once more with
the controls turned by their whole angles (a VOLAR addition):

```console
$ volar solve b737.avl --alpha 4 --control flap=10 --whole-angles
```

```text
 Controls turned by their whole angles, run case 1 (VOLAR's own)

               AVL's   whole angles     difference
  CLtot    1.1978801      1.2181098      0.0202298 (+1.69 %)
  CYtot    0.0000000      0.0000000      0.0000000
  CDtot    0.0534802      0.0554681      0.0019879 (+3.72 %)
  CDind    0.0534802      0.0554681      0.0019879 (+3.72 %)
  Cltot    0.0000000      0.0000000      0.0000000
  Cmtot    0.0000000      0.0078893      0.0078893
  Cntot    0.0000000      0.0000000      0.0000000
```

The case trims its pitching moment with the elevator; the state is held, so
the second column's `Cmtot` is what AVL's trimmed elevator leaves. Neither has
stall, which a real flap has at large angles. `volar trim --whole-angles` trims
the case again instead:

```console
$ volar trim b737.avl --cl 1 --cm-zero elevator --control flap=10 --whole-angles
```

```text
 Trimmed with the controls turned by their whole angles, run case 1 (VOLAR's own)

                  AVL's   whole angles     difference
  alpha       2.3149875      2.1457534     -0.1692341 (-7.31 %)
  slat        0.0000000      0.0000000      0.0000000
  flap       10.0000000     10.0000000      0.0000000
  aileron     0.0000000      0.0000000      0.0000000
  elevator    3.9108356      4.0908636      0.1800279 (+4.60 %)
  rudder      0.0000000      0.0000000      0.0000000
  CLtot       1.0000000      1.0000000      0.0000000
  CYtot       0.0000000      0.0000000      0.0000000
  CDtot       0.0382130      0.0384945      0.0002815 (+0.74 %)
  CDind       0.0382130      0.0384945      0.0002815 (+0.74 %)
  Cltot       0.0000000      0.0000000      0.0000000
  Cmtot       0.0000000      0.0000000      0.0000000
  Cntot       0.0000000      0.0000000      0.0000000
```

The turned flap lifts more, so the same `CL` needs less alpha.

## What does a tail's downwash come from?

`--elements=normalwash` shows, at each surface that lies behind another one,
how many degrees of the flow along its own normal come from each source (a
VOLAR addition). A downwash is negative; the average is by strip area, beside
the lowest and the highest strip. On AVL's bd.avl in a sideslip of 5 degrees:

```console
$ volar solve bd.avl --beta 5 --elements=normalwash
```

```text
 Downwash by source of run case 1 (degrees along the surface's normal; VOLAR's own)

                                                  average     lowest    highest
  Horizontal tail from the flight speed             2.820      2.820      2.820
  Horizontal tail from the controls                -0.592     -0.592     -0.592
  Horizontal tail from WING                        -2.138     -2.320     -2.044
  Horizontal tail from Vertical tail               -0.002     -0.018      0.033
  Horizontal tail from itself                      -0.088     -0.189      0.104
  Horizontal tail (YDUP) from the flight speed      2.820      2.820      2.820
  Horizontal tail (YDUP) from the controls         -0.592     -0.592     -0.592
  Horizontal tail (YDUP) from WING                 -2.146     -2.362     -2.039
  Horizontal tail (YDUP) from Vertical tail         0.002     -0.033      0.018
  Horizontal tail (YDUP) from itself               -0.083     -0.190      0.122
  Vertical tail from the flight speed               4.994      4.994      4.994
  Vertical tail from the controls                  -2.223     -2.223     -2.223
  Vertical tail from WING                          -0.096     -0.219      0.110
  Vertical tail from Horizontal tail                0.000     -0.001      0.001
  Vertical tail from the bodies                     0.000      0.000      0.001
  Vertical tail from itself                        -2.675     -2.882     -2.552
```

The wing takes 2.1 of the 2.8 degrees that the horizontal tail would have, and
the turned rudder 2.2 of the fin's 5. Each surface's averages add up to
0, since no flow goes through it, and a mirrored half has rows of its own only
where it sees another flow. VS Code has the same as **VOLAR: Show Downwash by
Source**; with `--json` there is a number per vortex
([cli-json.md](cli-json.md#what-a-tails-downwash-comes-from-t3237)), and
`volar compare` puts two such files' averages side by side, to see what moving
the wing or the tail changed.

Two solves a degree apart, with the elevator held, give the downwash slope,
the d(epsilon)/d(alpha) of a tail volume estimate:

```console
$ volar solve bd.avl --alpha 2 --control elevator=0 --elements=normalwash --json --output alpha-2.json
$ volar solve bd.avl --alpha 3 --control elevator=0 --elements=normalwash --json --output alpha-3.json
$ volar compare alpha-3.json alpha-2.json
```

```text
Downwash by source (deg)                      first      second      change
  Horizontal tail from the flight speed     2.99863     1.99959    +0.99904
  Horizontal tail from WING                -2.19758    -1.92311    -0.27447
  Horizontal tail from itself              -0.80082    -0.07611    -0.72471
```

The wing's downwash grows by 0.27 degrees per degree, so the tail keeps 0.73
of the change of its angle, and of its lift slope: its `CL_surface` grows by
0.0538 in this comparison, and by 0.0740 in one of the same tail without the
wing.

## Quiet runs in scripts

`-q` leaves the files' warnings off stderr (suprabad.avl's missing body
file, here), so a script can treat any stderr text as a problem; errors
still print there and set the exit code. The JSON on stdout is the same
with or without it:

```console
$ volar solve suprabad.avl --json -q
$ volar modes plane.avl --json -q
```

## Loads for a structural model

`volar loads` writes the force on every vortex, strip drag polar and body
segment of a solved (or trimmed) run case as CSV, the input of a finite
element model (see [loads.md](loads.md)). `--q` is the dynamic pressure:
in pascals with the geometry in metres the forces are in newtons. Several
run cases go into a folder, one file each:

```console
$ volar loads b737.avl --q 6000 -o b737-loads.csv
$ volar loads vanilla.avl --case all -o loads
loads/vanilla_case1.csv
loads/vanilla_case2.csv
loads/vanilla_case3.csv
loads/vanilla_case4.csv
loads/vanilla_case5.csv
```

`--json` writes the same loads as one JSON object (see
[cli-json.md](cli-json.md)), for a script that reads them without a CSV
parser:

```console
$ volar loads vanilla.avl --case 5 --json -o vanilla-loads.json
```

A beam model has one node per strip, so `--per-strip` sums the loads there:
each `strip` row's `fx,fy,fz` and `mx,my,mz` go to the node at its `x,y,z`.
`--at` puts the nodes on the beam's elastic axis, here 40 % of the chord
behind the leading edge (0.25 without it). The `body` rows after the strips
are forces on the fuselage at their own points, for its nodes or none:

```console
$ volar loads bd.avl --case 1,3 --q 6000 --per-strip --at 0.4 -o beam
beam/bd_case1.csv
beam/bd_case3.csv
```

A wing is sized for a pull-up. `--load-factor 2.5` trims the airplane for one
from level flight, the lift at 2.5 times the weight, at the run case's speed or
at `--velocity`, so no `.run` file needs that lift and that pitch rate:

```console
$ volar loads b737.avl --load-factor 2.5 --q 11875 --per-strip -o pull-up.csv
```

## The flow around the aircraft

`volar survey` prints the velocity at any points off the surfaces, over the
freestream speed, with the flow angles and the pressure coefficient, as the
off-body survey of AVL's `OB` menu does. Here are the downwash along a line
behind the wing, and a plane across the wake:

```console
$ volar survey vanilla.avl --alpha 5 --line=2,0,0.5:6,0,0.5:5
$ volar survey vanilla.avl --alpha 5 --grid=6,-6,-1:6,6,-1:6,6,2:6,-6,2:25:7 --csv -o wake-plane.csv
$ volar survey vanilla.avl --alpha 5 --grid=6,-6,-1:6,6,-1:6,6,2:6,-6,2:25:7 --vtk -o wake-plane.vtk
```

`--grid` takes the four corners of a patch, in order around it, and the number
of points along its two sides. `--points FILE` reads x y z from a file, one point
to a line; the CSV can be read again this way. `--json` gives the points with
the state and the reference values for a script, `--vtk` a file for ParaView:
each patch as a surface, each line joined, the velocity as arrows or colours,
to lay over the wing of `volar pressures --format vtk`. The velocity is that of the air
in axes that do not turn with the aircraft, as in AVL: the survey of a rolling
or pitching run case leaves out the rotation itself.

## Pressures on the real surface

`volar pressures` prints the pressure coefficient on the lower and the upper
surface at every vortex element: half the element's load on either side, and
the pressure from the airfoil's thickness. The points lie on the real airfoil,
with its camber, thickness, twist and dihedral:

```console
$ volar pressures vanilla.avl --alpha 5 -o cp.csv
$ volar pressures vanilla.avl --alpha 5 --format avl -o cpoml.dat
$ volar pressures vanilla.avl --alpha 5 --format vtk -o vanilla-cp.vtk
```

The CSV's rows go with those of `volar loads` (the same surface, strip and
vortex numbers). The second command writes the file of AVL's `CPOM`, digit for
digit. Take care with its last two columns: AVL 3.52 has them swapped, so
that the upper surface of a lifting wing gets the higher pressure. The CSV has
them the right way round.
With `--case all` and a folder after `-o`, `volar pressures` and `volar survey`
write a file for each run case.

The third command writes the two surfaces for ParaView, one quad below and one
above per vortex element with its pressure `cp`, and `side` (0 below, 1 above),
`surface`, `strip` and `vortex` to pick a part by. Each strip has points of its
own, so a narrow gap can show where the dihedral or the twist changes. AVL's
file has a slip here too: the grid of a vertical fin leaves out the tip edge
and has the edge next to the root twice. The VTK file has every edge.

A strip that is flat but for round-off has no pressure from its thickness; AVL
prints random numbers there (three strips on each side of d81's fuselage).

The thickness part is AVL's own estimate: a two-dimensional solution in each
strip, at zero incidence and without compressibility.

## Check a mesh before a CFD run

`volar stl --info --json` prints what the file it wrote holds, so a script
can stop a run before the mesher does. This one stops for what a mesher
would trip over: a surface that was left out, two solids that overlap and
triangles that collapse in the file's single precision. It also stops when
the span is not the one you expect, which is how a forgotten scale shows,
and, given the size of the mesh's cells at the wing, when a wing's thinnest
section is less than 10 of them thick, when a wing's nose has an edge longer than
50 of them or when a body has no edge shorter than 10, so that its nose reaches
the mesh as flat facets. Save it as `check_mesh.py`:

```python
"""volar stl MODEL.avl --info --json | python3 check_mesh.py SPAN [CELL]"""
import json
import sys

mesh = json.load(sys.stdin)
wrong = [f"{s['name']} is left out: {s['reason']}" for s in mesh["skipped"]]
wrong += [f"{a} and {b} overlap" for a, b in mesh["overlaps"]]
wrong += [
    f"{s['name']}: {s['collapsed']} triangles collapse"
    for s in mesh["solids"]
    if s["collapsed"] > 0
]
sides = [y for s in mesh["solids"] for y in s["bounds"]["y"]]
span = max(sides, default=0.0) - min(sides, default=0.0)
if abs(span - float(sys.argv[1])) > 0.01 * float(sys.argv[1]):
    wrong.append(f"the span is {span:.4g}, not {sys.argv[1]}")
if len(sys.argv) > 2:
    cell = float(sys.argv[2])
    thin = [(s["name"], s["thinnest"]) for s in mesh["solids"] if s["thinnest"]]
    wrong += [
        f"{name}: section {t['section']} is only {t['thickness'] / cell:.1f} cells thick"
        for name, t in thin
        if t["thickness"] < 10 * cell
    ]
    for s in mesh["solids"]:
        if s["nose"] and s["nose"]["edge"] > 50 * cell:
            size = f"{s['nose']['edge'] / cell:.0f} cells long"
            wrong.append(f"{s['name']}: an edge at its nose is {size}, give --chord-points more")
        if not s["nose"] and s["edges"][0] > 10 * cell:
            size = f"{s['edges'][0] / cell:.1f} cells long"
            wrong.append(f"{s['name']}: its shortest edge is {size}, give --body-points more")
if wrong:
    sys.exit("\n".join(wrong))
print(f"{mesh['output']}: {len(mesh['solids'])} solids, span {span:.4g}")
```

The model `supra.avl` is drawn in inches and its tails are flat. In metres,
and with a thickness for the tails, it passes with its span of 3.4 m:

```sh
volar stl supra.avl --scale m --flat-thickness 0.09 --info --json | python3 check_mesh.py 3.4
```

```text
supra.stl: 6 solids, span 3.404
```

Without either option the script stops, with exit code 1:

```sh
volar stl supra.avl --info --json | python3 check_mesh.py 3.4
```

```text
Stab is left out: section at line 184: section has no thickness
Fin is left out: section at line 234: section has no thickness
the span is 134, not 3.4
```

A tail that crosses the fin has to be joined with it in a CAD program first,
unless the mesher does it. OpenFOAM's `snappyHexMesh`
[does](stl-export.md#solids-that-cross): for it, take the script's line with
`overlaps` out.

```sh
volar stl plane.avl --flat-thickness 0.12 --info --json | python3 check_mesh.py 15
```

```text
STAB and FIN overlap
```

Supra's tail is 2.3 mm thick at its tips, too thin for cells of 0.3 mm. With
cells of 0.2 mm the mesh passes:

```sh
volar stl supra.avl --scale m --flat-thickness 0.09 --info --json | python3 check_mesh.py 3.4 0.0003
```

```text
Stab: section 6 is only 7.6 cells thick
```

The pod's rings have 24 points unless `--body-points` says otherwise, 8
cells apart at its nose. With 12 of them the file is coarser than the mesh:

```sh
volar stl supra.avl --scale m --flat-thickness 0.09 --body-points 12 --info --json | python3 check_mesh.py 3.4 0.0002
```

```text
Fuse_pod: its shortest edge is 15.2 cells long, give --body-points more
```

The wings have the points of their airfoils unless `--chord-points` says
otherwise. Five of them are too few for any mesh:

```sh
volar stl supra.avl --scale m --flat-thickness 0.09 --chord-points 5 --skip Stab --skip Fin --info --json | python3 check_mesh.py 3.4 0.0002
```

```text
Inner_Wing: an edge at its nose is 192 cells long, give --chord-points more
Outer_Wing: an edge at its nose is 172 cells long, give --chord-points more
Outer_Wing_YDUP: an edge at its nose is 172 cells long, give --chord-points more
```

More points than the airfoil's file has don't make its nose rounder: they lie on
the straight pieces between the file's points.

10 and 50 cells are rules of thumb for this check, not a promise of an accurate
drag: change the numbers to what your mesh needs.

## Where the time goes

`--timing` prints how long each stage of each run case took on stderr
(the setup and the solve at the state, or the whole trim, then the
listings); stdout is unchanged:

```console
$ volar solve test.avl --timing
$ volar solve vanilla.avl --case all --timing
```

## Animate the eigenmodes

`volar modes --animate` writes each mode's motion of one run case (time,
position and angles) as CSV for a viewer, and names the modes.
`--dt-frame` and `--movie-time` are the MODE menu's frame step and length:

```console
$ volar modes plane.avl --animate frames --dt-frame 0.1 --movie-time 5
frames/plane_mode1.csv  short period
frames/plane_mode2.csv  short period
frames/plane_mode3.csv  phugoid
frames/plane_mode4.csv  phugoid
frames/plane_mode5.csv  roll
frames/plane_mode6.csv  Dutch roll
frames/plane_mode7.csv  Dutch roll
frames/plane_mode8.csv  spiral
```

## Full and approximate eigenmodes

`--approximate` takes each run case's dynamics by Etkin's approximate
expressions (decoupled longitudinal and lateral equations, principal
inertias, no apparent mass), as AVL's MODE menu `C` builds them, instead
of the full system of its `N`; comparing the two tables shows how much the
coupling matters, and `--shapes` adds how much and how late each state moves
in each mode. `volar response` takes the first flag too:

```console
$ volar modes plane.avl --table
$ volar modes plane.avl --table --shapes
$ volar modes plane.avl --table --approximate
$ volar response plane.avl --control elevator --step 1 --approximate
```

Which few derivatives set each mode? `--closed-forms` puts the textbook's
formula for every mode under the table, made of a few terms of the same system
(the short period of what the angle of attack and the pitch rate do to each
other, the roll mode of the roll damping alone), and how far off it is:

```console
$ volar modes plane.avl --table --closed-forms
```

On this airplane they are within 0.3 percent, but for two modes. The phugoid's
damping comes out four times too high; the line `with lag` below it is right to
0.2 percent ([why](dynamics.md#the-phugoid-in-closed-form)). The Dutch roll is 12
percent off, since the airplane also rolls in it, which the line `with roll`
counts, to 0.3 percent ([how](dynamics.md#the-dutch-roll-in-closed-form)). Where
the formulas are of little use, as in a steep turn, a line below them says so.

Ballast changes the modes too. With `--json`, `--mass-sensitivities` says by how
much each eigenvalue moves per unit of the mass and of each inertia:

```console
$ volar modes plane.avl --json --mass-sensitivities -o plane-ballast.json
```

And a stick rap, one way for half a second and then the other, shakes the
short period and hardly the phugoid; `--dt` sets the time step:

```console
$ volar response plane.avl --control elevator --step 1 --doublet 0.5 --dt 0.05 --time 3
```

A root locus over the speed keeps the case's air density, so the lift is the
weight at one speed only. With `--level` the air gets thinner as the speed
grows, as on a climb, so that the lift stays the weight:

```console
$ volar locus plane.avl --speed 50:75:6
$ volar locus plane.avl --speed 50:75:6 --level --mass-file plane.mass
```

In the first table this airplane's phugoid grows at 50 and 55 feet per second, where
the lift is less than the weight. In the second it dies out at every speed.

## How far a derivative may be off

A vortex-lattice derivative is a few percent off the real one, a damping
derivative often more. `--margins FROM,TO` scales each of the 36 force and
moment derivatives of a case alone, from the first factor to the second, and
lists where a mode first crosses neutral stability, and which one: `1,0` as they shrink to
nothing, `1,3` as they grow.

```console
$ volar modes plane.avl --table --margins 1,0
```

On this airplane the phugoid turns unstable once `Cm_q`, the pitch damping, is
down to 0.698 of its value, and the spiral, unstable as it is, turns stable
with `Cl_r` or `Cn_v` at 0.714 of theirs (with `1,3`, with `Cl_v` or `Cn_r` at
1.4 times).
The last four rows are the mass and the inertias `Ixx`, `Iyy` and `Izz` in the
same way: with `1,3` plane's phugoid turns unstable at 1.6 times its mass or its
`Iyy`, and that of bd in its turn at 50 degrees of bank (`--case 6`) with 4 percent
more mass. A row that says `untracked` ends at a scale where a slow mode
falls below the size that AVL's MODE lists and stays there. With `--json` the
same numbers are the case's `margins`.

## The derivatives, loads or pressures at a lift

The commands that print something of a run case take `volar trim`'s targets, so
no `.run` file needs a change: `--cl` finds the angle of attack for a lift
coefficient, `--velocity` that of level flight at a speed, `--load-factor` that
of a pull-up at so many times the weight, and `--cm-zero`, `--roll-zero` and
`--yaw-zero` the deflection of a control without that moment.

```console
$ volar derivs plane.avl --cl 0.6 --cm-zero elevator
$ volar pressures plane.avl --cl 0.6 --cm-zero elevator -o plane-cp.csv
```

`hinge`, `shear`, `loads`, `survey` and `grid` take them too; a grid starts its
states from the trimmed one.

## Replay an AVL session without AVL

`volar replay` feeds a file of AVL keystrokes (what one types after
`avl plane`) through VOLAR's replays of the OPER and MODE menus and prints
their text. Here `plane-xfail.keys` (from `tests/data/operxfail`; the test
copies it beside the samples) asks OPER for a CL the wing can't reach,
then for two that it can (`--progress` counts the lines of a long session on
stderr as they are read):

```console
$ volar replay plane.avl plane-xfail.keys
```

`--dir` names the files the menus save and read (OPER's `S`, `F`, `W`
and listings to files, MODE's `D`, `W` and `S`) from a folder instead of the current one, and `--check LOG`
compares the text with AVL's own terminal log of the same keystrokes,
byte for byte from its first top-level prompt, naming the first line that
differs (exit code 1). Round-off lines of a flow solution or eigenmodes
can differ in their last digits; the menus' own text matches:

```console
$ volar replay plane.avl plane-xfail.keys --dir session
```

Two options let `--check` look past what is not the menus' text.
`--round-off` lets a line differ in numbers that are round-off (below
1e-9 on both sides, one unit in AVL's last printed digit, or 15-digit
numbers within 1e-12 relative), such as a trim's steps; the words, the
line lengths and every other number stay exact. `--skip-mode-shapes`
leaves out the numbers of MODE's four eigenvector lines after each
`mode N:` line, since an eigenvector's scale and sign are not unique; the
eigenvalue lines stay exact, so two real modes listed in the other order
still differ. Here `plane-w.keys` and `plane-w.log` (from
`tests/data/modew`) are MODE's `N` and `W` with AVL's log; with both
options the check reports how many numbers it let through:

```console
$ volar replay plane.avl plane-w.keys --dir eig --check plane-w.log --round-off --skip-mode-shapes
```

`--start-up` prints first what AVL itself prints before its first prompt
when it is started on the file: its banner, each surface, body, shape file
and polar as it reads the `.avl` file, with its complaints about lines it
skips, the counts, the mass summary, the run cases and the top-level menu.
With it `--check` compares AVL's log from its first line. A name without
`.avl` is tried with it, and AVL's message about that is there too. Where
AVL stops at a limit of its arrays that VOLAR does not have, or writes past
them, the command stops with exit code 2 and says so:

```console
$ volar replay plane plane-xfail.keys --dir session --start-up
```

## VOLAR's own switches: alpha-dot and rate terms

VOLAR adds two switches to OPER's `O` menu, both off by default so the
menus print AVL's text: `AD` makes `ST` end with the alpha-dot
and beta-dot derivatives from the lagged wake (CL, CY, CD, Cl', Cm, Cn'
per alpha-dot Cref/2V and per beta-dot Bref/2V), and `RT` makes MODE's `N` and `C` (and `S` and `SC`, which print the matrices) build the system
with the alpha-dot and beta-dot terms (one VOLAR line before the listing
says so). A third switch, `LA`, makes both measure the wake lag along
the freestream instead of x (as `--lag along` below does; the block's
heading and MODE's VOLAR line then say so). A fourth item, `LP`, takes
named lag pairs, as `--lag-pairs` does (`lp Wing:Stab,Wing:Fin` on b737,
whose surfaces share one component; `lp` alone clears them; an unknown
name says so and keeps the old pairs). A fifth, `PO`, takes the section polars
of `NAME.polars` beside the model into the forces of `X`, `XX` and MODE, as
`volar solve --polars` and `volar modes --polars` do, also with `V` off; without
such a file a VOLAR line says so. The `O` menu lists a switch
only while it is on. These
keystrokes (`tests/data/polars/plane-switches.keys`) turn both on, solve,
print `ST` and the eigenmodes:

```text
oper
o
ad
rt

x
st


mode
n

quit
```

```console
$ volar replay plane.avl plane-switches.keys
```

`--polars` has the fifth on before the first keystroke, with the polars of the
file it names, so that recorded keystrokes run with section polars as they are:

```console
$ volar replay test-polars.avl plane-switches.keys --polars stall.polars
```

With `LA` on as well (`tests/data/polars/plane-switches-la.keys`), the
block's heading and MODE's VOLAR line say the lags are along the
freestream:

```text
oper
o
ad
rt
la

x
st


mode
n

quit
```

```console
$ volar replay plane.avl plane-switches-la.keys
```

The same numbers from the command line: `volar derivs --alpha-dot`
appends the block to each ST listing, and `volar modes --rate-terms`
lists the eigenvalues of the system with the rate terms (with
`--approximate`, MODE's `C`; the JSON says `"rate_terms": true`):

```console
$ volar derivs plane.avl --alpha-dot
$ volar modes plane.avl --rate-terms
$ volar modes plane.avl --rate-terms --approximate --table
```

The lag is measured in x, as in Etkin's tail-lag model; `--lag along`
measures it along the freestream at the case's alpha and beta instead
(the block's heading then says so); `volar modes --rate-terms --lag along`
builds the systems from those terms (the JSON says `"lag": "along"`):

```console
$ volar derivs plane.avl --alpha-dot --lag along
$ volar modes plane.avl --rate-terms --lag along
```

A surface lags only behind surfaces of other components, so b737, whose
surfaces all sit in COMPONENT 1, gets no alpha-dot terms. `--lag-pairs`
names the pairs instead (UPSTREAM:DOWNSTREAM surface names, each with its
YDUPLICATE image; the block's heading then says so, and the modes' JSON
says `"lag": "pairs"`); naming the pairs the component rule finds changes
nothing:

```console
$ volar derivs b737.avl --alpha-dot --lag-pairs Wing:Stab,Wing:Fin
$ volar modes b737.avl --rate-terms --lag-pairs Wing:Stab,Wing:Fin --table
```

## Grids of states

`volar grid` solves every combination of the `--vary` values about a run
case's state (trimmed first when the case needs it) and writes one CSV
row per state: the inputs (angles in radians), the forces and moments and
the Trefftz-plane values (see [sweeps.md](sweeps.md)). The first `--vary`
changes slowest. A carpet of alpha by elevator, a Mach sweep with the
stability derivatives, and the same carpet on the fast path (one setup,
batched solves, equal to round-off):

```console
$ volar grid plane.avl --vary alpha=-2:8:6 --vary elevator=-5:5:3 -o carpet.csv
$ volar grid vanilla.avl --vary mach=0:0.6:4 --derivatives -o mach.csv
$ volar grid plane.avl --vary alpha=-2:8:6 --vary elevator=-5:5:3 --fast -o carpet-fast.csv
```

The rotation rate's components `wx`, `wy`, `wz` (geometry axes, per unit
speed and length) are axes too, `--design` sets design variables for
every state, `--json` prints one object (see [cli-json.md](cli-json.md)),
`--timing` reports on stderr how many factorized setups the grid took,
and `--states` solves a saved table's states again:

```console
$ volar grid plane.avl --vary alpha=0:4:3 --vary wy=-0.02:0.02:3 -o pitch.csv
$ volar grid testdes.avl --vary alpha=0:4:3 --design Des2=3 -o designs.csv
$ volar grid plane.avl --vary alpha=0:4:3 --json -o carpet.json
$ volar grid vanilla.avl --vary mach=0:0.6:4 --vary xref=0:1:2 --fast --timing
$ volar grid plane.avl --states pitch.csv --derivatives -o pitch-derivatives.csv
```

`volar sweep --summary` reads a grid's CSV as it does a sweep's. The range of
every column of the carpet, then for each angle of attack (radians in the
table) the row with the least drag:

```console
$ volar sweep --summary carpet.csv
$ volar sweep --summary carpet.csv --best CD --per alpha
```

`--greatest` looks for the largest value instead, here of the span efficiency:

```console
$ volar sweep --summary carpet.csv --best e --greatest
```

The table's `Cl` and `Cn` have the opposite sign of those that AVL prints.
`--printed-moments` adds AVL's own, in body and in stability axes:

```console
$ volar grid plane.avl --vary beta=0:10:3 --printed-moments -o sideslip.csv
```

## The trimmed drag polar

`volar sweep` runs a sweep file (see [sweep.md](sweep.md)). This one asks
for the drag of an airplane that flies in balance at each lift
coefficient: run case 1 of plane.run trims alpha to a CL, and the
controls to zero moments, so sweeping `CL` trims all of them again at
every point:

```toml
# The trimmed drag polar of plane.avl: run case 1 trims alpha to CL and the
# controls to zero moments, at each CL below.
[sweep]
model = "plane.avl"
case = 1

[[parameter]]
path = "CL"
start = 0.1
stop = 1
count = 10

[output]
columns = ["CL", "CD", "CDff", "e"]
```

`--dry-run` prints the points without solving. The CSV holds the target,
the forces, the Newton steps, then the angle of attack and each control's
deflection that balance the airplane there; `--summary` gives each
column's range:

```console
$ volar sweep trimmed-polar.toml --dry-run
$ volar sweep trimmed-polar.toml -o trimmed-polar.csv
$ volar sweep --summary trimmed-polar.csv
```

A second parameter gives one polar for each of its values. This sweep
trims the Supra sailplane at every flap setting and every CL (20 points,
the first parameter changing slowest):

```toml
# Trimmed drag polars of the Supra sailplane at four flap settings: run case
# 2 trims alpha to CL and the controls to zero moments, at each CL below.
[sweep]
model = "supra.avl"
case = 2

[[parameter]]
path = "flap"
values = [-3, 0, 3, 6]

[[parameter]]
path = "CL"
values = [0.2, 0.4, 0.6, 0.8, 1]

[output]
columns = ["CL", "CD", "CDff", "e"]
```

```console
$ volar sweep flap-polars.toml -o flap-polars.csv
```

For each CL, the row with the least `CD` shows which setting to fly:

```console
$ volar sweep --summary flap-polars.csv --best CD --per CL
```

The flap goes down as the lift goes up:

| CL | Best flap (degrees) | CD there | CD with the flap at 0 |
|----|---------------------|----------|-----------------------|
| 0.2 | -3 | 0.015733 | 0.015764 |
| 0.4 | 0 | 0.017920 | 0.017920 |
| 0.6 | 0 | 0.021572 | 0.021572 |
| 0.8 | 3 | 0.026699 | 0.026724 |
| 1 | 6 | 0.033307 | 0.033372 |

The settings are 3 degrees apart. `--between` puts a parabola through the best
row and the two beside it and says where that is least:

```console
$ volar sweep --summary flap-polars.csv --best CD --per CL --between
```

It gives -1.17, 1.14 and 3.74 degrees at the three lift coefficients in the
middle, and a sweep in steps of 0.05 degrees finds the least drag at -1.15, 1.15
and 3.75. At CL 0.2 and 1 the best setting is an end of the sweep, and a note
says so.

`--where` looks only at the rows that fit a condition. Here that leaves the lift
coefficient as the one parameter that varies, so `--between` can say at which one
the airplane without flap needs no elevator:

```console
$ volar sweep --summary flap-polars.csv --where "flap=0" --first "trim(elevator)=0" --between
```

It gives 0.42, and a sweep in steps of 0.005 gives 0.43.

These differences are induced drag only: supra.run's `CDo` is the same at
every point, so the sections' own drag, which a flap also changes, is not
in them. The next section shows how to add it to a solve.

## Which dimensions cut the trimmed drag

`sensitivities` in a sweep file asks how each output changes with a
dimension of the model. When the run case trims, as here, the airplane is
balanced again after each small change, so the numbers are those of an
airplane that still flies level at the same `CL`. This sweep asks about
the Supra's wing tip chord, how far aft the tail sits, and the tail's
angle:

```toml
# Which dimensions of the Supra sailplane cut its trimmed drag: run case 2
# trims alpha to CL and the controls to zero moments, at each CL below and
# again for a small change of each dimension.
[sweep]
model = "supra.avl"
case = 2

[[parameter]]
path = "CL"
values = [0.4, 0.7, 1]

[output]
columns = ["CL", "CD"]
sensitivities = ["Outer Wing.section5.chord", "Stab.translate_x", "Stab.angle"]
```

```console
$ volar sweep drag-dimensions.toml -o drag-dimensions.csv
```

The column `d(CD)/d(Stab.translate_x)` is the change of `CD` for one unit
more of the tail's x position, in the units of the `.avl` file (inches
and degrees here). In millionths of `CD`:

| CL | Tip chord, per inch | Tail further aft, per inch | Tail angle, per degree |
|----|---------------------|----------------------------|------------------------|
| 0.4 | -2.140 | -0.091 | 0.010 |
| 0.7 | -5.252 | -0.547 | -0.025 |
| 1 | -11.013 | -2.885 | -0.042 |

A negative number means that more of the dimension cuts the drag. The tip
chord does most, and more so at high lift. The tail angle does almost
nothing: `d(trim(elevator))/d(Stab.angle)` is about -1.01, so the elevator
gives back each degree that the tail gains.

The numbers are slopes, so they rank small changes. Check a large change
by editing the model and trimming it. At `CL` 1 the slope promises 29
millionths for a tail 10 inches further aft, and the edited airplane saves
18. For one inch more tip chord it promises 11, and the edited airplane
saves 13.

They also leave out two things. The
sections' own drag is supra.run's fixed `CDo`, so the friction of the added
wing area is not counted. `CL` and `CD` keep the reference area `Sref`
of the file, so the lift force stays the same while the wing grows.

To see how exact the numbers are, `--sensitivities` prints each one with an
error bound. It uses the run case as supra.run has it, without the sweep:

```console
$ volar sweep drag-dimensions.toml --sensitivities Stab.translate_x,Stab.angle
```

## Find the dimensions that matter most

When you don't know which dimension to ask about, `--sensitivities shape`
takes every number of the model that changes the airplane's shape (`all`
takes the reference area and the vortex spacings too), `--sort CD` puts first the one whose value,
changed by the same fraction, changes `CD` most, and `--top 5` keeps five
rows. This sweep file is about the wing's span, but only its model and run
case count here:

```toml
# The Bubble Dancer's trimmed drag against the span of its wing: run case 1
# trims alpha to CL 0.7 and the controls to zero moments at each point.
[sweep]
model = "bd.avl"
case = 1

[[parameter]]
path = "WING.scale_y"
values = [0.99, 1, 1.01, 1.05, 1.1]

[output]
columns = ["CL", "CD"]
```

```console
$ volar sweep wing-span.toml --sensitivities shape --sort CD --top 5 --columns CD -o strongest.csv
```

With each row's `d(CD)` times one percent of its `value`, in millionths of
`CD`:

| Path | Value | One percent more changes CD by |
|------|-------|--------------------------------|
| `WING.scale_y` | 1 | -223.9 |
| `WING.section6.yle` | 58.3 | -168.9 |
| `WING.section5.yle` | 57.64 | -26.5 |
| `WING.section4.yle` | 55.75 | -14.6 |
| `WING.section3.yle` | 41.66 | -12.2 |

They all say the same thing: a wider wing has less induced drag. The next
step is a sweep over the strongest one, to see how far the slope holds:

```console
$ volar sweep wing-span.toml -o wing-span.csv
```

| Span scale | CD | Change, millionths | The slope's promise |
|------------|----|--------------------|---------------------|
| 0.99 | 0.028540 | 227.3 | 223.9 |
| 1 | 0.028312 | 0.0 | 0.0 |
| 1.01 | 0.028092 | -220.6 | -223.9 |
| 1.05 | 0.027271 | -1040.9 | -1119.5 |
| 1.1 | 0.026369 | -1943.1 | -2239.0 |

One percent of span does what the slope says to within 2 percent. Ten percent
gives 87 percent of it, because each further inch helps less. The two rows
beside 1 give the slope back: half their difference is 223.9 too.

## Which of those numbers does the mesh decide?

A sensitivity has an error bound, but the bound only says how well it was worked
out on the mesh of the file. `--doubled` works each one out a second time with
twice the vortices along the chord and twice the strips, and so shows which
numbers belong to the airplane and which to its mesh. For the chords of the
Bubble Dancer's wing and its two strongest dimensions, with the sweep file
above:

```sh
volar sweep wing-span.toml --sensitivities WING.section1.chord,WING.section2.chord,WING.section3.chord,WING.section4.chord,WING.section5.chord,WING.section6.chord,WING.section6.yle,WING.scale_y --doubled --columns CD --json | python3 mesh_decides.py
```

`mesh_decides.py` holds the two numbers against each other:

```python
"""The JSON of `volar sweep --sensitivities ... --doubled --json` on stdin."""
import json
import sys

for path in json.load(sys.stdin)["paths"]:
    for output, own in path["derivatives"].items():
        twice = path["doubled"]["derivatives"][output]
        apart = abs(twice - own) / (max(abs(own), abs(twice)) or 1)
        if own * twice < 0:
            verdict = "the sign is the mesh's"
        elif apart > 0.1:
            verdict = f"{100 * apart:.0f} % apart"
        else:
            verdict = "holds"
        print(f"{path['path']:<20} {output}  {1e6 * own:8.2f}  {1e6 * twice:8.2f}  {verdict}")
```

It prints both in millionths of `CD` for one unit more of the dimension, on the
file's mesh first:

```text
WING.section1.chord  CD      8.37     -1.45  the sign is the mesh's
WING.section2.chord  CD     21.60     10.37  52 % apart
WING.section3.chord  CD    -67.98    -59.57  12 % apart
WING.section4.chord  CD      8.63     17.88  52 % apart
WING.section5.chord  CD      1.79      6.39  72 % apart
WING.section6.chord  CD     -5.86     -3.38  42 % apart
WING.section6.yle    CD   -289.67   -319.26  holds
WING.scale_y         CD  -22390.43  -22474.29  holds
```

The span's numbers hold. The chords' do not: with 6 vortices along the chord
and 30 strips a wing, an inch more chord at the root seems to add drag, and with
twice as many it seems to save some. So don't pick a chord by these numbers.
Raise `Nchordwise` and `Nspanwise` in the `.avl` file first, until the two
columns agree. A small number is the first to go wrong, because it is what is
left of larger ones that cancel. `--sensitivities shape --doubled` checks every
dimension like this, and takes about half a minute here.

For the first look you don't need the script. Without `--json` the command
prints both columns as a table, and counts on stderr:

```text
volar sweep: note: at twice the vortex counts 1 of 8 numbers changes sign and 5 more move by over a tenth; those are the mesh's more than the airplane's
```

## How much twist should the wing tips have?

The `DESIGN` lines of a model name the angles that are open to change.
In supra.avl they are one design variable, `twist`, which turns the four
outboard sections of the outer wing (`volar check supra.avl --designs` lists
them). A `--vary` of `volar grid` tries values of it at the angles and
controls of a run case:

```console
$ volar grid supra.avl --case 3 --vary twist=-3:3:7 -o tip-twist-grid.csv
```

Look at `e` there, not at `CDff`. As the command notes, alpha stays the same,
so each degree of twist also adds lift: `CL` goes from 0.279 to 0.421. The
least `CDff` is at -3 degrees, and only because the wing lifts least there. To
compare twists at the same lift, let the run case trim at each of them. A sweep
file does that, for several lift coefficients:

```toml
# The Supra's induced drag against the twist of its outer wing, by the
# model's design variable `twist` (degrees), trimmed at three CL.
[sweep]
model = "supra.avl"
case = 2

[[parameter]]
path = "twist"
values = [-3, -2, -1, 0, 1, 2, 3]

[[parameter]]
path = "CL"
values = [0.3, 0.7, 1.1]

[output]
columns = ["CDff", "e"]
```

```console
$ volar sweep tip-twist.toml -o tip-twist.csv
```

The induced drag against that of the wing as it is, in percent:

| Twist, degrees | CL 0.3 | CL 0.7 | CL 1.1 |
|----------------|--------|--------|--------|
| -3 | 26.0 | 3.9 | 1.2 |
| -2 | 11.9 | 1.6 | 0.4 |
| -1 | 3.2 | 0.3 | 0.0 |
| 0 | 0.0 | 0.0 | 0.0 |
| 1 | 2.2 | 0.7 | 0.4 |
| 2 | 9.9 | 2.4 | 1.2 |
| 3 | 22.9 | 5.1 | 2.4 |

```console
$ volar sweep --summary tip-twist.csv --best CDff --per CL --between
```

This puts the least drag at 0.09, -0.20 and -0.53 degrees of twist: the wing is
already right to about half a degree at every speed. Twist matters most when
the wing flies fast, at a low `CL`: the load that it moves along the span is
the same at any lift, and so a larger part of a small one.

A design variable is AVL's straight-line answer: the angles add a slope times
their value. To build the twist into the wing, sweep the angles
themselves. Here `[[derived]]` gives the other three sections the first one's:

```toml
# The same twist built into the wing: the angles of the outer wing's four
# outboard sections, -0.5 degrees in the file, turned together.
[sweep]
model = "supra.avl"
case = 2

[[parameter]]
path = "Outer Wing.section2.ainc"
values = [-3.5, -2.5, -1.5, -0.5, 0.5, 1.5, 2.5]

[[parameter]]
path = "CL"
values = [0.3, 0.7, 1.1]

[[derived]]
path = "Outer Wing.section3.ainc"
expr = "Outer Wing.section2.ainc"

[[derived]]
path = "Outer Wing.section4.ainc"
expr = "Outer Wing.section2.ainc"

[[derived]]
path = "Outer Wing.section5.ainc"
expr = "Outer Wing.section2.ainc"

[output]
columns = ["CDff", "e"]
```

```console
$ volar sweep tip-angles.toml -o tip-angles.csv
```

The two agree to within 0.3 percent of the induced drag up to 3 degrees. Use
the design variable to look around, for it is quicker, and the angles for a
large twist, for a dimension that is no angle, and for the last check.

## What does the twist spare the spar?

Tips that lift less cost some induced drag, but they also take load off the
outer wing, and the spar is made for the hardest pull-up. A `load_factor` flies
every point of a sweep in one, and the columns `bending(SURFACE)` and
`shear(SURFACE)` say what each surface carries there:

```toml
# What the twist of the Supra's outer wing costs and spares the spar: a pull-up
# at 7 g from its fastest run case (17.3 m/s, where that is a CL of 0.7).
[sweep]
model = "supra.avl"
case = 5
load_factor = 7

[[parameter]]
path = "twist"
values = [-3, -2, -1, 0, 1, 2, 3]

[output]
columns = ["CL", "CDff", "bending(Inner Wing)", "bending(Outer Wing)", "shear(Outer Wing)"]
```

```console
$ volar sweep tip-bending.toml -o tip-bending.csv
```

The columns are over the dynamic pressure and the reference lengths, as
`volar shear` lists them. In the run case's 1.225 kg/m^3 at 17.3252 m/s, over
1034 square inches and a span of 133.86 inches, a `bending` of 1 is
417.0 N m and a `shear` of 1 is 122.6 N.

The Supra's wing is two surfaces. `bending(Outer Wing)` is the moment at the
joint between its panels, 31.5 inches from the center, where the outer panel is
plugged on. At the center the spar carries the inner panel's own moment and what
the joint hands over: the outer panel's moment, and its shear times those
31.5 inches. In the table's numbers that is
`bending(Inner Wing) + bending(Outer Wing) + shear(Outer Wing) * 31.5 / 133.86`.
For one state `volar shear supra.avl --case 5 --load-factor 7` says it in a note.

| Twist, degrees | At the joint, N m | Change, % | At the center, N m | Change, % | Induced drag, % |
|----------------|-------------------|-----------|--------------------|-----------|-----------------|
| -3 | 5.47 | -17.9 | 28.1 | -6.8 | 4.5 |
| -2 | 5.86 | -11.9 | 28.8 | -4.5 | 2.1 |
| -1 | 6.26 | -6.0 | 29.5 | -2.3 | 0.6 |
| 0 | 6.65 | 0.0 | 30.2 | 0.0 | 0.0 |
| 1 | 7.05 | 6.0 | 30.9 | 2.3 | 0.4 |
| 2 | 7.45 | 11.9 | 31.6 | 4.5 | 1.7 |
| 3 | 7.85 | 17.9 | 32.2 | 6.8 | 3.9 |

Every degree of washout takes the same load off, 6 percent at the joint, while
its drag grows with the square of the twist. So the first degree is the
cheapest: it costs 0.6 percent of the induced drag in the pull-up. But the
airplane pays for it at every speed, and most in fast flight, where the table of
the recipe above has 3.2 percent for it at a `CL` of 0.3.

The moments are those of the air's load alone. The wing's own weight pulls the
other way in a pull-up, so the spar carries somewhat less.

## How tall must the fin be?

An airplane turns its nose into the wind when `Cnb`, the yawing moment by
sideslip, is positive. [Which surface makes the airplane
stable?](#which-surface-makes-the-airplane-stable) says that on b737.avl only
the fin works for it. So how much of the fin is needed? This sweep stretches
the fin's height, 25 feet in the file, and keeps its chords:

```toml
# How the height of the fin changes the directional stability of the b737:
# Cnb of the whole airplane, and what the fin adds to it.
[sweep]
model = "b737.avl"

[[parameter]]
path = "Fin.scale_z"
start = 0.4
stop = 1.4
step = 0.1

[output]
columns = ["Cnb", "Cnb(Fin)"]
```

```console
$ volar sweep fin-height.toml -o fin-height.csv
```

`Cnb(Fin)` is the fin's part, and the difference is what everything else
takes away:

| Scale | Height (feet) | Cnb | From the fin | From the rest |
|-------|---------------|-----|--------------|---------------|
| 0.4 | 10 | -0.0418 | 0.0767 | -0.1185 |
| 0.6 | 15 | 0.0363 | 0.1609 | -0.1245 |
| 0.8 | 20 | 0.1332 | 0.2629 | -0.1297 |
| 1.0 | 25 | 0.2430 | 0.3768 | -0.1338 |
| 1.2 | 30 | 0.3620 | 0.4991 | -0.1372 |
| 1.4 | 35 | 0.4879 | 0.6277 | -0.1399 |

The rest hardly changes, but the fin gains more than its area: 1.4 times the
height, and so the area, gives 1.67 times the moment, because a more
slender fin has more lift for each square foot.

`--first` with `--between` finds the height for a wanted value on a straight
line between two rows. Here is where the airplane is no longer stable, and
where `Cnb` is 0.2:

```console
$ volar sweep --summary fin-height.csv --first Cnb=0 --between
$ volar sweep --summary fin-height.csv --first Cnb=0.2 --between
```

The first gives a scale of 0.513, a fin of 12.8 feet, and the second 0.924, one
of 23.1 feet. The curve bends a little between the rows: the model with the
second scale typed in has a `Cnb` of 0.1998. A smaller `step` comes closer.

The fin's drag and its weight are not in these numbers. `Cnr`, the damping of
the yaw, and `Cnd(rudder)`, the rudder's power, can be columns too. The
wanted `Cnb` depends on the airplane: `volar modes --table --levels` says
whether its Dutch roll is good enough ([dynamics.md](dynamics.md)).

## How far aft can the center of gravity go?

Behind the neutral point an airplane no longer turns its nose back after a
gust. `volar derivs` prints that place, and `volar locus --cg --crossings`
finds the center of gravity at which one of the airplane's motions starts to
grow:

```console
$ volar derivs b737.avl
$ volar locus b737.avl --cg 64:72:5 --crossings
```

The first says

```text
 Neutral point  Xnp =  68.108782
```

and the second, under its table of the modes at 64, 66, 68, 70 and 72 feet,

```text
# the phugoid turns unstable at X_cg 6.809370e1, omega 0.000000e0
```

with a line for each place where an oscillation parts into two motions without a
swing, or two such motions join into one ([dynamics.md](dynamics.md)).

An `omega` of zero is a motion without a swing: the nose leaves its place, and
nothing brings it back. The center of gravity of the .run file is at 65.27
feet, so it can go aft by 2.83 feet, a quarter of the 11 feet of `Cref`.

The two places are 0.015 feet apart because they belong to two airplanes.
`volar derivs` takes the one trimmed at 65.27 feet. `volar locus` trims it
again at each place: with the weight further aft the tail pushes down less,
so the angle of attack and the elevator are others. With the weight at the
place found, `volar derivs` says 68.0937 as well:

```console
$ volar derivs b737.avl --cg 68.0937
```

This is the last place where the airplane is stable at all, not one to fly at.
How far ahead of it to stay is usually given as the static margin, the distance
over the chord `Cref`. This sweep has it as a column:

```toml
# The static margin of the b737 over the place of its center of gravity.
[sweep]
model = "b737.avl"

[[parameter]]
path = "X_cg"
start = 64
stop = 69
step = 1

[output]
columns = ["static_margin", "Cma"]
```

```console
$ volar sweep static-margin.toml -o static-margin.csv
$ volar sweep --summary static-margin.csv --first static_margin=0.1 --between
```

The answer is 67.00 feet: 10 % of 11 feet ahead of the neutral point.

For one margin no sweep is needed: `volar trim` and `volar derivs` put the
weight there themselves, for the trim of each run case, and say where it is.

```console
$ volar trim b737.avl --static-margin=10
$ volar derivs b737.avl --static-margin=10
```

```text
volar trim: note: run case 1 of b737.avl: a static margin of 10 % is at X_cg = 66.9993263757176
```

`volar modes --table --levels` with `--cg` ahead of it says how well the
airplane flies there ([dynamics.md](dynamics.md)).

## How far forward can the center of gravity go?

The further forward the weight is, the more elevator the airplane needs, and
most of all in a pull-up. At n times the weight (n g) the lift coefficient is n
times that of level flight, and the nose turns up at the rate (n - 1) g / V, in
AVL's numbers qc/2V = (n - 1) g Cref / (2 V^2). For the b737's run case, with
250 m/s and a `Cref` of 11 feet (3.353 m), that is 0.0002631 at 2 g. This sweep
trims both, level flight and the pull-up, at each place of the weight:

```toml
# The b737's elevator in level flight (1 g) and in a pull-up at 2 g, over the
# place of its center of gravity: each place has a row of both.
[sweep]
model = "b737.avl"
sampling = "zip"

[[parameter]]
path = "X_cg"
values = [62, 62, 64, 64, 66, 66, 68, 68, 70, 70]

[[parameter]]
path = "CL"
values = [0.5444, 1.0888, 0.5444, 1.0888, 0.5444, 1.0888, 0.5444, 1.0888, 0.5444, 1.0888]

[[parameter]]
path = "qc2V"
values = [0, 2.631e-4, 0, 2.631e-4, 0, 2.631e-4, 0, 2.631e-4, 0, 2.631e-4]

[output]
columns = ["Cma", "Cmd(elevator)", "per_g(elevator)", "maneuver_margin"]
```

```console
$ volar sweep maneuver.toml -o maneuver.csv
```

The elevator, in degrees, from the column `trim(elevator)`:

| `X_cg` | at 1 g | at 2 g | for the g more |
|---|---|---|---|
| 62 | -1.49 | -6.51 | -5.01 |
| 64 | -0.03 | -3.53 | -3.50 |
| 66 | 1.43 | -0.57 | -2.00 |
| 68 | 2.89 | 2.38 | -0.51 |
| 70 | 4.35 | 5.33 | 0.98 |

The forward end is where the elevator reaches its stop. If it may go up to 5
degrees (-5) in this pull-up:

```console
$ volar sweep --summary maneuver.csv --where "qc2V=0.0002631" --first "trim(elevator)=-5" --between
```

The weight must stay behind 63.01 feet. `volar trim --load-factor` works out the
lift and the pitch rate itself, for one place and one load:

```console
$ volar trim b737.avl --cg 63.01 --load-factor 2
```

A lattice doesn't stall, so ask too
whether the wing and the tail carry such a lift at all: at 2 g the `CL` is 1.09,
at Mach 0.7.

The last column of the table goes through zero at 68.68 feet. That is the
maneuver point, where a pull-up needs no elevator at all. It lies 0.59 feet
behind the place where the airplane stops being stable, 68.09 feet
([above](#how-far-aft-can-the-center-of-gravity-go)), because the turning tail
damps the pull-up. Between the two the pilot still pulls to turn the nose up,
but the airplane doesn't hold its speed by itself.

For one place of the weight the derivatives of its trim say both, without a
sweep:

```console
$ volar derivs b737.avl --cg 66 --per-g
```

```text
  one control degrees per g   alpha per g
  slat             -90.6152        3.3879
  flap               3.8715        3.1328
  elevator          -1.8454        4.4467

  Maneuver point 68.525309, 22.96 % of Cref behind the center of gravity: there a pull-up
  needs no deflection
```

That is the slope at 1 g. The elevator's step to 2 g, -2.00 degrees in the table,
is a little more, because `Cma` grows with the angle of attack.

In the sweep above the columns `per_g(elevator)` and `maneuver_margin` have
these numbers at each row. So its rows at 1 g alone give the maneuver point
too, where the margin is zero:

```console
$ volar sweep --summary maneuver.csv --where "qc2V=0" --first "maneuver_margin=0" --between
```

That is 68.51 feet, and the rows at 2 g give 68.85 feet. The 68.68 feet of the
table, for the step from one to the other, lie between the two.

## How much damping can the airplane lose?

A smaller tail, or one in the wake of the wing, damps the airplane's turning
less. The columns `margin(Cm_q)` and `margin(Cn_r)` say how much of the damping of
the pitch rate and of the yaw rate must stay so that no motion of the
airplane grows: 0.5 means that it can lose half, and a number next to 1 hardly
any. This sweep has them over the place of the center of gravity, in the inches
of `bd.avl`:

```toml
# The pitch and yaw damping that bd can lose over the place of its center of gravity.
[sweep]
model = "bd.avl"

[[parameter]]
path = "X_cg"
start = 2
stop = 4.5
step = 0.25

[output]
columns = ["static_margin", "margin(Cm_q)", "margin(Cn_r)"]
```

```console
$ volar sweep damping-margin.toml -o damping-margin.csv
$ volar sweep --summary damping-margin.csv --first "margin(Cm_q)=0.5" --between
```

The answer is 3.56 inches: ahead of it more than half of the pitch damping must
stay, behind it less. At 2 inches 0.64 of it is needed and at 4.5 inches 0.30.
That may surprise, for the airplane is steadier with its weight forward: its static
margin is 0.30 at 2 inches and 0.05 at 4.5. What starts to grow is a slow
swing, not the nose leaving its place, and that swing needs the more damping the
stronger the tail holds the nose.

The yaw damping hardly depends on the place: 0.49 of it is needed at 2 inches and
0.45 at 4.5.

`volar modes` gives the same number at one place, for this and the other 34
derivatives, with the frequency of the motion that starts to grow (zero: a
motion without a swing):

```console
$ volar modes bd.avl --case 1 --cg 3.5568 --table --margins 1,0
```

```text
   derivative        value        scale     at value         freq  turns     mode
   Cm_q          -6.0249e1    5.0054e-1    -3.0157e1     1.3855e0  unstable  phugoid
   Cn_r          -3.5725e0    4.6316e-1    -1.6547e0     0.0000e0  unstable  spiral
```

`Cm_q` and `Cn_r` stand for the damping as `volar modes` counts it, per
radian of the body's own rates ([sweep.md](sweep.md#mode-columns)). The airplane with
its weight at the neutral point, 4.99 inches, has no such reserve: it is
unstable with all of its damping.

## How strong must a yaw damper be?

A Dutch roll that dies out too slowly is often helped by a damper: a gyro feels
the yaw rate and turns the rudder against it. MIL-F-8785C says how much damping is
enough. For a large airplane (class III) in rapid maneuvers (category A) the b737's
Dutch roll has not enough, so it is of Level 2:

```console
$ volar modes b737.avl --table --levels A,III
```

`volar locus --loop` sweeps the damper's gain, and with `--levels` and `--crossings`
it finds the gain at which a mode changes its level:

```console
$ volar locus b737.avl --control rudder --loop r=0:-1:2 --degrees --levels A,III --crossings
```

Under the table of the modes without a damper and with a gain of -1 it says

```text
# the Dutch roll goes from level 2 (acceptable) to level 1 (satisfactory) at gain -4.440669e-2
```

So 0.044 degrees of rudder for each degree per second of yaw rate are enough. The
gain is below zero because the rudder has to turn with the yaw rate's sign here; the
sweep the other way, `r=0:1:2`, makes the Dutch roll worse. At that gain its damping
ratio is 0.190, up from 0.154, and 0.19 is what Level 1 asks for. The other lines
say that no mode turns unstable on the way to -1, and that the other modes keep
their levels.

Two values are enough where a mode gets steadily better. A level that it only has
somewhere in between shows with more of them, such as `r=0:-1:11`. This damper is
an ideal one: its rudder follows at once. A real one lags behind, which `--servo`
is for, below.

It also works against a steady turn, whose yaw rate it feels all the time. So yaw
dampers have a washout filter, which lets a rate that lasts through and passes only
its changes on. `--washout` puts one into the loop, here with a time constant of
4 seconds, longer than the Dutch roll's period:

```console
$ volar locus b737.avl --control rudder --loop r=0:-0.5:2 --degrees --washout 4 --levels A,III --crossings
```

```text
# the Dutch roll goes from level 2 (acceptable) to level 1 (satisfactory) at gain -4.380220e-2
```

The gain it takes is almost the same: a filter this slow hardly touches the Dutch
roll. With one of 0.3 seconds, much faster than it, the Dutch roll stays of Level 2
all the way to a gain of -1. The table has one mode more now, the filter's own, and
a line under it says which one that is. `volar bode --loop` takes the same filter for
the margins of the damper.

What the damper does for the airplane shows in a side gust, here of 10 m/s, with it
and without it:

```console
$ volar response b737.avl --gust v --step 10 --degrees --time 20
$ volar response b737.avl --gust v --step 10 --degrees --time 20 --damper rudder:r=-0.5 --washout 4
```

From the sixth second on the airplane still yaws at up to 0.72 degrees per second
without the damper (`r_deg`), and rolls at up to 1.65 (`p_deg`). With it that is 0.05 and
0.33. The column `damper` shows what it takes: the damper turns the rudder by at most
0.90 degrees.

A rudder does not follow at once either. `--servo` gives it a lag, here of
0.1 seconds:

```console
$ volar bode b737.avl --control rudder --loop r=-0.5 --degrees --washout 4 --servo 0.1
```

The damper bears that easily: its phase margin at 2.7 rad/s is 100 degrees, and 114
without the lag. `volar response` takes the same option, and so does the first
command here, which then says what the lag costs in gain:

```console
$ volar locus b737.avl --control rudder --loop r=0:-0.5:2 --degrees --servo 0.1 --levels A,III --crossings
```

Level 1 takes a gain of -0.0448 instead of -0.0444. With a slow servo of 0.5 seconds it is
-0.0934, twice as much.

The same command answers for a pitch damper, `--control elevator --loop q=...`, and
for the center of gravity, `--cg`. Over a speed, see first which limit to believe
([dynamics.md](dynamics.md#which-speed-limit-to-believe)).

## The least sweep angle that clears drag rise

Past its critical Mach number a wing section's drag starts to climb. Sweeping
the wing back raises that Mach number, but it costs induced drag, so you want
the least sweep that does the job. This wing starts out straight
(swept-wing.avl):

```text
Straight wing, span 10, chord 1, NACA 0012
0.74
0 0 0
10 1 10
0.25 0 0
SURFACE
WING
6 1.0 20 1.0
YDUPLICATE
0
SECTION
0 0 0 1 0
NACA
0012
SECTION
0 5 0 1 0
NACA
0012
```

Its run case holds `CL` 0.5 at Mach 0.74 (swept-wing.run):

```text
 Run case  1:  cruise

 alpha        ->  CL          =   0.5
 beta         ->  beta        =   0.0
 pb/2V        ->  pb/2V       =   0.0
 qc/2V        ->  qc/2V       =   0.0
 rb/2V        ->  rb/2V       =   0.0

 Mach      =   0.74
 X_cg      =   0.25
```

The sweep file moves the tip's leading edge aft and counts the strips past
their critical Mach number in the column `past_mcr` (see
[sweep.md](sweep.md)). `kappa = 0.95` stands for a supercritical section:

```toml
# How far aft the wing tip must go before no strip is past its critical Mach
# number: the run case holds CL 0.5 at Mach 0.74.
[sweep]
model = "swept-wing.avl"

[[parameter]]
path = "WING.section2.xle"
start = 0
stop = 3.5
step = 0.05

[output]
columns = ["CL", "CDff", "past_mcr"]
kappa = 0.95
```

```console
$ volar sweep sweep-angle.toml -o sweep-angle.csv
```

The first row with no strip past is the answer, and `--first` finds it:

```console
$ volar sweep --summary sweep-angle.csv --first past_mcr=0
```

The chord is the same from root to tip, so the sweep angle is the arctangent
of the tip's `xle` over the half span, 5. Some of the 71 rows:

| Tip `xle` | Sweep angle (degrees) | Strips past, of 40 | CDff |
|-----------|-----------------------|--------------------|------|
| 0.00 | 0.0 | 40 | 0.00814 |
| 1.50 | 16.7 | 38 | 0.00848 |
| 2.00 | 21.8 | 34 | 0.00864 |
| 2.50 | 26.6 | 30 | 0.00882 |
| 2.75 | 28.8 | 10 | 0.00892 |
| 2.80 | 29.2 | 4 | 0.00894 |
| 2.85 | 29.7 | 0 | 0.00896 |
| 3.50 | 35.0 | 0 | 0.00921 |

The answer is about 29.7 degrees, a tip 2.85 aft. It costs
10 percent more induced drag than the straight wing at the same lift. The
wing tips clear drag rise first. To see which strips are last, move the tip
in a copy of the file (swept-wing-28.avl has it at 2.8) and list them:

```console
$ volar solve swept-wing-28.avl --critical-mach --kappa 0.95
```

Two strips of each half, near the middle of its span, have the highest lift
coefficients and are still past by 0.0001: strips 10 and 11, and their mirror
images 30 and 31. The last half degree of sweep is for them alone.

With a conventional section (`kappa` 0.87, or no `kappa` line) all 40 strips
are still past at 29.7 degrees. The answer also holds only for this lift
coefficient, Mach number and thickness: at a higher `CL` the wing needs more
sweep.

## The Mach number where the drag takes off

An airplane can cruise a little past the critical Mach number of its wing,
until each step in speed costs too much drag. A common mark for that point,
the drag divergence Mach number, is where `CD` rises by 0.1 per unit of Mach
number at one lift coefficient. This loop trims b737 at `CL` 0.5 at seven Mach
numbers, with the section polars of [the drag-rise grid](#profile-drag-from-section-polars)
and Lock's wave drag:

```sh
for m in 0.70 0.72 0.74 0.76 0.78 0.80 0.82; do
  volar trim b737.avl --cl 0.5 --mach $m --polars b737-wing.polars --wave-drag 0.87 --json
done | python3 drag_divergence.py
```

Each run prints one line, and this script, saved as `drag_divergence.py`,
takes the slope between neighbours and reads off where it passes 0.1:

```python
"""One `volar trim --json` line per Mach number on stdin."""
import json
import sys

runs = [json.loads(line)["cases"][0] for line in sys.stdin]
points = [(c["state"]["Mach"], c["totals"]["CD"], c["cdw"]) for c in runs]
print("Mach  CD       of it wave drag")
for mach, cd, wave in points:
    print(f"{mach:.2f}  {cd:.5f}  {wave:.5f}")
# The slope between two Mach numbers stands at their middle.
slopes = [((a[0] + b[0]) / 2, (b[1] - a[1]) / (b[0] - a[0])) for a, b in zip(points, points[1:])]
for (m, s), (m2, s2) in zip(slopes, slopes[1:]):
    if s < 0.1 <= s2:
        print(f"Drag divergence at Mach {m + (0.1 - s) / (s2 - s) * (m2 - m):.3f}")
        break
else:
    sys.exit("dCD/dM doesn't reach 0.1 between these Mach numbers")
```

```text
Mach  CD       of it wave drag
0.70  0.01732  0.00003
0.72  0.01741  0.00016
0.74  0.01774  0.00051
0.76  0.01848  0.00130
0.78  0.01993  0.00278
0.80  0.02241  0.00529
0.82  0.02633  0.00926
Drag divergence at Mach 0.781
```

A grid at one alpha would not do: its lift grows with the Mach number, and
with it the drag. With a supercritical section's `--wave-drag 0.95` the drag
takes off at Mach 0.867 (seven runs from 0.78 to 0.90). Both numbers are
estimates from Korn's equation, good for comparing wings and for knowing how
far the vortex lattice can be trusted, not a transonic solution.

A [sweep file](sweep.md) does the same runs at several lift coefficients at
once. This one is saved as `b737-takeoff.toml`:

```toml
# CD against Mach number at three lift coefficients, trimmed with section
# polars and Lock's wave drag.
[sweep]
model = "b737.avl"
polars = "b737-wing.polars"
wave_drag = 0.87

[[parameter]]
path = "Mach"
values = [0.70, 0.72, 0.74, 0.76, 0.78, 0.80, 0.82]

[[parameter]]
path = "CL"
values = [0.4, 0.5, 0.6]

[output]
columns = ["CD"]
```

```sh
volar sweep b737-takeoff.toml | python3 takeoff.py
```

`takeoff.py` reads the CSV, one row per point, and finds each lift
coefficient's Mach number as above:

```python
"""The CSV of a sweep over Mach and CL on stdin."""
import csv
import sys

curves = {}
for row in csv.DictReader(sys.stdin):
    if not row["error"]:
        curves.setdefault(row["target(CL)"], []).append((float(row["Mach"]), float(row["CD"])))
for cl, points in curves.items():
    slopes = [((a[0] + b[0]) / 2, (b[1] - a[1]) / (b[0] - a[0])) for a, b in zip(points, points[1:])]
    answer = "not between these Mach numbers"
    for (m, s), (m2, s2) in zip(slopes, slopes[1:]):
        if s < 0.1 <= s2:
            answer = f"at Mach {m + (0.1 - s) / (s2 - s) * (m2 - m):.3f}"
            break
    print(f"CL {cl}: drag divergence {answer}")
```

```text
CL 0.4: drag divergence at Mach 0.793
CL 0.5: drag divergence at Mach 0.781
CL 0.6: drag divergence at Mach 0.770
```

The more lift the wing carries, the sooner its drag takes off.

## Profile drag from section polars

`volar solve --polars FILE` takes each strip's profile drag and section
moment from polar tables instead of the `.avl` file's `CDCL` lines
(VOLAR's own, not AVL's).
FILE names one table per section, `surface, section, CSV file`, the CSV
paths relative to FILE; each CSV has the columns `re,mach,alpha,cl,cd,cm`,
one row per point, the rows of each Reynolds and Mach number together in
increasing alpha. The strips' Reynolds numbers come from the
run case's velocity and the ISA altitude of its density (in the `.mass`
file's units, SI without one), so the run case needs both (here 30 m/s
at sea level); a run case that needs trim is
trimmed with the polars (`volar trim --polars` too). The strips' `cd`, `cdv` and `cm` columns and the totals then hold
the polars' drag and moments; strips whose lookups go past a table's edge
(lift coefficient, Reynolds or Mach number) are named in a warning on
stderr:

```text
# testcdcl-section: a polar for each of its two sections
WING, 1, root.csv
WING, 2, tip.csv
```

```console
$ volar solve testcdcl-section.avl --run section.run --polars section.polars --strips --output section-polars.txt
```

At alpha 13 the inner strips' lift coefficients pass the tables' last
rows; the listing uses each table's edge row there and stderr names the
strips (`volar solve: warning: run case 1 of testcdcl-section.avl: section
polars read past their tables' edges (lift coefficient on strips 1-7)`):

```console
$ volar solve testcdcl-section.avl --run section.run --polars section.polars --alpha 13
```

`volar grid --polars` solves every state of a grid with the polars (one
setup per Mach number and reference point; it can't go with `--fast`),
so a drag polar with the section data is one command, the strips that
read past a table at any state named once on stderr:

```console
$ volar grid testcdcl-section.avl --run section.run --polars section.polars --vary alpha=-2:10:7 -o section-polar.csv
```

The listings and the loads take `--polars` too (`volar derivs`, `volar
hinge`, `volar shear`, `volar loads`): a trimmed case is trimmed with the
polars first. Here a copy of test.avl, `test-polars.avl`, has a run file
beside it (`test-polars.run`) that trims the elevator for zero pitching
moment at 30 m/s; the section moments of the wing and stabilizer polars
(`wing-stab.polars`) move the trimmed elevator from 9.29 to 8.57 degrees,
which the hinge moments show, and the loads' viscous lines hold the
polars' drag:

```text
# test.avl: polars for the wing and the stabilizer
Wing, 1, root.csv
Wing, 2, tip.csv
H-stab, 1, root.csv
H-stab, 2, root.csv
```

```console
$ volar derivs test-polars.avl --polars wing-stab.polars --alpha-dot
$ volar hinge test-polars.avl --polars wing-stab.polars
$ volar loads test-polars.avl --polars wing-stab.polars -o test-loads.csv
```

`--resultant` sums the loads per kind (surface, viscous, body, couple) and in all,
with the moment about the reference point, on stderr: a check that the
file adds up to the solve's forces. A last `coefficients` line gives the
total as `CX CY CZ Cl Cm Cn` in AVL's body axes (force over q Sref plus
the run case's `CDo` along the wind, moment over q Sref Bref or Cref), to
read against `volar solve` directly.

```console
$ volar loads test-polars.avl --polars wing-stab.polars --resultant -o test-loads-summed.csv
```

`--couples` adds each strip's section pitching moment as a `couple` line
(the moment in the force columns), so the summed moment holds the
section moments too:

```console
$ volar loads test-polars.avl --polars wing-stab.polars --couples --resultant -o test-loads-couples.csv
```

With `--per-strip` the couples go into the strips' moments, which a beam's
twist needs:

```console
$ volar loads test-polars.avl --polars wing-stab.polars --couples --q 551.25 --per-strip --at 0.4 -o test-beam.csv
```

The trim, the shear and bending moments, a whole run file, the side
file's check, the eigenvalues, the time response, the gains and phases and
the root locus take the same flag (the last four build the system at the state trimmed with
the polars):

```console
$ volar trim test-polars.avl --polars wing-stab.polars
$ volar shear test-polars.avl --polars wing-stab.polars
$ volar run test-polars.run --polars wing-stab.polars
$ volar check test-polars.avl --polars wing-stab.polars
$ volar modes test-polars.avl --polars wing-stab.polars
$ volar response test-polars.avl --polars wing-stab.polars --control elevator --step 1 --time 2
$ volar bode test-polars.avl --polars wing-stab.polars --control elevator --frequency 1,10
$ volar locus test-polars.avl --polars wing-stab.polars --speed 20:40:3
$ volar locus test-polars.avl --polars wing-stab.polars --speed 20:40:3 --trim-each
```

The last one trims every speed again, as the strips' Reynolds numbers change
with it; the one before keeps the state trimmed at the run case's speed.

For a plot script, `--json` gives the time history and the root locus as
one object each: `columns` in the CSV's or the table's order and `series`,
each column's values by name at full precision (see
[cli-json.md](cli-json.md)):

```console
$ volar response test-polars.avl --control elevator --step 1 --time 1 --json -q
$ volar locus test-polars.avl --speed 20:40:3 --json -q
```

`volar bode` gives how strongly, and how late, each state follows a slow or
a fast sine of a control or of the air: here the pitch rate keeps up with
the elevator to about 30 rad/s, and at 100 rad/s it is 4 dB down and 50
degrees late.

```console
$ volar bode test-polars.avl --control elevator --frequency 0.1:100:4 --db --degrees -q
$ volar bode test-polars.avl --gust w --frequency 1,10 --json -q
```

`--loop` gives the margins of a damper: how much further the gain of a loop
from a state back to the control may go, and how much lag it can take, before
the airplane starts to oscillate. The control moves by minus the gain times the
state, so a pitch damper, which puts the elevator down as the nose goes up, has a
gain below zero here. The last row, `closed_loop`, is the least damped of the
modes that the damper moves, at that gain: its frequency and its real part
(1/s), below zero when the loop is stable:

```console
$ volar bode test-polars.avl --control elevator --loop q=-0.5 --degrees -q
```

In Python, `v = json.load(...)` then `plot(v["series"]["t"],
v["series"]["theta"])` draws the pitch angle, which is -0.0865 rad after
1 s; the locus's fifth mode `v["series"]["re5"]`, `v["series"]["im5"]` is
-86.36, real, at 30 (the run case's speed units).

`tools/plot/plot_json.py` (matplotlib, not part of VOLAR's build) plots
either file: a response's columns against `t` (every state by default),
or a locus's modes in the complex plane (`--save FILE` writes the figure
instead of showing it):

```text
volar response test-polars.avl --control elevator --step 1 --time 1 --json -q > r.json
python3 tools/plot/plot_json.py r.json theta q
volar locus test-polars.avl --speed 20:40:3 --json -q > l.json
python3 tools/plot/plot_json.py l.json
python3 tools/plot/plot_json.py l.json --save locus.png
python3 tools/plot/plot_json.py l.json --levels short-period,B,I
```

`tools/plot/plot_modes_locus.py` puts the eigenvalue files of several
systems into one complex plane, one colour per run case and one marker per
system, so that what the approximate system or the rate terms change can be
seen (`--points` prints the points as JSON and needs no matplotlib):

```text
volar modes supra.avl --locus full.csv
volar modes supra.avl --approximate --locus approximate.csv
python3 tools/plot/plot_modes_locus.py full.csv approximate.csv
python3 tools/plot/plot_modes_locus.py full.csv approximate.csv --save locus.png
python3 tools/plot/plot_modes_locus.py full.csv --levels dutch-roll,B,I
```

`--levels` of both scripts shades the plane by the level that MIL-F-8785C gives
a short period (by its damping) or a Dutch roll there, for a flight-phase
category (A, B, C) and an aircraft class (I, II-L, II-C, III, IV); a curve that
crosses a border changes its level there. `volar modes --levels` prints the
levels themselves.

`volar locus --loop` sweeps the gain of that damper instead of the speed: the
short period of plane.avl, slower at each row, ends as two real modes, and its
spiral stays where it is:

```console
$ volar locus plane.avl --control elevator --loop q=0:-1:11 --degrees -q
```

With the other sign, the elevator turning with the pitch rate, the airplane does
not stay stable for long. `--crossings` says under the table how much gain it
takes: the phugoid turns unstable at 0.0301 degrees of elevator per degree per
second. Two rows are enough, one on either side; the same option gives a
speed or a mass limit.

```console
$ volar locus plane.avl --control elevator --loop q=0:0.1:2 --degrees --crossings -q
```

`volar locus --eig` writes the locus as AVL's own eigenvalue file, each speed,
mass or gain as a run case. AVL's MODE menu draws it over its root-locus plot with
`D` (its first 25 run cases), and so does **Overlay file...** in the VS Code
extension's:

```console
$ volar locus plane.avl --speed 10:30:21 --eig plane-speeds.eig -q
```

`volar polars` writes every strip's polar over an alpha sweep, about the
run case's state (trimmed when the case needs it, with the file's own drag;
`--trim-with-polars` trims with the polars, so that a strip's numbers at the
trimmed angle are those `volar trim --polars` gives): each strip's Reynolds and Mach number, alpha, cl, cd and cm, and its section
table's cd and cm at that cl. It reads the side file beside the .avl file,
so here `wing-stab.polars` is copied to `test-polars.polars` first:

```console
$ volar polars test-polars.avl --alpha 0,4,8 -o test-strip-polars.csv
```

Design variables (AVL's DELDES, which the geometry's DESIGN lines scale)
go on every point with `--design`, and into the trim when the case needs
one. Here `test-design.avl` is `test-polars.avl` with a `DESIGN` line
(`twist 1.0`) on the wing tip section, its run and side files copies of
test-polars':

```console
$ volar polars test-design.avl --alpha 0,4,8 --design twist=2 -o test-design-polars.csv
```

The loads take `--design` too (here the trim is done with the twist):

```console
$ volar loads test-design.avl --design twist=2 -o test-design-loads.csv
```

A whole run file solves every case with the same design variables:

```console
$ volar run test-design.run --design twist=2 --json --output test-design-run.json
```

Past a table's edge (a cl, Reynolds or Mach number outside its range) a
section polar holds its last row, so the drag there is a guess. Each
command that solves with polars says which strips went past an edge: a
warning on stderr, and with `--json` a `clamped` list per case (`volar
solve`, `trim`, `derivs`, `hinge`, `shear`) or per state (`volar grid`),
one object per strip with what was outside. Here the grid's states up to
6 degrees stay inside the section tables, and the higher ones do not;
`volar polars` names the strips at each alpha on stderr:

```console
$ volar grid testcdcl-section.avl --run section.run --polars section.polars --vary alpha=-2:30:5 --json -o section-clamps.json
$ volar polars test-polars.avl --alpha 0,20 -o test-strip-polars-20.csv
```

`volar polars` takes the state's other variables from the run case; these
change them for every point of the sweep: `--mach` (the strips' Mach
numbers for the lookups, and the trim), `--beta`, and `--control
NAME=DEG`. `--strips` keeps some strips' rows (here the wing root and tip
on the right side), and `--polars FILE` reads another side file than the
one beside the .avl file:

```console
$ volar polars test-polars.avl --alpha 0,4,8 --strips 1,12 -o test-root-tip.csv
$ volar polars test-polars.avl --alpha 0,4,8 --mach 0.2 --beta 5 --control flap=5 -o test-flap.csv
$ volar polars test-polars.avl --alpha 0,4,8 --polars wing-stab.polars --json -o test-polars.json
```

The lift curve past stall, with every strip's lift held to its section
polar (VOLAR's own, see [stall.md](stall.md)). The polars need
rows past their largest lift; `stall.polars` is a made-up one that stalls at
19 degrees. The largest lift and the angle where stall starts are printed on
stderr:

```console
$ volar stall test-polars.avl --polars stall.polars --alpha 0:16:17 --control elevator=0 -o test-stall.csv
```

The largest lift is that of the angles asked for, here one degree apart.
`--refine` also looks between them, in steps of 0.05 degree. It finds a largest
CL of 1.23973 at 12.85 degrees, not 1.23951 at 13:

```console
$ volar stall test-polars.avl --polars stall.polars --alpha 0:16:17 --control elevator=0 --refine -o test-peak.csv
```

Polar tables measured at low speed (one Mach number, 0) can be read at a
higher Mach number with the Karman-Tsien rule (VOLAR's own, see
[the rule](polars-method.md#karman-tsien-correction-volar_aerocompress-an-option)): `--karman-tsien` takes each strip's lift
coefficient back to the table's Mach 0, looks cd and cm up there and
corrects cm. Without it, a case at Mach 0.5 reads past the tables' Mach
range on every strip (the warning names them) and uses the Mach-0 rows
as they are. Here the trimmed elevator moves from 12.325 to 12.194 degrees
and CDvis from 0.01478 to 0.01474:

```console
$ volar solve test-polars.avl --polars wing-stab.polars --mach 0.5 --output test-mach-plain.txt
$ volar solve test-polars.avl --polars wing-stab.polars --mach 0.5 --karman-tsien --output test-mach-kt.txt
```

The rule holds for attached flow below the critical Mach number; past it
the tables need data measured at that Mach number. Every command that
takes `--polars` takes `--karman-tsien` too, and `volar polars` and
`volar stall` take it for the side file beside the .avl file.

`--critical-mach` adds a last column `mcr` to `volar polars`: each row's
critical Mach number from Korn's equation with simple sweep theory (the
row's cl, the strip's thickness ratio from its sections' shapes and its
quarter-chord sweep, a conventional section's kappa 0.87; VOLAR's own, see
[polars-method.md](polars-method.md#critical-mach-number-per-strip-volar_aerocompress)). It is an estimate for flagging strips near drag
rise. Here the inner wing, thick and highly loaded, has the lowest values,
from 0.578 at alpha 0 down to 0.496 at alpha 8:

```console
$ volar polars test-polars.avl --alpha 0,4,8 --critical-mach -o test-mcr.csv
```

With `--karman-tsien` a solve names the strips whose critical Mach number
its own Mach number passes; at Mach 0.7 those are the wing's strips 1-24
and the stabilizer's root strips 28-29 and 34-35 (`volar solve: warning: run case 1 of test-polars.avl: Mach 0.7 passes
Korn's critical Mach on strips 1-24, 28-29, 34-35 (the Karman-Tsien rule no longer
holds there)`):

```console
$ volar solve test-polars.avl --polars wing-stab.polars --mach 0.7 --karman-tsien --output test-mach-07.txt
```

The check takes a conventional section's kappa 0.87; `--kappa 0.95`
takes a supercritical one's, whose critical Mach numbers are higher. At
Mach 0.6 the default names strips 1-11 and 13-23 past their critical
Mach number and 12 and 24 near it; with `--kappa 0.95` strips 1-8 and
13-20 are past and 9-10 and 21-22 near:

```console
$ volar solve test-polars.avl --polars wing-stab.polars --mach 0.6 --karman-tsien --output test-mach-06.txt
$ volar solve test-polars.avl --polars wing-stab.polars --mach 0.6 --karman-tsien --kappa 0.95 --output test-mach-06-sc.txt
```

`--wave-drag KAPPA` adds Lock's wave drag, `20 (M - M_cr)^4`, to the
profile drag of each strip past its critical Mach number (KAPPA is
Korn's technology factor: 0.87 for a conventional section, 0.95 for a
supercritical one; VOLAR's own, an estimate of the drag rise, not a
transonic solution). Here at Mach 0.7, where the inner wing is past its
critical Mach, CDvis goes from 0.01475 to 0.04435 and the trimmed
elevator from 14.122 to 14.469 degrees:

```console
$ volar solve test-polars.avl --polars wing-stab.polars --mach 0.7 --karman-tsien --output test-mach-07-kt.txt
$ volar solve test-polars.avl --polars wing-stab.polars --mach 0.7 --karman-tsien --wave-drag 0.87 --output test-mach-07-wave.txt
```

With `--json`, the case's `cdw` says how much of the CDvis is wave drag
at the trimmed state: 0.02959 of the 0.04435.

Every command that takes `--polars` takes `--wave-drag` too, and `volar
polars` takes it for the side file beside the .avl file.

With `--critical-mach` as well, `volar polars` adds a column `cdw` after
`mcr`: each row's wave drag, the part of its cd the rule added. At alpha
4 and Mach 0.7 the rows with a nonzero cdw are the wing's strips 1-24 and
the fin's strips 28 and 34 (the fin's only 8e-10); the inner wing's strip
1 has the most, 0.0422:

```console
$ volar polars test-polars.avl --alpha 4 --mach 0.7 --critical-mach --wave-drag 0.87 -o test-cdw.csv
```

With `--json` (no `--critical-mach` needed), the alpha's own `cdw` is
the wave drag's share of CD at that state: 0.02954.

A Mach grid with both gives a drag-rise curve about the case's state:
CD is the plain grid's at Mach 0.5 and rises faster with each step past
the critical Mach:

```console
$ volar grid test-polars.avl --polars wing-stab.polars --karman-tsien --wave-drag 0.87 --vary mach=0.5:0.8:7 -o test-drag-rise.csv
```

On the swept b737 wing (every wing section with `root.csv`) the drag
rise is later and gentler: about the case's state, with a supercritical
section's kappa 0.95, the wave drag first shows at Mach 0.74 (5e-8) and
adds 0.00078 to CD at Mach 0.82, 4 % of it:

```text
# b737: one table for every wing section
Wing, 1, root.csv
Wing, 2, root.csv
Wing, 3, root.csv
Wing, 4, root.csv
Wing, 5, root.csv
Wing, 6, root.csv
Wing, 7, root.csv
```

```console
$ volar grid b737.avl --polars b737-wing.polars --karman-tsien --vary mach=0.70:0.82:7 -o b737-mach.csv
$ volar grid b737.avl --polars b737-wing.polars --karman-tsien --wave-drag 0.95 --vary mach=0.70:0.82:7 -o b737-drag-rise.csv
```

With `--json` each row also holds its `mach` and `critical_mach_strips`,
the strips past their Korn critical Mach number at that state: none at
Mach 0.70 and 0.72; at 0.74 the wing's strips 11-20 and 37-46 (mid-span); at 0.82 48 strips,
nearly the whole wing and two pairs of tail strips. Each row's `cdw` is
the wave drag's share of CD there, the rise above without the second grid:
0 at Mach 0.70 and 0.72, 5e-8 at 0.74 and 0.00078 at 0.82:

```console
$ volar grid b737.avl --polars b737-wing.polars --karman-tsien --wave-drag 0.95 --vary mach=0.70:0.82:7 --json -o b737-drag-rise.json
```

## Does a dropped wing keep rolling?

Past the stall a wing can drive its own roll. When something drops one side,
the strips there go to a higher angle, and past the peak of their polar that
gives them less lift, so the side drops on. `--autorotation` finds the steady
roll rate this comes to at each angle of attack. The wing here is a plain
rectangle of aspect ratio 8, with a made-up polar that peaks at 14 degrees
(`tests/data/dropped-wing`):

```console
$ volar stall dropped-wing/wing.avl --alpha 0:28:57 --autorotation -o dropped-wing.csv
```

Its messages say that the first strip stalls at 15.78 degrees and that the largest
`CL`, 1.138, comes at 16.5. They also name 17.5 degrees as the angle from which on
every row has a rate: there a dropped wing keeps rolling. Below, every roll dies out. Some of the
rows after it, with the rate in degrees a second for this wing's span of 8 m at
15 m/s (p = p'b/2V · 2V/b), and the yawing moment in the roll, nose right
positive:

| Alpha | CL | Steady p'b/2V | Driven from | Degrees a second | `Cn_right` |
|-------|----|---------------|-------------|------------------|------------|
| 17.5 | 1.12 | 0.02 | 0.00 | 5 | -0.0029 |
| 18 | 1.11 | 0.04 | 0.01 | 8 | -0.0053 |
| 20 | 1.02 | 0.11 | 0.01 | 24 | -0.0142 |
| 22 | 0.97 | 0.10 | 0.04 | 22 | -0.0133 |
| 24 | 0.95 | 0.28 | 0.01 | 61 | -0.0342 |
| 26 | 0.87 | 0.38 | 0.00 | 81 | -0.0445 |
| 28 | 0.88 | 0.43 | 0.04 | 92 | -0.0508 |

"Driven from" is how fast the wing must already roll before it goes on by itself.
At 0.00 it needs no push at all.

A stall warning has to come well before 17.5 degrees. Say it comes at a speed 5
percent above the least one of level flight. The wing then flies at `CL`
1.138 / 1.05² = 1.033, which is 13.2 degrees in the table. That leaves 2.6
degrees to the first stalled strip and 4.3 to the roll that keeps going.

Take the first angle and the size of the rates from this, not each rate by
itself. Up to 25.5 degrees the strips stall one after the other and the rates
jump between 0.01 and 0.31 from row to row; from 26 on they stay between 0.38 and
0.43. They also depend on the angles before them, since each state starts from
the last, so another step can move the first angle by half a degree. And the roll is
quasi-steady: it is steady at a constant angle, without the lag of a real
section's stall and without a yaw rate
([stall.md](stall.md#the-rate-a-dropped-wing-settles-at)).

Whether a spin follows depends on the yawing moment. The right wing is the one that
drops here, so a positive `Cn_right` turns the nose towards it and starts a spin;
at every angle above it is negative and turns the nose away. The last message says so for the
fastest roll. But this polar was made up with a drag of 0.01 at every angle, and
it is the drag of the dropped wing that pulls the nose to its side: with a flat plate's
drag past the stall every roll faster than a p'b/2V of 0.15 has a positive
`Cn_right`, and only some of the slow ones a small negative one. For your own
wing, use polars that go past the stall with their real drag.

## Which way do the ailerons turn a stalled wing?

An aileron gives its side more lift by raising the angle its strips see. Past
the stall more angle gives less lift and more drag, so the side meant to rise
drops and is held back: that is how a spin starts. `--damping` prints for every
angle of attack the rolling moment that each control gives per degree,
`Cl_d(NAME)`, and its yawing moment, `Cn_d(NAME)`:

```console
$ volar stall test-polars.avl --polars stall.polars --alpha 0:20:21 --control elevator=0 --damping -o ailerons.csv
```

Some of the rows, per degree of aileron:

| Alpha | CL | Stalled strips | Roll `Cl_d(aileron)` | Yaw `Cn_d(aileron)` |
|-------|----|----------------|----------------------|---------------------|
| 0 | 0.70 | 0 | 0.00793 | -0.00043 |
| 5 | 1.02 | 0 | 0.00540 | -0.00064 |
| 8 | 1.15 | 0 | 0.00342 | -0.00068 |
| 10 | 1.21 | 0 | 0.00171 | -0.00067 |
| 11 | 1.23 | 6 | 0.00078 | -0.00067 |
| 12 | 1.24 | 12 | -0.00009 | -0.00067 |
| 14 | 1.23 | 16 | -0.00217 | -0.00076 |
| 17 | 1.16 | 18 | -0.00716 | -0.00138 |
| 20 | 0.97 | 16 | -0.02414 | -0.00463 |

Up to 11 degrees the two have opposite signs: the airplane rolls one way while the
nose lags to the other, the adverse yaw that a little rudder takes away. From 12
degrees on, a degree before the largest `CL` at 13 degrees, the roll has changed its sign and
the yaw has not. The command names both angles:

```text
volar stall: a roll drives itself (Clp above 0) from alpha 13.0000 deg on, but for one larger angle given
volar stall: aileron rolls the other way than below stall from alpha 12.0000 deg on, but for one larger angle given
```

Aileron against a dropping wing then pushes that wing further down
and turns the nose towards it. Above that angle hold the ailerons still
and stop the drop with the rudder, whose column `Cn_d(rudder)` hardly changes:
0.00088 per degree at 0 degrees and 0.00082 at 20.

At 16 degrees both signs are the other way round, for the strips there have found
another of their several solutions past stall. So read the first angle and the trend
from this, not a single row
([stall.md](stall.md#roll-damping-past-stall)).

## What does a forward center of gravity cost in lift?

The largest lift of a stall curve is only of use if the elevator can hold the
airplane there. `--cm-zero elevator` sets it at every angle so that the pitching
moment is zero, and `--cg` puts the center of gravity where the loading has it.
Here are the foremost and the aftmost place of one airplane, with the made-up
polar of `stall.polars`:

```console
$ volar stall test-polars.avl --polars stall.polars --alpha 0:16:17 --cm-zero elevator --cg 0.2 -o held-fore.csv
$ volar stall test-polars.avl --polars stall.polars --alpha 0:16:17 --cm-zero elevator --cg 0.5 -o held-aft.csv
```

| Alpha | CL, x = 0.2 | Elevator | CL, x = 0.5 | Elevator |
|-------|-------------|----------|-------------|----------|
| 0 | 0.727 | 3.8 | 0.786 | 11.9 |
| 4 | 0.951 | -2.1 | 1.027 | 8.6 |
| 8 | 1.093 | -8.7 | 1.179 | 3.7 |
| 10 | 1.127 | -12.3 | 1.214 | 0.6 |
| 12 | 1.131 | -16.0 | 1.219 | -2.9 |
| 16 | 1.039 | -23.6 | 1.118 | -11.4 |

The tail pushes down harder with the weight forward, so the largest `CL` falls from
1.221 to 1.133. Level flight at that lift is 3.8 percent faster, since the speed
goes with 1 / √`CL`. Take the stall speed from the foremost loading. With
`--cg 0.2:0.5:4` one run prints the largest `CL` at four places, a row for each.

Look at the elevator too. At the foremost place the largest lift takes -14.1
degrees. If it stops at -10, the elevator and not the stall sets the least speed:
the last row it can hold is 8 degrees, at a `CL` of 1.093. `--cm-zero
elevator=-10:15` gives the command both stops, and it names that row itself.

## At which angle does it fly the approach?

An approach is often flown at 1.3 times the stall speed. In level flight the lift
is the weight, so the speed is `V = √(2 m g / (ρ S CL))`, and 1.3 times the stall
speed goes with the largest `CL` over 1.3² = 1.69, whatever the weight. First the
largest `CL` that the elevator can hold, with the center of gravity where it costs
the most lift:

```console
$ volar stall test-polars.avl --polars stall.polars --alpha=-4:16:21 --cm-zero elevator --cg 0.2 -o slow.csv
```

It is 1.133, at 11 degrees with the elevator at -14.1. Over 1.69 that is 0.670.
`--at-cl` finds the state that carries it, between the angles, and `--induced-drag`
adds the drag of the wake:

```console
$ volar stall test-polars.avl --polars stall.polars --alpha=-4:16:21 --cm-zero elevator --cg 0.2 --induced-drag --at-cl 0.670 -o approach.csv
```

One of its messages is

```text
volar stall: CL 0.6700 at alpha -0.8649 deg, held by elevator 4.9582 deg: CDvis 0.01627, CDind 0.01154, Cm 0.00000, no strip stalled
```

So the nose is 11.9 degrees lower than at the stall, and the elevator moves 19.1
degrees between the two. If the sample's lengths are metres, with its 8 m² and
450 kg at sea level (1.225 kg/m³), the stall is at 28.2 m/s and the approach at
36.7 m/s. The drag there is 183 N, the weight times the two drags over `CL`: the
thrust of a level approach. `--at-cl 0.5,0.67,0.9` gives the
angles of three speeds in one run; a `CL` above 1.133 has none, and the message
says so. Where the run case or the mass file gives the airplane's mass, `--at-speed 30,36.7`
takes the speeds themselves and works `CL` out.

## What happens far past the stall?

Section polars often end a few degrees past the stall, and with them ends the
stall curve. `--extend-polars` carries each one on to the lift and drag of a flat
plate at 90 degrees. The polar of `deep.polars` is a made-up one that stalls at 14
degrees and ends at 20; without the option the wing has no state past 10. First
with the elevator left alone, then with one that holds the pitching moment at
zero:

```console
$ volar stall test-polars.avl --polars deep.polars --alpha 0:30:31 --extend-polars --cg 0.2 -o far.csv
$ volar stall test-polars.avl --polars deep.polars --alpha 0:30:31 --extend-polars --cg 0.2 --cm-zero elevator -o far-held.csv
```

| Alpha | CL | Sections' drag | CL held | Elevator |
|-------|----|----------------|---------|----------|
| 0 | 0.757 | 0.014 | 0.813 | 4.3 |
| 7 | 1.205 | 0.039 | 1.181 | -6.5 |
| 9 | 1.123 | 0.110 | 1.052 | -11.0 |
| 12 | 1.024 | 0.227 | 0.962 | -15.0 |
| 20 | 1.164 | 0.435 | 0.984 | -29.2 |
| 30 | 1.249 | 0.771 | 1.043 | -49.7 |

The wing stalls at 7 degrees, at a `CL` of 1.205. Its lift falls, and from 12
degrees on it climbs again, as a flat plate's does up to 45 degrees. At 27 it is
larger than at the stall, so the message names both: the largest `CL`, 1.250, and the
first peak. Only the first is a stall speed's `CL`. The second comes with 17 times
the drag of the sections.

From 11 degrees on every state rests on the part of a polar that was made up, and
the messages say so. Read a trend from those rows and not a number: it is the
plate's lift, whatever the airfoil.

The last columns tell whether the airplane can stay there. To hold 20 degrees
the elevator has to go to -29.2, and held there the lift never comes back to that of
the stall. With a stop at -25 the nose falls before that, and the airplane
leaves the deep stall by itself.

## How far does it glide, up to the stall and past it?

A glide goes as far forward for each meter of height as the lift is larger than
the drag. `volar stall` gives both past the stall too: `CDvis` is the drag of the
sections, and `--induced-drag` adds `CDind`, that of the wake. For the test model
with its elevator at zero:

```console
$ volar stall test-polars.avl --polars stall.polars --alpha=-8:20:29 --control elevator=0 --induced-drag --refine -o glide.csv
```

The command itself names the largest `CL/CD`: 23.39 at -2 degrees of the angles
given, and with `--refine` also in steps of 0.05 degrees between them:
`the best glide CL/CD is 23.43 at -1.6500 deg`. That is a path 2.44 degrees
down. For the whole curve this script, saved as `glide.py`, adds the two drags:

```python
"""python3 glide.py STALL.csv"""
import csv
import math
import sys

rows = []
with open(sys.argv[1], newline="") as f:
    for row in csv.DictReader(f):
        if not row["message"]:
            rows.append({name: float(row[name]) for name in ["alpha", "CL", "CDvis", "CDind", "stalled"]})
for r in rows:
    r["glide"] = r["CL"] / (r["CDvis"] + r["CDind"])
best = max(rows, key=lambda r: r["glide"])
slowest = max(rows, key=lambda r: r["CL"])
print("alpha  CL     CDvis   CDind  CL/CD   path  stalled strips")
for r in rows:
    mark = " best glide" if r is best else " largest CL" if r is slowest else ""
    if r["alpha"] % 4 == 0 or mark:
        path = math.degrees(math.atan2(1, r["glide"]))
        print("{alpha:5g} {CL:6.3f} {CDvis:7.4f} {CDind:7.4f} {glide:6.1f}".format(**r), end="")
        print(f" {path:6.1f} {r['stalled']:4.0f}{mark}")
```

```sh
python3 glide.py glide.csv
```

```text
alpha  CL     CDvis   CDind  CL/CD   path  stalled strips
   -8  0.028  0.0104  0.0033    2.1   25.7    0
   -4  0.380  0.0126  0.0052   21.3    2.7    0
   -2  0.545  0.0148  0.0085   23.4    2.4    0 best glide
    0  0.700  0.0178  0.0130   22.7    2.5    0
    4  0.966  0.0262  0.0242   19.2    3.0    0
    8  1.154  0.0383  0.0355   15.6    3.7    0
   12  1.238  0.0547  0.0438   12.6    4.5   12
   13  1.240  0.0595  0.0450   11.9    4.8   16 largest CL
   16  1.188  0.0765  0.0466    9.7    5.9   16
   20  0.969  0.1057  0.0490    6.3    9.1   16
```

`path` is how steeply it comes down without an engine, in degrees. The best
glide is 23.4 to 1, at -2 degrees. On the way to the largest `CL` the path gets
twice as steep, while the speed falls with 1 / √`CL`. So a landing flare
ends there. Pulling further gains nothing: the lift falls and both drags go up,
and at 20 degrees the airplane comes down almost four times as steeply as at its best
glide.

Don't take the induced drag past the stall from `CL² / (π A e)`. The formula has
the lift spread along the span as without a stall, and at 20 degrees it gives
half of the `CDind` here ([stall.md](stall.md#induced-drag)).

The drag is that of the wing and the tails alone. A body and a landing gear add to it,
and `--other-drag=0.02` counts a drag coefficient of 0.02 for them in the best glide
(`--other-drag` alone takes the run case's `CDo`). The airplane then glides 14.05 to 1
instead of 23.43, and has to fly slower for it, at 1.7 degrees instead of -1.65:

```console
$ volar stall test-polars.avl --polars stall.polars --alpha=-8:20:29 --control elevator=0 --induced-drag --refine --other-drag=0.02 -o glide.csv --force
```

A pilot flies speeds and not angles. With the mass of the run case, or of a mass file,
`--speed-polar` gives each angle's glide its speed and its sink rate, in the columns
`speed` and `sink`; the least `sink` is the glide that stays up longest, which the
command names too:

```console
$ volar stall test-polars.avl --polars stall.polars --alpha=-8:20:29 --control elevator=0 --induced-drag --other-drag=0.02 --speed-polar -o speeds.csv
```

Slow flight also means smaller Reynolds numbers, where an airfoil lifts less and drags
more. The table reads its polars at the one velocity of the run case, here 30 m/s, though
this 80 kg glider never flies that fast, which a warning says too. `--own-speed` reads them, where the side file
has polars at several Reynolds numbers, at the speed that the glider flies at with each
angle:

```console
$ volar stall glider.avl --alpha=-4:10:15 --control elevator=0 --induced-drag --refine --own-speed -o glides.csv
```

It then stalls at 6.5 degrees instead of 8.6, with a largest lift of 1.28 instead of 1.46,
and sinks at 0.49 m/s at least instead of 0.47. The column `own_speed` has the speeds, from
19.8 m/s at -4 degrees to 11.2 at 8.

The elevator that holds each angle changes the glide too (`--cm-zero elevator`).

Which flap setting glides best? Several deflections in one run give a row for each,
here of a wing with a flap on its outer half and [a polar for each flap
setting](stall.md#flaps):

```console
$ volar stall flap-wing/wing.avl --alpha=-4:14:19 --control flap=0:10:3 --induced-drag -o flap-glide.csv
```

`best_glide` in the table falls from 24.7 with the flap up to 22.8 at 5 degrees and 20.0
at 10, so this flap is for flying slowly, not far. With a mass and a gravity each row has its
`least_sink` too. `--cg 0.2,0.25,0.3` asks the same of places of the center of gravity.

## How much stall margin do the flaps leave?

A flap adds lift and brings the stall to a smaller angle. A sweep file shows both
at once: with section polars its column `stall_margin` holds the degrees left to
the first stalled strip, negative past the stall, and `stalled_strips` counts
those past it (see [sweep.md](sweep.md#where-the-stall-starts)). The wing here has
a flap on its outer half and a polar for each flap setting, with the line `flap flap,
0 = up.csv; 10 = ten.csv; 20 = twenty.csv` in `wing.polars`:

```toml
# How far from stall the wing is at each angle, with the flap at three settings.
[sweep]
model = "flap-wing/wing.avl"
polars = "flap-wing/wing.polars"

[[parameter]]
path = "flap"
values = [0, 10, 20]

[[parameter]]
path = "alpha"
start = 0
stop = 18
step = 1

[output]
columns = ["CL", "stall_margin", "stalled_strips"]
```

```console
$ volar sweep flap-stall.toml -o flap-stall.csv
$ volar sweep --summary flap-stall.csv --first stall_margin=0 --per flap
```

The second command prints the first row past the stall at each setting: 17
degrees with the flap up, 16 at 10 degrees and 15 at 20. Some of the 57 rows:

| Alpha | CL, flap 0 | Margin | CL, flap 10 | Margin | CL, flap 20 | Margin |
|-------|------------|--------|-------------|--------|-------------|--------|
| 0 | 0.000 | 14.0 | 0.200 | 12.7 | 0.400 | 11.4 |
| 8 | 0.636 | 7.2 | 0.832 | 6.3 | 1.026 | 5.0 |
| 13 | 1.022 | 3.0 | 1.211 | 2.3 | 1.398 | 1.0 |
| 14 | 1.097 | 2.2 | 1.285 | 1.5 | 1.470 | 0.2 |
| 15 | 1.172 | 1.3 | 1.358 | 0.7 | 1.541 | -3.4 |
| 16 | 1.246 | 0.5 | 1.430 | -0.9 | 1.612 | -3.7 |
| 17 | 1.319 | -1.1 | 1.502 | -2.8 | 1.681 | -3.7 |

Compare the settings at one lift, not at one angle. At a `CL` of about 1.02 the wing
is at 13 degrees with the flap up and has 3.0 degrees left. With the flap at 20 it
is at 8 degrees and has 5.0 left.

The `CL` of these rows is the lattice's, which goes on rising past the stall. For
the largest lift and the angle of the first stall to a hundredth of a degree run `volar stall` at
one setting:

```console
$ volar stall flap-wing/wing.avl --alpha 0:18:19 --control flap=20 -o flap-stall-20.csv
```

It finds the first stalled strip at 14.24 degrees.

The table alone gives nearly the same, at all three settings at once:

```console
$ volar sweep --summary flap-stall.csv --first stall_margin=0 --per flap --between
```

The margin falls evenly up to the stall and drops there. So `--between` carries on the
line through the last two rows before the stall: at 20 degrees of flap from 1.0 at 13
degrees through 0.2 at 14, which reaches 0 at 14.23. A straight line across the drop,
which it draws for other outputs, would say 14.05:

| Flap | `volar stall` | `--between` | Line across the drop |
|------|---------------|-------------|----------------------|
| 0 | 16.62 | 16.61 | 16.32 |
| 10 | 15.85 | 15.85 | 15.42 |
| 20 | 14.24 | 14.23 | 14.05 |

## Complete commands with Tab

`volar completions` writes a script that lets your shell complete the commands,
the options and their values. After an option that takes a control or a
design variable, such as `--cm-zero` or `--design`, it offers the names in the
`.avl` file on the line. After `volar stl --skip` it offers that file's
surfaces and bodies, and after `--case` the numbers of the run cases in the
`.run` file on the line, or in the one beside the `.avl` file. After `--first`,
`--best`, `--per` and `--where` of `volar sweep --summary` it offers the
columns of the `.csv` file on the line, and after `--sort` and `--columns` of
`volar sweep --sensitivities` the outputs of the `.toml` file on it (after a
comma those not in the list yet). After `--sensitivities` itself it offers the
paths of that file's model, a step at each dot: `WING.`, then `WING.section2.`,
then `WING.section2.chord`. Run the lines for your shell once, then start
a new one. The script is read at every start, so it follows an update of `volar`.

bash:

```bash
echo 'eval "$(volar completions bash)"' >> ~/.bashrc
```

zsh:

```zsh
echo 'autoload -Uz compinit && compinit' >> ~/.zshrc
echo 'source <(volar completions zsh)' >> ~/.zshrc
```

fish:

```fish
mkdir -p ~/.config/fish
echo 'volar completions fish | source' >> ~/.config/fish/config.fish
```

PowerShell, on Windows too:

```powershell
New-Item -ItemType Directory -Force (Split-Path $PROFILE) | Out-Null
Add-Content $PROFILE 'volar completions powershell | Out-String | Invoke-Expression'
```

Elvish (on Windows its file is `%AppData%\elvish\rc.elv`):

```elvish
mkdir -p ~/.config/elvish
echo 'eval (volar completions elvish | slurp)' >> ~/.config/elvish/rc.elv
```

## The same from Python

```sh
pip install volar
```

installs the Python package, imported as `volar`, which loads the same
files and gives the same numbers without the command line; its
[page](../python/volar-py/README.md) lists its functions, and [VOLAR from
Python, step by step](python.md) is for a first time. The package
does not bring the `volar` command.
