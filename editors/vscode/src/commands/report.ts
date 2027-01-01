// The `volar/run` answer and how the output channel shows it (T119); free of
// the vscode module so unit tests can load it.

/** The `volar/run` answer (docs/vscode-model.md). */
export interface RunAnswer {
  readonly schema: number;
  readonly ok: boolean;
  readonly result: unknown;
  readonly error: string | null;
  /** The editor's text differs from the saved file, which is what ran. */
  readonly stale: boolean;
  /** `volar derivs --json` for the case (T120), when asked for. */
  readonly derivatives?: unknown;
  /** `volar modes --json` for the case (T1629), when asked for. */
  readonly modes?: unknown;
  /** The `convergence` object of `volar solve --convergence --json` (T2827), when asked for. */
  readonly convergence?: unknown;
  /** T3153: the `margins` of `volar modes --margins 1,0 --json` (`down`) and of `1,3` (`up`), with the modes. */
  readonly margins?: unknown;
  /** T3791: the `trim_convergence` object of `volar trim --trim-convergence --json`, with `convergence`. */
  readonly trimConvergence?: unknown;
  /** The `whole_angle_trim` object of `volar trim --whole-angles --json` (T3245), when asked for. */
  readonly wholeAngles?: unknown;
  /** The `decambered` object of `volar solve --decamber --json` (T3651), when asked for. */
  readonly decambered?: unknown;
  /** T3651: why there is none, such as a strip's angle past its polar's last one. */
  readonly notDecambered?: string;
  /** T3658: the polars ended too early for it and were carried on: from which angles they are made up. */
  readonly madeUpPolars?: string;
  /** `volar shear --torsion --json` for the case (T2671), when asked for. */
  readonly shear?: unknown;
  /** T2961: the files of another .avl file whose run cases this one flew, such as "bd.run and bd.mass". */
  readonly casesFrom?: string;
  /** T3059: the `NAME.polars` that `volar/stall` misses. */
  readonly needsPolars?: string;
}

/** One finished run: what was asked and the answer. */
export interface RunEvent {
  readonly uri: string;
  readonly case: number;
  readonly answer: RunAnswer | null;
  /** T2864: what tells the case from the others of its title (T2835), "" when nothing does. */
  readonly apart?: string;
  /** T1629: the run also asked for the case's modes (a re-run asks again). */
  readonly modes?: boolean;
  /** T3298: with the case by itself (a re-run does so again). */
  readonly fresh?: boolean;
  /** T2827: the run also checked the mesh convergence (the re-run on save doesn't: it solves again at twice the counts). */
  readonly convergence?: boolean;
  /** T3245: the run also trimmed with the controls turned by their whole angles (the re-run on save doesn't). */
  readonly wholeAngles?: boolean;
  /** T3250: the run also asked for the flow's sources at each vortex (a re-run asks again). */
  readonly downwash?: boolean;
  /** T2671: the run also asked for the shear, bending and torsion curves (a re-run asks again). */
  readonly shear?: boolean;
  /** T1630: the run trimmed alpha to this CL (a re-run trims again). */
  readonly trimCl?: number;
  /** T1648: the run trimmed for level flight at this velocity. */
  readonly trimVelocity?: number;
  /** T3895: the run trimmed for a pull-up with the lift at so many times the weight. */
  readonly trimLoadFactor?: number;
  /** T3316: the center of gravity's x the run had instead of the run case's. */
  readonly trimCg?: number;
  /** T3914: the static margin, in percent of Cref, the run put the center of gravity at. */
  readonly trimStaticMargin?: number;
  /** T1648: the controls the run trimmed to zero moment. */
  readonly zeroMoments?: ZeroMoments;
}

/**
 * T3654: the result of a run for the 3D view: each strip with its
 * `stall_margin` from the answer's `decambered`, where that has one, and
 * (T3658) `made_up`, true where its polar is made up at its angle.
 */
export function resultWithMargins(answer: RunAnswer | null): unknown {
  type Strips = { strips?: { number?: unknown }[] };
  type Result = { cases?: ({ surfaces?: Strips[] } | undefined)[] } | null | undefined;
  const result = answer?.result as Result;
  type Stall = { strips?: { strip: unknown; margin: unknown }[]; made_up?: unknown[] } | null | undefined;
  const stall = answer?.decambered as Stall;
  const on = stall?.strips;
  const first = result?.cases?.[0];
  if (!Array.isArray(on) || !Array.isArray(first?.surfaces)) {
    return result;
  }
  const margins = new Map(on.map((s) => [s.strip, s.margin]));
  const madeUp = new Set(stall?.made_up ?? []);
  const surfaces = first.surfaces.map((f) =>
    Array.isArray(f.strips)
      ? {
          ...f,
          strips: f.strips.map((s) => ({
            ...s,
            stall_margin: margins.get(s.number) ?? null,
            ...(madeUp.has(s.number) ? { made_up: true } : {}),
          })),
        }
      : f,
  );
  return { ...result, cases: [{ ...first, surfaces }] };
}

/** T2903: a run that the one on show, case `case` of file `uri`, is compared with. */
export interface ComparedRun {
  readonly uri: string;
  readonly case: number;
  /** What it is: "case 2", "case 2, trimmed to CL 0.5" or "the pinned run". */
  readonly label: string;
  readonly answer: RunAnswer | null;
  /** T2902: the answer of the run on show itself. */
  readonly own: RunAnswer | null;
}

/** T1648: controls trimmed to zero pitching (Cm), rolling (Cl) and yawing (Cn) moment, by name. */
export interface ZeroMoments {
  readonly cm?: readonly string[];
  readonly roll?: readonly string[];
  readonly yaw?: readonly string[];
}

/** The three moments a control can be trimmed to zero, as `volar/run`'s `zeroMoments` keys name them. */
export const MOMENTS = [
  { key: "cm", coefficient: "Cm", moment: "pitching moment" },
  { key: "roll", coefficient: "Cl", moment: "rolling moment" },
  { key: "yaw", coefficient: "Cn", moment: "yawing moment" },
] as const;

/** What a run asks for besides the solve and its derivatives. */
export interface RunOptions {
  /** T1629: the case's modes (`volar modes --json`). */
  readonly modes?: boolean;
  /** T3298: the modes of the case by itself (`volar modes --fresh`), only with `modes`. */
  readonly fresh?: boolean;
  /** T3271: with `modes`, a file for them as AVL's eigenvalue file (`volar modes --eig`), in the place of one that is there. */
  readonly eig?: string;
  /** T2827: how far CL and CDind are from an endlessly fine mesh (`volar solve --convergence`), T3205: of the trimmed state with a trim (`volar trim --convergence`). */
  readonly convergence?: boolean;
  /** T3245: the case trimmed again with its controls turned by their whole angles (`volar trim --whole-angles`). */
  readonly wholeAngles?: boolean;
  /** T3250: where the flow at the surfaces behind another one comes from (`--elements=normalwash`). */
  readonly downwash?: boolean;
  /** T2671: the shear, bending and torsion along each surface (`volar shear --torsion`), T3201: of the trimmed state with a trim. */
  readonly shear?: boolean;
  /** T1630: trim alpha to this CL (`volar trim --cl`), not with `modes`. */
  readonly trimCl?: number;
  /** T1648: trim for level flight at this velocity (`volar trim --velocity`), not with `trimCl` or `modes`. */
  readonly trimVelocity?: number;
  /** T3895: trim for a pull-up with the lift at so many times the weight (`volar trim --load-factor`), at `trimVelocity` or the run case's speed; not with `trimCl` or `modes`. */
  readonly trimLoadFactor?: number;
  /** T3316: the center of gravity's x, in the .avl file's lengths (`volar trim --cg`), with or without the other targets. */
  readonly trimCg?: number;
  /** T3914: the static margin, in percent of Cref, to put the center of gravity at (`volar trim --static-margin`), not with `trimCg`. */
  readonly trimStaticMargin?: number;
  /** T1648: controls to trim to zero moment (`--cm-zero`, `--roll-zero`, `--yaw-zero`), not with `modes`. */
  readonly zeroMoments?: ZeroMoments;
}

/** T1648: `zeroMoments` with only its non-empty lists, or undefined when it names no control. */
export function zeroMomentsParam(z: ZeroMoments | undefined): ZeroMoments | undefined {
  const out: Record<string, readonly string[]> = {};
  for (const m of MOMENTS) {
    const names = z?.[m.key] ?? [];
    if (names.length > 0) {
      out[m.key] = [...names];
    }
  }
  return Object.keys(out).length === 0 ? undefined : out;
}

/**
 * T3298: whether `error` is `volar modes`'s about a run case that trims by
 * itself, but not from the state that another one leaves (T3297).
 */
export function trimsAlone(error: string | null | undefined): boolean {
  return error?.includes("volar modes --fresh takes every case by itself") === true;
}

/** T3002: the section polars' side file the run `a` had (`volar.sectionPolars`), such as "test.polars"; undefined for none. */
export function ranPolars(a: RunAnswer | null): string | undefined {
  const file = (a?.result as { polars?: unknown } | null | undefined)?.polars;
  return typeof file === "string" ? file : undefined;
}

/**
 * T3179: the force options the run `a` had (`volar.forceOptions`), by their
 * names there: from its result's `force_options`, which `volar solve` has at
 * the top and `volar modes` in each case; none for a run without them.
 */
export function ranForces(a: RunAnswer | null): string[] {
  type Told = { force_options?: { trailing_legs?: unknown; profile_drag?: unknown; body_velocity?: unknown } | null };
  const result = a?.result as (Told & { cases?: Told[] }) | null | undefined;
  const told = result?.force_options ?? (Array.isArray(result?.cases) ? result.cases[0]?.force_options : undefined);
  return [
    ...(told?.trailing_legs === true ? ["trailing-legs"] : []),
    ...(told?.profile_drag === false ? ["no-profile-drag"] : []),
    ...(told?.body_velocity === true ? ["body-velocity"] : []),
  ];
}

const FORCE_WORDS: Record<string, string> = {
  "trailing-legs": "with the trailing legs' forces",
  "no-profile-drag": "without profile drag",
  "body-velocity": "with the bodies' velocity at the vortices",
};

/**
 * T3207: what the stall curve says of the force options `names` that the runs
 * have (`volar.forceOptions`): they don't change it; "" without any.
 */
export function withoutForces(names: readonly string[]): string {
  return names.length === 0
    ? ""
    : `Drawn without the runs' force options (${names.join(", ")}): this lift is the strips' circulation, which they don't change.`;
}

/** T3002, T3179: what a heading says of the run `a`'s settings: ", with test.polars, with the trailing legs' forces". */
export function ranWith(a: RunAnswer | null): string {
  const polars = ranPolars(a);
  const said = [...(polars === undefined ? [] : [`with ${polars}`]), ...ranForces(a).map((f) => FORCE_WORDS[f])];
  return said.map((s) => `, ${s}`).join("");
}

/** T2694: the `volar/run` parameters for the vortex forces of the run `e`: its case and trim, nothing else. */
export function forcesParams(e: RunEvent): Record<string, unknown> {
  const { trimCl, trimVelocity, trimLoadFactor, trimCg, trimStaticMargin, zeroMoments } = e;
  return {
    ...runParams(e.uri, e.case, { trimCl, trimVelocity, trimLoadFactor, trimCg, trimStaticMargin, zeroMoments }),
    derivatives: false,
    criticalMach: false,
    forces: true,
    // T3002: with the section polars the run had, whatever the setting is now.
    ...(ranPolars(e.answer) === undefined ? {} : { sectionPolars: true }),
    // T3179: and its force options.
    ...(ranForces(e.answer).length === 0 ? {} : { forceOptions: ranForces(e.answer) }),
  };
}

/** T2944: the technology factor `volar solve --critical-mach` takes by itself, a conventional section's. */
export const USUAL_FACTOR = 0.87;

/** What the settings add to a run; with modes: T1907's `volar.levels`, T1890's `volar.conditionNumbers`. */
export interface ModesSettings {
  readonly levels?: string;
  readonly conditionNumbers?: boolean;
  /** T2944: `volar.technologyFactor`, for the strips' critical Mach numbers of every run. */
  readonly technologyFactor?: number;
  /** T3002: `volar.sectionPolars`, every run with the NAME.polars beside its file. */
  readonly sectionPolars?: boolean;
  /** T3179: `volar.forceOptions`, AVL's force options of every run. */
  readonly forceOptions?: readonly string[];
}

/**
 * The `volar/run` parameters for case `n` of the document `uri` (docs/vscode-model.md);
 * with the modes, `levels` when not empty (T1907) and `conditions` when asked (T1890);
 * T2961: `casesOf`, the `.avl` file whose run cases it flies when it has no `.run` file.
 */
export function runParams(
  uri: string,
  n: number,
  opts: RunOptions = {},
  settings: ModesSettings = {},
  casesOf?: string,
): Record<string, unknown> {
  const levels = settings.levels ?? "";
  const forces = settings.forceOptions ?? [];
  // T3651: which strips stall on the polars; not with the force options that `--decamber` refuses.
  const stalls = settings.sectionPolars === true && !forces.some((f) => f !== "no-profile-drag");
  return {
    textDocument: { uri },
    case: n,
    derivatives: true,
    // T1691: each strip's Delta Cp, for the 3D panel.
    elements: true,
    // T3648: and the pressures on both sides of its panels.
    pressures: true,
    // T2676: and its critical Mach number.
    criticalMach: true,
    ...(settings.technologyFactor !== undefined && settings.technologyFactor !== USUAL_FACTOR
      ? { technologyFactor: settings.technologyFactor }
      : {}),
    ...(settings.sectionPolars === true ? { sectionPolars: true } : {}),
    ...(stalls ? { decamber: true } : {}),
    ...(forces.length > 0 ? { forceOptions: forces } : {}),
    ...(opts.modes === true ? { modes: true } : {}),
    ...(opts.modes === true && opts.fresh === true ? { fresh: true } : {}),
    ...(opts.modes === true && opts.eig !== undefined ? { eig: opts.eig } : {}),
    ...(opts.convergence === true ? { convergence: true } : {}),
    ...(opts.wholeAngles === true ? { wholeAngles: true } : {}),
    ...(opts.downwash === true ? { downwash: true } : {}),
    ...(opts.shear === true ? { shear: true } : {}),
    ...(opts.modes === true && levels !== "" ? { levels } : {}),
    ...(opts.modes === true && settings.conditionNumbers === true ? { conditions: true } : {}),
    ...(opts.trimCl !== undefined ? { trimCl: opts.trimCl } : {}),
    ...(opts.trimVelocity !== undefined ? { trimVelocity: opts.trimVelocity } : {}),
    ...(opts.trimLoadFactor !== undefined ? { trimLoadFactor: opts.trimLoadFactor } : {}),
    ...(opts.trimCg !== undefined ? { trimCg: opts.trimCg } : {}),
    ...(opts.trimStaticMargin !== undefined ? { trimStaticMargin: opts.trimStaticMargin } : {}),
    ...(zeroMomentsParam(opts.zeroMoments) !== undefined ? { zeroMoments: zeroMomentsParam(opts.zeroMoments) } : {}),
    ...(casesOf === undefined ? {} : { casesOf }),
  };
}

/**
 * T1648: what a run does, for its progress message: "solving", or the
 * trim's targets, such as "trimming to V 230, elevator to Cm = 0".
 * T3914: `found` is where a static margin put the center of gravity, once known.
 */
export function runDescription(opts: RunOptions, found?: number): string {
  const targets: string[] = [];
  if (opts.trimCl !== undefined) {
    targets.push(`to CL ${opts.trimCl}`);
  }
  if (opts.trimVelocity !== undefined || opts.trimLoadFactor !== undefined) {
    // T3895: "to a pull-up at 2 g", at the run case's speed or another.
    const n = opts.trimLoadFactor ?? 1;
    const flight = n === 1 ? "level flight" : `a ${n > 1 ? "pull-up" : "push-over"} at ${n} g`;
    const speed = opts.trimVelocity === undefined ? "" : `${n === 1 ? "" : ","} at V ${opts.trimVelocity}`;
    targets.push(`to ${flight}${speed}`);
  }
  if (opts.trimCg !== undefined) {
    targets.push(`with the center of gravity at x ${opts.trimCg}`);
  }
  if (opts.trimStaticMargin !== undefined) {
    const x = found === undefined ? "" : `x ${sixDigits(found)}, `;
    targets.push(`with the center of gravity at ${x}a static margin of ${opts.trimStaticMargin} %`);
  }
  const z = zeroMomentsParam(opts.zeroMoments);
  for (const m of MOMENTS) {
    for (const name of z?.[m.key] ?? []) {
      targets.push(`${name} to ${m.coefficient} = 0`);
    }
  }
  if (targets.length === 0) {
    if (opts.wholeAngles === true) {
      return "checking the deflections of";
    }
    return opts.convergence === true ? "checking the mesh convergence of" : "solving";
  }
  return `trimming ${targets.join(", ")}`;
}

/** T1648: Trim's first question: what sets the lift. */
export const TRIM_KINDS = [
  { label: "Lift coefficient", description: "trim alpha to a CL", target: "cl" },
  {
    label: "Velocity",
    description: "level flight: the CL from the run case's mass, gravity and density",
    target: "velocity",
  },
  {
    label: "Load factor",
    description: "a pull-up: the lift at so many times the weight, at the run case's speed",
    target: "loadFactor",
  },
  { label: "The run case's own constraints", description: "", target: "own" },
  {
    label: "Center of gravity",
    description: "the run case's own constraints with the weight at another x",
    target: "cg",
  },
] as const;

/** T1673: Trim's last question: whether to add the trimmed case's modes. */
export const TRIM_MODES_ITEMS = [
  { label: "Forces only", description: "", modes: false },
  { label: "Forces and the trimmed modes", description: "volar modes at the same targets", modes: true },
] as const;

/** T1648: Trim's choices of controls to drive to zero moment: each control with each moment. */
export function zeroMomentItems(
  controls: readonly string[],
): { label: string; description: string; key: "cm" | "roll" | "yaw"; control: string }[] {
  return controls.flatMap((control) =>
    MOMENTS.map((m) => ({ label: `${control} → ${m.coefficient} = 0`, description: m.moment, key: m.key, control })),
  );
}

/** T1648: the `zeroMoments` of the choices picked. */
export function zeroMomentsOf(picked: readonly { key: "cm" | "roll" | "yaw"; control: string }[]): ZeroMoments {
  const out: { cm: string[]; roll: string[]; yaw: string[] } = { cm: [], roll: [], yaw: [] };
  for (const p of picked) {
    out[p.key].push(p.control);
  }
  return out;
}

/**
 * T1648: Trim's third argument as run options: a CL, null for the run
 * case's own constraints, or the options themselves (only the trim's
 * targets are kept, and only those that are set, and T1673: `modes` when
 * true, for the trimmed case's modes, T3298: with `fresh`; T3895: not with
 * a load factor, a pull-up being no steady flight).
 */
export function trimOptions(t: number | null | RunOptions): RunOptions {
  if (t === null) {
    return {};
  }
  if (typeof t === "number") {
    return { trimCl: t };
  }
  const zeroMoments = zeroMomentsParam(t.zeroMoments);
  const modes = t.modes === true && t.trimLoadFactor === undefined;
  return {
    ...(t.trimCl !== undefined ? { trimCl: t.trimCl } : {}),
    ...(t.trimVelocity !== undefined ? { trimVelocity: t.trimVelocity } : {}),
    ...(t.trimLoadFactor !== undefined ? { trimLoadFactor: t.trimLoadFactor } : {}),
    ...(t.trimCg !== undefined ? { trimCg: t.trimCg } : {}),
    ...(t.trimStaticMargin !== undefined ? { trimStaticMargin: t.trimStaticMargin } : {}),
    ...(zeroMoments !== undefined ? { zeroMoments } : {}),
    ...(modes ? { modes: true } : {}),
    ...(modes && t.fresh === true ? { fresh: true } : {}),
  };
}

/** T2919: what the run `e` asked for, without its answer: to run it again. */
export function optionsOf(e: RunOptions): RunOptions {
  return {
    ...trimOptions(e),
    ...(e.convergence === true ? { convergence: true } : {}),
    ...(e.wholeAngles === true ? { wholeAngles: true } : {}),
    ...(e.downwash === true ? { downwash: true } : {}),
    ...(e.shear === true ? { shear: true } : {}),
  };
}

/** T2919: a run the results page shows, as it keeps it over a restart: `with` is the run case it is compared with (T2901: `withFile` its file's URI, when another). */
export interface RunShown {
  readonly uri: string;
  readonly case: number;
  readonly options: RunOptions;
  readonly with?: number;
  readonly withFile?: string;
}

/** T2924: an All cases table the results page shows: its file and the run cases of its rows. */
export interface AllCasesShown {
  readonly uri: string;
  readonly cases: readonly number[];
}

/** {@link RunShown} of run `e`, compared with run case `other` (T2901: of the file `file`). */
export function runShown(
  e: { readonly uri: string; readonly case: number } & RunOptions,
  other?: number,
  file?: string,
): RunShown {
  return {
    uri: e.uri,
    case: e.case,
    options: optionsOf(e),
    ...(other === undefined ? {} : { with: other }),
    ...(other === undefined || file === undefined ? {} : { withFile: file }),
  };
}

/**
 * T3201: the options of a run that asks `more` (the shear curves, T3205
 * the mesh convergence, T3245 the whole angles or T3250 the downwash) of the trimmed state of the run shown. Without a
 * run, or with one that did not trim, undefined.
 */
export function trimmedRun(shown: RunOptions | undefined, more: RunOptions): RunOptions | undefined {
  const targets = trimOptions({ ...shown, modes: false });
  return Object.keys(targets).length === 0 ? undefined : { ...targets, ...more };
}

/**
 * T2906: the options of a run to compare with run `shown`: its trim and, as
 * that run has them, the modes, the downwash and the shear curves.
 */
export function compareOptions(shown: RunOptions): RunOptions {
  return {
    ...trimOptions(shown),
    ...(shown.downwash === true ? { downwash: true } : {}),
    ...(shown.shear === true ? { shear: true } : {}),
  };
}

/** T1648: Trim's velocity as typed: a positive finite number, else the message to show. */
export function velocityTarget(text: string): { velocity: number } | { error: string } {
  const t = text.trim();
  const v = Number(t);
  return /^[+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/.test(t) && Number.isFinite(v) && v > 0
    ? { velocity: v }
    : { error: "a positive number, the velocity in the .mass file's units, such as 230" };
}

/** T3895: Trim's load factor as typed: a finite number, `2` or `2 g`, else the message to show. */
export function loadFactorTarget(text: string): { loadFactor: number } | { error: string } {
  const number = /^([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)\s*g?$/.exec(text.trim())?.[1];
  const loadFactor = Number(number ?? NaN);
  return Number.isFinite(loadFactor)
    ? { loadFactor }
    : { error: "a number, the lift over the weight, such as 2 (1 is level flight, below 1 a push-over)" };
}

/** T3318: the neutral point of a run (its x) and the chord Cref that a static margin is measured in. */
export interface MarginReference {
  readonly neutralPoint: number;
  readonly cref: number;
}

/** T3318: that of a case's last answer, with the model's Cref (0 or less in the file counts as 1, as in AVL); undefined where the case has no neutral point. */
export function marginReference(
  last: RunAnswer | null | undefined,
  cref: number | undefined,
): MarginReference | undefined {
  const cases = (last?.derivatives as { cases?: { neutral_point?: unknown }[] } | null | undefined)?.cases;
  const neutralPoint = cases?.[0]?.neutral_point;
  return typeof neutralPoint === "number" && cref !== undefined
    ? { neutralPoint, cref: cref > 0 ? cref : 1 }
    : undefined;
}

function sixDigits(v: number): number {
  return Number(v.toPrecision(6));
}

/** T3914: where the run `answer` had its center of gravity (its x). */
export function placeOf(answer: RunAnswer | null | undefined): number | undefined {
  const cases = (answer?.result as { cases?: { reference?: { xyz?: unknown[] } }[] } | null | undefined)?.cases;
  const x = cases?.[0]?.reference?.xyz?.[0];
  return typeof x === "number" ? x : undefined;
}

/**
 * T3316: Trim's center of gravity as typed: a finite number, else the message
 * to show. T3318: or a static margin, `10 %`, which the trim finds the place
 * of (T3914), with a `note`: about where it is, from the last run's neutral
 * point `reference`, where there is one.
 */
export function placeTarget(
  text: string,
  reference?: MarginReference,
): { trimCg: number } | { trimStaticMargin: number; note: string } | { error: string } {
  const t = text.trim();
  const share = t.endsWith("%");
  const number = share ? t.slice(0, -1).trimEnd() : t;
  const x = Number(number);
  if (!/^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/.test(number) || !Number.isFinite(x)) {
    return { error: "a number, the center of gravity's x in the .avl file's lengths, such as 0.5, or a static margin, such as 10 %" }; // prettier-ignore
  }
  if (!share) {
    return { trimCg: x };
  }
  const way = x < 0 ? "behind" : "ahead of";
  const margin = `${Math.abs(x)} % of Cref ${way} the trimmed case's neutral point`;
  const near =
    reference === undefined ? "" : `, near x ${sixDigits(reference.neutralPoint - (x / 100) * reference.cref)}`;
  return { trimStaticMargin: x, note: `${margin}${near}` };
}

/**
 * T1630: Trim's target as typed: a finite number is the CL to trim to,
 * blank keeps the run case's own constraints, anything else is refused
 * with the message to show.
 */
export function trimTarget(text: string): { cl: number | undefined } | { error: string } {
  const t = text.trim();
  if (t === "") {
    return { cl: undefined };
  }
  const cl = Number(t);
  return /^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?$/.test(t) && Number.isFinite(cl)
    ? { cl }
    : { error: "a number, such as 0.5, or blank for the run case's own constraints" };
}

/** T1680: past this alpha (degrees) Trim's CL box warns. */
export const HIGH_ALPHA_DEG = 20;

/**
 * T1680: what trimming to lift coefficient `cl` needs, from the case's
 * last answer `last`: "needs alpha near ... deg (from the last run: ...);
 * past about 20 deg ..." when alpha + (cl - CL) / CLa (the last run's
 * state, total CL and CLa per radian) is past HIGH_ALPHA_DEG either way;
 * undefined when it isn't, or the answer lacks those numbers or has CLa
 * <= 0.
 */
function highAlphaNote(last: RunAnswer | null | undefined, cl: number | undefined): string | undefined {
  if (cl === undefined || !Number.isFinite(cl) || last?.ok !== true) {
    return undefined;
  }
  const c = (last.result as { cases?: { state?: { alpha?: unknown }; totals?: { CL?: unknown } }[] } | null)
    ?.cases?.[0];
  const d = (last.derivatives as { cases?: { derivatives?: { CLa?: unknown } }[] } | null | undefined)?.cases?.[0];
  const alpha = c?.state?.alpha;
  const now = c?.totals?.CL;
  const cla = d?.derivatives?.CLa;
  if (typeof alpha !== "number" || typeof now !== "number" || typeof cla !== "number" || !(cla > 0)) {
    return undefined;
  }
  const needed = alpha + ((cl - now) / cla) * (180 / Math.PI);
  if (!Number.isFinite(needed) || Math.abs(needed) <= HIGH_ALPHA_DEG) {
    return undefined;
  }
  return (
    `needs alpha near ${needed.toFixed(1)} deg (from the last run: CL ${now.toFixed(3)} at alpha ` +
    `${alpha.toFixed(2)} deg, CLa ${cla.toFixed(3)} per radian); past about ${HIGH_ALPHA_DEG} deg AVL's ` +
    `linear model is unreliable and the trim may not converge`
  );
}

/**
 * T1680: Trim's CL box warning for lift coefficient `cl` (see
 * `highAlphaNote`), such as "CL 3 needs alpha near 26.0 deg (...)"; a
 * warning, not a refusal.
 */
export function highAlphaWarning(last: RunAnswer | null | undefined, cl: number | undefined): string | undefined {
  const note = highAlphaNote(last, cl);
  return note === undefined || cl === undefined ? undefined : `CL ${cl} ${note}`;
}

/**
 * T1717: the level-flight CL at velocity `v` from a run case's own pair
 * `level` (its `CL =` and `velocity =` values, which AVL's C1 keeps
 * matched for its mass, gravity and density): CL (V_case / v)^2;
 * undefined without a positive pair or velocity.
 */
export function levelFlightCl(
  level: { readonly CL: number; readonly velocity: number } | undefined,
  v: number | undefined,
): number | undefined {
  if (level === undefined || !(level.CL > 0) || !(level.velocity > 0) || v === undefined || !(v > 0)) {
    return undefined;
  }
  return level.CL * (level.velocity / v) ** 2;
}

/**
 * T1717: Trim's velocity box warning: the level-flight CL at `v`
 * (`levelFlightCl`) when it needs an alpha past HIGH_ALPHA_DEG
 * (`highAlphaNote`, from the case's last answer `last`).
 */
export function velocityWarning(
  level: { readonly CL: number; readonly velocity: number } | undefined,
  last: RunAnswer | null | undefined,
  v: number | undefined,
): string | undefined {
  const cl = levelFlightCl(level, v);
  const note = highAlphaNote(last, cl);
  return note === undefined || cl === undefined || level === undefined || v === undefined
    ? undefined
    : `Velocity ${v} gives level-flight CL ${cl.toFixed(3)} (from the case's CL ${level.CL} at velocity ` +
        `${level.velocity}), which ${note}`;
}

/** T3895: the same of Trim's load factor box: the CL at `n` times the weight, at the run case's speed. */
export function loadFactorWarning(
  level: { readonly CL: number; readonly velocity: number } | undefined,
  last: RunAnswer | null | undefined,
  n: number | undefined,
): string | undefined {
  const own = levelFlightCl(level, level?.velocity);
  const cl = own === undefined || n === undefined ? undefined : n * own;
  const note = highAlphaNote(last, cl);
  return note === undefined || cl === undefined || level === undefined || n === undefined
    ? undefined
    : `${n} g needs CL ${cl.toFixed(3)} (from the case's CL ${level.CL} at velocity ${level.velocity}), which ${note}`;
}

/** The lines the output channel shows for a run. */
export function runReport(file: string, n: number, a: RunAnswer | null): string[] {
  if (a === null) {
    return [`${file}, run case ${n}: the server gave no answer (is the file an .avl file on disk?)`];
  }
  const lines = [`${file}, run case ${n}: ${a.ok ? "solved" : "failed"}`];
  if (a.stale) {
    lines.push("Note: the editor has unsaved changes; the saved file was solved.");
  }
  if (a.error !== null) {
    lines.push(a.error);
  }
  if (a.result !== null) {
    lines.push(JSON.stringify(a.result, null, 2));
  }
  if (a.derivatives !== undefined && a.derivatives !== null) {
    lines.push(JSON.stringify(a.derivatives, null, 2));
  }
  if (a.modes !== undefined && a.modes !== null) {
    lines.push(JSON.stringify(a.modes, null, 2));
  }
  return lines;
}

/**
 * T1676: what run case `c` trims, for Compare with Case's list: each
 * trimmed variable with its constraint and target ("alpha → CL 0.7,
 * elevator → Cm pitchmom 0"), or "untrimmed".
 */
export function constraintSummary(c: {
  readonly trim: readonly string[];
  readonly constraints?: readonly { readonly variable: string; readonly constraint: string; readonly value: number }[];
}): string {
  const list = c.constraints ?? [];
  if (list.length === 0) {
    return c.trim.length === 0 ? "untrimmed" : `trims ${c.trim.join(", ")}`;
  }
  return list.map((k) => `${k.variable} → ${k.constraint.replace(/\s+/g, " ")} ${k.value}`).join(", ");
}

/**
 * T1679: run case `n`'s CL target in `rc` as Trim's input box shows it
 * ("0.7"), or "" when the case trims to no CL (or is not listed).
 */
export function clTarget(
  rc:
    | {
        readonly cases: readonly {
          readonly number: number;
          readonly constraints?: readonly { readonly constraint: string; readonly value: number }[];
        }[];
      }
    | undefined,
  n: number,
): string {
  const k = rc?.cases.find((c) => c.number === n)?.constraints?.find((c) => c.constraint === "CL");
  return k === undefined ? "" : String(k.value);
}
