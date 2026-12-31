// T2845: the root locus plot's drawing (media/roots-view.js): where its
// roots, ticks and labels are in pixels, and its texts.

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const PLOTS = path.resolve(ROOT, "../../tests/data/plots");
const media = async (name: string) => import(pathToFileURL(path.join(ROOT, "media", name)).href);

interface Root {
  readonly re: number;
  readonly im: number;
  readonly name: string;
}
interface Case {
  readonly case: number;
  readonly roots: Root[];
}
interface Drawn {
  readonly svg: string;
  readonly points: { x: number; y: number; case: number; root: number }[];
}

async function drawing(sample: string) {
  const [view, roots] = [await media("roots-view.js"), await media("roots.js")];
  const cases = roots.rootCases(JSON.parse(fs.readFileSync(path.join(PLOTS, sample, "roots.json"), "utf8"))) as Case[];
  return { view, cases };
}

/** The tick labels with their places: `[value, x, y]`, by anchor ("" for the axis at the right). */
const ticks = (svg: string, anchor: string) =>
  [...svg.matchAll(/<text class="tick" x="([^"]+)" y="([^"]+)"([^>]*)>([^<]+)<\/text>/g)]
    .filter((m) => (anchor === "" ? !m[3].includes("anchor") : m[3].includes(`"${anchor}"`)))
    .map((m) => [Number(m[4]), Number(m[1]), Number(m[2])]);

for (const sample of ["plane", "bd"]) {
  test(`T2845: ${sample}'s roots are where the axes' labels put them`, async () => {
    const { view, cases } = await drawing(sample);
    for (const size of [
      { width: 900, height: 700 },
      { width: 500, height: 150 },
    ]) {
      const { svg, points } = view.rootsSvg(cases, size) as Drawn;
      const [xs, ys, right] = [ticks(svg, "middle"), ticks(svg, "end"), ticks(svg, "")];
      const slope = (t: number[][], k: number) => (t[t.length - 1][k] - t[0][k]) / (t[t.length - 1][0] - t[0][0]);
      // One scale for both axes, and the axis at the right in cycles.
      const [along, up] = [slope(xs, 1), -slope(ys, 2)];
      assert.ok(Math.abs(along / up - 1) < 2e-3, `${along} ${up}`);
      assert.ok(Math.abs(-slope(right, 2) / (2 * Math.PI * up) - 1) < 2e-3);
      const total = cases.reduce((n, c) => n + c.roots.length, 0);
      assert.strictEqual(points.length, total);
      for (const p of points) {
        const r = cases[p.case].roots[p.root];
        assert.ok(Math.abs(p.x - (xs[0][1] + along * (r.re - xs[0][0]))) < 0.1, `${p.x}`);
        assert.ok(Math.abs(p.y - (ys[0][2] - 4 - up * (r.im - ys[0][0]))) < 0.1, `${p.y}`);
        assert.ok(p.x >= 60 && p.x <= size.width - 63 && p.y >= 11.9 && p.y <= size.height - 43.9);
      }
      assert.strictEqual((svg.match(/<circle class="root c\d"/g) ?? []).length, total);
      // The case numbers beside the roots, with several cases only (T2912: those with room).
      const numbers = [...svg.matchAll(/class="number" x="([^"]+)" y="([^"]+)">(\d+)</g)].map((m) =>
        m.slice(1).map(Number),
      );
      assert.ok(cases.length > 1 ? numbers.length > 7 : numbers.length === 0);
      for (const [x, y, n] of numbers) {
        const beside = points.filter(
          (p) =>
            [p.x + 6, p.x - 13].some((v) => Math.abs(v - x) < 0.01) &&
            [p.y - 6, p.y + 16].some((v) => Math.abs(v - y) < 0.01),
        );
        assert.ok(
          beside.some((p) => cases[p.case].case === n),
          `${n} at ${x}, ${y}`,
        );
      }
    }
  });
}

test("T2845: other axes leave out the roots past them", async () => {
  const { view, cases } = await drawing("bd");
  const size = { width: 900, height: 700 };
  const axes = { x: { min: -4, max: 0, step: 1 }, y: { min: 0, max: 2, step: 0.5 } };
  const { points } = view.rootsSvg(cases, size, axes) as Drawn;
  const inside = cases.flatMap((c) => c.roots.filter((r) => r.re >= -4 && r.re <= 0 && r.im <= 2));
  assert.ok(inside.length > 0 && inside.length < 35);
  assert.strictEqual(points.length, inside.length);
});

test("T2902: lines from the compared run's roots", async () => {
  const { view, cases } = await drawing("bd");
  const size = { width: 900, height: 700 };
  const plain = view.rootsSvg(cases, size) as Drawn;
  assert.ok(!plain.svg.includes("moved"));
  // Case 2's roots from case 1's, then (T2916) one past the axes at either end, cut there, and one all past them.
  const at = (k: number, root: number): [number, number] => [cases[k].roots[root].re, cases[k].roots[root].im];
  const moves = [0, 1, 2].map((r) => ({ now: at(1, r), from: at(0, r) }));
  const past = [
    { now: at(1, 0), from: [1e6, 0] },
    { now: [0, 1e6], from: at(0, 0) },
    { now: [1e6, 1e6], from: [1e6, 0] },
  ];
  const drawn = view.rootsSvg(cases, size, undefined, { moved: { case: 2, moves: [...moves, ...past] } }) as Drawn;
  assert.deepStrictEqual(drawn.points, plain.points, "the plot's own roots are where they were");
  const place = (k: number, root: number) => {
    const p = plain.points.find((q) => q.case === k && q.root === root);
    assert.ok(p);
    return [p.x, p.y].map((v) => v.toFixed(2));
  };
  const lines = [...drawn.svg.matchAll(/<path class="moved c1" d="M (\S+) (\S+) L (\S+) (\S+)"\/>/g)];
  const ends = [...drawn.svg.matchAll(/<circle class="moved c1" cx="(\S+)" cy="(\S+)" r="2.5"\/>/g)];
  assert.deepStrictEqual(
    lines.slice(0, 3).map((m) => m.slice(1)),
    [0, 1, 2].map((r) => [...place(0, r), ...place(1, r)]),
  );
  assert.strictEqual(lines.length, 5);
  const { box } = (drawn as Drawn & { area: { box: { right: number; top: number } } }).area;
  const [right, up] = lines.slice(3).map((m) => m.slice(1).map(Number));
  assert.ok(Math.abs(right[0] - box.right) < 0.01 && Math.abs(up[3] - box.top) < 0.01, `${right} ${up}`);
  assert.deepStrictEqual([right.slice(2), up.slice(0, 2)], [place(1, 0).map(Number), place(0, 0).map(Number)]);
  assert.deepStrictEqual(
    ends.map((m) => m.slice(1)),
    [0, 1, 2, 0].map((r) => place(0, r)),
    "a small circle at each start on the plot",
  );
  assert.ok(drawn.svg.lastIndexOf('class="moved') < drawn.svg.indexOf('<circle class="root'), "under the roots");
  const file = view.rootsFile(cases, size, undefined, { moved: { case: 2, moves } }, "h") as string;
  assert.ok(file.includes(".moved { fill: none; stroke-width: 1; }"));
  assert.strictEqual(file.match(/<path class="moved/g)?.length, 3);
});

test("T2916: a line's part inside the axes", async () => {
  const { cutLine } = await media("plot-zoom.js");
  const axes = { x: { min: -2, max: 2 }, y: { min: 0, max: 1 } };
  const cut = (a: number[], b: number[]) => cutLine(a, b, axes);
  // Inside: the ends as they are.
  const [a, b] = [
    [0.1, 0.2],
    [-1.7, 0.9],
  ];
  assert.deepStrictEqual(cut(a, b), [a, b]);
  // Through both sides, either way; from inside out; along an edge; a point.
  assert.deepStrictEqual(cut([-4, 0], [4, 1]), [
    [-2, 0.25],
    [2, 0.75],
  ]);
  assert.deepStrictEqual(cut([4, 1], [-4, 0]), [
    [2, 0.75],
    [-2, 0.25],
  ]);
  assert.deepStrictEqual(cut([0, 0.5], [0, 8.5]), [
    [0, 0.5],
    [0, 1],
  ]);
  assert.deepStrictEqual(cut([-8, 1], [1, 1]), [
    [-2, 1],
    [1, 1],
  ]);
  assert.deepStrictEqual(cut(a, a), [a, a]);
  // Past them: beside, over a corner, and a point.
  assert.strictEqual(cut([-3, 0], [-3, 1]), null);
  assert.strictEqual(cut([-4, 0.5], [0, 4]), null);
  assert.strictEqual(cut([3, 0.5], [4, 0.5]), null);
  assert.strictEqual(cut([3, 3], [3, 3]), null);
});

test("T2845: the parameters' and the hover box's text", async () => {
  const { view } = await drawing("plane");
  assert.deepStrictEqual([0, 18.7266123, 0.017, 1234.56, -2.1e-6, null].map(view.parameterText), [
    "0",
    "18.73",
    "0.017",
    "1235",
    "-0.0000021",
    "-",
  ]);
  assert.deepStrictEqual(
    view.rootLines(2, {
      name: "dutch_roll",
      re: -1.5091234,
      im: 3.1971234,
      natural_frequency: 3.5354,
      damping_ratio: 0.42686,
      period: 1.9653,
      time_to_half: 0.4593,
      time_to_double: null,
    }),
    [
      "Case 2, Dutch roll",
      "sigma -1.5091 1/s, omega 3.1971 rad/s (0.50884 cycles/s)",
      "natural frequency 3.5354 rad/s",
      "damping ratio 0.42686",
      "period 1.9653 s",
      "time to half 0.4593 s",
    ],
  );
  assert.deepStrictEqual(view.rootLines(1, { re: 0, im: -0 }), ["Case 1, mode", "sigma 0 1/s, omega 0 rad/s"]);
  // T3372: two real roots as one motion, unless one of them grows.
  const half = { name: "dutch_roll", re: -2, im: 0, pair_frequency: 4, pair_damping_ratio: 1.25 };
  assert.deepStrictEqual(view.rootLines(1, half), [
    "Case 1, Dutch roll",
    "sigma -2 1/s, omega 0 rad/s",
    "its two real roots as one motion: 4 rad/s, damping ratio 1.25",
  ]);
  for (const [w, zeta] of [
    ["NaN", "NaN"],
    [0, "Infinity"],
    [0, "NaN"],
  ]) {
    assert.strictEqual(view.rootLines(1, { ...half, pair_frequency: w, pair_damping_ratio: zeta }).length, 2);
  }
  // T2867: what tells the case from others of its title.
  assert.strictEqual(view.rootLines(2, { name: "spiral", re: 0, im: 0 }, "beta 5")[0], "Case 2 (beta 5), spiral");
});

test("T2846: a file's roots are plus signs, the selected root has a larger one, and the SVG file has the table", async () => {
  const { view, cases } = await drawing("bd");
  const size = { width: 900, height: 700 };
  const plain = view.rootsSvg(cases, size) as Drawn;
  assert.ok(!/class="(root over|selected)/.test(plain.svg));
  const first = cases[0].roots[0];
  const overlay = [
    { case: 3, re: first.re, im: first.im },
    { case: 3, re: first.re, im: -1 },
    { case: 9, re: 1e6, im: 0 },
  ];
  const drawn = view.rootsSvg(cases, size, undefined, { overlay, selected: { case: 1, root: 2 } });
  assert.deepStrictEqual(drawn.points, plain.points);
  assert.strictEqual(drawn.outside, 1, "the one far right; the lower one of a pair isn't drawn");
  const middle = (cls: string) =>
    [...drawn.svg.matchAll(new RegExp(`<path class="${cls}" d="M (\\S+) (\\S+) h (\\S+)`, "g"))].map((m) => [
      Number(m[1]) + Number(m[3]) / 2,
      Number(m[2]),
    ]);
  const near = (a: number[][], p: { x: number; y: number }) => {
    assert.strictEqual(a.length, 1);
    assert.ok(Math.abs(a[0][0] - p.x) < 0.02 && Math.abs(a[0][1] - p.y) < 0.02, `${a} for ${p.x} ${p.y}`);
  };
  near(middle("root over c2"), plain.points[0]);
  near(middle("selected"), plain.points.find((p) => p.case === 1 && p.root === 2) as { x: number; y: number });

  const svg = view.rootsFile(cases, size, undefined, { overlay }, "bd.avl, every run case", {
    magenta: "#aa00aa",
  }) as string;
  assert.ok(svg.includes(">bd.avl, every run case</text>") && svg.includes(">R turn</text>"));
  assert.ok(svg.includes(".c7 { stroke: #aa00aa; }") && svg.includes(".c0 { stroke: "));
  assert.ok(!svg.includes("var(") && !svg.includes("undefined"));
  for (let k = 1; k <= 7; k++) {
    assert.ok(svg.includes(`>${k}:</text>`));
  }
  assert.strictEqual((svg.match(/<circle class="root /g) ?? []).length, plain.points.length);
  // T2867: bd's cases have titles of their own; what tells a case apart stands after its numbers.
  const texts = (s: string) => (s.match(/<text /g) ?? []).length;
  const named = view.rootsFile(
    cases.map((c, k) => ({ ...c, apart: k === 1 ? "beta <5>" : "" })),
    size,
    undefined,
    { overlay },
    "bd.avl, every run case",
  ) as string;
  assert.ok(named.includes(">beta &lt;5&gt;</text>"));
  assert.strictEqual(texts(named), texts(svg) + 1);
  const open = (svg.match(/<(svg|g|text|style|clipPath)\b/g) ?? []).length;
  assert.strictEqual((svg.match(/<\/(svg|g|text|style|clipPath)>/g) ?? []).length, open);
});

test("T2912: the case numbers lie on no other number and on no other root", async () => {
  const { view, cases } = await drawing("bd");
  type Edges = { left: number; right: number; bottom: number };
  type Drawing = { svg: string; points: { x: number; y: number }[]; area: { box: Edges } };
  const boxes = ({ svg }: Drawing) =>
    [...svg.matchAll(/class="number" x="([-\d.]+)" y="([-\d.]+)">(\d+)</g)].map((m) => ({
      left: Number(m[1]),
      right: Number(m[1]) + 7 * m[3].length,
      top: Number(m[2]) - 10,
      bottom: Number(m[2]),
    }));
  const check = (d: Drawing) => {
    const b = boxes(d);
    b.forEach((p, k) => {
      for (const q of b.slice(k + 1)) {
        const over = Math.min(p.right, q.right) - Math.max(p.left, q.left);
        const under = Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top);
        assert.ok(over < 0.02 || under < 0.02, JSON.stringify([p, q]));
      }
      // In the plot, off its axes' labels.
      const { box } = d.area;
      assert.ok(p.left >= box.left && p.right <= box.right && p.bottom <= box.bottom && p.top >= 0);
      // Beside one root, and over none.
      const near = (r: number) =>
        d.points.filter(
          (c) =>
            c.x > p.left - r + 0.02 && c.x < p.right + r - 0.02 && c.y > p.top - r + 0.02 && c.y < p.bottom + r - 0.02,
        ).length;
      assert.strictEqual(near(4), 0, JSON.stringify(p));
      assert.ok(near(6.05) >= 1, JSON.stringify(p));
    });
    return b.length;
  };
  const counts = [250, 400, 600, 900].map((width) => {
    const d: Drawing = view.rootsSvg(cases, { width, height: 600 });
    assert.strictEqual(d.points.length, [...d.svg.matchAll(/class="root /g)].length, "every root has its circle");
    assert.strictEqual(d.points.length, 35);
    return check(d);
  });
  // The more room, the more of the 35.
  assert.deepStrictEqual(counts, [12, 17, 19, 23]);
  // A zoom on the crowd by the origin brings its numbers back.
  const axes = { x: { min: -3, max: 1, step: 0.5 }, y: { min: 0, max: 4, step: 0.5 } };
  const near: Drawing = view.rootsSvg(cases, { width: 600, height: 600 }, axes);
  const within = (d: Drawing) => check(d) / d.points.length;
  assert.ok(within(near) > within(view.rootsSvg(cases, { width: 250, height: 600 })));
});

test("T3672: a narrow picture has a larger plot, without the axis in cycles", async () => {
  type Plot = { svg: string; points: unknown[]; area: { box: Record<"left" | "right" | "top" | "bottom", number> } };
  for (const sample of ["plane", "bd"]) {
    const { view, cases } = await drawing(sample);
    const at = (width: number) => view.rootsSvg(cases, { width, height: 700 }) as Plot;
    const plot = (width: number) => {
      const { left, right, top, bottom } = at(width).area.box;
      return [right - left, bottom - top];
    };
    // The whole picture's width but for the margins, in one scale.
    const [narrow, wide] = [plot(399), plot(400)];
    assert.ok(Math.abs(narrow[0] - (399 - 78)) < 1e-9 && Math.abs(wide[0] - (400 - 124)) < 1e-9);
    assert.ok(Math.abs(narrow[1] / narrow[0] - wide[1] / wide[0]) < 1e-12);
    // At 296 pixels, a panel of 320, it was 172 wide.
    assert.ok(Math.abs(plot(296)[0] - 218) < 1e-9);
    const cycles = (width: number) => ticks(at(width).svg, "").length > 0 || at(width).svg.includes("cycles");
    assert.deepStrictEqual([296, 399, 400, 900].map(cycles), [false, false, true, true]);
    assert.strictEqual(at(296).points.length, at(900).points.length);
  }
});

interface Curves {
  readonly name: string;
  readonly from: number;
  readonly to: number;
  readonly lines: { re: number; im: number }[][];
  readonly dots: {
    re: number;
    im: number;
    value: number;
    name: string | null;
    level: number | null;
    row: number;
    last: boolean;
  }[];
}

/** The curves of a sweep of bd's first run case (tests/data/plots/bd/locus-KIND.json), and its object. */
async function curvesOf(kind: string) {
  const { sweepCurves } = await media("roots.js");
  const result = JSON.parse(fs.readFileSync(path.join(PLOTS, "bd", `locus-${kind}.json`), "utf8"));
  return { result, curves: sweepCurves(result) as Curves };
}

test("T3285: the curves of a sweep are the series' roots, and pass through the case's own", async () => {
  const { cases } = await drawing("bd");
  const { result, curves } = await curvesOf("speed");
  assert.deepStrictEqual([curves.name, curves.from, curves.to], ["velocity", 2.82403, 8.47209]);
  // Eight modes: three pairs and two real roots, one line each.
  assert.deepStrictEqual(
    curves.lines.map((l) => l.length),
    [21, 21, 21, 21, 21],
  );
  assert.strictEqual(curves.dots.length, 5 * 21);
  const { velocity } = result.series as Record<string, number[]>;
  for (const [k, value] of velocity.entries()) {
    const row = curves.dots.filter((d) => d.value === value);
    const want = [1, 2, 3, 4, 5, 6, 7, 8]
      .map((m) => ({ re: result.series[`re${m}`][k], im: result.series[`im${m}`][k] }))
      .filter((r) => r.im >= 0);
    assert.deepStrictEqual(
      row.map(({ re, im }) => ({ re, im })),
      want,
    );
    assert.ok(row.every((d) => d.last === (k === 20)));
  }
  // The middle speed is the run case's own: a dot at each of its roots.
  const middle = curves.dots.filter((d) => d.value === velocity[10]);
  for (const r of cases[0].roots) {
    const dot = middle.find((d) => Math.hypot(d.re - r.re, d.im - r.im) < 1e-6);
    assert.ok(dot, `${r.re} ${r.im}`);
    // T3289: by its mode's name too.
    assert.strictEqual(dot.name, r.name);
  }
  assert.deepStrictEqual([...new Set(middle.map((d) => d.name))].sort(), [
    "dutch_roll",
    "phugoid",
    "roll",
    "short_period",
    "spiral",
  ]);
});

test("T3285: a pair that meets the axis, or a root that isn't there, breaks a curve", async () => {
  const { sweepCurves } = await media("roots.js");
  const series = {
    gain: [0, 1, 2, 3, 4],
    re1: [-1, -1, -0.5, -0.4, -0.3],
    im1: [2, 1, 0, 0, 0],
    re2: [-1, -1, -1.5, -1.6, -1.7],
    im2: [-2, -1, 0, 0, 0],
    re3: [-9, -8, null, -6, null],
    im3: [0, 0, null, 0, null],
    re4: [-3, -3, -3, -3, -3],
    im4: [0, 0, 1, 1, 0],
    re5: [-3.5, -3.5, -3, -3, -4],
    im5: [0, 0, -1, -1, 0],
  };
  const result = {
    case: 2,
    parameter: "gain",
    columns: Object.keys(series),
    series,
    loop: { control: "e", state: "q" },
  };
  const curves = sweepCurves(result) as Curves;
  const text = curves.lines.map((l) => l.map((p) => `${p.re},${p.im}`).join(" "));
  assert.deepStrictEqual(text, [
    "-1,2 -1,1 -0.5,0 -0.4,0 -0.3,0",
    // From where the pair was above the axis to the other real root.
    "-1,1 -1.5,0 -1.6,0 -1.7,0",
    "-9,0 -8,0",
    "-3,0 -3,0 -3,1 -3,1 -3,0",
    // Two real roots that become a pair, and one again.
    "-3.5,0 -3.5,0 -3,1",
    "-3,1 -4,0",
  ]);
  assert.strictEqual(curves.name, "gain of e on q");
  // Above or on the axis only; the last row's are marked.
  assert.strictEqual(curves.dots.length, 5 + 3 + 3 + 5 + 3);
  assert.deepStrictEqual(
    curves.dots.filter((d) => d.last).map((d) => d.re),
    [-0.3, -1.7, -3, -4],
  );
  for (const none of [null, undefined, {}, { columns: ["gain"] }, { columns: [], series: {} }]) {
    assert.strictEqual(sweepCurves(none), null);
  }
  // As the pitch damper's pair of bd does.
  const { curves: damper } = await curvesOf("gain");
  assert.strictEqual(damper.name, "gain of elevator on q_deg");
  assert.ok(damper.lines.length > 5, `${damper.lines.length} lines`);
});

test("T3285: the curves are drawn where their roots are, cut at the edge, in the saved file too", async () => {
  const { view, cases } = await drawing("bd");
  const { rootAxes } = await media("roots.js");
  const { result, curves } = await curvesOf("speed");
  const size = { width: 900, height: 700 };
  const plain = view.rootsSvg(cases, size) as Drawn;
  assert.deepStrictEqual((plain as Drawn & { dots: unknown[] }).dots, []);
  const axes = rootAxes([...cases, { roots: curves.dots }]);
  const drawn = view.rootsSvg(cases, size, axes, { curves }) as Drawn & {
    dots: { x: number; y: number; dot: number }[];
  };
  const lines = [...drawn.svg.matchAll(/<path class="curve c0" d="([^"]+)"/g)].map((m) => m[1]);
  assert.deepStrictEqual(
    lines.map((d) => (d.match(/ L /g) ?? []).length),
    [20, 20, 20, 20, 20],
  );
  assert.strictEqual(drawn.dots.length, curves.dots.length);
  // The same scale as the case's own roots: the middle row's dots are on them.
  for (const [k, r] of cases[0].roots.entries()) {
    const p = drawn.points.find((q) => q.case === 0 && q.root === k);
    assert.ok(p);
    const on = drawn.dots.filter((d) => Math.hypot(d.x - p.x, d.y - p.y) < 1e-3);
    assert.ok(on.length > 0, `${r.re}`);
  }
  // Every line starts at its first dot, and the last row has the large dots.
  for (const [k, d] of lines.entries()) {
    const at = drawn.dots[21 * k];
    assert.ok(d.startsWith(`M ${at.x.toFixed(2)} ${at.y.toFixed(2)} L `), d.slice(0, 40));
  }
  const radii = [...drawn.svg.matchAll(/<circle class="curve c0" [^>]*r="(\d)"/g)].map((m) => m[1]);
  assert.deepStrictEqual([radii.filter((r) => r === "3").length, radii.length], [5, 105]);
  // Axes that hold a part of them.
  const cut = view.rootsSvg(
    cases,
    size,
    { x: { min: -3, max: 1, step: 0.5 }, y: { min: 0, max: 4, step: 0.5 } },
    { curves },
  );
  assert.ok(cut.dots.length > 0 && cut.dots.length < 105);
  const box = cut.area.box;
  for (const [, d] of cut.svg.matchAll(/<path class="curve c0" d="([^"]+)"/g)) {
    for (const [, x, y] of d.matchAll(/[ML] ([-\d.]+) ([-\d.]+)/g)) {
      assert.ok(Number(x) >= box.left - 0.01 && Number(x) <= box.right + 0.01, x);
      assert.ok(Number(y) >= box.top - 0.01 && Number(y) <= box.bottom + 0.05, y);
    }
  }
  // The heading and a dot's words.
  assert.strictEqual(view.curveText(null), "");
  assert.strictEqual(
    view.curveText(curves),
    ". Curves: case 1, velocity from 2.824 to 8.4721 (large dots). The phugoid turns stable at 3.6254",
  );
  // T3166: with section polars, what state the speeds are at.
  const { sweepCurves } = await media("roots.js");
  const said = (more: object) =>
    (view.curveText(sweepCurves({ ...result, crossings: undefined, ...more })) as string).replace(/^.*dots\)/, "");
  assert.deepStrictEqual(
    [{}, { polars: "a.polars" }, { polars: "a.polars", trims: [{}] }, { polars: "a.polars", parameter: "mass" }].map(
      said,
    ),
    ["", ", at the run case's trim", ", trimmed at each speed", ""],
  );
  const lineOf = (p: object) => view.curveLines({ case: 3, name: "mass" }, p);
  assert.deepStrictEqual(lineOf({ re: -3, im: 4, value: 1.5 }), [
    "Case 3, mass 1.5",
    "sigma -3 1/s, omega 4 rad/s (0.63662 cycles/s)",
    "natural frequency 5 rad/s",
    "damping ratio 0.6",
  ]);
  // T3289: with the mode's name, when the server gives it.
  assert.deepStrictEqual(
    ["dutch_roll", "spiral", null].map((name) => lineOf({ re: -3, im: 0, value: 1.5, name })[0]),
    ["Case 3, mass 1.5: Dutch roll", "Case 3, mass 1.5: spiral", "Case 3, mass 1.5"],
  );
  assert.deepStrictEqual(lineOf({ re: -3, im: 0, value: 1.5 }), ["Case 3, mass 1.5", "sigma -3 1/s, omega 0 rad/s"]);
  // T3372: a Dutch roll or short period of two real roots, by hand: sqrt(2 * 8) and 10 / 8.
  const halves = (name: string, a: number, b: number, im = 0) => {
    const dots = [
      { re: a, im, value: 1.5, name },
      { re: -7, im: 0, value: 1.5, name: "roll" },
      { re: b, im, value: 1.5, name },
      { re: -9, im: 0, value: 2, name },
    ];
    return dots.map((p) => view.curveLines({ case: 3, name: "mass", dots }, p).slice(2) as string[]);
  };
  const motion = ["its two real roots as one motion: 4 rad/s, damping ratio 1.25"];
  assert.deepStrictEqual(halves("dutch_roll", -2, -8), [motion, [], motion, []]);
  assert.deepStrictEqual(halves("short_period", -8, -2), [motion, [], motion, []]);
  for (const none of [halves("phugoid", -2, -8), halves("dutch_roll", -2, 8), halves("dutch_roll", 0, -8)]) {
    assert.deepStrictEqual(none, [[], [], [], []]);
  }
  assert.ok(
    !halves("dutch_roll", -2, -2, 3)
      .flat()
      .some((l) => l.includes("one motion")),
  );
  const file = view.rootsFile(cases, size, axes, { curves }, "bd") as string;
  assert.ok(file.includes(".curve { fill: none; stroke-width: 1.5; }"));
  assert.strictEqual(file.match(/<path class="curve c0"/g)?.length, 5);
});

interface Lower {
  readonly name: string;
  readonly lines: { value: number; y: number; dot: number; name: string | null }[][];
  readonly x: Axis;
  readonly y: Axis;
}
interface Axis {
  readonly min: number;
  readonly max: number;
  readonly step: number;
}

test("T3290: a sweep's damping, frequency and sigma against its value", async () => {
  const { LOWER, lowerCurves, sweepCurves } = await media("roots.js");
  assert.deepStrictEqual(
    (LOWER as [string][]).map(([key]) => key),
    ["damping", "frequency", "sigma"],
  );
  const { curves } = await curvesOf("speed");
  // Each number of every dot is its root's own, against its own speed.
  const numbers: Record<string, (p: { re: number; im: number }) => number> = {
    damping: (p) => -p.re / Math.sqrt(p.re ** 2 + p.im ** 2),
    frequency: (p) => Math.sqrt(p.re ** 2 + p.im ** 2),
    sigma: (p) => p.re,
  };
  for (const [key, modes] of [
    ["damping", ["dutch_roll", "phugoid", "short_period"]],
    ["frequency", ["dutch_roll", "phugoid", "short_period"]],
    ["sigma", ["dutch_roll", "phugoid", "roll", "short_period", "spiral"]],
  ] as const) {
    const lower = lowerCurves(curves, key) as Lower;
    assert.deepStrictEqual(lower.lines.map((l) => l[0].name).sort(), modes, key);
    for (const line of lower.lines) {
      assert.strictEqual(line.length, 21);
      for (const p of line) {
        const root = curves.dots[p.dot];
        assert.strictEqual(p.value, root.value);
        assert.strictEqual(p.name, root.name);
        assert.ok(Math.abs(p.y - numbers[key](root)) <= 1e-14 * Math.abs(p.y), `${key} ${p.y}`);
        assert.ok(p.y >= lower.y.min && p.y <= lower.y.max && p.value >= lower.x.min && p.value <= lower.x.max);
      }
    }
    assert.ok(lower.y.min <= 0 && lower.y.max >= 0, key);
  }
  // A real root has no damping ratio or frequency: it breaks the line, as a missing row does.
  const series = {
    gain: [4, 3, 2, 1, 0],
    re1: [-3, -3, -2, 3, 3],
    im1: [4, 4, 0, 4, 4],
    re2: [-3, -3, -5, 3, 3],
    im2: [-4, -4, 0, -4, -4],
    re3: [-1, null, -1, -1, 0],
    im3: [0, null, 0, 0, 0],
  };
  const made = sweepCurves({ case: 1, parameter: "gain", columns: Object.keys(series), series }) as Curves;
  const text = (key: string) => (lowerCurves(made, key) as Lower).lines.map((l) => l.map((p) => `${p.value}:${p.y}`));
  assert.deepStrictEqual(text("damping"), [
    ["4:0.6", "3:0.6"],
    ["1:-0.6", "0:-0.6"],
  ]);
  assert.deepStrictEqual(text("frequency"), [
    ["4:5", "3:5"],
    ["1:5", "0:5"],
  ]);
  assert.deepStrictEqual(text("sigma"), [
    ["4:-3", "3:-3", "2:-2", "1:3", "0:3"],
    ["2:-5"],
    ["4:-1"],
    ["2:-1", "1:-1", "0:0"],
  ]);
  // T3374: a mode of two real roots goes on as one motion, in the column that
  // holds its oscillation: 5, then sqrt(4 * 9) = 6 and sqrt(2 * 18) = 6, and no
  // more where one root grows. A phugoid's line ends, as a mode without a name's.
  const split = {
    gain: [1, 2, 3, 4],
    re1: [-3, -4, -2, 1],
    im1: [-4, 0, 0, 0],
    re2: [-3, -9, -18, -30],
    im2: [4, 0, 0, 0],
    re3: [-5, -5, -5, -5],
    im3: [0, 0, 0, 0],
  };
  const linesOf = (key: string, name: string | null, columns: Record<string, number[]> = split) => {
    const names = [name, name, "roll"].map((n) => [1, 2, 3, 4].map(() => n));
    const all = sweepCurves({ case: 1, parameter: "gain", columns: Object.keys(columns), series: columns, names });
    return (lowerCurves(all, key) as Lower).lines.map((l) => l.map((p) => [p.value, p.y, all.dots[p.dot].mode]));
  };
  for (const name of ["dutch_roll", "short_period"]) {
    assert.deepStrictEqual(linesOf("frequency", name), [
      [
        [1, 5, 2],
        [2, 6, 2],
        [3, 6, 2],
      ],
    ]);
    assert.deepStrictEqual(linesOf("damping", name), [
      [
        [1, 0.6, 2],
        [2, 13 / 12, 2],
        [3, 20 / 12, 2],
      ],
    ]);
    // Never an oscillation: one line, of the first of the two.
    const real = { ...split, re1: [-1, -4, -2, 1], im1: [0, 0, 0, 0], re2: [-4, -9, -18, -30], im2: [0, 0, 0, 0] };
    assert.deepStrictEqual(linesOf("frequency", name, real), [
      [
        [1, 2, 1],
        [2, 6, 1],
        [3, 6, 1],
      ],
    ]);
  }
  for (const name of ["phugoid", null]) {
    assert.deepStrictEqual(linesOf("frequency", name), [[[1, 5, 2]]]);
  }
  assert.strictEqual(linesOf("sigma", "dutch_roll").length, 3);
  // One value only, and no oscillation at all: axes with room.
  const one = { gain: [2], re1: [0], im1: [0] };
  const { lines, x, y } = lowerCurves(
    sweepCurves({ case: 1, parameter: "gain", columns: Object.keys(one), series: one }),
    "damping",
  ) as Lower;
  assert.deepStrictEqual([lines, x.min < 2 && x.max > 2, y.min < 0 && y.max > 0], [[], true, true]);
});

test("T3293: a sweep's curves as a table, which reads back to the roots", async () => {
  const { sweepCurves } = await media("roots.js");
  const { curvesCsv } = await media("roots-view.js");
  for (const kind of ["speed", "gain"]) {
    const { result, curves } = await curvesOf(kind);
    const lines = (curvesCsv(curves) as string).split("\r\n");
    assert.strictEqual(lines.pop(), "");
    const [head, ...rows] = lines.map((l) => l.split(","));
    assert.deepStrictEqual(head, [
      curves.name,
      "mode",
      "sigma (1/s)",
      "omega (rad/s)",
      "natural frequency (rad/s)",
      "damping ratio",
    ]);
    // Every root of the program's own table on or above the axis is a row, in the values' order.
    const { columns, series } = result as { columns: string[]; series: Record<string, number[]> };
    const wanted = series[columns[0]].flatMap((value, row) =>
      Array.from({ length: 8 }, (_, k) => [value, series[`re${k + 1}`][row], series[`im${k + 1}`][row]]).filter(
        ([, , im]) => im >= -1e-4,
      ),
    );
    assert.strictEqual(rows.length, curves.dots.length);
    assert.deepStrictEqual(
      rows.map((r) => [r[0], r[2], r[3]].map(Number)),
      wanted.map(([value, re, im]) => [value, re, Math.max(im, 0)]),
    );
    assert.ok(rows.every((r) => /^(short period|Dutch roll|phugoid|roll|spiral|mode)$/.test(r[1])));
    for (const [, , re, im, frequency, damping] of rows) {
      if (Number(im) <= 1e-4) {
        assert.deepStrictEqual([frequency, damping], ["", ""]);
      } else {
        assert.ok(
          Math.abs(Number(frequency) ** 2 - Number(re) ** 2 - Number(im) ** 2) < 1e-12 * Number(frequency) ** 2,
        );
        assert.ok(Math.abs(Number(damping) * Number(frequency) + Number(re)) < 1e-12 * Number(frequency));
      }
    }
  }
  // A name with a comma and quotes, one without a name, round-off below the axis, and a missing row.
  const series = { x: [1, 2], re1: [-3, null], im1: [4, null], re2: [-1, 0.5], im2: [-1e-9, 0] };
  const loop = { control: 'flap,"in"', state: "q" };
  const made = sweepCurves({ case: 1, parameter: "gain", loop, columns: Object.keys(series), series });
  assert.deepStrictEqual((curvesCsv(made) as string).split("\r\n").slice(0, -1), [
    '"gain of flap,""in"" on q",mode,sigma (1/s),omega (rad/s),natural frequency (rad/s),damping ratio',
    "1,mode,-3,4,5,0.6",
    "1,mode,-1,0,,",
    "2,mode,0.5,0,,",
  ]);
});

test("T3290: the plot under the roots, where its curves cross zero, in the saved file too", async () => {
  const { view, cases } = await drawing("bd");
  const { rootAxes, lowerCurves } = await media("roots.js");
  const { curves } = await curvesOf("speed");
  const size = { width: 900, height: 400 };
  const axes = rootAxes([...cases, { roots: curves.dots }]);
  type Both = Drawn & { dots: { x: number; y: number; dot: number; low?: boolean }[]; height: number; area: object };
  const plain = view.rootsSvg(cases, size, axes, { curves }) as Both;
  const drawn = view.rootsSvg(cases, size, axes, { curves, lower: "damping" }) as Both;
  // The roots stay where they are, and the page grows by the new plot.
  assert.deepStrictEqual(drawn.points, plain.points);
  assert.deepStrictEqual(drawn.area, plain.area);
  assert.ok(drawn.height > plain.height + 180);
  assert.deepStrictEqual(
    drawn.dots.filter((d) => d.low !== true),
    plain.dots,
  );
  const low = drawn.dots.filter((d) => d.low);
  assert.strictEqual(low.length, 3 * 21);
  assert.ok(low.every((d) => d.y > plain.height && d.y < drawn.height && d.x >= 60 && d.x <= 836));
  // The phugoid of bd grows at low speed: its line meets zero where the two speeds about it say.
  const { lines, x } = lowerCurves(curves, "damping") as Lower;
  const phugoid = lines.findIndex((l) => l[0].name === "phugoid");
  const k = lines[phugoid].findIndex((p) => p.y > 0);
  assert.ok(k > 0);
  const [a, b] = [lines[phugoid][k - 1], lines[phugoid][k]];
  const speed = a.value + (a.y / (a.y - b.y)) * (b.value - a.value);
  const zero = Number(/<path class="axis zero" d="M 60 ([\d.]+) H 836"/.exec(drawn.svg)?.[1]);
  const paths = [...drawn.svg.matchAll(/<path class="curve lower c0" d="M ([^"]+)"/g)].map((m) =>
    m[1].split(" L ").map((q) => q.split(" ").map(Number)),
  );
  assert.strictEqual(paths.length, 3);
  const [p, q] = [paths[phugoid][k - 1], paths[phugoid][k]];
  assert.ok(p[1] > zero && q[1] < zero);
  const across = p[0] + ((p[1] - zero) / (p[1] - q[1])) * (q[0] - p[0]);
  assert.ok(Math.abs(across - (60 + ((speed - x.min) / (x.max - x.min)) * 776)) < 0.2, `${across}`);
  // Each line's mode by name, over the plot's own names.
  for (const name of ["short period", "Dutch roll", "phugoid", "damping ratio", "velocity"]) {
    assert.strictEqual(drawn.svg.match(new RegExp(`<text class="name"[^>]*>${name}</text>`, "g"))?.length, 1, name);
  }
  const file = view.rootsFile(cases, size, axes, { curves, lower: "damping" }, "bd") as string;
  assert.strictEqual(file.match(/<path class="curve c0"/g)?.length, 5);
  assert.strictEqual(file.match(/<path class="curve lower c0"/g)?.length, 3);
  assert.ok(Number(/ height="(\d+)"/.exec(file)?.[1]) > drawn.height);
  // Without a sweep there is nothing to draw under the roots.
  assert.strictEqual(
    (view.rootsSvg(cases, size, axes, { lower: "sigma" }) as Both).svg,
    view.rootsSvg(cases, size, axes).svg,
  );
});

test("T3294: a ring where a mode turns unstable or stable, and the heading's words", async () => {
  const { view, cases } = await drawing("bd");
  const { rootAxes, lowerCurves, sweepCurves } = await media("roots.js");
  const { result, curves } = await curvesOf("speed");
  const [found] = result.crossings;
  assert.deepStrictEqual([result.crossings.length, found.name, found.turns], [1, "phugoid", "stable"]);
  const size = { width: 900, height: 400 };
  const axes = rootAxes([...cases, { roots: curves.dots }]);
  const rings = (lower: string, of = curves) => {
    const { svg } = view.rootsSvg(cases, size, axes, { curves: of, lower }) as Drawn;
    const all = svg.matchAll(/<circle class="crossing c0" cx="([\d.]+)" cy="([\d.]+)" r="6"/g);
    return [...all].map((m) => [Number(m[1]), Number(m[2])]);
  };
  // On the roots: at sigma 0 and its frequency, between the two dots of its curve about it.
  const { area } = view.rootsSvg(cases, size, axes, { curves }) as { area: { box: Record<string, number> } };
  const { box } = area;
  const place = (axis: Axis, from: number, to: number, v: number) =>
    from + ((v - axis.min) / (axis.max - axis.min)) * (to - from);
  const [[x, y], ...others] = rings("");
  assert.deepStrictEqual(others, []);
  assert.ok(Math.abs(x - place(axes.x, box.left, box.right, 0)) < 0.01);
  assert.ok(Math.abs(y - place(axes.y, box.bottom, box.top, found.frequency)) < 0.01);
  // Under them: at its speed, on zero, or on its frequency.
  for (const [key, want] of [
    ["damping", 0],
    ["frequency", found.frequency],
    ["sigma", 0],
  ] as const) {
    const lower = lowerCurves(curves, key) as Lower & { marks: { value: number; y: number }[] };
    assert.deepStrictEqual(lower.marks, [{ value: found.value, y: want }], key);
    const [first, second, ...more] = rings(key);
    assert.deepStrictEqual([first, more], [[x, y], []], key);
    assert.ok(Math.abs(second[0] - place(lower.x, 60, 836, found.value)) < 0.01, key);
    const line = lower.lines.find((l) => l[0].name === "phugoid") ?? [];
    const k = line.findIndex((p) => p.value > found.value);
    const [a, b] = [line[k - 1].y, line[k].y];
    assert.ok(Math.min(a, b) <= want && want <= Math.max(a, b), `${key}: ${want} between ${a} and ${b}`);
  }
  // A real root's crossing has no damping ratio or frequency, but a sigma.
  const crossings = [
    { value: 3, name: "spiral", frequency: 0, turns: "unstable" },
    { value: 5, name: "dutch_roll", frequency: 2, turns: "stable" },
    { value: 6, name: null, frequency: 0, turns: "stable" },
  ];
  const made = sweepCurves({ ...result, crossings });
  assert.deepStrictEqual(
    ["damping", "frequency", "sigma"].map((key) => rings(key, made).length),
    [3 + 1, 3 + 1, 3 + 3],
  );
  assert.match(
    view.curveText(made),
    /\(large dots\)\. The spiral turns unstable at 3, the Dutch roll turns stable at 5, the mode turns stable at 6$/,
  );
  assert.deepStrictEqual(rings("sigma", sweepCurves({ ...result, crossings: [] })), []);
  const file = view.rootsFile(cases, size, axes, { curves, lower: "damping" }, "bd") as string;
  assert.strictEqual(file.match(/<circle class="crossing c0"/g)?.length, 2);
  assert.ok(file.includes(".crossing, .joint { fill: none;"));
});

test("T3335: the levels of a sweep's modes: the marks of what is below Level 1, and the lines on them", async () => {
  const { view, cases } = await drawing("bd");
  const { rootAxes, sweepCurves, levelSpans, LEVELS } = await media("roots.js");
  const { LEVEL_WORDS } = await media("sweep-form.js");
  assert.deepStrictEqual(
    (LEVELS as string[][]).map(([, words]) => words),
    Object.entries(LEVEL_WORDS as Record<string, string>).map(([n, w]) => (n === "4" ? w : `level ${n} (${w})`)),
  );
  type Levelled = Curves & { dots: { level: number | null }[]; levels: object | null };
  const { result, curves } = (await curvesOf("levels")) as { result: Record<string, object>; curves: Levelled };
  assert.deepStrictEqual(curves.levels, { category: "B", class: "I" });
  // What `volar locus --speed 3:6:7 --levels B,I` prints, with the panel's numbers.
  assert.deepStrictEqual(view.levelLines(curves), [
    "MIL-F-8785C levels over velocity, category B, class I (marked: square level 2, triangle level 3, cross worse)",
    ...["roll", "short period", "Dutch roll", "spiral"].map((n) => `the ${n}: level 1 (satisfactory) from 3 to 6`),
    "the phugoid: worse than Level 3 at 3, level 3 (controllable) at 3.5, level 2 (acceptable) at 4, level 1 (satisfactory) from 4.5 to 6; it changes at 3.4497, 3.6254, 4.2897",
  ]);
  // T3339: a server of an older version gives no such values.
  const older = view.levelLines(sweepCurves({ ...result, level_changes: undefined })) as string[];
  assert.ok(older[5].endsWith(" from 4.5 to 6") && !older.some((l) => l.includes("changes")));

  // A mark on the phugoid's dots at 3, 3.5 and 4, in both plots.
  const size = { width: 900, height: 400 };
  const axes = rootAxes([...cases, { roots: curves.dots }]);
  const drawn = (of: unknown, lower = "damping") =>
    view.rootsSvg(cases, size, axes, { curves: of, lower }) as Drawn & {
      dots: { x: number; y: number; dot: number; low?: boolean }[];
    };
  const marks = (svg: string) =>
    [...svg.matchAll(/<path class="level l(\d) c0" d="M ([\d.]+) ([\d.]+) m/g)].map((m) => m.slice(1).map(Number));
  const { svg, dots } = drawn(curves);
  const wanted = [false, true].flatMap((low) =>
    [3, 3.5, 4].map((value, k) => {
      const dot = curves.dots.findIndex((d) => d.name === "phugoid" && d.value === value);
      const at = dots.find((d) => d.dot === dot && (d.low === true) === low);
      return [4 - k, Number(at?.x.toFixed(2)), Number(at?.y.toFixed(2))];
    }),
  );
  const sorted = (rows: number[][]) => rows.map((r) => r.join(" ")).sort();
  assert.deepStrictEqual(sorted(marks(svg)), sorted(wanted));
  assert.strictEqual(marks(drawn(curves, "").svg).length, 3);
  assert.strictEqual(view.curveLines(curves, curves.dots[0]).at(-1), "level 1 (satisfactory)");
  const phugoid = curves.dots.find((d) => d.name === "phugoid");
  assert.strictEqual(view.curveLines(curves, phugoid).at(-1), "worse than Level 3");
  // The saved picture has the lines above the plot and the marks' style, the table a column.
  const file = view.rootsFile(cases, size, axes, { curves }, "bd") as string;
  assert.strictEqual(marks(file).length, 3);
  assert.ok(file.includes(".level { fill: none;"));
  const y = (text: string) => Number(new RegExp(`y="(\\d+)">${text}`).exec(file)?.[1]);
  assert.strictEqual(y("MIL-F-8785C levels over velocity"), 44 + 16 * (cases.length + 1));
  assert.strictEqual(y("the phugoid: worse"), 44 + 16 * (cases.length + 6));
  const rows = (view.curvesCsv(curves) as string).split("\r\n").map((r) => r.split(","));
  assert.strictEqual(rows[0].at(-1), "level");
  assert.deepStrictEqual(
    rows.filter((r) => r[1] === "phugoid").map((r) => r.at(-1)),
    ["worse", "3", "2", "1", "1", "1", "1"],
  );
  assert.ok(rows.slice(1, -1).every((r) => r.length === 7 && (r[1] === "phugoid" || r[6] === "1")));

  // Without the levels nothing of them is there.
  const plain = sweepCurves({ ...result, levels: undefined, mode_levels: undefined });
  assert.deepStrictEqual([plain.levels, view.levelLines(plain), view.levelLines(null)], [null, [], []]);
  assert.deepStrictEqual(marks(drawn(plain).svg), []);
  assert.ok(!(view.curvesCsv(plain) as string).includes("level"));
  assert.ok(!(view.curveLines(plain, plain.dots[0]) as string[]).some((l) => /level/i.test(l)));

  // Two roots of one name count as the worse; a value without the mode, and one of another name, end a span.
  const [one, two, three] = ["one", "two", "three"];
  const series = {
    x: [1, 2, 3, 4],
    re1: [-1, -1, -1, -1],
    im1: [0, 0, 0, 0],
    re2: [-2, -2, null, -2],
    im2: [0, 0, null, 0],
  };
  const made = sweepCurves({
    ...{ case: 1, parameter: "mass", columns: Object.keys(series), series },
    levels: { category: "A", class: "IIL" },
    names: [
      ["short_period", "short_period", "roll", "short_period"],
      ["short_period", "short_period", null, "spiral"],
    ],
    mode_levels: [
      [one, three, one, three],
      [two, two, null, "worse"],
    ],
  });
  assert.deepStrictEqual(levelSpans(made), [
    [
      "short_period",
      [
        { level: 1, from: 1, to: 1 },
        { level: 2, from: 2, to: 2 },
        { level: 2, from: 4, to: 4 },
      ],
    ],
    ["roll", [{ level: 0, from: 3, to: 3 }]],
    ["spiral", [{ level: 3, from: 4, to: 4 }]],
  ]);
  assert.match(view.levelLines(made)[0], /^MIL-F-8785C levels over mass, category A, class II-L \(/);
  assert.match(view.levelLines({ ...made, levels: { category: "C", class: "III" } })[0], /, category C, class III \(/);
});

test("T3347: a washout filter's own mode has open circles, a name and no level", async () => {
  const { view, cases } = await drawing("bd");
  const { rootAxes } = await media("roots.js");
  const { result, curves } = await curvesOf("washout");
  assert.strictEqual(curves.name, "gain of rudder on r_deg (washout 2 s)");
  const its = curves.dots.map((d, k) => ({ ...d, k })).filter((d) => d.name === "filter");
  // One at each of the eleven gains, -1/2 1/s without a gain.
  assert.deepStrictEqual(
    its.map((d) => d.row),
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
  );
  assert.deepStrictEqual([its[0].re, its[0].im], [-0.5, 0]);
  assert.ok(its.every((d) => d.level === null) && curves.dots.some((d) => d.level !== null));
  assert.ok(result.names.flat().includes("spiral"));
  const axes = rootAxes([...cases, { roots: curves.dots }]);
  const drawn = view.rootsSvg(cases, { width: 900, height: 700 }, axes, { curves, lower: "sigma" }) as Drawn & {
    dots: { x: number; y: number; dot: number; low?: boolean }[];
  };
  const open = [
    ...drawn.svg.matchAll(/<circle class="curve filter (lower )?c0" cx="([^"]+)" cy="([^"]+)" r="([^"]+)"/g),
  ];
  const at = (low: boolean) =>
    drawn.dots
      .filter((d) => (d.low === true) === low && its.some((i) => i.k === d.dot))
      .map((d) => `${d.x.toFixed(2)} ${d.y.toFixed(2)}`)
      .sort();
  const where = (low: boolean) =>
    open
      .filter((m) => (m[1] !== undefined) === low)
      .map((m) => `${m[2]} ${m[3]}`)
      .sort();
  assert.strictEqual(open.length, 22);
  assert.deepStrictEqual([where(false), where(true)], [at(false), at(true)]);
  assert.ok(open.every((m) => ["2.5", "4.5"].includes(m[4])));
  assert.match(view.curveText(curves), / from 0 to -1 \(large dots; open circles: the washout filter's own mode\)/);
  assert.match(view.curveLines(curves, its[0])[0], /^Case 1, gain of rudder on r_deg \(washout 2 s\) 0: filter$/);
  assert.ok(!view.levelLines(curves).some((l: string) => l.startsWith("the filter")));
  // Without a filter there is none.
  const { curves: plain } = await curvesOf("gain");
  assert.doesNotMatch(view.curveText(plain), /open circles/);
  assert.doesNotMatch(view.rootsSvg(cases, { width: 900, height: 700 }, axes, { curves: plain }).svg, /filter/);
});

test("T3285: the range that a sweep begins with", async () => {
  const { cases } = await drawing("bd");
  const { firstRange, SWEEPS } = await media("roots.js");
  const keys = (SWEEPS as [string][]).map(([key]) => key);
  assert.deepStrictEqual(keys, ["speed", "level", "mass", "cg", "loop"]);
  assert.deepStrictEqual(
    keys.map((key) => firstRange(key, cases[0], 0.7)),
    ["2.82:8.47:21", "2.82:8.47:21", "0.46:1.38:21", "3.225:3.575:11", "-0.5:0.5:41"],
  );
  assert.strictEqual(firstRange("speed", undefined), "");
  assert.strictEqual(firstRange("mass", { parameters: cases.map(() => null) }), "");
  // T3306: a quarter of the chord about the place, which can be 0 or below.
  const at = (x: number | null) => ({ parameters: Array.from({ length: 11 }, (_, k) => (k === 8 ? x : null)) });
  assert.strictEqual(firstRange("cg", at(65.2686), 12.9689), "62:68.5:11");
  assert.strictEqual(firstRange("cg", at(0), 1000), "-250:250:11");
  assert.strictEqual(firstRange("cg", at(-2), 0.0123), "-2.0031:-1.9969:11");
  assert.strictEqual(firstRange("cg", at(null), 1), "");
  for (const cref of [undefined, null, 0, NaN]) {
    assert.strictEqual(firstRange("cg", at(1), cref), "");
  }
});

test("T3164: the curves of two modes that join into an oscillation, or that it parts into, meet on the sigma axis", async () => {
  const { sweepCurves } = await media("roots.js");
  type Point = { re: number; im: number };
  // The points of the lines between a real root and an oscillation, as [before, there, after].
  const joints = (curves: Curves) =>
    curves.lines.flatMap((line: Point[]) =>
      line.flatMap((p, k) => {
        const [before, after] = [line[k - 1], line[k + 1]];
        return before !== undefined && after !== undefined && p.im === 0 && (before.im === 0) !== (after.im === 0)
          ? [[before, p, after]]
          : [];
      }),
    );
  const { result, curves } = await curvesOf("gain");
  const { meetings } = result as { meetings: { value: number; re: number; does: string }[] };
  assert.deepStrictEqual(
    meetings.map((m) => m.does),
    ["joins", "parts", "parts"],
  );
  // Each place on two lines, and no line goes from a real root to an oscillation past one.
  for (const { re, does } of meetings) {
    const here = joints(curves).filter(([, p]) => p.re === re);
    assert.strictEqual(here.length, 2, `${does} at ${re}`);
    for (const [before, , after] of here) {
      const [swings, real] = does === "parts" ? [before, after] : [after, before];
      assert.ok(swings.im > 0 && real.im === 0, `${does} at ${re}`);
    }
  }
  const count = (of: Curves) => of.lines.reduce((n, line) => n + line.length, 0);
  const plain = sweepCurves({ ...result, meetings: undefined }) as Curves;
  assert.strictEqual(count(curves), count(plain) + 2 * meetings.length);
  // Its dots, and the plots under it, are the rows' alone.
  assert.deepStrictEqual(curves.dots, plain.dots);

  // Of two places between the same rows the nearer; none of another kind, or between other rows.
  const drawn = (found: object[]) =>
    (
      sweepCurves({
        columns: ["gain", "re1", "im1", "re2", "im2"],
        parameter: "gain",
        series: { gain: [0, 1, 2], re1: [-1, -2, -3], im1: [0, 1, 0], re2: [-3, -2, -2], im2: [0, -1, 0] },
        meetings: found,
      }) as Curves
    ).lines.map((line: Point[]) => line.map((p) => [p.re, p.im]));
  const at = (value: number, re: number, does: string) => ({ value, re, does });
  const without = [
    [
      [-1, 0],
      [-2, 1],
      [-3, 0],
    ],
    [
      [-3, 0],
      [-2, 1],
    ],
    [
      [-2, 1],
      [-2, 0],
    ],
  ];
  for (const found of [[], [at(0.5, -2.5, "parts")], [at(1.5, -2.5, "joins")], [at(2.5, -2.5, "parts")]]) {
    assert.deepStrictEqual(drawn(found), without);
  }
  assert.deepStrictEqual(drawn([at(0.5, -2.2, "joins"), at(1.5, -40, "parts"), at(1.5, -2.4, "parts")]), [
    [
      [-1, 0],
      [-2.2, 0],
      [-2, 1],
      [-2.4, 0],
      [-3, 0],
    ],
    [
      [-3, 0],
      [-2.2, 0],
      [-2, 1],
    ],
    [
      [-2, 1],
      [-2.4, 0],
      [-2, 0],
    ],
  ]);
});

test("T3774: a diamond where an oscillation parts into two real modes or two join, and the heading's words", async () => {
  const { view, cases } = await drawing("bd");
  const { rootAxes, sweepCurves } = await media("roots.js");
  const { result, curves } = await curvesOf("gain");
  const size = { width: 900, height: 400 };
  const axes = rootAxes([...cases, { roots: curves.dots }]);
  const joints = (of: Curves) => {
    const { svg, area } = view.rootsSvg(cases, size, axes, { curves: of }) as Drawn & {
      area: { box: Record<string, number>; x: Axis; y: Axis };
    };
    const { box, x, y } = area;
    const share = (axis: Axis, v: number) => (v - axis.min) / (axis.max - axis.min);
    const all = [...svg.matchAll(/<path class="joint c0" d="M ([\d.]+) ([\d.]+) l 5 5 l -5 5 l -5 -5 z"/g)];
    return all.map((m) => {
      // Back from its middle to the roots: on the sigma axis.
      const height = (box.bottom - (Number(m[2]) + 5)) / (box.bottom - box.top);
      assert.ok(Math.abs(height - share(y, 0)) < 1e-3, `${height}`);
      return x.min + ((Number(m[1]) - box.left) / (box.right - box.left)) * (x.max - x.min);
    });
  };
  const { meetings } = result as { meetings: { re: number }[] };
  const at = joints(curves);
  assert.strictEqual(at.length, 3);
  for (const [k, sigma] of at.entries()) {
    assert.ok(Math.abs(sigma - meetings[k].re) < 0.03, `${sigma} not ${meetings[k].re}`);
  }
  assert.match(
    view.curveText(curves),
    /\. The short period forms from two real modes at -0\.15293, the short period parts into two real modes at 0\.15131, the phugoid parts into two real modes at 0\.27524$/,
  );
  // A mode without a name; and none from an older program, or without such a place.
  const made = sweepCurves({ ...result, crossings: [], meetings: [{ ...meetings[0], oscillation: null }] });
  assert.match(view.curveText(made), /\(large dots\)\. The mode forms from two real modes at -0\.15293$/);
  for (const none of [undefined, []]) {
    const without = sweepCurves({ ...result, crossings: [], meetings: none });
    assert.deepStrictEqual(joints(without), []);
    assert.match(view.curveText(without), /\(large dots\)$/);
  }
  const file = view.rootsFile(cases, size, axes, { curves }, "bd") as string;
  assert.strictEqual(file.match(/<path class="joint c0"/g)?.length, 3);
  assert.ok(file.includes(".joint { fill: none;"));
});

test("T3365: a servo's own mode too, and a half of an oscillation with the airplane's mode is that mode's", async () => {
  const { view, cases } = await drawing("bd");
  const { rootAxes, sweepCurves, levelSpans } = await media("roots.js");
  const { result, curves } = await curvesOf("servo");
  assert.strictEqual(curves.name, "gain of rudder on r_deg (washout 2 s, servo 0.1 s)");
  assert.match(view.curveText(curves), /open circles: the washout filter's own mode and the servo's own mode\)/);
  const of = (name: string) => curves.dots.filter((d) => d.name === name).sort((a, b) => a.row - b.row);
  const [filter, servo] = [of("filter"), of("servo")];
  assert.deepStrictEqual([filter.length, servo.length], [11, 11]);
  assert.ok([filter[0].re, servo[0].re].every((re, k) => Math.abs(re - [-0.5, -10][k]) < 1e-12));
  // From the second gain on the two are one oscillation: their dots lie on each other.
  for (const [row, f] of filter.entries()) {
    const s = servo[row];
    assert.strictEqual(f.row, row);
    assert.deepStrictEqual([f.re === s.re && f.im === s.im, f.im > 0], [row > 0, row > 0]);
  }
  // Every named root of the answer has a dot, but the lower half of an oscillation of one mode.
  const names = result.names.map((column: (string | null)[]) => column[5]);
  const twice = names.filter((n: string | null, k: number) => n !== null && names.indexOf(n) !== k);
  const drawnThere = curves.dots.filter((d) => d.row === 5).length;
  assert.strictEqual(drawnThere, names.filter((n: string | null) => n !== null).length - twice.length);
  const axes = rootAxes([...cases, { roots: curves.dots }]);
  const { svg } = view.rootsSvg(cases, { width: 900, height: 700 }, axes, { curves }) as Drawn;
  assert.strictEqual([...svg.matchAll(/<circle class="curve filter c0"/g)].length, 22);

  // The roll meets the servo: the roll keeps its level at each gain, as `volar locus --levels` has it.
  const made = sweepCurves({
    ...result,
    columns: ["gain", "re1", "im1", "re2", "im2"],
    series: { gain: [0, 1, 2], re1: [-5, -3, -4], im1: [0, 0.5, 0], re2: [-2, -3, -2.5], im2: [0, -0.5, 0] },
    names: [
      ["servo", "servo", "servo"],
      ["roll", "roll", "roll"],
    ],
    mode_levels: [
      [null, null, null],
      ["one", "one", "two"],
    ],
    crossings: [],
    level_changes: [],
  }) as Curves;
  assert.deepStrictEqual(levelSpans(made), [
    [
      "roll",
      [
        { level: 0, from: 0, to: 1 },
        { level: 1, from: 2, to: 2 },
      ],
    ],
  ]);
  const met = made.dots.filter((d) => d.row === 1).map((d) => [d.name, d.re, d.im]);
  assert.deepStrictEqual(met, [
    ["servo", -3, 0.5],
    ["roll", -3, 0.5],
  ]);
});
