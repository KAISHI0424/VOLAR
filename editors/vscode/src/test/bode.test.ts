// T3350: the frequency response panel in a real VS Code: the command draws
// `volar bode --json`'s numbers, another control, a gust and other frequencies
// are worked out, states come and go, and a hover, the saved files and a
// changed setting work.

import * as assert from "assert";
import { execFileSync } from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import type { VolarApi } from "../extension";
import type { BodeDrawn } from "../panels/bode";
import { assertPictureOf, unlike } from "./png";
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

suite("Frequency response panel", () => {
  let dir: string;
  setup(() => {
    const samples = path.join(path.resolve(__dirname, "../../../.."), "reference/avl-3.52/runs");
    dir = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "volar-bode-")));
    for (const f of fs.readdirSync(samples).filter((n) => /^bd\.|\.dat$/.test(n))) {
      fs.copyFileSync(path.join(samples, f), path.join(dir, f));
    }
  });
  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await removeFolder(dir);
  });

  test("T3350, T3351: bd.avl's response to a control and a gust, its states, a hover and the saved files", async () => {
    const api = await vscode.extensions.getExtension<VolarApi>("volar.volar")?.activate();
    assert.ok(api?.bode && api.serverPath !== undefined);
    const panel = api.bode;
    const uri = vscode.Uri.file(path.join(dir, "bd.avl"));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
    const drawn = (what: string, ok: (d: BodeDrawn) => boolean) => next(panel.onDidDraw, what, ok);
    const program = path.join(path.dirname(api.serverPath), `volar${process.platform === "win32" ? ".exe" : ""}`);
    /** The program's own numbers of `states`, as the page reports them. */
    const volar = (n: number, args: string[], states: readonly string[]) => {
      const all = ["bode", "bd.avl", "--json", "--quiet", "--degrees", `--case=${n}`, ...args];
      const { series } = JSON.parse(
        execFileSync(program, all, { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }),
      ) as { series: Record<string, number[]> };
      return Object.fromEntries(
        states.map((s) => {
          const key = `${s}_deg_gain` in series ? `${s}_deg` : s;
          return [s, series.frequency.map((f, k) => [f, series[`${key}_gain`][k], series[`${key}_phase`][k]])];
        }),
      );
    };

    const first = drawn("the plot", (d) => d.states.length > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showFrequencyResponse", uri, 1), true);
    const plot = await first;
    assert.deepStrictEqual([plot.input, plot.frequency, plot.note], ["control:elevator", "0.01:100:201", ""]);
    assert.match(plot.title, /^bd\.avl, case 1(: .*)?: the response to elevator$/);
    assert.deepStrictEqual(plot.inputs.slice(-3), ["gust:u", "gust:v", "gust:w"]);
    assert.ok(plot.inputs.includes("control:rudder") && plot.inputs.includes("control:elevator"));

    // T3670: a narrow panel's plot has its room: the damper's settings go under it, and half of the height is its own.
    const thin = drawn("the narrow panel", (d) => d.place.width <= 400);
    await layout(0.75, 0.25);
    assertRoomy((await thin).place, ["loop", "options"]);
    const wide = drawn("the wide panel", (d) => d.place.width > 480);
    await layout(0.3, 0.7);
    assert.deepStrictEqual((await wide).place.under, []);
    // Level flight: the elevator moves none of the lateral states.
    assert.deepStrictEqual(plot.states, ["u", "w", "q", "theta"]);
    assert.deepStrictEqual(plot.still, ["v", "p", "r", "phi", "y", "psi"]);
    const elevator = ["--control=elevator", "--frequency=0.01:100:201"];
    assert.deepStrictEqual(plot.points, volar(1, elevator, plot.states));

    // T3356: a box over the gains zooms both plots to its frequencies; the phases then fit theirs. Another response
    // begins with the whole plots.
    assert.deepStrictEqual(plot.axes.gain.x, [-2, 2]);
    const boxed = drawn("the box", (d) => d.axes.gain.x[0] > -2);
    panel.zoom([0.25, 0.1], [0.5, 0.6], false, "gain");
    const part = await boxed;
    const [slow, fast] = part.axes.gain.x;
    assert.ok(Math.abs(slow + 1) < 0.05 && Math.abs(fast) < 0.05, `${slow} ${fast}`);
    assert.deepStrictEqual(part.axes.phase.x, [slow, fast]);
    const range = part.axes.phase.y;
    for (const [state, all] of Object.entries(plot.points)) {
      const held = all.filter(([f]) => Math.log10(f) >= slow && Math.log10(f) <= fast);
      assert.ok(held.length > 40 && held.every(([, , p]) => p >= range[0] && p <= range[1]));
      assert.deepStrictEqual(part.points[state], held);
    }

    // Another control begins with its own states; one of them goes and comes back.
    const other = drawn("the rudder's", (d) => d.input === "control:rudder" && d.states.length > 0);
    panel.type("input", "control:rudder");
    const rudder = await other;
    assert.deepStrictEqual(rudder.states, ["v", "p", "r", "phi"]);
    assert.deepStrictEqual(rudder.axes.gain.x, [-2, 2]);
    const few = drawn("fewer frequencies", (d) => d.frequency === "0.5:8:3, 20" && d.states.length > 0);
    panel.type("frequency", "0.5:8:3, 20");
    const four = await few;
    const args = ["--control=rudder", "--frequency=0.5:8:3,20"];
    assert.deepStrictEqual(four.points, volar(1, args, ["v", "p", "r", "phi"]));
    const without = drawn("no p", (d) => !d.states.includes("p"));
    panel.press("states/p");
    assert.deepStrictEqual((await without).states, ["v", "r", "phi"]);
    const with_ = drawn("psi too", (d) => d.states.includes("psi"));
    panel.press("states/psi");
    const picked = await with_;
    assert.deepStrictEqual(Object.keys(picked.points), ["v", "r", "phi", "psi"]);
    assert.deepStrictEqual(picked.points, volar(1, args, ["v", "r", "phi", "psi"]));

    // A hover has the program's numbers.
    const hovered = next(panel.onDidHover, "the hover box");
    panel.hover("psi", 2);
    const [frequency, gain, phase] = picked.points.psi[2];
    const lines = await hovered;
    assert.match(lines?.[0] ?? "", /^psi to rudder at 8 rad\/s \(1\.2732 cycles\/s\)$/);
    assert.strictEqual(frequency, 8);
    assert.ok(lines?.[1].startsWith(`gain ${Number(gain.toPrecision(5))} (`), lines?.[1]);
    assert.strictEqual(lines?.[2], `phase ${Number(phase.toPrecision(5))} degrees`);

    // The saved files: a picture of what is drawn, and every state's numbers.
    const save = async (name: string) => {
      const saved = next(panel.onDidSave, name);
      panel.savePlot(vscode.Uri.file(path.join(dir, name)));
      await saved;
      return fs.readFileSync(path.join(dir, name));
    };
    const svg = (await save("bd.svg")).toString("utf8");
    assert.ok(svg.includes(": the response to rudder</text>"));
    assert.strictEqual([...svg.matchAll(/<path class="bode /g)].length, 8);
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
    assert.match(table[0], /^frequency,u_gain,u_phase,.*,psi_deg_gain,psi_deg_phase$/);
    assert.deepStrictEqual(table[3].split(",").slice(-2).map(Number), [gain, phase]);

    // T3351: a damper of this control on its yaw rate: the program's margins, with a filter, refused, and none.
    assert.deepStrictEqual([picked.loop, picked.margins], [{ state: "r", gain: "", washout: "", servo: "" }, ""]);
    /** The words that hold every number of the program's margins of the loop `r=gain`. */
    const margins = (gain: string, ...more: string[]) => {
      const all = ["bode", "bd.avl", "--json", "--quiet", "--degrees", ...args, `--loop=r=${gain}`, ...more];
      const said = JSON.parse(
        execFileSync(program, all, { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }),
      ) as {
        closed_loop: { re: number; stable: boolean };
        gain_margins: { factor: number; frequency: number }[];
        phase_margins: { degrees: number; frequency: number }[];
      };
      const five = (v: number) => String(Number(v.toPrecision(5)));
      return {
        lines: Math.max(said.gain_margins.length, 1) + Math.max(said.phase_margins.length, 1) + 1,
        stable: said.closed_loop.stable,
        found: said.gain_margins.length + said.phase_margins.length,
        numbers: [
          five(said.closed_loop.re),
          ...said.gain_margins.flatMap((m) => [five(m.factor), five(m.frequency)]),
          ...said.phase_margins.flatMap((m) => [five(m.degrees), five(m.frequency)]),
        ],
      };
    };
    const typed = async (box: "loop-gain" | "loop-washout" | "loop-servo" | "loop-state", text: string) => {
      const name = box.slice(5);
      const told = drawn(`the margins with ${name} ${text}`, (d) => d.loop[name] === text && d.margins !== "");
      panel.type(box, text);
      return told;
    };
    // With margins, none (a gain far below one), and unstable (a damper of the wrong sign).
    for (const [gain, stable, some] of [
      ["-0.4", true, true],
      ["-0.001", true, false],
      ["3", false, true],
    ] as [string, boolean, boolean][]) {
      const want = margins(gain);
      assert.deepStrictEqual([want.stable, want.found > 0], [stable, some], gain);
      const { margins: words, states } = await typed("loop-gain", gain);
      assert.strictEqual(words.split("\n").length, want.lines, words);
      assert.ok(words.startsWith(`rudder by minus ${gain} times r: ${stable ? "stable" : "unstable"}, `), words);
      assert.ok(
        want.numbers.every((n) => words.includes(n)),
        `${words} for ${String(want.numbers)}`,
      );
      assert.deepStrictEqual(states, ["v", "r", "phi", "psi"]);
    }
    await typed("loop-gain", "-0.4");
    const washed = await typed("loop-washout", "2");
    const filtered = margins("-0.4", "--washout=2");
    assert.ok(
      filtered.numbers.every((n) => washed.margins.includes(n)),
      washed.margins,
    );
    assert.match(washed.margins, /^rudder by minus -0\.4 times r, washout 2 s: /);
    assert.match(
      (await typed("loop-washout", "0")).margins,
      /'0' for '--washout <T>': must be a finite number above zero/,
    );
    await typed("loop-washout", "2");
    // T3365: and a servo's lag.
    const lagged = await typed("loop-servo", "0.1");
    assert.match(lagged.margins, /^rudder by minus -0\.4 times r, washout 2 s, servo 0\.1 s: /);
    const late = margins("-0.4", "--washout=2", "--servo=0.1");
    assert.notDeepStrictEqual(late.numbers, filtered.numbers);
    assert.ok(
      late.numbers.every((n) => lagged.margins.includes(n)),
      lagged.margins,
    );
    // Other frequencies find them over those.
    const over = drawn("the margins to 100 rad/s", (d) => d.margins.includes("100 rad/s"));
    panel.type("frequency", "0.01:100:5");
    assert.match((await over).margins, /between 0\.01 and 100 rad\/s/);
    const emptied = drawn("no damper", (d) => d.loop.gain === "");
    panel.type("loop-gain", "");
    assert.strictEqual((await emptied).margins, "");
    const again = drawn("the frequencies before", (d) => d.frequency === "0.5:8:3, 20" && d.states.length > 0);
    panel.type("frequency", "0.5:8:3, 20");
    await again;

    // A gust on the banked case 3 moves them all; the panel keeps the input picked last.
    const gust = drawn("the gust's", (d) => d.input === "gust:w" && d.states.length > 0);
    panel.type("input", "gust:w");
    assert.match((await gust).title, /: the response to gust w$/);
    const banked = drawn("case 3", (d) => d.title.startsWith("bd.avl, case 3") && d.states.length > 0);
    assert.strictEqual(await vscode.commands.executeCommand("volar.showFrequencyResponse", uri, 3), true);
    const all = await banked;
    assert.deepStrictEqual([all.states.length, all.still, all.input], [8, [], "gust:w"]);
    assert.deepStrictEqual([all.loop, all.margins], [{}, ""]);
    assert.deepStrictEqual(all.points, volar(3, ["--gust=w", "--frequency=0.5:8:3,20"], all.states));

    // A changed setting of the runs is enough to work it out again.
    const config = vscode.workspace.getConfiguration("volar");
    const global = vscode.ConfigurationTarget.Global;
    try {
      const forced = drawn("with the trailing legs' forces", (d) => d.title.includes("trailing legs"));
      await config.update("forceOptions", ["trailing-legs"], global);
      const legs = ["--gust=w", "--frequency=0.5:8:3,20", "--trailing-legs"];
      assert.deepStrictEqual((await forced).points, volar(3, legs, all.states));
      const back = drawn("without them", (d) => d.title === all.title && d.states.length > 0);
      await config.update("forceOptions", undefined, global);
      assert.deepStrictEqual((await back).points, all.points);
    } finally {
      await config.update("forceOptions", undefined, global);
    }

    // What the program refuses is said, and nothing drawn.
    const refused = drawn("why it is refused", (d) => d.note !== "");
    panel.type("frequency", "0:1:3");
    const no = await refused;
    assert.match(no.note, /0:1:3/);
    assert.deepStrictEqual([no.states, no.points], [[], {}]);
    const first2 = drawn("the first frequencies again", (d) => d.frequency === "0.01:100:201" && d.states.length > 0);
    panel.type("frequency", "");
    assert.strictEqual((await first2).points.u.length, 201);
  });
});
