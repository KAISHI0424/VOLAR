# OPER's listings written to files, recorded (T963)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs` holding no `out*.txt` files, with the
keystrokes in `plane-file.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-file.keys <here>/plane-file.log
```

OPER, `X`, then:

- `ft out1.txt`: a new file;
- `ft out1.txt`, answered `a`: appended;
- `hm out1.txt`, answered `o`: overwritten (AVL rewinds and writes, so the
  file ends after the hinge moments: `hm-overwritten.txt`);
- `fn out1.txt` answered `c`, and again answered `x`: "* Data not written";
- `fs` with `out2.txt` typed at the file-name prompt (`fs.txt`);
- `ft nodir/x.txt`: "* Filename error *" (no such folder);
- a blank line out of OPER, `quit`.

`crates/volar-aero/tests/oper_listing_files.rs` replays it with
`oper_session` in a scratch folder and compares both files with AVL's,
apart from round-off numbers.
