# Files that start with a byte order mark (T3213)

A small wing of our own, saved as Windows' programs save text: with UTF-8's
byte order mark, or in UTF-16. `plane-marks.keys` loads each file AVL reads in
one session of its sample `plane.avl`; `plane-marks.log` is what AVL 3.52 said,
recorded with `tools/record_avl.sh plane plane-marks.keys plane-marks.log` in
a folder with these files and the sample. `refused.log` is its answer to `load
comment` and `load wide`, recorded the same way: `volar replay` stops at a model
AVL refuses.

| File | Starts with | AVL 3.52 |
|---|---|---|
| `comment.avl` | UTF-8's mark, a comment | takes the comment for the title and stops at line 2 |
| `title.avl` | UTF-8's mark, the title | reads it; the mark is part of the title |
| `title.mass`, `title.run` | UTF-8's mark, a value or `Run case` line | reads them as without the mark |
| `note.avl` | no mark | the model of `note.mass` and `note.run` |
| `note.mass` | UTF-8's mark, a comment | calls the comment a bad data line |
| `note.run` | UTF-8's mark, an empty line | reads it as without the mark |
| `foil.dat` (of `foil.avl`) | UTF-8's mark, a point | takes the first point for the airfoil's name: CL is -0.004 where it is 0.293 with the flat wing's `note.avl` |
| `wide.avl` | UTF-16 | read error on line 2 |
| `widerun.run` | UTF-16 | read error on line 2; the run cases stay as they were |
| `widefoil.dat` | UTF-16 | `File READ error`, and a flat airfoil |
| `widemass.mass` | UTF-16 | stops with a Fortran runtime error, so it is not in the session |
