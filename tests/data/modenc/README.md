# MODE's N and C commands, recorded (T922)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl <sample>` in a
copy of `reference/avl-3.52/runs`, with the keystrokes in `<name>.keys`;
the `.log` is the terminal text (the root-locus plot needs X):

```
<repo>/tools/record_avl.sh plane <here>/plane-nc.keys <here>/plane-nc.log
<repo>/tools/record_avl.sh plane <here>/plane-sn.keys <here>/plane-sn.log
<repo>/tools/record_avl.sh supra <here>/supra-n.keys <here>/supra-n.log
<repo>/tools/record_avl.sh supra <here>/supra-skip.keys <here>/supra-skip.log
<repo>/tools/record_avl.sh bd2 <here>/bd2-n.keys <here>/bd2-n.log
<repo>/tools/record_avl.sh bdc <here>/bdc-n.keys <here>/bdc-n.log
```

- `plane-nc`: MODE, `N` (EXEC with 10 iterations, setup messages, three
  steps, the eight modes), then `C` (APPMAT's approximate system from the
  trimmed state: one step of round-off, other modes).
- `plane-sn` (T1185): MODE, `S` (EXEC from the run case's angles and
  rates: three steps, SYSMAT's system) with a blank file name, then `N`
  (EXEC from S's trimmed state: one round-off step) and `C`.
- `supra-n`: MODE, `N` on all five run cases, then run case `2` and `N`
  again.
- `supra-skip`: OPER drives run case 2's beta by CL (alpha already is),
  then MODE on all cases (`0`) and `N`: "** Skipping ill-posed run case"
  for case 2, modes for 1, 3, 4, 5.

- `bd2-n`, `bdc-n` (T1052): MODE, `N` on all seven run cases of the
  samples with a fuselage body (bd2's cases change Mach): AVL's body
  setup follows the session (SETUP messages only where it rebuilds).

`crates/volar-aero/tests/mode_nc.rs` replays them with `mode_session` and
OPER's solver.

- `plane-plots` (T1055): MODE's plot commands before and after `N`:
  `P`, `X`, `R` answer "First compute eigenmodes with N command" and show
  the prompt only; `A`, `H`, `U` print "No active plot" (A checks MODE's
  `LPLOT`, H and U plotlib's REPLOT, which has nothing logged yet); `B`
  "No plot to blow up" (prompt only); after `N` (which draws the root
  locus), `P`, `R` and `U` redraw without text. Recorded as
  `<repo>/tools/record_avl.sh plane <here>/plane-plots.keys <here>/plane-plots.log`.
  (`H` after `N` prints "Writing   PostScript to file  plot.ps ..." and
  writes that file; `X`, `B`, `Z` and `A` on a plot wait for the cursor or
  annotation. VOLAR stops its replay at those as unsupported.)
