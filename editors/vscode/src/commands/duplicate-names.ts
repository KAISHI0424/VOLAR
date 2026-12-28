// T3510: which files "Duplicate Model" writes, and what it says of a name.
// Free of the vscode module, for the unit tests.

import * as path from "node:path";

import { COMPANIONS, companionPath, samePath } from "./autorun";

/** A copy to make, of whole paths. */
export interface Copy {
  readonly from: string;
  readonly to: string;
}

/**
 * The copies of the model `avl` under the name `typed` (`.avl` is added when
 * it is missing) in its folder, whose files are `names`: the model and those
 * of its run, mass and polars files that are there; or why there are none.
 */
export function duplicates(
  avl: string,
  typed: string,
  names: readonly string[],
  windows: boolean,
): readonly Copy[] | { readonly error: string } {
  const p = windows ? path.win32 : path.posix;
  const name = /\.avl$/i.test(typed.trim()) ? typed.trim() : `${typed.trim()}.avl`;
  if (/^\.avl$/i.test(name)) {
    return { error: "Type a name for the copy." };
  }
  const bad = /[/\\:*?"<>|]/.exec(name);
  if (bad !== null) {
    return { error: `A file name can't have a ${bad[0]}: the copy goes beside the model.` };
  }
  const has = (file: string) => names.find((n) => samePath(n, p.basename(file), windows));
  const to = p.join(p.dirname(avl), name);
  const taken = has(to);
  if (taken !== undefined) {
    return { error: `There is a ${taken} already.` };
  }
  const own = (file: string, ext: string) => p.basename(companionPath(file, ext));
  if (samePath(own(avl, "run"), own(to, "run"), windows)) {
    // AVL takes a name up to its first `.`: bd.avl and bd.new.avl read the same bd.run.
    return { error: `${name} would read ${own(to, "run")} as well: take another name before the first dot.` };
  }
  const beside = COMPANIONS.flatMap((ext) => {
    const from = has(companionPath(avl, ext));
    return from === undefined ? [] : [{ from: p.join(p.dirname(avl), from), to: companionPath(to, ext) }];
  });
  // A file of the copy's name that is there would be read with it, or written over.
  const there = COMPANIONS.map((ext) => has(companionPath(to, ext))).find((n) => n !== undefined);
  if (there !== undefined) {
    return { error: `There is a ${there} already, which ${name} would read.` };
  }
  return [{ from: avl, to }, ...beside];
}

/** The name that the box starts with: `NAME-2.avl`, or the next number that is free. */
export function proposedName(avl: string, names: readonly string[], windows: boolean): string {
  const file = (windows ? path.win32 : path.posix).basename(avl);
  const stem = file.split(".")[0].replace(/-\d+$/, "");
  for (let n = 2; ; n += 1) {
    const name = `${stem}-${n}.avl`;
    if (!("error" in duplicates(avl, name, names, windows))) {
      return name;
    }
  }
}
