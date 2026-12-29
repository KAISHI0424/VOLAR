// T2866, T2832: the names of the files the panels save: the frames of a mode's
// animation and a sweep's plot; T1820: and the next free name of a file.

/** How many of an animation's frames make a second (1 / FRAME_TIME of media/animation.js). */
export const FRAMES_A_SECOND = 20;

/** The name offered for the first frame of mode `mode` (from 0) of run case `n` of the model file `model`. */
export function firstFrameName(model: string, n: number, mode: number): string {
  return `${model.replace(/\.avl$/i, "")}-case-${n}-mode-${mode + 1}-001.png`;
}

/**
 * The names of `count` frames, the first at `first` (a name ending in
 * `-001.png`, or any: the numbers are added to it), three digits each.
 */
export function frameNames(first: string, count: number): string[] {
  const stem = first.replace(/\.png$/i, "").replace(/-001$/, "");
  return Array.from({ length: count }, (_, k) => `${stem}-${String(k + 1).padStart(3, "0")}.png`);
}

/** T2871: the name of the file that plays the frames whose first is at `first`. */
export function animationName(first: string): string {
  return `${first.replace(/\.png$/i, "").replace(/-001$/, "")}-animated.png`;
}

/** T2832: the name offered for a plot of `column` of the CSV file named `csv`: letters, digits, `.`, `_` and `-` only. */
export function plotFileName(csv: string, column: string): string {
  const safe = column.replace(/[^\w.-]+/g, "-").replace(/^-+|-+$/g, "");
  return `${csv.replace(/\.csv$/i, "")}-${safe === "" ? "plot" : safe}.svg`;
}

/** T3542: the name offered for the differences of the sweep CSV `csv` to `other` ("out.csv", "copy.csv" give "out-minus-copy.csv"). */
export function differencesFileName(csv: string, other: string): string {
  const [first, second] = [csv, other].map((name) => name.replace(/\.csv$/i, ""));
  return `${first}-minus-${second}.csv`;
}

/** T1820: `path` with `-k` before its extension ("bd-case-1.volar-solve.json" gives "bd-case-1-2.volar-solve.json"). */
export function numberedPath(path: string, k: number): string {
  return path.replace(/((\.volar-[a-z-]+)?\.[^./]*)?$/, (ext: string) => `-${k}${ext}`);
}
