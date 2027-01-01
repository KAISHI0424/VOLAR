# Run files

A run file says how the airplane flies. It stands beside the model, `plane.run` next to `plane.avl`, and holds one or more *run cases*: what each case holds (a lift, a zero moment, an angle), and the speed, the air and the masses. AVL writes and reads the same files.

`volar solve`, `trim` and `derivs` work without one: they take AVL's default case, all angles and controls at zero. These commands need one:

| Command | What it takes from the run case |
|---|---|
| `volar modes`, `response`, `bode`, `locus` | the speed, the air's density, gravity, the center of gravity, the mass and the inertias |
| `volar polars`, `stall` | the speed and the air's density, for the strips' Reynolds numbers |

## Write one by hand

This is a whole run file for the sample `plane.avl`. It flies level at a lift coefficient of 0.7, with the controls turned until no moment is left:

```text
 Run case  1:  cruise

 alpha    ->  CL          = 0.7
 beta     ->  beta        = 0
 pb/2V    ->  pb/2V       = 0
 qc/2V    ->  qc/2V       = 0
 rb/2V    ->  rb/2V       = 0
 aileron  ->  Cl roll mom = 0
 elevator ->  Cm pitchmom = 0
 rudder   ->  Cn yaw  mom = 0

 velocity  = 23.9
 density   = 0.002378
 grav.acc. = 32.18
 X_cg      = 0.02463
 Z_cg      = 0.2239
 mass      = 0.1773
 Ixx       = 1.35
 Iyy       = 0.7509
 Izz       = 2.095
```

- The first eight lines are the constraints: the variable on the left is turned until what stands on the right has its value. The five variables of the flight come first, then **each control of the `.avl` file** by its name. Every one needs a line, and no two may hold the same thing.
- What a control can hold: itself (`rudder -> rudder = 0`), or `Cl roll mom`, `Cm pitchmom` and `Cn yaw  mom`, written as here. `alpha` can hold `alpha` or `CL`.
- **A number you leave out is zero.** Without a speed, a mass or an inertia there are no modes, and the message says which is missing. Without the density or gravity there are modes, but not those of flight (without gravity the phugoid does not oscillate), and a note says so.
- The speed, the density, the mass and the inertias are in the units of the [mass file](#the-mass-file) (here feet, slugs and seconds); `X_cg` and `Z_cg` are in the units of the `.avl` file. The inertias are about the center of gravity.

## Let VOLAR write it from a mass file

With a mass file, `plane.mass`, beside the model you need not copy its numbers. Save these lines as `run.keys`. They are what one types in AVL:

```text
mset 0
oper
c1
c 0.7

d1 rm 0
d2 pm 0
d3 ym 0
n
cruise
s
plane.run

quit
```

```console
$ volar replay plane.avl run.keys
$ volar modes plane.avl --table
```

The first command prints AVL's menus as it goes. `mset 0` puts the mass file's numbers into the run case, and `c1` with `c 0.7` works out the speed of level flight at that lift. `d1`, `d2` and `d3` are the first three controls of the `.avl` file, held at no rolling, pitching and yawing moment. `n` names the case, and `s` saves it as `plane.run`. To write the file anew, delete it first: AVL's `s` asks before it writes over one.

## The mass file

`plane.mass` lists the parts of the airplane, each with its place and its own inertias, and the units:

```text
Lunit = 1.0 ft
Munit = 1.0 slug
Tunit = 1.0 s
g   = 32.18
rho = 0.002378
#  mass    x        y    z       Ixx    Iyy     Izz
   0.1773  0.02463  0.0  0.2239  1.350  0.7509  2.095
```

**A mass file alone gives a run case no mass**: the commands above use the numbers in the run file. They take two things from the mass file. The first is the units. The second is that there is one at all: only then does AVL, and so VOLAR, add the air that moves with the wing (its [apparent inertia](dynamics.md#the-airs-apparent-inertia)), which matters for a light model.

## What a message means

| Message | What to do |
|---|---|
| `plane.run: can't be read` | write one, or name another with `--run FILE` |
| `plane.run holds no run cases` | the file has no line `Run case  1:  NAME` |
| `? pb/2V has no constraint` | the message names the line to add |
| `aileron` and `rudder` both hold `Cl roll mom` | give one of the two another constraint, such as `rudder -> Cn yaw  mom = 0` |
| `skipped ill-posed run case 1` | the message names the lines to add, or the two variables that hold the same thing |
| `** Zero Mass.  Specify with mass file or M menu` | the run case has no `mass` line; the mass file's number does not count until `mset 0` puts it there |
| `its density is zero` or `its gravity is zero` | add the `density` or `grav.acc.` line; the modes are printed all the same |
| `** Zero Velocity.  Specify with run file or M menu` | add the `velocity` line |

## Checking it

`volar check plane.avl` reads the run file beside the model too. It names each line that AVL would ignore, and each run case that the commands would stop at, with the lines to add:

```text
plane.run:1: warning: run case 1 can't be trimmed: add `pb/2V -> pb/2V = 0` to the run case
```

A case that gives a mass or an inertia is meant for `volar modes`, so `volar check` also names what else the modes need and no line gives:

```text
plane.run:1: note: run case 1 has a mass or an inertia, but no density line, which `volar modes` needs too; AVL 3.52 takes 0 there; plane.mass gives density, which AVL's `MSET 0` writes into the run cases
```

A case without any of them is named only beside a `.mass` file that has masses: who writes one wants the modes, and AVL takes nothing from it by itself.

The last part is there when the `.mass` file beside the model gives any of the missing ones. AVL's `MSET 0` puts the mass, inertias, density and gravity of that file into every case, and the quick fix of this mark in VS Code writes the missing ones into the case. The speed is the case's own.

A center of gravity farther outside the airplane than the airplane is long is named too, in a run case and in the mass file: it is mostly in other units than the `.avl` file.

Moments of inertia that no solid body has are named as well: one that is negative, or over the sum of the other two, as when `Iyy` and `Izz` are exchanged or one is in other units. AVL finds modes with them all the same, and `volar modes`, `locus`, `response` and `bode` say it once more:

```text
plane.run:1: note: run case 1: Iyy 2.095 is over Ixx + Izz = 1.2, which no body's is: are two of them exchanged, or is one missing or in other units?
```

A mass file that was edited after the run file was saved changes nothing by itself. When no case of the run file has the mass file's mass and moments of inertia (to 0.1 percent), `volar check` and the editor say so. AVL's own supra sample is one, 8 percent lighter than its mass file:

```text
supra.run:3: note: run case 1 has mass 1.2502, Ixx 0.474178, Iyy 0.0957865 and Izz 0.566328, not supra.mass's 1.35785, 0.485764, 0.10082 and 0.582879; AVL 3.52 uses the run case's until `MSET 0`
```

`volar runcases supra.run --mset > new.run` does what `MSET 0` does: `new.run` has the run cases with the mass, inertias, center of gravity, density and gravity of `supra.mass` in every one. Look at it, and put it in the place of `supra.run`.

AVL looks each name up as a part of its own names, and takes the first that has it. So a control `flap` that comes after one named `yawflap` can't be set in a run file, and one named `roll` is taken for `Cl roll mom`. A name with `:`, `=` or `->` in it splits its own line. `volar check` names such controls and the lines that AVL reads as another's; give the control another name in the `.avl` file:

```text
wing.run:10: warning: `flap -> flap` is read as `yawflap -> yawflap`: AVL 3.52 takes the first of its names that has the text in it
wing.run:11: warning: `roll -> roll` is read as `roll -> Cl roll mom`: AVL 3.52 takes the first of its names that has the text in it
```

The VS Code extension marks the same lines in the editor. AVL's own `S` writes such lines too, without a word; `volar replay` names those of every run file that a session reads or saves.
