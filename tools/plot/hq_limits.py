#!/usr/bin/env python3
"""The flying-qualities levels of MIL-F-8785C in the complex plane.

`plot_modes_locus.py --levels` and `plot_json.py --levels` shade the plane
with them. They take MODE,CATEGORY,CLASS: `short-period` or `dutch-roll`, a
flight-phase category A, B or C, and an aircraft class I, II-L, II-C, III or
IV. The limits are those of `volar modes --levels` (volar_dyn::hq): Table IV
for the short period's damping (its frequency has limits too, which need the
lift slope: `volar modes --levels` prints that level), and Table VI for the
Dutch roll without the rise of its last footnote, which needs the ratio of
roll to sideslip.

    python3 tools/plot/hq_limits.py dutch-roll,A,IV -0.5,2 -0.1,2

prints the level of each root `real,imaginary` (rad/s): 1, 2, 3, or 4 for one
below Level 3.
"""

import math
import sys

MODES = ("short-period", "dutch-roll")
CATEGORIES = ("A", "B", "C")
CLASSES = ("I", "II-L", "II-C", "III", "IV")


def limits(text):
    """The function (damping ratio, natural frequency) -> level of
    `text`, MODE,CATEGORY,CLASS. Raises ValueError for another text."""
    parts = text.split(",")
    if len(parts) != 3:
        raise ValueError(f"--levels {text}: not MODE,CATEGORY,CLASS, such as dutch-roll,A,IV")
    mode, category, kind = parts
    # `volar modes --levels` takes IIL and IIC too.
    kind = {"IIL": "II-L", "IIC": "II-C"}.get(kind, kind)
    for what, name, names in [
        ("mode", mode, MODES),
        ("category", category, CATEGORIES),
        ("class", kind, CLASSES),
    ]:
        if name not in names:
            raise ValueError(f"--levels {text}: no {what} {name!r}, only {', '.join(names)}")
    if mode == "short-period":
        # The table's most damping, 1.3 and 2.0, is no oscillation's.
        one, two = (0.30, 0.20) if category == "B" else (0.35, 0.25)
        tests = [
            lambda zeta, omega: zeta >= one,
            lambda zeta, omega: zeta >= two,
            lambda zeta, omega: zeta >= 0.15,
        ]
    else:
        quick = (category == "A" and kind in ("I", "IV")) or (category == "C" and kind in ("I", "II-C", "IV"))
        if category == "A":
            damping, product = 0.19, 0.35
        else:
            damping, product = 0.08, 0.10 if category == "C" and kind in ("II-L", "III") else 0.15

        def least(z, zw, w):
            # The footnote of Class III: 0.7 is the most damping it needs.
            return lambda zeta, omega: omega >= w and (
                (zeta >= z and zeta * omega >= zw) or (kind == "III" and zeta >= 0.7)
            )

        tests = [least(damping, product, 1.0 if quick else 0.4), least(0.02, 0.05, 0.4), least(0.0, 0.0, 0.4)]

    def level(zeta, omega):
        return next((k for k, passes in enumerate(tests, 1) if passes(zeta, omega)), 4)

    return level


def level_at(level, sigma, omega):
    """The level of an oscillation with the root `sigma` +- i `omega`."""
    size = math.sqrt(sigma * sigma + omega * omega)
    return level(-sigma / size, size) if size > 0 else 4


def shade(axes, text):
    """Shades what the axes show by level, the best the lightest, with a key."""
    from matplotlib.colors import ListedColormap
    from matplotlib.patches import Patch

    level = limits(text)
    (left, right), (low, high) = axes.get_xlim(), axes.get_ylim()
    n = 800
    along = [left + (right - left) * k / (n - 1) for k in range(n)]
    up = [low + (high - low) * k / (n - 1) for k in range(n)]
    greys = ["#ffffff", "#ebebeb", "#d2d2d2", "#b4b4b4"]
    axes.pcolormesh(
        along,
        up,
        [[level_at(level, x, y) for x in along] for y in up],
        cmap=ListedColormap(greys),
        vmin=0.5,
        vmax=4.5,
        shading="nearest",
        zorder=-1,
        rasterized=True,
    )
    axes.set_xlim(left, right)
    axes.set_ylim(low, high)
    names = ["Level 1", "Level 2", "Level 3", "below Level 3"]
    key = axes.legend(
        handles=[Patch(facecolor=g, edgecolor="0.5", label=name) for g, name in zip(greys, names)],
        title=f"MIL-F-8785C, {text}",
        loc="upper center",
        bbox_to_anchor=(0.5, -0.17),
        ncols=4,
        fontsize="small",
    )
    # Under the plot, where it hides no root; the curves' own key comes next.
    axes.figure.subplots_adjust(bottom=0.27)
    axes.add_artist(key)


def taken(argv):
    """`argv` without `--levels WHAT`, and WHAT or None. Raises ValueError for
    a WHAT that is none."""
    argv = list(argv)
    if "--levels" not in argv:
        return argv, None
    k = argv.index("--levels")
    if k + 1 >= len(argv):
        raise ValueError("--levels needs MODE,CATEGORY,CLASS, such as dutch-roll,A,IV")
    text = argv[k + 1]
    limits(text)
    del argv[k : k + 2]
    return argv, text


def main(argv):
    if len(argv) < 2:
        print(__doc__)
        return 2
    try:
        level = limits(argv[1])
        roots = [tuple(map(float, a.split(","))) for a in argv[2:]]
        for sigma, omega in roots:
            print(level_at(level, sigma, omega))
    except ValueError as e:
        print(f"hq_limits.py: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
