# VOLAR for VS Code

Work with AVL files (`.avl`, `.mass`, `.run`) in VS Code, powered by VOLAR, a
GPL-3.0 Rust port of MIT's AVL 3.52 (Mark Drela and Harold Youngren).

Status: early development; what is planned is in `TASKS.md` of the VOLAR repository.

- [Editing model files](#editing-model-files)
- [Files of a model](#files-of-a-model)
- [Running cases](#running-cases)
- [Runs and results](#runs-and-results)
- [Results panel](#results-panel)
- [Plots](#plots)
- [The 3D view after a run](#the-3d-view-after-a-run)
- [Sweep files](#sweep-files)
- [Sweep editor](#sweep-editor)
- [What the commands do, and settings](#what-the-commands-do-and-settings)
- [Commands](#commands)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Install a build from CI](#install-a-build-from-ci)
- [Try it from source](#try-it-from-source)
- [Checks](#checks)

What the numbers mean, and how to write the files, is on pages of their own:
[section polars](https://github.com/KAISHI0424/VOLAR/blob/main/docs/polars.md),
[the lift past stall](https://github.com/KAISHI0424/VOLAR/blob/main/docs/stall.md),
[sweep files](https://github.com/KAISHI0424/VOLAR/blob/main/docs/sweep.md),
[flight dynamics](https://github.com/KAISHI0424/VOLAR/blob/main/docs/dynamics.md)
and [the others](https://github.com/KAISHI0424/VOLAR/blob/main/docs/README.md).

## Editing model files

**3D view:** click the globe button at the top right of an open `.avl` file
(or on the VOLAR Model tree, or run **VOLAR: Show 3D Geometry**) to draw the open `.avl` file's surfaces, panels and bodies beside
the editor. Drag to orbit, Shift+drag or right-drag to pan, scroll to zoom,
double-click to frame the whole model. Selecting a tree item highlights its
surface (and its `YDUPLICATE` image), and turns the view to it when it is out
of sight; a section's chord line is also marked on its surface, with its number and
airfoil at the leading edge; clicking a surface jumps to its
`SURFACE` line; Escape clears the highlight. The view redraws as you edit,
and when the model's airfoil or body files (`.dat`) change on disk. A surface
without vortex elements (`Nchordwise` 0) is grey in the view and in the tree.

**Airfoil and body files:**

- File names: hovering the file name under `AFILE` or `BFILE` in an `.avl`
  file shows the shape's name (the file's first line) and how many points it
  holds, or why the file can't be read. A file name that reads shows the
  shape's name and point count after it, and on its link's tooltip.
  Under `AFILE` the hover also gives the airfoil's largest thickness and
  camber and where they are. So does a section's tooltip in the VOLAR Model
  tree.
- On the line under `AFILE` or `BFILE`, completion lists the `.dat` files
  beside the `.avl` file and one folder down, and a name whose file is
  missing gets a quick fix to the nearest one.
- A section without an airfoil on a surface that has cambered ones gets a
  note on its numbers: AVL takes a flat plate there without a word. The quick
  fix copies the airfoil of the section beside it.
- A fin in the plane of symmetry with a cambered airfoil, or set at an angle,
  gets a note on those sections' numbers: it pushes the airplane sideways.
- `Sref` or `Bref` of half the wing, or both in other units than the model, get a
  note on the number: AVL divides every coefficient by them. A quick fix writes the
  model's own values, for other units the chord's and the reference point's too. A
  reference point (`Xref Yref Zref`) far outside the model, about which AVL takes
  every moment, gets a note as well.
- A surface on one side only, with no other half across from it, gets a note: a
  `YDUPLICATE` may be missing. The quick fix writes it. The surface's tooltip in
  the VOLAR Model tree and the 3D view has these two notes too.
- A section without an airfoil that takes the outline an earlier surface left,
  as AVL does, gets a warning. Its quick fix writes `NACA 0000`, the flat plate
  the forces take there, so that `volar pressures` has numbers on its strips.
- Two surfaces of one `COMPONENT` at one place, a surface on its own
  `YDUPLICATE` image, and two sections at one place with strips between them
  leave AVL without a solution, and get a warning. A quick fix gives the second
  surface a `COMPONENT` of its own, removes the `YDUPLICATE`, or removes the
  doubled section.
- A `NACA` number that AVL misreads, such as `23012`, gets a warning and a
  quick fix that writes the real section to a file and names it with
  `AFILE`. Hovering the number says which section it is, and completion
  under `NACA` lists the common ones.
- **VOLAR: New Airfoil File...** asks for the digits of a NACA airfoil
  (`23012`, or `2412 11.5` for 11.5 % thickness) and writes its coordinates
  beside the model, for an `AFILE` line. It never writes over a file.

- **VOLAR: New Mass File** writes a `NAME.mass` for a model without one, which
  its eigenmodes need: the units, gravity, air density and one line for the
  whole airplane, with a comment on each number. The numbers are those of the
  first run case, if that has a mass; otherwise it asks which unit the model's
  lengths are in and makes them up from its size, for you to replace. It never
  writes over a file. **New mass file** above the Modes table of a model without
  one does the same.
- **VOLAR: New Section Polars File** writes the model's `NAME.polars`: a line
  for each section with a proposed file name for its airfoil's polar, each
  behind a `#` until you have that file. It never writes over a file.
- An open `NAME.polars` is checked as you type, with the model beside it:
  every line that `volar check` would stop at is marked with its reason (no
  such surface or section, a polar file that is missing or can't be read).
  A polar file whose lift or drag can't be an airfoil's has a warning: its
  angles may be in radians, or its drag in counts. So has a cambered polar on
  a fin, whose moments would roll and yaw the airplane; a quick fix puts in the
  symmetric section's polar, where another line names one.
  The polar files it names open with Ctrl+click, and hovering a name lists
  that file's polars with their Reynolds numbers, Mach numbers and ranges.
  Completion (Ctrl+Space) offers the surfaces and sections that have no line
  yet, the controls, and the folder's polar files. A quick fix puts a nearly
  right name right, or a flap table's deflections in order. The Outline lists
  the surfaces with their sections' polars and the flap tables, and Go to
  Definition on a surface, section or control opens its place in the `.avl`.

**Surfaces:**

- Hovering a surface's name says which surfaces its wake lag is with
  (`--rate-terms`, for the modes): the ones ahead of it and behind it in
  another `COMPONENT`, and the ones that share its component and so have
  none.
- A model whose surfaces all share one `COMPONENT`, though one lies behind
  another, gets a hint (three dots, not a warning) on its first `COMPONENT`
  number: the rate terms find no wake lag in it, with the `--lag-pairs` to
  add.
- A tail so close to the wing's wake that it lies inside the wake's vortex
  cores gets a hint on its name, since the downwash there depends on the
  mesh. The quick fix (`Ctrl+.`) adds the `CORE` line the hint names, or
  changes the one the file has; finer strips on the wing are the other way.
- Surfaces that meet at their ends, such as a wing's panels, a wing and its
  winglet or the parts of a T-tail, get a note when they have different
  `COMPONENT` numbers, or none: AVL then weakens what they do to each other,
  and a wing in panels loses lift. The quick fix gives them one number. The
  results panel says so too, under the forces. Where the strips of two such
  surfaces differ by more than three times in width at the joint, the one with the
  wide strips gets a note too, and a quick fix that raises its `Nspan` until they
  are as narrow as the other's there.
- A surface with `Nchordwise` 0 gets a note on that number: AVL takes it
  without a word, and the surface carries no load.
- A file with both symmetry planes on (`iYsym` and `iZsym`) and controls or
  design variables gets a note on the two flags: AVL lists wrong slopes of
  `CDff` and `e` then, and VOLAR prints AVL's numbers. The results panel's
  control derivatives have the right ones, with AVL's in the hover.
- Every such note ends with a link to
  [its section of the page on them](https://github.com/KAISHI0424/VOLAR/blob/main/docs/model-notes.md):
  what it costs on a sample airplane and what puts it right.
- A model, mass, run or section polars file that is not in UTF-8 opens with `�` for its
  accented letters. A note says so once and its button, **Reopen as
  Latin-1**, shows and saves them as they are; on VS Code before 1.100 it
  opens VS Code's own list of encodings.
- Where a model and its run case file are not in the same encoding, AVL does
  not know the accented names of the one in the other. The mark on the first
  such line has a quick fix that saves the Latin-1 file as UTF-8, with the same
  letters; its editor must have no changes. A name with a `�` gets **Reopen as
  Latin-1** as its quick fix.

**Mass files:**

- The last row of a `.mass` file's table shows the total mass and the CG
  in the file's units, as AVL sums them, with the inertia about the CG on
  its tooltip, and with the `.avl` file beside it the apparent mass and
  inertia of the air around the model. **VOLAR: Show Apparent Mass**, also
  above the file's first line, opens the whole table beside the file, with
  each surface's share of the air, as `volar mass --apparent --by-surface`
  prints it.
- Hovering a `Lunit`, `Munit` or `Tunit` line lists the units AVL derives
  from them (force, area, velocity, acceleration, inertia and density).
- A unit line naming a common non-SI unit (`ft`, `in`, `slug`, `lb`,
  `min`, ...) shows its value in SI units as a hint, such as `= 0.3048 m`.
  In such a file, hovering a table number also gives it in SI units, and
  the total's tooltip gives the total, CG and inertia in SI units too.
  The `g` and `rho` lines end with their values in SI units.
- A unit line whose value is the SI size of the unit it names
  (`Lunit = 0.3048 ft`) gets a note, with quick fixes that write `1 ft`
  or `0.3048 m`.
- A `.mass` file that names its units and has no `g` or no `rho` line gets a
  note: AVL then takes 1 of those units, such as 1 m/s^2. Quick fixes write the
  earth's gravity and the air's density at sea level in the file's units.
- A row of it, or a run case, whose moments of inertia no solid body has gets a
  note: one of them is negative or over the sum of the other two. So does a center
  of gravity far outside the airplane, which is mostly in other units.
- The Outline view lists the unit lines and each mass item by its `!`
  label, with its mass and location in the file's units, and hovering that label gives the item's mass, location and
  inertia after the `*` and `+` lines, scaled by `Munit` and `Lunit`.
- Completion at the start of a line offers the unit and parameter lines
  (`Lunit`, `Munit`, `Tunit`, `g`, `rho`) the file does not set yet.
  After a unit line's number it offers unit names (`m`, `ft`, `slug`,
  ...), each with its size in SI units.
- A row that gives only some of mass, x, y and z gets a quick fix that
  writes the zeros AVL reads for the rest, before the `!` label.
- Hovering a parameter line's value says it as AVL reads it, such as
  `1 Lunit = 0.3048 m`.
- A parameter set twice is marked on the later line, with a link to the
  earlier one and a quick fix that removes the line AVL drops.
- Hovering a number on a `*` or `+` line names the rows it applies to,
  and each such line ends with how many rows that is. The hover also
  gives what the first of those rows keeps in that column.
- Each `*` line folds with the rows it applies to, and runs of comment
  lines fold too.
- Go to Definition on a row jumps to the `*` and `+` lines that apply to
  it, and Find All References on a `*` or `+` line lists its rows.
- The cursor on a row's `!` label highlights the rows with the same label,
  and on a `*` or `+` line it highlights the rows that line applies to.
  Rename Symbol on a label renames it on every row with that label.

**All models at once:**

- **VOLAR: Check All Models** (the command palette, or `...` above the VOLAR
  Model tree) marks every `.avl` file of the workspace, open or not, with the
  mass, run and section polars files beside it, and every sweep file. The
  Problems panel lists what is wrong, and a message counts the files. The
  marks follow the files on disk from then on.

**Run files:**

- Hovering a `Run case N:` line of a `.run` file lists the variables that
  case trims, each with its constraint and target, read with the `.avl`
  file of the same name beside it, and each such line ends with how many
  variables the case trims.
- A case that no command can trim is marked on its `Run case` line, with the
  constraint lines to add (a quick fix adds them) or the two that hold the
  same thing.
- Cases with the same title and trims show what sets them apart, such as
  `beta 5`, in the tree, the run case lists, the results and the plots.
- Hovering a constraint line (`alpha -> CL = 0.5`) says what the variable
  is and whether the case sets it directly or drives it until the
  constraint reaches the value.
- Hovering a parameter's name (`velocity`, `CDo`, `X_cg`, ...) says what
  it is and its unit with the `.mass` file beside it, and when the line
  says another unit. It also says when the value is the one AVL starts a
  new run case with, and a code action sets the value back to it. The
  setting `volar.startValueHints` shows that value after each parameter
  that differs from it (`start 0`). When
  the `.mass` file names `ft`, `slug`, ..., it gives the value in SI units,
  and so does a hint at the end of the line (`= 19.6717 m/s`).
- A parameter value with no unit after it, where AVL writes one, shows
  that unit as a hint (`Lunit` after `X_cg`, `Y_cg` and `Z_cg`), as does
  a value followed by unprintable bytes where the unit goes. A quick
  fix writes it in AVL's unit column, and the source action "Write all
  missing units" writes every one in the file. A line naming a different
  unit than AVL writes gets a quick fix that rewrites the unit, and then
  the source action "Write AVL 3.52's units everywhere" fixes both kinds
  at once. With a `.mass` file beside it, the Problems view lists each
  differing unit as information.
- A run case without a line for its center of gravity, Mach number or `CDo`
  that the `.avl` file gives gets an information mark on its header: AVL
  takes 0 there, not the `.avl` file's value. The mark's quick fix writes the
  missing lines with those values, and where several cases lack some a second one
  does so in all of them.
- A run case with a mass or an inertia that has no line for something else
  that its modes need, such as the air's density or gravity, gets one too, and
  so does one without any beside a `.mass` file with masses. Its
  quick fix writes those that the `.mass` file gives, as AVL's `MSET` does; where
  several cases lack some, a second one fills them all at once.
- A run file of which no case has the `.mass` file's mass and inertias, as
  after an edit of that file, gets one too: AVL goes on with the old ones. Its
  quick fix puts that file's numbers in every case, as AVL's `MSET 0` does.
- NUL bytes that AVL left after a value (`vanilla.run` has some) are not
  drawn; the file keeps them.
- Between a constraint line's `->` and `=`, completion offers AVL's
  constraint names and the model's controls.
- Lines AVL would skip or stop on are marked in `volar check`'s words, and
  an unknown variable or constraint name gets a quick fix to the nearest
  one; the marks follow changes to the `.avl` file on disk.
- The Outline view lists each run case with its constraint and parameter
  lines, and each run case folds.
- A code action on a `Run case N:` line copies that case to a new case,
  numbered after the last one, at the end of the file, and another
  removes the case, numbering the later cases down by one. Two more move
  the case up or down one place, keeping the numbers in order.
- A code action on a constraint line resets it to AVL's default for a new
  run case, the variable constrained to itself at 0.
- Go to Definition on a control name in a constraint line jumps to its
  `CONTROL` lines in the `.avl` file, and Find All References on a
  `CONTROL` name in the `.avl` file lists those constraint lines too. Find
  All References on the control name in a constraint line lists both, and
  the cursor on it highlights the file's other lines naming it. In the
  `.avl` file the cursor on a `CONTROL` or `DESIGN` name highlights that
  variable's other lines.
- Rename Symbol on a control name, in either file, renames it in the
  `.avl` file's `CONTROL` lines and the `.run` file's constraint lines,
  keeping the `.run` columns. The flap lines of the `.polars` file beside
  them follow, and the name can be renamed there too. On a `DESIGN` name it renames that design's
  lines, unless the new name would change how AVL groups them. On a sweep
  file's `path` value it renames the control or design in the model and in
  every `path` of the sweep file. On a `Run case N:` title it renames
  that title, refusing one longer than the 40 bytes AVL reads.

## Files of a model

AVL and VOLAR find `NAME.run`, `NAME.mass` and `NAME.polars` beside `NAME.avl` by
their name alone, up to its first dot. The model's lines name its airfoil and body
files, a `.polars` file its polar files, and a sweep file its model. The extension
keeps all of these together:

- **Renaming:** a model renamed in VS Code (or its folder) keeps its plots, with their
  limits and notes, its results and the 3D view, under its new name. VS Code asks
  whether to rename its `.run`, `.mass` and `.polars` files along with it (not one that
  another model reads as well); Undo takes all of them back. The sweep files that name
  any of them get the new names. An airfoil, body or polar file renamed or moved gets
  its new name in the models and `.polars` files that read it, and a model moved to
  another folder still finds its own. A name that AVL would read as another one, such
  as one with a `!`, is left as it was, and a message says where.
- **Duplicating:** **VOLAR: Duplicate Model...** writes a copy of a model under another
  name, with its `.run`, `.mass` and `.polars` files, and opens it, to try a change
  beside the first one: **Compare...** on the table of all cases shows the two side by
  side. The sweep files beside the model that run it are listed to tick those that the
  copy gets too, each with the copy's names and a CSV of its own. It never writes over
  a file.
- **Deleting:** a message lists the lines of models, `.polars` and sweep files that
  still name the file; its button **Show** goes to each in turn.
- **A missing file:** its mark names a file of the same name in a folder below or
  above, and the first quick fix puts that name in, in models, `.polars` and sweep files.
  Where several are missing, another one changes them all, such as every airfoil of a
  model that was copied without its folder.

## Running cases

- **VOLAR: Run Case** runs one run case of the `.avl` file (a click on a run
  case in the VOLAR Model tree does the same) and shows its results. From the
  `.run` file it runs the case the cursor is in, on the `.avl` file of the
  same name. The same case asked for again (a save, say) ends the run before it;
  a run of more than five seconds shows a notification with **Cancel**.
  **VOLAR: Trim** and **VOLAR: Trim to This CL...** trim the case first;
  **VOLAR: Show Modes** adds its eigenvalues and mode shapes.
- **Over speed** above the Modes table draws the run case's modes over its
  speed in the root locus plot.
- **VOLAR: Modes Options...** (the gear on a run's Modes item, or
  **Options...** above the Modes table) adds each eigenvalue's condition
  number or the flying-quality levels, asks for the levels' flight phase and
  airplane class, and shows the modes again. It writes the settings
  `volar.conditionNumbers` and `volar.levels`.
- **VOLAR: Show Shear and Bending** adds AVL's `VM` curves: the shear force, the
  bending moment and the torsional moment along each surface (`volar shear
  --torsion`). The Shear and bending table has each curve's largest value and
  where it is, a click on a row charts the curve (up to four of the same kind
  together, to compare surfaces), and a click on a dot of the chart opens that
  station's numbers; the mouse on it outlines the strip there in the 3D view.
  For a wing in panels a line under the table gives the loads at the root with
  what the outer panel hands over, which the inner one's curve leaves out.
  From the Command Palette with a trimmed run shown, they are that run's.
- **VOLAR: Check Mesh Convergence** solves the case again with twice the
  vortices along the chord and the span and adds a Mesh convergence table: how
  far CL and CDind are from an endlessly fine mesh, as `volar solve
  --convergence` prints it. The second solve takes far longer than the first,
  so a re-run on save leaves it out. From the Command Palette with a trimmed
  run shown, it checks that run, at its trimmed angles and deflections. Where the
  case is trimmed, the table then says how far each angle and deflection of the
  trim itself is off, as `volar trim --trim-convergence` does. When a surface can't have twice its
  vortices (AVL's limits), the panel says which one. A link under this table,
  the next command's and the strips past their critical Mach number leads to
  what to do when it is too much.
- **VOLAR: Check Large Deflections** trims the case again with its controls
  turned by their whole angles, where AVL takes each deflection as a
  straight-line change, and adds a Controls by whole angles table: alpha, the
  deflections and the totals beside AVL's, as `volar trim --whole-angles`
  prints them. A re-run on save leaves it out, and a trimmed run is checked as
  the mesh is.
- **VOLAR: Show Downwash by Source** adds a Downwash by source table: for each
  surface behind another one, such as a tail, how many degrees of the flow it
  sees come from the flight speed, the controls, each other surface, the
  bodies and itself, on average and at the lowest and highest strip (`volar
  solve --elements=normalwash`). A click on a row charts that source's strips
  along the span (up to four sources together), and a click on a dot of the
  chart opens its strip. From the Command Palette with a trimmed run
  shown, it is that run's.
- **VOLAR: Run All Cases** runs every case in turn and fills the All cases
  table as they run. While it runs, the status bar shows "case k of n";
  only one Run All Cases (or Run Failed Cases) runs at a time.
- **The run queue:** a Run Case, Trim or Show Modes started while Run All
  Cases runs waits for the case that runs and goes before the next one. The
  status bar's tooltip names the cases waiting ("then case 4"), and the
  answer of the last one shows once the table is done (**Back to all cases**
  returns to the table).
- **VOLAR: Stop Running Cases** (or a click on the status bar) stops Run All
  Cases after the case that runs. Runs already waiting in the queue still
  follow, and the stop says how many.
- **VOLAR: Run Failed Cases** (or the table's **Run N failed** button) runs
  again only the cases that failed in the last Run All Cases and keeps the
  other rows; the table's heading then says how many of them solved.

## Runs and results

**Run cases and results:**

- The VOLAR Model tree lists the run cases of the `.run` file beside the
  `.avl` file (or AVL's one default case).
- Click one to solve it with the `volar` program (from `VOLAR_CLI`, beside
  `volar-lsp`, or on `PATH`): the VOLAR Results panel opens beside the editor
  with the reference values, flight state, deflections and totals as AVL's
  FT listing prints them and the stability, control and design variable
  derivatives as its ST listing does. Derivatives by surface says what each
  surface and body adds to the main ones: how much of the fin's work the
  fuselage takes, for example. Where the run case has a speed, Stability also
  says how far each control turns for one g more in a pull-up, and where the
  maneuver point is.
  Where `CLtot` is more than 1 % off `CLff`, hover either for why.
- Saving the `.avl`, `.run` or `.mass` file, or an airfoil or body file it
  reads, re-runs the case shown (setting `volar.autoRun`, on by default); with
  section polars, saving `NAME.polars` or a polar file it names does too.
- Each table's **Copy** button copies it as tab-separated text (pastes into
  a spreadsheet as columns; a title or name such as `=1+1` or `"Wing`
  with an apostrophe before it, so that it stays text), **MD** copies it as a Markdown table, **Copy
  report** copies every table as one Markdown report (**Save report** writes
  it to a `.md` file), **Save JSON** saves the run's answer as
  `NAME-case-N.volar-solve.json` (checked against the solve schema, below;
  its derivatives and modes, when the run gave them, go beside it as
  `.volar-derivs.json` and `.volar-modes.json`), and **Export CSV** saves all
  tables in one CSV file.
- When the same case runs again (after a save, for example), each changed
  number shows its change since the run before; **Percent** (or
  **Absolute**) shows the same changes as percentages (or plain changes)
  without a re-run and keeps the choice in `volar.differences`; **Only
  changes** (then **All rows**) leaves out the rows that are the same in both
  runs, now and after later runs; **Clear differences** hides them, and
  **Pin** keeps comparing later runs with this one until **Unpin**.
- A report or CSV file saved (or a table copied) while differences show
  names what they are from (for example "Differences from run case 2") and
  holds them in a "change" column beside each column that changed.
- The filter box above the tables keeps the rows whose name or table title
  holds the typed text; a value condition such as `>0.5` or `<-1e-3` (alone
  or after a name, as in `cl >0.5`) keeps the rows with a number past it,
  and one written against a column's heading, such as `alpha>0.5` or `Cm<0`,
  tests that column only; several conditions (`alpha>0 alpha<1`) keep the
  rows that meet them all.
- Up and Down in the box recall the last 10 filters used, and the **Recent**
  list beside it holds them too (pick one to filter by it; Clear recent
  empties the list).
- **Pin** in that list keeps the filter in the box at the top, under Pinned,
  outside the limit of 10 and through Clear recent; Unpin lets it go, and
  Rename pin gives it a short name that the list shows in place of its text.

**Results in the tree:** a case that has run shows Forces, Derivatives,
Strips and Modes under it. Forces and Derivatives show their table in the
results panel; selecting a strip outlines it in the 3D view and marks its
row in the panel's strip tables (each surface's strips as AVL's FS listing
prints them, folded under a Strips table with each surface's CL; click a
heading or a surface's name to open its table; Open all and Fold all
act on all of them). Modes (or
**VOLAR: Show Modes**) runs the case again with its dynamic modes and adds an
eigenvalue table (name, eigenvalue, natural frequency, damping, period and
time to half or double amplitude, as `volar modes --table` prints them),
with each mode's shape folded under it (every state's magnitude and phase,
relative to the mode's largest angle).

**Critical Mach numbers:** for a case at a Mach number above 0, each surface's
strip table also has the strip's critical Mach number (`Mcr`, by Korn's
relation from its cl, thickness and sweep, as `volar solve --critical-mach`
gives it) and, in words, whether the flight Mach number is `past` it (wave
drag has begun) or `near` it (less than 0.05 below). The Strips table counts the strips past it per surface.
The `volar.technologyFactor` setting (0.87) sets Korn's technology factor, 0.95
for supercritical sections; the tables name a factor other than 0.87.

**Section polars:** with the `volar.sectionPolars` setting on, a model
`NAME.avl` that has a `NAME.polars` beside it (the airfoils' measured or
computed lift, drag and moment, as `volar solve --polars` reads them) runs
with them: its cases, trims, stability derivatives, modes, vortex forces, mesh
convergence and root locus plot. The results' and the plot's headings then name the file, and
a line above the results' tables lists the strips whose lift or Reynolds
number is outside their airfoil's table. When not every strip's drag comes
from a polar, the strip tables have a column `drag from`: `polar`, `CDCL` (the
strip's own line in the file) or `none`.

- **Lift and drag on the section polars:** the airplane's `CL`, `CDvis`, `CDind`,
  `Cm` and `CL/CD` with its strips on their polars, beside the lattice's, which
  knows no stall.
- **Stall margins:** a folded table for each surface puts its strips on their
  polars (`volar solve --decamber`): each one's lift there beside the
  lattice's, how far its angle is from its section's stall, and which strips
  are past it. Its caption counts them; a click on the strip it names, the one
  of the least margin, picks that row.
- A polar that ends past stall but before a strip's angle is carried on to 90
  degrees (`--extend-polars`); the caption says from which angle, and a column
  `made up` and the hatching in the 3D view which strips rest on that.
- Without them, a line under the Strips table says why: a polar that ends before
  its section stalls, or the force option `trailing-legs` or `body-velocity`.

**Force options:** the `volar.forceOptions` setting switches the force options
of AVL's `OPER` menu (its `O` menu) for every run: `trailing-legs` counts the
forces on the vortices' trailing legs, `no-profile-drag` leaves out the drag
of the file's `CDCL` lines (not with section polars) and `body-velocity` lets
the vortices see the bodies' velocity too. Solves, trims, stability
derivatives, modes, shear curves, vortex forces and the root locus plot take
them, and the headings name them; the mesh convergence doesn't.

**Textbook formulas:** a folded table under the Modes table has each mode by the
textbook's formula and how far that is from the mode, as `volar modes
--closed-forms` gives them. The phugoid's second line, `with lag`, counts the lag
of the angle of attack and the pitch rate too, and the Dutch roll's, `with roll`,
the airplane's roll.

**Derivative margins:** another folded table there says how far each force and
moment derivative of the case, its mass and each inertia (`Ixx`, `Iyy`, `Izz`) can
be off, alone, before a mode crosses neutral stability, and which mode, down to nothing and up to three times its value, the
nearest first, as `volar modes --margins` finds them.

**CG margin:** the line under the Modes table says how far aft the CG can move
before another mode turns unstable, and which, as `volar modes --cg-margin`
finds it.

## Results panel

The toolbar above the tables, left to right (each button shows only when it
applies):

- **Back to all cases**: the All cases table again, without running anything.
- **Copy report**: every table as one Markdown report on the clipboard.
- **Save report**: the same report saved to a `.md` file.
- **Save JSON**: the run's answer as `NAME-case-N.volar-solve.json` (with its
  derivatives and modes beside it), or the All cases table's runs as one
  `NAME-all-cases.volar-solve.json`, checked against the JSON schemas.
- **Open JSON**: the same answer in an editor (the saved file, or an unsaved
  one of that name); hover a field for what it is, its unit and its sign.
- **Save eigenvalue file**: after **VOLAR: Show Modes**, the case's modes as
  AVL's own file (`volar modes --eig`), which the root locus plot's **Overlay
  file...** reads.
- **Export CSV**: every table in one CSV file.
- **Trefftz plane**: AVL's Trefftz plane plot of the run.
- **Pin** (then **Unpin**): compare later runs of the case with this run
  (on a run, not on the All cases table).
- **Compare...**: each number's difference from another run case of the file,
  or from a run case of another `.avl` file in its folder; on the All cases
  table, from every case of another file.
- **Clear differences**: hide the differences.
- **Percent** (or **Absolute**): show the differences as percentages (or
  plain changes).
- **Only changes** (then **All rows**): leave out the rows that are the same
  in both runs. A row that only this run has stays.
- A click on a strip in the 3D view, or on a chart's dot, whose row the filter
  or **Only changes** hides shows that row until the next filter. Under the
  chart, a button for each charted strip whose row is hidden does the same.
- **Filter rows**: a row name or table title, or a bound on the numbers
  (`>0.5`, `alpha>0.5`); recent filters are in the list beside it.
- **?**: the keyboard shortcuts.

With the `volar.levels` setting (such as `A,IIL`), the Modes table adds a
**level** column (MIL-F-8785C, 1 to 3 or worse) and the short period's CAP.
A hover on a mode's row names the requirement its level was judged by, with
the roll's time constant, the spiral's time to double or the phugoid's
damping ratio, and the **Levels judged by** list under the table (click to open) holds them
all; the copies and reports end with the same list.

## Plots

**AVL's plots:** [docs/avl-plots.md](https://github.com/KAISHI0424/VOLAR/blob/main/docs/avl-plots.md) in the VOLAR repository lists every plot
and plot option of AVL, and where it is here.

**Trefftz plane plot:** **VOLAR: Show Trefftz Plane** (or the results panel's
**Trefftz plane** button) draws AVL's own plot of the run: the span loading
c cl / Cref, cl, cl normal to the strip and the induced angle `ai`, over y or
over z, or the wake seen from behind with each strip's loading as an arrow
(**Rear view**). The scales and the numbers above it are AVL's, and so is the sign of `ai`,
the opposite of the strip tables' (AVL's FS listing). A hover shows a
strip's values and outlines the strip in the results and in the 3D view (a
strip under the mouse there is marked here too), a click goes to it there, the strip clicked in any of the
three stays marked here until Escape, and the curves' buttons hide them. A note says when the file has changed since the
run. While the results panel compares the run with another run case or file (its
**Compare...** button) or with a pinned run, that run's curves are drawn thin behind
its own, and the heading names it.

![The Trefftz plane plot of the vanilla sample: loading, lift coefficients and induced angle over the span](https://raw.githubusercontent.com/KAISHI0424/VOLAR/main/docs/pictures/trefftz-plane.png)

This is `vanilla.avl` in case 1, with its scale for `ai` at the right. The wing's cl
stays near 1.3 out to three fifths of the half span and falls toward the tip.
The short curves in the middle are the tail's.

**Plot options:** **Surface numbers** names the curves, the limits boxes take
`auto` or a minimum and a maximum (and a step) such as `-4 6 2`, and **Save
plot** saves the plot with its numbers, as an SVG file or, by the file type, as
a PNG picture (the root locus plot too). In a narrow panel the plot comes first,
half of the panel high, and its limits, buttons and numbers follow it; the Bode
plot then has its decibels in the hover alone.

**Zoom:** drag a box over the Trefftz plane or root locus plot to zoom in on it
(AVL's `Z oom`): the box sets the limits boxes, on round numbers. Escape gives
up the box, and a double-click shows the whole plot again. On the frequency and
time response plots a box zooms every plot of the panel to its frequencies or
times, and its own plot to its values too. In the stall curve panel it sets the
limits boxes of the plot that it is dragged over, the lift's or the lower one's.
A saved picture is of what is shown.

**Notes on a plot:** press **Note**, click where the note goes and type it
(AVL's `A nnotate`). Drag a note to move it, double-click it to change it, and
click it and press Delete to take it off. Each view of a file keeps its own
notes while the panel is open, and a saved plot has them. The 3D view's **Note**
is the same: a note stays at its place on the screen when the model turns. A
note without room to its right is written to the left of its place. On the
Trefftz plane, root locus, stall and response plots a note keeps the values it was put
at when the limits change, and hides while they are off the plot.

**Root locus plot:** **VOLAR: Show Root Locus** (also in the Run cases menu)
draws AVL's root map: every run case's eigenvalues in the case's colour, with
the frequency in cycles at the right (not in a narrow panel, where the hover has it) and the cases' parameters above it. A
hover shows a mode's numbers and a click finds the mode in the results. Where
roots crowd, only the case numbers with room are drawn; a zoom shows the rest.
**Overlay file...** lays an eigenvalue file (AVL's `W`, `volar locus --eig`) over the plot, and
**Run again** finds the roots after an edit (a changed setting of the runs does by itself). While the results panel compares
the modes of two runs, a thin line joins each root to the same mode's in the
other run, a small circle.

**Take each case by itself** appears where a run case that can't be trimmed
keeps others from trimming, as in one session of AVL: pressed, the plot finds
every case's roots from a session of its own (`volar modes --fresh`). After
**VOLAR: Show Modes** the error above the tables has **Take this case by itself**.

**Its sweep box** draws the curves of one run case's modes over a range
(`FROM:TO:COUNT`) of its speed, its speed in level flight, its mass, its center
of gravity (the case trimmed again at each place), or the gain of a damper from
a state to a control, as `volar locus` works them out; a hover on a dot shows
its value and the name of the mode there.

**Plot under it** draws each mode's damping ratio, natural frequency or sigma
against the swept value (of a short period or Dutch roll that is two real
roots, the two as one motion's). Where a mode turns unstable or stable there is
a ring, and where an oscillation parts into two modes without a swing, or two
such modes join into one, a diamond; the heading says the values. With section polars
(`volar.sectionPolars`), **trim each speed** trims the case again at every
speed (`volar locus --trim-each`), without either. **Save eigenvalue file**
writes the curves' roots, or without a sweep every run case's, as AVL's own
file, to lay over another plot, and **Save CSV** the curves as a table, a row
per value and mode with its damping ratio and natural frequency.

**A washout filter:** in the sweep box of a damper, **washout** puts a filter of
that time constant (in seconds) into its loop, which lets a lasting rate
through, and **servo** the lag of a control that takes that long to follow. The
own modes of the two have open circles; where one of them is one oscillation with
a mode of the airplane, a dot lies in the circle.

**Levels along the sweep:** with the `volar.levels` setting, the lines above the
plot give each mode's MIL-F-8785C level and the values at which it changes, and a dot below Level 1 is marked: a
square at level 2, a triangle at level 3, a cross where it is worse. **Save CSV**
then has the level too.

**The gain a yaw damper needs:** AVL's sample `b737.avl` has a Dutch roll of
Level 2. This finds the rudder's gain on the yaw rate that makes it Level 1:

1. Set `volar.levels` to `A,III` (rapid maneuvers, a heavy airplane), open
   `b737.avl` and run **VOLAR: Show Root Locus**.
2. In **sweep** choose "damper's gain", in **with** `rudder` and in **on**
   "r (yaw rate)". Leave **washout (s)** and **servo (s)** empty and give
   **range** `0:-0.5:26`.
3. Read the line of the Dutch roll above the plot: it changes from level 2 to
   level 1 at a gain of -0.0444. The squares on its curve end there.
4. Put `0.5` into **servo (s)**, a rudder that follows half a second late. The
   curve now bends to a higher frequency and gains less damping, and Level 1
   takes a gain of -0.0934, twice as much.
5. In **plot under it** choose "damping ratio" to see the damping over the gain.

![The root locus of the b737 with a yaw damper, without a servo and with one of 0.5 seconds](https://raw.githubusercontent.com/KAISHI0424/VOLAR/main/docs/pictures/yaw-damper.png)

The same on the command line is in [docs/cli-recipes.md](https://github.com/KAISHI0424/VOLAR/blob/main/docs/cli-recipes.md) of the VOLAR
repository, "How strong must a yaw damper be?".

**Stall curve:** **VOLAR: Show Stall Curve** (also in a run case's menu) draws
the case's lift curve past stall, as `volar stall` works it out from the
airfoils' polars in the `NAME.polars` beside the model: CL against alpha, the
lattice's own CL dashed, a ring at the largest CL and a line where the first
strip stalls. The program's words above the plot name that strip. The
**angles** box takes the angles in the order solved, `0:20:41,20:0:41` for up
and back down; a hollow circle does not continue the angle before it. A model
without polars gets a line on how to add them and a **New polars file** button.
The force options of `volar.forceOptions` don't change this curve, and a line
says so when any is on. A change of `volar.sectionPolars` solves it again.

**under it** adds a second plot over the same angles: the roll damping `Clp` of
`volar stall --damping`, or the rolling moment `Cl_d` that a control gives per
degree, or the yawing moments of the same roll and controls, `Cnp` and `Cn_d`,
or both moments of a yaw rate, `Clr` and `Cnr`. The angles where `Clp` is above
zero, so that a roll drives itself, are shaded in both plots, and a dotted line
with words marks the angle from which a control picked rolls the other way than
below stall. A half airplane (`iYsym`) has neither, nor the next choice.

Every model has the pitching moment `Cm` about the run case's reference point:
where it rises with alpha past stall, the airplane pitches up. Two more are the
drag `CD`, that of the sections and of the wake together, and the glide `CL/CD`
it leaves, as `volar stall --induced-drag` works them out: the largest `CL/CD`,
with a ring and a label (with a mass, a gravity and a density also the speed to fly
it at and how fast the airplane sinks there), is how many meters the airplane glides per meter of
height (hover a state for how steep its path is, and which stays up longest), and past stall it falls fast. **look between the angles** finds it to
0.05 degrees. **other drag** counts what has no strips, such as a fuselage or a
landing gear: type its drag coefficient, `0.02`, or `CDo` for the run case's. While
it is empty, a state under `CL/CD` says which `CDo` of the run case is left out.
**sink rate of the glide** is how fast the airplane loses height at each angle, in the
units of the run case, with a ring at the least, where it stays up longest (**look between the angles** finds
that to 0.05 degrees too); hover a
state for the speed to fly there. Its scale ends at four times the least, for with
hardly any lift the airplane falls fast; type **lower limits** for more. It is `volar stall --speed-polar`'s and needs a mass
and a gravity in the run case or the mass file. **speed polar of the glide** draws the same
sink rate over the speed, as glider pilots read it: the dashed line from the origin touches
the curve at the best glide, and the sink rate goes up, not down.

**hold Cm at 0 with** draws a second curve: the lift with the control picked
turned at each angle until the pitching moment is zero, as `volar stall
--cm-zero` works it out. That is the lift the airplane can hold in steady flight,
and its largest value has a label of its own. **under it** then has the control's
deflections too. Type its **stops** in degrees, `-25` to `15`, and they are lines
in that plot, with a ring at the largest lift that it holds between them where
they take some of it. **center of gravity x** moves the point that the moment is
about: the foremost loading gives the least lift.

**a line for each angle of** draws more curves: the lift with the control picked
at each of the deflections typed beside it, `0,10,20` or `0:20:3`, as `volar
stall --control` works them out. The number at the end of a line is its angle,
and the words above the plot give each one's largest lift and where stall starts,
and with the drag or the glide drawn below also its best glide and least sink rate.
The drag, the glide, the sink rate, the speed polar, the pitching moment, the roll
damping and the steady roll of a dropped wing below get a line for each angle too.
They also say when the side file has no flap table for that control: its strips
then stall as the section as drawn does, and the largest lift is not the flapped
wing's.

**carry the polars on** goes past the last angle of polars that end past stall,
to a flat plate's lift and drag at 90 degrees, as `volar stall --extend-polars`
does. The dashed part of a curve rests on that: it shows what a deep stall looks
like, not its last percent. The lift may climb again there, as a flat plate's
does; its first peak, at the stall itself, then has a ring and a label too.
Where angles have no state because a strip is past the end of its polar, a button
under the words above the plot ticks this box.

**look between the angles** finds the largest lift in steps of 0.05 degrees about
where your angles have it, as `volar stall --refine` does, so that the number
hardly depends on their step. A dot in the ring marks it: it lies between the
states drawn, often a little above the line. The least lift of a wing that stalls
upside down gets one as well. With an elevator's stops the largest
lift within them has a dot too, there and in the plot of the deflections.

**each angle at its own speed** reads the airfoils' polars at the Reynolds and Mach numbers
of the speed that the airplane glides at with each angle, as `volar stall
--own-speed` does, instead of the run case's velocity: slow near the stall, fast at
a small lift. Hover a state for that speed. It matters for a side file with polars
at several Reynolds or Mach numbers, and needs a mass, a gravity and a density in the run
case or the mass file. Where the best glide is flown far from the run case's velocity
a warning says so, with a button that ticks the box.

**lift coefficient** answers at which angle the wing carries a given CL, as
`volar stall --at-cl` does: a full dot at that angle, before the stall, with thin
lines to it from both axes and its profile drag and moment beside it. The curve
with the elevator holding the moment gets its own. Where no angle solved carries
the lift, the words above the plot say why. Several, such as `0.4, 0.6, 0.8` for
several speeds, get a dot each and one label with their angles; the drag and the
moment of each stand above the plot. **speed** beside it takes the speeds
themselves, as `volar stall --at-speed` does: the lift coefficient is then that of
level flight, from the run case's or the mass file's mass, gravity and density.

![The stall curve of the test sample with the lift that its elevator can hold, and the elevator's deflections under it](https://raw.githubusercontent.com/KAISHI0424/VOLAR/main/docs/pictures/stall-curve.png)

Here the wing's polars allow a CL of 1.294, and with the elevator holding the
moment 1.221 is left. In the shaded angles a roll drives itself.

**dropped wing's roll** under it draws the roll rate p'b/2V that a wing dropped
into a stall settles at, as `volar stall --autorotation` works it out: with the
right wing down, and with the left as a choice of its own where that is not the
mirror image. The dashed line is the rate from which a roll drives itself; it is
also there where the search ended before a steady rate, and an angle where every
roll dies out has neither. The pale dots are the faster rates that a harder push
takes the wing to, and the hover text says which push. It also has the yawing
moment in the steady roll and says whether that turns the nose towards the
dropped wing, as a spin does, or away from it. A dotted line marks the angle
from which it keeps rolling at every angle given. This choice solves the angles again, which takes
longer.

Angles that go down past a stall upside down (`0:-28:15`, with polars that stall
at negative angles too) give the least lift a ring and a label as well, and the
angle from which on down the wing keeps rolling a dotted line of its own. Another
line marks where the first strip stalls so; on a tail that carries a download that
can come before the wing. Where the first angle is stalled already, the words at
the line say so.

**Frequency response:** **VOLAR: Show Frequency Response** (also in a run case's
menu) draws how the trimmed case answers a sine of a control or of a gust, as
`volar bode` works it out: each state's gain, with decibels at the right, over
its phase, both against the frequency. **of** picks the control or the gust,
**frequencies** takes numbers and ranges `FROM:TO:COUNT`, and a button per state
draws it or leaves it out; a state that the input does not move has a grey one.
A hover shows a point's numbers, and **Save CSV** writes every state's.

![The frequency response of the Bubble Dancer to its elevator: gain and phase of the speed and the pitch rate](https://raw.githubusercontent.com/KAISHI0424/VOLAR/main/docs/pictures/frequency-response.png)

Both the speed `u` and the pitch rate `q` of `bd.avl` answer most near 1.1 rad/s,
the phugoid's own frequency, where their phases fall by 140 to 180 degrees.
Above it the speed soon stops following the elevator; the pitch rate does up to
about 10 rad/s.

**A damper's margins:** with a **gain** in the frequency response's boxes, a
damper moves the control by minus the gain times the state picked, with a
**washout** filter and a **servo** that lags if those boxes have time constants. The lines above the plot
say whether the airplane is stable with it and give the gain and phase margins,
as `volar bode --loop` finds them over the plot's frequencies.

**Time response:** **VOLAR: Show Time Response** (also in a run case's menu)
draws how the trimmed case moves after a step of a control or in a gust, as
`volar response` works it out: what moves on top, then each state against the
time. **size** is the deflection in degrees or the gust's speed, a time in
**doublet** turns the step back after it and ends it after as long again, and
**time** is the last time. The states' buttons, the hover and the saved files
are as in the frequency response.

**With a damper:** a **gain** in the time response's boxes puts a damper to
work, whose control moves by minus the gain times the state picked, with a
**washout** filter and a **servo** that lags if those boxes have time constants. The plots then have the
response with it, a thin line without it, and how far it turns its control, as
`volar response --damper` has them.

**Mode animation:** the **Animate** button beside a mode in the results' Modes
table, or in the root locus plot after a click on a root, moves the model in
the 3D view as that mode does, as the `X` of AVL's MODE menu does. The dashed
outline is the airplane in the run case's steady motion, and the numbers are
AVL's: frequency, damping ratio, time, phase, position, angles, speed, alpha
and beta.

**Its bar** plays, pauses, steps and restarts the motion, and changes its
speed (at first a period takes 2 seconds; 1x is real time), size and sign.
With **Follow** off the camera stands still and the airplane flies past.
**Save frames** writes one period as numbered PNG files, 20 for each second at
the speed shown (at most 200), for a video or a report, and beside them an
animated PNG (`...-animated.png`), which a browser or a slide plays over and
over. **Stop** puts the model back at rest.

## The 3D view after a run

**Coloured 3D view:** after a run, the 3D view of the same file colours each
panel by its strip's lift coefficient (Strip cl; or, picked beside the view
buttons, Strip cl (normal), Strip c cl / Cref, Delta Cp, Cp upper side, Cp lower
side, Cp side seen, M - Mcr or Angle past stall), with a colour
scale (the box beside the view buttons sets its range: `auto`, `symmetric`
about zero, or a min and max such as `0 1.5`); the triad in
the lower-left corner shows the axes, and Front, Top, Side and Iso set the
camera (keys 1 to 4; 0 frames the whole model, as a double-click does, and a
view button keeps it framed until you zoom or move). The
arrow keys orbit the camera by 15 degrees (5 with Shift), and + and - zoom.
In a panel narrower than 480 pixels the view buttons, Save PNG and the like
are in the **More** menu, so that the drawing keeps its room.

![The 3D view of the Bubble Dancer after a run: each panel in the colour of its strip's lift coefficient, with the colour scale](https://raw.githubusercontent.com/KAISHI0424/VOLAR/main/docs/pictures/3d-view.png)

Should the graphics card refuse a part of the drawing, the line above it says so and why;
after a reset of the card (or a laptop's sleep) the view draws itself again. A picture saved
or copied without that part comes with a warning, and none is made while the whole drawing is gone.

**Colours of a comparison:** while the results panel compares the run with
another, the 3D view's **Change** button colours by the difference instead,
red for more and blue for less than the other run had, and a hover names it.
Surfaces are matched by name; one that the other run
doesn't have with the same strips is grey, and a line under the scale names it.

**Show menu:** the 3D view's **Show** button adds the items of AVL's geometry
plot: chord lines, bound and trailing vortex legs, camber lines, control
points, normal vectors, the loading as arrows (after a run, the bodies' too),
the bodies' source lines, the axes with the reference point and the numbers of surfaces, strips, vortices and bodies as AVL
counts them (those behind a surface are hidden). After a run, orange camber
lines and normals are those with the controls deflected. The boxes under the
normal vectors, the loading and the off-body flow stretch their arrows: 1 is
AVL's length.

**Vortex forces** in that menu is VOLAR's own: after a run, the whole force on
each vortex as an arrow, so also its pull along the chord (the leading edge's
suction) and across the span, which the loading leaves out. They are what
`volar solve --elements=force` gives, from a solve of their own when ticked. At
scale 1 an arrow is as long as the loading's when the force is the dynamic
pressure times the mean panel area, so a larger panel's is longer.

Its **View** part has the camera's azimuth and elevation as AVL's `V` takes
them (`-45 20`, AVL's first view and the Iso button's), and **Perspective**,
off as in AVL's plot. The last part hides single surfaces and bodies (AVL's
`S`), as the eye button of a surface or body in the VOLAR Model tree does, there
with its image.

**Save PNG** in the 3D view's toolbar saves the view with its numbers and
colour scale as a picture, twice the size it has on the screen; **Copy
picture** beside it puts the same picture on the clipboard, to paste into a
slide or a message (the plots have it too). Under the
colour scale stands the run case the colours are from, and a note when the
file has changed since that run. The airplane is fitted into the room beside the
scale; in a panel narrower than about 415 pixels the scale lies under it instead.

**Off-body flow:** ticked in the Show menu after a run, it draws the flow's
velocity at points off the model, as the `P` of AVL's `OB` menu does; hovering
a point gives its speed, angles and Cp. The points start as a grid behind the
model. The box under it takes others, apart by `;`: `X,Y,Z` for one point,
`X,Y,Z:X,Y,Z:N` for a line of N, `P1:P2:P3:P4:N:M` for a grid with these corners,
or a file with x y z on each line (`volar survey` takes the same).

**M - Mcr:** how far the flight Mach number is above each strip's critical
Mach number, for a case at a Mach number above 0: red strips are past it (wave
drag has begun), white is at it and blue below. The `auto` range reaches as far
either way as the strip furthest past it, at least 0.05. No strip is grey: each
strip of a solved model has a critical Mach number.

**Angle past stall:** with the section polars on, how many degrees each strip's
angle is past its section's stall angle: red strips are stalled, white is at
the largest lift and blue below it, grey has no polar. The `auto` range reaches
as far either way as the strip furthest past it, at least 2 degrees. The label
of the strip under the mouse adds its stall margin, with the sign it has in the
results panel, and says when its polar is made up at that angle.

**Delta Cp:**

- Delta Cp is AVL's DCP, the pressure difference across the surface at each
  panel's vortex (the loading: positive where the panel lifts, as AVL's FE
  listing prints it).
- Picked as the 3D view's quantity, it colours each panel by its own
  vortex's value, blue-white-red over a range symmetric about zero (white is
  no loading); hovering a panel names its strip and vortex (from 1 at the
  leading edge).
- Cp upper side and Cp lower side colour each panel by the pressure on that
  side of the real airfoil, as `volar pressures` and AVL's CPOM give it: blue
  is suction, red pressure. Panels without a number, on a strip whose section
  takes a leftover outline, stay grey, and the colour scale says so. Cp side
  seen shows of the two the side that you look at, so a turn of the view to
  below the wing shows its lower side; hovering a panel names it.
- The results panel lists each surface's Delta Cp as a folded table (a row
  per strip, a column per vortex); a click on one of its rows outlines that
  strip in the 3D view, and a click on a panel while Delta Cp is shown
  scrolls to its row.
- A row click also charts that strip's Delta Cp against x/c under the table
  (up to 4 strips, one colour each; **Copy data** copies the numbers,
  **Flip** draws Delta Cp negative up, **Both sides** draws the pressures of
  the strip's upper side and, dashed, its lower side instead, suction up as
  airfoil plots have it, **Save chart** writes the chart as an
  SVG or PNG file in the panel's colours, **Copy picture** and **Copy SVG** put
  it on the clipboard, Escape clears the chart, which otherwise stays when the
  case runs again or is compared), and a click on a chart's dot opens
  its strip's row and outlines the strip. The mouse on a dot marks its cell in
  the table and outlines its panel in the 3D view.

## Sweep files

A file named `*.sweep.toml` holds a sweep for `volar sweep`: a model, the
parameters that change and the outputs to write.

- **VOLAR: New Sweep File** (on an `.avl` file) writes a starter
  `NAME.sweep.toml` beside it (an alpha sweep whose results go to
  `NAME.csv`; never over an existing file)
  and opens it here. When a run case trims alpha to a lift coefficient, it
  asks first: that alpha sweep, or the trimmed drag polar of that case.
- The VOLAR Model tree's **Sweeps** node lists the sweep files beside the
  `.avl` file that sweep it; a file's tooltip names what the sweep uses: its
  mass and run files, the run case, the section polars, the levels and how the
  mode columns are built.
- Click the tree button at the top right (or run **VOLAR: Open Sweep Editor**,
  or use **Open With...**) to edit the file as a form, the
  [sweep editor](#sweep-editor). The rest of this section is about the file as text.

**Marks and quick fixes:**

- **Make all N sure fixes**, beside a mark's own quick fix, does it for every mark
  that has one right answer, and leaves the choices. It is VS Code's **Fix All**
  too: `"editor.codeActionsOnSave": { "source.fixAll": "explicit" }` in the settings
  does it on every save. `.polars` files have it as well.
- The text editor also marks, each on its line, what `volar sweep` would
  refuse: an output column or sensitivity it does not know, a parameter
  path the model does not have, more points than max_points, and a derived
  expression that divides by zero at a point (Run sweep stays off and the
  Sweeps tree shows a warning for that one), and, as a warning, a Mach
  value outside 0 <= Mach < 1 with the points that take it (also shown
  under that parameter in the form); an unknown column's or
  parameter's quick fix offers the nearest known names (first the one the
  message means, whatever its case or everyday word), and the Mach
  warning's removes those values from a `values` list. In the sweep editor a
  "Use NAME" button beside such a name takes the only near one.
- Every refused parameter and `[[derived]]` table is marked at once, each with
  its own fix, and a misspelt key or table name gets a quick fix to the nearest
  one the file accepts. A model, mass or run name whose file doesn't read gets a
  quick fix to the nearest names of that kind of file.
- A `rate_terms = true` that finds no wake lag in the model gets a note (in the
  sweep editor under "Rate terms", with a "Fill Lag pairs" button), and a quick
  fix that adds the `lag_pairs` naming the surfaces that lag; a `lag` without
  `rate_terms = true` gets quick fixes that write it or remove the lag, a `lag`
  beside `lag_pairs` ones that remove either, and an `hq_category` or `hq_class`
  alone one that writes the other for each value it takes.
- A base run case with no line for a value that the model gives, such as `X_cg`,
  gets a note (in the sweep editor under "Run case", in the Sweeps view in the
  file's tooltip): AVL takes 0 there. The note's quick fix writes those lines
  into the run file, for you to save.
- A `fast = true` that changes nothing, because every point is solved exactly,
  gets a note and a quick fix that removes it, and so does an `extend_polars = true`
  that carries nothing on or that no column reads.
- A `mass` or `run` name that is not the model's own file, while that one exists
  beside it, gets a note saying which one `volar sweep` reads.

**Completion:**

- Inside a parameter's `path = "..."`, completion offers every name it may take
  (run-case values, the model's controls, design variables and model paths),
  each with what it sets; a `[[derived]]` path and an `[output]` sensitivities
  item offer the model paths, and a columns item the known columns, whose
  meaning hovering an item also shows.
- A header value that the base run case has its own of, such as `Xref`, is
  offered nowhere: sweep the run case's `X_cg` instead (a quick fix writes it,
  and one takes such a value out of the sensitivities).
- A parameter's `path` also offers the trim targets the base run case uses
  (`CL`, `CY`, `Cl`, `Cm`, `Cn`): sweeping one trims each point to that value.
- At the start of a line, completion offers the table's keys it doesn't hold
  yet, and inside `sampling = "`, `hq_category = "` and `hq_class = "` the names
  they take, each with its meaning. Inside `lag = "`, completion offers the two
  ways `volar modes --lag` takes the wake lag.
- Inside `model = "`, `mass = "` and `run = "`, completion offers the files of
  that kind in the sweep file's folder and the folders just below it, with the
  model's own mass and run files first. Inside `csv = "`, completion offers the
  sweep file's own name with `.csv`, then the CSV files beside it.

**Hovers and links:**

- Hovering a Mach
  parameter's `values` line names the subsonic range and the values
  outside it; hovering an alpha, beta, pb2V, qc2V or rb2V parameter's
  `values` (or `start`) line gives its meaning, unit and smallest and
  largest value, and so does hovering a CDo parameter's (naming a negative
  CDo) or a control's or design variable's of the model.
- Hovering a key or a table header says what it sets or holds, or what the value
  beside it means. Hovering an `hq_category` or `hq_class` value shows what that
  MIL-F-8785C category or class covers, and hovering a `sampling` value what
  that sampling does. Hovering a `samples`, `seed`, `max_points` or `fast` value
  says what it does in this sweep, and hovering the `case` number names that run
  case's title; completion after `case =` lists the run cases. Each names the
  variables the case trims, as the form's title line does for the base case.
- Also, hovering a parameter path the base case trims says the sweep sets it
  directly at each point, dropping that trim, and the Problems view lists it as
  information. The form notes the same under that parameter's path, the Sweeps
  view's tooltip lists it, and `volar sweep --dry-run` prints it as a note.
- Hovering a model name shows the model's title and its surfaces and bodies, a
  mass name its units and items, and a run name its run cases. Hovering the
  `[output]` CSV name shows how many rows it holds, or that the sweep has not
  written it yet.
- The Outline view lists the file's tables, each parameter and derived value by
  its path; each table folds, and the model, mass, run and CSV names open their
  files with Ctrl+click; the link's tooltip says what the file holds, as the
  hover does.

**Hints in the lines:**

- Hints after the `[sweep]` header and each `[[parameter]]` header count the
  sweep's points and the parameter's values; their tooltips show how the points
  come about and the first values. A `[[derived]]` header shows its value at the
  sweep's first point, and its tooltip the range over all points.
- The `case = N` line shows that run case's title when the run file has it, and
  the `model` line the model's title when it reads. The `mass` and `run` lines
  count the mass items and run cases of the file they name, and the `[output]`
  `csv` line the rows of a written file.
- Hints and error marks follow changes to the model, mass and run files on disk,
  also for a sweep file or its model outside the workspace; so do the sweep
  editor form and the VOLAR Model tree's Sweeps node. Error marks in `.avl`
  files follow their airfoil and body files (`.dat`) on disk the same way, and
  those in `.polars` files their polar tables.

## Sweep editor

The form for a `*.sweep.toml` file: model files, sampling, one group per parameter
(a list, a count, a step or bounds), derived values and outputs. The path field suggests
the run-case names and the model's controls and paths, and notes a name the model does
not have; the columns and sensitivities fields suggest names as you type, those about
one surface once `Cma`, `downwash(` or `bending(` (a wing root's moment) is typed, and the run case field the run file's
cases.

- Each change is written to the file as the edit you would make by hand, so
  comments stay and Undo works. A value the sweep parser refuses shows its
  message above the form and, for a parameter or derived value, under its
  field until you edit the field again.
- A line under the model files says what the sweep reads, with the mass and
  run files it takes from beside the model and the run case.
- A form that is on show opens again under the new name when its file or
  folder is renamed in VS Code.

Its buttons:

- **...** beside a file field picks the file and writes its name relative to the
  sweep file; **Open** opens it (an empty mass or run field opens the file
  `volar sweep` reads by default). A name that leaves the sweep file's folder gets
  a grey hint under its field.
- **↑** moves a parameter up; **✕** removes it; **Add parameter** adds one.
- **Paste parameters** replaces the parameters with `[[parameter]]` tables
  from the clipboard (sampling becomes `zip`).
- **Run sweep** runs `volar sweep` in a terminal (trusted folders only; it is off
  while a named file is missing or the sweep has more points than max_points);
  beside it the form says how many points the sweep runs.
- **Preview points** lists the first 20 points under the form; its **Copy**
  copies them as tab-separated text, its **MD** as a Markdown table (as the
  results and the summary do).
- **Show results** shows the written CSV as a line plot of one output against
  one parameter (a line for each set of the other parameters' values; pick
  both above the plot) and a table that sorts by any column (click its
  name: up, down, the file's order). The **range** row under it gives each
  column's lowest and highest number, and a click there marks their rows (▼ and
  ▲) and their dots in the plot. The filter box keeps the rows whose numbers fit
  (`CL > 0.5`, `Mach = 0.3`, `row <= 10`, several with spaces between), or whose
  error holds a word (`error` for every failed row): the table, the plot, the range and the
  copies then have these alone. A dot or a row number opens that row of
  the CSV, and with Ctrl (Cmd on a Mac) the airplane model of that point, in an
  unsaved editor beside the sweep's own model, ready for the 3D view. **Copy** copies the table, **Save plot** saves the plot as an SVG
  or PNG file, **Copy picture** puts it on the clipboard, and **Note** puts a note on it (as on the plots above). **Run sweep** shows them too, and both redraw when a run writes the
  CSV, or when the sweep file names another one.
- **Compare...**, beside **Copy**, picks the CSV of another sweep with the same
  parameters, such as a copied model's: the table and the plot then show this
  sweep's numbers minus that one's, and follow both files; above them stands each
  output's largest change and its row, as `volar compare` prints them. The box **both
  sweeps' lines** plots the two side by side instead, the other one dashed.
  **Save CSV** writes the differences to a file, as `volar compare --output` does.
  **Stop comparing** shows this sweep's own numbers again.
- **Show summary** reads the written CSV (`volar sweep --summary`): **Copy**
  copies the table, **Open CSV** opens the file, and when points failed,
  **Rerun failed** writes a sweep file of the failed points (or reruns them
  in place), **Copy failed** copies the CSV's header and failed lines, and
  **Copy as parameters** copies the failed points as `[[parameter]]` tables.
  The caption's row numbers open those rows of the CSV (with Ctrl or Cmd, the
  point's model, as in the results), and a rerun's notice
  has a **Show rows** button for the rows still failing.
- **Find**, under the summary, tells where an output reaches a value you type,
  as `volar sweep --first --between`: "CL reaches 0.5 at alpha = 4.2, between
  rows 3 and 4", on a straight line between the two rows (for `stall_margin` through the last
  two rows before the stall, where it drops, as the plot draws it). With more than one
  parameter, pick the one to answer **for each** value of. **Open row** opens
  the CSV at the row found. The plot of **Show results** marks the places when it
  shows that output against that parameter: a dashed line at the value and a
  ringed dot on each line.
- **Find**, on the line after that, tells which row has an output's least or
  greatest value, as `volar sweep --best`: "at Mach = 0.3, CDff is least at
  alpha = 1, in row 4: 0.0052", again **for each** value of a parameter if you
  like, and with **Open row**. The plot has a larger ring at each point found
  when it shows that output, and a dashed one where the parabola through that
  row and the two beside it turns (`volar sweep --best --between`).
  While a filter such as `Mach = 0.3` is in the box over the results, both
  lines answer for the rows that it keeps (`--where`).
- **Sensitivities** lists the dimensions of the model (chords, positions, twists
  and the like) that an output changes most with, and by how much it and the
  other outputs change for one percent more of each. Picking another output
  sorts them again at once; name some model paths, or `all`, to ask for those.
  **Copy** and **MD** copy every row, with the derivatives themselves.
  With **also at twice the mesh** it solves a mesh of twice the vortex counts
  too and writes a number that changes by more than a tenth as the first, an
  arrow and the second: it is the mesh's more than the airplane's. A line above
  the table counts those numbers, and the ones that change sign.
  **Sweep this** adds one as a parameter, one percent either way. A line says
  so when the sweep file's model, run case or section polars changed since, or
  one of those files did: the numbers are the earlier one's until you press
  **Find**. Above the summary and the results a line says so too when a file was
  saved after the CSV was written. It solves the
  run case again for every path (`volar sweep --sensitivities`), as the form
  stands, saved or not: seconds for a small model, many minutes for one with
  hundreds of dimensions, and **Cancel** ends it.

![The sweep results' plot of the Supra sailplane's span efficiency against the lift coefficient, a line for each flap setting](https://raw.githubusercontent.com/KAISHI0424/VOLAR/main/docs/pictures/flap-polars.png)

That is **Show results** after the sweep "Trimmed drag polars" of
[docs/cli-recipes.md](https://github.com/KAISHI0424/VOLAR/blob/main/docs/cli-recipes.md) in the VOLAR repository, with `e` picked against
`target(CL)`. A lowered flap spoils the Supra's span efficiency at low lift (0.711
at a CL of 0.2 with 6 degrees) and costs next to nothing at a CL of 1.

A run case the run file does not have gets a note under **Run case** in
the words of `volar sweep` and of the text editor's error on the `case`
line, such as "run case 9: does not exist (7 read)".

**Load factor** (T3960) flies every point of the sweep in the same pull-up,
such as 2.5 for 2.5 g. Its note says what the run case lacks for it, and the
parameters no longer offer the angle of attack, the pitch rate and the lift
coefficient, which it sets.

### Field hints

The line under each field while it has no note (T1981):

| Field | Hint |
|---|---|
| Model (.avl) | the .avl file, a name relative to the sweep file's folder |
| Mass file | the mass file, relative to the sweep file's folder; empty: the model's companion .mass file |
| Run file | the run file, relative to the sweep file's folder; empty: the model's companion .run file |
| Section polars | the side file that names each section's polar, relative to the sweep file's folder: every point is trimmed with their drag and moments, as volar trim --polars; empty: the model's own profile drag |
| Mach 0 polars | yes when the polars were measured at Mach 0: they are read with the Karman-Tsien rule, as --karman-tsien (default no) |
| Wave drag factor | add Lock's wave drag with this technology factor, as --wave-drag: 0.87 for a conventional section, 0.95 for a supercritical one; empty: none |
| Carry polars on past stall | yes to carry the polars that end past stall on to 90 degrees for the columns stall_margin, stalled_strips and made_up_strips, as volar trim --extend-polars; their rows out there are made up (default no: NaN where a polar ends too early) |
| Run case | the base run case of the run file, from 1 (default 1) |
| Load factor | fly every point in a pull-up with the lift at this many times the weight, such as 2.5, wings level at the run case's speed, as volar trim --load-factor; empty: the run case's own trim |
| Sampling | factorial: every combination; zip: the k-th values together; lhs: a Latin hypercube of samples points |
| Samples | points of the Latin hypercube, at least 1 |
| Seed | the random seed: the same seed gives the same points on every system |
| Most points | refuse the sweep when it has more points than this |
| Fast path | reuse one setup for every state: totals equal a fresh solve to round-off, much faster |
| Parameter N | a run-case variable (alpha, beta, pb2V, qc2V, rb2V, Mach, CDo, X_cg, Y_cg, Z_cg), a control, a design variable, a trim target of the base run case (such as CL) or a model path |
| Values | list (values): the values as listed; count (start, stop, count): evenly spaced, both ends included; step (start, stop, step): from start while not past stop; bounds (start, stop): a range for lhs sampling |
| Derived N | a model path set at each point from the expression (its CSV column comes after the parameters') |
| Expression | numbers, the sweep's parameter paths, + - * /, unary minus and parentheses |
| Columns | a mode column (such as short_period.zeta) needs a mass file (the system's mass and inertia) |
| Sensitivities | model paths: adds a d(COLUMN)/d(PATH) column per path and output column |
| Steps | one step per path, in the paths' order and units; empty: 0.0001 times the value, at least 0.0001 |
| Tolerance | halve the steps until every error bound is within this fraction of its output, such as 1e-5; adds an error(PATH) column per path; empty: one step, no bounds |
| Levels for | MIL-F-8785C category and class for the level columns (sp_level, dutch_roll_level, phugoid_level, roll_level, spiral_level, roll_spiral_level), such as A,IIL; they hold the mode's level 1, 2 or 3, and 4 for worse than Level 3 |
| Approximate modes | the mode columns by Etkin's approximate expressions, as volar modes --approximate (default no) |
| Rate terms | the alpha-dot and beta-dot terms in the mode columns' system, as volar modes --rate-terms (default no) |
| Wake lag | how the rate terms take the wake lag: x, along the x axis (the default), or along the freestream |
| Lag pairs | the surfaces that lag, as upstream:downstream names such as Wing:Stab, Wing:Fin; empty: every surface behind one of another COMPONENT |
| Technology factor | Korn's technology factor for the past_mcr column: 0.87 (the default) for a conventional section, 0.95 for a supercritical one; a larger factor raises every strip's critical Mach number |
| CSV file | where volar sweep writes the CSV, beside the sweep file; empty: standard output unless --output names one |

## What the commands do, and settings

**Commands:**

- The Commands table below says where each command is (the editor's title
  bar has the play button; the rest are under `...`).
- Run Sweep, Check Sweep File, Write Sweep Models... and Export STL start the `volar` program in a terminal
  (trusted folders only).
- The terminal uses the `volar` program Run Case uses, found through
  `volar.cliPath`, `VOLAR_CLI` or beside the server (its file must be called
  `volar`), else the one on `PATH`.
- Write Sweep Models... writes each geometry of a sweep's points as an `.avl`
  file into a folder you pick, with the files it needs, so that AVL opens it.
  It then opens `models.csv`, which says which point has which model.
- File names are quoted for the terminal's own shell (sh, bash, zsh, fish,
  PowerShell or cmd), so a folder with spaces, `$`, `&` or accents in its
  name works.
- Export STL leaves out surfaces that have no airfoil, such as flat tails,
  unless `volar.stlFlatThickness` gives them a thickness. A hover on such a
  surface in the VOLAR Model tree says which of the two it will do.
- When Export STL is done, a message names the file, with a **Show in
  Folder** button. It also names what a CFD mesher would stumble over: the
  surfaces that were left out, the solids that overlap and the thickness of
  the thinnest wing section. With solids that overlap, **About Overlaps** opens
  [the page on what a mesher does with them](https://github.com/KAISHI0424/VOLAR/blob/main/docs/stl-export.md#solids-that-cross).
  When Run Sweep is done, a message has the number of
  points solved and failed, with an **Open CSV** button. A sweep whose CSV
  exists already asks before it replaces the file. Export STL replaces an
  existing file without asking, and its message says so. When Check Sweep
  File is done, a message says if the file has errors; its terminal has them,
  and any warnings. A run that fails gives its exit code. These messages need
  the terminal's shell integration, which VS Code sets up by itself for bash,
  zsh, fish and PowerShell.
- **VOLAR: Copy Failed Points as Parameters** (a sweep file's palette entry
  and its Sweeps item's menu) puts the failed points of the sweep's CSV on
  the clipboard as `[[parameter]]` tables to paste into a sweep file.
- **VOLAR: Rerun Failed Sweep Points** (also on such an item's menu) asks, as
  the editor's Rerun failed does, whether to complete the CSV or write a
  sweep file of the failed points.
- Trim asks what sets the lift (a lift coefficient to trim alpha to, a
  velocity for level flight, a load factor for a pull-up such as 2 g at the
  run case's speed, or the run case's own constraints, which it can fly with
  the center of gravity at another place: an x, or a static margin such as
  `10 %`, which the trim finds the place for), then which
  controls to trim to zero Cm, Cl or Cn, and whether to add the trimmed
  modes (a pull-up has none: it is no steady flight). It shows the trimmed
  answer, its derivatives and (when asked) its modes table in the results
  panel, whose heading names the targets ("... (trimmed to CL 0.5)").
- When the case has run, a CL whose alpha (from that run's CL and CLa) would
  be past 20 degrees gets a warning under the box; the trim still runs.
- A velocity gets the same warning for its level-flight CL (the case's own
  CL scaled by the square of its velocity over the one typed), and a load
  factor for so many times the case's own CL.
- A run case's right-click menu also has **VOLAR: Trim to This CL...**, which
  asks for the CL starting from the case's own target.
- **VOLAR: Compare with Case...** (also the results panel's Compare...
  button) runs another case of the same file, or a case of another `.avl`
  file of the folder (two versions of an airplane; one without a `.run` file
  flies the shown file's case, with its `.mass` file), in the background
  (trimmed to the same targets when the shown run is trimmed) and shows each
  number's difference from it. A line under the heading says while the other
  case is being solved, or why it gave nothing to compare with; Clear
  differences removes both. A mode compares with the same mode, wherever it stands in the
  table, and one whose name changed says which it was. The charts under the
  tables and the Trefftz plane plot draw the other case's curve thin behind
  the run's own, and the 3D view's **Change** button colours by the difference.
- **VOLAR: Compare Saved Results** (also in the Explorer's menu of a
  `NAME.volar-solve.json` file) does the same for two answers that **Save
  JSON** or `volar solve --json` wrote: select both and right-click the one to
  show. With one selected it asks for the other. Nothing is solved, so it also
  works for a model that has changed since. Of files with several run cases it
  compares the two of one number.
- Two files' surfaces compare by name, and their strips one by one when both
  have as many (a line under the table says so when they don't). A line under
  the Strips table names the surfaces that only the other file has. Saving
  either file compares again.

**Run All Cases:**

- **Run All Cases** runs each case in turn (also on the Run cases node).
- The results panel shows an "All cases" table, filled in as the cases run,
  with each case's alpha, CL, CD, Cm and e (the `volar.allCasesColumns`
  setting picks others: beta, Mach, rates, CDind, CDvis, Cl, Cn, Xnp,
  static and maneuver margins, the elevator for one g more, spiral, the strips past their critical Mach number, ...; the table's **Columns...** button picks them in a list and
  redraws the table), or its failure. A last row, "range", gives the lowest
  and highest of each number over the solved cases; a hover on one names the
  cases they come from, and a click marks their rows (▼ at the lowest
  numbers, ▲ at the highest).
- With section polars on, the last two columns are how many strips stall and
  the least margin in degrees, so the case nearest to stall stands out (and
  **Columns...** has `CL polars`, `CD polars`, `Cm polars` and `CL/CD polars`,
  the stalled wing's);
  a click on a least margin (or Tab to it and Enter) shows that case and picks
  the strip that has it.
- A click on a row runs that case again and shows its full results, with a
  **Back to all cases** button that shows the table again, without running
  anything, with the case just viewed picked.
- A click on a column heading sorts the table by that column, high to low
  and then low to high, failed cases last.
- The sort stays after a redraw or a reload, and Copy, Export CSV and the
  report keep the sorted order.
- **Run Failed Cases** runs again only the cases that failed in the last Run
  All Cases and keeps the other rows.
- **Compare...** on this table runs every case of another `.avl` file of the
  folder and shows each number's change from the case of the same number there.
  Beside a title stands what no number says: that the case failed there, or
  has another title. Running all cases again compares again.

**Settings:**

| Setting | Default | What it does |
| --- | --- | --- |
| `volar.serverPath` | `""` | the `volar-lsp` server; empty: the bundled copy |
| `volar.cliPath` | `""` | the `volar` program that runs cases; empty: `VOLAR_CLI`, beside the server, or on `PATH` |
| `volar.autoRun` | `true` | re-run the case shown when its files are saved |
| `volar.defaultRunCase` | `0` | the case Run Case runs without asking (0 asks) |
| `volar.colourMap` | `"rainbow"` | the 3D view's colours after a run (`rainbow` or `blue-white-red`) |
| `volar.numberFormat` | `"avl"` | the results panel's numbers (AVL's decimals or 6 significant digits, round-off as 0) |
| `volar.differences` | `"absolute"` | a change from another run as a difference or in percent |
| `volar.allCasesColumns` | `["alpha", "CL", "CD", "Cm", "e"]` | the All cases table's numbers, in order |
| `volar.conditionNumbers` | `false` | the Modes table adds each eigenvalue's condition number |
| `volar.startValueHints` | `false` | in a `.run` file, AVL's starting value after each parameter that differs from it (`start 0`) |
| `volar.stlFlatThickness` | `0` | Export STL gives flat surfaces this thickness, a fraction of the chord (0 leaves them out) |
| `volar.technologyFactor` | `0.87` | Korn's technology factor for the strips' critical Mach numbers, from the next run on (0.95 for supercritical sections) |
| `volar.sectionPolars` | `false` | a model `NAME.avl` with a `NAME.polars` beside it runs with those section polars, from the next run on |
| `volar.forceOptions` | `[]` | AVL's force options for runs, trims, derivatives and modes, from the next run on: any of `trailing-legs`, `no-profile-drag`, `body-velocity` |
| `volar.levels` | `""` | a MIL-F-8785C category and class such as `A,IIL`: the Modes table adds each mode's level and the short period's CAP, and the root locus plot marks the levels along a sweep |

The results and 3D panels come back after a reload, with their tables,
camera, selection and colours; the results panel then runs its case (or the
cases of its All cases table) again, so that its buttons and its comparison
with another run case work as before (its tables stay as they were when the
run fails). The gear button on the VOLAR Model tree (or **VOLAR:
Open Settings**) opens the settings in the Settings editor.

**Restricted Mode:** the extension also works in folders you have not
trusted, because it only reads AVL files. The one difference: a folder's own
`volar.serverPath` setting is ignored until you trust the folder (your user
setting still applies), so an untrusted folder cannot make VS Code run a
program of its choosing.

**JSON outputs:** a file named `NAME.volar-COMMAND.json` (for example
`b737.volar-solve.json` from `volar solve b737.avl --json`, or
`out.volar-sweep-summary.json` from `volar sweep --summary out.csv --json`)
is checked against that command's JSON schema from `docs/schema`, with
hovers and completion from it.

## Commands

Where each command is: the command palette, the editor's title bar, the
VOLAR Model tree's title bar, and the right-click menu of a tree item.
**Duplicate Model...** is in the Explorer's menu of an `.avl` file too (see
[Files of a model](#files-of-a-model)), and **Compare Saved Results** in that
of a `.volar-solve.json` file.

| Command | Palette | Editor title | Tree title | Tree item menu |
| --- | --- | --- | --- | --- |
| **VOLAR: Show Version** | yes |  |  |  |
| **VOLAR: Show 3D Geometry** | yes | yes | yes | yes |
| **VOLAR: Hide or Show in 3D View** |  |  |  | yes |
| **VOLAR: Open Sweep Editor** | yes | yes |  |  |
| **VOLAR: Duplicate Model...** | yes | yes |  | yes |
| **VOLAR: Compare Saved Results** | yes |  |  |  |
| **VOLAR: New Sweep File** | yes | yes |  |  |
| **VOLAR: New Section Polars File** | yes | yes |  |  |
| **VOLAR: New Mass File** | yes | yes |  |  |
| **VOLAR: Show Apparent Mass** | yes | yes |  |  |
| **VOLAR: New Airfoil File...** | yes | yes |  |  |
| **VOLAR: Run Case** | yes | yes |  | yes |
| **VOLAR: Trim** | yes | yes |  | yes |
| **VOLAR: Trim to This CL...** |  |  |  | yes |
| **VOLAR: Show Modes** | yes | yes |  | yes |
| **VOLAR: Modes Options...** | yes |  |  | yes |
| **VOLAR: Show Trefftz Plane** | yes | yes |  | yes |
| **VOLAR: Show Root Locus** | yes | yes |  | yes |
| **VOLAR: Show Stall Curve** | yes | yes |  | yes |
| **VOLAR: Show Frequency Response** | yes | yes |  | yes |
| **VOLAR: Show Time Response** | yes | yes |  | yes |
| **VOLAR: Show Shear and Bending** | yes |  |  | yes |
| **VOLAR: Check Mesh Convergence** | yes |  |  | yes |
| **VOLAR: Check Large Deflections** | yes |  |  | yes |
| **VOLAR: Show Downwash by Source** | yes |  |  | yes |
| **VOLAR: Run All Cases** | yes |  |  | yes |
| **VOLAR: Run Failed Cases** | yes |  |  | yes |
| **VOLAR: Stop Running Cases** | yes |  |  |  |
| **VOLAR: Compare with Case...** | yes |  |  |  |
| **VOLAR: All Cases Columns...** | yes |  |  |  |
| **VOLAR: Run Sweep** | yes | yes |  | yes |
| **VOLAR: Check Sweep File** | yes | yes |  | yes |
| **VOLAR: Check All Models** | yes |  | yes |  |
| **VOLAR: Write Sweep Models...** | yes | yes |  | yes |
| **VOLAR: Copy Failed Points as Parameters** | yes |  |  | yes |
| **VOLAR: Rerun Failed Sweep Points** | yes |  |  | yes |
| **VOLAR: Export STL** | yes | yes |  | yes |
| **VOLAR: Open Settings** | yes |  | yes |  |

## Keyboard shortcuts

The **?** button of the results panel and of the 3D view shows the same lists.

Results panel:

> Ctrl+F (Cmd+F): filter rows. Alt+Up, Alt+Down: previous, next table; Home,
> End: first, last. Enter or Space on a folded table's title: open or fold
> it; Alt+Right, Alt+Left: open, fold. Enter on a row link: open its table.
> Escape in the filter box: clear it. Filter: a row name or table title (cl),
> a number past a bound in any column (>0.5, <-1e-3) or in one column
> (alpha>0.5), up to 4 conditions, all met (cl alpha>0 alpha<1).

3D view:

> 1, 2, 3, 4: front, top, side, iso view. 0 (or a double-click): frame the
> whole model. Left, Right, Up, Down: orbit 15 degrees (with Shift: 5). + and
> -: zoom in and out. ?: show or hide this list. Escape: hide it, or clear
> the selection. Click a panel: select its strip; drag: orbit; right-drag or
> Shift-drag: pan; wheel: zoom.

> While a mode is animated: space: play or pause. < and >: a step back or on.
> { and }: slower and faster. S: the other sign. P: the camera follows the
> airplane or stands still. Escape: stop.

## Install a build from CI

Every pull request's "VS Code extension" CI run uploads one `.vsix` per
system (`volar-win32-x64`, `volar-darwin-arm64`, `volar-darwin-x64`,
`volar-linux-x64`), with the `volar-lsp` server and the
`volar` program that runs cases inside, so nothing else has to be installed.
Download the one for your computer from the run's Artifacts, unzip it, then
in VS Code run **Extensions: Install from VSIX...** and pick the file.

## Try it from source

1. Install [Node.js](https://nodejs.org) (LTS) once.
2. In this folder run `npm install`, and build the server and the
   `volar` program once with `cargo build -p volar-lsp -p volar-cli` (from
   the repository root).
3. Open the repository in VS Code and press F5 ("Run VOLAR extension"): a second
   VS Code window opens with the extension loaded from source.

## Checks

```
npm run lint
npm run test:unit       # colours of every AVL sample file, tree nodes (no VS Code needed)
npm run update:grammar  # rewrite the colour snapshots after an intended change
npm test        # runs the tests inside a real VS Code (build the server first:
                # cargo build -p volar-lsp)
                # ../../tools/vscode_tests.py: the same with a VS Code of
                # your own (--code), one test (--grep), each test alone
                # (--each), a small screen (--screen 1024x768) or Windows'
                # line ends (--crlf)
npm run package # builds volar.vsix; the extension's code is one file in it,
                # dist/extension.js (scripts/bundle.mjs)
npm run watch   # rebuilds that file after every change
node scripts/geometry-page.mjs DIR  # the 3D panel as a page for a browser, with a sample model
CHROME=/path/to/chrome node scripts/pictures.mjs  # this page's pictures (docs/pictures) again
node scripts/pictures.mjs --check  # the pictures that no longer show the plots' labels
```
