# OPER's listings after a visit to MODE, recorded (T3127)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl SAMPLE` in a copy of
`reference/avl-3.52/runs` (with its `.run` and `.mass` files), with the
keystrokes in `SAMPLE-*.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh SAMPLE <here>/SESSION.keys <here>/SESSION.log
```

Each solves (`X`) a rolling, yawing state in OPER, goes to the main menu
and MODE, and comes back to OPER, where AVL answers `ST` with "Execute flow
calculation first!" also when MODE was only looked at: entering OPER drops
the solution. Then `X` and `ST`, `FT`, `FS`, `FB`, `VM`.

| Session | In MODE | Back in OPER |
|---|---|---|
| `plane-moden` | `N` | `RE` shown at the end |
| `plane-modem` | `M`: `X_cg` and velocity, `N` | `O` `S` at the end |
| `plane-modeshown` | nothing | `O` `S` before `X`: still no solution |
| `supra-moden` | `N` | also with run case 3 shown |
| `supra-modecase` | run case 2, `N` | on case 1; `MRF` `FT` at the end |
| `bd-modem` | `M`: `X_cg`, `N` | the bodies' setup about the new point |

`crates/volar-cli/tests/replay.rs` replays them all.
