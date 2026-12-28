// T3009: the stall curve plot: the lift curve past stall of `volar stall
// --json` (docs/decambering.md) with the lattice's own lift beside it, the
// largest lift and where stall starts, and (T3020) under it the roll damping
// or a control's rolling moment of `--damping`, (T3060) the pitching moment, or
// (T3401) the roll rate a dropped wing settles at, as SVG markup for the size of the panel. Free of the DOM, for the unit tests.

import { axesSvg, escape, pictureFile, tickLabel } from "./plot-frame.js";
import { axisAdjust, ticksOf } from "./trefftz.js";

const MARGIN = { left: 60, right: 18, top: 34, bottom: 44 };
/** T3020: the lift plot's part of the height above the lower plot, and the room between them. */
const LIFT = 0.58;
const BETWEEN = 34;
/** A plot narrower than this has the two lines of its key under each other. */
const KEY_WIDTH = 470;
/** T3443: from one line of a key to the next. */
const KEY_ROW = 16;
/** The width of a letter of the marks' 12 pixel text, on average. */
const LETTER = 6.2;

const number = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);
const short = (v, digits = 5) => String(Number(v.toPrecision(digits)) + 0);

/** T3401: the lower plot's names of the steady p'b/2V with the right and the left wing dropped (`volar stall --autorotation`). */
export const SPINS = { right: "p'b/2V right", left: "p'b/2V left" };

/** T3020: a state's numbers for the lower plot: `Clp` and `Cl_d(NAME)` per control with `volar stall --damping`, those of {@link SPINS}, and (T3060) `Cm`. */
const rollOf = (p) => ({
  ...(p.Clp === undefined ? {} : { Clp: number(p.Clp) }),
  ...Object.fromEntries(Object.entries(p.Cl_d ?? {}).map(([name, v]) => [`Cl_d(${name})`, number(v)])),
  ...(p.autorotation === undefined
    ? {}
    : Object.fromEntries(Object.entries(SPINS).map(([side, name]) => [name, number(p.autorotation?.[side]?.rate)]))),
  ...(p.Cm === undefined ? {} : { Cm: number(p.Cm) }),
});

/** T3401: the p'b/2V from which a roll drives itself, by the names of {@link SPINS}; null where every roll dies out. */
const drivenFrom = (p) =>
  Object.fromEntries(Object.entries(SPINS).map(([side, name]) => [name, number(p.autorotation?.[side]?.from)]));

/** T3401: whether the left wing's steady rolls are the right one's mirrored at every state. */
const mirrored = ({ points }) =>
  points.every(({ roll: r }) => {
    const [right, left] = [r[SPINS.right] ?? null, r[SPINS.left] ?? null];
    return right === null || left === null ? right === left : Math.abs(right + left) <= 1e-6;
  });

/**
 * T3020: what the lower plot can draw of `curve`: "Clp" and "Cl_d(NAME)" per
 * control with `--damping`, "Cm", and (T3401) those of {@link SPINS}, the left
 * one only where it isn't the right one's mirror image.
 */
export const rolls = (curve) =>
  [...new Set(curve.points.flatMap((p) => Object.keys(p.roll)))].filter(
    (name) => name !== SPINS.left || !mirrored(curve),
  );

/** T3404: all the numbers of `name` of {@link rolls} at state `p` that the lower plot draws: a dropped wing's roll has the rate it is driven from too. */
const drawnAt = (p, name) => [p.roll[name] ?? null, p.from[name] ?? null].filter((v) => v !== null);

/** T3401: whether `curve` has a number to draw for `name` of {@link rolls}: a wing's roll may die out at every angle. */
export const hasRoll = (curve, name) => curve.points.some((p) => drawnAt(p, name).length > 0);

/**
 * T3020: the angles where a roll drives itself, `[from, to]` in the order
 * solved: between two states next to each other the damping goes straight, so
 * a range starts and ends where that line crosses zero. A state without a
 * number ends a range.
 */
export function drivenRanges({ points }) {
  const ranges = [];
  points.slice(1).forEach((b, k) => {
    const a = points[k];
    const [u, v] = [a.roll.Clp ?? null, b.roll.Clp ?? null];
    if (u === null || v === null || (u <= 0 && v <= 0)) {
      return;
    }
    const zero = a.alpha + (u / (u - v)) * (b.alpha - a.alpha);
    ranges.push([u > 0 ? a.alpha : zero, v > 0 ? b.alpha : zero]);
  });
  return ranges.reduce((all, r) => {
    const last = all.at(-1);
    return last !== undefined && last[1] === r[0] ? [...all.slice(0, -1), [last[0], r[1]]] : [...all, r];
  }, []);
}

/** T3020: the lower plot's axis for `name` of {@link rolls}: round limits with 0; a control without any roll has room about it. */
export function rollAxis(curve, name) {
  const values = curve.points.flatMap((p) => drawnAt(p, name));
  const [low, high] = [Math.min(0, ...values), Math.max(0, ...values)];
  return high - low < 1e-9 ? { min: -0.001, max: 0.001, step: 0.0005 } : axisAdjust(low, high);
}

/**
 * The curve in `result` (`volar stall --json`): `points`, a state per angle
 * in the order solved, `{alpha, CL, lattice, CDvis, stalled, onBranch,
 * message, roll, from}` (null for a missing number, `stalled` the count of strips,
 * T3020: `roll` the lower plot's numbers by the names of {@link rolls}, T3401:
 * `from` where a roll drives itself from),
 * `peak`, the largest lift `{alpha, CL}`, `onset`, where stall starts
 * `{alpha, at}` (`at` its strip in words), and T3430: `rollsFrom`, the angle
 * from which a dropped wing keeps rolling, each null without one. Null when
 * there are no states.
 */
export function stallCurve(result) {
  const states = Array.isArray(result?.points) ? result.points : [];
  const points = states.flatMap((p) =>
    number(p?.alpha) === null
      ? []
      : [
          {
            alpha: p.alpha,
            CL: number(p.CL),
            lattice: number(p.CL_lattice),
            CDvis: number(p.CDvis),
            stalled: Array.isArray(p.stalled) ? p.stalled.length : 0,
            onBranch: p.on_branch !== false,
            message: typeof p.message === "string" ? p.message : "",
            roll: rollOf(p),
            from: drivenFrom(p),
          },
        ],
  );
  if (!points.some((p) => p.CL !== null)) {
    return null;
  }
  const [peak, onset] = [result.CLmax, result.onset];
  const strip = onset?.at;
  return {
    points,
    peak: number(peak?.CL) === null || number(peak?.alpha) === null ? null : { alpha: peak.alpha, CL: peak.CL },
    onset:
      number(onset?.alpha) === null
        ? null
        : {
            alpha: onset.alpha,
            at:
              strip === null || typeof strip !== "object"
                ? ""
                : `strip ${strip.strip} (${strip.surface}, y ${short(strip.y, 4)})`,
          },
    rollsFrom: number(result.autorotation_from),
  };
}

/** The plot's axes, round limits around every angle and lift: `x` (alpha) and `y` (CL, with 0), `{min, max, step}` each. */
export function stallAxes({ points }) {
  const alphas = points.map((p) => p.alpha);
  let [first, last] = [Math.min(...alphas), Math.max(...alphas)];
  if (first === last) {
    [first, last] = [first - 1, last + 1];
  }
  const lifts = points.flatMap((p) => [p.CL, p.lattice]).filter((v) => v !== null);
  return {
    x: axisAdjust(first, last),
    y: axisAdjust(Math.min(0, ...lifts), Math.max(0, ...lifts)),
  };
}

/** The label of the largest lift, of the start of stall, and (T3430) of the angle from which a dropped wing keeps rolling. */
export const peakText = (peak) => `largest CL ${short(peak.CL, 4)} at ${short(peak.alpha, 4)} deg`;
export const onsetText = (onset) =>
  `stall starts at ${short(onset.alpha, 4)} deg${onset.at === "" ? "" : `, ${onset.at}`}`;
export const rollsText = (alpha) => `keeps rolling from ${short(alpha, 4)} deg`;
/** T3439: the same in fewer words, for a narrow plot. */
export const SHORT = {
  peak: (peak) => `CL ${short(peak.CL, 4)} at ${short(peak.alpha, 4)} deg`,
  onset: (onset) => `stall at ${short(onset.alpha, 4)} deg`,
  rolls: (alpha) => `rolls from ${short(alpha, 4)} deg`,
};

/**
 * T3443: the lines of a key of `items` (`words` after a mark, `room` pixels
 * to the next one) in `width` pixels, each item with its place `at` from the
 * left: the next line starts where its words would go past the end.
 */
export function keyRows(items, width) {
  const rows = [];
  let at = 0;
  for (const item of items) {
    if (rows.length === 0 || at + 30 + LETTER * item.words.length > width) {
      rows.push([]);
      at = 0;
    }
    rows.at(-1).push({ ...item, at });
    at += item.room;
  }
  return rows;
}

/** Whether the line from `a` to `b` (`[x, y]` each) passes through `box`. */
export function crosses([ax, ay], [bx, by], box) {
  let [from, to] = [0, 1];
  for (const [start, step, low, high] of [
    [ax, bx - ax, box.left, box.right],
    [ay, by - ay, box.top, box.bottom],
  ]) {
    if (step === 0) {
      if (start <= low || start >= high) {
        return false;
      }
      continue;
    }
    const [t0, t1] = [(low - start) / step, (high - start) / step];
    [from, to] = [Math.max(from, Math.min(t0, t1)), Math.min(to, Math.max(t0, t1))];
  }
  return from < to;
}

/** The box of a label `width` pixels wide in the middle at `x`, on the line `y`. */
export const labelBox = ({ x, y }, width) => ({
  left: x - width / 2,
  right: x + width / 2,
  top: y - 11,
  bottom: y + 4,
});

/**
 * T3433: where a label `width` wide goes in the plot `box`: at `want` or as
 * near to it as none of `lines` (lists of `[x, y]`) passes through it and
 * none of the boxes `others` touches it. Null where there is no such place.
 */
export function labelSpot(want, width, box, lines, others) {
  const [least, most] = [box.left + width / 2, box.right - width / 2];
  const free = (at) => {
    const b = labelBox(at, width);
    return (
      !others.some((o) => o.left < b.right && o.right > b.left && o.top < b.bottom && o.bottom > b.top) &&
      !lines.some((line) => line.some((p, i) => i > 0 && crosses(line[i - 1], p, b)))
    );
  };
  const places = [{ x: Math.max(least, Math.min(want.x, most)), y: want.y, far: 0 }];
  for (let y = box.top + 13; y <= box.bottom - 6; y += 6) {
    for (let x = least; x <= most; x += 6) {
      places.push({ x, y, far: Math.hypot(x - want.x, y - want.y) });
    }
  }
  places.sort((a, b) => a.far - b.far);
  return places.find(free) ?? null;
}

/**
 * The plot of `curve` (stallCurve), `size` pixels large: its SVG, `points`,
 * where each solved state is (`{x, y, state}`, `state` its index), and
 * `areas`, the plots' boxes with the values at their edges, T3367: each with
 * its `part`, "CL" or `roll`. A state that doesn't
 * continue the one before it is a hollow circle, and one without a solution
 * leaves a gap in the line. T3020: `roll`, a name of {@link rolls}, is drawn
 * under it over the same angles (`axes.roll` its axis, `rollAxis` unless
 * given), its states in `points` with `roll` true, and the angles where a
 * roll drives itself are shaded in both plots. T3404: under a dropped wing's
 * roll the rate from which it is driven is a dashed line, its states in
 * `points` with `from` true.
 */
export function stallSvg(curve, size, axes = stallAxes(curve), roll = null) {
  const { x, y } = axes;
  const narrow = size.width < KEY_WIDTH;
  const above = MARGIN.top + (narrow ? 16 : 0);
  const box = {
    left: MARGIN.left,
    right: Math.max(MARGIN.left + 40, size.width - MARGIN.right),
    top: above,
    bottom: Math.max(above + 40, size.height - MARGIN.bottom),
  };
  /** T3020: the angles on the axis where a roll drives itself. */
  const shades = (roll === null ? [] : drivenRanges(curve))
    .map((r) => [Math.max(x.min, Math.min(...r)), Math.min(x.max, Math.max(...r))])
    .filter(([from, to]) => to > from);
  // T3404: the two lines of a dropped wing's roll, named after the shades' words; T3443: below them without room.
  const spun = Object.values(SPINS).includes(roll);
  const drives = narrow ? "drives itself (Clp above 0)" : "a roll drives itself (Clp above 0)";
  const keys = keyRows(
    [
      ...(shades.length === 0 ? [] : [{ cls: "drives", words: drives, room: 250 }]),
      ...(spun ? [{ cls: "roll", words: "settles at", room: 100 }] : []),
      ...(spun ? [{ cls: "from", words: "driven from", room: 130 }] : []),
    ],
    box.right - box.left,
  );
  const lower = roll === null ? null : { ...box };
  if (lower !== null) {
    box.bottom = box.top + LIFT * (lower.bottom - box.top);
    lower.top = box.bottom + BETWEEN + KEY_ROW * Math.max(0, keys.length - 1);
    lower.bottom = Math.max(lower.bottom, lower.top + 30);
  }
  const z = roll === null ? null : (axes.roll ?? rollAxis(curve, roll));
  const across = (a) => box.left + ((a - x.min) / (x.max - x.min)) * (box.right - box.left);
  const height = (b, axis) => (v) => b.bottom - ((v - axis.min) / (axis.max - axis.min)) * (b.bottom - b.top);
  const up = height(box, y);
  const lift = (of) => (p) => p[of];
  const px = (v) => v.toFixed(2);
  /** The line through `of` every state at `to`, lifted off the paper where one has none. */
  const line = (of, to) => {
    let down = false;
    const steps = curve.points.flatMap((p) => {
      const v = of(p);
      if (v === null) {
        down = false;
        return [];
      }
      const step = `${down ? "L" : "M"} ${px(across(p.alpha))} ${px(to(v))}`;
      down = true;
      return [step];
    });
    return steps.join(" ");
  };
  const inside = (a, v, axis = y) => a >= x.min && a <= x.max && v >= axis.min && v <= axis.max;
  /** Every other number of an axis whose lines are too close for them. */
  const every = (b, axis) => (((b.bottom - b.top) * axis.step) / (axis.max - axis.min) < 12 ? 2 : 1);
  const ruled = (b, axis, to, names) => [
    ...axesSvg(b, {
      xs: ticksOf(x).map((v) => ({ at: across(v), label: names.xName === "" ? "" : tickLabel(v, x.step) })),
      ys: ticksOf(axis).map((v) => ({
        at: to(v),
        label: Math.round(v / axis.step) % every(b, axis) === 0 ? tickLabel(v, axis.step) : "",
      })),
      ...names,
    }),
    ...(axis.min <= 0 && axis.max >= 0 ? [`<path class="axis" d="M ${b.left} ${px(to(0))} H ${b.right}"/>`] : []),
  ];
  const clip = (id, b) =>
    `<clipPath id="${id}"><rect x="${b.left}" y="${px(b.top)}" width="${b.right - b.left}" height="${px(b.bottom - b.top)}"/></clipPath>`;
  const circles = (of) =>
    of.map(
      (p) =>
        `<circle class="state${p.roll ? " roll" : p.from ? " from" : ""}${curve.points[p.state].onBranch ? "" : " apart"}" cx="${px(p.x)}" cy="${px(p.y)}" r="2.5"/>`,
    );
  /** The shades over plot `b`. */
  const driven = (b) =>
    shades.map(
      ([from, to]) =>
        `<rect class="drives" x="${px(across(from))}" y="${px(b.top)}" width="${px(across(to) - across(from))}" height="${px(b.bottom - b.top)}"/>`,
    );
  /** T3020: the lower plot and its states. */
  const under = () => {
    const to = height(lower, z);
    const of = (p) => p.roll[roll] ?? null;
    const from = (p) => p.from[roll] ?? null;
    const states = (value, kind) =>
      curve.points.flatMap((p, state) =>
        value(p) !== null && inside(p.alpha, value(p), z)
          ? [{ x: across(p.alpha), y: to(value(p)), state, ...kind }]
          : [],
      );
    const [at, starts] = [states(of, { roll: true }), states(from, { from: true })];
    const named = keys.flatMap((row, k) => {
      const on = lower.top - 8 - KEY_ROW * (keys.length - 1 - k);
      return row.flatMap(({ cls, words, at }) => [
        cls === "drives"
          ? `<rect class="drives" x="${box.left + at}" y="${px(on - 9)}" width="24" height="10"/>`
          : `<path class="${cls}" d="M ${box.left + at} ${px(on - 4)} h 24"/>`,
        text("name", box.left + at + 30, on, words),
      ]);
    });
    const markup = [
      ...ruled(lower, z, to, { xName: "alpha (deg)", yName: roll }),
      ...driven(lower),
      ...named,
      ...goesOn(lower),
      clip("lower", lower),
      `<g clip-path="url(#lower)">${spun ? `<path class="from" d="${line(from, to)}"/>` : ""}<path class="roll" d="${line(of, to)}"/></g>`,
      ...circles(starts),
      ...circles(at),
    ];
    // The steady rate is the one that the mouse finds where both are.
    return { points: [...at, ...starts], markup };
  };
  const points = curve.points.flatMap((p, state) =>
    p.CL !== null && inside(p.alpha, p.CL) ? [{ x: across(p.alpha), y: up(p.CL), state }] : [],
  );
  const { peak, onset } = curve;
  const top = peak !== null && inside(peak.alpha, peak.CL) ? { x: across(peak.alpha), y: up(peak.CL) } : null;
  const start = onset !== null && onset.alpha >= x.min && onset.alpha <= x.max ? across(onset.alpha) : null;
  const text = (cls, tx, ty, s) => `<text class="${cls}" x="${px(tx)}" y="${px(ty)}">${escape(s)}</text>`;
  // The key above the plot.
  const key = [
    `<path class="stall" d="M ${box.left} 14 h 24"/>`,
    text("name", box.left + 30, 18, "with the airfoils' polars"),
    `<path class="lattice" d="M ${box.left + (narrow ? 0 : 190)} ${narrow ? 30 : 14} h 24"/>`,
    text("name", box.left + (narrow ? 30 : 220), narrow ? 34 : 18, "the lattice's, without stall"),
  ];
  const right = start !== null && start > (box.left + box.right) / 2;
  // Without room for it the strip is left to the program's words above the plot.
  const room = (right ? start - box.left : box.right - start) - 12;
  const stalls = onset !== null && LETTER * onsetText(onset).length > room ? { ...onset, at: "" } : onset;
  /** T3430: with a dropped wing's roll under it, the angle from which it goes on, over plot `b`. */
  const rolls = Object.values(SPINS).includes(roll) ? curve.rollsFrom : null;
  const on = rolls !== null && rolls >= x.min && rolls <= x.max ? across(rolls) : null;
  const goesOn = (b) =>
    on === null ? [] : [`<path class="rolls-from" d="M ${px(on)} ${px(b.top)} V ${px(b.bottom)}"/>`];
  const below = lower === null ? { points: [], markup: [] } : under();
  /** The line of `of` in pixels, cut where a state has none. */
  const pieces = (of) =>
    curve.points.reduce(
      (all, p) => {
        if (p[of] === null) {
          return [...all, []];
        }
        all.at(-1).push([across(p.alpha), up(p[of])]);
        return all;
      },
      [[]],
    );
  const curves = [...pieces("CL"), ...pieces("lattice")];
  const uprights = [start, on]
    .filter((at) => at !== null)
    .map((at) => [
      [at, box.top],
      [at, box.bottom],
    ]);
  const taken = top === null ? [] : [{ left: top.x - 7, right: top.x + 7, top: top.y - 7, bottom: top.y + 7 }];
  /**
   * T3433, T3439: a label as near to the place that `at` wants for it as it is
   * clear of the curves, the upright lines, the ring and the labels before it.
   * `at` gives the wanted middle for a width. Of `texts`, the same said ever
   * shorter, the first with such a place counts; without any the last one goes
   * over an upright line, or else where it was wanted.
   */
  const label = (cls, texts, anchor, at) => {
    const wide = (words) => LETTER * words.length;
    const free = (words, lines) => {
      const spot = labelSpot(at(wide(words)), wide(words), box, lines, taken);
      return spot === null ? [] : [{ words, spot }];
    };
    const last = texts.at(-1);
    const [{ words, spot }] = [
      ...texts.flatMap((words) => free(words, [...curves, ...uprights])).slice(0, 1),
      ...free(last, curves),
      { words: last, spot: at(wide(last)) },
    ];
    const half = wide(words) / 2;
    const middle = Math.max(box.left + half, Math.min(spot.x, box.right - half));
    taken.push(labelBox({ x: middle, y: spot.y }, wide(words)));
    const x = { start: middle - half, middle, end: middle + half }[anchor];
    const how = anchor === "start" ? "" : ` text-anchor="${anchor}"`;
    return `<text class="${cls}" x="${px(x)}" y="${px(spot.y)}"${how}>${escape(words)}</text>`;
  };
  /** A label beside the upright line at `line`, left of it with `end`, on the line `y`. */
  const beside = (cls, texts, line, y, end) =>
    label(cls, texts, end ? "end" : "start", (wide) => ({ x: line + (end ? -1 : 1) * (6 + wide / 2), y }));
  const labels = [];
  if (start !== null) {
    labels.push(beside("onset-text", [onsetText(stalls), SHORT.onset(onset)], start, box.bottom - 8, right));
  }
  if (on !== null) {
    // Above that of the stall's start, and right of its line where it fits.
    const texts = [rollsText(rolls), SHORT.rolls(rolls)];
    const end = on + 6 + LETTER * texts[0].length > box.right;
    labels.push(beside("rolls-text", texts, on, box.bottom - 24, end));
  }
  if (top !== null) {
    const under = () => ({ x: top.x, y: top.y + 24 });
    labels.push(label("peak-text", [peakText(peak), SHORT.peak(peak)], "middle", under));
  }
  const markup = [
    ...key,
    ...ruled(box, y, up, { xName: lower === null ? "alpha (deg)" : "", yName: "CL" }),
    ...driven(box),
    ...(start === null ? [] : [`<path class="onset" d="M ${px(start)} ${box.top} V ${px(box.bottom)}"/>`]),
    ...goesOn(box),
    clip("limits", box),
    `<g clip-path="url(#limits)"><path class="lattice" d="${line(lift("lattice"), up)}"/><path class="stall" d="${line(lift("CL"), up)}"/></g>`,
    ...circles(points),
    ...(top === null ? [] : [`<circle class="peak" cx="${px(top.x)}" cy="${px(top.y)}" r="6"/>`]),
    ...labels,
    ...below.markup,
  ];
  return {
    svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${size.width}" height="${size.height}" viewBox="0 0 ${size.width} ${size.height}" role="img" aria-label="Stall curve plot">${markup.join("")}</svg>`,
    points: [...points, ...below.points],
    areas: [{ part: "CL", box, y }, ...(lower === null ? [] : [{ part: roll, box: lower, y: z }])].map((a) => ({
      ...a,
      x: { min: x.min, max: x.max },
      y: { min: a.y.min, max: a.y.max },
    })),
  };
}

/** T3401: what the hover text says of a dropped wing's roll `name` at state `p`: the rate alone is among its other numbers. */
function spinLines(p, name) {
  if (!Object.values(SPINS).includes(name) || p.CL === null) {
    return [];
  }
  const from = p.from[name];
  if (from === null) {
    return ["every roll dies out"];
  }
  return [
    ...((p.roll[name] ?? null) === null ? ["no steady roll found"] : []),
    from === 0 ? "the smallest roll drives itself" : `driven from a p'b/2V of ${short(from, 2)}`,
  ];
}

/** The hover text of state `p` of the curve; T3020: with the damping and `roll` of the lower plot, unless that is the Cm every state has. */
export function stallLines(p, roll = null) {
  const of = (label, v) => (v === null ? [] : [`${label} ${short(v)}`]);
  return [
    `alpha ${short(p.alpha)} deg`,
    ...of("CL", p.CL),
    ...of("the lattice's CL", p.lattice),
    ...of("CDvis", p.CDvis),
    ...of("Cm", p.roll.Cm ?? null),
    ...(roll === null || roll === "Cm"
      ? []
      : [...new Set(["Clp", roll])].flatMap((name) => of(name, p.roll[name] ?? null))),
    ...spinLines(p, roll),
    p.stalled === 0 ? "no strip stalled" : `${p.stalled} strip${p.stalled === 1 ? "" : "s"} stalled`,
    ...(p.onBranch ? [] : ["does not continue the state before it"]),
  ];
}

/** The rules of the plot's own classes, with `colour` for each name (a style sheet's or a file's). */
export const stallStyles = (colour) => [
  `.stall { fill: none; stroke: ${colour("blue")}; stroke-width: 2; stroke-linejoin: round; }`,
  `.lattice { fill: none; stroke: ${colour("text")}; stroke-opacity: 0.6; stroke-width: 1.5; stroke-dasharray: 6 4; }`,
  `.state { fill: ${colour("blue")}; stroke: ${colour("blue")}; stroke-width: 1.5; }`,
  `.peak { fill: none; stroke: ${colour("text")}; stroke-width: 1.5; }`,
  `.onset { fill: none; stroke: ${colour("red")}; stroke-width: 1.5; stroke-dasharray: 2 3; }`,
  `.rolls-from { fill: none; stroke: ${colour("green")}; stroke-width: 1.5; stroke-dasharray: 2 3; }`,
  ".peak-text, .onset-text, .rolls-text { font-size: 12px; }",
  `path.roll { fill: none; stroke: ${colour("green")}; stroke-width: 2; stroke-linejoin: round; }`,
  `path.from { fill: none; stroke: ${colour("green")}; stroke-width: 1.5; stroke-dasharray: 5 3; }`,
  `circle.from { fill: ${colour("green")}; stroke: ${colour("green")}; stroke-width: 1; }`,
  `circle.roll { fill: ${colour("green")}; stroke: ${colour("green")}; }`,
  `circle.apart { fill: ${colour("background")}; }`,
  `.drives { fill: ${colour("red")}; fill-opacity: 0.16; }`,
];

/** The plot as an SVG file under its heading (see pictureFile). */
export function stallFile(curve, size, axes, { heading, notes, roll = null }, colours = {}) {
  return pictureFile({
    svg: stallSvg(curve, size, axes, roll).svg,
    size,
    heading,
    texts: [],
    styles: (colour) => stallStyles((name) => colour[name]),
    colours,
    notes,
  });
}
