# Unknown top-level commands, recorded (T2788)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy of
`reference/avl-3.52/runs`, with the keystrokes in `plane-unknown.keys`; the
`.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-unknown.keys <here>/plane-unknown.log
```

`x`, `foo bar`, `Help`, `12`, `3 a`, `qui`, `la de`, `#` and `-oper` get `command not
recognized` with the first four characters in capitals; `oper1` and `opera`
enter OPER and `modes` MODE (four letters count, a digit ends the word); `mset` asks for its
index. `crates/volar-cli/tests/replay.rs` replays it from its first line.
