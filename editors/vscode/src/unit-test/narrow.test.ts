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

/** The boxes of the texts of `svg`, each letter 6.2 pixels wide, and the picture's height. */
function texts(svg: string): { all: Text[]; height: number } {
  const all = [...svg.matchAll(/<text ([^>]*)>([^<]+)<\/text>/g)].map(([, how, words]) => {
    const number = (name: string) => Number(new RegExp(`(?:^| )${name}="([^"]+)"`).exec(how)?.[1]);
    const wide = 6.2 * words.length;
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
      const { all, height } = texts(draw({ width, height: 400 }).svg);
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
  }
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
