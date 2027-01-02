// The VOLAR Model tree's nodes, built from a `volar/model` answer (T506).
// Pure functions of the model, so they can be tested without a server.

import { avlNumber } from "../numbers";
import type { Model, RunCases, Surface, Variable } from "./model";

/** A tree node: what it shows and where it jumps to. */
export interface Node {
  readonly id: string;
  readonly label: string;
  readonly description?: string;
  readonly tooltip?: string;
  /** Codicon name for the icon. */
  readonly icon: string;
  /** Show the icon in the error colour. */
  readonly error?: boolean;
  /** T3087: show the icon greyed: a surface without vortex elements. */
  readonly grey?: boolean;
  /** 0-based line to reveal when clicked. */
  readonly line?: number;
  /** Run case (from 1) to run when clicked (T119). */
  readonly runCase?: number;
  /** T136: the results panel table to show when clicked. */
  readonly results?: string;
  /** T136: the command to run when clicked (with no arguments, or with `commandCase`). */
  readonly command?: string;
  /** T1629: run `command` with the tree's file and this run case. */
  readonly commandCase?: number;
  /** T1763: run `command` with this file (a path). */
  readonly commandUri?: string;
  /** T1807: the menus' `viewItem` when it is not the node kind's own ("sweepFileFailed"). */
  readonly contextValue?: string;
  readonly children: readonly Node[];
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

function variableNodes(kind: string, vars: readonly Variable[]): Node[] {
  return vars.map((v, i) => ({
    id: `${kind}/${i}`,
    label: v.name,
    description: plural(v.uses.length, "section", "sections"),
    icon: kind === "control" ? "symbol-event" : "symbol-constant",
    line: v.uses[0]?.line,
    children: v.uses.map((u, k) => ({
      id: `${kind}/${i}/${k}`,
      label: `${u.surface}, section ${u.section}`,
      icon: "symbol-property",
      line: u.line,
      children: [],
    })),
  }));
}

/** AVL's title of a run case without one. */
export const UNNAMED = "-unnamed-";

/**
 * The "Run cases" node (T119) for a `volar/runCases` answer: one child per
 * case, which runs it when clicked; the reason on the node when there are
 * none.
 */
/** T136: what the tree keeps of a run: each surface's name and strip cl. */
export interface RunSummary {
  /** T1843: not there when the answer has no strip forces. */
  readonly surfaces?: readonly {
    readonly name: string;
    readonly strips: readonly { readonly cl: unknown }[];
    /** T3113: the place of the surface it is the image of, null for the file's own; not there from an older program. */
    readonly image_of?: number | null;
  }[];
  /** T1719: the solve's total CL and alpha (degrees), when it gives them. */
  readonly CL?: number;
  readonly alpha?: number;
  /** T1720: the run failed: the first line of its error (no results then). */
  readonly failed?: string;
}

/** T1720: the summary of a failed run: the first line of its error. */
export function failedRun(error: string | null): RunSummary {
  const first = (error ?? "")
    .split("\n")
    .find((l) => l.trim() !== "")
    ?.trim();
  return { surfaces: [], failed: first ?? "no message" };
}

/** The run summary of a `volar solve --json` result, or undefined. */
export function runSummary(result: unknown): RunSummary | undefined {
  const c = (
    result as { cases?: { surfaces?: unknown; totals?: { CL?: unknown }; state?: { alpha?: unknown } }[] } | null
  )?.cases?.[0];
  // T1843: a run without its strips still has its forces and derivatives.
  if (!Array.isArray(c?.surfaces) && (c?.surfaces !== undefined || typeof c?.totals !== "object")) {
    return undefined;
  }
  const CL = c.totals?.CL;
  const alpha = c.state?.alpha;
  return {
    ...(typeof CL === "number" ? { CL } : {}),
    ...(typeof alpha === "number" ? { alpha } : {}),
    ...(c.surfaces === undefined
      ? {}
      : {
          surfaces: (c.surfaces as { name?: unknown; strips?: unknown; image_of?: unknown }[]).map((f) => ({
            name: String(f.name),
            ...(typeof f.image_of === "number" || f.image_of === null ? { image_of: f.image_of } : {}),
            strips: Array.isArray(f.strips) ? (f.strips as { cl: unknown }[]).map((t) => ({ cl: t.cl })) : [],
          })),
        }),
  };
}

/**
 * T2877: the surface that surface `i` is the `YDUPLICATE` image of, or
 * undefined for one of the file's own. AVL puts an image right after its
 * surface and names it "NAME (YDUP)", cut at its titles' 40 characters:
 * that tells where a run from an older program has no `image_of` (T3113).
 */
export function imageOf(
  surfaces: readonly { readonly name?: unknown; readonly image_of?: unknown }[],
  i: number,
): string | undefined {
  const names = surfaces.map((f) => String(f.name));
  const place = surfaces[i].image_of;
  if (place === null || typeof place === "number") {
    return place === null ? undefined : names[place];
  }
  const own = i > 0 ? names[i - 1] : undefined;
  return own !== undefined && names[i] !== own && names[i] === `${own} (YDUP)`.slice(0, 40).trimEnd() ? own : undefined;
}

/** T136: the results nodes under run case `n` once it has run. */
export function resultNodes(n: number, run: RunSummary): Node[] {
  const id = `runcase/${n}`;
  const cl = (v: unknown) => (typeof v === "number" ? `cl ${avlNumber(v, 4)}` : "");
  const strips = (surfaces: NonNullable<RunSummary["surfaces"]>): Node => {
    // T2877: the images' strips are counted apart as well.
    const of = surfaces.map((_, i) => imageOf(surfaces, i));
    const sum = (fs: typeof surfaces) => fs.reduce((k, f) => k + f.strips.length, 0);
    const images = sum(surfaces.filter((_, i) => of[i] !== undefined));
    return {
      id: `${id}/strips`,
      label: "Strips",
      description: `${sum(surfaces)} strips${images > 0 ? ` (${images} in images)` : ""}`,
      icon: "list-flat",
      // T1632: the table with a row per surface.
      results: "Strips",
      children: surfaces.map((f, i) => ({
        id: `${id}/strips/${i}`,
        label: f.name,
        description: `${f.strips.length} strips`,
        ...(of[i] === undefined ? {} : { tooltip: `YDUPLICATE image of ${of[i]}` }),
        icon: "symbol-class",
        children: f.strips.map((t, k) => ({
          id: `${id}/strips/${i}/${k}`,
          label: `Strip ${k + 1}`,
          description: cl(t.cl),
          icon: "symbol-field",
          children: [],
        })),
      })),
    };
  };
  return [
    { id: `${id}/forces`, label: "Forces", icon: "symbol-number", results: "Forces and moments (FT)", children: [] },
    {
      id: `${id}/derivatives`,
      label: "Derivatives",
      icon: "symbol-operator",
      results: "Stability derivatives (ST)",
      children: [],
    },
    ...(run.surfaces === undefined ? [] : [strips(run.surfaces)]),
    {
      id: `${id}/modes`,
      contextValue: "modes",
      label: "Modes",
      description: "eigenvalues",
      icon: "pulse",
      command: "volar.showModes",
      commandCase: n,
      children: [],
    },
  ];
}

export function runCasesNode(rc: RunCases, runs: ReadonlyMap<number, RunSummary> = new Map()): Node {
  if (rc.error !== null) {
    return {
      id: "runcases",
      label: "Run cases",
      description: "error",
      tooltip: rc.error,
      icon: "error",
      error: true,
      children: [],
    };
  }
  const base = rc.run === null ? undefined : rc.run.split(/[\\/]/).pop();
  return {
    id: "runcases",
    label: `Run cases (${rc.cases.length})`,
    description: base ?? "AVL's default case",
    tooltip: rc.run ?? "No .run file beside the .avl file: AVL's one default case.",
    icon: "run-all",
    children: rc.cases.map((c) => ({
      id: `runcase/${c.number}`,
      label: c.title === UNNAMED || c.title === "" ? `Case ${c.number}` : `Case ${c.number}: ${c.title}`,
      description: caseDescription(c),
      tooltip: caseTooltip(c, runs.get(c.number)),
      // T1720: a case whose last run failed shows an error icon (and no results).
      icon: caseIcon(c, runs.get(c.number)),
      runCase: c.number,
      children:
        runs.has(c.number) && runs.get(c.number)?.failed === undefined
          ? resultNodes(c.number, runs.get(c.number) as RunSummary)
          : [],
    })),
  };
}

/** A run case node's icon: its last run failed (T1720), no command can trim it (T3571), it needs no trim, or it does. */
function caseIcon(c: RunCases["cases"][number], run?: RunSummary): string {
  return run?.failed !== undefined
    ? "error"
    : c.cantTrim !== undefined
      ? "warning"
      : c.trim.length === 0
        ? "play"
        : "debug-alt";
}

/** T3571: what the lists of run cases say of one that no command can trim; undefined of any other. */
export function cantTrim(c: Pick<RunCases["cases"][number], "cantTrim">): string | undefined {
  return c.cantTrim === undefined ? undefined : `can't be trimmed: ${c.cantTrim}`;
}

/**
 * T2835: what tells run case `c` from the file's other cases of its title
 * and trims: "beta 5", or a trimmed variable's target ("CL 0.7", "Cm
 * pitchmom 0.1"), joined by commas; "" when nothing does, or nothing needs
 * to. `CL` targets are left out when the text beside it names them.
 */
export function caseApart(c: Pick<RunCases["cases"][number], "apart">, named: "" | "CL" = ""): string {
  return (c.apart ?? [])
    .filter((k) => k.constraint !== named)
    .map((k) => `${k.constraint.replace(/\s+/g, " ")} ${k.value}`)
    .join(", ");
}

/**
 * T2837, T2864: the name of a run case of title `title` with `apart` telling
 * it from others: "Cruise", "Cruise, beta 5", without a title "beta 5", or
 * "" without either.
 */
export function caseName(title: string, apart: string): string {
  const own = title.trim() === UNNAMED ? "" : title.trim();
  return [own, apart].filter((t) => t !== "").join(", ");
}

/** T2835: `title` with what tells the case apart after it: "-unnamed- (beta 5)". */
export function titleApart(title: string, apart: string): string {
  return apart === "" ? title : title === "" ? apart : `${title} (${apart})`;
}

/**
 * A run case node's description: "untrimmed", or "trims " and the trimmed
 * variables, T1678: a CL target after its variable ("trims alpha (CL 0.7),
 * elevator, rudder"); T2835: after what tells the case apart ("beta 5,
 * trims alpha (CL 1.16647), aileron"). T3571: or why it can't be trimmed.
 */
export function caseDescription(c: RunCases["cases"][number]): string {
  const apart = caseApart(c, "CL");
  const lead = apart === "" ? "" : `${apart}, `;
  // T3571.
  const cant = cantTrim(c);
  if (cant !== undefined) {
    return `${lead}${cant}`;
  }
  if (c.trim.length === 0) {
    return `${lead}untrimmed`;
  }
  const cl = new Map((c.constraints ?? []).filter((k) => k.constraint === "CL").map((k) => [k.variable, k.value]));
  const trims = c.trim.map((v) => {
    const target = cl.get(v);
    return target === undefined ? v : `${v} (CL ${target})`;
  });
  return `${lead}trims ${trims.join(", ")}`;
}

/**
 * T1677: a run case node's tooltip: "Run case N", then each trimmed
 * variable's constraint and target on its own line ("alpha → CL 0.7"), or
 * "untrimmed"; T3317: then its center of gravity, "center of gravity: x
 * 3.4", when the server gives it; T1718: then the case's level-flight pair, "level flight:
 * CL 0.7 at velocity 5.64806 m/s", when it has a velocity; T1719: then,
 * once it has run (`run`), "last run: CL 0.700 at alpha 2.78 deg"
 * (T1720: or "last run failed: MESSAGE").
 */
export function caseTooltip(c: RunCases["cases"][number], run?: RunSummary): string {
  const list = c.constraints ?? [];
  const lines =
    list.length > 0
      ? list.map((k) => `${k.variable} → ${k.constraint.replace(/\s+/g, " ")} ${k.value}`)
      : [c.trim.length === 0 ? "untrimmed" : `trims ${c.trim.join(", ")}`];
  const l = c.level;
  const level =
    l !== undefined && l.velocity > 0
      ? [`level flight: CL ${l.CL} at velocity ${l.velocity}${l.velocityUnit ? ` ${l.velocityUnit}` : ""}`]
      : [];
  // T3317: in the .avl file's lengths, which the .mass file's length unit doesn't name.
  const place = c.xCg === undefined ? [] : [`center of gravity: x ${c.xCg}`];
  // T1719: the last solve's CL and alpha, once the case has run.
  const last =
    run?.CL !== undefined && run.alpha !== undefined
      ? [`last run: CL ${avlNumber(run.CL, 3)} at alpha ${avlNumber(run.alpha, 2)} deg`]
      : [];
  // T1720: or the failure of the last run.
  const failed = run?.failed !== undefined ? [`last run failed: ${run.failed}`] : [];
  // T3571: why it can't be trimmed, before what it trims.
  const cant = cantTrim(c);
  if (cant !== undefined) {
    lines.unshift(cant);
  }
  return [`Run case ${c.number}`, ...lines, ...place, ...level, ...last, ...failed].join("\n");
}

/**
 * T1763: the "Sweeps" node: one child per sweep file (paths) that sweeps
 * the model; a click opens it in the sweep editor.
 */
export function sweepsNode(
  files: readonly string[],
  descriptions: ReadonlyMap<
    string,
    { text: string; error: boolean; failed?: string; refused?: string; mach?: string; trims?: string; uses?: string }
  > = new Map(),
): Node {
  return {
    id: "sweeps",
    label: `Sweeps (${files.length})`,
    tooltip: "The sweep files beside the .avl file that sweep it",
    icon: "graph-line",
    children: files.map((f) => {
      const name = f.split(/[\\/]/).pop() ?? f;
      return {
        id: `sweeps/${name}`,
        label: name,
        // T1783: a written CSV's failed rows under the path.
        // T1939: and a derived expression's division by zero.
        // T2212: and a refused Mach value.
        // T2363: and the base case's trims the sweep drops.
        // T3096: first what the sweep uses.
        tooltip: [
          f,
          descriptions.get(f)?.uses,
          descriptions.get(f)?.refused,
          descriptions.get(f)?.mach,
          descriptions.get(f)?.trims,
          descriptions.get(f)?.failed,
        ]
          .filter((x) => x !== undefined)
          .join("\n"),
        // T1766: the point count and sampling, or why it does not parse.
        ...(descriptions.get(f) === undefined ? {} : { description: descriptions.get(f)?.text }),
        icon:
          descriptions.get(f)?.error === true
            ? "error"
            : descriptions.get(f)?.failed !== undefined ||
                descriptions.get(f)?.refused !== undefined ||
                descriptions.get(f)?.mach !== undefined
              ? "warning"
              : "list-tree",
        ...(descriptions.get(f)?.error === true ? { error: true } : {}),
        // T1807: failed rows offer Copy Failed Points as Parameters.
        ...(descriptions.get(f)?.failed !== undefined ? { contextValue: "sweepFileFailed" } : {}),
        command: "volar.openSweepEditor",
        commandUri: f,
        children: [],
      };
    }),
  };
}

/** T3087, T4048: a surface node's tooltip, the editor's notes first, and whether it is greyed: without vortex elements. */
function surfaceNote(s: Surface, thickness: number): Pick<Node, "tooltip" | "grey"> {
  const flat = flatTooltip(s.noThickness ?? [], s.sections.length, thickness);
  const lines = [s.noVortices, ...(s.doubts ?? []), flat].filter((line) => line !== undefined);
  const tooltip = lines.length === 0 ? undefined : lines.join("\n");
  return s.noVortices === undefined ? { tooltip } : { grey: true, tooltip };
}

/**
 * T2971: a surface node's tooltip: what Export STL does with the surface
 * when some of its `count` sections (`flat`, their numbers) have no
 * thickness, with `volar.stlFlatThickness` set to `thickness`; undefined
 * for a surface whose sections all have one.
 */
export function flatTooltip(flat: readonly number[], count: number, thickness: number): string | undefined {
  if (flat.length === 0) {
    return undefined;
  }
  const what =
    flat.length === count
      ? "No thickness"
      : flat.length === 1
        ? `Section ${flat[0]} has no thickness`
        : `Sections ${flat.slice(0, -1).join(", ")} and ${flat[flat.length - 1]} have no thickness`;
  const then =
    thickness > 0
      ? `Export STL gives ${flat.length === count ? "it" : flat.length === 1 ? "that section" : "those sections"} ${Number((100 * thickness).toPrecision(6))} % of the chord`
      : "Export STL leaves the surface out";
  return `${what}: ${then} (setting volar.stlFlatThickness)`;
}

/** The top-level nodes for a model, with its run cases when given (T119). */
export function buildNodes(
  m: Model,
  runCases?: RunCases,
  runs?: ReadonlyMap<number, RunSummary>,
  sweeps: readonly string[] = [],
  sweepDescriptions: ReadonlyMap<string, { text: string; error: boolean }> = new Map(),
  flatThickness = 0,
): Node[] {
  const config: Node = (() => {
    const base = { id: "config", icon: "settings-gear", line: m.title?.line, children: [] };
    if (m.status === "error" && m.error !== null) {
      return {
        ...base,
        label: m.title?.name ?? "Configuration",
        description: `error, line ${m.error.line + 1}`,
        tooltip: m.error.message,
        icon: "error",
        error: true,
        line: m.error.line,
      };
    }
    const h = m.header;
    const warn = m.warnings > 0 ? `, ${plural(m.warnings, "warning", "warnings")}` : "";
    return {
      ...base,
      label: m.title?.name ?? "Configuration",
      description: h === null ? undefined : `Mach ${h.mach}, Sref ${h.sref}${warn}`,
      tooltip:
        m.summary === null
          ? undefined
          : `${m.summary.surfaces} surfaces, ${m.summary.strips} strips, ${m.summary.vortices} vortices (images included)`,
      icon: m.warnings > 0 ? "warning" : "settings-gear",
    };
  })();
  const surfaces: Node = {
    id: "surfaces",
    label: `Surfaces (${m.surfaces.length})`,
    icon: "symbol-class",
    children: m.surfaces.map((s, i) => ({
      id: `surface/${i}`,
      label: s.name,
      description: s.detail ?? undefined,
      ...surfaceNote(s, flatThickness),
      icon: "symbol-class",
      line: s.line,
      children: s.sections.map((sec) => ({
        id: `surface/${i}/section/${sec.index}`,
        label: `Section ${sec.index}`,
        description: sec.detail ?? undefined,
        // T2584: "NACA 2412: thickness ..., camber ...".
        ...(typeof sec.airfoil === "string" ? { tooltip: sec.airfoil } : {}),
        icon: "symbol-property",
        line: sec.line,
        children: [
          ...sec.controls.map((c, k) => ({
            id: `surface/${i}/section/${sec.index}/control/${k}`,
            label: c.name,
            description: "control",
            icon: "symbol-event",
            line: c.line,
            children: [],
          })),
          ...sec.designs.map((d, k) => ({
            id: `surface/${i}/section/${sec.index}/design/${k}`,
            label: d.name,
            description: "design",
            icon: "symbol-constant",
            line: d.line,
            children: [],
          })),
        ],
      })),
    })),
  };
  const bodies: Node = {
    id: "bodies",
    label: `Bodies (${m.bodies.length})`,
    icon: "symbol-struct",
    children: m.bodies.map((b, i) => ({
      id: `body/${i}`,
      label: b.name,
      description: b.detail ?? undefined,
      icon: "symbol-struct",
      line: b.line,
      children: [],
    })),
  };
  const controls: Node = {
    id: "controls",
    label: `Controls (${m.controls.length})`,
    icon: "symbol-event",
    children: variableNodes("control", m.controls),
  };
  const designs: Node = {
    id: "designs",
    label: `Design variables (${m.designs.length})`,
    icon: "symbol-constant",
    children: variableNodes("design", m.designs),
  };
  const nodes = [config, surfaces, bodies, controls, designs];
  const all = runCases === undefined ? nodes : [...nodes, runCasesNode(runCases, runs)];
  // T1763: only when some sweep file sweeps this model.
  return sweeps.length === 0 ? all : [...all, sweepsNode(sweeps, sweepDescriptions)];
}

/** The number on the view's badge: 1 for an error, else the warning count. */
export function badgeCount(m: Model): number {
  return m.status === "error" ? 1 : m.warnings;
}

/**
 * T1619: the `.run` file beside the `.avl` file at `avl` (a path with `/`
 * or `\\` separators), named as AVL names it: the file name up to its
 * first dot, then `.run` (`volar_io::case::companion_path`).
 */
export function runFileOf(avl: string): string {
  const cut = Math.max(avl.lastIndexOf("/"), avl.lastIndexOf("\\"));
  const dir = avl.slice(0, cut + 1);
  const name = avl.slice(cut + 1);
  const dot = name.indexOf(".");
  return `${dir}${dot < 0 ? `${name.trimEnd()}.` : name.slice(0, dot + 1)}run`;
}

/** T1619: whether paths `a` and `b` name one file (on Windows, ignoring case: VS Code gives `d:` or `D:`). */
export function sameFile(a: string, b: string, platform: string = process.platform): boolean {
  return platform === "win32" ? a.toLowerCase() === b.toLowerCase() : a === b;
}
