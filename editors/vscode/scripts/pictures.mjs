// Draws the pictures of the guide (README.md) in docs/pictures/ (T3457):
//
//   CHROME=/path/to/chrome node scripts/pictures.mjs [NAME...]
//   node scripts/pictures.mjs --check [NAME...]
//
// Each is a plot's own "Save plot" file (media/) of numbers the program gave
// (tests/data/plots/), turned into a PNG by a Chrome or Chromium without a
// window. The PNG keeps the texts and the lines drawn on it, so that a unit test
// (src/unit-test/pictures.test.ts) can tell a picture that no longer shows what
// the panel draws without one. So does --check (T3468), which names those
// pictures, draws nothing, and ends with 1 if there is one.
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { crc32 } from "node:zlib";
import { bodeData, bodeFile } from "../media/bode.js";
import { pictureFile } from "../media/plot-frame.js";
import { rootCases, sweepCurves } from "../media/roots.js";
import { rootsStyles, rootsSvg } from "../media/roots-view.js";
import { rollAxis, stallAxes, stallCurve, stallFile } from "../media/stall.js";
import { inputColumns, plotFile, plotLines, readResults } from "../media/sweep-results.js";
import { CURVES, headingNumbers, trefftzData } from "../media/trefftz.js";
import { trefftzFile } from "../media/trefftz-view.js";

const REPOSITORY = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
/** Where the pictures lie. */
export const FOLDER = join(REPOSITORY, "docs", "pictures");
/** The width and the height that an SVG file starts with. */
const SIZE = /<svg [^>]*?width="([\d.]+)" height="([\d.]+)"/;
const plotText = (name) => readFileSync(join(REPOSITORY, "tests", "data", "plots", name), "utf8");
const plotData = (name) => JSON.parse(plotText(name));

/** The stall curve panel's plot with the elevator that holds the moment under it. */
function stallPicture() {
  const curve = stallCurve(plotData("test/stall-fine.json"), plotData("test/stall-held-fine.json"));
  const roll = "trim(elevator)";
  const axes = { ...stallAxes(curve), roll: rollAxis(curve, roll) };
  const heading = "test.avl, case 1, with test.polars";
  return stallFile(curve, { width: 900, height: 620 }, axes, { heading, notes: [], roll });
}

/** SVG files side by side in one. */
function beside(files) {
  let [x, high] = [0, 0];
  const placed = files.map((file) => {
    const [, width, height] = SIZE.exec(file);
    const at = x;
    x += Number(width);
    high = Math.max(high, Number(height));
    return file.replace(/^<\?xml[^>]*>\s*/, "").replace("<svg ", `<svg x="${at}" `);
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${x}" height="${high}">\n${placed.join("")}</svg>\n`;
}

/** The root locus panel's plots of the walk "The gain a yaw damper needs", without a servo and with one. */
function yawDamperPicture() {
  const cases = rootCases(plotData("b737/roots.json"));
  // The part of the plane with the Dutch roll, as typed into the panel's boxes.
  const axes = { x: { min: -1.2, max: 0.2, step: 0.2 }, y: { min: 0, max: 2.5, step: 0.5 } };
  const plot = (name, servo) => {
    const result = plotData(`b737/${name}.json`);
    const size = { width: 470, height: 700 };
    const curves = sweepCurves(result);
    const gain = result.level_changes.find((c) => c.name === "dutch_roll" && c.to === "one").value;
    return pictureFile({
      svg: rootsSvg(cases, size, axes, { curves }).svg,
      size,
      heading: `servo (s) ${servo}: Level 1 from ${gain.toPrecision(3)}`,
      texts: [],
      styles: rootsStyles,
    });
  };
  return beside([plot("damper", "empty"), plot("damper-servo", "0.5")]);
}

/** The Trefftz plane panel's plot over y with every curve (T3467). */
function trefftzPicture() {
  const { geometry, case: run } = plotData("vanilla/case-1.json");
  const curves = CURVES.map((c) => c.key);
  const size = { width: 900, height: 560 };
  const heading = "vanilla.avl, case 1";
  return trefftzFile(trefftzData(geometry, run), "y", curves, size, { notes: [] }, heading, headingNumbers(run));
}

/** The frequency response panel's plots of the elevator (T3467). */
function bodePicture() {
  const data = bodeData(plotData("bd/bode-elevator.json"));
  const heading = "bd.avl, case 1";
  return bodeFile(data, ["u", "q"], { width: 900, height: 620 }, { heading, notes: [] });
}

/** The sweep results' plot of "Trimmed drag polars" of docs/cli-recipes.md (T3467). */
function sweepPicture() {
  const table = readResults(plotText("supra/flap-polars.csv"));
  const columns = inputColumns(table.header, { sweep: { parameters: [{ path: "flap" }, { path: "CL" }] } });
  const [x, y] = ["target(CL)", "e"];
  const lines = plotLines(table, columns, table.header.indexOf(x), table.header.indexOf(y));
  return plotFile(lines, x, y, `flap-polars.csv: ${y} against ${x}`);
}

/** Each picture's name and what gives it as an SVG file. */
export const PICTURES = {
  "flap-polars": sweepPicture,
  "frequency-response": bodePicture,
  "stall-curve": stallPicture,
  "trefftz-plane": trefftzPicture,
  "yaw-damper": yawDamperPicture,
};

const UNESCAPED = { "&lt;": "<", "&gt;": ">", "&quot;": '"', "&amp;": "&" };
/** The texts that the SVG file `svg` draws, in its order, one a line. */
export const textsOf = (svg) =>
  [...svg.matchAll(/<text\b[^>]*>([\s\S]*?)<\/text>/g)]
    .map(([, t]) => t.replace(/<[^>]*>/g, "").replace(/&(?:lt|gt|quot|amp);/g, (e) => UNESCAPED[e]))
    .join("\n");

const NUMBER = /-?\d+(?:\.\d+)?(?:e[-+]?\d+)?/g;
/** The lines, dots and boxes that the SVG file `svg` draws, one a line, in tenths of a pixel (T3475), after its rules of style (T2870). */
export const linesOf = (svg) =>
  [...svg.matchAll(/(?<=<style>[^<]*)[^\n<>]+(?=[^<]*<\/style>)|<(?:path|circle|line|rect|g|svg)\b[^>]*>/g)]
    .map(([tag]) => tag.replace(/\s+/g, " ").replace(NUMBER, (n) => String(Math.round(10 * Number(n)) / 10 + 0)))
    .join("\n");
/** Whether two lines of linesOf are the same but for a rounding: every number within two tenths. */
function sameLine(a, b) {
  const [x, y] = [a, b].map((s) => (s.match(NUMBER) ?? []).map(Number));
  return a.replace(NUMBER, "0") === b.replace(NUMBER, "0") && x.every((v, k) => Math.abs(v - y[k]) < 0.25);
}

const SIGNATURE = Buffer.from("\x89PNG\r\n\x1a\n", "latin1");
/** How the chunk with the keyword `name` begins. */
const keyOf = (name) => Buffer.from(`${name}\0\0\0\0\0`, "latin1");

/** A PNG's chunks: each one's type and data. */
function* chunks(png) {
  if (!png.subarray(0, 8).equals(SIGNATURE)) {
    throw new Error("not a PNG file");
  }
  for (let at = 8; at < png.length; at += 12 + png.readUInt32BE(at)) {
    const data = png.subarray(at + 8, at + 8 + png.readUInt32BE(at));
    yield { type: png.toString("latin1", at + 4, at + 8), data };
  }
}

/** The file `png` with `texts` in an iTXt chunk `name` before its end. */
export function withTexts(png, texts, name = "Texts") {
  const body = Buffer.concat([Buffer.from("iTXt", "latin1"), keyOf(name), Buffer.from(texts, "utf8")]);
  const [size, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
  size.writeUInt32BE(body.length - 4);
  sum.writeUInt32BE(crc32(body));
  const end = png.length - 12; // IEND is 12 bytes
  return Buffer.concat([png.subarray(0, end), size, body, sum, png.subarray(end)]);
}

/** The texts that withTexts gave the file `png` in its chunk `name`, or null. */
export function textsIn(png, name = "Texts") {
  const key = keyOf(name);
  for (const { type, data } of chunks(png)) {
    if (type === "iTXt" && data.subarray(0, key.length).equals(key)) {
      return data.toString("utf8", key.length);
    }
  }
  return null;
}

/** What makes the picture `name` one to draw again, or null (T3468). */
export function outOfDate(name) {
  const file = join(FOLDER, `${name}.png`);
  if (!existsSync(file)) {
    return "there is no such file";
  }
  const png = readFileSync(file);
  const [kept, lines] = [textsIn(png), textsIn(png, "Lines")];
  if (kept === null || lines === null) {
    return "it keeps no texts";
  }
  const svg = PICTURES[name]();
  const [before, now] = [kept, textsOf(svg)].map((texts) => texts.split("\n"));
  const at = now.findIndex((text, k) => text !== before[k]);
  if (at === -1 && before.length === now.length) {
    const [old, drawn] = [lines, linesOf(svg)].map((l) => l.split("\n"));
    const same = old.length === drawn.length && drawn.every((line, k) => sameLine(line, old[k]));
    return same ? null : "its texts are the plot's, but a line, a dot or its style is another";
  }
  const k = at === -1 ? now.length : at;
  const said = (texts) => (k < texts.length ? `"${texts[k]}"` : "nothing more");
  return `it shows ${said(before)} where the plot now has ${said(now)}`;
}

/** `svg` drawn by the browser `chrome`, two pixels to each of its own. */
function drawn(svg, chrome) {
  const [, width, height] = SIZE.exec(svg);
  const folder = mkdtempSync(join(tmpdir(), "volar-pictures-"));
  try {
    const [page, png] = [join(folder, "page.html"), join(folder, "picture.png")];
    writeFileSync(page, `<!DOCTYPE html><meta charset="utf-8"><style>*{margin:0}svg{display:block}</style>${svg}`);
    execFileSync(chrome, [
      "--headless",
      "--no-sandbox",
      "--hide-scrollbars",
      "--force-device-scale-factor=2",
      `--window-size=${Math.ceil(Number(width))},${Math.ceil(Number(height))}`,
      `--screenshot=${png}`,
      page,
    ]);
    return readFileSync(png);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

// The module's own path has no links in it (macOS's folder for temporary files is one).
if (process.argv[1] !== undefined && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  const check = process.argv[2] === "--check";
  const named = process.argv.slice(check ? 3 : 2);
  const names = named.length > 0 ? named : Object.keys(PICTURES);
  const unknown = names.filter((n) => !Object.hasOwn(PICTURES, n));
  const chrome = process.env.CHROME;
  if ((chrome === undefined && !check) || unknown.length > 0) {
    const all = `[${Object.keys(PICTURES).join(" ")}]`;
    console.error(`usage: CHROME=/path/to/chrome node scripts/pictures.mjs ${all}`);
    console.error(`       node scripts/pictures.mjs --check ${all}`);
    process.exit(2);
  }
  if (check) {
    const old = names.map((name) => ({ name, why: outOfDate(name) })).filter(({ why }) => why !== null);
    for (const { name, why } of old) {
      console.log(`${name}: ${why}`);
    }
    process.exit(old.length > 0 ? 1 : 0);
  }
  for (const name of names) {
    const svg = PICTURES[name]();
    const file = join(FOLDER, `${name}.png`);
    const png = withTexts(drawn(svg.replace(/^<\?xml[^>]*>\s*/, ""), chrome), textsOf(svg));
    writeFileSync(file, withTexts(png, linesOf(svg), "Lines"));
    console.log(file);
  }
}
