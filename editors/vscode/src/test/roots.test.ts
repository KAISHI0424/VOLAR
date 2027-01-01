// T2845, T2846: the root locus panel in a real VS Code: the command draws
// every run case's roots, the limits and an eigenvalue file change the plot,
// a click finds the mode in the results panel, and the plot saves as SVG.

import * as assert from "assert";
import { execFileSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { layout } from "./layout";
import { assertCopied, assertPictureOf, unlike } from "./png";
import { removeFolder } from "./folders";
import { MODES_TABLE } from "../panels/results-tables";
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

/** The eigenvalue file that the program beside the server writes itself with `args`. */
async function ownFile(serverPath: string | undefined, args: string[]): Promise<Buffer> {
  const volar = path.join(path.dirname(serverPath ?? ""), `volar${process.platform === "win32" ? ".exe" : ""}`);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-eig-"));
  try {
    const file = path.join(dir, "own.eig");
    execFileSync(volar, [...args, "--quiet", "--eig", file]);
    return fs.readFileSync(file);
  } finally {
    await removeFolder(dir);
  }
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
    // T3699: the table goes on at the right there, and in the wide panel not.
    assert.deepStrictEqual(place.more, { table: "right" });
    // T2955: and its run cases stay at the left edge with the table at its far right.
    assert.deepStrictEqual(place.first, { table: 0 });
    const wide = drawn("the wide panel", (d) => d.place.width > 480);
    await layout(0.3, 0.7);
    const { place: roomy } = await wide;
    assert.deepStrictEqual([roomy.under, roomy.more], [[], { table: "" }]);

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
    // T2870: which is what the panel shows, pixel by pixel.
    const shown = next(panel.onDidPicture, "the plot on show");
    panel.askShown();
    const pixels = unlike(Buffer.from(await vscode.workspace.fs.readFile(picture)), await shown);
    assert.strictEqual(pixels, 0);
    // T2884: the same picture for the clipboard.
    const copied = next(panel.onDidCopyPicture, "the picture copied");
    panel.press("options/copy");
    assertCopied(await copied, Buffer.from(await vscode.workspace.fs.readFile(picture)));
    await vscode.workspace.fs.delete(picture);
    assert.strictEqual((text.match(/<circle class="root /g) ?? []).length, plot.roots);
    assert.match(text, /<text class="note" [^>]*>Dutch roll<\/text><\/svg>\n<\/svg>\n$/);
  });

  test("T3285: the curves of a sweep of a run case, over its speed and over a damper's gain", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { roots, serverPath } = await ext.activate();
    assert.ok(roots);
    const drawn = (what: string, ok: (d: RootsDrawn) => boolean) => next(roots.onDidDraw, what, ok);
    const first = drawn("the plot", (d) => d.roots > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showRootLocus", uri), true);
    const plain = await first;
    assert.deepStrictEqual([plain.curves, plain.dots, plain.sweep], [0, 0, { what: "" }]);

    // T3271: every run case's roots, without a sweep.
    const cases = vscode.Uri.file(path.join(folder.uri.fsPath, "bd-cases.eig"));
    const every = next(roots.onDidSaveEigenvalues, "the file of every case");
    roots.saveEigenvalueFile(cases);
    assert.strictEqual((await every).said, "VOLAR: wrote bd-cases.eig, with the modes of 7 run cases.");
    const seven = Buffer.from(await vscode.workspace.fs.readFile(cases));
    await vscode.workspace.fs.delete(cases);
    assert.deepStrictEqual(seven, await ownFile(serverPath, ["modes", uri.fsPath, "--case=all"]));

    // The first case over its speed, from half to one and a half times its own.
    let curves = drawn("the speed's curves", (d) => d.curves > 0);
    roots.setSweep("what", "speed");
    const speed = await curves;
    assert.deepStrictEqual(speed.sweep, { what: "speed", case: "1", range: "2.82:8.47:21" });
    assert.deepStrictEqual([speed.curves, speed.dots, speed.note, speed.roots], [5, 105, "", plain.roots]);
    // T3294: the heading ends with what `volar locus --crossings` finds.
    assert.strictEqual(
      speed.title,
      "bd.avl, every run case. Curves: case 1, velocity from 2.82 to 8.47 (large dots). The phugoid turns stable at 3.6254",
    );
    assert.deepStrictEqual([plain.rings, speed.rings], [0, 1]);
    const box = next(roots.onDidHover, "the hover box");
    roots.hover(0, 20);
    const lines = await box;
    assert.strictEqual(lines?.[0], "Case 1, velocity 8.47: roll");

    // T3290: the damping ratios under it, whose dots say the same as the roots'.
    assert.deepStrictEqual(speed.lower, { of: "", lines: 0, dots: 0 });
    curves = drawn("the damping under the roots", (d) => d.lower.of === "damping");
    roots.setSweep("lower", "damping");
    const damped = await curves;
    assert.deepStrictEqual([damped.lower, damped.dots, damped.rings], [{ of: "damping", lines: 3, dots: 63 }, 105, 2]);
    const under = next(roots.onDidHover, "the hover box of the lower plot");
    roots.hover(0, 105);
    assert.match(String((await under)?.[0]), /^Case 1, velocity 2\.82: (short period|phugoid|Dutch roll)$/);
    const picture = vscode.Uri.file(path.join(folder.uri.fsPath, "bd-damping.svg"));
    const kept = next(roots.onDidSave, "the SVG file with the damping");
    roots.savePlot(picture);
    await kept;
    const both = Buffer.from(await vscode.workspace.fs.readFile(picture)).toString("utf8");
    await vscode.workspace.fs.delete(picture);
    assert.deepStrictEqual(
      ["curve c0", "curve lower c0"].map((c) => both.match(new RegExp(`<path class="${c}"`, "g"))?.length),
      [5, 3],
    );
    curves = drawn("the roots alone again", (d) => d.lower.of === "" && d.dots === 105);
    roots.setSweep("lower", "");
    await curves;

    // T3293: the curves as a table, a row per dot of the roots' plot.
    assert.deepStrictEqual([plain.csv, damped.csv], [false, true]);
    const table = vscode.Uri.file(path.join(folder.uri.fsPath, "bd-case-1.locus.csv"));
    const tabled = next(roots.onDidSaveCsv, "the CSV file");
    roots.saveCurves(table);
    assert.strictEqual((await tabled).fsPath, table.fsPath);
    const rows = Buffer.from(await vscode.workspace.fs.readFile(table))
      .toString("utf8")
      .split("\r\n");
    await vscode.workspace.fs.delete(table);
    assert.strictEqual(rows[0], "velocity,mode,sigma (1/s),omega (rad/s),natural frequency (rad/s),damping ratio");
    assert.deepStrictEqual([rows.length, rows.at(-1)], [1 + 105 + 1, ""]);
    assert.strictEqual(rows.filter((r) => /^2\.82,/.test(r)).length, 5);

    // T3286: AVL reads 25 run cases of such a file; more are written.
    curves = drawn("26 speeds", (d) => d.dots === 5 * 26);
    roots.setSweep("range", "3:8:26");
    await curves;
    const many = vscode.Uri.file(path.join(folder.uri.fsPath, "bd-speeds.eig"));
    const all = next(roots.onDidSaveEigenvalues, "the file of 26 speeds");
    roots.saveEigenvalueFile(many);
    assert.strictEqual(
      (await all).said,
      "VOLAR: wrote bd-speeds.eig, with the modes of 26 run cases. AVL and the root locus plot read the first 25.",
    );
    const speeds = Buffer.from(await vscode.workspace.fs.readFile(many));
    await vscode.workspace.fs.delete(many);
    assert.deepStrictEqual(speeds, await ownFile(serverPath, ["locus", uri.fsPath, "--speed=3:8:26"]));

    // Another case and range; a refused one says why and draws no curve.
    curves = drawn("case 3's curves", (d) => d.dots > 0 && d.sweep.case === "3" && d.title.includes("case 3,"));
    roots.setSweep("case", "3");
    await curves;
    const refused = drawn("the refusal", (d) => d.note !== "");
    roots.setSweep("range", "5:6");
    const why = await refused;
    assert.match(why.note, /'5:6' for '--speed <FROM:TO:COUNT>'/);
    assert.deepStrictEqual([why.curves, why.title, why.roots], [0, "bd.avl, every run case", plain.roots]);

    // The gain of a pitch damper, in the saved plot; found again with the roots.
    curves = drawn("the damper's curves", (d) => d.curves > 0 && d.title.includes("gain of elevator on q_deg"));
    roots.setSweep("what", "loop");
    const damper = await curves;
    assert.deepStrictEqual(Object.keys(damper.sweep), [
      "what",
      "case",
      "control",
      "state",
      "washout",
      "servo",
      "range",
    ]);
    assert.deepStrictEqual([damper.sweep.washout, damper.filter], ["", 0]);
    curves = drawn("the elevator's few rows", (d) => d.dots > 0 && d.title.includes("from -0.1 to 0 "));
    roots.setSweep("range", "-0.1:0:3");
    const few = await curves;
    const target = vscode.Uri.file(path.join(folder.uri.fsPath, "bd-sweep.svg"));
    const saved = next(roots.onDidSave, "the SVG file");
    roots.savePlot(target);
    await saved;
    const text = Buffer.from(await vscode.workspace.fs.readFile(target)).toString("utf8");
    await vscode.workspace.fs.delete(target);
    assert.strictEqual(text.match(/<path class="curve /g)?.length, few.curves);
    // T3286: as AVL's eigenvalue file, over one that is there, which laid over the plot has its roots.
    const eig = vscode.Uri.file(path.join(folder.uri.fsPath, "bd-sweep.eig"));
    await vscode.workspace.fs.writeFile(eig, Buffer.from("old"));
    const written = next(roots.onDidSaveEigenvalues, "the eigenvalue file");
    roots.saveEigenvalueFile(eig);
    assert.strictEqual((await written).said, "VOLAR: wrote bd-sweep.eig, with the modes of 3 run cases.");
    const own = Buffer.from(await vscode.workspace.fs.readFile(eig));
    await vscode.workspace.fs.delete(eig);
    assert.deepStrictEqual(
      own,
      await ownFile(serverPath, [
        "locus",
        uri.fsPath,
        "--case=3",
        "--loop=q=-0.1:0:3",
        "--control=elevator",
        "--degrees",
      ]),
    );
    // T3347: a washout filter in the loop has a mode of its own, and none with the box emptied.
    curves = drawn("the filter", (d) => d.filter > 0 && d.title.includes("(washout 0.5 s)"));
    roots.setSweep("washout", " 0.5 ");
    const washed = await curves;
    assert.deepStrictEqual([washed.sweep.washout, washed.filter, washed.note], ["0.5", 3, ""]);
    assert.ok(washed.title.includes("open circles: the washout filter's own mode"), washed.title);
    // T3365: and a servo another.
    curves = drawn("the servo", (d) => d.title.includes("(washout 0.5 s, servo 0.1 s)") && d.filter > 3);
    roots.setSweep("servo", "0.1");
    const lagged = await curves;
    assert.deepStrictEqual([lagged.sweep.servo, lagged.filter, lagged.note], ["0.1", 6, ""]);
    assert.ok(lagged.title.includes("open circles: the washout filter's own mode and the servo's own mode"));
    curves = drawn("the filter alone", (d) => d.title === washed.title && d.filter === 3);
    roots.setSweep("servo", "");
    await curves;
    const filterRefused = drawn("why a filter is refused", (d) => d.note !== "");
    roots.setSweep("washout", "none");
    assert.match((await filterRefused).note, /'none' for '--washout <T>': must be a finite number above zero/);
    curves = drawn("the damper alone", (d) => d.dots === few.dots && d.title === few.title);
    roots.setSweep("washout", "");
    assert.strictEqual((await curves).filter, 0);
    let asked = 0;
    const sub = roots.onDidDraw(() => asked++);
    curves = drawn("the curves again", (d) => d.dots === few.dots && asked >= 3);
    roots.press("options/again");
    await curves;
    sub.dispose();
    const none = drawn("no curves", (d) => d.curves === 0);
    roots.setSweep("what", "");
    assert.deepStrictEqual((await none).sweep, { what: "" });
  });

  test("T3335: with the levels' setting, the curves of a sweep are marked where a mode is below Level 1", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { roots } = await ext.activate();
    assert.ok(roots);
    const config = () => vscode.workspace.getConfiguration("volar");
    const drawn = (what: string, ok: (d: RootsDrawn) => boolean) => next(roots.onDidDraw, what, ok);
    await config().update("levels", "B,I", vscode.ConfigurationTarget.Global);
    try {
      const first = drawn("the plot", (d) => d.roots > 0 && d.sweep.what === "");
      assert.strictEqual(await vscode.commands.executeCommand("volar.showRootLocus", uri), true);
      const plain = await first;
      assert.deepStrictEqual([plain.levels, plain.below], ["", 0]);
      const speed = drawn("the speed's curves", (d) => d.dots === 105);
      roots.setSweep("what", "speed");
      await speed;
      const few = drawn("seven speeds", (d) => d.dots === 35);
      roots.setSweep("range", "3:6:7");
      const { levels, below, note } = await few;
      const lines = levels.split("\n");
      assert.deepStrictEqual([lines.length, below, note], [6, 3, ""]);
      assert.match(lines[0], /^MIL-F-8785C levels over velocity, category B, class I \(marked: /);
      assert.strictEqual(
        lines[5],
        "the phugoid: worse than Level 3 at 3, level 3 (controllable) at 3.5, level 2 (acceptable) at 4, level 1 (satisfactory) from 4.5 to 6; it changes at 3.4497, 3.6254, 4.2897",
      );
      // T3336: another setting finds the roots and the curves on show again: of another class, and without levels.
      const other = drawn("another class", (d) => d.levels.includes(", category A, class II-L "));
      await config().update("levels", "A,IIL", vscode.ConfigurationTarget.Global);
      const second = await other;
      assert.deepStrictEqual([second.dots, second.sweep.range, second.roots], [35, "3:6:7", plain.roots]);
      const without = drawn("the curves without levels", (d) => d.levels === "" && d.dots === 35);
      await config().update("levels", undefined, vscode.ConfigurationTarget.Global);
      assert.strictEqual((await without).below, 0);
      const forced = drawn("the curves with AVL's trailing legs", (d) => d.title.includes("trailing legs"));
      await config().update("forceOptions", ["trailing-legs"], vscode.ConfigurationTarget.Global);
      assert.strictEqual((await forced).sweep.range, "3:6:7");
      // One of no concern to the runs, and a closed panel, ask for nothing.
      let asked = 0;
      const find = roots["find"];
      roots["find"] = (...args) => {
        asked++;
        return find.apply(roots, args);
      };
      try {
        await config().update("conditionNumbers", true, vscode.ConfigurationTarget.Global);
        assert.strictEqual(asked, 0);
        const again = drawn("the levels again", (d) => d.below === 3);
        await config().update("levels", "B,I", vscode.ConfigurationTarget.Global);
        await again;
        assert.strictEqual(asked, 1);
        await vscode.commands.executeCommand("workbench.action.closeAllEditors");
        assert.strictEqual(roots.visible, false);
        await config().update("levels", "C,I", vscode.ConfigurationTarget.Global);
        assert.strictEqual(asked, 1);
      } finally {
        roots["find"] = find;
      }
    } finally {
      for (const name of ["levels", "forceOptions", "conditionNumbers"]) {
        await config().update(name, undefined, vscode.ConfigurationTarget.Global);
      }
    }
  });

  test("T3288: from the modes of a run case to their curves over its speed", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { roots, results } = await ext.activate();
    assert.ok(roots && results);
    // Case 7 flies faster than the first: 7.988 against 5.648; and again, with a sweep on show.
    for (const [n, range, title] of [
      [7, "3.99:12:21", "case 7, velocity from 3.99 to 12"],
      [1, "2.82:8.47:21", "case 1, velocity from 2.82 to 8.47"],
    ] as const) {
      // A page that is still being opened hears no button.
      const tables = next(results.onDidReport, "the tables", (r) => r.type === "drawn" && r.tables > 0);
      await vscode.commands.executeCommand("volar.showModes", uri, n);
      await tables;
      const curves: Promise<RootsDrawn> = next(roots.onDidDraw, `the curves of case ${n}`, (d) =>
        d.title.includes(title),
      );
      assert.strictEqual(results.press("over-speed", MODES_TABLE), true);
      assert.deepStrictEqual((await curves).sweep, { what: "speed", case: String(n), range });
    }
  });

  test("T3298: run cases that only another one keeps from trimming, each by itself", async () => {
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { roots, results } = await ext.activate();
    assert.ok(roots && results);
    const from = vscode.workspace.workspaceFolders?.[0].uri.fsPath ?? "";
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-alone-"));
    for (const f of ["bd.avl", "bd.mass", "fuseBD.dat", "ag35.dat", "ag36.dat", "ag37.dat", "ag38.dat"]) {
      fs.copyFileSync(path.join(from, f), path.join(dir, f));
    }
    // Case 1 at a lift that the airplane has at no angle.
    const run = fs.readFileSync(path.join(from, "bd.run"), "latin1");
    fs.writeFileSync(path.join(dir, "bd.run"), run.replace("CL          =  0.700000", "CL          =   5.00000"));
    const uri = vscode.Uri.file(path.join(dir, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const hint = "volar modes --fresh takes every case by itself";

    // The plot: no roots, then those of the six cases, and again for one session of all.
    const spoiled = next(roots.onDidDraw, "the spoiled plot", (d) => d.alone === "off");
    await vscode.commands.executeCommand("volar.showRootLocus", uri);
    const before = await spoiled;
    assert.deepStrictEqual([before.cases, before.note.split(hint).length - 1], [[], 6]);
    const alone = next(roots.onDidDraw, "each case by itself", (d) => d.alone === "on");
    roots.press("options/alone");
    const after = await alone;
    assert.deepStrictEqual(after.cases, [2, 3, 4, 5, 6, 7]);
    assert.ok(after.note.includes("bd.run: Cannot trim.") && !after.note.includes(hint), after.note);
    const kept = next(roots.onDidDraw, "the same after Run again", (d) => d.alone === "on");
    roots.press("options/again");
    assert.strictEqual((await kept).cases.length, 6);
    const back = next(roots.onDidDraw, "one session of all", (d) => d.alone === "off");
    roots.press("options/alone");
    assert.deepStrictEqual((await back).cases, []);

    // The results panel: the case has all but its modes.
    const shown = next(results.onDidReport, "the results", (r) => r.type === "drawn");
    await vscode.commands.executeCommand("volar.showModes", uri, 3);
    await shown;
    assert.strictEqual(results.current?.alone, true);
    assert.ok(results.current.error?.includes(hint), results.current.error ?? "no error");
    assert.ok(!results.current.tables.some((t) => t.title === MODES_TABLE));
    const modes = next(results.onDidReport, "the modes", (r) => r.type === "drawn");
    assert.strictEqual(results.press("alone"), true);
    await modes;
    assert.deepStrictEqual([results.current.alone, results.current.error], [undefined, null]);
    assert.ok(results.current.tables.some((t) => t.title === MODES_TABLE));
    // A run of a case that nothing spoils has no button in the plot.
    const whole = next(roots.onDidDraw, "bd.avl's own cases", (d) => d.cases.length === 7);
    await vscode.commands.executeCommand("volar.showRootLocus", vscode.Uri.file(path.join(from, "bd.avl")));
    assert.strictEqual((await whole).alone, "");
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });

  test("T3166: with section polars, a sweep of the speed trims each one again when asked", async () => {
    const root = path.resolve(__dirname, "..", "..", "..", "..");
    const [data, samples] = [path.join(root, "tests", "data", "polars"), path.join(root, "reference/avl-3.52/runs")];
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-each-"));
    for (const f of ["test.polars", "test.run", "root.csv", "tip.csv"]) {
      fs.copyFileSync(path.join(data, f), path.join(dir, f));
    }
    for (const f of ["test.avl", "sd7037.dat"]) {
      fs.copyFileSync(path.join(samples, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "test.avl"));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { roots, serverPath } = await ext.activate();
    assert.ok(roots);
    const drawn = (what: string, ok: (d: RootsDrawn) => boolean) => next(roots.onDidDraw, what, ok);
    /** The curves' eigenvalue file, and the program's own with `args`. */
    const files = async (args: string[]) => {
      const file = path.join(dir, "curves.eig");
      const written = next(roots.onDidSaveEigenvalues, "the eigenvalue file");
      roots.saveEigenvalueFile(vscode.Uri.file(file));
      await written;
      return [fs.readFileSync(file), await ownFile(serverPath, ["locus", uri.fsPath, "--speed=20:40:3", ...args])];
    };
    const config = vscode.workspace.getConfiguration("volar");
    try {
      await vscode.window.showTextDocument(uri);
      // Without the polars there is no such box.
      let plot = drawn("the plot", (d) => d.title === "test.avl, every run case" && d.roots > 0);
      await roots.show(uri);
      await plot;
      plot = drawn("the speeds", (d) => d.curves > 0);
      roots.setSweep("what", "speed");
      await plot;
      plot = drawn("three speeds", (d) => d.title.endsWith("from 20 to 40 (large dots)"));
      roots.setSweep("range", "20:40:3");
      assert.deepStrictEqual((await plot).sweep, { what: "speed", case: "1", range: "20:40:3" });

      await config.update("sectionPolars", true, vscode.ConfigurationTarget.Global);
      const heading = "test.avl, every run case, with test.polars. Curves: case 1, velocity from 20 to 40 (large dots)";
      plot = drawn("the speeds with polars", (d) => d.title === `${heading}, at the run case's trim`);
      await roots.show(uri);
      assert.deepStrictEqual((await plot).sweep, { what: "speed", case: "1", range: "20:40:3", each: "false" });
      const polars = `--polars=${path.join(dir, "test.polars")}`;
      const [once, own] = await files([polars]);
      assert.deepStrictEqual(once, own);
      plot = drawn("each speed trimmed", (d) => d.title === `${heading}, trimmed at each speed`);
      roots.setSweep("each");
      assert.strictEqual((await plot).sweep.each, "true");
      const [each, ownEach] = await files([polars, "--trim-each"]);
      assert.deepStrictEqual(each, ownEach);
      assert.notDeepStrictEqual(each, once);

      // Not over the mass.
      plot = drawn("the masses", (d) => d.curves > 0 && d.title.includes(", mass from "));
      roots.setSweep("what", "mass");
      const mass = await plot;
      assert.deepStrictEqual(Object.keys(mass.sweep), ["what", "case", "range"]);
      assert.ok(mass.title.endsWith("(large dots)"), mass.title);
    } finally {
      await config.update("sectionPolars", undefined, vscode.ConfigurationTarget.Global);
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await removeFolder(dir);
    }
  });

  test("T3306: the curves over the center of gravity, and where the airplane turns unstable", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "plane.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(ext);
    const { roots } = await ext.activate();
    assert.ok(roots);
    const drawn = (what: string, title: RegExp) => next(roots.onDidDraw, what, (d) => title.test(d.title));
    try {
      let plot = drawn("the plot", /^plane\.avl, every run case$/);
      await roots.show(uri);
      await plot;
      // A quarter of the chord to either side of the run case's own X_cg.
      plot = drawn("the places", /X_cg from/);
      roots.setSweep("what", "cg");
      const first = await plot;
      const heading = "plane.avl, every run case. Curves: case 1, X_cg from";
      assert.deepStrictEqual(first.sweep, { what: "cg", case: "1", range: "-0.23:0.27:11" });
      assert.strictEqual(first.title, `${heading} -0.23 to 0.27 (large dots)`);
      assert.deepStrictEqual([first.rings, first.joints, first.note], [0, 0, ""]);
      plot = drawn("places behind the neutral point", /X_cg from 0 to 1 /);
      roots.setSweep("range", "0:1:3");
      const wide = await plot;
      const turns = "The phugoid turns unstable at 0.46866";
      // T3774: and where its oscillations part into two real modes, and two of those join.
      const parts =
        "The short period parts into two real modes at 0.45751, the phugoid parts into two real modes at 0.4676";
      const forms = "the phugoid forms from two real modes at 0.64016";
      assert.strictEqual(wide.title, `${heading} 0 to 1 (large dots). ${turns}. ${parts}, ${forms}`);
      assert.deepStrictEqual([wide.rings, wide.joints], [1, 3]);
      // An emptied box takes the first range again.
      plot = drawn("the first places again", /X_cg from -0\.23 /);
      roots.setSweep("range", "");
      assert.strictEqual((await plot).sweep.range, "-0.23:0.27:11");
      // The program's own words where the case has no trim.
      plot = next(roots.onDidDraw, "the refusal", (d) => d.note !== "");
      roots.setSweep("range", "0:1e6:2");
      assert.match((await plot).note, /at X_cg 1000000: run case 1 of .*plane\.run: /);
    } finally {
      const none = next(roots.onDidDraw, "no curves", (d) => d.curves === 0);
      roots.setSweep("what", "");
      await none;
    }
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
