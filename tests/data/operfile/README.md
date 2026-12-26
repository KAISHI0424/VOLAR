# OPER's S and F commands, recorded (T931)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl supra` in a copy of
`reference/avl-3.52/runs` holding `bad.run` and `warn.run` from here, with
the keystrokes in `supra-file.keys`; the `.log` is the terminal text:

```
cp -r reference/avl-3.52/runs /tmp/avlrun && cp bad.run warn.run /tmp/avlrun
cd /tmp/avlrun
<repo>/tools/record_avl.sh supra <here>/supra-file.keys <here>/supra-file.log
```

OPER, then: `S` to the new file `new1.run`; `S` again (default name)
answered `n` ("Run cases not saved"), `y` and blank (both overwrite); `+`
and `N`; `F` of `supra.run` (cases 1 to 5 read again, case 6 kept);
`F` of a missing file (open error); `F` of `warn.run` (unknown variable
and constraint: two messages, title of case 2); `S` to `new2.run`; `F`
of `bad.run` (read error on line 2: `NRUN = 0`, while the prompt still
shows `2/6`); `F` of `new1.run` (five cases); a blank line out of OPER,
`quit`.

`new1-avl.run` and `new2-avl.run` are the files AVL saved.
`crates/volar-aero/tests/oper_files.rs` replays the session with
`oper_session` in a scratch folder and compares the saved files.
