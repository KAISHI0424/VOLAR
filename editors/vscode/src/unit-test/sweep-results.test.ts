// T1617: the sweep editor's results (media/sweep-results.js) on two CSV
// files that `volar sweep` wrote for vanilla.avl (sweep-results/): grid.csv
// (alpha x Mach with a derived Cref) and failed.csv (Mach 1.1 at two of its
// four points): the table, its orders, and the plot's lines are exact.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { pathToFileURL } from "url";
import { differencesFileName, plotFileName } from "../panels/file-names";

interface Row {
  row: number;
  cells: string[];
}
interface Table {
  header: string[];
  rows: Row[];
  error?: string;
}
type Sort = { column: number; down: boolean } | null;
type Columns = { parameters: number; inputs: number } | null;
interface Line {
  label: string;
  points: number[][];
  joined: boolean;
  corners?: [number, number][][];
}
interface Marks {
  value: number | null;
  dots: { x: number; y: number; line: number; row: number; text: string }[];
}
interface Results {
  MAX_ROWS: number;
  MAX_LINES: number;
  readResults(text: string): Table;
  cellText(cell: string): string;
  nextSort(sort: Sort, column: number): Sort;
  sortedRows(rows: Row[], sort: Sort): Row[];
  resultRanges(table: Table): ({ text: string; low: number[]; high: number[]; note: string | null } | null)[];
  filteredResults(
    table: Table,
    filter: string,
  ): {
    table: Table & { own?: Table; theirs?: Table };
    note: string;
    where: string[] | null;
  };
  inputColumns(header: string[], answer: unknown): Columns;
  largestChanges(
    table: Partial<Table> & { own?: Table; theirs?: Table },
    inputs: number,
  ): { name: string; largest: object | null }[];
  comparedTable(
    table: Table,
    inputs: number,
    csv: string,
    other: { csv: string | null; text: string | null; error: string | null },
  ): Partial<Table> & { name: string; own?: Table; theirs?: Table };
  theirsKey(theirs: { name: string }): string;
  decimal(x: number): string;
  differencesCsv(table: { header: string[]; rows: Row[] }): string;
  plotColumns(table: Table, columns: Columns): { across: number[]; up: number[] };
  stallCorners(points: number[][]): ([number, number] | null)[];
  minusCorners(points: number[][], own: Partial<Line>, theirs: Partial<Line>): [number, number][][];
  plotLines(table: Table, columns: Columns, x: number, y: number): Line[];
  ticks(from: number, to: number): number[];
  reachMarks(reply: unknown, lines: Line[], x: string, y: string): Marks | null;
  bestMarks(reply: unknown, lines: Line[], x: string, y: string): Marks["dots"];
  allMarks(reached: Marks | null, best: Marks["dots"]): Marks | null;
  plotSvg(
    lines: Line[],
    x: string,
    y: string,
    size?: object,
    marks?: Marks | null,
    theirs?: { name: string; lines: Line[] } | null,
  ): string;
  plotFile(
    lines: Line[],
    x: string,
    y: string,
    heading: string,
    colours?: Record<string, string>,
    notes?: unknown[],
    marks?: Marks | null,
    theirs?: { name: string; lines: Line[] } | null,
  ): string;
  FILE_LINES: string[];
  resultsCaption(reply: unknown, table: Partial<Table>, minus?: string | null): string;
  plotNote(columns: Columns, lines: Line[] | null): string;
}

const ROOT = path.resolve(__dirname, "..", "..");

async function results(): Promise<Results> {
  return (await import(pathToFileURL(path.join(ROOT, "media", "sweep-results.js")).href)) as Results;
}

const text = (name: string) =>
  fs.readFileSync(path.join(ROOT, "src", "unit-test", "sweep-results", `${name}.csv`), "utf8").replace(/\r\n/g, "\n");

const answer = (paths: string[], derived: string[] = []) => ({
  sweep: { parameters: paths.map((p) => ({ path: p })), derived: derived.map((d) => ({ path: d })) },
});

test("the CSV's cells, as in the file, with either line end", async () => {
  const r = await results();
  for (const name of ["grid", "failed"]) {
    const t = r.readResults(text(name));
    // The error texts here hold no comma, so the cells are the lines' split.
    const lines = text(name).trimEnd().split("\n");
    assert.strictEqual(t.header.join(","), lines[0]);
    assert.deepStrictEqual(
      t.rows,
      lines.slice(1).map((l, k) => ({ row: k + 1, cells: l.split(",") })),
    );
    assert.deepStrictEqual(r.readResults(text(name).replace(/\n/g, "\r\n")), t);
    assert.deepStrictEqual(r.readResults(text(name).trimEnd()), t);
  }
  const grid = r.readResults(text("grid"));
  assert.deepStrictEqual([grid.rows.length, grid.header.length], [6, 11]);
  // An error text may hold commas.
  assert.deepStrictEqual(r.readResults("alpha,CL,error\n2,,no, trim\n").rows, [
    { row: 1, cells: ["2", "", "no, trim"] },
  ]);
  assert.deepStrictEqual(r.readResults("alpha,CL,error\n"), { header: ["alpha", "CL", "error"], rows: [] });
  for (const bad of ["", "alpha,CL\n1,2\n", "error\n"]) {
    assert.deepStrictEqual(r.readResults(bad), { error: "not a CSV that volar sweep wrote" });
  }
  assert.deepStrictEqual(r.readResults("alpha,CL,error\n1,2,\n1,2\n"), { error: "line 3 does not fit the header" });
  assert.deepStrictEqual(r.readResults("alpha,CL,error\n\n1,2,\n"), { error: "line 2 does not fit the header" });
});

test("cells show 6 digits; texts and empty cells stay", async () => {
  const r = await results();
  const cases = [
    ["0.4614772902079589", "0.461477"],
    ["-0.00000000000000005551115123125783", "-5.55112e-17"],
    ["0.42000000000000004", "0.42"],
    ["4", "4"],
    // T3579: from 1e16 on with an exponent, and with all their digits in older files.
    ["1.2345678e300", "1.23457e+300"],
    ["12345678" + "0".repeat(293), "1.23457e+300"],
    ["-1e16", "-10000000000000000"],
    ["inf", "inf"],
    ["-inf", "-inf"],
    ["", ""],
    ["NaN", "NaN"],
    ["Mach 1.1 is outside", "Mach 1.1 is outside"],
  ];
  assert.deepStrictEqual(
    cases.map(([c]) => r.cellText(c)),
    cases.map(([, want]) => want),
  );
});

test("a cell and the programs round to six digits alike", async () => {
  const r = await results();
  // The programs' side of the same file: volar-io's text.rs (T3869).
  const file = path.resolve(ROOT, "..", "..", "tests", "data", "sweep-where", "six-digits.txt");
  const rows = fs.readFileSync(file, "utf8").trim().split("\n");
  assert.strictEqual(rows.length, 19);
  for (const row of rows) {
    const [cell = "", want = ""] = row.split(" ");
    assert.strictEqual(Number(r.cellText(cell)), Number(want), row);
  }
});

test("the table sorts by any column: up, down, then the file's order", async () => {
  const r = await results();
  assert.deepStrictEqual(r.nextSort(null, 3), { column: 3, down: false });
  assert.deepStrictEqual(r.nextSort({ column: 3, down: false }, 3), { column: 3, down: true });
  assert.strictEqual(r.nextSort({ column: 3, down: true }, 3), null);
  assert.deepStrictEqual(r.nextSort({ column: 3, down: true }, 1), { column: 1, down: false });

  const grid = r.readResults(text("grid"));
  const order = (rows: Row[], column: number, down: boolean) => r.sortedRows(rows, { column, down }).map((x) => x.row);
  assert.strictEqual(r.sortedRows(grid.rows, null), grid.rows);
  const at = (name: string) => grid.header.indexOf(name);
  // Mach 0, 0.3 by turns: equal values keep the file's order both ways.
  assert.deepStrictEqual(order(grid.rows, at("Mach"), false), [1, 3, 5, 2, 4, 6]);
  assert.deepStrictEqual(order(grid.rows, at("Mach"), true), [2, 4, 6, 1, 3, 5]);
  // Numbers, not letters: -1.1e-16 before -5.6e-17 before 2.5e-32.
  assert.deepStrictEqual(order(grid.rows, at("Cm"), false), [3, 1, 2, 6, 5, 4]);
  assert.deepStrictEqual(order(grid.rows, -1, true), [6, 5, 4, 3, 2, 1]);
  assert.deepStrictEqual(order(grid.rows, -1, false), [1, 2, 3, 4, 5, 6]);
  // Failed rows have no CL: last either way.
  const failed = r.readResults(text("failed"));
  const cl = failed.header.indexOf("CL");
  assert.deepStrictEqual(order(failed.rows, cl, false), [1, 3, 2, 4]);
  assert.deepStrictEqual(order(failed.rows, cl, true), [3, 1, 2, 4]);
  // By error text: the rows that failed first.
  assert.deepStrictEqual(order(failed.rows, failed.header.length - 1, false), [2, 4, 1, 3]);
  // The rows given stay as they are.
  assert.deepStrictEqual(
    failed.rows.map((x) => x.row),
    [1, 2, 3, 4],
  );
});

test("the columns the plot offers", async () => {
  const r = await results();
  const grid = r.readResults(text("grid"));
  const columns = r.inputColumns(grid.header, answer(["alpha", "Mach"], ["Cref"]));
  assert.deepStrictEqual(columns, { parameters: 2, inputs: 3 });
  assert.deepStrictEqual(r.plotColumns(grid, columns), { across: [0, 1, 2], up: [3, 4, 5, 6, 7, 8, 9] });
  // A trim target's column; and a sweep file edited since the run.
  assert.deepStrictEqual(r.inputColumns(["target(CL)", "CD", "error"], answer(["CL"])), { parameters: 1, inputs: 1 });
  for (const other of [answer(["alpha"], ["Cref"]), answer(["Mach", "alpha"], ["Cref"]), answer([]), null]) {
    assert.strictEqual(r.inputColumns(grid.header, other), null);
  }
  assert.strictEqual(r.inputColumns(["alpha", "error"], answer(["alpha"])), null);
  // One value only, and an output no row has.
  const one = r.readResults("alpha,Mach,CL,CD,error\n1,0,0.5,,\n1,0.2,NaN,,\n");
  assert.deepStrictEqual(r.plotColumns(one, { parameters: 2, inputs: 2 }), { across: [1], up: [2] });
  // A cell without a value (NaN, a mode that is neutral there) has no dot.
  assert.deepStrictEqual(r.plotLines(one, { parameters: 2, inputs: 2 }, 1, 2), [
    { label: "", points: [[0, 0.5, 1]], joined: true },
  ]);
});

test("the plot's lines: one for each set of the other parameters", async () => {
  const r = await results();
  const grid = r.readResults(text("grid"));
  const columns = { parameters: 2, inputs: 3 };
  assert.deepStrictEqual(r.plotLines(grid, columns, 0, 3), [
    {
      label: "Mach 0",
      points: [
        [0, 0.4614772902079589, 1],
        [2, 0.6359400627496627, 3],
        [4, 0.8083619514000704, 5],
      ],
      joined: true,
    },
    {
      label: "Mach 0.3",
      points: [
        [0, 0.48004194747215145, 2],
        [2, 0.6615170486979054, 4],
        [4, 0.8408942310468721, 6],
      ],
      joined: true,
    },
  ]);
  assert.deepStrictEqual(
    r.plotLines(grid, columns, 1, 4).map((l) => [l.label, l.points]),
    [
      ["alpha 0", [[0, 0.006246405591699165, 1], [0.3, 0.0067436224886947265, 2]]], // prettier-ignore
      ["alpha 2", [[0, 0.012167175202459182, 3], [0.3, 0.013141601946612739, 4]]], // prettier-ignore
      ["alpha 4", [[0, 0.019922948998852916, 5], [0.3, 0.02152798863548401, 6]]], // prettier-ignore
    ],
  );
  // The failed points are left out: Mach 0.2's line only.
  const failed = r.readResults(text("failed"));
  assert.deepStrictEqual(r.plotLines(failed, { parameters: 2, inputs: 2 }, 0, 2), [
    {
      label: "Mach 0.2",
      points: [
        [2, 0.6469112247330293, 1],
        [4, 0.822316297448972, 3],
      ],
      joined: true,
    },
  ]);
});

test("parameters that all move with each point: one line, or a cloud", async () => {
  const r = await results();
  const table = (rows: number[][]) =>
    r.readResults(["alpha,Mach,CL,error", ...rows.map((v) => `${v.join(",")},`), ""].join("\n"));
  const columns = { parameters: 2, inputs: 2 };
  const down = r.plotLines(table([[3, 0.1, 6], [2, 0.2, 5], [1, 0.3, 4]]), columns, 0, 2); // prettier-ignore
  assert.deepStrictEqual(down, [{ label: "", points: [[1, 4, 3], [2, 5, 2], [3, 6, 1]], joined: true }]); // prettier-ignore
  const random = r.plotLines(table([[3, 0.1, 6], [1, 0.2, 5], [2, 0.3, 4]]), columns, 0, 2); // prettier-ignore
  assert.deepStrictEqual(random, [{ label: "", points: [[1, 5, 2], [2, 4, 3], [3, 6, 1]], joined: false }]); // prettier-ignore
  // One parameter: a line however its values are ordered; no name needed.
  const one = r.readResults("alpha,CL,error\n2,5,\n1,4,\n");
  assert.deepStrictEqual(r.plotLines(one, { parameters: 1, inputs: 1 }, 0, 1), [
    { label: "", points: [[1, 4, 2], [2, 5, 1]], joined: true }, // prettier-ignore
  ]);
  assert.deepStrictEqual(r.plotLines(r.readResults("alpha,CL,error\n2,,no\n"), { parameters: 1, inputs: 1 }, 0, 1), []);
});

test("round values for the axes", async () => {
  const r = await results();
  assert.deepStrictEqual(r.ticks(0, 4), [0, 1, 2, 3, 4]);
  assert.deepStrictEqual(r.ticks(0.4614, 0.8409), [0.5, 0.6, 0.7, 0.8]);
  assert.deepStrictEqual(r.ticks(-0.3, 0.3), [-0.2, 0, 0.2]);
  assert.deepStrictEqual(r.ticks(1e-9, 6e-9), [1e-9, 2e-9, 3e-9, 4e-9, 5e-9, 6e-9]);
  assert.deepStrictEqual(r.ticks(1200, 5200), [2000, 3000, 4000, 5000]);
  assert.deepStrictEqual(r.ticks(3, 3), [3]);
  // T4016: values a few units in the last place apart, whose ticks never ended.
  const close = [
    [2.916169601958001, 2.9161696019580017],
    [1, 1 + Number.EPSILON],
    [-3.0000000000000013, -3],
    [1e9, 1e9 + 2 ** -22],
    [5e-17, 5e-17 * (1 + 4 * Number.EPSILON)],
  ];
  for (const [from, to] of close) {
    assert.ok(to > from);
    assert.deepStrictEqual(r.ticks(from, to), [from]);
  }
  assert.ok(r.ticks(1, 1 + 1e-10).length >= 2, "close, and not round-off");
  for (let k = 0; k < 200; k++) {
    const from = Math.sin(k * 7.3) * 10 ** ((k % 13) - 6);
    const to = from + (1.01 + Math.cos(k * 3.1)) * 10 ** ((k % 11) - 5);
    const t = r.ticks(from, to);
    assert.ok(t.length >= 2 && t.length <= 6, `${from} ${to}: ${t.length}`);
    const slack = (to - from) * 1e-6;
    assert.ok(t[0] >= from - slack && t[t.length - 1] <= to + slack, `${from} ${to}: ${t.join(" ")}`);
  }
});

test("T4016: a column of one value but for round-off is a level line in the middle", async () => {
  const r = await results();
  const [low, high] = [2.916169601958001, 2.9161696019580017];
  for (const lifts of [
    [low, high],
    [-low, -high],
    [low, low],
  ]) {
    const csv = `X_cg,CL,error\n0.6,${lifts[1]},\n0.65,${lifts[0]},\n`;
    const lines = r.plotLines(r.readResults(csv), { parameters: 1, inputs: 1 }, 0, 1);
    const svg = r.plotSvg(lines, "X_cg", "CL");
    const heights = [...svg.matchAll(/<circle cx="[^"]+" cy="([^"]+)"/g)].map((m) => Number(m[1]));
    assert.deepStrictEqual(heights, [146, 146], svg.slice(0, 300));
    const ticks = [...svg.matchAll(/text-anchor="end">([^<]+)</g)].map((m) => Number(m[1]));
    assert.ok(ticks.length >= 3 && ticks.every((t) => Math.abs(t / lifts[0] - 1) <= 0.051), `${ticks.join(" ")}`);
  }
});

test("the plot's markup: where the points are, their hover, no markup from names", async () => {
  const r = await results();
  const lines = r.plotLines(r.readResults(text("grid")), { parameters: 2, inputs: 3 }, 0, 3);
  const svg = r.plotSvg(lines, "alpha", "CL");
  // 560 x 320 with 70, 16, 16 and 44 around: x over [70, 544], y over [276, 16];
  // CL from row 1's to row 6's.
  assert.ok(svg.includes('aria-label="CL against alpha"'));
  const dots = [...svg.matchAll(/<circle cx="([\d.]+)" cy="([\d.]+)" r="3" data-row="(\d)">/g)];
  const [lo, hi] = [0.4614772902079589, 0.8408942310468721];
  const want = lines.flatMap((l) =>
    l.points.map(([x, y, row]) => [70 + (x / 4) * 474, 276 - ((y - lo) / (hi - lo)) * 260, row]),
  );
  assert.strictEqual(dots.length, 6);
  dots.forEach((d, k) => {
    assert.ok(Math.abs(Number(d[1]) - want[k][0]) <= 0.005 && Math.abs(Number(d[2]) - want[k][1]) <= 0.005, d[0]);
    assert.strictEqual(Number(d[3]), want[k][2]);
  });
  assert.ok(svg.includes("<title>Mach 0.3: alpha 2, CL 0.661517 (row 4)</title>"), svg);
  assert.strictEqual((svg.match(/<path /g) ?? []).length, 2);
  // A cloud has no path; no points, no plot; at most MAX_LINES lines.
  assert.ok(!r.plotSvg([{ label: "", points: [[1, 2, 1], [2, 1, 2]], joined: false }], "x", "y").includes("<path")); // prettier-ignore
  assert.strictEqual(r.plotSvg([], "x", "y"), "");
  const many = Array.from({ length: r.MAX_LINES + 2 }, (_, k) => ({
    label: `${k}`,
    points: [[0, k, 1]],
    joined: true,
  }));
  assert.strictEqual((r.plotSvg(many, "x", "y").match(/<circle /g) ?? []).length, r.MAX_LINES);
  // A single point sits in the middle; a name's markup is text.
  const single = r.plotSvg([{ label: "<b>", points: [[5, 5, 1]], joined: true }], '"x"', "a&b");
  assert.ok(single.includes('cx="307" cy="146"') && !single.includes("<b>") && single.includes("a&amp;b"), single);
  assert.ok(!single.includes("NaN"));
});

test("T3027: where the output reaches the value asked for, on the plot", async () => {
  const r = await results();
  const lines = r.plotLines(r.readResults(text("grid")), { parameters: 2, inputs: 3 }, 0, 3);
  const row = (n: number, at: number | null, before: number | null, parameter = "alpha") => ({
    row: n,
    parameters: {},
    outputs: {},
    between: { parameter, at, before },
  });
  const answer = (rows: object[], more: object = {}) => ({
    csv: "/w/grid.csv",
    first: { column: "CL", value: 0.6, per: "Mach", rows, unreached: [], ...more },
    error: null,
  });
  // Mach 0's between rows 1 and 3, Mach 0.3's between rows 2 and 4 (each line's rows in the file's order).
  const rows = lines.map((l) => l.points.map((p) => p[2]));
  assert.deepStrictEqual(rows, [
    [1, 3, 5],
    [2, 4, 6],
  ]);
  const both = answer([row(3, 1.5, 1), row(4, 1.25, 2)]);
  const marks = r.reachMarks(both, lines, "alpha", "CL");
  assert.deepStrictEqual(marks, {
    value: 0.6,
    dots: [
      { x: 1.5, y: 0.6, line: 0, row: 3, text: "Mach 0: CL reaches 0.6 at alpha = 1.5" },
      { x: 1.25, y: 0.6, line: 1, row: 4, text: "Mach 0.3: CL reaches 0.6 at alpha = 1.25" },
    ],
  });
  const svg = r.plotSvg(lines, "alpha", "CL", undefined, marks);
  const [lo, hi] = [0.4614772902079589, 0.8408942310468721];
  const y = Number((276 - ((0.6 - lo) / (hi - lo)) * 260).toFixed(2));
  assert.ok(svg.includes(`<line class="reach" x1="70" y1="${y}" x2="544" y2="${y}"/>`), svg);
  assert.ok(
    svg.includes(`<g class="line-1"><circle class="reached" cx="${(70 + (1.25 / 4) * 474).toFixed(2)}" cy="${y}"`),
  );
  // The rest of the plot is as without them.
  const plain = r.plotSvg(lines, "alpha", "CL");
  assert.strictEqual(svg.replace(/<line class="reach" .*(?=<text x="307")/, ""), plain);
  const file = r.plotFile(lines, "alpha", "CL", "h", {}, [], marks);
  checkXml(file);
  assert.ok(file.includes('class="reached"') && /\.reach \{ stroke: [^}]*stroke-dasharray: 5 4; \}/.test(file));

  // A row that is past the value at once: its own point; the value off the axes: no line.
  const past = r.reachMarks(answer([row(1, 0, null)], { value: 0.1 }), lines, "alpha", "CL");
  assert.deepStrictEqual([past?.dots[0].x, past?.dots[0].y], [0, lo]);
  const off = r.plotSvg(lines, "alpha", "CL", undefined, past);
  assert.ok(!off.includes('class="reach"') && off.includes('class="reached"'));
  // Never reached between the axes' ends: the line alone.
  assert.deepStrictEqual(r.reachMarks(answer([]), lines, "alpha", "CL"), { value: 0.6, dots: [] });
  // Another output or parameter, no finite place, a row not drawn, a refusal, nothing asked: nothing.
  for (const none of [
    r.reachMarks(both, lines, "alpha", "CD"),
    r.reachMarks(both, lines, "Mach", "CL"),
    r.reachMarks(answer([row(3, 0.2, 1, "Mach")], { per: "beta" }), lines, "alpha", "CL"),
    r.reachMarks(answer([row(3, null, 1)]), lines, "alpha", "CL"),
    r.reachMarks(answer([row(99, 1, 98)]), lines, "alpha", "CL"),
    r.reachMarks({ csv: "x", first: null, error: "no" }, lines, "alpha", "CL"),
    r.reachMarks(null, lines, "alpha", "CL"),
  ]) {
    assert.strictEqual(none, null);
  }
});

/** The tags of `xml` opened and closed in pairs, with every attribute quoted: throws when they are not. */
function checkXml(xml: string): void {
  const body = xml.replace(/^<\?xml [^?]*\?>\n/, "");
  const open: string[] = [];
  let at = 0;
  for (const m of body.matchAll(/<(\/?)([a-z]+)((?: [\w:-]+="[^"<]*")*)(\/?)>/gi)) {
    assert.ok(!/[<>]/.test(body.slice(at, m.index)), `a stray bracket before ${m[0]}`);
    at = m.index + m[0].length;
    if (m[1] === "/") {
      assert.strictEqual(open.pop(), m[2], m[0]);
    } else if (m[4] === "") {
      open.push(m[2]);
    }
  }
  assert.deepStrictEqual([open, body.slice(at).trim()], [[], ""]);
  assert.ok(!/&(?!(amp|lt|gt|quot);)/.test(body), "every & is an entity");
}

test("T2832: the plot as a file", async () => {
  const r = await results();
  const t = r.readResults(text("grid"));
  const columns = r.inputColumns(t.header, answer(["alpha", "Mach"], ["Cref"]));
  const [x, y] = [t.header.indexOf("alpha"), t.header.indexOf("CL")];
  const lines = r.plotLines(t, columns, x, y);
  const colours = { blue: "#010203", orange: "rgb(1, 2, 3)", background: "#111111", text: "#eeeeee" };
  const file = r.plotFile(lines, "alpha", "CL", "grid.csv: CL against alpha", colours);
  checkXml(file);
  // Its points and axes are the plot's own.
  const inner = r.plotSvg(lines, "alpha", "CL").replace(/^<svg /, "");
  assert.ok(file.includes(inner), "the plot itself");
  for (const name of ["grid.csv: CL against alpha", ">alpha</text>", ">CL</text>", "● Mach 0<", "● Mach 0.3<"]) {
    assert.ok(file.includes(name), name);
  }
  for (const rule of [".line-0 path { fill: none; stroke: #010203;", ".line-1 circle { fill: rgb(1, 2, 3); }"]) {
    assert.ok(file.includes(rule), rule);
  }
  assert.ok(file.includes('<rect width="100%" height="100%" fill="#111111"/>') && !file.includes("var(--"));
  // One line has no name to list; markup in a name is text; no point, no file.
  const one = r.plotFile([{ label: "", points: [[1, 2, 1]], joined: true }], "x", "y", "h");
  checkXml(one);
  assert.ok(!one.includes("●"));
  const odd = r.plotFile([{ label: '<b> & "c"', points: [[1, 2, 1]], joined: true }], "<x>", "a&b", "1 < 2");
  checkXml(odd);
  assert.ok(odd.includes("● &lt;b&gt; &amp; &quot;c&quot;<"));
  assert.strictEqual(r.plotFile([], "x", "y", "h"), "");
  // The editor's own colours, in its order.
  assert.deepStrictEqual(
    r.FILE_LINES.map((c) => `var(--vscode-charts-${c})`),
    /LINE_COLOURS = \[([^\]]*)\]/
      .exec(fs.readFileSync(path.join(ROOT, "src", "panels", "sweep.ts"), "utf8"))?.[1]
      .split(", ")
      .map((c) => `var(--vscode-charts-${c.replace(/"/g, "")})`),
  );
  assert.strictEqual(r.FILE_LINES.length, r.MAX_LINES);
});

test("the captions and notes", async () => {
  const r = await results();
  const caption = (name: string) =>
    r.resultsCaption({ csv: `/w/${name}.csv`, text: text(name) }, r.readResults(text(name)));
  assert.strictEqual(caption("grid"), "grid.csv: 6 rows, 0 failed");
  assert.strictEqual(caption("failed"), "failed.csv: 4 rows, 2 failed");
  assert.strictEqual(
    r.resultsCaption({ csv: "C:\\w\\out.csv", text: "x" }, r.readResults("x")),
    "No results: out.csv: not a CSV that volar sweep wrote",
  );
  const long = `alpha,CL,error\n${"1,2,\n".repeat(r.MAX_ROWS + 1)}`;
  assert.strictEqual(
    r.resultsCaption({ csv: "out.csv", text: long }, r.readResults(long)),
    "out.csv: 501 rows, 0 failed; the first 500 shown",
  );
  assert.strictEqual(
    r.resultsCaption({ csv: "/w/out.csv", text: null, error: "out.csv is not written yet: run the sweep" }, {}),
    "No results: out.csv is not written yet: run the sweep",
  );
  assert.strictEqual(r.resultsCaption(null, {}), "No results: no answer");
  const lines = (n: number) => Array.from({ length: n }, () => ({ label: "", points: [], joined: true }));
  const columns = { parameters: 1, inputs: 1 };
  assert.strictEqual(r.plotNote(columns, lines(r.MAX_LINES)), "");
  assert.strictEqual(r.plotNote(columns, lines(r.MAX_LINES + 1)), "1 more line is not drawn.");
  assert.strictEqual(r.plotNote(columns, lines(r.MAX_LINES + 2)), "2 more lines are not drawn.");
  assert.strictEqual(r.plotNote(columns, null), "No plot: no parameter has two values with a result.");
  assert.strictEqual(
    r.plotNote(null, null),
    "No plot: the CSV's columns are not this sweep file's. Run the sweep again.",
  );
});

test("T2832: the name offered for a saved plot", () => {
  assert.strictEqual(plotFileName("out.csv", "CL"), "out-CL.svg");
  assert.strictEqual(plotFileName("a.b.CSV", "FT.CLtot"), "a.b-FT.CLtot.svg");
  assert.strictEqual(plotFileName("out", "target(CL)/x"), "out-target-CL-x.svg");
  assert.strictEqual(plotFileName("out.csv", "()"), "out-plot.svg");
});

test("T3163: the least or greatest value found, on the plot", async () => {
  const r = await results();
  const lines = r.plotLines(r.readResults(text("grid")), { parameters: 2, inputs: 3 }, 0, 3);
  const best = (rows: number[], more: object = {}) => ({
    csv: "/w/grid.csv",
    best: { column: "CL", greatest: false, per: "Mach", rows: rows.map((row) => ({ row })), ...more },
    error: null,
  });
  const at = (line: number, row: number) => lines[line].points.find((p) => p[2] === row) as number[];
  // One row of each Mach number's line.
  const dots = r.bestMarks(best([1, 6]), lines, "alpha", "CL");
  assert.deepStrictEqual(
    dots.map((d) => [d.x, d.y, d.line, d.row]),
    [
      [at(0, 1)[0], at(0, 1)[1], 0, 1],
      [at(1, 6)[0], at(1, 6)[1], 1, 6],
    ],
  );
  assert.match(dots[0].text, /^Mach 0: CL is least, 0\.\d+ at alpha = 0$/);
  assert.match(dots[1].text, /^Mach 0\.3: CL is least, 0\.\d+ at alpha = 4$/);
  assert.match(r.bestMarks(best([5], { greatest: true }), lines, "alpha", "CL")[0].text, /: CL is greatest, /);
  // Rings with the row's place, and no line across.
  const plain = r.plotSvg(lines, "alpha", "CL");
  const svg = r.plotSvg(lines, "alpha", "CL", undefined, r.allMarks(null, dots));
  assert.strictEqual(svg.match(/<circle class="reached best" [^>]*r="7" data-row="(1|6)">/g)?.length, 2);
  assert.ok(!svg.includes('class="reach"'));
  assert.strictEqual(svg.replace(/<g class="line-\d"><circle class="reached best" .*?<\/g>/g, ""), plain);
  // With the other question's marks: both.
  const reached = { value: 0.6, dots: [{ x: 1.5, y: 0.6, line: 0, row: 3, text: "t" }] };
  const both = r.allMarks(reached, dots);
  assert.deepStrictEqual(both, { value: 0.6, dots: [...reached.dots, ...dots] });
  const file = r.plotFile(lines, "alpha", "CL", "h", {}, [], both);
  checkXml(file);
  assert.strictEqual(file.match(/class="reached"/g)?.length, 1);
  assert.strictEqual(file.match(/class="reached best"/g)?.length, 2);
  assert.ok(file.includes('class="reach"') && file.includes("g circle.best { fill: none; }"));
  // T3303: a dashed ring between the rows, on the parabola through the three.
  const own = lines[0].points.map((p) => [...p]);
  const [a, b, c] = own;
  const bend = (k: number) => a[1] + (k - a[0]) * 0.1 + (k - a[0]) * (k - c[0]) * 0.7;
  const bent = [{ ...lines[0], points: own.map(([k, , row]) => [k, bend(k), row] as unknown as Line["points"][0]) }];
  const turn = (a[0] + c[0]) / 2 - 0.1 / 1.4;
  const between = { parameter: "alpha", at: turn, value: bend(turn), beside: [a[2], c[2]], why: null };
  const found = (more: object) =>
    r.bestMarks(best([], { rows: [{ row: b[2], between: { ...between, ...more } }] }), bent, "alpha", "CL");
  const [ring, dashed] = found({});
  assert.deepStrictEqual([ring.x, dashed.x, dashed.y, dashed.row, dashed.line], [b[0], turn, bend(turn), b[2], 0]);
  assert.ok(bend(turn) < Math.min(...own.map((p) => bend(p[0]))), "below every dot");
  assert.match(
    dashed.text,
    /^Mach 0: CL is least between the rows, .* at alpha = .*, on the parabola through rows \d+, \d+, \d+$/,
  );
  const picture = r.plotSvg(bent, "alpha", "CL", undefined, r.allMarks(null, [ring, dashed]));
  const [, top] = /class="frame" x="\d+" y="(\d+)"/.exec(picture) ?? [];
  const height = Number(/class="frame"[^>]* height="([\d.]+)"/.exec(picture)?.[1]);
  const [, cy] = /class="reached best between" [^>]*cy="([\d.]+)"/.exec(picture) ?? [];
  assert.strictEqual(Number(cy), Number(top) + height, "the lowest place of the frame");
  checkXml(r.plotFile(bent, "alpha", "CL", "h", {}, [], r.allMarks(null, [ring, dashed])));
  // At an end, on a flat top, an infinite value or against another parameter: the row's ring alone.
  for (const none of [{ beside: null, why: "an end" }, { value: null }, { parameter: "Mach" }]) {
    assert.deepStrictEqual(found(none), [ring]);
  }
  // Another output, a row not drawn, no row, a refusal, nothing asked: nothing.
  for (const none of [
    r.bestMarks(best([1]), lines, "alpha", "CD"),
    r.bestMarks(best([99]), lines, "alpha", "CL"),
    r.bestMarks(best([]), lines, "alpha", "CL"),
    r.bestMarks({ csv: "x", best: null, error: "no" }, lines, "alpha", "CL"),
    r.bestMarks(null, lines, "alpha", "CL"),
  ]) {
    assert.deepStrictEqual(none, []);
  }
  assert.strictEqual(r.allMarks(null, []), null);
});

test("T2987: each column's range over the rows with a number, and the rows of its ends", async () => {
  const r = await results();
  const table = r.readResults(
    [
      "alpha,Mach,CL,CD,Cm,error",
      "0,0.3,0.5,1e-3,,",
      "2,0.3,,,,no, trim",
      // Reads as row 1's CL does, to 6 digits.
      "4,0.3,0.50000001,-2.5,NaN,",
      "-6,0.3,-0.25,1e-3,7,",
      "8,0.3,0.1,0,,",
      "",
    ].join("\n"),
  );
  const want = [
    { text: "-6 to 8", low: [4], high: [5], note: "low: row 4, high: row 5" },
    { text: "0.3", low: [], high: [], note: null },
    { text: "-0.25 to 0.5", low: [4], high: [1, 3], note: "low: row 4, high: rows 1 and 3" },
    { text: "-2.5 to 0.001", low: [3], high: [1, 4], note: "low: row 3, high: rows 1 and 4" },
    // One number is no range; the errors are texts.
    null,
    null,
  ];
  assert.deepStrictEqual(r.resultRanges(table), want);
  // The table's order changes nothing but the rows' order.
  const down = { ...table, rows: r.sortedRows(table.rows, { column: 0, down: true }) };
  assert.deepStrictEqual(r.resultRanges(down)[2]?.high.sort(), [1, 3]);
  // Three rows, and more than are worth naming.
  const many = (n: number) => r.readResults(`a,CL,error\n${"1,2,\n".repeat(n)}1,3,\n`);
  assert.strictEqual(r.resultRanges(many(3))[1]?.note, "low: rows 1, 2 and 3, high: row 4");
  assert.strictEqual(r.resultRanges(many(11))[1]?.note, "low: 11 rows, high: row 12");
  // Every row counts, also those past the ones shown.
  assert.deepStrictEqual(r.resultRanges(many(r.MAX_ROWS))[1]?.high, [r.MAX_ROWS + 1]);
  assert.deepStrictEqual(r.resultRanges(r.readResults("alpha,CL,error\n")), [null, null, null]);
});

test("T3077: the filter keeps the rows with the numbers, or the error, asked for", async () => {
  const r = await results();
  const table = r.readResults(
    [
      "alpha,Mach,CL,CLa,trim(flap a),error",
      "0,0.3,0.5,5.1,1,",
      "2,0.3,0.7,5,-2,",
      "4,0.3,,,,Trim did not converge",
      "0,0.6,0.55,NaN,3,",
      "2,0.6,0.30000001,6,-1e-3,",
      "4,0.6,,,,no polar, at 0.6",
      "",
    ].join("\n"),
  );
  for (const [filter, rows] of [
    ["CL > 0.5", [2, 4]],
    ["cl>=0.5", [1, 2, 4]],
    ["CL = 0.3", [5]],
    ["Mach=.3", [1, 2, 3]],
    ["CLa<6", [1, 2]],
    ["CLa <= 6.", [1, 2, 5]],
    // Every condition fits, whatever stands between them.
    ["Mach = 0.6 CL > 0.4", [4]],
    ["Mach = 0.6, CL > 0.4", [4]],
    ["Mach=0.6,CL>0.4 and alpha<1", [4]],
    ["alpha > 0 alpha < 4", [2, 5]],
    // A column with a space in its name, a power, the row numbers and any number of a row.
    ["trim(flap a) > -2e-3", [1, 4, 5]],
    ["row >= 5", [5, 6]],
    ["> 5", [1, 5]],
    ["=3", [4]],
    // The errors: all, a word, two words, with a condition; the texts of the columns do not count.
    ["error", [3, 6]],
    [" ERROR ", [3, 6]],
    ["trim", [3]],
    ["no polar, at", [6]],
    ["Mach = 0.6 error", [6]],
    ["Mach = 0.6, error", [6]],
    ["alpha = 4 converge", [3]],
    ["alpha", []],
    ["and", []],
    ["CL > 9", []],
  ] as [string, number[]][]) {
    const got = r.filteredResults(table, filter);
    assert.deepStrictEqual(
      got.table.rows.map((row) => row.row),
      rows,
      filter,
    );
    assert.deepStrictEqual(
      got.table.rows,
      table.rows.filter((row) => rows.includes(row.row)),
    );
    assert.strictEqual(got.table.header, table.header);
    assert.strictEqual(got.note, `${rows.length} of 6 rows fit the filter.`);
  }
  // Nothing typed, and what is no filter, keep every row; the latter is told.
  for (const [filter, note] of [
    ["", ""],
    ["  ", ""],
    ["CD > 1", 'Not filtered: the results have no column "CD".'],
    ["CL > 0.5 cd<1", 'Not filtered: the results have no column "cd".'],
    ["error > 1", 'Not filtered: the results have no column "error".'],
    ["CL >", 'Not filtered: "cl >" is no condition such as CL > 0.5.'],
    ["CL > x", 'Not filtered: "cl > x" is no condition such as CL > 0.5.'],
    ["Mach = 0.3 CL == 1", 'Not filtered: "cl == 1" is no condition such as CL > 0.5.'],
    ["CL > 0.5x", 'Not filtered: "cl > 0.5x" is no condition such as CL > 0.5.'],
  ]) {
    assert.deepStrictEqual(r.filteredResults(table, filter), { table, note, where: [] }, filter);
  }
  // T3825: the conditions for `volar sweep --summary --where`, in the columns' own letters.
  for (const [filter, where] of [
    ["cl>=.5", ["CL >= 0.5"]],
    ["Mach=0.6,CL>4e-1 and alpha<1", ["Mach = 0.6", "CL > 0.4", "alpha < 1"]],
    ["trim(flap a) > -2e-3 ROW <= 5", ["trim(flap a) > -0.002", "row <= 5"]],
    ["error", null],
    ["Mach = 0.6 error", null],
    ["> 5", null],
    ["Mach = 0.6 =3", null],
  ] as [string, string[] | null][]) {
    assert.deepStrictEqual(r.filteredResults(table, filter).where, where, filter);
  }
  // Compared with another CSV, both sweeps' own rows go with the differences.
  const copy = table.rows.map((row) => row.cells.map((c, k) => (k === 2 && c !== "" ? "0.25" : c)).join(",") + "\n");
  const compared = r.comparedTable(table, 2, "/a/out.csv", {
    csv: "/a/copy.csv",
    text: `${table.header.join(",")}\n${copy.join("")}`,
    error: null,
  });
  const got = r.filteredResults(compared as Table, "CL > 0.26").table;
  const kept = [2, 4];
  const rowsOf = (t: Table | undefined) => t?.rows.map((row) => row.row);
  assert.deepStrictEqual([got, got.own, got.theirs].map(rowsOf), [kept, kept, kept]);
  assert.deepStrictEqual(
    got.theirs?.rows.map((row) => row.cells[2]),
    ["0.25", "0.25"],
  );
  // The range and the plot are of the rows left.
  const left = r.filteredResults(table, "Mach = 0.3").table;
  assert.strictEqual(r.resultRanges(left)[2]?.text, "0.5 to 0.7");
  const columns = { parameters: 2, inputs: 2 };
  assert.deepStrictEqual(r.plotColumns(left, columns).across, [0]);
  assert.deepStrictEqual(r.plotLines(left, columns, 0, 2), [
    {
      label: "",
      points: [
        [0, 0.5, 1],
        [2, 0.7, 2],
      ],
      joined: true,
    },
  ]);
});

test("T3518: a sweep's numbers minus another CSV's, at the same inputs", async () => {
  const r = await results();
  const own = r.readResults(
    [
      "alpha,geom.x,Mach,CL,CD,Cm,error",
      "0,NaN,0.3,0.5,0.25,1,",
      "2,1,0.3,0.75,,2,",
      "4,1,0.3,,,,no, trim",
      "6,1,0.3,1,2,3,",
      "",
    ].join("\n"),
  );
  const other = (text: string | null, csv = "/a/copy.csv", error: string | null = null) => ({ csv, text, error });
  const compared = (text: string) => r.comparedTable(own, 3, "/a/out.csv", other(text));
  // Other columns' order, an input apart in its last digits, an output of one file only and Windows line ends.
  const copy = [
    "Mach,alpha,geom.x,CD,CL,CDi,error",
    "0.3,0,NaN,0.5,0.25,9,",
    "0.3,2.000000001,1,1,0.75,9,",
    "0.3,4,1,1,1,9,",
    "0.3,6,1,,,,out, too",
    "",
  ];
  const { own: mine, theirs, ...differences } = compared(copy.join("\r\n"));
  assert.deepStrictEqual(differences, {
    name: "copy.csv",
    header: ["alpha", "geom.x", "Mach", "CL", "CD", "error"],
    rows: [
      { row: 1, cells: ["0", "NaN", "0.3", "0.25", "-0.25", ""] },
      { row: 2, cells: ["2", "1", "0.3", "0", "", ""] },
      { row: 3, cells: ["4", "1", "0.3", "", "", "no, trim"] },
      { row: 4, cells: ["6", "1", "0.3", "", "", "copy.csv: out, too"] },
    ],
  });
  // T3536: and each table's own numbers in the same columns, at this one's inputs.
  const columns = ["alpha", "geom.x", "Mach", "CL", "CD", "error"];
  assert.deepStrictEqual([mine?.header, theirs?.header], [columns, columns]);
  assert.deepStrictEqual(
    mine?.rows.map((row) => row.cells.slice(3)),
    [
      ["0.5", "0.25", ""],
      ["0.75", "", ""],
      ["", "", "no, trim"],
      ["1", "2", ""],
    ],
  );
  assert.deepStrictEqual(theirs?.rows, [
    { row: 1, cells: ["0", "NaN", "0.3", "0.25", "0.5", ""] },
    { row: 2, cells: ["2", "1", "0.3", "0.75", "1", ""] },
    { row: 3, cells: ["4", "1", "0.3", "1", "1", ""] },
    { row: 4, cells: ["6", "1", "0.3", "", "", "out, too"] },
  ]);
  // With itself: no difference in any row, whatever the inputs.
  for (const file of ["grid", "failed"]) {
    const written = text(file);
    const table = r.readResults(written);
    const same = r.comparedTable(table, 2, file, other(written, file));
    assert.deepStrictEqual(same.header, table.header);
    table.rows.forEach((row, i) => {
      const want = row.cells.map((c, k) => (k < 2 || k === row.cells.length - 1 || c === "" ? c : "0"));
      assert.deepStrictEqual(same.rows?.[i], { row: row.row, cells: want });
    });
  }
  // What is not compared, and why.
  const refused: [string, string][] = [
    ["alpha,Mach,CL,error\n0,0.3,1,\n", "copy.csv has no input column geom.x"],
    [copy.slice(0, 3).join("\n") + "\n", "copy.csv has 2 rows, not 4"],
    [copy.join("\n").replace("0.3,2.000000001", "0.3,2.0001"), "in row 2 alpha is 2, and 2.0001 in copy.csv"],
    [copy.join("\n").replace("0.3,0,NaN", "0.3,0,1"), "in row 1 geom.x is NaN, and 1 in copy.csv"],
    [copy.join("\n").replace("CD,CL", "a,b"), "copy.csv has none of the same outputs"],
    ["CL,CD\n1,2\n", "copy.csv: not a CSV that volar sweep wrote"],
  ];
  for (const [text, why] of refused) {
    assert.deepStrictEqual(compared(text), { name: "copy.csv", error: `Not compared: ${why}` });
  }
  const gone = other(null, "/a/copy.csv", "copy.csv is not written yet: run the sweep");
  const why = "Not compared: copy.csv is not written yet: run the sweep";
  assert.deepStrictEqual(r.comparedTable(own, 3, "/a/out.csv", gone), { name: "copy.csv", error: why });
  // A file of the same name in another folder is called by its path.
  const there = r.comparedTable(own, 3, "/a/out.csv", other(copy.join("\n"), "/b/out.csv"));
  assert.strictEqual(there.name, "/b/out.csv");
  assert.strictEqual(there.rows?.[3].cells[5], "/b/out.csv: out, too");
  const caption = r.resultsCaption({ csv: "/a/out.csv", text: "" }, there, there.name);
  assert.strictEqual(caption, "out.csv minus /b/out.csv: 4 rows, 2 failed");
});

test("T3536: another sweep's lines beside this one's", async () => {
  const r = await results();
  const line = (label: string, points: number[][], joined = true): Line => ({ label, points, joined });
  const mine = [
    line("Mach 0", [
      [0, 0, 1],
      [2, 1, 3],
    ]),
    line("Mach 0.3", [
      [0, 0.5, 2],
      [2, 2, 4],
    ]),
  ];
  // One line of the same label, in another place, and one that this sweep lacks.
  const theirs = {
    name: "a<b.csv",
    lines: [
      line("Mach 0.3", [
        [0, 0.5, 2],
        [2, 4, 4],
      ]),
      line("Mach 0.6", [[2, 3, 6]], false),
    ],
  };
  const svg = r.plotSvg(mine, "alpha", "CL", undefined, null, theirs);
  const groups = [...svg.matchAll(/<g class="([^"]*)">(.*?)<\/g>/g)].map((m) => [m[1], m[2]]);
  assert.deepStrictEqual(
    groups.map(([name]) => name),
    ["theirs line-1", "theirs", "line-0", "line-1"],
  );
  const [same, lacking, ...own] = groups.map(([, inside]) => inside);
  assert.ok(same.includes('<path stroke-dasharray="6 4" d="M '), same);
  assert.ok(same.includes("<title>a&lt;b.csv, Mach 0.3: alpha 2, CL 4 (row 4)</title>"), same);
  assert.ok(!lacking.includes("<path") && lacking.includes("a&lt;b.csv, Mach 0.6: alpha 2, CL 3 (row 6)"), lacking);
  // Their rows are another file's: a click opens none.
  assert.ok(![same, lacking].some((g) => g.includes("data-row")));
  assert.ok(own.every((g) => !g.includes("stroke-dasharray") && g.includes("data-row")));
  // One scale for both: the highest point of all is at the top, this sweep's highest halfway.
  const heights = (g: string) => [...g.matchAll(/cy="([\d.]+)"/g)].map((m) => Number(m[1]));
  const [top, bottom] = [heights(same)[1], heights(own[0])[0]];
  assert.ok(Math.abs(heights(own[1])[1] - (top + bottom) / 2) < 0.02, svg);
  // Without them nothing changes, and lines past the drawn ones have none of theirs.
  assert.strictEqual(r.plotSvg(mine, "alpha", "CL", undefined, null, null), r.plotSvg(mine, "alpha", "CL"));
  const many = Array.from({ length: r.MAX_LINES + 1 }, (_, k) => line(`Mach ${k}`, [[0, k, k + 1]]));
  const crowd = r.plotSvg(many, "alpha", "CL", undefined, null, { name: "b", lines: many });
  assert.strictEqual((crowd.match(/class="theirs /g) ?? []).length, r.MAX_LINES);
  // The file: a key after the lines' names, alone where they have none.
  const file = r.plotFile(mine, "alpha", "CL", "out.csv and a<b.csv", {}, [], null, theirs);
  assert.strictEqual(r.theirsKey(theirs), "○ dashed: a<b.csv");
  const at = (y: number) => `<text x="12" y="${y}">○ dashed: a&lt;b.csv</text>`;
  assert.ok(file.includes(at(44 + 32)), file.slice(0, 2500));
  assert.ok(file.includes("g.theirs.line-1 circle { stroke: "), file);
  const plain = [
    line("", [
      [0, 0, 1],
      [2, 1, 2],
    ]),
  ];
  const alone = r.plotFile(plain, "alpha", "CL", "x", {}, [], null, { name: "a<b.csv", lines: plain });
  assert.ok(alone.includes(at(44)) && alone.includes("<title>a&lt;b.csv: alpha 2, CL 1 (row 2)</title>"), alone);
});

test("T3542: the differences as the program's CSV", async () => {
  const r = await results();
  // The program's `csv_number` (T3866), and the same number read back.
  const texts: [number, string][] = [
    [0, "0"],
    [-0, "-0"],
    [0.5, "0.5"],
    [0.00001, "0.00001"],
    [9.999999999999999e-6, "9.999999999999999e-6"],
    [1e-7, "1e-7"],
    [-1.25e-9, "-1.25e-9"],
    [-5.551115123125783e-17, "-5.551115123125783e-17"],
    [-9999999999999998, "-9999999999999998"],
    [1e16, "1e16"],
    [1e300, "1e300"],
    [-1.5e22, "-1.5e22"],
    [123456789.125, "123456789.125"],
    [NaN, "NaN"],
  ];
  for (const [x, want] of texts) {
    assert.strictEqual(r.decimal(x), want);
    assert.ok(Object.is(Number(want), x), want);
  }
  assert.deepStrictEqual([r.decimal(Infinity), r.decimal(-Infinity)], ["inf", "-inf"]);
  const own = r.readResults("alpha,CL,CD,error\n0,0.3,NaN,\n2,0.0000001,1,\n4,,,no, trim\n6,1,1,\n");
  const copy = "alpha,CL,CD,error\n0,0.1,1,\n2,0.0000003,1,\n4,1,1,\n6,,,bad\n";
  const table = r.comparedTable(own, 1, "out.csv", { csv: "copy.csv", text: copy, error: null });
  assert.ok(table.header !== undefined && table.rows !== undefined);
  const small = r.decimal(1e-7 - 3e-7);
  const want = `alpha,CL,CD,error\n0,${0.3 - 0.1},NaN,\n2,${small},0,\n4,,,no, trim\n6,,,copy.csv: bad\n`;
  assert.strictEqual(r.differencesCsv({ header: table.header, rows: table.rows }), want);
  // T3866: byte for byte the file of `volar compare --output` (crates/volar-cli/tests/compare.rs), with
  // very small, very large and infinite numbers.
  const [first, second, program] = ["a", "b", "a-minus-b"].map((name) =>
    fs.readFileSync(path.resolve(ROOT, "..", "..", "tests", "data", "compare-numbers", `${name}.csv`), "utf8"),
  );
  const numbers = r.comparedTable(r.readResults(first), 1, "a.csv", { csv: "b.csv", text: second, error: null });
  assert.ok(numbers.header !== undefined && numbers.rows !== undefined);
  assert.strictEqual(r.differencesCsv({ header: numbers.header, rows: numbers.rows }), program);
  // T3160: each output's largest change, as `volar compare --json` gives it.
  const largest = fs.readFileSync(path.resolve(ROOT, "..", "..", "tests", "data", "compare-numbers", "largest.json"));
  assert.deepStrictEqual(r.largestChanges(numbers, 1), JSON.parse(largest.toString("utf8")));
  // Of the rows that a filter keeps; the first of equal ones; none where no row has both.
  const some = r.filteredResults(numbers as Table, "alpha >= 0 alpha < 4").table;
  assert.deepStrictEqual(r.largestChanges(some, 1), [
    { name: "e", largest: { row: 3, first: -3e16, second: 1e16, change: -4e16 } },
    { name: "CL", largest: { row: 2, first: 0.25, second: 0.25, change: 0 } },
    { name: "Cn", largest: { row: 3, first: -0.00000125, second: 0, change: -0.00000125 } },
  ]);
  const none = r.filteredResults(numbers as Table, "alpha = 6").table;
  assert.deepStrictEqual(
    r.largestChanges(none, 1).map((c) => c.largest),
    [null, null, null],
  );
  assert.strictEqual(differencesFileName("out.csv", "copy.CSV"), "out-minus-copy.csv");
  assert.strictEqual(differencesFileName("out", "a.b.csv"), "out-minus-a.b.csv");
});

// T3867: the rows of crates/volar-aero/tests/sweep_where.rs, from the same files.
test("T3867: infinite cells are filtered, sorted and plotted as the program reads them", async () => {
  const r = await results();
  const read = (name: string) =>
    fs.readFileSync(path.resolve(ROOT, "..", "..", "tests", "data", "sweep-where", name), "utf8");
  const table = r.readResults(read("cells.csv"));
  const lines = read("rows.txt").trimEnd().split("\n");
  assert.strictEqual(lines.length, 15);
  const numbers = (rows: { row: number }[]) => rows.map((row) => row.row);
  for (const line of lines) {
    const [condition, rows] = line.split(": ");
    const kept = numbers(r.filteredResults(table, condition).table.rows);
    assert.strictEqual(kept.join(" ") || "none", rows, condition);
  }
  // Sorted by `e`: -inf first and inf last of the numbers, then the row with NaN and the failed one.
  assert.deepStrictEqual(
    numbers(r.sortedRows(table.rows, { column: 2, down: false })),
    [3, 8, 10, 9, 7, 1, 6, 2, 4, 5],
  );
  assert.deepStrictEqual(numbers(r.sortedRows(table.rows, { column: 2, down: true })), [2, 6, 1, 7, 9, 10, 8, 3, 4, 5]);
  assert.deepStrictEqual(
    ["inf", "-inf", "NaN"].map((cell) => r.cellText(cell)),
    ["inf", "-inf", "NaN"],
  );
  // The range and the plot are of the finite ones.
  assert.strictEqual(r.resultRanges(table)[2]?.text, "-5 to 5");
  const columns = { parameters: 1, inputs: 1 };
  const drawn = r.plotLines(table, columns, 1, 2).flatMap((l) => l.points.map((point) => point[2]));
  assert.deepStrictEqual(drawn, [1, 10, 6, 8, 9, 7]);
});

// T3683: flap-stall.csv is docs/cli-recipes.md's flap table; `at` as
// `volar sweep --summary flap-stall.csv --first stall_margin=VALUE --per flap
// --between --json` tells it.
test("T3683: the stall margin's line drops at the stall, where Find's rings are", async () => {
  const r = await results();
  const table = r.readResults(text("flap-stall"));
  const columns = { parameters: 2, inputs: 2 };
  const margin = table.header.indexOf("stall_margin");
  const lines = r.plotLines(table, columns, 1, margin);
  assert.deepStrictEqual(
    lines.map((l) => (l.corners ?? []).flatMap((all, k) => all.map((c) => [k, c[0].toFixed(2), c[1]]))),
    [[[16, "16.61", 0]], [[15, "15.85", 0]], [[14, "14.23", 0]]],
  );
  /** The pixels between the point `at` and the path `d`. */
  const away = (d: string, [x, y]: number[]) => {
    const points = d
      .split(/[ML]/)
      .slice(1)
      .map((p) => p.trim().split(" ").map(Number));
    const each = points.slice(1).map(([bx, by], k) => {
      const [ax, ay] = points[k];
      const length = (bx - ax) ** 2 + (by - ay) ** 2;
      const t = length === 0 ? 0 : Math.max(0, Math.min(1, ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / length));
      return Math.hypot(ax + t * (bx - ax) - x, ay + t * (by - ay) - y);
    });
    return Math.min(...each);
  };
  const paths = (svg: string) => [...svg.matchAll(/<path d="([^"]*)"/g)].map((m) => m[1]);
  const straight = paths(
    r.plotSvg(
      lines.map((l) => ({ ...l, corners: undefined })),
      "alpha",
      "stall_margin",
    ),
  );
  for (const [value, found] of [
    [
      0,
      [
        [18, 16.612189504552735, 17],
        [36, 15.849142576177275, 35],
        [54, 14.234906698046341, 53],
      ],
    ],
    [
      2.5,
      [
        [15, 13.61829237526259, 14],
        [33, 12.701815811369865, 32],
        [51, 11.094007981816514, 50],
      ],
    ],
    [
      -0.5,
      [
        [18, 16.79148581607053, 17],
        [36, 15.9297239283397, 35],
        [54, 14.3458479139008, 53],
      ],
    ],
  ] as [number, number[][]][]) {
    const rows = found.map(([row, at, before]) => ({ row, between: { parameter: "alpha", at, before } }));
    const first = { column: "stall_margin", value, per: "flap", rows, unreached: [] };
    const marks = r.reachMarks({ csv: "flap-stall.csv", first, error: null }, lines, "alpha", "stall_margin");
    const svg = r.plotSvg(lines, "alpha", "stall_margin", undefined, marks);
    const rings = [...svg.matchAll(/class="reached" cx="([^"]*)" cy="([^"]*)"/g)].map((m) => [
      Number(m[1]),
      Number(m[2]),
    ]);
    assert.strictEqual(rings.length, 3);
    rings.forEach((ring, k) => {
      assert.ok(away(paths(svg)[k], ring) < 0.1, `${value}, line ${k}`);
      // Straight across the drop the ring at 0 is off the line.
      assert.ok(value !== 0 || away(straight[k], ring) > 2, `${away(straight[k], ring)}`);
    });
  }
  // The rows' own dots stay, and the saved picture has the same lines.
  const svg = r.plotSvg(lines, "alpha", "stall_margin");
  assert.strictEqual((svg.match(/<circle /g) ?? []).length, 57);
  assert.deepStrictEqual(paths(r.plotFile(lines, "alpha", "stall_margin", "h")), paths(svg));
  // Every other output goes straight from row to row, and so does a table minus itself.
  for (const name of ["CL", "stalled_strips"]) {
    const plain = r.plotLines(table, columns, 1, table.header.indexOf(name));
    assert.ok(
      plain.every((l) => !("corners" in l) && l.points.length === 19),
      name,
    );
    for (const d of paths(r.plotSvg(plain, "alpha", name))) {
      assert.strictEqual((d.match(/L/g) ?? []).length, 18);
    }
  }
  const minus = r.comparedTable(table, 2, "a.csv", { csv: "b.csv", text: text("flap-stall"), error: null }) as Table;
  for (const l of r.plotLines(minus, columns, 1, margin)) {
    assert.ok((l.corners ?? []).flat().length === 1 && (l.corners ?? []).flat()[0][1] === 0, String(l.label));
  }
});

// T3691: the recipe's table minus itself with every margin a degree of alpha earlier.
test("T3691: a difference of two margins drops where either sweep stalls", async () => {
  const r = await results();
  const table = r.readResults(text("flap-stall"));
  const columns = { parameters: 2, inputs: 2 };
  const margin = table.header.indexOf("stall_margin");
  const rows = text("flap-stall").trimEnd().split("\n");
  const cells = rows.map((l) => l.split(","));
  // Each row has the margin and the lift of the next angle of its flap, the last one its own.
  const early = cells.map((c, k) => {
    const next = k > 0 && cells[k + 1]?.[0] === c[0] ? cells[k + 1] : c;
    return [...c.slice(0, 2), ...next.slice(2)].join(",");
  });
  const other = { csv: "early.csv", text: `${early.join("\n")}\n`, error: null };
  const minus = r.comparedTable(table, 2, "a.csv", other) as Table & { own: Table; theirs: Table };
  const lines = r.plotLines(minus, columns, 1, margin);
  const [own, theirs] = [minus.own, minus.theirs].map((t) => r.plotLines(t, columns, 1, margin));
  /** The line at `x`, worked out from its points and corners in order; at a drop the value before it. */
  const value = (l: Line, x: number) => {
    const all = l.points.flatMap((p, k) => [p, ...(l.corners?.[k] ?? [])]);
    const j = all.findIndex((q) => q[0] >= x);
    const [a, b] = [all[Math.max(0, j - 1)], all[j]];
    return a[0] === b[0] ? b[1] : a[1] + ((b[1] - a[1]) * (x - a[0])) / (b[0] - a[0]);
  };
  assert.strictEqual(lines.length, 3);
  lines.forEach((l, n) => {
    const corners = (l.corners ?? []).flat();
    const stalls = [theirs[n], own[n]].map((o) => (o.corners ?? []).flat()[0][0]);
    assert.ok(Math.abs(stalls[1] - stalls[0] - 1) < 1e-9, String(stalls));
    assert.deepStrictEqual(
      corners.map((c) => c[0]),
      stalls,
    );
    // Between the two stalls one sweep is past its drop and the other is not.
    const middle = (stalls[0] + stalls[1]) / 2;
    assert.ok(value(l, middle) > 1, String(value(l, middle)));
    for (let x = 0; x <= 18; x += 0.05) {
      assert.ok(Math.abs(value(l, x) - (value(own[n], x) - value(theirs[n], x))) < 1e-9, `${l.label} at ${x}`);
    }
  });
  const svg = r.plotSvg(lines, "alpha", "stall_margin");
  for (const [, d] of svg.matchAll(/<path d="([^"]*)"/g)) {
    assert.strictEqual((d.match(/L/g) ?? []).length, 20);
  }
  // The other outputs' differences go straight.
  assert.ok(r.plotLines(minus, columns, 1, table.header.indexOf("CL")).every((l) => !("corners" in l)));
});

test("T3691: the corners of a difference of two lines", async () => {
  const r = await results();
  const line = (ys: (number | null)[], corners: Record<number, [number, number]> = {}) => ({
    points: ys.flatMap((y, k) => (y === null ? [] : [[k, y, k + 1]])),
    corners: ys.flatMap((y, k) => (y === null ? [] : [corners[k] === undefined ? [] : [corners[k]]])),
  });
  const of = (a: ReturnType<typeof line>, b: ReturnType<typeof line>) =>
    r.minusCorners(
      a.points.filter((p) => b.points.some((q) => q[2] === p[2])).map(([x, y, row]) => [x, y, row]),
      a,
      b,
    );
  const own = line([2, 1, -5], { 1: [1.5, 0] });
  // Both drop between the same rows, one there, and at the same place.
  assert.deepStrictEqual(of(own, line([3, 1.5, -4], { 1: [1.75, 0] })), [
    [],
    [
      [1.5, -0.5],
      [1.75, -2.5],
    ],
    [],
  ]);
  assert.deepStrictEqual(of(own, line([2, 2, 2])), [[], [[1.5, -2]], []]);
  assert.deepStrictEqual(of(own, own), [[], [[1.5, 0]], []]);
  // A drop at the next row itself: the value before it.
  assert.deepStrictEqual(of(line([2, 1, -5], { 1: [2, 0.5] }), line([0, 0, 0])), [[], [[2, 0.5]], []]);
  // A row that one of the two lacks: straight past it.
  assert.deepStrictEqual(of(line([2, 1, -5, -6], { 1: [1.5, 0] }), line([1, 1, null, 1])), [[], [], []]);
});

test("T3683: the corners of a stall margin's line", async () => {
  const r = await results();
  const of = (...ys: number[]) => r.stallCorners(ys.map((y, k) => [k, y, k + 1]));
  const none = (n: number) => Array(n).fill(null);
  assert.deepStrictEqual(of(4, 3, 2, 1, -7, -8), [null, null, null, [4, 0], null, null]);
  // The angle down through the stall, as a sweep from the stalled side has it.
  assert.deepStrictEqual(of(-8, -7, 1, 3), [null, [1.5, 0], null, null]);
  // The line reaches 0 past the stalled row: it drops at that row.
  assert.deepStrictEqual(of(1, 2, 1.5, -3), [null, null, [3, 1], null]);
  assert.deepStrictEqual(of(2, 1, 0, -3), [null, null, [2, 0], null]);
  // One row before the stall, a margin that rose, no stall, always stalled, a stall at both ends.
  assert.deepStrictEqual(of(1, -3, -4), none(3));
  assert.deepStrictEqual(of(1, 2, -2), none(3));
  assert.deepStrictEqual(of(3, 2, 1), none(3));
  assert.deepStrictEqual(of(-3, -2, -1), none(3));
  assert.deepStrictEqual(of(-5, 1, 2, 1, -5), [[0, 0], null, null, [4, 0], null]);
  assert.deepStrictEqual(of(), []);
});
