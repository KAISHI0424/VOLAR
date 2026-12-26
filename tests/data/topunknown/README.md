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
index.

The other sessions were recorded the same way (T3211). `plane-mark.keys` starts
with a UTF-8 byte order mark, as Windows' programs save it: AVL takes its three
bytes and `o` for the first command, so `oper` is not entered and `x` and `ft`
are the main menu's. `plane-letters.keys` (UTF-8) and `plane-letters-latin1.keys`
(Latin-1, but for one UTF-8 letter) have commands with letters past ASCII, which
AVL answers with their first four bytes, inside a letter too, and does not
capitalize.

`crates/volar-cli/tests/replay.rs` replays them from their first line.
