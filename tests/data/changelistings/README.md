# Listings after a change without another `X`, recorded (T2785)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl SAMPLE` in a copy of
`reference/avl-3.52/runs` (with its `.run` and `.mass` files), with the
keystrokes in `SAMPLE-*.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh SAMPLE <here>/SESSION.keys <here>/SESSION.log
```

Each solves (`X`) a rolling, yawing state, changes one thing and asks for
`ST`, `FT`, `FS`, `FB`, `VM` and, after `MRF`, `FT` and `ST` (or a few of
them) without another `X`. `tests/data/menulistings/` has the same for the
`O` menu and for `RE`'s own items.

| Session | Changed | What AVL then prints |
|---|---|---|
| `plane-params` | `M`: velocity, Mach number, mass, density, inertia, bank | the same listings |
| `plane-cg` | `M`: `X_cg`, `Y_cg`, `Z_cg`, `CDo`; `RE` shown before `MRF` | the same listings; after `RE` with the new reference point in the headers and `ST`'s neutral point, all forces and moments unchanged |
| `plane-shown` | the same, `RE` shown at once; then `O` `S` | the new point in the headers; after `S` the moments and the onset flow about it too |
| `plane-shown-cd` | `X_cg`, `CDo`, `RE` shown, `O` `S`, then `X` | `S` sums with the new `CDo`; `X` solves again |
| `plane-other` | `+`, `M`: `X_cg`, `RE` shown on the new case, back to case 1 | the new case's reference point also on case 1, until `RE` is shown there |
| `plane-constraint` | constraint lines | the same listings |
| `plane-level` | `C1` | the same listings |
| `plane-title` | `N` | the same listings under the new title |
| `plane-newcase` | `+`, `1`, `-` | the same solution, named as the shown case |
| `plane-fetch` | `F` with `plane.run` | the same listings |
| `plane-init` | `I` | "Execute flow calculation first!" |
| `supra-de` | `DE` with a value, twice | "Execute flow calculation first!" |
| `supra-deshown` | `DE` left with a blank line | the same listings |

`crates/volar-cli/tests/replay.rs` replays them all.
