# OPER's options and reference quantities in MODE, recorded (T2783)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl SAMPLE` in a copy of
`reference/avl-3.52/runs` (with its `.run` and `.mass` files), with the
keystrokes in `SAMPLE-*.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh SAMPLE <here>/SESSION.keys <here>/SESSION.log
```

Each changes something in OPER and goes to MODE for `N` (the modes) and `S`
(the system), all but two without an `X` in between:

| Session | Changed in OPER |
|---|---|
| `plane-std` | nothing in the menus; alpha 8, beta 2 and roll and yaw rates, as in the next five |
| `plane-rates` | `O` `R`: the rates about the body axes |
| `plane-geom` | `O` `A`: geometric axis signs |
| `plane-both` | both, then `X` |
| `plane-bref` | `RE` `B`: the reference span the rates are over |
| `plane-refs` | `RE` `C` and `S`, `X`, then `B` |
| `plane-core` | `O` `CW`: the vortex core size |
| `plane-ground` | `O` `Z`: a ground plane at z -3 |
| `bd-forces` | `O` `T` and `N`: the trailing legs' forces, the body's velocity |
| `supra-span` | `O` `S`: the strips' spanwise axis |

`crates/volar-cli/tests/replay.rs` replays them all.
