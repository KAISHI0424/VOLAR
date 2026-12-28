// T2914: the places of the notes on the plots (media/plot-notes.js).

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const PLOTS = path.resolve(ROOT, "../../tests/data/plots");
const media = async (name: string) => import(pathToFileURL(path.join(ROOT, "media", name)).href);
const plotOf = (sample: string, name: string) =>
  JSON.parse(fs.readFileSync(path.join(PLOTS, sample, `${name}.json`), "utf8"));

interface Place {
  readonly x: number;
  readonly y: number;
}
interface Drawing {
  readonly svg: string;
  readonly points: (Place & { readonly case?: number; readonly root?: number; readonly strip?: number })[];
  readonly area: { box: { left: number; right: number; top: number; bottom: number } };
  readonly height?: number;
}

const near = (a: Place | null, b: Place, what: string) =>
  assert.ok(a !== null && Math.hypot(a.x - b.x, a.y - b.y) < 1e-9, `${what}: ${JSON.stringify([a, b])}`);

/** Notes put on each point of `before`: on the same point of `after`, or gone with it; how many are gone. */
async function followed(before: Drawing, after: Drawing, size: { width: number; height: number }, key: string[]) {
  const { valuesAt, placeOfNote } = await media("plot-notes.js");
  const sizeOf = (d: Drawing) => ({ width: size.width, height: d.height ?? size.height });
  const at = (p: Place, d: Drawing) => ({ x: p.x / sizeOf(d).width, y: p.y / sizeOf(d).height });
  const same = (p: object, q: object) =>
    key.every((k) => (p as Record<string, unknown>)[k] === (q as Record<string, unknown>)[k]);
  let gone = 0;
  for (const p of before.points) {
    const values = valuesAt(at(p, before), before.area, sizeOf(before));
    assert.ok(values !== null);
    const note = { ...at(p, before), text: "here", at: values };
    near(placeOfNote(note, before.area, sizeOf(before)), at(p, before), "the same plot");
    const q = after.points.find((r) => same(p, r));
    const place = placeOfNote(note, after.area, sizeOf(after));
    if (q === undefined) {
      assert.strictEqual(place, null);
      gone++;
    } else {
      near(place, at(q, after), "the other axes");
    }
  }
  return gone;
}

test("T2914: a note put at a root stays at it, whatever the axes", async () => {
  const [view, roots] = [await media("roots-view.js"), await media("roots.js")];
  const cases = roots.rootCases(plotOf("bd", "roots"));
  const size = { width: 700, height: 500 };
  const plain: Drawing = view.rootsSvg(cases, size);
  const axes = { x: { min: -3, max: 1, step: 0.5 }, y: { min: 0, max: 4, step: 0.5 } };
  const zoomed: Drawing = view.rootsSvg(cases, size, axes);
  const gone = await followed(plain, zoomed, size, ["case", "root"]);
  assert.strictEqual(gone, plain.points.length - zoomed.points.length);
  assert.ok(gone > 0);
  assert.strictEqual(await followed(zoomed, plain, size, ["case", "root"]), 0);
});

test("T2914: a note put at a strip of the Trefftz plane plot stays at it", async () => {
  const [view, plot] = [await media("trefftz-view.js"), await media("trefftz.js")];
  const f = plotOf("vanilla", "case-1");
  const data = plot.trefftzData(f.geometry, f.case);
  const size = { width: 700, height: 500 };
  const draw = (limits: object, shown: string[]): Drawing => view.trefftzSvg(data, "y", shown, size, { limits });
  const zoom = { y: "-3 2 1", load: "0.2 1.6 0.2" };
  for (const curve of ["cl", "cnc"]) {
    const gone = await followed(draw({}, [curve]), draw(zoom, [curve]), size, ["surface", "strip"]);
    assert.ok(gone > 0);
    // The induced angle's curve and its axis change the scale of the loads, not the note's.
    assert.strictEqual(
      await followed(draw(zoom, [curve]), { ...draw({}, [curve]), points: draw({}, [curve]).points }, size, [
        "surface",
        "strip",
      ]),
      0,
    );
  }
});

test("T2914: a note beside the plot, and one without values, keep their place", async () => {
  const { valuesAt, placeOfNote } = await media("plot-notes.js");
  const area = {
    box: { left: 60, right: 460, top: 10, bottom: 210 },
    x: { min: -4, max: 4 },
    y: { min: 0, max: 2 },
  };
  const size = { width: 500, height: 250 };
  assert.deepStrictEqual(valuesAt({ x: 260 / 500, y: 110 / 250 }, area, size), { x: 0, y: 1 });
  for (const [x, y] of [
    [20, 100],
    [480, 100],
    [100, 5],
    [100, 230],
  ]) {
    assert.strictEqual(valuesAt({ x: x / 500, y: y / 250 }, area, size), null);
  }
  assert.strictEqual(valuesAt({ x: 0.5, y: 0.5 }, null, size), null);
  const plain = { x: 0.1, y: 0.2, text: "a" };
  assert.deepStrictEqual(placeOfNote(plain, area, size), { x: 0.1, y: 0.2 });
  assert.deepStrictEqual(placeOfNote({ ...plain, at: { x: 0, y: 1 } }, null, size), { x: 0.1, y: 0.2 });
  assert.deepStrictEqual(placeOfNote({ ...plain, at: { x: "0", y: 1 } }, area, size), { x: 0.1, y: 0.2 });
  assert.strictEqual(placeOfNote({ ...plain, at: { x: 4.001, y: 1 } }, area, size), null);
  assert.strictEqual(placeOfNote({ ...plain, at: { x: 0, y: -0.001 } }, area, size), null);
});

test("T3356: a note on one of the plots under each other goes with it, and hides without it", async () => {
  const [{ bodeData, bodeSvg }, { responseData, responseSvg }] = [await media("bode.js"), await media("response.js")];
  const { valuesAt, placeOfNote } = await media("plot-notes.js");
  const { boxRange } = await media("plot-zoom.js");
  type Area = { part: string; box: { left: number; right: number; top: number; bottom: number } };
  type Drawn = Omit<Drawing, "area"> & { readonly areas: Area[]; readonly height: number };
  const bode = bodeData(plotOf("bd", "bode-gust"));
  const gust = responseData(plotOf("bd", "response-gust"));
  const moved = { name: "gust v", step: 1, doublet: null };
  const size = { width: 700, height: 500 };
  const draws: [(states: string[], zoom?: object) => Drawn, string][] = [
    [(states, zoom) => bodeSvg(bode, states, size, zoom), "phase"],
    [(states, zoom) => responseSvg(gust, states, size, moved, zoom), "r"],
  ];
  for (const [draw, part] of draws) {
    const whole = draw(["r", "p"]);
    const sizeOf = (d: Drawn) => ({ width: size.width, height: d.height });
    const areaOf = (d: Drawn) => d.areas.find((a) => a.part === part) ?? null;
    const { box } = areaOf(whole) ?? assert.fail(part);
    const middle = [(box.left + box.right) / 2, (box.top + box.bottom) / 2];
    const at = { x: middle[0] / size.width, y: middle[1] / whole.height };
    const values = valuesAt(at, areaOf(whole), sizeOf(whole));
    assert.strictEqual(values.part, part);
    const note = { ...at, text: "here", at: values };
    near(placeOfNote(note, areaOf(whole), sizeOf(whole)), at, "the same plot");
    // Zoomed to a box from its middle to its lower right corner: in the upper left one.
    const zoomed = draw(["r", "p"], boxRange(areaOf(whole), middle, [box.right, box.bottom]));
    const now = areaOf(zoomed)?.box ?? assert.fail(part);
    const corner = { x: now.left / size.width, y: now.top / zoomed.height };
    near(placeOfNote(note, areaOf(zoomed), sizeOf(zoomed)), corner, "zoomed");
    // Off a box beside it.
    const off = draw(["r", "p"], boxRange(areaOf(whole), [box.left, box.top], [middle[0] - 1, box.bottom]));
    assert.strictEqual(placeOfNote(note, areaOf(off), sizeOf(off)), null);
    assert.strictEqual(placeOfNote(note, null, size), null, "its plot is not there");
  }
  // Without the yaw rate its plot is gone.
  assert.ok(draws[1][0](["p"]).areas.every((a) => a.part !== "r"));
});

test("T2917: a note's text box stays on the page", async () => {
  const { boxLeft } = await media("plot-notes.js");
  // Where the note is, when it fits; else 4 pixels from the right edge; never past the left one.
  assert.deepStrictEqual(
    [0, 57.5, 129, 130, 266, 333].map((at) => boxLeft(at, 200, 333)),
    [0, 57.5, 129, 129, 129, 129],
  );
  assert.deepStrictEqual(
    [0, 100, 230].map((at) => boxLeft(at, 230, 230)),
    [0, 0, 0],
  );
});

test("T2918: a note without room to its right is written to the left of its place", async () => {
  const { noteAnchor, notesSvg } = await media("plot-frame.js");
  // "CG range" takes 8 x 6.5 = 52 pixels.
  const sides = (xs: number[], text: string, width: number) => xs.map((x) => noteAnchor(x, text, width));
  assert.deepStrictEqual(sides([0, 248, 248.5, 300], "CG range", 300), ["start", "start", "end", "end"]);
  // Longer than the plot: the side with more room.
  assert.deepStrictEqual(sides([0, 150, 151, 300], "x".repeat(50), 300), ["start", "start", "end", "end"]);
  // Letters, not code units; an empty text has room anywhere.
  assert.deepStrictEqual(sides([280], "\u{1d6fc}".repeat(3), 300), ["start"]);
  assert.deepStrictEqual(sides([300], "", 300), ["start"]);
  assert.strictEqual(
    notesSvg(
      [
        { x: 0.5, y: 0.5, text: "a" },
        { x: 1, y: 0.25, text: "b<" },
      ],
      { width: 300, height: 200 },
    ),
    '<text class="note" x="150" y="100">a</text><text class="note" x="300" y="50" text-anchor="end">b&lt;</text>',
  );
});
