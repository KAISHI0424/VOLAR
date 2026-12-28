// T3503: the plot panels in a real VS Code while their model is renamed: each
// keeps its plot, with its note, under the new name, works it out again from
// the new file, and goes back with the name.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import type { PlotPanel } from "../panels/plot";

/** What every page says of its drawing. */
interface Drawn {
  readonly title: string;
  readonly notes: number;
}

suite("Renamed models", () => {
  let dir: string;
  setup(() => {
    const root = path.resolve(__dirname, "../../../..");
    const [polars, samples] = [path.join(root, "tests/data/polars"), path.join(root, "reference/avl-3.52/runs")];
    dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-renamed-")));
    for (const [from, to] of [
      [path.join(samples, "test.avl"), "test.avl"],
      [path.join(samples, "sd7037.dat"), "sd7037.dat"],
      [path.join(polars, "test.run"), "test.run"],
      [path.join(polars, "stall.polars"), "test.polars"],
      [path.join(polars, "stall.csv"), "stall.csv"],
    ]) {
      fs.copyFileSync(from, path.join(dir, to));
    }
  });
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  });

  /** Renames the model `from` to `to`, with its files. */
  const rename = async (from: string, to: string) => {
    const edit = new vscode.WorkspaceEdit();
    for (const end of ["avl", "run", "polars"]) {
      const [old, now] = [from, to].map((name) => vscode.Uri.file(path.join(dir, `${name}.${end}`)));
      edit.renameFile(old, now);
    }
    assert.ok(await vscode.workspace.applyEdit(edit));
  };

  for (const [command, key] of [
    ["volar.showStallCurve", "stall"],
    ["volar.showTrefftz", "trefftz"],
    ["volar.showRootLocus", "roots"],
    ["volar.showTimeResponse", "response"],
    ["volar.showFrequencyResponse", "bode"],
  ] as const) {
    test(`T3503: ${command} follows its model`, async () => {
      const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
      const panel = api?.[key] as (PlotPanel & { readonly onDidDraw: vscode.Event<Drawn> }) | undefined;
      assert.ok(panel);
      const last: { title: string; notes: number; count: number } = { title: "", notes: 0, count: 0 };
      const sub = panel.onDidDraw(({ title, notes }) => Object.assign(last, { title, notes, count: last.count + 1 }));
      const until = async (what: string, ok: () => boolean) => {
        for (const end = Date.now() + 30_000; !ok(); await new Promise((r) => setTimeout(r, 20))) {
          assert.ok(Date.now() < end, `timed out waiting for ${what}: ${JSON.stringify(last)}`);
        }
      };
      try {
        const uri = vscode.Uri.file(path.join(dir, "test.avl"));
        await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
        assert.strictEqual(await vscode.commands.executeCommand(command, uri, 1), true);
        await until("the plot", () => last.title.startsWith("test.avl, "));
        const { title } = last;
        const notes = new Promise<unknown>((resolve) => {
          const noted = panel.onDidChangeNotes((n) => {
            noted.dispose();
            resolve(n);
          });
        });
        panel.note({ action: "put", x: 0.5, y: 0.3, text: "here" });
        await notes;

        const tab = () => vscode.window.tabGroups.all.flatMap((g) => g.tabs).map((t) => t.label);
        for (const [from, to] of [
          ["test", "other"],
          ["other", "test"],
        ]) {
          const kept = last.title.replace(`${from}.avl`, `${to}.avl`);
          await rename(from, to);
          await until(`${to}.avl's name`, () => last.title === kept);
          await until("its note", () => last.notes === 1);
          await until("the tab's name", () => tab().some((label) => label.endsWith(`: ${to}.avl`)));
          assert.ok(!tab().some((label) => label.endsWith(`${from}.avl`)), tab().join());
          // Worked out again: from the files that are there now.
          if (key !== "trefftz") {
            const before = last.count;
            await panel.resolve();
            await until("the new file's plot", () => last.count > before);
            assert.deepStrictEqual([last.title, last.notes], [title.replace(/\btest\./g, `${to}.`), 1]);
          }
        }
      } finally {
        sub.dispose();
      }
    });
  }
});
