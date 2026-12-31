# Names that AVL cuts inside a letter (T3209)

`cut.avl` is UTF-8 text in which AVL's `CHARACTER` lengths end between the two
bytes of a letter: the title at byte 60 (what the listings show) and at byte 80
(what AVL keeps), the names of two surfaces and the body at byte 40, a control's
and a design variable's at byte 16, and in `cut.run` the run case's name at byte
40. AVL keeps and prints the letter's first byte, which is not text.

Plain AVL 3.52 (`tools/build_avl.sh`), recorded with

```
<repo>/tools/record_avl.sh cut <here>/cut-start.keys <here>/cut-start.log
<repo>/tools/record_avl.sh plane <here>/plane-load.keys <here>/plane-load.log
```

- `cut-start.keys`, in a folder with `cut.avl`, `cut.mass`, `cut.run` and `rumpf.dat`:
  every listing of OPER on the terminal or in files, plain and MRF, `DE`, `M`,
  `L`, `F`, `S` and `CPOM`, MODE's `N`, `S` and `W`, then `CASE`. The files AVL
  wrote are in `avl/`. FB's MRF file is left out: AVL writes 40 NUL bytes there
  instead of the body's name (`docs/mrf-format.md`).
- `plane-load.keys`, in a folder with AVL's own `plane.avl`, `plane.mass` and
  `plane.run` beside `cut.avl`, `cut.run` and `rumpf.dat`: a name typed in
  UTF-8, then `LOAD cut.avl` and `CASE cut.run`.

Only one section has the control with the cut name: AVL takes a second
`CONTROL` line with a name of 16 bytes or more for another control, which no
line of a run case file can reach.

Used by `crates/volar-cli/tests/accents.rs` and `replay.rs`.
