# MODE's run-case selection, recorded (T898)

Plain AVL 3.52 (`tools/build_avl.sh`) run in `reference/avl-3.52/runs` on
supra (five run cases) with the keystrokes in each `.keys` file; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh supra <here>/supra-select.keys <here>/supra-select.log
```

- `supra-select`: `,` first (AVL's `IINPUT(1)` is undefined there: "not
  defined"), `2`, `0` (all), `-1` and `6` (not defined), `5`, `1.5` and
  `F1` (not numbers: "Option not recognized"), `2,3` (2), `q 4` then `,`
  (selects 4, the stale `IINPUT(1)`), `+3`, ` 3`, `t` with a blank line
  (the T menu, back to the prompt without the menu), `1 2` (1).
- `supra-stale`: what a command's arguments leave in `IINPUT(1)`: `q 3 x`
  (3, although the read fails on `x`), `q 2.5` (0), `q 4,,5` (4), `q` (0),
  each followed by `,`.

`crates/volar-dyn/tests/mode_case_selection.rs` replays both.
