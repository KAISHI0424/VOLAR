// T1643: the results panel's row filter (media/results-filter.js) and the
// filter box's saved state (media/results-state.js).

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { pathToFileURL } from "url";

const ROOT = path.resolve(__dirname, "..", "..");
const media = async <T>(name: string) => (await import(pathToFileURL(path.join(ROOT, "media", name)).href)) as T;

interface Condition {
  op: string;
  bound: number;
  column: string | null;
}
interface Filter {
  textColumns(rows: string[][], columns: number): boolean[];
  sortOrder(rows: string[][], column: number, descending: boolean): number[];
  normalizedFilter(f: unknown): string;
  rowShown(filter: string, title: string, name: string, cells?: string[]): boolean;
  parsedFilter(f: unknown): { name: string; value: Condition | null; values: Condition[]; extra: number };
  MAX_CONDITIONS: number;
  filterNote(filter: string, tables: { columns: string[] }[]): string;
  cellPast(cell: unknown, value: { op: string; bound: number }): boolean;
  conditionColumn(value: { column: string | null } | null, columns: string[]): number;
  unknownColumn(filter: string, tables: { columns: string[] }[]): string | null;
  shownRows(filter: string, t: { title: string; columns?: string[]; rows: string[][] }): number[];
  changedRows(t: { rows: readonly unknown[]; diffs?: unknown; unlike?: readonly number[] }): number[];
  markedParts(name: string, filter: string | undefined): { text: string; match: boolean }[];
  stripes(count: number, shown: number[]): boolean[];
  nextHeading(shown: boolean[], at: number, step: number): number;
  edgeHeading(shown: boolean[], last: boolean): number;
  topHeading(tops: number[]): number;
  nearestTitle(title: string | null, before: string[], after: string[]): string | null;
  keptTitle(
    top: string | null,
    heading: string,
    displaced: Displaced | null,
    before: string[],
    after: string[],
  ): { keep: string | null; displaced: Displaced | null };
}
interface Displaced {
  from: string;
  to: string;
  heading: string;
}
interface State {
  stateOf(
    r: unknown,
    filter?: string,
    recent?: string[],
    opened?: string[],
    top?: string | null,
    chart?: unknown,
    differences?: string,
    pinned?: string[],
    sorts?: { table: string; column: string; descending: boolean }[],
    labels?: [string, string][],
    onlyChanged?: boolean,
  ): unknown;
  restoredOnlyChanged(state: unknown): boolean;
  labelledPins(labels: [string, string][], filter: string, label: string): [string, string][];
  restoredLabels(state: unknown): [string, string][];
  MAX_LABEL: number;
  RENAME_PIN: string;
  restoredSorts(state: unknown): { table: string; column: string; descending: boolean }[];
  limitedFilters(recent: string[], pinned?: string[]): string[];
  pinnedFilters(pinned: string[], filter: string): string[];
  restoredPinned(state: unknown): string[];
  MAX_PINNED: number;
  PIN_FILTER: string;
  UNPIN_FILTER: string;
  restoredDifferences(state: unknown): string;
  restoredChart(state: unknown): { table: string; lines: { label: string; points: number[][] }[] } | null;
  restoredTop(state: unknown): string | null;
  restoredOpened(state: unknown): string[];
  restoredFilter(state: unknown): string;
  MAX_RECENT: number;
  rememberedFilters(recent: string[], filter: string, pinned?: string[]): string[];
  restoredRecent(state: unknown): string[];
  recentOptions(
    recent: unknown,
    pinned?: unknown,
    current?: string,
    labels?: [string, string][],
  ): { value: string; label: string; group?: string; title?: string }[];
  CLEAR_RECENT: string;
  recalled(recent: string[], at: number, step: number, typed: string): { at: number; filter: string } | null;
}

const NAMES = ["CL", "Cl'", "CLa", "Cla", "Cma", "CDff", "Clp", "Cnr", "e", "Xnp"];

test("rows named with the typed text, in any case", async () => {
  const f = await media<Filter>("results-filter.js");
  const shown = (filter: string) => NAMES.filter((n) => f.rowShown(filter, "ST", n));
  assert.deepStrictEqual(shown("Cl"), ["CL", "Cl'", "CLa", "Cla", "Clp"]);
  assert.deepStrictEqual(shown("cl"), shown("Cl"));
  assert.deepStrictEqual(shown("  CLA "), ["CLa", "Cla"]);
  assert.deepStrictEqual(shown("'"), ["Cl'"]);
  assert.deepStrictEqual(shown("np"), ["Xnp"]);
  assert.deepStrictEqual(shown("e"), ["e"]);
  assert.deepStrictEqual(shown("zz"), []);
  assert.deepStrictEqual(shown(""), NAMES);
  assert.deepStrictEqual(shown("   "), NAMES);
  // A table whose title holds the text keeps every row.
  assert.deepStrictEqual(
    NAMES.filter((n) => f.rowShown("deriv", "Stability derivatives (ST)", n)),
    NAMES,
  );
  assert.strictEqual(f.normalizedFilter(undefined), "");
  assert.strictEqual(f.normalizedFilter(" Cm "), "cm");
});

test("the rows of a table that show", async () => {
  const f = await media<Filter>("results-filter.js");
  const t = { title: "Forces and moments (FT)", rows: NAMES.map((n) => [n, "1.0"]) };
  assert.deepStrictEqual(f.shownRows("cl", t), [0, 1, 2, 3, 6]);
  assert.deepStrictEqual(f.shownRows("forces", t), [...NAMES.keys()]);
  assert.deepStrictEqual(f.shownRows("x", { title: "Empty", rows: [] }), []);
  assert.deepStrictEqual(f.shownRows("1.0", t), []);
});

test("the filter box's text is saved with the results", async () => {
  const s = await media<State>("results-state.js");
  const r = { heading: "h", stale: false, error: null, tables: [] };
  assert.deepStrictEqual(s.stateOf(r), { schema: 1, results: r });
  assert.deepStrictEqual(s.stateOf(r, "Cl"), { schema: 1, results: r, filter: "Cl" });
  assert.strictEqual(s.restoredFilter(s.stateOf(r, "Cl")), "Cl");
  assert.strictEqual(s.restoredFilter(s.stateOf(r)), "");
  assert.strictEqual(s.restoredFilter({ schema: 2, results: r, filter: "Cl" }), "");
  assert.strictEqual(s.restoredFilter({ schema: 1, results: r, filter: 3 }), "");
  assert.strictEqual(s.restoredFilter(undefined), "");
});

// T1683: the opened folded tables are saved with the results.
test("the opened tables are saved", async () => {
  const s = await media<State>("results-state.js");
  const r = { heading: "h", stale: false, error: null, tables: [] };
  assert.deepStrictEqual(s.stateOf(r, "", [], ["Strips: Wing"]), { schema: 1, results: r, opened: ["Strips: Wing"] });
  assert.deepStrictEqual(s.stateOf(r, "", [], []), { schema: 1, results: r });
  const saved = JSON.parse(JSON.stringify(s.stateOf(r, "Cl", ["Cl"], ["Strips: Wing", "Strips: H-stab"])));
  assert.deepStrictEqual(s.restoredOpened(saved), ["Strips: Wing", "Strips: H-stab"]);
  assert.strictEqual(s.restoredFilter(saved), "Cl");
  for (const bad of [
    undefined,
    null,
    { schema: 2, results: r, opened: ["a"] },
    { schema: 1, results: r, opened: "a" },
    { schema: 1, results: r, opened: ["a", 1] },
  ]) {
    assert.deepStrictEqual(s.restoredOpened(bad), [], JSON.stringify(bad));
  }
});

// T1685: the table at the top is saved with the results.
test("the top table is saved", async () => {
  const s = await media<State>("results-state.js");
  const r = { heading: "h", stale: false, error: null, tables: [] };
  const st = "Stability derivatives (ST)";
  assert.deepStrictEqual(s.stateOf(r, "", [], [], st), { schema: 1, results: r, top: st });
  assert.deepStrictEqual(s.stateOf(r, "", [], [], null), { schema: 1, results: r });
  assert.strictEqual(s.restoredTop(JSON.parse(JSON.stringify(s.stateOf(r, "", [], ["x"], st)))), st);
  for (const bad of [undefined, null, { schema: 2, results: r, top: st }, { schema: 1, results: r, top: 3 }]) {
    assert.strictEqual(s.restoredTop(bad), null, JSON.stringify(bad));
  }
});

// T1668: the recent filters: newest first, no repeats, 10 kept, saved.
test("the filter box's recent filters", async () => {
  const s = await media<State>("results-state.js");
  assert.strictEqual(s.MAX_RECENT, 10);
  let recent: string[] = [];
  for (const f of ["Cl", " cm ", "", "   ", "Cl"]) {
    recent = s.rememberedFilters(recent, f);
  }
  assert.deepStrictEqual(recent, ["Cl", "cm"]);
  for (let i = 0; i < 12; i++) {
    recent = s.rememberedFilters(recent, `f${i}`);
  }
  assert.deepStrictEqual(recent, ["f11", "f10", "f9", "f8", "f7", "f6", "f5", "f4", "f3", "f2"]);
  const r = { heading: "h", stale: false, error: null, tables: [] };
  assert.deepStrictEqual(s.stateOf(r, "", ["a"]), { schema: 1, results: r, recent: ["a"] });
  assert.deepStrictEqual(s.stateOf(r, "", []), { schema: 1, results: r });
  assert.deepStrictEqual(s.restoredRecent(JSON.parse(JSON.stringify(s.stateOf(r, "x", recent)))), recent);
  for (const bad of [
    undefined,
    null,
    { schema: 2, results: r, recent: ["a"] },
    { schema: 1, results: r, recent: "a" },
    { schema: 1, results: r, recent: ["a", 3] },
    { schema: 1, results: r, recent: ["a", " "] },
  ]) {
    assert.deepStrictEqual(s.restoredRecent(bad), [], JSON.stringify(bad));
  }
  const many = Array.from({ length: 14 }, (_, i) => `g${i}`);
  assert.deepStrictEqual(s.restoredRecent({ schema: 1, results: r, recent: many }), many.slice(0, 10));
  // Up and Down.
  const list = ["CL", "Cl", "e"];
  assert.deepStrictEqual(s.recalled(list, -1, 1, "x"), { at: 0, filter: "CL" });
  assert.deepStrictEqual(s.recalled(list, -1, 1, "CL"), { at: 1, filter: "Cl" }, "the text just used is skipped");
  assert.deepStrictEqual(s.recalled(list, 1, 1, "CL"), { at: 2, filter: "e" });
  assert.strictEqual(s.recalled(list, 2, 1, "CL"), null, "the oldest");
  assert.deepStrictEqual(s.recalled(list, 1, -1, "CL"), { at: 0, filter: "CL" });
  assert.deepStrictEqual(s.recalled(list, 0, -1, "typed"), { at: -1, filter: "typed" });
  assert.strictEqual(s.recalled(list, -1, -1, "typed"), null);
  assert.strictEqual(s.recalled([], -1, 1, ""), null);
  assert.strictEqual(s.recalled(["a"], -1, 1, "a"), null, "only the text used");
});

// T1650: the match marked in a row name, and stripes over the rows shown.
test("the matched text in a row name", async () => {
  const f = await media<Filter>("results-filter.js");
  const m = (name: string, filter?: string) =>
    f
      .markedParts(name, filter)
      .map((p) => (p.match ? `[${p.text}]` : p.text))
      .join("");
  assert.strictEqual(m("Cl'tot", "cl"), "[Cl]'tot");
  assert.strictEqual(m("Clb Cnr / Clr Cnb", " CL "), "[Cl]b Cnr / [Cl]r Cnb");
  assert.strictEqual(m("CLa", "a"), "CL[a]");
  assert.strictEqual(m("aaa", "aa"), "[aa]a");
  assert.strictEqual(m("Xnp", "zz"), "Xnp");
  assert.strictEqual(m("Xnp", ""), "Xnp");
  assert.strictEqual(m("Xnp"), "Xnp");
  assert.strictEqual(m("cl", "CL"), "[cl]");
  assert.deepStrictEqual(f.markedParts("", "x"), [{ text: "", match: false }]);
  assert.deepStrictEqual(f.markedParts("CL", "cl"), [{ text: "CL", match: true }]);
});

test("stripes alternate over the shown rows", async () => {
  const f = await media<Filter>("results-filter.js");
  assert.deepStrictEqual(f.stripes(4, [0, 1, 2, 3]), [true, false, true, false]);
  assert.deepStrictEqual(f.stripes(6, [1, 2, 4]), [false, true, false, false, true, false]);
  assert.deepStrictEqual(f.stripes(3, []), [false, false, false]);
  // bd's ST table under "Cl": its rows CL and Cl show, and stripe in turn.
  const st = {
    title: "Stability derivatives (ST)",
    rows: ["CL", "CY", "Cl", "Cm", "Cn"].map((n) => [n, "0"]),
  };
  const shown = f.shownRows("Cl", { ...st, title: "ST" });
  assert.deepStrictEqual(shown, [0, 2]);
  assert.deepStrictEqual(f.stripes(5, shown), [true, false, false, false, false]);
});

// T1652: Alt+Down and Alt+Up between the headings that show.
test("the next and previous heading", async () => {
  const f = await media<Filter>("results-filter.js");
  const all = [true, true, true, true];
  assert.strictEqual(f.nextHeading(all, -1, 1), 0);
  assert.strictEqual(f.nextHeading(all, -1, -1), 3);
  assert.strictEqual(f.nextHeading(all, 0, 1), 1);
  assert.strictEqual(f.nextHeading(all, 3, 1), 3, "stays at the last");
  assert.strictEqual(f.nextHeading(all, 0, -1), 0, "stays at the first");
  const some = [false, true, false, true, false];
  assert.strictEqual(f.nextHeading(some, -1, 1), 1);
  assert.strictEqual(f.nextHeading(some, 1, 1), 3);
  assert.strictEqual(f.nextHeading(some, 2, -1), 1, "from a hidden heading");
  assert.strictEqual(f.nextHeading(some, 4, -1), 3);
  assert.strictEqual(f.nextHeading(some, 3, 1), 3);
  assert.strictEqual(f.nextHeading([false, false], -1, 1), -1);
  assert.strictEqual(f.nextHeading([], 0, -1), -1);
});

// T1655: a value condition in the filter box.
test("value conditions: parser and the rows they keep", async () => {
  const f = await media<Filter>("results-filter.js");
  // (T1666: `values` checked in its own test.)
  const parsed = (text: string) => {
    const p = f.parsedFilter(text);
    return { name: p.name, value: p.value };
  };
  assert.deepStrictEqual(parsed(">0.5"), { name: "", value: { op: ">", bound: 0.5, column: null } });
  assert.deepStrictEqual(parsed("  < -1e-3 "), { name: "", value: { op: "<", bound: -0.001, column: null } });
  assert.deepStrictEqual(parsed("Cl >=.5E1"), { name: "cl", value: { op: ">=", bound: 5, column: null } });
  assert.deepStrictEqual(parsed("<=+2 Cm"), { name: "cm", value: { op: "<=", bound: 2, column: null } });
  assert.deepStrictEqual(parsed("a >1 b"), { name: "a b", value: { op: ">", bound: 1, column: null } });
  assert.deepStrictEqual(
    parsed(">1 <2"),
    { name: "", value: { op: ">", bound: 1, column: null } },
    "the first condition",
  );
  // Not a condition: stays a name filter (T1661: "a>1" is column a's).
  for (const text of [">x", ">", "=1", "> 1e", ">1.2.3", ">-", "1.0"]) {
    assert.deepStrictEqual(parsed(text), { name: text.trim().toLowerCase(), value: null }, text);
  }
  assert.deepStrictEqual(f.parsedFilter(undefined), { name: "", value: null, values: [], extra: 0 });
  // Cells: only numbers as the tables print them count.
  const gt = { op: ">", bound: 0.5 };
  assert.strictEqual(f.cellPast("0.50001", gt), true);
  assert.strictEqual(f.cellPast("0.50000", gt), false);
  assert.strictEqual(f.cellPast("0.50000", { op: ">=", bound: 0.5 }), true);
  assert.strictEqual(f.cellPast(" 1.2e+3 ", gt), true);
  for (const cell of ["", "  ", "NaN", "Infinity", "elevator", "-", undefined]) {
    assert.strictEqual(f.cellPast(cell, gt), false, String(cell));
    assert.strictEqual(f.cellPast(cell, { op: "<", bound: 0.5 }), false, String(cell));
  }
  // Ten rows: the name is not a value; any other cell past the bound keeps the row.
  const t = {
    title: "ST",
    rows: [
      ["CL", "5.674508", "-0.000000"],
      ["CD", "0.184873", "0.232397"],
      ["CY", "-0.382909", "-0.423667"],
      ["Cl", "-0.634821", "0.180654"],
      ["Cm", "-0.903930", "-12.192474"],
      ["Cn", "0.055500", "-0.065903"],
      ["1.5", "0.1", "0.2"],
      ["e", "1.01450", ""],
      ["Xnp", "4.992967", ""],
      ["rudder", "-0.00000", "-1.4e-3"],
    ],
  };
  assert.deepStrictEqual(f.shownRows(">0.5", t), [0, 7, 8]);
  assert.deepStrictEqual(f.shownRows("<-1e-3", t), [2, 3, 4, 5, 9]);
  assert.deepStrictEqual(f.shownRows("<-1E+1", t), [4]);
  assert.deepStrictEqual(f.shownRows(">=-0", t), [0, 1, 3, 5, 6, 7, 8, 9], "-0.00000 is not below 0");
  assert.deepStrictEqual(f.shownRows("c <-0.5", t), [3, 4]);
  assert.deepStrictEqual(f.shownRows("st >1", t), [0, 7, 8], "a title match keeps the value condition");
  assert.deepStrictEqual(f.shownRows(">100", t), []);
  // A row without cells (the old call) shows only without a condition.
  assert.strictEqual(f.rowShown(">0", "ST", "CL"), false);
  assert.strictEqual(f.rowShown("cl", "ST", "CL"), true);
  // Only the name part is marked.
  assert.deepStrictEqual(f.markedParts("CL", "cl >0.5"), [{ text: "CL", match: true }]);
  assert.deepStrictEqual(f.markedParts("CL", ">0.5"), [{ text: "CL", match: false }]);
});

// T1658: Home and End: the first and last heading that shows.
test("the first and last heading", async () => {
  const f = await media<Filter>("results-filter.js");
  assert.strictEqual(f.edgeHeading([true, true, true], false), 0);
  assert.strictEqual(f.edgeHeading([true, true, true], true), 2);
  const filtered = [false, true, false, true, false];
  assert.strictEqual(f.edgeHeading(filtered, false), 1);
  assert.strictEqual(f.edgeHeading(filtered, true), 3);
  assert.strictEqual(f.edgeHeading([false, false, true], false), 2, "one shows");
  assert.strictEqual(f.edgeHeading([false, false, true], true), 2);
  assert.strictEqual(f.edgeHeading([false, false], true), -1);
  assert.strictEqual(f.edgeHeading([], false), -1);
});

// T1661: a condition on one column, its heading written against the sign.
test("column conditions: parser, match and unknown columns", async () => {
  const f = await media<Filter>("results-filter.js");
  const first = (text: string) => {
    const p = f.parsedFilter(text);
    return { name: p.name, value: p.value };
  };
  assert.deepStrictEqual(first("alpha>0.5"), { name: "", value: { op: ">", bound: 0.5, column: "alpha" } });
  assert.deepStrictEqual(first("cl Cm<=-1E-2"), {
    name: "cl",
    value: { op: "<=", bound: -0.01, column: "cm" },
  });
  assert.deepStrictEqual(
    first("cl >0.5"),
    { name: "cl", value: { op: ">", bound: 0.5, column: null } },
    "a space: any column",
  );
  assert.deepStrictEqual(first("Cl'>1"), { name: "", value: { op: ">", bound: 1, column: "cl'" } });
  assert.deepStrictEqual(first("alpha>x"), { name: "alpha>x", value: null });
  assert.deepStrictEqual(first("1alpha>1"), { name: "1alpha>1", value: null });
  // The bd ST table's 5 columns.
  const st = {
    title: "Stability derivatives (ST)",
    columns: ["", "alpha", "beta", "roll rate p", "pitch rate q", "yaw rate r"],
    rows: [
      ["CL", "5.674508", "-0.000000", "0.000000", "7.284341", "-0.000000"],
      ["CD", "0.184873", "-0.000000", "-0.000000", "0.232397", "0.000000"],
      ["CY", "0.000000", "-0.382909", "-0.423667", "-0.000000", "0.295020"],
      ["Cl", "-0.000000", "-0.232534", "-0.634821", "0.000000", "0.180654"],
      ["Cm", "-0.903930", "-0.000000", "0.000000", "-12.192474", "0.000000"],
      ["Cn", "0.000000", "0.055500", "-0.066728", "-0.000000", "-0.065903"],
    ],
  };
  assert.deepStrictEqual(f.shownRows("alpha>0.1", st), [0, 1]);
  assert.deepStrictEqual(f.shownRows("ALPHA<0", st), [4]);
  assert.deepStrictEqual(f.shownRows("beta<-0.1", st), [2, 3]);
  assert.deepStrictEqual(f.shownRows("beta>0", st), [5]);
  assert.deepStrictEqual(f.shownRows("c beta<-0.3", st), [2]);
  assert.deepStrictEqual(f.shownRows(">0.25", st), [0, 2]);
  assert.deepStrictEqual(f.shownRows("gamma>0", st), [], "no such column");
  assert.strictEqual(f.conditionColumn({ column: "beta" }, st.columns), 2);
  assert.strictEqual(f.conditionColumn({ column: null }, st.columns), 0);
  assert.strictEqual(f.conditionColumn({ column: "" }, st.columns), -1, "the names column is not a condition's");
  assert.strictEqual(f.unknownColumn("gamma>0", [st]), "gamma");
  assert.strictEqual(f.unknownColumn("Beta>0", [{ columns: ["", "value"] }, st]), null);
  assert.strictEqual(f.unknownColumn(">0", [st]), null);
  assert.strictEqual(f.unknownColumn("cl", [st]), null);
});

// T1666: several conditions: the row meets every one.
test("several conditions at once", async () => {
  const f = await media<Filter>("results-filter.js");
  const gt = (bound: number, column: string | null = null) => ({ op: ">", bound, column });
  const lt = (bound: number, column: string | null = null) => ({ op: "<", bound, column });
  assert.deepStrictEqual(f.parsedFilter(">0 <1"), { name: "", value: gt(0), values: [gt(0), lt(1)], extra: 0 });
  assert.deepStrictEqual(f.parsedFilter("alpha>0.1 alpha<1"), {
    name: "",
    value: gt(0.1, "alpha"),
    values: [gt(0.1, "alpha"), lt(1, "alpha")],
    extra: 0,
  });
  // The order typed, the name part around them, at most MAX_CONDITIONS.
  assert.strictEqual(f.MAX_CONDITIONS, 4);
  assert.deepStrictEqual(f.parsedFilter("cl <2 x >1 beta>0 a>1 b<2"), {
    name: "cl x b<2",
    value: lt(2),
    values: [lt(2), gt(1), gt(0, "beta"), gt(1, "a")],
    extra: 1,
  });
  const st = {
    title: "Stability derivatives (ST)",
    columns: ["", "alpha", "beta", "roll rate p", "pitch rate q", "yaw rate r"],
    rows: [
      ["CL", "5.674508", "-0.000000", "0.000000", "7.284341", "-0.000000"],
      ["CD", "0.184873", "-0.000000", "-0.000000", "0.232397", "0.000000"],
      ["CY", "0.000000", "-0.382909", "-0.423667", "-0.000000", "0.295020"],
      ["Cl", "-0.000000", "-0.232534", "-0.634821", "0.000000", "0.180654"],
      ["Cm", "-0.903930", "-0.000000", "0.000000", "-12.192474", "0.000000"],
      ["Cn", "0.000000", "0.055500", "-0.066728", "-0.000000", "-0.065903"],
    ],
  };
  assert.deepStrictEqual(f.shownRows("alpha>0.1 alpha<1", st), [1]);
  assert.deepStrictEqual(f.shownRows("alpha>0 alpha<1", st), [1]);
  assert.deepStrictEqual(f.shownRows(">0.2 <0", st), [2], "any column each: one above, one below");
  assert.deepStrictEqual(f.shownRows("beta<0 yaw>0.1", st), []);
  assert.deepStrictEqual(f.shownRows("beta<-0.1 >0.2", st), [2]);
  assert.deepStrictEqual(f.shownRows("c beta<-0.1 >0.2", st), [2]);
  assert.deepStrictEqual(f.shownRows("alpha>1 alpha<0", st), [], "none meets both");
  assert.strictEqual(f.unknownColumn("alpha>0 gamma<1 delta>2", [st]), "gamma");
});

// T1667: the note under the filter box, and the help that names the limit.
test("the filter note and the syntax help", async () => {
  const f = await media<Filter>("results-filter.js");
  const st = { columns: ["", "alpha", "beta"] };
  assert.strictEqual(f.filterNote("cl", [st]), "");
  assert.strictEqual(f.filterNote(">0 <1 >2 <3", [st]), "");
  assert.strictEqual(f.parsedFilter(">0 <1 >2 <3").extra, 0);
  assert.strictEqual(
    f.filterNote(">0 <1 >2 <3 >4", [st]),
    "Only the first 4 conditions are used; the next one is read as text.",
  );
  assert.strictEqual(f.parsedFilter(">0 <1 >2 <3 >4 beta<5").extra, 2);
  assert.strictEqual(
    f.filterNote(">0 <1 >2 <3 >4 beta<5", [st]),
    "Only the first 4 conditions are used; the next 2 are read as text.",
  );
  assert.strictEqual(f.filterNote("gamma>0", [st]), 'No table has a column "gamma".');
  assert.strictEqual(
    f.filterNote(">0 <1 >2 <3 gamma>4", [st]),
    "Only the first 4 conditions are used; the next one is read as text.",
  );
  // The panel's help line and the box's tooltip give the same limit.
  const html = fs.readFileSync(path.join(ROOT, "src", "panels", "results.ts"), "utf8");
  assert.strictEqual(html.split(`up to ${f.MAX_CONDITIONS} conditions, all met`).length - 1, 2);
});

// T1669: the table at the top of the view, from the headings' tops.
test("the heading at the top of the view", async () => {
  const f = await media<Filter>("results-filter.js");
  assert.strictEqual(f.topHeading([10, 200, 400]), -1, "at the page's start");
  assert.strictEqual(f.topHeading([0, 200, 400]), 0);
  assert.strictEqual(f.topHeading([-300, -20, 180]), 1, "the last above the edge");
  assert.strictEqual(f.topHeading([-900, -600, -300]), 2, "all above: the last");
  assert.strictEqual(f.topHeading([-50, 0.5, 30]), 1, "within a pixel counts as at the edge");
  assert.strictEqual(f.topHeading([]), -1);
});

// T1672: a redraw without that table keeps the nearest one before it.
test("the nearest table kept at the top", async () => {
  const f = await media<Filter>("results-filter.js");
  const before = ["Reference", "Flight state", "Forces and moments (FT)", "Stability derivatives (ST)", "Stability"];
  const after = ["Reference", "Flight state", "Forces and moments (FT)"];
  assert.strictEqual(f.nearestTitle("Flight state", before, after), "Flight state", "still there");
  assert.strictEqual(f.nearestTitle("Stability", before, after), "Forces and moments (FT)");
  assert.strictEqual(f.nearestTitle("Stability derivatives (ST)", before, after), "Forces and moments (FT)");
  assert.strictEqual(f.nearestTitle("Stability", before, ["Stability derivatives (ST)"]), "Stability derivatives (ST)");
  assert.strictEqual(f.nearestTitle("Flight state", before, ["Stability"]), null, "none before it: the start");
  assert.strictEqual(f.nearestTitle("Reference", before, []), null, "a failed run: the start");
  assert.strictEqual(f.nearestTitle(null, before, after), null);
  assert.strictEqual(f.nearestTitle("Gone", before, after), null, "not in the old order");
});

// T1681: the table moved away from comes back when it returns.
test("a displaced table returns to the top", async () => {
  const f = await media<Filter>("results-filter.js");
  const full = ["Reference", "Forces and moments (FT)", "Stability derivatives (ST)", "Stability"];
  const short = ["Reference", "Forces and moments (FT)"];
  const h = "bd, run case 1";
  const st = "Stability derivatives (ST)";
  const ft = "Forces and moments (FT)";
  const away = f.keptTitle(st, h, null, full, short);
  assert.deepStrictEqual(away, { keep: ft, displaced: { from: st, to: ft, heading: h } });
  // The same short run again: still FT, the move remembered.
  const again = f.keptTitle(ft, h, away.displaced, short, short);
  assert.deepStrictEqual(again, { keep: ft, displaced: away.displaced });
  // The full run: ST back at the top, the move forgotten.
  assert.deepStrictEqual(f.keptTitle(ft, h, again.displaced, short, full), { keep: st, displaced: null });
  // Scrolled since (another table at the top): no return.
  assert.deepStrictEqual(f.keptTitle("Reference", h, away.displaced, short, full), {
    keep: "Reference",
    displaced: null,
  });
  // Another case: no return.
  assert.deepStrictEqual(f.keptTitle(ft, "bd, run case 2", away.displaced, short, full), { keep: ft, displaced: null });
  // Nothing moved: nothing remembered.
  assert.deepStrictEqual(f.keptTitle(st, h, null, full, full), { keep: st, displaced: null });
  assert.deepStrictEqual(f.keptTitle(null, h, null, full, short), { keep: null, displaced: null });
});

// T1702: the Delta Cp chart in the saved state.
test("the Delta Cp chart's state round trip", async () => {
  const s = await media<State>("results-state.js");
  const r = { heading: "h", tables: [], error: null, stale: false };
  const lines = [
    {
      label: "Wing strip 1",
      points: [
        [0.01, 4.2],
        [0.5, 1],
      ],
    },
    { label: "H-stab strip 3", points: [[0.02, -0.5]] },
  ];
  const saved = s.stateOf(r, "", [], [], null, { table: "Delta Cp: Wing", lines });
  assert.deepStrictEqual(s.restoredChart(JSON.parse(JSON.stringify(saved))), { table: "Delta Cp: Wing", lines });
  assert.deepStrictEqual(s.stateOf(r), { schema: 1, results: r });
  assert.strictEqual(s.restoredChart(s.stateOf(r)), null);
  // T2671: a shear curve keeps its axes and its stations; broken ones are left out.
  const shear = {
    label: "WING",
    points: [[-1, 0]],
    axes: { x: "2y/Bref", y: "shear" },
    stations: { table: "Shear and bending: WING", column: 1 },
  };
  const back = (l: object) => s.restoredChart({ schema: 1, chart: { table: "T", lines: [{ ...shear, ...l }] } });
  assert.deepStrictEqual(back({}), { table: "T", lines: [shear] });
  assert.deepStrictEqual(back({ axes: { x: "2y/Bref" }, stations: { table: "T", column: 0 } }), {
    table: "T",
    lines: [{ label: "WING", points: [[-1, 0]] }],
  });
  // T3254: the row of each dot of a downwash curve, a list as long as the points.
  const dots = [{ table: "Strips: Stab", row: 3 }];
  assert.deepStrictEqual(back({ dots }), { table: "T", lines: [{ ...shear, dots }] });
  for (const broken of ["x", [], [null], [{ table: "T", row: -1 }], [{ table: 1, row: 1 }], [...dots, ...dots]]) {
    assert.deepStrictEqual(back({ dots: broken }), { table: "T", lines: [shear] });
  }
  // T3891: where it starts anew.
  const pair = {
    points: [
      [-1, 0],
      [1, 0],
    ],
  };
  assert.deepStrictEqual(back({ ...pair, gap: 1 }), { table: "T", lines: [{ ...shear, ...pair, gap: 1 }] });
  for (const gap of [0, 2, 0.5, "1", null]) {
    assert.deepStrictEqual(back({ ...pair, gap }), { table: "T", lines: [{ ...shear, ...pair }] });
  }
  // T2906: the compared run's curve behind it; a broken one is left out.
  const was = { name: "run case 2", points: [[-1, 0.5]] };
  assert.deepStrictEqual(back({ was }), { table: "T", lines: [{ ...shear, was }] });
  for (const broken of [null, { points: was.points }, { name: "x", points: [[1]] }, { name: "x" }]) {
    assert.deepStrictEqual(back({ was: broken }), { table: "T", lines: [shear] });
  }
  // T3650: the pressures of both sides, and that they are on show; broken ones are left out.
  const sides = { upper: [[0.1, -1]], lower: [[0.1, 0.5]] };
  assert.deepStrictEqual(back({ sides }), { table: "T", lines: [{ ...shear, sides }] });
  for (const broken of [null, { upper: sides.upper }, { ...sides, lower: [] }, { ...sides, upper: [[1]] }]) {
    assert.deepStrictEqual(back({ sides: broken }), { table: "T", lines: [shear] });
  }
  for (const both of [true, "yes"]) {
    const chart = s.restoredChart({ schema: 1, chart: { table: "T", lines: [shear], both } });
    assert.deepStrictEqual(chart, { table: "T", lines: [shear], ...(both === true ? { both } : {}) });
  }
  // Bad lines are dropped; none left, or no table, is no chart.
  const bad = [
    { label: 3, points: [] },
    { label: "x", points: [[0.1, NaN]] },
    { label: "y", points: [[0.1]] },
    { label: "z", points: "no" },
    lines[1],
  ];
  assert.deepStrictEqual(s.restoredChart({ schema: 1, chart: { table: "T", lines: bad } }), {
    table: "T",
    lines: [lines[1]],
  });
  assert.strictEqual(s.restoredChart({ schema: 1, chart: { table: "T", lines: bad.slice(0, 4) } }), null);
  assert.strictEqual(s.restoredChart({ schema: 1, chart: { lines } }), null);
  // T1708: a flipped chart stays flipped; only true counts.
  const flipped = s.stateOf(r, "", [], [], null, { table: "Delta Cp: Wing", lines, flip: true });
  assert.deepStrictEqual(s.restoredChart(JSON.parse(JSON.stringify(flipped))), {
    table: "Delta Cp: Wing",
    lines,
    flip: true,
  });
  assert.deepStrictEqual(s.restoredChart({ schema: 1, chart: { table: "T", lines, flip: "yes" } }), {
    table: "T",
    lines,
  });
  assert.strictEqual(s.restoredChart({ schema: 2, chart: { table: "T", lines } }), null);
  // At most 4, the last kept.
  const many = ["a", "b", "c", "d", "e"].map((label) => ({ label, points: [] }));
  assert.deepStrictEqual(
    s.restoredChart({ schema: 1, chart: { table: "T", lines: many } })?.lines.map((l) => l.label),
    ["b", "c", "d", "e"],
  );
});

// T1682: the Recent dropdown's items.
test("the Recent dropdown lists the recent filters, newest first", async () => {
  const s = await media<State>("results-state.js");
  assert.deepStrictEqual(s.recentOptions([]), [{ value: "", label: "Recent" }]);
  assert.deepStrictEqual(s.recentOptions(undefined), [{ value: "", label: "Recent" }]);
  const saved = s.stateOf({ heading: "h", tables: [], error: null, stale: false }, "", ["Cl", "alpha>0"]);
  assert.deepStrictEqual(s.recentOptions(s.restoredRecent(saved)), [
    { value: "", label: "Recent" },
    { value: "Cl", label: "Cl", group: "recent" },
    { value: "alpha>0", label: "alpha>0", group: "recent" },
    { value: s.CLEAR_RECENT, label: "Clear recent" },
  ]);
  assert.deepStrictEqual(
    s.recentOptions(["x", "", 3, "y"]).map((o) => o.label),
    ["Recent", "x", "y", "Clear recent"],
  );
  assert.strictEqual(s.CLEAR_RECENT, "\u0000clear");
});

// T1706: the difference mode survives a reload.
test("the difference mode round-trips through the saved state", async () => {
  const s = await media<State>("results-state.js");
  const r = { heading: "h", tables: [], error: null, stale: false };
  const rel = JSON.parse(JSON.stringify(s.stateOf(r, "", [], [], null, null, "relative")));
  assert.deepStrictEqual(rel, { schema: 1, results: r, differences: "relative" });
  assert.strictEqual(s.restoredDifferences(rel), "relative");
  // Absolute is the default and isn't stored.
  assert.deepStrictEqual(s.stateOf(r, "", [], [], null, null, "absolute"), { schema: 1, results: r });
  assert.strictEqual(s.restoredDifferences(s.stateOf(r)), "absolute");
  // Bad values, other schemas and no state read as absolute.
  for (const bad of [
    { schema: 1, differences: "percent" },
    { schema: 1, differences: 1 },
    { schema: 2, differences: "relative" },
    null,
    undefined,
  ]) {
    assert.strictEqual(s.restoredDifferences(bad), "absolute");
  }
});

// T2974: Only changes survives a reload.
test("the choice of only the rows that differ round-trips through the saved state", async () => {
  const s = await media<State>("results-state.js");
  const r = { heading: "h", tables: [], error: null, stale: false };
  const only = JSON.parse(
    JSON.stringify(s.stateOf(r, "", [], [], null, null, "absolute", [], [], [], true)),
  ) as unknown;
  assert.deepStrictEqual(only, { schema: 1, results: r, onlyChanged: true });
  assert.strictEqual(s.restoredOnlyChanged(only), true);
  // Every row is the default and isn't stored.
  assert.deepStrictEqual(s.stateOf(r, "", [], [], null, null, "absolute", [], [], [], false), {
    schema: 1,
    results: r,
  });
  for (const bad of [{ schema: 1 }, { schema: 1, onlyChanged: "yes" }, { schema: 2, onlyChanged: true }, null]) {
    assert.strictEqual(s.restoredOnlyChanged(bad), false);
  }
});

// T2974: the rows of a compared table that differ.
test("changedRows keeps rows with a change and rows the other run lacks", async () => {
  const f = await media<Filter>("results-filter.js");
  const rows = [["a"], ["b"], ["c"], ["d"]];
  assert.deepStrictEqual(f.changedRows({ rows, diffs: [["", ""], ["", "+0.1"], ["was x", ""], ["", ""]] }), [1, 2]); // prettier-ignore
  assert.deepStrictEqual(f.changedRows({ rows, diffs: [["", "n/a"]], unlike: [3] }), [0, 3]);
  // No comparison of the table at all: nothing is known to differ.
  assert.deepStrictEqual(f.changedRows({ rows }), []);
  assert.deepStrictEqual(f.changedRows({ rows: [], diffs: [] }), []);
});

// T1707: pinned filters stay first and outside the recent limit.
test("pinned filters come first in the dropdown and don't count to the limit", async () => {
  const s = await media<State>("results-state.js");
  assert.strictEqual(s.PIN_FILTER, "\u0000pin");
  assert.strictEqual(s.UNPIN_FILTER, "\u0000unpin");
  assert.deepStrictEqual(s.recentOptions(["a", "Cl", "b"], ["Cl"], "a"), [
    { value: "", label: "Recent" },
    { value: "Cl", label: "Cl", group: "pinned" },
    { value: "a", label: "a", group: "recent" },
    { value: "b", label: "b", group: "recent" },
    { value: s.PIN_FILTER, label: 'Pin "a"' },
    { value: s.CLEAR_RECENT, label: "Clear recent" },
  ]);
  // A pinned filter in the box offers Unpin; with only pinned ones there is nothing to clear.
  assert.deepStrictEqual(s.recentOptions(["Cl"], ["Cl"], " Cl "), [
    { value: "", label: "Recent" },
    { value: "Cl", label: "Cl", group: "pinned" },
    { value: s.UNPIN_FILTER, label: 'Unpin "Cl"' },
    { value: s.RENAME_PIN, label: 'Rename pin "Cl"...' },
  ]);
  // No recent filters yet: Pin alone, for the text typed.
  assert.deepStrictEqual(s.recentOptions([], [], "x>0"), [
    { value: "", label: "Recent" },
    { value: s.PIN_FILTER, label: 'Pin "x>0"' },
  ]);
  // Pinning.
  assert.deepStrictEqual(s.pinnedFilters([], " Cl "), ["Cl"]);
  assert.deepStrictEqual(s.pinnedFilters(["Cl"], "Cl"), ["Cl"]);
  assert.deepStrictEqual(s.pinnedFilters(["Cl"], "  "), ["Cl"]);
  const full = Array.from({ length: s.MAX_PINNED }, (_, i) => `p${i}`);
  assert.strictEqual(s.MAX_PINNED, 10);
  assert.deepStrictEqual(s.pinnedFilters(full, "more"), full);
  assert.ok(!s.recentOptions([], full, "more").some((o) => o.value === s.PIN_FILTER), "no Pin when full");
  // The limit counts only unpinned filters: 11 later filters keep the pinned one.
  let recent = s.rememberedFilters([], "Cl");
  const pinned = ["Cl"];
  for (let i = 0; i < 11; i++) {
    recent = s.rememberedFilters(recent, `f${i}`, pinned);
  }
  assert.strictEqual(recent.length, s.MAX_RECENT + 1);
  assert.ok(recent.includes("Cl"));
  assert.deepStrictEqual(recent.slice(0, 2), ["f10", "f9"]);
  assert.ok(!recent.includes("f0"), "the oldest unpinned went");
  assert.deepStrictEqual(
    s
      .recentOptions(recent, pinned)
      .map((o) => o.label)
      .slice(0, 3),
    ["Recent", "Cl", "f10"],
  );
  // Without the pin the same list drops back to MAX_RECENT.
  assert.strictEqual(s.limitedFilters(recent).length, s.MAX_RECENT);
  assert.ok(!s.limitedFilters(recent).includes("Cl"));
  // State round trip.
  const r = { heading: "h", tables: [], error: null, stale: false };
  const saved = JSON.parse(JSON.stringify(s.stateOf(r, "", recent, [], null, null, "absolute", pinned)));
  assert.deepStrictEqual(saved.pinned, ["Cl"]);
  assert.deepStrictEqual(s.restoredPinned(saved), ["Cl"]);
  assert.deepStrictEqual(s.restoredRecent(saved), recent);
  assert.ok(!("pinned" in (s.stateOf(r) as object)));
  // Bad pinned lists restore as none (and the recent ones fall back to the limit).
  for (const bad of [["x", 3], ["  "], "Cl", null]) {
    assert.deepStrictEqual(s.restoredPinned({ schema: 1, pinned: bad }), []);
  }
  assert.strictEqual(s.restoredRecent({ schema: 1, recent, pinned: [3] }).length, s.MAX_RECENT);
  assert.deepStrictEqual(s.restoredPinned({ schema: 1, pinned: ["a", "a", "b"] }), ["a", "b"]);
  assert.deepStrictEqual(s.restoredPinned({ schema: 2, pinned: ["a"] }), []);
});

// T1709: a pinned filter's label.
test("a pinned filter shows its label and filters by its text", async () => {
  const s = await media<State>("results-state.js");
  assert.strictEqual(s.RENAME_PIN, "\u0000rename");
  const labels = s.labelledPins([], "|gamma|>1", "  climbing cases ");
  assert.deepStrictEqual(labels, [["|gamma|>1", "climbing cases"]]);
  assert.deepStrictEqual(s.recentOptions(["a"], ["Cl", "|gamma|>1"], "|gamma|>1", labels), [
    { value: "", label: "Recent" },
    { value: "Cl", label: "Cl", group: "pinned" },
    { value: "|gamma|>1", label: "climbing cases", group: "pinned", title: "|gamma|>1" },
    { value: "a", label: "a", group: "recent" },
    { value: s.UNPIN_FILTER, label: 'Unpin "|gamma|>1"' },
    { value: s.RENAME_PIN, label: 'Rename pin "|gamma|>1"...' },
    { value: s.CLEAR_RECENT, label: "Clear recent" },
  ]);
  // The label goes with its filter, wherever the pin is in the list.
  const moved = s.recentOptions([], ["|gamma|>1", "Cl"], "", labels);
  assert.deepStrictEqual(
    moved.map((o) => o.label),
    ["Recent", "climbing cases", "Cl"],
  );
  // Renamed, a second filter's label, taken off by a blank or by the filter's own text.
  const two = s.labelledPins(s.labelledPins(labels, "|gamma|>1", "up"), "Cl", "roll");
  assert.deepStrictEqual(two, [["|gamma|>1", "up"], ["Cl", "roll"]]); // prettier-ignore
  assert.deepStrictEqual(s.labelledPins(two, "Cl", "  "), [["|gamma|>1", "up"]]);
  assert.deepStrictEqual(s.labelledPins(two, "Cl", " Cl"), [["|gamma|>1", "up"]]);
  // At most 40 characters, none cut in two.
  assert.strictEqual(s.MAX_LABEL, 40);
  assert.strictEqual(s.labelledPins([], "a", "x".repeat(41))[0][1], "x".repeat(40));
  assert.strictEqual(s.labelledPins([], "a", "\u{1F6E9}".repeat(41))[0][1], "\u{1F6E9}".repeat(40));
  // State round trip; labels of filters no longer pinned, and broken ones, go.
  const r = { heading: "h", tables: [], error: null, stale: false };
  const state = (pins: string[], l: unknown) =>
    JSON.parse(
      JSON.stringify(s.stateOf(r, "", [], [], null, null, "absolute", pins, [], l as [string, string][])),
    ) as unknown;
  assert.deepStrictEqual(s.restoredLabels(state(["Cl", "|gamma|>1"], two)), two);
  assert.deepStrictEqual(s.restoredLabels(state(["Cl"], two)), [["Cl", "roll"]]);
  assert.deepStrictEqual(s.restoredLabels(state(["Cl"], [3, ["Cl"], ["Cl", 4], ["Cl", " "], null])), []);
  assert.deepStrictEqual(s.restoredLabels(state(["Cl"], [])), []);
  assert.ok(!("labels" in (state(["Cl"], []) as object)));
  assert.deepStrictEqual(s.restoredLabels(null), []);
  assert.deepStrictEqual(s.restoredLabels({ schema: 1, pinned: ["Cl"], labels: "Cl" }), []);
});

// T1704: a restored chart keeps where each line came from.
test("a restored chart keeps each line's table and row", async () => {
  const s = await media<State>("results-state.js");
  const lines = [
    { label: "Wing strip 1", points: [[0.1, 1]], table: "Delta Cp: Wing", row: 0 },
    { label: "old", points: [[0.1, 1]] },
    { label: "bad row", points: [[0.1, 1]], table: "T", row: -2 },
  ];
  assert.deepStrictEqual(s.restoredChart({ schema: 1, chart: { table: "Delta Cp: Wing", lines } }), {
    table: "Delta Cp: Wing",
    lines: [lines[0], { label: "old", points: [[0.1, 1]] }, { label: "bad row", points: [[0.1, 1]] }],
  });
});

// T1726: the All cases table sorts by a column's numbers, rows without one last.
test("sortOrder sorts by numbers, ties in order, failed rows last", async () => {
  const f = await media<Filter>("results-filter.js");
  const rows = [
    ["1", "a", "2.0", "0.70000"],
    ["2", "failed: no trim", "", ""],
    ["3", "b", "-1.5", "0.20000"],
    ["4", "c", "2.0", "1.10000"],
    ["5", "failed: no answer", "", ""],
    ["6", "d", "-0.00000", "0.70000"],
  ];
  // Descending by alpha: the tie 2.0 keeps case order (1 then 4); -0 above -1.5.
  assert.deepStrictEqual(f.sortOrder(rows, 2, true), [0, 3, 5, 2, 1, 4]);
  assert.deepStrictEqual(f.sortOrder(rows, 2, false), [2, 5, 0, 3, 1, 4]);
  // CL: ties 0.7 keep case order both ways.
  assert.deepStrictEqual(f.sortOrder(rows, 3, true), [3, 0, 5, 2, 1, 4]);
  assert.deepStrictEqual(f.sortOrder(rows, 3, false), [2, 0, 5, 3, 1, 4]);
  // The case column sorts by number, not text ("10" after "9").
  const cases = [["10"], ["9"], ["2"]];
  assert.deepStrictEqual(f.sortOrder(cases, 0, false), [2, 1, 0]);
  // A text column, a missing column and an empty table keep the order.
  assert.deepStrictEqual(f.sortOrder(rows, 1, true), [0, 1, 2, 3, 4, 5]);
  assert.deepStrictEqual(f.sortOrder(rows, 9, false), [0, 1, 2, 3, 4, 5]);
  assert.deepStrictEqual(f.sortOrder([], 0, true), []);
  // NaN and Infinity cells count as no number.
  assert.deepStrictEqual(f.sortOrder([["NaN"], ["1"], ["Infinity"], ["0"]], 0, true), [1, 3, 0, 2]);
});

// T1727: text columns align left; number columns (blanks, -0, NaN allowed) stay right.
test("textColumns finds the columns that hold text", async () => {
  const f = await media<Filter>("results-filter.js");
  const rows = [
    ["1", "0 deg. bank", "2.77599", "-0.00000", "NaN", ""],
    ["2", "failed: no trim", "", "", "Infinity", ""],
    ["3", "", "1e-3", "+0.5", "-Infinity", ""],
  ];
  assert.deepStrictEqual(f.textColumns(rows, 6), [false, true, false, false, false, false]);
  // One text cell makes the column text; a missing cell is blank; no rows, no text.
  assert.deepStrictEqual(f.textColumns([["1", "x"], ["2.5"], ["stable", "3"]], 3), [true, true, false]);
  assert.deepStrictEqual(f.textColumns([], 2), [false, false]);
  // Number-like text is still text ("1.2.3", "1,5"), and so is a lower-case "nan".
  assert.deepStrictEqual(f.textColumns([["1.2.3"], ["1,5"]], 1), [true]);
  assert.deepStrictEqual(f.textColumns([["nan"]], 1), [true]);
  // T2834: "-" (a missing value) beside a number, beside a word, alone and beside blanks.
  const dashes = [
    ["1.5", "one", "-", "", "-"],
    ["-", "-", "-", "-", "NaN"],
  ];
  assert.deepStrictEqual(f.textColumns(dashes, 5), [false, true, true, true, false]);
});

// T1728: the sorted tables round-trip through the panel state.
test("sorted tables are saved and restored", async () => {
  const s = await media<State>("results-state.js");
  const r = { heading: "h", tables: [], error: null, stale: false };
  const sorts = [
    { table: "All cases", column: "CL", descending: true },
    { table: "Other", column: "e", descending: false },
  ];
  const saved = s.stateOf(r, "", [], [], null, null, "absolute", [], sorts);
  assert.deepStrictEqual(saved, { schema: 1, results: r, sorts });
  assert.deepStrictEqual(s.restoredSorts(JSON.parse(JSON.stringify(saved))), sorts);
  // None saved: no key; nothing restored from an old or another state.
  assert.deepStrictEqual(s.stateOf(r, "", [], [], null, null, "absolute", [], []), { schema: 1, results: r });
  assert.deepStrictEqual(s.restoredSorts({ schema: 1, results: r }), []);
  assert.deepStrictEqual(s.restoredSorts({ schema: 2, sorts }), []);
  assert.deepStrictEqual(s.restoredSorts(undefined), []);
  assert.deepStrictEqual(s.restoredSorts({ schema: 1, sorts: "CL" }), []);
  // Entries of another shape are dropped, extra keys too; a table's first entry wins.
  assert.deepStrictEqual(
    s.restoredSorts({
      schema: 1,
      sorts: [
        null,
        { table: "All cases", column: 3, descending: true },
        { table: "All cases", column: "CL", descending: "yes" },
        { table: "All cases", column: "CD", descending: false, extra: 1 },
        { table: "All cases", column: "CL", descending: true },
        { column: "CL", descending: true },
      ],
    }),
    [{ table: "All cases", column: "CD", descending: false }],
  );
});
