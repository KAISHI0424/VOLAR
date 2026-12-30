# Control surfaces: hinges, images and deflected normals

A `CONTROL` line makes part of a strip's camber line turn about a hinge. AVL 3.52 never moves the geometry or turns the normals for that: it keeps only the derivative of the turned normal at zero deflection and adds it to the flow-tangency condition. This page explains the hinge line, the default hinge vector, how `YDUPLICATE` images deflect, and what the linearized deflection means geometrically. Main result: a deflection δ acts as a rigid rotation by atan(δ), the circulation is exactly linear in δ and the loads are exactly quadratic.

## In short

A flap or aileron is a hinged part of the wing. When it moves, the air must flow along its new angle. AVL handles this without redrawing the wing: it tilts the direction in which it checks the flow, by an amount that grows in proportion to the deflection. For ordinary deflections this is the same small-angle step thin-airfoil theory makes; at 20 degrees it behaves like 19.2 degrees of real rotation.

## Theory

Turning a vector n by angle φ about a unit axis h is Rodrigues' rotation formula (Goldstein, Poole and Safko [1], chapter 4):

```text
n(φ) = (n·h) h + cos φ (n − (n·h) h) + sin φ (h × n)
dn/dφ at φ = 0  =  h × n
```

Thin-airfoil theory treats a deflected flap as a change of camber-line slope, dz/dx = −δ aft of the hinge, which is linear in δ (Anderson [2], chapter 4; Katz and Plotkin [3], chapter 5). A slope of θ is an angle of atan θ.

## How AVL does it

- **The `CONTROL` line** (documentation [4], lines 805 to 826): `name gain Xhinge XYZhvec SgnDup`. A positive `Xhinge` moves the part from `Xhinge` to the trailing edge, a negative one the part from the leading edge to `−Xhinge`. A positive deflection is a right-hand rotation about the hinge vector. A control acts on an interval only when both of its sections have a line for it (line 860 onwards).
- **Per strip** (`amake.f` MAKESURF, lines 393 to 461): the gain and hinge position are interpolated at the strip's control point (`GAINDA`, `XHD`). The hinge vector `VHINGE` is the left section's `XYZhvec` times `SCALE`, made unit. When that vector is zero, the default runs along the hinge line, from one section's hinge point to the other's (lines 434 to 446). `PHINGE`, a point on the hinge, is the strip's leading edge moved aft by `XHD`.
- **Per vortex** (lines 541 to 550): `DCONTROL` is the gain times the fraction of the element's chord on the moving part, so an element cut by the hinge gets a partial deflection.
- **Images** (`SDUPL`, lines 814 to 824 and 862 to 866): the image's hinge vector and hinge point are mirrored in y, and its `DCONTROL` is multiplied by −`SgnDup`. With M the mirror, the image normal turns by `SgnDup·M(dn)`: `SgnDup` +1 (elevator, flap) deflects both sides alike, −1 (aileron) oppositely (documentation lines 823 to 825).
- **Deflected normals** (`ENCALC`, lines 1160 to 1210): for each control variable, `EQ = VHINGE × (n − (n·VHINGE) VHINGE)` and `ENC_D = DTR·DCONTROL·EQ`, the Rodrigues derivative per degree. The lines that would turn `ENC` itself are commented out (lines 1182 to 1184): "linearize about zero deflection (COSD=1, SIND=0)". The solver puts `ENC_D` only in the right-hand side (`asetup.f` line 177: `GAM_U_D = −ENC_D·V`) and sums `GAM_U + GAM_U_D·DELCON` (line 385).

So flow tangency at a control point is V·(n + θ (h × n)) = 0 with θ = DTR·DCONTROL·δ. When n is across the hinge (n·h = 0, the usual case) that is the condition for the plate turned by φ = atan θ, because n + θ (h × n) is parallel to cos φ n + sin φ (h × n).

| Deflection δ | Acts as a rigid rotation of |
|---|---|
| 10° | 9.90° |
| 20° | 19.24° |
| 30° | 27.64° |

## In VOLAR

- [`volar_geom::strips::surface_controls`](../../crates/volar-geom/src/strips.rs) (`StripControl`, `StripControls`): gains, hinge limits, `VHINGE`, `PHINGE`, `VREFL` and `DCONTROL`; [`image_controls`](../../crates/volar-geom/src/strips.rs) for `YDUPLICATE` images.
- [`volar_geom::normals::normal_derivatives`](../../crates/volar-geom/src/normals.rs): `ENC_D`, `ENV_D`.
- Porting-map rows: `MAKESURF`, `SDUPL` and `ENCALC` in [`docs/porting-map.md`](../porting-map.md).

## Checks

In [`crates/volar-theory/tests/controls.rs`](../../crates/volar-theory/tests/controls.rs) (T282), on the plane, b737, bd and supra samples:

- Every `ENC_D` and `ENV_D` equals DTR·DCONTROL·(h × n) (1e-16), is perpendicular to the normal and to the hinge axis (1e-16), and equals a central difference of Rodrigues' formula (1e-12). Every hinge axis is a unit vector, and off the control both are exactly zero.
- `DCONTROL` never exceeds the largest gain in the file.
- Each image has the mirrored hinge axis, the same `SgnDup`, `DCONTROL` times −`SgnDup` exactly, and `ENC_D` equal to `SgnDup` times the mirrored original (1e-15).
- The normalized linear normal equals Rodrigues' rotation by atan(θ) (1e-15) wherever n·h = 0, at 10, 20 and 30 degrees.
- On plane and bd, CL, CY and the roll and pitch moments are exactly quadratic in each deflection: their third difference over 0, 10, 20 and 30 degrees is below 1e-12 of their size. (The aileron's CL step is purely quadratic, since its first-order lift cancels.)
- `flap_ground.rs` (T2055): a 2D plate with a flap hinged at 0.7 chord over AVL's ground plane equals [`analytic::plate_flap_2d`](../../crates/volar-theory/src/analytic.rs) (circulation linear in δ, local-velocity force) within 1e-4 with 16 side pairs; in free air its lift is exactly linear in δ at α = 0.
- `wing_flap_ground.rs` (T2057): on an AR 8 wing the effectiveness `CL_δ/CL_α` is the 2D plate's ×1.017 to ×1.022 at every height over the ground and in free air.
- `hinge_ground.rs` (T2059): the 2D flap plate's hinge moment (`CHINGE`) over the ground equals the moment about the hinge of [`analytic::plate_flap_2d_loads`](../../crates/volar-theory/src/analytic.rs) within 5e-5.
- `hinge_thin_airfoil.rs` (T2061): in free air the 2D plate's hinge moment equals the lumped plate within 2e-4 once the side-wall gap is extrapolated; the lumped plate converges on Glauert's thin-airfoil hinge moments, `ch_α` within 0.3% from 64 panels and `ch_δ` as 1/n from above (Richardson from 128 and 256 panels within 0.15%).
- `hinge_surface.rs` (T2063): under a free surface the 2D plate's hinge moment, extrapolated in `1/N` from 16 and 32 side pairs, equals the lumped plate with a `+1` image within 3e-4.
- `flap_cm_ground.rs` (T2065): the 2D flap plate's `cm` about c/4 over the ground equals the moment of `plate_flap_2d_loads` within 5e-5.
- `flap_cdi_ground.rs` (T2069) and `flap_span_load.rs` (T2071): on an AR 8 rectangular wing in free air the flap's span load over α's rises from 0.986 at the root to 1.148 at the tip strip, so its span efficiency is 0.956 against 0.972 and its `CDi/CL²` 1.7% higher (6.2% at `h/c` 0.25 over the ground).
- `flap_tip_mesh.rs` (T2073): the flap's tip-strip shape ratio is 1.161, 1.148, 1.140 and 1.137 with 4, 8, 16 and 32 chordwise vortices, and doubling the strips changes it by less than 1e-4.
- `part_span_flap_cdi.rs` (T2075): flaps on the inner 50% and 70% of an AR 8 wing give span efficiencies 0.555 and 0.799 against Prandtl's lifting line with a step, 0.540 and 0.792.
- `aileron_ground.rs` (T2077): the ground raises an AR 8 wing's aileron roll power `Cl_δa` ×1.461 at h/c 0.25 and ×1.074 at h/c 1. The image lifting line with the 2D plate's slope and flap effectiveness over the same ground gives ×1.491 and ×1.084; with the free-air section it gives only ×1.250 and ×1.067.
- `adverse_yaw_ground.rs` (T2079): the ground cuts the aileron's adverse-yaw ratio `Cn_δa/(CL Cl_δa)` to ×0.784 of free air at h/c 1 and ×0.437 at h/c 0.25; the ratio stays constant in α within 0.5% at h/c 1 but drifts 2.9% at h/c 0.25.
- `adverse_yaw_image_line.rs` (T2080): the image lifting line's induced yawing moment (`analytic::image_lifting_line_yawing_moment`) with the combined section gives cuts of ×0.470 and ×0.804, the plain image line ×0.556 and ×0.818.
- `aileron_surface.rs` (T2082): under a free surface `Cl_δa` falls to ×0.781 of free air at depth/c 0.25 and ×0.939 at 1; the same-sign image lifting line with the 2D plate under the surface gives ×0.774 and ×0.932, with the free-air section ×0.836 and ×0.943.
- `adverse_yaw_surface.rs` (T2083): the surface raises the adverse-yaw ratio to ×1.573 and ×1.220; the combined model gives ×1.519 and ×1.193, the plain image line ×1.438 and ×1.181.
- `elevator_ground.rs` (T2085): the ground raises a tail's elevator power `CL_δe` ×1.406 at wing h/c 0.25 and ×1.066 at 1 for the tail alone (combined image-line model ×1.425 and ×1.074), but only ×1.354 and ×1.045 with the wing ahead; `Cm_δe` gains as the tail alone (×1.403 and ×1.067).
- `tail_upwash_ground.rs` (T2086): the wing's pickup of the tail's upwash, 0.0461 of the tail's lift change in free air, falls to ×0.480 at h/c 1 and ×0.061 at 0.25; one horseshoe with its ground image (`analytic::horseshoe_upwash`) gives ×0.495 and ×0.064.
- `tail_rate_arm.rs` (T2113), `tail_damping_ground.rs` (T2115), `tail_damping_surface.rs` (T2117) and `tail_rates_mach.rs` (T2119): a horizontal tail alone (chord 0.2, AR 4). With the rate arm at its three-quarter chord Etkin's `Cm_q` is within 1.8%, 0.5% and 0.13% of AVL's at arms of 2, 4 and 8 tail chords; at arm 4 the pitch damping follows the tail's own `CL_α` near the ground, under a free surface and at Mach:

| Case | `CL_α` gain | `CL_q` gain | `Cm_q` gain |
|---|---|---|---|
| Ground, `h/c` 1 | 1.1093 | 1.1078 | 1.1089 |
| Ground, `h/c` 0.25 | 1.7044 | 1.6901 | 1.7029 |
| Surface, `h/c` 1 | 0.9101 | 0.9114 | 0.9105 |
| Surface, `h/c` 0.25 | 0.7036 | 0.7081 | 0.7041 |
| Mach 0.5 | 1.08091 | 1.08170 | 1.08115 |
| Mach 0.7 | 1.18772 | 1.19000 | 1.18839 |

- `swept_tail_rate_arm.rs` (T2121) and `rate_offset.rs` (T2122): swept 30°, the three-quarter-chord estimate overshoots `Cm_q` by 3.7%, 2.7% and 1.6% at arms of 2, 4 and 8 tail chords. `CL_q c/(2 CL_α) − l_t` is one length `d` per planform whatever the arm (0.5177 tail chords unswept, 0.4215 swept 30°). Over sweeps 0 to 45° at AR 2, 4 and 8, `d ≈ 1/2 + (ȳ − b/4) tan Λ / c_t` is within 0.040 tail chords when `ȳ` is the centroid of the reversed-flow (forward-swept) load, as the reverse-flow theorem says, and up to 0.22 off with the tail's own load. With that `d`, Etkin's `Cm_q` of the tail swept 30° is within 0.8% of the lattice's at every arm (T2124).
- `tail_own_damping.rs` (T3680): the pitch damping without an arm, about the mean chord's quarter point, which Etkin's formula leaves out. A thin section has `−Cm_q = π/4`, and `(1 − 1/N²) π/4` with `N` vortices along the chord. Unswept tails have 0.732, 0.840 and 0.907 of `π/4` at aspect ratios 2, 4 and 8 and 0.990 of the lattice's section at 64. Swept 45° they have 0.689, 1.856 and 8.583, since the sections ahead of and behind the middle one heave; strips with a uniform load, `2 CL_α (AR tan Λ)²/48`, give 1.6 times that gain at aspect ratio 8.
- `flying_wing_damping.rs` (T3689): the pitch damping of a wing alone about its aerodynamic center, by strips against the lattice (16 wings, aspect ratios 5 and 8, swept 0 to 35°, tapers 1 and 0.5). Each section's own `π/4` and the heaving of the sections ahead of and behind the center give 1.07 to 1.14 times the lattice's `−Cm_q` unswept, and up to 1.47 times swept with the wing's own load (1.79 with a uniform one). A swept flying wing's short period needs the lattice's number.
- `pitch_rate_load.rs` (T3690): that missing damping along the span, at aspect ratio 8, swept 25°: strips have 2.98 and the lattice 2.21. The outer half of each side misses 0.55, since the lattice's load is an even 0.80 to 0.83 of the strips' there; the inner third misses 0.24, since the root pushes down with 0.15 of the strips' load. The sections' own moments, which fall to nothing at the tip, are 0.15 of it.
- `roll_rate_load.rs` (T3696): the same for a roll. By strips, each station answers as it does an angle of attack of `p̂ · 2y/b`. The lattice's `Cl_p` is 0.83 of the strips' unswept and 0.80 swept 25°, and its `Cn_p` 0.86 and 0.80. Every station's `Cl_p` lies between 0.77 and 0.86, so one factor corrects a hand estimate of the roll mode, swept or not.

## Differences found

1. **Deflections are linearized, not rotations.** A deflection of δ behaves as a rotation by atan(δ): 1% less effective at 10 degrees, 3.8% at 20 and 7.9% at 30, with no geometry change. This is consistent with thin-airfoil theory and is how AVL 3.52 is meant to work (the rotation code is commented out). VOLAR keeps it. A full rotation would be an option for the improved models.
2. **The default hinge vector scales the chords twice in x.** It adds the hinge distances `CHORDR·Xhinge` (chords already times `Xscale`) to the leading edges as written, then multiplies the x difference by `Xscale` again (`amake.f` lines 436 to 443). With an x `SCALE` of 1 this changes nothing. Otherwise the default hinge axis is not quite along the drawn hinge line. VOLAR copies it (T246).
3. **Only the left section's hinge vector is used.** If two sections give different `XYZhvec` for the same control, the interval uses the first section's (line 430). The documentation does not say which applies. VOLAR copies it.
4. **Near an image plane the flap's lift is not linear, and not like a turned flap's.** The images' streamwise velocity enters the force, so the flap lift has a δ² part and an α-δ part; but because the circulation stays linear in δ, the δ² part is only 0.60 of a really turned flap's at `h/c` 0.1 (T2055). The cross term makes the flap's lift slope fall by 29% from α = 0 to 3° at `h/c` 0.1 in 2D and 25% on an AR 8 wing (T2057). The ground moves the flap's linear load aft (0.421 c at `h/c` 0.1, 0.413 c at 1), and the δ² load acts close to it, at 0.412 to 0.413 c (T2065).
5. **Near the ground the flap is loaded more by α than by δ** (T2059): at `h/c` 0.1 the hinge moment's α secant from 0 to 3° is ×2.87 of free air while the lift's is ×2.16, and `ch_δ` is ×1.96 while `cl_δ` is ×2.14. The hinge moment at δ = −2° is 7.5% larger than at +2°. A free surface does the opposite (T2063): at `h/c` 0.1 it cuts `ch_δ` to ×0.685 and the α secant to ×0.599 of free air.
6. **A flap's span load is tip-heavy** (T2071): a lifting line gives the same load for a uniform flap and for α, but AVL's flap effectiveness grows towards the tip, so the flap's lift costs more induced drag (span efficiency 0.956 against 0.972 on an AR 8 wing, T2069). It is the converged behaviour of the vortex lattice, not a coarse-mesh effect (T2073).

## References

1. H. Goldstein, C. Poole and J. Safko, *Classical Mechanics*, 3rd ed., Addison-Wesley, 2002.
2. J. D. Anderson, *Fundamentals of Aerodynamics*, 6th ed., McGraw-Hill, 2017.
3. J. Katz and A. Plotkin, *Low-Speed Aerodynamics*, 2nd ed., Cambridge University Press, 2001.
4. AVL 3.52 documentation: [`avl_doc-AVL350-04242025.txt`](../../reference/avl-3.52/avl_doc-AVL350-04242025.txt), lines 805 to 880 (CONTROL).
5. AVL 3.52 source: [`amake.f`](../../reference/avl-3.52/src/amake.f) (MAKESURF, SDUPL, ENCALC) and [`asetup.f`](../../reference/avl-3.52/src/asetup.f).
