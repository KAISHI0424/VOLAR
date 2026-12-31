# VOLAR from Python, step by step

This page is for someone who has never used VOLAR. It goes from installing the
package to a first solve, a drag polar, a trimmed airplane, its stability, a
sweep of a design, a first airplane of your own and its slowest flight. Each block of code goes on
from the one before it, so paste them in order into one Python session or
notebook. The box under a block shows what it prints; a test runs the whole
page and compares them.

The package's [own page](../python/volar-py/README.md) lists every function
with all its options.

## 1. Install it

```
pip install volar
```

There are ready builds for Windows, macOS and Linux with Python 3.9 or later.
This page needs version 0.0.3 or later; if `pip` still gives you an older one,
build the package from this repository as the end of its own page says.

## 2. Get an airplane

VOLAR reads the files of MIT's AVL. An airplane is up to three files with the
same name in one folder:

| File | What it holds |
|---|---|
| `plane.avl` | the shape: wing, tail, fin and which sections carry a control surface |
| `plane.run` | the run cases: the flight conditions to look at |
| `plane.mass` | the mass, the center of gravity and the inertias, with the units |

Only the `.avl` file is needed for the forces. The stability of the motion
needs all three.

This page uses AVL's own sample. Copy `plane.avl`, `plane.run` and
`plane.mass` from [reference/avl-3.52/runs](../reference/avl-3.52/runs) into
your folder and start Python there. The sample is a small airplane of 15 feet
span, in feet and slugs.

## 3. Solve the first case

```python
import volar

case = volar.solve("plane.avl")
totals = case["totals"]
print("angle of attack:", round(case["state"]["alpha"], 2), "deg")
print("CL:", round(totals["CL"], 4))
print("CD:", round(totals["CD"], 5))
for control in case["controls"]:
    print(control["name"], round(control["deflection"], 2) + 0.0, "deg")
```

```text
angle of attack: -0.15 deg
CL: 0.3905
CD: 0.01103
aileron 0.0 deg
elevator 0.95 deg
rudder 0.0 deg
```

`plane.run` asks for a lift coefficient of 0.39 and no pitching moment, and
VOLAR found the angle of attack and the elevator that give them. The lift and
drag coefficients are about the wing area in the `.avl` file. The drag is the
drag due to lift plus a constant from the `.run` file; VOLAR, as AVL, does not
work out the friction of a wing by itself.

`case` is a plain dict. `case.keys()` lists what is in it, such as the
`surfaces` and their `strips`, the slices each wing is cut into:

```python
for surface in case["surfaces"]:
    print(surface["name"], len(surface["strips"]), "strips, CL", round(surface["CL"], 4) + 0.0)
```

```text
WING 16 strips, CL 0.1944
WING (YDUP) 16 strips, CL 0.1944
STAB 7 strips, CL 0.0008
STAB (YDUP) 7 strips, CL 0.0008
FIN 10 strips, CL 0.0
```

`YDUP` marks the mirror image of a surface: the other half of the wing.

## 4. Draw a drag polar

Ask for a lift coefficient with `cl=` and VOLAR finds the angle of attack. With
`cm_zero="elevator"` the elevator balances the airplane at each point too:

```python
print("  CL   alpha  elevator      CD")
for cl in [0.2, 0.4, 0.6, 0.8]:
    case = volar.solve("plane.avl", cl=cl, cm_zero="elevator")
    alpha = case["state"]["alpha"]
    elevator = case["controls"][1]["deflection"]
    print(f"{cl:4.1f} {alpha:7.2f} {elevator:9.2f} {case['totals']['CD']:8.5f}")
```

```text
  CL   alpha  elevator      CD
 0.2   -2.03      2.44  0.00905
 0.4   -0.05      0.87  0.01117
 0.6    1.93     -0.70  0.01470
 0.8    3.93     -2.29  0.01966
```

The elevator goes from down (positive) to up as the airplane flies slower.

For many points at given angles, `volar.grid` is much faster, because the
expensive part of the work is done once. It returns a dict of numpy arrays, one
entry per point, and its angles are in radians:

```python
import numpy as np

table = volar.grid("plane.avl", {"alpha": [-4, 0, 4, 8], "elevator": [0]})
for alpha, cl, cd in zip(np.degrees(table["alpha"]), table["CL"], table["CD"]):
    print(f"{alpha:4.0f} {cl:7.4f} {cd:8.5f}")
```

```text
  -4 -0.0414  0.00876
   0  0.3964  0.01116
   4  0.8320  0.02053
   8  1.2617  0.03659
```

To plot it: `import matplotlib.pyplot as plt; plt.plot(table["CD"],
table["CL"]); plt.show()`. A `pandas.DataFrame(table)` works too.

The lift goes on rising in a straight line past the angle where a real wing
stalls: the `.avl` file says nothing about that. `volar.stall_polar` works it
out when you give it measured data of the wing's sections.

## 5. See whether it is stable

The stability derivatives say how the forces and moments change with the angles
and the rotation rates. `CLa` is the change of the lift with the angle of
attack, `Cma` of the pitching moment, both per radian:

```python
answer = volar.derivatives("plane.avl")
d = answer["derivatives"]
print("CLa:", round(d["CLa"], 3))
print("Cma:", round(d["Cma"], 3))
print(f"static margin: {100 * answer['static_margin']:.1f} % of the chord")
```

```text
CLa: 6.265
Cma: -2.777
static margin: 44.3 % of the chord
```

A negative `Cma` turns the nose back down after a gust: the airplane is stable
in pitch. The static margin says the same as a distance: how far the center of
gravity is ahead of the neutral point, the place where that would stop.

`volar.modes` goes a step further. It finds the natural motions of the airplane
after a disturbance, from the derivatives and the masses:

```python
for mode in volar.modes("plane.avl")["modes"]:
    if mode["im"] < 0:
        continue  # the other half of an oscillation's pair
    if mode["time_to_half"]:
        dies = f"halves in {mode['time_to_half']:.2f} s"
    else:
        dies = f"doubles in {mode['time_to_double']:.2f} s"
    print(f"{mode['name']:12} {dies}")
```

```text
roll         halves in 0.05 s
short_period halves in 0.10 s
dutch_roll   halves in 2.78 s
phugoid      halves in 106.95 s
spiral       doubles in 40.72 s
```

Four of the five motions die out. The spiral, a slow roll into a turn, grows,
but takes 41 seconds to double, which leaves a pilot plenty of time.

The motions also change with the place of the center of gravity. `volar.locus`
trims the airplane again at each place, and finds where between them a
motion starts to grow:

```python
places = np.linspace(0, 0.6, 4)
for change in volar.locus("plane.avl", cg=places, crossings=True)["crossings"]:
    print(f"{change['name']} turns {change['turns']} at {change['value']:.3f}")
print("neutral point:", round(answer["neutral_point"], 3))
```

```text
phugoid turns unstable at 0.469
neutral point: 0.468
```

With the center of gravity any further aft the airplane is unstable in pitch.
That is almost the neutral point from before, which belongs to the airplane as
trimmed with its center of gravity at 0.025.

A root locus shows all of it at once: every motion is a point in the plane of
its growth rate (across) and its frequency (up), and the points move as the
center of gravity does. `volar.modes` gives the points at each place, and
`volar.track_modes` says which point goes on from which, so that each motion
becomes one line:

```python
places = np.linspace(0, 0.6, 13)
answers = [volar.modes("plane.avl", cg=place) for place in places]
lines = []
for track in zip(*volar.track_modes(answers)):
    modes = [answer["modes"][k] for answer, k in zip(answers, track)]
    lines.append((modes[0]["name"], [complex(m["re"], m["im"]) for m in modes]))
for name, roots in lines:
    print(f"{name:12} from {roots[0]:14.2f} to {roots[-1]:14.2f}")
```

```text
roll         from   -12.90+0.00j to   -12.92+0.00j
short_period from    -7.09+6.91j to    -2.36+0.00j
short_period from    -7.09-6.91j to   -10.58+0.00j
dutch_roll   from    -0.25+2.01j to    -0.21+1.93j
dutch_roll   from    -0.25-2.01j to    -0.21-1.93j
phugoid      from    -0.01+0.53j to     0.43+0.00j
phugoid      from    -0.01-0.53j to    -0.71+0.00j
spiral       from     0.02+0.00j to     0.01+0.00j
```

The two halves of the short period start as a pair, `+6.91j` and `-6.91j`, and
end as two motions without a frequency: the pair met on the axis and split. So
did the phugoid's, and the half that went right, to a growth rate of `0.43`,
is the instability found above. To plot the
lines, with `pip install matplotlib`:

```py
import matplotlib.pyplot as plt

for name, roots in lines:
    plt.plot(np.real(roots), np.imag(roots), ".-", label=name)
plt.xlabel("growth rate, 1/s")
plt.ylabel("frequency, rad/s")
plt.legend(loc="upper left")
plt.show()
```

The slanted pieces next to the axis are the step in which a pair split.

To see a motion, move a control: this is the pitch angle, in degrees, after
the elevator goes up by one degree and stays there.

```python
motion = volar.response("plane.avl", control="elevator", step=-1)
for seconds in [0, 1, 2, 4]:
    row = np.searchsorted(motion["t"], seconds)
    print(seconds, "s:", round(np.degrees(motion["theta"][row]), 1) + 0.0)
```

```text
0 s: 0.0
1 s: 5.0
2 s: 9.0
4 s: 10.5
```

## 6. Change the design

A sweep file lists what to change in the model and what to write down for each
point. This one raises the wing tips, from flat to a foot and a half (the sample
has half a foot), and looks at the spiral again:

```python
text = """
[sweep]
model = "plane.avl"
mass = "plane.mass"
run = "plane.run"

[[parameter]]
path = "WING.section2.zle"     # the height of the wing's second section
values = [0.0, 0.5, 1.0, 1.5]

[output]
columns = ["CD", "spiral.re", "dutch_roll.zeta"]
"""
with open("dihedral.toml", "w") as f:
    f.write(text)

table = volar.sweep("dihedral.toml")
for k, height in enumerate(table["WING.section2.zle"]):
    spiral, damping = table["spiral.re"][k], table["dutch_roll.zeta"][k]
    print(f"{height:3.1f} ft  spiral {spiral:7.4f}  dutch roll damping {damping:6.3f}")
```

```text
0.0 ft  spiral  0.0695  dutch roll damping  0.157
0.5 ft  spiral  0.0170  dutch roll damping  0.123
1.0 ft  spiral -0.0279  dutch roll damping  0.097
1.5 ft  spiral -0.0661  dutch roll damping  0.079
```

A negative `spiral.re` is a spiral that dies out. More dihedral cures the
spiral and takes damping from the dutch roll, a trade every airplane designer
meets. The model file itself is not changed.

[Sweep files](sweep.md) describes everything a sweep can change and list.

## 7. Write an airplane of your own

An `.avl` file is plain text: some numbers about the whole airplane, then each
surface by its sections, from the middle to the tip. This is a model glider in
meters, a wing of 1.6 m span and a tail with an elevator above and behind it:

```python
text = """glider
0.0                     ! Mach number
0  0  0.0               ! no symmetry planes
0.32  0.2  1.6          ! area, chord and span the coefficients are about
0.05  0.0  0.0          ! x y z the moments are about

SURFACE
Wing
8  1.0  12  -2.0        ! vortices along the chord and the span, and spacing
YDUPLICATE
0.0
#  x    y    z     chord  incidence
SECTION
0.0  0.0  0.0   0.2  2.0
NACA
2412
SECTION
0.0  0.8  0.05  0.2  2.0
NACA
2412

SURFACE
Tail
6  1.0  8  -2.0
YDUPLICATE
0.0
SECTION
0.7  0.0   0.25  0.1  0.0
CONTROL
elevator  1.0  0.6  0 0 0  1.0
SECTION
0.7  0.25  0.25  0.1  0.0
CONTROL
elevator  1.0  0.6  0 0 0  1.0
"""
with open("glider.avl", "w") as f:
    f.write(text)

report = volar.check("glider.avl")
print(report["status"], report["surfaces"], "surfaces,", report["warnings"])
```

```text
loaded 4 surfaces, []
```

x points aft and y to the right. Each section gives the place of its leading
edge, its chord and its angle; `YDUPLICATE` adds the mirror image, so two
surfaces become four. `CONTROL` makes the last 40 % of the chord (from 0.6) an
elevator. `volar.check` reads the file as a solve would, without solving it,
and says what is wrong with it: here nothing.

The run file says what should drive what. Here the angle of attack finds the
lift coefficient and the elevator takes the pitching moment away:

```python
run = """
 Run case  1:  glide

 alpha     ->  CL          =  0.5
 beta      ->  beta        =  0.0
 pb/2V     ->  pb/2V       =  0.0
 qc/2V     ->  qc/2V       =  0.0
 rb/2V     ->  rb/2V       =  0.0
 elevator  ->  Cm pitchmom =  0.0

 X_cg      =   0.05
"""
with open("glider.run", "w") as f:
    f.write(run)

for place in [0.05, 0.08, 0.11]:
    case = volar.solve("glider.avl", cg=place)
    margin = volar.derivatives("glider.avl", cg=place)["static_margin"]
    elevator = case["controls"][0]["deflection"]
    print(f"center of gravity {place:.2f} m  elevator {elevator:5.2f} deg  margin {100 * margin:4.1f} %")
```

```text
center of gravity 0.05 m  elevator -2.67 deg  margin 31.0 %
center of gravity 0.08 m  elevator  0.42 deg  margin 16.0 %
center of gravity 0.11 m  elevator  3.54 deg  margin  1.0 %
```

At 0.08 m the glider balances with its elevator near zero, and keeps a margin
of 16 % there. Three centimeters further aft it has almost none left.

Every variable of the airplane needs its line. Do not leave `X_cg` out of a run
file: AVL, and VOLAR with it, then takes 0, not the place in the `.avl` file.
`volar.check` says so under `run`, with what else it finds in the run file.

[AVL's limits](avl-limits.md) lists what AVL does with a file that is too long
or not quite right.

## 8. How slowly can it fly?

At a steady speed the lift is the weight, so the slowest flight is the one at the
largest lift coefficient. Two things can end it: the wing stalls, or the elevator
reaches its stop and can't raise the nose further. Which one comes first depends on
the center of gravity.

For the stall VOLAR needs the lift and drag of the wing's section, from a wind
tunnel or a program such as XFOIL. These made-up numbers stand for a section that
stalls near 12 degrees. `glider.polars` says which surface they belong to: section 1
and section 2 of the wing. The tail has none and stays without a stall. The
two lines added to the run file give the Reynolds number:

```python
angles = [-12, -8, -4, 0, 4, 8, 10, 12, 14, 16, 20]
lift = [-0.85, -0.62, -0.20, 0.24, 0.68, 1.04, 1.17, 1.25, 1.24, 1.16, 1.00]
drag = [0.045, 0.020, 0.012, 0.011, 0.012, 0.017, 0.022, 0.032, 0.050, 0.080, 0.160]
with open("section.csv", "w") as f:
    print("re,mach,alpha,cl,cd,cm", file=f)
    for reynolds in [100000, 200000]:
        for alpha, cl, cd in zip(angles, lift, drag):
            print(f"{reynolds},0,{alpha},{cl},{cd},-0.05", file=f)
with open("glider.polars", "w") as f:
    f.write("Wing, 1, section.csv\nWing, 2, section.csv\n")
with open("glider.run", "a") as f:
    f.write(" velocity = 8.0 m/s\n density = 1.225 kg/m^3\n")

loadings = [0.02, 0.05, 0.08, 0.11]
setup = volar.load("glider.avl").prepare()
curves = setup.stall(
    np.radians(range(17)),
    polars="glider.polars",
    cm_zero=("elevator", -10, 15),
    xyz_ref=[[x, 0, 0] for x in loadings],
)
for x, curve in zip(loadings, curves):
    stall, held = curve["CLmax"], curve["stops"]["CLmax"]
    speed = np.sqrt(2 * 0.5 * 9.81 / (1.225 * 0.32 * held["CL"]))
    margin = volar.derivatives("glider.avl", cg=x)["static_margin"]
    print(f"{x:.2f} m  margin {100 * margin:4.1f} %  stall at CL {stall['CL']:.2f}"
          f"  held {held['CL']:.2f} at {np.degrees(held['alpha']):2.0f} deg  {speed:.1f} m/s")
```

```text
0.02 m  margin 46.0 %  stall at CL 1.09  held 0.67 at  5 deg  6.1 m/s
0.05 m  margin 31.0 %  stall at CL 1.13  held 0.91 at  8 deg  5.3 m/s
0.08 m  margin 16.0 %  stall at CL 1.18  held 1.17 at 13 deg  4.6 m/s
0.11 m  margin  1.0 %  stall at CL 1.23  held 1.23 at 14 deg  4.5 m/s
```

`prepare` gets the airplane ready once, and `setup.stall` then follows it over the
angles of attack, here 0 to 16 degrees and in radians, as a prepared setup takes all its
angles. `cm_zero` turns the elevator so that the glider balances at every angle, and
gives its stops, 10 degrees up and 15 down. `CLmax` is the largest lift without
the stops, and the one under `stops` the largest that the elevator can hold. The
speed is that of a glider of 0.5 kg with 0.32 m² of wing.

With the weight at 0.11 m the stall ends it, with the elevator only 4 degrees up.
At 0.08 m the stall and the stop come nearly together. Further forward the elevator is at
its stop long before the wing stalls: at 0.02 m the glider can't fly slower than
6.1 m/s, although its wing would carry it at 4.8. That is the forward limit of the
center of gravity, as the static margin is the one aft: with this elevator nothing
is won ahead of 0.08 m, where the margin is 16 %.

On the command line `volar stall` prints the same with `--cg 0.02:0.11:4` and
`--cm-zero elevator=-10:15`
([a recipe](cli-recipes.md#what-does-a-forward-center-of-gravity-cost-in-lift)).

## What next

- `help(volar.solve)` prints everything a function takes and returns.
- The package's [own page](../python/volar-py/README.md) has the loads for a
  structure, the pressures, section polars, stall and gain and phase of
  dampers.
- [Trim](trim.md), [polars](polars.md) and [dynamics](dynamics.md) explain how
  VOLAR works its numbers out and where they come from in AVL.
- The [recipes](cli-recipes.md) do the same from the command line.
