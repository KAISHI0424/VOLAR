# OPER's `O` menu after `DE`, recorded (T3132)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl SAMPLE` in a copy of
`reference/avl-3.52/runs`, with the keystrokes in `SAMPLE-*.keys`; the
`.log` is the terminal text:

```
<repo>/tools/record_avl.sh SAMPLE <here>/SESSION.keys <here>/SESSION.log
```

The items `S`, `CC`, `CW` and `CS` run `ENCALC`, which puts the design
changes of `DE` in the normals; `X` then adds them a second time. `Z`,
`CC`, `CW` and `CS` drop the setup and the solution, also when the value
stays the same.

| Session | Items |
|---|---|
| `testdes-axis` | `DE`, `S 0.25` (the value it has), `DE` back to 0, `S 0.7` |
| `testdes-cores` | `DE`, `CC 0.02`, another `DE`, `CW` with a blank answer, MODE |
| `supra-sources` | `DE`, `CS` with a blank answer, `Z` ground plane, `DE` 0, `I`, `S` blank |
| `testdes-load` | `S 0.6`, `DE`, then the top-level `LOAD` of `testdes` again |
| `supra-case` | `DE`, then the top-level `CASE` (its changes are 0 again), `CINI` and `MSET` (they stay; T3136) |
| `plane-same` | no design variables: `CC` blank, `Z 0`, `S` blank |
| `testdes-points` | `DE`, `S 0.25`, then other points and a new Mach number: `M` `X`, `RE` `X`, `M` `MN` (T3628) |
| `allegro-points` | no design variables: `S 0.6`, then `M` `X`, `RE` `X` twice with the same value, `M` `MN` |
| `allegro-axis` | no design variables: `S` twice on strips whose legs are not parallel |

`crates/volar-cli/tests/replay.rs` replays them all.
