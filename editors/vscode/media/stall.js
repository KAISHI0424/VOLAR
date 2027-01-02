// T3009: the stall curve plot: the lift curve past stall of `volar stall
// --json` (docs/decambering.md) with the lattice's own lift beside it, the
// largest lift and where stall starts, and (T3020) under it the roll damping
// or a control's rolling moment of `--damping`, (T3060) the pitching moment, or
// (T3401) the roll rate a dropped wing settles at, as SVG markup for the size of the panel. Free of the DOM, for the unit tests.

import { hoverNumber } from "./numbers.js";
import { axesSvg, escape, leftMargin, pictureFile, tickLabel } from "./plot-frame.js";
import { axisAdjust, ticksOf } from "./trefftz.js";

const MARGIN = { left: 60, right: 18, top: 34, bottom: 44 };
/** T3020: the lift plot's part of the height above the lower plot, and the room between them. */
const LIFT = 0.58;
const BETWEEN = 34;
/** T3990: that with the angles and their name under the upper plot. */
const NAMED = 58;
/** A plot narrower than this has fewer words in its key. */
const KEY_WIDTH = 470;
/** T3443: from one line of a key to the next. */
const KEY_ROW = 16;
/** The width of a letter of the marks' 12 pixel text, on average. */
const LETTER = 6.2;

const number = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** T3401: the lower plot's names of the steady p'b/2V with the right and the left wing dropped (`volar stall --autorotation`). */
export const SPINS = { right: "p'b/2V right", left: "p'b/2V left" };

/** T3727: the lower plot's names of the wing's whole drag, that of the sections and of the wake, and of the glide it leaves, both with `volar stall --induced-drag`; T3987: and of how fast it loses height in that glide, with `--speed-polar`, T3990: also over the speed in place of the angle. */
export const DRAGS = { drag: "CD", glide: "CL/CD", sink: "sink", polar: "sink(speed)" };
/** T3990: whether the lower plot `roll` draws what only `--speed-polar` solves. */
export const sinking = (roll) => roll === DRAGS.sink || roll === DRAGS.polar;

/** T3727: a state's drag and glide by the names of {@link DRAGS}; none without `CDind`. T3980: `other` is the drag of what has no strips. */
const dragOf = (p, other) => {
  if (p.CDind === undefined) {
    return {};
  }
  const [CL, sections, wake] = [number(p.CL), number(p.CDvis), number(p.CDind)];
  const drag = sections === null || wake === null ? null : sections + wake + other;
  return {
    [DRAGS.drag]: drag,
    [DRAGS.glide]: CL === null || drag === null || drag <= 0 ? null : CL / drag,
    ...(p.sink === undefined ? {} : { [DRAGS.sink]: number(p.sink) }),
    ...(p.sink === undefined || p.speed === undefined
      ? {}
      : { [DRAGS.polar]: number(p.speed) === null ? null : number(p.sink) }),
  };
};

/** T3020: a state's numbers for the lower plot: `Clp` and `Cl_d(NAME)` per control with `volar stall --damping`, (T3704) the yawing moments `Cnp` and `Cn_d(NAME)`, (T3706) `Clr` and `Cnr` of a yaw rate, those of {@link SPINS}, (T3060) `Cm`, and (T3727) those of {@link DRAGS}. */
const rollOf = (p, other = 0) => ({
  ...(p.Clp === undefined ? {} : { Clp: number(p.Clp) }),
  ...Object.fromEntries(Object.entries(p.Cl_d ?? {}).map(([name, v]) => [`Cl_d(${name})`, number(v)])),
  ...(p.Cnp === undefined ? {} : { Cnp: number(p.Cnp) }),
  ...Object.fromEntries(Object.entries(p.Cn_d ?? {}).map(([name, v]) => [`Cn_d(${name})`, number(v)])),
  ...Object.fromEntries(["Clr", "Cnr"].flatMap((name) => (p[name] === undefined ? [] : [[name, number(p[name])]]))),
  ...(p.autorotation === undefined
    ? {}
    : Object.fromEntries(Object.entries(SPINS).map(([side, name]) => [name, number(p.autorotation?.[side]?.rate)]))),
  ...(p.Cm === undefined ? {} : { Cm: number(p.Cm) }),
  ...dragOf(p, other),
});

/** T3401: the p'b/2V from which a roll drives itself, by the names of {@link SPINS}; null where every roll dies out. */
const drivenFrom = (p) =>
  Object.fromEntries(Object.entries(SPINS).map(([side, name]) => [name, number(p.autorotation?.[side]?.from)]));

/** T3720: the yawing moment while the wing rolls at the rate of {@link rollOf}, nose right positive, by the names of {@link SPINS}; null without a roll and from an older program. */
const yawOf = (p) =>
  Object.fromEntries(Object.entries(SPINS).map(([side, name]) => [name, number(p.autorotation?.[side]?.Cn)]));

/** T3512: the steady rolls past those of {@link rollOf} that a harder push takes the wing to, `{rate, from}` each, by the names of {@link SPINS}. */
const fasterOf = (p) =>
  Object.fromEntries(
    Object.entries(SPINS).map(([side, name]) => {
      const all = p.autorotation?.[side]?.faster;
      const own = (Array.isArray(all) ? all : []).map((a) => ({ rate: number(a?.rate), from: number(a?.from) }));
      return [name, own.filter((a) => a.rate !== null)];
    }),
  );

/** T3451: the lower plot's name of the deflection with which `control` holds the pitching moment at zero (`volar stall --cm-zero`). */
export const trimName = (control) => `trim(${control})`;

/**
 * T3058: the curves in `result`, `volar stall --control NAME=LIST --json`, of
 * the control `control` at its deflections: {@link stallCurve}'s, each with its
 * `at`, `{control, deg}`. One deflection alone has no list there: it is `to`,
 * the text typed. Those without any state solved are left out.
 */
export function flapCurves({ control, to, result }) {
  const alone = to.trim() === "" ? null : number(Number(to));
  const all = Array.isArray(result?.deflections) ? result.deflections : [{ ...result, deflection: alone }];
  return all.flatMap((one) => {
    const [curve, deg] = [stallCurve(one), number(one.deflection)];
    return curve === null || deg === null ? [] : [{ ...curve, at: { control, deg } }];
  });
}

/** T3401: whether the left wing's steady rolls are the right one's mirrored at every state. */
const mirrored = ({ points }) =>
  points.every(({ roll: r }) => {
    const [right, left] = [r[SPINS.right] ?? null, r[SPINS.left] ?? null];
    return right === null || left === null ? right === left : Math.abs(right + left) <= 1e-6;
  });

/**
 * T3020: what the lower plot can draw of `curve`: "Clp" and "Cl_d(NAME)" per
 * control with `--damping`, "Cnp" and "Cn_d(NAME)" (T3704), "Clr" and "Cnr" (T3706), "Cm", (T3401) those of {@link SPINS}, the left one
 * only where it isn't the right one's mirror image (T4002: at each of a control's deflections too), (T3727) those of {@link DRAGS} with `--induced-drag`, and (T3451) with a curve
 * held in trim the deflection that holds it, {@link trimName}.
 */
export const rolls = (curve) =>
  [...new Set(curve.points.flatMap((p) => Object.keys(p.roll)))].filter(
    (name) => name !== SPINS.left || ![curve, ...(curve.flaps ?? [])].every(mirrored),
  );

/** T3404: all the numbers of `name` of {@link rolls} at state `p` that the lower plot draws: a dropped wing's roll has the rate it is driven from too, and (T3512) the faster ones. */
const drawnAt = (p, name) =>
  [p.roll[name] ?? null, p.from[name] ?? null, ...(p.faster[name] ?? []).map((a) => a.rate)].filter((v) => v !== null);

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

/** T3987: the glide `least` of the answer that sinks the least, `{alpha, speed, sink}`, or null. */
const sinkOf = (least) =>
  [least?.alpha, least?.speed, least?.sink].some((v) => number(v) === null)
    ? null
    : { alpha: least.alpha, speed: least.speed, sink: least.sink };

/** T3987: that to mark: none at the first or the last angle, for it may sink less past them, T4032: nor beside one without a solution. T3991: that between the angles, `fine`, where the program looked for it. */
const leastSink = (least) => {
  const [given, fine] = [sinkOf(least), sinkOf(least?.refined)];
  if (given === null || least.at_end !== null) {
    return null;
  }
  if (fine === null) {
    return least.no_solution === undefined ? given : null;
  }
  return { ...fine, fine: true };
};

/**
 * T3733: the largest glide `CL/CD` of `curve`, `{alpha, glide}`, or null: none
 * at the first or the last angle, for it may be larger past them. T3735: that
 * between the angles, `fineGlide`, where the program looked for it. T3982: with
 * the `speed` to fly it at and the `sink` rate where the program has a weight.
 */
export function bestGlide({ points, fineGlide = null, glideFlown = null }) {
  if (fineGlide !== null) {
    return fineGlide;
  }
  const glides = points
    .map((p) => ({ alpha: p.alpha, glide: p.roll[DRAGS.glide] ?? null }))
    .filter((g) => g.glide !== null);
  const best = glides.reduce((a, b) => (a === null || b.glide > a.glide ? b : a), null);
  const lies = (over) => glides.some((g) => (g.alpha - best.alpha) * over > 0);
  if (best === null || best.glide <= 0 || !lies(-1) || !lies(1)) {
    return null;
  }
  return best.alpha === glideFlown?.alpha ? { ...best, ...glideFlown } : best;
}

/** T3481: the stops of the control whose deflections the lower plot `name` draws, `{min, max, peak}`, or null. */
const stopsOf = ({ held }, name) => (held !== null && name === trimName(held.control) ? held.stops : null);

/** T3020: the lower plot's axis for `name` of {@link rolls}: round limits with 0 and a control's stops; a control without any roll has room about it. T3987: that of the sink rate ends at four times the least, for it has none where the lift goes to zero, and T4000: no lower than twice the least of any deflection's line. */
export function rollAxis(curve, name) {
  const stops = stopsOf(curve, name);
  const fine = name === DRAGS.glide ? (curve.fineGlide ?? null) : null;
  // T4002: a deflection's line has neither the rates that drive a roll nor the faster ones.
  const lines = (curve.flaps ?? []).map(({ points }) =>
    points.map((p) => p.roll[name] ?? null).filter((v) => v !== null),
  );
  const each = [curve.points.flatMap((p) => drawnAt(p, name)), ...lines];
  const drawn = each.flat();
  const leasts = each.filter((values) => values.length > 0).map((values) => Math.min(...values));
  const most = sinking(name) ? Math.max(4 * Math.min(...leasts), 2 * Math.max(...leasts)) : Infinity;
  const values = [
    ...drawn.filter((v) => v <= most),
    ...(stops === null ? [] : [stops.min, stops.max]),
    ...(fine === null ? [] : [fine.glide]),
  ];
  const [low, high] = [Math.min(0, ...values), Math.max(0, ...values)];
  return high - low < 1e-9 ? { min: -0.001, max: 0.001, step: 0.0005 } : axisAdjust(low, high);
}

/**
 * The curve in `result` (`volar stall --json`): `points`, a state per angle
 * in the order solved, `{alpha, CL, lattice, CDvis, stalled, onBranch,
 * message, roll, from, madeUp}` (null for a missing number, `stalled` the count of strips,
 * T3466: `madeUp` that of the strips past their own polar's end,
 * T3020: `roll` the lower plot's numbers by the names of {@link rolls}, T3401:
 * `from` where a roll drives itself from),
 * `peak`, the largest lift `{alpha, CL}`, T3473: `first`, the peak at the
 * stall where the lift climbs past that again, `onset`, where stall starts
 * `{alpha, at}` (`at` its strip in words), and T3430: `rollsFrom`, the angle
 * from which a dropped wing keeps rolling, each null without one. T3710:
 * `turned`, by the name of a control's rolling moment the angle from which it
 * rolls the other way than below stall, and `turnedDown` (T3713) for a wing
 * that stalls upside down. T3551:
 * `least`, the least lift `{alpha, CL}` of a wing that stalls upside down (T3560:
 * with `--refine` that between the angles, which is `fineLeast` too, or null),
 * T3557: `onsetDown` where that stall starts, as `onset`, and
 * `rollsDown`, the angle from which on down it keeps rolling, or null. T3451:
 * `held` is the curve of `trimmed`, the same angles' `volar stall --cm-zero`,
 * with `control`, the one that holds the moment, and each state's `trim`,
 * `{control, deg}`; null without one. T3481: its `stops` are those given for
 * that control, `{min, max, peak, given, fine}`, `peak` the largest lift that
 * it holds between them (null at no angle), T3493: with `--refine` that between
 * the angles, `fine` (or null), while `given` is that at the angles themselves;
 * null without. T3489: with `volar stall
 * --refine` `fine` is the largest lift between the angles, `{alpha, CL, trim}`
 * (`trim` the deflection there of the control that holds the moment, or null),
 * and stands in `peak`, or in `first` where it is that peak's; `given` is the
 * largest at the angles themselves. T3751, T3757: `carried` are the states that
 * carry the lifts asked for (`--at-cl`), `{CL, alpha, CDvis, CDind, Cm}` each,
 * without those that no angle has, and T3813: `flown` those of the speeds asked
 * for (`--at-speed`), with the `speed` too. T3735: `fineGlide` is the best glide between
 * the angles, `{alpha, glide}`, or null, and T3982: with its `speed` and `sink`, and
 * `glideFlown` those of the answer's best angle. T3058: `flaps` are the curves of `turned`,
 * {@link flapCurves}. Null when there are no states.
 */
export function stallCurve(result, trimmed = null, turned = null) {
  const states = Array.isArray(result?.points) ? result.points : [];
  const control = typeof trimmed?.cm_zero === "string" ? trimmed.cm_zero : null;
  const other = control === null ? null : stallCurve({ ...trimmed, cm_zero: undefined });
  const top = (p) => (number(p?.CL) === null || number(p?.alpha) === null ? null : { alpha: p.alpha, CL: p.CL });
  /** The largest lift between the angles, `{alpha, CL, trim}`, or null. */
  const between = (p) => (top(p) === null ? null : { ...top(p), trim: number(p.trim) });
  /** The stops of `trimmed`. */
  const stops = ({ min, max, CLmax, refined }) => {
    const [given, best] = [top(CLmax), top(refined)];
    return { min, max, peak: best ?? given, given, fine: between(refined) };
  };
  const held =
    other === null
      ? null
      : {
          ...other,
          control,
          points: other.points.map((p, k) => ({
            ...p,
            trim: { control, deg: number(trimmed.points[k]?.trim) },
          })),
          stops:
            number(trimmed.stops?.min) === null || number(trimmed.stops.max) === null ? null : stops(trimmed.stops),
        };
  // T3980: none where no angle lifts, which has no best glide.
  const otherDrag = number(result?.best_glide?.other_drag);
  const leftOut = number(result?.best_glide?.left_out_CDo);
  /** T3986: at the angle of the least sink rate, `{speed, sink}`, and T3991 with `between` that between the angles. */
  const slowest = sinkOf(result?.least_sink);
  const slower = sinkOf(result?.least_sink?.refined);
  const longest = (alpha) =>
    slowest?.alpha === alpha ? { longest: { ...slowest, ...(slower === null ? {} : { between: slower }) } } : {};
  /** The deflection at the angle of state `k`. */
  const trimAt = (k) =>
    held !== null && held.points[k]?.alpha === states[k].alpha ? { [trimName(control)]: held.points[k].trim.deg } : {};
  const later = (k, from) => number(from) !== null && states.slice(k + 1).some((p) => p?.alpha === from);
  const points = states.flatMap((p, k) =>
    number(p?.alpha) === null
      ? []
      : [
          {
            alpha: p.alpha,
            CL: number(p.CL),
            lattice: number(p.CL_lattice),
            CDvis: number(p.CDvis),
            CDind: number(p.CDind),
            stalled: Array.isArray(p.stalled) ? p.stalled.length : 0,
            stalledDown: Array.isArray(p.stalled_down) ? p.stalled_down.length : 0,
            madeUp: Array.isArray(p.made_up) ? p.made_up.length : 0,
            onBranch: p.on_branch !== false,
            // T4035: the later angle that a state off the branch comes back from.
            ...(p.on_branch === false && later(k, p.from) ? { back: p.from } : {}),
            message: typeof p.message === "string" ? p.message : "",
            ...(otherDrag === null ? {} : { otherDrag }),
            ...(leftOut === null ? {} : { leftOut }),
            ...longest(p.alpha),
            ...(p.speed === undefined ? {} : { speed: number(p.speed) }),
            ...(number(p.own_speed) === null ? {} : { ownSpeed: p.own_speed }),
            roll: { ...rollOf(p, otherDrag ?? 0), ...trimAt(k) },
            from: drivenFrom(p),
            yaw: yawOf(p),
            faster: fasterOf(p),
          },
        ],
  );
  if (!points.some((p) => p.CL !== null)) {
    return null;
  }
  const onset = (at) =>
    number(at?.alpha) === null
      ? null
      : {
          alpha: at.alpha,
          at:
            at.at === null || typeof at.at !== "object"
              ? ""
              : `strip ${at.at.strip} (${at.at.surface}, y ${hoverNumber(at.at.y, 4)})`,
          // T3559: stalled from the first state on, or no state nearer its start solved.
          ...(number(at.below) !== null || at.below === undefined ? {} : { kind: at.message ? "before" : "first" }),
        };
  const [given, best] = [top(result.CLmax), top(result.refined)];
  const [fine, fineLeast] = [between(result.refined), between(result.refined_least)];
  const ofFirst = result.refined?.of === "first_peak";
  const glide = result.best_glide?.refined ?? null;
  const [glides, glidesAt] = [number(glide?.["CL/CD"]), number(glide?.alpha)];
  /** T3982: how the glide `best` of the answer is flown, `{speed, sink}`, or null. */
  const flying = (best) =>
    number(best?.speed) === null || number(best.sink) === null ? null : { speed: best.speed, sink: best.sink };
  const coarse = flying(result.best_glide);
  return {
    points,
    peak: ofFirst ? given : (best ?? given),
    first: ofFirst ? best : top(result.first_peak),
    given,
    fine,
    onset: onset(result.onset),
    onsetDown: onset(result.onset_down),
    rollsFrom: number(result.autorotation_from),
    turned: turnedIn(result.roll_reversals),
    turnedDown: turnedIn(result.roll_reversals_down),
    least: top(result.refined_least) ?? top(result.CLmin),
    fineLeast,
    fineGlide: glides === null || glidesAt === null ? null : { alpha: glidesAt, glide: glides, ...flying(glide) },
    leastSink: leastSink(result.least_sink),
    glideFlown: coarse === null ? null : { alpha: number(result.best_glide.alpha), ...coarse },
    rollsDown: number(result.autorotation_down_from),
    held,
    carried: carriedAt(result.at_CL),
    flown: carriedAt(result.at_speed),
    flaps: turned === null ? [] : flapCurves(turned),
  };
}

/** T3751: the states of the answer's `at_CL` (T3813: or `at_speed`), one or a list, without the lifts that no angle carries. */
const carriedAt = (asked) =>
  (Array.isArray(asked) ? asked : [asked])
    .filter((at) => number(at?.CL) !== null && number(at.alpha) !== null)
    .map(({ speed, CL, alpha, CDvis, CDind, Cm }) => ({
      ...(speed === undefined ? {} : { speed }),
      CL,
      alpha,
      CDvis: number(CDvis),
      CDind: number(CDind),
      Cm: number(Cm),
    }));

/** The plot's axes, round limits around every angle and lift: `x` (alpha) and `y` (CL, with 0), `{min, max, step}` each. */
export function stallAxes({ points, held, flaps = [], fine = null, fineLeast = null }) {
  const alphas = points.map((p) => p.alpha);
  let [first, last] = [Math.min(...alphas), Math.max(...alphas)];
  if (first === last) {
    [first, last] = [first - 1, last + 1];
  }
  const trimmed = [...(held?.points ?? []), ...[fine, fineLeast, held?.fine ?? null].filter((p) => p !== null)].map(
    (p) => p.CL,
  );
  const turned = flaps.flatMap((one) => one.points.map((p) => p.CL));
  const lifts = [...points.flatMap((p) => [p.CL, p.lattice]), ...trimmed, ...turned].filter((v) => v !== null);
  return {
    x: axisAdjust(first, last),
    y: axisAdjust(Math.min(0, ...lifts), Math.max(0, ...lifts)),
  };
}

/** The label of the largest lift, of the start of stall, and (T3430) of the angle from which a dropped wing keeps rolling. */
export const peakText = (peak) => `largest CL ${hoverNumber(peak.CL, 4)} at ${hoverNumber(peak.alpha, 4)} deg`;
export const onsetText = (onset, upsideDown = "") => {
  const [alpha, way] = [hoverNumber(onset.alpha, 4), upsideDown === "" ? "" : ` ${upsideDown}`];
  if (onset.kind === "first") {
    return `stalled${way} from the first state on, ${alpha} deg${onset.at === "" ? "" : `, most on ${onset.at}`}`;
  }
  const where = onset.kind === "before" ? "before" : "at";
  return `stall${way} starts ${where} ${alpha} deg${onset.at === "" ? "" : `, ${onset.at}`}`;
};
/** T3473: the peak at the stall of a lift that climbs past it again. */
export const firstText = (peak) => `first peak ${hoverNumber(peak.CL, 4)} at ${hoverNumber(peak.alpha, 4)} deg`;
/** T3451: the largest lift that the airplane can hold. */
export const heldText = (peak) => `held: ${peakText(peak)}`;
/** T3481: the largest lift that it can hold with the control between its stops. */
export const stopsText = (peak) => `within the stops: ${peakText(peak)}`;
/** T3557: where strips start to stall upside down. */
export const downText = (onset) => onsetText(onset, "upside down");
/** T3551: the least lift of a wing that stalls upside down, and the angle from which on down it rolls. */
export const leastText = (least) => `least CL ${hoverNumber(least.CL, 4)} at ${hoverNumber(least.alpha, 4)} deg`;
export const rollsDownText = (alpha) => `keeps rolling from ${hoverNumber(alpha, 4)} deg down`;
export const rollsText = (alpha) => `keeps rolling from ${hoverNumber(alpha, 4)} deg`;
/** T3710: from which angle a control rolls the other way than below stall. */
export const turnedText = (alpha) => `rolls the other way from ${hoverNumber(alpha, 4)} deg`;
/** T3713: the same going down, for a wing that stalls upside down. */
export const turnedDownText = (alpha) => `rolls the other way from ${hoverNumber(alpha, 4)} deg down`;
/** The angle of each control in `side`, one of the answer's two `roll_reversals`, by the name of its rolling moment. */
const turnedIn = (side) =>
  Object.fromEntries(Object.entries(side?.Cl_d ?? {}).map(([name, r]) => [`Cl_d(${name})`, number(r?.alpha)]));
/** T3751: the angle that carries the lift asked for; then its drags and its moment, unless that is held at zero. */
export const carriedText = (at, holds = false) => {
  const more = [["CDvis", at.CDvis], ["CDind", at.CDind], ...(holds ? [] : [["Cm", at.Cm]])]
    .filter(([, v]) => v !== null)
    .map(([name, v]) => `${name} ${hoverNumber(v, 3)}`);
  return `${SHORT.peak(at)}${more.length === 0 ? "" : `: ${more.join(", ")}`}`;
};
/**
 * T3757: that of one, or the angles of several, then their angles alone for a
 * narrow plot; `holds` with Cm at zero. T3813: with the speeds where they were asked for.
 */
export const carriedTexts = (states, holds = false) => {
  const flown = states[0].speed !== undefined;
  const all = (key) => states.map((at) => hoverNumber(at[key], 4)).join(", ");
  const angles = `${all("alpha")} deg`;
  const texts =
    states.length === 1
      ? [carriedText(states[0], holds), SHORT.peak(states[0])].map((words) =>
          flown ? `speed ${all("speed")}: ${words}` : words,
        )
      : [flown ? `speed ${all("speed")} at ${angles}` : `CL ${all("CL")} at ${angles}`, angles];
  return holds ? texts.map((words) => `held: ${words}`) : texts;
};
/** T3733: the best glide, and its angle. */
export const glideText = (best) => `best glide ${hoverNumber(best.glide, 4)} at ${hoverNumber(best.alpha, 4)} deg`;
/** T3982: with its speed and how fast the airplane sinks there, where the program has a weight. */
export const flownTexts = (best) =>
  best.speed === undefined
    ? []
    : [`${glideText(best)}: speed ${hoverNumber(best.speed, 4)}, sinks at ${hoverNumber(best.sink, 3)}`];
/** T3439: the same in fewer words, for a narrow plot. */
export const SHORT = {
  peak: (peak) => `CL ${hoverNumber(peak.CL, 4)} at ${hoverNumber(peak.alpha, 4)} deg`,
  held: (peak) => `held: ${SHORT.peak(peak)}`,
  glide: (best) => `${hoverNumber(best.glide, 4)} at ${hoverNumber(best.alpha, 4)} deg`,
  stops: (peak) => `stops: ${SHORT.peak(peak)}`,
  onset: (onset) =>
    `${{ first: "stalled from", before: "stall before" }[onset.kind] ?? "stall at"} ${hoverNumber(onset.alpha, 4)} deg`,
  down: (onset) =>
    `upside down ${{ first: "from", before: "before" }[onset.kind] ?? "at"} ${hoverNumber(onset.alpha, 4)} deg`,
  rolls: (alpha) => `rolls from ${hoverNumber(alpha, 4)} deg`,
  turned: (alpha) => `other way from ${hoverNumber(alpha, 4)} deg`,
  turnedDown: (alpha) => `other way from ${hoverNumber(alpha, 4)} deg down`,
  rollsDown: (alpha) => `rolls from ${hoverNumber(alpha, 4)} deg down`,
};

/** What the lower plot `roll` of `curve` marks with rings, each: `at`, its angle or (T3990) its speed, the `value` there, the `texts` of its label, the longest first, and whether it is between the angles solved (`fine`). */
const marksOf = (curve, roll) => {
  const marks = [];
  const polar = roll === DRAGS.polar;
  if (sinking(roll) && (curve.leastSink ?? null) !== null) {
    const { alpha, speed, sink, fine = false } = curve.leastSink;
    const at = `${hoverNumber(sink, 4)} at ${hoverNumber(alpha, 4)} deg`;
    const texts = [`least sink rate ${at}: speed ${hoverNumber(speed, 4)}`, `least sink rate ${at}`, at];
    marks.push({ at: polar ? speed : alpha, value: sink, texts, fine });
  }
  const glide = roll === DRAGS.glide || polar ? bestGlide(curve) : null;
  if (glide !== null && (!polar || glide.speed !== undefined)) {
    marks.push({
      at: polar ? glide.speed : glide.alpha,
      value: polar ? glide.sink : glide.glide,
      texts: [...flownTexts(glide), glideText(glide), SHORT.glide(glide)],
      fine: (curve.fineGlide ?? null) !== null,
    });
  }
  return marks;
};

/** T3990: the axis of the speeds under the speed polar: from 0, where the line of the best glide starts, over the states whose sink rate is on the axis `z`, T4000: those of a control's deflections too. */
const speedAxis = ({ points, flaps = [] }, z) =>
  axisAdjust(
    0,
    Math.max(
      ...[points, ...flaps.map((one) => one.points)]
        .flat()
        .filter((p) => (p.roll[DRAGS.polar] ?? Infinity) <= z.max)
        .map((p) => p.speed),
      1e-9,
    ),
  );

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

/** T3058: the number at the end of a deflection's line. */
export const flapText = ({ deg }) => `${hoverNumber(deg, 4)}\u00b0`;

/**
 * T3058: the lines of the labels right of `ends` (`{x, y, width}`, a line's
 * last state and the room its label takes): `y` moved down as little as keeps
 * those beside each other apart, and up again from `bottom`.
 */
export function endRows(ends, bottom) {
  const ROW = 13;
  const placed = [];
  /** Those of `all` that `end` would run into. */
  const beside = (all, end) => all.filter((o) => o.x < end.x + end.width + 4 && end.x < o.x + o.width + 4);
  for (const end of [...ends.keys()].map((k) => ({ ...ends[k], k })).sort((a, b) => a.y - b.y)) {
    const y = beside(placed, end).reduce((least, o) => Math.max(least, o.y + ROW), end.y);
    placed.push({ ...end, y });
  }
  placed.reverse().forEach((end, k) => {
    end.y = beside(placed.slice(0, k), end).reduce((most, o) => Math.min(most, o.y - ROW), Math.min(end.y, bottom));
  });
  return ends.map((_, k) => placed.find((o) => o.k === k).y);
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
 * `points` with `from` true, and (T3512) the faster rates after a harder push
 * are dots of their own, in `points` with `faster` true. T3451: the curve held in trim (`curve.held`) is a
 * line of its own with its largest lift, its states in `points` with `held`.
 * T3481: the stops of its control are lines in the plot of its deflections, and
 * where they leave less lift, the largest between them has a ring too. T3489:
 * the largest lift between the angles has a dot in its ring, for it is no state
 * of the lines. T3751: the state that carries the lift asked for
 * (`curve.carried`, `curve.flown`, and those of the curve in trim) has a full dot, with thin
 * lines to it from the lift and to its angle. T3058: the curves of a control's deflections (`curve.flaps`) are
 * lines with their deflection at the end, their states in `points` with `flap`,
 * the curve's index; T3998: so in the lower plot, where the program gives its
 * number for them too (the moment, and with `--induced-drag` the drag and the
 * glide). T3990: the speed polar stands over an axis of its own, the
 * speed, with a line from no speed and no sink rate, which touches the curve at
 * the best glide.
 */
export function stallSvg(curve, size, axes = stallAxes(curve), roll = null) {
  const { x, y } = axes;
  const { held, flaps = [] } = curve;
  const flapWidth = Math.max(0, ...flaps.map(({ at }) => LETTER * flapText(at).length));
  /** T3466: whether a state rests on a polar carried on past its end. */
  const madeUp = (p) => p.madeUp > 0;
  const others = [held, ...flaps].flatMap((one) => one?.points ?? []);
  const anyMadeUp = [...curve.points, ...others].some((p) => p.CL !== null && madeUp(p));
  const narrow = size.width < KEY_WIDTH;
  const z = roll === null ? null : (axes.roll ?? rollAxis(curve, roll));
  const numbers = [y, ...(z === null ? [] : [z])].flatMap((axis) => ticksOf(axis).map((v) => tickLabel(v, axis.step)));
  const left = leftMargin(MARGIN.left, size.width, numbers);
  const right = Math.max(left + 40, size.width - Math.max(MARGIN.right, flapWidth === 0 ? 0 : flapWidth + 10));
  // The key above the plot, each line a row of its own without room.
  const heads = keyRows(
    [
      { cls: "stall", words: "with the airfoils' polars", room: 190 },
      ...(held === null ? [] : [{ cls: "held", words: `${held.control} holds Cm at 0`, room: 0 }]),
      ...(flaps.length === 0 ? [] : [{ cls: "flap", words: `${flaps[0].at.control} at the angle beside it`, room: 0 }]),
      ...(anyMadeUp ? [{ cls: "stall made-up", words: "past the polars' end", room: 0 }] : []),
      { cls: "lattice", words: "the lattice's, without stall", room: 0 },
    ].map((item) => ({ ...item, room: item.room || 46 + LETTER * item.words.length })),
    right - left,
  );
  const above = MARGIN.top + KEY_ROW * (heads.length - 1);
  const box = {
    left,
    right,
    top: above,
    bottom: Math.max(above + 40, size.height - MARGIN.bottom),
  };
  /** T3020: the angles on the axis where a roll drives itself. */
  const polar = roll === DRAGS.polar;
  const shades = (roll === null || polar ? [] : drivenRanges(curve))
    .map((r) => [Math.max(x.min, Math.min(...r)), Math.min(x.max, Math.max(...r))])
    .filter(([from, to]) => to > from);
  // T3404: the two lines of a dropped wing's roll, named after the shades' words; T3443: below them without room.
  const spun = Object.values(SPINS).includes(roll);
  const drives = narrow ? "drives itself (Clp above 0)" : "a roll drives itself (Clp above 0)";
  const pushed = curve.points.some((p) => (p.faster[roll] ?? []).length > 0);
  const stops = stopsOf(curve, roll);
  const keys = keyRows(
    [
      ...(shades.length === 0 ? [] : [{ cls: "drives", words: drives, room: 250 }]),
      ...(spun ? [{ cls: "roll", words: "settles at", room: 100 }] : []),
      ...(spun ? [{ cls: "from", words: "driven from", room: 130 }] : []),
      ...(pushed ? [{ cls: "faster", words: "after a harder push", room: 160 }] : []),
      ...(stops === null
        ? []
        : [
            { cls: "stop", words: `its stops at ${hoverNumber(stops.min)} and ${hoverNumber(stops.max)} deg`, room: 0 },
          ]),
    ],
    box.right - box.left,
  );
  const lower = roll === null ? null : { ...box };
  if (lower !== null) {
    box.bottom = box.top + LIFT * (lower.bottom - box.top);
    lower.top = box.bottom + (polar ? NAMED : BETWEEN) + KEY_ROW * Math.max(0, keys.length - 1);
    lower.bottom = Math.max(lower.bottom, lower.top + 30);
  }
  const across = (a) => box.left + ((a - x.min) / (x.max - x.min)) * (box.right - box.left);
  /** The axis along the lower plot, and where state `p` is on it. */
  const under1 = polar ? speedAxis(curve, z) : x;
  const along = (v) => box.left + ((v - under1.min) / (under1.max - under1.min)) * (box.right - box.left);
  const valueOf = (p) => (polar ? p.speed : p.alpha);
  const place = (p) => across(p.alpha);
  const placeLow = (p) => along(valueOf(p));
  const height = (b, axis) => (v) => b.bottom - ((v - axis.min) / (axis.max - axis.min)) * (b.bottom - b.top);
  const up = height(box, y);
  const lift = (of) => (p) => p[of];
  const px = (v) => v.toFixed(2);
  /** The line through `of` every state at `to`, lifted off the paper where one has none and between two states that `joined` takes apart. */
  const line = (of, to, states = curve.points, joined = () => true, at = place) => {
    let last = -1;
    const steps = states.flatMap((p, k) => {
      const v = of(p);
      if (v === null) {
        return [];
      }
      const step = `${k > 0 && last === k - 1 && joined(last, k) ? "L" : "M"} ${px(at(p))} ${px(to(v))}`;
      last = k;
      return [step];
    });
    return steps.join(" ");
  };
  /** T3466: {@link line} as a path of class `cls`, dashed to and from a state for which `made` holds. */
  const drawn = (cls, of, to, states, made, at = place) => {
    const dashed = (a, b) => made(states[a]) || made(states[b]);
    const whole = `<path class="${cls}" d="${line(of, to, states, (a, b) => !dashed(a, b), at)}"/>`;
    return states.some((p) => of(p) !== null && made(p))
      ? `${whole}<path class="${cls} made-up" d="${line(of, to, states, dashed, at)}"/>`
      : whole;
  };
  const inside = (a, v, axis = y, on = x) => a >= on.min && a <= on.max && v >= axis.min && v <= axis.max;
  /** Every other number of an axis whose lines are too close for them. */
  const every = (b, axis) => (((b.bottom - b.top) * axis.step) / (axis.max - axis.min) < 12 ? 2 : 1);
  const ruled = (b, axis, to, names, on = x, where = across) => [
    ...axesSvg(b, {
      xs: ticksOf(on).map((v) => ({ at: where(v), label: names.xName === "" ? "" : tickLabel(v, on.step) })),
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
        `<circle class="state${p.held || p.trims ? " held" : p.flap !== undefined ? " flap" : p.roll ? " roll" : p.from ? " from" : p.faster ? " faster" : ""}${stateAt(curve, p, p.trims ? roll : null).onBranch || p.faster ? "" : " apart"}" cx="${px(p.x)}" cy="${px(p.y)}" r="2.5"/>`,
    );
  /** The shades over plot `b`. */
  const driven = (b) =>
    shades.map(
      ([from, to]) =>
        `<rect class="drives" x="${px(across(from))}" y="${px(b.top)}" width="${px(across(to) - across(from))}" height="${px(b.bottom - b.top)}"/>`,
    );
  /** T3990: from the origin of the speed polar along the best glide, as long as the plot is. */
  const gliding = polar ? bestGlide(curve) : null;
  const steep = gliding?.speed === undefined ? null : gliding.sink / gliding.speed;
  const tangent = (to) =>
    steep === null
      ? ""
      : `<path class="glide-line" d="M ${px(along(0))} ${px(to(0))} L ${px(along(under1.max))} ${px(to(steep * under1.max))}"/>`;
  /** T3020: the lower plot and its states. */
  const under = () => {
    // T3451: the deflections that hold the moment have their curve's colour.
    const trims = held !== null && roll === trimName(held.control);
    const to = height(lower, z);
    const of = (p) => p.roll[roll] ?? null;
    const from = (p) => p.from[roll] ?? null;
    const made = trims ? (p) => madeUp(held.points[curve.points.indexOf(p)]) : madeUp;
    const states = (value, kind) =>
      curve.points.flatMap((p, state) =>
        value(p) !== null && inside(valueOf(p), value(p), z, under1)
          ? [{ x: placeLow(p), y: to(value(p)), state, ...kind }]
          : [],
      );
    const [at, starts] = [states(of, { roll: true, trims }), states(from, { from: true })];
    // T3998: those of a control's deflections, unless the plot is that of the one that holds the moment.
    const turned = flaps.map((one, flap) =>
      one.points.flatMap((p, state) =>
        of(p) !== null && inside(valueOf(p), of(p), z, under1) ? [{ x: placeLow(p), y: to(of(p)), state, flap }] : [],
      ),
    );
    const faster = curve.points.flatMap((p, state) =>
      (p.faster[roll] ?? [])
        .filter(({ rate }) => inside(p.alpha, rate, z))
        .map(({ rate }) => ({ x: across(p.alpha), y: to(rate), state, faster: true })),
    );
    const named = keys.flatMap((row, k) => {
      const on = lower.top - 8 - KEY_ROW * (keys.length - 1 - k);
      return row.flatMap(({ cls, words, at }) => [
        cls === "drives"
          ? `<rect class="drives" x="${box.left + at}" y="${px(on - 9)}" width="24" height="10"/>`
          : cls === "faster"
            ? `<circle class="faster" cx="${box.left + at + 12}" cy="${px(on - 4)}" r="2.5"/>`
            : `<path class="${cls}" d="M ${box.left + at} ${px(on - 4)} h 24"/>`,
        text("name", box.left + at + 30, on, words),
      ]);
    });
    const markup = [
      ...ruled(
        lower,
        z,
        to,
        {
          xName: polar ? "speed" : "alpha (deg)",
          yName: trims ? `${held.control} (deg)` : polar ? DRAGS.sink : roll,
        },
        under1,
        along,
      ),
      ...driven(lower),
      ...named,
      ...goesOn(lower),
      clip("lower", lower),
      ...(stops === null ? [] : [stops.min, stops.max])
        .filter((deg) => deg >= z.min && deg <= z.max)
        .map((deg) => `<path class="stop" d="M ${lower.left} ${px(to(deg))} H ${lower.right}"/>`),
      `<g clip-path="url(#lower)">${spun ? `<path class="from" d="${line(from, to)}"/>` : ""}${turned.map((_, k) => (turned[k].length === 0 ? "" : drawn("flap", of, to, flaps[k].points, madeUp, placeLow))).join("")}${drawn(trims ? "held" : "roll", of, to, curve.points, made, placeLow)}${tangent(to)}</g>`,
      ...circles(turned.flat()),
      ...circles(starts),
      ...circles(faster),
      ...circles(at),
      ...numbered(turned, lower).map(({ x, y, words }) => text("flap-text", x, y, words)),
      // T3493: the deflection there, on a stop where that is what ends it.
      ...(trims && between !== null && inside(between.alpha, between.trim, z)
        ? [`<circle class="fine" cx="${px(across(between.alpha))}" cy="${px(to(between.trim))}" r="2"/>`]
        : []),
    ];
    // The steady rate is the one that the mouse finds where both are.
    return { points: [...at, ...faster, ...starts, ...turned.flat()], markup, turned };
  };
  const lifted = (states, kind) =>
    states.flatMap((p, state) =>
      p.CL !== null && inside(p.alpha, p.CL) ? [{ x: across(p.alpha), y: up(p.CL), state, ...kind }] : [],
    );
  const [points, trims] = [lifted(curve.points, {}), lifted(held?.points ?? [], { held: true })];
  // T3058: the lines of a control's deflections, each with its number right of its last state.
  const bent = flaps.map((one, flap) => lifted(one.points, { flap }));
  /** Where the numbers of the lines through `bent`, a list of states per deflection, stand in plot `b`: at the last state, T4000: or the fastest of a speed polar, whose stalled ends lie close together. */
  const numbered = (bent, b) => {
    const fastest = (states) => states.filter(({ x }) => x === Math.max(...states.map((p) => p.x)));
    const ends = bent.flatMap((states, flap) =>
      (polar && b === lower ? fastest(states) : states).slice(-1).map(({ x, y }) => {
        const words = flapText(flaps[flap].at);
        return { x: x + 6, y: y + 4, width: LETTER * words.length, words };
      }),
    );
    const rows = endRows(ends, b.bottom);
    return ends.map((end, k) => ({ ...end, y: rows[k] }));
  };
  const ends = numbered(bent, box);
  const { peak, onset } = curve;
  const summit = (peak) =>
    peak !== null && inside(peak.alpha, peak.CL) ? { x: across(peak.alpha), y: up(peak.CL) } : null;
  const [top, most] = [summit(peak), summit(held?.peak ?? null)];
  // T3473: those at the stall of a lift that climbs again.
  const firsts = [curve.first, held?.first ?? null];
  const [stalled, eased] = firsts.map((first) => summit(first ?? null));
  const limited = held?.stops?.peak ?? null;
  const [best, reach] = [held?.fine?.trim ?? null, held?.stops ?? null];
  // The largest between the angles may need more than the largest at one of them.
  const beyond = best !== null && reach !== null && (best < reach.min || best > reach.max);
  const eases = limited !== null && (reach.given?.CL !== held.given?.CL || beyond);
  const within = eases ? summit(limited) : null;
  const lowest = summit(curve.least ?? null);
  const rings = [top, most, stalled, eased, within, lowest].filter((at) => at !== null);
  // T3493: and that within the stops, where they take some of it.
  const between = eases ? reach.fine : null;
  const fines = [curve.fine, held?.fine ?? null, between, curve.fineLeast ?? null]
    .map((fine) => summit(fine ?? null))
    .filter((at) => at !== null);
  const startOf = (at) => (at !== null && at.alpha >= x.min && at.alpha <= x.max ? across(at.alpha) : null);
  const below1 = curve.onsetDown ?? null;
  const [start, sinks] = [startOf(onset), startOf(below1)];
  const text = (cls, tx, ty, s) => `<text class="${cls}" x="${px(tx)}" y="${px(ty)}">${escape(s)}</text>`;
  const key = heads.flatMap((row, k) =>
    row.flatMap(({ cls, words, at }) => [
      `<path class="${cls}" d="M ${box.left + at} ${14 + KEY_ROW * k} h 24"/>`,
      text("name", box.left + at + 30, 18 + KEY_ROW * k, words),
    ]),
  );
  const late = start !== null && start > (box.left + box.right) / 2;
  // Without room for it the strip is left to the program's words above the plot.
  const room = (late ? start - box.left : box.right - start) - 12;
  const stalls = onset !== null && LETTER * onsetText(onset).length > room ? { ...onset, at: "" } : onset;
  /** T3430: with a dropped wing's roll under it, the angle from which it goes on, over plot `b`; T3710: with a control's, that from which it rolls the other way. */
  const spins = Object.values(SPINS).includes(roll);
  const [rolls, down] = spins
    ? [curve.rollsFrom, curve.rollsDown ?? null]
    : [curve.turned?.[roll] ?? null, curve.turnedDown?.[roll] ?? null];
  const [on, off] = [rolls, down].map((a) => (a !== null && a >= x.min && a <= x.max ? across(a) : null));
  const goesOn = (b) =>
    [on, off]
      .filter((at) => at !== null)
      .map((at) => `<path class="rolls-from" d="M ${px(at)} ${px(b.top)} V ${px(b.bottom)}"/>`);
  const below = lower === null ? { points: [], markup: [], turned: [] } : under();
  /** The line of `of` in pixels, cut where a state has none. */
  const pieces = (of, states = curve.points) =>
    states.reduce(
      (all, p) => {
        if (p[of] === null) {
          return [...all, []];
        }
        all.at(-1).push([across(p.alpha), up(p[of])]);
        return all;
      },
      [[]],
    );
  const curves = [
    ...pieces("CL"),
    ...pieces("lattice"),
    ...[held, ...flaps].flatMap((one) => pieces("CL", one?.points ?? [])),
  ];
  const uprights = [start, sinks, on, off]
    .filter((at) => at !== null)
    .map((at) => [
      [at, box.top],
      [at, box.bottom],
    ]);
  // T3751, T3757: the lifts asked for, on the curve and on the one in trim, and the lines from the axes to them.
  const reached = [curve, held].flatMap((one) =>
    [one?.carried ?? [], one?.flown ?? []].map((states) => ({
      states: states.filter((at) => summit(at) !== null),
      holds: one === held,
    })),
  );
  const dots = reached.flatMap(({ states }) => states.map(summit));
  const guides = dots.flatMap(({ x, y }) => [
    [
      [box.left, y],
      [x, y],
    ],
    [
      [x, y],
      [x, box.bottom],
    ],
  ]);
  curves.push(...guides);
  const taken = [
    ...dots.map((at) => ({ left: at.x - 5, right: at.x + 5, top: at.y - 5, bottom: at.y + 5 })),
    ...rings.map((at) => ({ left: at.x - 7, right: at.x + 7, top: at.y - 7, bottom: at.y + 7 })),
    ...ends.map(({ x, y, width }) => labelBox({ x: x + width / 2, y }, width)),
  ];
  /**
   * T3433, T3439: a label as near to the place that `at` wants for it as it is
   * clear of the curves, the upright lines, the ring and the labels before it.
   * `at` gives the wanted middle for a width. Of `texts`, the same said ever
   * shorter, the first with such a place counts; without any the last one goes
   * over an upright line, or else where it was wanted; T3481: one that is
   * `spare` is left out there, for the words above the plot have it. T3733:
   * `over` is what it stands in and has to be clear of, the upper plot's
   * unless given.
   */
  const label = (cls, texts, anchor, at, spare = false, over = { box, curves, uprights, taken }) => {
    const { box, curves, uprights, taken } = over;
    const wide = (words) => LETTER * words.length;
    const free = (words, lines) => {
      const spot = labelSpot(at(wide(words)), wide(words), box, lines, taken);
      return spot === null ? [] : [{ words, spot }];
    };
    const last = texts.at(-1);
    /** T3987: whether the words are no wider than the plot they stand in. */
    const fits = (words) => wide(words) <= box.right - box.left;
    const [{ words, spot } = {}] = [
      ...texts
        .filter(fits)
        .flatMap((words) => free(words, [...curves, ...uprights]))
        .slice(0, 1),
      ...free(last, curves),
      ...(spare ? [] : [{ words: last, spot: at(wide(last)) }]),
    ];
    if (spot === undefined) {
      return "";
    }
    const half = wide(words) / 2;
    const middle = Math.max(box.left + half, Math.min(spot.x, box.right - half));
    taken.push(labelBox({ x: middle, y: spot.y }, wide(words)));
    const x = { start: middle - half, middle, end: middle + half }[anchor];
    const how = anchor === "start" ? "" : ` text-anchor="${anchor}"`;
    return `<text class="${cls}" x="${px(x)}" y="${px(spot.y)}"${how}>${escape(words)}</text>`;
  };
  /**
   * A label beside the upright line at `line`, left of it with `end`, on the line
   * `y`; T3711: on the other side where it would stand past another upright line
   * and seem to be that one's.
   */
  const beside = (cls, texts, line, y, end) => {
    const wanted = (left) => (wide) => ({ x: line + (left ? -1 : 1) * (6 + wide / 2), y });
    const past = (left) => {
      const spots = texts.map((words) => {
        const wide = LETTER * words.length;
        return labelSpot(wanted(left)(wide), wide, box, [...curves, ...uprights], taken);
      });
      const spot = spots.find((at) => at !== null);
      return (
        spot === undefined ||
        uprights.some(([[at]]) => at !== line && (at - line) * (at - spot.x) < 0) ||
        spot.x < line !== left
      );
    };
    const left = past(end) && !past(!end) ? !end : end;
    return label(cls, texts, left ? "end" : "start", wanted(left));
  };
  // T3733: the best glide, where the lower plot draws it, and T3987: the least sink rate.
  const marks = marksOf(curve, roll)
    .filter((marked) => inside(marked.at, marked.value, z, under1))
    .map((marked) => ({ ...marked, cx: along(marked.at), cy: height(lower, z)(marked.value) }));
  const over = {
    box: lower,
    curves:
      marks.length === 0
        ? []
        : [
            ...curve.points
              .slice(1)
              .map((p, k) => [curve.points[k], p])
              .filter((ends) => ends.every((p) => p.roll[roll] !== null))
              .map((ends) => ends.map((p) => [placeLow(p), height(lower, z)(p.roll[roll])])),
            ...below.turned.map((states) => states.map(({ x, y }) => [x, y])),
            ...(steep === null ? [] : [[0, under1.max].map((v) => [along(v), height(lower, z)(steep * v)])]),
          ],
    uprights: [],
    taken: [
      ...marks.map(({ cx, cy }) => ({ left: cx - 7, right: cx + 7, top: cy - 7, bottom: cy + 7 })),
      ...(lower === null ? [] : numbered(below.turned, lower)).map(({ x, y, width }) =>
        labelBox({ x: x + width / 2, y }, width),
      ),
    ],
  };
  for (const marked of marks) {
    const { cx, cy } = marked;
    below.markup.push(
      `<circle class="peak" cx="${px(cx)}" cy="${px(cy)}" r="6"/>`,
      ...(marked.fine ? [`<circle class="fine" cx="${px(cx)}" cy="${px(cy)}" r="2"/>`] : []),
      label(
        "glide-text",
        marked.texts,
        "middle",
        () => ({ x: cx, y: cy + 24 < lower.bottom - 4 ? cy + 24 : cy - 14 }),
        false,
        over,
      ),
    );
  }
  const labels = [];
  if (start !== null) {
    labels.push(beside("onset-text", [onsetText(stalls), SHORT.onset(onset)], start, box.bottom - 8, late));
  }
  if (sinks !== null) {
    // T3557: on its line's side with more room, below the curve, and above the words of the other stall.
    const end = sinks > (box.left + box.right) / 2;
    const texts = [downText(below1), downText({ ...below1, at: "" }), SHORT.down(below1)];
    labels.push(beside("onset-text", texts, sinks, box.bottom - (start === null ? 8 : 40), end));
  }
  if (on !== null) {
    // Above that of the stall's start, and right of its line where it fits.
    const texts = spins ? [rollsText(rolls), SHORT.rolls(rolls)] : [turnedText(rolls), SHORT.turned(rolls)];
    const end = on + 6 + LETTER * texts[0].length > box.right;
    labels.push(beside("rolls-text", texts, on, box.bottom - 24, end));
  }
  if (off !== null) {
    // T3551: left of its line where it fits, on the side that rolls.
    const texts = spins ? [rollsDownText(down), SHORT.rollsDown(down)] : [turnedDownText(down), SHORT.turnedDown(down)];
    const end = off - 6 - LETTER * texts[0].length >= box.left;
    labels.push(beside("rolls-text", texts, off, box.top + 16, end));
  }
  if (lowest !== null) {
    const texts = [leastText(curve.least), SHORT.peak(curve.least)];
    labels.push(label("least-text", texts, "middle", () => ({ x: lowest.x, y: lowest.y - 16 })));
  }
  // T3751: right of the lines down to their angles, the one below the other.
  const beyondDots = Math.max(...dots.map((at) => at.x)) + 8;
  reached
    .filter(({ states }) => states.length > 0)
    .forEach(({ states, holds }, k) => {
      // Of several, under the one furthest right.
      const under = states.map(summit).reduce((a, b) => (b.x > a.x ? b : a)).y;
      const wanted = (wide) => ({ x: beyondDots + wide / 2, y: under + 24 + 16 * k });
      labels.push(label("carried-text", carriedTexts(states, holds), "start", wanted));
    });
  for (const [at, cls, texts] of [
    [top, "peak-text", () => [peakText(peak), SHORT.peak(peak)]],
    [most, "held-text", () => [heldText(held.peak), SHORT.held(held.peak)]],
    [stalled, "first-text", () => [firstText(firsts[0]), SHORT.peak(firsts[0])]],
    [eased, "first-text", () => [`held: ${firstText(firsts[1])}`, SHORT.held(firsts[1])]],
    [within, "stops-text", () => [stopsText(limited), SHORT.stops(limited)]],
  ]) {
    if (at !== null) {
      labels.push(label(cls, texts(), "middle", () => ({ x: at.x, y: at.y + 24 }), at === within));
    }
  }
  const markup = [
    ...key,
    ...ruled(box, y, up, { xName: lower === null || polar ? "alpha (deg)" : "", yName: "CL" }),
    ...driven(box),
    ...[start, sinks]
      .filter((at) => at !== null)
      .map((at) => `<path class="onset" d="M ${px(at)} ${box.top} V ${px(box.bottom)}"/>`),
    ...goesOn(box),
    ...guides.map(([from, to]) => `<path class="carried" d="M ${from.map(px).join(" ")} L ${to.map(px).join(" ")}"/>`),
    clip("limits", box),
    `<g clip-path="url(#limits)"><path class="lattice" d="${line(lift("lattice"), up)}"/>${held === null ? "" : drawn("held", lift("CL"), up, held.points, madeUp)}${flaps.map((one) => drawn("flap", lift("CL"), up, one.points, madeUp)).join("")}${drawn("stall", lift("CL"), up, curve.points, madeUp)}</g>`,
    ...circles(bent.flat()),
    ...circles(trims),
    ...circles(points),
    ...ends.map(({ x, y, words }) => text("flap-text", x, y, words)),
    ...rings.map((at) => `<circle class="peak" cx="${px(at.x)}" cy="${px(at.y)}" r="6"/>`),
    ...fines.map((at) => `<circle class="fine" cx="${px(at.x)}" cy="${px(at.y)}" r="2"/>`),
    ...dots.map((at) => `<circle class="carried" cx="${px(at.x)}" cy="${px(at.y)}" r="4"/>`),
    ...labels,
    ...below.markup,
  ];
  return {
    svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${size.width}" height="${size.height}" viewBox="0 0 ${size.width} ${size.height}" role="img" aria-label="Stall curve plot">${markup.join("")}</svg>`,
    points: [...points, ...trims, ...bent.flat(), ...below.points],
    areas: [{ part: "CL", box, y }, ...(lower === null ? [] : [{ part: roll, box: lower, y: z, x: under1 }])].map(
      (a) => ({
        ...a,
        x: { min: (a.x ?? x).min, max: (a.x ?? x).max },
        y: { min: a.y.min, max: a.y.max },
      }),
    ),
  };
}

/** T3451: the state of `curve` that a point of the plot stands for: the lower plot's deflections are the curve in trim's; T3058: one of a control's deflections has it `at`. */
export const stateAt = (curve, { state, held = false, flap }, roll = null) =>
  flap !== undefined
    ? { ...curve.flaps[flap].points[state], at: curve.flaps[flap].at }
    : held || (curve.held !== null && roll === trimName(curve.held.control))
      ? curve.held.points[state]
      : curve.points[state];

/** T3401: what the hover text says of a dropped wing's roll `name` at state `p`: the rate alone is among its other numbers. */
function spinLines(p, name) {
  if (!Object.values(SPINS).includes(name) || p.CL === null) {
    return [];
  }
  const from = p.from[name];
  if (from === null) {
    return ["every roll dies out"];
  }
  const [rate, yaw] = [p.roll[name] ?? null, p.yaw[name]];
  // T3720: nose right and right wing down are both positive; T3721: upside down the wing that rises in the airplane's own axes is the one that falls.
  const turns = rate === null || yaw === null || yaw === 0 ? [] : [yaw * rate * p.CL > 0 ? "towards" : "away from"];
  return [
    ...(rate === null ? ["no steady roll found"] : []),
    ...turns.map((way) => `Cn ${hoverNumber(yaw)} there: turns the nose ${way} the dropped wing`),
    from === 0 ? "the smallest roll drives itself" : `driven from a p'b/2V of ${hoverNumber(from, 2)}`,
    // T3512: what takes the wing past it, and to which rate.
    ...p.faster[name].map((a) => `a push past ${hoverNumber(a.from, 2)}: settles at ${hoverNumber(a.rate)}`),
  ];
}

/** T3704: the rolling moment of the control whose yawing moment `name` is, to read the two beside each other: with the same sign the nose turns towards the wing that drops. */
const rollOfYaw = (name) => (name.startsWith("Cn_d(") ? [name.replace("Cn_d(", "Cl_d(")] : []);

/** T3925: how steep the path of a glide `CL/CD` is, where there is one. */
const pathLines = (glide) =>
  glide > 0 ? [`glides down at ${hoverNumber((Math.atan(1 / glide) * 180) / Math.PI, 3)} deg`] : [];

/** T3986: that this glide loses height the most slowly of the angles, where the program has a weight, and T3991 which one between them does. */
const longestLines = (at) => {
  const flown = ({ speed, sink }) => `speed ${hoverNumber(speed, 4)}, sinks at ${hoverNumber(sink, 3)}`;
  if (at === undefined) {
    return [];
  }
  const { between } = at;
  return [
    `stays up longest: ${flown(at)}`,
    ...(between === undefined ? [] : [`longer still at ${hoverNumber(between.alpha, 4)} deg: ${flown(between)}`]),
  ];
};

/** T3978: what the glide does not count, where the run case has a `CDo`. */
const leftOutLines = (cd) => (cd === undefined ? [] : [`without the run case's CDo of ${hoverNumber(cd)}`]);

/** The hover text of state `p` of the curve; T3020: with the damping and `roll` of the lower plot, unless that is the Cm every state has, and T3451: with the deflection that holds the moment, for a state in trim. */
export function stallLines(p, roll = null) {
  const of = (label, v) => (v === null ? [] : [`${label} ${hoverNumber(v)}`]);
  return [
    `alpha ${hoverNumber(p.alpha)} deg`,
    ...(p.at === undefined ? [] : [`${p.at.control} ${hoverNumber(p.at.deg)} deg`]),
    ...of("CL", p.CL),
    ...of("the lattice's CL", p.lattice),
    // T4008: the speed whose Reynolds numbers this state's polars were read at.
    ...of("polars at speed", p.ownSpeed ?? null),
    ...of("CDvis", p.CDvis),
    ...of("CDind", p.CDind ?? null),
    ...of("other drag", p.otherDrag ?? null),
    ...(p.trim === undefined ? of("Cm", p.roll.Cm ?? null) : []),
    ...(roll === null || roll === "Cm" || roll.startsWith("trim(")
      ? []
      : [...new Set(["Clp", ...rollOfYaw(roll), sinking(roll) ? DRAGS.sink : roll])].flatMap((name) =>
          of(name, p.roll[name] ?? null),
        )),
    ...(sinking(roll) ? of("speed", p.speed ?? null) : []),
    ...(roll === DRAGS.glide || sinking(roll)
      ? [...pathLines(p.roll[DRAGS.glide] ?? 0), ...longestLines(p.longest), ...leftOutLines(p.leftOut)]
      : []),
    ...((p.trim?.deg ?? null) === null ? [] : [`${p.trim.control} ${hoverNumber(p.trim.deg)} deg holds Cm at 0`]),
    ...spinLines(p, roll),
    ...(p.stalled > 0 || !p.stalledDown
      ? [p.stalled === 0 ? "no strip stalled" : `${p.stalled} strip${p.stalled === 1 ? "" : "s"} stalled`]
      : []),
    ...(p.stalledDown ? [`${p.stalledDown} strip${p.stalledDown === 1 ? "" : "s"} stalled upside down`] : []),
    ...(p.madeUp === 0 ? [] : [`${p.madeUp} strip${p.madeUp === 1 ? "" : "s"} past the polar's end, made up`]),
    ...(p.onBranch ? [] : ["does not continue the state before it"]),
    ...(p.back === undefined ? [] : [`comes back from the state at ${hoverNumber(p.back)} deg`]),
  ];
}

/** The rules of the plot's own classes, with `colour` for each name (a style sheet's or a file's). */
export const stallStyles = (colour) => [
  `.stall { fill: none; stroke: ${colour("blue")}; stroke-width: 2; stroke-linejoin: round; }`,
  `.lattice { fill: none; stroke: ${colour("text")}; stroke-opacity: 0.6; stroke-width: 1.5; stroke-dasharray: 6 4; }`,
  `path.held { fill: none; stroke: ${colour("orange")}; stroke-width: 2; stroke-linejoin: round; }`,
  `path.flap { fill: none; stroke: ${colour("purple")}; stroke-width: 1.5; stroke-linejoin: round; }`,
  "path.made-up { stroke-dasharray: 3 3; }",
  `.state { fill: ${colour("blue")}; stroke: ${colour("blue")}; stroke-width: 1.5; }`,
  `.peak { fill: none; stroke: ${colour("text")}; stroke-width: 1.5; }`,
  `.fine { fill: ${colour("text")}; }`,
  `path.carried { fill: none; stroke: ${colour("text")}; stroke-opacity: 0.7; stroke-width: 1; stroke-dasharray: 1 3; }`,
  `circle.carried { fill: ${colour("text")}; }`,
  `.onset { fill: none; stroke: ${colour("red")}; stroke-width: 1.5; stroke-dasharray: 2 3; }`,
  `.rolls-from { fill: none; stroke: ${colour("green")}; stroke-width: 1.5; stroke-dasharray: 2 3; }`,
  `.stop { fill: none; stroke: ${colour("orange")}; stroke-width: 1.5; stroke-dasharray: 8 3 2 3; }`,
  ".peak-text, .carried-text, .held-text, .first-text, .stops-text, .least-text, .glide-text, .flap-text, .onset-text, .rolls-text { font-size: 12px; }",
  `path.roll { fill: none; stroke: ${colour("green")}; stroke-width: 2; stroke-linejoin: round; }`,
  `path.from { fill: none; stroke: ${colour("green")}; stroke-width: 1.5; stroke-dasharray: 5 3; }`,
  `circle.from { fill: ${colour("green")}; stroke: ${colour("green")}; stroke-width: 1; }`,
  `path.glide-line { fill: none; stroke: ${colour("text")}; stroke-opacity: 0.6; stroke-width: 1.5; stroke-dasharray: 6 4; }`,
  `circle.roll { fill: ${colour("green")}; stroke: ${colour("green")}; }`,
  `circle.faster { fill: ${colour("green")}; fill-opacity: 0.35; stroke: ${colour("green")}; stroke-width: 1; }`,
  `circle.held { fill: ${colour("orange")}; stroke: ${colour("orange")}; }`,
  `circle.flap { fill: ${colour("purple")}; stroke: ${colour("purple")}; stroke-width: 1; }`,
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
