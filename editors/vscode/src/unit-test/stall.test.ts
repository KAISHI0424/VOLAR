// T3009: the stall curve plot (media/stall.js): the points drawn are `volar
// stall --json`'s (tests/data/plots/test/stall.json, which lsp_stall.rs keeps what
// the program gives), the marks and labels where its numbers are, and what a
// state without a solution leaves out.

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const media = async (name: string) => import(pathToFileURL(path.join(ROOT, "media", name)).href);

interface Point {
  alpha: number;
  CL: number | null;
  CL_lattice: number | null;
  CDvis: number | null;
  Cm: number | null;
  stalled: number[];
  on_branch: boolean;
  message: string | null;
  Clp: number | null;
  Cl_d: Record<string, number | null> | null;
  Cnp: number | null;
  Clr: number | null;
  Cnr: number | null;
  Cn_d: Record<string, number | null> | null;
  made_up?: number[] | null;
}
interface Result {
  points: Point[];
  CLmax: { alpha: number; CL: number } | null;
  onset: { alpha: number; at: { strip: number; surface: string; y: number } | null } | null;
}
const read = (name: string) =>
  JSON.parse(fs.readFileSync(path.resolve(ROOT, "../../tests/data/plots/test", name), "utf8")) as Result;
const result = () => read("stall.json");
/** T3451: the same angles with the elevator holding the pitching moment at zero. */
const inTrim = () => read("stall-held.json") as Result & { points: { trim: number | null }[] };

const SIZE = { width: 800, height: 500 };

/** The values that the axes' own labels give the pixel `x`, `y` of the plot `svg`. */
function scales(svg: string) {
  const ticks = (anchor: string) =>
    [...svg.matchAll(/<text class="tick" x="([^"]+)" y="([^"]+)" text-anchor="([^"]+)">([^<]+)<\/text>/g)]
      .filter((m) => m[3] === anchor)
      .map((m) => [Number(m[4]), Number(m[1]), Number(m[2])]);
  const [xs, ys] = [ticks("middle"), ticks("end")];
  const line = (t: number[][], k: number, off: number) => {
    const [a, b] = [t[0], t[t.length - 1]];
    return (px: number) => a[0] + ((px - (a[k] + off)) / (b[k] - a[k])) * (b[0] - a[0]);
  };
  // A label is 4 pixels under its line.
  return { x: line(xs, 1, 0), y: line(ys, 2, -4), xs: xs.map((t) => t[0]), ys: ys.map((t) => t[0]) };
}

const near = (a: number, b: number, tol: number, what: string) =>
  assert.ok(Math.abs(a - b) <= tol, `${what}: ${a}, not ${b}`);

/** The points of the path of class `cls` in pixels, a list per unbroken piece. */
function pieces(svg: string, cls: string): number[][][] {
  const paths = [...svg.matchAll(/<path class="(\w+)" d="([^"]*)"\/>/g)].filter((m) => m[1] === cls);
  const d = paths[paths.length - 1][2];
  return d
    .split("M ")
    .slice(1)
    .map((piece) => piece.split("L ").map((p) => p.trim().split(" ").map(Number)));
}

test("T3009: the lines and circles are at the program's numbers, by the axes' labels", async () => {
  const s = await media("stall.js");
  const r = result();
  for (const size of [SIZE, { width: 300, height: 200 }]) {
    const {
      svg,
      points,
      areas: [area],
    } = s.stallSvg(s.stallCurve(r), size);
    const at = scales(svg);
    const [tx, ty] = [0.02, 0.02].map((v, k) => v * (k === 0 ? 800 / size.width : 500 / size.height));
    assert.strictEqual(points.length, 5);
    for (const [cls, key] of [
      ["stall", "CL"],
      ["lattice", "CL_lattice"],
    ] as const) {
      const [line, ...more] = pieces(svg, cls);
      assert.strictEqual(more.length, 0);
      assert.strictEqual(line.length, 5);
      line.forEach(([px, py], k) => {
        near(at.x(px), r.points[k].alpha, tx, `${cls} ${k}`);
        near(at.y(py), r.points[k][key] ?? Number.NaN, ty, `${cls} ${k}`);
      });
    }
    for (const p of points as { x: number; y: number; state: number }[]) {
      near(at.x(p.x), r.points[p.state].alpha, tx, "a point");
      near(at.y(p.y), r.points[p.state].CL ?? Number.NaN, ty, "a point");
      const cls = r.points[p.state].on_branch ? "state" : "state apart";
      assert.ok(svg.includes(`<circle class="${cls}" cx="${p.x.toFixed(2)}" cy="${p.y.toFixed(2)}"`));
    }
    // The largest lift's ring and the line where stall starts.
    const ring = /<circle class="peak" cx="([^"]+)" cy="([^"]+)"/.exec(svg);
    const start = /<path class="onset" d="M ([\d.]+) /.exec(svg);
    assert.ok(ring && start && r.CLmax && r.onset);
    near(at.x(Number(ring[1])), r.CLmax.alpha, tx, "the largest lift");
    near(at.y(Number(ring[2])), r.CLmax.CL, ty, "the largest lift");
    near(at.x(Number(start[1])), r.onset.alpha, tx, "the start of stall");
    assert.deepStrictEqual(
      [area.x, area.y],
      [
        { min: 0, max: 20 },
        { min: 0, max: 3 },
      ],
    );
    assert.deepStrictEqual([at.xs[0], at.xs.at(-1), at.ys[0], at.ys.at(-1)], [0, 20, 0, 3]);
    assert.ok(area.box.left >= 0 && area.box.right <= size.width && area.box.bottom < size.height);
  }
});

test("T3009: the labels, and the numbers beside the mouse", async () => {
  const s = await media("stall.js");
  const curve = s.stallCurve(result());
  const { svg } = s.stallSvg(curve, SIZE);
  const text = (cls: string) => new RegExp(`<text class="${cls}"[^>]*>([^<]*)</text>`).exec(svg)?.[1];
  assert.strictEqual(text("peak-text"), "largest CL 1.27 at 10 deg");
  assert.strictEqual(text("onset-text"), "stall starts at 10.87 deg, strip 6 (Wing, y 2.174)");
  assert.deepStrictEqual(s.stallLines(curve.points[0]), [
    "alpha 0 deg",
    "CL 0.7666",
    "the lattice's CL 0.87824",
    "CDvis 0.017743",
    "Cm 0.070643",
    "no strip stalled",
  ]);
  assert.strictEqual(s.stallLines(curve.points[3])[5], "14 strips stalled");
  const one = { ...curve.points[2], stalled: 1, onBranch: false, CDvis: null, roll: {} };
  assert.deepStrictEqual(s.stallLines(one).slice(-3), [
    "the lattice's CL 1.8241",
    "1 strip stalled",
    "does not continue the state before it",
  ]);
  // The largest lift's label doesn't cross the line where stall starts, and is under the curve.
  const line = Number(/<path class="onset" d="M ([\d.]+) /.exec(svg)?.[1]);
  const [, lx, ly] = /<text class="peak-text" x="([^"]+)" y="([^"]+)"/.exec(svg) ?? [];
  const ring = Number(/<circle class="peak" cx="[^"]+" cy="([^"]+)"/.exec(svg)?.[1]);
  assert.ok(Number(lx) + 3.1 * "largest CL 1.27 at 10 deg".length < line, `${lx}, ${line}`);
  assert.ok(Number(ly) - 12 > ring + 6, `${ly}, ${ring}`);
  // Without room for the strip it goes; in a narrow panel both are in fewer words (T3439), inside the plot.
  const less = s.stallSvg(curve, { width: 480, height: 300 }).svg as string;
  assert.ok(less.includes(">stall starts at 10.87 deg<") && less.includes(">largest CL 1.27 at 10 deg<"));
  const thin = s.stallSvg(curve, { width: 320, height: 300 });
  const label = /<text class="peak-text" x="([^"]+)"[^>]* text-anchor="middle">([^<]*)</.exec(thin.svg);
  assert.ok(label && label[2] === "CL 1.27 at 10 deg");
  const half = 3.1 * label[2].length;
  assert.ok(Number(label[1]) - half >= thin.areas[0].box.left - 0.01, label[1]);
  assert.ok(Number(label[1]) + half <= thin.areas[0].box.right + 0.01, label[1]);
  assert.match(thin.svg, />stall at 10\.87 deg</);
  // The label of a stall in the plot's right half is left of its line.
  const late = s.stallSvg({ ...curve, onset: { alpha: 19, at: "" } }, SIZE).svg as string;
  assert.match(late, /<text class="onset-text"[^>]* text-anchor="end">stall starts at 19 deg<\/text>/);
  assert.match(svg, /<text class="onset-text"[^>]* text-anchor="end">stall starts at 10\.87 deg/);
  const early = s.stallSvg({ ...curve, onset: { ...curve.onset, alpha: 9.775 } }, SIZE).svg as string;
  assert.match(early, /<text class="onset-text" x="[^"]+" y="[^"]+">stall starts at 9\.775 deg, strip 6 /);
  // T3559: a sweep that is stalled from its first state on says so, as `volar stall` does, and one
  // where no state nearer the start solved that it lies before; with `below` nothing changes.
  const at = { strip: 6, surface: "Wing", y: 2.17368 };
  const [starts, r] = [{ alpha: 10.8691, at }, read("stall.json")];
  const words = (onset: object, key = "onset") => {
    const c = s.stallCurve({ ...r, onset: null, [key]: onset });
    const svg = s.stallSvg(c, { width: 1200, height: 500 }).svg as string;
    return [...svg.matchAll(/<text class="onset-text"[^>]*>([^<]*)</g)].map((m) => m[1]).join("; ");
  };
  const strip = "strip 6 (Wing, y 2.174)";
  const [first, before] = [
    { ...starts, below: null, message: null },
    { ...starts, below: null, message: "no" },
  ];
  assert.strictEqual(words({ ...starts, below: 9.7, message: null }), `stall starts at 10.87 deg, ${strip}`);
  assert.strictEqual(words(first), `stalled from the first state on, 10.87 deg, most on ${strip}`);
  assert.strictEqual(words(before), `stall starts before 10.87 deg, ${strip}`);
  assert.strictEqual(
    words(first, "onset_down"),
    `stalled upside down from the first state on, 10.87 deg, most on ${strip}`,
  );
  assert.strictEqual(words(before, "onset_down"), `stall upside down starts before 10.87 deg, ${strip}`);
  const kinds = [first, before, { ...starts, below: 9.7 }].map((o) => s.stallCurve({ ...r, onset: o }).onset);
  assert.deepStrictEqual(
    kinds.map((o) => [s.SHORT.onset(o), s.SHORT.down(o)]),
    [
      ["stalled from 10.87 deg", "upside down from 10.87 deg"],
      ["stall before 10.87 deg", "upside down before 10.87 deg"],
      ["stall at 10.87 deg", "upside down at 10.87 deg"],
    ],
  );
});

test("T3433, T3439: the three labels are clear of the lines and of one another, in wide and narrow panels", async () => {
  const s = await media("stall.js");
  type Box = { left: number; right: number; top: number; bottom: number };
  const dropped = JSON.parse(
    fs.readFileSync(path.resolve(ROOT, "../../tests/data/plots/dropped-wing/stall.json"), "utf8"),
  );
  for (const [name, answer] of [
    ["test", result()],
    ["dropped-wing", dropped],
  ]) {
    const curve = s.stallCurve(answer);
    for (const roll of name === "test" ? [null] : [null, s.SPINS.right]) {
      for (const width of [280, 320, 360, 480, 720, 1200]) {
        const what = `${name}, ${roll}, ${width}`;
        const { svg, areas } = s.stallSvg(curve, { width, height: 500 }, s.stallAxes(curve), roll);
        const labels = [
          ...svg.matchAll(/<text class="(peak|onset|rolls)-text" x="([^"]+)" y="([^"]+)"([^>]*)>([^<]*)</g),
        ].map(([, name, x, y, anchor, words]) => {
          const half = (6.2 * words.length) / 2;
          const to = anchor === "" ? half : anchor.includes("end") ? -half : 0;
          return { name, words, box: s.labelBox({ x: Number(x) + to, y: Number(y) }, 2 * half) as Box };
        });
        assert.deepStrictEqual(
          labels.map((l) => l.name),
          roll === null ? ["onset", "peak"] : ["onset", "rolls", "peak"],
        );
        const full: Record<string, string> = {
          peak: s.peakText(curve.peak),
          onset: s.onsetText({ ...curve.onset, at: "" }),
          rolls: roll === null ? "" : s.rollsText(curve.rollsFrom),
        };
        const few: Record<string, string> = {
          peak: s.SHORT.peak(curve.peak),
          onset: s.SHORT.onset(curve.onset),
          rolls: roll === null ? "" : s.SHORT.rolls(curve.rollsFrom),
        };
        const plot = areas[0].box as Box;
        const [, cx, cy] = (/<circle class="peak" cx="([^"]+)" cy="([^"]+)"/.exec(svg) ?? []).map(Number);
        const ring = { left: cx - 6, right: cx + 6, top: cy - 6, bottom: cy + 6 };
        const apart = (a: Box, b: Box) =>
          a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
        for (const [k, { name, words, box }] of labels.entries()) {
          const of = `${what}: ${words}`;
          assert.ok(box.left >= plot.left - 0.01 && box.right <= plot.right + 0.01, of);
          assert.ok(box.top >= plot.top && box.bottom <= plot.bottom, of);
          assert.ok(apart(box, ring), of);
          assert.ok(
            labels.slice(k + 1).every((l) => apart(box, l.box)),
            of,
          );
          // All of the words where there is width for them.
          assert.ok(words.startsWith(full[name]) || (width < 720 && words === few[name]), of);
        }
        for (const cls of ["stall", "lattice"]) {
          // The second path of the class: the first is the key's.
          const d = [...svg.matchAll(new RegExp(`<path class="${cls}" d="([^"]+)"`, "g"))][1][1] as string;
          const at = d.split(/[ML] /).filter((p) => p !== "");
          const points = at.map((p) => p.trim().split(" ").map(Number));
          assert.strictEqual(points.length, curve.points.length);
          for (const [i, p] of points.entries()) {
            for (const { box, words } of labels) {
              assert.ok(i === 0 || !s.crosses(points[i - 1], p, box), `${what}: ${cls} ${i} ${words}`);
            }
          }
        }
        // Clear of the upright lines too but in the narrowest panels.
        for (const [, at] of svg.matchAll(/<path class="(?:onset|rolls-from)" d="M ([\d.]+) /g)) {
          for (const { box, words } of labels) {
            const clear = Number(at) <= box.left + 0.01 || Number(at) >= box.right - 0.01;
            assert.ok(width < 360 || clear, `${what}: ${at} ${words}`);
          }
        }
      }
    }
  }
});

test("T3443: every text of the picture ends inside it, and the keys have a line of their own, in wide and narrow panels", async () => {
  const s = await media("stall.js");
  const answer = JSON.parse(
    fs.readFileSync(path.resolve(ROOT, "../../tests/data/plots/dropped-wing/stall.json"), "utf8"),
  );
  // A wing whose roll drives itself in the middle has the shades' words too.
  const damped = (at5: number) => ({
    ...answer,
    points: answer.points.map((p: object, k: number) => ({ ...p, Clp: k === 5 ? at5 : -0.5 })),
  });
  const [calm, driven] = [damped(-0.5), damped(0.1)];
  const lines = new Set<number>();
  for (const [name, from] of Object.entries({ calm, driven })) {
    const curve = s.stallCurve(from);
    for (const roll of [null, ...(s.rolls(curve) as string[])]) {
      for (const width of [280, 320, 360, 480, 720, 1200]) {
        const what = `${name}, ${roll}, ${width}`;
        const { svg, areas } = s.stallSvg(curve, { width, height: 500 }, s.stallAxes(curve), roll);
        const names = [...svg.matchAll(/<text class="name" x="([^"]+)" y="([^"]+)">([^<]*)</g)].map((m) => ({
          left: Number(m[1]) - 30,
          right: Number(m[1]) + 6.2 * m[3].length,
          y: Number(m[2]),
          words: m[3] as string,
        }));
        const spun = Object.values(s.SPINS).includes(roll);
        const shaded = name === "driven" && roll !== null;
        const words = names.map((n) => n.words);
        assert.strictEqual(words.length, 2 + (spun ? 3 : 0) + (shaded ? 1 : 0), what);
        assert.strictEqual(
          words.some((w) => w.endsWith("drives itself (Clp above 0)")),
          shaded,
          what,
        );
        const lined = ["settles at", "driven from", "after a harder push"];
        assert.ok(
          lined.every((w) => words.includes(w) === spun),
          what,
        );
        for (const [k, n] of names.entries()) {
          assert.ok(n.left >= 0 && n.right <= width, `${what}: ${n.words} ${n.right}`);
          for (const o of names.slice(k + 1)) {
            const apart = Math.abs(n.y - o.y) >= 16 || n.right <= o.left || o.right <= n.left;
            assert.ok(apart, `${what}: ${n.words}, ${o.words}`);
          }
        }
        if (roll === null) {
          continue;
        }
        // The lower plot's key is between the plots, clear of the angles' marks.
        const [upper, lower] = areas.map((a: { box: { top: number; bottom: number } }) => a.box);
        const own = names.filter((n) => n.y > upper.bottom);
        assert.strictEqual(own.length, names.length - 2, what);
        assert.ok(
          own.every((n) => n.y - 11 > upper.bottom && n.y + 4 < lower.top),
          what,
        );
        assert.ok(lower.bottom - lower.top > 100, what);
        lines.add(new Set(own.map((n) => n.y)).size);
      }
    }
  }
  assert.deepStrictEqual([...lines].sort(), [0, 1, 2, 3]);
});

test("T3433: a label's place is the wanted one, else the nearest free one, else none", async () => {
  const s = await media("stall.js");
  const plot = { left: 0, right: 200, top: 0, bottom: 100 };
  const want = { x: 100, y: 50 };
  const at = (lines: number[][][], others: object[] = [], width = 40) => {
    const spot = s.labelSpot(want, width, plot, lines, others);
    return spot === null ? null : [spot.x, spot.y];
  };
  assert.deepStrictEqual(at([]), [100, 50]);
  // A level line just touching the box's lower edge leaves it; one through it moves it a little down.
  const level = (y: number) => [
    [0, y],
    [200, y],
  ];
  assert.deepStrictEqual(at([level(54)]), [100, 50]);
  const moved = at([level(45)]);
  assert.ok(
    moved !== null && moved[1] - 11 >= 45 && moved[1] < 45 + 11 + 6 && Math.abs(moved[0] - 100) <= 3,
    `${moved}`,
  );
  // Another label in the way, and a plot full of lines.
  const beside = at([], [{ left: 90, right: 200, top: 0, bottom: 100 }]);
  assert.ok(beside !== null && beside[0] + 20 <= 90 && beside[0] + 20 > 84, `${beside}`);
  assert.strictEqual(at([10, 20, 30, 40, 50, 60, 70, 80, 90].map(level)), null);
  // A wide label is moved into the plot.
  assert.deepStrictEqual(at([], [], 200), [100, 50]);
  assert.deepStrictEqual(s.labelSpot({ x: 190, y: 50 }, 40, plot, [], []).x, 180);
  // A line that ends before the box, one inside it, and one along its edge.
  const box = { left: 10, right: 20, top: 10, bottom: 20 };
  assert.ok(!s.crosses([0, 15], [9, 15], box));
  assert.ok(s.crosses([12, 12], [13, 14], box));
  assert.ok(!s.crosses([0, 10], [30, 10], box));
  assert.ok(!s.crosses([0, 15], [15, 30], box) && s.crosses([0, 15], [30, 16], box));
});

test("T4035: a state that comes back from a later angle says from which", async () => {
  const s = await media("stall.js");
  const r = result();
  const words = (from: unknown, on = false) => {
    Object.assign(r.points[2], { on_branch: on, from });
    return (s.stallLines(s.stallCurve(r).points[2]) as string[]).slice(-2);
  };
  const [before, at, after] = [1, 2, 3].map((k) => r.points[k].alpha);
  const apart = "does not continue the state before it";
  assert.deepStrictEqual(words(after), [apart, `comes back from the state at ${after} deg`]);
  // Nearest to an earlier one, from the strips as drawn, an older program's answer, and on the branch.
  for (const from of [before, at, null, undefined]) {
    assert.strictEqual(words(from)[1], apart, `${from}`);
  }
  assert.ok(!words(after, true).some((l) => l.includes("state")));
});

test("T3009: a state without a solution, and one off the branch", async () => {
  const s = await media("stall.js");
  const r = result();
  Object.assign(r.points[2], { CL: null, CDvis: null, stalled: [], message: "no solution" });
  r.points[3].on_branch = false;
  r.points[4].on_branch = true;
  const curve = s.stallCurve(r);
  const { svg, points } = s.stallSvg(curve, SIZE);
  assert.deepStrictEqual(
    points.map((p: { state: number }) => p.state),
    [0, 1, 3, 4],
  );
  // The line has a gap there; the lattice's goes on.
  assert.deepStrictEqual(
    pieces(svg, "stall").map((p) => p.length),
    [2, 2],
  );
  assert.deepStrictEqual(
    pieces(svg, "lattice").map((p) => p.length),
    [5],
  );
  assert.strictEqual((svg.match(/class="state apart"/g) ?? []).length, 1);
  assert.strictEqual((svg.match(/class="state"/g) ?? []).length, 3);
});

test("T3009: nothing solved, nothing to mark, and answers that are no curve", async () => {
  const s = await media("stall.js");
  const r = result();
  for (const none of [null, undefined, {}, { points: [] }, { points: r.points.map((p) => ({ ...p, CL: null })) }]) {
    assert.strictEqual(s.stallCurve(none), null);
  }
  const curve = s.stallCurve({ ...r, CLmax: null, onset: null });
  assert.deepStrictEqual([curve.peak, curve.onset], [null, null]);
  const { svg } = s.stallSvg(curve, SIZE);
  assert.doesNotMatch(svg, /peak|onset/);
  // One angle still has axes around it.
  const alone = s.stallAxes(s.stallCurve({ ...r, points: [r.points[1]] }));
  assert.ok(alone.x.min <= 5 && alone.x.max > 5 && alone.y.min === 0 && alone.y.max >= 1.35);
  // "NaN" and its kin are texts in the JSON.
  const odd = s.stallCurve({ ...r, points: [{ ...r.points[0], CL_lattice: "NaN" }, r.points[1]] });
  assert.strictEqual(odd.points[0].lattice, null);
});

test("T3009: limits cut the plot, and the marks outside them go", async () => {
  const s = await media("stall.js");
  const curve = s.stallCurve(result());
  const axes = { x: { min: 12, max: 20, step: 2 }, y: { min: 0.8, max: 1.3, step: 0.1 } };
  const { svg, points } = s.stallSvg(curve, SIZE, axes);
  assert.deepStrictEqual(
    points.map((p: { state: number }) => p.state),
    [3, 4],
  );
  assert.doesNotMatch(svg, /class="(peak|onset)/);
  assert.match(svg, /<g clip-path="url\(#limits\)"><path class="lattice"/);
});

test("T3466: the part of a curve on polars carried on past their end is dashed, and a hover counts the strips", async () => {
  const s = await media("stall.js");
  const [plain, held] = [read("stall-on.json"), read("stall-held-on.json")];
  // A state without a solution has no step on either side.
  Object.assign(plain.points[1], { CL: null, stalled: [], made_up: null, message: "no solution" });
  const curve = s.stallCurve(plain, held);
  const axes = { ...s.stallAxes(curve), roll: s.rollAxis(curve, "trim(elevator)") };
  const { svg } = s.stallSvg(curve, SIZE, axes, "trim(elevator)");
  /** Each path of the class: its pieces' numbers of points, those of one point left out. */
  const pieces = (cls: string) =>
    [...(svg as string).matchAll(new RegExp(`<path class="${cls}" d="([^"]*)"`, "g"))]
      .map(([, d]) => d.split("M ").map((part) => part.split("L").length))
      .map((n) => n.filter((k) => k > 1));
  // Every step between two states that solved is in one of the two paths: whole where neither has a strip past the end.
  const steps = ({ points }: Result) => {
    const kinds = points.slice(1).map((p, k) => {
      const before = points[k];
      const made = [before, p].some((q) => (q.made_up ?? []).length > 0);
      return before.CL === null || p.CL === null ? "" : made ? "dashed" : "whole";
    });
    return ["whole", "dashed"].map((kind) => kinds.filter((k) => k === kind).length);
  };
  const drawn = (...paths: [cls: string, at: number][]) =>
    paths.map(([cls, at]) => (pieces(cls)[at] ?? []).reduce((n: number, k: number) => n + k - 1, 0));
  // The first path of a class is the key's line, but for the curve in trim's dashes, which have none.
  const [own, other] = [steps(plain), steps(held)];
  assert.ok(own[0] > 3 && own[1] > 0 && other[0] > 3 && other[1] > 0, String([own, other]));
  assert.deepStrictEqual(drawn(["stall", 1], ["stall made-up", 1]), own);
  assert.deepStrictEqual(drawn(["held", 1], ["held made-up", 0]), other);
  assert.deepStrictEqual(drawn(["held", 2], ["held made-up", 1]), other);
  assert.ok(svg.includes(">past the polars&apos; end<") || svg.includes(">past the polars' end<"), "the key");
  const lines = (k: number) => s.stallLines(curve.points[k]) as string[];
  const k = plain.points.findIndex((p) => (p.made_up ?? []).length > 1);
  assert.ok(lines(k).includes(`${plain.points[k].made_up?.length} strips past the polar's end, made up`));
  assert.ok(s.stallLines({ ...curve.points[k], madeUp: 1 }).includes("1 strip past the polar's end, made up"));
  assert.ok(!lines(0).some((l) => l.includes("made up")));
  // The saved file has the dashes too, and a curve without such a strip has neither them nor the key.
  const file = s.stallFile(curve, SIZE, axes, { heading: "h", notes: [], roll: "trim(elevator)" }) as string;
  assert.ok(file.includes("path.made-up { stroke-dasharray: 3 3; }"));
  const without = s.stallSvg(s.stallCurve(result(), inTrim()), SIZE).svg as string;
  assert.ok(!without.includes("made-up") && !without.includes("past the polars"));
});

test("T3473: the peak at the stall has a ring and a label where the lift climbs past it again", async () => {
  const s = await media("stall.js");
  const [plain, held] = [read("stall-on.json"), read("stall-held-on.json")];
  // Two states far past the stall that lift more, as those of a plate do.
  const again = (r: Result, first: { CL: number; alpha: number }) => {
    const points = r.points.map((p, k) => (k < 6 ? p : { ...p, CL: 2 + k / 100, message: null }));
    return { ...r, points, CLmax: { alpha: 28, CL: 2.07 }, first_peak: first };
  };
  const own = { alpha: 12, CL: plain.points[3].CL ?? 0 };
  const other = { alpha: 8, CL: held.points[2].CL ?? 0 };
  const texts = (svg: string) => [...svg.matchAll(/<text class="first-text"[^>]*>([^<]*)</g)].map(([, t]) => t);
  const rings = (svg: string) =>
    [...svg.matchAll(/<circle class="peak" cx="([\d.]+)" cy="([\d.]+)"/g)].map(([, x, y]) => `${x} ${y}`);
  const curve = s.stallCurve(again(plain, own), again(held, other));
  const { svg, points } = s.stallSvg(curve, SIZE);
  assert.deepStrictEqual(texts(svg), ["first peak 1.294 at 12 deg", "held: first peak 1.179 at 8 deg"]);
  const at = (state: number, held: boolean) => {
    type Drawn = { x: number; y: number; state: number; held?: boolean };
    const p = (points as Drawn[]).find((q) => q.state === state && (q.held === true) === held);
    return p === undefined ? "" : `${p.x.toFixed(2)} ${p.y.toFixed(2)}`;
  };
  assert.deepStrictEqual(rings(svg), [at(7, false), at(7, true), at(3, false), at(2, true)]);
  // The plot as it was without one.
  const before = s.stallSvg(s.stallCurve(plain, held), SIZE).svg as string;
  assert.deepStrictEqual([texts(before), rings(before).length], [[], 2]);
  assert.ok((s.stallStyles(() => "") as string[]).some((rule) => rule.includes(".first-text")));
});

test("T3009: the saved file has the heading, the notes and its own styles", async () => {
  const s = await media("stall.js");
  const curve = s.stallCurve(result());
  const notes = [{ x: 0.5, y: 0.5, text: "flap up" }];
  const file = s.stallFile(
    curve,
    SIZE,
    s.stallAxes(curve),
    { heading: "test.avl, case 1", notes },
    { blue: "#123456" },
  );
  assert.match(file, />test\.avl, case 1<\/text>/);
  assert.match(file, />flap up<\/text><\/svg>\n<\/svg>\n$/);
  assert.ok(file.includes(".stall { fill: none; stroke: #123456;"), file);
  assert.doesNotMatch(file, /undefined|NaN/);
  // The panel's style sheet draws the same classes.
  const page = fs.readFileSync(path.join(ROOT, "src/panels/stall.ts"), "utf8");
  for (const rule of s.stallStyles(() => "") as string[]) {
    for (const cls of rule.split("{")[0].match(/\.[\w-]+/g) ?? []) {
      assert.ok(page.includes(cls), cls);
    }
  }
});

test("T3020: the lower plot is at `--damping`'s numbers, over the same angles", async () => {
  const s = await media("stall.js");
  const r = result();
  const curve = s.stallCurve(r);
  assert.deepStrictEqual(s.rolls(curve), [
    "Clp",
    ...Object.keys(r.points[0].Cl_d ?? {}).map((name) => `Cl_d(${name})`),
    // T3704: the yawing moments of the same roll and controls.
    "Cnp",
    ...Object.keys(r.points[0].Cl_d ?? {}).map((name) => `Cn_d(${name})`),
    // T3706: both moments of a yaw rate.
    "Clr",
    "Cnr",
    "Cm",
  ]);
  assert.ok(s.rolls(curve).includes("Cl_d(aileron)"));
  for (const [name, of] of [
    ["Clp", (p: Point) => p.Clp],
    ["Cl_d(aileron)", (p: Point) => p.Cl_d?.aileron ?? null],
    ["Cnp", (p: Point) => p.Cnp],
    ["Cnr", (p: Point) => p.Cnr],
    ["Cn_d(aileron)", (p: Point) => p.Cn_d?.aileron ?? null],
    ["Cm", (p: Point) => p.Cm],
  ] as const) {
    const {
      svg,
      points,
      areas: [area],
    } = s.stallSvg(curve, SIZE, s.stallAxes(curve), name);
    const own = s.rollAxis(curve, name);
    const lower = (points as { x: number; y: number; state: number; roll?: boolean }[]).filter((p) => p.roll);
    const upper = (points as { x: number; y: number; state: number; roll?: boolean }[]).filter((p) => !p.roll);
    assert.deepStrictEqual([lower.length, upper.length], [5, 5]);
    // The axis of the lower plot, from its own labels.
    const ticks = [...svg.matchAll(/<text class="tick" x="[^"]+" y="([^"]+)" text-anchor="end">([^<]+)<\/text>/g)]
      .map((m) => [Number(m[1]) - 4, Number(m[2])])
      .filter(([y]) => y > area.box.bottom + 10);
    const [a, b] = [ticks[0], ticks[ticks.length - 1]];
    near(Math.min(a[1], b[1]), own.min, 1e-12, "the lowest label");
    near(Math.max(a[1], b[1]), own.max, 1e-12, "the highest label");
    const value = (y: number) => a[1] + ((y - a[0]) / (b[0] - a[0])) * (b[1] - a[1]);
    const [line, ...more] = pieces(svg, "roll");
    assert.strictEqual(more.length, 0);
    r.points.forEach((p, k) => {
      near(value(line[k][1]), of(p) ?? Number.NaN, (own.max - own.min) / 1000, `${name} at ${p.alpha}`);
      near(lower[k].y, line[k][1], 0.01, "the circle");
      near(lower[k].x, upper[k].x, 1e-9, "the angle");
    });
    assert.ok(Math.max(...upper.map((p) => p.y)) < Math.min(...lower.map((p) => p.y)));
    // T3367: each plot's own area: a state's place in it is at its values.
    const { areas } = s.stallSvg(curve, SIZE, s.stallAxes(curve), name);
    assert.deepStrictEqual(
      areas.map((a: { part: string }) => a.part),
      ["CL", name],
    );
    for (const [a, states, v] of [
      [areas[0], upper, (p: Point) => p.CL],
      [areas[1], lower, of],
    ] as const) {
      states.forEach((p) => {
        const u = (p.x - a.box.left) / (a.box.right - a.box.left);
        const w = (a.box.bottom - p.y) / (a.box.bottom - a.box.top);
        near(a.x.min + u * (a.x.max - a.x.min), r.points[p.state].alpha, 1e-9, "its angle");
        near(a.y.min + w * (a.y.max - a.y.min), v(r.points[p.state]) ?? Number.NaN, 1e-9, "its value");
      });
    }
    assert.ok(svg.includes(`>${name}</text>`));
    assert.strictEqual(svg.split(">alpha (deg)<").length, 2, "one name under both plots");
  }
  // Without it the plot is the lift's alone, as large as before.
  const alone = s.stallSvg(curve, SIZE);
  assert.ok(!/class="(state )?(roll|drives)"/.test(alone.svg));
  assert.strictEqual(alone.points.length, 5);
  assert.deepStrictEqual(
    alone.areas.map((a: { part: string }) => a.part),
    ["CL"],
  );
});

test("T3710: the angle from which a control rolls the other way is a line over both plots", async () => {
  const s = await media("stall.js");
  const r = result() as Result & { roll_reversals?: { Cl_d: Record<string, { alpha: number; except: number }> } };
  const curve = s.stallCurve(r);
  // The recorded answer's own sign change: from 20 deg on.
  const rolls = r.points.map((p) => p.Cl_d?.aileron ?? 0);
  assert.strictEqual(r.points[rolls.findIndex((v) => v < 0)].alpha, 20);
  assert.deepStrictEqual(curve.turned, { "Cl_d(aileron)": 20 });
  const axes = s.stallAxes(curve);
  const marks = (svg: string) => [...svg.matchAll(/<path class="rolls-from" d="M ([\d.]+) /g)].map((m) => Number(m[1]));
  const words = (svg: string) => [...svg.matchAll(/<text class="rolls-text"[^>]*>([^<]*)</g)].map((m) => m[1]);
  const at = (alpha: number) => ({ ...curve, turned: { "Cl_d(aileron)": alpha } });
  for (const [from, width, said] of [
    [20, 800, "rolls the other way from 20 deg"],
    [12.5, 800, "rolls the other way from 12.5 deg"],
    [12.5, 280, "other way from 12.5 deg"],
  ] as const) {
    const { svg, areas } = s.stallSvg(at(from), { width, height: 500 }, axes, "Cl_d(aileron)");
    assert.strictEqual(marks(svg).length, 2);
    for (const [k, x] of marks(svg).entries()) {
      const { box, x: axis } = areas[k];
      near(x, box.left + ((from - axis.min) / (axis.max - axis.min)) * (box.right - box.left), 0.01, `mark ${k}`);
    }
    assert.deepStrictEqual(words(svg), [said]);
  }
  // T3713: a wing that stalls upside down has its own, on the other side, beside the first or alone.
  const other = { Clp: null, Cl_d: { aileron: { alpha: 2.5, except: 1 } } };
  const both = s.stallCurve({ ...r, roll_reversals_down: other });
  assert.deepStrictEqual([both.turned, both.turnedDown], [curve.turned, { "Cl_d(aileron)": 2.5 }]);
  assert.deepStrictEqual(curve.turnedDown, {});
  for (const [c, froms, said] of [
    [both, [20, 2.5], ["rolls the other way from 20 deg", "rolls the other way from 2.5 deg down"]],
    [{ ...both, turned: {} }, [2.5], ["rolls the other way from 2.5 deg down"]],
  ] as const) {
    const { svg, areas } = s.stallSvg(c, { width: 800, height: 500 }, axes, "Cl_d(aileron)");
    const { box, x: axis } = areas[0];
    const places = froms.map((a) => box.left + ((a - axis.min) / (axis.max - axis.min)) * (box.right - box.left));
    const found = marks(svg);
    assert.strictEqual(found.length, 2 * froms.length);
    found.forEach((x, k) => near(x, places[k % froms.length], 0.01, `line ${k}`));
    assert.deepStrictEqual(words(svg), said);
  }
  assert.strictEqual(s.stallSvg(both, SIZE, axes, "Clp").svg, s.stallSvg(curve, SIZE, axes, "Clp").svg);
  // No line for a control that never turns round, under another choice, past the axis, or in an older program's answer.
  const plain = s.stallCurve({ ...r, roll_reversals: undefined });
  assert.deepStrictEqual(plain.turned, {});
  for (const [c, name] of [
    [curve, "Cl_d(rudder)"],
    [curve, "Cn_d(aileron)"],
    [curve, "Clp"],
    [curve, null],
    [at(40), "Cl_d(aileron)"],
    [plain, "Cl_d(aileron)"],
  ] as const) {
    const { svg } = s.stallSvg(c, SIZE, axes, name);
    assert.doesNotMatch(svg, /rolls-/, String(name));
    assert.strictEqual(svg, s.stallSvg({ ...plain }, SIZE, axes, name).svg);
  }
});

test("T3711: each label beside an upright line is beside its own", async () => {
  const s = await media("stall.js");
  const curve = s.stallCurve(read("stall-fine.json"));
  const axes = s.stallAxes(curve);
  /** The upright lines' places and each label's `[left, right]`, "rolls" and "onset". */
  const drawn = (width: number, roll: string | null) => {
    const { svg } = s.stallSvg(curve, { width, height: 500 }, axes, roll);
    const line = (cls: string) => Number(new RegExp(`<path class="${cls}" d="M ([\\d.]+) `).exec(svg)?.[1] ?? NaN);
    const label = (cls: string) => {
      const m = new RegExp(`<text class="${cls}-text" x="([^"]+)" y="[^"]+"([^>]*)>([^<]*)<`).exec(svg);
      assert.ok(m !== null, `${cls} at ${width}`);
      const [at, wide] = [Number(m[1]), 6.2 * m[3].length];
      return m[2].includes("end") ? [at - wide, at] : [at, at + wide];
    };
    return { onset: line("onset"), rolls: line("rolls-from"), label };
  };
  for (const width of [480, 600, 720, 800, 1000, 1200]) {
    // The stall's words left of their line, for the other line is close at its right.
    const { onset, rolls, label } = drawn(width, "Cl_d(aileron)");
    assert.ok(rolls - onset > 20 && rolls - onset < 80, `${onset} ${rolls}`);
    const [, end] = label("onset");
    assert.ok(onset - end > 3 && onset - end < 7, `${width}: ${onset} ${end}`);
    // Without the other line they stay at its right, or left where the plot has more room.
    const alone = drawn(width, "Clp");
    assert.ok(Number.isNaN(alone.rolls));
    const [from, to] = alone.label("onset");
    assert.ok(Math.min(Math.abs(from - onset), Math.abs(onset - to)) < 7, `${width}: ${from} ${to}`);
    if (width >= 600) {
      const [start] = label("rolls");
      assert.ok(start - rolls > 3 && start - rolls < 8, `${width}: ${rolls} ${start}`);
    }
  }
});

test("T3020: a roll drives itself between the zeros of the damping", async () => {
  const s = await media("stall.js");
  const curve = (clp: (number | null)[], alphas = clp.map((_, k) => 2 * k)) =>
    s.stallCurve({
      points: clp.map((v, k) => ({ alpha: alphas[k], CL: 1, CL_lattice: 1, CDvis: 0, stalled: [], Clp: v, Cl_d: {} })),
      CLmax: null,
      onset: null,
    });
  const ranges = (clp: (number | null)[], alphas?: number[]) => s.drivenRanges(curve(clp, alphas));
  assert.deepStrictEqual(ranges([-1, -1, -0.5]), []);
  assert.deepStrictEqual(ranges([-1, 1, 1, -3]), [[1, 4.5]]);
  assert.deepStrictEqual(ranges([-1, 1, -1, 1]), [
    [1, 3],
    [5, 6],
  ]);
  assert.deepStrictEqual(ranges([1, 1]), [[0, 2]], "from the first angle to the last");
  assert.deepStrictEqual(ranges([-1, 0, -1]), [], "zero itself drives nothing");
  assert.deepStrictEqual(ranges([-1, 1, null, 1, 1]), [
    [1, 2],
    [6, 8],
  ]);
  assert.deepStrictEqual(ranges([1]), []);
  assert.deepStrictEqual(ranges([-1, 3, -1], [0, 4, 0]), [[1, 1]], "up and back down");
  // The program's own curve: the shaded angles in both plots, as wide as the range.
  const real = s.stallCurve(result());
  const [[from, to], ...more] = s.drivenRanges(real);
  const [low, high] = [result().points[2], result().points[3]];
  assert.ok(low.Clp !== null && high.Clp !== null && low.Clp < 0 && high.Clp > 0 && more.length === 0);
  near(from, 10 + (5 * low.Clp) / (low.Clp - high.Clp), 1e-12, "the zero");
  assert.strictEqual(to, 20);
  const {
    svg,
    areas: [area],
  } = s.stallSvg(real, SIZE, s.stallAxes(real), "Clp");
  const shades = [...svg.matchAll(/<rect class="drives" x="([^"]+)" y="[^"]+" width="([^"]+)"/g)].map((m) => [
    Number(m[1]),
    Number(m[1]) + Number(m[2]),
  ]);
  assert.strictEqual(shades.length, 3, "two plots and the key");
  const across = (v: number) => area.box.left + (v / 20) * (area.box.right - area.box.left);
  for (const [a, b] of shades.slice(0, 2)) {
    near(a, across(from), 0.02, "from");
    near(b, across(to), 0.02, "to");
  }
  assert.ok(svg.includes("a roll drives itself (Clp above 0)"));
});

test("T3020: the lower axis, a missing number, the hover text and the file", async () => {
  const s = await media("stall.js");
  const r = result();
  // A control without a roll is a line on zero, not noise blown up.
  assert.deepStrictEqual(s.rollAxis(s.stallCurve(r), "Cl_d(elevator)"), { min: -0.001, max: 0.001, step: 0.0005 });
  const axis = s.rollAxis(s.stallCurve(r), "Cl_d(rudder)");
  assert.ok(axis.min < 0 && axis.max > 0);
  r.points[1].Clp = null;
  r.points[1].Cl_d = null;
  r.points[3].on_branch = false;
  r.points[4].on_branch = true;
  const curve = s.stallCurve(r);
  const { svg, points } = s.stallSvg(curve, SIZE, s.stallAxes(curve), "Cl_d(aileron)");
  assert.deepStrictEqual(
    pieces(svg, "roll").map((p) => p.length),
    [1, 3],
  );
  assert.strictEqual(points.filter((p: { roll?: boolean }) => p.roll).length, 4);
  assert.strictEqual(svg.split('class="state roll apart"').length, 2);
  const at0 = s.stallLines(curve.points[0], "Cl_d(aileron)") as string[];
  assert.ok(at0.includes("Clp -0.50966") && at0.includes("Cl_d(aileron) 0.0079254"), at0.join("; "));
  assert.ok(!s.stallLines(curve.points[0]).some((l: string) => l.startsWith("Cl")));
  assert.ok(!s.stallLines(curve.points[1], "Clp").some((l: string) => l.startsWith("Cl")));
  assert.strictEqual(s.stallLines(curve.points[0], "Clp").filter((l: string) => l.startsWith("Clp")).length, 1);
  // Typed limits cut the lower plot too, and a file has both.
  const axes = { ...s.stallAxes(curve), roll: { min: -1, max: 0.5, step: 0.5 } };
  const cut = s.stallSvg(curve, SIZE, axes, "Clp");
  assert.strictEqual(cut.points.filter((p: { roll?: boolean }) => p.roll).length, 3, "0.668 at 20 deg is above");
  const file = s.stallFile(curve, SIZE, axes, { heading: "h", notes: [], roll: "Clp" });
  assert.ok(file.includes('class="roll"') && file.includes(">Clp</text>"));
  // T3704: beside a control's yawing moment its rolling moment, and beside `Cnp` the damping alone.
  const yaw = (name: string) =>
    (s.stallLines(curve.points[4], name) as string[]).filter((l) => /^C[ln](p|_d)/.test(l)).map((l) => l.split(" ")[0]);
  assert.deepStrictEqual(yaw("Cn_d(aileron)"), ["Clp", "Cl_d(aileron)", "Cn_d(aileron)"]);
  assert.deepStrictEqual(yaw("Cnp"), ["Clp", "Cnp"]);
  assert.deepStrictEqual(yaw("Cl_d(aileron)"), ["Clp", "Cl_d(aileron)"]);
  // T3060: Cm is said once, whatever the lower plot has.
  for (const lower of [null, "Clp", "Cm"]) {
    const said = s.stallLines(curve.points[0], lower) as string[];
    assert.strictEqual(said.filter((l) => l.startsWith("Cm ")).length, 1, String(said));
  }
  // An answer without the damping has only Cm to pick, and an older program's nothing.
  const bare = r.points.map((p) => Object.fromEntries(Object.entries(p).filter(([k]) => !/^C[ln](p|r|_d)$/.test(k))));
  assert.deepStrictEqual(s.rolls(s.stallCurve({ ...r, points: bare })), ["Cm"]);
  const older = bare.map((p) => Object.fromEntries(Object.entries(p).filter(([k]) => k !== "Cm")));
  assert.deepStrictEqual(s.rolls(s.stallCurve({ ...r, points: older })), []);
});

test("T3401: a dropped wing's roll is at `--autorotation`'s rates, with gaps where every roll dies out", async () => {
  const s = await media("stall.js");
  const file = path.resolve(ROOT, "../../tests/data/plots/dropped-wing/stall.json");
  type Fast = { rate: number; from: number };
  type Side = { rate: number | null; from: number | null; Cn?: number | null; faster?: Fast[] };
  type Spun = Point & { autorotation: { right: Side; left: Side } | null };
  const read = () => JSON.parse(fs.readFileSync(file, "utf8")) as Omit<Result, "points"> & { points: Spun[] };
  const r = read();
  const curve = s.stallCurve(r);
  const right = s.SPINS.right as string;
  // The left wing's is the mirror image: no choice of its own.
  assert.deepStrictEqual(s.rolls(curve), ["Clp", "Cl_d(aileron)", "Cnp", "Cn_d(aileron)", "Clr", "Cnr", right, "Cm"]);
  const rates = r.points.map((p) => p.autorotation?.right.rate ?? null);
  assert.deepStrictEqual(
    rates.map((v) => v === null),
    [true, true, true, true, true, false, false, false],
  );
  const own = s.rollAxis(curve, right);
  const { svg, points, areas } = s.stallSvg(curve, SIZE, s.stallAxes(curve), right);
  const lower = (points as { x: number; y: number; state: number; roll?: boolean }[]).filter((p) => p.roll);
  assert.deepStrictEqual(
    lower.map((p) => p.state),
    [5, 6, 7],
  );
  const { box } = areas[1];
  for (const p of lower) {
    const v = own.min + ((box.bottom - p.y) / (box.bottom - box.top)) * (own.max - own.min);
    near(v, rates[p.state] ?? Number.NaN, 1e-9, `state ${p.state}`);
  }
  assert.deepStrictEqual(
    pieces(svg, "roll").map((p) => p.length),
    [3],
  );
  // T3404: the rate it is driven from is the dashed line, on the same axis.
  const starts = (points as { y: number; state: number; from?: boolean }[]).filter((p) => p.from);
  const [dashed, ...none] = pieces(svg, "from");
  assert.deepStrictEqual([starts.map((p) => p.state), dashed.length, none], [[5, 6, 7], 3, []]);
  starts.forEach((p, k) => {
    const v = own.min + ((box.bottom - p.y) / (box.bottom - box.top)) * (own.max - own.min);
    near(v, r.points[p.state].autorotation?.right.from ?? Number.NaN, 1e-9, `driven at state ${p.state}`);
    near(dashed[k][1], p.y, 0.01, "the line");
  });
  assert.ok(svg.includes(">settles at</text>") && svg.includes(">driven from</text>"));
  const damped = s.stallSvg(curve, SIZE, s.stallAxes(curve), "Clp");
  assert.ok(!/class="[^"]*from|settles at|rolls-/.test(damped.svg));
  // T3430: the angle from which every one rolls, over both plots, with its words in the upper one.
  const marks = (text: string) =>
    [...text.matchAll(/<path class="rolls-from" d="M ([\d.]+) ([\d.]+) V ([\d.]+)"/g)].map((m) =>
      m.slice(1).map(Number),
    );
  const [above, under, ...others] = marks(svg);
  assert.deepStrictEqual([curve.rollsFrom, others], [20, []]);
  assert.strictEqual(
    rates.findIndex((v) => v !== null),
    r.points.findIndex((p) => p.alpha === curve.rollsFrom),
  );
  for (const [k, mark] of [above, under].entries()) {
    const b = areas[k].box;
    const x = areas[k].x;
    near(mark[0], b.left + ((20 - x.min) / (x.max - x.min)) * (b.right - b.left), 0.01, `mark ${k}`);
    assert.ok(Math.abs(mark[1] - b.top) < 0.01 && Math.abs(mark[2] - b.bottom) < 0.01, String(mark));
  }
  const words = (text: string) => /<text class="rolls-text" x="([\d.]+)"([^>]*)>([^<]*)</.exec(text)?.slice(1);
  const [wx, anchor, said20] = words(svg) ?? [];
  assert.deepStrictEqual([Number(wx) > above[0], said20], [true, "keeps rolling from 20 deg"]);
  assert.doesNotMatch(anchor, /anchor/);
  // Left of its line where the plot ends; none past the axis or where every roll dies out.
  const late = s.stallSvg({ ...curve, rollsFrom: 28 }, SIZE, s.stallAxes(curve), right).svg as string;
  assert.ok(Number(words(late)?.[0]) < marks(late)[0][0] && words(late)?.[1].includes('text-anchor="end"'));
  for (const rollsFrom of [null, 40]) {
    assert.doesNotMatch(s.stallSvg({ ...curve, rollsFrom }, SIZE, s.stallAxes(curve), right).svg, /rolls-/);
  }
  assert.strictEqual(s.stallCurve({ ...r, autorotation_from: undefined }).rollsFrom, null);
  // T3551: the same wing upside down: a ring and words at its least lift, and its own dotted line.
  const minus = (v: number | null) => (v === null ? null : -v);
  const turned = {
    ...r,
    points: r.points.map((p) => ({
      ...p,
      alpha: -p.alpha,
      CL: minus(p.CL),
      CL_lattice: minus(p.CL_lattice),
      stalled: [],
      stalled_down: p.stalled,
    })),
    onset_down: { ...r.onset, alpha: -(r.onset?.alpha ?? 0) },
    CLmax: { CL: 0, alpha: 0 },
    onset: null,
    autorotation_from: null,
    CLmin: { CL: -(r.CLmax?.CL ?? 0), alpha: -(r.CLmax?.alpha ?? 0) },
    autorotation_down_from: -20,
  };
  const down = s.stallCurve(turned);
  assert.deepStrictEqual([down.least, down.rollsDown, down.rollsFrom], [turned.CLmin, -20, null]);
  const drawn = s.stallSvg(down, SIZE, s.stallAxes(down), right);
  const [frame, x, y] = [drawn.areas[0].box, drawn.areas[0].x, drawn.areas[0].y];
  const across = (a: number) => frame.left + ((a - x.min) / (x.max - x.min)) * (frame.right - frame.left);
  const up = (cl: number) => frame.bottom - ((cl - y.min) / (y.max - y.min)) * (frame.bottom - frame.top);
  const rings = (text: string) =>
    [...text.matchAll(/<circle class="peak" cx="([\d.]+)" cy="([\d.]+)"/g)].map((m) => m.slice(1).map(Number));
  const lowest = rings(drawn.svg).at(-1) ?? [];
  assert.strictEqual(rings(drawn.svg).length, 2);
  near(lowest[0], across(turned.CLmin.alpha), 0.01, "the least lift's ring");
  near(lowest[1], up(turned.CLmin.CL), 0.01, "the least lift's ring");
  const least = /<text class="least-text" x="[\d.]+" y="([\d.]+)"[^>]*>([^<]*)</.exec(drawn.svg) ?? [];
  assert.strictEqual(least[2], s.leastText(turned.CLmin));
  assert.ok(Number(least[1]) < lowest[1], "above the ring");
  const [mark, ...rest] = marks(drawn.svg);
  near(mark[0], across(-20), 0.01, "the line");
  assert.strictEqual(rest.length, 1);
  assert.strictEqual(words(drawn.svg)?.[2], "keeps rolling from -20 deg down");
  // T3557: where it starts, and how many strips are in it.
  const sinks = [...drawn.svg.matchAll(/<path class="onset" d="M ([\d.]+) /g)].map((m) => Number(m[1]));
  assert.strictEqual(sinks.length, 1);
  near(sinks[0], across(-(r.onset?.alpha ?? 0)), 0.01, "where it starts");
  const inverted = (text: string) => /<text class="onset-text"[^>]*>([^<]*)</.exec(text)?.[1];
  // The strip where there is room for it: not in the lower half of a plot this small.
  assert.strictEqual(inverted(drawn.svg), s.downText({ ...down.onsetDown, at: "" }));
  assert.match(s.downText(down.onsetDown), /^stall upside down starts at -\d+\.\d+ deg, strip \d+ \(Wing, y /);
  const n = r.points.at(-1)?.stalled.length ?? 0;
  const hover = s.stallLines(down.points.at(-1), right) as string[];
  assert.ok(n > 1 && hover.includes(`${n} strips stalled upside down`) && !hover.includes("no strip stalled"));
  assert.ok((s.stallLines(down.points[0], right) as string[]).includes("no strip stalled"));
  assert.strictEqual(curve.onsetDown, null);
  // T3560: the least lift between the angles takes the ring, with a dot, and the axis has it.
  assert.deepStrictEqual([down.fineLeast, curve.fineLeast], [null, null]);
  const deeper = { CL: s.stallAxes(down).y.min - 0.01, alpha: turned.CLmin.alpha + 0.35 };
  const finer = s.stallCurve({ ...turned, refined_least: { of: "CLmin", ...deeper, from: -14, to: -20 } });
  assert.deepStrictEqual([finer.least, finer.fineLeast], [deeper, { ...deeper, trim: null }]);
  assert.ok(s.stallAxes(finer).y.min <= deeper.CL && s.stallAxes(down).y.min > deeper.CL);
  const fineDrawn = s.stallSvg(finer, SIZE, s.stallAxes(finer), right);
  const dot = /<circle class="fine" cx="([\d.]+)" cy="([\d.]+)"/.exec(fineDrawn.svg)?.slice(1).map(Number);
  assert.deepStrictEqual(dot, rings(fineDrawn.svg).at(-1));
  near(dot?.[0] ?? 0, across(deeper.alpha), 0.01, "the finer least lift");
  assert.ok(!drawn.svg.includes('class="fine"') && fineDrawn.svg.includes(s.leastText(deeper)));
  // The lift alone has no such line, and another curve nothing of either.
  const alone = s.stallSvg(down, SIZE, s.stallAxes(down)).svg as string;
  assert.ok(alone.includes("least-text") && !alone.includes("rolls-"));
  const wide = s.stallSvg(down, { ...SIZE, width: 1200 }, s.stallAxes(down)).svg as string;
  assert.strictEqual(inverted(wide), s.downText(down.onsetDown));
  assert.ok(!svg.includes("least-text") && [curve.least, curve.rollsDown].every((v) => v === null));
  const said = (k: number, name: string | null) => s.stallLines(curve.points[k], name) as string[];
  assert.ok(said(7, right).includes("p'b/2V right 0.42703") && said(7, right).includes("driven from a p'b/2V of 0.04"));
  assert.ok(said(5, right).includes("the smallest roll drives itself"));
  assert.ok(said(0, right).includes("every roll dies out"));
  assert.ok(!said(7, "Clp").some((l) => /driven|dies out|p'b|nose/.test(l)));

  // T3720: the yawing moment there and which way it turns the nose, for both sides and signs.
  const nose = (k: number, name: string, cn?: number) => {
    const own = read();
    const side = own.points[k].autorotation?.[name === right ? "right" : "left"];
    if (side && cn !== undefined) {
      side.Cn = cn;
    }
    return (s.stallLines(s.stallCurve(own).points[k], name) as string[]).filter((l) => l.includes("nose"));
  };
  const { left } = s.SPINS;
  assert.deepStrictEqual(nose(7, right), ["Cn -0.050848 there: turns the nose away from the dropped wing"]);
  assert.deepStrictEqual(nose(7, left), ["Cn 0.050848 there: turns the nose away from the dropped wing"]);
  assert.deepStrictEqual(nose(7, right, 0.02), ["Cn 0.02 there: turns the nose towards the dropped wing"]);
  assert.deepStrictEqual(nose(7, left, -0.02), ["Cn -0.02 there: turns the nose towards the dropped wing"]);
  // T3721: upside down, the mirror image, the moment stays and the other wing drops.
  const belly = read();
  const flipped = belly.points[7];
  flipped.CL = -(flipped.CL ?? 0);
  const { autorotation: sides } = flipped;
  assert.ok(sides !== null);
  [sides.right.Cn, sides.left.Cn] = [sides.left.Cn, sides.right.Cn];
  assert.ok(
    (s.stallLines(s.stallCurve(belly).points[7], right) as string[]).includes(
      "Cn 0.050848 there: turns the nose away from the dropped wing",
    ),
  );
  assert.deepStrictEqual([nose(0, right), nose(7, right, 0)], [[], []]);
  // A program from before has no such number.
  const old = JSON.parse(JSON.stringify(read(), (key, v) => (key === "Cn" ? undefined : v)));
  assert.ok(!(s.stallLines(s.stallCurve(old).points[7], right) as string[]).some((l) => l.includes("nose")));

  // T3512: every faster rate is a pale dot at its angle, and the hover text has the push that it takes.
  type Dot = { x: number; y: number; state: number; faster?: boolean };
  const pale = (points as Dot[]).filter((p) => p.faster);
  const past = r.points.flatMap((p, state) => (p.autorotation?.right.faster ?? []).map((a) => ({ ...a, state })));
  assert.deepStrictEqual(
    [pale.map((p) => p.state), past.map((p) => p.state)],
    [
      [5, 5, 6],
      [5, 5, 6],
    ],
  );
  pale.forEach((p, k) => {
    const v = own.min + ((box.bottom - p.y) / (box.bottom - box.top)) * (own.max - own.min);
    near(v, past[k].rate, 1e-9, `the push past ${past[k].from}`);
    near(p.x, (points as Dot[]).find((q) => q.state === p.state)?.x ?? Number.NaN, 1e-9, "its angle");
  });
  const dots = (text: string) => (text.match(/<circle class="state faster[ "]/g) ?? []).length;
  const key = (text: string) => text.includes(">after a harder push</text>") && text.includes('<circle class="faster"');
  assert.deepStrictEqual([dots(svg), key(svg), dots(damped.svg), key(damped.svg)], [3, true, 0, false]);
  assert.deepStrictEqual(
    said(5, right).filter((l) => l.startsWith("a push")),
    ["a push past 0.1: settles at 0.13451", "a push past 0.14: settles at 0.19392"],
  );
  assert.ok(![...said(7, right), ...said(6, "Clp")].some((l) => l.startsWith("a push")));
  // The axis goes on to a faster rate, and leaves out those past limits of its own.
  const high = read();
  const [first] = high.points[6].autorotation?.right.faster ?? [];
  first.rate = 0.9;
  assert.ok(s.rollAxis(s.stallCurve(high), right).max >= 0.9 && own.max < 0.9);
  const cut = s.stallSvg(curve, SIZE, { ...s.stallAxes(curve), roll: { min: 0, max: 0.15, step: 0.05 } }, right);
  assert.strictEqual(dots(cut.svg), 1);
  // A result of a program without them draws as before.
  const older = read();
  for (const p of older.points) {
    delete p.autorotation?.right.faster;
    delete p.autorotation?.left.faster;
  }
  const without = s.stallSvg(s.stallCurve(older), SIZE, s.stallAxes(curve), right).svg as string;
  assert.deepStrictEqual([dots(without), key(without)], [0, false]);
  const bare = svg
    .replace(/<circle class="(state )?faster[^>]*>/g, "")
    .replace(/<text[^>]*>after a harder push<\/text>/, "");
  assert.strictEqual(without, bare);

  // A roll without a steady rate, a state without a solution, and a left wing of its own.
  const other = read();
  const [a, b] = [other.points[5].autorotation, other.points[6].autorotation];
  assert.ok(a !== null && b !== null);
  a.right.rate = null;
  b.left.rate = -0.2;
  other.points[7].autorotation = null;
  other.points[7].CL = null;
  const two = s.stallCurve(other);
  assert.deepStrictEqual(s.rolls(two), [
    "Clp",
    "Cl_d(aileron)",
    "Cnp",
    "Cn_d(aileron)",
    "Clr",
    "Cnr",
    right,
    s.SPINS.left,
    "Cm",
  ]);
  const lines = s.stallLines(two.points[5], right) as string[];
  assert.ok(lines.includes("no steady roll found") && lines.includes("the smallest roll drives itself"));
  assert.ok(!lines.some((l) => l.includes("nose")));
  // T3404: the state without a rate is on the dashed line alone, and is drawn with no other too.
  const drawnTwo = s.stallSvg(two, SIZE, s.stallAxes(two), right);
  const kinds = (drawnTwo.points as { state: number; roll?: boolean; from?: boolean }[]).filter((p) => p.state >= 5);
  assert.deepStrictEqual(
    kinds.filter((p) => p.roll || p.from).map((p) => [p.state, p.roll === true]),
    [
      [6, true],
      [5, false],
      [6, false],
    ],
  );
  const only = s.stallCurve({ ...other, points: other.points.slice(0, 6) });
  assert.strictEqual(s.hasRoll(only, right), true);
  assert.ok((s.stallLines(two.points[6], s.SPINS.left) as string[]).includes("p'b/2V left -0.2"));
  assert.ok(!(s.stallLines(two.points[7], right) as string[]).some((l) => /driven|dies out|steady/.test(l)));

  // Below stall there is nothing to draw, and without the option nothing to pick.
  assert.strictEqual(s.hasRoll(curve, right), true);
  const calm = s.stallCurve({ ...r, points: r.points.slice(0, 5) });
  assert.ok(s.rolls(calm).includes(right));
  assert.strictEqual(s.hasRoll(calm, right), false);
  assert.ok(!s.rolls(s.stallCurve(result())).includes(right));
});

test("T3727: the lower plot has the drag of the sections and the wake, and the glide that it leaves", async () => {
  const s = await media("stall.js");
  type Dragged = Omit<Result, "points"> & { points: (Point & { CDvis: number; CDind?: number | null })[] };
  const drag = () => read("stall-drag.json") as Dragged;
  const r = drag();
  const curve = s.stallCurve(r);
  const { drag: whole, glide } = s.DRAGS as { drag: string; glide: string };
  assert.deepStrictEqual([whole, glide], ["CD", "CL/CD"]);
  assert.deepStrictEqual(s.rolls(curve), ["Cm", whole, glide]);
  for (const [k, p] of r.points.entries()) {
    const wake = p.CDind;
    assert.ok(p.CL !== null && typeof wake === "number" && wake > 0);
    assert.strictEqual(curve.points[k].roll[whole], p.CDvis + wake);
    assert.strictEqual(curve.points[k].roll[glide], p.CL / (p.CDvis + wake));
  }
  // Each has a state at every angle in the lower plot, at its own height.
  for (const name of [whole, glide]) {
    const { points, areas } = s.stallSvg(curve, SIZE, s.stallAxes(curve), name);
    const own = s.rollAxis(curve, name);
    const box = areas[1].box as { top: number; bottom: number };
    const lower = (points as { y: number; state: number; roll?: boolean }[]).filter((p) => p.roll);
    assert.deepStrictEqual(
      lower.map((p) => p.state),
      [0, 1, 2, 3, 4],
    );
    for (const p of lower) {
      const share = (curve.points[p.state].roll[name] - own.min) / (own.max - own.min);
      assert.ok(Math.abs(p.y - (box.bottom - share * (box.bottom - box.top))) < 0.01, `${name} ${p.state} ${p.y}`);
    }
  }
  // The words of a state: both drags, and the number drawn.
  const lines = s.stallLines(curve.points[2], glide) as string[];
  for (const start of ["CDvis ", "CDind ", "CL/CD "]) {
    assert.strictEqual(lines.filter((l) => l.startsWith(start)).length, 1, `${start} in ${lines.join("; ")}`);
  }
  assert.ok(!(s.stallLines(curve.points[2], whole) as string[]).some((l) => l.startsWith("CL/CD ")));

  // T3925: and how steep the path is, right under the ratio (the recipe's numbers, docs/cli-recipes.md); none without lift.
  const gliding = (ratio: number | null, name = glide) =>
    s.stallLines({ ...curve.points[2], roll: { ...curve.points[2].roll, [glide]: ratio } }, name) as string[];
  const under = (ratio: number | null) => gliding(ratio)[gliding(ratio).findIndex((l) => l.startsWith("CL/CD ")) + 1];
  assert.strictEqual(under(23.43), "glides down at 2.44 deg");
  assert.strictEqual(under(1), "glides down at 45 deg");
  for (const lines of [gliding(0), gliding(-5), gliding(null), gliding(23.43, whole)]) {
    assert.ok(!lines.some((l) => l.startsWith("glides down")), lines.join("; "));
  }

  // A state without a solution, without its drag or without any leaves a gap; a program without the option has no such choice.
  const gaps = drag();
  gaps.points[1].CL = null;
  gaps.points[2].CDind = null;
  [gaps.points[3].CDvis, gaps.points[3].CDind] = [0, 0];
  const broken = s.stallCurve(gaps);
  const numbers = (name: string) => broken.points.map((p: { roll: Record<string, number | null> }) => p.roll[name]);
  assert.deepStrictEqual(
    numbers(glide).map((v: number | null) => v === null),
    [false, true, true, true, false],
  );
  assert.deepStrictEqual([numbers(whole)[2], numbers(whole)[3]], [null, 0]);
  const older = drag();
  older.points.forEach((p) => delete p.CDind);
  assert.deepStrictEqual(s.rolls(s.stallCurve(older)), ["Cm"]);
  assert.ok(!(s.stallLines(s.stallCurve(older).points[2]) as string[]).some((l) => l.startsWith("CDind")));
});

test("T3980: the lower plot's drag and glide count the drag of what has no strips", async () => {
  const s = await media("stall.js");
  type Dragged = Omit<Result, "points"> & { points: (Point & { CDvis: number; CDind: number })[] };
  const r = read("stall-drag.json") as Dragged;
  const { drag, glide } = s.DRAGS as { drag: string; glide: string };
  const best = { "CL/CD": 14, alpha: 5, at_end: null };
  const [plain, whole] = [best, { ...best, other_drag: 0.02 }].map((b) => s.stallCurve({ ...r, best_glide: b }));
  for (const [k, p] of r.points.entries()) {
    assert.ok(p.CL !== null);
    assert.strictEqual(whole.points[k].roll[drag], p.CDvis + p.CDind + 0.02);
    assert.strictEqual(whole.points[k].roll[glide], p.CL / (p.CDvis + p.CDind + 0.02));
    assert.strictEqual(plain.points[k].roll[drag], p.CDvis + p.CDind);
  }
  // The words of a state have it between the two drags and their sum's.
  const named = (curve: typeof whole, roll: string) =>
    (s.stallLines(curve.points[2], roll) as string[]).filter((l) => /^(CDvis|CDind|other drag|CD|CL\/CD) /.test(l));
  for (const name of [drag, glide]) {
    const [with_, without] = [named(whole, name), named(plain, name)];
    assert.strictEqual(with_[2], "other drag 0.02");
    assert.deepStrictEqual(
      [...with_.slice(0, 2), ...with_.slice(3)].map((l) => l.split(" ")[0]),
      without.map((l) => l.split(" ")[0]),
    );
    assert.deepStrictEqual(with_.slice(0, 2), without.slice(0, 2));
    assert.notStrictEqual(with_[3], without[2]);
  }
});

test("T3982: the best glide's label says how fast to fly it and how fast the airplane sinks", async () => {
  const s = await media("stall.js");
  type Dragged = Omit<Result, "points"> & { points: (Point & { CDind: number | null })[] };
  const r = read("stall-drag.json") as Dragged;
  // With more drag at the first angle the best glide is at the second, 5 deg.
  r.points[0].CDind = 0.5;
  const roll = s.DRAGS.glide as string;
  const best = { "CL/CD": 20, alpha: 5, at_end: null };
  const wide = { width: 900, height: 500 };
  const labels = (glide: object, size = wide) => {
    const curve = s.stallCurve({ ...r, best_glide: glide });
    const { svg } = s.stallSvg(curve, size, s.stallAxes(curve), roll) as { svg: string };
    return [...svg.matchAll(/<text class="glide-text"[^>]*>([^<]*)<\/text>/g)].map((m) => m[1]);
  };
  const [plain] = labels(best);
  assert.match(plain, /^best glide \S+ at 5 deg$/);
  const flown = { ...best, speed: 17.23456, sink: 0.86789 };
  assert.deepStrictEqual(labels(flown), [`${plain}: speed 17.23, sinks at 0.868`]);
  // Not another angle's speed, nor one half of the two.
  for (const other of [{ alpha: 10 }, { speed: null }, { sink: undefined }]) {
    assert.deepStrictEqual(labels({ ...flown, ...other }), [plain]);
  }
  // That between the angles has its own, or none.
  const refined = { "CL/CD": 21.5, alpha: 6.05, from: 0, to: 10 };
  const between = { ...flown, refined: { ...refined, speed: 16.5, sink: 0.7669 } };
  assert.deepStrictEqual(labels(between), ["best glide 21.5 at 6.05 deg: speed 16.5, sinks at 0.767"]);
  assert.deepStrictEqual(labels({ ...flown, refined }), ["best glide 21.5 at 6.05 deg"]);
  // In fewer words without room.
  const curve = s.stallCurve({ ...r, best_glide: flown });
  assert.deepStrictEqual(labels(flown, { width: 210, height: 500 }), [s.SHORT.glide(s.bestGlide(curve))]);
});

test("T3987: the sink rate of the glide is a plot of its own, with a ring at the least", async () => {
  const s = await media("stall.js");
  const { drag, glide, sink } = s.DRAGS as Record<"drag" | "glide" | "sink", string>;
  const r = read("stall-drag.json");
  // A sink rate and a speed at every angle but the first, which does not lift.
  const sinks = [null, 0.9, 0.7, 0.8, 1.2];
  const points = r.points.map((p, k) => ({ ...p, sink: sinks[k], speed: sinks[k] === null ? null : 20 - k }));
  const least = { sink: 0.7, speed: 18, alpha: 10, "CL/CD": 19, at_end: null };
  const answer = { ...r, points, least_sink: least };
  const curve = s.stallCurve(answer);
  assert.ok(s.rolls(curve).includes(sink) && !s.rolls(s.stallCurve(r)).includes(sink));
  assert.deepStrictEqual(
    curve.points.map((p: { roll: Record<string, number> }) => p.roll[sink]),
    sinks,
  );
  const draw = (one: unknown, roll: string, width = 900) =>
    s.stallSvg(one, { width, height: 500 }, s.stallAxes(one), roll) as {
      svg: string;
      points: { x: number; y: number; state: number; roll?: boolean }[];
    };
  const labels = (svg: string) => [...svg.matchAll(/<text class="glide-text"[^>]*>([^<]*)<\/text>/g)].map((m) => m[1]);
  const { svg, points: drawn } = draw(curve, sink);
  const low = drawn.filter((p) => p.roll === true);
  assert.deepStrictEqual(
    low.map((p) => p.state),
    [1, 2, 3, 4],
  );
  assert.deepStrictEqual(labels(svg), ["least sink rate 0.7 at 10 deg: speed 18"]);
  const at = low[1];
  assert.ok(svg.includes(`<circle class="peak" cx="${at.x.toFixed(2)}" cy="${at.y.toFixed(2)}" r="6"/>`));
  assert.ok(low.every((p) => p.y <= at.y));
  assert.deepStrictEqual(labels(draw(curve, sink, 210).svg), ["0.7 at 10 deg"]);
  // Nearer to no lift the airplane falls fast: the scale ends at four times the least, unless limits are typed.
  const steep = s.stallCurve({ ...answer, points: points.map((p, j) => (j === 1 ? { ...p, sink: 50 } : p)) });
  assert.deepStrictEqual([s.rollAxis(curve, sink).max, s.rollAxis(steep, sink).max], [1.25, 1.25]);
  const shown = draw(steep, sink).points.filter((p) => p.roll === true);
  assert.deepStrictEqual(
    shown.map((p) => p.state),
    [2, 3, 4],
  );
  // The label stands in its plot, though the ring is near the lower edge.
  const flat = s.stallCurve({
    ...answer,
    points: points.map((p) => ({ ...p, sink: p.alpha === 10 ? 0.01 : 0.03 })),
    least_sink: { ...least, sink: 0.01 },
  });
  const under = s.stallSvg(flat, { width: 900, height: 420 }, s.stallAxes(flat), sink);
  const [, words_y] = /<text class="glide-text" x="[^"]+" y="([^"]+)"/.exec(under.svg) ?? [];
  assert.ok(Number(words_y) < under.areas[1].box.bottom, `${words_y}`);
  // None under another plot, at an end of the angles or from half an answer.
  for (const roll of [drag, "Cm"]) {
    assert.deepStrictEqual(labels(draw(curve, roll).svg), []);
  }
  // T4032: nor beside an angle without a solution.
  const beside = { ...least, no_solution: "below" };
  for (const other of [{ ...least, at_end: "largest" }, { ...least, speed: null }, beside, null, undefined]) {
    assert.deepStrictEqual(labels(draw(s.stallCurve({ ...answer, least_sink: other }), sink).svg), []);
  }
  // A state's words: the sink rate, the speed, the path and the longest stay.
  const words = (k: number) => (s.stallLines(curve.points[k], sink) as string[]).join("\n");
  assert.match(words(2), /\nsink 0\.7\nspeed 18\nglides down at \S+ deg\nstays up longest: speed 18, sinks at 0\.7\n/);
  assert.match(words(3), /\nsink 0\.8\nspeed 17\nglides down at \S+ deg\n/);
  assert.doesNotMatch(words(0), /sink|speed/);
  assert.doesNotMatch((s.stallLines(curve.points[3], glide) as string[]).join("\n"), /sink|speed/);
});

test("T3991: the ring of the least sink rate stands between the angles where the program found it there", async () => {
  const s = await media("stall.js");
  const { glide, sink } = s.DRAGS as Record<"glide" | "sink", string>;
  const r = read("stall-drag.json");
  const sinks = [null, 0.9, 0.7, 0.8, 1.2];
  const points = r.points.map((p, k) => ({ ...p, sink: sinks[k], speed: sinks[k] === null ? null : 20 - k }));
  const fine = { sink: 0.68, speed: 18.5, alpha: 8.05, "CL/CD": 20, from: 5, to: 15 };
  const given = { sink: 0.7, speed: 18, alpha: 10, "CL/CD": 19, at_end: null };
  const draw = (least: unknown) => {
    const curve = s.stallCurve({ ...r, points, least_sink: least });
    const { svg, points: drawn } = s.stallSvg(curve, { width: 900, height: 500 }, s.stallAxes(curve), sink) as {
      svg: string;
      points: { x: number; y: number; state: number; roll?: boolean }[];
    };
    const ring = [...svg.matchAll(/<circle class="(peak|fine)" cx="([^"]+)" cy="([^"]+)" r="[62]"\/>/g)];
    const lower = Math.min(...drawn.filter((p) => p.roll === true).map((p) => p.y));
    return {
      label: /<text class="glide-text"[^>]*>([^<]*)</.exec(svg)?.[1],
      rings: ring.filter((m) => Number(m[3]) >= lower).map(([, name, x, y]) => [name, Number(x), Number(y)]),
      at: (state: number) => drawn.find((p) => p.roll === true && p.state === state),
      hover: (k: number, roll: string) => s.stallLines(curve.points[k], roll) as string[],
    };
  };
  const between = draw({ ...given, refined: fine });
  assert.strictEqual(between.label, "least sink rate 0.68 at 8.05 deg: speed 18.5");
  const [left, right] = [between.at(1), between.at(2)];
  assert.ok(left !== undefined && right !== undefined);
  const x = left.x + ((8.05 - r.points[1].alpha) / (10 - r.points[1].alpha)) * (right.x - left.x);
  const y = right.y + ((0.7 - 0.68) / (0.9 - 0.7)) * (right.y - left.y);
  assert.deepStrictEqual(
    between.rings.map(([name]) => name),
    ["peak", "fine"],
  );
  for (const [, cx, cy] of between.rings) {
    assert.ok(Math.abs(Number(cx) - x) < 0.011 && Math.abs(Number(cy) - y) < 0.011, `${cx} ${x}, ${cy} ${y}`);
  }
  // The state of the angles given says both, under the glide too.
  const [plain, more] = [
    "stays up longest: speed 18, sinks at 0.7",
    "longer still at 8.05 deg: speed 18.5, sinks at 0.68",
  ];
  for (const roll of [glide, sink]) {
    const lines = between.hover(2, roll);
    assert.strictEqual(lines.indexOf(more), lines.indexOf(plain) + 1);
    assert.ok(lines.includes(plain) && ![0, 1, 3, 4].some((k) => between.hover(k, roll).includes(more)));
  }
  // Without it, or with half of it, the ring stays at the angle given; at an end of the angles there is none.
  for (const refined of [undefined, null, { ...fine, speed: null }, { ...fine, alpha: undefined }]) {
    const alone = draw({ ...given, refined });
    assert.strictEqual(alone.label, "least sink rate 0.7 at 10 deg: speed 18");
    assert.deepStrictEqual(alone.rings, [["peak", Number(right.x.toFixed(2)), Number(right.y.toFixed(2))]]);
    assert.ok(!alone.hover(2, sink).some((l) => l.startsWith("longer still")));
  }
  assert.strictEqual(draw({ ...given, at_end: "least", refined: fine }).label, undefined);
});

test("T3990: the speed polar stands over the speed, with a line from the origin that touches it at the best glide", async () => {
  const s = await media("stall.js");
  const { sink, polar } = s.DRAGS as Record<"sink" | "polar", string>;
  const r = read("stall-drag.json");
  // A drag `0.02 + CL^2 / 20` has its best glide, 1 / (2 sqrt(0.001)), at CL sqrt(0.4).
  const lifts = [0.1, 0.4, Math.sqrt(0.4), 0.9, 1.1];
  const flown = (CL: number) => {
    const CD = 0.02 + CL ** 2 / 20;
    const force = Math.hypot(CL, CD);
    const speed = 30 / Math.sqrt(force);
    return { CL, CDvis: 0.02, CDind: CL ** 2 / 20, speed, sink: (speed * CD) / force };
  };
  const points = r.points.map((p, k) => ({ ...p, ...flown(lifts[k]) }));
  const at = (k: number) => ({ alpha: points[k].alpha, speed: points[k].speed, sink: points[k].sink, at_end: null });
  const ratio = lifts[2] / (0.02 + lifts[2] ** 2 / 20);
  const answer = { ...r, points, best_glide: { ...at(2), "CL/CD": ratio }, least_sink: { ...at(3), "CL/CD": 15 } };
  const draw = (one: unknown, roll = polar, width = 900) => {
    const curve = s.stallCurve(one);
    return s.stallSvg(
      curve,
      { width, height: 600 },
      { ...s.stallAxes(curve), roll: s.rollAxis(curve, roll) },
      roll,
    ) as {
      svg: string;
      points: { x: number; y: number; state: number; roll?: boolean }[];
      areas: {
        part: string;
        box: Record<string, number>;
        x: { min: number; max: number };
        y: { min: number; max: number };
      }[];
    };
  };
  const { svg, points: drawn, areas } = draw(answer);
  const [, { part, box, x, y }] = areas;
  assert.deepStrictEqual([part, x.min, y.min], [polar, 0, 0]);
  const to = (speed: number, rate: number) => [
    box.left + (speed / x.max) * (box.right - box.left),
    box.bottom - (rate / y.max) * (box.bottom - box.top),
  ];
  // Every state at its own speed and sink rate; the first sinks too fast for the scale.
  const low = drawn.filter((p) => p.roll === true);
  assert.deepStrictEqual(
    low.map((p) => p.state),
    [1, 2, 3, 4],
  );
  for (const p of low) {
    const [px, py] = to(points[p.state].speed, points[p.state].sink);
    assert.ok(Math.abs(p.x - px) < 1e-9 && Math.abs(p.y - py) < 1e-9, `${p.state}`);
  }
  // The line from the origin goes through the best glide and under every other state.
  const line = /<path class="glide-line" d="M (\S+) (\S+) L (\S+) (\S+)"\/>/.exec(svg)?.slice(1).map(Number) ?? [];
  const [x0, y0, x1, y1] = line;
  const [zeroX, zeroY] = to(0, 0);
  assert.ok(Math.abs(x0 - zeroX) < 0.006 && Math.abs(y0 - zeroY) < 0.006, `${line}`);
  const over = (p: { x: number; y: number }) => y0 + ((p.x - x0) / (x1 - x0)) * (y1 - y0) - p.y;
  assert.ok(Math.abs(over(low[1])) < 0.02, `${over(low[1])}`);
  assert.ok([low[0], low[2], low[3]].every((p) => over(p) > 1));
  // Both glides have a ring and a label.
  const labels = (text: string) =>
    [...text.matchAll(/<text class="glide-text"[^>]*>([^<]*)<\/text>/g)].map((m) => m[1]);
  const words = labels(svg);
  assert.match(words[0], /^least sink rate \S+ at \S+ deg: speed \S+$/);
  assert.match(words[1], /^best glide 15\.81 at \S+ deg: speed \S+, sinks at \S+$/);
  for (const p of [low[2], low[1]]) {
    assert.ok(svg.includes(`<circle class="peak" cx="${p.x.toFixed(2)}" cy="${p.y.toFixed(2)}" r="6"/>`));
  }
  // Both plots name their own axis, which under the sink rate over the angle is one.
  const names = (text: string) => [...text.matchAll(/<text class="name"[^>]*>([^<]*)<\/text>/g)].map((m) => m[1]);
  const named = (roll: string) =>
    names(draw(answer, roll).svg).filter((w) => ["alpha (deg)", "speed", "sink"].includes(w));
  assert.deepStrictEqual(named(polar), ["alpha (deg)", "speed", "sink"]);
  assert.deepStrictEqual(named(sink), ["alpha (deg)", "sink"]);
  assert.ok(!draw(answer, sink).svg.includes("glide-line"));
  const angles = areas[0].x;
  assert.deepStrictEqual(draw(answer, sink).areas[1].x, angles);
  assert.notDeepStrictEqual(x, angles);
  // Without a weight for the best glide there is no line, and without speeds no such plot.
  const weightless = draw({ ...answer, best_glide: { ...answer.best_glide, speed: undefined }, least_sink: undefined });
  assert.ok(!weightless.svg.includes("glide-line") && labels(weightless.svg).length === 0);
  assert.ok(!s.rolls(s.stallCurve(r)).includes(polar) && s.rolls(s.stallCurve(answer)).includes(polar));
  // The hover text is that of the sink rate.
  const hover = (roll: string) => s.stallLines(s.stallCurve(answer).points[2], roll) as string[];
  assert.deepStrictEqual(hover(polar), hover(sink));
  // In a narrow plot too every label stands in its box.
  assert.ok(labels(draw(answer, polar, 260).svg).every((w) => w.length * 6.2 < 200));
});

test("T3986: under the glide the state that stays up longest says so", async () => {
  const s = await media("stall.js");
  const { drag, glide } = s.DRAGS as { drag: string; glide: string };
  const r = read("stall-drag.json");
  const least = { sink: 0.86789, speed: 17.23456, alpha: 10, "CL/CD": 19, at_end: null };
  const words = (sink: unknown, k: number, roll: string | null = glide) =>
    s.stallLines(s.stallCurve({ ...r, least_sink: sink }).points[k], roll) as string[];
  const line = "stays up longest: speed 17.23, sinks at 0.868";
  for (const k of r.points.keys()) {
    const [told, plain] = [words(least, k), words(undefined, k)];
    assert.ok(!plain.includes(line) && (r.points[k].alpha === 10) === told.includes(line));
    assert.deepStrictEqual(
      told.filter((l) => l !== line),
      plain,
    );
  }
  const k = r.points.findIndex((p) => p.alpha === 10);
  const [at, path] = [line, "glides down at "].map((w) => words(least, k).findIndex((l) => l.startsWith(w)));
  assert.ok(path >= 0 && at === path + 1);
  // Under the glide only, and with both numbers only.
  for (const roll of [null, "Cm", drag]) {
    assert.ok(!words(least, k, roll).includes(line));
  }
  for (const half of [{ ...least, speed: null }, { ...least, sink: undefined }, null]) {
    assert.deepStrictEqual(words(half, k), words(undefined, k));
  }
});

test("T3978: the glide says which CDo of the run case it leaves out", async () => {
  const s = await media("stall.js");
  const { drag, glide } = s.DRAGS as { drag: string; glide: string };
  const best = { "CL/CD": 14, alpha: 5, at_end: null };
  const [plain, told] = [best, { ...best, left_out_CDo: 0.0175 }].map((b) =>
    s.stallCurve({ ...read("stall-drag.json"), best_glide: b }),
  );
  const words = (curve: typeof told, roll: string | null) => s.stallLines(curve.points[2], roll) as string[];
  const line = "without the run case's CDo of 0.0175";
  assert.deepStrictEqual(
    words(told, glide).filter((l) => l !== line),
    words(plain, glide),
  );
  // Right after the path that it makes too shallow, and with the glide only.
  const [at, path] = [line, "glides down at "].map((w) => words(told, glide).findIndex((l) => l.startsWith(w)));
  assert.ok(path >= 0 && at === path + 1);
  for (const roll of [null, "Cm", drag]) {
    assert.deepStrictEqual(words(told, roll), words(plain, roll));
  }
  // The numbers are the same.
  const rolls = (curve: typeof told) => curve.points.map((p: { roll: unknown }) => p.roll) as unknown[];
  assert.deepStrictEqual(rolls(told), rolls(plain));
});

test("T3733: the best glide has a ring and a label in the lower plot, but none at the first or last angle", async () => {
  const s = await media("stall.js");
  type Dragged = Omit<Result, "points"> & { points: (Point & { CDind: number | null })[] };
  const drag = () => read("stall-drag.json") as Dragged;
  const glide = s.DRAGS.glide as string;
  const plain = s.stallCurve(drag());
  const ratios = (curve: { points: { roll: Record<string, number | null> }[] }) =>
    curve.points.map((p) => p.roll[glide] ?? -Infinity);
  // Its largest is the first angle's.
  assert.strictEqual(ratios(plain).indexOf(Math.max(...ratios(plain))), 0);
  assert.strictEqual(s.bestGlide(plain), null);
  const labels = (svg: string) => [...svg.matchAll(/<text class="glide-text"[^>]*>([^<]*)<\/text>/g)].map((m) => m[1]);
  const rings = (svg: string) => (svg.match(/<circle class="peak"/g) ?? []).length;
  const draw = (curve: unknown, name: string | null, size = SIZE) => s.stallSvg(curve, size, s.stallAxes(curve), name);
  const before = draw(plain, glide);
  assert.deepStrictEqual(labels(before.svg), []);

  // With more drag there it is the next angle's.
  const more = drag();
  more.points[0].CDind = 0.5;
  const curve = s.stallCurve(more);
  const best = s.bestGlide(curve) as { alpha: number; glide: number };
  assert.deepStrictEqual(best, { alpha: 5, glide: ratios(curve)[1] });
  assert.strictEqual(best.glide, Math.max(...ratios(curve)));
  const { svg, points, areas } = draw(curve, glide);
  assert.deepStrictEqual(labels(svg), [`best glide ${Number(best.glide.toPrecision(4))} at 5 deg`]);
  assert.strictEqual(rings(svg), rings(before.svg) + 1);
  const at = (points as { x: number; y: number; state: number; roll?: boolean }[]).find((p) => p.roll && p.state === 1);
  assert.ok(
    at !== undefined && svg.includes(`<circle class="peak" cx="${at.x.toFixed(2)}" cy="${at.y.toFixed(2)}" r="6"/>`),
  );
  // The label stands in the lower plot, off the ring.
  const [, x, y] = /<text class="glide-text" x="([^"]+)" y="([^"]+)"/.exec(svg) ?? [];
  const { box } = areas[1] as { box: { left: number; right: number; top: number; bottom: number } };
  assert.ok(Number(y) > box.top && Number(y) < box.bottom && Number(x) > box.left && Number(x) < box.right);
  assert.ok(Math.abs(Number(y) - at.y) > 7 || Math.abs(Number(x) - at.x) > 7);
  // T3735: that between the angles where the program looked for it, with a dot in its ring.
  const refined = { "CL/CD": best.glide * 1.25, alpha: 6.05, from: 0, to: 10 };
  const between = s.stallCurve({ ...more, best_glide: { "CL/CD": best.glide, alpha: 5, at_end: null, refined } });
  assert.deepStrictEqual(s.bestGlide(between), { alpha: 6.05, glide: refined["CL/CD"] });
  const finer = draw(between, glide);
  assert.deepStrictEqual(labels(finer.svg), [`best glide ${Number(refined["CL/CD"].toPrecision(4))} at 6.05 deg`]);
  const dots = [...finer.svg.matchAll(/<circle class="fine" cx="([^"]+)" cy="([^"]+)" r="2"\/>/g)];
  assert.strictEqual(dots.length, 1);
  assert.ok(finer.svg.includes(`<circle class="peak" cx="${dots[0][1]}" cy="${dots[0][2]}" r="6"/>`));
  const span = finer.areas[1] as { box: typeof box; x: Span; y: Span };
  type Span = { min: number; max: number };
  const part = (v: number, { min, max }: Span) => (v - min) / (max - min);
  near(Number(dots[0][1]), span.box.left + part(6.05, span.x) * (span.box.right - span.box.left), 0.01, "alpha");
  near(
    Number(dots[0][2]),
    span.box.bottom - part(refined["CL/CD"], span.y) * (span.box.bottom - span.box.top),
    0.01,
    "",
  );
  assert.ok(s.rollAxis(between, glide).max >= refined["CL/CD"]);
  assert.strictEqual((draw(between, null).svg.match(/class="fine"/g) ?? []).length, 0);
  // Only where the glide is drawn, and in fewer words without room.
  for (const name of [null, s.DRAGS.drag as string, "Cm"]) {
    assert.deepStrictEqual(labels(draw(curve, name).svg), []);
  }
  assert.deepStrictEqual(labels(draw(curve, glide, { width: 210, height: 500 }).svg), [s.SHORT.glide(best)]);

  // In the order solved, back down again: the least angle counts, not the last state.
  const back = drag();
  back.points.reverse();
  assert.strictEqual(s.bestGlide(s.stallCurve(back)), null);
  more.points.reverse();
  assert.deepStrictEqual(s.bestGlide(s.stallCurve(more)), best);
  // Nor where no angle lifts, nor without the option.
  const down = drag();
  down.points.forEach((p) => (p.CL = p.CL === null ? null : -p.CL));
  assert.strictEqual(s.bestGlide(s.stallCurve(down)), null);
  assert.strictEqual(s.bestGlide(s.stallCurve(result())), null);
});

test("T3489: the largest lift between the angles has its ring off the line, with a dot, in both curves", async () => {
  const s = await media("stall.js");
  interface Fine {
    of: string;
    CL: number;
    alpha: number;
    trim?: number;
  }
  const [refined, trimmed] = [
    read("stall-refined.json") as Result & { refined: Fine },
    read("stall-held-refined.json") as ReturnType<typeof inTrim> & { refined: Fine },
  ];
  // Every other number is as without it.
  const { refined: a, ...plain } = refined;
  const { refined: b, ...held } = trimmed;
  assert.deepStrictEqual(held, inTrim());
  const bare = (r: Result) => r.points.map(({ alpha, CL }) => [alpha, CL]);
  assert.deepStrictEqual(bare(plain as Result), bare(result()));
  const curve = s.stallCurve(refined, trimmed);
  assert.deepStrictEqual(curve.peak, { alpha: a.alpha, CL: a.CL });
  assert.deepStrictEqual(curve.fine, { ...curve.peak, trim: null });
  assert.deepStrictEqual(curve.given, { alpha: refined.CLmax?.alpha, CL: refined.CLmax?.CL });
  assert.ok(a.CL > (refined.CLmax?.CL ?? Number.NaN));
  assert.deepStrictEqual(curve.held.fine, { alpha: b.alpha, CL: b.CL, trim: b.trim });
  const circles = (svg: string, cls: string) =>
    [...svg.matchAll(new RegExp(`<circle class="${cls}" cx="([^"]+)" cy="([^"]+)"`, "g"))].map((m) => [m[1], m[2]]);
  for (const width of [320, 480, 720, 1200]) {
    const { svg } = s.stallSvg(curve, { width, height: 500 }, undefined, "trim(elevator)");
    const at = scales(s.stallSvg(curve, { width, height: 500 }).svg);
    const dots = circles(s.stallSvg(curve, { width, height: 500 }).svg, "fine");
    assert.strictEqual(dots.length, 2);
    [a, b].forEach((fine, k) => {
      near(at.x(Number(dots[k][0])), fine.alpha, 0.03, `${width}: alpha`);
      near(at.y(Number(dots[k][1])), fine.CL, 0.003, `${width}: CL`);
    });
    // Each dot is in the middle of a ring, and there is no other ring.
    assert.deepStrictEqual(circles(svg, "peak"), circles(svg, "fine"));
    assert.strictEqual(circles(svg, "fine").length, 2);
  }
  const { svg } = s.stallSvg(curve, SIZE);
  assert.ok(svg.includes(`>${s.peakText(a)}<`) && svg.includes(`>${s.heldText(b)}<`));
  // Without it, or with no number, there is no dot, and the ring is a state's.
  for (const none of [undefined, null, { of: "CLmax", CL: null, alpha: 3 }]) {
    const c = s.stallCurve({ ...plain, refined: none });
    assert.deepStrictEqual([c.fine, c.peak], [null, c.given]);
    assert.ok(!s.stallSvg(c, SIZE).svg.includes('class="fine"'));
  }
  // The axis holds a largest lift above every state's.
  const high = s.stallCurve({ ...plain, refined: { ...a, CL: 9.1 } });
  assert.ok(s.stallAxes(high).y.max >= 9.1);
  // That of a first peak is the first peak's, and the largest stays the states'.
  const first = s.stallCurve({ ...plain, first_peak: { CL: 1.1, alpha: 8 }, refined: { ...a, of: "first_peak" } });
  assert.deepStrictEqual([first.first, first.peak], [{ alpha: a.alpha, CL: a.CL }, first.given]);
  // The stops: a state that holds the largest lift between them needs no ring of its own while
  // the largest between the angles is held too, and has one where that needs more.
  const top = held.CLmax as { CL: number; alpha: number };
  const trim = b.trim as number;
  for (const [least, most, rings] of [
    [trim - 1, trim + 30, 2],
    [trim + 0.01, trim + 30, 3],
    [trim - 30, trim - 0.01, 3],
  ]) {
    const stops = { min: least, max: most, CLmax: top, from: 0, to: 10 };
    const c = s.stallCurve(refined, { ...trimmed, stops });
    assert.strictEqual(circles(s.stallSvg(c, SIZE).svg, "peak").length, rings, `${least} ${most}`);
  }
});

test("T3751: the lift asked for has its dot, its lines from the axes and its words, on both curves", async () => {
  const s = await media("stall.js");
  type Lift = { CL: number; alpha: number | null; CDvis?: number; CDind?: number; Cm?: number; trim?: number };
  const [plain, trimmed] = [
    read("stall-lift.json") as Result & { at_CL: Lift },
    read("stall-held-lift.json") as ReturnType<typeof inTrim> & { at_CL: Lift },
  ];
  const [a, b] = [plain.at_CL, trimmed.at_CL];
  assert.deepStrictEqual([a.CL, b.CL], [1, 1]);
  const curve = s.stallCurve(plain, trimmed);
  const { CL, alpha, CDvis, Cm } = a;
  assert.deepStrictEqual(curve.carried, [{ CL, alpha, CDvis, CDind: null, Cm }]);
  assert.strictEqual(curve.held.carried[0].alpha, b.alpha);
  const [own, held] = [
    [`CL 1 at 3.465 deg`, `CL 1 at 3.465 deg: CDvis 0.0251, Cm -0.00336`],
    [`held: CL 1 at 3.482 deg`, `held: CL 1 at 3.482 deg: CDvis 0.0252`],
  ];
  const words = (svg: string) =>
    [...svg.matchAll(/<text class="carried-text" x="([^"]+)" y="([^"]+)"[^>]*>([^<]*)</g)].map((m) => m[3]);
  const dots = (svg: string) =>
    [...svg.matchAll(/<circle class="carried" cx="([^"]+)" cy="([^"]+)" r="4"\/>/g)].map((m) => m.slice(1).map(Number));
  const lines = (svg: string) =>
    [...svg.matchAll(/<path class="carried" d="M (\S+) (\S+) L (\S+) (\S+)"\/>/g)].map((m) => m.slice(1).map(Number));
  for (const width of [320, 480, 720, 1200]) {
    const { svg, areas } = s.stallSvg(curve, { width, height: 500 });
    const [at, box] = [scales(svg), areas[0].box];
    const marks = dots(svg);
    assert.strictEqual(marks.length, 2);
    [a, b].forEach((one, k) => {
      const [x, y] = marks[k];
      near(at.x(x), one.alpha as number, 0.03, `${width}: alpha`);
      near(at.y(y), 1, 0.003, `${width}: CL`);
      assert.deepStrictEqual(lines(svg).slice(2 * k, 2 * k + 2), [
        [box.left, y, x, y],
        [x, y, x, box.bottom],
      ]);
    });
    const [first, second] = words(svg);
    assert.ok(own.includes(first) && held.includes(second), `${width}: ${first}; ${second}`);
  }
  const { svg } = s.stallSvg(curve, SIZE);
  assert.deepStrictEqual(words(svg), [own[1], held[1]]);
  // The drag of the wake is said where it was solved.
  assert.strictEqual(
    s.carriedText({ ...curve.carried[0], CDind: 0.03 }),
    "CL 1 at 3.465 deg: CDvis 0.0251, CDind 0.03, Cm -0.00336",
  );
  // Past the stall the dot is where the program says, off the line's straight parts or not.
  const past = s.stallSvg(s.stallCurve({ ...plain, at_CL: { ...a, CL: 1.1, alpha: 18, stalled: 7 } }), SIZE).svg;
  near(scales(past).x(dots(past)[0][0]), 18, 0.03, "alpha past the stall");
  near(scales(past).y(dots(past)[0][1]), 1.1, 0.003, "CL past the stall");
  // Outside the limits typed there is none, nor its words.
  const axes = { ...s.stallAxes(curve), x: { min: 5, max: 20, step: 5 } };
  const off = s.stallSvg(curve, SIZE, axes).svg;
  assert.deepStrictEqual([dots(off), lines(off), words(off)], [[], [], []]);
  // Where no angle carries it, or without the question, the plot is as before.
  const unasked = Object.fromEntries(Object.entries(plain).filter(([key]) => key !== "at_CL"));
  const before = s.stallSvg(s.stallCurve(unasked), SIZE).svg;
  assert.ok(unasked.points !== undefined && !before.includes("carried"));
  for (const none of [
    undefined,
    null,
    { CL: 1, alpha: null, message: "no angle given carries it" },
    { CL: null, alpha: 3 },
  ]) {
    const c = s.stallCurve({ ...plain, at_CL: none });
    assert.deepStrictEqual(c.carried, []);
    assert.strictEqual(s.stallSvg(c, SIZE).svg, before);
  }
});

test("T3757: several lifts have a dot and lines each, and one label with their angles for each curve", async () => {
  const s = await media("stall.js");
  type Lift = { CL: number; alpha: number | null; message: string | null };
  type Several = { at_CL: Lift[] };
  const [plain, trimmed] = [
    read("stall-lifts.json") as Result & Several,
    read("stall-held-lifts.json") as ReturnType<typeof inTrim> & Several,
  ];
  // No angle carries the third.
  for (const { at_CL } of [plain, trimmed]) {
    assert.deepStrictEqual(
      at_CL.map(({ CL, alpha }) => [CL, alpha !== null]),
      [
        [0.9, true],
        [1.2, true],
        [9, false],
      ],
    );
  }
  const [a, b] = [plain, trimmed].map((r) => r.at_CL.slice(0, 2));
  const curve = s.stallCurve(plain, trimmed);
  const angles = (of: { alpha: number | null }[]) => of.map((one) => one.alpha);
  assert.deepStrictEqual([angles(curve.carried), angles(curve.held.carried)], [angles(a), angles(b)]);
  const own = ["CL 0.9, 1.2 at 1.885, 7.562 deg", "1.885, 7.562 deg"];
  const held = ["held: CL 0.9, 1.2 at 1.737, 8.98 deg", "held: 1.737, 8.98 deg"];
  const words = (svg: string) =>
    [...svg.matchAll(/<text class="carried-text" x="([^"]+)" y="([^"]+)"[^>]*>([^<]*)</g)].map((m) => m[3]);
  const dots = (svg: string) =>
    [...svg.matchAll(/<circle class="carried" cx="([^"]+)" cy="([^"]+)" r="4"\/>/g)].map((m) => m.slice(1).map(Number));
  const lines = (svg: string) =>
    [...svg.matchAll(/<path class="carried" d="M (\S+) (\S+) L (\S+) (\S+)"\/>/g)].map((m) => m.slice(1).map(Number));
  for (const width of [320, 480, 720, 1200]) {
    const { svg, areas } = s.stallSvg(curve, { width, height: 500 });
    const [at, box] = [scales(svg), areas[0].box];
    const marks = dots(svg);
    assert.strictEqual(marks.length, 4);
    [...a, ...b].forEach((one, k) => {
      const [x, y] = marks[k];
      near(at.x(x), one.alpha as number, 0.03, `${width}: alpha`);
      near(at.y(y), one.CL, 0.003, `${width}: CL`);
      assert.deepStrictEqual(lines(svg).slice(2 * k, 2 * k + 2), [
        [box.left, y, x, y],
        [x, y, x, box.bottom],
      ]);
    });
    const said = words(svg);
    assert.strictEqual(said.length, 2);
    assert.ok(own.includes(said[0]) && held.includes(said[1]), `${width}: ${said.join("; ")}`);
  }
  assert.deepStrictEqual(words(s.stallSvg(curve, SIZE).svg), [own[0], held[0]]);
  // A list with one that an angle carries is drawn as that one alone; so is one with the other out of sight.
  const alone = (at_CL: unknown) => s.stallSvg(s.stallCurve({ ...plain, at_CL }), SIZE).svg;
  assert.strictEqual(alone(plain.at_CL.slice(1)), alone(plain.at_CL[1]));
  const axes = { ...s.stallAxes(curve), x: { min: 5, max: 20, step: 5 } };
  const { svg } = s.stallSvg(s.stallCurve(plain), SIZE, axes);
  assert.strictEqual(dots(svg).length, 1);
  assert.match(words(svg).join(";"), /^CL 1\.2 at 7\.562 deg(: CDvis 0\.0374, Cm -0\.127)?$/);
  // Those that no angle has leave the plot as it is without the question.
  assert.strictEqual(alone([plain.at_CL[2]]), alone(undefined));
  assert.strictEqual(alone([]), alone(undefined));
});

test("T3813: the speeds asked for have their dots, and a label of their own under that of the lifts", async () => {
  const s = await media("stall.js");
  type Flown = { speed: number; CL: number; alpha: number | null; Cm?: number };
  type Several = { at_speed: Flown[]; at_CL?: unknown };
  const [plain, trimmed] = [
    read("stall-speeds.json") as Result & Several,
    read("stall-held-speeds.json") as ReturnType<typeof inTrim> & Several,
  ];
  // The third is below the stall speed. The weight is 1, the density 1.225 and the area 8.
  for (const { at_speed } of [plain, trimmed]) {
    assert.deepStrictEqual(
      at_speed.map(({ speed, alpha }) => [speed, alpha !== null]),
      [
        [0.48, true],
        [0.45, true],
        [0.2, false],
      ],
    );
    at_speed.forEach(({ speed, CL }) => near(CL, 2 / (1.225 * speed ** 2 * 8), 1e-8, `CL at ${speed}`));
  }
  const curve = s.stallCurve(plain, trimmed);
  assert.deepStrictEqual([curve.carried, curve.held.carried], [[], []]);
  const [a, b] = [plain, trimmed].map((r) => r.at_speed.slice(0, 2));
  const angles = (of: { alpha: number | null }[]) => of.map((one) => one.alpha);
  assert.deepStrictEqual([angles(curve.flown), angles(curve.held.flown)], [angles(a), angles(b)]);
  const words = (svg: string) =>
    [...svg.matchAll(/<text class="carried-text" [^>]*>([^<]*)</g)].map((m) =>
      m[1].replace(/[\d.]+(?=, |:| deg)/g, "N"),
    );
  const dots = (svg: string) =>
    [...svg.matchAll(/<circle class="carried" cx="([^"]+)" cy="([^"]+)" r="4"\/>/g)].map((m) => m.slice(1).map(Number));
  for (const width of [320, 720, 1200]) {
    const { svg } = s.stallSvg(curve, { width, height: 500 });
    const at = scales(svg);
    const marks = dots(svg);
    assert.strictEqual(marks.length, 4);
    [...a, ...b].forEach((one, k) => {
      near(at.x(marks[k][0]), one.alpha as number, 0.03, `${width}: alpha`);
      near(at.y(marks[k][1]), one.CL, 0.003, `${width}: CL`);
    });
    assert.strictEqual(words(svg).length, 2);
  }
  const label = (svg: string) => [...svg.matchAll(/<text class="carried-text" [^>]*>([^<]*)</g)].map((m) => m[1]);
  const four = (x: number | null) => String(Number((x as number).toPrecision(4)));
  assert.deepStrictEqual(label(s.stallSvg(curve, SIZE).svg), [
    `speed 0.48, 0.45 at ${a.map((one) => four(one.alpha)).join(", ")} deg`,
    `held: speed 0.48, 0.45 at ${b.map((one) => four(one.alpha)).join(", ")} deg`,
  ]);
  // One alone also has its lift, drag and moment; beside a lift each has its label.
  const one = plain.at_speed[1];
  const lift = { CL: 1.2, alpha: 6.703, CDvis: 0.038, Cm: -0.1, message: null };
  const both = s.stallSvg(s.stallCurve({ ...plain, at_speed: one, at_CL: lift }), { width: 1200, height: 500 }).svg;
  assert.deepStrictEqual(label(both), [
    "CL 1.2 at 6.703 deg: CDvis 0.038, Cm -0.1",
    `speed 0.45: CL 1.008 at ${four(one.alpha)} deg: CDvis 0.0254, Cm -0.00666`,
  ]);
  assert.strictEqual(dots(both).length, 2);
  // A speed that no angle carries leaves the plot as it is.
  const alone = (at_speed: unknown) => s.stallSvg(s.stallCurve({ ...plain, at_speed }), SIZE).svg;
  assert.strictEqual(alone(plain.at_speed[2]), alone(undefined));
  assert.ok(!alone(undefined).includes("carried"));
});

test("T3493: the largest lift within the stops between the angles has its ring and dot, in both plots", async () => {
  const s = await media("stall.js");
  const refined = read("stall-refined.json") as Result;
  type Held = ReturnType<typeof inTrim> & { stops: { refined?: { CL: number; alpha: number; trim: number } } };
  const [held, coarse] = [read("stall-held-stops-refined.json") as Held, read("stall-held-stops.json") as Held];
  const { refined: best, ...rest } = held.stops;
  assert.ok(best !== undefined);
  // Every other number of the stops is as without it: steps of 5 degrees see only that at 5.
  assert.deepStrictEqual(rest, coarse.stops);
  const curve = s.stallCurve(refined, held);
  const { peak, given, fine } = curve.held.stops;
  assert.deepStrictEqual(peak, { alpha: best.alpha, CL: best.CL });
  assert.deepStrictEqual(fine, { alpha: best.alpha, CL: best.CL, trim: best.trim });
  assert.deepStrictEqual(given, { alpha: held.points[1].alpha, CL: held.points[1].CL });
  assert.ok(best.CL > (given.CL ?? Number.NaN) + 0.05 && best.alpha > 6 && best.alpha < 8, JSON.stringify(best));
  // The elevator is at its stop there, to the hundredth of a degree that the angle is found to.
  assert.ok(best.trim >= 5 && best.trim < 5.02, String(best.trim));
  const circles = (svg: string, cls: string) =>
    [...svg.matchAll(new RegExp(`<circle class="${cls}" cx="([^"]+)" cy="([^"]+)"`, "g"))].map((m) => [m[1], m[2]]);
  for (const width of [320, 480, 720, 1200]) {
    const size = { width, height: 500 };
    const { svg, areas } = s.stallSvg(curve, size, undefined, "trim(elevator)");
    const [upper, lower] = areas;
    const place = ({ box, x, y }: typeof upper, alpha: number, v: number): [number, number] => [
      box.left + ((alpha - x.min) / (x.max - x.min)) * (box.right - box.left),
      box.bottom - ((v - y.min) / (y.max - y.min)) * (box.bottom - box.top),
    ];
    const [dots, rings] = [circles(svg, "fine"), circles(svg, "peak")];
    assert.deepStrictEqual([dots.length, rings.length], [4, 3], String(width));
    assert.ok(
      rings.every((at) => dots.some((dot) => dot.join() === at.join())),
      "a dot in each ring",
    );
    for (const [dot, at] of [
      [dots[2], place(upper, best.alpha, best.CL)],
      [dots[3], place(lower, best.alpha, best.trim)],
    ]) {
      near(Number(dot[0]), at[0] as number, 0.006, `${width}: alpha`);
      near(Number(dot[1]), at[1] as number, 0.006, `${width}: height`);
    }
    // Another quantity under it has no dot of the elevator's.
    assert.strictEqual(circles(s.stallSvg(curve, size).svg, "fine").length, 3);
  }
  assert.ok(s.stallSvg(curve, SIZE).svg.includes(`>${s.stopsText(best)}<`));
  // Stops that take none of the lift: neither a ring nor a dot of their own.
  const whole = read("stall-held-refined.json") as Held & { refined: object };
  const wide = { min: -60, max: 60, CLmax: whole.CLmax, from: 0, to: 20, refined: whole.refined };
  const all = s.stallSvg(s.stallCurve(refined, { ...whole, stops: wide }), SIZE, undefined, "trim(elevator)").svg;
  assert.deepStrictEqual([circles(all, "fine").length, circles(all, "peak").length], [2, 2]);
  // T3497: stops that the elevator passes between two of the angles, held at none of them.
  const passed = s.stallCurve(refined, { ...held, stops: { ...held.stops, CLmax: null, from: null, to: null } });
  assert.deepStrictEqual([passed.held.stops.peak, passed.held.stops.given], [peak, null]);
  assert.strictEqual(s.stallSvg(passed, SIZE).svg, s.stallSvg(curve, SIZE).svg);
  // Without the box the panel is as it was: a ring at the state, and no dot.
  const bare = s.stallSvg(s.stallCurve(result(), coarse), SIZE, undefined, "trim(elevator)").svg;
  assert.deepStrictEqual([circles(bare, "fine").length, circles(bare, "peak").length], [0, 3]);
});

test("T3481: the control's stops as lines in the plot of its deflections, and a ring where they take some of its lift", async () => {
  const s = await media("stall.js");
  const [plain, held] = [result(), read("stall-held-stops.json") as ReturnType<typeof inTrim> & { stops: object }];
  const roll = "trim(elevator)";
  const lines = (svg: string) => [...svg.matchAll(/<path class="stop" d="M [^ ]+ ([^ ]+) H/g)].map((m) => Number(m[1]));
  const texts = (svg: string, cls: string) =>
    [...svg.matchAll(new RegExp(`class="${cls}"[^>]*>([^<]*)</text>`, "g"))].map((m) => m[1]);
  const rings = (svg: string) =>
    [...svg.matchAll(/<circle class="peak" cx="([^"]+)" cy="([^"]+)"/g)].map((m) => [Number(m[1]), Number(m[2])]);
  const curve = s.stallCurve(plain, held);
  // At 5 degrees it is turned by 7.8, at the largest lift of all, 10 degrees, by 0.4.
  const least = { CL: held.points[1].CL, alpha: 5 };
  assert.deepStrictEqual(curve.held.stops, { min: 5, max: 15, peak: least, given: least, fine: null });
  for (const width of [320, 480, 720, 1200]) {
    const size = { width, height: 500 };
    const drawn = s.stallSvg(curve, size, undefined, roll);
    const svg = drawn.svg as string;
    const { box, y } = drawn.areas[1];
    const at = (deg: number) => box.bottom - ((deg - y.min) / (y.max - y.min)) * (box.bottom - box.top);
    assert.strictEqual(lines(svg).length, 2);
    [5, 15].forEach((deg, k) => near(lines(svg)[k] as number, at(deg), 0.006, `${width}: ${deg}`));
    assert.ok(texts(svg, "name").includes("its stops at 5 and 15 deg"));
    const [said] = texts(svg, "stops-text");
    const words = `CL ${least.CL?.toPrecision(4)} at 5 deg`;
    assert.ok(
      said === `within the stops: largest ${words}` || (width < 720 && said === `stops: ${words}`),
      `${width}: ${said}`,
    );
    // Its ring is about the curve's own state there.
    const state = (drawn.points as { held?: boolean; state: number; x: number; y: number }[]).find(
      (p) => p.held === true && p.state === 1,
    );
    const ring = rings(svg).at(-1) as [number, number];
    assert.strictEqual(rings(svg).length, 3);
    near(ring[0], state?.x ?? Number.NaN, 0.006, "ring x");
    near(ring[1], state?.y ?? Number.NaN, 0.006, "ring y");
    // Without the lower plot, or with another one, only the ring; without stops neither.
    for (const other of [null, "Cm"]) {
      const { svg } = s.stallSvg(curve, size, undefined, other);
      assert.deepStrictEqual([lines(svg).length, rings(svg).length], [0, 3]);
    }
    const free = s.stallSvg(s.stallCurve(plain, inTrim()), size, undefined, roll).svg;
    assert.deepStrictEqual([lines(free).length, rings(free).length, texts(free, "stops-text")], [0, 2, []]);
    assert.ok(!free.includes('class="stop"'));
  }
  // A plot too low for all the labels leaves out that of the stops, not its ring.
  const low = s.stallSvg(curve, { width: 380, height: 260 }, undefined, roll).svg;
  assert.deepStrictEqual([texts(low, "stops-text"), rings(low).length], [[], 3]);
  assert.strictEqual(texts(low, "held-text").length, 1);
  // Stops that leave the largest lift have no ring of their own, and none without a state between them;
  // the axis holds them, unless typed limits don't.
  const given = (stops: object) => s.stallCurve(plain, { ...held, stops });
  const wide = given({ min: -40, max: 60, CLmax: held.CLmax, from: 0, to: 20 });
  const none = given({ min: 40, max: 50, CLmax: null, from: null, to: null });
  for (const [c, low, high] of [
    [wide, -40, 60],
    [none, -20, 50],
  ]) {
    const { svg } = s.stallSvg(c, SIZE, undefined, roll);
    assert.deepStrictEqual([lines(svg).length, rings(svg).length], [2, 2]);
    const axis = s.rollAxis(c, roll);
    assert.ok(axis.min <= low && axis.max >= high, JSON.stringify(axis));
  }
  const axes = { ...s.stallAxes(curve), roll: { min: -20, max: 10, step: 5 } };
  assert.strictEqual(lines(s.stallSvg(curve, SIZE, axes, roll).svg).length, 1);
  // The saved picture has their look too.
  const file = s.stallFile(curve, SIZE, undefined, { heading: "test", notes: [], roll }, { orange: "#654321" });
  assert.match(file, /\.stop \{ fill: none; stroke: #654321;/);
});

test("T3451: the curve held in trim, its deflections under it, and both largest lifts named, in wide and narrow panels", async () => {
  const s = await media("stall.js");
  const [plain, trimmed] = [result(), inTrim()];
  const curve = s.stallCurve(plain, trimmed);
  const roll = "trim(elevator)";
  assert.strictEqual(curve.held.control, "elevator");
  assert.deepStrictEqual((s.rolls(curve) as string[]).slice(-2), ["Cm", roll]);
  type Box = { left: number; right: number; top: number; bottom: number };
  for (const width of [280, 320, 360, 480, 720, 1200]) {
    for (const under of [null, roll]) {
      const what = `${under}, ${width}`;
      const { svg, points, areas } = s.stallSvg(curve, { width, height: 500 }, s.stallAxes(curve), under);
      // The values of the pixels, from the plots' own boxes.
      const at = (k: number, x: number, y: number) => {
        const { box, x: xs, y: ys } = areas[k];
        return [
          xs.min + ((x - box.left) / (box.right - box.left)) * (xs.max - xs.min),
          ys.max - ((y - box.top) / (box.bottom - box.top)) * (ys.max - ys.min),
        ];
      };
      // The first is the key's; the lower plot's has the curve's colour.
      const lines = [...svg.matchAll(/<path class="held" d="([^"]+)"/g)].slice(1).map((m) =>
        (m[1] as string)
          .split(/[ML] /)
          .filter((p) => p !== "")
          .map((p) => p.trim().split(" ").map(Number)),
      );
      assert.strictEqual(lines.length, under === null ? 1 : 2, what);
      lines.forEach((line, plot) => {
        assert.strictEqual(line.length, 5);
        line.forEach(([px, py], k) => {
          const [alpha, value] = at(plot, px, py);
          const want = trimmed.points[k];
          near(alpha, want.alpha, 0.06, what);
          near(value, (plot === 0 ? want.CL : want.trim) ?? Number.NaN, plot === 0 ? 0.01 : 0.15, what);
        });
      });
      const kinds = points as { x: number; y: number; state: number; held?: boolean; roll?: boolean }[];
      const states = kinds.filter((p) => p.held === true).map((p) => p.state);
      assert.deepStrictEqual(states, [0, 1, 2, 3, 4], what);
      assert.strictEqual(
        (svg.match(/<circle class="state held( apart)?"/g) ?? []).length,
        under === null ? 5 : 10,
        what,
      );
      assert.strictEqual(kinds.filter((p) => p.roll === true).length, under === null ? 0 : 5, what);
      // Both labels are in the plot, clear of the curves, the rings and each other.
      const labels = [
        ...svg.matchAll(/<text class="(peak|held|onset)-text" x="([^"]+)" y="([^"]+)"([^>]*)>([^<]*)</g),
      ].map(([, name, x, y, anchor, words]) => {
        const half = (6.2 * words.length) / 2;
        const to = anchor === "" ? half : anchor.includes("end") ? -half : 0;
        return { name, words, box: s.labelBox({ x: Number(x) + to, y: Number(y) }, 2 * half) as Box };
      });
      assert.deepStrictEqual(
        labels.map((l) => l.name),
        ["onset", "peak", "held"],
      );
      const said = labels[2].words as string;
      assert.ok(
        said === "held: largest CL 1.214 at 10 deg" || (width < 720 && said === "held: CL 1.214 at 10 deg"),
        said,
      );
      const plot = areas[0].box as Box;
      const rings = [...svg.matchAll(/<circle class="peak" cx="([^"]+)" cy="([^"]+)"/g)].map((m) => {
        const [x, y] = [Number(m[1]), Number(m[2])];
        return { left: x - 6, right: x + 6, top: y - 6, bottom: y + 6 };
      });
      assert.strictEqual(rings.length, 2);
      const apart = (a: Box, b: Box) =>
        a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
      for (const [k, { words, box }] of labels.entries()) {
        const of = `${what}: ${words}`;
        assert.ok(box.left >= plot.left - 0.01 && box.right <= plot.right + 0.01, of);
        assert.ok(box.top >= plot.top && box.bottom <= plot.bottom, of);
        assert.ok(
          [...rings, ...labels.slice(k + 1).map((l) => l.box)].every((b) => apart(box, b)),
          of,
        );
        assert.ok(
          lines[0].every((p, i) => i === 0 || !s.crosses(lines[0][i - 1], p, box)),
          of,
        );
      }
      // The key has the three lines, each clear of the next and of the plot.
      const names = [...svg.matchAll(/<text class="name" x="([^"]+)" y="([^"]+)">([^<]*)</g)]
        .map((m) => ({
          left: Number(m[1]) - 30,
          right: Number(m[1]) + 6.2 * m[3].length,
          y: Number(m[2]),
          words: m[3],
        }))
        .filter((n) => n.y < plot.top);
      assert.deepStrictEqual(
        names.map((n) => n.words),
        ["with the airfoils' polars", "elevator holds Cm at 0", "the lattice's, without stall"],
      );
      names.forEach((n, k) => {
        assert.ok(n.right <= width && n.y + 4 < plot.top, `${what}: ${n.words}`);
        assert.ok(
          names.slice(k + 1).every((o) => Math.abs(n.y - o.y) >= 16 || n.right <= o.left),
          `${what}: ${n.words}`,
        );
      });
      assert.strictEqual(svg.includes(">elevator (deg)</text>"), under !== null, what);
    }
  }
  // The mouse: a state in trim has its deflection and no moment, and the lower plot's states are those.
  const hover = [
    "alpha 10 deg",
    "CL 1.2143",
    "the lattice's CL 1.758",
    "CDvis 0.045941",
    "elevator 0.63855 deg holds Cm at 0",
    "no strip stalled",
  ];
  assert.deepStrictEqual(s.stallLines(s.stateAt(curve, { state: 2, held: true })), hover);
  assert.deepStrictEqual(s.stallLines(s.stateAt(curve, { state: 2 }, roll), roll), hover);
  assert.strictEqual(s.stateAt(curve, { state: 2 }, "Cm"), curve.points[2]);
  assert.ok(!s.stallLines(curve.points[2], roll).some((l: string) => l.includes("elevator")));
});

test("T3451: without a curve in trim the plot is as before, and states without one leave gaps", async () => {
  const s = await media("stall.js");
  const [plain, trimmed] = [result(), inTrim()];
  const alone = s.stallCurve(plain);
  assert.strictEqual(alone.held, null);
  assert.doesNotMatch(s.stallSvg(alone, SIZE).svg, /held|holds/);
  // Refused, or without a solution at any angle: the first curve alone.
  const none = trimmed.points.map((p) => ({ ...p, CL: null, trim: null }));
  for (const nothing of [null, { ...trimmed, points: none }, { ...trimmed, cm_zero: undefined }]) {
    const curve = s.stallCurve(plain, nothing);
    assert.strictEqual(curve.held, null);
    assert.deepStrictEqual(s.rolls(curve), s.rolls(alone));
  }
  // The control can't hold the third angle.
  const gap = trimmed.points.map((p, k) => (k === 2 ? { ...p, CL: null, trim: null, message: "no" } : p));
  const curve = s.stallCurve(plain, { ...trimmed, points: gap });
  const { svg, points } = s.stallSvg(curve, SIZE, s.stallAxes(curve), "trim(elevator)");
  const drawn = (points as { held?: boolean; roll?: boolean; state: number }[]).map((p) => [
    p.held === true ? "held" : p.roll === true ? "roll" : "",
    p.state,
  ]);
  assert.deepStrictEqual(
    drawn.filter(([kind]) => kind !== ""),
    ["held", "roll"].flatMap((kind) => [0, 1, 3, 4].map((k) => [kind, k])),
  );
  const [, upper, lower] = [...svg.matchAll(/<path class="held" d="([^"]+)"/g)].map((m) => m[1] as string);
  assert.deepStrictEqual(
    [upper, lower].map((d) => (d.match(/M /g) ?? []).length),
    [2, 2],
  );
  // The axis has room for a lift above the first curve's.
  const high = { ...trimmed, points: trimmed.points.map((p) => ({ ...p, CL: 4 })) };
  assert.ok(s.stallAxes(s.stallCurve(plain, high)).y.max >= 4);
  // The saved picture has the second curve in its colour.
  const file = s.stallFile(
    s.stallCurve(plain, trimmed),
    SIZE,
    undefined,
    { heading: "h", notes: [] },
    { orange: "#654321" },
  );
  assert.ok(file.includes("path.held { fill: none; stroke: #654321;") && file.includes('class="held"'), file);
});

/** T3058: the same angles at three deflections of the flap. */
const atFlaps = () =>
  JSON.parse(fs.readFileSync(path.resolve(ROOT, "../../tests/data/plots/test/stall-flaps.json"), "utf8")) as {
    control: string;
    deflections: (Result & { deflection: number })[];
  };

test("T3058: a line per deflection at the program's numbers, each with its angle at the end", async () => {
  const s = await media("stall.js");
  const flaps = atFlaps();
  const typed = { control: "flap", to: "0,10,20", result: flaps };
  const curve = s.stallCurve(result(), null, typed);
  assert.deepStrictEqual(
    curve.flaps.map((f: { at: unknown }) => f.at),
    [0, 10, 20].map((deg) => ({ control: "flap", deg })),
  );
  for (const size of [SIZE, { width: 360, height: 420 }]) {
    const { svg, points } = s.stallSvg(curve, size);
    const at = scales(svg);
    // The first path of the class is the key's.
    const lines = [...svg.matchAll(/<path class="flap" d="([^"]*)"\/>/g)].slice(1).map((m) => m[1] as string);
    assert.strictEqual(lines.length, 3);
    const labels = [...svg.matchAll(/<text class="flap-text" x="([^"]+)" y="([^"]+)">([^<]+)<\/text>/g)];
    assert.deepStrictEqual(
      labels.map((m) => m[3]),
      ["0°", "10°", "20°"],
    );
    flaps.deflections.forEach(({ points: states }, k) => {
      const solved = states.filter((p) => p.CL !== null);
      const steps = lines[k]
        .split(/[ML] /)
        .slice(1)
        .map((p) => p.trim().split(" ").map(Number));
      assert.strictEqual(steps.length, solved.length);
      solved.forEach((p, i) => {
        near(at.x(steps[i][0]), p.alpha, 0.05, "alpha");
        near(at.y(steps[i][1]), p.CL ?? NaN, 0.01, "CL");
      });
      const drawn = (points as { x: number; flap?: number; state: number }[]).filter((p) => p.flap === k);
      assert.deepStrictEqual(
        drawn.map((p) => states[p.state].alpha),
        solved.map((p) => p.alpha),
      );
      // Its number stands right of its last state, within the picture.
      const [x, y] = [Number(labels[k][1]), Number(labels[k][2])];
      const [endX, endY] = steps[steps.length - 1];
      near(x, endX + 6, 0.02, "the number's place");
      assert.ok(Math.abs(y - 4 - endY) <= 26 && y <= size.height, `${y} ${endY}`);
      assert.ok(x + 6.2 * labels[k][3].length <= size.width, `${x}`);
    });
    assert.ok(svg.includes(">flap at the angle beside it<"));
  }
});

test("T4002: each deflection has its line of the roll damping and of a dropped wing's steady roll", async () => {
  const s = await media("stall.js");
  type Side = { rate: number | null } | null;
  type State = { alpha: number; Clp: number; Cl_d: { aileron: number }; autorotation: { right: Side; left: Side } };
  type Row = { deflection: number; points: State[] };
  const read = (name: string) =>
    JSON.parse(fs.readFileSync(path.resolve(ROOT, `../../tests/data/plots/dropped-wing/${name}`), "utf8")) as unknown;
  const result = read("stall-ailerons.json") as { deflections: Row[] };
  const plain = s.stallCurve(read("stall.json"));
  const curve = s.stallCurve(read("stall.json"), null, { control: "aileron", to: "0,2", result });
  // The wing flies level, so the left wing's roll is the right one's mirrored; with the ailerons turned it is not.
  assert.deepStrictEqual(
    [s.rolls(plain), s.rolls(curve)].map((all: string[]) => all.includes("p'b/2V left")),
    [false, true],
  );
  for (const [roll, of] of [
    ["Clp", (p) => p.Clp],
    ["Cl_d(aileron)", (p) => p.Cl_d.aileron],
    ["p'b/2V right", (p) => p.autorotation.right?.rate ?? null],
    ["p'b/2V left", (p) => p.autorotation.left?.rate ?? null],
  ] as [string, (p: State) => number | null][]) {
    const axes = { ...s.stallAxes(curve), roll: s.rollAxis(curve, roll) };
    const { svg, points, areas } = s.stallSvg(curve, SIZE, axes, roll);
    const { box, x, y } = areas[1];
    const lines = [...svg.matchAll(/<path class="flap" d="([^"]*)"\/>/g)].slice(3).map((m) => m[1] as string);
    const numbers = [...svg.matchAll(/<text class="flap-text"[^>]*>([^<]+)</g)].slice(2).map((m) => m[1]);
    assert.deepStrictEqual([lines.length, numbers], [2, ["0°", "2°"]], roll);
    result.deflections.forEach(({ deflection, points: states }, k) => {
      const given = states.flatMap((p, state) => {
        const v = of(p);
        return v === null ? [] : [{ v, state, alpha: p.alpha }];
      });
      const steps = [...lines[k].matchAll(/[ML] (\S+) (\S+)/g)].map((m) => [Number(m[1]), Number(m[2])]);
      const below = (points as { x: number; y: number; flap?: number; state: number }[]).filter(
        (p) => p.flap === k && p.y > areas[0].box.bottom,
      );
      assert.deepStrictEqual(
        [steps.length, below.map((p) => p.state)],
        [given.length, given.map((p) => p.state)],
        `${roll} at ${deflection}`,
      );
      given.forEach(({ v, alpha }, i) => {
        const at = box.left + ((alpha - x.min) / (x.max - x.min)) * (box.right - box.left);
        const up = box.bottom - ((v - y.min) / (y.max - y.min)) * (box.bottom - box.top);
        near(steps[i][0], at, 0.01, `${roll} at ${deflection}: across`);
        near(steps[i][1], up, 0.01, `${roll} at ${deflection}`);
        const said = s.stallLines(s.stateAt(curve, below[i]), roll) as string[];
        assert.ok(
          said[1] === `aileron ${deflection} deg` && said.includes(`${roll} ${Number(v.toPrecision(5))}`),
          said.join("; "),
        );
      });
    });
  }
  // The axis is for the lines: a faster roll of a deflection, which has none, does not stretch it.
  const far = JSON.parse(JSON.stringify(result)) as {
    deflections: { points: { autorotation: { right: unknown } }[] }[];
  };
  far.deflections[1].points[6].autorotation.right = { rate: 0.1, from: 3, Cn: 0, faster: [{ rate: 5, from: 4 }] };
  const other = s.stallCurve(read("stall.json"), null, { control: "aileron", to: "0,2", result: far });
  assert.deepStrictEqual(s.rollAxis(other, "p'b/2V right"), s.rollAxis(curve, "p'b/2V right"));
});

test("T4008: a state says the speed that its polars were read at, where it has one", async () => {
  const s = await media("stall.js");
  const plain = read("stall-drag.json") as Result & { points: { own_speed?: number | null }[] };
  const own = { ...plain, points: plain.points.map((p, k) => ({ ...p, own_speed: [19.8123, null, 12.5][k] })) };
  const [before, curve] = [s.stallCurve(plain), s.stallCurve(own)];
  const said = (k: number, roll: string | null = null) => s.stallLines(curve.points[k], roll) as string[];
  const were = (k: number, roll: string | null = null) => s.stallLines(before.points[k], roll) as string[];
  for (const [k, words] of ["polars at speed 19.812", null, "polars at speed 12.5", null].entries()) {
    for (const roll of [null, "CL/CD"]) {
      const lines = said(k, roll);
      assert.deepStrictEqual(
        lines.filter((l) => l.startsWith("polars at speed")),
        words === null ? [] : [words],
      );
      // And nothing else of it changes.
      assert.deepStrictEqual(
        lines.filter((l) => l !== words),
        were(k, roll),
      );
    }
  }
  assert.ok(said(0).indexOf("polars at speed 19.812") < said(0).findIndex((l) => l.startsWith("CDvis")));
});

test("T4000: each deflection has its line of the sink rate, over the angles and over the speed", async () => {
  const s = await media("stall.js");
  type State = { alpha: number; CL: number | null; speed: number | null; sink: number | null };
  type Row = { deflection: number; points: State[] };
  const flaps = JSON.parse(
    fs.readFileSync(path.resolve(ROOT, "../../tests/data/plots/test/stall-flaps-drag.json"), "utf8"),
  ) as { deflections: Row[] };
  const turned = (rows: Row[]) => ({ control: "flap", to: "0,10,20", result: { ...flaps, deflections: rows } });
  const curve = s.stallCurve(flaps.deflections[0], null, turned(flaps.deflections));
  const end = (axis: { max: number }) => axis.max;
  for (const [roll, of] of [
    ["sink", (p: State) => p.alpha],
    ["sink(speed)", (p: State) => p.speed ?? NaN],
  ] as [string, (p: State) => number][]) {
    for (const size of [SIZE, { width: 360, height: 420 }]) {
      const axes = { ...s.stallAxes(curve), roll: s.rollAxis(curve, roll) };
      const { svg, points, areas } = s.stallSvg(curve, size, axes, roll);
      const { box, x, y } = areas[1];
      const lines = [...svg.matchAll(/<path class="flap" d="([^"]*)"\/>/g)].slice(4).map((m) => m[1] as string);
      const numbers = [...svg.matchAll(/<text class="flap-text" x="([^"]+)" y="([^"]+)">([^<]+)<\/text>/g)].slice(3);
      assert.deepStrictEqual([lines.length, numbers.map((m) => m[3])], [3, ["0°", "10°", "20°"]], roll);
      flaps.deflections.forEach(({ deflection, points: states }, k) => {
        const solved = states.filter((p) => p.sink !== null);
        const steps = [...lines[k].matchAll(/[ML] (\S+) (\S+)/g)].map((m) => [Number(m[1]), Number(m[2])]);
        assert.deepStrictEqual([steps.length, solved.length], [solved.length, 5 - k]);
        const below = (points as { x: number; y: number; flap?: number }[]).filter(
          (p) => p.flap === k && p.y > areas[0].box.bottom,
        );
        solved.forEach((p, i) => {
          const at = box.left + ((of(p) - x.min) / (x.max - x.min)) * (box.right - box.left);
          const up = box.bottom - (((p.sink ?? NaN) - y.min) / (y.max - y.min)) * (box.bottom - box.top);
          near(steps[i][0], at, 0.01, `${roll} at ${deflection}: across`);
          near(steps[i][1], up, 0.01, `${roll} at ${deflection}`);
          // Every one is on the axes, and the mouse finds it.
          assert.ok(at <= box.right + 0.01 && up >= box.top - 0.01, `${roll} at ${deflection}: ${i}`);
          near(below[i].x, at, 0.01, "found across");
          near(below[i].y, up, 0.01, "found");
        });
        const end = roll === "sink" ? steps[steps.length - 1][0] : Math.max(...steps.map(([at]) => at));
        near(Number(numbers[k][1]), end + 6, 0.02, "its number");
      });
      const boxes = numbers.map((m) => ({ x: Number(m[1]), y: Number(m[2]), right: Number(m[1]) + 6.2 * m[3].length }));
      for (const [k, a] of boxes.entries()) {
        for (const b of boxes.slice(k + 1)) {
          assert.ok(Math.abs(a.y - b.y) > 12 || a.right < b.x || b.right < a.x, `${roll}: the numbers stand apart`);
        }
      }
    }
  }
  // A setting that flies faster than the run case, or sinks far more: both axes still hold its least.
  const times = (speed: number, sink: number) =>
    flaps.deflections.map((row, k) => ({
      ...row,
      points: row.points.map((p) =>
        k === 0 || p.speed === null || p.sink === null ? p : { ...p, speed: p.speed * speed, sink: p.sink * sink },
      ),
    }));
  const fast = s.stallCurve(flaps.deflections[0], null, turned(times(3, 1)));
  const roll = s.rollAxis(fast, "sink(speed)");
  const speeds = s.stallSvg(fast, SIZE, { ...s.stallAxes(fast), roll }, "sink(speed)").areas[1].x;
  assert.ok(end(speeds) >= 3 * 0.4586 && end(speeds) < 2.5, String(end(speeds)));
  const alone = s.rollAxis(s.stallCurve(flaps.deflections[0]), "sink");
  assert.strictEqual(end(s.rollAxis(curve, "sink")), end(alone), "the least sets the axis");
  const steep = s.rollAxis(s.stallCurve(flaps.deflections[0], null, turned(times(1, 10))), "sink");
  // Those at up to twice the least of the steepest, 0.626: 0.419 is the largest.
  assert.strictEqual(end(steep), 0.5);
});

test("T3998: the plot below has each deflection's line of the drag, the glide and the moment", async () => {
  const s = await media("stall.js");
  const read = (name: string) =>
    JSON.parse(fs.readFileSync(path.resolve(ROOT, `../../tests/data/plots/test/${name}`), "utf8")) as unknown;
  type State = { alpha: number; CL: number | null; CDvis: number; CDind: number; Cm: number };
  const flaps = read("stall-flaps-drag.json") as { deflections: { deflection: number; points: State[] }[] };
  const turned = { control: "flap", to: "0,10,20", result: flaps };
  const plain = s.stallCurve(read("stall-drag.json"));
  const curve = s.stallCurve(read("stall-drag.json"), null, turned);
  const values: [string, (p: State) => number][] = [
    ["CD", (p) => p.CDvis + p.CDind],
    ["CL/CD", (p) => (p.CL ?? NaN) / (p.CDvis + p.CDind)],
    ["Cm", (p) => p.Cm],
  ];
  for (const [roll, of] of values) {
    for (const size of [SIZE, { width: 360, height: 420 }]) {
      const axes = { ...s.stallAxes(curve), roll: s.rollAxis(curve, roll) };
      const { svg, points, areas } = s.stallSvg(curve, size, axes, roll);
      const { box, x, y } = areas[1];
      const all = flaps.deflections.flatMap((d) => d.points.filter((p) => p.CL !== null).map(of));
      assert.ok(Math.min(...all) >= y.min && Math.max(...all) <= y.max, `${roll}: all on the axis`);
      const across = (alpha: number) => box.left + ((alpha - x.min) / (x.max - x.min)) * (box.right - box.left);
      const up = (v: number) => box.bottom - ((v - y.min) / (y.max - y.min)) * (box.bottom - box.top);
      // The key's, three of the lift, and three below.
      const lines = [...svg.matchAll(/<path class="flap" d="([^"]*)"\/>/g)].slice(4).map((m) => m[1] as string);
      const numbers = [...svg.matchAll(/<text class="flap-text" x="([^"]+)" y="([^"]+)">([^<]+)<\/text>/g)].slice(3);
      assert.deepStrictEqual([lines.length, numbers.map((m) => m[3])], [3, ["0°", "10°", "20°"]], roll);
      flaps.deflections.forEach(({ deflection, points: states }, k) => {
        const solved = states.flatMap((p, state) => (p.CL === null ? [] : [{ p, state }]));
        const steps = lines[k]
          .split(/[ML] /)
          .slice(1)
          .map((p) => p.trim().split(" ").map(Number));
        const below = (points as { x: number; y: number; flap?: number; state: number }[]).filter(
          (p) => p.flap === k && p.y > areas[0].box.bottom,
        );
        assert.deepStrictEqual([steps.length, below.map((p) => p.state)], [solved.length, solved.map((o) => o.state)]);
        solved.forEach(({ p, state }, i) => {
          near(steps[i][0], across(p.alpha), 0.01, `${roll} at ${deflection}: alpha`);
          near(steps[i][1], up(of(p)), 0.01, `${roll} at ${deflection}`);
          near(below[i].y, up(of(p)), 0.01, "the mouse finds it there");
          const lines = s.stallLines(s.stateAt(curve, below[i]), roll) as string[];
          assert.strictEqual(lines[1], `flap ${deflection} deg`);
          assert.ok(lines.includes(`${roll} ${Number(of(p).toPrecision(5))}`), `${lines.join("; ")}: ${state}`);
        });
        const [nx, ny] = [Number(numbers[k][1]), Number(numbers[k][2])];
        near(nx, steps[steps.length - 1][0] + 6, 0.02, "its number");
        assert.ok(ny > areas[0].box.bottom && ny <= box.bottom && nx + 6.2 * numbers[k][3].length <= size.width);
      });
    }
  }
  // The run case's own line stays at its heights on the same axes (the numbers at its right take width; wide enough
  // for one row of names), and a number that the lines lack draws none.
  const heights = (c: unknown): number[] => {
    const axes = { x: s.stallAxes(plain).x, y: s.stallAxes(curve).y, roll: s.rollAxis(curve, "CL/CD") };
    const { svg } = s.stallSvg(c, { width: 1200, height: 480 }, axes, "CL/CD") as { svg: string };
    const line = /<path class="roll" d="([^"]*)"/.exec(svg)?.[1] ?? "";
    return [...line.matchAll(/[ML] \S+ (\S+)/g)].map((m) => Number(m[1]));
  };
  assert.strictEqual(heights(plain).length, 5);
  assert.deepStrictEqual(heights(curve), heights(plain));
  const without = s.stallCurve(read("stall-drag.json"), null, { ...turned, result: atFlaps() });
  const { svg } = s.stallSvg(without, SIZE, s.stallAxes(without), "CL/CD");
  assert.strictEqual(svg.match(/<path class="flap"/g)?.length, 4);
  assert.strictEqual(svg.match(/class="flap-text"/g)?.length, 3);
});

test("T3058: a state of a deflection's line says it, and the other lines are as before", async () => {
  const s = await media("stall.js");
  const flaps = atFlaps();
  const typed = { control: "flap", to: "0,10,20", result: flaps };
  const [alone, curve] = [s.stallCurve(result()), s.stallCurve(result(), null, typed)];
  assert.deepStrictEqual(alone.flaps, []);
  assert.doesNotMatch(s.stallSvg(alone, SIZE).svg, /flap/);
  assert.deepStrictEqual({ ...curve, flaps: [] }, alone);
  const p = flaps.deflections[1].points[1];
  const lines = s.stallLines(s.stateAt(curve, { state: 1, flap: 1 }));
  assert.deepStrictEqual(lines.slice(0, 2), [`alpha ${p.alpha} deg`, "flap 10 deg"]);
  assert.strictEqual(lines[2], `CL ${Number((p.CL ?? NaN).toPrecision(5))}`);
  assert.strictEqual(s.stateAt(curve, { state: 1 }), curve.points[1]);
  // One deflection has no list in the program's answer: it is the one typed.
  const { deflections } = flaps;
  const one = s.flapCurves({ control: "flap", to: " 10 ", result: deflections[1] });
  assert.deepStrictEqual(one, [curve.flaps[1]]);
  // Refused, or without a solution at any angle: no line.
  const none = deflections.map((d) => ({ ...d, points: d.points.map((q) => ({ ...q, CL: null })) }));
  for (const nothing of [
    { control: "flap", to: "", result: null },
    { control: "flap", to: "0,x", result: null },
    { control: "flap", to: "0,10,20", result: { ...flaps, deflections: none } },
    { control: "flap", to: "", result: deflections[1] },
  ]) {
    assert.deepStrictEqual(s.stallCurve(result(), null, nothing).flaps, []);
  }
  // The axis has room for the largest of them, and the saved picture their colour.
  const high = deflections.map((d) => ({ ...d, points: d.points.map((q) => ({ ...q, CL: 4 })) }));
  const tall = s.stallCurve(result(), null, { ...typed, result: { ...flaps, deflections: high } });
  assert.ok(s.stallAxes(tall).y.max >= 4);
  const file = s.stallFile(curve, SIZE, undefined, { heading: "h", notes: [] }, { purple: "#123456" });
  assert.ok(file.includes("path.flap { fill: none; stroke: #123456;") && file.includes('class="flap"'), file);
  // States that rest on a polar carried on are dashed there too.
  const made = deflections.map((d) => ({ ...d, points: d.points.map((q, k) => (k > 2 ? { ...q, made_up: [1] } : q)) }));
  const { svg } = s.stallSvg(s.stallCurve(result(), null, { ...typed, result: { ...flaps, deflections: made } }), SIZE);
  assert.ok(svg.includes('class="flap made-up"') && svg.includes(">past the polars' end<"), svg);
});

test("T3058: numbers at lines' ends keep apart, near their ends and above the bottom", async () => {
  const s = await media("stall.js");
  // Ends in two columns, by a fixed generator of numbers.
  let seed = 7;
  const next = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  for (let round = 0; round < 300; round++) {
    const count = 1 + Math.floor(next() * 9);
    const ends = Array.from({ length: count }, () => ({
      x: next() < 0.7 ? 700 : 400,
      y: 40 + next() * 360,
      width: 12 + next() * 20,
    }));
    const rows = s.endRows(ends, 400) as number[];
    assert.strictEqual(rows.length, count);
    ends.forEach((a, i) => {
      const column = ends.filter((b) => b.x === a.x).length;
      assert.ok(rows[i] <= 400 + 1e-9 && Math.abs(rows[i] - a.y) <= 13 * (column - 1) + 1e-9, `${rows[i]} ${a.y}`);
      ends.forEach((b, j) => {
        if (i < j && a.x === b.x) {
          assert.ok(Math.abs(rows[i] - rows[j]) >= 13 - 1e-9, `${rows}`);
        }
      });
    });
  }
  assert.deepStrictEqual(s.endRows([], 400), []);
});
