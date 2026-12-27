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
import { assertPictureOf } from "./png";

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
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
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
    assertPictureOf(await save("bd.png"), svg);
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
