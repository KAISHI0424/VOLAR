#!/usr/bin/env python3
"""Plot `volar response --json` or `volar locus --json` output with matplotlib.

Not run in CI. Usage (the lines docs/cli-recipes.md shows):

    volar response test-polars.avl --control elevator --step 1 --time 1 --json -q > r.json
    python3 tools/plot/plot_json.py r.json theta q
    volar locus test-polars.avl --speed 20:40:3 --json -q > l.json
    python3 tools/plot/plot_json.py l.json
    python3 tools/plot/plot_json.py l.json --save locus.png
    python3 tools/plot/plot_json.py l.json --levels short-period,B,I

A response file plots the named columns (default: every state) against
`t`. A locus file (it has a `parameter`) plots each mode's eigenvalues
(`re1`/`im1`, `re2`/`im2`, ...) in the complex plane; missing values
(null, the table's `-`) are skipped. `--save FILE` writes the figure to
FILE (any format matplotlib knows by its extension) instead of showing it.
`--levels MODE,CATEGORY,CLASS` shades the plane of a locus by the
flying-qualities level of MIL-F-8785C that a short period or a Dutch roll
there has (hq_limits.py).
"""

import json
import sys

import hq_limits
import matplotlib.pyplot as plt


def main(argv):
    try:
        argv, levels = hq_limits.taken(argv)
    except ValueError as e:
        print(f"plot_json.py: {e}", file=sys.stderr)
        return 2
    save = None
    if "--save" in argv:
        k = argv.index("--save")
        if k + 1 >= len(argv):
            print("--save needs a file name", file=sys.stderr)
            return 2
        save = argv[k + 1]
        del argv[k : k + 2]
    if len(argv) < 2:
        print(__doc__)
        return 2
    with open(argv[1], encoding="utf-8") as f:
        v = json.load(f)
    columns = v["columns"]
    series = v["series"]
    if levels is not None and "parameter" not in v:
        print("plot_json.py: --levels is for a locus file, not a response", file=sys.stderr)
        return 2
    if "parameter" in v:
        modes = (len(columns) - 1) // 2
        for k in range(1, modes + 1):
            pairs = [
                (re, im)
                for re, im in zip(series[f"re{k}"], series[f"im{k}"])
                if re is not None and im is not None
            ]
            plt.plot([p[0] for p in pairs], [p[1] for p in pairs], ".-", label=f"mode {k}")
        plt.xlabel("real")
        plt.ylabel("imaginary")
        plt.title(f"root locus over {v['parameter']}")
    else:
        names = argv[2:] or columns[1:]
        for name in names:
            plt.plot(series["t"], series[name], label=name)
        plt.xlabel("t")
        plt.title(f"{v['file']} run case {v['case']}")
    plt.grid(True)
    if levels is not None:
        hq_limits.shade(plt.gca(), levels)
    # The best place is slow to find over the shades.
    plt.legend(loc="best" if levels is None else "upper left")
    if save:
        plt.savefig(save)
    else:
        plt.show()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
