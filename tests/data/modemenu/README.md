# MODE's menu text, recorded (T920)

Plain AVL 3.52 (`tools/build_avl.sh`) run in `reference/avl-3.52/runs` on
the samples' own files with the keystrokes in each `.keys` file; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh supra <here>/supra-menu.keys <here>/supra-menu.log
```

- `supra-menu`: MODE, `?` (menu again), three unknown commands (`xyz`,
  `k`, `mm`), a blank line (back to AVL's menu). Five run cases, SI units.
- `plane-menu`: MODE, one unknown command (`q`), a blank line. English
  units.

MODE prints `3 Ixx <inertia unit>` on entry: a debugging `write` left in
AVL 3.52's amode.f. `crates/volar-dyn/tests/mode_menu.rs` replays both.
