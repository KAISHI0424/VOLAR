// T514: error checks for .mass files in a real VS Code.

import * as assert from "assert";
import { execFileSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { MODES_TABLE, NO_APPARENT_MASS } from "../panels/results-tables";
import { removeFolder } from "./folders";

function next<T>(event: vscode.Event<T>, what: string, ok: (v: T) => boolean = () => true): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      sub.dispose();
      reject(new Error(`timed out waiting for ${what}`));
    }, 30000);
    const sub = event((v) => {
      if (ok(v)) {
        clearTimeout(timer);
        sub.dispose();
        resolve(v);
      }
    });
  });
}

suite("mass checks", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
  });

  test("a bad table line in a .mass document gets a warning", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const doc = await vscode.workspace.openTextDocument({
      language: "avl-mass",
      content: "Lunit = 1 m\n1.0 2.0 3.0 4.0\n1.0 2.0 x 4.0\n",
    });
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let got: vscode.Diagnostic[] = [];
    while (got.length === 0 && Date.now() < end) {
      await new Promise((r) => setTimeout(r, 100));
      got = vscode.languages.getDiagnostics(doc.uri);
    }
    assert.deepStrictEqual(
      got.map((d) => [d.range.start.line, d.severity, d.source, d.message]),
      [
        [2, vscode.DiagnosticSeverity.Warning, "volar", "bad data line ignored: expected a number, found 'x'"],
        // T3858: the file sets no gravity and no air density.
        ...[
          "no `g` line: AVL takes a gravity of 1 m/Tunit^2, and `MSET` writes it into the run cases",
          "no `rho` line: AVL takes an air density of 1 Munit/m^3, and `MSET` writes it into the run cases",
        ].map((m) => [0, vscode.DiagnosticSeverity.Information, "volar", m]),
      ],
    );
  });
});

suite("mass hover and hints", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
  });

  test("table columns are named in hovers and hints", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const doc = await vscode.workspace.openTextDocument({
      language: "avl-mass",
      content: "Lunit = 1 m\n 2.0 1.0 0 0\n",
    });
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let hover = "";
    while (!hover.includes("**x**") && Date.now() < end) {
      const hs = await vscode.commands.executeCommand<vscode.Hover[]>(
        "vscode.executeHoverProvider",
        doc.uri,
        new vscode.Position(1, 5),
      );
      hover = (hs ?? [])
        .flatMap((h) => h.contents.map((c) => (typeof c === "string" ? c : "value" in c ? c.value : "")))
        .join("\n");
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(hover.includes("**x** (Lunit) - x of the item's own CG"), hover);
    const hints = await vscode.commands.executeCommand<vscode.InlayHint[]>(
      "vscode.executeInlayHintProvider",
      doc.uri,
      new vscode.Range(0, 0, 2, 0),
    );
    assert.deepStrictEqual(
      (hints ?? []).map((h) => (typeof h.label === "string" ? h.label : "")),
      // T2409: and the total after the last row.
      ["mass:", "x:", "y:", "z:", "total 2 Munit, CG x 1 y 0 z 0 m"],
    );
  });

  // T2443: on b737.mass in the workspace: the Outline (T2439), the total
  // after the last row (T2409) and a row label's hover (T2441).
  test("b737.mass: Outline, total hint and row-label hover", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "b737.mass"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let symbols: vscode.DocumentSymbol[] = [];
    while (symbols.length === 0 && Date.now() < end) {
      symbols =
        (await vscode.commands.executeCommand<vscode.DocumentSymbol[]>("vscode.executeDocumentSymbolProvider", uri)) ??
        [];
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(
      symbols.slice(0, 7).map((s) => [s.name, s.detail]),
      [
        ["Lunit", "0.3048 m"],
        ["Munit", "0.4535 kg"],
        ["Tunit", "1.0 s"],
        ["g", "9.81"],
        ["rho", "0.38"],
        ["cockpit", "1700.63 kg at (3.048, 0, 1.905) m"],
        ["wing", "11008.7 kg at (22.098, 0, -0.381) m"],
      ],
    );
    const last = symbols[symbols.length - 1].range.start.line;
    const hints =
      (await vscode.commands.executeCommand<vscode.InlayHint[]>(
        "vscode.executeInlayHintProvider",
        uri,
        new vscode.Range(last, 0, last + 1, 0),
      )) ?? [];
    const totals = hints.map((h) => (typeof h.label === "string" ? h.label : "")).filter((l) => l.startsWith("total "));
    assert.strictEqual(totals.length, 1, JSON.stringify(totals));
    assert.match(totals[0], /^total [0-9.e+-]+ kg, CG x [0-9.e+-]+ y [0-9.e+-]+ z [0-9.e+-]+ m$/);
    const wing = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.includes("! wing"));
    const col = doc.lineAt(wing).text.indexOf("!") + 2;
    const hs = await vscode.commands.executeCommand<vscode.Hover[]>(
      "vscode.executeHoverProvider",
      uri,
      new vscode.Position(wing, col),
    );
    const text = (hs ?? [])
      .flatMap((h) => h.contents.map((c) => (typeof c === "string" ? c : "value" in c ? c.value : "")))
      .join("\n");
    assert.ok(text.includes("**wing**: mass 11008.7 kg at x 22.098, y 0, z -0.381 m"), text);
  });

  // T2448: on a copy outside the workspace: the short-row quick fix
  // (T2446) and the missing parameter lines (T2444).
  test("a short .mass row gets a fix and missing parameters complete", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-mass-fix-"));
    const uri = vscode.Uri.file(path.join(dir, "short.mass"));
    fs.writeFileSync(uri.fsPath, "Lunit = 1 m\nrho = 1.2\n 5 1 ! nose\nM\n");
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let fixes: vscode.CodeAction[] = [];
    while (fixes.length === 0 && Date.now() < end) {
      const actions = await vscode.commands.executeCommand<vscode.CodeAction[]>(
        "vscode.executeCodeActionProvider",
        uri,
        new vscode.Range(2, 0, 2, 0),
        vscode.CodeActionKind.QuickFix.value,
      );
      fixes = (actions ?? []).filter((a) => a.edit !== undefined);
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.deepStrictEqual(
      fixes.map((a) => a.title),
      ["Write the 2 zero(s) AVL reads here"],
    );
    const edit = fixes[0].edit;
    assert.ok(edit);
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.strictEqual(doc.lineAt(2).text, " 5 1 0 0 ! nose");
    const list = await vscode.commands.executeCommand<vscode.CompletionList>(
      "vscode.executeCompletionItemProvider",
      uri,
      new vscode.Position(3, 1),
    );
    const labels = (list?.items ?? [])
      .filter((i) => i.kind === vscode.CompletionItemKind.Property)
      .map((i) => (typeof i.label === "string" ? i.label : i.label.label));
    assert.deepStrictEqual(labels, ["Munit", "Tunit", "g"]);
    await removeFolder(dir);
  });

  // T2454: a parameter set twice: the fix removing the dropped line
  // (T2452) and the value hover (T2449).
  test("a repeated .mass parameter gets a removal fix and a value hover", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-mass-twice-"));
    const uri = vscode.Uri.file(path.join(dir, "twice.mass"));
    fs.writeFileSync(uri.fsPath, "Lunit = 0.3048 m\n 1 0 0 0\nLunit = 2 ft\n");
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let text = "";
    while (!text.includes("1 Lunit") && Date.now() < end) {
      const hs = await vscode.commands.executeCommand<vscode.Hover[]>(
        "vscode.executeHoverProvider",
        uri,
        new vscode.Position(0, 10),
      );
      text = (hs ?? [])
        .flatMap((h) => h.contents.map((c) => (typeof c === "string" ? c : "value" in c ? c.value : "")))
        .join("\n");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(text.includes("1 Lunit = 0.3048 m"), text);
    assert.ok(text.includes("AVL keeps another line's value: 1 Lunit = 2 ft."), text);
    const actions = await vscode.commands.executeCommand<vscode.CodeAction[]>(
      "vscode.executeCodeActionProvider",
      uri,
      new vscode.Range(2, 0, 2, 0),
      vscode.CodeActionKind.QuickFix.value,
    );
    const fixes = (actions ?? []).filter((a) => a.edit !== undefined);
    assert.deepStrictEqual(
      fixes.map((a) => a.title),
      ["Remove line 1, whose Lunit AVL drops"],
    );
    const edit = fixes[0].edit;
    assert.ok(edit);
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.strictEqual(doc.getText(), " 1 0 0 0\nLunit = 2 ft\n");
    await removeFolder(dir);
  });

  // T2461: on b737.mass: the * block folds (T2459) and the * and + lines
  // end with their row counts (T2457).
  test("b737.mass: * block folding and row-count hints", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "b737.mass"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let folds: vscode.FoldingRange[] = [];
    while (!folds.some((f) => f.start === 30) && Date.now() < end) {
      folds =
        (await vscode.commands.executeCommand<vscode.FoldingRange[]>("vscode.executeFoldingRangeProvider", uri)) ?? [];
      await new Promise((r) => setTimeout(r, 100));
    }
    const star = folds.find((f) => f.start === 30);
    assert.ok(star, JSON.stringify(folds));
    assert.strictEqual(star.end, 39);
    const hints =
      (await vscode.commands.executeCommand<vscode.InlayHint[]>(
        "vscode.executeInlayHintProvider",
        uri,
        new vscode.Range(30, 0, 44, 0),
      )) ?? [];
    const counts = hints
      .map((h) => [h.position.line, typeof h.label === "string" ? h.label : ""] as [number, string])
      .filter(([, l]) => /^(\d+ rows?|no rows)$/.test(l));
    assert.deepStrictEqual(counts, [
      [30, "9 rows"],
      [40, "1 row"],
      [42, "1 row"],
      [43, "1 row"],
    ]);
  });

  // T2465: on b737.mass: a row's Go to Definition (T2462) and a * line's
  // references (T2464).
  test("b737.mass: row definition and * line references", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "b737.mass"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let defs: (vscode.Location | vscode.LocationLink)[] = [];
    while (defs.length === 0 && Date.now() < end) {
      defs =
        (await vscode.commands.executeCommand<(vscode.Location | vscode.LocationLink)[]>(
          "vscode.executeDefinitionProvider",
          uri,
          new vscode.Position(44, 2),
        )) ?? [];
      await new Promise((r) => setTimeout(r, 100));
    }
    const lines = defs.map((d) => ("range" in d ? d.range : d.targetRange).start.line);
    assert.deepStrictEqual(lines, [42, 43]);
    const refs =
      (await vscode.commands.executeCommand<vscode.Location[]>(
        "vscode.executeReferenceProvider",
        uri,
        new vscode.Position(30, 2),
      )) ?? [];
    const rows = refs.map((l) => l.range.start.line).filter((l) => l !== 30);
    assert.deepStrictEqual(rows, [31, 32, 33, 34, 35, 36, 37, 38, 39]);
  });

  // T2488: Rename Symbol on a label of a copy of b737.mass (T2487).
  test("renaming a .mass label edits every row with it", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-mass-rename-"));
    const uri = vscode.Uri.file(path.join(dir, "b737.mass"));
    fs.copyFileSync(path.join(folder.uri.fsPath, "b737.mass"), uri.fsPath);
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const wing = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.includes("! wing"));
    const col = doc.lineAt(wing).text.indexOf("! wing") + 3;
    const end = Date.now() + 20000;
    let edit: vscode.WorkspaceEdit | undefined;
    while (edit === undefined && Date.now() < end) {
      try {
        edit = await vscode.commands.executeCommand<vscode.WorkspaceEdit>(
          "vscode.executeDocumentRenameProvider",
          uri,
          new vscode.Position(wing, col),
          "main wing",
        );
      } catch {
        edit = undefined;
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(edit);
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.ok(doc.lineAt(wing).text.endsWith("! main wing"), doc.lineAt(wing).text);
    assert.ok(!doc.getText().includes("! wing"));
    await removeFolder(dir);
  });

  // T2515: SI hints after plane.mass's ft and slug lines (T2513).
  test("plane.mass's ft and slug lines get SI hints", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "plane.mass"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let labels: string[] = [];
    while (labels.length < 2 && Date.now() < end) {
      const hints =
        (await vscode.commands.executeCommand<vscode.InlayHint[]>(
          "vscode.executeInlayHintProvider",
          uri,
          new vscode.Range(14, 0, 17, 0),
        )) ?? [];
      labels = hints
        .map((h) => `${h.position.line} ${typeof h.label === "string" ? h.label : ""}`)
        .filter((l) => l.includes("= "))
        .sort();
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.deepStrictEqual(labels, ["14 = 0.3048 m", "15 = 14.5939 kg"]);
  });

  // T2522: the row SI hover on plane.mass (T2516) and the * line's kept value on b737.mass (T2520).
  test("mass hovers give SI values and the first row's kept value", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const hoverAt = async (file: string, line: number, ch: number, want: string): Promise<string> => {
      const uri = vscode.Uri.file(path.join(folder.uri.fsPath, file));
      const doc = await vscode.workspace.openTextDocument(uri);
      await vscode.window.showTextDocument(doc);
      const end = Date.now() + 20000;
      let text = "";
      while (!text.includes(want) && Date.now() < end) {
        const hs =
          (await vscode.commands.executeCommand<vscode.Hover[]>(
            "vscode.executeHoverProvider",
            uri,
            new vscode.Position(line, ch),
          )) ?? [];
        text = hs
          .flatMap((h) => h.contents.map((c) => (typeof c === "string" ? c : "value" in c ? c.value : "")))
          .join("\n");
        await new Promise((r) => setTimeout(r, 100));
      }
      return text;
    };
    const si = await hoverAt("plane.mass", 23, 2, "In SI units");
    assert.ok(si.includes("In SI units, after the `*` and `+` lines: 2.5875 kg"), si);
    const kept = await hoverAt("b737.mass", 30, 2, "keeps");
    assert.ok(kept.includes("Applies to 9 rows, on lines 32 to 40. Line 32 (cockpit) keeps mass 1700.63 kg."), kept);
  });

  // T2527: the total tooltip's SI values on plane.mass (T2523).
  test("plane.mass's total tooltip gives SI values", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "plane.mass"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let tip = "";
    while (!tip.includes("In SI units") && Date.now() < end) {
      const hints =
        (await vscode.commands.executeCommand<vscode.InlayHint[]>(
          "vscode.executeInlayHintProvider",
          uri,
          new vscode.Range(0, 0, doc.lineCount, 0),
        )) ?? [];
      const total = hints.find((h) => typeof h.label === "string" && h.label.startsWith("total "));
      tip = typeof total?.tooltip === "string" ? total.tooltip : (total?.tooltip?.value ?? "");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(/\. In SI units: [0-9.]+ kg, CG x /.test(tip), tip);
    // T3216: and then the air's part.
    const air =
      " kg-m^2. The air around plane.avl adds (for the modes) an apparent mass, in slug, of mxx 0, myy 0.000320934, mzz 0.0213148, and about ";
    assert.ok(tip.includes(air), tip);
  });

  // T2533: the g and rho SI hints on plane.mass (T2531).
  test("plane.mass's g and rho lines end with SI values", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "plane.mass"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let labels: string[] = [];
    while (labels.length < 2 && Date.now() < end) {
      const hints =
        (await vscode.commands.executeCommand<vscode.InlayHint[]>(
          "vscode.executeInlayHintProvider",
          uri,
          new vscode.Range(18, 0, 20, 0),
        )) ?? [];
      labels = hints.map((h) => `${h.position.line} ${typeof h.label === "string" ? h.label : ""}`).sort();
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.deepStrictEqual(labels, ["18 = 9.80846 m/s^2", "19 = 1.22557 kg/m^3"]);
  });

  // T2535: unit names after a unit line's number (T2534).
  test("unit names complete after Lunit's number", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const doc = await vscode.workspace.openTextDocument({ language: "avl-mass", content: "Lunit = 0.3048 \n" });
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let items: vscode.CompletionItem[] = [];
    while (!items.some((i) => i.label === "ft") && Date.now() < end) {
      const list = await vscode.commands.executeCommand<vscode.CompletionList>(
        "vscode.executeCompletionItemProvider",
        doc.uri,
        new vscode.Position(0, 15),
      );
      items = list?.items ?? [];
      await new Promise((r) => setTimeout(r, 250));
    }
    const ft = items.find((i) => i.label === "ft");
    assert.ok(ft);
    assert.strictEqual(ft.detail, "1 ft = 0.3048 m");
    assert.ok(items.some((i) => i.label === "m" && i.detail === "SI (m)"));
    assert.ok(!items.some((i) => i.label === "slug"));
  });

  // T2538: the unit mix-up note and its quick fix (T2536).
  test("Lunit = 0.3048 ft gets a note and a fix", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const doc = await vscode.workspace.openTextDocument({ language: "avl-mass", content: "Lunit = 0.3048 ft\n" });
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let notes: vscode.Diagnostic[] = [];
    while (notes.length === 0 && Date.now() < end) {
      notes = vscode.languages
        .getDiagnostics(doc.uri)
        .filter((d) => d.severity === vscode.DiagnosticSeverity.Information);
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.deepStrictEqual(
      notes.map((n) => n.message.split(" ").slice(0, 2).join(" ")),
      ["Lunit =", "no `g`", "no `rho`"],
    );
    assert.ok(notes[0].message.startsWith("Lunit = 0.3048 ft makes one unit 0.3048 ft"), notes[0].message);
    const actions =
      (await vscode.commands.executeCommand<vscode.CodeAction[]>(
        "vscode.executeCodeActionProvider",
        doc.uri,
        new vscode.Range(0, 2, 0, 2),
      )) ?? [];
    const fix = actions.find((a) => a.title === "Write Lunit = 1 ft");
    assert.ok(fix);
    assert.ok(fix.edit);
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
    assert.strictEqual(doc.lineAt(0).text, "Lunit = 1 ft");
  });
});

suite("new mass file", () => {
  let dir: string;
  setup(() => {
    dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-new-mass-")));
  });
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });

  test("T3871: New Mass File takes the run case's numbers, or makes them up, once", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const [folder] = vscode.workspace.workspaceFolders ?? [];
    for (const name of ["vanilla.avl", "vanilla.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, name), path.join(dir, name));
    }
    fs.copyFileSync(path.join(dir, "vanilla.avl"), path.join(dir, "alone.avl"));
    /** Runs the command on `name`.avl and reads the line of the airplane, its first four numbers. */
    const made = async (name: string, unit?: string) => {
      const avl = vscode.Uri.file(path.join(dir, `${name}.avl`));
      const file = await vscode.commands.executeCommand<vscode.Uri | undefined>("volar.newMassFile", avl, unit);
      assert.strictEqual(file?.fsPath, vscode.Uri.file(path.join(dir, `${name}.mass`)).fsPath);
      assert.strictEqual(vscode.window.activeTextEditor?.document.uri.fsPath, file.fsPath);
      const text = fs.readFileSync(file.fsPath, "utf8");
      const numbers = /^ *([-\d. ]+) {2}! whole airplane$/m.exec(text)?.[1].split(/ +/).map(Number);
      return { text, unit: /^Lunit = .*$/m.exec(text)?.[0], numbers: numbers?.slice(0, 4) };
    };
    // The unit is asked for only when the numbers are made up.
    const own = await made("vanilla", "ft");
    assert.deepStrictEqual([own.unit, own.numbers], ["Lunit = 1 m", [100, 0.65, 0, 0]]);
    assert.ok(own.text.includes("first run case of vanilla.run"), own.text);
    const alone = await made("alone", "ft");
    assert.deepStrictEqual([alone.unit, alone.numbers], ["Lunit = 0.3048 m", [7.6, 0.5, 0, 0]]);
    assert.ok(alone.text.includes("MADE UP"), alone.text);
    // There now: opened, not written over.
    fs.writeFileSync(path.join(dir, "alone.mass"), "# mine\n");
    assert.strictEqual((await made("alone", "m")).text, "# mine\n");
    const run = vscode.Uri.file(path.join(dir, "vanilla.run"));
    assert.strictEqual(await vscode.commands.executeCommand("volar.newMassFile", run), undefined);
  });

  test("T3882: the Modes table of a model without a mass file has a button for one", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { results } = await ext.activate();
    assert.ok(results);
    const [folder] = vscode.workspace.workspaceFolders ?? [];
    for (const name of ["vanilla.avl", "vanilla.run", "sd7037.dat"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, name), path.join(dir, name));
    }
    const avl = vscode.Uri.file(path.join(dir, "vanilla.avl"));
    const modes = async () => {
      // A page that is still being opened hears no button.
      const drawn = next(results.onDidReport, "the tables", (r) => r.type === "drawn" && r.tables > 0);
      await vscode.commands.executeCommand("volar.showModes", avl, 1);
      await drawn;
      const table = results.current?.tables.find((t) => t.title === MODES_TABLE);
      assert.ok(table);
      return { button: table.massButton === true, note: (table.caption ?? "").includes(NO_APPARENT_MASS) };
    };
    assert.deepStrictEqual(await modes(), { button: true, note: true });
    const mass = vscode.Uri.file(path.join(dir, "vanilla.mass")).fsPath;
    const opened = next(
      vscode.window.onDidChangeActiveTextEditor,
      "the mass file's editor",
      (e) => e?.document.uri.fsPath === mass,
    );
    assert.strictEqual(results.press("new-mass", MODES_TABLE), true);
    await opened;
    assert.match(fs.readFileSync(mass, "utf8"), /first run case of vanilla\.run/);
    assert.deepStrictEqual(await modes(), { button: false, note: false });
  });

  test("T3240: a mass file's table with the air's apparent mass is the program's", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { serverPath } = await ext.activate();
    assert.ok(serverPath !== undefined);
    const [folder] = vscode.workspace.workspaceFolders ?? [];
    for (const name of ["plane.avl", "plane.mass"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, name), path.join(dir, name));
    }
    const program = path.join(path.dirname(serverPath), `volar${process.platform === "win32" ? ".exe" : ""}`);
    const printed = (name: string) => {
      const args = ["mass", name, "--avl", "plane.avl", "--apparent", "--by-surface"];
      return execFileSync(program, args, { cwd: dir, encoding: "utf8" }).replace(/\r\n/g, "\n");
    };
    const mass = vscode.Uri.file(path.join(dir, "plane.mass"));
    const editor = await vscode.window.showTextDocument(mass);
    // The first line's lens gives the command with the file.
    const lenses = await vscode.commands.executeCommand<vscode.CodeLens[]>("vscode.executeCodeLensProvider", mass);
    const lens = lenses.find((l) => l.command?.command === "volar.showApparentMass");
    assert.ok(lens?.command);
    assert.strictEqual(lens.range.start.line, 0);
    const show = async (...args: unknown[]) => {
      const uri = await vscode.commands.executeCommand<vscode.Uri | undefined>("volar.showApparentMass", ...args);
      const shown = vscode.window.visibleTextEditors.find((e) => e.document.uri.toString() === uri?.toString());
      return { uri, shown, text: () => shown?.document.getText().replace(/\r\n/g, "\n") };
    };
    const first = await show(...(lens.command.arguments ?? []));
    assert.strictEqual(first.text(), printed("plane.mass"));
    assert.ok(first.shown !== undefined && first.shown.viewColumn !== editor.viewColumn);
    assert.strictEqual(vscode.window.activeTextEditor?.document.uri.toString(), mass.toString());
    // The editor's unsaved text, in the same editor beside it.
    const heavy = editor.document.getText().replace(" 0.1773 ", " 0.3546 ");
    fs.writeFileSync(path.join(dir, "heavy.mass"), heavy);
    const all = new vscode.Range(0, 0, editor.document.lineCount, 0);
    assert.ok(await editor.edit((e) => e.replace(all, heavy)));
    const [before, want] = [first.text(), printed("heavy.mass")];
    assert.notStrictEqual(want, before);
    const second = await show();
    assert.strictEqual(second.uri?.toString(), first.uri?.toString());
    for (let k = 0; k < 100 && second.text() !== want; k++) {
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    assert.strictEqual(second.text(), want);
    // Without its model, and not a mass file.
    const lone = vscode.Uri.file(path.join(dir, "lone.mass"));
    fs.copyFileSync(mass.fsPath, lone.fsPath);
    assert.strictEqual((await show(lone)).uri, undefined);
    assert.strictEqual((await show(vscode.Uri.file(path.join(dir, "plane.avl")))).uri, undefined);
  });
});
