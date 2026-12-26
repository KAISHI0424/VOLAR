# The top-level NAME, recorded (T1543)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs` without `plane.eig`, with the keystrokes in
`plane-name.keys`; the `.log` is the terminal text and `plane-name.eig`
the file MODE's `W` wrote:

```
cp -r reference/avl-3.52/runs /tmp/nmrec && rm -f /tmp/nmrec/plane.eig && cd /tmp/nmrec
<repo>/tools/record_avl.sh plane <here>/plane-name.keys <here>/plane-name.log
cp plane.eig <here>/plane-name.eig
```

`NAME My Plane`, then OPER `X` and `FT` to the screen ("Configuration:
My Plane"), blank lines out. `NAME` with no argument asks ("Enter new
name"), answered `Other`. MODE `N`, `W` to `plane.eig` (its title line
is `# Other`), a blank line out, `quit`.
`crates/volar-cli/tests/replay.rs` replays it.
