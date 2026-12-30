// T131: the settings in the manifest, their fallbacks, the significant-digit
// number format, and the panels' saved webview states.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { pathToFileURL } from "url";
import { USUAL_FACTOR, type RunAnswer } from "../commands/report";
import { allCasesTables, formatNumber, resultTables } from "../panels/results-tables";
import { ALL_CASES_QUANTITIES, DEFAULTS, FORCE_OPTIONS, readSettings } from "../settings";

const ROOT = path.resolve(__dirname, "..", "..");
const PKG = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));
const media = async <T>(name: string) => (await import(pathToFileURL(path.join(ROOT, "media", name)).href)) as T;

test("the settings schema, exact", () => {
  const p = PKG.contributes.configuration.properties;
  assert.deepStrictEqual(Object.keys(p), [
    "volar.serverPath",
    "volar.cliPath",
    "volar.autoRun",
    "volar.defaultRunCase",
    "volar.colourMap",
    "volar.numberFormat",
    "volar.differences",
    "volar.allCasesColumns",
    "volar.levels",
    "volar.conditionNumbers",
    "volar.startValueHints",
    "volar.stlFlatThickness",
    "volar.technologyFactor",
    "volar.sectionPolars",
    "volar.forceOptions",
  ]);
  assert.deepStrictEqual(
    Object.fromEntries(
      Object.entries(p).map(([k, v]) => [k, [(v as { type: string }).type, (v as { default: unknown }).default]]),
    ),
    {
      "volar.serverPath": ["string", ""],
      "volar.cliPath": ["string", ""],
      "volar.autoRun": ["boolean", true],
      "volar.defaultRunCase": ["integer", 0],
      "volar.colourMap": ["string", "rainbow"],
      "volar.numberFormat": ["string", "avl"],
      "volar.differences": ["string", "absolute"],
      "volar.allCasesColumns": ["array", ["alpha", "CL", "CD", "Cm", "e"]],
      "volar.levels": ["string", ""],
      "volar.conditionNumbers": ["boolean", false],
      "volar.startValueHints": ["boolean", false],
      "volar.stlFlatThickness": ["number", 0],
      "volar.technologyFactor": ["number", 0.87],
      "volar.sectionPolars": ["boolean", false],
      "volar.forceOptions": ["array", []],
    },
  );
  assert.strictEqual(p["volar.defaultRunCase"].minimum, 0);
  assert.deepStrictEqual(p["volar.colourMap"].enum, ["rainbow", "blue-white-red"]);
  assert.deepStrictEqual(p["volar.numberFormat"].enum, ["avl", "significant"]);
  assert.deepStrictEqual(p["volar.differences"].enum, ["absolute", "relative"]);
  // T1732: the names the setting offers are the ones the code reads.
  assert.deepStrictEqual(p["volar.allCasesColumns"].items?.enum, [...ALL_CASES_QUANTITIES]);
  assert.deepStrictEqual(p["volar.forceOptions"].items?.enum, [...FORCE_OPTIONS]);
  assert.strictEqual(
    p["volar.defaultRunCase"].markdownDescription,
    "The run case **VOLAR: Run Case** runs from the command palette and the editor title bar (from 1). `0` asks which case when the file has more than one.",
  );
  assert.strictEqual(p["volar.colourMap"].markdownDescription, "The colour map of the 3D view after a run.");
  assert.strictEqual(
    p["volar.cliPath"].markdownDescription,
    "Path to the `volar` program that runs cases, trims and modes. Empty: the `VOLAR_CLI` environment variable, else `volar` beside the `volar-lsp` server, else the first `volar` on `PATH`. Takes effect when VS Code reloads the window.",
  );
  assert.strictEqual(p["volar.numberFormat"].markdownDescription, "How the VOLAR Results panel writes numbers.");
  // The manifest's defaults are the code's.
  assert.deepStrictEqual(
    readSettings((k) => p[`volar.${k}`]?.default),
    DEFAULTS,
  );
});

test("missing or invalid values fall back to the defaults", () => {
  assert.deepStrictEqual(
    readSettings(() => undefined),
    DEFAULTS,
  );
  const bad: Record<string, unknown> = {
    defaultRunCase: -1,
    autoRun: "yes",
    colourMap: "grey",
    numberFormat: 3,
    differences: "percent",
    allCasesColumns: ["cl", "nope", 3],
    levels: "a,iil",
    conditionNumbers: "yes",
    stlFlatThickness: 1.5,
    technologyFactor: 0,
    sectionPolars: "test.polars",
    forceOptions: "trailing-legs",
  };
  assert.deepStrictEqual(
    readSettings((k) => bad[k]),
    DEFAULTS,
  );
  assert.strictEqual(readSettings((k) => (k === "defaultRunCase" ? 2.5 : undefined)).defaultRunCase, 0);
  const good: Record<string, unknown> = {
    defaultRunCase: 3,
    autoRun: false,
    colourMap: "blue-white-red",
    numberFormat: "significant",
    differences: "relative",
    allCasesColumns: ["Xnp", "CL", "spiral"],
    levels: "B,IV",
    conditionNumbers: true,
    stlFlatThickness: 0.12,
    technologyFactor: 0.95,
    sectionPolars: true,
    forceOptions: ["trailing-legs", "body-velocity"],
  };
  assert.deepStrictEqual(
    readSettings((k) => good[k]),
    good,
  );
  // T1732: unknown names and repeats dropped, the order kept; not a list or none left: the default.
  const cols = (v: unknown) => readSettings((k) => (k === "allCasesColumns" ? v : undefined)).allCasesColumns;
  assert.deepStrictEqual(cols(["e", "Cl", "bogus", "e", "CL", 1, null]), ["e", "Cl", "CL"]);
  assert.deepStrictEqual(cols([]), DEFAULTS.allCasesColumns);
  assert.deepStrictEqual(cols("CL"), DEFAULTS.allCasesColumns);
  // T3179: the names the programs take, each once, in one order.
  const forces = (v: unknown) => readSettings((k) => (k === "forceOptions" ? v : undefined)).forceOptions;
  assert.deepStrictEqual(forces(["body-velocity", "trailing-legs", "body-velocity", "T", 1]), [
    "trailing-legs",
    "body-velocity",
  ]);
  assert.deepStrictEqual([[], ["--trailing-legs"], null, { "trailing-legs": true }].map(forces), [[], [], [], []]);
  // T2565: a fraction of the chord, 0 to 1.
  const flat = (v: unknown) => readSettings((k) => (k === "stlFlatThickness" ? v : undefined)).stlFlatThickness;
  assert.deepStrictEqual([0, 0.09, 1, -0.1, NaN, Infinity, "0.1"].map(flat), [0, 0.09, 1, 0, 0, 0, 0]);
  const schema = PKG.contributes.configuration.properties["volar.stlFlatThickness"];
  assert.deepStrictEqual([schema.minimum, schema.maximum], [0, 1]);
  // T2944: any positive number, as `--kappa` takes it; the default is the command's own.
  const factor = (v: unknown) => readSettings((k) => (k === "technologyFactor" ? v : undefined)).technologyFactor;
  assert.deepStrictEqual(
    [0.95, 1e-9, 5, 0, -0.95, NaN, Infinity, "0.95"].map(factor),
    [0.95, 1e-9, 5, 0.87, 0.87, 0.87, 0.87, 0.87],
  );
  assert.strictEqual(DEFAULTS.technologyFactor, USUAL_FACTOR);
  assert.strictEqual(PKG.contributes.configuration.properties["volar.technologyFactor"].exclusiveMinimum, 0);
  // T1907: the categories and classes volar modes --levels takes, and the manifest's pattern agrees.
  const lv = (v: unknown) => readSettings((k) => (k === "levels" ? v : undefined)).levels;
  const pattern = new RegExp(PKG.contributes.configuration.properties["volar.levels"].pattern);
  for (const c of ["A", "B", "C"]) {
    for (const k of ["I", "IIL", "IIC", "III", "IV"]) {
      assert.strictEqual(lv(`${c},${k}`), `${c},${k}`);
      assert.ok(pattern.test(`${c},${k}`));
    }
  }
  for (const bad of ["a,iil", "D,I", "A,II", "A, IIL", "A", "A,IIL,", 3]) {
    assert.strictEqual(lv(bad), "");
    assert.ok(typeof bad !== "string" || !pattern.test(bad), String(bad));
  }
  assert.ok(pattern.test(""));
});

test("6 significant digits", () => {
  assert.strictEqual(formatNumber(4.770992030640923, 6, "significant"), "4.77099");
  assert.strictEqual(formatNumber(-1.6125974519322633e-17, 5, "significant"), "-1.61260e-17");
  assert.strictEqual(formatNumber(1000, 5, "significant"), "1000.00");
  assert.strictEqual(formatNumber(1.16647, 5, "avl"), "1.16647");
  assert.strictEqual(formatNumber("NaN", 5, "significant"), "NaN");
  const b737 = JSON.parse(
    fs.readFileSync(path.resolve(ROOT, "..", "..", "crates", "volar-lsp", "tests", "run", "b737.json"), "utf8"),
  ) as RunAnswer;
  const ft = resultTables(b737, 1, "significant").tables.find((t) => t.title === "Forces and moments (FT)");
  const avl = resultTables(b737, 1).tables.find((t) => t.title === "Forces and moments (FT)");
  assert.ok(ft && avl);
  assert.deepStrictEqual(
    ft.rows.map((r) => r[0]),
    avl.rows.map((r) => r[0]),
  );
  const totals = (b737.result as { cases: { totals: Record<string, number> }[] }).cases[0].totals;
  assert.deepStrictEqual(
    ft.rows.find((r) => r[0] === "CLtot"),
    ["CLtot", totals.CL.toPrecision(6)],
  );
  assert.deepStrictEqual(
    ft.rows.find((r) => r[0] === "CDind"),
    ["CDind", totals.CDind.toPrecision(6)],
  );
});

interface ResultsState {
  stateOf(r: unknown): unknown;
  restoredResults(s: unknown): unknown;
  restoredRun(s: unknown): unknown;
  restoredAllCases(s: unknown): unknown;
}
interface ViewState {
  viewStateOf(
    uri: string,
    view: object,
    selection: unknown,
    range?: unknown,
    quantity?: unknown,
    show?: unknown,
    change?: unknown,
  ): unknown;
  restoredView(s: unknown): unknown;
}

test("the results panel's state round trip", async () => {
  const m = await media<ResultsState>("results-state.js");
  const b737 = JSON.parse(
    fs.readFileSync(path.resolve(ROOT, "..", "..", "crates", "volar-lsp", "tests", "run", "b737.json"), "utf8"),
  ) as RunAnswer;
  const r = resultTables(b737, 1);
  assert.deepStrictEqual(m.restoredResults(JSON.parse(JSON.stringify(m.stateOf(r)))), r);
  for (const bad of [
    null,
    undefined,
    3,
    {},
    { schema: 2, results: r },
    { schema: 1, results: { ...r, tables: [{}] } },
  ]) {
    assert.strictEqual(m.restoredResults(bad), null, JSON.stringify(bad));
  }
});

test("T2919: the run behind the results panel's state", async () => {
  const m = await media<ResultsState>("results-state.js");
  const results = { heading: "h", tables: [], error: null, stale: false };
  const run = (value: unknown) => m.restoredRun(JSON.parse(JSON.stringify(m.stateOf({ ...results, run: value }))));
  const own = { uri: "file:///a.avl", case: 2, options: { trimCl: 0.5 } };
  assert.deepStrictEqual(run(own), own);
  assert.deepStrictEqual(run({ ...own, with: 1 }), { ...own, with: 1 });
  // T2901: with a case of another file, of the same number too.
  const withFile = "file:///b.avl";
  assert.deepStrictEqual(run({ ...own, with: own.case, withFile }), { ...own, with: own.case, withFile });
  assert.deepStrictEqual(run({ ...own, withFile }), own);
  assert.deepStrictEqual(run({ ...own, with: 1, withFile: 7 }), { ...own, with: 1 });
  // A comparison with no other case of the file is none.
  for (const bad of [2, 0, -1, 1.5, "1", null]) {
    assert.deepStrictEqual(run({ ...own, with: bad }), own, String(bad));
  }
  // An older state, the All cases table, and runs that are none.
  for (const bad of [
    undefined,
    null,
    3,
    {},
    { ...own, uri: 1 },
    { ...own, case: 0 },
    { ...own, case: "2" },
    { ...own, options: null },
    { uri: own.uri, case: 2 },
  ]) {
    assert.strictEqual(run(bad), null, JSON.stringify(bad));
  }
  assert.strictEqual(m.restoredRun({ schema: 2, results: { ...results, run: own } }), null);
  assert.strictEqual(m.restoredRun(undefined), null);
});

test("T2924: the All cases table behind the results panel's state", async () => {
  const m = await media<ResultsState>("results-state.js");
  const uri = "file:///a.avl";
  const answer = (name: string) =>
    JSON.parse(fs.readFileSync(path.resolve(ROOT, "..", "..", "crates", "volar-lsp", "tests", "run", name), "utf8"));
  const runs = [
    { n: 2, answer: answer("bd-2.json") as RunAnswer },
    { n: 1, answer: answer("bd.json") as RunAnswer },
    { n: 7, answer: null },
  ];
  const all = allCasesTables(runs, "avl", uri);
  const back = (r: unknown) => m.restoredAllCases(JSON.parse(JSON.stringify(m.stateOf(r))));
  assert.deepStrictEqual(back(all), { uri, cases: all.tables[0].rows.map((row) => Number(row[0])) });
  assert.deepStrictEqual((back(all) as { cases: number[] }).cases.slice().sort(), [1, 2, 7]);
  // Another table, an older state, a table with a row that is no case.
  assert.strictEqual(back({ ...all, allCasesOf: undefined }), null);
  assert.strictEqual(back({ ...all, tables: [] }), null);
  assert.strictEqual(back({ ...all, tables: [{ ...all.tables[0], title: "Strips" }] }), null);
  assert.strictEqual(back({ ...all, tables: [{ ...all.tables[0], rows: [["x", "1"]] }] }), null);
  assert.strictEqual(back(resultTables(answer("bd.json") as RunAnswer, 1)), null);
  assert.strictEqual(m.restoredAllCases(null), null);
  // A run's page names no table, and the table's page no run.
  assert.strictEqual(m.restoredRun(JSON.parse(JSON.stringify(m.stateOf(all)))), null);
});

test("the 3D panel's state round trip", async () => {
  const m = await media<ViewState>("geometry-scene.js");
  const view = { target: [1, 2, 3], distance: 7.5, azimuth: 0.3, elevation: -0.4 };
  const sel = { kind: "surface", index: 2 };
  const auto = { mode: "auto" };
  const quantity = "cl";
  const show = {
    items: [],
    scales: { normals: 1, loading: 1, forces: 1, flow: 1 },
    hidden: [],
    perspective: false,
    survey: "",
  };
  const change = { on: false, range: auto };
  assert.deepStrictEqual(m.restoredView(JSON.parse(JSON.stringify(m.viewStateOf("file:///a.avl", view, sel)))), {
    uri: "file:///a.avl",
    view,
    selection: sel,
    range: auto,
    quantity,
    show,
    change,
  });
  assert.deepStrictEqual(m.restoredView(m.viewStateOf("file:///a.avl", view, { kind: "surface", index: 1.5 })), {
    uri: "file:///a.avl",
    view,
    selection: null,
    range: auto,
    quantity,
    show,
    change,
  });
  // T1686: a strip selection comes back with its strip; a bad strip or
  // index drops the selection.
  const stripSel = { kind: "strip", index: 1, strip: 4 };
  assert.deepStrictEqual(
    (
      m.restoredView(JSON.parse(JSON.stringify(m.viewStateOf("file:///a.avl", view, stripSel)))) as {
        selection: unknown;
      }
    ).selection,
    stripSel,
  );
  for (const bad of [
    { kind: "strip", index: 1 },
    { kind: "strip", index: 1, strip: -1 },
    { kind: "strip", index: 1, strip: 2.5 },
    { kind: "strip", index: 1, strip: "3" },
    { kind: "strip", index: -1, strip: 3 },
    { kind: "surface", index: -2 },
  ]) {
    assert.strictEqual(
      (m.restoredView(m.viewStateOf("file:///a.avl", view, bad)) as { selection: unknown }).selection,
      null,
      JSON.stringify(bad),
    );
  }
  // T1623: the legend's range is kept; a bad one is "auto".
  for (const range of [{ mode: "symmetric" }, { mode: "fixed", min: -0.5, max: 2 }]) {
    const back = m.restoredView(JSON.parse(JSON.stringify(m.viewStateOf("file:///a.avl", view, sel, range))));
    assert.deepStrictEqual(back, { uri: "file:///a.avl", view, selection: sel, range, quantity, show, change });
  }
  for (const bad of [{ mode: "fixed", min: 2, max: 1 }, { mode: "fixed" }, "symmetric", null]) {
    assert.deepStrictEqual(
      (m.restoredView(m.viewStateOf("file:///a.avl", view, sel, bad)) as { range: unknown }).range,
      auto,
      JSON.stringify(bad),
    );
  }
  for (const v of [
    { ...view, distance: 0 },
    { ...view, elevation: 2 },
    { ...view, target: [1, 2] },
    { ...view, azimuth: Number.NaN },
  ]) {
    assert.strictEqual(m.restoredView(m.viewStateOf("file:///a.avl", v, null)), null, JSON.stringify(v));
  }
  // T1638: the colouring quantity is kept; an unknown one is cl.
  for (const q of ["cl", "cl_norm", "c_cl", "cp"]) {
    const back = m.restoredView(JSON.parse(JSON.stringify(m.viewStateOf("file:///a.avl", view, sel, auto, q))));
    assert.strictEqual((back as { quantity: unknown }).quantity, q);
  }
  for (const bad of ["cq", "", null, 3, "toString", "__proto__"]) {
    const back = m.restoredView(m.viewStateOf("file:///a.avl", view, sel, auto, bad));
    assert.strictEqual((back as { quantity: unknown }).quantity, "cl", String(bad));
  }
  // T2909: the Change button and its range are kept; a state without them, or with bad ones, is off and "auto".
  const changeOf = (state: unknown) =>
    (m.restoredView(JSON.parse(JSON.stringify(state))) as { change: unknown }).change;
  const changing = (value: unknown) =>
    changeOf(m.viewStateOf("file:///a.avl", view, sel, auto, "cl", undefined, value));
  for (const value of [
    { on: true, range: { mode: "fixed", min: -0.2, max: 0.2 } },
    { on: false, range: { mode: "symmetric" } },
    { on: true, range: auto },
  ]) {
    assert.deepStrictEqual(changing(value), value);
  }
  assert.deepStrictEqual(
    changeOf({ ...(m.viewStateOf("file:///a.avl", view, sel) as object), change: undefined }),
    change,
  );
  for (const bad of [null, 3, {}, { on: "true", range: { mode: "fixed", min: 2, max: 1 } }, { on: 1, range: "auto" }]) {
    assert.deepStrictEqual(changing(bad), change, JSON.stringify(bad));
  }
  // T2847: the Show menu's items and scale are kept, in the menu's order; unknown ones and bad scales go.
  const shown = (value: unknown) =>
    (
      m.restoredView(JSON.parse(JSON.stringify(m.viewStateOf("file:///a.avl", view, sel, auto, "cl", value)))) as {
        show: unknown;
      }
    ).show;
  assert.deepStrictEqual(shown({ items: ["axes", "chords", "toString"], scales: { normals: 2.5, axes: 3 } }), {
    items: ["chords", "axes"],
    scales: { normals: 2.5, loading: 1, forces: 1, flow: 1 },
    hidden: [],
    perspective: false,
    survey: "",
  });
  // T2886: a state saved before each item had a scale holds the loading's.
  assert.deepStrictEqual(shown({ scale: 3 }), { ...show, scales: { ...show.scales, loading: 3 } });
  assert.deepStrictEqual(shown({ scale: 3, scales: { loading: 4, flow: -1, normals: "2" } }), {
    ...show,
    scales: { ...show.scales, loading: 4 },
  });
  // T2855: the off-body flow's points.
  assert.deepStrictEqual(shown({ survey: "1,2,3" }), { ...show, survey: "1,2,3" });
  assert.deepStrictEqual(shown({ survey: 3 }), show);
  assert.deepStrictEqual(shown({ perspective: true }), { ...show, perspective: true });
  assert.deepStrictEqual(shown({ perspective: "on" }), show);
  // T2853: and the hidden parts, those with a key and a label.
  const parts = [{ key: "surface/1", label: "2 Wing" }, { key: "body/0" }, null, "surface/0", { key: 1, label: "x" }];
  assert.deepStrictEqual(shown({ hidden: parts }), { ...show, hidden: parts.slice(0, 1) });
  assert.deepStrictEqual(shown({ hidden: "surface/1" }), show);
  for (const bad of [null, 3, { items: "axes", scale: 0 }, { scale: "2" }, { items: null, scale: -1 }, { scales: 3 }]) {
    assert.deepStrictEqual(shown(bad), show, JSON.stringify(bad));
  }
  assert.strictEqual(m.restoredView({ schema: 1, view }), null);
});

// T1713: the camera after the arrow keys and + and - (T1705) is what the
// saved state gives back, bit for bit, even at the elevation limit.
test("a camera moved by the keys survives a reload", async () => {
  type View = { target: number[]; distance: number; azimuth: number; elevation: number };
  const m = await media<
    ViewState & {
      keyStep(key: string, shift?: boolean): { azimuth: number; elevation: number; zoom: number } | null;
      steppedView(v: View, step: unknown): Omit<View, "target">;
    }
  >("geometry-scene.js");
  let view: View = { target: [2.35, 0, 0.5], distance: 16.2192, azimuth: Math.PI / 5, elevation: Math.PI / 7 };
  const keys: [string, boolean][] = [
    ["ArrowLeft", false],
    ["+", false],
    ["ArrowDown", true],
    ...Array.from({ length: 12 }, (): [string, boolean] => ["ArrowUp", false]),
    ["-", false],
    ["-", false],
    ["ArrowRight", true],
  ];
  for (const [key, shift] of keys) {
    view = { ...view, ...m.steppedView(view, m.keyStep(key, shift)) };
    const saved = JSON.parse(JSON.stringify(m.viewStateOf("file:///v.avl", view, null))) as unknown;
    assert.deepStrictEqual((m.restoredView(saved) as { view: View }).view, view, key);
  }
  assert.strictEqual(view.elevation, 1.55, "up to the limit");
  assert.strictEqual(view.distance, 16.2192 * 0.8 * 1.25 * 1.25);
});
