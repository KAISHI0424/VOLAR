// T3354: the time response panel in a real VS Code: the command draws `volar
// response --json`'s numbers, another control, a doublet, a gust and other
// times are worked out, and a hover, the saved files and a changed setting
// work.

import * as assert from "assert";
import { execFileSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import type { ResponseDrawn } from "../panels/response";
import { assertPictureOf, unlike } from "./png";
import { NO_APPARENT_MASS } from "../panels/results-tables";
import { removeFolder } from "./folders";
import { assertRoomy, layout } from "./layout";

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

suite("Time response panel", () => {
  let dir: string;
  setup(() => {
    const samples = path.join(path.resolve(__dirname, "../../../.."), "reference/avl-3.52/runs");
    dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-response-")));
    for (const f of fs.readdirSync(samples).filter((n) => /^bd\.|\.dat$/.test(n))) {
      fs.copyFileSync(path.join(samples, f), path.join(dir, f));
    }
  });
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });

  test("T3568: a run case without gravity is told above its response and its roots", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.response && api.roots);
    const run = path.join(dir, "bd.run");
    const parts = fs.readFileSync(run, "latin1").split("Run case  2");
    assert.strictEqual(parts.length, 2);
    // The first case has its gravity, the others lose theirs.
    fs.writeFileSync(run, `${parts[0]}Run case  2${parts[1].replace(/^ grav\.acc\..*\r?\n/gm, "")}`, "latin1");
    const uri = vscode.Uri.file(path.join(dir, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const told = (n: number) =>
      `run case ${n}: its gravity is zero, so this is not how the airplane flies; see ` +
      "https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md";
    for (const [n, want] of [
      [1, ""],
      [2, told(2)],
    ] as const) {
      const plot: Promise<ResponseDrawn> = next(
        api.response.onDidDraw,
        `case ${n}`,
        (d) => d.states.length > 0 && d.title.includes(`case ${n}:`),
      );
      assert.strictEqual(await vscode.commands.executeCommand("volar.showTimeResponse", uri, n), true);
      assert.strictEqual((await plot).note, want);
    }
    const roots = next(api.roots.onDidDraw, "the roots", (d) => d.roots > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showRootLocus", uri), true);
    assert.strictEqual((await roots).note, `${told(2)} (5 more cases too)`);
  });

  test("T3937: a run case with the inertias of no body is told above its responses, its roots and its modes", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.response && api.bode && api.roots);
    const run = path.join(dir, "bd.run");
    const text = fs.readFileSync(run, "latin1");
    const odd = text.replace(/^ Izz .*$/m, " Izz = 9 kg-m^2");
    assert.notStrictEqual(odd, text);
    fs.writeFileSync(run, odd, "latin1");
    const uri = vscode.Uri.file(path.join(dir, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const told = /^run case 1: Izz 9 is over Ixx \+ Iyy = 0\.28\d*, which no body's is: .* in other units\?$/;
    for (const [panel, command] of [
      [api.response, "volar.showTimeResponse"],
      [api.bode, "volar.showFrequencyResponse"],
    ] as const) {
      const plot = next<{ note: string; states: readonly string[]; title: string }>(
        panel.onDidDraw,
        command,
        (d) => d.states.length > 0 && d.title.includes("case 1:"),
      );
      assert.strictEqual(await vscode.commands.executeCommand(command, uri, 1), true);
      assert.match((await plot).note, told);
    }
    const roots = next(api.roots.onDidDraw, "the roots", (d) => d.roots > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showRootLocus", uri), true);
    assert.match((await roots).note, told);
  });

  test("T3760, T3884: a missing mass file and wake cores that move the neutral point are told above the responses and the roots", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.response && api.bode && api.roots);
    const samples = path.join(path.resolve(__dirname, "../../../.."), "reference/avl-3.52/runs");
    for (const f of ["vanilla.avl", "vanilla.run"]) {
      fs.copyFileSync(path.join(samples, f), path.join(dir, f));
    }
    const uri = vscode.Uri.file(path.join(dir, "vanilla.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const words = /^H-stab inside the vortex cores of Wing's wake: they move .* 8\.5 % of Cref forward \(Xnp 0\.67.*$/;
    for (const [panel, command] of [
      [api.response, "volar.showTimeResponse"],
      [api.bode, "volar.showFrequencyResponse"],
    ] as const) {
      const plot = next<{ note: string; states: readonly string[]; title: string }>(
        panel.onDidDraw,
        command,
        (d) => d.states.length > 0 && d.title.startsWith("vanilla.avl"),
      );
      assert.strictEqual(await vscode.commands.executeCommand(command, uri, 1), true);
      const [mass, cores, ...more] = (await plot).note.split("\n");
      assert.deepStrictEqual([mass, more], [NO_APPARENT_MASS, []]);
      assert.match(cores, words);
    }
    const roots = next(api.roots.onDidDraw, "the roots", (d) => d.roots > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showRootLocus", uri), true);
    const [mass, note, ...more] = (await roots).note.split("\n");
    assert.deepStrictEqual([mass, more], [NO_APPARENT_MASS, []]);
    assert.ok(note.startsWith("run case 1: "), note);
    assert.match(note.slice("run case 1: ".length), words);
    // With one it goes.
    fs.writeFileSync(path.join(dir, "vanilla.mass"), "g = 10\nrho = 0.2\n100 0.65 0 0 400 200 600\n");
    // A page that gets its size late draws the old answer once more, so the new one is waited for.
    const told = (d: { roots: number; note: string }) => d.roots > 0 && !d.note.startsWith(NO_APPARENT_MASS);
    const again = next(api.roots.onDidDraw, "the roots with a mass file", told);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showRootLocus", uri), true);
    assert.ok((await again).note.startsWith("run case 1: "));
  });

  test("T3354: bd.avl's response to a step, a doublet and a gust, a hover and the saved files", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.response && api.serverPath !== undefined);
    const panel = api.response;
    const uri = vscode.Uri.file(path.join(dir, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const drawn = (what: string, ok: (d: ResponseDrawn) => boolean) => next(panel.onDidDraw, what, ok);
    const program = path.join(path.dirname(api.serverPath), `volar${process.platform === "win32" ? ".exe" : ""}`);
    /** The program's own numbers of `states`, as the page reports them: those at rest are not drawn. */
    const volar = (n: number, args: string[], states: readonly string[]) => {
      const all = ["response", "bd.avl", "--json", "--quiet", "--degrees", `--case=${n}`, ...args];
      const { series } = JSON.parse(
        execFileSync(program, all, { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }),
      ) as { series: Record<string, number[]> };
      return Object.fromEntries(
        states.map((s) => {
          const values = series[`${s}_deg`] ?? series[s];
          return [s, series.t.map((t, k) => [t, values[k]])];
        }),
      );
    };

    const first = drawn("the plot", (d) => d.states.length > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showTimeResponse", uri, 1), true);
    const plot = await first;
    assert.deepStrictEqual(
      [plot.input, plot.step, plot.doublet, plot.time, plot.note],
      ["control:elevator", "1", "", "10", ""],
    );
    assert.match(plot.title, /^bd\.avl, case 1(: .*)?: the response to elevator$/);
    // Level flight: the elevator moves none of the lateral states.
    assert.deepStrictEqual(plot.states, ["u", "w", "q", "theta"]);
    assert.deepStrictEqual(plot.still, ["v", "p", "r", "phi", "y", "psi"]);
    assert.strictEqual(plot.points.q.length, 201);
    const step = ["--control=elevator", "--step=1", "--time=10", "--dt=0.05"];
    assert.deepStrictEqual(plot.points, volar(1, step, plot.states));

    // T3670: a narrow panel's plot has its room: the damper's settings go under it, and half of the height is its own.
    const thin = drawn("the narrow panel", (d) => d.place.width <= 400);
    await layout(0.75, 0.25);
    assertRoomy((await thin).place, ["damper", "options"]);
    const wide = drawn("the wide panel", (d) => d.place.width > 480);
    await layout(0.3, 0.7);
    assert.deepStrictEqual((await wide).place.under, []);

    // The rudder, twice as large, turned back after half a second, over four seconds.
    const typed = (box: "input" | "step" | "doublet" | "time", text: string) => {
      const told = drawn(`${box} ${text}`, (d) => d[box] === text && d.states.length > 0);
      panel.type(box, text);
      return told;
    };
    assert.deepStrictEqual((await typed("input", "control:rudder")).states, ["v", "p", "r", "phi"]);
    await typed("step", "-2");
    await typed("doublet", "0.5");
    const four = await typed("time", "4");
    const doublet = ["--control=rudder", "--step=-2", "--doublet=0.5", "--time=4", "--dt=0.02"];
    assert.deepStrictEqual(four.points, volar(1, doublet, ["v", "p", "r", "phi"]));
    const more = drawn("psi too", (d) => d.states.includes("psi"));
    panel.press("states/psi");
    const picked = await more;
    assert.deepStrictEqual(picked.points, volar(1, doublet, ["v", "p", "r", "phi", "psi"]));

    const hovered = next(panel.onDidHover, "the hover box");
    panel.hover("psi", 50);
    const [time, value] = picked.points.psi[50];
    assert.strictEqual(time, 1);
    assert.deepStrictEqual(await hovered, [`psi ${Number(value.toPrecision(5))} deg`, "at 1 s"]);

    // T3356: a box over the plot of psi zooms every plot to its times, and a double-click takes that back. A box
    // given up with Escape sets nothing: the first zoomed plots are the other's. A note keeps its time and value,
    // and being picked it takes no Escape from the box.
    const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 0.05, `${a}, not ${b}`);
    assert.deepStrictEqual(Object.keys(picked.axes).sort(), ["input", "p", "phi", "psi", "r", "v"]);
    assert.deepStrictEqual(picked.axes.psi.x, [0, 4]);
    const noted = next(panel.onDidChangeNotes, "a note");
    panel.note({ action: "put", x: 0.8, y: 0.85, text: "late" });
    const [note] = await noted;
    assert.ok(note.at?.part === "psi" && note.at.x > 2.2, JSON.stringify(note));
    const boxed = drawn("the box", (d) => d.axes.psi.x[0] > 0);
    const keys = next(panel.onDidAct, "the plot has the keys", (k) => k);
    panel.zoom([0.6, 0.1], [0.9, 0.9], true, "psi");
    panel.zoom([0.5, 0.95], [0.25, 0.05], false, "psi");
    const part = await boxed;
    await keys;
    const [low, high] = part.axes.psi.x;
    near(low, 1);
    near(high, 2);
    assert.ok(Object.values(part.axes).every(({ x }) => x[0] === low && x[1] === high));
    const during = (points: ResponseDrawn["points"]) =>
      Object.fromEntries(Object.entries(points).map(([s, all]) => [s, all.filter(([t]) => t >= low && t <= high)]));
    const { psi, ...rest } = part.points;
    const { psi: whole, ...others } = during(picked.points);
    assert.deepStrictEqual(rest, others);
    const [bottom, top] = part.axes.psi.y;
    assert.deepStrictEqual(
      psi,
      whole.filter(([, v]) => v >= bottom && v <= top),
    );
    assert.strictEqual(part.notes, 0);
    const undone = drawn("the whole plots", (d) => d.axes.psi.x[0] === 0);
    panel.zoom();
    const entire = await undone;
    assert.deepStrictEqual([entire.points, entire.axes, entire.notes], [picked.points, picked.axes, 1]);
    const cleared = next(panel.onDidChangeNotes, "no note");
    panel.note({ action: "click", note: 0 });
    panel.note({ action: "key", key: "Delete" });
    assert.deepStrictEqual(await cleared, []);

    // The saved files: a picture of what is drawn, and every state's numbers.
    const save = async (name: string) => {
      const saved = next(panel.onDidSave, name);
      panel.savePlot(vscode.Uri.file(path.join(dir, name)));
      await saved;
      return fs.readFileSync(path.join(dir, name));
    };
    const svg = (await save("bd.svg")).toString("utf8");
    assert.ok(svg.includes(": the response to rudder</text>"));
    assert.strictEqual([...svg.matchAll(/<path class="response /g)].length, 6);
    const saved = await save("bd.png");
    assertPictureOf(saved, svg);
    // T2870: which is what the panel shows, pixel by pixel.
    const shown = next(panel.onDidPicture, "the plot on show");
    panel.askShown();
    assert.strictEqual(unlike(saved, await shown), 0);
    const tabled = next(panel.onDidSaveCsv, "the table");
    panel.saveTable(vscode.Uri.file(path.join(dir, "bd.csv")));
    await tabled;
    const table = fs.readFileSync(path.join(dir, "bd.csv"), "utf8").split("\r\n");
    assert.match(table[0], /^t,u,w,q_deg,theta_deg,.*,psi_deg$/);
    assert.strictEqual(Number(table[51].split(",").pop()), value);

    // A gust has no doublet, whatever the box had, and moves every state of the banked case 3.
    await typed("input", "gust:v");
    const banked = drawn("case 3", (d) => d.title.startsWith("bd.avl, case 3") && d.states.length > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showTimeResponse", uri, 3), true);
    const all = await banked;
    assert.deepStrictEqual([all.states.length, all.still, all.input], [8, [], "gust:v"]);
    const gust = ["--gust=v", "--step=-2", "--time=4", "--dt=0.02"];
    assert.deepStrictEqual(all.points, volar(3, gust, all.states));

    // T3357: a yaw damper at work beside it, a rudder where the model has one.
    assert.deepStrictEqual(all.damper, { control: "rudder", state: "r", gain: "", washout: "", servo: "" });
    assert.deepStrictEqual([all.damped, all.moved], ["", []]);
    /** The program's numbers with the damper and without it, by state, and the damper's own. */
    const both = (n: number, args: string[], damper: string[], states: readonly string[]) => {
      const [with_, plain] = [volar(n, [...args, ...damper], [...states, "damper"]), volar(n, args, states)];
      return {
        points: Object.fromEntries(states.map((s) => [s, with_[s].map(([t, v], k) => [t, v, plain[s][k][1]])])),
        moved: with_.damper.map(([, v]) => v),
      };
    };
    const damped = (gain: string, washout: string) =>
      drawn(`gain ${gain}, washout ${washout}`, (d) => {
        return d.damper.gain === gain && d.damper.washout === washout && d.damped !== "" && d.states.length > 0;
      });
    const told = damped("-0.5", "");
    panel.type("damper-gain", " -0.5 ");
    const yaw = await told;
    assert.deepStrictEqual(
      { points: yaw.points, moved: yaw.moved },
      both(3, gust, ["--damper=rudder:r=-0.5"], all.states),
    );
    assert.match(yaw.damped, /^rudder by minus -0\.5 times r: at most [\d.]+ degrees, at [\d.]+ s; the thin lines/);
    const filtered = damped("-0.5", "2");
    panel.type("damper-washout", "2");
    const slow = await filtered;
    const washed = ["--damper=rudder:r=-0.5", "--washout=2"];
    assert.deepStrictEqual({ points: slow.points, moved: slow.moved }, both(3, gust, washed, all.states));
    // T3365: a rudder that lags behind.
    const late = drawn("servo 0.5", (d) => d.damper.servo === "0.5" && d.damped !== "" && d.states.length > 0);
    panel.type("damper-servo", "0.5");
    const lagged = await late;
    assert.deepStrictEqual(
      { points: lagged.points, moved: lagged.moved },
      both(3, gust, [...washed, "--servo=0.5"], all.states),
    );
    assert.notDeepStrictEqual(lagged.moved, slow.moved);
    assert.match(lagged.damped, /^rudder by minus -0\.5 times r, washout 2 s, servo 0\.5 s: at most /);
    const unlagged = drawn("no servo", (d) => d.damper.servo === "" && d.damped === slow.damped && d.states.length > 0);
    panel.type("damper-servo", "");
    assert.deepStrictEqual((await unlagged).moved, slow.moved);
    const over = next(panel.onDidHover, "the hover box");
    panel.hover("r", 50);
    const at = slow.points.r[50].map((v) => Number(v.toPrecision(5)));
    assert.deepStrictEqual(await over, [`r ${at[1]} deg/s`, `without the damper ${at[2]} deg/s`, "at 1 s"]);
    const pictured = (await save("damped.svg")).toString("utf8");
    assert.ok(pictured.includes(">rudder (damper)</text>") && pictured.includes(`>${slow.damped}</text>`));
    const withIt = next(panel.onDidSaveCsv, "the table with the damper");
    panel.saveTable(vscode.Uri.file(path.join(dir, "damped.csv")));
    await withIt;
    const rows = fs.readFileSync(path.join(dir, "damped.csv"), "utf8").split("\r\n");
    assert.match(rows[0], /,psi_deg,damper$/);
    assert.strictEqual(Number(rows[51].split(",").pop()), slow.moved[50]);
    // Another gust has the same damper; one that the program refuses is said beside the plain plot.
    const below = drawn("the gust from below", (d) => d.input === "gust:w" && d.damped !== "" && d.states.length > 0);
    panel.type("input", "gust:w");
    const up = await below;
    const other = ["--gust=w", "--step=-2", "--time=4", "--dt=0.02"];
    assert.deepStrictEqual({ points: up.points, moved: up.moved }, both(3, other, washed, up.states));
    await typed("input", "gust:v");
    const bad = drawn("why the damper is refused", (d) => d.damper.gain === "much" && d.damped !== "");
    panel.type("damper-gain", "much");
    const wrong = await bad;
    assert.match(wrong.damped, /"much" is not a finite number/);
    assert.deepStrictEqual([wrong.points, wrong.moved, wrong.note], [all.points, [], ""]);
    // An emptied gain leaves the plain response.
    const none = drawn("no damper", (d) => d.damper.gain === "" && d.damped === "" && d.states.length > 0);
    panel.type("damper-gain", "");
    assert.deepStrictEqual((await none).points, all.points);

    // A changed setting of the runs is enough to work it out again.
    const config = vscode.workspace.getConfiguration("volar");
    const global = vscode.ConfigurationTarget.Global;
    try {
      const forced = drawn("with the trailing legs' forces", (d) => d.title.includes("trailing legs"));
      await config.update("forceOptions", ["trailing-legs"], global);
      assert.deepStrictEqual((await forced).points, volar(3, [...gust, "--trailing-legs"], all.states));
      const back = drawn("without them", (d) => d.title === all.title && d.states.length > 0);
      await config.update("forceOptions", undefined, global);
      assert.deepStrictEqual((await back).points, all.points);
    } finally {
      await config.update("forceOptions", undefined, global);
    }

    // What the program refuses is said, and nothing drawn; emptied boxes have their first numbers.
    const refused = drawn("why it is refused", (d) => d.note !== "");
    panel.type("time", "soon");
    const no = await refused;
    assert.match(no.note, /'soon' for '--time <END>'/);
    assert.deepStrictEqual([no.states, no.points], [[], {}]);
    const again = drawn("ten seconds", (d) => d.time === "10" && d.states.length > 0);
    panel.type("time", "");
    assert.strictEqual((await again).points.u[200][0], 10);
  });
});
