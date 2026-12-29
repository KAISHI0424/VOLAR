# Element loads for a structural model

VOLAR can hand the aerodynamic load of each vortex to a structural (FEM)
model. This is VOLAR's own feature; AVL computes the same forces inside
`SFFORC` but only prints their sums.

## What a load is

For each vortex of the lattice, `volar_aero::loads::element_loads` returns
an `ElementLoad`:

- `force`: SFFORC's `FGAM = 2 GAM (VEFF x G)`, the bound leg's force per
  unit dynamic pressure, in geometry axes (x aft, y right, z up);
- `point`: where it acts, the bound leg's midpoint (`RV`), the point
  SFFORC takes its moments about;
- `surface`, `strip`, `vortex`: where it sits in the mesh (from 0, image
  surfaces included).

`volar_aero::loads::scaled` multiplies the forces by a dynamic pressure
`q` (newtons with `q` in pascals and the mesh in metres) and refuses a
negative or non-finite `q` (`ScaleError`). `volar_aero::loads::resultant`
sums loads and their moment about a point.

The forces come from `Prepared::vortex_forces` (AVL's numbers bit for
bit), `Prepared::vortex_forces_fast` (about 20 times faster on b737, equal
to round-off) or `Prepared::vortex_forces_batch` (many states in
parallel).

## What the totals add

A surface's totals (`CFSURF`, `CMSURF`) are its element loads summed,
plus:

- the viscous drag of strips with a `CDCL` polar:
  `volar_aero::loads::viscous_loads` gives it as one `ViscousLoad` per such
  strip, at the strip's quarter-chord point, along the onset velocity
  there; `ElementLoad::from` turns it into an `ElementLoad` (with
  `vortex` set to `usize::MAX`) so both kinds sum together;
- the trailing legs' forces when OPER's option `T` (`LTRFORCE`) is on; it
  is off by default. With it on they are element loads themselves (below).

OPER's option menu (`O`) changes what the forces include, and
`Prepared::with_force_options` (`ForceOptions`, T991) does the same for the
solves, trims and loads of a setup:

- `T`, `trailing_legs` (off): each vortex gives three element loads, its
  bound leg's and one for the part of each trailing leg that lies on the
  surface, at that part's midpoint (`VortexForce::legs`). AVL takes only the
  freestream and the rotation there, not the induced velocity, so these loads
  have no x component. `dcp` and the hinge moments leave them out.
- `V`, `viscous` (on): without it no strip has profile drag, neither its
  `CDCL`'s nor a polar table's.
- `N`, `near_field` (`NearField::Horseshoes`): with `NearField::Total` the
  bound legs also see the velocity the bodies induce.
- `B`, body forces: AVL 3.52 shows and toggles the switch but never reads it,
  so it changes nothing, in VOLAR as in AVL.

`volar solve`, `volar trim`, `volar run`, `volar derivs`, `volar loads`, and since
T3189 `volar hinge` and `volar shear`, and since T3190 `volar survey` and
`volar pressures`, take them as
`--trailing-legs`, `--no-profile-drag` and `--body-velocity` (T2782,
crates/volar-cli/tests/force_options.rs), and `volar modes`, `volar response`,
`volar bode` and `volar locus` trim their run case and take its derivatives
with them, as MODE does after OPER switched them (T3177,
crates/volar-cli/tests/force_options_dynamics.rs). `volar grid` solves every
state of its table with them (T3178).

The flow at given angles and deflections is the same with any of them, and
the pressures of `volar pressures` change only with `N`, whose velocity is
part of `dcp`. Otherwise what they move there is the state of a case that is
trimmed to a lift or a moment.

The loads sum to the totals to 1e-12 with every combination, and the totals
equal AVL's (`tests/data/force-options`,
crates/volar-aero/tests/force_options.rs).

The bodies' forces (`CFBODY`) are separate from the surfaces'.
`Prepared::body_loads` gives them per segment of each body's source line
as `BodyLoad`s (BDFORC's per-segment force per unit dynamic pressure, at
the segment's midpoint); each body's loads sum to its totals.

`Prepared::loads` returns every load of a state at once (surface,
viscous and body `Load`s, in that order); the totals add only the
baseline drag `CDo` and, with `IYSYM = 1`, the mirror half.
`Prepared::loads_with_polars` does the same with each strip's profile
drag from VOLAR's section polars (`viscous_loads_with`, every strip asked;
a strip the polars do not cover keeps its `CDCL`, T2657) instead of `CDCL`;
`PolarSession::loads` calls it with a session's polars (docs/polars-method.md).
Section pitching moments are couples, so they give no load there. The
surface loads hold the moment of the airfoil's camber line as the lattice has
it, so a couple is the polar's `cm` less that (T3171, docs/polars-method.md).

`volar loads --polars FILE --couples` (T1118) adds one `couple` load per
strip with a section moment, after every other load: VOLAR's own CSV
kind (`Load::Couple`, `CoupleLoad`), not one AVL has. Its point is the
strip's quarter-chord point (at the leading edge's y and z) and the
three force columns hold the couple's moment per unit dynamic pressure
(times `--q`): the section's `cm |V_eff|^2` about the strip's spanwise
axis times the strip's area and chord, the term the solve adds to the
strip's moments (`volar_aero::sfforc::section_moment`). A couple's moment
is the same about every point, so a structural model applies it at the
node it likes. With the couples the loads' moment about the reference
point (`--resultant` sums each couple's moment, with no force; T1271:
with `--polars` it prints the `couple` line even without `--couples`,
zero when the polars hold no section moments) equals
the solve's `Cl`, `Cm` and `Cn` times `Sref` and `Bref` or `Cref`
(geometry axes: x and z reversed); without them the section moments are
missing from it. `--resultant` ends with a `coefficients` line (T1301):
the total in AVL's body axes over `q Sref` plus the run case's `CDo`
along the wind (`CX`, `CY`, `CZ`; `CDo` is no load) and over
`q Sref Bref` or `q Sref Cref` (`Cl`, `Cn`; `Cm`), the numbers the FT
listing prints.

`--alpha`, `--beta` (degrees), `--mach` and `--control NAME=DEG` (T2648)
set those directly instead of the run case's values, as `volar solve`'s
options of the same names do: `volar loads test.avl --alpha 8` gives the
loads at 8 degrees.

```console
$ volar loads test.avl --polars test.polars --couples --resultant > loads.csv
volar loads: case 1: surface force -3.826515975664684e-1 2.590109175924107e-18 1.024968792240745e1 moment 4.873147352359516e-15 -3.6450495647552744e-1 1.1443819260244796e-16
volar loads: case 1: viscous force 1.1764837851559899e-1 0e0 8.226776039919219e-3 moment 7.521652571618187e-19 4.6497144559900505e-2 6.071532165918825e-18
volar loads: case 1: couple force 0e0 0e0 0e0 moment -3.3881317890172014e-21 3.180078119156275e-1 -5.5294310796760726e-18
volar loads: case 1: total force -2.6500321905086943e-1 2.590109175924107e-18 1.0257914698447369e1 moment 4.8737022176250505e-15 4.235435786814623e-16 1.124317652867468e-16
volar loads: case 1: coefficients CX 3.312540238135868e-2 CY 3.2376364699051338e-19 CZ -1.282239337305921e0 Cl -6.092127772031313e-17 Cm 5.294294733518279e-17 Cn -1.4053970660843352e-18
```

### A worked example (T1505)

The run above is test.avl with tests/data/polars' test.run and
test.polars (test.avl's sd7037.dat beside it). `volar solve test.avl
--polars test.polars --json` prints the same case's totals, the numbers
of the FT listing: `CX` 0.03312540238135862 and `CZ` -1.2822393373059184,
and `CY`, `Cl`, `Cm` and `Cn` at round-off (below 1e-16). The
`coefficients` line holds the same six numbers to round-off
(`CX` 3.312540238135868e-2, `CZ` -1.282239337305921e0): the loads' total
force over `q Sref` in AVL's body axes (x forward, z down, so the signs
of x and z turn), plus the run case's `CDo` along the wind. The couples
carry the section moments: without them `Cm` would be missing the
couple line's 0.3180 over `q Sref Cref`.

With `--json` the same run prints one object (docs/cli-json.md) that holds
these sums at full precision under two keys, beside the loads (T1575):

```json
{
  "coefficients": {"CX": 0.03312540238135868, "CY": 3.2376364699051338e-19, "CZ": -1.282239337305921, "Cl": -6.092127772031313e-17, "Cm": 5.294294733518279e-17, "Cn": -1.4053970660843352e-18},
  "resultant": {
    "couple": {"force": [0.0, 0.0, 0.0], "moment": [-3.3881317890172014e-21, 0.3180078119156275, -5.5294310796760726e-18]},
    "surface": {"force": [-0.3826515975664684, 2.590109175924107e-18, 10.24968792240745], "moment": [4.873147352359516e-15, -0.36450495647552744, 1.1443819260244796e-16]},
    "total": {"force": [-0.26500321905086943, 2.590109175924107e-18, 10.257914698447369], "moment": [4.8737022176250505e-15, 4.235435786814623e-16, 1.124317652867468e-16]},
    "viscous": {"force": [0.11764837851559899, 0.0, 0.008226776039919219], "moment": [7.521652571618187e-19, 0.046497144559900505, 6.071532165918825e-18]}
  }
}
```

The `CDo` term is clearest on bd (bd.run case 1: `CDo` 0.017, trimmed to
alpha 6.421272104175518 degrees, no polars):

| | x | z |
|---|---|---|
| total force (geometry axes, `q` = 1) | -66.85617667316427 | 696.894941254278 |
| over `Sref` = 1000, body axes | 0.06685617667316426 | -0.696894941254278 |
| `CDo` along the wind: `-CDo cos(alpha)`, `-CDo sin(alpha)` | -0.01689334991851277 | -0.0019012439429711896 |
| `coefficients` (`CX`, `CZ`) | 0.049962826754651496 | -0.6987961851972492 |

`volar solve bd.avl --json` gives `CX` 0.04996282675465158 and `CZ`
-0.6987961851972504, the same to round-off. crates/volar-cli/tests/loads_resultant.rs
(`docs_worked_example_holds`) runs both examples and checks every
number here against the run and the solve's JSON to 1e-12.

## Writing a file

`volar_aero::loads::write_csv` writes loads of every kind as CSV
(`CSV_HEADER`, then one line per `Load`: `surface`, `viscous`, `body` or
`couple`,
its indices, point and force, numbers that read back to the same bits)
and `volar_aero::loads::read_csv` reads them back (`CsvError`).

`strip_loads` sums loads strip by strip for a beam model: one `StripLoad`
per strip, its force and its moment about a chosen fraction of the strip's chord
(a couple adds its moment). `write_strip_csv` writes them
(`STRIP_CSV_HEADER`), with the body loads after them.

```rust
use volar_aero::loads::{Load, element_loads, read_csv, resultant, scaled, write_csv};
use volar_aero::{OperatingPoint, Prepared, references};
use volar_geom::{Vec3, mesh::Mesh};

let dir = volar_testdata::runs_dir();
let path = dir.join("plane.avl");
let case = volar_io::case::load(&path).unwrap();
let latin1 = volar_io::text::decode(&std::fs::read(&path).unwrap()).latin1;
let mesh = Mesh::from_avl(&case.avl, &dir, latin1).unwrap();
let h = &case.avl.header;
let prep = Prepared::new(&case.avl, &mesh, h.mach, h.xyz_ref, h.xyz_ref).unwrap();
let point = OperatingPoint {
    alpha: 5f64.to_radians(),
    beta: 0.0,
    wrot: Vec3::new(0.0, 0.0, 0.0),
    delcon: vec![0.0; mesh.n_controls],
    mach: h.mach,
    xyz_ref: h.xyz_ref,
    cdref: h.cdp_used(),
};
let loads = element_loads(&mesh, &prep.vortex_forces(&mesh, &point, &[]).unwrap());

// At 30 m/s at sea level.
let q = 0.5 * 1.225 * 30.0 * 30.0;
let newtons = scaled(&loads, q).unwrap();
let rows: Vec<Load> = newtons.iter().copied().map(Load::Surface).collect();
let csv = write_csv(&rows);
assert_eq!(read_csv(&csv).unwrap(), rows);

// plane has no drag polar, so the loads sum to the surfaces' totals.
let sol = prep.solve(&case.avl, &mesh, &point, &[]).unwrap();
let (f, _) = resultant(&newtons, h.xyz_ref);
let cf_z: f64 = sol.surfaces.iter().map(|s| s.cf.z).sum();
let want = q * references(h).sref * cf_z;
assert!((f.z - want).abs() <= 1e-12 * want.abs());
```

## Tests

- `element_loads.rs`: the surfaces' sums and moments equal their totals
  on six samples; the point of application matters; a generated wing.
- `element_loads_scaled.rs`: sums at a dynamic pressure; refused values.
- `element_loads_csv.rs`: round trips, the exact line and errors.
- `body_loads.rs`: each body's loads sum to its totals on bd, bd2 and
  bdc; none without bodies.
- `prepared_loads.rs`: every load of a state sums to the totals on bd,
  testcdcl-section and plane.
- `viscous_loads.rs`: element plus viscous loads sum to the totals on
  the two samples with a polar; none without one.
- `strip_loads.rs`: each strip's force and moment are its loads' about
  any point; couples, bodies, empty strips and the CSV.
- `vortex_forces_fast.rs`, `vortex_forces_batch.rs`: the fast and batch
  forces.

## From the command line

`volar loads FILE.avl [--case N] [--q PA] [-o OUT.csv [--force]]` solves
run case `N` (default 1) of the `.run` file beside `FILE.avl`, trimming
it from a fresh session when it needs trim as `volar solve` does, and
writes `Prepared::loads` of that state as `write_csv` does. `--q` (default
1) multiplies every force; a negative, NaN or infinite value is refused
with exit code 2.

`--per-strip` (T2664) writes what a beam model takes instead: one `strip`
row per strip with its force `fx,fy,fz` and its moment `mx,my,mz` about
`x,y,z`, the strip's quarter-chord point (viscous drag included, and with
`--couples` the section moments), then the `body` rows with a zero moment.
Without `--couples` the section moments of `--polars` are not in the rows.
`--json --per-strip` holds the same rows, and `--resultant` still sums
every load. `--at X/C` (T2666) takes the moments about that fraction of each
strip's chord behind the leading edge instead of 0.25, such as where the
beam's elastic axis runs; `x,y,z` is that point.

## From Python: one force and moment per strip

`volar.loads` (the `volar` Python module) gives the same loads as numpy
columns. A beam model wants one force and one moment per strip instead of
one force per vortex, and this adds them up, with section polars
(`polars`) and their section moments (`couples`) taking part. It is run
case 1 of AVL's `test.avl` at 30 m/s in sea-level air (`q` in pascals):

```python
import numpy as np
import volar

loads = volar.loads("test.avl", 1, q=551.25, polars="test.polars", couples=True)
strip, point, force = loads["strip_or_segment"], loads["point"], loads["force"]
is_vortex, is_couple = loads["kind"] == "surface", loads["kind"] == "couple"

# One node per strip: the mean of its vortices' points.
n = strip.max() + 1
node = np.zeros((n, 3))
np.add.at(node, strip[is_vortex], point[is_vortex])
node /= np.bincount(strip[is_vortex])[:, None]

# Each force moves to its strip's node with the moment it makes there; a
# couple's three numbers are a moment already.
nodal_force, nodal_moment = np.zeros((n, 3)), np.zeros((n, 3))
np.add.at(nodal_force, strip[~is_couple], force[~is_couple])
arm = point - node[strip]
moment = np.where(is_couple[:, None], force, np.cross(arm, force))
np.add.at(nodal_moment, strip, moment)

# Or let volar add them, about each strip's quarter-chord point.
strips = volar.loads(
    "test.avl", 1, q=551.25, polars="test.polars", couples=True, per_strip=True
)
quarter_chord, moment_there = strips["point"], strips["moment"]
```

`strip` counts from 0 over the whole lattice, so row `j` of `node`,
`nodal_force` and `nodal_moment` is strip `j + 1` of the listings; the axes
are the geometry's (x aft, y right, z up). Together the rows make the
solve's total force and its moment about any point, less the run case's
baseline drag `CDo`. `per_strip=True` (T2665) gives `--per-strip`'s rows:
`strips["force"]` is `nodal_force`, and the moments differ only by the move
from one node to the other (`at=0.4` takes them about 40 % of the chord, as
`--at`). A configuration with bodies also has `body` loads,
whose `strip_or_segment` counts the body's segments: leave them out
(`loads["kind"] != "body"`) or give them nodes of their own.
