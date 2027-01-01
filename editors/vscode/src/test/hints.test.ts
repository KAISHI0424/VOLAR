// T508: column hints (inlay hints) from volar-lsp in a real VS Code.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { removeFolder } from "./folders";

function label(h: vscode.InlayHint): string {
  return typeof h.label === "string" ? h.label : h.label.map((p) => p.value).join("");
}

suite("column hints", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
  });

  test("vanilla.avl: header and SECTION numbers are named", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "vanilla.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const range = new vscode.Range(0, 0, 26, 0);
    const end = Date.now() + 20000;
    let got: string[] = [];
    for (;;) {
      const hs = await vscode.commands.executeCommand<vscode.InlayHint[]>(
        "vscode.executeInlayHintProvider",
        uri,
        range,
      );
      got = (hs ?? []).map((h) => `${h.position.line}:${h.position.character} ${label(h)}`);
      if (got.length > 0 || Date.now() > end) {
        break;
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(got, [
      "2:1 Mach:",
      "4:1 iYsym:",
      "4:9 iZsym:",
      "4:17 Zsym:",
      "6:1 Sref:",
      "6:9 Cref:",
      "6:17 Bref:",
      "8:0 Xref:",
      "8:9 Yref:",
      "8:17 Zref:",
      "15:0 Nchord:",
      "15:13 Cspace:",
      "15:23 Nspan:",
      "15:34 Sspace:",
      "18:0 Ydupl:",
      "21:0 dAinc:",
      "25:0 Xle:",
      "25:8 Yle:",
      "25:15 Zle:",
      "25:23 Chord:",
      "25:31 Ainc:",
      "25:37 Nspan:",
      "25:48 Sspace:",
    ]);
  });

  // T2326: a sweep file's point and value counts (T2324).
  test("a sweep file counts its points and values", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-count-hints-"));
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(
      uri.fsPath,
      '[sweep]\nmodel = "none.avl"\n\n[[parameter]]\npath = "alpha"\nvalues = [0, 2, 4]\n\n[[parameter]]\npath = "beta"\nvalues = [0, 5]\n',
    );
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const end = Date.now() + 20000;
    let got: string[] = [];
    for (;;) {
      const hs = await vscode.commands.executeCommand<vscode.InlayHint[]>(
        "vscode.executeInlayHintProvider",
        uri,
        new vscode.Range(0, 0, 10, 0),
      );
      got = (hs ?? []).map((h) => `${h.position.line}:${h.position.character} ${label(h)}`);
      if (got.length > 0 || Date.now() > end) {
        break;
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(got, ["0:7 6 points", "3:13 3 values", "7:13 2 values"]);
    await removeFolder(dir);
  });
  // T2375: the `case = N` line shows the run case's title (T2374).
  test("a sweep file's case line shows the run case title", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const data = path.resolve(__dirname, "..", "..", "..", "..", "tests", "data", "sweepfile");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-case-hint-"));
    for (const f of ["sub.avl", "sub.dat", "sub.run"]) {
      fs.copyFileSync(path.join(data, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(
      uri.fsPath,
      '[sweep]\nmodel = "sub.avl"\ncase = 2\n\n[[parameter]]\npath = "rudder"\nvalues = [0, 3]\n',
    );
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const end = Date.now() + 20000;
    let got: string[] = [];
    for (;;) {
      const hs = await vscode.commands.executeCommand<vscode.InlayHint[]>(
        "vscode.executeInlayHintProvider",
        uri,
        new vscode.Range(0, 0, 10, 0),
      );
      got = (hs ?? []).filter((h) => h.position.line === 2).map((h) => `${h.position.character} ${label(h)}`);
      if (got.length > 0 || Date.now() > end) {
        break;
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(got, ["8 trimmed"]);
    // Windows may still hold a file of the folder for a moment: retry.
    await removeFolder(dir);
  });
  // T2385: a sweep file outside the workspace: its run file changed on
  // disk updates the case hint (T2383, T2384).
  test("a sweep file's case hint follows its run file on disk", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const data = path.resolve(__dirname, "..", "..", "..", "..", "tests", "data", "sweepfile");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-case-watch-"));
    for (const f of ["sub.avl", "sub.dat"]) {
      fs.copyFileSync(path.join(data, f), path.join(dir, f));
    }
    const run = fs.readFileSync(path.join(data, "sub.run"), "utf8");
    // Only run case 1 at first, so case 2 has no title.
    fs.writeFileSync(path.join(dir, "sub.run"), run.slice(0, run.indexOf("\n Run case  2") + 1));
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(
      uri.fsPath,
      '[sweep]\nmodel = "sub.avl"\ncase = 2\n\n[[parameter]]\npath = "rudder"\nvalues = [0, 3]\n',
    );
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const lines = async () => {
      const hs = await vscode.commands.executeCommand<vscode.InlayHint[]>(
        "vscode.executeInlayHintProvider",
        uri,
        new vscode.Range(0, 0, 10, 0),
      );
      return (hs ?? []).map((h) => `${h.position.line} ${label(h)}`);
    };
    // Wait for the model's hint, so the server has read the file.
    const ready = Date.now() + 20000;
    let got = await lines();
    while (!got.some((l) => l.startsWith("1 ")) && Date.now() < ready) {
      await new Promise((r) => setTimeout(r, 100));
      got = await lines();
    }
    assert.ok(!got.some((l) => l.startsWith("2 ")), got.join("\n"));
    // Give the folder watcher a moment, then change the run file.
    await new Promise((r) => setTimeout(r, 1000));
    fs.writeFileSync(path.join(dir, "sub.run"), run);
    const end = Date.now() + 20000;
    while (!got.includes("2 trimmed") && Date.now() < end) {
      await new Promise((r) => setTimeout(r, 200));
      got = await lines();
    }
    assert.ok(got.includes("2 trimmed"), got.join("\n"));
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
    await removeFolder(dir);
  });
  test("T3904: marks of files outside the workspace follow the files beside them", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const data = path.resolve(__dirname, "..", "..", "..", "..", "tests", "data");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-marks-outside-"));
    const at = (name: string) => path.join(dir, name);
    fs.copyFileSync(path.join(data, "sweepfile", "sub.avl"), at("sub.avl"));
    fs.copyFileSync(path.join(data, "flap-tables", "wing.avl"), at("wing.avl"));
    fs.writeFileSync(at("wing.polars"), "Wing, 1, up.csv\n");
    // Each open file, the file that its one mark names, and where that one comes from.
    for (const [open, missing, from] of [
      ["sub.avl", "sub.dat", path.join(data, "sweepfile", "sub.dat")],
      ["wing.polars", "up.csv", path.join(data, "flap-tables", "up.csv")],
    ]) {
      const uri = vscode.Uri.file(at(open));
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
      const marks = () =>
        vscode.languages
          .getDiagnostics(uri)
          .map((d) => d.message)
          .filter((m) => m.includes(missing));
      const until = async (marked: boolean, what: string, again?: () => void) => {
        const end = Date.now() + 20000;
        for (let k = 1; marks().length > 0 !== marked && Date.now() < end; k++) {
          await new Promise((r) => setTimeout(r, 100));
          if (k % 20 === 0) {
            again?.();
          }
        }
        assert.strictEqual(marks().length, marked ? 1 : 0, `${open}, ${what}: ${marks().join("; ")}`);
      };
      await until(true, "not there");
      // Written again when nothing was heard: a folder's watcher takes a moment to start.
      const write = () => fs.copyFileSync(from, at(missing));
      write();
      await until(false, "written", write);
      fs.rmSync(at(missing));
      await until(true, "deleted");
      await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
    }
    await removeFolder(dir);
  });
  test("T3232: a sweep file's marks follow a model in another folder", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    await ext.activate();
    const data = path.resolve(__dirname, "..", "..", "..", "..", "tests", "data", "sweepfile");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-marks-beside-"));
    for (const folder of ["models", "others"]) {
      fs.mkdirSync(path.join(dir, folder));
      fs.copyFileSync(path.join(data, "sub.dat"), path.join(dir, folder, "sub.dat"));
    }
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(uri.fsPath, '[sweep]\nmodel = "models/x.avl"\n\n[[parameter]]\npath = "alpha"\nvalues = [0, 3]\n');
    const doc = await vscode.workspace.openTextDocument(uri);
    const editor = await vscode.window.showTextDocument(doc);
    // The marks of the line that names the model.
    const marks = () =>
      vscode.languages
        .getDiagnostics(uri)
        .filter((d) => d.range.start.line === 1)
        .map((d) => d.message);
    const until = async (marked: boolean, what: string, again?: () => void) => {
      const end = Date.now() + 20000;
      for (let k = 1; marks().length > 0 !== marked && Date.now() < end; k++) {
        await new Promise((r) => setTimeout(r, 100));
        if (k % 20 === 0) {
          again?.();
        }
      }
      assert.strictEqual(marks().length, marked ? 1 : 0, `${what}: ${marks().join("; ")}`);
    };
    await until(true, "no model yet");
    assert.ok(marks()[0].includes("x.avl"), marks()[0]);
    for (const folder of ["models", "others"]) {
      if (folder === "others") {
        // The file names another folder now, unsaved: that one is followed.
        const line = doc.lineAt(1).range;
        assert.ok(await editor.edit((b) => b.replace(line, 'model = "others/x.avl"')));
        await until(true, "no model there");
      }
      const model = path.join(dir, folder, "x.avl");
      // Written again when nothing was heard: a folder's watcher takes a moment to start.
      const write = () => fs.copyFileSync(path.join(data, "sub.avl"), model);
      write();
      await until(false, `${folder}: written`, write);
      fs.rmSync(model);
      await until(true, `${folder}: deleted`);
    }
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
  });
});
