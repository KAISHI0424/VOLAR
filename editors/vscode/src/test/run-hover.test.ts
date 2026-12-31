// T2421: the .run file hovers and hints (T2413-T2419) reach a real VS Code:
// a run case header lists its trims and ends with their count, and a
// constraint and a parameter line are named in words. Reads bd.run in
// the workspace (reference/avl-3.52/runs) without writing to it.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { removeFolder } from "./folders";

// A hover's text as plain words: VS Code shows a plain-text hover as
// escaped Markdown (spaces as &nbsp;, some marks after a backslash).
async function hoverText(uri: vscode.Uri, pos: vscode.Position): Promise<string> {
  const hs = await vscode.commands.executeCommand<vscode.Hover[]>("vscode.executeHoverProvider", uri, pos);
  return (hs ?? [])
    .flatMap((h) => h.contents.map((c) => (typeof c === "string" ? c : "value" in c ? c.value : "")))
    .join("\n")
    .replace(/&nbsp;/g, " ")
    .replace(/\\(.)/g, "$1");
}

suite(".run file hovers", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
  });

  test("bd.run: header trims, trim count, constraint and parameter words", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    assert.strictEqual(doc.languageId, "avl-run");
    await vscode.window.showTextDocument(doc);
    const lines = doc.getText().split(/\r?\n/);
    const at = (start: string) => lines.findIndex((l) => l.startsWith(start));
    // The client may still be starting: retry until the hover comes back.
    const want = "Run case 1: 0 deg. bank";
    const end = Date.now() + 20000;
    let header = "";
    while (!header.includes(want) && Date.now() < end) {
      header = await hoverText(uri, new vscode.Position(2, 3));
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(header.includes(want), header);
    assert.ok(header.includes("alpha -> CL = 0.7"), header);
    assert.ok(header.includes("rudder -> Cn yaw"), header);

    const hints = await vscode.commands.executeCommand<vscode.InlayHint[]>(
      "vscode.executeInlayHintProvider",
      uri,
      new vscode.Range(0, 0, 44, 0),
    );
    assert.deepStrictEqual(
      (hints ?? []).map((h) => `${h.position.line} ${typeof h.label === "string" ? h.label : ""}`).sort(),
      // T2432: and Lunit after X_cg, Y_cg and Z_cg, which name no unit.
      ["2 4 trims", "28 Lunit", "29 Lunit", "30 Lunit"],
    );

    const alpha = await hoverText(uri, new vscode.Position(at(" alpha "), 3));
    assert.ok(alpha.includes("alpha: the angle of attack, in degrees. Driven until the lift coefficient CL"), alpha);
    const velocity = await hoverText(uri, new vscode.Position(at(" velocity "), 3));
    assert.ok(velocity.includes("velocity: the flight speed, in m/s."), velocity);
  });

  // T2438: the Outline (T2429) and folding (T2430) of bd.run.
  test("bd.run: the Outline lists the seven run cases, each folds", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.run"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const end = Date.now() + 20000;
    let symbols: vscode.DocumentSymbol[] = [];
    while (symbols.length === 0 && Date.now() < end) {
      symbols =
        (await vscode.commands.executeCommand<vscode.DocumentSymbol[]>("vscode.executeDocumentSymbolProvider", uri)) ??
        [];
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(
      symbols.map((s) => s.name),
      [0, 10, 20, 30, 40, 50, 60].map((d, k) => `Run case ${k + 1}: ${d} deg. bank`),
    );
    const kids = symbols[0].children;
    assert.strictEqual(kids.length, 37);
    assert.deepStrictEqual([kids[0].name, kids[0].detail], ["alpha", "-> CL = 0.700000"]);
    const folds =
      (await vscode.commands.executeCommand<vscode.FoldingRange[]>("vscode.executeFoldingRangeProvider", uri)) ?? [];
    assert.deepStrictEqual(
      folds.map((f) => f.start),
      symbols.map((s) => s.range.start.line),
    );
    assert.deepStrictEqual(
      folds.map((f) => f.end),
      symbols.map((s) => s.range.end.line),
    );
  });

  // T2468: Go to Definition from bd.run's rudder line (T2466).
  test("bd.run: a control name goes to its CONTROL lines in bd.avl", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.trimStart().startsWith("rudder "));
    assert.ok(row >= 0);
    const end = Date.now() + 20000;
    let defs: (vscode.Location | vscode.LocationLink)[] = [];
    while (defs.length === 0 && Date.now() < end) {
      defs =
        (await vscode.commands.executeCommand<(vscode.Location | vscode.LocationLink)[]>(
          "vscode.executeDefinitionProvider",
          uri,
          new vscode.Position(row, 3),
        )) ?? [];
      await new Promise((r) => setTimeout(r, 100));
    }
    const got = defs.map((d) => {
      const u = "uri" in d ? d.uri : d.targetUri;
      const r = "range" in d ? d.range : d.targetRange;
      return [path.basename(u.fsPath), r.start.line];
    });
    assert.deepStrictEqual(got, [
      ["bd.avl", 103],
      ["bd.avl", 109],
      ["bd.avl", 115],
    ]);
  });

  // T2470: Find All References on bd.avl's rudder lists bd.run's rudder
  // lines (T2469).
  test("bd.avl: a CONTROL name's references include bd.run's lines", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const run = await vscode.workspace.openTextDocument(vscode.Uri.file(path.join(folder.uri.fsPath, "bd.run")));
    const want = run
      .getText()
      .split(/\r?\n/)
      .map((l, k) => [l, k] as [string, number])
      .filter(([l]) => l.split("->")[0].trim() === "rudder" && l.includes("->"))
      .map(([, k]) => k);
    assert.ok(want.length >= 2, JSON.stringify(want));
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let inRun: number[] = [];
    while (inRun.length === 0 && Date.now() < end) {
      const refs =
        (await vscode.commands.executeCommand<vscode.Location[]>(
          "vscode.executeReferenceProvider",
          uri,
          new vscode.Position(103, 2),
        )) ?? [];
      inRun = refs.filter((l) => path.basename(l.uri.fsPath) === "bd.run").map((l) => l.range.start.line);
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(inRun, want);
  });

  // T2472: Rename Symbol on a copy of bd.avl and bd.run (T2471).
  test("renaming a control edits the .avl and .run copies", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-rename-"));
    for (const f of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const runUri = vscode.Uri.file(path.join(dir, "bd.run"));
    const run = await vscode.workspace.openTextDocument(runUri);
    await vscode.window.showTextDocument(run);
    const lines = run.getText().split(/\r?\n/);
    const row = lines.findIndex((l) => l.trimStart().startsWith("rudder "));
    const end = Date.now() + 20000;
    let edit: vscode.WorkspaceEdit | undefined;
    while (edit === undefined && Date.now() < end) {
      try {
        edit = await vscode.commands.executeCommand<vscode.WorkspaceEdit>(
          "vscode.executeDocumentRenameProvider",
          runUri,
          new vscode.Position(row, 3),
          "yaw_flap",
        );
      } catch {
        edit = undefined;
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(edit);
    const files = edit
      .entries()
      .map(([u, es]) => [path.basename(u.fsPath), es.length] as [string, number])
      .sort();
    assert.strictEqual(files.length, 2, JSON.stringify(files));
    assert.deepStrictEqual(files[0], ["bd.avl", 3]);
    assert.ok(await vscode.workspace.applyEdit(edit));
    const renamed = run.getText().split(/\r?\n/);
    assert.ok(renamed[row].trimStart().startsWith("yaw_flap "), renamed[row]);
    assert.strictEqual(renamed[row].indexOf("->"), lines[row].indexOf("->"));
    const avl = await vscode.workspace.openTextDocument(vscode.Uri.file(path.join(dir, "bd.avl")));
    assert.strictEqual(
      avl
        .getText()
        .split(/\r?\n/)
        .filter((l) => l.startsWith("yaw_flap ")).length,
      3,
    );
    await removeFolder(dir);
  });

  // T3074: the flap lines of the side file follow, from all three editors.
  test("T3074: renaming a control edits the flap line of the .polars file", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-rename-"));
    for (const f of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    fs.writeFileSync(path.join(dir, "bd.polars"), "flap elevator, 0 = a.csv\nflap rudder, 0 = a.csv\n");
    const uri = (f: string) => vscode.Uri.file(path.join(dir, f));
    let name = "rudder";
    for (const [k, f] of ["bd.polars", "bd.avl", "bd.run"].entries()) {
      const doc = await vscode.workspace.openTextDocument(uri(f));
      await vscode.window.showTextDocument(doc);
      const lines = doc.getText().split(/\r?\n/);
      const row = lines.findIndex((l) => l.trimStart().startsWith(f === "bd.polars" ? "flap rudder" : name));
      const at = new vscode.Position(row, lines[row].indexOf(name) + 1);
      const next = `yaw_${String(k)}`;
      const end = Date.now() + 20000;
      let edit: vscode.WorkspaceEdit | undefined;
      // The server knows an editor's text a moment after the editor opened.
      while (edit === undefined && Date.now() < end) {
        try {
          edit = await vscode.commands.executeCommand<vscode.WorkspaceEdit>(
            "vscode.executeDocumentRenameProvider",
            uri(f),
            at,
            next,
          );
        } catch {
          await new Promise((r) => setTimeout(r, 100));
        }
      }
      assert.ok(edit, f);
      const files = edit.entries().map(([u]) => path.basename(u.fsPath));
      assert.deepStrictEqual(files.sort(), ["bd.avl", "bd.polars", "bd.run"], f);
      assert.ok(await vscode.workspace.applyEdit(edit), f);
      const side = await vscode.workspace.openTextDocument(uri("bd.polars"));
      assert.strictEqual(
        side.getText().replace(/\r\n/g, "\n"),
        `flap elevator, 0 = a.csv\nflap ${next}, 0 = a.csv\n`,
        f,
      );
      name = next;
    }
    await removeFolder(dir);
  });

  // T2480: Find All References from bd.run's rudder line (T2479).
  test("bd.run: a control name's references list bd.avl and bd.run lines", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const rows = doc
      .getText()
      .split(/\r?\n/)
      .map((l, k) => [l, k] as [string, number])
      .filter(([l]) => l.includes("->") && l.split("->")[0].trim() === "rudder")
      .map(([, k]) => k);
    const end = Date.now() + 20000;
    let refs: vscode.Location[] = [];
    while (refs.length === 0 && Date.now() < end) {
      refs =
        (await vscode.commands.executeCommand<vscode.Location[]>(
          "vscode.executeReferenceProvider",
          uri,
          new vscode.Position(rows[0], 3),
        )) ?? [];
      await new Promise((r) => setTimeout(r, 100));
    }
    const got = refs.map((l) => `${path.basename(l.uri.fsPath)} ${l.range.start.line}`);
    assert.deepStrictEqual(got, ["bd.avl 103", "bd.avl 109", "bd.avl 115", ...rows.map((k) => `bd.run ${k}`)]);
  });

  // T2484: highlights on bd.run's rudder (T2481) and bd.avl's rudder (T2483).
  test("rudder highlights in bd.run and bd.avl", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const highlights = async (uri: vscode.Uri, pos: vscode.Position) => {
      const end = Date.now() + 20000;
      let hs: vscode.DocumentHighlight[] = [];
      while (hs.length === 0 && Date.now() < end) {
        hs =
          (await vscode.commands.executeCommand<vscode.DocumentHighlight[]>(
            "vscode.executeDocumentHighlights",
            uri,
            pos,
          )) ?? [];
        await new Promise((r) => setTimeout(r, 100));
      }
      return hs.map((h) => [h.range.start.line, h.kind] as [number, vscode.DocumentHighlightKind | undefined]);
    };
    const runUri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.run"));
    const run = await vscode.workspace.openTextDocument(runUri);
    await vscode.window.showTextDocument(run);
    const rows = run
      .getText()
      .split(/\r?\n/)
      .map((l, k) => [l, k] as [string, number])
      .filter(([l]) => l.includes("->") && l.split("->")[0].trim() === "rudder")
      .map(([, k]) => k);
    assert.deepStrictEqual(
      await highlights(runUri, new vscode.Position(rows[0], 3)),
      rows.map((k) => [k, vscode.DocumentHighlightKind.Write]),
    );
    const avlUri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(avlUri));
    assert.deepStrictEqual(await highlights(avlUri, new vscode.Position(103, 2)), [
      [103, vscode.DocumentHighlightKind.Text],
      [109, vscode.DocumentHighlightKind.Text],
      [115, vscode.DocumentHighlightKind.Text],
    ]);
  });

  // T2490: Rename Symbol on a run case title of a copy of bd.run (T2489).
  test("renaming a run case title on a bd.run copy", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-title-"));
    for (const f of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.includes("Run case  1:"));
    const col = doc.lineAt(row).text.indexOf("0 deg") + 2;
    const before = doc.lineAt(row).text.length;
    const end = Date.now() + 20000;
    let edit: vscode.WorkspaceEdit | undefined;
    while (edit === undefined && Date.now() < end) {
      try {
        edit = await vscode.commands.executeCommand<vscode.WorkspaceEdit>(
          "vscode.executeDocumentRenameProvider",
          uri,
          new vscode.Position(row, col),
          "cruise",
        );
      } catch {
        edit = undefined;
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(edit);
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.strictEqual(doc.lineAt(row).text.trimEnd(), " Run case  1:  cruise");
    assert.strictEqual(doc.lineAt(row).text.length, before);
    await removeFolder(dir);
  });

  // T2493: the copy-case action on a copy of bd.run (T2491).
  test("copying run case 1 of a bd.run copy adds case 8", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-copy-case-"));
    for (const f of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.includes("Run case  1:"));
    const end = Date.now() + 20000;
    let copy: vscode.CodeAction | undefined;
    while (copy === undefined && Date.now() < end) {
      const actions =
        (await vscode.commands.executeCommand<vscode.CodeAction[]>(
          "vscode.executeCodeActionProvider",
          uri,
          new vscode.Range(row, 3, row, 3),
        )) ?? [];
      copy = actions.find((a) => a.title === "Copy run case 1 to a new run case 8");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(copy);
    assert.ok(copy.edit);
    assert.ok(await vscode.workspace.applyEdit(copy.edit));
    const headers = doc
      .getText()
      .split(/\r?\n/)
      .filter((l) => l.trimStart().startsWith("Run case"));
    assert.strictEqual(headers.length, 8);
    assert.ok(headers[7].startsWith(" Run case  8:  0 deg. bank"), headers[7]);
    await removeFolder(dir);
  });

  // T2496: the remove-case action on a copy of bd.run (T2494).
  test("removing run case 3 of a bd.run copy leaves cases 1 to 6", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-remove-case-"));
    for (const f of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const lines = doc.getText().split(/\r?\n/);
    const row = lines.findIndex((l) => l.includes("Run case  3:"));
    const fourth = lines.find((l) => l.includes("Run case  4:"));
    assert.ok(fourth);
    const end = Date.now() + 20000;
    let remove: vscode.CodeAction | undefined;
    while (remove === undefined && Date.now() < end) {
      const actions =
        (await vscode.commands.executeCommand<vscode.CodeAction[]>(
          "vscode.executeCodeActionProvider",
          uri,
          new vscode.Range(row, 3, row, 3),
        )) ?? [];
      remove = actions.find((a) => a.title === "Remove run case 3 (later cases move up one)");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(remove);
    assert.ok(remove.edit);
    assert.ok(await vscode.workspace.applyEdit(remove.edit));
    const headers = doc
      .getText()
      .split(/\r?\n/)
      .filter((l) => l.trimStart().startsWith("Run case"));
    assert.deepStrictEqual(
      headers.map((h) => h.slice(0, h.indexOf(":"))),
      [1, 2, 3, 4, 5, 6].map((n) => ` Run case  ${n}`),
    );
    // The old case 4 is now case 3, with its own title.
    assert.strictEqual(headers[2], fourth.replace("Run case  4:", "Run case  3:"));
    await removeFolder(dir);
  });

  // T2498: the move-case action on a copy of bd.run (T2497).
  test("moving run case 2 of a bd.run copy down", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-move-case-"));
    for (const f of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const titles = () =>
      doc
        .getText()
        .split(/\r?\n/)
        .filter((l) => l.trimStart().startsWith("Run case"))
        .map((l) => l.slice(l.indexOf(":") + 1).trim());
    const before = titles();
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.includes("Run case  2:"));
    const end = Date.now() + 20000;
    let move: vscode.CodeAction | undefined;
    while (move === undefined && Date.now() < end) {
      const actions =
        (await vscode.commands.executeCommand<vscode.CodeAction[]>(
          "vscode.executeCodeActionProvider",
          uri,
          new vscode.Range(row, 3, row, 3),
        )) ?? [];
      move = actions.find((a) => a.title === "Move run case 2 down");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(move);
    assert.ok(move.edit);
    assert.ok(await vscode.workspace.applyEdit(move.edit));
    const after = titles();
    assert.deepStrictEqual(after, [before[0], before[2], before[1], ...before.slice(3)]);
    await removeFolder(dir);
  });

  // T2501: the reset-constraint action on a copy of bd.run (T2499).
  test("resetting bd.run's alpha line to AVL's default", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-reset-"));
    for (const f of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.trimStart().startsWith("alpha "));
    const before = doc.lineAt(row).text;
    const end = Date.now() + 20000;
    let reset: vscode.CodeAction | undefined;
    while (reset === undefined && Date.now() < end) {
      const actions =
        (await vscode.commands.executeCommand<vscode.CodeAction[]>(
          "vscode.executeCodeActionProvider",
          uri,
          new vscode.Range(row, 3, row, 3),
        )) ?? [];
      reset = actions.find((a) => a.title === "Reset to AVL's default: alpha -> alpha = 0");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(reset);
    assert.ok(reset.edit);
    assert.ok(await vscode.workspace.applyEdit(reset.edit));
    const after = doc.lineAt(row).text;
    assert.deepStrictEqual(after.trim().split(/\s+/), ["alpha", "->", "alpha", "=", "0.00000"]);
    assert.strictEqual(after.indexOf("="), before.indexOf("="));
    await removeFolder(dir);
  });

  // T2506: the parameter reset action on a copy of bd.run (T2504).
  test("setting bd.run's alpha back to AVL's starting value", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-param-reset-"));
    for (const f of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => !l.includes("->") && l.trimStart().startsWith("alpha "));
    const before = doc.lineAt(row).text;
    const end = Date.now() + 20000;
    let reset: vscode.CodeAction | undefined;
    while (reset === undefined && Date.now() < end) {
      const actions =
        (await vscode.commands.executeCommand<vscode.CodeAction[]>(
          "vscode.executeCodeActionProvider",
          uri,
          new vscode.Range(row, 3, row, 3),
        )) ?? [];
      reset = actions.find((a) => a.title === "Set alpha to AVL's starting value 0.00000 (0)");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(reset);
    assert.ok(reset.edit);
    assert.ok(await vscode.workspace.applyEdit(reset.edit));
    assert.strictEqual(doc.lineAt(row).text, before.replace("2.68832", "0.00000"));
    await removeFolder(dir);
  });

  // T2510: the missing-unit quick fix on a copy of bd.run (T2509).
  test("writing bd.run's missing X_cg unit", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-unit-fix-"));
    for (const f of ["bd.avl", "bd.run", "bd.mass"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.trimStart().startsWith("X_cg "));
    const end = Date.now() + 20000;
    let fix: vscode.CodeAction | undefined;
    while (fix === undefined && Date.now() < end) {
      const actions =
        (await vscode.commands.executeCommand<vscode.CodeAction[]>(
          "vscode.executeCodeActionProvider",
          uri,
          new vscode.Range(row, 3, row, 3),
        )) ?? [];
      fix = actions.find((a) => a.title === "Write the unit Lunit as AVL 3.52 does");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(fix);
    assert.ok(fix.edit);
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
    assert.strictEqual(doc.lineAt(row).text, " X_cg      =   3.40000     Lunit".padEnd(59));
    await removeFolder(dir);
  });

  // T2515: "Write all missing units" on a copy of bd.run (T2511).
  test("writing all of bd.run's missing units", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-all-units-"));
    for (const f of ["bd.avl", "bd.run", "bd.mass"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const lines = doc.getText().split(/\r?\n/);
    const cases = lines.filter((l) => l.trimStart().startsWith("Run case")).length;
    const end = Date.now() + 20000;
    let action: vscode.CodeAction | undefined;
    while (action === undefined && Date.now() < end) {
      const actions =
        (await vscode.commands.executeCommand<vscode.CodeAction[]>(
          "vscode.executeCodeActionProvider",
          uri,
          new vscode.Range(0, 0, 0, 0),
          vscode.CodeActionKind.Source.value,
        )) ?? [];
      action = actions.find((a) => a.title.startsWith("Write all missing units"));
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(action);
    assert.strictEqual(action.title, `Write all missing units as AVL 3.52 does (${3 * cases} lines)`);
    assert.ok(action.edit);
    assert.ok(await vscode.workspace.applyEdit(action.edit));
    const after = doc.getText().split(/\r?\n/);
    const cg = after.filter((l) => /^ [XYZ]_cg /.test(l));
    assert.strictEqual(cg.length, 3 * cases);
    for (const l of cg) {
      assert.strictEqual(l.slice(27).trimEnd(), "Lunit", l);
    }
    await removeFolder(dir);
  });

  // T2527: the parameter hover's SI value on plane.run (T2525).
  test("plane.run's velocity hover gives m/s", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "plane.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.trimStart().startsWith("velocity "));
    const end = Date.now() + 20000;
    let text = "";
    while (!text.includes("In SI units") && Date.now() < end) {
      text = await hoverText(uri, new vscode.Position(row, 3));
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(text.includes("In SI units: 19.6717 m/s."), text);
  });

  // T2530: the SI-value hints on plane.run (T2528).
  test("plane.run's velocity line ends with its m/s hint", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "plane.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.trimStart().startsWith("velocity "));
    const end = Date.now() + 20000;
    let labels: string[] = [];
    while (!labels.includes("= 19.6717 m/s") && Date.now() < end) {
      const hints =
        (await vscode.commands.executeCommand<vscode.InlayHint[]>(
          "vscode.executeInlayHintProvider",
          uri,
          new vscode.Range(row, 0, row + 1, 0),
        )) ?? [];
      labels = hints.map((h) => (typeof h.label === "string" ? h.label : ""));
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.deepStrictEqual(labels, ["= 19.6717 m/s"]);
  });

  // T2541: the unit rewrite quick fix on a copy of bd.run (T2539).
  test("rewriting bd.run's density unit to AVL's", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-unit-rewrite-"));
    for (const f of ["bd.avl", "bd.mass"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const run = fs.readFileSync(path.join(folder.uri.fsPath, "bd.run"), "utf8").replace("kg/m^3   ", "slug/ft^3");
    fs.writeFileSync(path.join(dir, "bd.run"), run);
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.includes("slug/ft^3"));
    const end = Date.now() + 20000;
    let fix: vscode.CodeAction | undefined;
    while (fix === undefined && Date.now() < end) {
      const actions =
        (await vscode.commands.executeCommand<vscode.CodeAction[]>(
          "vscode.executeCodeActionProvider",
          uri,
          new vscode.Range(row, 3, row, 3),
        )) ?? [];
      fix = actions.find((a) => a.title === "Write the unit kg/m^3 in place of slug/ft^3, as AVL 3.52 does");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(fix);
    assert.ok(fix.edit);
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
    assert.ok(doc.lineAt(row).text.startsWith(" density   =   1.22500     kg/m^3"), doc.lineAt(row).text);
    await removeFolder(dir);
  });

  // T2546: supergee.run's X_cg names m where AVL writes Lunit (T2544).
  test("supergee.run's X_cg unit is marked with a fix", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "supergee.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.trimStart().startsWith("X_cg "));
    const end = Date.now() + 20000;
    let mark: vscode.Diagnostic | undefined;
    while (mark === undefined && Date.now() < end) {
      mark = vscode.languages
        .getDiagnostics(uri)
        .find((d) => d.severity === vscode.DiagnosticSeverity.Information && d.range.start.line === row);
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.ok(mark);
    assert.strictEqual(mark.message, "X_cg is in Lunit with the .mass file beside it; the line says m");
    const actions =
      (await vscode.commands.executeCommand<vscode.CodeAction[]>(
        "vscode.executeCodeActionProvider",
        uri,
        new vscode.Range(row, 3, row, 3),
      )) ?? [];
    assert.ok(actions.some((a) => a.title === "Write the unit Lunit in place of m, as AVL 3.52 does"));
  });

  // T3320: a run case without its X_cg line is marked (T3319), and the fix
  // on the mark writes the .avl file's place; then the mark goes.
  test("a left out X_cg is marked and filled in", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-left-out-"));
    fs.copyFileSync(path.join(folder.uri.fsPath, "bd.avl"), path.join(dir, "bd.avl"));
    const run = fs.readFileSync(path.join(folder.uri.fsPath, "bd.run"), "utf8");
    fs.writeFileSync(path.join(dir, "bd.run"), run.replace(/^ X_cg .*\r?\n/m, ""));
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const marks = async (wanted: number): Promise<vscode.Diagnostic[]> => {
      const end = Date.now() + 20000;
      let found: vscode.Diagnostic[] = [];
      do {
        await new Promise((r) => setTimeout(r, 100));
        found = vscode.languages.getDiagnostics(uri).filter((d) => d.message.includes("has no"));
      } while (found.length !== wanted && Date.now() < end);
      return found;
    };
    const [mark] = await marks(1);
    assert.strictEqual(mark?.message, "run case 1 has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 3.4");
    const actions =
      (await vscode.commands.executeCommand<vscode.CodeAction[]>(
        "vscode.executeCodeActionProvider",
        uri,
        mark.range,
      )) ?? [];
    const fix = actions.find((a) => a.title === "Add X_cg = 3.4 from the .avl file");
    assert.ok(fix?.edit, actions.map((a) => a.title).join("\n"));
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
    assert.ok(doc.getText().includes(" X_cg      =           3.4 Lunit"));
    assert.deepStrictEqual(await marks(0), []);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
  });

  // T3572: the constraint lines that a case lacks.
  test("a case that nothing can trim gets a fix with the lines it lacks", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-add-lines-"));
    fs.copyFileSync(path.join(folder.uri.fsPath, "bd.avl"), path.join(dir, "bd.avl"));
    const run = fs.readFileSync(path.join(folder.uri.fsPath, "bd.run"), "utf8");
    const cut = run.replace(/^ alpha +-> .*\r?\n/m, "").replace(/^ qc\/2V +-> .*\r?\n/m, "");
    fs.writeFileSync(path.join(dir, "bd.run"), cut);
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const marks = async (wanted: number): Promise<vscode.Diagnostic[]> => {
      const end = Date.now() + 20000;
      let found: vscode.Diagnostic[] = [];
      do {
        await new Promise((r) => setTimeout(r, 100));
        found = vscode.languages.getDiagnostics(uri).filter((d) => d.message.includes("can't be trimmed"));
      } while (found.length !== wanted && Date.now() < end);
      return found;
    };
    const [mark] = await marks(1);
    assert.strictEqual(
      mark?.message,
      "run case 1 can't be trimmed: add `alpha -> alpha = 0`, `qc/2V -> qc/2V = 0` to the run case",
    );
    const actions =
      (await vscode.commands.executeCommand<vscode.CodeAction[]>(
        "vscode.executeCodeActionProvider",
        uri,
        mark.range,
      )) ?? [];
    const fix = actions.find((a) => a.title === "Add alpha = 0 and qc/2V = 0");
    assert.ok(fix?.edit, actions.map((a) => a.title).join("\n"));
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
    const names = doc
      .getText()
      .split(/\r?\n/)
      .filter((l) => l.includes("->"))
      .slice(0, 5)
      .map((l) => l.split("->")[0].trim());
    assert.deepStrictEqual(names, ["alpha", "beta", "pb/2V", "qc/2V", "rb/2V"]);
    assert.deepStrictEqual(await marks(0), []);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
  });

  // T2550: vanilla.run holds NUL bytes where AVL writes the unit (T2548).
  test("vanilla.run's unprintable units get a hint and a fix", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-nul-unit-"));
    for (const f of ["vanilla.avl", "vanilla.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "vanilla.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const lines = doc.getText().split(/\r?\n/);
    const row = lines.findIndex((l) => l.startsWith(" alpha     ="));
    assert.strictEqual(lines[row], ` alpha     =   8.24035     ${"\0".repeat(32)}`);
    const range = new vscode.Range(row, 0, row + 1, 0);
    const hints = async () =>
      ((await vscode.commands.executeCommand<vscode.InlayHint[]>("vscode.executeInlayHintProvider", uri, range)) ?? [])
        .filter((h) => h.position.line === row)
        .map((h) => `${h.position.character} ${typeof h.label === "string" ? h.label : ""}`);
    const end = Date.now() + 20000;
    let got = await hints();
    while (got.length === 0 && Date.now() < end) {
      await new Promise((r) => setTimeout(r, 100));
      got = await hints();
    }
    // Right after the value.
    assert.deepStrictEqual(got, [`${" alpha     =   8.24035".length} deg`]);
    const actions =
      (await vscode.commands.executeCommand<vscode.CodeAction[]>(
        "vscode.executeCodeActionProvider",
        uri,
        new vscode.Range(row, 3, row, 3),
      )) ?? [];
    const fix = actions.find((a) => a.title === "Write the unit deg as AVL 3.52 does");
    assert.ok(fix, actions.map((a) => a.title).join("\n"));
    assert.ok(fix.edit);
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
    assert.strictEqual(doc.lineAt(row).text.trimEnd(), " alpha     =   8.24035     deg");
    // The other lines keep their bytes, and the hint is gone.
    assert.deepStrictEqual(
      doc
        .getText()
        .split(/\r?\n/)
        .filter((_, i) => i !== row),
      lines.filter((_, i) => i !== row),
    );
    const gone = Date.now() + 20000;
    got = await hints();
    while (got.length > 0 && Date.now() < gone) {
      await new Promise((r) => setTimeout(r, 100));
      got = await hints();
    }
    assert.deepStrictEqual(got, []);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
  });

  // T2507: AVL's starting values, by the setting.
  test("volar.startValueHints shows and hides the starting values", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const row = doc
      .getText()
      .split(/\r?\n/)
      .findIndex((l) => l.startsWith(" velocity  ="));
    const starts = async () =>
      (
        (await vscode.commands.executeCommand<vscode.InlayHint[]>(
          "vscode.executeInlayHintProvider",
          uri,
          new vscode.Range(row, 0, row + 1, 0),
        )) ?? []
      ).filter((h) => h.label === "start 0").length;
    const reach = async (n: number) => {
      const end = Date.now() + 20000;
      while ((await starts()) !== n) {
        assert.ok(Date.now() < end, `not ${n}`);
        await new Promise((r) => setTimeout(r, 100));
      }
    };
    await reach(0);
    const settings = vscode.workspace.getConfiguration("volar");
    await settings.update("startValueHints", true, vscode.ConfigurationTarget.Global);
    try {
      await reach(1);
    } finally {
      await settings.update("startValueHints", undefined, vscode.ConfigurationTarget.Global);
    }
    await reach(0);
  });
});
