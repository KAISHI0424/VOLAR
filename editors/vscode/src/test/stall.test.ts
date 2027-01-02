// T3009: the stall curve panel in a real VS Code: the command draws `volar
// stall --json`'s points, the angles box solves others, the limits, a hover,
// a note and the saved file work, and a model without polars says how to add
// them.

import * as assert from "assert";
import { execFileSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import type { StallDrawn } from "../panels/stall";
import { assertPictureOf, unlike } from "./png";
import { removeFolder } from "./folders";
import { assertRoomy, layout } from "./layout";
import { codeActions } from "./code-actions";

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

suite("Stall curve panel", () => {
  let dir: string;
  setup(() => {
    const root = path.resolve(__dirname, "../../../..");
    const [polars, samples] = [path.join(root, "tests/data/polars"), path.join(root, "reference/avl-3.52/runs")];
    dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-stall-")));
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

  test("T3009: test.avl's curve, other angles, limits, a hover and the saved file", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.stall && api.serverPath !== undefined);
    const panel = api.stall;
    const uri = vscode.Uri.file(path.join(dir, "test.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const drawn = (what: string, ok: (d: StallDrawn) => boolean) => next(panel.onDidDraw, what, ok);
    const answer = (alphas: string, ...more: string[]) => {
      const program = path.join(
        path.dirname(api.serverPath ?? ""),
        `volar${process.platform === "win32" ? ".exe" : ""}`,
      );
      const args = ["stall", "test.avl", "--json", "--quiet", `--alpha=${alphas}`, ...more];
      return JSON.parse(
        execFileSync(program, args, { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }),
      ) as {
        points: { alpha: number; CL: number; sink?: number }[];
        best_glide: { "CL/CD": number; alpha: number; speed: number; sink: number };
        least_sink: {
          alpha: number;
          speed: number;
          sink: number;
          refined?: { alpha: number; speed: number; sink: number };
        };
      };
    };
    /** The program's own points at `alphas`: alpha and CL. */
    const volar = (alphas: string, ...more: string[]) => answer(alphas, ...more).points.map((p) => [p.alpha, p.CL]);

    const first = drawn("the plot", (d) => d.states.length > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showStallCurve", uri), true);
    const plot = await first;
    assert.deepStrictEqual([plot.alphas, plot.title], ["0:20:21", "test.avl, case 1, with test.polars"]);
    assert.deepStrictEqual([plot.states[0][0], plot.errors], [0, []]);
    // T3439: a narrow panel says both in fewer words.
    assert.match(plot.peak, /^(largest )?CL 1\.\d+ at 1\d(\.\d+)? deg$/);
    assert.match(plot.onset, /^stall (starts )?at 10\.\d+ deg(, strip \d+ \(Wing, y -?\d\.\d+\))?$/);
    assert.match(plot.note, /^largest CL 1\.\d+ at alpha 1\d\.\d+ deg$/m);
    assert.doesNotMatch(plot.note, /force options/);

    // T3207: the runs' force options leave the curve as it is, and a line says so.
    // T3337: a changed setting is enough for it, and for the section polars, with which the case is trimmed.
    const config = vscode.workspace.getConfiguration("volar");
    const global = vscode.ConfigurationTarget.Global;
    try {
      const without = drawn("the line on the force options", (d) => d.note.includes("force options"));
      await config.update("forceOptions", ["trailing-legs"], global);
      const same = await without;
      assert.match(same.note, /^Drawn without the runs' force options \(trailing-legs\): /m);
      assert.deepStrictEqual(same.states, plot.states);
      const none = drawn("no such line", (d) => !d.note.includes("force options"));
      await config.update("forceOptions", undefined, global);
      await none;
      const other = (d: StallDrawn) => d.states.length > 0 && d.states[0][1] !== plot.states[0][1];
      const trimmed = drawn("the curve of the case trimmed with the polars", other);
      await config.update("sectionPolars", true, global);
      assert.deepStrictEqual((await trimmed).states, volar("0:20:21", "--trim-with-polars"));
      const first = drawn("the first curve", (d) => d.states.length > 0 && !other(d));
      await config.update("sectionPolars", undefined, global);
      assert.deepStrictEqual((await first).states, plot.states);
    } finally {
      await config.update("forceOptions", undefined, global);
      await config.update("sectionPolars", undefined, global);
    }

    // Other angles, solved again: up past stall and back down.
    const back = drawn("other angles", (d) => d.alphas === "0:12:4, 8:0:3" && d.states.length > 0);
    panel.type("angles", "0:12:4, 8:0:3");
    const both = await back;
    assert.deepStrictEqual(both.states, volar("0:12:4,8:0:3"));
    assert.strictEqual(both.states.length, 7);

    // T3670: a narrow panel's plot has its room: the limits go under it, and half of the height is its own.
    const thin = drawn("the narrow panel", (d) => d.place.width <= 400);
    await layout(0.75, 0.25);
    assertRoomy((await thin).place, ["limits", "options"]);
    const wide = drawn("the wide panel", (d) => d.place.width > 480);
    await layout(0.3, 0.7);
    assert.deepStrictEqual((await wide).place.under, []);

    const hovered = next(panel.onDidHover, "the hover box");
    panel.hover(0);
    assert.deepStrictEqual((await hovered)?.slice(0, 1), ["alpha 0 deg"]);

    const cut = drawn("the limits", (d) => d.limits.x === "-1 5 1");
    panel.type("x", "-1 5 1");
    assert.deepStrictEqual((await cut).states.map((s) => s[0]).sort(), [0, 0, 4, 4]);
    // A box dragged sets both; a double-click shows it all again.
    const boxed = drawn("the box", (d) => d.limits.y !== "auto");
    panel.zoom([0.1, 0.9], [0.6, 0.2]);
    assert.match((await boxed).limits.y, /^-?[\d.]+ [\d.]+ [\d.]+$/);
    const whole = drawn("the whole plot", (d) => d.limits.x === "auto" && d.limits.y === "auto");
    panel.zoom();
    assert.strictEqual((await whole).states.length, 7);

    const noted = next(panel.onDidChangeNotes, "the note");
    panel.note({ action: "put", x: 0.5, y: 0.6, text: "comes back later" });
    assert.strictEqual((await noted)[0].text, "comes back later");
    const save = async (name: string) => {
      const saved = next(panel.onDidSave, name);
      panel.savePlot(vscode.Uri.file(path.join(dir, name)));
      await saved;
      return fs.readFileSync(path.join(dir, name));
    };
    const svg = (await save("test.svg")).toString("utf8");
    assert.ok(svg.includes(">test.avl, case 1, with test.polars</text>") && svg.includes(">comes back later</text>"));
    assert.strictEqual((svg.match(/<circle class="state/g) ?? []).length, 7);
    const saved = await save("test.png");
    assertPictureOf(saved, svg);
    // T2870: which is what the panel shows, pixel by pixel.
    const shown = next(panel.onDidPicture, "the plot on show");
    panel.askShown();
    assert.strictEqual(unlike(saved, await shown), 0);

    // T3060: the pitching moment under it, from the numbers on show.
    const pitching = drawn("the pitching moment", (d) => d.roll === "Cm");
    panel.type("lower", "Cm");
    const { rolls: moments, choices: offered } = await pitching;
    assert.deepStrictEqual(offered, ["", "Clp", "p'b/2V right", "CD", "CL/CD", "sink", "sink(speed)", "Cm"]);
    assert.ok(moments.length === 7 && moments[3][1] < moments[0][1], String(moments));

    // T3727: the glide under it, solved with `--induced-drag`, and the drag
    // from the same numbers.
    const gliding = drawn("the glide", (d) => d.roll === "CL/CD" && d.rolls.length > 0);
    panel.type("lower", "CL/CD");
    const { rolls: glides, states: lifts } = await gliding;
    assert.deepStrictEqual([lifts, glides.length], [both.states, 7]);
    const dragging = drawn("the drag", (d) => d.roll === "CD" && d.rolls.length > 0);
    panel.type("lower", "CD");
    const { rolls: drags } = await dragging;
    for (const [k, [, CD]] of drags.entries()) {
      assert.ok(CD > 0 && Math.abs(lifts[k][1] / CD - glides[k][1]) < 1e-9 * Math.abs(glides[k][1]) + 1e-12);
    }

    // T3980: the drag of a fuselage in both, as typed, kept for the glide, then none.
    const fuselage = drawn("the drag with another", (d) => d.otherDrag === "0.02" && d.rolls[0]?.[1] !== drags[0][1]);
    panel.type("otherDrag", "0.02");
    for (const [k, [, CD]] of (await fuselage).rolls.entries()) {
      assert.ok(Math.abs(CD - drags[k][1] - 0.02) < 1e-15, `${CD}`);
    }
    const slower = drawn("the glide with it", (d) => d.roll === "CL/CD" && d.rolls.length > 0);
    panel.type("lower", "CL/CD");
    for (const [k, [, glide]] of (await slower).rolls.entries()) {
      assert.ok(Math.abs(lifts[k][1] / (drags[k][1] + 0.02) - glide) < 1e-9 * Math.abs(glide) + 1e-12);
    }
    // T3982: with more the best glide is between the angles, with its speed and sink rate.
    const slowest = drawn("the best glide's label", (d) => d.otherDrag === "0.05" && d.glide !== "");
    panel.type("otherDrag", "0.05");
    const { glide: flownAs, place } = await slowest;
    const farthest = answer("0:12:4,8:0:3", "--induced-drag", "--other-drag=0.05").best_glide;
    const four = (x: number, n = 4) => Number(x.toPrecision(n));
    const name = `best glide ${four(farthest["CL/CD"])} at ${farthest.alpha} deg`;
    const full = `${name}: speed ${four(farthest.speed)}, sinks at ${four(farthest.sink, 3)}`;
    assert.strictEqual(farthest.alpha, 4);
    assert.ok(
      flownAs === full || (place.width < 640 && full.includes(flownAs)),
      `${flownAs}, ${place.width} pixels wide`,
    );
    // T3987: and the sink rate at each angle, which only `--speed-polar` solves.
    const sinking = drawn("the sink rate", (d) => d.roll === "sink" && d.rolls.length > 0);
    panel.type("lower", "sink");
    const polar = answer("0:12:4,8:0:3", "--induced-drag", "--other-drag=0.05", "--speed-polar");
    const { rolls: sinkRates, glide: longest, place: room } = await sinking;
    assert.deepStrictEqual(
      sinkRates,
      polar.points.map((p) => [p.alpha, p.sink]),
    );
    const { alpha, sink, speed } = polar.least_sink;
    const least = `least sink rate ${four(sink)} at ${alpha} deg: speed ${four(speed)}`;
    assert.ok(longest === least || (room.width < 640 && longest !== "" && least.includes(longest)), longest);
    // T3991: the ring goes to the one between the angles, where there is one.
    const nearer = drawn("the least sink rate between the angles", (d) => d.refine && d.rolls.length > 0);
    panel.type("refine", "on");
    const { glide: finest, place: space } = await nearer;
    const finerSink = answer("0:12:4,8:0:3", "--induced-drag", "--other-drag=0.05", "--refine").least_sink.refined;
    assert.ok(finerSink !== undefined && finerSink.alpha !== alpha && finerSink.sink < sink);
    const label = `least sink rate ${four(finerSink.sink)} at ${four(finerSink.alpha)} deg: speed ${four(finerSink.speed)}`;
    assert.ok(finest === label || (space.width < 640 && finest !== "" && label.includes(finest)), finest);
    const without = drawn("the angles given alone", (d) => !d.refine && d.rolls.length > 0);
    panel.type("refine", "");
    await without;
    // T3990: and over the speed, from the same answer; a box dragged over it leaves the angles alone.
    const overSpeed = drawn("the speed polar", (d) => d.roll === "sink(speed)" && d.rolls.length > 0);
    panel.type("lower", "sink(speed)");
    const ofSpeeds = await overSpeed;
    assert.deepStrictEqual(ofSpeeds.rolls, sinkRates);
    assert.match(ofSpeeds.glide, /^(least sink rate )?\S+ at 8 deg/);
    const lowPart = drawn("the box over the speed polar", (d) => d.limits.roll !== "auto");
    panel.zoom([0.1, 0.9], [0.6, 0.1], false, "sink(speed)");
    const { limits: ofBox, states: everyAngle } = await lowPart;
    assert.deepStrictEqual([ofBox.x, ofBox.y, everyAngle], ["auto", "auto", ofSpeeds.states]);
    const wholePolar = drawn("the whole speed polar", (d) => d.limits.roll === "auto");
    panel.zoom(undefined, undefined, false, "sink(speed)");
    await wholePolar;
    const gliding2 = drawn("the glide once more", (d) => d.roll === "CL/CD" && d.rolls.length > 0);
    panel.type("lower", "CL/CD");
    await gliding2;
    // T3997: a line per deflection says each one's best glide too, with that drag, and its least sink rate.
    const settings = drawn("the glide at each deflection", (d) => d.flaps.length === 2 && d.otherDrag === "0.05");
    panel.type("deflections", "0,10");
    panel.type("turned", "flap");
    const { note: compared, flapTexts: named } = await settings;
    // T3998: a line for each below as well.
    assert.deepStrictEqual(named, ["0°", "10°", "0°", "10°"]);
    for (const deg of [0, 10]) {
      const own = answer("0:12:4,8:0:3", "--induced-drag", "--other-drag=0.05", `--control=flap=${deg}`);
      const [farther, longer] = [own.best_glide, own.least_sink];
      const [ratio, sinks] = [farther["CL/CD"].toFixed(2), Number(longer.sink.toPrecision(6))];
      const told = compared.split("\n").filter((line) => line.startsWith(`flap ${deg} deg: `));
      const has = (words: string) => told.filter((line) => line.includes(words)).length;
      assert.strictEqual(has(`best glide CL/CD ${ratio} at alpha ${farther.alpha.toFixed(4)} deg`), 1, compared);
      assert.strictEqual(has(`it stays up longest at speed`), 1, compared);
      assert.strictEqual(has(`sinking at ${sinks} at alpha ${longer.alpha.toFixed(4)} deg`), 1, compared);
    }
    // T4000: and the sink rate of each, from a question of its own, with the speed polar from the same answer.
    const bySink = drawn("the sink rate at each deflection", (d) => d.roll === "sink" && d.flapTexts.length === 4);
    panel.type("lower", "sink");
    assert.deepStrictEqual((await bySink).flapTexts, ["0°", "10°", "0°", "10°"]);
    const bySpeed = drawn("the speed polars", (d) => d.roll === "sink(speed)" && d.flaps.length === 2);
    panel.type("lower", "sink(speed)");
    assert.deepStrictEqual((await bySpeed).flapTexts, ["0°", "10°", "0°", "10°"]);
    const glidesAgain = drawn("the glide at each again", (d) => d.roll === "CL/CD" && d.flapTexts.length === 4);
    panel.type("lower", "CL/CD");
    await glidesAgain;
    const unturned = drawn("no deflections again", (d) => d.turned === "" && d.flaps.length === 0);
    panel.type("turned", "");
    await unturned;
    const noDrag = drawn("a drag that is no number", (d) => d.otherDrag === "much");
    panel.type("otherDrag", "much");
    assert.match((await noDrag).note, /^The other drag must be a number of zero or more, or CDo /);
    const ownDrag = drawn("the glide without it", (d) => d.otherDrag === "" && d.rolls.length > 0);
    panel.type("otherDrag", "");
    assert.deepStrictEqual((await ownDrag).rolls, glides);

    // T3020: the damping under it, solved with `--damping`, then a control's
    // roll from the same numbers, and the lift alone again.
    const damped = drawn("the damping", (d) => d.roll === "Clp" && d.rolls.length > 0);
    panel.type("lower", "Clp");
    const { rolls, states: lift, choices, alphas: same } = await damped;
    assert.deepStrictEqual([same, lift, choices.slice(0, 2)], ["0:12:4, 8:0:3", both.states, ["", "Clp"]]);
    assert.ok(choices.includes("Cl_d(aileron)"));
    assert.strictEqual(rolls.length, 7);
    assert.ok(rolls[0][1] < -0.4 && rolls[2][1] > rolls[0][1], String(rolls));
    const aileron = drawn("the aileron", (d) => d.roll === "Cl_d(aileron)");
    panel.type("lower", "Cl_d(aileron)");
    const rolled = await aileron;
    assert.ok(rolled.rolls.length === 7 && rolled.rolls[0][1] > 0.005, String(rolled.rolls));
    const lower = drawn("the lower limits", (d) => d.rolls.length < 7);
    panel.type("roll", "0.007 0.02 0.001");
    assert.ok((await lower).rolls.every(([, v]) => v >= 0.007));
    // T3367: a box over the lower plot sets its own limits and the angles of both, not the lift's.
    const over = drawn("the box over the lower plot", (d) => d.limits.x !== "auto");
    panel.zoom([0.1, 0.9], [0.6, 0.1], false, "Cl_d(aileron)");
    // From 0.1 and 0.9 of 0.007 to 0.02, and 0.1 and 0.6 of 0 to 12 degrees, on round numbers.
    const { limits: zoomed, errors: none } = await over;
    assert.deepStrictEqual([zoomed, none], [{ x: "1 8 1", y: "auto", roll: "0.008 0.02 0.002" }, []]);
    const unzoomed = drawn("both plots whole", (d) => d.limits.x === "auto" && d.limits.roll === "auto");
    panel.zoom(undefined, undefined, false, "Cl_d(aileron)");
    assert.strictEqual((await unzoomed).rolls.length, 7);
    // T4002: and a line for each deflection, whose request asks for the damping too.
    const turnedRoll = drawn("the aileron's roll at each deflection", (d) => d.flapTexts.length === 6);
    panel.type("turned", "flap");
    const { flapTexts: bothPlots, roll: below } = await turnedRoll;
    assert.deepStrictEqual([bothPlots, below], [["0°", "10°", "20°", "0°", "10°", "20°"], "Cl_d(aileron)"]);
    const unturnedRoll = drawn("the aileron's roll alone", (d) => d.turned === "" && d.flaps.length === 0);
    panel.type("turned", "");
    await unturnedRoll;
    // T3401: the roll that a dropped wing settles at, solved with `--autorotation`: none below
    // stall, which the program's words say, and one at 10 degrees with the polars carried on: the
    // roll takes strips past their ends (T3828).
    const calm = drawn("the rolls that die out", (d) => d.note.includes("a dropped wing's roll dies out"));
    panel.type("angles", "0,4");
    panel.type("lower", "p'b/2V right");
    assert.deepStrictEqual([(await calm).roll, (await calm).rolls], ["", []]);
    const spun = drawn("the dropped wing's roll", (d) => d.rolling !== "" && d.extendPolars && d.alphas === "0,10");
    panel.type("extend", "on");
    panel.type("angles", "0,10");
    const { rolls: settled, froms, rolling } = await spun;
    assert.match(rolling, /^(keeps rolling|rolls) from 10 deg$/);
    assert.ok(settled.length === 1 && settled[0][0] === 10 && settled[0][1] > 0.1, String(settled));
    // T3404: the rate it is driven from is under it.
    assert.ok(froms.length === 1 && froms[0][0] === 10 && froms[0][1] < settled[0][1], String(froms));
    // T4002: each deflection's own, in the words above the plot too.
    const spunEach = drawn(
      "the dropped wing's roll at each deflection",
      (d) => d.turned === "flap" && d.flaps.length > 0,
    );
    panel.type("turned", "flap");
    const { note: eachRolls } = await spunEach;
    for (const deg of [0, 10, 20]) {
      assert.match(eachRolls, new RegExp(`^(warning: )?flap ${deg} deg: (a dropped wing|no steady roll found)`, "m"));
    }
    const spunOne = drawn("the dropped wing's roll alone", (d) => d.turned === "" && d.flaps.length === 0);
    panel.type("turned", "");
    await spunOne;
    const unrolled = (d: StallDrawn) => d.alphas === "0:12:4, 8:0:3" && !d.extendPolars && d.states.length === 7;
    const undamped = drawn("the angles before", unrolled);
    panel.type("lower", "");
    panel.type("extend", "");
    panel.type("angles", "0:12:4, 8:0:3");
    await undamped;
    const alone = drawn("the lift alone", (d) => d.roll === "");
    panel.type("lower", "");
    assert.deepStrictEqual([(await alone).rolls, (await alone).rolling], [[], ""]);

    // T3451: a second curve with the elevator holding the moment, its deflections under it.
    assert.deepStrictEqual(both.holders, ["", "flap", "aileron", "elevator", "rudder"]);
    assert.deepStrictEqual([both.cmZero, both.trimmed, both.held], ["", [], ""]);
    const holding = drawn("the curve in trim", (d) => d.trimmed.length > 0);
    panel.type("held", "elevator");
    const trim = await holding;
    assert.deepStrictEqual([trim.cmZero, trim.states], ["elevator", both.states]);
    const held = volar("0:12:4,8:0:3", "--cm-zero=elevator");
    assert.deepStrictEqual(
      trim.trimmed.map(([alpha, cl]) => [alpha, cl]),
      held,
    );
    assert.match(trim.held, /^held: (largest )?CL 1\.\d+ at \d+ deg$/);
    assert.match(trim.note, /^elevator holding Cm at 0: largest CL 1\.\d+ at alpha .* held by elevator .*deg$/m);
    const deflections = drawn("its deflections", (d) => d.roll === "trim(elevator)");
    panel.type("lower", "trim(elevator)");
    assert.deepStrictEqual(
      (await deflections).rolls,
      trim.trimmed.map(([alpha, , deg]) => [alpha, deg]),
    );
    // T3481: its stops, as lines in that plot and in the program's words; one alone is none.
    assert.deepStrictEqual([trim.stops, trim.stopLines, trim.within], [["", ""], 0, ""]);
    const alone1 = drawn("one stop typed", (d) => d.stops[0] === "4" && d.trimmed.length > 0);
    panel.type("least", " 4 ");
    const one = await alone1;
    assert.deepStrictEqual([one.stops, one.stopLines, one.note], [["4", ""], 0, trim.note]);
    const both2 = drawn("both stops", (d) => d.stopLines === 2);
    panel.type("most", "20");
    const kept = await both2;
    assert.deepStrictEqual([kept.stops, kept.trimmed], [["4", "20"], trim.trimmed]);
    assert.match(
      kept.note,
      /elevator stays within its stops at 4 and 20 deg .*; the largest CL that it holds there is/,
    );
    const inside = trim.trimmed.filter(([, , deg]) => deg >= 4 && deg <= 20);
    const best = inside.reduce((a, b) => (b[1] > a[1] ? b : a));
    assert.ok(inside.length < trim.trimmed.length);
    // A panel too low for the label has the ring alone.
    assert.strictEqual(kept.rings, trim.rings + 1);
    assert.ok(kept.within === "" || kept.within.endsWith(`at ${best[0]} deg`), kept.within);
    // T3493: with the box the largest lift within them has its dot, under it too.
    const finer = drawn("the lift within the stops between the angles", (d) => d.refine && d.fines > 0);
    panel.type("refine", "on");
    const closest = await finer;
    assert.deepStrictEqual([closest.fines, closest.rings, closest.trimmed], [4, kept.rings, trim.trimmed]);
    const reach =
      /the largest CL that elevator holds within its stops is ([\d.]+) at [\d.]+ deg, held by elevator ([\d.]+)/;
    const [, cl, deg] = reach.exec(closest.note) ?? [];
    assert.ok(Number(cl) > best[1] && Math.abs(Number(deg) - 4) < 0.03, closest.note);
    const unrefined = drawn("the states' own", (d) => !d.refine && d.fines === 0 && d.trimmed.length > 0);
    panel.type("refine", "");
    await unrefined;
    const refusal = drawn("stops that are none", (d) => d.stops[1] === "up");
    panel.type("most", "up");
    const bad = await refusal;
    assert.match(bad.note, /^elevator holding Cm at 0: --cm-zero elevator=4:up: the stops must be MIN:MAX/m);
    assert.deepStrictEqual([bad.trimmed, bad.states], [[], both.states]);
    const again = drawn("both stops again", (d) => d.stopLines === 2 && d.trimmed.length > 0);
    panel.type("most", "20");
    await again;
    // A page restored after a reload tells the panel of it: the next curve has it again.
    panel["shown"] = undefined;
    panel["cmZero"] = "";
    panel["stops"] = ["", ""];
    const limited = drawn("the page's own word", (d) => d.limits.x === "0 12 4");
    panel.type("x", "0 12 4");
    await limited;
    const restored = drawn("both curves again", (d) => d.trimmed.length > 0);
    await panel.resolve();
    assert.deepStrictEqual([(await restored).trimmed, (await restored).stops], [trim.trimmed, ["4", "20"]]);
    // T3456: a forward center of gravity takes a part of that lift, and an empty box is the run case's.
    const forward = drawn("the forward place", (d) => d.cg === "0.2");
    panel.type("cg", " 0.2 ");
    const fore = await forward;
    assert.deepStrictEqual(
      fore.trimmed.map(([alpha, cl]) => [alpha, cl]),
      volar("0:12:4,8:0:3", "--cm-zero=elevator", "--cg=0.2"),
    );
    const most = (d: StallDrawn) => Math.max(...d.trimmed.map(([, cl]) => cl));
    assert.ok(most(fore) < most(trim) - 0.05, `${most(fore)} ${most(trim)}`);
    const wrong = drawn("the refusal of a place", (d) => d.cg === "aft");
    panel.type("cg", "aft");
    assert.strictEqual((await wrong).note, 'The center of gravity\'s x must be a number, not "aft".');
    const own = drawn("the run case's place", (d) => d.cg === "" && d.trimmed.length > 0);
    panel.type("cg", "");
    assert.deepStrictEqual((await own).trimmed, trim.trimmed);
    const nothing = drawn("one curve again", (d) => d.trimmed.length === 0 && d.cmZero === "");
    panel.type("x", "auto");
    panel.type("held", "");
    const { roll: under, note: words, stops } = await nothing;
    assert.deepStrictEqual([under, words.includes("holding Cm"), stops], ["", false, ["", ""]]);

    // T3058: a control's deflections, a line for each with its angle at the end.
    assert.deepStrictEqual([both.turned, both.deflections, both.flaps, both.flapTexts], ["", "", [], []]);
    const bent = drawn("a line per deflection", (d) => d.flaps.length === 3);
    panel.type("turned", "flap");
    const flaps = await bent;
    assert.deepStrictEqual([flaps.turned, flaps.deflections, flaps.states], ["flap", "0,10,20", both.states]);
    assert.deepStrictEqual(flaps.flapTexts, ["0°", "10°", "20°"]);
    for (const { deg, states } of flaps.flaps) {
      assert.deepStrictEqual(states, volar("0:12:4,8:0:3", `--control=flap=${deg}`));
    }
    assert.match(flaps.note, /^flap 10 deg: largest CL 1\.\d+ at alpha /m);
    // T3769: without a flap table the flapped strips stall as the section as drawn does: told once, with the page on it.
    const untold = flaps.note.split("\n").filter((line) => line.includes("no flap table for flap: "));
    const flapPage = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/stall.md#without-a-flap-table";
    assert.deepStrictEqual([untold.length, untold[0].endsWith(flapPage), flaps.links], [1, true, [flapPage]]);
    assert.deepStrictEqual([both.note.includes("flap table"), both.links], [false, []]);
    const single = drawn("one deflection", (d) => d.deflections === "5" && d.flaps.length === 1);
    panel.type("deflections", " 5 ");
    const five = await single;
    assert.deepStrictEqual(five.flaps, [{ deg: 5, states: volar("0:12:4,8:0:3", "--control=flap=5") }]);
    const wrongly = drawn("deflections that are none", (d) => d.deflections === "5,x");
    panel.type("deflections", "5,x");
    const { flaps: refusedFlaps, note: why, states: asBefore } = await wrongly;
    assert.deepStrictEqual([refusedFlaps, asBefore], [[], both.states]);
    assert.match(why, /^flap 5,x deg: must be NAME=DEG or NAME=LIST: "x" is neither/m);
    // A page restored after a reload tells the panel of them: the next curve has them again.
    const two = drawn("two deflections", (d) => d.flaps.length === 2);
    panel.type("deflections", "0, 10");
    await two;
    [panel["shown"], panel["turned"], panel["deflections"]] = [undefined, "", ""];
    const toldFlaps = drawn("the page's word of the flap", (d) => d.limits.x === "0 12 4");
    panel.type("x", "0 12 4");
    await toldFlaps;
    const againFlaps = drawn("both lines again", (d) => d.flaps.length === 2);
    await panel.resolve();
    assert.deepStrictEqual((await againFlaps).deflections, "0, 10");
    const noFlaps = drawn("no deflections", (d) => d.turned === "" && d.flaps.length === 0);
    panel.type("x", "auto");
    panel.type("turned", "");
    assert.deepStrictEqual((await noFlaps).states, both.states);

    // T3466: the polars carried on past their ends, the part of the curve there dashed.
    const deep = drawn("the polars carried on", (d) => d.extendPolars && d.alphas === "0:28:8" && d.states.length > 0);
    // T4021: with angles past the polars' ends the program names the option, and a button ticks it.
    const unheld = drawn("angles past the polars' ends", (d) => d.alphas === "0:28:8" && d.states.length > 0);
    panel.type("angles", "0:28:8");
    const unsolved = await unheld;
    // T4039: and the line before it names these angles and the first one's strip.
    assert.match(unsolved.note, /^no solution at alpha \d.*: .*strip \d+ \(/m);
    assert.match(unsolved.note, /^\d of 8 states did not solve; for angles past a polar's end see https:/m);
    assert.deepStrictEqual([both.offersCarrying, unsolved.extendPolars, unsolved.offersCarrying], [false, false, true]);
    panel.carryOn();
    const far = await deep;
    assert.ok(far.states.length > unsolved.states.length);
    assert.deepStrictEqual(far.states, volar("0:28:8", "--extend-polars"));
    assert.deepStrictEqual([far.madeUp, far.note.includes("the polars are made up")], [true, true]);
    assert.strictEqual(far.offersCarrying, false);
    const ended = drawn("the polars as they are", (d) => !d.extendPolars && d.alphas === "0:12:4, 8:0:3");
    panel.type("extend", "");
    panel.type("angles", "0:12:4, 8:0:3");
    const { states: before, madeUp } = await ended;
    assert.deepStrictEqual([before, madeUp], [both.states, false]);

    // T3489: the largest lift between the angles, a dot in its ring; the states stay.
    const upTo16 = volar("0:16:5,8:0:3");
    const closer = drawn("the largest lift between the angles", (d) => d.refine && d.fines > 0);
    panel.type("angles", "0:16:5, 8:0:3");
    panel.type("refine", "on");
    const fine = await closer;
    assert.deepStrictEqual([fine.states, fine.fines, fine.rings], [upTo16, 1, 1]);
    const said = /in steps of 0\.05 deg from .* deg the largest CL is ([\d.]+) at ([\d.]+) deg/.exec(fine.note);
    assert.ok(said !== null, fine.note);
    assert.ok(Number(said[1]) > Math.max(...upTo16.map(([, cl]) => cl)), fine.note);
    assert.ok(fine.peak.endsWith(`at ${Number(Number(said[2]).toPrecision(4))} deg`), `${fine.peak} ${fine.note}`);
    // A page restored after a reload keeps it.
    panel["shown"] = undefined;
    panel["refine"] = false;
    const told = drawn("the page's word of it", (d) => d.limits.x === "0 16 4");
    panel.type("x", "0 16 4");
    await told;
    const kept2 = drawn("the dot again", (d) => d.fines === 1);
    await panel.resolve();
    assert.strictEqual((await kept2).refine, true);
    const coarse = drawn("the states' own largest", (d) => !d.refine && d.fines === 0 && d.states.length === 7);
    panel.type("x", "auto");
    panel.type("refine", "");
    panel.type("angles", "0:12:4, 8:0:3");
    assert.deepStrictEqual((await coarse).states, both.states);

    // T3751: the angle that carries a lift, on both curves, in both themes, and why none does.
    assert.deepStrictEqual([both.atCl, both.marks, both.carried], ["", 0, []]);
    const mark = drawn("the lift asked for", (d) => d.atCl === "1" && d.marks === 1);
    panel.type("atCl", " 1 ");
    const lifted = await mark;
    assert.deepStrictEqual(lifted.states, both.states);
    const where = /^CL 1\.0000 at alpha ([\d.]+) deg: CDvis [\d.]+, Cm -?[\d.]+, no strip stalled$/m.exec(lifted.note);
    assert.ok(where !== null, lifted.note);
    const angleWords = `CL 1 at ${Number(Number(where[1]).toPrecision(4))} deg`;
    assert.ok(lifted.carried.length === 1 && lifted.carried[0].startsWith(angleWords), lifted.carried.join());
    const twice = drawn("on the curve in trim too", (d) => d.trimmed.length > 0 && d.marks === 2);
    panel.type("held", "elevator");
    const inTrim = await twice;
    assert.match(inTrim.carried.join("; "), /^CL 1 at .*; held: CL 1 at /);
    assert.match(inTrim.note, /^elevator holding Cm at 0: CL 1\.0000 at alpha .*held by elevator/m);
    const light = drawn("the light theme", (d) => d.marks === 2);
    await vscode.workspace.getConfiguration("workbench").update("colorTheme", "Default Light Modern", global);
    panel.type("x", "0 12 4");
    assert.deepStrictEqual((await light).carried, inTrim.carried);
    await vscode.workspace.getConfiguration("workbench").update("colorTheme", undefined, global);
    // A page restored after a reload keeps it.
    panel["shown"] = undefined;
    panel["atCl"] = "";
    const toldLift = drawn("the page's word of the lift", (d) => d.limits.x === "auto" && d.atCl === "1");
    panel.type("x", "auto");
    await toldLift;
    const marked = drawn("both marks again", (d) => d.marks === 2);
    await panel.resolve();
    assert.strictEqual((await marked).atCl, "1");
    const onlyOne = drawn("one curve", (d) => d.trimmed.length === 0 && d.marks === 1);
    panel.type("held", "");
    await onlyOne;
    const heavy = drawn("a lift that no angle has", (d) => d.atCl === "9" && d.states.length > 0);
    panel.type("atCl", "9");
    const never = await heavy;
    assert.deepStrictEqual([never.marks, never.carried, never.states], [0, [], both.states]);
    assert.match(never.note, /^CL 9\.0000: no angle given carries it, the largest CL is /m);
    // T3757: several, one of them beyond the wing, have a dot each and one label.
    const more = drawn("two lifts of three", (d) => d.atCl === "0.9, 1,9" && d.states.length > 0);
    panel.type("atCl", "0.9, 1,9");
    const severalLifts = await more;
    assert.deepStrictEqual([severalLifts.marks, severalLifts.states], [2, both.states]);
    assert.match(severalLifts.carried.join(";"), /^(CL 0\.9, 1 at )?[\d.]+, [\d.]+ deg$/);
    assert.match(severalLifts.note, /^CL 0\.9000 at alpha .*\nCL 1\.0000 at alpha .*\nCL 9\.0000: no angle given /m);
    // T3813: speeds beside them, one below the stall speed, also after a reload.
    const speeds = "0.48, 0.45, 0.2";
    const flown = drawn("two speeds of three", (d) => d.atSpeed === speeds && d.marks === 4);
    panel.type("atSpeed", speeds);
    const level = await flown;
    assert.deepStrictEqual([level.atCl, level.states], ["0.9, 1,9", both.states]);
    assert.match(
      level.note,
      /^at speed 0\.48: CL 0\.8858 at alpha .*\nat speed 0\.45: CL 1\.0078 at alpha .*\nat speed 0\.2: CL 5\.1020: no angle given /m,
    );
    assert.ok(level.carried.length === 2, level.carried.join());
    const kept3 = drawn("the speeds again", (d) => d.atSpeed === speeds && d.marks === 4);
    await panel.resolve();
    await kept3;
    const slow = drawn("a speed of zero", (d) => d.atSpeed === "0");
    panel.type("atSpeed", "0");
    assert.match((await slow).note, /0: a speed must be above zero/);
    const word = drawn("a speed that is no number", (d) => d.atSpeed === "fast");
    panel.type("atSpeed", "fast");
    assert.strictEqual((await word).note, 'The speed must be a number, not "fast".');
    const still = drawn("no speed", (d) => d.atSpeed === "" && d.marks === 2);
    panel.type("atSpeed", "");
    await still;
    const misspelt = drawn("a list with a word in it", (d) => d.atCl === "1, much");
    panel.type("atCl", "1, much");
    assert.match((await misspelt).note, /"much" is neither a finite number nor a range/);
    const typo = drawn("a lift that is no number", (d) => d.atCl === "much");
    panel.type("atCl", "much");
    assert.strictEqual((await typo).note, 'The lift coefficient must be a number, not "much".');
    const unasked = drawn("no lift asked for", (d) => d.atCl === "" && d.states.length > 0);
    panel.type("atCl", "");
    assert.strictEqual((await unasked).marks, 0);

    // What the program refuses is said, with the angles left to correct.
    const refused = drawn("the refusal", (d) => d.alphas === "0:x:5");
    panel.type("angles", "0:x:5");
    const no = await refused;
    assert.deepStrictEqual([no.states, no.note], [[], 'must be FROM:TO:COUNT: "x" is not a finite number']);
    // An empty box is the angles it starts with.
    const start = drawn("the first angles", (d) => d.alphas === "0:20:21" && d.states.length > 0);
    panel.type("angles", "");
    assert.deepStrictEqual((await start).states, plot.states);

    // T3337: a setting that it has no use for, and a closed panel, ask for nothing.
    let asked = 0;
    const solve = panel["solve"];
    panel["solve"] = (...args) => {
      asked++;
      return solve.apply(panel, args);
    };
    try {
      await config.update("levels", "B,I", global);
      assert.strictEqual(asked, 0);
      const again = drawn("the curve again", (d) => d.states.length > 0);
      await config.update("sectionPolars", true, global);
      await again;
      assert.strictEqual(asked, 1);
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      assert.strictEqual(panel.visible, false);
      await config.update("sectionPolars", undefined, global);
      assert.strictEqual(asked, 1);
    } finally {
      panel["solve"] = solve;
      await config.update("levels", undefined, global);
      await config.update("sectionPolars", undefined, global);
    }
  });

  // T4008: with polars at two Reynolds numbers and a weight.
  test("T4008: each angle's polars at the speed that the airplane glides at", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.stall && api.serverPath !== undefined);
    const panel = api.stall;
    const recipes = path.resolve(__dirname, "../../../../tests/data/recipes");
    for (const [from, to] of [
      ["glider.run", "test.run"],
      ["glider.polars", "test.polars"],
      ["glider.csv", "glider.csv"],
    ]) {
      fs.copyFileSync(path.join(recipes, from), path.join(dir, to));
    }
    const program = path.join(path.dirname(api.serverPath), `volar${process.platform === "win32" ? ".exe" : ""}`);
    const states = (...more: string[]) => {
      const args = ["stall", "test.avl", "--json", "--quiet", "--alpha=0:8:3", ...more];
      const { points } = JSON.parse(
        execFileSync(program, args, { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }),
      ) as { points: { alpha: number; CL: number; own_speed?: number }[] };
      return { speeds: points.map((p) => p.own_speed), drawn: points.map((p) => [p.alpha, p.CL]) };
    };
    const drawn = (what: string, ok: (d: StallDrawn) => boolean) => next(panel.onDidDraw, what, ok);
    const uri = vscode.Uri.file(path.join(dir, "test.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const first = drawn("the plot", (d) => d.states.length > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showStallCurve", uri), true);
    assert.strictEqual((await first).ownSpeed, false);
    const three = drawn("three angles", (d) => d.states.length === 3);
    panel.type("angles", "0:8:3");
    const plain = await three;
    assert.deepStrictEqual(plain.states, states().drawn);

    const own = drawn("each at its own speed", (d) => d.ownSpeed && d.states.length === 3);
    panel.type("ownSpeed", "on");
    const glided = await own;
    const want = states("--own-speed");
    assert.deepStrictEqual(glided.states, want.drawn);
    assert.notDeepStrictEqual(glided.states, plain.states);
    assert.match(glided.note, /^polars read at each state's own speed, from /m);
    const hovered = next(panel.onDidHover, "the hover box");
    panel.hover(1);
    const speed = Number(Number(want.speeds[1]).toPrecision(5));
    assert.ok((await hovered)?.includes(`polars at speed ${speed}`), `${speed}`);

    // A page restored after a reload keeps it, and so does the curve in trim.
    panel["shown"] = undefined;
    panel["ownSpeed"] = false;
    const told = drawn("the page's word of it", (d) => d.limits.x === "0 8 4");
    panel.type("x", "0 8 4");
    await told;
    const trimmed = drawn("the curve in trim", (d) => d.ownSpeed && d.trimmed.length === 3);
    panel.type("held", "elevator");
    assert.deepStrictEqual(
      (await trimmed).trimmed.map(([alpha, CL]) => [alpha, CL]),
      states("--own-speed", "--cm-zero=elevator").drawn,
    );
    const back = drawn("the run case's speed", (d) => !d.ownSpeed && d.trimmed.length === 0 && d.states.length === 3);
    panel.type("held", "");
    panel.type("ownSpeed", "");
    assert.deepStrictEqual((await back).states, plain.states);

    // T4010: with the glide drawn the program names the option, and a button ticks it.
    assert.strictEqual(plain.offersSpeeds || glided.offersSpeeds, false);
    const offered = drawn("the glide with the warning", (d) => d.roll === "CL/CD" && d.rolls.length === 3);
    panel.type("lower", "CL/CD");
    const warned = await offered;
    assert.match(warned.note, /^warning: the polars are read at the run case's velocity 30, .*: --own-speed reads /m);
    assert.deepStrictEqual([warned.ownSpeed, warned.offersSpeeds], [false, true]);
    const taken = drawn("the button's answer", (d) => d.ownSpeed && d.rolls.length === 3);
    panel.takeSpeeds();
    const now = await taken;
    assert.deepStrictEqual([now.offersSpeeds, now.states], [false, want.drawn]);
    assert.doesNotMatch(now.note, /--own-speed/);
    const away = drawn("the run case's speed again", (d) => !d.ownSpeed && d.offersSpeeds);
    panel.type("ownSpeed", "");
    await away;
    const lift = drawn("the lift only", (d) => d.roll === "" && d.states.length === 3 && !d.offersSpeeds);
    panel.type("lower", "");
    panel.type("x", "auto");
    panel.type("angles", "0:8:3");
    await lift;

    // Without a weight the program says what it needs.
    const run = path.join(dir, "test.run");
    fs.writeFileSync(run, fs.readFileSync(run, "utf8").replace(" mass      =   80.0000 ", " mass      =   0.00000 "));
    const refused = drawn("the refusal", (d) => d.ownSpeed && d.states.length === 0);
    panel.type("ownSpeed", "on");
    assert.match((await refused).note, /^--own-speed: /m);
  });

  // T3066: every refused line of the side file is marked at once, as volar
  // check says it; the marks follow the model's own editor.
  test("T3066: a section polars file is checked as it is typed", async () => {
    const side = await vscode.workspace.openTextDocument(path.join(dir, "test.polars"));
    assert.strictEqual(side.languageId, "avl-polars");
    const editor = await vscode.window.showTextDocument(side);
    const marks = async (want: [number, string][]) => {
      const got = () =>
        vscode.languages.getDiagnostics(side.uri).map((d): [number, string] => [d.range.start.line, d.message]);
      const end = Date.now() + 20000;
      while (JSON.stringify(got()) !== JSON.stringify(want) && Date.now() < end) {
        await new Promise((r) => setTimeout(r, 100));
      }
      assert.deepStrictEqual(got(), want);
    };
    // Under the comment and the four sections' lines.
    assert.strictEqual(side.lineCount, 6);
    await editor.edit((e) => e.insert(new vscode.Position(5, 0), "Nose, 1, stall.csv\nV-stab, 9, stall.csv\n"));
    await marks([
      [5, "no surface is named Nose"],
      [6, "section 9 is not a number from 1 to 2"],
    ]);
    // The model's surface renamed in its own editor, not saved.
    const model = await vscode.workspace.openTextDocument(path.join(dir, "test.avl"));
    const named = [...Array(model.lineCount).keys()].filter((k) => model.lineAt(k).text.trim() === "V-stab");
    assert.strictEqual(named.length, 1);
    const renamed = new vscode.WorkspaceEdit();
    renamed.replace(model.uri, model.lineAt(named[0]).range, "Nose");
    await vscode.workspace.applyEdit(renamed);
    await marks([[6, "no surface is named V-stab; did you mean `H-stab`?"]]);
    await vscode.window.showTextDocument(model);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
    await vscode.window.showTextDocument(side);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
  });

  test("T3063: completion fills in a section polars file's line", async () => {
    await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    const side = await vscode.workspace.openTextDocument(path.join(dir, "test.polars"));
    const editor = await vscode.window.showTextDocument(side);
    const offered = async (at: vscode.Position) => {
      const end = Date.now() + 20000;
      for (;;) {
        const got = await vscode.commands.executeCommand<vscode.CompletionList>(
          "vscode.executeCompletionItemProvider",
          side.uri,
          at,
        );
        // VS Code's own word completion answers too, without a detail.
        const items = got.items.filter((i) => i.detail !== undefined);
        if (items.length > 0 || Date.now() > end) {
          return items.map((i) => (typeof i.label === "string" ? i.label : i.label.label));
        }
        await new Promise((r) => setTimeout(r, 100));
      }
    };
    const type = (text: string) => editor.edit((e) => e.insert(new vscode.Position(5, 0), text));
    assert.strictEqual(side.lineCount, 6);
    // The wing's and the stabilizer's sections have their lines.
    assert.deepStrictEqual(await offered(new vscode.Position(5, 0)), ["V-stab", "flap", "swept"]);
    await type("V-stab, ");
    assert.deepStrictEqual(await offered(new vscode.Position(5, 8)), ["1", "2"]);
    await editor.edit((e) => e.insert(new vscode.Position(5, 8), "1, st"));
    assert.deepStrictEqual(await offered(new vscode.Position(5, 13)), ["stall.csv"]);
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
  });

  test("T3070, T3071: a section polars file's quick fixes, outline and definitions", async () => {
    await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    const side = await vscode.workspace.openTextDocument(path.join(dir, "test.polars"));
    const editor = await vscode.window.showTextDocument(side);
    // Until `ask` has an answer that `ok` takes.
    const until = async <T>(ask: () => Thenable<T>, ok: (got: T) => boolean): Promise<T> => {
      const end = Date.now() + 20000;
      for (;;) {
        const got = await ask();
        if (ok(got) || Date.now() > end) {
          return got;
        }
        await new Promise((r) => setTimeout(r, 100));
      }
    };
    assert.strictEqual(side.lineCount, 6);
    const wrong = "V-stb, 1, stall.csv\nflap elevator, 10 = stall.csv; 0 = stall.csv\n";
    await editor.edit((e) => e.insert(new vscode.Position(5, 0), wrong));
    for (const [line, title, fixed] of [
      [5, "Change to `V-stab`", "V-stab, 1, stall.csv"],
      [6, "Put the deflections in order", "flap elevator, 0 = stall.csv; 10 = stall.csv"],
    ] as const) {
      const actions = await until(
        () => codeActions(side.uri, side.lineAt(line).range),
        (got) => got.some((a) => a.title === title),
      );
      const fix = actions.find((a) => a.title === title);
      assert.ok(fix?.edit, `${title}: ${actions.map((a) => a.title).join(", ")}`);
      assert.ok(await vscode.workspace.applyEdit(fix.edit));
      assert.strictEqual(side.lineAt(line).text, fixed);
    }
    const none = await until(
      () => Promise.resolve(vscode.languages.getDiagnostics(side.uri)),
      (got) => got.length === 0,
    );
    assert.deepStrictEqual(none, []);
    const outline = await until(
      () =>
        vscode.commands.executeCommand<vscode.DocumentSymbol[] | undefined>(
          "vscode.executeDocumentSymbolProvider",
          side.uri,
        ),
      (got) => got?.length === 4,
    );
    assert.deepStrictEqual(
      outline?.map((s) => [s.name, s.detail, s.children.map((c) => `${c.name}: ${c.detail}`)]),
      [
        ["Wing", "", ["Section 1: stall.csv", "Section 2: stall.csv"]],
        ["H-stab", "", ["Section 1: stall.csv", "Section 2: stall.csv"]],
        ["V-stab", "", ["Section 1: stall.csv"]],
        ["elevator", "flap table at 0, 10 deg", []],
      ],
    );
    const model = fs.readFileSync(path.join(dir, "test.avl"), "utf8").split(/\r?\n/);
    const places = await vscode.commands.executeCommand<vscode.Location[]>(
      "vscode.executeDefinitionProvider",
      side.uri,
      new vscode.Position(5, 2),
    );
    assert.deepStrictEqual(
      places.map((p) => [p.uri.fsPath, p.range.start.line]),
      [[vscode.Uri.file(path.join(dir, "test.avl")).fsPath, model.findIndex((l) => l.trim() === "V-stab")]],
    );
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
  });

  test("T3009: a model without polars says how to add them", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.stall);
    fs.rmSync(path.join(dir, "test.polars"));
    const uri = vscode.Uri.file(path.join(dir, "test.avl"));
    const said = next(api.stall.onDidDraw, "the words", (d) => d.note !== "");
    assert.strictEqual(await vscode.commands.executeCommand("volar.showStallCurve", uri, 1), false);
    const { note, states, title, start, links } = await said;
    assert.deepStrictEqual([states, title], [[], "test.avl, case 1"]);
    assert.match(note, /^The stall curve needs the airfoils' polars\. Write test\.polars beside test\.avl, /);
    // T3550: the page that tells how, a link in the message.
    const page = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/polars.md";
    assert.deepStrictEqual([links, note.includes(page)], [[page], true]);

    // T3059: its button starts the file, once.
    assert.strictEqual(start, "New polars file");
    // As VS Code writes the path: on Windows with a small drive letter.
    const side = vscode.Uri.file(path.join(dir, "test.polars")).fsPath;
    const opened = next(
      vscode.window.onDidChangeActiveTextEditor,
      "the editor",
      (e) => e?.document.uri.fsPath === side,
    );
    api.stall.startPolars();
    await opened;
    const text = fs.readFileSync(side, "utf8");
    assert.match(text, /^# Section polars of test\.avl, a line per section: SURFACE, SECTION, POLAR$/m);
    assert.deepStrictEqual(text.match(/^# Wing, .*$/gm), ["# Wing, 1, sd7037.csv", "# Wing, 2, sd7037.csv"]);
    fs.writeFileSync(side, "Wing, 1, stall.csv\nWing, 2, stall.csv\n");
    const again = await vscode.commands.executeCommand<vscode.Uri>("volar.newPolarsFile", uri);
    assert.strictEqual(again.fsPath, side);
    assert.strictEqual(fs.readFileSync(side, "utf8"), "Wing, 1, stall.csv\nWing, 2, stall.csv\n");
    // Filled in, the curve is there and the button is gone.
    const drawn = next(api.stall.onDidDraw, "the curve", (d) => d.states.length > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showStallCurve", uri, 1), true);
    assert.deepStrictEqual([(await drawn).start, (await drawn).note.includes("needs")], ["", false]);
  });
});
