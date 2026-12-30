// The parts the plot panels share (the Trefftz plane plot, T2842): tick
// labels, text safe in markup, the plot's box with its axes, and the point
// nearest the mouse. Free of the DOM, for the unit tests.

import { fixed } from "./numbers.js";

/** `s` safe inside SVG markup. */
export const escape = (s) =>
  String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** A tick's label, with the decimals the step needs: 0.50 beside 0.25, no -0. */
export function tickLabel(value, step) {
  let decimals = 0;
  while (decimals < 9 && Math.abs(step * 10 ** decimals - Math.round(step * 10 ** decimals)) > 1e-6) {
    decimals++;
  }
  return fixed(value, decimals);
}

const at = (v) => String(Number(v.toFixed(2)));

/** The SVG path through `points` ([x, y] pixels). */
export const pathOf = (points) => points.map(([x, y], k) => `${k === 0 ? "M" : "L"} ${at(x)} ${at(y)}`).join(" ");

/** The width of a letter and the height of a line of the axes' 11 pixel text, on average. */
export const TICK_LETTER = 6.2;
const TICK_LINE = 12;

/**
 * T3444: `ticks` ({at, label}) with every other label, every fifth or fewer
 * where they are too close for all: `room` is the pixels that a label takes
 * along the axis. That of 0 stays, and each grid line does.
 */
export function thinned(ticks, room) {
  const zero = Math.max(
    0,
    ticks.findIndex((t) => t.label !== "" && Number(t.label) === 0),
  );
  const kept = (n) => ticks.filter((t, k) => (k - zero) % n === 0 && t.label !== "");
  const clear = (n) =>
    kept(n).every(
      (t, k, all) => k === 0 || Math.abs(t.at - all[k - 1].at) >= (room(t.label) + room(all[k - 1].label)) / 2,
    );
  const n = [1, 2, 5, 10, 20, 50].find(clear) ?? ticks.length;
  return ticks.map((t, k) => ((k - zero) % n === 0 ? t : { ...t, label: "" }));
}

/** T3672: a picture narrower than this many pixels gives its plot what room beside it can be spared. */
export const NARROW = 400;

/**
 * T3684: the room left of a plot in a picture `width` pixels wide: `most`, and
 * in a narrow one no more than the axis' name and its longest label of
 * `labels` (axesSvg) take.
 */
export function leftMargin(most, width, labels) {
  const longest = labels.reduce((n, label) => Math.max(n, label.length), 0);
  return width < NARROW ? Math.min(most, Math.ceil(26 + TICK_LETTER * longest)) : most;
}

/**
 * The grid and the labels of a plot in `box` ({left, right, top, bottom} in
 * pixels): `xs`, `ys` and optional `right` ticks as `{at, label}` (`at` in
 * pixels), and the axes' names.
 */
export function axesSvg(box, { xName, yName, rightName = "", ...ticks }) {
  const { left, top } = box;
  const xs = thinned(ticks.xs, (label) => TICK_LETTER * label.length + 4);
  const [ys, right] = [ticks.ys, ticks.right ?? []].map((all) => thinned(all, () => TICK_LINE));
  // A name longer than a low plot starts at the picture's top.
  const middle = (name) => Math.max((top + box.bottom) / 2, (TICK_LETTER * name.length) / 2);
  return [
    ...xs.map((t) => `<path class="grid" d="M ${at(t.at)} ${at(top)} V ${at(box.bottom)}"/>`),
    ...ys.map((t) => `<path class="grid" d="M ${at(left)} ${at(t.at)} H ${at(box.right)}"/>`),
    ...xs.map(
      (t) => `<text class="tick" x="${at(t.at)}" y="${at(box.bottom + 16)}" text-anchor="middle">${t.label}</text>`,
    ),
    ...ys.map((t) => `<text class="tick" x="${at(left - 6)}" y="${at(t.at + 4)}" text-anchor="end">${t.label}</text>`),
    ...right.map((t) => `<path class="axis" d="M ${at(box.right)} ${at(t.at)} h 5"/>`),
    ...right.map((t) => `<text class="tick" x="${at(box.right + 8)}" y="${at(t.at + 4)}">${t.label}</text>`),
    `<text class="name" x="${at((left + box.right) / 2)}" y="${at(box.bottom + 34)}" text-anchor="middle">${escape(xName)}</text>`,
    `<text class="name" transform="translate(14 ${at(middle(yName))}) rotate(-90)" text-anchor="middle">${escape(yName)}</text>`,
    ...(rightName === ""
      ? []
      : [
          `<path class="axis" d="M ${at(box.right)} ${at(top)} V ${at(box.bottom)}"/>`,
          `<text class="name" transform="translate(${at(box.right + 50)} ${at(middle(rightName))}) rotate(90)" text-anchor="middle">${escape(rightName)}</text>`,
        ]),
  ];
}

/** T2912: the size in pixels of a digit beside a point, and how much of a point's circle no text may cover. */
const DIGIT = 7;
const HEIGHT = 10;
const CIRCLE = 4;

/**
 * T2912, T2913: where short texts beside points go, for none to cover another:
 * `marks` are `{text, at}`, `at` the points ([x, y]) a text may stand beside,
 * the wanted one first. It goes `gap` pixels above and right of a point, as AVL
 * has it, or to another corner of it, inside `area` ({left, right, top,
 * bottom}) and off the `circles` ({x, y}). Gives each text's left end and
 * baseline, null for one without room anywhere.
 */
export function placeTexts(marks, { area, gap, circles = [] }) {
  const taken = circles.map(({ x, y }) => ({
    left: x - CIRCLE,
    right: x + CIRCLE,
    top: y - CIRCLE,
    bottom: y + CIRCLE,
  }));
  const apart = (a, b) => a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
  return marks.map(({ text, at }) => {
    const w = DIGIT * text.length;
    const corners = at.flatMap(([x, y]) => [
      [x + gap, y - gap],
      [x - gap - w, y - gap],
      [x + gap, y + gap + HEIGHT],
      [x - gap - w, y + gap + HEIGHT],
    ]);
    // T3444: some letters go below the line.
    const under = /[gjpqy]/.test(text) ? 2 : 0;
    const boxOf = ([x, y]) => ({ left: x, right: x + w, top: y - HEIGHT, bottom: y + under });
    const free = (b) =>
      b.left >= area.left &&
      b.right <= area.right &&
      b.top >= area.top &&
      b.bottom <= area.bottom &&
      taken.every((t) => apart(b, t));
    const corner = corners.find((c) => free(boxOf(c)));
    if (corner === undefined) {
      return null;
    }
    taken.push(boxOf(corner));
    return corner;
  });
}

/** The index in `points` ({x, y} pixels) nearest `x`, `y` and within `reach` pixels, or -1. */
export function nearest(points, x, y, reach = 40) {
  let [best, index] = [reach * reach, -1];
  points.forEach((p, k) => {
    const d = (p.x - x) ** 2 + (p.y - y) ** 2;
    if (d <= best) {
      [best, index] = [d, k];
    }
  });
  return index;
}

/** A letter of a note's 12 pixel text, on average. */
const LETTER = 6.5;

/**
 * T2918: the `text-anchor` of a note's `text` at `x` pixels on a plot `width` wide: "start", written to the right
 * of its place, or "end", to the left of it, where the right has no room for it and the left has more.
 */
export const noteAnchor = (x, text, width) =>
  x + LETTER * [...text].length > width && x > width / 2 ? "end" : "start";

/** T2887: `notes` ({x, y, text}, their places as fractions of a plot of `size` pixels) as the plot's last markup. */
export const notesSvg = (notes, size) =>
  notes
    .map(
      ({ x, y, text }) =>
        `<text class="note" x="${at(x * size.width)}" y="${at(y * size.height)}"${noteAnchor(x * size.width, text, size.width) === "end" ? ' text-anchor="end"' : ""}>${escape(text)}</text>`,
    )
    .join("");

/** The colours of a saved picture without a theme's (a light page's). */
const FILE_COLOURS = {
  background: "#ffffff",
  text: "#333333",
  orange: "#d18616",
  red: "#c72e2e",
  green: "#388a34",
  blue: "#1a85ff",
  yellow: "#bf8803",
  cyan: "#0598bc",
  purple: "#652d90",
  magenta: "#bc05bc",
  border: "rgba(128, 128, 128, 0.35)",
  faint: "#717171",
};

/**
 * T2844: a plot as an SVG file that needs no style sheet: `heading` and the
 * `texts` ({text, x, line, colour} by columns and lines) above the plot
 * `svg`, `size` its pixels. `styles` gives the plot's own rules from the
 * colours, which are `colours` where those are plain CSS colours, else
 * FILE_COLOURS. T3476: a text with a `key` ({name, dash}) has a line of class
 * `curve NAME` before it. T2887: `notes` are drawn over the plot (see notesSvg).
 */
export function pictureFile({ svg, size, heading, texts, styles, colours = {}, notes = [] }) {
  const colour = Object.fromEntries(
    Object.entries(FILE_COLOURS).map(([k, or]) => {
      const c = colours[k];
      return [k, typeof c === "string" && /^[#\w\s.,%()/-]+$/.test(c.trim()) ? c.trim() : or];
    }),
  );
  const top = 34 + 16 * texts.reduce((n, t) => Math.max(n, t.line + 1), 0);
  const style = [
    `svg { font: 11px sans-serif; fill: ${colour.text}; color: ${colour.text}; }`,
    `.grid { stroke: ${colour.text}; stroke-opacity: 0.14; fill: none; }`,
    `.axis { stroke: ${colour.text}; stroke-opacity: 0.6; fill: none; }`,
    ".name { font-size: 12px; }",
    ...(notes.length === 0 ? [] : [".note { font-size: 12px; }"]),
    ...styles(colour),
  ].join("\n");
  const width = Math.max(size.width, 24 + 9 * heading.length, ...texts.map((t) => t.x + 8 * t.text.length));
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${size.height + top}" viewBox="0 0 ${width} ${size.height + top}">`,
    `<style>\n${style}\n</style>`,
    `<rect width="100%" height="100%" fill="${colour.background}"/>`,
    `<text x="12" y="22" font-size="14" font-weight="bold">${escape(heading)}</text>`,
    ...texts.map(
      (t) =>
        (t.key === undefined
          ? ""
          : `<path class="curve ${t.key.name}" stroke-dasharray="${t.key.dash}" d="M ${t.x - 32} ${40 + 16 * t.line} h 26"/>`) +
        `<text x="${t.x}" y="${44 + 16 * t.line}"${t.colour === undefined ? "" : ` style="fill: ${colour[t.colour]}"`}>${escape(t.text)}</text>`,
    ),
    svg.replace("<svg ", `<svg y="${top}" `).replace(/<\/svg>$/, () => `${notesSvg(notes, size)}</svg>`),
    "</svg>",
    "",
  ].join("\n");
}
