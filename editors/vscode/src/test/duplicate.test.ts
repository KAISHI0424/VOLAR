// T3510: "Duplicate Model..." on real files: the copies are the same to the
// last byte and solve the same case, and it writes all of them or none.

import * as assert from "node:assert";
import * as cp from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import * as vscode from "vscode";

import type { VolarApi } from "../extension";

suite("Duplicate Model", () => {
  let dir: string;
  setup(() => {
    const root = path.resolve(__dirname, "../../../..");
    const [polars, samples] = [path.join(root, "tests/data/polars"), path.join(root, "reference/avl-3.52/runs")];
    dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-duplicate-")));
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

  test("T3510: the copy is the same to the last byte and runs", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    const avl = vscode.Uri.file(path.join(dir, "test.avl"));
    const files = () => fs.readdirSync(dir).sort();
    const bytes = (name: string) => fs.readFileSync(path.join(dir, name));
    const { showInputBox, showErrorMessage } = vscode.window;
    let asked: vscode.InputBoxOptions = {};
    const said: string[] = [];
    /** The command with `typed` in its box; `during` runs while the box is open. */
    const duplicate = async (typed: string | undefined, during = () => {}) => {
      Object.assign(vscode.window, {
        showInputBox: (o: vscode.InputBoxOptions) => ((asked = o), during(), Promise.resolve(typed)),
        showErrorMessage: (m: string) => (said.push(m), Promise.resolve(undefined)),
      });
      try {
        return await vscode.commands.executeCommand<vscode.Uri | undefined>("volar.duplicateModel", avl);
      } finally {
        Object.assign(vscode.window, { showInputBox, showErrorMessage });
      }
    };
    const before = files();
    // Cancel writes nothing.
    assert.strictEqual(await duplicate(undefined), undefined);
    assert.deepStrictEqual([files(), asked.value, asked.valueSelection], [before, "test-2.avl", [0, 6]]);
    assert.deepStrictEqual(
      [asked.validateInput?.("test"), asked.validateInput?.("wing")],
      ["There is a test.avl already.", undefined],
    );
    const copy = await duplicate("wing");
    assert.strictEqual(copy?.fsPath, vscode.Uri.file(path.join(dir, "wing.avl")).fsPath);
    assert.strictEqual(vscode.window.activeTextEditor?.document.uri.fsPath, copy.fsPath);
    assert.deepStrictEqual(files(), [...before, "wing.avl", "wing.polars", "wing.run"].sort());
    for (const ext of ["avl", "run", "polars"]) {
      assert.ok(bytes(`wing.${ext}`).equals(bytes(`test.${ext}`)), ext);
    }
    if (api?.runner !== undefined) {
      const runs = [await api.runner.run(avl, 1), await api.runner.run(copy, 1)];
      runs.forEach((r) => assert.strictEqual(r?.ok, true, r?.error ?? ""));
      const states = runs.map((r) => (r?.result as { cases: { state: unknown }[] }).cases[0].state);
      assert.deepStrictEqual(states[1], states[0]);
    }

    // T3516: the title of a started polars file is the copy's own; the rest stays.
    if (api?.client !== undefined) {
      const title = (name: string) => `# Section polars of ${name}, a line per section: SURFACE, SECTION, POLAR\r\n`;
      const rest = bytes("test.polars").toString("utf8");
      fs.writeFileSync(path.join(dir, "test.polars"), title("test.avl") + rest);
      await duplicate("titled");
      assert.strictEqual(bytes("titled.polars").toString("utf8"), title("titled.avl") + rest);
    }

    // A name that is taken, and one that is taken while the box is open: nothing is left behind.
    const after = files();
    assert.strictEqual(await duplicate("wing"), undefined);
    assert.deepStrictEqual([said, files()], [["VOLAR: There is a wing.avl already."], after]);
    const late = path.join(dir, "late.run");
    assert.strictEqual(await duplicate("late", () => fs.writeFileSync(late, "mine")), undefined);
    assert.deepStrictEqual(files(), [...after, "late.run"].sort());
    assert.strictEqual(fs.readFileSync(late, "utf8"), "mine");
    assert.strictEqual(said[1], "VOLAR: There is a late.run already, which late.avl would read.");
  });

  test("T3517: the sweep files picked for the copy run it", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    const avl = vscode.Uri.file(path.join(dir, "test.avl"));
    const files = () => fs.readdirSync(dir).sort();
    const read = (name: string) => fs.readFileSync(path.join(dir, name), "utf8");
    const sweep = (model: string, csv: string) =>
      `[sweep]\nmodel = "${model}"\n\n[[parameter]]\npath = "alpha"\nvalues = [0, 2]\n\n[output]\ncolumns = ["CL"]\ncsv = "${csv}"\n`;
    fs.writeFileSync(path.join(dir, "test-a.sweep.toml"), sweep("test.avl", "test-a.csv"));
    fs.writeFileSync(path.join(dir, "b.sweep.toml"), sweep("./test.avl", "b.csv"));
    fs.writeFileSync(path.join(dir, "c.sweep.toml"), sweep("other.avl", "c.csv"));
    const before = files();
    type Item = vscode.QuickPickItem & { sweep: unknown };
    const { showInputBox, showQuickPick } = vscode.window;
    let shown: string[] = [];
    /** The command for the copy `name` with the sweep files that `pick` gives of those shown. */
    const duplicate = async (name: string, pick: (items: readonly Item[]) => Item[] | undefined) => {
      Object.assign(vscode.window, {
        showInputBox: () => Promise.resolve(name),
        showQuickPick: (items: readonly Item[], options: vscode.QuickPickOptions) => {
          assert.strictEqual(options.canPickMany, true);
          shown = items.map((i) => `${i.label}, ${i.description}, ${i.picked === true}`);
          return Promise.resolve(pick(items));
        },
      });
      try {
        return await vscode.commands.executeCommand<vscode.Uri | undefined>("volar.duplicateModel", avl);
      } finally {
        Object.assign(vscode.window, { showInputBox, showQuickPick });
      }
    };
    // Cancel at the second question writes nothing either.
    assert.strictEqual(await duplicate("wing", () => undefined), undefined);
    assert.deepStrictEqual(files(), before);
    assert.deepStrictEqual(shown, [
      "b.sweep.toml, copied as b-wing.sweep.toml, false",
      "test-a.sweep.toml, copied as wing-a.sweep.toml, false",
    ]);
    assert.ok((await duplicate("none", () => [])) !== undefined);
    const none = [...before, "none.avl", "none.polars", "none.run"].sort();
    assert.deepStrictEqual(files(), none);

    assert.ok((await duplicate("wing", (items) => [...items])) !== undefined);
    const own = ["b-wing.sweep.toml", "wing-a.sweep.toml", "wing.avl", "wing.polars", "wing.run"];
    assert.deepStrictEqual(files(), [...none, ...own].sort());
    assert.strictEqual(read("b-wing.sweep.toml"), sweep("./wing.avl", "b-wing.csv"));
    assert.strictEqual(read("wing-a.sweep.toml"), sweep("wing.avl", "wing-a.csv"));
    assert.strictEqual(read("test-a.sweep.toml"), sweep("test.avl", "test-a.csv"));
    const program = path.join(
      path.dirname(api?.serverPath ?? ""),
      process.platform === "win32" ? "volar.exe" : "volar",
    );
    if (api?.serverPath !== undefined && fs.existsSync(program)) {
      for (const name of ["test-a", "wing-a"]) {
        cp.execFileSync(program, ["sweep", "-q", path.join(dir, `${name}.sweep.toml`)]);
      }
      assert.strictEqual(read("wing-a.csv"), read("test-a.csv"));
    }
  });
});
