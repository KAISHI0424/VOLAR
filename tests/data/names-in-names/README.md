# Controls named inside other names (T3573)

AVL looks a name of a run file up as a part of each of its names in turn: the
five flight variables, or AVL's own constraints, and then the controls in
their order. `wing.avl` has the controls `yawflap`, `flap` and `roll`, and
`wing.run` gives each a value of its own. `wing.log` is what AVL 3.52 showed
of it, recorded with `tools/record_avl.sh wing wing.keys wing.log`:

| Line of `wing.run` | What AVL shows |
|---|---|
| `yawflap -> yawflap = 1` | `D1 yawflap -> yawflap = 3.000`: the next line wrote over it |
| `flap -> flap = 3` | `D2 flap ->`, without a constraint (twelve NUL bytes for its name) |
| `roll -> roll = 0.01` | `D3 roll -> Cl roll mom = 0.01` |

AVL says nothing about any of them.
