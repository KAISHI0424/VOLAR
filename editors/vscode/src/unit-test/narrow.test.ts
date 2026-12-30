// T3444: the texts of the panels' plots end inside their picture and do not lie
// over one another, from a panel of 280 pixels on, by the width of a letter
// that the plots reckon with.

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const media = (name: string) => import(pathToFileURL(path.join(ROOT, "media", name)).href);
const plot = (name: string) =>
  JSON.parse(fs.readFileSync(path.join(ROOT, "../../tests/data/plots", `${name}.json`), "utf8"));

type Size = { width: number; height: number };
type Text = { words: string; left: number; right: number; top: number; bottom: number };

/** The boxes of the texts of `svg`, each letter `letter` pixels wide, and the picture's height. */
function texts(svg: string, letter = 6.2): { all: Text[]; height: number } {
  const all = [...svg.matchAll(/<text ([^>]*)>([^<]+)<\/text>/g)].map(([, how, words]) => {
    const number = (name: string) => Number(new RegExp(`(?:^| )${name}="([^"]+)"`).exec(how)?.[1]);
    const wide = letter * words.length;
    const turned = /translate\(([\d.]+) ([\d.]+)\) rotate\((-?90)\)/.exec(how)?.slice(1).map(Number);
    if (turned) {
      const [x, y, way] = turned;
      const [left, right] = way < 0 ? [x - 9, x + 3] : [x - 3, x + 9];
      return { words, left, right, top: y - wide / 2, bottom: y + wide / 2 };
    }
    const [x, y] = [number("x"), number("y")];
    const left = how.includes('"middle"') ? x - wide / 2 : how.includes('"end"') ? x - wide : x;
    const under = /[gjpqy(),/]/.test(words) ? 2 : 0;
    return { words, left, right: left + wide, top: y - 9, bottom: y + under };
  });
  return { all, height: Number(/^<svg [^>]* height="([^"]+)"/.exec(svg)?.[1]) };
}

test("T3444: the plots' texts end inside the picture and are apart, in wide and narrow panels", async () => {
  const [bode, response, roots, rootsView, trefftz, trefftzView] = await Promise.all(
    ["bode.js", "response.js", "roots.js", "roots-view.js", "trefftz.js", "trefftz-view.js"].map(media),
  );
  const plots: [string, (size: Size) => { svg: string }][] = [];
  for (const [name, states] of [
    ["bd/bode-elevator", ["u", "w", "q", "theta"]],
    ["bd/bode-gust", ["v", "p", "r", "phi"]],
  ] as const) {
    const data = bode.bodeData(plot(name));
    plots.push([name, (size) => bode.bodeSvg(data, states, size)]);
  }
  for (const name of ["bd/response-gust", "bd/response-doublet", "bd/response-damped"]) {
    const data = response.responseData(plot(name));
    const states = data.states.slice(0, 4).map((s: { name: string }) => s.name);
    const input = { name: "elevator (deg)", step: 1 };
    plots.push([name, (size) => response.responseSvg(data, states, size, input)]);
  }
  for (const name of ["bd/roots", "plane/roots"]) {
    const cases = roots.rootCases(plot(name));
    plots.push([name, (size) => rootsView.rootsSvg(cases, size)]);
  }
  for (const name of ["gain", "speed", "servo", "washout", "levels"]) {
    const curves = roots.sweepCurves(plot(`bd/locus-${name}`));
    const axes = roots.rootAxes([{ case: 1, roots: curves.dots }]);
    for (const lower of ["", "damping", "frequency", "sigma"]) {
      plots.push([`${name} ${lower}`, (size) => rootsView.rootsSvg([], size, axes, { curves, lower })]);
    }
  }
  for (const name of ["bd/case-1", "plane/case-1", "vanilla/case-1"]) {
    const { geometry, case: run } = plot(name);
    const data = trefftz.trefftzData(geometry, run);
    for (const view of ["y", "z", "trace"]) {
      const curves = ["cl", "clt", "cnc", "ai"];
      const draw = (size: Size) => trefftzView.trefftzSvg(data, view, curves, size, { numbers: true });
      plots.push([`${name} ${view}`, draw]);
    }
  }
  assert.strictEqual(plots.length, 36);
  for (const [name, draw] of plots) {
    for (const width of [280, 320, 360, 480, 720, 1200]) {
      assertClear(draw({ width, height: 400 }).svg, width, name);
    }
  }
});

/** Fails when a text of `svg` leaves the picture or lies over another one. */
function assertClear(svg: string, width: number, name: string, letter?: number): void {
  const { all, height } = texts(svg, letter);
  assert.ok(all.length >= 6 && height > 0, name);
  for (const [k, a] of all.entries()) {
    const what = `${name}, ${width}: ${a.words}`;
    assert.ok(a.left >= 0 && a.right <= width + 0.01, `${what} ${a.left} ${a.right}`);
    assert.ok(a.top >= -0.01 && a.bottom <= height, `${what} ${a.top} ${a.bottom} of ${height}`);
    for (const b of all.slice(k + 1)) {
      const apart = a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
      assert.ok(apart, `${what} over ${b.words}`);
    }
  }
}

test("T3449: the sweep's plot and the Delta Cp chart take the panel's width and keep their texts apart", async () => {
  const [sweep, chart] = await Promise.all(["sweep-results.js", "chart.js"].map(media));
  const size = (of: { width: number; height: number }) => [of.width, of.height];
  assert.deepStrictEqual(
    [0, 279.9, 400, 560, 700, 2000].map((room) => size(sweep.plotSize(room))),
    [
      [260, 200],
      [279, 200],
      [400, 240],
      [560, 320],
      [700, 320],
      [900, 320],
    ],
  );
  assert.deepStrictEqual(
    [0, 279.9, 360, 2000].map((room) => size(chart.chartSize(room))),
    [
      [240, 160],
      [279, 160],
      [360, 160],
      [560, 160],
    ],
  );
  for (const width of [280, 320, 360, 480, 720, 900]) {
    for (const [x0, x1] of [
      [0, 10],
      [-0.004, 0.0051],
      [120000, 180000],
      [-12.5, 12.5],
    ]) {
      for (const [y0, y1] of [
        [-0.2, 1.31],
        [0.00211, 0.00274],
        [5, 5],
      ]) {
        const points = [
          [x0, y0, 1],
          [(x0 + x1) / 2, (y0 + y1) / 2, 2],
          [x1, y1, 3],
        ];
        const lines = [{ label: "", points, joined: true }];
        const svg = sweep.plotSvg(lines, "Wing.section2.translate_x", "trim(elevator)", sweep.plotSize(width));
        assert.ok(svg.includes(`width="${width}"`), svg.slice(0, 100));
        assertClear(svg, width, `sweep ${x0} ${y0}`);
      }
    }
    const lines = [
      {
        label: "Horizontal tail strip 12",
        points: [
          [0.01, 5.21],
          [0.9, 0.0312],
        ],
      },
      {
        label: "Horizontal tail strip 13",
        points: [
          [0.01, 4.1],
          [0.9, -0.012],
        ],
      },
    ];
    for (const shown of [lines, lines.slice(1)]) {
      for (const flip of [false, true]) {
        const title = chart.chartTitle(shown, flip);
        const of = chart.chartSize(width);
        const svg = chart.linesSvg(shown, title, of, flip);
        assert.ok(svg.includes(`<title>${title}</title>`), svg.slice(0, 300));
        assertClear(svg, of.width, title, 5.6);
      }
    }
  }
  // Only a title that does not fit is cut.
  const title = chart.chartTitle([{ label: "Horizontal tail strip 13", points: [[0.5, 1]] }], true);
  const written = (width: number) => texts(chart.chartSvg([[0.5, 1]], title, chart.chartSize(width))).all.at(-1)?.words;
  assert.strictEqual(written(560), title);
  assert.match(written(240) ?? "", /^Horizontal tail strip 13: Delta Cp.*…$/);
});

test("T3444: labels too close together are thinned out, 0 and the grid lines stay", async () => {
  const { thinned, axesSvg } = await media("plot-frame.js");
  const ticks = (from: number, count: number, step: number) =>
    Array.from({ length: count }, (_, k) => ({ at: k * step, label: String(from + k) }));
  const labels = (from: number, count: number, step: number) =>
    thinned(ticks(from, count, step), () => 12).map((t: { label: string }) => t.label);
  assert.deepStrictEqual(labels(0, 4, 12), ["0", "1", "2", "3"]);
  assert.deepStrictEqual(labels(0, 5, 11.9), ["0", "", "2", "", "4"]);
  assert.deepStrictEqual(labels(-3, 6, 6), ["", "-2", "", "0", "", "2"]);
  assert.deepStrictEqual(labels(-7, 14, 3), ["", "", "-5", "", "", "", "", "0", "", "", "", "", "5", ""]);
  assert.deepStrictEqual(labels(1, 3, 6), ["1", "", "3"]);
  assert.deepStrictEqual(labels(0, 3, 0), ["0", "", ""]);
  assert.deepStrictEqual(
    thinned([], () => 12),
    [],
  );
  // Labels left out before (an axis whose names are under another plot) stay out.
  const blank = ticks(0, 3, 1).map((t) => ({ ...t, label: "" }));
  assert.deepStrictEqual(
    thinned(blank, () => 12),
    blank,
  );
  // Longer labels need more room; an axis down the picture too.
  const box = { left: 60, right: 160, top: 10, bottom: 60 };
  const down = ticks(0, 6, 10).map((t) => ({ ...t, at: 60 - t.at }));
  const xs = [60, 80, 100, 120].map((at, k) => ({ at, label: `${k}.00` }));
  const svg: string = axesSvg(box, { xs, ys: down, xName: "x", yName: "y" }).join("");
  assert.deepStrictEqual(
    [...svg.matchAll(/class="tick"[^>]*>([^<]*)</g)].map((m) => m[1]),
    ["0.00", "", "2.00", "", "0", "", "2", "", "4", ""],
  );
  assert.strictEqual([...svg.matchAll(/class="grid"/g)].length, 10);
});

// T3684: under 400 pixels the axes take only what their numbers need, and the
// Bode plot leaves out its axis in dB (T3672: the root locus its cycles).
test("T3684: a narrow picture gives its plots three quarters of its width and more", async () => {
  const [frame, bode, response, stall, trefftz, trefftzView] = await Promise.all(
    ["plot-frame.js", "bode.js", "response.js", "stall.js", "trefftz.js", "trefftz-view.js"].map(media),
  );
  const elevator = bode.bodeData(plot("bd/bode-elevator"));
  const gust = response.responseData(plot("bd/response-damped"));
  const lift = stall.stallCurve(plot("test/stall-refined"));
  const { geometry, case: run } = plot("bd/case-1");
  const loads = trefftz.trefftzData(geometry, run);
  const input = { name: "elevator (deg)", step: 1 };
  const draws: [string, (size: Size) => { svg: string }, number, number][] = [
    ["bode", (size) => bode.bodeSvg(elevator, ["u", "q"], size), 184, 247],
    ["response", (size) => response.responseSvg(gust, ["v", "p", "phi"], size, input), 228, 247],
    ["stall", (size) => stall.stallSvg(lift, size), 242, 257],
    ["Trefftz", (size) => trefftzView.trefftzSvg(loads, "y", ["cl"], size), 242, 257],
    // Its second axis stays: another quantity, which stands nowhere else.
    ["Trefftz with ai", (size) => trefftzView.trefftzSvg(loads, "y", ["cl", "ai"], size), 196, 211],
  ];
  /** The first line of the grid across a plot: where it starts and ends. */
  const across = (svg: string) => /class="grid" d="M (\S+) \S+ H (\S+)"/.exec(svg)?.slice(1).map(Number) ?? [];
  for (const [name, draw, before, now] of draws) {
    const [left, right] = across(draw({ width: 320, height: 400 }).svg);
    assert.strictEqual(right - left, now, `${name}: ${before} pixels before`);
    // A picture of 400 pixels has every margin that it had, whatever its numbers.
    const [from, to] = across(draw({ width: 400, height: 400 }).svg);
    assert.strictEqual(to - from, before + 80, name);
  }
  // T3697: the sweep's plot, which draws its own axes.
  const sweep = await media("sweep-results.js");
  const frameOf = (width: number, low: number, high: number) => {
    const points = [
      [0, low, 1],
      [8, high, 2],
    ];
    const svg: string = sweep.plotSvg([{ label: "", points, joined: true }], "alpha", "CL", sweep.plotSize(width));
    const [x, wide] = /<rect class="frame" x="([^"]+)" y="[^"]+" width="([^"]+)"/.exec(svg)?.slice(1).map(Number) ?? [];
    // The first point stands on the frame's left edge, the last on its right one.
    const dots = [...svg.matchAll(/<circle cx="([^"]+)"/g)].map((m) => Number(m[1]));
    assert.deepStrictEqual(dots, [x, x + wide], `${width}`);
    return wide;
  };
  assert.deepStrictEqual(
    [frameOf(320, 0, 1.2), frameOf(320, -0.0004, 0.0004), frameOf(400, 0, 1.2), frameOf(400, -0.0004, 0.0004)],
    [259, 234, 314, 314],
    "234 pixels of 320 before",
  );
  assert.ok(!bode.bodeSvg(elevator, ["u"], { width: 399, height: 400 }).svg.includes("gain (dB)"));
  assert.ok(bode.bodeSvg(elevator, ["u"], { width: 400, height: 400 }).svg.includes("gain (dB)"));
  // The room is for the longest number, up to the wide picture's.
  const room = (width: number, ...labels: string[]) => frame.leftMargin(70, width, labels);
  assert.deepStrictEqual(
    [room(399), room(399, "5", "-0.05"), room(399, "-0.000125"), room(400, "5"), room(1200)],
    [26, 57, 70, 70, 70],
  );
});
