// T2857: reads the PNG files the 3D view writes (8 bits a channel, with or
// without alpha, not interlaced), for the tests to look at their pixels.
import * as assert from "assert";
import * as zlib from "zlib";
import type { ShownPlot } from "../panels/save-plot";

export interface Picture {
  readonly width: number;
  readonly height: number;
  /** Red, green, blue and alpha of each pixel, row by row. */
  readonly pixels: Buffer;
}

export function png(file: Buffer): Picture {
  assert.strictEqual(file.subarray(0, 8).toString("hex"), "89504e470d0a1a0a");
  const data: Buffer[] = [];
  let [width, height, channels] = [0, 0, 0];
  for (let at = 8; at < file.length; ) {
    const length = file.readUInt32BE(at);
    const kind = file.toString("latin1", at + 4, at + 8);
    const body = file.subarray(at + 8, at + 8 + length);
    if (kind === "IHDR") {
      [width, height] = [body.readUInt32BE(0), body.readUInt32BE(4)];
      const [depth, colour, , , interlace] = body.subarray(8);
      assert.ok(depth === 8 && (colour === 2 || colour === 6) && interlace === 0, `${depth} ${colour} ${interlace}`);
      channels = colour === 6 ? 4 : 3;
    } else if (kind === "IDAT") {
      data.push(body);
    }
    at += 12 + length;
  }
  const raw = zlib.inflateSync(Buffer.concat(data));
  const row = width * channels;
  assert.strictEqual(raw.length, height * (row + 1));
  const pixels = Buffer.alloc(width * height * 4, 255);
  let above = Buffer.alloc(row);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (row + 1)];
    const line = Buffer.from(raw.subarray(y * (row + 1) + 1, (y + 1) * (row + 1)));
    for (let x = 0; x < row; x++) {
      const left = x < channels ? 0 : line[x - channels];
      const corner = x < channels ? 0 : above[x - channels];
      line[x] += [0, left, above[x], (left + above[x]) >> 1, paeth(left, above[x], corner)][filter];
    }
    for (let x = 0; x < width; x++) {
      line.copy(pixels, 4 * (y * width + x), x * channels, (x + 1) * channels);
    }
    above = line;
  }
  return { width, height, pixels };
}

/** The PNG format's Paeth predictor: of `a` (left), `b` (above) and `c` (above left) the nearest to a + b - c. */
function paeth(a: number, b: number, c: number): number {
  const [pa, pb, pc] = [Math.abs(b - c), Math.abs(a - c), Math.abs(a + b - 2 * c)];
  return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
}

/** T2883: checks that the PNG file `file` is the picture of the SVG file's text `svg`: twice its size, its background and its lines. */
/**
 * T2884: Copy picture gave the clipboard a PNG of the size of `file`, the
 * one Save plot writes. VS Code takes it only while its window has the
 * focus, which a test's window needn't have: the page then says so.
 */
export function assertCopied(copied: { width: number; height: number; error: string | null }, file: Buffer): void {
  const { width, height } = png(file);
  assert.deepStrictEqual([copied.width, copied.height], [width, height]);
  assert.ok(copied.error === null || /not focused/.test(copied.error), String(copied.error));
}

/**
 * T2870: how many pixels of the saved picture `file` are drawn otherwise than
 * the plot on show (its page's picture of it), which has its place
 * under the heading: by more than 8 of 255 in a colour, for the edge of a line
 * at another height of the picture can be rounded by one. T3577: the page has
 * to be what it was after it was narrow and wide again.
 */
export function unlike(file: Buffer, shown: ShownPlot): number {
  assert.strictEqual(shown.sized, "");
  const [saved, page] = [file, shown.png].map(png);
  assert.ok(page.width <= saved.width && page.height < saved.height, `${page.width} x ${page.height}`);
  const top = saved.height - page.height;
  let pixels = 0;
  for (let y = 0; y < page.height; y++) {
    const [a, b] = [4 * saved.width * (top + y), 4 * page.width * y];
    for (let x = 0; x < 4 * page.width; x += 4) {
      const apart = Math.max(...[0, 1, 2, 3].map((c) => Math.abs(saved.pixels[a + x + c] - page.pixels[b + x + c])));
      pixels += apart > 8 ? 1 : 0;
    }
  }
  return pixels;
}

export function assertPictureOf(file: Buffer, svg: string): void {
  const size = /<svg xmlns="[^"]*" width="(\d+)" height="(\d+)"/.exec(svg);
  assert.ok(size, svg.slice(0, 300));
  const { width, height, pixels } = png(file);
  assert.deepStrictEqual([width, height], [2 * Number(size[1]), 2 * Number(size[2])]);
  const counts = new Map<number, number>();
  for (let i = 0; i < pixels.length; i += 4) {
    const colour = pixels.readUInt32BE(i);
    counts.set(colour, (counts.get(colour) ?? 0) + 1);
  }
  const corner = pixels.readUInt32BE(0);
  assert.strictEqual(corner & 0xff, 0xff, "an opaque background");
  const drawn = 1 - (counts.get(corner) ?? 0) / (width * height);
  assert.ok(drawn > 0.002 && drawn < 0.5, `${drawn} of the picture is drawn`);
  assert.ok(counts.size > 20, `${counts.size} colours`);
}
