# The top-level MSHO, recorded (T1544)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` and as
`avl supra` in a copy of `reference/avl-3.52/runs`, with the same
keystrokes (`plane-msho.keys`, `supra-msho.keys`); the `.log` files are the
terminal text:

```
cp -r reference/avl-3.52/runs /tmp/mhrec && cd /tmp/mhrec
<repo>/tools/record_avl.sh plane <here>/plane-msho.keys <here>/plane-msho.log
<repo>/tools/record_avl.sh supra <here>/supra-msho.keys <here>/supra-msho.log
```

`MSHO` (MASSHO about the `.avl` file's reference point, a dashed line,
APPSHO), OPER and a blank line out, `MSHO` again, `quit`.
`vanilla-msho.keys` / `vanilla-msho.log` (T1545): `avl vanilla`, which
has no mass file ("Internal mass defaults used"), then `MSHO` and `quit`:
mass 1 at the origin, unit inertias, no apparent mass.

`crates/volar-cli/tests/replay.rs` replays all three byte for byte.
