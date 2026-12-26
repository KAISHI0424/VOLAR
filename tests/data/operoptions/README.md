# OPER's O menu (OPTGET), recorded (T938)

Plain AVL 3.52 (`tools/build_avl.sh`) started in `reference/avl-3.52/runs`
with the keystrokes in the `.keys` files; the `.log` files are the
terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh supra <here>/supra-options.keys <here>/supra-options.log
<repo>/tools/record_avl.sh testcdcl-section <here>/entry.keys <here>/testcdcl-section-entry.log
<repo>/tools/record_avl.sh testcdcl_surface <here>/entry.keys <here>/testcdcl_surface-entry.log
```

`supra-options`: OPER, `O`, then `a`, `r`, `v`, `b`, `n`, `t`, `h`, `d`
(toggles); `p` asked, answered `t t t t`; `p f,,t` (a null item); `p x`
(not logical: asked, a blank answer keeps the flags); `p .true. f`; `z`
with flag `1` and z `0.5`; `z` with `0`; `z` with `abc` (back to the
menu); `z` with a blank line, then `-1` and `-0.3`; `s 0.4`; `s` asked,
`abc` (back to the menu); `s` asked, blank (kept); `s 2` (clamped to 1);
`cc 7` (5); `cw` asked, `3`; `cs -9` (-5); `cs` asked, blank; `q` (not
recognized); blank lines out of `O`, OPER and AVL.

`testcdcl-*-entry`: OPER, `O` and out: these files carry `CDCL` polars,
so profile drag starts on.

`crates/volar-aero/tests/oper_options.rs` replays them.
