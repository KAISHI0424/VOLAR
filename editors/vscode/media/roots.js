// T2845: AVL's root locus plot (plsubs.f PLROOT, as aplotmd.f PLEMAP draws
// it for the MODE menu's N and P) of every run case's eigenvalues: which
// roots it shows, its axis limits and its Hz axis, and the table of the
// cases' parameters above it (PLTPAR). Free of the DOM, so the unit tests
// compare it with AVL's own hardcopies (tests/data/plots).

import { axisAdjust } from "./trefftz.js";

const TPI = 6.2831853071795864769;

/** PLTPAR's columns: `[name, where the modes JSON has it, key]`, in AVL's order (avl.f's LPPAR). */
export const PARAMETERS = [
  ["alpha", "state", "alpha"],
  ["beta", "state", "beta"],
  ["CL", "parameters", "CL"],
  ["CDo", "parameters", "CDo"],
  ["bank", "parameters", "bank"],
  ["V", "state", "velocity"],
  ["rho", "parameters", "density"],
  ["R turn", "parameters", "turn_radius"],
  ["X cg", "parameters", "xcg"],
  ["Z cg", "parameters", "zcg"],
  ["mass", "state", "mass"],
];

/**
 * `AXISADJ2` (plutil.f): round limits for the range `min` to `max` with at
 * most twelve ticks: `{min, max, step}`.
 */
export function axisAdjust2(min, max) {
  const span = max - min === 0 ? 1 : max - min;
  const power = 10 ** Math.trunc(Math.log10(span));
  const step = ([0.1, 0.2, 0.5, 1].find((s) => 1 + Math.trunc(span / power / s) <= 12) ?? 1) * power;
  return { min: step * Math.floor(min / step), max: step * Math.ceil(max / step), step };
}

/**
 * The plot's cases from `result` (`volar modes --json`): each case's number,
 * PLTPAR's numbers (0 for one below 1e-8) and its roots, the modes with
 * `omega` of -1e-4 or more (a pair once): `{re, im, mode}`, `mode` its index
 * among the case's modes; T2867: `apart` tells it from others of its title
 * (from `apart`, by number: "beta 5"). A case whose numbers don't read is left out.
 */
export function rootCases(result, apart = {}) {
  const cases = Array.isArray(result?.cases) ? result.cases : [];
  return cases.flatMap((c) => {
    const modes = Array.isArray(c?.modes) ? c.modes : [];
    const roots = modes
      .map((m, mode) => ({ ...m, vector: undefined, mode }))
      .filter((m) => Number.isFinite(m.re) && Number.isFinite(m.im));
    if (roots.length === 0) {
      return [];
    }
    const parameters = PARAMETERS.map(([, part, key]) => {
      const v = c[part]?.[key];
      return typeof v === "number" ? (Math.abs(v) < 1e-8 ? 0 : v) : null;
    });
    return [{ case: c.case, apart: apart[c.case] ?? "", parameters, roots: roots.filter((r) => r.im >= -1e-4) }];
  });
}

/**
 * PLROOT's axes for `cases`: `x` (sigma) and `y` (omega) with round limits,
 * omega from 0, neither span under twice the other's step; null without a
 * root. A sigma of round-off doesn't open one more step.
 */
export function rootAxes(cases) {
  const roots = cases.flatMap((c) => c.roots);
  if (roots.length === 0) {
    return null;
  }
  const peak = roots.reduce((m, r) => Math.max(m, Math.abs(r.re), Math.abs(r.im)), 0);
  const res = roots.map((r) => (Math.abs(r.re) < 1e-9 * peak ? 0 : r.re));
  let x = axisAdjust(Math.min(...res), Math.max(...res));
  let y = axisAdjust(0, Math.max(...roots.map((r) => r.im)));
  if (x.max - x.min < 2 * y.step) {
    x = axisAdjust(x.max - 2 * y.step, x.max);
  }
  if (y.max - y.min < 2 * x.step) {
    y = axisAdjust(y.min, y.min + 2 * x.step);
  }
  return { x, y };
}

/** PLROOT's axis at the right, omega / 2 pi in cycles per unit of time, inside the axis `y`: `{min, max, step}`. */
export function hertzAxis(y) {
  const [low, high] = [y.min / TPI, y.max / TPI];
  let { min, max, step } = axisAdjust2(low, high);
  if (step > 0.49 * (max - min)) {
    step *= 0.5;
  }
  min += min < low ? step : 0;
  max -= max > high ? step : 0;
  return { min, max, step };
}

/** AVL's colour of run case `n` (avl.f's IRCOLOR: eight in turn), from 0. */
export const caseColour = (n) => (n - 1) % 8;

/** Whether AVL writes the case number beside each root: when the plot has more than one case. */
export const numbered = (cases) => cases.length > 1;

/**
 * T3285: what the panel sweeps: `[key, label, the request's sweep]` of
 * `volar/locus`; a "loop" gets the damper's control and state too.
 */
export const SWEEPS = [
  ["speed", "speed", { parameter: "speed" }],
  ["level", "speed in level flight", { parameter: "speed", level: true }],
  ["mass", "mass", { parameter: "mass" }],
  // T3306: the case trimmed again at each place.
  ["cg", "center of gravity (X_cg)", { parameter: "cg" }],
  ["loop", "damper's gain", { parameter: "loop", degrees: true }],
];

/** The states a damper takes, in AVL's order, with its words for them. */
export const STATES = [
  ["u", "u"],
  ["w", "w"],
  ["q", "q (pitch rate)"],
  ["theta", "theta (pitch)"],
  ["v", "v"],
  ["p", "p (roll rate)"],
  ["r", "r (yaw rate)"],
  ["phi", "phi (bank)"],
];

/**
 * A range to begin with for sweep `key` of case `c` (rootCases): half to one
 * and a half times its speed or mass, a quarter of the chord `cref` to either
 * side of its center of gravity (T3306), and gains to either side of 0; ""
 * when it has no such number.
 */
export function firstRange(key, c, cref) {
  if (key === "loop") {
    return "-0.5:0.5:41";
  }
  const from = { mass: "mass", cg: "X cg" }[key] ?? "V";
  const v = c?.parameters[PARAMETERS.findIndex(([name]) => name === from)] ?? null;
  if (key === "cg") {
    // As many decimals as the chord has with three digits.
    const decimals = Math.min(Math.max(2 - Math.floor(Math.log10(cref)), 0), 12);
    const place = (x) => String(Number(x.toFixed(decimals)));
    return v === null || !(cref > 0) ? "" : `${place(v - cref / 4)}:${place(v + cref / 4)}:11`;
  }
  const text = (f) => String(Number((f * v).toPrecision(3)));
  return v === null || v <= 0 ? "" : `${text(0.5)}:${text(1.5)}:21`;
}

/**
 * The curves of a sweep, `volar locus --json`'s object: `lines`, each mode's
 * roots as `{re, im}` from row to row, and `dots`, the roots with their row's
 * `value` (`last` in the last row); of a pair only the one above, as in
 * rootCases. A row without the mode breaks its line, and where a pair meets
 * the axis its two real roots each have a line from it. T3166: `trims` is
 * whether each speed was trimmed again, null without section polars. Null for
 * no such object.
 */
export function sweepCurves(result) {
  const { columns, series, parameter } = result ?? {};
  const values = Array.isArray(columns) ? series?.[columns[0]] : undefined;
  if (!Array.isArray(values)) {
    return null;
  }
  const [lines, dots] = [[], []];
  const above = (p) => p.im >= -1e-4;
  // T3164: the point on the sigma axis at which the root `last` of the row before and `p` of
  // `row` are one with another root, when one of the two is an oscillation's and the other real.
  const meeting = (last, p, row) => {
    const parts = p.im === 0;
    if (parts === (last.im === 0)) {
      return [];
    }
    const [from, to, real] = [values[row - 1], values[row], parts ? p : last];
    const far = (m) => Math.abs(m.re - real.re);
    const [at] = (result.meetings ?? [])
      .filter((m) => m.does === (parts ? "parts" : "joins") && (m.value - from) * (m.value - to) <= 0)
      .sort((a, b) => far(a) - far(b));
    return at === undefined ? [] : [{ re: at.re, im: 0 }];
  };
  const said = (k, row) => {
    // T3335: its place in LEVELS, null without the levels.
    const at = LEVELS.findIndex(([key]) => key === result.mode_levels?.[k - 1]?.[row]);
    // T3289: the mode's name there; a server of an older version gives none.
    return { name: result.names?.[k - 1]?.[row] ?? null, level: at < 0 ? null : at };
  };
  for (let k = 1; Array.isArray(series[`re${k}`]) && Array.isArray(series[`im${k}`]); k++) {
    let line = [];
    let last = null;
    const end = () => {
      if (line.length > 1) {
        lines.push(line);
      }
      line = [];
    };
    values.forEach((value, row) => {
      const [re, im] = [series[`re${k}`][row], series[`im${k}`][row]];
      const p = Number.isFinite(re) && Number.isFinite(im) ? { re, im } : null;
      if (p === null) {
        end();
      } else if (above(p)) {
        // From the lower root of a pair: the one above it.
        line.push(...(last !== null && !above(last) ? [{ re: last.re, im: -last.im }] : []));
        line.push(...(last === null ? [] : meeting(last, p, row)), p);
        dots.push({ ...p, value, ...said(k, row), mode: k, row, last: row === values.length - 1 });
      } else {
        if (line.length > 0) {
          line.push(...meeting(last, p, row), { re, im: -im });
          end();
        }
        // T3365: the lower half of an oscillation of a filter or a servo with a mode of
        // the airplane is that mode's (T3362): its dot lies on the other's.
        const own = said(k, row).name;
        const mate = columns.findIndex((_, j) => series[`re${j}`]?.[row] === re && series[`im${j}`]?.[row] === -im);
        if (own !== null && mate > 0 && result.names[mate - 1]?.[row] !== own) {
          dots.push({ re, im: -im, value, ...said(k, row), mode: k, row, last: row === values.length - 1 });
        }
      }
      last = p;
    });
    end();
  }
  const loop = result.loop ?? null;
  // T3344, T3365: with a washout filter and with a servo, their time constants.
  const lags = ["washout", "servo"]
    .filter((key) => typeof loop?.[key] === "number")
    .map((key) => `${key} ${loop[key]} s`);
  const lagged = lags.length === 0 ? "" : ` (${lags.join(", ")})`;
  const name = loop === null ? parameter : `gain of ${loop.control} on ${loop.state}${lagged}`;
  // T3166: with section polars, whether each speed is trimmed again or takes the run case's trimmed state.
  const trims = parameter !== "velocity" || typeof result.polars !== "string" ? null : Array.isArray(result.trims);
  // T3294: where a mode turns unstable or stable; not asked for with a trim at each speed.
  const crossings = result.crossings ?? [];
  // T3774: where an oscillation parts into two real modes, or two join.
  const meetings = result.meetings ?? [];
  // T3335: the category and class that the levels are for.
  const levels = result.levels ?? null;
  // T3339: and where a mode changes its level.
  const changes = result.level_changes ?? [];
  const [from, to] = [values[0], values.at(-1)];
  return { case: result.case, name, trims, from, to, lines, dots, crossings, meetings, levels, changes };
}

/** T3335: MIL-F-8785C's levels from the best: their names in the JSON and in words, as `volar locus --levels` has them. */
export const LEVELS = [
  ["one", "level 1 (satisfactory)"],
  ["two", "level 2 (acceptable)"],
  ["three", "level 3 (controllable)"],
  ["worse", "worse than Level 3"],
];

/**
 * T3335: each mode of `curves` (sweepCurves) with the spans of the swept value
 * over which it keeps a level: `[name, [{level, from, to}]]` in the order in
 * which the modes first come, as `volar locus --levels` lists them. Of several
 * roots of one name at a value the worst counts; a value without the mode
 * ends its span.
 */
export function levelSpans(curves) {
  const modes = new Map();
  const roots = curves.dots.filter((p) => p.level !== null && p.name !== null);
  for (const p of [...roots].sort((a, b) => a.row - b.row || a.mode - b.mode)) {
    const rows = modes.get(p.name) ?? new Map();
    rows.set(p.row, { value: p.value, level: Math.max(p.level, rows.get(p.row)?.level ?? 0) });
    modes.set(p.name, rows);
  }
  return [...modes].map(([name, rows]) => {
    const spans = [];
    for (const [row, { value, level }] of rows) {
      const last = spans.at(-1);
      if (last !== undefined && last.level === level && rows.has(row - 1)) {
        last.to = value;
      } else {
        spans.push({ level, from: value, to: value });
      }
    }
    return [name, spans];
  });
}

/**
 * T3372: where dot `p` of `dots` (sweepCurves') is one of the two real roots
 * of a short period or Dutch roll at its value: the two as one motion,
 * `{frequency, damping}`, and `other`, the other root's dot. Null for any
 * other dot, and when one of the two grows or is zero.
 */
export function pairOf(dots, p) {
  const real = (d) => Math.abs(d.im) <= 1e-4;
  if (!["short_period", "dutch_roll"].includes(p.name) || !real(p)) {
    return null;
  }
  const others = dots.filter((d) => d !== p && d.name === p.name && d.value === p.value && real(d));
  const product = others.length === 1 ? p.re * others[0].re : 0;
  if (!(product > 0)) {
    return null;
  }
  const frequency = Math.sqrt(product);
  return { frequency, damping: -(p.re + others[0].re) / (2 * frequency), other: others[0] };
}

/** T3290: what the plot under a sweep's curves can draw against the swept value: its key, its name and each root's number (null for none: a real root doesn't oscillate). */
export const LOWER = [
  ["damping", "damping ratio", (p) => (p.im > 1e-4 ? -p.re / Math.hypot(p.re, p.im) : null)],
  ["frequency", "natural frequency (rad/s)", (p) => (p.im > 1e-4 ? Math.hypot(p.re, p.im) : null)],
  ["sigma", "sigma (1/s)", (p) => p.re],
];

/**
 * T3290: the lines of `key` (of {@link LOWER}) of `curves` (sweepCurves)
 * against the swept value: `lines`, each the points `{value, y, dot, name}` of
 * one mode over values that follow each other (`dot` the index of its root in
 * `curves.dots`), broken where the mode has no number, the `x` and `y`
 * axes, with 0 on the latter, and `marks` (T3294), `{value, y}` where a mode
 * turns unstable or stable. T3374: a line of the damping ratio or frequency
 * goes on where its mode is two real roots, with the numbers of the two as
 * one motion, once for the two.
 */
export function lowerCurves(curves, key) {
  const [, name, number] = LOWER.find(([k]) => k === key);
  const lines = [];
  let last = null;
  const oscillates = (mode, name) => curves.dots.some((d) => d.mode === mode && d.name === name && d.im > 1e-4);
  /** The pair's number at the root in the column of its oscillation, else in the first; null at the other. */
  const paired = (p) => {
    const pair = key === "sigma" ? null : pairOf(curves.dots, p);
    if (pair === null) {
      return null;
    }
    const [own, others] = [p, pair.other].map((d) => oscillates(d.mode, p.name));
    return (own === others ? p.mode < pair.other.mode : own) ? pair[key] : null;
  };
  curves.dots.forEach((p, dot) => {
    const y = number(p) ?? paired(p);
    if (y === null) {
      return;
    }
    if (last === null || last.mode !== p.mode || last.row + 1 !== p.row) {
      lines.push([]);
    }
    lines.at(-1).push({ value: p.value, y, dot, name: p.name });
    last = p;
  });
  const axis = (from, to) => (to - from > 1e-9 ? axisAdjust(from, to) : axisAdjust(from - 1, to + 1));
  const ys = lines.flat().map((p) => p.y);
  const marks = curves.crossings.flatMap(({ value, frequency }) => {
    const y = number({ re: 0, im: frequency });
    return y === null ? [] : [{ value, y: y + 0 }];
  });
  return {
    name,
    lines,
    marks,
    x: axis(Math.min(curves.from, curves.to), Math.max(curves.from, curves.to)),
    y: axis(Math.min(0, ...ys), Math.max(0, ...ys)),
  };
}
