# MODE after a failed trim (T863)

`fail.avl` and `fail.mass` are copies of the `plane` sample; `fail.run`
holds plane's run case twice, case 2 with CL 60 (alpha too large).
`fail.log` is plain AVL 3.52 (`tools/build_avl.sh`) run in this folder
with the keystrokes in `fail.keys` (MODE's `N`: EXEC with 10 iterations,
SYSMAT and the eigenmodes, for each run case in turn):

```
cd tests/data/modefail
<repo>/tools/record_avl.sh fail fail.keys fail.log
```

Case 1 converges in 3 steps. Case 2 starts from case 1's state, its first
step takes alpha to 590 degrees and EXEC stops with "Cannot trim.  Alpha
too large."; MODE still builds the system at the state EXEC left (case 1's
trim) and prints the same eight modes again.
`crates/volar-aero/tests/mode_trim_failure.rs` replays it.
