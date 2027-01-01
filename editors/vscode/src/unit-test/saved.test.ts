// T3156: src/commands/saved.ts: what a saved answer is, which run cases of two go together, and the panel's tables of them.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";

import type { RunAnswer } from "../commands/report";
import { besideSaved, casePairs, savedAnswer, savedCases, type Saved } from "../commands/saved";
import { allCasesSolveJson, extraJsonFiles, resultTables, solveJsonText } from "../panels/results-tables";

const RUNS = path.join(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run");
const read = (name: string): unknown => JSON.parse(fs.readFileSync(path.join(RUNS, `${name}.json`), "utf8"));

/** A recorded run with vanilla's surfaces, which the record leaves out and a solve always gives. */
function load(name: string): RunAnswer {
  type Whole = { result: { cases: object[] } };
  const run = read(name) as RunAnswer & Whole;
  const { surfaces } = (read("vanilla-strip-table") as Whole).result.cases[0] as { surfaces: unknown };
  return { ...run, result: { ...run.result, cases: run.result.cases.map((c) => ({ ...c, surfaces })) } };
}

function saved(name: string, text: string | undefined, beside = {}): Saved {
  const s = savedCases(name, text ?? "", beside);
  assert.ok(!("error" in s), JSON.stringify(s));
  return s;
}

test("a run saved and read back shows the same tables", () => {
  const modes = (read("bd-modes") as { modes: unknown }).modes;
  for (const run of [load("bd"), { ...load("bd"), modes } as RunAnswer]) {
    const file = "/w/bd-case-1.volar-solve.json";
    const beside = besideSaved(file);
    assert.deepStrictEqual(beside, {
      derivatives: "/w/bd-case-1.volar-derivs.json",
      modes: "/w/bd-case-1.volar-modes.json",
    });
    const extra = new Map(extraJsonFiles(run, file).map((f) => [f.path, f.text]));
    const s = saved("bd-case-1.volar-solve.json", solveJsonText(run), {
      derivatives: extra.get(beside.derivatives),
      modes: extra.get(beside.modes),
    });
    const { answer, n } = savedAnswer(s, 0);
    assert.strictEqual(n, 1);
    assert.ok(resultTables(run, 1).tables.length > 5);
    assert.deepStrictEqual(resultTables(answer, n), resultTables(run, 1));
  }
  assert.deepStrictEqual(besideSaved("C:\\w\\out.JSON"), {
    derivatives: "C:\\w\\out.volar-derivs.json",
    modes: "C:\\w\\out.volar-modes.json",
  });
});

test("the answers beside a file count for their own case alone", () => {
  const run = load("bd");
  const other = { cases: [{ case: 7 }] };
  const s = saved("a.json", solveJsonText(run), { derivatives: JSON.stringify(other), modes: "cut {" });
  assert.deepStrictEqual(Object.keys(savedAnswer(s, 0).answer), ["schema", "ok", "result", "error", "stale"]);
});

test("the run cases that go together", () => {
  const [one, two] = [load("bd"), load("bd-2")];
  const both = saved(
    "all.json",
    allCasesSolveJson([
      { n: 1, answer: one },
      { n: 2, answer: two },
    ]),
  );
  const [first, second] = [saved("1.json", solveJsonText(one)), saved("2.json", solveJsonText(two))];
  // One of each: whatever their numbers.
  assert.deepStrictEqual(casePairs(first, second), [[0, 0]]);
  assert.deepStrictEqual(casePairs(both, second), [[1, 0]]);
  assert.deepStrictEqual(casePairs(second, both), [[0, 1]]);
  assert.deepStrictEqual(casePairs(both, both), [
    [0, 0],
    [1, 1],
  ]);
  const three = { ...both, cases: both.cases.map((c) => ({ ...c, case: 3 })) };
  assert.deepStrictEqual(casePairs(both, three), []);
  assert.strictEqual(savedAnswer(both, 1).n, 2);
  assert.deepStrictEqual(resultTables(savedAnswer(both, 1).answer, 2), resultTables(savedAnswer(second, 0).answer, 2));
});

test("a file of another kind, in the words of volar compare", () => {
  const wrong = { error: "x.json is not a `volar solve --json` file" };
  const modes = JSON.stringify((read("bd-modes") as { modes: unknown }).modes);
  for (const text of ["{}", "[]", "3", "null", '{"cases": 1}', '{"cases": [{"case": 1}]}', modes]) {
    assert.deepStrictEqual(savedCases("x.json", text), wrong, text.slice(0, 40));
  }
  assert.deepStrictEqual(savedCases("x.json", '{"cases": []}'), { error: "x.json holds no solved run case" });
  for (const text of ["", "{", "Lref = 1"]) {
    assert.deepStrictEqual(savedCases("x.json", text), { error: "x.json is not a JSON file" });
  }
  // Those words are the program's.
  const rust = fs.readFileSync(path.join(RUNS, "..", "..", "..", "volar-cli", "src", "compare.rs"), "utf8");
  for (const words of [
    "{name} is not a JSON file",
    "{name} is not a `volar solve --json` file",
    "{name} holds no solved run case",
    "the two files have no run case of the same number",
  ]) {
    assert.ok(rust.includes(words), words);
  }
});
