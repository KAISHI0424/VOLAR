// T2845, T2846: the root locus panel in a real VS Code: the command draws
// every run case's roots, the limits and an eigenvalue file change the plot,
// a click finds the mode in the results panel, and the plot saves as SVG.

import * as assert from "assert";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { layout } from "./layout";
import { assertCopied, assertPictureOf } from "./png";
import type { RootsDrawn, RootsPanel } from "../panels/roots";

function next<T>(event: vscode.Event<T>, what: string, ok: (v: T) => boolean = () => true): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      sub.dispose();
      reject(new Error(`timed out waiting for ${what}`));
    }, 30000);
    const sub = event((v) => {
      if (ok(v)) {
        clearTimeout(timer);
        sub.dispose();
        resolve(v);
      }
    });
  });
}

suite("Root locus panel", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  test("T2845, T2846: bd.avl's roots, limits, an overlay, a click and the SVG file", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const file = (name: string) => vscode.Uri.file(path.join(folder.uri.fsPath, name));
    const uri = file("bd.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { roots, results, tree } = await ext.activate();
    assert.ok(roots && results && tree);
    await tree.refresh();
    const panel: RootsPanel = roots;
    const drawn = (what: string, ok: (d: RootsDrawn) => boolean) => next(panel.onDidDraw, what, ok);

    const first = drawn("the plot", (d) => d.roots > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showRootLocus", uri), true);
    const plot = await first;
    assert.deepStrictEqual(plot.cases, [1, 2, 3, 4, 5, 6, 7]);
    assert.deepStrictEqual([plot.crosses, plot.selected, plot.note, plot.errors], [0, 0, "", []]);
    assert.strictEqual(plot.parameters.length, 8, "a heading and a row per case");
    assert.deepStrictEqual(plot.parameters[0].slice(0, 6), ["case", "alpha", "beta", "CL", "CDo", "bank"]);
    assert.deepStrictEqual([plot.parameters[2][0], plot.parameters[2][5]], ["2", "10"]);

    // T2899: a narrow panel's plot stays in view: its limits, options and table are under it.
    const thin = drawn("the narrow panel", (d) => d.place.width <= 400);
    await layout(0.75, 0.25);
    const { place } = await thin;
    assert.deepStrictEqual([...place.under].sort(), ["limits", "options", "table"]);
    assert.ok(place.top < 150, `the plot starts ${place.top} pixels down`);
    const wide = drawn("the wide panel", (d) => d.place.width > 480);
    await layout(0.3, 0.7);
    assert.deepStrictEqual((await wide).place.under, []);

    const box = next(panel.onDidHover, "the hover box");
    panel.hover(2, 0);
    const lines = await box;
    assert.ok(lines);
    assert.match(lines[0], /^Case 2, /);

    const narrow = drawn("the limits", (d) => d.limits.y !== "auto");
    panel.setLimits("y", "0 2");
    const cut = await narrow;
    assert.deepStrictEqual([cut.limits.y, cut.errors], ["0 2", []]);
    assert.ok(cut.roots > 0 && cut.roots < plot.roots, `${cut.roots} of ${plot.roots}`);
    const back = drawn("auto", (d) => d.limits.y === "auto");
    panel.setLimits("y", "");
    assert.strictEqual((await back).roots, plot.roots);
    // T2910: a box dragged over the plot sets both limits, a double-click takes them back.
    // One given up with Escape sets nothing: the first limits drawn are of the other. The press took the keys from the
    // editor. A new size may draw the plot again before that, with the limits it has, as `auto` typed once
    // more does here (T3134).
    await vscode.commands.executeCommand("workbench.action.focusFirstEditorGroup");
    const boxed = drawn("the box", (d) => d.limits.x !== "auto" || d.limits.y !== "auto");
    const keys = next(panel.onDidAct, "the plot has the keys", (k) => k);
    panel.setLimits("y", "");
    panel.zoom([0.2, 0.5], [0.4, 0.9], true);
    panel.zoom([0.95, 0.9], [0.5, 0.1]);
    const zoomed = await boxed;
    await keys;
    assert.match(zoomed.limits.x, /^-?[\d.]+ -?[\d.]+ [\d.]+$/);
    assert.match(zoomed.limits.y, /^-?[\d.]+ -?[\d.]+ [\d.]+$/);
    assert.deepStrictEqual(zoomed.errors, []);
    assert.ok(zoomed.roots > 0 && zoomed.roots < plot.roots, `${zoomed.roots} of ${plot.roots}`);
    const whole = drawn("the whole plot", (d) => d.limits.x === "auto" && d.limits.y === "auto");
    panel.zoom();
    assert.strictEqual((await whole).roots, plot.roots);

    // An eigenvalue file, as AVL's W writes it.
    const eig = file("overlay-test.eig");
    await vscode.workspace.fs.writeFile(eig, Buffer.from("#\n#\n#\n 1 -1.0 1.0\n 1 -1.0 -1.0\n 2 -2.0 0.0\n"));
    const over = drawn("the overlay", (d) => d.crosses > 0);
    await panel.overlay(eig);
    const both = await over;
    assert.deepStrictEqual([both.crosses, both.note], [2, "Over the plot (+): overlay-test.eig"]);
    const off = drawn("no overlay", (d) => d.crosses === 0);
    panel.press("options/overlay");
    assert.strictEqual((await off).note, "");
    await vscode.workspace.fs.writeFile(eig, Buffer.from("not one"));
    const refused = drawn("the refusal", (d) => d.note !== "");
    await panel.overlay(eig);
    await vscode.workspace.fs.delete(eig);
    assert.strictEqual(
      (await refused).note,
      "overlay-test.eig: not an eigenvalue file: it has fewer than the three lines of its heading",
    );

    // A click: the mode's case runs with its modes, whose row the results show.
    const picked = next(panel.onDidPickMode, "the pick");
    const marked = drawn("the mark", (d) => d.selected === 1);
    // The results open beside the plot, which then has half its width, a while after they are there: T3180, also
    // when the text to its left is the active editor, as it is until VS Code has seen the click.
    await vscode.commands.executeCommand("workbench.action.focusFirstEditorGroup");
    const halved = drawn("the plot beside the results", (d) => d.place.width < 0.75 * both.place.width);
    panel.hover(2, 1, true);
    const pick = await picked;
    await marked;
    assert.deepStrictEqual([pick.uri, pick.case], [uri.toString(), 2]);
    for (let k = 0; k < 300 && !results.revealMode(uri.toString(), 2, pick.mode); k++) {
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.ok(results.revealMode(uri.toString(), 2, pick.mode));
    assert.strictEqual(results.revealMode(uri.toString(), 3, 0), false, "another case isn't shown");
    await halved;

    // T2887: a note, which the click on a root leaves alone.
    const noted = next(panel.onDidChangeNotes, "the note");
    panel.note({ action: "put", x: 0.5, y: 0.25, text: "Dutch roll" });
    const [note] = await noted;
    assert.strictEqual(note.text, "Dutch roll");
    assert.ok(Math.abs(note.x - 0.5) < 0.01 && Math.abs(note.y - 0.25) < 0.01, `${note.x}, ${note.y}`);

    const target = file("bd.roots.svg");
    const saved = next(panel.onDidSave, "the SVG file");
    panel.savePlot(target);
    assert.strictEqual((await saved).toString(), target.toString());
    const text = Buffer.from(await vscode.workspace.fs.readFile(target)).toString("utf8");
    await vscode.workspace.fs.delete(target);
    assert.ok(text.includes(">bd.avl, every run case</text>"));
    // T2883: and its picture.
    const picture = file("bd.roots.png");
    const drawnTo = next(panel.onDidSave, "the PNG file");
    panel.savePlot(picture);
    await drawnTo;
    assertPictureOf(Buffer.from(await vscode.workspace.fs.readFile(picture)), text);
    // T2884: the same picture for the clipboard.
    const copied = next(panel.onDidCopyPicture, "the picture copied");
    panel.press("options/copy");
    assertCopied(await copied, Buffer.from(await vscode.workspace.fs.readFile(picture)));
    await vscode.workspace.fs.delete(picture);
    assert.strictEqual((text.match(/<circle class="root /g) ?? []).length, plot.roots);
    assert.match(text, /<text class="note" [^>]*>Dutch roll<\/text><\/svg>\n<\/svg>\n$/);
  });

  test("T2902: the compared case's roots are joined to the run's own", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { roots, results } = await ext.activate();
    assert.ok(roots && results);
    const plain = "bd.avl, every run case";
    const drawn = (what: string, moved: boolean, title: string) =>
      next(roots.onDidDraw, what, (d) => d.moved > 0 === moved && d.title === title);
    let plot = drawn("the plot", false, plain);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showRootLocus", uri), true);
    await plot;
    await vscode.commands.executeCommand("volar.showModes", uri, 3);
    const both = `${plain}. Thin lines: case 3 from case 2 (small circles)`;
    plot = drawn("the lines", true, both);
    assert.strictEqual(await vscode.commands.executeCommand("volar.compareCase", 2), true);
    const { moved, roots: count } = await plot;
    assert.ok(moved >= 5 && moved <= 8, String(moved));
    assert.ok(count > 7 * 4, "every case's roots are still there");
    // Found again, they are still joined; Clear differences takes the lines away.
    plot = drawn("the plot again", true, both);
    roots.press("options/again");
    await plot;
    plot = drawn("no lines", false, plain);
    assert.strictEqual(results.clearDifferences(), true);
    await plot;
    // A run without modes has no roots to join.
    let lines = 0;
    const sub = roots.onDidDraw((d) => (lines += d.moved));
    await vscode.commands.executeCommand("volar.runCase", uri, 3);
    assert.strictEqual(await vscode.commands.executeCommand("volar.compareCase", 2), true);
    plot = drawn("the plot at last", false, plain);
    roots.press("options/again");
    await plot;
    sub.dispose();
    assert.strictEqual(lines, 0);
    assert.strictEqual(results.clearDifferences(), true);
  });
});
