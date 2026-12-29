// T2316: the hover on a sweep file's model name (T2305) reaches a real
// VS Code: the model's title and its surface and body counts.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { removeFolder } from "./folders";

const TEXT = `[sweep]
model = "vanilla.avl"

[[parameter]]
path = "alpha"
values = [0, 2]
`;

suite("sweep file-name hover", () => {
  test("the model name shows the title and counts", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-hover-file-"));
    const vanilla = path.resolve(__dirname, "..", "..", "..", "..", "reference", "avl-3.52", "runs", "vanilla.avl");
    fs.copyFileSync(vanilla, path.join(dir, "vanilla.avl"));
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(uri.fsPath, TEXT);
    const doc = await vscode.workspace.openTextDocument(uri);
    assert.strictEqual(doc.languageId, "volar-sweep");
    const want = "Plane Vanilla: 3 surfaces, 0 bodies.";
    // The client may still be starting: retry until the hover comes back.
    const end = Date.now() + 20000;
    let hover = "";
    while (!hover.includes(want) && Date.now() < end) {
      const hs = await vscode.commands.executeCommand<vscode.Hover[]>(
        "vscode.executeHoverProvider",
        uri,
        new vscode.Position(1, 12),
      );
      hover = (hs ?? [])
        .flatMap((h) => h.contents.map((c) => (typeof c === "string" ? c : "value" in c ? c.value : "")))
        .join("\n")
        // VS Code shows a plain-text hover as escaped Markdown (spaces as &nbsp;).
        .replace(/&nbsp;/g, " ");
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(hover.includes(want), hover);
    await removeFolder(dir);
  });
});
