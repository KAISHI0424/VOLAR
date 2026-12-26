# MODE without a mass file, recorded (T3130)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl SAMPLE` in a copy of
`reference/avl-3.52/runs` on samples that have a `.run` but no `.mass` file,
with the keystrokes in `SAMPLE-nomass.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh SAMPLE <here>/SAMPLE-nomass.keys <here>/SAMPLE-nomass.log
```

OPER sets alpha 5 degrees and, in the `M` menu, velocity 20, density 1.2,
mass 3, inertias 2, 3, 4 and gravity 9.81, solves (`X`), and MODE runs `N`
and `S` (the system matrix); on vanilla `N` on run case 2 as its file has it.
AVL adds the air's apparent mass only after it has read a mass file, so
these systems have none.

`crates/volar-cli/tests/replay.rs` replays them;
`crates/volar-cli/tests/modes_no_mass.rs` compares `volar modes` with them.
