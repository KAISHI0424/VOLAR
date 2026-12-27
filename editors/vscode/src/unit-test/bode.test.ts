// T3349: the frequency response plot (media/bode.js): every point drawn is
// `volar bode --json`'s (tests/data/plots/bd/bode-*.json, which plot_inputs.rs
// keeps what the program gives) by the plot's own ticks, a state that does not
// move is not drawn, and a line breaks where its state has no phase.

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const bode = async () => import(pathToFileURL(path.join(ROOT, "media", "bode.js")).href);

interface Result {
  series: Record<string, (number | null)[]>;
}
const result = (kind: string) =>
  JSON.parse(fs.readFileSync(path.resolve(ROOT, `../../tests/data/plots/bd/bode-${kind}.json`), "utf8")) as Result;

interface State {
  name: string;
  degrees: boolean;
  colour: number;
  gain: (number | null)[];
  phase: (number | null)[];
}
interface Data {
  frequency: number[];
  states: State[];
}
interface Drawn {
  svg: string;
  points: { x: number; y: number; state: number; k: number; part: "gain" | "phase" }[];
  height: number;
}

const SIZE = { width: 800, height: 600 };
const NAMES = ["u", "w", "q", "theta", "v", "p", "r", "phi", "x", "y", "z", "psi"];

/** The straight line through ticks `[value, pixel]`, which all of them are on. */
function scale(ticks: number[][]) {
  const [a, b] = [ticks[0], ticks[ticks.length - 1]];
  const of = (px: number) => a[0] + ((px - a[1]) / (b[1] - a[1])) * (b[0] - a[0]);
  for (const [v, px] of ticks) {
    near(of(px), v, 0.01 * Math.abs(b[0] - a[0]), "a tick off its axis");
  }
  return of;
}

function near(a: number, b: number, tol: number, what: string) {
  assert.ok(Math.abs(a - b) <= tol, `${what}: ${a}, not ${b}`);
}

/** The labels of the axes of `svg`: [text, x, y] by where they stand. */
function ticks(svg: string) {
  const all = [...svg.matchAll(/<text class="tick" x="([^"]+)" y="([^"]+)"(?: text-anchor="(\w+)")?>([^<]*)<\/text>/g)]
    .filter((m) => m[4] !== "")
    .map((m) => ({ x: Number(m[1]), y: Number(m[2]), anchor: m[3], text: m[4] }));
  // The left labels of the phase begin again from the bottom of the lower plot.
  const left = all.filter((t) => t.anchor === "end");
  const second = left.findIndex((t, k) => k > 0 && t.y > left[k - 1].y);
  // A label is 4 pixels under its line.
  return {
    frequency: all.filter((t) => t.anchor === "middle").map((t) => [Math.log10(Number(t.text)), t.x]),
    gain: left.slice(0, second).map((t) => [Math.log10(Number(t.text)), t.y - 4]),
    phase: left.slice(second).map((t) => [Number(t.text), t.y - 4]),
    decibels: all.filter((t) => t.anchor === undefined).map((t) => [Number(t.text), t.y - 4]),
  };
}

for (const [kind, still, deg] of [
  ["elevator", ["v", "p", "r", "phi", "y", "psi"], true],
  ["gust", [], false],
] as [string, string[], boolean][]) {
  test(`T3349: every point of the ${kind}'s response is where volar bode has it`, async () => {
    const { bodeData, bodeSvg, moves } = await bode();
    const { series } = result(kind);
    const data = bodeData(result(kind)) as Data;
    assert.deepStrictEqual(
      data.states.map((s) => s.name),
      NAMES,
    );
    assert.deepStrictEqual(
      data.states.filter((s) => !moves(s)).map((s) => s.name),
      still,
    );
    const drawn = bodeSvg(data, NAMES, SIZE) as Drawn;
    const { frequency, gain, phase, decibels } = ticks(drawn.svg);
    const [f, g, p, db] = [scale(frequency), scale(gain), scale(phase), scale(decibels)];
    const top = Math.max(...NAMES.flatMap((n) => key(n).gain).map((v) => Math.log10(v as number)));
    function key(n: string) {
      const angle = deg && ["q", "theta", "p", "r", "phi", "psi"].includes(n) ? `${n}_deg` : n;
      return { gain: series[`${angle}_gain`], phase: series[`${angle}_phase`] };
    }
    const wanted = NAMES.filter((n) => !still.includes(n)).flatMap((name) =>
      (["gain", "phase"] as const).flatMap((part) =>
        series.frequency.flatMap((at, k) => {
          const [amount, angle] = [key(name).gain[k] as number, key(name).phase[k] as number];
          // Eight whole decades and what is left to the next one are drawn.
          return Math.log10(amount) >= Math.floor(top - 8) ? [{ name, part, k, at: at as number, amount, angle }] : [];
        }),
      ),
    );
    assert.strictEqual(drawn.points.length, wanted.length);
    for (const [j, want] of wanted.entries()) {
      const got = drawn.points[j];
      const what = `${want.name} ${want.part} ${want.k}`;
      assert.deepStrictEqual([data.states[got.state].name, got.part, got.k], [want.name, want.part, want.k]);
      near(f(got.x), Math.log10(want.at), 0.01, what);
      if (want.part === "gain") {
        near(g(got.y), Math.log10(want.amount), 0.03, what);
        near(db(got.y), 20 * Math.log10(want.amount), 0.6, what);
      } else {
        near(p(got.y), want.angle, 4, what);
      }
    }
    // Two lines per state that moves, through its points, in its own colour, and its name by each.
    const paths = [...drawn.svg.matchAll(/<path class="bode ([^"]+)" d="M ([^"]*)"\/>/g)];
    assert.strictEqual(paths.length, 2 * (12 - still.length));
    for (const [j, name] of NAMES.filter((n) => !still.includes(n)).entries()) {
      const at = NAMES.indexOf(name);
      for (const [half, part] of ["gain", "phase"].entries()) {
        const [, cls, d] = paths[2 * j + half];
        assert.strictEqual(cls, `c${at % 8}${at < 8 ? "" : " dashed"}`);
        const own = drawn.points.filter((q) => q.state === at && q.part === part);
        const text = own.map((q) => [q.x, q.y].map((v) => String(Number(v.toFixed(2)))).join(" ")).join(" L ");
        assert.strictEqual(d, text);
      }
    }
    assert.ok(drawn.points.every((q) => q.x > 0 && q.x < SIZE.width && q.y > 0 && q.y < drawn.height));
    assert.strictEqual(drawn.height, SIZE.height);
  });
}

test("T3349: only the states picked, each in its own colour, and none that does not move", async () => {
  const { bodeData, bodeSvg, bodeAxes } = await bode();
  const data = bodeData(result("elevator")) as Data;
  const drawn = bodeSvg(data, ["theta", "v"], SIZE) as Drawn;
  assert.deepStrictEqual([...new Set(drawn.points.map((p) => data.states[p.state].name))], ["theta"]);
  assert.strictEqual([...drawn.svg.matchAll(/class="bode c3"/g)].length, 2);
  assert.strictEqual([...drawn.svg.matchAll(/<text class="name" x="[^"]+" y="[^"]+">theta<\/text>/g)].length, 2);
  assert.deepStrictEqual(bodeAxes(data, ["theta", "v"]), bodeAxes(data, ["theta"]));
  for (const none of [[], ["v"], ["alpha"]]) {
    assert.strictEqual(bodeAxes(data, none), null);
    assert.strictEqual(bodeSvg(data, none, SIZE), null);
  }
});

test("T3349: a line breaks where its state has no phase, and a lone number is a dot", async () => {
  const { bodeData, bodeSvg } = await bode();
  const made = {
    series: {
      frequency: [1, 2, 3, 4, 5, 6],
      u_gain: [1, 2, 0, 4, 1e-17, 6],
      u_phase: [0, -10, null, -30, null, -50],
    },
  };
  const data = bodeData(made) as Data;
  assert.deepStrictEqual(data.states, [
    { name: "u", degrees: false, colour: 0, gain: [1, 2, null, 4, null, 6], phase: [0, -10, null, -30, null, -50] },
  ]);
  const { svg, points } = bodeSvg(data, ["u"], SIZE) as Drawn;
  assert.deepStrictEqual(
    points.map((p) => [p.part, p.k]),
    [0, 1, 3, 5].map((k) => ["gain", k]).concat([0, 1, 3, 5].map((k) => ["phase", k])),
  );
  assert.strictEqual([...svg.matchAll(/<path class="bode c0" d="M [\d.]+ [\d.]+ L [\d.]+ [\d.]+"\/>/g)].length, 2);
  const dots = [...svg.matchAll(/<circle class="bode c0" cx="([^"]+)" cy="([^"]+)" r="2"\/>/g)];
  assert.deepStrictEqual(
    dots.map((m) => `${m[1]} ${m[2]}`),
    [2, 3, 6, 7].map((j) => `${points[j].x.toFixed(2)} ${points[j].y.toFixed(2)}`),
  );
  assert.doesNotMatch(svg, /NaN|Infinity|null|undefined/);
});

test("T3349: what is no frequency response", async () => {
  const { bodeData } = await bode();
  const good = { frequency: [1, 2], u_gain: [1, 2], u_phase: [0, 1] };
  assert.notStrictEqual(bodeData({ series: good }), null);
  for (const bad of [
    null,
    {},
    { series: null },
    { series: { ...good, frequency: [] } },
    { series: { ...good, frequency: [0, 1] } },
    { series: { ...good, frequency: [1, "2"] } },
    { series: { frequency: [1, 2] } },
    // `--db` has no gains, and `--loop` no series.
    { series: { frequency: [1, 2], u_db: [0, 6], u_phase: [0, 1] } },
    { loop: { state: "q", gain: 1 }, gain_margins: [], phase_margins: [] },
  ]) {
    assert.strictEqual(bodeData(bad), null, JSON.stringify(bad));
  }
});

test("T3349: a log axis' ticks over many decades, few and less than one", async () => {
  const { logTicks } = await bode();
  const labels = (min: number, max: number) => logTicks({ min, max }).map((t: { label: string }) => t.label);
  assert.deepStrictEqual(labels(-2, 2), ["0.01", "0.1", "1", "10", "100"]);
  assert.deepStrictEqual(labels(-1, 1), ["0.1", "0.2", "0.5", "1", "2", "5", "10"]);
  assert.deepStrictEqual(labels(Math.log10(3), Math.log10(8)), ["3", "4", "5", "6", "7", "8"]);
  assert.deepStrictEqual(labels(-5, 4), ["1e-5", "1e-4", "0.001", "0.01", "0.1", "1", "10", "100", "1000", "1e4"]);
  const wide = labels(-12, 12);
  assert.ok(wide.length <= 10 && wide.includes("1") && wide.includes("1e-12"), String(wide));
  for (const { exponent, label } of logTicks({ min: -5, max: 4 })) {
    assert.strictEqual(exponent, Math.log10(Number(label)));
  }
});

test("T3349: the axes hold a lone frequency, a flat gain and a phase that does not turn", async () => {
  const { bodeData, bodeAxes, bodeSvg, bodeLines } = await bode();
  const data = bodeData({ series: { frequency: [10], w_gain: [1], w_phase: [0] } }) as Data;
  assert.deepStrictEqual(bodeAxes(data, ["w"]), {
    x: { min: 0.5, max: 1.5 },
    gain: { min: -1, max: 1 },
    phase: { min: -15, max: 15, step: 15 },
  });
  const { points } = bodeSvg(data, ["w"], SIZE) as Drawn;
  assert.strictEqual(points.length, 2);
  assert.deepStrictEqual(bodeLines(data, points[0], "gust w"), [
    "w to gust w at 10 rad/s (1.5915 cycles/s)",
    "gain 1 (0 dB)",
    "phase 0 degrees",
  ]);
  const half = bodeData({ series: { frequency: [1, 2], q_deg_gain: [5, 0.5], q_deg_phase: [-90, -181.5] } });
  assert.deepStrictEqual(bodeLines(half, { state: 0, k: 1 }, "elevator"), [
    "q to elevator at 2 rad/s (0.31831 cycles/s)",
    "gain 0.5 (-6.0206 dB)",
    "phase -181.5 degrees",
  ]);
  assert.deepStrictEqual(bodeAxes(half, ["q"]).phase, { min: -210, max: -90, step: 30 } as unknown);
});

test("T3350: the states to begin with, the table and the saved picture", async () => {
  const { bodeData, bodeCsv, bodeFile, firstStates } = await bode();
  const given = result("elevator") as Result & { columns: string[] };
  const data = bodeData(given) as Data;
  assert.deepStrictEqual(firstStates(data), ["u", "w", "q", "theta"]);
  assert.deepStrictEqual(firstStates(bodeData(result("gust"))), NAMES.slice(0, 8));

  // Every number of the program's, a row per frequency, and an empty cell for a phase that is none.
  const rows = (bodeCsv(given) as string).split("\r\n");
  assert.strictEqual(rows.pop(), "");
  assert.strictEqual(rows[0], given.columns.join(","));
  assert.strictEqual(rows.length, 1 + data.frequency.length);
  const table = rows.slice(1).map((r) => r.split(",").map((c) => (c === "" ? null : Number(c))));
  for (const [j, column] of given.columns.entries()) {
    assert.deepStrictEqual(
      table.map((r) => r[j]),
      given.series[column],
    );
  }

  const svg = bodeFile(data, ["u", "x"], SIZE, { heading: "bd.avl <1>", notes: [] }, { red: "#123456" }) as string;
  assert.ok(svg.startsWith("<?xml") && svg.includes(">bd.avl &lt;1&gt;</text>"));
  assert.ok(svg.includes(".c0 { stroke: #123456; }") && svg.includes(".dashed { stroke-dasharray: 6 3; }"));
  assert.strictEqual([...svg.matchAll(/<path class="bode c0( dashed)?"/g)].length, 4);
});

test("T3351: a damper's margins in words, and the state that it begins on", async () => {
  const { marginLines, bodeData, dampedState } = await bode();
  const elevator = JSON.parse(
    fs.readFileSync(path.resolve(ROOT, "../../tests/data/plots/bd/bode-elevator.json"), "utf8"),
  ) as Result;
  // `volar bode bd.avl --control rudder --degrees --loop r=-0.3 --json`, rounded.
  const result = {
    closed_loop: { im: 0, re: -1.47667418, stable: true },
    frequencies: [0.01, 100],
    gain_margins: [] as object[],
    loop: { gain: -0.3, state: "r_deg" } as object,
    phase_margins: [{ degrees: 110.7198141, frequency: 0.44336752 }],
  };
  assert.deepStrictEqual(marginLines(result, "rudder"), [
    "rudder by minus -0.3 times r: stable, the least damped mode it moves at -1.4767 1/s",
    "no gain margin: the loop's phase does not pass -180 degrees between 0.01 and 100 rad/s",
    "phase margin: 110.72 degrees at 0.44337 rad/s",
  ]);
  // One that oscillates, with a gain margin and two phase margins; none of the latter; and with a filter.
  result.closed_loop = { im: -0.53435891, re: 0.0045678, stable: false };
  result.gain_margins = [{ factor: 0.1, frequency: 0.56554406 }];
  result.phase_margins.push({ degrees: -19.30312, frequency: 0.53283414 });
  assert.deepStrictEqual(marginLines(result, "rudder").slice(1), [
    "gain margin: 0.1 times the gain (-20 dB) at 0.56554 rad/s",
    "phase margin: 110.72 degrees at 0.44337 rad/s",
    "phase margin: -19.303 degrees at 0.53283 rad/s",
  ]);
  assert.match(marginLines(result, "rudder")[0], /: unstable, .* at 0\.0045678 1\/s, 0\.53436 rad\/s$/);
  result.phase_margins = [];
  result.loop = { gain: 2, state: "u", washout: 4 };
  const [first, , last] = marginLines(result, "flap");
  assert.match(first, /^flap by minus 2 times u, washout 4 s: unstable, /);
  assert.strictEqual(last, "no phase margin: the loop's gain does not pass one between 0.01 and 100 rad/s");

  assert.strictEqual(dampedState(bodeData(elevator)), "q");
  const made = (gains: Record<string, number>) => {
    const series: Record<string, (number | null)[]> = { frequency: [1] };
    for (const [name, gain] of Object.entries(gains)) {
      [series[`${name}_gain`], series[`${name}_phase`]] = [[gain], [gain > 0 ? 0 : null]];
    }
    return bodeData({ series });
  };
  assert.strictEqual(dampedState(made({ q: 0, p: 2, r: 3, v: 9 })), "r");
  assert.strictEqual(dampedState(made({ q: 0, p: 4, r: 3, v: 9 })), "p");
  assert.strictEqual(dampedState(made({ w: 1, q: 0 })), "w");
});
