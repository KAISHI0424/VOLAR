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
import { removeFolder } from "./folders";
import { quickFixes } from "./code-actions";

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
      // T3850: a section polars file gets the note too.
      const side = path.join(dir, "side.polars");
      fs.writeFileSync(side, Buffer.from("# gr\u00f6\u00dfte\n", "latin1"));
      const polars = await vscode.workspace.openTextDocument(side);
      await vscode.window.showTextDocument(polars);
      const { file, doc } = await open("latin1", "plane.avl");
      for (let k = 0; k < 100 && !a.latin1.noted(doc.uri); k++) {
        await new Promise((r) => setTimeout(r, 50));
      }
      assert.ok(a.latin1.noted(doc.uri), "the note came");
      assert.ok(a.latin1.noted(polars.uri), "and the one of the polars file");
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
      await removeFolder(dir);
    }
  });

  test("T3847: a quick fix saves the Latin-1 one of a model and its run case file as UTF-8", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.client, "the server is running");
    const accents = path.resolve(__dirname, "..", "..", "..", "..", "tests", "data", "accents");
    const until = async (what: string, there: () => boolean) => {
      for (let k = 0; k < 200 && !there(); k++) {
        await new Promise((r) => setTimeout(r, 50));
      }
      assert.ok(there(), what);
    };
    for (const wrong of ["plane.run", "plane.avl"]) {
      const right = wrong === "plane.run" ? "plane.avl" : "plane.run";
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-utf8-"));
      try {
        const at = (name: string) => path.join(dir, name);
        fs.copyFileSync(path.join(accents, "latin1", wrong), at(wrong));
        fs.copyFileSync(path.join(accents, "utf8", right), at(right));
        fs.copyFileSync(path.join(accents, "utf8", "rumpf.dat"), at("rumpf.dat"));
        const letters = fs.readFileSync(at(wrong)).toString("latin1");
        const kept = fs.readFileSync(at(right));
        // Both are open; the Latin-1 one reads as such.
        const lost = await vscode.workspace.openTextDocument(at(wrong));
        await vscode.window.showTextDocument(lost);
        assert.strictEqual(await a.latin1.reopen(lost), true);
        const run = await vscode.workspace.openTextDocument(at("plane.run"));
        const editor = await vscode.window.showTextDocument(run);
        const mark = () => vscode.languages.getDiagnostics(run.uri).find((d) => d.message.includes("saved as"));
        await until(`${wrong}: the mark`, () => mark() !== undefined);
        const range = mark()?.range ?? editor.selection;
        const actions = await quickFixes(run.uri, range);
        const fixes = actions.filter((c) => c.title.startsWith("Save "));
        assert.deepStrictEqual(
          fixes.map((c) => c.title),
          [`Save ${wrong} as UTF-8`],
        );
        const command = fixes[0].command;
        assert.ok(command);
        const fix = () => vscode.commands.executeCommand<boolean>(command.command, ...(command.arguments ?? []));

        // With changes in its editor the file stays as it is.
        const other = await vscode.window.showTextDocument(lost);
        await other.edit((e) => e.insert(new vscode.Position(0, 0), "x"));
        assert.strictEqual(await fix(), false);
        assert.strictEqual(fs.readFileSync(at(wrong)).toString("latin1"), letters);
        await vscode.commands.executeCommand("workbench.action.files.revert");
        assert.ok(mark(), "the mark is still there");

        assert.strictEqual(await fix(), true);
        assert.strictEqual(fs.readFileSync(at(wrong), "utf8"), letters);
        assert.deepStrictEqual(fs.readFileSync(at(right)), kept);
        await until(`${wrong}: no mark`, () => mark() === undefined);
        assert.strictEqual(lost.getText(), letters);
        // It is saved in UTF-8 from now on, and the command leaves it alone.
        const again = await vscode.window.showTextDocument(lost);
        await again.edit((e) => e.insert(new vscode.Position(0, 0), "\u00c4"));
        assert.ok(await lost.save());
        assert.strictEqual(fs.readFileSync(at(wrong), "utf8"), `\u00c4${letters}`);
        assert.strictEqual(await fix(), true);
        assert.strictEqual(fs.readFileSync(at(wrong), "utf8"), `\u00c4${letters}`);
      } finally {
        await vscode.commands.executeCommand("workbench.action.closeAllEditors");
        await removeFolder(dir);
      }
    }
  });

  test("T3849: a name with a lost letter gets Reopen as Latin-1", async () => {
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.client, "the server is running");
    const latin1 = path.resolve(__dirname, "..", "..", "..", "..", "tests", "data", "accents", "latin1");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-lost-"));
    try {
      for (const name of ["plane.avl", "plane.run", "rumpf.dat"]) {
        fs.copyFileSync(path.join(latin1, name), path.join(dir, name));
      }
      const run = await vscode.workspace.openTextDocument(path.join(dir, "plane.run"));
      await vscode.window.showTextDocument(run);
      const marks = () => vscode.languages.getDiagnostics(run.uri).filter((d) => d.message.includes("unrecognized"));
      const until = async (what: string, there: () => boolean) => {
        for (let k = 0; k < 200 && !there(); k++) {
          await new Promise((r) => setTimeout(r, 50));
        }
        assert.ok(there(), what);
      };
      await until("the marks", () => marks().length > 0);
      const actions = await quickFixes(run.uri, marks()[0].range);
      const fixes = actions.filter((c) => /^(Change|Reopen|Save) /.test(c.title));
      assert.deepStrictEqual(
        fixes.map((c) => c.title),
        ["Reopen as Latin-1"],
      );
      const command = fixes[0].command;
      assert.ok(command);
      const done = await vscode.commands.executeCommand(command.command, ...(command.arguments ?? []));
      assert.strictEqual(done, true);
      assert.strictEqual(run.getText(), fs.readFileSync(run.fileName).toString("latin1"));
      await until("no marks", () => marks().length === 0);
    } finally {
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await removeFolder(dir);
    }
  });

  // T3957: the quick fixes that change every run case in one edit.
  test("a quick fix for every run case takes all its marks away, and one Undo takes it back", async function () {
    this.timeout(120000);
    const a = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(a?.client, "the server is running");
    const runs = path.resolve(__dirname, "..", "..", "..", "..", "reference", "avl-3.52", "runs");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-every-"));
    const without = (lines: RegExp) => (text: string) => text.replace(lines, "");
    const changes = [
      {
        name: "bd",
        change: without(/^ (mass|Ixx|Iyy|Izz) .*\r?\n/gm),
        mark: "which `volar modes` needs;",
        marks: 7,
        title: "Add what 7 run cases lack for their modes from bd.mass",
      },
      {
        name: "bd",
        change: without(/^ X_cg .*\r?\n/gm),
        mark: "has no X_cg line;",
        marks: 7,
        title: "Add what 7 run cases lack from the .avl file",
      },
      // One mark, for the whole file.
      {
        name: "supra",
        change: (text: string) => text,
        mark: "not supra.mass's",
        marks: 1,
        title: "Put the masses of supra.mass in every run case, as MSET 0 does",
      },
    ];
    const until = async (what: string, there: () => boolean) => {
      for (let k = 0; k < 400 && !there(); k++) {
        await new Promise((r) => setTimeout(r, 50));
      }
      assert.ok(there(), what);
    };
    try {
      for (const [k, { name, change, mark, marks, title }] of changes.entries()) {
        const own = path.join(dir, String(k));
        fs.mkdirSync(own);
        for (const ending of ["avl", "mass", "run"]) {
          fs.copyFileSync(path.join(runs, `${name}.${ending}`), path.join(own, `${name}.${ending}`));
        }
        const file = path.join(own, `${name}.run`);
        fs.writeFileSync(file, change(fs.readFileSync(file, "utf8")));
        const doc = await vscode.workspace.openTextDocument(file);
        await vscode.window.showTextDocument(doc);
        const text = doc.getText();
        const found = () => vscode.languages.getDiagnostics(doc.uri).filter((d) => d.message.includes(mark));
        await until(`${title}: ${marks} marks`, () => found().length === marks);
        const actions = await quickFixes(doc.uri, found()[marks - 1].range);
        const edit = actions.find((c) => c.title === title)?.edit;
        assert.ok(edit, `${title}: among ${actions.map((c) => c.title).join(" | ")}`);
        assert.strictEqual(await vscode.workspace.applyEdit(edit), true);
        await until(`${title}: no mark`, () => found().length === 0);
        assert.notStrictEqual(doc.getText(), text);
        await vscode.commands.executeCommand("undo");
        assert.strictEqual(doc.getText(), text);
        await until(`${title}: the marks again`, () => found().length === marks);
        await vscode.commands.executeCommand("workbench.action.files.revert");
        await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
      }
    } finally {
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await removeFolder(dir);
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
