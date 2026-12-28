// T1621, T1636: what a new run of the results panel's case is compared
// with: the run before, or a pinned baseline (src/panels/history.ts).

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import type { RunAnswer } from "../commands/report";
import { RunHistory, comparedCases, withPinned } from "../panels/history";
import { comparisonLine, resultTables, withDifferences, type Results } from "../panels/results-tables";

const FIXTURES = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run");

/** bd case 1's tables with alpha set to `alpha`. */
function bd(alpha: number): Results {
  const a = JSON.parse(fs.readFileSync(path.join(FIXTURES, "bd.json"), "utf8")) as RunAnswer;
  (a.result as { cases: { state: Record<string, number> }[] }).cases[0].state.alpha = alpha;
  return resultTables(a, 1);
}

const alphaDiff = (r: Results) => {
  const t = r.tables.find((x) => x.title === "Flight state");
  const i = t?.rows.findIndex((row) => row[0] === "Alpha") ?? -1;
  return t?.diffs?.[i]?.[1];
};

test("a pinned baseline: later runs compare with it; unpinned, with the run before", () => {
  const h = new RunHistory();
  const [r1, r2, r3, r4] = [bd(2), bd(3), bd(3.5), bd(4)];
  assert.deepStrictEqual(h.next("1 bd", r1), r1, "the first run: no differences");
  assert.strictEqual(h.pin(), true);
  assert.strictEqual(h.isPinned, true);
  assert.deepStrictEqual(h.next("1 bd", r2), withPinned(withDifferences(r2, r1), true));
  const third = h.next("1 bd", r3);
  // From the pinned first run, not the second.
  assert.deepStrictEqual(third, withPinned(withDifferences(r3, r1), true));
  assert.strictEqual(alphaDiff(third), "+1.50000");
  assert.strictEqual(third.pinned, true);
  // Clear differences keeps the pin.
  assert.deepStrictEqual(h.cleared(), withPinned(r3, true));
  assert.strictEqual(h.unpin(), true);
  assert.strictEqual(h.unpin(), false, "nothing pinned");
  const fourth = h.next("1 bd", r4);
  assert.deepStrictEqual(fourth, withDifferences(r4, r3));
  assert.strictEqual(alphaDiff(fourth), "+0.50000");
  assert.strictEqual(fourth.pinned, undefined);
});

test("another case drops the pin; a failed run keeps the last tables", () => {
  const h = new RunHistory();
  assert.strictEqual(h.pin(), false, "nothing to pin yet");
  const [r1, r2] = [bd(2), bd(3)];
  h.next("1 bd", r1);
  h.pin();
  const failed: Results = { heading: "run case 1", tables: [], error: "x", stale: false };
  assert.deepStrictEqual(h.next("1 bd", failed), withPinned(failed, true));
  assert.strictEqual(alphaDiff(h.next("1 bd", r2)), "+1.00000");
  // Case 2: fresh, unpinned.
  assert.deepStrictEqual(h.next("2 bd", r1), r1);
  assert.strictEqual(h.isPinned, false);
  assert.strictEqual(h.pin(), true);
  assert.strictEqual(alphaDiff(h.next("2 bd", r2)), "+1.00000");
  assert.strictEqual(alphaDiff(h.next("2 bd", r2)), "+1.00000", "still from the pinned run");
});

// T1642: bd case 1 compared with case 2 (10 degrees of bank;
// crates/volar-lsp/tests/run/bd-2.json): each number's difference from
// case 2's, marked with the other case.
test("one run case compared with another", () => {
  const read = (f: string, n: number) =>
    resultTables(JSON.parse(fs.readFileSync(path.join(FIXTURES, f), "utf8")) as RunAnswer, n);
  const [one, two] = [read("bd.json", 1), read("bd-2.json", 2)];
  const c = comparedCases(one, two, 2);
  assert.deepStrictEqual(c, { ...withDifferences(one, two), comparedWith: 2 });
  assert.strictEqual(c.compared, true);
  assert.strictEqual(c.heading, one.heading);
  // The bank angle differs (0 against 10 degrees): its row says so.
  const marked = c.tables.flatMap((t) => (t.diffs ?? []).flat()).filter((d) => d !== "");
  assert.ok(marked.length > 10, String(marked.length));
  // Compared with itself: nothing differs.
  const same = comparedCases(one, one, 1);
  assert.deepStrictEqual(
    same.tables.flatMap((t) => (t.diffs ?? []).flat()).filter((d) => d !== ""),
    [],
  );
});

// T1653: a comparison with another case lasts until Clear or another case.
test("the compared case stays until cleared or another case", () => {
  const h = new RunHistory();
  assert.strictEqual(h.comparing, undefined);
  assert.strictEqual(h.last, undefined);
  const [a, b] = [bd(2), bd(3)];
  h.next("1 bd", a);
  assert.deepStrictEqual(h.last, a);
  h.compareWith(2);
  assert.strictEqual(h.comparing, 2);
  assert.deepStrictEqual(h.last, a, "last keeps the comparison");
  assert.strictEqual(h.comparing, 2);
  h.next("1 bd", b);
  assert.strictEqual(h.comparing, 2, "a re-run keeps it");
  assert.deepStrictEqual(h.cleared(), b);
  assert.strictEqual(h.comparing, undefined, "Clear ends it");
  h.compareWith(3);
  h.next("2 bd", a);
  assert.strictEqual(h.comparing, undefined, "another case ends it");
});

// T2901: the other case may be another file's, until it is cleared or another case is shown.
test("a comparison with another file's case", () => {
  const h = new RunHistory();
  const file = "file:///a/b%20c.avl";
  h.next("1 bd", bd(2));
  h.compareWith(1, file);
  h.next("1 bd", bd(3));
  assert.deepStrictEqual([h.comparing, h.comparingFile], [1, file], "a re-run keeps it");
  h.compareWith(2);
  assert.deepStrictEqual([h.comparing, h.comparingFile], [2, undefined], "a case of the file itself");
  h.compareWith(1, file);
  h.cleared();
  assert.deepStrictEqual([h.comparing, h.comparingFile], [undefined, undefined]);
  h.compareWith(1, file);
  h.next("2 bd", bd(2));
  assert.deepStrictEqual([h.comparing, h.comparingFile], [undefined, undefined]);
  const back = new RunHistory();
  back.resume("1 bd", 1, file);
  assert.deepStrictEqual([back.comparing, back.comparingFile], [1, file]);
  const c = comparedCases(bd(2), bd(3), 1, "trimmed to CL 0.5", "absolute", file);
  assert.deepStrictEqual(c, {
    ...comparedCases(bd(2), bd(3), 1, "trimmed to CL 0.5"),
    comparedFile: "b c.avl",
  });
  assert.strictEqual(comparisonLine(c), "Differences from run case 1 of b c.avl, trimmed to CL 0.5");
  // T2961: it has no .run file, so it flew another's case.
  const flown = comparedCases(bd(2), bd(3), 1, undefined, "absolute", file, "bd.run and bd.mass");
  assert.strictEqual(comparisonLine(flown), "Differences from run case 1 of b c.avl with bd.run and bd.mass");
});

// T1684: the shown comparison redrawn in the other mode from the stored tables.
test("the last comparison again in the other difference mode", () => {
  const h = new RunHistory();
  const [r1, r2, r3] = [bd(2), bd(3), bd(4)];
  assert.strictEqual(h.again("relative"), undefined, "nothing run");
  h.next("1 bd", r1);
  assert.strictEqual(h.again("relative"), undefined, "the first run is not compared");
  const shown = h.next("1 bd", r2);
  assert.deepStrictEqual(h.again("absolute"), shown);
  const relative = h.again("relative");
  assert.deepStrictEqual(relative, withDifferences(r2, r1, "relative"));
  assert.strictEqual(alphaDiff(relative as Results), "+50.0%");
  // Pinned: from the pin, kept marked.
  assert.strictEqual(h.pin(), true);
  h.next("1 bd", r3);
  assert.deepStrictEqual(h.again("relative"), withPinned(withDifferences(r3, r2, "relative"), true));
  assert.strictEqual(alphaDiff(h.again("relative") as Results), "+33.3%");
  // Cleared, or another case: nothing to redraw.
  h.cleared();
  assert.strictEqual(h.again("relative"), undefined);
  h.next("1 bd", r1);
  h.next("2 bd", r2);
  assert.strictEqual(h.again("absolute"), undefined);
});

test("T2919: a comparison taken up after a restart, by the same case only", () => {
  const h = new RunHistory();
  h.resume("1 bd", 2);
  assert.strictEqual(h.comparing, 2);
  assert.deepStrictEqual(h.next("1 bd", bd(2)), bd(2), "no run before it");
  assert.strictEqual(h.comparing, 2);
  // Not over a run already shown.
  h.resume("1 bd", 3);
  assert.strictEqual(h.comparing, 2);
  const other = new RunHistory();
  other.resume("1 bd", 2);
  other.next("3 bd", bd(2));
  assert.strictEqual(other.comparing, undefined);
  const cleared = new RunHistory();
  cleared.resume("1 bd", 2);
  assert.strictEqual(cleared.cleared(), undefined);
  assert.strictEqual(cleared.comparing, undefined);
});

test("T3504: a renamed file keeps the pinned baseline and the comparison", () => {
  const h = new RunHistory();
  const [r1, r2] = [bd(2), bd(3)];
  const now = (uri: string) => ({ "file:///a b.avl": "file:///c.avl", "file:///d.avl": "file:///e.avl" })[uri] ?? uri;
  h.next("12 file:///a b.avl", r1);
  h.pin();
  h.compareWith(2, "file:///d.avl");
  h.renamed(now);
  assert.deepStrictEqual([h.comparing, h.comparingFile], [2, "file:///e.avl"]);
  assert.deepStrictEqual(h.next("12 file:///c.avl", r2), withPinned(withDifferences(r2, r1), true));
  assert.strictEqual(h.comparing, 2);
  // The old name is another file now.
  assert.deepStrictEqual(h.next("12 file:///a b.avl", r1), r1);
});
