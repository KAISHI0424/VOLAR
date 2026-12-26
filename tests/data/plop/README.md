# The main menu's `PLOP` (plot options), recorded (T3128)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a folder with
`plane.avl`, `plane.mass` and `plane.run` of `reference/avl-3.52/runs`, with
the keystrokes in `plane-plop.keys`; the `.log` is the terminal text:

```
GFORTRAN_UNBUFFERED_ALL=y xvfb-run -a <avl> plane < <here>/plane-plop.keys > <here>/plane-plop.log
```

It changes each option of the menu, by the command's own numbers and by the
questions, with bad letters and bad numbers, values too wide for their
columns, nulls (`,`), a comment (`!`), a repeat (`2*4`) and a slash; leaves
the menu with a blank line and with `0`; and runs a case in OPER between two
visits, where the options are still set.

The window's blow-up method starts as the keyboard: AVL never sets `LCURS`,
which the recorded build leaves at zero.

Used by `crates/volar-cli/tests/replay.rs` and
`crates/volar-aero/tests/plop_menu.rs`.
