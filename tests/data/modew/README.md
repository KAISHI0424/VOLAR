# MODE's W command, recorded (T924)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl <sample>` in a
fresh copy of `reference/avl-3.52/runs` (no `.eig` files in it), with
the keystrokes in `<name>.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-w.keys <here>/plane-w.log
<repo>/tools/record_avl.sh plane <here>/plane-before-n.keys /dev/null
<repo>/tools/record_avl.sh supra <here>/supra-w.keys <here>/supra-w.log
<repo>/tools/record_avl.sh supra <here>/supra-skip-w.keys <here>/supra-skip-w.log
<repo>/tools/record_avl.sh plane <here>/plane-wd.keys <here>/plane-wd.log
<repo>/tools/record_avl.sh plane <here>/plane-cw.keys <here>/plane-cw.log
<repo>/tools/record_avl.sh plane <here>/plane-wblank.keys <here>/plane-wblank.log
```

The `.eig` files are what AVL left in the folder, renamed:

- `plane-before-n.eig`: `plane.eig` after MODE, `W` with the default
  name before any `N` (the three header lines only).
- `plane-w.eig`, `other-w.eig`: `plane.eig` and `other.eig` after
  `plane-w`: `W` before `N` (writes the header), `W` again with `n` to
  the overwrite question ("Eigenvalues not saved."), `N`, `W` with `y`
  (overwrites `plane.eig`), `W other.eig` (new file), `W` with a blank
  answer to the question (overwrites), `W nodir/x.eig` (no such folder:
  nothing printed), `W` again (the failed name is the default now), and
  `W other.eig` answered `No` (not saved).
- `supra-w.eig`, `supra2-w.eig`: `supra.eig` and `supra2.eig` after
  `supra-w`: `N` on all five run cases, `W` (all cases), run case `2`,
  `W supra2.eig` (case 2 only).

- `supra-skip-w.eig` (T1183): `supra.eig` after `supra-skip-w`: MODE
  `N` on all cases, OPER drives case 2's beta by CL (`b c 0.5`), MODE
  `0`, `N` ("** Skipping ill-posed run case 2"), `W`: case 2's lines are
  the first `N`'s eigenvalues.

- `plane-wd` (T1192, terminal text only): MODE `N`, `W` (default
  `plane.eig`), then `D` with a blank answer: the overlay reads the file
  just written ("Overlay plotting enabled").

- `plane-cw.eig` (T1193): `plane.eig` after `plane-cw`: MODE `N`, `C`,
  `W`: APPMAT's eigenvalues, which replaced `N`'s.

- `plane-wblank.eig` (T1194): `my file.eig` after `plane-wblank`: MODE
  `N`, `W my file.eig`, `W` again answered `y` ("File  my  exists.").

`crates/volar-aero/tests/mode_w.rs` replays them with
`mode_session_with_files` and OPER's solver.
