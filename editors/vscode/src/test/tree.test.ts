// T506: the VOLAR Model tree in a real VS Code, with the volar-lsp server
// (built by `cargo build -p volar-lsp` before the tests run).

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { BUNDLED, MISSING, solved } from "./bundled";
import type { RunEvent } from "../commands/report";
import type { Node } from "../tree/nodes";
import { REFRESH_DELAY_MS } from "../tree/provider";

function sample(name: string): vscode.Uri {
  const folder = vscode.workspace.workspaceFolders?.[0];
  assert.ok(folder);
  return vscode.Uri.file(path.join(folder.uri.fsPath, name));
}

async function until<T>(what: string | (() => string), get: () => T | undefined, ms = 20000): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = get();
    if (v !== undefined) {
      return v;
    }
    if (Date.now() > end) {
      throw new Error(`timed out waiting for ${typeof what === "string" ? what : what()}`);
    }
    await new Promise((r) => setTimeout(r, 50));
  }
}

async function api(): Promise<VolarApi> {
  const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
  assert.ok(ext);
  return ext.activate();
}

suite("model tree", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
  });

  test("vanilla.avl: labels, click to jump, error badge after a breaking edit", async () => {
    const uri = sample("vanilla.avl");
    const editor = await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, client } = await api();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    assert.ok(tree);
    await tree.refresh();
    const top = await until("the model", () =>
      tree.current?.status === "loaded" && tree.document?.toString() === uri.toString()
        ? tree.getChildren()
        : undefined,
    );
    assert.deepStrictEqual(
      top.map((n) => n.label),
      ["Plane Vanilla", "Surfaces (3)", "Bodies (0)", "Controls (4)", "Design variables (0)", "Run cases (5)"],
    );
    const surfaces = tree.getChildren(top[1]);
    assert.deepStrictEqual(
      surfaces.map((n) => n.label),
      ["Wing", "H-stab", "V-stab"],
    );
    // T2971: what Export STL does with the flat tails, by the setting.
    const tips = () => tree.getChildren(tree.getChildren()[1]).map((n) => tree.getTreeItem(n).tooltip);
    const leaves = "No thickness: Export STL leaves the surface out (setting volar.stlFlatThickness)";
    assert.deepStrictEqual(tips(), [undefined, leaves, leaves]);
    const stl = vscode.workspace.getConfiguration("volar");
    await stl.update("stlFlatThickness", 0.12, vscode.ConfigurationTarget.Global);
    try {
      const gives = "No thickness: Export STL gives it 12 % of the chord (setting volar.stlFlatThickness)";
      await until("the new tooltips", () => (tips()[1] === gives ? true : undefined));
      assert.deepStrictEqual(tips(), [undefined, gives, gives]);
    } finally {
      await stl.update("stlFlatThickness", undefined, vscode.ConfigurationTarget.Global);
    }
    await until("the old tooltips", () => (tips()[1] === leaves ? true : undefined));
    const sections = tree.getChildren(surfaces[0]);
    assert.deepStrictEqual(
      sections.map((n) => `${n.label} ${n.description}`),
      ["Section 1 y 0., chord 1.0", "Section 2 y 5.0, chord 0.6"],
    );
    assert.deepStrictEqual(
      tree.getChildren(top[3]).map((n: Node) => n.label),
      ["flap", "aileron", "elevator", "rudder"],
    );
    assert.strictEqual(tree.view?.badge, undefined);

    // Clicking Section 2 runs its command, which moves the cursor to its line.
    const item = tree.getTreeItem(sections[1]);
    assert.ok(item.command);
    await vscode.commands.executeCommand(item.command.command, ...(item.command.arguments ?? []));
    assert.strictEqual(vscode.window.activeTextEditor?.document.uri.toString(), uri.toString());
    assert.strictEqual(vscode.window.activeTextEditor?.selection.active.line, 40);
    assert.strictEqual(vscode.window.activeTextEditor?.selection.active.character, 0);

    // Breaking a number line gives an error on the configuration node, a
    // badge of 1, and an error diagnostic at that line.
    const line = editor.document.lineAt(4); // "0       0       0.0" (iYsym iZsym Zsym)
    assert.strictEqual(line.text.trim(), "0       0       0.0");
    await editor.edit((e) => e.replace(new vscode.Range(4, 0, 4, 1), "x"));
    const config = await until("the error", () =>
      tree.current?.status === "error" ? tree.getChildren()[0] : undefined,
    );
    assert.strictEqual(config.icon, "error");
    assert.strictEqual(config.description, "error, line 5");
    assert.strictEqual((tree.view as vscode.TreeView<Node> | undefined)?.badge?.value, 1);
    // The items stay while the file has an error.
    assert.deepStrictEqual(
      tree.getChildren(tree.getChildren()[1]).map((n) => n.label),
      ["Wing", "H-stab", "V-stab"],
    );
    const diags = await until("the diagnostic", () => {
      const d = vscode.languages.getDiagnostics(uri);
      return d.length > 0 ? d : undefined;
    });
    assert.strictEqual(diags.length, 1);
    assert.strictEqual(diags[0].severity, vscode.DiagnosticSeverity.Error);
    assert.strictEqual(diags[0].range.start.line, 4);
    assert.strictEqual(diags[0].source, "volar");
  });
  test("run cases: vanilla and b737 list theirs; a click sends volar/run with the case number", async () => {
    const a = await api();
    assert.ok(a.tree && a.runner, "the server is running");
    const tree = a.tree;
    const runner = a.runner;
    const want: Record<string, string[]> = {
      "vanilla.avl": [1, 2, 3, 4, 5].map(
        (n) => `Case ${n} | beta ${5 * (n - 1)}, trims alpha (CL 1.16647), aileron, elevator, rudder`,
      ),
      "b737.avl": ["Case 1 | trims alpha (CL 0.544438), elevator"],
    };
    for (const [name, labels] of Object.entries(want)) {
      const uri = sample(name);
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
      await tree.refresh();
      const node = await until(`${name}'s run cases`, () =>
        tree.document?.toString() === uri.toString() && tree.currentRunCases !== undefined
          ? tree.getChildren().find((n) => n.id === "runcases")
          : undefined,
      );
      assert.strictEqual(node.label, `Run cases (${labels.length})`);
      assert.strictEqual(node.description, name.replace(".avl", ".run"));
      const cases = tree.getChildren(node);
      assert.deepStrictEqual(
        cases.map((n) => `${n.label} | ${n.description}`),
        labels,
      );
      // The click: the item's command runs the case through volar/run.
      const last = cases[cases.length - 1];
      const item = tree.getTreeItem(last);
      // T1718: the item's tooltip ends with the case's level-flight pair, T3317: after its center of gravity.
      assert.ok(
        String(item.tooltip).endsWith(
          name === "b737.avl"
            ? "\ncenter of gravity: x 65.2686\nlevel flight: CL 0.544438 at velocity 250 m/s"
            : "\ncenter of gravity: x 0.65\nlevel flight: CL 1.16647 at velocity 30.8633 Lunit/Tunit",
        ),
        String(item.tooltip),
      );
      assert.ok(item.command);
      assert.strictEqual(item.command.command, "volar.runCase");
      assert.deepStrictEqual(item.command.arguments?.[1], labels.length);
      const ran = new Promise<RunEvent>((resolve) => {
        const d = runner.onDidRun((e) => {
          d.dispose();
          resolve(e);
        });
      });
      await vscode.commands.executeCommand(item.command.command, ...(item.command.arguments ?? []));
      const e = await ran;
      assert.strictEqual(e.uri, uri.toString());
      assert.strictEqual(e.case, labels.length);
      // With or without the volar program on this machine, the server answers.
      assert.ok(e.answer);
      assert.strictEqual(e.answer.schema, 1);
      assert.strictEqual(e.answer.stale, false);
      // T1719: once solved, the case's tooltip names the last run's CL and alpha.
      if (solved(e.answer)) {
        const tip = await until("the last run in the tooltip", () => {
          const ran = tree
            .getChildren(tree.getChildren().find((n) => n.id === "runcases"))
            .find((n) => n.runCase === labels.length);
          return ran?.tooltip?.includes("\nlast run: CL ") ? ran.tooltip : undefined;
        });
        assert.match(tip, /\nlast run: CL -?\d+\.\d{3} at alpha -?\d+\.\d{2} deg$/);
      }
      // T1720: a failed run marks the case; the good run again clears it.
      const caseNode = () =>
        tree.getChildren(tree.getChildren().find((n) => n.id === "runcases")).find((n) => n.runCase === labels.length);
      tree.addRun({
        uri: uri.toString(),
        case: labels.length,
        answer: { schema: 1, ok: false, result: null, error: "test failure\nsecond line", stale: false },
      });
      assert.strictEqual(caseNode()?.icon, "error");
      assert.ok(caseNode()?.tooltip?.endsWith("\nlast run failed: test failure"), caseNode()?.tooltip);
      tree.addRun(e);
      if (e.answer.ok) {
        assert.notStrictEqual(caseNode()?.icon, "error");
        assert.ok(!caseNode()?.tooltip?.includes("failed"));
      }
      await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
    }
  });
  // T1721: Run All Cases on the Run cases node runs each case in turn and marks it.
  test("Run All Cases runs and marks vanilla's five cases", async () => {
    const a = await api();
    assert.ok(a.tree && a.runner);
    const tree = a.tree;
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    await tree.refresh();
    const node = await until("vanilla's run cases", () =>
      tree.document?.toString() === uri.toString() && tree.currentRunCases !== undefined
        ? tree.getChildren().find((n) => n.id === "runcases")
        : undefined,
    );
    assert.strictEqual(tree.getTreeItem(node).contextValue, "runCases");
    const ran: number[] = [];
    // T1730: the panel draws the All cases table as it fills in (cases still
    // to run read "waiting"); the runs themselves are not shown meanwhile.
    const headings: string[] = [];
    const drawn = a.results?.onDidReport((m) => {
      if (m.type === "drawn") {
        headings.push(m.heading);
      }
    });
    // The panel open and drawn first, so that no drawing waits for it to load.
    a.results?.showTables(() => ({ heading: "before Run All Cases", tables: [], error: null, stale: false }));
    await until("the panel ready", () => (headings.includes("before Run All Cases") ? true : undefined));
    // What an earlier test showed may have been drawn only now.
    headings.length = 0;
    const sub = a.runner.onDidRun((e) => ran.push(e.case));
    // T1813: the status bar counts the cases as they run.
    const statusTexts: string[] = [];
    const statusSub = a.status?.onDidChangeProgress((t) => statusTexts.push(t));
    const summary = await vscode.commands.executeCommand<string>("volar.runAllCases", node);
    sub.dispose();
    statusSub?.dispose();
    assert.deepStrictEqual(ran, [1, 2, 3, 4, 5]);
    if (a.status !== undefined) {
      assert.deepStrictEqual(
        statusTexts.slice(0, 5),
        [1, 2, 3, 4, 5].map((k) => `$(sync~spin) VOLAR: case ${k} of 5`),
      );
      assert.ok(!statusTexts[statusTexts.length - 1]?.includes("sync~spin"), statusTexts.join("\n"));
    }
    await until(
      () => `the full All cases table drawn (drawn: ${JSON.stringify(headings)})`,
      () => (headings.some((h) => /all cases: 5 run cases$/i.test(h)) ? true : undefined),
    );
    drawn?.dispose();
    assert.ok(
      headings.some((h) => /all cases: 5 run cases, [0-4] run so far$/i.test(h)),
      headings.join("\n"),
    );
    assert.ok(!headings.some((h) => /run case [0-9]/.test(h)), headings.join("\n"));
    assert.match(summary, /^VOLAR: 5 cases run/);
    // Each case now ends its tooltip with its last run, or its failure.
    const cases = tree.getChildren(tree.getChildren().find((n) => n.id === "runcases"));
    assert.strictEqual(cases.length, 5);
    for (const c of cases) {
      assert.match(c.tooltip ?? "", /\nlast run(: CL | failed: )/, c.tooltip);
    }
    // T1722: the results panel then shows one "All cases" table, a row per case.
    const shown = a.results?.current;
    assert.strictEqual(shown?.tables[0]?.title, "All cases");
    assert.strictEqual(shown?.tables[0]?.rows.length, 5);
    // T1723: a click on row 3 runs case 3 and shows its own tables. The
    // panel may still be loading the table (it opened during the runs), so
    // a click that finds no row yet is tried again.
    assert.ok(a.results);
    const rp = a.results;
    const again = new Promise<number>((resolve) => {
      const d = a.runner?.onDidRun((e) => {
        d?.dispose();
        resolve(e.case);
      });
    });
    let reported: unknown;
    for (let tries = 0; tries < 40; tries++) {
      reported = await new Promise<unknown>((resolve) => {
        const d = rp.onDidReport((m) => {
          if (m.type === "row") {
            d.dispose();
            resolve(m);
          }
        });
        rp.clickRow("All cases", 2);
      });
      if ((reported as { row: number | null }).row !== null) {
        break;
      }
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.deepStrictEqual(reported, { type: "row", title: "All cases", row: 2, strip: null, case: 3 });
    assert.strictEqual(await again, 3);
    assert.strictEqual(rp.last?.case, 3);
    assert.notStrictEqual(rp.current?.tables[0]?.title, "All cases");
    // T1724: Back to all cases shows the five-row table again and runs nothing.
    let runs = 0;
    const counting = a.runner.onDidRun(() => runs++);
    const back = new Promise<unknown>((resolve) => {
      const d = rp.onDidReport((m) => {
        if (m.type === "back") {
          d.dispose();
          resolve(m);
        }
      });
    });
    // T1725: and case 3's row is picked and scrolled to.
    const scrolled = new Promise<unknown>((resolve) => {
      const d = rp.onDidReport((m) => {
        if (m.type === "scrolled") {
          d.dispose();
          resolve(m);
        }
      });
    });
    assert.ok(rp.press("back"));
    assert.deepStrictEqual(await back, { type: "back", shown: true });
    assert.deepStrictEqual(await scrolled, {
      type: "scrolled",
      title: "All cases",
      found: true,
      unfolded: false,
      row: 2,
    });
    counting.dispose();
    assert.strictEqual(runs, 0);
    assert.strictEqual(rp.last, undefined);
    assert.strictEqual(rp.current?.tables[0]?.title, "All cases");
    assert.strictEqual(rp.current?.tables[0]?.rows.length, 5);
    // T1729: sorted by CL (high to low), Copy gives the rows in that order,
    // and Export CSV saves the All cases table.
    const sorted = new Promise<unknown>((resolve) => {
      const d = rp.onDidReport((m) => {
        if (m.type === "sorted") {
          d.dispose();
          resolve(m);
        }
      });
    });
    assert.ok(rp.press("sort", "All cases", 3));
    const order = (await sorted) as { column: string; descending: boolean; order: number[] };
    assert.strictEqual(order.column, "CL");
    assert.strictEqual(order.descending, true);
    const text = await rp.copy("All cases");
    assert.ok(text);
    const cls = text
      .split("\n")
      .slice(2)
      .filter((l) => l !== "")
      .map((l) => l.split("\t"));
    const all = rp.current?.tables[0]?.rows ?? [];
    // T3076: a title that begins with `-` is copied as text, not as a formula.
    const titleCopied = (row: readonly string[]) => row.map((c, i) => (i === 1 && c.startsWith("-") ? `'${c}` : c));
    assert.deepStrictEqual(
      cls,
      order.order.map((k) => titleCopied(all[k])),
    );
    const numbers = cls.map((c) => Number(c[3])).filter((v) => Number.isFinite(v) && v !== 0);
    assert.deepStrictEqual(
      numbers,
      [...numbers].sort((x, y) => y - x),
    );
    const csv = vscode.Uri.file(path.join(os.tmpdir(), `volar-all-cases-${process.pid}.csv`));
    assert.strictEqual((await rp.exportCsv(csv))?.fsPath, csv.fsPath);
    assert.match(fs.readFileSync(csv.fsPath, "utf8"), /\r\nAll cases\r\ncase,title,alpha,CL,CD,Cm,e\r\n/);
    fs.rmSync(csv.fsPath);
    // T1731: Run Failed Cases runs again only the cases whose run failed
    // (the tooltips say which), and the table keeps all five rows.
    const failedNow = cases.filter((c) => /\nlast run failed: /.test(c.tooltip ?? "")).map((c) => c.runCase);
    if (BUNDLED) {
      assert.deepStrictEqual(failedNow, [], "every case solves");
    } else if (MISSING) {
      assert.deepStrictEqual(failedNow, [1, 2, 3, 4, 5], "every case fails");
    }
    const rerun: number[] = [];
    const rerunSub = a.runner.onDidRun((e) => rerun.push(e.case));
    const failedSummary = await vscode.commands.executeCommand<string>("volar.runFailedCases", node);
    rerunSub.dispose();
    assert.deepStrictEqual(rerun, failedNow);
    if (failedNow.length === 0) {
      assert.strictEqual(failedSummary, "VOLAR: no case failed in the last Run All Cases.");
    } else {
      assert.match(failedSummary, new RegExp(`^VOLAR: ${failedNow.length} cases? run`));
      // T1812: the heading says how many of them solved now.
      assert.match(
        rp.current?.heading ?? "",
        new RegExp(`; \\d+ of ${failedNow.length} failed cases? solved$`),
        rp.current?.heading,
      );
    }
    assert.strictEqual(rp.current?.tables[0]?.title, "All cases");
    assert.deepStrictEqual(
      rp.current?.tables[0]?.rows.map((r) => r[0]),
      ["1", "2", "3", "4", "5"],
    );
    // T1809: the table's Run failed button runs the failed cases again (it
    // shows only when some case failed, as without the volar program).
    const stillFailed = (rp.current?.tables[0]?.notes ?? []).flatMap((n, i) =>
      typeof n === "string" ? [Number(rp.current?.tables[0]?.rows[i]?.[0])] : [],
    );
    if (stillFailed.length > 0) {
      const pressedRuns: number[] = [];
      let asked: string | undefined;
      const pressSub = a.runner.onDidRun((e) => pressedRuns.push(e.case));
      const askedSub = rp.onDidReport((m) => {
        if (m.type === "runFailed") {
          asked = m.uri;
        }
      });
      try {
        assert.ok(rp.press("run-failed", "All cases"));
        await until("the failed cases run again", () => (pressedRuns.length === stillFailed.length ? true : undefined));
        assert.deepStrictEqual(pressedRuns, stillFailed);
        // Drive letters may differ in case on Windows.
        assert.strictEqual(vscode.Uri.parse(asked ?? "").fsPath.toLowerCase(), uri.fsPath.toLowerCase());
      } finally {
        pressSub.dispose();
        askedSub.dispose();
      }
    }
    // T1814: Stop Running Cases stops Run All Cases after the case that runs.
    assert.strictEqual(await vscode.commands.executeCommand("volar.cancelRuns"), false, "nothing runs");
    const stopped: number[] = [];
    // T1815: a second Run All Cases meanwhile is refused.
    let second: Thenable<string> | undefined;
    let queuedBeforeStop: Thenable<unknown> | undefined;
    const stopSub = a.runner.onDidRun((e) => {
      stopped.push(e.case);
      if (stopped.length === 1) {
        // T1823: a Run Case queued before the stop still runs.
        queuedBeforeStop = vscode.commands.executeCommand("volar.runCase", uri, 2);
        void vscode.commands.executeCommand("volar.cancelRuns");
        // Still running until the case ends, so refused.
        second = vscode.commands.executeCommand<string>("volar.runAllCases", node);
      }
    });
    try {
      const stopSummary = await vscode.commands.executeCommand<string>("volar.runAllCases", node);
      assert.strictEqual(
        await second,
        "VOLAR: cases are running already; stop them first (VOLAR: Stop Running Cases).",
      );
      assert.match(stopSummary, /^VOLAR: 1 case run.*, then cancelled\.$/);
      assert.notStrictEqual(await queuedBeforeStop, undefined);
      assert.deepStrictEqual(stopped, [1, 2]);
    } finally {
      stopSub.dispose();
    }
    // T1816: a Run Case during Run All Cases waits for the case that runs
    // and goes before the next one; the table keeps its rows.
    const queuedRuns: number[] = [];
    let single: Thenable<unknown> | undefined;
    let trimmed: Thenable<unknown> | undefined;
    let tipDuringFour: string | undefined;
    const queueSub = a.runner.onDidRun((e) => {
      queuedRuns.push(e.case);
      // T1822: while the queued Run Case (4) runs, the tooltip names the Trim (3) still waiting.
      if (queuedRuns.length === 2) {
        tipDuringFour = a.status?.tooltip;
      }
      if (queuedRuns.length === 1) {
        single = vscode.commands.executeCommand("volar.runCase", uri, 4);
        // T1821: a Trim with its targets given (the case's own constraints) waits its turn too.
        trimmed = vscode.commands.executeCommand("volar.trim", uri, 3, null);
      }
    });
    try {
      await vscode.commands.executeCommand<string>("volar.runAllCases", node);
      await single;
      await trimmed;
      assert.deepStrictEqual(queuedRuns, [1, 4, 3, 2, 3, 4, 5]);
      if (a.status !== undefined) {
        assert.strictEqual(tipDuringFour, "Running the cases of vanilla.avl; then case 3; click to stop");
        assert.ok(!(a.status.tooltip ?? "").includes("then case"), a.status.tooltip);
      }
      // T1824: the last queued run (the Trim of case 3) shows once the table
      // is done, and Back to all cases returns to the table.
      // (rp.last was narrowed to undefined above; it changed since.)
      const lateRun = rp.last as { case: number } | undefined;
      assert.strictEqual(lateRun?.case, 3);
      assert.notStrictEqual(rp.current?.tables[0]?.title, "All cases");
      const backToTable = new Promise<unknown>((resolve) => {
        const d = rp.onDidReport((m) => {
          if (m.type === "back") {
            d.dispose();
            resolve(m);
          }
        });
      });
      assert.ok(rp.press("back"));
      assert.deepStrictEqual(await backToTable, { type: "back", shown: true });
      assert.strictEqual(rp.current?.tables[0]?.title, "All cases");
      assert.deepStrictEqual(
        rp.current?.tables[0]?.rows.map((r) => r[0]),
        ["1", "2", "3", "4", "5"],
      );
      // T2835: five cases without titles, told apart by their sideslip.
      assert.deepStrictEqual(
        rp.current?.tables[0]?.rows.map((r) => r[1]),
        // (Without the volar program each row is its failure.)
        (rp.current?.tables[0]?.rows ?? []).map((r, k) =>
          (r[1] ?? "").startsWith("failed: can't run ") ? r[1] : `-unnamed- (beta ${5 * k})`,
        ),
      );
    } finally {
      queueSub.dispose();
    }
    // T1732: the volar.allCasesColumns setting picks the table's numbers on the next Run All Cases.
    const config = vscode.workspace.getConfiguration("volar");
    await config.update("allCasesColumns", ["Xnp", "CL"], vscode.ConfigurationTarget.Global);
    try {
      await vscode.commands.executeCommand<string>("volar.runAllCases", node);
      assert.deepStrictEqual(rp.current?.tables[0]?.columns, ["case", "title", "Xnp", "CL"]);
      assert.strictEqual(rp.current?.tables[0]?.rows.length, 5);
    } finally {
      await config.update("allCasesColumns", undefined, vscode.ConfigurationTarget.Global);
    }
    // T1733: All Cases Columns (the table's Columns... button) saves the
    // quantities and redraws the table shown, running nothing.
    const asked = new Promise<void>((resolve) => {
      const d = rp.onDidAskColumns(() => {
        d.dispose();
        resolve();
      });
    });
    assert.ok(rp.press("columns", "All cases"));
    await asked;
    await vscode.commands.executeCommand("workbench.action.closeQuickOpen");
    let runsAfter = 0;
    const noRuns = a.runner.onDidRun(() => runsAfter++);
    try {
      const picked = await vscode.commands.executeCommand<string[]>("volar.allCasesColumns", [
        "past Mcr",
        "spiral",
        "alpha",
      ]);
      const ordered = ["alpha", "spiral", "past Mcr"];
      assert.deepStrictEqual(picked, ordered);
      assert.deepStrictEqual(vscode.workspace.getConfiguration("volar").get("allCasesColumns"), ordered);
      assert.deepStrictEqual(rp.current?.tables[0]?.columns, ["case", "title", ...ordered]);
      // T2943: no strip is past anything at vanilla's Mach 0.
      assert.deepStrictEqual(
        rp.current?.tables[0]?.rows.map((r) => r[4]),
        ["", "", "", "", ""],
      );
      assert.strictEqual(runsAfter, 0);
    } finally {
      noRuns.dispose();
      await config.update("allCasesColumns", undefined, vscode.ConfigurationTarget.Global);
    }
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
  });
  test("T1619: editing the .run file updates the run cases before saving; closing it unsaved restores them", async () => {
    const a = await api();
    assert.ok(a.tree);
    const tree = a.tree;
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    await tree.refresh();
    const count = () =>
      tree.document?.toString() === uri.toString()
        ? tree.getChildren().find((n) => n.id === "runcases")?.label
        : undefined;
    await until("five run cases", () => (count() === "Run cases (5)" ? true : undefined));
    // The .run file in its own editor (the tree keeps vanilla.avl), a sixth
    // case added and not saved.
    const run = await vscode.workspace.openTextDocument(sample("vanilla.run"));
    const editor = await vscode.window.showTextDocument(run, vscode.ViewColumn.Beside);
    const text = run.getText();
    const last = text.lastIndexOf(" -----");
    assert.ok(last > 0);
    const sixth = text.slice(last).replace("Run case  5:   -unnamed-", "Run case  6:   Added case");
    assert.notStrictEqual(sixth, text.slice(last));
    await editor.edit((e) => e.insert(run.positionAt(text.length), sixth));
    assert.ok(run.isDirty);
    await until("six run cases", () => (count() === "Run cases (6)" ? true : undefined));
    const node = tree.getChildren().find((n) => n.id === "runcases");
    assert.ok(node);
    assert.strictEqual(tree.getChildren(node)[5].label, "Case 6: Added case");
    // Closed without saving: the file on disk again.
    await vscode.window.showTextDocument(run);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await until("five run cases again", () => (count() === "Run cases (5)" ? true : undefined));
  });

  test("T136: after a run of vanilla, its case shows Forces, Derivatives, Strips and Modes; a strip shows in 3D", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const a = await api();
    assert.ok(a.tree && a.geometry);
    const tree = a.tree;
    const geometry = a.geometry;
    await tree.refresh();
    const runcases = await until("the run cases", () =>
      tree.document?.toString() === uri.toString() ? tree.getChildren().find((n) => n.id === "runcases") : undefined,
    );
    // The run's answer (CI has no volar program): vanilla case 1's strips,
    // checked against `volar solve --json` in crates/volar-cli/tests/lsp_run.rs.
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
      "vanilla-strips.json",
    );
    const result = JSON.parse(fs.readFileSync(fixture, "utf8"));
    tree.addRun({ uri: uri.toString(), case: 1, answer: { schema: 1, ok: true, result, error: null, stale: false } });
    const case1 = tree.getChildren(tree.getChildren().find((n) => n.id === "runcases") ?? runcases)[0];
    assert.deepStrictEqual(
      tree.getChildren(case1).map((n) => n.label),
      ["Forces", "Derivatives", "Strips", "Modes"],
    );
    const forces = tree.getTreeItem(tree.getChildren(case1)[0]);
    assert.deepStrictEqual(forces.command?.command, "volar.showResults");
    assert.deepStrictEqual(forces.command?.arguments, ["Forces and moments (FT)"]);
    // Selecting a strip outlines it in the 3D panel.
    const drawn = new Promise<void>((resolve) => {
      const d = geometry.onDidDraw((r) => {
        if (r.uri === uri.toString()) {
          d.dispose();
          resolve();
        }
      });
    });
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    const selected = new Promise<number>((resolve) => {
      const d = geometry.onDidSelect((r) => {
        d.dispose();
        resolve(r.highlighted);
      });
    });
    geometry.select("runcase/1/strips/0/3");
    assert.strictEqual(await selected, 1);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });
  test("T1763: a Sweeps node lists the sweep files that sweep the model", async () => {
    // The long name of the temporary folder (Windows runners give an 8.3
    // short one, which file events do not use).
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-tree-sweeps-")));
    fs.copyFileSync(sample("vanilla.avl").fsPath, path.join(dir, "vanilla.avl"));
    fs.writeFileSync(
      path.join(dir, "alpha.sweep.toml"),
      '[sweep]\nmodel = "vanilla.avl"\n\n[[parameter]]\npath = "alpha"\nvalues = [0, 2, 4]\n',
    );
    fs.writeFileSync(path.join(dir, "other.sweep.toml"), '[sweep]\nmodel = "b737.avl"\n');
    const uri = vscode.Uri.file(path.join(dir, "vanilla.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree } = await api();
    assert.ok(tree);
    await tree.refresh();
    const top = await until("the model", () =>
      tree.current?.status === "loaded" && tree.document?.toString() === uri.toString()
        ? tree.getChildren()
        : undefined,
    );
    const sweeps = top[top.length - 1];
    assert.strictEqual(sweeps.label, "Sweeps (1)");
    // Drive letters may differ in case on Windows.
    const same = (p: string | undefined) => (process.platform === "win32" ? p?.toLowerCase() : p);
    assert.deepStrictEqual(
      tree.getChildren(sweeps).map((n) => [n.label, n.command, same(n.commandUri)]),
      [["alpha.sweep.toml", "volar.openSweepEditor", same(path.join(dir, "alpha.sweep.toml"))]],
    );
    // T1766: the sweep's size.
    assert.strictEqual(tree.getChildren(sweeps)[0].description, "3 points, factorial");
    const item = tree.getTreeItem(tree.getChildren(sweeps)[0]);
    assert.strictEqual(item.command?.command, "volar.openSweepEditor");
    // T3096: what the sweep uses, under its path.
    assert.strictEqual(
      String(item.tooltip).split("\n").slice(1).join("\n"),
      "model vanilla.avl, mass none, run none, run case 1",
    );
    // T1764: its menu runs the sweep.
    assert.strictEqual(item.contextValue, "sweepFile");
    // T1765: the node follows the folder's sweep files.
    const sweepsLabel = () => {
      const nodes = tree.getChildren();
      return nodes[nodes.length - 1]?.label;
    };
    // VS Code starts to watch the folder a while after it was asked to, and
    // on a slow machine misses a file written before: written again until then.
    for (let k = 0; sweepsLabel() !== "Sweeps (2)"; k++) {
      assert.ok(k < 10, "timed out waiting for the new sweep file");
      fs.writeFileSync(path.join(dir, "beta.sweep.toml"), '[sweep]\nmodel = "vanilla.avl"\n');
      await until("the file", () => (sweepsLabel() === "Sweeps (2)" ? true : undefined), 2000).catch(() => undefined);
    }
    fs.unlinkSync(path.join(dir, "beta.sweep.toml"));
    await until("the deleted sweep file", () => (sweepsLabel() === "Sweeps (1)" ? true : undefined), 5000);
    // T1782: a CSV written in the folder rebuilds the tree (for a sweep's
    // solved and failed counts; the program that reads them is not part of
    // these tests, so the description itself stays).
    const rebuilt = new Promise<void>((resolve) => {
      const sub = tree.onDidRefresh(() => {
        sub.dispose();
        resolve();
      });
    });
    fs.writeFileSync(path.join(dir, "out.csv"), "alpha,CL,error\n0,0.1,\n");
    await Promise.race([
      rebuilt,
      new Promise((_, reject) => setTimeout(() => reject(new Error("no rebuild after the CSV")), 5000)),
    ]);
    assert.strictEqual(tree.getChildren(tree.getChildren().slice(-1)[0])[0].description, "3 points, factorial");
  });

  // Another editor or a panel opened at once left the tree, and the 3D view
  // with it, at the file before.
  test("T3911: an AVL file left again at once is the tree's file", async () => {
    const { tree } = await api();
    assert.ok(tree);
    const notes = await vscode.workspace.openTextDocument({ content: "notes", language: "plaintext" });
    for (const name of ["b737.avl", "vanilla.avl", "b737.avl"]) {
      const uri = sample(name);
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri), { preview: false });
      await vscode.window.showTextDocument(notes, { preview: false });
      await until(name, () => (tree.document?.toString() === uri.toString() ? true : undefined), 5000);
    }
    // A file closed before the tree turned to it isn't shown. Where VS Code
    // takes longer to close it than the tree to turn (T4026: a slow Mac), the
    // tree was right to turn: once more.
    const b737 = sample("b737.avl");
    for (let tries = 1; ; tries++) {
      await vscode.window.showTextDocument(notes, { preview: false });
      const unsaved = await vscode.workspace.openTextDocument({ content: "", language: "avl" });
      let turned: boolean | undefined;
      const closing = vscode.workspace.onDidCloseTextDocument((d) => {
        if (d === unsaved) {
          turned = tree.document?.toString() === unsaved.uri.toString();
        }
      });
      await vscode.window.showTextDocument(unsaved, { preview: false });
      await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
      const late = await until("the closed file", () => turned, 20000);
      closing.dispose();
      if (!late) {
        await new Promise((r) => setTimeout(r, 2 * REFRESH_DELAY_MS));
        assert.strictEqual(tree.document?.toString(), b737.toString());
        break;
      }
      assert.ok(tries < 20, "VS Code closed no file within the tree's delay");
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(b737), { preview: false });
      await until("b737.avl again", () => (tree.document?.toString() === b737.toString() ? true : undefined));
    }
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  // T2838: the click of a tree node, of the 3D view and of a results row.
  test("a jump uses the file's open tab, in its own column", async () => {
    const uri = sample("vanilla.avl");
    const jump = async (line: number) => {
      await vscode.commands.executeCommand("volar.revealLine", uri, line);
      const editor = vscode.window.activeTextEditor;
      assert.strictEqual(editor?.document.uri.toString(), uri.toString());
      assert.strictEqual(editor.selection.active.line, line);
      return vscode.window.tabGroups.all.flatMap((g) =>
        g.tabs
          .filter((t) => t.input instanceof vscode.TabInputText && t.input.uri.toString() === uri.toString())
          .map((t) => [g.viewColumn, t.isActive]),
      );
    };
    const open = (name: string, viewColumn: vscode.ViewColumn) =>
      vscode.window.showTextDocument(sample(name), { viewColumn, preview: false });
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    // Behind another tab of the second column, with a third file in the first.
    await open("b737.avl", vscode.ViewColumn.One);
    await open("vanilla.avl", vscode.ViewColumn.Two);
    await open("bd.avl", vscode.ViewColumn.Two);
    await open("b737.avl", vscode.ViewColumn.One);
    assert.deepStrictEqual(await jump(5), [[2, true]]);
    // Showing already, and the other column active.
    await open("b737.avl", vscode.ViewColumn.One);
    assert.deepStrictEqual(await jump(7), [[2, true]]);
    // Not open at all: a new tab beside the text that shows.
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await open("b737.avl", vscode.ViewColumn.One);
    assert.deepStrictEqual(await jump(9), [[1, true]]);
  });
});
