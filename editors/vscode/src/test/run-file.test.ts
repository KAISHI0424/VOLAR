// T2554: the run-case commands from a `.run` file: they act on the `.avl`
// file of the same name, open or not, and Run Case runs the case the cursor
// is in. Runs after results.test.ts, whose toolbar checks want no All cases table.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { COMMANDS } from "../commands/messages";
import type { VolarApi } from "../extension";
import { nulRuns } from "../nul-bytes";

suite("run cases from a .run file", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  test("T2840: vanilla.run's NUL bytes are hidden, also after an edit", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a);
    const folder = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "";
    const runs = async (name: string) => {
      const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(path.join(folder, name)));
      const editor = await vscode.window.showTextDocument(doc);
      for (let k = 0; k < 40 && a.nuls(doc.uri) !== nulRuns(doc.getText()).length; k++) {
        await new Promise((r) => setTimeout(r, 50));
      }
      return { editor, n: a.nuls(doc.uri) };
    };
    assert.strictEqual((await runs("bd.run")).n, 0);
    const { editor, n } = await runs("vanilla.run");
    assert.strictEqual(n, nulRuns(editor.document.getText()).length);
    assert.ok(n > 100, String(n));
    // Without the first line that has some, one run fewer is hidden.
    const line = editor.document.lineAt(nulRuns(editor.document.getText())[0].line);
    await editor.edit((e) => e.delete(line.rangeIncludingLineBreak));
    assert.strictEqual((await runs("vanilla.run")).n, n - 1);
    await vscode.commands.executeCommand("workbench.action.files.revert");
  });

  test("T3194: a Latin-1 model gets a note, whose button shows its letters and keeps its bytes", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a);
    const accents = path.resolve(__dirname, "..", "..", "..", "..", "tests", "data", "accents");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-latin1-"));
    try {
      const open = async (encoding: string, name: string) => {
        const file = path.join(dir, `${encoding}-${name}`);
        fs.copyFileSync(path.join(accents, encoding, name), file);
        const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(file));
        await vscode.window.showTextDocument(doc);
        return { file, doc };
      };
      // The others are looked at before the Latin-1 model, which is waited for.
      const others = [await open("utf8", "plane.avl"), await open("latin1", "plane.mass")];
      const { file, doc } = await open("latin1", "plane.avl");
      for (let k = 0; k < 100 && !a.latin1.noted(doc.uri); k++) {
        await new Promise((r) => setTimeout(r, 50));
      }
      assert.ok(a.latin1.noted(doc.uri), "the note came");
      for (const o of others) {
        assert.ok(!a.latin1.noted(o.doc.uri), o.file);
      }
      assert.ok(!doc.getText().includes("H\u00f6henleitwerk"));

      // With changes in the editor the file stays as it is shown.
      const editor = await vscode.window.showTextDocument(doc);
      await editor.edit((e) => e.insert(new vscode.Position(0, 0), "x"));
      assert.strictEqual(await a.latin1.reopen(doc), false);
      await vscode.commands.executeCommand("workbench.action.files.revert");

      assert.strictEqual(await a.latin1.reopen(doc), true);
      assert.ok(doc.getText().includes("H\u00f6henleitwerk"), doc.getText().slice(0, 200));
      const was = fs.readFileSync(file);
      const again = await vscode.window.showTextDocument(doc);
      await again.edit((e) => e.insert(new vscode.Position(0, 0), "\u00c4"));
      assert.ok(await doc.save());
      assert.deepStrictEqual(fs.readFileSync(file), Buffer.concat([Buffer.from([0xc4]), was]));
    } finally {
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  });

  test("bd.run: the cursor's case, and Run All Cases", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.client, "the server is running");
    const folder = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "";
    // By the palette (no argument) and by the title bar's button (the .run file's URI).
    const runUri = vscode.Uri.file(path.join(folder, "bd.run"));
    const doc = await vscode.workspace.openTextDocument(runUri);
    const editor = await vscode.window.showTextDocument(doc, vscode.ViewColumn.One);
    const header = (n: number) =>
      doc
        .getText()
        .split(/\r?\n/)
        .findIndex((l) => new RegExp(`Run case\\s+${n}:`).test(l));
    for (const [n, args] of [
      [2, []],
      [4, [runUri]],
    ] as const) {
      const at = new vscode.Position(header(n) + 3, 0);
      editor.selection = new vscode.Selection(at, at);
      const from = await vscode.commands.executeCommand<{ schema: number } | null>(COMMANDS.runCase, ...args);
      assert.strictEqual(from?.schema, 1, `case ${n}`);
      assert.strictEqual(a.results?.last?.case, n);
      assert.match(a.results?.last?.uri ?? "", /\/bd\.avl$/);
      await vscode.window.showTextDocument(doc, vscode.ViewColumn.One);
    }
    // Run All Cases from the .run file: every case of bd.avl, which no editor shows.
    const summary = await vscode.commands.executeCommand<string | undefined>(COMMANDS.runAllCases);
    assert.match(summary ?? "", /^VOLAR: 7 cases run/);
    assert.ok(!vscode.window.visibleTextEditors.some((e) => e.document.uri.path.endsWith("/bd.avl")));
  });
});
