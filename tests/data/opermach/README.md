# Setup messages across Mach numbers, recorded (T976)

`machs.run` is plane's run case three times (titles `mach 0.00000`,
`mach 0.300000`, `mach 0.00000`; Mach 0, 0.3, 0), written by hand from
`reference/avl-3.52/runs/plane.run`.

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs` holding `machs.run`, with the keystrokes in
`plane-machs.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-machs.keys <here>/plane-machs.log
```

OPER, `F` with `machs.run`, `XX` (each case's Mach differs from the
last, so `EXEC` resets all three setup flags and `SETUP` prints all five
lines each time; the FT listings show case 1's title), `2`, `X` (Mach
0.3 after case 3's 0: all five lines), `X` again (nothing), a blank line
out of OPER, `quit`. `crates/volar-aero/tests/oper_mach_setup.rs` replays
it with `oper_session`.
