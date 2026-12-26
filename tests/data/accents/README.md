# A model with accented names, in two encodings (T3167)

`latin1/` and `utf8/` hold the same small model (`plane.avl`, `plane.mass`,
`plane.run`, `rumpf.dat`): the title, the surface, body and control names and
the run case's name have letters past ASCII, a byte each in the first folder
and two in the second. AVL pads and cuts them by bytes.

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a folder with
those four files and fed `plane-latin1.keys` or `plane-utf8.keys` (the same
answers in the two encodings); the `.log` is the terminal text:

```
GFORTRAN_UNBUFFERED_ALL=y xvfb-run -a <avl> plane < <here>/plane-latin1.keys > <here>/plane-latin1.log
```

The session shows ST, SB, SM, FN, FS, FE, FB, HM and VM on the terminal or
in files, their MRF files, OPER's `N`, `C1`, `M`, `L`, `F`, `S` and `CPOM`,
MODE's `N`, `S` and `W`, then `CASE` and `NAME`. The files AVL wrote are in
`latin1/avl/` and `utf8/avl/`. `plane.run` was saved by AVL too (its bytes
are AVL's in each encoding).

FB's MRF file is left out: AVL writes 40 NUL bytes there instead of the
body's name (`docs/mrf-format.md`).

Used by `crates/volar-cli/tests/accents.rs` and `replay.rs`.
