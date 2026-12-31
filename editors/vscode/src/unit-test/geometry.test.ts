// T513: the 3D panel's data side (media/geometry-scene.js) on the server's
// volar/geometry snapshot for vanilla (crates/volar-lsp/tests/geometry/), and
// the tree-id selection rule shared with src/panels/geometry.ts.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import { pathToFileURL } from "url";
import { selectionOf, stripNodeOf } from "../panels/selection";

type Sel = { kind: string; index: number; strip?: number; section?: number } | null;
type Quad = number[][];
interface Scene {
  status: string;
  error: string | null;
  bounds: { min: number[]; max: number[] } | null;
  surfaces: {
    name: string;
    source: number;
    image: boolean;
    empty: boolean;
    panels: number;
    triangles: number[];
    grid: number[];
  }[];
  bodies: { name: string; source: number; image: boolean; lines: number[] }[];
}
interface SceneModule {
  SCHEMA: number;
  selectionOf(id: unknown): Sel;
  quadTriangles(q: Quad[]): number[];
  quadEdges(q: Quad[]): number[];
  bodyLines(n: (number | null)[][], sides?: number): number[];
  buildScene(g: unknown): Scene | null;
  summary(s: Scene | null): { surfaces: number; sources: number; bodies: number; panels: number; triangles: number };
  highlighted(s: Scene | null, sel: Sel): number;
  frame(b: unknown, fov?: number, aspect?: number): { target: number[]; radius: number; distance: number };
  inView(
    p: number[],
    v: { target: number[]; distance: number; azimuth: number; elevation: number },
    fov: number,
    aspect: number,
  ): boolean;
  orbitPosition(t: number[], d: number, az: number, el: number): number[];
}

const ROOT = path.resolve(__dirname, "..", "..");
const SNAP = path.resolve(ROOT, "..", "..", "crates", "volar-lsp", "tests", "geometry", "vanilla.avl.json");

async function scene(): Promise<SceneModule> {
  const url = pathToFileURL(path.join(ROOT, "media", "geometry-scene.js")).href;
  return (await import(url)) as SceneModule;
}

function vanilla(): unknown {
  return JSON.parse(fs.readFileSync(SNAP, "utf8"));
}

const close = (a: number, b: number, tol = 1e-12) => Math.abs(a - b) <= tol;

test("tree ids select a surface or a body, the same in the panel and the extension", async () => {
  const m = await scene();
  const cases: [unknown, Sel][] = [
    ["surface/0", { kind: "surface", index: 0 }],
    ["surface/2/section/3", { kind: "surface", index: 2, section: 2 }],
    ["surface/1/section/1/control/0", { kind: "surface", index: 1, section: 0 }],
    ["surface/1/section/12/design/1", { kind: "surface", index: 1, section: 11 }],
    ["surface/1/section/0", { kind: "surface", index: 1 }],
    ["surface/1/section/2x", { kind: "surface", index: 1 }],
    ["body/4", { kind: "body", index: 4 }],
    ["surfaces", null],
    ["bodies", null],
    ["config", null],
    ["controls/0", null],
    ["surface/x", null],
    // T136: a strip under a run case's results.
    ["runcase/1/strips/2/5", { kind: "strip", index: 2, strip: 5 }],
    ["runcase/12/strips/0/0", { kind: "strip", index: 0, strip: 0 }],
    ["runcase/1/strips/2", null],
    ["runcase/1/strips", null],
    ["runcase/1/forces", null],
    ["runcase/1/strips/2/5/x", null],
    ["surface/", null],
    ["surface/12abc", null],
    ["xsurface/1", null],
    [undefined, null],
    [3, null],
  ];
  for (const [id, want] of cases) {
    assert.deepStrictEqual(m.selectionOf(id), want, String(id));
    if (typeof id === "string" || id === undefined) {
      assert.deepStrictEqual(selectionOf(id), want, String(id));
    }
  }
});

test("a quad is two triangles and four edges; non-finite quads are skipped", async () => {
  const m = await scene();
  const q: Quad = [
    [0, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [1, 0, 0],
  ];
  assert.deepStrictEqual(m.quadTriangles([q]), [0, 0, 0, 0, 1, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0, 1, 0, 0]);
  assert.deepStrictEqual(m.quadEdges([q]), [0, 0, 0, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 1, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0]);
  const bad = [q[0], q[1], [1, null as unknown as number, 0], q[3]];
  assert.deepStrictEqual(m.quadTriangles([bad, q]).length, 18);
  assert.deepStrictEqual(m.quadEdges([bad]).length, 0);
  assert.deepStrictEqual(m.quadTriangles([[q[0], q[1], q[2]]]), []);
});

test("a body is its source line plus a circle per node of positive radius", async () => {
  const m = await scene();
  const lines = m.bodyLines(
    [
      [0, 0, 0, 0],
      [1, 0, 0, 0.5],
      [2, 0, 0, null],
      [3, 1, 2, 0.25],
    ],
    8,
  );
  // 3 source segments (the node with a null radius stays on the line) and
  // 2 circles of 8 segments.
  assert.strictEqual(lines.length, (3 + 2 * 8) * 6);
  // Circle points lie in the plane x = node x at the node's radius.
  for (let s = 3; s < 3 + 8; s++) {
    for (const off of [0, 3]) {
      const [x, y, z] = lines.slice(s * 6 + off, s * 6 + off + 3);
      assert.strictEqual(x, 1);
      assert.ok(close(Math.hypot(y, z), 0.5), `${y} ${z}`);
    }
  }
  for (let s = 11; s < 19; s++) {
    const [x, y, z] = lines.slice(s * 6, s * 6 + 3);
    assert.strictEqual(x, 3);
    assert.ok(close(Math.hypot(y - 1, z - 2), 0.25));
  }
  // The circle closes.
  assert.ok(close(lines[3 * 6 + 1], lines[10 * 6 + 4]) && close(lines[3 * 6 + 2], lines[10 * 6 + 5]));
  assert.deepStrictEqual(m.bodyLines([[0, 0, null, 1]]), []);
});

test("vanilla: 3 surfaces of the file, 5 with images, 294 panels, no bodies", async () => {
  const m = await scene();
  const g = vanilla() as { surfaces: { panels: Quad[] }[] };
  const s = m.buildScene(g);
  assert.ok(s);
  assert.deepStrictEqual(m.summary(s), { surfaces: 5, sources: 3, bodies: 0, panels: 294, triangles: 588 });
  assert.deepStrictEqual(
    s.surfaces.map((x) => [x.name, x.source, x.image]),
    [
      ["Wing", 0, false],
      ["Wing (YDUP)", 0, true],
      ["H-stab", 1, false],
      ["H-stab (YDUP)", 1, true],
      ["V-stab", 2, false],
    ],
  );
  // Every triangle vertex is a panel corner of the server's answer.
  for (const [k, surf] of s.surfaces.entries()) {
    const corners = new Set(g.surfaces[k].panels.flat().map((p) => p.join(",")));
    assert.strictEqual(surf.triangles.length, surf.panels * 18);
    assert.strictEqual(surf.grid.length, surf.panels * 24);
    for (let i = 0; i < surf.triangles.length; i += 3) {
      assert.ok(corners.has(surf.triangles.slice(i, i + 3).join(",")), `${surf.name} vertex ${i / 3}`);
    }
  }
  // An image mirrors its surface in y.
  const [wing, image] = [s.surfaces[0].triangles, s.surfaces[1].triangles];
  const ys = (t: number[]) => t.filter((_, i) => i % 3 === 1);
  assert.ok(Math.min(...ys(wing)) >= 0 && Math.max(...ys(image)) <= 0);
  assert.ok(close(Math.max(...ys(wing)), -Math.min(...ys(image))));
});

test("selection highlights a surface and its image, or a body", async () => {
  const m = await scene();
  const s = m.buildScene(vanilla());
  assert.strictEqual(m.highlighted(s, { kind: "surface", index: 0 }), 2);
  assert.strictEqual(m.highlighted(s, { kind: "surface", index: 2 }), 1);
  assert.strictEqual(m.highlighted(s, { kind: "surface", index: 3 }), 0);
  assert.strictEqual(m.highlighted(s, { kind: "body", index: 0 }), 0);
  assert.strictEqual(m.highlighted(s, null), 0);
  assert.strictEqual(m.highlighted(null, { kind: "surface", index: 0 }), 0);
  // T136: one strip of a drawn surface (vanilla's wing has 12).
  assert.strictEqual(m.highlighted(s, { kind: "strip", index: 0, strip: 11 }), 1);
  assert.strictEqual(m.highlighted(s, { kind: "strip", index: 0, strip: 12 }), 0);
  assert.strictEqual(m.highlighted(s, { kind: "strip", index: 9, strip: 0 }), 0);
  const outline = (m as unknown as { stripOutline(g: unknown, i: number, k: number): number[] }).stripOutline;
  const q = (vanilla() as { surfaces: { strips: number[][][] }[] }).surfaces[0].strips[3];
  assert.deepStrictEqual(
    outline(vanilla(), 0, 3),
    [0, 1, 1, 2, 2, 3, 3, 0].flatMap((k) => q[k]),
  );
  assert.deepStrictEqual(outline(vanilla(), 0, 12), []);
  const withBody = m.buildScene({
    schema: 1,
    status: "loaded",
    error: null,
    bounds: null,
    surfaces: [],
    bodies: [
      { name: "Pod", source: 0, image: false, nodes: [[0, 0, 0, 0.1]] },
      { name: "Pod", source: 0, image: true, nodes: [[0, 0, 0, 0.1]] },
    ],
  });
  assert.strictEqual(m.highlighted(withBody, { kind: "body", index: 0 }), 2);
  assert.strictEqual(m.highlighted(withBody, { kind: "surface", index: 0 }), 0);
});

test("other answers: null, another schema, an error", async () => {
  const m = await scene();
  assert.strictEqual(m.buildScene(null), null);
  assert.strictEqual(m.buildScene({ schema: 2, surfaces: [] }), null);
  assert.deepStrictEqual(m.summary(null), { surfaces: 0, sources: 0, bodies: 0, panels: 0, triangles: 0 });
  const e = m.buildScene({ schema: 1, status: "error", error: "bad", surfaces: [], bodies: [], bounds: null });
  assert.ok(e);
  assert.deepStrictEqual([e.status, e.error, e.bounds], ["error", "bad", null]);
  assert.deepStrictEqual(m.summary(e).surfaces, 0);
});

test("the camera frames the bounds and orbits around their middle", async () => {
  const m = await scene();
  const f = m.frame({ min: [0, -2, 0], max: [1, 2, 0] }, 40);
  assert.deepStrictEqual(f.target, [0.5, 0, 0]);
  assert.ok(close(f.radius, Math.hypot(1, 4) / 2));
  assert.ok(close(f.distance * Math.sin((20 * Math.PI) / 180), f.radius));
  // T2834: a view narrower than it is high fits the box across; a wide one, and no size at all, in its height.
  const box = { min: [0, -2, 0], max: [1, 2, 0] };
  for (const aspect of [0.2, 0.5, 0.9]) {
    const across = Math.atan(Math.tan((20 * Math.PI) / 180) * aspect);
    const n = m.frame(box, 40, aspect);
    assert.ok(close(n.distance * Math.sin(across), f.radius), String(aspect));
    // Every corner is in view from all around.
    for (let k = 0; k < 24; k++) {
      const view = { target: n.target, distance: n.distance, azimuth: (k * Math.PI) / 12, elevation: Math.PI / 7 };
      for (const p of [
        [0, -2, 0],
        [0, 2, 0],
        [1, -2, 0],
        [1, 2, 0],
      ]) {
        assert.ok(m.inView(p, view, 40, aspect), `${aspect} ${k} ${p}`);
      }
    }
  }
  for (const aspect of [1, 2.5, 0, NaN, Infinity]) {
    assert.strictEqual(m.frame(box, 40, aspect).distance, f.distance, String(aspect));
  }
  // No bounds: a unit box.
  assert.deepStrictEqual(m.frame(null).target, [0, 0, 0]);
  // A point still gets a positive distance.
  assert.ok(m.frame({ min: [1, 1, 1], max: [1, 1, 1] }).distance > 0);
  // Azimuth 0 looks aft at the nose; elevation pi/2 looks down.
  const t = [1, 2, 3];
  const front = m.orbitPosition(t, 10, 0, 0);
  assert.ok(close(front[0], -9) && close(front[1], 2) && close(front[2], 3));
  const side = m.orbitPosition(t, 10, Math.PI / 2, 0);
  assert.ok(close(side[0], 1) && close(side[1], -8) && close(side[2], 3));
  const top = m.orbitPosition(t, 10, 0.3, Math.PI / 2);
  assert.ok(close(top[0], 1) && close(top[1], 2) && close(top[2], 13));
  // The distance is kept for any angles.
  for (const [az, el] of [
    [0.1, 0.2],
    [2, -1],
    [-3, 1.5],
  ]) {
    const p = m.orbitPosition(t, 7, az, el);
    assert.ok(close(Math.hypot(p[0] - 1, p[1] - 2, p[2] - 3), 7));
  }
});

test("T3484: the compile step puts what the pages use of three.js, and nothing else, into one module", async () => {
  const [folder, media] = [path.join(ROOT, "out", "vendor", "three"), path.join(ROOT, "media")];
  assert.deepStrictEqual(fs.readdirSync(folder).sort(), ["LICENSE", "three.js"]);
  const file = path.join(folder, "three.js");
  const text = fs.readFileSync(file, "utf8");
  assert.doesNotMatch(text, /\b(?:from|import)\s*["']/);
  // The library's names are read by name alone, so that the script finds them.
  const scripts = fs.readdirSync(media).filter((f) => f.endsWith(".js"));
  const pages = scripts.map((f) => fs.readFileSync(path.join(media, f), "utf8")).join("\n");
  const uses = [...pages.matchAll(/\bTHREE\b(\.\w+)?/g)].map((m) => m[1]);
  assert.strictEqual(uses.filter((name) => name === undefined).length, 1, "its import");
  const wanted = [...new Set(uses.filter((name) => name !== undefined).map((name) => name.slice(1)))].sort();
  type Three = Record<string, unknown>;
  const load = (at: string) => import(pathToFileURL(at).href) as Promise<Three>;
  const [ours, whole] = [await load(file), await load(path.join(ROOT, "node_modules/three/build/three.module.js"))];
  assert.deepStrictEqual(Object.keys(ours).sort(), wanted);
  assert.ok(wanted.length > 15 && wanted.every((name) => typeof ours[name] === typeof whole[name]));
  // Its version is the library's, and it holds less than half of it.
  const { version } = JSON.parse(fs.readFileSync(path.join(ROOT, "node_modules/three/package.json"), "utf8")) as {
    version: string;
  };
  assert.ok(text.includes(`"${version.split(".")[1]}"`), version);
  const size = (f: string) => fs.statSync(path.join(ROOT, "node_modules/three/build", f)).size;
  assert.ok(text.length < 0.5 * (size("three.module.js") + size("three.core.js")), String(text.length));
});

// T1626: the run case of a strip node, for the results panel's row.
test("strip nodes for the results panel", () => {
  assert.deepStrictEqual(stripNodeOf("runcase/1/strips/2/5"), { case: 1, index: 2, strip: 5 });
  assert.deepStrictEqual(stripNodeOf("runcase/12/strips/0/0"), { case: 12, index: 0, strip: 0 });
  for (const id of ["runcase/1/strips/2", "runcase/1/forces", "runcase/1/strips/2/5/x", "surface/1", "", undefined]) {
    assert.strictEqual(stripNodeOf(id), null, String(id));
  }
});

// T2873: the box the camera turns to for a tree item.
test("the box around a selection", async () => {
  const m = await scene();
  const box = (
    m as unknown as {
      selectionBox(s: unknown, g: unknown, sel: unknown): { min: number[]; max: number[] } | null;
    }
  ).selectionBox;
  const g = vanilla() as { surfaces: { source: number; panels: number[][][]; strips: number[][][] }[] };
  const s = m.buildScene(g);
  const around = (points: number[][]) => ({
    min: [0, 1, 2].map((k) => Math.min(...points.map((p) => p[k]))),
    max: [0, 1, 2].map((k) => Math.max(...points.map((p) => p[k]))),
  });
  for (const index of [0, 1, 2]) {
    const parts = g.surfaces.filter((x) => x.source === index);
    const want = around(parts.flatMap((x) => x.panels.flat()));
    assert.deepStrictEqual(box(s, g, { kind: "surface", index }), want);
    // The wing with its image is as wide on both sides.
    assert.ok(index !== 0 || (parts.length === 2 && close(want.min[1], -want.max[1])));
  }
  assert.deepStrictEqual(box(s, g, { kind: "strip", index: 0, strip: 3 }), around(g.surfaces[0].strips[3]));
  for (const none of [
    null,
    { kind: "surface", index: 9 },
    { kind: "body", index: 0 },
    { kind: "strip", index: 0, strip: 99 },
  ]) {
    assert.strictEqual(box(s, g, none), null);
  }
  assert.strictEqual(box(null, null, { kind: "surface", index: 0 }), null);
  // A body's circles count, not only its line.
  const body = {
    ...g,
    surfaces: [],
    bodies: [
      {
        name: "b",
        source: 0,
        nodes: [
          [0, 1, 0, 0],
          [2, 1, 0, 0.5],
        ],
      },
    ],
  };
  const round = box(m.buildScene(body), body, { kind: "body", index: 0 });
  assert.deepStrictEqual(round, { min: [0, 0.5, -0.5], max: [2, 1.5, 0.5] });
});

// T2881: a section picked in the tree: its line on the surface and its image.
test("the chord lines of a section, and the box the camera turns to", async () => {
  const m = (await scene()) as unknown as {
    buildScene(g: unknown): unknown;
    sectionLines(g: unknown, sel: unknown): number[];
    selectionBox(s: unknown, g: unknown, sel: unknown): { min: number[]; max: number[] } | null;
    keptSelection(g: unknown, sel: unknown): unknown;
  };
  const g = vanilla() as {
    surfaces: { source: number; image: boolean; strips: number[][][]; sections: number[][][] }[];
  };
  const s = m.buildScene(g);
  const [wing, image] = g.surfaces;
  assert.deepStrictEqual([wing.source, wing.image, image.source, image.image], [0, false, 0, true]);
  const tip = wing.sections.length - 1;
  for (const section of [0, tip]) {
    const pick = { kind: "surface", index: 0, section };
    const lines = m.sectionLines(g, pick);
    assert.deepStrictEqual(lines, [...wing.sections[section].flat(), ...image.sections[section].flat()]);
    // The image's line is the wing's, mirrored in y.
    lines.slice(0, 6).forEach((x, i) => assert.ok(close(i % 3 === 1 ? -x : x, lines[6 + i]), String(i)));
    // The camera turns to the file's own wing, not to the middle of the two.
    const [le, te] = wing.sections[section];
    assert.deepStrictEqual(m.selectionBox(s, g, pick), { min: le, max: te });
    assert.deepStrictEqual(m.keptSelection(g, pick), pick);
  }
  // The root's and the tip's lines are the outer sides of the first and the last strip.
  assert.deepStrictEqual(wing.sections[0], [wing.strips[0][0], wing.strips[0][3]]);
  const last = wing.strips[wing.strips.length - 1];
  assert.deepStrictEqual(wing.sections[tip], [last[1], last[2]]);
  // No section, one the surface lacks, or a geometry without them: the surface stays selected.
  const surface = { kind: "surface", index: 0 };
  assert.deepStrictEqual(m.sectionLines(g, surface), []);
  const gone = { kind: "surface", index: 0, section: tip + 1 };
  assert.deepStrictEqual(m.sectionLines(g, gone), []);
  assert.deepStrictEqual(m.keptSelection(g, gone), surface);
  assert.deepStrictEqual(m.selectionBox(s, g, gone), m.selectionBox(s, g, surface));
  const old = { surfaces: g.surfaces.map((x) => ({ ...x, sections: undefined })) };
  assert.deepStrictEqual(m.sectionLines(old, { ...surface, section: 0 }), []);
  const bad = { surfaces: [{ ...wing, sections: [[[NaN, 0, 0], wing.sections[0][1]]] }] };
  assert.deepStrictEqual(m.sectionLines(bad, { ...surface, section: 0 }), []);
  for (const none of [null, undefined, { kind: "strip", index: 0, strip: 1 }, { kind: "body", index: 0 }]) {
    assert.deepStrictEqual(m.sectionLines(g, none), []);
  }
  assert.deepStrictEqual(m.sectionLines(null, { ...surface, section: 0 }), []);
});

// T3206: a picked section's number and airfoil, at its leading edge.
test("the label of a picked section", async () => {
  const m = (await scene()) as unknown as {
    sectionLabel(g: unknown, sel: unknown): { text: string; at: number[] } | null;
  };
  const g = vanilla() as { surfaces: { source: number; image: boolean; sections: number[][][]; airfoils: unknown }[] };
  // The tail's surfaces are flat plates; the fin has no image.
  assert.deepStrictEqual(
    g.surfaces.map((s) => [s.source, s.image, s.airfoils]),
    [
      [0, false, ["sd7037.dat", "sd7037.dat"]],
      [0, true, ["sd7037.dat", "sd7037.dat"]],
      [1, false, [null, null]],
      [1, true, [null, null]],
      [2, false, [null, null]],
    ],
  );
  let labels = 0;
  g.surfaces.forEach(({ source, image, sections, airfoils }) => {
    sections.forEach(([le], section) => {
      const label = m.sectionLabel(g, { kind: "surface", index: source, section });
      const name = (airfoils as (string | null)[])[section] ?? "no airfoil";
      assert.strictEqual(label?.text, `Section ${section + 1}: ${name}`);
      // On the file's own surface, not on its image.
      assert.strictEqual(JSON.stringify(label.at) === JSON.stringify(le), !image || le[1] === 0);
      labels += 1;
    });
  });
  assert.strictEqual(labels, 10);
  // An older server's answer names no airfoils: the number alone.
  const first = { kind: "surface", index: 0, section: 0 };
  const old = { surfaces: g.surfaces.map((s) => ({ ...s, airfoils: undefined })) };
  assert.strictEqual(m.sectionLabel(old, first)?.text, "Section 1");
  // Nothing marked, no label.
  const whole = { kind: "surface", index: 0 };
  for (const none of [null, undefined, whole, { ...whole, section: 2 }, { kind: "strip", index: 0, strip: 1 }]) {
    assert.strictEqual(m.sectionLabel(g, none), null);
  }
  assert.strictEqual(m.sectionLabel(null, first), null);
});

// T1687: a redrawn geometry keeps a strip selection only while it has that strip.
test("the selection kept across a redraw", async () => {
  const m = (await import(pathToFileURL(path.join(ROOT, "media", "geometry-scene.js")).href)) as unknown as {
    keptSelection(g: unknown, sel: unknown): unknown;
  };
  const g = vanilla();
  const strip = { kind: "strip", index: 0, strip: 11 };
  assert.deepStrictEqual(m.keptSelection(g, strip), strip, "vanilla's wing has 12 strips");
  assert.strictEqual(m.keptSelection(g, { kind: "strip", index: 0, strip: 12 }), null);
  assert.strictEqual(m.keptSelection(g, { kind: "strip", index: 9, strip: 0 }), null);
  assert.strictEqual(m.keptSelection({ schema: 1, surfaces: [] }, strip), null);
  assert.strictEqual(m.keptSelection(null, strip), null);
  const surface = { kind: "surface", index: 7 };
  assert.deepStrictEqual(m.keptSelection(g, surface), surface, "other selections stay");
  assert.strictEqual(m.keptSelection(g, null), null);
  assert.strictEqual(m.keptSelection(g, undefined), null);
});

test("T3087: a surface without vortex elements is drawn by its strips, marked empty", async () => {
  const m = await scene();
  type Drawn = { surfaces: { panels: Quad[]; strips: Quad[]; noVortices?: string }[] };
  const g = vanilla() as Drawn;
  const plain = m.buildScene(g);
  assert.ok(plain?.surfaces.every((s) => !s.empty));
  const emptied = (which: readonly number[]): Drawn => ({
    ...g,
    surfaces: g.surfaces.map((s, i) => (which.includes(i) ? { ...s, panels: [], noVortices: "no load" } : s)),
  });
  // One surface (and its image), then all of them.
  for (const which of [
    [2, 3],
    [0, 1, 2, 3, 4],
  ]) {
    const s = m.buildScene(emptied(which));
    assert.ok(s);
    s.surfaces.forEach((x, i) => {
      const empty = which.includes(i);
      assert.strictEqual(x.empty, empty, String(i));
      const quads = empty ? g.surfaces[i].strips : g.surfaces[i].panels;
      assert.deepStrictEqual([x.triangles, x.grid], [m.quadTriangles(quads), m.quadEdges(quads)]);
      assert.ok(x.triangles.length > 0);
      assert.strictEqual(x.panels, empty ? 0 : g.surfaces[i].panels.length);
    });
  }
  // Without strips either there is nothing to draw.
  const none = m.buildScene({ ...g, surfaces: [{ ...g.surfaces[0], panels: [], strips: [], noVortices: "x" }] });
  assert.deepStrictEqual([none?.surfaces[0].triangles, none?.surfaces[0].grid], [[], []]);
});
