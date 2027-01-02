// T513: the 3D geometry panel in a real VS Code: it opens for vanilla.avl,
// draws its 3 surfaces (5 with YDUPLICATE images), and a selection sent to
// the webview comes back with what it highlighted.

import * as assert from "assert";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import type {
  ColouredReport,
  DrawnReport,
  GeometryPanel,
  ItemsReport,
  PageReport,
  PictureReport,
  SelectedReport,
} from "../panels/geometry";
import * as fs from "fs";
import { assertCopied, png, type Picture } from "./png";
import { codeActions } from "./code-actions";
import { removeFolder } from "./folders";
import { layout } from "./layout";
import { forcesParams } from "../commands/report";
import { STRIPS_TABLE } from "../panels/results-tables";

function sample(name: string): vscode.Uri {
  const folder = vscode.workspace.workspaceFolders?.[0];
  assert.ok(folder);
  return vscode.Uri.file(path.join(folder.uri.fsPath, name));
}

async function api(): Promise<VolarApi> {
  const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
  assert.ok(ext);
  return ext.activate();
}

function next<T>(event: vscode.Event<T>, what: string, ok: (v: T) => boolean = () => true, ms = 30000): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      sub.dispose();
      reject(new Error(`timed out waiting for ${what}`));
    }, ms);
    const sub = event((v) => {
      if (ok(v)) {
        clearTimeout(timer);
        sub.dispose();
        resolve(v);
      }
    });
  });
}

async function selectAndWait(panel: GeometryPanel, id: string | undefined): Promise<SelectedReport> {
  const got = next(panel.onDidSelect, `selection of ${id}`);
  panel.select(id);
  return got;
}

suite("3D geometry panel", () => {
  // T3656: no drawing of these tests may ask for a shader that doesn't compile.
  const refusals: (string | null)[] = [];
  let watch: vscode.Disposable | undefined;
  suiteSetup(async () => {
    watch = (await api()).geometry?.onDidRefuse((error) => refusals.push(error));
  });
  suiteTeardown(() => watch?.dispose());
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    assert.deepStrictEqual(refusals.splice(0), []);
  });

  test("T3656: a shader the graphics card refuses is told, and the rest is still drawn", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    const shown = async () => {
      const page = next<{ status: string }>(geometry.onDidShowPage, "the page");
      geometry.askPage();
      return (await page).status;
    };
    assert.ok(!(await shown()).includes("missing"));
    const told = next<string | null>(geometry.onDidRefuse, "the refusal");
    geometry.breakShader(true);
    const why = await told;
    assert.ok(why?.includes("broken for a test"), String(why));
    const text = await shown();
    assert.ok(text.includes(`Part of the drawing is missing: the graphics card refused it (${why}).`), text);
    // T3663: a picture of it says so too.
    const partial = path.join(os.tmpdir(), `volar-part-${process.pid}.png`);
    const saved = next<PictureReport>(geometry.onDidSavePicture, "the picture");
    const lacking = next<string>(geometry.onDidLackPicture, "the warning");
    geometry.savePicture(vscode.Uri.file(partial));
    const lacks = (what: string) =>
      `VOLAR: part of the drawing is missing in ${what}: the graphics card refused it (${why}).`;
    assert.strictEqual(await lacking, lacks(path.basename(partial)));
    await saved;
    assert.ok(png(fs.readFileSync(partial)).width > 0);
    fs.rmSync(partial);
    const copied = next(geometry.onDidCopyPicture, "the picture copied");
    const warned: string[] = [];
    const listening = geometry.onDidLackPicture((told) => warned.push(told));
    geometry.copyPicture();
    const { error } = await copied;
    // A window without the focus may not write the clipboard.
    assert.deepStrictEqual(warned, error === null ? [lacks("the copied picture")] : []);
    // The lines are still drawn and the view still turns.
    const turned = next<unknown>(geometry.onDidTurn, "the turn");
    geometry.key("2");
    await turned;
    const mended = next<string | null>(geometry.onDidRefuse, "the end of the refusal");
    geometry.breakShader(false);
    assert.strictEqual(await mended, null);
    assert.ok(!(await shown()).includes("missing"));
    // And a whole picture says nothing.
    warned.length = 0;
    const whole = next<PictureReport>(geometry.onDidSavePicture, "the whole picture");
    geometry.savePicture(vscode.Uri.file(partial));
    await whole;
    fs.rmSync(partial);
    listening.dispose();
    assert.deepStrictEqual(warned, []);
    assert.deepStrictEqual(refusals.splice(0), [why, null]);
  });

  test("vanilla.avl: panel opens, draws 3 surfaces, selection round trip", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry, client } = await api();
    assert.ok(client, "volar-lsp was not started (build it with cargo build -p volar-lsp)");
    assert.ok(tree && geometry);
    await tree.refresh();
    assert.strictEqual(tree.document?.toString(), uri.toString());

    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    const report = await drawn;
    assert.ok(geometry.visible);
    assert.deepStrictEqual(report.summary, { surfaces: 5, sources: 3, bodies: 0, panels: 294, triangles: 588 });
    // The panel is a webview tab beside the editor.
    const tabs = vscode.window.tabGroups.all.flatMap((g) => g.tabs);
    assert.ok(
      tabs.some((t) => t.input instanceof vscode.TabInputWebview && t.label === "VOLAR 3D: vanilla.avl"),
      tabs.map((t) => t.label).join(", "),
    );

    // Tree ids select the surface and its image, sections select their
    // surface (and mark themselves on it), other items select nothing.
    assert.deepStrictEqual(await selectAndWait(geometry, "surface/0"), {
      selection: { kind: "surface", index: 0 },
      highlighted: 2,
    });
    assert.deepStrictEqual(await selectAndWait(geometry, "surface/2/section/1"), {
      selection: { kind: "surface", index: 2, section: 0 },
      highlighted: 1,
    });
    assert.deepStrictEqual(await selectAndWait(geometry, "body/0"), {
      selection: { kind: "body", index: 0 },
      highlighted: 0,
    });
    assert.deepStrictEqual(await selectAndWait(geometry, "controls"), { selection: null, highlighted: 0 });
    assert.deepStrictEqual(await selectAndWait(geometry, undefined), { selection: null, highlighted: 0 });

    // Running the command again keeps one panel and redraws.
    const again = next<DrawnReport>(geometry.onDidDraw, "the redraw", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    assert.deepStrictEqual((await again).summary.sources, 3);
    const panels = vscode.window.tabGroups.all
      .flatMap((g) => g.tabs)
      .filter((t) => t.input instanceof vscode.TabInputWebview && t.label.startsWith("VOLAR 3D"));
    assert.strictEqual(panels.length, 1);
  });

  test("T2847: vanilla.avl's Show menu: AVL's geometry plot items, and the loading after a run", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const shows = (item: string, what: (r: ItemsReport) => boolean = () => true) =>
      next<ItemsReport>(geometry.onDidShowItems, `the ${item}`, what);
    const start = shows("panel");
    await vscode.commands.executeCommand("volar.showGeometry");
    assert.deepStrictEqual((await start).shown, {});
    // 41 strips of 294 elements in 5 surfaces: a chord line per strip and one more per surface.
    for (const [item, lines] of [
      ["chords", 46],
      ["bound", 294],
      ["trailing", 46],
      ["points", 4 * 294],
    ] as const) {
      const on = shows(item, (r) => item in r.shown);
      geometry.showItem(item, true);
      assert.strictEqual((await on).shown[item], lines, item);
      const off = shows(item, (r) => !(item in r.shown));
      geometry.showItem(item, false);
      assert.deepStrictEqual((await off).shown, {});
    }
    // T2852: the numbers, 5 surfaces', 41 strips' and 294 vortices' (no body).
    const numbers = shows("numbers", (r) => Object.keys(r.shown).length === 4);
    for (const item of ["surfaceNumbers", "stripNumbers", "vortexNumbers", "bodyNumbers"]) {
      geometry.showItem(item, true);
    }
    const all = await numbers;
    assert.deepStrictEqual(all.shown, { surfaceNumbers: 5, stripNumbers: 41, vortexNumbers: 294, bodyNumbers: 0 });
    assert.strictEqual(all.labels, 5 + 41 + 294);
    for (const item of Object.keys(all.shown)) {
      const off = shows(item, (r) => !(item in r.shown));
      geometry.showItem(item, false);
      await off;
    }
    const axes = shows("axes", (r) => r.labels > 5);
    geometry.showItem("axes", true);
    assert.ok((await axes).labels > 5);

    // The loading waits for a run of this file with the elements' Delta Cp.
    const waiting = shows("loading", (r) => "loading" in r.shown);
    geometry.showItem("loading", true);
    assert.ok([0, 294 + 294 - 41].includes((await waiting).shown.loading));
    const fixture = path.resolve(__dirname, "../../../../tests/data/plots/vanilla/case-1.json");
    const result = { cases: [JSON.parse(fs.readFileSync(fixture, "utf8")).case] };
    const run = shows("run", (r) => r.shown.loading > 0);
    geometry.colour({
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: true, result, error: null, stale: false },
    });
    assert.strictEqual((await run).shown.loading, 294 + 294 - 41, "an arrow each, and the line through their ends");
    const refused = shows("refusal", (r) => r.scaleError !== null);
    geometry.setScale("loading", "-1");
    const bad = await refused;
    assert.deepStrictEqual(
      [bad.scales, bad.scaleError],
      [{ normals: 1, loading: 1, forces: 1, flow: 1 }, "The scale is a number over 0"],
    );
    const twice = shows("scale", (r) => r.scales.loading === 2);
    geometry.setScale("loading", "2");
    const good = await twice;
    assert.deepStrictEqual([good.scales, good.scaleError], [{ normals: 1, loading: 2, forces: 1, flow: 1 }, null]);
    // T2886: the normal vectors have a box of their own, which a bad value leaves as it was.
    const half = shows("the normals' scale", (r) => r.scales.normals === 0.5);
    geometry.setScale("normals", "0.5");
    assert.deepStrictEqual((await half).scales, { normals: 0.5, loading: 2, forces: 1, flow: 1 });
    const kept = shows("the second refusal", (r) => r.scaleError !== null);
    geometry.setScale("normals", "long");
    assert.deepStrictEqual((await kept).scales, { normals: 0.5, loading: 2, forces: 1, flow: 1 });
    const back = shows(
      "AVL's scales",
      (r) => r.scaleError === null && r.scales.normals === 1 && r.scales.loading === 1,
    );
    geometry.setScale("normals", "1");
    geometry.setScale("loading", "1");
    await back;
  });

  test("T2854: bd.avl's Show menu: the body's source line and its loading", async () => {
    const uri = sample("bd.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const shows = (item: string, what: (r: ItemsReport) => boolean) =>
      next<ItemsReport>(geometry.onDidShowItems, `the ${item}`, what);
    const fixture = path.resolve(__dirname, "../../../../tests/data/plots/bd/case-1.json");
    const { case: solved } = JSON.parse(fs.readFileSync(fixture, "utf8")) as {
      case: { bodies: { dcp: number[][] }[]; surfaces: { strips: { dcp: number[] }[] }[] };
    };
    const segments = solved.bodies.reduce((n, b) => n + b.dcp.length, 0);
    const strips = solved.surfaces.flatMap((s) => s.strips);
    const vortices = strips.reduce((n, t) => n + t.dcp.length, 0);
    assert.ok(segments > 0);
    // A line and a cross of three strokes per segment.
    const source = shows("source line", (r) => r.shown.source > 0);
    await vscode.commands.executeCommand("volar.showGeometry");
    geometry.showItem("source", true);
    assert.strictEqual((await source).shown.source, 4 * segments);
    const loading = shows("loading", (r) => r.shown.loading > 0);
    geometry.showItem("loading", true);
    geometry.colour({
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: true, result: { cases: [solved] }, error: null, stale: false },
    });
    assert.strictEqual((await loading).shown.loading, segments + vortices + vortices - strips.length);
  });

  test("T2855: the off-body flow of bd.avl's run, at the points it starts with and at typed ones", async () => {
    const uri = sample("bd.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry, client } = await api();
    assert.ok(tree && geometry && client);
    await tree.refresh();
    const report = (what: string, is: (r: ItemsReport) => boolean) =>
      next<ItemsReport>(geometry.onDidShowItems, what, is);
    const start = report("the panel", () => true);
    await vscode.commands.executeCommand("volar.showGeometry");
    await start;
    const fixture = path.resolve(__dirname, "../../../../tests/data/plots/bd/case-1.json");
    const { case: solved } = JSON.parse(fs.readFileSync(fixture, "utf8")) as { case: Record<string, unknown> };
    const event = {
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: true, result: { cases: [solved] }, error: null, stale: false },
    };
    // The server's answer, or its error without a volar program (CI's extension tests have none).
    const line = "70,0,0:90,0,0:3";
    const { cases } = { cases: [{ case: 1, state: solved.state, controls: solved.controls }] };
    const params = { textDocument: { uri: uri.toString() }, case: 1, points: line, state: { cases } };
    const answer = await client.sendRequest<{ ok: boolean; error: string | null }>("volar/survey", params);
    geometry.showItem("flow", true);
    const settled = (r: ItemsReport) => r.surveyError !== null || r.shown.flow > 0;
    const first = report("the flow", (r) => settled(r) && r.survey !== "");
    geometry.colour(event);
    const grid = await first;
    assert.match(grid.survey, /^([-\d.]+,[-\d.]+,[-\d.]+:){4}9:5$/);
    assert.deepStrictEqual([grid.shown.flow, grid.surveyError], answer.ok ? [45 * 8, null] : [0, answer.error]);
    const typed = report("the line", (r) => settled(r) && r.survey === line && r.shown.flow !== 45 * 8);
    geometry.setSurvey(line);
    assert.strictEqual((await typed).shown.flow, answer.ok ? 3 * 8 : 0);
    const refused = report("a bad line", (r) => r.survey === "0,0,0:1,0,0:1" && r.surveyError !== null);
    geometry.setSurvey("0,0,0:1,0,0:1");
    const bad = await refused;
    assert.strictEqual(bad.shown.flow, 0);
    if (answer.ok) {
      assert.strictEqual(bad.surveyError, "'1' is not a whole number from 2 up");
    }
    const off = report("no flow", (r) => !("flow" in r.shown));
    geometry.showItem("flow", false);
    await off;
  });

  test("T2694: the vortex forces of vanilla.avl's run, asked for when they are shown", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry, client } = await api();
    assert.ok(tree && geometry && client);
    await tree.refresh();
    const report = (what: string, is: (r: ItemsReport) => boolean) =>
      next<ItemsReport>(geometry.onDidShowItems, what, is);
    const start = report("the panel", () => true);
    await vscode.commands.executeCommand("volar.showGeometry");
    await start;
    const event = { uri: uri.toString(), case: 1 };
    // The server's answer, or its error without a volar program.
    const answer = await client.sendRequest<{ ok: boolean; result: unknown; error: string | null }>(
      "volar/run",
      forcesParams({ ...event, answer: null }),
    );
    const fixture = path.resolve(__dirname, "../../../../tests/data/plots/vanilla/case-1.json");
    const result = { cases: [JSON.parse(fs.readFileSync(fixture, "utf8")).case] };
    geometry.colour({ ...event, answer: { schema: 1, ok: true, result, error: null, stale: false } });
    const settled = (r: ItemsReport) => r.forcesError !== null || r.shown.forces > 0;
    const shown = report("the forces", settled);
    geometry.showItem("forces", true);
    // Three strokes to an arrow, one for each force that isn't nothing.
    const solved = answer.result as { cases: { surfaces: { strips: { force: number[][] }[] }[] }[] } | null;
    const all = solved?.cases[0].surfaces.flatMap((s) => s.strips.flatMap((t) => t.force)) ?? [];
    assert.ok(!answer.ok || all.length === 294);
    const some = all.filter((f) => f.some((v) => v !== 0)).length;
    const want = answer.ok ? [3 * some, null] : [0, answer.error];
    assert.ok(!answer.ok || some > 200);
    const first = await shown;
    assert.deepStrictEqual([first.shown.forces, first.forcesError], want);
    // Another run: the last one's arrows go until its own are there.
    const again = report("the next run's forces", settled);
    const gone = report("no forces yet", (r) => r.shown.forces === 0 && r.forcesError === null);
    geometry.colour({ ...event, answer: { schema: 1, ok: true, result, error: null, stale: false } });
    await gone;
    const second = await again;
    assert.deepStrictEqual([second.shown.forces, second.forcesError], want);
    const off = report("none", (r) => !("forces" in r.shown) && r.forcesError === null);
    geometry.showItem("forces", false);
    await off;
  });

  test("T2857: Save PNG writes the view at twice its size", async () => {
    const uri = sample("bd.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    assert.strictEqual((await drawn).renderer, "webgl", "the tests' VS Code draws WebGL by software");
    const target = vscode.Uri.file(path.join(os.tmpdir(), `volar-3d-${process.pid}.png`));
    const saved = next<PictureReport>(geometry.onDidSavePicture, "the picture");
    geometry.savePicture(target);
    const report = await saved;
    assert.strictEqual(report.uri.toString(), target.toString());
    const file = Buffer.from(await vscode.workspace.fs.readFile(target));
    await vscode.workspace.fs.delete(target);
    const { width, height, pixels } = png(file);
    assert.deepStrictEqual([width, height], [2 * report.width, 2 * report.height]);
    assert.ok(width > 200 && height > 200, `${width} by ${height}`);
    // T2884: the same picture for the clipboard.
    const copied = next(geometry.onDidCopyPicture, "the picture copied");
    geometry.copyPicture();
    assertCopied(await copied, file);
    // The model fills the middle: its colours, and the background around it.
    const colours = new Set<number>();
    for (let y = Math.floor(height / 4); y < (3 * height) / 4; y++) {
      for (let x = Math.floor(width / 4); x < (3 * width) / 4; x++) {
        colours.add(pixels.readUInt32BE(4 * (y * width + x)));
      }
    }
    assert.ok(colours.size > 10, `${colours.size} colours`);
  });

  test("T3678: behind another tab the view turns to a strip and its picture is the same", async () => {
    const uri = sample("bd.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri), vscode.ViewColumn.One);
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    const target = vscode.Uri.file(path.join(os.tmpdir(), `volar-3d-behind-${process.pid}.png`));
    const picture = async () => {
      const saved = next<PictureReport>(geometry.onDidSavePicture, "the picture");
      geometry.savePicture(target);
      await saved;
      return Buffer.from(await vscode.workspace.fs.readFile(target));
    };
    const near = { azimuth: 0.7, elevation: 0.4, distance: 2, target: [1, 1, 0] };
    const placed = async () => {
      const seen = next(geometry.onDidView, "the camera");
      geometry.setView(near);
      await seen;
      const turned = next(geometry.onDidShowSelection, "the turn to the surface");
      await selectAndWait(geometry, "surface:1");
      return { report: await turned, file: await picture() };
    };
    const front = await placed();
    try {
      // The other tab, over the view.
      const other = await vscode.workspace.openTextDocument(sample("vanilla.avl"));
      await vscode.window.showTextDocument(other, { viewColumn: vscode.ViewColumn.Two, preserveFocus: true });
      const behind = await placed();
      assert.deepStrictEqual(behind.report, front.report);
      assert.ok(behind.file.equals(front.file), "the picture");
    } finally {
      await vscode.workspace.fs.delete(target);
    }
  });

  test("T3578: a view that was narrow and is wide again shows what it did", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    await layout(0.3, 0.7);
    // The colour scale, a line under it, numbers and axes on the model, a selected surface and the keys.
    const fixture = path.resolve(__dirname, "../../../../tests/data/plots/vanilla/case-1.json");
    const result = { cases: [JSON.parse(fs.readFileSync(fixture, "utf8")).case] };
    const coloured = next<ColouredReport>(geometry.onDidColour, "the colours");
    geometry.colour({
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: true, result, error: null, stale: false },
    });
    await coloured;
    for (const item of ["axes", "surfaceNumbers", "stripNumbers"]) {
      const shown = next<ItemsReport>(geometry.onDidShowItems, item, (r) => item in r.shown);
      geometry.showItem(item, true);
      await shown;
    }
    const turned = next(geometry.onDidShowSelection, "the selection's turn");
    await selectAndWait(geometry, "surface:1");
    await turned;
    const keys = next(geometry.onDidShowKeys, "the keys");
    geometry.pressKeys();
    assert.strictEqual((await keys).shown, true);
    // Turned and nearer than the whole model's view, which the panel would frame anew.
    const seen = next(geometry.onDidView, "the camera");
    geometry.setView({ azimuth: 0.7, elevation: 0.4, distance: 9, target: [1, 1, 0] });
    await seen;

    // Places to a millionth of a pixel: a view as near again comes from products that round.
    const page = async () => {
      const got = next<PageReport>(geometry.onDidShowPage, "the page");
      geometry.askPage();
      const { width, state } = await got;
      return { width, state: state.replace(/-?\d+\.\d{7,}/g, (v) => Number(v).toFixed(6)) };
    };
    // The page once it is as `is` says and two looks at it are the same.
    const settled = async (what: string, is: (width: number) => boolean) => {
      let last = await page();
      for (const end = Date.now() + 20_000; Date.now() < end; ) {
        await new Promise((resolve) => setTimeout(resolve, 100));
        const now = await page();
        if (is(now.width) && now.width === last.width && now.state === last.state) {
          return now;
        }
        last = now;
      }
      throw new Error(`${what}: ${last.width} pixels wide`);
    };
    const target = vscode.Uri.file(path.join(os.tmpdir(), `volar-3d-sized-${process.pid}.png`));
    const saved = async () => {
      const done = next<PictureReport>(geometry.onDidSavePicture, "the picture");
      geometry.savePicture(target);
      await done;
      const file = fs.readFileSync(target.fsPath);
      fs.unlinkSync(target.fsPath);
      return png(file);
    };
    const before = await settled("wide", () => true);
    const picture = await saved();
    await layout(0.7, 0.3);
    const narrow = await settled("narrow", (w) => w < 0.7 * before.width);
    assert.notStrictEqual(narrow.state, before.state);
    await layout(0.3, 0.7);
    const after = await settled("wide again", (w) => w === before.width);
    const at = [...before.state].findIndex((c, k) => c !== after.state[k]);
    const part = (r: { state: string }) => r.state.slice(Math.max(0, at - 200), at + 300);
    assert.ok(after.state === before.state, `before:\n${part(before)}\nafter:\n${part(after)}`);
    for (const shown of ["Surface", "legend", "keys-help", "stroke"]) {
      assert.ok(before.state.includes(shown), shown);
    }
    const again = await saved();
    assert.deepStrictEqual([again.width, again.height], [picture.width, picture.height]);
    assert.ok(again.pixels.equals(picture.pixels), "the picture that Save PNG writes");
  });

  // T2900: a narrow view keeps its room for the drawing: one line of buttons, the others in a menu.
  test("T2900: the toolbar of a narrow view, and its menu", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    const fixture = path.resolve(__dirname, "../../../../tests/data/plots/vanilla/case-1.json");
    const result = { cases: [JSON.parse(fs.readFileSync(fixture, "utf8")).case] };
    const coloured = next<ColouredReport>(geometry.onDidColour, "the colours");
    geometry.colour({
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: true, result, error: null, stale: false },
    });
    await coloured;
    const page = () => {
      const got = next<PageReport>(geometry.onDidShowPage, "the page");
      geometry.askPage();
      return got;
    };
    const when = async (what: string, is: (p: PageReport) => boolean) => {
      for (const end = Date.now() + 20_000; Date.now() < end; ) {
        const p = await page();
        if (is(p)) {
          return p;
        }
        await new Promise((resolve) => setTimeout(resolve, 100));
      }
      throw new Error(what);
    };
    const wide = async () => {
      await layout(0.3, 0.7);
      return when("a wide view", (p) => p.width > 480 && p.menu === null);
    };
    await wide();
    await layout(0.7, 0.3);
    const folded = await when("a narrow view", (p) => p.width <= 480 && p.menu !== null);
    const items = ["Front", "Top", "Side", "Iso", "range", "Save PNG", "Copy picture", "Note", "?"];
    assert.deepStrictEqual(folded.menu, { open: false, items });
    assert.ok(folded.height - folded.head >= (2 / 3) * folded.height, `${folded.head} of ${folded.height} pixels`);

    // Each does what it does in a wide view, and closes the menu.
    const target = vscode.Uri.file(path.join(os.tmpdir(), `volar-3d-menu-${process.pid}.png`));
    const open = async () => {
      geometry.pressItem("More");
      assert.strictEqual((await page()).menu?.open, true);
    };
    const views = new Set<string>();
    for (const name of ["Front", "Top", "Side", "Iso"]) {
      await open();
      geometry.pressItem(name);
      const p = await page();
      assert.strictEqual(p.menu?.open, false, name);
      views.add(p.state);
    }
    assert.strictEqual(views.size, 4, "four views");
    await open();
    const saved = next<PictureReport>(geometry.onDidSavePicture, "the picture");
    geometry.savePicture(target);
    await saved;
    assert.ok(png(fs.readFileSync(target.fsPath)).width > 0);
    fs.unlinkSync(target.fsPath);
    assert.strictEqual((await page()).menu?.open, false, "Save PNG");
    await open();
    const copied = next(geometry.onDidCopyPicture, "the picture copied");
    geometry.pressItem("Copy picture");
    await copied;
    await open();
    const noting = (await page()).state;
    geometry.pressItem("Note");
    assert.notStrictEqual((await page()).state, noting);
    geometry.pressItem("Note");
    await open();
    const keys = next(geometry.onDidShowKeys, "the keys");
    geometry.pressItem("?");
    assert.strictEqual((await keys).shown, true);
    assert.strictEqual((await page()).menu?.open, false, "?");

    // Show and More take turns, and a wide view has every button in its line again.
    await open();
    geometry.pressItem("Show");
    assert.strictEqual((await page()).menu?.open, false);
    await open();
    assert.strictEqual((await wide()).menu, null);
  });

  test("T3087: a surface without vortex elements: grey in the tree and the view, with its note", async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-empty-"));
    const text = fs.readFileSync(sample("vanilla.avl").fsPath, "latin1").split(/\r?\n/);
    const at = text.findIndex((l) => l.trim() === "H-stab");
    const spacing = text.findIndex((l, k) => k > at && /^\s*\d/.test(l));
    text[spacing] = text[spacing].replace(/\d+/, "0");
    const file = path.join(dir, "empty.avl");
    fs.writeFileSync(file, text.join("\n"), "latin1");
    try {
      const uri = vscode.Uri.file(file);
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
      const { tree, geometry } = await api();
      assert.ok(tree && geometry);
      await tree.refresh();
      const note = "surface `H-stab` has no vortex elements (Nchordwise is below 1): it carries no load, as in AVL";
      const [wing, tail] = tree.getChildren(tree.getChildren()[1]).map((n) => tree.getTreeItem(n));
      const colour = (item: vscode.TreeItem) => (item.iconPath as vscode.ThemeIcon).color?.id;
      assert.deepStrictEqual([colour(wing), colour(tail)], [undefined, "disabledForeground"]);
      assert.strictEqual(String(tail.tooltip).split("\n")[0], note);
      const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
      await vscode.commands.executeCommand("volar.showGeometry");
      const { summary } = await drawn;
      // Its strips (one quad each, and its image's) take the place of its panels.
      const { panels, triangles } = summary;
      assert.ok(triangles > 2 * panels, `${panels} panels, ${triangles} triangles`);
      const hovered = async (surface: number, panel: number) => {
        const h = next<string | null>(geometry.onDidHover, `the hover of ${surface}/${panel}`);
        geometry.hover(surface, panel);
        return h;
      };
      // T3104: by its strips, which a click picks.
      assert.strictEqual(await hovered(2, 1), `H-stab, strip 2: ${note}`);
      assert.strictEqual(await hovered(3, 0), `H-stab (YDUP), strip 1: ${note}`);
      assert.strictEqual(await hovered(2, -1), null);
      assert.strictEqual(await hovered(0, 0), "Wing, strip 1");
      const strip = next(geometry.onDidPickStrip, "the grey strip's pick");
      geometry.click(2, 3);
      assert.deepStrictEqual(await strip, { surface: 2, strip: 3, quantity: "cl" });
    } finally {
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await removeFolder(dir);
    }
  });

  test("T4048: half a stabilizer says so in the tree and the view, and the fix of its mark ends it", async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-half-"));
    const text = fs.readFileSync(sample("vanilla.avl").fsPath, "latin1").split(/\r?\n/);
    const at = text.findIndex((l) => l.trim() === "H-stab");
    text.splice(
      text.findIndex((l, k) => k > at && l.startsWith("YDUP")),
      2,
    );
    const file = path.join(dir, "half.avl");
    fs.writeFileSync(file, text.join("\n"), "latin1");
    try {
      const uri = vscode.Uri.file(file);
      const document = await vscode.workspace.openTextDocument(uri);
      await vscode.window.showTextDocument(document);
      const { tree, geometry } = await api();
      assert.ok(tree && geometry);
      await tree.refresh();
      const tips = () => tree.getChildren(tree.getChildren()[1]).map((n) => String(tree.getTreeItem(n).tooltip));
      const words = /^surface `H-stab` is on the right side only \(y 0 to [\d.]+\), with no surface across from it/;
      assert.deepStrictEqual(
        tips().map((t) => words.test(t)),
        [false, true, false],
        tips().join("\n"),
      );
      const note = tips()[1].split("\n")[0];
      const shown = (surfaces: number) =>
        next<DrawnReport>(
          geometry.onDidDraw,
          `the drawing of ${surfaces} surfaces`,
          (r) => r.uri === uri.toString() && r.summary.surfaces === surfaces,
        );
      const drawn = shown(4);
      await vscode.commands.executeCommand("volar.showGeometry");
      await drawn;
      const hovered = async (surface: number) => {
        const h = next<string | null>(geometry.onDidHover, `the hover of ${surface}`);
        geometry.hover(surface, 0);
        return h;
      };
      assert.strictEqual(await hovered(2), `H-stab, strip 1: ${note}`);
      assert.strictEqual(await hovered(0), "Wing, strip 1");

      const marks = () => vscode.languages.getDiagnostics(uri).filter((d) => d.message === note);
      assert.strictEqual(marks().length, 1);
      const actions = await codeActions(uri, marks()[0].range);
      const fix = actions.find((a) => a.title === "Mirror H-stab with YDUPLICATE 0");
      assert.ok(fix?.edit, actions.map((a) => a.title).join(", "));
      const whole = shown(5);
      await vscode.workspace.applyEdit(fix.edit);
      await whole;
      await tree.refresh();
      assert.ok(!tips().some((t) => t.includes("side only")), tips().join("\n"));
      assert.strictEqual(await hovered(3), "H-stab (YDUP), strip 1");
      await vscode.commands.executeCommand("workbench.action.files.revert");
    } finally {
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await removeFolder(dir);
    }
  });

  test("T2889: a note on the view, in its picture, that a turn leaves where it is", async () => {
    const uri = sample("bd.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    let count = 0;
    const picture = async () => {
      const target = vscode.Uri.file(path.join(os.tmpdir(), `volar-note-${process.pid}-${count++}.png`));
      const saved = next<PictureReport>(geometry.onDidSavePicture, "the picture");
      geometry.savePicture(target);
      await saved;
      const file = Buffer.from(await vscode.workspace.fs.readFile(target));
      await vscode.workspace.fs.delete(target);
      return png(file);
    };
    const turned = async (angles: string) => {
      const there = next<ItemsReport>(geometry.onDidShowItems, angles, (r) => r.angles === angles);
      geometry.setAngles(angles);
      await there;
    };
    const notesAfter = async (what: string, act: () => void) => {
      const changed = next(geometry.onDidChangeNotes, what);
      act();
      return changed;
    };
    /** The box of the pixels in which `a` and `b` differ, as fractions of the picture, or null. */
    const difference = (a: Picture, b: Picture) => {
      assert.deepStrictEqual([a.width, a.height], [b.width, b.height]);
      const at = Array.from({ length: a.width * a.height }, (_, k) => k).filter(
        (k) => a.pixels.readUInt32BE(4 * k) !== b.pixels.readUInt32BE(4 * k),
      );
      const of = (vs: number[], size: number) => [
        vs.reduce((m, v) => Math.min(m, v), Infinity) / size,
        vs.reduce((m, v) => Math.max(m, v), 0) / size,
      ];
      return at.length === 0
        ? null
        : {
            x: of(
              at.map((k) => k % a.width),
              a.width,
            ),
            y: of(
              at.map((k) => Math.floor(k / a.width)),
              a.height,
            ),
          };
    };
    await turned("-45 20");
    const iso = await picture();
    await turned("0 0");
    const side = await picture();
    const [note] = await notesAfter("the note", () =>
      geometry.note({ action: "put", x: 0.25, y: 0.125, text: "CG range" }),
    );
    assert.ok(note.text === "CG range" && Math.abs(note.x - 0.25) < 0.01 && Math.abs(note.y - 0.125) < 0.01);
    // The note's 8 letters of 12 pixels, from its place to the right and up.
    const noted = (before: Picture, after: Picture) => {
      const box = difference(before, after);
      assert.ok(box !== null, "the picture has the note");
      const [w, h] = [before.width / 2, before.height / 2];
      const near = (v: number, want: number, within: number) =>
        assert.ok(Math.abs(v - want) <= within, `${v}, not ${want}: ${JSON.stringify(box)}`);
      near(w * (box.x[0] - note.x), 0, 4);
      near(w * (box.x[1] - note.x), 55, 25);
      near(h * (note.y - box.y[1]), 0, 6);
      near(h * (note.y - box.y[0]), 11, 6);
    };
    noted(side, await picture());
    await turned("-45 20");
    noted(iso, await picture());
    geometry.note({ action: "click", note: 0 });
    assert.deepStrictEqual(await notesAfter("none", () => geometry.note({ action: "key", key: "Delete" })), []);
    assert.strictEqual(difference(iso, await picture()), null);
  });

  // T3657: after a reset of the graphics card the view is as before, its colours too.
  test("T3657: a drawing that the graphics card drops comes back", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    const run = path.join(path.resolve(__dirname, "../../../.."), "crates/volar-lsp/tests/run");
    const read = (name: string) => JSON.parse(fs.readFileSync(path.join(run, name), "utf8"));
    const [result, pressures] = [read("vanilla-strips.json"), read("vanilla-pressures.json")];
    result.cases[0].surfaces.forEach((f: { strips: object[] }, i: number) =>
      f.strips.forEach((t, k) => Object.assign(t, pressures.cases[0].surfaces[i].strips[k])),
    );
    const answer = { schema: 1 as const, ok: true, result, error: null, stale: false };
    geometry.colour({ uri: uri.toString(), case: 1, answer });
    const coloured = next<ColouredReport>(geometry.onDidColour, "cp", (r) => r.quantity === "cp");
    geometry.setQuantity("cp");
    await coloured;
    let count = 0;
    const picture = async () => {
      const target = vscode.Uri.file(path.join(os.tmpdir(), `volar-lost-${process.pid}-${count++}.png`));
      const saved = next<PictureReport>(geometry.onDidSavePicture, "the picture");
      geometry.savePicture(target);
      await saved;
      const file = Buffer.from(await vscode.workspace.fs.readFile(target));
      await vscode.workspace.fs.delete(target);
      return png(file);
    };
    const status = async () => {
      const page = next<{ status: string }>(geometry.onDidShowPage, "the page");
      geometry.askPage();
      return (await page).status;
    };
    const unlike = (a: Picture, b: Picture) => {
      assert.deepStrictEqual([a.width, a.height], [b.width, b.height]);
      let n = 0;
      for (let k = 0; k < a.width * a.height; k++) {
        n += a.pixels.readUInt32BE(4 * k) === b.pixels.readUInt32BE(4 * k) ? 0 : 1;
      }
      return n;
    };
    const iso = next<unknown>(geometry.onDidTurn, "the view");
    geometry.key("4");
    await iso;
    const [before, said] = [await picture(), await status()];
    for (let round = 0; round < 2; round++) {
      const gone: Promise<boolean> = next<boolean>(geometry.onDidLoseContext, "the loss");
      geometry.loseContext(true);
      assert.strictEqual(await gone, true);
      const dropped = " The graphics card dropped the drawing, which returns once the card does.";
      assert.strictEqual(await status(), said + dropped);
      // The page itself goes on.
      const turned = next<unknown>(geometry.onDidTurn, "the turn");
      geometry.key("4");
      await turned;
      // T3663: no picture of nothing, neither as a file nor on the clipboard.
      const none = path.join(os.tmpdir(), `volar-none-${process.pid}.png`);
      const made: unknown[] = [];
      const listening = [
        geometry.onDidSavePicture((r) => made.push(r)),
        geometry.onDidCopyPicture((r) => made.push(r)),
      ];
      const why = "the graphics card dropped the drawing, which returns once the card does";
      const unsaved: Promise<string> = next<string>(geometry.onDidLackPicture, "the save's message");
      geometry.savePicture(vscode.Uri.file(none));
      assert.strictEqual(await unsaved, `VOLAR: the picture wasn't saved: ${why}.`);
      const uncopied: Promise<string> = next<string>(geometry.onDidLackPicture, "the copy's message");
      geometry.copyPicture();
      assert.strictEqual(await uncopied, `VOLAR: the picture wasn't copied: ${why}.`);
      assert.deepStrictEqual(made, []);
      assert.ok(!fs.existsSync(none));
      listening.forEach((l) => l.dispose());
      const back: Promise<boolean> = next<boolean>(geometry.onDidLoseContext, "the return");
      geometry.loseContext(false);
      assert.strictEqual(await back, false);
      assert.strictEqual(await status(), said);
      assert.strictEqual(unlike(before, await picture()), 0);
    }
    geometry.setQuantity("cl");
  });

  // T3649: from above the picture is that of the upper side's pressures, from below that of the lower side's.
  test("T3649: the pressure on the side seen, in the picture", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    const run = path.join(path.resolve(__dirname, "../../../.."), "crates/volar-lsp/tests/run");
    const read = (name: string) => JSON.parse(fs.readFileSync(path.join(run, name), "utf8"));
    const [result, pressures] = [read("vanilla-strips.json"), read("vanilla-pressures.json")];
    result.cases[0].surfaces.forEach((f: { strips: object[] }, i: number) =>
      f.strips.forEach((t, k) => Object.assign(t, pressures.cases[0].surfaces[i].strips[k])),
    );
    const coloured = async (quantity: string, act: () => void) => {
      const done = next<ColouredReport>(geometry.onDidColour, quantity, (r) => r.quantity === quantity);
      act();
      return done;
    };
    geometry.colour({
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: true, result, error: null, stale: false },
    });
    const both = await coloured("cp", () => geometry.setQuantity("cp"));
    assert.deepStrictEqual([both.panels, both.max], [294, -Number(both.min)]);
    let count = 0;
    const picture = async (quantity: string, angles: string) => {
      await coloured(quantity, () => geometry.setQuantity(quantity));
      // One range for all, so that the scales are alike too.
      await coloured(quantity, () => geometry.setRange("-1 1"));
      const there = next<ItemsReport>(geometry.onDidShowItems, angles, (r) => r.angles === angles);
      geometry.setAngles(angles);
      await there;
      const target = vscode.Uri.file(path.join(os.tmpdir(), `volar-side-${process.pid}-${count++}.png`));
      const saved = next<PictureReport>(geometry.onDidSavePicture, "the picture");
      geometry.savePicture(target);
      await saved;
      const file = Buffer.from(await vscode.workspace.fs.readFile(target));
      await vscode.workspace.fs.delete(target);
      return png(file);
    };
    // The pixels that differ below the scale's title, whose words do.
    const unlike = (a: Picture, b: Picture) => {
      assert.deepStrictEqual([a.width, a.height], [b.width, b.height]);
      let n = 0;
      for (let k = Math.floor(a.height * 0.2) * a.width; k < a.width * a.height; k++) {
        n += a.pixels.readUInt32BE(4 * k) === b.pixels.readUInt32BE(4 * k) ? 0 : 1;
      }
      return n;
    };
    for (const [angles, seen, other] of [
      ["0 90", "cp_upper", "cp_lower"],
      ["0 -90", "cp_lower", "cp_upper"],
    ] as const) {
      const side = await picture("cp", angles);
      const n = unlike(side, await picture(seen, angles));
      const m = unlike(side, await picture(other, angles));
      assert.ok(n === 0 && m > 1000, `${angles}: ${n} pixels unlike ${seen}, ${m} unlike ${other}`);
    }
    geometry.setRange("auto");
    geometry.setQuantity("cl");
  });

  test("T2853: surfaces and bodies hide from the tree, and all show again in another file", async () => {
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    const open = async (name: string) => {
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(sample(name)));
      const shown = next<ItemsReport>(geometry.onDidShowItems, name, (r) => r.hidden.length === 0);
      await tree.refresh();
      await vscode.commands.executeCommand("volar.showGeometry");
      await shown;
    };
    await open("bd.avl");
    // The panel may report another drawing in between: wait for the one with `count` parts hidden.
    const toggle = async (id: string, count: number) => {
      const done = next<ItemsReport>(geometry.onDidShowItems, id, (r) => r.hidden.length === count);
      await vscode.commands.executeCommand("volar.toggleInGeometry", { id });
      return await done;
    };
    const chords = next<ItemsReport>(geometry.onDidShowItems, "the chord lines", (r) => r.shown.chords > 0);
    geometry.showItem("chords", true);
    const whole = (await chords).shown.chords;
    // The wing and its image, 60 of the 83 strips, and their two last chord lines.
    const wing = await toggle("surface/0", 2);
    assert.deepStrictEqual(wing.hidden, ["surface/0", "surface/1"]);
    assert.strictEqual(wing.shown.chords, whole - 62);
    assert.deepStrictEqual((await toggle("body/0", 3)).hidden, ["surface/0", "surface/1", "body/0"]);
    assert.deepStrictEqual((await toggle("surface/0", 1)).hidden, ["body/0"]);
    // A section is no part: nothing happens. The tree's items carry the menu.
    await vscode.commands.executeCommand("volar.toggleInGeometry", { id: "surface/0/section/1" });
    const roots = await tree.getChildren();
    const items = (id: string) => roots.find((n) => n.id === id)?.children.map((n) => tree.getTreeItem(n).contextValue);
    assert.deepStrictEqual(items("surfaces"), ["geometryPart", "geometryPart", "geometryPart"]);
    assert.deepStrictEqual(items("bodies"), ["geometryPart"]);
    await open("vanilla.avl");
    const again = next<ItemsReport>(geometry.onDidShowItems, "no items", (r) => !("chords" in r.shown));
    geometry.showItem("chords", false);
    assert.deepStrictEqual((await again).hidden, []);
  });

  test("T2856: the angles box and the perspective", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const start = next<ItemsReport>(geometry.onDidShowItems, "the panel");
    await vscode.commands.executeCommand("volar.showGeometry");
    assert.strictEqual((await start).perspective, false);
    const after = async (what: string, is: (r: ItemsReport) => boolean, act: () => void) => {
      const done = next<ItemsReport>(geometry.onDidShowItems, what, is);
      act();
      const r = await done;
      return [r.angles, r.anglesError, r.perspective];
    };
    assert.deepStrictEqual(
      await after(
        "30 40",
        (r) => r.angles !== "-45 20",
        () => geometry.setAngles("30, 40"),
      ),
      ["30 40", null, false],
    );
    const refused = "Two angles in degrees, such as -45 20 (elevation -90 to 90)";
    assert.deepStrictEqual(
      await after(
        "a bad angle",
        (r) => r.anglesError !== null,
        () => geometry.setAngles("30 100"),
      ),
      ["30 40", refused, false],
    );
    assert.deepStrictEqual(
      await after(
        "perspective",
        (r) => r.perspective,
        () => geometry.setPerspective(true),
      ),
      ["30 40", null, true],
    );
    assert.deepStrictEqual(
      await after(
        "none",
        (r) => !r.perspective,
        () => geometry.setPerspective(false),
      ),
      ["30 40", null, false],
    );
  });

  test("an edit that breaks the file redraws with nothing, the fix draws again", async () => {
    const uri = sample("vanilla.avl");
    const editor = await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const first = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.summary.sources === 3);
    await vscode.commands.executeCommand("volar.showGeometry");
    await first;
    // A bad Mach number (line 3, 0-based 2): the file no longer loads.
    const broken = next<DrawnReport>(geometry.onDidDraw, "the broken drawing", (r) => r.summary.surfaces === 0);
    await editor.edit((e) => e.replace(new vscode.Range(2, 0, 2, editor.document.lineAt(2).text.length), "x"));
    await broken;
    const fixed = next<DrawnReport>(geometry.onDidDraw, "the fixed drawing", (r) => r.summary.sources === 3);
    await vscode.commands.executeCommand("undo");
    await fixed;
    await vscode.commands.executeCommand("workbench.action.files.revert");
  });
  test("T138: a run of vanilla colours its panels by strip cl, with the legend", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    // The run's strips (the fixture checked against `volar solve --json` in
    // crates/volar-cli/tests/lsp_run.rs; CI's extension tests have no volar program).
    const fixture = path.resolve(
      __dirname,
      "..",
      "..",
      "..",
      "..",
      "crates",
      "volar-lsp",
      "tests",
      "run",
      "vanilla-strips.json",
    );
    const result = JSON.parse(fs.readFileSync(fixture, "utf8"));
    // Not the colours of an earlier test's run, which the new panel takes.
    const lowest = -0.09183646212004226;
    const coloured = next<ColouredReport>(geometry.onDidColour, "the colouring", (r) => r.min === lowest);
    geometry.colour({
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: true, result, error: null, stale: false },
    });
    const c = await coloured;
    assert.strictEqual(c.quantity, "cl");
    assert.strictEqual(c.panels, 294);
    assert.strictEqual(c.min, lowest);
    assert.strictEqual(c.max, 1.3234354070366574);
    assert.strictEqual(c.range, "auto");
    assert.strictEqual(c.rangeError, null);
    // T2837: the scale names its run, and says so when the file has changed since.
    assert.deepStrictEqual(c.notes, ["Run case 1: beta 0"]);
    const changed = next<ColouredReport>(geometry.onDidColour, "the changed file's note", (r) => r.notes.length === 2);
    const text = await vscode.workspace.openTextDocument(uri);
    const line = text.lineAt(0);
    const edit = new vscode.WorkspaceEdit();
    edit.replace(uri, line.range, `${line.text} again`);
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.deepStrictEqual((await changed).notes, ["Run case 1: beta 0", "The file has changed since this run"]);
    const back = next<ColouredReport>(geometry.onDidColour, "the file as it ran", (r) => r.notes.length === 1);
    const undo = new vscode.WorkspaceEdit();
    undo.replace(uri, text.lineAt(0).range, line.text);
    assert.ok(await vscode.workspace.applyEdit(undo));
    await back;
    assert.ok(await text.save());
    // The keys' help stays off the scale, with the view narrow and wide.
    const keysShown = async () => {
      const shown = next(geometry.onDidShowKeys, "the keys");
      geometry.pressKeys();
      const h = await shown;
      const hidden = next(geometry.onDidShowKeys, "the keys hidden");
      geometry.pressKeys();
      await hidden;
      return h;
    };
    const widths: number[] = [];
    for (const layout of ["workbench.action.evenEditorWidths", "workbench.action.minimizeOtherEditors"]) {
      await vscode.commands.executeCommand(layout);
      await new Promise((r) => setTimeout(r, 300));
      const h = await keysShown();
      assert.strictEqual(h.shown, true);
      assert.strictEqual(h.scale, true, "the scale shows");
      assert.strictEqual(h.covers, false, `the keys cover the scale ${h.width} pixels wide`);
      widths.push(h.width);
    }
    assert.notStrictEqual(widths[0], widths[1], `${widths.join(", ")}`);
    // T1623: the range box: symmetric, fixed, a bad entry (kept as it was), auto.
    const ranged = async (text: string) => {
      const r = next<ColouredReport>(geometry.onDidColour, `the range ${text}`);
      geometry.setRange(text);
      return r;
    };
    let r = await ranged("symmetric");
    assert.deepStrictEqual(
      [r.min, r.max, r.range, r.rangeError, r.panels],
      [-1.3234354070366574, 1.3234354070366574, "symmetric", null, 294],
    );
    r = await ranged("0, 1.5");
    assert.deepStrictEqual([r.min, r.max, r.range, r.rangeError], [0, 1.5, "0 1.5", null]);
    r = await ranged("1 0");
    assert.deepStrictEqual([r.min, r.max, r.range, r.rangeError], [0, 1.5, "0 1.5", "the min must be below the max"]);
    r = await ranged("auto");
    assert.deepStrictEqual(
      [r.min, r.max, r.range, r.rangeError],
      [-0.09183646212004226, 1.3234354070366574, "auto", null],
    );
    // T1638: the quantity picker: c cl / Cref recolours with its own min
    // and max; an unknown quantity keeps it; back to cl.
    const picked = async (q: string) => {
      const p = next<ColouredReport>(geometry.onDidColour, `the quantity ${q}`);
      geometry.setQuantity(q);
      return p;
    };
    const ccl = (result as { cases: { surfaces: { strips: { c_cl: number }[] }[] }[] }).cases[0].surfaces.flatMap((f) =>
      f.strips.map((t) => t.c_cl),
    );
    r = await picked("c_cl");
    assert.deepStrictEqual([r.quantity, r.min, r.max, r.panels], ["c_cl", Math.min(...ccl), Math.max(...ccl), 294]);
    r = await picked("bogus");
    assert.strictEqual(r.quantity, "c_cl");
    r = await picked("cl");
    assert.deepStrictEqual([r.quantity, r.min, r.max], ["cl", -0.09183646212004226, 1.3234354070366574]);
    // T1691: Delta Cp needs the run's per-vortex values: without them
    // nothing is coloured; with them (vanilla-dcp.json, checked in
    // lsp_run.rs) every panel is, over a symmetric range on blue-white-red.
    r = await picked("dcp");
    assert.deepStrictEqual([r.quantity, r.panels], [null, 0]);
    const dcp = JSON.parse(fs.readFileSync(fixture.replace("vanilla-strips.json", "vanilla-dcp.json"), "utf8"));
    const both = structuredClone(result);
    both.cases[0].surfaces.forEach((f: { strips: { dcp?: number[] }[] }, i: number) =>
      f.strips.forEach((t, j) => (t.dcp = dcp.cases[0].surfaces[i].strips[j].dcp)),
    );
    const values = (dcp.cases[0].surfaces as { strips: { dcp: number[] }[] }[]).flatMap((f) =>
      f.strips.flatMap((t) => t.dcp),
    );
    const peak = Math.max(...values.map(Math.abs));
    const withDcp = next<ColouredReport>(geometry.onDidColour, "the Delta Cp colouring");
    geometry.colour({
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: true, result: both, error: null, stale: false },
    });
    r = await withDcp;
    assert.deepStrictEqual(
      [r.quantity, r.min, r.max, r.map, r.panels, r.range],
      ["dcp", -peak, peak, "blue-white-red", 294, "auto"],
    );
    // T1693: the hover names the vortex.
    const dcpHover = next<string | null>(geometry.onDidHover, "the Delta Cp hover");
    geometry.hover(0, 2);
    assert.strictEqual(await dcpHover, `Wing, strip 1, vortex 3: Delta Cp ${Number(values[2].toPrecision(5))}`);
    // T3648: the pressure on the upper side (vanilla-pressures.json, checked in
    // lsp_run.rs), with a strip that has none: grey, and the colour scale says so.
    r = await picked("cp_upper");
    assert.deepStrictEqual([r.quantity, r.panels], [null, 0]);
    const cp = JSON.parse(fs.readFileSync(fixture.replace("vanilla-strips.json", "vanilla-pressures.json"), "utf8"));
    type Sides = { pressure?: { lower: (number | string)[]; upper: (number | string)[] } };
    const surfaces = cp.cases[0].surfaces as { strips: Sides[] }[];
    const bare = surfaces[4].strips[0].pressure ?? { lower: [], upper: [] };
    bare.upper = bare.upper.map(() => "NaN");
    both.cases[0].surfaces.forEach((f: { strips: Sides[] }, i: number) =>
      f.strips.forEach((t, j) => (t.pressure = surfaces[i].strips[j].pressure)),
    );
    const uppers = surfaces.flatMap((f) => f.strips.flatMap((t) => (t.pressure?.upper ?? []).map(Number)));
    const suction = Math.max(...uppers.filter(Number.isFinite).map(Math.abs));
    const withCp = next<ColouredReport>(geometry.onDidColour, "the pressure colouring");
    geometry.colour({
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: true, result: both, error: null, stale: false },
    });
    r = await withCp;
    assert.deepStrictEqual(
      [r.quantity, r.min, r.max, r.map, r.panels, r.notes],
      [
        "cp_upper",
        -suction,
        suction,
        "blue-white-red",
        294,
        ["Run case 1: beta 0", "Grey: no pressure (volar pressures says why)"],
      ],
    );
    r = await picked("cp_lower");
    assert.deepStrictEqual([r.quantity, r.panels, r.notes], ["cp_lower", 294, ["Run case 1: beta 0"]]);
    r = await picked("cl");
    assert.deepStrictEqual([r.quantity, r.min, r.max], ["cl", -0.09183646212004226, 1.3234354070366574]);
    assert.strictEqual(r.map, c.map);
    // T1644: hovering a panel shows its surface, strip and coloured value.
    const hovered = async (surface: number, panel: number) => {
      const h = next<string | null>(geometry.onDidHover, `the hover of ${surface}/${panel}`);
      geometry.hover(surface, panel);
      return h;
    };
    assert.strictEqual(await hovered(2, 13), "H-stab, strip 3: Strip cl 0.61084");
    assert.strictEqual(await hovered(0, 95), "Wing, strip 12: Strip cl 0.27654");
    assert.strictEqual(await hovered(0, 96), null);
    // T2905: compared with another run, Change colours by the difference, on a range of its own.
    const before = structuredClone(result);
    before.cases[0].surfaces[0].strips.forEach((t: { cl: number }) => (t.cl -= 0.25));
    before.cases[0].surfaces[2].strips[2].cl += 0.5;
    const half = before.cases[0].surfaces[2].strips[2].cl - result.cases[0].surfaces[2].strips[2].cl;
    const compared = async (label: string | null, at = 1) => {
      const c2 = next<ColouredReport>(geometry.onDidColour, `compared with ${label}`);
      geometry.compare(
        label === null
          ? undefined
          : {
              uri: uri.toString(),
              case: at,
              label,
              own: null,
              answer: { schema: 1, ok: true, result: before, error: null, stale: false },
            },
      );
      return c2;
    };
    const change = async () => {
      const c2 = next<ColouredReport>(geometry.onDidColour, "the Change button");
      geometry.pressChange();
      return c2;
    };
    assert.deepStrictEqual([r.comparable, r.change], [false, false]);
    r = await compared("case 5");
    assert.deepStrictEqual(
      [r.comparable, r.change, r.min, r.map],
      [true, false, lowest, c.map],
      "nothing changes before Change is pressed",
    );
    assert.strictEqual(await hovered(2, 13), "H-stab, strip 3: Strip cl 0.61084 (-0.5 from case 5)");
    r = await change();
    assert.deepStrictEqual(
      [r.change, r.quantity, r.min, r.max, r.map, r.panels, r.range],
      [true, "cl", -half, half, "blue-white-red", 294, "auto"],
    );
    assert.deepStrictEqual([r.notes[0], r.notes[r.notes.length - 1]], ["Run case 1: beta 0", "Change from case 5"]);
    r = await ranged("-0.2 0.2");
    assert.deepStrictEqual([r.min, r.max, r.range], [-0.2, 0.2, "-0.2 0.2"]);
    r = await change();
    assert.deepStrictEqual([r.change, r.min, r.range, r.map], [false, lowest, "auto", c.map], "the run's own range");
    r = await change();
    assert.deepStrictEqual([r.change, r.range], [true, "-0.2 0.2"]);
    r = await ranged("auto");
    // T2957: a surface that the compared run doesn't have alike is grey, and named.
    before.cases[0].surfaces[4].name = "Fin";
    r = await compared("case 1 of b.avl");
    assert.deepStrictEqual([r.change, r.max, r.panels], [true, half, 294]);
    assert.deepStrictEqual(r.notes.slice(-2), ["Change from case 1 of b.avl", "Grey, other strips: V-stab"]);
    before.cases[0].surfaces[4].name = "V-stab";
    // The comparison over, or with another case's run on show: the run's own colours.
    r = await compared(null);
    assert.deepStrictEqual([r.comparable, r.change, r.min, r.map], [false, false, lowest, c.map]);
    r = await compared("case 5", 3);
    assert.strictEqual(r.comparable, false);
    r = await compared("the pinned run");
    assert.deepStrictEqual([r.change, r.max], [true, half], "Change stays pressed for the next comparison");
    r = await change();
    r = await compared(null);
    assert.strictEqual(r.change, false);
    // T1651: a click on H-stab strip 3 with vanilla's run shown scrolls the
    // results panel to that strip's row (the strip tables' fixture).
    const a = await api();
    assert.ok(a.results);
    const results = a.results;
    const tableFixture = path.join(path.dirname(fixture), "vanilla-strip-table.json");
    const drawnResults = new Promise<void>((resolve) => {
      const d = results.onDidReport((r) => {
        if (r.type === "drawn") {
          d.dispose();
          resolve();
        }
      });
    });
    // T1695: with each strip's Delta Cp too (vanilla-dcp.json), for its tables.
    const tableAnswer = JSON.parse(fs.readFileSync(tableFixture, "utf8"));
    // T1710: and its x/c, for the chart.
    tableAnswer.result.cases[0].surfaces.forEach((f: { strips: { dcp?: number[]; x_c?: number[] }[] }, i: number) =>
      f.strips.forEach((t, j) => {
        t.dcp = dcp.cases[0].surfaces[i].strips[j].dcp;
        t.x_c = t.dcp?.map((_, k, all) => (k + 0.25) / all.length);
      }),
    );
    results.show({ uri: uri.toString(), case: 1, answer: tableAnswer });
    await drawnResults;
    const scrolled = new Promise<unknown>((resolve) => {
      const d = results.onDidReport((r) => {
        if (r.type === "scrolled") {
          d.dispose();
          resolve(r);
        }
      });
    });
    const pickedStrip = next(geometry.onDidPickStrip, "the strip pick");
    geometry.click(2, 13);
    assert.deepStrictEqual(await pickedStrip, { surface: 2, strip: 2, quantity: "cl" });
    assert.deepStrictEqual(await scrolled, {
      type: "scrolled",
      title: "Strips: H-stab",
      found: true,
      unfolded: true,
      row: 2,
    });
    // T1696: with Delta Cp picked, a click scrolls to the strip's Delta Cp row.
    await picked("dcp");
    const dcpScrolled = new Promise<unknown>((resolve) => {
      const d = results.onDidReport((r) => {
        if (r.type === "scrolled") {
          d.dispose();
          resolve(r);
        }
      });
    });
    const dcpPick = next(geometry.onDidPickStrip, "the Delta Cp strip pick");
    geometry.click(0, 10);
    assert.deepStrictEqual(await dcpPick, { surface: 0, strip: 1, quantity: "dcp" });
    assert.deepStrictEqual(await dcpScrolled, {
      type: "scrolled",
      title: "Delta Cp: Wing",
      found: true,
      unfolded: true,
      row: 1,
    });
    await picked("cl");
    // T1657: a click on H-stab's row 3 in the results outlines that strip in
    // the 3D view (the selection), turning the camera to it if needed.
    const rowReport = (want: string) =>
      new Promise<unknown>((resolve) => {
        const d = results.onDidReport((r) => {
          if (r.type === "row" && r.title === want) {
            d.dispose();
            resolve(r);
          }
        });
      });
    let row = rowReport("Strips: H-stab");
    const shown = next(geometry.onDidShowStrip, "the strip shown");
    const selected = next(geometry.onDidSelect, "the strip selection", (s) => s.selection?.kind === "strip");
    results.clickRow("Strips: H-stab", 2);
    assert.deepStrictEqual(await row, {
      type: "row",
      title: "Strips: H-stab",
      row: 2,
      strip: { surface: 2, strip: 2 },
    });
    const s = await shown;
    assert.deepStrictEqual([s.surface, s.strip, s.found, typeof s.moved], [2, 2, true, "boolean"]);
    assert.deepStrictEqual((await selected).selection, { kind: "strip", index: 2, strip: 2 });
    // T1659: with the camera pointed far away, the row turns the camera
    // (eased) to the strip; a second click finds it in view.
    // T1715: only as far as ten of the model's radii from its box.
    const point = (target: readonly number[]) => {
      const viewed = next(geometry.onDidView, "the camera pointed");
      geometry.setView({ target: [...target], distance: 1, azimuth: 0, elevation: 0 });
      return viewed;
    };
    const edge = await point([500, 500, 500]);
    assert.ok(
      edge.every((x) => x > 50 && x < 500),
      String(edge),
    );
    assert.deepStrictEqual(await point([1e30, 1e30, 1e30]), edge);
    assert.deepStrictEqual(await point(edge), edge);
    let turned = next(geometry.onDidShowStrip, "the turn to the strip");
    results.clickRow("Strips: H-stab", 2);
    const t = await turned;
    assert.deepStrictEqual([t.surface, t.strip, t.found, t.moved], [2, 2, true, true]);
    assert.strictEqual(t.target.length, 3);
    assert.ok(
      t.target.every((x) => Math.abs(x) < 100),
      String(t.target),
    );
    turned = next(geometry.onDidShowStrip, "the strip in view");
    results.clickRow("Strips: H-stab", 2);
    const again = await turned;
    assert.deepStrictEqual([again.moved, again.target], [false, t.target]);
    // T1670: from far out, where the strip is in view but tiny, the row brings the camera near.
    const viewed = next(geometry.onDidView, "the camera far out");
    geometry.setView({ target: [...t.target], distance: 200, azimuth: 0.6, elevation: 0.5 });
    await viewed;
    turned = next(geometry.onDidShowStrip, "the camera near the strip");
    results.clickRow("Strips: H-stab", 2);
    const near = await turned;
    assert.strictEqual(near.moved, true);
    near.target.forEach((x, i) => assert.ok(Math.abs(x - t.target[i]) < 1e-12));
    // H-stab's strips are 0.4 long or so: a tenth of the view's height at 40 degrees.
    assert.ok(near.distance > 0.3 / 0.0728 && near.distance < 0.9 / 0.0728, String(near.distance));
    // T2873: so does a surface picked in the tree, seen whole; in view, the camera stays.
    await point(edge);
    const chosen = () => next(geometry.onDidShowSelection, "the turn to the wing");
    let part = chosen();
    geometry.select("surface/0");
    const wing = await part;
    assert.deepStrictEqual([wing.selection, wing.found, wing.moved], [{ kind: "surface", index: 0 }, true, true]);
    assert.ok(Math.abs(wing.target[1]) < 1e-9, "between the wing and its image");
    assert.ok(wing.distance > 10, String(wing.distance));
    part = chosen();
    geometry.select("surface/0/section/1");
    const stays = await part;
    assert.deepStrictEqual([stays.found, stays.moved, stays.target], [true, false, wing.target]);
    // T2881: the section's chord line is marked, on the wing and on its image; the whole wing's isn't.
    assert.deepStrictEqual([wing.lines, stays.lines], [0, 2]);
    // T3206: its leading edge has its number and airfoil.
    assert.deepStrictEqual([wing.label, stays.label], [null, "Section 1: sd7037.dat"]);
    // Out of view, the camera turns to the middle of the tip's own chord line.
    await point(edge);
    part = chosen();
    geometry.select("surface/0/section/2");
    const tip = await part;
    assert.deepStrictEqual(
      [tip.selection, tip.found, tip.moved, tip.lines],
      [{ kind: "surface", index: 0, section: 1 }, true, true, 2],
    );
    assert.strictEqual(tip.label, "Section 2: sd7037.dat");
    assert.ok(tip.target[1] > 1, String(tip.target));
    assert.ok(tip.distance < wing.distance, String(tip.distance));
    part = chosen();
    geometry.select("controls/0");
    const nothing = await part;
    assert.deepStrictEqual(
      [nothing.selection, nothing.found, nothing.moved, nothing.label],
      [null, false, false, null],
    );
    // T1695: a row of a Delta Cp table picks its strip the same way.
    row = rowReport("Delta Cp: H-stab");
    const dcpShown = next(geometry.onDidShowStrip, "the Delta Cp row's strip");
    results.clickRow("Delta Cp: H-stab", 4);
    assert.deepStrictEqual(await row, {
      type: "row",
      title: "Delta Cp: H-stab",
      row: 4,
      strip: { surface: 2, strip: 4 },
    });
    const ds = await dcpShown;
    assert.deepStrictEqual([ds.surface, ds.strip, ds.found], [2, 4, true]);
    // T1710: the mouse on the third dot of its chart outlines the third panel of that strip.
    const markedDot = next(geometry.onDidMark, "the vortex marked");
    results.hoverDot(0, 2);
    assert.deepStrictEqual(await markedDot, { at: { surface: 2, strip: 4, vortex: 2 }, lines: 4 });
    const unmarked = next(geometry.onDidMark, "no vortex marked");
    results.hoverDot(-1);
    assert.deepStrictEqual(await unmarked, { at: null, lines: 0 });
    // T2891: a dot of a shear curve outlines the strip of its station (the
    // fourth station is the third strip's); the root's outlines none.
    const stations = [0, 1, 2, 3, 4, 5, 6, 7].map((k) => ({ y: k / 28, shear: 7 - k, moment: 0, torsion: 0 }));
    const charted = new Promise<unknown>((resolve) => {
      const d = results.onDidReport((r) => {
        if (r.type === "chart" && r.title === "Shear and bending") {
          d.dispose();
          resolve(r.lines);
        }
      });
    });
    results.show({
      uri: uri.toString(),
      case: 1,
      answer: {
        ...tableAnswer,
        shear: { cases: [{ surfaces: [{ name: "H-stab", stations }] }] },
      } as typeof tableAnswer,
    });
    results.clickRow("Shear and bending", 0);
    assert.deepStrictEqual(await charted, ["H-stab"]);
    const markedStation = next(geometry.onDidMark, "the station's strip marked", (m) => m.at !== null);
    results.hoverDot(0, 3);
    assert.deepStrictEqual((await markedStation).at, { surface: 2, strip: 2 });
    const root = next(geometry.onDidMark, "nothing marked at the root", (m) => m.at === null);
    results.hoverDot(0, 0);
    assert.strictEqual((await root).lines, 0);
    // T1712: ? shows the key list; Escape then hides it and keeps the selection.
    let keyHelp = next(geometry.onDidShowKeys, "the key list from ?");
    geometry.key("?");
    assert.strictEqual((await keyHelp).shown, true);
    let selects = 0;
    const counting = geometry.onDidSelect(() => selects++);
    keyHelp = next(geometry.onDidShowKeys, "the key list hidden by Escape");
    geometry.key("Escape");
    assert.strictEqual((await keyHelp).shown, false);
    counting.dispose();
    assert.strictEqual(selects, 0, "Escape hid the list, not the selection");
    // T1688: Escape on the view clears the selection.
    const cleared = next(geometry.onDidSelect, "the selection cleared", (r) => r.selection === null);
    geometry.key("Escape");
    assert.deepStrictEqual(await cleared, { selection: null, highlighted: 0 });
    // T1689: 2 turns to the top view; 0 frames the whole model (the target
    // back where the first drawing framed it).
    let turned2 = next(geometry.onDidTurn, "the top view");
    geometry.key("2");
    let k = await turned2;
    assert.deepStrictEqual([k.view, k.azimuth, k.elevation], ["top", Math.PI, Math.PI / 2 - 1e-6]);
    turned2 = next(geometry.onDidTurn, "the framed model");
    geometry.key("0");
    k = await turned2;
    assert.strictEqual(k.view, "frame");
    assert.strictEqual(k.target.length, 3);
    assert.ok(k.distance > 0);
    // T2932: each view of the whole model frames it, as 0 does there, also
    // after an orbit; a zoomed view keeps its distance and its target.
    const press = async (key: string) => {
      const there = next(geometry.onDidTurn, `the view after ${key}`);
      geometry.key(key);
      return there;
    };
    const distances = new Set<number>();
    for (const key of ["1", "ArrowUp", "3", "4", "ArrowLeft", "2"]) {
      const at = await press(key);
      if (!key.startsWith("Arrow")) {
        const whole = await press("0");
        assert.deepStrictEqual([at.distance, at.target], [whole.distance, whole.target], key);
        distances.add(at.distance);
      }
    }
    assert.strictEqual(distances.size, 3, "front and top alike, by the span; the others their own");
    const zoomed = await press("+");
    const side = await press("3");
    assert.deepStrictEqual([side.distance, side.target], [zoomed.distance, zoomed.target]);
    await press("2");
    k = await press("0");
    const framed0 = k;
    // T1714: 40 presses of - stop 1000 times the framed distance away; 0 frames the model again.
    for (let i = 0; i < 40; i++) {
      turned2 = next(geometry.onDidTurn, "a zoom out");
      geometry.key("-");
      k = await turned2;
    }
    assert.strictEqual(k.distance, framed0.distance * 1000);
    turned2 = next(geometry.onDidTurn, "the model framed again");
    geometry.key("0");
    k = await turned2;
    assert.deepStrictEqual([k.distance, k.target], [framed0.distance, framed0.target]);
    // T1711: the ? button shows the view's keys, and hides them again.
    let help = next(geometry.onDidShowKeys, "the key list shown");
    geometry.pressKeys();
    const shownHelp = await help;
    assert.strictEqual(shownHelp.shown, true);
    assert.ok(shownHelp.text.startsWith("1, 2, 3, 4: front, top, side, iso view."), shownHelp.text);
    help = next(geometry.onDidShowKeys, "the key list hidden");
    geometry.pressKeys();
    assert.strictEqual((await help).shown, false);
    // T1705: ArrowLeft orbits 15 degrees, + zooms in by 1.25, Shift+ArrowUp raises 5 degrees.
    const framed = k;
    turned2 = next(geometry.onDidTurn, "the orbit left");
    geometry.key("ArrowLeft");
    k = await turned2;
    assert.deepStrictEqual(
      [k.view, k.azimuth, k.elevation, k.distance, k.target],
      ["left", framed.azimuth + (15 * Math.PI) / 180, framed.elevation, framed.distance, framed.target],
    );
    turned2 = next(geometry.onDidTurn, "the zoom in");
    geometry.key("+");
    k = await turned2;
    assert.deepStrictEqual([k.view, k.distance], ["in", framed.distance * 0.8]);
    turned2 = next(geometry.onDidTurn, "the small orbit up");
    geometry.key("ArrowUp", true);
    k = await turned2;
    assert.deepStrictEqual([k.view, k.elevation], ["up", Math.min(1.55, framed.elevation + (5 * Math.PI) / 180)]);
    // A row of another table, or past the last strip, picks no strip.
    row = rowReport(STRIPS_TABLE);
    results.clickRow(STRIPS_TABLE, 0);
    assert.deepStrictEqual(await row, { type: "row", title: STRIPS_TABLE, row: 0, strip: null });
    row = rowReport("Strips: V-stab");
    results.clickRow("Strips: V-stab", 5);
    assert.deepStrictEqual(await row, { type: "row", title: "Strips: V-stab", row: null, strip: null });
    // A failed run, or one of another file, colours nothing.
    let other = 0;
    const sub = geometry.onDidColour(() => other++);
    geometry.colour({
      uri: uri.toString(),
      case: 1,
      answer: { schema: 1, ok: false, result: null, error: "x", stale: false },
    });
    geometry.colour({
      uri: "file:///elsewhere.avl",
      case: 1,
      answer: { schema: 1, ok: true, result, error: null, stale: false },
    });
    await new Promise((r) => setTimeout(r, 500));
    sub.dispose();
    assert.strictEqual(other, 0);
  });
  test("T2559: a 3D view opened after a run is coloured by it", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const panels = () =>
      vscode.window.tabGroups.all
        .flatMap((g) => g.tabs)
        .filter((t) => t.input instanceof vscode.TabInputWebview && t.label.startsWith("VOLAR 3D"));
    await vscode.window.tabGroups.close(panels());
    assert.strictEqual(geometry.visible, false, "no 3D view is open");
    const runs = path.resolve(__dirname, ...Array<string>(4).fill(".."), "crates", "volar-lsp", "tests", "run");
    const result = JSON.parse(fs.readFileSync(path.join(runs, "vanilla-strips.json"), "utf8"));
    const answer = { schema: 1, ok: true, result, error: null, stale: false };
    geometry.colour({ uri: uri.toString(), case: 1, answer });
    // A later run that failed leaves the last solved one.
    geometry.colour({ uri: uri.toString(), case: 2, answer: { ...answer, ok: false, result: null, error: "no" } });
    // Another file's run is not this one's.
    geometry.colour({ uri: sample("bd.avl").toString(), case: 1, answer: { ...answer, result: {} } });
    const coloured = next<ColouredReport>(geometry.onDidColour, "the colouring", (r) => r.panels > 0);
    await vscode.commands.executeCommand("volar.showGeometry");
    const c = await coloured;
    assert.deepStrictEqual([c.quantity, c.panels, c.max], ["cl", 294, 1.3234354070366574]);
  });

  test("T2909: the Change button and its range come back with a restored panel", async () => {
    const uri = sample("vanilla.avl");
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const { tree, geometry } = await api();
    assert.ok(tree && geometry);
    await tree.refresh();
    const runs = path.resolve(__dirname, ...Array<string>(4).fill(".."), "crates", "volar-lsp", "tests", "run");
    const result = JSON.parse(fs.readFileSync(path.join(runs, "vanilla-strips.json"), "utf8"));
    const answer = { schema: 1, ok: true, result, error: null, stale: false };
    const before = structuredClone(result);
    before.cases[0].surfaces[2].strips[2].cl += 0.5;
    const compare = (on: boolean) =>
      geometry.compare(
        on
          ? { uri: uri.toString(), case: 1, label: "case 5", own: null, answer: { ...answer, result: before } }
          : undefined,
      );
    const colouredAfter = async (what: string, act: () => unknown, ok: (r: ColouredReport) => boolean) => {
      const c = next<ColouredReport>(geometry.onDidColour, what, ok);
      await act();
      return c;
    };
    await vscode.commands.executeCommand("volar.showGeometry");
    geometry.colour({ uri: uri.toString(), case: 1, answer });
    await colouredAfter(
      "the comparison",
      () => compare(true),
      (r) => r.comparable,
    );
    await colouredAfter(
      "the Change button",
      () => geometry.pressChange(),
      (r) => r.change,
    );
    await colouredAfter(
      "its range",
      () => geometry.setRange("-0.2 0.2"),
      (r) => r.range === "-0.2 0.2",
    );
    await colouredAfter(
      "the comparison over",
      () => compare(false),
      (r) => !r.comparable && r.range === "auto",
    );
    // The page loaded anew, as after a restart: its state is all it has.
    const { panel } = geometry as unknown as { panel: vscode.WebviewPanel };
    const own = await colouredAfter(
      "the restored panel",
      () => geometry.restore(panel),
      (r) => r.panels > 0,
    );
    assert.deepStrictEqual([own.comparable, own.change, own.range], [false, false, "auto"], "the run's own colours");
    const again = await colouredAfter(
      "the comparison made again",
      () => compare(true),
      (r) => r.comparable,
    );
    assert.deepStrictEqual([again.change, again.min, again.max, again.range], [true, -0.2, 0.2, "-0.2 0.2"]);
    compare(false);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });
});
