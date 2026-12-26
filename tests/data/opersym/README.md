# OUTTOT's symmetry lines, recorded (T969)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl testdes` (Y wall
plane, no `.run` file) in a copy of `reference/avl-3.52/runs` holding no
`f.txt` or `w.txt`, with the keystrokes in `testdes-sym.keys`; the `.log`
is the terminal text:

```
<repo>/tools/record_avl.sh testdes <here>/testdes-sym.keys <here>/testdes-sym.log
```

OPER, `X` (its FT listing), `FT` to the screen, `FT f.txt`, `W` with
`w.txt`, a blank line out of OPER, `quit`. `OUTTOT` writes the line
" Y Symmetry: Wall plane   at Ysym =    0.0000" to the screen each time:
after `# Vortices` when the listing is on the screen, alone (on the
prompt's line, or after `W`'s question) when it goes to a file. `ft.txt`
and `w.txt` are the files AVL wrote; they hold no symmetry line.
`crates/volar-aero/tests/oper_symmetry.rs` replays it with `oper_session`.

`testdes/` and `hers-zsym05/` (T1293; the latter with a Z ground plane):
OPER, `X`, then `ST`, `SB`, `SM`, `FT`, `FN`, `FS`, `FB`, `VM` and `HM`
each to a file (`st.lst` ...), recorded the same way. AVL prints the
symmetry line on the screen for the first four and in no file.

`testdes-free/` and `hers-zsym05-free/` (T2776): the same at alpha 4 degrees
(`a a 4` before `X`) with free surfaces: in the copy of the sample its first
symmetry flag that is not 0 was changed from 1 to -1 (`iYsym` of testdes,
`iZsym` of hers-zsym05).

`testdes-wall-ground/` and `testdes-wall-free/` (T2779): testdes with both
symmetry planes: in the copy of the sample the header's line `1 0 0.0` was
changed to `1 1 -0.5` (ground plane) and `1 -1 -0.5` (free surface). The
same nine files at alpha 4 degrees, then `MRF` and `ST` with design
variable 2 at 0, 0.1 and -0.1 (`st0.mrf`, `st1.mrf`, `st2.mrf`).
