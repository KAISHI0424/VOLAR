// T3103: what the Copy buttons write, read as a spreadsheet reads a paste,
// gives back every cell: tabs and line ends separate, a `"` at a cell's
// start quotes, an apostrophe there marks text (and isn't shown), and a
// cell that would be a formula fails the test.

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";
import type { RunAnswer } from "../commands/report";
import { captionLines, copiedTable, resultTables, tableText, type Table } from "../panels/results-tables";

const ROOT = path.resolve(__dirname, "..", "..");
const RUNS = path.join(ROOT, "..", "..", "crates", "volar-lsp", "tests", "run");
const load = async <T>(name: string): Promise<T> =>
  (await import(pathToFileURL(path.join(ROOT, "media", `${name}.js`)).href)) as T;

/** The cells a spreadsheet makes of the pasted `text`. */
function pasted(text: string): string[][] {
  const rows: string[][] = [[]];
  let at = 0;
  while (at < text.length) {
    let cell = "";
    if (text[at] === '"') {
      // Quoted: up to the next single `"`, whatever is between.
      for (at += 1; at < text.length && (text[at] !== '"' || text[at + 1] === '"'); at += 1) {
        cell += text[at];
        at += text[at] === '"' ? 1 : 0;
      }
      at += 1;
    }
    const end = text.slice(at).search(/[\t\r\n]|$/);
    cell += text.slice(at, at + end);
    at += end;
    assert.ok(!formula(cell), `a formula: ${cell}`);
    rows[rows.length - 1].push(cell.replace(/^'/, ""));
    if (/[\r\n]/.test(text[at] ?? "")) {
      at += text.startsWith("\r\n", at) ? 1 : 0;
      rows.push([]);
    } else if (text[at] === "\t" && at + 1 === text.length) {
      rows[rows.length - 1].push("");
    }
    at += 1;
  }
  // A paste's last line end begins no row.
  return rows[rows.length - 1].length === 0 ? rows.slice(0, -1) : rows;
}

/** Whether a spreadsheet works `cell` out: it begins as a formula and is no number. */
function formula(cell: string): boolean {
  if (/^[=@]/.test(cell)) {
    return true;
  }
  const number = cell.replace(/ ?%$/, "");
  return (
    /^[+-]./.test(cell) && !/^[+-](Infinity|NaN)$/.test(cell) && (/\s/.test(number) || Number.isNaN(Number(number)))
  );
}

/** A cell as it reads after the paste: on one line, without an apostrophe of its own at the start. */
const shown = (cell: string) => cell.replace(/\s*[\t\r\n]+\s*/g, " ").replace(/^'/, "");

/** What `tableText(t)` should read as. */
const wanted = (t: Table): string[][] =>
  [[t.title], t.columns, ...t.rows, ...captionLines(t).map((l) => [l])].map((r) => r.map(shown));

/** Text with every character a spreadsheet, a tab-separated table or a number gives a meaning. */
function randomCell(next: () => number): string {
  const parts = [
    "=",
    "+",
    "-",
    "@",
    '"',
    "'",
    "\t",
    "\n",
    "\r\n",
    " ",
    "%",
    ".",
    "e",
    "E",
    "1",
    "20",
    "a",
    "(",
    ",",
    "NaN",
    "é",
  ];
  return Array.from({ length: Math.floor(next() * 7) }, () => parts[Math.floor(next() * parts.length)]).join("");
}

/** Seeded numbers from 0 to 1 (mulberry32). */
function random(seed: number): () => number {
  let a = seed;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

test("the reader: separators, quotes, apostrophes and formulas", () => {
  assert.deepStrictEqual(pasted("a\tb\n1\t\n"), [
    ["a", "b"],
    ["1", ""],
  ]);
  assert.deepStrictEqual(pasted("a\r\n\r\n'=1\r-2 %"), [["a"], [""], ["=1"], ["-2 %"]]);
  assert.deepStrictEqual(pasted('"a\tb\n""c"" d"\t2\n'), [['a\tb\n"c" d', "2"]]);
  // A name with one quote takes the rest of the table with it.
  assert.deepStrictEqual(pasted('"Wing\t1\nTail\t2\n'), [["Wing\t1\nTail\t2\n"]]);
  for (const text of ["=1", "@a", "a\t-b", "+1 a", "-1-1", "--1"]) {
    assert.throws(() => pasted(text), /a formula/, text);
  }
});

test("the results tables' Copy reads back cell for cell", () => {
  let tables = 0;
  for (const name of fs.readdirSync(RUNS).filter((n) => n.endsWith(".json"))) {
    const answer = JSON.parse(fs.readFileSync(path.join(RUNS, name), "utf8")) as RunAnswer;
    const results = resultTables(answer, 1);
    for (const t of results.tables) {
      assert.deepStrictEqual(pasted(tableText(t)), wanted(t), `${name}: ${t.title}`);
      const copied = pasted(copiedTable(results, t, "text"));
      assert.deepStrictEqual(copied.slice(-wanted(t).length), wanted(t), `${name}: ${t.title}`);
      tables += 1;
    }
  }
  assert.ok(tables > 50, `${tables} tables`);
});

test("random tables read back cell for cell, from every Copy button", async () => {
  const { previewText } = await load<{ previewText(t: { header: string[]; rows: string[][] }): string }>("sweep-form");
  const { chartText } = await load<{ chartText(lines: unknown): string }>("chart");
  const next = random(3103);
  const cells = (n: number) => Array.from({ length: n }, () => randomCell(next));
  for (let k = 0; k < 4000; k += 1) {
    const [across, down] = [1 + Math.floor(next() * 4), 1 + Math.floor(next() * 4)];
    const columns = cells(across);
    const rows = Array.from({ length: down }, () => cells(across));
    const t: Table = { title: randomCell(next), columns, rows, caption: randomCell(next) };
    assert.deepStrictEqual(pasted(tableText(t)), wanted(t), JSON.stringify(t));
    const preview = pasted(previewText({ header: columns, rows }));
    assert.deepStrictEqual(
      preview,
      [columns, ...rows].map((r) => r.map(shown)),
      JSON.stringify(rows),
    );
    const lines = columns.map((label) => ({ label, points: [[0.5, -1e-7]] }));
    const [head, values] = pasted(chartText(lines));
    assert.deepStrictEqual(
      head,
      columns.flatMap((c) => ["x/c", shown(c)]),
    );
    assert.deepStrictEqual(
      values,
      columns.flatMap(() => ["0.5", "-1e-7"]),
    );
  }
});
