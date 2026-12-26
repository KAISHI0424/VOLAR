# Stale control data after a second LOAD (T266)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl` with no file in
this folder, with the keystrokes in `<name>.keys`; the `.log` is the
terminal text:

```
<repo>/tools/record_avl.sh "" <name>.keys <name>.log
```

`a.avl` and `b.avl` have the same wing and stab (no `.run` file, so LOAD
sets up AVL's default run case). `a.avl` has a control `flap` on the
wing, `b.avl` a control `elevator` on the stab. `a-then-b.keys` loads
`a.avl`, then `b.avl`; `b-alone.keys` loads only `b.avl`. Both then run
OPER with `a a 3`, `d1 d1 10`, `X`, `FT` to the screen, blank lines out of
OPER, `quit`. In `a-then-b` the wing keeps a's flap data in control slot 1,
so the elevator deflects the wing too (CLtot 0.88904 against 0.43932).
`crates/volar-aero/tests/second_load.rs` replays `b-alone` through VOLAR's
OPER, `crates/volar-cli/tests/replay_load.rs` the two loads through `volar
replay`; `docs/avl-session-state.md` records both results.
