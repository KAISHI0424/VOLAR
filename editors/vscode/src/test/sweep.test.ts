// T1616: the sweep editor in a real VS Code: a *.sweep.toml file opens in
// it and its form is drawn; a form change edits the document exactly as
// volar/sweepEdit says; a change the parser refuses changes nothing and
// returns its message. T1741: the "..." file pickers set their key.

import * as assert from "assert";
import { execFileSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { assertCopied, assertPictureOf, unlike } from "./png";
import { removeFolder } from "./folders";
import type { ShownPlot } from "../panels/save-plot";
import type { SweepEditorProvider, SweepReport } from "../panels/sweep";

const TEXT = `# a sweep (this comment stays)
[sweep]
model = "vanilla.avl"

[[parameter]]
path = "alpha"
values = [0, 2, 4]
`;

async function api(): Promise<VolarApi> {
  const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
  assert.ok(ext);
  return ext.activate();
}

function next(
  event: vscode.Event<SweepReport>,
  ok: (r: SweepReport) => boolean,
  ms = 30000,
  what = "the sweep editor",
): Promise<SweepReport> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      sub.dispose();
      reject(new Error(`timed out waiting for ${what}`));
    }, ms);
    const sub = event((r) => {
      if (ok(r)) {
        clearTimeout(timer);
        sub.dispose();
        resolve(r);
      }
    });
  });
}

/** T3563: the plot that the editor of `doc` shows. */
async function plotOnShow(editor: SweepEditorProvider, doc: vscode.TextDocument): Promise<ShownPlot> {
  const uri = doc.uri.toString();
  const shown = next(editor.onDidReport, (r) => r.type === "shown" && r.uri === uri, 30_000, "the plot on show");
  editor.askShown(doc);
  const show = await shown;
  assert.ok(show.type === "shown");
  return show;
}

/** T3563: checks that the picture that "Save plot" writes is the plot that the editor of `doc` shows, pixel by pixel. */
async function assertAsShown(editor: SweepEditorProvider, doc: vscode.TextDocument): Promise<void> {
  const uri = doc.uri.toString();
  const file = vscode.Uri.file(path.join(os.tmpdir(), `volar-sweep-shown-${process.pid}.png`));
  const saved = next(editor.onDidReport, (r) => r.type === "plot-saved" && r.uri === uri, 30_000, "the picture");
  assert.strictEqual(editor.savePlot(doc, file), true);
  await saved;
  const picture = fs.readFileSync(file.fsPath);
  fs.rmSync(file.fsPath);
  assert.strictEqual(unlike(picture, await plotOnShow(editor, doc)), 0);
}

suite("sweep editor", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  test("opens, draws the form and applies form changes", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT);
    const doc = await vscode.workspace.openTextDocument(file);
    assert.strictEqual(doc.languageId, "volar-sweep");
    const drawn = next(editor.onDidReport, (r) => r.type === "drawn" && r.uri === file.toString());
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    const r = await drawn;
    assert.ok(r.type === "drawn" && r.fields > 5, JSON.stringify(r));

    const error = await editor.applyChange(doc, {
      op: "setParameterValues",
      index: 0,
      values: { kind: "list", values: [-2, 0.5, 4] },
    });
    assert.strictEqual(error, undefined);
    assert.strictEqual(doc.getText(), TEXT.replace("values = [0, 2, 4]", "values = [-2, 0.5, 4]"));

    const before = doc.getText();
    const refused = await editor.applyChange(doc, {
      op: "setParameterValues",
      index: 0,
      values: { kind: "list", values: [] },
    });
    assert.ok(refused !== undefined && /^line 7: /.test(refused), refused);
    assert.strictEqual(doc.getText(), before);
  });
  test("T2956, T2968: the form's tab has a name of its own, and opens again when its file is renamed", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-tab-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT);
    /** Whether `input` is a tab's of the folder; a test before this one may have left others open. */
    const ours = (input: unknown): input is vscode.TabInputText | vscode.TabInputCustom =>
      (input instanceof vscode.TabInputText || input instanceof vscode.TabInputCustom) &&
      input.uri.path.includes(path.basename(dir));
    /** The folder's tabs: their names, and whether each is the form. */
    const tabs = (): [string, boolean][] =>
      vscode.window.tabGroups.all
        .flatMap((g) => g.tabs)
        .filter(({ input }) => ours(input))
        .map(({ input, label }) => [label, input instanceof vscode.TabInputCustom]);
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(file));
    const drawnOf = (uri: vscode.Uri): Promise<unknown> =>
      next(editor.onDidReport, (r) => r.type === "drawn" && r.uri === uri.toString());
    let drawn = drawnOf(file);
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    assert.deepStrictEqual(tabs().sort(), [
      ["VOLAR Sweep: t.sweep.toml", true],
      ["t.sweep.toml", false],
    ]);
    const both = (name: string) => [
      [`VOLAR Sweep: ${name}`, true],
      [name, false],
    ];
    const rename = async (from: vscode.Uri, to: vscode.Uri) => {
      const edit = new vscode.WorkspaceEdit();
      edit.renameFile(from, to);
      assert.ok(await vscode.workspace.applyEdit(edit));
    };
    const until = async (want: unknown) => {
      const end = Date.now() + 10_000;
      while (JSON.stringify(tabs().sort()) !== JSON.stringify(want) && Date.now() < end) {
        await new Promise((r) => setTimeout(r, 50));
      }
      assert.deepStrictEqual(tabs().sort(), want);
      // The form is the one on show.
      const shown = vscode.window.tabGroups.activeTabGroup.activeTab;
      assert.ok(shown?.input instanceof vscode.TabInputCustom, shown?.label);
    };
    // With the text open too, both follow the name.
    const renamed = vscode.Uri.file(path.join(dir, "u.sweep.toml"));
    drawn = drawnOf(renamed);
    await rename(file, renamed);
    await drawn;
    await until(both("u.sweep.toml"));
    // The form alone stays alone (VS Code opens a renamed file as text).
    const texts = vscode.window.tabGroups.all
      .flatMap((g) => g.tabs)
      .filter(({ input }) => ours(input) && input instanceof vscode.TabInputText);
    assert.ok(await vscode.window.tabGroups.close(texts));
    // Longer than the two tabs of one file take to close in a rename.
    await new Promise((r) => setTimeout(r, 1200));
    drawn = drawnOf(file);
    await rename(renamed, file);
    await drawn;
    await until([["VOLAR Sweep: t.sweep.toml", true]]);
    // Undone, from the text in a second column (VS Code gives the first the focus then).
    await vscode.window.showTextDocument(file, { viewColumn: vscode.ViewColumn.Two });
    drawn = drawnOf(renamed);
    await vscode.commands.executeCommand("undo");
    await drawn;
    await until(both("u.sweep.toml"));
    const columns = vscode.window.tabGroups.all.map((g) => g.tabs.filter(({ input }) => ours(input)));
    assert.deepStrictEqual(
      columns.map((column) => column.map(({ label }) => label)),
      [["VOLAR Sweep: u.sweep.toml"], ["u.sweep.toml"]],
    );
    assert.deepStrictEqual(fs.readdirSync(dir), ["u.sweep.toml"]);
    await vscode.window.tabGroups.close(columns[1]);
    // Its folder renamed.
    const moved = vscode.Uri.file(`${dir}-moved`);
    drawn = drawnOf(vscode.Uri.joinPath(moved, "u.sweep.toml"));
    await rename(vscode.Uri.file(dir), moved);
    await drawn;
    await until([["VOLAR Sweep: u.sweep.toml", true]]);
    // A name that is no sweep file's is VS Code's to show.
    await rename(vscode.Uri.joinPath(moved, "u.sweep.toml"), vscode.Uri.joinPath(moved, "u.toml"));
    await new Promise((r) => setTimeout(r, 500));
    assert.deepStrictEqual(tabs(), [["u.toml", false]]);
  });

  test("T1741: a picked file sets its key, named relative to the sweep file", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-pick-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT);
    const doc = await vscode.workspace.openTextDocument(file);
    const model = vscode.Uri.file(path.join(dir, "b737.avl"));
    assert.strictEqual(await editor.pickFile(doc, "model", model), undefined);
    assert.strictEqual(doc.getText(), TEXT.replace('model = "vanilla.avl"', 'model = "b737.avl"'));
    const mass = vscode.Uri.file(path.join(dir, "sub", "b737.mass"));
    assert.strictEqual(await editor.pickFile(doc, "mass", mass), undefined);
    assert.strictEqual(
      doc.getText(),
      TEXT.replace('model = "vanilla.avl"\n', 'model = "b737.avl"\nmass = "sub/b737.mass"\n'),
    );
    // T2994: the section polars, then an option that goes when they do.
    const plain = doc.getText();
    const side = vscode.Uri.file(path.join(dir, "sub", "wing.polars"));
    assert.strictEqual(await editor.pickFile(doc, "polars", side), undefined);
    const polars = { op: "setPolars", file: "sub/wing.polars", karman_tsien: null, wave_drag: 0.87 };
    assert.strictEqual(await editor.applyChange(doc, polars), undefined);
    assert.strictEqual(
      doc.getText().replace('polars = "sub/wing.polars"\nwave_drag = 0.87\n', ""),
      plain,
      "the two lines and nothing else",
    );
    assert.notStrictEqual(doc.getText(), plain);
    assert.strictEqual(await editor.applyChange(doc, { ...polars, file: null }), undefined);
    assert.strictEqual(doc.getText(), plain);
    const before = doc.getText();
    assert.strictEqual(await editor.pickFile(doc, "case", model), "no file to pick for case");
    assert.strictEqual(doc.getText(), before);
  });
  test("T2771: the button under Rate terms names the lag pairs", async () => {
    const editor = (await api()).sweepEditor;
    assert.ok(editor, "the server is running");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-lag-"));
    const folder = vscode.workspace.workspaceFolders?.[0].uri.fsPath ?? "";
    fs.copyFileSync(path.join(folder, "b737.avl"), path.join(dir, "b737.avl"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    const text = `${TEXT.replace("vanilla", "b737")}\n[output]\ncolumns = ["roll.re"]\nrate_terms = true\n`;
    fs.writeFileSync(file.fsPath, text);
    const doc = await vscode.workspace.openTextDocument(file);
    // T3930: the form of a text after version `after`, not one still on its way.
    const drawn = (after = 0) =>
      next(editor.onDidReport, (r) => r.type === "drawn" && r.uri === file.toString() && r.version > after);
    const first = drawn();
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await first;
    const again = drawn(doc.version);
    editor.pressFill(doc);
    await again;
    const paired = `${text}lag_pairs = ["Wing:Stab", "Wing:Fin"]\n`;
    assert.strictEqual(doc.getText(), paired);
    // T3091: a misspelt column has one too, that spells it right.
    const wrong = new vscode.WorkspaceEdit();
    const at = doc.positionAt(paired.indexOf("roll.re"));
    wrong.replace(file, new vscode.Range(at, at.translate(0, "roll.re".length)), "rol.re");
    const misspelt = drawn(doc.version);
    await vscode.workspace.applyEdit(wrong);
    await misspelt;
    const right = drawn(doc.version);
    editor.pressFill(doc);
    await right;
    assert.strictEqual(doc.getText(), paired);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });
  test("T1742: a CSV save target sets [output] csv to its relative name", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-csv-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT);
    const doc = await vscode.workspace.openTextDocument(file);
    assert.strictEqual(await editor.pickFile(doc, "csv", null), undefined, "a cancelled dialog");
    assert.strictEqual(doc.getText(), TEXT);
    const csv = vscode.Uri.file(path.join(dir, "out", "alpha.csv"));
    assert.strictEqual(await editor.pickFile(doc, "csv", csv), undefined);
    assert.strictEqual(doc.getText(), `${TEXT}\n[output]\ncsv = "out/alpha.csv"\n`);
  });
  test("T1744: Open opens the named file; a missing one opens nothing", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-open-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT);
    fs.mkdirSync(path.join(dir, "sub"));
    const model = path.join(dir, "sub", "vanilla.avl");
    fs.writeFileSync(model, "Vanilla\n");
    const doc = await vscode.workspace.openTextDocument(file);
    assert.strictEqual(await editor.openFile(doc, "sub/vanilla.avl"), undefined);
    const shown = vscode.window.activeTextEditor;
    assert.ok(shown);
    assert.strictEqual(shown.document.uri.fsPath, vscode.Uri.file(model).fsPath);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    const refused = await editor.openFile(doc, "missing.avl");
    assert.ok(refused !== undefined && refused.startsWith("missing.avl: "), refused);
    assert.strictEqual(await editor.openFile(doc, "sub"), "sub: not a file");
    assert.strictEqual(await editor.openFile(doc, " "), "no file named");
    // VS Code itself opens the files that earlier tests changed and left unsaved, at a time of its own.
    const opened = vscode.window.tabGroups.all
      .flatMap((g) => g.tabs)
      .map((t) => (t.input instanceof vscode.TabInputText ? t.input.uri.fsPath : t.label))
      .filter((p) => p.includes(path.basename(dir)) || p === "missing.avl" || p === "sub");
    assert.deepStrictEqual(opened, []);
  });
  test("T1748: Preview points asks the server for the first points", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-points-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT);
    const doc = await vscode.workspace.openTextDocument(file);
    assert.deepStrictEqual(await a.sweepEditor.previewPoints(doc), {
      parameters: ["alpha"],
      total: 3,
      points: [[0], [2], [4]],
      // T1892: the groups of points that share a geometry and a design set.
      geometries: 1,
      design_sets: 1,
    });
  });
  test("T3112: the form says from the start which files the sweep reads", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-reads-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT);
    const runs = path.join(vscode.workspace.workspaceFolders?.[0].uri.fsPath ?? "", "vanilla");
    fs.copyFileSync(`${runs}.avl`, path.join(dir, "vanilla.avl"));
    // The run file beside the model is taken without the sweep naming it.
    fs.copyFileSync(`${runs}.run`, path.join(dir, "vanilla.run"));
    const doc = await vscode.workspace.openTextDocument(file);
    const line = (want: string | null) =>
      next(
        editor.onDidReport,
        (r) => r.type === "drawn" && r.uri === file.toString() && r.reads === want,
        30_000,
        `the line "${want}"`,
      );
    const opened = line("Reads model vanilla.avl, mass none, run vanilla.run, run case 1");
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await opened;
    const second = line("Reads model vanilla.avl, mass none, run vanilla.run, run case 2");
    const set = { op: "set", table: "sweep", key: "case", value: 2 };
    assert.strictEqual(await editor.applyChange(doc, set), undefined);
    await second;
    // A file that does not parse has no form, and no line.
    const none = line(null);
    const edit = new vscode.WorkspaceEdit();
    edit.insert(file, new vscode.Position(0, 0), "[[\n");
    assert.ok(await vscode.workspace.applyEdit(edit));
    await none;
  });
  test("T3508: the open form takes the new name of its model, and its results stay", async () => {
    const { sweepEditor: editor } = await api();
    assert.ok(editor, "the server is running");
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-model-")));
    const at = (name: string) => vscode.Uri.file(path.join(dir, name));
    const file = at("t.sweep.toml");
    const text = `${TEXT}\n[output]\ncolumns = ["CL"]\ncsv = "out.csv"\n`;
    fs.writeFileSync(file.fsPath, text);
    fs.writeFileSync(at("out.csv").fsPath, "alpha,CL,error\n0,0.18,\n2,0.35,\n4,0.53,\n");
    const runs = vscode.workspace.workspaceFolders?.[0].uri.fsPath ?? "";
    for (const name of ["vanilla.avl", "vanilla.run"]) {
      fs.copyFileSync(path.join(runs, name), at(name).fsPath);
    }
    const doc = await vscode.workspace.openTextDocument(file);
    // What the form says last, for as long as it takes.
    let reads: string | null = "";
    let rows = -1;
    const sub = editor.onDidReport((r) => {
      if (r.uri === file.toString()) {
        reads = r.type === "drawn" ? r.reads : reads;
        rows = r.type === "results-shown" ? r.rows : rows;
      }
    });
    const until = async (what: string, ok: () => boolean) => {
      for (const end = Date.now() + 30_000; !ok(); await new Promise((r) => setTimeout(r, 20))) {
        assert.ok(Date.now() < end, `timed out waiting for ${what}: ${reads}, ${rows} rows`);
      }
    };
    const line = (name: string) => `Reads model ${name}.avl, mass none, run ${name}.run, run case 1`;
    try {
      await vscode.commands.executeCommand("volar.openSweepEditor", file);
      await until("the form", () => reads === line("vanilla"));
      assert.strictEqual(await editor.showResults(doc), true);
      await until("the results", () => rows === 3);
      const points = await editor.previewPoints(doc);
      for (const [from, to] of [
        ["vanilla", "second"],
        ["second", "vanilla"],
      ]) {
        const edit = new vscode.WorkspaceEdit();
        edit.renameFile(at(`${from}.avl`), at(`${to}.avl`));
        assert.ok(await vscode.workspace.applyEdit(edit));
        await until(`the form with ${to}.avl`, () => reads === line(to));
        // As it stays, once every file's change has been seen.
        await new Promise((r) => setTimeout(r, 1000));
        assert.deepStrictEqual([reads, rows], [line(to), 3]);
        assert.strictEqual(doc.getText(), text.replace("vanilla.avl", `${to}.avl`));
        assert.deepStrictEqual(await editor.previewPoints(doc), points);
        assert.strictEqual((await editor.sweepResults(doc)).text, fs.readFileSync(at("out.csv").fsPath, "utf8"));
      }
    } finally {
      sub.dispose();
    }
  });
  test("T3231: the form follows the files beside a model in another folder", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-beside-"));
    const beside = path.join(dir, "models");
    fs.mkdirSync(beside);
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT.replace('"vanilla.avl"', '"models/vanilla.avl"'));
    const runs = path.join(vscode.workspace.workspaceFolders?.[0].uri.fsPath ?? "", "vanilla");
    fs.copyFileSync(`${runs}.avl`, path.join(beside, "vanilla.avl"));
    const reads = (ok: (line: string) => boolean, what: string) =>
      next(
        editor.onDidReport,
        (r) => r.type === "drawn" && r.uri === file.toString() && r.reads !== null && ok(r.reads),
        30_000,
        what,
      );
    const without = (line: string) => line.endsWith("run none, run case 1");
    const opened = reads(without, "no run file");
    const doc = await vscode.workspace.openTextDocument(file);
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await opened;
    const previewed = next(editor.onDidReport, (r) => r.type === "previewed" && r.uri === file.toString());
    assert.strictEqual(await editor.showPoints(doc), true);
    await previewed;
    // Each redraw keeps the points listed.
    const kept = () => next(editor.onDidReport, (r) => r.type === "previewed" && r.uri === file.toString());
    const made = reads((line) => /models[\\/]vanilla\.run, run case 1$/.test(line), "the run file made");
    const keptOnce = kept();
    fs.copyFileSync(`${runs}.run`, path.join(beside, "vanilla.run"));
    await made;
    const points = await keptOnce;
    assert.ok(points.type === "previewed" && points.rows === 3);
    const gone = reads(without, "the run file deleted");
    const keptTwice = kept();
    fs.rmSync(path.join(beside, "vanilla.run"));
    await gone;
    await keptTwice;
  });
  test("T2928: a table wider than the sweep editor scrolls on its own", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-wide-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    const names = Array.from({ length: 40 }, (_, k) => `Wing.section${k + 1}.chord`);
    const more = names.map((n) => `\n[[parameter]]\npath = "${n}"\nvalues = [1]\n`).join("");
    fs.writeFileSync(file.fsPath, TEXT + more);
    const doc = await vscode.workspace.openTextDocument(file);
    assert.strictEqual(await editor.showPoints(doc), false, "no editor open yet");
    const drawn = next(editor.onDidReport, (r) => r.type === "drawn" && r.uri === file.toString());
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    const previewed = next(editor.onDidReport, (r) => r.type === "previewed" && r.uri === file.toString());
    assert.strictEqual(await editor.showPoints(doc), true);
    const r = await previewed;
    assert.ok(r.type === "previewed");
    assert.deepStrictEqual([r.rows, r.beyond], [3, 0]);
    // T2929: at the table's far right its first column, the point's number, is still at the box's edge.
    assert.ok(r.farRight[0] > 1000, `${r.farRight[0]} pixels to the right`);
    assert.ok(r.farRight[1] <= 0 && r.farRight[1] >= -1, `${r.farRight[1]} pixels from the edge`);
    // T3699: a shade at each side that hides columns.
    assert.deepStrictEqual(r.farRight[2], ["right: shade", "left right: shade", "left: shade"]);
  });
  test("T1771: Show summary says why there is none until the CSV is written", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-summary-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncsv = "out.csv"\n`);
    const doc = await vscode.workspace.openTextDocument(file);
    const csv = path.join(dir, "out.csv");
    const before = (await a.sweepEditor.sweepSummary(doc)) as { csv: string; summary: unknown; error: string };
    // Drive letters may differ in case on Windows: the same file, compared
    // as the file system does.
    // (and the server may join a "/" path with "\\"): compare them resolved.
    const same = (p: string) => (process.platform === "win32" ? path.resolve(p).toLowerCase() : p);
    assert.strictEqual(same(before.csv), same(csv));
    assert.deepStrictEqual(before, {
      csv: before.csv,
      summary: null,
      error: "out.csv is not written yet: run the sweep",
    });
    // Once the file exists the answer is the program's (a summary, or its
    // message when the program is missing or the file is no sweep CSV).
    fs.writeFileSync(csv, "alpha,CL\n");
    const after = (await a.sweepEditor.sweepSummary(doc)) as { error: string | null };
    assert.notStrictEqual(after.error, before.error);
  });
  test("T1772: the summary redraws when the CSV is written", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    // The long name of the temporary folder (Windows runners give an 8.3
    // short one, which file events do not use).
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-refresh-")));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncsv = "out.csv"\n`);
    const doc = await vscode.workspace.openTextDocument(file);
    assert.strictEqual(await editor.showSummary(doc), false, "no editor open yet");
    const drawn = next(
      editor.onDidReport,
      (r) => r.type === "drawn" && r.uri === file.toString(),
      30000,
      "the form drawn",
    );
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    const waiting = "No summary: out.csv is not written yet: run the sweep";
    const first = next(
      editor.onDidReport,
      (r) => r.type === "summarised" && r.uri === file.toString(),
      30000,
      "the first summary",
    );
    assert.strictEqual(await editor.showSummary(doc), true);
    const r = await first;
    assert.ok(r.type === "summarised" && r.caption === waiting && r.rows === 0, JSON.stringify(r));
    // Writing the CSV redraws the table with no click: the program's answer.
    const redrawn = next(
      editor.onDidReport,
      (s) => s.type === "summarised" && s.uri === file.toString() && s.caption !== waiting,
      30000,
      "the summary redrawn after the CSV was written",
    );
    // The file watcher starts asynchronously, so a write right after it was
    // made can go unseen: write again (a new mtime) until the redraw comes.
    let seen = false;
    void redrawn.then(() => (seen = true)).catch(() => undefined);
    for (let k = 0; k < 20 && !seen; k++) {
      fs.writeFileSync(path.join(dir, "out.csv"), `alpha,CL\n${"\n".repeat(k)}`);
      await new Promise((r) => setTimeout(r, 1000));
    }
    const s = await redrawn;
    assert.ok(s.type === "summarised" && s.caption.length > 0, JSON.stringify(s));
  });
  test("T3518: the results minus another sweep's", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-compare-")));
    for (const f of ["vanilla.avl", "sd7037.dat"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncolumns = ["CL", "CD"]\ncsv = "out.csv"\n`);
    const csv = (rows: string[], first = "alpha") => [`${first},CL,CD,error`, ...rows, ""].join("\n");
    fs.writeFileSync(path.join(dir, "out.csv"), csv(["0,0.5,0.25,", "2,0.75,0.5,", "4,1,0.75,"]));
    // One cell apart, and a sweep of another parameter.
    const copy = path.join(dir, "copy.csv");
    fs.writeFileSync(copy, csv(["0,0.5,0.25,", "2,0.25,0.5,", "4,1,0.75,"]));
    fs.writeFileSync(path.join(dir, "beta.csv"), csv(["0,0.5,0.25,", "2,0.25,0.5,", "4,1,0.75,"], "beta"));
    const doc = await vscode.workspace.openTextDocument(file);
    const uri = file.toString();
    const shown = (what: string, ok: (caption: string, refused?: string) => boolean) =>
      next(
        editor.onDidReport,
        (r) => r.type === "results-shown" && r.uri === uri && ok(r.caption, r.refused),
        60_000,
        what,
      );
    const drawn = next(editor.onDidReport, (r) => r.type === "drawn" && r.uri === uri);
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    const plain = "out.csv: 3 rows, 0 failed";
    const own = shown("the sweep's own numbers", (c) => c === plain);
    assert.strictEqual(await editor.showResults(doc), true);
    await own;
    const table = async () => {
      const copied = next(editor.onDidReport, (r) => r.type === "copied" && r.uri === uri, 30_000, "the table copied");
      editor.copyMarkdown(doc, "results");
      const r = await copied;
      assert.ok(r.type === "copied");
      return r.text;
    };
    const before = await table();
    const head = "| alpha | CL | CD | error |\n| --- | ---: | ---: | ---: |\n";
    assert.strictEqual(
      before,
      `### out.csv\n\n${head}| 0 | 0.5 | 0.25 |  |\n| 2 | 0.75 | 0.5 |  |\n| 4 | 1 | 0.75 |  |\n`,
    );
    // Compared: the differences, in the table and in the plot.
    const caption = "out.csv minus copy.csv: 3 rows, 0 failed";
    const minus = shown("the differences", (c) => c === caption);
    await editor.compareResults(doc, vscode.Uri.file(copy));
    // T3160: each output's largest change; CD has none, so its first row.
    const changes = [
      { name: "CL", largest: { row: 2, first: 0.75, second: 0.25, change: 0.5 } },
      { name: "CD", largest: { row: 1, first: 0.25, second: 0.25, change: 0 } },
    ];
    assert.deepStrictEqual(await minus, { type: "results-shown", uri, rows: 3, lines: 1, caption, changes });
    const differences = (cl: string) =>
      `### out.csv minus copy.csv\n\n${head}| 0 | 0 | 0 |  |\n| 2 | ${cl} | 0 |  |\n| 4 | 0 | 0 |  |\n`;
    assert.strictEqual(await table(), differences("0.5"));
    const target = vscode.Uri.file(path.join(dir, "difference.svg"));
    const saved = next(editor.onDidReport, (r) => r.type === "plot-saved", 30_000, "the saved plot");
    assert.strictEqual(editor.savePlot(doc, target), true);
    await saved;
    const svg = fs.readFileSync(target.fsPath, "utf8");
    assert.ok(svg.includes("out.csv minus copy.csv: CL against alpha"), svg.slice(0, 600));
    assert.ok(svg.includes("alpha 2, CL 0.5 (row 2)"), svg);
    // T3536: both sweeps' own points in one plot, and the difference again.
    const plotted = async () => {
      const redrawn = shown("the other plot", (c) => c === caption);
      editor.bothLines(doc);
      await redrawn;
      const written = next(editor.onDidReport, (r) => r.type === "plot-saved", 30_000, "the plot of both");
      assert.strictEqual(editor.savePlot(doc, target), true);
      await written;
      return fs.readFileSync(target.fsPath, "utf8");
    };
    const both = await plotted();
    for (const part of [
      "out.csv and copy.csv: CL against alpha",
      "○ dashed: copy.csv",
      "<title>alpha 2, CL 0.75 (row 2)</title>",
      "<title>copy.csv: alpha 2, CL 0.25 (row 2)</title>",
    ]) {
      assert.ok(both.includes(part), `${part}: ${both}`);
    }
    assert.strictEqual((both.match(/<circle /g) ?? []).length, 6);
    await assertAsShown(editor, doc);
    assert.strictEqual(await table(), differences("0.5"));
    assert.strictEqual(await plotted(), svg);
    // T3542: the differences as a file, the one that the program writes.
    const differencesFile = path.join(dir, "difference.csv");
    const savedAs = next(editor.onDidReport, (r) => r.type === "differences-saved", 30_000, "the saved differences");
    editor.saveDifferences(doc, vscode.Uri.file(differencesFile));
    assert.deepStrictEqual(await savedAs, {
      type: "differences-saved",
      uri,
      file: vscode.Uri.file(differencesFile).toString(),
    });
    const written = fs.readFileSync(differencesFile, "utf8");
    assert.strictEqual(written, "alpha,CL,CD,error\n0,0,0,\n2,0.5,0,\n4,0,0,\n");
    assert.ok(a.serverPath);
    const program = path.join(path.dirname(a.serverPath), `volar${process.platform === "win32" ? ".exe" : ""}`);
    if (fs.existsSync(program)) {
      execFileSync(program, ["compare", "out.csv", "copy.csv", "--output", "program.csv"], {
        cwd: dir,
        stdio: "ignore",
      });
      assert.strictEqual(written, fs.readFileSync(path.join(dir, "program.csv"), "utf8"));
    }
    // The other file as it is written again.
    const again = shown("the differences to the new file", (c) => c === caption);
    fs.writeFileSync(copy, csv(["0,0.5,0.25,", "2,0.5,0.5,", "4,1,0.75,"]));
    await again;
    let now = await table();
    for (const end = Date.now() + 30_000; now !== differences("0.25") && Date.now() < end; now = await table()) {
      await new Promise((r) => setTimeout(r, 50));
    }
    assert.strictEqual(now, differences("0.25"));
    // Other parameters: the reason, and the sweep's own numbers.
    const refused = shown("the refusal", (_, why) => why !== undefined);
    await editor.compareResults(doc, vscode.Uri.file(path.join(dir, "beta.csv")));
    const why = "Not compared: beta.csv has no input column alpha";
    const kept = { type: "results-shown", uri, rows: 3, lines: 1, caption: plain };
    assert.deepStrictEqual(await refused, { ...kept, refused: why });
    assert.strictEqual(await table(), before);
    const stopped = shown("the sweep alone", (_, reason) => reason === undefined);
    await editor.compareResults(doc, null);
    assert.deepStrictEqual(await stopped, kept);
  });
  test("T3865: another output: the summary and the results are of the new CSV alone", async () => {
    const editor = (await api()).sweepEditor;
    assert.ok(editor, "the server is running");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-output-")));
    for (const f of ["vanilla.avl", "sd7037.dat"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncolumns = ["CL", "CD"]\ncsv = "old.csv"\n`);
    const write = (name: string, rows: string[]) => fs.writeFileSync(path.join(dir, name), `${rows.join("\n")}\n`);
    write("old.csv", ["alpha,CL,CD,error", "0,0.5,0.75,", "2,0.75,0.5,", "4,1,0.25,"]);
    // The same outputs the other way round.
    write("new.csv", ["alpha,CD,CL,error", "0,0.05,0.13,", "2,0.07,0.11,", "4,0.06,0.12,"]);
    const doc = await vscode.workspace.openTextDocument(file);
    const uri = file.toString();
    const wait = (what: string, ok: (r: SweepReport) => boolean) =>
      next(editor.onDidReport, (r) => "uri" in r && r.uri === uri && ok(r), 60_000, what);
    const results = (caption: string) =>
      wait(`the results: ${caption}`, (r) => r.type === "results-shown" && r.caption === caption);
    const summary = (start: string) =>
      wait(`the summary: ${start}`, (r) => r.type === "summarised" && r.caption.startsWith(start));
    const copied = async (table: "summary" | "results") => {
      const done = wait(`the ${table} copied`, (r) => r.type === "copied");
      editor.copyMarkdown(doc, table);
      const r = await done;
      assert.ok(r.type === "copied");
      return r.text;
    };
    const output = async (from: string, to: string) => {
      const edit = new vscode.WorkspaceEdit();
      const at = doc.getText().indexOf(from);
      edit.replace(file, new vscode.Range(doc.positionAt(at), doc.positionAt(at + from.length)), to);
      assert.strictEqual(await vscode.workspace.applyEdit(edit), true);
    };
    const drawn = wait("the form", (r) => r.type === "drawn");
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;

    const first = [results("old.csv: 3 rows, 0 failed"), summary("old.csv: 3 solved")] as const;
    await editor.showResults(doc);
    await editor.showSummary(doc);
    await Promise.all(first);
    const old = await copied("summary");
    assert.ok(old.includes("old.csv") && old.includes("0.75"), old);
    // Sorted by CL, its ends marked, and the row of its least asked for.
    const ends = wait("the marks", (r) => r.type === "range-marked");
    editor.clickRange(doc, 2, 2);
    const marks = await ends;
    assert.ok(marks.type === "range-marked" && marks.column === "CL", JSON.stringify(marks));
    const least = wait("the least CL", (r) => r.type === "best-rows");
    editor.findBest(doc, "CL", "least", "");
    const found = await least;
    assert.ok(found.type === "best-rows" && found.lines[0].includes("in row 1: 0.5,"), JSON.stringify(found));

    // The editor goes on with the new CSV without being asked, and shows nothing more of the old one.
    const seen: SweepReport[] = [];
    const listening = editor.onDidReport((r) => seen.push(r));
    const now = [results("new.csv: 3 rows, 0 failed"), summary("new.csv: 3 solved")] as const;
    await output("old.csv", "new.csv");
    await Promise.all(now);
    const head = "| alpha | CD | CL | error |\n| --- | ---: | ---: | ---: |\n";
    // Still by CL, which is another column of this one.
    const table = `### new.csv\n\n${head}| 2 | 0.07 | 0.11 |  |\n| 4 | 0.06 | 0.12 |  |\n| 0 | 0.05 | 0.13 |  |\n`;
    assert.strictEqual(await copied("results"), table);
    const own = await copied("summary");
    assert.ok(own.startsWith("### Summary of new.csv\n") && own.includes("0.13") && !own.includes("0.75"), own);
    assert.deepStrictEqual(
      seen.filter((r) => r.type === "best-rows" || (r.type === "results-shown" && !r.caption.startsWith("new.csv"))),
      [],
    );

    // One that is not written yet: both say so, and follow it.
    const waiting = "later.csv is not written yet: run the sweep";
    const both = [results(`No results: ${waiting}`), summary(`No summary: ${waiting}`)] as const;
    await output("new.csv", "later.csv");
    await Promise.all(both);
    const written = [results("later.csv: 1 row, 0 failed"), summary("later.csv: 1 solved")] as const;
    // Again until it is seen, as in T1772: the watcher starts on its own time.
    let done = false;
    const redrawn = Promise.all(written).finally(() => (done = true));
    redrawn.catch(() => undefined);
    for (let k = 0; k < 20 && !done; k++) {
      write("later.csv", ["alpha,CD,CL,error", `0,0.01,0.0${k + 1},`]);
      await new Promise((r) => setTimeout(r, 1000));
    }
    await redrawn;
    listening.dispose();
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
    await removeFolder(dir);
  });

  test("T3303: a dashed ring where the parabola through the best row turns", async function () {
    if (!vscode.workspace.isTrusted || process.env.VOLAR_EXPECT_BUNDLED !== "1") {
      this.skip();
    }
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-between-")));
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    for (const f of ["vanilla.avl", "sd7037.dat"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    const uri = file.toString();
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncolumns = ["CL"]\ncsv = "out.csv"\n`);
    // CL = 1 - (alpha - 2.5)^2 / 4 at three angles, greatest in row 2.
    fs.writeFileSync(path.join(dir, "out.csv"), "alpha,CL,error\n0,-0.5625,\n2,0.9375,\n4,0.4375,\n");
    const doc = await vscode.workspace.openTextDocument(file);
    const drawn = next(editor.onDidReport, (r) => r.type === "drawn" && r.uri === uri, 30_000, "the editor");
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    const results = next(
      editor.onDidReport,
      (r) => r.type === "results-shown" && r.uri === uri && r.rows === 3,
      30_000,
      "the results",
    );
    assert.strictEqual(await editor.showResults(doc), true);
    await results;
    const summary = next(editor.onDidReport, (r) => r.type === "summarised" && r.uri === uri, 30_000, "the summary");
    assert.strictEqual(await editor.showSummary(doc), true);
    await summary;
    const found = next(editor.onDidReport, (r) => r.type === "best-rows" && r.uri === uri, 30_000, "the best row");
    editor.findBest(doc, "CL", "greatest", "");
    const best = await found;
    assert.ok(best.type === "best-rows");
    assert.deepStrictEqual(best.lines, [
      "CL is greatest at alpha = 2, in row 2: 0.9375; " +
        "greatest between the rows at alpha = 2.5: 1 (parabola through rows 1, 2, 3)",
    ]);
    const saved = next(editor.onDidReport, (r) => r.type === "plot-saved", 30_000, "the saved plot");
    editor.savePlot(doc, vscode.Uri.file(path.join(dir, "best.svg")));
    const plot = await saved;
    assert.ok(plot.type === "plot-saved");
    assert.strictEqual(plot.svg.match(/ class="reached best" /g)?.length, 1);
    assert.strictEqual(plot.svg.match(/ class="reached best between" /g)?.length, 1);
    await assertAsShown(editor, doc);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });
  test("T3960: 2.5 typed as the load factor flies every point in that pull-up", async function () {
    if (!vscode.workspace.isTrusted || process.env.VOLAR_EXPECT_BUNDLED !== "1") {
      this.skip();
    }
    this.timeout(90_000);
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-pull-")));
    for (const f of ["vanilla.avl", "vanilla.run", "sd7037.dat"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    const text = TEXT.replace("alpha", "X_cg").replace("[0, 2, 4]", "[0.6, 0.65]");
    fs.writeFileSync(file.fsPath, `${text}\n[output]\ncolumns = ["CL", "Cm"]\ncsv = "out.csv"\n`);
    const doc = await vscode.workspace.openTextDocument(file);
    const uri = file.toString();
    const redrawn = () => next(editor.onDidReport, (r) => r.type === "drawn" && r.uri === uri, 30_000, "the form");
    const drawn = redrawn();
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    // What is no number changes nothing; then the number, as a person types it.
    const before = doc.getText();
    editor.typeField(doc, "sweep.load_factor", "much");
    const again = redrawn();
    editor.typeField(doc, "sweep.load_factor", "2.5");
    await again;
    assert.strictEqual(
      doc.getText(),
      before.replace('model = "vanilla.avl"', 'model = "vanilla.avl"\nload_factor = 2.5'),
    );
    await doc.save();
    assert.strictEqual(await editor.showResults(doc), true);
    const done = next(
      editor.onDidReport,
      (r) => r.type === "results-shown" && r.uri === uri && r.caption === "out.csv: 2 rows, 0 failed",
      60_000,
      "the results of the run",
    );
    const open = vscode.window.terminals.length;
    assert.strictEqual(await vscode.commands.executeCommand("volar.runSweep", file), true);
    // T3995: what there is when they never come.
    await done.catch((e: unknown) => {
      const csv = path.join(dir, "out.csv");
      throw new Error(`${String(e)}; out.csv: ${fs.existsSync(csv) ? fs.readFileSync(csv, "utf8") : "not written"}`);
    });
    // 100 kg at 10 m/s^2 and 30.8633 m/s in 0.2 kg/m^3 on 9 m^2, and no moment.
    const want = (2.5 * 100 * 10) / (0.5 * 0.2 * 30.8633 ** 2 * 9);
    const rows = fs.readFileSync(path.join(dir, "out.csv"), "utf8").trimEnd().split(/\r?\n/).slice(1);
    assert.strictEqual(rows.length, 2);
    for (const row of rows) {
      const [, lift, moment] = row.split(",").map(Number);
      assert.ok(Math.abs(lift / want - 1) < 1e-4, `${lift} for ${want}`);
      assert.ok(Math.abs(moment) < 1e-9, row);
    }
    // Windows deletes no folder that a terminal still stands in.
    const ran = vscode.window.terminals.slice(open);
    assert.strictEqual(ran.length, 1);
    ran[0].dispose();
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });

  test("T3995: a CSV written without a word from the watchers shows all the same", async function () {
    this.timeout(60_000);
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-deaf-")));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncolumns = ["CL"]\ncsv = "out.csv"\n`);
    const doc = await vscode.workspace.openTextDocument(file);
    const uri = file.toString();
    const shown = (caption: string) =>
      next(
        editor.onDidReport,
        (r) => r.type === "results-shown" && r.uri === uri && r.caption === caption,
        20_000,
        caption,
      );
    const drawn = next(editor.onDidReport, (r) => r.type === "drawn" && r.uri === uri);
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    const csv = path.join(dir, "out.csv");
    const real = vscode.workspace.createFileSystemWatcher;
    let deaf = 0;
    vscode.workspace.createFileSystemWatcher = (glob, ...more) => {
      const of = typeof glob !== "string" && glob.pattern === "out.csv";
      deaf += Number(of);
      return real(of ? new vscode.RelativePattern(vscode.Uri.file(dir), "no-such-file") : glob, ...more);
    };
    try {
      const none = shown("No results: out.csv is not written yet: run the sweep");
      assert.strictEqual(await editor.showResults(doc), true);
      await none;
      const written = shown("out.csv: 2 rows, 0 failed");
      fs.writeFileSync(csv, "alpha,CL,error\n0,0.1,\n2,0.3,\n");
      await written;
      const again = shown("out.csv: 3 rows, 0 failed");
      fs.writeFileSync(csv, "alpha,CL,error\n0,0.1,\n2,0.3,\n4,0.5,\n");
      await again;
      const gone = shown("No results: out.csv is not written yet: run the sweep");
      fs.rmSync(csv);
      await gone;
    } finally {
      vscode.workspace.createFileSystemWatcher = real;
    }
    assert.strictEqual(deaf, 1, "the results' watcher was the deaf one");
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });

  test("T1617: the results appear after a run", async function () {
    if (!vscode.workspace.isTrusted || process.env.VOLAR_EXPECT_BUNDLED !== "1") {
      this.skip();
    }
    this.timeout(90_000);
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-results-")));
    for (const f of ["vanilla.avl", "sd7037.dat"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    const mach = '[[parameter]]\npath = "Mach"\nvalues = [0, 0.3]\n';
    fs.writeFileSync(file.fsPath, `${TEXT}\n${mach}\n[output]\ncolumns = ["CL", "CD"]\ncsv = "out.csv"\n`);
    const doc = await vscode.workspace.openTextDocument(file);
    assert.strictEqual(await editor.showResults(doc), false, "no editor open yet");
    const shown = (what: string, ok: (caption: string) => boolean) =>
      next(
        editor.onDidReport,
        (r) => r.type === "results-shown" && r.uri === file.toString() && ok(r.caption),
        60_000,
        what,
      );
    const drawn = next(editor.onDidReport, (r) => r.type === "drawn" && r.uri === file.toString());
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    const first = shown("the first answer", () => true);
    assert.strictEqual(await editor.showResults(doc), true);
    const uri = file.toString();
    const waiting = "No results: out.csv is not written yet: run the sweep";
    assert.deepStrictEqual(await first, { type: "results-shown", uri, rows: 0, lines: 0, caption: waiting });
    // The run writes the CSV: a row for each point, a line for each Mach number, no click.
    const done = shown("the results of the run", (c) => c === "out.csv: 6 rows, 0 failed");
    assert.strictEqual(await vscode.commands.executeCommand("volar.runSweep", file), true);
    const caption = "out.csv: 6 rows, 0 failed";
    assert.deepStrictEqual(await done, { type: "results-shown", uri, rows: 6, lines: 2, caption });
    assert.strictEqual((await editor.sweepResults(doc)).text, fs.readFileSync(path.join(dir, "out.csv"), "utf8"));
    // T2832: Save plot writes the text the page sent.
    const target = vscode.Uri.file(path.join(dir, "out-CL.svg"));
    const saved = next(editor.onDidReport, (r) => r.type === "plot-saved", 30_000, "the saved plot");
    assert.strictEqual(editor.savePlot(doc, target), true);
    const plot = await saved;
    assert.ok(plot.type === "plot-saved" && plot.uri === uri && plot.file === target.toString());
    assert.strictEqual(fs.readFileSync(target.fsPath, "utf8"), plot.svg);
    for (const part of ["<?xml", "out.csv: CL against alpha", "● Mach 0<", "● Mach 0.3<"]) {
      assert.ok(plot.svg.includes(part), part);
    }
    assert.strictEqual((plot.svg.match(/<circle /g) ?? []).length, 6);
    // T2883: and its picture.
    const picture = vscode.Uri.file(path.join(dir, "out-CL.png"));
    const drawnTo = next(editor.onDidReport, (r) => r.type === "plot-saved", 30_000, "the saved picture");
    assert.strictEqual(editor.savePlot(doc, picture), true);
    await drawnTo;
    assertPictureOf(fs.readFileSync(picture.fsPath), plot.svg);
    await assertAsShown(editor, doc);
    // T2884: the same picture for the clipboard.
    const copiedTo = next(editor.onDidReport, (r) => r.type === "picture-copied", 30_000, "the picture copied");
    editor.copyPicture(doc);
    const copied = await copiedTo;
    assert.ok(copied.type === "picture-copied" && copied.uri === uri);
    assertCopied(copied, fs.readFileSync(picture.fsPath));

    // T2987: a click in the range row marks CL's lowest and highest rows and their dots, also after a sort,
    // and the next click there takes the marks away.
    const lift = fs
      .readFileSync(path.join(dir, "out.csv"), "utf8")
      .trimEnd()
      .split(/\r?\n/)
      .slice(1)
      .map((l) => Number(l.split(",")[2]));
    const at = (v: number) => [lift.indexOf(v) + 1];
    const [low, high] = [at(Math.min(...lift)), at(Math.max(...lift))];
    const marked = async (sort?: number) => {
      const done = next(editor.onDidReport, (r) => r.type === "range-marked" && r.uri === uri, 30_000, "the marks");
      editor.clickRange(doc, 3, sort);
      return done;
    };
    const dots = [...low, ...high].sort((a, b) => a - b);
    const none = { type: "range-marked", uri, column: null, low: [], high: [], dots: [] };
    const all = { type: "range-marked", uri, column: "CL", low, high, dots };
    assert.notDeepStrictEqual(low, high);
    assert.deepStrictEqual(await marked(), all);
    assert.deepStrictEqual(await marked(), none);
    assert.deepStrictEqual(await marked(3), all);
    // Sorted the other way, the marks are still there for the click to take away.
    assert.deepStrictEqual(await marked(3), none);
    // And back in the file's order.
    assert.deepStrictEqual(await marked(3), all);
    // T3577: and in an editor that was narrow and is wide again.
    assert.strictEqual((await plotOnShow(editor, doc)).sized, "");
    assert.deepStrictEqual(await marked(), none);
    // T2744: each table's MD button copies it as Markdown, the results with every digit of the CSV.
    const markdown = async (table: "preview" | "summary" | "results") => {
      const copied = next(editor.onDidReport, (r) => r.type === "copied" && r.uri === uri, 30_000, `${table} copied`);
      editor.copyMarkdown(doc, table);
      const r = await copied;
      assert.ok(r.type === "copied");
      return r.text;
    };
    const [head, ...lines] = fs
      .readFileSync(path.join(dir, "out.csv"), "utf8")
      .trimEnd()
      .split(/\r?\n/)
      .map((l) => l.split(","));
    const row = (cells: string[]) => `| ${cells.join(" | ")} |\n`;
    const rule = (n: number) => `| --- |${" ---: |".repeat(n - 1)}\n`;
    assert.strictEqual(
      await markdown("results"),
      `### out.csv\n\n${row(head)}${rule(head.length)}${lines.map(row).join("")}`,
    );
    // T3077: the rows, the dots, the lines and the copy of a filter; all are back without it.
    const filtered = async (text: string) => {
      const done = shown("the filtered results", () => true);
      editor.filterResults(doc, text);
      const report = await done;
      const saving = next(editor.onDidReport, (r) => r.type === "plot-saved", 30_000, "the filtered plot");
      const target = path.join(dir, `filtered-${text.length}.svg`);
      assert.strictEqual(editor.savePlot(doc, vscode.Uri.file(target)), true);
      await saving;
      const svg = fs.readFileSync(target, "utf8");
      const dots = [...svg.matchAll(/data-row="(\d+)"/g)].map((m) => Number(m[1]));
      return { report, svg, dots, copied: await markdown("results") };
    };
    const before = { type: "results-shown", uri, rows: 6, lines: 2, caption };
    const some = await filtered("Mach = 0.3  alpha > -99");
    assert.deepStrictEqual(some.report, { ...before, rows: 3, lines: 1, filter: "3 of 6 rows fit the filter." });
    assert.deepStrictEqual(some.dots, [2, 4, 6]);
    assert.ok(some.svg.includes("out.csv: CL against alpha (Mach = 0.3 alpha &gt; -99)"), some.svg);
    const theirs = lines.filter((_, k) => k % 2 === 1).map(row);
    const heading = "### out.csv (Mach = 0.3 alpha > -99)\n\n";
    assert.strictEqual(some.copied, `${heading}${row(head)}${rule(head.length)}${theirs.join("")}`);
    const bad = await filtered("Mach >");
    const why = 'Not filtered: "mach >" is no condition such as CL > 0.5.';
    assert.deepStrictEqual(bad.report, { ...before, filter: why });
    const back = await filtered("");
    assert.deepStrictEqual(back.report, before);
    for (const all of [bad, back]) {
      assert.deepStrictEqual([...all.dots].sort(), [1, 2, 3, 4, 5, 6]);
      assert.ok(all.svg.includes(">out.csv: CL against alpha</text>"), all.svg);
      assert.strictEqual(all.copied, `### out.csv\n\n${row(head)}${rule(head.length)}${lines.map(row).join("")}`);
    }

    const previewed = next(editor.onDidReport, (r) => r.type === "previewed" && r.uri === uri, 30_000, "the points");
    assert.strictEqual(await editor.showPoints(doc), true);
    await previewed;
    const points = (await markdown("preview")).split("\n");
    assert.deepStrictEqual(points.slice(0, 4), ["### Points", "", "| # | alpha | Mach |", "| --- | ---: | ---: |"]);
    assert.strictEqual(points.length, 4 + 6 + 1);
    const summarised = next(editor.onDidReport, (r) => r.type === "summarised" && r.uri === uri, 30_000, "the summary");
    assert.strictEqual(await editor.showSummary(doc), true);
    await summarised;
    const summary = (await markdown("summary")).split("\n");
    assert.strictEqual(summary[0], "### Summary of out.csv");
    assert.ok(
      summary.some((l) => l.startsWith("| CL | ")),
      summary.join("\n"),
    );

    // T2702: where CL reaches the middle of its first two rows, for each Mach number, from the CSV itself.
    const reached = async (value: string, per?: string) => {
      const answer = (r: SweepReport) => r.type === "reached" && r.uri === uri && !r.again;
      const found = next(editor.onDidReport, answer, 30_000, "where CL reaches");
      editor.findReach(doc, "CL", value, per);
      const r = await found;
      assert.ok(r.type === "reached");
      return r.lines;
    };
    const cl = (k: number) => Number(lines[k][head.indexOf("CL")]);
    const middle = (cl(0) + cl(2)) / 2;
    // T3857: the summary of a CSV written anew comes while the first question is
    // still out: it is asked once more, and the first answer is not shown.
    const firstShown = next(
      editor.onDidReport,
      (r) => r.type === "reached" && r.uri === uri && !r.again,
      30_000,
      "the first answer shown",
    );
    const anew = await editor.sweepSummary(doc);
    editor.findReach(doc, "CL", String(middle), "Mach");
    editor.postSummary(doc, anew);
    const second = await firstShown;
    const answers = await reached(String(middle), "Mach");
    assert.ok(second.type === "reached" && second.asked >= 2, JSON.stringify(second));
    assert.deepStrictEqual(second.lines, answers);
    assert.deepStrictEqual([lines[0][1], lines[1][1], lines[2][0]], ["0", "0.3", "2"]);
    assert.strictEqual(answers[0], `at Mach = 0, CL reaches ${middle} at alpha = 1, between rows 1 and 3`);
    assert.match(
      answers[1],
      new RegExp(`^at Mach = 0\\.3, CL reaches ${middle} at alpha = 0\\.\\d+, between rows 2 and 4$`),
    );
    assert.strictEqual(answers.length, 2);
    // T3027: marked on the plot of CL, and not on CD's (below).
    const found = (svg: string) => [
      svg.match(/<line class="reach" /g)?.length,
      svg.match(/ class="reached" /g)?.length,
    ];
    const reachedPlot = next(editor.onDidReport, (r) => r.type === "plot-saved", 30_000, "the marks");
    editor.savePlot(doc, vscode.Uri.file(path.join(dir, "reached.svg")));
    const reachedSvg = await reachedPlot;
    assert.ok(reachedSvg.type === "plot-saved");
    assert.deepStrictEqual(found(reachedSvg.svg), [1, 2]);
    assert.ok(
      reachedSvg.svg.includes(`<title>Mach 0: CL reaches ${middle} at alpha = 1 (row 3)</title>`),
      reachedSvg.svg,
    );
    // Without "for each" both parameters vary: the program's refusal.
    const [refused] = await reached(String(middle), "");
    assert.ok(refused.endsWith("needs one varying parameter (--per takes one)"), refused);
    await reached(String(middle), "Mach");

    // T2621: the least and the greatest CL, from the CSV itself.
    const bestOf = async (end: string, per: string) => {
      const answer = (r: SweepReport) => r.type === "best-rows" && r.uri === uri && !r.again;
      const found = next(editor.onDidReport, answer, 30_000, `the ${end} CL`);
      editor.findBest(doc, "CL", end, per);
      const r = await found;
      assert.ok(r.type === "best-rows");
      return r.lines;
    };
    const short = (x: number) => String(Number(x.toPrecision(6)));
    const byCl = lines.map((_, k) => k).sort((a, b) => cl(a) - cl(b));
    const [least, most] = [byCl[0], byCl[byCl.length - 1]];
    const place = (k: number) => `at alpha = ${lines[k][0]}, Mach = ${lines[k][1]}, in row ${k + 1}: ${short(cl(k))}`;
    assert.deepStrictEqual(await bestOf("least", ""), [`CL is least ${place(least)}`]);
    assert.deepStrictEqual(await bestOf("greatest", ""), [`CL is greatest ${place(most)}`]);
    // T3856: of two questions at once only the last one's answer is shown.
    const shownNow: string[][] = [];
    const listening = editor.onDidReport((r) => {
      if (r.type === "best-rows" && r.uri === uri && !r.again) {
        shownNow.push([...r.lines]);
      }
    });
    editor.findBest(doc, "CL", "least", "");
    const perMach = await bestOf("greatest", "Mach");
    listening.dispose();
    assert.deepStrictEqual(shownNow, [perMach]);
    assert.deepStrictEqual(
      perMach,
      ["0", "0.3"].map((mach) => {
        const k = byCl.filter((i) => lines[i][1] === mach).pop() as number;
        // T3303: at the last alpha, where no parabola goes through three rows.
        const alone = ", at an end of alpha: a wider range may have a greater value";
        return `at Mach = ${mach}, CL is greatest at alpha = ${lines[k][0]}, in row ${k + 1}: ${short(cl(k))}${alone}`;
      }),
    );

    // T3163: marked on the plot of CL, beside what the other question found.
    const bestPlot = next(editor.onDidReport, (r) => r.type === "plot-saved", 30_000, "the rings");
    editor.savePlot(doc, vscode.Uri.file(path.join(dir, "best.svg")));
    const bestSvg = await bestPlot;
    assert.ok(bestSvg.type === "plot-saved");
    assert.deepStrictEqual(found(bestSvg.svg), [1, 2]);
    await assertAsShown(editor, doc);
    const rings = [...bestSvg.svg.matchAll(/ class="reached best" [^>]*data-row="(\d+)"/g)].map((m) => Number(m[1]));
    const wanted = ["0", "0.3"].map((mach) => (byCl.filter((i) => lines[i][1] === mach).pop() as number) + 1);
    assert.deepStrictEqual(rings, wanted);

    // T3825: the filter asks both questions again, of the rows that it keeps.
    // Until then a redraw of the page shows the answers before once more.
    const ofKept = "Of the rows that the filter keeps.";
    const ofAll = "Of all rows: a filter with words, or with a number of any column, is not for this question.";
    const askedAgain = async (text: string, of: string | null) => {
      const answered = (type: "reached" | "best-rows") =>
        next(
          editor.onDidReport,
          (r) =>
            r.type === type &&
            r.uri === uri &&
            !r.again &&
            ([ofKept, ofAll].find((line) => line === r.lines[r.lines.length - 1]) ?? null) === of,
          30_000,
          `${type}, ${text}`,
        );
      const [ofReach, ofBest] = [answered("reached"), answered("best-rows")];
      editor.filterResults(doc, text);
      const [reach, best] = [await ofReach, await ofBest];
      assert.ok(reach.type === "reached" && best.type === "best-rows");
      return [reach.lines, best.lines];
    };
    assert.deepStrictEqual(await askedAgain("Mach = 0.3", ofKept), [
      [answers[1], ofKept],
      [perMach[1], ofKept],
    ]);
    assert.deepStrictEqual(await askedAgain("> -99", ofAll), [
      [...answers, ofAll],
      [...perMach, ofAll],
    ]);
    assert.deepStrictEqual(await askedAgain("row <= 4", ofKept), [
      [...answers, ofKept],
      // Rows 5 and 6 have the greatest lift.
      perMach
        .map((l, k) => {
          const [r, alpha] = [k + 2, lines[k + 2][0]];
          const alone = "at an end of alpha: a wider range may have a greater value";
          return l.replace(/alpha = .*/, `alpha = ${alpha}, in row ${r + 1}: ${short(cl(r))}, ${alone}`);
        })
        .concat(ofKept),
    ]);
    assert.deepStrictEqual(await askedAgain("", null), [answers, perMach]);

    // T2888: a note on CL's plot, which CD's doesn't have, in the saved file.
    const notesAfter = async (what: string, act: () => void) => {
      const changed = next(editor.onDidReport, (r) => r.type === "notes" && r.uri === uri, 30_000, what);
      act();
      const r = await changed;
      assert.ok(r.type === "notes");
      return r.notes;
    };
    const [note] = await notesAfter("the note", () =>
      editor.note(doc, { action: "put", x: 0.5, y: 0.25, text: "linear" }),
    );
    assert.ok(note.text === "linear" && Math.abs(note.x - 0.5) < 0.01 && Math.abs(note.y - 0.25) < 0.01);
    const [dragged] = await notesAfter("the drag", () =>
      editor.note(doc, { action: "move", note: 0, x: 0.25, y: 0.5 }),
    );
    assert.ok(Math.abs(dragged.x - 0.25) < 0.01 && Math.abs(dragged.y - 0.5) < 0.01, `${dragged.x}, ${dragged.y}`);
    const savedAs = async (name: string): Promise<string> => {
      const written = next(editor.onDidReport, (r) => r.type === "plot-saved", 30_000, name);
      editor.savePlot(doc, vscode.Uri.file(path.join(dir, name)));
      const r = await written;
      assert.ok(r.type === "plot-saved");
      return r.svg;
    };
    const marks = (svg: string) => [...svg.matchAll(/<text class="note" x="([\d.]+)" y="([\d.]+)">([^<]*)</g)];
    const [mark, ...others] = marks(await savedAs("noted.svg"));
    assert.deepStrictEqual([mark[3], others.length], ["linear", 0]);
    const [, width, height] = /<svg y="\d+" [^>]*viewBox="0 0 (\d+) (\d+)"/.exec(await savedAs("again.svg")) ?? [];
    assert.ok(Math.abs(Number(mark[1]) - dragged.x * Number(width)) < 0.01);
    assert.ok(Math.abs(Number(mark[2]) - dragged.y * Number(height)) < 0.01);
    editor.plotColumn(doc, "CD");
    const other = await savedAs("cd.svg");
    assert.ok(other.includes("out.csv: CD against alpha"));
    assert.deepStrictEqual(marks(other), []);
    assert.deepStrictEqual(found(other), [undefined, undefined]);
    editor.plotColumn(doc, "CL");
    assert.strictEqual(marks(await savedAs("back.svg")).length, 1);
    editor.note(doc, { action: "click", note: 0 });
    assert.deepStrictEqual(await notesAfter("none", () => editor.note(doc, { action: "key", key: "Delete" })), []);
  });
  test("T2643, T3378: the sensitivities, one of them swept, and one run cancelled", async () => {
    const a = await api();
    const editor = a.sweepEditor;
    assert.ok(editor, "the server is running");
    const [folder] = vscode.workspace.workspaceFolders ?? [];
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-strongest-")));
    fs.copyFileSync(path.join(folder.uri.fsPath, "sd7037.dat"), path.join(dir, "sd7037.dat"));
    // Two vortices along each chord: the program solves the model for every
    // dimension, 9 s of one core with the file's own eight.
    const vanilla = fs.readFileSync(path.join(folder.uri.fsPath, "vanilla.avl"), "utf8");
    const coarse = vanilla.replace(/^(#Nchordwise.*\r?\n *)\d+/gm, (_, before: string) => `${before}2`);
    assert.notStrictEqual(coarse, vanilla);
    fs.writeFileSync(path.join(dir, "vanilla.avl"), coarse);
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT);
    const doc = await vscode.workspace.openTextDocument(file);
    const uri = file.toString();
    const drawn = (after = 0) =>
      next(
        editor.onDidReport,
        (r) => r.type === "drawn" && r.uri === uri && r.version > after,
        30_000,
        "the form drawn",
      );
    const first = drawn();
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await first;
    const press = async (what: Parameters<typeof editor.pressStrongest>[1]) => {
      const words = JSON.stringify(what);
      const shown = next(editor.onDidReport, (r) => r.type === "strongest-shown" && r.uri === uri, 25_000, words);
      editor.pressStrongest(doc, what);
      const r = await shown;
      assert.ok(r.type === "strongest-shown");
      return r;
    };
    const sorted = (r: Awaited<ReturnType<typeof press>>, column: string) => {
      assert.strictEqual(
        r.caption,
        `${column} in run case 1 changes most with these (solved fast, equal to round-off):`,
      );
      assert.strictEqual(r.columns[0], column);
      assert.deepStrictEqual(r.failed, []);
      const sizes = r.dimensions.map((d) => Math.abs(d.changes[0] ?? -1));
      assert.deepStrictEqual(
        sizes,
        [...sizes].sort((x, y) => y - x),
      );
    };
    const byLift = await press({ column: "CL", paths: "" });
    sorted(byLift, "CL");
    const { dimensions } = byLift;
    assert.ok(dimensions.length > 10, String(dimensions.length));
    assert.strictEqual(byLift.listed, 10);
    assert.strictEqual((await press({ press: "all-strongest" })).listed, dimensions.length);
    // T3384: every row, listed or not, on the clipboard.
    const copied = async (button: "copy-strongest" | "markdown-strongest") => {
      const done = next(editor.onDidReport, (r) => r.type === "copied" && r.uri === uri, 10_000, button);
      editor.pressStrongest(doc, { press: button });
      await done;
      return (await vscode.env.clipboard.readText()).trimEnd().split(/\r?\n/);
    };
    const lines = await copied("copy-strongest");
    assert.ok(lines[0].startsWith("Dimension\tValue\tCL for +1%\td(CL)\t"), lines[0]);
    assert.deepStrictEqual(
      lines.slice(1).map((l) => l.split("\t")[0]),
      dimensions.map((d) => d.path),
    );
    const [, value0, change0, slope0] = lines[1].split("\t").map(Number);
    assert.ok(Math.abs(change0 - 0.01 * value0 * slope0) <= 1e-12 * Math.abs(change0), lines[1]);
    const marked = await copied("markdown-strongest");
    assert.strictEqual(marked[0], "### CL in run case 1 changes most with these (solved fast, equal to round-off)");
    assert.strictEqual(marked.length, dimensions.length + 4);
    // Another output sorts the same answer, without a run.
    const byMoment = await press({ column: "Cm" });
    sorted(byMoment, "Cm");
    const names = (r: typeof byLift) => r.dimensions.map((d) => d.path);
    assert.notDeepStrictEqual(names(byMoment), names(byLift));
    assert.deepStrictEqual(names(byMoment).sort(), names(byLift).sort());
    const row = dimensions.findIndex((d) => d.sweep);
    const { path: swept, value } = dimensions[row];
    // The button writes the parameter, and the server takes it for the model's.
    const redrawn = drawn(doc.version);
    editor.pressStrongest(doc, { row });
    await redrawn;
    const near = [0.99, 1, 1.01].map((k) => Number((k * value).toPrecision(12))).sort((x, y) => x - y);
    assert.ok(doc.getText().includes(`path = "${swept}"\nvalues = [${near.join(", ")}]`), doc.getText());
    const errors = vscode.languages.getDiagnostics(file).map((d) => d.message);
    assert.deepStrictEqual(errors, []);
    // The text in the editor is what runs, and it stays unsaved.
    const again = await press({ column: "CL", paths: ` ${swept}, Sref` });
    assert.deepStrictEqual(names(again).sort(), [swept, "Sref"].sort());
    assert.strictEqual(again.dimensions.find((d) => d.path === swept)?.sweep, false);
    assert.strictEqual(doc.isDirty, true);
    // T3408: at twice the vortex counts too, and no longer when it is not asked.
    const both = await press({ column: "CL", paths: ` ${swept}, Sref`, doubled: true });
    assert.ok(both.caption.includes("an arrow leads to the number at twice the vortex counts"), both.caption);
    assert.match(both.mesh, /^At twice the vortex counts .* within a tenth\.$|^At twice the vortex counts \d+ of \d+ /);
    assert.deepStrictEqual(names(both), names(again));
    both.dimensions.forEach((d, k) => {
      assert.deepStrictEqual(d.changes, again.dimensions[k].changes);
      assert.strictEqual(typeof d.twice?.[0], "number");
    });
    assert.ok((await copied("copy-strongest"))[0].includes("\tdoubled(CL)\t"));
    const alone = await press({ column: "CL", paths: "Sref" });
    assert.strictEqual(alone.dimensions[0].twice, null);
    assert.strictEqual(alone.mesh, "");
    const wrong = await press({ column: "CL", paths: "Nose.scale_y" });
    assert.ok(wrong.caption.startsWith("volar sweep: --sensitivities: "), wrong.caption);
    // T3870: they stay, with a line that says so, when the file names another model.
    const noted = (old: string) =>
      next(
        editor.onDidReport,
        (r) => r.type === "strongest-shown" && r.uri === uri && r.old === old,
        25_000,
        `the note "${old}"`,
      );
    const kept = await press({ column: "CL", paths: "Sref" });
    assert.deepStrictEqual([kept.old, kept.dimensions[0].sweep], ["", true]);
    fs.writeFileSync(path.join(dir, "other.avl"), coarse);
    const edit = async (from: string, to: string) => {
      const at = doc.getText().indexOf(from);
      assert.ok(at >= 0, from);
      const e = new vscode.WorkspaceEdit();
      e.replace(file, new vscode.Range(doc.positionAt(at), doc.positionAt(at + from.length)), to);
      assert.ok(await vscode.workspace.applyEdit(e));
    };
    const old = "Of the sweep file as it was before its model changed: press Find for new ones.";
    const stale = noted(old);
    await edit("vanilla.avl", "other.avl");
    const after = await stale;
    assert.ok(after.type === "strongest-shown");
    assert.strictEqual(after.caption, kept.caption);
    // Back to the model they are of.
    const fresh = noted("");
    await edit("other.avl", "vanilla.avl");
    await fresh;
    // A run that would take minutes ends at once.
    fs.writeFileSync(path.join(dir, "vanilla.avl"), vanilla);
    editor.pressStrongest(doc, { column: "CL", paths: "all" });
    const cancelled = await press({ press: "cancel-strongest" });
    assert.strictEqual(cancelled.caption, "Cancelled.");
    assert.deepStrictEqual(
      fs.readdirSync(dir).filter((n) => n.startsWith(".volar-unsaved-")),
      [],
    );
  });
  test("T3881: a model saved after the results, until they are written again", async () => {
    const editor = (await api()).sweepEditor;
    assert.ok(editor, "the server is running");
    const [folder] = vscode.workspace.workspaceFolders ?? [];
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-older-")));
    for (const f of ["vanilla.avl", "vanilla.run", "sd7037.dat"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncolumns = ["CL"]\ncsv = "out.csv"\n`);
    // Written at times of the test's own, seconds apart.
    const start = Date.now() / 1000;
    const save = (name: string, seconds: number, text?: string) => {
      const f = path.join(dir, name);
      fs.writeFileSync(f, text ?? fs.readFileSync(f));
      fs.utimesSync(f, start + seconds, start + seconds);
    };
    save("vanilla.avl", -60);
    save("vanilla.run", -60);
    save("out.csv", -30, "alpha,CL,error\n0,0.5,\n2,0.75,\n4,1,\n");
    const doc = await vscode.workspace.openTextDocument(file);
    const uri = file.toString();
    const wait = (what: string, ok: (r: SweepReport) => boolean) =>
      next(editor.onDidReport, (r) => "uri" in r && r.uri === uri && ok(r), 60_000, what);
    const drawn = wait("the form", (r) => r.type === "drawn");
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    const seen: string[] = [];
    const listening = editor.onDidReport((r) => void (r.type === "older" && r.uri === uri && seen.push(r.text)));
    const shown = wait("the results", (r) => r.type === "results-shown" && r.rows === 3);
    await editor.showResults(doc);
    await shown;
    const says = (what: string) => `${what} saved after out.csv was written: a new run may give other numbers.`;
    /** Writes `name` again and again until the page has the line `text`: a new watcher may miss the first. */
    const until = async (text: string, name: string, seconds: number) => {
      const line = wait(`"${text}"`, (r) => r.type === "older" && r.text === text);
      const again = setInterval(() => save(name, seconds), 1000);
      save(name, seconds);
      await line;
      clearInterval(again);
    };
    await until(says("vanilla.avl was"), "vanilla.avl", -20);
    await until(says("vanilla.avl and vanilla.run were"), "vanilla.run", -20);
    // A run writes the CSV again.
    await until("", "out.csv", -10);
    listening.dispose();
    assert.deepStrictEqual(seen, [says("vanilla.avl was"), says("vanilla.avl and vanilla.run were"), ""]);
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
    await removeFolder(dir);
  });
  test("T3143: a row clicked with Ctrl opens its point's model beside the sweep's", async () => {
    const editor = (await api()).sweepEditor;
    assert.ok(editor, "the server is running");
    const [folder] = vscode.workspace.workspaceFolders ?? [];
    const dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-row-model-")));
    for (const f of ["vanilla.avl", "vanilla.run", "sd7037.dat"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    const parameter = '[[parameter]]\npath = "Wing.section2.chord"\nvalues = [0.8, 0.9]\n';
    const head = '[sweep]\nmodel = "vanilla.avl"\n';
    fs.writeFileSync(file.fsPath, `${head}\n${parameter}\n[output]\ncolumns = ["CL"]\ncsv = "out.csv"\n`);
    fs.writeFileSync(path.join(dir, "out.csv"), "Wing.section2.chord,CL,error\n0.8,0.5,\n0.9,,singular\n");
    const doc = await vscode.workspace.openTextDocument(file);
    const uri = file.toString();
    const wait = <T extends SweepReport["type"]>(type: T) =>
      next(editor.onDidReport, (r) => r.type === type && "uri" in r && r.uri === uri, 60_000, type) as Promise<
        Extract<SweepReport, { type: T }>
      >;
    const drawn = wait("drawn");
    await vscode.commands.executeCommand("volar.openSweepEditor", file);
    await drawn;
    const shown = wait("results-shown");
    await editor.showResults(doc);
    await shown;
    const opened = async (row: number) => {
      const model = wait("model-shown");
      editor.pressRow(doc, `table.results tr[data-row="${row}"] a`, true);
      const got = await model;
      assert.strictEqual(got.row, row);
      const active = vscode.window.activeTextEditor?.document;
      assert.strictEqual(active?.uri.toString(), got.model);
      return active;
    };
    const second = await opened(2);
    assert.strictEqual(second.uri.scheme, "untitled");
    assert.strictEqual(
      vscode.Uri.file(second.uri.fsPath).fsPath,
      vscode.Uri.file(path.join(dir, "model-2.avl")).fsPath,
    );
    assert.strictEqual(second.languageId, "avl");
    assert.ok(!fs.existsSync(path.join(dir, "model-2.avl")), "nothing is written");
    assert.ok(second.getText().includes("sd7037.dat"));
    // Its airfoil file is found: no mark says that it is missing.
    const marks = () => vscode.languages.getDiagnostics(second.uri).map((d) => d.message);
    assert.deepStrictEqual(
      marks().filter((m) => m.includes("sd7037")),
      [],
    );
    // One step from the 3D view, which draws it as the sweep's own model.
    const geometry = (await api()).geometry;
    assert.ok(geometry, "the 3D view is there");
    const seen = new Promise<number>((resolve) => {
      const listening = geometry.onDidDraw((r) => {
        if (r.uri === second.uri.toString()) {
          listening.dispose();
          resolve(r.summary.surfaces);
        }
      });
    });
    await vscode.commands.executeCommand("volar.showGeometry");
    assert.strictEqual(await seen, 5);
    // Again: the same editor.
    const again = await opened(2);
    assert.strictEqual(again, second);
    // Without Ctrl: the row of the CSV.
    const row = wait("row-shown");
    editor.pressRow(doc, 'table.results tr[data-row="1"] a', false);
    assert.strictEqual((await row).row, 1);
    await vscode.window.showTextDocument(second);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });
  test("T1774: Open CSV opens the summary's CSV beside the form", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-open-csv-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncsv = "out.csv"\n`);
    const doc = await vscode.workspace.openTextDocument(file);
    const missing = (await a.sweepEditor.sweepSummary(doc)) as { csv: string };
    const refused = await a.sweepEditor.openFile(doc, missing.csv);
    assert.ok(refused !== undefined && refused.startsWith(`${missing.csv}: `), refused);
    fs.writeFileSync(path.join(dir, "out.csv"), "alpha,CL\n");
    const reply = (await a.sweepEditor.sweepSummary(doc)) as { csv: string };
    assert.strictEqual(await a.sweepEditor.openFile(doc, reply.csv), undefined);
    assert.strictEqual(
      vscode.window.activeTextEditor?.document.uri.fsPath,
      vscode.Uri.file(path.join(dir, "out.csv")).fsPath,
    );
  });
  test("T1786: Rerun failed writes and opens a sweep of the failed points", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const editor = a.sweepEditor;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-rerun-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncsv = "out.csv"\n`);
    const doc = await vscode.workspace.openTextDocument(file);
    assert.strictEqual(await editor.rerunFailed(doc), "out.csv is not written yet: run the sweep");
    fs.writeFileSync(path.join(dir, "out.csv"), "alpha,CL,error\n0,0.1,\n2,,singular\n4,,no, trim\n");
    const made = await editor.rerunFailed(doc);
    assert.ok(made instanceof vscode.Uri, String(made));
    assert.strictEqual(path.basename(made.fsPath), "t-failed.sweep.toml");
    const rerun = await vscode.workspace.openTextDocument(made);
    assert.deepStrictEqual(await editor.previewPoints(rerun), {
      parameters: ["alpha"],
      total: 2,
      points: [[2], [4]],
      geometries: 1,
      design_sets: 1,
    });
    assert.ok(rerun.getText().includes('csv = "out-failed.csv"'), rerun.getText());
    // A second rerun never overwrites the first.
    const again = await editor.rerunFailed(doc);
    assert.ok(again instanceof vscode.Uri);
    assert.strictEqual(path.basename(again.fsPath), "t-failed-2.sweep.toml");
    fs.writeFileSync(path.join(dir, "out.csv"), "alpha,CL,error\n0,0.1,\n");
    assert.strictEqual(await editor.rerunFailed(doc), "no point of out.csv failed");
  });
  test("T1805: Copy Failed Points as Parameters puts the failed points on the clipboard", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-copy-failed-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncsv = "out.csv"\n`);
    // No CSV yet: a warning and nothing copied.
    await vscode.env.clipboard.writeText("before");
    assert.strictEqual(await vscode.commands.executeCommand("volar.copyFailedParameters", file), undefined);
    assert.strictEqual(await vscode.env.clipboard.readText(), "before");
    fs.writeFileSync(path.join(dir, "out.csv"), "alpha,CL,error\n0,0.1,\n2,,singular\n4,,no, trim\n");
    const text = await vscode.commands.executeCommand<string>("volar.copyFailedParameters", file);
    const want = '[[parameter]]\npath = "alpha"\nvalues = [2, 4]\n';
    assert.strictEqual(text, want);
    assert.strictEqual(await vscode.env.clipboard.readText(), want);
  });
  test("T1808: Rerun Failed Sweep Points writes a sweep of the failed points from the tree", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-tree-rerun-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncsv = "out.csv"\n`);
    // No CSV yet: the editor's refusal.
    assert.strictEqual(
      await vscode.commands.executeCommand("volar.rerunFailedSweep", file, "file"),
      "out.csv is not written yet: run the sweep",
    );
    fs.writeFileSync(path.join(dir, "out.csv"), "alpha,CL,error\n0,0.1,\n2,,singular\n4,,no, trim\n");
    const made = await vscode.commands.executeCommand<vscode.Uri>("volar.rerunFailedSweep", file, "file");
    assert.ok(made instanceof vscode.Uri, String(made));
    assert.strictEqual(path.basename(made.fsPath), "t-failed.sweep.toml");
    assert.ok(fs.readFileSync(made.fsPath, "utf8").includes("values = [2, 4]"));
  });
  test("T1788: Complete the CSV passes the server's refusals on", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-complete-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, `${TEXT}\n[output]\ncsv = "out.csv"\n`);
    const doc = await vscode.workspace.openTextDocument(file);
    assert.strictEqual(await a.sweepEditor.completeCsv(doc), "out.csv is not written yet: run the sweep");
  });
  test("T1760: an absolute companion path opens", async () => {
    const a = await api();
    assert.ok(a.sweepEditor, "the server is running");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-companion-"));
    const file = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(file.fsPath, TEXT);
    const run = path.join(dir, "vanilla.run");
    fs.writeFileSync(run, "\n");
    const doc = await vscode.workspace.openTextDocument(file);
    assert.strictEqual(await a.sweepEditor.openFile(doc, run), undefined);
    assert.strictEqual(vscode.window.activeTextEditor?.document.uri.fsPath, vscode.Uri.file(run).fsPath);
  });
  test("T1762: New Sweep File writes a starter beside the .avl file and never overwrites", async () => {
    await api();
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-new-"));
    const avl = vscode.Uri.file(path.join(dir, "vanilla.avl"));
    fs.writeFileSync(avl.fsPath, "Vanilla\n");
    const first = await vscode.commands.executeCommand<vscode.Uri>("volar.newSweepFile", avl);
    assert.ok(first);
    assert.strictEqual(path.basename(first.fsPath), "vanilla.sweep.toml");
    const text = fs.readFileSync(first.fsPath, "utf8");
    assert.ok(text.includes('model = "vanilla.avl"'), text);
    fs.writeFileSync(first.fsPath, "# mine\n");
    const second = await vscode.commands.executeCommand<vscode.Uri>("volar.newSweepFile", avl);
    assert.ok(second);
    assert.strictEqual(path.basename(second.fsPath), "vanilla-2.sweep.toml");
    assert.strictEqual(fs.readFileSync(first.fsPath, "utf8"), "# mine\n");
    // T2834: a run's results go to the CSV of the same name; one that is there already is not written over.
    assert.ok(text.endsWith('\ncsv = "vanilla.csv"\n'), text);
    assert.ok(fs.readFileSync(second.fsPath, "utf8").endsWith('\ncsv = "vanilla-2.csv"\n'));
    fs.writeFileSync(path.join(dir, "vanilla-3.csv"), "mine\n");
    const fourth = await vscode.commands.executeCommand<vscode.Uri>("volar.newSweepFile", avl);
    assert.strictEqual(path.basename(fourth.fsPath), "vanilla-4.sweep.toml");
  });

  // T2592: plane's case 1 trims alpha to CL.
  test("New Sweep File writes the trimmed drag polar for a model that trims to CL", async () => {
    await api();
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-polar-"));
    const write = async (name: string, kind: string) => {
      for (const f of [`${name}.avl`, `${name}.run`]) {
        fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
      }
      const avl = vscode.Uri.file(path.join(dir, `${name}.avl`));
      const made = await vscode.commands.executeCommand<vscode.Uri>("volar.newSweepFile", avl, kind);
      assert.ok(made);
      return made;
    };
    const polar = await write("plane", "polar");
    assert.strictEqual(path.basename(polar.fsPath), "plane.sweep.toml");
    const text = fs.readFileSync(polar.fsPath, "utf8");
    assert.ok(text.includes('model = "plane.avl"\ncase = 1\n') && text.includes('path = "CL"'), text);
    // The language server takes it: no errors on it.
    await vscode.workspace.openTextDocument(polar);
    const errors = vscode.languages.getDiagnostics(polar).filter((d) => d.severity === vscode.DiagnosticSeverity.Error);
    assert.deepStrictEqual(errors, []);
    const alpha = await write("plane", "alpha");
    assert.strictEqual(path.basename(alpha.fsPath), "plane-2.sweep.toml");
    assert.ok(fs.readFileSync(alpha.fsPath, "utf8").includes('path = "alpha"'));
  });

  // T2478: Rename Symbol from a sweep path (T2476), on copies.
  test("renaming a sweep path's control edits the model, run and sweep copies", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-sweep-rename-"));
    for (const f of ["bd.avl", "bd.run"]) {
      fs.copyFileSync(path.join(folder.uri.fsPath, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "r.sweep.toml"));
    fs.writeFileSync(uri.fsPath, '[sweep]\nmodel = "bd.avl"\n\n[[parameter]]\npath = "rudder"\nvalues = [0, 2]\n');
    const doc = await vscode.workspace.openTextDocument(uri);
    assert.strictEqual(doc.languageId, "volar-sweep");
    const end = Date.now() + 20000;
    let edit: vscode.WorkspaceEdit | undefined;
    while (edit === undefined && Date.now() < end) {
      try {
        edit = await vscode.commands.executeCommand<vscode.WorkspaceEdit>(
          "vscode.executeDocumentRenameProvider",
          uri,
          new vscode.Position(4, 10),
          "yaw_flap",
        );
      } catch {
        edit = undefined;
      }
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(edit);
    const files = edit
      .entries()
      .map(([u, es]) => [path.basename(u.fsPath), es.length] as [string, number])
      .sort();
    assert.deepStrictEqual(
      files.map(([f]) => f),
      ["bd.avl", "bd.run", "r.sweep.toml"],
    );
    assert.deepStrictEqual(files[0], ["bd.avl", 3]);
    assert.deepStrictEqual(files[2], ["r.sweep.toml", 1]);
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.strictEqual(doc.lineAt(4).text, 'path = "yaw_flap"');
    await removeFolder(dir);
  });
});
