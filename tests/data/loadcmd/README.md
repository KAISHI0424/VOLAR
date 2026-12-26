# The top-level `LOAD` of a second configuration, recorded (T2786)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl SAMPLE` in a folder
with the `.avl`, `.dat` and `.mass` files of `reference/avl-3.52/runs`, the
sample's own `.run` file and `late.avl` from here, with the keystrokes in
`SAMPLE-*.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh SAMPLE <here>/SESSION.keys <here>/SESSION.log
```

| Session | Loads | Also |
|---|---|---|
| `plane-again` | `plane` (no `.avl`), then the last name with a blank answer | options of the `O` menu before and after |
| `plane-missing` | a file that isn't there, twice, then `plane.avl` | the first configuration stays; the solution is gone |
| `plane-testdes` | `testdes.avl`, `plane.avl` | design variables, half a wing |
| `plane-supra` | `supra.avl` | `CINI`, `MSHO`, MODE |
| `bd-plane` | `plane.avl`, `bd.avl` | bodies; a wing without controls over one with an aileron |
| `supra-plane` | `plane.avl`, `supra.avl` | five run cases kept, with a mass file |
| `vanilla-plane` | `plane.avl`, `vanilla.avl` | trims, MODE |
| `testdes-late` | `late.avl`, `plane.avl`, `late` | `DE` before the `LOAD` and after it, `HM`, `MRF` |
| `bd-late` | `late.avl`, `d81.avl` | a moved spanwise axis |

`late.avl` declares its control and its design variable on the last surface
only. AVL sets a surface's control and design data for the variables
declared so far, so on the first surfaces it goes on with what the
configurations before left there (`volar_geom::leftover`): the control
derivatives of a loaded model are not those of a fresh start. `LOAD` also
makes the new normals before it clears the design changes `DE` made.

`crates/volar-cli/tests/replay.rs` replays them all.
