// T1699: the results panel's chordwise Delta Cp chart (media/chart.js):
// vanilla's Wing strip 1 from crates/volar-lsp/tests/run/vanilla-dcp.json.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { pathToFileURL } from "url";
import { dcpPoints, orderedResults, resultTables } from "../panels/results-tables";
import type { RunAnswer } from "../commands/report";

interface Chart {
  CHART: { width: number; height: number; pad: number };
  chartRange(p: unknown): { xmin: number; xmax: number; ymin: number; ymax: number } | null;
  chartPath(p: unknown): string;
  chartSvg(p: unknown, title: string): string;
}

const ROOT = path.resolve(__dirname, "..", "..");
const FIXTURE = path.resolve(ROOT, "..", "..", "crates", "volar-lsp", "tests", "run", "vanilla-dcp.json");

async function chart(): Promise<Chart> {
  return (await import(pathToFileURL(path.join(ROOT, "media", "chart.js")).href)) as Chart;
}

test("vanilla's Wing strip 1 chart, exact", async () => {
  const c = await chart();
  const result = JSON.parse(fs.readFileSync(FIXTURE, "utf8"));
  const strip = result.cases[0].surfaces[0].strips[0];
  const points = dcpPoints(strip);
  assert.strictEqual(points.length, 8);
  assert.deepStrictEqual(
    points.map((p) => p[0]),
    strip.x_c,
  );
  const r = c.chartRange(points);
  assert.ok(r);
  assert.deepStrictEqual([r.xmin, r.xmax, r.ymin], [0, 1, 0]);
  assert.strictEqual(r.ymax, strip.dcp[0]);
  // Each point's pixels from its own numbers: x across 300 px from 30, y up 100 px from 130.
  const want = points
    .map(([x, y], i) => {
      const px = Number((30 + x * 300).toFixed(2));
      const py = Number((130 - (y / r.ymax) * 100).toFixed(2));
      return `${i === 0 ? "M" : "L"} ${px} ${py}`;
    })
    .join(" ");
  assert.strictEqual(c.chartPath(points), want);
  assert.strictEqual(
    c.chartPath(points),
    "M 32.8 30 L 52.68 76.28 L 89.76 91.35 L 139.02 100.06 L 193.82 106.56 L 246.75 111.46 L 290.66 116.59 L 319.63 123.76",
  );
  const svg = c.chartSvg(points, "Strip 1: Delta Cp against x/c");
  assert.ok(svg.startsWith('<svg class="chart" width="360" height="160"'));
  assert.strictEqual((svg.match(/<circle /g) ?? []).length, 8);
  assert.ok(svg.includes('<line class="zero" x1="30" y1="130" x2="330" y2="130"/>'), svg);
  assert.ok(svg.includes(">4.25</text>"));
  // The Delta Cp table carries the points of each strip.
  const t = resultTables({ schema: 1, ok: true, result, error: null, stale: false } as RunAnswer, 1).tables.find(
    (x) => x.title === "Delta Cp: Wing",
  );
  assert.ok(t?.points);
  assert.strictEqual(t.points.length, 12);
  assert.deepStrictEqual(t.points[0], points);
});

test("charts of nothing, of zeros and of points outside [0, 1]", async () => {
  const c = await chart();
  assert.strictEqual(c.chartRange([]), null);
  assert.strictEqual(c.chartRange([[NaN, 1]]), null);
  assert.strictEqual(c.chartPath([]), "");
  assert.strictEqual(c.chartSvg([], "x"), "");
  assert.deepStrictEqual(c.chartRange([[0.5, 0]]), { xmin: 0, xmax: 1, ymin: -1, ymax: 1 });
  assert.deepStrictEqual(
    c.chartRange([
      [-0.1, -2],
      [1.2, 1],
    ]),
    { xmin: -0.1, xmax: 1.2, ymin: -2, ymax: 1 },
  );
  // Non-finite points are left out of the path.
  assert.strictEqual(
    c.chartPath([
      [0, 1],
      [NaN, 2],
      [1, 0],
    ]),
    "M 30 30 L 330 130",
  );
  // A title is escaped.
  assert.ok(c.chartSvg([[0, 1]], "a<b&c").includes("<title>a&lt;b&amp;c</title>"));
  // A strip without x/c gives no points.
  assert.deepStrictEqual(dcpPoints({ dcp: [1, 2] }), []);
  assert.deepStrictEqual(dcpPoints({ dcp: [1, null], x_c: [0.1, 0.2] }), [[0.1, 1]]);
});

// T1700: several strips on one chart.
test("two strips share the chart's range, each its own colour, with a legend", async () => {
  const c = (await chart()) as Chart & {
    MAX_LINES: number;
    addedLine(lines: { label: string }[], line: { label: string; points: unknown }): { label: string }[];
    linesRange(lines: unknown): { xmin: number; xmax: number; ymin: number; ymax: number } | null;
    linesSvg(lines: unknown, title: string): string;
  };
  const result = JSON.parse(fs.readFileSync(FIXTURE, "utf8"));
  const wing = { label: "Wing strip 1", points: dcpPoints(result.cases[0].surfaces[0].strips[0]) };
  const tail = { label: "H-stab strip 3", points: dcpPoints(result.cases[0].surfaces[2].strips[2]) };
  const both = [wing, tail];
  const r = c.linesRange(both);
  assert.deepStrictEqual(r, c.chartRange([...wing.points, ...tail.points]));
  const svg = c.linesSvg(both, "Delta Cp against x/c");
  assert.strictEqual((svg.match(/<g class="line-0">/g) ?? []).length, 1);
  assert.strictEqual((svg.match(/<g class="line-1">/g) ?? []).length, 1);
  assert.strictEqual((svg.match(/<circle /g) ?? []).length, 14);
  // T3890: the legend stands under the chart, from the axis' left end, in a picture that much higher.
  const legend =
    '<g class="legend"><text class="line-0" x="30" y="170">Wing strip 1</text>' +
    '<text class="line-1" x="30" y="182">H-stab strip 3</text></g>';
  assert.ok(svg.includes(legend), svg);
  assert.ok(svg.startsWith('<svg class="chart" width="360" height="188" viewBox="0 0 360 188" '), svg);
  const drawn = svg.replace(legend, "").matchAll(/(?:[ML] [\d.]+ | c?y\d?=")([\d.]+)/g);
  const lowest = Math.max(...[...drawn].map((m) => Number(m[1])));
  assert.strictEqual(lowest, 156, "the axis' name is the lowest of the rest, 14 pixels above the legend's first line");
  // One line: no legend, and the picture has the chart's own height.
  assert.ok(!c.linesSvg([wing], "x").includes('class="legend"'));
  assert.ok(c.linesSvg([wing], "x").startsWith('<svg class="chart" width="360" height="160" viewBox="0 0 360 160" '));
  // Adding: the same label moves to the end; at most MAX_LINES, the oldest dropped.
  const label = (lines: { label: string }[]) => lines.map((l) => l.label);
  let lines: { label: string }[] = [];
  for (const k of ["a", "b", "a", "c", "d", "e"]) {
    lines = c.addedLine(lines, { label: k, points: [] });
  }
  assert.strictEqual(c.MAX_LINES, 4);
  assert.deepStrictEqual(label(lines), ["a", "c", "d", "e"]);
  assert.deepStrictEqual(label(c.addedLine([{ label: "a" }, { label: "b" }], { label: "a", points: [] })), ["b", "a"]);
});

test("T2906: the compared run's curve is thin behind the strip's own", async () => {
  const c = (await chart()) as Chart & {
    linesRange(lines: unknown): unknown;
    pathOn(points: unknown, r: unknown, size?: unknown, flip?: boolean): string;
    linesSvg(lines: unknown, title: string, size?: unknown, flip?: boolean): string;
    chartText(lines: unknown): string;
    chartFile(lines: unknown, heading: string, title: string): string;
  };
  const result = JSON.parse(fs.readFileSync(FIXTURE, "utf8"));
  const [one, two] = [0, 11].map((k) => dcpPoints(result.cases[0].surfaces[0].strips[k]) as number[][]);
  const low = two.map(([x, y]) => [x, y - 9]);
  const line = { label: "Wing strip 1", points: one, was: { name: "run case 2, trimmed to CL 0.5", points: low } };
  assert.deepStrictEqual(c.linesRange([line]), c.chartRange([...one, ...low]), "the axes have room for both");
  const size = { width: 360, height: 160, pad: 30 };
  for (const flip of [false, true]) {
    const svg = c.linesSvg([line], "t", undefined, flip);
    const left = Number(/class="frame" x="(\d+)"/.exec(svg)?.[1]);
    const on = (p: unknown) => c.pathOn(p, c.linesRange([line]), { ...size, left }, flip);
    assert.ok(svg.includes(`<g class="line-0"><path class="was" d="${on(low)}"/><path class="line" d="${on(one)}"/>`));
    assert.strictEqual(svg.match(/<circle /g)?.length, one.length, "its dots are the run's own");
  }
  const thin = (y: number) => `<text class="thin" x="36" y="${y}">Thin: run case 2, trimmed to CL 0.5</text>`;
  assert.ok(c.linesSvg([line], "t").includes(`<g class="legend">${thin(170)}</g>`));
  // Beside a strip that the other run doesn't have: named once, after the strips.
  const both = c.linesSvg([{ label: "new", points: two }, line], "t");
  assert.strictEqual(both.match(/class="was"/g)?.length, 1);
  assert.ok(both.includes(`>Wing strip 1</text>${thin(194)}</g>`), both);

  // Copied beside the strip's own numbers.
  const rows = c.chartText([line]).split("\n");
  assert.strictEqual(rows[0], "x/c\tWing strip 1\tx/c\tWing strip 1 (run case 2, trimmed to CL 0.5)");
  one.forEach((p, k) => assert.strictEqual(rows[k + 1], [...p, ...low[k]].join("\t")));
  assert.strictEqual(rows.length, one.length + 2);

  // The saved file draws it thin, in its strip's colour.
  const file = c.chartFile([line], "h", "t");
  assert.ok(file.includes('<path class="was" d="M '));
  assert.ok(
    file.includes(".was { fill: none; stroke-width: 1; stroke-opacity: 0.6; }\n.line-0 .was { stroke: #1a85ff; }"),
  );
  assert.ok(!c.chartFile([{ label: "a", points: one }], "h", "t").includes("was"));
});

test("T2907: the charted rows in the tables drawn next", async () => {
  type Row = [string, string];
  interface Drawn {
    title: string;
    rows: Row[];
    points: (number[][] | null)[];
    was?: (number[][] | null)[];
    charts?: object[];
  }
  const c = (await chart()) as Chart & {
    rowLine(t: Drawn, row: number, other?: string): { label: string; points: number[][]; row: number };
    redrawnLines(lines: unknown[], before: Drawn[], now: Drawn[], other?: string): unknown[];
  };
  const table = (title: string, names: string[], y: number): Drawn => ({
    title,
    rows: names.map((n) => [n, "0"]),
    points: names.map((_, k) => [[0, y + k]]),
  });
  const before = [table("Delta Cp: Wing", ["1", "2"], 1), table("Delta Cp: Tail", ["3"], 5)];
  const lines = [c.rowLine(before[0], 1), c.rowLine(before[1], 0)];
  assert.deepStrictEqual(lines[0], { label: "Wing strip 2", points: [[0, 2]], table: "Delta Cp: Wing", row: 1 });
  // The same tables again: the same lines; no line, none.
  assert.deepStrictEqual(c.redrawnLines(lines, before, before), lines);
  assert.deepStrictEqual(c.redrawnLines([], before, before), []);
  // Found by its strip's number, with the new points and the compared run's.
  const now = [table("Delta Cp: Tail", ["3"], 7), table("Delta Cp: Wing", ["0", "1", "2"], 10)];
  now[1].was = [null, null, [[0, 2]]];
  assert.deepStrictEqual(c.redrawnLines(lines, before, now, "run case 2"), [
    {
      label: "Wing strip 2",
      points: [[0, 12]],
      table: "Delta Cp: Wing",
      row: 2,
      was: { name: "run case 2", points: [[0, 2]] },
    },
    { label: "Tail strip 3", points: [[0, 7]], table: "Delta Cp: Tail", row: 0 },
  ]);
  // Compared no longer: the thin curve goes.
  const compared = c.redrawnLines(lines, before, now, "run case 2");
  delete now[1].was;
  assert.ok(!JSON.stringify(c.redrawnLines(compared, now, now)).includes("was"));
  // A table, a row or points that are gone, a line of no known table.
  assert.deepStrictEqual(c.redrawnLines(lines, before, [now[0]]), [c.rowLine(now[0], 0)]);
  assert.deepStrictEqual(c.redrawnLines(lines, before, [table("Delta Cp: Wing", ["1"], 0)]), []);
  assert.deepStrictEqual(c.redrawnLines([lines[0]], before, [{ ...before[0], points: [null, null] }]), []);
  assert.deepStrictEqual(c.redrawnLines([{ label: "old", points: [[0, 1]] }], before, before), []);
  assert.deepStrictEqual(c.redrawnLines(lines, [], before), []);
});

// T1701: the chart's data as text.
test("the charted strips as tab-separated columns", async () => {
  const c = (await chart()) as Chart & { chartText(lines: unknown): string };
  const result = JSON.parse(fs.readFileSync(FIXTURE, "utf8"));
  const wing = result.cases[0].surfaces[0].strips[0];
  const tail = result.cases[0].surfaces[2].strips[2];
  const text = c.chartText([
    { label: "Wing strip 1", points: dcpPoints(wing) },
    { label: "H-stab strip 3", points: dcpPoints(tail) },
  ]);
  const lines = text.split("\n");
  assert.strictEqual(lines.length, 10);
  assert.strictEqual(lines[0], "x/c\tWing strip 1\tx/c\tH-stab strip 3");
  for (let i = 0; i < 8; i++) {
    const want =
      i < 6
        ? [wing.x_c[i], wing.dcp[i], tail.x_c[i], tail.dcp[i]].map(String)
        : [String(wing.x_c[i]), String(wing.dcp[i]), "", ""];
    assert.deepStrictEqual(lines[i + 1].split("\t"), want);
  }
  assert.strictEqual(lines[9], "");
  assert.strictEqual(c.chartText([]), "\n");
  // T2991: a surface's name may hold a tab.
  assert.strictEqual(c.chartText([{ label: "a\t b", points: [[0.5, 1]] }]), "x/c\ta b\n0.5\t1\n");
  // T3076: or be what a spreadsheet takes for a formula.
  assert.strictEqual(c.chartText([{ label: "=1+1", points: [[0.5, -1]] }]), "x/c\t'=1+1\n0.5\t-1\n");
  assert.strictEqual(c.chartText([{ label: "a", points: [[0.5, NaN]] }]), "x/c\ta\n");
});

// T1703: the dots' hover texts.
test("each dot names its strip, x/c and Delta Cp", async () => {
  const c = (await chart()) as Chart & {
    dotTitle(label: string, p: number[]): string;
    linesSvg(lines: unknown, title: string): string;
  };
  const result = JSON.parse(fs.readFileSync(FIXTURE, "utf8"));
  const strip = result.cases[0].surfaces[0].strips[0];
  const points = dcpPoints(strip);
  const svg = c.linesSvg([{ label: "Wing strip 1", points }], "t");
  const titles = [...svg.matchAll(/<circle [^>]*><title>([^<]*)<\/title><\/circle>/g)].map((m) => m[1]);
  assert.deepStrictEqual(
    titles,
    points.map(([x, y]) => `Wing strip 1: x/c ${x.toFixed(3)}, Delta Cp ${Number(y.toPrecision(5))}`),
  );
  assert.strictEqual(titles[0], "Wing strip 1: x/c 0.009, Delta Cp 4.2493");
  assert.strictEqual(titles[7], "Wing strip 1: x/c 0.965, Delta Cp 0.26524");
  assert.strictEqual(c.dotTitle("", [0.5, -1.23456789]), "x/c 0.500, Delta Cp -1.2346");
  assert.ok(
    c.linesSvg([{ label: "a<b", points: [[0, 1]] }], "t").includes("<title>a&lt;b: x/c 0.000, Delta Cp 1</title>"),
  );
});

// T1704: a dot click goes to the row its line came from.
test("a dot's line names its table and row", async () => {
  const c = (await chart()) as Chart & {
    dotColumn(cells: string[], dot: number): number;
    dotTarget(lines: unknown, k: number): { table: string; row: number } | null;
    linesSvg(lines: unknown, title: string): string;
  };
  const lines = [
    { label: "Wing strip 1", points: [[0.1, 1]], table: "Delta Cp: Wing", row: 0 },
    { label: "H-stab strip 3", points: [[0.2, -1]], table: "Delta Cp: H-stab", row: 2 },
  ];
  assert.deepStrictEqual(c.dotTarget(lines, 0), { table: "Delta Cp: Wing", row: 0 });
  assert.deepStrictEqual(c.dotTarget(lines, 1), { table: "Delta Cp: H-stab", row: 2 });
  // T1710: dots count the cells with a number, after the strip's own.
  const cells = ["7", "1.00000", "0.50000", "-0.25000"];
  assert.deepStrictEqual([0, 1, 2, 3, -1].map((d) => c.dotColumn(cells, d)), [1, 2, 3, -1, -1]); // prettier-ignore
  assert.deepStrictEqual([0, 1, 2].map((d) => c.dotColumn(["7", "NaN", "0.5", "", "2", "?"], d)), [2, 4, -1]); // prettier-ignore
  assert.strictEqual(c.dotColumn([], 0), -1);
  // The dots sit in their line's group, line-0 and line-1, which the click reads.
  const svg = c.linesSvg(lines, "t");
  assert.match(svg, /<g class="line-0">.*?<circle [^>]*><title>Wing strip 1: [^<]*<\/title><\/circle>/);
  assert.match(svg, /<g class="line-1">.*?<circle [^>]*><title>H-stab strip 3: [^<]*<\/title><\/circle>/);
  // No such line, or a line that names no row (an older saved chart).
  assert.strictEqual(c.dotTarget(lines, 2), null);
  assert.strictEqual(c.dotTarget([{ label: "x", points: [] }], 0), null);
  assert.strictEqual(c.dotTarget([{ label: "x", points: [], table: "T", row: -1 }], 0), null);
  assert.strictEqual(c.dotTarget([{ label: "x", points: [], table: "T", row: 1.5 }], 0), null);
  assert.strictEqual(c.dotTarget(null, 0), null);
});

// T1708: Flip draws Delta Cp negative up: each point mirrored about the
// plot's middle, the axis ends swapped, the zero line moved with it.
test("the flipped chart, exact", async () => {
  const c = (await chart()) as Chart & {
    linesSvg(lines: unknown, title: string, size?: unknown, flip?: boolean): string;
    pathOn(points: unknown, r: unknown, size?: unknown, flip?: boolean): string;
  };
  const result = JSON.parse(fs.readFileSync(FIXTURE, "utf8"));
  const points = dcpPoints(result.cases[0].surfaces[0].strips[0]);
  const r = c.chartRange(points);
  assert.ok(r);
  // Down 100 px from 30 instead of up from 130.
  const want = points
    .map(([x, y], i) => {
      const px = Number((30 + x * 300).toFixed(2));
      const py = Number((30 + (y / r.ymax) * 100).toFixed(2));
      return `${i === 0 ? "M" : "L"} ${px} ${py}`;
    })
    .join(" ");
  assert.strictEqual(c.pathOn(points, r, undefined, true), want);
  assert.strictEqual(
    c.pathOn(points, r, undefined, true),
    "M 32.8 130 L 52.68 83.72 L 89.76 68.65 L 139.02 59.94 L 193.82 53.44 L 246.75 48.54 L 290.66 43.41 L 319.63 36.24",
  );
  assert.strictEqual(c.pathOn(points, r, undefined, false), c.chartPath(points));
  const svg = c.linesSvg([{ label: "Wing strip 1", points }], "t", undefined, true);
  assert.ok(svg.includes('<line class="zero" x1="30" y1="30" x2="330" y2="30"/>'), svg);
  // The top label is the lowest value (0), the bottom one the highest.
  assert.ok(svg.includes('<text x="26" y="34" text-anchor="end">0</text>'), svg);
  assert.ok(svg.includes('<text x="26" y="130" text-anchor="end">4.25</text>'), svg);
  const plain = c.linesSvg([{ label: "Wing strip 1", points }], "t");
  assert.ok(plain.includes('<text x="26" y="34" text-anchor="end">4.25</text>'), plain);
  assert.ok(plain.includes('<text x="26" y="130" text-anchor="end">0</text>'), plain);
  assert.strictEqual(c.linesSvg([{ label: "Wing strip 1", points }], "t", undefined, false), plain);
});

test("T1735: the chart's title says when Delta Cp is negative up", async () => {
  const c = (await chart()) as Chart & { chartTitle(lines: unknown, flip?: boolean): string };
  const one = [{ label: "Wing strip 1", points: [] }];
  const two = [...one, { label: "H-stab strip 3", points: [] }];
  assert.strictEqual(c.chartTitle(one), "Wing strip 1: Delta Cp against x/c");
  assert.strictEqual(c.chartTitle(one, true), "Wing strip 1: Delta Cp (negative up) against x/c");
  assert.strictEqual(c.chartTitle(two), "Delta Cp against x/c");
  assert.strictEqual(c.chartTitle(two, true), "Delta Cp (negative up) against x/c");
  assert.strictEqual(c.chartTitle([], true), "Delta Cp (negative up) against x/c");
  assert.strictEqual(c.chartTitle(undefined), "Delta Cp against x/c");
});

test("T1736, T2872: the chart as an SVG file, exact", async () => {
  const c = (await chart()) as Chart & {
    CHART_LINES: string[];
    linesSvg(lines: unknown, title: string, size?: unknown, flip?: boolean): string;
    chartFile(
      lines: unknown,
      heading: string,
      title: string,
      colours?: unknown,
      size?: unknown,
      flip?: boolean,
    ): string;
  };
  const lines = [
    {
      label: 'A "B" & <C>',
      points: [
        [0, 1],
        [1, 0],
      ],
    },
  ];
  const colours = {
    background: " #1e1e1e",
    text: "rgba(204, 204, 204, 0.7)",
    blue: "#3794ff",
    orange: "#d18616",
    green: "#89d185",
    purple: "rgb(177 128 215 / 50%)",
    border: "#2b2b2b",
    faint: "#9d9d9d",
  };
  const want = [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<svg xmlns="http://www.w3.org/2000/svg" width="360" height="194" viewBox="0 0 360 194">',
    "<style>",
    "svg { font: 11px sans-serif; fill: rgba(204, 204, 204, 0.7); color: rgba(204, 204, 204, 0.7); }",
    ".grid { stroke: rgba(204, 204, 204, 0.7); stroke-opacity: 0.14; fill: none; }",
    ".axis { stroke: rgba(204, 204, 204, 0.7); stroke-opacity: 0.6; fill: none; }",
    ".name { font-size: 12px; }",
    ".chart { font-size: 10px; fill: #9d9d9d; }",
    ".frame { fill: none; stroke: #2b2b2b; }",
    ".zero { stroke: #9d9d9d; stroke-dasharray: 3 3; }",
    ".line { fill: none; stroke-width: 1.5; }",
    ".line-0 .line { stroke: #3794ff; } .line-0 .dots, text.line-0 { fill: #3794ff; }",
    ".line-1 .line { stroke: #d18616; } .line-1 .dots, text.line-1 { fill: #d18616; }",
    ".line-2 .line { stroke: #89d185; } .line-2 .dots, text.line-2 { fill: #89d185; }",
    ".line-3 .line { stroke: rgb(177 128 215 / 50%); } .line-3 .dots, text.line-3 { fill: rgb(177 128 215 / 50%); }",
    "</style>",
    '<rect width="100%" height="100%" fill="#1e1e1e"/>',
    '<text x="12" y="22" font-size="14" font-weight="bold">a &lt;b&gt;, case 1</text>',
    '<svg y="34" class="chart" width="360" height="160" viewBox="0 0 360 160" role="img" aria-label="one &quot;t&quot;"><title>one &quot;t&quot;</title>' +
      '<rect class="frame" x="30" y="30" width="300" height="100"/>' +
      '<line class="zero" x1="30" y1="130" x2="330" y2="130"/>' +
      '<g class="line-0"><path class="line" d="M 30 30 L 330 130"/><g class="dots">' +
      '<circle cx="30" cy="30" r="2"><title>A &quot;B&quot; &amp; &lt;C&gt;: x/c 0.000, Delta Cp 1</title></circle>' +
      '<circle cx="330" cy="130" r="2"><title>A &quot;B&quot; &amp; &lt;C&gt;: x/c 1.000, Delta Cp 0</title></circle></g></g>' +
      '<text x="30" y="144">0</text><text x="330" y="144" text-anchor="end">1</text>' +
      '<text x="180" y="156" text-anchor="middle">x/c</text>' +
      '<text x="26" y="34" text-anchor="end">1</text><text x="26" y="130" text-anchor="end">0</text>' +
      '<text x="30" y="22">one &quot;t&quot;</text></svg>',
    "</svg>",
    "",
  ].join("\n");
  assert.strictEqual(c.chartFile(lines, "a <b>, case 1", 'one "t"', colours), want);
  // Every drawn line of the panel's chart is in the file, flipped too, with its legend.
  const four = ["a", "b", "c", "d"].map((label, k) => ({
    label,
    points: [
      [0, k + 1],
      [1, -k],
    ],
  }));
  const body = (svg: string) => svg.slice(svg.indexOf('<rect class="frame"'), svg.indexOf("</svg>"));
  const flipped = c.chartFile(four, "h", "t", colours, undefined, true);
  assert.strictEqual(body(flipped), body(c.linesSvg(four, "t", undefined, true)));
  assert.strictEqual(flipped.match(/<text class="line-/g)?.length, 4);
  // T3890: with room for it: 34 pixels of heading, the chart's 160 and 4 lines of 12 and 4 below.
  assert.ok(flipped.includes('width="360" height="246" viewBox="0 0 360 246"'), flipped);
  // A colour a theme doesn't have, or that isn't one, is the light page's.
  const plain = c.chartFile(lines, "h", "t");
  const names = ["background", "text", ...c.CHART_LINES];
  for (const odd of [undefined, "", "  ", "red; } </style><script>", 'x"', 7]) {
    const all = Object.fromEntries(names.map((n) => [n, odd]));
    assert.strictEqual(c.chartFile(lines, "h", "t", all), plain, String(odd));
  }
  for (const colour of ["#ffffff", "#333333", "#1a85ff", "#d18616", "#388a34", "#652d90"]) {
    assert.ok(plain.includes(colour), colour);
  }
  assert.ok(!plain.includes("var("));
  // A long heading widens the file.
  assert.ok(c.chartFile(lines, "h".repeat(60), "t").includes('width="564" height="194"'));
  assert.strictEqual(c.chartFile([{ label: "a", points: [] }], "h", "t"), "");
});

// T2671: a shear curve's own axes, and its dots' rows in the stations table.
test("a line with its own axes", async () => {
  const c = (await chart()) as Chart & {
    addedLine(lines: unknown, line: unknown): { label: string }[];
    chartText(lines: unknown): string;
    chartTitle(lines: unknown, flip?: boolean): string;
    dotTarget(lines: unknown, k: number, dot?: number): unknown;
    dotTitle(label: string, p: number[], axes?: unknown): string;
    linesRange(lines: unknown): unknown;
    linesSvg(lines: unknown, title: string): string;
  };
  const shear = (label: string, y = "shear") => ({
    label,
    points: [
      [0, 0.5],
      [-1, 0],
    ],
    axes: { x: "2y/Bref", y },
    stations: { table: `Shear and bending: ${label}`, column: 1 },
  });
  const strip = { label: "Wing strip 1", points: [[0.1, 1]], table: "Delta Cp: Wing", row: 0 };
  const labels = (lines: unknown, line: unknown) => c.addedLine(lines, line).map((l) => l.label);
  // Only lines of the same axes share the plot.
  assert.deepStrictEqual(labels([strip], shear("Wing")), ["Wing"]);
  assert.deepStrictEqual(labels([shear("Wing")], strip), ["Wing strip 1"]);
  assert.deepStrictEqual(labels([shear("Wing")], shear("Tail")), ["Wing", "Tail"]);
  assert.deepStrictEqual(labels([shear("Wing")], shear("Tail", "bending")), ["Tail"]);
  assert.deepStrictEqual(labels([shear("Wing"), shear("Tail")], shear("Wing")), ["Tail", "Wing"]);
  const two = [shear("Wing"), shear("Tail")];
  assert.strictEqual(c.chartTitle([two[0]]), "Wing: shear against 2y/Bref");
  assert.strictEqual(c.chartTitle(two, true), "shear (negative up) against 2y/Bref");
  assert.strictEqual(c.chartText(two), "2y/Bref\tWing: shear\t2y/Bref\tTail: shear\n0\t0.5\t0\t0.5\n-1\t0\t-1\t0\n");
  assert.strictEqual(c.dotTitle("Wing", [0.25, 1 / 3], two[0].axes), "Wing: 2y/Bref 0.250, shear 0.33333");
  const svg = c.linesSvg(two, "t");
  assert.ok(svg.includes('text-anchor="middle">2y/Bref</text>'));
  assert.ok(svg.includes("<title>Tail: 2y/Bref -1.000, shear 0</title>"));
  assert.ok(!svg.includes("Cp"));
  // The left half's stations reach -1.
  assert.ok(svg.includes(">-1</text>"));
  // Each dot is a row of the stations table; no such dot, none.
  assert.deepStrictEqual(c.dotTarget(two, 1, 1), { table: "Shear and bending: Tail", column: 1, row: 1 });
  assert.strictEqual(c.dotTarget(two, 1, 2), null);
  assert.strictEqual(c.dotTarget(two, 1, -1), null);
  assert.strictEqual(c.dotTarget(two, 2, 0), null);
  // T3254: a downwash curve's dots name their strips' rows, in two tables.
  const dots = [
    { table: "Strips: Stab (YDUP)", row: 14 },
    { table: "Strips: Stab", row: 0 },
  ];
  const wash = { label: "Stab from Wing", points: two[0].points, axes: { x: "2y/Bref", y: "flow deg" }, dots };
  assert.deepStrictEqual(c.dotTarget([wash], 0, 0), { ...dots[0], column: 0 });
  assert.deepStrictEqual(c.dotTarget([wash], 0, 1), { ...dots[1], column: 0 });
  assert.strictEqual(c.dotTarget([wash], 0, 2), null);
  assert.strictEqual(c.dotTarget([wash], 0, -1), null);
  // T3891: the line starts anew at the dot after a gap, the compared run's too when it has as many dots.
  const gone = {
    ...wash,
    points: [
      [-3, 1],
      [-2, 2],
      [2, 2],
      [3, 1],
    ],
    gap: 2,
  };
  const drawn = (l: object) => [...c.linesSvg([l], "t").matchAll(/<path class="(\w+)" d="([^"]+)"/g)];
  const pieces = (l: object) => drawn(l).map((m) => [m[1], m[2].replace(/[^ML]/g, "")]);
  assert.deepStrictEqual(pieces(gone), [["line", "MLML"]]);
  assert.deepStrictEqual(pieces({ ...gone, was: { name: "w", points: gone.points } }), [
    ["was", "MLML"],
    ["line", "MLML"],
  ]);
  assert.deepStrictEqual(pieces({ ...gone, was: { name: "w", points: gone.points.slice(1) } })[0], ["was", "MLL"]);
  assert.deepStrictEqual(pieces({ ...gone, gap: undefined }), [["line", "MLLL"]]);
  assert.strictEqual(c.linesSvg([gone], "t").match(/<circle /g)?.length, 4);
  // Its strips fill the chart's width, wherever they stand; one alone is in the middle.
  const at = (...xs: number[]) => ({ ...wash, points: xs.map((x) => [x, 2]) });
  assert.deepStrictEqual(c.linesRange([at(12, 30)]), { xmin: 12, xmax: 30, ymin: 0, ymax: 2 });
  assert.deepStrictEqual(c.linesRange([at(-0.4, 0.4), at(-0.6, 0.2)]), { xmin: -0.6, xmax: 0.4, ymin: 0, ymax: 2 });
  assert.deepStrictEqual(c.linesRange([at(7)]), { xmin: 6.5, xmax: 7.5, ymin: 0, ymax: 2 });
  assert.deepStrictEqual(c.linesRange([two[0]]), { xmin: -1, xmax: 1, ymin: 0, ymax: 0.5 });
});

// T2671: the ends of the axis up were cut off at the chart's left edge.
test("the axis up has room for its longest number", async () => {
  const c = (await chart()) as Chart & { linesSvg(lines: unknown, title: string): string };
  const ends = (points: number[][]) => {
    const svg = c.linesSvg([{ label: "a", points }], "t");
    const labels = [...svg.matchAll(/<text x="([\d.]+)" y="(?:34|130)" text-anchor="end">([^<]*)<\/text>/g)];
    assert.strictEqual(labels.length, 2, svg);
    const frame = Number(/class="frame" x="(\d+)" y="30" width="(\d+)"/.exec(svg)?.[1]);
    const width = Number(/class="frame" x="(\d+)" y="30" width="(\d+)"/.exec(svg)?.[2]);
    // The frame ends where it did, and the line starts and ends on it.
    assert.strictEqual(frame + width, 330);
    assert.ok(svg.includes(` d="M ${frame} `) && svg.includes(" L 330 "), svg);
    for (const [, x, text] of labels) {
      assert.strictEqual(Number(x), frame - 4);
      // 10 px type is 6 px a character.
      assert.ok(Number(x) - 6 * text.length >= 0, `${text} at ${x}`);
    }
    return [frame, ...labels.map((l) => l[2])];
  };
  assert.deepStrictEqual(ends([[0, 4.25], [1, 0]]), [30, "4.25", "0"]); // prettier-ignore
  assert.deepStrictEqual(ends([[0, 0.1236753], [1, -0.1236753]]), [42, "0.124", "-0.124"]); // prettier-ignore
  assert.deepStrictEqual(ends([[0, -8.25109e-7], [1, 0]]), [54, "0", "-8.25e-7"]); // prettier-ignore
});

// T3650: vanilla's strips with the pressures of both sides (`volar pressures`' numbers, checked by lsp_run.rs).
test("the pressures of a strip's two sides", async () => {
  type Line = { label: string; points: number[][]; lower?: number[][]; axes?: object; was?: object };
  const c = (await chart()) as Chart & {
    rowLine(t: unknown, row: number, other?: string): Line & { sides?: { upper: number[][]; lower: number[][] } };
    hasSides(lines: unknown): boolean;
    sideLines(lines: unknown): Line[];
    dotVortex(l: unknown, dot: number): number;
    linesSvg(lines: unknown, title: string, size?: unknown, flip?: boolean): string;
    chartText(lines: unknown): string;
    chartTitle(lines: unknown, flip?: boolean): string;
    chartFile(lines: unknown, heading: string, title: string): string;
  };
  const read = (file: string) => JSON.parse(fs.readFileSync(path.join(path.dirname(FIXTURE), file), "utf8"));
  const [result, pressures] = [read("vanilla-dcp.json"), read("vanilla-pressures.json")];
  const strips = result.cases[0].surfaces[0].strips;
  const cp = pressures.cases[0].surfaces[0].strips.map((s: { pressure: unknown }) => s.pressure);
  strips.forEach((s: Record<string, unknown>, k: number) => (s.pressure = cp[k]));
  // One strip has none, one a null among them, one a number too few.
  strips[2].pressure = null;
  strips[3].pressure = { ...cp[3], lower: [null, ...cp[3].lower.slice(1)] };
  strips[4].pressure = { ...cp[4], upper: cp[4].upper.slice(1) };
  const answer = { schema: 1, ok: true, result, error: null, stale: false } as RunAnswer;
  const results = resultTables(answer, 1);
  const table = (title: string, r = results) => r.tables.find((x) => x.title === title);
  const t = table("Delta Cp: Wing");
  const pairs = (k: number, side: "upper" | "lower") =>
    strips[k].x_c.map((x: number, i: number) => [x, cp[k][side][i]]);
  assert.deepStrictEqual(
    t?.sides?.map((s) => s !== null),
    strips.map((_: unknown, k: number) => k < 2 || k > 4),
  );
  for (const k of [0, 1, 11]) {
    assert.deepStrictEqual(t?.sides?.[k], { upper: pairs(k, "upper"), lower: pairs(k, "lower") });
  }
  // Only the surface that has them; a sorted table keeps each row's own.
  assert.strictEqual(table("Delta Cp: H-stab")?.sides, undefined);
  const turned = [...strips.keys()].reverse();
  const sorted = orderedResults(results, new Map([["Delta Cp: Wing", turned]]));
  assert.deepStrictEqual(table("Delta Cp: Wing", sorted)?.sides, [...(t?.sides ?? [])].reverse());

  const lines = [0, 11].map((k) => c.rowLine({ ...t, was: t?.points }, k, "run case 2"));
  assert.ok(c.hasSides(lines));
  assert.ok(!c.hasSides([c.rowLine(t, 2)]) && !c.hasSides([]));
  const drawn = c.sideLines([...lines, c.rowLine(t, 2)]);
  const axes = { x: "x/c", y: "Cp" };
  assert.deepStrictEqual(
    drawn.map((l) => [l.label, l.points, l.lower, l.axes, l.was]),
    [
      ["Wing strip 1", pairs(0, "upper"), pairs(0, "lower"), axes, undefined],
      ["Wing strip 12", pairs(11, "upper"), pairs(11, "lower"), axes, undefined],
      ["Wing strip 3 (no pressures)", [], undefined, axes, undefined],
    ],
  );
  assert.ok(lines[0].was !== undefined, "the charted lines keep theirs");
  assert.deepStrictEqual(
    [0, 7, 8, 15, -1].map((dot) => c.dotVortex(drawn[0], dot)),
    [0, 7, 0, 7, -1],
  );
  assert.strictEqual(c.dotVortex(lines[0], 9), 9);
  assert.strictEqual(c.dotVortex(undefined, 9), 9);

  // Suction up: the upper side's lowest Cp is at the top, the lower side's highest at the bottom, dashed.
  const one = drawn.slice(0, 1);
  const title = c.chartTitle(one, true);
  assert.strictEqual(title, "Wing strip 1: Cp (negative up) against x/c");
  const svg = c.linesSvg(one, title, undefined, true);
  const [low, high] = [Math.min(...cp[0].upper), Math.max(...cp[0].lower)];
  const dots = [...svg.matchAll(/<circle cx="([\d.]+)" cy="([\d.]+)" r="2"><title>([^<]*)</g)];
  assert.strictEqual(dots.length, 16);
  dots.forEach(([, , y, text], i) => {
    const [side, k] = [i < 8 ? "upper" : "lower", i % 8] as const;
    assert.ok(Math.abs(Number(y) - (30 + ((cp[0][side][k] - low) / (high - low)) * 100)) < 0.006, `${side} ${k}`);
    const at = `x/c ${strips[0].x_c[k].toFixed(3)}, Cp ${Number(cp[0][side][k].toPrecision(5))}`;
    assert.strictEqual(text, `Wing strip 1, ${side} side: ${at}`);
  });
  assert.strictEqual(svg.match(/<path class="line"/g)?.length, 1);
  assert.strictEqual(svg.match(/<path class="line lower"/g)?.length, 1);
  assert.ok(svg.includes(">Dashed: lower side</text>"));
  // The file has the dashes; a Delta Cp chart's has none.
  assert.ok(c.chartFile(one, "h", title).includes(".lower { stroke-dasharray: 5 3; }"));
  assert.ok(!c.chartFile(lines, "h", "t").includes("lower"));
  // Copy data: a pair of columns for each side.
  const text = c.chartText(drawn).split("\n");
  assert.strictEqual(
    text[0],
    [1, 12]
      .flatMap((n) => ["upper", "lower"].map((side) => `x/c\tWing strip ${n}, ${side} side: Cp`))
      .concat("x/c\tWing strip 3 (no pressures): Cp")
      .join("\t"),
  );
  strips[0].x_c.forEach((x: number, i: number) => {
    const want = [0, 11].flatMap((k) => [strips[k].x_c[i], cp[k].upper[i], strips[k].x_c[i], cp[k].lower[i]]);
    assert.deepStrictEqual(text[i + 1].split("\t"), [...want.map(String), "", ""], String(x));
  });
});
