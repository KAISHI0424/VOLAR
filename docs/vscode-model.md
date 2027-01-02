# `volar/model`: the model tree JSON

The VOLAR language server (`crates/volar-lsp`) answers the custom request
`volar/model` with a JSON view of an open `.avl` document. The VS Code
extension's VOLAR Model tree is built from it (T505, T506).

**Request:** `{"textDocument": {"uri": "<document uri>"}}`.
**Answer:** the object below, or `null` when the document is not open or is
not an AVL configuration file (language id `avl`).

The items (title, surfaces, sections, controls, design variables, bodies)
come from the file's keyword lines, so they are there even while the file has
an error. `header` and `summary` are there only when the file loads.
All `line` and `endLine` values are 0-based (LSP convention).

| Field | Type | Meaning |
|---|---|---|
| `schema` | number | Version of this shape, now `1`; bumped on any incompatible change |
| `status` | `"loaded"` or `"error"` | Whether VOLAR loads the file (as `volar check` does) |
| `error` | object or `null` | For `"error"`: `line` (0-based), `column` (1-based character), `message` |
| `warnings` | number | How many warnings the load gave (0 on error) |
| `title` | object or `null` | The configuration header block: `name` (the title line), `line`, `endLine` |
| `header` | object or `null` | Header values: `title`, `mach`, `iysym`, `izsym`, `zsym`, `sref`, `cref`, `bref`, `xyzRef` (3 numbers), `cdp` (number or `null`) |
| `summary` | object or `null` | AVL's counts after `LOAD`: `bodies`, `surfaces`, `strips`, `vortices` (images included), `controls`, `designs` |
| `surfaces` | array | Each: `name`, `detail` (Nchord, Nspan), `line` (the `SURFACE` line), `endLine`, `noThickness` (T2971: the numbers of its sections without a thickness, for any of which `volar stl` leaves the surface out unless `--flat-thickness` gives it one; empty while the file has an error), `sections`, and `noVortices` (T3087: the editor's note on a surface without vortex elements; no such key for any other surface or while the file has an error) and `doubts` (T4048: the editor's notes on a surface that is on one side only or is a cambered or turned fin, as texts; no such key for any other surface) |
| `surfaces[].sections` | array | Each: `index` (1-based in its surface), `detail` (y, chord), `airfoil` (T2584: the airfoil with its largest thickness and camber, as `volar check --airfoils` prints it; `null` for a flat section or while the file has an error), `line`, `endLine`, `controls` and `designs` (each `{name, line}`) |
| `bodies` | array | Each: `name`, `detail` (Nbody), `line`, `endLine` |
| `controls` | array | One per AVL control variable, in order: `name`, `uses` (each `{surface, section, line}`) |
| `designs` | array | One per AVL design variable, in order: `name`, `uses` |

Controls and design variables are grouped the way AVL numbers them when the
file loads (exact names for controls, name prefixes for design variables);
while the file has an error they are grouped by exact name.

Example (shortened, AVL's `vanilla.avl`):

```json
{
  "schema": 1,
  "status": "loaded",
  "error": null,
  "warnings": 0,
  "title": {"name": "Plane Vanilla", "line": 0, "endLine": 8},
  "summary": {"bodies": 0, "surfaces": 5, "strips": 41, "vortices": 294, "controls": 4, "designs": 0},
  "surfaces": [{"name": "Wing", "detail": "Nchord 8, Nspan 12", "line": 12, "endLine": 55, "sections": ["..."]}],
  "controls": [{"name": "flap", "uses": [{"surface": "Wing", "section": 1, "line": 31}, {"surface": "Wing", "section": 2, "line": 48}]}]
}
```

The full answers for `vanilla.avl`, `bd.avl` and `testdes.avl` are in
`crates/volar-lsp/tests/model/`.

# `volar/geometry`: the 3D view JSON

The server also answers `volar/geometry` (T512) with the points the
extension's 3D view draws for an open `.avl` document. It is built from the
same vortex-lattice mesh as the geometry JSON export (`volar_geom::json`,
T070), and draws what AVL's own geometry plot (`aplotvl.f`) draws.

**Request:** `{"textDocument": {"uri": "<document uri>"}}`.
**Answer:** the object below, or `null` when the document is not open or is
not an AVL configuration file. Points are `[x, y, z]` in AVL's axes (x aft,
y right, z up), in the file's length unit.

| Field | Type | Meaning |
|---|---|---|
| `schema` | number | Version of this shape, now `1` |
| `status` | `"loaded"` or `"error"` | Whether the file loads and its mesh builds |
| `error` | string or `null` | The load or mesh error, for `"error"` |
| `bounds` | object or `null` | `min` and `max` corners of everything drawn (`null` when nothing is) |
| `surfaces` | array | One per AVL surface, `YDUPLICATE` images included, in AVL's order |
| `surfaces[].name`, `source`, `image` | | Name; 0-based index of the `SURFACE` in the file (the model tree's `surfaces`); `true` for an image (it follows its surface and shares its `source`) |
| `surfaces[].component`, `chordwise`, `spanwise` | number | `COMPONENT` index, vortices per strip, strips |
| `surfaces[].strips` | array | Per strip, 4 corners: leading edge left and right, trailing edge right and left (`RLE1`, `RLE2`, `RLE2 + CHORD2 x`, `RLE1 + CHORD1 x`: flat chord lines, as AVL plots them) |
| `surfaces[].sections` | array | Per `SECTION` of the file, in its order, `[leading edge, trailing edge]` of its placed flat chord line (`SCALE`, `TRANSLATE`; mirrored for an image), a side of a strip: what the 3D view outlines for a section picked in the tree (T2881) |
| `surfaces[].airfoils` | array | Per section, the short name of its airfoil: `"NACA 2412"`, the airfoil file's name without its folders, `"AIRFOIL points"`, or `null` for a flat section. The label at the leading edge of a picked section (T3206) |
| `surfaces[].panels` | array | Per vortex element, 4 corners in the same order, at the chord fractions `XPT` of `MAKESURF` (summed from `DXV / CHORDV`; the last edge is the trailing edge). The panels tile each strip exactly |
| `surfaces[].boundLegs` | array | Per vortex element, `[RV1, RV2]` |
| `surfaces[].controlPoints` | array | Per vortex element, `RC` |
| `surfaces[].noVortices` | string | Only on a surface without vortex elements (its `panels` are empty): the note the editor shows on its `Nchordwise`. The 3D view draws its strips in grey with this text as tooltip (T3087) |
| `surfaces[].doubts` | array | Only on a surface that is on one side only, or is a cambered or turned fin: the editor's notes on it, which its tooltip has while no run's numbers are shown (T4048) |
| `bodies` | array | One per AVL body, images included: `name`, `source` (0-based `BODY` index in the file), `image`, `nodes` (each `[x, y, z, radius]` of the source line, `RL` and `RADL`) |

# `volar/geometryItems`: the 3D view's Show menu (T2847)

What AVL's geometry plot draws besides the panels (`aplotvl.f` `PLOTGEOM`:
chord lines, bound and trailing legs, control points, normals, camber lines,
loading, axes), as the numbers its lines are made of. The request is
`volar/geometry`'s, and so are the answer's `schema`, `status` and `error`
and the order of its surfaces, strips and vortex elements.

| Field | Type | Meaning |
|---|---|---|
| `reference` | object | `Sref`, `Cref`, `Bref` (1 for a value of 0 or less) and `xyz`, the file's reference point |
| `limits` | object | `min` and `max`, AVL's geometry limits (`GLIMS`), which its axes are made for: every strip's left edge and each body's ends |
| `controls` | array | The control names, in AVL's order |
| `surfaces[].wake` | boolean | `LFWAKE`: `false` for a `NOWAKE` surface |
| `surfaces[].leadingEdges`, `chords`, `stripNormals` | array | Per strip, `RLE`, `CHORD` and `[ENSY, ENSZ]` |
| `surfaces[].legCentres`, `normals`, `lengths` | array | Per vortex element, `RV`, `ENC` and `DXV` |
| `surfaces[].slopes` | array | Per vortex element, the camber line's slope as `PLOTGEOM` takes it, half the sum of `ENC`'s and `ENV`'s x components |
| `surfaces[].deflected` | array | For each control that turns a normal of the surface: `control` (its place in `controls`, from 0) and per degree of it the changes of `normals` and `slopes` |

# `volar/sweep`: the sweep editor's form JSON (T1614)

The form of an open sweep file (language `volar-sweep`: files named
`*.sweep.toml`), for the sweep editor. Parameters: `{"textDocument":
{"uri": ...}}`. The answer is `null` for a document that is not a sweep
file; otherwise `{"schema": 1, "error": E, "sweep": S}`. When
`volar_io::sweep::parse_sweep` refuses the file, `E` is `{"line",
"message"}` (the same message the editor shows as an error over that
line) and `S` is `null`; otherwise `E` is `null`, the answer also has
`"files": {"model", "mass", "run", "polars"}` (T1740: each key's error when the file
it names, beside the sweep file, does not read, as the editor's
diagnostic on that line says; else `null`; T1922: the editor also marks a
level column (`sp_level`, `dutch_roll_level`, `phugoid_level`, `roll_level`, `spiral_level`, `roll_spiral_level`) without `hq_category` and `hq_class` on its line, with
`volar sweep`'s message, when the mass file reads, T1923 each
mode column when no mass file reads, T1924 each column
`volar sweep` does not know (T1943: every one, not only the first), with its "is none of" message, T1925 each
parameter `volar sweep` can't bind (T1945: every one, and every bad
derived path), with its message, when the model
reads, T1926 an `[output]` sensitivity path the model does not
have (T1944: each one), T1927 a `[[derived]]` path that is not a model value, T1928 a
derived expression that divides by zero at a point, up to
`DERIVED_CHECK_POINTS` points, which T1942 reports first and without the
model, as `volar sweep` refuses it first; T1929: more points than
`max_points` is marked on that line, with or without the files), `"points"` (T1746: the
number of points the sweep runs, the count `volar sweep` checks against
`max_points`; `null` when it is too large to count), `"paths"` (T1751:
the names a parameter may set, in the order `volar sweep` binds them: the
run-case names `alpha`, `beta`, `pb2V`, `qc2V`, `rb2V`, `Mach`, `CDo`, `X_cg`, `Y_cg`, `Z_cg`,
then, when the model beside the sweep file reads, its control and design
names, the trim targets `CL`, `CY`, `Cl`, `Cm`, `Cn` the base run case
trims a variable to that the sweep does not set (T1560) and its model
paths, each once), `"columns"` (T1753: the `[output]`
column names `volar sweep` knows: its outputs, derivatives and mode
columns, then when the model reads `downwash(NAME)`, `shear(NAME)` and
`bending(NAME)` (T3961) of each surface and `Cma(NAME)`
and the other derivatives of each surface and body, T3259, T3277), `"uses"` (T1758: `{"mass", "run"}`, the files `volar sweep`
reads: the named file beside the sweep file, or else the model's
companion, when it reads; `null` when none does; `uses` itself is `null`
for a document without a file path), `"used_lines"` (T3096: what the sweep
uses, the lines `volar check` prints for it in its own folder, which the
Sweeps view's tooltip shows; `null` without a file path, and while a file
it names does not read or a derived expression divides by zero), `"cases"` (T1758: the run cases of
that run file, `{"number", "title"}` each; empty without one),
`"derived_error"` (T1931: `{"line", "message"}` of the first
`[[derived]]` expression that divides by zero at a point, which the form
shows under that expression; `null` otherwise), `"mach_warnings"` (T2209:
`{"line", "message"}` for each `Mach` parameter value outside
0 <= Mach < 1, naming the points that take it, which the form shows under
that parameter's values; empty otherwise), `"dropped_trims"` (T2363:
`{"path", "message"}` for each swept path whose trim in the base run
case the sweep drops, as `volar sweep --dry-run --json` lists them, which
the Sweeps view's tooltip shows; empty otherwise), `"held"` (T3249:
`{"path", "swept", "sensitivity"}` for each header value, such as `Xref`,
that the base run case has its own of: why `volar sweep` refuses a sweep over
it, `null` for `Mach`, and why a sensitivity to it; and T3960, for a sweep with a
`load_factor`, `alpha`, `qc2V` and `CL`, which that sets (`sensitivity` `null`), and
`Sref` and `Cref`, which it takes (`swept` `null`); the form doesn't offer
these), `"load_factor_error"` (T3960: what the base run case lacks for the
`load_factor`, as `volar sweep` refuses it, which the form shows under "Load
factor"; `null` otherwise), `"no_wake_lag"` (T2771:
`{"message", "lag_pairs"}` when the sweep's rate terms find no wake lag in
the model, as the text editor notes on `rate_terms`: the
`UPSTREAM:DOWNSTREAM` names to give, or `null` when a name can't stand in
the list, which the form's button under "Rate terms" fills in; `null`
otherwise), `"left_out"` (T3329: `{"line", "message"}` when the base run case
has no line for a value, such as `X_cg`, that the model gives and the sweep
doesn't set: the case's line in the run file and the words of `volar sweep`,
which the form shows under "Run case" and the Sweeps view in its tooltip;
`null` otherwise), `"case_notes"` (T3940: an array of such objects, when that
case's center of gravity lies far outside the airplane or, with mode columns,
no solid body has its inertias, shown at the same two places; empty without
any), `"split_wings"` (T3969: an array of the notes of `volar sweep` on surfaces of
the model that meet but stand in different components, which the form shows under
"Model (.avl)" and the Sweeps view in its tooltip), `"reference_doubts"` (T4058: the
same for a `Sref` or `Bref` of half the wing or of other units), `"exact_points"` (T3397: that `fast` is for the
sensitivities alone, because the base run case trims, the sweep has section
polars or (T3421) an output column has every point go through AVL's trim loop,
such as a mode's, which the form shows under "Fast path"; `null` otherwise), `"extended_polars"`
(T3682: `{"above", "below", "left", "message"}` with `extend_polars`: the angles
past which the section polars are made up, `null` where none goes on that way, how
many stay as they are, and the words of `volar sweep`, which the form shows under
"Carry polars on past stall"; `null` otherwise, and `files` has the refusal as
`extend_polars` when none of them can be carried on), `"no_flap_table"` (T3795:
`{"controls", "message"}` when the sweep has a stall column and turns a control on
strips with a polar, but the side file has no flap table for it: its names and the
words of `volar sweep`, which the form shows under "Section polars"; `null` otherwise,
and for more than 100,000 points), `"polar_warnings"` (T3934: an array of `volar
sweep`'s warnings about the section polars, with the side file as the sweep names
it, which the form shows there too; empty without any),
and `S` is:

| Key | Type | Meaning |
|---|---|---|
| `model`, `mass`, `run`, `csv` | string (`mass`, `run`, `csv` or `null`) | The file names as written |
| `case`, `load_factor` (T3960), `max_points` | number or `null` | `[sweep]` `case`, `load_factor` and `max_points` |
| `hq` | object or `null` | T1913: `[output]` `hq_category` and `hq_class` as `{"category", "class"}` (the level columns' MIL-F-8785C category and class) |
| `sensitivity_steps` | array of numbers | T1559: `[output]` `sensitivity_steps`; empty when the file doesn't have it |
| `sensitivity_tol` | number or `null` | T1559: `[output]` `sensitivity_tol` |
| `mode_system` | object or `null` | T1603: `[output]` `approximate`, `rate_terms` and `lag` as `{"approximate", "rate_terms", "lag"}`, each `null` when the file doesn't have it; `null` with none of them |
| `kappa` | number or `null` | T2680: `[output]` `kappa`, the `past_mcr` column's technology factor |
| `polars` | object or `null` | T2992: `[sweep]` `polars`, `karman_tsien`, `wave_drag` and `extend_polars` (T3674) as `{"file", "karman_tsien", "wave_drag", "extend_polars"}` (`wave_drag` `null` when the file doesn't have it) |
| `fast` | boolean or `null` | `[sweep]` `fast` |
| `sampling` | object | `{"kind": "factorial"}`, `{"kind": "zip"}` or `{"kind": "lhs", "samples", "seed"}`; `seed` is a string (a u64 does not fit a JavaScript number) |
| `parameters` | array | In file order: `path`, `line` (of its `[[parameter]]` header, from 1) and `values`: `{"kind": "list", "values"}`, `{"kind": "count", "start", "stop", "count"}`, `{"kind": "step", "start", "stop", "step"}` or `{"kind": "bounds", "start", "stop"}` (Latin hypercube) |
| `derived` | array | `[[derived]]` values: `path`, `expr` (as written), `line` |
| `columns`, `sensitivities` | array | `[output]` entries: `name`, `line` |

`volar/sweepPoints` (T1748) takes the same parameters and answers the
first points the sweep runs, for the editor's "Preview points": `null` for
a document that is not a sweep file or does not parse; otherwise
`{"parameters": [path...], "total": n, "points": [[value...]...]}`, the
first 20 rows of `SweepFile::points` (one value per parameter, in file
order). `total` is the point count (`null` when too large to count);
`points` is `null` when the sweep has more than 100 000 points. With
`[[derived]]` tables `derived` (T2594) holds their `paths` and, as
`points`, their values at the same rows; it is left out when an expression
divides by zero at one of them. The preview shows them after the
parameters, as the CSV does.

`volar/airfoil` (T2581) takes `textDocument` (a model on disk) and
`airfoil`, the digits of a NACA 4- or 5-digit section and optionally a
thickness in percent (`"2412"`, `"2412 11.5"`). It answers `{"name", "file",
"path", "text"}`, the file "New Airfoil File" writes beside the model:
`text` is what `volar airfoil` prints, or `null` when `file` holds it
already. A file with other text is kept (`naca2412-2.dat` is next). For an
airfoil that does not exist the answer is `{"error"}`. Nothing is written.

`volar/polarsFile` (T3059) takes `textDocument` (an open `.avl` document of a
file on disk) and answers `{"file", "path", "text"}`, the `NAME.polars` that
"New Section Polars File" writes beside the model: a commented line per
section with a proposed polar file, one per airfoil, and `text` `null` when
there is such a file already. For a model that can't be read or has no surface the
answer is `{"error"}`, and `null` for any other document. Nothing is written.

`volar/massFile` (T3871) takes `textDocument` (an open `.avl` document of a
file on disk) and `unit` (`"m"`, `"ft"`, `"in"`, `"cm"` or `"mm"`, the model's length
unit; metres without it) and answers `{"file", "path", "text", "run"}`, the
`NAME.mass` that "New Mass File" writes beside the model, `text` `null` when
there is such a file already. `run` is the name of the run file (its editor's
text counts) whose first case has the mass and inertias that `text` has, with
lengths of 1 m as AVL takes them without a mass file; `null` when they are made
up from the model's size, in `unit`. For a model that can't be read the answer
is `{"error"}`, and `null` for any other document. Nothing is written.

`volar/sweepRowModel` (T3143) takes `textDocument` (a sweep file on disk; its
saved text counts), `csv` (a CSV that it wrote, as its `csv` key names it) and
`row` (from 1), and answers `{"path", "text"}`: the `.avl` file that `volar sweep
--models` writes for that point as `model-N.avl`, with the path it would have in
the folder of the sweep's own model, where its airfoil files are. The editor
opens it there as an unsaved document (`untitled:/folder/model-2.avl`), whose
marks, outline and 3D view find the airfoil files as a saved model's do. `text`
is `null` where nothing of the model is swept or derived, and `path` the sweep's
own model. When the sweep file is not the one that wrote the CSV (its points
differ), or the CSV has no such row, the answer is `{"error"}`.

`volar/renamedNames` (T3507) takes `textDocument` (an `.avl` or `.polars` file,
open or not), its `text` and `files`, the renames about to be made, of files or
folders: `[{"from": URI, "to": URI}]`. It answers how the document names its
airfoil, body or polar files afterwards, also when it moves itself:
`{"edits": [{"line", "from", "to", "text"}], "kept": [{"line", "name", "now"}]}`,
lines and characters from 0, with `kept` the names that stay because `now` would
be read as another name on that line. The model's name in the first line of a
`.polars` file that `volar/polarsFile` started is among the edits (T3516). Nothing is written.

`volar/stlFacts` (T2970) takes `textDocument` (an `.avl` file on disk) and
optionally `flatThickness` (the setting `volar.stlFlatThickness`; 0 leaves
flat surfaces out). It answers what Export STL's message says about the mesh:
`{"skipped": [{"kind", "name", "reason"}], "overlaps": [[name, name]],
"thinnest": {"name", "section", "thickness"}}`, from `volar stl --info --json`
(`docs/cli-json.md`), whose own copy of the mesh is a temporary file; `null`
without the program or a mesh. `thinnest` (T2982) is the thinnest of all the
wing sections with its solid's name, `null` for a mesh of bodies only.

`volar/sweepSummary` (T1771) takes the same parameters and answers the
summary behind the editor's "Show summary" button: `null` for a document
that is not a sweep file; otherwise `{"csv", "summary", "error"}`. `csv`
is the full path of the file's `csv` key (beside the sweep file, where
`volar sweep` writes it; `null` without the key), and `summary` is what
`volar sweep --summary CSV --json` prints (`docs/cli-json.md`), run by the
server with the program `volar/run` uses. Without a summary, `summary` is
`null` and `error` says why: `the sweep file does not parse`, `the sweep
file has no csv key: name a CSV file under Output`, `NAME is not written yet: run the sweep`, the
missing-program message of `volar/run`, or the program's own message.
Once asked, the editor watches that CSV file and asks again whenever it
is written, replaced or deleted (T1772), so a finished run shows its
summary without a click. It also looks at the file once a second (T3995):
a watcher hears nothing of what was written before it had started, and on
a network drive maybe nothing at all.

`volar/sweepFirst` (T2702) is behind the line under that summary, "Where does
OUTPUT reach VALUE": the same parameters with `column`, `value` (as typed, a
text) and `per` (a parameter, or `null`). It answers `{"csv", "first",
"error"}`: `first` is what `volar sweep --summary CSV --first COLUMN=VALUE
--between --json` prints (with `--per PARAMETER`, when there is one), and
`error` as above, so the refusals are the program's. `where` (T3825; a list,
which may be left out) holds conditions such as `Mach = 0.3`, passed on as
`--where`: the editor gives those of the filter over the results, so that the
answer is of the rows that the plot shows.

`volar/sweepBest` (T2621) is behind the line after that one, "Where is OUTPUT
least": the same parameters with `column`, `greatest` (`true` for the greatest
value; `false` when left out), `per` and `where` as above. It answers `{"csv", "best",
"error"}`: `best` is what `volar sweep --summary CSV --best COLUMN --json`
prints (with `--greatest` and `--per PARAMETER` as asked), and T3303 with
`--between` where one parameter varies and the output is no level and no count
of strips, so each row has the place of the parabola through it and the two
beside it (`between`), which the plot marks with a dashed ring.

`volar/sweepSensitivities` (T3377) takes the same parameters with `paths`, a
list of model paths (`all` and `shape` as on the command line; every path
without one), and answers `{"sensitivities", "error"}`: what `volar sweep FILE
--sensitivities PATH,... --json` prints for the file as it stands in the editor,
saved or not, in which a path that failed is a row with its message; or `null`
and why there is none. With `doubled` true (T3408) it is that of `--doubled`:
each path has its numbers at twice the model's vortex counts too.

While the program works for one of these requests the server answers the others
(T3383): a hover comes at once. `volar/sweepSensitivities` can take minutes and
has the program to itself; the rest wait for each other, one program at a time,
in the order asked, each with the documents as they were when it was asked.
`$/cancelRequest` ends the program, or takes a request out that waits, and its
answer is the error `RequestCanceled` (-32800); `volar/sweepRerun` finishes what
it has begun, since it writes a CSV. The server's end ends the program too.

The editor's "Show results" (T1617) needs no request of its own: the
extension reads the CSV that `volar/sweep`'s `csv` key names (up to 20 MB)
and `media/sweep-results.js` makes the plot and the table. Its columns are
the parameters' (`target(CL)` for a trim target), the derived values', the
outputs and `error`; when they are not the sweep file's (it was edited since
the run) the table shows without the plot. "Run sweep" asks for the results
as well, so they appear when the run writes the CSV.

`volar/sweepRerun` (T1788) takes the same parameters and runs `volar sweep
FILE --rerun-failed CSV --output CSV --force --json` for the file's `csv` key
(the editor's "Rerun failed", "Complete the CSV"): `null` for a document
that is not a sweep file; otherwise `{"csv", "ok", "error"}`. It refuses
before running (`ok: false`) when the file does not parse, has no csv key,
differs from the saved file (`save the sweep file first`), its CSV is not
written yet, or the program is missing; otherwise `error` is the
program's message when it fails.
`before` and `after` (T1791) are the failed rows' counts before and after
a run, `null` without one: from the program's JSON answer's `rerun`
object (T1793), or, when a program older than T1792 refuses `--json`
there (a usage error, exit code 2), from a second run without it and its
`volar sweep: N failed points run again: ...` line. `stillFailed` (T1794) lists
the rows (from 1) that still fail, from the JSON answer's
`summary.failed_rows` (`null` from an older program); the editor's
notice names the first ten, and its "Show rows" button (T1795) opens the
CSV with the first of them selected (row r is line r; the header is line 0). The
summary table's caption links each failed row number it lists (T1796): a
click opens the CSV at that row the same way. "Copy failed" (T1799) copies the CSV's
header and failed lines as `volar sweep --summary CSV --failed` prints
them, read by the extension (no program needed). "Copy as parameters" (T1800)
copies the failed points as the `[[parameter]]` tables Rerun failed
writes.

T1946: on a sweep file the server also answers `textDocument/codeAction`
with quick fixes for each unknown `[output]` column in the range: the
known column names at most 2 edits away (nearest first, then in the
`columns` order above, at most 3), each replacing the name inside its
quotes (`volar_lsp::sweep::column_fixes`). T1947: also for each
`[[parameter]]` `path` that is none of `paths`, the nearest of `paths`
by the same rule, on its `path = ` line (`volar_lsp::sweep::sweep_fixes`);
T1948: with the model, each sensitivity or `[[derived]]` path that names
no value of it gets the nearest of its model paths. T1949: each fix
names the published diagnostic it fixes (`diagnostics`), and a lone
candidate is `isPreferred`. T2922: the name a parameter's or path's
refusal offers ("did you mean `WING`?"; T2930: an `[output]` column's and
a `[[derived]]` expression's too) comes first and is the preferred
one, with every wrong word of the path changed at once. T1950: a mode column without a mass file
(none named, no companion) offers `mass = "NAME"` after the `model`
line for each `.mass` file beside the sweep file (at most 3, by name).
T1951: a level column without `hq_category`/`hq_class` offers both keys
after `[output]` for category A, B or C with class IIL.
T3425: `fast = true` where it changes nothing, because every point is solved
exactly (`exact_points` above) and the sweep has no sensitivities, is marked as
information in the words of `volar sweep`, and its fix removes the line.

# `volar/sweepEdit`: form changes as text edits (T1615)

Applies one change of the sweep editor's form to an open sweep file.
Parameters: `{"textDocument": {"uri": ...}, "change": C}`. The file is
edited with `toml_edit`, so comments, key order and every untouched line
stay byte for byte, and the answer is a `WorkspaceEdit` with one
`TextEdit` over the changed span only (none when nothing changes); the
client applies it like a hand edit (one undo step). `null` for a document
that is not a sweep file. When the result would not parse, the request
fails with the parser's message (`line N: ...`) and nothing changes.
The sweep editor shows that message above the form, after the label of
the field it came from (T1969, "Run case: line 4: ..."); a refused change of a
parameter's field (`parameter.N.path`, its values kind or values) or a
derived value's path or expression (`derived.N.path`, `derived.N.expr`)
also shows it under that field (T1959, T1960), as does a refused change of
the `[output]` columns or sensitivities (T1963) or of the sampling,
samples or seed (T1964) or of the run case (T1965, in place of the case
field's own note) or of the CSV file (T1966) or "Levels for" (T1967) or of the model, mass or run file (T1968, in
place of the field's file note), until the field is edited
again (T1961).

| `C.op` | Other keys | Change |
|---|---|---|
| `set` | `table` (`sweep` or `output`), `key`, `value` | Sets the key (string, number, boolean or array); `value: null` removes it. A missing table is added at the end. A new `sensitivities` list (T2608) keeps each path's step in `sensitivity_steps` (0.0001 for an added path), and `null` also removes `sensitivity_steps` and `sensitivity_tol` |
| `addParameter` | `path`, `values` | A new `[[parameter]]` right after the last one |
| `removeParameter` | `index` | Removes it with its comments |
| `moveParameter` | `from`, `to` | Reorders the parameters; each keeps its text |
| `setParameterPath` | `index`, `path` | |
| `setParameterValues` | `index`, `values` | Replaces `values`/`start`/`stop`/`count`/`step` (the kind may change) |
| `addDerived`, `removeDerived`, `setDerived` | `path`, `expr`; `index`; `index`, `path`?, `expr`? | The same for `[[derived]]` |
| `setLevels` (T1913) | `levels` (`[category, class]` or `null`) | Sets `[output]` `hq_category` and `hq_class` together (the parser takes them only together), or removes both; the editor's "Levels for" field sends it |
| `setModeSystem` (T2597) | `approximate`, `rate_terms` (each a boolean or `null`), `lag` (`"x"`, `"along"` or `null`) | Sets the mode columns' options in `[output]` to exactly these (a missing one is `null`: removed), so `lag` can't stay without the `rate_terms = true` it needs; the editor's "Approximate modes", "Rate terms" and "Wake lag" fields send it |
| `setPolars` (T2994) | `file` (string or `null`), `karman_tsien` (boolean or `null`), `wave_drag` (number or `null`), `extend_polars` (boolean or `null`, T3674) | Sets `[sweep]` `polars`, `karman_tsien`, `wave_drag` and `extend_polars` to exactly these; without a `file` its options go too, which the parser takes only with it. The editor's "Section polars", "Mach 0 polars", "Wave drag factor" and "Carry polars on past stall" fields send it |
| `replaceParameters` (T1801) | `parameters` (`[{path, values}]`, at least one) | Every `[[parameter]]` replaced where the first stood (its comment kept); `[sweep]` gets `sampling = "zip"` and loses `samples` and `seed`. The editor's "Paste parameters" sends it with the clipboard's `[[parameter]]` tables |

`values` is the `values` object of `volar/sweep` (`list`, `count`, `step`
or `bounds`); whole numbers are written as integers, as by hand.

# `volar/run`: run a case (T118)

Runs run case `case` (from 1) of an open `.avl` file. Parameters:
`{"textDocument": {"uri": ...}, "case": N}`, and optionally
`"derivatives": true` or `false` and `"modes": true` or `false` (both default
`false`), and `"trimCl"`: a finite number (T1630, VOLAR: Trim), which runs
`volar trim FILE --case N --json --quiet --cl X` in
the solve's place (the same JSON, with the Newton steps under `trim`) and
takes the derivatives at the trimmed state (T1662: `volar derivs
--state-from FILE`, FILE the trim's JSON written to the temporary folder and
removed after the run, which sets alpha, beta, every control the trim reached
and its nonzero stability-axis rates as `--alpha`, `--beta`, `--control`,
`--roll-rate`, `--pitch-rate`, `--yaw-rate` would). T1648: `"trimVelocity"`, a
positive finite number (not with `trimCl`), trims for level flight at that
velocity (`--velocity V`), and `"zeroMoments"`, an object whose optional
`cm`, `roll` and `yaw` are lists of control names (no other key), trims
those controls to zero Cm, Cl or Cn (`--cm-zero`, `--roll-zero`,
`--yaw-zero`, in that order); either one makes the run a `volar trim` as
`trimCl` does. T3895: `"trimLoadFactor"`, a finite number (not with `trimCl`
or `modes`), trims for a pull-up with the lift at that many times the weight,
at `trimVelocity` or the run case's speed (`--load-factor N`). T3316: `"trimCg"`, a finite number, with or without the
other targets, puts the center of gravity at that x in the `.avl` file's
lengths (`--cg=X`), for the trim, the derivatives (`volar derivs --cg=X`)
and all else the run is asked for. T3914: `"trimStaticMargin"`, a finite
number (not with `trimCg`), puts it at that static margin instead, in percent
of Cref (`volar trim --static-margin=N`); the rest of the run then takes the
place this trim found, which is the `reference` of its answer. With a trim, `modes` runs `volar modes` with the same targets
(T1663). Empty lists ask for nothing. T1691: `"elements": true` (default
`false`) adds `--elements` to the solve or trim, so each strip of `result`
also has `dcp`, its vortices' Delta Cp front to back (docs/cli-json.md);
the 3D panel colours each panel by it. T2694: `"forces": true` (default
`false`, only with `elements`) makes that `--elements=force`, so each strip
also has `force`, each vortex's `[x, y, z]` per unit dynamic pressure in the
file's axes; it takes another solve, so the 3D panel asks for it when its
**Vortex forces** are shown. T2676: `"criticalMach": true` (default `false`)
adds `--critical-mach` to the solve or trim, so each strip also has `t_c`,
`sweep` and `mcr`, and the case `critical_mach_strips` and
`near_critical_strips` (docs/cli-json.md), for the results panel's strip
tables. T2944: `"technologyFactor"`, a positive number, only with
`criticalMach` true, is their `--kappa`, Korn's technology factor (the
`volar.technologyFactor` setting). T3002: `"sectionPolars": true` (default
`false`; the `volar.sectionPolars` setting) runs a file `NAME.avl` that has a
`NAME.polars` beside it with those section polars: every command gets
`--polars=NAME.polars`, the file as saved (`--convergence` too, T3617, and
`--whole-angles`, T3618); `result.polars` then names the file. Without the file it
changes nothing. T3643: `"decamber": true` (default `false`; only with
`sectionPolars` true) also runs `volar solve --decamber` with them, or
`volar trim --decamber` with a trim's targets: which strips stall
([decambering.md](decambering.md)). T3179: `"forceOptions"` (default `[]`; the
`volar.forceOptions` setting) holds any of `"trailing-legs"`,
`"no-profile-drag"` and `"body-velocity"`, each once: AVL's force options,
given as `--trailing-legs` and so on to every command but
`volar solve --convergence`, which takes none; `result.force_options` then says which are on. T2961: `"casesOf"`, the URI of another
`.avl` file, which need not be open: when this file has no companion `.run`
file, on disk or open, every command gets the other one's as `--run` (and
its `.mass` file as `--mass` when this file has none either), so that two
versions of an airplane fly the same case in a comparison; without a `.run`
file there either it changes nothing. T1907: `"levels"`, a MIL-F-8785C
category and class such as `"A,IIL"` (`A`, `B` or `C`, a comma, then `I`,
`IIL`, `IIC`, `III` or `IV`; the `volar.levels` setting), adds `--levels` to
`volar modes`, so each mode has its `level` and `requirement` (T1993, the
MIL-F-8785C requirement it was judged by; the Modes table's row hover and
its "Levels judged by" list show it, T1994-T1996, and since T2747 the number a
roll, spiral or phugoid mode was judged by) and the short period its
`cap`.
T1890: `"conditions": true` (default `false`) adds `--conditions` to `volar
modes`, so each mode has its eigenvalue's `condition` number. T3271:
`"eig": PATH` (only with `modes`) also writes them as AVL's eigenvalue file,
in the place of one that is there: ask before. T3245:
`"wholeAngles": true` (default `false`) also runs `volar trim
--whole-angles`, with a trim's targets. T3250: `"downwash": true` (default
`false`; only with `elements`) adds `--elements=normalwash`, so each strip
of `result` has the flow through its control points by source. T3647:
`"pressures": true` (default `false`; only with `elements`) adds
`--elements=pressure`, so each strip has the pressure coefficients on the
lower and the upper side of its panels (docs/cli-json.md), of the run's very
state; the warnings on strips without one are left out of `error`, as their
`"NaN"` or `null` says it. T2827:
`"convergence": true` (default `false`) also runs `volar solve
--convergence`, a second solve with twice the vortex counts; T3205: with a
trim, `volar trim --convergence` with its targets, which holds the trimmed
state on the finer mesh; T3791: in the same run `--trim-convergence`, which
trims the case to its targets again there. T2671: `"shear": true` (default `false`)
also runs `volar shear --torsion`, with the trim's targets if there is one (T3201).
T3298: `"fresh": true` (default `false`; only with `modes`) finds the modes
with `volar modes --fresh`, the case from a session of its own, for one that
only a case before it, which has no trim, keeps from trimming; with section
polars, whose modes are always found so, it changes nothing.
Bad parameters get the InvalidParams error `bad volar/run parameters (...)`.
The server runs the `volar`
program, `volar solve FILE --case N --json --quiet` in the file's folder,
on the file **as saved** (with its companion `.run` and `.mass` files), so
`result` is exactly `volar solve --json`'s object (docs/cli-json.md). The
program is `VOLAR_CLI` when set, else `volar` beside the `volar-lsp`
executable, else the first `volar` on `PATH`. `null` for a document that is
not an open `.avl` file.

| Key | Type | Meaning |
|---|---|---|
| `schema` | number | 1 |
| `ok` | boolean | Whether `volar solve` succeeded |
| `result` | object or `null` | Its JSON (also when it fails after printing some) |
| `error` | string or `null` | Its error output, or why it could not run (`can't find the volar program: ...`, `can't run PATH: ...`) |
| `stale` | boolean | Whether the editor's text differs from the file on disk (the disk file is what ran) |
| `casesFrom` | string | Only when `casesOf` was used (T2961): the names of the files taken from there, such as `vanilla.run` or `bd.run and bd.mass` |
| `derivatives` | object or `null` | Only when the request has `"derivatives": true` (T120, the results panel): `volar derivs FILE --case N --by-surface --json --quiet` once the solve succeeded (docs/cli-json.md), with `--trefftz-slopes` too where both symmetry planes are on (T3778), and with `--per-g` where the run case has a speed and a weight (T3945), as `--per-g=V` after a trim for the speed V (T3946), else `null`; a failure's output goes to `error` as `volar derivs: ...` |
| `modes` | object or `null` | Only when the request has `"modes": true` (T1629, VOLAR: Show Modes): `volar modes FILE --case N --cg-margin --closed-forms --json --quiet` once the solve succeeded (it trims the run cases before N in order, as AVL's session does before its MODE menu), else `null`; a failure's output goes to `error` as `volar modes: ...` |
| `margins` | object or `null` | With `modes` (T3153): how far each force and moment derivative, the mass and each principal inertia can change before a mode crosses neutral stability, and which `mode`: the case's `margins` of `volar modes FILE --case N --margins 1,0 --json --quiet` as `down` and of `--margins 1,3` as `up`, with the trim's targets; `null` where `modes` is; a failure's output goes to `error` as `volar modes --margins ...` |
| `convergence` | object or `null` | Only when the request has `"convergence": true` (T2827, VOLAR: Check Mesh Convergence): the `convergence` object of `volar solve FILE --case N --convergence --json --quiet` (docs/cli-json.md) once the solve succeeded, else `null`; a failure's output (such as a surface whose doubled count AVL can't take) goes to `error` as `volar solve --convergence: ...` |
| `trimConvergence` | object or `null` | With `convergence` (T3791): the `trim_convergence` object of `volar trim FILE --case N --convergence --trim-convergence --json --quiet` with the trim's targets (without them the run case's own), its `moved` empty when no target moves anything; `null` when the case has no trim on the finer mesh, and `error` then says so as `volar trim --trim-convergence: ...` |
| `wholeAngles` | object or `null` | Only when the request has `"wholeAngles": true` (T3245, VOLAR: Check Large Deflections): the `whole_angle_trim` object of `volar trim FILE --case N --whole-angles --json --quiet` (docs/cli-json.md) once the solve succeeded, else `null`; a failure's output goes to `error` as `volar trim --whole-angles: ...`, and with section polars the warning of strips that leave their tables only in this trim (T3625) |
| `decambered` | object or `null` | Only when the request has `"decamber": true` (T3643): the `decambered` object of `volar solve FILE --case N --polars=NAME.polars --decamber --json --quiet` (docs/cli-json.md) once the solve succeeded, `null` without a `NAME.polars` or where the program refuses; its own warnings, such as strips past their largest lift, go to `error` |
| `notDecambered` | string | Only after such a refusal (T3651): why, in the program's words (a strip's angle past its polar's last one; `--decamber` takes neither `"trailing-legs"` nor `"body-velocity"`) |
| `shear` | object or `null` | Only when the request has `"shear": true` (T2671, VOLAR: Show Shear and Bending): `volar shear FILE --case N --torsion --json --quiet` (docs/cli-json.md) once the solve succeeded, else `null`; a failure's output goes to `error` as `volar shear: ...` |

# `volar/runCases`: the run cases in the tree (T119)

Lists the run cases of an open `.avl` file for the VOLAR Model tree's "Run
cases" node. Parameters: `{"textDocument": {"uri": ...}}`. The server reads
the companion `.run` file (the `.avl` name up to its first `.`, then
`run`) itself, with the editor's configuration for the control names, as
`volar runcases FILE.run --json` reads it. When the `.run` file is open in
an editor (language `avl-run`), its editor text is read instead, saved or
not (T1619); T1639: `volar/run` reads it too, from a temporary copy beside
the `.avl` file (`.volar-unsaved-*.run`, passed to every command as `--run`
and removed after the run) when it differs from the file on disk, and its
answer is then stale. T1671: an open `.mass` editor (language `avl-mass`)
that differs from the `.mass` file on disk is read the same way
(`.volar-unsaved-*.mass`, passed as `--mass`). Without a `.run` file, or when
AVL reads no case from it (a value that is not a number), the list is
AVL's one default case, as `volar solve` uses it. `null` for a document
that is not an open `.avl` file. Clicking a case in the tree sends
[`volar/run`](#volarrun-run-a-case-t118) with its number.

| Key | Type | Meaning |
|---|---|---|
| `schema` | number | 1 |
| `run` | string or `null` | The `.run` file read, or `null` when it can't be opened |
| `cases` | array | One `{"number", "title", "trim", "constraints", "apart", "level", "xCg", "cantTrim"}` per case: number from 1, title (`-unnamed-` when the file gives none), the variables a constraint other than their own value drives (the case needs trim), and (T1676) for each of them `{"variable", "constraint", "value"}`: the constraint's name as the `.run` file writes it (`CL`, `Cm pitchmom`, a control's name) and its target; (T2835) `"apart"`, the same three keys for each variable, trimmed or not, whose constraint or value is not the same in every case of the same title and trimmed variables (empty when the title or the trims tell the case apart, or nothing does; absent for AVL's default case); and (T1717) `"level": {"CL", "velocity", "velocityUnit", "lengthUnit", "timeUnit"}`, the case's `CL =` and `velocity =` values (AVL's level-flight pair; absent for AVL's default case) and (T1718) the velocity's unit as `volar runcases` names it from the `.mass` file (`Lunit/Tunit` without one), with (T2858) that file's length and time units; and (T3316) `"xCg"`, the x of its center of gravity (`X_cg =`) in the `.avl` file's lengths (absent for AVL's default case); and (T3571) `"cantTrim"`, only of a case that no command can trim: why, as `volar check` says it (``add `pb/2V -> pb/2V = 0` to the run case``) |
| `error` | string or `null` | Why there are no cases: `the .avl file doesn't load: ...`, or `RUN:LINE: a blank value or run-case index; AVL 3.52 stops with ...` |

# `volar/roots`: every case's eigenvalues (T2845)

The root locus plot's numbers. Parameters: `{"textDocument": {"uri": ...}}`,
and T3005, T3179: optionally `"sectionPolars"` and `"forceOptions"`, and
T3271 `"eig"`, for every case's roots, as `volar/run` takes them, and T3298
`"fresh"` for `--fresh`, every case by itself.
The server runs `volar modes FILE --json --quiet` for the open `.avl`
document (every run case trimmed in order, as AVL's `MODE` does with its
`N`), with an unsaved `.run` or `.mass` editor's text as `volar/run` takes
it. The answer has `volar/run`'s keys: `result` is that command's JSON (its
`cases`' `eigenvalues`, `modes`, `state` and `parameters`), `ok` says that a
case has eigenvalues, and `error` holds the command's message and why the
`skipped` cases have none. `null` for a document that is not an open `.avl`
file.

# `volar/locus`: a run case's modes over a swept parameter (T3284)

The curves of a root locus. Parameters: `{"textDocument": {"uri": ...},
"case": N, "sweep": {"parameter": ..., "range": "FROM:TO:COUNT"}}`, and
optionally `"sectionPolars"`, `"forceOptions"` and (T3335) `"levels"`, as
`volar/run` takes them; `"levels": "A,IIL"` adds each mode's level at each value.

| `parameter` | `volar locus` | Also in `sweep` |
|---|---|---|
| `speed` | `--speed` | `"level": true` for `--level`, `"trimEach": true` for `--trim-each` (with `sectionPolars`) |
| `mass` | `--mass` | |
| `cg` | `--cg` | |
| `loop` | `--loop` | `"control"` and `"state"`, the damper's; `"degrees": true` for `--degrees`, `"washout": "4"` for `--washout 4` (T3347), `"servo": "0.1"` for `--servo 0.1` (T3365) |

`"crossings": true` in `sweep` is `--crossings` for any of them but with
`"trimEach"`, which the command refuses beside it.

The server runs `volar locus FILE --case N --json --quiet` with these, and
with an unsaved `.run` or `.mass` editor's text as `volar/run` takes it
(`--mass-file` here, since `--mass` is the sweep). `"eig": PATH`, optional,
writes AVL's eigenvalue file too, in the place of one that is there (`--eig
PATH --force`): ask before. The answer has `volar/run`'s keys: `result` is
that command's JSON ([cli-json.md](cli-json.md)), whose `series` has a column
pair per mode, `ok` says that there is one, and `error` holds the command's
message. `null` for a document that is not an open `.avl` file.

# `volar/bode`: a run case's frequency response (T3348)

How the case's dynamics answer a sine of a control or of the air's velocity.
Parameters: `{"textDocument": {"uri": ...}, "case": N, "input": {...}}`, and
optionally `"sectionPolars"` and `"forceOptions"`, as `volar/run` takes them.

| In `input` | `volar bode` |
|---|---|
| `"control": NAME` or `"gust": "u"` (`"v"`, `"w"`): one of them | `--control`, `--gust` |
| `"frequency": TEXT`, optional | `--frequency`, with spaces allowed |
| `"degrees": true`, `"db": true`, optional | `--degrees`, `--db` |
| `"loop": {"state": ..., "gain": TEXT}`, optional, with `"washout": TEXT` and `"servo": TEXT` optional in it | `--loop STATE=GAIN`, `--washout`, `--servo`: the margins of that damper's loop instead |

The server runs `volar bode FILE --case N --json --quiet` with these, and with
an unsaved `.run` or `.mass` editor's text as `volar/run` takes it. The answer
has `volar/run`'s keys: `result` is that command's JSON
([cli-json.md](cli-json.md)), whose `series` has each state's gain and phase by
frequency, `ok` says that there is one, and `error` holds the command's
message. `null` for a document that is not an open `.avl` file.

# `volar/response`: a run case's time response (T3352)

How the case's states move after a step or a doublet of a control, or a step
gust. The parameters and the answer are those of `volar/bode`, with `volar
response FILE --case N --json --quiet` in its place, whose `series` has the
time and each state.

| In `input` | `volar response` |
|---|---|
| `"control": NAME` or `"gust": "u"` (`"v"`, `"w"`): one of them | `--control`, `--gust` |
| `"step": TEXT` | `--step` |
| `"doublet": TEXT`, `"time": TEXT`, `"dt": TEXT`, each optional | `--doublet`, `--time`, `--dt` |
| `"damper": {"control": NAME, "state": "r", "gain": TEXT}` with an optional `"washout": TEXT` and `"servo": TEXT`, optional (T3357) | `--damper`, `--washout`, `--servo` |
| `"degrees": true`, optional | `--degrees` |

# `volar/stall`: a run case's lift curve past stall (T3009)

The stall curve plot's numbers. Parameters: `{"textDocument": {"uri": ...},
"case": N, "alphas": TEXT}`, and optionally `"sectionPolars"`, as `volar/run`
takes it, `"damping": true` for `--damping`'s numbers (T3020),
`"autorotation": true` for `--autorotation`'s (T3401), `"inducedDrag": true` for
`--induced-drag`'s `CDind` (T3727) and `"cmZero": NAME` for
`--cm-zero NAME`, the curve with that control holding the pitching moment at
zero (T3451), or `NAME=MIN:MAX` with its stops too (T3481), `"cg": TEXT` for `--cg`, the center of gravity at another x
(T3456), and `"extendPolars": true` for `--extend-polars`, the polars carried
on past their last angles (T3466), `"refine": true` for `--refine`, the
largest lift between the angles (T3489), and `"control": "NAME=LIST"` for
`--control`, whose result has a curve per deflection where the list has several
(T3058), and `"atCl": TEXT` for `--at-cl`, the angle that carries a lift
(T3751), or a list of them, with spaces allowed around its commas (T3757), and
`"atSpeed": TEXT` for `--at-speed`, the same for one or more speeds (T3813). `"otherDrag": TEXT` beside
`"inducedDrag"` is `--other-drag`'s number, the drag of what has no strips, or `CDo`
for the run case's (T3980), and `"speedPolar": true` beside it is `--speed-polar`, the
speed and the sink rate of each angle's glide (T3987). `"ownSpeed": true` is
`--own-speed`, each angle's polars at the speed that the airplane glides at there
(T4008). Without a
`NAME.polars` the answer's `needsPolars` is the name of the one missing, which
`volar/polarsFile` starts (T3059). `alphas` is `volar stall --alpha`'s text, with spaces allowed around
its commas. The server runs `volar stall FILE --case N --alpha ALPHAS --json
--quiet` with the `NAME.polars` beside the file, with `--trim-with-polars` for
`sectionPolars` (the runs then trim with them too), and with an unsaved `.run`
or `.mass` editor's text as `volar/run` takes it. The answer has `volar/run`'s
keys: `result` is that command's JSON ([cli-json.md](cli-json.md)), `ok` says
that an angle was solved, `controls` are the model's control names (T3451), and
`error` holds the command's messages, the largest CL and the start of stall
among them, or how to add the polars that are not
there. `null` for a document that is not an open `.avl` file.

# `volar/survey`: the flow at points off the model (T2855)

The arrows of AVL's off-body flow survey (OPER's `OB` menu, its `P`).
Parameters: `{"textDocument": {"uri": ...}, "case": N, "points": TEXT,
"state": RUN}`. `points` names the points, apart by `;`: `X,Y,Z` is one
point, `X,Y,Z:X,Y,Z:COUNT` a line and `P1:P2:P3:P4:N:M` a grid as `volar
survey`'s `--line` and `--grid` take them, and anything else is a file of
points (`--points`), relative to the `.avl` file's folder. `state`, optional,
is the `result` of the run on show, whose angles, rates and deflections the
survey takes (`--state-from`), so the flow of a trimmed run is the trimmed
one.

The server runs `volar survey FILE --case N --json --quiet` with these, and
with an unsaved `.run` or `.mass` editor's text as `volar/run` takes it. The
answer has `volar/run`'s keys: `result` is that command's JSON, whose
`points` have each `point` and its `velocity` over the freestream speed, and
`error` says why there is none, such as what is wrong with the points. `null`
for a document that is not an open `.avl` file.

# `volar/eigenvalues`: an eigenvalue file's roots (T2846)

The root locus plot's overlay. Parameters: `{"text": ...}`, the file's text
(MODE's `W`, or `volar modes`). The server reads it as AVL's `D` does
(`EIGINP`): run cases 1 to 25, twelve roots each. The answer is
`{"schema": 1, "roots": [{"case", "re", "im"}, ...], "error"}`; `error` says
why there are no roots (AVL's "File READ error", a file without its three
heading lines, or none in it), else `null`.

# `volar/checkFiles`: files that are not open (T3218)

"Check All Models" sends `{"uris": [...]}`, the `.avl` files of the
workspace, and (T3233) its sweep files and the `.mass`, `.run` and `.polars`
files that stand beside a model. The end of the name says what a file is, and
any other name is a model's. The server publishes the diagnostics of each one
that no editor has open, as it is on disk, and answers
`{"files": [{"uri", "errors", "warnings"}]}` in the same order: how many
errors and warnings each has (hints are not counted), both null for a file
that can't be read. An open one is counted as its editor has it.

The marks stay until the next `volar/checkFiles`: they are published again
when one of these files or a `.dat` file changes on disk (those of the
`.polars` files also when a `.csv`, `.pol` or `.txt` file does), and when an
editor closes the file. Files the next request leaves out lose their marks.

# Files changed on disk (T2383)

The client watches the `.avl`, `.mass`, `.run`, (T2391) `.dat`
airfoil and body files, (T2994) section polar side files and (T3066) the
polar files these name, of the workspace
(`**/*.{avl,mass,run,dat,polars,csv,pol,txt,sweep.toml}`, T2384) and, for an open sweep file outside it, that file's folder
(`*.{avl,mass,run,dat,polars}`, T2385), and sends their changes as
`workspace/didChangeWatchedFiles`. The server then publishes every open
sweep and `.avl` file's diagnostics again and, when the client takes it,
sends `workspace/inlayHint/refresh` once (T2382), so the title, count and
case hints and the error marks follow those files. A changed `.avl`,
`.dat`, `.csv`, `.pol` or `.txt` file publishes every open side file's
diagnostics again. Changes to other files do nothing.
