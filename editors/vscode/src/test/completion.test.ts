// T516: keyword completion from volar-lsp in a real VS Code.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { removeFolder } from "./folders";

suite("completion", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
  });

  test("SECTION is offered after a surface, with its data line as a snippet", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const doc = await vscode.workspace.openTextDocument({
      language: "avl",
      content: "Plane\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n8 1.0\nSE\n",
    });
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let section: vscode.CompletionItem | undefined;
    while (section === undefined && Date.now() < end) {
      const list = await vscode.commands.executeCommand<vscode.CompletionList>(
        "vscode.executeCompletionItemProvider",
        doc.uri,
        new vscode.Position(8, 2),
      );
      section = list?.items.find((i) => (typeof i.label === "string" ? i.label : i.label.label) === "SECTION");
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(section, "SECTION was not offered");
    const insert = section.insertText;
    assert.ok(insert instanceof vscode.SnippetString);
    assert.strictEqual(insert.value, "SECTION\n${1:Xle}  ${2:Yle}  ${3:Zle}  ${4:Chord}  ${5:Ainc}");
  });

  // T2281: a sweep file's parameter path (T2280).
  test("a sweep parameter's path offers alpha with what it sets", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-path-"));
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(uri.fsPath, '[sweep]\nmodel = "none.avl"\n\n[[parameter]]\npath = "al"\nvalues = [0]\n');
    const doc = await vscode.workspace.openTextDocument(uri);
    assert.strictEqual(doc.languageId, "volar-sweep");
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let alpha: vscode.CompletionItem | undefined;
    while (alpha === undefined && Date.now() < end) {
      const list = await vscode.commands.executeCommand<vscode.CompletionList>(
        "vscode.executeCompletionItemProvider",
        doc.uri,
        new vscode.Position(4, 10),
      );
      alpha = list?.items.find((i) => (typeof i.label === "string" ? i.label : i.label.label) === "alpha");
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(alpha, "alpha was not offered");
    assert.strictEqual(alpha.detail, "the angle of attack, in degrees");
    await removeFolder(dir);
  });

  // T2317: a sweep file's model name offers the .avl files beside it (T2302).
  test("a sweep file's model name offers the .avl files beside it", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-files-"));
    for (const f of ["b.avl", "a.avl", "a.mass"]) {
      fs.writeFileSync(path.join(dir, f), "x\n");
    }
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(uri.fsPath, '[sweep]\nmodel = ""\n\n[[parameter]]\npath = "alpha"\nvalues = [0]\n');
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let labels: string[] = [];
    while (labels.length === 0 && Date.now() < end) {
      const list = await vscode.commands.executeCommand<vscode.CompletionList>(
        "vscode.executeCompletionItemProvider",
        doc.uri,
        new vscode.Position(1, 9),
      );
      labels = (list?.items ?? [])
        .filter((i) => i.kind === vscode.CompletionItemKind.File)
        .map((i) => (typeof i.label === "string" ? i.label : i.label.label));
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(labels, ["a.avl", "b.avl"]);
    await removeFolder(dir);
  });

  // T2612: an accepted path takes the place of the whole value, spaces and
  // dots included, and not of the word before the cursor.
  /** Accepts the first suggestion at `|` in `file` of a new folder with `others`, and gives the text then. */
  const accepted = async (file: string, marked: string, others: Record<string, string>): Promise<string> => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-accept-"));
    for (const [name, text] of Object.entries(others)) {
      fs.writeFileSync(path.join(dir, name), text);
    }
    const uri = vscode.Uri.file(path.join(dir, file));
    fs.writeFileSync(uri.fsPath, marked.replace("|", ""));
    const doc = await vscode.workspace.openTextDocument(uri);
    const editor = await vscode.window.showTextDocument(doc);
    const above = marked.slice(0, marked.indexOf("|")).split("\n");
    const cursor = new vscode.Position(above.length - 1, above[above.length - 1].length);
    editor.selection = new vscode.Selection(cursor, cursor);
    // The language server may still be starting: until the list is there, accepting does nothing.
    const end = Date.now() + 20000;
    const before = doc.getText();
    while (doc.getText() === before && Date.now() < end) {
      await vscode.commands.executeCommand("editor.action.triggerSuggest");
      await new Promise((r) => setTimeout(r, 500));
      await vscode.commands.executeCommand("acceptSelectedSuggestion");
    }
    const text = doc.getText().replace(/\r\n/g, "\n");
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
    return text;
  };

  test("accepting a sweep path replaces what is between the quotes", async () => {
    const plane =
      "Plane\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nOuter Wing\n4 1.0 6 1.0\n" +
      "SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\nSURFACE\nStab\n4 1.0 6 1.0\nSECTION\n4 0 0 1 0\nSECTION\n4 1 0 1 0\n";
    const sweep = '[sweep]\nmodel = "p.avl"\n\n[[parameter]]\npath = "@"\nvalues = [1]\n';
    const text = await accepted("t.sweep.toml", sweep.replace("@", "Outer Wing.section2.ch|"), { "p.avl": plane });
    assert.strictEqual(text, sweep.replace("@", "Outer Wing.section2.chord"));
  });

  // T2945: and so does an airfoil file's name.
  test("accepting an airfoil file replaces the whole name", async () => {
    const plane = "Plane\n0\n0 0 0\n1 1 1\n0 0 0\nSURFACE\nWing\n4 1.0\nSECTION\n0 0 0 1 0\nAFILE\n  @ ! mine\n";
    const text = await accepted("p.avl", plane.replace("@", "sd 70.d|"), { "sd 70.dat": "x\n" });
    assert.strictEqual(text, plane.replace("@", "sd 70.dat"));
  });

  // T2298: a sweep file's outline (T2297).
  test("a sweep file's outline lists its tables by path", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-outline-"));
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(
      uri.fsPath,
      '[sweep]\nmodel = "none.avl"\n\n[[parameter]]\npath = "alpha"\nvalues = [0]\n\n[output]\ncsv = "o.csv"\n',
    );
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    const end = Date.now() + 20000;
    let names: string[] = [];
    while (names.length === 0 && Date.now() < end) {
      const symbols = await vscode.commands.executeCommand<vscode.DocumentSymbol[]>(
        "vscode.executeDocumentSymbolProvider",
        uri,
      );
      names = (symbols ?? []).map((s) => s.name);
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(names, ["[sweep]", "alpha", "[output]"]);
    await removeFolder(dir);
  });
});
