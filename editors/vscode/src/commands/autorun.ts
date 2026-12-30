// Re-run on save (T121): which saved files change a run case's answer,
// and a debounce so a burst of saves re-runs once. Free of the vscode
// module so unit tests can load it.

/** Delay after the last save before the case re-runs. */
export const AUTORUN_DELAY_MS = 300;

/**
 * AVL's companion file of the `.avl` file `avl` (a path): the file name up
 * to and including its first `.`, then `ext` (`.ext` added to a name
 * without a `.`), as `volar_io::case::companion_path` names it.
 */
export function companionPath(avl: string, ext: string): string {
  const cut = Math.max(avl.lastIndexOf("/"), avl.lastIndexOf("\\")) + 1;
  const dir = avl.slice(0, cut);
  const name = avl.slice(cut);
  const dot = name.indexOf(".");
  return dot < 0 ? `${dir}${name.trimEnd()}.${ext}` : `${dir}${name.slice(0, dot + 1)}${ext}`;
}

/** T3505: the companion files, found by the model's name, that its runs read. */
export const COMPANIONS = ["run", "mass", "polars"];

/**
 * T3505: the files that go with the renames `files` (paths): a model's
 * companion files under its new name. Not those that are renamed themselves,
 * whose new name is taken, or that a model that stays reads as well (AVL takes
 * a name up to its first `.`, so `bd.avl` and `bd.old.avl` share `bd.run`).
 * `namesIn` gives the names of a folder's files.
 */
export function companionRenames(
  files: readonly { readonly from: string; readonly to: string }[],
  namesIn: (folder: string) => readonly string[],
  windows: boolean,
): { from: string; to: string }[] {
  const same = (a: string, b: string) => samePath(a, b, windows);
  const has = (path: string) => {
    const cut = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1;
    return namesIn(path.slice(0, cut)).some((name) => same(name, path.slice(cut)));
  };
  const out: { from: string; to: string }[] = [];
  for (const { from, to } of files) {
    if (![from, to].every((path) => /\.avl$/i.test(path))) {
      continue;
    }
    const folder = from.slice(0, Math.max(from.lastIndexOf("/"), from.lastIndexOf("\\")) + 1);
    const stays = namesIn(folder)
      .filter((name) => /\.avl$/i.test(name) && !files.some((f) => same(f.from, folder + name)))
      .some((name) => same(companionPath(folder + name, "run"), companionPath(from, "run")));
    for (const ext of stays ? [] : COMPANIONS) {
      const [old, now] = [companionPath(from, ext), companionPath(to, ext)];
      const taken = same(old, now) || has(now) || [...files, ...out].some((f) => same(f.from, old) || same(f.to, now));
      if (has(old) && !taken) {
        out.push({ from: old, to: now });
      }
    }
  }
  return out;
}

/** Paths compared as the file system does: case-insensitively on Windows. */
export function samePath(a: string, b: string, windows: boolean): boolean {
  const norm = (p: string) => (windows ? p.replace(/\\/g, "/").toLowerCase() : p);
  return norm(a) === norm(b);
}

/**
 * Whether saving `saved` changes the answer of a case of `avl`: the `.avl`
 * file itself, its `.run` and `.mass` files, or a file it reads (`links`:
 * the server's document links, its AFILE and BFILE files).
 */
export function affects(saved: string, avl: string, links: readonly string[], windows: boolean): boolean {
  return [avl, companionPath(avl, "run"), companionPath(avl, "mass"), ...links].some((p) =>
    samePath(saved, p, windows),
  );
}

/**
 * T3004: the files that a run of `avl` with its section polars reads beside
 * those of {@link affects}: NAME.polars and the polar files that its lines
 * (`surface, section, file; file`) name, relative to its folder. `read` gives
 * a file's text, undefined when there is none: then only the side file, which
 * the next run reads when it is saved for the first time.
 */
export function polarFiles(avl: string, read: (path: string) => string | undefined): string[] {
  const side = companionPath(avl, "polars");
  const folder = side.slice(0, Math.max(side.lastIndexOf("/"), side.lastIndexOf("\\")) + 1);
  const named = (read(side) ?? "")
    .split(/\r?\n/)
    .filter((l) => !l.trimStart().startsWith("#"))
    .flatMap((l) => l.split(",")[2]?.split(";") ?? [])
    .map((f) => f.trim())
    .filter((f) => f !== "");
  return [side, ...new Set(named.map((f) => (/^([\\/]|[A-Za-z]:)/.test(f) ? f : joined(folder, f))))];
}

/** `file`, a relative path, from `folder` (with its last slash), its `.` and `..` steps taken. */
function joined(folder: string, file: string): string {
  let dir = folder;
  let rest = file;
  for (let m; (m = /^(\.{1,2})[\\/]+/.exec(rest)) !== null; rest = rest.slice(m[0].length)) {
    dir = m[1] === ".." ? dir.replace(/[^\\/]+[\\/]+$/, "") : dir;
  }
  return dir + rest;
}

/** T2901: the other `.avl` files among a folder's file names, in order, for the file named `own`. */
export function otherModels(names: readonly string[], own: string): string[] {
  return names.filter((n) => /\.avl$/i.test(n) && n !== own).sort((a, b) => a.localeCompare(b, "en"));
}

/**
 * T2554: the `.avl` file whose run cases the `.run` file `run` holds: the
 * `known` one (the VOLAR Model tree's) when `run` is its companion, else the
 * `.avl` file of the same name beside it, when `exists` finds it.
 */
export function avlOfRun(
  run: string,
  known: string | undefined,
  exists: (path: string) => boolean,
  windows: boolean,
): string | undefined {
  if (known !== undefined && samePath(run, companionPath(known, "run"), windows)) {
    return known;
  }
  const beside = companionPath(run, "avl");
  return samePath(run, companionPath(beside, "run"), windows) && exists(beside) ? beside : undefined;
}

/**
 * T2554: the number of the run case that line `line` (from 0) of a `.run`
 * file is in: its nearest `Run case N:` header at or above it.
 */
export function caseAtLine(lines: readonly string[], line: number): number | undefined {
  for (let i = Math.min(line, lines.length - 1); i >= 0; i--) {
    const m = /^\s*Run case\s+(\d+)\s*:/.exec(lines[i]);
    if (m !== null) {
      return Number(m[1]);
    }
  }
  return undefined;
}

/** Timers as `setTimeout` gives them (replaceable in tests). */
export interface Timers {
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
}

const REAL_TIMERS: Timers = {
  // T3687, a second late: the results after a save come a second later; more saves meanwhile still make one run.
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
};

/** Calls `fn` once `delay` ms after the last `trigger()`. */
export class Debouncer {
  private handle: unknown;

  constructor(
    private readonly fn: () => void,
    private readonly delay = AUTORUN_DELAY_MS,
    private readonly timers: Timers = REAL_TIMERS,
  ) {}

  trigger(): void {
    this.cancel();
    this.handle = this.timers.set(() => {
      this.handle = undefined;
      this.fn();
    }, this.delay);
  }

  /** Whether a call is waiting. */
  get pending(): boolean {
    return this.handle !== undefined;
  }

  cancel(): void {
    if (this.handle !== undefined) {
      this.timers.clear(this.handle);
      this.handle = undefined;
    }
  }
}

/**
 * T121: calls `run` once, `AUTORUN_DELAY_MS` after the last of a burst of
 * saves, when `affected` says that one of the files saved counts. It is asked
 * after the wait, not at each save: a late answer would make a second run.
 */
export class SavedFiles {
  private readonly files = new Set<string>();
  private readonly wait: Debouncer;
  private disposed = false;

  constructor(
    private readonly affected: (files: readonly string[]) => Promise<boolean>,
    private readonly run: () => void,
    timers: Timers = REAL_TIMERS,
  ) {
    this.wait = new Debouncer(() => void this.check(), AUTORUN_DELAY_MS, timers);
  }

  saved(file: string): void {
    this.files.add(file);
    this.wait.trigger();
  }

  private async check(): Promise<void> {
    const files = [...this.files];
    this.files.clear();
    if (!(await this.affected(files)) || this.disposed) {
      return;
    }
    if (this.wait.pending) {
      // Saved again meanwhile: the run after that save is enough.
      files.forEach((f) => this.files.add(f));
    } else {
      this.run();
    }
  }

  dispose(): void {
    this.disposed = true;
    this.files.clear();
    this.wait.cancel();
  }
}
