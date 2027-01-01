// The palette commands' ids and fixed texts (T135). Free of the vscode
// module so unit tests can load them.

export const COMMANDS = {
  runCase: "volar.runCase",
  trim: "volar.trim",
  trimToCl: "volar.trimToCl",
  showModes: "volar.showModes",
  modesOptions: "volar.modesOptions",
  showShear: "volar.showShear",
  showStallCurve: "volar.showStallCurve",
  showFrequencyResponse: "volar.showFrequencyResponse",
  showTimeResponse: "volar.showTimeResponse",
  checkConvergence: "volar.checkConvergence",
  checkDeflections: "volar.checkDeflections",
  showDownwash: "volar.showDownwash",
  runAllCases: "volar.runAllCases",
  runFailedCases: "volar.runFailedCases",
  // T1814: stop a running Run All Cases (or Run Failed Cases).
  cancelRuns: "volar.cancelRuns",
  compareCase: "volar.compareCase",
  allCasesColumns: "volar.allCasesColumns",
  runSweep: "volar.runSweep",
  // T2226: `volar check FILE.toml` in a terminal.
  checkSweep: "volar.checkSweep",
  // T3218: the marks of every .avl file of the workspace.
  checkModels: "volar.checkModels",
  writeModels: "volar.writeModels",
  exportStl: "volar.exportStl",
  openSettings: "volar.openSettings",
} as const;

/** T1625: the Settings editor's search that shows VOLAR's settings only. */
export const SETTINGS_QUERY = "@ext:volar.volar";

/** What a command says when it can't do its job yet or here. */
export const MESSAGES = {
  noAvl: "VOLAR: open an .avl file first.",
  noSweep: "VOLAR: open a .sweep.toml file first.",
  untrusted: "VOLAR: trust this folder to run the volar program from it.",
  noCases: "VOLAR: this file has no run cases.",
  nothingToCompare: "VOLAR: this file has no other run case, and its folder no other .avl file, to compare with.",
  noOtherModel: "VOLAR: this file's folder has no other .avl file to compare all cases with.",
  noResults: "VOLAR: run a case first; Compare with Case compares the results panel's case with another.",
  noAllCases: "VOLAR: run all cases first; Run Failed Cases runs again the ones that failed then.",
  noFailed: "VOLAR: no case failed in the last Run All Cases.",
  // T1815: one Run All Cases (or Run Failed Cases) at a time.
  busy: "VOLAR: cases are running already; stop them first (VOLAR: Stop Running Cases).",
} as const;

/** T2588: how a terminal's shell reads quotes. */
export type Shell = "posix" | "fish" | "powershell" | "cmd";

/** T2588: the kind of the shell program `shell` (`vscode.env.shell`), by its name; "": the system's usual one. */
export function shellOf(shell: string, windows: boolean): Shell {
  const name = shell
    .replace(/^.*[\\/]/, "")
    .replace(/\.exe$/i, "")
    .toLowerCase();
  if (/^(powershell|pwsh)/.test(name)) {
    return "powershell";
  }
  if (name === "cmd" || name === "fish") {
    return name;
  }
  return name === "" && windows ? "powershell" : "posix";
}

/**
 * T2752: whether VS Code sets its shell integration up by itself for the
 * shell program `shell` (`vscode.env.shell`): bash, zsh, fish and
 * PowerShell. The others (cmd, sh, ...) never tell when a command ends.
 */
export function shellTells(shell: string, windows: boolean): boolean {
  const name = shell
    .replace(/^.*[\\/]/, "")
    .replace(/\.exe$/i, "")
    .toLowerCase();
  return name === "" ? windows : /^(bash|zsh|fish|powershell|pwsh)/.test(name);
}

/**
 * A path as one word of a command line of `shell`. T2588: nothing in it is
 * expanded: not `$` or a backquote (sh, bash, zsh, fish, PowerShell), not
 * bash's and zsh's `!`, not cmd's `%NAME%`.
 */
export function quoted(path: string, shell: Shell): string {
  switch (shell) {
    case "posix":
      return `'${path.replace(/'/g, "'\\''")}'`;
    case "fish":
      return `'${path.replace(/[\\']/g, "\\$&")}'`;
    case "powershell":
      // PowerShell also ends a string at a curly single quote.
      return `'${path.replace(/['\u2018-\u201b]/g, "$&$&")}'`;
    case "cmd":
      // A `%` between quoted parts, after a caret: no variable's name is left between two of them.
      return `"${path.replace(/%/g, '"^%"')}"`;
  }
}

/**
 * T2588: whether `reported`, the line a terminal says it ran, is `command`:
 * the same, or what is left of it on the screen when it was longer than the
 * terminal is wide and the shell wrote its end over its start: two pieces of
 * the command one after the other, or three when the end covers only the
 * middle of what was there (T2738).
 */
export function isLineOf(reported: string, command: string): boolean {
  if (reported.trim() === command) {
    return true;
  }
  const line = withoutEscapes(reported.trim());
  if (line === command) {
    return true;
  }
  const { count, strange } = piecesOf(line, command);
  return line.length >= 20 && strange === 0 && count <= 3;
}

/**
 * T2759: `line` with each letter outside ASCII put back that VS Code's zsh
 * integration reports as its UTF-8 bytes: where a C `char` is signed, zsh
 * writes the byte 0xc3 as `\xffffffffffffffc3`, which VS Code reads as
 * `ÿ` and the text `ffffffffffffc3`.
 */
function withoutEscapes(line: string): string {
  return line.replace(/(?:\u00fff{12}[0-9a-f]{2})+/g, (run) => {
    const bytes = run.match(/.{15}/g)?.map((b) => parseInt(b.slice(-2), 16)) ?? [];
    return new TextDecoder().decode(Uint8Array.from(bytes));
  });
}

/**
 * How many pieces of `command` make up `line`, each as long as it can be
 * (which takes the fewest); a character `command` lacks is a piece of its
 * own, and `strange` counts those.
 */
function piecesOf(line: string, command: string): { count: number; strange: number } {
  let [count, strange] = [0, 0];
  for (let rest = line; rest !== ""; count++) {
    let k = rest.length;
    while (k > 0 && !command.includes(rest.slice(0, k))) {
      k--;
    }
    strange += k === 0 ? 1 : 0;
    rest = rest.slice(Math.max(k, 1));
  }
  return { count, strange };
}

/**
 * T2752: whether `reported`, the line of the first command a terminal ran
 * after it was told to run `command`, can be `command` however the shell
 * drew it over several rows: only another program's line (an environment's
 * activation, say) is refused, whose pieces of `command` are short, under 5
 * characters on average. A shell that reports no line at all is believed.
 */
export function mayBeLineOf(reported: string, command: string): boolean {
  const line = withoutEscapes(reported.trim());
  return line === "" || isLineOf(line, command) || line.length >= 5 * piecesOf(line, command).count;
}

/** The STL file Export STL writes for `avl` (the `.avl` path): beside it, with its name. */
export function stlFile(avl: string): string {
  return avl.replace(/\.avl$/i, "") + ".stl";
}

/** T2567: the button that shows the written STL file in its folder. */
export const SHOW_FILE = "Show in Folder";

/**
 * T2567: what Export STL says once `volar stl` ended with the exit code
 * `code`; T2574: `replaced`: whether `out` was there before; T2970: `facts`:
 * the server's `volar/stlFacts` answer.
 */
export function stlDone(out: string, code: number, replaced: boolean, facts?: unknown): string {
  return code === 0
    ? `VOLAR: ${replaced ? "replaced" : "wrote"} ${out.replace(/^.*[\\/]/, "")}.${stlFacts(facts)}`
    : `VOLAR: Export STL failed (exit code ${code}); its terminal says why.`;
}

/** The first `most` of `items` and how many more there are. */
function someOf(items: readonly string[], most: number): string {
  const more = items.length - most;
  return items.slice(0, most).join(", ") + (more > 0 ? ` and ${more} more` : "");
}

/** T3732: the button of the message after Export STL that opens {@link OVERLAPS_PAGE}, there with solids that overlap. */
export const OVERLAPS_HELP = "About Overlaps";
export const OVERLAPS_PAGE = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/stl-export.md#solids-that-cross";

/** The pairs of solids that overlap in the server's `volar/stlFacts` answer. */
const overlapsOf = (facts: unknown) =>
  ((facts ?? {}) as { overlaps?: readonly (readonly [string, string])[] }).overlaps ?? [];

/** T3732: the buttons of the message after an export that went well. */
export const stlButtons = (facts: unknown): string[] =>
  overlapsOf(facts).length > 0 ? [SHOW_FILE, OVERLAPS_HELP] : [SHOW_FILE];

/**
 * T2970: what a CFD mesher would stumble over, from the server's
 * `volar/stlFacts` answer: the surfaces and bodies left out, the solids that
 * overlap and (T2982) the thinnest wing section.
 */
function stlFacts(facts: unknown): string {
  const { skipped = [], thinnest } = (facts ?? {}) as {
    skipped?: readonly { name: string; reason: string }[];
    thinnest?: { name: string; section: number; thickness: number } | null;
  };
  const isFlat = (s: { reason: string }) => /\bha(s|ve) no thickness\b/.test(s.reason);
  // T3333: with the lines of the flat sections where the surface's others have a thickness.
  const flat = skipped.filter(isFlat).map((s) => {
    const some = /^sections? at (lines? [^:]*?) ha(?:s|ve) no thickness, unlike /.exec(s.reason);
    return some === null ? s.name : `${s.name} (only the section${/^lines/.test(some[1]) ? "s" : ""} at ${some[1]})`;
  });
  const other = skipped.filter((s) => !isFlat(s)).map((s) => `${s.name} (${s.reason})`);
  const pairs = overlapsOf(facts).map(([a, b]) => `${a} with ${b}`);
  return [
    flat.length > 0 ? ` Left out, with no thickness: ${someOf(flat, 4)} (see the setting volar.stlFlatThickness).` : "",
    other.length > 0 ? ` Left out: ${someOf(other, 2)}.` : "",
    // T3732: what the program's own note after the pairs says.
    pairs.length > 0
      ? ` Solids that overlap: ${someOf(pairs, 3)}. OpenFOAM's snappyHexMesh joins them;` +
        " for a mesher that wants one closed surface join them in CAD first."
      : "",
    thinnest
      ? ` Thinnest wing section: ${Number(thinnest.thickness.toPrecision(3))} in the model's units` +
        ` (${thinnest.name}, section ${thinnest.section}).`
      : "",
  ].join("");
}

/** T2570: the button that opens the CSV a sweep wrote. */
export const OPEN_CSV = "Open CSV";

/**
 * T2570: what Run Sweep says once `volar sweep` ended with the exit code
 * `code`: `summary` is the `volar/sweepSummary` answer after it. `csv` is
 * the written file, `failed` whether points failed (a warning).
 */
export function sweepDone(code: number, summary: unknown): { text: string; csv?: string; failed: boolean } {
  if (code !== 0) {
    return { text: `VOLAR: Run Sweep failed (exit code ${code}); its terminal says why.`, failed: true };
  }
  const s = summary as { csv?: unknown; summary?: { solved?: unknown; failed?: unknown } | null } | null | undefined;
  if (typeof s?.csv !== "string") {
    return { text: "VOLAR: the sweep is done; its CSV is in the terminal.", failed: false };
  }
  const wrote = `wrote ${s.csv.replace(/^.*[\\/]/, "")}`;
  const { solved, failed } = s.summary ?? {};
  if (typeof solved !== "number" || typeof failed !== "number") {
    return { text: `VOLAR: the sweep is done; ${wrote}.`, csv: s.csv, failed: false };
  }
  const points = `${solved + failed} point${solved + failed === 1 ? "" : "s"}`;
  return { text: `VOLAR: ${points}: ${solved} solved, ${failed} failed; ${wrote}.`, csv: s.csv, failed: failed > 0 };
}

/**
 * The terminal command that writes the STL file of `avl` (the `.avl` path)
 * beside it; T2565: flat surfaces get the thickness `flat` (0: left out).
 */
export function stlCommand(avl: string, shell: Shell, flat = 0): string {
  const thickness = flat > 0 ? ` --flat-thickness ${flat}` : "";
  return `volar stl ${quoted(avl, shell)} -o ${quoted(stlFile(avl), shell)}${thickness}`;
}

/** The terminal command that runs the sweep file `file`; T2573: with `replace` it may replace the CSV. */
export function sweepCommand(file: string, shell: Shell, replace = false): string {
  return `volar sweep ${quoted(file, shell)}${replace ? " --force" : ""}`;
}

/** T2573: Run Sweep's question when the sweep's CSV `name` exists already, and its button. */
export const replaceQuestion = (name: string): string => `VOLAR: ${name} exists already. Replace it?`;
export const REPLACE = "Replace";

/** T2226: the terminal line that checks a sweep file (`volar check`, T2223). */
export function checkSweepCommand(file: string, shell: Shell): string {
  return `volar check ${quoted(file, shell)}`;
}

/**
 * T2700: what Check Sweep File says once `volar check` on `file` ended with
 * the exit code `code` (docs/cli-exit-codes.md: 0 also with warnings, 1 for
 * a file that can't run).
 */
export function checkSweepDone(file: string, code: number): { text: string; failed: boolean } {
  const name = file.replace(/^.*[\\/]/, "");
  if (code === 0) {
    return { text: `VOLAR: ${name} has no errors; its terminal shows any warnings.`, failed: false };
  }
  return code === 1
    ? { text: `VOLAR: ${name} can't run as it is (exit code 1); its terminal says why.`, failed: true }
    : { text: `VOLAR: Check Sweep File failed (exit code ${code}); its terminal says why.`, failed: true };
}

/** T3218: a file in the answer of `volar/checkFiles` (null: it can't be read). */
export interface CheckedModel {
  readonly uri: string;
  readonly errors: number | null;
  readonly warnings: number | null;
}

/** T3233: the kinds of file that Check All Models marks, by the end of their names: one of them, several. */
const CHECKED_KINDS = [
  [".avl", "model", "models"],
  [".mass", "mass file", "mass files"],
  [".run", "run file", "run files"],
  [".polars", "section polars file", "section polars files"],
  [".sweep.toml", "sweep file", "sweep files"],
] as const;

/** T3233: the glob that finds them all, however their names are capitalized. */
export const CHECKED_FILES = `**/*{${CHECKED_KINDS.map(([end]) =>
  end.replace(/[a-z]/g, (c) => `[${c}${c.toUpperCase()}]`),
).join(",")}}`;

/**
 * T3233: those of the files `uris` that Check All Models marks, sorted: every
 * model and sweep file, and the mass, run and polars files with a model in
 * their folder (another program's `.run` may be anything).
 */
export function filesToCheck(uris: readonly string[]): string[] {
  const folder = (uri: string) => uri.replace(/[^/]*$/, "");
  const models = new Set(uris.filter((u) => /\.avl$/i.test(u)).map(folder));
  return uris.filter((u) => /\.(avl|sweep\.toml)$/i.test(u) || models.has(folder(u))).sort();
}

/** T3218: what Check All Models says about `files`, and whether the Problems panel has marks of them. */
export function checkedModels(files: readonly CheckedModel[]): { text: string; marked: boolean } {
  if (files.length === 0) {
    return { text: "VOLAR: the workspace has no .avl or sweep file.", marked: false };
  }
  const kind = (what: string, of: readonly CheckedModel[]): string[] => {
    const names = of.map((f) => decodeURIComponent(f.uri.replace(/^.*\//, "")));
    const more = names.length > 4 ? ` and ${names.length - 4} more` : "";
    return names.length === 0 ? [] : [`${names.length} ${what} (${names.slice(0, 4).join(", ")}${more})`];
  };
  const broken = files.filter((f) => (f.errors ?? 0) > 0);
  const warned = files.filter((f) => f.errors === 0 && (f.warnings ?? 0) > 0);
  const found = [
    ...kind("with errors", broken),
    ...kind("with warnings", warned),
    ...kind(
      "that can't be read",
      files.filter((f) => f.errors === null),
    ),
  ];
  // T3233: how many of each kind.
  const counts = CHECKED_KINDS.flatMap(([end, one, more]) => {
    const n = files.filter((f) => f.uri.toLowerCase().endsWith(end)).length;
    return n === 0 ? [] : [`${n} ${n === 1 ? one : more}`];
  });
  const count = [counts.slice(0, -1).join(", "), ...counts.slice(-1)].filter((s) => s !== "").join(" and ");
  return {
    text: `VOLAR: checked ${count}: ${found.length === 0 ? "no errors or warnings" : found.join(", ")}.`,
    marked: broken.length + warned.length > 0,
  };
}

/** T2809: the terminal line that writes the models of the sweep file `file` into `folder`, over others with `replace`. */
export function modelsCommand(file: string, folder: string, shell: Shell, replace = false): string {
  return `volar sweep ${quoted(file, shell)} --models ${quoted(folder, shell)}${replace ? " --force" : ""}`;
}

/** T2809: the list of the points `volar sweep --models` writes beside the models. */
export const MODELS_INDEX = "models.csv";

/** T2809: Write Sweep Models' question for a folder that holds models already. */
export const replaceModelsQuestion = (folder: string): string =>
  `VOLAR: ${folder} has a sweep's models already. Replace those of the same names?`;

/** T2809: whether a folder with the files `names` holds a sweep's models. */
export const holdsModels = (names: readonly string[]): boolean =>
  names.some((n) => n === MODELS_INDEX || /^model-\d+\.(avl|mass|run)$/.test(n));

/** T2809: what Write Sweep Models says once `volar sweep --models` ended with the exit code `code`. */
export function modelsDone(file: string, folder: string, code: number): { text: string; failed: boolean } {
  const name = file.replace(/^.*[\\/]/, "");
  return code === 0
    ? {
        text: `VOLAR: the models of ${name} are in ${folder}, and ${MODELS_INDEX} says which point has which.`,
        failed: false,
      }
    : { text: `VOLAR: Write Sweep Models failed (exit code ${code}); its terminal says why.`, failed: true };
}

/**
 * T1721: what Run All Cases says when done, from each case's outcome in
 * order (true: solved): "5 cases run", "5 cases run, 1 failed (case 3)";
 * with `cancelled`, how many ran before the cancel.
 */
export function runAllSummary(solved: readonly boolean[], cases: readonly number[], cancelled = false): string {
  const failed = cases.filter((_, i) => solved[i] === false);
  const ran = `${solved.length} case${solved.length === 1 ? "" : "s"} run`;
  const bad =
    failed.length === 0 ? "" : `, ${failed.length} failed (case${failed.length === 1 ? "" : "s"} ${failed.join(", ")})`;
  return `VOLAR: ${ran}${bad}${cancelled ? ", then cancelled" : ""}.`;
}

/**
 * T1812: the All cases heading's note after a rerun of failed cases: how
 * many of them solved now ("2 of 3 failed cases solved"); "" for none run.
 */
export function rerunNote(solved: readonly boolean[]): string {
  if (solved.length === 0) {
    return "";
  }
  const k = solved.filter((s) => s).length;
  return `${k} of ${solved.length} failed case${solved.length === 1 ? "" : "s"} solved`;
}

/** T1733: what each quantity of the All cases table is, for the Columns... QuickPick. */
export const QUANTITY_NOTES: Readonly<Record<string, string>> = {
  alpha: "angle of attack (deg)",
  beta: "sideslip angle (deg)",
  Mach: "Mach number",
  "pb/2V": "roll rate",
  "qc/2V": "pitch rate",
  "rb/2V": "yaw rate",
  CL: "lift coefficient",
  CD: "drag coefficient",
  CDind: "induced drag",
  CDvis: "viscous (profile) drag",
  CDff: "induced drag in the Trefftz plane",
  CLff: "lift in the Trefftz plane",
  CYff: "side force in the Trefftz plane",
  CX: "body x force",
  CY: "side force",
  CZ: "body z force",
  Cl: "rolling moment",
  Cm: "pitching moment",
  Cn: "yawing moment",
  e: "span efficiency",
  Xnp: "neutral point x",
  "margin %": "static margin, % of Cref",
  "maneuver %": "maneuver margin, % of Cref (blank without a speed)",
  "elevator/g": "degrees of the control named elevator for one g more in a pull-up",
  spiral: "spiral stability, Clb Cnr / Clr Cnb",
  "past Mcr": "strips past their critical Mach number (blank at Mach 0)",
  "CL polars": "lift coefficient of the strips on their section polars, stall included (volar.sectionPolars)",
  "CD polars": "drag coefficient of the strips on their section polars, profile and induced",
  "Cm polars": "pitching moment coefficient of the strips on their section polars",
  "CL/CD polars": "the glide ratio of those two",
};

/**
 * T1733: the Columns... QuickPick's items: every quantity in `all`'s
 * order, with its note, picked when `current` has it.
 */
export function columnItems(
  all: readonly string[],
  current: readonly string[],
): { label: string; description: string; picked: boolean }[] {
  return all.map((q) => ({ label: q, description: QUANTITY_NOTES[q] ?? "", picked: current.includes(q) }));
}

/** T1912: what the Modes table shows besides the eigenvalues (the settings of the same names). */
export interface ModesOptions {
  readonly conditionNumbers: boolean;
  /** `A,IIL`, or empty for no levels. */
  readonly levels: string;
}

/** T1912: Modes Options' first question, the options on now picked. */
export function modesOptionItems(
  now: ModesOptions,
): { label: string; description: string; picked: boolean; key: "conditionNumbers" | "levels" }[] {
  return [
    {
      label: "Condition numbers",
      description: "how much a small change of the model can move each eigenvalue",
      picked: now.conditionNumbers,
      key: "conditionNumbers",
    },
    {
      label: "Flying-quality levels",
      description: `MIL-F-8785C, Level 1 to 3 or worse${now.levels === "" ? "" : ` (now for ${now.levels})`}`,
      picked: now.levels !== "",
      key: "levels",
    },
  ];
}

const CATEGORIES = [
  ["A", "rapid manoeuvring or precise tracking"],
  ["B", "gradual manoeuvres: climb, cruise, descent"],
  ["C", "take-off and landing"],
] as const;
const CLASSES = [
  ["I", "small and light"],
  ["IIL", "medium weight and manoeuvrability, land-based"],
  ["IIC", "medium weight and manoeuvrability, carrier-based"],
  ["III", "large and heavy"],
  ["IV", "highly manoeuvrable"],
] as const;

/** T1912: the levels' flight phase category (`part` 0) or airplane class (1) to pick, the one of `levels` first. */
export function levelItems(part: 0 | 1, levels: string): { label: string; description: string; value: string }[] {
  const now = levels.split(",")[part];
  const all = (part === 0 ? CATEGORIES : CLASSES).map(([value, description]) => ({
    label: `${part === 0 ? "Category" : "Class"} ${value}`,
    description: value === now ? `${description} (now)` : description,
    value,
  }));
  return [...all.filter((x) => x.value === now), ...all.filter((x) => x.value !== now)];
}

/**
 * T1733: the columns picked, in the order the current setting has them,
 * new ones after in `all`'s order.
 */
export function pickedColumns(all: readonly string[], current: readonly string[], picked: readonly string[]): string[] {
  const kept = current.filter((q) => picked.includes(q));
  return [...kept, ...all.filter((q) => picked.includes(q) && !kept.includes(q))];
}

/**
 * T1823: what Stop Running Cases says when Run Case, Trim or Show Modes
 * runs wait in the queue: only Run All Cases stops, they still follow.
 */
export function stopNote(queued: number): string | undefined {
  if (queued <= 0) {
    return undefined;
  }
  return `VOLAR: Run All Cases stops after the case that runs; ${queued} queued run${queued === 1 ? " still follows" : "s still follow"}.`;
}
