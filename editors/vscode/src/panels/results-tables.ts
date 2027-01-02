// The results panel's tables (T120), built from a `volar/run` answer with
// derivatives: the run case's state and totals as AVL's FT listing shows
// them, and its stability and control derivatives as the ST listing does.
// Free of the vscode module so unit tests can load it.

import {
  placeOf,
  ranForces,
  ranWith,
  runDescription,
  USUAL_FACTOR,
  type RunAnswer,
  type RunOptions,
} from "../commands/report";
import type { DifferenceMode, NumberFormat } from "../settings";
import { avlNumber, spreadsheetCell } from "../numbers";
import { caseName, imageOf, titleApart } from "../tree/nodes";

/**
 * T1674: results of a trimmed run name its targets after the heading, as
 * the run's description words them ("... (trimmed to CL 0.5)"), so its
 * tables, copies and reports are told apart from an untrimmed run's. T3914:
 * with the place a static margin put the center of gravity at.
 */
export function withTargets(r: Results, opts: RunOptions & { answer?: RunAnswer | null }): Results {
  const d = trimmedAs(opts, placeOf(opts.answer));
  return d === undefined ? r : { ...r, heading: `${r.heading} (${d})` };
}

/** T1675: the trim targets of `opts` as "trimmed to CL 0.5", or undefined for none. */
export function trimmedAs(opts: RunOptions, found?: number): string | undefined {
  const d = runDescription(opts, found);
  return d === "solving" ? undefined : d.replace(/^trimming/, "trimmed");
}

/** T2671: a charted line that isn't a strip's Delta Cp: its name, its axes and where its dots' numbers are. */
export interface ChartLine {
  readonly label: string;
  readonly axes: { readonly x: string; readonly y: string };
  /** The table with a row per dot, and the column (from 0) of the line's number in it. */
  readonly stations?: { readonly table: string; readonly column: number };
  /** T3254: the row that each dot is of, where they stand in several tables (a downwash's strips, both halves'). */
  readonly dots?: readonly { readonly table: string; readonly row: number }[];
  /** T3891: the dot (from 0) that the line starts anew at, where the two halves of a surface don't meet. */
  readonly gap?: number;
}

/** One table: a title, column headings and rows of text cells. */
export interface Table {
  readonly title: string;
  readonly columns: readonly string[];
  readonly rows: readonly (readonly string[])[];
  /**
   * T1621: each cell's change since the previous run of the same case
   * ("+0.01234"; blank when unchanged or not a number), when comparing.
   */
  readonly diffs?: readonly (readonly string[])[];
  /** T1632: the panel shows the table folded until it is opened (each surface's strips). */
  readonly folded?: boolean;
  /**
   * T2958: the rows are a surface's strips. AVL numbers strips through the
   * whole airplane, so two runs' are compared by their place on the surface.
   */
  readonly strips?: true;
  /** T1640: each row has a button that animates its mode in the 3D view (the modes table). */
  readonly animated?: true;
  /** T3903: a page to read on, a link of its own under the caption; the copied and the saved tables leave it out. */
  readonly more?: { readonly text: string; readonly url: string };
  /** T3662: the first `text` of the caption picks row `row` (from 0), as a click on it does. */
  readonly captionPick?: { readonly text: string; readonly row: number };
  /** T3662: a click on a cell of column `column` tells it with its row; its tooltip is `note`. A cell "-" has nothing to tell. */
  readonly cellPick?: { readonly column: number; readonly note: string };
  /** T1637: per row, the title of the table its first cell opens (the Strips and modes tables). */
  readonly links?: readonly (string | null)[];
  /**
   * T1699: per row, the points a click on it charts ([x/c, Delta Cp] for
   * each vortex of the Delta Cp tables' strips, when the run gives x/c;
   * T2671: [2y/Bref, load] of a shear curve's stations; T3254: [2y/Bref,
   * degrees] of a downwash source's strips), or null for none.
   */
  readonly points?: readonly (readonly (readonly [number, number])[] | null)[];
  /** T2906: per row, the points of the same row of the run compared with, or null for none. */
  readonly was?: Table["points"];
  /** T3650: per row, the pressures of the strip's two sides ([x/c, Cp] pairs), or null for none. */
  readonly sides?: readonly (Sides | null)[];
  /**
   * T2974: the rows (by their index in `rows`) that differ from the run
   * compared with beyond what `diffs` holds: it has no such row, or a cell
   * that is a number in one run only or other text; only when there are any.
   */
  readonly unlike?: readonly number[];
  /** T2671: per row, what its chart's line is when it isn't a strip's Delta Cp against x/c. */
  readonly charts?: readonly ChartLine[];
  /** T1726: a click on a column heading sorts the rows by that column's numbers (the All cases table). */
  readonly sortable?: boolean;
  /** T1912: the heading has an Options... button (the modes table's). */
  readonly optionsButton?: true;
  /** T3882: and a New mass file button: the model has none, so its modes lack the air's apparent mass. */
  readonly massButton?: true;
  /** T1733: the heading has a Columns... button (the All cases table's quantities). */
  readonly columnsButton?: boolean;
  /**
   * T1797: per row, the text a hover on it shows (a failed case's whole
   * error in the All cases table), or null; only when some row has one.
   */
  readonly notes?: readonly (string | null)[];
  /**
   * T1995: when set, the copies and the report list the rows' notes after
   * the caption under this heading, one "first cell: note" line per noted
   * row (the modes table's "Levels judged by").
   */
  readonly notesHeading?: string;
  /**
   * T1734: a last row the panel shows under the others, which is none of
   * them (not sorted, filtered, clicked, copied or saved): the All cases
   * table's lowest and highest numbers.
   */
  readonly footer?: readonly string[];
  /**
   * T2739: per cell of the footer, the rows its lowest and highest number
   * stand in (by their index in `rows`), which a click on the cell marks
   * (T2745: ▼ at the lowest numbers, ▲ at the highest), and the text a
   * hover on it shows; null where the cell names no spread.
   */
  readonly footerRows?: readonly RangeCases[];
  /** T1904: lines the panel shows under the table (the modes table's missing names; T1910: the short period's pair level). */
  readonly caption?: string;
}

/** T2739: the rows of a range's lowest and highest number, and the text naming their cases; null for no spread. */
export type RangeCases = {
  readonly low: readonly number[];
  readonly high: readonly number[];
  readonly note: string;
} | null;

/** What the panel shows for one answer. */
export interface Results {
  /** "Plane Vanilla, run case 1: -unnamed-" */
  readonly heading: string;
  readonly tables: readonly Table[];
  /** The error output, if any (shown above the tables). */
  readonly error: string | null;
  /** The editor had unsaved changes: the saved file was solved. */
  readonly stale: boolean;
  /** T1642: the differences are from this other run case of the file (not the previous run). */
  readonly comparedWith?: number;
  /** T2901: that case's file, by its name, when it isn't the shown run's; T2961: "b.avl with a.run" flies a.avl's case. */
  readonly comparedFile?: string;
  /** T1675: that case was trimmed to the shown run's targets ("trimmed to CL 0.5"). */
  readonly comparedAs?: string;
  /** T2893: that a comparison is still being solved, or why there is none ({@link comparingLine}, {@link notComparedLine}). */
  readonly comparing?: string;
  /** T2952: the technology factor of the strip tables' critical Mach numbers, when they have them. */
  readonly technologyFactor?: number;
  /** T1621: the tables carry differences from the previous run. */
  readonly compared?: boolean;
  /** T1636: the differences are from a pinned baseline run. */
  readonly pinned?: boolean;
  /** T3375: the differences of the All cases table are from the run cases of this other file, by its name. */
  readonly comparedAll?: string;
  /** T1723: the All cases table's file (a click on a row runs its case). */
  readonly allCasesOf?: string;
  /** T3156: the saved file (its URI) these numbers are read from: no run to pin, compare or plot. */
  readonly savedIn?: string;
  /** T1818: the run's JSON answer can be saved (Save JSON). */
  readonly json?: boolean;
  /** T3298: the run case has no modes only because of another one: a button finds them by itself. */
  readonly alone?: boolean;
  /** T3271: the run has modes, which can be saved as AVL's eigenvalue file. */
  readonly modes?: boolean;
}

type Json = Record<string, unknown>;

/** A number in the panel's format (T131): AVL's `F` format, or 6 significant digits. */
export function formatNumber(v: unknown, d: number, format: NumberFormat): string {
  if (format === "significant" && typeof v === "number") {
    return v.toPrecision(6);
  }
  return avlNumber(v, d);
}

const obj = (v: unknown): Json => (typeof v === "object" && v !== null ? (v as Json) : {});

/** T3859: below this share of the greatest number beside it, a number is what the sums left of a zero. */
const ROUND_OFF = 1e-12;

/**
 * T3859: the members `keys` of each of `rows`, a number below
 * {@link ROUND_OFF} of the greatest of all of them as 0. A derivative that is
 * zero by symmetry comes out as 1e-17 or so, which 6 significant digits would
 * show like any other. The span efficiency `e` is no measure: it is a ratio,
 * and grows without limit where the lift goes to zero.
 */
function withoutRoundOff(rows: readonly Json[], keys: readonly string[]): Json[] {
  const size = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? Math.abs(v) : 0);
  const measures = keys.filter((k) => k !== "e");
  const least = ROUND_OFF * Math.max(0, ...rows.flatMap((o) => measures.map((k) => size(o[k]))));
  const kept = (v: unknown) => (v !== 0 && typeof v === "number" && Math.abs(v) < least ? 0 : v);
  return rows.map((o) => Object.fromEntries(keys.filter((k) => k in o).map((k) => [k, kept(o[k])])));
}

/**
 * T3861: `parts` (surfaces) with the numbers `keys` of each of their lists
 * `list` (strips, stations) without round-off, each measured by the greatest
 * of its own key on any of the parts: a fin's whole column is round-off in
 * straight flight.
 */
function listsWithoutRoundOff(parts: readonly Json[], list: string, keys: readonly string[]): Json[] {
  const of = (f: Json) => (Array.isArray(f[list]) ? (f[list] as Json[]) : []);
  const columns = keys.map((k) => withoutRoundOff(parts.flatMap(of), [k]));
  let at = 0;
  return parts.map((f) => {
    const rows = of(f).map((s) => {
      const row = Object.assign({}, s, ...columns.map((c) => c[at])) as Json;
      at += 1;
      return row;
    });
    return Array.isArray(f[list]) ? { ...f, [list]: rows } : f;
  });
}

/** Two-column rows `[name, value]` for `keys` of `o` (`[label, key]` pairs). */
function pairs(o: Json, keys: readonly (readonly [string, string])[], d: number, format: NumberFormat): string[][] {
  const [shown] = withoutRoundOff(
    [o],
    keys.map(([, k]) => k),
  );
  return keys.filter(([, k]) => k in o).map(([label, k]) => [label, formatNumber(shown[k], d, format)]);
}

/** FT's totals, in its order. */
const TOTALS: readonly (readonly [string, string])[] = [
  ["CXtot", "CX"],
  ["CYtot", "CY"],
  ["CZtot", "CZ"],
  ["Cltot", "Cl"],
  ["Cmtot", "Cm"],
  ["Cntot", "Cn"],
  ["Cl'tot", "Cl'"],
  ["Cn'tot", "Cn'"],
  ["CLtot", "CL"],
  ["CDtot", "CD"],
  ["CDvis", "CDvis"],
  ["CDind", "CDind"],
  ["CLff", "CLff"],
  ["CDff", "CDff"],
  ["CYff", "CYff"],
  ["e", "e"],
];

/**
 * T3702: why the near field's lift of run case `c` is more than one percent
 * off the wake's, for a hover on both; null where it is not, or where the case
 * doesn't tell. The two causes are docs/stall.md's (T3000), and a run with the
 * trailing legs' forces (`legs`) has others.
 */
function liftGap(c: Json, legs: boolean): string | null {
  const [t, alpha] = [obj(c.totals), obj(c.state).alpha];
  const [near, wake, drag] = [t.CL, t.CLff, t.CDff];
  if (legs || ![near, wake, drag, alpha].every((v) => typeof v === "number" && Number.isFinite(v)) || wake === 0) {
    return null;
  }
  const gap = Number(near) - Number(wake);
  const percent = (100 * gap) / Math.abs(Number(wake));
  if (Math.abs(percent) <= 1) {
    return null;
  }
  const along = 0 - Number(drag) * Math.sin((Number(alpha) * Math.PI) / 180);
  const part = (v: number) => `${v < 0 ? "-" : "+"}${Math.abs(v).toFixed(4)}`;
  return (
    `CLtot, from the forces on the vortices, is ${part(gap)} (${Math.abs(percent).toFixed(1)} %) off CLff, from the wake: ` +
    `${part(along)} as AVL's wake leaves along the airplane's axis and not along the wind (-CDff sin(alpha)), ` +
    `and ${part(gap - along)} from the vortices' own flow where a surface bends or is swept. ` +
    "docs/stall.md has the numbers of the samples."
  );
}

const STATE: readonly (readonly [string, string])[] = [
  ["Alpha", "alpha"],
  ["Beta", "beta"],
  ["Mach", "Mach"],
  ["pb/2V", "pb/2V"],
  ["qc/2V", "qc/2V"],
  ["rb/2V", "rb/2V"],
  ["p'b/2V", "p'b/2V"],
  ["r'b/2V", "r'b/2V"],
];

/** ST's force and moment rows and its state columns. */
const COEFFICIENTS = ["CL", "CD", "CY", "Cl", "Cm", "Cn"] as const;
const RATES = [
  ["alpha", "a"],
  ["beta", "b"],
  ["roll rate p", "p"],
  ["pitch rate q", "q"],
  ["yaw rate r", "r"],
] as const;
const CONTROL_COLUMNS = ["CL", "CD", "CY", "Cl", "Cm", "Cn", "CDff", "e"] as const;

/** T3786: the title of the table of what each design variable changes. */
export const DESIGN_DERIVATIVES = "Design variable derivatives (ST, per unit)";

/**
 * The rows of the control derivatives table, or (T3786) of the design
 * variables' one. T3778: with both symmetry planes
 * on, AVL lists wrong slopes of `CDff` and `e`; `own` are the right ones
 * (`volar derivs --trefftz-slopes`), a caption says so and each row's hover has
 * what AVL lists.
 */
function controlRows(
  controls: readonly Json[],
  own: unknown,
  num: (x: unknown, d: number) => string,
): Pick<Table, "rows" | "caption" | "notes"> {
  const right = Array.isArray(own) && own.length === controls.length ? (own as Json[]) : null;
  const shown = withoutRoundOff(
    controls.map((k, i) => ({ ...k, ...(right === null ? {} : { CDff: right[i].CDff, e: right[i].e }) })),
    CONTROL_COLUMNS,
  );
  const rows = controls.map((k, i) => [String(k.name), ...CONTROL_COLUMNS.map((s) => num(shown[i][s], 6))]);
  return right === null
    ? { rows }
    : {
        rows,
        caption:
          "CDff and e: the slopes as the two really change. With both symmetry planes on AVL's listing has " +
          "others, which a hover on a row shows (docs/ground-effect.md).",
        notes: controls.map((k) => `AVL lists CDff ${num(k.CDff, 6)} and e ${num(k.e, 6)}`),
      };
}

/** T1626: the title of surface `name`'s strip table (a strip node scrolls to its row). */
export function stripTableTitle(name: string): string {
  return `Strips: ${name}`;
}

/** T1694: the folded table of surface `name`'s Delta Cp, strips by chordwise vortices. */
export function dcpTableTitle(name: string): string {
  return `Delta Cp: ${name}`;
}

/** T3651: the folded table of surface `name`'s strips on their section polars. */
export function stallTableTitle(name: string): string {
  return `Stall margins: ${name}`;
}

/**
 * T1657, T1695: the surface (index into `names`) whose strips the table
 * titled `title` lists a row each of: its Strips, (T1695) Delta Cp or
 * (T3651) stall margins table; -1 for any other table.
 */
export function stripTableSurface(title: string, names: readonly string[]): number {
  return names.findIndex((n) => [stripTableTitle(n), dcpTableTitle(n), stallTableTitle(n)].includes(title));
}

/**
 * T1657: the strip (surface and strip, from 0) that row `row` of the table
 * titled `title` is of, in a run whose surfaces have the names and counts
 * of strips `surfaces`; null for none. T2891: the shear stations have a row
 * per strip between those of the root and the tip.
 */
export function stripOfRow(
  title: string,
  row: number,
  surfaces: readonly { readonly name: string; readonly strips: number }[],
): { surface: number; strip: number } | null {
  const station = surfaces.findIndex((f) => shearTableTitle(f.name) === title);
  const surface =
    station >= 0
      ? station
      : stripTableSurface(
          title,
          surfaces.map((f) => f.name),
        );
  const strip = station >= 0 ? row - 1 : row;
  return surface < 0 || strip < 0 || strip >= surfaces[surface].strips ? null : { surface, strip };
}

/**
 * T1696: the table a 3D panel click on a strip of surface `name` scrolls
 * to: its Delta Cp table while the 3D panel colours by Delta Cp
 * (`quantity` "dcp") and the results hold that table (`titles`), else its
 * Strips table.
 */
export function pickedTableTitle(name: string, quantity: string | undefined, titles: readonly string[]): string {
  return quantity === "dcp" && titles.includes(dcpTableTitle(name)) ? dcpTableTitle(name) : stripTableTitle(name);
}

/**
 * T1698: the headings of a Delta Cp table's `n` vortex columns: "x/c" and
 * the first strip's place of each vortex (`xc`, the run's `x_c`) to 3
 * decimals, or the vortex's number from 1 where that is missing.
 */
export function dcpColumns(xc: unknown, n: number): string[] {
  return Array.from({ length: n }, (_, i) => {
    const x = Array.isArray(xc) ? xc[i] : undefined;
    return typeof x === "number" && Number.isFinite(x) ? `x/c ${x.toFixed(3)}` : String(i + 1);
  });
}

/** T1699: a strip's [x/c, Delta Cp] pairs, those whose both numbers are finite. */
export function dcpPoints(strip: Json): [number, number][] {
  const xc = Array.isArray(strip.x_c) ? (strip.x_c as unknown[]) : [];
  const dcp = Array.isArray(strip.dcp) ? (strip.dcp as unknown[]) : [];
  const out: [number, number][] = [];
  xc.forEach((x, i) => {
    const y = dcp[i];
    if (typeof x === "number" && typeof y === "number" && Number.isFinite(x) && Number.isFinite(y)) {
      out.push([x, y]);
    }
  });
  return out;
}

/** T3650: a strip's pressures: [x/c, Cp] of each vortex, on each side. */
export interface Sides {
  readonly upper: readonly (readonly [number, number])[];
  readonly lower: readonly (readonly [number, number])[];
}

/** T3650: strip `strip`'s pressures (the run's `pressure`), or null where a number is missing. */
export function sidesOf(strip: Json): Sides | null {
  const xc = Array.isArray(strip.x_c) ? (strip.x_c as unknown[]) : [];
  const pairs = (cp: unknown): [number, number][] =>
    Array.isArray(cp) && cp.length === xc.length
      ? xc.flatMap((x, i): [number, number][] =>
          typeof x === "number" && Number.isFinite(x) && typeof cp[i] === "number" && Number.isFinite(cp[i])
            ? [[x, cp[i] as number]]
            : [],
        )
      : [];
  const both = { upper: pairs(obj(strip.pressure).upper), lower: pairs(obj(strip.pressure).lower) };
  return xc.length > 0 && both.upper.length === xc.length && both.lower.length === xc.length ? both : null;
}

/** T3651: whole numbers as a list with its runs: 3, 4, 5, 9 is "3-5, 9". */
export function numberRuns(xs: readonly number[]): string {
  const runs: [number, number][] = [];
  for (const x of xs) {
    const last = runs.at(-1);
    if (last !== undefined && x === last[1] + 1) {
      last[1] = x;
    } else {
      runs.push([x, x]);
    }
  }
  return runs.map(([a, b]) => (a === b ? `${a}` : `${a}-${b}`)).join(", ");
}

/** T3651: the columns of a stall margins table and their keys: `volar solve --decamber`'s block (docs/decambering.md). */
const STALL_COLUMNS = [
  ["cl on the polar", "cl", 4],
  ["cd", "cd", 5],
  ["camber change", "decambering", 3],
  ["alpha eff", "alpha_eff", 3],
  ["alpha stall", "alpha_stall", 3],
  ["margin", "margin", 3],
] as const;

/**
 * T3662: the strip (surface and strip, from 0) nearest to its section's stall,
 * or furthest past it, by the answer's `decambered`; null without polars.
 */
export function leastMarginStrip(answer: RunAnswer | null | undefined): { surface: number; strip: number } | null {
  const c = obj((obj(answer?.result).cases as unknown[] | undefined)?.[0]);
  const strips = obj(answer?.decambered).strips;
  const margins = new Map((Array.isArray(strips) ? (strips as Json[]) : []).map((s) => [s.strip, s.margin]));
  let least: { surface: number; strip: number; margin: number } | null = null;
  for (const [surface, f] of (Array.isArray(c.surfaces) ? (c.surfaces as Json[]) : []).entries()) {
    for (const [strip, t] of (Array.isArray(f.strips) ? (f.strips as Json[]) : []).entries()) {
      const margin = margins.get(t.number);
      if (typeof margin === "number" && (least === null || margin < least.margin)) {
        least = { surface, strip, margin };
      }
    }
  }
  return least === null ? null : { surface: least.surface, strip: least.strip };
}

/**
 * T3651: for each surface with section polars, its strips decambered onto
 * them (`d`, the answer's `decambered`), beside the lattice's cl; none
 * without polars. The caption says how many are past their largest lift.
 * T3658: `madeUp`, the answer's `madeUpPolars`, says from which angles polars
 * that ended too early are made up; a column marks the strips that see such an
 * angle.
 */
function stallTables(
  { decambered: d, madeUpPolars: madeUp }: Pick<RunAnswer, "decambered" | "madeUpPolars">,
  surfaces: readonly Json[],
  CL: unknown,
  num: (v: unknown, d: number) => string,
): Table[] {
  const on = obj(d);
  const up = Array.isArray(on.made_up) ? new Set<unknown>(on.made_up) : null;
  const rows = new Map((Array.isArray(on.strips) ? (on.strips as Json[]) : []).map((s) => [s.strip, s]));
  const stalled = new Set<unknown>(Array.isArray(on.stalled) ? on.stalled : []);
  return surfaces.flatMap((f): Table[] => {
    const strips = Array.isArray(f.strips) ? (f.strips as Json[]) : [];
    const of = strips.map((t) => obj(rows.get(t.number)));
    const margins = of.flatMap((s) =>
      typeof s.margin === "number" ? [{ strip: Number(s.strip), margin: s.margin }] : [],
    );
    if (margins.length === 0) {
      return [];
    }
    const past = strips.flatMap((t) => (stalled.has(t.number) ? [Number(t.number)] : []));
    const least = margins.reduce((a, b) => (b.margin < a.margin ? b : a));
    return [
      {
        title: stallTableTitle(String(f.name)),
        columns: [
          "j",
          "cl (lattice)",
          ...STALL_COLUMNS.map(([l]) => l),
          "stalled",
          ...(up === null ? [] : ["made up"]),
        ],
        rows: strips.map((t, k) => [
          String(t.number ?? k + 1),
          num(t.cl, 4),
          ...STALL_COLUMNS.map(([, key, digits]) => (typeof of[k][key] === "number" ? num(of[k][key], digits) : "-")),
          stalled.has(t.number) ? "yes" : "",
          ...(up === null ? [] : [up.has(t.number) ? "yes" : ""]),
        ]),
        folded: true,
        strips: true,
        caption: [
          past.length > 0
            ? `${past.length} of ${strips.length} strips past their section's largest lift: ${numberRuns(past)}; the least margin is ${num(least.margin, 3).trim()} deg, on strip ${least.strip}`
            : `No strip stalls; the smallest margin is ${num(least.margin, 3).trim()} deg, on strip ${least.strip}`,
          `The strips on their section polars give the airplane CL ${num(on.CL, 4).trim()}, where the other tables, the lattice's, have ${num(CL, 4).trim()} (volar solve --decamber${up === null ? "" : " --extend-polars"}; angles in degrees)`,
          ...(madeUp === undefined ? [] : [`Polars that end too early for this state are carried on: ${madeUp}`]),
        ].join("\n"),
        captionPick: { text: `strip ${least.strip}`, row: strips.findIndex((t) => t.number === least.strip) },
      },
    ];
  });
}

/** AVL's FS listing columns: label and `volar solve --json` key. */
const STRIP_COLUMNS = [
  ["Xle", "Xle"],
  ["Yle", "Yle"],
  ["Zle", "Zle"],
  ["Chord", "chord"],
  ["Area", "area"],
  ["c cl", "c_cl"],
  ["ai", "ai"],
  ["cl norm", "cl_norm"],
  ["cl", "cl"],
  ["cd", "cd"],
  ["cdv", "cdv"],
  ["cm c/4", "cm_c4"],
  ["cm LE", "cm_LE"],
  ["C.P.x/c", "xcp"],
] as const;

/** T2676: what `volar solve --critical-mach` adds to a strip table, for a run at a Mach number above 0. */
const CRITICAL_COLUMNS = ["Mcr", "critical"] as const;

/** T2676: the strips (from 1) of case `c` past their critical Mach number and those near it; null for a run that doesn't say, or at Mach 0. */
function criticalStrips(c: Json): { past: ReadonlySet<unknown>; near: ReadonlySet<unknown> } | null {
  const mach = (c.state as Json | undefined)?.Mach;
  const [past, near] = [c.critical_mach_strips, c.near_critical_strips];
  return typeof mach === "number" && mach > 0 && Array.isArray(past) && Array.isArray(near)
    ? { past: new Set(past), near: new Set(near) }
    : null;
}

/**
 * T2944: the caption of a table with critical Mach numbers, when a run's
 * technology factor (`kappa`s, one per run) isn't the usual 0.87.
 */
function factorCaption(kappas: readonly unknown[]): { caption?: string } {
  const all = [...new Set(kappas.filter((k): k is number => typeof k === "number"))].sort((a, b) => a - b);
  return all.every((k) => k === USUAL_FACTOR)
    ? {}
    : { caption: `Critical Mach numbers for technology factor ${all.join(" and ")} (volar.technologyFactor)` };
}

/** T3003: the strip tables' column that says where each strip's profile drag comes from, for a run with section polars. */
export const DRAG_FROM = "drag from";

/**
 * T3003: the word for a strip's `drag_source` (`volar solve --polars --json`): a section "polar", its "CDCL"
 * line where no polar covers it, or "none"; "" from a program that doesn't say.
 */
function dragFrom(source: unknown): string {
  return source === "polar" ? "polar" : source === "cdcl" ? "CDCL" : source === null ? "none" : "";
}

/**
 * T3111: per surface of a run, the text for one without vortex elements
 * (`chordwise` 0), whose loads are all 0: the words of `volar check` and the
 * 3D view (`volar_geom::input::EmptySurfaces`), an image's naming the
 * surface of the file; null for a surface with elements, or from a program
 * that doesn't say.
 */
export function emptyNotes(surfaces: readonly Json[]): (string | null)[] {
  const all = surfaces.every((f) => f.chordwise === 0);
  return surfaces.map((f, i) =>
    f.chordwise !== 0
      ? null
      : all
        ? "no surface has vortex elements (Nchordwise is 0): the surfaces carry no load and the far field is NaN, as in AVL"
        : `surface \`${imageOf(surfaces, i) ?? String(f.name)}\` has no vortex elements (Nchordwise is below 1): it carries no load, as in AVL`,
  );
}

/** T2944, T3111: a table's caption of those lines of `parts` that are there, each once. */
function captionOf(parts: readonly (string | null | undefined)[]): { caption?: string } {
  const lines = [...new Set(parts.filter((p) => typeof p === "string"))];
  return lines.length === 0 ? {} : { caption: lines.join("\n") };
}

/** T1632: the title of the table with a row per surface, above the folded strip tables. */
export const STRIPS_TABLE = "Strips";

/** T1907: a mode's MIL-F-8785C level as `volar modes --table` writes it ("1", "2", "3", "worse"; "-" for none). */
export function levelLabel(level: unknown): string {
  const n: Record<string, string> = { one: "1", two: "2", three: "3", worse: "worse" };
  return typeof level === "string" ? (n[level] ?? level) : "-";
}

/**
 * T1989: what each level means, by `levelLabel`'s text, in the words of the
 * sweep summary's LEVEL_WORDS (media/sweep-form.js; `volar_aero::sweep::LEVEL_WORDS`).
 */
export const LEVEL_MEANINGS: Readonly<Record<string, string>> = {
  "1": "satisfactory",
  "2": "acceptable",
  "3": "controllable",
  worse: "worse than Level 3",
};

/**
 * T1917: the MIL-F-8785C requirement each named mode's level is judged by
 * (`volar_dyn::hq::requirement`, whose test pins the same words).
 */
export const MODE_REQUIREMENTS: Readonly<Record<string, string>> = {
  short_period: "MIL-F-8785C 3.2.2.1.2, Table IV: short-period damping ratio",
  phugoid: "MIL-F-8785C 3.2.1.2: phugoid damping ratio (unstable: time to double)",
  dutch_roll: "MIL-F-8785C 3.3.1.1, Table VI: Dutch roll damping ratio, damping times frequency and frequency",
  roll: "MIL-F-8785C 3.3.1.2, Table VII: roll mode time constant",
  spiral: "MIL-F-8785C 3.3.1.3, Table VIII: spiral time to double amplitude",
  roll_spiral: "MIL-F-8785C 3.3.1.4: coupled roll-spiral damping times frequency (none in Category A)",
};

/**
 * T1917: a modes table row's hover with levels: "level 2 (acceptable) by MIL-F-8785C ...";
 * null for an unnamed mode. T1994: the mode's own `requirement` (the modes
 * JSON's, T1993) wins; the table serves an older volar. T2356: so do its
 * `level_words` (T2238) over LEVEL_MEANINGS. T2747: `judged`, the number the
 * level was judged by ([`judgedNumber`]), stands before the requirement.
 */
export function levelNote(
  name: unknown,
  level: unknown,
  requirement?: unknown,
  levelWords?: unknown,
  judged: string | null = null,
): string | null {
  const req =
    typeof requirement === "string" && requirement !== ""
      ? requirement
      : typeof name === "string"
        ? MODE_REQUIREMENTS[name]
        : undefined;
  if (req === undefined || typeof level !== "string") {
    return null;
  }
  // T1989: and what the level means: "level 2 (acceptable) by ...".
  const label = levelLabel(level);
  const meaning = typeof levelWords === "string" && levelWords !== "" ? levelWords : LEVEL_MEANINGS[label];
  const number = judged === null ? "" : `, ${judged},`;
  return `level ${label}${meaning === undefined ? "" : ` (${meaning})`}${number} by ${req}`;
}

/**
 * T2747: the number a roll, spiral or phugoid mode's level is judged by, in
 * the words of `volar modes --table --levels` (T2746), the numbers as `text`
 * writes them; null for the other modes, whose notes stand under the table.
 */
export function judgedNumber(mode: Json, text: (x: number) => string): string | null {
  const double = typeof mode.time_to_double === "number" ? `time to double ${text(mode.time_to_double)} s` : null;
  switch (mode.name) {
    case "roll":
      // T2749: the JSON's own; an older volar gives none.
      if (typeof mode.time_constant === "number") {
        return `time constant ${text(mode.time_constant)} s`;
      }
      return typeof mode.time_to_half === "number"
        ? `time constant ${text(mode.time_to_half / Math.LN2)} s`
        : "no time constant (it does not decay)";
    case "spiral":
      return double ?? "no time to double (it does not grow)";
    case "roll_spiral":
      return typeof mode.damping_ratio === "number" && typeof mode.natural_frequency === "number"
        ? `damping times frequency ${text(mode.damping_ratio * mode.natural_frequency)} rad/s`
        : null;
    case "phugoid": {
      if (typeof mode.damping_ratio !== "number") {
        return null;
      }
      const zeta = `damping ratio ${text(mode.damping_ratio)}`;
      return double === null ? zeta : `${zeta}, ${double}`;
    }
    default:
      return null;
  }
}

/**
 * T1904: the note `volar modes --table` prints when no mode is named
 * phugoid or spiral (the motions couple, as in a banked turn), or null.
 */
export function missingModesNote(modes: readonly { name?: unknown }[]): string | null {
  // T3048: a spiral joined to the roll mode is named.
  const named = (n: string) => modes.some((k) => k.name === n || (n === "spiral" && k.name === "roll_spiral"));
  const missing = ["phugoid", "spiral"].filter((n) => !named(n));
  return missing.length === 0
    ? null
    : `no mode named ${missing.join(" or ")} (see docs/dynamics.md, "Names in a banked turn")`;
}

/**
 * T3784: the notes of a run case with two or more oscillations of one name, as
 * `volar modes --table` prints them (`same_name` of its answer, which an older
 * `volar` lacks).
 */
export function sameNameNotes(same: unknown): string[] {
  const notes = Array.isArray(same) ? same.map((s) => obj(s).note) : [];
  return notes.filter((n): n is string => typeof n === "string");
}

/**
 * T3131: the note `volar modes` prints for a model without a mass file, whose
 * `no_apparent_mass` its JSON then holds.
 */
export const NO_APPARENT_MASS =
  "no .mass file was read, so the air's apparent mass is left out, as in AVL (any mass file adds it: see docs/dynamics.md)";

/**
 * T3758: the note `volar modes` prints where the vortex cores of a wake move the
 * neutral point (`moved_by_cores` in its JSON), or null. The case is named where
 * it is not `run`, the table's own.
 */
export function coresNote(run: unknown, moved: unknown): string | null {
  const m = obj(moved);
  const { neutral_point: withCores, without_cores: without, shift } = m;
  if (typeof withCores !== "number" || typeof without !== "number" || typeof shift !== "number") {
    return null;
  }
  const pairs = (Array.isArray(m.pairs) ? (m.pairs as Json[]) : []).map(
    (p) => `${String(p.downstream)} inside the vortex cores of ${String(p.upstream)}'s wake`,
  );
  const of = m.case === run ? "" : `run case ${String(m.case)}: `;
  const way = shift < 0 ? "forward" : "aft";
  return (
    `${of}${pairs.join(", ")}: they move the neutral point ${(100 * Math.abs(shift)).toFixed(1)} % of Cref ${way} ` +
    `(Xnp ${withCores.toFixed(6)}, without them ${without.toFixed(6)}), and the short period with it; ` +
    "see volar derivs --wake-cores"
  );
}

/** `a, b and c`. */
const listed = (all: readonly string[]): string =>
  all.length < 2 ? all.join("") : `${all.slice(0, -1).join(", ")} and ${all[all.length - 1]}`;

/**
 * T3967: a line for each group of surfaces that meet at their ends but stand
 * in different components (`split_wings` of the solution), which AVL's vortex
 * cores weaken: the note of `volar check`, whose quick fix joins them.
 */
export function splitNotes(splits: unknown): string[] {
  return (Array.isArray(splits) ? (splits as Json[]) : []).flatMap((s) =>
    Array.isArray(s.surfaces) && Array.isArray(s.components) && typeof s.component === "number"
      ? [
          `${listed(s.surfaces.map(String))} meet at their ends but stand in components ` +
            `${listed(s.components.map(String))}, so AVL's vortex cores weaken what they do to each other there; ` +
            `COMPONENT ${s.component} in each joins them (the note in the .avl file's editor has a quick fix).`,
        ]
      : [],
  );
}

/**
 * T4059: a line for each doubt on the model's `Sref` and `Bref`
 * (`reference_doubts` of the solution), by which every coefficient is divided.
 */
export function sizeNotes(doubts: unknown): string[] {
  return (Array.isArray(doubts) ? (doubts as Json[]) : []).flatMap((d) =>
    typeof d.message === "string"
      ? [`${d.message.replaceAll("`", "")} (the mark in the .avl file's editor has a quick fix)`]
      : [],
  );
}

/**
 * T3568: the note `volar modes` prints for a run case whose density or gravity
 * is zero (`zero` in its JSON), or null.
 */
export function zeroNote(run: unknown, zero: unknown): string | null {
  if (!Array.isArray(zero) || zero.length === 0) {
    return null;
  }
  const what = zero.length === 1 ? `${String(zero[0])} is` : `${zero.join(" and its ")} are`;
  return `run case ${String(run)}: its ${what} zero, so this is not how the airplane flies; see ${RUN_PAGE}`;
}

/** T3937: the note `volar modes` prints for a run case whose inertias no solid body has (`odd_inertia`), or null. */
export function inertiaNote(run: unknown, odd: unknown): string | null {
  return typeof odd === "string" && odd !== "" ? `run case ${String(run)}: ${odd}` : null;
}

/** T3903: what to do when a check of a run (mesh, large deflections, critical Mach number) says too much, under each one's table. */
export const THREE_CHECKS: NonNullable<Table["more"]> = {
  text: "If that is too much: three checks before you trust a run",
  url: "https://github.com/KAISHI0424/VOLAR/blob/main/docs/cli-recipes.md#three-checks-before-you-trust-a-run",
};

/** T4040: what a state with stalled strips is good for, under the table that counts them. */
export const PAST_STALL: NonNullable<Table["more"]> = {
  text: "What a state past stall is good for: reading the table of a stall curve",
  url: "https://github.com/KAISHI0424/VOLAR/blob/main/docs/stall.md#reading-the-table",
};

/** The page on run files, as the program's messages name it. */
const RUN_PAGE = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md";

/**
 * T2821: a case's `cg_margin` (`volar modes --cg-margin`) in the words of
 * `volar modes --table`: how far aft the CG can move before the number of
 * unstable modes changes, or that it doesn't (null); null for no line when
 * an older volar gives none.
 */
export function cgMarginNote(margin: unknown, text: (x: unknown) => string): string | null {
  if (margin === null) {
    return "CG margin: no change in stability up to one Cref aft";
  }
  const m = obj(margin);
  if (typeof m.offset !== "number") {
    return null;
  }
  const kind = m.frequency === 0 ? "mode" : "oscillation";
  const change = m.destabilizing === true ? "more" : "fewer";
  // T3833: an older `volar` doesn't say which mode.
  const past =
    typeof m.mode === "string"
      ? `the ${modeLabel(m.mode)} is ${m.destabilizing === true ? "unstable" : "stable"}`
      : `one ${change} ${kind} is unstable`;
  return `CG margin: ${text(m.offset)} aft (${text(m.offset_cref)} Cref), to Xcg = ${text(m.xcg)}; past it ${past}`;
}

/**
 * T2756: what the short period's line under the modes table adds when the
 * short period of `modes` (the modes JSON's) is two real roots: that they
 * are judged as one motion (`volar_dyn::hq::short_period_pair`) and its
 * frequency and damping ratio, or that one of them grows. Empty for an
 * oscillation.
 */
export function overdampedNote(modes: Json[], text: (x: number) => string): string {
  const pair = oneMotion(modes, "short_period", text);
  if (pair === null) {
    return "";
  }
  if (pair === "zero") {
    return "; one of its two real roots is zero, so it has no CAP";
  }
  return pair === "grows"
    ? "; one of its two real roots grows (past the maneuver point), so it has no CAP"
    : `; its two real roots are judged as one motion: ${pair}`;
}

/**
 * T3026: the short period's line without the levels, and T3370: the Dutch
 * roll's with and without them, as `volar modes --table` prints them; null
 * for an oscillation.
 */
export function overdampedLine(
  modes: Json[],
  text: (x: number) => string,
  name: "short_period" | "dutch_roll" = "short_period",
): string | null {
  const pair = oneMotion(modes, name, text);
  if (pair === null) {
    return null;
  }
  const head = `${name === "short_period" ? "short period" : "Dutch roll"}: two real roots`;
  if (pair === "zero") {
    return `${head}, one of which is zero: no frequency`;
  }
  const why = name === "short_period" ? " (past the maneuver point)" : "";
  return pair === "grows" ? `${head}, one of which grows${why}: no frequency` : `${head}, as one motion: ${pair}`;
}

/** The two real roots of the mode `name` as one motion, "grows" where one does, "zero" where one is; null for an oscillation. */
function oneMotion(modes: Json[], name: string, text: (x: number) => string): string | null {
  const real = modes.filter((k) => k.name === name && k.im === 0).map((k) => k.re);
  const [a, b] = real;
  if (real.length !== 2 || typeof a !== "number" || typeof b !== "number") {
    return null;
  }
  if (a * b < 0) {
    return "grows";
  }
  if (a * b === 0) {
    return "zero";
  }
  const w = Math.sqrt(a * b);
  return `frequency ${text(w)} rad/s, damping ratio ${text(-(a + b) / (2 * w))}`;
}

/**
 * T2732: what a Dutch roll's `omega2_phi_beta` (T2742; absent from an older
 * server) and `damping_frequency_rise` (the modes JSON's) add to its line
 * under the modes table: the first beside the 20 (rad/s)^2 it is judged
 * against, and the limits it raised.
 */
function raisedLimits(product: unknown, rise: unknown, text: (x: unknown) => string): string {
  const raised = Array.isArray(rise) && rise.length === 3 && Number(rise[0]) > 0 ? rise.map(text) : null;
  const limits =
    raised === null
      ? ""
      : `the damping times frequency limits of Levels 1, 2 and 3 by ${raised[0]}, ${raised[1]} and ${raised[2]} rad/s`;
  if (typeof product !== "number") {
    return raised === null ? "" : ` (over 20 (rad/s)^2 with the frequency squared, it raises ${limits})`;
  }
  const value = `, omega^2 |phi/beta| ${text(product)} (rad/s)^2`;
  return raised === null
    ? `${value} (over 20 it would raise the damping times frequency limits)`
    : `${value} (over 20 it raises ${limits})`;
}

/** T1629: the title of the modes table (the tree's Modes node scrolls to it). */
export const MODES_TABLE = "Modes (eigenvalues)";

/** T2827: the title of the mesh convergence table. */
export const CONVERGENCE_TABLE = "Mesh convergence";

/**
 * T2827: the `convergence` object of `volar solve --convergence --json` as
 * the block the text command prints; undefined when the answer has none
 * (not asked for, or refused: the reason is then in its error). T3791: below
 * it the `trim_convergence` object `again` of `volar trim`, the case trimmed
 * again on the finer mesh, where its targets move anything.
 */
function convergenceTable(c: unknown, again: unknown, num: (v: unknown, d: number) => string): Table | undefined {
  // Rounding leaves a control that isn't needed at -0.0000000.
  const zero = (v: unknown) => (typeof v === "number" && Math.abs(v) < 5e-8 ? 0 : v);
  const row = (label: string, of: unknown, percents: boolean): string[][] => {
    const e = obj(of);
    if (typeof e.error !== "number" || typeof e.extrapolated !== "number") {
      return [];
    }
    const percent = (100 * Number(zero(e.error))) / e.extrapolated;
    const text = avlNumber(percent, 2);
    const off = percents && Number.isFinite(percent) ? `${Number(text) > 0 ? "+" : ""}${text}` : "-";
    return [[label, ...[e.mesh, e.twice, e.extrapolated, e.error].map((v) => num(zero(v), 7)), off]];
  };
  const totals = [
    ["CLtot", "CL"],
    ["CDind", "CDind"],
  ] as const;
  const held = totals.flatMap(([label, key]) => row(label, obj(c)[key], true));
  const moved = Array.isArray(obj(again).moved) ? (obj(again).moved as unknown[]) : [];
  const trimmed = moved.flatMap((m) => row(`${String(obj(m).name)}, trimmed again`, m, false));
  if (trimmed.length > 0) {
    trimmed.push(...totals.flatMap(([label, key]) => row(`${label}, trimmed again`, obj(again)[key], true)));
  }
  const rows = [...held, ...trimmed];
  return rows.length === 0
    ? undefined
    : {
        title: CONVERGENCE_TABLE,
        columns: ["", "this mesh", "twice the counts", "extrapolated", "this mesh is off by", "%"],
        rows,
        caption:
          "Richardson's estimate, first order: what an endlessly fine mesh would give at the same angles and deflections (volar solve --convergence)" +
          (trimmed.length === 0
            ? ""
            : "\nTrimmed again: what the targets move, when the case is trimmed to them on the finer mesh too; angles and deflections in degrees (volar trim --trim-convergence)"),
        more: THREE_CHECKS,
      };
}

/** T3245: the title of the table of the controls turned by their whole angles. */
export const WHOLE_ANGLES_TABLE = "Controls by whole angles";

/**
 * T3245: the `whole_angle_trim` object of `volar trim --whole-angles --json`
 * beside AVL's own trim `c`, the block the text command prints: alpha, the
 * other variables of flight that aren't 0, every control and the totals;
 * undefined when the answer has none (not asked for, or refused).
 */
function wholeAnglesTable(w: unknown, c: Json, num: (v: unknown, d: number) => string): Table | undefined {
  const whole = obj(w);
  if (typeof obj(whole.state).alpha !== "number") {
    return undefined;
  }
  const list = (v: unknown) => (Array.isArray(v) ? (v as Json[]) : []);
  const turned = list(whole.controls);
  // Round-off is 0, whatever its sign.
  const shown = (v: unknown) => (typeof v === "number" && Math.abs(v) < 5e-8 ? 0 : v);
  const pairsOf: [string, unknown, unknown][] = [
    ...["alpha", "beta", "pb/2V", "qc/2V", "rb/2V"]
      .map((k): [string, unknown, unknown] => [k, shown(obj(c.state)[k]), shown(obj(whole.state)[k])])
      .filter(([k, a, b]) => k === "alpha" || a !== 0 || b !== 0),
    ...list(c.controls).map((k, i): [string, unknown, unknown] => [
      String(k.name),
      shown(k.deflection),
      shown(turned[i]?.deflection),
    ]),
    ...["CL", "CY", "CD", "CDind", "Cl", "Cm", "Cn"].map((k): [string, unknown, unknown] => [
      k === "CDind" ? k : `${k}tot`,
      shown(obj(c.totals)[k]),
      shown(obj(whole.totals)[k]),
    ]),
  ];
  return {
    title: WHOLE_ANGLES_TABLE,
    columns: ["", "AVL's", "whole angles", "difference", "%"],
    rows: pairsOf.map(([label, a, b]) => {
      const d = typeof a === "number" && typeof b === "number" ? shown(b - a) : undefined;
      const percent = typeof a === "number" && typeof d === "number" ? (100 * d) / Math.abs(a) : NaN;
      const text = avlNumber(percent, 2);
      const off = Number.isFinite(percent) && d !== 0 ? `${percent > 0 ? "+" : ""}${text}` : "-";
      return [label, num(a, 7), num(b, 7), num(d, 7), off];
    }),
    caption:
      "The case trimmed again with each control turned by its whole angle, where AVL takes a deflection as a straight-line change; no stall in either (volar trim --whole-angles)",
    more: THREE_CHECKS,
  };
}

/** T3736: the title of the table of the airplane's lift and drag from its strips on their polars. */
export const POLARS_TABLE = "Lift and drag on the section polars";

/**
 * T3736: the airplane's lift, drag, moment and glide of the strips decambered onto
 * their polars (`d`, the answer's `decambered`) beside those of the lattice
 * (`totals`), which knows no stall: the block's last line of `volar solve
 * --decamber`. Both induced drags are the wake's; undefined without polars or
 * from a program older than T3730, whose answer has no `CDind`.
 */
function onPolarsTable(d: unknown, totals: Json, num: (v: unknown, d: number) => string): Table | undefined {
  const on = obj(d);
  const [CL, CDvis, CDind] = [on.CL, on.CDvis, on.CDind];
  if (typeof CL !== "number" || typeof CDvis !== "number" || typeof CDind !== "number") {
    return undefined;
  }
  const stalled = Array.isArray(on.stalled) ? on.stalled.length : 0;
  const strips = Array.isArray(on.strips) ? on.strips.length : 0;
  const glide = (lift: unknown, profile: unknown, induced: unknown) => {
    const drag = Number(profile) + Number(induced);
    return typeof lift === "number" && drag > 0 ? num(lift / drag, 2) : "-";
  };
  return {
    title: POLARS_TABLE,
    columns: ["", "lattice", "on the polars"],
    rows: [
      ["CL", num(totals.CL, 5), num(CL, 5)],
      ["CDvis", num(totals.CDvis, 5), num(CDvis, 5)],
      ["CDind (wake)", num(totals.CDff, 5), num(CDind, 5)],
      // T3746: an older program's answer has no moment.
      ...(typeof on.Cm === "number" ? [["Cm", num(totals.Cm, 5), num(on.Cm, 5)]] : []),
      ["CL/CD", glide(totals.CL, totals.CDvis, totals.CDff), glide(CL, CDvis, CDind)],
    ],
    caption:
      (stalled > 0
        ? `${stalled} of ${strips} strips are past their section's largest lift`
        : "No strip is past its section's largest lift") +
      ", which the lattice doesn't know. The polars' column has the strips' drag alone; the lattice's also the bodies' and the run case's CDo (volar solve --decamber)",
    ...(stalled > 0 ? { more: PAST_STALL } : {}),
  };
}

/** T3250: the title of the table of the flow at the surfaces behind another one, by its source. */
export const DOWNWASH_TABLE = "Downwash by source";

/**
 * T3250: the `downwash` of `volar solve --elements=normalwash` (T3258): a row
 * per source of the flow at each surface that lies behind another one, the
 * angle it makes with the surface in degrees. `null` is a model without such
 * a surface; undefined, a run that didn't ask. T3254: a click on a row
 * charts the strips of the case `c` along the span.
 */
function downwashTable(c: Json, num: (v: unknown, d: number) => string): Table | undefined {
  const { downwash } = c;
  if (downwash === undefined) {
    return undefined;
  }
  const sources = Array.isArray(downwash) ? (downwash as Json[]) : [];
  const cell = (v: unknown) => num(Math.abs(Number(v)) < 5e-4 ? 0 : v, 3);
  const curves = sources.map((s) => downwashCurve(c, sources, s));
  const lines = curves.flatMap((k) => (k === null ? [] : [k.chart]));
  return {
    title: DOWNWASH_TABLE,
    columns: ["", "average deg", "lowest", "highest"],
    rows: sources.map((s) => [
      `${String(s.surface)} from ${String(s.from)}`,
      ...[s.average, s.lowest, s.highest].map(cell),
    ]),
    // The chart's row is looked up by the table's, so a row without a curve has the others' axes.
    ...(lines.length === 0
      ? {}
      : { points: curves.map((k) => k?.points ?? null), charts: curves.map((k) => k?.chart ?? lines[0]) }),
    caption:
      sources.length > 0
        ? "The flow at each surface that lies behind another one, by where it comes from: the angle it adds along the surface's own normal (a wing's downwash on a tail is negative), averaged over the surface and at its lowest and highest strip. " +
          "The averages add up to 0, since no flow goes through a surface; sources that read 0 are left out (volar solve --elements=normalwash)" +
          (lines.length === 0 ? "" : ". Click a row to chart its strips along the span.")
        : downwash === null
          ? "Nothing upstream: no surface of this model lies behind another one"
          : "Every source reads 0 at the surfaces that lie behind another one",
  };
}

/**
 * T3254: the strips behind the row `source` of the `downwash` of case `c`,
 * from tip to tip: where each stands along the span (2y/Bref, or z on a fin)
 * and its average over the chord, in degrees, of the flow from that source.
 * A mirrored surface counts with its original, as in the table: as a source
 * always, and with its strips unless `sources` has a row of its own for it.
 * `null` without the strips' numbers, or when two surfaces share a name, as
 * the row doesn't tell which of them it is of.
 */
function downwashCurve(
  c: Json,
  sources: readonly Json[],
  source: Json,
): { points: [number, number][]; chart: ChartLine } | null {
  const surfaces = Array.isArray(c.surfaces) ? (c.surfaces as Json[]) : [];
  const names = surfaces.map((f) => String(f.name));
  const at = names.indexOf(String(source.surface));
  const from = names.indexOf(String(source.from));
  const twice = [at, from].some((k) => k >= 0 && names.lastIndexOf(names[k]) !== k);
  if (at < 0 || twice) {
    return null;
  }
  const original = (k: number) => (typeof surfaces[k].image_of === "number" ? surfaces[k].image_of : k);
  const pair = (of: number) => surfaces.flatMap((_, k) => (original(k) === of ? [k] : []));
  // The lists of the source's flow through a strip's vortices, in the strip's `normalwash`.
  const lists = (wash: Json): unknown[] => {
    const own = { "the flight speed": wash.onset, "the controls": wash.controls, "the bodies": wash.bodies };
    const name = String(source.from);
    return name in own
      ? [own[name as keyof typeof own]]
      : pair(name === "itself" ? original(at) : from).map((k) => (wash.surfaces as unknown[] | undefined)?.[k]);
  };
  const shown = [at, ...pair(at).filter((k) => k !== at && !sources.some((s) => s.surface === names[k]))];
  const strips = shown.flatMap((k) =>
    (Array.isArray(surfaces[k].strips) ? (surfaces[k].strips as Json[]) : []).map((s, row) => {
      const flow = lists(obj(s.normalwash)).map((l) => (Array.isArray(l) ? l.map(Number) : []));
      const degrees = flow.reduce((sum, l) => sum + (l.reduce((a, b) => a + b, 0) / l.length) * (180 / Math.PI), 0);
      const wide = Number(s.area) / Number(s.chord);
      return { y: Number(s.Yle), z: Number(s.Zle), wide, degrees, dot: { table: stripTableTitle(names[k]), row } };
    }),
  );
  const width = (key: "y" | "z") => Math.max(...strips.map((s) => s[key])) - Math.min(...strips.map((s) => s[key]));
  const upright = width("z") > width("y");
  const bref = Number(obj(c.reference).Bref);
  const place = (s: { y: number; z: number }) => (upright ? s.z : (2 * s.y) / bref);
  // Along the span: each half's strips are numbered from its own first section.
  strips.sort((a, b) => place(a) - place(b));
  const points = strips.map((s): [number, number] => [place(s), s.degrees]);
  if (points.length === 0 || !points.every((p) => p.every(Number.isFinite))) {
    return null;
  }
  // T3891: a strip's place is somewhere within its width, so two that touch are no further apart than both widths.
  const gap = strips.findIndex((s, k) => {
    const before = strips[k - 1] as (typeof strips)[number] | undefined;
    return (
      before !== undefined &&
      before.dot.table !== s.dot.table &&
      Math.hypot(s.y - before.y, s.z - before.z) > s.wide + before.wide
    );
  });
  return {
    points,
    chart: {
      label: `${names[at]} from ${String(source.from)}`,
      axes: { x: upright ? "z" : "2y/Bref", y: "flow deg" },
      dots: strips.map((s) => s.dot),
      ...(gap > 0 ? { gap } : {}),
    },
  };
}

/** T3274: the title of the table of what each surface and body adds to the derivatives. */
export const BY_SURFACE_TABLE = "Derivatives by surface";

/** T3274: the derivatives of that table: what makes an airplane stable and damps it, about each axis. */
const BY_SURFACE = ["CLa", "Cma", "Cmq", "CYb", "Clb", "Cnb", "Clp", "Cnr"] as const;

/**
 * T3274: the `by_surface` of `volar derivs --by-surface` (T3272), `d` being
 * its answer's case: a row per surface and body, and their sum, the listing's
 * own. T3276: and how far aft each part moves the neutral point.
 */
function bySurfaceTable(d: Json, cref: number, num: (v: unknown, d: number) => string): Table {
  const cell = (v: unknown, digits: number) =>
    num(typeof v === "number" && Math.abs(v) < 0.5 * 10 ** -digits ? 0 : v, digits);
  const row = (name: string, of: Json, moves: string) => [name, ...BY_SURFACE.map((k) => cell(of[k], 6)), moves];
  const parts = (d.by_surface as Json[]).map((p) => {
    const [whole, without] = [d.neutral_point, p.neutral_point_without];
    // T3910: an answer without its reference lengths has no percent of the chord.
    const known = typeof whole === "number" && typeof without === "number" && cref > 0;
    return row(String(p.name), obj(p.derivatives), known ? cell((100 * (whole - without)) / cref, 2) : "-");
  });
  return {
    title: BY_SURFACE_TABLE,
    columns: ["", ...BY_SURFACE, "Xnp % Cref"],
    rows: [...parts, row("all of them", obj(d.derivatives), "")],
    caption:
      "What each surface (with its mirror image) and each body adds: a negative Cma and a positive Cnb turn the airplane back into the wind, and Cmq, Clp and Cnr are the damping. " +
      "The last column is how far aft the part's CLa and Cma move the neutral point, in percent of the chord " +
      "(volar derivs --by-surface has every derivative)",
  };
}

/** T2671: the title of the table of AVL's VM curves (`volar shear --torsion`). */
export const SHEAR_TABLE = "Shear and bending";

/** T2671: the title of surface `name`'s stations under it. */
export function shearTableTitle(name: string): string {
  return `${SHEAR_TABLE}: ${name}`;
}

/** T2671: the curves of `volar shear --torsion --json`: the station's key, its name and what it is, as AVL's VM listing heads it. */
const SHEAR_CURVES = [
  ["shear", "shear", "Vz/(q Sref)"],
  ["moment", "bending", "Mx/(q Bref Sref)"],
  ["torsion", "torsion", "T/(q Bref Sref)"],
] as const;

/**
 * T3965: a line for each place where a surface goes on from the tip of
 * another (`joints`): what the inner one carries at its root with the loads
 * that the outer one hands over there, which its own curve leaves out. The
 * mirror image's only where its numbers have another size.
 */
function jointLines(joints: unknown, surfaces: readonly Json[], num: (v: unknown, d: number) => string): string[] {
  const seen = new Set<string>();
  return (Array.isArray(joints) ? (joints as Json[]) : []).flatMap((j) => {
    const { inner, outer } = j;
    if (typeof inner !== "string" || typeof outer !== "string") {
      return [];
    }
    const own = surfaces.find((f) => f.name === inner);
    const sizes = [j.root_shear, j.root_moment].map((v) => num(Math.abs(Number(v)), 7));
    const key = [inner.replace(/ \(YDUP\)$/, ""), outer.replace(/ \(YDUP\)$/, ""), ...sizes].join("\n");
    // A fin without a sideslip hands over round-off, which shows as 0.
    const nothing = [j.shear, j.moment].every((v) => Number(num(v, 7)) === 0);
    if (own === undefined || nothing || seen.has(key)) {
      return [];
    }
    seen.add(key);
    const root = (own.stations as Json[])[0];
    return [
      `${outer} goes on from the tip of ${inner} at 2y/Bref ${num(j.y, 4)}: with what it hands over there, the root of ` +
        `${inner} carries shear ${num(j.root_shear, 7)} (its own curve ${num(root.shear, 7)}) and bending ` +
        `${num(j.root_moment, 7)} (${num(root.moment, 7)}).`,
    ];
  });
}

/**
 * T2671: the answer of `volar shear --torsion --json` as tables: a row per
 * surface and curve with the curve's largest value (by size) and its place,
 * which a click charts, then each surface's stations, folded. The curves
 * run along y, so a surface without a span along it (a vertical tail) has
 * no chart, and the caption says why.
 */
function shearTables(answer: unknown, num: (v: unknown, d: number) => string): Table[] {
  const run = obj((obj(answer).cases as unknown[] | undefined)?.[0]);
  const surfaces = listsWithoutRoundOff(
    (Array.isArray(run.surfaces) ? (run.surfaces as Json[]) : []).filter(
      (f) => Array.isArray(f.stations) && f.stations.length > 0,
    ),
    "stations",
    SHEAR_CURVES.map(([key]) => key),
  );
  if (surfaces.length === 0) {
    return [];
  }
  const flat: string[] = [];
  const curves = surfaces.flatMap((f) => {
    const name = String(f.name);
    const stations = f.stations as Json[];
    const spans = stations.some((s) => s.y !== stations[0].y);
    if (!spans) {
      flat.push(name);
    }
    return SHEAR_CURVES.map(([key, curve, unit], k) => {
      const largest = stations.reduce((a, s) => (Math.abs(Number(s[key])) > Math.abs(Number(a[key])) ? s : a));
      const points = stations.map((s): [number, number] => [Number(s.y), Number(s[key])]);
      return {
        row: [`${name}: ${curve}`, num(largest[key], 7), num(largest.y, 4)],
        // A number that isn't finite arrives as text: no chart of half a curve.
        points: spans && points.every((p) => p.every(Number.isFinite)) ? points : null,
        chart: {
          label: name,
          axes: { x: "2y/Bref", y: `${curve} ${unit}` },
          stations: { table: shearTableTitle(name), column: k + 1 },
        },
      };
    });
  });
  return [
    {
      title: SHEAR_TABLE,
      columns: ["curve", "largest", "at 2y/Bref"],
      rows: curves.map((c) => c.row),
      points: curves.map((c) => c.points),
      charts: curves.map((c) => c.chart),
      caption: [
        `What each surface carries of the loads outboard of a station, as AVL's VM: ${SHEAR_CURVES.map(([, curve, unit]) => `${curve} ${unit}`).join(", ")} about the quarter chord. Click a row to chart it.`,
        ...jointLines(run.joints, surfaces, num),
        ...(flat.length === 0 ? [] : [`No chart without a span along y: ${flat.join(", ")}`]),
      ].join("\n"),
    },
    ...surfaces.map((f) => ({
      title: shearTableTitle(String(f.name)),
      columns: ["2y/Bref", ...SHEAR_CURVES.map(([, curve, unit]) => `${curve} ${unit}`)],
      rows: (f.stations as Json[]).map((s) => [num(s.y, 4), ...SHEAR_CURVES.map(([key]) => num(s[key], 7))]),
      folded: true,
    })),
  ];
}

/** T3781: the title of the folded table with the textbook's formula of each mode. */
export const FORMULAS_TABLE = "Modes by the textbook's formulas";

/**
 * T3781: the rows of `volar modes --closed-forms`' table, `[mode, real, imag,
 * off by]`: a pair once, under the phugoid its form with the lag, and under
 * the Dutch roll the one with the roll (T3783); none from an older `volar`.
 */
export function formulaRows(modes: readonly Json[], num: (x: unknown, d: number) => string): string[][] {
  const row = (label: string, f: Json) => {
    const off = num(typeof f.off_by === "number" ? 100 * f.off_by : f.off_by, 1);
    return [label, num(f.re, 5), num(f.im, 5), off === "-" ? off : `${off} %`];
  };
  return modes.flatMap((k) => {
    if (typeof k.closed_form !== "object" || k.closed_form === null || Number(k.im) < 0) {
      return [];
    }
    const form = obj(k.closed_form);
    const nearer = ["lag", "roll"].flatMap((what) => {
      const f = form[`with_${what}`];
      return typeof f === "object" && f !== null ? [row(`${modeLabel(k.name)} with ${what}`, obj(f))] : [];
    });
    return [row(modeLabel(k.name), form), ...nearer];
  });
}

/** T3153: the title of the folded table of how far each derivative can change. */
export const MARGINS_TABLE = "How far a derivative may be off";

/**
 * T3153: the derivatives that make a mode cross neutral stability between none
 * and three times their value, `margins` of the server's answer (which an older
 * one lacks), the nearest first; undefined where none does.
 */
function marginsTable(margins: unknown, num: (x: unknown, d: number) => string): Table | undefined {
  const of = (key: string) => (Array.isArray(obj(margins)[key]) ? (obj(margins)[key] as unknown[]) : []).map(obj);
  const all = [...of("down"), ...of("up")];
  const crossed = all.filter((m) => typeof m.scale === "number");
  crossed.sort((a, b) => Math.abs(Number(a.scale) - 1) - Math.abs(Number(b.scale) - 1));
  if (crossed.length === 0) {
    return undefined;
  }
  const ended = all.filter((m) => typeof m.stop_scale === "number");
  return {
    title: MARGINS_TABLE,
    columns: ["derivative", "value", "of its value", "value there", "rad/s", "mode", "turns"],
    rows: crossed.map((m) => [
      String(m.derivative),
      num(m.value, 5),
      `${num(100 * Number(m.scale), 1)} %`,
      num(m.at_value, 5),
      num(m.frequency, 4),
      // An older `volar` doesn't say which.
      typeof m.mode === "string" ? modeLabel(m.mode) : "-",
      String(m.turns),
    ]),
    caption: [
      "Where a mode crosses neutral stability when the derivative, the mass or an inertia alone shrinks to nothing or grows to three times its value (volar modes --margins 1,0 and 1,3), the nearest first; those that aren't here can change that far. At 0 rad/s it is a mode without oscillation.",
      ...(ended.length === 0
        ? []
        : [
            `The search ended early, where the number of modes changes: ${ended.map((m) => `${String(m.derivative)} at ${num(100 * Number(m.stop_scale), 1)} %`).join(", ")}`,
          ]),
    ].join("\n"),
    folded: true,
  };
}

/**
 * T3792: why a run case's formulas are of little use, as `volar modes
 * --closed-forms` says below them (`closed_form_limits`, which an older `volar`
 * lacks).
 */
export function formulaLimits(limits: unknown): string[] {
  return Array.isArray(limits) ? limits.filter((n): n is string => typeof n === "string") : [];
}

/** `volar modes --json` mode names as `volar modes --table` prints them. */
const MODE_LABELS: Readonly<Record<string, string>> = {
  short_period: "short period",
  phugoid: "phugoid",
  dutch_roll: "Dutch roll",
  roll: "roll",
  spiral: "spiral",
  roll_spiral: "roll-spiral",
};

/** T1634: the title of mode `k`'s (from 0) shape table. */
export function modeShapeTitle(k: number, name: unknown): string {
  return `Mode ${k + 1} shape: ${modeLabel(name)}`;
}

/** T1634: `volar modes --json` state names as the shape tables show them. */
const STATE_LABELS: Readonly<Record<string, string>> = { the: "theta" };

/** The angle states a shape is normalised to (theta, phi, psi). */
const ANGLES = ["the", "phi", "psi"];

/**
 * T1634: a mode's eigenvector as rows `[state, magnitude, phase deg]`,
 * divided by its angle state (theta, phi or psi) of largest magnitude, so
 * that one reads 1 at 0 degrees. A phase is shown only where the magnitude
 * is above 1e-6 of the largest ("-" below: the phase of rounding noise).
 * Without an angle state above zero, the largest state is the reference.
 */
export function modeShapeRows(vector: unknown, format: NumberFormat = "avl"): string[][] {
  const comps = (Array.isArray(vector) ? (vector as Json[]) : []).map((c) => ({
    state: String(c.state),
    re: Number(c.re),
    im: Number(c.im),
  }));
  const size = (c: { re: number; im: number }) => Math.hypot(c.re, c.im);
  const pick = (list: typeof comps) =>
    list.reduce<(typeof comps)[number] | undefined>(
      (b, c) => (b === undefined || size(c) > size(b) ? c : b),
      undefined,
    );
  const angle = pick(comps.filter((c) => ANGLES.includes(c.state)));
  const ref = angle !== undefined && size(angle) > 0 ? angle : pick(comps);
  if (ref === undefined || !(size(ref) > 0)) {
    return comps.map((c) => [STATE_LABELS[c.state] ?? c.state, "-", "-"]);
  }
  const r2 = ref.re * ref.re + ref.im * ref.im;
  const scaled = comps.map((c) => ({
    state: c.state,
    re: (c.re * ref.re + c.im * ref.im) / r2,
    im: (c.im * ref.re - c.re * ref.im) / r2,
  }));
  const peak = Math.max(...scaled.map(size));
  return scaled.map((c) => {
    const m = size(c);
    const phase = m > 1e-6 * peak ? (Math.atan2(c.im, c.re) * 180) / Math.PI : null;
    return [
      STATE_LABELS[c.state] ?? c.state,
      formatNumber(m < ROUND_OFF * peak ? 0 : m, 5, format),
      phase === null ? "-" : formatNumber(phase, 1, format),
    ];
  });
}

/** A mode's name for the table: AVL's names, else the JSON name with spaces. */
export function modeLabel(name: unknown): string {
  const s = String(name);
  return MODE_LABELS[s] ?? s.replace(/_/g, " ");
}

/** T1722: the All cases table's title and columns. */
export const ALL_CASES_TABLE = "All cases";
/** T1732: the quantity columns by default (the `volar.allCasesColumns` setting). */
const ALL_CASES_QUANTITIES = ["alpha", "CL", "CD", "Cm", "e"];

/** T3311: the row of the static margin in the Stability table. */
const STATIC_MARGIN = "Static margin % of Cref (negative: unstable in pitch)";

/**
 * T3945: the Stability table's rows of one g more in a pull-up (`per_g` of `volar
 * derivs --per-g`): the maneuver point, the way from the center of gravity to it,
 * and each control that turns the airplane in pitch; none for a run case without
 * a speed.
 */
function pullUpRows(d: Json, num: (v: unknown, digits: number) => string): string[][] {
  const pull = obj(d.per_g);
  if (!Array.isArray(pull.controls)) {
    return [];
  }
  const margin = pull.maneuver_margin;
  const turns = (pull.controls as Json[]).filter((c) => typeof c.deflection === "number");
  return [
    [
      "Maneuver point (there a pull-up needs no control)",
      typeof margin === "number" ? num(pull.maneuver_point, 6) : "none",
    ],
    ["Maneuver margin % of Cref", typeof margin === "number" ? num(100 * margin, 3) : "none"],
    ...turns.map((c) => [`${String(c.name)} for one g more (deg)`, num(c.deflection, 4)]),
  ];
}

/** T2943: the count of a case's strips past their critical Mach number, in the All cases table. */
const PAST_MCR = "past Mcr";

/** T3661: a case's stalled strips and its strips' least margin (degrees), the last columns with section polars. */
const STALLED = "stalled";
const LEAST_MARGIN = "least margin";

/** T3661: these two of the answer's `decambered`, or null without one. */
function stallOf(answer: RunAnswer | null): { [STALLED]: number; [LEAST_MARGIN]: number } | null {
  const on = obj(answer?.decambered);
  const strips = Array.isArray(on.strips) ? (on.strips as Json[]) : [];
  const margins = strips.flatMap((s) => (typeof s.margin === "number" ? [s.margin] : []));
  return margins.length === 0
    ? null
    : { [STALLED]: margins.filter((m) => m < 0).length, [LEAST_MARGIN]: Math.min(...margins) };
}

/** T3311: the static margin of the derivatives `d` in percent of Cref; null where there is none. */
function marginPercent(d: Json): number | null {
  return typeof d.static_margin === "number" ? 100 * d.static_margin : null;
}

/**
 * T1732: quantity `name` of a run: from its flight state, its totals, or
 * its derivatives (Xnp: the neutral point; T3311: margin %; T3947:
 * maneuver % and elevator/g, none without a speed; spiral); T2943: or from its
 * strips (none at Mach 0).
 */
function quantityOf(c: Json, d: Json, name: string): unknown {
  const state = obj(c.state);
  const totals = obj(c.totals);
  if (name in state) {
    return state[name];
  }
  if (name in totals) {
    return totals[name];
  }
  if (name === PAST_MCR) {
    return criticalStrips(c)?.past.size;
  }
  if (name === "margin %") {
    return marginPercent(d);
  }
  const pull = obj(d.per_g);
  if (name === "maneuver %") {
    return typeof pull.maneuver_margin === "number" ? 100 * pull.maneuver_margin : undefined;
  }
  if (name === "elevator/g") {
    const turns = (Array.isArray(pull.controls) ? pull.controls : []) as Json[];
    return turns.find((c) => String(c.name).toLowerCase() === "elevator")?.deflection;
  }
  return name === "Xnp" ? d.neutral_point : name === "spiral" ? d.spiral : undefined;
}

/**
 * T3748: quantity `name` ("CL polars", "CL/CD polars", ...) of a run's strips
 * decambered onto their section polars, the numbers of [`onPolarsTable`];
 * undefined for another quantity, null for a run without them.
 */
function onPolarsOf(answer: RunAnswer | null, name: string): number | null | undefined {
  if (!name.endsWith(" polars")) {
    return undefined;
  }
  const on = obj(answer?.decambered);
  const number = (v: unknown) => (typeof v === "number" ? v : NaN);
  const drag = number(on.CDvis) + number(on.CDind);
  const v = {
    "CL polars": number(on.CL),
    "CD polars": drag,
    "Cm polars": number(on.Cm),
    "CL/CD polars": drag > 0 ? number(on.CL) / drag : NaN,
  }[name];
  return v === undefined || Number.isNaN(v) ? null : v;
}

/**
 * T1734: the spread of a column's `values` over the solved cases: "low to
 * high" as `text` writes them, or the one number when both read the same;
 * "" with fewer than two numbers.
 */
export function rangeText(values: readonly unknown[], text: (v: number) => string): string {
  const numbers = values.filter((v): v is number => typeof v === "number" && Number.isFinite(v));
  if (numbers.length < 2) {
    return "";
  }
  const [low, high] = [text(Math.min(...numbers)), text(Math.max(...numbers))];
  // As numbers: -0.00000 to 0.00000 is no spread.
  return Number(low) === Number(high) ? high : `${low} to ${high}`;
}

/**
 * T2739: the cases behind a range cell: "low: case 2, high: cases 1 and 4",
 * and their rows, the lows first. A case counts when its number reads as the
 * lowest or highest does (`text`, so ties are what the table shows); null
 * where [`rangeText`] shows no spread.
 */
export function rangeCases(
  solved: readonly { readonly n: number; readonly row: number; readonly value: unknown }[],
  text: (v: number) => string,
): RangeCases {
  const seen = solved.flatMap(({ n, row, value }) =>
    typeof value === "number" && Number.isFinite(value) ? [{ n, row, value, shown: Number(text(value)) }] : [],
  );
  const values = seen.map((s) => s.value);
  const low = Number(text(Math.min(...values)));
  const high = Number(text(Math.max(...values)));
  if (seen.length < 2 || low === high) {
    return null;
  }
  const lows = seen.filter((s) => s.shown === low);
  const highs = seen.filter((s) => s.shown === high);
  const cases = (of: typeof seen) => {
    const n = of.map((s) => String(s.n));
    return n.length === 1 ? `case ${n[0]}` : `cases ${n.slice(0, -1).join(", ")} and ${n[n.length - 1]}`;
  };
  return {
    low: lows.map((s) => s.row),
    high: highs.map((s) => s.row),
    note: `low: ${cases(lows)}, high: ${cases(highs)}`,
  };
}

/**
 * T1722: one table comparing the run cases of a file after Run All Cases:
 * a row per case (its number and title, then alpha, CL, CD, Cm and e of
 * its answer, 5 decimals), or for a failed case "failed: " and the first
 * line of its error under title, the numbers blank (T1797: the whole
 * error in the table's `notes`, shown on hover). The heading names the
 * configuration (from the first answer that gives it) and the case count.
 * T2835: `apart` is what tells a case from others of its title ("beta 5"),
 * shown after the title. T3661: runs with section polars add how many strips
 * stall and the least margin, dashes where a case has none.
 */
export function allCasesTables(
  runs: readonly { readonly n: number; readonly answer: RunAnswer | null }[],
  format: NumberFormat = "avl",
  uri?: string,
  waiting: readonly number[] = [],
  picked: readonly string[] = ALL_CASES_QUANTITIES,
  note = "",
  apart: ReadonlyMap<number, string> = new Map(),
): Results {
  const stalls = runs.map(({ answer }) => stallOf(answer));
  const quantities = [...picked, ...(stalls.some((s) => s !== null) ? [STALLED, LEAST_MARGIN] : [])];
  // Counts have no decimals.
  const texts = quantities.map(
    (q) => (v: unknown) =>
      v === undefined || v === null
        ? q === STALLED || q === LEAST_MARGIN || q.endsWith(" polars")
          ? "-"
          : ""
        : q === PAST_MCR || q === STALLED
          ? avlNumber(v, 0)
          : formatNumber(v, q === LEAST_MARGIN ? 3 : 5, format),
  );
  const blank = quantities.map(() => "");
  let config = "";
  // T1797: a failed case's whole error, shown on hover over its row.
  const notes: (string | null)[] = [];
  // T1734: the solved cases' numbers, for the range row.
  const solved: { n: number; row: number; values: unknown[] }[] = [];
  const rows = runs.map(({ n, answer }, row) => {
    const c = obj((obj(answer?.result).cases as unknown[] | undefined)?.[0]);
    if (config === "" && typeof c.configuration === "string") {
      config = c.configuration.trim();
    }
    if (answer?.ok !== true) {
      const error = answer?.error ?? "the server gave no answer";
      const first = error.split("\n").find((l) => l.trim() !== "");
      notes.push(error.trim() === "" ? "no message" : error.trim());
      return [String(n), `failed: ${(first ?? "no message").trim()}`, ...blank];
    }
    notes.push(null);
    const d = obj((obj((answer as unknown as Json).derivatives).cases as unknown[] | undefined)?.[0]);
    const title = typeof c.title === "string" ? c.title.trim() : "";
    const values = quantities.map((q) =>
      q === STALLED || q === LEAST_MARGIN ? stalls[row]?.[q] : (onPolarsOf(answer, q) ?? quantityOf(c, d, q)),
    );
    solved.push({ n, row, values });
    return [String(n), titleApart(title, apart.get(n) ?? ""), ...values.map((v, j) => texts[j](v))];
  });
  const ranges = quantities.map((_, j) =>
    rangeText(
      solved.map((s) => s.values[j]),
      texts[j],
    ),
  );
  const cases = quantities.map((_, j) =>
    rangeCases(
      solved.map(({ n, row, values }) => ({ n, row, value: values[j] })),
      texts[j],
    ),
  );
  // T1730: the cases still to run, while Run All Cases runs.
  for (const n of waiting) {
    rows.push([String(n), "waiting", ...blank]);
    notes.push(null);
  }
  const total = runs.length + waiting.length;
  const count = `${total} run case${total === 1 ? "" : "s"}${waiting.length === 0 ? "" : `, ${runs.length} run so far`}`;
  return {
    // T1812: after a rerun of failed cases, how many solved now.
    heading:
      (config === "" ? `All cases: ${count}` : `${config}, all cases: ${count}`) + (note === "" ? "" : `; ${note}`),
    tables: [
      {
        title: ALL_CASES_TABLE,
        columns: ["case", "title", ...quantities],
        rows,
        sortable: true,
        columnsButton: true,
        ...(quantities.includes(LEAST_MARGIN)
          ? {
              cellPick: {
                column: 2 + quantities.indexOf(LEAST_MARGIN),
                note: "Run this case and show the strip that has it",
              },
            }
          : {}),
        ...(ranges.some((t) => t !== "") ? { footer: ["range", "", ...ranges] } : {}),
        ...(cases.some((c) => c !== null) ? { footerRows: [null, null, ...cases] } : {}),
        ...(notes.some((t) => t !== null) ? { notes } : {}),
        // T2944: of the cases that have a count.
        ...(quantities.includes(PAST_MCR)
          ? factorCaption(
              runs
                .filter(({ answer }) => criticalStrips(obj((obj(answer?.result).cases as unknown[] | undefined)?.[0])))
                .map(({ answer }) => obj(answer?.result).kappa),
            )
          : {}),
        // T4038: with a case past it, what to do about it.
        ...(solved.some(({ values }) => Number(values[quantities.indexOf(PAST_MCR)]) > 0)
          ? { more: THREE_CHECKS }
          : {}),
      },
    ],
    error: null,
    stale: runs.some((r) => r.answer?.stale === true),
    ...(uri === undefined ? {} : { allCasesOf: uri }),
  };
}

/**
 * T3375: the All cases table `now` with each case's differences from the case
 * of the same number in `before`, the All cases table of the file named
 * `file`, both drawn with the same quantities. Beside a case's title stands
 * what no number says: that the case failed in the other file, or solved
 * there alone, that the file has no such case, or its other title. The cases
 * that only the other file has are named under the table.
 */
export function allCasesDifferences(
  now: Results,
  before: Results,
  file: string,
  mode: DifferenceMode = "absolute",
): Results {
  const old = before.tables.find((t) => t.title === ALL_CASES_TABLE);
  const others = new Map((old?.rows ?? []).map((r, i) => [r[0], { title: r[1], failed: failedRow(old, i) }]));
  const r = withDifferences(now, before, mode);
  const tables = r.tables.map((t) => {
    if (t.title !== ALL_CASES_TABLE) {
      return t;
    }
    const diffs = t.rows.map(([n, title], i) => {
      const other = others.get(n);
      const failed = failedRow(t, i);
      // T1730: a case that still waits for its run has nothing to compare.
      const waits = title === "waiting" && t.rows[i].slice(2).every((x) => x === "");
      const said = waits
        ? ""
        : other === undefined
          ? `not in ${file}`
          : other.failed && !failed
            ? `failed in ${file}`
            : failed && !other.failed
              ? `solved in ${file}`
              : failed || other.title === title
                ? ""
                : `${file}: ${other.title === "" ? "no title" : other.title}`;
      return ["", said, ...(t.diffs?.[i] ?? []).slice(2)];
    });
    const here = new Set(t.rows.map((x) => x[0]));
    const only = [...others].flatMap(([n, o]) =>
      here.has(n) ? [] : [`Only in ${file}: run case ${n}${o.title === "" ? "" : `, ${o.title}`}`],
    );
    const caption = [...only, ...(t.caption === undefined ? [] : [t.caption])];
    return { ...t, diffs, ...(caption.length === 0 ? {} : { caption: caption.join("\n") }) };
  });
  return { ...r, tables, comparedAll: file };
}

/** T3375: whether row `i` of the All cases table `t` is a case that failed, whose note is its error. */
const failedRow = (t: Table | undefined, i: number): boolean => (t?.notes?.[i] ?? null) !== null;

/** T1731: the cases whose run in `runs` failed (no answer, or not ok), in order. */
export function failedCases(runs: readonly { readonly n: number; readonly answer: RunAnswer | null }[]): number[] {
  return runs.filter((r) => r.answer?.ok !== true).map((r) => r.n);
}

/**
 * T1731: the runs of `before` with those of `fresh` in place of the same
 * cases (their rows stay where they were); new cases follow, in order.
 */
export function mergedRuns<T extends { readonly n: number }>(before: readonly T[], fresh: readonly T[]): T[] {
  const latest = new Map(fresh.map((r) => [r.n, r]));
  const kept = before.map((r) => latest.get(r.n) ?? r);
  const known = new Set(before.map((r) => r.n));
  return [...kept, ...fresh.filter((r) => !known.has(r.n))];
}

/**
 * T1724: whether the results of a run of `shownUri` offer "Back to all
 * cases": the panel keeps an All cases table of that same file.
 */
export function canGoBack(allCasesOf: string | undefined, shownUri: string | undefined): boolean {
  return allCasesOf !== undefined && shownUri !== undefined && allCasesOf === shownUri;
}

/** T1725: the row (from 0) of run case `n` in the All cases table of `r`, if it has one. */
export function rowOfCase(r: Results | undefined, n: number): number | undefined {
  const rows = r?.tables.find((t) => t.title === ALL_CASES_TABLE)?.rows ?? [];
  const i = rows.findIndex((row) => row[0] === String(n));
  return i < 0 ? undefined : i;
}

/**
 * T1723: the file and run case that row `row` of the table titled `title`
 * stands for, when `r` is an All cases table of a file; undefined otherwise.
 */
export function caseOfRow(
  r: Results | undefined,
  title: string,
  row: number | null,
): { readonly uri: string; readonly case: number } | undefined {
  if (r?.allCasesOf === undefined || title !== ALL_CASES_TABLE || row === null) {
    return undefined;
  }
  const cell = r.tables.find((t) => t.title === ALL_CASES_TABLE)?.rows[row]?.[0];
  const n = cell === undefined || !/^[1-9][0-9]*$/.test(cell) ? NaN : Number(cell);
  return Number.isNaN(n) ? undefined : { uri: r.allCasesOf, case: n };
}

/**
 * The panel's content for answer `a` of run case `n`, numbers in `format`
 * (T131); T2864: `apart` tells the case from others of its title ("beta 5").
 */
export function resultTables(a: RunAnswer, n: number, format: NumberFormat = "avl", apart = ""): Results {
  const num = (v: unknown, d: number) => formatNumber(v, d, format);
  const c = obj((obj(a.result).cases as unknown[] | undefined)?.[0]);
  const d = obj((obj((a as unknown as Json).derivatives).cases as unknown[] | undefined)?.[0]);
  const tables: Table[] = [];
  const own = typeof c.title === "string" ? c.title : "";
  const title = apart === "" ? own : caseName(own, apart);
  const config = typeof c.configuration === "string" ? c.configuration : "";
  const heading =
    `${config === "" ? "" : `${config}, `}run case ${n}${title === "" ? "" : `: ${title}`}` +
    // T3002, T3179: a run with section polars or force options says so.
    ranWith(a);
  if (Object.keys(c).length > 0) {
    const ref = obj(c.reference);
    const xyz = Array.isArray(ref.xyz) ? (ref.xyz as unknown[]) : [];
    tables.push({
      title: "Reference",
      columns: ["", "value"],
      rows: [
        ...pairs(
          ref,
          [
            ["Sref", "Sref"],
            ["Cref", "Cref"],
            ["Bref", "Bref"],
          ],
          5,
          format,
        ),
        ...["Xref", "Yref", "Zref"].map((l, i) => [l, num(xyz[i], 5)]),
      ],
    });
    tables.push({ title: "Flight state", columns: ["", "value"], rows: pairs(obj(c.state), STATE, 5, format) });
    const controls = Array.isArray(c.controls) ? (c.controls as Json[]) : [];
    if (controls.length > 0) {
      tables.push({
        title: "Control deflections",
        columns: ["", "deflection"],
        rows: withoutRoundOff(controls, ["name", "deflection"]).map((k) => [String(k.name), num(k.deflection, 5)]),
      });
    }
    const totals = pairs(obj(c.totals), TOTALS, 5, format);
    const gap = liftGap(c, ranForces(a).includes("trailing-legs"));
    const { split_wings: splits, reference_doubts: doubts } = obj(a.result);
    const doubtful = [...splitNotes(splits), ...sizeNotes(doubts)];
    tables.push({
      title: "Forces and moments (FT)",
      columns: ["", "value"],
      rows: totals,
      ...(doubtful.length === 0 ? {} : { caption: doubtful.join("\n") }),
      ...(gap === null ? {} : { notes: totals.map(([name]) => (name === "CLtot" || name === "CLff" ? gap : null)) }),
    });
    const convergence = convergenceTable(a.convergence, a.trimConvergence, num);
    if (convergence !== undefined) {
      tables.push(convergence);
    }
    const whole = wholeAnglesTable(a.wholeAngles, c, num);
    if (whole !== undefined) {
      tables.push(whole);
    }
    const onPolars = onPolarsTable(a.decambered, obj(c.totals), num);
    if (onPolars !== undefined) {
      tables.push(onPolars);
    }
    const downwash = downwashTable(c, num);
    if (downwash !== undefined) {
      tables.push(downwash);
    }
  }
  if (Object.keys(d).length > 0) {
    const [der] = withoutRoundOff(
      [obj(d.derivatives)],
      COEFFICIENTS.flatMap((k) => RATES.map(([, s]) => `${k}${s}`)),
    );
    tables.push({
      title: "Stability derivatives (ST)",
      columns: ["", ...RATES.map(([l]) => l)],
      rows: COEFFICIENTS.map((k) => [k, ...RATES.map(([, s]) => num(der[`${k}${s}`], 6))]),
    });
    const controls = Array.isArray(d.controls) ? (d.controls as Json[]) : [];
    if (controls.length > 0) {
      tables.push({
        title: "Control derivatives (ST, per degree)",
        columns: ["", ...CONTROL_COLUMNS],
        ...controlRows(controls, obj(d.trefftz_slopes).controls, num),
      });
    }
    const designs = Array.isArray(d.designs) ? (d.designs as Json[]) : [];
    if (designs.length > 0) {
      tables.push({
        title: DESIGN_DERIVATIVES,
        columns: ["", ...CONTROL_COLUMNS],
        ...controlRows(designs, obj(d.trefftz_slopes).designs, num),
      });
    }
    tables.push({
      title: "Stability",
      columns: ["", "value"],
      rows: [
        ["Neutral point Xnp", d.neutral_point === null ? "none" : num(d.neutral_point, 6)],
        [STATIC_MARGIN, marginPercent(d) === null ? "none" : num(marginPercent(d), 3)],
        ["Clb Cnr / Clr Cnb", d.spiral === null ? "none" : num(d.spiral, 6)],
        ...pullUpRows(d, num),
      ],
    });
    if (Array.isArray(d.by_surface)) {
      tables.push(bySurfaceTable(d, Number(obj(c.reference).Cref), num));
    }
  }
  const m = obj((obj((a as unknown as Json).modes).cases as unknown[] | undefined)?.[0]);
  if (Array.isArray(m.modes)) {
    // A missing value (no period for a real eigenvalue, no time to double
    // for a stable mode) prints as "-", as `volar modes --table` does.
    const v = (x: unknown, d: number) => (x === null || x === undefined ? "-" : num(x, d));
    // T1907: with `volar modes --levels` (the volar.levels setting), each
    // mode's MIL-F-8785C level and the short period's CAP.
    const levels = (m.modes as Json[]).some((k) => typeof k.level === "string");
    // T1890: with `volar modes --conditions` (volar.conditionNumbers), each eigenvalue's condition number.
    const conditions = (m.modes as Json[]).some((k) => typeof k.condition === "number");
    // T1910: with levels, the short period's n/alpha and pair level under the table.
    const sp = (m.modes as Json[]).find((k) => k.name === "short_period" && typeof k.pair_level === "string");
    // T2732: with levels, the Dutch roll's |phi/beta| and the limits it raised.
    const dr = (m.modes as Json[]).find((k) => k.name === "dutch_roll" && typeof k.roll_sideslip === "number");
    // T1914: the category and class the levels are for, as `volar modes --table` heads its levels block.
    const lv = obj(obj((a as unknown as Json).modes).levels);
    const named = (c: unknown) => (c === "IIL" ? "II-L" : c === "IIC" ? "II-C" : String(c));
    // T2757: a caption says "-" for a number the run could not give (T3098: and the damping column).
    const said = (x: unknown, d: number) => (x === "NaN" || Number.isNaN(x) ? "-" : v(x, d));
    const noMassFile = obj((a as unknown as Json).modes).no_apparent_mass === true;
    const notes = [
      missingModesNote(m.modes as Json[]),
      ...sameNameNotes(m.same_name),
      noMassFile ? NO_APPARENT_MASS : null,
      zeroNote(m.case, m.zero),
      inertiaNote(m.case, m.odd_inertia),
      coresNote(m.case, obj((a as unknown as Json).modes).moved_by_cores),
      cgMarginNote(m.cg_margin, (x) => said(x, 4)),
      typeof lv.category === "string" && typeof lv.class === "string"
        ? `MIL-F-8785C levels, category ${lv.category}, class ${named(lv.class)}`
        : null,
      sp === undefined
        ? overdampedLine(m.modes as Json[], (x) => said(x, 4))
        : `short period: n/alpha ${said(sp.n_alpha, 4)} g/rad, pair level ${levelLabel(sp.pair_level)} (the worse of its damping level and its CAP frequency level)${overdampedNote(m.modes as Json[], (x) => said(x, 4))}`,
      // T3370: a Dutch roll of two real roots.
      overdampedLine(m.modes as Json[], (x) => said(x, 4), "dutch_roll"),
      // T2732: the Dutch roll's |phi/beta|, and the limits it raised.
      dr === undefined
        ? null
        : `Dutch roll: |phi/beta| ${said(dr.roll_sideslip, 4)}${raisedLimits(dr.omega2_phi_beta, dr.damping_frequency_rise, (x) => said(x, 4))}`,
    ].filter((n): n is string => n !== null);
    const caption = notes.length === 0 ? null : notes.join("\n");
    tables.push({
      title: MODES_TABLE,
      optionsButton: true,
      ...(noMassFile ? { massButton: true } : {}),
      columns: [
        "mode",
        "real",
        "imag",
        "freq rad/s",
        "damping",
        "period s",
        "t half s",
        "t double s",
        ...(conditions ? ["condition"] : []),
        ...(levels ? ["level", "CAP (rad/s)^2/g"] : []),
      ],
      rows: (m.modes as Json[]).map((k) => [
        modeLabel(k.name),
        v(k.re, 5),
        v(k.im, 5),
        v(k.natural_frequency, 5),
        // T3098: a mode at exactly zero has none (0/0).
        said(k.damping_ratio, 4),
        v(k.period, 4),
        v(k.time_to_half, 4),
        v(k.time_to_double, 4),
        ...(conditions ? [v(k.condition, 4)] : []),
        ...(levels ? [levelLabel(k.level), v(k.cap, 4)] : []),
      ]),
      ...(caption !== null ? { caption } : {}),
      // T1917: with levels, each named mode's row names the requirement on hover.
      ...(levels
        ? {
            notes: (m.modes as Json[]).map((k) =>
              levelNote(
                k.name,
                k.level,
                k.requirement,
                k.level_words,
                judgedNumber(k, (x) => v(x, 4)),
              ),
            ),
            // T1995: the copies and the report list them.
            notesHeading: "Levels judged by",
          }
        : {}),
      // T1637: a mode's name opens its shape.
      ...((m.modes as Json[]).some((k) => Array.isArray(k.vector))
        ? { links: (m.modes as Json[]).map((k, i) => (Array.isArray(k.vector) ? modeShapeTitle(i, k.name) : null)) }
        : {}),
      // T1640: with the steady motion the modes are about (an older `volar` doesn't give it).
      ...(typeof m.motion === "object" && m.motion !== null ? { animated: true as const } : {}),
    });
    const formulas = formulaRows(m.modes as Json[], said);
    if (formulas.length > 0) {
      tables.push({
        title: FORMULAS_TABLE,
        columns: ["mode", "real", "imag", "off by"],
        rows: formulas,
        caption: [
          "Off by: the distance from the mode's own eigenvalue, over that one's size. " +
            "With lag: the phugoid with the lag of the angle of attack and the pitch rate counted. " +
            "With roll: the Dutch roll with the airplane's roll counted.",
          ...formulaLimits(m.closed_form_limits),
        ].join("\n"),
        folded: true,
      });
    }
    const margins = marginsTable(a.margins, said);
    if (margins !== undefined) {
      tables.push(margins);
    }
    // T1634: each mode's shape, folded under the modes table.
    (m.modes as Json[]).forEach((k, i) => {
      if (Array.isArray(k.vector)) {
        tables.push({
          title: modeShapeTitle(i, k.name),
          columns: ["state", "magnitude", "phase deg"],
          rows: modeShapeRows(k.vector, format),
          folded: true,
        });
      }
    });
  }
  // T2671: AVL's shear, bending and torsion curves.
  tables.push(...shearTables(a.shear, num));
  // T1626: each surface's strips as AVL's FS listing shows them (4 decimals,
  // 3 for the centre of pressure).
  const listed = Array.isArray(c.surfaces) ? (c.surfaces as Json[]) : [];
  const sums = ["CL", "CL_surface"].map((k) => withoutRoundOff(listed, [k]));
  const surfaces = listsWithoutRoundOff(
    listed.map((f, i) => ({ ...f, ...sums[0][i], ...sums[1][i] })),
    "strips",
    // The center of pressure is a ratio too: on a strip without lift it can be of any size.
    STRIP_COLUMNS.map(([, key]) => key).filter((key) => key !== "xcp"),
  );
  const critical = criticalStrips(c);
  // T3003: when the strips' profile drag comes from more than one place.
  const allStrips = surfaces.flatMap((f) => (Array.isArray(f.strips) ? (f.strips as Json[]) : []));
  const mixed = new Set(allStrips.map((t) => t.drag_source)).size > 1;
  const factorLine = critical === null ? undefined : factorCaption([obj(a.result).kappa]).caption;
  const empty = emptyNotes(surfaces);
  if (surfaces.length > 0) {
    // T1632: one row per surface (its CL as FS prints it, on Sref and on
    // the surface's own area), then each surface's strips, folded.
    tables.push({
      title: STRIPS_TABLE,
      columns: ["surface", "strips", "CL (Sref)", "CL (Ssurf)", ...(critical === null ? [] : ["past Mcr"])],
      rows: surfaces.map((f) => [
        String(f.name),
        String(Array.isArray(f.strips) ? f.strips.length : 0),
        num(f.CL, 5),
        num(f.CL_surface, 5),
        // T2676: how many of its strips are past their critical Mach number.
        ...(critical === null
          ? []
          : [
              String(
                (Array.isArray(f.strips) ? (f.strips as Json[]) : []).filter((t) => critical.past.has(t.number)).length,
              ),
            ]),
      ]),
      links: surfaces.map((f) => stripTableTitle(String(f.name))),
      // T3651: with section polars that don't reach far enough.
      ...captionOf([
        ...empty,
        factorLine,
        a.notDecambered === undefined ? undefined : `No stall margins: ${a.notDecambered}`,
      ]),
      ...(critical !== null && critical.past.size > 0 ? { more: THREE_CHECKS } : {}),
    });
  }
  for (const [i, f] of surfaces.entries()) {
    const strips = Array.isArray(f.strips) ? (f.strips as Json[]) : [];
    tables.push({
      title: stripTableTitle(String(f.name)),
      columns: [
        "j",
        ...STRIP_COLUMNS.map(([l]) => l),
        ...(mixed ? [DRAG_FROM] : []),
        ...(critical === null ? [] : CRITICAL_COLUMNS),
      ],
      rows: strips.map((t, k) => [
        String(t.number ?? k + 1),
        // T3862: without lift the C.P. is one round-off over another, of any size.
        ...STRIP_COLUMNS.map(([, key]) =>
          key === "xcp" && key in t && t.cl === 0 ? "-" : num(t[key], key === "xcp" ? 3 : 4),
        ),
        ...(mixed ? [dragFrom(t.drag_source)] : []),
        ...(critical === null
          ? []
          : [num(t.mcr, 4), critical.past.has(t.number) ? "past" : critical.near.has(t.number) ? "near" : ""]),
      ]),
      folded: true,
      strips: true,
      ...captionOf([empty[i], factorLine]),
    });
  }
  // T1694: each surface's Delta Cp (the run's `dcp`, `--elements`), one
  // row per strip and one column per chordwise vortex from the leading
  // edge, 5 decimals as AVL's FE listing prints them; T1698: each column
  // headed by its vortex's x/c on the first strip, when the run gives it.
  for (const f of surfaces) {
    const strips = Array.isArray(f.strips) ? (f.strips as Json[]) : [];
    const n = Math.max(0, ...strips.map((t) => (Array.isArray(t.dcp) ? t.dcp.length : 0)));
    if (n === 0) {
      continue;
    }
    tables.push({
      title: dcpTableTitle(String(f.name)),
      columns: ["j", ...dcpColumns(strips[0]?.x_c, n)],
      rows: strips.map((t, k) => [
        String(t.number ?? k + 1),
        ...Array.from({ length: n }, (_, i) => num(Array.isArray(t.dcp) ? t.dcp[i] : undefined, 5)),
      ]),
      folded: true,
      strips: true,
      ...(strips.some((t) => Array.isArray(t.x_c)) ? { points: strips.map(dcpPoints) } : {}),
      ...(strips.some((t) => sidesOf(t) !== null) ? { sides: strips.map(sidesOf) } : {}),
    });
  }
  tables.push(...stallTables(a, surfaces, obj(c.totals).CL, num));
  const kappa = obj(a.result).kappa;
  const factor = critical !== null && typeof kappa === "number" ? { technologyFactor: kappa } : {};
  return { heading, tables, error: a.error, stale: a.stale, ...factor };
}

/**
 * T1620: table `t` as tab-separated text for a spreadsheet or a text file:
 * its title, the column headings, then one line per row, the cells as the
 * panel shows them (AVL's `F` format by default), lines ending in "\n".
 */
/**
 * T1798: the errors of a table's noted rows (the All cases table's failed
 * cases) as text: "case N: " and the message's first line, its further
 * lines indented by two spaces, one block per row in row order; "" when no
 * row has a note.
 */
export function errorsText(t: Table): string {
  const notes = t.notes ?? [];
  const blocks: string[] = [];
  t.rows.forEach((row, i) => {
    const note = notes[i];
    if (typeof note === "string" && note !== "") {
      const [first, ...rest] = note.split(/\r?\n/);
      blocks.push([`case ${row[0]}: ${first}`, ...rest.map((l) => `  ${l}`)].join("\n"));
    }
  });
  return blocks.length === 0 ? "" : blocks.join("\n") + "\n";
}

/** T1911: the lines of `t`'s caption (none without one). */
export function captionLines(t: Table): string[] {
  const caption = typeof t.caption === "string" && t.caption !== "" ? t.caption.split("\n") : [];
  // T1995: the rows' notes under their heading.
  const noted = (t.notes ?? []).flatMap((n, i) =>
    typeof n === "string" && n !== "" ? [`${t.rows[i]?.[0]}: ${n}`] : [],
  );
  // A conjugate pair's two rows give one line.
  const lines = [...new Set(noted)];
  return typeof t.notesHeading === "string" && lines.length > 0
    ? [...caption, `${t.notesHeading}:`, ...lines]
    : caption;
}

/**
 * Table `t` as tab-separated text: its title, headings and rows, then
 * (T1911) its caption's lines. T2991: a tab or a line end inside a cell (a
 * run case's title, a failed case's error) is a space; T3076: and none is
 * pasted as a formula, nor (T3103) a line of the caption.
 */
export function tableText(t: Table): string {
  const cell = (s: string) => spreadsheetCell(s.replace(/\s*[\t\r\n]+\s*/g, " "));
  const line = (cells: readonly string[]) => cells.map(cell).join("\t");
  return [cell(t.title), line(t.columns), ...t.rows.map(line), ...captionLines(t).map(cell)]
    .map((l) => `${l}\n`)
    .join("");
}

/**
 * T1635: table `t` as Markdown: its title as a heading, then a pipe table
 * (the first column left-aligned, the others right-aligned as the panel
 * shows numbers); a `|` in a cell is escaped, lines end in "\n". T1911: the
 * caption's lines follow as paragraphs of their own.
 */
export function tableMarkdown(t: Table): string {
  // T2990: a line end inside a cell would end the table's row.
  const cell = (s: string) =>
    s
      .replace(/\\/g, "\\\\")
      .replace(/\|/g, "\\|")
      .replace(/\s*[\r\n]+\s*/g, " ");
  const line = (cells: readonly string[]) => `| ${cells.map(cell).join(" | ")} |\n`;
  const rule = `|${t.columns.map((_, j) => (j === 0 ? " --- " : " ---: ")).join("|")}|\n`;
  const notes = captionLines(t).map((l) => `\n${l}\n`);
  return [`### ${t.title}\n\n`, line(t.columns), rule, ...t.rows.map(line), ...notes].join("");
}

/**
 * T1654: the line that names what the differences `r` carries are from
 * ("Differences from run case 2", "... from the pinned run", "... from the
 * previous run"), or null when it carries none.
 */
export function comparisonLine(r: Results): string | null {
  if (typeof r.comparedWith === "number") {
    const as = r.comparedAs === undefined ? "" : `, ${r.comparedAs}`;
    return `Differences from run case ${caseOf(r.comparedWith, r.comparedFile)}${as}`;
  }
  if (r.compared !== true) {
    return null;
  }
  if (r.comparedAll !== undefined) {
    return `Differences from the run cases of ${r.comparedAll}`;
  }
  return r.pinned === true ? "Differences from the pinned run" : "Differences from the previous run";
}

/** T2901: the name of the file `uri`. */
export function fileNameOf(uri: string): string {
  const name = uri.slice(uri.lastIndexOf("/") + 1);
  try {
    return decodeURIComponent(name);
  } catch {
    return name;
  }
}

/** T2901: run case `n`, and of which file when that isn't the shown run's: "2", "2 of glider.avl". */
export const caseOf = (n: number, file?: string): string => (file === undefined ? String(n) : `${n} of ${file}`);

/** T2893: the line shown while run case `n` (T2901: of `file`, a name) is solved for a comparison. */
export const comparingLine = (n: number, file?: string): string => `Comparing with run case ${caseOf(n, file)}...`;

/** T2893: the line shown when run case `n` gave no tables to compare with, by its run's `error` (its first line). */
export function notComparedLine(n: number, error: string | null | undefined, file?: string): string {
  const why = (error ?? "").trim().split("\n")[0].trim();
  return `Not compared with run case ${caseOf(n, file)}: ${why === "" ? "no answer" : why}`;
}

/** T3376: the line shown while case `k` of the `n` run cases of the file named `file` is solved to compare the All cases table with. */
export const comparingAllLine = (file: string, k: number, n: number): string =>
  `Comparing with the run cases of ${file} (${k} of ${n})...`;

/** T3376: the line shown when no run case of `file` solved, by the first one's error (its first line). */
export function notComparedAllLine(file: string, error: string | null | undefined): string {
  const why = (error ?? "").trim().split("\n")[0].trim();
  return `Not compared with the run cases of ${file}: ${why === "" ? "no answer" : why}`;
}

/**
 * T1654: table `t` for an export: each column with a difference in any row
 * is followed by a "<column> change" column holding the differences (the
 * text the panel shows beside the number, empty where there is none).
 */
export function withDifferenceColumns(t: Table): Table {
  const diffs = t.diffs;
  if (!Array.isArray(diffs)) {
    return t;
  }
  // T2896: a mode's first cell can hold one too: the name it had before.
  const has = t.columns.map((_, j) => diffs.some((r) => (r[j] ?? "") !== ""));
  if (!has.some(Boolean)) {
    return t;
  }
  const columns = t.columns.flatMap((c, j) => (has[j] ? [c, `${c} change`] : [c]));
  const rows = t.rows.map((r, i) => r.flatMap((cell, j) => (has[j] ? [cell, diffs[i]?.[j] ?? ""] : [cell])));
  return { ...t, columns, rows };
}

/**
 * T1641: all tables of `r` as one Markdown report: the heading as a
 * level-2 heading, then each table's `tableMarkdown`, a blank line between.
 * T1654: a compared report names the comparison under the heading and
 * holds the differences as their own columns (`withDifferenceColumns`).
 */
export function resultsMarkdown(r: Results): string {
  const line = comparisonLine(r);
  return [
    `## ${r.heading}\n`,
    ...(line === null ? [] : [`${line}.\n`]),
    ...r.tables.map((t) => tableMarkdown(withDifferenceColumns(t))),
  ].join("\n");
}

/**
 * T1660: table `t` of `r` as a table's Copy (`"text"`, `tableText`) or MD
 * (`"markdown"`, `tableMarkdown`) button puts it on the clipboard: when `r`
 * carries differences, its comparison line follows the title and the
 * differences are columns of their own (`withDifferenceColumns`).
 */
export function copiedTable(r: Results, t: Table, as: "text" | "markdown"): string {
  const line = comparisonLine(r);
  const shown = withDifferenceColumns(t);
  const body = as === "markdown" ? tableMarkdown(shown) : tableText(shown);
  if (line === null) {
    return body;
  }
  // After the title line ("Title\n" or "### Title\n\n").
  const cut = body.indexOf("\n") + (as === "markdown" ? 2 : 1);
  return body.slice(0, cut) + (as === "markdown" ? `${line}.\n\n` : `${line}\n`) + body.slice(cut);
}

/** A CSV cell (RFC 4180): quoted when it holds a comma, a quote or a line break. */
export function csvCell(s: string): string {
  return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

/**
 * T1620: all tables of `r` as CSV: the heading on the first line, then one
 * block per table (a blank line, the title, the column headings, the rows),
 * lines ending in "\r\n" as RFC 4180 has them.
 * T1654: a compared export names the comparison on the second line.
 */
export function resultsCsv(r: Results): string {
  const line = (cells: readonly string[]) => `${cells.map(csvCell).join(",")}\r\n`;
  const compared = comparisonLine(r);
  return [
    line([r.heading]),
    // T1654: the comparison on the second line, the differences as columns.
    ...(compared === null ? [] : [line([compared])]),
    ...r.tables
      .map(withDifferenceColumns)
      // T1916: and each caption line after the rows, one cell each.
      .map((t) =>
        ["\r\n", line([t.title]), line(t.columns), ...t.rows.map(line), ...captionLines(t).map((l) => line([l]))].join(
          "",
        ),
      ),
  ].join("");
}

/** T1620: the file name the export offers: "bd-case-1.csv" for bd.avl's case 1 (T1645: `ext` "md" for the report). */
export function csvFileName(avlPath: string, n: number | null, ext = "csv"): string {
  const base = avlPath.replace(/^.*[\\/]/, "").replace(/\.[^.]*$/, "");
  // T1729: the All cases table (no one case) of the file.
  return `${base === "" ? "volar" : base}-${n === null ? "all-cases" : `case-${n}`}.${ext}`;
}

/**
 * T1818: the Save JSON file name of run case `n` of the .avl file at
 * `avlPath` ("bd-case-2.volar-solve.json"), which VS Code checks against
 * docs/schema/solve.schema.json (package.json's jsonValidation).
 */
export function solveJsonFileName(avlPath: string, n: number): string {
  return csvFileName(avlPath, n, "volar-solve.json");
}

/**
 * T1818: the text Save JSON writes: the run's `volar solve --json` (or
 * `volar trim --json`) answer, indented, with a final newline (a negative
 * zero is written 0, as JSON.stringify does); undefined when the run gave
 * no JSON object.
 */
export function solveJsonText(answer: RunAnswer | null | undefined): string | undefined {
  return jsonObjectText(answer?.result);
}

/**
 * T1832: the All cases table's Save JSON text: one `volar solve --json`
 * document for every run of the table (`runs`, as Run All Cases answered
 * them): the first answer's file, run and option keys, every solved case in
 * case order, and the skipped cases (a run without an answer is skipped
 * with its error); undefined when no run gave a JSON object.
 */
export function allCasesSolveJson(runs: readonly { n: number; answer: RunAnswer | null }[]): string | undefined {
  type Doc = Record<string, unknown> & { cases?: unknown; skipped?: unknown };
  const docs = runs.map((r) => {
    const v = r.answer?.result;
    return v !== null && typeof v === "object" && !Array.isArray(v) ? (v as Doc) : undefined;
  });
  const first = docs.find((d) => d !== undefined);
  if (first === undefined) {
    return undefined;
  }
  const caseOf = (c: unknown) =>
    c !== null && typeof c === "object" && typeof (c as { case?: unknown }).case === "number"
      ? (c as { case: number }).case
      : 0;
  const cases: unknown[] = [];
  const skipped: unknown[] = [];
  runs.forEach((r, i) => {
    const d = docs[i];
    if (d === undefined) {
      skipped.push({ case: r.n, message: r.answer?.error ?? "the server gave no answer" });
      return;
    }
    cases.push(...(Array.isArray(d.cases) ? d.cases : []));
    skipped.push(...(Array.isArray(d.skipped) ? d.skipped : []));
  });
  cases.sort((a, b) => caseOf(a) - caseOf(b));
  skipped.sort((a, b) => caseOf(a) - caseOf(b));
  return `${JSON.stringify({ ...first, cases, skipped }, null, 2)}\n`;
}

/**
 * T1819: the files Save JSON writes beside the solve file at `solvePath`:
 * the run's derivatives (`volar derivs --json`) and modes (`volar modes
 * --json`) answers, when the run gave them, each named for its own schema
 * ("bd-case-2.volar-derivs.json" beside "bd-case-2.volar-solve.json"; a
 * solve file named otherwise, "x.json", gets "x.volar-derivs.json").
 */
export function extraJsonFiles(
  answer: RunAnswer | null | undefined,
  solvePath: string,
): { readonly path: string; readonly text: string }[] {
  const stem = solvePath.endsWith(".volar-solve.json")
    ? solvePath.slice(0, -".volar-solve.json".length)
    : solvePath.replace(/\.json$/i, "");
  const files: { path: string; text: string }[] = [];
  for (const [command, value] of [
    ["derivs", answer?.derivatives],
    ["modes", answer?.modes],
  ] as const) {
    const text = jsonObjectText(value);
    if (text !== undefined) {
      files.push({ path: `${stem}.volar-${command}.json`, text });
    }
  }
  return files;
}

function jsonObjectText(v: unknown): string | undefined {
  return v !== null && typeof v === "object" && !Array.isArray(v) ? `${JSON.stringify(v, null, 2)}\n` : undefined;
}

/**
 * T1729: `r` with the rows of each table titled in `orders` in that order
 * (indices into its rows, as the panel shows a sorted table); an order
 * that is not a permutation of the table's rows is left out.
 */
export function orderedResults(r: Results, orders: ReadonlyMap<string, readonly number[]>): Results {
  const permutes = (o: readonly number[], n: number) =>
    o.length === n && new Set(o).size === n && o.every((i) => Number.isInteger(i) && i >= 0 && i < n);
  const pick = <T>(xs: readonly T[] | undefined, o: readonly number[]) =>
    xs === undefined ? undefined : o.map((i) => xs[i]);
  return {
    ...r,
    tables: r.tables.map((t) => {
      const o = orders.get(t.title);
      if (o === undefined || !permutes(o, t.rows.length)) {
        return t;
      }
      const diffs = pick(t.diffs, o);
      const unlike = t.unlike === undefined ? undefined : o.flatMap((i, k) => (t.unlike?.includes(i) ? [k] : []));
      const links = pick(t.links, o);
      const points = pick(t.points, o);
      const charts = pick(t.charts, o);
      const was = pick(t.was, o);
      const sides = pick(t.sides, o);
      return {
        ...t,
        rows: o.map((i) => t.rows[i]),
        ...(diffs === undefined ? {} : { diffs }),
        ...(unlike === undefined ? {} : { unlike }),
        ...(links === undefined ? {} : { links }),
        ...(points === undefined ? {} : { points }),
        ...(charts === undefined ? {} : { charts }),
        ...(was === undefined ? {} : { was }),
        ...(sides === undefined ? {} : { sides }),
      };
    }),
  };
}

/**
 * T1621: the change from cell `before` to cell `now` as the panel shows
 * it: signed, with `now`'s decimals ("+0.01234", "-0.00100"), or 3
 * significant digits when `now` is not fixed point (T2901: whole for two
 * whole numbers, such as counts); blank when either is
 * not a number or the change rounds to zero.
 */
export function cellDifference(now: string, before: string, mode: DifferenceMode = "absolute"): string {
  const a = Number(now);
  const b = Number(before);
  if (now.trim() === "" || before.trim() === "" || !Number.isFinite(a) || !Number.isFinite(b)) {
    return "";
  }
  const fixed = /^\s*-?\d+\.(\d+)\s*$/.exec(now);
  const d = a - b;
  const whole = [now, before].every((x) => /^\s*-?\d+\s*$/.test(x));
  const decimals = fixed !== null ? fixed[1].length : whole ? 0 : undefined;
  const text = decimals !== undefined ? Math.abs(d).toFixed(decimals) : Math.abs(d).toPrecision(3);
  if (Number(text) === 0) {
    return "";
  }
  // T1665: in percent of the other value, 3 significant digits.
  if (mode === "relative") {
    return b === 0 ? "n/a" : `${d < 0 ? "-" : "+"}${Math.abs((d / b) * 100).toPrecision(3)}%`;
  }
  return `${d < 0 ? "-" : "+"}${text}`;
}

/** T2974: whether two cells differ in a way {@link cellDifference} has no number for: other text, or a number in one only. */
function textDiffers(now: string, before: string): boolean {
  const [a, b] = [now.trim(), before.trim()];
  const number = (x: string) => x !== "" && Number.isFinite(Number(x));
  return a !== b && !(number(a) && number(b));
}

/**
 * T2896: the row of `before` that is the same mode as each row of `now`
 * (rows of the modes table: name, real, imaginary), undefined for none. A
 * mode keeps its name's; of several with one name the nearest eigenvalues
 * go together, and so do the modes left over, whose name changed.
 */
export function sameModes(
  now: readonly (readonly string[])[],
  before: readonly (readonly string[])[],
): (number | undefined)[] {
  const same: (number | undefined)[] = now.map(() => undefined);
  const free = new Set(before.keys());
  const near = now.flatMap((r, i) =>
    before.map((o, k) => ({ i, k, named: r[0] === o[0], far: Math.hypot(+r[1] - +o[1], +r[2] - +o[2]) })),
  );
  // Those of one name first; a sort keeps the order of equals.
  near.sort((a, b) => Number(b.named) - Number(a.named) || a.far - b.far);
  for (const { i, k } of near) {
    if (same[i] === undefined && free.delete(k)) {
      same[i] = k;
    }
  }
  return same;
}

/** T2902: a mode's eigenvalue in the run on show, and the same mode's in the run it is compared with: [re, im]. */
export interface Move {
  readonly now: readonly [number, number];
  readonly from: readonly [number, number];
}

/**
 * T2902: how each root of `own` (`volar modes --json` of one case) with an
 * omega of 0 or more has moved from the same mode's ({@link sameModes}) of
 * `other`, whose root is taken above the axis too: one of two real roots
 * may come from either of a pair. [] unless both have modes.
 */
export function movedRoots(own: unknown, other: unknown): Move[] {
  type Root = { name?: unknown; re: number; im: number };
  const roots = (m: unknown) =>
    ((m as { cases?: { modes?: Root[] }[] } | null | undefined)?.cases?.[0]?.modes ?? []).filter(
      (r) => Number.isFinite(r.re) && Number.isFinite(r.im),
    );
  const [now, before] = [roots(own), roots(other)];
  const rows = (rs: Root[]) => rs.map((r) => [String(r.name), String(r.re), String(r.im)]);
  const same = sameModes(rows(now), rows(before));
  return now.flatMap((r, i) => {
    const b = before[same[i] ?? -1];
    return b === undefined || r.im < -1e-4 ? [] : [{ now: [r.re, r.im], from: [b.re, Math.abs(b.im)] } as Move];
  });
}

/**
 * T1621: `now` with each table's differences from the table of the same
 * title in `before`, cells matched by row name (first cell) and column
 * heading; a table, row or column that `before` lacks gets blank ones.
 * T2906: a row's charted points have those of its row in `before` beside them (`was`).
 * T2952: tables with critical Mach numbers name both runs' technology factors when these differ.
 * T2895: rows of one name match in order; T2896: a mode's by {@link sameModes}, and its shape's table with it.
 * T2958: a surface's strips match in order, whatever their numbers; with another count of them there are no
 * differences, since they stand at other places, and the caption says so.
 */
export function withDifferences(now: Results, before: Results, mode: DifferenceMode = "absolute"): Results {
  const modesOf = (r: Results) => r.tables.find((t) => t.title === MODES_TABLE)?.rows ?? [];
  const [modes, oldModes] = [modesOf(now), modesOf(before)];
  const same = sameModes(modes, oldModes);
  // The shape's table of each mode now, by its title, has the number of its mode before.
  const shapes = new Map(modes.map((r, i) => [modeShapeTitle(i, r[0]), same[i]]));
  const cells = (t: Table, r: readonly string[], old: Table | undefined, o: readonly string[] | undefined) =>
    r.map((cell, j) => {
      const at = old?.columns.indexOf(t.columns[j]) ?? -1;
      return j === 0 || o === undefined || at < 1 ? "" : cellDifference(cell, o[at] ?? "", mode);
    });
  // T2974: the rows whose differences no blank cell of theirs shows.
  const unlike = (t: Table, old: Table | undefined, partner: (i: number) => readonly string[] | undefined) => {
    const rows = t.rows.flatMap((r, i) => {
      const o = partner(i);
      const differs = r.some((cell, j) => {
        const at = old?.columns.indexOf(t.columns[j]) ?? -1;
        return j > 0 && at > 0 && textDiffers(cell, o?.[at] ?? "");
      });
      return o === undefined || differs ? [i] : [];
    });
    return rows.length === 0 ? {} : { unlike: rows };
  };
  // T2952: a change of Mcr is also the technology factor's, when that changed.
  const [factor, oldFactor] = [now.technologyFactor, before.technologyFactor];
  const factors =
    factor !== undefined && oldFactor !== undefined && factor !== oldFactor
      ? `Critical Mach numbers for technology factor ${factor}, compared with ${oldFactor} (volar.technologyFactor)`
      : undefined;
  const hasMcr = (t: Table) => t.columns.some((c) => c === PAST_MCR || CRITICAL_COLUMNS.some((x) => x === c));
  const tables = now.tables.map((t) => {
    if (t.title === MODES_TABLE) {
      const old = before.tables.find((x) => x.title === t.title);
      const diffs = t.rows.map((r, i) => {
        const o = oldModes[same[i] ?? -1];
        const d = cells(t, r, old, o);
        return o === undefined || o[0] === r[0] ? d : [`was ${o[0]}`, ...d.slice(1)];
      });
      return { ...t, diffs, ...unlike(t, old, (i) => oldModes[same[i] ?? -1]) };
    }
    const k = shapes.get(t.title);
    const title = shapes.has(t.title) ? (k === undefined ? undefined : modeShapeTitle(k, oldModes[k][0])) : t.title;
    const old = before.tables.find((x) => x.title === title);
    const rowsOf = new Map<string, number[]>();
    (old?.rows ?? []).forEach((r, i) => rowsOf.set(r[0], [...(rowsOf.get(r[0]) ?? []), i]));
    const uneven = t.strips === true && old !== undefined && old.rows.length !== t.rows.length;
    const at = t.rows.map((r, i) => (t.strips !== true ? (rowsOf.get(r[0])?.shift() ?? -1) : uneven ? -1 : i));
    const diffs = t.rows.map((r, i) => cells(t, r, old, old?.rows[at[i]]));
    const was = t.points === undefined ? {} : { was: at.map((i) => old?.points?.[i] ?? null) };
    // T2959: the surfaces that only the other run has.
    const left = t.title === STRIPS_TABLE ? [...rowsOf].flatMap(([name, rows]) => rows.map(() => name)) : [];
    const caption = [
      ...(left.length > 0 ? [`Only in the other run: ${left.join(", ")}`] : []),
      ...(uneven ? [`Strips not compared: ${t.rows.length} here, ${old.rows.length} in the other run`] : []),
      ...[old !== undefined && !uneven && hasMcr(t) ? (factors ?? t.caption) : t.caption].filter(
        (x) => x !== undefined,
      ),
    ];
    const others = unlike(t, old, (i) => old?.rows[at[i]]);
    return { ...t, diffs, ...others, ...was, ...(caption.length === 0 ? {} : { caption: caption.join("\n") }) };
  });
  return { ...now, tables, compared: true };
}
