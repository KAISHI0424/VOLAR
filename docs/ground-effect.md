# Ground effect (image method)

AVL models the ground as a `Z` image plane (`iZsym = 1`, `Zsym` the plane's height below the geometry's z origin, in the `.avl` header's third line): every vortex gets a mirror image of opposite sign there. VOLAR ports the same images. As a check of the method against itself and against AVL (T1287), the Hershey wing of AVL's sample hers-zsym05.avl (span 2, chord 0.2 at the root, 5 deg incidence, alpha 0) was run by AVL 3.52 at three heights and in free air (`tools/run_avl_ground.sh`, outputs in `tests/data/ground-effect/`). VOLAR gives AVL's CLtot and CDind to 1e-10 at every height, and every strip's cl to 1e-10 of the largest (crates/volar-aero/tests/ground_effect.rs, which also reads this table).

| Zsym | height / span | CLtot | CDind | CL / CL free | CDind / CDind free |
| --- | --- | --- | --- | --- | --- |
| -0.25 | 0.125 | 0.486266 | 0.0034064 | 1.058054 | 0.667494 |
| -0.5 | 0.25 | 0.472061 | 0.0041884 | 1.027147 | 0.820735 |
| -1.0 | 0.5 | 0.464329 | 0.0047413 | 1.010323 | 0.929082 |

Free air: CLtot 0.459585, CDind 0.0051032. Nearer the ground the wing lifts more and its induced drag falls, as the image method predicts (the image's upwash at the wing and the reduced downwash behind it); the effect fades with height: at half a span (Zsym -1.0) the lift is within 1.1 % of free air, while the induced drag is still 7 % lower. The wing lies in z = 0, so its height is `-Zsym`.

## With a fuselage and a tail

The same check on bd.avl (T1597), the Bubble Dancer sailplane with a wing, a horizontal and a vertical tail and a fuselage (inches; span 116.6), at alpha 4 deg with its controls at zero, without its run file: AVL images the body's sources and doublets in the ground too, for the velocity they induce at the surfaces; the force on the body itself comes from the freestream alone, so it is the same at every height. VOLAR gives AVL's CLtot, CDind and Cmtot to 1e-10 at both heights and in free air (`tests/data/ground-effect/bd-*`).

| Zsym | CLtot | CDind | Cmtot | CL / CL free | CDind / CDind free |
| --- | --- | --- | --- | --- | --- |
| -15.0 | 0.860102 | 0.0112756 | -0.0624020 | 1.042085 | 0.712469 |
| -30.0 | 0.843080 | 0.0134161 | -0.0456524 | 1.021463 | 0.847723 |
| free air | 0.825366 | 0.0158261 | -0.0343397 | 1.000000 | 1.000000 |

The ground adds a nose-down moment: it cuts the wing's downwash at the tail, so the tail lifts more.

## Both symmetry planes at once

A half wing with `iYsym = 1` above a ground plane (`iZsym = 1`) or below a free surface (`iZsym = -1`) has a third image, in both planes. In the Trefftz plane AVL adds that image to the velocities but subtracts it from their sensitivities (`atpforc.f`), so the forces and `CDff` are right and only the listed slopes of `CDff` with controls and design variables (`CDffd*`, `CDffg*`) and of the span efficiency (`ed*`, `eg*`) are off. VOLAR prints AVL's numbers. On testdes (half span 2.75, 0.5 above the plane, alpha 4 deg, design variable 2, a twist):

| `iZsym` | `CDff` | `CDffg02` listed | slope of the listed `CDff` | listed over slope |
|---|---|---|---|---|
| 1 (ground) | 0.0030437 | 0.0004520 | 0.0005964 | 0.758 |
| -1 (free surface) | 0.0043564 | 0.0009801 | 0.0009028 | 1.086 |

On AVL's own sample greff, a wing flying 0.05 over the ground (half span 1) with three flaps, at alpha 2 deg, the listed slopes have not even the right sign: `CDffd01` is -0.000179 where `CDff` rises by 0.0000344 per degree of `flap1`. (`crates/volar-cli/tests/check_planes.rs`, T3129.)

`volar derivs --trefftz-slopes` prints the right slopes beside the listed ones, under the listing, which stays AVL's (T3151). For greff:

```console
$ volar derivs greff.avl --alpha 2 --trefftz-slopes
...
 Slopes of CDff and e with both symmetry planes of run case 1 (VOLAR's own)

                       CDff    as listed            e    as listed
  per degree
  flap1           0.0000344   -0.0001789     0.529597     8.073548
  flap2           0.0000665   -0.0001077     0.195269     6.354404
  flap3           0.0000447    0.0000190    -0.724866     0.181986
```

They equal central differences of `CDff` and `e` to 1e-6, on greff and testdes and with either kind of plane below, and the slopes that the same wing with both halves modeled lists (`crates/volar-cli/tests/derivs_trefftz_slopes.rs`). With `--json` they are each case's `trefftz_slopes`. The option is refused for a file with one plane or none.

With one plane, whichever it is, the listed slope is the slope. All other derivatives of the listings (`CLa` to `Cng*`) come from the near field and are not touched. `crates/volar-aero/tests/oper_symmetry.rs` checks this against AVL's recorded files (T2779). `volar check` says so for a file with both flags on and controls or design variables, and the editor marks the two flags. Without the option, a model of both halves (`YDUPLICATE 0`, `iYsym = 0`) above the plane has them too.

## A sweep over the height

`Zsym` is a sweep path of a file whose `iZsym` is not 0 (refused otherwise, since AVL ignores the number then), so `volar sweep` runs the heights in one file. On the bd model above with a ground plane (`tests/data/ground-effect/bd-z15/bd-z15.avl`), at alpha 4 deg:

```toml
[sweep]
model = "bd-z15.avl"

[[parameter]]
path = "alpha"
values = [4]

[[parameter]]
path = "Zsym"
values = [-15, -30]

[output]
columns = ["CL", "CD", "Cm"]
```

Its two rows give the table's CLtot and Cmtot at -15 and -30 (crates/volar-cli/tests/ground_sweep.rs, T2775); CD holds the file's CDo, 0.017, on top of the table's CDind.
