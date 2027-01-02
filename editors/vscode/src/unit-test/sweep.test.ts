// T1616: the sweep editor's form model (media/sweep-form.js) on the
// server's volar/sweep answers (crates/volar-lsp/tests/sweep/*.json): the
// fields shown, the change each edit sends, the messages for text the
// form refuses, and the manifest's custom editor.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { pathToFileURL } from "url";
import {
  PICKED_FILES,
  RERUN_CHOICES,
  csvRowRange,
  failedLinesText,
  parameterBlocks,
  parseParameterBlocks,
  rerunNotice,
  failedPoints,
  freeSweepName,
  polarCase,
  polarSweep,
  relativeName,
  rerunSweepText,
  starterSweep,
  sweepCsvName,
  sweepKinds,
  sensitivitiesAnswer,
  summaryWatch,
} from "../panels/sweep-files";
import { tableMarkdown } from "../panels/results-tables";

/** A row of the sweep editor's sensitivities (T3378). */
interface Saved {
  name: string;
  time: number | null;
}
interface SensitivityRow {
  path: string;
  value: number;
  slopes: (number | null)[];
  changes: (number | null)[];
  sweep: boolean;
  twice?: (number | null)[] | null;
  apart?: boolean[];
}

interface Field {
  id: string;
  label: string;
  caption?: string;
  kind: string;
  value: string;
  line: number;
  choices?: string[];
  note?: string;
  info?: string;
  fill?: { label: string; change: Record<string, unknown> };
  hint?: string;
  placeholder?: string;
}
type Answer = { schema: number; error: unknown; sweep: unknown };
type Result = { change?: Record<string, unknown>; error?: string };
interface FormModule {
  isModeColumn(name: string): boolean;
  parseNames(text: string, known?: string[]): string[];
  fieldsOf(a: unknown): { error: { line: number; message: string } | null; fields: Field[] };
  changeOf(a: Answer, id: string, text: string): Result;
  addParameter(a: Answer): Record<string, unknown>;
  parseList(t: string, l: string): { value?: number[]; error?: string };
  outsideFolder(name: unknown): boolean;
  runState(a: unknown, trusted: boolean): { disabled: boolean; title: string };
  pointsText(a: unknown): string;
  nearestNames(name: string, known: string[]): string[];
  expressionCompletions(text: string, names: string[]): string[];
  refusedNote(id: string | null, message: string): string | null;
  refusedBanner(answer: unknown, id: string, message: string): string;
  nextRefusedNotes(notes: Record<string, string>, event: Record<string, unknown>): Record<string, string>;
  maxPointsNote(a: unknown): string;
  maxPointsHint(a: unknown): string;
  sweepKey(a: unknown): string | null;
  pathOptions(a: unknown): string[];
  RUN_CASE_NAMES: string[];
  FIELD_HINTS: Record<string, string>;
  PARAMETER_PATH_HINT: string;
  KIND_HINT: string;
  inputAttributes(f: unknown): Record<string, string>;
  summaryCells(t: { rows: string[][] }): string[][];
  LEVEL_WORDS: Record<string, string>;
  KINDS: string[];
  KIND_KEYS: Record<string, string[]>;
  casesOf(a: unknown): { number: number; title: string }[];
  openTarget(a: unknown, key: string, value: string): string | null;
  titleOf(name: string, a: unknown): string;
  readsLine(a: unknown): string | null;
  listCompletions(text: string, names: string[]): string[];
  namesFor(a: unknown, id: string): string[];
  offeredFor(a: unknown, id: string): string[];
  previewText(p: { header: string[]; rows: string[][] }): string;
  previewMarkdown(title: string, p: { header: string[]; rows: string[][] }): string;
  keepPreview(key: string | null, a: unknown): boolean;
  previewOf(p: unknown): { caption: string; header: string[]; rows: string[][] };
  OUTSIDE_HINT: string;
  summaryOf(r: unknown): { caption: string; header: string[]; rows: string[][] };
  levelCounts(counts: unknown): string;
  LEVEL_CHOICES: string[];
  summaryState(a: unknown): { disabled: boolean; title: string };
  summaryCsv(r: unknown): string | null;
  reachChoices(r: unknown, a: unknown): { columns: string[]; per: string[]; chosen: string };
  strongestOutputs(a: unknown): string[];
  onePercentParameter(a: unknown, path: string, value: number): unknown;
  sensitivityPaths(text: string): string[];
  strongestRows(
    r: unknown,
    a: unknown,
    column: string,
  ): {
    caption: string;
    columns: string[];
    rows: SensitivityRow[];
    failed: { path: string; error: string }[];
  };
  sensitivityQuestion(a: unknown): Record<string, unknown> | null;
  oldSensitivities(question: unknown, a: unknown, then?: Saved[], now?: Saved[]): string;
  rowTitle(row: number): string;
  rowMessage(e: { ctrlKey: boolean; metaKey: boolean }, name: string, row: number): object;
  newerThanCsv(times: { files: Saved[]; csv: number | null; name: string | null }): string;
  meshLine(r: unknown): string;
  strongestTable(t: { columns: string[]; rows: SensitivityRow[]; failed: { path: string; error: string }[] }): {
    header: string[];
    rows: string[][];
  };
  reachLines(r: unknown): { text: string; row: number | null }[];
  bestLines(r: unknown, a?: unknown): { text: string; row: number | null }[];
  captionLinks(r: unknown): { before: string; rows: number[]; after: string } | null;
}

const ROOT = path.resolve(__dirname, "..", "..");
const FILE_IDS = ["sweep.model", "sweep.mass", "sweep.run"];
const POLARS_HINT =
  "the side file that names each section's polar, relative to the sweep file's folder: every point is trimmed " +
  "with their drag and moments, as volar trim --polars; empty: the model's own profile drag";
const SNAPS = path.resolve(ROOT, "..", "..", "crates", "volar-lsp", "tests", "sweep");
const PKG = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8"));

async function form(): Promise<FormModule> {
  return (await import(pathToFileURL(path.join(ROOT, "media", "sweep-form.js")).href)) as FormModule;
}

function answer(name: string): Answer {
  return JSON.parse(fs.readFileSync(path.join(SNAPS, `${name}.json`), "utf8")) as Answer;
}

test("full.json: every field, in order, with its value", async () => {
  const f = await form();
  const { error, fields } = f.fieldsOf(answer("full"));
  assert.strictEqual(error, null);
  assert.deepStrictEqual(
    fields.map((x) => [x.id, x.value]),
    [
      ["sweep.model", "plane.avl"],
      ["sweep.mass", "plane.mass"],
      ["sweep.run", "plane.run"],
      ["sweep.polars", ""],
      ["sweep.case", "2"],
      ["sweep.load_factor", ""],
      ["sweep.sampling", "lhs"],
      ["sweep.samples", "5"],
      ["sweep.seed", "9007199254740993"],
      ["parameter.0.path", "alpha"],
      ["parameter.0.kind", "bounds"],
      ["parameter.0.start", "-2"],
      ["parameter.0.stop", "8"],
      ["parameter.1.path", "WING.section2.chord"],
      ["parameter.1.kind", "bounds"],
      ["parameter.1.start", "0.5"],
      ["parameter.1.stop", "0.7"],
      ["derived.0.path", "Sref"],
      ["derived.0.expr", "2 * WING.section2.chord"],
      ["output.columns", "CL, Cm"],
      ["output.sensitivities", "Sref"],
      ["output.sensitivity_steps", "2.5e-7"],
      ["output.sensitivity_tol", "0.00001"],
      ["output.hq", "A,IIL"],
      ["output.approximate", "false"],
      ["output.rate_terms", "true"],
      ["output.lag", "along"],
      ["output.kappa", "0.95"],
      ["output.csv", "out.csv"],
      ["sweep.max_points", "100"],
      ["sweep.fast", "true"],
    ],
  );
  assert.strictEqual(fields.find((x) => x.id === "parameter.1.path")?.line, 18);
});

test("kinds.json: list, step and count parameters", async () => {
  const f = await form();
  const { fields } = f.fieldsOf(answer("kinds"));
  const ids = fields.filter((x) => x.id.startsWith("parameter.")).map((x) => `${x.id}=${x.value}`);
  assert.deepStrictEqual(ids, [
    "parameter.0.path=alpha",
    "parameter.0.kind=list",
    "parameter.0.values=0, 2.5",
    "parameter.1.path=beta",
    "parameter.1.kind=step",
    "parameter.1.start=0",
    "parameter.1.stop=1",
    "parameter.1.step=1",
    "parameter.2.path=Mach",
    "parameter.2.kind=count",
    "parameter.2.start=0.1",
    "parameter.2.stop=0.3",
    "parameter.2.count=2",
  ]);
  assert.strictEqual(fields.find((x) => x.id === "sweep.fast")?.value, "");
  assert.strictEqual(
    fields.some((x) => x.id === "sweep.samples"),
    false,
  );
});

test("error.json: only the parser's error", async () => {
  const f = await form();
  const a = answer("error") as { error: { line: number; message: string } };
  const got = f.fieldsOf(a);
  assert.deepStrictEqual(got, { error: a.error, fields: [] });
  assert.strictEqual(got.error?.line, 5);
  assert.deepStrictEqual(f.fieldsOf(null).error, { line: 0, message: "not a VOLAR sweep file" });
});

test("each edit sends its change", async () => {
  const f = await form();
  const a = answer("kinds");
  const cases: [string, string, Record<string, unknown>][] = [
    ["sweep.model", " b737.avl ", { op: "set", table: "sweep", key: "model", value: "b737.avl" }],
    ["sweep.mass", "", { op: "set", table: "sweep", key: "mass", value: null }],
    ["sweep.case", "3", { op: "set", table: "sweep", key: "case", value: 3 }],
    ["sweep.case", "", { op: "set", table: "sweep", key: "case", value: null }],
    ["sweep.load_factor", " 2.5 ", { op: "set", table: "sweep", key: "load_factor", value: 2.5 }],
    ["sweep.load_factor", "", { op: "set", table: "sweep", key: "load_factor", value: null }],
    ["sweep.sampling", "factorial", { op: "set", table: "sweep", key: "sampling", value: null }],
    ["sweep.fast", "false", { op: "set", table: "sweep", key: "fast", value: false }],
    ["output.columns", "CL, CD  Cm", { op: "set", table: "output", key: "columns", value: ["CL", "CD", "Cm"] }],
    ["output.columns", " ", { op: "set", table: "output", key: "columns", value: null }],
    ["parameter.0.path", "beta2", { op: "setParameterPath", index: 0, path: "beta2" }],
    [
      "parameter.0.values",
      "-1, 0 1e-1",
      { op: "setParameterValues", index: 0, values: { kind: "list", values: [-1, 0, 0.1] } },
    ],
    [
      "parameter.2.count",
      "5",
      { op: "setParameterValues", index: 2, values: { kind: "count", start: 0.1, stop: 0.3, count: 5 } },
    ],
    [
      "parameter.0.kind",
      "count",
      { op: "setParameterValues", index: 0, values: { kind: "count", start: 0, stop: 2.5, count: 2 } },
    ],
    ["parameter.1.kind", "list", { op: "setParameterValues", index: 1, values: { kind: "list", values: [0, 1] } }],
    [
      "parameter.2.kind",
      "bounds",
      { op: "setParameterValues", index: 2, values: { kind: "bounds", start: 0.1, stop: 0.3 } },
    ],
  ];
  for (const [id, text, want] of cases) {
    assert.deepStrictEqual(f.changeOf(a, id, text), { change: want }, `${id} = ${text}`);
  }
  assert.deepStrictEqual(f.addParameter(a), {
    op: "addParameter",
    path: "pb2V",
    values: { kind: "count", start: 0, stop: 10, count: 6 },
  });
  assert.deepStrictEqual(f.changeOf(answer("full"), "derived.0.expr", " 3 * alpha "), {
    change: { op: "setDerived", index: 0, expr: "3 * alpha" },
  });
});

test("text the form cannot take gets an exact message", async () => {
  const f = await form();
  const a = answer("kinds");
  const cases: [string, string, string][] = [
    ["sweep.model", "  ", "a sweep needs a model"],
    ["sweep.case", "two", 'case: "two" is not a number'],
    ["sweep.case", "1.5", 'case: "1.5" is not a whole number'],
    ["sweep.load_factor", "2.5 g", 'Load factor: "2.5 g" is not a number'],
    ["parameter.0.values", "", "values: give at least one number"],
    ["parameter.0.values", "1, x", 'values: "x" is not a number'],
    ["parameter.2.count", "2.5", 'count: "2.5" is not a whole number'],
    ["parameter.1.start", "", 'start: "" is not a number'],
    ["parameter.0.path", " ", "a parameter needs a path"],
    ["parameter.0.kind", "spiral", 'no value kind "spiral"'],
    ["parameter.7.path", "x", "no parameter 8"],
    ["bogus.key", "1", "no field bogus.key"],
  ];
  for (const [id, text, want] of cases) {
    assert.deepStrictEqual(f.changeOf(a, id, text), { error: want }, `${id} = ${text}`);
  }
});

test("the manifest offers the sweep editor for *.sweep.toml", () => {
  assert.deepStrictEqual(PKG.contributes.customEditors, [
    {
      viewType: "volar.sweepEditor",
      displayName: "VOLAR Sweep Editor",
      selector: [{ filenamePattern: "*.sweep.toml" }],
      priority: "option",
    },
  ]);
  const lang = PKG.contributes.languages.find((l: { id: string }) => l.id === "volar-sweep");
  assert.deepStrictEqual(lang, {
    id: "volar-sweep",
    aliases: ["VOLAR sweep file"],
    filenamePatterns: ["*.sweep.toml"],
  });
  const cmd = PKG.contributes.commands.find((c: { command: string }) => c.command === "volar.openSweepEditor");
  assert.deepStrictEqual(cmd, {
    command: "volar.openSweepEditor",
    title: "VOLAR: Open Sweep Editor",
    icon: "$(list-tree)",
  });
});

test("T1740: a named file that does not read gets a note under its field", async () => {
  const f = await form();
  const full = answer("full") as Answer & { files: Record<string, string | null> };
  assert.deepStrictEqual(full.files, { model: null, mass: null, run: null, polars: null });
  assert.deepStrictEqual(
    f.fieldsOf(full).fields.filter((x) => x.note !== undefined),
    [],
  );
  const missing = "mass file /w/plane.mass: No such file or directory (os error 2)";
  const { fields } = f.fieldsOf({ ...full, files: { model: null, mass: missing, run: null } });
  assert.deepStrictEqual(
    fields.filter((x) => x.note !== undefined).map((x) => [x.id, x.note]),
    [["sweep.mass", missing]],
  );
  // An answer without files (an older server) has no notes.
  const old: Record<string, unknown> = { ...full };
  delete old.files;
  assert.deepStrictEqual(
    f.fieldsOf(old).fields.filter((x) => x.note !== undefined),
    [],
  );
});

test("T1741: a picked file's name is relative to the sweep file, with / between folders", () => {
  const posix = "/w/sweeps/a.sweep.toml";
  assert.strictEqual(relativeName(posix, "/w/sweeps/plane.avl", false), "plane.avl");
  assert.strictEqual(relativeName(posix, "/w/sweeps/sub/deep/plane.mass", false), "sub/deep/plane.mass");
  assert.strictEqual(relativeName(posix, "/w/models/plane.run", false), "../models/plane.run");
  assert.strictEqual(relativeName(posix, "/w/sweeps", false), undefined);
  const win = "C:\\w\\sweeps\\a.sweep.toml";
  assert.strictEqual(relativeName(win, "C:\\w\\sweeps\\plane.avl", true), "plane.avl");
  assert.strictEqual(relativeName(win, "c:\\w\\sweeps\\sub\\plane.mass", true), "sub/plane.mass");
  assert.strictEqual(relativeName(win, "C:\\w\\models\\plane.run", true), "../models/plane.run");
  assert.strictEqual(relativeName(win, "D:\\w\\sweeps\\plane.avl", true), undefined);
  assert.deepStrictEqual(PICKED_FILES, {
    model: { label: "AVL geometry", extension: "avl", table: "sweep", save: false },
    mass: { label: "AVL mass file", extension: "mass", table: "sweep", save: false },
    run: { label: "AVL run cases", extension: "run", table: "sweep", save: false },
    polars: { label: "Section polars", extension: "polars", table: "sweep", save: false },
    csv: { label: "CSV", extension: "csv", table: "output", save: true },
  });
});

test("T2434: the mass and run fields show the server's companion note as their hint", async () => {
  const f = await form();
  const full = answer("full") as Answer & { files: Record<string, string | null> };
  const massNote = "`volar sweep` reads heavy.mass here, not the model's own plane.mass beside it";
  const runNote = "`volar sweep` reads sub/cruise.run here, not the model's own plane.run beside it";
  const shown = (a: unknown) =>
    f
      .fieldsOf(a as Answer)
      .fields.filter((x) => FILE_IDS.includes(x.id))
      .map((x) => [x.id, x.hint, x.note]);
  // The snapshot (no path) has none: the fields keep their own hints.
  assert.deepStrictEqual((full as Record<string, unknown>).companion_notes, { mass: null, run: null });
  const noted = { ...full, companion_notes: { mass: massNote, run: runNote } };
  assert.deepStrictEqual(shown(noted), [
    ["sweep.model", f.FIELD_HINTS.model, undefined],
    ["sweep.mass", massNote, undefined],
    ["sweep.run", runNote, undefined],
  ]);
  // A file that does not read keeps its note; an older server (no key)
  // leaves the hints as they were.
  const missing = "mass file plane.mass: No such file or directory (os error 2)";
  assert.deepStrictEqual(shown({ ...noted, files: { ...full.files, mass: missing } })[1], [
    "sweep.mass",
    undefined,
    missing,
  ]);
  const older = { ...full } as Record<string, unknown>;
  delete older.companion_notes;
  assert.deepStrictEqual(shown(older)[2], ["sweep.run", f.FIELD_HINTS.run, undefined]);
});

test("T1743: a name that leaves the sweep file's folder gets a hint, a missing file's note wins", async () => {
  const f = await form();
  assert.strictEqual(f.OUTSIDE_HINT, "outside the sweep file's folder: moving the folder breaks this name");
  for (const name of [
    "../plane.avl",
    "sub/../../plane.avl",
    "..\\plane.avl",
    "/w/plane.avl",
    "C:\\w\\plane.avl",
    "c:plane.avl",
    "\\\\server\\p.avl",
  ]) {
    assert.strictEqual(f.outsideFolder(name), true, name);
  }
  for (const name of [
    "plane.avl",
    "sub/plane.avl",
    "sub\\plane.avl",
    "..plane.avl",
    "a..b/x.avl",
    "",
    null,
    undefined,
  ]) {
    assert.strictEqual(f.outsideFolder(name), false, String(name));
  }
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; files: Record<string, string | null> };
  const outside = { ...full, sweep: { ...full.sweep, model: "../plane.avl", mass: "sub/plane.mass" } };
  assert.deepStrictEqual(
    f
      .fieldsOf(outside)
      .fields.filter((x) => FILE_IDS.includes(x.id) && (x.hint !== undefined || x.note !== undefined))
      .map((x) => [x.id, x.hint, x.note]),
    // T1980: the other files keep their own hints.
    [
      ["sweep.model", f.OUTSIDE_HINT, undefined],
      ["sweep.mass", f.FIELD_HINTS.mass, undefined],
      ["sweep.run", f.FIELD_HINTS.run, undefined],
    ],
  );
  const missing = "model file ../plane.avl: No such file or directory (os error 2)";
  const both = { ...outside, files: { model: missing, mass: null, run: null } };
  assert.deepStrictEqual(
    f
      .fieldsOf(both)
      .fields.filter((x) => FILE_IDS.includes(x.id) && (x.hint !== undefined || x.note !== undefined))
      .map((x) => [x.id, x.hint, x.note]),
    [
      ["sweep.model", undefined, missing],
      ["sweep.mass", f.FIELD_HINTS.mass, undefined],
      ["sweep.run", f.FIELD_HINTS.run, undefined],
    ],
  );
});

test("T1745: Run sweep is off while a named file is missing or the folder is untrusted", async () => {
  const f = await form();
  const full = answer("full") as Answer & { files: Record<string, string | null> };
  assert.deepStrictEqual(f.runState(full, true), { disabled: false, title: "Run volar sweep on this file" });
  assert.deepStrictEqual(f.runState(full, false), { disabled: true, title: "Trust this folder to run sweeps" });
  const mass = "mass file /w/plane.mass: No such file or directory (os error 2)";
  const run = "run file /w/plane.run: No such file or directory (os error 2)";
  assert.deepStrictEqual(f.runState({ ...full, files: { model: null, mass, run } }, true), {
    disabled: true,
    title: mass,
  });
  assert.deepStrictEqual(f.runState({ ...full, files: { model: null, mass: null, run } }, true), {
    disabled: true,
    title: run,
  });
  assert.deepStrictEqual(f.runState({ ...full, files: { model: null, mass, run } }, false), {
    disabled: true,
    title: "Trust this folder to run sweeps",
  });
  const old: Record<string, unknown> = { ...full };
  delete old.files;
  assert.deepStrictEqual(f.runState(old, true), { disabled: false, title: "Run volar sweep on this file" });
});

test("T1746: the point count beside Run sweep", async () => {
  const f = await form();
  const full = answer("full") as Answer & { points: number | null; sweep: Record<string, unknown> };
  assert.strictEqual(full.points, 5);
  assert.strictEqual(f.pointsText(full), "5 points");
  assert.strictEqual(f.pointsText(answer("kinds")), "2 points");
  assert.strictEqual(f.pointsText({ ...full, points: 1 }), "1 point");
  assert.strictEqual(f.pointsText({ ...full, points: 101 }), "101 points, more than max_points = 100");
  assert.strictEqual(f.pointsText({ ...full, points: 100 }), "100 points");
  assert.strictEqual(f.pointsText({ ...full, points: null }), "more points than max_points = 100");
  const unlimited = { ...full, sweep: { ...full.sweep, max_points: null } };
  assert.strictEqual(f.pointsText({ ...unlimited, points: null }), "too many points to count");
  assert.strictEqual(f.pointsText({ ...unlimited, points: 10 ** 6 }), "1000000 points");
  assert.strictEqual(f.pointsText(answer("error")), "");
  const old: Record<string, unknown> = { ...full };
  delete old.points;
  assert.strictEqual(f.pointsText(old), "");
});

test("T1930: the max_points field names the point count and the refusal", async () => {
  const f = await form();
  const full = answer("full") as Answer & { points: number | null; sweep: Record<string, unknown> };
  const field = (a: unknown) => f.fieldsOf(a).fields.find((x) => x.id === "sweep.max_points");
  const hint = f.FIELD_HINTS.max_points;
  assert.strictEqual(field(full)?.hint, `${hint} (the sweep has 5 points)`);
  assert.strictEqual(field(full)?.note, undefined);
  assert.strictEqual(f.maxPointsHint({ ...full, points: 1 }), `${hint} (the sweep has 1 point)`);
  assert.strictEqual(f.maxPointsHint({ ...full, points: null }), hint);
  assert.strictEqual(f.maxPointsNote({ ...full, points: 100 }), "");
  assert.strictEqual(field({ ...full, points: 100 })?.note, undefined);
  const over = "the sweep has 101 points, more than max_points = 100";
  assert.strictEqual(f.maxPointsNote({ ...full, points: 101 }), over);
  assert.strictEqual(field({ ...full, points: 101 })?.note, over);
  assert.strictEqual(
    f.maxPointsNote({ ...full, points: null }),
    "the sweep has too many points to count, more than max_points = 100",
  );
  const unlimited = { ...full, sweep: { ...full.sweep, max_points: null } };
  assert.strictEqual(f.maxPointsNote({ ...unlimited, points: 10 ** 6 }), "");
  const old: Record<string, unknown> = { ...full };
  delete old.points;
  assert.strictEqual(f.maxPointsNote(old), "");
  assert.strictEqual(f.maxPointsHint(old), hint);
});

test("T1931: a derived expression that divides by zero gets the refusal as its note", async () => {
  const f = await form();
  const full = answer("full") as Answer & { derived_error: unknown; sweep: Record<string, unknown> };
  assert.strictEqual(full.derived_error, null);
  const expr = (a: unknown) => f.fieldsOf(a).fields.find((x) => x.id === "derived.0.expr");
  assert.strictEqual(expr(full)?.note, undefined);
  const message = "`expr` of `Sref` divides by zero";
  assert.strictEqual(expr({ ...full, derived_error: { line: 23, message } })?.note, message);
  // Another line's error is not this field's.
  assert.strictEqual(expr({ ...full, derived_error: { line: 24, message } })?.note, undefined);
  const old: Record<string, unknown> = { ...full };
  delete old.derived_error;
  assert.strictEqual(expr(old)?.note, undefined);
});

test("T1938: Run sweep is off while a derived expression divides by zero", async () => {
  const f = await form();
  const full = answer("full") as Answer & { derived_error: unknown };
  const on = { disabled: false, title: "Run volar sweep on this file" };
  assert.deepStrictEqual(f.runState(full, true), on);
  const zero = { ...full, derived_error: { line: 23, message: "`expr` of `Sref` divides by zero" } };
  assert.deepStrictEqual(f.runState(zero, true), {
    disabled: true,
    title: "line 23: `expr` of `Sref` divides by zero",
  });
  // An untrusted folder still says so first.
  assert.deepStrictEqual(f.runState(zero, false), { disabled: true, title: "Trust this folder to run sweeps" });
});

test("T1747: Run sweep is off over max_points", async () => {
  const f = await form();
  const full = answer("full") as Answer & { points: number | null; sweep: Record<string, unknown> };
  const on = { disabled: false, title: "Run volar sweep on this file" };
  assert.deepStrictEqual(f.runState({ ...full, points: 100 }, true), on);
  assert.deepStrictEqual(f.runState({ ...full, points: 101 }, true), {
    disabled: true,
    title: "101 points, more than max_points = 100",
  });
  assert.deepStrictEqual(f.runState({ ...full, points: null }, true), {
    disabled: true,
    title: "more points than max_points = 100",
  });
  const unlimited = { ...full, sweep: { ...full.sweep, max_points: null } };
  assert.deepStrictEqual(f.runState({ ...unlimited, points: null }, true), on);
  assert.deepStrictEqual(f.runState({ ...unlimited, points: 10 ** 6 }, true), on);
  const missing = "mass file /w/plane.mass: No such file or directory (os error 2)";
  assert.deepStrictEqual(f.runState({ ...full, points: 101, files: { model: null, mass: missing, run: null } }, true), {
    disabled: true,
    title: missing,
  });
});

test("T1748: the points preview's rows", async () => {
  const f = await form();
  assert.deepStrictEqual(
    f.previewOf({
      parameters: ["alpha", "WING.section2.chord"],
      total: 24,
      points: [
        [0, 0.5],
        [2.5, -1e-7],
      ],
    }),
    {
      caption: "The first 2 of 24 points:",
      header: ["#", "alpha", "WING.section2.chord"],
      rows: [
        ["1", "0", "0.5"],
        ["2", "2.5", "-1e-7"],
      ],
    },
  );
  assert.deepStrictEqual(f.previewOf({ parameters: ["alpha"], total: 2, points: [[0], [4]] }), {
    caption: "All 2 points:",
    header: ["#", "alpha"],
    rows: [
      ["1", "0"],
      ["2", "4"],
    ],
  });
  assert.deepStrictEqual(f.previewOf({ parameters: ["alpha"], total: 1, points: [[3]] }).caption, "The point:");
  // T1892: geometries and design sets, named only when more than one.
  const groups = (geometries: number, design_sets: number, total = 2) =>
    f.previewOf({
      parameters: ["Sref", "Des1"],
      total,
      points: [
        [10, 0],
        [12, 1],
      ],
      geometries,
      design_sets,
    }).caption;
  assert.strictEqual(groups(2, 1), "All 2 points (2 geometries):");
  assert.strictEqual(groups(1, 2), "All 2 points (2 design sets):");
  assert.strictEqual(groups(2, 2, 40), "The first 2 of 40 points (2 geometries, 2 design sets):");
  assert.strictEqual(groups(1, 1), "All 2 points:");
  assert.deepStrictEqual(f.previewOf({ parameters: ["a", "b"], total: 1000000, points: null }), {
    caption: "1000000 points: too many to preview.",
    header: [],
    rows: [],
  });
  assert.deepStrictEqual(f.previewOf({ parameters: ["a"], total: null, points: null }), {
    caption: "Too many points to count or preview.",
    header: [],
    rows: [],
  });
  assert.deepStrictEqual(f.previewOf(null), {
    caption: "The file does not parse: no points to preview.",
    header: [],
    rows: [],
  });
});

test("T2594: the points preview shows the derived values after the parameters", async () => {
  const f = await form();
  const answer = {
    parameters: ["alpha", "WING.section1.chord"],
    total: 3,
    points: [
      [0, 0.9],
      [2.5, 1.1],
      [5, 1.37],
    ],
    derived: {
      paths: ["WING.section2.chord", "Sref"],
      points: [
        [0.425, 10],
        [0.515, 11],
        [-1e-7, 12],
      ],
    },
    geometries: 3,
    design_sets: 1,
  };
  assert.deepStrictEqual(f.previewOf(answer), {
    caption: "All 3 points (3 geometries):",
    header: ["#", "alpha", "WING.section1.chord", "WING.section2.chord", "Sref"],
    rows: [
      ["1", "0", "0.9", "0.425", "10"],
      ["2", "2.5", "1.1", "0.515", "11"],
      ["3", "5", "1.37", "-1e-7", "12"],
    ],
  });
  const plain = { ...answer, derived: undefined };
  assert.deepStrictEqual(f.previewOf(plain).header, ["#", "alpha", "WING.section1.chord"]);
  assert.deepStrictEqual(f.previewOf(plain).rows[2], ["3", "5", "1.37"]);
});

test("T1749: a preview stays while the sweep is the same", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; points: number };
  const key = f.sweepKey(full);
  assert.strictEqual(key, JSON.stringify(full.sweep));
  // The same sweep (a redraw, or a change of a file's note) keeps it.
  assert.strictEqual(f.keepPreview(key, JSON.parse(JSON.stringify(full))), true);
  assert.strictEqual(f.keepPreview(key, { ...full, files: { model: "x", mass: null, run: null } }), true);
  // Another sweep drops it.
  assert.strictEqual(f.keepPreview(key, { ...full, sweep: { ...full.sweep, case: 3 } }), false);
  assert.strictEqual(f.keepPreview(key, answer("kinds")), false);
  assert.strictEqual(f.keepPreview(key, answer("error")), false);
  assert.strictEqual(f.sweepKey(answer("error")), null);
  assert.strictEqual(f.keepPreview(null, answer("error")), false);
});

test("T1750: the preview copies as tab-separated text", async () => {
  const f = await form();
  const p = f.previewOf({
    parameters: ["alpha", "WING.section2.chord"],
    total: 24,
    points: [
      [0, 0.5],
      [2.5, -1e-7],
    ],
  });
  assert.strictEqual(f.previewText(p), "#\talpha\tWING.section2.chord\n1\t0\t0.5\n2\t2.5\t-1e-7\n");
  assert.strictEqual(f.previewText(f.previewOf(null)), "");
  // T2991: a tab or a line end inside a cell doesn't part it.
  const parted = {
    caption: "",
    header: ["#", "a\tb", "error"],
    rows: [
      ["1", "0.5", "one\r\n  two\t three\n"],
      ["2", "", "x  y"],
    ],
  };
  assert.strictEqual(f.previewText(parted), "#\ta b\terror\n1\t0.5\tone two three \n2\t\tx  y\n");
  // T3076: nor is it pasted as a formula.
  const formula = {
    caption: "",
    header: ["#", "-a"],
    rows: [
      ["1", "-0.5"],
      ["2", "+1+1"],
    ],
  };
  assert.strictEqual(f.previewText(formula), "#\t'-a\n1\t-0.5\n2\t'+1+1\n");
  assert.strictEqual(
    f.previewMarkdown("Points", p),
    "### Points\n\n| # | alpha | WING.section2.chord |\n| --- | ---: | ---: |\n| 1 | 0 | 0.5 |\n| 2 | 2.5 | -1e-7 |\n",
  );
  assert.strictEqual(f.previewMarkdown("Points", f.previewOf(null)), "");
});

test("T2744: a sweep editor's table as Markdown is written as the results panel's", async () => {
  const f = await form();
  const header = ["#", "a|b", "error"];
  const rows = [
    ["1", "0.5", ""],
    ["2", "", "no | trim\\\\ found"],
    ["3", "", "two\r\n  lines"],
  ];
  const text = f.previewMarkdown("out|1.csv", { header, rows });
  assert.strictEqual(
    text,
    "### out|1.csv\n\n| # | a\\|b | error |\n| --- | ---: | ---: |\n" +
      "| 1 | 0.5 |  |\n| 2 |  | no \\| trim\\\\\\\\ found |\n| 3 |  | two lines |\n",
  );
  // The same writing as the results panel's MD button.
  assert.strictEqual(
    f.previewMarkdown("Totals", { header, rows }),
    tableMarkdown({ title: "Totals", columns: header, rows }),
  );
});

test("T1751: the parameter path suggestions", async () => {
  const f = await form();
  const names = ["alpha", "beta", "pb2V", "qc2V", "rb2V", "Mach", "CDo", "X_cg", "Y_cg", "Z_cg"];
  assert.deepStrictEqual(f.pathOptions(answer("full")), names);
  assert.deepStrictEqual(f.pathOptions(answer("kinds")), names);
  const withModel = { ...answer("full"), paths: [...names, "flap", "Sref", "Wing.section2.chord"] };
  assert.deepStrictEqual(f.pathOptions(withModel), [...names, "flap", "Sref", "Wing.section2.chord"]);
  assert.deepStrictEqual(f.pathOptions(answer("error")), []);
  assert.deepStrictEqual(f.pathOptions({ ...answer("full"), paths: ["alpha", 3, null] }), ["alpha"]);
  assert.deepStrictEqual(f.pathOptions(null), []);
});

test("T1752: a parameter path the model does not have gets a note", async () => {
  const f = await form();
  const full = answer("full") as Answer & { paths: string[] };
  assert.deepStrictEqual(f.RUN_CASE_NAMES, full.paths);
  const notes = (a: unknown) =>
    f
      .fieldsOf(a)
      .fields.filter((x) => x.id.startsWith("parameter.") && x.note !== undefined)
      .map((x) => [x.id, x.note]);
  // Only the run-case names (the model did not read): no notes.
  assert.deepStrictEqual(notes(full), []);
  const known = { ...full, paths: [...full.paths, "flap", "WING.section2.chord"] };
  assert.deepStrictEqual(notes(known), []);
  const other = { ...full, paths: [...full.paths, "flap", "Wing.section2.chord"] };
  assert.deepStrictEqual(notes(other), [
    ["parameter.1.path", "`WING.section2.chord` is not a run-case variable, control, design variable or model path"],
  ]);
});

test("T1753: the names fields complete the name after the last comma", async () => {
  const f = await form();
  const full = answer("full");
  const columns = f.namesFor(full, "output.columns");
  assert.strictEqual(columns.length, 94); // the three stall columns (T3667, T3694), 16 outputs, 4 moments as AVL prints them (T2595), past_mcr (T2680), 2 mesh errors (T2828), 25 mode columns (T1888 added MODE.cond), n_alpha and cap (T1283), sp_level (T1905), the Dutch roll's three (T2733, T2741), three more levels (T2750), the joined roll and spiral's six (T3162), 24 more derivatives (T3280), the neutral point and static margin (T3312), the two of a pull-up (T3944)
  assert.deepStrictEqual(columns.slice(0, 3), ["CL", "CD", "CY"]);
  assert.deepStrictEqual(f.listCompletions("CL, C", columns), [
    "CL, CD",
    "CL, CY",
    "CL, Cl",
    "CL, Cm",
    "CL, Cn",
    "CL, CLff",
    "CL, CDff",
    "CL, CYff",
    "CL, CLa",
    "CL, CYb",
    "CL, Clp",
    "CL, Cmq",
    "CL, Cnr",
    "CL, Cma",
    "CL, Cl_std",
    "CL, Cl_stab",
    "CL, Cn_std",
    "CL, Cn_stab",
    "CL, CL_mesh_error",
    "CL, CDind_mesh_error",
    "CL, CLb",
    "CL, CLp",
    "CL, CLq",
    "CL, CLr",
    "CL, CYa",
    "CL, CYp",
    "CL, CYq",
    "CL, CYr",
    "CL, CDa",
    "CL, CDb",
    "CL, CDp",
    "CL, CDq",
    "CL, CDr",
    "CL, Cla",
    "CL, Clb",
    "CL, Clq",
    "CL, Clr",
    "CL, Cmb",
    "CL, Cmp",
    "CL, Cmr",
    "CL, Cna",
    "CL, Cnb",
    "CL, Cnp",
    "CL, Cnq",
  ]);
  assert.deepStrictEqual(f.listCompletions("CL,Cm,dutch_roll.z", columns), ["CL,Cm, dutch_roll.zeta"]);
  assert.deepStrictEqual(f.listCompletions("", ["CL", "CD"]), ["CL", "CD"]);
  assert.deepStrictEqual(f.listCompletions("CL, ", ["CL", "CD"]), ["CL, CD"]);
  assert.deepStrictEqual(f.listCompletions("CL, x", ["CL", "CD"]), []);

  // T3281: the columns about one surface or body once their kind is typed.
  const parts = ["Wing", "Stab", "Fuselage H"];
  const kinds = ["CLa", "Cma", "Cmq", "Cnb"];
  const model = [
    ...columns,
    ...parts.map((p) => `downwash(${p})`),
    ...parts.flatMap((p) => kinds.map((k) => `${k}(${p})`)),
  ];
  const starting = (start: string) => columns.filter((c) => c.startsWith(start));
  assert.deepStrictEqual(f.listCompletions("C", model), starting("C"));
  assert.deepStrictEqual(f.listCompletions("Cm", model), ["Cm", "Cmq", "Cma", "Cmb", "Cmp", "Cmr"]);
  const cma = parts.map((p) => `Cma(${p})`);
  assert.deepStrictEqual(f.listCompletions("Cma", model), ["Cma", ...cma]);
  assert.deepStrictEqual(f.listCompletions("Cma(", model), cma);
  assert.deepStrictEqual(f.listCompletions("CL, Cma(Stab), Cma(", model), [
    "CL, Cma(Stab), Cma(Wing)",
    "CL, Cma(Stab), Cma(Fuselage H)",
  ]);
  assert.deepStrictEqual(f.listCompletions("Cma(F", model), ["Cma(Fuselage H)"]);
  // No `downwash` for the whole airplane: its start, once.
  assert.deepStrictEqual(f.listCompletions("", model), [...columns, "downwash("]);
  assert.deepStrictEqual(f.listCompletions("CL, do", model), ["CL, downwash("]);
  // T3961: nor of the shear and the bending moment.
  const carried = [...model, ...parts.flatMap((p) => [`shear(${p})`, `bending(${p})`])];
  assert.deepStrictEqual(f.listCompletions("", carried), [...columns, "downwash(", "shear(", "bending("]);
  assert.deepStrictEqual(f.listCompletions("bending(W", carried), ["bending(Wing)"]);
  assert.deepStrictEqual(
    f.listCompletions("downwash", model),
    parts.map((p) => `downwash(${p})`),
  );
  // Every column is offered in the end.
  for (const name of model) {
    assert.ok(
      f.listCompletions(name.replace(/\(.*/, "("), model).concat(f.listCompletions(name, model)).includes(name),
      name,
    );
  }
  const withModel = { ...full, paths: [...f.RUN_CASE_NAMES, "flap", "Sref", "Wing.section2.chord"] };
  assert.deepStrictEqual(f.namesFor(withModel, "output.sensitivities"), ["Mach", "Sref", "Wing.section2.chord"]);
  assert.deepStrictEqual(f.namesFor(withModel, "sweep.model"), []);
  assert.deepStrictEqual(f.namesFor(answer("error"), "output.columns"), []);
});

test("T1754: unknown columns and sensitivities get a note", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; paths: string[] };
  const notes = (a: unknown) =>
    f
      .fieldsOf(a)
      .fields.filter((x) => x.id.startsWith("output.") && x.note !== undefined)
      .map((x) => [x.id, x.note]);
  // CL, Cm are known; the model did not read, so Sref is not checked.
  assert.deepStrictEqual(notes(full), []);
  const withModel = { ...full, paths: [...full.paths, "flap", "Sref", "WING.section2.chord"] };
  assert.deepStrictEqual(notes(withModel), []);
  const bad = {
    ...withModel,
    sweep: {
      ...full.sweep,
      columns: [
        { name: "CL", line: 28 },
        { name: "CLtot", line: 28 },
        { name: "dutch_roll.zeta", line: 28 },
      ],
      sensitivities: [
        { name: "flap", line: 29 },
        { name: "Bref", line: 29 },
      ],
    },
  };
  assert.deepStrictEqual(notes(bad), [
    ["output.columns", "`CLtot` is not a column volar sweep knows"],
    // T1955: with the nearest model path of each.
    ["output.sensitivities", "`flap`, `Bref` are not model paths of the model; for `Bref` did you mean `Sref`?"],
  ]);
});

test("T3249: header values that the base run case holds aren't offered, and say why", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; paths: string[] };
  assert.deepStrictEqual((full as { held?: unknown }).held, []);
  const paths = [...full.paths, "flap", "Sref", "Xref", "CDp", "WING.section2.chord"];
  const held = [
    { path: "Mach", swept: null, sensitivity: "no slope to Mach" },
    { path: "Xref", swept: "sweep X_cg", sensitivity: "no slope to Xref" },
  ];
  const plain = { ...full, paths };
  const a = { ...plain, held };
  const slopes = ["Mach", "Sref", "Xref", "CDp", "WING.section2.chord"];
  // Without `held` (an older server) every known name.
  for (const older of [plain, { ...plain, held: "?" }, { ...plain, held: [null, {}] }]) {
    assert.deepStrictEqual(f.offeredFor(older, "output.sensitivities"), slopes);
    assert.deepStrictEqual(f.offeredFor(older, "parameter.0.path"), paths);
  }
  assert.deepStrictEqual(f.offeredFor(a, "output.sensitivities"), ["Sref", "CDp", "WING.section2.chord"]);
  // A sweep over the Mach number is one over the run case's own.
  assert.deepStrictEqual(f.offeredFor(a, "derived.1.path"), ["Mach", "Sref", "CDp", "WING.section2.chord"]);
  assert.deepStrictEqual(
    f.offeredFor(a, "parameter.2.path"),
    paths.filter((p) => p !== "Xref"),
  );
  assert.deepStrictEqual(f.offeredFor(a, "output.columns"), f.namesFor(a, "output.columns"));
  assert.deepStrictEqual(f.offeredFor(a, "sweep.model"), []);

  const sweep = (names: string[], parameter: string, derived: string) => ({
    ...a,
    sweep: {
      ...full.sweep,
      sensitivities: names.map((name) => ({ name, line: 29 })),
      parameters: [{ path: parameter, line: 5, values: { kind: "list", values: [0] } }],
      derived: [{ path: derived, expr: "1", line: 9 }],
    },
  });
  const notes = (x: unknown) =>
    ["output.sensitivities", "parameter.0.path", "derived.0.path"].map(
      (id) => f.fieldsOf(x).fields.find((y) => y.id === id)?.note,
    );
  assert.deepStrictEqual(notes(sweep(["Sref", "Xref", "Mach"], "Xref", "Xref")), [
    "no slope to Xref; no slope to Mach",
    "sweep X_cg",
    "sweep X_cg",
  ]);
  assert.deepStrictEqual(notes(sweep(["Mach", "flap"], "Mach", "Sref")), [
    "`flap` is not a model path of the model; no slope to Mach",
    undefined,
    undefined,
  ]);
  assert.deepStrictEqual(notes(sweep(["Sref"], "alpha", "CDp")), [undefined, undefined, undefined]);
});

test("T1953: an unknown column's note names the nearest known columns", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; columns: string[] };
  // The rule of volar-lsp's quick fixes (crates/volar-lsp/tests/sweep.rs).
  assert.deepStrictEqual(f.nearestNames("Cmm", full.columns), ["Cm", "Cmq", "Cma"]);
  assert.deepStrictEqual(f.nearestNames("CLtot", full.columns), []);
  assert.deepStrictEqual(f.nearestNames("rol.re", full.columns), ["roll.re"]);
  const cols = (names: string[]) => ({
    ...full,
    sweep: { ...full.sweep, columns: names.map((name) => ({ name, line: 28 })) },
  });
  const note = (a: unknown) => f.fieldsOf(a).fields.find((x) => x.id === "output.columns")?.note;
  assert.strictEqual(
    note(cols(["CL", "Cmm"])),
    "`Cmm` is not a column volar sweep knows; for `Cmm` did you mean `Cm`, `Cmq` or `Cma`?",
  );
  assert.strictEqual(
    note(cols(["rol.re", "CLtot"])),
    "`rol.re`, `CLtot` are not columns volar sweep knows; for `rol.re` did you mean `roll.re`?",
  );
});

test("T1954: an unknown parameter path's note names the nearest paths", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; paths: string[] };
  const withModel = { ...full, paths: [...full.paths, "elevator", "Sref", "WING.angle"] };
  const params = (path: string) => ({
    ...withModel,
    sweep: {
      ...full.sweep,
      parameters: [{ path, line: 13, values: { kind: "list", values: [0] } }],
    },
  });
  const note = (a: unknown) => f.fieldsOf(a).fields.find((x) => x.id === "parameter.0.path")?.note;
  assert.strictEqual(
    note(params("alpah")),
    "`alpah` is not a run-case variable, control, design variable or model path; did you mean `alpha`?",
  );
  assert.strictEqual(
    note(params("WING.angel")),
    "`WING.angel` is not a run-case variable, control, design variable or model path; did you mean `WING.angle`?",
  );
  assert.strictEqual(
    note(params("nothing.like.it")),
    "`nothing.like.it` is not a run-case variable, control, design variable or model path",
  );
  assert.strictEqual(note(params("alpha")), undefined);
});

test("T1955: an unknown sensitivity's note names the nearest model paths", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; paths: string[] };
  const withModel = { ...full, paths: [...full.paths, "elevator", "Sref", "STAB.angle"] };
  const sens = (names: string[]) => ({
    ...withModel,
    sweep: { ...full.sweep, sensitivities: names.map((name) => ({ name, line: 29 })) },
  });
  const note = (a: unknown) => f.fieldsOf(a).fields.find((x) => x.id === "output.sensitivities")?.note;
  assert.strictEqual(
    note(sens(["Sref", "STAB.angel"])),
    "`STAB.angel` is not a model path of the model; for `STAB.angel` did you mean `STAB.angle`?",
  );
  // `elevator` is a control, not a model path: no suggestion of it.
  assert.strictEqual(note(sens(["elevatr"])), "`elevatr` is not a model path of the model");
});

test("T1956: a derived path that is not a model path gets a note", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; paths: string[] };
  const note = (a: unknown) => f.fieldsOf(a).fields.find((x) => x.id === "derived.0.path")?.note;
  // The fixture's derived path is Sref; without the model nothing is checked.
  assert.strictEqual(note(full), undefined);
  const withModel = { ...full, paths: [...full.paths, "elevator", "Sref", "STAB.angle"] };
  assert.strictEqual(note(withModel), undefined);
  const derived = (path: string) => ({
    ...withModel,
    sweep: { ...full.sweep, derived: [{ path, expr: "2", line: 23 }] },
  });
  assert.strictEqual(
    note(derived("STAB.angel")),
    "`STAB.angel` is not a model path of the model; did you mean `STAB.angle`?",
  );
  assert.strictEqual(note(derived("elevator")), "`elevator` is not a model path of the model");
});

test("T3091: a note that names one right spelling has a button that takes it", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; paths: string[] };
  const withModel = { ...full, paths: [...full.paths, "elevator", "Sref", "STAB.angle", "WING.angle"] };
  const fill = (id: string, sweep: Record<string, unknown>, of: unknown = withModel) => {
    const field = f.fieldsOf({ ...(of as object), sweep: { ...full.sweep, ...sweep } }).fields.find((x) => x.id === id);
    assert.ok(field !== undefined, id);
    // A button always goes with the words of what is wrong.
    assert.ok(field.fill === undefined || field.note !== undefined, id);
    return field.fill;
  };
  const named = (names: string[]) => names.map((name) => ({ name, line: 28 }));
  const columns = (names: string[]) => fill("output.columns", { columns: named(names) });
  const set = (key: string, value: string[]) => ({ op: "set", table: "output", key, value });
  assert.deepStrictEqual(columns(["CL", "rol.re", "Cm"]), {
    label: "Use roll.re",
    change: set("columns", ["CL", "roll.re", "Cm"]),
  });
  // Two of them at once; one without a right name, or with several, is left as it is.
  assert.deepStrictEqual(columns(["rol.re", "CLtot", "Cmm", "spirl.re"]), {
    label: "Use roll.re, spiral.re",
    change: set("columns", ["roll.re", "CLtot", "Cmm", "spiral.re"]),
  });
  // Nothing is sure: no name, several names, one that is there already, all right.
  for (const names of [["CLtot"], ["CL", "Cmm"], ["roll.re", "rol.re"], ["CL"]]) {
    assert.strictEqual(columns(names), undefined, names.join());
  }
  // Two wrong ones of the same name: only one can take it.
  assert.deepStrictEqual(columns(["rol.re", "rll.re"])?.change, set("columns", ["roll.re", "rll.re"]));
  assert.deepStrictEqual(fill("output.sensitivities", { sensitivities: named(["Sref", "STAB.angel"]) }), {
    label: "Use STAB.angle",
    change: set("sensitivities", ["Sref", "STAB.angle"]),
  });
  // The paths of the second parameter and of a derived value.
  const values = { kind: "list", values: [0] };
  const swept = (...paths: string[]) => paths.map((path) => ({ path, line: 13, values }));
  const second = (...paths: string[]) => fill("parameter.1.path", { parameters: swept(...paths), derived: [] });
  assert.deepStrictEqual(second("beta", "alpah"), {
    label: "Use alpha",
    change: { op: "setParameterPath", index: 1, path: "alpha" },
  });
  assert.strictEqual(second("alpha", "alpah"), undefined, "the first one has it");
  assert.strictEqual(second("beta", "nothing.like.it"), undefined);
  assert.strictEqual(second("beta", "alpha"), undefined);
  const derived = (path: string, parameters: unknown[]) =>
    fill("derived.0.path", { parameters, derived: [{ path, expr: "2", line: 23 }] });
  assert.deepStrictEqual(derived("STAB.angel", swept("alpha")), {
    label: "Use STAB.angle",
    change: { op: "setDerived", index: 0, path: "STAB.angle" },
  });
  assert.strictEqual(derived("STAB.angel", swept("STAB.angle")), undefined, "a parameter has it");
  assert.strictEqual(derived("Sref", swept("alpha")), undefined);
  // No category and class is surer than another for a level column: words alone.
  const level = f
    .fieldsOf({ ...withModel, sweep: { ...full.sweep, hq: null, columns: named(["sp_level"]) } })
    .fields.find((x) => x.id === "output.hq");
  assert.match(level?.note ?? "", /`hq_category` and `hq_class`/);
  assert.strictEqual(level?.fill, undefined);
});

test("T1957: a derived path field suggests the model paths", async () => {
  const f = await form();
  const full = answer("full") as Answer & { paths: string[] };
  const withModel = { ...full, paths: [...full.paths, "elevator", "Sref", "STAB.angle"] };
  assert.deepStrictEqual(f.namesFor(withModel, "derived.0.path"), ["Mach", "Sref", "STAB.angle"]);
  assert.deepStrictEqual(f.namesFor(withModel, "derived.3.path"), f.namesFor(withModel, "output.sensitivities"));
  assert.deepStrictEqual(f.listCompletions("STAB.a", f.namesFor(withModel, "derived.0.path")), ["STAB.angle"]);
  assert.deepStrictEqual(f.namesFor(withModel, "derived.0.expr"), []);
});

test("T1958: a derived expression suggests the parameter names", async () => {
  const f = await form();
  const names = ["alpha", "WING.section1.chord", "WING.section2.chord"];
  assert.deepStrictEqual(f.expressionCompletions("2 * WI", names), [
    "2 * WING.section1.chord",
    "2 * WING.section2.chord",
  ]);
  assert.deepStrictEqual(f.expressionCompletions("0.5*(al", names), ["0.5*(alpha"]);
  assert.deepStrictEqual(f.expressionCompletions("WING.section1.", names), ["WING.section1.chord"]);
  // A finished name, a number or an operator at the end: nothing.
  assert.deepStrictEqual(f.expressionCompletions("2 * alpha", names), []);
  assert.deepStrictEqual(f.expressionCompletions("2 * ", names), []);
  assert.deepStrictEqual(f.expressionCompletions("2.5", names), []);
});

test("T1959: a refused derived value's message is its field's note", async () => {
  const f = await form();
  // `volar sweep --dry-run` on tests/data/sweepfile/sweep.toml with
  // [[derived]] path = "Bref", expr = "2 * chord" appended.
  const msg = "line 20: `expr`: `c` at column 5 starts no number, parameter path or `(`";
  assert.strictEqual(f.refusedNote("derived.0.expr", msg), msg);
  assert.strictEqual(f.refusedNote("derived.2.path", msg), msg);
  // Other fields keep their refusals above the form only.
  assert.strictEqual(f.refusedNote("sweep.title", msg), null);
  assert.strictEqual(f.refusedNote("derived.0.exprs", msg), null);
  assert.strictEqual(f.refusedNote(null, msg), null);
  assert.strictEqual(f.refusedNote("derived.0.expr", ""), null);
});

test("T1960: a refused parameter change's message is its field's note", async () => {
  const f = await form();
  // `volar sweep --dry-run` on a sweep file whose parameter has `values = []`.
  const msg = "line 6: `values` is empty";
  assert.strictEqual(f.refusedNote("parameter.0.values", msg), msg);
  assert.strictEqual(f.refusedNote("parameter.1.path", msg), msg);
  assert.strictEqual(f.refusedNote("parameter.3.kind", msg), msg);
  assert.strictEqual(f.refusedNote("parameter.x.values", msg), null);
  assert.strictEqual(f.refusedNote("parameters.0.values", msg), null);
});

test("T1961: a new input clears that field's refused note", async () => {
  const f = await form();
  const msg = "line 6: `values` is empty";
  const after = f.nextRefusedNotes({}, { type: "refused", id: "parameter.0.values", message: msg });
  assert.deepStrictEqual(after, { "parameter.0.values": msg });
  const other = f.nextRefusedNotes(after, { type: "refused", id: "derived.0.expr", message: "line 20: x" });
  assert.deepStrictEqual(other, { "parameter.0.values": msg, "derived.0.expr": "line 20: x" });
  // Typing in one field clears only its note; the old state stays as it was.
  assert.deepStrictEqual(f.nextRefusedNotes(other, { type: "input", id: "parameter.0.values" }), {
    "derived.0.expr": "line 20: x",
  });
  assert.deepStrictEqual(other, { "parameter.0.values": msg, "derived.0.expr": "line 20: x" });
  // A refusal of a field without notes changes nothing.
  assert.deepStrictEqual(f.nextRefusedNotes(after, { type: "refused", id: "sweep.title", message: msg }), after);
});

test("T1962: the docs say where a refused form change's message shows", async () => {
  const f = await form();
  const docs = fs.readFileSync(path.resolve(ROOT, "..", "..", "docs", "vscode-model.md"), "utf8");
  const section = docs.slice(docs.indexOf("# `volar/sweepEdit`"), docs.indexOf("# `volar/run`"));
  const flat = section.replace(/\s+/g, " ");
  assert.ok(flat.includes("The sweep editor shows that message above the form"), flat);
  // Every field kind the docs name gets the note, and only those.
  for (const id of ["parameter.0.path", "parameter.0.kind", "parameter.0.values", "derived.0.path", "derived.0.expr"]) {
    assert.ok(f.refusedNote(id, "line 1: x") !== null, id);
  }
  for (const name of [
    "`parameter.N.path`",
    "`derived.N.path`",
    "`derived.N.expr`",
    "until the field is edited again",
  ]) {
    assert.ok(flat.includes(name), name);
  }
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\s+/g, " ");
  assert.ok(readme.includes("under its field until you edit the field again"));
});

test("T1963: a refused columns or sensitivities change is that field's note", async () => {
  const f = await form();
  // `volar sweep --dry-run` on a sweep file with `columns = ["CL", "CL"]`.
  const msg = "line 9: column `CL` is listed twice";
  assert.strictEqual(f.refusedNote("output.columns", msg), msg);
  assert.strictEqual(f.refusedNote("output.sensitivities", msg), msg);
  assert.strictEqual(f.refusedNote("output.columnsx", msg), null);
});

test("T1964: a refused sampling, samples or seed change is that field's note", async () => {
  const f = await form();
  // `volar sweep --dry-run` on lhs sweep files with `samples = 0` and `seed = -1`.
  const samples = "line 5: `samples` must be a positive integer";
  const seed = "line 6: `seed` must be an integer of at least 0";
  assert.strictEqual(f.refusedNote("sweep.samples", samples), samples);
  assert.strictEqual(f.refusedNote("sweep.seed", seed), seed);
  assert.strictEqual(f.refusedNote("sweep.sampling", samples), samples);
});

test("T1965: a refused run case change is the case field's note", async () => {
  const f = await form();
  // `volar sweep --dry-run` on a sweep file with `case = 0`.
  const msg = "line 4: `case` must be a positive integer";
  assert.strictEqual(f.refusedNote("sweep.case", msg), msg);
  assert.deepStrictEqual(f.nextRefusedNotes({}, { type: "refused", id: "sweep.case", message: msg }), {
    "sweep.case": msg,
  });
  // The webview hides the field's own note while the refused one shows.
  const js = fs.readFileSync(path.join(ROOT, "media", "sweep.js"), "utf8");
  assert.ok(js.includes('own.hidden = typeof refused[id] === "string";'));
});

test("T1966: a refused CSV file change is the CSV field's note", async () => {
  const f = await form();
  // `volar sweep --dry-run` on a sweep file with [output] `csv = ""`.
  const msg = "line 10: `csv` must be a non-empty string";
  assert.strictEqual(f.refusedNote("output.csv", msg), msg);
  assert.strictEqual(f.refusedNote("output.csvs", msg), null);
});

test("T1967: a refused Levels for change is that field's note", async () => {
  const f = await form();
  // `volar sweep --dry-run` on a sweep file with `hq_category = "D"`.
  const msg = "line 10: `hq_category` must be a MIL-F-8785C category: A, B, C, not `D`";
  assert.strictEqual(f.refusedNote("output.hq", msg), msg);
  assert.strictEqual(f.refusedNote("output.hqs", msg), null);
});

test("T1968: a refused model, mass or run change is that field's note", async () => {
  const f = await form();
  // `volar sweep --dry-run` on a sweep file with `mass = ""`.
  const msg = "line 3: `mass` must be a non-empty string";
  for (const id of [...FILE_IDS, "sweep.polars", "sweep.karman_tsien", "sweep.wave_drag"]) {
    assert.strictEqual(f.refusedNote(id, msg), msg, id);
  }
  assert.strictEqual(f.refusedNote("sweep.masses", msg), null);
});

test("T1969: the banner names the field of a refused change", async () => {
  const f = await form();
  const full = answer("full");
  const msg = "line 4: `case` must be a positive integer";
  assert.strictEqual(f.refusedBanner(full, "sweep.case", msg), `Run case: ${msg}`);
  const expr = f.fieldsOf(full).fields.find((g) => g.id === "derived.0.expr");
  assert.ok(expr !== undefined, "full.json has a derived value");
  const e = "line 20: `expr`: `c` at column 5 starts no number, parameter path or `(`";
  assert.strictEqual(f.refusedBanner(full, "derived.0.expr", e), `Derived 1 expression: ${e}`);
  // A field the form does not show: the message alone.
  assert.strictEqual(f.refusedBanner(full, "sweep.title", msg), msg);
});

test("T1970: each derived value's expression field carries its number", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: { derived: { path: string; expr: string; line: number }[] } };
  const two = {
    ...full,
    sweep: { ...full.sweep, derived: [...full.sweep.derived, { path: "Bref", expr: "alpha", line: 27 }] },
  };
  const labels = f
    .fieldsOf(two)
    .fields.filter((g) => g.id.startsWith("derived."))
    .map((g) => [g.id, g.label]);
  assert.deepStrictEqual(labels, [
    ["derived.0.path", "Derived 1"],
    ["derived.0.expr", "Derived 1 expression"],
    ["derived.1.path", "Derived 2"],
    ["derived.1.expr", "Derived 2 expression"],
  ]);
});

test("T1971: each parameter's fields carry its number", async () => {
  const f = await form();
  const full = answer("full");
  const labels = f
    .fieldsOf(full)
    .fields.filter((g) => g.id.startsWith("parameter."))
    .map((g) => [g.id, g.label]);
  const ids = labels.map(([id]) => id);
  assert.ok(ids.includes("parameter.1.path"), "full.json has two parameters");
  for (const [id, label] of labels) {
    const [, k, key] = id.split(".");
    const n = Number(k) + 1;
    const want = key === "path" ? `Parameter ${n}` : `Parameter ${n} ${key}`;
    assert.strictEqual(label, want, id);
  }
});

test("T1972: numbered fields keep a short visible caption", async () => {
  const f = await form();
  const shown = f
    .fieldsOf(answer("full"))
    .fields.filter((g) => /^(parameter\.0|derived\.0)\./.test(g.id))
    .map((g) => [g.id, g.caption ?? null, g.label]);
  const kind = shown.find(([id]) => id === "parameter.0.kind");
  assert.deepStrictEqual(kind, ["parameter.0.kind", "Values", "Parameter 1 kind"]);
  assert.deepStrictEqual(
    shown.find(([id]) => id === "parameter.0.path"),
    ["parameter.0.path", null, "Parameter 1"],
  );
  assert.deepStrictEqual(
    shown.find(([id]) => id === "derived.0.path"),
    ["derived.0.path", null, "Derived 1"],
  );
  assert.deepStrictEqual(
    shown.find(([id]) => id === "derived.0.expr"),
    ["derived.0.expr", "Expression", "Derived 1 expression"],
  );
  const keys = shown.filter(([id]) => /^parameter\.0\.(values|start|stop|count|step|bounds)$/.test(id as string));
  assert.ok(keys.length > 0);
  for (const [id, caption, label] of keys) {
    const key = (id as string).split(".")[2];
    assert.deepStrictEqual([caption, label], [key, `Parameter 1 ${key}`], id as string);
  }
});

test("T1973: the columns hint matches the lsp's mass file diagnostic", async () => {
  const f = await form();
  // crates/volar-lsp/src/sweep.rs: "mode column `X` needs a mass file (the system's mass and inertia)".
  const lsp = fs.readFileSync(path.join(ROOT, "..", "..", "crates", "volar-lsp", "src", "sweep.rs"), "utf8");
  const tail = "needs a mass file (the system's mass and inertia)";
  assert.ok(lsp.includes(`"mode column \`{}\` ${tail}"`));
  assert.ok(f.FIELD_HINTS.columns.endsWith(tail));
  // Its example is a real mode column.
  const aero = fs.readFileSync(path.join(ROOT, "..", "..", "crates", "volar-aero", "src", "sweep.rs"), "utf8");
  assert.ok(aero.includes('"short_period.zeta",'));
});

test("T1974: the derived fields' hints say what docs/sweep.md says", async () => {
  const f = await form();
  const docs = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "sweep.md"), "utf8").replace(/\s+/g, " ");
  assert.ok(docs.includes("`expr` holds numbers, the sweep's parameter paths"));
  assert.ok(docs.includes("`+ - * /`, unary minus and parentheses"));
  assert.ok(docs.includes("own CSV column after the parameters' (T1602)"));
  assert.strictEqual(
    f.fieldsOf(answer("full")).fields.find((g) => g.id === "derived.0.expr")?.hint,
    f.FIELD_HINTS.expr,
  );
});

test("T1975: the parameter path hint names what docs/sweep.md allows", async () => {
  const f = await form();
  assert.strictEqual(f.PARAMETER_PATH_HINT, HINT_T1975);
  const docs = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "sweep.md"), "utf8").replace(/\s+/g, " ");
  // The run-case names, in the order docs/sweep.md (RUN_CASE_NAMES) lists them.
  assert.ok(docs.includes("the names `alpha`, `beta` (degrees), `pb2V`, `qc2V`, `rb2V`, `Mach`, `CDo` and the"));
  assert.ok(docs.includes("the center of gravity `X_cg`, `Y_cg` and `Z_cg`"));
  assert.ok(docs.includes("a parameter that is not a run-case, control or design name but a model path"));
});

test("T1976: the values kind hint names each kind's keys", async () => {
  const f = await form();
  assert.strictEqual(f.KIND_HINT, HINT_T1976);
  const parts = f.KIND_HINT.split("; ");
  assert.strictEqual(parts.length, f.KINDS.length);
  parts.forEach((p, k) => {
    const kind = f.KINDS[k];
    assert.ok(p.startsWith(`${kind} (${f.KIND_KEYS[kind].join(", ")}): `), p);
  });
  // The meanings are docs/sweep.md's.
  const docs = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "sweep.md"), "utf8");
  assert.ok(docs.includes("# evenly spaced, both ends included"));
  assert.ok(docs.includes("# from start while not past stop"));
});

test("T1977: the run case hint gives way to the case note", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: { case: number | null } };
  const field = (a: unknown) => f.fieldsOf(a).fields.find((g) => g.id === "sweep.case");
  assert.strictEqual(field(full)?.hint, f.FIELD_HINTS.case);
  assert.strictEqual(field(full)?.note, undefined);
  // A case the run file lacks: the note, which the row shows in the hint's place.
  const cases = [
    { number: 1, title: "Cruise" },
    { number: 2, title: "Climb" },
  ];
  const missing = field({ ...full, cases, sweep: { ...full.sweep, case: 3 } });
  // T2342: the words of `volar sweep` and the text editor's diagnostic.
  assert.strictEqual(missing?.note, "run case 3: does not exist (2 read)");
  assert.strictEqual(field({ ...full, cases, sweep: { ...full.sweep, case: 2 } })?.note, undefined);
  const docs = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "sweep.md"), "utf8");
  assert.ok(docs.includes("case = 1                # optional run case, from 1"));
});

test("T3960: the load factor stands under the run case, with what the case lacks for it", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const ids = f.fieldsOf(full).fields.map((g) => g.id);
  assert.strictEqual(ids[ids.indexOf("sweep.case") + 1], "sweep.load_factor");
  const field = (a: unknown) => f.fieldsOf(a).fields.find((g) => g.id === "sweep.load_factor");
  assert.deepStrictEqual(field(full), {
    id: "sweep.load_factor",
    label: "Load factor",
    kind: "text",
    value: "",
    line: 0,
    hint: f.FIELD_HINTS.load_factor,
  });
  const pull = { ...full, sweep: { ...full.sweep, load_factor: 2.5 } };
  assert.deepStrictEqual([field(pull)?.value, field(pull)?.note], ["2.5", undefined]);
  const lacks = "`load_factor`: run case 1 of F has no velocity above zero";
  assert.deepStrictEqual([field({ ...pull, load_factor_error: lacks })?.note], [lacks]);
  // An older server sends neither key.
  const older = structuredClone(full) as unknown as { sweep: Record<string, unknown>; load_factor_error?: unknown };
  delete older.sweep.load_factor;
  delete older.load_factor_error;
  assert.deepStrictEqual([field(older)?.value, field(older)?.note], ["", undefined]);
});

test("T1978: an lhs sweep's samples and seed fields carry hints", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const lhs = { ...full, sweep: { ...full.sweep, sampling: { kind: "lhs", samples: 4, seed: "7" } } };
  const hints = f
    .fieldsOf(lhs)
    .fields.filter((g) => g.id === "sweep.samples" || g.id === "sweep.seed")
    .map((g) => [g.id, g.hint]);
  assert.deepStrictEqual(hints, [
    ["sweep.samples", "points of the Latin hypercube, at least 1"],
    ["sweep.seed", "the random seed: the same seed gives the same points on every system"],
  ]);
  // docs/sweep.md says the same.
  const docs = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "sweep.md"), "utf8").replace(/\s+/g, " ");
  assert.ok(docs.includes('samples = 20 # "lhs" only, at least 1'));
  assert.ok(docs.includes("so a seed gives the same points on every system"));
});

test("T1979: the CSV hint says what docs/sweep.md says", async () => {
  const f = await form();
  assert.strictEqual(f.FIELD_HINTS.csv, HINT_T1979);
  const docs = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "sweep.md"), "utf8").replace(/\s+/g, " ");
  assert.ok(
    docs.includes(
      "the CSV goes to `--output FILE`, else to the file's `csv` key (beside the sweep file), else to standard output",
    ),
  );
});

test("T1982: a field's hint is its input's tooltip, note or not", async () => {
  const f = await form();
  const full = answer("full") as Answer & { cases?: unknown; sweep: Record<string, unknown> };
  const cases = [{ number: 1, title: "Cruise" }];
  const fields = f.fieldsOf({ ...full, cases, sweep: { ...full.sweep, case: 4 } }).fields;
  const at = (id: string) => f.inputAttributes(fields.find((g) => g.id === id));
  // The run case has a note (case 4 is missing) and keeps its hint as the title.
  assert.ok(fields.find((g) => g.id === "sweep.case")?.note !== undefined);
  assert.deepStrictEqual(at("sweep.case"), { title: f.FIELD_HINTS.case });
  assert.deepStrictEqual(at("parameter.0.kind"), { "aria-label": "Parameter 1 kind", title: f.KIND_HINT });
  assert.deepStrictEqual(at("parameter.0.path"), { title: f.PARAMETER_PATH_HINT });
  // A field without a hint or caption: nothing.
  assert.deepStrictEqual(f.inputAttributes({ id: "x", label: "X", kind: "text", value: "", line: 0 }), {});
});

test("T1983: the Levels for hint names the levels docs/sweep.md gives", async () => {
  const f = await form();
  assert.strictEqual(f.FIELD_HINTS.hq_category, HINT_T1983);
  const docs = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "sweep.md"), "utf8").replace(/\s+/g, " ");
  assert.ok(docs.includes("written as 1, 2 or 3, and 4 for worse than Level 3"));
});

test("T1984: the summary shows sp_level values with their meaning, Copy the numbers", async () => {
  const f = await form();
  const column = (name: string, least: number, greatest: number) => ({
    name,
    least: [least, 2],
    greatest: [greatest, 5],
    ...(name === "sp_level" ? { level_counts: [1, 1, 1, 1] } : {}),
  });
  const reply = (least: number, greatest: number) => ({
    csv: "/w/out.csv",
    error: null,
    summary: { solved: 4, failed: 0, columns: [column("CL", 1, 4), column("sp_level", least, greatest)] },
  });
  const t = f.summaryOf(reply(1, 4));
  assert.deepStrictEqual(f.summaryCells(t), [
    ["CL", "1", "2", "4", "5", ""],
    [
      "sp_level",
      "1 (satisfactory)",
      "2",
      "4 (worse than Level 3)",
      "5",
      "1 at level 1, 1 at level 2, 1 at level 3, 1 worse",
    ],
  ]);
  assert.deepStrictEqual(f.summaryCells(f.summaryOf(reply(2, 3)))[1].slice(1, 4), [
    "2 (acceptable)",
    "2",
    "3 (controllable)",
  ]);
  // T2733: the Dutch roll's level reads the same way.
  for (const name of ["dutch_roll_level", "phugoid_level", "roll_level", "spiral_level", "roll_spiral_level"]) {
    const cells = f.summaryCells({ ...t, rows: [[name, "1", "2", "4", "5", ""]] });
    assert.deepStrictEqual(cells, [[name, "1 (satisfactory)", "2", "4 (worse than Level 3)", "5", ""]]);
  }
  // Copy (previewText of summaryOf) keeps the numbers.
  assert.ok(f.previewText(t).includes("sp_level\t1\t2\t4\t5"));
});

test("T1988: the form's level words are volar_aero::sweep::LEVEL_WORDS", async () => {
  const f = await form();
  const rust = fs.readFileSync(path.join(ROOT, "..", "..", "crates", "volar-aero", "src", "sweep.rs"), "utf8");
  const m = /pub const LEVEL_WORDS: \[&str; 4\] = \[([^\]]*)\];/.exec(rust);
  assert.ok(m !== null, "sweep.rs defines LEVEL_WORDS");
  const words = [...m[1].matchAll(/"([^"]*)"/g)].map((x) => x[1]);
  assert.deepStrictEqual(
    words,
    [1, 2, 3, 4].map((k) => f.LEVEL_WORDS[k]),
  );
});

test("T2209: a refused Mach value is the parameter's values note", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: { parameters: { line: number }[] } };
  assert.deepStrictEqual((full as unknown as { mach_warnings: unknown }).mach_warnings, []);
  const line = full.sweep.parameters[1].line;
  const msg =
    "Mach 1.2 is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs (point 2)";
  const fields = f.fieldsOf({ ...full, mach_warnings: [{ line, message: msg }] }).fields;
  assert.strictEqual(fields.find((g) => g.id === "parameter.1.kind")?.note, msg);
  assert.strictEqual(fields.find((g) => g.id === "parameter.0.kind")?.note, undefined);
  assert.strictEqual(f.fieldsOf(full).fields.find((g) => g.id === "parameter.1.kind")?.note, undefined);
});

test("T2365: a dropped trim is the parameter path's information, not (T2834) an error note", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: { parameters: { path: string }[] } };
  assert.deepStrictEqual((full as unknown as { dropped_trims: unknown }).dropped_trims, []);
  const name = full.sweep.parameters[0].path;
  const msg = `Run case 2 trims ${name}; at each point the sweep sets ${name} directly instead, so that trim is dropped.`;
  const fields = f.fieldsOf({ ...full, dropped_trims: [{ path: name, message: msg }] }).fields;
  assert.strictEqual(fields.find((g) => g.id === "parameter.0.path")?.info, msg);
  assert.ok(fields.every((g) => g.note === undefined));
  assert.strictEqual(fields.find((g) => g.id === "parameter.1.path")?.info, undefined);
  assert.strictEqual(fields.find((g) => g.id === "parameter.0.kind")?.info, undefined, "not on the values");
  assert.strictEqual(f.fieldsOf(full).fields.find((g) => g.id === "parameter.0.path")?.info, undefined);
});

test("T3397: the fast path's field says when the points are trimmed exactly", async () => {
  const f = await form();
  const full = answer("full") as Answer & { exact_points: string | null };
  assert.strictEqual(full.exact_points, null);
  const field = (a: unknown) => f.fieldsOf(a).fields.find((g) => g.id === "sweep.fast");
  assert.deepStrictEqual([field(full)?.info, field(full)?.hint], [undefined, f.FIELD_HINTS.fast]);
  const exact_points =
    "Run case 2 trims, so every point is trimmed exactly: only the sensitivities take the fast path here.";
  const trimmed = f.fieldsOf({ ...full, exact_points }).fields;
  assert.deepStrictEqual(
    trimmed.filter((g) => g.info !== undefined).map((g) => [g.id, g.info, g.note]),
    [["sweep.fast", exact_points, undefined]],
  );
});

// T1913: the Levels for field sets hq_category and hq_class together; with
// sp_level as a column and no levels, the field carries volar sweep's note.
test("T1913: the Levels for field", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  assert.deepStrictEqual(f.changeOf(full, "output.hq", "C,IV"), {
    change: { op: "setLevels", levels: ["C", "IV"] },
  });
  assert.deepStrictEqual(f.changeOf(full, "output.hq", " B , IIC "), {
    change: { op: "setLevels", levels: ["B", "IIC"] },
  });
  assert.deepStrictEqual(f.changeOf(full, "output.hq", ""), { change: { op: "setLevels", levels: null } });
  // T1918: the field suggests all 15 pairs, each one the field takes.
  assert.strictEqual(f.LEVEL_CHOICES.length, 15);
  assert.deepStrictEqual(f.LEVEL_CHOICES.slice(0, 6), ["A,I", "A,IIL", "A,IIC", "A,III", "A,IV", "B,I"]);
  for (const c of f.LEVEL_CHOICES) {
    assert.ok("change" in f.changeOf(full, "output.hq", c), c);
  }
  for (const bad of ["a,iil", "D,I", "A", "A,II-L"]) {
    assert.deepStrictEqual(f.changeOf(full, "output.hq", bad), {
      error: `Levels for: "${bad}" is not CAT,CLASS such as A,IIL (A, B or C; I, IIL, IIC, III or IV)`,
    });
  }
  const field = (a: unknown) => f.fieldsOf(a).fields.find((x) => x.id === "output.hq");
  assert.strictEqual(field(full)?.value, "A,IIL");
  assert.strictEqual(field(full)?.note, undefined);
  const columns = [
    { name: "CL", line: 28 },
    { name: "sp_level", line: 28 },
  ];
  // With the levels, sp_level needs no note.
  assert.strictEqual(field({ ...full, sweep: { ...full.sweep, columns } })?.note, undefined);
  const none = field({ ...full, sweep: { ...full.sweep, columns, hq: null } });
  assert.strictEqual(none?.value, "");
  assert.strictEqual(
    none?.note,
    'mode column `sp_level` needs [output] `hq_category` and `hq_class` (such as "A" and "IIL")',
  );
  // T2733: the Dutch roll's column alone needs them too.
  const roll = [{ name: "dutch_roll.phi_beta" }, { name: "dutch_roll_level" }];
  assert.strictEqual(
    field({ ...full, sweep: { ...full.sweep, columns: roll, hq: null } })?.note,
    'mode column `dutch_roll_level` needs [output] `hq_category` and `hq_class` (such as "A" and "IIL")',
  );
  // Without sp_level, no levels is fine.
  assert.strictEqual(field({ ...full, sweep: { ...full.sweep, hq: null } })?.note, undefined);
});

test("T1756: a mode column without a mass file gets volar sweep's note", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const note = (a: unknown) => f.fieldsOf(a).fields.find((x) => x.id === "output.columns")?.note;
  const modes = {
    ...full,
    sweep: {
      ...full.sweep,
      columns: [
        { name: "CL", line: 28 },
        { name: "dutch_roll.zeta", line: 28 },
        { name: "spiral.re", line: 28 },
      ],
    },
  };
  assert.strictEqual(note(modes), undefined, "full.json names a mass file");
  // T1758: the answer says no mass file reads (named or the companion).
  const noMass = { ...modes, uses: { mass: null, run: null } };
  // Without `uses` (an older server) nothing is claimed.
  assert.strictEqual(note({ ...modes, sweep: { ...modes.sweep, mass: null }, uses: undefined }), undefined);
  assert.strictEqual(note(noMass), "mode column `dutch_roll.zeta` needs a mass file (the system's mass and inertia)");
  assert.strictEqual(note({ ...full, uses: { mass: null, run: null } }), undefined);
  assert.strictEqual(note({ ...modes, uses: { mass: "/w/plane.mass", run: null } }), undefined);
});

test("T1758: a run case the run file does not have gets a note", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const note = (a: unknown) => f.fieldsOf(a).fields.find((x) => x.id === "sweep.case")?.note;
  const cases = [
    { number: 1, title: "direct" },
    { number: 2, title: "trimmed" },
  ];
  assert.strictEqual(note(full), undefined, "no cases known");
  assert.strictEqual(note({ ...full, cases }), undefined, "case 2 exists");
  assert.strictEqual(
    note({ ...full, cases, sweep: { ...full.sweep, case: 99 } }),
    "run case 99: does not exist (2 read)",
  );
  assert.strictEqual(note({ ...full, cases, sweep: { ...full.sweep, case: null } }), undefined, "case 1 by default");
  assert.deepStrictEqual(f.casesOf({ ...full, cases }), cases);
  assert.deepStrictEqual(f.casesOf(null), []);
});

const HINT_T1975 =
  "a run-case variable (alpha, beta, pb2V, qc2V, rb2V, Mach, CDo, X_cg, Y_cg, Z_cg), a control, a design variable, a trim target of the base run case (such as CL) or a model path";

const HINT_T1976 =
  "list (values): the values as listed; count (start, stop, count): evenly spaced, both ends included; " +
  "step (start, stop, step): from start while not past stop; bounds (start, stop): a range for lhs sampling";

const HINT_T1979 =
  "where volar sweep writes the CSV, beside the sweep file; empty: standard output unless --output names one";

const HINT_T3960 =
  "fly every point in a pull-up with the lift at this many times the weight, such as 2.5, wings level at the run case's speed, " +
  "as volar trim --load-factor; empty: the run case's own trim";

const HINT_T1983 =
  "MIL-F-8785C category and class for the level columns (sp_level, dutch_roll_level, phugoid_level, " +
  "roll_level, spiral_level, roll_spiral_level), such as A,IIL; they hold the mode's level 1, 2 or 3, and 4 for worse than Level 3";

test("T1757: the explained fields carry their hints", async () => {
  const f = await form();
  // T2764: without its lag axis, which the lag pairs can't go with.
  const full = answer("full") as Answer & { sweep: Record<string, object> };
  const mode_system = { ...full.sweep.mode_system, lag: null };
  const hints = f
    .fieldsOf({ ...full, sweep: { ...full.sweep, mode_system } })
    .fields.filter((x) => x.hint !== undefined)
    .map((x) => [x.id, x.hint]);
  assert.deepStrictEqual(hints, [
    // T1980: the files.
    ["sweep.model", "the .avl file, a name relative to the sweep file's folder"],
    ["sweep.mass", "the mass file, relative to the sweep file's folder; empty: the model's companion .mass file"],
    ["sweep.run", "the run file, relative to the sweep file's folder; empty: the model's companion .run file"],
    ["sweep.polars", POLARS_HINT],
    // T1977: the run case.
    ["sweep.case", "the base run case of the run file, from 1 (default 1)"],
    ["sweep.load_factor", HINT_T3960],
    [
      "sweep.sampling",
      "factorial: every combination; zip: the k-th values together; lhs: a Latin hypercube of samples points",
    ],
    // T1978: full.json is an lhs sweep.
    ["sweep.samples", "points of the Latin hypercube, at least 1"],
    ["sweep.seed", "the random seed: the same seed gives the same points on every system"],
    // T1975: each parameter's path.
    ["parameter.0.path", HINT_T1975],
    ["parameter.0.kind", HINT_T1976],
    ["parameter.1.path", HINT_T1975],
    ["parameter.1.kind", HINT_T1976],
    // T1974: the derived value's fields.
    [
      "derived.0.path",
      "a model path set at each point from the expression (its CSV column comes after the parameters')",
    ],
    ["derived.0.expr", "numbers, the sweep's parameter paths, + - * /, unary minus and parentheses"],
    // T1973: the columns field names the mode columns' mass file.
    ["output.columns", "a mode column (such as short_period.zeta) needs a mass file (the system's mass and inertia)"],
    ["output.sensitivities", "model paths: adds a d(COLUMN)/d(PATH) column per path and output column"],
    // T2608: their steps and tolerance.
    [
      "output.sensitivity_steps",
      "one step per path, in the paths' order and units; empty: 0.0001 times the value, at least 0.0001",
    ],
    [
      "output.sensitivity_tol",
      "halve the steps until every error bound is within this fraction of its output, such as 1e-5; adds an error(PATH) column per path; empty: one step, no bounds",
    ],
    ["output.hq", HINT_T1983],
    // T2597: the mode columns' options.
    [
      "output.approximate",
      "the mode columns by Etkin's approximate expressions, as volar modes --approximate (default no)",
    ],
    [
      "output.rate_terms",
      "the alpha-dot and beta-dot terms in the mode columns' system, as volar modes --rate-terms (default no)",
    ],
    ["output.lag", "how the rate terms take the wake lag: x, along the x axis (the default), or along the freestream"],
    [
      "output.lag_pairs",
      "the surfaces that lag, as upstream:downstream names such as Wing:Stab, Wing:Fin; empty: every surface behind one of another COMPONENT",
    ],
    [
      "output.kappa",
      "Korn's technology factor for the past_mcr column: 0.87 (the default) for a conventional section, 0.95 for a supercritical one; a larger factor raises every strip's critical Mach number",
    ],
    // T1979: the CSV file.
    ["output.csv", HINT_T1979],
    // T1930: with the point count of the answer.
    ["sweep.max_points", "refuse the sweep when it has more points than this (the sweep has 5 points)"],
    ["sweep.fast", "reuse one setup for every state: totals equal a fresh solve to round-off, much faster"],
  ]);
  // Every hint's key is a documented sweep file key.
  const docs = fs.readFileSync(path.join(ROOT, "..", "..", "docs", "sweep.md"), "utf8");
  for (const key of Object.keys(f.FIELD_HINTS)) {
    assert.ok(docs.includes(`${key} = `) || docs.includes(`\`${key}\``), key);
  }
});

test("T1759: an empty mass or run key shows the companion file", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const shown = (a: unknown) =>
    f
      .fieldsOf(a)
      .fields.filter((x) => x.placeholder !== undefined)
      .map((x) => [x.id, x.placeholder]);
  // No path: nothing known.
  assert.deepStrictEqual(shown({ ...full, sweep: { ...full.sweep, mass: null, run: null } }), []);
  const empty = { ...full, sweep: { ...full.sweep, mass: null, run: null } };
  assert.deepStrictEqual(shown({ ...empty, uses: { mass: null, run: "/w/models/sub.run" } }), [
    ["sweep.mass", "none: no .mass file beside the model"],
    ["sweep.run", "sub.run beside the model"],
  ]);
  assert.deepStrictEqual(shown({ ...empty, uses: { mass: "C:\\w\\sub.mass", run: null } }), [
    ["sweep.mass", "sub.mass beside the model"],
    ["sweep.run", "none: no .run file beside the model"],
  ]);
  // A named key needs no placeholder.
  assert.deepStrictEqual(shown({ ...full, uses: { mass: "/w/plane.mass", run: null } }), []);
});

test("T1760: Open on an empty mass or run key opens the companion", async () => {
  const f = await form();
  const full = answer("full");
  const uses = { ...full, uses: { mass: null, run: "/w/sub.run" } };
  assert.strictEqual(f.openTarget(uses, "run", ""), "/w/sub.run");
  assert.strictEqual(f.openTarget(uses, "run", "other.run"), "other.run");
  assert.strictEqual(f.openTarget(uses, "mass", " "), null);
  assert.strictEqual(f.openTarget(uses, "model", ""), null);
  assert.strictEqual(f.openTarget(full, "run", ""), null, "files unknown");
});

test("T1761: the form's title line", async () => {
  const f = await form();
  const full = answer("full");
  assert.strictEqual(f.titleOf("t.sweep.toml", full), "t.sweep.toml: sweeps plane.avl, run case 2");
  const cases = [
    { number: 1, title: "direct" },
    { number: 2, title: "trimmed" },
  ];
  assert.strictEqual(
    f.titleOf("t.sweep.toml", { ...full, cases }),
    "t.sweep.toml: sweeps plane.avl, run case 2 (trimmed)",
  );
  // T2347: a case that trims names what it drives; one that doesn't, nothing.
  const trims = [
    { number: 1, title: "direct", trim: [] },
    { number: 2, title: "trimmed", trim: ["alpha", "elevator"] },
  ];
  assert.strictEqual(
    f.titleOf("t.sweep.toml", { ...full, cases: trims }),
    "t.sweep.toml: sweeps plane.avl, run case 2 (trimmed; trims alpha, elevator)",
  );
  assert.strictEqual(
    f.titleOf("t.sweep.toml", {
      ...full,
      cases: trims,
      sweep: { ...(full as { sweep: Record<string, unknown> }).sweep, case: 1 },
    }),
    "t.sweep.toml: sweeps plane.avl, run case 1 (direct)",
  );
  assert.strictEqual(f.titleOf("k.sweep.toml", answer("kinds")), "k.sweep.toml: sweeps m.avl, run case 1");
  assert.strictEqual(f.titleOf("e.sweep.toml", answer("error")), "e.sweep.toml");
});

test("T1762: the starter sweep file and its free name", () => {
  assert.strictEqual(
    starterSweep("vanilla.avl", "vanilla.csv"),
    fs.readFileSync(path.join(SNAPS, "starter.sweep.toml"), "utf8").replace(/\r\n/g, "\n"),
  );
  assert.ok(starterSweep('my "plane".avl', "a.csv").includes('model = "my \\"plane\\".avl"'));
  const taken = new Set(["vanilla.sweep.toml", "vanilla-2.sweep.toml"]);
  assert.strictEqual(
    freeSweepName("vanilla", (n) => taken.has(n)),
    "vanilla-3.sweep.toml",
  );
  assert.strictEqual(
    freeSweepName("b737", (n) => taken.has(n)),
    "b737.sweep.toml",
  );
  const cmd = PKG.contributes.commands.find((c: { command: string }) => c.command === "volar.newSweepFile");
  assert.deepStrictEqual(cmd, { command: "volar.newSweepFile", title: "VOLAR: New Sweep File", icon: "$(new-file)" });
});

test("T1770, T3112: the line under the model files names what the sweep reads", async () => {
  const f = await form();
  const full = answer("full");
  assert.strictEqual(f.readsLine(full), null, "files unknown without a path");
  assert.strictEqual(
    f.readsLine({ ...full, uses: { mass: "/w/plane.mass", run: null } }),
    "Reads model plane.avl, mass plane.mass, run none",
  );
  assert.strictEqual(
    f.readsLine({ ...full, uses: { mass: null, run: "C:\\w\\plane.run" } }),
    "Reads model plane.avl, mass none, run plane.run",
  );
  assert.strictEqual(f.readsLine(answer("error")), null);
  // T3105: with the rest that the sweep uses; null for a sweep the check refuses.
  const lines = ["model plane.avl, mass none, run plane.run, run case 2", "polars plane.polars, Karman-Tsien"];
  const used = { ...full, uses: { mass: null, run: "/w/plane.run" }, used_lines: lines };
  assert.strictEqual(
    f.readsLine(used),
    "Reads model plane.avl, mass none, run plane.run, run case 2; polars plane.polars, Karman-Tsien",
  );
  assert.strictEqual(f.readsLine({ ...used, used_lines: null }), "Reads model plane.avl, mass none, run plane.run");
  // A companion taken without being named shows in its empty field as well.
  const field = f
    .fieldsOf({ ...used, sweep: { ...(full.sweep as object), run: null } })
    .fields.find((x) => x.id === "sweep.run");
  assert.strictEqual(field?.placeholder, "plane.run beside the model");
});

test("T1771: the summary table of the CSV the sweep wrote", async () => {
  const f = await form();
  // What `volar sweep --summary CSV --json` prints for tests/data/sweepfile
  // (docs/cli-json.md), plus a column without values.
  const summary = {
    solved: 6,
    failed: 0,
    columns: [
      { name: "CL", least: [-0.01666664145605879, 1], greatest: [0.15104171188076249, 5] },
      { name: "Cn", least: [-0.029084029246949833, 4], greatest: [4.0517771151562166e-19, 5] },
      { name: "CYb", least: null, greatest: null },
    ],
  };
  assert.deepStrictEqual(f.summaryOf({ csv: "C:\\w\\out.csv", summary, error: null }), {
    caption: "out.csv: 6 solved, 0 failed",
    header: ["Column", "Least", "Row", "Greatest", "Row"],
    rows: [
      ["CL", "-0.01666664145605879", "1", "0.15104171188076249", "5"],
      ["Cn", "-0.029084029246949833", "4", "4.0517771151562166e-19", "5"],
      ["CYb", "", "", "", ""],
    ],
  });
  // T1899: a "NaN rows" column once any column counts missing rows.
  const withNan = {
    ...summary,
    columns: [summary.columns[0], { name: "spiral.re", least: [-0.1, 2], greatest: [-0.1, 2], missing: 2 }],
  };
  assert.deepStrictEqual(f.summaryOf({ csv: "/w/out.csv", summary: withNan, error: null }), {
    caption: "out.csv: 6 solved, 0 failed",
    header: ["Column", "Least", "Row", "Greatest", "Row", "NaN rows"],
    rows: [
      ["CL", "-0.01666664145605879", "1", "0.15104171188076249", "5", ""],
      ["spiral.re", "-0.1", "2", "-0.1", "2", "2"],
    ],
  });
  // T1919: a "Levels" column once an sp_level column has level counts, as
  // the CLI's text summary writes them (crates/volar-cli/tests/sweep_cmd.rs).
  const withLevels = {
    ...summary,
    columns: [
      summary.columns[0],
      { name: "sp_level", least: [1, 1], greatest: [4, 4], missing: 1, level_counts: [2, 0, 0, 1] },
    ],
  };
  assert.deepStrictEqual(f.summaryOf({ csv: "/w/out.csv", summary: withLevels, error: null }), {
    caption: "out.csv: 6 solved, 0 failed",
    header: ["Column", "Least", "Row", "Greatest", "Row", "NaN rows", "Levels"],
    rows: [
      ["CL", "-0.01666664145605879", "1", "0.15104171188076249", "5", "", ""],
      ["sp_level", "1", "1", "4", "4", "1", "2 at level 1, 1 worse"],
    ],
  });
  assert.strictEqual(f.levelCounts([0, 3, 1, 0]), "3 at level 2, 1 at level 3");
  assert.strictEqual(f.levelCounts([0, 0, 0, 0]), "");
  assert.strictEqual(f.levelCounts(undefined), "");
  assert.deepStrictEqual(
    f.summaryOf({ csv: "/w/out.csv", summary: null, error: "out.csv is not written yet: run the sweep" }),
    {
      caption: "No summary: out.csv is not written yet: run the sweep",
      header: [],
      rows: [],
    },
  );
  assert.deepStrictEqual(f.summaryOf(null), {
    caption: "No summary: the language server did not answer.",
    header: [],
    rows: [],
  });
  // The button asks only when the file names a CSV.
  const full = answer("full") as Answer & { sweep: { csv: string } };
  assert.deepStrictEqual(f.summaryState(full), {
    disabled: false,
    title: `Summarise ${full.sweep.csv}, the CSV the sweep writes`,
  });
  const none = { disabled: true, title: "Add a CSV file (csv) to summarise the sweep's results" };
  assert.deepStrictEqual(f.summaryState({ ...full, sweep: { ...full.sweep, csv: null } }), none);
  assert.deepStrictEqual(f.summaryState(answer("error")), none);
});

test("T1772: the summary watches the csv file the answer names", () => {
  assert.deepStrictEqual(summaryWatch({ csv: "/w/runs/out.csv", summary: null, error: "x" }, false), {
    folder: "/w/runs",
    file: "out.csv",
  });
  assert.deepStrictEqual(summaryWatch({ csv: "C:\\w\\runs\\out.csv", summary: null, error: null }, true), {
    folder: "C:\\w\\runs",
    file: "out.csv",
  });
  assert.strictEqual(
    summaryWatch(
      { csv: null, summary: null, error: "the sweep file has no csv key: name a CSV file under Output" },
      false,
    ),
    undefined,
  );
  // A "/" path joined with "\\" (the server on Windows): one separator.
  assert.deepStrictEqual(summaryWatch({ csv: "c:/w/runs\\out.csv", summary: null, error: null }, true), {
    folder: "c:\\w\\runs",
    file: "out.csv",
  });
  assert.strictEqual(summaryWatch(null, false), undefined);
  assert.strictEqual(summaryWatch({ csv: "" }, false), undefined);
});

test("T1773: the summary copies as tab-separated text", async () => {
  const f = await form();
  const summary = {
    solved: 5,
    failed: 1,
    columns: [
      { name: "CL", least: [-0.5, 2], greatest: [1.25, 6] },
      { name: "Cm", least: null, greatest: null },
    ],
  };
  assert.strictEqual(
    f.previewText(f.summaryOf({ csv: "/w/out.csv", summary, error: null })),
    "Column\tLeast\tRow\tGreatest\tRow\nCL\t-0.5\t2\t1.25\t6\nCm\t\t\t\t\n",
  );
  assert.strictEqual(f.previewText(f.summaryOf({ csv: null, summary: null, error: "no csv" })), "");
});

test("T1774: Open CSV opens the written file", async () => {
  const f = await form();
  const summary = { solved: 1, failed: 0, columns: [] };
  assert.strictEqual(f.summaryCsv({ csv: "/w/out.csv", summary, error: null }), "/w/out.csv");
  assert.strictEqual(
    f.summaryCsv({ csv: "/w/out.csv", summary: null, error: "volar sweep: /w/out.csv: not a sweep CSV" }),
    "/w/out.csv",
    "a file the program refuses still opens",
  );
  assert.strictEqual(
    f.summaryCsv({ csv: "/w/out.csv", summary: null, error: "out.csv is not written yet: run the sweep" }),
    null,
  );
  assert.strictEqual(
    f.summaryCsv({ csv: null, summary: null, error: "the sweep file has no csv key: name a CSV file under Output" }),
    null,
  );
  assert.strictEqual(f.summaryCsv(null), null);
});

test("T1775: the summary names the failed rows", async () => {
  const f = await form();
  const caption = (failed_rows: number[]) =>
    f.summaryOf({
      csv: "out.csv",
      summary: { solved: 1, failed: failed_rows.length, failed_rows, columns: [] },
      error: null,
    }).caption;
  assert.strictEqual(caption([]), "out.csv: 1 solved, 0 failed");
  assert.strictEqual(caption([3]), "out.csv: 1 solved, 1 failed (row 3)");
  assert.strictEqual(caption([2, 4]), "out.csv: 1 solved, 2 failed (rows 2, 4)");
  assert.strictEqual(
    caption([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]),
    "out.csv: 1 solved, 12 failed (rows 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more)",
  );
});

test("T1786: the failed points of a CSV and the sweep file that reruns them", async () => {
  const csv =
    "alpha,WING.section2.chord,CL,Cm,error\r\n" +
    "-2,0.5,0.1,0.01,\r\n" +
    "1.25,0.6125,,,Cannot trim.  Alpha too large, see the run file\r\n" +
    "4,0.7,0.3,0.02,\r\n" +
    "7.5,0.55,,,singular\r\n";
  assert.deepStrictEqual(failedPoints(csv, 2), [
    [1.25, 0.6125],
    [7.5, 0.55],
  ]);
  assert.deepStrictEqual(failedPoints(csv.replace(/\r\n/g, "\n"), 2), failedPoints(csv, 2));
  assert.deepStrictEqual(failedPoints("alpha,CL,error\n0,0.1,\n", 1), []);
  assert.strictEqual(failedPoints("alpha,CL\n", 1), "not a sweep CSV of this sweep file");
  assert.strictEqual(failedPoints("alpha,CL,error\n0,0.1\n", 1), "line 2 of the CSV does not fit its header");
  assert.strictEqual(
    failedPoints("alpha,CL,error\nx,,bad\n", 1),
    "line 2 of the CSV: a parameter value is not a number",
  );
  // The full form (every key): its rerun file, which the language server's
  // test parses (crates/volar-lsp/tests/sweep/rerun.sweep.toml).
  const full = answer("full") as unknown as { sweep: Parameters<typeof rerunSweepText>[0] };
  const points = failedPoints(csv, 2);
  assert.ok(Array.isArray(points));
  assert.strictEqual(
    rerunSweepText(full.sweep, points, "plane.sweep.toml"),
    fs.readFileSync(path.join(SNAPS, "rerun.sweep.toml"), "utf8").replace(/\r\n/g, "\n"),
  );
  // T2764: with lag pairs, which the parser takes without a lag axis.
  const lagged = { approximate: null, rate_terms: true, lag: null, lag_pairs: ["Wing:Stab", 'Main "wing":Fin'] };
  assert.ok(
    rerunSweepText({ ...full.sweep, mode_system: lagged }, points, "plane.sweep.toml").includes(
      '\nrate_terms = true\nlag_pairs = ["Wing:Stab", "Main \\"wing\\":Fin"]\nkappa = 0.95\n',
    ),
  );
  // T2992: with the section polars that shape every point.
  const withPolars = (karman_tsien: boolean, wave_drag: number | null, extend_polars?: boolean) =>
    rerunSweepText(
      { ...full.sweep, polars: { file: "p/w.polars", karman_tsien, wave_drag, extend_polars } },
      points,
      "plane.sweep.toml",
    );
  assert.ok(
    withPolars(true, 0.95).includes('\nfast = true\npolars = "p/w.polars"\nkarman_tsien = true\nwave_drag = 0.95\n\n['),
  );
  assert.ok(withPolars(false, null).includes('\nfast = true\npolars = "p/w.polars"\n\n['));
  assert.ok(withPolars(false, null, true).includes('\npolars = "p/w.polars"\nextend_polars = true\n\n['));
  // T3960: the failed points fly again in the same pull-up.
  assert.ok(
    rerunSweepText({ ...full.sweep, load_factor: 2.5 }, points, "plane.sweep.toml").includes(
      "\ncase = 2\nload_factor = 2.5\n",
    ),
  );
  // T1800: Copy as parameters copies the same tables.
  assert.ok(rerunSweepText(full.sweep, points, "plane.sweep.toml").includes(parameterBlocks(full.sweep, points)));
  // Without the optional keys.
  assert.strictEqual(
    rerunSweepText(
      {
        model: "a.avl",
        mass: null,
        run: null,
        case: null,
        max_points: null,
        fast: null,
        parameters: [{ path: "alpha" }],
        derived: [],
        columns: [],
        sensitivities: [],
        csv: null,
      },
      [[3], [1e-7]],
      "s.toml",
    ),
    '# The failed points of s.toml, to run again (VOLAR: Rerun failed).\n[sweep]\nmodel = "a.avl"\nsampling = "zip"\n\n[[parameter]]\npath = "alpha"\nvalues = [3, 1e-7]\n',
  );
});

test("T1788: Rerun failed offers completing the CSV or a new sweep file", () => {
  assert.deepStrictEqual(RERUN_CHOICES, [
    {
      id: "csv",
      label: "Complete the CSV",
      detail: "Solve the failed points again and replace their rows in the CSV (volar sweep --rerun-failed)",
    },
    {
      id: "file",
      label: "New sweep file of the failed points",
      detail: "Write STEM-failed.sweep.toml with only those points and open it",
    },
  ]);
});

test("T1791: the notification after Complete the CSV", () => {
  assert.strictEqual(
    rerunNotice({ before: 2, after: 0 }),
    "VOLAR: 2 failed points run again: 2 solved, 0 still failed",
  );
  assert.strictEqual(rerunNotice({ before: 1, after: 1 }), "VOLAR: 1 failed point run again: 0 solved, 1 still failed");
  assert.strictEqual(rerunNotice({ before: null, after: null }), undefined);
  assert.strictEqual(rerunNotice(null), undefined);
  // T1794: the rows that still fail.
  assert.strictEqual(
    rerunNotice({ before: 2, after: 1, stillFailed: [6] }),
    "VOLAR: 2 failed points run again: 1 solved, 1 still failed (row 6)",
  );
  assert.strictEqual(
    rerunNotice({ before: 12, after: 12, stillFailed: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] }),
    "VOLAR: 12 failed points run again: 0 solved, 12 still failed (rows 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more)",
  );
  assert.strictEqual(
    rerunNotice({ before: 2, after: 0, stillFailed: [] }),
    "VOLAR: 2 failed points run again: 2 solved, 0 still failed",
  );
  assert.strictEqual(
    rerunNotice({ before: 1, after: 1, stillFailed: null }),
    "VOLAR: 1 failed point run again: 0 solved, 1 still failed",
  );
});

test("T1795: a failed row's line in the CSV", () => {
  const csv = "alpha,CL\n0,0.1\n1,\n2,0.3\n";
  assert.deepStrictEqual(csvRowRange(csv, 1), { line: 1, end: 5 });
  assert.deepStrictEqual(csvRowRange(csv, 2), { line: 2, end: 2 });
  assert.deepStrictEqual(csvRowRange(csv, 3), { line: 3, end: 5 });
  assert.strictEqual(csvRowRange(csv, 4), undefined);
  assert.strictEqual(csvRowRange(csv, 0), undefined);
  assert.strictEqual(csvRowRange(csv, 1.5), undefined);
  // CRLF: the selection ends before the \r.
  assert.deepStrictEqual(csvRowRange("a,b\r\n1,2\r\n", 1), { line: 1, end: 3 });
  // No final line end.
  assert.deepStrictEqual(csvRowRange("a,b\n1,2", 1), { line: 1, end: 3 });
  assert.strictEqual(csvRowRange("a,b\n1,2", 2), undefined);
});

test("T1796: the caption's failed row numbers", async () => {
  const f = await form();
  const reply = (failed_rows: number[], csv: string | null = "/w/out.csv") => ({
    csv,
    summary: { solved: 1, failed: failed_rows.length, failed_rows, columns: [] },
    error: null,
  });
  assert.deepStrictEqual(f.captionLinks(reply([2, 4])), {
    before: "out.csv: 1 solved, 2 failed (rows ",
    rows: [2, 4],
    after: ")",
  });
  assert.deepStrictEqual(f.captionLinks(reply([3])), {
    before: "out.csv: 1 solved, 1 failed (row ",
    rows: [3],
    after: ")",
  });
  const many = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
  const l = f.captionLinks(reply(many));
  assert.deepStrictEqual(l?.rows, many.slice(0, 10));
  assert.strictEqual(l?.after, " and 2 more)");
  // The parts make the caption.
  for (const rows of [[3], [2, 4], many]) {
    const p = f.captionLinks(reply(rows));
    assert.strictEqual(p && p.before + p.rows.join(", ") + p.after, f.summaryOf(reply(rows)).caption);
  }
  assert.strictEqual(f.captionLinks(reply([])), null);
  assert.strictEqual(f.captionLinks(reply([2], null)), null);
  assert.strictEqual(f.captionLinks(null), null);
});

test("T1799: the failed lines as volar sweep --summary --failed prints them", () => {
  // The inputs and outputs of crates/volar-cli/tests/sweep_cmd.rs failed_prints_the_failed_lines.
  const csv = 'alpha,CL,error\r\n0,0.5,\r\n1,,singular\r\n2,0.7,\r\n3,,no "trim"\r\n';
  assert.strictEqual(failedLinesText(csv, [2, 4]), 'alpha,CL,error\r\n1,,singular\r\n3,,no "trim"\r\n');
  assert.strictEqual(failedLinesText("alpha,CL,error\n0,0.5,", []), "alpha,CL,error\n");
  // A last line without its line end stays so; rows past the end add nothing.
  assert.strictEqual(failedLinesText("a,error\n1,x", [1, 5, 0]), "a,error\n1,x");
  assert.strictEqual(failedLinesText("", [1]), "");
});

test("T1800: the failed points as [[parameter]] tables", () => {
  const sweep = { parameters: [{ path: "alpha" }, { path: "WING.section2.chord" }] };
  const points = [
    [1, 0.55],
    [-2.5, 0.6],
  ];
  const blocks = parameterBlocks(sweep, points);
  assert.strictEqual(
    blocks,
    '[[parameter]]\npath = "alpha"\nvalues = [1, -2.5]\n\n[[parameter]]\npath = "WING.section2.chord"\nvalues = [0.55, 0.6]\n',
  );
  assert.strictEqual(parameterBlocks({ parameters: [] }, points), "");
});

test("T1801: pasted [[parameter]] tables", () => {
  const sweep = { parameters: [{ path: "alpha" }, { path: "WING.section2.chord" }] };
  const copied = parameterBlocks(sweep, [
    [1, 0.55],
    [-2.5, 0.6],
  ]);
  // What Copy as parameters copies reads back.
  assert.deepStrictEqual(parseParameterBlocks(copied), [
    { path: "alpha", values: { kind: "list", values: [1, -2.5] } },
    { path: "WING.section2.chord", values: { kind: "list", values: [0.55, 0.6] } },
  ]);
  assert.deepStrictEqual(
    parseParameterBlocks(copied.replace(/\n/g, "\r\n") + "# done\n"),
    parseParameterBlocks(copied),
  );
  assert.strictEqual(parseParameterBlocks("alpha = 1"), "the clipboard holds no [[parameter]] tables");
  assert.strictEqual(parseParameterBlocks("[sweep]\n" + copied), "the clipboard holds more than [[parameter]] tables");
  assert.strictEqual(
    parseParameterBlocks('[[parameter]]\npath = "alpha"\nstart = 0'),
    "parameter 1: only path and values can be pasted, not start",
  );
  assert.strictEqual(parseParameterBlocks('[[parameter]]\npath = "alpha"'), "parameter 1 needs path and values");
  assert.strictEqual(
    parseParameterBlocks('[[parameter]]\npath = "alpha"\nvalues = [1, x]'),
    "parameter 1: values is not a list of numbers",
  );
  assert.strictEqual(
    parseParameterBlocks("[[parameter]]\npath = alpha\nvalues = [1]"),
    "parameter 1: path is not a string",
  );
  assert.strictEqual(parseParameterBlocks("[[parameter]]\nwhat"), 'parameter 1: "what" is not a key = value line');
});

test("T2834: a new sweep file's CSV has its name", () => {
  assert.strictEqual(sweepCsvName("vanilla.sweep.toml"), "vanilla.csv");
  assert.strictEqual(sweepCsvName("b737-2.sweep.toml"), "b737-2.csv");
  assert.strictEqual(sweepCsvName("a.b.sweep.toml"), "a.b.csv");
  assert.strictEqual(sweepCsvName("plain.toml"), "plain.csv");
});

test("T2592: New Sweep File's trimmed drag polar", () => {
  assert.strictEqual(
    polarSweep("plane.avl", 1, "plane.csv"),
    fs.readFileSync(path.join(SNAPS, "polar.sweep.toml"), "utf8").replace(/\r\n/g, "\n"),
  );
  const named = polarSweep('my "plane".avl', 3, 'my "plane".csv');
  assert.ok(named.includes('model = "my \\"plane\\".avl"\ncase = 3\n'), named);
  assert.ok(named.endsWith('\ncsv = "my \\"plane\\".csv"\n'), named);
  // Below its comment, the recipe's own table (docs/cli-recipes.md).
  const body = (t: string) => t.slice(t.indexOf("[sweep]"));
  const recipe = fs.readFileSync(
    path.join(SNAPS, "..", "..", "..", "..", "tests", "data", "recipes", "trimmed-polar.toml"),
    "utf8",
  );
  // T2834: and the CSV the editor's results come from (the recipe names it on the command line).
  assert.strictEqual(
    body(polarSweep("plane.avl", 1, "plane.csv")),
    `${body(recipe.replace(/\r\n/g, "\n"))}csv = "plane.csv"\n`,
  );
  // Offered for the first case that trims alpha to CL, and only then.
  const c = (number: number, ...constraints: { variable: string; constraint: string }[]) => ({ number, constraints });
  const cl = { variable: "alpha", constraint: "CL" };
  const cm = { variable: "elevator", constraint: "Cm" };
  assert.strictEqual(polarCase([c(1, cm), c(2, cm, cl), c(3, cl)]), 2);
  assert.strictEqual(polarCase([c(1, cm), c(2, { variable: "beta", constraint: "CL" })]), undefined);
  assert.strictEqual(polarCase([{ number: 1 }, c(2, { variable: "alpha", constraint: "Cm" })]), undefined);
  assert.strictEqual(polarCase([]), undefined);
  assert.deepStrictEqual(
    sweepKinds(2).map((k) => k.id),
    ["alpha", "polar"],
  );
  assert.ok(sweepKinds(2)[1].detail.startsWith("Run case 2 trimmed at ten lift coefficients"));
});

test("T2608: the sensitivities' steps and tolerance fields", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const set = (key: string, value: unknown) => ({ change: { op: "set", table: "output", key, value } });
  assert.deepStrictEqual(
    f.changeOf(full, "output.sensitivity_steps", " 0.5, 1e-3 "),
    set("sensitivity_steps", [0.5, 1e-3]),
  );
  assert.deepStrictEqual(f.changeOf(full, "output.sensitivity_steps", ""), set("sensitivity_steps", null));
  assert.deepStrictEqual(f.changeOf(full, "output.sensitivity_tol", "1e-6"), set("sensitivity_tol", 1e-6));
  assert.deepStrictEqual(f.changeOf(full, "output.sensitivity_tol", " "), set("sensitivity_tol", null));
  assert.deepStrictEqual(f.changeOf(full, "output.sensitivity_steps", "0.5 x"), {
    error: 'Sensitivity steps: "x" is not a number',
  });
  assert.deepStrictEqual(f.changeOf(full, "output.sensitivity_tol", "1 2"), {
    error: 'Sensitivity tolerance: "1 2" is not a number',
  });
  // The server's refusal is that field's note.
  const msg = "line 10: `sensitivity_steps` has 1 step for 2 sensitivity paths";
  assert.strictEqual(f.refusedNote("output.sensitivity_steps", msg), msg);
  assert.strictEqual(f.refusedNote("output.sensitivity_tol", msg), msg);
  assert.strictEqual(f.refusedNote("output.sensitivity_", msg), null);
  // Only with sensitivities; empty from a file (or an older server) without them.
  const ids = (sweep: Record<string, unknown>) =>
    f
      .fieldsOf({ ...full, sweep })
      .fields.filter((x) => x.id.startsWith("output.sensitivity_"))
      .map((x) => [x.id, x.value, x.caption]);
  assert.deepStrictEqual(ids({ ...full.sweep, sensitivities: [] }), []);
  const empty = [
    ["output.sensitivity_steps", "", "Steps"],
    ["output.sensitivity_tol", "", "Tolerance"],
  ];
  assert.deepStrictEqual(ids({ ...full.sweep, sensitivity_steps: [], sensitivity_tol: null }), empty);
  assert.deepStrictEqual(ids({ ...full.sweep, sensitivity_steps: undefined, sensitivity_tol: undefined }), empty);
});

test("T2687: the technology factor goes with the past_mcr column", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const set = (value: unknown) => ({ change: { op: "set", table: "output", key: "kappa", value } });
  assert.deepStrictEqual(f.changeOf(full, "output.kappa", " 0.9 "), set(0.9));
  assert.deepStrictEqual(f.changeOf(full, "output.kappa", " "), set(null));
  assert.deepStrictEqual(f.changeOf(full, "output.kappa", "high"), {
    error: 'Technology factor: "high" is not a number',
  });
  // The server's refusal is that field's note.
  const msg = "line 10: `kappa` must be positive, not -1";
  assert.strictEqual(f.refusedNote("output.kappa", msg), msg);
  const field = (columns: string[], kappa: number | null | undefined) =>
    f
      .fieldsOf({ ...full, sweep: { ...full.sweep, columns: columns.map((name) => ({ name, line: 28 })), kappa } })
      .fields.filter((x) => x.id === "output.kappa")
      .map((x) => [x.label, x.value, x.placeholder]);
  assert.deepStrictEqual(field(["CL"], null), []);
  assert.deepStrictEqual(field(["CL"], undefined), [], "an older server");
  assert.deepStrictEqual(field(["CL", "past_mcr"], null), [["Technology factor", "", "0.87"]]);
  assert.deepStrictEqual(field(["past_mcr"], 0.95), [["Technology factor", "0.95", undefined]]);
  // A factor the file holds shows without the column too, so it can be removed.
  assert.deepStrictEqual(field(["CL"], 0.95), [["Technology factor", "0.95", undefined]]);
});

test("T2597: the mode columns' options go with a mode column", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; columns: string[] };
  type Options = Record<string, boolean | string | string[] | null> | null | undefined;
  const at = (columns: string[], mode_system: Options) => ({
    ...full,
    sweep: { ...full.sweep, columns: columns.map((name) => ({ name, line: 28 })), mode_system },
  });
  const fields = (columns: string[], options: Options) =>
    f
      .fieldsOf(at(columns, options))
      .fields.filter((x) => /^output\.(approximate|rate_terms|lag|lag_pairs)$/.test(x.id))
      .map((x) => [x.label, x.kind, x.value]);
  const none = [
    ["Approximate modes", "bool", ""],
    ["Rate terms", "bool", ""],
  ];
  assert.deepStrictEqual(fields(["CL"], null), []);
  assert.deepStrictEqual(fields(["CL"], undefined), [], "an older server");
  // Every column the server knows: the 40 mode columns, its last, and no other.
  assert.strictEqual(full.columns.length, 94);
  for (const [k, name] of full.columns.entries()) {
    assert.deepStrictEqual(fields(["CL", name], null), k < 54 ? [] : none, name);
  }
  // The lag shows only with the rate terms, whose own default is x.
  const rates = { approximate: null, rate_terms: true, lag: null };
  assert.deepStrictEqual(fields(["cap"], rates), [
    none[0],
    ["Rate terms", "bool", "true"],
    ["Wake lag", "choice", ""],
    ["Lag pairs", "text", ""],
  ]);
  assert.deepStrictEqual(f.fieldsOf(at(["cap"], rates)).fields.find((x) => x.id === "output.lag")?.choices, [
    "",
    "x",
    "along",
  ]);
  assert.deepStrictEqual(fields(["cap"], { ...rates, rate_terms: false }), [none[0], ["Rate terms", "bool", "false"]]);
  // Options the file holds show without a mode column too, so they can be removed.
  assert.strictEqual(fields(["CL"], rates).length, 4);
  // Each change sends all three; the lag goes when the rate terms do.
  const set = (
    approximate: boolean | null,
    rate_terms: boolean | null,
    lag: string | null,
    lag_pairs: string[] = [],
  ) => ({
    change: { op: "setModeSystem", approximate, rate_terms, lag, lag_pairs },
  });
  const along = at(["cap"], { approximate: false, rate_terms: true, lag: "along" });
  assert.deepStrictEqual(f.changeOf(along, "output.approximate", "true"), set(true, true, "along"));
  assert.deepStrictEqual(f.changeOf(along, "output.approximate", ""), set(null, true, "along"));
  assert.deepStrictEqual(f.changeOf(along, "output.lag", "x"), set(false, true, "x"));
  assert.deepStrictEqual(f.changeOf(along, "output.lag", ""), set(false, true, null));
  assert.deepStrictEqual(f.changeOf(along, "output.rate_terms", "false"), set(false, false, null));
  assert.deepStrictEqual(f.changeOf(along, "output.rate_terms", ""), set(false, null, null));
  for (const options of [null, undefined]) {
    assert.deepStrictEqual(f.changeOf(at(["cap"], options), "output.rate_terms", "true"), set(null, true, null));
  }
  // T2764: the lag pairs go with the rate terms and without a lag axis.
  const pairs = ["Wing:Stab", "Wing:Fin"];
  const paired = at(["cap"], { ...rates, lag_pairs: pairs });
  assert.deepStrictEqual(fields(["cap"], { ...rates, lag_pairs: pairs }).slice(2), [
    ["Wake lag", "choice", ""],
    ["Lag pairs", "text", "Wing:Stab, Wing:Fin"],
  ]);
  assert.deepStrictEqual(fields(["cap"], { ...rates, lag: "x" }).slice(2), [["Wake lag", "choice", "x"]]);
  assert.deepStrictEqual(f.changeOf(paired, "output.approximate", "true"), set(true, true, null, pairs));
  assert.deepStrictEqual(f.changeOf(paired, "output.lag", "along"), set(null, true, "along"));
  assert.deepStrictEqual(f.changeOf(paired, "output.rate_terms", ""), set(null, null, null));
  assert.deepStrictEqual(f.changeOf(paired, "output.lag_pairs", ""), set(null, true, null));
  assert.deepStrictEqual(
    f.changeOf(paired, "output.lag_pairs", " Main wing:Tail ,Wing:Fin, "),
    set(null, true, null, ["Main wing:Tail", "Wing:Fin"]),
  );
  for (const bad of ["Wing", "Wing:", ":Fin", "a:b:c"]) {
    assert.deepStrictEqual(f.changeOf(paired, "output.lag_pairs", `Wing:Stab, ${bad}`), {
      error: `Lag pairs: "${bad}" is not UPSTREAM:DOWNSTREAM surface names`,
    });
  }
  // The server's refusal is that field's note.
  const msg = "line 13: `lag` needs `rate_terms = true`";
  for (const id of ["output.approximate", "output.rate_terms", "output.lag", "output.lag_pairs"]) {
    assert.strictEqual(f.refusedNote(id, msg), msg);
    assert.strictEqual(f.refusedNote(`${id}s`, msg), null);
  }
});

test("T2771: rate terms without a wake lag say so, with a button that names the lag pairs", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const message =
    "all 11 surfaces of the model share COMPONENT 1, so rate_terms finds no wake lag between them; add ...";
  const pairs = ["Wing:Stab", "Wing:Fin"];
  const rates = { approximate: true, rate_terms: true, lag: null, lag_pairs: [] as string[] };
  const field = (no_wake_lag: unknown, mode_system: Record<string, unknown> = rates) => {
    const of = { ...full, no_wake_lag, sweep: { ...full.sweep, mode_system } };
    return f.fieldsOf(of).fields.find((x) => x.id === "output.rate_terms");
  };
  const change = { op: "setModeSystem", ...rates, lag_pairs: pairs };
  const fill = { label: "Fill Lag pairs", change };
  assert.strictEqual(field({ message, lag_pairs: pairs })?.info, message);
  assert.deepStrictEqual(field({ message, lag_pairs: pairs })?.fill, fill);
  // In place of a lag axis, which can't stand beside the pairs.
  assert.deepStrictEqual(field({ message, lag_pairs: pairs }, { ...rates, lag: "along" })?.fill, fill);
  // Names that can't stand in the list: the words alone.
  assert.strictEqual(field({ message, lag_pairs: null })?.info, message);
  assert.strictEqual(field({ message, lag_pairs: null })?.fill, undefined);
  // Nothing to say, and an older server.
  for (const none of [null, undefined]) {
    assert.strictEqual(field(none)?.info, undefined);
    assert.strictEqual(field(none)?.fill, undefined);
    assert.strictEqual(field(none)?.hint, f.FIELD_HINTS.rate_terms);
  }
});

test("T3329: the run case says what it leaves out though the model gives it", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const message = "run case 3 has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 0.5";
  const infos = (left_out: unknown) =>
    f
      .fieldsOf({ ...full, left_out })
      .fields.filter((x) => x.info !== undefined)
      .map((x) => [x.id, x.info]);
  const none = infos(null);
  assert.ok(none.every(([id]) => id !== "sweep.case"));
  assert.deepStrictEqual(
    infos({ line: 91, message }).filter(([id]) => id === "sweep.case"),
    [["sweep.case", message]],
  );
  assert.strictEqual(infos({ line: 91, message }).length, none.length + 1);
  // An older server.
  assert.deepStrictEqual(infos(undefined), none);
});

test("T3940: the run case says what is odd about it, after what it leaves out", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const info = (said: object) => f.fieldsOf({ ...full, ...said }).fields.find((x) => x.id === "sweep.case")?.info;
  const [message, far, odd] = ["no Y_cg line", "X_cg 24.63 is far outside", "Izz is -3"];
  const case_notes = [
    { line: 7, message: far },
    { line: 7, message: odd },
  ];
  assert.strictEqual(info({ left_out: null, case_notes }), `${far}\n${odd}`);
  assert.strictEqual(info({ left_out: { line: 7, message }, case_notes }), `${message}\n${far}\n${odd}`);
  // Nothing to say, and an older server.
  for (const nothing of [[], undefined]) {
    assert.strictEqual(info({ left_out: null, case_notes: nothing }), undefined);
  }
});

test("T3969: the model's field names its surfaces that weaken each other", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const model = (said: object) => f.fieldsOf({ ...full, ...said }).fields.find((x) => x.id === "sweep.model");
  const plain = model({ split_wings: [] });
  assert.ok(plain);
  const split_wings = ["In and Out meet at their ends", "Fin and Rudder meet at their ends"];
  assert.deepStrictEqual(model({ split_wings }), { ...plain, info: split_wings.join("\n") });
  // Nothing to say, and an older server.
  for (const nothing of [[], null, undefined]) {
    assert.deepStrictEqual(model({ split_wings: nothing }), plain);
    assert.deepStrictEqual(model({ reference_doubts: nothing }), plain);
  }
  // T4058: then a reference size that isn't the model's.
  const reference_doubts = ["Sref is 4", "Bref is 5"];
  assert.deepStrictEqual(model({ reference_doubts }), { ...plain, info: "Sref is 4\nBref is 5" });
  const both = [...split_wings, ...reference_doubts].join("\n");
  assert.deepStrictEqual(model({ reference_doubts, split_wings }), { ...plain, info: both });
});

test("T2994: the section polars' file with its options, written together", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; files: Record<string, string | null> };
  const at = (polars: unknown, columns: string[] = [], kappa: number | null = null) => ({
    ...full,
    sweep: { ...full.sweep, polars, kappa, columns: columns.map((name) => ({ name, line: 9 })) },
  });
  const ids = ["sweep.polars", "sweep.karman_tsien", "sweep.wave_drag", "output.kappa"];
  const fields = (a: unknown) =>
    f
      .fieldsOf(a)
      .fields.filter((x) => ids.includes(x.id))
      .map((x) => [x.id, x.kind, x.value]);
  const none = ["sweep.polars", "text", ""];
  for (const polars of [null, undefined]) {
    assert.deepStrictEqual(fields(at(polars)), [none]);
  }
  const plain = at({ file: "w.polars", karman_tsien: false, wave_drag: null });
  assert.deepStrictEqual(fields(plain), [
    ["sweep.polars", "text", "w.polars"],
    ["sweep.karman_tsien", "bool", ""],
    ["sweep.wave_drag", "text", ""],
  ]);
  const both = { file: "w.polars", karman_tsien: true, wave_drag: 0.95 };
  const with_wave = [
    ["sweep.polars", "text", "w.polars"],
    ["sweep.karman_tsien", "bool", "true"],
    ["sweep.wave_drag", "text", "0.95"],
  ];
  assert.deepStrictEqual(fields(at(both)), with_wave);
  // The wave drag's factor is the past_mcr column's: no second one to give,
  // unless the file has it (which the parser refuses, so it can be removed).
  assert.deepStrictEqual(fields(at(both, ["past_mcr"])), with_wave);
  assert.deepStrictEqual(fields(at(both, ["past_mcr"], 0.9))[3], ["output.kappa", "text", "0.9"]);
  assert.deepStrictEqual(fields(at({ ...both, wave_drag: null }, ["past_mcr"]))[3], ["output.kappa", "text", ""]);

  const set = (
    file: string | null,
    karman_tsien: boolean | null,
    wave_drag: number | null,
    extend_polars: boolean | null = null,
  ) => ({
    change: { op: "setPolars", file, karman_tsien, wave_drag, extend_polars },
  });
  // T3674: carried on past stall: a field with a stall column, or to turn it off.
  ids.push("sweep.extend_polars");
  const on = { file: "w.polars", karman_tsien: false, wave_drag: null, extend_polars: true };
  const field = (value: string) => ["sweep.extend_polars", "bool", value];
  assert.deepStrictEqual(fields(at(both, ["CL"])), with_wave);
  for (const column of ["stall_margin", "stalled_strips", "made_up_strips"]) {
    assert.deepStrictEqual(fields(at(both, ["CL", column])), [...with_wave, field("")]);
    assert.deepStrictEqual(fields(at(null, [column])), [none]);
  }
  assert.deepStrictEqual(fields(at(on))[3], field("true"));
  // T3682: past which angles they are made up, as the server has it, or why none is.
  const under = (more: object) => {
    const told = f.fieldsOf({ ...at(on), ...more }).fields.find((x) => x.id === "sweep.extend_polars");
    return [told?.info, told?.note];
  };
  const message = "above 20 deg and below -20 deg the polars are made up";
  assert.deepStrictEqual(under({ extended_polars: { above: 20, below: -20, left: 0, message } }), [message, undefined]);
  assert.deepStrictEqual(under({ files: { extend_polars: "no polar ends" } }), [undefined, "no polar ends"]);
  for (const nothing of [{}, { extended_polars: null }, { extended_polars: {} }]) {
    assert.deepStrictEqual(under(nothing), [undefined, undefined]);
  }
  // T3795: the controls without a flap table, under the file's own field and nowhere else.
  const told = (more: object) =>
    f
      .fieldsOf({ ...at(both, ["stall_margin"]), ...more })
      .fields.filter((x) => x.info === "no flap table for flap" || x.note === "can't read it")
      .map((x) => [x.id, x.info, x.note]);
  const bare = { no_flap_table: { controls: ["flap"], message: "no flap table for flap" } };
  assert.deepStrictEqual(told(bare), [["sweep.polars", "no flap table for flap", undefined]]);
  // T3934: and the warnings about its polars, a line each.
  const info = (more: object): unknown =>
    f.fieldsOf({ ...at(both, ["stall_margin"]), ...more }).fields.find((x) => x.id === "sweep.polars")?.info;
  const polar_warnings = ["w.polars:2: a.csv: cd is 0.6", "w.polars:3: b.csv: cl is flat"];
  assert.strictEqual(info({ polar_warnings }), polar_warnings.join("\n"));
  assert.strictEqual(info({ ...bare, polar_warnings }), ["no flap table for flap", ...polar_warnings].join("\n"));
  assert.deepStrictEqual(told({ files: { polars: "can't read it" } }), [["sweep.polars", undefined, "can't read it"]]);
  for (const nothing of [{}, { no_flap_table: null }, { no_flap_table: {} }, { polar_warnings: [] }]) {
    assert.deepStrictEqual(told(nothing), []);
  }
  assert.deepStrictEqual(f.changeOf(at(both), "sweep.extend_polars", "true"), set("w.polars", true, 0.95, true));
  assert.deepStrictEqual(f.changeOf(at(on), "sweep.extend_polars", "false"), set("w.polars", null, null));
  assert.deepStrictEqual(f.changeOf(at(on), "sweep.wave_drag", "0.87"), set("w.polars", null, 0.87, true));
  assert.deepStrictEqual(f.changeOf(at(on), "sweep.polars", ""), set(null, null, null));
  assert.deepStrictEqual(f.changeOf(at(null), "sweep.polars", " p/w.polars "), set("p/w.polars", null, null));
  assert.deepStrictEqual(f.changeOf(at(both), "sweep.polars", "x.polars"), set("x.polars", true, 0.95));
  assert.deepStrictEqual(f.changeOf(at(both), "sweep.polars", " "), set(null, null, null));
  assert.deepStrictEqual(f.changeOf(at(both), "sweep.karman_tsien", "false"), set("w.polars", null, 0.95));
  assert.deepStrictEqual(f.changeOf(plain, "sweep.karman_tsien", "true"), set("w.polars", true, null));
  assert.deepStrictEqual(f.changeOf(plain, "sweep.wave_drag", "0.87"), set("w.polars", null, 0.87));
  assert.deepStrictEqual(f.changeOf(at(both), "sweep.wave_drag", ""), set("w.polars", true, null));
  assert.deepStrictEqual(f.changeOf(plain, "sweep.wave_drag", "high"), {
    error: 'Wave drag factor: "high" is not a number',
  });

  // A file that does not read is the field's note and turns Run sweep off.
  const missing = "polars file /w/w.polars: No such file or directory (os error 2)";
  const gone = { ...plain, files: { ...full.files, polars: missing } };
  const note = f.fieldsOf(gone).fields.find((x) => x.id === "sweep.polars")?.note;
  assert.strictEqual(note, missing);
  assert.deepStrictEqual(f.runState(gone, true), { disabled: true, title: missing });
  // Open has a file only when one is named: the model has no polars of its own.
  assert.strictEqual(f.openTarget(plain, "polars", "w.polars"), "w.polars");
  assert.strictEqual(f.openTarget(at(null), "polars", ""), null);
});

test("T2611: a path whose surface name holds a space stays one name", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown> };
  const paths = ["alpha", "Sref", "Outer Wing.section5.chord", "Outer Wing.angle", "Wing.angle", "Fuse pod.scale_x"];
  const withModel = { ...full, paths };
  const known = f.namesFor(withModel, "output.sensitivities");
  const cases: [string, string[]][] = [
    ["Outer Wing.section5.chord", ["Outer Wing.section5.chord"]],
    ["Sref, Outer Wing.section5.chord,Fuse  pod.scale_x ,", ["Sref", "Outer Wing.section5.chord", "Fuse pod.scale_x"]],
    // Spaces alone, every name known; the longest name wins.
    ["Sref Outer Wing.angle Wing.angle Cref", ["Sref", "Outer Wing.angle", "Wing.angle", "Cref"]],
    // Words that look like paths, one not of the model.
    ["Sref STAB.angel", ["Sref", "STAB.angel"]],
    // Not a known name: refused as typed, not in pieces.
    ["Outer Wing.section9.chord", ["Outer Wing.section9.chord"]],
    [" , ", []],
    ["", []],
  ];
  for (const [text, want] of cases) {
    assert.deepStrictEqual(f.parseNames(text, known), want, text);
    const value = want.length === 0 ? null : want;
    assert.deepStrictEqual(f.changeOf(withModel, "output.sensitivities", text), {
      change: { op: "set", table: "output", key: "sensitivities", value },
    });
  }
  // A list goes through the form unchanged, also when the model did not read.
  const list = ["Outer Wing.section5.chord", "Sref", "Fuse pod.scale_x"];
  const sweep = { ...full.sweep, sensitivities: list.map((name) => ({ name, line: 29 })) };
  for (const a of [
    { ...withModel, sweep },
    { ...full, paths: ["alpha", "beta"], sweep },
  ]) {
    const shown = f.fieldsOf(a).fields.find((x) => x.id === "output.sensitivities")?.value ?? "";
    assert.deepStrictEqual(f.parseNames(shown, f.namesFor(a, "output.sensitivities")), list);
  }
  // Columns: every space splits, known or not.
  assert.deepStrictEqual(f.changeOf(withModel, "output.columns", "CL CD,Cmm  Cm"), {
    change: { op: "set", table: "output", key: "columns", value: ["CL", "CD", "Cmm", "Cm"] },
  });
});

test("T3259, T3277: the columns about one surface or body of the model", async () => {
  const f = await form();
  const full = answer("full") as Answer & { sweep: Record<string, unknown>; columns: string[] };
  // A surface's name may hold spaces and brackets: they stay in the column.
  const value = ["CL", "downwash(Outer Wing)", "downwash(Tail (low))", "Cma(Fuse pod)", "Cm"];
  for (const text of [value.join(", "), value.join(" "), ` ${value.join(" , ")},`]) {
    assert.deepStrictEqual(f.changeOf(full, "output.columns", text), {
      change: { op: "set", table: "output", key: "columns", value },
    });
  }
  const note = (columns: string[], known: string[], more = {}) => {
    const names = columns.map((name) => ({ name, line: 28 }));
    const a = { ...full, ...more, columns: known, sweep: { ...full.sweep, columns: names } };
    return f.fieldsOf(a).fields.find((x) => x.id === "output.columns")?.note;
  };
  const known = [...full.columns, "downwash(Wing)", "downwash(Stab)"];
  assert.strictEqual(note(["CL", "downwash(Stab)"], known), undefined);
  assert.strictEqual(
    note(["CL", "downwash(Stb)"], known),
    "`downwash(Stb)` is not a column volar sweep knows; for `downwash(Stb)` did you mean `downwash(Stab)`?",
  );
  // The model did not read: no surface is known, so none is refused.
  assert.strictEqual(note(["downwash(Stb)", "Cnb(Fin)", "CYr(Fin)", "Cnd(rudder)"], full.columns), undefined);
  assert.strictEqual(note(["Cnx(Fin)"], full.columns)?.startsWith("`Cnx(Fin)` is not a column"), true);
  assert.strictEqual(note(["downwash"], full.columns)?.startsWith("`downwash` is not a column"), true);
  // It needs no mass file, whatever its surface is called.
  const uses = { uses: { mass: null, run: null } };
  // T3155: but a margin does, as a mode column, and its derivative is known with the model.
  assert.strictEqual(
    note(["margin(Cm_q)"], [...known, "margin(Cm_q)"], uses),
    "mode column `margin(Cm_q)` needs a mass file (the system's mass and inertia)",
  );
  assert.strictEqual(note(["margin(Cm_x)"], full.columns), undefined);
  assert.strictEqual(note(["margin(Cm_x)"], [...known, "margin(Cm_q)"])?.startsWith("`margin(Cm_x)` is not"), true);
  assert.deepStrictEqual(
    ["margin(Cm_q)", "phugoid.re", "Cmq", "stall_margin", "static_margin"].map((c) => f.isModeColumn(c)),
    [true, true, false, false, false],
  );
  assert.strictEqual(note(["downwash(Wing.2)"], [...known, "downwash(Wing.2)"], uses), undefined);
  assert.strictEqual(
    note(["downwash(Stab)", "cap"], known, uses),
    "mode column `cap` needs a mass file (the system's mass and inertia)",
  );
  assert.deepStrictEqual(f.listCompletions("CL, downwash(S", known), ["CL, downwash(Stab)"]);
});

test("T2702: where an output reaches a value, in sentences", async () => {
  const f = await form();
  const columns = [{ name: "CL" }, { name: "CD" }];
  const two = { sweep: { parameters: [{ path: "alpha" }, { path: "Mach" }] } };
  assert.deepStrictEqual(f.reachChoices({ summary: { columns } }, two), {
    columns: ["CL", "CD"],
    per: ["alpha", "Mach"],
    chosen: "Mach",
  });
  const one = { sweep: { parameters: [{ path: "alpha" }] } };
  assert.deepStrictEqual(f.reachChoices({ summary: { columns } }, one), { columns: ["CL", "CD"], per: [], chosen: "" });
  assert.deepStrictEqual(f.reachChoices(null, null), { columns: [], per: [], chosen: "" });

  const row = (n: number, at: number | null, before: number | null, Mach = 0) => ({
    row: n,
    parameters: { alpha: 1, Mach },
    outputs: {},
    between: { parameter: "alpha", at, before },
  });
  const first = (more: object) => ({
    csv: "/w/out.csv",
    first: { column: "CL", value: 0.1, per: null, rows: [], unreached: [], ...more },
    error: null,
  });
  // Between two rows, in a row itself, and between rows without a finite value.
  assert.deepStrictEqual(f.reachLines(first({ rows: [row(3, 2.170212345678, 2)] })), [
    { text: "CL reaches 0.1 at alpha = 2.17021, between rows 2 and 3", row: 3 },
  ]);
  assert.deepStrictEqual(f.reachLines(first({ rows: [row(1, 0, null)] })), [
    { text: "CL reaches 0.1 at alpha = 0, in row 1", row: 1 },
  ]);
  assert.deepStrictEqual(f.reachLines(first({ rows: [row(4, null, 1)] })), [
    { text: "CL reaches 0.1 between rows 1 and 4", row: 4 },
  ]);
  // For each Mach number: the ones that never get there in the program's words.
  const unreached = [
    { at: 0.5, least: -0.25, greatest: 0.05 },
    { at: 0.6, least: 0.3, greatest: 0.3 },
    { at: 0.7, least: null, greatest: null },
  ];
  assert.deepStrictEqual(f.reachLines(first({ per: "Mach", rows: [row(3, 2.5, 2, 0.3)], unreached })), [
    { text: "at Mach = 0.3, CL reaches 0.1 at alpha = 2.5, between rows 2 and 3", row: 3 },
    { text: "at Mach = 0.5, CL never reaches 0.1 (it goes from -0.25 to 0.05)", row: null },
    { text: "at Mach = 0.6, CL never reaches 0.1 (it stays 0.3)", row: null },
    { text: "at Mach = 0.7, CL never reaches 0.1 (no solved row has a value)", row: null },
  ]);
  const refused = "volar sweep: out.csv: `CL` never reaches 9 (it goes from 0 to 1)";
  assert.deepStrictEqual(f.reachLines({ csv: "/w/out.csv", first: null, error: refused }), [
    { text: refused, row: null },
  ]);
  assert.deepStrictEqual(f.reachLines(null), [{ text: "No answer from the language server.", row: null }]);
});

test("T2621: the row with an output's least or greatest value, in sentences", async () => {
  const f = await form();
  const row = (n: number, parameters: Record<string, number>, outputs: Record<string, number | null>) => ({
    row: n,
    parameters,
    outputs,
  });
  const best = (more: object) => ({
    csv: "/w/out.csv",
    best: { column: "CDff", greatest: false, per: null, rows: [], ...more },
    error: null,
  });
  // One row in all: every parameter there, and the value's first six digits.
  assert.deepStrictEqual(
    f.bestLines(best({ rows: [row(4, { alpha: 1, Mach: 0.3 }, { CL: 0.2, CDff: 0.005212345678 })] })),
    [{ text: "CDff is least at alpha = 1, Mach = 0.3, in row 4: 0.00521235", row: 4 }],
  );
  // In the sweep file's order, a trim target by its path, the derived values last.
  const file = { sweep: { parameters: [{ path: "alpha" }, { path: "CL" }, { path: "Mach" }] } };
  const values = { "SURFACE Wing.x": 5, Mach: 0.3, alpha: 1, "target(CL)": 0.5 };
  assert.deepStrictEqual(f.bestLines(best({ rows: [row(4, values, { CDff: 1 })] }), file), [
    {
      text: "CDff is least at alpha = 1, target(CL) = 0.5, Mach = 0.3, SURFACE Wing.x = 5, in row 4: 1",
      row: 4,
    },
  ]);
  // For each Mach number, the other parameters after it; a sweep of one has none.
  const rows = [row(4, { alpha: 1, Mach: 0 }, { CDff: 2 }), row(5, { alpha: 1.5, Mach: 0.3 }, { CDff: 3 })];
  assert.deepStrictEqual(f.bestLines(best({ greatest: true, per: "Mach", rows })), [
    { text: "at Mach = 0, CDff is greatest at alpha = 1, in row 4: 2", row: 4 },
    { text: "at Mach = 0.3, CDff is greatest at alpha = 1.5, in row 5: 3", row: 5 },
  ]);
  assert.deepStrictEqual(f.bestLines(best({ per: "Mach", rows: [row(1, { Mach: 0 }, { CDff: -0.5 })] })), [
    { text: "at Mach = 0, CDff is least in row 1: -0.5", row: 1 },
  ]);
  // A level with its meaning; an infinite value, which JSON writes as null.
  assert.deepStrictEqual(
    f.bestLines(best({ column: "sp_level", greatest: true, rows: [row(2, { alpha: 1 }, { sp_level: 4 })] })),
    [{ text: "sp_level is greatest at alpha = 1, in row 2: 4 (worse than Level 3)", row: 2 }],
  );
  assert.deepStrictEqual(f.bestLines(best({ rows: [row(2, { alpha: 1 }, { CDff: null })] })), [
    { text: "CDff is least at alpha = 1, in row 2: infinite", row: 2 },
  ]);
  // Every row failed or NaN, the program's refusal, and no server.
  // T3303: the parabola through the row and the two beside it, or why there is none.
  const beside = (between: object) =>
    f.bestLines(best({ rows: [{ ...row(4, { alpha: 1 }, { CDff: 0.005 }), between }] }))[0].text;
  const least = "CDff is least at alpha = 1, in row 4: 0.005";
  const alone = (why: string) => beside({ parameter: "alpha", at: 1, value: 0.005, beside: null, why });
  assert.strictEqual(
    beside({ parameter: "alpha", at: 1.23456789, value: 0.00498, beside: [2, 6], why: null }),
    `${least}; least between the rows at alpha = 1.23457: 0.00498 (parabola through rows 2, 4, 6)`,
  );
  assert.strictEqual(
    alone("`CDff` is least in row 4, at an end of `alpha`: a wider range may have a lower value"),
    `${least}, at an end of alpha: a wider range may have a lower value`,
  );
  assert.strictEqual(
    alone("the rows on both sides of row 4 have the same `CDff`"),
    `${least}; the rows on both sides of row 4 have the same CDff`,
  );
  assert.deepStrictEqual(f.bestLines(best({})), [{ text: "no solved row has a value of CDff", row: null }]);
  const refused = "volar sweep: out.csv: `CLx` is not an output column (CL, CDff)";
  assert.deepStrictEqual(f.bestLines({ csv: "/w/out.csv", best: null, error: refused }), [
    { text: refused, row: null },
  ]);
  assert.deepStrictEqual(f.bestLines(null), [{ text: "No answer from the language server.", row: null }]);
});

test("T2643: the sensitivities sorted by an output, and the parameter each becomes", async () => {
  const f = await form();
  // full.json's columns; without any, AVL's own; never a mode's.
  assert.deepStrictEqual(f.strongestOutputs(answer("full")), ["CL", "Cm"]);
  const named = (names: string[]) => ({ sweep: { columns: names.map((name) => ({ name })) } });
  assert.deepStrictEqual(f.strongestOutputs(named(["phugoid.zeta", "CD"])), ["CD"]);
  assert.strictEqual(f.strongestOutputs(named(["phugoid.zeta"]))[0], "CL");
  assert.strictEqual(f.strongestOutputs(null).length, 14);
  // Nor one that has no sensitivities.
  const without = [
    "past_mcr",
    "neutral_point",
    "static_margin",
    "maneuver_point",
    "maneuver_margin",
    "per_g(elevator)",
    "CL_mesh_error",
    "CDind_mesh_error",
    "stall_margin",
    "stalled_strips",
    "made_up_strips",
    "downwash(Outer Wing)",
    "bending(Outer Wing)",
    "shear(Stab)",
    "Cma(Stab)",
    "Cnb",
    "CLb",
  ];
  assert.deepStrictEqual(f.strongestOutputs(named([...without, "Cl_std"])), ["Cl_std"]);
  assert.strictEqual(f.strongestOutputs(named(without))[0], "CL");

  const sweep = (kind: string, values: unknown) => ({
    sweep: { sampling: { kind }, parameters: [{ path: "A.x", values }] },
  });
  const list = { kind: "list", values: [1, 2, 3, 4] };
  const add = (a: unknown, value: number) => (f.onePercentParameter(a, "B.y", value) as { values: unknown }).values;
  assert.deepStrictEqual(f.onePercentParameter(sweep("factorial", list), "B.y", 0.6), {
    op: "addParameter",
    path: "B.y",
    values: { kind: "list", values: [0.594, 0.6, 0.606] },
  });
  // Least first, also under zero.
  assert.deepStrictEqual(add(sweep("factorial", list), -2), { kind: "list", values: [-2.02, -2, -1.98] });
  // As many values as the others' for zip, the ends for a Latin hypercube.
  assert.deepStrictEqual(add(sweep("zip", list), 10), { kind: "count", start: 9.9, stop: 10.1, count: 4 });
  const count = { kind: "count", start: 0, stop: 1, count: 7 };
  assert.deepStrictEqual(add(sweep("zip", count), 10), { kind: "count", start: 9.9, stop: 10.1, count: 7 });
  assert.deepStrictEqual(add(sweep("lhs", { kind: "bounds" }), 10), { kind: "bounds", start: 9.9, stop: 10.1 });

  // T3378: sorted by the output picked, as `--sort` does: a value of zero
  // after the others, then an undefined derivative; the failed ones apart.
  const path = (p: string, value: number, CL: number | null, Cm: number, error: string | null = null) => ({
    path: p,
    value,
    derivatives: error === null ? { CL, Cm, e: 1, CY: 1e-16 } : null,
    bounds: error === null ? { CL: 1e-9, Cm: 1e-9, e: 1e-9, CY: 1e-15 } : null,
    error,
  });
  const json = {
    case: 2,
    fast: true,
    columns: ["Cm", "CL", "e", "CY"],
    paths: [
      path("D", 1, null, 0.02),
      path("C.z", 0, 3, 5),
      path("B.y", 5, 0.069, -4),
      path("A.x", 2, -0.5, 0.1),
      path("E", 1, 1, 1, "no"),
    ],
  };
  // The sweep's own columns, those it has; without any, AVL's.
  const own = { ...sweep("factorial", list).sweep, columns: ["CL", "CD", "Cm"].map((name) => ({ name })) };
  const rowsBy = (column: string, a: unknown) => {
    const got = f.strongestRows({ json }, a, column);
    const starts = `${column} in run case 2 changes most with these`;
    assert.strictEqual(got.caption, `${starts} (solved fast, equal to round-off):`);
    const exact = f.strongestRows({ json: { ...json, fast: false } }, a, column);
    assert.deepStrictEqual(exact, { ...got, caption: `${starts} (each solved exactly):` });
    assert.deepStrictEqual(got.failed, [{ path: "E", error: "no" }]);
    const changes = (r: (typeof got.rows)[number]) =>
      r.changes.map((c) => (c === null ? null : Number(c.toPrecision(12))));
    return { columns: got.columns, rows: got.rows.map((r) => [r.path, r.value, changes(r), r.sweep]) };
  };
  assert.deepStrictEqual(rowsBy("CL", { sweep: own }), {
    columns: ["CL", "Cm"],
    rows: [
      ["A.x", 2, [-0.01, 0.002], false],
      ["B.y", 5, [0.00345, -0.2], true],
      ["C.z", 0, [0, 0], false],
      ["D", 1, [null, 0.0002], true],
    ],
  });
  assert.deepStrictEqual(rowsBy("Cm", null), {
    columns: ["Cm", "CL", "CY", "e"],
    rows: [
      ["B.y", 5, [-0.2, 0.00345, 0, 0.05], true],
      ["A.x", 2, [0.002, -0.01, 0, 0.02], true],
      ["D", 1, [0.0002, null, 0, 0.01], true],
      ["C.z", 0, [0, 0, 0, 0], false],
    ],
  });
  // T3384: the whole table for a copy.
  const short = { columns: ["CL", "CY"], rows: [], failed: [] };
  const row = { path: "A|x", value: 2, slopes: [-0.5, 0], changes: [-0.01, 0], sweep: true };
  const undef = { ...row, path: "D", slopes: [null, 0], changes: [null, 0] };
  const whole = f.strongestTable({ ...short, rows: [row, undef] });
  const names = "Dimension\tValue\tCL for +1%\td(CL)\tCY for +1%\td(CY)";
  assert.strictEqual(f.previewText(whole), `${names}\nA|x\t2\t-0.01\t-0.5\t0\t0\nD\t2\t\t\t0\t0\n`);
  const bad = f.strongestTable({ ...short, rows: [row], failed: [{ path: "E", error: "no\nway" }] });
  assert.strictEqual(f.previewText(bad), `${names}\tError\nA|x\t2\t-0.01\t-0.5\t0\t0\t\nE\t\t\t\t\t\tno way\n`);
  assert.strictEqual(
    f.previewMarkdown(
      "CL",
      f.strongestTable({ columns: ["CL"], rows: [{ ...undef, slopes: [null], changes: [null] }], failed: [] }),
    ),
    "### CL\n\n| Dimension | Value | CL for +1% | d(CL) |\n| --- | ---: | ---: | ---: |\n| D | 2 |  |  |\n",
  );
  // The derivatives are the answer's, the round-off is 0.
  const slopes = f.strongestRows({ json }, { sweep: own }, "CL").rows.map((r) => [r.path, ...r.slopes]);
  assert.deepStrictEqual(slopes, [
    ["A.x", -0.5, 0.1],
    ["B.y", 0.069, -4],
    ["C.z", 3, 5],
    ["D", null, 0.02],
  ]);
  // Round-off, within its error bound: nothing changes it.
  const side = f.strongestRows({ json }, null, "CY");
  assert.strictEqual(side.caption, "None of these changes CY in run case 2.");
  assert.deepStrictEqual(
    side.rows.map((r) => r.changes[0]),
    [0, 0, 0, 0],
  );
  const none = { columns: [], rows: [], failed: [] };
  // An output added to the form since.
  assert.deepStrictEqual(f.strongestRows({ json: { ...json, paths: [] } }, null, "CD"), {
    ...none,
    caption: "This answer does not have CD: press Find again.",
  });
  assert.deepStrictEqual(f.strongestRows({ json: { ...json, columns: ["CL"], paths: [] } }, null, "CL"), {
    ...none,
    columns: ["CL"],
    caption: "No path was solved.",
  });
  assert.deepStrictEqual(f.strongestRows({ error: "Cancelled." }, null, "CL"), { ...none, caption: "Cancelled." });
});

test("T3408: numbers that twice the vortex counts change", async () => {
  const f = await form();
  const at = (CL: number | null, Cm: number) => ({
    derivatives: { CL, Cm },
    bounds: { CL: 1e-6, Cm: 1e-6 },
    error: null,
  });
  const failed = (error: string) => ({ derivatives: null, bounds: null, error });
  const path = (name: string, value: number, own: object, doubled: object) => ({ path: name, value, ...own, doubled });
  const json = {
    case: 1,
    fast: true,
    columns: ["CL", "Cm"],
    paths: [
      // A tenth of the larger one, and just over it; another sign.
      path("A", 100, at(-1, 1), at(-0.9, 0.899)),
      path("B", 100, at(0.5, -0.003), at(0.5, 0.05)),
      // Round-off is zero on either side; undefined; failed at twice the counts.
      path("C", 100, at(1e-7, 0.4), at(-1e-7, 1e-7)),
      path("D", 100, at(null, 0.1), at(3, 0.1)),
      path("E", 100, at(0.01, 0.02), failed("no")),
      path("F", 100, failed("never"), failed("nor here")),
    ],
  };
  const got = f.strongestRows({ json }, null, "CL");
  assert.strictEqual(
    got.caption,
    "CL in run case 1 changes most with these (solved fast, equal to round-off; an arrow leads to the number at twice the vortex counts where that differs by over a tenth):",
  );
  assert.deepStrictEqual(
    got.rows.map((r) => [r.path, r.slopes, r.twice, r.apart]),
    [
      ["A", [-1, 1], [-0.9, 0.899], [false, true]],
      ["B", [0.5, -0.003], [0.5, 0.05], [false, true]],
      ["E", [0.01, 0.02], [null, null], [false, false]],
      ["C", [0, 0.4], [0, 0], [false, true]],
      ["D", [null, 0.1], [3, 0.1], [false, false]],
    ],
  );
  assert.deepStrictEqual(got.failed, [
    { path: "E", error: "at twice the vortex counts: no" },
    { path: "F", error: "never" },
  ]);
  // The copy has every one of them.
  const table = f.strongestTable({ ...got, columns: ["CL"], rows: [got.rows[1], got.rows[2]] });
  const rest = got.columns.slice(1).length;
  assert.strictEqual(rest, 1);
  assert.deepStrictEqual(table.header, ["Dimension", "Value", "CL for +1%", "d(CL)", "doubled(CL)", "Error"]);
  const cells = table.rows.map((r: unknown[]) => [r[0], ...r.slice(-2)]);
  assert.deepStrictEqual(cells.slice(2), [
    ["E", "", "at twice the vortex counts: no"],
    ["F", "", "never"],
  ]);
  assert.ok(table.rows.slice(2).every((r) => r.length === table.header.length));
  const both = f.strongestTable({ ...got, failed: [] });
  assert.deepStrictEqual(both.header.slice(2), [
    "CL for +1%",
    "d(CL)",
    "doubled(CL)",
    "Cm for +1%",
    "d(Cm)",
    "doubled(Cm)",
  ]);
  assert.deepStrictEqual(both.rows[1], ["B", 100, 0.5, 0.5, 0.5, -0.003, -0.003, 0.05]);
  assert.deepStrictEqual(both.rows[4], ["D", 100, "", "", 3, 0.1, 0.1, 0.1]);
  // Without it no row has them, and nothing is said of an arrow.
  const alone = { ...json, paths: json.paths.map((p) => ({ ...p, doubled: undefined })) };
  const plain = f.strongestRows({ json: alone }, null, "CL");
  assert.ok(!plain.caption.includes("arrow"), plain.caption);
  assert.ok(plain.rows.every((r) => r.twice === null && r.apart?.every((a) => !a)));
});

test("T3870: which changes of a sweep file make its sensitivities old", async () => {
  const f = await form();
  // full.json has a model, a mass and a run file, case 2, `fast`, a step and a tolerance.
  const full = answer("full");
  const question = f.sensitivityQuestion(full);
  const note = (change: object) => {
    const other = structuredClone(full) as { sweep: object };
    Object.assign(other.sweep, change);
    return f.oldSensitivities(question, other);
  };
  const old = (what: string) => `Of the sweep file as it was before its ${what} changed: press Find for new ones.`;
  const polars = { file: "p.polars", karman_tsien: false, wave_drag: null, extend_polars: false };
  const changes: [string, object][] = [
    ["model", { model: "other.avl" }],
    ["mass file", { mass: null }],
    ["run file", { run: "other.run" }],
    ["run case", { case: 1 }],
    ["polars", { polars }],
    ["fast path", { fast: false }],
    ["sensitivity steps", { sensitivity_steps: [1e-3] }],
    ["sensitivity tolerance", { sensitivity_tol: null }],
    ["model, run case", { model: "other.avl", case: null }],
  ];
  for (const [what, change] of changes) {
    assert.strictEqual(note(change), old(what), what);
  }
  // The points, the outputs and the CSV are none of it, nor are lines that moved.
  for (const change of [
    {},
    { csv: "other.csv" },
    { csv: null },
    { parameters: [] },
    { columns: [{ name: "CD", line: 3 }] },
    { max_points: 7 },
    { sampling: { kind: "zip" } },
    { derived: [] },
    { kappa: null, hq: null, mode_system: null },
    {
      sensitivities: [
        { name: "Sref", line: 99 },
        { name: "Cref", line: 99 },
      ],
    },
  ]) {
    assert.strictEqual(note(change), "", JSON.stringify(change));
  }
  // No key is as good as its default: case 1, and the fast path.
  const bare = (sweep: object) => ({ sweep: { model: "a.avl", mass: null, run: null, sensitivities: [], ...sweep } });
  const plain = f.sensitivityQuestion(bare({ case: null, fast: null, polars: null }));
  assert.strictEqual(f.oldSensitivities(plain, bare({ case: 1, fast: true })), "");
  // The polars' own options, but not how stall goes on.
  const polar = f.sensitivityQuestion(bare({ polars }));
  assert.strictEqual(f.oldSensitivities(polar, bare({ polars: { ...polars, extend_polars: true } })), "");
  assert.strictEqual(f.oldSensitivities(polar, bare({ polars: { ...polars, wave_drag: 0.95 } })), old("polars"));
  assert.strictEqual(f.oldSensitivities(polar, bare({ polars: { ...polars, karman_tsien: true } })), old("polars"));
  // Steps belong to their paths, in whatever order.
  const two = (names: string[], steps: number[]) =>
    bare({ sensitivities: names.map((name) => ({ name })), sensitivity_steps: steps });
  const stepped = f.sensitivityQuestion(two(["A", "B"], [1, 2]));
  assert.strictEqual(f.oldSensitivities(stepped, two(["B", "A"], [2, 1])), "");
  assert.strictEqual(f.oldSensitivities(stepped, two(["B", "A"], [1, 2])), old("sensitivity steps"));
  // A file that does not read just now, and no question yet.
  assert.strictEqual(f.sensitivityQuestion({ sweep: null, error: "line 1" }), null);
  assert.strictEqual(f.oldSensitivities(question, { sweep: null, error: "line 1" }), "");
  assert.strictEqual(f.oldSensitivities(null, full), "");
});

test("T3143: a click on a row opens it, with Ctrl or Cmd its point's model", async () => {
  const f = await form();
  const click = (ctrlKey: boolean, metaKey: boolean) => f.rowMessage({ ctrlKey, metaKey }, "a.csv", 3);
  assert.deepStrictEqual(click(false, false), { type: "open-row", name: "a.csv", row: 3 });
  const model = { type: "open-model", name: "a.csv", row: 3 };
  assert.deepStrictEqual(click(true, false), model);
  assert.deepStrictEqual(click(false, true), model);
  assert.strictEqual(
    f.rowTitle(3),
    "Open the CSV at row 3 (Ctrl+click or Cmd+click: the airplane model of that point)",
  );
  // Every row of the page goes through the two: no other sender, no other words.
  const page = fs.readFileSync(path.join(__dirname, "..", "..", "media", "sweep.js"), "utf8");
  assert.ok(!page.includes('"open-row"') && !page.includes("Open the CSV at row"));
  assert.strictEqual(page.split("rowMessage(e, ").length - 1, 4);
});

test("T3881: which files are newer than the CSV, or than the sensitivities", async () => {
  const f = await form();
  const at = (model: number | null, run: number | null): Saved[] => [
    { name: "a.avl", time: model },
    { name: "a.run", time: run },
  ];
  const line = (files: Saved[], csv: number | null) => f.newerThanCsv({ files, csv, name: "a.csv" });
  const says = (what: string) => `${what} saved after a.csv was written: a new run may give other numbers.`;
  assert.strictEqual(line(at(11, 10), 10), says("a.avl was"));
  assert.strictEqual(line(at(9, 10.5), 10), says("a.run was"));
  assert.strictEqual(line(at(11, 12), 10), says("a.avl and a.run were"));
  const three = [...at(11, 12), { name: "a.mass", time: 13 }];
  assert.strictEqual(line(three, 10), says("a.avl, a.run and a.mass were"));
  // As old, older, not there; no CSV yet.
  assert.strictEqual(line(at(10, 9), 10), "");
  assert.strictEqual(line(at(null, 9), 10), "");
  assert.strictEqual(line(at(11, 12), null), "");
  assert.strictEqual(line([], 10), "");

  const full = answer("full");
  const question = f.sensitivityQuestion(full);
  const old = (now: Saved[], then = at(10, 10), a: unknown = full) => f.oldSensitivities(question, a, then, now);
  assert.strictEqual(old(at(10, 10)), "");
  assert.strictEqual(old(at(11, 10)), "Of a.avl as it was before the last change: press Find for new ones.");
  assert.strictEqual(
    old(at(11, 9)),
    "Of a.avl and a.run as they were before the last change: press Find for new ones.",
  );
  // Gone counts as changed; a file that was not there is another question.
  assert.strictEqual(old(at(10, null)), "Of a.run as it was before the last change: press Find for new ones.");
  assert.strictEqual(old(at(10, 12), [{ name: "a.avl", time: 10 }]), "");
  // The sweep file's own change comes first.
  const other = structuredClone(full) as unknown as { sweep: { model: string } };
  other.sweep.model = "b.avl";
  assert.ok(old(at(11, 10), at(10, 10), other).startsWith("Of the sweep file as it was before its model changed"));
});

test("T3429: the counts of what the mesh decides, in the program's words", async () => {
  const f = await form();
  const said = (numbers: number, signs: number, apart: number) =>
    f.meshLine({ json: { mesh_decides: { numbers, signs, apart } } });
  // The texts of the test `the_mesh_decides_counts` (volar-cli's sweep_sensitivities.rs).
  const head = "At twice the vortex counts";
  const tail = "those are the mesh's more than the airplane's.";
  assert.strictEqual(said(8, 0, 0), `${head} all 8 numbers keep their sign and stay within a tenth.`);
  assert.strictEqual(said(1, 0, 0), `${head} the number keeps its sign and stays within a tenth.`);
  assert.strictEqual(said(1, 1, 0), `${head} 1 of 1 number changes sign and 0 more move by over a tenth; ${tail}`);
  assert.strictEqual(said(9, 2, 1), `${head} 2 of 9 numbers change sign and 1 more moves by over a tenth; ${tail}`);
  assert.strictEqual(said(9, 0, 3), `${head} 0 of 9 numbers change sign and 3 more move by over a tenth; ${tail}`);
  for (const reply of [null, { error: "Cancelled." }, { json: { case: 1, columns: ["CL"], paths: [] } }]) {
    assert.strictEqual(f.meshLine(reply), "");
  }
});

test("T3378: the server's answer, as the program's JSON or why there is none", () => {
  const json = { case: 1, columns: ["CL"], paths: [] };
  assert.deepStrictEqual(sensitivitiesAnswer({ sensitivities: json, error: null }), { json });
  const error = "volar sweep: --sensitivities: `Nose` is no model path";
  assert.deepStrictEqual(sensitivitiesAnswer({ sensitivities: null, error }), { error });
  for (const none of [null, {}, { sensitivities: null, error: null }]) {
    assert.deepStrictEqual(sensitivitiesAnswer(none), { error: "No answer from the language server." });
  }
});

test("T3378: the paths asked for", async () => {
  const f = await form();
  assert.deepStrictEqual(f.sensitivityPaths(""), ["shape"]);
  assert.deepStrictEqual(f.sensitivityPaths(" , "), ["shape"]);
  assert.deepStrictEqual(f.sensitivityPaths("all"), ["all"]);
  assert.deepStrictEqual(f.sensitivityPaths(" Sref,Outer Wing.scale_y ,"), ["Sref", "Outer Wing.scale_y"]);
});
