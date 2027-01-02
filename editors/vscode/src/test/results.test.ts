// T120: the results panel opens beside vanilla.avl when a run case runs
// from the tree, and draws the answer: vanilla's tables with the `volar`
// program CI bundles (T1618) or one on PATH, else the server's "can't find
// the volar program" message.

import * as assert from "assert";
import { spawnSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { assertCopied, assertPictureOf, unlike } from "./png";
import { solved } from "./bundled";
import { removeFolder } from "./folders";
import { nextReport } from "./reports";
import { AUTORUN_DELAY_MS } from "../commands/autorun";
import { COMMANDS } from "../commands/messages";
import type { RunAnswer, RunEvent } from "../commands/report";
import type { ColouredReport } from "../panels/geometry";
import type { ResultsReport } from "../panels/results";
import {
  ALL_CASES_TABLE,
  allCasesTables,
  DESIGN_DERIVATIVES,
  leastMarginStrip,
  POLARS_TABLE,
  resultTables,
  resultsCsv,
  resultsMarkdown,
  tableMarkdown,
  tableText,
  THREE_CHECKS,
  WHOLE_ANGLES_TABLE,
} from "../panels/results-tables";

/**
 * Runs `command`, which asks with lists, and accepts each list's first item
 * whenever it is up; the command's result. VS Code closes a list, as if Esc
 * was pressed, when the focus goes elsewhere, and on a CI machine it may (on
 * GitHub's Macs nobody brings the window to the front): the lists stay up
 * here, also with the focus moved to the editor before each answer.
 */
async function acceptLists(command: string): Promise<unknown> {
  const config = vscode.workspace.getConfiguration("workbench.quickOpen");
  await config.update("closeOnFocusLost", false, vscode.ConfigurationTarget.Global);
  try {
    let done = false;
    const answer = Promise.resolve(vscode.commands.executeCommand(command)).finally(() => (done = true));
    const end = Date.now() + 60_000;
    while (!done && Date.now() < end) {
      await vscode.commands.executeCommand("workbench.action.focusActiveEditorGroup");
      await vscode.commands.executeCommand("workbench.action.acceptSelectedQuickOpenItem");
      await new Promise((r) => setTimeout(r, 300));
    }
    assert.ok(done, "every list was answered");
    return await answer;
  } finally {
    await config.update("closeOnFocusLost", undefined, vscode.ConfigurationTarget.Global);
  }
}

suite("results panel", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  test("running vanilla's case 1 opens the panel and draws the answer", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "vanilla.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results && a.runner, "the server is running");
    const results = a.results;
    const drawn = nextReport(results, "drawn");
    await vscode.commands.executeCommand("volar.runCase", uri, 1);
    const r = await drawn;
    assert.strictEqual(results.last?.case, 1);
    assert.strictEqual(results.last?.uri, uri.toString());
    const shown = results.current;
    assert.ok(shown);
    if (solved(results.last?.answer)) {
      assert.strictEqual(r.heading, "Plane Vanilla, run case 1: beta 0");
      // 8, the Strips table (T1632), then each surface's strips (T1626) and
      // Delta Cp (T1694), folded.
      const surfaces = ["Wing", "Wing (YDUP)", "H-stab", "H-stab (YDUP)", "V-stab"];
      assert.deepStrictEqual(
        resultTables(results.last?.answer as RunAnswer, 1).tables.map((t) => t.title),
        [
          "Reference",
          "Flight state",
          "Control deflections",
          "Forces and moments (FT)",
          "Stability derivatives (ST)",
          "Control derivatives (ST, per degree)",
          "Stability",
          "Derivatives by surface",
          "Strips",
          ...surfaces.map((s) => `Strips: ${s}`),
          ...surfaces.map((s) => `Delta Cp: ${s}`),
        ],
      );
      assert.strictEqual(r.tables, 19);
      assert.strictEqual(r.folded, 10);
      assert.strictEqual(shown.error, null);
    } else {
      assert.strictEqual(r.heading, "run case 1: beta 0");
      assert.strictEqual(r.tables, 0);
      const cli = process.env.VOLAR_CLI ?? "";
      const why = cli === "" ? "can't find the volar program: " : `can't run ${cli}: `;
      assert.ok(shown.error?.startsWith(why), String(shown.error));
    }
    // T1626: a strip node scrolls the panel to its row (only after a run
    // that gave the strips; another case or no strips: nothing).
    assert.strictEqual(results.revealStrip(2, 0, 3), false, "another case");
    if (solved(results.last?.answer)) {
      const scrolled = new Promise<ResultsReport>((resolve) => {
        const d = results.onDidReport((m) => {
          if (m.type === "scrolled") {
            d.dispose();
            resolve(m);
          }
        });
      });
      assert.strictEqual(results.revealStrip(1, 2, 3), true);
      assert.deepStrictEqual(await scrolled, {
        type: "scrolled",
        title: "Strips: H-stab",
        found: true,
        unfolded: true,
        row: 3,
      });
    } else {
      assert.strictEqual(results.revealStrip(1, 0, 0), false, "no strips");
    }

    // T2864: the heading names a case of an untitled lot whichever file the tree shows.
    await vscode.window.showTextDocument(vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl")));
    await a.tree?.refresh();
    await vscode.commands.executeCommand("volar.runCase", uri, 2);
    assert.match(results.current?.heading ?? "", /(^|, )run case 2: beta 5$/);
  });
  // T2676: b737 flies at Mach 0.7, so its strip tables name the strips past
  // their critical Mach number (the numbers: src/unit-test/results.test.ts).
  test("b737: the strip tables have the critical Mach numbers", async function () {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.results);
    const results = a.results;
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "b737.avl"));
    const drawn = new Promise<void>((resolve) => {
      const d = results.onDidReport((r) => {
        if (r.type === "drawn" && results.last?.uri === uri.toString()) {
          d.dispose();
          resolve();
        }
      });
    });
    await vscode.window.showTextDocument(uri);
    await vscode.commands.executeCommand("volar.runCase", uri, 1);
    await drawn;
    if (!solved(results.last?.answer)) {
      this.skip();
    }
    const tables = resultTables(results.last?.answer as RunAnswer, 1).tables;
    const wing = tables.find((t) => t.title === "Strips: Wing");
    assert.deepStrictEqual(wing?.columns.slice(-2), ["Mcr", "critical"]);
    assert.strictEqual(wing.rows[0].at(-1), "past");
    const surfaces = tables.find((t) => t.title === "Strips");
    assert.deepStrictEqual([surfaces?.columns.at(-1), surfaces?.rows[0].at(-1)], ["past Mcr", "22"]);
    // T2940: and the 3D view colours by how far past they are.
    const coloured = new Promise<ColouredReport>((resolve) => {
      const d = a.geometry?.onDidColour((r) => {
        if (r.quantity === "m_mcr") {
          d?.dispose();
          resolve(r);
        }
      });
    });
    await vscode.window.showTextDocument(uri);
    await vscode.commands.executeCommand("volar.showGeometry");
    a.geometry?.setQuantity("m_mcr");
    const r = await coloured;
    a.geometry?.setQuantity("cl");
    const c = (
      results.last?.answer as unknown as { result: { cases: { surfaces: { strips: { mcr: number }[] }[] }[] } }
    ).result.cases[0];
    const past = 0.7 - Math.min(...c.surfaces.flatMap((f) => f.strips.map((t) => t.mcr)));
    assert.ok(past > 0.05);
    assert.deepStrictEqual([r.min, r.max, r.range, r.map], [-past, past, "auto", "blue-white-red"]);
    // T2944: supercritical sections' numbers with the setting, which the next run takes.
    const config = () => vscode.workspace.getConfiguration("volar");
    await config().update("technologyFactor", 0.95, vscode.ConfigurationTarget.Global);
    try {
      await vscode.commands.executeCommand("volar.runCase", uri, 1);
    } finally {
      await config().update("technologyFactor", undefined, vscode.ConfigurationTarget.Global);
    }
    const raised = resultTables(results.last?.answer as RunAnswer, 1).tables.find((t) => t.title === "Strips: Wing");
    assert.match(raised?.caption ?? "", /technology factor 0\.95 /);
    wing.rows.forEach((row, i) => {
      const up = Number(raised?.rows[i].at(-2)) - Number(row.at(-2));
      assert.ok(up > 0.0799 && up < 0.12, `strip ${row[0]}: up ${up}`);
    });
  });
  // T1620: with bd's answer shown (crates/volar-lsp/tests/run/bd.json, so
  // this runs without the `volar` program), the Copy button puts its table
  // on the clipboard and Export CSV writes every table.
  test("the Copy button copies a table; Export CSV writes them all", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results);
    const results = a.results;
    const next = <T extends ResultsReport["type"]>(type: T) => nextReport(results, type);
    const fixture = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run", "bd.json");
    const answer = JSON.parse(fs.readFileSync(fixture, "utf8")) as RunEvent["answer"];
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl")).toString();
    const drawn = next("drawn");
    results.show({ uri, case: 1, answer });
    const d = await drawn;
    assert.strictEqual(d.tables, 8);
    // T1646: the toolbar (no Clear differences without a comparison).
    assert.deepStrictEqual(d.buttons, [
      "report",
      "save-report",
      "save-json",
      "open-json",
      "export",
      "trefftz",
      "pin",
      "compare",
      "keys",
    ]);
    const shown = results.current;
    assert.ok(shown);
    await vscode.env.clipboard.writeText("");
    const copied = next("copied");
    assert.strictEqual(results.press("copy", "Forces and moments (FT)"), true);
    assert.deepStrictEqual(await copied, { type: "copied", title: "Forces and moments (FT)", found: true, as: "text" });
    const ft = shown.tables.find((t) => t.title === "Forces and moments (FT)");
    assert.ok(ft);
    assert.strictEqual(await vscode.env.clipboard.readText(), tableText(ft));
    assert.match(await vscode.env.clipboard.readText(), /^Forces and moments \(FT\)\n\tvalue\nCXtot\t0\.00562\n/);
    assert.strictEqual(await results.copy("no such table"), undefined);
    // T1635: the MD button, the same table as Markdown.
    const md = next("copied");
    assert.strictEqual(results.press("markdown", "Forces and moments (FT)"), true);
    assert.deepStrictEqual(await md, { type: "copied", title: "Forces and moments (FT)", found: true, as: "markdown" });
    assert.strictEqual(await vscode.env.clipboard.readText(), tableMarkdown(ft));
    assert.match(
      await vscode.env.clipboard.readText(),
      /^### Forces and moments \(FT\)\n\n\|  \| value \|\n\| --- \| ---: \|\n/,
    );
    // T1641: Copy report, every table as Markdown.
    const reported = next("reported");
    assert.strictEqual(results.press("report"), true);
    assert.deepStrictEqual(await reported, { type: "reported", copied: true });
    assert.strictEqual(await vscode.env.clipboard.readText(), resultsMarkdown(shown));
    // The export, to a file given here (the button opens a save dialog).
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-csv-"));
    const target = vscode.Uri.file(path.join(dir, "bd-case-1.csv"));
    assert.strictEqual((await results.exportCsv(target))?.fsPath, target.fsPath);
    assert.strictEqual(fs.readFileSync(target.fsPath, "utf8"), resultsCsv(shown));
    // T1645: Save report, to a file given here.
    const mdFile = vscode.Uri.file(path.join(dir, "bd-case-1.md"));
    assert.strictEqual((await results.saveReport(mdFile))?.fsPath, mdFile.fsPath);
    assert.strictEqual(fs.readFileSync(mdFile.fsPath, "utf8"), resultsMarkdown(shown));
    // T1818: Save JSON, the run's answer as it came.
    const jsonFile = vscode.Uri.file(path.join(dir, "bd-case-1.volar-solve.json"));
    assert.strictEqual((await results.saveJson(jsonFile))?.fsPath, jsonFile.fsPath);
    assert.deepStrictEqual(
      JSON.parse(fs.readFileSync(jsonFile.fsPath, "utf8")),
      JSON.parse(JSON.stringify(answer?.result)),
    );
    // T1819: and the run's derivatives beside it (this run asked for no modes).
    const derivs = path.join(dir, "bd-case-1.volar-derivs.json");
    assert.deepStrictEqual(
      JSON.parse(fs.readFileSync(derivs, "utf8")),
      JSON.parse(JSON.stringify(answer?.derivatives)),
    );
    assert.ok(!fs.existsSync(path.join(dir, "bd-case-1.volar-modes.json")));
    // T1669: a re-run keeps the table at the top of the view there.
    const scrolledSt = next("scrolled");
    assert.strictEqual(results.reveal("Stability derivatives (ST)"), true);
    assert.strictEqual((await scrolledSt).found, true);
    const keptDrawn = next("drawn");
    results.show({ uri, case: 1, answer });
    const topKept = await keptDrawn;
    assert.notStrictEqual(topKept.keptTop, null);
    assert.strictEqual(topKept.topTitle, topKept.keptTop);
    // T1672: a re-run without the derivatives keeps the nearest table
    // before them at the top instead.
    const before = shown.tables.map((t) => t.title);
    const noDerivs = { ...(answer as object), derivatives: null } as RunEvent["answer"];
    const after = resultTables(noDerivs as NonNullable<RunEvent["answer"]>, 1).tables.map((t) => t.title);
    assert.ok(!after.includes("Stability derivatives (ST)"));
    const st = before.indexOf("Stability derivatives (ST)");
    const nearest = before
      .slice(0, st)
      .reverse()
      .find((t) => after.includes(t));
    assert.ok(nearest !== undefined);
    const nearDrawn = next("drawn");
    results.show({ uri, case: 1, answer: noDerivs });
    const near = await nearDrawn;
    assert.strictEqual(near.keptTop, "Stability derivatives (ST)");
    assert.strictEqual(near.topTitle, nearest);
    // And back: the full answer again (T1681: the view has not moved, so
    // the ST table returns to the top).
    const backDrawn = next("drawn");
    results.show({ uri, case: 1, answer });
    const back = await backDrawn;
    assert.strictEqual(back.keptTop, nearest);
    assert.strictEqual(back.topTitle, "Stability derivatives (ST)");
    // T1643: the filter box keeps the rows named with "Cl" in any case
    // (and every row of a table whose title holds it), hides the tables
    // left empty, and stays across a re-run; blank shows every row again.
    const all = shown.tables.reduce((n, t) => n + t.rows.length, 0);
    assert.strictEqual(d.rows, all);
    const kept = shown.tables.map(
      (t) =>
        t.rows.filter((r) => t.title.toLowerCase().includes("cl") || (r[0] ?? "").toLowerCase().includes("cl")).length,
    );
    const clRows = kept.reduce((n, k) => n + k, 0);
    assert.ok(clRows > 0 && clRows < all, `${clRows} of ${all}`);
    let filtered = next("filtered");
    assert.strictEqual(results.filter("Cl"), true);
    // T1650: the shown rows with "cl" in their own name have it marked.
    const named = shown.tables.reduce(
      (n, t) => n + t.rows.filter((r) => (r[0] ?? "").toLowerCase().includes("cl")).length,
      0,
    );
    assert.ok(named > 0);
    assert.deepStrictEqual(await filtered, {
      type: "filtered",
      filter: "Cl",
      rows: clRows,
      tables: kept.filter((k) => k > 0).length,
      marked: named,
    });
    const again = next("drawn");
    results.show({ uri, case: 1, answer });
    assert.strictEqual((await again).rows, clRows);
    filtered = next("filtered");
    assert.strictEqual(results.filter("  "), true);
    assert.deepStrictEqual(await filtered, { type: "filtered", filter: "  ", rows: all, tables: 8, marked: 0 });
    // T1655: a value condition keeps the rows with a number past it (bd
    // case 1: Sref, Cref, Bref, Xref, Alpha, CLtot, CLff, e, CL, Xnp, the
    // static margin, the spiral parameter, the maneuver point and margin, and by surface the wing, the tail and the sum;
    // Zref 0.50000 only with >=), alone or with a name.
    for (const [text, rows, tables, marked] of [
      [">0.5", 17, 6, 0],
      [">=0.5", 18, 6, 0],
      ["cl >0.5", 4, 3, 4],
    ] as const) {
      filtered = next("filtered");
      assert.strictEqual(results.filter(text), true);
      assert.deepStrictEqual(await filtered, { type: "filtered", filter: text, rows, tables, marked });
    }
    // T1661: a column's condition: alpha>1 keeps the ST table's CL row,
    // Cm<-0.01 the control derivatives' elevator row; a column no table
    // has keeps nothing and says so.
    // T1666: several conditions, each met: alpha between 0 and 1 is the
    // ST table's CD row; a number above 0.5 and one below 1 holds for
    // CLtot and CLff (FT), CL (ST) and the same three by surface.
    for (const [text, rows, tables] of [
      ["alpha>1", 1, 1],
      ["Cm<-0.01", 1, 1],
      ["alpha>0 alpha<1", 1, 1],
      [">0.5 <1", 6, 3],
    ] as const) {
      filtered = next("filtered");
      assert.strictEqual(results.filter(text), true);
      assert.deepStrictEqual(await filtered, { type: "filtered", filter: text, rows, tables, marked: 0 });
    }
    filtered = next("filtered");
    assert.strictEqual(results.filter("gamma>0"), true);
    assert.deepStrictEqual(await filtered, {
      type: "filtered",
      filter: "gamma>0",
      rows: 0,
      tables: 0,
      marked: 0,
      unknownColumn: "gamma",
      note: 'No table has a column "gamma".',
    });
    // T1667: a fifth condition is read as text (so no row's name holds it), and the note says so.
    filtered = next("filtered");
    assert.strictEqual(results.filter(">0.5 <1 >0 <2 <-100"), true);
    assert.deepStrictEqual(await filtered, {
      type: "filtered",
      filter: ">0.5 <1 >0 <2 <-100",
      rows: 0,
      tables: 0,
      marked: 0,
      note: "Only the first 4 conditions are used; the next one is read as text.",
    });
    // T1650: Escape in the box clears it.
    filtered = next("filtered");
    assert.strictEqual(results.filter("Cl"), true);
    await filtered;
    filtered = next("filtered");
    assert.strictEqual(results.filter("\u001b"), true);
    assert.deepStrictEqual(await filtered, { type: "filtered", filter: "", rows: all, tables: 8, marked: 0 });
    // T1668: Up in the filter box recalls the filters used, newest first
    // ("Cl", then the conditions before it), and Down goes back.
    const focusedBox = next("focused");
    assert.strictEqual(results.key("Ctrl+F"), true);
    assert.deepStrictEqual(await focusedBox, { type: "focused", title: null, filter: true });
    const recall = async (key: string) => {
      const f = next("filtered");
      assert.strictEqual(results.key(key), true);
      return ((await f) as { filter: string }).filter;
    };
    assert.strictEqual(await recall("ArrowUp"), "Cl");
    assert.strictEqual(await recall("ArrowUp"), ">0.5 <1 >0 <2 <-100");
    assert.strictEqual(await recall("ArrowDown"), "Cl");
    assert.strictEqual(await recall("ArrowDown"), "", "back to the text typed");
    // T1682: the Recent dropdown: a pick filters and moves to the top;
    // Clear recent empties the list.
    const picked = next("filtered");
    const listed = next("recent");
    results.pickRecent("gamma>0");
    assert.strictEqual(((await picked) as { filter: string }).filter, "gamma>0");
    const items = [...(await listed).items];
    assert.deepStrictEqual(items.slice(0, 3), ["gamma>0", "Cl", ">0.5 <1 >0 <2 <-100"]);
    assert.strictEqual(new Set(items).size, items.length, "no filter twice");
    // T1707: a pinned filter stays first after 11 other filters, and
    // Clear recent keeps it.
    const pinnedNow = next("recent");
    results.pickRecent("\u0000pin");
    assert.deepStrictEqual((await pinnedNow).pinned, ["gamma>0"]);
    // T1709: Rename pin shows its label in the list, which still filters by
    // the filter's text.
    const labelled = next("recent");
    results.pinLabel = " climbing ";
    results.pickRecent("\u0000rename");
    const renamed = await labelled;
    assert.deepStrictEqual([renamed.items[0], ...renamed.pinned], ["climbing", "gamma>0"]);
    const byLabel = next("filtered");
    results.pickRecent("gamma>0");
    assert.strictEqual((await byLabel).filter, "gamma>0");
    const unlabelled = next("recent");
    results.pinLabel = "";
    results.pickRecent("\u0000rename");
    assert.strictEqual((await unlabelled).items[0], "gamma>0");
    let last: readonly string[] = [];
    for (let i = 0; i < 11; i++) {
      const used = next("recent");
      assert.strictEqual(results.filter(`f${i}`), true);
      last = (await used).items;
    }
    assert.deepStrictEqual([...last], ["gamma>0", ...Array.from({ length: 10 }, (_, i) => `f${10 - i}`)]);
    const cleared = next("recent");
    results.pickRecent("\u0000clear");
    assert.deepStrictEqual(await cleared, { type: "recent", items: ["gamma>0"], pinned: ["gamma>0"] });
  });
  // T1621: a second run of the same case shows each changed number's
  // change; Clear differences removes them; another case starts afresh.
  test("a re-run shows the differences; Clear removes them", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results);
    const results = a.results;
    const drawn = () => nextReport(results, "drawn");
    const fixture = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run", "bd.json");
    const answer = () => {
      const read = JSON.parse(fs.readFileSync(fixture, "utf8")) as NonNullable<RunEvent["answer"]>;
      // T2975: a surface of two strips, which this file has none of.
      const strips = [1, 2].map((number) => ({ number, Yle: number, chord: 1, cl: 0.5 }));
      const [run] = (read.result as { cases: object[] }).cases;
      Object.assign(run, { surfaces: [{ name: "Wing", CL: 0.5, strips }] });
      return read;
    };
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl")).toString();
    let next = drawn();
    results.show({ uri, case: 3, answer: answer() });
    assert.strictEqual((await next).differences, 0);
    const changed = answer();
    const c = (changed.result as { cases: { state: Record<string, number>; totals: Record<string, number> }[] })
      .cases[0];
    c.state.alpha = 3.0;
    c.totals.CL = 0.75;
    next = drawn();
    results.show({ uri, case: 3, answer: changed });
    const compared = await next;
    assert.strictEqual(compared.differences, 2);
    assert.deepStrictEqual(compared.buttons, [
      "report",
      "save-report",
      "save-json",
      "open-json",
      "export",
      "trefftz",
      "pin",
      "compare",
      "clear",
      "diff-mode",
      "only-changed",
      "keys",
    ]);
    assert.strictEqual(results.current?.compared, true);
    // T1684: the switch shows the same comparison in percent, then back,
    // without a re-run, and keeps the choice in volar.differences.
    const diffCells = () =>
      (results.current?.tables ?? []).flatMap((t) => (t.diffs ?? []).flat()).filter((d) => d !== "");
    const setting = async (want: string) => {
      const get = () => vscode.workspace.getConfiguration("volar").get("differences");
      for (let i = 0; i < 100 && get() !== want; i++) {
        await new Promise((r) => setTimeout(r, 20));
      }
      return get();
    };
    const absolute = diffCells();
    assert.strictEqual(absolute.length, 2);
    assert.ok(
      absolute.every((d) => !d.endsWith("%")),
      String(absolute),
    );
    next = drawn();
    assert.strictEqual(results.press("diff-mode"), true);
    assert.strictEqual((await next).differences, 2);
    assert.ok(
      diffCells().every((d) => d.endsWith("%")),
      String(diffCells()),
    );
    assert.strictEqual(await setting("relative"), "relative");
    next = drawn();
    assert.strictEqual(results.press("diff-mode"), true);
    await next;
    assert.deepStrictEqual(diffCells(), absolute);
    assert.strictEqual(await setting("absolute"), "absolute");
    // T2974: Only changes leaves the two rows that differ, Alpha and CLtot,
    // and stays pressed for the next run; All rows shows every row again.
    const filtered = () =>
      new Promise<Extract<ResultsReport, { type: "filtered" }>>((resolve) => {
        const d = results.onDidReport((r) => {
          if (r.type === "filtered") {
            d.dispose();
            resolve(r);
          }
        });
      });
    const all = (results.current?.tables ?? []).reduce((n, t) => n + t.rows.length, 0);
    let rows = filtered();
    assert.strictEqual(results.press("only-changed"), true);
    const only = await rows;
    assert.deepStrictEqual([only.rows, only.tables, only.onlyChanged, only.note], [2, 2, true, undefined]);
    // T2975: a strip whose row is the same in both runs shows when asked for, until the filter changes.
    const report = <T extends "scrolled" | "view">(type: T) =>
      new Promise<Extract<ResultsReport, { type: T }>>((resolve) => {
        const d = results.onDidReport((r) => {
          if (r.type === type) {
            d.dispose();
            resolve(r as Extract<ResultsReport, { type: T }>);
          }
        });
      });
    const stripsSeen = async () => {
      const view = report("view");
      results.view();
      return (await view).seen.filter(([title]) => title.startsWith("Strips: "));
    };
    assert.deepStrictEqual(await stripsSeen(), []);
    const scrolledTo = report("scrolled");
    assert.strictEqual(results.revealStrip(3, 0, 1), true);
    const { title, row, anyway } = await scrolledTo;
    assert.deepStrictEqual([row, anyway], [1, true]);
    assert.deepStrictEqual(await stripsSeen(), [[title, 1]]);
    // With a name in the filter box too, only its row of the two.
    rows = filtered();
    results.filter("Alpha");
    assert.strictEqual((await rows).rows, 1);
    assert.deepStrictEqual(await stripsSeen(), []);
    rows = filtered();
    results.filter("");
    assert.strictEqual((await rows).rows, 2);
    // The next run, with one more number changed since this one.
    const third = JSON.parse(JSON.stringify(changed)) as typeof changed;
    (third.result as { cases: { state: Record<string, number> }[] }).cases[0].state.beta = 1.5;
    next = drawn();
    results.show({ uri, case: 3, answer: third });
    const later = await next;
    assert.deepStrictEqual([later.differences, later.rows], [1, 1]);
    // The same run once more: nothing differs, and the note says so.
    next = drawn();
    results.show({ uri, case: 3, answer: third });
    const none = await next;
    assert.deepStrictEqual([none.differences, none.rows], [0, 0]);
    rows = filtered();
    results.filter("");
    assert.strictEqual((await rows).note, "No row shown differs from the other run.");
    // Without a comparison every row shows, whatever the button says.
    next = drawn();
    assert.strictEqual(results.press("clear"), true);
    assert.strictEqual((await next).rows, all);
    next = drawn();
    results.show({ uri, case: 3, answer: changed });
    assert.strictEqual((await next).rows, 1, "beta, back again");
    rows = filtered();
    assert.strictEqual(results.press("only-changed"), true);
    const every = await rows;
    assert.deepStrictEqual([every.rows, every.onlyChanged], [all, undefined]);
    next = drawn();
    assert.strictEqual(results.press("clear"), true);
    assert.strictEqual((await next).differences, 0);
    assert.strictEqual(results.current?.compared, undefined);
    assert.strictEqual(results.showDifferencesAs("relative"), false, "no comparison to redraw");
    assert.strictEqual(results.clearDifferences(), false, "nothing left to clear");
    // T1636: Pin this run (alpha 3), then two more runs: both compare with it.
    next = drawn();
    assert.strictEqual(results.press("pin"), true);
    await next;
    assert.strictEqual(results.current?.pinned, true);
    const alphaRun = (alpha: number) => {
      const r = answer();
      (r.result as { cases: { state: Record<string, number> }[] }).cases[0].state.alpha = alpha;
      return r;
    };
    const alphaDiff = () => {
      const t = results.current?.tables.find((x) => x.title === "Flight state");
      return t?.diffs?.[t.rows.findIndex((row) => row[0] === "Alpha")]?.[1];
    };
    next = drawn();
    results.show({ uri, case: 3, answer: alphaRun(3.5) });
    await next;
    assert.strictEqual(alphaDiff(), "+0.50000");
    next = drawn();
    results.show({ uri, case: 3, answer: alphaRun(4) });
    await next;
    assert.strictEqual(alphaDiff(), "+1.00000", "from the pinned run");
    // Unpin: the next run compares with the run before.
    next = drawn();
    assert.strictEqual(results.press("pin"), true);
    await next;
    assert.strictEqual(results.current?.pinned, undefined);
    next = drawn();
    results.show({ uri, case: 3, answer: alphaRun(4.25) });
    await next;
    assert.strictEqual(alphaDiff(), "+0.25000");
    assert.strictEqual(results.setPinned(false), false, "nothing pinned");
    // Another case: no comparison.
    next = drawn();
    results.show({ uri, case: 4, answer: answer() });
    const fresh = await next;
    assert.strictEqual(fresh.differences, 0);
    assert.strictEqual(fresh.comparedWith, null);
    // T1642: Compare with Case: case 4 against case 2 (bd case 2's answer
    // given, as the command would run it), marked, and cleared again.
    const two = JSON.parse(fs.readFileSync(path.join(path.dirname(fixture), "bd-2.json"), "utf8"));
    next = drawn();
    assert.strictEqual(await vscode.commands.executeCommand(COMMANDS.compareCase, 2, two), true);
    const vs2 = await next;
    assert.strictEqual(vs2.comparedWith, 2);
    assert.ok(vs2.differences > 10, String(vs2.differences));
    assert.deepStrictEqual(vs2.buttons, [
      "report",
      "save-report",
      "save-json",
      "open-json",
      "export",
      "trefftz",
      "pin",
      "compare",
      "clear",
      "diff-mode",
      "only-changed",
      "keys",
    ]);
    assert.strictEqual(results.current?.comparedWith, 2);
    // T1654: Save report of the compared panel names the comparison and holds the differences.
    const compareDir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-compare-"));
    const comparedFile = vscode.Uri.file(path.join(compareDir, "case-4.md"));
    assert.strictEqual((await results.saveReport(comparedFile))?.fsPath, comparedFile.fsPath);
    const saved = fs.readFileSync(comparedFile.fsPath, "utf8");
    assert.ok(results.current !== undefined);
    assert.strictEqual(saved, resultsMarkdown(results.current));
    assert.match(saved, /^## [^\n]*\n\nDifferences from run case 2\.\n\n### Reference\n/);
    assert.match(saved, /\| {2}\| value \| value change \|/);
    // T1660: so does one table's MD copy.
    const copiedFt = await results.copy("Forces and moments (FT)", "markdown");
    assert.strictEqual(await vscode.env.clipboard.readText(), copiedFt);
    assert.match(
      copiedFt ?? "",
      /^### Forces and moments \(FT\)\n\nDifferences from run case 2\.\n\n\| {2}\| value \| value change \|\n/,
    );
    /** The next drawing with this comparison line. */
    const said = (text: string) =>
      new Promise<Extract<ResultsReport, { type: "drawn" }>>((resolve) => {
        const d = results.onDidReport((r) => {
          if (r.type === "drawn" && r.comparedText === text) {
            d.dispose();
            resolve(r);
          }
        });
      });
    // T1653: a re-run of case 4 asks for case 2 again (no volar program
    // here, so its answer is given as the extension's handler would).
    const needed = new Promise<{ uri: string; case: number }>((resolve) => {
      const d = results.onDidNeedComparison((c) => {
        d.dispose();
        resolve(c);
      });
    });
    next = drawn();
    results.show({ uri, case: 4, answer: answer() });
    await next;
    assert.deepStrictEqual(await needed, { uri, case: 2 });
    next = said("Differences from run case 2");
    assert.strictEqual(results.compareWith(2, two), true);
    assert.strictEqual((await next).comparedWith, 2);
    next = drawn();
    assert.strictEqual(results.press("clear"), true);
    const cleared = await next;
    assert.deepStrictEqual([cleared.differences, cleared.comparedWith], [0, null]);
    // Cleared: a re-run no longer asks for case 2.
    let asked = 0;
    const sub = results.onDidNeedComparison(() => asked++);
    next = drawn();
    results.show({ uri, case: 4, answer: answer() });
    await next;
    sub.dispose();
    assert.strictEqual(asked, 0);
    // T2892: Clear, or another run, while case 2 is still being solved: its
    // late answer changes nothing.
    let solvedLate: (a: RunEvent["answer"]) => void = () => undefined;
    const late = () => new Promise<RunEvent["answer"]>((resolve) => (solvedLate = resolve));
    // T2901: with a case of another file, of the same number too; a re-run asks for it again.
    const file = `${uri.slice(0, uri.lastIndexOf("/"))}/bd%202.avl`;
    next = said("Differences from run case 4 of bd 2.avl");
    assert.strictEqual(await vscode.commands.executeCommand(COMMANDS.compareCase, 4, two, file), true);
    assert.ok((await next).differences > 10);
    assert.deepStrictEqual([results.current?.comparedWith, results.current?.comparedFile], [4, "bd 2.avl"]);
    assert.strictEqual(results.comparingFile, file);
    const wanted: unknown[] = [];
    const theirs = results.onDidNeedComparison((c) => wanted.push(c));
    next = said("Comparing with run case 4 of bd 2.avl...");
    results.show({ uri, case: 4, answer: answer() });
    await next;
    theirs.dispose();
    assert.deepStrictEqual(wanted, [{ uri, case: 4, file }]);
    next = said("Not compared with run case 4 of bd 2.avl: no answer");
    assert.strictEqual(await results.compareWhen(4, Promise.resolve(null), file), "failed");
    await next;
    // The case shown can't be compared with itself, nor with its own file named.
    assert.strictEqual(await results.compareWhen(4, Promise.resolve(two)), "failed");
    assert.strictEqual(results.compareWith(2, two), true);
    assert.strictEqual(results.comparingFile, undefined);
    let again = results.compareWhen(2, late());
    assert.strictEqual(results.clearDifferences(), true);
    solvedLate(two);
    assert.strictEqual(await again, "stopped");
    assert.strictEqual(results.current?.comparedWith, undefined);
    assert.strictEqual(results.compareWith(2, two), true);
    again = results.compareWhen(2, late());
    results.show({ uri, case: 4, answer: answer(), trimCl: 0.7 });
    const newer = results.current;
    solvedLate(two);
    assert.strictEqual(await again, "stopped");
    assert.strictEqual(results.current?.comparedWith, undefined);
    assert.strictEqual(results.current?.heading, newer?.heading);
    // Nothing happened meanwhile: compared.
    assert.strictEqual(await results.compareWhen(2, Promise.resolve(two)), "compared");
    assert.strictEqual(results.current?.comparedWith, 2);
    assert.strictEqual(results.clearDifferences(), true);
    // Every redraw above is over once this run's is.
    const settled = new Promise<void>((resolve) => {
      const d = results.onDidReport((r) => {
        if (r.type === "drawn" && r.heading.endsWith(" (trimmed to CL 0.9)")) {
          d.dispose();
          resolve();
        }
      });
    });
    results.show({ uri, case: 4, answer: answer(), trimCl: 0.9 });
    await settled;
    // T2893: the line under the heading says that case 2 is being solved; Clear takes it and the comparison away.
    const waiting = said("Comparing with run case 2...");
    again = results.compareWhen(2, late());
    const shownWaiting = await waiting;
    assert.strictEqual(shownWaiting.comparedWith, null);
    assert.ok(shownWaiting.buttons.includes("clear"));
    const over = said("");
    assert.strictEqual(results.press("clear"), true);
    assert.ok(!(await over).buttons.includes("clear"));
    solvedLate(two);
    assert.strictEqual(await again, "stopped");
    assert.strictEqual(results.current?.comparing, undefined);
    // A failed answer says why; a comparison shown before it stays.
    assert.strictEqual(results.compareWith(2, two), true);
    const both = "Differences from run case 2, trimmed to CL 0.9. Not compared with run case 1: trim failed";
    const failed = said(both);
    const answerless = { schema: 1, ok: false, result: null, error: "trim failed", stale: false };
    assert.strictEqual(await results.compareWhen(1, Promise.resolve(answerless)), "failed");
    assert.strictEqual((await failed).comparedWith, 2);
    // Percentages keep the line, a run ends it.
    const percent = said(both);
    assert.strictEqual(results.showDifferencesAs("relative"), true);
    await percent;
    assert.strictEqual(results.showDifferencesAs("absolute"), true);
    const plain = said("");
    assert.strictEqual(results.clearDifferences(), true);
    await plain;
    assert.strictEqual(results.current?.comparing, undefined);
    // Not with the case itself.
    assert.strictEqual(await results.compareWhen(4, Promise.resolve(two)), "failed");
    assert.strictEqual(results.current?.comparing, undefined);
    // T1675: a trimmed run's comparison names its targets (the other case
    // is run trimmed alike; its answer is given here).
    next = drawn();
    results.show({ uri, case: 4, answer: answer(), trimCl: 0.5 });
    const trimmed = await next;
    assert.ok(trimmed.heading.endsWith(" (trimmed to CL 0.5)"), trimmed.heading);
    next = drawn();
    assert.strictEqual(await vscode.commands.executeCommand(COMMANDS.compareCase, 2, two), true);
    const trimmedVs2 = await next;
    assert.strictEqual(trimmedVs2.comparedText, "Differences from run case 2, trimmed to CL 0.5");
    next = drawn();
    assert.strictEqual(results.press("clear"), true);
    assert.strictEqual((await next).comparedText, "");
    // Not with the case itself, nor with a failed run.
    assert.strictEqual(await vscode.commands.executeCommand(COMMANDS.compareCase, 4, two), false);
    assert.strictEqual(
      await vscode.commands.executeCommand(COMMANDS.compareCase, 2, {
        schema: 1,
        ok: false,
        result: null,
        error: "x",
        stale: false,
      }),
      false,
    );
  });
  // T1632: the strip tables start folded; a strip node opens its table
  // (vanilla's answer from crates/volar-lsp/tests/run/vanilla-strip-table.json,
  // so this runs without the `volar` program).
  test("strip tables start folded; a strip opens its table", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results);
    const results = a.results;
    const next = <T extends ResultsReport["type"]>(type: T) => nextReport(results, type);
    const fixture = path.resolve(
      __dirname,
      "..",
      "..",
      "..",
      "..",
      "crates",
      "volar-lsp",
      "tests",
      "run",
      "vanilla-strip-table.json",
    );
    const answer = JSON.parse(fs.readFileSync(fixture, "utf8")) as RunEvent["answer"];
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "vanilla.avl")).toString();
    const drawn = next("drawn");
    results.show({ uri, case: 7, answer });
    const d = await drawn;
    // Reference, Flight state and FT (blank: the fixture holds only the surfaces), Strips, 5 strip tables.
    assert.strictEqual(d.tables, 9);
    assert.strictEqual(d.folded, 5);
    // T1694: a run with Delta Cp (vanilla-dcp.json) adds a folded table per surface.
    const dcpAnswer = {
      schema: 1,
      ok: true,
      result: JSON.parse(fs.readFileSync(fixture.replace("vanilla-strip-table.json", "vanilla-dcp.json"), "utf8")),
      error: null,
      stale: false,
    } as RunEvent["answer"];
    const dcpDrawn = next("drawn");
    results.show({ uri, case: 8, answer: dcpAnswer });
    const dd = await dcpDrawn;
    assert.strictEqual(dd.tables, 14);
    assert.strictEqual(dd.folded, 10);
    // T1699: a Delta Cp row charts its strip (8 vortices on the wing).
    let charted = next("chart");
    results.clickRow("Delta Cp: Wing", 0);
    assert.deepStrictEqual(await charted, {
      type: "chart",
      title: "Delta Cp: Wing",
      row: 0,
      points: 8,
      lines: ["Wing strip 1"],
      behind: [null],
    });
    // T1700: a row of another table adds a second line; Escape clears them.
    charted = next("chart");
    results.clickRow("Delta Cp: H-stab", 2);
    assert.deepStrictEqual(await charted, {
      type: "chart",
      title: "Delta Cp: H-stab",
      row: 2,
      points: 6,
      lines: ["Wing strip 1", "H-stab strip 3"],
      behind: [null, null],
    });
    // T1704: a click on a dot of the first line opens its row and picks its strip.
    const dotRow = next("row");
    const dotScrolled = next("scrolled");
    results.clickDot(0, 3);
    assert.deepStrictEqual(await dotRow, {
      type: "row",
      title: "Delta Cp: Wing",
      row: 0,
      strip: { surface: 0, strip: 0 },
    });
    assert.deepStrictEqual(await dotScrolled, {
      type: "scrolled",
      title: "Delta Cp: Wing",
      found: true,
      // The Wing's Delta Cp table was still folded: the click opens it.
      unfolded: true,
      row: 0,
    });
    // T1710: the mouse on a dot marks its vortex's cell; off the dots, none.
    for (const [line, dot, at] of [
      [0, 3, { title: "Delta Cp: Wing", row: 0, column: 4 }],
      [1, 5, { title: "Delta Cp: H-stab", row: 2, column: 6 }],
      [-1, 0, null],
    ] as const) {
      const hovered = next("dot");
      results.hoverDot(line, dot);
      assert.deepStrictEqual(await hovered, { type: "dot", at });
    }
    // T1701: Copy data puts both strips' numbers on the clipboard.
    const copiedChart = next("chart-copied");
    results.press("chart-copy");
    assert.deepStrictEqual(await copiedChart, { type: "chart-copied", lines: 2, rows: 8 });
    const clip = (await vscode.env.clipboard.readText()).split("\n");
    assert.strictEqual(clip[0], "x/c\tWing strip 1\tx/c\tH-stab strip 3");
    assert.strictEqual(clip.length, 10);
    assert.ok(clip[8].endsWith("\t\t"), clip[8]);
    // T3144: a filter that hides a charted strip's row names the strip under the chart; its button shows the row.
    const unseen = async () => {
      const view = next("view");
      results.view();
      return (await view).unseen;
    };
    assert.deepStrictEqual(await unseen(), []);
    for (const [text, hidden] of [
      ["H-stab", ["Wing strip 1"]],
      ["Delta", []],
      ["no such row", ["Wing strip 1", "H-stab strip 3"]],
      ["H-stab", ["Wing strip 1"]],
    ] as const) {
      const report = next("filtered");
      results.filter(text);
      await report;
      assert.deepStrictEqual(await unseen(), hidden, text);
    }
    const revealed = next("scrolled");
    assert.strictEqual(results.press("chart-hidden", undefined, 0), true);
    const { title: shownTable, row: shownRow, found, anyway } = await revealed;
    assert.deepStrictEqual([shownTable, shownRow, found, anyway], ["Delta Cp: Wing", 0, true, true]);
    assert.deepStrictEqual(await unseen(), []);
    const unfiltered = next("filtered");
    results.filter("");
    await unfiltered;
    assert.deepStrictEqual(await unseen(), []);
    // T1736: Save chart writes the chart, in the theme's colours.
    const svgFile = vscode.Uri.file(path.join(os.tmpdir(), `volar-chart-${process.pid}.svg`));
    const savedChart = next("exported");
    assert.strictEqual(results.saveChart(svgFile), true);
    assert.deepStrictEqual(await savedChart, { type: "exported", path: svgFile.fsPath });
    const svg = fs.readFileSync(svgFile.fsPath, "utf8");
    fs.rmSync(svgFile.fsPath);
    assert.ok(svg.startsWith('<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" '), svg);
    assert.ok(svg.endsWith("</svg>\n"), svg);
    assert.strictEqual(svg.match(/<circle /g)?.length, 8 + 6, svg);
    // T2872: under the run's heading.
    assert.ok(svg.includes(` font-weight="bold">${results.current?.heading}</text>`), svg);
    assert.ok(svg.includes(">H-stab strip 3</text>") && !svg.includes("var("), svg);
    // T2883: and its picture.
    const pngFile = vscode.Uri.file(path.join(os.tmpdir(), `volar-chart-${process.pid}.png`));
    const savedPicture = next("exported");
    assert.strictEqual(results.saveChart(pngFile), true);
    assert.deepStrictEqual(await savedPicture, { type: "exported", path: pngFile.fsPath });
    assertPictureOf(fs.readFileSync(pngFile.fsPath), svg);
    // T3563: which is what the panel shows, pixel by pixel; its buttons stay when it is drawn again.
    const onShow = next("shown");
    results.askShown();
    assert.strictEqual(unlike(fs.readFileSync(pngFile.fsPath), await onShow), 0);
    // T2884: the same picture for the clipboard.
    const copiedPicture = next("picture-copied");
    results.press("chart-copy-picture");
    assertCopied(await copiedPicture, fs.readFileSync(pngFile.fsPath));
    fs.rmSync(pngFile.fsPath);
    // T2740: Copy SVG puts the same text on the clipboard.
    const copiedSvg = next("chart-svg-copied");
    results.press("chart-copy-svg");
    assert.deepStrictEqual(await copiedSvg, { type: "chart-svg-copied", characters: svg.length });
    assert.strictEqual(await vscode.env.clipboard.readText(), svg);
    charted = next("chart");
    results.key("Escape");
    assert.deepStrictEqual(await charted, { type: "chart", title: null, row: null, points: 0, lines: [], behind: [] });
    // T3650: with the pressures of the run (vanilla-pressures.json), Both sides draws them, suction up.
    const pressures = JSON.parse(
      fs.readFileSync(fixture.replace("vanilla-strip-table.json", "vanilla-pressures.json"), "utf8"),
    ) as { cases: { surfaces: { strips: object[] }[] }[] };
    const both = structuredClone(dcpAnswer) as unknown as { result: typeof pressures };
    pressures.cases[0].surfaces.forEach((f, i) =>
      f.strips.forEach((s, k) => Object.assign(both.result.cases[0].surfaces[i].strips[k], s)),
    );
    const bothDrawn = next("drawn");
    results.show({ uri, case: 8, answer: both as unknown as RunEvent["answer"] });
    await bothDrawn;
    charted = next("chart");
    results.clickRow("Delta Cp: Wing", 0);
    await charted;
    const sides = async () => {
      const turned = next("chart-sides");
      results.press("chart-sides");
      return await turned;
    };
    assert.deepStrictEqual(await sides(), { type: "chart-sides", both: true, lines: ["Wing strip 1"] });
    // A dot of the lower side is its vortex, whose cell the table marks.
    const lowerDot = next("dot");
    results.hoverDot(0, 8 + 3);
    assert.deepStrictEqual(await lowerDot, { type: "dot", at: { title: "Delta Cp: Wing", row: 0, column: 4 } });
    const cpFile = vscode.Uri.file(path.join(os.tmpdir(), `volar-chart-${process.pid}-cp.svg`));
    const savedSides = next("exported");
    assert.strictEqual(results.saveChart(cpFile), true);
    await savedSides;
    const cp = fs.readFileSync(cpFile.fsPath, "utf8");
    fs.rmSync(cpFile.fsPath);
    assert.ok(cp.includes("<title>Wing strip 1: Cp (negative up) against x/c</title>"), cp);
    assert.strictEqual(cp.match(/<circle /g)?.length, 16, cp);
    const copiedSides = next("chart-copied");
    results.press("chart-copy");
    await copiedSides;
    const columns = (await vscode.env.clipboard.readText()).split("\n")[0];
    assert.strictEqual(columns, "x/c\tWing strip 1, upper side: Cp\tx/c\tWing strip 1, lower side: Cp");
    // Flip draws positive up, and the button gives Delta Cp back.
    const turned = next("chart-flipped");
    results.press("chart-flip");
    assert.deepStrictEqual(await turned, { type: "chart-flipped", flip: false });
    results.press("chart-flip");
    assert.deepStrictEqual(await sides(), { type: "chart-sides", both: false, lines: ["Wing strip 1"] });
    // T2671: the shear curves (bd-shear.json): a row charts its curve, only
    // with curves of its kind, and a dot is a row of the stations' table.
    const shearAnswer = {
      ...answer,
      ...JSON.parse(fs.readFileSync(fixture.replace("vanilla-strip-table.json", "bd-shear.json"), "utf8")),
    } as RunEvent["answer"];
    const shearDrawn = next("drawn");
    results.show({ uri, case: 9, answer: shearAnswer, shear: true });
    // The curves' table and 5 of stations, folded.
    const sd = await shearDrawn;
    assert.deepStrictEqual([sd.tables, sd.folded], [15, 10]);
    const curve = async (row: number) => {
      const c = next("chart");
      results.clickRow("Shear and bending", row);
      const { title, points, lines } = await c;
      return [title, points, ...lines];
    };
    assert.deepStrictEqual(await curve(0), ["Shear and bending", 32, "WING"]);
    assert.deepStrictEqual(await curve(3), ["Shear and bending", 32, "WING", "WING (YDUP)"]);
    assert.deepStrictEqual(await curve(4), ["Shear and bending", 32, "WING (YDUP)"]);
    const station = next("dot");
    results.hoverDot(0, 5);
    assert.deepStrictEqual(await station, {
      type: "dot",
      at: { title: "Shear and bending: WING (YDUP)", row: 5, column: 2 },
    });
    const stationAt = next("scrolled");
    results.clickDot(0, 5);
    assert.deepStrictEqual(await stationAt, {
      type: "scrolled",
      title: "Shear and bending: WING (YDUP)",
      found: true,
      unfolded: true,
      row: 5,
    });
    const copiedCurve = next("chart-copied");
    results.press("chart-copy");
    assert.deepStrictEqual(await copiedCurve, { type: "chart-copied", lines: 1, rows: 32 });
    const heads = (await vscode.env.clipboard.readText()).split("\n")[0];
    assert.strictEqual(heads, "2y/Bref\tWING (YDUP): bending Mx/(q Bref Sref)");
    // T2906: compared with another case, its curve is behind; Clear takes it away.
    const behind = async () => {
      const c = next("chart");
      results.clickRow("Shear and bending", 4);
      return (await c).behind;
    };
    let comparedNow = next("drawn");
    assert.strictEqual(results.compareWith(2, shearAnswer), true);
    // T2907: the chart stays, with the other case's curve.
    let kept = await comparedNow;
    assert.deepStrictEqual([kept.charted, kept.behind], [["WING (YDUP)"], ["run case 2"]]);
    assert.deepStrictEqual(await behind(), ["run case 2"]);
    const copiedBoth = next("chart-copied");
    results.press("chart-copy");
    await copiedBoth;
    assert.strictEqual(
      (await vscode.env.clipboard.readText()).split("\n")[0],
      `${heads}\t2y/Bref\tWING (YDUP) (run case 2): bending Mx/(q Bref Sref)`,
    );
    comparedNow = next("drawn");
    assert.strictEqual(results.clearDifferences(), true);
    kept = await comparedNow;
    assert.deepStrictEqual([kept.charted, kept.behind], [["WING (YDUP)"], [null]]);
    assert.deepStrictEqual(await behind(), [null]);
    // A new run of the case is charted with its own numbers, copied to the last digit.
    const changed = structuredClone(shearAnswer) as unknown as {
      shear: { cases: { surfaces: { stations: { y: number; moment: number }[] }[] }[] };
    };
    const { stations } = changed.shear.cases[0].surfaces[1];
    stations.forEach((p) => (p.moment *= 3));
    comparedNow = next("drawn");
    results.show({ uri, case: 9, answer: changed as unknown as RunEvent["answer"], shear: true });
    kept = await comparedNow;
    assert.deepStrictEqual([kept.charted, kept.behind], [["WING (YDUP)"], ["the previous run"]]);
    const copiedNew = next("chart-copied");
    results.press("chart-copy");
    await copiedNew;
    const numbers = (await vscode.env.clipboard.readText()).split("\n")[3].split("\t");
    assert.deepStrictEqual(numbers.slice(0, 2), [String(stations[2].y), String(stations[2].moment)]);
    // Another file's run starts without a chart.
    comparedNow = next("drawn");
    results.show({ uri: `${uri}x`, case: 9, answer: shearAnswer, shear: true });
    assert.deepStrictEqual((await comparedNow).charted, []);
    // T3254: a downwash source's strips along the span (b737-downwash.json):
    // up to four sources together, and a dot is its strip, in either half.
    const washRun = JSON.parse(
      fs.readFileSync(fixture.replace("vanilla-strip-table.json", "b737-downwash.json"), "utf8"),
    ) as { cases: { downwash: { surface: string }[] }[] };
    const washAnswer = { schema: 1, ok: true, result: washRun, error: null, stale: false } as RunEvent["answer"];
    const washDrawn = next("drawn");
    results.show({ uri, case: 8, answer: washAnswer, downwash: true });
    await washDrawn;
    const tail = washRun.cases[0].downwash.findIndex((d) => d.surface === "Stab");
    const source = async (row: number) => {
      const c = next("chart");
      results.clickRow("Downwash by source", row);
      const { points, lines } = await c;
      return [points, ...lines];
    };
    assert.deepStrictEqual(await source(tail + 2), [30, "Stab from Wing"]);
    assert.deepStrictEqual(await source(tail + 3), [30, "Stab from Wing", "Stab from Fuselage H"]);
    const overStrip = next("dot");
    const outlined = new Promise<unknown>((resolve) => {
      const d = results.onDidHoverVortex((v) => {
        d.dispose();
        resolve(v);
      });
    });
    results.hoverDot(1, 15);
    assert.deepStrictEqual(await overStrip, { type: "dot", at: { title: "Strips: Stab", row: 0, column: 0 } });
    assert.deepStrictEqual(await outlined, { uri, surface: 2, strip: 0 });
    for (const [dot, title, row] of [
      [0, "Strips: Stab (YDUP)", 14],
      [29, "Strips: Stab", 14],
    ] as const) {
      const opened = next("scrolled");
      results.clickDot(1, dot);
      assert.deepStrictEqual(await opened, { type: "scrolled", title, found: true, unfolded: true, row });
    }
    const flowFile = vscode.Uri.file(path.join(os.tmpdir(), `volar-chart-${process.pid}-flow.svg`));
    const savedFlow = next("exported");
    assert.strictEqual(results.saveChart(flowFile), true);
    await savedFlow;
    const flowChart = fs.readFileSync(flowFile.fsPath, "utf8");
    fs.rmSync(flowFile.fsPath);
    assert.ok(flowChart.includes("<title>flow deg against 2y/Bref</title>"), flowChart);
    const again = next("drawn");
    results.show({ uri, case: 7, answer });
    assert.strictEqual((await again).tables, 9);
    let scrolled = next("scrolled");
    assert.strictEqual(results.revealStrip(7, 2, 3), true);
    assert.deepStrictEqual(await scrolled, {
      type: "scrolled",
      title: "Strips: H-stab",
      found: true,
      unfolded: true,
      row: 3,
    });
    // Open now: a second strip of it scrolls without unfolding.
    scrolled = next("scrolled");
    assert.strictEqual(results.revealStrip(7, 2, 1), true);
    assert.deepStrictEqual(await scrolled, {
      type: "scrolled",
      title: "Strips: H-stab",
      found: true,
      unfolded: false,
      row: 1,
    });
    // T2975: a strip whose row the filter hides shows until the next filter.
    const seen = async () => {
      const view = next("view");
      results.view();
      return (await view).seen;
    };
    const filterTo = async (text: string) => {
      const report = next("filtered");
      results.filter(text);
      return (await report).rows;
    };
    const stripsOf = (name: string) => results.current?.tables.find((t) => t.title === name)?.rows.length ?? NaN;
    // The fin's row of the surfaces, and its own table, still folded.
    const fin = 1 + stripsOf("Strips: V-stab");
    assert.strictEqual(await filterTo("V-stab"), fin);
    const matching = await seen();
    assert.deepStrictEqual(matching, [["Strips", 4]]);
    for (const row of [3, 1]) {
      scrolled = next("scrolled");
      assert.strictEqual(results.revealStrip(7, 2, row), true);
      const title = "Strips: H-stab";
      assert.deepStrictEqual(await scrolled, {
        type: "scrolled",
        title,
        found: true,
        unfolded: false,
        row,
        anyway: true,
      });
      assert.deepStrictEqual(await seen(), [...matching, [title, row]]);
    }
    // On show already: it stays, and nothing had to be shown.
    scrolled = next("scrolled");
    results.revealStrip(7, 2, 1);
    assert.strictEqual((await scrolled).anyway, undefined);
    assert.strictEqual((await seen()).length, 2);
    // A table asked for by its title shows whole.
    scrolled = next("scrolled");
    assert.strictEqual(results.press("link", "Strips", 2), true);
    assert.deepStrictEqual([(await scrolled).title, (await scrolled).anyway], ["Strips: H-stab", undefined]);
    assert.strictEqual(await filterTo("V-st"), fin);
    assert.deepStrictEqual(await seen(), matching, "the picked row is hidden again");
    assert.strictEqual(await filterTo("V-stab"), fin);
    assert.deepStrictEqual(await seen(), matching);
    scrolled = next("scrolled");
    assert.strictEqual(results.press("link", "Strips", 2), true);
    assert.strictEqual((await scrolled).anyway, true);
    const strips = stripsOf("Strips: H-stab");
    assert.ok(strips > 1);
    assert.strictEqual((await seen()).length, 1 + strips);
    await filterTo("");
    // T1637: Open all and Fold all under the Strips table; a surface's
    // name in it opens that surface's table.
    let folds = next("folds");
    assert.strictEqual(results.press("open-all", "Strips"), true);
    assert.deepStrictEqual(await folds, { type: "folds", title: "Strips", folded: 0 });
    folds = next("folds");
    assert.strictEqual(results.press("fold-all", "Strips"), true);
    assert.deepStrictEqual(await folds, { type: "folds", title: "Strips", folded: 5 });
    scrolled = next("scrolled");
    assert.strictEqual(results.press("link", "Strips", 4), true);
    assert.deepStrictEqual(await scrolled, { type: "scrolled", title: "Strips: V-stab", found: true, unfolded: true });
    // T1652: Alt+Down and Alt+Up move heading by heading (no heading has
    // the focus yet: Down starts at the first), staying at the ends; Ctrl+F
    // focuses the filter box, and from there Alt+Up goes to the last.
    const focused = () =>
      new Promise<unknown>((resolve) => {
        const d = results.onDidReport((r) => {
          if (r.type === "focused") {
            d.dispose();
            resolve(r);
          }
        });
      });
    const press = async (key: string) => {
      const f = focused();
      assert.strictEqual(results.key(key), true);
      return f;
    };
    const at = (title: string | null, filter = false) => ({ type: "focused", title, filter });
    assert.deepStrictEqual(await press("Alt+ArrowDown"), at("Reference"));
    assert.deepStrictEqual(await press("Alt+ArrowDown"), at("Flight state"));
    assert.deepStrictEqual(await press("Alt+ArrowUp"), at("Reference"));
    assert.deepStrictEqual(await press("Alt+ArrowUp"), at("Reference"));
    assert.deepStrictEqual(await press("Ctrl+f"), at(null, true));
    assert.deepStrictEqual(await press("Alt+ArrowUp"), at("Strips: V-stab"));
    assert.deepStrictEqual(await press("Alt+ArrowDown"), at("Strips: V-stab"));
    // T1647: the keyboard: Enter on a folded heading opens it, Space folds
    // it again, another key does nothing; Enter on a row link follows it.
    let keyed = next("keyed");
    assert.strictEqual(results.key("Enter", "Strips: Wing"), true);
    assert.deepStrictEqual(await keyed, { type: "keyed", title: "Strips: Wing", open: true });
    keyed = next("keyed");
    results.key("a", "Strips: Wing");
    results.key(" ", "Strips: Wing");
    assert.deepStrictEqual(await keyed, { type: "keyed", title: "Strips: Wing", open: false });
    // T1658: Alt+Right opens a folded table and Alt+Left folds it; from a
    // heading, End and Home go to the last and first heading.
    keyed = next("keyed");
    results.key("Alt+ArrowRight", "Strips: H-stab");
    assert.deepStrictEqual(await keyed, { type: "keyed", title: "Strips: H-stab", open: true });
    keyed = next("keyed");
    results.key("Alt+ArrowLeft", "Strips: H-stab");
    assert.deepStrictEqual(await keyed, { type: "keyed", title: "Strips: H-stab", open: false });
    assert.deepStrictEqual(await press("End"), at("Strips: V-stab"));
    assert.deepStrictEqual(await press("Home"), at("Reference"));
    assert.deepStrictEqual(await press("End"), at("Strips: V-stab"));
    // T1664: a re-run keeps the focused heading focused, and the filter box.
    assert.deepStrictEqual(await press("Home"), at("Reference"));
    const second = (await press("Alt+ArrowDown")) as { title: string };
    const third = (await press("Alt+ArrowDown")) as { title: string };
    assert.notStrictEqual(third.title, second.title);
    assert.deepStrictEqual(await press("Alt+ArrowUp"), at(second.title));
    let redrawn = next("drawn");
    results.show({ uri, case: 7, answer });
    let r = await redrawn;
    assert.deepStrictEqual([r.focusedTitle, r.filterFocused], [second.title, false]);
    assert.deepStrictEqual(await press("Alt+ArrowDown"), at(third.title));
    assert.deepStrictEqual(await press("Ctrl+f"), at(null, true));
    redrawn = next("drawn");
    results.show({ uri, case: 7, answer });
    r = await redrawn;
    assert.deepStrictEqual([r.focusedTitle, r.filterFocused], [null, true]);
    scrolled = next("scrolled");
    assert.strictEqual(results.key("Enter", "Strips", 2), true);
    assert.deepStrictEqual(await scrolled, { type: "scrolled", title: "Strips: H-stab", found: true, unfolded: true });
  });
  // T2836: another file's results start at the page's start, the same
  // file's stay where they were; the last table can reach the top of the
  // view, and the page ends there.
  // T2894: the first Show Modes opened the panel at its top: the scroll to
  // the modes table was sent before the page had loaded, and lost.
  test("a table asked for while the panel opens is scrolled to", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results);
    const results = a.results;
    const runs = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run");
    const read = (name: string) => JSON.parse(fs.readFileSync(path.join(runs, name), "utf8")) as object;
    const next = <T extends ResultsReport["type"]>(type: T) => nextReport(results, type);
    for (const [answer, ask, want] of [
      [
        { ...read("bd.json"), ...read("bd-shear.json") },
        () => results.reveal("Shear and bending"),
        { title: "Shear and bending", found: true, unfolded: false },
      ],
      [
        read("vanilla-strip-table.json"),
        () => results.revealStrip(1, 2, 3),
        { title: "Strips: H-stab", found: true, unfolded: true, row: 3 },
      ],
    ] as const) {
      // A closed panel: the next run opens a new page.
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      const scrolled = next("scrolled");
      results.show({ uri: "file:///r/bd.avl", case: 1, answer: answer as RunEvent["answer"] });
      assert.strictEqual(ask(), true);
      assert.deepStrictEqual(await scrolled, { type: "scrolled", ...want });
      const view = next("view");
      results.view();
      assert.ok((await view).down > 0, "scrolled down");
    }
  });
  test("another model's results open at the top; the page ends with its last table at the top", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results);
    const results = a.results;
    const next = <T extends ResultsReport["type"]>(type: T) => nextReport(results, type);
    const view = () => {
      const v = next("view");
      results.view();
      return v;
    };
    const show = (file: string, answer: RunEvent["answer"]) => {
      const drawn = next("drawn");
      results.show({ uri: vscode.Uri.file(path.join(folder.uri.fsPath, file)).toString(), case: 1, answer });
      return drawn;
    };
    const fixture = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run", "bd.json");
    const answer = JSON.parse(fs.readFileSync(fixture, "utf8")) as RunEvent["answer"];
    await show("bd.avl", answer);
    const titles = results.current?.tables.map((t) => t.title) ?? [];
    const last = titles[titles.length - 1];
    const toLast = async () => {
      const scrolled = next("scrolled");
      assert.ok(results.reveal(last));
      assert.strictEqual((await scrolled).found, true);
      return view();
    };
    const v = await toLast();
    assert.strictEqual(v.lastTitle, last);
    assert.ok(Math.abs(v.lastTop ?? NaN) <= 1, `the last table's top is at ${v.lastTop}`);
    assert.ok(v.further >= 0 && v.further <= 1, `${v.further} more pixels to scroll`);
    assert.ok(v.down > 100, `${v.down}`);
    // The same file again: the table stays.
    const again = async () => {
      const same = await show("bd.avl", answer);
      assert.strictEqual(same.keptTop, last);
      assert.strictEqual(same.topTitle, last);
      const w = await view();
      assert.strictEqual(w.lastTitle, last);
      assert.ok(Math.abs(w.lastTop ?? NaN) <= 1, `the last table's top is at ${w.lastTop}`);
      return w.down;
    };
    // A first run again brings the buttons for differences, which can take the
    // toolbar another line (23 pixels in Windows' fonts): the table stays at
    // the top all the same. From then on nothing above it changes.
    const first = await again();
    assert.ok(first >= v.down - 1, `${first} after ${v.down}`);
    const second = await again();
    assert.ok(Math.abs(second - first) <= 1, `${second} after ${first}`);
    // Another file, with the same tables: the start.
    const other = await show("vanilla.avl", answer);
    assert.strictEqual(other.keptTop, null);
    assert.strictEqual(other.topTitle, null);
    assert.strictEqual((await view()).down, 0);
    // Fewer tables under the filter: the page ends with the last one left.
    const filtered = next("filtered");
    assert.ok(results.filter(titles[0]));
    await filtered;
    const few = await view();
    assert.strictEqual(few.lastTitle, titles[0]);
    assert.ok((few.lastTop ?? NaN) > 1);
    // (The page's own start is above the first table, so that much scrolls.)
    assert.ok(Math.abs(few.further - (few.lastTop ?? NaN)) <= 1, `${few.further} against ${few.lastTop}`);
    const cleared = next("filtered");
    results.filter("");
    await cleared;
  });
  test("T2926: the All cases table has no Pin (T3376: but a Compare...), and a picked row doesn't move the page sideways", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.results);
    const results = a.results;
    const next = <T extends ResultsReport["type"]>(type: T) => nextReport(results, type);
    const view = () => {
      const v = next("view");
      results.view();
      return v;
    };
    const fixture = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run", "bd.json");
    const answer = JSON.parse(fs.readFileSync(fixture, "utf8")) as RunEvent["answer"];
    const uri = "file:///r/bd.avl";
    let drawn = next("drawn");
    results.show({ uri, case: 1, answer });
    const both = (ids: readonly string[]) => ids.filter((id) => id === "pin" || id === "compare");
    assert.deepStrictEqual(both((await drawn).buttons), ["pin", "compare"]);
    // A table wider than any panel.
    const wide = new Map([[2, "a long way of telling it from the others, ".repeat(20)]]);
    const runs = [1, 2, 3].map((n) => ({ n, answer }));
    drawn = next("drawn");
    results.showTables((format) => allCasesTables(runs, format, uri, [], undefined, "", wide), runs);
    const { buttons } = await drawn;
    assert.deepStrictEqual(both(buttons), ["compare"]);
    assert.ok(buttons.includes("export") && buttons.includes("report"), buttons.join(" "));
    assert.strictEqual((await view()).left, 0);
    const scrolled = next("scrolled");
    assert.ok(results.reveal("All cases", 1));
    assert.strictEqual((await scrolled).found, true);
    // T2927: at the page's far right all but the wide tables is where it was.
    const stays = async (parts: number, right: number) => {
      const start = await view();
      assert.strictEqual(start.left, 0);
      assert.ok(start.right >= right, `${start.right} pixels to the right`);
      assert.ok(start.edges.length >= parts, `${start.edges.length} parts`);
      const far = next("view");
      results.view(start.right);
      const end = await far;
      assert.ok(Math.abs(end.left - start.right) <= 1, `${end.left} of ${start.right}`);
      const whole = (v: typeof end) => v.edges.map((e) => e.map(Math.round));
      assert.deepStrictEqual(whole(end), whole(start));
      const back = next("view");
      results.view(0);
      await back;
      return [start.firsts, end.firsts].map((x) => x.map(Math.round));
    };
    // T2953: and the wide one's first column is at the view's left edge.
    assert.deepStrictEqual(await stays(3, 1000), [[16], [0]]);
    // A run again: both are back; its folded tables, and the ones that fit, stay in view too.
    drawn = next("drawn");
    results.show({ uri, case: 2, answer });
    assert.deepStrictEqual(both((await drawn).buttons), ["pin", "compare"]);
    await stays(12, 0);
  });
  test("T2745: a click on the range row marks the lowest numbers with ▼ and the highest with ▲, until the next pick", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.results);
    const results = a.results;
    const next = <T extends ResultsReport["type"]>(type: T) => nextReport(results, type);
    const marks = async () => {
      const v = next("view");
      results.view();
      return (await v).marks;
    };
    const fixture = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run", "bd.json");
    const text = fs.readFileSync(fixture, "utf8");
    // Four cases at alpha 1, 3, 1 and 2, and one that failed: two tie for the lowest.
    const runs = [1, 3, 1, null, 2].map((alpha, i) => {
      const answer = JSON.parse(text) as { ok: boolean; result: { cases: { state: { alpha: number } }[] } | null };
      if (alpha === null) {
        return { n: i + 1, answer: { schema: 1, ok: false, result: null, error: "no", stale: false } };
      }
      assert.ok(answer.result);
      assert.strictEqual(typeof answer.result.cases[0].state.alpha, "number");
      answer.result.cases[0].state.alpha = alpha;
      return { n: i + 1, answer: answer as unknown as RunEvent["answer"] };
    });
    const drawn = next("drawn");
    results.showTables((format) => allCasesTables(runs, format, "file:///r/bd.avl"), runs);
    await drawn;
    assert.deepStrictEqual(await marks(), []);
    // The alpha column, whatever the rows' order; the cells' own text stays the number.
    const sorted = next("sorted");
    results.press("sort", "All cases", 2);
    await sorted;
    const marked = next("marked");
    results.clickRange("All cases", 2);
    assert.deepStrictEqual(await marked, { type: "marked", title: "All cases", column: 2, low: [0, 2], high: [1] });
    const byRow = [...(await marks())].sort((x, y) => x[0] - y[0]);
    assert.deepStrictEqual(byRow, [
      [0, 2, '"▼"', "1.00000"],
      [1, 2, '"▲"', "3.00000"],
      [2, 2, '"▼"', "1.00000"],
    ]);
    // CL is the same in every case: no spread, nothing to mark. The next row picked takes the marks away.
    results.clickRange("All cases", 3);
    assert.strictEqual((await marks()).length, 3);
    const scrolled = next("scrolled");
    assert.ok(results.reveal("All cases", 4));
    assert.strictEqual((await scrolled).found, true);
    assert.deepStrictEqual(await marks(), []);
  });
  // T3002: with volar.sectionPolars a run reads the side file beside the model;
  // the case without polars, and one without the file, run as before.
  test("volar.sectionPolars runs a model with the polars beside it", async () => {
    const root = path.resolve(__dirname, "..", "..", "..", "..");
    const [data, samples] = [path.join(root, "tests", "data", "polars"), path.join(root, "reference/avl-3.52/runs")];
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-polars-"));
    for (const f of ["test.polars", "test.run", "root.csv", "tip.csv"]) {
      fs.copyFileSync(path.join(data, f), path.join(dir, f));
    }
    for (const f of ["test.avl", "sd7037.dat"]) {
      fs.copyFileSync(path.join(samples, f), path.join(dir, f));
    }
    fs.copyFileSync(path.join(samples, "vanilla.avl"), path.join(dir, "vanilla.avl"));
    await vscode.window.showTextDocument(vscode.Uri.file(path.join(dir, "test.avl")));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { results, runner, roots, geometry } = await ext.activate();
    assert.ok(results && runner && roots && geometry);
    // T3005: the root locus plot of test.avl, once its heading is `heading`.
    const plot = async (heading: string) => {
      const drawn = new Promise<void>((resolve) => {
        const d = roots.onDidDraw((r) => {
          if (r.title === heading) {
            d.dispose();
            resolve();
          }
        });
      });
      await roots.show(vscode.Uri.file(path.join(dir, "test.avl")));
      await drawn;
    };
    const run = async (name: string) => {
      const uri = vscode.Uri.file(path.join(dir, name));
      const answer = await runner.run(uri, 1);
      const cases = (answer?.result as { cases?: { totals: Record<string, number> }[] } | null)?.cases;
      return { answer, heading: results.current?.heading ?? "", totals: cases?.[0]?.totals ?? {} };
    };
    // T3004: saving a table that the side file names re-runs the case, with its drag; saving another doesn't.
    const reruns = async (before: number) => {
      const runs: RunEvent[] = [];
      const sub = runner.onDidRun((e) => runs.push(e));
      const save = async (name: string) => {
        const file = path.join(dir, name);
        const old = fs.readFileSync(path.join(data, "root.csv"), "utf8");
        fs.writeFileSync(file, old);
        const doc = await vscode.workspace.openTextDocument(file);
        // Each row's cd, its fifth number, 0.01 more.
        const more = old.replace(/^((?:[^,\n]+,){4})([\d.]+)/gm, (_, first, cd) => `${first}${Number(cd) + 0.01}`);
        assert.notStrictEqual(more, old);
        const edit = new vscode.WorkspaceEdit();
        edit.replace(doc.uri, new vscode.Range(0, 0, doc.lineCount, 0), more);
        assert.ok(await vscode.workspace.applyEdit(edit));
        assert.ok(await doc.save());
      };
      try {
        await run("test.avl");
        runs.length = 0;
        await save("unnamed.csv");
        await new Promise((r) => setTimeout(r, 4 * AUTORUN_DELAY_MS));
        assert.strictEqual(runs.length, 0, "a table that no side file names");
        await save("root.csv");
        const end = Date.now() + 30_000;
        while (runs.length === 0 && Date.now() < end) {
          await new Promise((r) => setTimeout(r, 50));
        }
        assert.strictEqual(runs.length, 1, "one re-run");
        const c = (runs[0].answer?.result as { cases: { totals: { CDvis: number } }[] }).cases[0];
        assert.ok(c.totals.CDvis > before + 0.004, `CDvis ${before}, then ${c.totals.CDvis}`);
      } finally {
        sub.dispose();
      }
    };
    const config = () => vscode.workspace.getConfiguration("volar");
    const plain = await run("test.avl");
    await plot("test.avl, every run case");
    await config().update("sectionPolars", true, vscode.ConfigurationTarget.Global);
    try {
      const got = await run("test.avl");
      const without = await run("vanilla.avl");
      if (solved(got.answer) && solved(plain.answer) && solved(without.answer)) {
        assert.strictEqual(got.heading, `${plain.heading}, with test.polars`);
        assert.doesNotMatch(plain.heading + without.heading, /polars/);
        assert.match(got.answer?.error ?? "", /section polars read past their tables' edges/);
        // The airfoils' drag is in CD.
        const more = got.totals.CDvis - plain.totals.CDvis;
        assert.ok(more > 0.005, `CDvis ${got.totals.CDvis}, ${plain.totals.CDvis}`);
        // T3003: the fin has no polar, and no CDCL line either.
        const from = resultTables(got.answer as RunAnswer, 1)
          .tables.filter((t) => t.title.startsWith("Strips: "))
          .flatMap((t) => t.rows.map((r) => r[t.columns.indexOf("drag from")]));
        // T3651: and the strips on their polars, the numbers of the answer.
        // Its polars end at 8 degrees: too early for its first strip.
        assert.strictEqual(got.answer?.decambered, null);
        assert.match(got.answer?.notDecambered ?? "", / is outside its polar's range -4 to 8 deg$/);
        const wide =
          "re,mach,alpha,cl,cd,cm\n5e5,0,-20,-1.2,0.05,0\n5e5,0,0,0.2,0.01,0\n5e5,0,14,1.3,0.03,0\n5e5,0,30,0.8,0.12,0\n";
        const tables = ["root.csv", "tip.csv"].map((f) => path.join(dir, f));
        const old = tables.map((f) => fs.readFileSync(f, "utf8"));
        tables.forEach((f) => fs.writeFileSync(f, wide));
        const far = await run("test.avl");
        // T3661: Run All Cases counts them, with the least margin.
        await vscode.commands.executeCommand(COMMANDS.runAllCases, vscode.Uri.file(path.join(dir, "test.avl")));
        const allCases = results.current?.tables[0];
        // T3748: the airplane's numbers on the polars, once picked.
        const names = ["CL polars", "CD polars", "Cm polars", "CL/CD polars"];
        await config().update("allCasesColumns", names, vscode.ConfigurationTarget.Global);
        await vscode.commands.executeCommand(COMMANDS.runAllCases, vscode.Uri.file(path.join(dir, "test.avl")));
        const onPolars = results.current?.tables[0];
        await config().update("allCasesColumns", undefined, vscode.ConfigurationTarget.Global);
        await vscode.commands.executeCommand(COMMANDS.runAllCases, vscode.Uri.file(path.join(dir, "test.avl")));
        assert.deepStrictEqual(onPolars?.columns.slice(2, 6), names);
        const own = far.answer?.decambered as { CL: number; CDvis: number; CDind: number; Cm: number };
        const drag = own.CDvis + own.CDind;
        assert.deepStrictEqual(
          onPolars.rows.map((r) => r.slice(2, 6).map((x) => x.trim())),
          [[own.CL, drag, own.Cm, own.CL / drag].map((x) => x.toFixed(5))],
        );
        // T3662: a click on the least margin runs the case and picks its strip; on another cell, the case alone.
        const after = async (press: () => void, wanted: (r: ResultsReport) => boolean) => {
          const seen: ResultsReport[] = [];
          const strips: { surface: number; strip: number }[] = [];
          const subs = [
            results.onDidPickStrip(({ surface, strip }) => strips.push({ surface, strip })),
            results.onDidReport((r) => seen.push(r)),
          ];
          press();
          const end = Date.now() + 30_000;
          while (!seen.some(wanted) && Date.now() < end) {
            await new Promise((r) => setTimeout(r, 50));
          }
          subs.forEach((s) => s.dispose());
          assert.ok(seen.some(wanted), JSON.stringify(seen));
          return strips;
        };
        const nearest = leastMarginStrip(far.answer);
        assert.ok(nearest !== null);
        const margin = allCases?.columns.indexOf("least margin") ?? -1;
        const click = (column: number) => () => results.clickRow(ALL_CASES_TABLE, 0, column);
        // T3665: and so does Enter on it.
        for (const press of [click(margin), () => assert.ok(results.key("Enter", ALL_CASES_TABLE, 0))]) {
          const stripPicked = await after(press, (r) => r.type === "scrolled" && r.row === nearest.strip && r.found);
          assert.deepStrictEqual(stripPicked, [nearest]);
          await vscode.commands.executeCommand(COMMANDS.runAllCases, vscode.Uri.file(path.join(dir, "test.avl")));
        }
        assert.strictEqual(results.pickLeastMargin("file:///other.avl", 1), false);
        const casePicked = await after(click(margin - 1), (r) => r.type === "drawn" && r.heading === far.heading);
        assert.deepStrictEqual(casePicked, []);
        tables.forEach((f, k) => fs.writeFileSync(f, old[k]));
        const on = far.answer?.decambered as { stalled: number[]; strips: Record<string, number | null>[] };
        const margins = resultTables(far.answer as RunAnswer, 1).tables.filter((t) => /^Stall margins: /.test(t.title));
        // T3736: the airplane's lift and drag from them, beside the lattice's.
        const both = resultTables(far.answer as RunAnswer, 1).tables.find((t) => t.title === POLARS_TABLE);
        const sums = far.answer?.decambered as { CL: number; CDvis: number; CDind: number; Cm: number };
        assert.deepStrictEqual(
          both?.rows.map((r) => r[2].trim()),
          [sums.CL, sums.CDvis, sums.CDind, sums.Cm]
            .map((x) => x.toFixed(5))
            .concat((sums.CL / (sums.CDvis + sums.CDind)).toFixed(2)),
        );
        const polared = on.strips.filter((s) => s.margin !== null);
        assert.deepStrictEqual(
          margins.flatMap((t) => t.rows.map((r) => [r[0], r[6].trim(), r[7].trim(), r[8]])),
          polared.map((s) => [
            String(s.strip),
            s.alpha_stall?.toFixed(3),
            s.margin?.toFixed(3),
            on.stalled.includes(Number(s.strip)) ? "yes" : "",
          ]),
        );
        assert.strictEqual(polared.length, 36);
        assert.deepStrictEqual(allCases?.columns.slice(-2), ["stalled", "least margin"]);
        assert.deepStrictEqual(
          allCases?.rows.map((r) => r.slice(-2).map((x) => x.trim())),
          [[String(on.stalled.length), Math.min(...polared.map((s) => Number(s.margin))).toFixed(3)]],
        );
        // T3654: and the 3D view colours by them; the fin has none.
        const coloured = new Promise<ColouredReport>((resolve) => {
          const d = geometry.onDidColour((r) => {
            if (r.quantity === "stall") {
              d.dispose();
              resolve(r);
            }
          });
        });
        await vscode.commands.executeCommand("volar.showGeometry");
        geometry.setQuantity("stall");
        const stall = await coloured;
        const least = Math.min(...polared.map((s) => Number(s.margin)));
        assert.strictEqual(stall.max, Math.max(2, -least));
        assert.ok(stall.notes.includes("Grey: no section polar"), String(stall.notes));
        // T3701: no polar is made up here.
        assert.strictEqual(stall.hatched, 0);
        // T3662: the strip that a table's caption names is outlined there, on the image surface too.
        assert.strictEqual(margins.length, 4);
        for (const t of margins) {
          const { row, text } = t.captionPick as { row: number; text: string };
          const at = Math.min(...t.rows.map((r) => Number(r[7])));
          assert.strictEqual(Number(t.rows[row][7]), at);
          assert.strictEqual(text, `strip ${t.rows[row][0]}`);
          const shown = new Promise<{ surface: number; strip: number; found: boolean }>((resolve) => {
            const d = geometry.onDidShowStrip((r) => {
              d.dispose();
              resolve(r);
            });
          });
          results.clickCaption(t.title);
          const { surface, strip, found } = await shown;
          const name = (far.answer?.result as { cases: { surfaces: { name: string }[] }[] }).cases[0].surfaces[surface]
            .name;
          assert.deepStrictEqual([`Stall margins: ${name}`, strip, found], [t.title, row, true]);
        }
        geometry.setQuantity("cl");
        await plot("test.avl, every run case, with test.polars");
        await reruns(got.totals.CDvis);
        assert.deepStrictEqual(from, [...Array<string>(36).fill("polar"), ...Array<string>(5).fill("none")]);
      }
    } finally {
      await config().update("sectionPolars", undefined, vscode.ConfigurationTarget.Global);
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      // Windows may still hold a file of the folder for a moment: retry.
      await removeFolder(dir);
    }
  });
  // T3626: and Check Large Deflections takes them too: the table and the
  // messages of `volar trim --whole-angles --polars`.
  test("Check Large Deflections runs with the section polars", async () => {
    const root = path.resolve(__dirname, "..", "..", "..", "..");
    const [data, samples] = [path.join(root, "tests", "data", "polars"), path.join(root, "reference/avl-3.52/runs")];
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-turned-"));
    for (const f of ["test.polars", "root.csv", "tip.csv"]) {
      fs.copyFileSync(path.join(data, f), path.join(dir, f));
    }
    for (const f of ["test.avl", "sd7037.dat"]) {
      fs.copyFileSync(path.join(samples, f), path.join(dir, f));
    }
    // Two strips leave their tables only with the flap turned by its whole angle.
    let text = fs.readFileSync(path.join(data, "test.run"), "utf8");
    for (const [from, to] of [
      ["alpha       =   4.00000", "alpha       =  -2.00000"],
      ["flap        =   0.00000", "flap        =   12.0000"],
      ["Cm pitchmom =   0.00000", "elevator    =   0.00000"],
    ]) {
      assert.strictEqual(text.split(from).length, 2, from);
      text = text.replace(from, to);
    }
    fs.writeFileSync(path.join(dir, "test.run"), text);
    const uri = vscode.Uri.file(path.join(dir, "test.avl"));
    await vscode.window.showTextDocument(uri);
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.results);
    const results = a.results;
    const config = () => vscode.workspace.getConfiguration("volar");
    // T3903: the page under the table that says what to do about it.
    const pages: string[][] = [];
    const drawings = results.onDidReport((r) => {
      if (r.type === "drawn") {
        pages.push([...r.pages]);
      }
    });
    const check = async () => {
      const answer = (await vscode.commands.executeCommand(COMMANDS.checkDeflections, uri, 1)) as RunAnswer | null;
      const shown = results.current;
      return {
        answer,
        error: shown?.error ?? "",
        rows: shown?.tables.find((t) => t.title === WHOLE_ANGLES_TABLE)?.rows,
      };
    };
    try {
      const plain = await check();
      await config().update("sectionPolars", true, vscode.ConfigurationTarget.Global);
      const got = await check();
      if (solved(got.answer) && solved(plain.answer)) {
        // The page is drawn a moment after the answer.
        while (!pages.some((p) => p.length > 0)) {
          await new Promise((r) => setTimeout(r, 50));
        }
        assert.deepStrictEqual(
          pages.find((p) => p.length > 0),
          [THREE_CHECKS.url],
        );
        assert.ok(a.serverPath !== undefined);
        const program = path.join(path.dirname(a.serverPath), `volar${process.platform === "win32" ? ".exe" : ""}`);
        const printed = spawnSync(program, ["trim", uri.fsPath, "-q", "--whole-angles", "--polars=test.polars"], {
          cwd: dir,
          encoding: "utf8",
        });
        const ended = `${printed.status} ${printed.signal} ${printed.error}`;
        assert.strictEqual(ended, "0 null undefined", `${program}: ${printed.stdout}${printed.stderr}`);
        // Its rows: a name and three numbers, with the percent in brackets.
        const block = printed.stdout.split("Trimmed with the controls turned by their whole angles")[1];
        const want = [...block.matchAll(/^ {2}(\w+) +(-?[\d.]+) +(-?[\d.]+) +(-?[\d.]+)/gm)].map((m) => m.slice(1));
        assert.strictEqual(want.length, 12, block);
        assert.deepStrictEqual(
          got.rows?.map((r) => r.slice(0, 4)),
          want,
        );
        assert.notDeepStrictEqual(got.rows, plain.rows);
        assert.strictEqual(plain.error, "");
        const said = got.error.split("\n");
        assert.strictEqual(said.length, 2, got.error);
        assert.match(said[0], /section polars read past their tables' edges \(.*13-14\)$/);
        assert.match(
          said[1],
          /\(lift coefficient on strips 11, 23\) only with the controls turned by their whole angles$/,
        );
      }
    } finally {
      drawings.dispose();
      await config().update("sectionPolars", undefined, vscode.ConfigurationTarget.Global);
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await removeFolder(dir);
    }
  });
  // T3179: with volar.forceOptions a run takes AVL's force options, and the
  // headings of the results and of the root locus plot say so.
  test("volar.forceOptions switches AVL's force options", async () => {
    const bd = path.resolve(__dirname, "../../../../reference/avl-3.52/runs/bd.avl");
    const uri = vscode.Uri.file(bd);
    await vscode.window.showTextDocument(uri);
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { results, runner, roots, geometry, tree } = await ext.activate();
    assert.ok(results && runner && roots && geometry && tree);
    await tree.refresh();
    const config = () => vscode.workspace.getConfiguration("volar");
    const run = async () => {
      const answer = await runner.run(uri, 1);
      const cases = (answer?.result as { cases?: { totals: Record<string, number> }[] } | null)?.cases;
      return { answer, heading: results.current?.heading ?? "", totals: cases?.[0]?.totals };
    };
    const plain = await run();
    await config().update("forceOptions", ["trailing-legs", "body-velocity"], vscode.ConfigurationTarget.Global);
    try {
      const got = await run();
      if (solved(got.answer) && solved(plain.answer)) {
        const said = ", with the trailing legs' forces, with the bodies' velocity at the vortices";
        assert.strictEqual(got.heading, plain.heading + said);
        assert.notDeepStrictEqual(got.totals, plain.totals);
        // T3202: the 3D view's Delta Cp is that run's, another than without the option.
        const peak = (a: RunAnswer | null) => {
          type Strips = { cases: { surfaces: { strips: { dcp: number[] }[] }[] }[] };
          const strips = (a?.result as Strips).cases[0].surfaces.flatMap((s) => s.strips);
          return Math.max(...strips.flatMap((t) => t.dcp.map(Math.abs)));
        };
        const most = peak(got.answer as RunAnswer);
        assert.notStrictEqual(most, peak(plain.answer as RunAnswer));
        const coloured = new Promise<number | null>((resolve) => {
          const d = geometry.onDidColour((r) => {
            if (r.quantity === "dcp" && r.uri === uri.toString()) {
              d.dispose();
              resolve(r.max);
            }
          });
        });
        await vscode.commands.executeCommand("volar.showGeometry");
        geometry.setQuantity("dcp");
        assert.strictEqual(await coloured, most);
        geometry.setQuantity("cl");
        const drawn = new Promise<void>((resolve) => {
          const d = roots.onDidDraw((r) => {
            if (r.title === `bd.avl, every run case${said}`) {
              d.dispose();
              resolve();
            }
          });
        });
        await roots.show(uri);
        await drawn;
      }
    } finally {
      await config().update("forceOptions", undefined, vscode.ConfigurationTarget.Global);
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    }
  });
  test("saving the .avl file re-runs the shown case, unless volar.autoRun is off", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    // A copy, so the samples stay as they are.
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-autorun-"));
    // vanilla has no .mass file.
    for (const ext of ["avl", "run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, `vanilla.${ext}`), path.join(dir, `vanilla.${ext}`));
    }
    const uri = vscode.Uri.file(path.join(dir, "vanilla.avl"));
    const editor = await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results && a.runner);
    const runner = a.runner;
    const runs: RunEvent[] = [];
    const sub = runner.onDidRun((e) => runs.push(e));
    const saves: number[] = [];
    const saved = vscode.workspace.onDidSaveTextDocument(() => saves.push(Date.now()));
    const config = vscode.workspace.getConfiguration("volar");
    try {
      await vscode.commands.executeCommand("volar.runCase", uri, 2);
      assert.strictEqual(runs.length, 1);
      const cl = (e: RunEvent) =>
        (e.answer?.result as { cases?: { totals?: { CL?: number } }[] } | null)?.cases?.[0]?.totals?.CL;
      // A changed chord in the wing's first section, saved twice quickly: one re-run.
      // Again when the machine took longer between the saves than the wait for more of them.
      const line = editor.document.lineAt(25);
      assert.match(line.text, /^0\.\s+0\.\s+0\.\s+1\.0/, line.text);
      const chord = (text: string) =>
        editor.edit((e) => e.replace(editor.document.lineAt(25).range, line.text.replace("1.0", text)));
      for (let k = 0, apart = Infinity; apart >= AUTORUN_DELAY_MS - 50; k++) {
        assert.ok(k < 5, `the saves came ${apart} ms apart`);
        if (k > 0) {
          // A second re-run of the time before may not be over yet: this one ends it.
          await vscode.commands.executeCommand("volar.runCase", uri, 2);
        }
        runs.length = 1;
        saves.length = 0;
        await chord("1.2");
        await editor.document.save();
        await chord("1.3");
        await editor.document.save();
        const end = Date.now() + 10000;
        while (runs.length < 2 && Date.now() < end) {
          await new Promise((r) => setTimeout(r, 50));
        }
        await new Promise((r) => setTimeout(r, 600));
        assert.strictEqual(saves.length, 2);
        apart = saves[1] - saves[0];
      }
      assert.strictEqual(runs.length, 2, "one re-run after the saves");
      assert.strictEqual(runs[1].case, 2);
      assert.strictEqual(runs[1].uri, uri.toString());
      if (solved(runs[0].answer)) {
        assert.notStrictEqual(cl(runs[1]), undefined);
        // Case 2 trims CL, so the chord shows in alpha instead.
        const alpha = (e: RunEvent) =>
          (e.answer?.result as { cases?: { state?: { alpha?: number } }[] } | null)?.cases?.[0]?.state?.alpha;
        assert.notStrictEqual(alpha(runs[1]), alpha(runs[0]));
      }
      // Off: a save runs nothing.
      await config.update("autoRun", false, vscode.ConfigurationTarget.Global);
      await editor.edit((e) => e.replace(editor.document.lineAt(25).range, line.text));
      await editor.document.save();
      await new Promise((r) => setTimeout(r, 1000));
      assert.strictEqual(runs.length, 2, "no re-run with volar.autoRun off");
    } finally {
      sub.dispose();
      saved.dispose();
      await config.update("autoRun", undefined, vscode.ConfigurationTarget.Global);
    }
  });

  // T2901: two versions of an airplane in one folder: Compare... offers the
  // other file, then its run cases, and a save of that file compares again.
  test("Compare... with another .avl file of the folder", async function () {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-versions-"));
    const vanilla = fs.readFileSync(path.join(folder.uri.fsPath, "vanilla.avl"), "utf8");
    // Version 2 has 8 strips on each half of the tail instead of 6.
    const tail = /(H-stab\s*\r?\n#.*\r?\n\s*6\s+1\.0\s+)[68]/;
    assert.match(vanilla, tail);
    fs.writeFileSync(path.join(dir, "v1.avl"), vanilla);
    fs.writeFileSync(
      path.join(dir, "v2.avl"),
      vanilla.replace(tail, (_, before: string) => `${before}8`),
    );
    fs.copyFileSync(path.join(folder.uri.fsPath, "vanilla.run"), path.join(dir, "v2.run"));
    const file = (name: string) => vscode.Uri.file(path.join(dir, name));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { results } = await ext.activate();
    assert.ok(results);
    const answer = await vscode.commands.executeCommand<RunAnswer | null>(COMMANDS.runCase, file("v1.avl"), 1);
    if (!solved(answer)) {
      await removeFolder(dir);
      this.skip();
    }
    const compared = (what: string, ok: (r: ResultsReport) => boolean) =>
      new Promise<ResultsReport>((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`timed out waiting for ${what}`)), 60_000);
        const d = results.onDidReport((r) => {
          if (r.type === "drawn" && r.comparedText === "Differences from run case 1 of v2.avl" && ok(r)) {
            clearTimeout(timer);
            d.dispose();
            resolve(r);
          }
        });
      });
    const strips = () => {
      const t = results.current?.tables.find((x) => x.title === "Strips");
      return t?.rows.map((r, i) => `${r[0]} ${r[1]} ${t.diffs?.[i][1] ?? ""}`.trim());
    };
    // The first list holds v2.avl alone (v1.avl has one run case), the second
    // its run cases, case 1 first: accept each, whenever it is up.
    const first = compared("the comparison", () => true);
    assert.strictEqual(await acceptLists(COMMANDS.compareCase), true);
    await first;
    const plain = ["Wing 12", "Wing (YDUP) 12"];
    const fin = strips()?.at(-1);
    assert.deepStrictEqual(strips(), [...plain, "H-stab 6 -2", "H-stab (YDUP) 6 -2", fin]);
    assert.strictEqual(results.comparingFile, file("v2.avl").toString());
    // Version 2 saved with 7 strips: the shown case runs and compares again.
    const doc = await vscode.workspace.openTextDocument(file("v2.avl"));
    const at = tail.exec(doc.getText());
    assert.ok(at);
    const digit = doc.positionAt(at.index + at[1].length);
    const edit = new vscode.WorkspaceEdit();
    edit.replace(doc.uri, new vscode.Range(digit, digit.translate(0, 1)), "7");
    assert.ok(await vscode.workspace.applyEdit(edit));
    const second = compared("the new comparison", () => strips()?.[2] === "H-stab 6 -1");
    assert.ok(await doc.save());
    await second;
    assert.deepStrictEqual(strips(), [...plain, "H-stab 6 -1", "H-stab (YDUP) 6 -1", fin]);
    assert.strictEqual(results.clearDifferences(), true);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    // Windows may still hold a file of the folder for a moment: retry.
    await removeFolder(dir);
  });

  // T3930: on a slow machine a drawing is reported after the next step began.
  test("T3930: the next report of a drawing is not the one still on its way", async () => {
    const results = (await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate())?.results;
    assert.ok(results);
    const runs = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run");
    const uri = vscode.Uri.file(path.join(runs, "bd.avl")).toString();
    const show = (n: number, file: string) => {
      const answer = JSON.parse(fs.readFileSync(path.join(runs, file), "utf8")) as RunAnswer;
      results.show({ uri, case: n, answer });
    };
    // The page is there: one that still loads is sent only the last.
    const there = nextReport(results, "drawn");
    show(1, "bd.json");
    await there;
    const headings: string[] = [];
    const d = results.onDidReport((r) => void (r.type === "drawn" && headings.push(r.heading)));
    const first = nextReport(results, "drawn");
    show(1, "bd.json");
    const second = nextReport(results, "drawn");
    show(2, "bd-2.json");
    const [one, two] = [await first, await second];
    d.dispose();
    assert.deepStrictEqual(headings, [one.heading, two.heading]);
    assert.ok(one.heading.includes("run case 1") && two.heading.includes("run case 2"), JSON.stringify(headings));
    assert.strictEqual(two.drawing, one.drawing + 1);
    assert.strictEqual(two.drawing, results.drawings);
  });

  // T3156: the same two run cases, compared as runs and as saved files.
  test("T3156: two saved results give the differences that their runs give", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    const results = (await ext?.activate())?.results;
    assert.ok(results);
    const runs = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run");
    type Whole = { result: { cases: object[] } };
    const load = (name: string) => JSON.parse(fs.readFileSync(path.join(runs, name), "utf8")) as RunAnswer & Whole;
    // The records leave out the surfaces, which a solve always gives.
    const { surfaces } = load("vanilla-strip-table.json").result.cases[0] as { surfaces: unknown };
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-saved-"));
    const uri = vscode.Uri.file(path.join(dir, "bd.avl")).toString();
    const file = (n: number) => vscode.Uri.file(path.join(dir, `bd-case-${n}.volar-solve.json`));
    const answers = ["bd.json", "bd-2.json"].map(load).map((run) => {
      const cases = run.result.cases.map((c) => ({ ...c, surfaces }));
      return { ...run, result: { ...run.result, cases } };
    });
    for (const n of [2, 1]) {
      results.show({ uri, case: n, answer: answers[n - 1] });
      assert.ok(await results.saveJson(file(n)));
    }
    // The page reports what was shown before, too, and on a slow machine only
    // after the next comparison: wait for the tables with the line `line`.
    const drawn = (line: string) =>
      new Promise<Extract<ResultsReport, { type: "drawn" }>>((resolve, reject) => {
        const others: string[] = [];
        const timer = setTimeout(() => {
          d.dispose();
          reject(new Error(`timed out waiting for the tables with "${line}"; drawn: ${JSON.stringify(others)}`));
        }, 60_000);
        const d = results.onDidReport((r) => {
          if (r.type === "drawn" && r.comparedText === line) {
            clearTimeout(timer);
            d.dispose();
            resolve(r);
          } else if (r.type === "drawn") {
            others.push(r.comparedText);
          }
        });
      });
    let next = drawn("Differences from run case 2");
    assert.strictEqual(await vscode.commands.executeCommand(COMMANDS.compareCase, 2, answers[1]), true);
    const shown = () => results.current?.tables.map((t) => [t.title, t.columns, t.rows, t.diffs]);
    const want = shown();
    assert.ok(want !== undefined && want.some(([, , , diffs]) => diffs !== undefined));
    await next;
    const compare = (...uris: vscode.Uri[]) =>
      vscode.commands.executeCommand<boolean>("volar.compareSaved", uris[0], uris);
    next = drawn("Differences from run case 2 of bd-case-2.volar-solve.json");
    assert.strictEqual(await compare(file(1), file(2)), true);
    const page = await next;
    assert.deepStrictEqual(shown(), want);
    assert.ok(results.current?.heading.endsWith(" (bd-case-1.volar-solve.json)"), results.current?.heading);
    // Nothing that needs a run: no Pin, Compare... or Trefftz plane.
    assert.deepStrictEqual(page.buttons, [
      "report",
      "save-report",
      "export",
      "clear",
      "diff-mode",
      "only-changed",
      "keys",
    ]);
    // A file of another kind says so, and the panel keeps what it shows.
    fs.writeFileSync(path.join(dir, "x.volar-solve.json"), "{}");
    const said: string[] = [];
    const { showErrorMessage } = vscode.window;
    (vscode.window as { showErrorMessage: unknown }).showErrorMessage = (text: string) => {
      said.push(text);
      return Promise.resolve(undefined);
    };
    try {
      assert.strictEqual(await compare(file(1), vscode.Uri.file(path.join(dir, "x.volar-solve.json"))), false);
    } finally {
      (vscode.window as { showErrorMessage: unknown }).showErrorMessage = showErrorMessage;
    }
    assert.deepStrictEqual(said, ["VOLAR: x.volar-solve.json is not a `volar solve --json` file"]);
    assert.deepStrictEqual(shown(), want);
    // Clear leaves the saved result alone, not the run shown before it.
    next = drawn("");
    assert.strictEqual(results.clearDifferences(), true);
    await next;
    assert.strictEqual(results.current?.compared, undefined);
    assert.ok(results.current?.heading.endsWith(" (bd-case-1.volar-solve.json)"));
    await removeFolder(dir);
  });

  // T3376: every run case of two versions of an airplane at once.
  test("Compare... on the All cases table", async function () {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-all-cases-"));
    const file = (name: string) => path.join(dir, name);
    const uriOf = (name: string) => vscode.Uri.file(file(name));
    const vanilla = fs.readFileSync(path.join(folder.uri.fsPath, "vanilla.avl"), "utf8");
    const run = fs.readFileSync(path.join(folder.uri.fsPath, "vanilla.run"), "utf8");
    // Run cases 1 and 2 for the shown file.
    fs.writeFileSync(file("v1.run"), run.slice(0, run.search(/\n *-+\s*\n *Run case +3/) + 1));
    fs.writeFileSync(file("v1.avl"), vanilla);
    fs.writeFileSync(file("same.avl"), vanilla);
    // A smaller reference area, and a file that can't be read.
    const sref = /^(\s*)9\.0(?=\s+0\.9\s+10\.0\s)/m;
    assert.match(vanilla, sref);
    fs.writeFileSync(
      file("area.avl"),
      vanilla.replace(sref, (_, before: string) => `${before}8.0`),
    );
    fs.writeFileSync(file("broken.avl"), "Broken\n0.0\n");
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { results } = await ext.activate();
    assert.ok(results);
    const text = (want: string) =>
      new Promise<ResultsReport & { type: "drawn" }>((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`timed out waiting for "${want}"`)), 60_000);
        const d = results.onDidReport((r) => {
          if (r.type === "drawn" && r.comparedText === want) {
            clearTimeout(timer);
            d.dispose();
            resolve(r);
          }
        });
      });
    const summary = await vscode.commands.executeCommand<string | undefined>(COMMANDS.runAllCases, uriOf("v1.avl"));
    if (results.current?.tables[0]?.rows.some((r) => r[1].startsWith("failed")) !== false) {
      await removeFolder(dir);
      this.skip();
    }
    assert.match(summary ?? "", /2/);
    const compare = (name: string) =>
      vscode.commands.executeCommand<boolean>(COMMANDS.compareCase, undefined, undefined, uriOf(name).toString());
    const table = () => {
      const t = results.current?.tables[0];
      assert.ok(t);
      return t;
    };
    const plain = table();

    // The same airplane under another name flies the shown file's cases: no change.
    const same = "Differences from the run cases of same.avl with v1.run";
    let shown = text(same);
    assert.strictEqual(await compare("same.avl"), true);
    const drawn = await shown;
    assert.strictEqual(drawn.differences, 0);
    assert.ok(drawn.buttons.includes("compare") && drawn.buttons.includes("clear") && !drawn.buttons.includes("pin"));
    assert.deepStrictEqual(table().rows, plain.rows);
    assert.strictEqual(results.allCasesShown?.against, uriOf("same.avl").toString());

    // A file whose cases all fail leaves the table, still compared, and says why.
    assert.strictEqual(await compare("broken.avl"), false);
    assert.match(results.current?.comparing ?? "", /^Not compared with the run cases of broken\.avl: \S/);
    assert.strictEqual(results.current?.comparedAll, "same.avl with v1.run");

    // Another version: the numbers change, and after a rerun again.
    const area = "Differences from the run cases of area.avl with v1.run";
    shown = text(area);
    assert.strictEqual(await compare("area.avl"), true);
    assert.ok((await shown).differences >= 1, JSON.stringify(table().diffs));
    const diffs = table().diffs;
    assert.ok(diffs?.every((d) => d[0] === "" && d[1] === ""));
    assert.match((await results.copy("All cases")) ?? "", new RegExp(`\\n${area.replace(/\./g, "\\.")}\\n`));
    // Its columns change without a run, and the comparison stays.
    assert.strictEqual(results.redrawAllCases(), true);
    assert.deepStrictEqual(table().diffs, diffs);
    const again = text(`${area}. Comparing with the run cases of area.avl (2 of 2)...`).then(() => text(area));
    await vscode.commands.executeCommand(COMMANDS.runAllCases, uriOf("v1.avl"));
    await again;
    assert.deepStrictEqual(table().diffs, diffs);

    // Without it the table is as it was.
    assert.strictEqual(results.clearDifferences(), true);
    assert.deepStrictEqual([table(), results.current?.compared], [plain, undefined]);
    assert.strictEqual(results.clearDifferences(), false);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    // Windows may still hold a file of the folder for a moment: retry.
    await removeFolder(dir);
  });

  // T2961: a version without a .run file flies the shown file's run case, so
  // the same airplane under another name has no differences; a re-run too.
  test("Compare... with a file that has no run cases of its own", async function () {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-same-case-"));
    const file = (name: string) => path.join(dir, name);
    const sample = (name: string) => path.join(folder.uri.fsPath, name);
    fs.copyFileSync(sample("vanilla.avl"), file("v1.avl"));
    fs.copyFileSync(sample("vanilla.avl"), file("v2.avl"));
    // Run case 1 alone, so that the list holds v2.avl alone.
    const run = fs.readFileSync(sample("vanilla.run"), "utf8");
    fs.writeFileSync(file("v1.run"), run.slice(0, run.search(/\n *-+\s*\n *Run case +2/) + 1));
    const uri = vscode.Uri.file(file("v1.avl"));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { results } = await ext.activate();
    assert.ok(results);
    const answer = await vscode.commands.executeCommand<RunAnswer | null>(COMMANDS.runCase, uri, 1);
    if (!solved(answer)) {
      await removeFolder(dir);
      this.skip();
    }
    const compared = () =>
      new Promise<number>((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error("timed out waiting for the comparison")), 60_000);
        const d = results.onDidReport((r) => {
          if (r.type === "drawn" && r.comparedText === "Differences from run case 1 of v2.avl with v1.run") {
            clearTimeout(timer);
            d.dispose();
            resolve(r.differences);
          }
        });
      });
    let shown = compared();
    assert.strictEqual(await acceptLists(COMMANDS.compareCase), true);
    assert.strictEqual(await shown, 0);
    const alpha = results.current?.tables.find((t) => t.title === "Flight state")?.rows.find((r) => r[0] === "Alpha");
    assert.ok(Number(alpha?.[1]) > 1, "not AVL's default case");
    shown = compared();
    await vscode.commands.executeCommand(COMMANDS.runCase, uri, 1);
    assert.strictEqual(await shown, 0);
    assert.strictEqual(results.clearDifferences(), true);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    // Windows may still hold a file of the folder for a moment: retry.
    await removeFolder(dir);
  });

  test("T3778: a model with both symmetry planes shows the right slopes of CDff and e", async function () {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.results);
    const greff = vscode.Uri.file(path.join(vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "", "greff.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(greff));
    const answer = await vscode.commands.executeCommand<RunAnswer | null>(COMMANDS.runCase, greff, 1);
    if (!solved(answer)) {
      this.skip();
    }
    const t = a.results.current?.tables.find((x) => x.title === "Control derivatives (ST, per degree)");
    assert.deepStrictEqual(
      t?.rows.map((r) => [r[0], ...r.slice(-2)]),
      [
        ["flap1", "0.000149", "0.119860"],
        ["flap2", "0.000287", "0.044194"],
        ["flap3", "0.000193", "-0.164054"],
      ],
    );
    assert.strictEqual(t.notes?.[0], "AVL lists CDff -0.000773 and e 1.827226");
    // T3786: and testdes, whose wing has five design variables, a table of those.
    const testdes = vscode.Uri.joinPath(greff, "..", "testdes.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(testdes));
    assert.ok(solved(await vscode.commands.executeCommand<RunAnswer | null>(COMMANDS.runCase, testdes, 1)));
    const designs = a.results.current?.tables.find((x) => x.title === DESIGN_DERIVATIVES);
    assert.deepStrictEqual(
      designs?.rows.map((r) => [r[0], r[1]]),
      [
        ["Des1", "0.023094"],
        ["Des2", "0.033186"],
        ["Des3", "0.014984"],
        ["Des4", "0.004279"],
        ["Des5", "0.000516"],
      ],
    );
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });
});
