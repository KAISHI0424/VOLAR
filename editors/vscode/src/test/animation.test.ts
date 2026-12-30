// T1640, T2858: a mode's motion in the 3D view of a real VS Code: the
// Animate buttons of the results and the root locus start it, its bar plays,
// steps and turns it, and Stop puts the airplane back where it was.

import * as assert from "assert";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { COMMANDS } from "../commands/messages";
import type { RunAnswer } from "../commands/report";
import type { VolarApi } from "../extension";
import { animatedPng } from "../panels/apng";
import type { AnimatedReport, DrawnReport, GeometryPanel, PictureReport } from "../panels/geometry";
import { MODES_TABLE } from "../panels/results-tables";
import { png } from "./png";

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

/**
 * T2942: the files of a Save frames begun by `act`. A frame takes a loaded
 * machine without a graphics card up to a second, so each one drawn gives
 * the next 30 s more; a page that stops drawing still fails.
 */
function savedFrames(geometry: GeometryPanel, act: () => void): Promise<readonly vscode.Uri[]> {
  return new Promise((resolve, reject) => {
    const subs: vscode.Disposable[] = [];
    let drawn = 0;
    const end = () => {
      clearTimeout(timer);
      subs.forEach((s) => s.dispose());
    };
    const late = () => {
      end();
      reject(new Error(`timed out waiting for the frames, ${drawn} drawn`));
    };
    let timer = setTimeout(late, 30000);
    subs.push(
      geometry.onDidAnimate(() => {
        drawn += 1;
        clearTimeout(timer);
        timer = setTimeout(late, 30000);
      }),
      geometry.onDidSaveFrames((files) => {
        end();
        resolve(files);
      }),
    );
    act();
  });
}

interface Mode {
  readonly name: string;
  readonly re: number;
  readonly im: number;
}

suite("Mode animation", () => {
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  });

  const start = async () => {
    const folder = vscode.workspace.workspaceFolders?.[0];
    const ext = vscode.extensions.getExtension<VolarApi>("volar.volar");
    assert.ok(folder && ext);
    const { geometry, results, roots, tree } = await ext.activate();
    assert.ok(geometry && results && roots && tree);
    const uri = vscode.Uri.file(path.join(folder.uri.fsPath, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    await tree.refresh();
    return { geometry, results, roots, uri };
  };

  const frame = async (geometry: GeometryPanel, what: string, act: () => void, ok: (r: AnimatedReport) => boolean) => {
    const report = next(geometry.onDidAnimate, what, (r) => r !== null && ok(r));
    act();
    const r = await report;
    assert.ok(r);
    return r;
  };

  /** The view's pixels. */
  const picture = async (geometry: GeometryPanel): Promise<Buffer> => {
    assert.strictEqual(geometry.lastDrawn?.renderer, "webgl", "the tests' VS Code draws WebGL by software");
    const target = vscode.Uri.file(path.join(os.tmpdir(), `volar-mode-${process.pid}.png`));
    const saved = next<PictureReport>(geometry.onDidSavePicture, "the picture");
    geometry.savePicture(target);
    await saved;
    const { pixels } = png(Buffer.from(await vscode.workspace.fs.readFile(target)));
    await vscode.workspace.fs.delete(target);
    return pixels;
  };

  test("T1640, T2858: bd's Dutch roll plays, steps, flips, flies past and stops at rest", async () => {
    const { geometry, results, uri } = await start();
    const drawn = next<DrawnReport>(geometry.onDidDraw, "the drawing", (r) => r.uri === uri.toString());
    await vscode.commands.executeCommand("volar.showGeometry");
    await drawn;
    const table = next(results.onDidReport, "the modes", (r) => r.type === "drawn" && r.tables > 5);
    const answer = (await vscode.commands.executeCommand(COMMANDS.showModes, uri, 1)) as RunAnswer | null;
    await table;
    const { modes } = (answer?.modes as { cases: { modes: Mode[] }[] }).cases[0];
    const dutch = modes.findIndex((k) => k.name === "dutch_roll" && k.im > 0);
    assert.ok(dutch >= 0);
    const omega = modes[dutch].im;
    const rest = await picture(geometry);

    const first = await frame(
      geometry,
      "the first frame",
      () => assert.ok(results.press("animate", MODES_TABLE, dutch)),
      (r) => r.frames >= 1,
    );
    assert.strictEqual(first.title, `Run 1, mode ${dutch + 1}: Dutch roll`);
    assert.deepStrictEqual([first.case, first.mode, first.playing, first.follows], [1, dutch, true, true]);
    // A period in 2 seconds.
    assert.ok(Math.abs(first.speed - Math.PI / omega) < 1e-9, String(first.speed));
    assert.strictEqual(first.numbers[0], `f = ${(omega / (2 * Math.PI)).toFixed(4)} cycles/s`);
    const later = await frame(
      geometry,
      "a later frame",
      () => undefined,
      (r) => r.time > 0.1 && r.frames > first.frames,
    );
    assert.ok(later.angles.some((a, k) => Math.abs(a - first.angles[k]) > 1e-3));

    // Paused, back at the start, a step on, the other sign.
    const press = (button: string, ok: (r: AnimatedReport) => boolean = () => true) =>
      frame(geometry, button, () => geometry.pressPlayer(button), ok);
    await press("play", (r) => !r.playing);
    const zero = await press("restart", (r) => r.time === 0);
    const step = await press("forth", (r) => r.time > 0);
    assert.ok(Math.abs(step.time - 0.025 * first.speed) < 1e-12);
    assert.strictEqual(step.playing, false);
    const flipped = await press("flip", (r) => r.scale === -1);
    step.angles.forEach((a, k) => assert.ok(Math.abs(a + flipped.angles[k]) < 1e-12, "the attitude is level"));
    const larger = await press("larger", (r) => r.scale === -1.25);
    larger.angles.forEach((a, k) => assert.ok(Math.abs(a - 1.25 * flipped.angles[k]) < 1e-12));
    const slower = await press("slower", (r) => r.speed < first.speed);
    assert.ok(Math.abs(slower.speed - first.speed / 1.25) < 1e-12 || slower.speed === 1);

    // A camera standing still sees it fly off, towards -x, to -V t.
    const still = await press("follow", (r) => !r.follows);
    assert.strictEqual(still.time, 0);
    for (let k = 0; k < 8; k++) {
      await press("forth", (r) => r.time > 0.025 * slower.speed * (k + 0.5));
    }
    const away = await press("forth", (r) => r.position[0] < -10);
    const state = (answer?.result as { cases: { state?: unknown }[] } | undefined)?.cases[0].state;
    assert.ok(state !== undefined && away.position[0] < zero.position[0]);
    const moving = await picture(geometry);
    assert.ok(!moving.equals(rest), "the animated picture");

    const stopped = next(geometry.onDidAnimate, "the end", (r) => r === null);
    geometry.pressPlayer("stop");
    await stopped;
    const after = await picture(geometry);
    assert.ok(after.equals(rest), "the airplane is back at rest");
  });

  test("T2866: Save frames writes a period, and nothing when cancelled or stopped", async () => {
    const { geometry, results, uri } = await start();
    const table = next(results.onDidReport, "the modes", (r) => r.type === "drawn" && r.tables > 5);
    const answer = (await vscode.commands.executeCommand(COMMANDS.showModes, uri, 1)) as RunAnswer | null;
    await table;
    const { modes } = (answer?.modes as { cases: { modes: Mode[] }[] }).cases[0];
    const dutch = modes.findIndex((k) => k.name === "dutch_roll" && k.im > 0);
    const press = (button: string, ok: (r: AnimatedReport) => boolean) =>
      frame(geometry, button, () => geometry.pressPlayer(button), ok);
    await frame(
      geometry,
      "the first frame",
      () => assert.ok(results.press("animate", MODES_TABLE, dutch)),
      (r) => r.frames >= 1,
    );
    await press("play", (r) => !r.playing);
    await press("restart", (r) => r.time === 0);
    const start0 = await picture(geometry);
    const on = await press("forth", (r) => r.time > 0);

    const folder = vscode.Uri.file(path.join(os.tmpdir(), `volar-frames-${process.pid}`));
    await vscode.workspace.fs.createDirectory(folder);
    const files = async () => (await vscode.workspace.fs.readDirectory(folder)).map(([name]) => name).sort();
    const first = vscode.Uri.joinPath(folder, "roll-001.png");
    try {
      const none = next(geometry.onDidSaveFrames, "the cancelled dialog");
      geometry.saveFramesTo(null);
      geometry.pressPlayer("frames");
      assert.deepStrictEqual([await none, await files()], [[], []]);

      let last: AnimatedReport | null = null;
      const drawn = geometry.onDidAnimate((r) => (last = r));
      const saved = await savedFrames(geometry, () => {
        geometry.saveFramesTo(first);
        geometry.pressPlayer("frames");
      });
      drawn.dispose();
      const again = last as AnimatedReport | null;
      assert.strictEqual(saved.length, 41, "a period of 2 seconds, 0.05 s apart, and the animated file");
      const names = Array.from({ length: 40 }, (_, k) => `roll-${String(k + 1).padStart(3, "0")}.png`);
      assert.deepStrictEqual(await files(), [...names, "roll-animated.png"]);
      const contents = await Promise.all(saved.map(async (f) => Buffer.from(await vscode.workspace.fs.readFile(f))));
      // T2871: made of the same pictures, 20 a second (unit-test/apng.test.ts reads such a file).
      const animated = contents.pop();
      assert.ok(animated?.equals(animatedPng(contents, 20)));
      const pixels = contents.map((c) => png(c).pixels);
      assert.ok(pixels[0].equals(start0), "the first is the picture at time 0");
      pixels.slice(1).forEach((p, k) => assert.ok(!p.equals(pixels[k]), `frame ${k + 2} moved`));
      assert.deepStrictEqual(
        [again?.playing, again?.speed, again?.time],
        [false, on.speed, on.time],
        "back where it was",
      );
      await Promise.all(saved.map((f) => vscode.workspace.fs.delete(f)));

      const cut = next(geometry.onDidSaveFrames, "the stopped frames");
      const begun = next(geometry.onDidAnimate, "a frame", (r) => r !== null && r.time === 0);
      geometry.saveFramesTo(first);
      geometry.pressPlayer("frames");
      await begun;
      geometry.pressPlayer("stop");
      assert.deepStrictEqual([await cut, await files()], [[], []]);
    } finally {
      await vscode.workspace.fs.delete(folder, { recursive: true });
    }
  });

  // T3664: frames without a part of the drawing come with one warning; none are left of a drawing dropped halfway.
  test("T3664: Save frames while the graphics card refuses a part, or drops the drawing", async () => {
    const { geometry, results, uri } = await start();
    const table = next(results.onDidReport, "the modes", (r) => r.type === "drawn" && r.tables > 5);
    const answer = (await vscode.commands.executeCommand(COMMANDS.showModes, uri, 1)) as RunAnswer | null;
    await table;
    const { modes } = (answer?.modes as { cases: { modes: Mode[] }[] }).cases[0];
    const dutch = modes.findIndex((k) => k.name === "dutch_roll" && k.im > 0);
    const press = (button: string, ok: (r: AnimatedReport) => boolean) =>
      frame(geometry, button, () => geometry.pressPlayer(button), ok);
    await frame(
      geometry,
      "the first frame",
      () => assert.ok(results.press("animate", MODES_TABLE, dutch)),
      (r) => r.frames >= 1,
    );
    await press("play", (r) => !r.playing);
    await press("restart", (r) => r.time === 0);
    const on = await press("forth", (r) => r.time > 0);
    const folder = vscode.Uri.file(path.join(os.tmpdir(), `volar-part-frames-${process.pid}`));
    await vscode.workspace.fs.createDirectory(folder);
    const first = vscode.Uri.joinPath(folder, "roll-001.png");
    const told: string[] = [];
    const listening = geometry.onDidLackPicture((t) => told.push(t));
    const save = () =>
      savedFrames(geometry, () => {
        geometry.saveFramesTo(first);
        geometry.pressPlayer("frames");
      });
    try {
      const refused = next<string | null>(geometry.onDidRefuse, "the refusal");
      geometry.breakShader(true);
      const why = await refused;
      const saved = await save();
      assert.strictEqual(saved.length, 41);
      const refusal = `VOLAR: part of the drawing is missing in the frames: the graphics card refused it (${why}).`;
      assert.deepStrictEqual(told.splice(0), [refusal]);
      await Promise.all(saved.map((f) => vscode.workspace.fs.delete(f)));
      const mended = next<string | null>(geometry.onDidRefuse, "the end of the refusal");
      geometry.breakShader(false);
      assert.strictEqual(await mended, null);

      // Dropped after the first frames: nothing is left of them.
      const begun = next(geometry.onDidAnimate, "a frame", (r) => r !== null && r.time > 0 && r.time < on.time * 3);
      const none = next(geometry.onDidSaveFrames, "the frames given up");
      geometry.saveFramesTo(first);
      geometry.pressPlayer("frames");
      await begun;
      const gone: Promise<boolean> = next<boolean>(geometry.onDidLoseContext, "the loss");
      geometry.loseContext(true);
      assert.strictEqual(await gone, true);
      assert.deepStrictEqual(await none, []);
      const [dropped, ...more] = told.splice(0);
      const card = "the graphics card dropped the drawing, which returns once the card does";
      assert.match(dropped, /^VOLAR: the frames weren't saved: frame [0-9]+: /);
      assert.ok(dropped.endsWith(`: ${card}.`), dropped);
      assert.deepStrictEqual([more, await vscode.workspace.fs.readDirectory(folder)], [[], []]);
      const back: Promise<boolean> = next<boolean>(geometry.onDidLoseContext, "the return");
      geometry.loseContext(false);
      assert.strictEqual(await back, false);

      // It stands where it did, goes on, and saves every frame again.
      const step = await press("forth", (r) => r.time > 1.5 * on.time);
      assert.ok(Math.abs(step.time - 2 * on.time) < 1e-12, `${step.time}, ${on.time}`);
      assert.strictEqual((await save()).length, 41);
      assert.deepStrictEqual(told, []);
    } finally {
      listening.dispose();
      await vscode.workspace.fs.delete(folder, { recursive: true });
    }
  });

  test("T1640: a root's Animate button, and the keys", async () => {
    const { geometry, roots, uri } = await start();
    const plot = next(roots.onDidDraw, "the plot", (d) => d.roots > 0);
    await vscode.commands.executeCommand("volar.showRootLocus", uri);
    await plot;
    const marked = next(roots.onDidDraw, "the mark", (d) => d.selected === 1);
    const picked = next(roots.onDidPickMode, "the pick");
    roots.hover(2, 0, true);
    await marked;
    const { mode } = await picked;
    const shown = await frame(
      geometry,
      "the root's mode",
      () => roots.press("options/animate"),
      (r) => r.case === 2,
    );
    assert.strictEqual(shown.mode, mode);
    // The banked turn: 10 degrees of bank in the steady motion.
    assert.ok(shown.title.startsWith(`Run 2, mode ${mode + 1}: `));
    const paused = await frame(
      geometry,
      "space",
      () => geometry.key(" "),
      (r) => !r.playing,
    );
    const on = await frame(
      geometry,
      "a step",
      () => geometry.key(">"),
      (r) => r.time > paused.time,
    );
    const back = await frame(
      geometry,
      "a step back",
      () => geometry.key("<"),
      (r) => r.time < on.time,
    );
    assert.ok(Math.abs(back.time - paused.time) < 1e-9);
    const stopped = next(geometry.onDidAnimate, "the end", (r) => r === null);
    geometry.key("Escape");
    await stopped;
  });
});
