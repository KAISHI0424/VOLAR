// T138: the 3D panel coloured by a run (media/geometry-scene.js): vanilla's
// per-panel colours by strip cl (geometry snapshot
// crates/volar-lsp/tests/geometry/vanilla.avl.json, run fixture
// crates/volar-lsp/tests/run/vanilla-strips.json), and the orientation
// triad against the camera's own basis.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { pathToFileURL } from "url";
import { USUAL_FACTOR, resultWithMargins, type RunAnswer } from "../commands/report";

type Vec = number[];
interface Scene {
  panelValues(g: unknown, r: unknown, q: string): { min: number; max: number; values: number[][] } | null;
  panelColours(panels: unknown[], values: number[], map: string, min: number, max: number): number[];
  triadAxes(az: number, el: number): { x: Vec; y: Vec; z: Vec };
  panelOfTriangle(panels: unknown[], face: number): number;
  drawnQuads(s: unknown): unknown[];
  panelChanges(
    g: unknown,
    r: unknown,
    other: unknown,
    q: string,
  ): { min: number; max: number; values: number[][]; apart: string[] } | null;
  apartNotes(apart: string[]): string[];
  panelLabel(
    g: unknown,
    r: unknown,
    q: string,
    index: number,
    panel: number,
    other?: unknown,
    lower?: boolean,
  ): string | null;
  changeTitle(q: string): string;
  legendTitle(q: string): string;
  factorNotes(q: string, result: unknown, before?: unknown): string[];
  pressureNotes(q: string, data: unknown): string[];
  stallNotes(q: string, data: unknown, result?: unknown): string[];
  madeUpHatches(
    geometry: unknown,
    result: unknown,
    leftOut?: (surface: number) => boolean,
  ): { strips: number; lines: number[] };
  seesLower(normal: number[], direction: number[]): boolean;
  quadTriangles(quads: unknown[]): number[];
  aboutZero(q: string): boolean;
  autoRange(q: string, max: number): { mode: string; min?: number; max?: number };
  QUANTITIES: Record<string, string>;
  stripOfPanel(g: unknown, index: number, panel: number): { surface: number; strip: number } | null;
  stripOutline(g: unknown, index: number, strip: number): number[];
  stripCentre(g: unknown, index: number, strip: number): number[] | null;
  vortexOutline(g: unknown, index: number, strip: number, vortex: number): number[];
  stripSize(g: unknown, index: number, strip: number): number;
  zoomedDistance(size: number, distance: number, fovDeg?: number): number;
  STRIP_SHARE: number;
  easedTargets(from: number[], to: number[], steps?: number): number[][];
  TURN_FRAMES: number;
  inView(
    p: number[],
    view: { target: number[]; distance: number; azimuth: number; elevation: number },
    fov?: number,
    aspect?: number,
  ): boolean;
  orbitPosition(t: Vec, d: number, az: number, el: number): Vec;
  VIEWS: Record<string, { azimuth: number; elevation: number }>;
  viewForKey(key: string): string | null;
  VIEW_KEYS: Record<string, string>;
  keyStep(key: string, shift?: boolean): { move: string; azimuth: number; elevation: number; zoom: number } | null;
  steppedView(
    v: { azimuth: number; elevation: number; distance: number },
    step: { azimuth: number; elevation: number; zoom: number },
  ): { azimuth: number; elevation: number; distance: number };
  MAX_ELEVATION: number;
  KEYS_HELP: string;
  ZOOM_LIMIT: number;
  clampedDistance(d: number, framed: number): number;
  PAN_LIMIT: number;
  clampedTarget(target: unknown[], bounds: { min: number[]; max: number[] } | null): number[];
}
interface Surface {
  name: string;
  image: boolean;
  spanwise: number;
  chordwise: number;
  panels: unknown[];
}

const ROOT = path.resolve(__dirname, "..", "..");
const CRATE = path.resolve(ROOT, "..", "..", "crates", "volar-lsp", "tests");
const json = (p: string) => JSON.parse(fs.readFileSync(p, "utf8"));

async function scene(): Promise<Scene> {
  return (await import(pathToFileURL(path.join(ROOT, "media", "geometry-scene.js")).href)) as Scene;
}

test("vanilla coloured by strip cl, exact", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const r = json(path.join(CRATE, "run", "vanilla-strips.json"));
  const v = s.panelValues(g, r, "cl");
  assert.ok(v);
  assert.strictEqual(v.min, -0.09183646212004226);
  assert.strictEqual(v.max, 1.3234354070366574);
  const hex = (c: number[], o: number) =>
    "#" +
    [0, 1, 2]
      .map((j) =>
        Math.round(c[o + j] * 255)
          .toString(16)
          .padStart(2, "0"),
      )
      .join("");
  const lines = (g.surfaces as Surface[]).map((f, i) => {
    const c = s.panelColours(f.panels, v.values[i], "rainbow", v.min, v.max);
    assert.strictEqual(c.length, f.panels.length * 18, f.name);
    // Every panel of a strip has its strip's colour.
    for (let k = 0; k < f.panels.length; k++) {
      assert.strictEqual(hex(c, k * 18), hex(c, Math.floor(k / f.chordwise) * f.chordwise * 18));
    }
    const strips = Array.from({ length: f.spanwise }, (_, k) => hex(c, k * f.chordwise * 18));
    return `${f.name}${f.image ? " (image)" : ""}: ${strips.join(" ")}`;
  });
  assert.deepStrictEqual(lines, [
    "Wing: #ff0000 #ff2500 #ff2200 #ff1b00 #ff1400 #ff1200 #ff1a00 #ff3100 #ff6600 #ffd500 #58ff00 #00fff5",
    "Wing (YDUP) (image): #ff0000 #ff2500 #ff2200 #ff1b00 #ff1400 #ff1200 #ff1a00 #ff3100 #ff6600 #ffd500 #58ff00 #00fff5",
    "H-stab: #0000ff #00e6ff #00ff04 #5fff00 #11ff00 #00fff8",
    "H-stab (YDUP) (image): #0000ff #00e6ff #00ff04 #5fff00 #11ff00 #00fff8",
    "V-stab: #0042ff #0042ff #0042ff #0042ff #0042ff",
  ]);
});

// T1691: Delta Cp per panel (crates/volar-lsp/tests/run/vanilla-dcp.json):
// each panel takes its own vortex's value, on the blue-white-red map over a
// range symmetric about zero.
test("vanilla coloured by Delta Cp per panel, exact", async () => {
  const s = await scene();
  const legend = (await import(pathToFileURL(path.join(ROOT, "media", "legend.js")).href)) as {
    colourRange(min: number, max: number, setting: unknown): { min: number; max: number };
  };
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const r = json(path.join(CRATE, "run", "vanilla-dcp.json"));
  const v = s.panelValues(g, r, "dcp");
  assert.ok(v);
  // Each panel's value is its vortex's, in the strip's order.
  (g.surfaces as Surface[]).forEach((f, i) => {
    for (let k = 0; k < f.panels.length; k++) {
      const strip = r.cases[0].surfaces[i].strips[Math.floor(k / f.chordwise)];
      assert.strictEqual(v.values[i][k], strip.dcp[k % f.chordwise]);
    }
  });
  assert.strictEqual(v.values.flat().length, 294);
  assert.strictEqual(v.min, -2.41534169087384);
  assert.strictEqual(v.max, 4.5248824531020615);
  const range = legend.colourRange(v.min, v.max, { mode: "symmetric" });
  assert.strictEqual(range.min, -range.max);
  const hex = (c: number[], o: number) =>
    "#" +
    [0, 1, 2]
      .map((j) =>
        Math.round(c[o + j] * 255)
          .toString(16)
          .padStart(2, "0"),
      )
      .join("");
  // The first strip of each surface, front to back.
  const lines = (g.surfaces as Surface[]).map((f, i) => {
    const c = s.panelColours(f.panels, v.values[i], "blue-white-red", range.min, range.max);
    assert.strictEqual(c.length, f.panels.length * 18, f.name);
    const first = Array.from({ length: f.chordwise }, (_, k) => hex(c, k * 18));
    return `${f.name}${f.image ? " (image)" : ""}: ${first.join(" ")}`;
  });
  assert.deepStrictEqual(lines, [
    "Wing: #ff1010 #ff7e7e #ffa2a2 #ffb7b7 #ffc7c7 #ffd3d3 #ffdfdf #fff0f0",
    "Wing (YDUP) (image): #ff1010 #ff7e7e #ffa2a2 #ffb7b7 #ffc7c7 #ffd3d3 #ffdfdf #fff0f0",
    "H-stab: #7777ff #e1e1ff #fffdfd #ffeeee #ffdddd #fff3f3",
    "H-stab (YDUP) (image): #7777ff #e1e1ff #fffdfd #ffeeee #ffdddd #fff3f3",
    "V-stab: #ffffff #ffffff #ffffff #ffffff #ffffff #ffffff",
  ]);
  // A run without Delta Cp (no --elements) has nothing to colour by it.
  assert.strictEqual(s.panelValues(g, json(path.join(CRATE, "run", "vanilla-strips.json")), "dcp"), null);
});

// T3648: the pressures on both sides (crates/volar-lsp/tests/run/vanilla-pressures.json):
// each panel its own vortex's, their difference its Delta Cp, red for pressure
// and blue for suction; grey where there is none, and the colour scale says so.
test("vanilla coloured by the pressure on either side, exact", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const r = json(path.join(CRATE, "run", "vanilla-pressures.json"));
  const loads = s.panelValues(g, json(path.join(CRATE, "run", "vanilla-dcp.json")), "dcp");
  const [upper, lower] = ["cp_upper", "cp_lower"].map((q) => s.panelValues(g, r, q));
  assert.ok(upper && lower && loads);
  let panels = 0;
  (g.surfaces as Surface[]).forEach((f, i) => {
    for (let k = 0; k < f.panels.length; k++) {
      const { pressure } = r.cases[0].surfaces[i].strips[Math.floor(k / f.chordwise)];
      const v = k % f.chordwise;
      assert.deepStrictEqual([upper.values[i][k], lower.values[i][k]], [pressure.upper[v], pressure.lower[v]]);
      assert.ok(Math.abs(pressure.lower[v] - pressure.upper[v] - loads.values[i][k]) < 1e-12);
      panels++;
    }
  });
  assert.strictEqual(panels, 294);
  for (const v of [upper, lower]) {
    assert.deepStrictEqual([v.min, v.max], [Math.min(...v.values.flat()), Math.max(...v.values.flat())]);
  }
  // The wing sucks on its upper side at the nose: blue.
  assert.ok(upper.values[0][0] < -1);
  const colour = (values: number[]) =>
    s.panelColours(g.surfaces[0].panels, values, "blue-white-red", -5, 5).slice(0, 3);
  const [red, green, blue] = colour(upper.values[0]);
  assert.ok(blue === 1 && red < 0.9 && green < 0.9);
  const label = (q: string, k: number) => s.panelLabel(g, r, q, 0, k);
  const text = (x: number) => String(Number(x.toPrecision(5)));
  assert.strictEqual(label("cp_upper", 9), `Wing, strip 2, vortex 2: Cp upper side ${text(upper.values[0][9])}`);
  assert.strictEqual(label("cp_lower", 9), `Wing, strip 2, vortex 2: Cp lower side ${text(lower.values[0][9])}`);
  assert.deepStrictEqual(s.pressureNotes("cp_upper", upper), []);
  assert.deepStrictEqual(s.panelChanges(g, r, r, "cp_upper")?.apart, []);

  // A strip without numbers, as the program writes them.
  const some = structuredClone(r);
  const bare = some.cases[0].surfaces[0].strips[0].pressure;
  bare.upper = bare.upper.map(() => "NaN");
  const now = s.panelValues(g, some, "cp_upper");
  assert.ok(now);
  const none = "no pressure (volar pressures says why)";
  assert.deepStrictEqual(colour(now.values[0]), [128 / 255, 128 / 255, 128 / 255]);
  assert.strictEqual(s.panelLabel(g, some, "cp_upper", 0, 0), `Wing, strip 1, vortex 1: Cp upper side: ${none}`);
  assert.strictEqual(s.panelLabel(g, some, "cp", 0, 0), `Wing, strip 1, vortex 1: Cp upper side: ${none}`);
  // With a run to compare with, whose strip has them.
  const was = { label: "case 2", result: r };
  assert.strictEqual(s.panelLabel(g, some, "cp_upper", 0, 0, was), `Wing, strip 1, vortex 1: Cp upper side: ${none}`);
  const back = s.panelLabel(g, r, "cp_upper", 0, 0, { label: "case 2", result: some });
  assert.strictEqual(back, label("cp_upper", 0), "no change from none");
  assert.deepStrictEqual(s.pressureNotes("cp_upper", now), ["Grey: no pressure (volar pressures says why)"]);
  assert.deepStrictEqual(s.pressureNotes("cp_lower", s.panelValues(g, some, "cp_lower")), []);
  assert.deepStrictEqual(s.pressureNotes("dcp", now), []);
  // Fewer vortices along the chord than the other run: another surface.
  const finer = structuredClone(r);
  finer.cases[0].surfaces[2].strips[0].pressure.upper.push(0);
  assert.deepStrictEqual(s.panelChanges(g, r, finer, "cp_upper")?.apart, ["H-stab"]);
  // A model that has none, and a run without them, have nothing to colour by.
  for (const f of some.cases[0].surfaces) {
    f.strips.forEach((t: { pressure: unknown }) => (t.pressure = null));
  }
  assert.strictEqual(s.panelValues(g, some, "cp_upper"), null);
  assert.strictEqual(s.panelValues(g, json(path.join(CRATE, "run", "vanilla-dcp.json")), "cp_lower"), null);
});

// T3649: of the two sides the one that the camera sees.
test("vanilla coloured by the pressure on the side seen", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const r = json(path.join(CRATE, "run", "vanilla-pressures.json"));
  type Values = { min: number; max: number; values: number[][]; lower?: number[][] } | null;
  const of = (q: string, result: unknown = r): Values => s.panelValues(g, result, q);
  const [both, upper, lower] = [of("cp"), of("cp_upper"), of("cp_lower")];
  assert.ok(both && upper && lower);
  assert.deepStrictEqual([both.values, both.lower], [upper.values, lower.values]);
  assert.deepStrictEqual([both.min, both.max], [Math.min(upper.min, lower.min), Math.max(upper.max, lower.max)]);
  for (const q of ["cl", "dcp", "cp_upper"]) {
    assert.strictEqual(of(q)?.lower, undefined, q);
  }
  // From above, a ray meets the upper side of the wing, its image and the tail; from below the lower one.
  (g.surfaces as Surface[]).slice(0, 4).forEach((f) => {
    const t = s.quadTriangles(f.panels);
    assert.strictEqual(t.length, 18 * f.panels.length);
    for (let k = 0; k < t.length; k += 9) {
      const edge = (n: number) => [0, 1, 2].map((i) => t[k + 3 * n + i] - t[k + i]);
      const [a, b] = [edge(1), edge(2)];
      const normal = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
      assert.strictEqual(s.seesLower(normal, [0, 0, -1]), false, `${f.name} ${k}`);
      assert.strictEqual(s.seesLower(normal, [0, 0, 1]), true, `${f.name} ${k}`);
    }
  });
  const label = (q: string, below?: boolean) => s.panelLabel(g, r, q, 0, 9, null, below);
  assert.strictEqual(label("cp"), label("cp_upper"));
  assert.strictEqual(label("cp", true), label("cp_lower"));
  assert.strictEqual(label("cl", true), label("cl"));
  // The change from another run, each side its own.
  const more = structuredClone(r);
  const { pressure } = more.cases[0].surfaces[0].strips[0];
  pressure.lower = pressure.lower.map((x: number) => x + 0.5);
  const change = s.panelChanges(g, more, r, "cp") as (Values & { apart: string[] }) | null;
  assert.ok(change?.lower);
  assert.deepStrictEqual([change.min, change.values[0][0], change.apart], [0, 0, []]);
  assert.ok(Math.abs(change.lower[0][0] - 0.5) < 1e-15 && Math.abs(change.max - 0.5) < 1e-15);
  // A strip without numbers on the lower side alone; and a run without pressures.
  pressure.lower = pressure.lower.map(() => "NaN");
  assert.deepStrictEqual(s.pressureNotes("cp", of("cp", more)), ["Grey: no pressure (volar pressures says why)"]);
  assert.deepStrictEqual(s.pressureNotes("cp", both), []);
  assert.strictEqual(of("cp", json(path.join(CRATE, "run", "vanilla-dcp.json"))), null);
});

// T2940: b737 case 1 at Mach 0.7 (crates/volar-lsp/tests/run/b737-critical.json,
// checked against `volar solve --critical-mach` in crates/volar-cli/tests/lsp_run.rs),
// on a geometry of its strips with 2 panels each.
test("b737 coloured by M - Mcr per strip, exact", async () => {
  const s = await scene();
  const r = json(path.join(CRATE, "run", "b737-critical.json")).result;
  interface Strip {
    number: number;
    mcr: number | null;
  }
  const c = r.cases[0] as { state: { Mach: number }; critical_mach_strips: number[]; surfaces: { strips: Strip[] }[] };
  const quad = [0, 1, 2, 3].map((k) => [k, k * k, 0]);
  const g = {
    surfaces: c.surfaces.map((f) => ({
      spanwise: f.strips.length,
      chordwise: 2,
      panels: f.strips.flatMap(() => [quad, quad]),
    })),
  };
  const v = s.panelValues(g, r, "m_mcr");
  assert.ok(v);
  assert.deepStrictEqual(
    v.values,
    c.surfaces.map((f) => f.strips.flatMap((t) => [0.7 - Number(t.mcr), 0.7 - Number(t.mcr)])),
  );
  const range = s.autoRange("m_mcr", v.max);
  assert.deepStrictEqual(range, { mode: "fixed", min: -v.max, max: v.max });
  // Red (more red than blue) are exactly the strips past it.
  const red = c.surfaces.flatMap((f, i) => {
    const rgb = s.panelColours(g.surfaces[i].panels, v.values[i], "blue-white-red", -v.max, v.max);
    return f.strips.filter((_, j) => rgb[j * 36] > rgb[j * 36 + 2]).map((t) => t.number);
  });
  assert.deepStrictEqual(red, c.critical_mach_strips);
  // Nothing at Mach 0, and nothing where a strip has no critical Mach number.
  c.surfaces[0].strips[0].mcr = null;
  assert.ok(Number.isNaN(s.panelValues(g, r, "m_mcr")?.values[0][0]));
  const wing = { surfaces: g.surfaces.map((f) => ({ ...f, name: "Wing" })) };
  assert.strictEqual(s.panelLabel(wing, r, "m_mcr", 0, 0), "Wing, strip 1: M - Mcr: no critical Mach number");
  c.state.Mach = 0;
  assert.strictEqual(s.panelValues(g, r, "m_mcr"), null);
  // The auto range: at least the 0.05 a strip is "near" within.
  assert.deepStrictEqual(s.autoRange("m_mcr", -0.3), { mode: "fixed", min: -0.05, max: 0.05 });
  assert.deepStrictEqual(s.autoRange("dcp", 2), { mode: "symmetric" });
  assert.deepStrictEqual(s.autoRange("cl", 2), { mode: "auto" });
  assert.deepStrictEqual(Object.keys(s.QUANTITIES).filter(s.aboutZero), [
    ...["dcp", "cp_upper", "cp_lower", "cp", "m_mcr"],
    "stall",
  ]);
});

// T3654: how far each strip is past stall, from the answer's `decambered`.
test("T3701: the strips on made-up polars are hatched, on the surfaces that are drawn", async () => {
  const s = await scene();
  // A strip from y to y + 1 with a chord of 8 that starts at x = y.
  const quad = (y: number) => [
    [y, y, 0],
    [y + 1, y + 1, 0],
    [y + 9, y + 1, 0],
    [y + 8, y, 0],
  ];
  const strips = (marks: boolean[]) => marks.map((m) => (m ? { made_up: true } : {}));
  const run = (...marks: boolean[][]) => ({ cases: [{ surfaces: marks.map((m) => ({ strips: strips(m) })) }] });
  const g = { surfaces: [{ strips: [quad(0), quad(1)] }, { strips: [quad(4), [[NaN, 0, 0], ...quad(5).slice(1)]] }] };
  const all = s.madeUpHatches(g, run([false, true], [true, true]));
  assert.strictEqual(all.strips, 2, "one has no place");
  const lines = Array.from({ length: all.lines.length / 6 }, (_, k) => all.lines.slice(6 * k, 6 * k + 6));
  assert.strictEqual(lines.length, 16);
  for (const [n, y] of [1, 4].entries()) {
    lines.slice(8 * n, 8 * n + 8).forEach((line, k) => {
      assert.deepStrictEqual(line, [y + k, y, 0, y + 1 + k + 1, y + 1, 0], `strip at ${y}, line ${k}`);
    });
  }
  // A hidden surface's are not drawn, nor any without a mark, a run or a geometry.
  const second = s.madeUpHatches(g, run([false, true], [true, true]), (n: number) => n === 0);
  assert.deepStrictEqual([second.strips, second.lines], [1, all.lines.slice(48)]);
  for (const [geometry, result] of [
    [g, run([false, false], [false, false])],
    [g, null],
    [null, run([true])],
  ] as const) {
    assert.deepStrictEqual(s.madeUpHatches(geometry, result), { strips: 0, lines: [] });
  }
});

test("the strips' angles past stall", async () => {
  const s = await scene();
  const strip = (number: number) => ({ number, cl: 1 });
  const result = { cases: [{ surfaces: [{ name: "Wing", strips: [strip(1), strip(2)] }, { strips: [strip(3)] }] }] };
  const on = (margins: (number | null)[]) => ({ strips: margins.map((margin, k) => ({ strip: k + 1, margin })) });
  const answer = (decambered: unknown) =>
    resultWithMargins({ schema: 1, ok: true, result, error: null, stale: false, decambered } as RunAnswer);
  const quad = [0, 1, 2, 3].map((k) => [k, k * k, 0]);
  const g = {
    surfaces: [2, 1].map((n) => ({ spanwise: n, chordwise: 2, panels: Array.from({ length: 2 * n }, () => quad) })),
  };
  const v = s.panelValues(g, answer(on([-3, 1.5, null])), "stall");
  assert.deepStrictEqual(v?.values, [
    [3, 3, -1.5, -1.5],
    [NaN, NaN],
  ]);
  assert.deepStrictEqual(s.autoRange("stall", 3), { mode: "fixed", min: -3, max: 3 });
  assert.deepStrictEqual(s.autoRange("stall", -8), { mode: "fixed", min: -2, max: 2 });
  assert.deepStrictEqual(s.stallNotes("stall", v), ["Grey: no section polar"]);
  assert.deepStrictEqual(s.stallNotes("cl", v), []);
  assert.deepStrictEqual(s.stallNotes("stall", { values: [[1]] }), []);
  // T3658: strips whose polar is made up at their angle.
  const madeUp = (strips: number[]) => answer({ ...on([-3, 1.5, null]), made_up: strips });
  assert.deepStrictEqual(s.stallNotes("stall", v, madeUp([])), ["Grey: no section polar"]);
  assert.deepStrictEqual(s.stallNotes("stall", { values: [[1]] }, madeUp([2])), ["Hatched: 1 strip on made-up polars"]);
  const both = ["Grey: no section polar", "Hatched: 2 strips on made-up polars"];
  assert.deepStrictEqual(s.stallNotes("stall", v, madeUp([1, 2])), both);
  assert.deepStrictEqual(s.stallNotes("cl", v, madeUp([1, 2])), []);
  // T3719: a strip's label has its margin as the table does, and says when its polar is made up there.
  const named = { surfaces: g.surfaces.map((f) => ({ ...f, name: "Wing" })) };
  const hover = (run: unknown, q: string, i: number, panel: number, other: unknown = null) =>
    s.panelLabel(named, run, q, i, panel, other as null);
  const second = madeUp([2]);
  assert.strictEqual(hover(second, "stall", 0, 0), "Wing, strip 1: Angle past stall 3, stall margin -3 deg");
  const past = "Wing, strip 2: Angle past stall -1.5";
  assert.strictEqual(hover(second, "stall", 0, 3), `${past}, stall margin 1.5 deg, on a made-up polar`);
  assert.strictEqual(hover(madeUp([]), "stall", 0, 3), `${past}, stall margin 1.5 deg`);
  assert.strictEqual(hover(second, "stall", 1, 1), "Wing, strip 3: Angle past stall: no section polar");
  const was = { label: "case 2", result: answer(on([1, 2, null])) };
  const moved = `${past} (+0.5 from case 2), stall margin 1.5 deg, on a made-up polar`;
  assert.strictEqual(hover(second, "stall", 0, 3, was), moved);
  assert.strictEqual(hover(second, "cl", 0, 3), "Wing, strip 2: Strip cl 1");
  // The change from another run; and the run's own numbers stay.
  const change = s.panelChanges(g, answer(on([-3, 1.5, null])), answer(on([1, 2, null])), "stall");
  assert.deepStrictEqual(change?.values[0], [4, 4, 0.5, 0.5]);
  assert.deepStrictEqual(s.panelValues(g, answer(on([1, 1, 1])), "cl")?.values, [
    [1, 1, 1, 1],
    [1, 1],
  ]);
  assert.deepStrictEqual(Object.keys(result.cases[0].surfaces[0].strips[0]), ["number", "cl"]);
  // Without polars the answer's result as it is, and nothing to colour by.
  for (const none of [null, undefined, {}, on([null, null, null])]) {
    assert.strictEqual(s.panelValues(g, answer(none), "stall"), null);
  }
  assert.strictEqual(answer(null), result);
  assert.strictEqual(resultWithMargins(null), undefined);
});

test("a run that doesn't match the geometry colours nothing", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const r = json(path.join(CRATE, "run", "vanilla-strips.json"));
  const fewer = { cases: [{ surfaces: r.cases[0].surfaces.slice(1) }] };
  assert.strictEqual(s.panelValues(g, fewer, "cl"), null);
  const short = structuredClone(r);
  short.cases[0].surfaces[0].strips.pop();
  assert.strictEqual(s.panelValues(g, short, "cl"), null);
  assert.strictEqual(s.panelValues(g, null, "cl"), null);
  assert.strictEqual(s.panelValues(g, r, "no_such_key"), null);
});

/** The camera basis from its position and target, as three.js's lookAt builds it with z up. */
function cameraBasis(s: Scene, az: number, el: number) {
  const p = s.orbitPosition([0, 0, 0], 1, az, el);
  const f = p.map((x) => -x);
  const cross = (a: Vec, b: Vec) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const unit = (a: Vec) => a.map((x) => x / Math.hypot(...a));
  const right = unit(cross(f, [0, 0, 1]));
  const up = cross(right, unit(f));
  return { right, up };
}

test("the triad's axes follow the camera rotation", async () => {
  const s = await scene();
  for (let az = -3; az <= 3; az += 0.7) {
    for (let el = -1.4; el <= 1.4; el += 0.35) {
      const t = s.triadAxes(az, el);
      const { right, up } = cameraBasis(s, az, el);
      (["x", "y", "z"] as const).forEach((k, i) => {
        assert.ok(Math.abs(t[k][0] - right[i]) < 1e-12, `${k} right at ${az}, ${el}`);
        assert.ok(Math.abs(t[k][1] - up[i]) < 1e-12, `${k} up at ${az}, ${el}`);
      });
    }
  }
  const round = (v: Vec) => v.map((x) => Math.round(x * 1e4) / 1e4 + 0);
  const at = (name: string) => {
    const v = s.VIEWS[name];
    const t = s.triadAxes(v.azimuth, v.elevation);
    return { x: round(t.x), y: round(t.y), z: round(t.z) };
  };
  // Front: looking aft at the nose, y (right wing) to the screen's left, z up.
  assert.deepStrictEqual(at("front"), { x: [0, 0], y: [-1, 0], z: [0, 1] });
  // Top: nose up the screen, y to the right.
  assert.deepStrictEqual(at("top"), { x: [0, -1], y: [1, 0], z: [0, 0] });
  // Side: from the left, nose to the left, z up.
  assert.deepStrictEqual(at("side"), { x: [1, 0], y: [0, 0], z: [0, 1] });
});

// T1644: the hover label of a panel (the panels of a strip are consecutive,
// `chordwise` of them: vanilla's wing has 8, the tails 6).
test("vanilla's hover labels, exact against the strip fixture", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const r = json(path.join(CRATE, "run", "vanilla-strips.json"));
  const label = (i: number, k: number, q = "cl", run: unknown = r) => s.panelLabel(g, run, q, i, k);
  // Wing root (strip 1) and tip (strip 12, its last panel), the H-stab's
  // third strip, the fin's top strip (a lift that is rounding noise).
  assert.strictEqual(label(0, 0), "Wing, strip 1: Strip cl 1.3234");
  assert.strictEqual(label(0, 7), "Wing, strip 1: Strip cl 1.3234");
  assert.strictEqual(label(0, 95), "Wing, strip 12: Strip cl 0.27654");
  assert.strictEqual(label(2, 13), "H-stab, strip 3: Strip cl 0.61084");
  assert.strictEqual(label(4, 29), "V-stab, strip 5: Strip cl 1.9325e-17");
  assert.strictEqual(label(1, 40), "Wing (YDUP), strip 6: Strip cl 1.2978");
  assert.strictEqual(label(2, 13, "c_cl"), "H-stab, strip 3: Strip c cl / Cref 0.36633");
  // The run's own strip numbers when it has them.
  const numbered = JSON.parse(JSON.stringify(r));
  numbered.cases[0].surfaces[2].strips[2].number = 27;
  assert.strictEqual(label(2, 13, "cl", numbered), "H-stab, strip 27: Strip cl 0.61084");
  // Without a run, or with one that doesn't match: the name and strip only.
  assert.strictEqual(label(2, 13, "cl", null), "H-stab, strip 3");
  const fewer = JSON.parse(JSON.stringify(r));
  fewer.cases[0].surfaces.pop();
  assert.strictEqual(label(0, 95, "cl", fewer), "Wing, strip 12");
  // No such panel or surface.
  assert.strictEqual(label(0, 96), null);
  assert.strictEqual(label(0, -1), null);
  assert.strictEqual(label(0, 1.5), null);
  assert.strictEqual(label(5, 0), null);
  assert.strictEqual(s.panelLabel(null, r, "cl", 0, 0), null);
});

// T1693: with Delta Cp the label names the panel's chordwise vortex.
test("vanilla's Delta Cp hover labels name the vortex, exact", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const r = json(path.join(CRATE, "run", "vanilla-dcp.json"));
  const label = (i: number, k: number, q = "dcp") => s.panelLabel(g, r, q, i, k);
  const dcp = (i: number, j: number, v: number) =>
    String(Number(r.cases[0].surfaces[i].strips[j].dcp[v].toPrecision(5)));
  assert.strictEqual(label(0, 0), `Wing, strip 1, vortex 1: Delta Cp ${dcp(0, 0, 0)}`);
  assert.strictEqual(label(0, 0), "Wing, strip 1, vortex 1: Delta Cp 4.2493");
  assert.strictEqual(label(0, 7), `Wing, strip 1, vortex 8: Delta Cp ${dcp(0, 0, 7)}`);
  assert.strictEqual(label(0, 95), `Wing, strip 12, vortex 8: Delta Cp ${dcp(0, 11, 7)}`);
  assert.strictEqual(label(2, 12), `H-stab, strip 3, vortex 1: Delta Cp ${dcp(2, 2, 0)}`);
  assert.strictEqual(label(2, 17), `H-stab, strip 3, vortex 6: Delta Cp ${dcp(2, 2, 5)}`);
  // The strip quantities keep their label; a run without Delta Cp gives the strip only.
  assert.strictEqual(label(0, 7, "cl"), "Wing, strip 1");
  assert.strictEqual(
    s.panelLabel(g, json(path.join(CRATE, "run", "vanilla-strips.json")), "dcp", 0, 7),
    "Wing, strip 1",
  );
});

test("T2905: the change from a compared run, panel by panel", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const plots = path.resolve(ROOT, "..", "..", "tests", "data", "plots", "vanilla");
  const [one, two] = [1, 2].map((n) => ({ cases: [json(path.join(plots, `case-${n}.json`)).case] }));
  for (const q of ["cl", "cl_norm", "c_cl"]) {
    const c = s.panelChanges(g, two, one, q);
    assert.ok(c);
    const strips = (r: typeof one, i: number) => r.cases[0].surfaces[i].strips as Record<string, number>[];
    g.surfaces.forEach((f: Surface, i: number) => {
      assert.strictEqual(c.values[i].length, f.panels.length);
      c.values[i].forEach((v, k) => {
        const j = Math.floor(k / f.chordwise);
        assert.strictEqual(v, strips(two, i)[j][q] - strips(one, i)[j][q]);
      });
    });
    assert.deepStrictEqual([c.min, c.max], [Math.min(...c.values.flat()), Math.max(...c.values.flat())]);
    assert.ok(c.min < 0 && c.max > 0, "sideslip loads one wing more and the other less");
    // The other way round it is the negative; from itself nothing.
    const back = s.panelChanges(g, one, two, q);
    assert.deepStrictEqual([back?.min, back?.max], [-c.max, -c.min]);
    const none = s.panelChanges(g, one, one, q);
    assert.deepStrictEqual([none?.min, none?.max], [0, 0]);
  }
  // Case 2's strips have no Delta Cp, and a run before the strips changed is not the geometry's.
  assert.strictEqual(s.panelChanges(g, one, two, "dcp"), null);
  const fewer = JSON.parse(JSON.stringify(two));
  fewer.cases[0].surfaces[0].strips.pop();
  for (const [now, then] of [
    [fewer, one],
    [one, null],
  ]) {
    assert.strictEqual(s.panelChanges(g, now, then, "cl"), null);
  }

  assert.deepStrictEqual(["cl", "cl_norm", "c_cl", "dcp"].map(s.changeTitle), [
    "Change: strip cl",
    "Change: strip cl (normal)",
    "Change: strip c cl / Cref",
    "Change: Delta Cp",
  ]);

  // The hover names the change with its sign.
  const label = (now: unknown, result: unknown) => s.panelLabel(g, now, "cl", 0, 9, { label: "case 2", result });
  const [a, b] = [one, two].map((r) => r.cases[0].surfaces[0].strips[1].cl as number);
  const plain = s.panelLabel(g, one, "cl", 0, 9);
  assert.strictEqual(plain, `Wing, strip 2: Strip cl ${Number(a.toPrecision(5))}`);
  const text = Number((a - b).toPrecision(5));
  assert.strictEqual(label(one, two), `${plain} (${a > b ? "+" : ""}${text} from case 2)`);
  assert.strictEqual(label(two, one)?.includes(` (${b > a ? "+" : ""}${-text} from case 2)`), true);
  assert.strictEqual(label(one, one), `${plain} (0 from case 2)`);
  assert.strictEqual(label(one, fewer), plain);
});

test("the panel a mesh triangle belongs to", async () => {
  const s = await scene();
  const q = [
    [0, 0, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 1, 0],
  ];
  const bad = [
    [0, 0, 0],
    [1, 0, 0],
    [1, Number.NaN, 0],
    [0, 1, 0],
  ];
  const panels = [q, bad, q, q];
  assert.deepStrictEqual(
    [0, 1, 2, 3, 4, 5, 6].map((f) => s.panelOfTriangle(panels, f)),
    [0, 0, 2, 2, 3, 3, -1],
  );
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const wing = (g.surfaces as Surface[])[0].panels;
  assert.strictEqual(s.panelOfTriangle(wing, 0), 0);
  assert.strictEqual(s.panelOfTriangle(wing, 191), 95);
  assert.strictEqual(s.panelOfTriangle(wing, 192), -1);
});

// T1651: the strip a hovered or clicked panel belongs to, and its outline.
test("the strip of a panel and its outline", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  assert.deepStrictEqual(s.stripOfPanel(g, 2, 13), { surface: 2, strip: 2 });
  assert.deepStrictEqual(s.stripOfPanel(g, 0, 95), { surface: 0, strip: 11 });
  assert.deepStrictEqual(s.stripOfPanel(g, 4, 0), { surface: 4, strip: 0 });
  assert.strictEqual(s.stripOfPanel(g, 0, 96), null);
  assert.strictEqual(s.stripOfPanel(g, 9, 0), null);
  // T3104: a surface without vortex elements is drawn by its strips, one of them bad here.
  const note = "surface `H-stab` has no vortex elements";
  const all = g.surfaces as (Surface & { strips: number[][][] })[];
  const strips = all[2].strips.map((q, k) => (k === 1 ? [q[0], [Number.NaN, 0, 0], q[2], q[3]] : q));
  const empty = { ...g, surfaces: all.map((x, i) => (i === 2 ? { ...x, panels: [], strips, noVortices: note } : x)) };
  const drawn = s.drawnQuads(empty.surfaces[2]);
  const hit = (face: number) => s.stripOfPanel(empty, 2, s.panelOfTriangle(drawn, face))?.strip;
  assert.deepStrictEqual([0, 1, 2, 3, 4].map(hit), [0, 0, 2, 2, 3]);
  const last = 2 * (strips.length - 1);
  assert.deepStrictEqual([last - 1, last].map(hit), [strips.length - 1, undefined]);
  assert.strictEqual(s.panelLabel(empty, null, "cl", 2, 2), `H-stab, strip 3: ${note}`);
  assert.strictEqual(s.panelLabel(empty, null, "cl", 2, strips.length), null);
  assert.strictEqual(s.panelLabel(empty, null, "cl", 2, -1), null);
  assert.strictEqual(s.panelLabel(empty, null, "cl", 0, 95), "Wing, strip 12");
  // T4048: a surface that may not be as it was meant, until a run's numbers are there.
  const doubts = ["surface `Wing` is on the right side only", "surface `Wing` is cambered"];
  const half = { ...g, surfaces: all.map((x, i) => (i === 0 ? { ...x, doubts } : x)) };
  const r = json(path.join(CRATE, "run", "vanilla-strips.json"));
  assert.strictEqual(s.panelLabel(half, null, "cl", 0, 95), `Wing, strip 12: ${doubts[0]}: ${doubts[1]}`);
  assert.strictEqual(s.panelLabel(half, null, "cl", 2, 0), "H-stab, strip 1");
  assert.strictEqual(s.panelLabel(half, r, "cl", 0, 95), s.panelLabel(g, r, "cl", 0, 95));
  assert.deepStrictEqual(s.stripOfPanel(empty, 0, 95), { surface: 0, strip: 11 });
  // T1710: a vortex's panel: the 6 of each H-stab strip lie one after the other.
  const panels = (g.surfaces as { panels: number[][][] }[])[2].panels;
  for (let vortex = 0; vortex < 6; vortex++) {
    const lines = s.vortexOutline(g, 2, 2, vortex);
    assert.strictEqual(lines.length, 24);
    assert.deepStrictEqual(lines.slice(0, 3), panels[2 * 6 + vortex][0]);
    assert.deepStrictEqual(s.stripOfPanel(g, 2, 2 * 6 + vortex), { surface: 2, strip: 2 });
  }
  for (const [surface, strip, vortex] of [
    [2, 2, 6],
    [2, 2, -1],
    [2, 99, 0],
    [9, 0, 0],
  ]) {
    assert.deepStrictEqual(s.vortexOutline(g, surface, strip, vortex), []);
  }
  // H-stab strip 3's outline: its strip quad's four edges (8 points, 24
  // numbers), which enclose its 6 chordwise panels' corners.
  const outline = s.stripOutline(g, 2, 2);
  assert.strictEqual(outline.length, 24);
  const quad = (g.surfaces as { strips: number[][][] }[])[2].strips[2];
  for (const corner of quad) {
    const found = [0, 1, 2, 3, 4, 5, 6, 7].some((k) => [0, 1, 2].every((j) => outline[k * 3 + j] === corner[j]));
    assert.ok(found, JSON.stringify(corner));
  }
});

// T1657: a results row turns the 3D camera to its strip when that strip is out of view.
test("the middle of a strip and whether a point shows in the camera", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const quad = (g.surfaces as { strips: number[][][] }[])[2].strips[2];
  const c = s.stripCentre(g, 2, 2);
  assert.ok(c !== null);
  for (let k = 0; k < 3; k++) {
    assert.strictEqual(c[k], (quad[0][k] + quad[1][k] + quad[2][k] + quad[3][k]) / 4);
  }
  assert.strictEqual(s.stripCentre(g, 2, 99), null);
  assert.strictEqual(s.stripCentre(g, 9, 0), null);
  // Four cameras 10 from the origin looking at it (fov 40, so the half
  // height at the origin is 10 tan 20 = 3.64): from the nose, from the
  // right, from above (nearly) and from behind.
  const at = (azimuth: number, elevation: number, target = [0, 0, 0]) => ({ target, distance: 10, azimuth, elevation });
  const nose = at(0, 0);
  assert.strictEqual(s.inView([0, 0, 0], nose), true);
  assert.strictEqual(s.inView([0, 3.5, 0], nose), true, "inside the right edge");
  assert.strictEqual(s.inView([0, 3.8, 0], nose), false, "past the right edge");
  assert.strictEqual(s.inView([0, 3.8, 0], nose, 40, 2), true, "a wide panel shows it");
  assert.strictEqual(s.inView([0, 0, 3.8], nose, 40, 2), false, "but not above the top edge");
  assert.strictEqual(s.inView([-20, 0, 0], nose), false, "behind the camera");
  const right = at(Math.PI / 2, 0);
  assert.strictEqual(s.inView([3.5, 0, 0], right), true);
  assert.strictEqual(s.inView([0, 3.5, 0], right), true, "on the line of sight");
  assert.strictEqual(s.inView([0, -11, 0], right), false, "behind the camera");
  const above = at(0, 1.55);
  assert.strictEqual(s.inView([0, 3.5, 0], above), true);
  assert.strictEqual(s.inView([0, 0, 3.5], above), true);
  assert.strictEqual(s.inView([0, 0, 11], above), false, "behind the camera");
  const behind = at(Math.PI, 0.3, [1, 0, 0]);
  assert.strictEqual(s.inView([1, 0, 0], behind), true);
  assert.strictEqual(s.inView([1, 8, 0], behind), false);
  assert.strictEqual(s.inView(c, at(0, 0, c)), true, "a camera turned to the strip shows it");
});

// T1659: the eased turn's camera targets.
test("an eased turn of the camera", async () => {
  const s = await scene();
  const steps = s.easedTargets([0, 0, 0], [3, 6, 9], 3);
  assert.strictEqual(steps.length, 3);
  // Smoothstep at 1/3 and 2/3: 7/27 and 20/27 of the way; the last exactly there.
  for (const [k, f] of [
    [0, 7 / 27],
    [1, 20 / 27],
  ]) {
    steps[k].forEach((x, i) => assert.ok(Math.abs(x - [3, 6, 9][i] * f) < 1e-12, `${k}: ${steps[k]}`));
  }
  assert.deepStrictEqual(steps[2], [3, 6, 9]);
  const from = [1.5, -2, 0.25];
  const to = [-0.1, 0.3, 1e-3];
  const many = s.easedTargets(from, to);
  assert.strictEqual(many.length, s.TURN_FRAMES);
  assert.deepStrictEqual(many[many.length - 1], to);
  // Each coordinate moves one way only, without overshoot.
  for (let i = 0; i < 3; i++) {
    const xs = [from[i], ...many.map((p) => p[i])];
    const dir = Math.sign(to[i] - from[i]);
    xs.slice(1).forEach((x, k) => assert.ok((x - xs[k]) * dir >= 0, `${i}: ${xs}`));
  }
  assert.deepStrictEqual(s.easedTargets(from, to, 1), [to]);
  assert.deepStrictEqual(s.easedTargets(from, to, 0), []);
});

// T1670: how near a turn to a strip comes.
test("the distance to see a strip from", async () => {
  const s = await scene();
  const square = [0, 1].flatMap((x) => [0, 1].map((y) => [3 * x, 4 * y, 7]));
  const g = { surfaces: [{ strips: [square, [[0, 0, 0]]] }] };
  assert.strictEqual(s.stripSize(g, 0, 0), 5, "the diagonal");
  assert.deepStrictEqual([s.stripSize(g, 0, 1), s.stripSize(g, 0, 2), s.stripSize(g, 1, 0), s.stripSize(null, 0, 0)], [0, 0, 0, 0]); // prettier-ignore
  for (const fov of [20, 40, 90]) {
    const height = (d: number) => 2 * d * Math.tan((fov * Math.PI) / 360);
    const d = s.zoomedDistance(5, 1000, fov);
    assert.ok(Math.abs(5 / height(d) - s.STRIP_SHARE) < 1e-12, `${fov}: a tenth of the view`);
    assert.strictEqual(s.zoomedDistance(5, d, fov), d, "there already");
    assert.strictEqual(s.zoomedDistance(5, 0.9 * d, fov), 0.9 * d, "nearer already: it stays");
    assert.strictEqual(s.zoomedDistance(5, 1.1 * d, fov), d);
  }
  // Never nearer than its size (a view so wide that a tenth of it would be).
  assert.strictEqual(s.zoomedDistance(5, 1000, 179), 5);
  assert.strictEqual(s.zoomedDistance(0, 7), 7);
});

// T2948: a technology factor that isn't the usual 0.87 stands under the scale of M - Mcr.
test("the colour scale of M - Mcr names an unusual technology factor", async () => {
  const s = await scene();
  const at = (kappa: unknown) => ({ kappa, cases: [] });
  assert.deepStrictEqual(s.factorNotes("m_mcr", at(0.95)), ["Technology factor 0.95"]);
  for (const usual of [at(0.87), at("0.95"), {}, null, undefined]) {
    assert.deepStrictEqual(s.factorNotes("m_mcr", usual), []);
  }
  for (const q of ["cl", "dcp"]) {
    assert.deepStrictEqual(s.factorNotes(q, at(0.95), at(0.87)), []);
  }
  // The change from another run, whose factor may be another.
  assert.deepStrictEqual(s.factorNotes("m_mcr", at(0.95), at(0.87)), ["Technology factor 0.95 (was 0.87)"]);
  assert.deepStrictEqual(s.factorNotes("m_mcr", at(0.87), at(0.95)), ["Technology factor 0.87 (was 0.95)"]);
  assert.deepStrictEqual(s.factorNotes("m_mcr", at(0.95), at(0.95)), ["Technology factor 0.95"]);
  assert.deepStrictEqual(s.factorNotes("m_mcr", at(0.95), {}), ["Technology factor 0.95"]);
  assert.strictEqual(s.factorNotes("m_mcr", at(USUAL_FACTOR)).length, 0);
});

// T1697: the colour scale's titles, and the README names every quantity.
test("legend titles, and the README names every 3D quantity", async () => {
  const s = await scene();
  assert.strictEqual(s.legendTitle("dcp"), "Delta Cp (loading)");
  assert.strictEqual(s.legendTitle("m_mcr"), "M - Mcr (past > 0)");
  assert.strictEqual(s.changeTitle("m_mcr"), "Change: M - Mcr");
  assert.strictEqual(s.legendTitle("cp_upper"), "Cp, upper side");
  assert.strictEqual(s.legendTitle("cp_lower"), "Cp, lower side");
  assert.strictEqual(s.legendTitle("cl"), "Strip cl");
  assert.strictEqual(s.legendTitle("c_cl"), "Strip c cl / Cref");
  assert.strictEqual(s.legendTitle("other"), "other");
  const readme = fs.readFileSync(path.join(ROOT, "README.md"), "utf8").replace(/\s+/g, " ");
  for (const label of Object.values(s.QUANTITIES)) {
    assert.ok(readme.includes(label), label);
  }
  assert.deepStrictEqual(Object.keys(s.QUANTITIES), [
    ...["cl", "cl_norm", "c_cl", "dcp", "cp_upper", "cp_lower", "cp", "m_mcr"],
    "stall",
  ]);
});

// T1689: the view keys.
test("the view keys turn to the toolbar's views, 0 frames the model", async () => {
  const s = await scene();
  assert.deepStrictEqual(
    ["1", "2", "3", "4", "0"].map((k) => s.viewForKey(k)),
    ["front", "top", "side", "iso", "frame"],
  );
  for (const k of ["5", "9", "a", "Escape", "", "toString", "constructor"]) {
    assert.strictEqual(s.viewForKey(k), null, k);
  }
  for (const v of ["front", "top", "side", "iso"]) {
    assert.ok(s.VIEWS[v], v);
  }
});

// T1705: the arrow keys orbit, + and - zoom.
test("the arrow keys orbit by 15 degrees (5 with Shift), + and - zoom by 1.25", async () => {
  const s = await scene();
  const d15 = (15 * Math.PI) / 180;
  const d5 = (5 * Math.PI) / 180;
  assert.deepStrictEqual(s.keyStep("ArrowLeft"), { move: "left", azimuth: d15, elevation: 0, zoom: 1 });
  assert.deepStrictEqual(s.keyStep("ArrowRight"), { move: "right", azimuth: -d15, elevation: 0, zoom: 1 });
  assert.deepStrictEqual(s.keyStep("ArrowUp"), { move: "up", azimuth: 0, elevation: d15, zoom: 1 });
  assert.deepStrictEqual(s.keyStep("ArrowDown"), { move: "down", azimuth: 0, elevation: -d15, zoom: 1 });
  assert.deepStrictEqual(s.keyStep("ArrowLeft", true), { move: "left", azimuth: d5, elevation: 0, zoom: 1 });
  assert.deepStrictEqual(s.keyStep("ArrowDown", true), { move: "down", azimuth: 0, elevation: -d5, zoom: 1 });
  assert.deepStrictEqual(s.keyStep("+"), { move: "in", azimuth: 0, elevation: 0, zoom: 0.8 });
  assert.deepStrictEqual(s.keyStep("="), s.keyStep("+"));
  assert.deepStrictEqual(s.keyStep("-"), { move: "out", azimuth: 0, elevation: 0, zoom: 1.25 });
  // Zoom doesn't change with Shift; the view keys and others aren't steps.
  assert.deepStrictEqual(s.keyStep("-", true), s.keyStep("-"));
  for (const k of ["1", "0", "a", "Escape", "", "Left"]) {
    assert.strictEqual(s.keyStep(k), null, k);
  }
  // Stepping: in then out is the same distance; the elevation stops at the limit.
  const step = (key: string) => {
    const st = s.keyStep(key);
    assert.ok(st, key);
    return st;
  };
  const v = { azimuth: 0.3, elevation: 0.2, distance: 10 };
  assert.deepStrictEqual(s.steppedView(v, step("ArrowLeft")), { azimuth: 0.3 + d15, elevation: 0.2, distance: 10 });
  assert.strictEqual(s.steppedView(s.steppedView(v, step("+")), step("-")).distance, 10);
  assert.strictEqual(s.MAX_ELEVATION, 1.55);
  let up = v;
  for (let i = 0; i < 10; i++) {
    up = s.steppedView(up, step("ArrowUp"));
  }
  assert.strictEqual(up.elevation, 1.55);
  let down = v;
  for (let i = 0; i < 10; i++) {
    down = s.steppedView(down, step("ArrowDown"));
  }
  assert.strictEqual(down.elevation, -1.55);
  assert.deepStrictEqual(v, { azimuth: 0.3, elevation: 0.2, distance: 10 }, "the view given is left alone");
  // T2859: a zoom from the top view stays straight above.
  const top = { ...s.VIEWS.top, distance: 10 };
  assert.deepStrictEqual(s.steppedView(top, step("-")), { ...top, distance: 12.5 });
});

// T1711: the ? button's list of the view's keys.
test("the 3D view's key list", async () => {
  const s = await scene();
  assert.strictEqual(
    s.KEYS_HELP,
    "1, 2, 3, 4: front, top, side, iso view. 0 (or a double-click): frame the whole model. " +
      "Left, Right, Up, Down: orbit 15 degrees (with Shift: 5). + and -: zoom in and out. " +
      "?: show or hide this list. Escape: hide it, or clear the selection. Click a panel: select its strip; drag: orbit; right-drag or Shift-drag: pan; wheel: zoom.",
  );
  // Every view key and every key step is in it.
  for (const k of Object.keys(s.VIEW_KEYS)) {
    assert.ok(s.KEYS_HELP.includes(k), k);
  }
  for (const k of ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"]) {
    assert.ok(s.keyStep(k) && s.KEYS_HELP.includes(k.slice(5)), k);
  }
});

// T1714: the camera zooms only so far from the framed model.
test("the camera distance stays within 1000 times the framed distance", async () => {
  const s = await scene();
  assert.strictEqual(s.ZOOM_LIMIT, 1000);
  assert.strictEqual(s.clampedDistance(12, 16), 12);
  assert.strictEqual(s.clampedDistance(16000, 16), 16000);
  assert.strictEqual(s.clampedDistance(16001, 16), 16000);
  assert.strictEqual(s.clampedDistance(0.016, 16), 0.016);
  assert.strictEqual(s.clampedDistance(0.0159, 16), 0.016);
  for (const bad of [0, -1, NaN, Infinity]) {
    assert.strictEqual(s.clampedDistance(bad, 16), 16, String(bad));
  }
  // No framed model: left alone.
  assert.strictEqual(s.clampedDistance(1e9, NaN), 1e9);
  assert.strictEqual(s.clampedDistance(1e9, 0), 1e9);
  // 40 presses of - (1.25 each) stop at the limit; + presses come back.
  let d = 16;
  for (let i = 0; i < 40; i++) {
    d = s.clampedDistance(d * 1.25, 16);
  }
  assert.strictEqual(d, 16000);
  for (let i = 0; i < 80; i++) {
    d = s.clampedDistance(d * 0.8, 16);
  }
  assert.strictEqual(d, 0.016);
});

test("the camera's target stays within ten radii of the model (T1715)", async () => {
  const s = await scene();
  assert.strictEqual(s.PAN_LIMIT, 10);
  // The box's diagonal is 2, 4, 4: radius 3, so 30 more at every face.
  const bounds = { min: [1, -2, 0], max: [3, 2, 4] };
  for (const inside of [
    [2, 0, 2],
    [-29, -32, -30],
    [33, 32, 34],
    [33, 0, -30],
    [0.1 + 0.2, 1e-300, 7],
  ]) {
    assert.deepStrictEqual(s.clampedTarget(inside, bounds), inside);
  }
  for (const [k, lo, hi] of [
    [0, -29, 33],
    [1, -32, 32],
    [2, -30, 34],
  ]) {
    for (const [value, want] of [
      [lo - 0.001, lo],
      [-1e30, lo],
      [hi + 0.001, hi],
      [1e30, hi],
    ]) {
      const target = [2, 0, 2];
      target[k] = value;
      const kept = [2, 0, 2];
      kept[k] = want;
      assert.deepStrictEqual(s.clampedTarget(target, bounds), kept, `${k}: ${value}`);
    }
  }
  // A coordinate that isn't a number goes to the box's middle, alone.
  assert.deepStrictEqual(s.clampedTarget([NaN, 1, Infinity], bounds), [2, 1, 2]);
  assert.deepStrictEqual(s.clampedTarget([undefined, null, 1], bounds), [2, 0, 1]);
  // Without bounds the framed box is the unit box at the origin.
  const far = 1 + 10 * Math.sqrt(3);
  assert.deepStrictEqual(s.clampedTarget([100, -100, 0.5], null), [far, -far, 0.5]);
});

// T2957: a run of another file, or of this one before a change: surfaces by
// name, and grey where the other run has no such strips.
test("T2957: the change from a run with other surfaces", async () => {
  const s = await scene();
  const g = json(path.join(CRATE, "geometry", "vanilla.avl.json"));
  const plots = path.resolve(ROOT, "..", "..", "tests", "data", "plots", "vanilla");
  const [one, two] = [1, 2].map((n) => ({ cases: [json(path.join(plots, `case-${n}.json`)).case] }));
  const names: string[] = g.surfaces.map((f: Surface) => f.name);
  const plain = s.panelChanges(g, two, one, "cl");
  assert.deepStrictEqual(plain?.apart, []);
  type Run = { cases: { surfaces: { name: string; strips: Record<string, unknown>[] }[] }[] };
  const changed = (r: unknown, change: (f: Run["cases"][0]["surfaces"]) => void) => {
    const copy = structuredClone(r) as Run;
    change(copy.cases[0].surfaces);
    return copy;
  };
  // The same surfaces in another order, after one that this file lacks: the same change.
  const moved = changed(one, (f) => {
    f.reverse();
    f.unshift({ ...structuredClone(f[1]), name: "Canard" });
  });
  assert.deepStrictEqual(s.panelChanges(g, two, moved, "cl"), plain);
  // A wing with one strip fewer, and a renamed fin: grey, the rest as it was.
  const other = changed(one, (f) => {
    f[0].strips.pop();
    f[f.length - 1].name = "Fin";
  });
  const c = s.panelChanges(g, two, other, "cl");
  assert.ok(c);
  assert.deepStrictEqual(c.apart, [names[0], names[names.length - 1]]);
  c.values.forEach((per, i) => {
    if (c.apart.includes(names[i])) {
      assert.ok(per.length > 0 && per.every(Number.isNaN), names[i]);
    } else {
      assert.deepStrictEqual(per, plain?.values[i], names[i]);
    }
  });
  const known = c.values.flat().filter(Number.isFinite);
  assert.deepStrictEqual([c.min, c.max], [Math.min(...known), Math.max(...known)]);
  // Drawn grey, beside a coloured surface; its hover has the run's own number and no change.
  const rgb = (i: number) => s.panelColours(g.surfaces[i].panels, c.values[i], "blue-white-red", -1, 1).slice(0, 3);
  assert.deepStrictEqual(rgb(0), [128 / 255, 128 / 255, 128 / 255]);
  assert.notDeepStrictEqual(rgb(1), rgb(0));
  const label = (i: number) => s.panelLabel(g, two, "cl", i, 0, { label: "case 1 of b.avl", result: other }) ?? "";
  assert.match(label(0), /^Wing, strip 1: Strip cl -?[\d.]+$/);
  assert.match(label(1), /^Wing \(YDUP\), strip 13: Strip cl -?[\d.]+ \([-+][\d.e-]+ from case 1 of b\.avl\)$/);
  // Two surfaces of one name match in order.
  const twins = (r: unknown) => changed(r, (f) => (f[1].name = f[0].name));
  assert.deepStrictEqual(s.panelChanges(g, twins(two), twins(one), "cl"), plain);
  // Nothing alike: no change to colour by.
  const none = changed(one, (f) => f.forEach((x) => (x.name += " 2")));
  assert.strictEqual(s.panelChanges(g, two, none, "cl"), null);
  // Delta Cp needs as many vortices along the chord as well.
  const loads = json(path.join(CRATE, "run", "vanilla-dcp.json"));
  assert.deepStrictEqual(s.panelChanges(g, loads, loads, "dcp")?.apart, []);
  const finer = changed(loads, (f) => f[2].strips.forEach((t) => (t.dcp as number[]).push(0)));
  assert.deepStrictEqual(s.panelChanges(g, loads, finer, "dcp")?.apart, [names[2]]);
  assert.deepStrictEqual(
    [[], ["A"], ["A", "B", "C"], ["A", "B", "C", "D"]].map((a) => s.apartNotes(a)),
    [[], ["Grey, other strips: A"], ["Grey, other strips: A, B, C"], ["Grey, other strips: A, B, 2 more"]],
  );
});
