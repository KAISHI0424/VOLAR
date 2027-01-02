// T1833: Save JSON end to end, with a stand-in `volar` program (see
// .vscode-test.mjs) that answers bd.avl's cases 1 and 2 from the volar-lsp
// fixtures and fails the others.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import type { ColouredReport } from "../panels/geometry";
import { MODES_TABLE } from "../panels/results-tables";
import { removeFolder } from "../test/folders";

const FIXTURES = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run");

function fixture(name: string): { result: unknown; derivatives: unknown } {
  return JSON.parse(fs.readFileSync(path.join(FIXTURES, `${name}.json`), "utf8"));
}

async function until<T>(what: string, get: () => T | undefined | Promise<T | undefined>, ms = 20000): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = await get();
    if (v !== undefined) {
      return v;
    }
    if (Date.now() > end) {
      throw new Error(`timed out waiting for ${what}`);
    }
    await new Promise((r) => setTimeout(r, 50));
  }
}

/** `act`, and then the page shows what it put in the panel: a button pressed before then does nothing. */
async function onPage(rp: NonNullable<VolarApi["results"]>, act: () => Thenable<unknown>): Promise<void> {
  const drawn: string[] = [];
  const sub = rp.onDidReport((r) => r.type === "drawn" && drawn.push(r.heading));
  try {
    await act();
    await until("the page", () => (drawn.at(-1) === rp.current?.heading ? true : undefined));
  } finally {
    sub.dispose();
  }
}

// T3598: each test passes alone too (`--grep`), so that one failure looks like one.
suite("stand-in volar", () => {
  test("Save JSON: the All cases table and a single run of bd", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.tree && a.results);
    const tree = a.tree;
    const rp = a.results;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    await tree.refresh();
    const node = await until("bd's run cases", () =>
      tree.document?.toString() === uri.toString() && tree.currentRunCases !== undefined
        ? tree.getChildren().find((n) => n.id === "runcases")
        : undefined,
    );
    const summary = await vscode.commands.executeCommand<string>("volar.runAllCases", node);
    assert.strictEqual(summary, "VOLAR: 7 cases run, 5 failed (cases 3, 4, 5, 6, 7).");
    assert.strictEqual(rp.current?.tables[0]?.title, "All cases");
    assert.strictEqual(rp.current?.json, true);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-standin-"));
    // The All cases table: one document of cases 1 and 2, the others skipped.
    const all = vscode.Uri.file(path.join(dir, "bd-all-cases.volar-solve.json"));
    assert.strictEqual((await rp.saveJson(all))?.fsPath, all.fsPath);
    const doc = JSON.parse(fs.readFileSync(all.fsPath, "utf8"));
    const one = fixture("bd").result as { file: string; cases: unknown[] };
    const two = fixture("bd-2").result as { cases: unknown[] };
    assert.strictEqual(doc.file, one.file);
    assert.deepStrictEqual(doc.cases, JSON.parse(JSON.stringify([...one.cases, ...two.cases])));
    assert.deepStrictEqual(
      (doc.skipped as { case: number }[]).map((s) => s.case),
      [3, 4, 5, 6, 7],
    );
    // A single run: its answer, and its derivatives beside it.
    await vscode.commands.executeCommand("volar.runCase", uri, 2);
    assert.strictEqual(rp.last?.case, 2);
    assert.strictEqual(rp.current?.json, true);
    const single = vscode.Uri.file(path.join(dir, "bd-case-2.volar-solve.json"));
    assert.strictEqual((await rp.saveJson(single))?.fsPath, single.fsPath);
    assert.deepStrictEqual(JSON.parse(fs.readFileSync(single.fsPath, "utf8")), JSON.parse(JSON.stringify(two)));
    assert.deepStrictEqual(
      JSON.parse(fs.readFileSync(path.join(dir, "bd-case-2.volar-derivs.json"), "utf8")),
      JSON.parse(JSON.stringify(fixture("bd-2").derivatives)),
    );
    await removeFolder(dir);
  });

  test("T2924: a restored page's All cases table runs again, for its buttons", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder && a?.results);
    const rp = a.results;
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    const drawn: string[] = [];
    const sub = rp.onDidReport((r) => r.type === "drawn" && drawn.push(r.heading));
    await vscode.commands.executeCommand("volar.runAllCases", uri);
    const before = rp.current;
    assert.strictEqual(before?.tables[0]?.title, "All cases");
    await until("the page has the last table", () => (drawn.at(-1) === before.heading ? true : undefined));
    // The restart: nothing left but the page, given back by VS Code.
    const inside = rp as unknown as { panel: vscode.WebviewPanel; shown: unknown; allCases: unknown };
    [inside.shown, inside.allCases] = [undefined, undefined];
    assert.strictEqual(await rp.copy("All cases"), undefined);
    assert.strictEqual(rp.redrawAllCases(), false);
    rp.restore(inside.panel);
    const after = await until("the cases have run again", () => rp.current);
    assert.deepStrictEqual(after, before);
    assert.match((await rp.copy("All cases")) ?? "", /^All cases/);
    assert.ok(rp.redrawAllCases(), "its columns can change");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-standin-"));
    const file = vscode.Uri.file(path.join(dir, "bd-all-cases.volar-solve.json"));
    assert.strictEqual((await rp.saveJson(file))?.fsPath, file.fsPath);
    const saved = JSON.parse(fs.readFileSync(file.fsPath, "utf8")) as { cases: unknown[]; skipped: unknown[] };
    assert.deepStrictEqual([saved.cases.length, saved.skipped.length], [2, 5]);
    await removeFolder(dir);
    sub.dispose();
    // For the tests after this one: a page of its own.
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  test("T3385: a run asked for again ends the one before; one can be cancelled", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.results && a.runner);
    const { results, runner } = a;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-standin-slow-"));
    for (const name of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, name), path.join(dir, name));
    }
    const uri = vscode.Uri.file(path.join(dir, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const slow = path.join(dir, "slow");
    // The process that the stand-in program waits in, once it does.
    const waiting = async () => {
      const read = () => (fs.existsSync(`${slow}.pid`) ? fs.readFileSync(`${slow}.pid`, "utf8") : "");
      const pid = Number(await until("the program", () => (read().endsWith("\n") ? read() : undefined)));
      fs.rmSync(`${slow}.pid`);
      return pid;
    };
    const ended = (pid: number) =>
      until(`the end of ${pid}`, () => {
        try {
          process.kill(pid, 0);
          return undefined;
        } catch {
          return true;
        }
      });
    let runs = 0;
    const sub = runner.onDidRun(() => runs++);
    const patience = runner.patience;
    try {
      fs.writeFileSync(slow, "");
      const first = runner.run(uri, 1);
      const pid = await waiting();
      fs.rmSync(slow);
      const second = await runner.run(uri, 1);
      assert.strictEqual(second?.ok, true);
      assert.strictEqual(await first, second);
      await ended(pid);
      assert.strictEqual(runs, 1, "one answer shown");
      const heading = results.current?.heading;
      assert.ok(heading !== undefined && results.last?.uri === uri.toString());
      // A run of another case ends nothing.
      const [one, two] = await Promise.all([runner.run(uri, 1), runner.run(uri, 2)]);
      assert.deepStrictEqual([one?.ok, two?.ok, runs], [true, true, 3]);
      assert.notDeepStrictEqual(one?.result, two?.result);
      const last = results.current?.heading;
      // Cancelled: nothing new on show.
      fs.writeFileSync(slow, "");
      runner.patience = 10;
      const offered = new Promise<string>((resolve) => {
        const d = runner.onDidOfferCancel((title) => {
          d.dispose();
          resolve(title);
        });
      });
      const third = runner.run(uri, 1);
      assert.strictEqual(await offered, "VOLAR: solving bd.avl case 1");
      const pid3 = await waiting();
      runner.cancel();
      assert.strictEqual(await third, null);
      await ended(pid3);
      assert.strictEqual(runs, 3);
      assert.strictEqual(results.current?.heading, last);
      // T3388: a save while the time response is worked out starts it again, and
      // the panel opens for that one.
      const { response } = a;
      assert.ok(response && !response.visible);
      const drawn: string[] = [];
      // The page also reports the empty drawing it starts with: no response yet.
      const draws = response.onDidDraw((d) => (d.input === "" ? 0 : drawn.push(d.title)));
      const old = response.show(uri, 1);
      const pid4 = await waiting();
      fs.rmSync(slow);
      await response.resolve();
      assert.strictEqual(await old, null);
      await ended(pid4);
      await until("the response panel", () => (drawn.length > 0 ? true : undefined));
      draws.dispose();
      assert.deepStrictEqual([response.visible, drawn.length], [true, 1], drawn.join());
    } finally {
      sub.dispose();
      runner.patience = patience;
      runner.cancel();
      fs.rmSync(slow, { force: true });
    }
  });
  test("T3504: a model renamed while it runs answers under its new name", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.results && a.runner && a.response);
    const { results, runner, response } = a;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-standin-renamed-"));
    for (const name of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, name), path.join(dir, name));
    }
    const at = (name: string) => vscode.Uri.file(path.join(dir, name));
    const rename = async (from: string, to: string) => {
      const edit = new vscode.WorkspaceEdit();
      edit.renameFile(at(`${from}.avl`), at(`${to}.avl`));
      edit.renameFile(at(`${from}.run`), at(`${to}.run`));
      assert.ok(await vscode.workspace.applyEdit(edit));
    };
    const [slow, go] = [path.join(dir, "slow"), path.join(dir, "slow.go")];
    const waiting = async () => {
      await until("the program", () => fs.existsSync(`${slow}.pid`) || undefined);
      fs.rmSync(`${slow}.pid`);
    };
    const [old, now] = [at("bd.avl"), at("other.avl")];
    // Without the plots of the tests before.
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(old));
    try {
      fs.writeFileSync(slow, "");
      const run = runner.run(old, 1);
      await waiting();
      await rename("bd", "other");
      fs.writeFileSync(go, "");
      const answer = await run;
      assert.strictEqual(answer?.ok, true, answer?.error ?? "");
      assert.strictEqual(results.last?.uri, now.toString());
      assert.deepStrictEqual([runner.lastAnswer(now, 1), runner.lastAnswer(old, 1)], [answer, undefined]);
      // And back.
      await rename("other", "bd");
      await until("the old name", () => results.last?.uri === old.toString() || undefined);
      assert.deepStrictEqual([runner.lastAnswer(now, 1), runner.lastAnswer(old, 1)], [undefined, answer]);

      // T3503: a plot being worked out begins again.
      fs.rmSync(go);
      // T3970: the run's second program (`volar derivs`) told of itself too, which isn't the plot's program.
      fs.rmSync(`${slow}.pid`);
      const drawn: string[] = [];
      const draws = response.onDidDraw((d) => (d.input === "" ? 0 : drawn.push(d.title)));
      const plot = response.show(old, 1);
      await waiting();
      await rename("bd", "other");
      await waiting();
      fs.writeFileSync(go, "");
      assert.strictEqual(await plot, null);
      await until("the response panel", () => drawn.length > 0 || undefined);
      draws.dispose();
      assert.ok(
        drawn.every((title) => title.startsWith("other.avl, case 1")),
        drawn.join(),
      );

      // T3971: and so does one asked for when the file has gone and VS Code hasn't told of its new name yet.
      // Where it told before it closed the document, the next rename may do it the other way round.
      let names: [string, string] = ["other", "bd"];
      for (let asked = false, tries = 1; !asked; tries++, names = [names[1], names[0]]) {
        assert.ok(tries <= 10, "VS Code always tells of a rename first");
        const [from, to] = names;
        const order: string[] = [];
        let late: Thenable<unknown> | undefined;
        const closed = vscode.workspace.onDidCloseTextDocument((d) => {
          if (d.uri.toString() === at(`${from}.avl`).toString() && order.length === 0) {
            order.push("closed");
            late = response.show(d.uri, 1).then((a) => order.push(a === null ? "ended" : "answered"));
          }
        });
        const told = vscode.workspace.onDidRenameFiles(() => order.push("told"));
        const again: string[] = [];
        const redraws = response.onDidDraw((d) => (d.input === "" ? 0 : again.push(d.title)));
        await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(at(`${from}.avl`)));
        await rename(from, to);
        await until("the plot under its new name", () => again.length > 0 || undefined);
        await late;
        [closed, told, redraws].forEach((d) => d.dispose());
        asked = late !== undefined;
        assert.deepStrictEqual(order, asked ? ["closed", "told", "ended"] : ["told"]);
        assert.ok(
          again.every((title) => title.startsWith(`${to}.avl, case 1`)),
          again.join(),
        );
      }
    } finally {
      runner.cancel();
      fs.writeFileSync(go, "");
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    }
  });
  test("T1843: bd case 1's node holds its results; Derivatives scrolls to the ST table", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.tree && a.results);
    const { tree, results: rp } = a;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    await tree.refresh();
    await vscode.commands.executeCommand("volar.runCase", uri, 1);
    const cases = tree.getChildren().find((n) => n.id === "runcases");
    const first = cases === undefined ? undefined : tree.getChildren(cases).find((n) => n.id === "runcase/1");
    assert.ok(first, "bd's run case 1");
    const nodes = tree.getChildren(first).filter((n) => n.results !== undefined);
    assert.deepStrictEqual(
      nodes.map((n) => [n.label, n.results]),
      [
        ["Forces", "Forces and moments (FT)"],
        ["Derivatives", "Stability derivatives (ST)"],
      ],
    );
    for (const node of nodes.slice(0, 2)) {
      // What a click on the node runs.
      const command = tree.getTreeItem(node).command;
      assert.ok(command);
      const scrolled = new Promise<unknown>((resolve) => {
        const d = rp.onDidReport((r) => {
          if (r.type === "scrolled") {
            d.dispose();
            resolve(r);
          }
        });
      });
      assert.strictEqual(await vscode.commands.executeCommand(command.command, ...(command.arguments ?? [])), true);
      assert.deepStrictEqual(await scrolled, { type: "scrolled", title: node.results, found: true, unfolded: false });
    }
  });

  test("T1820: Open JSON shows the answer in an unsaved editor, or in the file it was saved to", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results);
    const rp = a.results;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    const named = (name: string) => path.join(folder.uri.fsPath, name);
    /** Press Open JSON: the editor it shows, once it is there. */
    const open = async () => {
      const opened = new Promise<string | undefined>((resolve) => {
        const d = rp.onDidReport((r) => {
          if (r.type === "opened") {
            d.dispose();
            resolve(r.path);
          }
        });
      });
      assert.ok(rp.press("open-json"));
      const file = await opened;
      const doc = vscode.window.activeTextEditor?.document;
      assert.ok(doc);
      assert.strictEqual(doc.uri.fsPath, file);
      assert.strictEqual(doc.languageId, "json");
      return doc;
    };
    const want = (stem: string) => JSON.parse(JSON.stringify(fixture(stem).result)) as unknown;
    await onPage(rp, () => vscode.commands.executeCommand("volar.runCase", uri, 1));
    const first = await open();
    assert.ok(first.isUntitled);
    assert.strictEqual(first.uri.fsPath, named("bd-case-1.volar-solve.json"));
    assert.deepStrictEqual(JSON.parse(first.getText()), want("bd"));
    // The solve schema explains its fields there.
    const where = first.getText().indexOf('"alpha"');
    assert.ok(where > 0);
    const at = first.positionAt(where + 2);
    const text = await until("the schema's hover", async () => {
      const hovers = await vscode.commands.executeCommand<vscode.Hover[]>("vscode.executeHoverProvider", first.uri, at);
      const all = hovers.flatMap((h) => h.contents.map((c) => (typeof c === "string" ? c : c.value))).join("\n");
      return all === "" ? undefined : all;
    });
    assert.match(text, /^The angle of attack, degrees/);
    // Again: the same editor, its text once.
    assert.strictEqual(await open(), first);
    assert.deepStrictEqual(JSON.parse(first.getText()), want("bd"));
    // An edited one is left alone.
    const edit = new vscode.WorkspaceEdit();
    edit.insert(first.uri, new vscode.Position(0, 0), "\n");
    assert.ok(await vscode.workspace.applyEdit(edit));
    const second = await open();
    assert.strictEqual(second.uri.fsPath, named("bd-case-1-2.volar-solve.json"));
    assert.ok(second.isUntitled && /^\r?\n/.test(first.getText()));
    // Another case, saved: its file, and an unsaved editor once the file is gone.
    await onPage(rp, () => vscode.commands.executeCommand("volar.runCase", uri, 2));
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-standin-"));
    const saved = vscode.Uri.file(path.join(dir, "mine.volar-solve.json"));
    assert.ok(await rp.saveJson(saved));
    const third = await open();
    assert.strictEqual(third.uri.toString(), saved.toString());
    assert.strictEqual(third.getText(), fs.readFileSync(saved.fsPath, "utf8"));
    // The file alone: Windows keeps the folder while VS Code watches it.
    fs.rmSync(saved.fsPath);
    const fourth = await open();
    assert.ok(fourth.isUntitled);
    assert.strictEqual(fourth.uri.fsPath, named("bd-case-2.volar-solve.json"));
    assert.deepStrictEqual(JSON.parse(fourth.getText()), want("bd-2"));
    // Where editors end their lines in CR LF, as on Windows: still the same editor.
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    const files = vscode.workspace.getConfiguration("files");
    await files.update("eol", "\r\n", vscode.ConfigurationTarget.Global);
    let fifth: vscode.TextDocument;
    try {
      fifth = await open();
      assert.ok(fifth.isUntitled && fifth.getText().includes("\r\n"));
      assert.strictEqual(await open(), fifth);
      assert.deepStrictEqual(JSON.parse(fifth.getText()), want("bd-2"));
    } finally {
      await files.update("eol", undefined, vscode.ConfigurationTarget.Global);
    }
    for (const doc of [first, second, third, fifth]) {
      await vscode.window.showTextDocument(doc);
      await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    }
    try {
      await removeFolder(dir);
    } catch {
      // Still watched: a temporary folder, left to the system.
    }
  });

  test("T1834: Show Modes on bd case 1, and its modes saved beside the run", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results);
    const rp = a.results;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.commands.executeCommand("volar.showModes", uri, 1);
    assert.strictEqual(rp.last?.case, 1);
    const modes = rp.current?.tables.find((t) => t.title === MODES_TABLE);
    assert.ok(modes, (rp.current?.tables ?? []).map((t) => t.title).join(", "));
    assert.strictEqual(modes.rows.length, 8);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-standin-"));
    const single = vscode.Uri.file(path.join(dir, "bd-case-1.volar-solve.json"));
    assert.strictEqual((await rp.saveJson(single))?.fsPath, single.fsPath);
    const want = JSON.parse(fs.readFileSync(path.join(FIXTURES, "bd-modes.json"), "utf8")).modes;
    assert.deepStrictEqual(
      JSON.parse(fs.readFileSync(path.join(dir, "bd-case-1.volar-modes.json"), "utf8")),
      JSON.parse(JSON.stringify(want)),
    );
    await removeFolder(dir);
  });

  test("T1835: Trim bd case 1 to CL 0.5: the heading names the target", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results);
    const rp = a.results;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    const answer = await vscode.commands.executeCommand<{ ok: boolean } | null>("volar.trim", uri, 1, 0.5);
    assert.strictEqual(answer?.ok, true);
    assert.strictEqual(rp.last?.case, 1);
    assert.strictEqual(rp.last?.trimCl, 0.5);
    assert.match(rp.current?.heading ?? "", /\(trimmed to CL 0\.5\)$/);
    assert.ok(
      rp.current?.tables.some((t) => t.title === "Stability derivatives (ST)"),
      (rp.current?.tables ?? []).map((t) => t.title).join(", "),
    );
  });

  test("T1836: Compare with Case 2 on bd case 1 shows the differences", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results);
    const rp = a.results;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.commands.executeCommand("volar.runCase", uri, 1);
    assert.strictEqual(rp.last?.case, 1);
    assert.strictEqual(await vscode.commands.executeCommand("volar.compareCase", 2), true);
    assert.strictEqual(rp.current?.comparedWith, 2);
    assert.strictEqual(rp.current?.compared, true);
    const changed = (rp.current?.tables ?? [])
      .flatMap((t) => t.diffs ?? [])
      .flat()
      .filter((d) => d !== "").length;
    assert.ok(changed >= 10, String(changed));
  });

  test("T1837: a run of vanilla colours the 3D view by strip cl", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.geometry && a.tree);
    const geometry = a.geometry;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "vanilla.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    await a.tree.refresh();
    const drawn = new Promise<void>((resolve) => {
      const d = geometry.onDidDraw((r) => {
        if (r.uri === uri.toString()) {
          d.dispose();
          resolve();
        }
      });
    });
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    const coloured = new Promise<ColouredReport>((resolve) => {
      const d = geometry.onDidColour((c) => {
        d.dispose();
        resolve(c);
      });
    });
    const answer = await vscode.commands.executeCommand<{ ok: boolean } | null>("volar.runCase", uri, 1);
    assert.strictEqual(answer?.ok, true);
    const c = await coloured;
    // As geometry.test.ts's T138 test, from the same fixture, now through the program.
    assert.strictEqual(c.quantity, "cl");
    assert.strictEqual(c.panels, 294);
    assert.strictEqual(c.min, -0.09183646212004226);
    assert.strictEqual(c.max, 1.3234354070366574);
  });

  test("T1841: a Run Case queued during Run All Cases answers with the program's answer", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.tree && a.results && a.runner);
    const tree = a.tree;
    const rp = a.results;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    await tree.refresh();
    const node = await until("bd's run cases", () =>
      tree.document?.toString() === uri.toString() && tree.currentRunCases !== undefined
        ? tree.getChildren().find((n) => n.id === "runcases")
        : undefined,
    );
    const ran: number[] = [];
    let queued: Thenable<{ ok: boolean } | null | undefined> | undefined;
    const sub = a.runner.onDidRun((e) => {
      ran.push(e.case);
      if (ran.length === 1) {
        queued = vscode.commands.executeCommand("volar.runCase", uri, 2);
      }
    });
    try {
      await onPage(rp, async () => {
        await vscode.commands.executeCommand<string>("volar.runAllCases", node);
        assert.strictEqual((await queued)?.ok, true);
      });
    } finally {
      sub.dispose();
    }
    assert.deepStrictEqual(ran, [1, 2, 2, 3, 4, 5, 6, 7]);
    // The queued run shows once the table is done; Back shows the table.
    assert.strictEqual(rp.last?.case, 2);
    const back = new Promise<void>((resolve) => {
      const d = rp.onDidReport((m) => {
        if (m.type === "back") {
          d.dispose();
          resolve();
        }
      });
    });
    assert.ok(rp.press("back"));
    await back;
    const table = rp.current?.tables[0];
    assert.strictEqual(table?.title, "All cases");
    assert.deepStrictEqual(
      table.rows.map((r) => r[0]),
      ["1", "2", "3", "4", "5", "6", "7"],
    );
    assert.deepStrictEqual(
      (table.notes ?? []).map((n) => typeof n === "string"),
      [false, false, true, true, true, true, true],
    );
  });

  test("T1842: Run Failed Cases reruns only bd's failed cases and keeps the rest", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.results && a.runner);
    const rp = a.results;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    // Cases 3-7 failed. The table's own file (drive letters on Windows as
    // the tree gave them).
    await vscode.commands.executeCommand("volar.runAllCases", vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl")));
    const of = rp.current?.allCasesOf;
    assert.ok(of !== undefined && of.endsWith("bd.avl"), String(of));
    const ran: number[] = [];
    const sub = a.runner.onDidRun((e) => ran.push(e.case));
    try {
      await vscode.commands.executeCommand<string>("volar.runFailedCases", vscode.Uri.parse(of));
    } finally {
      sub.dispose();
    }
    assert.deepStrictEqual(ran, [3, 4, 5, 6, 7]);
    const table = rp.current?.tables[0];
    assert.strictEqual(table?.title, "All cases");
    assert.deepStrictEqual(
      table.rows.map((r) => r[0]),
      ["1", "2", "3", "4", "5", "6", "7"],
    );
    assert.match(rp.current?.heading ?? "", /0 of 5 failed cases solved$/);
  });

  test("T1839: Show summary draws the stand-in's summary and its failed rows", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const a = await ext.activate();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-standin-sweep-")));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(
      file.fsPath,
      '[sweep]\nmodel = "vanilla.avl"\n\n[[parameter]]\npath = "alpha"\nvalues = [0, 2, 4]\n\n[output]\ncsv = "stand-in.csv"\n',
    );
    fs.writeFileSync(path.join(dir, "stand-in.csv"), "alpha,CL,CD,error\n");
    const doc = await vscode.workspace.openTextDocument(file);
    const report = (want: string) =>
      new Promise<{ type: string; uri?: string; rows?: number; caption?: string }>((resolve) => {
        const d = editor.onDidReport((r) => {
          if (r.type === want && "uri" in r && r.uri === file.toString()) {
            d.dispose();
            resolve(r);
          }
        });
      });
    const drawn = report("drawn");
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    const summarised = report("summarised");
    assert.strictEqual(await editor.showSummary(doc), true);
    const s = await summarised;
    assert.strictEqual(s.caption, "stand-in.csv: 4 solved, 2 failed (rows 3, 6)");
    assert.strictEqual(s.rows, 2);
    // T1840: Rerun failed, completing the CSV: the program's counts, and the
    // summary has no failed rows after it.
    assert.strictEqual(await editor.completeCsv(doc), undefined);
    const after = (await editor.sweepSummary(doc)) as { summary: { failed: number; failed_rows: number[] } };
    assert.deepStrictEqual([after.summary.failed, after.summary.failed_rows], [0, []]);
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
  });

  // T2570: after Run Sweep's terminal command, one message with the points
  // solved and failed and a button that opens the CSV; the exit code of a
  // run that fails. The program in the terminal writes the CSV, and the
  // stand-in answers its summary.
  test("Run Sweep says when it is done", async function () {
    if (process.platform !== "linux") {
      this.skip();
    }
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-done-"));
    const program = path.join(dir, "volar");
    // By its path: a server that starts after the setting below has this
    // program itself as its VOLAR_CLI.
    const standIn = process.env.VOLAR_CLI;
    assert.ok(standIn !== undefined && standIn !== program);
    const write = (body: string) =>
      fs.writeFileSync(
        program,
        `#!/bin/sh\n[ "$2" = --summary ] && exec "${standIn}" "$@"\necho "$@" > args.txt\n${body}\n`,
        {
          mode: 0o755,
        },
      );
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(
      file.fsPath,
      '[sweep]\nmodel = "vanilla.avl"\n\n[[parameter]]\npath = "alpha"\nvalues = [0, 2]\n\n[output]\ncsv = "stand-in.csv"\n',
    );
    const config = vscode.workspace.getConfiguration("volar");
    const before = vscode.window.terminals.length;
    const said: string[][] = [];
    const { showInformationMessage, showWarningMessage, showErrorMessage } = vscode.window;
    const asked: unknown[][] = [];
    const question = ["VOLAR: stand-in.csv exists already. Replace it?", { modal: true }, "Replace"];
    let answer: string | undefined;
    let replace: string | undefined = "Replace";
    const say =
      (kind: string) =>
      (...words: unknown[]) => {
        // T2573: the question before a run, apart from the message after it.
        if (typeof words[1] === "object") {
          asked.push(words);
          return Promise.resolve(replace);
        }
        said.push([kind, ...words.map(String)]);
        return Promise.resolve(answer);
      };
    Object.assign(vscode.window, {
      showInformationMessage: say("info"),
      showWarningMessage: say("warning"),
      showErrorMessage: say("error"),
    });
    const run = async () => {
      assert.strictEqual(await vscode.commands.executeCommand("volar.runSweep", file), true);
      return until("the message", () => (said.length > 0 ? said.splice(0) : undefined));
    };
    try {
      await config.update("cliPath", program, vscode.ConfigurationTarget.Global);
      write("printf 'alpha,CL,error\\n' > stand-in.csv");
      assert.deepStrictEqual(await run(), [
        ["warning", "VOLAR: 6 points: 4 solved, 2 failed; wrote stand-in.csv.", "Open CSV"],
      ]);
      assert.deepStrictEqual(asked, [], "no question without a CSV");
      assert.strictEqual(fs.readFileSync(path.join(dir, "args.txt"), "utf8"), `sweep ${file.fsPath}\n`);
      write("printf 'alpha,CL,error\\n# rerun\\n' > stand-in.csv");
      answer = "Open CSV";
      assert.deepStrictEqual(await run(), [
        ["info", "VOLAR: 6 points: 6 solved, 0 failed; wrote stand-in.csv.", "Open CSV"],
      ]);
      await until("the CSV's editor", () =>
        vscode.window.activeTextEditor?.document.uri.fsPath === path.join(dir, "stand-in.csv") ? true : undefined,
      );
      // T2573: the CSV is there now: asked, and replaced with --force.
      assert.deepStrictEqual(asked.splice(0), [question]);
      assert.strictEqual(fs.readFileSync(path.join(dir, "args.txt"), "utf8"), `sweep ${file.fsPath} --force\n`);
      write("exit 4");
      assert.deepStrictEqual(await run(), [["error", "VOLAR: Run Sweep failed (exit code 4); its terminal says why."]]);
      assert.deepStrictEqual(asked.splice(0), [question]);
      // Not replaced: no terminal.
      replace = undefined;
      const count = vscode.window.terminals.length;
      assert.strictEqual(await vscode.commands.executeCommand("volar.runSweep", file), false);
      assert.deepStrictEqual(asked, [question]);
      assert.strictEqual(vscode.window.terminals.length, count);
    } finally {
      Object.assign(vscode.window, { showInformationMessage, showWarningMessage, showErrorMessage });
      await config.update("cliPath", undefined, vscode.ConfigurationTarget.Global);
      vscode.window.terminals.slice(before).forEach((t) => t.dispose());
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await removeFolder(dir);
    }
  });
});
