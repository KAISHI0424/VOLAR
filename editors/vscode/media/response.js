// T3353: a run case's time response (`volar response --json`): what moves and
// each picked state, small plots over one time axis. Free of the DOM, for the
// unit tests.

import { BODE_STATES, COLOURS, lagWords } from "./bode.js";
import { hoverNumber } from "./numbers.js";
import { axesSvg, leftMargin, pathOf, pictureFile, tickLabel } from "./plot-frame.js";
import { cutCurve, heightsIn, ticksInside } from "./plot-zoom.js";
import { axisAdjust, ticksOf } from "./trefftz.js";

/** The margins about the plots, in pixels: numbers and a name at the left, numbers and the name of the time under the last one. */
const MARGIN = { left: 76, right: 16, top: 12, between: 14, bottom: 44 };
/** The least height of a small plot; more of them make the picture higher. */
const LEAST = 64;
/** The states whose sizes compare: velocities, rates, angles and places. */
const KINDS = [
  ["u", "v", "w"],
  ["p", "q", "r"],
  ["theta", "phi", "psi"],
  ["x", "y", "z"],
];
/** A state that moves less than this much of the largest of its kind, or of any state, only moves by rounding. */
const [NOISE, NOISE_OF_ALL] = [1e-9, 1e-12];

const number = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);
const largest = (values) => values.reduce((most, v) => Math.max(most, Math.abs(v ?? 0)), 0);

/**
 * The response in `result` (`volar response --json`): `time` (s) and
 * `states`, in BODE_STATES' order, `{name, degrees, colour, still, values}`:
 * `colour` as in the frequency response, `values` a number for each time (null
 * for one that is none), and `still` for a state that nothing or only rounding
 * moves, whose values are all zero. Null when it is no such result.
 */
export function responseData(result) {
  const series = result?.series;
  const time = series?.t;
  if (!Array.isArray(time) || time.length === 0 || !time.every((t) => number(t) !== null)) {
    return null;
  }
  const states = BODE_STATES.flatMap(([name], colour) => {
    const degrees = Array.isArray(series[`${name}_deg`]);
    const values = series[degrees ? `${name}_deg` : name];
    return Array.isArray(values) ? [{ name, degrees, colour, values: time.map((_, k) => number(values[k])) }] : [];
  });
  if (states.length === 0) {
    return null;
  }
  const peaks = new Map(states.map((s) => [s.name, largest(s.values)]));
  const all = Math.max(...peaks.values());
  return {
    time,
    states: states.map((s) => {
      const kind = KINDS.find((names) => names.includes(s.name));
      const of = Math.max(...kind.map((n) => peaks.get(n) ?? 0));
      const still = peaks.get(s.name) <= Math.max(NOISE * of, NOISE_OF_ALL * all);
      return { ...s, still, values: still ? s.values.map(() => 0) : s.values };
    }),
  };
}

/**
 * T3357: `data` (responseData) with what the same input does with a damper at
 * work beside it, `result` (`volar response --damper --json`): each state's
 * `damped` values, `still` only for one that rests in both, and `damper`,
 * `{control, state, gain, washout, servo, still, moved}`, `moved` how far the damper
 * has turned its control at each time, all zero where the state it feels
 * rests. `data` itself for another result.
 */
export function withDamper(data, result) {
  const damped = responseData(result);
  const { damper, series } = result ?? {};
  if (
    data === null ||
    damped === null ||
    !Array.isArray(series.damper) ||
    damped.time.length !== data.time.length ||
    damped.time.some((t, k) => t !== data.time[k])
  ) {
    return data;
  }
  const of = (name) => damped.states.find((s) => s.name === name);
  const state = damper.state.replace(/_deg$/, "");
  const still = of(state)?.still !== false;
  return {
    ...data,
    states: data.states.map((s) => ({
      ...s,
      still: s.still && of(s.name)?.still !== false,
      damped: of(s.name)?.values ?? data.time.map(() => null),
    })),
    damper: { ...damper, state, still, moved: data.time.map((_, k) => (still ? 0 : number(series.damper[k]))) },
  };
}

/** T3357: what is said of the damper of `data` (withDamper) above the plots, "" without one. */
export function damperText({ damper, time }) {
  if (damper === undefined) {
    return "";
  }
  const loop = `${damper.control} by minus ${hoverNumber(damper.gain)} times ${damper.state}${lagWords(damper)}`;
  if (damper.still) {
    return `${loop}: this input does not move ${damper.state}, so the damper does nothing`;
  }
  const sizes = damper.moved.map((v) => Math.abs(v ?? 0));
  const most = Math.max(...sizes);
  return `${loop}: at most ${hoverNumber(most)} degrees, at ${hoverNumber(time[sizes.indexOf(most)])} s; the thin lines are without it`;
}

/**
 * What moves, as corners `[time, value]` until `end`: `step` from time 0, or
 * for a `doublet` (s, null for none) as long, then its negative as long, then
 * nothing.
 */
export function inputCorners({ step, doublet = null }, end) {
  if (doublet === null) {
    return [
      [0, 0],
      [0, step],
      [end, step],
    ];
  }
  const whole = [
    [0, 0],
    [0, step],
    [doublet, step],
    [doublet, -step],
    [2 * doublet, -step],
    [2 * doublet, 0],
    [end, 0],
  ];
  const cut = whole.filter(([t]) => t < end);
  return [...cut, [end, cut.at(-1)[1]]];
}

/** The axis of a small plot: round limits about its values and zero; -1 to 1 where nothing moves. */
export function valueAxis(values) {
  const numbers = values.filter((v) => v !== null);
  const [min, max] = [Math.min(0, ...numbers), Math.max(0, ...numbers)];
  return min === max ? { min: -1, max: 1, step: 1 } : axisAdjust(min, max);
}

/** The ticks of `axis` for a plot `high` pixels high: every one, or every second or third with its zero, 14 pixels apart. */
function spacedTicks(axis, high) {
  const all = axis.ticks ?? ticksOf(axis);
  const every = Math.max(1, Math.ceil((14 * (all.length - 1)) / high));
  return all.filter((v) => Math.round(v / axis.step) % every === 0);
}

/** The unit of state `s`, where it is told: angles and rates in degrees, or radians. */
function unitOf({ name, degrees }) {
  const angle = degrees ? "deg" : "rad";
  return KINDS[1].includes(name) ? `${angle}/s` : KINDS[2].includes(name) ? angle : "";
}

/**
 * The plots of the states `picked` (names) of `data` (responseData) under one
 * of what moves (`input`: `{name, step, doublet}`) and, with a damper at work
 * (withDamper), one of how far it turns its control; each state is then drawn
 * thin without the damper, and its points are those with it. `size` pixels large, or
 * higher where the plots need it: its SVG, `height`, and `points`, where each
 * number is: `{x, y, state, k}`, `state` the index in `data.states`, `k` the
 * time's. T3356: zoomed to `zoom` (boxRange) unless it is null: every plot to
 * its times, the one of its `part` to its values, the others to theirs at
 * these times. `areas` are the plots' `part` ("input", "damper" or a state's
 * name), `box` and axes. Null when none is picked.
 */
export function responseSvg(data, picked, size, input, zoom = null) {
  const shown = data.states.flatMap((s, state) => (picked.includes(s.name) ? [{ s, state }] : []));
  if (shown.length === 0) {
    return null;
  }
  // The plots above the states'.
  const over = data.damper === undefined ? 1 : 2;
  const count = shown.length + over;
  const room = size.height - MARGIN.top - MARGIN.bottom - (count - 1) * MARGIN.between;
  const high = Math.max(LEAST, Math.floor(room / count));
  const boxOf = (j) => {
    const top = MARGIN.top + j * (high + MARGIN.between);
    return { left, right, top, bottom: top + high };
  };
  const start = data.time[0];
  const end = data.time.at(-1) > start ? data.time.at(-1) : start + 1;
  const first = zoom?.x.min ?? start;
  const span = (zoom?.x.max ?? end) - first;
  const ticks = axisAdjust(first, first + span);
  const up = (box, axis, v) => box.bottom - ((v - axis.min) / (axis.max - axis.min)) * high;
  const areas = [];
  /** The axis of the plot of `part`, whose lines in values are `lines`: about what they have at the times drawn, or zoomed. */
  const axisOf = (part, lines) => {
    if (zoom === null) {
      return valueAxis(lines.flat().map(([, v]) => v));
    }
    if (zoom.part === part) {
      const { step, values } = ticksInside(zoom.y.min, zoom.y.max);
      return { ...zoom.y, step, ticks: values };
    }
    return valueAxis(lines.flatMap((l) => heightsIn(l, zoom.x)));
  };
  const corners = [inputCorners(input, end)];
  const inputAxis = axisOf("input", corners);
  /** The curve through `values`: a line for each run of numbers. */
  const curve = (values) => {
    const lines = [[]];
    values.forEach((v, k) => (v === null ? lines.push([]) : lines.at(-1).push([data.time[k], v])));
    return lines.filter((l) => l.length > 0);
  };
  const moved = over === 2 ? curve(data.damper.moved) : [];
  const damperAxis = over === 2 ? axisOf("damper", moved) : null;
  const drawnStates = shown.map(({ s, state }) => {
    const [main, without] = [s.damped ?? s.values, s.damped === undefined ? [] : s.values];
    return { s, state, main, without, axis: axisOf(s.name, [...curve(without), ...curve(main)]) };
  });
  /** The numbers on an axis, and what they read. */
  const labelled = (axis) => spacedTicks(axis, high).map((v) => ({ v, label: tickLabel(v, axis.step) }));
  const all = [inputAxis, ...(damperAxis === null ? [] : [damperAxis]), ...drawnStates.map((d) => d.axis)];
  const left = leftMargin(
    MARGIN.left,
    size.width,
    all.flatMap(labelled).map((t) => t.label),
  );
  const right = Math.max(left + 40, size.width - MARGIN.right);
  const across = (t) => left + ((t - first) / span) * (right - left);
  const xs = ticksOf(ticks)
    .filter((t) => t >= first - 1e-9 * span && t <= first + span * (1 + 1e-9))
    .map((t) => ({ at: across(t), label: tickLabel(t, ticks.step) }));
  const frame = (j, axis, name, part) => {
    const box = boxOf(j);
    areas.push({ part, box, x: { min: first, max: first + span }, y: { min: axis.min, max: axis.max } });
    const under = j === count - 1;
    return [
      ...axesSvg(box, {
        xs: under ? xs : xs.map((t) => ({ ...t, label: "" })),
        ys: labelled(axis).map(({ v, label }) => ({ at: up(box, axis, v), label })),
        xName: under ? "time (s)" : "",
        yName: name,
      }),
      ...(axis.min <= 0 && axis.max >= 0
        ? [`<path class="axis zero" d="M ${left} ${up(box, axis, 0).toFixed(2)} H ${right}"/>`]
        : []),
    ];
  };
  /** The lines `lines` (in values) of plot `j`, cut at the edges of a zoomed one. */
  const drawn = (j, axis, lines, style) =>
    lines
      .flatMap((l) => (zoom === null ? [l] : cutCurve(l, { x: { min: first, max: first + span }, y: axis })))
      .map((l) => l.map(([t, v]) => [across(t), up(boxOf(j), axis, v)]))
      .map((l) => `<path class="response ${style}" d="${pathOf(l.length > 1 ? l : [l[0], l[0]])}"/>`);
  const points = [];
  const plots = drawnStates.flatMap(({ s, state, main, without, axis }, i) => {
    const [j, colour] = [i + over, `c${s.colour % 8}`];
    main.forEach((v, k) => {
      const t = data.time[k];
      if (v !== null && (zoom === null || (t >= first && t <= first + span && v >= axis.min && v <= axis.max))) {
        points.push({ x: across(t), y: up(boxOf(j), axis, v), k, state });
      }
    });
    const unit = unitOf(s);
    return [
      ...frame(j, axis, `${s.name}${unit === "" ? "" : ` (${unit})`}`, s.name),
      ...drawn(j, axis, curve(without), `without ${colour}`),
      ...drawn(j, axis, curve(main), colour),
    ];
  });
  const damper = () => [
    ...frame(1, damperAxis, `${data.damper.control} (damper)`, "damper"),
    ...drawn(1, damperAxis, moved, "input"),
  ];
  const markup = [
    ...frame(0, inputAxis, input.name, "input"),
    ...drawn(0, inputAxis, corners, "input"),
    ...(over === 2 ? damper() : []),
    ...plots,
  ];
  const height = boxOf(count - 1).bottom + MARGIN.bottom;
  return {
    svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${size.width}" height="${height}" viewBox="0 0 ${size.width} ${height}" role="img" aria-label="Time response plot">${markup.join("")}</svg>`,
    points,
    areas,
    height,
  };
}

/** The hover text of a point (responseSvg) of `data`. */
export function responseLines(data, { state, k }) {
  const s = data.states[state];
  const unit = unitOf(s);
  const still = s.still ? ["the input does not move it"] : [];
  const said = (v) => `${v === null ? "none" : hoverNumber(v)}${unit === "" ? "" : ` ${unit}`}`;
  return [
    `${s.name} ${said((s.damped ?? s.values)[k])}`,
    ...(s.damped === undefined || s.still ? [] : [`without the damper ${said(s.values[k])}`]),
    `at ${hoverNumber(data.time[k])} s`,
    ...still,
  ];
}

/** T3354: the plots as an SVG file under their heading (see pictureFile). */
export function responseFile(data, picked, size, input, { heading, notes, zoom = null }, colours = {}) {
  const text = damperText(data);
  const { svg, height } = responseSvg(data, picked, size, input, zoom);
  return pictureFile({
    svg,
    size: { width: size.width, height },
    heading,
    texts: text === "" ? [] : [{ text, x: 12, line: 0 }],
    styles: (colour) => [
      ".response { fill: none; stroke-width: 1.75; stroke-linejoin: round; }",
      `.input { stroke: ${colour.text}; }`,
      ".without { stroke-width: 0.75; }",
      ".zero { stroke-dasharray: 1 3; }",
      ...COLOURS.map((c, k) => `.c${k} { stroke: ${colour[c]}; }`),
    ],
    colours,
    notes,
  });
}
