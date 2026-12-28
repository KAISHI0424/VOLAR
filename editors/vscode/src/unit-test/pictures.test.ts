// T3457: the guide's pictures (docs/pictures, scripts/pictures.mjs): each one
// that the README shows is there, and one that the script draws still shows the
// texts that the panel draws from the same numbers today.

import * as assert from "node:assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const script = async () =>
  (await import(pathToFileURL(path.join(ROOT, "scripts", "pictures.mjs")).href)) as {
    FOLDER: string;
    PICTURES: Record<string, () => string>;
    textsOf: (svg: string) => string;
    textsIn: (png: Buffer) => string | null;
    withTexts: (png: Buffer, texts: string) => Buffer;
  };
const readme = () => fs.readFileSync(path.join(ROOT, "README.md"), "utf8");
const REDRAW = "draw it again: CHROME=/path/to/chrome node scripts/pictures.mjs";

test("the README shows every picture of docs/pictures, and no other", async () => {
  const { FOLDER, PICTURES } = await script();
  const shown = [...readme().matchAll(/!\[([^\]]+)\]\(([^)]+)\)/g)].map(([, words, link]) => ({ words, link }));
  const place = "https://raw.githubusercontent.com/KAISHI0424/VOLAR/main/docs/pictures/";
  for (const { words, link } of shown) {
    assert.ok(link.startsWith(place), link);
    assert.ok(words.length > 40, `${link}: "${words}" tells a reader without the picture too little`);
  }
  const names = shown.map(({ link }) => link.slice(place.length)).sort();
  assert.deepStrictEqual(names, fs.readdirSync(FOLDER).sort());
  for (const name of Object.keys(PICTURES)) {
    assert.ok(names.includes(`${name}.png`), name);
  }
});

test("a drawn picture shows the texts that the panel draws today", async () => {
  const { FOLDER, PICTURES, textsIn, textsOf } = await script();
  for (const [name, svg] of Object.entries(PICTURES)) {
    const png = fs.readFileSync(path.join(FOLDER, `${name}.png`));
    assert.strictEqual(textsIn(png), textsOf(svg()), `${name}.png: ${REDRAW}`);
    // Two pixels to each of the drawing's own, all of it.
    const [, width, height] = /<svg [^>]*?width="(\d+)" height="(\d+)"/.exec(svg()) ?? [];
    assert.deepStrictEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [2 * Number(width), 2 * Number(height)], name);
  }
});

test("the stall curve's picture shows what the README says of it", async () => {
  const { PICTURES, textsOf } = await script();
  const texts = textsOf(PICTURES["stall-curve"]()).split("\n");
  for (const text of [
    "test.avl, case 1, with test.polars",
    "elevator holds Cm at 0",
    "largest CL 1.289 at 11 deg",
    "held: largest CL 1.222 at 10 deg",
    "a roll drives itself (Clp above 0)",
    "elevator (deg)",
  ]) {
    assert.ok(texts.includes(text), `${text}: ${texts.join(" | ")}`);
  }
  const words = readme().replace(/\s+/g, " ");
  assert.ok(words.includes("allow a CL of 1.289, and with the elevator holding the moment 1.222 is left"));
  assert.ok(words.includes("The blue curve ends at 17 degrees, past which no state was found"));
  const fine = path.resolve(ROOT, "../../tests/data/plots/test/stall-fine.json");
  const { points } = JSON.parse(fs.readFileSync(fine, "utf8")) as { points: { alpha: number; CL: number | null }[] };
  assert.deepStrictEqual(
    points.filter((p) => p.CL === null).map((p) => p.alpha),
    [18, 19, 20],
  );
});

test("the yaw damper's picture has the gains of the README's walk in its titles", async () => {
  const { PICTURES, textsOf } = await script();
  const titles = textsOf(PICTURES["yaw-damper"]())
    .split("\n")
    .filter((t) => t.startsWith("servo"));
  assert.deepStrictEqual(titles, ["servo (s) empty: Level 1 from -0.0444", "servo (s) 0.5: Level 1 from -0.0934"]);
  const words = readme().replace(/\s+/g, " ");
  assert.ok(words.includes("it changes from level 2 to level 1 at a gain of -0.0444."));
  assert.ok(words.includes("Level 1 takes a gain of -0.0934, twice as much."));
});

test("a picture keeps its texts, and one without them says so", async () => {
  const { textsIn, textsOf, withTexts } = await script();
  // One white pixel.
  const bare = Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAG7buVgAAAABJRU5ErkJggg==",
    "base64",
  );
  assert.strictEqual(textsIn(bare), null);
  const texts = 'a "b" < c\n0.5° & more';
  const kept = withTexts(bare, texts);
  assert.strictEqual(textsIn(kept), texts);
  // The rest of the file is as it was, its last chunk still the last.
  const added = kept.length - bare.length;
  assert.ok(kept.subarray(0, bare.length - 12).equals(bare.subarray(0, bare.length - 12)));
  assert.ok(kept.subarray(bare.length - 12 + added).equals(bare.subarray(bare.length - 12)));
  assert.throws(() => textsIn(Buffer.from("GIF89a..")), /^Error: not a PNG file$/);
  assert.strictEqual(
    textsOf('<text x="1">a &lt;b&gt; &amp;lt;</text><g/><text>c<tspan>d</tspan></text>'),
    "a <b> &lt;\ncd",
  );
});
