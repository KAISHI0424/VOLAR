# Stall by decambering

AVL's lattice is linear: its lift keeps growing with the angle of attack. `volar solve FILE.avl --polars SIDE --decamber` (VOLAR's own, not in AVL) bends each strip's lift onto a section polar that stalls, and prints which strips stall and how far the others are from it. AVL's listings stay as they are; the block comes after them, below a line of dashes.

```
volar solve b737.avl --alpha 8 --mach 0.78 --control elevator=0 --strips --polars b737.polars --decamber
```

The side file is `volar solve --polars`' own ([polars.md](polars.md)): one `surface, section, polar.csv` line per section. Its CSVs need rows past the largest lift, 20 deg or more for a wing that stalls at 14.

## Reading the block

With a polar of `cl = 0.2 + 5.7 a - 30 a^3` (`a` in radians, largest at 14 deg) and `cd = 0.008 + 0.1 a^2` on every strip of AVL's b737 sample, that command prints (strips 13 to 15 of 137):

```
 VOLAR decambering: stall margins at alpha 8.0000 deg
     j      Yle        cl    alpha_eff  alpha_stall    margin
    13   29.8506   1.15484      13.9775      14.0000    0.0225
    14   32.6231   1.15481      14.2645      14.0000   -0.2645  stalled
    15   35.7433   1.15471      13.9670      14.0000    0.0330
 VOLAR: 2 of 137 strips stalled
 VOLAR: CL 1.21073, CDvis 0.03528 from the strips
```

- `cl` is the strip's lift coefficient after decambering. It lies on its section's polar at `alpha_eff`.
- `alpha_eff` is the angle the section sees, in degrees: the lattice's angle less the decambering.
- `alpha_stall` is the angle of the polar's largest lift. In a polar that goes on far past stall it is the largest before the lift first falls by a twentieth: a flat plate's lift near 45 degrees can be above the section's own peak.
- `margin` is `alpha_stall` less `alpha_eff`. Below zero the strip has `stalled`.
- A strip without a section polar shows `no polar` and keeps the lattice's lift.
- The last line has the airplane's lift and profile drag from the strips. Both are explained below, and `--json` has each strip's `cd`.

## The lift curve past stall

`volar stall FILE.avl --alpha 0:20:21` solves one angle of attack after the other and writes a CSV; the side file is NAME.polars beside the model, or `--polars FILE`. The largest lift and the angle where stall starts, found to 0.01 deg between the angles given, follow on stderr. On AVL's `test.avl` with a polar that stalls at 19 deg on the wing and the stabilizer (`tests/data/polars/stall.polars`), `volar stall test.avl --alpha 0:20:5`:

```
alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,message
0,0.740995390743048,0.8061249063438991,0.019074641617811815,0.3489467776683797,0,yes,
5,1.0573233790198484,1.2844874155869233,0.03157360423172845,0.2181528388507525,0,yes,
10,1.219144849282893,1.7530742000026236,0.050551399880163314,0.01192366014599618,6,yes,
15,1.1646935446628766,2.208319031221161,0.07889014485530783,-0.2448627068917347,18,yes,
20,0.8029094716367756,2.6467572211926176,0.12269796844882956,-0.4599912336919621,20,yes,
```

```
volar stall: largest CL 1.21914 at alpha 10.0000 deg
volar stall: stall starts at alpha 9.7754 deg, on strip 6 (Wing, y 2.1737)
```

- The largest `CL` is that of the angles given. At the least or the largest of them it may be larger beyond, and a line on stderr says so, with `CLmax_at_end` in the JSON (T3485): start below stall and go past it.
- `CL` is the lift of the whole airplane from the decambered strips, on the file's `Sref`: the sum of `cl` times each strip's area seen from above. `CL_lattice` is the lattice's own without stall, the `CLff` of `volar solve` at that angle, so the two can be set beside a solve's totals.
- `CDvis` is the profile drag, from each strip's polar at the angle its section sees, so a stalled strip has the drag of the far side of its lift peak. A strip without a polar has its `CDCL` line's drag, or none. Like `CL` it is on `Sref`. It leaves out the induced drag.
- `Cm` is the pitching moment about the run case's reference point, nose up, on `Sref` and `Cref`. Each strip's lift, profile drag and induced drag (from the Trefftz plane) act at its quarter chord, and its polar's own `cm` is added; a strip without a polar adds the lattice's moment of its camber line. Where `Cm` stops falling with alpha and rises, the airplane pitches up. Below stall, with polars of the lattice's own slope, it is `volar solve --polars`' with the same side file to 0.004 on `test.avl`: both count a polar's `cm` once. A deflected control adds the moment that the lattice gives its section, unless the side file has a `flap` table for it, whose polars have it. Bodies are left out, so on a model with a fuselage compare `Cm`'s change with alpha, not its zero.
- `stalled` counts the strips past their polar's largest lift. `--json` names them.
- `on_branch` is `yes` when the state continues the one before it and `no` when it is the nearest solution found (see the method below).
- `message` says why a state has no solution. Its row stays, and the exit code is 1.

Start below stall. Each state starts from the one before, so angles that go up past stall and back down (`--alpha 0:20:21,20:0:21`) show the lift coming back later than it was lost.

In VS Code, **VOLAR: Show Stall Curve** draws the table, with `--damping`'s columns as a second plot under it.

### The lift that the airplane can hold

The curve above keeps every control where the run case has it, so its largest lift comes with whatever pitching moment is left over. `--cm-zero CONTROL` (T3448) has that control hold `Cm`, about the run case's reference point, at zero at every angle, and prints its deflection in a column `trim(CONTROL)` before `message`. On `test.avl` as above (`volar stall test.avl --alpha 0:20:11 --cm-zero elevator`):

| alpha | `CL`, elevator at 0 | its `Cm` | `CL`, held | elevator |
|------:|--------------------:|---------:|-----------:|---------:|
| 0 | 0.741 | 0.349 | 0.835 | 12.37 |
| 8 | 1.176 | 0.103 | 1.203 | 3.71 |
| 10 | 1.219 | 0.012 | 1.222 | 0.44 |
| 12 | 1.229 | -0.090 | 1.206 | -3.33 |
| 20 | 0.803 | -0.460 | 0.690 | -19.60 |

- Each deflection is found by the secant from the one before, every try decambered from the state before (`volar_aero::decamber::stall_sweep_held`). A row is the one that `--control` gives at that deflection on the same branch.
- Where stall starts is looked for between the angles with the moment held there too.
- With polars of the lattice's own slope the deflections are those of `volar derivs --cm-zero` within 0.1 deg at 0 deg and 0.22 deg at 6 deg, the gap of AVL's near field described below.
- An angle where no deflection up to 60 deg does it, or where the moment jumps over zero as strips change their branch, has a message that names the least moment found, and the exit code is 1. Its `CL_lattice` is that of the control as the run case has it.
- `--cg X` (T3453) puts the center of gravity at another x, as the run case's `X_cg` does, with or without `--cm-zero`. On `test.avl` the largest held `CL` is 1.222 with it at 0.5 and 1.134 at 0.2 ([recipe](cli-recipes.md#what-does-a-forward-center-of-gravity-cost-in-lift)). Several places, `--cg 0.2:0.5:4` (T3455), give a table with a row for each: the largest `CL`, its angle and where stall starts.
- `--cm-zero elevator=-10:15` (T3480) gives the control's stops, in degrees. The rows stay the same; a line on stderr and the `stops` of `--json` name the angles at which it stays within them and the largest `CL` that it holds there. On `test.avl` with the center of gravity at 0.2 the elevator reaches -10 between 8 and 10 degrees, so that the 1.134 above is out of reach and 1.115 is left.
- With several deflections of another control (`--control flap=0,10,20`) each has its own trimmed curve.
- A control with a `flap` table (T3452) takes its strips' polars along: each try reads the table at its own deflection. An angle that needs more than the table has gets a message with the table's first and last deflection.

### Past the end of the polars

XFOIL's and most measured polars end a few degrees past stall, and a state whose strips see more says `is outside its polar's range`. `--extend-polars` (T3461) carries each table that ends past stall on to 90 degrees either way with Viterna and Corrigan's formulas, to a long flat plate's drag of 2 and no lift ([polars.md](polars.md)). The tables' own rows stay, so a state whose strips stay inside them keeps its numbers. On `test.avl` with a polar that stalls at 14 deg and ends at 20 (`volar stall test.avl --polars deep.polars --alpha 0:34:18`, `tests/data/polars`):

| alpha | `CL`, the table alone | `CL`, `--extend-polars` | `CDvis` |
|------:|----------------------:|------------------------:|--------:|
| 8 | 1.160 | 1.160 | 0.091 |
| 14 | - | 1.093 | 0.294 |
| 20 | - | 1.199 | 0.482 |
| 30 | - | 1.262 | 0.928 |
| 34 | - | 1.230 | 1.169 |

- The rows past the table are made up. A line on stderr says from which angles, and `--json` has them as `extended_polars`, with the strips that see such an angle in each state's `made_up` (T3469); the summary on stderr counts these states, gives their angles and says whether the largest `CL` is one of them. Use them for what a deep stall looks like, not for its last percent.
- The lift may climb again far past the stall, as a flat plate's does, and pass its peak there, 5 degrees or more past it. The summary and `--json` (`first_peak`, T3473) then also have the lift at the stall itself: the largest before the first fall of 5 %, the rule that tells a section's stall. A table over several deflections or places of the center of gravity has it in the columns `first_peak` and `alpha_first_peak`, where one of its rows has such a peak. The table below tells how far it depends on the step of the angles.
- A table that ends before its section stalls stays as it is, and the line counts it. A `flap` table goes on with all of its polars or with none.
- Past about 40 deg of a wing's angle no state is found, and the row has a message. The method's effective angle is the cause. On a long wing a section meets the flow at the wing's own angle `a`, but `cl / a0 + alpha0 - delta` is `tan a` less a small part of the lift there: 0.7 deg too much at 20 deg, 2 at 30, 5 at 40 and 27 at 56, where the strips run off the polar's end at 90 (`decamber_section_angle.rs`). Below 15 deg it is within half a degree.

The first peak by the step of the angles, from 0 to 30 deg on the same model with its flap up and down (`--control flap=0,5,10`):

| `flap` | 2 degrees | 1 degree | 0.5 degrees | 0.25 degrees |
|---|---|---|---|---|
| 0 | 1.2214 at 6 | 1.2214 at 6 | 1.2214 at 6 | 1.2228 at 6.25 |
| 5 | 1.1855 at 4 | 1.1880 at 3 | 1.1914 at 3.5 | 1.1914 at 3.5 |
| 10 | none | 1.1558 at 1 | 1.1584 at 0.5 | 1.1590 at 0.75 |

The step moves its `CL` by no more than 0.006 and its angle by no more than the step itself. With the flap at 10 deg the wing stalls from 0 deg on, and steps of 2 deg pass over the peak: the lift is then the largest at the first angle, which is no peak. Start a sweep a few degrees below the stall.

### Roll damping past stall

`--damping` adds `Clp`, the roll damping about the stability axis per p'b/2V, and one column `Cl_d(NAME)` per control, its rolling moment per degree, before `message`. They are the derivatives of the rolling moment of the strips' lift with every strip held to its polar. On `test.avl` as above:

| alpha | `Clp` | `Cl_d(aileron)` |
|------:|------:|----------------:|
| 0 | -0.514 | 0.00798 |
| 5 | -0.343 | 0.00506 |
| 10 | -0.092 | 0.00089 |
| 15 | 1.971 | -0.01387 |
| 20 | 4.168 | 0.00609 |

- Where `Clp` is positive a roll drives itself (autorotation), and with a negative aileron column the ailerons work the wrong way: the strip that goes down stalls further and loses lift.
- They hold for small changes about the state, on the branch it is on.
- Without stall, with polars of the lattice's own slope, they are `volar derivs`' within 0.3% at 0 deg. At higher angles that command's fall behind, 1 to 2% at 6 deg and 3 to 4% at 12 deg on `test.avl`: AVL's wake follows the x axis, so in its forces the downwash takes a part of the lift that grows with the angle.
- The strips' drag is left out.
- A state without a solution, or at the very peak where the equations have no slope, has empty cells (null with `--json`).
- A control with a `flap` table gets no column, since its strips' polars change with the deflection, and a line on stderr says so.
- A model with `iYsym` is refused: it has no roll.

From Python, `setup.stall(alphas, polars=FILE)` gives the same curve and every strip's lift, decambering and effective angle as numpy arrays (`python/volar-py/README.md`).

### The rate a dropped wing settles at

`volar_aero::autorotation::autorotation` (T3381) finds the steady roll that a stalled wing gets into once something has dropped one side: from rate zero it follows the strips through steps of 0.01 in p'b/2V, each state decambered from the last, to the first rate where their rolling moment stops driving the roll on. It gives that rate, the roll damping there, which is negative, and the rate from which the roll is driven at all: past stall `Clp` at rate zero can still be negative while a larger push, a gust or a wing drop, sets the roll off. On a rectangular wing of aspect ratio 8 with the rounded polar of `crates/volar-aero/tests/autorotation.rs` there is no such rate up to 16 deg, and at 25 deg the wing settles at a p'b/2V of 0.33 to either side. In between, while its strips stall one after the other, the first rate that holds is often a small one, 0.03 to 0.1, and a harder push would take the wing past it to a faster one.

`volar stall --autorotation` prints it for the right wing dropped and for the left, in the columns `p'b/2V_right`, `from_right`, `p'b/2V_left` and `from_left` before `message`, and names on stderr the least angle from which on every angle given has such a rate (T3417). On the same wing (`tests/data/dropped-wing`), `volar stall wing.avl --alpha 12:28:9 --autorotation` finds, for the right:

| alpha | steady p'b/2V | driven from |
|------:|--------------:|------------:|
| 12 | none | none |
| 14 | none | none |
| 16 | none | none |
| 18 | 0.04 | 0.01 |
| 20 | 0.05 | 0.00 |
| 22 | 0.15 | 0.05 |
| 24 | 0.07 | 0.06 |
| 26 | 0.39 | 0.08 |
| 28 | 0.43 | 0.00 |

Past stall a rate belongs to the angles that lead to it, as the lift does: in steps of 1 deg the wing settles at 0.33 at 25 deg, as above, and the numbers between 17 and 24 deg are others too. The left wing's rates are these with a minus sign, as long as the wing flies without sideslip and with its ailerons at zero. Empty cells (null with `--json`) mean that every roll dies out. With only the rate empty, the roll drives itself but no steady one was found, and a line on stderr says why. `--json` also has the damping at the rate and how far each search came. With several deflections of one control, or a model with `iYsym`, the option is refused.

- It is quasi-steady: a steady roll about the stability axis at a constant angle of attack. A real section stalls and recovers with a lag, and a spin also yaws.
- The strips' drag is left out, as in `Clp`.
- A tip that goes down sees a much larger angle: at a p'b/2V of 0.4 about 22 deg more. The polars must reach that far, and to negative angles for the other tip; the search says where it stopped if they do not.
- Where a strip stalls or recovers right at the rate, the moment jumps through zero and the wing hangs at the jump, without a damping.
- Below stall it is the rate that the ailerons hold, `-Cl/Clp`.

## The method

Mukherjee and Gopalarathnam's decambering, one variable per strip:

1. Each strip gets a small change of camber `delta`, which turns the normals of its control points. The lattice's lift is linear in it, so one matrix gives every strip's change (`Prepared::strip_camber`, `StripCamber::matrix`).
2. A strip's effective angle is `cl / a0 + alpha0 - delta`, with the slope `a0` and zero-lift angle `alpha0` of its polar. A polar that goes far past stall has zero lift again near 90 and 180 degrees: the angle nearest to 0 where the lift rises through zero counts.
3. Newton's method finds the `delta` of every strip that puts its lattice lift on its polar at that angle (`decamber`).

A strip's polar is read at its own Reynolds and Mach numbers and blended from the two sections beside it (`strip_sections`). A strip with a polar on one side only takes that one whole. With the side file's `swept` line, simple sweep theory turns the polar into the streamwise strip's: angles times the cosine of the sweep, coefficients times its square. With `--karman-tsien`, whose tables are measured at Mach 0, each table's lift and moment are taken to the strip's Mach number at the same angle (`karman_tsien_polar`), a flap table's too.

Past stall more than one solution can fit. `--decamber` follows the one that comes from 0 deg, a degree at a time, and a warning on stderr says so when a strip is past its largest lift. At a sharp peak or inside a stall jump the steps can stop short of a solution. Then the strips' equations are followed through the polars' rows, from the last state and from states near it, to those that fit, and where none is near, the state is also solved with a few percent more or less lift and brought back from there. Of the solutions found, `volar` takes the one whose strips' decambering changes least in sum from the last state's, and prefers one that keeps a symmetric wing's stall symmetric: most strips stay where they were, so the lift stays in line with the angles beside it. The warning calls it the nearest found, and the next degree goes on from the state before it.

So past stall a state depends on the steps that led to it. `volar solve --decamber`, `volar stall` with angles in whole degrees from 0 and Python's `Prepared.stall` with the same angles give the same lift to the last bit; `volar stall` with other steps can find another solution at an angle past stall.

## Flaps

A flap that moves changes where its strips stall. A line `flap CONTROL, 0 = up.csv; 10 = ten.csv; 20 = twenty.csv` in the side file gives a control one polar per deflection, in degrees, all with the same rows of alpha. `volar stall` and `--decamber` then put each strip the control moves on the polar of its own deflection, and the other strips stay on their sections' polars. On a flat wing with a flap on its outer half (`tests/data/flap-tables`), `volar stall wing.avl --alpha 0:20:11` with `--control flap=0` and then with `--control flap=10` finds:

```text
flap=0
volar stall: largest CL 1.31265 at alpha 18.0000 deg
volar stall: stall starts at alpha 16.7500 deg, on strip 2 (Wing, y 0.0861)
flap=10
volar stall: largest CL 1.45629 at alpha 16.0000 deg
volar stall: stall starts at alpha 16.0000 deg, on strip 8 (Wing, y 1.8040)
```

One run takes several deflections: `volar stall wing.avl --alpha 0:20:11 --control flap=0:20:5` writes a row for each, with the largest `CL`, its angle, the angle where stall starts and the strip it starts on (here to four digits):

```text
flap,CLmax,alpha_CLmax,alpha_stall,strip,failed,message
0,1.3126,18,16.7500,2,0,
5,1.3726,18,16.4609,2,0,
10,1.4563,16,16,8,0,
15,1.4391,16,15.2031,8,0,
20,1.5286,16,14.4062,8,0,
```

Each row is what a run with that one deflection finds. `failed` counts the angles without a solution, and `message` names them. `CLmax` is the largest at the angles given. A list such as `flap=0,10,25` works too, for one control at a time.

Past the start of stall the lift goes up and down by about 0.01 as one strip after another stalls, so the largest `CL` depends on the step of the angles:

| Flap, degrees | 2 degrees | 1 degree | 0.2 degrees | 0.05 degrees |
|---|---|---|---|---|
| 0 | 1.3126 | 1.3316 | 1.3397 | 1.3394 |
| 5 | 1.3726 | 1.4087 | 1.4090 | 1.4104 |
| 10 | 1.4563 | 1.4574 | 1.4614 | 1.4614 |
| 15 | 1.4391 | 1.4912 | 1.4985 | 1.5034 |
| 20 | 1.5286 | 1.5286 | 1.5301 | 1.5426 |

Steps of 1 degree come within 0.015 of the finest, and steps of 2 degrees within 0.07. The start of stall does not depend on the step: it is found between the angles.

`--refine` (T3487) takes the step out: it solves a second sweep, in steps of 0.05 degrees, about the angle where the first one has the largest lift. On this wing steps of 5, 2, 1, 0.5 and 0.2 degrees then all give the last column's numbers, at 17.25, 17.15, 16.4, 16.55 and 15.5 deg (`stall_refine.rs`). The second sweep starts at the last of your angles below the peak where no strip has stalled, because such a state has one solution, whatever came before it. It ends at the first of them a degree or more past the peak, and 5 degrees past it at most. So the angles need only tell where the peak is. Where strips are stalled at all of them, the search starts from such a state, and the line says so (`from_stalled` in `--json`, T3490): the flap at 10 deg above in steps of 2 deg gets 1.2657 at 21.85 deg that way, and from -6 deg on 1.1590 at 0.75. The rows stay those of your angles. The number is a line on stderr, `refined` in `--json` (with its angle and the sweep's ends `from` and `to`), and the columns `refined` and `alpha_refined` in a table over deflections or places of the center of gravity. Where the lift climbs again far past the stall, it is the first peak's.

The flap adds lift, and stall starts earlier, just inside it. A deflection between two of the table's gets the straight line between their rows, and one outside the table is an error that names the strip (in a run over several, its row's message). `volar check wing.avl` lists the tables. The other commands refuse a side file with `flap` lines, and so do these two when it has the `swept` line.

## Design variables

A run case with velocity 0 gives every strip the Reynolds number 0: the tables are then read at their lowest one, and the warning says so.

A run case that needs trim is trimmed first with the file's own drag. `volar stall --trim-with-polars` trims it with the section polars instead, as `volar trim --polars` does, so below stall `CL_lattice` at the trimmed angle is that command's `CLff`. A side file with flap tables can't be read by a trim and is refused.

`volar stall FILE.avl --alpha LIST --design NAME=VAL` twists the wing with a `DESIGN` line of the geometry, as AVL's design variables do, at every angle and in the trim, so a sweep per value shows what washout does to stall. `volar solve --decamber` takes it too. The option may be given once per variable. In the library, `Prepared::twisted` builds the twist into a setup.

## Limits

- In `volar solve --decamber`, AVL's listings above the block take a flapped strip's profile drag from its sections' polars, not from the flap table.
- The strips are solved, the listings are not: CLtot, the moments and the derivatives above the block stay the lattice's.
- Drag and moments past stall are the polars' at the strip's lift in `volar solve --polars`, which knows no stalled side; read them only before stall. The `CDvis` of the block and of `volar stall` holds past it.
- An effective angle outside a polar's rows is an error that names the strip. Give the polar more rows.
- Far past stall no solution may be found, or only after many seconds on a model with many strips; the error names the angle where it stopped. AVL's plane with a polar that peaks at 22.5 deg solves to 31 deg, b737 with it to 20 deg.
- With `--json` each case has the same numbers, unrounded, and the airplane's lift and profile drag in `decambered` ([cli-json.md](cli-json.md)).
- Bodies and the flow separated from a stalled strip have no effect on the others beyond the lattice's.
- AVL's force options (`--trailing-legs`, `--no-profile-drag`, `--body-velocity` of `volar solve`) don't apply, and `volar stall` has none. They change which forces on the vortices are summed. The strips' lift here is their circulation's in the Trefftz plane, whatever those are, and the drag is the polars'.

## In the library

`volar_aero::decamber` also has an angle of attack sweep with CLmax and the onset of stall (`stall_sweep`, `stall_onset`; `DecamberOptions::follow` switches the search for unreached states on), the lift's derivatives at a stalled state (`state_derivative`) and the roll and pitch damping from them (`StateDerivative::moment`; the pitch damping of a wing alone comes out a quarter too small, since each strip's moment about its own quarter chord is left out), flap tables (`FlapTable`, from a side file's `flap` lines with `volar_aero::side_flaps`, see [polars.md](polars.md)) and the block itself (`stall_listing`). `volar_cli::decambered::decambered_state` is what `--decamber` calls, and `volar_cli::stall_table::stall_table` what `volar stall` calls.
