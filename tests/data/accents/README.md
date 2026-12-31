# A model with accented names, in two encodings (T3167)

`latin1/` and `utf8/` hold the same small model (`plane.avl`, `plane.mass`,
`plane.run`, `rumpf.dat`): the title, the surface, body and control names and
the run case's name have letters past ASCII, a byte each in the first folder
and two in the second. AVL pads and cuts them by bytes.

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a folder with
those four files and fed `plane-latin1.keys` or `plane-utf8.keys` (the same
answers in the two encodings); the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-latin1.keys <here>/plane-latin1.log
```

The session shows ST, SB, SM, FN, FS, FE, FB, HM and VM on the terminal or
in files, their MRF files, OPER's `N`, `C1`, `M`, `L`, `F`, `S` and `CPOM`,
MODE's `N`, `S` and `W`, then `CASE` and `NAME`. The files AVL wrote are in
`latin1/avl/` and `utf8/avl/`. `plane.run` was saved by AVL too (its bytes
are AVL's in each encoding).

FB's MRF file is left out: AVL writes 40 NUL bytes there instead of the
body's name (`docs/mrf-format.md`).

`plane-mixed.keys` is a session in UTF-8 on the Latin-1 model, recorded the
same way in a copy of `latin1/`: the names typed for the configuration, two run
cases and the files keep their UTF-8 bytes in the listings, beside the model's
own Latin-1 ones. AVL's files are in `mixed/` under plain names: `ft.txt` is
its `Kräfte.txt`, `out.run` its `größe.run` and `m.eig` its `Überführung.eig`
(`Schräge.dat`, a survey of no points, is empty) (T3192).

`plane-names-latin1.keys` and `plane-names-utf8.keys` name files with accents in `MASS`,
`LOAD` and `CASE`, recorded in a copy of `latin1/` that also holds
`flügel.avl`, `größe.mass` and `fälle.run`, copies of `plane`'s files whose
names were in the keystrokes' encoding (T3200).

`plane-midway-mass.keys` and `plane-midway-load.keys` start AVL's own `plane`
(plain ASCII) and type names in UTF-8, then read the session's first Latin-1
file, `midway/units.mass` with `MASS` (as `größe.mass`) or `midway/wing.avl`
with `LOAD` (as `flügel.avl`; `größer.mass` is a copy of `plane.mass`), and type
more names. `midway/mass.run` and `midway/load.run` are the run cases each saved
as `größe.run` (T3203).

`plane-model-names.keys` starts the model of `utf8/` and reads `midway/units.mass`
between two solves: the model's own UTF-8 names stand beside the mass file's
Latin-1 unit in every listing after it. `plane-model-units.keys` starts AVL's own
`plane`, reads `midway/units-utf8.mass` (as `whole.mass`; its unit is UTF-8) and
then loads `midway/wing.avl` (as `flügel.avl`), whose names are Latin-1 (T3208).

`plane-run-start.keys` starts the model of `utf8/` with `midway/title.run` as its
`plane.run`: the run case's title is Latin-1 there and the control names are UTF-8.
`plane-run-case.keys` starts `utf8/` whole and reads `latin1/plane.run` (as
`plain.run`, whose control names AVL doesn't find in the model) and
`midway/title.run` with `CASE` and OPER's `F`. AVL prints every title in the bytes
it was read or typed with. `midway/run-start.run` and `midway/run-case.run` are the
run cases each saved as `out.run` (T3845).

Used by `crates/volar-cli/tests/accents.rs` and `replay.rs`.
