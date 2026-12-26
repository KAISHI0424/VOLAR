# OPER's MRF, recorded (T967)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs` holding no `out.txt` or `ft.txt`, with the
keystrokes in `plane-mrf.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-mrf.keys <here>/plane-mrf.log
```

OPER, `X`, `MRF`, then `FT`, `FN`, `FS`, `FSB`, `FE`, `FB`, `HM`, `VM`,
`CN`, `ST`, `SM`, `SB` to the screen (each file-name prompt answered with
a blank line), `W` to `out.txt`, `FT ft.txt`, a blank line out of OPER;
then `OPER` again, `FT` ("* Execute flow calculation first!": AVL sets
`LSOL` false at each entry), a blank line, and `quit` after one more
blank line at the main menu.

Every listing but `FSB` comes out in machine-readable format, and
`MRFTOT` prints a debug line `mrftot: fileid = <id>` on the screen each
time it writes (`FT`, `W`'s totals, and the `ST`, `SM`, `SB` heads).
`out.txt` and `ft.txt` are the files AVL wrote.
`crates/volar-aero/tests/oper_mrf.rs` replays both entries with
`oper_session`, apart from round-off numbers (full-precision numbers to
1e-12 relative).
