// Draws the pictures of the guide (README.md) in docs/pictures/ (T3457):
//
//   CHROME=/path/to/chrome node scripts/pictures.mjs [NAME...]
//
// Each is a plot's own "Save plot" file (media/) of numbers the program gave
// (tests/data/plots/), turned into a PNG by a Chrome or Chromium without a
// window. The PNG keeps the texts drawn on it, so that a unit test
// (src/unit-test/pictures.test.ts) can tell a picture that no longer shows what
// the panel draws without one.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { crc32 } from "node:zlib";
import { rollAxis, stallAxes, stallCurve, stallFile } from "../media/stall.js";

const REPOSITORY = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
/** Where the pictures lie. */
export const FOLDER = join(REPOSITORY, "docs", "pictures");
const plotData = (name) => JSON.parse(readFileSync(join(REPOSITORY, "tests", "data", "plots", name), "utf8"));

/** The stall curve panel's plot with the elevator that holds the moment under it. */
function stallPicture() {
  const curve = stallCurve(plotData("test/stall-fine.json"), plotData("test/stall-held-fine.json"));
  const roll = "trim(elevator)";
  const axes = { ...stallAxes(curve), roll: rollAxis(curve, roll) };
  const heading = "test.avl, case 1, with test.polars";
  return stallFile(curve, { width: 900, height: 620 }, axes, { heading, notes: [], roll });
}

/** Each picture's name and what gives it as an SVG file. */
export const PICTURES = { "stall-curve": stallPicture };

const UNESCAPED = { "&lt;": "<", "&gt;": ">", "&quot;": '"', "&amp;": "&" };
/** The texts that the SVG file `svg` draws, in its order, one a line. */
export const textsOf = (svg) =>
  [...svg.matchAll(/<text\b[^>]*>([\s\S]*?)<\/text>/g)]
    .map(([, t]) => t.replace(/<[^>]*>/g, "").replace(/&(?:lt|gt|quot|amp);/g, (e) => UNESCAPED[e]))
    .join("\n");

const SIGNATURE = Buffer.from("\x89PNG\r\n\x1a\n", "latin1");
const KEY = Buffer.from("Texts\0\0\0\0\0", "latin1");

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

/** The file `png` with `texts` in an iTXt chunk before its end. */
export function withTexts(png, texts) {
  const body = Buffer.concat([Buffer.from("iTXt", "latin1"), KEY, Buffer.from(texts, "utf8")]);
  const [size, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
  size.writeUInt32BE(body.length - 4);
  sum.writeUInt32BE(crc32(body));
  const end = png.length - 12; // IEND is 12 bytes
  return Buffer.concat([png.subarray(0, end), size, body, sum, png.subarray(end)]);
}

/** The texts that withTexts gave the file `png`, or null. */
export function textsIn(png) {
  for (const { type, data } of chunks(png)) {
    if (type === "iTXt" && data.subarray(0, KEY.length).equals(KEY)) {
      return data.toString("utf8", KEY.length);
    }
  }
  return null;
}

/** `svg` drawn by the browser `chrome`, two pixels to each of its own. */
function drawn(svg, chrome) {
  const [, width, height] = /<svg [^>]*?width="([\d.]+)" height="([\d.]+)"/.exec(svg);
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

if (process.argv[1] !== undefined && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const names = process.argv.length > 2 ? process.argv.slice(2) : Object.keys(PICTURES);
  const unknown = names.filter((n) => !Object.hasOwn(PICTURES, n));
  const chrome = process.env.CHROME;
  if (chrome === undefined || unknown.length > 0) {
    console.error(`usage: CHROME=/path/to/chrome node scripts/pictures.mjs [${Object.keys(PICTURES).join(" ")}]`);
    process.exit(2);
  }
  for (const name of names) {
    const svg = PICTURES[name]();
    const file = join(FOLDER, `${name}.png`);
    writeFileSync(file, withTexts(drawn(svg.replace(/^<\?xml[^>]*>\s*/, ""), chrome), textsOf(svg)));
    console.log(file);
  }
}
