# OPER's listing commands, recorded (T962)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in
`reference/avl-3.52/runs` with the keystrokes in `plane-list.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh plane <here>/plane-list.keys <here>/plane-list.log
```

OPER, `FT` before any `X` ("* Execute flow calculation first!"), `X`,
then `FT`, `FN`, `FS`, `FSB`, `FE`, `FB`, `HM`, `ST`, `SM`, `SB`, `VM`,
`CN`, each asked for a file name and answered with a blank line (screen
output); `I`, `ST` (no solution now), a blank line out of OPER, `quit`.

`crates/volar-aero/tests/oper_listings.rs` replays it with `oper_session`.
