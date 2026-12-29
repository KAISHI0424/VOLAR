// T2345: the run case error of a sweep file (T2340) reaches a real VS Code:
// a case the run file lacks is marked on its line, in `volar sweep`'s words.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { removeFolder } from "./folders";

suite("sweep run case error", () => {
  test("case 9 of bd.run (7 cases) is marked on its line", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const runs = path.resolve(__dirname, "..", "..", "..", "..", "reference", "avl-3.52", "runs");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-case-diag-"));
    // bd.avl and its companion bd.run, read in place.
    const model = path.join(runs, "bd.avl").replace(/\\/g, "/");
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(
      uri.fsPath,
      `[sweep]\nmodel = "${model}"\ncase = 9\n\n[[parameter]]\npath = "alpha"\nvalues = [0]\n`,
    );
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const want = "run case 9: does not exist (7 read)";
    const end = Date.now() + 20000;
    let found: vscode.Diagnostic | undefined;
    while (found === undefined && Date.now() < end) {
      found = vscode.languages.getDiagnostics(uri).find((d) => d.message === want);
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(found, JSON.stringify(vscode.languages.getDiagnostics(uri).map((d) => d.message)));
    assert.strictEqual(found.range.start.line, 2);
    assert.strictEqual(found.severity, vscode.DiagnosticSeverity.Error);
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
    await removeFolder(dir);
  });
});
