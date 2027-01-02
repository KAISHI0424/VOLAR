// T1763: the VOLAR Model tree's "Sweeps" node: the sweep files beside the
// `.avl` file whose `model` key names it. Pure functions (no vscode
// import), so the unit tests load them in Node.

import * as path from "path";

/**
 * The `model` key of a sweep file's `[sweep]` table (a basic or literal
 * TOML string on one line), or undefined when there is none.
 */
export function sweepModel(text: string): string | undefined {
  let table = "";
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    const header = /^\[\[?\s*([^\]]+?)\s*\]\]?/.exec(line);
    if (header !== null) {
      table = header[1];
      continue;
    }
    if (table !== "sweep") {
      continue;
    }
    const m = /^model\s*=\s*(?:"((?:[^"\\]|\\.)*)"|'([^']*)')/.exec(line);
    if (m !== null) {
      return m[1] !== undefined ? (JSON.parse(`"${m[1]}"`) as string) : m[2];
    }
  }
  return undefined;
}

/** T3506: a name in a sweep file to change: its line and characters (from 0, inside its quotes) and the new text. */
export interface RenamedName {
  readonly line: number;
  readonly from: number;
  readonly to: number;
  readonly text: string;
}

/**
 * T3506: the names of the `[sweep]` table's files (`model`, `mass`, `run` and
 * `polars`) in the sweep file `sweepFile` holding `text` that the renames
 * `files` (paths of files or folders) change: to the file's new path from the
 * folder that the sweep file is in then, with `/`, or whole where it was so.
 */
export function sweepRenames(
  sweepFile: string,
  text: string,
  files: readonly { readonly from: string; readonly to: string }[],
  windows: boolean = process.platform === "win32",
): RenamedName[] {
  const p = windows ? path.win32 : path.posix;
  const same = (a: string, b: string) => (windows ? a.toLowerCase() === b.toLowerCase() : a === b);
  const now = (file: string): string => {
    for (const { from, to } of files) {
      const old = p.resolve(from);
      if (same(file, old) || same(file.slice(0, old.length + 1), old + p.sep)) {
        return p.resolve(to) + file.slice(old.length);
      }
    }
    return file;
  };
  const folder = p.dirname(p.resolve(sweepFile));
  const later = p.dirname(now(p.resolve(sweepFile)));
  return sweepNames(text, "sweep", ["model", "mass", "run", "polars"], (name) => {
    const whole = p.isAbsolute(name);
    const file = now(p.resolve(folder, name));
    // Still found by the name it has.
    if (same(p.resolve(whole ? "" : later, name), file)) {
      return name;
    }
    const relative = p.relative(later, file);
    // Another drive has no way there but the whole path.
    const next = (whole || p.isAbsolute(relative) ? file : relative).split(p.sep).join("/");
    return !whole && /^\.[\\/]/.test(name) && !next.startsWith("../") ? `./${next}` : next;
  });
}

/** The names behind the `keys` of a sweep file's `[table]` that `renamed` changes. */
export function sweepNames(
  text: string,
  table: string,
  keys: readonly string[],
  renamed: (name: string) => string,
): RenamedName[] {
  const key = new RegExp(`^(\\s*(?:${keys.join("|")})\\s*=\\s*)(?:"((?:[^"\\\\]|\\\\.)+)"|'([^']+)')`);
  const out: RenamedName[] = [];
  let now = "";
  text.split(/\r?\n/).forEach((line, row) => {
    const header = /^\s*\[\[?\s*([^\]]+?)\s*\]\]?/.exec(line);
    now = header === null ? now : header[1];
    const m = key.exec(line);
    if (now !== table || header !== null || m === null) {
      return;
    }
    // A name with a backslash in "..." has TOML's escapes: only a Windows path, whole or not, has one.
    const basic = m[2] as string | undefined;
    const written = basic ?? m[3];
    let name: string;
    try {
      name = basic === undefined ? written : (JSON.parse(`"${basic}"`) as string);
    } catch {
      return;
    }
    const next = renamed(name);
    if (next !== name) {
      const from = m[1].length + 1;
      const quoted = basic === undefined ? next : JSON.stringify(next).slice(1, -1);
      out.push({ line: row, from, to: from + written.length, text: quoted });
    }
  });
  return out;
}

/**
 * Whether the sweep file at `sweepFile` holding `text` sweeps the model at
 * `avlFile`: its model key, resolved against the sweep file's folder
 * (or absolute), is that file; the extension's case does not matter, and
 * on Windows (`windows`) no letter's case does.
 */
export function sweepsModel(
  sweepFile: string,
  text: string,
  avlFile: string,
  windows: boolean = process.platform === "win32",
): boolean {
  const model = sweepModel(text);
  if (model === undefined || model === "") {
    return false;
  }
  const p = windows ? path.win32 : path.posix;
  const norm = (f: string) => {
    const r = p.resolve(f);
    const ext = p.extname(r);
    const s = r.slice(0, r.length - ext.length) + ext.toLowerCase();
    return windows ? s.toLowerCase() : s;
  };
  return norm(p.resolve(p.dirname(sweepFile), model)) === norm(avlFile);
}

/** T1764: the file of a Sweeps tree item (a node with `commandUri`), if `arg` is one. */
export function sweepItemFile(arg: unknown): string | undefined {
  if (typeof arg !== "object" || arg === null) {
    return undefined;
  }
  const n = arg as { id?: unknown; commandUri?: unknown };
  return typeof n.id === "string" && n.id.startsWith("sweeps/") && typeof n.commandUri === "string"
    ? n.commandUri
    : undefined;
}

/** A sweep file node's description (T1766), with T1783's failed rows. */
export interface SweepDescription {
  readonly text: string;
  readonly error: boolean;
  /** T1783: the failed rows of its written CSV, when any failed. */
  readonly failed?: string;
  /** T1939: the run's refusal of a derived expression dividing by zero. */
  readonly refused?: string;
  /** T2212: the first Mach value the solve refuses (and how many more). */
  readonly mach?: string;
  /** T2363: the base case's trims the sweep drops, one note per line; T3332: then what that case leaves out. */
  readonly trims?: string;
  /** T3096: what the sweep uses, a line each as `volar check` prints them. */
  readonly uses?: string;
}

/**
 * T1766: a Sweeps item's description from its `volar/sweep` answer: "N
 * points, SAMPLING" ("1 point", "too many points" without a count), or
 * "does not parse" (`error` true); undefined without an answer.
 */
export function sweepDescription(answer: unknown, summary?: unknown): SweepDescription | undefined {
  if (typeof answer !== "object" || answer === null) {
    return undefined;
  }
  const a = answer as {
    error?: unknown;
    sweep?: {
      sampling?: { kind?: unknown };
      hq?: { category?: unknown; class?: unknown } | null;
      columns?: readonly { name?: unknown }[];
    };
    points?: unknown;
    derived_error?: { line?: unknown; message?: unknown } | null;
    mach_warnings?: unknown;
    dropped_trims?: unknown;
    left_out?: { message?: unknown } | null;
    case_notes?: unknown;
    split_wings?: unknown;
    reference_doubts?: unknown;
    used_lines?: unknown;
  };
  if (a.error !== null) {
    return { text: "does not parse", error: true };
  }
  const n = a.points;
  const count = typeof n === "number" ? (n === 1 ? "1 point" : `${n} points`) : "too many points";
  const kind = a.sweep?.sampling?.kind;
  const sampled = typeof kind === "string" ? `${count}, ${kind}` : count;
  // T1918: a sweep with a level column (T2733: LEVEL_COLUMNS of media/sweep-form.js) names the levels' category and class.
  const hq = a.sweep?.hq;
  const levels =
    typeof hq?.category === "string" &&
    typeof hq.class === "string" &&
    (a.sweep?.columns ?? []).some((c) => typeof c.name === "string" && c.name.endsWith("_level"))
      ? `, levels ${hq.category},${hq.class}`
      : "";
  const text = `${sampled}${levels}`;
  // T1939: a derived expression that divides by zero: the run refuses it.
  const z = a.derived_error;
  const refused =
    typeof z?.line === "number" && typeof z.message === "string" ? { refused: `line ${z.line}: ${z.message}` } : {};
  // T2212: a Mach value the solve refuses (T2209): those points fail.
  const m = (Array.isArray(a.mach_warnings) ? a.mach_warnings : []) as { line?: unknown; message?: unknown }[];
  const first = m[0];
  const more = m.length > 1 ? ` (and ${m.length - 1} more)` : "";
  const mach =
    typeof first?.line === "number" && typeof first.message === "string"
      ? { mach: `line ${first.line}: ${first.message}${more}` }
      : {};
  // T2363: the base case's trims the sweep drops (information only).
  const t = (Array.isArray(a.dropped_trims) ? a.dropped_trims : []) as { message?: unknown }[];
  // T3332: and what that case leaves out though the model gives it (T3329).
  // T3940: and what is odd about it.
  const odd = (Array.isArray(a.case_notes) ? a.case_notes : []) as { message?: unknown }[];
  // T3969: and the model's surfaces that weaken each other; T4058: and a reference size that isn't its own.
  const weakened: unknown[] = [a.split_wings, a.reference_doubts].filter(Array.isArray).flat();
  const notes = [...[...t, a.left_out, ...odd].map((x) => x?.message), ...weakened].filter(
    (x): x is string => typeof x === "string",
  );
  const trims = notes.length > 0 ? { trims: notes.join("\n") } : {};
  // T3096: null for a sweep that `volar check` refuses.
  const uses =
    Array.isArray(a.used_lines) && a.used_lines.length > 0 ? { uses: a.used_lines.map(String).join("\n") } : {};
  const extra = { ...refused, ...mach, ...trims, ...uses };
  // T1782: the written CSV's counts (`volar/sweepSummary`), when there is one.
  const s = (
    summary as { summary?: { solved?: unknown; failed?: unknown; failed_rows?: unknown } | null } | null | undefined
  )?.summary;
  if (typeof s?.solved === "number" && typeof s.failed === "number") {
    const d = { text: `${text}; ${s.solved} solved, ${s.failed} failed`, error: false, ...extra };
    // T1783: which rows failed (the first ten), for the warning's tooltip.
    const rows = Array.isArray(s.failed_rows) ? s.failed_rows : [];
    if (rows.length === 0) {
      return d;
    }
    const more = rows.length > 10 ? ` and ${rows.length - 10} more` : "";
    const failed = `Failed row${rows.length === 1 ? "" : "s"} of the CSV: ${rows.slice(0, 10).join(", ")}${more}`;
    return { ...d, failed };
  }
  return { text, error: false, ...extra };
}
