// T3457: the guide's pictures (docs/pictures, scripts/pictures.mjs): each one
// that the README shows is there, and one that the script draws still shows the
// texts that the panel draws from the same numbers today.

import * as assert from "node:assert";
import { spawnSync } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const script = async () =>
  (await import(pathToFileURL(path.join(ROOT, "scripts", "pictures.mjs")).href)) as {
    FOLDER: string;
    PICTURES: Record<string, () => string>;
    VIEWS_OF: Record<string, () => string>;
    outOfDate: (name: string) => string | null;
    linesOf: (svg: string) => string;
    textsOf: (svg: string) => string;
    textsIn: (png: Buffer, name?: string) => string | null;
    withTexts: (png: Buffer, texts: string, name?: string) => Buffer;
  };
const readme = () => fs.readFileSync(path.join(ROOT, "README.md"), "utf8");
const REDRAW =
  "`node scripts/pictures.mjs --check` lists such pictures; draw it again: CHROME=/path/to/chrome node scripts/pictures.mjs";

test("the README shows every picture of docs/pictures, and no other", async () => {
  const { FOLDER, PICTURES, VIEWS_OF } = await script();
  const shown = [...readme().matchAll(/!\[([^\]]+)\]\(([^)]+)\)/g)].map(([, words, link]) => ({ words, link }));
  const place = "https://raw.githubusercontent.com/KAISHI0424/VOLAR/main/docs/pictures/";
  for (const { words, link } of shown) {
    assert.ok(link.startsWith(place), link);
    assert.ok(words.length > 40, `${link}: "${words}" tells a reader without the picture too little`);
  }
  const names = shown.map(({ link }) => link.slice(place.length)).sort();
  assert.deepStrictEqual(names, fs.readdirSync(FOLDER).sort());
  for (const name of [...Object.keys(PICTURES), ...Object.keys(VIEWS_OF)]) {
    assert.ok(names.includes(`${name}.png`), name);
  }
});

test("a drawn picture shows the texts and lines that the panel draws today", async () => {
  const { FOLDER, PICTURES, linesOf, outOfDate, textsIn, textsOf } = await script();
  for (const [name, svg] of Object.entries(PICTURES)) {
    const png = fs.readFileSync(path.join(FOLDER, `${name}.png`));
    assert.strictEqual(textsIn(png), textsOf(svg()), `${name}.png: ${REDRAW}`);
    // T3475: the lines, but for a rounding.
    assert.strictEqual(outOfDate(name), null, `${name}.png: ${REDRAW}`);
    const kept = textsIn(png, "Lines")?.split("\n") ?? [];
    assert.ok(kept.length === linesOf(svg()).split("\n").length && kept.some((l) => l.startsWith("<path")), name);
    // T2870: and the style of them all.
    assert.ok(kept.includes(".name { font-size: 12px; }"), name);
    // Two pixels to each of the drawing's own, all of it.
    const [, width, height] = /<svg [^>]*?width="(\d+)" height="(\d+)"/.exec(svg()) ?? [];
    assert.deepStrictEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [2 * Number(width), 2 * Number(height)], name);
  }
});

test("T2890: the 3D view's picture is of today's model, colours and camera", async () => {
  const { FOLDER, VIEWS_OF, linesOf, outOfDate, textsIn } = await script();
  assert.deepStrictEqual(Object.keys(VIEWS_OF), ["3d-view"]);
  assert.strictEqual(outOfDate("3d-view"), null, `3d-view.png: ${REDRAW} (after npm run compile)`);
  const png = fs.readFileSync(path.join(FOLDER, "3d-view.png"));
  assert.deepStrictEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [2400, 1120]);
  const texts = textsIn(png)?.split("\n") ?? [];
  assert.deepStrictEqual(texts.slice(0, 2), ["3 surfaces, 5 with images, 484 panels, 1 bodies", "Strip cl"]);
  // Every panel in its own colour: of the wing's strips no two in a row have the same.
  const panels = linesOf(VIEWS_OF["3d-view"]())
    .split("\n")
    .filter((l) => l.startsWith("<path"));
  assert.strictEqual(panels.length, 484);
  assert.ok(new Set(panels.map((l) => /fill="([^"]+)"/.exec(l)?.[1])).size > 20);
});

test("T3468: --check lists the pictures that are out of date, and writes nothing", async () => {
  const { PICTURES, textsIn, withTexts } = await script();
  const top = fs.mkdtempSync(path.join(os.tmpdir(), "volar-pictures-check-"));
  try {
    // The script, the panels' code, the numbers and the pictures as they lie in the repository.
    const repository = path.resolve(ROOT, "../..");
    for (const part of [
      "editors/vscode/scripts/pictures.mjs",
      "editors/vscode/media",
      "tests/data/plots",
      "docs/pictures",
    ]) {
      fs.cpSync(path.join(repository, part), path.join(top, part), { recursive: true });
    }
    fs.writeFileSync(path.join(top, "editors/vscode/package.json"), '{ "type": "module" }');
    const pictures = path.join(top, "docs/pictures");
    const kept = () => fs.readdirSync(pictures).map((f) => [f, fs.readFileSync(path.join(pictures, f), "base64")]);
    const check = (...names: string[]) => {
      const before = kept();
      const env = { ...process.env };
      delete env.CHROME;
      const file = path.join(top, "editors/vscode/scripts/pictures.mjs");
      const { status, stdout, stderr } = spawnSync(process.execPath, [file, "--check", ...names], {
        env,
        encoding: "utf8",
      });
      assert.deepStrictEqual(kept(), before);
      return { status, out: stdout.trimEnd().split("\n"), err: stderr };
    };
    /** `run` with the file `part` changed by `to`, and changed back after it. */
    const changed = (part: string, to: (bytes: Buffer) => Buffer | null, run: () => void) => {
      const file = path.join(top, part);
      const before = fs.readFileSync(file);
      const after = to(before);
      assert.ok(after === null || !after.equals(before), part);
      fs.rmSync(file);
      if (after !== null) {
        fs.writeFileSync(file, after);
      }
      run();
      fs.writeFileSync(file, before);
    };
    const words = (from: string, to: string) => (bytes: Buffer) =>
      Buffer.from(bytes.toString("utf8").replace(from, to));
    const fine = { status: 0, out: [""], err: "" };
    assert.deepStrictEqual(check(), fine);
    // Started through a link, as from macOS's temporary folder, it still runs.
    const link = `${top}-link`;
    fs.symlinkSync(top, link, "junction");
    try {
      const file = path.join(link, "editors/vscode/scripts/pictures.mjs");
      const linked = spawnSync(process.execPath, [file, "--check", "no-such"], { encoding: "utf8" });
      assert.strictEqual(linked.status, 2, linked.stderr);
    } finally {
      fs.unlinkSync(link);
    }

    // A label of the panel.
    const label = 'it shows "largest CL 1.294 at 12 deg" where the plot now has "most CL 1.294 at 12 deg"';
    changed("editors/vscode/media/stall.js", words("`largest CL ", "`most CL "), () => {
      assert.deepStrictEqual(check(), { status: 1, out: [`stall-curve: ${label}`], err: "" });
      assert.deepStrictEqual(check("yaw-damper"), fine);
      assert.strictEqual(check("yaw-damper", "stall-curve").status, 1);
    });
    // T2890: the 3D view: the camera, the colours and the model.
    const line3d = "3d-view: its texts are the plot's, but a line, a dot or its style is another";
    changed(
      "editors/vscode/media/geometry-scene.js",
      words("iso: { azimuth: Math.PI / 4", "iso: { azimuth: Math.PI / 3"),
      () => assert.deepStrictEqual(check(), { status: 1, out: [line3d], err: "" }),
    );
    changed("editors/vscode/media/geometry-scene.js", words("export const FIT = 0.9", "export const FIT = 0.8"), () => {
      assert.deepStrictEqual(check("3d-view"), { status: 1, out: [line3d], err: "" });
    });
    // A number of the program.
    const gain = (bytes: Buffer) => {
      const r = JSON.parse(bytes.toString("utf8")) as { level_changes: { name: string; to: string; value: number }[] };
      for (const c of r.level_changes.filter((c) => c.name === "dutch_roll" && c.to === "one")) {
        c.value = -0.05;
      }
      return Buffer.from(JSON.stringify(r));
    };
    changed("tests/data/plots/b737/damper-servo.json", gain, () => {
      const [from, to] = ["-0.0934", "-0.0500"].map((g) => `"servo (s) 0.5: Level 1 from ${g}"`);
      const line = `yaw-damper: it shows ${from} where the plot now has ${to}`;
      assert.deepStrictEqual(check(), { status: 1, out: [line], err: "" });
    });
    // T3475: one point of a curve moved by a pixel, and by a rounding error. Its texts stay.
    const moved = (by: number) => (bytes: Buffer) => {
      const r = JSON.parse(bytes.toString("utf8")) as { points: { alpha: number; CL: number }[] };
      r.points[4].CL += by;
      return Buffer.from(JSON.stringify(r));
    };
    const fineJson = "tests/data/plots/test/stall-fine.json";
    const [, high] = /<svg [^>]*? height="(\d+)"/.exec(PICTURES["stall-curve"]()) ?? [];
    // A pixel: a CL of 1.4 takes half of the plot's height.
    const pixel = 2.8 / Number(high);
    changed(fineJson, moved(pixel), () => {
      const line = "stall-curve: its texts are the plot's, but a line, a dot or its style is another";
      assert.deepStrictEqual(check(), { status: 1, out: [line], err: "" });
    });
    changed(fineJson, moved(1e-9), () => {
      assert.deepStrictEqual(check(), fine);
    });
    // A text more or less at the end.
    const png = "docs/pictures/stall-curve.png";
    const texts = (textsIn(fs.readFileSync(path.join(top, png))) ?? "").split("\n");
    const bare = (bytes: Buffer) => {
      const at = bytes.indexOf("iTXt", 0, "latin1") - 4;
      return Buffer.concat([bytes.subarray(0, at), bytes.subarray(at + 12 + bytes.readUInt32BE(at))]);
    };
    const last = texts.at(-1);
    for (const [kept, line] of [
      [[...texts, "more"], 'it shows "more" where the plot now has nothing more'],
      [texts.slice(0, -1), `it shows nothing more where the plot now has "${last}"`],
    ] as const) {
      const other = (bytes: Buffer) => withTexts(bare(bytes), kept.join("\n"));
      changed(png, other, () => {
        assert.deepStrictEqual(check(), { status: 1, out: [`stall-curve: ${line}`], err: "" });
      });
    }
    // A picture that keeps no texts, and none at all.
    changed(png, bare, () => {
      assert.deepStrictEqual(check().out, ["stall-curve: it keeps no texts"]);
    });
    const none = () => null;
    changed(png, none, () => {
      assert.deepStrictEqual(check(), { status: 1, out: ["stall-curve: there is no such file"], err: "" });
    });
    assert.deepStrictEqual(check(), fine);

    const { status, out, err } = check("stall-curve", "other");
    assert.deepStrictEqual([status, out], [2, [""]]);
    assert.ok(err.includes(`node scripts/pictures.mjs --check [3d-view ${Object.keys(PICTURES).join(" ")}]`), err);
  } finally {
    fs.rmSync(top, { recursive: true, force: true });
  }
});

test("the stall curve's picture shows what the README says of it", async () => {
  const { PICTURES, textsOf } = await script();
  const texts = textsOf(PICTURES["stall-curve"]()).split("\n");
  for (const text of [
    "test.avl, case 1, with test.polars",
    "elevator holds Cm at 0",
    "largest CL 1.294 at 12 deg",
    "held: largest CL 1.221 at 11 deg",
    "a roll drives itself (Clp above 0)",
    "elevator (deg)",
  ]) {
    assert.ok(texts.includes(text), `${text}: ${texts.join(" | ")}`);
  }
  const words = readme().replace(/\s+/g, " ");
  assert.ok(words.includes("allow a CL of 1.294, and with the elevator holding the moment 1.221 is left"));
  const fine = path.resolve(ROOT, "../../tests/data/plots/test/stall-fine.json");
  const { points } = JSON.parse(fs.readFileSync(fine, "utf8")) as { points: { alpha: number; CL: number | null }[] };
  assert.deepStrictEqual(
    points.filter((p) => p.CL === null).map((p) => p.alpha),
    [],
  );
});

test("T3467: the Trefftz plane, frequency response and sweep pictures show what the README says of them", async () => {
  const { PICTURES, textsOf } = await script();
  const words = readme().replace(/\s+/g, " ");
  const texts = (name: string, ...some: string[]) => {
    const all = textsOf(PICTURES[name]()).split("\n");
    for (const text of some) {
      assert.ok(all.includes(text), `${name}, ${text}: ${all.join(" | ")}`);
    }
  };
  const says = (text: string) => assert.ok(words.includes(text), text);
  const data = (name: string) => fs.readFileSync(path.resolve(ROOT, "../../tests/data/plots", name), "utf8");

  texts("trefftz-plane", "vanilla.avl, case 1", "alpha = 8.2536", "CL = 1.1665", "cl, c cl / Cref", "ai (rad)");
  texts("trefftz-plane", "cl", "cl normal", "c cl / Cref", "ai");
  // The right half of the wing: cl near 1.3 to three fifths of the half span, less outside.
  type Surface = { strips: { Yle: number; cl: number }[] };
  const { case: run } = JSON.parse(data("vanilla/case-1.json")) as { case: { surfaces: Surface[] } };
  const half = run.surfaces[0].strips.map(({ Yle, cl }) => ({ y: Math.abs(Yle) / 5, cl }));
  for (const { y, cl } of half) {
    assert.ok(y < 0.6 ? Math.abs(cl - 1.3) < 0.05 : cl < 1.3, `${y}: ${cl}`);
  }
  says("The wing's cl stays near 1.3 out to three fifths of the half span and falls toward the tip");

  texts("frequency-response", "bd.avl, case 1", "gain", "gain (dB)", "phase (degrees)", "frequency (rad/s)", "u", "q");
  const { series } = JSON.parse(data("bd/bode-elevator.json")) as { series: Record<string, number[]> };
  const of = (name: string, frequency: number) =>
    series[name][series.frequency.findIndex((f) => Math.abs(f / frequency - 1) < 0.05)];
  for (const name of ["u", "q_deg"]) {
    const gain = series[`${name}_gain`];
    const most = series.frequency[gain.indexOf(Math.max(...gain))];
    assert.ok(most >= 1 && most <= 1.3, `${name}: ${most}`);
    const fall = of(`${name}_phase`, 0.4) - of(`${name}_phase`, 2.5);
    assert.ok(fall > 136 && fall < 182, `${name}: ${fall}`);
  }
  assert.ok(of("u_gain", 10) < 0.01 * of("u_gain", 0.1) && of("q_deg_gain", 10) > 0.6 * of("q_deg_gain", 2.5));
  says("answer most near 1.1 rad/s, the phugoid's own frequency, where their phases fall by 140 to 180 degrees");
  says("the pitch rate does up to about 10 rad/s");

  const lines = ["flap -3", "flap 0", "flap 3", "flap 6"].map((l) => `● ${l}`);
  texts("flap-polars", "flap-polars.csv: e against target(CL)", ...lines);
  const rows = data("supra/flap-polars.csv")
    .trimEnd()
    .split("\n")
    .map((l) => l.split(","));
  const e = (flap: string, cl: string) => Number(rows.find((r) => r[0] === flap && r[1] === cl)?.[5]);
  assert.strictEqual(e("6", "0.2").toFixed(3), "0.711");
  assert.ok(e("0", "0.2") > 0.94 && e("0", "1") - e("6", "1") < 0.005);
  says("(0.711 at a CL of 0.2 with 6 degrees) and costs next to nothing at a CL of 1");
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
