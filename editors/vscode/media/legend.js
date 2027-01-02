// The 3D panel's colour legend (T137): the colour maps for contour plots
// (rainbow and blue-white-red), "nice" tick values and their labels, and
// the legend as SVG: a vertical scale bar with the min and max and tick
// labels, its text in the theme's foreground colour (`currentColor`, with
// the panel's `color: var(--vscode-foreground)`), so it reads in light
// and dark themes. Pure functions, tested in src/unit-test/legend.test.ts.

import { fixed } from "./numbers.js";

/** The colour maps: stops from t = 0 to t = 1, equally spaced, as [r, g, b]. */
export const MAPS = {
  rainbow: [
    [0, 0, 255],
    [0, 255, 255],
    [0, 255, 0],
    [255, 255, 0],
    [255, 0, 0],
  ],
  "blue-white-red": [
    [0, 0, 255],
    [255, 255, 255],
    [255, 0, 0],
  ],
};

/** The colour of `t` (0 at the minimum, 1 at the maximum; clamped) on `map`, as integer [r, g, b]. */
export function colourAt(map, t) {
  const stops = MAPS[map];
  if (stops === undefined) {
    throw new Error(`unknown colour map ${map}`);
  }
  const u = Number.isFinite(t) ? Math.min(1, Math.max(0, t)) : 0;
  const x = u * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(x));
  const f = x - i;
  return stops[i].map((c, k) => Math.round(c + (stops[i + 1][k] - c) * f));
}

/** `colourAt` as a CSS colour `#rrggbb`. */
export function cssColour(map, t) {
  return `#${colourAt(map, t)
    .map((c) => c.toString(16).padStart(2, "0"))
    .join("")}`;
}

/** The value's position on the bar: 0 at `min`, 1 at `max` (0.5 for an empty range). */
export function fraction(v, min, max) {
  return max > min ? (v - min) / (max - min) : 0.5;
}

/** 1, 2 or 5 times a power of ten: the "nice" step nearest `raw` (Heckbert's rounding). */
function niceStep(raw) {
  const p = 10 ** Math.floor(Math.log10(raw));
  const m = raw / p;
  return (m < 1.5 ? 1 : m < 3 ? 2 : m < 7 ? 5 : 10) * p;
}

/**
 * Tick values inside [min, max] at a nice step, about `count` of them, and
 * their labels with as many decimals as the step needs. An empty range
 * gives its one value, and so does one of round-off alone (T4016): its steps
 * would be finer than the numbers, and counting along in them never ends.
 */
export function ticks(min, max, count = 5) {
  if (!(Number.isFinite(min) && Number.isFinite(max)) || max < min) {
    return [];
  }
  if (max - min <= 1e-12 * Math.max(Math.abs(min), Math.abs(max))) {
    return [{ value: min, label: fixed(min, 0) }];
  }
  const step = niceStep((max - min) / Math.max(1, count - 1));
  const decimals = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
  const first = Math.ceil(min / step - 1e-9);
  const last = Math.floor(max / step + 1e-9);
  const out = [];
  for (let k = first; k <= last; k++) {
    out.push({ value: k * step, label: fixed(k * step, decimals) });
  }
  return out;
}

/**
 * A number for the min and max labels: 4 significant digits. T2556: rounding
 * noise, below 1e-12 of `scale` (the range's largest magnitude), reads 0.
 */
export function endLabel(v, scale = 0) {
  if (!Number.isFinite(v)) {
    return String(v);
  }
  return Math.abs(v) < 1e-12 * scale ? "0" : String(Number(v.toPrecision(4)));
}

/** T2865: the least height of a bar that is worth drawing. */
const LEAST_BAR = 40;

/**
 * The legend as an SVG string: `title` on top, a `height`-pixel bar (the
 * maximum at the top), the tick labels beside it, and the min and max.
 * T2865: in `room` pixels, first the bar gets shorter with fewer ticks, then
 * the notes lose their last lines, and at last the bar goes.
 */
export function legendSvg({ title, min, max, map = "rainbow", height: tallest = 200, notes = [], room = Infinity }) {
  const top = 24;
  const scale = Math.max(Math.abs(min), Math.abs(max));
  // T2962: the ends on a line each when they don't fit on one.
  const both = `min ${endLabel(min, scale)}  max ${endLabel(max, scale)}`;
  const ends = both.length <= NOTE_WIDTH ? [both] : both.split("  ");
  const low = 14 * (ends.length - 1);
  const under = (count) => 22 + low + (count === 0 ? 0 : 4 + 14 * count);
  // T2837: under the numbers, the run the colours are from.
  const lines = notes.flatMap((n) => wrapped(n, NOTE_WIDTH, 3));
  while (lines.length > 0 && room - top - under(lines.length) < LEAST_BAR) {
    lines.pop();
  }
  const left = Math.floor(Math.min(tallest, room - top - under(lines.length)));
  const height = left < Math.min(tallest, LEAST_BAR) ? 0 : left;
  const bar = { x: 4, w: 16 };
  const steps = 32;
  const rects = [];
  for (let i = 0; i < steps && height > 0; i++) {
    const t = 1 - (i + 0.5) / steps;
    rects.push(
      `<rect x="${bar.x}" y="${(top + (i * height) / steps).toFixed(2)}" width="${bar.w}" height="${(height / steps + 0.5).toFixed(2)}" fill="${cssColour(map, t)}"/>`,
    );
  }
  const y = (v) => (top + (1 - fraction(v, min, max)) * height).toFixed(2);
  const tx = bar.x + bar.w + 6;
  const count = Math.min(5, Math.max(2, Math.round(height / 40)));
  const tickMarks = (height > 0 ? ticks(min, max, count) : []).map(
    (k) =>
      `<line x1="${bar.x + bar.w}" x2="${bar.x + bar.w + 4}" y1="${y(k.value)}" y2="${y(k.value)}" stroke="currentColor"/>` +
      `<text x="${tx}" y="${y(k.value)}" dominant-baseline="middle" fill="currentColor">${k.label}</text>`,
  );
  const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const noteLines = lines.map(
    (s, i) => `<text x="${bar.x}" y="${top + height + low + 34 + 14 * i}" fill="currentColor">${esc(s)}</text>`,
  );
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" class="volar-legend" width="150" height="${top + height + under(lines.length)}" font-size="11">` +
    `<text x="${bar.x}" y="14" fill="currentColor" font-weight="600">${esc(title)}</text>` +
    rects.join("") +
    (height > 0
      ? `<rect x="${bar.x}" y="${top}" width="${bar.w}" height="${height}" fill="none" stroke="currentColor" stroke-opacity="0.5"/>`
      : "") +
    tickMarks.join("") +
    ends
      .map((s, i) => `<text x="${bar.x}" y="${top + height + 16 + 14 * i}" fill="currentColor">${esc(s)}</text>`)
      .join("") +
    noteLines.join("") +
    `</svg>`
  );
}

/** T3942: pixels of a character of the scale's text, at the most on the average. */
const CHARACTER = 6.25;

/**
 * T3942: the legend of a narrow panel, `width` pixels wide and lying: `title`,
 * the bar with the minimum at the left, and under it the min, the max and the
 * ticks that fit between them. In `room` pixels the notes lose their last lines.
 */
export function flatLegendSvg({ title, min, max, map = "rainbow", notes = [], room = Infinity, width }) {
  const fit = Math.max(1, Math.floor((width - 8) / CHARACTER));
  const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const text = (x, y, s, more = "") => `<text x="${x}" y="${y}" fill="currentColor"${more}>${esc(s)}</text>`;
  const bar = { x: 4, y: 20, w: Math.max(width - 8, 1), h: 10 };
  const scale = Math.max(Math.abs(min), Math.abs(max));
  const ends = [`min ${endLabel(min, scale)}`, `max ${endLabel(max, scale)}`];
  const lines = notes.flatMap((n) => wrapped(n, fit, 3));
  const tall = (count) => 46 + (count === 0 ? 0 : 4 + 14 * count);
  while (lines.length > 0 && tall(lines.length) > room) {
    lines.pop();
  }
  const steps = 32;
  const rects = Array.from(
    { length: steps },
    (_, i) =>
      `<rect x="${(bar.x + (i * bar.w) / steps).toFixed(2)}" y="${bar.y}" width="${(bar.w / steps + 0.5).toFixed(2)}" height="${bar.h}" fill="${cssColour(map, (i + 0.5) / steps)}"/>`,
  );
  // The ticks that keep a character's room to what stands at their left and to the max.
  const long = (s) => s.length * CHARACTER;
  const last = bar.x + bar.w - long(ends[1]) - CHARACTER;
  let free = bar.x + long(ends[0]) + CHARACTER;
  const between = ticks(min, max, Math.min(6, Math.max(2, Math.round(bar.w / 60)))).flatMap((k) => {
    const x = bar.x + fraction(k.value, min, max) * bar.w;
    if (x - long(k.label) / 2 < free || x + long(k.label) / 2 > last) {
      return [];
    }
    free = x + long(k.label) / 2 + CHARACTER;
    const at = x.toFixed(2);
    return [
      `<line x1="${at}" x2="${at}" y1="${bar.y + bar.h}" y2="${bar.y + bar.h + 3}" stroke="currentColor"/>`,
      text(at, 43, k.label, ' text-anchor="middle"'),
    ];
  });
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" class="volar-legend" width="${width}" height="${tall(lines.length)}" font-size="11">` +
    text(bar.x, 14, wrapped(title, fit, 1)[0] ?? "", ' font-weight="600"') +
    rects.join("") +
    `<rect x="${bar.x}" y="${bar.y}" width="${bar.w}" height="${bar.h}" fill="none" stroke="currentColor" stroke-opacity="0.5"/>` +
    between.join("") +
    text(bar.x, 43, ends[0]) +
    text(bar.x + bar.w, 43, ends[1], ' text-anchor="end"') +
    lines.map((s, i) => text(bar.x, 61 + 14 * i, s)).join("") +
    `</svg>`
  );
}

/** T2837: how many characters fit across the legend. */
const NOTE_WIDTH = 24;

/**
 * T2837: `text` in lines of at most `width` characters, broken at spaces (a
 * longer word is cut), at most `most` of them, the last ending in "…" when
 * there was more.
 */
export function wrapped(text, width, most) {
  const lines = [];
  let line = "";
  for (const word of String(text)
    .split(/\s+/)
    .filter((w) => w !== "")) {
    if (line !== "" && line.length + 1 + word.length <= width) {
      line += ` ${word}`;
      continue;
    }
    if (line !== "") {
      lines.push(line);
    }
    line = word;
    while (line.length > width) {
      lines.push(line.slice(0, width));
      line = line.slice(width);
    }
  }
  if (line !== "") {
    lines.push(line);
  }
  if (lines.length <= most) {
    return lines;
  }
  const last = lines[most - 1];
  return [...lines.slice(0, most - 1), `${last.slice(0, width - 1)}…`];
}

/**
 * T1623: the legend's range setting from what the user typed: "auto" (or
 * nothing) for the data's min and max, "symmetric" (or "sym") for
 * [-m, m] with m the data's largest magnitude, or two numbers "min max"
 * (comma, space or ".." between them) with min below max. `{error}` for
 * anything else.
 */
export function parseRange(text) {
  const s = String(text ?? "")
    .trim()
    .toLowerCase();
  if (s === "" || s === "auto") {
    return { mode: "auto" };
  }
  if (s === "sym" || s === "symmetric") {
    return { mode: "symmetric" };
  }
  const m = /^(\S+?)\s*(?:,|\.\.|\s)\s*(\S+)$/.exec(s);
  const num = (x) => (/^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/.test(x) ? Number(x) : Number.NaN);
  const [min, max] = m === null ? [Number.NaN, Number.NaN] : [num(m[1]), num(m[2])];
  if (!(Number.isFinite(min) && Number.isFinite(max))) {
    return { error: 'type "auto", "symmetric" or two numbers, the min and the max' };
  }
  if (!(min < max)) {
    return { error: "the min must be below the max" };
  }
  return { mode: "fixed", min, max };
}

/** T1623: the text that `parseRange` reads back as `setting`. */
export function rangeText(setting) {
  return setting?.mode === "fixed"
    ? `${setting.min} ${setting.max}`
    : setting?.mode === "symmetric"
      ? "symmetric"
      : "auto";
}

/** T1623: whether `setting` is one `parseRange` gives (for a restored state). */
export function isRange(setting) {
  if (setting?.mode === "auto" || setting?.mode === "symmetric") {
    return true;
  }
  return (
    setting?.mode === "fixed" &&
    Number.isFinite(setting.min) &&
    Number.isFinite(setting.max) &&
    setting.min < setting.max
  );
}

/**
 * T1623: the colour range for data from `min` to `max` under `setting`
 * (values outside it take the end colours).
 */
export function colourRange(min, max, setting) {
  if (setting?.mode === "fixed" && isRange(setting)) {
    return { min: setting.min, max: setting.max };
  }
  if (setting?.mode === "symmetric") {
    const m = Math.max(Math.abs(min), Math.abs(max));
    return { min: -m, max: m };
  }
  return { min, max };
}
