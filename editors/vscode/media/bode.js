// T3349: a run case's frequency response (`volar bode --json`): each picked
// state's gain, on a log scale, over its phase, both over the frequency on a
// log scale. Free of the DOM, for the unit tests.

import { hoverNumber } from "./numbers.js";
import { NARROW, axesSvg, escape, leftMargin, pathOf, pictureFile, placeTexts, tickLabel } from "./plot-frame.js";
import { cutCurve, heightsIn, ticksInside } from "./plot-zoom.js";
import { ticksOf } from "./trefftz.js";

/** The states of `volar bode` in its order, with words for them (those of a damper first, as roots.js' STATES). */
export const BODE_STATES = [
  ["u", "u"],
  ["w", "w"],
  ["q", "q (pitch rate)"],
  ["theta", "theta (pitch)"],
  ["v", "v"],
  ["p", "p (roll rate)"],
  ["r", "r (yaw rate)"],
  ["phi", "phi (bank)"],
  ["x", "x"],
  ["y", "y"],
  ["z", "z"],
  ["psi", "psi (heading)"],
];

/** The margins about each plot, in pixels: numbers and a name left and right, numbers and the name under the lower one. */
const MARGIN = { left: 70, right: 66, top: 12, between: 34, bottom: 44 };
/** T3684: the margin at the right of a narrow picture, which has no axis in dB there (the hover text tells them). */
const NARROW_RIGHT = 16;
/** A gain further than this many decades under the largest one is left out: next to the others it is nothing. */
const DECADES = 8;

const number = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);

/**
 * The response in `result` (`volar bode --json`, without `--db`):
 * `frequency` and `states`, in BODE_STATES' order, `{name, degrees, colour,
 * gain, phase}`: `colour` the state's place in that order, whichever are
 * drawn, `gain` and `phase` (degrees) a number for each frequency, both null
 * where the state does not move or only rounding moves it (it has no phase).
 * Null when it is no such result.
 */
export function bodeData(result) {
  const series = result?.series;
  const frequency = series?.frequency;
  if (!Array.isArray(frequency) || frequency.length === 0 || !frequency.every((f) => number(f) !== null && f > 0)) {
    return null;
  }
  const states = BODE_STATES.flatMap(([name], colour) => {
    const degrees = Array.isArray(series[`${name}_deg_gain`]);
    const key = degrees ? `${name}_deg` : name;
    const [gains, phases] = [series[`${key}_gain`], series[`${key}_phase`]];
    if (!Array.isArray(gains) || !Array.isArray(phases)) {
      return [];
    }
    const at = frequency.map((_, k) => [number(gains[k]), number(phases[k])]);
    const both = at.map(([g, p]) => (g === null || g <= 0 || p === null ? [null, null] : [g, p]));
    return [{ name, degrees, colour, gain: both.map(([g]) => g), phase: both.map(([, p]) => p) }];
  });
  return states.length === 0 ? null : { frequency, states };
}

/** Whether state `s` of {@link bodeData} answers the input at all. */
export const moves = (s) => s.gain.some((g) => g !== null);

/**
 * T3351: the state that a damper on the input of `data` begins with: of the
 * rates q, r and p the one that it moves most, else the first state it moves.
 */
export function dampedState(data) {
  const peak = (s) => Math.max(...s.gain.map((g) => g ?? 0));
  const rates = data.states.filter((s) => ["q", "r", "p"].includes(s.name) && moves(s));
  const [most = data.states.find((s) => s.colour < 8 && moves(s))] = rates.sort((a, b) => peak(b) - peak(a));
  return most?.name ?? "q";
}

/** Whole decades around the exponents `low` to `high`, at least one. */
function decades(low, high) {
  const [min, max] = [Math.floor(low + 1e-9), Math.ceil(high - 1e-9)];
  return min < max ? { min, max } : { min: min - 1, max: max + 1 };
}

/**
 * The plot's axes for the states `picked` (names) of `data`: `x` and `gain`
 * as exponents of ten `{min, max}`, `x` from the slowest to the fastest
 * frequency (half a decade to either side of a lone one), `gain` whole
 * decades; `phase` in degrees `{min, max, step}`, multiples of the step. Null
 * when none of them moves.
 */
export function bodeAxes(data, picked) {
  const shown = data.states.filter((s) => picked.includes(s.name));
  const gains = shown.flatMap((s) => s.gain.filter((g) => g !== null)).map(Math.log10);
  if (gains.length === 0) {
    return null;
  }
  const f = data.frequency.map(Math.log10);
  const [slow, fast] = [Math.min(...f), Math.max(...f)];
  const high = Math.max(...gains);
  const gain = decades(Math.max(Math.min(...gains), high - DECADES), high);
  const phases = shown.flatMap((s) => s.phase.filter((p, k) => p !== null && Math.log10(s.gain[k]) >= gain.min));
  return {
    x: slow < fast ? { min: slow, max: fast } : { min: slow - 0.5, max: fast + 0.5 },
    gain,
    phase: phaseAxis(Math.min(...phases), Math.max(...phases)),
  };
}

/** The step of an axis of phases from `low` to `top` (degrees): a part of a turn, of which it takes six at most. */
const turn = (low, top) =>
  [15, 30, 45, 90, 180, 360, 720].find((s) => Math.ceil(top / s) - Math.floor(low / s) <= 6) ?? 1440;

/** The axis of phases from `low` to `top`: `{min, max, step}`, whole steps. */
function phaseAxis(low, top) {
  const step = turn(low, top);
  const [min, max] = [step * Math.floor(low / step), step * Math.ceil(top / step)];
  return min < max ? { min, max, step } : { min: min - step, max: max + step, step };
}

/** T3356: what `lines` (lists of `{x, y, part}`) have of `part` inside the range `x`, for the axis `fit(low, high)`; `whole` where none is there. */
function fitted(lines, part, x, whole, fit) {
  const seen = lines
    .filter((l) => l[0].part === part)
    .flatMap((l) =>
      heightsIn(
        l.map((p) => [p.x, p.y]),
        x,
      ),
    );
  return seen.length === 0 ? whole : fit(Math.min(...seen), Math.max(...seen));
}

/**
 * T3356: the axes of bodeAxes zoomed to `zoom` (boxRange: `x`, `y`, `part`):
 * its frequencies, its gains or phases in its own plot, and in the other one
 * those that `lines` have at these frequencies.
 */
function zoomedAxes(axes, lines, { x, y, part }) {
  if (part === "gain") {
    return { x, gain: y, phase: fitted(lines, "phase", x, axes.phase, phaseAxis) };
  }
  const s = turn(y.min, y.max);
  const { step, values } =
    y.max - y.min < 90
      ? ticksInside(y.min, y.max)
      : { step: s, values: ticksOf({ min: s * Math.ceil(y.min / s), max: s * Math.floor(y.max / s), step: s }) };
  return { x, gain: fitted(lines, "gain", x, axes.gain, decades), phase: { ...y, step, ticks: values } };
}

/** A power of ten as a tick has it: 0.001 to 1000 written out, 1e-4 and 1e4 not. */
const logLabel = (v) => {
  const e = Math.log10(v);
  return e < -3.0001 || e > 3.9999 ? v.toExponential().replace("e+", "e") : String(v);
};

/**
 * The ticks of a log axis `{min, max}` (exponents of ten), `{exponent,
 * label}`: the powers of ten, with 2 and 5 times them over less than three
 * decades and every digit over less than one, and over many decades every
 * second or third power, for ten at most. T3356: a range of less than half a
 * decade, or with less than three of them, has round numbers a step apart.
 */
export function logTicks({ min, max }) {
  const span = max - min;
  const digits = span >= 3 ? [1] : span >= 1 ? [1, 2, 5] : [1, 2, 3, 4, 5, 6, 7, 8, 9];
  const every = Math.max(1, Math.ceil(span / 10));
  const ticks = [];
  for (let e = Math.floor(min); e <= Math.ceil(max); e++) {
    for (const d of e % every === 0 ? digits : []) {
      const value = Number(`${d}e${e}`);
      const exponent = Math.log10(value);
      if (exponent >= min - 1e-9 && exponent <= max + 1e-9) {
        ticks.push({ exponent, label: logLabel(value) });
      }
    }
  }
  return ticks.length > 2 && span >= 0.5
    ? ticks
    : ticksInside(10 ** min, 10 ** max).values.map((v) => {
        const value = Number(v.toPrecision(12));
        return { exponent: Math.log10(value), label: logLabel(value) };
      });
}

/**
 * The plot of the states `picked` (names) of `data` (bodeData), `size` pixels
 * large, T3356: zoomed to `zoom` (boxRange) unless it is null: its SVG, or
 * null when none of them moves, `areas`, the two plots' `part`, `box` and axes
 * (`x` and the gains as exponents of ten), and `points`, where each drawn
 * number is: `{x, y, state, k, part}`, `state` the index in
 * `data.states`, `k` the frequency's, `part` "gain" or "phase". Each state is
 * a line in its colour with its name beside it, broken where the state has no
 * phase; a number without a neighbour is a dot. The gains have decibels on the
 * right.
 */
export function bodeSvg(data, picked, size, zoom = null) {
  const whole = bodeAxes(data, picked);
  if (whole === null) {
    return null;
  }
  // The lines, in the axes' values: each of a state and a part, at frequencies next to each other.
  const lines = [];
  data.states.forEach((s, state) => {
    for (const part of picked.includes(s.name) ? ["gain", "phase"] : []) {
      data.frequency.forEach((f, k) => {
        const e = s.gain[k] === null ? -Infinity : Math.log10(s.gain[k]);
        if (e < whole.gain.min) {
          return;
        }
        const p = { x: Math.log10(f), y: part === "gain" ? e : s.phase[k], state, k, part };
        const last = lines.at(-1)?.at(-1);
        if (last !== undefined && last.state === state && last.part === part && last.k === k - 1) {
          lines.at(-1).push(p);
        } else {
          lines.push([p]);
        }
      });
    }
  });
  const axes = zoom === null ? whole : zoomedAxes(whole, lines, zoom);
  const narrow = size.width < NARROW;
  const gains = logTicks(axes.gain);
  const phases = (axes.phase.ticks ?? ticksOf(axes.phase)).map((v) => ({ v, label: tickLabel(v, axes.phase.step) }));
  const left = leftMargin(
    MARGIN.left,
    size.width,
    [...gains, ...phases].map((t) => t.label),
  );
  const right = Math.max(left + 40, size.width - (narrow ? NARROW_RIGHT : MARGIN.right));
  const each = Math.max(40, (size.height - MARGIN.top - MARGIN.between - MARGIN.bottom) / 2);
  const upper = { left, right, top: MARGIN.top, bottom: MARGIN.top + each };
  const lower = { left, right, top: upper.bottom + MARGIN.between, bottom: upper.bottom + MARGIN.between + each };
  const across = (e) => left + ((e - axes.x.min) / (axes.x.max - axes.x.min)) * (right - left);
  const up = (box, axis, v) => box.bottom - ((v - axis.min) / (axis.max - axis.min)) * (box.bottom - box.top);
  const areas = [
    { part: "gain", box: upper, x: axes.x, y: { min: axes.gain.min, max: axes.gain.max } },
    { part: "phase", box: lower, x: axes.x, y: { min: axes.phase.min, max: axes.phase.max } },
  ];
  /** Where the values `x`, `y` of `part` are. */
  const pixel = (part, [x, y]) => [across(x), part === "gain" ? up(upper, axes.gain, y) : up(lower, axes.phase, y)];
  /** What there is to see of each line, cut at the edges of a zoomed plot. */
  const seen = lines.flatMap((l) => {
    const [{ state, part }, at] = [l[0], l.map((p) => [p.x, p.y])];
    const cuts =
      zoom === null
        ? [at]
        : cutCurve(
            at,
            areas.find((a) => a.part === part),
          );
    return cuts.map((c) => ({ state, part, at: c.map((p) => pixel(part, p)) }));
  });
  const points = lines.flat().flatMap(({ x, y, state, k, part }) => {
    const a = areas.find((o) => o.part === part);
    if (zoom !== null && (x < a.x.min || x > a.x.max || y < a.y.min || y > a.y.max)) {
      return [];
    }
    const [px, py] = pixel(part, [x, y]);
    return [{ x: px, y: py, state, k, part }];
  });
  const classes = (state) => {
    const { colour } = data.states[state];
    return `bode c${colour % 8}${colour < 8 ? "" : " dashed"}`;
  };
  const drawn = seen.map(({ state, at }) =>
    at.length > 1
      ? `<path class="${classes(state)}" d="${pathOf(at)}"/>`
      : `<circle class="${classes(state)}" cx="${at[0][0].toFixed(2)}" cy="${at[0][1].toFixed(2)}" r="2"/>`,
  );
  const names = areas.flatMap(({ part, box }) => {
    const of = data.states.flatMap((s, state) => {
      const its = seen.filter((l) => l.state === state && l.part === part).flatMap((l) => l.at);
      return its.length === 0 ? [] : [{ text: s.name, at: its.reverse() }];
    });
    const places = placeTexts(of, { area: box, gap: 6 });
    return of.flatMap(({ text }, j) =>
      places[j] === null
        ? []
        : [`<text class="name" x="${places[j][0].toFixed(2)}" y="${places[j][1].toFixed(2)}">${escape(text)}</text>`],
    );
  });
  const xs = logTicks(axes.x).map((t) => ({ at: across(t.exponent), label: t.label }));
  const ys = gains.map((t) => ({ ...t, at: up(upper, axes.gain, t.exponent) }));
  const markup = [
    ...axesSvg(upper, {
      xs: xs.map((t) => ({ ...t, label: "" })),
      ys,
      right: narrow ? [] : ys.map((t) => ({ at: t.at, label: String(Number((20 * t.exponent).toFixed(1))) })),
      xName: "",
      yName: "gain",
      rightName: narrow ? "" : "gain (dB)",
    }),
    ...axesSvg(lower, {
      xs,
      ys: phases.map(({ v, label }) => ({ at: up(lower, axes.phase, v), label })),
      xName: "frequency (rad/s)",
      yName: "phase (degrees)",
    }),
    ...drawn,
    ...names,
  ];
  const height = Math.ceil(lower.bottom + MARGIN.bottom);
  return {
    svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${size.width}" height="${height}" viewBox="0 0 ${size.width} ${height}" role="img" aria-label="Frequency response plot">${markup.join("")}</svg>`,
    points,
    areas,
    height,
  };
}

/** The hover text of a point (bodeSvg) of `data`, the answer to `input` ("elevator", "gust w"). */
export function bodeLines(data, { state, k }, input) {
  const s = data.states[state];
  const [f, gain] = [data.frequency[k], s.gain[k]];
  return [
    `${s.name} to ${input} at ${hoverNumber(f)} rad/s (${hoverNumber(f / (2 * Math.PI))} cycles/s)`,
    `gain ${hoverNumber(gain)} (${hoverNumber(20 * Math.log10(gain))} dB)`,
    `phase ${hoverNumber(s.phase[k])} degrees`,
  ];
}

/** What a damper's `loop` has in it besides its gain, in words after a comma: a washout filter, a servo's lag (T3365). */
export const lagWords = (loop) =>
  ["washout", "servo"]
    .map((key) => (typeof loop[key] === "number" ? `, ${key} ${hoverNumber(loop[key])} s` : ""))
    .join("");

/**
 * T3351: the margins of a damper's loop in `result` (`volar bode --loop
 * --json`) in words, a line each: the loop and whether the airplane is stable
 * with it, then its gain margins and its phase margins, or that there are none
 * between the slowest and the fastest frequency. `input` is the control.
 */
export function marginLines({ loop, closed_loop: closed, gain_margins, phase_margins, frequencies }, input) {
  const degrees = loop.state.endsWith("_deg");
  const state = degrees ? loop.state.slice(0, -4) : loop.state;
  const mode = `${hoverNumber(closed.re)} 1/s${closed.im === 0 ? "" : `, ${hoverNumber(Math.abs(closed.im))} rad/s`}`;
  const between = `between ${hoverNumber(frequencies[0])} and ${hoverNumber(frequencies[1])} rad/s`;
  return [
    `${input} by minus ${hoverNumber(loop.gain)} times ${state}${lagWords(loop)}: ` +
      `${closed.stable ? "stable" : "unstable"}, the least damped mode it moves at ${mode}`,
    ...(gain_margins.length === 0
      ? [`no gain margin: the loop's phase does not pass -180 degrees ${between}`]
      : gain_margins.map(
          (m) =>
            `gain margin: ${hoverNumber(m.factor)} times the gain (${hoverNumber(20 * Math.log10(m.factor))} dB) at ${hoverNumber(m.frequency)} rad/s`,
        )),
    ...(phase_margins.length === 0
      ? [`no phase margin: the loop's gain does not pass one ${between}`]
      : phase_margins.map(
          (m) => `phase margin: ${hoverNumber(m.degrees)} degrees at ${hoverNumber(m.frequency)} rad/s`,
        )),
  ];
}

/**
 * T3350, T3354: the table of `result` (`volar bode --json` or `volar response
 * --json`), a row per frequency or time, as the command writes it; an empty
 * cell for a missing number.
 */
export function responseCsv({ columns, series }) {
  const rows = series[columns[0]].map((_, k) => columns.map((c) => series[c][k] ?? ""));
  return [columns, ...rows].map((r) => `${r.join(",")}\r\n`).join("");
}

/** T3350: the states' colours in a saved picture, as the panel's own style has them. */
export const COLOURS = ["red", "orange", "yellow", "green", "cyan", "blue", "purple", "magenta"];

/** T3350: the plot as an SVG file under its heading (see pictureFile). */
export function bodeFile(data, picked, size, { heading, notes, zoom = null }, colours = {}) {
  const { svg, height } = bodeSvg(data, picked, size, zoom);
  return pictureFile({
    svg,
    size: { width: size.width, height },
    heading,
    texts: [],
    styles: (colour) => [
      ".bode { fill: none; stroke-width: 1.75; stroke-linejoin: round; }",
      ".dashed { stroke-dasharray: 6 3; }",
      ...COLOURS.map((c, k) => `.c${k} { stroke: ${colour[c]}; }`),
    ],
    colours,
    notes,
  });
}
