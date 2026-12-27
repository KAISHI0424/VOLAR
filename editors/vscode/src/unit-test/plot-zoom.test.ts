// T2910: the limits of a box dragged over a plot (media/plot-zoom.js).

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const PLOTS = path.resolve(ROOT, "../../tests/data/plots");
const media = async (name: string) => import(pathToFileURL(path.join(ROOT, "media", name)).href);
const plotOf = (sample: string, name: string) =>
  JSON.parse(fs.readFileSync(path.join(PLOTS, sample, `${name}.json`), "utf8"));

type Pixel = [number, number];
interface Area {
  readonly box: { left: number; right: number; top: number; bottom: number };
  readonly x: { min: number; max: number };
  readonly y: { min: number; max: number };
}
interface Place {
  readonly x: number;
  readonly y: number;
}

test("T2910: limits on whole steps around a range", async () => {
  const { roundLimits } = await media("plot-zoom.js");
  const { typedAxis } = await media("trefftz.js");
  assert.strictEqual(roundLimits(0, 8), "0 8 1");
  assert.strictEqual(roundLimits(-0.31, 0.42), "-0.4 0.5 0.1");
  assert.strictEqual(roundLimits(0.1, 0.3), "0.1 0.3 0.05");
  assert.strictEqual(roundLimits(-1e-9, 1), "0 1 0.2", "a hair past a step is on it");
  assert.strictEqual(roundLimits(12345, 12346.1), "12345 12346.2 0.2");
  // Any range: inside the limits by less than a step at each end, and read back as typed limits.
  for (let k = 0; k < 2000; k++) {
    const span = 10 ** (((k * 7919) % 1200) / 100 - 6);
    const min = (((k * 104729) % 2001) / 1000 - 1) * 3 * span;
    const text = roundLimits(min, min + span) as string;
    const { axis, error } = typedAxis({ min: 0, max: 1, step: 1 }, text);
    assert.strictEqual(error, null, text);
    const hair = 1e-5 * axis.step;
    assert.ok(axis.min <= min + hair && axis.max >= min + span - hair, `${min} ${min + span}: ${text}`);
    assert.ok(min - axis.min < axis.step + hair && axis.max - min - span < axis.step + hair, text);
    const steps = (axis.max - axis.min) / axis.step;
    assert.ok(Math.abs(steps - Math.round(steps)) < 1e-6 && steps > 3 && steps < 10.5, `${steps} in ${text}`);
  }
});

test("T2910: a box's limits, whichever way it was dragged", async () => {
  const { boxLimits } = await media("plot-zoom.js");
  const area: Area = {
    box: { left: 100, right: 500, top: 50, bottom: 250 },
    x: { min: -4, max: 4 },
    y: { min: 0, max: 2 },
  };
  const want = { x: "-2 2 0.5", y: "0.5 1.5 0.2" };
  const [a, b, c, d]: Pixel[] = [
    [200, 100],
    [400, 200],
    [200, 200],
    [400, 100],
  ];
  const round = { x: want.x, y: "0.4 1.6 0.2" };
  for (const [from, to] of [
    [a, b],
    [b, a],
    [c, d],
    [d, c],
  ]) {
    assert.deepStrictEqual(boxLimits(area, from, to), round);
  }
  // Past the plot's edges: cut off there.
  assert.deepStrictEqual(boxLimits(area, [0, 0], [900, 900]), { x: "-4 4 1", y: "0 2 0.5" });
  // A click that slipped, along either side, and a box beside the plot.
  for (const to of [
    [200, 100],
    [205, 180],
    [380, 104],
  ] as Pixel[]) {
    assert.strictEqual(boxLimits(area, a, to), null);
  }
  assert.strictEqual(boxLimits(area, [0, 100], [90, 200]), null);
});

/** The points of `drawn` that a box around `part` of them holds, and those inside the plot zoomed to it. */
function zoomed(
  drawn: { points: Place[]; area: Area },
  zoomTo: (from: Pixel, to: Pixel) => { points: Place[]; area: Area },
) {
  const { box } = drawn.area;
  const at = (u: number, v: number): Pixel => [
    box.left + u * (box.right - box.left),
    box.top + v * (box.bottom - box.top),
  ];
  const [from, to] = [at(0.3, 0.2), at(0.8, 0.7)];
  const held = drawn.points.filter((p) => p.x > from[0] && p.x < to[0] && p.y > from[1] && p.y < to[1]);
  assert.ok(held.length > 0 && held.length < drawn.points.length);
  const after = zoomTo(from, to);
  const inside = after.points.filter(
    (p) =>
      p.x >= after.area.box.left - 1 &&
      p.x <= after.area.box.right + 1 &&
      p.y >= after.area.box.top - 1 &&
      p.y <= after.area.box.bottom + 1,
  );
  assert.ok(inside.length >= held.length && inside.length < drawn.points.length, `${held.length} ${inside.length}`);
}

test("T2910: the Trefftz plane plot zoomed to a box shows the strips in it", async () => {
  const [zoom, view, plot] = [await media("plot-zoom.js"), await media("trefftz-view.js"), await media("trefftz.js")];
  const size = { width: 800, height: 600 };
  const f = plotOf("vanilla", "case-1");
  const data = plot.trefftzData(f.geometry, f.case);
  for (const across of ["y", "z"]) {
    const draw = (limits: object) => view.trefftzSvg(data, across, ["cl", "cnc", "ai"], size, { limits });
    const plain = draw({});
    zoomed(plain, (from, to) => {
      const l = zoom.boxLimits(plain.area, from, to);
      const typed = plot.typedAxis({ min: 0, max: 1, step: 1 }, l.x).axis;
      const after = draw({ [across]: l.x, load: l.y });
      // The area is the limits typed.
      assert.ok(Math.abs(after.area.x.min - typed.min) < 1e-9 && Math.abs(after.area.x.max - typed.max) < 1e-9);
      return after;
    });
  }
  assert.strictEqual(view.trefftzSvg(data, "trace", ["cl"], size).area, null);
});

test("T2910: the root locus zoomed to a box shows the roots in it", async () => {
  const [zoom, view, roots] = [await media("plot-zoom.js"), await media("roots-view.js"), await media("roots.js")];
  const { typedAxis } = await media("trefftz.js");
  const cases = roots.rootCases(plotOf("bd", "roots"));
  const size = { width: 800, height: 600 };
  const plain = view.rootsSvg(cases, size);
  const { box, x, y } = plain.area as Area;
  const own = roots.rootAxes(cases);
  assert.deepStrictEqual([x.min, x.max, y.min, y.max], [own.x.min, own.x.max, own.y.min, own.y.max]);
  // Around the roots by the origin, which crowd there.
  const px = (re: number, im: number): Pixel => [
    box.left + ((re - x.min) / (x.max - x.min)) * (box.right - box.left),
    box.bottom - ((im - y.min) / (y.max - y.min)) * (box.bottom - box.top),
  ];
  const l = zoom.boxLimits(plain.area, px(-3, 0), px(1, 4));
  assert.deepStrictEqual(l, { x: "-3 1 0.5", y: "0 4 0.5" });
  const axes = { x: typedAxis(own.x, l.x).axis, y: typedAxis(own.y, l.y).axis };
  const after = view.rootsSvg(cases, size, axes);
  const inside = cases
    .flatMap((c: { roots: { re: number; im: number }[] }) => c.roots)
    .filter((r: { re: number; im: number }) => r.re >= -3 && r.re <= 1 && r.im <= 4);
  assert.ok(inside.length >= 14 && inside.length < plain.points.length);
  assert.strictEqual(after.points.length, inside.length);
});

test("T3356: a curve cut at a range's edges keeps all that is inside, and no more", async () => {
  const { cutCurve, heightsIn } = await media("plot-zoom.js");
  const axes = { x: { min: -1, max: 1 }, y: { min: -0.5, max: 0.75 } };
  let seed = 7;
  const random = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  const outside = ([x, y]: Pixel) => Math.max(-1 - x, x - 1, -0.5 - y, y - 0.75, 0);
  /** How far `p` is from the line from `a` to `b`. */
  const off = (p: Pixel, a: Pixel, b: Pixel) => {
    const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    const length = dx * dx + dy * dy;
    const t = length === 0 ? 0 : Math.min(1, Math.max(0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length));
    return Math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
  };
  let [kept, gone] = [0, 0];
  for (let n = 0; n < 300; n++) {
    const curve = Array.from({ length: 1 + (n % 9) }, (): Pixel => [4 * random() - 2, 3 * random() - 1.5]);
    const cut = cutCurve(curve, axes) as Pixel[][];
    for (const p of cut.flat()) {
      assert.ok(outside(p) < 1e-12, `${String(p)} is outside`);
    }
    const on = (p: Pixel) => cut.some((l) => l.some((a, k) => off(p, l[Math.max(k - 1, 0)], a) < 1e-9));
    curve.forEach((b, k) => {
      const a = curve[Math.max(k - 1, 0)];
      for (let t = 0; t <= 1; t += 1 / 16) {
        const p: Pixel = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
        const far = outside(p);
        if (far === 0) {
          assert.ok(on(p), `${String(p)} is gone`);
          kept++;
        } else if (far > 1e-9) {
          assert.ok(!on(p), `${String(p)} is still there`);
          gone++;
        }
      }
    });
    // A line that stays inside is one line, of the curve's own points.
    const inner = curve.map(([x, y]): Pixel => [x / 2, y / 4]);
    assert.deepStrictEqual(cutCurve(inner, axes), [inner]);
  }
  assert.ok(kept > 1000 && gone > 1000, `${kept} ${gone}`);
  const hill = [
    [0, 0],
    [2, 4],
    [4, 0],
  ];
  assert.deepStrictEqual(heightsIn(hill, { min: 1, max: 3 }), [2, 4, 2]);
  assert.deepStrictEqual(heightsIn(hill, { min: 0.5, max: 1 }), [1, 2]);
  assert.deepStrictEqual(heightsIn(hill, { min: 5, max: 6 }), []);
});

test("T3356: the plot under a box of several, and the values it holds", async () => {
  const { areaAt, boxRange } = await media("plot-zoom.js");
  const area = (part: string, top: number) => ({
    part,
    box: { left: 100, right: 500, top, bottom: top + 100 },
    x: { min: 0.1, max: 0.3 },
    y: { min: -0.7, max: 0.1 },
  });
  const areas = [area("gain", 10), area("phase", 140)];
  const at = (y: number) => (areaAt(areas, y) as { part: string }).part;
  assert.deepStrictEqual([0, 60, 124, 126, 400].map(at), ["gain", "gain", "gain", "phase", "phase"]);
  assert.strictEqual(areaAt([], 60), null);
  // The whole plot is its limits to the last digit, which 0.1 + (0.3 - 0.1) is not.
  assert.deepStrictEqual(boxRange(areas[0], [0, 0], [900, 900]), {
    x: { min: 0.1, max: 0.3 },
    y: { min: -0.7, max: 0.1 },
    part: "gain",
  });
  assert.strictEqual(boxRange(areas[0], [100, 10], [104, 90]), null);
});
