// T2862: a number that reads zero has no minus sign in the 3D view, the
// Trefftz plane, the root locus, the sweep editor and the tree; the smallest
// number that shows keeps its own.

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";
import type { RunAnswer } from "../commands/report";
import { avlNumber, spreadsheetCell } from "../numbers";
import { MODES_TABLE, resultTables } from "../panels/results-tables";
import { resultNodes } from "../tree/nodes";

const ROOT = path.resolve(__dirname, "..", "..");
const load = async <T>(name: string): Promise<T> =>
  (await import(pathToFileURL(path.join(ROOT, "media", `${name}.js`)).href)) as T;

const TINY = [-0, -1e-9, 1e-9];

test("numbers of fixed decimals: no -0, the smallest that shows keeps its sign", async () => {
  const { fixed } = await load<{ fixed(v: number, decimals: number): string }>("numbers");
  for (const write of [fixed, avlNumber]) {
    for (const decimals of [0, 2, 4, 8]) {
      const zero = decimals === 0 ? "0" : `0.${"0".repeat(decimals)}`;
      TINY.forEach((v) => assert.strictEqual(write(v, decimals), zero));
      const least = 10 ** -decimals;
      assert.strictEqual(write(-least, decimals), decimals === 0 ? "-1" : `-0.${"0".repeat(decimals - 1)}1`);
      assert.strictEqual(write(-0.51 * least, decimals), write(-least, decimals), "rounded away from zero");
      assert.strictEqual(write(-0.49 * least, decimals), zero);
    }
    assert.strictEqual(write(-12.345, 1), "-12.3");
    assert.strictEqual(write(NaN, 2), "NaN");
    assert.strictEqual(write(-Infinity, 2), "-Infinity");
  }
});

test("the 3D view: the colour scale, a survey point and a strip's or vortex's value", async () => {
  const legend = await load<{ endLabel(v: number, scale?: number): string }>("legend");
  assert.deepStrictEqual(
    [...TINY.map((v) => legend.endLabel(v, 1e4)), legend.endLabel(-1e-9, 1)],
    ["0", "0", "0", "-1e-9"],
  );
  const items = await load<{ surveyLabel(survey: unknown, n: number): string }>("geometry-items");
  const point = (v: number) => items.surveyLabel({ points: [{ speed: 1, alpha: v, beta: v, cp0: v }] }, 0);
  TINY.forEach((v) => assert.strictEqual(point(v), "Point 1: V/Vinf 1.0000, alpha 0.00°, beta 0.00°, Cp 0.0000"));
  assert.strictEqual(point(-0.01), "Point 1: V/Vinf 1.0000, alpha -0.01°, beta -0.01°, Cp -0.0100");
});

test("the Trefftz plane: a strip's hover and the numbers above", async () => {
  const view = await load<{ stripLines(data: unknown, surface: number, strip: number): string[] }>("trefftz-view");
  const lines = (v: number) =>
    view.stripLines({ surfaces: [{ name: "Wing", strips: [{ y: v, z: v, cl: v, cl_norm: v, cnc: v, ai: v }] }] }, 0, 0);
  assert.deepStrictEqual(lines(-0), ["Wing, strip 1", "y 0, z 0", "cl 0", "cl normal 0", "c cl / Cref 0", "ai 0 rad"]);
  // Five significant digits: the smallest numbers show, with their signs.
  assert.deepStrictEqual([lines(-1e-9)[2], lines(1e-9)[2]], ["cl -1e-9", "cl 1e-9"]);
  const plot = await load<{ headingNumbers(run: unknown): { rows: [string, string][][] } }>("trefftz");
  const heading = (v: number) => plot.headingNumbers({ totals: { CL: v, CY: v } }).rows.flat();
  TINY.forEach((v) =>
    assert.ok(
      heading(v).every(([, text]) => !text.startsWith("-")),
      String(v),
    ),
  );
  assert.ok(heading(-1).some(([name, text]) => name === "CY" && text.startsWith("-1.")));
});

test("the root locus: a root's hover and the parameters", async () => {
  const view = await load<{ rootLines(n: number, r: unknown): string[]; parameterText(v: number): string }>(
    "roots-view",
  );
  assert.strictEqual(
    view.rootLines(1, { re: -0, im: -0, damping_ratio: -0 }).join("; "),
    "Case 1, mode; sigma 0 1/s, omega 0 rad/s; damping ratio 0",
  );
  assert.strictEqual(view.rootLines(1, { re: -1e-9, im: 1e-9 })[1], "sigma -1e-9 1/s, omega 1e-9 rad/s");
  assert.deepStrictEqual(TINY.map(view.parameterText), ["0", "-1e-9", "1e-9"]);
});

/** The smallest step of a number as written: 0.0001 of `0.5123`, 1e-7 of `1.234e-4`. */
function stepOf(text: string): number {
  const [digits, power = "0"] = text.toLowerCase().split("e");
  return 10 ** (Number(power) - (digits.split(".")[1] ?? "").length);
}

// T2869: the hovers write a number in one way, five significant digits at
// most, whatever `volar.numberFormat` says, and the results panel's tables
// say the same number in both formats, as far as both go.
test("T2869: the hovers' numbers are those of the results panel's tables", async () => {
  const plots = path.resolve(ROOT, "../../tests/data/plots");
  const read = (...names: string[]) => JSON.parse(fs.readFileSync(path.join(plots, ...names), "utf8"));
  const scene = await load<{ panelLabel(g: unknown, r: unknown, q: string, s: number, p: number): string }>(
    "geometry-scene",
  );
  const trefftz = await load<{ trefftzData(g: unknown, c: unknown): { surfaces: { strips: unknown[] }[] } }>("trefftz");
  const plane = await load<{ stripLines(data: unknown, surface: number, strip: number): string[] }>("trefftz-view");
  const same = (hover: string, cell: string, what: string) => {
    assert.ok(hover.replace(/e.*$/, "").replace(/[-.]/g, "").replace(/^0+/, "").length <= 5, `${what}: ${hover}`);
    const apart = Math.abs(Number(hover) - Number(cell));
    const most = 0.5 * (stepOf(cell) + Math.max(stepOf(hover), 1e-5 * Math.abs(Number(hover))));
    assert.ok(apart <= most * (1 + 1e-9), `${what}: ${hover} in the hover, ${cell} in the table`);
  };
  const last = (text: string) => text.slice(text.lastIndexOf(" ") + 1);
  let checked = 0;
  for (const format of ["avl", "significant"] as const) {
    for (const sample of ["vanilla", "bd"]) {
      const { geometry, case: solved } = read(sample, "case-1.json");
      const result = { cases: [solved] };
      const answer = { schema: 1, ok: true, error: null, stale: false, result } as unknown as RunAnswer;
      const tables = resultTables(answer, 1, format).tables.filter((t) => t.columns.includes("cl norm"));
      const data = trefftz.trefftzData(geometry, solved);
      assert.strictEqual(tables.length, data.surfaces.length, sample);
      tables.forEach((table, i) => {
        const at = (name: string) => table.columns.indexOf(name);
        assert.strictEqual(table.rows.length, data.surfaces[i].strips.length);
        table.rows.forEach((row, k) => {
          const where = `${format} ${sample} ${i} ${k}`;
          const panel = k * geometry.surfaces[i].chordwise;
          for (const [quantity, column] of [
            ["cl", "cl"],
            ["cl_norm", "cl norm"],
          ]) {
            same(last(scene.panelLabel(geometry, result, quantity, i, panel)), row[at(column)], `${where} ${quantity}`);
            checked++;
          }
          const lines = plane.stripLines(data, i, k);
          for (const [line, column] of [
            ["cl ", "cl"],
            ["cl normal ", "cl norm"],
            ["ai ", "ai"],
          ]) {
            const said = last((lines.find((l) => l.startsWith(line)) ?? "").replace(/ rad$/, ""));
            // AVL's Trefftz plot has the other sign of its FS listing's ai.
            const hover = column === "ai" ? String(-Number(said)) : said;
            same(hover, row[at(column)], `${where} ${line}`);
            checked++;
          }
        });
      });
    }
  }
  // And the root locus' hovers over the modes of bd's seven cases.
  const { rootLines } = await load<{ rootLines(n: number, r: unknown): string[] }>("roots-view");
  const roots = read("bd", "roots.json");
  for (const format of ["avl", "significant"] as const) {
    for (const c of roots.cases) {
      const answer = { schema: 1, ok: true, result: null, modes: { cases: [c] } } as unknown as RunAnswer;
      const table = resultTables(answer, c.case, format).tables.find((t) => t.title === MODES_TABLE);
      assert.ok(table);
      table.rows.forEach((row, k) => {
        const said = rootLines(c.case, c.modes[k]).join("; ");
        for (const [words, column] of [
          ["sigma", "real"],
          ["omega", "imag"],
          ["natural frequency", "freq rad/s"],
          ["damping ratio", "damping"],
          ["period", "period s"],
          ["time to half", "t half s"],
          ["time to double", "t double s"],
        ]) {
          const hover = new RegExp(`(?:^|; |, )${words} (\\S+?)(?=[ ;]|$)`).exec(said)?.[1];
          const cell: string = row[table.columns.indexOf(column)];
          assert.strictEqual(hover === undefined, cell === "-", `${words}: ${said}`);
          if (hover !== undefined) {
            same(hover, cell, `${format} bd case ${c.case} root ${k + 1} ${words}`);
            checked++;
          }
        }
      });
    }
  }
  assert.ok(checked > 1500, String(checked));
});

test("the sweep editor's table and the tree", async () => {
  const sweep = await load<{ cellText(cell: string): string }>("sweep-results");
  assert.deepStrictEqual(["-0", "-0.0", "-1e-9", "1e-9"].map(sweep.cellText), ["0", "0", "-1e-9", "1e-9"]);
  const labels = (v: number) =>
    JSON.stringify(resultNodes(1, { surfaces: [{ name: "Wing", strips: [{ cl: v }] }] } as never));
  TINY.forEach((v) => assert.ok(labels(v).includes('"cl 0.0000"'), labels(v)));
  assert.ok(labels(-0.0001).includes('"cl -0.0001"'));
});

test("T3076: a copied cell is no formula in a spreadsheet, and every number stays", async () => {
  const web = await load<{ spreadsheetCell(text: string): string }>("numbers");
  for (const write of [web.spreadsheetCell, spreadsheetCell]) {
    for (const text of [
      "=1+1",
      "@SUM(A1)",
      "-1+1",
      "+1-1",
      "-a",
      "->",
      "--1",
      "-1 a",
      "-1e",
      "+.",
      "-Infinity+1",
      "=",
      `"Wing`,
      `"a" b`,
    ]) {
      assert.strictEqual(write(text), `'${text}`);
    }
    for (const text of [
      ...["", "-", "+", "a=1", "1-1", " =1", "WING", "-1", "+1", "-0.5", "-.5", "-1.", "-1e-7", "+2.5E+10"],
      ...["-3%", "+0.50 %", "-Infinity", "NaN", "'=1"],
    ]) {
      assert.strictEqual(write(text), text);
    }
    for (const v of [-0, -1, 1e300, -5e-324, -1.7976931348623157e308, -123456.789]) {
      for (const text of [String(v), avlNumber(v, 5), v.toExponential(3), v.toPrecision(6)]) {
        assert.strictEqual(write(text), text);
      }
    }
  }
});

test("T2869: no plot or panel has a rule of its own for a hover's numbers", () => {
  const media = path.join(ROOT, "media");
  const own = fs
    .readdirSync(media)
    .filter((f) => f.endsWith(".js") && f !== "numbers.js")
    .filter((f) => /toPrecision\((5|digits)\)/.test(fs.readFileSync(path.join(media, f), "utf8")));
  assert.deepStrictEqual(own, []);
});
