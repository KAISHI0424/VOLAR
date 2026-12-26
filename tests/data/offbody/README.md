# OPER's off-body flow survey (`OB`), recorded (T2791)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl SAMPLE.avl` in a copy of
`reference/avl-3.52/runs`, with the keystrokes in each `.keys` file; the `.log`
is the terminal text:

```
<repo>/tools/record_avl.sh vanilla.avl vanilla-survey.keys vanilla-survey.log
```

- `vanilla-survey`: `X`, `F` and `W` without a solution or points, an unknown
  letter, points typed, on a line and on a grid, `T`, the listing before and
  after `X`, a second solution, and `F` after OPER's `I` (old velocities, zero
  angles).
- `vanilla-edges`: answers AVL takes in its own way: too few numbers, empty
  fields, a count left blank or not whole, one point on a line (`NaN`), counts
  past the limit of 1000, words for letters.
- `bd-moves`: a sample with a body: the reference point moved by `M` (matrices
  kept) and by `RE`, rotation, a new Mach number and a ground plane (matrices
  built again).
- `bd-sources`: running the survey after `M` moved the reference point sets the
  body's strengths about the new point, which changes the body forces of the
  next `X` (its Cm -0.017219 against -0.017220 without the survey).
- `bd-survey` (T3133, started as `avl bd`): the `O` menu's core sizes between
  surveys. `CC`, `CS` and `Z` drop the survey's matrices, `CW` does not: the
  survey after it keeps the old core width, and `F` lists the old velocities
  before the next `X`.
- `ellip-half`: a sample with symmetry in y; a grid, a point at `NaN`, points
  far away (`************`).
- `plane-other`: a trim that stops with "Cannot trim" (`F` still lists the old
  velocities), MODE's trim (it does not) and `XX`.
- `files/`: `vanilla-files` was run with `pts.txt` in the folder; `new.txt`,
  `out.txt` and `two.txt` are the files AVL wrote: `R` of a missing file, of
  bad lines, `W` over a file that is there, `F` to a new file, appended to,
  cancelled and overwritten.

`crates/volar-cli/tests/replay.rs` replays them all with `volar replay
--start-up` and compares the text line by line and the files byte for byte.
