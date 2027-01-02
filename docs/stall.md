# The lift curve past stall

`volar stall` (VOLAR's own, not in AVL) shows what a wing does past stall: how much lift it reaches, where it stalls first, what of that lift the airplane can hold in trim, and how it rolls there. It holds every strip's lift to its section polar, one angle of attack after the other. How that works is on [its own page](decambering.md), with `volar solve --decamber`, which does it for one state; [its limits](decambering.md#limits) are this command's too.

| You want | Option |
|---|---|
| the largest lift and where stall starts | [`--alpha`](#reading-the-table), and [`--refine`](#the-largest-lift-by-the-step-of-the-angles) to be free of the step of the angles |
| the angle that carries a given lift, with its drag and moment | [`--at-cl`](#the-angle-for-a-given-lift) |
| the angle that carries the airplane at a given speed | [`--at-speed`](#the-angle-for-a-given-lift) |
| the lift with the elevator holding the moment | [`--cm-zero`](#the-lift-that-the-airplane-can-hold), `--cg` |
| angles past the end of the polars | [`--extend-polars`](#past-the-end-of-the-polars) |
| flaps up and down | [`--control flap=0,10,20`](#flaps) |
| whether the ailerons still work | [`--damping`](#roll-damping-past-stall) |
| what a dropped wing does | [`--autorotation`](#the-rate-a-dropped-wing-settles-at) |
| washout | [`--design`](#design-variables) |
| the whole drag of the lifting surfaces | [`--induced-drag`](#induced-drag) |

## Reading the table

`volar stall FILE.avl --alpha 0:20:21` solves one angle of attack after the other and writes a CSV; the side file is NAME.polars beside the model, or `--polars FILE`. The largest lift and the angle where stall starts, found to 0.01 deg between the angles given, follow on stderr. On AVL's `test.avl` with a polar that stalls at 19 deg on the wing and the stabilizer (`tests/data/polars/stall.polars`), `volar stall test.avl --alpha 0:20:5`:

```
alpha,CL,CL_lattice,CDvis,Cm,stalled,on_branch,message
0,0.7000734501403876,0.8061249063438991,0.01777597143043266,0.3190793671135932,0,yes,
5,1.0213400145559006,1.2844874155869233,0.028864439703615536,0.2009897269991874,0,yes,
10,1.2099995251175364,1.7530742000026236,0.04590025937270334,0.016570512474109032,0,yes,
15,1.2019254470838794,2.208319031221161,0.07086753187176639,-0.23359101080782504,14,yes,
20,1.0071723448442775,2.6467572211926176,0.10434788861402296,-0.46048740587157677,20,no,
```

```
volar stall: largest CL 1.21000 at alpha 10.0000 deg
volar stall: stall starts at alpha 10.9082 deg, on strip 6 (Wing, y 2.1737)
```

- The largest `CL` is that of the angles given. At the least or the largest of them it may be larger beyond, and a line on stderr says so, with `CLmax_at_end` in the JSON (T3485): start below stall and go past it. Where the next angle given has no solution, the line of the largest `CL` says on which side, `with no solution at the next angle above` (T4032): it may be larger there.
- `CL` is the lift of the whole airplane from the decambered strips, on the file's `Sref`: the sum of `cl` times each strip's area seen from above. `CL_lattice` is the lattice's own without stall, the `CLff` of `volar solve` at that angle, so the two can be set beside a solve's totals.
- `CDvis` is the profile drag, from each strip's polar at the angle its section sees, so a stalled strip has the drag of the far side of its lift peak. A strip without a polar has its `CDCL` line's drag, or none. Like `CL` it is on `Sref`. It leaves out the [induced drag](#induced-drag).
- `Cm` is the pitching moment about the run case's reference point, nose up, on `Sref` and `Cref`. Each strip's lift, profile drag and induced drag (from the Trefftz plane) act at its quarter chord, and its polar's own `cm` is added; a strip without a polar adds the lattice's moment of its camber line.
- Where `Cm` stops falling with alpha and rises, the airplane pitches up. Below stall, with polars of the lattice's own lift, `2 pi sin(alpha)`, it is `volar solve --polars`' with the same side file to 0.004 on `test.avl`: both count a polar's `cm` once.
- A deflected control adds the moment that the lattice gives its section, unless the side file has a `flap` table for it, whose polars have it.
- Bodies are left out, so on a model with a fuselage compare `Cm`'s change with alpha, not its zero.
- `stalled` counts the strips past their polar's largest lift. `--json` names them.
- `on_branch` is `yes` when the state continues the one before it and `no` when it is the nearest solution found ([the method](decambering.md#the-method)). An angle that has no solution that way is tried from the next angle that has one too (T4033), and has `no` as well: its `warning` in the JSON then says `comes back along the branch from alpha 6.000 deg`.
- `message` says why a state has no solution. Its row stays, and the exit code is 1.

Below stall `CL_lattice` is close to the `CLtot` of `volar solve` but not equal to it, with or without a fuselage (T3000). The first run case of each sample at a few angles of attack:

| Sample | Alpha | `CLff` | `CLtot` | Difference | Bodies | Wake along the airplane | The rest |
|--------|------:|-------:|--------:|-----------:|-------:|------------------------:|---------:|
| bd | 0 | 0.4354 | 0.4368 | 0.0014 | 0.0000 | 0.0000 | 0.0014 |
| bd | 4 | 0.8115 | 0.8153 | 0.0038 | 0.0001 | -0.0011 | 0.0048 |
| bd | 8 | 1.1815 | 1.1872 | 0.0058 | 0.0001 | -0.0045 | 0.0101 |
| supra | 8 | 1.1239 | 1.1242 | 0.0003 | 0.0000 | -0.0032 | 0.0034 |
| b737 | 4 | 0.7973 | 0.7937 | -0.0036 | 0.0000 | -0.0015 | -0.0021 |
| b737 | 8 | 1.2761 | 1.2617 | -0.0143 | 0.0000 | -0.0079 | -0.0064 |

- The bodies of bd and supra carry at most 0.0001 of lift: a slender body that closes at its tail makes a moment and hardly any force. So the stall table loses nothing by leaving them out of `CL`.
- AVL's wake leaves along the airplane's axis, not along the wind, which takes `CDff sin(alpha)` off `CLtot`.
- The rest is what the vortices' own flow does to the bound legs where a surface bends or is swept ([near-field force](theory/induced-force.md)).

Start below stall. Each state starts from the one before, so angles that go up past stall and back down (`--alpha 0:20:21,20:0:21`) show the lift coming back later than it was lost.

In VS Code, **VOLAR: Show Stall Curve** draws the table, with `--damping`'s columns as a second plot under it.

## Induced drag

`--induced-drag` (T3726) adds the column `CDind` before `message`, the induced drag of the strips' decambered lift: each strip's lift is turned back by half the downwash that the wake of all the strips makes far behind it, as in AVL's Trefftz plane. With `CDvis` it is the drag of the lifting surfaces. On `test.avl` as above (`volar stall test.avl --alpha 0:20:21 --control elevator=0 --induced-drag`), beside what the usual formula `CL² / (π A e)` gives with the `e` of 0.9977 that `volar solve` prints at 4 deg:

| alpha | `CL` | `CDvis` | `CDind` | by the formula |
|------:|-----:|--------:|--------:|---------------:|
| 0 | 0.700 | 0.0178 | 0.0130 | 0.0125 |
| 4 | 0.966 | 0.0262 | 0.0242 | 0.0238 |
| 8 | 1.154 | 0.0383 | 0.0355 | 0.0340 |
| 10 | 1.210 | 0.0459 | 0.0402 | 0.0374 |
| 12 | 1.238 | 0.0547 | 0.0438 | 0.0391 |
| 16 | 1.188 | 0.0765 | 0.0466 | 0.0360 |
| 20 | 0.969 | 0.1057 | 0.0490 | 0.0240 |

Well below stall the two agree to 5 percent, and just before it, at 10 deg, to 8. Past it some strips have lost their lift and others have not, and the lift along the span has steps that leave strong vortices, so the formula is far too low.

- `--json` has it as `CDind` at each point, null without a solution.
- A line on standard error, and `best_glide` in the JSON, give the largest `CL / (CDvis + CDind)` of the angles (T3734): `volar stall test.avl --alpha=-6:20:27 --control elevator=0 --induced-drag` says `best glide CL/CD 23.39 at alpha -2.0000 deg`. At the least or the largest angle the line says that it may be better past it. `--refine` looks for it in steps of 0.05 degrees too, where there are angles on both sides (T3735), and adds `in steps of 0.05 deg from alpha -3.0000 to -1.0000 deg the best glide CL/CD is 23.43 at -1.6500 deg` and `refined` in `best_glide`. The path is `atan(1 / (CL/CD))` steep, here 2.44 degrees down (T3925). The drag of bodies and the run case's `CDo` are not in it, so a whole airplane glides less far. Beside an angle without a solution it says `with no solution at the next angle below`, and `no_solution` in the JSON has the side (T4032): the glide may be better there. The glide that stays up longest, below, has the same words.
- With a mass, a gravity and a density, the run case's or the mass file's, one more line says how fast to fly it (T3981): `the run case's weight flies that best glide at speed 0.596353 and sinks at 0.0254307`, in the run case's units, here for a mass and a gravity of 1. Lift and drag together carry the weight on a straight path with the wings level: `V = sqrt(2 m g / (rho Sref sqrt(CL^2 + CD^2)))`, and it sinks at `V sin(atan(CD/CL))`. `best_glide` and its `refined` have them as `speed` and `sink`. The polars are still read at the Reynolds numbers of the run case's own velocity; `--own-speed` reads them at each angle's.
- The next line is the glide that stays up longest (T3984), for the run case's weight: `it stays up longest at speed 0.492212, sinking at 0.0233216 at alpha 2.0000 deg`. It is slower than the best glide and at a larger lift, where the sink rate `V CD / sqrt(CL^2 + CD^2)` of the angles given is the least, and `least_sink` in the JSON. With `--refine` a second line looks between the angles too, in steps of 0.05 degrees (T3989), `refined` in `least_sink`: `in steps of 0.05 deg from alpha 1.0000 to 3.0000 deg it stays up longest at speed 0.49921, sinking at 0.0232915 at 1.6500 deg`. About the least the sink rate hardly changes, but the speed for it does: 1.4 % here. These steps are solved upwards from an angle without stall, so they find the same glide where your own angles run down from past the stall and the wing has not recovered yet.
- `--speed-polar` (T3985) has the two at every angle, in the columns `speed` and `sink` after `CDind`, with `--other-drag`'s drag too: a glider's speed polar. The cells are empty at an angle that does not lift, and without a mass and a gravity the option is refused.
- `--own-speed` (T4005) reads each angle's polars at the Reynolds numbers of the speed that the airplane flies at there, for a side file with polars at several Reynolds or Mach numbers. The lift and the drag at a speed give another speed, whose polars give another lift, so each angle is solved again until the speed stays within 1e-10 (`volar_aero::decamber::stall_sweep_flown`). The speed is that of the steady glide, with the induced drag and `--other-drag`'s, whether `--induced-drag` is given or not. The column `own_speed` has it, in the run case's units, and a line says from where to where it goes. All else in the table follows: the largest lift, the start of stall, the best glide, the steps of `--refine`, the roll damping. An angle that does not lift keeps the run case's velocity, with an empty cell. Polars given at several Mach numbers are read at the one of each angle's speed too (T4011): the largest lift and the drag go with it. The vortex lattice keeps the run case's Mach number everywhere, and with it the lift short of stall; so do polars of one Mach number, and with `--karman-tsien` all. Where one of these Mach numbers is above 0.2 and the speed of an angle has one that is more than 0.05 off, a warning gives those of the slowest and the fastest angle (T4007) and says what keeps the run case's. Without a velocity, a mass and a gravity the option is refused. Where a polar's lift jumps between two Reynolds numbers a speed may not settle; the row's message then says so. Without the option, a warning names it (T4009) where the best glide or the least sink rate is flown at less than two thirds or more than one and a half times the run case's velocity, and the polars have several Reynolds or Mach numbers.
- `--other-drag` (T3972) counts the run case's `CDo` in that glide too, and `--other-drag=0.02` the number given: the drag coefficient, on `Sref`, of what has no strips, such as a fuselage or a landing gear, the same at every angle. The best glide gets smaller and comes at a larger lift: with 0.02 the command above, with `--refine`, says 14.05 at 1.7000 deg. `best_glide` in the JSON has it as `other_drag`. The table's `CDvis` and `CDind` stay as they are. A `CDo` that holds the wing's own profile drag, as AVL's run cases often do, counts that twice beside the polars, so give the number without it. Without the option a line says so where the run case has a `CDo` (T3978): "the run case's CDo of 0.017 is not counted in the best glide: --other-drag counts it".
- Bodies are left out, and so is what the drag does to `Cm`, which `Cm` counts already.
- A table over several deflections or places of the center of gravity (T3992) has no column for `CDind`, but each row has its best glide, `best_glide` and `alpha_best_glide`, and with a mass and a gravity its least sink rate, `least_sink` and `alpha_least_sink`; with `--refine` also those in fine steps, `refined_glide` and `refined_sink`. In the JSON each row has its own `best_glide` and `least_sink`, and on standard error its own lines. `--speed-polar` goes there with `--json` alone (T3999), where each row's `points` have `speed` and `sink`; the table has no column for them.

## The lift that the airplane can hold

The curve above keeps every control where the run case has it, so its largest lift comes with whatever pitching moment is left over. `--cm-zero CONTROL` (T3448) has that control hold `Cm`, about the run case's reference point, at zero at every angle, and prints its deflection in a column `trim(CONTROL)` before `message`. On `test.avl` as above (`volar stall test.avl --alpha 0:20:11 --cm-zero elevator`):

| alpha | `CL`, elevator at 0 | its `Cm` | `CL`, held | elevator |
|------:|--------------------:|---------:|-----------:|---------:|
| 0 | 0.700 | 0.319 | 0.786 | 11.94 |
| 8 | 1.154 | 0.098 | 1.179 | 3.73 |
| 10 | 1.210 | 0.017 | 1.214 | 0.64 |
| 12 | 1.238 | -0.073 | 1.219 | -2.87 |
| 20 | 1.007 | -0.460 | 0.892 | -20.33 |

- Each deflection is found by the secant from the one before, every try decambered from the state before (`volar_aero::decamber::stall_sweep_held`). A row is the one that `--control` gives at that deflection on the same branch.
- Where stall starts is looked for between the angles with the moment held there too.
- With polars of the lattice's own lift the deflections are those of `volar derivs --cm-zero` within 0.1 deg at 0 deg and 0.22 deg at 6 deg, the gap of AVL's near field described under [roll damping](#roll-damping-past-stall).
- An angle where no deflection up to 60 deg does it, or where the moment jumps over zero as strips change their branch and no branch beside the jump goes through it (each is followed 0.27 deg past the jump), has a message that names the least moment found, or the jump (`Cm jumps from 0.0047 to -0.0087 at 0.09 deg`), and the exit code is 1. Its `CL_lattice` is that of the control as the run case has it.
- Without stops a line on stderr says between which angles about the largest lift the control holds the moment, and why not at the next one (`flap holds the pitching moment at zero from alpha 0.0000 to 11.0000 deg; at 12.0000 deg: strip 1: ...`).
- `--cg X` (T3453) puts the center of gravity at another x, as the run case's `X_cg` does, with or without `--cm-zero`. On `test.avl` the largest held `CL` is 1.219 with it at 0.5 and 1.131 at 0.2 ([recipe](cli-recipes.md#what-does-a-forward-center-of-gravity-cost-in-lift)).
- Several places, `--cg 0.2:0.5:4` (T3455), give a table with a row for each: the largest `CL`, its angle and where stall starts.
- `--cm-zero elevator=-10:15` (T3480) gives the control's stops, in degrees. The rows stay the same; a line on stderr and the `stops` of `--json` name the angles at which it stays within them and the largest `CL` that it holds there.
- On `test.avl` with the center of gravity at 0.2 the elevator reaches -10 between 8 and 10 degrees, so that the 1.131 above is out of reach and 1.093 is left.
- A table over several deflections or places of the center of gravity has it in the columns `CLmax_stops` and `alpha_CLmax_stops`, empty in a row where the control holds the moment between its stops at no angle (T3483).
- With several deflections of another control (`--control flap=0,10,20`) each has its own trimmed curve.
- A control with a `flap` table (T3452) takes its strips' polars along: each try reads the table at its own deflection. An angle that needs more than the table has gets a message with the table's first and last deflection.

A control on the wing itself often holds the moment at two deflections (T3533), and a sweep finds the one its first angle leads to, so sweep down as well as up. At the largest `CL` of its curve the command looks for the other one and says on stderr where it has 1 % more lift or more (`also_held` in `--json`, T3539). For the sweep up from 0 to 10 deg below that is 2.5310 deg with a `CL` of 1.21789, and a sweep that begins at 10 deg from a run case with that flap gives the other two columns (at 6 deg it finds no flap). The flap of `test.avl`, with `stall.polars`:

| alpha | flap, sweeping up from 0 deg | its `CL` | flap, sweeping down from 12 deg | its `CL` |
|------:|-----------------------------:|---------:|--------------------------------:|---------:|
| 1 | -33.68 | -0.627 | 40.55 | 0.625 |
| 4 | -30.74 | -0.245 | 29.23 | 0.890 |
| 8 | -26.42 | 0.317 | 12.72 | 1.151 |
| 10 | -21.95 | 0.673 | 2.53 | 1.218 |
| 11 | -16.94 | 0.923 | -5.38 | 1.187 |

At 10 deg `Cm` is zero at both flaps and 0.039 at -10 deg between them. That hump gets lower as alpha grows, the two deflections meet between 11 and 12 deg, and at 12 deg none is left. The sweep up says something else there: `strip 1 (Wing, y 0.0214): effective alpha 38.1544 deg is outside its polar's range -20 to 36 deg`. The wing's root has left its polar while the search tried other flaps.

When a strip ends a sweep so, give it a polar that goes further past its stall, for a tail at negative angles too, or run it with `--extend-polars`, and the message tells whether the moment can be held: here `Cm -0.0120 is left at -60.00 deg`.

## Past the end of the polars

XFOIL's and most measured polars end a few degrees past stall, and a state whose strips see more says `is outside its polar's range`, or `did not converge`, with the strip that the nearest solution has past its polar's end (T4018), by its number, surface and place (T4023): a strip of the tail behind the edge of a flap can get there at small angles too. The summary on stderr names these angles and the first one's strip in a line (T4031); `-q` keeps it, as all of the summary, and leaves out only the warnings about the model's files and polars (T4039). `--extend-polars` (T3461) carries each table that ends past stall on to 90 degrees either way with Viterna and Corrigan's formulas, to a long flat plate's drag of 2 and no lift ([polars.md](polars.md)). The tables' own rows stay, so a state whose strips stay inside them keeps its numbers. Past stall a long step from one angle to the next can come to another state, one that sees the made-up rows: go up in steps of a few degrees. On `test.avl` with a polar that stalls at 14 deg and ends at 20 (`volar stall test.avl --polars deep.polars --alpha 0:34:18`, `tests/data/polars`):

| alpha | `CL`, the table alone | `CL`, `--extend-polars` | `CDvis` |
|------:|----------------------:|------------------------:|--------:|
| 8 | 1.162 | 1.162 | 0.086 |
| 14 | - | 1.066 | 0.278 |
| 20 | - | 1.184 | 0.435 |
| 30 | - | 1.257 | 0.776 |
| 34 | - | 1.264 | 0.935 |

- The rows past the table are made up. A line on stderr says from which angles, and `--json` has them as `extended_polars`, with the strips that see such an angle in each state's `made_up` (T3469); the summary on stderr counts these states, gives their angles and says whether the largest `CL` is one of them.
- Use them for what a deep stall looks like, not for its last percent.
- The lift may climb again far past the stall, as a flat plate's does, and pass its peak there, 5 degrees or more past it.
- The summary and `--json` (`first_peak`, T3473) then also have the lift at the stall itself: the largest before the first fall of 5 %, the rule that tells a section's stall. A table over several deflections or places of the center of gravity has it in the columns `first_peak` and `alpha_first_peak`, where one of its rows has such a peak. The table below tells how far it depends on the step of the angles.
- A table that ends before its section stalls stays as it is, and the line counts it. A `flap` table goes on with all of its polars or with none.
- On this model a state is found up to 74 deg, and past it the row has a message. On a long wing a section meets the flow at the wing's own angle, and the solver's sections see that angle to 85 deg, with the lift of a polar as steep at zero lift as the lattice's to 1 % (`decamber_section_angle.rs`).
- Any table is used up to 86 deg from its zero lift and no further.

The first peak by the step of the angles, from 0 to 30 deg on the same model with its flap up and down (`--control flap=0,5,10`):

| `flap` | 2 degrees | 1 degree | 0.5 degrees | 0.25 degrees |
|---|---|---|---|---|
| 0 | 1.2219 at 6 | 1.2268 at 7 | 1.2275 at 6.5 | 1.2286 at 6.75 |
| 5 | 1.1979 at 4 | 1.1979 at 4 | 1.1979 at 4 | 1.1979 at 4 |
| 10 | none | 1.1661 at 1 | 1.1661 at 1 | 1.1663 at 1.25 |

Steps of 1 deg or less move its `CL` by no more than 0.004 and its angle by no more than the step itself. With the flap at 10 deg the wing stalls from 0 deg on, and steps of 2 deg pass over the peak: the lift is then the largest at the first angle, which is no peak. Start a sweep a few degrees below the stall.

## Flaps

A flap that moves changes where its strips stall. A line `flap CONTROL, 0 = up.csv; 10 = ten.csv; 20 = twenty.csv` in the side file gives a control one polar per deflection, in degrees, all with the same rows of alpha. `volar stall` and `--decamber` then put each strip the control moves on the polar of its own deflection, and the other strips stay on their sections' polars. On a flat wing with a flap on its outer half (`tests/data/flap-tables`), `volar stall wing.avl --alpha 0:20:11` with `--control flap=0` and then with `--control flap=10` finds:

```text
flap=0
volar stall: largest CL 1.31738 at alpha 18.0000 deg
volar stall: stall starts at alpha 16.6172 deg, on strip 2 (Wing, y 0.0861)
flap=10
volar stall: largest CL 1.45786 at alpha 16.0000 deg
volar stall: stall starts at alpha 15.8516 deg, on strip 8 (Wing, y 1.8040)
```

One run takes several deflections: `volar stall wing.avl --alpha 0:20:11 --control flap=0:20:5` writes a row for each, with the largest `CL`, its angle, the angle where stall starts and the strip it starts on (here to four digits):

```text
flap,CLmax,alpha_CLmax,alpha_stall,strip,failed,message
0,1.3174,18,16.6172,2,0,
5,1.3754,18,16.3281,1,0,
10,1.4579,16,15.8516,8,0,
15,1.4103,14,15.0469,8,0,
20,1.5388,16,14.2422,8,0,
```

Each row is what a run with that one deflection finds. `failed` counts the angles without a solution, and `message` names them. `CLmax` is the largest at the angles given. A list such as `flap=0,10,25` works too, for one control at a time.

The flap adds lift, and stall starts earlier, just inside it. A deflection between two of the table's gets the straight line between their rows, and one outside the table is an error that names the strip (in a run over several, its row's message). `volar check wing.avl` lists the tables. The other commands refuse a side file with `flap` lines, and so do these two when it has the `swept` line.

#### Without a flap table

Without the `flap` line every strip stays on the polar of the section as drawn. Below stall little changes: the lift is the lattice's either way, and `Cm` takes the lattice's own moment of the flap, -0.0109 per degree on a flapped strip, where the polars of this wing's flap table have -0.01. Past stall it is another wing. The same command with and without the line (T3185):

| flap | `CLmax` with the table | without | stall starts at | without | `Cm` at 8 deg | without |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 1.317 | 1.317 | 16.6 | 16.6 | 0.0000 | 0.0000 |
| 5 | 1.375 | 1.369 | 16.3 | 16.2 | -0.0250 | -0.0274 |
| 10 | 1.458 | 1.311 | 15.9 | 14.3 | -0.0500 | -0.0547 |
| 15 | 1.410 | 1.258 | 15.0 | 12.3 | -0.0750 | -0.0821 |
| 20 | 1.539 | 1.196 | 14.2 | 10.0 | -0.1000 | -0.1095 |

A flap raises its section's largest lift, but the polar of the section as drawn doesn't know that: the strips behind the flap reach its largest lift at a smaller angle, so the wing seems to lose lift by its flaps (at 20 deg and alpha 14 the run without the table also has less than half the lift of the angles beside it). Use such a run for angles below the stall, and give the side file a flap table for `CLmax`. `volar stall` warns of it when a strip that a control without a table turns by a degree or more stalls by the largest lift (T3768).

### The largest lift by the step of the angles

Past the start of stall the lift goes up and down by about 0.01 as one strip after another stalls, so the largest `CL` depends on the step of the angles:

| Flap, degrees | 2 degrees | 1 degree | 0.2 degrees | 0.05 degrees |
|---|---|---|---|---|
| 0 | 1.3174 | 1.3344 | 1.3401 | 1.3386 |
| 5 | 1.3754 | 1.4095 | 1.4095 | 1.4095 |
| 10 | 1.4579 | 1.4579 | 1.4610 | 1.4612 |
| 15 | 1.4103 | 1.4882 | 1.5004 | 1.5009 |
| 20 | 1.5388 | 1.5388 | 1.5371 | 1.5437 |

Steps of 1 degree come within 0.015 of the finest, and steps of 2 degrees within 0.1. The start of stall does not depend on the step: it is found between the angles.

`--refine` (T3487) takes the step out: it solves a second sweep, in steps of 0.05 degrees, about the angle where the first one has the largest lift. On this wing steps of 5, 2, 1, 0.5 and 0.2 degrees then all give the last column's numbers, at 17.15, 17, 16.25, 15.95 and 15.8 deg (`stall_refine.rs`).

The second sweep starts at the last of your angles below the peak where no strip has stalled, because such a state has one solution, whatever came before it. It ends at the first of them a degree or more past the peak, and 5 degrees past it at most. So the angles need only tell where the peak is. Where strips are stalled at all of them, the search starts from such a state, and the line says so (`from_stalled` in `--json`, T3490): the flap at 10 deg above in steps of 2 deg from 2 deg on gets 1.2531 at 22.3 deg that way, and from -6 deg on 1.1663 at 1.25. The rows stay those of your angles.

The number is a line on stderr, `refined` in `--json` (with its angle and the sweep's ends `from` and `to`), and the columns `refined` and `alpha_refined` in a table over deflections or places of the center of gravity. A wing that [stalls upside down](#the-rate-a-dropped-wing-settles-at) has its least lift looked for too: a line of its own, and `refined_least`. A table over deflections or places has that wing's least lift in the columns `CLmin` and `alpha_CLmin`, and with `--refine` in `refined_least` and `alpha_refined_least`, where a row has one. Where the lift climbs again far past the stall, it is the first peak's.

With a control's stops as well (`--cm-zero elevator=-10:15`, T3491) a second number is the largest lift that the control holds between them, as `stops.refined` in `--json` and a line on stderr.

Where the control reaches a stop, the angle is found to 0.01 degrees: `test.avl` with the center of gravity at 0.2 holds 1.1081 at 8.72 deg, whatever the step of your angles, where steps of 2 degrees alone gave 1.0933 at 8. Narrow stops that the control passes between two of your angles are looked for between these two (T3497). A table over deflections or places has it in the columns `refined_stops` and `alpha_refined_stops` (T3494).

## The angle for a given lift

`--at-cl` (T3749) looks for the angle at which the strips on their polars carry a given lift coefficient, such as that of level flight at a speed. `volar stall test.avl --polars stall.polars --alpha=-6:20:14 --cm-zero elevator --induced-drag --at-cl 0.8` adds the line

```text
CL 0.8000 at alpha 0.2093 deg, held by elevator 11.7991 deg: CDvis 0.01821, CDind 0.01744, Cm 0.00000, no strip stalled
```

It is solved between the two of your angles that have the lift between them, to 1e-9 in `CL`, so their step doesn't matter. The search goes up from the angle nearest to 0, or down where that one lifts more already: a lift that the wing has once before the stall and once past it is found before. A lift above `CLmax` is told as such, with the largest of your angles' states, and so is one that the lift jumps past at a sharp stall. With `--json` it is `at_CL` ([cli-json.md](cli-json.md)); a table over deflections or places has a line and an `at_CL` for each.

Several lifts, `--at-cl 0.4,0.6,0.8`, or a range as `--alpha` takes it (T3753), give the angles of several speeds in one run: a line for each, in the order given, and with `--json` `at_CL` is then a list of what each has alone.

`--at-speed 30,40` (T3788) takes the speeds themselves, above zero and in the units of the mass file: `CL` is then that of level flight, 2 m g / (ρ V² S), or that over the cosine of the run case's bank angle in a level turn, from the run case's mass, gravity and density as `volar trim --velocity` takes them (a mass or gravity of zero is the mass file's). `volar stall vanilla.avl --polars vanilla.polars --alpha=-6:18:13 --cm-zero elevator --at-speed 36,20`, with a made-up polar that stalls at 14 degrees on both sections of the wing, adds a line for each:

```text
at speed 36: CL 0.8573 at alpha 6.4548 deg, held by elevator 7.4878 deg: CDvis 0.01842, Cm 0.00000, no strip stalled
at speed 20: CL 2.7778: no angle given carries it, the largest CL is 1.1201 at alpha 16.0000 deg
```

At 20 the airplane needs more lift than it has: that speed is below its stall speed. Each state is solved with the polars at the Reynolds numbers of its own speed (T3808): where the side file's polars are given at several, the angle is that of the curve at that speed, not of the one in the table, which stays the run case's. Polars given at several Mach numbers are read at that of the speed too (T4017), while the lattice keeps the run case's. A warning names the speeds whose Reynolds or Mach numbers lie outside the polars. With `--json` it is `at_speed`, one object or a list as `at_CL`, with the `speed` too; so it is with `volar.stall_polar(..., at_speed=[36, 20])` in Python.

## Roll damping past stall

`--damping` adds `Clp`, the roll damping about the stability axis per p'b/2V, and one column `Cl_d(NAME)` per control, its rolling moment per degree, before `message`; then `Cnp` and `Cn_d(NAME)`, the yawing moments of the same roll and controls (T3703), positive for the nose to the right as `volar derivs`' `Cn'`, and `Clr` and `Cnr`, both moments of a yaw rate per r'b/2V (T3706). They are the derivatives of the moments of the strips' forces with every strip held to its polar. On `test.avl` as above:

| alpha | `Clp` | `Cl_d(aileron)` | `Cnp` | `Cn_d(aileron)` | `Clr` | `Cnr` |
|------:|------:|----------------:|------:|----------------:|------:|------:|
| 0 | -0.510 | 0.00793 | -0.062 | -0.00043 | 0.207 | -0.058 |
| 5 | -0.362 | 0.00540 | -0.094 | -0.00064 | 0.285 | -0.067 |
| 10 | -0.141 | 0.00171 | -0.122 | -0.00067 | 0.330 | -0.077 |
| 15 | 0.184 | 0.00081 | -0.153 | 0.00092 | 0.329 | -0.086 |
| 20 | 0.658 | -0.01181 | -0.117 | -0.00042 | 0.250 | -0.092 |

- Where `Clp` is positive a roll drives itself (autorotation), and with a negative aileron column the ailerons work the wrong way: the strip that goes down stalls further and loses lift.
- The command says from which angle on a roll drives itself and each control rolls the other way than below stall, going up from the unstalled angle nearest to 0, and at how many larger angles it does not (T3708; `roll_reversals` with `--json`). A sweep down past a stall upside down has the same going down (T3712: `on down`, and `roll_reversals_down`). A control with less than a tenth of the strongest one's roll there, as a rudder has, is left out.
- They hold for small changes about the state, on the branch it is on.
- Without stall, with polars of the lattice's own lift, `Clp` and `Cl_d` are `volar derivs`' within 0.3% at 0 deg. At higher angles that command's fall behind, 1 to 2% at 6 deg and 3 to 4% at 12 deg on `test.avl`: AVL's wake follows the x axis, so in its forces the downwash takes a part of the lift that grows with the angle.
- `Clp` and `Cl_d` leave out the strips' drag.
- `Cnp` and `Cn_d` count each strip's lift, its profile drag (its polar's) and its induced drag (the Trefftz plane's), and in a roll the lift stands at a right angle to the flow that the strip meets: that of the wing going down leans forward. Without stall `Cnp` is `volar derivs`' within 0.9% and a control's within 0.00013 per degree on `test.avl`, whose swept wing has its induced drag elsewhere in AVL's near field.
- In a yaw the outer wing meets a faster wind: a strip gives the lift of its polar times the speed that its circulation goes with, and its profile drag goes with the square. `Cnr` is the yaw damping: on `test.avl` it grows with the angle, through the stall too. Without stall and drag `Clr` and `Cnr` are `volar derivs`' within 0.2% and 1.8% at 0 deg, 1.9% and 3.9% at 12 deg.
- Where `Cn_d` of the ailerons has the other sign than their `Cl_d`, they turn the nose away from the roll (adverse yaw). With the same sign they turn it towards the wing that drops, which starts a spin: taken 2 degrees at a time `test.avl` does so at 12 and 14 deg and again from 18 deg on, where the ailerons roll the wrong way and still turn the nose as before.
- A state without a solution, or at the very peak where the equations have no slope, has empty cells (null with `--json`).
- A control with a `flap` table also changes its strips' polars, by the table's two rows around the deflection, and its column counts that (T3019). At a deflection of the table, where the polars bend, it is the mean of the two sides'.
- A model with `iYsym` is refused: it has no roll.

### A wing drops: what do the ailerons do?

The rectangular wing of `tests/data/dropped-wing` stalls from 15.8 deg on. `volar stall wing.avl --alpha=0:18:10 --damping` tells what comes after:

```text
stall starts at alpha 15.7812 deg, on strip 2 (Wing, y 0.1522)
a roll drives itself (Clp above 0) from alpha 18.0000 deg on
aileron rolls the other way than below stall from alpha 18.0000 deg on
```

| alpha | steps of | `Clp` | `Cl_d(aileron)` | `Cn_d(aileron)` |
|----|----|----|----|----|
| 10 | 2 | -0.512 | -0.0171 | 0.0018 |
| 16 | 2 | -0.287 | -0.0067 | 0.0014 |
| 18 | 2 | 0.153 | 0.0216 | -0.0003 |
| 18 | 1 | 0.907 | 0.0436 | -0.0045 |
| 18 | 0.1 | -0.140 | -0.0064 | 0.0010 |

Say the right wing goes down. Below stall `Clp` is negative: the roll dies out by itself. A deflection above zero, whose `Cl_d` is negative here, brings the left wing down and the airplane level. Its `Cn_d` is positive: the nose goes to the right, against that roll, which a rudder makes good.

- At 16 deg the same deflection still picks the right wing up, with two fifths of the roll that it gives at 10 deg.
- At 18 deg there is no one answer. Which strips have stalled there goes with the way to that angle: the last three rows are the same wing at the same angle, reached in steps of 2, 1 and 0.1 deg. On two of the three the roll drives itself and the deflection that picked the wing up now pushes it further down, as the aileron that goes down takes its strips deeper into the stall.
- So past stall the ailerons may do either, and `Cn_d` changes its sign with them. What works on every row is a smaller angle of attack: lower the nose first, then level the wings. A rudder can't be read from this wing, which has none; a model with one has its `Cn_d` beside the others.

From Python, `setup.stall(alphas, polars=FILE)` gives the same curve and every strip's lift, decambering and effective angle as numpy arrays (`python/volar-py/README.md`).

## The rate a dropped wing settles at

`volar_aero::autorotation::autorotation` (T3381) finds the steady roll that a stalled wing gets into once something has dropped one side: from rate zero it follows the strips through steps of 0.01 in p'b/2V, each state decambered from the last, to the first rate where their rolling moment stops driving the roll on. It gives that rate, the roll damping there, which is negative, and the rate from which the roll is driven at all: past stall `Clp` at rate zero can still be negative while a larger push, a gust or a wing drop, sets the roll off.

On a rectangular wing of aspect ratio 8 with the rounded polar of `crates/volar-aero/tests/autorotation.rs` there is no such rate up to 17 deg, and at 25 deg the wing settles at a p'b/2V of 0.31 to either side. In between, while its strips stall one after the other, the first rate that holds is often a small one, 0.01 to 0.1, and a harder push takes the wing past it to a faster one, which `autorotation_beyond` finds from there on (T3511).

Where no step finds one, a roll that drives itself from rate zero but settles within the first step is given, from 0.0025 on (T3498): 0.0094 at 17.45 deg on this wing. Slower ones count as none.

`volar stall --autorotation` prints it for the right wing dropped and for the left, in the columns `p'b/2V_right`, `from_right`, `p'b/2V_left` and `from_left`, and the yawing moment in each roll, `Cn_right` and `Cn_left`, before `message`, and names on stderr the least angle from which on every angle given has such a rate (T3417). On the same wing (`tests/data/dropped-wing`), `volar stall wing.avl --alpha 12:28:9 --autorotation` finds, for the right:

| alpha | steady p'b/2V | driven from | `Cn_right` | with a plate's drag |
|------:|--------------:|------------:|-----------:|--------------------:|
| 12 | none | none | none | none |
| 14 | none | none | none | none |
| 16 | none | none | none | none |
| 18 | 0.04 | 0.01 | -0.0053 | 0.0044 |
| 20 | 0.06 | 0.00 | -0.0084 | 0.0049 |
| 22 | 0.25 | 0.05 | -0.0298 | 0.0102 |
| 24 | 0.03 | 0.01 | -0.0041 | 0.0029 |
| 26 | 0.38 | 0.08 | -0.0446 | 0.0181 |
| 28 | 0.43 | 0.04 | -0.0508 | 0.0216 |

Past stall a rate belongs to the angles that lead to it, as the lift does: in steps of 1 deg the wing settles at 0.31 at 25 deg, as above, and the numbers between 19 and 24 deg are others too.

`Cn_right` and `Cn_left` (T3705) are the yawing moments of the strips' lift and drag while the wing rolls so, positive for the nose to the right. Upright, one of the roll's sign turns the nose towards the wing that has dropped, and a spin starts; the other sign turns it away. Upside down it is the other way round, for the wing that rises in the airplane's own axes is then the one that falls. Which one it is depends on the drag past stall. The wing going down meets the wind from below, so its lift leans forward and pulls it ahead, while its drag holds it back. The polar of this wing has no more drag stalled than not (0.01), so the nose turns away from the roll in the fourth column. The last column has the same wing with a flat plate's drag past the peak, `cd = 0.01 + cl tan(alpha)`: now it turns into the roll at every angle of the table, though the rates are the same. So a polar needs its real drag past stall for this number, above all one that was carried on by hand. The summary on stderr says it of the fastest roll that it names (T3721).

A sweep down past a stall upside down (`--alpha=0:-28:15`, T3424) ends its summary with that side's numbers: `the wing stalls upside down: least CL` and its angle (`CLmin` in `--json`), and the angle `from` which on `down` every row rolls (`autorotation_down_from`). It takes a polar that stalls at negative angles too, and an angle past the least lift. A line also says where that stall starts and on which strip (`onset_down`, and each point's `stalled_down`, T3552), on a tail that carries a download too. The CSV then has the column `stalled_down` after `stalled`, which stays that of the largest lift, as does the angle where stall starts.

The left wing's rates are these with a minus sign, as long as the wing flies without sideslip and with its ailerons at zero. Empty cells (null with `--json`) mean that every roll dies out. With only the rate empty, the roll drives itself but no steady one was found, and a line on stderr says why.

`Cnr` in `--json` (T3724) is how `Cn` goes with a yaw rate that comes to the roll, per r'b/2V with the roll rate held: `-Cn / Cnr` is the first estimate of the yaw rate that the roll turns into. At 18 deg `Cn` is -0.0053 and `Cnr` -0.0314, so a r'b/2V of -0.17, the nose to the left, away from the wing that has dropped. It is a slope at no yaw rate and leaves out the fin's sideslip, so a large estimate, such as the -1.17 at 26 deg, says that the roll turns into a yaw, not how fast.

`--json` also has the damping at the rate, how far each search came and, as `faster`, every steady rate past the first one with what sets it off. In the table a push past 0.07 at 18 deg makes the wing settle at 0.09, one past 0.10 at 20 deg at 0.13 and one past 0.14 there at 0.19, and one past 0.09 at 24 deg at 0.28. With several deflections of one control or places of the center of gravity the option goes with `--json` alone, and so does `--damping` (T4001): each row has its own rolls, `roll_reversals` and `autorotation_from`. A model with `iYsym` is refused.

- It is quasi-steady: a steady roll about the stability axis at a constant angle of attack. A real section stalls and recovers with a lag, and a spin also yaws.
- The strips' drag is left out, as in `Clp`.
- The lattice's wake runs straight back, while a rolling wing's is a helix that turns by p'b/2V radians in every half span. That matters little (T3405, `crates/volar-aero/tests/rolling_wake.rs`): at a p'b/2V of 0.5, the largest that the search looks at, the helix's downwash is 4% smaller for a rolling load and 2% larger for an elliptic one, at 0.2 it differs by about 1%, and no strip's by more than 8% of the largest. So no rate that the command prints is past what the wake can stand for, and it has no message for that; the section's lag and the steady angle count for more.
- A tip that goes down sees a much larger angle: at a p'b/2V of 0.4 about 22 deg more. The polars must reach that far, and to negative angles for the other tip; the search says where it stopped if they do not.
- Where a strip stalls or recovers right at the rate, the moment jumps through zero and the wing hangs at the jump, without a damping.
- Below stall it is the rate that the ailerons hold, `-Cl/Clp`.

## Design variables

A run case with velocity 0 gives every strip the Reynolds number 0: the tables are then read at their lowest one, and the warning says so.

A run case that needs trim is trimmed first with the file's own drag. `volar stall --trim-with-polars` trims it with the section polars instead, as `volar trim --polars` does, so below stall `CL_lattice` at the trimmed angle is that command's `CLff`. A side file with flap tables can't be read by a trim and is refused.

`volar stall FILE.avl --alpha LIST --design NAME=VAL` twists the wing with a `DESIGN` line of the geometry, as AVL's design variables do, at every angle and in the trim, so a sweep per value shows what washout does to stall. `volar solve --decamber` takes it too. The option may be given once per variable. In the library, `Prepared::twisted` builds the twist into a setup.
