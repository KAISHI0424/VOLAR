# One whole MODE session, recorded (T921)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl supra` in
`reference/avl-3.52/runs` with the keystrokes in `supra-session.keys`; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh supra <here>/supra-session.keys <here>/supra-session.log
```

MODE, then: `2` (case 2), `m` with `v 9` (PARMOD on case 2), `g` (movie
toggle on), `t` with `i 0.1`, `d` with the default `supra.eig` (overlay
on), `?`, `z` ("No plot to zoom": the prompt without the menu), `xyz 3`
(unknown; leaves 3 in `IINPUT(1)`), `,` (selects 3), `g` (off), `-` (not a
number: unknown), `0` (all), `d` (overlay off), `m` with `-` (deletes run
case 1; IRUNE moves to 1), a blank line (leaves MODE), and AVL's menu.

`crates/volar-dyn/tests/mode_session.rs` replays it with `mode_session`.
