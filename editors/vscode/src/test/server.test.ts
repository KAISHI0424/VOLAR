// T510: the extension runs the server bundled in its server/ folder when
// there is one (CI bundles it and sets VOLAR_EXPECT_BUNDLED=1).

import * as assert from "assert";
import { execFileSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { EXE, findServer } from "../server";
import { BUNDLED } from "./bundled";
import { removeFolder } from "./folders";

/** Paths compare equal; on Windows the drive letter's case may differ
 *  (VS Code gives `d:` in one place and `D:` in another). */
function samePath(a: string | undefined, b: string): boolean {
  if (a === undefined) {
    return false;
  }
  return process.platform === "win32"
    ? path.resolve(a).toLowerCase() === path.resolve(b).toLowerCase()
    : path.resolve(a) === path.resolve(b);
}

suite("server", () => {
  test("the bundled server is found first and is the one running", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const api = await ext.activate();
    const bundled = path.join(ext.extensionPath, "server", EXE);
    if (!BUNDLED) {
      assert.ok(api.serverPath, "no server found (build it with cargo build -p volar-lsp)");
      return;
    }
    assert.ok(fs.existsSync(bundled), `${bundled} missing`);
    assert.strictEqual(findServer(ext.extensionPath), bundled);
    assert.ok(samePath(api.serverPath, bundled), `${api.serverPath} is not ${bundled}`);
    assert.ok(api.client?.isRunning());
  });

  test("the volar.serverPath setting wins over the bundled server", async () => {
    const config = vscode.workspace.getConfiguration("volar");
    await config.update("serverPath", "/some/where/volar-lsp", vscode.ConfigurationTarget.Global);
    try {
      const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
      assert.ok(ext);
      assert.strictEqual(findServer(ext.extensionPath), "/some/where/volar-lsp");
    } finally {
      await config.update("serverPath", undefined, vscode.ConfigurationTarget.Global);
    }
  });

  // T1618: a fresh install runs cases, with no volar on PATH.
  test("the bundled volar runs a case", async function () {
    if (!BUNDLED) {
      this.skip();
    }
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const api = await ext.activate();
    const program = path.join(ext.extensionPath, "server", process.platform === "win32" ? "volar.exe" : "volar");
    assert.ok(fs.existsSync(program), `${program} missing`);
    assert.ok(api.runner);
    const runs = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    assert.ok(runs);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar bündled 翼 "));
    for (const f of ["vanilla.avl", "vanilla.run", "vanilla.mass", "sd7037.dat"]) {
      if (fs.existsSync(path.join(runs, f))) {
        fs.copyFileSync(path.join(runs, f), path.join(dir, f));
      }
    }
    const answer = await api.runner.run(vscode.Uri.file(path.join(dir, "vanilla.avl")), 1);
    assert.strictEqual(answer?.ok, true, answer?.error ?? "no answer");
    // The numbers are `volar solve --json`'s of the same case.
    const out = execFileSync(program, ["solve", "vanilla.avl", "--case", "1", "--json"], {
      cwd: dir,
      encoding: "utf8",
    });
    type Solve = { cases: { totals: { CL: number }; state: unknown }[] };
    const [got, want] = [(answer.result as Solve).cases[0], (JSON.parse(out) as Solve).cases[0]];
    assert.ok(want.totals.CL > 0.1, out.slice(0, 300));
    assert.deepStrictEqual([got.totals, got.state], [want.totals, want.state]);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });
});
