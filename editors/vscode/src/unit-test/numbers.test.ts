// T2862: a number that reads zero has no minus sign in the 3D view, the
// Trefftz plane, the root locus, the sweep editor and the tree; the smallest
// number that shows keeps its own.

import * as assert from "node:assert";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";
import { avlNumber, spreadsheetCell } from "../numbers";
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
