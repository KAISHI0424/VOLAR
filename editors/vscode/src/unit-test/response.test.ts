// T3353: the time response plot (media/response.js): every point drawn is
// `volar response --json`'s (tests/data/plots/bd/response-*.json, which
// plot_inputs.rs keeps what the program gives) by its small plot's own ticks,
// the input has its shape, and a state that only rounding moves is at rest.

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const response = async () => import(pathToFileURL(path.join(ROOT, "media", "response.js")).href);

interface Result {
  series: Record<string, (number | null)[]>;
}
const result = (kind: string) =>
  JSON.parse(fs.readFileSync(path.resolve(ROOT, `../../tests/data/plots/bd/response-${kind}.json`), "utf8")) as Result;

interface Data {
  time: number[];
  states: { name: string; degrees: boolean; colour: number; still: boolean; values: (number | null)[] }[];
}
interface Drawn {
  svg: string;
  points: { x: number; y: number; state: number; k: number }[];
  height: number;
}

const SIZE = { width: 800, height: 600 };
const NAMES = ["u", "w", "q", "theta", "v", "p", "r", "phi", "x", "y", "z", "psi"];
const ELEVATOR = { name: "elevator", step: 2, doublet: 0.5 };

function near(a: number, b: number, tol: number, what: string) {
  assert.ok(Math.abs(a - b) <= tol, `${what}: ${a}, not ${b}`);
}

/** The straight line through ticks `[value, pixel]`, which all of them are on. */
function scale(ticks: number[][], what: string) {
  assert.ok(ticks.length >= 2, `${what} has ${ticks.length} ticks`);
  const [a, b] = [ticks[0], ticks[ticks.length - 1]];
  const of = (px: number) => a[0] + ((px - a[1]) / (b[1] - a[1])) * (b[0] - a[0]);
  for (const [v, px] of ticks) {
    near(of(px), v, 0.003 * Math.abs(b[0] - a[0]), `a tick of ${what}`);
  }
  return of;
}

/** The small plots of `svg` from the top: each one's name and its axis, and the time's. */
function plots(svg: string) {
  const ticks = [
    ...svg.matchAll(/<text class="tick" x="([^"]+)" y="([^"]+)" text-anchor="(\w+)">([^<]+)<\/text>/g),
  ].map((m) => ({ x: Number(m[1]), y: Number(m[2]), anchor: m[3], text: m[4] }));
  const own: number[][][] = [];
  let last = Infinity;
  for (const t of ticks.filter((c) => c.anchor === "end")) {
    // A plot's labels go up the page; the next plot's begin again under them.
    if (own.length === 0 || t.y > last) {
      own.push([]);
    }
    own[own.length - 1].push([Number(t.text), t.y - 4]);
    last = t.y;
  }
  const names = [...svg.matchAll(/rotate\(-90\)" text-anchor="middle">([^<]*)<\/text>/g)].map((m) => m[1]);
  assert.strictEqual(names.length, own.length);
  return {
    time: scale(
      ticks.filter((t) => t.anchor === "middle").map((t) => [Number(t.text), t.x]),
      "the time",
    ),
    own: names.map((name, j) => ({ name, value: scale(own[j], name) })),
  };
}

for (const [kind, still, input] of [
  ["doublet", ["v", "p", "r", "phi", "y", "psi"], ELEVATOR],
  ["gust", [], { name: "gust v", step: 1, doublet: null }],
] as [string, string[], { name: string; step: number; doublet: number | null }][]) {
  test(`T3353: every point of the ${kind}'s response is where volar response has it`, async () => {
    const { responseData, responseSvg } = await response();
    const { series } = result(kind);
    const data = responseData(result(kind)) as Data;
    assert.deepStrictEqual([data.states.map((s) => s.name), data.time], [NAMES, series.t]);
    assert.deepStrictEqual(
      data.states.filter((s) => s.still).map((s) => s.name),
      still,
    );
    const { svg, points, height } = responseSvg(data, NAMES, SIZE, input) as Drawn;
    const { time, own } = plots(svg);
    const degrees = kind === "doublet";
    const unit = (n: string) =>
      ["p", "q", "r"].includes(n)
        ? ` (${degrees ? "deg" : "rad"}/s)`
        : ["phi", "theta", "psi"].includes(n)
          ? ` (${degrees ? "deg" : "rad"})`
          : "";
    assert.deepStrictEqual(
      own.map((p) => p.name),
      [input.name, ...NAMES.map((n) => n + unit(n))],
    );
    assert.strictEqual(points.length, 12 * data.time.length);
    for (const [j, p] of points.entries()) {
      const [state, k] = [Math.floor(j / data.time.length), j % data.time.length];
      assert.deepStrictEqual([p.state, p.k], [state, k]);
      const name = NAMES[state];
      const values = (series[`${name}_deg`] ?? series[name]) as number[];
      const span = Math.max(...values.map(Math.abs));
      near(time(p.x), data.time[k], 0.02, `${name} at ${k}`);
      near(own[state + 1].value(p.y), values[k], still.includes(name) ? 1e-6 : 0.03 * span, `${name} ${k}`);
    }
    // Each state's line goes through its points in its colour; the plots are apart and on the picture.
    const paths = [...svg.matchAll(/<path class="response c(\d)" d="M ([^"]*)"\/>/g)];
    assert.strictEqual(paths.length, 12);
    for (const [state, m] of paths.entries()) {
      assert.strictEqual(Number(m[1]), state % 8);
      const its = points.filter((p) => p.state === state);
      const text = its.map((q) => [q.x, q.y].map((v) => String(Number(v.toFixed(2)))).join(" ")).join(" L ");
      assert.strictEqual(m[2], text);
      const [top, next] = [state, state + 1].map((s) => points.filter((p) => p.state === s).map((p) => p.y));
      assert.ok(next.length === 0 || Math.max(...top) < Math.min(...next));
    }
    // Twelve plots and the input's need more than the room given.
    assert.ok(height > SIZE.height && points.every((p) => p.x < SIZE.width && p.y < height));

    // What moves is drawn over the time as the program has it: the corners of the step or the doublet.
    const d = /<path class="response input" d="M ([^"]*)"\/>/.exec(svg)?.[1] ?? "";
    const corners = d.split(" L ").map((c) => c.split(" ").map(Number));
    const end = data.time[data.time.length - 1];
    const want = degrees
      ? [
          [0, 0],
          [0, 2],
          [0.5, 2],
          [0.5, -2],
          [1, -2],
          [1, 0],
          [end, 0],
        ]
      : [
          [0, 0],
          [0, 1],
          [end, 1],
        ];
    assert.strictEqual(corners.length, want.length);
    for (const [j, [t, v]] of want.entries()) {
      near(time(corners[j][0]), t, 0.02, `corner ${j}`);
      near(own[0].value(corners[j][1]), v, 0.05, `corner ${j}`);
    }
  });
}

test("T3353: only the states picked, in the room given, and none without one", async () => {
  const { responseData, responseSvg, responseLines } = await response();
  const data = responseData(result("doublet")) as Data;
  const { svg, points, height } = responseSvg(data, ["theta", "v"], SIZE, ELEVATOR) as Drawn;
  assert.deepStrictEqual([...new Set(points.map((p) => data.states[p.state].name))], ["theta", "v"]);
  assert.ok(height <= SIZE.height && height > SIZE.height - 5);
  // The state at rest is a flat line in the middle of -1 to 1.
  const rest = points.filter((p) => data.states[p.state].name === "v");
  assert.strictEqual(new Set(rest.map((p) => p.y)).size, 1);
  near(plots(svg).own[2].value(rest[0].y), 0, 1e-6, "v");
  assert.strictEqual(responseSvg(data, [], SIZE, ELEVATOR), null);
  assert.strictEqual(responseSvg(data, ["alpha"], SIZE, ELEVATOR), null);
  const theta = result("doublet").series.theta_deg[10] as number;
  assert.deepStrictEqual(responseLines(data, points[10]), [`theta ${Number(theta.toPrecision(5))} deg`, "at 1 s"]);
  assert.deepStrictEqual(responseLines(data, rest[3]), ["v 0", "at 0.3 s", "the input does not move it"]);
});

test("T3353: a doublet longer than the time is cut at its end", async () => {
  const { inputCorners } = await response();
  assert.deepStrictEqual(inputCorners({ step: 1, doublet: 3 }, 2), [
    [0, 0],
    [0, 1],
    [2, 1],
  ]);
  assert.deepStrictEqual(inputCorners({ step: 1, doublet: 3 }, 5), [
    [0, 0],
    [0, 1],
    [3, 1],
    [3, -1],
    [5, -1],
  ]);
  assert.deepStrictEqual(inputCorners({ step: -4 }, 5), [
    [0, 0],
    [0, -4],
    [5, -4],
  ]);
});

test("T3353: a number that is none breaks the line, and what is no response", async () => {
  const { responseData, responseSvg } = await response();
  const made = { series: { t: [0, 1, 2, 3, 4], u: [0, 1, "Infinity", 3, 4] } };
  const data = responseData(made) as Data;
  assert.deepStrictEqual(data.states, [
    { name: "u", degrees: false, colour: 0, still: false, values: [0, 1, null, 3, 4] },
  ]);
  const { svg, points } = responseSvg(data, ["u"], SIZE, { name: "gust <u>", step: 1, doublet: null }) as Drawn;
  assert.deepStrictEqual(
    points.map((p) => p.k),
    [0, 1, 3, 4],
  );
  assert.strictEqual([...svg.matchAll(/<path class="response c0"/g)].length, 2);
  assert.ok(svg.includes(">gust &lt;u&gt;</text>"));
  assert.doesNotMatch(svg, /NaN|Infinity|null|undefined/);
  // Rounding beside a state of its kind, or beside all of them; a small motion of another kind is one.
  const noise = responseData({
    series: { t: [0, 1], u: [0, 5], v: [0, 1e-17], p: [0, 1e-15], phi: [0, 1e-6], y: [0, -4e-12], x: [0, 2] },
  }) as Data;
  assert.deepStrictEqual(
    noise.states.map((s) => [s.name, s.values[1]]),
    [
      ["u", 5],
      ["v", 0],
      ["p", 0],
      ["phi", 1e-6],
      ["x", 2],
      ["y", 0],
    ],
  );
  // Nothing at all moves, and a single time.
  const none = responseData({ series: { t: [0], u: [0], q_deg: [0] } }) as Data;
  assert.deepStrictEqual(
    none.states.map((s) => [s.name, s.degrees, s.still]),
    [
      ["u", false, true],
      ["q", true, true],
    ],
  );
  assert.doesNotMatch((responseSvg(none, ["u", "q"], SIZE, ELEVATOR) as Drawn).svg, /NaN|Infinity/);
  for (const bad of [null, {}, { series: null }, { series: { t: [] } }, { series: { t: [0, "1"], u: [0, 1] } }]) {
    assert.strictEqual(responseData(bad), null, JSON.stringify(bad));
  }
  assert.strictEqual(responseData({ series: { t: [0, 1] } }), null);
});

interface Area {
  part: string;
  box: { left: number; right: number; top: number; bottom: number };
  x: { min: number; max: number };
  y: { min: number; max: number };
}

for (const [kind, input] of [
  ["doublet", ELEVATOR],
  ["gust", { name: "gust v", step: 1, doublet: null }],
] as [string, object][]) {
  test(`T3356: the ${kind}'s response zoomed to a box of each plot`, async () => {
    const { responseData, responseFile, responseSvg } = await response();
    const { boxRange } = await import(pathToFileURL(path.join(ROOT, "media", "plot-zoom.js")).href);
    const data = responseData(result(kind)) as Data;
    const plain = responseSvg(data, NAMES, SIZE, input) as Drawn & { areas: Area[] };
    assert.deepStrictEqual(responseSvg(data, NAMES, SIZE, input, null), plain);
    assert.deepStrictEqual(new Set(plain.areas.map((a) => a.part)), new Set(["input", ...NAMES]));
    const partOf = (p: Drawn["points"][0]) => data.states[p.state].name;
    for (const area of plain.areas) {
      const { box } = area;
      const from = [box.left + 0.03 * (box.right - box.left), box.top + 0.25 * (box.bottom - box.top)];
      const to = [box.left + 0.42 * (box.right - box.left), box.top + 0.8 * (box.bottom - box.top)];
      const range = boxRange(area, from, to);
      const drawn = responseSvg(data, NAMES, SIZE, input, range) as typeof plain;
      const at = Object.fromEntries(drawn.areas.map((a) => [a.part, a]));
      assert.deepStrictEqual([at[area.part].x, at[area.part].y], [range.x, range.y]);
      // The points of the whole plots at these times, in the box's own plot only those in the box.
      const inside = plain.points.filter(
        (p) => p.x >= from[0] && p.x <= to[0] && (partOf(p) !== area.part || (p.y >= from[1] && p.y <= to[1])),
      );
      const id = (p: Drawn["points"][0]) => [p.state, p.k];
      assert.deepStrictEqual(drawn.points.map(id), inside.map(id));
      assert.ok(inside.length > 100);
      const { own, time } = plots(drawn.svg);
      for (const p of drawn.points) {
        const { box: b, x, y } = at[partOf(p)];
        const [t, v] = [data.time[p.k], data.states[p.state].values[p.k] ?? 0];
        near(p.x, b.left + ((t - x.min) / (x.max - x.min)) * (b.right - b.left), 1e-9 * SIZE.width, "a time");
        near(p.y, b.bottom - ((v - y.min) / (y.max - y.min)) * (b.bottom - b.top), 1e-9 * SIZE.height, "a value");
        // And by the ticks.
        near(time(p.x), t, 0.004 * (x.max - x.min), "a time by its ticks");
        near(own[p.state + 1].value(p.y), v, 0.02 * (y.max - y.min), "a value by its ticks");
      }
      // A plot that is not the box's own holds its line at these times whole.
      for (const other of drawn.areas.filter((a) => a.part !== area.part && a.part !== "input")) {
        const its = plain.points.filter((p) => partOf(p) === other.part && p.x >= from[0] && p.x <= to[0]);
        assert.strictEqual(drawn.points.filter((p) => partOf(p) === other.part).length, its.length);
      }
      // No line leaves its plot.
      for (const m of drawn.svg.matchAll(/<path class="response [^"]*" d="([^"]*)"/g)) {
        const ends = [...m[1].matchAll(/[ML] (\S+) (\S+)/g)].map((c) => [Number(c[1]), Number(c[2])]);
        assert.ok(
          drawn.areas.some(({ box: b }) =>
            ends.every(
              ([x, y]) => x >= b.left - 0.01 && x <= b.right + 0.01 && y >= b.top - 0.01 && y <= b.bottom + 0.01,
            ),
          ),
          m[1],
        );
      }
      assert.doesNotMatch(drawn.svg, /NaN|Infinity|null|undefined/);
    }
    // A plot that is no longer shown leaves the times.
    const gone = responseSvg(data, ["u"], SIZE, input, {
      x: { min: 1, max: 2 },
      y: { min: 5, max: 6 },
      part: "q",
    }) as typeof plain;
    const u = gone.areas.find((a) => a.part === "u");
    assert.deepStrictEqual(u?.x, { min: 1, max: 2 });
    assert.strictEqual(gone.points.length, data.time.filter((t) => t >= 1 && t <= 2).length);
    // The saved picture is of the zoomed plots.
    const zoom = { x: { min: 1, max: 2 }, y: { min: 0, max: 6 }, part: "u" };
    const line = (svg: string) => /<path class="response c0" d="[^"]*"/.exec(svg)?.[0];
    const file = responseFile(data, ["u"], SIZE, input, { heading: "bd", notes: [], zoom });
    assert.strictEqual(line(file), line((responseSvg(data, ["u"], SIZE, input, zoom) as Drawn).svg));
    assert.notStrictEqual(line(file), line((responseSvg(data, ["u"], SIZE, input) as Drawn).svg));
  });
}

test("T3354: the saved picture and the table", async () => {
  const { responseData, responseFile } = await response();
  const { responseCsv } = await import(pathToFileURL(path.join(ROOT, "media", "bode.js")).href);
  const given = result("doublet") as Result & { columns: string[] };
  const texts = { heading: "bd.avl <1>", notes: [] };
  const colours = { yellow: "#123456" };
  const svg = responseFile(responseData(given), ["q"], SIZE, ELEVATOR, texts, colours) as string;
  assert.ok(svg.startsWith("<?xml") && svg.includes(">bd.avl &lt;1&gt;</text>"));
  assert.ok(svg.includes(".c2 { stroke: #123456; }") && svg.includes(".zero { stroke-dasharray: 1 3; }"));
  assert.strictEqual([...svg.matchAll(/<path class="response (c2|input)"/g)].length, 2);
  const rows = (responseCsv(given) as string).split("\r\n");
  assert.deepStrictEqual([rows.length, rows[0]], [given.series.t.length + 2, given.columns.join(",")]);
  assert.deepStrictEqual(
    rows[7].split(",").map(Number),
    given.columns.map((c) => given.series[c][6]),
  );
});

interface Damped extends Data {
  states: (Data["states"][number] & { damped: (number | null)[] })[];
  damper: { control: string; state: string; gain: number; washout: number; still: boolean; moved: number[] };
}

test("T3357: with a damper at work its curves, those without it thin, and how far it turns its control", async () => {
  const { responseData, responseSvg, responseLines, responseFile, damperText, withDamper } = await response();
  const [plain, damped] = [result("gust"), result("damped")];
  const data = withDamper(responseData(plain), damped) as Damped;
  const gust = { name: "gust v", step: 1, doublet: null };
  const picked = ["v", "r", "phi"];
  const { svg, points } = responseSvg(data, picked, SIZE, gust) as Drawn;
  const { time, own } = plots(svg);
  assert.deepStrictEqual(
    own.map((p) => p.name),
    ["gust v", "rudder (damper)", "v", "r (rad/s)", "phi (rad)"],
  );
  const curves = [...svg.matchAll(/<path class="response ([^"]+)" d="M ([^"]*)"\/>/g)].map((m) => ({
    style: m[1],
    at: m[2].split(" L ").map((c) => c.split(" ").map(Number)),
  }));
  assert.deepStrictEqual(
    curves.map((c) => c.style),
    ["input", "input", "without c4", "c4", "without c6", "c6", "without c7", "c7"],
  );
  /** Curve `j` is `values` by the ticks of plot `plot`. */
  const same = (j: number, plot: number, values: (number | null)[]) => {
    assert.strictEqual(curves[j].at.length, values.length);
    const span = Math.max(...values.map((v) => Math.abs(v ?? NaN)));
    assert.ok(span > 0);
    for (const [k, [x, y]] of curves[j].at.entries()) {
      near(time(x), data.time[k], 0.02, `curve ${j} at ${k}`);
      near(own[plot].value(y), values[k] as number, 0.05 * span, `curve ${j} ${k}`);
    }
  };
  same(1, 1, damped.series.damper);
  for (const [i, name] of picked.entries()) {
    assert.notDeepStrictEqual(plain.series[name], damped.series[name]);
    same(2 + 2 * i, 2 + i, plain.series[name]);
    same(3 + 2 * i, 2 + i, damped.series[name]);
    // The points for the mouse are those with the damper.
    const its = points.filter((p) => data.states[p.state].name === name);
    assert.deepStrictEqual(
      its.map((p) => [p.x, p.y].map((v) => Number(v.toFixed(2)))),
      curves[3 + 2 * i].at,
    );
  }
  const [k, r] = [30, data.states.findIndex((s) => s.name === "r")];
  const words = (v: number | null) => String(Number((v as number).toPrecision(5)));
  assert.deepStrictEqual(responseLines(data, { state: r, k }), [
    `r ${words(damped.series.r[k])} rad/s`,
    `without the damper ${words(plain.series.r[k])} rad/s`,
    "at 1.5 s",
  ]);
  const moved = damped.series.damper as number[];
  const most = moved.reduce((m, v, j) => (Math.abs(v) > Math.abs(moved[m]) ? j : m), 0);
  assert.ok(most > 0);
  const said = damperText(data);
  assert.strictEqual(
    said,
    `rudder by minus -20 times r, washout 1 s: at most ${words(Math.abs(moved[most]))} degrees, ` +
      `at ${words(data.time[most])} s; the thin lines are without it`,
  );
  // The saved picture says it too.
  const file = responseFile(data, ["r"], SIZE, gust, { heading: "bd", notes: [] }) as string;
  assert.ok(file.includes(`>${said}</text>`) && file.includes(".without { stroke-width: 0.75; }"));
  assert.ok(
    !(responseFile(responseData(plain), ["r"], SIZE, gust, { heading: "bd", notes: [] }) as string).includes("damper"),
  );
});

test("T3357: a damper that has nothing to do, and an answer that does not go with the plot", async () => {
  const { responseData, responseSvg, damperText, withDamper } = await response();
  const made = (r: number[], more: object) => ({ series: { t: [0, 1, 2], w: [0, 1, 2], r, ...more } });
  const damper = { control: "fin", state: "r_deg", gain: 0.5 };
  const base = responseData(made([0, 1e-17, 2e-17], {})) as Data;
  // The state it feels only moves by rounding, and so would the damper.
  const idle = withDamper(base, { ...made([0, 2e-17, 0], { damper: [0, 1e-17, 0] }), damper }) as Damped;
  assert.deepStrictEqual(idle.damper, { ...damper, state: "r", still: true, moved: [0, 0, 0] });
  assert.strictEqual(
    damperText(idle),
    "fin by minus 0.5 times r: this input does not move r, so the damper does nothing",
  );
  assert.deepStrictEqual(
    idle.states.map((s) => [s.name, s.still, s.damped]),
    [
      ["w", false, [0, 1, 2]],
      ["r", true, [0, 0, 0]],
    ],
  );
  assert.doesNotMatch((responseSvg(idle, ["w", "r"], SIZE, ELEVATOR) as Drawn).svg, /NaN|Infinity|undefined/);
  // One that the damper itself sets moving is drawn.
  const set = withDamper(base, { ...made([0, 1, 2], { damper: [0, -0.5, -1] }), damper }) as Damped;
  assert.deepStrictEqual([set.states[1].still, set.damper.moved], [false, [0, -0.5, -1]]);
  assert.match(damperText(set), /at most 1 degrees, at 2 s/);

  assert.strictEqual(damperText(base), "");
  for (const other of [
    null,
    undefined,
    made([0, 1, 2], {}),
    { series: { t: [0, 1], r: [0, 1], damper: [0, 1] }, damper },
    { series: { t: [0, 1, 3], r: [0, 1, 1], damper: [0, 1, 1] }, damper },
  ]) {
    assert.strictEqual(withDamper(base, other), base, JSON.stringify(other));
  }
  assert.strictEqual(withDamper(null, { ...made([0, 1, 2], { damper: [0, 1, 2] }), damper }), null);
});
