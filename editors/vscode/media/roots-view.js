// T2845: the root locus plot (media/roots.js) as SVG markup in the editor's
// colours, for the size of the panel, with the places of its roots for the
// mouse. Free of the DOM, for the unit tests.

import { hoverNumber } from "./numbers.js";
import { NARROW, TICK_LETTER, axesSvg, pathOf, pictureFile, placeTexts, tickLabel } from "./plot-frame.js";
import { cutLine } from "./plot-zoom.js";
import {
  LEVELS,
  LOWER,
  PARAMETERS,
  caseColour,
  hertzAxis,
  levelSpans,
  lowerCurves,
  pairOf,
  numbered,
  rootAxes,
} from "./roots.js";
import { ticksOf } from "./trefftz.js";

const TPI = 6.2831853071795864769;
const MARGIN = { left: 60, right: 64, top: 12, bottom: 44 };
/**
 * T3672: the margin at the right of a narrow picture, which has no axis in
 * cycles there: its room makes the roots' plot larger.
 */
const NARROW_RIGHT = 18;
/** T3290: the height of the plot under the roots. */
const LOWER_HEIGHT = 180;

/** A mode's name in words: `dutch_roll` as "Dutch roll". */
const modeName = (r) => (typeof r.name === "string" ? r.name.replace(/_/g, " ").replace(/^dutch/, "Dutch") : "mode");

/**
 * T3293: the curves of a sweep as a table for a spreadsheet (RFC 4180): a row
 * per swept value and mode, of a pair only the one above as in the plot, whose
 * damping ratio and natural frequency a real root has none of; T3335: with the
 * levels, each mode's (1, 2, 3 or "worse").
 */
export function curvesCsv(curves) {
  const cell = (v) => (/[",\r\n]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v);
  const [damping, frequency] = ["damping", "frequency"].map((key) => LOWER.find(([k]) => k === key)[2]);
  const rows = [...curves.dots]
    .sort((a, b) => a.row - b.row || a.mode - b.mode)
    .map((p) => [
      ...[p.value, modeName(p), p.re, Math.max(p.im, 0), frequency(p) ?? "", damping(p) ?? ""],
      ...(curves.levels === null ? [] : [p.level === null ? "" : p.level === 3 ? "worse" : p.level + 1]),
    ]);
  const names = [
    ...[curves.name, "mode", "sigma (1/s)", "omega (rad/s)", "natural frequency (rad/s)", "damping ratio"],
    ...(curves.levels === null ? [] : ["level"]),
  ];
  return [names, ...rows].map((r) => `${r.map((v) => cell(String(v))).join(",")}\r\n`).join("");
}

/** T3294: the ring where a mode turns unstable or stable. */
const ring = (x, y, colour) => `<circle class="crossing ${colour}" cx="${x.toFixed(2)}" cy="${y.toFixed(2)}" r="6"/>`;

/** T3774: the diamond where an oscillation parts into two real modes, or two join. */
const joint = (x, y, colour) =>
  `<path class="joint ${colour}" d="M ${x.toFixed(2)} ${(y - 5).toFixed(2)} l 5 5 l -5 5 l -5 -5 z"/>`;

/**
 * T3335: the mark of a dot below Level 1 at (`x`, `y`): a square at level 2, a
 * triangle at level 3, a cross where it is worse; "" at level 1 or without one.
 */
function levelMark(x, y, level, colour) {
  const at = `M ${x.toFixed(2)} ${y.toFixed(2)}`;
  const shape = ["", "m -3 -3 h 6 v 6 h -6 z", "m 0 -4 l 4 7 h -8 z", "m -3 -3 l 6 6 m 0 -6 l -6 6"][level ?? 0];
  return shape === "" ? "" : `<path class="level l${level + 1} ${colour}" d="${at} ${shape}"/>`;
}

/**
 * T3335: the lines on the levels of `curves`: what they are for and what the
 * marks stand for, and each mode's levels over the swept value as `volar locus
 * --levels` prints them, with the values at which it changes them; none
 * without levels.
 */
export function levelLines(curves) {
  const given = curves?.levels ?? null;
  if (given === null) {
    return [];
  }
  const place = ({ from, to }) =>
    from === to ? `at ${hoverNumber(from)}` : `from ${hoverNumber(from)} to ${hoverNumber(to)}`;
  return [
    `MIL-F-8785C levels over ${curves.name}, category ${given.category}, class ${given.class.replace(/^II(?=[LC]$)/, "II-")} (marked: square level 2, triangle level 3, cross worse)`,
    ...levelSpans(curves).map(([name, spans]) => {
      // T3339: the values between the dots at which it changes them.
      const at = curves.changes.filter((c) => c.name === name).map((c) => hoverNumber(c.value));
      const found = at.length === 0 ? "" : `; it changes at ${at.join(", ")}`;
      return `the ${modeName({ name })}: ${spans.map((s) => `${LEVELS[s.level][1]} ${place(s)}`).join(", ")}${found}`;
    }),
  ];
}

/**
 * T3290: the plot of `lower` (lowerCurves) in `box`, `beside` pixels from the
 * picture's right edge, in `colour`: its markup and `dots`, where its points
 * are: `{x, y, dot, low: true}`. Each line has its
 * mode's name beside one of its points, the last one if there is room.
 */
function lowerSvg(lower, { beside, ...box }, colour, xName, levelOf, isFilter) {
  const { x, y } = lower;
  const across = (v) => box.left + ((v - x.min) / (x.max - x.min)) * (box.right - box.left);
  const up = (v) => box.bottom - ((v - y.min) / (y.max - y.min)) * (box.bottom - box.top);
  const at = lower.lines.map((l) => l.map((p) => ({ ...p, x: across(p.value), y: up(p.y) })));
  const dots = at.flat().map((p) => ({ x: p.x, y: p.y, dot: p.dot, low: true }));
  const labels = at.flatMap((l) => {
    const end = l.at(-1);
    const named = l.filter((p) => p.name === end.name).reverse();
    return typeof end.name === "string" ? [{ text: modeName(end), at: named.map((p) => [p.x, p.y]) }] : [];
  });
  const places = placeTexts(labels, { area: box, gap: 6, circles: dots });
  const markup = [
    ...axesSvg(box, {
      xs: ticksOf(x).map((v) => ({ at: across(v), label: tickLabel(v, x.step) })),
      ys: ticksOf(y).map((v) => ({ at: up(v), label: tickLabel(v, y.step) })),
      // T3444: a narrow panel leaves the loop's filter and servo to the words above it.
      xName:
        xName.length * TICK_LETTER <= box.right - box.left + 2 * Math.min(MARGIN.left, beside)
          ? xName
          : xName.replace(/ \(.*\)$/, ""),
      yName: lower.name,
    }),
    `<path class="axis zero" d="M ${box.left} ${up(0).toFixed(2)} H ${box.right}"/>`,
    ...at
      .filter((l) => l.length > 1)
      .map((l) => `<path class="curve lower ${colour}" d="${pathOf(l.map((p) => [p.x, p.y]))}"/>`),
    ...dots.map((d) => bead(d, `lower ${colour}`, isFilter(d.dot), 1)),
    ...dots.map((d) => levelMark(d.x, d.y, levelOf(d.dot), colour)),
    ...lower.marks.map((m) => ring(across(m.value), up(m.y), colour)),
    ...labels.flatMap(({ text }, k) =>
      places[k] === null
        ? []
        : [`<text class="name" x="${places[k][0].toFixed(2)}" y="${places[k][1].toFixed(2)}">${text}</text>`],
    ),
  ];
  return { markup, dots };
}

/**
 * The plot of `cases` (rootCases), `size` pixels large: its SVG and
 * `points`, where each root is: `{x, y, case, root}`, both indices from 0.
 * One scale for sigma and omega, as AVL draws it. `axes` are rootAxes'
 * unless given. T2846: `overlay`, roots `{case, re, im}` of a file, are
 * plus signs in their cases' colours, and `selected` ({case, root}, as in
 * `points`) has a larger one over it; `outside` counts the overlay's roots
 * past the axes. T2902: `moved` ({case, moves: [{now, from}]}) joins the
 * roots of a run of that case to where another run has the same modes, a
 * small circle; T2916: a line that leaves the axes is cut at their edge.
 * T3285: `curves` (sweepCurves) are lines in their case's colour with a dot
 * for each root, a larger one at the sweep's end; `dots` is where they are:
 * `{x, y, dot}`, its index from 0. T3290: `lower`, a key of LOWER, is drawn
 * against the swept value in a plot under it, its points in `dots` with
 * `low` true. T3294: a ring where a mode of the curves turns unstable or
 * stable, in both. T3672: a narrow picture leaves out the axis in cycles.
 */
export function rootsSvg(
  cases,
  size,
  axes = rootAxes(cases),
  { overlay = [], selected = null, moved = null, curves = null, lower = "" } = {},
) {
  const { x, y } = axes;
  const [w, h] = [x.max - x.min, y.max - y.min];
  const narrow = size.width < NARROW;
  const beside = narrow ? NARROW_RIGHT : MARGIN.right;
  const wide = Math.max(40, size.width - MARGIN.left - beside);
  const high = Math.max(40, size.height - MARGIN.top - MARGIN.bottom);
  const scale = Math.min(wide / w, high / h);
  const box = {
    left: MARGIN.left,
    right: MARGIN.left + scale * w,
    top: MARGIN.top,
    bottom: MARGIN.top + scale * h,
  };
  const at = (re, im) => [box.left + scale * (re - x.min), box.bottom - scale * (im - y.min)];
  const line = (from, to) => `M ${from.map((v) => v.toFixed(2)).join(" ")} L ${to.map((v) => v.toFixed(2)).join(" ")}`;
  // AVL's grid has a line at every half step too.
  const between = (axis) =>
    ticksOf(axis)
      .slice(0, -1)
      .map((v) => v + axis.step / 2);
  const halves = [
    ...between(x).map((v) => line(at(v, y.min), at(v, y.max))),
    ...between(y).map((v) => line(at(x.min, v), at(x.max, v))),
  ];
  const zeros = [
    ...(y.min <= 0 && y.max >= 0 ? [line(at(x.min, 0), at(x.max, 0))] : []),
    ...(x.min <= 0 && x.max >= 0 ? [line(at(0, y.min), at(0, y.max))] : []),
  ];
  const hz = hertzAxis(y);
  const shown = (r) => r.re >= x.min && r.re <= x.max && r.im <= y.max && r.im >= Math.min(y.min, 0) - 1e-4;
  const plus = ([px, py], s) =>
    `M ${(px - s).toFixed(2)} ${py.toFixed(2)} h ${2 * s} M ${px.toFixed(2)} ${(py - s).toFixed(2)} v ${2 * s}`;
  const others = overlay.filter((r) => r.im >= -1e-4);
  const crosses = others
    .filter(shown)
    .map((r) => `<path class="root over c${caseColour(r.case)}" d="${plus(at(r.re, r.im), 5)}"/>`);
  const lines = (moved?.moves ?? []).flatMap(({ now, from }) => {
    const cut = cutLine(from, now, { x, y: { min: Math.min(y.min, 0) - 1e-4, max: y.max } });
    if (cut === null) {
      return [];
    }
    const [cx, cy] = at(...from).map((v) => v.toFixed(2));
    const colour = `c${caseColour(moved.case)}`;
    return [
      `<path class="moved ${colour}" d="${line(...cut.map((p) => at(...p)))}"/>` +
        (shown({ re: from[0], im: from[1] }) ? `<circle class="moved ${colour}" cx="${cx}" cy="${cy}" r="2.5"/>` : ""),
    ];
  });
  const curveColour = curves === null ? "" : `c${caseColour(curves.case)}`;
  const inside = { x, y: { min: Math.min(y.min, 0) - 1e-4, max: y.max } };
  const swept = (curves?.lines ?? []).flatMap((l) => {
    const parts = l.slice(1).flatMap((p, k) => {
      const cut = cutLine([l[k].re, l[k].im], [p.re, p.im], inside);
      return cut === null ? [] : [line(...cut.map((q) => at(...q)))];
    });
    return parts.length === 0 ? [] : [`<path class="curve ${curveColour}" d="${parts.join(" ")}"/>`];
  });
  const dots = (curves?.dots ?? []).flatMap((p, dot) => {
    const [px, py] = at(p.re, p.im);
    return shown(p) ? [{ x: px, y: py, dot }] : [];
  });
  const isFilter = (dot) => ownMode(curves.dots[dot]);
  const beads = dots.map((d) => bead(d, curveColour, isFilter(d.dot), curves.dots[d.dot].last ? 3 : 1));
  const below = dots.map((d) => levelMark(d.x, d.y, curves.dots[d.dot].level, curveColour));
  const rings = (curves?.crossings ?? [])
    .map((c) => ({ re: 0, im: c.frequency }))
    .filter(shown)
    .map((p) => ring(...at(p.re, p.im), curveColour));
  const joints = (curves?.meetings ?? [])
    .map((m) => ({ re: m.re, im: 0 }))
    .filter(shown)
    .map((p) => joint(...at(p.re, p.im), curveColour));
  const points = cases.flatMap((c, k) =>
    c.roots.flatMap((r, root) => {
      const [px, py] = at(r.re, r.im);
      return shown(r) ? [{ x: px, y: py, case: k, root }] : [];
    }),
  );
  const numbers = numbered(cases)
    ? placeTexts(
        points.map((p) => ({ text: String(cases[p.case].case), at: [[p.x, p.y]] })),
        // Over the plot's top edge there is room.
        { area: { ...box, top: 0 }, gap: 6, circles: points },
      )
    : [];
  const marks = points.flatMap(({ x: px, y: py, case: k, root }, j) => {
    const c = cases[k];
    const colour = `c${caseColour(c.case)}`;
    const [cx, cy] = [px.toFixed(2), py.toFixed(2)];
    return [
      `<circle class="root ${colour}" cx="${cx}" cy="${cy}" r="4"/>`,
      ...(selected?.case === k && selected.root === root ? [`<path class="selected" d="${plus([px, py], 9)}"/>`] : []),
      ...(numbers[j]
        ? [`<text class="number" x="${numbers[j][0].toFixed(2)}" y="${numbers[j][1].toFixed(2)}">${c.case}</text>`]
        : []),
    ];
  });
  const high1 = Math.ceil(box.bottom + MARGIN.bottom);
  const under =
    curves === null || lower === ""
      ? null
      : lowerSvg(
          lowerCurves(curves, lower),
          { ...box, beside, right: MARGIN.left + wide, top: high1 + 16, bottom: high1 + 16 + LOWER_HEIGHT },
          curveColour,
          curves.name,
          (dot) => curves.dots[dot].level,
          isFilter,
        );
  // T3444: the whole name where the picture is high enough for it.
  const cycles = "omega / 2 pi (cycles/s)";
  const markup = [
    `<path class="grid half" d="${halves.join(" ")}"/>`,
    ...axesSvg(box, {
      xs: ticksOf(x).map((v) => ({ at: at(v, 0)[0], label: tickLabel(v, x.step) })),
      ys: ticksOf(y).map((v) => ({ at: at(0, v)[1], label: tickLabel(v, y.step) })),
      right: narrow ? [] : ticksOf(hz).map((v) => ({ at: at(0, TPI * v)[1], label: tickLabel(v, hz.step) })),
      xName: "sigma (1/s)",
      yName: "omega (rad/s)",
      rightName: narrow ? "" : cycles.length * TICK_LETTER <= high1 ? cycles : "cycles/s",
    }),
    `<path class="axis zero" d="${zeros.join(" ")}"/>`,
    ...crosses,
    ...lines,
    ...swept,
    ...beads,
    ...below,
    ...rings,
    ...joints,
    ...marks,
    ...(under?.markup ?? []),
  ];
  const height = high1 + (under === null ? 0 : 16 + LOWER_HEIGHT + MARGIN.bottom);
  return {
    svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${size.width}" height="${height}" viewBox="0 0 ${size.width} ${height}" role="img" aria-label="Root locus plot">${markup.join("")}</svg>`,
    points,
    dots: [...dots, ...(under?.dots ?? [])],
    height,
    // T2910: the values at the plot's edges, for a box dragged over it.
    area: { box, x: { min: x.min, max: x.max }, y: { min: y.min, max: y.max } },
    outside: others.length - crosses.length,
  };
}

/** A number of the parameter table with PLTPAR's four significant digits; "-" for a missing one. */
export function parameterText(v) {
  return v === null ? "-" : String(Number(v.toPrecision(4)));
}

/** T3672: omega with its cycles, which a narrow plot has no axis for. */
const omegaText = (im) => `${hoverNumber(im)} rad/s${im > 1e-4 ? ` (${hoverNumber(im / TPI)} cycles/s)` : ""}`;

/**
 * T3372: the hover line of a short period or Dutch roll of two real roots, as
 * one motion of the frequency `w` and damping ratio `zeta`; none without them,
 * as when one of the two grows.
 */
const oneMotion = (w, zeta) =>
  [w, zeta].every((v) => typeof v === "number" && Number.isFinite(v))
    ? [`its two real roots as one motion: ${hoverNumber(w)} rad/s, damping ratio ${hoverNumber(zeta)}`]
    : [];

/** The hover text of root `r` of run case `n`: its mode's name, sigma and omega, and the mode's numbers. */
export function rootLines(n, r, apart = "") {
  const name = modeName(r);
  const numbers = [
    ["natural frequency", r.natural_frequency, "rad/s"],
    ["damping ratio", r.damping_ratio, ""],
    ["period", r.period, "s"],
    ["time to half", r.time_to_half, "s"],
    ["time to double", r.time_to_double, "s"],
  ];
  return [
    `Case ${n}${apart === "" ? "" : ` (${apart})`}, ${name}`,
    `sigma ${hoverNumber(r.re)} 1/s, omega ${omegaText(r.im)}`,
    ...numbers
      .filter(([, v]) => typeof v === "number")
      .map(([label, v, unit]) => `${label} ${hoverNumber(v)}${unit === "" ? "" : ` ${unit}`}`),
    ...oneMotion(r.pair_frequency, r.pair_damping_ratio),
  ];
}

/** T3285: the hover text of dot `p` of `curves` (sweepCurves), with its mode's name (T3289). */
export function curveLines(curves, p) {
  const frequency = Math.hypot(p.re, p.im);
  const pair = pairOf(curves.dots ?? [], p);
  return [
    `Case ${curves.case}, ${curves.name} ${hoverNumber(p.value)}${typeof p.name === "string" ? `: ${modeName(p)}` : ""}`,
    `sigma ${hoverNumber(p.re)} 1/s, omega ${omegaText(p.im)}`,
    ...(p.im > 1e-4
      ? [`natural frequency ${hoverNumber(frequency)} rad/s`, `damping ratio ${hoverNumber(-p.re / frequency)}`]
      : oneMotion(pair?.frequency, pair?.damping)),
    ...(p.level === null || p.level === undefined ? [] : [LEVELS[p.level][1]]),
  ];
}

/** T3285: what the plot's heading says of `curves`; "" without any. */
export function curveText(curves) {
  if (curves === null) {
    return "";
  }
  // T3166: what state the speeds of a run with section polars are at.
  const state =
    typeof curves.trims !== "boolean" ? "" : curves.trims ? ", trimmed at each speed" : ", at the run case's trim";
  // T3294: where along it a mode turns unstable or stable again.
  const turns = curves.crossings.map(
    (c, k) => `${k === 0 ? "The" : "the"} ${modeName(c)} turns ${c.turns} at ${hoverNumber(c.value)}`,
  );
  const crossed = turns.length === 0 ? "" : `. ${turns.join(", ")}`;
  // T3774: and where it parts into two real modes, or two join.
  const met = curves.meetings.map((m, k) => {
    const one = `${k === 0 ? "The" : "the"} ${modeName({ name: m.oscillation })}`;
    return `${one} ${m.does === "parts" ? "parts into" : "forms from"} two real modes at ${hoverNumber(m.value)}`;
  });
  const joined = met.length === 0 ? "" : `. ${met.join(", ")}`;
  const own = [
    ["filter", "the washout filter's own mode"],
    ["servo", "the servo's own mode"],
  ].filter(([name]) => curves.dots.some((p) => p.name === name));
  const open = own.length === 0 ? "" : `; open circles: ${own.map(([, words]) => words).join(" and ")}`;
  return `. Curves: case ${curves.case}, ${curves.name} from ${hoverNumber(curves.from)} to ${hoverNumber(curves.to)} (large dots${open})${state}${crossed}${joined}`;
}

/** Whether the dot `p` of a sweep's curve is of a mode that is not the airplane's: a washout filter's or a servo's (T3365). */
const ownMode = (p) => p.name === "filter" || p.name === "servo";

/** The dot `d` of a sweep's curve with these classes and radius; T3347: a mode that is not the airplane's has an open circle. */
const bead = (d, classes, filter, r) =>
  `<circle class="curve ${filter ? "filter " : ""}${classes}" cx="${d.x.toFixed(2)}" cy="${d.y.toFixed(2)}" r="${filter ? r + 1.5 : r}"/>`;

/** The colours of run cases 1 to 8, by plot-frame.js's names (AVL's IRCOLOR order). */
export const CASE_COLOURS = ["red", "orange", "yellow", "green", "cyan", "blue", "purple", "magenta"];

/** The rules of the plot's own classes in a file, from the names' colours (see pictureFile). */
export const rootsStyles = (colour) => [
  ".half { stroke-opacity: 0.07; }",
  ".zero { stroke-dasharray: 1 3; }",
  ".root { fill: none; stroke-width: 2; }",
  ".moved { fill: none; stroke-width: 1; }",
  ".curve { fill: none; stroke-width: 1.5; }",
  ".crossing, .joint { fill: none; stroke-width: 1; }",
  ".level { fill: none; stroke-width: 1; }",
  ".filter { stroke-width: 1; }",
  `.selected { stroke: ${colour.text}; }`,
  ...CASE_COLOURS.map((c, k) => `.c${k} { stroke: ${colour[c]}; }`),
];

/** T2846: the plot as an SVG file, the cases' parameters above it as PLTPAR lists them (see pictureFile). */
export function rootsFile(cases, size, axes, options, heading, colours = {}) {
  const { svg, height } = rootsSvg(cases, size, axes, options);
  const column = (k) => 12 + 72 * (k + 1);
  return pictureFile({
    svg,
    size: { width: size.width, height },
    heading,
    texts: [
      ...PARAMETERS.map(([name], k) => ({ text: name, x: column(k), line: 0 })),
      ...cases.flatMap((c, j) => {
        const colour = CASE_COLOURS[caseColour(c.case)];
        return [
          { text: `${c.case}:`, x: 12, line: j + 1, colour },
          ...c.parameters.map((v, k) => ({ text: parameterText(v), x: column(k), line: j + 1, colour })),
          // T2867: what tells the case apart, after its numbers.
          ...(c.apart ? [{ text: c.apart, x: column(PARAMETERS.length), line: j + 1, colour }] : []),
        ];
      }),
      ...levelLines(options.curves).map((text, k) => ({ text, x: 12, line: cases.length + 1 + k })),
    ],
    styles: rootsStyles,
    colours,
    notes: options.notes,
  });
}
