// T2910: zooming in a plot with the mouse, as AVL's "ZM zoom" with its
// cursor: a box dragged over the plot sets the axes' limits, a double-click
// sets them back to auto. The arithmetic is free of the DOM, for the unit tests.

import { pageTurn } from "./frame-pacer.js";

/** A box narrower or lower than this many pixels is a click that slipped. */
const LEAST = 6;

/** Limits around `min` to `max` on whole steps of 1, 2 or 5 times a power of ten, 4 to 10 of them: "min max step", as the limits boxes take them. */
export function roundLimits(min, max) {
  const raw = (max - min) / 8;
  const power = 10 ** Math.floor(Math.log10(raw));
  const step = ([1, 2, 5].find((s) => s * power >= raw * (1 - 1e-9)) ?? 10) * power;
  // A limit a hair past a whole step is on it.
  const ends = [Math.floor(min / step + 1e-6), Math.ceil(max / step - 1e-6)].map((k) => k * step);
  return [...ends, step].map((v) => String(Number(v.toPrecision(12)) + 0)).join(" ");
}

/** T2916: the part of the line from `a` to `b` ([x, y]) inside the axes `x` and `y` ({min, max}): its ends, or null for none. */
export function cutLine(a, b, { x, y }) {
  let [t0, t1] = [0, 1];
  for (const [k, { min, max }] of [x, y].entries()) {
    const d = b[k] - a[k];
    if (d === 0) {
      if (a[k] < min || a[k] > max) {
        return null;
      }
      continue;
    }
    const [u, v] = [(min - a[k]) / d, (max - a[k]) / d];
    [t0, t1] = [Math.max(t0, Math.min(u, v)), Math.min(t1, Math.max(u, v))];
  }
  if (t0 > t1) {
    return null;
  }
  // An end inside is kept as it is, to the last digit.
  const at = (t, end) => (t === end ? (end === 0 ? a : b) : [0, 1].map((k) => a[k] + t * (b[k] - a[k])));
  return [at(t0, 0), at(t1, 1)];
}

/**
 * T3356: the parts of the line through `points` ([x, y]) inside the axes `x`
 * and `y` ({min, max}), each a list of points: the line's own, and those where
 * it crosses an edge. A lone point is a line of its own.
 */
export function cutCurve(points, axes) {
  const lines = [];
  points.forEach((b, k) => {
    const cut = cutLine(points[k - 1] ?? b, b, axes);
    if (cut === null) {
      return;
    }
    if (k === 0) {
      lines.push([b]);
    } else if (lines.at(-1)?.at(-1) === cut[0]) {
      lines.at(-1).push(cut[1]);
    } else {
      lines.push(cut);
    }
  });
  return lines;
}

/** T3356: the heights that the line through `points` has inside the range `x` ({min, max}) and at its ends. */
export const heightsIn = (points, x) =>
  cutCurve(points, { x, y: { min: -Infinity, max: Infinity } })
    .flat()
    .map(([, y]) => y);

/** T2915: the ticks of a range that a zoom set, `min` to `max`: the whole steps inside it, `{step, values}`. */
export function ticksInside(min, max) {
  const step = Number(roundLimits(min, max).split(" ")[2]);
  const [first, last] = [Math.ceil(min / step - 1e-6), Math.floor(max / step + 1e-6)];
  return { step, values: Array.from({ length: last - first + 1 }, (_, k) => (first + k) * step) };
}

/**
 * The values that the box between the pixels `from` and `to` ([x, y]) holds of
 * a plot whose `area` is `{box: {left, right, top, bottom}, x: {min, max}, y:
 * {min, max}}`, the values at the box's edges: `{x: {min, max}, y}`, T3356:
 * with the area's `part` if it has one. The part outside the plot is cut off;
 * null for a box too small to be meant.
 */
export function boxRange({ box, x, y, part }, from, to) {
  const inside = (v, low, high) => Math.min(high, Math.max(low, v));
  const sorted = (k, low, high) => [from[k], to[k]].map((v) => inside(v, low, high)).sort((a, b) => a - b);
  const [left, right] = sorted(0, box.left, box.right);
  const [top, bottom] = sorted(1, box.top, box.bottom);
  if (right - left < LEAST || bottom - top < LEAST) {
    return null;
  }
  // An edge of the plot is its limit, to the last digit.
  const at = (u, { min, max }) => (u === 1 ? max : min + u * (max - min));
  const across = (px) => at((px - box.left) / (box.right - box.left), x);
  const up = (py) => at((box.bottom - py) / (box.bottom - box.top), y);
  return {
    x: { min: across(left), max: across(right) },
    y: { min: up(bottom), max: up(top) },
    ...(part === undefined ? {} : { part }),
  };
}

/** boxRange's values on round numbers, `{x, y}`, as the limits boxes take them. */
export function boxLimits(area, from, to) {
  const range = boxRange(area, from, to);
  return range && { x: roundLimits(range.x.min, range.x.max), y: roundLimits(range.y.min, range.y.max) };
}

/** T3356: of the plots `areas` under each other, the one at the height `y` (pixels) or the nearest; null without any. */
export function areaAt(areas, y) {
  const off = ({ box }) => Math.max(box.top - y, y - box.bottom, 0);
  return areas.reduce((best, a) => (best === null || off(a) < off(best) ? a : best), null);
}

/**
 * Lets the mouse zoom the plot in `plot`: `area()` is its area now (null:
 * none), `apply` takes what `limits(area, from, to)` makes of a box, or null
 * for the whole plot. T3356: of plots under each other `area(at, part)` is the
 * one at the pixel `at`, or the one that a test calls `part`.
 */
export class Zoom {
  constructor(plot, area, apply, limits = boxLimits) {
    this.plot = plot;
    this.area = area;
    this.limits = limits;
    plot.addEventListener("mousedown", (e) => {
      if (e.button === 0 && area() !== null && e.target.closest(".note, .placing, .dragging") === null) {
        this.drag(e, apply);
      }
    });
    // (A note's own double-click doesn't come here.)
    plot.addEventListener("dblclick", () => area() !== null && apply(null));
  }

  drag(down, apply) {
    down.preventDefault();
    // Which keeps the keys in the editor too, Escape among them.
    window.focus();
    const { plot } = this;
    const at = (e) => {
      const corner = plot.getBoundingClientRect();
      return [e.clientX - corner.left, e.clientY - corner.top];
    };
    const from = at(down);
    let limits = null;
    let rect = null;
    /** Whether it became a drag, and whether Escape gave it up. */
    let [dragged, off] = [false, false];
    const move = (e) => {
      if (off) {
        return;
      }
      const to = at(e);
      limits = this.limits(this.area(from), from, to);
      if (rect === null && Math.hypot(to[0] - from[0], to[1] - from[1]) >= LEAST) {
        rect = document.createElementNS("http://www.w3.org/2000/svg", "rect");
        rect.setAttribute("class", "zoom-box");
        plot.firstElementChild.append(rect);
        plot.classList.add("zooming");
        dragged = true;
      }
      if (rect !== null) {
        [Math.min(from[0], to[0]), Math.min(from[1], to[1])].forEach((v, k) => rect.setAttribute("xy"[k], v));
        ["width", "height"].forEach((name, k) => rect.setAttribute(name, Math.abs(to[k] - from[k])));
      }
    };
    const stop = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      window.removeEventListener("keydown", key, true);
      rect?.remove();
      plot.classList.remove("zooming");
    };
    const up = () => {
      stop();
      if (!dragged) {
        return;
      }
      // The click that follows a drag picks nothing; the next one does (T3686: no timer, which may come a second late).
      const swallow = (e) => e.stopImmediatePropagation();
      window.addEventListener("click", swallow, { capture: true, once: true });
      void pageTurn().then(() => window.removeEventListener("click", swallow, true));
      if (limits !== null && !off) {
        apply(limits);
      }
    };
    const key = (e) => {
      if (e.key === "Escape") {
        e.stopImmediatePropagation();
        off = true;
        rect?.remove();
        plot.classList.remove("zooming");
      }
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    window.addEventListener("keydown", key, true);
  }

  /** For tests: the mouse drags a box between the parts `m.from` and `m.to` ([across, down], 0 to 1) of the plot's area (`m.escape`: gives it up; `m.part`: which plot), or without them double-clicks its middle. */
  act(m) {
    this.plot.firstElementChild.scrollIntoView({ block: "nearest", inline: "nearest" });
    const { box } = this.area(undefined, m.part);
    const corner = this.plot.getBoundingClientRect();
    const mouse = (type, [u, v]) => {
      const clientX = corner.left + box.left + u * (box.right - box.left);
      const clientY = corner.top + box.top + v * (box.bottom - box.top);
      (document.elementFromPoint(clientX, clientY) ?? this.plot).dispatchEvent(
        new MouseEvent(type, { bubbles: true, cancelable: true, detail: 1, clientX, clientY }),
      );
    };
    if (m.from === undefined) {
      mouse("dblclick", [0.5, 0.5]);
      return;
    }
    mouse("mousedown", m.from);
    mouse("mousemove", m.to);
    if (m.escape === true) {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    }
    mouse("mouseup", m.to);
    mouse("click", m.to);
  }
}
