// T120: the results panel's tables for the b737 and bd `volar/run` answers
// (crates/volar-lsp/tests/run/*.json, checked against `volar solve --json`
// and `volar derivs --json` in crates/volar-cli/tests/lsp_run.rs).

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { avlNumber } from "../numbers";
import { test } from "node:test";
import { pathToFileURL } from "url";
import type { RunAnswer } from "../commands/report";
import { comparedCases, withPinned } from "../panels/history";
import {
  DRAG_FROM,
  ALL_CASES_TABLE,
  allCasesDifferences,
  allCasesTables,
  errorsText,
  failedCases,
  leastMarginStrip,
  mergedRuns,
  canGoBack,
  caseOfRow,
  trimmedAs,
  withTargets,
  formatNumber,
  levelLabel,
  judgedNumber,
  levelNote,
  LEVEL_MEANINGS,
  MODE_REQUIREMENTS,
  CONVERGENCE_TABLE,
  BY_SURFACE_TABLE,
  DOWNWASH_TABLE,
  PAST_STALL,
  POLARS_TABLE,
  THREE_CHECKS,
  WHOLE_ANGLES_TABLE,
  FORMULAS_TABLE,
  MARGINS_TABLE,
  MODES_TABLE,
  NO_APPARENT_MASS,
  SHEAR_TABLE,
  shearTableTitle,
  STRIPS_TABLE,
  cellDifference,
  csvCell,
  csvFileName,
  allCasesSolveJson,
  rangeCases,
  rangeText,
  extraJsonFiles,
  solveJsonFileName,
  solveJsonText,
  modeLabel,
  modeShapeRows,
  modeShapeTitle,
  movedRoots,
  comparingLine,
  fileNameOf,
  comparisonLine,
  notComparedLine,
  copiedTable,
  resultsCsv,
  resultsMarkdown,
  overdampedLine,
  overdampedNote,
  resultTables,
  orderedResults,
  rowOfCase,
  dcpColumns,
  dcpTableTitle,
  pickedTableTitle,
  numberRuns,
  stripOfRow,
  stripTableSurface,
  stripTableTitle,
  tableMarkdown,
  tableText,
  withDifferences,
  type Results,
  sameModes,
  withDifferenceColumns,
  type Table as ResultTable,
} from "../panels/results-tables";

const FIXTURES = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run");

function load(name: string): RunAnswer {
  return JSON.parse(fs.readFileSync(path.join(FIXTURES, `${name}.json`), "utf8")) as RunAnswer;
}

/** The tables as text: a title line, then one line per row, cells joined by " | ". */
export function dumpResults(r: Results): string {
  return [
    r.heading,
    ...r.tables.flatMap((t) => [`## ${t.title}`, t.columns.join(" | "), ...t.rows.map((row) => row.join(" | "))]),
  ].join("\n");
}

const want = (name: string) =>
  fs
    .readFileSync(path.join(__dirname, "..", "..", "src", "unit-test", "results", `${name}.txt`), "utf8")
    .replace(/\r\n/g, "\n");

test("b737 tables, exact", () => {
  const r = resultTables(load("b737"), 1);
  assert.strictEqual(dumpResults(r) + "\n", want("b737"));
  assert.strictEqual(r.error, null);
  assert.strictEqual(r.stale, false);
});

test("bd tables, exact", () => {
  assert.strictEqual(dumpResults(resultTables(load("bd"), 1)) + "\n", want("bd"));
});

// T3702: `volar solve b737.avl --alpha 8`'s numbers, bd's (within one percent) and plane.avl's at 0.
test("why CLtot is off CLff stands on a hover where it is more than one percent", () => {
  const answer = (alpha: number, CL: number, CLff: number, CDff: number, more = {}): RunAnswer => {
    const a = structuredClone(load("b737")) as unknown as { result: { cases: Record<string, object>[] } };
    const c = a.result.cases[0];
    Object.assign(c.totals, { CL, CLff, CDff });
    Object.assign(c.state, { alpha });
    Object.assign(a.result, more);
    return a as unknown as RunAnswer;
  };
  const table = (a: RunAnswer) => resultTables(a, 1).tables.filter((t) => t.title === "Forces and moments (FT)")[0];
  const b737 = [8, 1.2617414784348489, 1.2760665419408783, 0.05674167738205762] as const;
  const { rows, notes } = table(answer(...b737));
  const said =
    "CLtot, from the forces on the vortices, is -0.0143 (1.1 %) off CLff, from the wake: -0.0079 as AVL's wake " +
    "leaves along the airplane's axis and not along the wind (-CDff sin(alpha)), and -0.0064 from the vortices' " +
    "own flow where a surface bends or is swept. docs/stall.md has the numbers of the samples.";
  assert.deepStrictEqual(
    rows.flatMap(([name], i) => {
      const note = notes?.[i] ?? null;
      return note === null ? [] : [[name, note]];
    }),
    [
      ["CLtot", said],
      ["CLff", said],
    ],
  );
  assert.strictEqual(notes?.length, rows.length);
  // The numbers are docs/stall.md's row.
  const page = fs.readFileSync(path.join(__dirname, "../../../../docs/stall.md"), "utf8");
  assert.ok(page.includes("| b737 | 8 | 1.2761 | 1.2617 | -0.0143 | 0.0000 | -0.0079 | -0.0064 |"));
  // Upside down the lift is negative, and the wake's part up.
  const down = table(answer(-8, -1.2617414784348489, -1.2760665419408783, 0.05674167738205762)).notes;
  assert.match(
    down?.find((n) => n !== null) ?? "",
    / is \+0\.0143 \(1\.1 %\) .* wake: \+0\.0079 as .* and \+0\.0064 from /,
  );
  for (const [a, why] of [
    [answer(4, 0.7937021960843824, 0.7972780100673085, 0.021692598792971092), "b737 at 4 deg"],
    [answer(8, 1.18722200453172, 1.1814688476872486, 0.032170482197239836), "bd at 8 deg"],
    [answer(0, 0.4051958732898762, 0.4049432556175786, 0.002892272798133009), "plane.avl at 0 deg"],
    [answer(0, 0.001, 0, 0), "no lift"],
    [answer(...b737, { force_options: { trailing_legs: true } }), "with the trailing legs' forces"],
    [load("b737"), "the fixture"],
  ] as const) {
    assert.ok(!("notes" in table(a)), why);
  }
});

// T2839: AVL's decimals, but no minus sign on a value that rounds to zero.
test("numbers with AVL's decimals", () => {
  assert.strictEqual(avlNumber(1.16647, 5), "1.16647");
  assert.strictEqual(avlNumber(-1.6e-17, 5), "0.00000");
  for (const d of [1, 2, 5, 6]) {
    const zero = `0.${"0".repeat(d)}`;
    for (const v of [0, -0, 1e-9, -1e-9, -0.49 * 10 ** -d, 0.49 * 10 ** -d]) {
      assert.strictEqual(avlNumber(v, d), zero, `${v}, ${d}`);
      assert.strictEqual(formatNumber(v, d, "avl"), zero, `${v}, ${d}`);
    }
    // The smallest number that shows keeps its sign.
    assert.strictEqual(avlNumber(-0.51 * 10 ** -d, d), `-${zero.slice(0, -1)}1`);
  }
  assert.strictEqual(avlNumber(-1e-9, 0), "0");
  assert.strictEqual(avlNumber(-0.00001, 5), "-0.00001");
  // Six significant digits: only a zero is zero.
  assert.strictEqual(formatNumber(-0, 5, "significant"), "0.00000");
  assert.strictEqual(formatNumber(0, 5, "significant"), "0.00000");
  assert.strictEqual(formatNumber(-1e-9, 5, "significant"), "-1.00000e-9");
  assert.strictEqual(avlNumber(0, 6), "0.000000");
  assert.strictEqual(avlNumber(4.770992030640923, 6), "4.770992");
  assert.strictEqual(avlNumber(-20.20423635781008, 6), "-20.204236");
  assert.strictEqual(avlNumber("NaN", 5), "NaN");
  assert.strictEqual(avlNumber(null, 5), "");
});

test("a failed run: the error, no tables; no derivatives: FT tables only", () => {
  const r = resultTables({ schema: 1, ok: false, result: null, error: "volar solve: x", stale: true }, 9);
  assert.deepStrictEqual(r, { heading: "run case 9", tables: [], error: "volar solve: x", stale: true });
  const b = load("b737");
  const only = resultTables({ ...b, derivatives: null }, 1);
  assert.deepStrictEqual(
    only.tables.map((t) => t.title),
    ["Reference", "Flight state", "Control deflections", "Forces and moments (FT)"],
  );
});

// T1629: bd case 1's modes (crates/volar-lsp/tests/run/bd-modes.json, checked
// against `volar modes --json` in crates/volar-cli/tests/lsp_run.rs) after its
// FT and ST tables, as `volar modes --table` names and orders them.
test("bd modes table, exact", () => {
  const a = { ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer;
  const r = resultTables(a, 1);
  // T3781: the folded table of the textbook's formulas is after it.
  assert.deepStrictEqual(
    r.tables.slice(-2).map((t) => [t.title, t.folded]),
    [
      [MODES_TABLE, undefined],
      [FORMULAS_TABLE, true],
    ],
  );
  assert.strictEqual(dumpResults(r) + "\n", want("bd") + want("bd-modes"));
  const only = resultTables({ schema: 1, ok: true, result: null, error: null, stale: false, modes: { cases: [] } }, 1);
  assert.deepStrictEqual(only.tables, []);
});

// T1890: with `volar modes --conditions`, a condition column after the
// times (before T1907's level columns); bd-modes.json has none.
test("modes table with condition numbers", () => {
  const plain = load("bd-modes") as unknown as { modes: { cases: { modes: { name: string }[] }[] } };
  const conds = [
    1.0832299549056827, 1.1034185972716541, 1.1034185972716541, 2.1731561081865123, 2.1731561081865123,
    168.75947056695864, 6.667517987476048, 6.667517987476048,
  ];
  const with_ = (extra: (i: number) => object) => {
    const modes = plain.modes.cases[0].modes.map((m, i) => ({ ...m, ...extra(i) }));
    const a = { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes }] } } as unknown as RunAnswer;
    const t = resultTables(a, 1).tables.find((x) => x.title === MODES_TABLE);
    assert.ok(t);
    return t;
  };
  const t = with_((i) => ({ condition: conds[i] }));
  assert.deepStrictEqual(t.columns.slice(7), ["t double s", "condition"]);
  assert.deepStrictEqual(
    t.rows.map((r) => r[8]),
    conds.map((c) => formatNumber(c, 4, "avl")),
  );
  const both = with_((i) => ({ condition: conds[i], level: "one" }));
  assert.deepStrictEqual(both.columns.slice(8), ["condition", "level", "CAP (rad/s)^2/g"]);
  const plainTable = resultTables({ ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer, 1);
  assert.ok(!plainTable.tables.find((x) => x.title === MODES_TABLE)?.columns.includes("condition"));
});

// T3758: where wake cores move the neutral point, the words of `volar modes`,
// which crates/volar-cli/tests/lsp_run.rs keeps in the fixture's `note`.
test("the modes table says where wake cores move the neutral point", async () => {
  const fixture = load("vanilla-modes") as unknown as { note: string; modes: Record<string, unknown> };
  const caption = (moved: unknown) => {
    const a = { ...load("bd"), modes: { ...fixture.modes, moved_by_cores: moved } } as unknown as RunAnswer;
    return resultTables(a, 1).tables.find((x) => x.title === MODES_TABLE)?.caption;
  };
  const moved = fixture.modes.moved_by_cores as Record<string, unknown>;
  // T3760: the plots' pages say the same; the root locus, with every case, names it.
  const { coresNote: onPlots } = (await import(
    pathToFileURL(path.resolve(__dirname, "../../media/numbers.js")).href
  )) as { coresNote: (run: unknown, moved: unknown) => string };
  assert.strictEqual(onPlots(1, moved), fixture.note);
  assert.strictEqual(onPlots(null, moved), `run case 1: ${fixture.note}`);
  assert.match(fixture.note, /^H-stab inside the vortex cores of Wing's wake: .* 8\.5 % of Cref forward/);
  assert.strictEqual(caption(moved), fixture.note);
  assert.strictEqual(caption({ ...moved, case: 2 }), `run case 2: ${fixture.note}`);
  assert.match(String(caption({ ...moved, shift: 0.031 })), / 3\.1 % of Cref aft /);
  const two = [...(moved.pairs as unknown[]), { upstream: "Wing", downstream: "Fin" }];
  const start = "H-stab inside the vortex cores of Wing's wake, Fin inside the vortex cores of Wing's wake: they";
  assert.ok(caption({ ...moved, pairs: two })?.startsWith(start));
  assert.strictEqual(
    onPlots(1, { ...moved, pairs: two, shift: 0.031 }),
    caption({ ...moved, pairs: two, shift: 0.031 }),
  );
  // An older program's answer, or a model that has none.
  for (const none of [undefined, null, {}, { ...moved, shift: null }]) {
    assert.strictEqual(caption(none), undefined);
    assert.strictEqual(onPlots(1, none), "");
  }
});

// T1904: the modes table's note when no mode is named spiral or phugoid, as
// `volar modes --table` prints it (crates/volar-cli/tests/modes_coupled_names.rs);
// bd case 1 names both, so its table has none.
// T1911: a table's caption goes with Copy, MD and the report, after the rows;
// bd case 1's modes table has none, so its copies end with the last row.
test("a caption goes with the copies and the report", async () => {
  const plain = load("bd-modes") as unknown as { modes: { cases: { modes: { name: string }[] }[] } };
  const note = 'no mode named spiral (see docs/dynamics.md, "Names in a banked turn")';
  const answer = (drop: string) =>
    ({
      ...load("bd"),
      modes: {
        cases: [{ ...plain.modes.cases[0], modes: plain.modes.cases[0].modes.filter((m) => m.name !== drop) }],
      },
    }) as unknown as RunAnswer;
  const r = resultTables(answer("spiral"), 1);
  const t = r.tables.find((x) => x.title === MODES_TABLE);
  assert.ok(t);
  assert.ok(tableText(t).endsWith(`\n${note}\n`));
  assert.strictEqual(tableText(t), tableText({ ...t, caption: undefined }) + `${note}\n`);
  assert.strictEqual(tableMarkdown(t), tableMarkdown({ ...t, caption: undefined }) + `\n${note}\n`);
  assert.strictEqual(copiedTable(r, t, "text"), tableText(t));
  assert.strictEqual(copiedTable(r, t, "markdown"), tableMarkdown(t));
  assert.ok(resultsMarkdown(r).includes(`\n${note}\n`));
  // T3131: a model without a mass file, after the missing name's note.
  const massless = answer("spiral") as unknown as { modes: Record<string, unknown> };
  massless.modes.no_apparent_mass = true;
  const noted = resultTables(massless as unknown as RunAnswer, 1).tables.find((x) => x.title === MODES_TABLE);
  assert.strictEqual(noted?.caption, `${note}\n${NO_APPARENT_MASS}`);
  // T3882: and a button that writes one.
  assert.deepStrictEqual([noted.massButton, t.massButton], [true, undefined]);
  massless.modes.no_apparent_mass = false;
  const not = resultTables(massless as unknown as RunAnswer, 1).tables.find((x) => x.title === MODES_TABLE);
  assert.strictEqual(not?.caption, note);
  assert.strictEqual("massButton" in not, false);
  // T3784: two oscillations of one name, in the program's own words, after the missing name's note.
  const run = massless as unknown as { modes: { cases: Record<string, unknown>[] } };
  const caption = (same: unknown) => {
    run.modes.cases[0].same_name = same;
    return resultTables(run as unknown as RunAnswer, 1).tables.find((x) => x.title === MODES_TABLE)?.caption;
  };
  const twice = {
    name: "dutch_roll",
    frequencies: [0.24, 1.07],
    off_by: [4.49, 0.23],
    nearest: 2,
    note: "2 oscillations",
  };
  assert.strictEqual(caption([twice]), `${note}\n2 oscillations`);
  assert.strictEqual(caption([twice, { ...twice, note: "3 more" }]), `${note}\n2 oscillations\n3 more`);
  for (const nothing of [undefined, null, [], [{}], "2 oscillations"]) {
    assert.strictEqual(caption(nothing), note);
  }
  // T3568: a run case without gravity, or without density either; the plots' pages say the same.
  const {
    inertiaNote,
    inertiaNotes,
    massNote,
    zeroNote: onPlots,
    zeroNotes,
  } = (await import(pathToFileURL(path.resolve(__dirname, "../../media/numbers.js")).href)) as {
    inertiaNote: (run: unknown, odd: unknown) => string;
    inertiaNotes: (cases: { case: number; odd_inertia?: string }[]) => string;
    massNote: (result: unknown) => string;
    zeroNote: (run: unknown, zero: unknown) => string;
    zeroNotes: (cases: { case: number; zero?: string[] }[]) => string;
  };
  const page = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md";
  for (const [zero, what] of [
    [["gravity"], "gravity is"],
    [["density"], "density is"],
    [["density", "gravity"], "density and its gravity are"],
  ] as const) {
    const still = answer("spiral") as unknown as { modes: { cases: Record<string, unknown>[] } };
    still.modes.cases[0].zero = zero;
    const said = resultTables(still as unknown as RunAnswer, 1).tables.find((x) => x.title === MODES_TABLE)?.caption;
    const want = `run case 1: its ${what} zero, so this is not how the airplane flies; see ${page}`;
    assert.strictEqual(said, `${note}\n${want}`);
    assert.strictEqual(onPlots(1, zero), want);
  }
  assert.deepStrictEqual([onPlots(1, undefined), onPlots(1, [])], ["", ""]);
  // T3937: and one whose inertias no solid body has.
  const why = "Iyy 4 is over Ixx + Izz = 3, which no body's is";
  const odd = answer("spiral") as unknown as { modes: { cases: Record<string, unknown>[] } };
  odd.modes.cases[0].odd_inertia = why;
  const oddCaption = resultTables(odd as unknown as RunAnswer, 1).tables.find((x) => x.title === MODES_TABLE)?.caption;
  assert.strictEqual(oddCaption, `${note}\nrun case 1: ${why}`);
  assert.deepStrictEqual(
    [why, "", undefined, null, 3].map((x) => inertiaNote(2, x)),
    [`run case 2: ${why}`, "", "", "", ""],
  );
  const o = (run: number) => ({ case: run, odd_inertia: why });
  assert.strictEqual(inertiaNotes([{ case: 1 }]), "");
  assert.strictEqual(inertiaNotes([{ case: 1 }, o(2)]), `run case 2: ${why}`);
  assert.strictEqual(inertiaNotes([o(1), { case: 2 }, o(3)]), `run case 1: ${why} (1 more case too)`);
  // T3884: and a model without a mass file.
  assert.strictEqual(massNote({ no_apparent_mass: true }), NO_APPARENT_MASS);
  assert.deepStrictEqual([{}, undefined, null, { no_apparent_mass: false }].map(massNote), ["", "", "", ""]);
  // The root locus has every case: the first that lacks one, and how many more do.
  const g = (run: number) => ({ case: run, zero: ["gravity"] });
  assert.strictEqual(zeroNotes([{ case: 1 }]), "");
  assert.strictEqual(zeroNotes([{ case: 1 }, g(2)]), onPlots(2, ["gravity"]));
  assert.strictEqual(zeroNotes([g(1), g(2)]), `${onPlots(1, ["gravity"])} (1 more case too)`);
  assert.strictEqual(zeroNotes([g(1), g(2), g(3)]), `${onPlots(1, ["gravity"])} (2 more cases too)`);
  // Two caption lines, each its own line (text) or paragraph (Markdown).
  const two = { ...t, caption: "first\nsecond" };
  assert.ok(tableText(two).endsWith("\nfirst\nsecond\n"));
  assert.ok(tableMarkdown(two).endsWith("|\n\nfirst\n\nsecond\n"));
  // bd case 1 names every mode: no caption, no extra lines.
  const full = resultTables({ ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer, 1);
  const ft = full.tables.find((x) => x.title === MODES_TABLE);
  assert.ok(ft && ft.caption === undefined);
  assert.ok(tableText(ft).endsWith(`${ft.rows[ft.rows.length - 1].join("\t")}\n`));
  assert.ok(!resultsMarkdown(full).includes("no mode named"));
  // T1916: Export CSV writes the note after the modes rows, one quoted cell.
  const csv = resultsCsv(r);
  const lastRow = t.rows[t.rows.length - 1].map(csvCell).join(",");
  assert.ok(csv.includes(`${lastRow}\r\n${csvCell(note)}\r\n`), csv);
  assert.strictEqual(csvCell(note), `"${note.replace(/"/g, '""')}"`);
  // The export is the plain one plus that line.
  const bare = resultsCsv({ ...r, tables: r.tables.map((x) => (x === t ? { ...x, caption: undefined } : x)) });
  assert.strictEqual(csv.split(`${csvCell(note)}\r\n`).length, 2);
  assert.strictEqual(csv.replace(`${csvCell(note)}\r\n`, ""), bare);
  assert.ok(!resultsCsv(full).includes("no mode named"));
});

test("modes table shows how far aft the CG can move", () => {
  const plain = load("bd-modes") as unknown as { modes: { cases: object[] } };
  const caption = (more: object) => {
    const a = { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], ...more }] } } as unknown as RunAnswer;
    return resultTables(a, 1).tables.find((x) => x.title === MODES_TABLE)?.caption;
  };
  // An older volar gives no margin.
  assert.strictEqual(caption({}), undefined);
  const m = { offset: 1.598701, offset_cref: 0.1598701, xcg: 4.998701, frequency: 0, destabilizing: true };
  assert.strictEqual(
    caption({ cg_margin: m }),
    "CG margin: 1.5987 aft (0.1599 Cref), to Xcg = 4.9987; past it one more mode is unstable",
  );
  assert.strictEqual(
    caption({ cg_margin: { ...m, frequency: 0.3, destabilizing: false } }),
    "CG margin: 1.5987 aft (0.1599 Cref), to Xcg = 4.9987; past it one fewer oscillation is unstable",
  );
  // T3833: which mode it is.
  for (const [mode, destabilizing, past] of [
    ["phugoid", true, "the phugoid is unstable"],
    ["dutch_roll", false, "the Dutch roll is stable"],
    [null, true, "one more mode is unstable"],
  ] as const) {
    assert.strictEqual(
      caption({ cg_margin: { ...m, mode, destabilizing } }),
      `CG margin: 1.5987 aft (0.1599 Cref), to Xcg = 4.9987; past it ${past}`,
    );
  }
  assert.strictEqual(caption({ cg_margin: null }), "CG margin: no change in stability up to one Cref aft");
});

// T3791: vanilla trimmed to a lift of 0.4 by its elevator
// (crates/volar-lsp/tests/run/vanilla-trim-convergence.json); docs/cli-recipes.md has the command.
test("T3791: the trim's own mesh error stands below the state's", () => {
  type Fixture = { convergence: unknown; trimConvergence: { moved: { name: string }[] } };
  const { convergence, trimConvergence } = load("vanilla-trim-convergence") as unknown as Fixture;
  const table = (again: unknown, state: unknown = convergence) =>
    resultTables({ ...load("bd"), convergence: state, trimConvergence: again } as RunAnswer, 1).tables.find(
      (t) => t.title === CONVERGENCE_TABLE,
    );
  const today = [
    ["CLtot", "0.4000000", "0.4049535", "0.4099070", "-0.0099070", "-2.42"],
    ["CDind", "0.0046269", "0.0044348", "0.0042427", "0.0003842", "+9.06"],
  ];
  const zero = "0.0000000";
  const both = table(trimConvergence);
  assert.deepStrictEqual(both?.rows, [
    ...today,
    ["alpha, trimmed again", "-0.7001035", "-0.6890043", "-0.6779050", "-0.0221985", "-"],
    ["aileron, trimmed again", zero, zero, zero, zero, "-"],
    ["elevator, trimmed again", "7.7081634", "6.8881084", "6.0680534", "1.6401100", "-"],
    ["rudder, trimmed again", zero, zero, zero, zero, "-"],
    ["CLtot, trimmed again", "0.4000000", "0.4000000", "0.4000000", zero, "0.00"],
    ["CDind, trimmed again", "0.0046269", "0.0041682", "0.0037094", "0.0009174", "+24.73"],
  ]);
  const [state, trim, ...more] = (both?.caption ?? "").split("\n");
  assert.match(trim, /^Trimmed again: .* \(volar trim --trim-convergence\)$/);
  assert.strictEqual(more.length, 0);
  // Nothing moved, no trim on the finer mesh, or an older program: the state's rows alone.
  for (const none of [{ ...trimConvergence, moved: [] }, null, undefined, {}, { moved: "alpha" }]) {
    assert.deepStrictEqual(table(none)?.rows, today);
    assert.strictEqual(table(none)?.caption, state);
  }
  assert.strictEqual(table(null, null), undefined);
});

test("T2827: the mesh convergence table is volar solve --convergence's block", () => {
  const with_ = (convergence: unknown) => resultTables({ ...load("bd"), convergence } as RunAnswer, 1).tables;
  // bd's case 1; docs/cli-recipes.md shows the text command's numbers.
  const c = {
    CL: {
      mesh: 0.699999999999992,
      twice: 0.6912014815715292,
      extrapolated: 0.6824029631430664,
      error: 0.017597036856925596,
    },
    CDind: {
      mesh: 0.011312314065879663,
      twice: 0.011055911326603603,
      extrapolated: 0.010799508587327544,
      error: 0.0005128054785521197,
    },
  };
  const tables = with_(c);
  const i = tables.findIndex((t) => t.title === CONVERGENCE_TABLE);
  assert.strictEqual(tables[i - 1].title, "Forces and moments (FT)");
  assert.deepStrictEqual(tables[i].columns, [
    "",
    "this mesh",
    "twice the counts",
    "extrapolated",
    "this mesh is off by",
    "%",
  ]);
  assert.deepStrictEqual(tables[i].rows, [
    ["CLtot", "0.7000000", "0.6912015", "0.6824030", "0.0175970", "+2.58"],
    ["CDind", "0.0113123", "0.0110559", "0.0107995", "0.0005128", "+4.75"],
  ]);
  // Below the estimate, and one with no percentage of zero.
  const low = with_({
    CL: { mesh: 0.98, twice: 0.99, extrapolated: 1, error: -0.02 },
    CDind: { mesh: 0, twice: 0, extrapolated: 0, error: 0 },
  });
  assert.deepStrictEqual(
    low[i].rows.map((r) => r[5]),
    ["-2.00", "-"],
  );
  // Not asked for, or refused: the other tables alone.
  const plain = resultTables(load("bd"), 1).tables;
  for (const none of [undefined, null, {}]) {
    assert.deepStrictEqual(with_(none), plain);
  }
});

test("T3245: the whole angles table is volar trim --whole-angles' block", () => {
  // docs/cli-recipes.md's block: b737 at CL 1 with its flap at 10 degrees.
  const page = fs.readFileSync(path.join(__dirname, "..", "..", "..", "..", "docs", "cli-recipes.md"), "utf8");
  const [, after] = page.split(/Trimmed with the controls turned by their whole angles.*\r?\n\r?\n.*\r?\n/);
  const lines = after.split(/\r?\n/);
  const block = lines.slice(0, lines.indexOf("```")).map((l) => l.trim().split(/\s+/));
  assert.strictEqual(block.length, 13);
  const of = (column: number) => {
    const value = (name: string) => Number(block.find((r) => r[0] === name)?.[column]);
    const total = (k: string) => value(k === "CDind" ? k : `${k}tot`);
    return {
      state: { alpha: value("alpha"), beta: 0, "pb/2V": 0, "qc/2V": -1e-17, "rb/2V": 0 },
      controls: ["slat", "flap", "aileron", "elevator", "rudder"].map((name) => ({ name, deflection: value(name) })),
      totals: Object.fromEntries(["CL", "CY", "CD", "CDind", "Cl", "Cm", "Cn"].map((k) => [k, total(k)])),
    };
  };
  const plain = load("bd") as unknown as { result: { cases: Record<string, unknown>[] } };
  plain.result.cases[0] = { ...plain.result.cases[0], ...of(1) };
  const with_ = (wholeAngles: unknown) => resultTables({ ...plain, wholeAngles } as unknown as RunAnswer, 1).tables;
  const tables = with_(of(2));
  const i = tables.findIndex((t) => t.title === WHOLE_ANGLES_TABLE);
  assert.strictEqual(tables[i - 1].title, "Forces and moments (FT)");
  assert.deepStrictEqual(tables[i].columns, ["", "AVL's", "whole angles", "difference", "%"]);
  // The block's numbers are rounded, so their differences are off by a unit of the last digit at most.
  const near = (a: string, b: string) => (Math.abs(Number(a) - Number(b)) < 1.5e-7 ? b : a);
  assert.deepStrictEqual(
    tables[i].rows.map((r, k) => [...r.slice(0, 3), near(r[3], block[k][3]), r[4]]),
    block.map((r) => [...r.slice(0, 4), r.length > 4 ? r[4].replace("(", "") : "-"]),
  );
  // A sideslip and a roll have their rows, and round-off none.
  const flown = of(2);
  flown.state = { ...flown.state, beta: 5, "pb/2V": 0.05, "rb/2V": 4e-8 };
  assert.deepStrictEqual(
    with_(flown)
      [i].rows.slice(0, 4)
      .map((r) => r[0]),
    ["alpha", "beta", "pb/2V", "slat"],
  );
  // Not asked for, or refused: the other tables alone.
  for (const none of [undefined, null, {}]) {
    assert.deepStrictEqual(with_(none), resultTables(plain as unknown as RunAnswer, 1).tables);
  }
});

test("T3903: each check's table leads to what to do about it, and its copies stay as they are", () => {
  const plain = load("bd");
  const off = { mesh: 1, twice: 0.99, extrapolated: 0.98, error: 0.02 };
  const whole = (plain as unknown as { result: { cases: Record<string, unknown>[] } }).result.cases[0];
  const checked = { ...plain, convergence: { CL: off, CDind: off }, wholeAngles: whole } as unknown as RunAnswer;
  const led = (a: RunAnswer) =>
    resultTables(a, 1)
      .tables.filter((t) => t.more !== undefined)
      .map((t) => [t.title, t.more]);
  assert.deepStrictEqual(led(plain), []);
  assert.deepStrictEqual(led(checked), [
    [CONVERGENCE_TABLE, THREE_CHECKS],
    [WHOLE_ANGLES_TABLE, THREE_CHECKS],
  ]);
  // The strips': where any is past its critical Mach number, under the table that counts them.
  const fast = load("b737-critical");
  assert.deepStrictEqual(led(fast), [[STRIPS_TABLE, THREE_CHECKS]]);
  const slow = structuredClone(fast) as unknown as { result: { cases: { critical_mach_strips: number[] }[] } };
  slow.result.cases[0].critical_mach_strips = [];
  assert.deepStrictEqual(led(slow as unknown as RunAnswer), []);
  // T4038: and the All cases table, when its column is shown and a case has any.
  const all = (answers: (RunAnswer | null)[], columns = ["CL", "past Mcr"]) =>
    allCasesTables(
      answers.map((answer, i) => ({ n: i + 1, answer })),
      "avl",
      undefined,
      [],
      columns,
    );
  const more = (r: Results) => r.tables.map((t) => t.more);
  const under = slow as unknown as RunAnswer;
  assert.deepStrictEqual(more(all([under, fast])), [THREE_CHECKS]);
  assert.deepStrictEqual(more(all([under, plain, null])), [undefined]);
  assert.deepStrictEqual(more(all([fast], ["CL"])), [undefined]);
  // Each page has the heading, whose link GitHub spells in small letters with hyphens.
  for (const { url } of [THREE_CHECKS, PAST_STALL]) {
    const [page, heading] = url.split("/VOLAR/blob/main/")[1].split("#");
    const text = fs.readFileSync(path.join(__dirname, "..", "..", "..", "..", page), "utf8");
    const headings = [...text.matchAll(/^## (.+?)\r?$/gm)].map((m) => m[1].toLowerCase().replace(/ /g, "-"));
    assert.strictEqual(headings.filter((h) => h === heading).length, 1, url);
  }
  // The copied and the saved tables are those without the link.
  for (const r of [resultTables(checked, 1), resultTables(fast, 1), all([under, fast])]) {
    assert.ok(more(r).some((m) => m !== undefined));
    const bare = { ...r, tables: r.tables.map((t) => ({ ...t, more: undefined })) };
    assert.strictEqual(resultsCsv(r), resultsCsv(bare));
    assert.strictEqual(resultsMarkdown(r), resultsMarkdown(bare));
    for (const as of ["text", "markdown"] as const) {
      assert.deepStrictEqual(
        r.tables.map((t) => copiedTable(r, t, as)),
        bare.tables.map((t) => copiedTable(bare, t, as)),
      );
    }
    assert.ok(!resultsMarkdown(r).includes(THREE_CHECKS.url) && !resultsCsv(r).includes(THREE_CHECKS.url));
  }
});

test("T3274: what each surface and body adds to the derivatives, and the listing's own as their sum", () => {
  type Slopes = Record<string, number>;
  type Case = { derivatives: Slopes; by_surface?: { name: string; derivatives: Slopes }[] };
  const columns = ["CLa", "Cma", "Cmq", "CYb", "Clb", "Cnb", "Clp", "Cnr"];
  for (const [name, parts, moves] of [
    ["bd", ["WING", "Horizontal tail", "Vertical tail", "Fuse pod"], ["-344.22", "20.49", "0.00", "-0.21"]],
    [
      "b737",
      ["Wing", "Stab", "Fin", "Fuselage H", "Fuselage V Bottom", "Fuselage V Top", "Nacelle"],
      ["-61.21", "63.59", "0.00", "-30.86", "0.00", "0.00", "-10.74"],
    ],
  ] as [string, string[], string[]][]) {
    const answer = load(name);
    const one = (answer as unknown as { derivatives: { cases: Case[] } }).derivatives.cases[0];
    const { tables } = resultTables(answer, 1);
    const at = tables.findIndex((t) => t.title === BY_SURFACE_TABLE);
    assert.strictEqual(tables[at - 1].title, "Stability");
    const t = tables[at];
    assert.deepStrictEqual(t.columns, ["", ...columns, "Xnp % Cref"]);
    // T3276: the percentages of the program's text.
    assert.deepStrictEqual(
      t.rows.map((r) => r[9]),
      [...moves, ""],
    );
    assert.deepStrictEqual(
      t.rows.map((r) => r[0]),
      [...parts, "all of them"],
    );
    const st = tables.find((x) => x.title === "Stability derivatives (ST)");
    columns.forEach((key, c) => {
      const cells = t.rows.map((r) => r[c + 1]);
      for (const cell of cells) {
        assert.match(cell, /^-?\d+\.\d{6}$/);
        assert.notStrictEqual(cell, "-0.000000");
      }
      // Each part is the program's number, and they add up to the last row.
      one.by_surface?.forEach((p, k) => {
        assert.ok(Math.abs(Number(cells[k]) - p.derivatives[key]) < 5.1e-7, `${name} ${key} ${p.name}`);
      });
      const sum = cells.slice(0, -1).reduce((a, x) => a + Number(x), 0);
      assert.ok(Math.abs(sum - Number(cells.at(-1))) < 5.1e-7 * cells.length, `${name} ${key}: ${sum}`);
      // The last row reads as the listing's table does.
      const row = st?.rows.find((r) => r[0] === key.slice(0, 2));
      assert.ok(row?.includes(cells.at(-1) ?? ""), `${name} ${key}: ${cells.at(-1)}`);
    });
    // Without a neutral point, or none without the part (an airplane with one surface): "-".
    const other = structuredClone(answer) as unknown as { derivatives: { cases: Record<string, unknown>[] } };
    const odd = other.derivatives.cases[0];
    const of = () => resultTables(other as unknown as RunAnswer, 1).tables[at].rows.map((r) => r[9]);
    const [first, ...rest] = odd.by_surface as object[];
    odd.by_surface = [{ ...first, neutral_point_without: null }, ...rest];
    assert.deepStrictEqual(of(), ["-", ...moves.slice(1), ""]);
    odd.neutral_point = null;
    assert.deepStrictEqual(of(), [...moves.map(() => "-"), ""]);
    // An answer without the parts (an older program's) has no such table.
    delete one.by_surface;
    const without = resultTables(answer, 1).tables.map((x) => x.title);
    assert.deepStrictEqual(
      without,
      tables.map((x) => x.title).filter((x) => x !== BY_SURFACE_TABLE),
    );
  }
});

test("T3250: the downwash table has the averages of the program's numbers at each surface behind another one", () => {
  type Wash = { surfaces: number[][]; bodies: number[]; onset: number[]; controls: number[] };
  type Strip = { Xle: number; Yle: number; Zle: number; area: number; chord: number; normalwash: Wash };
  type Surface = { name: string; image_of: number | null; chordwise: number; strips: Strip[] };
  type Run = { surfaces: Surface[]; downwash: Record<string, unknown>[]; reference: { Bref: number } };
  const text = fs.readFileSync(path.join(FIXTURES, "b737-downwash.json"), "utf8");
  const run = (JSON.parse(text) as { cases: Run[] }).cases[0];
  const table = (run: unknown) => {
    const answer = { schema: 1, ok: true, result: { cases: [run] }, error: null, stale: false };
    return resultTables(answer as unknown as RunAnswer, 1).tables.find((t) => t.title === DOWNWASH_TABLE);
  };
  const b737 = run.surfaces;
  const names = b737.map((f) => f.name);
  const t = table(run);
  assert.deepStrictEqual(t?.columns, ["", "average deg", "lowest", "highest"]);
  // The wing lies behind the nacelles, the tail and the fin behind both. Both halves of a surface read the
  // same, and nothing flows through the fin without a sideslip.
  assert.deepStrictEqual([...new Set(t.rows.map((r) => r[0].split(" from ")[0]))], ["Wing", "Stab"]);
  // Each row against the plain sums over the surface's vortices.
  const seen: string[] = [];
  // T3254: each source's average along the chord of every strip, the image's as its original's.
  const alongSpan = new Map<string, number[]>();
  for (const at of ["Wing", "Stab", "Fin"]) {
    const strips = b737[names.indexOf(at)].strips;
    const pair = (name: string) => names.flatMap((n, k) => (n === name || n === `${name} (YDUP)` ? [k] : []));
    const sources: [string, (w: Wash) => number[][]][] = [
      ["the flight speed", (w) => [w.onset]],
      ["the controls", (w) => [w.controls]],
      ...names
        .filter((n) => !n.endsWith("(YDUP)") && n !== at)
        .map((n): [string, (w: Wash) => number[][]] => [n, (w) => pair(n).map((k) => w.surfaces[k])]),
      ["the bodies", (w) => [w.bodies]],
      ["itself", (w) => pair(at).map((k) => w.surfaces[k])],
    ];
    let total = 0;
    for (const [name, lists] of sources) {
      const degrees = strips.map(
        (s) =>
          (lists(s.normalwash)
            .flat()
            .reduce((a, b) => a + b, 0) /
            s.normalwash.onset.length) *
          (180 / Math.PI),
      );
      const area = strips.reduce((a, s) => a + s.area, 0);
      const mean = strips.reduce((a, s, k) => a + s.area * degrees[k], 0) / area;
      total += mean;
      const want = [mean, Math.min(...degrees), Math.max(...degrees)];
      const row = t.rows.find((r) => r[0] === `${at} from ${name}`);
      if (row === undefined) {
        assert.ok(
          want.every((v) => Math.abs(v) < 5.1e-4),
          `${at} from ${name}: ${want.join()}`,
        );
        continue;
      }
      seen.push(row[0]);
      alongSpan.set(row[0], degrees);
      row.slice(1).forEach((cell, k) => {
        assert.match(cell, /^-?\d+\.\d{3}$/);
        assert.ok(Math.abs(Number(cell) - want[k]) < 5.1e-4, `${row.join(" ")}: ${want.join()}`);
      });
    }
    // No flow goes through the surface.
    assert.ok(Math.abs(total) < 1e-9, String(total));
  }
  assert.deepStrictEqual(
    t.rows.map((r) => r[0]),
    seen,
  );
  assert.strictEqual(
    dumpResults({ heading: "b737", tables: [t], error: null, stale: false }) + "\n",
    want("b737-downwash"),
  );
  // T3254: a click on a row charts both halves' strips from tip to tip, each dot's row its strip's.
  assert.strictEqual(alongSpan.size, 11);
  t.rows.forEach(([name], i) => {
    const at = name.split(" from ")[0];
    const chart = t.charts?.[i];
    const { points, dots } = { points: t.points?.[i] ?? [], dots: chart?.dots ?? [] };
    const plain = { label: name, axes: { x: "2y/Bref", y: "flow deg" }, dots: [] };
    // T3891: the wing starts at the sides of the fuselage, the tail's halves meet.
    assert.deepStrictEqual({ ...chart, dots: [] }, at === "Wing" ? { ...plain, gap: 26 } : plain);
    const degrees = alongSpan.get(name) ?? [];
    assert.deepStrictEqual([points.length, dots.length], [2 * degrees.length, 2 * degrees.length]);
    assert.strictEqual(new Set(dots.map((d) => `${d.table} ${d.row}`)).size, dots.length);
    points.forEach(([x, y], k) => {
      const { table, row } = dots[k];
      const half = b737.find((f) => `Strips: ${f.name}` === table);
      assert.ok(half !== undefined && [at, `${at} (YDUP)`].includes(half.name), table);
      assert.strictEqual(x, (2 * half.strips[row].Yle) / run.reference.Bref);
      assert.ok(k === 0 || x > points[k - 1][0], "from the left tip to the right one");
      // Level flight: the image's strips see what the original's do, in the same order.
      assert.ok(Math.abs(y - degrees[row]) < 1e-9, `${name} ${table} ${row}: ${y} ${degrees[row]}`);
    });
    // The program's own lowest and highest strip.
    const { lowest, highest } = run.downwash[i];
    const values = points.map((p) => p[1]);
    assert.ok(Math.abs(Math.min(...values) - Number(lowest)) < 1e-9);
    assert.ok(Math.abs(Math.max(...values) - Number(highest)) < 1e-9);
  });
  // A half with rows of its own (a sideslip) is charted by itself; a fin along z.
  const rowOf = (surface: string, from: string) => ({ surface, from, average: 0, lowest: 0, highest: 0 });
  const apart = table({
    ...run,
    downwash: [rowOf("Stab", "Wing"), rowOf("Stab (YDUP)", "Wing"), rowOf("Fin", "Stab")],
  });
  const tables = (i: number) => new Set(apart?.charts?.[i].dots?.map((d) => d.table));
  assert.deepStrictEqual([0, 1, 2].map(tables), [
    new Set(["Strips: Stab"]),
    new Set(["Strips: Stab (YDUP)"]),
    new Set(["Strips: Fin"]),
  ]);
  assert.deepStrictEqual(
    [0, 1, 2].map((i) => [apart?.points?.[i]?.length, apart?.charts?.[i].axes.x]),
    [
      [15, "2y/Bref"],
      [15, "2y/Bref"],
      [11, "z"],
    ],
  );
  const fin = b737[names.indexOf("Fin")].strips.map((s) => s.Zle);
  assert.deepStrictEqual(
    apart?.points?.[2]?.map((p) => p[0]),
    [...fin].sort((a, b) => a - b),
  );
  // T3891: so has a tail moved out to the sides of a body two pieces, but not for less than a strip.
  const out = (by: number) =>
    b737.map((f) => ({ ...f, strips: f.strips.map((s) => ({ ...s, Yle: s.Yle + Math.sign(s.Yle) * by })) }));
  const inner = Math.min(...b737[names.indexOf("Stab")].strips.map((s) => s.Yle));
  const gaps = [3, inner / 4].map((by) => table({ ...run, surfaces: out(by), downwash: [rowOf("Stab", "Wing")] }));
  assert.deepStrictEqual(
    gaps.map((g) => [g?.charts?.[0].gap, g?.points?.[0]?.length]),
    [
      [15, 30],
      [undefined, 30],
    ],
  );
  // Without the strips' numbers, a span or names of their own there is no chart, and no word of one.
  const bare = b737.map((f) => ({ ...f, strips: f.strips.map(({ area, chord }) => ({ area, chord })) }));
  const alike = b737.map((f) => ({ ...f, name: "Stab" }));
  const none = [{ surfaces: bare }, { surfaces: [] }, { surfaces: null }, { reference: {} }, { surfaces: alike }];
  for (const less of none) {
    const plain = table({ ...run, ...less });
    assert.strictEqual(plain?.rows.length, 11);
    assert.deepStrictEqual([plain.points, plain.charts], [undefined, undefined]);
    assert.ok(plain.caption?.includes("--elements=normalwash)") && !plain.caption.includes("Click"));
  }
  // Round-off reads 0, and a number that the JSON can't hold as it does.
  const odd = { surface: "Stab", from: "Wing", average: -4.9e-4, lowest: "NaN", highest: 12.3456 };
  assert.deepStrictEqual(table({ ...run, downwash: [odd] })?.rows, [["Stab from Wing", "0.000", "NaN", "12.346"]]);
  // Nothing to tell, for either reason.
  const nothing = [null, []].map((downwash) => table({ ...run, downwash }));
  assert.deepStrictEqual(
    nothing.map((x) => [x?.rows, x?.caption]),
    [
      [[], "Nothing upstream: no surface of this model lies behind another one"],
      [[], "Every source reads 0 at the surfaces that lie behind another one"],
    ],
  );
  // A run that didn't ask has no table.
  assert.ok(!resultTables(load("vanilla-strip-table"), 1).tables.some((x) => x.title === DOWNWASH_TABLE));
});

test("modes table notes a missing spiral or phugoid", () => {
  const plain = load("bd-modes") as unknown as { modes: { cases: { modes: { name: string }[] }[] } };
  const table = (drop: string[]) => {
    const modes = plain.modes.cases[0].modes.filter((m) => !drop.includes(m.name));
    const a = { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes }] } } as unknown as RunAnswer;
    return resultTables(a, 1).tables.find((x) => x.title === MODES_TABLE);
  };
  assert.strictEqual(table([])?.caption, undefined);
  assert.strictEqual(
    table(["spiral"])?.caption,
    'no mode named spiral (see docs/dynamics.md, "Names in a banked turn")',
  );
  assert.strictEqual(
    table(["phugoid"])?.caption,
    'no mode named phugoid (see docs/dynamics.md, "Names in a banked turn")',
  );
  assert.strictEqual(
    table(["spiral", "phugoid"])?.caption,
    'no mode named phugoid or spiral (see docs/dynamics.md, "Names in a banked turn")',
  );
  // The rows are the plain table's without the dropped modes.
  assert.strictEqual(table(["spiral"])?.rows.length, (table([])?.rows.length ?? 0) - 1);
});

// T1907: with `volar modes --levels`, the modes table adds each mode's level
// and the short period's CAP; without levels it keeps its 8 columns.
test("modes table with levels", () => {
  const plain = load("bd-modes") as unknown as { modes: { cases: { modes: { name: string }[] }[] } };
  const names = ["one", "two", "three", "worse"];
  const modes = plain.modes.cases[0].modes.map((m, i) => ({
    ...m,
    level: names[i % 4],
    ...(m.name === "short_period" ? { cap: 16.86711063593468, n_alpha: 8.1, pair_level: "three" } : {}),
  }));
  const a = { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes }] } } as unknown as RunAnswer;
  const t = resultTables(a, 1).tables.find((x) => x.title === MODES_TABLE);
  assert.ok(t);
  assert.deepStrictEqual(t.columns.slice(8), ["level", "CAP (rad/s)^2/g"]);
  assert.deepStrictEqual(
    t.rows.map((r) => [r[0], ...r.slice(8)]),
    modes.map((m, i) => [t.rows[i][0], ["1", "2", "3", "worse"][i % 4], m.name === "short_period" ? "16.8671" : "-"]),
  );
  assert.ok(modes.some((m) => m.name === "short_period"));
  const before = resultTables({ ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer, 1);
  assert.strictEqual(before.tables.find((x) => x.title === MODES_TABLE)?.columns.length, 8);
  // The plain table's 8 columns are unchanged.
  assert.deepStrictEqual(
    t.rows.map((r) => r.slice(0, 8)),
    before.tables.find((x) => x.title === MODES_TABLE)?.rows,
  );
  // T1914: the answer's levels name their category and class first.
  const named = {
    ...a,
    modes: { ...(a.modes as object), levels: { category: "A", class: "IIL" } },
  } as unknown as RunAnswer;
  assert.deepStrictEqual(
    resultTables(named, 1)
      .tables.find((x) => x.title === MODES_TABLE)
      ?.caption?.split("\n"),
    [
      "MIL-F-8785C levels, category A, class II-L",
      "short period: n/alpha 8.1000 g/rad, pair level 3 (the worse of its damping level and its CAP frequency level)",
    ],
  );
  // T1910: the short period's n/alpha and pair level under the table.
  assert.strictEqual(
    t.caption,
    "short period: n/alpha 8.1000 g/rad, pair level 3 (the worse of its damping level and its CAP frequency level)",
  );
  // T2756: two real roots as one motion, or one of them growing.
  const note = (m: Parameters<typeof overdampedNote>[0]) => overdampedNote(m, (x) => x.toFixed(4));
  const roots = (a: number, b: number) => [
    { name: "short_period", re: a, im: 0 },
    { name: "roll", re: -9, im: 0 },
    { name: "short_period", re: b, im: 0 },
  ];
  assert.strictEqual(
    note(roots(-2, -8)),
    "; its two real roots are judged as one motion: frequency 4.0000 rad/s, damping ratio 1.2500",
  );
  assert.strictEqual(note(roots(-8, -2)), note(roots(-2, -8)));
  assert.strictEqual(
    note(roots(-8, 0.5)),
    "; one of its two real roots grows (past the maneuver point), so it has no CAP",
  );
  // T3086: a root at exactly zero.
  assert.strictEqual(note(roots(-8, 0)), "; one of its two real roots is zero, so it has no CAP");
  // T3026: without the levels, in the words of `volar modes --table`.
  const line = (...re: [number, number]) =>
    overdampedLine(
      re.map((x) => ({ name: "short_period", re: x, im: 0 })),
      (x) => x.toFixed(4),
    );
  assert.equal(
    line(-8, -2),
    "short period: two real roots, as one motion: frequency 4.0000 rad/s, damping ratio 1.2500",
  );
  assert.equal(line(-8, 2), "short period: two real roots, one of which grows (past the maneuver point): no frequency");
  for (const [a, b] of [
    [0, -1],
    [-1, 0],
    [0, 0],
  ]) {
    assert.equal(line(a, b), "short period: two real roots, one of which is zero: no frequency");
  }
  assert.equal(overdampedLine([{ name: "short_period", re: -1, im: 2 }], String), null);
  // T3370: a Dutch roll's, under the table of the run too, beside the short period's.
  const withDutch = (a: number, b: number): Record<string, unknown>[] => [
    ...roots(-8, -2),
    { name: "dutch_roll", re: a, im: 0 },
    { name: "dutch_roll", re: b, im: 0 },
  ];
  for (const [a, b, want] of [
    [-3, -12, "Dutch roll: two real roots, as one motion: frequency 6.0000 rad/s, damping ratio 1.2500"],
    [-3, 12, "Dutch roll: two real roots, one of which grows: no frequency"],
    [-3, 0, "Dutch roll: two real roots, one of which is zero: no frequency"],
  ] as const) {
    assert.equal(
      overdampedLine(withDutch(a, b), (x) => x.toFixed(4), "dutch_roll"),
      want,
    );
    assert.equal(
      overdampedLine(withDutch(a, b), (x) => x.toFixed(4)),
      line(-8, -2),
    );
    const run = { modes: { cases: [{ case: 1, modes: withDutch(a, b) }] } } as unknown as Parameters<
      typeof resultTables
    >[0];
    const lines =
      resultTables(run, 1)
        .tables.find((x) => x.title === MODES_TABLE)
        ?.caption?.split("\n") ?? [];
    assert.deepEqual(lines.slice(-2), [line(-8, -2), want]);
  }
  assert.equal(overdampedLine(roots(-8, -2), String, "dutch_roll"), null);
  assert.strictEqual(note(roots(-2, -8).slice(0, 2)), "");
  assert.strictEqual(
    note([
      { name: "short_period", re: -2, im: 1 },
      { name: "short_period", re: -2, im: -1 },
    ]),
    "",
  );
  let pair = 0;
  const split = modes.map((m) => (m.name === "short_period" ? { ...m, re: pair++ === 0 ? -2 : -8, im: 0 } : m));
  assert.strictEqual(
    resultTables(
      { ...a, modes: { ...(a.modes as object), cases: [{ modes: split }] } } as unknown as RunAnswer,
      1,
    ).tables.find((x) => x.title === MODES_TABLE)?.caption,
    `${t.caption}${note(roots(-2, -8))}`,
  );
  // T2732: the Dutch roll's |phi/beta| under it, and the limits it raised.
  for (const [rise, tail] of [
    [[0, 0, 0], ""],
    [
      [0.1204, 0.0774, 0.0344],
      " (over 20 (rad/s)^2 with the frequency squared, it raises the damping times frequency limits of Levels 1, 2 and 3 by 0.1204, 0.0774 and 0.0344 rad/s)",
    ],
  ] as const) {
    const rolls = modes.map((m) =>
      m.name === "dutch_roll" ? { ...m, roll_sideslip: 1.25, damping_frequency_rise: rise } : m,
    );
    const table = resultTables(
      { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes: rolls }] } } as unknown as RunAnswer,
      1,
    ).tables.find((x) => x.title === MODES_TABLE);
    assert.strictEqual(table?.caption?.split("\n").pop(), `Dutch roll: |phi/beta| 1.2500${tail}`);
    assert.strictEqual(table?.caption?.split("\n").length, 2);
  }
  // T2742: with omega^2 |phi/beta|: suprad's run case 5 (over 20) and case 1.
  for (const [ratio, product, rise, want] of [
    [
      0.36564083311684636,
      28.611012791032984,
      [0.12055417907446177, 0.07749911511929684, 0.034444051164131934],
      "|phi/beta| 0.3656, omega^2 |phi/beta| 28.6110 (rad/s)^2 (over 20 it raises the damping times frequency limits of Levels 1, 2 and 3 by 0.1206, 0.0775 and 0.0344 rad/s)",
    ],
    [
      0.3585804102255385,
      4.937872920713975,
      [0, 0, 0],
      "|phi/beta| 0.3586, omega^2 |phi/beta| 4.9379 (rad/s)^2 (over 20 it would raise the damping times frequency limits)",
    ],
  ] as const) {
    const more = { roll_sideslip: ratio, omega2_phi_beta: product, damping_frequency_rise: rise };
    const rolls = modes.map((m) => (m.name === "dutch_roll" ? { ...m, ...more } : m));
    const table = resultTables(
      { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes: rolls }] } } as unknown as RunAnswer,
      1,
    ).tables.find((x) => x.title === MODES_TABLE);
    assert.strictEqual(table?.caption?.split("\n").pop(), `Dutch roll: ${want}`);
  }
  // With a missing spiral too, both notes, the missing name first.
  const noSpiral = modes.filter((m) => m.name !== "spiral");
  const both = resultTables(
    { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes: noSpiral }] } } as unknown as RunAnswer,
    1,
  ).tables.find((x) => x.title === MODES_TABLE);
  assert.deepStrictEqual(both?.caption?.split("\n"), [
    'no mode named spiral (see docs/dynamics.md, "Names in a banked turn")',
    "short period: n/alpha 8.1000 g/rad, pair level 3 (the worse of its damping level and its CAP frequency level)",
  ]);
  // T3048: a spiral joined to the roll mode is not missing.
  const joined = modes
    .filter((m) => m.name !== "roll")
    .map((m) => (m.name === "spiral" ? { ...m, name: "roll_spiral" } : m));
  const joinedTable = resultTables(
    { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes: joined }] } } as unknown as RunAnswer,
    1,
  ).tables.find((x) => x.title === MODES_TABLE);
  assert.deepStrictEqual(joinedTable?.caption?.split("\n"), both?.caption?.split("\n").slice(1));
  assert.strictEqual(levelLabel(undefined), "-");
  assert.strictEqual(levelLabel("two"), "2");
});

test("mode names", () => {
  assert.deepStrictEqual(
    ["short_period", "phugoid", "dutch_roll", "roll", "spiral", "roll_spiral", "heave_like", 3].map(modeLabel),
    ["short period", "phugoid", "Dutch roll", "roll", "spiral", "roll-spiral", "heave like", "3"],
  );
});

// T3111: the tables of a surface without vortex elements say why its loads
// are 0, in the 3D view's words (the fixture's `notes`, the server's own).
test("strip tables of surfaces without vortex elements, exact", () => {
  type Run = { notes: (string | null)[]; surfaces: { name: string }[] };
  const runs = load("empty-strips") as unknown as Record<string, Run>;
  const captions = (surfaces: unknown, kappa?: number) => {
    const critical = { state: { Mach: 0.5 }, critical_mach_strips: [], near_critical_strips: [] };
    const cases = [{ surfaces, ...(kappa === undefined ? {} : critical) }];
    return resultTables({ schema: 1, ok: true, error: null, stale: false, result: { kappa, cases } } as never, 1)
      .tables.filter((t) => t.title.startsWith("Strips"))
      .map((t) => t.caption ?? null);
  };
  const tail = runs["tail-last"];
  assert.deepStrictEqual(tail.notes, [
    null,
    null,
    "surface `Tail` has no vortex elements (Nchordwise is below 1): it carries no load, as in AVL",
  ]);
  assert.deepStrictEqual(captions(tail.surfaces), [tail.notes[2], ...tail.notes]);
  // With the line on the critical Mach numbers' factor after it.
  const factor = "Critical Mach numbers for technology factor 0.95 (volar.technologyFactor)";
  const joined = `${tail.notes[2]}\n${factor}`;
  assert.deepStrictEqual(captions(tail.surfaces, 0.95), [joined, factor, factor, joined]);
  const all = runs["all-empty"];
  assert.deepStrictEqual(captions(all.surfaces), [all.notes[0], ...all.notes]);
  assert.match(String(all.notes[0]), /^no surface has vortex elements/);
  // An image's note names its surface, once above; an older program says nothing.
  const image = { ...tail.surfaces[2], name: "Tail (YDUP)" };
  const both = [...tail.surfaces, image];
  assert.deepStrictEqual(captions(both), [tail.notes[2], ...tail.notes, tail.notes[2]]);
  const old = tail.surfaces.map((f) => ({ ...f, chordwise: undefined }));
  assert.deepStrictEqual(captions(old), [null, null, null, null]);
});

// T1626: vanilla case 1's strip tables (crates/volar-lsp/tests/run/
// vanilla-strip-table.json, checked against `volar solve --json` in
// crates/volar-cli/tests/lsp_run.rs; it has no x_cp, so that column is blank).
test("vanilla strip tables, exact", () => {
  const r = resultTables(load("vanilla-strip-table"), 1);
  // The fixture holds only the surfaces, so the other tables are blank.
  const strips = { ...r, tables: r.tables.filter((t) => t.title.startsWith("Strips: ")) };
  assert.deepStrictEqual(
    strips.tables.map((t) => [t.title, t.rows.length]),
    [
      ["Strips: Wing", 12],
      ["Strips: Wing (YDUP)", 12],
      ["Strips: H-stab", 6],
      ["Strips: H-stab (YDUP)", 6],
      ["Strips: V-stab", 5],
    ],
  );
  assert.deepStrictEqual(r.tables.slice(-5), strips.tables, "the strip tables come last");
  assert.strictEqual(stripTableTitle("Fin"), "Strips: Fin");
  assert.strictEqual(dumpResults(strips) + "\n", want("vanilla-strips"));
  // Each row as AVL 3.52 printed it (reference/outputs/vanilla/text/fs-1.txt),
  // all but the centre of pressure, which the fixture leaves out.
  const fs1 = fs
    .readFileSync(
      path.resolve(FIXTURES, "..", "..", "..", "..", "reference", "outputs", "vanilla", "text", "fs-1.txt"),
      "utf8",
    )
    .split(/\r?\n/);
  const avl: string[][][] = [];
  for (let i = 0; i < fs1.length; i++) {
    if (/^\s+j\s+Xle\s+Yle/.test(fs1[i])) {
      const rows: string[][] = [];
      for (let k = i + 1; k < fs1.length && /^\s+\d+\s/.test(fs1[k]); k++) {
        rows.push(fs1[k].trim().split(/\s+/));
      }
      avl.push(rows);
    }
  }
  assert.strictEqual(avl.length, 5);
  // Equal numbers as printed; a printed -0.0000 equals 0.0000 (the sign of
  // a strip force that is rounding noise, as on the fin, is not compared).
  strips.tables.forEach((t, i) => {
    assert.strictEqual(t.rows.length, avl[i].length, t.title);
    t.rows.forEach((r, k) => {
      for (let c = 0; c < 14; c++) {
        assert.ok(
          Number(r[c]) === Number(avl[i][k][c]),
          `${t.title} row ${k + 1} column ${c}: ${r[c]} vs ${avl[i][k][c]}`,
        );
      }
    });
  });
});

test("T3862: a strip without lift has no center of pressure", () => {
  type Strip = Record<string, number>;
  const run = load("vanilla-strip-table") as unknown as { result: { cases: { surfaces: { strips: Strip[] }[] }[] } };
  const { surfaces } = run.result.cases[0];
  const fin = surfaces[surfaces.length - 1].strips;
  // The fin of case 1, at no sideslip: a lift of 1e-17, and a C.P. that differs from machine to machine.
  surfaces.forEach((f) => f.strips.forEach((s) => (s.xcp = f.strips === fin ? -3.06 : 0.3125)));
  const shown = (format: "avl" | "significant") =>
    resultTables(run as unknown as RunAnswer, 1, format)
      .tables.filter((t) => t.title.startsWith("Strips: "))
      .map((t) => [...new Set(t.rows.map((r) => r[t.columns.indexOf("C.P.x/c")]))]);
  assert.deepStrictEqual(shown("avl"), [["0.313"], ["0.313"], ["0.313"], ["0.313"], ["-"]]);
  assert.deepStrictEqual(shown("significant"), [["0.312500"], ["0.312500"], ["0.312500"], ["0.312500"], ["-"]]);
  // With a little lift, as at a sideslip, it has one.
  fin.forEach((s) => (s.cl = -1e-6));
  assert.deepStrictEqual(shown("avl")[4], ["-3.060"]);
});

// T1620: the Copy button's text (tab-separated, as the panel shows the
// cells) and the Export CSV file.
test("bd FT and ST tables copied as text, exact", () => {
  const r = resultTables(load("bd"), 1);
  const text = (title: string) => {
    const t = r.tables.find((x) => x.title === title);
    assert.ok(t, title);
    return tableText(t);
  };
  assert.strictEqual(text("Forces and moments (FT)"), want("bd-ft"));
  assert.strictEqual(text("Stability derivatives (ST)") + text("Control derivatives (ST, per degree)"), want("bd-st"));
});

test("b737 CSV: the heading, then one block per table with its headings", () => {
  const r = resultTables(load("b737"), 1);
  const csv = resultsCsv(r);
  assert.ok(csv.endsWith("\r\n"));
  const [first, ...blocks] = csv.split("\r\n\r\n");
  assert.strictEqual(first, csvCell(r.heading));
  assert.strictEqual(blocks.length, r.tables.length);
  const heads = blocks.map((b) => b.split("\r\n").slice(0, 2));
  assert.deepStrictEqual(heads, [
    ["Reference", ",value"],
    ["Flight state", ",value"],
    ["Control deflections", ",deflection"],
    ["Forces and moments (FT)", ",value"],
    ["Stability derivatives (ST)", ",alpha,beta,roll rate p,pitch rate q,yaw rate r"],
    ['"Control derivatives (ST, per degree)"', ",CL,CD,CY,Cl,Cm,Cn,CDff,e"],
    ["Stability", ",value"],
    [BY_SURFACE_TABLE, ",CLa,Cma,Cmq,CYb,Clb,Cnb,Clp,Cnr,Xnp % Cref"],
  ]);
  // Every row, cell for cell (no row cell of b737 needs quotes).
  blocks.forEach((b, i) => {
    const lines = b.replace(/\r\n$/, "").split("\r\n");
    const { caption } = r.tables[i];
    if (caption !== undefined) {
      assert.strictEqual(lines.pop(), csvCell(caption));
    }
    assert.deepStrictEqual(
      lines.slice(2).map((l) => l.split(",")),
      r.tables[i].rows.map((row) => [...row]),
      r.tables[i].title,
    );
  });
});

test("CSV quoting and the export's file name", () => {
  assert.strictEqual(csvCell("Plane Vanilla, run case 1"), '"Plane Vanilla, run case 1"');
  assert.strictEqual(csvCell('a "b"'), '"a ""b"""');
  assert.strictEqual(csvCell("x\ny"), '"x\ny"');
  assert.strictEqual(csvCell("-0.00000"), "-0.00000");
  const csv = resultsCsv({
    heading: "h",
    tables: [{ title: "T, 1", columns: ["", "v"], rows: [["a,b", "1"]] }],
    error: null,
    stale: false,
  });
  assert.strictEqual(csv, 'h\r\n\r\n"T, 1"\r\n,v\r\n"a,b",1\r\n');
  assert.strictEqual(csvFileName("/x/y/bd.avl", 1), "bd-case-1.csv");
  assert.strictEqual(csvFileName("C:\\x\\b737.avl", 12), "b737-case-12.csv");
  assert.strictEqual(csvFileName("", 2), "volar-case-2.csv");
  // T1645: the report's file name.
  assert.strictEqual(csvFileName("/x/bd.avl", 2, "md"), "bd-case-2.md");
  // T1729: the All cases table.
  assert.strictEqual(csvFileName("/x/bd.avl", null), "bd-all-cases.csv");
  assert.strictEqual(csvFileName("", null, "md"), "volar-all-cases.md");
});

test("T1818: Save JSON's file name and text match the solve schema", () => {
  assert.strictEqual(solveJsonFileName("/x/y/bd.avl", 2), "bd-case-2.volar-solve.json");
  assert.strictEqual(solveJsonFileName("C:\\x\\b737.avl", 12), "b737-case-12.volar-solve.json");
  // The name matches package.json's jsonValidation pattern for the solve schema.
  const pkg = JSON.parse(fs.readFileSync(path.resolve(__dirname, "..", "..", "package.json"), "utf8"));
  const solve = pkg.contributes.jsonValidation.find((v: { url: string }) => v.url.endsWith("/solve.schema.json"));
  assert.strictEqual(solve.fileMatch, "*.volar-solve.json");
  const schema = JSON.parse(
    fs.readFileSync(path.resolve(FIXTURES, "..", "..", "..", "..", "docs", "schema", "solve.schema.json"), "utf8"),
  );
  for (const name of ["bd", "bd-2", "b737"]) {
    const answer = load(name);
    const text = solveJsonText(answer);
    assert.ok(text !== undefined && text.endsWith("}\n"), name);
    const saved = JSON.parse(text) as Record<string, unknown>;
    // As the answer came (JSON has no -0: a negative zero is saved as 0).
    assert.deepStrictEqual(saved, JSON.parse(JSON.stringify(answer.result)), name);
    for (const key of schema.required as string[]) {
      assert.ok(key in saved, `${name}: ${key}`);
    }
    for (const key of Object.keys(saved)) {
      assert.ok(key in schema.properties, `${name}: ${key} is not in the schema`);
    }
  }
  // No JSON object: nothing to save.
  const failed: RunAnswer = { schema: 1, ok: false, result: null, error: "boom", stale: false };
  assert.strictEqual(solveJsonText(failed), undefined);
  assert.strictEqual(solveJsonText({ ...failed, result: [1] }), undefined);
  assert.strictEqual(solveJsonText(null), undefined);
});

test("T1819: Save JSON's derivatives and modes files, each for its schema", () => {
  const pkg = JSON.parse(fs.readFileSync(path.resolve(__dirname, "..", "..", "package.json"), "utf8"));
  const patterns = (pkg.contributes.jsonValidation as { fileMatch: string }[]).map((v) => v.fileMatch);
  const matches = (file: string) =>
    patterns.filter((p) => new RegExp(`^${p.replace(/[.]/g, "\\.").replace("*", ".*")}$`).test(file));
  const schemaOf = (n: string) =>
    JSON.parse(
      fs.readFileSync(path.resolve(FIXTURES, "..", "..", "..", "..", "docs", "schema", `${n}.schema.json`), "utf8"),
    ) as { required: string[] };
  const bd = load("bd");
  const files = extraJsonFiles(bd, "/x/bd-case-1.volar-solve.json");
  assert.deepStrictEqual(
    files.map((f) => f.path),
    ["/x/bd-case-1.volar-derivs.json"],
  );
  assert.deepStrictEqual(matches("bd-case-1.volar-derivs.json"), ["*.volar-derivs.json"]);
  const derivs = JSON.parse(files[0].text) as Record<string, unknown>;
  assert.deepStrictEqual(derivs, JSON.parse(JSON.stringify(bd.derivatives)));
  for (const key of schemaOf("derivs").required) {
    assert.ok(key in derivs, key);
  }
  // A run with modes: its modes file too (the fixture holds only the
  // modes table; the CLI tests check volar modes --json against its schema).
  const modes = { ...bd, modes: load("bd-modes").modes };
  const both = extraJsonFiles(modes, "C:/y/plane.json");
  assert.deepStrictEqual(
    both.map((f) => f.path),
    ["C:/y/plane.volar-derivs.json", "C:/y/plane.volar-modes.json"],
  );
  assert.deepStrictEqual(matches("plane.volar-modes.json"), ["*.volar-modes.json"]);
  assert.deepStrictEqual(JSON.parse(both[1].text), modes.modes);
  // Neither: nothing more to write.
  assert.deepStrictEqual(extraJsonFiles({ ...bd, derivatives: undefined }, "/x/a.volar-solve.json"), []);
  assert.deepStrictEqual(extraJsonFiles(null, "/x/a.volar-solve.json"), []);
});

// T1621: a re-run of bd case 1 with a changed state, compared with the run
// before it: the changed cells show their change in the panel's format,
// every other cell is blank.
test("differences between two bd runs, exact", () => {
  const before = load("bd");
  const now = JSON.parse(JSON.stringify(before)) as RunAnswer;
  const c = (now.result as { cases: Record<string, Record<string, unknown>>[] }).cases[0];
  c.state.alpha = 3.0;
  c.totals.CL = 0.75;
  c.totals.CD = 0.02;
  const d = (now.derivatives as { cases: { derivatives: Record<string, number> }[] }).cases[0].derivatives;
  d.CLa = 5.7;
  const r = withDifferences(resultTables(now, 1), resultTables(before, 1));
  assert.strictEqual(r.compared, true);
  const changed: string[] = [];
  for (const t of r.tables) {
    assert.ok(t.diffs);
    assert.strictEqual(t.diffs.length, t.rows.length);
    t.diffs.forEach((row, i) => {
      assert.strictEqual(row.length, t.rows[i].length);
      row.forEach((x, j) => {
        if (x !== "") {
          changed.push(`${t.title} / ${t.rows[i][0]} / ${t.columns[j]}: ${t.rows[i][j]} ${x}`);
        }
      });
    });
  }
  assert.deepStrictEqual(changed, [
    "Flight state / Alpha / value: 3.00000 +0.22401",
    "Forces and moments (FT) / CLtot / value: 0.75000 +0.05000",
    "Forces and moments (FT) / CDtot / value: 0.02000 -0.00831",
    "Stability derivatives (ST) / CL / alpha: 5.700000 +0.025492",
    "Derivatives by surface / all of them / CLa: 5.700000 +0.025492",
  ]);
  // The same run twice: no differences.
  const same = withDifferences(resultTables(before, 1), resultTables(before, 1));
  assert.ok(same.tables.every((t) => t.diffs?.every((row) => row.every((x) => x === ""))));
});

// T2974: the rows Only changes leaves: vanilla against itself, and against
// a version of it with one strip's cl past the last digit shown and another's below it.
test("Only changes keeps the rows whose shown numbers differ", async () => {
  const f = (await import(pathToFileURL(path.join(__dirname, "..", "..", "media", "results-filter.js")).href)) as {
    changedRows(t: ResultTable): number[];
  };
  const left = (r: Results) => r.tables.flatMap((t) => f.changedRows(t).map((i) => `${t.title} / ${t.rows[i][0]}`));
  const now = resultTables(load("vanilla-strip-table"), 1);
  assert.ok(now.tables.some((t) => t.strips === true));
  const same = withDifferences(now, now);
  assert.deepStrictEqual(left(same), []);
  assert.ok(same.tables.every((t) => t.unlike === undefined));
  const edited = load("vanilla-strip-table");
  type Case = { surfaces: { strips: { number: number; cl: number }[] }[] };
  const strips = (edited.result as { cases: Case[] }).cases[0].surfaces[0].strips;
  strips[2].cl += 0.001;
  // Shown with 4 decimals: the shown number, off by less than half of the last one.
  strips[4].cl = Number(strips[4].cl.toFixed(4)) + 1e-5;
  const before = resultTables(edited, 1);
  const want = [`${stripTableTitle("Wing")} / ${strips[2].number}`];
  assert.deepStrictEqual(left(withDifferences(now, before)), want);
  assert.deepStrictEqual(left(withDifferences(now, before, "relative")), want);
  // A row, or a whole table, that only this run has stays; so does a cell that is a number in one run only.
  const of = (title: string, rows: string[][]) => ({ title, columns: ["", "a", "b"], rows });
  const results = (...tables: ResultTable[]): Results => ({ heading: "h", tables, error: null, stale: false });
  const r = withDifferences(
    results(
      of("T", [
        ["same", "1.0", "x"],
        ["new", "1.0", "x"],
        ["was none", "2.0", "x"],
        ["is none", "-", "x"],
        ["words", "1.0", "y"],
        ["minus zero", "-0.0", "x"],
      ]),
      of("U", [["only here", "1.0", "x"]]),
    ),
    results(
      of("T", [
        ["same", "1.0", "x"],
        ["was none", "-", "x"],
        ["is none", "2.0", "x"],
        ["words", "1.0", "x"],
        ["minus zero", "0.0", "x"],
      ]),
    ),
  );
  assert.deepStrictEqual(r.tables[0].unlike, [1, 2, 3, 4]);
  assert.deepStrictEqual(left(r), ["T / new", "T / was none", "T / is none", "T / words", "U / only here"]);
  // Sorted with its rows.
  const sorted = orderedResults(r, new Map([["T", [5, 4, 3, 2, 1, 0]]]));
  assert.deepStrictEqual(sorted.tables[0].unlike, [1, 2, 3, 4]);
  const turned = orderedResults(r, new Map([["T", [1, 0, 5, 2, 3, 4]]]));
  assert.deepStrictEqual(turned.tables[0].unlike, [0, 3, 4, 5]);
  // A mode more than before is one, too.
  const modes = (rows: string[][]) => results({ title: MODES_TABLE, columns: ["mode", "real", "imag"], rows });
  const m = withDifferences(modes([["roll", "-1", "0"], ["roll", "-2", "0"]]), modes([["roll", "-2", "0"]])); // prettier-ignore
  assert.deepStrictEqual(f.changedRows(m.tables[0]), [0]);
});

test("cell differences: sign, decimals, blanks", () => {
  assert.strictEqual(cellDifference("1.00000", "0.99000"), "+0.01000");
  assert.strictEqual(cellDifference("-0.00000", "0.00000"), "");
  assert.strictEqual(cellDifference("0.000004", "0.000001"), "+0.000003");
  assert.strictEqual(cellDifference("0.10000", "0.100004"), "");
  assert.strictEqual(cellDifference("1.23457e+6", "1.23e+6"), "+4.57e+3");
  // T2901: counts.
  assert.deepStrictEqual(
    [
      ["13", "12"],
      ["12", "1300"],
      ["12", "12"],
      ["2", "1.5"],
      ["2.0", "1"],
    ].map(([now, was]) => cellDifference(now, was)),
    ["+1", "-1288", "", "+0.500", "+1.0"],
  );
  assert.strictEqual(cellDifference("NaN", "1.0"), "");
  assert.strictEqual(cellDifference("", "1.0"), "");
  assert.strictEqual(cellDifference("short period", "1.0"), "");
  // A table, row or column the earlier run lacks: blank.
  const t = (title: string, columns: string[], rows: string[][]) => ({ title, columns, rows });
  const now = {
    heading: "h",
    error: null,
    stale: false,
    tables: [
      t(
        "A",
        ["", "x", "y"],
        [
          ["r", "2.0", "3.0"],
          ["s", "1.0", "1.0"],
        ],
      ),
      t("B", ["", "x"], [["r", "1.0"]]),
    ],
  };
  const before = { heading: "h", error: null, stale: false, tables: [t("A", ["", "y"], [["r", "1.0"]])] };
  assert.deepStrictEqual(
    withDifferences(now, before).tables.map((x) => x.diffs),
    [
      [
        ["", "", "+2.0"],
        ["", "", ""],
      ],
      [["", ""]],
    ],
  );
});

// T1632: the Strips table (a row per surface) above the folded strip
// tables; its CL on Sref and on the surface's own area as AVL 3.52 printed
// them (reference/outputs/vanilla/text/fs-1.txt, CLsurf twice per surface).
test("vanilla Strips table, exact and as AVL printed it", () => {
  const r = resultTables(load("vanilla-strip-table"), 1);
  const i = r.tables.findIndex((t) => t.title === STRIPS_TABLE);
  assert.strictEqual(i, r.tables.length - 6, "just above the 5 strip tables");
  const t = r.tables[i];
  assert.strictEqual(t.folded, undefined);
  assert.ok(r.tables.slice(i + 1).every((x) => x.folded === true && x.title.startsWith("Strips: ")));
  assert.ok(r.tables.slice(0, i).every((x) => x.folded === undefined));
  assert.deepStrictEqual(t.columns, ["surface", "strips", "CL (Sref)", "CL (Ssurf)"]);
  assert.deepStrictEqual(t.rows, [
    ["Wing", "12", "0.54522", "1.22526"],
    ["Wing (YDUP)", "12", "0.54522", "1.22526"],
    ["H-stab", "6", "0.03802", "0.48881"],
    ["H-stab (YDUP)", "6", "0.03802", "0.48881"],
    ["V-stab", "5", "0.00000", "0.00000"],
  ]);
  const cl = fs
    .readFileSync(
      path.resolve(FIXTURES, "..", "..", "..", "..", "reference", "outputs", "vanilla", "text", "fs-1.txt"),
      "utf8",
    )
    .split(/\r?\n/)
    .flatMap((l) => /^\s+CLsurf\s+=\s+(\S+)/.exec(l)?.[1] ?? []);
  assert.strictEqual(cl.length, 10);
  // Equal as printed numbers (AVL's -0.00000 equals 0.00000 at this noise).
  assert.deepStrictEqual(
    t.rows.flatMap((row) => [Number(row[2]), Number(row[3])]).map((x) => x + 0),
    cl.map((x) => Number(x) + 0),
  );
});

// T3778: greff has both symmetry planes on.
test("T3778: the control derivatives have the right slopes of CDff and e, AVL's in the hover", () => {
  type Case = { controls: Record<string, unknown>[]; trefftz_slopes?: unknown };
  const answer = load("greff-slopes") as unknown as { derivatives: { cases: Case[] } };
  const table = (a: unknown) =>
    resultTables(a as RunAnswer, 1).tables.find((t) => t.title === "Control derivatives (ST, per degree)");
  const t = table(answer);
  assert.ok(t);
  const last = (rows: readonly (readonly string[])[]) => rows.map((r) => [r[0], ...r.slice(-2)]);
  assert.deepStrictEqual(t.columns.slice(-2), ["CDff", "e"]);
  assert.deepStrictEqual(last(t.rows), [
    ["flap1", "0.000149", "0.119860"],
    ["flap2", "0.000287", "0.044194"],
    ["flap3", "0.000193", "-0.164054"],
  ]);
  assert.deepStrictEqual(t.notes, [
    "AVL lists CDff -0.000773 and e 1.827226",
    "AVL lists CDff -0.000466 and e 1.438145",
    "AVL lists CDff 0.000082 and e 0.041188",
  ]);
  assert.match(t.caption ?? "", /^CDff and e: .* both symmetry planes on AVL's listing has others/);
  // With one plane, or from an older program, the listed ones and no word.
  const one = structuredClone(answer);
  delete one.derivatives.cases[0].trefftz_slopes;
  const plain = table(one);
  assert.deepStrictEqual(last(plain?.rows ?? []), [
    ["flap1", "-0.000773", "1.827226"],
    ["flap2", "-0.000466", "1.438145"],
    ["flap3", "0.000082", "0.041188"],
  ]);
  assert.deepStrictEqual([plain?.caption, plain?.notes], [undefined, undefined]);
  // Every other column is the listed one in both.
  const rest = (rows: readonly (readonly string[])[] | undefined) => rows?.map((r) => r.slice(0, -2));
  assert.deepStrictEqual(rest(t.rows), rest(plain?.rows));
});

// T3786: testdes has five design variables and no control.
test("T3786: the design variables' derivatives have a table of their own", () => {
  type Slope = { name: string; CDff: number; e: number };
  type Case = { controls: unknown[]; designs: Record<string, number>[]; trefftz_slopes?: { designs: Slope[] } };
  const answer = load("testdes-designs") as unknown as { derivatives: { cases: Case[] } };
  const titles = (a: unknown) => resultTables(a as RunAnswer, 1).tables.map((t) => t.title);
  assert.ok(!titles(answer).includes("Control derivatives (ST, per degree)"));
  const table = (a: unknown) =>
    resultTables(a as RunAnswer, 1).tables.find((t) => t.title === "Design variable derivatives (ST, per unit)");
  const t = table(answer);
  assert.ok(t);
  assert.deepStrictEqual(t.columns, ["", "CL", "CD", "CY", "Cl", "Cm", "Cn", "CDff", "e"]);
  const { designs } = answer.derivatives.cases[0];
  assert.deepStrictEqual(
    t.rows,
    designs.map((k) => [k.name, ...t.columns.slice(1).map((c) => k[c].toFixed(6).replace(/^-(0\.0+)$/, "$1"))]),
  );
  assert.deepStrictEqual(
    t.rows.map((r) => [r[0], r[1], r[5]]),
    [
      ["Des1", "0.023094", "-0.009125"],
      ["Des2", "0.033186", "-0.020723"],
      ["Des3", "0.014984", "-0.013971"],
      ["Des4", "0.004279", "-0.004645"],
      ["Des5", "0.000516", "-0.000585"],
    ],
  );
  assert.deepStrictEqual([t.caption, t.notes], [undefined, undefined]);
  // With both symmetry planes on the right slopes of CDff and e, as the controls'.
  const both = structuredClone(answer);
  both.derivatives.cases[0].trefftz_slopes = {
    designs: designs.map((k, i) => ({ name: String(k.name), CDff: i / 1000, e: -i })),
  };
  const right = table(both);
  assert.deepStrictEqual(right?.rows[2].slice(-2), ["0.002000", "-2.000000"]);
  assert.strictEqual(right.notes?.length, 5);
  assert.match(right.caption ?? "", /^CDff and e: /);
  // A model without design variables has no such table.
  assert.ok(!titles(load("b737")).includes("Design variable derivatives (ST, per unit)"));
});

// T3781: `volar modes --closed-forms`' numbers, folded under the modes table.
test("T3859: 6 significant digits show no round-off, and small numbers that are real", () => {
  const shown = (a: RunAnswer, title: string) => {
    const t = resultTables(a, 1, "significant").tables.find((x) => x.title === title);
    assert.ok(t, title);
    return t.rows;
  };
  const titles = [
    "Flight state",
    "Control deflections",
    "Forces and moments (FT)",
    "Stability derivatives (ST)",
    "Control derivatives (ST, per degree)",
  ];
  let zeros = 0;
  for (const name of ["b737", "bd", "bd-2"]) {
    for (const title of titles) {
      for (const cell of shown(load(name), title).flatMap((r) => r.slice(1))) {
        const x = Number(cell);
        assert.ok(cell === "" || x === 0 || Math.abs(x) > 1e-12, `${name}, ${title}: ${cell}`);
        zeros += x === 0 ? 1 : 0;
      }
    }
  }
  assert.ok(zeros > 60, `${zeros} zeros`);
  // The limit is 1e-12 of the table's greatest number, 5 here.
  const edited = load("bd") as unknown as { derivatives: { cases: { derivatives: Record<string, number> }[] } };
  const all = edited.derivatives.cases[0].derivatives;
  for (const k of Object.keys(all)) {
    all[k] = k.startsWith("C") ? 5 : all[k];
  }
  Object.assign(all, { CLa: 5.1e-12, CLb: -4.9e-12, CLp: 5e-9, CLq: -5.1e-12 });
  assert.deepStrictEqual(shown(edited as unknown as RunAnswer, "Stability derivatives (ST)")[0], [
    "CL",
    "5.10000e-12",
    "0.00000",
    "5.00000e-9",
    "-5.10000e-12",
    "5.00000",
  ]);
  // A mode's shape: bd's roll has no pitching in it.
  const shape = resultTables(load("bd-mode-shapes"), 1, "significant").tables.filter((t) => / shape: /.test(t.title));
  assert.strictEqual(shape.length, 8);
  for (const size of shape.flatMap((t) => t.rows.map((r) => Number(r[1])))) {
    assert.ok(size === 0 || size > 1e-12, String(size));
  }
});

test("T3861: nor do the strips' and shear tables, each quantity measured over all surfaces", () => {
  const cells = (a: RunAnswer, title: RegExp) =>
    resultTables(a, 1, "significant")
      .tables.filter((t) => title.test(t.title))
      .flatMap((t) => t.rows.flatMap((r) => r.map((x, k) => ({ x: Number(x), column: t.columns[k], title: t.title }))));
  for (const [name, title, zeros] of [
    ["b737-critical", /^Strips: Fin$/, "cl"],
    ["vanilla-strip-table", /^Strips: V-stab$/, "cl"],
    ["vanilla-strip-table", /^Strips: V-stab$/, "cm c/4"],
    ["bd-shear", /^Shear and bending: Vertical tail$/, "shear Vz/(q Sref)"],
  ] as const) {
    const of = cells(load(name), title);
    const column = of.filter((c) => c.column === zeros);
    assert.ok(column.length > 4 && column.every((c) => c.x === 0), `${name} ${zeros}`);
    for (const c of of) {
      assert.ok(c.column === "C.P.x/c" || !(Math.abs(c.x) < 1e-12) || c.x === 0, `${name} ${c.column}: ${c.x}`);
    }
  }
  // At a sideslip every digit stays, and a C.P. or an `e` of any size is no measure.
  type Strips = {
    result: { cases: { totals?: Record<string, number>; surfaces: { strips: Record<string, number>[] }[] }[] };
  };
  const slip = load("vanilla-strip-table") as unknown as Strips;
  const { surfaces } = slip.result.cases[0];
  const fin = surfaces[surfaces.length - 1].strips;
  fin.forEach((s, k) => Object.assign(s, { cl: Number(`${k + 1}e-9`), xcp: 1e15 }));
  surfaces[0].strips[0].xcp = 0.25;
  slip.result.cases[0].totals = { CL: 1e-3, e: 1e15 };
  const after = cells(slip as unknown as RunAnswer, /^Strips: /);
  const last = after.filter((c) => c.title === "Strips: V-stab" && c.column === "cl").map((c) => c.x);
  assert.deepStrictEqual(
    last,
    fin.map((s) => s.cl),
  );
  assert.strictEqual(after.find((c) => c.column === "C.P.x/c")?.x, 0.25);
  const ft = resultTables(slip as unknown as RunAnswer, 1, "significant").tables.find((t) => /\(FT\)/.test(t.title));
  assert.strictEqual(ft?.rows.find((r) => r[0] === "CLtot")?.[1], "0.00100000");
});

test("T3781: the textbook's formulas of the modes, a pair once", () => {
  type Mode = { re: number; im: number; closed_form?: Record<string, unknown> };
  const modesOf = (name: string) =>
    structuredClone((load(name) as unknown as { modes: { cases: { modes: Mode[] }[] } }).modes);
  const table = (modes: ReturnType<typeof modesOf>) =>
    resultTables({ ...load("bd"), modes } as unknown as RunAnswer, 1).tables.find((t) => t.title === FORMULAS_TABLE);
  // vanilla's Dutch roll formula gives two real roots: a whole size away.
  assert.deepStrictEqual(table(modesOf("vanilla-modes"))?.rows, [
    ["roll", "-1.95171", "0.00000", "11.5 %"],
    ["short period", "-1.25304", "0.73801", "3.9 %"],
    ["spiral", "-0.05274", "0.00000", "1.7 %"],
    ["phugoid", "-0.05135", "0.23388", "11.3 %"],
    ["phugoid with lag", "-0.02467", "0.24273", "1.9 %"],
    ["Dutch roll", "0.29531", "0.00000", "101.8 %"],
    ["Dutch roll with roll", "0.15501", "1.30063", "20.5 %"],
  ]);
  // Every number is a distance that the mode's own row gives again.
  for (const name of ["bd-modes", "vanilla-modes"]) {
    for (const m of modesOf(name).cases[0].modes) {
      const f = m.closed_form as { re: number; im: number; off_by: number };
      const off = Math.hypot(f.re - m.re, f.im - m.im) / Math.hypot(m.re, m.im);
      assert.ok(Math.abs(off - f.off_by) < 1e-12, name);
    }
  }
  // T3792: a steep turn's line stands below the caption, and nothing else does.
  const plain = table(modesOf("bd-modes"))?.caption;
  assert.ok(plain?.startsWith("Off by: ") && !plain.includes("\n"));
  const turn = "banked 20 deg: the closed forms are for straight flight";
  for (const [limits, more] of [
    [[turn, "four real roots"], `\n${turn}\nfour real roots`],
    [[], ""],
    [null, ""],
    [turn, ""],
    [[3], ""],
  ] as const) {
    const banked = modesOf("bd-modes");
    (banked.cases[0] as unknown as Record<string, unknown>).closed_form_limits = limits;
    assert.strictEqual(table(banked)?.caption, `${plain}${more}`);
  }
  // An older program's answer has none; a mode without a number says "-".
  const old = modesOf("bd-modes");
  old.cases[0].modes.forEach((m) => delete m.closed_form);
  assert.strictEqual(table(old), undefined);
  const lost = modesOf("bd-modes");
  lost.cases[0].modes[0].closed_form = { re: "NaN", im: "NaN", off_by: "NaN" };
  assert.deepStrictEqual(table(lost)?.rows[0], ["roll", "-", "-", "-"]);
});

// T3153: plane's `volar modes --margins 1,0` and `1,3`
// (crates/volar-lsp/tests/run/plane-margins.json).
test("T3153: the derivatives that turn a mode, the nearest to their value first", () => {
  type Row = Record<"scale" | "stop_scale", number | null> & { derivative: string };
  const { margins } = load("plane-margins") as unknown as { margins: { down: Row[]; up: Row[] } };
  const modes = (load("bd-modes") as unknown as { modes: unknown }).modes;
  const tables = (m: unknown) => resultTables({ ...load("bd"), modes, margins: m } as unknown as RunAnswer, 1).tables;
  const table = (m: unknown) => tables(m).find((t) => t.title === MARGINS_TABLE);
  const plain = table(margins);
  assert.deepStrictEqual(plain?.columns, [
    "derivative",
    "value",
    "of its value",
    "value there",
    "rad/s",
    "mode",
    "turns",
  ]);
  assert.deepStrictEqual(plain.rows, [
    ["Cl_r", "0.82869", "71.4 %", "0.59169", "0.0000", "spiral", "stable"],
    ["Cn_v", "0.03070", "71.4 %", "0.02192", "0.0000", "spiral", "stable"],
    ["Cm_q", "-21.18217", "69.8 %", "-14.78877", "0.5664", "phugoid", "unstable"],
    ["Cl_v", "-0.08066", "140.1 %", "-0.11296", "0.0000", "spiral", "stable"],
    ["Cn_r", "-0.22524", "140.1 %", "-0.31545", "0.0000", "spiral", "stable"],
    ["CX_u", "0.02331", "56.3 %", "0.01313", "0.5207", "phugoid", "unstable"],
    ["CX_w", "-0.29003", "47.8 %", "-0.13851", "0.5207", "phugoid", "unstable"],
    ["Iyy", "0.75090", "159.7 %", "1.19922", "0.5197", "phugoid", "unstable"],
    ["mass", "0.17730", "160.5 %", "0.28450", "0.4517", "phugoid", "unstable"],
    ["Cl_p", "-5.41640", "27.0 %", "-1.46419", "2.3764", "Dutch roll", "unstable"],
    ["CZ_u", "0.79690", "175.8 %", "1.40060", "0.6924", "phugoid", "unstable"],
    ["CZ_w", "6.27447", "5.5 %", "0.34699", "0.7368", "phugoid", "unstable"],
    ["CZ_u", "0.79690", "2.0 %", "0.01593", "0.0000", "phugoid", "unstable"],
    ["Cm_w", "-2.77715", "2.0 %", "-0.05553", "0.0000", "phugoid", "unstable"],
  ]);
  assert.strictEqual(plain.folded, true);
  assert.ok(plain.caption !== undefined && !plain.caption.includes("\n"));
  // Folded under the formulas, before the shapes of the modes.
  const titles = tables(margins).map((t) => t.title);
  assert.strictEqual(titles.indexOf(MARGINS_TABLE), titles.indexOf(FORMULAS_TABLE) + 1);
  // A search that ended early says where.
  const early = structuredClone(margins);
  early.up[0].stop_scale = 2.05;
  early.down[1].stop_scale = 0.25;
  const [of, to] = [early.down[1].derivative, early.up[0].derivative];
  assert.strictEqual(
    table(early)?.caption,
    `${plain.caption}\nThe search ended early, where the number of modes changes: ${of} at 25.0 %, ${to} at 205.0 %`,
  );
  // T3832: an older `volar` doesn't name the mode.
  const unnamed = structuredClone(margins) as unknown as Record<"down" | "up", Record<string, unknown>[]>;
  for (const row of [...unnamed.down, ...unnamed.up]) {
    delete row.mode;
  }
  assert.deepStrictEqual(
    table(unnamed)?.rows,
    plain.rows.map((r) => [...r.slice(0, 5), "-", r[6]]),
  );
  // Nothing crosses, no modes, or an older server: no table.
  const none = (rows: Row[]) => rows.map((r) => ({ ...r, scale: null }));
  for (const m of [{ down: none(margins.down), up: none(margins.up) }, null, undefined, {}]) {
    assert.strictEqual(table(m), undefined);
  }
});

// T1634: bd case 1's mode shapes (crates/volar-lsp/tests/run/bd-mode-shapes.json,
// checked against `volar modes --json` in crates/volar-cli/tests/lsp_run.rs),
// folded under the modes table, each normalised to its largest angle state.
test("bd short-period and Dutch-roll shapes, exact", () => {
  const shapes = load("bd-mode-shapes") as unknown as { modes: { cases: { modes: Record<string, unknown>[] }[] } };
  const a = { ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer;
  // The eigenvalues' fixture with the vectors added.
  const modes = (a as unknown as { modes: { cases: { modes: Record<string, unknown>[] }[] } }).modes.cases[0].modes;
  const vectors = shapes.modes.cases[0].modes;
  assert.deepStrictEqual(
    modes.map((m) => m.name),
    vectors.map((m) => m.name),
  );
  const withVectors = {
    ...a,
    modes: { cases: [{ case: 1, modes: modes.map((m, i) => ({ ...m, vector: vectors[i].vector })) }] },
  } as unknown as RunAnswer;
  const r = resultTables(withVectors, 1);
  const k = r.tables.findIndex((t) => t.title === MODES_TABLE);
  assert.strictEqual(r.tables[k + 1].title, FORMULAS_TABLE);
  const shapeTables = r.tables.slice(k + 2, k + 10);
  assert.deepStrictEqual(
    shapeTables.map((t) => t.title),
    modes.map((m, i) => modeShapeTitle(i, m.name)),
  );
  assert.ok(shapeTables.every((t) => t.folded === true && t.rows.length === 12));
  assert.deepStrictEqual(shapeTables[0].columns, ["state", "magnitude", "phase deg"]);
  const dump = [shapeTables[1], shapeTables[3]]
    .flatMap((t) => [`## ${t.title}`, ...t.rows.map((row) => row.join(" | "))])
    .join("\n");
  assert.strictEqual(dump + "\n", want("bd-mode-shapes"));
  // q = s theta: in the short period's shape, |q| is the natural frequency
  // and its phase the eigenvalue's angle.
  const sp = modes[1] as { re: number; im: number; natural_frequency: number };
  const q = shapeTables[1].rows.find((row) => row[0] === "q");
  assert.ok(q);
  assert.strictEqual(q[1], sp.natural_frequency.toFixed(5));
  assert.strictEqual(q[2], ((Math.atan2(sp.im, sp.re) * 180) / Math.PI).toFixed(1));
});

test("mode shape edge cases", () => {
  assert.deepStrictEqual(modeShapeRows(undefined), []);
  assert.deepStrictEqual(
    modeShapeRows([
      { state: "u", re: 0, im: 0 },
      { state: "the", re: 0, im: 0 },
    ]),
    [
      ["u", "-", "-"],
      ["theta", "-", "-"],
    ],
  );
  // No angle above zero: the largest state is the reference.
  assert.deepStrictEqual(
    modeShapeRows([
      { state: "u", re: 0, im: 2 },
      { state: "w", re: 1, im: 0 },
      { state: "the", re: 0, im: 0 },
    ]),
    [
      ["u", "1.00000", "0.0"],
      ["w", "0.50000", "-90.0"],
      ["theta", "0.00000", "-"],
    ],
  );
  assert.strictEqual(modeShapeTitle(0, "dutch_roll"), "Mode 1 shape: Dutch roll");
});

// T1635: the MD button's text.
test("bd FT and ST tables as Markdown, exact; pipes escaped", () => {
  const r = resultTables(load("bd"), 1);
  const md = (title: string) => {
    const t = r.tables.find((x) => x.title === title);
    assert.ok(t, title);
    return tableMarkdown(t);
  };
  const wantMd = (name: string) =>
    fs
      .readFileSync(path.join(__dirname, "..", "..", "src", "unit-test", "results", `${name}.md`), "utf8")
      .replace(/\r\n/g, "\n");
  assert.strictEqual(md("Forces and moments (FT)"), wantMd("bd-ft"));
  assert.strictEqual(md("Stability derivatives (ST)") + md("Control derivatives (ST, per degree)"), wantMd("bd-st"));
  assert.strictEqual(
    tableMarkdown({ title: "T", columns: ["a|b", "v"], rows: [["x\\y", "1"]] }),
    "### T\n\n| a\\|b | v |\n| --- | ---: |\n| x\\\\y | 1 |\n",
  );
  // T2990: line ends inside cells don't end the row; the report writes the table the same way.
  const broken = {
    title: "T",
    columns: ["a", "b\nc"],
    rows: [
      ["one\r\n  two\n", "1"],
      ["\n\nx  y", "2\r3"],
    ],
  };
  const mended = "### T\n\n| a | b c |\n| --- | ---: |\n| one two  | 1 |\n|  x  y | 2 3 |\n";
  assert.strictEqual(tableMarkdown(broken), mended);
  // T2991: nor the tab-separated copy's, which a tab would part as well.
  const tabs = { ...broken, title: "T\tU", rows: [...broken.rows, ["\ta\t\tb", "4"]] };
  assert.strictEqual(tableText(tabs), "T U\na\tb c\none two \t1\n x  y\t2 3\n a b\t4\n");
  // T3076: nor does a title or a name become a formula in a spreadsheet.
  const formulas = {
    title: "=1+1",
    columns: ["-", "@a"],
    rows: [
      ["=1+1", "-1.5"],
      ["-1+1", "-2.5e-7"],
    ],
  };
  assert.strictEqual(tableText(formulas), "'=1+1\n-\t'@a\n'=1+1\t-1.5\n'-1+1\t-2.5e-7\n");
  assert.ok(tableMarkdown(formulas).includes("| =1+1 | -1.5 |"));
  assert.ok(resultsMarkdown({ heading: "H", tables: [broken], error: null, stale: false }).endsWith(mended));
});

// T1637: the Strips table's surface names open their strip tables; with
// shapes, the modes table's names open them.
test("row links of the Strips and modes tables", () => {
  const r = resultTables(load("vanilla-strip-table"), 1);
  assert.deepStrictEqual(r.tables.find((t) => t.title === STRIPS_TABLE)?.links, [
    "Strips: Wing",
    "Strips: Wing (YDUP)",
    "Strips: H-stab",
    "Strips: H-stab (YDUP)",
    "Strips: V-stab",
  ]);
  assert.ok(r.tables.filter((t) => t.title !== STRIPS_TABLE).every((t) => t.links === undefined));
  const a = { ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer;
  assert.strictEqual(resultTables(a, 1).tables.find((t) => t.title === MODES_TABLE)?.links, undefined, "no shapes");
  const shapes = load("bd-mode-shapes") as unknown as RunAnswer;
  const withShapes = resultTables({ ...a, ...(shapes as unknown as object) } as RunAnswer, 1);
  assert.deepStrictEqual(withShapes.tables.find((t) => t.title === MODES_TABLE)?.links, [
    "Mode 1 shape: roll",
    "Mode 2 shape: short period",
    "Mode 3 shape: short period",
    "Mode 4 shape: Dutch roll",
    "Mode 5 shape: Dutch roll",
    "Mode 6 shape: spiral",
    "Mode 7 shape: phugoid",
    "Mode 8 shape: phugoid",
  ]);
  // T1640: the Animate buttons need the steady motion, which an older program doesn't give.
  const animated = (motion?: object) => {
    const modes = JSON.parse(JSON.stringify(shapes)) as { modes: { cases: { motion?: object }[] } };
    modes.modes.cases[0].motion = motion;
    const all = resultTables({ ...a, ...(modes as unknown as object) } as RunAnswer, 1).tables;
    return all.filter((t) => t.animated === true).map((t) => t.title);
  };
  assert.deepStrictEqual(animated({ attitude: [0, 0, 0] }), [MODES_TABLE]);
  assert.deepStrictEqual(animated(), []);
});

// T1641: Copy report: the heading, then every table as Markdown.
test("b737 Markdown report", () => {
  const r = resultTables(load("b737"), 1);
  const report = resultsMarkdown(r);
  assert.strictEqual(report, [`## ${r.heading}\n`, ...r.tables.map(tableMarkdown)].join("\n"));
  assert.ok(report.startsWith("## Boeing 737-800, run case 1: -unnamed-\n\n### Reference\n"), report.slice(0, 60));
  assert.strictEqual(report.match(/^### /gm)?.length, r.tables.length);
  assert.strictEqual(report.match(/^\| --- \|/gm)?.length, r.tables.length);
});

// T1654: a compared export names the comparison and holds the differences as columns.
test("bd case 1 compared with case 2: report and CSV", () => {
  const one = resultTables(load("bd"), 1);
  const r = comparedCases(one, resultTables(load("bd-2"), 2), 2);
  assert.strictEqual(comparisonLine(r), "Differences from run case 2");
  const wantFile = (name: string) =>
    fs
      .readFileSync(path.join(__dirname, "..", "..", "src", "unit-test", "results", name), "utf8")
      .replace(/\r\n/g, "\n");
  const report = resultsMarkdown(r);
  assert.strictEqual(report, wantFile("bd-compared-2.md"));
  assert.ok(report.startsWith(`## ${one.heading}\n\nDifferences from run case 2.\n\n### Reference\n`));
  // The CSV holds the same line second and the same difference columns.
  const csv = resultsCsv(r).split("\r\n");
  assert.deepStrictEqual(csv.slice(1, 2), ["Differences from run case 2"]);
  const at = csv.indexOf("Forces and moments (FT)");
  assert.strictEqual(csv[at + 1], ",value,value change");
  // Without a comparison nothing changes; the previous and pinned runs name themselves.
  assert.strictEqual(comparisonLine(one), null);
  assert.strictEqual(resultsMarkdown(one), [`## ${one.heading}\n`, ...one.tables.map(tableMarkdown)].join("\n"));
  const before = withDifferences(one, resultTables(load("bd-2"), 2));
  assert.strictEqual(comparisonLine(before), "Differences from the previous run");
  assert.strictEqual(comparisonLine(withPinned(before, true)), "Differences from the pinned run");
  // T2893: while a case is solved for a comparison, and when it gave none; the exports leave it out.
  assert.strictEqual(comparingLine(2), "Comparing with run case 2...");
  assert.strictEqual(notComparedLine(2, " trim failed \nmore"), "Not compared with run case 2: trim failed");
  assert.strictEqual(comparingLine(2, "b.avl"), "Comparing with run case 2 of b.avl...");
  assert.strictEqual(notComparedLine(2, "why", "b.avl"), "Not compared with run case 2 of b.avl: why");
  assert.deepStrictEqual(["file:///a/b%20c.avl", "file:///50%.avl", "d.avl"].map(fileNameOf), [
    "b c.avl",
    "50%.avl",
    "d.avl",
  ]);
  for (const none of [null, undefined, "", " \n"]) {
    assert.strictEqual(notComparedLine(3, none), "Not compared with run case 3: no answer");
  }
  assert.strictEqual(resultsMarkdown({ ...one, comparing: comparingLine(2) }), resultsMarkdown(one));
  assert.strictEqual(resultsCsv({ ...one, comparing: comparingLine(2) }), resultsCsv(one));
  // A compared table with no difference keeps its columns.
  const same = withDifferences(one, one);
  assert.strictEqual(
    resultsMarkdown(same),
    [`## ${one.heading}\n`, "Differences from the previous run.\n", ...one.tables.map(tableMarkdown)].join("\n"),
  );
});

// T1660: a compared table's Copy and MD keep the comparison and the differences.
test("bd FT compared with case 2: Copy and MD", () => {
  const one = resultTables(load("bd"), 1);
  const r = comparedCases(one, resultTables(load("bd-2"), 2), 2);
  const ft = r.tables.find((t) => t.title === "Forces and moments (FT)");
  assert.ok(ft);
  const wantFile = (name: string) =>
    fs
      .readFileSync(path.join(__dirname, "..", "..", "src", "unit-test", "results", name), "utf8")
      .replace(/\r\n/g, "\n");
  assert.strictEqual(copiedTable(r, ft, "text"), wantFile("bd-ft-compared-2.txt"));
  assert.strictEqual(copiedTable(r, ft, "markdown"), wantFile("bd-ft-compared-2.md"));
  // Uncompared: the plain table, as before.
  const plain = one.tables.find((t) => t.title === "Forces and moments (FT)");
  assert.ok(plain);
  assert.strictEqual(copiedTable(one, plain, "text"), tableText(plain));
  assert.strictEqual(copiedTable(one, plain, "markdown"), tableMarkdown(plain));
  // A compared table without a difference keeps its columns but names the comparison.
  const same = withDifferences(one, one);
  const ref = same.tables[0];
  assert.strictEqual(
    copiedTable(same, ref, "text"),
    tableText(ref).replace(/^Reference\n/, "Reference\nDifferences from the previous run\n"),
  );
});

// T1674: a trimmed run's heading names its targets; nothing else changes.
test("a trimmed run's heading names its targets", () => {
  const a = { ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer;
  const r = resultTables(a, 1);
  const h = "Bubble Dancer RES, run case 1: 0 deg. bank";
  assert.strictEqual(r.heading, h);
  for (const [opts, want] of [
    [{}, h],
    [{ modes: true }, h],
    [{ zeroMoments: { cm: [] } }, h],
    [{ trimCl: 0.5 }, `${h} (trimmed to CL 0.5)`],
    [{ trimVelocity: 7, modes: true }, `${h} (trimmed to level flight at V 7)`],
    [{ trimLoadFactor: 2 }, `${h} (trimmed to a pull-up at 2 g)`],
    [
      { trimCl: -0.25, zeroMoments: { cm: ["elevator"], roll: [], yaw: ["rudder"] } },
      `${h} (trimmed to CL -0.25, elevator to Cm = 0, rudder to Cn = 0)`,
    ],
    [{ zeroMoments: { roll: ["aileron"] } }, `${h} (trimmed aileron to Cl = 0)`],
  ] as const) {
    const t = withTargets(r, opts);
    assert.strictEqual(t.heading, want, JSON.stringify(opts));
    assert.deepStrictEqual({ ...t, heading: h }, r, JSON.stringify(opts));
  }
  // T3914: a static margin with the place the trim found for it, as far as the answer names one.
  const b737 = load("b737");
  for (const [answer, place] of [
    [b737, "x 65.2686, "],
    [null, ""],
    [{ ...b737, result: null }, ""],
    [{ ...b737, result: { cases: [] } }, ""],
  ] as const) {
    const t = withTargets(r, { trimStaticMargin: 10, answer } as Parameters<typeof withTargets>[1]);
    assert.strictEqual(t.heading, `${h} (trimmed with the center of gravity at ${place}a static margin of 10 %)`);
  }
  // The Markdown report of a trimmed run with modes: the heading line
  // names the targets, the tables (the modes table last) are the same.
  const t = withTargets(r, { trimCl: 0.5, modes: true });
  const [first, ...rest] = resultsMarkdown(t).split("\n");
  assert.strictEqual(first, `## ${h} (trimmed to CL 0.5)`);
  assert.deepStrictEqual(rest, resultsMarkdown(r).split("\n").slice(1));
  assert.ok(rest.includes(`### ${MODES_TABLE}`));
});

// T1675: a comparison with a case trimmed alike names the targets.
test("a trimmed comparison's line", () => {
  const one = resultTables(load("bd"), 1);
  const two = resultTables(load("bd-2"), 2);
  assert.strictEqual(trimmedAs({}), undefined);
  assert.strictEqual(trimmedAs({ modes: true }), undefined);
  assert.strictEqual(trimmedAs({ trimCl: 0.5, modes: true }), "trimmed to CL 0.5");
  const r = comparedCases(one, two, 2, trimmedAs({ trimVelocity: 7, zeroMoments: { cm: ["elevator"] } }));
  assert.strictEqual(r.comparedAs, "trimmed to level flight at V 7, elevator to Cm = 0");
  assert.strictEqual(
    comparisonLine(r),
    "Differences from run case 2, trimmed to level flight at V 7, elevator to Cm = 0",
  );
  const plain = comparedCases(one, two, 2, trimmedAs({}));
  assert.strictEqual(plain.comparedAs, undefined);
  assert.strictEqual(comparisonLine(plain), "Differences from run case 2");
  assert.ok(!("comparedAs" in plain));
  // The report and CSV carry the line.
  assert.ok(
    resultsMarkdown(r).includes(
      "\n\nDifferences from run case 2, trimmed to level flight at V 7, elevator to Cm = 0.\n\n",
    ),
  );
  assert.strictEqual(
    resultsCsv(r).split("\r\n")[1],
    '"Differences from run case 2, trimmed to level flight at V 7, elevator to Cm = 0"',
  );
});

// T1665: changes in percent of the other value.
test("relative differences", () => {
  assert.strictEqual(cellDifference("0.70000", "0.50000", "relative"), "+40.0%");
  assert.strictEqual(cellDifference("0.45000", "0.50000", "relative"), "-10.0%");
  assert.strictEqual(cellDifference("-0.60000", "-0.50000", "relative"), "-20.0%", "of the other value's size");
  assert.strictEqual(cellDifference("0.10000", "0.00000", "relative"), "n/a");
  assert.strictEqual(cellDifference("0.00000", "0.00000", "relative"), "", "no change");
  assert.strictEqual(cellDifference("0.500001", "0.500001", "relative"), "");
  assert.strictEqual(cellDifference("0.50000", "0.500001", "relative"), "", "rounds to no change at 5 decimals");
  assert.strictEqual(cellDifference("x", "0.5", "relative"), "");
  assert.strictEqual(cellDifference("1.5e-3", "1e-3", "relative"), "+50.0%");
  // bd case 1 compared with case 2 in percent: a snapshot.
  const r = comparedCases(resultTables(load("bd"), 1), resultTables(load("bd-2"), 2), 2, undefined, "relative");
  const ft = r.tables.find((t) => t.title === "Forces and moments (FT)");
  assert.ok(ft !== undefined);
  const wantFile = fs
    .readFileSync(path.join(__dirname, "..", "..", "src", "unit-test", "results", "bd-ft-relative-2.txt"), "utf8")
    .replace(/\r\n/g, "\n");
  assert.strictEqual(copiedTable(r, ft, "text"), wantFile);
  assert.ok(ft.diffs?.flat().some((d) => d.endsWith("%")));
  assert.ok(ft.diffs?.flat().every((d) => d === "" || d === "n/a" || /^[+-]\d.*%$/.test(d)));
});

// T1694: each surface's Delta Cp (crates/volar-lsp/tests/run/vanilla-dcp.json,
// the run's `dcp` with --elements), folded, after the strip tables.
test("vanilla's Delta Cp tables: one row per strip, one column per vortex", () => {
  const result = JSON.parse(fs.readFileSync(path.join(FIXTURES, "vanilla-dcp.json"), "utf8"));
  const r = resultTables({ schema: 1, ok: true, result, error: null, stale: false } as RunAnswer, 1);
  const dcp = r.tables.filter((t) => t.title.startsWith("Delta Cp: "));
  assert.deepStrictEqual(
    dcp.map((t) => [t.title, t.rows.length, t.columns.length, t.folded]),
    [
      ["Delta Cp: Wing", 12, 9, true],
      ["Delta Cp: Wing (YDUP)", 12, 9, true],
      ["Delta Cp: H-stab", 6, 7, true],
      ["Delta Cp: H-stab (YDUP)", 6, 7, true],
      ["Delta Cp: V-stab", 5, 7, true],
    ],
  );
  assert.strictEqual(dcpTableTitle("Fin"), "Delta Cp: Fin");
  assert.deepStrictEqual(r.tables.slice(-5), dcp, "the Delta Cp tables come last");
  // Every cell is its vortex's value with 5 decimals.
  const surfaces = result.cases[0].surfaces as { strips: { dcp: number[] }[] }[];
  dcp.forEach((t, i) =>
    t.rows.forEach((row, j) => {
      assert.strictEqual(row[0], String(j + 1));
      assert.deepStrictEqual(
        row.slice(1),
        surfaces[i].strips[j].dcp.map((v) => (Math.abs(v) < 0.000005 ? "0.00000" : v.toFixed(5))),
      );
    }),
  );
  assert.strictEqual(dumpResults({ ...r, tables: dcp.slice(0, 1) }) + "\n", want("vanilla-dcp"));
  // A run without Delta Cp has no such table.
  assert.ok(resultTables(load("vanilla-strip-table"), 1).tables.every((t) => !t.title.startsWith("Delta Cp")));
});

// T1695: the Strips and Delta Cp tables list a row per strip of their surface.
test("the surface a strip or Delta Cp table lists", () => {
  const names = ["Wing", "Wing (YDUP)", "H-stab", "H-stab (YDUP)", "V-stab"];
  assert.strictEqual(stripTableSurface("Strips: H-stab", names), 2);
  assert.strictEqual(stripTableSurface("Delta Cp: H-stab", names), 2);
  assert.strictEqual(stripTableSurface("Delta Cp: V-stab", names), 4);
  assert.strictEqual(stripTableSurface("Stall margins: V-stab", names), 4);
  assert.strictEqual(stripTableSurface("Delta Cp: Wing (YDUP)", names), 1);
  assert.strictEqual(stripTableSurface("Strips", names), -1);
  assert.strictEqual(stripTableSurface("Delta Cp: Fin", names), -1);
  assert.strictEqual(stripTableSurface("Forces and moments (FT)", names), -1);
  assert.strictEqual(stripTableSurface("Delta Cp: Wing", []), -1);
  // T2891: a row of a strip table is its strip, one of the shear stations the
  // strip between the root's row and the tip's (lsp_run.rs checks the places).
  const surfaces = names.map((name, i) => ({ name, strips: 6 - i }));
  assert.deepStrictEqual(stripOfRow("Strips: H-stab", 0, surfaces), { surface: 2, strip: 0 });
  assert.deepStrictEqual(stripOfRow("Delta Cp: H-stab", 3, surfaces), { surface: 2, strip: 3 });
  assert.strictEqual(stripOfRow("Strips: H-stab", 4, surfaces), null);
  assert.strictEqual(stripOfRow("Strips: H-stab", -1, surfaces), null);
  assert.deepStrictEqual(
    [-1, 0, 1, 4, 5, 6].map((row) => stripOfRow("Shear and bending: H-stab", row, surfaces)),
    [null, null, { surface: 2, strip: 0 }, { surface: 2, strip: 3 }, null, null],
  );
  assert.deepStrictEqual(stripOfRow("Shear and bending: Wing (YDUP)", 1, surfaces), { surface: 1, strip: 0 });
  assert.strictEqual(stripOfRow("Shear and bending", 1, surfaces), null);
  assert.strictEqual(stripOfRow("Shear and bending: Fin", 1, surfaces), null);
});

// T1696: the table a 3D click scrolls to.
test("a 3D click scrolls to the Delta Cp table only while Delta Cp is shown and listed", () => {
  const titles = ["Strips", "Strips: Wing", "Delta Cp: Wing"];
  assert.strictEqual(pickedTableTitle("Wing", "dcp", titles), "Delta Cp: Wing");
  assert.strictEqual(pickedTableTitle("Wing", "cl", titles), "Strips: Wing");
  assert.strictEqual(pickedTableTitle("Wing", undefined, titles), "Strips: Wing");
  assert.strictEqual(pickedTableTitle("Wing", "dcp", ["Strips", "Strips: Wing"]), "Strips: Wing");
  assert.strictEqual(pickedTableTitle("H-stab", "dcp", titles), "Strips: H-stab");
});

// T1698: the Delta Cp columns' x/c headings.
test("Delta Cp columns are headed by the first strip's x/c", () => {
  const result = JSON.parse(fs.readFileSync(path.join(FIXTURES, "vanilla-dcp.json"), "utf8"));
  const r = resultTables({ schema: 1, ok: true, result, error: null, stale: false } as RunAnswer, 1);
  const wing = r.tables.find((t) => t.title === "Delta Cp: Wing");
  assert.ok(wing);
  const xc = result.cases[0].surfaces[0].strips[0].x_c as number[];
  assert.deepStrictEqual(wing.columns, ["j", ...xc.map((x) => `x/c ${x.toFixed(3)}`)]);
  assert.deepStrictEqual(dcpColumns([0.0093, 0.5, NaN], 4), ["x/c 0.009", "x/c 0.500", "3", "4"]);
  assert.deepStrictEqual(dcpColumns(undefined, 2), ["1", "2"]);
});

// T1722: Run All Cases' table, a row per case.
test("T3375: the All cases tables of two files, case by case", () => {
  const [bd, bd2] = [load("bd"), load("bd-2")];
  const failed: RunAnswer = { schema: 1, ok: false, result: null, error: "volar trim: no trim\nmore", stale: false };
  const table = (...answers: [number, RunAnswer | null][]) =>
    allCasesTables(answers.map(([n, answer]) => ({ n, answer })));
  const only = (r: Results) => {
    assert.strictEqual(r.tables.length, 1);
    return r.tables[0];
  };
  const now = table([1, bd], [2, bd], [3, failed], [4, bd], [5, failed], [6, bd]);
  // Equal answers have no change, and say so.
  const same = allCasesDifferences(now, now, "v2.avl");
  assert.ok(
    only(same)
      .diffs?.flat()
      .every((d) => d === ""),
  );
  assert.deepStrictEqual([only(same).unlike, only(same).caption], [undefined, undefined]);
  assert.strictEqual(comparisonLine(same), "Differences from the run cases of v2.avl");

  // Case 2 is another state, 3 solves there, 4 fails there, 5 fails in both, 6 is not there, and 7 and 8 are only there.
  const before = table([8, failed], [7, bd2], [5, failed], [4, failed], [3, bd2], [2, bd2], [1, bd]);
  const r = allCasesDifferences(now, before, "v2.avl");
  const t = only(r);
  const [own, other] = [only(now).rows[1], only(before).rows[5]];
  const changes = own.slice(2).map((v, k) => {
    const d = Number(v) - Number(other[k + 2]);
    return Math.abs(d) < 5e-6 ? "" : `${d < 0 ? "-" : "+"}${Math.abs(d).toFixed(5)}`;
  });
  assert.ok(changes.filter((c) => c !== "").length >= 3, String(changes));
  const blank = ["", "", "", "", ""];
  assert.notStrictEqual(own[1], other[1]);
  assert.deepStrictEqual(t.diffs, [
    ["", "", ...blank],
    ["", `v2.avl: ${other[1]}`, ...changes],
    ["", "solved in v2.avl", ...blank],
    ["", "failed in v2.avl", ...blank],
    ["", "", ...blank],
    ["", "not in v2.avl", ...blank],
  ]);
  assert.deepStrictEqual(t.rows, only(now).rows);
  assert.deepStrictEqual(t.unlike, [1, 2, 3, 5]);
  assert.strictEqual(
    t.caption,
    `Only in v2.avl: run case 8, failed: volar trim: no trim\nOnly in v2.avl: run case 7, ${other[1]}`,
  );
  // In percent of the other file's.
  const percent = only(allCasesDifferences(now, before, "v2.avl", "relative")).diffs?.[1] ?? [];
  own.slice(2).forEach((v, k) => {
    const [a, b] = [Number(v), Number(other[k + 2])];
    const want = changes[k] === "" ? "" : `${a < b ? "-" : "+"}${Math.abs((100 * (a - b)) / b).toPrecision(3)}%`;
    assert.strictEqual(percent[k + 2], want);
  });
  // The copies hold the changes in columns of their own.
  const csv = resultsCsv(r).split("\r\n");
  assert.strictEqual(csv[1], "Differences from the run cases of v2.avl");
  assert.ok(csv[4].startsWith("case,title,title change,alpha,alpha change,CL,"), csv[4]);
  assert.match(csv[8], /^4,0 deg\. bank,failed in v2\.avl,2\.77599,,/);
  assert.match(resultsMarkdown(r), /\| title change \|/);
  // Without any case in the other file.
  const none = only(allCasesDifferences(now, table(), "v2.avl"));
  assert.ok(none.diffs?.every((d) => d[1] === "not in v2.avl" && d.slice(2).every((x) => x === "")));
});

test("the All cases table from five answers, one failed, exact", () => {
  const bd = load("bd");
  const bd2 = load("bd-2");
  const failed: RunAnswer = {
    schema: 1,
    ok: false,
    result: null,
    error: "\nvolar trim: trim convergence failed\nmore",
    stale: false,
  };
  const r = allCasesTables([
    { n: 1, answer: bd },
    { n: 2, answer: bd2 },
    { n: 3, answer: failed },
    { n: 4, answer: null },
    { n: 5, answer: { ...bd, stale: true } },
  ]);
  assert.strictEqual(r.heading, "Bubble Dancer RES, all cases: 5 run cases");
  assert.strictEqual(r.stale, true);
  assert.strictEqual(r.error, null);
  assert.strictEqual(r.tables.length, 1);
  assert.strictEqual(r.tables[0].title, ALL_CASES_TABLE);
  assert.strictEqual(r.tables[0].sortable, true);
  assert.deepStrictEqual(r.tables[0].columns, ["case", "title", "alpha", "CL", "CD", "Cm", "e"]);
  const t = (a: RunAnswer) => {
    const c = (a.result as { cases: { title: string; state: { alpha: number }; totals: Record<string, number> }[] })
      .cases[0];
    return [
      c.title.trim(),
      ...[c.state.alpha, c.totals.CL, c.totals.CD, c.totals.Cm, c.totals.e].map((v) => avlNumber(v, 5)),
    ];
  };
  assert.deepStrictEqual(r.tables[0].rows, [
    ["1", ...t(bd)],
    ["2", ...t(bd2)],
    ["3", "failed: volar trim: trim convergence failed", "", "", "", "", ""],
    ["4", "failed: the server gave no answer", "", "", "", "", ""],
    ["5", ...t(bd)],
  ]);
  assert.deepStrictEqual(r.tables[0].rows[0], [
    "1",
    "0 deg. bank",
    "2.77599",
    "0.70000",
    "0.02831",
    "0.00000",
    "1.01450",
  ]);
  // T1734: the solved cases' range: Cm reads 0.00000 in both, one number.
  const both = (k: number) => [r.tables[0].rows[0][k], r.tables[0].rows[1][k]].sort((a, b) => Number(a) - Number(b));
  assert.deepStrictEqual(r.tables[0].footer, [
    "range",
    "",
    ...[2, 3, 4, 5, 6].map((k) => {
      const [low, high] = both(k);
      return Number(low) === Number(high) ? high : `${low} to ${high}`;
    }),
  ]);
  assert.match(r.tables[0].footer?.[2] ?? "", /^-?\d+\.\d{5} to \d+\.\d{5}$/);
  // T2739: the cases behind each range; Cm shows one number and names none.
  const [a, b] = [r.tables[0].rows[0], r.tables[0].rows[1]];
  assert.deepStrictEqual(r.tables[0].footerRows, [
    null,
    null,
    ...[2, 3, 4, 5, 6].map((k) =>
      Number(a[k]) === Number(b[k])
        ? null
        : Number(a[k]) < Number(b[k])
          ? { low: [0, 4], high: [1], note: "low: cases 1 and 5, high: case 2" }
          : { low: [1], high: [0, 4], note: "low: case 2, high: cases 1 and 5" },
    ),
  ]);
  assert.strictEqual("footerRows" in allCasesTables([{ n: 1, answer: bd }]).tables[0], false);
  // Without a configuration name (every case failed), and one case.
  assert.strictEqual("footer" in allCasesTables([{ n: 1, answer: failed }]).tables[0], false);
  assert.strictEqual("footer" in allCasesTables([{ n: 1, answer: bd }], "avl", undefined, [2]).tables[0], false);
  assert.strictEqual(allCasesTables([{ n: 1, answer: failed }]).heading, "All cases: 1 run case");
  // T1797: the failed cases' whole errors, for a hover on their rows.
  assert.deepStrictEqual(r.tables[0].notes, [
    null,
    null,
    "volar trim: trim convergence failed\nmore",
    "the server gave no answer",
    null,
  ]);
  assert.strictEqual("notes" in allCasesTables([{ n: 1, answer: bd }]).tables[0], false);
  // T2835: what tells a case from others of its title, after the title; not on a failure.
  const apart = new Map([
    [1, "beta 5"],
    [2, ""],
    [3, "beta 15"],
  ]);
  const titles = allCasesTables(
    [
      { n: 1, answer: bd },
      { n: 2, answer: bd2 },
      { n: 3, answer: failed },
    ],
    "avl",
    undefined,
    [],
    ["CL"],
    "",
    apart,
  ).tables[0].rows.map((row) => row[1]);
  assert.deepStrictEqual(titles, [
    `${String(r.tables[0].rows[0][1])} (beta 5)`,
    r.tables[0].rows[1][1],
    "failed: volar trim: trim convergence failed",
  ]);
  const waiting = allCasesTables([{ n: 1, answer: { ...failed, error: "  " } }], "avl", undefined, [2]);
  assert.deepStrictEqual(waiting.tables[0].notes, ["no message", null]);
});

test("T1734: the range of a column, exact", () => {
  const text = (v: number) => avlNumber(v, 5);
  for (const [values, want] of [
    [[], ""],
    [[1.5], ""],
    [[undefined, 2, null, "NaN", NaN, Infinity], ""],
    [[2, undefined, -1.25, 0.5], "-1.25000 to 2.00000"],
    [[3, 3], "3.00000"],
    [[1.000001, 1.000002], "1.00000"],
    [[-1e-9, 1e-9], "0.00000"],
    [[-2e-9, -1e-9], "0.00000"],
    [[-1e-9, 0.25], "0.00000 to 0.25000"],
  ] as [unknown[], string][]) {
    assert.strictEqual(rangeText(values, text), want, JSON.stringify(values));
  }
});

test("T2739: the cases behind a range, exact", () => {
  const text = (v: number) => avlNumber(v, 5);
  // Case 4 failed (no value), the rows are not the case numbers.
  const at = (values: unknown[]) => values.map((value, row) => ({ n: [2, 3, 4, 7][row], row, value }));
  for (const [values, want] of [
    [[], null],
    [[1.5], null],
    [[1.5, undefined, null, NaN], null],
    [[2, 2, undefined, 2], null],
    [[-1e-9, 1e-9], null],
    [[1, 2], { low: [0], high: [1], note: "low: case 2, high: case 3" }],
    [[2, 1, undefined, 0.5], { low: [3], high: [0], note: "low: case 7, high: case 2" }],
    [[1, 3, undefined, 1.000001], { low: [0, 3], high: [1], note: "low: cases 2 and 7, high: case 3" }],
    [[0, 5, 5, 5], { low: [0], high: [1, 2, 3], note: "low: case 2, high: cases 3, 4 and 7" }],
  ] as [unknown[], unknown][]) {
    assert.deepStrictEqual(rangeCases(at(values), text), want, JSON.stringify(values));
    assert.strictEqual(want !== null, rangeText(values, text).includes(" to "), JSON.stringify(values));
  }
});

test("T1723: a row of the All cases table stands for its file's run case", () => {
  const bd = load("bd");
  const failed: RunAnswer = { schema: 1, ok: false, result: null, error: "x", stale: false };
  const runs = [
    { n: 2, answer: bd },
    { n: 5, answer: failed },
    { n: 12, answer: bd },
  ];
  const uri = "file:///w/bd.avl";
  const r = allCasesTables(runs, "avl", uri);
  assert.strictEqual(r.allCasesOf, uri);
  assert.deepStrictEqual(caseOfRow(r, ALL_CASES_TABLE, 0), { uri, case: 2 });
  // A failed case's row runs it too; the case number is the row's own, not its position.
  assert.deepStrictEqual(caseOfRow(r, ALL_CASES_TABLE, 1), { uri, case: 5 });
  assert.deepStrictEqual(caseOfRow(r, ALL_CASES_TABLE, 2), { uri, case: 12 });
  // No such row, no row, another table, or tables without a file: nothing.
  assert.strictEqual(caseOfRow(r, ALL_CASES_TABLE, 3), undefined);
  assert.strictEqual(caseOfRow(r, ALL_CASES_TABLE, -1), undefined);
  assert.strictEqual(caseOfRow(r, ALL_CASES_TABLE, null), undefined);
  assert.strictEqual(caseOfRow(r, "Totals", 0), undefined);
  assert.strictEqual(caseOfRow(allCasesTables(runs), ALL_CASES_TABLE, 0), undefined);
  assert.strictEqual("allCasesOf" in allCasesTables(runs), false);
  assert.strictEqual(caseOfRow(undefined, ALL_CASES_TABLE, 0), undefined);
  assert.strictEqual(caseOfRow(resultTables(bd, 1), ALL_CASES_TABLE, 0), undefined);
});

test("T1724: Back to all cases shows only for a run of the All cases table's file", () => {
  assert.strictEqual(canGoBack("file:///w/bd.avl", "file:///w/bd.avl"), true);
  assert.strictEqual(canGoBack("file:///w/bd.avl", "file:///w/vanilla.avl"), false);
  // No All cases table kept, or no run shown (the table itself shows).
  assert.strictEqual(canGoBack(undefined, "file:///w/bd.avl"), false);
  assert.strictEqual(canGoBack("file:///w/bd.avl", undefined), false);
  assert.strictEqual(canGoBack(undefined, undefined), false);
});

test("T1725: the All cases row of a run case", () => {
  const bd = load("bd");
  const failed: RunAnswer = { schema: 1, ok: false, result: null, error: "x", stale: false };
  const r = allCasesTables(
    [
      { n: 2, answer: bd },
      { n: 5, answer: failed },
      { n: 12, answer: bd },
    ],
    "avl",
    "file:///w/bd.avl",
  );
  assert.strictEqual(rowOfCase(r, 2), 0);
  assert.strictEqual(rowOfCase(r, 5), 1);
  assert.strictEqual(rowOfCase(r, 12), 2);
  // Not a case of the table (1 is not 12's prefix match), no table, nothing shown.
  assert.strictEqual(rowOfCase(r, 1), undefined);
  assert.strictEqual(rowOfCase(r, 3), undefined);
  assert.strictEqual(rowOfCase(resultTables(bd, 1), 1), undefined);
  assert.strictEqual(rowOfCase(undefined, 1), undefined);
});

test("T1729: a sorted table's rows (and their diffs, links, points) in the order shown", () => {
  const r: Results = {
    heading: "h",
    error: null,
    stale: false,
    tables: [
      {
        title: "All cases",
        columns: ["case", "CL"],
        rows: [
          ["1", "0.7"],
          ["2", "0.9"],
          ["3", "0.5"],
        ],
        diffs: [
          ["", "+0.1"],
          ["", ""],
          ["", "-0.2"],
        ],
        links: ["a", null, "c"],
        points: [[[0, 1]], [], [[0.5, 2]]],
      },
      { title: "Other", columns: ["x"], rows: [["p"], ["q"]] },
    ],
  };
  const o = orderedResults(r, new Map([["All cases", [1, 0, 2]]]));
  assert.deepStrictEqual(o.tables[0].rows, [
    ["2", "0.9"],
    ["1", "0.7"],
    ["3", "0.5"],
  ]);
  assert.deepStrictEqual(o.tables[0].diffs, [
    ["", ""],
    ["", "+0.1"],
    ["", "-0.2"],
  ]);
  assert.deepStrictEqual(o.tables[0].links, [null, "a", "c"]);
  assert.deepStrictEqual(o.tables[0].points, [[], [[0, 1]], [[0.5, 2]]]);
  assert.strictEqual(o.tables[1], r.tables[1]);
  assert.strictEqual(o.heading, "h");
  // The CSV and the report follow it.
  assert.strictEqual(
    resultsCsv(o),
    "h\r\n\r\nAll cases\r\ncase,CL,CL change\r\n2,0.9,\r\n1,0.7,+0.1\r\n3,0.5,-0.2\r\n\r\nOther\r\nx\r\np\r\nq\r\n",
  );
  // Not a permutation of the rows (short, repeated, out of range, not whole): left as it is.
  for (const bad of [
    [1, 0],
    [1, 1, 0],
    [0, 1, 3],
    [0, 1, -1],
    [0, 1, 1.5],
    [0, 1, 2, 3],
  ]) {
    assert.deepStrictEqual(orderedResults(r, new Map([["All cases", bad]])).tables[0], r.tables[0], String(bad));
  }
  // No table of that title, no orders: the same results.
  assert.deepStrictEqual(orderedResults(r, new Map([["Nope", [0]]])), r);
  assert.deepStrictEqual(orderedResults(r, new Map()), r);
  // A table without diffs gets none.
  assert.strictEqual("diffs" in orderedResults(r, new Map([["Other", [1, 0]]])).tables[1], false);
});

test("T1730: the All cases table while the cases run, exact", () => {
  const bd = load("bd");
  const failed: RunAnswer = { schema: 1, ok: false, result: null, error: "x", stale: false };
  const r = allCasesTables(
    [
      { n: 1, answer: bd },
      { n: 2, answer: failed },
    ],
    "avl",
    "file:///w/bd.avl",
    [3, 4, 5],
  );
  assert.strictEqual(r.heading, "Bubble Dancer RES, all cases: 5 run cases, 2 run so far");
  assert.deepStrictEqual(
    r.tables[0].rows.map((row) => row.slice(0, 3)),
    [
      ["1", "0 deg. bank", "2.77599"],
      ["2", "failed: x", ""],
      ["3", "waiting", ""],
      ["4", "waiting", ""],
      ["5", "waiting", ""],
    ],
  );
  assert.deepStrictEqual(r.tables[0].rows[4], ["5", "waiting", "", "", "", "", ""]);
  // Nothing run yet, and one case left.
  const none = allCasesTables([], "avl", "file:///w/bd.avl", [1, 2]);
  assert.strictEqual(none.heading, "All cases: 2 run cases, 0 run so far");
  assert.strictEqual(allCasesTables([], "avl", undefined, [7]).heading, "All cases: 1 run case, 0 run so far");
  // A waiting row is a case row too (a click runs it).
  assert.deepStrictEqual(caseOfRow(none, ALL_CASES_TABLE, 1), { uri: "file:///w/bd.avl", case: 2 });
});

test("T1731: the failed cases of a Run All Cases, and the runs merged again", () => {
  const ok = load("bd");
  const failed: RunAnswer = { schema: 1, ok: false, result: null, error: "x", stale: false };
  const runs = [
    { n: 1, answer: ok },
    { n: 2, answer: failed },
    { n: 3, answer: null },
    { n: 4, answer: ok },
    { n: 5, answer: failed },
  ];
  assert.deepStrictEqual(failedCases(runs), [2, 3, 5]);
  assert.deepStrictEqual(failedCases([{ n: 1, answer: ok }]), []);
  assert.deepStrictEqual(failedCases([]), []);
  // The new runs take their cases' places; the other rows stay.
  const again = [
    { n: 2, answer: ok },
    { n: 5, answer: null },
  ];
  assert.deepStrictEqual(
    mergedRuns(runs, again).map((r) => [r.n, r.answer === null ? "none" : r.answer.ok]),
    [
      [1, true],
      [2, true],
      [3, "none"],
      [4, true],
      [5, "none"],
    ],
  );
  // A case not in the earlier runs comes last; nothing before: the new runs.
  assert.deepStrictEqual(
    mergedRuns([{ n: 2 }, { n: 1 }], [{ n: 7 }, { n: 1 }]).map((r) => r.n),
    [2, 1, 7],
  );
  assert.deepStrictEqual(mergedRuns([], again), again);
  assert.deepStrictEqual(mergedRuns(runs, []), runs);
});

test("T1732: the All cases table's quantity columns from the setting, exact", () => {
  const bd = load("bd");
  const failed: RunAnswer = { schema: 1, ok: false, result: null, error: "x", stale: false };
  const c = (bd.result as { cases: { state: Record<string, number>; totals: Record<string, number> }[] }).cases[0];
  const d = (bd as unknown as { derivatives: { cases: { neutral_point: number; spiral: number }[] } }).derivatives
    .cases[0];
  const r = allCasesTables(
    [
      { n: 1, answer: bd },
      { n: 2, answer: failed },
    ],
    "avl",
    undefined,
    [3],
    ["Xnp", "beta", "CDind", "Cn", "spiral"],
  );
  assert.deepStrictEqual(r.tables[0].columns, ["case", "title", "Xnp", "beta", "CDind", "Cn", "spiral"]);
  assert.deepStrictEqual(r.tables[0].rows, [
    [
      "1",
      "0 deg. bank",
      ...[d.neutral_point, c.state.beta, c.totals.CDind, c.totals.Cn, d.spiral].map((v) => avlNumber(v, 5)),
    ],
    ["2", "failed: x", "", "", "", "", ""],
    ["3", "waiting", "", "", "", "", ""],
  ]);
  assert.strictEqual(r.tables[0].rows[0][2], "4.99297");
  // A run without derivatives leaves Xnp and spiral blank; the default columns are alpha, CL, CD, Cm, e.
  const noDerivs = { ...bd, derivatives: null } as unknown as RunAnswer;
  const blank = allCasesTables([{ n: 1, answer: noDerivs }], "avl", undefined, [], ["CL", "Xnp", "spiral"]);
  assert.deepStrictEqual(blank.tables[0].rows[0].slice(2), [avlNumber(c.totals.CL, 5), "", ""]);
  assert.deepStrictEqual(allCasesTables([]).tables[0].columns, ["case", "title", "alpha", "CL", "CD", "Cm", "e"]);
  // One column only.
  assert.deepStrictEqual(allCasesTables([{ n: 4, answer: failed }], "avl", undefined, [], ["e"]).tables[0].rows, [
    ["4", "failed: x"].concat([""]),
  ]);
});

test("T3311: the static margin in the Stability table and the All cases table", () => {
  const cases = (margin: number | null) => {
    const bd = load("bd");
    const d = (bd as unknown as { derivatives: { cases: { static_margin: number | null }[] } }).derivatives.cases[0];
    const own = d.static_margin;
    d.static_margin = margin ?? own;
    if (margin !== null && Number.isNaN(margin)) {
      d.static_margin = null;
    }
    const stability = resultTables(bd, 1).tables.find((t) => t.title === "Stability");
    const all = allCasesTables([{ n: 1, answer: bd }], "avl", undefined, [], ["margin %"]).tables[0];
    return [stability?.rows[1], all.rows[0][2]];
  };
  const label = "Static margin % of Cref (negative: unstable in pitch)";
  // bd's own, the way from the center of gravity (Xref) to the neutral point over Cref.
  const c = (load("bd") as unknown as { result: { cases: { reference: { xyz: number[]; Cref: number } }[] } }).result
    .cases[0].reference;
  const own = (100 * (4.992967 - c.xyz[0])) / c.Cref;
  assert.strictEqual(own.toFixed(3), "15.930");
  assert.deepStrictEqual(cases(null), [[label, "15.930"], "15.92967"]);
  assert.deepStrictEqual(cases(-0.0523), [[label, "-5.230"], "-5.23000"]);
  assert.deepStrictEqual(cases(NaN), [[label, "none"], ""]);
});

test("T3945: the control of one g more in a pull-up", () => {
  type Turns = { name: string; deflection: number | null; alpha: number | null }[];
  type Pull = { maneuver_point: number | null; maneuver_margin: number | null; controls: Turns };
  const rows = (change: (d: { per_g?: Pull }) => void) => {
    const bd = load("bd");
    change((bd as unknown as { derivatives: { cases: { per_g?: Pull }[] } }).derivatives.cases[0]);
    const stability = resultTables(bd, 1).tables.find((t) => t.title === "Stability");
    return (stability?.rows ?? []).slice(3);
  };
  const point = "Maneuver point (there a pull-up needs no control)";
  const margin = "Maneuver margin % of Cref";
  // bd's rudder turns next to no pitching moment, so it has no row.
  const elevator = ["elevator for one g more (deg)", "-20.8405"];
  assert.deepStrictEqual(
    rows((d) =>
      assert.deepStrictEqual(
        d.per_g?.controls.map((c) => c.name),
        ["elevator", "rudder"],
      ),
    ),
    [[point, "11.014177"], [margin, "76.142"], elevator],
  );
  // No maneuver point where the lift doesn't change with the angle of attack.
  const flat = (d: { per_g?: Pull }) => Object.assign(d.per_g ?? {}, { maneuver_point: null, maneuver_margin: null });
  assert.deepStrictEqual(rows(flat), [[point, "none"], [margin, "none"], elevator]);
  // A run case without a speed: no rows.
  assert.deepStrictEqual(
    rows((d) => delete d.per_g),
    [],
  );
});

test("T3947: the maneuver margin and the elevator per g of each case", () => {
  type Pull = { maneuver_margin: number | null; controls: { name: string; deflection: number | null }[] };
  const perG = (answer: RunAnswer) =>
    (answer as unknown as { derivatives: { cases: { per_g?: Pull }[] } }).derivatives.cases[0];
  const cells = (answers: RunAnswer[]) =>
    allCasesTables(
      answers.map((answer, k) => ({ n: k + 1, answer })),
      "avl",
      undefined,
      [],
      ["maneuver %", "elevator/g"],
    ).tables[0];
  const all = cells([load("bd"), load("bd-2")]);
  assert.deepStrictEqual(all.columns, ["case", "title", "maneuver %", "elevator/g"]);
  // The numbers of each case's own Stability table.
  for (const [k, name] of ["bd", "bd-2"].entries()) {
    const own = resultTables(load(name), k + 1).tables.find((t) => t.title === "Stability")?.rows ?? [];
    const of = (label: string) => Number(own.find(([l]) => l === label)?.[1]);
    const [margin, turn] = all.rows[k].slice(2).map(Number);
    assert.ok(Math.abs(margin - of("Maneuver margin % of Cref")) <= 0.000501, name);
    assert.ok(Math.abs(turn - of("elevator for one g more (deg)")) <= 0.000051, name);
  }
  assert.deepStrictEqual(all.rows[0].slice(2), ["76.14177", "-20.84053"]);
  // Blank without a speed, a lift slope, or a control of that name that turns the airplane.
  const [still, flat, other, idle] = [load("bd"), load("bd"), load("bd"), load("bd")];
  delete perG(still).per_g;
  const [f, o, i] = [flat, other, idle].map((a) => perG(a).per_g);
  assert.ok(f && o && i);
  f.maneuver_margin = null;
  o.controls[0].name = "stab";
  i.controls[0].deflection = null;
  const blank = cells([still, flat, other, idle]).rows.map((r) => r.slice(2));
  const [margin, turn] = all.rows[0].slice(2);
  assert.deepStrictEqual(blank, [
    ["", ""],
    ["", turn],
    [margin, ""],
    [margin, ""],
  ]);
  // Whatever capitals it has.
  o.controls[0].name = "Elevator";
  assert.strictEqual(cells([other]).rows[0][3], turn);
});

test("T1798: the failed cases' errors as text", () => {
  const bd = load("bd");
  const failed = (error: string): RunAnswer => ({ schema: 1, ok: false, result: null, error, stale: false });
  const r = allCasesTables([
    { n: 1, answer: bd },
    { n: 3, answer: failed("\nvolar trim: trim convergence failed\r\nafter 20 steps\n") },
    { n: 7, answer: null },
  ]);
  assert.strictEqual(
    errorsText(r.tables[0]),
    "case 3: volar trim: trim convergence failed\n  after 20 steps\ncase 7: the server gave no answer\n",
  );
  assert.strictEqual(errorsText(allCasesTables([{ n: 1, answer: bd }]).tables[0]), "");
});

test("T1812: the All cases heading's note after a rerun of failed cases", () => {
  const bd = load("bd");
  assert.strictEqual(
    allCasesTables([{ n: 1, answer: bd }], "avl", undefined, [], undefined, "1 of 1 failed case solved").heading,
    "Bubble Dancer RES, all cases: 1 run case; 1 of 1 failed case solved",
  );
  assert.strictEqual(allCasesTables([{ n: 1, answer: bd }]).heading, "Bubble Dancer RES, all cases: 1 run case");
});

test("T1832: the All cases table's Save JSON is one solve document of its runs", () => {
  const schema = JSON.parse(
    fs.readFileSync(path.resolve(FIXTURES, "..", "..", "..", "..", "docs", "schema", "solve.schema.json"), "utf8"),
  ) as { required: string[]; properties: Record<string, unknown> };
  const one = load("bd");
  const two = load("bd-2");
  const failed: RunAnswer = { schema: 1, ok: false, result: null, error: "volar: trim failed", stale: false };
  // Runs in any order: the cases come out in case order.
  const text = allCasesSolveJson([
    { n: 3, answer: failed },
    { n: 2, answer: two },
    { n: 4, answer: null },
    { n: 1, answer: one },
  ]);
  assert.ok(text !== undefined && text.endsWith("}\n"));
  const doc = JSON.parse(text) as Record<string, unknown> & { cases: unknown[]; skipped: unknown[] };
  for (const key of schema.required) {
    assert.ok(key in doc, key);
  }
  for (const key of Object.keys(doc)) {
    assert.ok(key in schema.properties, key);
  }
  const r1 = one.result as { file: string; run: string; cases: unknown[] };
  const r2 = two.result as { cases: unknown[] };
  assert.strictEqual(doc.file, r1.file);
  assert.strictEqual(doc.run, r1.run);
  assert.deepStrictEqual(doc.cases, JSON.parse(JSON.stringify([...r1.cases, ...r2.cases])));
  assert.deepStrictEqual(doc.skipped, [
    { case: 3, message: "volar: trim failed" },
    { case: 4, message: "the server gave no answer" },
  ]);
  // No run gave JSON: nothing to save.
  assert.strictEqual(allCasesSolveJson([{ n: 1, answer: failed }]), undefined);
  assert.strictEqual(allCasesSolveJson([]), undefined);
});

/** T2747: what bd-modes' notes hold of each mode's number: its roll time constant, a spiral that decays, its phugoid. */
const BD_NUMBERS: Readonly<Record<string, string>> = {
  roll: ", time constant 0.0451 s,",
  spiral: ", no time to double (it does not grow),",
  phugoid: ", damping ratio 0.1100,",
};

// T1917: with levels, a hover on a named mode's row names the MIL-F-8785C
// requirement its level was judged by, the words of volar_dyn::hq::requirement.
test("modes table rows name their level's requirement on hover", () => {
  const plain = load("bd-modes") as unknown as { modes: { cases: { modes: { name: string }[] }[] } };
  const modes = plain.modes.cases[0].modes.map((m) => ({ ...m, level: "two" }));
  const a = { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes }] } } as unknown as RunAnswer;
  const t = resultTables(a, 1).tables.find((x) => x.title === MODES_TABLE);
  assert.ok(t?.notes);
  assert.deepStrictEqual(
    t.notes,
    modes.map((m) =>
      MODE_REQUIREMENTS[m.name] === undefined
        ? null
        : `level 2 (acceptable)${BD_NUMBERS[m.name] ?? ""} by ${MODE_REQUIREMENTS[m.name]}`,
    ),
  );
  assert.ok(t.notes.some((n) => n?.includes("Table VI: Dutch roll")));
  assert.strictEqual(
    levelNote("short_period", "worse"),
    `level worse (worse than Level 3) by ${MODE_REQUIREMENTS.short_period}`,
  );
  // T1989: each level's meaning, in the sweep summary's words.
  assert.strictEqual(levelNote("roll", "three"), `level 3 (controllable) by ${MODE_REQUIREMENTS.roll}`);
  assert.strictEqual(levelNote("roll", "odd"), `level odd by ${MODE_REQUIREMENTS.roll}`);
  assert.strictEqual(levelNote("mode 3", "one"), null);
  assert.strictEqual(levelNote("roll", undefined), null);
  // T1994: the JSON's own requirement wins over the table.
  assert.strictEqual(levelNote("roll", "one", "a newer requirement"), "level 1 (satisfactory) by a newer requirement");
  assert.strictEqual(levelNote("roll", "one", ""), `level 1 (satisfactory) by ${MODE_REQUIREMENTS.roll}`);
  // T2356: and its own level_words (T2238) over the table's.
  assert.strictEqual(levelNote("roll", "one", "R", "newer words"), "level 1 (newer words) by R");
  assert.strictEqual(levelNote("roll", "two", "R", ""), "level 2 (acceptable) by R");
  const withReq = plain.modes.cases[0].modes.map((m) => ({ ...m, level: "one", requirement: `R ${m.name}` }));
  const b = { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes: withReq }] } } as unknown as RunAnswer;
  assert.deepStrictEqual(
    resultTables(b, 1).tables.find((x) => x.title === MODES_TABLE)?.notes,
    withReq.map((m) => `level 1 (satisfactory)${BD_NUMBERS[m.name] ?? ""} by R ${m.name}`),
  );
  // Without levels, no hovers.
  const before = resultTables({ ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer, 1);
  assert.strictEqual(before.tables.find((x) => x.title === MODES_TABLE)?.notes, undefined);
  // The same words as the Rust function (crates/volar-dyn/src/hq.rs, pinned by handling_levels.rs).
  const rust = fs.readFileSync(
    path.join(__dirname, "..", "..", "..", "..", "crates", "volar-dyn", "src", "hq.rs"),
    "utf8",
  );
  for (const req of Object.values(MODE_REQUIREMENTS)) {
    assert.ok(rust.replace(/"\s*\n\s*"/g, "").includes(`"${req}"`), req);
  }
});

// T2747: a roll, spiral or phugoid mode's number, in the command's words.
test("the number a level is judged by, exact", () => {
  const text = (x: number) => avlNumber(x, 4);
  for (const [mode, want] of [
    [{ name: "roll", time_to_half: Math.LN2 / 4, time_to_double: null }, "time constant 0.2500 s"],
    [{ name: "roll", time_to_half: 9, time_constant: 1.5, time_to_double: null }, "time constant 1.5000 s"],
    [{ name: "roll", time_to_half: null, time_to_double: 3 }, "no time constant (it does not decay)"],
    [{ name: "spiral", time_to_half: null, time_to_double: 12 }, "time to double 12.0000 s"],
    [{ name: "spiral", time_to_half: 9, time_to_double: null }, "no time to double (it does not grow)"],
    [{ name: "phugoid", damping_ratio: 0.04, time_to_double: null }, "damping ratio 0.0400"],
    [{ name: "phugoid", damping_ratio: -0.02, time_to_double: 55 }, "damping ratio -0.0200, time to double 55.0000 s"],
    [{ name: "phugoid" }, null],
    [{ name: "short_period", damping_ratio: 0.5 }, null],
    [{ name: "dutch_roll", damping_ratio: 0.5, time_to_double: 3 }, null],
    [{ name: "mode 3", time_to_double: 3 }, null],
    [{ name: "roll_spiral", damping_ratio: 0.5, natural_frequency: 0.25 }, "damping times frequency 0.1250 rad/s"],
    [{ name: "roll_spiral", damping_ratio: 0.5 }, null],
  ] as const) {
    assert.strictEqual(judgedNumber(mode, text), want, JSON.stringify(mode));
  }
  assert.strictEqual(
    levelNote("roll", "one", "R", "words", "time constant 0.2500 s"),
    "level 1 (words), time constant 0.2500 s, by R",
  );
  // The words of `volar modes --table --levels` (crates/volar-cli/src/modes.rs).
  const rust = fs.readFileSync(
    path.join(__dirname, "..", "..", "..", "..", "crates", "volar-cli", "src", "modes.rs"),
    "utf8",
  );
  for (const words of [
    "time constant {",
    "no time constant (it does not decay)",
    "time to double {",
    "no time to double (it does not grow)",
    "damping ratio {",
  ]) {
    assert.ok(rust.includes(`"${words}`), words);
  }
});

// T1995: with levels, Copy and the report list each named mode's
// requirement once (a pair once) under "Levels judged by", after the rows.
test("copies and the report list the levels' requirements", () => {
  const plain = load("bd-modes") as unknown as { modes: { cases: { modes: { name: string }[] }[] } };
  const modes = plain.modes.cases[0].modes.map((m) => ({ ...m, level: "one" }));
  const a = { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes }] } } as unknown as RunAnswer;
  const r = resultTables(a, 1);
  const t = r.tables.find((x) => x.title === MODES_TABLE);
  assert.ok(t);
  const named = [...new Set(modes.map((m) => m.name))].filter((n) => MODE_REQUIREMENTS[n] !== undefined);
  const label = (n: string) => t.rows[modes.findIndex((m) => m.name === n)][0];
  const want = [
    "Levels judged by:",
    ...named.map((n) => `${label(n)}: level 1 (satisfactory)${BD_NUMBERS[n] ?? ""} by ${MODE_REQUIREMENTS[n]}`),
  ];
  const text = tableText(t).trimEnd().split("\n");
  assert.deepStrictEqual(text.slice(text.length - want.length), want);
  // Each pair once: one line per name.
  assert.strictEqual(want.length - 1, named.length);
  const md = resultsMarkdown(r);
  for (const w of want) {
    assert.ok(md.includes(w), w);
  }
  // Without levels the copies end with the last row, as before.
  const before = resultTables({ ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer, 1);
  const bt = before.tables.find((x) => x.title === MODES_TABLE);
  assert.ok(bt);
  assert.strictEqual(tableText(bt).trimEnd().split("\n").pop(), bt.rows[bt.rows.length - 1].join("\t"));
});

// T1996: the panel's folded list holds the same lines the copies list.
test("the panel's levels list equals the copies' lines", async () => {
  const s = (await import(pathToFileURL(path.join(__dirname, "..", "..", "media", "results-state.js")).href)) as {
    notedLines(t: unknown): string[];
  };
  const plain = load("bd-modes") as unknown as { modes: { cases: { modes: { name: string }[] }[] } };
  const modes = plain.modes.cases[0].modes.map((m) => ({ ...m, level: "two" }));
  const a = { ...load("bd"), modes: { cases: [{ ...plain.modes.cases[0], modes }] } } as unknown as RunAnswer;
  const t = resultTables(a, 1).tables.find((x) => x.title === MODES_TABLE);
  assert.ok(t);
  const lines = s.notedLines(JSON.parse(JSON.stringify(t)));
  assert.ok(lines.length >= 4);
  const text = tableText(t).trimEnd().split("\n");
  assert.deepStrictEqual(text.slice(text.length - lines.length - 1), [`${t.notesHeading}:`, ...lines]);
  assert.deepStrictEqual(s.notedLines({ ...t, notesHeading: undefined }), []);
  assert.deepStrictEqual(s.notedLines({ title: "x", columns: [], rows: [] }), []);
  assert.deepStrictEqual(s.notedLines(null), []);
});

// T1989: LEVEL_MEANINGS are the sweep summary's LEVEL_WORDS, by level text.
test("T1989: the level meanings are the sweep's level words", async () => {
  const f = (await import(pathToFileURL(path.join(__dirname, "..", "..", "media", "sweep-form.js")).href)) as {
    LEVEL_WORDS: Record<number, string>;
  };
  assert.deepStrictEqual(LEVEL_MEANINGS, {
    [levelLabel("one")]: f.LEVEL_WORDS[1],
    [levelLabel("two")]: f.LEVEL_WORDS[2],
    [levelLabel("three")]: f.LEVEL_WORDS[3],
    [levelLabel("worse")]: f.LEVEL_WORDS[4],
  });
});

// T2864: the heading names what tells a case from others of its title.
test("the heading of a case without a title of its own", () => {
  const untitled = (title: string): RunAnswer => ({
    schema: 1,
    ok: true,
    result: { cases: [{ configuration: "Plane Vanilla", title }] },
    error: null,
    stale: false,
  });
  const heading = (title: string, apart?: string) => resultTables(untitled(title), 2, "avl", apart).heading;
  assert.strictEqual(heading("-unnamed-", "beta 5"), "Plane Vanilla, run case 2: beta 5");
  assert.strictEqual(heading("", "beta 5"), "Plane Vanilla, run case 2: beta 5");
  assert.strictEqual(heading("Cruise", "beta 5"), "Plane Vanilla, run case 2: Cruise, beta 5");
  // Nothing tells it apart: as ever.
  assert.strictEqual(heading("-unnamed-"), "Plane Vanilla, run case 2: -unnamed-");
  assert.strictEqual(heading("0 deg. bank", ""), "Plane Vanilla, run case 2: 0 deg. bank");
  assert.strictEqual(heading(""), "Plane Vanilla, run case 2");
  // In the copied report too.
  const r = resultTables(untitled("-unnamed-"), 2, "avl", "beta 5");
  assert.match(resultsMarkdown(r), /^#+ Plane Vanilla, run case 2: beta 5\n/);
});

// T2671: AVL's VM curves (`volar shear --torsion --json`), bd's.
test("the shear, bending and torsion tables", () => {
  const answer = { ...load("bd"), ...(load("bd-shear") as unknown as object) } as RunAnswer;
  type Station = { y: number; shear: number; moment: number; torsion: number };
  type Curves = { cases: { surfaces: { name: string; stations: Station[] }[] }[] };
  const surfaces = (answer.shear as Curves).cases[0].surfaces;
  assert.strictEqual(surfaces.length, 5);
  const { tables } = resultTables(answer, 1);
  const i = tables.findIndex((t) => t.title === SHEAR_TABLE);
  const t = tables[i];
  assert.deepStrictEqual(t.columns, ["curve", "largest", "at 2y/Bref"]);
  assert.deepStrictEqual(t.rows.slice(0, 6), [
    ["WING: shear", "0.3552928", "0.0000"],
    ["WING: bending", "0.0765073", "0.0000"],
    ["WING: torsion", "-0.0020955", "0.0000"],
    ["WING (YDUP): shear", "0.3552928", "0.0000"],
    ["WING (YDUP): bending", "-0.0765073", "0.0000"],
    ["WING (YDUP): torsion", "-0.0020955", "0.0000"],
  ]);
  assert.strictEqual(t.rows.length, 15);
  // A click anywhere on a row charts it: no link in the way.
  assert.strictEqual(t.links, undefined);
  // The rows' names are unique, so a comparison with another case finds them.
  assert.strictEqual(new Set(t.rows.map((r) => r[0])).size, 15);
  // Every curve: its points in full precision, its largest value the largest of them, its stations a table.
  surfaces.forEach((f, s) => {
    const stations = tables[i + 1 + s];
    assert.strictEqual(stations.title, shearTableTitle(f.name));
    assert.strictEqual(stations.folded, true);
    assert.deepStrictEqual(stations.columns, [
      "2y/Bref",
      "shear Vz/(q Sref)",
      "bending Mx/(q Bref Sref)",
      "torsion T/(q Bref Sref)",
    ]);
    assert.deepStrictEqual(
      stations.rows,
      f.stations.map((p) => [avlNumber(p.y, 4), ...[p.shear, p.moment, p.torsion].map((v) => avlNumber(v, 7))]),
    );
    (["shear", "moment", "torsion"] as const).forEach((key, k) => {
      const row = 3 * s + k;
      const label = stations.columns[k + 1];
      const size = Math.max(...f.stations.map((p) => Math.abs(p[key])));
      const at = f.stations.find((p) => Math.abs(p[key]) === size);
      assert.deepStrictEqual(t.rows[row], [
        `${f.name}: ${label.split(" ")[0]}`,
        avlNumber(at?.[key], 7),
        avlNumber(at?.y, 4),
      ]);
      // The vertical tail has no span along y to chart over.
      const flat = f.name === "Vertical tail";
      assert.deepStrictEqual(t.points?.[row], flat ? null : f.stations.map((p) => [p.y, p[key]]));
      assert.deepStrictEqual(t.charts?.[row], {
        label: f.name,
        axes: { x: "2y/Bref", y: label },
        stations: { table: stations.title, column: k + 1 },
      });
    });
  });
  assert.ok(t.caption?.endsWith("\nNo chart without a span along y: Vertical tail"), t.caption);
  // The Strips tables follow, and a run without the curves has none of this.
  assert.strictEqual(tables.length, resultTables(load("bd"), 1).tables.length + 6);
  assert.ok(!resultTables(load("bd"), 1).tables.some((x) => x.title.startsWith(SHEAR_TABLE)));
  // Six significant digits, when the setting asks for them.
  const s6 = resultTables(answer, 1, "significant").tables[i];
  assert.deepStrictEqual(s6.rows[8], ["Horizontal tail: torsion", "-8.25109e-7", "0.00000"]);
});

// T3967: `split_wings` of the solution, in the words of `volar check`.
test("the forces' table says that a wing's panels stand in different components", () => {
  const caption = (splits: unknown) => {
    const bd = load("bd") as unknown as { result: object };
    const a = { ...bd, result: { ...bd.result, ...(splits === undefined ? {} : { split_wings: splits }) } };
    return resultTables(a as unknown as RunAnswer, 1).tables.find((t) => t.title === "Forces and moments (FT)")
      ?.caption;
  };
  const wing = { surfaces: ["Root", "Mid", "Tip"], components: [1, 3, 5], component: 1 };
  const tail = { surfaces: ["Fin", "Stab"], components: [7, 8], component: 7 };
  const words = (names: string, numbers: string, one: number) =>
    `${names} meet at their ends but stand in components ${numbers}, so AVL's vortex cores weaken what they do to each ` +
    `other there; COMPONENT ${one} in each joins them (the note in the .avl file's editor has a quick fix).`;
  assert.strictEqual(
    caption([wing, tail]),
    `${words("Root, Mid and Tip", "1, 3 and 5", 1)}\n${words("Fin and Stab", "7 and 8", 7)}`,
  );
  for (const none of [
    undefined,
    [],
    null,
    "x",
    [{ ...wing, component: null }],
    [{ components: [1, 2], component: 1 }],
  ]) {
    assert.strictEqual(caption(none), undefined);
  }
  // The program's own words, but for its backticks and the quick fix.
  const rust = fs.readFileSync(
    path.join(__dirname, "..", "..", "..", "..", "crates", "volar-geom", "src", "split_wings.rs"),
    "utf8",
  );
  assert.ok(rust.includes("{} meet at their ends but stand in components {}, so AVL's vortex cores weaken what"));
});

// T4059: `reference_doubts` of the solution, in the program's words.
test("the forces' table says whose reference size the model has", () => {
  const caption = (more: object) => {
    const bd = load("bd") as unknown as { result: object };
    const a = { ...bd, result: { ...bd.result, ...more } } as unknown as RunAnswer;
    return resultTables(a, 1).tables.find((t) => t.title === "Forces and moments (FT)")?.caption;
  };
  const fix = "(the mark in the .avl file's editor has a quick fix)";
  const doubts = [
    { values: ["Sref"], message: "Sref is 4, half the area of surface `Wing` (8, both sides)" },
    { values: ["Bref"], message: "Bref is 5, half the span of the surfaces (10)" },
  ];
  const want = [
    `Sref is 4, half the area of surface Wing (8, both sides) ${fix}`,
    `Bref is 5, half the span of the surfaces (10) ${fix}`,
  ].join("\n");
  assert.strictEqual(caption({ reference_doubts: doubts }), want);
  const splits = [{ surfaces: ["Root", "Tip"], components: [1, 2], component: 1 }];
  const both = caption({ reference_doubts: doubts, split_wings: splits })?.split("\n");
  assert.ok(both?.[0].startsWith("Root and Tip meet at their ends"));
  assert.strictEqual(both?.slice(1).join("\n"), want);
  for (const none of [undefined, [], null, "x", [{ values: ["Sref"] }]]) {
    assert.strictEqual(caption({ reference_doubts: none }), undefined);
  }
});

// T3965: what an outer panel hands over, supra's case 5 (`joints`).
test("the shear table says what the outer panel of a wing hands over", () => {
  const of = (of: object, format?: "significant") => {
    const t = resultTables({ ...load("bd"), ...of } as RunAnswer, 5, format).tables.find(
      (t) => t.title === SHEAR_TABLE,
    );
    return (t?.caption ?? "").split("\n").slice(1);
  };
  const shear = load("supra-shear") as unknown as {
    shear: { cases: { surfaces: { stations: Record<string, number>[] }[]; joints: Record<string, number>[] }[] };
  };
  const flat = "No chart without a span along y: Fin";
  const line =
    "Outer Wing goes on from the tip of Inner Wing at 2y/Bref 0.4706: with what it hands over there, the root of " +
    "Inner Wing carries shear 0.0545581 (its own curve 0.0330559) and bending 0.0110163 (0.0037485).";
  // The mirror image's has the same sizes: one line.
  assert.deepStrictEqual(of(shear), [line, flat]);
  const [six] = of(shear, "significant");
  assert.ok(six.includes("carries shear 0.0545581 (its own curve 0.0330559) and bending 0.0110163 (0.00374849)."), six);
  // In a sideslip they differ: a line each, the left one with its sign.
  const slip = structuredClone(shear);
  slip.shear.cases[0].joints[1].root_moment *= 1.5;
  const [, left, last] = of(slip);
  assert.ok(left.startsWith("Outer Wing (YDUP) goes on from the tip of Inner Wing (YDUP) at 2y/Bref -0.4706: "), left);
  assert.ok(left.includes(" and bending -0.0165245 (-0.0037485)."), left);
  assert.strictEqual(last, flat);
  // Round-off alone, no joints (bd) and an older `volar`: none.
  const none = structuredClone(shear);
  none.shear.cases[0].joints.forEach((j) => Object.assign(j, { shear: 1e-18, moment: -1e-19 }));
  assert.deepStrictEqual(of(none), [flat]);
  assert.deepStrictEqual(of(load("bd-shear")), ["No chart without a span along y: Vertical tail"]);
});

test("T2906: a charted row has its points in the run compared with", () => {
  const shear = load("bd-shear") as unknown as { shear: { cases: { surfaces: { name: string }[] }[] } };
  const now = resultTables({ ...load("bd"), ...shear } as RunAnswer, 1);
  const before = structuredClone(shear);
  const surfaces = before.shear.cases[0].surfaces;
  const gone = surfaces.shift()?.name;
  surfaces.reverse();
  for (const f of surfaces as unknown as { stations: { moment: number }[] }[]) {
    f.stations.forEach((p) => (p.moment *= 2));
  }
  const old = resultTables({ ...load("bd"), ...before } as RunAnswer, 2);
  const table = (r: { tables: readonly ResultTable[] }) => r.tables.find((t) => t.title === SHEAR_TABLE) as ResultTable;
  const t = table(withDifferences(now, old));
  assert.strictEqual(t.was?.length, t.rows.length);
  t.rows.forEach(([name], row) => {
    const own = t.points?.[row] ?? null;
    const want = own?.map(([y, v]) => [y, name.endsWith("bending") ? 2 * v : v]);
    assert.deepStrictEqual(t.was?.[row], name.startsWith(`${gone}:`) ? null : (want ?? null), name);
  });
  assert.ok(t.was?.filter((w) => w !== null).length === 9, "three surfaces of four with a span along y");
  // A run without the curves has none, and only charted tables have the list.
  assert.deepStrictEqual(new Set(table(withDifferences(now, resultTables(load("bd"), 2))).was), new Set([null]));
  assert.ok(withDifferences(now, old).tables.every((x) => (x.was === undefined) === (x.points === undefined)));
  // Sorted with its rows.
  const o = t.rows.map((_, i) => t.rows.length - 1 - i);
  const sorted = table(orderedResults(withDifferences(now, old), new Map([[SHEAR_TABLE, o]])));
  assert.deepStrictEqual(sorted.was, [...(t.was ?? [])].reverse());
});

// T2671: answers with something missing or not finite.
test("odd shear answers", () => {
  const tablesOf = (shear: unknown) => resultTables({ ...load("bd"), shear } as RunAnswer, 1).tables;
  const plain = tablesOf(undefined).length;
  const surface = (stations: unknown) => ({ cases: [{ surfaces: [{ name: "W", stations }] }] });
  for (const none of [null, {}, { cases: [] }, { cases: [{}] }, surface([]), surface("no")]) {
    assert.strictEqual(tablesOf(none).length, plain, JSON.stringify(none));
  }
  const at = (y: number, shear: unknown) => ({ y, shear, moment: 0, torsion: 0 });
  const t = tablesOf(surface([at(0, "NaN"), at(-0.5, -2), at(-1, 1)])).find((x) => x.title === SHEAR_TABLE);
  // One station that isn't finite: no chart of that curve, the others stay.
  assert.strictEqual(t?.points?.[0], null);
  assert.deepStrictEqual(t.points[1], [
    [0, 0],
    [-0.5, 0],
    [-1, 0],
  ]);
  const whole = tablesOf(surface([at(0, 1), at(-0.5, -2), at(-1, 1)])).find((x) => x.title === SHEAR_TABLE);
  assert.deepStrictEqual(whole?.rows[0], ["W: shear", "-2.0000000", "-0.5000"]);
  assert.ok(!whole.caption?.includes("No chart"));
});

test("T2902: where each root of bd's has moved from, with the CG aft", () => {
  type Mode = { name: string; re: number; im: number };
  const modes = (name: string) => (load(name) as unknown as { modes: { cases: { modes: Mode[] }[] } }).modes;
  const [now, before] = [modes("bd-modes-aft"), modes("bd-modes")];
  const [own, old] = [now.cases[0].modes, before.cases[0].modes];
  const moves = movedRoots(now, before);
  // The modes' table pairs them [0, 1, 2, 3, 4, 7, 5, 6]; the Dutch roll's lower root isn't drawn.
  const pairs = [0, 1, 2, 3, 4, 7, 5, 6].map((k, i) => [own[i], old[k]]).filter(([r]) => r.im >= 0);
  assert.strictEqual(pairs.length, 7);
  assert.deepStrictEqual(
    moves,
    pairs.map(([r, b]) => ({ now: [r.re, r.im], from: [b.re, Math.abs(b.im)] })),
  );
  assert.ok(moves.every((m) => m.from[1] >= 0 && m.now[1] >= 0));
  // From itself, every root stays; one that has no mode to come from has no line.
  assert.ok(movedRoots(before, before).every((m) => m.now[0] === m.from[0] && m.now[1] === m.from[1]));
  assert.strictEqual(movedRoots(now, { cases: [{ modes: [old[0]] }] }).length, 1);
  // Runs without modes, or with an eigenvalue that isn't a number.
  for (const none of [undefined, null, {}, { cases: [] }, { cases: [{}] }]) {
    assert.deepStrictEqual([movedRoots(now, none), movedRoots(none, now)], [[], []]);
  }
  assert.strictEqual(movedRoots({ cases: [{ modes: [{ ...own[0], re: null }] }] }, before).length, 0);
});

// T2896: bd's modes with the CG at 3.4 and, further aft, at 5.0 (crates/volar-lsp/tests/run/bd-modes-aft.json).
test("a mode compares with the same mode, wherever it stands", () => {
  type Modes = { modes: { cases: { modes: Record<string, unknown>[] }[] } };
  const own = load("bd-modes") as unknown as Modes;
  const shapes = load("bd-mode-shapes") as unknown as Modes;
  own.modes.cases[0].modes.forEach((m, i) => (m.vector = shapes.modes.cases[0].modes[i].vector));
  const results = (m: Modes) => resultTables({ ...load("bd"), ...(m as unknown as object) } as RunAnswer, 1);
  const before = results(own);
  const now = results(load("bd-modes-aft") as unknown as Modes);
  const table = (r: Results, title: string) => {
    const t = r.tables.find((x) => x.title === title);
    assert.ok(t, title);
    return t;
  };
  const rows = [table(now, MODES_TABLE).rows, table(before, MODES_TABLE).rows];
  assert.deepStrictEqual(
    rows.map((r) => r.map((x) => x[0])),
    [
      ["roll", "short period", "short period", "Dutch roll", "Dutch roll", "phugoid", "spiral", "phugoid"],
      ["roll", "short period", "short period", "Dutch roll", "Dutch roll", "spiral", "phugoid", "phugoid"],
    ],
  );
  // The short period and the phugoid are real roots now; the spiral stands after a phugoid.
  // (The phugoid's old pair is as far from one root as from the other: the nearer root, 0.06, takes the first.)
  assert.deepStrictEqual(sameModes(rows[0], rows[1]), [0, 1, 2, 3, 4, 7, 5, 6]);
  const r = withDifferences(now, before);
  const diffs = table(r, MODES_TABLE).diffs;
  assert.ok(diffs);
  assert.ok(diffs.every((d) => d[0] === ""), "every name is one it had"); // prettier-ignore
  const spiral = [rows[0][6], rows[1][5]].map((x) => Number(x[1]));
  assert.strictEqual(Number(diffs[6][1]), Number((spiral[0] - spiral[1]).toFixed(5)));
  // Its shape's table too, by its new number, from its own before: nothing that isn't small.
  const shape = table(r, "Mode 7 shape: spiral");
  const old = table(before, "Mode 6 shape: spiral");
  shape.rows.forEach((x, i) => {
    assert.strictEqual(shape.diffs?.[i][1], cellDifference(x[1], old.rows[i][1]), x[0]);
  });
  assert.ok(shape.diffs?.some((d) => d[1] !== ""));
  // Without a table of that mode before, no differences.
  const bare = { ...before, tables: before.tables.filter((t) => !t.title.startsWith("Mode ")) };
  const alone = table(withDifferences(now, bare), "Mode 7 shape: spiral");
  assert.ok(alone.diffs?.flat().every((d) => d === ""));
});

test("a mode whose name changed says the one it had", () => {
  const modes = (rows: string[][]): Results => ({
    heading: "h",
    tables: [{ title: MODES_TABLE, columns: ["mode", "real", "imag"], rows }],
    error: null,
    stale: false,
  });
  // Two phugoids of the three before, by the nearest eigenvalues; the third is the short period now.
  const before = modes([["phugoid", "-9.0", "0.0"], ["phugoid", "-1.0", "2.0"], ["phugoid", "-1.0", "-2.0"], ["spiral", "0.1", "0.0"]]); // prettier-ignore
  const now = modes([["phugoid", "-1.5", "-2.0"], ["phugoid", "-1.5", "2.0"], ["short period", "-8.0", "0.0"]]); // prettier-ignore
  const r = withDifferences(now, before);
  assert.deepStrictEqual(r.tables[0].diffs, [["", "-0.5", ""], ["", "-0.5", ""], ["was phugoid", "+1.0", ""]]); // prettier-ignore
  // The exports have it in a column of its own.
  const cols = withDifferenceColumns(r.tables[0]);
  assert.deepStrictEqual(cols.columns, ["mode", "mode change", "real", "real change", "imag"]);
  assert.deepStrictEqual(cols.rows[2], ["short period", "was phugoid", "-8.0", "+1.0", "0.0"]);
  // More modes than before: the one left over has nothing to compare with.
  assert.deepStrictEqual(sameModes([["roll", "-1", "0"], ["roll", "-2", "0"]], [["roll", "-2", "0"]]), [undefined, 0]); // prettier-ignore
  assert.deepStrictEqual(sameModes([], [["roll", "-2", "0"]]), []);
});

// T2895: a mode's two conjugate eigenvalues have one name: each compares with its own.
test("rows of one name compare in order", () => {
  const answer = { ...load("bd"), ...(load("bd-modes") as unknown as object) } as RunAnswer;
  const r = resultTables(answer, 1);
  const names = r.tables.find((t) => t.title === MODES_TABLE)?.rows.map((row) => row[0]) ?? [];
  assert.ok(new Set(names).size < names.length, "bd has conjugate pairs");
  const same = withDifferences(r, r);
  assert.deepStrictEqual(
    same.tables.flatMap((t) => t.diffs?.flat() ?? []).filter((d) => d !== ""),
    [],
  );
  const table = (rows: string[][]): Results => ({
    heading: "h",
    tables: [{ title: "T", columns: ["mode", "imag"], rows }],
    error: null,
    stale: false,
  });
  const before = table([["a", "1.00"], ["a", "-1.00"], ["b", "3.00"]]); // prettier-ignore
  const now = table([["b", "3.50"], ["a", "1.25"], ["a", "-1.25"], ["a", "9.00"]]); // prettier-ignore
  // A third row of the name is new: nothing to compare it with.
  assert.deepStrictEqual(withDifferences(now, before).tables[0].diffs, [["", "+0.50"], ["", "+0.25"], ["", "-0.25"], ["", ""]]); // prettier-ignore
});

// T2676: b737 case 1 at Mach 0.7 (crates/volar-lsp/tests/run/b737-critical.json,
// checked against `volar solve --critical-mach --json` in
// crates/volar-cli/tests/lsp_run.rs).
test("strip tables name the strips past their critical Mach number", () => {
  type Strip = { number: number; mcr: number };
  type Case = {
    state: { Mach: number };
    critical_mach_strips?: number[];
    near_critical_strips: number[];
    surfaces: { name: string; strips: Strip[] }[];
  };
  const answer = (change: (c: Case) => void = () => undefined): RunAnswer => {
    const a = load("b737-critical");
    change((a as unknown as { result: { cases: Case[] } }).result.cases[0]);
    return a;
  };
  let c!: Case;
  const tables = resultTables(
    answer((x) => (c = x)),
    1,
  ).tables;
  const added = ["Mcr", "critical"];
  let [past, near] = [0, 0];
  for (const f of c.surfaces) {
    const t = tables.find((x) => x.title === stripTableTitle(f.name));
    assert.ok(t, f.name);
    assert.deepStrictEqual(t.columns.slice(-2), added, f.name);
    assert.strictEqual(t.rows.length, f.strips.length);
    f.strips.forEach((s, i) => {
      const [mcr, word] = t.rows[i].slice(-2);
      assert.strictEqual(mcr, s.mcr.toFixed(4));
      // Past at a Mach number above it, near within 0.05 below it.
      assert.strictEqual(word, 0.7 > s.mcr ? "past" : 0.7 > s.mcr - 0.05 ? "near" : "", `${f.name} ${s.number}`);
      past += word === "past" ? 1 : 0;
      near += word === "near" ? 1 : 0;
    });
  }
  assert.deepStrictEqual([past, near], [c.critical_mach_strips?.length, c.near_critical_strips.length]);
  assert.ok(past > 0 && near > 0);
  // The Strips table counts each surface's.
  const strips = tables.find((t) => t.title === STRIPS_TABLE);
  assert.strictEqual(strips?.columns.at(-1), "past Mcr");
  assert.deepStrictEqual(
    strips.rows.map((r) => [r[0], r.at(-1)]),
    c.surfaces.map((f) => [f.name, String(f.strips.filter((s) => s.mcr < 0.7).length)]),
  );
  // At Mach 0, and from a program that doesn't say, the tables are as before.
  for (const change of [(x: Case) => (x.state.Mach = 0), (x: Case) => delete x.critical_mach_strips]) {
    for (const t of resultTables(answer(change), 1).tables.filter((x) => x.title.startsWith("Strips"))) {
      assert.ok(!t.columns.some((l) => added.includes(l) || l === "past Mcr"), t.title);
      assert.ok(t.rows.every((r) => r.length === t.columns.length));
    }
  }
});

// T3003: a run with section polars says where each strip's profile drag comes
// from when that isn't the same for every strip, in the copies too.
test("strip tables say where the strips' profile drag comes from", () => {
  type Strip = { number: number; drag_source?: string | null };
  const sourced = (source?: (n: number) => string | null): RunAnswer => {
    const a = load("b737-critical");
    const c = (a as unknown as { result: { cases: { surfaces: { strips: Strip[] }[] }[] } }).result.cases[0];
    for (const s of c.surfaces.flatMap((f) => f.strips)) {
      if (source !== undefined) {
        s.drag_source = source(s.number);
      }
    }
    return a;
  };
  const strips = (a: RunAnswer) => resultTables(a, 1).tables.filter((t) => t.title.startsWith("Strips: "));
  const plain = strips(sourced());
  const words = ["polar", "cdcl", null];
  const mixed = strips(sourced((n) => words[n % 3]));
  assert.strictEqual(mixed.length, plain.length);
  mixed.forEach((t, k) => {
    // Before the critical Mach columns; the other columns are as they were.
    const at = t.columns.indexOf(DRAG_FROM);
    assert.strictEqual(at, t.columns.length - 3, t.title);
    assert.deepStrictEqual(
      t.columns.filter((_, j) => j !== at),
      plain[k].columns,
    );
    assert.deepStrictEqual(
      t.rows.map((r) => r.filter((_, j) => j !== at)),
      plain[k].rows,
    );
    assert.deepStrictEqual(
      t.rows.map((r) => r[at]),
      t.rows.map((r) => ["polar", "CDCL", "none"][Number(r[0]) % 3]),
      t.title,
    );
    assert.strictEqual(tableText(t).split("\n")[1].split("\t")[at], "drag from");
    assert.match(tableMarkdown(t), /\| drag from \|/);
  });
  // One strip apart is enough, on whichever surface; none apart: no column.
  const last = plain.flatMap((t) => t.rows).length;
  assert.ok(strips(sourced((n) => (n === last ? null : "polar"))).every((t) => t.columns.includes(DRAG_FROM)));
  for (const same of words) {
    assert.deepStrictEqual(strips(sourced(() => same)), plain, String(same));
  }
});

// T2944: the tables say a technology factor that isn't a conventional section's.
test("tables with critical Mach numbers name an unusual technology factor", () => {
  const at = (kappa: number, mach = 0.7): RunAnswer => {
    const a = load("b737-critical");
    const r = (a as unknown as { result: { kappa: number; cases: { state: { Mach: number } }[] } }).result;
    assert.strictEqual(r.kappa, 0.87);
    r.kappa = kappa;
    r.cases[0].state.Mach = mach;
    return a;
  };
  const said = (k: string) => `Critical Mach numbers for technology factor ${k} (volar.technologyFactor)`;
  const captions = (a: RunAnswer) => {
    const t = resultTables(a, 1).tables.filter((x) => x.columns.includes("past Mcr") || x.columns.includes("Mcr"));
    return [t.length, ...new Set(t.map((x) => x.caption))];
  };
  const [tables] = captions(at(0.87));
  assert.ok(Number(tables) > 2);
  assert.deepStrictEqual(captions(at(0.87)), [tables, undefined]);
  assert.deepStrictEqual(captions(at(0.95)), [tables, said("0.95")]);
  // Only tables with those columns: none at Mach 0.
  assert.ok(
    resultTables(at(0.95), 1).tables.every((t) => t.columns.some((c) => /Mcr$/.test(c)) || t.caption !== said("0.95")),
  );
  assert.ok(resultTables(at(0.95, 0), 1).tables.every((t) => t.caption === undefined));
  // All cases: of the cases with a count, when the column is shown.
  const all = (answers: (RunAnswer | null)[], columns = ["past Mcr"]) =>
    allCasesTables(
      answers.map((answer, i) => ({ n: i + 1, answer })),
      "avl",
      undefined,
      [],
      columns,
    ).tables[0].caption;
  assert.strictEqual(all([at(0.87), at(0.95, 0), null]), undefined);
  assert.strictEqual(all([at(0.95), null, load("bd")]), said("0.95"));
  assert.strictEqual(all([at(0.95), at(0.87), at(0.95)]), said("0.87 and 0.95"));
  assert.strictEqual(all([at(0.95)], ["CL"]), undefined);
  // T2952: compared with a run of another factor, both are named, in those tables only.
  const compared = (a: RunAnswer, b: RunAnswer) =>
    withDifferences(resultTables(a, 1), resultTables(b, 1)).tables.filter((t) => t.caption !== undefined);
  const both = (now: string, was: string) =>
    `Critical Mach numbers for technology factor ${now}, compared with ${was} (volar.technologyFactor)`;
  for (const [now, was] of [
    [0.95, 0.87],
    [0.87, 0.95],
  ]) {
    const t = compared(at(now), at(was));
    assert.strictEqual(t.length, tables);
    assert.ok(t.every((x) => x.caption === both(String(now), String(was)) && x.columns.some((c) => /Mcr$/.test(c))));
  }
  // The same factor, or a run without one: as when not compared.
  assert.deepStrictEqual(compared(at(0.87), at(0.87)), []);
  assert.deepStrictEqual([...new Set(compared(at(0.95), at(0.95)).map((t) => t.caption))], [said("0.95")]);
  assert.deepStrictEqual([...new Set(compared(at(0.95), at(0.87, 0)).map((t) => t.caption))], [said("0.95")]);
  assert.deepStrictEqual(compared(at(0.87), load("bd")), []);
});

// T2943: the count of strips past it as a column of the All cases table.
test("the All cases table counts the strips past their critical Mach number", () => {
  const at = (mach: number, past: number[]): RunAnswer => {
    const a = load("b737-critical");
    const c = (a as unknown as { result: { cases: { state: { Mach: number }; critical_mach_strips: number[] }[] } })
      .result.cases[0];
    c.state.Mach = mach;
    c.critical_mach_strips = past.length === 0 ? past : c.critical_mach_strips.concat(past);
    return a;
  };
  const runs = [at(0.7, [23]), at(0, []), at(0.6, []), load("bd")].map((answer, i) => ({ n: i + 1, answer }));
  for (const format of ["avl", "significant"] as const) {
    const t = allCasesTables(runs, format, undefined, [5], ["past Mcr", "Mach"]).tables[0];
    assert.deepStrictEqual(t.columns, ["case", "title", "past Mcr", "Mach"]);
    // 44 of the fixture's strips and the one added; none counted at Mach 0,
    // nor by a program that doesn't say (bd's fixture).
    assert.deepStrictEqual(
      t.rows.map((r) => r[2]),
      ["45", "", "0", "", ""],
    );
    assert.strictEqual(t.footer?.[2], "0 to 45");
    assert.strictEqual(t.footerRows?.[2]?.note, "low: case 3, high: case 1");
  }
});

// T3661: which case is nearest to stall, with section polars.
test("the All cases table's stalled strips and least margins", () => {
  const at = (margins: (number | null)[] | null): RunAnswer => {
    const strips = margins?.map((margin, k) => ({ strip: k + 1, margin }));
    return { ...load("bd"), decambered: strips === undefined ? null : { strips } } as RunAnswer;
  };
  const table = (answers: (RunAnswer | null)[], format: "avl" | "significant" = "avl") =>
    allCasesTables(
      answers.map((answer, i) => ({ n: i + 1, answer })),
      format,
      undefined,
      [9],
      ["CL"],
    ).tables[0];
  const answers = [at([3.25, null, 1.5]), at([-0.25, -4.12345, 2]), at(null), null, at([0, 7])];
  const t = table(answers);
  assert.deepStrictEqual(t.columns, ["case", "title", "CL", "stalled", "least margin"]);
  const last = (r: readonly string[]) => r.slice(3).map((x) => x.trim());
  assert.deepStrictEqual(t.rows.map(last), [
    ["0", "1.500"],
    ["2", "-4.123"],
    ["-", "-"],
    ["", ""],
    ["0", "0.000"],
    ["", ""],
  ]);
  assert.deepStrictEqual(
    last(t.footer ?? []),
    ["0 to 2", "-4.123 to 1.500"].map((x) => x.trim()),
  );
  assert.strictEqual(t.footerRows?.[4]?.note, "low: case 2, high: case 1");
  assert.strictEqual(table(answers, "significant").rows[1][4], "-4.12345");
  // T3662: where a click on it leads: the strip of that margin, the second surface's too.
  assert.deepStrictEqual(t.cellPick, { column: 4, note: "Run this case and show the strip that has it" });
  const names = [6, 3].map((count, i) => ({
    name: `S${i}`,
    strips: Array.from({ length: count }, (_, k) => ({ number: 6 * i + k + 1 })),
  }));
  const of = (margins: (number | null)[] | null) =>
    leastMarginStrip({ ...(at(margins) as RunAnswer), result: { cases: [{ surfaces: names }] } } as RunAnswer);
  assert.deepStrictEqual(of([3, null, 2, 4, 5, 6, 7, 1.5, 1.5]), { surface: 1, strip: 1 });
  assert.deepStrictEqual(of([3, null, -2, 4, 5, 6, 7, 1.5, 1.5]), { surface: 0, strip: 2 });
  assert.deepStrictEqual([of([null, null]), of([]), of(null), leastMarginStrip(null)], [null, null, null, null]);
  // T3748: the lift, the drag, the moment and the glide on the polars, where they are asked for.
  const sums = { CL: 1.2113708623879669, CDvis: 0.07032622467809103, CDind: 0.045731637868782954, Cm: -0.195 };
  const strips = [{ strip: 1, margin: -1 }];
  const asked = allCasesTables(
    [
      { n: 1, answer: { ...load("bd"), decambered: { ...sums, strips } } as RunAnswer },
      { n: 2, answer: { ...load("bd"), decambered: { CL: 0.5, CDvis: 0, CDind: 0, strips } } as RunAnswer },
      { n: 3, answer: at(null) },
    ],
    "avl",
    undefined,
    [],
    ["CL polars", "CD polars", "Cm polars", "CL/CD polars", "alpha"],
  ).tables[0];
  assert.deepStrictEqual(
    asked.rows.map((r) => r.slice(2, 6).map((x) => x.trim())),
    [
      ["1.21137", "0.11606", "-0.19500", "10.43765"],
      ["0.50000", "0.00000", "-", "-"],
      ["-", "-", "-", "-"],
    ],
  );
  assert.strictEqual(asked.footer?.[2].trim(), "0.50000 to 1.21137");
  // Without them the table as it was: no polars, or none at any strip.
  assert.deepStrictEqual(table([load("bd"), at(null), at([null])]).columns, ["case", "title", "CL"]);
  assert.strictEqual(table([at(null)]).cellPick, undefined);
});

// T2901: vanilla against a version of it with a finer wing, an image with
// other loads and one more surface: surfaces match by name, what only one of
// the two has gets no difference, whichever is shown. T2958: strips match by
// their place on the surface (AVL numbers them through the whole airplane),
// and a surface with another count of them has no differences and says so.
test("two versions of an airplane compare by their surfaces' names", () => {
  type Strip = Record<string, unknown> & { number: number; cl: number; dcp?: number[] };
  type Surface = { name: string; CL: number; strips: Strip[] };
  const version = (change: (surfaces: Surface[]) => void): Results => {
    const a = load("vanilla-strip-table");
    const { surfaces } = (a as unknown as { result: { cases: { surfaces: Surface[] }[] } }).result.cases[0];
    change(surfaces);
    let n = 0;
    surfaces.forEach((f) => f.strips.forEach((s) => ((s.number = ++n), (s.dcp = [s.cl, 1]))));
    return resultTables(a, 1);
  };
  let names: string[] = [];
  let strips = 0;
  const first = version((f) => ([names, strips] = [f.map((x) => x.name), f[0].strips.length]));
  const [wing, image] = names;
  const second = version((f) => {
    f[0].strips.push({ ...f[0].strips[strips - 1] });
    f[1].strips = f[1].strips.map((s) => ({ ...s, cl: s.cl + 0.25 }));
    // The new surface stands first, so that no surface keeps its place.
    f.unshift({ ...f[1], name: "Canard", strips: f[1].strips.map((s) => ({ ...s })) });
  });
  // T2959: of two surfaces of one name, the one without a twin is the other run's own.
  const twins = version((f) => f.push({ ...f[0], strips: [] }, { ...f[1], strips: [], name: "Fin" }));
  const alone = comparedCases(first, twins, 1).tables.find((t) => t.title === STRIPS_TABLE);
  assert.strictEqual(alone?.caption, `Only in the other run: ${wing}, Fin`);
  const of = (r: Results, title: string) => {
    const t = r.tables.find((x) => x.title === title);
    assert.ok(t?.diffs, title);
    return { ...t, diffs: t.diffs };
  };
  const blank = (d: readonly (readonly string[])[]) => d.every((r) => r.every((x) => x === ""));
  for (const [now, was, sign, more] of [
    [second, first, "+", true],
    [first, second, "-", false],
  ] as const) {
    const r = comparedCases(now, was, 1, undefined, "absolute", "file:///r/other.avl");
    const counts = more ? [strips + 1, strips] : [strips, strips + 1];
    for (const title of [stripTableTitle, dcpTableTitle]) {
      const w = of(r, title(wing));
      assert.strictEqual(w.rows.length, counts[0]);
      assert.ok(blank(w.diffs));
      assert.strictEqual(w.caption, `Strips not compared: ${counts[0]} here, ${counts[1]} in the other run`);
      // The image has as many strips, under other numbers.
      const m = of(r, title(image));
      assert.strictEqual(m.rows.length, strips);
      assert.strictEqual(m.rows[0][0], String(more ? 2 * strips + 2 : strips + 1));
      assert.strictEqual(m.caption, undefined);
      const at = title === stripTableTitle ? m.columns.indexOf("cl") : 1;
      const change = title === stripTableTitle ? `${sign}0.2500` : `${sign}0.25000`;
      m.diffs.forEach((d, j) =>
        assert.deepStrictEqual(
          d,
          d.map((_, k) => (k === at ? change : "")),
          `strip ${j + 1}`,
        ),
      );
      // The tails keep every number.
      names.slice(2).forEach((n) => {
        assert.ok(blank(of(r, title(n)).diffs), n);
        assert.strictEqual(of(r, title(n)).caption, undefined);
      });
    }
    // The Strips table: the wing's strip count changed, the others' numbers nowhere.
    const s = of(r, STRIPS_TABLE);
    assert.strictEqual(s.rows.length, names.length + (more ? 1 : 0));
    for (const [i, row] of s.rows.entries()) {
      const want = row[0] === wing ? ["", `${sign}1`, "", ""] : ["", "", "", ""];
      assert.deepStrictEqual(s.diffs[i].slice(0, 4), want, row[0]);
    }
    // T2959: a surface that only the other version has is named there.
    assert.strictEqual(s.caption, more ? undefined : "Only in the other run: Canard");
    const canard = r.tables.find((t) => t.title === stripTableTitle("Canard"));
    assert.strictEqual(canard !== undefined, more);
    assert.ok(blank(canard?.diffs ?? []));
    assert.strictEqual(canard?.caption, undefined);
  }
});

// T3651: which strips stall on their section polars (`volar solve --decamber`), a folded table for each surface with polars.
test("the stall margins' tables", () => {
  const strip = (number: number, cl: number) => ({ number, cl });
  const on = (n: number, margin: number | null) => ({
    strip: n,
    cl: 1.19672,
    cd: margin === null ? null : 0.046778,
    decambering: margin === null ? null : -5.99583,
    alpha_eff: margin === null ? null : 19 - margin,
    alpha_stall: margin === null ? null : 19,
    margin,
  });
  const tables = (stalled: number[], margins: (number | null)[], madeUp?: number[], madeUpPolars?: string) => {
    const surfaces = [
      { name: "Wing", strips: [1, 2, 3, 4].map((n) => strip(n, 1.5)) },
      { name: "Tail", strips: [strip(5, 0.25), strip(6, 0.5)] },
      { name: "Fin", strips: [strip(7, 0)] },
    ];
    const decambered = {
      CL: 1.28161,
      CDvis: 0.055,
      stalled,
      warning: null,
      strips: margins.map((m, k) => on(k + 1, m)),
      made_up: madeUp,
    };
    const result = { cases: [{ totals: { CL: 1.9 }, surfaces }] };
    const more = { decambered, madeUpPolars };
    const answer = { schema: 1, ok: true, result, error: null, stale: false, ...more } as RunAnswer;
    return resultTables(answer, 1).tables.filter((t) => t.title.startsWith("Stall margins: "));
  };
  // T3736: an older program's answer, without the induced drag, has no table of the airplane.
  const titles = resultTables(
    {
      ...{
        schema: 1,
        ok: true,
        error: null,
        stale: false,
        decambered: { CL: 1, CDvis: 0.05, stalled: [], strips: [] },
      },
      result: { cases: [{ totals: { CL: 1.9 }, surfaces: [] }] },
    } as RunAnswer,
    1,
  ).tables.map((t) => t.title);
  assert.ok(!titles.includes(POLARS_TABLE), titles.join());
  const airplane =
    "The strips on their section polars give the airplane CL 1.2816, where the other tables, the lattice's, have 1.9000 (volar solve --decamber; angles in degrees)";
  const [wing, tail, ...rest] = tables([1, 3, 4], [-1.11939, 0.5, -2, -3, 4.25, 2.0004, null]);
  // None for the fin, which has no polar.
  assert.deepStrictEqual(rest, []);
  assert.strictEqual(wing.title, "Stall margins: Wing");
  assert.deepStrictEqual(wing.columns, [
    "j",
    "cl (lattice)",
    "cl on the polar",
    "cd",
    "camber change",
    "alpha eff",
    "alpha stall",
    "margin",
    "stalled",
  ]);
  const cells = (t: typeof wing) => t.rows.map((r) => r.map((c) => c.trim()));
  const same = ["1.5000", "1.1967", "0.04678", "-5.996"];
  assert.deepStrictEqual(cells(wing), [
    ["1", ...same, "20.119", "19.000", "-1.119", "yes"],
    ["2", ...same, "18.500", "19.000", "0.500", ""],
    ["3", ...same, "21.000", "19.000", "-2.000", "yes"],
    ["4", ...same, "22.000", "19.000", "-3.000", "yes"],
  ]);
  assert.strictEqual(
    wing.caption,
    `3 of 4 strips past their section's largest lift: 1, 3-4; the least margin is -3.000 deg, on strip 4\n${airplane}`,
  );
  assert.strictEqual(tail.caption, `No strip stalls; the smallest margin is 2.000 deg, on strip 6\n${airplane}`);
  // T3662: the strip it names, which a click on it picks.
  assert.deepStrictEqual(
    [wing.captionPick, tail.captionPick],
    [
      { text: "strip 4", row: 3 },
      { text: "strip 6", row: 1 },
    ],
  );
  assert.deepStrictEqual([wing.folded, wing.strips, tail.rows.length], [true, true, 2]);
  // T3658: polars carried on: a column for the strips on the made-up part, and from where it is.
  const note = "above 20 deg the polars are made up, by a formula";
  const [on1, on2] = tables([1, 3, 4], [-1.11939, 0.5, -2, -3, 4.25, 2.0004, null], [1, 4], note);
  assert.deepStrictEqual(on1.columns, [...wing.columns, "made up"]);
  assert.deepStrictEqual(
    cells(on1),
    cells(wing).map((r, k) => [...r, ["yes", "", "", "yes"][k]]),
  );
  assert.deepStrictEqual(
    cells(on2),
    cells(tail).map((r) => [...r, ""]),
  );
  assert.strictEqual(
    on1.caption,
    `${wing.caption?.replace("--decamber;", "--decamber --extend-polars;")}\nPolars that end too early for this state are carried on: ${note}`,
  );
  // A strip without a polar on a surface with some has dashes.
  const [mixed] = tables([], [1, null, 2, 3, null, null, null]);
  assert.deepStrictEqual(cells(mixed)[1], ["2", "1.5000", "1.1967", "-", "-", "-", "-", "-", ""]);
  // Why there are none, under the table of the surfaces.
  const refused = {
    ...{ schema: 1, ok: true, error: null, stale: false, decambered: null, notDecambered: "at alpha 0" },
    result: { cases: [{ totals: { CL: 1 }, surfaces: [{ name: "Wing", strips: [strip(1, 1)] }] }] },
  } as RunAnswer;
  const captions = resultTables(refused, 1).tables.map((t) => [t.title, t.caption]);
  assert.deepStrictEqual(
    captions.filter(([title]) => /^Strips$|Stall/.test(title ?? "")),
    [["Strips", "No stall margins: at alpha 0"]],
  );
  // No polars at all, or not asked for: no table.
  assert.deepStrictEqual(tables([], [null, null, null, null, null, null, null]), []);
  assert.deepStrictEqual(tables([], []), []);
  assert.deepStrictEqual(
    [[], [4], [1, 2], [1, 3, 4, 5, 9, 11, 12]].map((xs) => numberRuns(xs)),
    ["", "4", "1-2", "1, 3-5, 9, 11-12"],
  );
});

test("a run with section polars shows the airplane's lift and drag on them (T3736)", () => {
  const table = (totals: object, decambered: unknown) =>
    resultTables(
      {
        ...{ schema: 1, ok: true, error: null, stale: false, decambered },
        result: { cases: [{ totals, surfaces: [] }] },
      } as RunAnswer,
      1,
    ).tables.filter((t) => t.title === POLARS_TABLE);
  // `volar solve --decamber --json` of test.avl with a polar that stalls at 14 degrees: at 4 and 14 degrees.
  const strips = Array.from({ length: 41 }, (_, k) => ({ strip: k + 1 }));
  const before = table(
    { CL: 1.1974580988571106, CDvis: 0.059473252027734166, CDff: 0.0361133080598829, Cm: 0.3486839876571667 },
    {
      CL: 1.0070163953122757,
      CDvis: 0.02874414018882288,
      CDind: 0.026309520934362656,
      Cm: 0.2516872723876432,
      stalled: [],
      strips,
    },
  );
  const past = table(
    { CL: 2.1220878222395507, CDvis: 0.06372473777317283, CDff: 0.1159938205318322, Cm: 0.14034557066105555 },
    {
      ...{
        CL: 1.2113708623879669,
        CDvis: 0.07032622467809103,
        CDind: 0.045731637868782954,
        Cm: -0.19574481251930975,
        strips,
      },
      stalled: Array.from({ length: 16 }, (_, k) => k + 1),
    },
  );
  const cells = (tables: typeof past) => tables.map((t) => t.rows.map((r) => r.map((c) => c.trim())));
  assert.deepStrictEqual(past[0].columns, ["", "lattice", "on the polars"]);
  // T4040: with stalled strips, what such a state is good for; the copied table is the one without.
  assert.deepStrictEqual([before[0].more, past[0].more], [undefined, PAST_STALL]);
  for (const text of [tableText, tableMarkdown]) {
    assert.strictEqual(text(past[0]), text({ ...past[0], more: undefined }));
  }
  assert.deepStrictEqual(cells(before), [
    [
      ["CL", "1.19746", "1.00702"],
      ["CDvis", "0.05947", "0.02874"],
      ["CDind (wake)", "0.03611", "0.02631"],
      ["Cm", "0.34868", "0.25169"],
      ["CL/CD", "12.53", "18.29"],
    ],
  ]);
  assert.deepStrictEqual(cells(past), [
    [
      ["CL", "2.12209", "1.21137"],
      ["CDvis", "0.06372", "0.07033"],
      ["CDind (wake)", "0.11599", "0.04573"],
      ["Cm", "0.14035", "-0.19574"],
      ["CL/CD", "11.81", "10.44"],
    ],
  ]);
  assert.match(
    before[0].caption ?? "",
    /^No strip is past its section's largest lift, which the lattice doesn't know\./,
  );
  assert.match(past[0].caption ?? "", /^16 of 41 strips are past their section's largest lift/);
  // An older program's answer has no moment. Without any drag there is no glide; without a solution, or without the polars, no table.
  const still = { CL: 0, CDvis: 0, CDind: 0, stalled: [], strips };
  assert.deepStrictEqual(cells(table({ CL: 0.5, CDvis: 0, CDff: 0 }, still))[0][3], ["CL/CD", "-", "-"]);
  assert.deepStrictEqual(table({ CL: 1 }, { ...still, CL: null, CDvis: null, CDind: null }), []);
  assert.deepStrictEqual(table({ CL: 1 }, null), []);
});

// T3910: whatever an answer lacks (one of an older program, or of a case
// without it) or can't give (`null`: JSON has no NaN), no table, caption or
// note shows a raw `undefined`, `null`, `NaN` or `[object Object]`. ESLint
// refuses them in the texts of src/; here every key of the recorded answers
// goes away or turns null in turn, wherever it stands. Only the rows' own
// labels stay (a surface's or control's `name`, the two of a wake's warning, the `state` of a mode's shape):
// the schema asks for them, and the program always has one.
test("T3910: no table shows a raw value for what an answer lacks", () => {
  const label = (key: string, v: unknown) =>
    ["name", "downstream", "upstream"].includes(key) || (key === "state" && typeof v === "string");
  const changed = (v: unknown, key: string, by: "gone" | "null"): unknown =>
    Array.isArray(v)
      ? v.map((x) => changed(x, key, by))
      : typeof v === "object" && v !== null
        ? Object.fromEntries(
            Object.entries(v)
              .filter(([k, x]) => by === "null" || k !== key || label(k, x))
              .map(([k, x]) => [k, k === key && !label(k, x) ? null : changed(x, key, by)]),
          )
        : v;
  const keysOf = (v: unknown, keys: Set<string>) => {
    if (typeof v === "object" && v !== null) {
      for (const [k, x] of Object.entries(v)) {
        if (!Array.isArray(v)) {
          keys.add(k);
        }
        keysOf(x, keys);
      }
    }
    return keys;
  };
  const cells = (answer: unknown) => {
    const t = resultTables(answer as RunAnswer, 1).tables;
    return t.find((x) => x.columns.includes("Xnp % Cref"))?.rows[0];
  };
  const bd = load("bd");
  assert.strictEqual(cells(bd)?.at(-1), "-344.22");
  assert.strictEqual(cells(changed(bd, "Cref", "gone"))?.at(-1), "-");
  assert.strictEqual(cells(changed(bd, "CLa", "null"))?.[1], "");
  let read = 0;
  const shown = new Set<string>();
  for (const file of fs.readdirSync(FIXTURES).filter((f) => f.endsWith(".json"))) {
    const name = file.replace(".json", "");
    const whole = load(name);
    for (const key of ["", ...keysOf(whole, new Set())]) {
      for (const by of ["gone", "null"] as const) {
        const answer = changed(whole, key, by) as RunAnswer;
        for (const format of ["avl", "significant"] as const) {
          const r = resultTables(answer, 1, format);
          const text = resultsMarkdown(r);
          for (const raw of text.match(/.{0,40}(\b(undefined|null|NaN|Infinity)\b|\[object ).{0,20}/g) ?? []) {
            shown.add(`${name}, ${key} ${by}: ${raw}`);
          }
          read++;
        }
      }
    }
  }
  assert.deepStrictEqual([...shown], []);
  assert.ok(read > 1000, String(read));
});
