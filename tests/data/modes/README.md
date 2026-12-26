# MODE's S and SC commands, recorded (T923)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl <sample>` in a
fresh copy of `reference/avl-3.52/runs` (no `.sys` files in it), with
the keystrokes in `<name>-s.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-s.keys <here>/plane-s.log
<repo>/tools/record_avl.sh supra <here>/supra-s.keys <here>/supra-s.log
<repo>/tools/record_avl.sh plane <here>/plane-sblank.keys <here>/plane-sblank.log
```

The `.sys` files are what AVL left in the folder, renamed:

- `plane-s`: MODE, `S` (EXEC from the run case's angles and rates, the
  setup messages, SYSMAT's system) with a blank file name, `SC
  plane.sys` (APPMAT's system, a new file: back to the menu), `S
  plane.sys` answered `n` (not overwritten), `SC plane.sys` answered `y`
  (overwritten: `plane-s.sys`), `S nodir/x.sys` ("* File OPEN error").
- `supra-s`: MODE, `S` on all five run cases with blank names, `SC` with
  a blank name for case 1 and `supra.sys` for case 2 (`supra-s.sys`;
  cases 3 to 5 are not run), then run case `2` and `S` again.

- `plane-sblank` (T1195): MODE, `S` with `  plane.sys` (new file), then
  `S` with `   plane.sys  ` answered `y` ("File  plane.sys  exists."):
  `STRIP` drops the blanks (`plane-sblank.sys`).

- `plane-sfail` (T1184): OPER, the controls fixed at 0 and alpha trimmed
  to Cm -1.41 (which it can't reach, `tests/data/operxfail`), then MODE,
  `S` into `fail.sys` (`plane-sfail-s.sys`) and `SC` into `fail2.sys`
  (`plane-sfail-sc.sys`): ten steps, "Trim convergence failed" and the
  system at the state they left.
- `bd2-s` (T1196): MODE, then for each of the seven run cases `S` and `SC`
  with blank names. The cases move the CG aft; the body keeps the first
  case's setup.

`oper/` holds `S` and `SC` files after OPER's trims (T2767), with its own
README.

`crates/volar-aero/tests/mode_s.rs` replays them with
`mode_session_with_files` and OPER's solver.
