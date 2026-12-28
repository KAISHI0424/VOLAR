// T2842, T2843: the Trefftz plane plot's drawing (media/trefftz-view.js,
// media/plot-frame.js): where its points, ticks and labels are in pixels.

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const PLOTS = path.resolve(ROOT, "../../tests/data/plots");
const media = async (name: string) => import(pathToFileURL(path.join(ROOT, "media", name)).href);

interface Placed {
  readonly x: number;
  readonly y: number;
  readonly surface: number;
  readonly strip: number;
}
interface Strip {
  readonly y: number;
  readonly z: number;
  readonly cl: number;
  readonly ai: number;
}
interface Data {
  readonly surfaces: { name: string; strips: Strip[] }[];
}

const SIZE = { width: 800, height: 600 };
const ALL = ["cl", "cl_norm", "cnc", "ai"];

async function drawing(sample: string) {
  const [view, plot] = [await media("trefftz-view.js"), await media("trefftz.js")];
  const f = JSON.parse(fs.readFileSync(path.join(PLOTS, sample, "case-1.json"), "utf8"));
  const data = plot.trefftzData(f.geometry, f.case) as Data;
  const draw = (v: string, shown = ALL, size = SIZE) =>
    view.trefftzSvg(data, v, shown, size) as { svg: string; points: Placed[] };
  return { view, plot, data, draw };
}

/** The pixels of the tick labels with their values: `[value, x, y]`, by anchor. */
const ticks = (svg: string, anchor: string) =>
  [...svg.matchAll(/<text class="tick" x="([^"]+)" y="([^"]+)"([^>]*)>([^<]+)<\/text>/g)]
    .filter((m) => (anchor === "" ? !m[3].includes("anchor") : m[3].includes(`"${anchor}"`)))
    .map((m) => [Number(m[4]), Number(m[1]), Number(m[2])]);

test("T2842: tick labels, markup, paths and the nearest point", async () => {
  const f = await media("plot-frame.js");
  assert.strictEqual(f.tickLabel(0.5, 0.25), "0.50");
  assert.strictEqual(f.tickLabel(-1e-17, 0.2), "0.0");
  assert.strictEqual(f.tickLabel(-6, 2), "-6");
  assert.strictEqual(f.tickLabel(0.002, 0.001), "0.002");
  assert.strictEqual(f.tickLabel(20000, 20000), "20000");
  assert.strictEqual(f.escape('<a & "b">'), "&lt;a &amp; &quot;b&quot;&gt;");
  assert.strictEqual(
    f.pathOf([
      [1, 2.345],
      [3.006, 4],
    ]),
    "M 1 2.35 L 3.01 4",
  );
  assert.strictEqual(f.pathOf([]), "");
  const points = [
    { x: 0, y: 0 },
    { x: 100, y: 0 },
  ];
  assert.strictEqual(f.nearest(points, 30, 20), 0);
  assert.strictEqual(f.nearest(points, 70, 20), 1);
  assert.strictEqual(f.nearest(points, 50, 0), -1);
  assert.strictEqual(f.nearest([], 0, 0), -1);
});

for (const sample of ["vanilla", "plane", "bd"]) {
  test(`T2842: ${sample}'s curves are where the axes' labels put them`, async () => {
    const { data, draw } = await drawing(sample);
    const total = data.surfaces.reduce((n, s) => n + s.strips.length, 0);
    for (const across of ["y", "z"] as const) {
      const { svg, points } = draw(across);
      assert.strictEqual(points.length, 4 * total);
      const [xs, ys, right] = [ticks(svg, "middle"), ticks(svg, "end"), ticks(svg, "")];
      // A value's pixel from the first and last labels of its axis.
      const on = (t: number[][], k: number, v: number) =>
        t[0][k] + ((v - t[0][0]) / (t[t.length - 1][0] - t[0][0])) * (t[t.length - 1][k] - t[0][k]);
      let k = 0;
      for (const [n, s] of data.surfaces.entries()) {
        for (const key of ALL) {
          for (const [j, t] of s.strips.entries()) {
            const p = points[k++];
            assert.deepStrictEqual([p.surface, p.strip], [n, j]);
            assert.ok(Math.abs(p.x - on(xs, 1, t[across])) < 0.05, `${across} ${key} x ${p.x}`);
            const y = on(key === "ai" ? right : ys, 2, t[key as "cl"]) - 4;
            assert.ok(Math.abs(p.y - y) < 0.05, `${across} ${key} y ${p.y} for ${y}`);
          }
        }
      }
      // Zero is at one height on both axes, and the loads are inside the axes.
      // A spike of ai can pass its axis, as in AVL's plot: its limits are of a
      // mean (PLOTTP's eighth-power norm).
      assert.ok(Math.abs(on(ys, 2, 0) - on(right, 2, 0)) < 0.02);
      for (const p of draw(across, ["cl", "cl_norm", "cnc"]).points) {
        assert.ok(p.x >= 60 && p.x <= 782 && p.y >= 12 && p.y <= 556, `${p.x} ${p.y}`);
      }
    }
  });

  test(`T2843: ${sample}'s rear view has one scale for y and z`, async () => {
    const { data, draw } = await drawing(sample);
    for (const size of [SIZE, { width: 300, height: 700 }]) {
      const { svg, points } = draw("trace", ALL, size);
      const [xs, ys] = [ticks(svg, "middle"), ticks(svg, "end")];
      const along = (xs[1][1] - xs[0][1]) / (xs[1][0] - xs[0][0]);
      const up = (ys[0][2] - ys[1][2]) / (ys[1][0] - ys[0][0]);
      assert.ok(Math.abs(along / up - 1) < 1e-3, `${along} ${up}`);
      const strips = data.surfaces.flatMap((s) => s.strips);
      assert.strictEqual(points.length, strips.length);
      points.forEach((p, k) => {
        assert.ok(Math.abs(p.x - (xs[0][1] + along * (strips[k].y - xs[0][0]))) < 0.1);
        assert.ok(Math.abs(p.y - (ys[0][2] - 4 - up * (strips[k].z - ys[0][0]))) < 0.1);
      });
      assert.strictEqual((svg.match(/class="curve arrow green"/g) ?? []).length, strips.length);
      assert.strictEqual((svg.match(/class="curve orange"/g) ?? []).length, data.surfaces.length);
    }
  });
}

test("T2842: hidden curves, the angle's axis and the hover text", async () => {
  const { view, data, draw } = await drawing("plane");
  const loads = draw("y", ["cl", "cnc"]);
  assert.ok(!loads.svg.includes("ai (rad)") && ticks(loads.svg, "").length === 0);
  assert.deepStrictEqual(
    [...loads.svg.matchAll(/class="curve (\w+)"/g)].map((m) => m[1]),
    data.surfaces.flatMap(() => ["orange", "green"]),
  );
  assert.ok(draw("y").svg.includes("ai (rad)"));
  // Nothing shown: the axes alone.
  const none = draw("y", []);
  assert.strictEqual(none.points.length, 0);
  assert.ok(ticks(none.svg, "end").length >= 3);

  const t = data.surfaces[1].strips[2];
  const lines = view.stripLines(data, 1, 2) as string[];
  assert.strictEqual(lines[0], `${data.surfaces[1].name}, strip 3`);
  assert.strictEqual(lines[2], `cl ${Number(t.cl.toPrecision(5))}`);
  assert.strictEqual(lines[5], `ai ${Number(t.ai.toPrecision(5))} rad`);
  assert.strictEqual(view.stripLines(data, 99, 0), null);
  assert.strictEqual(view.stripLines(data, 0, 999), null);
});

test("T2903: another run's curves, thin under the run's own", async () => {
  const { view, plot, data, draw } = await drawing("vanilla");
  const two = JSON.parse(fs.readFileSync(path.join(PLOTS, "vanilla", "case-2.json"), "utf8")).case;
  const one = JSON.parse(fs.readFileSync(path.join(PLOTS, "vanilla", "case-1.json"), "utf8")).case;
  type Drawing = { svg: string; points: Placed[] };
  const both = (v: string, other: unknown, options = {}, shown = ALL) =>
    view.trefftzSvg(data, v, shown, SIZE, { ...options, other }) as Drawing;
  const paths = (svg: string, name: string) =>
    [...svg.matchAll(new RegExp(`<path class="${name} (\\w+)"[^>]* d="([^"]+)"`, "g"))].map((m) => ({
      colour: m[1],
      d: m[2],
    }));
  assert.strictEqual(paths(draw("y").svg, "other").length, 0);

  // A run compared with itself: its thin lines are exactly under its own, on the same axes.
  for (const v of ["y", "z"]) {
    const same = both(v, plot.comparedData(one));
    assert.deepStrictEqual(paths(same.svg, "other"), paths(same.svg, "curve"), v);
    assert.deepStrictEqual(paths(same.svg, "curve"), paths(draw(v).svg, "curve"), v);
    assert.deepStrictEqual(same.points, draw(v).points, "only the run's own points are picked");
    assert.ok(same.svg.lastIndexOf('class="other') < same.svg.indexOf('class="curve'), "drawn under them");
  }

  // Case 2 (beta 5): each strip where its own values are on the shared axes.
  const other = plot.comparedData(two) as Data;
  const drawn = both("y", other);
  const limits = plot.trefftzLimits({ surfaces: [...data.surfaces, ...other.surfaces] });
  assert.deepStrictEqual(view.plotLimits(data, other), limits);
  const thin = paths(drawn.svg, "other");
  assert.strictEqual(thin.length, 4 * two.surfaces.length);
  assert.notDeepStrictEqual(thin, paths(drawn.svg, "curve"));
  const alone = view.trefftzSvg(other, "y", ALL, SIZE, { other: data }) as Drawing;
  assert.deepStrictEqual(paths(alone.svg, "curve"), thin, "as when that run is the one drawn");
  assert.deepStrictEqual(paths(alone.svg, "other"), paths(drawn.svg, "curve"));
  const strip = two.surfaces[0].strips[3];
  assert.deepStrictEqual(
    [other.surfaces[0].strips[3].cl, other.surfaces[0].strips[3].ai, other.surfaces[0].strips[3].y],
    [strip.cl, -strip.ai, strip.Yle],
  );

  // Hidden curves are hidden in both; the trace has no thin lines; typed limits cut both.
  assert.strictEqual(paths(both("y", other, {}, ["cl"]).svg, "other").length, two.surfaces.length);
  assert.strictEqual(paths(both("trace", other).svg, "other").length, 0);
  assert.match(both("y", other, { limits: { load: "0 0.2" } }).svg, /<g clip-path="url\(#limits\)"><path class="other/);

  // The saved file says how they are drawn.
  const file = (options: unknown) =>
    view.trefftzFile(data, "y", ALL, SIZE, options, "h", { rows: [], controls: [] }, {}) as string;
  assert.strictEqual(paths(file({ other }), "other").length, thin.length);
  assert.ok(file({ other }).includes(".other { fill: none; stroke-width: 1;"));

  // A run without all its values isn't drawn.
  for (const bad of [null, {}, { ...two, reference: {} }, { ...two, surfaces: [] }]) {
    assert.strictEqual(plot.comparedData(bad), null);
  }
  const gone = JSON.parse(JSON.stringify(two));
  delete gone.surfaces[1].strips[0].ai;
  assert.strictEqual(plot.comparedData(gone), null);
});

test("T2844: surface numbers and typed limits in the picture", async () => {
  const { view, plot, data } = await drawing("plane");
  const draw = (v: string, options: unknown, shown = ALL) =>
    view.trefftzSvg(data, v, shown, SIZE, options) as { svg: string; points: Placed[] };
  const numbers = (svg: string) =>
    [...svg.matchAll(/<text class="number" x="([^"]+)" y="([^"]+)">(\d+)<\/text>/g)].map((m) => m.slice(1).map(Number));
  assert.strictEqual(numbers(draw("y", {}).svg).length, 0);
  const n = data.surfaces.length;
  const all = draw("y", { numbers: true });
  assert.strictEqual(numbers(all.svg).length, 4 * n);
  // Each stands 5 pixels right of and above its strip's point.
  const places = plot.numberPlaces(data, "cl") as { surface: number; strip: number }[];
  numbers(draw("y", { numbers: true }, ["cl"]).svg).forEach(([x, y, k]) => {
    const { surface, strip } = places[k - 1];
    const p = draw("y", {}, ["cl"]).points.find((q) => q.surface === surface && q.strip === strip);
    assert.ok(p && Math.abs(p.x + 5 - x) < 0.02 && Math.abs(p.y - 5 - y) < 0.02);
  });
  assert.deepStrictEqual(
    numbers(draw("trace", { numbers: true }).svg).map((q) => q[2]),
    data.surfaces.map((_, k) => k + 1),
  );

  // Typed limits: the axes' ends, the curves cut off there, no point outside.
  const cut = draw("y", { limits: { y: "-4 6 2.5", load: "0 0.4", z: "7 8" }, numbers: true });
  assert.deepStrictEqual(
    ticks(cut.svg, "middle").map((t) => t[0]),
    [-4, -1.5, 1, 3.5, 6],
  );
  const ys = ticks(cut.svg, "end").map((t) => t[0]);
  assert.deepStrictEqual([ys[0], ys[ys.length - 1]], [0, 0.4]);
  assert.match(cut.svg, /<g clip-path="url\(#limits\)"><path class="curve/);
  assert.ok(!all.svg.includes("clip"));
  assert.ok(cut.points.length > 0 && cut.points.length < all.points.length);
  for (const p of cut.points) {
    assert.ok(p.x >= 59 && p.x <= 737 && p.y >= 11 && p.y <= 557, `${p.x} ${p.y}`);
  }
  assert.ok(numbers(cut.svg).length < 4 * n);
  // A refused limit leaves the plot as it is.
  assert.strictEqual(draw("y", { limits: { y: "3 1", load: "x" } }).svg, draw("y", {}).svg);
});

test("T2844: the saved SVG stands alone, with the heading and the theme's colours", async () => {
  const { view, plot, data } = await drawing("plane");
  const f = JSON.parse(fs.readFileSync(path.join(PLOTS, "plane", "case-1.json"), "utf8"));
  const numbers = plot.headingNumbers(f.case);
  const save = (colours: unknown) =>
    view.trefftzFile(data, "y", ALL, SIZE, { numbers: true }, 'a & b "c".avl, case 1', numbers, colours) as string;
  const svg = save({ orange: "#ff8800", red: "url(x);}", background: " #101010 " });
  assert.ok(
    svg.startsWith('<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="800"'),
  );
  assert.ok(svg.endsWith("</svg>\n"));
  assert.ok(svg.includes(">a &amp; b &quot;c&quot;.avl, case 1</text>"));
  for (const words of ["CL = 0.3905<", "alpha = -0.1455<", "e = 0.9625<", "CDp = 0.00835<", "elevator = 0.9466<"]) {
    assert.ok(svg.includes(`>${words}`), words);
  }
  assert.ok(svg.includes(".orange { stroke: #ff8800; }"));
  assert.ok(svg.includes(".red { stroke: #c72e2e; }"), "a colour that isn't one takes the page's");
  assert.ok(svg.includes('fill="#101010"/>'));
  assert.ok(!svg.includes("var("));
  // The plot below the heading, six lines of 16 pixels, the curves' key and the title.
  const height = Number(/height="(\d+)"/.exec(svg)?.[1]);
  assert.strictEqual(height, SIZE.height + 34 + 16 * 7);
  assert.match(svg, new RegExp(`<svg y="${height - SIZE.height}" `));
  // T2887: notes over it, at their fractions of the plot's size; none otherwise.
  assert.ok(!svg.includes("note"));
  const noted = view.trefftzFile(
    data,
    "y",
    ALL,
    SIZE,
    { numbers: true, notes: [{ x: 0.5, y: 0.25, text: "a < b $&" }] },
    'a & b "c".avl, case 1',
    numbers,
    { orange: "#ff8800", red: "url(x);}", background: " #101010 " },
  ) as string;
  const mark = `<text class="note" x="${0.5 * SIZE.width}" y="${0.25 * SIZE.height}">a &lt; b $&amp;</text>`;
  assert.strictEqual(
    noted.replace(".note { font-size: 12px; }\n", ""),
    svg.replace(/<\/svg>\n<\/svg>\n$/, () => `${mark}</svg>\n</svg>\n`),
  );
  // Every tag closes.
  const open = (svg.match(/<(svg|g|text|style|clipPath)\b/g) ?? []).length;
  assert.strictEqual((svg.match(/<\/(svg|g|text|style|clipPath)>/g) ?? []).length, open);
});

test("T3476: a saved plot has a key of the curves it shows", async () => {
  const { view, plot, data } = await drawing("bd");
  const f = JSON.parse(fs.readFileSync(path.join(PLOTS, "bd", "case-1.json"), "utf8"));
  const numbers = plot.headingNumbers(f.case) as { rows: unknown[][]; controls: unknown[] };
  const names: Record<string, string> = { cl: "cl", cl_norm: "cl normal", cnc: "c cl / Cref", ai: "ai" };
  type Line = { colour: string; dash: string };
  const file = (of: string, shown: string[], more: object = {}) => {
    const svg = view.trefftzFile(data, of, shown, SIZE, { notes: [] }, "h", { ...numbers, ...more }, {}) as string;
    const at = svg.indexOf("<svg y=");
    const PATH =
      /<path class="curve (\w+)" stroke-dasharray="([^"]*)" d="M (\d+) (\d+) h 26"\/><text x="(\d+)" y="(\d+)">([^<]*)</g;
    const key = [...svg.slice(0, at).matchAll(PATH)].map(([, colour, dash, x, y, tx, ty, name]) => {
      // The line ends before its name, at half the letters' height.
      assert.deepStrictEqual([Number(tx) - Number(x), Number(ty) - Number(y)], [32, 4]);
      return { colour, dash, name, x: Number(tx), y: Number(ty) };
    });
    const drawn = new Map<string, Line>();
    for (const [, colour, dash] of svg.slice(at).matchAll(/<path class="curve (\w+)" stroke-dasharray="([^"]*)"/g)) {
      drawn.set(colour, { colour, dash });
    }
    return { svg, key, drawn: [...drawn.values()], top: Number(/<svg y="(\d+)"/.exec(svg)?.[1]) };
  };
  const sorted = (lines: Line[]) => lines.map((l) => `${l.colour} ${l.dash}`).sort();
  for (const of of ["y", "z"]) {
    for (const shown of [ALL, ["ai"], ["cnc", "cl"], []]) {
      const { key, drawn, top } = file(of, shown);
      assert.deepStrictEqual(sorted(key), sorted(drawn), `${of}, ${shown}`);
      assert.strictEqual(key.length, shown.length);
      // In the order of the panel's buttons, whichever was shown first.
      assert.deepStrictEqual(
        key.map((k) => k.name),
        ALL.filter((c) => shown.includes(c)).map((c) => names[c]),
      );
      // Beside each other under the last number and above the plot.
      const rows = Math.max(numbers.rows.length, numbers.controls.length);
      assert.strictEqual(top, 34 + 16 * (rows + (shown.length > 0 ? 1 : 0)));
      for (const [j, k] of key.entries()) {
        assert.deepStrictEqual([k.x, k.y], [44 + 140 * j, 44 + 16 * rows]);
      }
    }
  }
  // More controls than rows of numbers: under them.
  const many = Array.from({ length: 9 }, (_, k) => [`c${k}`, "1"]);
  assert.strictEqual(file("y", ALL, { controls: many }).key[0].y, 44 + 16 * 9);
  // The rear view has no such curves.
  const rear = file("trace", ALL);
  assert.deepStrictEqual([rear.key, rear.top], [[], 34 + 16 * Math.max(numbers.rows.length, numbers.controls.length)]);
});

test("T2913: no surface number lies on another, and none is lost", async () => {
  let moved = 0;
  for (const sample of ["plane", "vanilla", "bd"]) {
    const { view, plot, data } = await drawing(sample);
    const own = (key: string) => plot.numberPlaces(data, key) as { surface: number; strip: number }[];
    for (const across of ["y", "z", "trace"]) {
      for (const size of [SIZE, { width: 420, height: 320 }]) {
        const { svg, points } = view.trefftzSvg(data, across, ALL, size, { numbers: true }) as {
          svg: string;
          points: Placed[];
        };
        const numbers = [...svg.matchAll(/<text class="number" x="([^"]+)" y="([^"]+)">(\d+)</g)].map((m) => {
          const [x, y, n] = m.slice(1).map(Number);
          return { x, y, n, right: x + 7 * m[3].length };
        });
        const curves = across === "trace" ? 1 : ALL.length;
        const count = data.surfaces.map((_, k) => numbers.filter(({ n }) => n === k + 1).length);
        assert.ok(
          count.every((c) => c >= 1 && c <= curves),
          `${sample} ${across}: ${count}`,
        );
        numbers.forEach((a, k) => {
          for (const b of numbers.slice(k + 1)) {
            const [over, under] = [Math.min(a.right, b.right) - Math.max(a.x, b.x), 10 - Math.abs(a.y - b.y)];
            assert.ok(over < 0.02 || under < 0.02, `${sample} ${across}: ${JSON.stringify([a, b])}`);
          }
          // At a corner of a point of its surface.
          const beside = points.filter(
            (p) =>
              p.surface === a.n - 1 &&
              [a.x - 5, a.right + 5].some((x) => Math.abs(p.x - x) < 0.02) &&
              [a.y + 5, a.y - 15].some((y) => Math.abs(p.y - y) < 0.02),
          );
          assert.ok(beside.length > 0, JSON.stringify(a));
          const strips = (across === "trace" ? ["trace"] : ALL).map((c) => own(c)[a.n - 1].strip);
          const wanted = beside.some((p) => strips.includes(p.strip) && Math.abs(p.x + 5 - a.x) < 0.02);
          moved += wanted ? 0 : 1;
        });
      }
    }
  }
  assert.ok(moved > 0, "some had to move");
});

test("T2915: after a zoom the plot shows the box alone, the angle's axis cut to it", async () => {
  for (const sample of ["plane", "vanilla", "bd"]) {
    const { view, plot, data } = await drawing(sample);
    const zoom = await media("plot-zoom.js");
    interface Shown {
      svg: string;
      points: Placed[];
      area: { box: { left: number; right: number; top: number; bottom: number }; y: { min: number; max: number } };
    }
    const draw = (shown: string[], options: object) => view.trefftzSvg(data, "y", shown, SIZE, options) as Shown;
    for (const shown of [ALL, ["cl", "cnc"], ["ai"]]) {
      const whole = draw(shown, {});
      const { box } = whole.area;
      // Two parts of the plot, the lower one in the angle's.
      for (const [from, to] of [
        [0.1, 0.5],
        [0.55, 0.95],
      ]) {
        const at = (u: number, v: number) => [
          box.left + u * (box.right - box.left),
          box.top + v * (box.bottom - box.top),
        ];
        const l = zoom.boxLimits(whole.area, at(0.2, from), at(0.8, to)) as { x: string; y: string };
        const limits = { y: l.x, load: l.y };
        const near = draw(shown, { limits, boxed: true });
        const { axis } = plot.typedAxis({ min: 0, max: 1, step: 1 }, l.y);
        const span = axis.max - axis.min;
        assert.ok(Math.abs(near.area.y.min - axis.min) < 1e-9 * span + 1e-12, `${near.area.y.min} ${l.y}`);
        assert.ok(Math.abs(near.area.y.max - axis.max) < 1e-9 * span + 1e-12, `${near.area.y.max} ${l.y}`);
        if (!shown.includes("ai")) {
          assert.strictEqual(near.svg, draw(shown, { limits }).svg, "without the angle as the typed limits");
          continue;
        }
        // The right axis: ticks inside the plot, which its curve agrees with.
        const right = ticks(near.svg, "");
        assert.ok(right.length >= 3 && right.length <= 11, `${sample}: ${right.length} ticks`);
        assert.ok(right.every(([, , y]) => y - 4 >= box.top - 0.02 && y - 4 <= near.area.box.bottom + 0.02));
        const slope = (right[right.length - 1][2] - right[0][2]) / (right[right.length - 1][0] - right[0][0]);
        const only = draw(["ai"], { limits, boxed: true });
        assert.deepStrictEqual(ticks(only.svg, ""), right);
        for (const p of only.points) {
          const v = data.surfaces[p.surface].strips[p.strip].ai;
          assert.ok(Math.abs(p.y - (right[0][2] - 4 + slope * (v - right[0][0]))) < 0.6, `${p.y} for ${v}`);
        }
      }
    }
    // Typed limits stay PLOTTP's: the angle's own axis under the loads'.
    const typed = draw(ALL, { limits: { load: "0 0.4" } });
    assert.ok(typed.area.y.min < -0.01 || sample !== "vanilla");
    assert.strictEqual(draw(ALL, { boxed: true }).svg, draw(ALL, {}).svg);
  }
});
