# OPER's setup messages, recorded (T974)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in
`reference/avl-3.52/runs`, with the keystrokes in `plane-setup.keys`;
the `.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh plane <here>/plane-setup.keys <here>/plane-setup.log
```

OPER, `X` (all five "Building ..." lines), `RE` with `X 0.1` (`LSRD`
false: the next `X` prints only the two source+doublet lines), `M` with
`X 0.3` (the moment reference point: AVL keeps its flags and prints
nothing), `O` with `CS 0.5` (all three flags reset: all five lines), a
blank line out of OPER, `quit`. `crates/volar-aero/tests/oper_setup_messages.rs`
replays it with `oper_session`.
