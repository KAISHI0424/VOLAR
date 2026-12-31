#!/usr/bin/env python3
"""Plot `volar modes --locus` files in one complex plane with matplotlib.

Not run in CI but for `--points`. Usage (the lines docs/cli-recipes.md shows):

    volar modes supra.avl --locus full.csv
    volar modes supra.avl --approximate --locus approximate.csv
    python3 tools/plot/plot_modes_locus.py full.csv approximate.csv
    python3 tools/plot/plot_modes_locus.py full.csv approximate.csv --save locus.png
    python3 tools/plot/plot_modes_locus.py full.csv --levels dutch-roll,B,I

Every file's roots go into one plot: one colour per run case and one marker
per system (`full`, `approximate`, `full+rate-terms`, ...), as the files'
`system` column names it; a file without that column holds the full system.
`--save FILE` writes the figure to FILE (any format matplotlib knows by its
extension) instead of showing it. `--points` prints the points as JSON
instead of plotting them, which needs no matplotlib. `--levels
MODE,CATEGORY,CLASS` shades the plane by the flying-qualities level of
MIL-F-8785C that a short period or a Dutch roll there has (hq_limits.py).
"""

import csv
import json
import sys

import hq_limits

MARKERS = ["o", "x", "s", "^", "D", "v", "+", "*"]


def read_points(paths):
    """The rows of the files, in order: dicts with `case`, `system`, `sigma`
    and `omega`. Raises ValueError for a file `volar modes --locus` did not
    write."""
    points = []
    for path in paths:
        with open(path, encoding="utf-8", newline="") as f:
            rows = csv.reader(f)
            head = next(rows, None)
            if head not in (["case", "sigma", "omega"], ["case", "sigma", "omega", "system"]):
                raise ValueError(f"{path}: not a file of volar modes --locus")
            for row in rows:
                if len(row) != len(head):
                    raise ValueError(f"{path}: line {rows.line_num}: {len(row)} values, not {len(head)}")
                try:
                    case, sigma, omega = int(row[0]), float(row[1]), float(row[2])
                except ValueError as e:
                    raise ValueError(f"{path}: line {rows.line_num}: {e}") from None
                system = row[3] if len(row) == 4 else "full"
                points.append({"case": case, "system": system, "sigma": sigma, "omega": omega})
    return points


def series(points):
    """The points by (case, system), both in order of appearance."""
    groups = {}
    for p in points:
        groups.setdefault((p["case"], p["system"]), []).append((p["sigma"], p["omega"]))
    return groups


def plot(points, save, levels=None):
    import matplotlib.pyplot as plt

    cases = list(dict.fromkeys(p["case"] for p in points))
    systems = list(dict.fromkeys(p["system"] for p in points))
    # Ten colours that differ clearly, or a scale over more cases than that.
    if len(cases) <= 10:
        colours = {c: plt.get_cmap("tab10")(k) for k, c in enumerate(cases)}
    else:
        colours = {c: plt.get_cmap("viridis")(k / (len(cases) - 1)) for k, c in enumerate(cases)}
    for (case, system), roots in series(points).items():
        marker = MARKERS[systems.index(system) % len(MARKERS)]
        open_marker = {} if marker in "x+" else {"markerfacecolor": "none"}
        plt.plot(
            [r[0] for r in roots],
            [r[1] for r in roots],
            linestyle="none",
            marker=marker,
            color=colours[case],
            label=f"case {case}, {system}",
            **open_marker,
        )
    plt.axvline(0, color="0.7", linewidth=0.8, zorder=0)
    plt.xlabel("real")
    plt.ylabel("imaginary")
    plt.title("eigenvalues")
    if levels is not None:
        hq_limits.shade(plt.gca(), levels)
    if points:
        # The best place is slow to find over the shades.
        plt.legend(loc="best" if levels is None else "upper left")
    if save is None:
        plt.show()
    else:
        plt.savefig(save)


def main(argv):
    try:
        argv, levels = hq_limits.taken(argv)
    except ValueError as e:
        print(f"plot_modes_locus.py: {e}", file=sys.stderr)
        return 2
    save = None
    if "--save" in argv:
        k = argv.index("--save")
        if k + 1 >= len(argv):
            print("--save needs a file name", file=sys.stderr)
            return 2
        save = argv[k + 1]
        del argv[k : k + 2]
    only_points = "--points" in argv
    paths = [a for a in argv[1:] if a != "--points"]
    if not paths:
        print(__doc__)
        return 2
    try:
        points = read_points(paths)
    except (OSError, ValueError) as e:
        print(f"plot_modes_locus.py: {e}", file=sys.stderr)
        return 1
    if only_points:
        print(json.dumps(points))
    else:
        plot(points, save, levels)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
