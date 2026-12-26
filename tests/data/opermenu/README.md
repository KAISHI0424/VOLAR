# OPER's menu text, recorded (T927)

Plain AVL 3.52 (`tools/build_avl.sh`) run in `reference/avl-3.52/runs` on
the samples' own files with the keystrokes in each `.keys` file (`oper`,
`?`, a blank line out of OPER, one out of AVL); the `.log` is the terminal
text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh plane <here>/plane-menu.keys <here>/plane-menu.log
```

Samples: plane, supra, b737 (controls), circle (no controls), bd (bodies).
`crates/volar-aero/tests/oper_menu.rs` replays all five.
