# The top-level MSET asking for its run case, recorded (T1541)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs`, with the keystrokes in `plane-mset-ask.keys`;
the `.log` is the terminal text:

```
cp -r reference/avl-3.52/runs /tmp/msrec && cd /tmp/msrec
<repo>/tools/record_avl.sh plane <here>/plane-mset-ask.keys <here>/plane-mset-ask.log
```

`MSET` with no number asks (READI): `-1` aborts; OPER `M` shows
plane.run's density (0.5846E-03). `MSET` again: `x` is not a number, so
it asks again; `7` is past the one run case, so nothing happens. `MSET`
once more: a blank answer keeps the 0 the question offers, so every case
takes plane.mass's values; OPER `M` shows its density (0.2378E-02).
`crates/volar-cli/tests/replay.rs` replays it byte for byte.
