# STL export (`volar stl`)

`volar stl` writes the surfaces and bodies of a configuration (`.avl`) as
closed solids in one STL file (or OBJ or VTK with `--format`), for CFD
meshers such as OpenFOAM's `snappyHexMesh` and viewers such as ParaView. Unlike AVL's own geometry, the solids keep the airfoils'
real thickness.

```sh
volar stl vanilla.avl                 # writes vanilla.stl beside the file
volar stl b737.avl -o b737.stl --scale m --info
volar stl bd.avl -o bd.stl --ascii --chord-points 41 --body-points 32 --sharp-te 0.01
volar stl supra.avl --format vtk      # writes supra.vtk for ParaView
```

The file is loaded exactly as `volar check` loads it, and its warnings are
printed the same way. Everything `volar stl` reports goes to standard error;
standard output stays empty (except with `--info --json`).

## Surfaces

Each surface is lofted through its sections in file order:

- Every section's airfoil (`NACA`, `AIRFOIL`, `AFILE`, or the flat default)
  is placed as AVL places it: scaled to the chord, turned by the
  incidence, moved to the leading edge.
- Sections stand parallel to the x-z plane, as in AVL, unless the surface
  is steep somewhere (more than 45 degrees from level: a fin, a V-tail, a
  winglet). Then every section of that surface stands across the surface,
  so a vertical fin with `NACA 0009` is as thick in y as a level tail is
  in z. A root section on the `YDUPLICATE` plane stays in that plane.
- A `NACA` section has the published shape. AVL's own outline of a cambered
  one is wrong ahead of the maximum camber (a NACA 4412's nose hangs under
  its chord line); AVL's forces use only the slope of the camber line, which
  is right, so they are not affected.
- Neighbouring sections are joined by straight (ruled) panels, station by
  station, which is the linear blend of their shapes. Both ends are closed
  by flat tip caps split at the stations.
- Where a section's upper and lower points meet at the leading or trailing
  edge within 1e-12 of its chord, they become one point (a sharp edge). A
  wider gap is a blunt edge and gets a strip of its own. Gaps of rounding
  noise would otherwise leave slivers that single-precision STL flattens to
  nothing.
- A surface with a section of no thickness (AVL's flat default, or an
  airfoil that is only a camber line) can't be a solid and is skipped with a
  note, as is a surface whose outline folds over. Many models have flat
  tails and fins; `--flat-thickness` writes them too (below). Where other
  sections of the surface do have a thickness, the note names the lines of
  those that don't: often an `AFILE` or `NACA` line is missing there.

### Flat tails and fins

`--flat-thickness FRACTION` gives every section without a thickness that of
a NACA 4-digit section, FRACTION of the chord at its thickest (0.12 makes a
flat section a NACA 0012). A camber line is kept, with half the thickness on
each side. The thickness is measured off the surface, so a fin gets thick in
y and a V-tail across its own plane. Between such a section and one with an
airfoil the solid is the linear blend of the two, as between any others
(`blended_loft.rs` checks it at each strip, T1573). Sections that have a thickness, and
the surfaces written without the option, stay exactly as they were.

The flat surfaces of a model are not always tails: `b737.avl` also draws its
fuselage as crossed flat surfaces, which become thick slabs of the same
FRACTION. Leave them out by name:

```sh
volar stl b737.avl --flat-thickness 0.12 --skip "Fuselage H" \
    --skip "Fuselage V Top" --skip "Fuselage V Bottom" --info
```

With `YDUPLICATE`, the surface's mirror image is a solid of its own. When
the surface's root section lies on the mirror plane, the surface and its
image touch there; they are written as one solid, without the two root
caps, so no wall is left inside the wing.

## Bodies

Each body is a solid of revolution around AVL's thread line, through AVL's
own body nodes (`Nbody`, `Bspace`) with their radii. Rings of points go
around each node. An end node whose radius is at most 1e-12 of the body's
length is a single point (a pointed nose or tail); any other end is closed
by a flat cap. A body with a `YDUPLICATE` image gets its image too.

## Names

Each solid is named as AVL names the surface or body, images as AVL names
them (`Wing (YDUP)`). In the file the names are made safe for STL and
OpenFOAM patch names: letters, digits, `_`, `-` and `.` are kept, every
other character becomes `_`, runs of `_` are joined and trimmed
(`Wing (YDUP)` becomes `Wing_YDUP`), and repeated names get `_2`, `_3`, ...

A binary STL holds one list of triangles, so the names go in its 80-byte
header after `VOLAR binary STL: `, joined by commas. Names that don't fit end
the list as `+K` (the number left out). ASCII STL has a `solid NAME` block
per solid.

## Options

| Option | Default | What it does |
|--------|---------|--------------|
| `-o`, `--output OUT` | the `.avl` file with the format's extension (`.stl`, `.obj`, `.vtk`) | The file to write. An existing file is replaced without asking, and the last line then says `replaced` instead of `wrote` |
| `--format stl`, `obj` or `vtk` | `stl` | STL; Wavefront OBJ (corners shared across the file, a group `g NAME` per solid); or VTK legacy PolyData for ParaView (shared points, the solid's number as the cell value `solid_id`, the names in the title line). OBJ and VTK keep every coordinate in full double precision |
| `--ascii` | binary | ASCII STL: a `solid NAME` block per solid, numbers that read back exactly (STL only) |
| `--chord-points N` | each airfoil's own points | Resample every wing section to N points on each of the upper and lower surfaces (cosine spacing, dense at both edges); N is at least 2 |
| `--sharp-te FRACTION` | keep every edge | Close each blunt trailing edge whose gap is at most FRACTION of the chord: both edge points move to their midpoint, so the edge strip of sliver triangles goes away. FRACTION is a number from 0 up |
| `--flat-thickness FRACTION` | leave them out | Write the surfaces whose sections have no thickness too, with a NACA 4-digit thickness of FRACTION of the chord. FRACTION is above 0 and at most 1 |
| `--skip NAME` | write everything | Leave out the surface or body NAME, as the `.avl` file names it (in any case), and its image; give it once per name. A name the file does not have is an error that lists its names |
| `--body-points N` | 24 | Points around each body ring; N is at least 3 |
| `--scale K` or `--scale m` | no scaling | Multiply every coordinate by K, or convert to metres with the `Lunit` of the `.mass` file beside the `.avl` file (same name, extension `.mass`; units `m`, `cm`, `mm`, `ft`, `in`, as written) |
| `--info` | off | After writing, print one line per solid: its triangle count, area, enclosed volume and the x, y and z ranges of its corners, the shortest and longest edge of its triangles, after any scaling, and for a surface its thinnest section with that section's largest thickness, which the cells of a CFD mesh must be well below, and the section with the longest edge at its nose. Then one line per section of the surfaces that were not left out by name gives its airfoil with its thickness and camber, in the words of `volar check`'s airfoil listing, so a section that is flat by mistake shows. Last, a note names each pair of solids that overlap, and says what a CFD mesher does with them ([solids that cross](#solids-that-cross)) |
| `--json` | off | Together with the row above: print all of it, the notes and the warnings too, as one JSON object on standard output instead ([its keys](cli-json.md#volar-stl---json---info-fileavl-t2698)), for a script that checks a mesh before a CFD run |
| `-q`, `--quiet` | off | Leave out the `.avl` file's warnings on stderr; errors, skipped surfaces and the summary are still printed |

The shortest edge that `--info` prints (T2983) is the finest detail the file
holds: mesh cells far below it only follow flat facets, and more
`--chord-points` or `--body-points` make it finer. The longest edges run along
the span, where a wing is straight between two sections.

A wing's shortest edge is mostly the one across its blunt trailing edge, and
says nothing about its nose, where the section bends most. So `--info` gives the
nose's own edge too (T3120): the longest edge along a section that begins within
the first percent of the chord, and the section that has it. With few
`--chord-points` it is long. More of them than the airfoil has points make it
short but the nose no rounder: they lie on the airfoil's own straight pieces.

A bad count, fraction or factor is a usage error (exit code 2). A file
that can't be read or that AVL refuses, a `.mass` file that can't give the
scale, a case with nothing that can be meshed, or an output that can't be
written gives exit code 1, and no file is written.

## Solids that cross

Every surface is a solid of its own, so a tail that goes through a fin, or a
wing through a body, shares some space with it. Three samples' tails do so with
`--flat-thickness` (vanilla, plane and b737). What to do depends on the mesher:

- OpenFOAM's `snappyHexMesh` joins them by itself. It takes away the cells
  that a surface cuts off from the point `locationInMesh`, however many
  surfaces there are, and keeps the solids' names as patches.
- A mesher that starts from one closed surface needs the solids joined in a CAD
  program first, with its union of bodies.

The first was tried with OpenFOAM v1912 (T2977, 2026-12-30) on the tail and fin of
`plane.avl`, in a box of 10.368 cubic units with cells of 0.00625 at the
surfaces:

```console
$ volar stl plane.avl --flat-thickness 0.12 --skip WING --ascii -o tail.stl
```

| Solids | Their volume, joined | Volume without cells | Regions of the mesh |
|--------|----------------------|----------------------|---------------------|
| `STAB` alone | 0.04045 | 0.04041 | 1 |
| `STAB` and `FIN`, one file | 0.05031 | 0.05027 | 1 |
| `STAB` and `FIN`, a file each | 0.05031 | 0.05027 | 1 |

So no cell is left where the two cross, and nothing is counted twice: their
volumes add up to 0.05056. `checkMesh` finds fault with ten skewed faces in each of
the three meshes, so the crossing adds none. The line where two solids
meet is not an edge of either, so `snappyHexMesh` doesn't know of it and may
round it: make the cells there as small as the corner needs.

## Notes and checks

- `volar stl: skipped surface NAME: REASON` (or `body`) names each item that
  is not written.
- `volar stl: warning: N triangles of NAME collapse in the STL's f32
  coordinates` means some triangles have two corners that round to the same
  single-precision point; binary STL stores single precision, so use
  `--ascii`, `--format obj` or `--format vtk`, or fewer points there. OBJ
  and VTK output gives no such note.
- Every solid VOLAR writes is closed and outward facing: VOLAR's tests read
  each sample's STL back and check that every edge is shared by exactly two
  triangles and that the enclosed volume is positive.
- OpenFOAM's own `surfaceCheck` (v1912, 2026-12-22) agrees on `b737.avl`
  (with `--scale m`) and `bd.avl`: "Surface is closed. All edges connected
  to two faces.", no illegal triangles, and one connected part per solid.
  It rates many triangles as thin (quality below 0.05), because a panel is
  as long as the span between two sections; `snappyHexMesh` only needs the
  surface closed, not its triangles even.
  It says the same (2026-12-23) of `bd.avl` and `plane.avl` with
  `--flat-thickness 0.12`: closed, no illegal triangles, and 4 and 3
  connected parts for their 4 and 3 solids.
