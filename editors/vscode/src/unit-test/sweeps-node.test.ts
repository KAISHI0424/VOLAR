// T1763: the VOLAR Model tree's Sweeps node: which sweep files name a
// model, and the node built from them.

import * as assert from "assert";
import { test } from "node:test";
import { sweepDescription, sweepItemFile, sweepModel, sweepRenames, sweepsModel } from "../tree/sweeps";
import { sweepsNode } from "../tree/nodes";

test("T1763: the model key of a sweep file", () => {
  assert.strictEqual(sweepModel('[sweep]\nmodel = "vanilla.avl"\n'), "vanilla.avl");
  assert.strictEqual(sweepModel("# c\n[sweep]\r\nmodel='sub/b737.avl' # x\r\n"), "sub/b737.avl");
  assert.strictEqual(sweepModel('[sweep]\nmodel = "a\\\\b.avl"\n'), "a\\b.avl");
  assert.strictEqual(sweepModel('[[parameter]]\nmodel = "x.avl"\n[sweep]\ncase = 1\n'), undefined);
  assert.strictEqual(sweepModel("[sweep]\nmodels = 'x'\n"), undefined);
  assert.strictEqual(sweepModel(""), undefined);
});

test("T1763: which sweep files sweep a model", () => {
  const avl = "/w/planes/vanilla.avl";
  const text = (m: string) => `[sweep]\nmodel = ${JSON.stringify(m)}\n`;
  assert.strictEqual(sweepsModel("/w/planes/a.sweep.toml", text("vanilla.avl"), avl, false), true);
  assert.strictEqual(sweepsModel("/w/sweeps/a.sweep.toml", text("../planes/vanilla.avl"), avl, false), true);
  assert.strictEqual(sweepsModel("/w/x/a.sweep.toml", text("/w/planes/vanilla.avl"), avl, false), true);
  assert.strictEqual(sweepsModel("/w/planes/a.sweep.toml", text("vanilla.AVL"), avl, false), true);
  assert.strictEqual(sweepsModel("/w/planes/a.sweep.toml", text("Vanilla.avl"), avl, false), false);
  assert.strictEqual(sweepsModel("/w/planes/a.sweep.toml", text("b737.avl"), avl, false), false);
  assert.strictEqual(sweepsModel("/w/planes/a.sweep.toml", "[sweep]\n", avl, false), false);
  const win = "C:\\w\\planes\\vanilla.avl";
  assert.strictEqual(sweepsModel("c:\\W\\planes\\a.sweep.toml", text("Vanilla.avl"), win, true), true);
  assert.strictEqual(sweepsModel("C:\\w\\planes\\a.sweep.toml", text("sub/../vanilla.avl"), win, true), true);
  assert.strictEqual(sweepsModel("D:\\w\\planes\\a.sweep.toml", text("vanilla.avl"), win, true), false);
});

test("T1763: the Sweeps node", () => {
  assert.deepStrictEqual(sweepsNode(["/w/planes/alpha.sweep.toml", "/w/planes/chord.sweep.toml"]), {
    id: "sweeps",
    label: "Sweeps (2)",
    tooltip: "The sweep files beside the .avl file that sweep it",
    icon: "graph-line",
    children: [
      {
        id: "sweeps/alpha.sweep.toml",
        label: "alpha.sweep.toml",
        tooltip: "/w/planes/alpha.sweep.toml",
        icon: "list-tree",
        command: "volar.openSweepEditor",
        commandUri: "/w/planes/alpha.sweep.toml",
        children: [],
      },
      {
        id: "sweeps/chord.sweep.toml",
        label: "chord.sweep.toml",
        tooltip: "/w/planes/chord.sweep.toml",
        icon: "list-tree",
        command: "volar.openSweepEditor",
        commandUri: "/w/planes/chord.sweep.toml",
        children: [],
      },
    ],
  });
});

test("T1764: Run Sweep takes a Sweeps tree item's file", () => {
  const node = sweepsNode(["/w/planes/alpha.sweep.toml"]).children[0];
  assert.strictEqual(sweepItemFile(node), "/w/planes/alpha.sweep.toml");
  assert.strictEqual(sweepItemFile(sweepsNode([])), undefined, "the Sweeps node itself");
  assert.strictEqual(sweepItemFile({ id: "config", commandUri: "/x" }), undefined);
  assert.strictEqual(sweepItemFile("/w/a.sweep.toml"), undefined);
  assert.strictEqual(sweepItemFile(null), undefined);
});

test("T1766: a Sweeps item's description", () => {
  const ok = { schema: 1, error: null, sweep: { sampling: { kind: "factorial" } }, points: 8 };
  assert.deepStrictEqual(sweepDescription(ok), { text: "8 points, factorial", error: false });
  assert.deepStrictEqual(sweepDescription({ ...ok, points: 1, sweep: { sampling: { kind: "lhs" } } }), {
    text: "1 point, lhs",
    error: false,
  });
  assert.deepStrictEqual(sweepDescription({ ...ok, points: null }), {
    text: "too many points, factorial",
    error: false,
  });
  assert.deepStrictEqual(sweepDescription({ schema: 1, error: { line: 2, message: "x" }, sweep: null }), {
    text: "does not parse",
    error: true,
  });
  assert.strictEqual(sweepDescription(null), undefined);
  // T1918: with the sp_level column, the levels' category and class.
  const hq = { category: "A", class: "IIL" };
  const sp = { sampling: { kind: "zip" }, hq, columns: [{ name: "CL" }, { name: "sp_level" }] };
  assert.deepStrictEqual(sweepDescription({ ...ok, sweep: sp }), { text: "8 points, zip, levels A,IIL", error: false });
  for (const name of ["dutch_roll_level", "phugoid_level", "roll_level", "spiral_level", "roll_spiral_level"]) {
    assert.deepStrictEqual(sweepDescription({ ...ok, sweep: { ...sp, columns: [{ name }] } }), {
      text: "8 points, zip, levels A,IIL",
      error: false,
    });
  }
  assert.deepStrictEqual(
    sweepDescription({ ...ok, sweep: sp }, { summary: { solved: 7, failed: 1, failed_rows: [] } }),
    { text: "8 points, zip, levels A,IIL; 7 solved, 1 failed", error: false },
  );
  // Levels without the column, or the column without levels: not named.
  assert.deepStrictEqual(sweepDescription({ ...ok, sweep: { ...sp, columns: [{ name: "CL" }] } }), {
    text: "8 points, zip",
    error: false,
  });
  assert.deepStrictEqual(sweepDescription({ ...ok, sweep: { ...sp, hq: null } }), {
    text: "8 points, zip",
    error: false,
  });
  const node = sweepsNode(
    ["/w/a.sweep.toml", "/w/b.sweep.toml", "/w/c.sweep.toml"],
    new Map([
      ["/w/a.sweep.toml", { text: "8 points, factorial", error: false }],
      ["/w/b.sweep.toml", { text: "does not parse", error: true }],
    ]),
  );
  assert.deepStrictEqual(
    node.children.map((n) => [n.label, n.description, n.icon, n.error]),
    [
      ["a.sweep.toml", "8 points, factorial", "list-tree", undefined],
      ["b.sweep.toml", "does not parse", "error", true],
      ["c.sweep.toml", undefined, "list-tree", undefined],
    ],
  );
});

test("T1782: a written CSV's counts follow the point count", () => {
  const ok = { error: null, points: 6, sweep: { sampling: { kind: "factorial" }, csv: "out.csv" } };
  const summary = (solved: number, failed: number) => ({
    csv: "/w/out.csv",
    summary: { solved, failed, failed_rows: [], columns: [] },
    error: null,
  });
  assert.deepStrictEqual(sweepDescription(ok, summary(6, 0)), {
    text: "6 points, factorial; 6 solved, 0 failed",
    error: false,
  });
  assert.deepStrictEqual(sweepDescription(ok, summary(4, 2)), {
    text: "6 points, factorial; 4 solved, 2 failed",
    error: false,
  });
  const waiting = { csv: "/w/out.csv", summary: null, error: "out.csv is not written yet: run the sweep" };
  assert.deepStrictEqual(sweepDescription(ok, waiting), { text: "6 points, factorial", error: false });
  assert.deepStrictEqual(sweepDescription(ok, undefined), { text: "6 points, factorial", error: false });
  assert.deepStrictEqual(sweepDescription({ ...ok, error: { line: 1 } }, summary(1, 0)), {
    text: "does not parse",
    error: true,
  });
});

test("T1783: failed rows give a warning icon and tooltip", () => {
  const ok = { error: null, points: 12, sweep: { sampling: { kind: "factorial" }, csv: "out.csv" } };
  const summary = (failed_rows: number[]) => ({
    csv: "/w/out.csv",
    summary: { solved: 12 - failed_rows.length, failed: failed_rows.length, failed_rows, columns: [] },
    error: null,
  });
  assert.deepStrictEqual(sweepDescription(ok, summary([])), {
    text: "12 points, factorial; 12 solved, 0 failed",
    error: false,
  });
  assert.deepStrictEqual(sweepDescription(ok, summary([7])), {
    text: "12 points, factorial; 11 solved, 1 failed",
    error: false,
    failed: "Failed row of the CSV: 7",
  });
  const all = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
  const d = sweepDescription(ok, summary(all));
  assert.deepStrictEqual(d, {
    text: "12 points, factorial; 0 solved, 12 failed",
    error: false,
    failed: "Failed rows of the CSV: 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more",
  });
  const file = "/w/planes/alpha.sweep.toml";
  assert.ok(d);
  const node = sweepsNode([file], new Map([[file, d]])).children[0];
  assert.strictEqual(node.icon, "warning");
  assert.strictEqual(node.tooltip, `${file}\nFailed rows of the CSV: 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more`);
  assert.strictEqual(node.error, undefined);
  const plain = sweepDescription(ok, summary([]));
  assert.ok(plain);
  const clean = sweepsNode([file], new Map([[file, plain]])).children[0];
  assert.strictEqual(clean.icon, "list-tree");
  assert.strictEqual(clean.tooltip, file);
});

test("T1807: a sweep with failed rows is a sweepFileFailed item", () => {
  const node = sweepsNode(
    ["/w/a.sweep.toml", "/w/b.sweep.toml", "/w/c.sweep.toml"],
    new Map([
      [
        "/w/a.sweep.toml",
        { text: "6 points, factorial; 4 solved, 2 failed", error: false, failed: "Failed rows of the CSV: 2, 5" },
      ],
      ["/w/b.sweep.toml", { text: "6 points, factorial; 6 solved, 0 failed", error: false }],
    ]),
  );
  assert.deepStrictEqual(
    node.children.map((n) => n.contextValue),
    ["sweepFileFailed", undefined, undefined],
  );
});

test("T1939: a sweep whose derived expression divides by zero gets a warning", () => {
  const ok = { schema: 1, error: null, sweep: { sampling: { kind: "zip" } }, points: 3 };
  const message = "`expr` of `Cref` divides by zero";
  const d = sweepDescription({ ...ok, derived_error: { line: 9, message } });
  assert.deepStrictEqual(d, { text: "3 points, zip", error: false, refused: `line 9: ${message}` });
  assert.deepStrictEqual(sweepDescription({ ...ok, derived_error: null }), { text: "3 points, zip", error: false });
  // With a written CSV's counts as well.
  assert.deepStrictEqual(
    sweepDescription(
      { ...ok, derived_error: { line: 9, message } },
      { summary: { solved: 3, failed: 0, failed_rows: [] } },
    ),
    { text: "3 points, zip; 3 solved, 0 failed", error: false, refused: `line 9: ${message}` },
  );
  const f = "/w/a.sweep.toml";
  const item = sweepsNode([f], new Map([[f, d as NonNullable<typeof d>]])).children[0];
  assert.strictEqual(item.icon, "warning");
  assert.strictEqual(item.tooltip, `${f}\nline 9: ${message}`);
  assert.strictEqual(item.contextValue, undefined, "no failed rows to copy");
  const clean = sweepsNode([f], new Map([[f, { text: "3 points, zip", error: false }]])).children[0];
  assert.strictEqual(clean.icon, "list-tree");
  assert.strictEqual(clean.tooltip, f);
});

test("T2212: a sweep with a refused Mach value gets a warning", () => {
  const ok = { schema: 1, error: null, sweep: { sampling: { kind: "factorial" } }, points: 3 };
  const message = (m: number, p: string) =>
    `Mach ${m} is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs (point ${p})`;
  const one = sweepDescription({ ...ok, mach_warnings: [{ line: 4, message: message(1.2, "2") }] });
  assert.deepStrictEqual(one, { text: "3 points, factorial", error: false, mach: `line 4: ${message(1.2, "2")}` });
  const two = sweepDescription({
    ...ok,
    mach_warnings: [
      { line: 4, message: message(1.2, "2") },
      { line: 4, message: message(-0.1, "3") },
    ],
  });
  assert.strictEqual(two?.mach, `line 4: ${message(1.2, "2")} (and 1 more)`);
  assert.deepStrictEqual(sweepDescription({ ...ok, mach_warnings: [] }), { text: "3 points, factorial", error: false });
  // With a written CSV's counts as well.
  assert.strictEqual(
    sweepDescription(
      { ...ok, mach_warnings: [{ line: 4, message: message(1.2, "2") }] },
      { summary: { solved: 2, failed: 0, failed_rows: [] } },
    )?.mach,
    `line 4: ${message(1.2, "2")}`,
  );
  const f = "/w/m.sweep.toml";
  const item = sweepsNode([f], new Map([[f, one as NonNullable<typeof one>]])).children[0];
  assert.strictEqual(item.icon, "warning");
  assert.strictEqual(item.tooltip, `${f}\nline 4: ${message(1.2, "2")}`);
});

test("T2363: the tooltip lists the base case's trims the sweep drops", () => {
  const ok = { schema: 1, error: null, sweep: { sampling: { kind: "factorial" } }, points: 3 };
  const note = (v: string) =>
    `Run case 2 trims ${v}; at each point the sweep sets ${v} directly instead, so that trim is dropped.`;
  const one = sweepDescription({ ...ok, dropped_trims: [{ path: "alpha", message: note("alpha") }] });
  assert.deepStrictEqual(one, { text: "3 points, factorial", error: false, trims: note("alpha") });
  const two = sweepDescription({
    ...ok,
    dropped_trims: [
      { path: "alpha", message: note("alpha") },
      { path: "elevator", message: note("elevator") },
    ],
  });
  assert.strictEqual(two?.trims, `${note("alpha")}\n${note("elevator")}`);
  assert.deepStrictEqual(sweepDescription({ ...ok, dropped_trims: [] }), { text: "3 points, factorial", error: false });
  // Kept with a written CSV's counts.
  assert.strictEqual(
    sweepDescription(
      { ...ok, dropped_trims: [{ path: "alpha", message: note("alpha") }] },
      { summary: { solved: 3, failed: 0, failed_rows: [] } },
    )?.trims,
    note("alpha"),
  );
  // Information only: the item keeps its plain icon, the note in its tooltip.
  const f = "/w/m.sweep.toml";
  const item = sweepsNode([f], new Map([[f, one as NonNullable<typeof one>]])).children[0];
  assert.strictEqual(item.icon, "list-tree");
  assert.strictEqual(item.tooltip, `${f}\n${note("alpha")}`);
});

test("T3332: the tooltip says what the base case leaves out", () => {
  const ok = { schema: 1, error: null, sweep: { sampling: { kind: "factorial" } }, points: 3 };
  const plain = { text: "3 points, factorial", error: false };
  const message = "run case 1 has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 0.5";
  const left_out = { line: 3, message };
  const one = sweepDescription({ ...ok, left_out });
  assert.deepStrictEqual(one, { ...plain, trims: message });
  // After the dropped trims.
  const dropped_trims = [{ path: "alpha", message: "trims alpha" }];
  assert.strictEqual(sweepDescription({ ...ok, dropped_trims, left_out })?.trims, `trims alpha\n${message}`);
  // T3940: then what is odd about that case.
  const case_notes = [
    { line: 3, message: "far outside" },
    { line: 3, message: "no body's" },
  ];
  assert.strictEqual(
    sweepDescription({ ...ok, dropped_trims, left_out, case_notes })?.trims,
    `trims alpha\n${message}\nfar outside\nno body's`,
  );
  // T3969: and last the model's surfaces that weaken each other.
  const split_wings = ["In and Out meet"];
  assert.strictEqual(
    sweepDescription({ ...ok, dropped_trims, case_notes, split_wings })?.trims,
    "trims alpha\nfar outside\nno body's\nIn and Out meet",
  );
  // T4058: and a reference size that isn't the model's.
  assert.strictEqual(
    sweepDescription({ ...ok, dropped_trims, split_wings, reference_doubts: ["Sref is 4"] })?.trims,
    "trims alpha\nIn and Out meet\nSref is 4",
  );
  for (const none of [
    {},
    { left_out: null },
    { left_out: {} },
    { case_notes: [] },
    { case_notes: null },
    { split_wings: [] },
    { split_wings: null },
    { reference_doubts: [] },
    { reference_doubts: null },
  ]) {
    assert.deepStrictEqual(sweepDescription({ ...ok, ...none }), plain);
  }
  const f = "/w/m.sweep.toml";
  const item = sweepsNode([f], new Map([[f, one as NonNullable<typeof one>]])).children[0];
  assert.strictEqual(item.icon, "list-tree");
  assert.strictEqual(item.tooltip, `${f}\n${message}`);
});

test("T3096: the tooltip names what the sweep uses", () => {
  const file = "/w/planes/alpha.sweep.toml";
  const answer = { schema: 1, error: null, sweep: { sampling: { kind: "zip" } }, points: 3 };
  const tip = (a: object, summary?: unknown) => {
    const d = sweepDescription({ ...answer, ...a }, summary);
    assert.ok(d);
    return sweepsNode([file], new Map([[file, d]])).children[0].tooltip;
  };
  const files = "model plane.avl, mass none, run plane.run, run case 2";
  const polars = "polars plane.polars, Karman-Tsien, wave drag 0.95";
  const system = "mode system: rate terms, lag along";
  assert.strictEqual(tip({ used_lines: [files] }), `${file}\n${files}`);
  assert.strictEqual(tip({ used_lines: [files, polars] }), `${file}\n${files}\n${polars}`);
  // The notes come after it.
  const trims = [{ path: "alpha", message: "trims alpha" }];
  const failed = { summary: { solved: 2, failed: 1, failed_rows: [3] } };
  assert.strictEqual(
    tip({ used_lines: [files, system], dropped_trims: trims }, failed),
    `${file}\n${files}\n${system}\ntrims alpha\nFailed row of the CSV: 3`,
  );
  // A refused sweep, and an older server's answer, keep the tooltip they had.
  const zero = { line: 9, message: "`expr` of `Cref` divides by zero" };
  assert.strictEqual(tip({ used_lines: null, derived_error: zero }), `${file}\nline 9: ${zero.message}`);
  for (const none of [{}, { used_lines: null }, { used_lines: [] }]) {
    assert.strictEqual(tip(none), file);
  }
});

test("T3506: the names of renamed files in a sweep file", () => {
  /** `text` with the names that `files` change. */
  const after = (file: string, text: string, files: [string, string][], windows = false) => {
    const lines = text.split("\n");
    const renames = files.map(([from, to]) => ({ from, to }));
    for (const { line, from, to, text: name } of sweepRenames(file, text, renames, windows)) {
      lines[line] = lines[line].slice(0, from) + name + lines[line].slice(to);
    }
    return lines.join("\n");
  };
  const sweep = (model: string, more = "") => `# a\n[sweep]\n  model = ${model} # "it"\n${more}`;
  const one: [string, string][] = [["/w/a.avl", "/w/b c.avl"]];
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"a.avl"'), one), sweep('"b c.avl"'));
  assert.strictEqual(after("/w/s.sweep.toml", sweep("'./a.avl'"), one), sweep("'./b c.avl'"));
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"/w/a.avl"'), one), sweep('"/w/b c.avl"'));
  assert.strictEqual(after("/w/v/s.sweep.toml", sweep('"../a.avl"'), one), sweep('"../b c.avl"'));
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"\\u0061.avl"'), one), sweep('"b c.avl"'));
  // Every file of the table, and nothing outside it; names of other files stay.
  const all: [string, string][] = ["avl", "mass", "run", "polars"].map((ext) => [`/w/a.${ext}`, `/w/n.${ext}`]);
  const more = (x: string) =>
    `mass = "${x}.mass"\nrun="${x}.run"\npolars = "${x}.polars"\n[output]\ncsv = "a.run"\nmodel = "a.avl"\n`;
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"a.avl"', more("a")), all), sweep('"n.avl"', more("n")));
  for (const same of ['"aa.avl"', '"v/a.avl"', '"a.avl', '""', '"\\q.avl"']) {
    assert.deepStrictEqual(
      sweepRenames("/w/s.sweep.toml", sweep(same), [{ from: "/w/a.avl", to: "/w/b.avl" }], false),
      [],
    );
  }
  // Into another folder, and back; a folder's own name; the folder that both are in.
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"a.avl"'), [["/w/a.avl", "/w/v/a.avl"]]), sweep('"v/a.avl"'));
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"./v/a.avl"'), [["/w/v/a.avl", "/a.avl"]]), sweep('"../a.avl"'));
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"v/a.avl"'), [["/w/v", "/w/u"]]), sweep('"u/a.avl"'));
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"a.avl"'), [["/w", "/u"]]), sweep('"a.avl"'));
  // The sweep file itself moves, alone and with its model.
  const moved: [string, string] = ["/w/s.sweep.toml", "/u/s.sweep.toml"];
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"a.avl"'), [moved]), sweep('"../w/a.avl"'));
  assert.strictEqual(after("/w/s.sweep.toml", sweep('"a.avl"'), [moved, ["/w/a.avl", "/u/a.avl"]]), sweep('"a.avl"'));
  // Windows: letters of either case, slashes, another drive.
  const [file, old] = ["C:\\w\\s.sweep.toml", "c:\\W\\A.avl"];
  assert.strictEqual(after(file, sweep('"a.avl"'), [[old, "C:\\w\\v\\b.avl"]], true), sweep('"v/b.avl"'));
  assert.strictEqual(after(file, sweep("'v\\a.avl'"), [["C:\\w\\v\\a.avl", old]], true), sweep("'A.avl'"));
  assert.strictEqual(after(file, sweep('"a.avl"'), [[old, "D:\\b.avl"]], true), sweep('"D:/b.avl"'));
});
