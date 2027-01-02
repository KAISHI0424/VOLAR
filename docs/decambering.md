# Stall by decambering

AVL's lattice is linear: its lift keeps growing with the angle of attack. `volar solve FILE.avl --polars SIDE --decamber` (VOLAR's own, not in AVL) bends each strip's lift onto a section polar that stalls, and prints which strips stall and how far the others are from it. AVL's listings stay as they are; the block comes after them, below a line of dashes.

```
volar solve b737.avl --alpha 10 --mach 0.78 --control elevator=0 --strips --polars b737.polars --decamber
```

The side file is `volar solve --polars`' own ([polars.md](polars.md)): one `surface, section, polar.csv` line per section. Its CSVs need rows past the largest lift, 20 deg or more for a wing that stalls at 14.

`volar trim --decamber` prints the block at each trimmed state, such as a lift or level flight at a speed: how close to stall the airplane flies there. The trim itself stays the lattice's.

`volar stall` does this at one angle of attack after the other: [the lift curve past stall](stall.md), with [flaps](stall.md#flaps), trim and roll.

## Reading the block

With a polar of `cl = 0.2 + 5.7 a - 30 a^3` (`a` in radians, largest at 14 deg) and `cd = 0.008 + 0.1 a^2` on every strip of AVL's b737 sample, that command prints (strips 13 to 15 of 137):

```
 VOLAR decambering: stall margins at alpha 10.0000 deg
     j      Yle        cl    alpha_eff  alpha_stall    margin
    13   29.8506   1.13681      16.0527      14.0000   -2.0527  stalled
    14   32.6231   1.14404      15.6392      14.0000   -1.6392  stalled
    15   35.7433   1.15410      14.8739      14.0000   -0.8739  stalled
 VOLAR: 12 of 137 strips stalled
 VOLAR: CL 1.29276, CDvis 0.03597, CDind 0.06598, Cm 0.13569 from the strips
```

- `cl` is the strip's lift coefficient after decambering. It lies on its section's polar at `alpha_eff`.
- `alpha_eff` is the angle the section sees, in degrees: that of the flow it meets, with the downwash of the whole airplane in it.
- `alpha_stall` is the angle of the polar's largest lift. In a polar that goes on far past stall it is the largest before the lift first falls by a twentieth: a flat plate's lift near 45 degrees can be above the section's own peak.
- `margin` is `alpha_stall` less `alpha_eff`. Below zero the strip has `stalled`.
- A strip without a section polar shows `no polar` and keeps the lattice's lift.
- The last line has the airplane's lift, profile drag `CDvis`, induced drag `CDind` (T3730) and pitching moment `Cm` (T3746) from the strips, without the bodies. They are explained with [the table's columns](stall.md#reading-the-table), and `--json` has each strip's `cd`.

## The method

Mukherjee and Gopalarathnam's decambering, one variable per strip:

1. Each strip gets a small change of camber `delta`, which turns the normals of its control points. The lattice's lift is linear in it, so one matrix gives every strip's change (`Prepared::strip_camber`, `StripCamber::matrix`).
2. A strip whose section meets the flow at the angle `e` from its zero lift `alpha0` has, turned normals and all, the lift `a0 (sin e + delta cos e)`, with the lattice's lift slope `a0`, which is `2 pi` times the strip's `CLAF` over `beta = sqrt(1 - M^2)` (`lattice_slope`; T3828). So its section sees `alpha0 + e`, with `sin e + delta cos e = cl / a0`. The method itself works with the angle `cl / a0 + alpha0 - delta`, which is `alpha0 + tan e + cl / a0 (1 - 1 / cos e)`: the same for small angles, 0.7 deg more at 20 deg and 2 at 30 for a stalled section. Each polar's rows are turned to it once (`StripSection`, T3464), up to 86 deg from zero lift, and `alpha_eff` is turned back. A polar that goes far past stall has zero lift again near 90 and 180 degrees: the angle nearest to 0 where the lift rises through zero counts.
3. Newton's method finds the `delta` of every strip that puts its lattice lift on its polar at that angle (`decamber`).

A strip's polar is read at its own Reynolds and Mach numbers and blended from the two sections beside it (`strip_sections`). A strip with a polar on one side only takes that one whole. With the side file's `swept` line, simple sweep theory turns the polar into the streamwise strip's: angles times the cosine of the sweep, coefficients times its square, and `a0` times it. With `--karman-tsien`, whose tables are measured at Mach 0, each table's lift and moment are taken to the strip's Mach number at the same angle (`karman_tsien_polar`), a flap table's too.

Past stall more than one solution can fit. `--decamber` follows the one that comes from 0 deg, a degree at a time, and a warning on stderr says so when a strip is past its largest lift. At a sharp peak or inside a stall jump the steps can stop short of a solution. Then the strips' equations are followed through the polars' rows, from the last state and from states near it, to those that fit, and where none is near, the state is also solved with a few percent more or less lift and brought back from there. Of the solutions found, `volar` takes the one whose strips' decambering changes least in sum from the last state's, and prefers one that keeps a symmetric wing's stall symmetric: most strips stay where they were, so the lift stays in line with the angles beside it. The warning calls it the nearest found, and the next degree goes on from the state before it. Where an angle on the way has no solution but the wanted one has (T4024), as with a strip of the tail past its polar's end behind a lowered flap, the next degree goes on from the last state that has one.

So past stall a state depends on the steps that led to it. `volar solve --decamber`, `volar stall` with angles in whole degrees from 0 and Python's `Prepared.stall` with the same angles give the same lift to the last bit; `volar stall` with other steps can find another solution at an angle past stall. An angle without a solution from the ones before it is tried from the next one that has it, and from there back to the first that has none that way either (T4033): the stalled wing's weaker downwash leaves a strip of the tail on its polar there. Such a state is off the branch, and where a strip is past its largest lift its warning says that it `comes back along the branch from` the later angle. `volar solve --decamber`, `volar trim --decamber` and a sweep's stall columns look up to three degrees past a wanted angle for one to come back from (T4034).

## Where there is no solution

Not every state has one: a strip that would have to see an angle its polar has no row for can't be put on it. The message names the strip by its number, as in the strips' listing, its surface and the `y` of its leading edge. `volar solve`, `volar trim` and a sweep's stall columns go up from 0 deg; where an angle on the way has no solution and the wanted one has none either, from the three degrees past it neither, they name both, and where only the way has such angles, a stalled state's warning lists them.

With `glider.avl` of [the recipes](cli-recipes.md) and `wing.avl` of `tests/data/flap-tables`, each with its side file and `--control=elevator=0` for the glider:

| `volar solve ... --decamber` with | says | what helps |
|---|---|---|
| `glider.avl --alpha=30` | no solution at alpha 30.000 deg, nor at 17.000 deg on the way from 0: decambering did not converge in 33 steps (largest residual 3.677e-1): the nearest solution has strip 3 (Wing, y 0.5166) above its polar's range -16 to 24 deg | more rows past stall in the polar, or `--extend-polars` |
| `glider.avl --alpha=0 --control=flap=10` | at alpha 0.000 deg: decambering did not converge in 113 steps (largest residual 2.042e-1): the nearest solution has strip 26 (H-stab, y 0.1831) below its polar's range -16 to 24 deg | the same: the edge of the flap turns the flow down at one strip of the tail |
| `wing.avl --alpha=4 --control=flap=25` | strip 9 (Wing, y 2.1960): flap deflection 25 deg is outside its flap table's 0 to 20 deg | a polar at a larger deflection in the side file's `flap` line |

`did not converge` without a strip after it means that the steps, and the search along the polars' rows, came near no state that a strip past its polar explains. `volar stall` with angles in smaller steps up to the wanted one may find a state then, as each step starts from a nearer one.

## Limits

- A control's deflection is AVL's straight-line change of the lattice. With `--whole-angles` ([trim.md](trim.md#how-exact-are-the-control-derivatives)) a second block has the strips with the controls turned by their whole angles: the same polars, and the same way from 0 deg. On a tail that turns as a whole it is the block of a tail built at that angle.
- Below stall a strip has its polar's lift, less than the lattice's where the polar is less steep (T3828). `M` in `a0` is the polar's own Mach number, not the strip's: with a polar from a slower tunnel the strip keeps what the air's compressibility adds to the lattice's lift, and so meets its largest lift at a smaller angle. The largest lift stays the polar's; `--karman-tsien` takes a polar measured at Mach 0 to the strip's.
- Without the `swept` line a polar on a swept wing counts as the streamwise section's of an unswept one: the lift that the sweep costs the lattice stays off.
- Without a flap table in the side file a flapped strip stalls as the section as drawn does, too early: [how far that is off](stall.md#without-a-flap-table).
- In `volar solve --decamber`, AVL's listings above the block take a flapped strip's profile drag from its sections' polars, not from the flap table.
- The strips are solved, the listings are not: CLtot, the moments and the derivatives above the block stay the lattice's.
- Drag and moments past stall are the polars' at the strip's lift in `volar solve --polars`, which knows no stalled side; read them only before stall. The `CDvis`, `CDind` and `Cm` of the block and of `volar stall` hold past it.
- An effective angle outside a polar's rows is an error that names the strip. Give the polar more rows, or, where a note under the error says that it helps, let `--extend-polars` carry each one that ends past stall on to 90 degrees ([stall.md](stall.md#past-the-end-of-the-polars)). The block then ends with how many strips see such a made-up angle, the state is that of `volar stall --extend-polars` in steps of a degree, and the listings above still read the tables as they are.
- Far past stall no solution may be found, or only after many seconds on a model with many strips; the error names the angle where it stopped. AVL's plane with a polar that peaks at 22.5 deg solves to 43 deg, b737 with it to 25 deg.
- Several run cases (`--case all`) end with a block of one line each: the angle of attack, the airplane's `CL`, `CD` (`CDvis` and `CDind`) and `Cm` from the strips (T3747), how many strips stall, and the least margin with the strip that has it.
- With `--json` each case has the same numbers, unrounded, and the airplane's lift, both drags and moment in `decambered` ([cli-json.md](cli-json.md)).
- Bodies and the flow separated from a stalled strip have no effect on the others beyond the lattice's.
- AVL's force options (`--trailing-legs`, `--no-profile-drag`, `--body-velocity` of `volar solve`) don't apply, and `volar stall` has none. They change which forces on the vortices are summed. The strips' lift here is their circulation's in the Trefftz plane, whatever those are, and the drag is the polars'.

### A polar less steep than the lattice

A very long wing's sections meet the flow at the wing's own angle, so their lift must be the polar's there. With `tests/data/polars/stall.csv`, whose slope is 0.911 of the lattice's and whose lift is 0.888 at 10 degrees and largest at 19, a rectangular wing without twist has:

| Aspect ratio | CL at 10 deg | with the polar's own slope as `a0` | stall starts at (deg) | with the polar's own slope as `a0` |
|----|----|----|----|----|
| 1000 | 0.885 | 0.940 | 19.0 | 17.9 |
| 8 | 0.700 | 0.741 | 20.6 | 19.5 |

Until T3828 `volar` took the polar's own slope for `a0`: a strip on the straight part of its polar then kept the lattice's lift, 6 percent more here at 10 degrees, and stalled a degree early. Numbers of `volar stall` and `--decamber` from before 2026-12-31 differ for that reason.

## In the library

`volar_aero::decamber` also has an angle of attack sweep with CLmax and the onset of stall (`stall_sweep`, `stall_onset`, and `stall_onset_down` for a stall upside down; `DecamberOptions::follow` switches the search for unreached states on), the lift's derivatives at a stalled state (`state_derivative`) and the roll and pitch damping from them (`StateDerivative::moment`; the pitch damping of a wing alone comes out a quarter too small, since each strip's moment about its own quarter chord is left out), flap tables (`FlapTable`, from a side file's `flap` lines with `volar_aero::side_flaps`, see [polars.md](polars.md)) and the block itself (`stall_listing`). `volar_cli::decambered::decambered_state` is what `--decamber` and Python's `volar.solve(..., polars=SIDE, decamber=True)` call, `decambered_whole_angles` with `--whole-angles`, and `volar_cli::stall_table::stall_table` what `volar stall` calls.

`stall_sweep_flown` solves the same sweep with each angle's polars at the speed that its own state flies at (`OwnSpeed` gives the sections at a speed and the speed of a state). A speed settles when its state flies within 1e-10 of it. Below the stall the state is the one of a plain sweep at that speed (`crates/volar-aero/tests/decamber_flown.rs`).
