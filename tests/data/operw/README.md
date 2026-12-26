# OPER's W (forces file), recorded (T965)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs` holding no `out*.txt` files, with the
keystrokes in `plane-w.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-w.keys <here>/plane-w.log
```

OPER, then:

- `W` answered with a blank line before any file: "No action taken.";
- `X`, `W` with `out.txt`: the total forces (default print flags);
- `W` and a blank line: appended to the open file;
- `O`, `P t t f f` (total and surface forces), blank line back to OPER;
- `W` and a blank line: total and surface forces appended;
- `W` with `out2.txt`: `out.txt` closed, the same listings in the new file;
- a blank line out of OPER, `quit`.

`out.txt` and `out2.txt` are the files AVL wrote.
`crates/volar-aero/tests/oper_w.rs` replays it with `oper_session` in a
scratch folder and compares both files with AVL's apart from round-off
numbers.
