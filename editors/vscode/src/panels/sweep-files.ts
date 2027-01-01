// T1741: the name the sweep editor writes for a file picked with a model,
// mass or run field's "..." button: relative to the sweep file's folder
// (where `volar sweep` resolves it), with "/" between folders so the file
// works on every system. No vscode import: the unit tests load it in Node.

import * as path from "path";

/** A field with a "..." button: the file type it picks, its table, and
 * whether it names a file to write (a save dialog, T1742). */
export interface PickedFile {
  readonly label: string;
  readonly extension: string;
  readonly table: "sweep" | "output";
  readonly save: boolean;
}

/** The keys whose fields get a "..." button. */
export const PICKED_FILES: Readonly<Record<string, PickedFile>> = {
  model: { label: "AVL geometry", extension: "avl", table: "sweep", save: false },
  mass: { label: "AVL mass file", extension: "mass", table: "sweep", save: false },
  run: { label: "AVL run cases", extension: "run", table: "sweep", save: false },
  // T2994: the section polars' side file.
  polars: { label: "Section polars", extension: "polars", table: "sweep", save: false },
  csv: { label: "CSV", extension: "csv", table: "output", save: true },
};

/**
 * `picked` relative to the folder of `sweepFile`, with "/" separators;
 * undefined when no relative name reaches it (another drive on Windows)
 * or when `picked` is the folder itself.
 */
export function relativeName(
  sweepFile: string,
  picked: string,
  windows: boolean = process.platform === "win32",
): string | undefined {
  const p = windows ? path.win32 : path.posix;
  const rel = p.relative(p.dirname(sweepFile), picked);
  if (rel === "" || p.isAbsolute(rel)) {
    return undefined;
  }
  return rel.split(p.sep).join("/");
}

/**
 * T1762: the starter sweep file "VOLAR: New Sweep File" writes for the
 * model `avlName` (a file name beside it): alpha from -4 to 10 by 2 and
 * the columns CL, CD, Cm (crates/volar-lsp/tests/sweep/starter.sweep.toml
 * is the one for vanilla.avl, which the sweep parser's test reads). T2834:
 * its results go to `csv`, so that the editor can show them after a run.
 */
export function starterSweep(avlName: string, csv: string): string {
  return `# A sweep of ${avlName} (made by VOLAR: New Sweep File). Run it with
# VOLAR: Run Sweep or \`volar sweep FILE\`; docs/sweep.md lists every key.
[sweep]
model = ${JSON.stringify(avlName)}

[[parameter]]
path = "alpha"
start = -4
stop = 10
step = 2

[output]
columns = ["CL", "CD", "Cm"]
csv = ${JSON.stringify(csv)}
`;
}

/**
 * T2592: the sweep file of the trimmed drag polar of `avlName`
 * (docs/cli-recipes.md): run case `n`, which trims alpha to CL, at ten lift
 * coefficients, with the case's other trims at each
 * (crates/volar-lsp/tests/sweep/polar.sweep.toml is the one for plane.avl),
 * written to `csv` (T2834).
 */
export function polarSweep(avlName: string, n: number, csv: string): string {
  return `# The trimmed drag polar of ${avlName} (made by VOLAR: New Sweep File): run
# case ${n} trimmed at each CL below. Run it with VOLAR: Run Sweep or
# \`volar sweep FILE\`; docs/sweep.md lists every key.
[sweep]
model = ${JSON.stringify(avlName)}
case = ${n}

[[parameter]]
path = "CL"
start = 0.1
stop = 1
count = 10

[output]
columns = ["CL", "CD", "CDff", "e"]
csv = ${JSON.stringify(csv)}
`;
}

/** T2592: the first run case that trims alpha to CL, which the trimmed drag polar needs. */
export function polarCase(
  cases: readonly {
    readonly number: number;
    readonly constraints?: readonly { readonly variable: string; readonly constraint: string }[];
  }[],
): number | undefined {
  return cases.find((c) => c.constraints?.some((k) => k.variable === "alpha" && k.constraint === "CL"))?.number;
}

/** What New Sweep File can sweep (T2592). */
export type SweepKind = "alpha" | "polar";

/** T2592: New Sweep File's choices for a model whose run case `n` trims alpha to CL. */
export function sweepKinds(n: number): { readonly id: SweepKind; readonly label: string; readonly detail: string }[] {
  return [
    { id: "alpha", label: "Angle of attack", detail: "alpha from -4 to 10 degrees: CL, CD and Cm" },
    {
      id: "polar",
      label: "Trimmed drag polar",
      detail: `Run case ${n} trimmed at ten lift coefficients, CL 0.1 to 1: CD, CDff and e`,
    },
  ];
}

/**
 * T1762: the first free name for a new sweep file of `stem` among the
 * names `exists` says are taken: STEM.sweep.toml, then STEM-2.sweep.toml,
 * STEM-3.sweep.toml, ...
 */
export function freeSweepName(stem: string, exists: (name: string) => boolean): string {
  for (let k = 1; ; k++) {
    const name = k === 1 ? `${stem}.sweep.toml` : `${stem}-${k}.sweep.toml`;
    if (!exists(name)) {
      return name;
    }
  }
}

/** T2834: the CSV a new sweep file named `name` writes: STEM.csv for STEM.sweep.toml. */
export function sweepCsvName(name: string): string {
  return `${name.replace(/(\.sweep)?\.toml$/i, "")}.csv`;
}

/**
 * T1772: what to watch for the summary of a sweep: the folder and file
 * name of the `csv` path a `volar/sweepSummary` answer names; undefined when
 * the answer names none (no csv key, no answer).
 */
export function summaryWatch(
  reply: unknown,
  windows: boolean = process.platform === "win32",
): { folder: string; file: string } | undefined {
  const csv = (reply as { csv?: unknown } | null | undefined)?.csv;
  if (typeof csv !== "string" || csv === "") {
    return undefined;
  }
  const p = windows ? path.win32 : path.posix;
  // The server may join a "/" path with "\\" on Windows: one separator.
  const whole = p.normalize(csv);
  return { folder: p.dirname(whole), file: p.basename(whole) };
}

/**
 * T1786: the parameter values of the failed rows of a sweep CSV (`text`,
 * as `volar sweep` writes it): the first `parameters` columns of each row
 * whose last column (`error`, which may hold commas) is not empty, in file
 * order. A message instead for a CSV that does not fit.
 */
export function failedPoints(text: string, parameters: number): number[][] | string {
  const lines = text.split(/\r?\n/);
  const header = (lines[0] ?? "").split(",");
  if (header.length < parameters + 2 || header[header.length - 1] !== "error") {
    return "not a sweep CSV of this sweep file";
  }
  const out: number[][] = [];
  for (let k = 1; k < lines.length; k++) {
    if (lines[k] === "" && k === lines.length - 1) {
      break;
    }
    const cells = lines[k].split(",");
    if (cells.length < header.length) {
      return `line ${k + 1} of the CSV does not fit its header`;
    }
    if (cells.slice(header.length - 1).join(",") === "") {
      continue;
    }
    const values = cells.slice(0, parameters).map(Number);
    if (values.some((v) => !Number.isFinite(v))) {
      return `line ${k + 1} of the CSV: a parameter value is not a number`;
    }
    out.push(values);
  }
  return out;
}

/** The parsed sweep of a `volar/sweep` answer, as far as T1786 reads it. */
export interface SweepForm {
  readonly model: string;
  readonly mass: string | null;
  readonly run: string | null;
  readonly case: number | null;
  /** T3960: at how many g every point is flown (absent from an older server). */
  readonly load_factor?: number | null;
  readonly max_points: number | null;
  readonly fast: boolean | null;
  readonly parameters: readonly { readonly path: string }[];
  readonly derived: readonly { readonly path: string; readonly expr: string }[];
  readonly columns: readonly { readonly name: string }[];
  readonly sensitivities: readonly { readonly name: string }[];
  /** T1559: the sensitivities' steps and tolerance (absent from an older server). */
  readonly sensitivity_steps?: readonly number[];
  readonly sensitivity_tol?: number | null;
  readonly csv: string | null;
  /** T1913: the `sp_level` column's category and class (absent from an older server). */
  readonly hq?: { readonly category: string; readonly class: string } | null;
  /** T1603: how the mode columns' system is built; null without the keys. */
  readonly mode_system?: {
    readonly approximate: boolean | null;
    readonly rate_terms: boolean | null;
    readonly lag: string | null;
    /** T2764: UPSTREAM:DOWNSTREAM names (absent from an older server). */
    readonly lag_pairs?: readonly string[];
  } | null;
  /** T2680: the past_mcr column's technology factor (absent from an older server). */
  readonly kappa?: number | null;
  /** T2992: the section polars and their options (absent from an older server). */
  readonly polars?: {
    readonly file: string;
    readonly karman_tsien: boolean;
    readonly wave_drag: number | null;
    /** T3674: carried on past stall for the stall columns (absent from an older server). */
    readonly extend_polars?: boolean;
  } | null;
}

/**
 * T1786: a sweep file that runs only `points` (one value per parameter
 * each) of the sweep `sweep` (from the file `from`): the same files, case,
 * derived values and output, zip sampling over list values, and the csv
 * key (when set) with "-failed" before ".csv". Comments are not copied.
 */
/**
 * T1800: the `[[parameter]]` tables of `points` (one value list per swept
 * parameter, the points in order, for `sampling = "zip"`), blank-line
 * separated with a final line end, as rerunSweepText writes them; "" for
 * a sweep without parameters.
 */
export function parameterBlocks(sweep: Pick<SweepForm, "parameters">, points: readonly (readonly number[])[]): string {
  const blocks = sweep.parameters.map((p, k) =>
    [
      "[[parameter]]",
      `path = ${JSON.stringify(p.path)}`,
      `values = [${points.map((q) => String(q[k])).join(", ")}]`,
    ].join("\n"),
  );
  return blocks.length === 0 ? "" : blocks.join("\n\n") + "\n";
}

export function rerunSweepText(sweep: SweepForm, points: readonly (readonly number[])[], from: string): string {
  const str = (v: string) => JSON.stringify(v);
  const out = [`# The failed points of ${from}, to run again (VOLAR: Rerun failed).`, "[sweep]"];
  out.push(`model = ${str(sweep.model)}`);
  if (sweep.mass !== null) {
    out.push(`mass = ${str(sweep.mass)}`);
  }
  if (sweep.run !== null) {
    out.push(`run = ${str(sweep.run)}`);
  }
  if (sweep.case !== null) {
    out.push(`case = ${sweep.case}`);
  }
  // T3960: the points' trim hangs on it.
  const load = sweep.load_factor ?? null;
  if (load !== null) {
    out.push(`load_factor = ${load}`);
  }
  out.push('sampling = "zip"');
  if (sweep.max_points !== null) {
    out.push(`max_points = ${sweep.max_points}`);
  }
  if (sweep.fast !== null) {
    out.push(`fast = ${String(sweep.fast)}`);
  }
  // T2992: the points' drag and trim hang on the polars.
  const polars = sweep.polars ?? null;
  if (polars !== null) {
    out.push(`polars = ${str(polars.file)}`);
    if (polars.karman_tsien) {
      out.push("karman_tsien = true");
    }
    if (polars.wave_drag !== null) {
      out.push(`wave_drag = ${polars.wave_drag}`);
    }
    if (polars.extend_polars === true) {
      out.push("extend_polars = true");
    }
  }
  if (sweep.parameters.length > 0) {
    out.push("", parameterBlocks(sweep, points).trimEnd());
  }
  for (const d of sweep.derived) {
    out.push("", "[[derived]]", `path = ${str(d.path)}`, `expr = ${str(d.expr)}`);
  }
  const list = (xs: readonly { readonly name: string }[]) => `[${xs.map((x) => str(x.name)).join(", ")}]`;
  const hq = sweep.hq ?? null;
  const modes = sweep.mode_system ?? null;
  const kappa = sweep.kappa ?? null;
  if (
    sweep.columns.length > 0 ||
    sweep.sensitivities.length > 0 ||
    sweep.csv !== null ||
    hq !== null ||
    modes !== null ||
    kappa !== null
  ) {
    out.push("", "[output]");
    if (sweep.columns.length > 0) {
      out.push(`columns = ${list(sweep.columns)}`);
    }
    if (sweep.sensitivities.length > 0) {
      out.push(`sensitivities = ${list(sweep.sensitivities)}`);
    }
    // T1559: a step below 1e-6 prints as 1e-7, which TOML reads too.
    const steps = sweep.sensitivity_steps ?? [];
    if (steps.length > 0) {
      out.push(`sensitivity_steps = [${steps.join(", ")}]`);
    }
    if (sweep.sensitivity_tol !== undefined && sweep.sensitivity_tol !== null) {
      out.push(`sensitivity_tol = ${sweep.sensitivity_tol}`);
    }
    // T1913: the levels' category and class go with the sp_level column.
    if (hq !== null) {
      out.push(`hq_category = ${str(hq.category)}`, `hq_class = ${str(hq.class)}`);
    }
    // T1603: and the options the mode columns' system is built with.
    if (modes !== null) {
      for (const key of ["approximate", "rate_terms"] as const) {
        if (modes[key] !== null) {
          out.push(`${key} = ${String(modes[key])}`);
        }
      }
      if (modes.lag !== null) {
        out.push(`lag = ${str(modes.lag)}`);
      }
      if (modes.lag_pairs !== undefined && modes.lag_pairs.length > 0) {
        out.push(`lag_pairs = [${modes.lag_pairs.map(str).join(", ")}]`);
      }
    }
    if (kappa !== null) {
      out.push(`kappa = ${kappa}`);
    }
    if (sweep.csv !== null) {
      const csv = sweep.csv.toLowerCase().endsWith(".csv") ? sweep.csv.slice(0, -4) : sweep.csv;
      out.push(`csv = ${str(`${csv}-failed.csv`)}`);
    }
  }
  return out.join("\n") + "\n";
}

/** T1788: the two ways "Rerun failed" offers, as QuickPick items. */
export const RERUN_CHOICES: readonly {
  readonly label: string;
  readonly detail: string;
  readonly id: "csv" | "file";
}[] = [
  {
    id: "csv",
    label: "Complete the CSV",
    detail: "Solve the failed points again and replace their rows in the CSV (volar sweep --rerun-failed)",
  },
  {
    id: "file",
    label: "New sweep file of the failed points",
    detail: "Write STEM-failed.sweep.toml with only those points and open it",
  },
];

/**
 * T1791: the notification after "Complete the CSV", from the
 * `volar/sweepRerun` answer's failed counts; undefined without them.
 */
export function rerunNotice(
  answer: { before?: unknown; after?: unknown; stillFailed?: unknown } | null,
): string | undefined {
  const before = answer?.before;
  const after = answer?.after;
  if (typeof before !== "number" || typeof after !== "number") {
    return undefined;
  }
  const solved = Math.max(before - after, 0);
  let notice = `VOLAR: ${before} failed point${before === 1 ? "" : "s"} run again: ${solved} solved, ${after} still failed`;
  // T1794: which rows still fail (the first ten, as `volar sweep` lists them).
  const rows = answer?.stillFailed;
  if (Array.isArray(rows) && rows.length > 0 && rows.every((r) => typeof r === "number")) {
    const more = rows.length - 10;
    notice += ` (row${rows.length === 1 ? "" : "s"} ${rows.slice(0, 10).join(", ")}${more > 0 ? ` and ${more} more` : ""})`;
  }
  return notice;
}

/**
 * T1795: where row `row` (from 1, as `volar sweep` numbers failed rows) of
 * a sweep CSV's text sits: line `row` (the header is line 0), from column 0
 * to the line's end without its `\r`; `undefined` past the last line.
 */
export function csvRowRange(text: string, row: number): { line: number; end: number } | undefined {
  if (!Number.isInteger(row) || row < 1) {
    return undefined;
  }
  const lines = text.split("\n");
  if (row >= lines.length || (row === lines.length - 1 && lines[row] === "")) {
    return undefined;
  }
  return { line: row, end: lines[row].replace(/\r$/, "").length };
}

/**
 * T1799: a sweep CSV's header line and its failed rows' lines (row r is
 * line r, from 1), each as in the file with its line end, as `volar sweep
 * --summary CSV --failed` prints them.
 */
export function failedLinesText(text: string, rows: readonly number[]): string {
  const lines = text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
  return (lines[0] ?? "") + rows.map((r) => (Number.isInteger(r) && r >= 1 ? (lines[r] ?? "") : "")).join("");
}

/**
 * T1801: the `[[parameter]]` tables of `text` (as parameterBlocks writes
 * them: `path = "..."` and `values = [numbers]` in each) as the
 * `replaceParameters` change's parameters; or why not.
 */
export function parseParameterBlocks(
  text: string,
): { path: string; values: { kind: "list"; values: number[] } }[] | string {
  const blocks = text.split(/^\s*\[\[parameter\]\]\s*$/m);
  if (blocks.length < 2) {
    return "the clipboard holds no [[parameter]] tables";
  }
  if (blocks[0].trim() !== "") {
    return "the clipboard holds more than [[parameter]] tables";
  }
  const out: { path: string; values: { kind: "list"; values: number[] } }[] = [];
  for (const [k, b] of blocks.slice(1).entries()) {
    let p: string | undefined;
    let values: number[] | undefined;
    for (const raw of b.split(/\r?\n/)) {
      const line = raw.trim();
      if (line === "" || line.startsWith("#")) {
        continue;
      }
      const m = /^(\w+)\s*=\s*(.*)$/.exec(line);
      if (m === null) {
        return `parameter ${k + 1}: "${line}" is not a key = value line`;
      }
      if (m[1] === "path") {
        try {
          const v: unknown = JSON.parse(m[2]);
          p = typeof v === "string" ? v : undefined;
        } catch {
          p = undefined;
        }
        if (p === undefined) {
          return `parameter ${k + 1}: path is not a string`;
        }
      } else if (m[1] === "values") {
        const list = /^\[(.*)\]$/.exec(m[2]);
        const cells = list === null ? [] : list[1].split(",").map((c) => c.trim());
        const nums = cells.filter((c) => c !== "").map(Number);
        if (list === null || nums.length === 0 || nums.some((v) => !Number.isFinite(v))) {
          return `parameter ${k + 1}: values is not a list of numbers`;
        }
        values = nums;
      } else {
        return `parameter ${k + 1}: only path and values can be pasted, not ${m[1]}`;
      }
    }
    if (p === undefined || values === undefined) {
      return `parameter ${k + 1} needs path and values`;
    }
    out.push({ path: p, values: { kind: "list", values } });
  }
  return out;
}

/** T3378: the notification while the program works out sensitivities. */
export const SENSITIVITIES_TITLE = "VOLAR: working out sensitivities";

/** T3378: a `volar/sweepSensitivities` answer: the program's JSON, or why there is none. */
export function sensitivitiesAnswer(
  a: { readonly sensitivities?: unknown; readonly error?: unknown } | null,
): { readonly json: unknown } | { readonly error: string } {
  if (typeof a?.sensitivities === "object" && a.sensitivities !== null) {
    return { json: a.sensitivities };
  }
  return { error: typeof a?.error === "string" ? a.error : "No answer from the language server." };
}
