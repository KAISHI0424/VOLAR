// T1952: the sweep quick fixes from volar-lsp (T1946) reach a real VS Code:
// an unknown [output] column offers the nearest known names.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { removeFolder } from "./folders";
import { quickFixes } from "./code-actions";

const TEXT = `[sweep]
model = "vanilla.avl"

[[parameter]]
path = "alpha"
values = [0, 2]

[output]
columns = ["CL", "Cmm"]
`;

suite("sweep quick fixes", () => {
  test("an unknown column offers Cm, Cmq and Cma", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-fix-"));
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(uri.fsPath, TEXT);
    const doc = await vscode.workspace.openTextDocument(uri);
    assert.strictEqual(doc.languageId, "volar-sweep");
    const line = new vscode.Range(8, 0, 8, 0);
    // The client may still be starting: retry until the fixes come back.
    const end = Date.now() + 20000;
    let titles: string[] = [];
    while (Date.now() < end) {
      const actions = await quickFixes(uri, line);
      // Only fixes that edit the file: VS Code 1.151's own "Fix" and
      // "Explain" (chat commands) come back too.
      titles = (actions ?? []).filter((a) => a.edit !== undefined).map((a) => a.title);
      if (titles.length > 0) {
        break;
      }
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.deepStrictEqual(titles, ["Change to `Cm`", "Change to `Cmq`", "Change to `Cma`"]);
    await removeFolder(dir);
  });

  // T3957: VS Code drops the question when a provider is registered meanwhile.
  test("the tests ask for quick fixes again when VS Code cancels the question", async () => {
    const doc = await vscode.workspace.openTextDocument({ language: "plaintext", content: "a\n" });
    let asked = 0;
    const title = "a slow fix";
    const slow: vscode.CodeActionProvider = {
      provideCodeActions: async () => {
        asked++;
        await new Promise((r) => setTimeout(r, 500));
        return [new vscode.CodeAction(title, vscode.CodeActionKind.QuickFix)];
      },
    };
    const none: vscode.CodeActionProvider = { provideCodeActions: () => [] };
    const registered = [vscode.languages.registerCodeActionsProvider("plaintext", slow)];
    const range = new vscode.Range(0, 0, 0, 1);
    const during = async <T>(question: () => Thenable<T>): Promise<T> => {
      const [before, answer] = [asked, question()];
      while (asked === before) {
        await new Promise((r) => setTimeout(r, 10));
      }
      registered.push(vscode.languages.registerCodeActionsProvider("plaintext", none));
      return answer;
    };
    try {
      await assert.rejects(
        during(() =>
          vscode.commands.executeCommand(
            "vscode.executeCodeActionProvider",
            doc.uri,
            range,
            vscode.CodeActionKind.QuickFix.value,
          ),
        ),
        /Canceled/,
      );
      const found = await during(() => quickFixes(doc.uri, range));
      assert.strictEqual(found.filter((a) => a.title === title).length, 1);
    } finally {
      registered.forEach((r) => r.dispose());
    }
  });

  // T3083: every mark with one right answer, in one command of VS Code's own.
  test("Fix All puts five misspelt names right at once", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-fix-all-"));
    const runs = path.resolve(__dirname, "..", "..", "..", "..", "reference", "avl-3.52", "runs");
    for (const f of ["vanilla.avl", "sd7037.dat"]) {
      fs.copyFileSync(path.join(runs, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    const right = TEXT.replace('"Cmm"]', '"stall_margin", "neutral_point"]\nsensitivities = ["Sref"]');
    const names = [
      ["model =", "modle ="],
      ['"alpha"', '"alhpa"'],
      ["stall_margin", "stall_margn"],
      ["neutral_point", "neutral_poin"],
      ["sensitivities", "sensitivites"],
    ];
    const wrong = names.reduce((text, [to, from]) => text.replace(to, from), right);
    fs.writeFileSync(uri.fsPath, wrong);
    const doc = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(doc);
    // The client may still be starting: ask again until the text is another.
    const end = Date.now() + 20000;
    while (doc.getText() === wrong && Date.now() < end) {
      await vscode.commands.executeCommand("editor.action.fixAll");
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.strictEqual(doc.getText().replace(/\r\n/g, "\n"), right);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
  });

  // T2315: a misspelt model name offers the file beside the sweep file (T2313).
  test("a misspelt model name offers vanilla.avl", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-fix-file-"));
    fs.writeFileSync(path.join(dir, "vanilla.avl"), "x\n");
    const uri = vscode.Uri.file(path.join(dir, "t.sweep.toml"));
    fs.writeFileSync(uri.fsPath, TEXT.replace('"vanilla.avl"', '"vanila.avl"'));
    const doc = await vscode.workspace.openTextDocument(uri);
    assert.strictEqual(doc.languageId, "volar-sweep");
    const line = new vscode.Range(1, 0, 1, 0);
    const end = Date.now() + 20000;
    let titles: string[] = [];
    while (Date.now() < end) {
      const actions = await quickFixes(uri, line);
      titles = (actions ?? []).filter((a) => a.edit !== undefined).map((a) => a.title);
      if (titles.length > 0) {
        break;
      }
      await new Promise((r) => setTimeout(r, 250));
    }
    assert.deepStrictEqual(titles, ["Change to `vanilla.avl`"]);
    await removeFolder(dir);
  });

  // T2428: a .run file's unknown control name is marked (T2424) and
  // offers the model's control (T2425); applying it clears the mark.
  test("bd.run: a misspelt rudder line offers rudder", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const runs = path.resolve(__dirname, "..", "..", "..", "..", "reference", "avl-3.52", "runs");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-fix-run-"));
    fs.copyFileSync(path.join(runs, "bd.avl"), path.join(dir, "bd.avl"));
    const text = fs
      .readFileSync(path.join(runs, "bd.run"), "utf8")
      .replace(/\r\n/g, "\n")
      .replace(" rudder       ->", " rudderr      ->");
    const uri = vscode.Uri.file(path.join(dir, "bd.run"));
    fs.writeFileSync(uri.fsPath, text);
    const doc = await vscode.workspace.openTextDocument(uri);
    assert.strictEqual(doc.languageId, "avl-run");
    const row = text.split("\n").findIndex((l) => l.startsWith(" rudderr "));
    const end = Date.now() + 20000;
    let marks: vscode.Diagnostic[] = [];
    while (marks.length === 0 && Date.now() < end) {
      marks = vscode.languages.getDiagnostics(uri);
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(
      marks.map((d) => [d.range.start.line, d.message]),
      [
        [row, "Ignoring unrecognized variable: rudderr"],
        // T3566: on the case's header, what comes of it.
        [2, `run case 1 can't be trimmed: without the ignored line ${row + 1}, \`rudder\` has no constraint`],
      ],
    );
    const actions = await quickFixes(uri, new vscode.Range(row, 0, row, 0));
    const fixes = (actions ?? []).filter((a) => a.edit !== undefined);
    assert.deepStrictEqual(
      fixes.map((a) => a.title),
      ["Change to `rudder`"],
    );
    assert.ok(fixes[0].edit && (await vscode.workspace.applyEdit(fixes[0].edit)));
    assert.ok(doc.lineAt(row).text.startsWith(" rudder       ->"), doc.lineAt(row).text);
    const cleared = Date.now() + 20000;
    while (vscode.languages.getDiagnostics(uri).length > 0 && Date.now() < cleared) {
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.deepStrictEqual(vscode.languages.getDiagnostics(uri), []);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
  });

  // T3014: vanilla's tail lies inside the cores of the wing's wake: the hint
  // on its name offers the CORE line, and goes once it is there.
  test("vanilla.avl: the hint on H-stab offers a CORE line", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const runs = path.resolve(__dirname, "..", "..", "..", "..", "reference", "avl-3.52", "runs");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-fix-core-"));
    fs.copyFileSync(path.join(runs, "sd7037.dat"), path.join(dir, "sd7037.dat"));
    const text = fs.readFileSync(path.join(runs, "vanilla.avl"), "utf8").replace(/\r\n/g, "\n");
    const uri = vscode.Uri.file(path.join(dir, "vanilla.avl"));
    fs.writeFileSync(uri.fsPath, text);
    const doc = await vscode.workspace.openTextDocument(uri);
    const row = text.split("\n").findIndex((l) => l.trim() === "H-stab");
    const hints = () => vscode.languages.getDiagnostics(uri).filter((d) => d.message.startsWith("the wake of "));
    const until = async (what: string, ok: () => boolean) => {
      const end = Date.now() + 20000;
      while (!ok()) {
        assert.ok(Date.now() < end, `timed out waiting for ${what}`);
        await new Promise((r) => setTimeout(r, 100));
      }
    };
    await until("the hint", () => hints().length === 1);
    const [hint] = hints();
    assert.deepStrictEqual([hint?.range.start.line, hint?.severity], [row, vscode.DiagnosticSeverity.Hint]);
    // T4062: with a link to the page on it, which has a section of that name.
    const code = hint?.code;
    assert.ok(typeof code === "object", String(code));
    assert.strictEqual(code.value, "a-wake-that-passes-close-to-a-tail");
    const page = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/model-notes.md";
    assert.strictEqual(code.target.toString(true), `${page}#${code.value}`);
    const actions = await quickFixes(uri, new vscode.Range(row, 0, row, 0));
    const fix = actions.find((a) => a.title === "Add `CORE` 0 0.22 1");
    assert.ok(fix?.edit, actions.map((a) => a.title).join("; "));
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
    const now = doc.getText().replace(/\r\n/g, "\n");
    assert.strictEqual(now.replace("CORE\n0 0.22 1\nSURFACE", "SURFACE"), text);
    assert.notStrictEqual(now, text);
    await until("no hint", () => hints().length === 0);
    await vscode.window.showTextDocument(doc);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
  });

  // T3964: a wing in two panels without COMPONENT lines: the note on the outer
  // one's name offers one number for both, and goes once they have it.
  test("two panels of a wing get one COMPONENT", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-fix-split-"));
    const panel = (name: string, from: number, own = "") =>
      `SURFACE\n${name}\n4 1.0 5 1.0\n${own}SECTION\n0 ${from} 0 1 0\nSECTION\n0 ${from + 2} 0 1 0\n`;
    const model = (own: string) => `wing\n0.0\n0 0 0.0\n8. 1. 8.\n0 0 0\n${panel("In", 0, own)}${panel("Out", 2, own)}`;
    const uri = vscode.Uri.file(path.join(dir, "panels.avl"));
    fs.writeFileSync(uri.fsPath, model(""));
    const doc = await vscode.workspace.openTextDocument(uri);
    const row = model("").split("\n").indexOf("Out");
    const notes = () => vscode.languages.getDiagnostics(uri).filter((d) => d.message.includes("meet at their ends"));
    const until = async (what: string, ok: () => boolean) => {
      const end = Date.now() + 20000;
      while (!ok()) {
        assert.ok(Date.now() < end, `timed out waiting for ${what}`);
        await new Promise((r) => setTimeout(r, 100));
      }
    };
    await until("the note", () => notes().length === 1);
    const [note] = notes();
    assert.deepStrictEqual([note?.range.start.line, note?.severity], [row, vscode.DiagnosticSeverity.Information]);
    const actions = await quickFixes(uri, new vscode.Range(row, 0, row, 0));
    const fix = actions.find((a) => a.title === "Put In and Out in COMPONENT 1");
    assert.ok(fix?.edit, actions.map((a) => a.title).join("; "));
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
    assert.strictEqual(doc.getText().replace(/\r\n/g, "\n"), model("COMPONENT\n1\n"));
    await until("no note", () => notes().length === 0);
    await vscode.window.showTextDocument(doc);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
  });

  // T2577: NACA 23012, which AVL misreads (T2572), becomes an AFILE of the
  // real section, written beside the model; the warnings go away.
  test("NACA 23012 becomes the real section's file", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-fix-naca-"));
    const section = (y: number, airfoil: string) => `SECTION\n0 ${y} 0 1 0\n${airfoil}\n`;
    const wing = (airfoil: string) =>
      `wing\n0.0\n0 0 0.0\n6. 1. 6.\n0.25 0. 0.\nSURFACE\nWing\n8 1.0 20 1.0\nYDUPLICATE\n0.0\n${section(0, airfoil)}${section(3, airfoil)}`;
    const uri = vscode.Uri.file(path.join(dir, "w.avl"));
    fs.writeFileSync(uri.fsPath, wing("NACA\n23012"));
    const doc = await vscode.workspace.openTextDocument(uri);
    assert.strictEqual(doc.languageId, "avl");
    const until = async (what: string, ok: () => boolean) => {
      const end = Date.now() + 20000;
      while (!ok()) {
        assert.ok(Date.now() < end, `timed out waiting for ${what}`);
        await new Promise((r) => setTimeout(r, 100));
      }
    };
    await until("the warnings", () => vscode.languages.getDiagnostics(uri).length === 2);
    const actions = await quickFixes(uri, new vscode.Range(13, 0, 13, 0));
    const title = "Use the real NACA 23012 for 2 sections (AFILE naca23012.dat)";
    const fix = actions.find((a) => a.title === title);
    assert.ok(fix?.command, actions.map((a) => a.title).join("; "));
    const [name, args] = [fix.command.command, fix.command.arguments ?? []];
    assert.strictEqual(await vscode.commands.executeCommand(name, ...args), true);
    assert.strictEqual(doc.getText(), wing("AFILE\nnaca23012.dat"));
    const lines = fs.readFileSync(path.join(dir, "naca23012.dat"), "utf8").split("\n");
    assert.deepStrictEqual([lines[0], lines[100], lines.length], ["NACA 23012", " 0.0000000  0.0000000", 201]);
    await until("no warnings", () => vscode.languages.getDiagnostics(uri).length === 0);
    // The file is never written over.
    const { showErrorMessage } = vscode.window;
    const said: string[] = [];
    Object.assign(vscode.window, { showErrorMessage: (m: string) => (said.push(m), Promise.resolve(undefined)) });
    try {
      assert.strictEqual(await vscode.commands.executeCommand(name, ...args), false);
    } finally {
      Object.assign(vscode.window, { showErrorMessage });
    }
    assert.ok(said.length === 1 && said[0].startsWith("VOLAR: can't write naca23012.dat: EEXIST"), said.join());
    assert.strictEqual(doc.getText(), wing("AFILE\nnaca23012.dat"));
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await removeFolder(dir);
  });

  // T2581: New Airfoil File, with the box's answers typed by the test.
  test("New Airfoil File writes a section beside the model", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { client } = await ext.activate();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-new-airfoil-"));
    const avl = vscode.Uri.file(path.join(dir, "w.avl"));
    fs.writeFileSync(avl.fsPath, "w\n0\n0 0 0\n1 1 1\n0 0 0\n");
    const { showInputBox, showInformationMessage } = vscode.window;
    let refusals: unknown[] = [];
    const said: string[] = [];
    const run = async (typed: string | undefined, before: string[] = []) => {
      refusals = [];
      Object.assign(vscode.window, {
        showInputBox: async (o: vscode.InputBoxOptions) => {
          for (const t of [...before, ...(typed === undefined ? [] : [typed])]) {
            refusals.push(await o.validateInput?.(t));
          }
          return typed;
        },
        showInformationMessage: (m: string) => (said.push(m), Promise.resolve(undefined)),
      });
      try {
        return await vscode.commands.executeCommand<vscode.Uri | undefined>("volar.newAirfoilFile", avl);
      } finally {
        Object.assign(vscode.window, { showInputBox, showInformationMessage });
      }
    };
    const files = () => fs.readdirSync(dir).sort();
    const first = await run("23012", ["", "4012"]);
    assert.deepStrictEqual(refusals, [
      "NACA : give the 4 or 5 digits of a NACA section, such as 2412 or 23012",
      "NACA 4012: a camber (the first digit) needs its position (the second)",
      undefined,
    ]);
    assert.strictEqual(path.basename(first?.fsPath ?? ""), "naca23012.dat");
    assert.strictEqual(vscode.window.activeTextEditor?.document.uri.fsPath, first?.fsPath);
    const text = fs.readFileSync(path.join(dir, "naca23012.dat"), "utf8");
    assert.ok(text.startsWith("NACA 23012\n 1.0000278  0.0012597\n"), text.slice(0, 60));
    // The same again opens the file; another text in it is kept.
    assert.strictEqual((await run("23012"))?.fsPath, first?.fsPath);
    assert.deepStrictEqual(files(), ["naca23012.dat", "w.avl"]);
    fs.writeFileSync(path.join(dir, "naca2412-t11.5.dat"), "mine\n");
    assert.strictEqual(path.basename((await run("2412 11.5"))?.fsPath ?? ""), "naca2412-t11.5-2.dat");
    assert.strictEqual(fs.readFileSync(path.join(dir, "naca2412-t11.5.dat"), "utf8"), "mine\n");
    assert.deepStrictEqual(said, [
      "VOLAR: naca23012.dat (NACA 23012) is written; a section uses it with AFILE",
      "VOLAR: naca23012.dat (NACA 23012) is there already; a section uses it with AFILE",
      "VOLAR: naca2412-t11.5-2.dat (NACA 2412 at 11.5 % thickness) is written; a section uses it with AFILE",
    ]);
    // Escape writes nothing.
    assert.strictEqual(await run(undefined), undefined);
    assert.deepStrictEqual(files(), ["naca23012.dat", "naca2412-t11.5-2.dat", "naca2412-t11.5.dat", "w.avl"]);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });
});
