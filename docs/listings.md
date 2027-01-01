# AVL's listings in VOLAR

AVL's OPER menu prints the loads and derivatives of a solved state as text listings, and writes the same numbers to machine-readable (MRF) files. This page lists which of those commands VOLAR reproduces, the Rust function that writes each one, the command-line call that prints it, and the tests that check it against AVL's own output.

Every listing of a solved state can be built in one place: `volar_aero::listings::SolvedState` takes a `Listing` (`Ft`, `St`, `Sm`, `Sb`, `Fn`, `Fs`, `Fsb`, `Fe`, `Fb`, `Hm`, `Cn`, `Vm`): `text(which)` returns the text listing and `mrf(which)` the MRF file, or `NoMrfFile` for FSB (T723, T744). The writers below are the functions it calls.

AVL's reference outputs are in `reference/outputs/<case>/text/<cmd>-1.txt` and `reference/outputs/<case>/mrf/<cmd>-1.txt` (run case 1 of the six solver samples, T360), and `<cmd>-s.txt` for the sideslipped state of vanilla and bd (T390). FSB has no MRF form: its numbers in full precision come from the FSB probe, `reference/outputs/<case>/probe/fsb-1.txt` (T714). The layout of each MRF file is in [mrf-format.md](mrf-format.md).

## The commands

| Command | What AVL prints | Text writer | MRF writer | Command line | Tests against AVL |
|---|---|---|---|---|---|
| `FT` | Total forces and moments, the state and the deflections (OUTTOT, MRFTOT) | `volar_aero::outtot::total_forces_text` | `volar_aero::mrf::total_forces_mrf` | `volar solve` (T350) | `crates/volar-aero/tests/outtot_text.rs`, `crates/volar-aero/tests/mrf_ft_st.rs`, `crates/volar-aero/tests/listings.rs` |
| `ST` | Stability-axis derivatives, neutral point and spiral parameter (DERMATS) | `volar_aero::outst::stability_derivatives_text` | `volar_aero::mrf::stability_derivatives_mrf` | `volar derivs` (T379) | `crates/volar-aero/tests/outst_text.rs`, `crates/volar-aero/tests/mrf_ft_st.rs`, `crates/volar-aero/tests/listings.rs` |
| `SM` | Stability-axis forces with body-axis moments (DERMATM) | `volar_aero::outst::body_moment_derivatives_text` | `volar_aero::mrf::body_moment_derivatives_mrf` | `volar derivs --mixed` (T703) | `crates/volar-aero/tests/outsm_text.rs`, `crates/volar-aero/tests/listings.rs` |
| `SB` | Body-axis derivatives (DERMATB) | `volar_aero::outsb::body_axis_derivatives_text` | `volar_aero::mrf::body_axis_derivatives_mrf` | `volar derivs --body` (T379) | `crates/volar-aero/tests/outsb_text.rs`, `crates/volar-aero/tests/body_axis.rs`, `crates/volar-aero/tests/listings.rs` |
| `FN` | Loads of each surface (OUTSURF, MRFSURF) | `volar_aero::outsurf::surface_forces_text` | `volar_aero::mrf::surface_forces_mrf` | `volar solve --mrf` (T717) | `crates/volar-aero/tests/outsurf_text.rs`, `crates/volar-aero/tests/listings.rs` |
| `FS` | Loads of each strip (OUTSTRP, MRFSTRP) | `volar_aero::outsurf::strip_forces_text` | `volar_aero::mrf::strip_forces_mrf` | `volar solve --mrf` (T717) | `crates/volar-aero/tests/outstrp_text.rs`, `crates/volar-aero/tests/strip_from_elements.rs`, `crates/volar-aero/tests/listings.rs` |
| `FSB` | Strip loads in body axes (OUTSTRPB) | `volar_aero::outstrpb::strip_forces_body_text` | none (AVL writes no MRF file) | not yet | `crates/volar-aero/tests/outstrpb_text.rs`, `crates/volar-aero/tests/fsb_probe.rs` |
| `FE` | Loads of each vortex element (OUTELE, MRFELE) | `volar_aero::outele::element_forces_text` | `volar_aero::mrf::element_forces_mrf` | not yet | `crates/volar-aero/tests/outele_text.rs`, `crates/volar-aero/tests/listings.rs` |
| `FB` | Loads of each body (OUTBODY, MRFBODY) | `volar_aero::outbody::body_forces_text` | `volar_aero::mrf::body_forces_mrf` | not yet | `crates/volar-aero/tests/outbody_text.rs`, `crates/volar-aero/tests/listings.rs` |
| `HM` | Hinge moments (OUTHINGE, MRFHINGE) | `volar_aero::outhinge::hinge_table` | `volar_aero::mrf::hinge_moments_mrf` | `volar hinge` (T380) | `crates/volar-aero/tests/hinge_table.rs`, `crates/volar-aero/tests/listings.rs` |
| `CN` | Span loading of each strip (OUTCNC, MRFCNC) | `volar_aero::outsurf::spanload_text` | `volar_aero::mrf::spanload_mrf` | not yet | `crates/volar-aero/tests/outcnc_text.rs`, `crates/volar-aero/tests/listings.rs` |
| `VM` | Shear force and bending moment along each surface (OUTVM, MRFVM) | `volar_aero::getvm::shear_bending_text` | `volar_aero::mrf::shear_bending_mrf` | `volar shear` (T705), `volar shear --mrf` (T734) | `crates/volar-aero/tests/outvm_text.rs`, `crates/volar-aero/tests/shear_bending.rs`, `crates/volar-aero/tests/listings.rs` |

A command-line call with a task ID in brackets is planned: the task in `TASKS.md` adds it.

## A wing in more than one surface

AVL's `VM` starts each surface's curve at that surface's own tip. Where a wing
stands in the file as an inner and an outer panel, as in supra.avl, the inner
panel's curve therefore leaves out what the outer one hands over at the joint,
and the moment at its root is too small for the spar. `volar shear` prints
AVL's curves as they are and says so in a note (T3963, `volar_aero::joints`),
with the shear and the moment at the inner root that count both:

- A surface goes on from another when its root edge lies on the other's tip edge
  in y and z, the two stand within 10 degrees of each other there, and no third
  surface meets them. A winglet at a larger angle gets no note, for its moment
  doesn't go over as it is.
- At the inner root stand its own moment, the one handed over, and the shear
  handed over times the inner panel's length. With three panels each joint has
  what all the panels outside it carry.
- AVL starts each curve with no load at the surface's tip, so at a joint a
  quarter of a strip's load is missing: 0.5 percent of the root's shear for three
  panels with 100 strips in all, and half of that with twice the strips.
- On b737.avl it is the fuselage's lifting surface, `Fuselage H`, that carries
  the wing. Fins that stand on each other are noted in a sideslip only.
- `volar shear --json` has the numbers as `joints`. `-q` leaves the note out.

Tests: `crates/volar-cli/tests/shear_joints.rs`.

## Torsion along a surface

`volar shear --torsion` (T2668) adds a column AVL doesn't have to the `VM`
listing (`volar_aero::getvm::shear_torsion_text`) and `torsion` to its JSON:
the torsional moment `T/(q*Bref*Sref)` at each station, for a wing's spar.

- The elastic axis runs through one fraction of every strip's chord, `--at
  X/C` behind the leading edge (0.25 without it), swept as the strips are.
- A station carries what the surface has further out: every strip outboard
  and half of its own, whose middle it is. The root carries all of them and
  the tip none.
- The strips' forces and moments are those of `volar loads --per-strip`,
  drag and, with `--polars`, the section moments included. Bodies are not.
- Positive twists the nose up on a wing, right or left. On a fin the axis
  points up, from its first section to its last.

`volar_aero::getvm::torsion` computes it, and `volar.shear(..., torsion=True,
at=0.4)` gives it in Python. `crates/volar-aero/tests/torsion.rs` checks
it by hand and `crates/volar-cli/tests/shear_torsion.rs` against the strips'
loads.

## Critical Mach number of each strip

`volar solve --critical-mach` (T1338) prints a table AVL doesn't have after
the other listings: each strip's cl, thickness ratio, quarter-chord sweep and
critical Mach number from Korn's equation, with `past` beside the strips the
case's Mach number passes and `near` beside those within 0.05 below. `volar
trim --critical-mach` (T2939) prints it at the trimmed state. The
equation and its technology factor (`--kappa`) are in
[polars-method.md](polars-method.md#critical-mach-number-per-strip-volar_aerocompress).

## Surfaces without vortices

AVL accepts a surface with `Nchordwise` 0: its strips carry no vortex and no
load. The listings equal AVL's (`tests/data/empty-strips/`, T1312, T2777)
except where AVL reads a vortex the strip doesn't have:

- `VM`'s `2Ymin` and `2Ymax` and `CN`'s midpoints: AVL prints zero or another
  surface's vortex, VOLAR the edges and the middle of the strips' leading
  edges.
- `ai` of the strips when no vortex comes before them: AVL prints `NaN`,
  VOLAR the downwash at the first vortex after them.

`volar check` and the VS Code editor note a surface without vortices, and a
model whose surfaces have none at all. The far field (`CDff`, `e`) is `NaN`
there, as in AVL. AVL's MODE menu stops with a
segmentation fault on such a model; `volar modes`, `volar locus` and `volar
response` say in one line why there are no modes.

## What the tests check

- **AVL's numbers through each writer.** The numbers of AVL's MRF file, read back at full precision, go through VOLAR's text and MRF writers, and the result must be AVL's files byte for byte.
- **VOLAR's own listings.** VOLAR solves the same state (the one AVL printed in the listing's header) and writes its own listings:
  - the text must equal AVL's in every line, apart from the sign of a printed zero and lines whose numbers are rounding noise in AVL;
  - the number of lines equal byte for byte is pinned (with glibc's math library only, since other libraries round differently);
  - its MRF files must match AVL's labels and layout exactly, and every number to 1e-10 of the largest on its line.
- **Both states.** The checks run for run case 1 of the six solver samples and for the sideslipped state of vanilla and bd (T725, T726).
- **Reading MRF files back.** `crates/volar-aero/tests/mrf_round_trip.rs` writes random values and reads them back. `crates/volar-testdata/tests/every_mrf_file.rs` parses every MRF file in the reference outputs.

The `docs/listings.md` test (`crates/volar-aero/tests/listings_doc.rs`) checks this page:
- every writer named here is a public function in its module;
- every test file named here exists;
- every command of `volar_aero::Listing` has a row;
- a command-line call whose task is done exists in `volar`.
