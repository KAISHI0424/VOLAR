// T2384: the files whose changes on disk the language server hears of
// (`synchronize.fileEvents`): sweep files read the model, mass and run
// files they name, so their diagnostics and hints follow those files;
// T2391: and airfoil and body files (.dat), which .avl files read; T2994:
// and the side files of section polars; T3066: and the polar files that
// those name (tables and XFOIL's); T3233: and the sweep files themselves,
// whose marks follow the disk after Check All Models.

import * as fs from "fs";
import * as path from "path";

/** The glob of the watched files. */
export const WATCHED_FILES = "**/*.{avl,mass,run,dat,polars,csv,pol,txt,sweep.toml}";

/** T2385: the files a folder watcher outside the workspace looks at. */
export const FOLDER_FILES = "*.{avl,mass,run,dat,polars}";

/**
 * T3904: what the watchers outside the workspace look at: also the polar
 * tables that a section polar side file names.
 */
export const MARK_FILES = "*.{avl,mass,run,dat,polars,csv,pol,txt}";

/**
 * T3231: the folders, apart from the sweep file's own `dir`, of the model,
 * mass, run and polar side files that a `volar/sweep` answer names, sorted:
 * the files beside a model in another folder are read from there.
 */
export function namedFolders(answer: unknown, dir: string, paths: typeof path = path): string[] {
  const sweep = ((answer as { sweep?: unknown } | null)?.sweep ?? {}) as Record<string, unknown>;
  const polars = (sweep.polars as { file?: unknown } | null | undefined)?.file;
  const names = [sweep.model, sweep.mass, sweep.run, polars].filter((n) => typeof n === "string" && n !== "");
  const folders = names.map((n) => paths.dirname(paths.resolve(dir, n as string)));
  return [...new Set(folders)].filter((f) => f !== paths.resolve(dir)).sort();
}

/**
 * T3881: the paths of the files that decide the numbers of a sweep in the
 * folder `dir`: the model, the mass and run file it reads (a companion too)
 * and the polar side file that its `volar/sweep` answer names. The airfoils
 * and polar tables that those name are left out.
 */
export function readFiles(answer: unknown, dir: string, paths: typeof path = path): string[] {
  const { sweep, uses } = (answer ?? {}) as { sweep?: Record<string, unknown> | null; uses?: Record<string, unknown> };
  const polars = (sweep?.polars as { file?: unknown } | null | undefined)?.file;
  return [sweep?.model, uses?.mass ?? sweep?.mass, uses?.run ?? sweep?.run, polars]
    .filter((n) => typeof n === "string" && n !== "")
    .map((n) => paths.resolve(dir, n as string));
}

/** T3995: when `file` was last written and how large it is; null without such a file. */
export async function fileStamp(file: string): Promise<string | null> {
  try {
    const { mtimeMs, size } = await fs.promises.stat(file);
    return `${mtimeMs} ${size}`;
  } catch {
    return null;
  }
}

/**
 * T3995: tells of changes to a file that no watcher told of. A watcher takes a
 * moment to start, hears nothing of what was written before, and on a network
 * drive may hear nothing at all. `read` is the file's stamp just before it was
 * last read (undefined: not known, so the first look takes its place).
 */
export class UnreadFile {
  private last: string | null | undefined;

  constructor(private read: string | null | undefined) {}

  /** The file is read again; `stamp` is from just before. */
  reading(stamp: string | null | undefined): void {
    this.read = stamp;
  }

  /**
   * One look at the file, whose stamp is `now`: true when it is not as it was
   * read and has not changed since the look before. So a watcher that works
   * comes first, and a file still being written waits.
   */
  missed(now: string | null): boolean {
    this.read = this.read === undefined ? now : this.read;
    const missed = now !== this.read && now === this.last;
    this.last = now;
    if (missed) {
      this.read = now;
    }
    return missed;
  }
}

/**
 * T2385: how many open sweep documents each folder outside the workspace
 * has, so one watcher per folder lives while any of them is open.
 */
export class FolderWatches {
  private readonly counts = new Map<string, number>();

  /** A sweep document opened in `folder`: true when it is the first one. */
  open(folder: string): boolean {
    const n = this.counts.get(folder) ?? 0;
    this.counts.set(folder, n + 1);
    return n === 0;
  }

  /** One closed: true when it was the last, so its watcher goes. */
  close(folder: string): boolean {
    const n = this.counts.get(folder);
    if (n === undefined) {
      return false;
    }
    if (n <= 1) {
      this.counts.delete(folder);
      return true;
    }
    this.counts.set(folder, n - 1);
    return false;
  }

  /**
   * T3232: one document's folders are now `now` (none: it is closed) instead
   * of `before`: the folders whose watcher starts, and those whose watcher goes.
   */
  change(before: string[], now: string[]): { start: string[]; end: string[] } {
    return {
      start: now.filter((f) => !before.includes(f)).filter((f) => this.open(f)),
      end: before.filter((f) => !now.includes(f)).filter((f) => this.close(f)),
    };
  }

  /** The folders being watched, sorted. */
  folders(): string[] {
    return [...this.counts.keys()].sort();
  }
}

/**
 * T1765, T1782, T2387: the files beside the shown model whose changes on
 * disk rebuild the model tree: sweep files, their CSVs, and (T2387) the
 * model, mass and run files the sweeps' descriptions read; T2393: and
 * airfoil and body files (.dat), so the 3D view (which redraws with the
 * tree) follows them.
 */
export const TREE_WATCH_EXTENSIONS = [".sweep.toml", ".csv", ".avl", ".mass", ".run", ".dat"];

/** The tree watcher's glob, made of [`TREE_WATCH_EXTENSIONS`]. */
export const TREE_WATCH_GLOB = `{${TREE_WATCH_EXTENSIONS.map((e) => `*${e}`).join(",")}}`;

/** Whether a change to the file `name` rebuilds the tree (the glob's test). */
export function treeWatches(name: string): boolean {
  const lower = name.toLowerCase();
  return TREE_WATCH_EXTENSIONS.some((e) => lower.endsWith(e));
}
