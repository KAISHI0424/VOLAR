// T3156: two saved answers of `volar solve --json` or `volar trim --json`
// (the results panel's Save JSON writes NAME-case-N.volar-solve.json, with
// the derivatives and modes beside it) read back for the panel, and which
// run cases of them go together, as `volar compare` has it. Free of the
// vscode module so unit tests can load it.

import type { RunAnswer } from "./report";

type Json = Record<string, unknown>;

const isObject = (v: unknown): v is Json => typeof v === "object" && v !== null && !Array.isArray(v);

/** A saved file: what it holds beside its run cases, those, and the answers saved beside it. */
export interface Saved {
  readonly name: string;
  readonly whole: Json;
  readonly cases: readonly Json[];
  readonly derivatives?: Json;
  readonly modes?: Json;
}

/** The files Save JSON writes beside the solve file at `path`: its derivatives and its modes. */
export function besideSaved(path: string): { derivatives: string; modes: string } {
  const stem = path.replace(/(\.volar-solve)?\.json$/i, "");
  return { derivatives: `${stem}.volar-derivs.json`, modes: `${stem}.volar-modes.json` };
}

/** The run cases of the saved file `name` with this text; or why there are none, in the words of `volar compare`. */
export function savedCases(
  name: string,
  text: string,
  beside: { derivatives?: string; modes?: string } = {},
): Saved | { error: string } {
  const read = (t: string | undefined): unknown => {
    try {
      return t === undefined ? undefined : JSON.parse(t);
    } catch {
      return undefined;
    }
  };
  const whole = read(text);
  if (whole === undefined) {
    return { error: `${name} is not a JSON file` };
  }
  const cases = isObject(whole) ? whole.cases : undefined;
  if (Array.isArray(cases) && cases.length === 0) {
    return { error: `${name} holds no solved run case` };
  }
  // The keys that only a solve's cases have together.
  const solved = (c: unknown): c is Json =>
    isObject(c) &&
    typeof c.case === "number" &&
    isObject(c.state) &&
    isObject(c.totals) &&
    Array.isArray(c.controls) &&
    Array.isArray(c.surfaces);
  if (!isObject(whole) || !Array.isArray(cases) || !cases.every(solved)) {
    return { error: `${name} is not a \`volar solve --json\` file` };
  }
  const [derivatives, modes] = [read(beside.derivatives), read(beside.modes)];
  return {
    name,
    whole,
    cases,
    ...(isObject(derivatives) ? { derivatives } : {}),
    ...(isObject(modes) ? { modes } : {}),
  };
}

/**
 * The cases to compare, by their places in the two files: the one case of
 * each whatever their numbers, else those of the same number, in the first
 * file's order; none where the files have no number in common.
 */
export function casePairs(first: Saved, second: Saved): [number, number][] {
  if (first.cases.length === 1 && second.cases.length === 1) {
    return [[0, 0]];
  }
  return first.cases.flatMap((c, a): [number, number][] => {
    const b = second.cases.findIndex((d) => d.case === c.case);
    return b < 0 ? [] : [[a, b]];
  });
}

/** The answer that gave case `at` (its place in the file) of `s`, as the results panel takes one, and the case's number. */
export function savedAnswer(s: Saved, at: number): { answer: RunAnswer; n: number } {
  const c = s.cases[at];
  const n = c.case as number;
  // Of the answers beside it only that case's.
  const own = (whole: Json | undefined) => {
    const found = Array.isArray(whole?.cases) ? whole.cases.filter((x) => isObject(x) && x.case === n) : [];
    return found.length === 0 ? undefined : { ...whole, cases: found };
  };
  const [derivatives, modes] = [own(s.derivatives), own(s.modes)];
  return {
    n,
    answer: {
      schema: 1,
      ok: true,
      result: { ...s.whole, cases: [c], skipped: [] },
      error: null,
      stale: false,
      ...(derivatives === undefined ? {} : { derivatives }),
      ...(modes === undefined ? {} : { modes }),
    },
  };
}
