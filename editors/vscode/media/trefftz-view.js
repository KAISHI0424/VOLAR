// T2842, T2843: the Trefftz plane plot (media/trefftz.js) as SVG markup in
// the editor's colours, for the size of the panel, with the places of its
// points for the mouse. Free of the DOM, for the unit tests.

import { hoverNumber } from "./numbers.js";
import { axesSvg, escape, leftMargin, pathOf, pictureFile, placeTexts, tickLabel } from "./plot-frame.js";
import { ticksInside } from "./plot-zoom.js";
import {
  CURVES,
  angleRatio,
  loadingPlot,
  numberPlaces,
  placed,
  ticksOf,
  tracePlot,
  trefftzLimits,
  typedAxis,
} from "./trefftz.js";

/** AVL's three views of the Trefftz plane (its keys Y, Z and T). */
export const VIEWS = [
  { key: "y", label: "Over y" },
  { key: "z", label: "Over z" },
  { key: "trace", label: "Rear view" },
];

const MARGIN = { left: 60, right: 18, rightAxis: 64, top: 12, bottom: 44 };

/** The plot's box in `size` ({width, height}), with room for a second axis at the right or not, and for the numbers of `axis`. */
const boxOf = (size, second, axis) => {
  const numbers = ticksOf(axis).map((t) => tickLabel(t, axis.step));
  const left = leftMargin(MARGIN.left, size.width, numbers);
  return {
    left,
    right: Math.max(left + 40, size.width - (second ? MARGIN.rightAxis : MARGIN.right)),
    top: MARGIN.top,
    bottom: Math.max(MARGIN.top + 40, size.height - MARGIN.bottom),
  };
};

/**
 * T2844: surface numbers as AVL's `N` draws them, a little above and right of
 * their points. `numbers` are `{surface, strip, at}`, `at` the surface's points
 * ([x, y]) and `strip` AVL's; T2913: one that would cover another goes to
 * another corner of its point or, without room there, to the nearest strip with.
 */
function numbersSvg(numbers, area) {
  const marks = numbers.map(({ surface, strip, at }) => ({
    text: String(surface + 1),
    at: at
      .map((point, k) => ({ point, far: Math.abs(k - strip) }))
      .sort((a, b) => a.far - b.far)
      .map((p) => p.point),
  }));
  return placeTexts(marks, { area, gap: 5 }).flatMap((place, k) =>
    place === null
      ? []
      : [`<text class="number" x="${place[0].toFixed(2)}" y="${place[1].toFixed(2)}">${marks[k].text}</text>`],
  );
}

/** T2903: the limits of the plot of `data`, with room for the run `other` compared with it (null: none). */
export const plotLimits = (data, other) =>
  trefftzLimits(other === null ? data : { surfaces: [...data.surfaces, ...other.surfaces] });

function loadingSvg(data, across, shown, size, { numbers = false, limits = {}, other = null, boxed = false }) {
  const own = plotLimits(data, other);
  const typed = {
    ...own,
    ratio: angleRatio(own),
    [across]: typedAxis(own[across], limits[across]).axis,
    load: typedAxis(own.load, limits.load).axis,
  };
  const cut = typed[across] !== own[across] || typed.load !== own.load;
  const p = loadingPlot(data, across, shown, typed);
  const box = boxOf(size, p.withAngle, p.load);
  // The plot's lowest and highest places, as PLOTTP's height takes them; T2915:
  // after a zoom the box's own, the angle's axis cut to it.
  const zoomed = boxed && typed.load !== own.load;
  const ends = [[p.load, "load"], ...(p.withAngle && !zoomed ? [[p.angle, "angle"]] : [])].flatMap(([axis, scale]) => [
    axis.min * p.scale[scale],
    axis.max * p.scale[scale],
  ]);
  const [low, high] = [Math.min(...ends), Math.max(...ends)];
  const angles = zoomed
    ? ticksInside(low / p.scale.angle, high / p.scale.angle)
    : { step: p.angle.step, values: ticksOf(p.angle) };
  const x = (u) => box.left + u * (box.right - box.left);
  const y = (v) => box.top + ((high - v) / (high - low)) * (box.bottom - box.top);
  const along = (s) => x(p.scale.s * (s - p.s.min));
  const points = [];
  const numbered = [];
  const lines = p.curves.map((c) => {
    const colour = CURVES.find((k) => k.key === c.key);
    const at = c.points.map((q) => {
      const [u, v] = placed(p, c.key, q);
      return [x(u), y(v)];
    });
    // Typed limits cut the curves off; AVL's own let a spike of ai pass its axis.
    const inside = ([px, py]) => px >= box.left - 1 && px <= box.right + 1 && py >= box.top - 1 && py <= box.bottom + 1;
    at.forEach(([px, py], strip) => {
      if (!cut || inside([px, py])) {
        points.push({ x: px, y: py, surface: c.surface, strip });
      }
    });
    if (numbers) {
      const n = numberPlaces(data, c.key).find((q) => q.surface === c.surface);
      if (n !== undefined && (!cut || inside(at[n.strip]))) {
        numbered.push({ ...n, at: at.map((q) => (!cut || inside(q) ? q : [Number.NaN, Number.NaN])) });
      }
    }
    return `<path class="curve ${colour.colour}" stroke-dasharray="${colour.dash}" d="${pathOf(at)}"/>`;
  });
  // T2903: the compared run's curves, thin, under the run's own.
  const thin =
    other === null
      ? []
      : loadingPlot(other, across, shown, typed).curves.map((c) => {
          const { colour, dash } = CURVES.find((k) => k.key === c.key);
          const at = c.points.map((q) => placed(p, c.key, q)).map(([u, v]) => [x(u), y(v)]);
          return `<path class="other ${colour}" stroke-dasharray="${dash}" d="${pathOf(at)}"/>`;
        });
  lines.unshift(...thin);
  const markup = [
    ...axesSvg(box, {
      xs: ticksOf(p.s).map((t) => ({ at: along(t), label: tickLabel(t, p.s.step) })),
      ys: ticksOf(p.load).map((t) => ({ at: y(p.scale.load * t), label: tickLabel(t, p.load.step) })),
      right: p.withAngle
        ? angles.values.map((t) => ({ at: y(p.scale.angle * t), label: tickLabel(t, angles.step) }))
        : [],
      xName: across,
      yName: "cl, c cl / Cref",
      rightName: p.withAngle ? "ai (rad)" : "",
    }),
    ...(p.load.min <= 0 && p.load.max >= 0
      ? [`<path class="axis" d="M ${box.left} ${y(0).toFixed(2)} H ${box.right}"/>`]
      : []),
    ...(cut
      ? [
          `<clipPath id="limits"><rect x="${box.left}" y="${box.top}" width="${box.right - box.left}" height="${box.bottom - box.top}"/></clipPath>`,
          `<g clip-path="url(#limits)">${lines.join("")}</g>`,
        ]
      : lines),
    ...numbersSvg(numbered, { ...box, top: 0 }),
  ];
  // T2910: the values at the plot's edges, for a box dragged over it.
  const area = {
    box,
    x: { min: p.s.min, max: p.s.min + 1 / p.scale.s },
    y: { min: low / p.scale.load, max: high / p.scale.load },
  };
  return { markup, points, area };
}

function traceSvg(data, size, { numbers = false }) {
  const t = tracePlot(data);
  const box = boxOf(size, false, t.z);
  const [w, h] = [t.y.max - t.y.min, t.z.max - t.z.min];
  // One scale for y and z, the plot at the top of its box.
  const scale = Math.min((box.right - box.left) / w, (box.bottom - box.top) / h);
  const left = (box.left + box.right - scale * w) / 2;
  const bottom = box.top + scale * h;
  const at = ([y, z]) => [left + scale * (y - t.y.min), bottom - scale * (z - t.z.min)];
  const inner = { left, right: left + scale * w, top: bottom - scale * h, bottom };
  const points = [];
  const lines = t.surfaces.flatMap((s, surface) => [
    ...s.arrows.map((a, strip) => {
      const [x, y] = at(a.from);
      points.push({ x, y, surface, strip });
      return `<path class="curve arrow green" d="${pathOf([a.from, a.to, ...a.barbs, a.to].map(at))}"/>`;
    }),
    `<path class="curve orange" d="${pathOf(s.line.map(at))}"/>`,
  ]);
  const markup = [
    ...axesSvg(inner, {
      xs: ticksOf(t.y).map((v) => ({ at: at([v, 0])[0], label: tickLabel(v, t.y.step) })),
      ys: ticksOf(t.z).map((v) => ({ at: at([0, v])[1], label: tickLabel(v, t.z.step) })),
      xName: "y (seen from behind)",
      yName: "z",
    }),
    ...lines,
    ...(numbers
      ? numbersSvg(
          numberPlaces(data, "trace").map((n) => ({
            ...n,
            at: data.surfaces[n.surface].strips.map((s) => at([s.y, s.z])),
          })),
          { left: 0, right: size.width, top: 0, bottom: size.height },
        )
      : []),
  ];
  return { markup, points };
}

/**
 * The plot of `data` (trefftzData) in `view` ("y", "z" or "trace") with the
 * curves `shown`, `size` pixels large: its SVG `markup` and `points`, where
 * each strip is on each curve: `{x, y, surface, strip}`. T2844: `options`:
 * `numbers` for the surface numbers, `limits` the axes typed ({y, z, load}),
 * T2915: `boxed` when a zoom set them, for the plot to show no more than them;
 * T2903: `other` a run compared with it (comparedData), over y and z.
 * T2910: `area`, for boxLimits, null for the trace, which has no limits.
 */
export function trefftzSvg(data, view, shown, size, options = {}) {
  const {
    markup,
    points,
    area = null,
  } = view === "trace" ? traceSvg(data, size, options) : loadingSvg(data, view, shown, size, options);
  const label = `Trefftz plane plot, ${VIEWS.find((v) => v.key === view)?.label.toLowerCase()}`;
  return {
    svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${size.width}" height="${size.height}" viewBox="0 0 ${size.width} ${size.height}" role="img" aria-label="${escape(label)}">${markup.join("")}</svg>`,
    points,
    area,
  };
}

/** The hover text of a strip: its surface and number (from 1, over the surface), its place and its values. */
export function stripLines(data, surface, strip) {
  const s = data.surfaces[surface];
  const t = s?.strips[strip];
  if (t === undefined) {
    return null;
  }
  return [
    `${s.name}, strip ${strip + 1}`,
    `y ${hoverNumber(t.y)}, z ${hoverNumber(t.z)}`,
    ...CURVES.map((c) => `${c.name} ${hoverNumber(t[c.key])}${c.key === "ai" ? " rad" : ""}`),
  ];
}

/**
 * T2844: the plot as an SVG file that needs no style sheet: `heading` and
 * the numbers of `numbers` (headingNumbers) above what trefftzSvg draws, in
 * `colours` (see pictureFile). T3476: under them a key of the curves shown.
 */
export function trefftzFile(data, view, shown, size, options, heading, numbers, colours = {}) {
  const cell = ([name, value], x, line) => ({ text: `${name} = ${value}`, x, line });
  const curves = view === "trace" ? [] : CURVES.filter((c) => shown.includes(c.key));
  const under = Math.max(numbers.rows.length, numbers.controls.length);
  const keyOf = (c, j) => ({ text: c.name, x: 44 + 140 * j, line: under, key: { name: c.colour, dash: c.dash } });
  return pictureFile({
    svg: trefftzSvg(data, view, shown, size, options).svg,
    size,
    heading,
    texts: [
      ...numbers.rows.flatMap((row, k) => row.map((c, j) => cell(c, 12 + 140 * j, k))),
      ...numbers.controls.map((c, k) => cell(c, 12 + 140 * 3, k)),
      ...curves.map(keyOf),
    ],
    styles: (colour) => [
      ".curve { fill: none; stroke-width: 2; stroke-linejoin: round; }",
      ".arrow { stroke-width: 1.25; }",
      ".other { fill: none; stroke-width: 1; stroke-opacity: 0.7; }",
      ...["orange", "red", "green", "blue"].map((c) => `.${c} { stroke: ${colour[c]}; }`),
    ],
    colours,
    notes: options.notes,
  });
}
