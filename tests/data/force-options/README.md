# OPER's force options, recorded (T991)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl SAMPLE` in a copy of
`reference/avl-3.52/runs` holding no `SAMPLE.run`, with the keystrokes in
each folder's `.keys` file; the `.log` is the terminal text and the other
files are the listings the session wrote (`.mrf` in AVL's full-precision
format, `MRF`):

```
GFORTRAN_UNBUFFERED_ALL=y xvfb-run -a <avl> SAMPLE < SESSION.keys > SESSION.log
```

| Session | Options switched in the `O` menu |
|---|---|
| `vanilla-legs` | `T` on: the forces on the trailing legs |
| `plane-legs` | `T` on, with control deflections |
| `supra-design` | `T` on, with a design-variable change (`DE`) |
| `bd-forces` | none (`d-`), `N` on (`n-`), `N` and `T` on (`nt-`), `T` on with `N` off (`tv-`; `V` goes on too, but bd has no drag polar), then `B` off (`tvb-`) |
| `testcdcl_surface-drag` | `V` off (`off-`), `V` off and `T` on (`offt-`), both on (`t-`) |

The first four fly at alpha 4 and beta 3 degrees with the three rates set.
`B` toggles `LBFORCE`, which AVL 3.52 never reads: `tvb-ft.lst` equals
`tv-ft.lst`.

`plane-trim.keys` and `.log` were recorded with plane's own `plane.run` and
`plane.mass`: `T` on, `X` (a trimmed case), then MODE's `N`, whose modes come
from the derivatives with the legs' forces. `bd-body` is the same with `N` on
for bd's own seven run cases, and `plane-nodrag` with `V` off for
`plane-cdcl.avl`: plane with a `CDCL` drag polar on its wing, recorded under
the name `plane.avl` with plane's own `.run` and `.mass` files.

`crates/volar-aero/tests/force_options.rs` replays the folders and
`crates/volar-cli/tests/replay.rs` the other three, whose modes
`crates/volar-cli/tests/force_options_dynamics.rs` compares with `volar modes`.
