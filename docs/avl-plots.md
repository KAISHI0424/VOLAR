# AVL's plots in VOLAR

AVL 3.52 draws three kinds of plots: the Trefftz plane plot and the geometry
plot (OPER's `T` and `G`), and the root locus with its mode animation (MODE's
`P` and `X`). VOLAR draws all three in the VS Code extension
([editors/vscode](../editors/vscode/README.md)). This page lists every item of
AVL's plot menus, in AVL's own words, and where VOLAR has it.

The curves, arrows, axes and numbers are AVL's: the tests compare them with
AVL's own plot files (`tests/data/plots`, made by `tools/run_avl_plots.sh`).
The layout is VS Code's: buttons and boxes in place of menus, the theme's
colours, and a plot as large as its panel.

## The Trefftz plane plot: OPER, `T`

**VOLAR: Show Trefftz Plane**, or **Trefftz plane** in the results panel.

| AVL's menu | In VOLAR |
|---|---|
| `T plot YZ trace` | **Rear view** |
| `Y plot data vs Y` | **Over y** |
| `Z plot data vs Z` | **Over z** |
| `P erpendicular cl plot toggle` | The `cl_norm` button; each of the other curves has one too |
| `D ownwash angle plot toggle` | The `ai` button |
| `L imits for plot` | The two limits boxes: a minimum and a maximum, and a step |
| `R eset plot limits` | `auto` in a limits box, or nothing |
| `N umber surfaces toggle` | **Surface numbers** |
| `C olor hardcopy toggle` | None needed: a saved plot has the colours on the screen |
| `A nnotate plot` | **Note**, then a click where it goes |
| `H ardcopy current plot` | **Save plot**, as SVG or PNG, or **Copy picture** |
| `ZM zoom` | A box dragged over the plot, which sets the limits boxes |
| `U nzoom` | A double-click on the plot, or `auto` in the limits boxes |
| `S ize change` | The plot is as large as its panel |

## The geometry plot: OPER, `G`

The 3D view, **VOLAR: Show 3D Geometry**.

| AVL's menu | In VOLAR |
|---|---|
| `K eystroke mode` | None needed: the mouse and the keys always work (**?** lists them) |
| `V iewpoint` | **Azimuth, elevation** in the **Show** menu; **Front**, **Top**, **Side** and **Iso** |
| `A nnotate plot` | **Note**, then a click where it goes |
| `O ptions` | The table below |
| `H ardcopy plot` | **Save PNG**, or **Copy picture** |
| `S elect surfaces` | The list at the end of the **Show** menu, or the eye button in the model tree |
| `Z oom` | The mouse wheel, or + |
| `U nzoom` | Key 0, or a double-click |
| `eX pand on cursor` | The mouse wheel; a right-drag moves the view |
| `N ormal size` | Key 0, or a double-click |

What it draws besides the surfaces:

| AVL's menu | In VOLAR |
|---|---|
| `CH ordline` | **Chord lines** in the **Show** menu |
| `CA amber` | **Camber lines** in the **Show** menu; in orange with the controls deflected |
| `CN tlpoint` | **Control points** in the **Show** menu |
| `TR ailing legs` | **Trailing vortex legs** in the **Show** menu |
| `BO ound leg` | **Bound vortex legs** in the **Show** menu |
| `NO rmal vector` | **Normal vectors** in the **Show** menu; in orange with the controls deflected |
| `LO ading` | **Loading** in the **Show** menu, after a run |
| `AX es, xyz ref.` | **Axes and reference point** in the **Show** menu |
| `OB off-body` | **Off-body flow** in the **Show** menu, after a run |

AVL's keys in the graphics window:

| AVL's menu | In VOLAR |
|---|---|
| `L eft` | The left arrow key, or a drag |
| `R ight` | The right arrow key, or a drag |
| `U p` | The up arrow key, or a drag |
| `D own` | The down arrow key, or a drag |
| `C lear` | Key 4, or **Iso** |
| `P an from cursor` | A right-drag, or a drag with Shift |
| `Z oom on cursor` | The mouse wheel |
| `I ngress` | The mouse wheel with **Perspective** on |
| `E xpand on cursor` | The mouse wheel |
| `O utgress` | The mouse wheel with **Perspective** on |
| `N ormal size` | Key 0, or a double-click |
| `H ardcopy` | **Save PNG**, or **Copy picture** |
| `A nnotate plot` | **Note**, then a click where it goes |

Its options (`O`):

| AVL's menu | In VOLAR |
|---|---|
| `H iddenLine` | Always on: a surface hides what is behind it |
| `D ist. to observer` | **Perspective** in the **Show** menu; the mouse wheel sets the distance |
| `S ize of plot` | The drawing is as large as its panel |
| `L oading scale factor` | **Loading arrow scale** in the **Show** menu |
| `N ormal scale factor` | **Normal vector scale** in the **Show** menu |
| `O ff-body scale factor` | **Off-body arrow scale** in the **Show** menu |
| `C olor hardcopy` | None needed: a saved picture has the colours on the screen |
| `LN label surfaces` | **Surface numbers** in the **Show** menu |
| `LS label strips` | **Strip numbers** in the **Show** menu |
| `LV label vortices` | **Vortex numbers** in the **Show** menu |
| `LB label bodies` | **Body numbers** in the **Show** menu |
| `LO label off-body pts` | **Off-body point numbers** in the **Show** menu |

And what `S` selects:

| AVL's menu | In VOLAR |
|---|---|
| `# Select surface # or #:# selects range` | A tick in the list, **Surfaces and bodies** |
| `-# DeSelect surface # or -#:# deselects range` | The tick taken away, or the eye button in the model tree |
| `A Select all surfaces` | **Show all** in the list |
| `N DeSelect all surfaces` | The ticks taken away |
| `M Mark surface` | A surface picked in the model tree, or clicked, is highlighted |

## The root locus: MODE

**VOLAR: Show Root Locus**; `volar modes` and `volar locus` give the numbers.

| AVL's menu | In VOLAR |
|---|---|
| `"#" select run case for eigenmode analysis` | Every run case is drawn, each in its colour |
| `M odify parameters` | Edit the `.run` file |
| `N ew eigenmode calculation` | Opening the plot, and **Run again** after an edit |
| `P lot root locus` | The plot |
| `B lowup window` | The two limits boxes |
| `R eset to normal size` | `auto` in the limits boxes |
| `eX amine selected eigenmode` | A click on a root, then **Animate** |
| `A nnotate current plot` | **Note**, then a click where it goes |
| `H ardcopy current plot` | **Save plot**, as SVG or PNG, or **Copy picture** |
| `T ime-integration parameters` | The table below |
| `G enerate hardcopy movie toggle` | **Save frames** (AVL 3.52 has the setting, but writes no movie) |
| `S ystem matrix output` | `volar modes --system FILE` |
| `W rite eigenvalues to file` | `volar modes --eig FILE` |
| `D ata file overlay toggle` | **Overlay file...** |
| `Z oom` | A box dragged over the plot, which sets the limits boxes |
| `U nzoom` | A double-click on the plot, or `auto` in the limits boxes |

Its time parameters (`T`):

| AVL's menu | In VOLAR |
|---|---|
| `I ntegration delta(t)` | None needed: the motion is computed at the time shown, not integrated in steps |
| `O utput-frame delta(t)` | **Save frames** saves 20 pictures for each second at the speed shown, and an animated PNG that plays them |
| `M aximum movie time` | **Save frames** saves one period |

## The mode animation: MODE, `X`

**Animate** beside a mode in the results' Modes table, or after a click on a
root of the root locus.

| AVL's menu | In VOLAR |
|---|---|
| `L eft` | The left arrow key, or a drag |
| `R ight` | The right arrow key, or a drag |
| `U p` | The up arrow key, or a drag |
| `D own` | The down arrow key, or a drag |
| `C lear` | Key 4, or **Iso** |
| `Z oom` | The mouse wheel |
| `N ormal size` | Key 0, or a double-click |
| `I ngress` | The mouse wheel with **Perspective** on |
| `O utgress` | The mouse wheel with **Perspective** on |
| `H ardcopy` | **Save PNG**, or **Save frames** for a whole period |
| `A nnotate` | **Note**, then a click where it goes |
| `P anning camera toggle` | **Follow**, or P |
| `W ait-for-clock toggle` | None needed: it always keeps the clock's time, slowed or sped up by **Speed** |
| `< > 0 mode play` | The play and step buttons, or space, < and > |
| `- + 1 mode scale` | The **Size** buttons, or - and + |
| `S mode sign change` | **Flip**, or S |
| `{ } slower-mo / faster-mo` | The **Speed** buttons, or { and } |

## Plotting options: the main menu, `PLOP`

`volar replay` goes through this menu as AVL does (T3128); the options change
none of VOLAR's plots.

| AVL's menu | In VOLAR |
|---|---|
| `G raphics-enable flag` | None needed: `volar` itself opens no window |
| `C olor PostScript output?` | None needed: a saved plot has the colours on the screen |
| `I ndividual PS file output?` | Always: each saved plot is a file of its own |
| `H ardcopy movie PS output?` | **Save frames** |
| `A spect ratio of plot object` | A plot fills its panel: drag the panel's edge |
| `W indow/screen size fraction` | A panel is resized, split and moved like any of VS Code's |
| `S ize of plot object` | A plot is as large as its panel |
| `P age dimensions` | None needed: a saved plot has no page around it |
| `M argins from page edges` | None needed: a saved plot has no page around it |
| `F ont size` | VS Code's own zoom (Ctrl and +, Ctrl and -) |
| `O rientation of plot` | None needed: a saved plot has no page around it |
| `B lowup input method` | The limits boxes in the plots, the mouse and the keys in the 3D view |

## Only in VOLAR

VOLAR's extension also draws what AVL doesn't: the surfaces coloured by a
strip's loading, a chart of a strip's pressure difference along the chord, the
plot of a sweep's results, a run case's lift curve past stall, and its
frequency and time responses to a control or a gust.
