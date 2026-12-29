// T2842: the Trefftz plane panel in a real VS Code: the command draws the
// case last run, the results panel's button does too, the buttons change the
// view and the curves, and a click on a strip finds its row in the results.

import * as assert from "assert";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import { layout } from "./layout";
import { assertCopied, assertPictureOf, unlike } from "./png";
import type { ResultsReport } from "../panels/results";
import type { PlotNote } from "../panels/plot";
import type { TrefftzDrawn, TrefftzPanel } from "../panels/trefftz";

async function api(): Promise<VolarApi> {
  const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
  assert.ok(ext);
  return ext.activate();
}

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

suite("Trefftz plane panel", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  test("T2842: vanilla.avl's plot, its views, a hover and a click", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "vanilla.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { trefftz, results, tree, geometry } = await api();
    assert.ok(trefftz && results && tree && geometry);
    await tree.refresh();
    const panel: TrefftzPanel = trefftz;
    const drawn = (what: string, ok: (d: TrefftzDrawn) => boolean) => next(panel.onDidDraw, what, ok);

    // From a case not run yet: it runs first, and the run before it isn't drawn again.
    const before = drawn("case 2's plot", (d) => d.title === "vanilla.avl, case 2: beta 5");
    assert.strictEqual(await vscode.commands.executeCommand("volar.showTrefftz", uri, 2), true);
    await before;
    // (The page draws case 2 again when the panel's size changes: wait for case 1's drawing.)
    const first = drawn("the plot", (d) => d.title === "vanilla.avl, case 1: beta 0");
    assert.strictEqual(await vscode.commands.executeCommand("volar.showTrefftz", uri, 1), true);
    assert.strictEqual(panel.shownCase, 1, "the new run's plot was sent");
    const plot = await first;
    // 5 surfaces (3 with images): 4 curves each, a point per strip and curve.
    const strips = plot.points / 4;
    assert.deepStrictEqual(
      { ...plot, points: 0, heading: [], place: null },
      {
        title: "vanilla.avl, case 1: beta 0",
        view: "y",
        shown: ["cl", "cl_norm", "cnc", "ai"],
        surfaces: 5,
        curves: 20,
        points: 0,
        others: 0,
        chosen: 0,
        note: "",
        numbers: 0,
        notes: 0,
        heading: [],
        limits: { y: "auto", z: "auto", load: "auto" },
        errors: [],
        place: null,
      },
    );
    assert.ok(Number.isInteger(strips) && strips > 20, String(strips));
    assert.ok(
      vscode.window.tabGroups.all
        .flatMap((g) => g.tabs)
        .some((t) => t.input instanceof vscode.TabInputWebview && t.label === "VOLAR Trefftz Plane: vanilla.avl"),
    );

    // T2899: a narrow panel's plot stays in view: its limits, options and tables are under it.
    const thin = drawn("the narrow panel", (d) => d.place.width <= 400);
    await layout(0.75, 0.25);
    const { place } = await thin;
    assert.deepStrictEqual([...place.under].sort(), ["limits", "options", "tables"]);
    assert.ok(place.content <= place.width, `${place.content} wide in ${place.width}`);
    assert.ok(place.top < 250, `the plot starts ${place.top} pixels down`);
    const wide = drawn("the wide panel", (d) => d.place.width > 480);
    await layout(0.3, 0.7);
    assert.deepStrictEqual((await wide).place.under, []);

    // AVL's D switch: without the induced angle.
    const without = drawn("no ai", (d) => !d.shown.includes("ai"));
    panel.press("curves/ai");
    assert.strictEqual((await without).curves, 15);
    const back = drawn("ai again", (d) => d.shown.includes("ai"));
    panel.press("curves/ai");
    assert.deepStrictEqual((await back).shown, plot.shown);

    const z = drawn("over z", (d) => d.view === "z");
    panel.press("views/z");
    assert.strictEqual((await z).curves, 20);
    // The rear view: a trace per surface and an arrow per strip.
    const rear = drawn("the rear view", (d) => d.view === "trace");
    panel.press("views/trace");
    assert.strictEqual((await rear).curves, 5 + strips);

    const box = next(panel.onDidHover, "the hover box");
    panel.hover(0, 2);
    const lines = await box;
    assert.ok(lines);
    assert.match(lines[0], /, strip 3$/);
    assert.deepStrictEqual(lines.map((l) => l.replace(/[-+.\de]+( rad)?$/, "").trim()).slice(2), [
      "cl",
      "cl normal",
      "c cl / Cref",
      "ai",
    ]);
    // T2874: the strip's row and its place in the 3D view are outlined meanwhile.
    const under = (what: string, row: number | null) =>
      next(
        results.onDidReport as vscode.Event<ResultsReport>,
        what,
        (r) => r.type === "under" && (r.at?.row ?? null) === row,
      );
    // (Run again first: an earlier test may have run this case and closed the results since.)
    const opened = drawn("the plot of the run", (d) => d.surfaces === 5);
    await vscode.commands.executeCommand("volar.runCase", uri, 1);
    await opened;
    await vscode.commands.executeCommand("volar.showGeometry", uri);
    const row4 = under("the row of strip 4", 3);
    const in3d = next(geometry.onDidMark, "strip 4 in the 3D view", (m) => m.at !== null);
    panel.hover(1, 3);
    assert.deepStrictEqual(await row4, { type: "under", at: { title: "Strips: Wing (YDUP)", row: 3 } });
    assert.deepStrictEqual(await in3d, { at: { surface: 1, strip: 3 }, lines: 4 });
    const none = under("no row", null);
    const none3d = next(geometry.onDidMark, "nothing in the 3D view", (m) => m.at === null);
    const nothing = next(panel.onDidHover, "no box");
    panel.hover(9, 0);
    assert.strictEqual(await nothing, null);
    assert.deepStrictEqual(await none, { type: "under", at: null });
    assert.deepStrictEqual(await none3d, { at: null, lines: 0 });

    // T2880: the mouse on a strip of the 3D view marks its four points here, and its row.
    const curves = drawn("the curves", (d) => d.view === "y");
    panel.press("views/y");
    await curves;
    let points = next(panel.onDidMark, "strip 4's points");
    const rowOf4 = under("the row of the 3D view's strip", 3);
    geometry.hover(1, 3 * 8 + 2);
    assert.deepStrictEqual(await points, { at: { surface: 1, strip: 3 }, points: 4 });
    assert.deepStrictEqual(await rowOf4, { type: "under", at: { title: "Strips: Wing (YDUP)", row: 3 } });
    points = next(panel.onDidMark, "no points");
    const noRow = under("no row for no strip", null);
    geometry.hover(1, -1);
    assert.deepStrictEqual(await points, { at: null, points: 0 });
    await noRow;
    // And on a row of the results: here and in the 3D view.
    points = next(panel.onDidMark, "strip 3's points");
    const row3d = next(geometry.onDidMark, "strip 3 in the 3D view");
    results.hoverRow("Strips: Wing", 2);
    assert.deepStrictEqual(await points, { at: { surface: 0, strip: 2 }, points: 4 });
    assert.deepStrictEqual(await row3d, { at: { surface: 0, strip: 2 }, lines: 4 });
    // T2882: a click chooses the strip: its points stay marked, in another view too, until Escape.
    let chosen = next(panel.onDidChoose, "the row's strip chosen");
    results.clickRow("Strips: Wing", 2);
    assert.deepStrictEqual(await chosen, { at: { surface: 0, strip: 2 }, points: 4 });
    chosen = next(panel.onDidChoose, "the 3D view's strip chosen");
    geometry.click(1, 3 * 8 + 2);
    assert.deepStrictEqual(await chosen, { at: { surface: 1, strip: 3 }, points: 4 });
    chosen = next(panel.onDidChoose, "the plot's own strip chosen");
    panel.hover(0, 1, true);
    assert.deepStrictEqual(await chosen, { at: { surface: 0, strip: 1 }, points: 4 });
    const overZ = drawn("the chosen strip over z", (d) => d.view === "z");
    panel.press("views/z");
    assert.strictEqual((await overZ).chosen, 4);
    const overY = drawn("and over y", (d) => d.view === "y");
    panel.press("views/y");
    assert.strictEqual((await overY).chosen, 4);
    chosen = next(panel.onDidChoose, "no strip chosen");
    panel.key("Escape");
    assert.deepStrictEqual(await chosen, { at: null, points: 0 });
    // A row that is no strip's, and no row.
    points = next(panel.onDidMark, "no strip's points");
    results.hoverRow("Strips", 1);
    assert.deepStrictEqual(await points, { at: null, points: 0 });
    // Another run, or another file, isn't the one on show.
    for (const [at, count] of [
      [{ uri: uri.toString(), case: 1, surface: 0, strip: 2 }, 4],
      [{ uri: uri.toString(), case: 2, surface: 0, strip: 2 }, 0],
      [{ uri: `${uri.toString()}x`, surface: 0, strip: 2 }, 0],
    ] as const) {
      points = next(panel.onDidMark, "the answer");
      panel.markStrip(at);
      assert.strictEqual((await points).points, count);
    }

    const picked = next(panel.onDidPickStrip, "the pick");
    panel.hover(1, 3, true);
    assert.deepStrictEqual(await picked, { uri: uri.toString(), case: 1, surface: 1, strip: 3 });

    // T2844: AVL's heading, its surface numbers (N) and limits (L).
    assert.strictEqual(plot.heading.length, 6 + 4, "six rows and vanilla's controls");
    assert.deepStrictEqual(
      plot.heading.slice(0, 5).map((r) => r[2]),
      ["CL", "CY", "CD", "CDi", "CDp"],
    );
    assert.match(plot.heading[0][3], /^\d\.\d{4}$/);
    assert.deepStrictEqual(
      plot.heading.slice(6).map((r) => r[0]),
      ["flap", "aileron", "elevator", "rudder"],
    );
    const over = drawn("over y", (d) => d.view === "y");
    panel.press("views/y");
    await over;
    const numbered = drawn("the numbers", (d) => d.numbers > 0);
    panel.press("options/numbers");
    assert.strictEqual((await numbered).numbers, 20);
    const narrow = drawn("the limits", (d) => d.limits.y !== "auto");
    panel.setLimits("across", "0 6");
    const cut = await narrow;
    assert.deepStrictEqual([cut.limits.y, cut.errors], ["0 6", []]);
    assert.ok(cut.points > 0 && cut.points < plot.points);
    const refused = drawn("the refusal", (d) => d.errors.length > 0);
    panel.setLimits("across", "6 0");
    const bad = await refused;
    assert.deepStrictEqual([bad.errors.length, bad.points], [1, plot.points]);
    const cleared = drawn("auto", (d) => d.limits.y === "auto");
    panel.setLimits("across", "");
    assert.deepStrictEqual((await cleared).errors, []);
    // T2910: a box dragged over the plot sets both limits, a double-click takes them back.
    let picks = 0;
    const picking = panel.onDidPickStrip(() => picks++);
    const boxed = drawn("the box", (d) => d.limits.y !== "auto");
    panel.zoom([0.6, 0.1], [0.9, 0.5]);
    const zoomed = await boxed;
    assert.match(zoomed.limits.y, /^[\d.]+ [\d.]+ [\d.]+$/);
    assert.match(zoomed.limits.load, /^-?[\d.]+ [\d.]+ [\d.]+$/);
    assert.ok(zoomed.points > 0 && zoomed.points < plot.points, `${zoomed.points} of ${plot.points}`);
    assert.deepStrictEqual([zoomed.errors, zoomed.limits.z], [[], "auto"]);
    const whole = drawn("the whole plot", (d) => d.limits.y === "auto" && d.limits.load === "auto");
    panel.zoom();
    assert.strictEqual((await whole).points, plot.points);
    picking.dispose();
    assert.strictEqual(picks, 0, "the end of the drag picks no strip");

    // T2887: a note where a click puts it, which a click elsewhere, a run or another view leaves as it is.
    const notesAfter = async (what: string, act: () => void): Promise<readonly PlotNote[]> => {
      const changed = next(panel.onDidChangeNotes, what);
      act();
      return changed;
    };
    const near = (n: PlotNote, x: number, y: number) =>
      assert.ok(Math.abs(n.x - x) < 0.01 && Math.abs(n.y - y) < 0.01, `${n.text} at ${n.x}, ${n.y}, not ${x}, ${y}`);
    const [put] = await notesAfter("a note", () =>
      panel.note({ action: "put", x: 0.25, y: 0.5, text: " tip <stalls> & drops " }),
    );
    assert.strictEqual(put.text, "tip <stalls> & drops");
    near(put, 0.25, 0.5);
    const two = await notesAfter("a second", () => panel.note({ action: "put", x: 0.75, y: 0.25, text: "flap" }));
    assert.deepStrictEqual([two[0], two.length], [put, 2]);
    const dragged = await notesAfter("the drag", () => panel.note({ action: "move", note: 1, x: 0.5, y: 0.75 }));
    near(dragged[1], 0.5, 0.75);
    assert.deepStrictEqual(dragged[0], put);
    const reworded = await notesAfter("the change", () => panel.note({ action: "change", note: 1, text: "flap end" }));
    assert.deepStrictEqual(reworded, [put, { ...dragged[1], text: "flap end" }]);
    const over2 = drawn("over z", (d) => d.view === "z");
    panel.press("views/z");
    assert.strictEqual((await over2).notes, 0, "a view's notes are its own");
    const overAgain = drawn("over y again", (d) => d.view === "y");
    panel.press("views/y");
    assert.strictEqual((await overAgain).notes, 2);
    // T2914: a zoom keeps a note at its values, out of sight while they are off the plot, and Delete off those.
    const [low, high] = [reworded[0], reworded[1]].map((n) => n.at?.y ?? Number.NaN);
    assert.ok(low > high && Math.abs(put.at?.x ?? 0) > 1, JSON.stringify(reworded));
    const zoomTo = async (load: string, notes: number) => {
      const to = drawn(`the limits ${load}`, (d) => d.limits.load === load);
      panel.setLimits("load", load);
      assert.strictEqual((await to).notes, notes, load);
    };
    // Without the induced angle, whose axis under the loads' takes a part of the plot.
    const loads = drawn("the loads", (d) => !d.shown.includes("ai"));
    panel.press("curves/ai");
    await loads;
    panel.note({ action: "click", note: 1 });
    await zoomTo(`${low - 0.1} ${low + 0.1}`, 1);
    panel.note({ action: "key", key: "Delete" });
    const nudged = await notesAfter("a drag in the zoom", () =>
      panel.note({ action: "move", note: 0, x: 0.5, y: 0.5 }),
    );
    assert.deepStrictEqual(nudged[1], reworded[1], "the note out of sight is still there");
    assert.ok(nudged[0].at !== undefined && Math.abs(nudged[0].at.y - low) < 0.1);
    const angle = drawn("the angle", (d) => d.shown.includes("ai"));
    panel.press("curves/ai");
    await angle;
    await zoomTo("auto", 2);
    const [returned] = await notesAfter("the drag back", () =>
      panel.note({ action: "move", note: 0, x: put.x, y: put.y }),
    );
    // Delete takes the one a click selected, and only that; without one it takes none.
    panel.note({ action: "click", note: 0 });
    panel.note({ action: "key", key: "Escape" });
    panel.note({ action: "key", key: "Delete" });
    // The click takes the keys from the editor, where Delete would edit the file.
    // (VS Code leaves them in the page at times, when asked right after the page took them.)
    for (let k = 0, inEditor = false; !inEditor; k++) {
      assert.ok(k < 50, "timed out waiting for the editor to have the keys");
      await vscode.window.showTextDocument(vscode.window.visibleTextEditors[0].document, vscode.ViewColumn.One);
      await vscode.commands.executeCommand("workbench.action.focusFirstEditorGroup");
      await new Promise((r) => setTimeout(r, 100));
      const keys = next(panel.onDidAct, "the page's answer");
      panel.note({ action: "key", key: "Escape" });
      inEditor = !(await keys);
    }
    const pressed = next(panel.onDidAct, "the plot has the keys", (keys) => keys);
    panel.note({ action: "click", note: 1 });
    await pressed;
    assert.deepStrictEqual(await notesAfter("the deletion", () => panel.note({ action: "key", key: "Delete" })), [
      returned,
    ]);

    // Save plot.
    const target = vscode.Uri.joinPath(folder.uri, "vanilla-case-1.trefftz-y.svg");
    const saved = next(panel.onDidSave, "the SVG file");
    panel.savePlot(target);
    assert.strictEqual((await saved).toString(), target.toString());
    const text = Buffer.from(await vscode.workspace.fs.readFile(target)).toString("utf8");
    await vscode.workspace.fs.delete(target);
    assert.ok(text.includes(">vanilla.avl, case 1: beta 0</text>"));
    // T2883: a name ending in .png saves the picture instead.
    const picture = vscode.Uri.joinPath(folder.uri, "vanilla-case-1.trefftz-y.PNG");
    const drawnTo = next(panel.onDidSave, "the PNG file");
    panel.savePlot(picture);
    assert.strictEqual((await drawnTo).toString(), picture.toString());
    assertPictureOf(Buffer.from(await vscode.workspace.fs.readFile(picture)), text);
    // T2870: which is what the panel shows, pixel by pixel.
    const shown = next(panel.onDidPicture, "the plot on show");
    panel.askShown();
    const pixels = unlike(Buffer.from(await vscode.workspace.fs.readFile(picture)), await shown);
    assert.strictEqual(pixels, 0);
    // One curve less is another picture.
    const less = drawn("no ai in the picture", (d) => !d.shown.includes("ai"));
    panel.press("curves/ai");
    await less;
    const other = next(panel.onDidPicture, "the plot without ai");
    panel.askShown();
    assert.ok(unlike(Buffer.from(await vscode.workspace.fs.readFile(picture)), await other) > 200);
    const restored = drawn("ai in the picture", (d) => d.shown.includes("ai"));
    panel.press("curves/ai");
    await restored;
    // T2884: the same picture for the clipboard.
    const copied = next(panel.onDidCopyPicture, "the picture copied");
    panel.press("options/copy");
    assertCopied(await copied, Buffer.from(await vscode.workspace.fs.readFile(picture)));
    await vscode.workspace.fs.delete(picture);
    // T3476: with a line of each of the four curves in the key.
    assert.strictEqual((text.match(/class="curve /g) ?? []).length, 20 + 4);
    // T2887: with the note, at its place in the plot.
    const written = /<text class="note" x="([\d.]+)" y="([\d.]+)">([^<]*)<\/text><\/svg>\n<\/svg>\n$/.exec(text);
    const [, width, height] = /<svg y="\d+" [^>]*width="(\d+)" height="(\d+)"/.exec(text) ?? [];
    assert.ok(written);
    assert.strictEqual(written[3], "tip &lt;stalls&gt; &amp; drops");
    near(
      { x: Number(written[1]) / Number(width), y: Number(written[2]) / Number(height), text: "saved" },
      put.x,
      put.y,
    );
    // A note without a text is none.
    assert.deepStrictEqual(await notesAfter("no text", () => panel.note({ action: "change", note: 0, text: " " })), []);

    // T2863: a note once the file is no longer the one that ran, in the file too, until it is again.
    const edit = async (line: string) => {
      const doc = await vscode.workspace.openTextDocument(uri);
      const change = new vscode.WorkspaceEdit();
      change.replace(uri, doc.lineAt(0).range, line);
      assert.ok(await vscode.workspace.applyEdit(change));
    };
    const title = (await vscode.workspace.openTextDocument(uri)).lineAt(0).text;
    const noted = drawn("the note", (d) => d.note !== "");
    await edit(`${title} again`);
    const now = await noted;
    assert.deepStrictEqual([now.note, now.curves], ["The file has changed since this run.", 20]);
    const savedNote = next(panel.onDidSave, "the SVG file with the note");
    panel.savePlot(target);
    await savedNote;
    const withNote = Buffer.from(await vscode.workspace.fs.readFile(target)).toString("utf8");
    await vscode.workspace.fs.delete(target);
    assert.ok(withNote.includes(">vanilla.avl, case 1: beta 0. The file has changed since this run.</text>"));
    const gone = drawn("no note", (d) => d.note === "");
    await edit(title);
    await gone;
    // Not saved: a save would run the case again meanwhile.
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri), vscode.ViewColumn.One);
    await vscode.commands.executeCommand("workbench.action.files.revert");

    // The results panel's button brings the plot forward again.
    // (Run again first: an earlier test may have run this case and closed the results since.)
    const rerun = drawn("the plot of the run", (d) => d.surfaces === 5);
    await vscode.commands.executeCommand("volar.runCase", uri, 1);
    await rerun;
    const again = drawn("the plot from the results panel", (d) => d.surfaces === 5);
    results.press("trefftz");
    await again;

    // T2874: closing the plot under the mouse takes the marks away.
    const marked = under("the row of strip 3", 2);
    panel.hover(0, 2);
    await marked;
    const unmarked = under("no row once the plot is closed", null);
    const tab = vscode.window.tabGroups.all
      .flatMap((g) => g.tabs)
      .find((t) => t.input instanceof vscode.TabInputWebview && t.label.startsWith("VOLAR Trefftz Plane"));
    assert.ok(tab);
    assert.ok(await vscode.window.tabGroups.close(tab));
    await unmarked;

    // T2867: the root locus names the five cases by their sideslip.
    const { roots } = await api();
    assert.ok(roots);
    const table = next(roots.onDidDraw, "the root locus", (d) => d.parameters.length === 6);
    await vscode.commands.executeCommand("volar.showRootLocus", uri);
    assert.deepStrictEqual(
      (await table).parameters.map((r) => r[0].trim()),
      ["case", "1, beta 0", "2, beta 5", "3, beta 10", "4, beta 15", "5, beta 20"],
    );
  });

  test("T2903: the run compared in the results panel is drawn thin behind the plot's own", async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(folder);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "vanilla.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { trefftz, results } = await api();
    assert.ok(trefftz && results);
    const drawn = (what: string, others: number, title: string) =>
      next(trefftz.onDidDraw, what, (d) => d.others === others && d.title === title);
    const alone = "vanilla.avl, case 1: beta 0";

    // Another case is run first: nothing pinned or compared is left of an earlier test.
    await vscode.commands.executeCommand("volar.runCase", uri, 3);
    let plot = drawn("case 1 alone", 0, alone);
    await vscode.commands.executeCommand("volar.runCase", uri, 1);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showTrefftz", uri, 1), true);
    await plot;

    // Compare with case 2: its 5 surfaces' 4 curves.
    plot = drawn("case 2 behind it", 20, `${alone}. Thin lines: case 2`);
    assert.strictEqual(await vscode.commands.executeCommand("volar.compareCase", 2), true);
    assert.strictEqual((await plot).curves, 20, "the run's own are still there");
    const target = vscode.Uri.file(path.join(folder.uri.fsPath, "compared.svg"));
    const saved = next(trefftz.onDidSave, "the SVG file");
    trefftz.savePlot(target);
    await saved;
    const svg = Buffer.from(await vscode.workspace.fs.readFile(target)).toString("utf8");
    await vscode.workspace.fs.delete(target);
    assert.strictEqual(svg.match(/<path class="other /g)?.length, 20);
    assert.ok(svg.includes(`>${alone}. Thin lines: case 2</text>`));
    // The trace of the strips has none, and says so by its heading.
    plot = drawn("the trace alone", 0, alone);
    trefftz.press("views/trace");
    await plot;
    plot = drawn("over y again", 20, `${alone}. Thin lines: case 2`);
    trefftz.press("views/y");
    await plot;
    // Closed and opened again: still compared.
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    plot = drawn("the plot opened again", 20, `${alone}. Thin lines: case 2`);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showTrefftz", uri, 1), true);
    await plot;

    // Clear differences takes them away.
    plot = drawn("no comparison", 0, alone);
    assert.strictEqual(results.clearDifferences(), true);
    await plot;

    // A pinned run is behind each later run, until the differences from it are gone.
    assert.strictEqual(results.setPinned(true), true);
    plot = drawn("the pinned run behind it", 20, `${alone}. Thin lines: the pinned run`);
    await vscode.commands.executeCommand("volar.runCase", uri, 1);
    await plot;
    assert.strictEqual(results.setPinned(false), true);
    // The run before is not drawn: only what one asked to compare with.
    plot = drawn("the next run alone", 0, alone);
    await vscode.commands.executeCommand("volar.runCase", uri, 1);
    await plot;
    assert.strictEqual(results.clearDifferences(), true);
  });
});
