# `volar` JSON output

Some `volar` commands can print their result as JSON for scripts (and later
the GUI). The output is one JSON object on one line, followed by a newline,
on standard output. Keys are in alphabetical order. Nothing is printed on
standard error, and the exit code is the same as without `--json`. A command
that has no result to give prints its message on standard error and nothing
on standard output, as without `--json`; for a run case that can't be trimmed
see [the last section](#when-a-run-case-cant-be-trimmed).
Each command's schema is in `docs/schema/`; the numbers follow the
rules of VOLAR's geometry JSON (`volar_geom::json`, schema
[`schema/geometry.schema.json`](schema/geometry.schema.json)).

## `volar check --json <file.avl>` (T193)

Schema: [`schema/check.schema.json`](schema/check.schema.json).
For several files (`volar check --json plane.avl vanilla.avl sweep.toml`, T3097)
the output is one array, each file's object as alone, in the order given, and
the exit code is 1 when one of them would give 1.
The run-case file beside the `.avl` file (`<name>.run`, which AVL's start-up
reads; T628) is under `run`, as the text output ends with its warnings and a
line such as `vanilla.run: 5 run cases, 0 warnings`; `volar runcases --json`
gives its cases.

The file loads (exit code 0):

```json
{"bodies":0,"file":"vanilla.avl","latin1":false,"run":{"cases":5,"file":"vanilla.run","left_out":[],"warnings":[]},"status":"loaded","summary":{"bodies":0,"controls":4,"designs":0,"iysym":0,"izsym":0,"mach":0.0,"strips":41,"surfaces":5,"vortices":294,"ysym":0.0,"zsym":0.0},"surfaces":5,"wake_cores":[{"core":[0.0,0.22422607981566606,1.0],"downstream":"H-stab","height":0.0908484651908968,"radius":1.056041516,"strip_width":0.0454242325954484,"upstream":"Wing"}],"warnings":[]}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The file name as given on the command line |
| `status` | `"loaded"` | The file loads as AVL loads it |
| `latin1` | bool | The file is not UTF-8 and was read as Latin-1 (the text output's note) |
| `warnings` | array | One `{"line": n, "message": text}` per warning, in the order AVL meets them (the text output's `file:n: warning: text` lines; with `--json` they are here and not on stderr, which stays empty, so `volar check` needs no `-q`). For a missing airfoil or body file also `likely`, the file that is likely meant (`foils/sd7037.dat`, T3529), as a name from the `.avl` file's folder, where there is one; so in the errors of a `.polars` file and of a sweep file |
| `surfaces` | number | Surfaces AVL builds, `YDUPLICATE` images included |
| `bodies` | number | Bodies AVL builds, `YDUPLICATE` images included |
| `run` | object | Only with a run-case file beside the `.avl` file (T3321): its `file`, how many `cases` it has, its `warnings` (as above; since T3566 also, at its header, each run case that no command can trim, and why), and `left_out`, the cases without a line for a parameter that the `.avl` file gives (T3319), where AVL takes 0: each one's `line`, `case`, `message` (the text output's note) and `parameters`, the `.avl` file's values by name (`{"X_cg": 0.5}`). `not_for_modes`, only when there is one: the cases that give a mass or an inertia but have no line for something else `volar modes` needs (T3842), and those that give neither beside a `.mass` file with masses (T3949), each with its `line`, `case`, `message` and `parameters`, the names (`["density"]`). `odd_inertias`, only when there is one: the cases with a mass whose `Ixx`, `Iyy` and `Izz` no solid body has (T3935), each with its `line`, `case` and `message`. `far_centers`, only when there is one: the cases whose center of gravity lies farther outside the airplane than it is long (T3938), with the same keys. `other_mass`, only when a `.mass` file is beside the model and no run case has its mass and moments of inertia to 0.1 percent (T3855): the first case's `line`, `case`, `message`, `parameters` and `mass_file`, the values that differ by name (`{"mass": 1.2}`) in the run case and in the mass file. An `error` (`line` and `message`), and 0 cases, when AVL reads no run case from it; when AVL stops on it with a Fortran error the exit code is 1 |
| `summary` | object | AVL's own summary after `LOAD` (the text output's ` Mach =` ... lines; T271), below |
| `empty_surfaces` | array | Only when a surface has no vortex elements (`Nchordwise` below 1, T3085): the names of all that have none, which carry no load (the text output's `note: surface ... has no vortex elements` lines) |
| `idle_controls` | array | Only when a control is on surfaces without vortex elements alone while others have some (T3215): the names of all such controls, which move nothing (the text output's `note: control ... moves nothing` lines) |
| `bare_sections` | array | Only when a surface has sections without `NACA`, `AIRFOIL` or `AFILE` beside ones whose airfoil has a camber of at least 0.1 % of the chord (T3631): per surface `surface`, its name, and `lines`, the line of each such section's numbers. AVL takes a flat plate there without a word (the text output's `note: surface ... has no airfoil` lines) |
| `turned_fins` | array | Only when a surface in the plane of symmetry is cambered or set at an angle (T4046), in a model with surfaces off that plane: per surface `surface`, its name, and `sections`, each such section's `line` (of its numbers), `camber` (the airfoil's largest, a fraction of the chord, below 0 to the other side, 0 under 0.1 %) and `angle` in degrees (its own and the surface's `ANGLE`). Such a surface gives the airplane a side force and a yawing moment without sideslip (the text output's `note: surface ... lies in the plane of symmetry` lines) |
| `lone_halves` | array | Only when a surface is on one side of the airplane only, without `YDUPLICATE`, without a surface across from it and without AVL's own plane of symmetry `iYsym` (T4047): per surface `surface`, its name, `side` (`"right"` or `"left"`) and `y`, the least and the largest of its sections. A `YDUPLICATE` may be missing (the text output's `note: surface ... is on the right side only` lines) |
| `reference_doubts` | array | Only when `Sref` is half the area of the largest surface, `Bref` is half the whole span, each within 2 %, or both belong to a wing over 2.5 times larger or smaller than the model's, as in other units (T4049), or the reference point lies outside the model by more than a quarter of its longest side (T4051; images and bodies count, a coordinate of 0 never does, one doubt per coordinate): per doubt `values`, the names it is about, and `message`, the text output's `note: Sref ...`, `note: Bref ...` or `note: Xref ...` line |
| `misread_controls` | array | Only when a control's name stands inside an earlier one's or inside one of AVL's own (T3573), or has a `:`, `=` or `->` in it (T3574), so that a run file can't name it: for each such control `control`, its name, `variable`, the one that AVL takes its line for, `constraint`, what AVL takes `-> NAME` for, each null where it is the control itself, and `splits_at`, which of the three characters splits its line, or null (the text output's `note: control ... can't be ... in a run file` lines) |
| `slopes_off` | array | Only when `iYsym` and `iZsym` are both on and the file has controls or design variables (T3129): the listed slopes that are off then, as in AVL (`CDffd`, `ed` for controls, `CDffg`, `eg` for design variables; [ground-effect.md](ground-effect.md)) (the text output's `note: iYsym and iZsym are both on` line) |
| `no_wake_lag` | object | Only when every surface shares one `COMPONENT` though one lies behind another (T2761), so that `volar modes --rate-terms` finds no wake lag: `component`, `surfaces` (how many share it, images included) and `lag_pairs`, the `[upstream, downstream]` names `--lag-pairs` can lag instead (the text output's `note: all 11 surfaces share COMPONENT 1` line) |
| `wake_cores` | array | Only when a surface's wake passes a surface of another component inside its vortex cores (T2675): per pair `upstream`, `downstream`, `height` (the surface's least height over the wake), `radius` (the largest core there), `strip_width` (the strips of `upstream` that would clear it, or null) and `core`, a `CORE` line's three numbers that do (the text output's `note: the wake of ...` line) |
| `split_wings` | array | Only when surfaces that meet at their ends, such as a wing's panels, a wing and its winglet or the parts of a T-tail, stand in different components (T3964), so that AVL's vortex cores weaken what they do to each other: per group `surfaces`, `components` (each one's `COMPONENT`, or its place in the file without one) and `component`, the number that joins them when each has it (the text output's `note: ... meet at their ends` line) |
| `uneven_joints` | array | Only when two surfaces that meet at their ends have strips there that differ by more than three times in width (T3968), as far as AVL's own cosine spacing goes: per pair `surfaces`, the one with the narrow strips first, `widths`, in the file's lengths, and `strips`, the `Nspan` that evens them, where the other's `SURFACE` line sets its strips and AVL has room for as many (the text output's `note: the strips of ...` line) |

`summary` holds the numbers AVL prints, under AVL's names:

| Key | Type | Meaning |
|-----|------|---------|
| `mach` | number or `null` | `MACH` from the file header (`null` when it is not a finite number) |
| `bodies`, `surfaces` | number | `NBODY`, `NSURF`: images included (equal to the top-level counts) |
| `strips`, `vortices` | number | `NSTRIP`, `NVOR`: every surface's strips and vortices, images included. Exact even past 9999, where AVL prints `****` |
| `controls`, `designs` | number | `NCONTROL`, `NDESIGN`: control and design variables |
| `iysym` | -1, 0 or 1 | Y symmetry: 1 wall plane, -1 free surface, 0 none (the sign of the file's `iYsym`) |
| `izsym` | -1, 0 or 1 | Z symmetry: 1 ground plane, -1 free surface, 0 none |
| `ysym` | number | Always 0 in AVL 3.52 |
| `zsym` | number or `null` | `Zsym` from the file header |

Numbers are written so that reading them back gives the same 64-bit value.

AVL refuses the file, or VOLAR can't read it (exit code 1):

```json
{"error":{"column":1,"line":12,"message":"..."},"file":"bad.avl","status":"error"}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The file name as given |
| `status` | `"error"` | The file does not load |
| `error.line`, `error.column` | number or `null` | Where AVL stops (1-based); `null` when the file can't be read at all |
| `error.message` | string | Why (the text output's `file:line:column: error: message`, or `can't read file: reason`) |

`--names` (T609: AVL's "Building surface: ..." lines before the text
report) has no JSON form: with `--json` it changes nothing. Nor has
`--avl-text` (T2789: the whole text AVL prints while it loads the file),
which `--json` refuses.

## `volar check --json --designs <file.avl>` (T1269)

A file that loads gets one more key, `designs_used`: each `DESIGN` line of
the file in order (the text form prints one line each).

```json
"designs_used":[{"name":"Des1","section":1,"surface":1,"surface_name":"WING","weight":1.0}]
```

| Key | Type | Meaning |
|-----|------|---------|
| `name` | string | The design variable the line names |
| `surface` | number | The surface's number in the file, from 1 (YDUPLICATE images not counted) |
| `surface_name` | string | Its name |
| `section` | number | The section's number in its surface, from 1 |
| `weight` | number | The incidence change per unit design variable (1 when the line gives none) |

## `volar check --json --airfoils <file.avl>` (T2582)

A file that loads gets one more key, `airfoils`: the airfoil of each section
in file order (the text form prints one line each).

```json
"airfoils":[{"camber":{"value":0.02,"x":0.4},"keyword":"NACA","name":"2412","section":1,"surface":2,"surface_name":"Tail","thickness":{"value":0.12,"x":0.3},"x_range":[0.0,1.0]}]
```

| Key | Type | Meaning |
|-----|------|---------|
| `surface`, `surface_name`, `section` | number, string, number | As in `designs_used` |
| `keyword` | string or null | `NACA`, `AIRFOIL` or `AFILE`; `null` for a flat section, also where an `AFILE` can't be read (`warnings` says so) |
| `name` | string or null | The `NACA` number (at least 4 digits) or the `AFILE` name |
| `x_range` | array | The part of the airfoil that is used, `[0,1]` for all of it |
| `thickness`, `camber` | object or null | The largest one: `value` as a fraction of the chord (camber below 0 when it is downward, and measured from the line between the camber line's ends) at chord fraction `x`; `null` for a section without any |

## `volar check --json --controls <file.avl>` (T279)

A file that loads gets one more key, `controls`: AVL's control variables
as `OPER` lists them (`D1 ... Dn`, the text form's table), in order.

```json
"controls":[{"bytes":[101,108,101,118,97,116,111,114],"constraint":"elevator","key":"D1  elevator","name":"elevator","number":1}]
```

| Key | Type | Meaning |
|-----|------|---------|
| `number` | number | `n` of `Dn`, from 1 |
| `key` | string | The variable key AVL shows (`VARKEY`: `Dn`, blanks, the first 8 bytes of the name) |
| `constraint` | string | The constraint name AVL shows (`CONNAM`: the first 12 bytes of the name) |
| `name` | string | The name as AVL stored it (`DNAME`, at most 16 bytes) |
| `bytes` | array | Those 16 bytes or fewer, as numbers: the file's own bytes (Latin-1 bytes for a file read as Latin-1) |

Texts drop trailing blanks. A file read as Latin-1 is decoded as Latin-1.
Where AVL cuts a name inside a UTF-8 character (at byte 8, 12 or 16), the
text drops that character, as VOLAR's names do, and `bytes` keeps AVL's
part of it.

## The mass file beside it (T298)

When `<name>.mass` is beside `<name>.avl` (as AVL's `LOAD` reads it), a
file that loads also gets a `mass` object: what `volar mass --json
<name>.mass --avl <name>.avl` prints (see `volar mass --json` below). The
text output lists the mass file's warnings and one summary line after the
`.avl` report and before the `.run` file's lines:

```text
plane.mass: mass 0.1773 slug, C.G. 0.02463 0 0.2239 ft, 1 item, 0 warnings
```

A file that names its units and has no `g` or no `rho` line gets a note after
that line (T3858), because AVL then takes 1 of those units, and `MSET` writes it
into the run cases: an airplane in m and kg would fly at 1 m/s^2.

A row of it with a mass whose moments of inertia no solid body has also gets a
note, with its line, and so does such a case of the `.run` file (T3935): none of
`Ixx`, `Iyy` and `Izz` is negative, and none is over the sum of the other two (up
to 5 percent over, for rounded values, goes without a note). AVL takes them all
and finds the modes of an airplane that can't be.

A center of gravity farther outside the airplane than the airplane is long gets
one as well, of the `.run` file's cases and of the mass file (in `Lunit`, as `MSET`
writes it into them): mostly it is in other units than the `.avl` file (T3938). In
the JSON the mass file's is `far_center`, a text that `volar mass --json` does not
have, as only the check reads the surfaces.

## `volar check --json --polars <side file> <file.avl>` (T1161)

With `--polars FILE`, a file that loads also gets a `polars` object: the
side file as given (`file`) and, as the text's line says it,
`sections_with_polar`, `sections` and `tables`, and (T1132) `summary`:
per surface (file order) and section, `surface`, `section` (from 1),
`table` (from 0, `null` for none) and that table's `reynolds`, `mach` and
`cl` ranges as `[smallest, largest]` (zeros without a polar), the lines
the text prints after its count, and (T1176) `uncovered_strips`: the
strips (from 1) no section polar covers, as the text's note names them,
and (T2669) `profile_drag_strips`: how many strips take their profile drag
from the section polars (`polar`), from their own `CDCL` lines (`cdcl`) and
from neither (`none`), and (T1437) `swept`: whether the side file has the `swept` line (simple
sweep theory, which every command reading the file uses, T1456; `--solve`
is text only and names it in its summary line, T1458), and (T2727), only
when the side file has `flap` lines, `flaps`: each flap table's `control`
and its `deflections` in degrees (read by `volar stall` and
`volar solve --decamber`), and (T1181)
`symmetry_plane_warnings`: one object per polar on a surface in the plane
of symmetry whose cm is not zero at cl 0 (`surface`, `table` from 1,
`cm`, and the text's warning as `message`), and (T3899), only when there is
one, `slope_warnings`: one object per polar file whose lift slope around zero
lift can't be a section's (`line` and `file` in the side file, `reynolds`,
`mach`, its `slope` and the `thin_airfoil_slope`, both per degree, and the
text's warning as `message`), and likewise (T3931) `drag_warnings`, for the
polar files whose least drag can't be one (with its `least_cd` and the
`flat_plate_cd` of laminar flow); or, when the side file stops, `error`
with its `line` and `message` (`line` is `null` when the file can't be
read) and (T3068) `errors`, every refused line in the same form, `error`'s
first (not for a file that can't be read), and exit code 1. Without `--polars`, a side file `<name>.polars`
beside the `.avl` file is reported the same way:

```text
{"file":"section.polars","profile_drag_strips":{"cdcl":0,"none":0,"polar":10},"sections":2,"sections_with_polar":2,"summary":[{"cl":[-0.3,0.9],"mach":[0.0,0.0],"reynolds":[500000.0,2000000.0],"section":1,"surface":"WING","table":0},...],"swept":false,"symmetry_plane_warnings":[],"tables":2,"uncovered_strips":[]}
```

## `volar check --json --limits <file.avl>` (T257)

A file that loads gets a `limits` list: its counts against AVL 3.52's array
limits, in this order: surfaces (`NFMAX`), strips (`NSMAX`), vortices
(`NVMAX`), bodies (`NBMAX`), body nodes (`NLMAX`), control variables
(`NDMAX`), design variables (`NGMAX`).

```json
"limits":[{"avl":"NFMAX","limit":100,"used":11,"what":"surfaces"}, ...]
```

| Key | Type | Meaning |
|-----|------|---------|
| `what` | string | What is counted, as the text output names it |
| `avl` | string | The limit's name in AVL's `ADIMEN.INC` |
| `used` | number | The file's count, as AVL counts it (images, and each image body's stray node, included) |
| `limit` | number | The limit. `used` can be larger where AVL 3.52 does not check it; AVL then writes past its arrays, and `warnings` says so |

## `volar check --json <file.toml>` (T2225)

A sweep file (`.toml`) gets the checks `volar sweep` makes before solving
(T2223; docs/sweep.md, "Checks before the first solve") and, with
`--json`, one JSON object instead of the text (schema
`docs/schema/check-sweep.schema.json`); `--json` is the only option it
takes. For the `tests/data/sweepfile` sweep:

```json
{"dropped_trims":[],"error":null,"errors":[],"file":"sweep.toml","mach_warnings":[],"points":6,"status":"ok","uses":{"case":1,"load_factor":null,"mass":null,"mode_system":{"approximate":false,"lag":null,"lag_pairs":[],"rate_terms":false},"model":"sub.avl","polars":null,"run":"sub.run"}}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The sweep file, as given |
| `status` | string | `ok` (exit code 0) or `error` (exit code 1) |
| `points` | number or null | The point count; null when refused |
| `error` | object or null | The first refusal: `line` (from the message's `line N: `, or null) and `message` (the rest); null when it passes |
| `errors` | array | `error`, and then from the top every other refused `[[parameter]]` and `[[derived]]` table (T3078), sensitivity and lag pair (T3251) and unknown output column (T3256), in the same form; empty when it passes |
| `mach_warnings` | array | `{point, message}` for each point whose `Mach` value is outside 0 <= Mach < 1 (its row would fail); a warning, not a refusal |
| `dropped_trims` | array | `{path, message}` for each swept path whose trim in the base run case the sweep drops (T2364), as `volar sweep --dry-run --json` lists them; a note, not a refusal |
| `uses` | object | Only when a sweep passes (T3084): what the text's indented lines name: the `model`, `mass` and `run` files (null for a companion that does not exist), the base run `case`, the `load_factor` (T3959, or null), the section `polars` (null, or `file` as the sweep names it, `path` as `model` is given (T3094), `karman_tsien`, `wave_drag` and `extend_polars` (T3674)) and `mode_system` (`approximate`, `rate_terms`, `lag` and `lag_pairs`, as `volar modes` takes them) |
| `levels` | object | Only when a sweep that passes has `hq_category` and `hq_class` (T2437): `{category, class}`, as `volar sweep --dry-run --json` gives them |
| `no_wake_lag` | object | Only when a sweep that passes has `rate_terms = true` without `lag_pairs` and its model's surfaces all share one `COMPONENT` though one lies behind another (T2766), so the rate terms find no wake lag: `component`, how many `surfaces` share it, the `lag_pairs` (`[upstream, downstream]` names) to give instead, and the text's note as `message` |
| `left_out` | object | Only when a sweep that passes has a base run case without a line for a value that the `.avl` file gives and the sweep does not set (T3324): the case's `line` in the run file and the text's note as `message` |
| `case_notes` | array of objects | Only when a sweep that passes has a base run case whose center of gravity lies far outside the airplane, by the coordinates that the sweep does not set, or whose moments of inertia no solid body has while the sweep has mode columns (T3940): a `line` and `message` each, as `left_out` has them |
| `split_wings` | array of objects | Only when, in a sweep that passes, surfaces of the model that meet at their ends stand in different components (T3969): a group each, as `volar check --json` of the model has them |
| `reference_doubts` | array of objects | Only when, in a sweep that passes, the model's `Sref` or `Bref` is that of half the wing, or both belong to other units (T4058): `values` and `message`, as `volar check --json` of the model has them, but without those of the reference point, which a run case sets |
| `idle_fast` | string | Only when a sweep that passes has `fast = true` and nothing to use it for (T3406): the text's note |
| `extended_polars` | object | Only when a sweep that passes has `extend_polars = true` (T3679): `above` and `below`, the angles in degrees past which a section polar is made up (null when none is), and `left`, how many polars end before their section stalls and stay as they are, as `volar stall --json` gives them |
| `no_flap_table` | object | Only when a sweep that passes has a column `stall_margin`, `stalled_strips` or `made_up_strips` and turns strips with a polar by a degree or more with controls that the side file has no flap table for (T3770): `controls`, their names, and `note`, what the text output says of them, as `volar stall --json` has it |
| `polar_warnings` | array of strings | Only when a sweep that passes has section polars that roll and yaw a symmetric airplane, or whose lift or drag can't be a section's (T3934): the text's warnings |

## `volar mass --json <file.mass>` (T296)

Schema: [`schema/mass.schema.json`](schema/mass.schema.json).
The mass summary (`volar mass`, AVL's `MASSHO`) as one object. For `plane.mass`
beside `plane.avl`:

```json
{"avl":"plane.avl","cg":[0.024630000000000003,0.0,0.2239],"derived_units":{"acceleration":{"name":"ft/s^2","name_bytes":[102,116,47,115,94,50],"value":1.0},"area":{"name":"ft^2","name_bytes":[102,116,94,50],"value":1.0},"density":{"name":"slug/ft^3","name_bytes":[115,108,117,103,47,102,116,94,51],"value":1.0},"force":{"name":"lb","name_bytes":[108,98],"value":1.0},"inertia":{"name":"slug-ft^2","name_bytes":[115,108,117,103,45,102,116,94,50],"value":1.0},"velocity":{"name":"ft/s","name_bytes":[102,116,47,115],"value":1.0}},"file":"plane.mass","inertia":{"ixx":1.35,"ixy":0.0,"ixz":0.0,"iyy":0.7509,"iyz":0.0,"izz":2.095},"latin1":false,"mass":0.1773,"reference_point":[0.0,0.0,0.0],"status":"loaded","units":{"density":{"name":"","name_bytes":[],"value":0.002378},"gravity":{"name":"","name_bytes":[],"value":32.18},"length":{"name":"ft","name_bytes":[102,116],"value":1.0},"mass":{"name":"slug","name_bytes":[115,108,117,103],"value":1.0},"time":{"name":"s","name_bytes":[115],"value":1.0}},"warnings":[]}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The mass file's name as given |
| `status` | `"loaded"` | The file was read (AVL skips the lines it can't read; see `warnings`) |
| `avl` | string or `null` | The `.avl` file that gave the reference point: `--avl`, or `<name>.avl` beside the mass file; `null` when there is none (the reference point is then 0 0 0; the text output's note) |
| `latin1` | bool | The file is not UTF-8 and was read as Latin-1 |
| `warnings` | array | One `{"line": n, "message": text}` per line AVL skips or text it drops, in file order (the text output's `file:n: warning: text` lines) |
| `odd_inertias` | array | Only when there is one (T3935): one `{"line": n, "message": text}` per row with a mass whose `Ixx`, `Iyy` and `Izz` no solid body has, one of them negative or over the sum of the other two; `volar check` prints it as a note |
| `not_set` | array | Only for a file that names its units and has no `g` or no `rho` line (T3858): each one's `name` and the `message` that `volar check` prints; AVL then takes 1 of the file's units |
| `mass` | number | Total mass (`RMASS0`), in the named mass unit (`Munit` times the table's sum) |
| `cg` | array | CG x, y, z (`XYZMASS0`), in the named length unit |
| `inertia` | object | `ixx`, `iyy`, `izz`, `ixy`, `ixz`, `iyz` about the CG, in the named inertia unit. The products are the sums of `m x y` (and so on) as in the file: AVL's tensor `RINER0`, which the text output prints, has them negated |
| `reference_point` | array | `Xref Yref Zref` of the `.avl` file, in `Lunit` |
| `units` | object | The file's five quantities: `length` (`Lunit`), `mass` (`Munit`), `time` (`Tunit`), `gravity` (`g`) and `density` (`rho`) |
| `derived_units` | object | `acceleration`, `area`, `density`, `force`, `inertia`, `velocity`, as AVL's `UNITSET` derives them |

With `--apparent` (T3117) the object also has `apparent`, the apparent mass and
inertia of the air around the configuration (`APPGET`, about the `.avl` file's
origin): `mass` (`mxx`, `myy`, `mzz`, `mxy`, `mxz`, `myz`), `inertia` (the keys
and signs of the airplane's own) and `surfaces`, for each surface of the `.avl`
file its `name`, `mass` and `inertia`, which add up to the whole; a `YDUPLICATE`
image counts with its surface.

Each quantity in `units` and `derived_units` is `{"name": text, "name_bytes": [...], "value": number}`:
the unit name, the name's bytes in the file (Latin-1 bytes for a file read
as Latin-1), and the value. Names are whole: the text output cuts the
inertia unit at AVL's 32 bytes. A quantity the file does not set keeps
AVL's default (value 1, names such as `Lunit` and `Munit/Lunit^3`); a `g` or
`rho` line with no unit after the number has the name `""`.

When the masses add up to zero, AVL's CG and inertia are 0/0: `cg` and
every `inertia` entry are `null`, and `mass` is 0.

The mass file or the `.avl` file can't be read, or AVL refuses the `.avl`
file (exit code 1):

```json
{"error":{"message":"can't read missing.mass: No such file or directory (os error 2)"},"file":"missing.mass","status":"error"}
```

`error.message` is the text output's message without its `volar mass: `
prefix.

## `volar runcases --json <file.run>` (T627)

Schema: [`schema/runcases.schema.json`](schema/runcases.schema.json).
The run cases (`volar runcases`) as one object. Numbers follow the geometry
JSON's rules: the shortest form that reads back to the same bits, and the
strings `"NaN"`, `"Infinity"` and `"-Infinity"` where JSON has no number.
For `b737.run`, shortened (`...`) to its first variable and parameter:

```text
{"avl":"b737.avl","cases":[{"number":1,"parameters":[{"given":true,"name":"alpha","unit":"deg","value":1.91843},...],"title":"-unnamed-","trim":["alpha","elevator"],"variables":[{"constraint":"CL","value":0.544438,"variable":"alpha"},...]}],"file":"b737.run","latin1":false,"status":"read","warnings":[]}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The `.run` file's name as given |
| `avl` | string | The `.avl` file whose controls the cases name: `--avl`, or `<name>.avl` |
| `status` | `"read"` | AVL reads the file to its end |
| `latin1` | bool | The `.run` file is not UTF-8 and was read as Latin-1 |
| `warnings` | array | One `{"line": n, "message": text}` per line AVL skips or reads only in part and, at its header, per run case that no command can trim, and why (T3571) (the text output's `file:n: warning: text` lines) |
| `cases` | array | Run cases 1 to `NRUN`, in order, below |

Each case is `{"number", "title", "variables", "parameters", "trim"}`:

- `title`: the case's title, or `null` when no header set it (the text
  output, like AVL, writes 40 zero bytes there);
- `variables`: one `{"variable", "constraint", "value"}` per variable
  (alpha, beta, pb/2V, qc/2V, rb/2V, then each control), with the name of
  the constraint that drives it and the constraint's value; both `null`
  when no line set the variable's constraint;
- `parameters`: AVL's 30 parameters in its order, each `{"name", "unit",
  "value", "given"}` (the unit as the text output prints it, `""` for none;
  T3839: `given` is false for one that no line of the file gives, whose value
  is then 0, as AVL has it; with `--mset`, T3955, the twelve that the `.mass`
  file gives have its values, and count as given).
- `trim` (T909): the variables a constraint other than their own value
  drives, in the order of `variables`; the case then needs trim (EXEC),
  as `volar solve` does it. Empty for a case `volar solve` solves directly.
  `volar runcases --needs-trim` notes the same cases on stderr with the
  text output.

Names are as AVL keeps them: 12 bytes for variables and constraints (a
control's name cut there), 10 for parameters, without trailing blanks.

A file that can't be read, an `.avl` file AVL refuses, or a `.run` file AVL
stops on or rejects (exit code 1):

```json
{"error":{"line":null,"message":"can't read missing.avl: No such file or directory (os error 2)"},"file":"missing.run","status":"error"}
```

`error.line` is the `.run` file's line for a value that is not a number
(AVL then uses its default run cases) or a blank value (AVL stops), else
`null`. `error.message` is the text output's message without its prefix.

## `volar solve --json <file.avl>` (T351)

The run cases `volar solve` solves (`--case N`, default 1, or `--case all`),
with the same overrides (`--alpha`, `--beta`, `--mach`, `--control`), as
one object. It replaces the text listings, so `--surfaces`, `--strips`
and `--bodies` can't go with it; `--elements` adds each strip's `dcp`
(T1690). Numbers follow the geometry
JSON's rules: the shortest form that reads back to the same bits, and the
strings `"NaN"`, `"Infinity"` and `"-Infinity"` where JSON has no number.
The schema is `docs/schema/solve.schema.json`. For `test.avl`, shortened
(`...`):

```text
{"cases":[{"axes":"standard","case":1,"configuration":"Plane Vanilla","controls":[{"deflection":0.0,"name":"flap"},...],"counts":{"strips":41,"surfaces":5,"vortices":294},"designs":[],"reference":{"Bref":10.0,"Cref":1.0,"Sref":8.0,"xyz":[0.5,0.0,0.0]},"state":{"Mach":0.0,"alpha":0.0,...},"surfaces":[{"CD":0.009737505646811436,...,"name":"Wing","strips":[{"Xle":0.0008555138625701231,...,"number":1,"xcp":0.3412965126329519},...]},...],"title":"-unnamed-","totals":{"CD":...,...},"trim":[{"alpha":0.0,"beta":0.0,"deflections":[0.0,0.0,0.0,0.0],"largest_residual":0.0,...}],"warnings":[]}],"file":"test.avl","run":"test.run","skipped":[]}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The `.avl` file's name as given |
| `run` | string or `null` | The `.run` file read, or `null` without one (AVL's one default case) |
| `cases` | array | The cases solved, in order, below |
| `skipped` | array | One `{"case", "message"}` per case whose trim fails (the text's message, AVL's "Cannot trim" or "Trim convergence failed"); exit code 1 when not empty |
| `polars` | string | Only with `--polars FILE` (T1101): the side file as given; the totals and strips then hold the section polars' drag and moments |
| `swept` | boolean | Only with `--polars FILE` (T1459): whether the side file has the `swept` line, so the strips were solved with simple sweep theory (T1456) |
| `kappa` | number | Only with `--critical-mach` (T1338; `volar trim`: T2939): Korn's technology factor of the strips' `mcr`, `--wave-drag`'s, else `--kappa`'s, else 0.87 |
| `karman_tsien` | boolean | Only with `--karman-tsien` (T1350): `true`; the polar tables were read with the Karman-Tsien rule at the case's Mach number. The JSON of trim, run, derivs, hinge, shear, loads, grid and modes holds it the same way |
| `wave_drag` | number | Only with `--wave-drag KAPPA` (T1355): Korn's technology factor of the Lock wave drag added to the strips' profile drag; the other polar commands' JSON (and `volar polars --json`) holds it the same way |
| `force_options` | object | Only with `--trailing-legs`, `--no-profile-drag` or `--body-velocity` (T2782): `trailing_legs`, `profile_drag` and `body_velocity`, each `true` or `false`: OPER's options `T`, `V` and `N`. The JSON of trim, run, derivs, hinge, shear, loads, survey, pressures, grid, response, bode and locus holds it the same way, that of modes in each case |
| `split_wings` | array | Only when surfaces that meet at their ends stand in different components (T3967), which costs a wing in panels some of its lift: as `volar check --json` has it. The JSON of trim, run, derivs, shear and modes holds it the same way |
| `reference_doubts` | array | Only when the model's `Sref` or `Bref` is that of half the wing, or both belong to other units (T4059), which scales every coefficient: `values` and `message`, as `volar check --json` has them, without those of the reference point. The JSON of trim, run, derivs, shear and modes holds it the same way |

Each case holds:

- `case` (from 1), `title` (the run case's title without leading and
  trailing blanks), `configuration` (the `.avl` title), `axes`
  (`"standard"`: AVL's X forward, Z down);
- `reference`: `Sref`, `Cref`, `Bref` and `xyz` (the case's Xref, Yref,
  Zref); `counts`: `surfaces`, `strips`, `vortices`;
- `state`: `alpha` and `beta` (degrees), `Mach`, `pb/2V`, `qc/2V`, `rb/2V`,
  `p'b/2V`, `r'b/2V`, as the FT listing prints them;
- `controls` and `designs`: `{"name", "deflection"}` in the `.avl` file's
  order (degrees; designs are 0);
- `totals`: `CX`, `CY`, `CZ`, `Cl`, `Cm`, `Cn`, `Cl'`, `Cn'`, `CL`, `CD`,
  `CDvis`, `CDind`, `CLff`, `CDff`, `CYff` and `e` (the FT listing's
  `CXtot` ... `e`);
- `surfaces`: per surface its `name`, `chordwise` vortex count, `image_of`
  (T3113; for a `YDUPLICATE` image the place in this list, from 0, of the
  surface it mirrors, else null), `area`
  (Ssurf), `mean_chord` (Cave), `CL`, `CD`, `Cm`, `CY`, `Cn`, `Cl`, `CDv`
  (the FS listing's `CLsurf` ... `CDvsurf`), `CY_stability` (the side
  force the MRF file prints), `CL_surface` and `CD_surface` (referred to
  Ssurf and Cave), and `strips`;
- `trim` (T770): EXEC's Newton steps, each `{"alpha", "beta", "wrot",
  "deflections", "step", "residuals", "largest_residual"}`: the state the
  step started from (alpha and beta in radians, `wrot` the body rates per
  unit length, the deflections in degrees), the step as AVL's iteration
  listing prints it (alpha and beta in degrees, the rates as `pb/2V`,
  `qc/2V`, `rb/2V`, then each deflection), and the constraint residuals
  there with their largest magnitude. A direct case lists the one step
  EXEC takes on it (its numbers come from the direct solve);
- `warnings` (T940): VOLAR's own solver warnings for the case, as the text
  `volar solve` also prints on stderr (T1015), such as a nearly singular
  influence matrix; AVL gives none, so it is usually empty;
- `bodies` (T2854), only with `--elements` and a model with bodies: per
  body its `name` and `dcp`, the loading `[x, y, z]` (geometry axes) of each
  segment of its source line, front to back (AVL's `DCPB`, which its
  geometry plot draws: the segment's force over the dynamic pressure, its
  length and the sum of its two radii);
- `clamped` (T1171), only with `--polars`: one object per strip whose
  section polar lookups went past a table's edge at the solved state
  (`strip`, from 1, and booleans `cl`, `reynolds`, `mach` for what was
  outside), the strips the stderr warning names; empty when none did;
- `re_range` (T1484), only with `--polars`: the smallest and largest
  Reynolds number of the strips that have a section polar at the case's
  state, as `[lo, hi]` (null when none has one), as `volar polars --json`
  gives it and the stderr note after a Reynolds number clamp names it;
- `re_range_at` (T2659), only with `--polars`: whose tables the ends of
  `re_range` read, as `volar polars --json` names them (T1574): `low` and
  `high`, each a `strip` (from 1), its `surface` and the `sections` beside
  it that have a table; null when `re_range` is;
- `critical_mach_strips` (T1347), only with `--karman-tsien` or
  `--critical-mach` (T1338): the strips
  (from 1) whose Korn critical Mach number the case's Mach number passes,
  the strips the stderr warning names; empty when none does;
- `near_critical_strips` (T1376), only with `--karman-tsien` or
  `--critical-mach`: the strips
  within 0.05 below their critical Mach number (drag rise is near), the
  strips the second stderr warning names; empty when none is;
- `cdw` (T1412), only with `--polars` and `--wave-drag`: Lock's wave
  drag's share of `CD` at the solved state, the strips' wave drag through
  the same lookups and projection as `CDvis`, so it equals the rise of
  `CDvis` over the same solve without `--wave-drag`;
- `decambered` (T2714), only with `--decamber`: the state with its strips
  decambered onto their section polars ([decambering.md](decambering.md)):
  `CL`, the airplane's lift coefficient from the strips, and `CDvis`, its
  profile drag coefficient (T2997), as `volar stall` gives them; `CDind`, the
  induced drag coefficient of that lift (T3730), as `volar stall
  --induced-drag` gives it; `Cm`, the pitching moment coefficient of the
  strips (T3746), as `volar stall` gives it; `stalled`,
  the strips
  (from 1) past their polar's largest lift; `warning`, which branch the
  solution follows past stall, as stderr says it (null before stall); and
  `strips`, one object per strip: `strip` (from 1), `cl`, `cd` (its polar's
  at `alpha_eff`, or its `CDCL` line's, null with neither), and in degrees
  `decambering` (its camber change), `alpha_eff`, `alpha_stall` and
  `margin`, the block's columns, null for a strip without a polar; with
  `--extend-polars` (T3655) also `made_up`, the strips whose section sees an
  angle past its own polar's end, and the object beside `cases` has
  `extended_polars`, as `volar stall` gives it: `above` and `below`, the
  angles past which a polar is made up (null when none is), and `left`, how
  many polars stay as they are;
- `whole_angles` (T3234), only with `--whole-angles`: an object with the keys
  of `totals`, the same state solved with the controls (and design variables)
  turned by their whole angles instead of AVL's straight-line change
  ([trim.md](trim.md#how-exact-are-the-control-derivatives)); with `--polars`
  both solves take the polars (T3618);
- `whole_angles_decambered` (T3627), only with `volar solve --whole-angles
  --decamber`: `decambered`'s keys for the state with the controls turned
  that way;
- `whole_angle_trim` (T3246), only with `volar trim --whole-angles`: `state`,
  `controls` and `totals` of the case trimmed again that way, each as the case
  has it for AVL's trim, and with `--decamber` its `decambered` (T3641);
- `downwash` (T3258), only with `--elements=normalwash`:
  [what each tail's flow comes from](#what-a-tails-downwash-comes-from-t3237);
- `convergence` (T1601), only with `--convergence` (`volar solve`, and T3205
  `volar trim`, at the trimmed state): for `CL` and `CDind`
  each `mesh` (the file's own vortex counts, the case's `totals`), `twice`
  (the state solved again with twice the vortices along the chord and the
  span), `extrapolated` (Richardson's estimate for an endlessly fine mesh,
  `twice + (twice - mesh)`, as the lattice converges about like 1/N) and
  `error` (`mesh - extrapolated`); with `--polars` (T3616) the finer mesh's
  strips take the polars too;
- `trim_convergence` (T3212), only with `volar trim --trim-convergence`: the
  case trimmed to the same targets with twice the vortices. `moved` has an
  object for each variable that a target moves, its `name` (`alpha`, `beta`,
  `p'b/2V`, `qc/2V`, `r'b/2V` or a control's; degrees) and `mesh`, `twice`,
  `extrapolated` and `error` as in `convergence`; `CL` and `CDind` have the same
  four of the two trims;
- each strip: `number` (from 1, across surfaces), `Xle`, `Yle`, `Zle`,
  `chord`, `area`, `c_cl`, `ai`, `cl_norm`, `cl`, `cd`, `cdv`, `cm_c4`,
  `cm_LE` (the FS listing's columns) and `xcp` (`0.25 - cm_c4/cl`, or 999
  when `cl` is 0, as the MRF file writes it; the text prints 999 outside
  (-1, 2)); with `--elements` (T1690) also `dcp`, each of its vortices'
  Delta Cp, front to back (the FE listing's `dCp`), and (T1698) `x_c`,
  each vortex's place along the chord (the FE listing's `X`, the bound
  leg's midpoint, minus `Xle`, over `chord`); with
  `--elements=gamma,force` (T2655; either name alone too) also `gamma`,
  each vortex's circulation over the flight speed in the geometry's length
  unit, and `force`, its force `[x, y, z]` per unit dynamic pressure in
  geometry axes, as `volar loads` lists it for `q` 1; with
  `--elements=normalwash` (T3237) also `normalwash`,
  [what the flow through its control points comes from](#what-a-tails-downwash-comes-from-t3237);
  with `--elements=pressure` (T3647) also `pressure`, the pressure
  coefficients `lower` and `upper` on the two sides of the airfoil at each
  vortex's panel, front to back, as `volar pressures` lists them (`"NaN"`
  where it has no number), or `null` where it refuses the model;
  with `--critical-mach`
  (T1338) also `t_c`, its thickness ratio, `sweep`, the size of its
  quarter-chord sweep in degrees, and `mcr`, its critical Mach number
  from Korn's equation at its `cl` with the top-level `kappa` (a number for
  every strip: a model with a strip without chord is not solved); with
  `--polars` (T3001) also `drag_source`, where its profile drag comes from:
  `"polar"` (a section polar of either of its two sections), `"cdcl"` (its
  own `CDCL` line, where no section polar covers it) or `null` (neither).

Any other error (a file that can't be read or is refused, a run case that
doesn't exist) prints the text's message on stderr, no JSON, and exit
code 1.

### What a tail's downwash comes from (T3237)

`--elements=normalwash` gives each strip an object `normalwash`: the flow
through each of its control points, over the flight speed and along the
strip's own normal, by its source. `surfaces` has one list per surface, in
the order of the case's `surfaces`, `bodies` is from the bodies, `onset`
from the flight speed and the turn rates, and `controls` from the turned
controls and design variables. The normal of a wing points up, so a downwash
is negative; times 57.3 a value is an angle in degrees. The lattice lets no
flow through the surface, so the sources sum to zero at every control point
(a surface with `NOWAKE` aside).

On b737's sample case, at 1.92 degrees angle of attack, the middle strip of
the right half of the tail (averages along the chord, in degrees):

| From | Angle |
|---|---|
| the flight speed and the tail's incidence | 1.89 |
| the elevator | 0.29 |
| both halves of the wing | -2.63 |
| the fuselage's four surfaces | 0.81 |
| the two nacelles | -0.12 |
| the tail itself | -0.25 |

The wing takes away more than the angle of attack gives, and the fuselage
gives back a third of that.

The case also gets `downwash` (T3258): such averages over each surface that
lies behind another one, a list of objects with `surface`, `from` (`the flight
speed`, `the controls`, a surface's name with its mirror image, `the bodies` or
`itself`), and in degrees `average` (by strip area), `lowest` and `highest`
(the strips'); a source that reads 0.000 at every strip is left out, and the
list is `null` when no surface lies behind another one. Without `--json` the
same option prints it as a table (T3255,
[cli-recipes.md](cli-recipes.md#what-does-a-tails-downwash-come-from)).

`volar compare FIRST.json SECOND.json` (T2960) puts two such files side by
side: each number of both and its change, by run case and by surface name;
`volar compare --json` is described [below](#volar-compare---json-firstjson-secondjson-t2964).

## `volar trim --json <file.avl>` (T739)

The run cases `volar trim` trims (`--case N`, default 1, or `--case all`),
with the same overrides, as one object in the form of `volar solve
--json` above, against the same schema (`docs/schema/solve.schema.json`):
the converged `state`, `controls` and `totals`, the surfaces and strips,
and `trim`, EXEC's Newton steps (one step for a case that needs no
trim). A case whose trim fails is listed under `skipped` with AVL's
message (exit code 1). `--elements` adds each strip's `dcp` (T1692), and
`--elements=gamma,force` the two values more (T2655), and
`--elements=normalwash` the flow by its source (T3237), and
`--elements=pressure` the pressures on the two sides (T3647).
For `plane.avl` (trimmed in 3 steps), shortened (`...`):

```text
{"cases":[{"axes":"standard","case":1,"configuration":"Plane Vanilla","controls":[{"deflection":-2.6914097853543155e-17,"name":"aileron"},...],"counts":{"strips":56,"surfaces":5,"vortices":56},"designs":[],"reference":{"Bref":15.0,"Cref":1.0,"Sref":12.0,"xyz":[0.02463,0.0,0.2239]},"state":{"Mach":0.0,"alpha":-0.14549597427473168,...},"surfaces":[...],"title":"-unnamed-","totals":{"CD":0.01103301984417777,...},"trim":[{"alpha":0.0,"beta":0.0,...},...],"warnings":[]}],"file":"plane.avl","run":"plane.run","skipped":[]}
```

## `volar run --json <file.run>` (T1404)

Every run case of the run file, as `volar solve --case all --run FILE
--json` gives them, against the same schema
([`schema/solve.schema.json`](schema/solve.schema.json)); a case whose
trim fails is listed under `skipped` (exit code 1).

## `volar derivs --json <file.avl>` (T735)

The derivatives of the run cases `volar derivs` solves (`--case N`,
default 1, or `--case all`), with the same overrides, as one object, the
numbers at full precision with the geometry JSON's rules. The schema is
`docs/schema/derivs.schema.json`. For `test.avl`, shortened (`...`):

```text
{"cases":[{"case":1,"controls":[{"CD":0.0017414141978190436,"CDff":0.0020613091003492587,"CL":0.04868550012404644,...,"name":"flap"},...],"derivatives":{"CDa":0.1978418443212564,...},"designs":[],"listing":"ST","neutral_point":0.5991350812171977,"spiral":1.6542724032275364,"static_margin":0.09913508121719772}],"file":"test.avl","run":"test.run","skipped":[]}
```

`file`, `run`, `skipped` and `polars` (with `--polars`, T1111) are as for
`volar solve --json`, and so is each case's `clamped`, `re_range` and `re_range_at`
(with `--polars`, T1174, T1484) and its `critical_mach_strips` and `near_critical_strips` (with
`--karman-tsien` too, T1386), and its `cdw` (with `--wave-drag`, T1415).
Each case holds `case` (from 1), `listing` and the listing's numbers under AVL's
names:

- `"ST"` (the default; AVL's stability-axis derivatives) and `"SM"`
  (`--mixed`: stability-axis forces, body-axis moments): `derivatives`
  holds `CLa` ... `Cnr`, each of `CL`, `CY`, `CD`, `Cl`, `Cm`, `Cn` by
  `a` (alpha), `b` (beta), `p`, `q` and `r` (the rates as the listing
  prints them); `controls` and `designs` hold per variable, in the `.avl`
  file's order, its `name` and `CL`, `CY`, `CD`, `Cl`, `Cm`, `Cn`, `CDff`
  and `e` (the `CLd01` ... `ed01` lines); `neutral_point` (Xnp) and
  `spiral` (Clb Cnr / Clr Cnb) are `null` where AVL prints neither, and
  `static_margin` (T3310) is how far the case's center of gravity (Xref) is
  ahead of the neutral point, over `Cref`: negative where the airplane is
  unstable in pitch, `null` without a neutral point;
- with `--by-surface` (T3272), `"ST"` and `"SM"` cases also hold
  `by_surface`: a list with what each surface (with its mirror image) and then
  each body adds, its `name`, its `kind` (`surface` or `body`) and its share
  of `derivatives`, `controls` and `designs` (without `CDff` and `e`, which
  belong to the whole wake). The shares add up to the case's own numbers; a
  surface with `NOLOAD` has none. `neutral_point_without` (T3275) is the
  neutral point that is left without the part's `CLa` and `Cma`, `null` when
  no lift slope is left;
- with `--per-g` (T3943), `"ST"` and `"SM"` cases also hold `per_g`: what one g
  more in a pull-up asks for, by this state's derivatives and the run case's mass,
  speed (that of `--per-g=V`, T3946, if given), gravity and density (the mass file's
  where the case has none): `CL` and
  `pitch_rate` (qc/2V), the lift and the turning it takes; `controls`, per control
  its `name` and how far it (`deflection`) and `alpha` turn in degrees, `null` for a
  control that turns next to no pitching moment; `maneuver_point`, the x of the center of
  gravity where no deflection is needed, in the `.avl` file's lengths, and
  `maneuver_margin`, how far the case's own is ahead of it, over `Cref`; both are
  `null` without a lift slope;
- with `--wake-cores` (T3016), `"ST"` and `"SM"` cases also hold
  `wake_cores`: `pairs`, a list of the surfaces that the vortex cores of another
  one's wake reach (`upstream`, `downstream`, `height` and `radius`, as `volar
  check` has them), and `neutral_point` and `static_margin` of the case solved
  without cores, as with a `CORE` line of `0 0`; both are `null` where `pairs` is
  empty;
- with `--trefftz-slopes` (T3151; a file with both symmetry planes on), `"ST"`
  and `"SM"` cases also hold `trefftz_slopes`: `controls` and `designs`, each a
  list of `name`, `CDff` and `e`, the slopes of the two as they change; the
  case's own `controls` and `designs` keep AVL's
  ([Both symmetry planes at once](ground-effect.md#both-symmetry-planes-at-once));
- with `--alpha-dot` (T1115), `"ST"` cases also hold `alpha_dot`: the
  numbers of VOLAR's alpha-dot block, `CLad`, `CYad`, `CDad`, `Clad`,
  `Cmad`, `Cnad` (per alpha-dot Cref/2V) and `CLbd` ... `Cnbd` (per
  beta-dot Bref/2V), in ST's axes; with `--lag along` the top-level object
  holds `"lag": "along"`, and with `--lag-pairs` `"lag": "pairs"` and
  `lag_pairs`, each `[upstream, downstream]` pair as given (T1336);
- `"SB"` (`--body`; AVL's geometry-axis derivatives): `derivatives` holds
  `CXu` ... `Cnr`, each of `CX`, `CY`, `CZ`, `Cl`, `Cm`, `Cn` by `u`, `v`,
  `w`, `p`, `q` and `r`; `controls` and `designs` hold per variable its
  `name` and `CX`, `CY`, `CZ`, `Cl`, `Cm`, `Cn`.

Other errors print the text's message on stderr, no JSON, and exit code 1.

## `volar hinge --json <file.avl>` (T736)

The control hinge moments (AVL's HM table) of the run cases `volar hinge`
solves (`--case N`, default 1, or `--case all`), with the same overrides,
as one object, the numbers at full precision with the geometry JSON's
rules. The schema is `docs/schema/hinge.schema.json`. For `b737.avl`,
shortened (`...`):

```text
{"cases":[{"Cref":11.0,"Sref":1260.0,"case":1,"density":0.38,"hinges":[{"chinge":-0.005992503801956348,"deflection":0.0,"moment":-986291.2195044905,"name":"slat"},...],"velocity":250.0}],"file":"b737.avl","run":"b737.run","skipped":[]}
```

`file`, `run`, `skipped`, `polars` (with `--polars`, T1111) and
`force_options` (T3189) are as for `volar solve --json`, and so is each case's `clamped`, `re_range` and `re_range_at`
(with `--polars`, T1174, T1484) and its `critical_mach_strips` and `near_critical_strips` (with
`--karman-tsien` too, T1386), and its `cdw` (with `--wave-drag`, T1415).
Each case holds `case` (from 1), `Sref` and `Cref` (the `.avl` file's), `density`
and `velocity` (the run case's; 1 and 0 without a run file, as AVL starts
up), and `hinges`: per control, in the `.avl` file's order, its `name`,
`chinge` (the hinge-moment coefficient), `deflection` (degrees) and
`moment` (`chinge` times `density velocity^2 / 2` times `Sref` and
`Cref`), which is `null` where AVL prints no moment column (density and
velocity both 1). Other errors print the text's message on stderr, no
JSON, and exit code 1.

## `volar shear --json <file.avl>` (T737)

The shear force and bending moment along each surface (AVL's VM listing)
of the run cases `volar shear` solves (`--case N`, default 1, or `--case
all`), with the same overrides, as one object, the numbers at full
precision with the geometry JSON's rules. It can't go with `--mrf`. The
schema is `docs/schema/shear.schema.json`. For `test.avl`, shortened
(`...`):

```text
{"cases":[{"Bref":10.0,"CL":0.8111742074152352,"Mach":0.0,"Sref":8.0,"alpha":0.0,"beta":0.0,"case":1,"surfaces":[{"image_of":null,"name":"Wing","stations":[{"moment":0.09863675641283225,"shear":0.4421124743718276,"y":0.0},...],"y_max":1.0,"y_min":0.0},...],"title":"Plane Vanilla"}],"file":"test.avl","run":"test.run","skipped":[]}
```

`file`, `run`, `skipped`, `polars` (with `--polars`, T1111) and
`force_options` (T3189) are as for `volar solve --json`, and so is each case's `clamped`, `re_range` and `re_range_at`
(with `--polars`, T1174, T1484) and its `critical_mach_strips` and `near_critical_strips` (with
`--karman-tsien` too, T1386), and its `cdw` (with `--wave-drag`, T1415).
Each case holds `case` (from 1), the listing's header: `title` (the `.avl` title),
`Mach`, `alpha` and `beta` (degrees), `CL` (CLtot), `Sref` and `Bref`;
and `surfaces`, in the `.avl` file's order (images included), each with
its `name`, `image_of` (T3113; as in `volar solve --json`), `y_min` and
`y_max` (2Ymin/Bref, 2Ymax/Bref) and `stations`:
the root, one station per strip and the tip, each `{"y", "shear",
"moment"}` (2Y/Bref, Vz/(q*Sref), Mx/(q*Bref*Sref)), with `--torsion`
(T2668) its `torsion` too, T/(q*Bref*Sref) (see
[listings.md](listings.md#torsion-along-a-surface)). Where a surface goes on from
the tip of another, as the outer panel of a wing in two surfaces does (T3963),
the case has `joints`: for each the names `inner` and `outer`, its place `y`
(2Y/Bref), the `shear` and `moment` handed over there, and the `root_shear` and
`root_moment` of the inner surface with them (see
[listings.md](listings.md#a-wing-in-more-than-one-surface)). Other errors print
the text's message on stderr, no JSON, and exit code 1.

## `volar modes --json <file.avl>` (T912, T857, T742)

The eigenvalues of the run cases `volar modes` asks for (`--case`, default
all; the session still trims every case in order), as one object, the
numbers at full precision with the geometry JSON's rules. The schema is
`docs/schema/modes.schema.json`. The Python module's `volar.modes(path,
case)` returns the same case objects as dicts (T2201), with `polars=FILE`
those of `--polars FILE` and the object's `swept` (T2672). For `supra.avl` with
`--case 1`, shortened (`...`):

```text
{"cases":[{"case":1,"eigenvalues":[{"im":0.0,"re":-17.42136119924572},{"im":4.013370295857137,"re":-9.722536698060365},...],"modes":[{"damping_ratio":1.0,"im":0.0,"name":"roll","natural_frequency":17.42136119924572,"period":null,"re":-17.42136119924572,...,"vector":[{"im":0.0,"re":9.642678976182976e-10,"state":"u"},{"im":0.0,"re":-6.7969248928609355e-09,"state":"w"},...]},...],"motion":{"Bref":133.86,...},"parameters":{"CDo":0.017,"CL":0.6,...},"state":{"alpha":5.0,"beta":0.0,"mass":1.2502,"velocity":6.54829}}],"file":"supra.avl","run":"supra.run","skipped":[],"system":"full"}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The `.avl` file's name as given |
| `run` | string | The `.run` file read (`volar modes` needs one) |
| `system` | string | T946: `full` (SYSMAT's system, the MODE menu's `N`) or `approximate` (APPMAT's, `C`, with `--approximate`) |
| `levels` | object | Only with `--levels CAT,CLASS` (T1914): `category` (`"A"`, `"B"` or `"C"`) and `class` (`"I"`, `"IIL"`, `"IIC"`, `"III"` or `"IV"`; `II-L` given reads as `IIL`), the MIL-F-8785C category and class of each mode's `level` |
| `rate_terms` | `true` | Only with `--rate-terms` (T1107): each system holds VOLAR's alpha-dot and beta-dot terms |
| `apparent_about_cg` | `true` | Only with `--apparent-about-cg` (T2822): the air's apparent inertia is about each case's CG, not the `.avl` file's origin as in AVL |
| `fresh` | `true` | Only with `--fresh` (T3099): each case is trimmed from a session of its own, so that the bodies' part of its rate derivatives is about its own reference point, not the first case's as in AVL's session |
| `no_apparent_mass` | `true` | Only when no mass file was read, and not with `--approximate` (T3131): the systems leave out the apparent mass of the air, as AVL's do; `volar modes` says so on stderr too |
| `moved_by_cores` | object | Only where the vortex cores of a wake reach another surface and move the neutral point by 2 % of `Cref` or more (T3758), which `volar modes` says on stderr too: `case`, the first one with a system, `pairs` (`upstream`, `downstream`), `neutral_point` as listed, `without_cores`, that of the case solved without them (`volar derivs --wake-cores`), and `shift` over `Cref`, negative forward |
| `lag` | `"along"` or `"pairs"` | Only with `--rate-terms --lag along` (T1316): the rate terms' wake lags are measured along the freestream instead of x; or with `--rate-terms --lag-pairs` (T1332): they come from the named surface pairs |
| `lag_pairs` | array of `[upstream, downstream]` names | Only with `--rate-terms --lag-pairs` (T1332): the pairs as given |
| `polars` | string | Only with `--polars FILE` (T1274): the side file's path as given |
| `swept` | boolean | Only with `--polars FILE` (T1459): whether the side file has the `swept` line, so the strips were solved with simple sweep theory (T1456) |
| `cases` | array | The cases with eigenvalues, in order, below |
| `skipped` | array | One `{"case", "message"}` per case asked for that got none: its trim failed, it is ill-posed, or its mass or inertia is zero (the text output's first stderr line for it, without `volar modes: `); exit code 1 when not empty |

A case whose density or gravity is zero, as it is without its line in the
run file, also holds `zero`, an array with `"density"`, `"gravity"` or both
(T3568): see [run-files.md](run-files.md). One whose moments of inertia no solid
body has holds `odd_inertia`, the text output's note (T3937).

A case with two or more oscillations of one name, as a steady sideslip or a
banked turn can have, also holds `same_name` (T3784), an array with an object per such name: `name`, their
natural `frequencies` in the order of `modes`, `off_by`, how far the name's closed
form is from each over the mode's size (the Dutch roll's with the roll, the
phugoid's with the lag), `nearest`, which of them it is nearest to (from 1), and
`note`, the line of the table (docs/dynamics.md, "Names in a banked turn").

With `--closed-forms`, a case whose formulas are of little use also holds
`closed_form_limits` (T3792), an array of the lines that say why: a bank angle of
10 degrees or more, or a short period and a phugoid that are four real roots
less than a factor of ten apart (docs/dynamics.md, "When a formula will do").

Each case holds `case` (from 1), `eigenvalues` (each `{"re", "im"}`: 1/s
and rad/s, in the text output's order: by real part, then by imaginary
part from the largest), `modes` (T857: the same modes in the same order,
each `{"re", "im", "vector"}` with its eigenvalue as the eigenvector
solver gives it and its eigenvector scaled to unit 2-norm: twelve
`{"state", "re", "im"}` in AVL's state order, named as MODE's listing
names them: `u`, `w`, `q`, `the`, `v`, `p`, `r`, `phi`, `x`, `y`, `z`,
`psi`; a conjugate pair has conjugate vectors; AVL prints EISPACK's
unscaled vectors, so its listing differs by a complex factor per mode;
T742: also each mode's `name` (`short_period`, `phugoid`, `dutch_roll`,
`roll`, `spiral` or, T3048, `roll_spiral`, the last two joined into one slow
oscillation beside the Dutch roll), `natural_frequency` (rad/s), `damping_ratio`,
`period`, `time_to_half` and `time_to_double` (s; `null` where the mode
has none), as `volar modes --table` prints them (T3098: a mode at exactly
zero, such as a neutral spiral, has the frequency 0 and the `damping_ratio`
`"NaN"`, which is 0/0; the table and the panel say `-`); T3026: a short period and,
T3370, a Dutch roll of two real roots `a` and `b` has `pair_frequency` and `pair_damping_ratio` on
both, those of the two as one motion, `sqrt(a b)` and
`-(a + b) / (2 sqrt(a b))`, `"NaN"` when one of them grows (T3088: with a
root at zero the frequency is 0 and the damping ratio `"Infinity"`, or
`"NaN"` when both are zero); with `--rate-terms`
(T2753) also `without_rate_terms`, the `re`, `im`, `natural_frequency` and
`damping_ratio` of the same mode without those terms, `null` when the system
without them has no such mode; with `--conditions`
(T1191) also `condition`, the eigenvalue's condition number from
`volar_dyn::eigen::condition_numbers`; with `--levels CAT,CLASS` (T1613)
also `level`, the mode's MIL-F-8785C level (`"one"`, `"two"`,
`"three"` or `"worse"`), `level_words`, its meaning as the table prints
it (T2238: `"satisfactory"`, `"acceptable"`, `"controllable"` or
`"worse than Level 3"`), and `requirement`, the MIL-F-8785C requirement
it was judged by (T1993, `volar_dyn::hq::requirement`), and on the short
period `cap`, `n_alpha` and
`pair_level` (T2754: two real roots `a` and `b` are judged as one motion of
frequency `sqrt(a b)` and damping ratio `-(a + b) / (2 sqrt(a b))`, so both
modes have the same three; `cap` is `"NaN"` and the pair level `"worse"` when
one of them grows), and on the Dutch roll (T2732) `roll_sideslip`, its
`|phi/beta|`, `omega2_phi_beta` (T2741), `omega^2 |phi/beta|` in
(rad/s)^2, and `damping_frequency_rise`, how much that raises the least
damping times frequency of Levels 1, 2 and 3 (rad/s; zeros while it is at
most 20), and on the roll mode (T2749) `time_constant` in s (`null` when it
does not decay); with `--mass-sensitivities` (T1906) also
`mass_sensitivities`, the eigenvalue's change per unit of `mass`, `ixx`,
`iyy`, `izz`, `ixy`, `iyz` and `izx`, each `{"re", "im"}`)
and `state`: the trimmed `alpha` and `beta` (degrees) and the run case's
`velocity` and `mass` parameters, and `parameters` (T2845): the others AVL's
root map lists above its plot, after the trim: `CL`, `CDo`, `bank` (degrees),
`density`, `turn_radius` (0 in level flight), `xcg` and `zcg`, and `motion`
(T1640): the steady motion the modes are about, which AVL's mode animation adds
them to: `attitude` (bank, elevation and heading, degrees), `rates` (pb/2V,
qc/2V and rb/2V, geometry axes), `xyz_cg` (the point it turns about), `Cref`,
`Bref` and `Lunit`. With `--polars` each case also holds `clamped`
(T1274): the strips whose polar lookups went past a table's edge at the
trimmed point, the same list as `volar trim --polars --json` gives for that case,
`re_range` (T1485), the strips' Reynolds number range, and `re_range_at`
(T2660), whose tables its ends read, as `volar solve --json` gives them. With
`--karman-tsien` too (T1385) each case holds `critical_mach_strips` and
`near_critical_strips`, as `volar solve --json` gives them, and with
`--wave-drag` (T1418) `cdw`, as `volar trim --json` gives it. With
`--system FILE` (T2767) each case holds `matrices`, the system it writes to
the file, `x' = A x + B d`, at full precision: `states` (the twelve names
above, the order of the rows and of A's columns), `controls` (the order of
B's columns, deflections in degrees), `a` and `b` (row by row). Their axes
are those of `vector`, so `a` times a mode's vector is its eigenvalue times
the vector; the file prints u, w, p, r, x and z with the other sign, as AVL
does. A case whose trim fails is `skipped` and has none, in the file
neither, while AVL's `S` writes those of the state the failed trim left
(T2772; the text output says so on stderr). With `--design NAME=VAL` (T2986) each case holds `designs`, every
design variable of the model with its value (zero for those not given), as
OPER's `DE` command sets them for MODE too; with `--trailing-legs`,
`--no-profile-drag` or `--body-velocity` (T3177) it holds `force_options`, as
`volar solve --json` does. With `--cg-margin` (T2817) each case holds `cg_margin`: how far aft the
CG can move, the trim held by a couple, before the number of unstable modes
changes, or `null` when it doesn't within one Cref: `offset` (the `.avl`
file's length unit), `offset_cref` (over Cref), `xcg` there, `frequency`
(rad/s; 0 for a real root, the static limit next to the neutral point),
`destabilizing` and `mode` (T3833), the name of the mode that turns there. With `--margins FROM,TO` (T3126) each case holds `margins`:
for each of the 36 force and moment derivatives (`derivative`, its `value`),
and then for `mass`, `Ixx`, `Iyy` and `Izz` in the same way (T3834; in the mass
file's units, over the scales above zero alone),
the first place between the scales `FROM` and `TO` where a mode crosses
neutral stability: `scale`, the derivative `at_value` there, the mode's
`frequency` (rad/s; 0 for a real root), `turns`, `unstable` or `stable`
on the way from `FROM` to `TO`, and `mode` (T3832), its name as in `modes`,
from its shape there; all five `null` when none does.
`stop_scale` is the scale where the search ended early, as AVL's tolerance
drops a mode there for the rest of the range or another one comes up, else
`null`. With `--shapes` (T3095) each mode holds `shape`: the angle it is taken
`over` (`the` for the short period and the phugoid, `phi` for the others) and
under `states` each state's `amplitude` and `phase` (degrees) over that
angle's, u, v and w taken over the speed, p, q and r over the mode's
`natural_frequency` and x, y and z over the speed by it. A state that only
rounding moves (below 1e-10 of the mode's largest amplitude, as a symmetric
airplane's lateral states in its phugoid) has `null` for its `phase` (T3225),
and `shape` itself is `null` when the angle does not move in the mode. With
`--closed-forms` (T3780) each mode holds `closed_form`, the textbook's form for a
mode of its name: `re`, `im` and `off_by`, its distance from the mode's
eigenvalue over that one's size; a phugoid's also has `with_lag`, the same three
of the form that counts the lag of the angle of attack and the pitch rate
([The phugoid in closed form](dynamics.md#the-phugoid-in-closed-form)), and a Dutch
roll's `with_roll`, those of the form that counts the airplane's roll
([The Dutch roll in closed form](dynamics.md#the-dutch-roll-in-closed-form)). In JSON mode nothing goes to stderr for a skipped case. Other errors print the
text's message on stderr, no JSON, and exit code 1.

## `volar response --json <file.avl>` (T1296)

Schema: [`schema/response.schema.json`](schema/response.schema.json).
The time history `volar response` writes as CSV, as one object:

```text
{"case":1,"columns":["t","u","w","q","theta","v","p","r","phi","x","y","z","psi"],"file":"test.avl","run":"test.run","series":{"p":[0,...],...,"t":[0,0.1,...],...}}
```

`file` and `run` name the `.avl` and run files, `case` the run case (from
1). `columns` holds the CSV header's names in order (with `--degrees` the
angles and rates carry `_deg`, as in the CSV), and `series` each column's
values by name, the CSV's numbers bit for bit. With `--design NAME=VAL`
(T3030), `designs` holds every design variable of the model with its value.
With `--trailing-legs`, `--no-profile-drag` or `--body-velocity` (T3177),
`force_options` is that of `volar solve --json`.
With `--damper` (T3355), `damper` holds its `control`, its `state` (a name of
`columns`), its `gain` and, with `--washout`, the filter's time constant
`washout` in seconds and with `--servo` (T3361) the servo's, `servo`, and the last of the columns is `damper`, how far it has turned
its control, in the control's units (T3359).
`no_apparent_mass` is `true`, and there, only when no mass file was read (not
with `--approximate`): the system leaves out the air's apparent mass, as
AVL's does (T3138). `moved_by_cores` is that of `volar modes --json`, for this case
(T3759). `zero` names the run case's `"density"` or `"gravity"`
that is zero, only where one is (T3568), and `odd_inertia` says why no solid body
has its moments of inertia, only where none has (T3937).
With `--polars FILE`,
`polars` names the side file and `clamped` the strips whose polar lookups
went past a table's edge at the trimmed state, as `volar modes --json`
names them (T1274), and `re_range` (T1485) and `re_range_at` (T2660) as there. `karman_tsien` (true) and `wave_drag` (the kappa) are
there only with those options; with `--karman-tsien`, `critical_mach_strips`
and `near_critical_strips` name the trimmed state's strips as `volar solve
--json` does (T1391); with `--wave-drag`, `cdw` is the wave drag's share of
CD at the trimmed state, as `volar modes --json` gives it (T1419).

## `volar bode --json <file.avl>` (T3054)

Schema: [`schema/bode.schema.json`](schema/bode.schema.json).
The gains and phases `volar bode` writes as CSV, as one object:

```text
{"case":1,"columns":["frequency","u_gain","u_phase",...,"psi_gain","psi_phase"],"file":"plane.avl","run":"plane.run","series":{"frequency":[0.01,...],"p_gain":[0,...],...}}
```

The keys are those of `volar response --json`. `columns` holds the
frequency (rad/s) and then, for each of the twelve states, the output's
amplitude over the input's (`NAME_gain`, or `NAME_db`, 20 log10 of it, with
`--db`) and its phase in degrees (`NAME_phase`); with `--degrees` the angles
and rates are `NAME_deg_gain` and `NAME_deg_phase`. A state that does
not move, or that only rounding moves (below 1e-8 of what a gust gives it, as
a symmetric airplane's lateral states under its elevator), has no phase: its
`NAME_phase` is `null` (an empty cell of the CSV). A gain of exactly zero has
no decibels: its `NAME_db` is `"-Infinity"`.

With `--summary` (T3075) `frequencies` (the slowest and the fastest) and
`summary`, a row per state, take the place of `columns` and `series`:

```text
{"case":1,"file":"plane.avl","frequencies":[0.01,100.0],"run":"plane.run","summary":[{"bandwidth":0.8091803719847529,"peak_frequency":0.5205988485894616,"peak_gain":423.72957246196086,"slowest_gain":10.545180367891312,"state":"u"},...]}
```

`slowest_gain` is the gain at the slowest frequency, `peak_gain` the largest
one and `peak_frequency` where it is, `bandwidth` the lowest frequency where
the gain is 3 dB below `slowest_gain` (null where it does not fall that far).
Both are null for a state that does not move, or that only rounding moves: a
gain below 1e-8 of the largest one that a gust gives the state (T3080), as
the lateral states' of a symmetric airplane under its elevator. With `--db`
the gains are `slowest_db` and `peak_db`.

With `--loop STATE=GAIN` (T3169) the margins of the loop in which the control
moves by minus `gain` times the state take their place, again with
`frequencies`:

```text
{"case":1,"file":"plane.avl","frequencies":[0.01,100.0],"gain_margins":[{"factor":0.060194352703418,"frequency":0.5655440649953556}],"loop":{"gain":0.5,"state":"q_deg"},"phase_margins":[{"degrees":162.06525079797868,"frequency":0.27293997811729664},...],"run":"plane.run"}
```

A row of `gain_margins` is a frequency where the loop's phase passes -180
degrees, with the `factor` (`db` with `--db`) that takes the gain to an
oscillation that neither grows nor decays; a row of `phase_margins` one where
the loop's gain passes one, with the `degrees` of its phase above -180. Either
list may be empty. `closed_loop` (T3170) is the least damped mode of the
airplane with the loop closed at that gain, `re` (1/s) and `im` (rad/s, 0 for
one that does not oscillate), and `stable` is whether `re` is below zero: of an
airplane that is unstable without the loop the margins alone do not say which
side of them is stable. Only the modes that the loop moves count: a pitch
damper leaves the spiral as `volar modes` gives it. A state that the control does not move is refused. With `--washout T`
(T3345) `loop` also has the filter's time constant `washout` in seconds, and the
filter's own mode is one of those that count; `servo` with `--servo S` (T3361)
likewise.

## `volar locus --json <file.avl>` (T1392)

Schema: [`schema/locus.schema.json`](schema/locus.schema.json).
The root-locus table `volar locus` prints, as one object at full
precision:

```text
{"case":1,"columns":["velocity","re1","im1",...,"im8"],"file":"test.avl","names":[["short_period","spiral"],...],"parameter":"velocity","run":"test.run","series":{"im1":[46.02880711018166,86.41704377492684],...,"velocity":[20.0,30.0]}}
```

`file`, `run` and `case` are as for `volar response --json`. `parameter` is
the swept quantity (`velocity` for `--speed`, also with `--level`, `mass`,
`X_cg` for `--cg` (T3287), or `gain` for `--loop`, with the damper's `control` and `state`, `q_deg` for `q`
with `--degrees`, in `loop`, and with `--washout` the filter's time constant `washout` and with `--servo` the servo's, `servo`, in seconds; T3174, T3344, T3362), `columns` the table header's names in order (the parameter, then
`re1`, `im1`, `re2`, ...), and `series` each column's values by name; a
mode with no eigenvalue in a row (next to zero, where AVL's MODE leaves it
out) is null there, where the table prints `-` (test.avl's run case
swept with `--speed 1:200:5` shows some, T1394). `names` has an array per
mode, the one of `re1` and `im1` first, with the mode's name at each value as
`volar modes --json` has it (T3289); it is null where the series are, and it can
change along the sweep, as the motion does. The own mode of a `--washout` filter is
named `filter`, that of a `--servo` `servo`; where one of them is
one oscillation with the other or with a mode of the airplane, each has a half of it. With `--crossings` (T3292),
`crossings` has an object per place where a mode turns unstable or stable: the
swept `value`, the mode's `name` and `frequency` there (rad/s, 0 for a real
root) and what it `turns`; and `meetings` (T3164) an object per place where an
oscillation parts into two real modes or two real modes join into one: the swept
`value`, the double root `re` there (1/s), the names next to it of the
`oscillation` and of the two `reals` (the one of the lesser root first), and what
it `does` along the sweep, `parts` or `joins`. With `--levels` (T3299), `levels` has the `category` and
`class` and `mode_levels` an array per mode, as `names` does, with the mode's
MIL-F-8785C level at each value (`one`, `two`, `three` or `worse`, as `volar modes
--json --levels` has it; null for a filter's own). With both (T3338), `level_changes` has an object per
place where a mode changes its level: the swept `value`, the mode's `name` and the
levels it goes `from` and `to`. `designs`, `force_options`, `moved_by_cores`
and `no_apparent_mass` are as for `volar response --json` (T3030, T3177, T3759, T3138). With `--polars FILE`, `polars` names the side file, `clamped` the strips
clamped at the trimmed state, `re_range` their Reynolds number range
(T1485) and `re_range_at` whose tables its ends read (T2660); `karman_tsien` and `wave_drag` are there
only with those options; with `--karman-tsien`, `critical_mach_strips` and
`near_critical_strips` name the trimmed state's strips as `volar solve
--json` does (T1393); with `--wave-drag`, `cdw` is the wave drag's share of
CD at the trimmed state, as `volar modes --json` gives it (T1419). With
`--trim-each` (T1297), or with `--cg`, those keys are still the run case's own, and `trims`
has one object per row with that row's `clamped`, `re_range`, `re_range_at`
and, with `--wave-drag`, `cdw`.

## `volar grid --json <file.avl> --vary ...` (T952)

The states of `volar grid` as one object instead of the CSV, the numbers
as the CSV has them (full precision, with the geometry JSON's rules). The
schema is `docs/schema/grid.schema.json`. For `test.avl` with
`--vary alpha=0:2:2`, shortened (`...`):

```text
{"case":1,"controls":["flap","aileron","elevator","rudder"],"derivatives":false,"file":"test.avl","rows":[{"alpha":0.0,"beta":0.0,"delcon":[0.0,0.0,0.0,0.0],"derivatives":null,"error":null,"outputs":{"CD":0.014573219788971033,"CDff":0.01721388455613786,"CL":0.8111742074152352,...,"e":0.9613154167410527},"wrot":[0.0,0.0,0.0]},...],"run":"test.run"}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The `.avl` file's name as given |
| `run` | string or null | The `.run` file read, or null without one (AVL's default case) |
| `case` | integer | The run case whose state the grid varies, from 1 |
| `controls` | array | The control names, in the order of each row's `delcon` |
| `designs` | array | Only when `--vary` names a design variable, or the table of `--states` has its column (T3379): those design variables, in the order of each row's `deldes` |
| `derivatives` | boolean | Whether the solved rows carry `derivatives` (`--derivatives`) |
| `rows` | array | One object per state, in the CSV's order (the first `--vary` slowest) |
| `polars` | string | Only with `--polars FILE` (T1113): the side file as given; the outputs then hold the section polars' drag and moments |
| `swept` | boolean | Only with `--polars FILE` (T1459): whether the side file has the `swept` line, so the strips were solved with simple sweep theory (T1456) |
| `re_range` | array or null | Only with `--polars FILE` (T1486): the smallest and largest Reynolds number of the strips that have a section polar (null when none has one), the same at every row (the run case's velocity and density set it; no `--vary` quantity moves it), as `volar solve --json`'s case `re_range` |
| `re_range_at` | object or null | Only with `--polars FILE` (T2660): whose tables the ends of `re_range` read, as `volar solve --json`'s; null when `re_range` is |
| `force_options` | object | Only with `--trailing-legs`, `--no-profile-drag` or `--body-velocity` (T3178): `volar solve --json`'s, for every state |

Each row holds `alpha` and `beta` (radians), `wrot` (the rotation rate in
geometry axes, per unit speed and length, as the CSV's `wx`, `wy`, `wz`),
`delcon` (degrees), `outputs` (`CL`, `CD`, `CY` in stability axes, `Cl`,
`Cm`, `Cn` in body axes, `CLff`, `CDff`, `CYff` and the span efficiency
`e`; null for a state that failed), `derivatives` (`CLa`, `CYb`, `Clp`,
`Cmq`, `Cnr`, `Cma` as the `ST` listing gives them, with `--derivatives`;
else null) and `error` (the state's error text, else null). With `--vary
mach` (or `--states` with a table that has the column) each row also holds
`mach`, the state's Mach number, as the CSV's `mach` column after `wz`
(T1368); with `designs`, `deldes`, the state's value of each of them, as the
CSV's `gK` columns after the controls' (`K` the variable's number in the
`.avl` file, T3379). With `--printed-moments` (T2596) each row also holds
`printed_moments`: the roll and yaw moments with the signs AVL prints,
`Cl_std` and `Cn_std` in body axes (`volar solve --json`'s `Cl` and `Cn`)
and `Cl_stab` and `Cn_stab` in stability axes (its `Cl'` and `Cn'`); null
for a failed state. The CSV has them as columns before `error`. A failed state
gives exit code 1 after the output, as the CSV does. With `--polars`
(T1172) each row also holds `clamped`: the strips whose section polar
lookups went past a table's edge at that state, as `volar solve --json`
gives them for a case (T1171); empty for a failed state. With `--polars`
each row also holds `critical_mach_strips` (T1370): with `--karman-tsien`
the strips past Korn's critical Mach at that state, as `volar solve --json`
gives them for a case (T1347); empty without the rule or for a failed
state. Next to it, `near_critical_strips` (T1375) names the strips within
0.05 below their critical Mach number there (drag rise is near), as the
solve's second warning line does. With `--wave-drag` too (T1371) each
solved row holds `cdw`: Lock's wave drag's share of `CD` at that state,
the strips' wave drag taken through the same lookups and projection as
the solve's CDvis, so it equals the rise of `CD` over the same grid
without `--wave-drag`; `--derivatives` does not change it, and a state
that failed to solve has none (T1416).

With `--critical-mach` (T2678), with or without `--polars`, each row holds
`past_mcr`, how many strips are past their critical Mach number at that state
(null for a failed one), and the lists `critical_mach_strips` and
`near_critical_strips` name them; the object holds `kappa`, Korn's technology
factor used. The CSV has `past_mcr` as its last column before `error`.

## `volar polars --json <file.avl> --alpha ...` (T1166)

The strip polar sweep of `volar polars` as one object instead of the CSV,
the numbers as the CSV has them (full precision, with the geometry JSON's
rules). The schema is `docs/schema/polars.schema.json`. For a copy of
`test.avl` with its side file, `--alpha 0,4`, shortened (`...`):

```text
{"alphas":[{"alpha":0.0,"strips":[{"cd":0.022747652315728565,"cl":0.5782872703019577,"cm":-0.022363854292215136,"mach":0.0,"re":2050269.5977858643,"strip":1,"table_cd":0.010203599455420365,"table_cm":-0.02464048582898194},...]},...],"case":1,"designs":{},"file":"polar.avl","polars":"polar.polars","re_range":[872386.4824748174,2050269.5977858643],"re_range_at":{"high":{"sections":[1,2],"strip":1,"surface":"Wing"},"low":{"sections":[1,2],"strip":30,"surface":"H-stab"}},"run":"polar.run","swept":false}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The `.avl` file's name as given |
| `run` | string | The `.run` file read beside it |
| `case` | integer | The run case whose state the sweep varies, from 1 |
| `designs` | object | Every design variable of the case and its value (`--design`, zero otherwise); empty without design variables |
| `polars` | string | The side file beside the `.avl` file (NAME.polars) |
| `swept` | boolean | Whether the side file has the `swept` line, so the strips were solved with simple sweep theory (T1459) |
| `trim_with_polars` | boolean | Only with `--trim-with-polars` (T2629): `true`; a case that needs trim was trimmed with the section polars |
| `karman_tsien` | boolean | Only with `--karman-tsien` (T1342): `true`; the tables were read with the Karman-Tsien rule at each strip's Mach number |
| `wave_drag` | number | Only with `--wave-drag KAPPA` (T1355): Korn's technology factor of the Lock wave drag added to the strips' cd |
| `kappa` | number | Only with `--critical-mach` (T1377): the technology factor the strips' `mcr` use, 0.87 (conventional) or `--wave-drag`'s (T1362) |
| `re_range` | array or null | The smallest and largest Reynolds number of the strips with a section polar, over every alpha (null when none has one); run the tables over it so no lookup clamps (T1453) |
| `re_range_at` | object or null | Whose tables the ends of `re_range` read (T1574): `low` and `high`, each the first strip printed with that Reynolds number (`strip`, from 1), its `surface` and the `sections` beside it that have a table (from 1), the ones to extend when a lookup clamps there; null when `re_range` is |
| `alphas` | array | One object per `--alpha` value, in the order given: `alpha` (degrees) and `strips`, and with `--wave-drag` (T1428) `cdw`, the wave drag's share of CD at that alpha (through the sweep's own polar session, so a swept side file's too; `volar solve --json`'s case `cdw` at the same state for an unswept one), always a number, never null: the share is worked out only at the states the sweep solved, so a case that can't be solved stops the command before it (T1430), with the solve's message, exit code 1 and nothing on stdout (with several cases, the files of the cases before it stay) |

Each strip holds `strip` (its number, from 1), `re` (the Reynolds number),
`mach`, `cl`, `cd` and `cm` (the strip's coefficients with the polars),
and `table_cd` and `table_cm` (its section table's cd and cm at that cl,
or null for a strip without a table). With `--critical-mach` each strip also holds `mcr`, its critical Mach
number from Korn's equation at that cl (T1348), and with `--wave-drag` as well `cdw`, its Lock wave
drag at that cl and Mach number, the part of `cd` the rule added (T1360).

## `volar stall --json <file.avl> --alpha ...` (T2712)

The lift curve past stall of `volar stall` ([stall.md](stall.md))
as one object instead of the CSV, full precision, angles in degrees. The
schema is `docs/schema/stall.schema.json`. For `test.avl`
with a side file whose polar stalls at 19 degrees, `--alpha 0:20:3`,
shortened (`...`):

```text
{"CLmax":{"CL":1.2099995251175364,"alpha":10.0},"Mach":0.0,"beta":0.0,"case":1,"designs":{},"file":"test.avl","onset":{"alpha":10.908203125000002,"at":{"strip":6,"surface":"Wing","y":2.173684519347863},"below":10.898437500000002,"message":null},"points":[{"CDvis":0.01777597143043266,"CL":0.7000734501403876,"CL_lattice":0.8061249063438991,"Cm":0.3190793671135932,"alpha":0.0,"message":null,"on_branch":true,"stalled":[],"warning":null},...],"polars":"test.polars","run":"test.run","swept":false}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The `.avl` file's name as given |
| `run` | string | The `.run` file read beside it, or `--run`'s |
| `case` | integer | The run case whose state the sweep varies, from 1 |
| `polars` | string | The side file beside the `.avl` file, or `--polars`' |
| `swept` | boolean | Whether the side file has the `swept` line, so the strips' polars were turned with simple sweep theory (T3007) |
| `Mach` | number | The Mach number of every state |
| `beta` | number | The sideslip of every state |
| `designs` | object | Every design variable of the model and its value (`--design`, zero otherwise); empty without design variables |
| `trim_with_polars` | boolean | Only with `--trim-with-polars` (T3006): `true`; a case that needs trim was trimmed with the section polars |
| `reference_doubts` | array | Only when the model's `Sref` or `Bref` is that of half the wing, or both belong to other units (T4060), which scales every coefficient, the largest lift's too: `values` and `message`, as `volar check --json` has them, without those of the reference point |
| `karman_tsien` | boolean | Only with `--karman-tsien` (T2734): `true`; the polar tables, measured at Mach 0, were taken to the case's Mach number with the Karman-Tsien rule |
| `X_cg` | number | Only with `--cg` (T3453): the x of the center of gravity that the moments are about, in the `.avl` file's lengths |
| `cm_zero` | string | Only with `--cm-zero` (T3448): the control that holds the pitching moment at zero at every angle |
| `held` | object | Only with `--cm-zero` without stops, where the control holds the moment at some of the angles only (T3538): `from` and `to`, the angles about the largest `CL` at which it does, `next`, the angle after them (or before, where the sweep ends with them), and `message`, why it does not there |
| `also_held` | object | Only with `--cm-zero`, for one curve, where the control holds the moment at a second deflection too (T3539), between its stops where they are given, and with 1 % more lift or more: `alpha`, the angle of the largest `CL` that it holds, `deflection`, the second one, and `CL`, the lift there |
| `critical_mach_strips` | array | Only with `--karman-tsien` (T2734): the strips (from 1) past their Korn critical Mach number at the largest `CL`; empty when no state solved |
| `near_critical_strips` | array | Only with `--karman-tsien` (T2734): the strips within 0.05 below their Korn critical Mach number at the largest `CL` |
| `points` | array | One object per `--alpha` angle, in the order given |
| `CLmax` | object or null | The largest `CL` of the solved states and its `alpha`; null when none solved |
| `CLmin` | object | Only for a wing that stalls upside down (T3424): the least `CL`, below zero, and its `alpha`, where the lift is up again at an angle smaller still |
| `onset` | object or null | Where stall starts: `alpha`, the smallest angle found with a stalled strip; `below`, the largest found with none, 0.01 degrees away or less (null when the first solved state is stalled already); `at`, the strip furthest past its polar's largest lift there (`strip` from 1, its `surface`, and `y` of its leading edge); and `message`, null, or why no state nearer than the sweep's own solves (`alpha` is then the sweep's first stalled angle, and `below` null). Null when no strip is stalled at any angle |
| `onset_down` | object | Only where a strip passes its polar's least lift (T3552), on a wing that flies upside down or a tail with a download: where that starts, with the keys of `onset` |

Each point holds `alpha`, `CL` (the airplane's from the decambered strips, on
the file's `Sref`, T2999), `CL_lattice` (the lattice's own, `volar solve`'s `CLff`), `CDvis` (the strips' profile drag, from their polars at
the angle each section sees, T2736), `Cm` (the pitching moment about the run
case's reference point, nose up, from the strips' lift, profile and induced
drag at their quarter chords and their polars' `cm`, T3060), `stalled` (the strips past their polar's largest lift,
from 1; where a strip of the sweep is past its polar's least lift, stalled upside down, also
`stalled_down`, those strips, T3552), `on_branch` (whether the state continues the one before it, or is
the nearest solution found or, where that way leads to none, one from the next solved angle, T4033), `from` (the angle in degrees of the
state it was solved from, null for the strips as drawn, T4035), `warning` (past a strip's largest lift, which of
several possible solutions this is, else null) and `message`. With `--cm-zero`
(T3448) also `trim`, the control's deflection in degrees at which `Cm` is zero,
null without a solution (`CL_lattice` is then at the control's own deflection). With `--induced-drag` (T3726)
also `CDind`, the induced drag of the decambered strips' lift, null without a solution. With `--speed-polar`
(T3985) also `speed` and `sink`, the speed of the steady glide there and how fast it loses height, null where
no lift carries the weight. With `--own-speed` (T4005) also `own_speed`, the speed at whose Reynolds and Mach
numbers (T4011) the polars are read there, null where no lift carries the weight and the run case's velocity stands in. With `--damping`
(T3010) also `Clp`, the roll damping about the stability axis, and `Cl_d`, an
object of each control's rolling moment per degree, and (T3703) the yawing moments of the same roll and
controls, `Cnp` and `Cn_d`, and (T3706) both moments of a yaw rate, `Clr` and `Cnr`; null and an object of nulls without a solution. With
`--autorotation` (T3382) also `autorotation`, the steady rolls a dropped wing
settles at, null without a solution and otherwise an object of `right` and
`left`, the side that drops. Each holds `rate`, the steady p'b/2V, positive for
the right wing down, and `from`, the one from which the roll drives itself (both
null when every roll dies out, `rate` alone when no steady one was found);
`moment`, the rolling moment there, zero or its value just before it jumps
through zero; `Clp`, the roll damping there, null at such a jump; `Cn` (T3705),
the yawing moment there, positive for the nose to the right; `Cnr` (T3724),
its change per unit r'b/2V with the roll rate held, so that `-Cn / Cnr` is the
first estimate of the yaw rate the roll turns into, null where the strips have
no slope; `faster`
(T3511), the steady rolls past it that a harder push takes the wing to, slowest
first, each with its own `rate`, `from`, `moment`, `Clp`, `Cn` and `Cnr`; `to`, the
largest p'b/2V whose state was solved, 0.5 at most; and `message`, why the
search ended before that, else null. A state without a solution has its
reason in `message` and null for the others but `alpha` and `CL_lattice`; the
exit code is then 1, with the object still written. Beside `points`,
`--damping` also gives `roll_reversals` (T3708): `Clp`, from which angle on a
roll drives itself (`Clp` above 0), null at none, and `Cl_d`, the controls that
roll the other way than below stall. Each is an object of `alpha`, the least such
angle, and `except`, at how many larger ones it does not hold. For a wing that
stalls upside down `roll_reversals_down` (T3712) has the same going down: `alpha`
is the largest such angle and `except` counts the lower ones.
Where strips that stall by the largest lift are turned by a control for which the
side file has no flap table, `no_flap_table` (T3768) has these `controls` and the
warning as a `note`; with `--control NAME=LIST` or several places each row its
own ([why it matters](stall.md#without-a-flap-table)).
`--induced-drag` also gives `best_glide` (T3734), null where no angle lifts and
otherwise an object of `CL/CD`, the largest `CL / (CDvis + CDind)`, `alpha`, its
angle, and `at_end`, `"least"`, `"largest"` or `"only"` where that is an end of the
angles given, so that the glide may be better beyond, else null. Where the next
angle given has no solution, `no_solution` (T4032) says on which side: `"below"`,
`"above"` or `"both"`; the glide may be better there too. With `--refine`
too (T3735), and null there, it has `refined`: the best `CL/CD` in steps of 0.05
degrees and its `alpha`, `from` and `to`, the ends of those angles, with
`--cm-zero` the control's deflection, `trim`, and `from_stalled`, true where strips
are stalled at `from` already. With `--other-drag` (T3972) each of these `CL/CD`
counts the drag of what has no strips too, and `other_drag` is its coefficient.
Where the run case or the mass file gives a mass, a gravity and a density, `speed`
(T3981) is that of the steady glide there, in the units of the run case, and `sink`
how fast it loses height; `refined` has its own two. Then `least_sink` (T3984) is
the glide of these angles that loses height the most slowly: `sink`, `speed`,
`alpha`, `CL/CD`, `at_end` and `no_solution`, as in `best_glide`, and with `--refine` (T3989) its
own `refined` with the same keys: the least sink rate in steps of 0.05 degrees.
Without `--other-drag`, `left_out_CDo` (T3978) is the run case's `CDo` where that is not zero,
which none of these `CL/CD` counts.
`--at-cl` also gives `at_CL` (T3749), in each deflection's or place's object with a
table over these: `CL`, the lift asked for, `alpha`, the angle between those given
at which the strips on their polars carry it, `CDvis`, `Cm` and with
`--induced-drag` `CDind` there, `stalled`, how many strips are past their largest
lift (or upside down their least), with `--cm-zero` the control's deflection,
`trim`, and `message`, null. Where no angle carries it there are only `CL`, `alpha`,
null, and `message`, which says why. With several lifts (T3753) `at_CL` is a list of
such objects, in the order given.
`--at-speed` also gives `at_speed` (T3788), in the same places: such an object, or a
list of them for several speeds, with the `speed` asked for too; its `CL` is that of
level flight there, and the polars are read at that speed's Reynolds numbers (T3808), and at its Mach number where they are given at several (T4017).
`--autorotation` also gives `autorotation_from` (T3417), the least angle from
which on a dropped wing settles at a steady roll at every angle given, to one
side or the other; null when the largest angle has no such roll. For a wing
that stalls upside down `autorotation_down_from` (T3424) is the largest angle
from which on down it does.

With several deflections of one control (`--control flap=0:20:5`, T3049) the
object has no `points`, `CLmax` and `onset` of its own but two other keys:

| Key | Type | Meaning |
|-----|------|---------|
| `control` | string | The control's name |
| `deflections` | array | One object per deflection, in the order given: `deflection` in degrees; `points`, `CLmax` and `onset`, with `--karman-tsien` the two strip lists, and with `--induced-drag` its own `best_glide` and `least_sink` (T3992), with `--speed-polar` the `speed` and `sink` of its `points` (T3999), with `--damping` and `--autorotation` its own rolls, `roll_reversals` and `autorotation_from` (T4001), as above; and `message`, null, or why the deflection lies outside a flap table (`points` is then empty and the others null) |

## `volar loads --json <file.avl>` (T1210)

The loads of `volar loads` as one object instead of the CSV, the numbers
as the CSV has them (full precision, with the geometry JSON's rules). The
schema is `docs/schema/loads.schema.json`. For `vanilla.avl` run case 5,
shortened (`...`):

```text
{"case":5,"designs":{},"file":"vanilla.avl","loads":[{"force":[-0.012303624370063472,-0.0033887165886221206,0.019362409299988143],"kind":"surface","point":[0.00935439727136221,0.021387846564253077,0.004277569312850615],"strip_or_segment":0,"surface_or_body":0,"vortex":0},...],"q":1.0,"run":"vanilla.run"}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The `.avl` file's name as given |
| `run` | string or null | The `.run` file read (`--run`, or the one beside the `.avl` file), or null without one |
| `case` | integer | The run case, from 1 |
| `designs` | object | Every design variable of the case and its value (`--design`, zero otherwise); empty without design variables |
| `q` | number | The dynamic pressure the forces are multiplied by (`--q`) |
| `loads` | array | One object per load, in the CSV's order |
| `polars` | string | Only with `--polars FILE`: the side file as given; the viscous loads then hold the polars' drag |
| `swept` | boolean | Only with `--polars FILE` (T1459): whether the side file has the `swept` line, so the strips were solved with simple sweep theory (T1456) |
| `clamped` | array | Only with `--polars FILE`: the strips whose polar lookups went past a table's edge at the case's state, one object each (`strip`, and `cl`, `reynolds`, `mach` true for what was outside), as in the listings' JSON |
| `re_range` | array or null | Only with `--polars FILE` (T2662): the smallest and largest Reynolds number of the strips that have a section polar, as `volar solve --json`'s; null when none has one |
| `re_range_at` | object or null | Only with `--polars FILE` (T2662): whose tables the ends of `re_range` read, as `volar solve --json`'s; null when `re_range` is |
| `critical_mach_strips` | array | Only with `--karman-tsien` (T1387): the strips (from 1) past their Korn critical Mach number at the case's state, as `volar solve --json` gives them |
| `near_critical_strips` | array | Only with `--karman-tsien` (T1387): the strips within 0.05 below their Korn critical Mach number, as `volar solve --json` gives them |
| `cdw` | number | Only with `--polars` and `--wave-drag` (T1417): Lock's wave drag's share of CD at the case's state, as `volar solve --json` gives it (T1412) |
| `resultant` | object | Only with `--resultant`: for each kind of load present (`surface`, `viscous`, `body`, `couple`) and for all of them (`total`), `force` and `moment` (about the reference point) summed, as the stderr lines give them (a couple adds its moment and no force; with `--polars` the `couple` entry is always there) |
| `coefficients` | object | Only with `--resultant`: `CX`, `CY`, `CZ`, `Cl`, `Cm`, `Cn`, the total in AVL's body axes (the force ones with the run case's `CDo` along the wind), as the stderr `coefficients` line gives them |

Each load holds `kind` (`surface`, `viscous`, `body`, or `couple` with
`--couples`), `surface_or_body`
and `strip_or_segment` (from 0), `vortex` (from 0 for a surface element,
null for the other kinds), `point` and `force` (x, y, z in geometry
axes; for a `couple`, its moment, as in the CSV). With several run cases and `--output DIR`, each case's object goes
into `DIR/NAME_caseK.json`.

With `--per-strip` (T2664) `loads` has one object per strip instead:
`kind` (`strip`, or `body` for a body segment), `surface_or_body`,
`strip_or_segment`, `point` (the strip's quarter-chord point, or the
`--at` fraction of its chord), `force`,
and `moment` about that point (zero for a body segment).

## `volar survey --json <file.avl> --line ...` (T2793)

The off-body flow survey of `volar survey` as one object, the numbers as
`--csv` has them (full precision). The schema is
`docs/schema/survey.schema.json`. For `vanilla.avl` run case 5 with
`--line=2,0,0.5:6,0,0.5:2`, shortened (`...`):

```text
{"case":5,"designs":{},"file":"vanilla.avl","points":[{"Mach":0.0,"alpha":3.9055873624236814,"beta":-20.451601167135873,"cp0":-0.01688814518011772,"point":[2.0,0.0,0.5],"speed":1.008408719309843,"velocity":[0.9429191910217037,-0.35163548140416806,0.06437416097125122]},...],"reference":{"Bref":10.0,"Cref":0.9,"Sref":9.0,"xyz":[0.65,0.0,0.0]},"run":"vanilla.run","state":{"Mach":0.0,"alpha":10.040611237470678,"beta":20.0},"title":"-unnamed-"}
```

| Key | Type | Meaning |
|-----|------|---------|
| `file` | string | The `.avl` file's name as given |
| `run` | string or null | The `.run` file read (`--run`, or the one beside the `.avl` file), or null without one |
| `case` | integer | The run case, from 1 |
| `title` | string | The run case's name |
| `designs` | object | Every design variable of the case and its value (`--design`, zero otherwise); empty without design variables |
| `state` | object | The solved state: `alpha` and `beta` in degrees, `Mach` |
| `reference` | object | `Sref`, `Cref`, `Bref` and the reference point `xyz` |
| `force_options` | object | Only with `--trailing-legs`, `--no-profile-drag` or `--body-velocity` (T3190), as in `volar solve --json` |
| `points` | array | One object per point, in the order given: the files of `--points`, then the `--line`s, then the `--grid`s |

Each point holds `point` and `velocity` (x, y, z in geometry axes, the
velocity over the freestream speed), `speed` (the velocity's size), `Mach`
(the freestream Mach number times `speed`), the flow angles `alpha` and
`beta` in degrees, and `cp0`, the incompressible pressure coefficient
`1 - speed^2`.

## `volar pressures --json <file.avl>` (T2802)

The pressures on the lower and the upper surface of `volar pressures` as one
object, the numbers as its CSV has them (full precision). The schema is
`docs/schema/pressures.schema.json`. For `vanilla.avl` run case 5, shortened
(`...`):

```text
{"case":5,"designs":{},"elements":[{"lower":{"cp":2.5089227953960025,"point":[0.02751116762190389,0.04425165814889124,-0.0008837075201258765]},"strip":0,"surface":0,"upper":{"cp":-2.3679407373300094,"point":[0.028496653260712643,0.03873780829183041,0.027336908839477432]},"vortex":0},...],"file":"vanilla.avl","reference":{"Bref":10.0,"Cref":0.9,"Sref":9.0,"xyz":[0.65,0.0,0.0]},"run":"vanilla.run","state":{"Mach":0.0,"alpha":10.040611237470678,"beta":20.0},"surfaces":["Wing","Wing (YDUP)","H-stab","H-stab (YDUP)","V-stab"],"title":"-unnamed-"}
```

`file`, `run`, `case`, `title`, `designs`, `state`, `reference` and
`force_options` are those of `volar survey --json` above.

| Key | Type | Meaning |
|-----|------|---------|
| `surfaces` | array | The surfaces' names, by their number |
| `elements` | array | One object per vortex element, in the order of `volar loads` |

Each element holds its `surface`, `strip` and `vortex` (from 0), and `lower`
and `upper`: the element's centre `point` on that side of the airfoil (x, y, z
in geometry axes) and the pressure coefficient `cp` there. Where AVL's
interpolation of an airfoil gives no number (the last section of d81's
fuselage), the points or the pressures are `"NaN"`, as in AVL's file, and a
warning on stderr names the strips and the section that needs an airfoil.

## `volar replay --json <file.avl> <keys> --check <log>` (T1537)

With `--check LOG`, `--json` prints the verdict as one JSON object on
standard output instead of the menus' text; standard error still names
it, and the exit code is the same (0 for a match, 1 otherwise). The
schema is `docs/schema/replay.schema.json`. For `tests/data/modew`'s
plane session with `--round-off --skip-mode-shapes`:

```json
{"commands":1,"matched":true,"numbers_let_through":139,"round_off":true,"skip_mode_shapes":true}
```

`commands`, `round_off` and `skip_mode_shapes` are always there. A match
adds `numbers_let_through` (numbers that differ from AVL's but the options
let through; 0 without them). A failure has `matched` false, the `message`
standard error shows, and a `reason`: `differs` (with the log's `line`,
the top-level `command`, 0 for the text of `--start-up`, and the `avl` and
`volar` lines), `log_ends` (with
the `command` the log ends before) or `no_prompt`. A replay that stops
before `quit` (a command VOLAR does not replay) prints no JSON.

## `volar sweep --json --dry-run <file.toml>` (T1769)

With `--dry-run`, `volar sweep` makes the checks a run makes before its
first solve and prints the points and the files it would read; `--json`
prints them as one JSON object (the schema is
`docs/schema/sweep-dry-run.schema.json`), with nothing on standard error.
For the `tests/data/sweepfile` sweep, run in its folder:

```json
{"design_sets":1,"dropped_trims":[],"geometries":1,"mach_warnings":[],"mass":null,"model":"sub.avl","parameters":["alpha","rudder"],"points":[[-2.0,0.0],[-2.0,3.0],[0.0,0.0],[0.0,3.0],[4.0,0.0],[4.0,3.0]],"run":"sub.run","uses":{"case":1,"load_factor":null,"mass":null,"mode_system":{"approximate":false,"lag":null,"lag_pairs":[],"rate_terms":false},"model":"sub.avl","polars":null,"run":"sub.run"}}
```

`mass` and `run` are `null` when the sweep names no such file and the
model's companion does not exist. `geometries` (T1556) is how many
geometries the points build (their distinct model-path and derived values,
1 without either) and `design_sets` how many distinct design-variable
settings they hold (1 without design parameters); both are `null` when
the model does not parse. `uses` (T3089) is what `volar check --json` gives
for a sweep that passes: the files again, the base run `case`, the section
`polars` and the `mode_system`, always there. `levels` (T1921) is there only when `[output]`
has `hq_category` and `hq_class`: `{"category", "class"}`, as written.
`derived` (T2593) is there only when the sweep has `[[derived]]` tables:
`paths` in file order and `points`, one row per point with each one's
value there, the CSV's columns after the parameters.
`derived_error` (T1932) is there only when a `[[derived]]` expression
divides by zero at a point: `{"line", "message"}` of the first such
expression, the refusal the run gives before its first solve (the text
`--dry-run` refuses such a file with that message, T1933).
`refusal` (T2781) is there only when `volar sweep` would refuse the file
before its first point, such as for a path, column or run case the model
does not have or a model that does not parse: `{"line", "message"}`, the
line `null` when the message names none, as `volar check --json`'s `error`;
the points are given all the same (the text `--dry-run` refuses such a file
with that message, exit code 1). With it `refusals` (T3251) lists it and
then every other refusal, as `volar check --json`'s `errors` (the text has a
line for each).
`mach_warnings` (T2207) holds one `{"point", "message"}` per point (from
1) whose `Mach` parameter value is outside 0 <= Mach < 1, the failure the
run will give it (the text `--dry-run` warns of them on stderr, T2206);
since T2231 it is always there, empty when no point is, as in `volar check
--json`. `dropped_trims` (T2354) holds one `{"path", "message"}` per
swept path that the base run case trims: the sweep sets that variable
directly at each point, so its trim is dropped (the text `--dry-run`
notes it on stderr, and the VS Code editor marks the path's line); it is
always there, empty when none is. `no_wake_lag` (T2766) is there only when
`rate_terms = true` finds no wake lag in the model, as in `volar check
--json` above (the text `--dry-run` notes it on stderr), and so is `left_out`
(T3324), for a base run case without what the `.avl` file gives, `case_notes`
(T3940), for one with a center of gravity or inertias that can't be right,
`split_wings` (T3969), the model's surfaces that weaken each other by standing in
different components, `reference_doubts` (T4058), its `Sref` or `Bref` of half the
wing or of other units,
`idle_fast` (T3406), the text's note where `fast = true` changes nothing,
`extended_polars` (T3679), the angles past which `extend_polars = true` makes
the section polars up, `no_flap_table` (T3770), the flaps that the stall
columns know no polars of, and `polar_warnings` (T3934), the text's warnings
about polars that can't be right. A
sweep the checks refuse (since T1921 also a level column without
the levels, when the mass file reads) prints its
message on standard error, nothing on standard output, and exits 1.

## `volar sweep FILE --sensitivities PATH,... --json` (T2604)

With `--sensitivities`, `volar sweep` prints how the outputs of the sweep
file's base run case change with model paths (docs/sweep.md,
"Sensitivities"); `--json` prints the table as one JSON object (schema
`docs/schema/sweep-sensitivities.schema.json`). For the
`tests/data/sweepfile` sweep and `Sref`:

```json
{"case":1,"columns":["Alpha","CL",...],"fast":true,"paths":[{"bounds":{"Alpha":...},"derivatives":{"Alpha":...},"error":null,"path":"Sref","relative_error":...,"step":...,"value":...}]}
```

| Key | Type | Meaning |
|-----|------|---------|
| `case` | integer | The base run case, from 1 |
| `columns` | array | The outputs' names in the CSV's order; a case that trims ends them with its trimmed variables |
| `fast` | boolean | Whether a path that moves few of the vortices was solved from the unedited model's factors: `false` with `--exact`, or with `fast = false` in the file and no `--fast` (T3387) |
| `paths` | array | One object per path, in the order given, or with `--sort` the strongest first |

Each path has `path`, its `value` in the model and the `step` used, then
`derivatives` and `bounds` (objects by output name), `relative_error` (the
largest bound as a fraction of its output, which `--tol` limits) and
`error`. A path whose sides can't be solved has its message in `error` and
`null` in the other three, and the exit code is 1 with nothing on standard
error. With `--doubled` (T3398) each path also has `doubled`, an object with
the same path's `step`, `derivatives`, `bounds`, `relative_error` and `error`
at twice the model's vortex counts, and `mesh_decides` (T3423) counts what
changed: of `numbers` derivatives that both counts gave, `signs` have another
sign and `apart` more differ by over a tenth of the larger one (one within its
own bound counts as 0). Without a path solved at both, the key is not there.

## `volar sweep FILE --rerun-failed <file.csv> --json` (T1792)

With `--rerun-failed CSV` the CSV goes to `--output` or the sweep file's
csv key (`--json` refuses standard output), and `--json` prints one JSON
object instead of the text lines on standard error: `rerun`, the failed
rows before and after the rerun, and `summary`, the merged table's summary
as `--summary --json` prints it, and `dropped_trims` (T2370), the base
run case's trims the sweep drops, as the dry run lists them, with the dry
run's `no_wake_lag` (T2766), `left_out` (T3324), `case_notes` (T3940), `split_wings` (T3969), `reference_doubts` (T4058), `idle_fast`, `extended_polars`,
`no_flap_table` (T3794) and `polar_warnings` (T3934) when there is one. `moved_by_cores` (T3794) is there
where `volar sweep` notes on stderr that the vortex cores of a wake move the
neutral point under a column of the short period: the `point`, always 1, and the
`case`, `pairs`, `neutral_point`, `without_cores` and `shift` of the same key of
`volar modes --json` (schema
`docs/schema/sweep-rerun.schema.json`). For the `tests/data/sweepfile`
sweep with rows 2 and 5 failed:

```json
{"dropped_trims":[],"rerun":{"after":0,"before":2},"summary":{"columns":[...],"failed":0,"failed_rows":[],"solved":6}}
```

## `volar sweep --json --summary <file.csv> --best COLUMN` (T2601)

With `--best COLUMN`, `volar sweep --summary` prints the row of the CSV
where that output is least (with `--greatest`, greatest), and with `--per
PARAMETER` one such row for each value of a parameter; `--json` prints them
as one JSON object (schema `docs/schema/sweep-best.schema.json`). For the
`tests/data/sweepfile` sweep and `--best CL --greatest`:

```json
{"column":"CL","greatest":true,"per":null,"rows":[{"outputs":{"CL":0.15104171188076249,...},"parameters":{...},"row":5}]}
```

| Key | Type | Meaning |
|-----|------|---------|
| `column` | string | The output compared |
| `greatest` | boolean | Whether the greatest value was asked for |
| `per` | string or null | The parameter of `--per` |
| `rows` | array | The rows found: `row` (from 1), `parameters` and `outputs` by column name |

Rows that failed and values that are NaN take no part, so a parameter value
with no others has no row. The first of equal rows is taken. With `--where`
(T3811) only the rows that fit take part, here, with `--first` and in the summary;
the object has the same keys, and every row number is still the file's.

`--between` (T3283) adds to each row the least or greatest point of the
parabola through it and the two rows beside it, for a coarse sweep:

| Key of `between` | Type | Meaning |
|-----|------|---------|
| `parameter` | string | The one parameter that varies (with `--per`, besides that one); with two the command is refused |
| `at` | number | Its value there, at most half way to either row beside it; the row's own without a parabola |
| `value` | number or null | The output there; the row's own without a parabola, null when that is infinite |
| `beside` | array or null | The rows with the next lower and the next higher value of the parameter, wherever they stand in the file; null without a parabola |
| `why` | string or null | Why there is none: the row is at an end of the parameter, a row beside it has no value, or both have the same |

Without `--json`, `--between` prints these as a CSV of their own (the `--per`
parameter, the varying parameter, the output) in place of the rows, and the
reasons are notes on standard error.

## `volar sweep --json --summary <file.csv> --first COLUMN=VALUE` (T2689)

With `--first COLUMN=VALUE`, `volar sweep --summary` prints the first row of
the CSV, in file order, where that output reaches the value: it equals it, or
lies on the other side of it than the first solved row. `--per PARAMETER`
gives one such row for each value of a parameter; `--json` prints them as one
JSON object (schema `docs/schema/sweep-first.schema.json`). For the
`tests/data/sweepfile` sweep and `--first CL=0.1`:

```json
{"column":"CL","per":null,"rows":[{"outputs":{"CL":0.15104171188076249,...},"parameters":{"alpha":4.0,"rudder":0.0},"row":5}],"unreached":[],"value":0.1}
```

| Key | Type | Meaning |
|-----|------|---------|
| `column` | string | The output looked at |
| `value` | number | The value to reach |
| `per` | string or null | The parameter of `--per` |
| `rows` | array | The rows found, as `--best` gives them |
| `unreached` | array | For each value of `per` whose rows never reach the value: `at` (that value), and `least` and `greatest`, the output's range there (null when no solved row has a value) |

`--between` (T2692) adds to each row where a straight line from the row before
it meets the value, for a coarse sweep:

| Key of `between` | Type | Meaning |
|-----|------|---------|
| `parameter` | string | The one parameter that varies (with `--per`, besides that one); with two the command is refused |
| `at` | number or null | Its value there; null when the output is infinite in one of the two rows. The least stall margin (`stall_margin`) drops at the stall, so there it is where the line through the last two rows before the stall gets to the value, held between the two rows (T3676), and a value below 0 is on the line from the stall to the row past it (T3683) |
| `before` | integer or null | The row the line starts from, the last solved one before the row found; null when that row has the value itself |

Without `--json`, `--between` prints these as a CSV of their own (the `--per`
parameter, the varying parameter, the output) in place of the rows, and the
unreached values are notes on standard error. When no row
at all reaches the value, the message says so with the output's range,
standard output stays empty and the exit code is 1.

## `volar sweep --json --summary <file.csv>` (T1309)

With `--summary CSV`, `volar sweep` reads a CSV it wrote and prints its
summary without solving again; `--json` prints it as one JSON object
(the schema is `docs/schema/sweep-summary.schema.json`). For the
`tests/data/sweepfile` sweep:

```json
{"solved":6,"failed":0,"failed_rows":[],"columns":[{"name":"CL","least":[-0.01666664145605879,1],"greatest":[0.15104171188076249,5]},{"name":"Cn","least":[-0.029084029246949833,4],"greatest":[4.0517771151562166e-19,5]},{"name":"CYb","least":[-1.6065347090690172,3],"greatest":[-1.6026082342316246,5]}]}
```

A range end is `[value, row]` (rows from 1) or `null` for a column with
no values. `failed_rows` lists the failed rows, from 1 (T1775). A
column whose solved rows hold `NaN` (a mode column whose mode a point
does not have) also has `missing`, how many such rows (T1898; left out
when none); the text summary adds `; N rows NaN` to that column's line. A file that can't be read or is not a sweep CSV prints its
message on standard error, nothing on standard output, and exits 1.

## `volar compare --json <first.json> <second.json>` (T2964)

What `volar compare` prints of two `volar solve --json` files (T2960), at
full precision (the schema is `docs/schema/compare.schema.json`):

| Key | Type | Meaning |
|-----|------|---------|
| `first`, `second` | string | The two files as given |
| `cases` | array | A comparison for each pair of run cases: those of the same number, or the one case of each file |

Each comparison:

| Key | Type | Meaning |
|-----|------|---------|
| `first`, `second` | object | The run case in each file: `case`, `configuration`, `title` |
| `state`, `totals` | object | Every number of `volar solve --json`'s `state` and `totals` |
| `controls`, `designs` | array | Each control's and design variable's `name` and deflection |
| `surfaces` | array | The surfaces of both files, matched by name: `name`, `area`, `CL`, `CD`, `CY`, `Cl`, `Cm`, `Cn`, `CL_surface`, `strip_counts` (`first` and `second`), and with `--strips`, where the two counts are equal, `strips`: each strip's `Yle` in the first file, `cl`, `c_cl`, `cd` and `cm_c4` |
| `only_first`, `only_second` | array | The names of the surfaces that only one of the files has |
| `downwash` | array | Only when both were solved with `--elements=normalwash` (T3269): [what each tail's flow comes from](#what-a-tails-downwash-comes-from-t3237), the average in degrees with its `surface` and `from`; a source that reads 0.000 in one file is null there |

Each number is an object: `first` and `second` (null in a file that doesn't
have it) and `change`, the first minus the second (null unless both are finite
numbers).

## `volar compare --json <first.csv> <second.csv>` (T3032)

The same for two tables of `volar grid` or `volar sweep` with the same rows
(the schema is `docs/schema/compare-tables.schema.json`):

| Key | Type | Meaning |
|-----|------|---------|
| `first`, `second` | string | The two files as given |
| `rows` | number | The rows of each table, counted from 1 below |
| `inputs` | array | The names of the columns that both tables have the same numbers in: the states' or the sweep's parameters |
| `outputs` | array | Each output of both tables: its `name`, how many `rows` have a number in both, and `largest`: the `row` with the largest change, the inputs there that the table varies (`at`: `name` and `value`), the `first` and `second` number and the `change`, the first minus the second (null when no row has a number in both) |
| `failed_in_first`, `failed_in_second`, `failed_in_both` | array | The rows that could not be solved in the first table only, the second only and both |
| `only_first`, `only_second` | array | The outputs that only one of the tables has |

Two inputs are the same within 1e-9 of their column's largest. Rows at other
inputs, or another number of them, are refused with the first that differs.

## `volar stl --json --info <file.avl>` (T2698)

`volar stl` writes its file as always; with `--info --json` it then prints
what `--info`, the notes and the summary say as one JSON object (schema
[`schema/stl.schema.json`](schema/stl.schema.json)), so a script can check a
mesh before a CFD run. Standard error stays empty unless no file is written,
which prints the usual message there, nothing on standard output, and exits 1.

| Key | Type | Meaning |
|-----|------|---------|
| `file`, `output`, `format` | string | The `.avl` file as given, the file written and its format (`stl`, `obj` or `vtk`) |
| `replaced` | bool | Whether the output replaced a file |
| `scale` | number | The factor of every coordinate: `--scale`'s, with `--scale m` the metres per `Lunit`, 1 without it |
| `solids` | array | Each solid of the file, after any scaling: `name` (as in the file), `triangles`, `area`, `volume` (the enclosed one), `bounds` (`x`, `y` and `z`, each the lowest and highest), `edges` (the shortest and the longest edge of its triangles), `thinnest` (a surface's thinnest section: its number `section` and its largest `thickness`, in the units of the file written; `null` for a body), `nose` (the section of a surface whose nose has the longest edge: its number `section` and that `edge`, the longest along it that begins within the first percent of the chord; `null` for a body) and `collapsed` (its triangles that collapse in an STL's single precision; 0 for the other formats) |
| `skipped` | array | The surfaces and bodies that can't be meshed: `kind` (`surface` or `body`), `name` and `reason`. Those that `--skip` leaves out aren't listed |
| `airfoils` | array | Each section's airfoil, as `volar check --airfoils --json` gives it, without the surfaces that `--skip` leaves out |
| `overlaps` | array | The names of each two solids whose insides overlap: `snappyHexMesh` joins them, and a mesher that wants one closed surface needs an empty list ([solids that cross](stl-export.md#solids-that-cross)) |
| `warnings` | array | The `.avl` file's warnings, `line` and `message`, also with `--quiet` |

## When a run case can't be trimmed

A trim that finds no state ends in AVL's own message, `Cannot trim` or `Trim
convergence failed` (see [polars.md](polars.md#when-a-case-cannot-be-trimmed)).
The commands whose JSON has a `cases` list still print their object: the case
is missing in `cases`, and `skipped` holds its number and the message. The
others are about one case's state, so without it there is no object: standard
output stays empty and the message is on standard error. The exit code is 1
either way.

| Command | Standard output | Standard error |
|---------|-----------------|----------------|
| `volar solve`, `trim`, `run`, `derivs`, `hinge`, `shear`, `modes` | the object, with the case in `skipped` | empty |
| `volar loads`, `survey`, `pressures`, `response`, `bode`, `locus`, `grid`, `polars`, `stall` | empty | the message |
