# What the main menu's commands leave of a solution, recorded (T3137)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl bd` and `avl supra` in a
copy of `reference/avl-3.52/runs`, two configurations with a body, with the
keystrokes in `SAMPLE-flags.keys`; the `.log` is the terminal text:

```
cp -r reference/avl-3.52/runs /tmp/flags && cd /tmp/flags
<repo>/tools/record_avl.sh bd <here>/bd-flags.keys <here>/bd-flags.log
```

`X` and `ST` of run case 1 and of case 2, and then again after each of `CINI`,
`MASS SAMPLE.mass`, `MSET 0`, `NAME`, `CASE SAMPLE.run` and `LOAD SAMPLE.avl`.

What `avl.f` clears, and what the logs show of it:

| Command | Flags | Seen |
|---|---|---|
| `CINI`, `NAME`, `MASS` | none | the next `X` builds nothing |
| `MSET`, `CASE` | `LSOL`, `LSEN` | the same: `OPER` clears `LSOL` anyway |
| `LOAD` | all, with `LAIC` and `LSRD` | `Building normalwash AIC matrix...` and the bodies' lines a second time |

So after `CINI` and `MSET`, which move the reference point (to the `.avl` file's
and to the mass file's), the bodies' part of the rate derivatives keeps the
point of the session's first `X`: with it `Cmq` of bd is -12.079108, and
-12.079592 in a session that starts with `CINI`, `MASS` and `MSET`; supra's are
-16.941260 and -16.942037.
`crates/volar-cli/tests/replay.rs` replays them.
