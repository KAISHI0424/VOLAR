// T1699: a small line chart of one strip's chordwise Delta Cp for the
// results panel: x/c across (the leading edge at the left), Delta Cp up
// (AVL's sign: positive where the strip lifts), the zero line drawn. T2671:
// a line may name other `axes` ({x, y}: a shear curve along the span). Free
// of the DOM, so the unit tests check its numbers.

import { hoverNumber, spreadsheetCell } from "./numbers.js";
import { pictureFile } from "./plot-frame.js";

/** T2671: the axes of a line that names none. */
const DELTA_CP = { x: "x/c", y: "Delta Cp" };

/** T3650: the axes of the pressures of a strip's two sides. */
const SIDES = { x: "x/c", y: "Cp" };

/** T3650: whether any of the chart's `lines` has the pressures of its strip's two sides. */
export function hasSides(lines) {
  return lines.some((l) => l.sides !== undefined);
}

/**
 * T3650: the chart's `lines` as the pressures of each strip's two sides:
 * its `points` the upper side's and `lower` the lower side's. A strip
 * without them has no points and says so in its label; the compared run's
 * curves are left out.
 */
export function sideLines(lines) {
  return lines.map(({ sides, ...line }) => {
    const l = { ...line, axes: SIDES };
    delete l.was;
    return sides === undefined
      ? { ...l, label: `${l.label} (no pressures)`, points: [] }
      : { ...l, points: sides.upper, lower: sides.lower };
  });
}

/** T3650: the vortex (from 0) of dot `dot` of line `l`, whose lower side's dots follow its upper side's. */
export function dotVortex(l, dot) {
  return l?.lower !== undefined && dot >= l.points.length ? dot - l.points.length : dot;
}

/** T2671: the axes the chart's `lines` share (addedLine keeps them the same). */
export function chartAxes(lines) {
  return (Array.isArray(lines) ? lines.at(-1)?.axes : undefined) ?? DELTA_CP;
}

/** The chart's size in pixels and the margin around the plot. */
export const CHART = { width: 360, height: 160, pad: 30 };

/** T3449: the chart's size where the panel has `room` pixels across. */
export const chartSize = (room) => ({ ...CHART, width: Math.min(560, Math.max(240, Math.floor(room))) });

/** T3890: the height of a line of the legend under the chart, and the room below the last one. */
const LEGEND = { line: 12, below: 4 };

/** The width of a letter of the chart's 10 pixel text, on average. */
const LETTER = 5.6;

/**
 * The axes' ranges for `points` ([x/c, Delta Cp] pairs): x over [0, 1] and
 * any point outside it, y over the data and zero (one unit either side of
 * zero when every value is zero). `null` when no point is finite.
 */
export function chartRange(points) {
  const ok = (Array.isArray(points) ? points : []).filter(
    (p) => Array.isArray(p) && Number.isFinite(p[0]) && Number.isFinite(p[1]),
  );
  if (ok.length === 0) {
    return null;
  }
  const xs = ok.map((p) => p[0]);
  const ys = ok.map((p) => p[1]);
  let ymin = Math.min(0, ...ys);
  let ymax = Math.max(0, ...ys);
  if (ymin === ymax) {
    ymin = -1;
    ymax = 1;
  }
  return { xmin: Math.min(0, ...xs), xmax: Math.max(1, ...xs), ymin, ymax };
}

/** Point `[x, y]` in the chart's pixels for range `r`, to 2 decimals (T1708: `flip`, y down). */
function pixel([x, y], r, size, flip = false) {
  const left = size.left ?? size.pad;
  const w = size.width - left - size.pad;
  const h = size.height - 2 * size.pad;
  const px = left + ((x - r.xmin) / (r.xmax - r.xmin)) * w;
  const up = ((y - r.ymin) / (r.ymax - r.ymin)) * h;
  const py = flip ? size.pad + up : size.height - size.pad - up;
  return [Number(px.toFixed(2)), Number(py.toFixed(2))];
}

/**
 * The SVG path through `points` (the finite ones, in order), as
 * "M x y L x y ...", or "" when none is finite.
 */
export function chartPath(points, size = CHART) {
  const r = chartRange(points);
  return r === null ? "" : pathOn(points, r, size);
}

/** T1700: at most this many strips share the chart. */
export const MAX_LINES = 4;

/**
 * T1700: the chart's lines after a click on `line` ({label, points}): the
 * same label moves to the end, the oldest goes past `MAX_LINES`. T2671:
 * lines of other axes go, as they can't share the plot.
 */
export function addedLine(lines, line) {
  const { x, y } = chartAxes([line]);
  const same = (l) => chartAxes([l]).x === x && chartAxes([l]).y === y;
  const kept = lines.filter((l) => l.label !== line.label && same(l));
  return [...kept, line].slice(-MAX_LINES);
}

/** The chart's line of row `row` of table `t`; `other` names the run that the differences are from. */
export function rowLine(t, row, other) {
  const surface = t.title.replace(/^Delta Cp: /, "");
  const strip = t.rows[row]?.[0] ?? String(row + 1);
  return {
    label: `${surface} strip ${strip}`,
    points: t.points[row],
    // T1704: where a click on its dots goes.
    table: t.title,
    row,
    // T2671: a shear curve's own name, axes and stations.
    ...t.charts?.[row],
    // T2906: the compared run's curve, thin behind it.
    ...(t.was?.[row] ? { was: { name: other, points: t.was[row] } } : {}),
    // T3650: the pressures of the strip's two sides.
    ...(t.sides?.[row] ? { sides: t.sides[row] } : {}),
  };
}

/**
 * T2907: the charted `lines` of tables `before` for tables `now`, which are
 * drawn in their place: the rows of the same table and name (first cell)
 * with their new points; a line whose row is gone, or has none, goes.
 */
export function redrawnLines(lines, before, now, other) {
  return lines.flatMap((l) => {
    const name = before.find((t) => t.title === l.table)?.rows[l.row]?.[0];
    const t = now.find((x) => x.title === l.table);
    const row = name === undefined || t === undefined ? -1 : t.rows.findIndex((r) => r[0] === name);
    return Array.isArray(t?.points?.[row]) ? [rowLine(t, row, other)] : [];
  });
}

/**
 * T1700: the range over every line's points (as `chartRange`), T2906: and the
 * compared run's, T3650: and the lower side's. T3254: strips along the span
 * (lines with `dots`) take the width they need: a tail is narrow, and a fin's
 * heights have no end at 1.
 */
export function linesRange(lines) {
  const points = lines.flatMap((l) => [l.points, l.was?.points, l.lower].filter(Array.isArray).flat());
  const r = chartRange(points);
  if (r === null || lines.at(-1).dots === undefined) {
    return r;
  }
  const xs = points.map((p) => p[0]).filter(Number.isFinite);
  const [xmin, xmax] = [Math.min(...xs), Math.max(...xs)];
  return xmin < xmax ? { ...r, xmin, xmax } : { ...r, xmin: xmin - 0.5, xmax: xmax + 0.5 };
}

/** T1700: the path of `points` on range `r` (as `chartPath`; T1708: `flip`, negative up). */
export function pathOn(points, r, size = CHART, flip = false, gap = undefined) {
  return points
    .filter((p) => Number.isFinite(p[0]) && Number.isFinite(p[1]))
    .map((p, i) => {
      const [x, y] = pixel(p, r, size, flip);
      return `${i === 0 || i === gap ? "M" : "L"} ${x} ${y}`;
    })
    .join(" ");
}

/** T1703: a dot's hover text: "Wing strip 3: x/c 0.199, Delta Cp 1.5375" (no label: from "x/c"). */
export function dotTitle(label, [x, y], axes = DELTA_CP) {
  const text = `${axes.x} ${x.toFixed(3)}, ${axes.y} ${hoverNumber(y)}`;
  return label === "" || label === undefined ? text : `${label}: ${text}`;
}

/**
 * T1704: the table row a dot of line `k` of `lines` came from, `{table,
 * row}` (the Delta Cp table's title and the strip's row), or null when the
 * line has none. T2671: a line whose dots have a row each (its `stations`)
 * gives dot `dot`'s, with the number's `column`. T3254: a downwash's
 * `dots` name each one's row, a strip's, whose first cell stands for it.
 */
export function dotTarget(lines, k, dot = 0) {
  const l = Array.isArray(lines) ? lines[k] : undefined;
  if (l?.dots !== undefined) {
    return dot in l.dots ? { ...l.dots[dot], column: 0 } : null;
  }
  if (l?.stations !== undefined) {
    return dot >= 0 && dot < l.points.length ? { ...l.stations, row: dot } : null;
  }
  return typeof l?.table === "string" && Number.isInteger(l.row) && l.row >= 0 ? { table: l.table, row: l.row } : null;
}

/**
 * T1710: the column of the cell that dot `dot` (from 0) of a line shows in
 * its row `cells` (texts, the strip's number first): the chart leaves out
 * the vortices without a number, so the dots count the cells with one; -1
 * when there is no such cell.
 */
export function dotColumn(cells, dot) {
  let k = -1;
  return cells.findIndex((c, j) => j > 0 && c.trim() !== "" && Number.isFinite(Number(c)) && ++k === dot);
}

const escape = (s) =>
  String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/**
 * T3890: the legend of the chart's `lines`, `[class, text]` each: their labels
 * when there are two or more, the run compared with (T2906) and that a
 * strip's lower side is dashed (T3650).
 */
function legendOf(lines) {
  const thin = lines.find((l) => l.was !== undefined)?.was.name;
  return [
    ...(lines.length < 2 ? [] : lines.map((l, k) => [`line-${k}`, l.label])),
    ...(thin === undefined ? [] : [["thin", `Thin: ${thin}`]]),
    ...(lines.some((l) => l.lower !== undefined) ? [["sides", "Dashed: lower side"]] : []),
  ];
}

/** T3890: the size of the picture of `lines` whose chart alone has `size`: the legend stands under it. */
export function drawnSize(lines, size = CHART) {
  const n = legendOf(lines).length;
  return n === 0 ? size : { ...size, height: size.height + LEGEND.line * n + LEGEND.below };
}

/**
 * The chart of `points` as SVG markup, labelled `title`, or "" when no
 * point is finite: a frame, the zero line, the path with a dot per point,
 * and the ends of both axes.
 */
export function chartSvg(points, title, size = CHART) {
  return linesSvg([{ label: "", points }], title, size);
}

/**
 * T1700: the chart of several `lines` ({label, points}, one colour each:
 * classes line-0 to line-3) on one range, with a legend of their labels
 * under it when there are two or more (T3890: beside the lines it hid some of
 * them); "" when no point is finite.
 * T2906: a line's `was` ({name, points}: the same strip in the run compared
 * with) is drawn thin behind it, and the legend names that run. T3650: a
 * line's `lower` (its strip's lower side) is dashed, as the legend says.
 */
export function linesSvg(lines, title, size = CHART, flip = false) {
  const r = linesRange(lines);
  if (r === null) {
    return "";
  }
  const { width, height, pad } = size;
  const label = (v) => String(Number(v.toPrecision(3)));
  // T2671: room at the left for the longest end of the axis up (6 px a character).
  const left = Math.max(pad, 6 + 6 * Math.max(label(r.ymin).length, label(r.ymax).length));
  size = { ...size, left };
  const [, zero] = pixel([0, 0], r, size, flip);
  const t = escape(title);
  const drawn = lines
    .map((l, k) => {
      const points = (Array.isArray(l.points) ? l.points : []).filter(
        (p) => Number.isFinite(p[0]) && Number.isFinite(p[1]),
      );
      // T1703: each dot names its strip, x/c and Delta Cp on hover.
      const dotsOf = (ps, label) =>
        ps
          .map((p) => {
            const [x, y] = pixel(p, r, size, flip);
            return `<circle cx="${x}" cy="${y}" r="2"><title>${escape(dotTitle(label, p, l.axes))}</title></circle>`;
          })
          .join("");
      const dots =
        l.lower === undefined
          ? dotsOf(points, l.label)
          : dotsOf(points, `${l.label}, upper side`) + dotsOf(l.lower, `${l.label}, lower side`);
      const lower = l.lower === undefined ? "" : `<path class="line lower" d="${pathOn(l.lower, r, size, flip)}"/>`;
      const was =
        l.was === undefined
          ? ""
          : `<path class="was" d="${pathOn(l.was.points, r, size, flip, l.was.points.length === points.length ? l.gap : undefined)}"/>`;
      return `<g class="line-${k}">${was}<path class="line" d="${pathOn(points, r, size, flip, l.gap)}"/>${lower}<g class="dots">${dots}</g></g>`;
    })
    .join("");
  // T3449: a title longer than the chart is cut; the whole one shows on hover.
  const letters = Math.floor((width - left) / LETTER);
  const heading = title.length > letters ? `${title.slice(0, letters - 1).trimEnd()}…` : title;
  const names = legendOf(lines).map(
    ([name, text], k) =>
      `<text class="${name}" x="${left}" y="${height + LEGEND.line * (k + 1) - 2}">${escape(text)}</text>`,
  );
  const legend = names.length === 0 ? "" : `<g class="legend">${names.join("")}</g>`;
  const whole = drawnSize(lines, size).height;
  return (
    `<svg class="chart" width="${width}" height="${whole}" viewBox="0 0 ${width} ${whole}" role="img" aria-label="${t}">` +
    `<title>${t}</title>` +
    `<rect class="frame" x="${left}" y="${pad}" width="${width - left - pad}" height="${height - 2 * pad}"/>` +
    `<line class="zero" x1="${left}" y1="${zero}" x2="${width - pad}" y2="${zero}"/>` +
    drawn +
    legend +
    `<text x="${left}" y="${height - pad + 14}">${label(r.xmin)}</text>` +
    `<text x="${width - pad}" y="${height - pad + 14}" text-anchor="end">${label(r.xmax)}</text>` +
    `<text x="${(left + width - pad) / 2}" y="${height - 4}" text-anchor="middle">${escape(chartAxes(lines).x)}</text>` +
    // T1708: flipped, the lowest Delta Cp is at the top.
    `<text x="${left - 4}" y="${pad + 4}" text-anchor="end">${label(flip ? r.ymin : r.ymax)}</text>` +
    `<text x="${left - 4}" y="${height - pad}" text-anchor="end">${label(flip ? r.ymax : r.ymin)}</text>` +
    `<text x="${left}" y="${pad - 8}">${escape(heading)}</text>` +
    `</svg>`
  );
}

/**
 * T1701: the charted `lines` as tab-separated text for a spreadsheet: a
 * pair of columns per strip ("x/c" and its label; T2671: with what it is
 * when it isn't Delta Cp), a row per vortex (blank where a strip has
 * fewer), full precision, lines ending in "\n". T2906: the compared run's
 * pair follows each strip's. T2991: a tab in a surface's name is a space.
 * T3650: a strip's two sides have a pair each, the upper side's first.
 */
export function chartText(charted) {
  const lines = charted.flatMap((l) => [
    l.lower === undefined ? l : { ...l, label: `${l.label}, upper side` },
    ...(l.lower === undefined ? [] : [{ ...l, label: `${l.label}, lower side`, points: l.lower }]),
    ...(l.was === undefined ? [] : [{ ...l, label: `${l.label} (${l.was.name})`, points: l.was.points }]),
  ]);
  const points = lines.map((l) =>
    (Array.isArray(l.points) ? l.points : []).filter((p) => Number.isFinite(p[0]) && Number.isFinite(p[1])),
  );
  const n = Math.max(0, ...points.map((p) => p.length));
  const head = lines
    .flatMap((l) => [chartAxes([l]).x, l.axes === undefined ? String(l.label) : `${l.label}: ${l.axes.y}`])
    .map((name) => spreadsheetCell(name.replace(/\s*[\t\r\n]+\s*/g, " ")))
    .join("\t");
  const rows = Array.from({ length: n }, (_, i) =>
    points.flatMap((p) => (i < p.length ? [String(p[i][0]), String(p[i][1])] : ["", ""])).join("\t"),
  );
  return [head, ...rows].map((l) => `${l}\n`).join("");
}

/**
 * T1735: the chart's title: "Wing strip 1: Delta Cp against x/c" for one
 * strip, without the label for several, and with "(negative up)" after
 * Delta Cp when flipped (T1708), so a flipped chart can't be misread.
 */
export function chartTitle(lines, flip = false) {
  const { x, y } = chartAxes(lines);
  const what = `${y}${flip ? " (negative up)" : ""} against ${x}`;
  return Array.isArray(lines) && lines.length === 1 ? `${lines[0].label}: ${what}` : what;
}

/** The colours of a saved chart's lines, by plot-frame.js's names. */
export const CHART_LINES = ["blue", "orange", "green", "purple"];

/**
 * T1736, T2872: the chart as an SVG file with `heading` above it (the run),
 * written as the plot panels' files are, in `colours` (see pictureFile); ""
 * when no point is finite.
 */
export function chartFile(lines, heading, title, colours = {}, size = CHART, flip = false) {
  const svg = linesSvg(lines, title, size, flip);
  if (svg === "") {
    return "";
  }
  return pictureFile({
    svg,
    size: drawnSize(lines, size),
    heading,
    texts: [],
    styles: (colour) => [
      `.chart { font-size: 10px; fill: ${colour.faint}; }`,
      `.frame { fill: none; stroke: ${colour.border}; }`,
      `.zero { stroke: ${colour.faint}; stroke-dasharray: 3 3; }`,
      `.line { fill: none; stroke-width: 1.5; }`,
      ...CHART_LINES.map(
        (c, k) => `.line-${k} .line { stroke: ${colour[c]}; } .line-${k} .dots, text.line-${k} { fill: ${colour[c]}; }`,
      ),
      // T3650: a strip's lower side.
      ...(lines.some((l) => l.lower !== undefined) ? [".lower { stroke-dasharray: 5 3; }"] : []),
      // T2906: the compared run's curves.
      ...(lines.some((l) => l.was !== undefined)
        ? [
            ".was { fill: none; stroke-width: 1; stroke-opacity: 0.6; }",
            ...CHART_LINES.map((c, k) => `.line-${k} .was { stroke: ${colour[c]}; }`),
          ]
        : []),
    ],
    colours,
  });
}
