# OPER's DE command, recorded (T968)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl <sample>` in a
copy of `reference/avl-3.52/runs`, with the keystrokes in `<name>.keys`;
the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh <sample> <here>/<name>.keys <here>/<name>.log
```

- `testdes-de` (testdes, five design parameters, no `.run` file): pairs
  (`2 -0.3 9 9` sets only Des2), `?` shows the table, `abc` gives
  "* Bad input", a lone `5` takes the change the last line left (1.0);
  then `X` solves with the changes and `DE` shows them.
- `testdes-edge`: `X`, then indices 0, 6 and -1 ("Index k out of bounds.
  Input ignored."), `2.9 4` (k truncated to 2), `,` (empty fields keep the
  last pair), `FT` ("* Execute flow calculation first!": a change clears
  the solution), `I` (changes zeroed), `DE`.
- `supra-de` (one design parameter, `twist`): pairs, `?`, an index out of
  range, "* Bad input", a lone `1`, then `X` and `DE`.
- `testdes-dexx` (T1059): `DE` with the pairs `1 0.5` and `3 -0.2` and a
  blank line to finish, `XX`, `ST` and `SB`
  to the screen, `MRF`, `ST` again: the design-derivative columns
  (`Des1 g01` ..) at the changed state. ST and SB's text, like FT's,
  shows the "Y Symmetry: Wall plane" line (DERMATS and DERMATB call
  OUTTOT, which writes it to the screen).
- `plane-de`: plane has no design parameters ("* No design parameters
  are declared").

`crates/volar-aero/tests/oper_de.rs` replays them with `oper_session`.
