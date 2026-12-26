# The top-level CINI and ?, recorded (T1542)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs`, with the keystrokes in `plane-cini.keys`;
the `.log` is the terminal text:

```
cp -r reference/avl-3.52/runs /tmp/cirec && cd /tmp/cirec
<repo>/tools/record_avl.sh plane <here>/plane-cini.keys <here>/plane-cini.log
```

OPER, `+` (a second run case, now current), `M` with `v 20`, blank lines
out of PARMOD and OPER. `CINI`: RUNINI prints "Initializing run cases..."
and leaves one default case (title `-unnamed-` with its three blanks,
plane.mass's values) as case 1. OPER `M` shows it (case 1/1, velocity 0),
blank lines out. `?` prints the top-level menu. `quit`.
`crates/volar-cli/tests/replay.rs` replays it byte for byte.
