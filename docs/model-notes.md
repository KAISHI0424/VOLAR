# What VOLAR notes about a model

AVL reads a model with half its wing missing, or with its reference area in other
units, and prints forces without a word. They look like results. `volar check MODEL.avl`
says where a model is probably not what you meant:

```text
plane.avl: note: surface `Wing` is on the right side only (y 0 to 5), ...
```

These are notes, not errors: each can be what you want, so the exit code stays 0 and
every number stays AVL's. The commands that solve repeat the ones that change every
result (the reference size, split panels, surfaces that carry no load). In VS Code the
same words are a mark in the `.avl` file's editor, most of them with a quick fix. In
`volar check --json` and Python's `volar.check` each has a key of its own, named below.

What a mistake costs, on AVL's sample `vanilla.avl` (a wing of span 10, a stabilizer and
a fin) at 4 degrees, without sideslip:

| Mistake | Value | As meant | With the mistake |
|---|---|---|---|
| [half a wing](#half-a-wing) | `CL` | 0.7499 | 0.3415 |
| [half a wing](#half-a-wing) | `Cl` | 0.0000 | -0.0766 |
| [a fin set at 1 degree](#a-turned-fin) | `Cn` | 0.0000 | 0.0009 |
| [no airfoil at the tip](#a-section-without-an-airfoil) | `CL` | 0.7499 | 0.6541 |
| [`Sref` of half the wing](#a-reference-size-of-half-the-wing-or-in-other-units) | `CL` | 0.7499 | 1.6872 |
| [`Bref` of half the wing](#a-reference-size-of-half-the-wing-or-in-other-units) | `Cnb` | 0.0272 | 0.0545 |
| [`Xref` in other units](#a-reference-point-far-outside) | `Cm` | 0.1037 | 41.3030 |
| [a wing in split panels](#panels-of-one-wing-in-different-components) | `CL` | 0.7766 | 0.6637 |
| [uneven strips at a joint](#strips-of-very-different-width) | `CL` | 0.7720 | 0.7811 |
| [a wake inside its cores](#a-wake-that-passes-close-to-a-tail) | `Xnp` | 0.6988 | 0.6320 |
| [a stabilizer without elements](#a-surface-without-vortex-elements) | `Cma` | -0.7166 | 0.6405 |

`Cl` rolls, `Cm` pitches and `Cn` yaws the airplane; `Cma` and `Cnb` are their slopes with
the angle of attack and the sideslip (per radian), and `Xnp` is the neutral point.

## Half a wing

```text
surface `Wing` is on the right side only (y 0 to 5), with no surface across from it (is a YDUPLICATE missing, or iYsym 1?)
```

A wing is usually drawn on one side and mirrored with a `YDUPLICATE` line. Without it
the airplane flies with one half: half the lift, and a roll without ailerons. Add
`YDUPLICATE` and `0.0` after the surface's line of panel counts. JSON: `lone_halves`.

## A turned fin

```text
surface `V-stab` lies in the plane of symmetry, but it is set at an angle (lines 98 and 106: up to 1 deg): it pushes the airplane sideways and yaws it without sideslip
```

A surface in the plane of symmetry has no side it should lift to. An `ANGLE`, an `Ainc`
or a cambered airfoil on it is sometimes meant, against a propeller's swirl for example,
but it often comes from a copied stabilizer. JSON: `turned_fins`.

## A section without an airfoil

```text
surface `Wing`: the section at line 43 has no airfoil, though the surface has cambered ones: AVL takes a flat plate there, and the camber fades away towards it (is an AFILE or NACA line missing?)
```

Every `SECTION` needs its own `AFILE`, `AIRFOIL` or `NACA` line; the one of the section
before does not carry over. JSON: `bare_sections`.

## A reference size of half the wing, or in other units

```text
Sref is 4, half the area of surface `Wing` (8, both sides): with half the area, every coefficient comes out twice as large
```

```text
Bref is 5, half the span of the surfaces (10): with half the span, every rolling and yawing moment coefficient comes out twice as large
```

```text
Sref 90000 and Bref 1000 belong to a wing 100.0000 times larger than the model's (area 8, span 10): are they in other units?
```

AVL divides the forces by `Sref` and the moments by `Sref` times `Cref` or `Bref`, and
never compares them with the surfaces. They are those of the whole wing, in the units of
the sections. The forces themselves are right, and so is a trim to an angle; a trim to a
lift coefficient, or a run case's speed from it, is not. JSON: `reference_doubts`.

## A reference point far outside

```text
Xref is 50, 45.3 behind the model (x 0 to 4.7), and every moment is about that point: is it in other units?
```

Every moment is about `Xref`, `Yref`, `Zref`, the center of gravity of an airplane. A run
case's `X_cg` takes its place, and then the note of `volar check` on the `.run` file
counts. JSON: `reference_doubts`.

## Panels of one wing in different components

```text
Root and Tip meet at their ends but stand in components 1 and 3, so AVL's vortex cores weaken what they do to each other there; `COMPONENT` 1 in each joins them
```

AVL gives the vortices of two different components a thick core, so that a wake can pass
a tail without large forces. A wing drawn as several surfaces without a `COMPONENT` line
is several components, and its panels lose lift where they meet. JSON: `split_wings`.

## Strips of very different width

```text
the strips of Tip are 5.0 times as wide as those of Root where the two meet (0.637377 and 0.127475), which puts the load beside the joint off; `Nspan` 20 on Tip, or a spacing that narrows them there, evens them
```

The lattice is accurate where the strips change their width slowly. The total lift moves
little, the load of the strips beside the joint much more. JSON: `uneven_joints`.

## A wake that passes close to a tail

```text
the wake of Wing passes 0.0908 from H-stab, inside its vortex cores (radius up to 1.06), so the downwash there depends on the mesh; strips of Wing no wider than 0.045 or `CORE` 0 0.22 1 keep them apart
```

The core's radius goes with the width of the strips, so the downwash at the tail, and the
airplane's stability with it, changes with the number of strips on the wing. Many of AVL's
samples have this note, `vanilla.avl` too. A `CORE` line in the file's header makes the
cores thinner; with the one named here the neutral point moves aft by 7 % of `Cref` (the
table's "as meant"). JSON: `wake_cores`.

## A surface without vortex elements

```text
surface `H-stab` has no vortex elements (Nchordwise is below 1): it carries no load, as in AVL
```

```text
control `elevator` moves nothing: its surface `H-stab` has no vortex elements
```

Above, the airplane without its stabilizer is unstable. JSON: `empty_surfaces` and
`idle_controls`.

## Surfaces that find no wake lag

```text
all 5 surfaces share COMPONENT 1, so --rate-terms finds no wake lag between them; add --lag-pairs Wing:H-stab,Wing:V-stab
```

Only the modes with `--rate-terms` need it: how long the wing's downwash takes to the
tail goes by component. Forces do not change. JSON: `no_wake_lag`.

## A control that a run file can't name

```text
control `flap` can't be set in a run file: AVL 3.52 takes its line for that of `yawflap`, which has `flap` in it; another name avoids it
```

AVL takes the first name that contains the one on a run case's line, so here a run case
that sets `flap` turns the rudder. See [run files](run-files.md). JSON: `misread_controls`.

## Both symmetry planes at once

```text
iYsym and iZsym are both on: the slopes of CDff and e with controls (CDffd*, ed*) are off, as in AVL; every other number holds (docs/ground-effect.md)
```

JSON: `slopes_off`.
