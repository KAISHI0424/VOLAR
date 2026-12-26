# Listings right after OPER's `O` and `RE` menus, recorded (T2784)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl SAMPLE` in a copy of
`reference/avl-3.52/runs` (with its `.run` and `.mass` files), with the
keystrokes in `SAMPLE-*.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh SAMPLE <here>/SESSION.keys <here>/SESSION.log
```

Each solves (`X`) a rolling, yawing state, changes one thing and asks for
listings without another `X`:

| Session | Changed | What AVL then prints |
|---|---|---|
| `plane-axes` | `O` `A` | the same solution in geometric axes |
| `plane-rates` | `O` `R` | the same listings |
| `plane-forces` | `O` `T` and `V` | the same listings: the forces stay until the next `X` |
| `plane-ground` | `O` `Z` | "Execute flow calculation first!" |
| `supra-span` | `O` `S` | the forces again with the moved strip axes (`cl_norm`) |
| `supra-legs` | `T` on before `X`; then `V`, `T` (off), `S` and `T` in one menu | the forces as `S` found them: without the trailing legs |
| `supra-stale` | `T`, `S` and then `Z` | "Execute flow calculation first!" |
| `plane-rex`, `-reb`, `-rec`, `-res` | `RE` `X`, `B`, `C`, `S` | "Execute flow calculation first!" |
| `plane-recd` | `RE` `CD` | the same listings |

`crates/volar-cli/tests/replay.rs` replays them all.
