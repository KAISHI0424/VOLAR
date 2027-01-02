// T137: the 3D panel's colour legend (media/legend.js): the colour maps,
// tick labels and the SVG's theme colour.

import * as assert from "assert";
import * as path from "path";
import { test } from "node:test";
import { pathToFileURL } from "url";

interface Legend {
  colourAt(map: string, t: number): number[];
  cssColour(map: string, t: number): string;
  ticks(min: number, max: number, count?: number): { value: number; label: string }[];
  endLabel(v: number, scale?: number): string;
  flatLegendSvg(o: {
    title: string;
    min: number;
    max: number;
    map?: string;
    notes?: string[];
    room?: number;
    width: number;
  }): string;
  legendSvg(o: {
    title: string;
    min: number;
    max: number;
    map?: string;
    height?: number;
    notes?: readonly string[];
    room?: number;
  }): string;
  wrapped(text: string, width: number, most: number): string[];
  parseRange(text: unknown): Range | { error: string };
  rangeText(r: unknown): string;
  isRange(r: unknown): boolean;
  colourRange(min: number, max: number, r: unknown): { min: number; max: number };
  fraction(v: number, min: number, max: number): number;
}
type Range = { mode: "auto" } | { mode: "symmetric" } | { mode: "fixed"; min: number; max: number };

const ROOT = path.resolve(__dirname, "..", "..");

async function legend(): Promise<Legend> {
  return (await import(pathToFileURL(path.join(ROOT, "media", "legend.js")).href)) as Legend;
}

test("colours at the minimum, middle and maximum, exact", async () => {
  const l = await legend();
  assert.deepStrictEqual(l.colourAt("rainbow", 0), [0, 0, 255]);
  assert.deepStrictEqual(l.colourAt("rainbow", 0.5), [0, 255, 0]);
  assert.deepStrictEqual(l.colourAt("rainbow", 1), [255, 0, 0]);
  assert.deepStrictEqual(l.colourAt("rainbow", 0.125), [0, 128, 255]);
  assert.deepStrictEqual(l.colourAt("blue-white-red", 0), [0, 0, 255]);
  assert.deepStrictEqual(l.colourAt("blue-white-red", 0.5), [255, 255, 255]);
  assert.deepStrictEqual(l.colourAt("blue-white-red", 1), [255, 0, 0]);
  assert.deepStrictEqual(l.colourAt("blue-white-red", 0.75), [255, 128, 128]);
  // Clamped outside [0, 1]; NaN is the minimum.
  assert.deepStrictEqual(l.colourAt("rainbow", -3), [0, 0, 255]);
  assert.deepStrictEqual(l.colourAt("rainbow", 7), [255, 0, 0]);
  assert.deepStrictEqual(l.colourAt("rainbow", NaN), [0, 0, 255]);
  assert.strictEqual(l.cssColour("blue-white-red", 0.5), "#ffffff");
  assert.strictEqual(l.cssColour("rainbow", 0.25), "#00ffff");
  assert.throws(() => l.colourAt("grey", 0), /unknown colour map grey/);
});

/** The lifts of the sweep that hung an Apple Mac, and others as close, large, small and negative. */
const ROUND_OFF = [
  [2.916169601958001, 2.9161696019580017],
  [1, 1 + Number.EPSILON],
  [-3.0000000000000013, -3],
  [1e9, 1e9 + 2 ** -22],
  [5e-17, 5e-17 * (1 + 4 * Number.EPSILON)],
];

test("tick labels for 4 ranges, exact", async () => {
  const l = await legend();
  const labels = (min: number, max: number) => l.ticks(min, max).map((k) => k.label);
  assert.deepStrictEqual(labels(0, 1), ["0.0", "0.2", "0.4", "0.6", "0.8", "1.0"]);
  assert.deepStrictEqual(labels(-0.37, 1.24), ["0.0", "0.5", "1.0"]);
  assert.deepStrictEqual(labels(-2.5, 2.5), ["-2", "-1", "0", "1", "2"]);
  assert.deepStrictEqual(labels(0.0012, 0.0047), ["0.002", "0.003", "0.004"]);
  assert.deepStrictEqual(labels(250, 1300), ["400", "600", "800", "1000", "1200"]);
  assert.deepStrictEqual(labels(3, 3), ["3"]);
  assert.deepStrictEqual(labels(1, 0), []);
  // T4016: values a few units in the last place apart, whose ticks never ended.
  for (const [min, max] of ROUND_OFF) {
    assert.strictEqual(labels(min, max).length, 1, `${min} ${max}`);
    assert.match(l.legendSvg({ title: "CL", min, max }), /^<(g|svg)/);
  }
  assert.ok(labels(1, 1 + 1e-10).length >= 3, "close, and not round-off");
  assert.strictEqual(l.endLabel(1.23456), "1.235");
  assert.strictEqual(l.endLabel(-0.000123456), "-0.0001235");
  // T2556: b737's least strip cl is rounding noise on its fin.
  assert.strictEqual(l.endLabel(-2.469e-17, 0.6313), "0");
  assert.strictEqual(l.endLabel(-2.469e-17), "-2.469e-17", "alone it is a value");
  assert.strictEqual(l.endLabel(2e-12, 1), "2e-12", "small but not noise");
  assert.strictEqual(l.endLabel(-3e-20, 5e-20), "-3e-20", "a range that is small throughout");
  assert.match(l.legendSvg({ title: "Strip cl", min: -2.469e-17, max: 0.6313 }), />min 0 {2}max 0\.6313</);
});

test("the legend's text and strokes use the theme's foreground colour", async () => {
  const l = await legend();
  const svg = l.legendSvg({ title: "Cl strip", min: -0.2, max: 1.1 });
  const texts = svg.match(/<text [^>]*>/g) ?? [];
  assert.ok(texts.length >= 3);
  for (const t of texts) {
    assert.match(t, /fill="currentColor"/, t);
  }
  assert.ok(!/fill="#(000000|ffffff)"[^/]*<\/text>/.test(svg), "no fixed text colour");
  assert.match(svg, />Cl strip</);
  assert.match(svg, />min -0\.2 {2}max 1\.1</);
  // The bar: maximum colour at the top, minimum at the bottom.
  const fills = [...svg.matchAll(/<rect [^>]*fill="(#[0-9a-f]{6})"/g)].map((m) => m[1]);
  assert.strictEqual(fills.length, 32);
  assert.strictEqual(fills[0], l.cssColour("rainbow", 1 - 0.5 / 32));
  assert.strictEqual(fills[31], l.cssColour("rainbow", 0.5 / 32));
  // Titles are escaped.
  assert.match(l.legendSvg({ title: "a<b", min: 0, max: 1 }), />a&lt;b</);
});

// T2837: the lines under the scale that name the run.
test("the notes under the legend", async () => {
  const l = await legend();
  const size = (svg: string) => Number(/ height="(\d+)" font-size/.exec(svg)?.[1]);
  const bare = l.legendSvg({ title: "Strip cl", min: 0, max: 1 });
  assert.strictEqual(l.legendSvg({ title: "Strip cl", min: 0, max: 1, notes: [] }), bare);
  assert.strictEqual(size(bare), 246);
  const svg = l.legendSvg({
    title: "Strip cl",
    min: 0,
    max: 1,
    notes: ["Run case 2: a<b", "The file has changed since this run"],
  });
  const under = [...svg.matchAll(/<text x="4" y="(\d+)" fill="currentColor">([^<]*)<\/text>/g)];
  assert.deepStrictEqual(
    under.map((m) => [Number(m[1]), m[2]]),
    [
      [240, "min 0  max 1"],
      [258, "Run case 2: a&lt;b"],
      [272, "The file has changed"],
      [286, "since this run"],
    ],
  );
  assert.strictEqual(size(svg), 292);
  // T2962: ends too long for one line take two, and the notes move down.
  const texts = (min: number, max: number, notes: string[]): [number, [number, string][]] => {
    const s = l.legendSvg({ title: "Change: strip cl", min, max, notes });
    const all = [...s.matchAll(/<text x="4" y="(\d+)" fill="currentColor">([^<]*)<\/text>/g)];
    return [size(s), all.map((m) => [Number(m[1]), m[2]])];
  };
  const [low, high] = ["min -0.0001791", "max 0.0001791"];
  assert.deepStrictEqual(texts(-0.0001791, 0.0001791, ["Run case 2: a"]), [
    278,
    [
      [240, low],
      [254, high],
      [272, "Run case 2: a"],
    ],
  ]);
  assert.deepStrictEqual(texts(-0.0001791, 0.0001791, [])[0], 260);
  // 24 characters still share a line, 25 don't.
  assert.deepStrictEqual(texts(-0.0918, 11.323, [])[1], [[240, "min -0.0918  max 11.32"]]);
  assert.deepStrictEqual(texts(-0.09181, 11.323, [])[1], [[240, "min -0.09181  max 11.32"]]);
  assert.deepStrictEqual(texts(-0.09181, -0.012, [])[1], [[240, "min -0.09181  max -0.012"]]);
  assert.strictEqual(texts(-0.09181, -0.0123, [])[1].length, 2);
  // In a low panel nothing is lower than the drawing, whatever room it has.
  for (let room = 60; room <= 300; room++) {
    const s = l.legendSvg({ title: "Strip cl", min: -0.0001791, max: 0.0001791, notes: ["Run case 2: a", "b"], room });
    const ys = [...s.matchAll(/<text x="4" y="([\d.]+)"/g)].map((m) => Number(m[1]));
    assert.ok(size(s) <= room && Math.max(...ys) + 3 <= size(s), String(room));
    assert.ok(s.includes(low) && s.includes(high), String(room));
  }
});

// T2865: a low panel's legend: shorter, then with fewer notes, then without its bar.
test("the legend fits the room it has", async () => {
  const l = await legend();
  const all = {
    title: "Strip cl",
    min: -0.0918,
    max: 1.3234,
    notes: ["Run case 2: a", "The file has changed since this run"],
  };
  const full = l.legendSvg(all);
  assert.strictEqual(l.legendSvg({ ...all, room: 292 }), full, "just enough room");
  assert.strictEqual(l.legendSvg({ ...all, room: 584 }), full);
  const shown = (room: number) => {
    const svg = l.legendSvg({ ...all, room });
    const texts = [...svg.matchAll(/<text x="(\d+)" y="([\d.]+)"([^>]*)>([^<]*)</g)];
    return {
      height: Number(/ height="(\d+)" font-size/.exec(svg)?.[1]),
      bar: Number(/height="(\d+)" fill="none"/.exec(svg)?.[1] ?? 0),
      ticks: texts.filter((t) => t[1] === "26").map((t) => Number(t[2])),
      // The lowest a text reaches: a tick's label is centred on its place.
      bottom: Math.max(...texts.map((t) => Number(t[2]) + (t[3].includes("middle") ? 6 : 3))),
      lines: texts.filter((t) => t[1] === "4").map((t) => t[4]),
    };
  };
  const notes = ["Run case 2: a", "The file has changed", "since this run"];
  const first = ["Strip cl", "min -0.0918  max 1.323"];
  // Panels of 150, 300 and 600 pixels, the toolbar's one line and 8 pixels above and below taken off.
  const at = (panel: number) => shown(panel - 28 - 16);
  assert.deepStrictEqual([at(600).bar, at(600).lines], [200, [...first, ...notes]]);
  assert.deepStrictEqual([at(300).bar, at(300).lines, at(300).height], [164, [...first, ...notes], 256]);
  assert.deepStrictEqual([at(150).bar, at(150).lines, at(150).height], [42, [...first, notes[0]], 106]);
  for (let room = 46; room <= 300; room++) {
    const s = shown(room);
    assert.ok(s.height <= room && s.bottom <= s.height, `${room}: ${JSON.stringify(s)}`);
    assert.ok(s.bar === 0 ? room < 86 : s.bar >= 40, `${room}: a bar of ${s.bar}`);
    assert.ok(s.bar === 0 || s.ticks.length > 0, `${room}: ticks`);
    s.ticks.slice(1).forEach((y, k) => assert.ok(Math.abs(y - s.ticks[k]) >= 13, `${room}: labels overlap`));
    assert.deepStrictEqual(s.lines.slice(0, 2), first);
  }
  // Too little even for the words: they stay.
  assert.deepStrictEqual([shown(20).lines, shown(20).height], [first, 46]);
});

// T3942: the scale of a panel too narrow for one at its side.
test("the flat legend", async () => {
  const l = await legend();
  const notes = ["Run case 2: a<b", "The file has changed since this run"];
  const shown = (o: { min: number; max: number; notes?: string[]; room?: number; width: number; title?: string }) => {
    const svg = l.flatLegendSvg({ title: "Strip cl", ...o });
    const texts = [...svg.matchAll(/<text x="([\d.]+)" y="(\d+)"([^>]*)>([^<]*)</g)];
    return {
      svg,
      size: [...(/ width="(\d+)" height="(\d+)" font-size/.exec(svg) ?? [])].slice(1).map(Number),
      lines: texts.filter((t) => t[1] === "4").map((t) => [Number(t[2]), t[4]]),
      max: texts.filter((t) => t[3].includes("end")).map((t) => [Number(t[1]), t[4]]),
      ticks: texts.filter((t) => t[3].includes("middle")).map((t) => [Number(t[1]), t[4]]),
    };
  };
  const s = shown({ min: 0, max: 0.8, notes, width: 364 });
  assert.deepStrictEqual(s.size, [364, 78]);
  assert.deepStrictEqual(s.lines, [
    [14, "Strip cl"],
    [43, "min 0"],
    [61, "Run case 2: a&lt;b"],
    [75, "The file has changed since this run"],
  ]);
  assert.deepStrictEqual(s.max, [[360, "max 0.8"]]);
  // At their places on the bar, 356 pixels from 4 on.
  assert.deepStrictEqual(s.ticks, [
    [93, "0.2"],
    [182, "0.4"],
    [271, "0.6"],
  ]);
  // The minimum's colour at the left, the maximum's at the right, side by side.
  const fills = [...s.svg.matchAll(/<rect x="([\d.]+)" y="20" width="([\d.]+)" height="10" fill="(#[0-9a-f]{6})"/g)];
  assert.strictEqual(fills.length, 32);
  assert.deepStrictEqual([fills[0][1], fills[0][3]], ["4.00", l.cssColour("rainbow", 0.5 / 32)]);
  assert.strictEqual(fills[31][3], l.cssColour("rainbow", 1 - 0.5 / 32));
  fills.slice(1).forEach((f, k) => {
    const end = Number(fills[k][1]) + Number(fills[k][2]);
    assert.ok(end >= Number(f[1]) && end < Number(f[1]) + 1, `colour ${k}`);
  });
  for (const t of s.svg.match(/<text [^>]*>/g) ?? []) {
    assert.match(t, /fill="currentColor"/, t);
  }
  // In less room the notes lose their last lines; the title, the bar and its ends stay.
  const high = (room: number) => shown({ min: 0, max: 0.8, notes, width: 364, room }).size[1];
  assert.deepStrictEqual([78, 77, 64, 63, 20].map(high), [78, 64, 64, 46, 46]);
  // Nothing lies over another at any width, with long numbers too.
  for (let width = 180; width <= 400; width++) {
    for (const [min, max] of [
      [0, 0.8],
      [-0.09181, 11.323],
      [-0.0001791, 0.0001791],
      [-2000, 1e6],
    ]) {
      const at = shown({ min, max, width, notes });
      const long = (text: unknown) => String(text).length * 6.25;
      const middle = at.ticks.map(([x, text]) => [Number(x) - long(text) / 2, Number(x) + long(text) / 2]);
      const spans = [[4, 4 + long(at.lines[1][1])], ...middle, [width - 4 - long(at.max[0][1]), width - 4]];
      spans.slice(1).forEach(([from], k) => assert.ok(from > spans[k][1], `${width}: ${JSON.stringify(spans)}`));
      assert.ok(
        at.lines.every(([, text]) => long(text) <= width - 8 || String(text).includes("&lt;")),
        String(width),
      );
    }
  }
  // A title cut to the width, and one value alone.
  const cut = shown({ min: 1, max: 1, width: 100, title: "Change: strip cl of the wing" });
  assert.deepStrictEqual(cut.lines[0], [14, "Change: strip…"]);
  assert.deepStrictEqual([cut.lines[1][1], cut.max[0][1], cut.ticks], ["min 1", "max 1", [[50, "1"]]]);
});

test("text wrapped at spaces, at most so many lines", async () => {
  const { wrapped } = await legend();
  assert.deepStrictEqual(wrapped("", 5, 3), []);
  assert.deepStrictEqual(wrapped("  ab  cd ", 5, 3), ["ab cd"]);
  assert.deepStrictEqual(wrapped("ab cde", 5, 3), ["ab", "cde"]);
  assert.deepStrictEqual(wrapped("abcdefghijkl m", 5, 3), ["abcde", "fghij", "kl m"]);
  assert.deepStrictEqual(wrapped("a bbbbb ccccc ddddd", 5, 2), ["a", "bbbb…"]);
  assert.deepStrictEqual(wrapped("a bbbbb", 5, 2), ["a", "bbbbb"]);
  for (const line of wrapped("one two three four five six seven eight nine ten", 9, 9)) {
    assert.ok(line.length <= 9, line);
  }
});

// T1623: the legend's range box.
test("range settings from the range box", async () => {
  const l = await legend();
  assert.deepStrictEqual(l.parseRange(""), { mode: "auto" });
  assert.deepStrictEqual(l.parseRange(" Auto "), { mode: "auto" });
  assert.deepStrictEqual(l.parseRange(undefined), { mode: "auto" });
  assert.deepStrictEqual(l.parseRange("sym"), { mode: "symmetric" });
  assert.deepStrictEqual(l.parseRange("Symmetric"), { mode: "symmetric" });
  assert.deepStrictEqual(l.parseRange("-0.5 1.5"), { mode: "fixed", min: -0.5, max: 1.5 });
  assert.deepStrictEqual(l.parseRange("-0.5, 1.5"), { mode: "fixed", min: -0.5, max: 1.5 });
  assert.deepStrictEqual(l.parseRange("-1e-1..2E0"), { mode: "fixed", min: -0.1, max: 2 });
  assert.deepStrictEqual(l.parseRange(".5 +1"), { mode: "fixed", min: 0.5, max: 1 });
  const usage = { error: 'type "auto", "symmetric" or two numbers, the min and the max' };
  for (const bad of ["x", "1", "1 2 3", "1 two", "NaN 1", "Infinity 2", "0x1 2", "1,"]) {
    assert.deepStrictEqual(l.parseRange(bad), usage, bad);
  }
  assert.deepStrictEqual(l.parseRange("1 1"), { error: "the min must be below the max" });
  assert.deepStrictEqual(l.parseRange("2 1"), { error: "the min must be below the max" });
  // Round trip through the box's text.
  for (const r of [{ mode: "auto" }, { mode: "symmetric" }, { mode: "fixed", min: -0.25, max: 1e-7 }]) {
    assert.deepStrictEqual(l.parseRange(l.rangeText(r)), r);
    assert.strictEqual(l.isRange(r), true);
  }
  for (const bad of [
    null,
    {},
    { mode: "fixed", min: 1, max: 1 },
    { mode: "fixed", min: 0, max: Number.NaN },
    { mode: "x" },
  ]) {
    assert.strictEqual(l.isRange(bad), false, JSON.stringify(bad));
  }
});

test("colours of 5 values with a fixed and a symmetric range, exact", async () => {
  const l = await legend();
  const values = [-0.4, -0.1, 0, 0.6, 1.4];
  const colours = (map: string, r: { min: number; max: number }) =>
    values.map((v) => l.colourAt(map, l.fraction(v, r.min, r.max)));
  // The data's own range (auto): -0.4 to 1.4.
  assert.deepStrictEqual(l.colourRange(-0.4, 1.4, { mode: "auto" }), { min: -0.4, max: 1.4 });
  // Fixed 0 to 1: -0.4 and -0.1 take the min's colour, 1.4 the max's.
  const fixed = l.colourRange(-0.4, 1.4, { mode: "fixed", min: 0, max: 1 });
  assert.deepStrictEqual(fixed, { min: 0, max: 1 });
  assert.deepStrictEqual(colours("rainbow", fixed), [
    [0, 0, 255],
    [0, 0, 255],
    [0, 0, 255],
    [102, 255, 0],
    [255, 0, 0],
  ]);
  // Symmetric about zero: -1.4 to 1.4, zero white on blue-white-red.
  const sym = l.colourRange(-0.4, 1.4, { mode: "symmetric" });
  assert.deepStrictEqual(sym, { min: -1.4, max: 1.4 });
  assert.deepStrictEqual(colours("blue-white-red", sym), [
    [182, 182, 255],
    [237, 237, 255],
    [255, 255, 255],
    [255, 146, 146],
    [255, 0, 0],
  ]);
  assert.deepStrictEqual(l.colourRange(-3, -1, { mode: "symmetric" }), { min: -3, max: 3 });
  assert.deepStrictEqual(l.colourRange(0, 0, { mode: "symmetric" }), { min: -0, max: 0 });
  // A bad fixed setting falls back to the data's range.
  assert.deepStrictEqual(l.colourRange(1, 2, { mode: "fixed", min: 3, max: 3 }), { min: 1, max: 2 });
});
