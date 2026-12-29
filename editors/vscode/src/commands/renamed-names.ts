// T3507: the names of renamed airfoil, body and polar files in the models and
// polars files that read them, as `volar/renamedNames` answers
// (docs/vscode-model.md). Free of `vscode`, for the unit tests.

import * as path from "node:path";

import type { RenamedName } from "../tree/sweeps";

/** A name that stays: its new one, `now`, would be read as another on that `line` (from 0). */
export interface KeptName {
  readonly line: number;
  readonly name: string;
  readonly now: string;
}

/** The answer: the names to change, and those that can't be. */
export interface RenamedNames {
  readonly edits: readonly RenamedName[];
  readonly kept: readonly KeptName[];
}

/**
 * Whether the renames `files` may change a name in the file `file` of `text`:
 * it goes to another folder itself, or it has the name of one of them. The
 * server is asked about no other.
 */
export function mayName(
  file: string,
  text: string,
  files: readonly { readonly from: string; readonly to: string }[],
): boolean {
  const words = text.toLowerCase();
  return files.some(
    ({ from, to }) =>
      (file === from && path.dirname(from) !== path.dirname(to)) ||
      file.startsWith(from + path.sep) ||
      words.includes(path.basename(from).toLowerCase()),
  );
}

/** What the message says of the name that stays in the file called `file`. */
export const keptLine = (file: string, { line, name, now }: KeptName): string =>
  `${file}, line ${line + 1}, still names ${name}: "${now}" would be read as another name there.`;

/** T3515: what is said of the `names` in `text`, the file called `file`, of files that are deleted; comments name none. */
export function namedLines(file: string, text: string, names: RenamedNames): { line: number; said: string }[] {
  const lines = text.split(/\r?\n/);
  const found = [
    ...names.edits.map(({ line, from, to }) => ({ line, name: lines[line].slice(from, to) })),
    ...names.kept,
  ];
  return found
    .filter(({ line }) => !/^\s*#/.test(lines[line]))
    .sort((a, b) => a.line - b.line)
    .map(({ line, name }) => ({ line, said: `${file}, line ${line + 1}, still names ${name}, which is deleted.` }));
}

/** The message of the lines `kept`, the first three of them. */
export function keptText(kept: readonly string[]): string {
  const more = kept.length - 3;
  return `VOLAR: ${kept.slice(0, 3).join(" ")}${more > 0 ? ` And ${more} more.` : ""}`;
}

/** T3516: `text` with those of `edits` that are in its first line. */
export function titled(text: string, edits: readonly RenamedName[]): string {
  const first = edits.filter(({ line }) => line === 0).sort((a, b) => b.from - a.from);
  return first.reduce((t, { from, to, text: name }) => t.slice(0, from) + name + t.slice(to), text);
}
