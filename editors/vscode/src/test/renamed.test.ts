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
import { removeFolder } from "./folders";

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
    await removeFolder(dir);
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

  test("T3569: the tree keeps the runs when the new name's editor is on show before the rename is told of", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.tree && api.runner);
    const { tree, runner } = api;
    const at = (name: string) => vscode.Uri.file(path.join(dir, `${name}.avl`));
    const shows = async (name: string) => {
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(at(name)));
      await tree.refresh();
      assert.strictEqual(tree.document?.toString(), at(name).toString());
    };
    const nodes = () => JSON.stringify(tree.getChildren());
    const names = (from: string, to: string) => (uri: string) =>
      uri === at(from).toString() ? at(to).toString() : uri;
    for (const ending of ["avl", "run", "polars"]) {
      fs.copyFileSync(path.join(dir, `test.${ending}`), path.join(dir, `late.${ending}`));
    }
    await shows("test");
    assert.strictEqual((await runner.run(at("test"), 1))?.ok, true);
    const ran = nodes();
    assert.ok(ran.includes('"results"'), ran);

    // Another file has no results, also when a third one is renamed.
    await shows("late");
    assert.ok(!nodes().includes('"results"'), nodes());
    tree.renamed(names("third", "late"));
    tree.renamed(names("test", "third"));
    assert.ok(!nodes().includes('"results"'), nodes());
    // It is the first one's new name: the results come back at once, and once only.
    tree.renamed(names("test", "late"));
    assert.ok(nodes().includes('"results"'), nodes());
    await tree.refresh();
    assert.ok(nodes().includes('"results"'), nodes());
    await shows("test");
    assert.ok(!nodes().includes('"results"'), nodes());
  });

  test("T3504: the results panel, the 3D view and the model tree follow their model", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.results && api.geometry && api.tree && api.runner);
    const { results, geometry, tree, runner } = api;
    const wait = async (what: string, ok: () => boolean) => {
      for (const end = Date.now() + 30_000; !ok(); await new Promise((r) => setTimeout(r, 20))) {
        assert.ok(Date.now() < end, `timed out waiting for ${what}`);
      }
    };
    const at = (name: string) => vscode.Uri.file(path.join(dir, `${name}.avl`));
    fs.copyFileSync(path.join(dir, "test.avl"), path.join(dir, "second.avl"));
    fs.copyFileSync(path.join(dir, "test.run"), path.join(dir, "second.run"));
    fs.copyFileSync(path.join(dir, "test.polars"), path.join(dir, "second.polars"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(at("test")));
    await tree.refresh();
    await geometry.show();
    const colours: { uri: string; panels: number }[] = [];
    const notes: number[] = [];
    const subs = [geometry.onDidColour((c) => colours.push(c)), geometry.onDidChangeNotes((n) => notes.push(n.length))];
    try {
      const answer = await runner.run(at("test"), 1);
      assert.strictEqual(answer?.ok, true, answer?.error ?? "");
      assert.ok(results.setPinned(true));
      await wait("the coloured view", () => (colours.at(-1)?.panels ?? 0) > 0);
      const panels = colours.at(-1)?.panels;
      geometry.note({ action: "put", x: 0.25, y: 0.125, text: "here" });
      await wait("the note", () => notes.at(-1) === 1);

      await rename("test", "other");
      const now = at("other").toString();
      await wait("the results' new name", () => results.last?.uri === now);
      await wait("the tree's", () => tree.document?.toString() === now);
      await tree.refresh();
      await geometry.update();
      await wait("the view of the new name", () => geometry.lastDrawn?.uri === now);
      assert.strictEqual(geometry.lastDrawn?.error, null);
      const tab = vscode.window.tabGroups.all.flatMap((g) => g.tabs).map((t) => t.label);
      assert.ok(tab.includes("VOLAR 3D: other.avl"), tab.join());
      // The view still has the run's colours: another quantity is drawn at once.
      colours.length = 0;
      geometry.setQuantity("cl_norm");
      await wait("the colours", () => colours.length > 0);
      assert.deepStrictEqual([colours.at(-1)?.uri, colours.at(-1)?.panels], [now, panels]);
      geometry.setQuantity("cl");
      // Its note is on it: a click and Delete take it off.
      geometry.note({ action: "click", note: 0 });
      geometry.note({ action: "key", key: "Delete" });
      await wait("the note's end", () => notes.at(-1) === 0);
      // The tree still has the case's results under it.
      assert.ok(JSON.stringify(tree.getChildren()).includes('"results"'));

      // The next run is the new file's, and compared with the pinned one of before.
      assert.strictEqual((await runner.run(at("other"), 1))?.ok, true);
      assert.deepStrictEqual(
        [results.last?.uri, results.current?.compared, results.current?.pinned],
        [now, true, true],
      );

      // Compared with another file's case, whose name changes.
      const second = await runner.answer(at("second"), 1);
      assert.ok(results.compareWith(1, second, at("second").toString()));
      assert.strictEqual(results.current?.comparedFile, "second.avl");
      await rename("second", "third");
      await wait("the other file's new name", () => results.comparingFile === at("third").toString());
      assert.strictEqual(results.current?.comparedFile, "third.avl");
      assert.ok(results.showDifferencesAs("relative"));
      assert.strictEqual(results.current?.comparedFile, "third.avl");

      // The table of all the cases.
      await vscode.commands.executeCommand("volar.runAllCases", at("other"));
      assert.deepStrictEqual(results.allCasesShown, { uri: now });
      const { tables } = results.current;
      await rename("other", "test");
      await wait("the table's file", () => results.allCasesShown?.uri === at("test").toString());
      assert.strictEqual(results.current?.allCasesOf, at("test").toString());
      assert.ok(results.redrawAllCases());
      assert.strictEqual(results.current?.allCasesOf, at("test").toString());
      assert.deepStrictEqual(results.current.tables, tables);
    } finally {
      subs.forEach((s) => s.dispose());
    }
  });

  test("T3505: a renamed model takes its files along", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.runner);
    const at = (name: string) => vscode.Uri.file(path.join(dir, name));
    const names = () => fs.readdirSync(dir).sort();
    const alone = async (from: string, to: string) => {
      const edit = new vscode.WorkspaceEdit();
      edit.renameFile(at(from), at(to));
      assert.ok(await vscode.workspace.applyEdit(edit));
    };
    const before = names();
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(at("test.avl")));
    const first = await api.runner.run(at("test.avl"), 1);
    assert.strictEqual(first?.ok, true, first?.error ?? "");
    await alone("test.avl", "other.avl");
    const after = ["other.avl", "other.polars", "other.run", "sd7037.dat", "stall.csv"];
    assert.deepStrictEqual(names(), after);
    // One Undo takes all of it back.
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(at("other.avl")));
    await vscode.commands.executeCommand("undo");
    for (const end = Date.now() + 10_000; names().join() !== before.join() && Date.now() < end; ) {
      await new Promise((r) => setTimeout(r, 20));
    }
    assert.deepStrictEqual(names(), before);
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(at("test.avl")));
    await alone("test.avl", "other.avl");
    assert.deepStrictEqual(names(), after);
    const second = await api.runner.run(at("other.avl"), 1);
    assert.strictEqual(second?.ok, true, second?.error ?? "");
    const states = [first, second].map((a) => (a.result as { cases: { state: unknown }[] }).cases[0].state);
    assert.deepStrictEqual(states[1], states[0]);
    // Not over a file that is there.
    fs.writeFileSync(path.join(dir, "test.run"), "mine");
    await alone("other.avl", "test.avl");
    assert.deepStrictEqual(names(), [...before, "other.run"].sort());
    assert.strictEqual(fs.readFileSync(path.join(dir, "test.run"), "utf8"), "mine");
  });

  test("T3506: the sweep files name a renamed model's new files", async () => {
    const at = (...name: string[]) => vscode.Uri.file(path.join(dir, ...name));
    const sweep = (model: string, run: string) =>
      `# mine\n[sweep]\nmodel = "${model}" # the wing\nrun = '${run}'\n\n[[parameter]]\npath = "alpha"\nvalues = [0]\n`;
    fs.writeFileSync(at("a.sweep.toml").fsPath, sweep("test.avl", "./test.run"));
    fs.mkdirSync(at("sub").fsPath);
    fs.writeFileSync(at("sub", "b.sweep.toml").fsPath, sweep("../test.avl", "../test.run"));
    const inside = await vscode.workspace.openTextDocument(at("sub", "b.sweep.toml"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(at("test.avl")));
    const edit = new vscode.WorkspaceEdit();
    edit.renameFile(at("test.avl"), at("other.avl"));
    assert.ok(await vscode.workspace.applyEdit(edit));
    const beside = await vscode.workspace.openTextDocument(at("a.sweep.toml"));
    assert.strictEqual(beside.getText(), sweep("other.avl", "./other.run"));
    assert.strictEqual(inside.getText(), sweep("../other.avl", "../other.run"));
    const wait = async (what: string, ok: () => boolean) => {
      for (const end = Date.now() + 10_000; !ok(); await new Promise((r) => setTimeout(r, 20))) {
        assert.ok(Date.now() < end, `timed out waiting for ${what}`);
      }
    };
    await wait("the saved sweep files", () => !beside.isDirty && !inside.isDirty);
    assert.strictEqual(fs.readFileSync(at("a.sweep.toml").fsPath, "utf8"), sweep("other.avl", "./other.run"));
    assert.strictEqual(fs.readFileSync(at("sub", "b.sweep.toml").fsPath, "utf8"), inside.getText());
    // One Undo takes the names back with the files.
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(at("other.avl")));
    await vscode.commands.executeCommand("undo");
    await wait("the old names", () => beside.getText() === sweep("test.avl", "./test.run"));
    assert.strictEqual(inside.getText(), sweep("../test.avl", "../test.run"));
    assert.ok(fs.existsSync(at("test.avl").fsPath) && fs.existsSync(at("test.run").fsPath));
  });

  test("T3507: the models and polars files name a renamed airfoil or polar file", async () => {
    const at = (...name: string[]) => vscode.Uri.file(path.join(dir, ...name));
    const read = (...name: string[]) => fs.readFileSync(at(...name).fsPath, "utf8");
    const [avl, polars] = [read("test.avl"), read("test.polars")];
    const uses = (text: string, name: string) => text.split(name).length - 1;
    assert.ok(uses(avl, "sd7037.dat") > 1 && uses(polars, "stall.csv") > 1);
    // A model in a folder below, and one beside it with another airfoil that no editor has open.
    fs.mkdirSync(at("sub").fsPath);
    const below = avl.replaceAll("sd7037.dat", '"../sd7037.dat"');
    fs.writeFileSync(at("sub", "low.avl").fsPath, below);
    // The files here are in no folder that VS Code has open: it finds this one by its document.
    await vscode.workspace.openTextDocument(at("sub", "low.avl"));
    const plain = avl.replaceAll("sd7037.dat", "none.dat");
    fs.writeFileSync(at("plain.avl").fsPath, plain);
    // One in Latin-1 keeps its bytes.
    const old = avl.replace(/^[^\r\n]*/, "Fl\u00fcgel");
    fs.writeFileSync(at("old.avl").fsPath, Buffer.from(old, "latin1"));
    const model = await vscode.workspace.openTextDocument(at("test.avl"));
    await vscode.window.showTextDocument(model);
    const rename = async (from: vscode.Uri, to: vscode.Uri) => {
      const edit = new vscode.WorkspaceEdit();
      edit.renameFile(from, to);
      assert.ok(await vscode.workspace.applyEdit(edit));
    };
    const wait = async (what: string, ok: () => boolean) => {
      for (const end = Date.now() + 10_000; !ok(); await new Promise((r) => setTimeout(r, 20))) {
        assert.ok(Date.now() < end, `timed out waiting for ${what}`);
      }
    };
    await rename(at("sd7037.dat"), at("foils", "my wing.dat"));
    const named = avl.replaceAll("sd7037.dat", "foils/my wing.dat");
    assert.strictEqual(model.getText(), named);
    // T3558: the whole text, for a file is empty for a moment while VS Code writes it.
    const saved = async (what: string, got: () => string, want: string) => {
      await wait(what, () => got() === want).catch(() => assert.strictEqual(got(), want, what));
    };
    await saved("the saved model", () => read("test.avl"), named);
    const lower = avl.replaceAll("sd7037.dat", '"../foils/my wing.dat"');
    await saved("the model below", () => read("sub", "low.avl"), lower);
    assert.strictEqual(read("plain.avl"), plain);
    const latin = () => fs.readFileSync(at("old.avl").fsPath).toString("latin1");
    await saved("the saved Latin-1 file", latin, old.replaceAll("sd7037.dat", "foils/my wing.dat"));
    await rename(at("stall.csv"), at("deep.csv"));
    await saved("the saved polars file", () => read("test.polars"), polars.replaceAll("stall.csv", "deep.csv"));

    // The renamed files' model solves as before.
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    const run = await api?.runner?.run(at("test.avl"), 1);
    assert.strictEqual(run?.ok, true, run?.error ?? "");
    const marks = () => vscode.languages.getDiagnostics(at("test.avl")).map((d) => d.message);
    await wait("the marks without it", () => !marks().some((m) => m.includes(".dat")));

    // One Undo takes the airfoil and its names back: the last step of the model's editor.
    await vscode.window.showTextDocument(model);
    await vscode.commands.executeCommand("undo");
    await wait("the old names", () => model.getText() === avl && fs.existsSync(at("sd7037.dat").fsPath));

    // The model in another folder still finds its airfoil, and its polars file its polars.
    await model.save();
    await rename(at("test.avl"), at("sub", "moved.avl"));
    await wait("the moved files", () => fs.existsSync(at("sub", "moved.polars").fsPath));
    const moved = await vscode.workspace.openTextDocument(at("sub", "moved.avl"));
    assert.strictEqual(moved.getText(), avl.replaceAll("sd7037.dat", "../sd7037.dat"));
    const side = await vscode.workspace.openTextDocument(at("sub", "moved.polars"));
    assert.strictEqual(side.getText(), polars.replaceAll("stall.csv", "../deep.csv"));
  });

  test("T3515: a message says what still names a deleted file", async () => {
    const at = (name: string) => vscode.Uri.file(path.join(dir, name));
    const read = (name: string) => fs.readFileSync(at(name).fsPath, "utf8");
    await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    const lines = read("test.avl")
      .split("\n")
      .flatMap((l, k) => (/^\s*sd7037\.dat/.test(l) ? [k + 1] : []));

    fs.writeFileSync(at("a.sweep.toml").fsPath, '[sweep]\n# test.avl\nmodel = "test.avl"\n');
    fs.writeFileSync(at("free.dat").fsPath, "free\n1 0\n0 0\n1 0\n");
    const kept = ["test.avl", "test.run", "test.polars", "a.sweep.toml"];
    const texts = kept.map(read);
    const { showWarningMessage } = vscode.window;
    const said: string[] = [];
    // T3519: how often "Show" is pressed before Escape, and the line shown at each message and after the last.
    let presses = 0;
    const cursor = () => {
      const editor = vscode.window.activeTextEditor;
      return editor?.document.uri.fsPath === at("test.avl").fsPath ? editor.selection.active.line + 1 : undefined;
    };
    const shown: (number | undefined)[] = [];
    const ours = () => said.filter((m) => m.startsWith("VOLAR: "));
    /**
     * Deletes the files `names` in one step: `want` is said. T4015: all of it is
     * waited for, so that no late message is taken for the next step's.
     */
    const gone = async (want: string[], ...names: string[]) => {
      said.length = 0;
      Object.assign(vscode.window, {
        showWarningMessage: (m: string, ...buttons: string[]) => {
          const own = m.startsWith("VOLAR: ");
          said.push(m);
          shown.push(...(own ? [cursor()] : []));
          return Promise.resolve(own && presses-- > 0 ? buttons[0] : undefined);
        },
      });
      try {
        const edit = new vscode.WorkspaceEdit();
        names.forEach((name) => edit.deleteFile(at(name)));
        assert.ok(await vscode.workspace.applyEdit(edit));
        assert.deepStrictEqual(
          names.map((name) => fs.existsSync(at(name).fsPath)),
          names.map(() => false),
        );
        const waits = () => presses > 0 || ours().length < want.length;
        for (const end = Date.now() + 10_000; waits(); await new Promise((r) => setTimeout(r, 20))) {
          assert.ok(Date.now() < end, `${presses} presses left: ${said.join("; ")}`);
        }
      } finally {
        Object.assign(vscode.window, { showWarningMessage });
      }
      assert.deepStrictEqual(ours(), want);
    };
    await gone([], "free.dat");
    const line = (n: number) => `test.avl, line ${n}, still names sd7037.dat, which is deleted.`;
    assert.strictEqual(lines.length, 2);
    const all = `VOLAR: ${lines.map(line).join(" ")}`;
    presses = lines.length;
    await gone([all, ...lines.slice(1).map((n) => `VOLAR: ${line(n)}`)], "sd7037.dat");
    for (const end = Date.now() + 10_000; cursor() !== lines.at(-1); await new Promise((r) => setTimeout(r, 20))) {
      assert.ok(Date.now() < end, `the last line is not shown: ${cursor()}`);
    }
    assert.deepStrictEqual(shown, [undefined, ...lines.slice(0, -1)]);
    assert.deepStrictEqual(kept.map(read), texts);
    // The polars file goes with its table: only the sweep file is left that names the model.
    const sweep = "VOLAR: a.sweep.toml, line 3, still names test.avl, which is deleted.";
    await gone([sweep], "stall.csv", "test.polars", "test.avl");
    assert.notStrictEqual(vscode.window.activeTextEditor?.document.uri.fsPath, at("a.sweep.toml").fsPath);
    await gone([], "a.sweep.toml", "test.run");
  });
});
