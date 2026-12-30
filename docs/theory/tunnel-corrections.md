# Wall and tunnel corrections

A wing tested between walls, over the ground or under a free surface sees the walls' images, and AVL can model those images: two of them as its own symmetry planes (`iYsym`, `iZsym`) and the rest as explicit copies of the wing. This page collects what VOLAR's checks found when they used that to reach two-dimensional flow and classic tunnel corrections. The result to take away: the lattice reproduces the 2D image references to 0.1% or better, but only once the far side wall has enough image pairs. The gap closes as `1/N` in the number of pairs `N`, at about `0.25/N` between plain side walls, so Richardson extrapolation in `1/N` is the cheap way to the limit.

## In short

A wing that spans a tunnel from wall to wall acts like an infinitely long wing: the walls' mirror images continue it on both sides. In AVL one wall is a symmetry plane and the other wall's images are extra wing pieces. Each extra pair brings the result closer to the classic airfoil value of 2π per radian. Floors and ceilings add lift (the flow is squeezed), the ground adds much more, and a free surface takes lift away. The plot shows how fast each case approaches its 2D value as image pairs are added.

## Theory

Images of a 2D vortex (Katz and Plotkin [1], sections 3.11, 5.4 and 5.6): a rigid wall reflects a vortex `Γ` into `−Γ`, a constant-pressure boundary (a free surface at infinite Froude number, Newman [3] section 6.18) into `+Γ`. A plate midway in a closed tunnel of height `H` sees an image row at heights `kH` with signs `(−1)^k`; between a floor and a free surface the row is `+, −, −, +, +, ...`, which equals a closed tunnel of height `2H`.

The 2D references are lumped-vortex plates with these image rows (Katz and Plotkin [1], section 11.1): exact `cl_α = 2π` alone for any panel count. For a closed tunnel the classical small-chord correction (Barlow, Rae and Pope [2], section 9.2) is

```text
cl_α ≈ 2π (1 + 2σ),   σ = (π²/48) (c/H)²
```

Between side walls only, a wing of chord 1 from the symmetry plane to a wall at `y = 1` with `N` image pairs of the far wall is a wing of half span `s = 1 + 2N`. Its two far tip vortices give the downwash that leaves the gap:

```text
Δα/α ≈ c / (2 s)   →   1 − cl_α/2π ≈ 0.25/N
```

![cl_α/2π against 1/N for side walls, a closed tunnel and a free surface](tunnel-corrections.svg)

The plot shows the T460 plate (4 chordwise vortices, incidence ±0.5° at α = 0) with `N` = 1, 2, 4, 8, 16 image pairs. Every point is a fresh VOLAR solve. The dashed lines are the 2D image references: 1 for side walls, 1.036 for a closed tunnel of `c/H` 0.3 (floor as AVL's `iZsym = 1` plane, ceiling as 3 explicit image rows), 0.947 for a free surface one chord above the plate (AVL's `iZsym = −1` plane). Floor and ceiling images cancel most of the trailing legs' downwash, so the closed tunnel reaches its value by `N` 4. Under a free surface the trailing legs' images add their downwash instead, and the gap doubles.

## How AVL does it

- Documentation: the header's third line is `iYsym iZsym Zsym` (documentation [4], line 283), with `+1` a solid wall and `−1` a constant-`Cp` plane (lines 292 to 298). AVL has one plane of each kind, so a second wall needs explicit image surfaces.
- `aic.f` `VVOR` (lines 124 to 177) adds the y, z and y-z images of every vortex with the factors `iYsym` and `iZsym` (see [Image planes and ground effect](image-planes.md)).
- Explicit image surfaces must share the real wing's `COMPONENT`. Otherwise `VVOR` gives them the larger cross-component core (lines 96 to 106) and the images are no longer exact (T417).
- A flat untwisted wing between walls mirrors into itself, so the `N` image pairs of the far wall are one more surface from `y = 1` to `y = 1 + 2N` with `2N` strips.

## In VOLAR

- [`volar_aero::influence::vvor`](../../crates/volar-aero/src/influence.rs): the image planes, as on the image-planes page.
- [`volar_theory::analytic`](../../crates/volar-theory/src/analytic.rs): the 2D references `ground_flat_plate_2d`, `free_surface_flat_plate_2d`, `channel_flat_plate_2d`, `floor_and_surface_flat_plate_2d`, `plates_flat_2d`, `plates_with_image_2d` and `plates_incidence_2d` (plates at a finite angle), the thin-airfoil `thin_airfoil` and `flap_effectiveness`, and the 3D `channel_wall_upwash`.
- [`volar_theory::plots`](../../crates/volar-theory/src/plots.rs) (`wall_plate`, `wall_rows`, `wall_svg`) and the `theory-plots` binary write the plot above.

## Checks

- `crates/volar-theory/tests/tunnel_corrections_plot.rs` (T469): the committed plot is current; every plotted point equals a fresh solve to the SVG's rounding; the dashed lines are the 2D references; the side-wall gap times `N` is 0.19 to 0.26.
- `tunnel_2d.rs` (T460): side walls only; `cl/(2π sin α)` is 0.968, 0.984, 0.992 at `N` 8, 16, 32 (gap about `0.25/N`); Richardson from 16 and 32 within 1e-4.
- `tunnel_camber.rs` (T461): NACA 2412 and 4412 between walls; `α_L0` 0.1% to 0.4% beyond thin-airfoil theory, `cm_c/4` within 0.2%.
- `tunnel_flap.rs` (T462): plain flaps hinged at 0.7 and 0.8 chord; effectiveness 1.6% and 2.3% short with 32 chordwise vortices, `cm_δ` within 0.9%.
- `tunnel_walls.rs` (T437): a 3D wing between floor and ceiling; the lift gain is 2% to 9% below the small-wing image sum and within 3% of a lifting line with images at the 3/4-chord point.
- `tunnel_rect_3d.rs` (T478): the elliptic wing (AR 6) between four walls, with explicit image wings on every side; the lift gain is within 2% (span/width 0.5) and 3.5% (0.75) of the lifting line's with the same images.
- `tunnel_delta_span.rs` (T2005): Glauert's factor `δ` of a wing that isn't small, from the lifting line with every image. In a square tunnel it is 5%, 10% and 24% above the small wing's 0.137 at span/width 0.3, 0.5 and 0.8, in one with `H/B` 0.7 3%, 2% and 7% above 0.119. The lattice, read with its own lift slope, is within 1.3% of that at 0.3, 3.5% at 0.5 and 10% at 0.8.
- `tunnel_closed.rs` (T464): the 2D closed tunnel; within 0.07% of the image reference's `cl_α`, the gain `2σ` within 1.3% to 8% of the reference's.
- `tunnel_ground.rs` (T463): the 2D plate over the ground; within 0.04% (`cl_α`) and 0.1% (`cm_α`) at `N` 16; the ground lifts the slope ×2.55 at `h/c` 0.1.
- `free_surface_2d.rs` (T465): the 2D plate under a free surface; the gap doubles, Richardson in `1/N` from 8 and 16 within 0.03% to 0.3%.
- `free_surface_channel.rs` (T466): between a floor and a free surface; equals a closed tunnel of twice the depth, lattice within 0.12%.
- `surface_biplane.rs`, `staggered_biplane.rs`, `tandem_plates.rs`, `tandem_ground.rs` (T467, T474 to T476): two plates between side walls under a surface, staggered, in tandem and over the ground, against `plates_flat_2d` and `plates_with_image_2d` (Richardson within 0.03% to 0.17%).
- `tunnel_second_order.rs` (T2044): the second-order lift `cl_θθ` of the closed tunnel's plate (incidence ±1°) with 1, 3 and 5 explicit ceiling rows; `cl_θ` within 0.06% of `plates_incidence_2d` for the same truncated array, `cl_θθ` within 0.2% (1 row) to 1.5% (5 rows) with 64 side strips, 1% to 22% low with 16.

## Differences found

- None between AVL's images and the theory: every 2D limit is reached once enough image pairs are used.
- The span gap is larger than the plain side-wall `0.25/N` under a free surface (about `0.5/N`, T465) and with two plates under it (about `0.6/N`, T467), and nearly vanishes over the ground or in a closed tunnel (T463, T464, T476). Row acceptance texts that asked for 1% at `N` 16 without Richardson were too strict in those cases; the tests record what holds.
- The explicit ceiling rows of a closed tunnel truncate an alternating series: 3 rows overshoot the tunnel's gain by 2.4%, 5 rows by 1.8% at `c/H` 0.3 (T464).
- The same truncation leaves a lift in `θ²`, which the full image row (symmetric about the plate) does not have: `cl_θθ` falls about as 1/K with K ceiling rows (T2044). AVL turns only the normal for an incidence, so the tangency condition gains `u sin θ` from the images' streamwise velocity; this term is about half of `cl_θθ`, the local-speed force the other half.

## References

1. J. Katz and A. Plotkin, *Low-Speed Aerodynamics*, 2nd ed., Cambridge University Press, 2001.
2. J. B. Barlow, W. H. Rae and A. Pope, *Low-Speed Wind Tunnel Testing*, 3rd ed., Wiley, 1999.
3. J. N. Newman, *Marine Hydrodynamics*, MIT Press, 1977.
4. M. Drela and H. Youngren, AVL 3.52 documentation, `reference/avl-3.52/avl_doc-AVL350-04242025.txt`.
5. AVL 3.52 source, `reference/avl-3.52/src/aic.f` (VVOR).
