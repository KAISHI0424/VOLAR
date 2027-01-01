// The extension's settings (T131, `volar.*` in package.json): read with a
// fallback to the default for a missing or invalid value. Free of the
// vscode module so unit tests can load it.

export type ColourMap = "rainbow" | "blue-white-red";
export type NumberFormat = "avl" | "significant";
/** T1665: how the results panel writes a change: the difference itself, or in percent of the other value. */
export type DifferenceMode = "absolute" | "relative";

/**
 * T1732: the quantities the All cases table can show, from each run's
 * flight state, its totals, or (Xnp, margin %, maneuver %, elevator/g, spiral) its derivatives.
 */
export const ALL_CASES_QUANTITIES = [
  "alpha",
  "beta",
  "Mach",
  "pb/2V",
  "qc/2V",
  "rb/2V",
  "CL",
  "CD",
  "CDind",
  "CDvis",
  "CDff",
  "CLff",
  "CYff",
  "CX",
  "CY",
  "CZ",
  "Cl",
  "Cm",
  "Cn",
  "e",
  "Xnp",
  "margin %",
  "maneuver %",
  "elevator/g",
  "spiral",
  "past Mcr",
  "CL polars",
  "CD polars",
  "Cm polars",
  "CL/CD polars",
] as const;

/** T3179: AVL's force options that runs can take (`volar solve --trailing-legs` and so on). */
export const FORCE_OPTIONS = ["trailing-legs", "no-profile-drag", "body-velocity"] as const;

export interface Settings {
  /** Run case Run Case runs without asking (from 1); 0 asks. */
  readonly defaultRunCase: number;
  /** Re-run the results panel's case on save (T121). */
  readonly autoRun: boolean;
  /** The 3D view's colour map (T138). */
  readonly colourMap: ColourMap;
  /** Numbers in the results panel: AVL's fixed decimals, or 6 significant digits. */
  readonly numberFormat: NumberFormat;
  /** T1665: changes as differences or percentages. */
  readonly differences: DifferenceMode;
  /** T1732: the All cases table's quantity columns, in order. */
  readonly allCasesColumns: readonly string[];
  /** T1907: the MIL-F-8785C category and class for the modes' levels (`A,IIL`); empty: none. */
  readonly levels: string;
  /** T1890: the Modes table's condition-number column (`volar modes --conditions`). */
  readonly conditionNumbers: boolean;
  /** T2565: the thickness Export STL gives flat surfaces (`volar stl --flat-thickness`); 0 leaves them out. */
  readonly stlFlatThickness: number;
  /** T2944: Korn's technology factor of the strips' critical Mach numbers (`--kappa`). */
  readonly technologyFactor: number;
  /** T3002: runs read the section polars of a NAME.polars beside NAME.avl (`--polars`). */
  readonly sectionPolars: boolean;
  /** T3179: the force options of every run, names of FORCE_OPTIONS. */
  readonly forceOptions: readonly string[];
}

/** T1907: a category and class `volar modes --levels` takes (upper case, no spaces). */
export const LEVELS_PATTERN = "^[ABC],(I|IIL|IIC|III|IV)$";

export const DEFAULTS: Settings = {
  defaultRunCase: 0,
  autoRun: true,
  colourMap: "rainbow",
  numberFormat: "avl",
  differences: "absolute",
  allCasesColumns: ["alpha", "CL", "CD", "Cm", "e"],
  levels: "",
  conditionNumbers: false,
  stlFlatThickness: 0,
  technologyFactor: 0.87,
  sectionPolars: false,
  forceOptions: [],
};

/** The settings from `get` (VS Code's `getConfiguration("volar").get`), each checked. */
export function readSettings(get: (key: string) => unknown): Settings {
  const n = get("defaultRunCase");
  const auto = get("autoRun");
  const map = get("colourMap");
  const fmt = get("numberFormat");
  const diff = get("differences");
  // T1732: known names only, each once, in the order given; none: the default.
  const cols = get("allCasesColumns");
  const levels = get("levels");
  const conditions = get("conditionNumbers");
  const flat = get("stlFlatThickness");
  const factor = get("technologyFactor");
  const polars = get("sectionPolars");
  const forces = get("forceOptions");
  const known: readonly string[] = ALL_CASES_QUANTITIES;
  const columns = Array.isArray(cols)
    ? [...new Set(cols.filter((c): c is string => typeof c === "string" && known.includes(c)))]
    : [];
  return {
    defaultRunCase: typeof n === "number" && Number.isInteger(n) && n >= 0 ? n : DEFAULTS.defaultRunCase,
    autoRun: typeof auto === "boolean" ? auto : DEFAULTS.autoRun,
    colourMap: map === "rainbow" || map === "blue-white-red" ? map : DEFAULTS.colourMap,
    numberFormat: fmt === "avl" || fmt === "significant" ? fmt : DEFAULTS.numberFormat,
    differences: diff === "absolute" || diff === "relative" ? diff : DEFAULTS.differences,
    allCasesColumns: columns.length > 0 ? columns : DEFAULTS.allCasesColumns,
    levels: typeof levels === "string" && new RegExp(LEVELS_PATTERN).test(levels) ? levels : DEFAULTS.levels,
    conditionNumbers: typeof conditions === "boolean" ? conditions : DEFAULTS.conditionNumbers,
    stlFlatThickness: typeof flat === "number" && flat >= 0 && flat <= 1 ? flat : DEFAULTS.stlFlatThickness,
    technologyFactor:
      typeof factor === "number" && Number.isFinite(factor) && factor > 0 ? factor : DEFAULTS.technologyFactor,
    sectionPolars: typeof polars === "boolean" ? polars : DEFAULTS.sectionPolars,
    // The names known, each once, in the options' own order.
    forceOptions: Array.isArray(forces) ? FORCE_OPTIONS.filter((f) => forces.includes(f)) : DEFAULTS.forceOptions,
  };
}
