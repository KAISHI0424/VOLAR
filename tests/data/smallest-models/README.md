# AVL's listings of the smallest models (T3122)

`pod.avl` is a body and no surface; `plate.avl` is a surface of one strip and
one vortex element, with a flap. Plain AVL 3.52 (`tools/build_avl.sh`) was
started in a folder holding the model (and `pod.dat`), with the keystrokes in
the `.keys` file; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh pod pod.keys pod.log
<repo>/tools/record_avl.sh plate plate.keys plate.log
```

OPER, alpha 4 and beta 3 degrees (and the flap at 5), `X`, then `FT`, `ST`,
`SB`, `FS`, `FN`, `FE`, `FB`, `HM` and `VM`, each to a file (`pod/ft.lst` ...).

AVL has no trouble with either model. The body alone has no lift, so the
neutral point in `pod/st.lst` is stars (a number past the field's width,
from a lift slope that is round-off). `crates/volar-aero/tests/empty_strips_listings.rs` replays the
sessions.

`modes/` (T3123) holds a second session of each model, started the same way
with the `.mass` file (10 kg; 1, 2 and 3 kg m^2) beside the `.avl` file:
`MSET 0`, OPER with 10 m/s and the same angles, `X`, `S` (the `.run` file),
then MODE's `N` and `W` (the `.eig` file). The body alone has four neutral states in a
chain besides the usual ones (roll rate, bank, side velocity, side
position); AVL lists 5 eigenvalues, the plate has 4.
`crates/volar-cli/tests/modes_neutral_states.rs` compares them.
