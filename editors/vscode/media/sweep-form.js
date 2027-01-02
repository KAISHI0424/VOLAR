// The sweep editor's form model (T1616): pure functions, run in the
// webview (media/sweep.js) and in node unit tests. `fieldsOf` turns the
// server's `volar/sweep` answer (docs/vscode-model.md) into the form's
// fields; `changeOf` turns a field's new text into one `volar/sweepEdit`
// change, or an error message for text the form cannot take.

import { spreadsheetCell } from "./numbers.js";

export const SCHEMA = 1;

/** The value kinds a parameter can have, in the form's order. */
export const KINDS = ["list", "count", "step", "bounds"];

/** The keys of each value kind, in the order the form shows them. */
export const KIND_KEYS = {
  list: ["values"],
  count: ["start", "stop", "count"],
  step: ["start", "stop", "step"],
  bounds: ["start", "stop"],
};

/** T1976: what each value kind means, after its keys in the kind hint. */
const KIND_NOTES = {
  list: "the values as listed",
  count: "evenly spaced, both ends included",
  step: "from start while not past stop",
  bounds: "a range for lhs sampling",
};

/**
 * T1976: the hint under a parameter's values kind: each kind with its
 * keys (`KIND_KEYS`) and what it means, such as
 * "count (start, stop, count): evenly spaced, both ends included".
 */
export const KIND_HINT = KINDS.map((k) => `${k} (${KIND_KEYS[k].join(", ")}): ${KIND_NOTES[k]}`).join("; ");

/** A number as the form shows it: JavaScript's shortest round trip. */
export function numberText(x) {
  return x === null || x === undefined ? "" : String(x);
}

/** A list of numbers or names as the form shows it: `0, 2, 4`. */
export function listText(xs) {
  return xs.map((x) => (typeof x === "number" ? numberText(x) : String(x))).join(", ");
}

/**
 * T1745: the "Run sweep" button's state for an answer: `{disabled, title}`.
 * It is off in an untrusted folder, while the model, mass, run or polars file
 * does not read (the first such message is its tooltip), (T1938) while a
 * derived expression divides by zero, and (T1747) when the sweep has more
 * points than `max_points`.
 */
export function runState(answer, trusted) {
  if (!trusted) {
    return { disabled: true, title: "Trust this folder to run sweeps" };
  }
  for (const key of ["model", "mass", "run", "polars"]) {
    const message = answer?.files?.[key];
    if (typeof message === "string") {
      return { disabled: true, title: message };
    }
  }
  // T1938: nor a derived expression that divides by zero at a point.
  const zero = answer?.derived_error;
  if (zero && typeof zero.message === "string") {
    return { disabled: true, title: `line ${zero.line}: ${zero.message}` };
  }
  // T1747: volar sweep refuses more points than max_points at once.
  const max = answer?.sweep?.max_points;
  if (typeof max === "number" && answer !== null && "points" in answer && (answer.points === null || answer.points > max)) {
    return { disabled: true, title: pointsText(answer) };
  }
  return { disabled: false, title: "Run volar sweep on this file" };
}

/**
 * T1930: the `max_points` field's note when the sweep has more points
 * than `max_points`, with `volar sweep`'s refusal (as the editor's
 * diagnostic on that line says, T1929); "" otherwise, and without a count.
 */
export function maxPointsNote(answer) {
  const max = answer?.sweep?.max_points;
  if (typeof max !== "number" || answer?.error !== null || !("points" in answer)) {
    return "";
  }
  const n = answer.points;
  if (n === null) {
    return `the sweep has too many points to count, more than max_points = ${max}`;
  }
  return n > max ? `the sweep has ${n} points, more than max_points = ${max}` : "";
}

/**
 * T1930: the `max_points` field's hint, with the sweep's point count when
 * the server gives one.
 */
export function maxPointsHint(answer) {
  const n = answer?.error === null && answer !== null && "points" in answer ? answer.points : undefined;
  if (typeof n !== "number") {
    return FIELD_HINTS.max_points;
  }
  return `${FIELD_HINTS.max_points} (the sweep has ${n === 1 ? "1 point" : `${n} points`})`;
}

/**
 * T1746: the text beside "Run sweep": how many points the sweep runs, and
 * the max_points refusal `volar sweep` would give; "" without a count
 * (an older server, or a file that does not parse).
 */
export function pointsText(answer) {
  if (answer?.error !== null || answer?.sweep === undefined || !("points" in answer)) {
    return "";
  }
  const max = answer.sweep.max_points;
  const n = answer.points;
  if (n === null) {
    return max === null ? "too many points to count" : `more points than max_points = ${max}`;
  }
  const text = n === 1 ? "1 point" : `${n} points`;
  return max !== null && n > max ? `${text}, more than max_points = ${max}` : text;
}

/**
 * T1748: the preview of a `volar/sweepPoints` answer: `{caption, header,
 * rows}` with one row of value texts per point (numbers as JavaScript
 * prints them) under a header of "#" and the parameter paths; `rows` is
 * empty with a caption saying why when there is nothing to list. T1892:
 * the caption names the geometries and design sets when more than one.
 */
export function previewOf(points) {
  if (points === null || points === undefined) {
    return { caption: "The file does not parse: no points to preview.", header: [], rows: [] };
  }
  // T2594: the derived values' columns follow the parameters', as in the CSV.
  const derived = points.derived ?? { paths: [], points: [] };
  const header = ["#", ...points.parameters, ...derived.paths];
  if (points.points === null) {
    const caption =
      points.total === null
        ? "Too many points to count or preview."
        : `${points.total} points: too many to preview.`;
    return { caption, header: [], rows: [] };
  }
  const rows = points.points.map((p, i) => [String(i + 1), ...[...p, ...(derived.points[i] ?? [])].map(String)]);
  // T1892: how many geometries and design sets the points make, when
  // more than one (the server gives them once the model parses).
  const groups = [
    [points.geometries, "geometries"],
    [points.design_sets, "design sets"],
  ]
    .filter(([n]) => typeof n === "number" && n > 1)
    .map(([n, what]) => `${n} ${what}`);
  const made = groups.length > 0 ? ` (${groups.join(", ")})` : "";
  const caption =
    points.total > rows.length
      ? `The first ${rows.length} of ${points.total} points${made}:`
      : `${points.total === 1 ? "The point" : `All ${points.total} points`}${made}:`;
  return { caption, header, rows };
}

/**
 * T1753: the suggestions for a comma-separated names field holding
 * `text`: each of `names` that starts with the name being typed (after
 * the last comma) and is not listed yet, as the whole field's text. T3281:
 * a model of seven surfaces has over 200 columns about one of them, so
 * `Cma(Stab)` is offered only once `Cma` is typed; a kind that the whole
 * airplane has no column of (`downwash`) is offered by its start, `downwash(`.
 */
export function listCompletions(text, names) {
  const cut = text.lastIndexOf(",");
  const head = cut < 0 ? "" : `${text.slice(0, cut + 1).trimEnd()} `;
  const typed = (cut < 0 ? text : text.slice(cut + 1)).trim();
  const listed = new Set(
    text
      .slice(0, Math.max(cut, 0))
      .split(",")
      .map((n) => n.trim())
      .filter((n) => n !== ""),
  );
  const offered = names.flatMap((n) => {
    const kind = OF_PART.exec(n)?.[1];
    if (kind === undefined || typed.startsWith(kind)) {
      return [n];
    }
    return names.includes(kind) ? [] : [`${kind}(`];
  });
  return [...new Set(offered)].filter((n) => n.startsWith(typed) && !listed.has(n)).map((n) => head + n);
}

/**
 * T1959: the note a refused change leaves under the derived field `id`
 * it came from (`derived.N.path` or `derived.N.expr`; T1960: or a
 * parameter's field, `parameter.N.KEY`): the server's
 * message as `volar sweep` prints it ("line N: ..."); null for any other
 * field (their refusals show above the form only).
 */
export function refusedNote(id, message) {
  // T1960: and a parameter's path, values kind or values; T1963: and the
  // output columns and sensitivities; T1964: and the sampling fields;
  // T1965: and the run case; T1966: and the CSV file; T1967: and the
  // Levels for field; T1968: and the model, mass and run files; T2608:
  // and the sensitivities' steps and tolerance; T2687: and the factor;
  // T2597: and the mode columns' options; T2994: and the section polars.
  const fields =
    /^(derived\.\d+\.(path|expr)|parameter\.\d+\.[a-z]+|output\.(columns|sensitivities|sensitivity_(steps|tol)|approximate|rate_terms|lag|lag_pairs|kappa|csv|hq)|sweep\.(sampling|samples|seed|case|model|mass|run|polars|karman_tsien|wave_drag))$/;
  if (typeof id !== "string" || !fields.test(id)) {
    return null;
  }
  return typeof message === "string" && message !== "" ? message : null;
}

/**
 * T1969: the banner text for a refused change of field `id`: the field's
 * label from `fieldsOf(answer)` before the server's message ("Run case:
 * line 4: ..."), or the message alone for a field the form does not show.
 */
export function refusedBanner(answer, id, message) {
  const f = fieldsOf(answer).fields.find((g) => g.id === id);
  return f === undefined ? message : `${f.label}: ${message}`;
}

/**
 * T1982: the attributes the form puts on a field's input: `aria-label`
 * (the numbered label, T1972) when a short caption shows, and `title` (the
 * hover tooltip) holding the field's hint, so it shows even while a note
 * takes its place under the field.
 */
export function inputAttributes(f) {
  const a = {};
  if (typeof f.caption === "string") {
    a["aria-label"] = f.label;
  }
  if (typeof f.hint === "string") {
    a.title = f.hint;
  }
  return a;
}

/**
 * T1961: the refused notes after `event`: `notes` maps a field id to its
 * refused note; `{type: "refused", id, message}` sets that field's note
 * (as [refusedNote] gives it), `{type: "input", id}` (the field is edited
 * again) clears it before the server answers. A new object; `notes` is
 * left as it was.
 */
export function nextRefusedNotes(notes, event) {
  if (event?.type === "refused") {
    const note = refusedNote(event.id, event.message);
    return note === null ? { ...notes } : { ...notes, [event.id]: note };
  }
  if (event?.type === "input") {
    return Object.fromEntries(Object.entries(notes).filter(([id]) => id !== event.id));
  }
  return { ...notes };
}

/**
 * T1958: the suggestions for a derived expression holding `text`: each of
 * the sweep's parameter `names` that starts with the last word being
 * typed (letters, digits, `_` and `.`), as the whole field's text; [] when
 * the text does not end in a word.
 */
export function expressionCompletions(text, names) {
  const m = /[A-Za-z_][A-Za-z0-9_.]*$/.exec(text);
  if (m === null) {
    return [];
  }
  const head = text.slice(0, m.index);
  return names.filter((n) => n.startsWith(m[0]) && n !== m[0]).map((n) => head + n);
}

/**
 * T1753: the names each names field suggests: column names, model paths
 * (sensitivities and, T1957, derived paths).
 */
export function namesFor(answer, id) {
  if (id === "output.columns") {
    return Array.isArray(answer?.columns) ? answer.columns.filter((c) => typeof c === "string") : [];
  }
  // T1957: a derived path suggests the model paths too.
  if (id === "output.sensitivities" || /^derived\.\d+\.path$/.test(id)) {
    // Model paths: header values and dotted paths (not run-case, control
    // or design names).
    return pathOptions(answer).filter((p) => p.includes(".") || HEADER_PATHS.includes(p));
  }
  return [];
}

/** T2733: the columns that hold a MIL-F-8785C level (volar_io::sweep::LEVEL_COLUMNS). */
export const LEVEL_COLUMNS = ["sp_level", "dutch_roll_level", "phugoid_level", "roll_level", "spiral_level", "roll_spiral_level"];

/**
 * T3259, T3277, T3300, T3155: a column about one surface, body, control or derivative of the modes' system
 * (volar_io::sweep::part_column): the flow it gets from the others, its part of
 * a derivative, or the derivative by its deflection.
 */
const OF_PART = /^(downwash|shear|bending|margin|per_g|C[LYDlmn][abdpqr])\(.+\)$/;

/** T2597: whether `volar sweep` builds the modes' system for column `name` (T1554, T1283, T1905, T3155). */
export function isModeColumn(name) {
  return /^(\w+\.(re|im|zeta|wn|cond)|n_alpha|cap|dutch_roll\.(omega2_)?phi_beta|(sp|dutch_roll|phugoid|roll|spiral|roll_spiral)_level|margin\(.+\))$/.test(name);
}

/**
 * T2597: the mode columns' options (T1603) the file has, each null when it
 * doesn't (or from an older server), and its lag pairs (T2764).
 */
function modeSystemOf(answer) {
  const m = answer?.sweep?.mode_system ?? {};
  return { approximate: m.approximate ?? null, rate_terms: m.rate_terms ?? null, lag: m.lag ?? null, lag_pairs: m.lag_pairs ?? [] };
}

/**
 * T1754: `{note}` naming the entries of a columns or sensitivities field
 * that `volar sweep` would refuse: a column not in the answer's `columns`,
 * a sensitivity not among the model's paths (only when the model read,
 * so its paths are known); `{}` when all are known.
 */
export function unknownNames(answer, id, names) {
  const known = namesFor(answer, id);
  if (id === "output.sensitivities" && pathOptions(answer).length <= RUN_CASE_NAMES.length) {
    return {};
  }
  if (known.length === 0) {
    return {};
  }
  // T3259: a surface's name is known only when the model reads.
  const surfaces = known.some((k) => OF_PART.test(k));
  const unknown = names.filter((n) => !known.includes(n) && (surfaces || !OF_PART.test(n)));
  // T3249: the header values that the base run case has its own of.
  const held = id === "output.sensitivities" ? heldPaths(answer, id) : new Map();
  const refused = names.filter((n) => held.has(n)).map((n) => held.get(n));
  if (unknown.length === 0 && refused.length > 0) {
    return { note: refused.join("; ") };
  }
  if (unknown.length === 0) {
    // T1756: mode columns need the sweep's mass file, as volar sweep says.
    // T1758: the mass file volar sweep reads may be the model's companion,
    // so only an answer that names the files used can tell.
    const noMass = answer.uses?.mass === null;
    const mode = id === "output.columns" && noMass ? names.find(isModeColumn) : undefined;
    return mode === undefined
      ? {}
      : { note: `mode column \`${mode}\` needs a mass file (the system's mass and inertia)` };
  }
  const list = unknown.map((n) => `\`${n}\``).join(", ");
  const one = unknown.length === 1;
  const what =
    id === "output.columns"
      ? one ? "is not a column volar sweep knows" : "are not columns volar sweep knows"
      : one ? "is not a model path of the model" : "are not model paths of the model";
  // T1953: the nearest known names of each unknown column, as the editor's
  // quick fix offers them (volar-lsp's sweep_fixes rule).
  // T1955: and of each unknown sensitivity path, among the model paths.
  const nearest =
    id === "output.columns" || id === "output.sensitivities" ? unknown.map((n) => [n, nearestNames(n, known)]) : [];
  const hints = nearest
    .filter(([, near]) => near.length > 0)
    .map(([n, near]) => `; for \`${n}\` did you mean ${orList(near.map((x) => `\`${x}\``))}?`)
    .join("");
  return {
    note: [`${list} ${what}${hints}`, ...refused].join("; "),
    ...spellFill(nearest, names, (value) => ({ op: "set", table: "output", key: id.slice("output.".length), value })),
  };
}

/**
 * T3091: the button that spells the misspelt ones of `names` right, as `fill`,
 * where the note offers one name alone that isn't there yet: `nearest` holds
 * each with its nearest known names, `change` makes the edit from the new names.
 * Nothing where no name is sure.
 */
function spellFill(nearest, names, change) {
  const sure = new Map(
    nearest
      .filter(([, near], k) => near.length === 1 && nearest.findIndex(([, other]) => other[0] === near[0]) === k)
      .filter(([, [name]]) => !names.includes(name))
      .map(([wrong, [name]]) => [wrong, name]),
  );
  if (sure.size === 0) {
    return {};
  }
  const label = `Use ${[...sure.values()].join(", ")}`;
  return { fill: { label, change: change(names.map((n) => sure.get(n) ?? n)) } };
}

/**
 * T1953: the entries of `known` at most 2 edits from `name` (Levenshtein),
 * nearest first, then in `known` order, at most 3: the rule of volar-lsp's
 * quick fixes (T1946).
 */
export function nearestNames(name, known) {
  const distance = (a, b) => {
    let prev = Array.from({ length: b.length + 1 }, (_, j) => j);
    for (let i = 0; i < a.length; i++) {
      const cur = [i + 1];
      for (let j = 0; j < b.length; j++) {
        cur.push(Math.min(prev[j] + (a[i] === b[j] ? 0 : 1), prev[j + 1] + 1, cur[j] + 1));
      }
      prev = cur;
    }
    return prev[b.length];
  };
  return known
    .map((k, i) => [distance([...name], [...k]), i])
    .filter(([d]) => d <= 2)
    .sort((x, y) => x[0] - y[0] || x[1] - y[1])
    .slice(0, 3)
    .map(([, i]) => known[i]);
}

/** "a", "a or b", "a, b or c". */
function orList(items) {
  return items.length <= 1 ? items.join("") : `${items.slice(0, -1).join(", ")} or ${items[items.length - 1]}`;
}

/**
 * T1758: the run cases of the run file volar sweep reads (`{number,
 * title}`), [] when unknown.
 */
export function casesOf(answer) {
  return Array.isArray(answer?.cases) ? answer.cases : [];
}

/**
 * T1758: `{note}` for a run case the run file does not have, else `{}`;
 * T2342: in the words `volar sweep` refuses it with (and the text editor's
 * diagnostic, T2340): "run case 9: does not exist (7 read)".
 */
export function caseNote(answer, n) {
  const cases = casesOf(answer);
  if (cases.length === 0 || cases.some((c) => c.number === n)) {
    return {};
  }
  return { note: `run case ${n}: does not exist (${cases.length} read)` };
}

/**
 * T1759: `{placeholder}` for an empty mass or run key: the model's
 * companion file volar sweep reads then ("sub.run beside the model"), or
 * that none reads; `{}` when the key is set or the files are unknown.
 */
export function companion(answer, key) {
  if (answer?.sweep?.[key] || answer?.uses === null || answer?.uses === undefined) {
    return {};
  }
  const used = answer.uses[key];
  if (typeof used !== "string") {
    return { placeholder: `none: no .${key} file beside the model` };
  }
  const name = used.split(/[\\/]/).pop();
  return { placeholder: `${name} beside the model` };
}

/**
 * T1760: the file Open opens for a model, mass or run field holding
 * `value`: the value itself, or for an empty mass or run key the
 * companion file volar sweep reads (`uses`); null when there is none.
 */
export function openTarget(answer, key, value) {
  if (value.trim() !== "") {
    return value;
  }
  const used = key === "model" ? undefined : answer?.uses?.[key];
  return typeof used === "string" ? used : null;
}

/**
 * T1761: the form's title line: "NAME: sweeps MODEL, run case N (TITLE)",
 * the title when the run file's cases are known; NAME alone when the file
 * does not parse. T2347: a case that trims adds "; trims VAR, VAR" after
 * its title (`cases[].trim`, T2346).
 */
export function titleOf(name, answer) {
  if (answer?.error !== null || !answer?.sweep) {
    return name;
  }
  const n = answer.sweep.case ?? 1;
  const c = casesOf(answer).find((x) => x.number === n);
  const trim = Array.isArray(c?.trim) && c.trim.length > 0 ? `; trims ${c.trim.join(", ")}` : "";
  return `${name}: sweeps ${answer.sweep.model}, run case ${n}${c ? ` (${c.title}${trim})` : ""}`;
}

/** T1752: the run-case names (the start of every answer's `paths`). */
export const RUN_CASE_NAMES = ["alpha", "beta", "pb2V", "qc2V", "rb2V", "Mach", "CDo", "X_cg", "Y_cg", "Z_cg"];

/**
 * T1752: `{note}` for a parameter path the model does not have, when the
 * answer lists the model's names (its `paths` go past the run-case
 * names); `{}` otherwise. T3091: with the button that spells parameter
 * `index` right, where the note offers one name alone.
 */
export function unknownPath(answer, path, index) {
  const known = pathOptions(answer);
  const held = heldPaths(answer, "path").get(path);
  if (held !== undefined) {
    return { note: held };
  }
  if (known.length <= RUN_CASE_NAMES.length || known.includes(path)) {
    return {};
  }
  // T1954: the nearest known paths, as the quick fix offers them.
  const near = nearestNames(path, known);
  const hint = near.length === 0 ? "" : `; did you mean ${orList(near.map((x) => `\`${x}\``))}?`;
  return {
    note: `\`${path}\` is not a run-case variable, control, design variable or model path${hint}`,
    ...pathFill(answer, path, near, (value) => ({ op: "setParameterPath", index, path: value })),
  };
}

/**
 * T1956: `{note}` for a `[[derived]]` path that is none of the model's
 * paths (known only when the model read), with the nearest model paths;
 * `{}` otherwise. Run-case, control and design names are not model values
 * (`volar sweep` refuses them as derived paths).
 */
export function unknownDerived(answer, path, index) {
  const model = namesFor(answer, "output.sensitivities");
  const held = heldPaths(answer, "path").get(path);
  if (held !== undefined) {
    return { note: held };
  }
  if (pathOptions(answer).length <= RUN_CASE_NAMES.length || model.includes(path)) {
    return {};
  }
  const near = nearestNames(path, model);
  const hint = near.length === 0 ? "" : `; did you mean ${orList(near.map((x) => `\`${x}\``))}?`;
  return {
    note: `\`${path}\` is not a model path of the model${hint}`,
    ...pathFill(answer, path, near, (value) => ({ op: "setDerived", index, path: value })),
  };
}

/** T3091: {@link spellFill} for the path of one parameter or derived value, unless another one has that name. */
function pathFill(answer, path, near, change) {
  const others = [...answer.sweep.parameters, ...answer.sweep.derived].map((p) => p.path);
  return spellFill([[path, near]], others, () => change(near[0]));
}

/**
 * T3249: the header values that the base run case has its own of, from the
 * server's `held`: per path why `volar sweep` refuses it as a sensitivity
 * (`output.sensitivities`) or else as a parameter or derived path. `Mach` is
 * refused as a sensitivity only.
 */
function heldPaths(answer, id) {
  const key = id === "output.sensitivities" ? "sensitivity" : "swept";
  const held = Array.isArray(answer?.held) ? answer.held : [];
  return new Map(held.filter((h) => typeof h?.[key] === "string").map((h) => [h.path, h[key]]));
}

/** T3249: the names that field `id` suggests: those it knows but the held ones. */
export function offeredFor(answer, id) {
  const held = heldPaths(answer, id);
  const known = /^parameter\.\d+\.path$/.test(id) ? pathOptions(answer) : namesFor(answer, id);
  return known.filter((n) => id === "output.columns" || !held.has(n));
}

/**
 * T1751: the names a parameter's path may take, for the path fields'
 * suggestion list: the answer's `paths` (run-case names, then the model's
 * controls, design variables and model paths), [] without them.
 */
export function pathOptions(answer) {
  return Array.isArray(answer?.paths) ? answer.paths.filter((p) => typeof p === "string") : [];
}

/**
 * T1770, T3112: the line under the model files, as the dry run names
 * them: "Reads model M, mass X, run R" (file names; "none" for a mass or
 * run file that does not exist), or null when the files are unknown.
 * T3105: where the server gives them, the lines `volar check` prints
 * (`used_lines`) say the rest: the run case, polars, levels, mode system.
 */
export function readsLine(answer) {
  if (!answer?.sweep || answer.uses === null || answer.uses === undefined) {
    return null;
  }
  if (Array.isArray(answer.used_lines) && answer.used_lines.length > 0) {
    return `Reads ${answer.used_lines.join("; ")}`;
  }
  const name = (p) => (typeof p === "string" ? p.split(/[\\/]/).pop() : "none");
  return `Reads model ${answer.sweep.model}, mass ${name(answer.uses.mass)}, run ${name(answer.uses.run)}`;
}

/**
 * T1750: a points preview (`previewOf`) as tab-separated text, header
 * first, one line per point, LF line ends; "" without rows. T2991: a tab
 * or a line end inside a cell (a failed point's error) is a space.
 */
export function previewText(preview) {
  if (preview.rows.length === 0) {
    return "";
  }
  const cell = (c) => spreadsheetCell(String(c ?? "").replace(/\s*[\t\r\n]+\s*/g, " "));
  return [preview.header, ...preview.rows].map((r) => r.map(cell).join("\t")).join("\n") + "\n";
}

/**
 * T2744: the same table (`{header, rows}`) as Markdown under the heading
 * `title`, as the results panel's MD buttons write theirs: the first column
 * to the left, the others to the right, `|` and `\\` escaped and a cell's
 * line ends as spaces; "" without rows.
 */
export function previewMarkdown(title, preview) {
  if (preview.rows.length === 0) {
    return "";
  }
  const cell = (c) => String(c).replace(/\\/g, "\\\\").replace(/\|/g, "\\|").replace(/\s*[\r\n]+\s*/g, " ");
  const line = (cells) => `| ${cells.map(cell).join(" | ")} |\n`;
  const rule = `|${preview.header.map((_, k) => (k === 0 ? " --- " : " ---: ")).join("|")}|\n`;
  return [`### ${title}\n\n`, line(preview.header), rule, ...preview.rows.map(line)].join("");
}

/**
 * T3384: `strongestRows`' whole table for a copy (`{header, rows}`): each
 * output's change for one percent and its derivative beside it, in all their
 * digits, an undefined one empty, and after it the one at twice the vortex
 * counts if that was asked for (T3408); the paths that failed come last, their
 * reasons in a column that is only there with one.
 */
export function strongestTable({ columns, rows, failed }) {
  const error = failed.length > 0 ? ["Error"] : [];
  const doubled = rows.some((r) => r.twice);
  const names = (c) => [`${c} for +1%`, `d(${c})`, ...(doubled ? [`doubled(${c})`] : [])];
  return {
    header: ["Dimension", "Value", ...columns.flatMap(names), ...error],
    rows: [
      ...rows.map((r) => [
        r.path,
        r.value,
        ...r.changes.flatMap((c, k) => [c ?? "", r.slopes[k] ?? "", ...(doubled ? [r.twice?.[k] ?? ""] : [])]),
        ...error.map(() => ""),
      ]),
      ...failed.map((f) => [f.path, "", ...columns.flatMap((c) => names(c).map(() => "")), f.error]),
    ],
  };
}

/**
 * T1749: the key of the sweep an answer describes (its parsed `sweep`),
 * so a preview is kept across a redraw only while the sweep is the same;
 * null for an answer without a sweep.
 */
export function sweepKey(answer) {
  return answer?.sweep ? JSON.stringify(answer.sweep) : null;
}

/** T1749: whether a preview taken at `key` still fits `answer`. */
export function keepPreview(key, answer) {
  return key !== null && key === sweepKey(answer);
}

/**
 * T1757: what the Sampling, Most points, Fast path and Sensitivities
 * fields do, shown in grey under them (by key, as docs/sweep.md names it).
 */
export const FIELD_HINTS = {
  sampling: "factorial: every combination; zip: the k-th values together; lhs: a Latin hypercube of samples points",
  max_points: "refuse the sweep when it has more points than this",
  fast: "reuse one setup for every state: totals equal a fresh solve to round-off, much faster",
  // T1973: as the T1943 diagnostic says it.
  columns: "a mode column (such as short_period.zeta) needs a mass file (the system's mass and inertia)",
  // T1980: the model, mass and run files.
  model: "the .avl file, a name relative to the sweep file's folder",
  mass: "the mass file, relative to the sweep file's folder; empty: the model's companion .mass file",
  run: "the run file, relative to the sweep file's folder; empty: the model's companion .run file",
  // T1979: the CSV file.
  csv: "where volar sweep writes the CSV, beside the sweep file; empty: standard output unless --output names one",
  // T1978: an lhs sweep's samples and seed.
  samples: "points of the Latin hypercube, at least 1",
  seed: "the random seed: the same seed gives the same points on every system",
  // T1977: the base run case.
  case: "the base run case of the run file, from 1 (default 1)",
  // T3960
  load_factor:
    "fly every point in a pull-up with the lift at this many times the weight, such as 2.5, wings level at the run case's speed, " +
    "as volar trim --load-factor; empty: the run case's own trim",
  // T1974: the derived value's path and expression.
  path: "a model path set at each point from the expression (its CSV column comes after the parameters')",
  expr: "numbers, the sweep's parameter paths, + - * /, unary minus and parentheses",
  sensitivities: "model paths: adds a d(COLUMN)/d(PATH) column per path and output column",
  // T2608: how the sensitivities choose their steps.
  sensitivity_steps: "one step per path, in the paths' order and units; empty: 0.0001 times the value, at least 0.0001",
  sensitivity_tol:
    "halve the steps until every error bound is within this fraction of its output, such as 1e-5; " +
    "adds an error(PATH) column per path; empty: one step, no bounds",
  // T1983: with the levels the column holds.
  hq_category:
    "MIL-F-8785C category and class for the level columns (sp_level, dutch_roll_level, phugoid_level, " +
    "roll_level, spiral_level, roll_spiral_level), such as A,IIL; they hold the mode's level 1, 2 or 3, and 4 for worse than Level 3",
  // T2597: how the mode columns' system is built (T1603).
  approximate: "the mode columns by Etkin's approximate expressions, as volar modes --approximate (default no)",
  rate_terms: "the alpha-dot and beta-dot terms in the mode columns' system, as volar modes --rate-terms (default no)",
  lag: "how the rate terms take the wake lag: x, along the x axis (the default), or along the freestream",
  // T2764: for a model whose surfaces share one COMPONENT.
  lag_pairs:
    "the surfaces that lag, as upstream:downstream names such as Wing:Stab, Wing:Fin; " +
    "empty: every surface behind one of another COMPONENT",
  // T2687: the past_mcr column's technology factor.
  kappa:
    "Korn's technology factor for the past_mcr column: 0.87 (the default) for a conventional section, " +
    "0.95 for a supercritical one; a larger factor raises every strip's critical Mach number",
  // T2994: the section polars and their options.
  polars:
    "the side file that names each section's polar, relative to the sweep file's folder: every point is trimmed " +
    "with their drag and moments, as volar trim --polars; empty: the model's own profile drag",
  karman_tsien:
    "yes when the polars were measured at Mach 0: they are read with the Karman-Tsien rule, as --karman-tsien (default no)",
  wave_drag:
    "add Lock's wave drag with this technology factor, as --wave-drag: 0.87 for a conventional section, " +
    "0.95 for a supercritical one; empty: none",
  // T3674
  extend_polars:
    "yes to carry the polars that end past stall on to 90 degrees for the columns stall_margin, stalled_strips and made_up_strips, " +
    "as volar trim --extend-polars; their rows out there are made up (default no: NaN where a polar ends too early)",
};

/**
 * T1975: the hint under a parameter's path: what it may name (docs/sweep.md,
 * "Run-case parameters" and the model paths).
 */
export const PARAMETER_PATH_HINT =
  "a run-case variable (alpha, beta, pb2V, qc2V, rb2V, Mach, CDo, X_cg, Y_cg, Z_cg), a control, a design variable, a trim target of the base run case (such as CL) or a model path";

/** T2834: what the empty Derived values section says: how to add one (docs/sweep.md, `[[derived]]`). */
export const DERIVED_HINT =
  "None. Add a [[derived]] table to the file's text to set a model path from the parameters.";

/** T1913: a category and class the Levels for field takes ("A,IIL"), as `volar modes --levels` names them. */
export const LEVELS_TEXT = /^([ABC]),(I|IIL|IIC|III|IV)$/;

/** T1918: every category and class the Levels for field suggests, in order. */
export const LEVEL_CHOICES = ["A", "B", "C"].flatMap((c) => ["I", "IIL", "IIC", "III", "IV"].map((k) => `${c},${k}`));

/** T1743: the hint under a file name that leaves the sweep file's folder. */
export const OUTSIDE_HINT = "outside the sweep file's folder: moving the folder breaks this name";

/**
 * T1743: whether a model, mass or run name leaves the sweep file's folder:
 * an absolute name (/x, C:\x, \\server) or one with a ".." part.
 */
export function outsideFolder(name) {
  if (typeof name !== "string" || name === "") {
    return false;
  }
  if (/^([A-Za-z]:|[\\/])/.test(name)) {
    return true;
  }
  return name.split(/[\\/]/).includes("..");
}

/**
 * T2771: why the rate terms do nothing in a model whose surfaces share one
 * COMPONENT (the server's `no_wake_lag`), as `info`, with the change that
 * names the lag pairs, in place of a lag axis; nothing from an older server.
 */
function wakeLagFill(answer) {
  const none = answer.no_wake_lag;
  if (none === null || typeof none !== "object") {
    return {};
  }
  const pairs = none.lag_pairs;
  return {
    info: none.message,
    ...(Array.isArray(pairs)
      ? { fill: { label: "Fill Lag pairs", change: { op: "setModeSystem", ...modeSystemOf(answer), lag: null, lag_pairs: pairs } } }
      : {}),
  };
}

/** What a field tells under it: the texts of `said`, one line each; nothing without any. */
function infoOf(said) {
  const texts = said.filter((text) => typeof text === "string");
  return texts.length === 0 ? {} : { info: texts.join("\n") };
}

/**
 * The form's fields of a `volar/sweep` answer: `{error, fields}`. `error`
 * is `{line, message}` when the file does not parse (the form then shows
 * only that). Each field is `{id, label, kind, value, line}` (T1972: and
 * a short visible `caption` where `label` is numbered) with `kind`
 * one of `text`, `number`, `integer`, `list`, `names`, `bool`, `choice`;
 * T1740: the model, mass and run fields have a `note` when their file
 * does not read; T1743: else a `hint` when their name leaves the sweep
 * file's folder (an absolute name or one through ".."); T2434: else for
 * mass and run, a `hint` with the server's `companion_notes` when the
 * named file is not the model's own while that one exists.
 */
export function fieldsOf(answer) {
  if (answer === null || answer === undefined || answer.schema !== SCHEMA) {
    return { error: { line: 0, message: "not a VOLAR sweep file" }, fields: [] };
  }
  if (answer.error !== null) {
    return { error: answer.error, fields: [] };
  }
  const s = answer.sweep;
  const f = [];
  const add = (id, label, kind, value, line = 0, extra = {}) =>
    f.push({ id, label, kind, value, line, ...extra });
  // T1740: a named file that does not read says so under its field.
  // T1980: else the file's own hint.
  const note = (key, name) =>
    typeof answer.files?.[key] === "string"
      ? { note: answer.files[key] }
      : outsideFolder(name)
        ? { hint: OUTSIDE_HINT }
        : typeof answer.companion_notes?.[key] === "string"
          ? { hint: answer.companion_notes[key] }
          : { hint: FIELD_HINTS[key] };
  // T3969: and its surfaces that weaken each other; T4058: and a reference size that isn't its own.
  const weakened = infoOf([answer.split_wings, answer.reference_doubts].filter(Array.isArray).flat());
  add("sweep.model", "Model (.avl)", "text", s.model, 0, { ...note("model", s.model), ...weakened });
  add("sweep.mass", "Mass file", "text", s.mass ?? "", 0, { ...note("mass", s.mass), ...companion(answer, "mass") });
  add("sweep.run", "Run file", "text", s.run ?? "", 0, { ...note("run", s.run), ...companion(answer, "run") });
  // T2994: the section polars, with their options once there is a file.
  const polars = polarsOf(answer);
  add("sweep.polars", "Section polars", "text", polars.file ?? "", 0, {
    ...note("polars", polars.file ?? ""),
    // T3795: the controls it turns that the file has no flap table for; T3934: what is wrong with its polars.
    ...infoOf([answer.no_flap_table?.message, ...(answer.polar_warnings ?? [])]),
  });
  if (polars.file !== null) {
    add("sweep.karman_tsien", "Mach 0 polars", "bool", polars.karman_tsien ? "true" : "", 0, {
      hint: FIELD_HINTS.karman_tsien,
    });
    add("sweep.wave_drag", "Wave drag factor", "text", numberText(polars.wave_drag), 0, { hint: FIELD_HINTS.wave_drag });
    // T3674: only the stall columns read them; without one the parser's word on the key asks to turn it off.
    if (polars.extend_polars || s.columns.some((c) => STALL_COLUMNS.includes(c.name))) {
      add("sweep.extend_polars", "Carry polars on past stall", "bool", polars.extend_polars ? "true" : "", 0, {
        ...note("extend_polars", null),
        // T3682: past which angles they are made up.
        ...(typeof answer.extended_polars?.message === "string" ? { info: answer.extended_polars.message } : {}),
      });
    }
  }
  add("sweep.case", "Run case", "integer", numberText(s.case), 0, {
    hint: FIELD_HINTS.case,
    // T3329: what that case leaves out though the model gives it; T3940: and
    // what is odd about it.
    ...infoOf([answer.left_out?.message, ...(answer.case_notes ?? []).map((n) => n?.message)]),
    ...caseNote(answer, s.case ?? 1),
  });
  // T3960: with what the run case lacks for it.
  add("sweep.load_factor", "Load factor", "text", numberText(s.load_factor ?? null), 0, {
    hint: FIELD_HINTS.load_factor,
    ...(typeof answer.load_factor_error === "string" ? { note: answer.load_factor_error } : {}),
  });
  add("sweep.sampling", "Sampling", "choice", s.sampling.kind, 0, {
    choices: ["factorial", "zip", "lhs"],
    hint: FIELD_HINTS.sampling,
  });
  if (s.sampling.kind === "lhs") {
    add("sweep.samples", "Samples", "integer", numberText(s.sampling.samples), 0, { hint: FIELD_HINTS.samples });
    add("sweep.seed", "Seed", "integer", s.sampling.seed, 0, { hint: FIELD_HINTS.seed });
  }
  s.parameters.forEach((p, k) => {
    // T2365: the base run case's trim of this path that the sweep drops
    // (the server's `dropped_trims`, T2363), unless the path is unknown.
    // T2834: as `info`, not a `note`: there is nothing to fix.
    const dropped = (Array.isArray(answer.dropped_trims) ? answer.dropped_trims : [])
      .filter((t) => t.path === p.path)
      .map((t) => t.message);
    const unknown = unknownPath(answer, p.path, k);
    add(`parameter.${k}.path`, `Parameter ${k + 1}`, "text", p.path, p.line, {
      hint: PARAMETER_PATH_HINT,
      ...(unknown.note === undefined && dropped.length > 0 ? { info: dropped.join("; ") } : unknown),
    });
    // T1971: each field labelled with its parameter's number.
    // T1972: the visible captions stay short ("Values", "start").
    // T2209: the Mach values the solve refuses, from the server (T2208).
    const mach = (Array.isArray(answer.mach_warnings) ? answer.mach_warnings : [])
      .filter((w) => w.line === p.line)
      .map((w) => w.message);
    add(`parameter.${k}.kind`, `Parameter ${k + 1} kind`, "choice", p.values.kind, p.line, {
      choices: KINDS,
      caption: "Values",
      hint: KIND_HINT,
      ...(mach.length > 0 ? { note: mach.join("; ") } : {}),
    });
    for (const key of KIND_KEYS[p.values.kind]) {
      const v = p.values[key];
      add(`parameter.${k}.${key}`, `Parameter ${k + 1} ${key}`, key === "values" ? "list" : key === "count" ? "integer" : "number",
        key === "values" ? listText(v) : numberText(v), p.line, { caption: key });
    }
  });
  s.derived.forEach((d, k) => {
    add(`derived.${k}.path`, `Derived ${k + 1}`, "text", d.path, d.line, {
      hint: FIELD_HINTS.path,
      ...unknownDerived(answer, d.path, k),
    });
    // T1931: the server's "divides by zero" refusal on its expression.
    const zero = answer.derived_error;
    // T1970: labelled with its derived value's number.
    add(`derived.${k}.expr`, `Derived ${k + 1} expression`, "text", d.expr, d.line, {
      caption: "Expression",
      hint: FIELD_HINTS.expr,
      ...(zero && zero.line === d.line ? { note: zero.message } : {}),
    });
  });
  add("output.columns", "Columns", "names", listText(s.columns.map((c) => c.name)), s.columns[0]?.line ?? 0, {
    hint: FIELD_HINTS.columns,
    ...unknownNames(answer, "output.columns", s.columns.map((c) => c.name)),
  });
  add("output.sensitivities", "Sensitivities", "names", listText(s.sensitivities.map((c) => c.name)),
    s.sensitivities[0]?.line ?? 0, {
      hint: FIELD_HINTS.sensitivities,
      ...unknownNames(answer, "output.sensitivities", s.sensitivities.map((c) => c.name)),
    });
  // T2608: with paths, their steps and tolerance.
  if (s.sensitivities.length > 0) {
    add("output.sensitivity_steps", "Sensitivity steps", "text", listText(s.sensitivity_steps ?? []), 0, {
      caption: "Steps",
      hint: FIELD_HINTS.sensitivity_steps,
    });
    add("output.sensitivity_tol", "Sensitivity tolerance", "text", numberText(s.sensitivity_tol ?? null), 0, {
      caption: "Tolerance",
      hint: FIELD_HINTS.sensitivity_tol,
    });
  }
  // T1913: the level columns' category and class; a note while a column has none.
  const level = s.columns.find((c) => LEVEL_COLUMNS.includes(c.name))?.name;
  const hq = s.hq === null || s.hq === undefined ? "" : `${s.hq.category},${s.hq.class}`;
  add("output.hq", "Levels for", "text", hq, 0, {
    hint: FIELD_HINTS.hq_category,
    ...(hq === "" && level !== undefined
      ? { note: `mode column \`${level}\` needs [output] \`hq_category\` and \`hq_class\` (such as "A" and "IIL")` }
      : {}),
  });
  // T2597: with a mode column (or an option left without one); the lag
  // goes with the rate terms.
  const m = modeSystemOf(answer);
  if (s.columns.some((c) => isModeColumn(c.name)) || [m.approximate, m.rate_terms, m.lag].some((v) => v !== null)) {
    const flag = (v) => (v === null ? "" : String(v));
    add("output.approximate", "Approximate modes", "bool", flag(m.approximate), 0, { hint: FIELD_HINTS.approximate });
    add("output.rate_terms", "Rate terms", "bool", flag(m.rate_terms), 0, {
      hint: FIELD_HINTS.rate_terms,
      ...wakeLagFill(answer),
    });
    if (m.rate_terms === true) {
      add("output.lag", "Wake lag", "choice", m.lag ?? "", 0, { choices: ["", "x", "along"], hint: FIELD_HINTS.lag });
      // T2764: the parser takes one of the two.
      if (m.lag === null) {
        add("output.lag_pairs", "Lag pairs", "text", m.lag_pairs.join(", "), 0, { hint: FIELD_HINTS.lag_pairs });
      }
    }
  }
  // T2687: with the past_mcr column (or a factor left without it).
  // T2994: a wave drag's factor is the column's too.
  const kappa = s.kappa ?? null;
  if (kappa !== null || (polars.wave_drag === null && s.columns.some((c) => c.name === "past_mcr"))) {
    add("output.kappa", "Technology factor", "text", numberText(kappa), 0, {
      hint: FIELD_HINTS.kappa,
      ...(kappa === null ? { placeholder: "0.87" } : {}),
    });
  }
  add("output.csv", "CSV file", "text", s.csv ?? "", 0, { hint: FIELD_HINTS.csv });
  const over = maxPointsNote(answer);
  add("sweep.max_points", "Most points", "integer", numberText(s.max_points), 0, {
    hint: maxPointsHint(answer),
    ...(over === "" ? {} : { note: over }),
  });
  // T3397: where the points are trimmed, what is left for it.
  add("sweep.fast", "Fast path", "bool", s.fast === null ? "" : String(s.fast), 0, {
    hint: FIELD_HINTS.fast,
    ...(typeof answer.exact_points === "string" ? { info: answer.exact_points } : {}),
  });
  return { error: null, fields: f };
}

/** A number typed in the form, or an error message. */
export function parseNumber(text, label) {
  const t = text.trim();
  const x = t === "" ? NaN : Number(t);
  return Number.isFinite(x) ? { value: x } : { error: `${label}: "${text}" is not a number` };
}

/** An integer typed in the form, or an error message. */
export function parseInteger(text, label) {
  const n = parseNumber(text, label);
  if (n.error !== undefined) {
    return n;
  }
  return Number.isInteger(n.value) ? n : { error: `${label}: "${text}" is not a whole number` };
}

/** Numbers separated by commas or spaces, or an error message. */
export function parseList(text, label) {
  const parts = text.split(/[\s,]+/).filter((p) => p !== "");
  if (parts.length === 0) {
    return { error: `${label}: give at least one number` };
  }
  const values = [];
  for (const p of parts) {
    const n = parseNumber(p, label);
    if (n.error !== undefined) {
      return n;
    }
    values.push(n.value);
  }
  return { value: values };
}

/** The header values a model path may be (volar-io's `HEADER_KEYS`). */
const HEADER_PATHS = ["Mach", "Sref", "Cref", "Bref", "Xref", "Yref", "Zref", "Zsym", "CDp"];

/**
 * Names separated by commas, or by spaces. T2611: a surface's name may hold
 * a space ("Outer Wing.section5.chord"), so the words between two commas
 * are split only into names of `known` (the model's paths), or, when that
 * fails, when each word looks like a path by itself (a header value or a
 * word with a dot); otherwise they stay one name. Without `known` (the
 * columns) every space splits, but those in a column's brackets
 * (T3259: "downwash(Outer Wing)").
 */
export function parseNames(text, known) {
  if (known === undefined) {
    return text.match(/\w+\([^,]*?\)+|[^\s,]+/g) ?? [];
  }
  const parts = text.split(/,/).map((p) => p.trim().split(/\s+/).filter((w) => w !== ""));
  const isKnown = new Set([...known, ...HEADER_PATHS]);
  return parts.flatMap((words) => {
    if (words.length === 0) {
      return [];
    }
    // best[k]: the first k words as known names, the longest ones first.
    const best = [[]];
    for (let end = 1; end <= words.length; end++) {
      for (let start = 0; start < end && best[end] === undefined; start++) {
        const name = words.slice(start, end).join(" ");
        if (best[start] !== undefined && isKnown.has(name)) {
          best[end] = [...best[start], name];
        }
      }
    }
    const paths = words.every((w) => w.includes(".") || HEADER_PATHS.includes(w));
    return best[words.length] ?? (paths ? words : [words.join(" ")]);
  });
}

/**
 * The values object of parameter `k` with `key` set to `text`, or with
 * its kind changed to `text` (keeping `start` and `stop`, or taking them
 * from a list's ends).
 */
function valuesWith(p, key, text) {
  const v = p.values;
  const ends = () => {
    if (v.kind === "list") {
      return { start: Math.min(...v.values), stop: Math.max(...v.values) };
    }
    return { start: v.start, stop: v.stop };
  };
  if (key === "kind") {
    const { start, stop } = ends();
    switch (text) {
      case "list":
        return { value: { kind: "list", values: v.kind === "list" ? v.values : start === stop ? [start] : [start, stop] } };
      case "count":
        return { value: { kind: "count", start, stop, count: v.kind === "count" ? v.count : 2 } };
      case "step":
        return { value: { kind: "step", start, stop, step: v.kind === "step" ? v.step : stop - start || 1 } };
      case "bounds":
        return { value: { kind: "bounds", start, stop } };
      default:
        return { error: `no value kind "${text}"` };
    }
  }
  const parsed = key === "values" ? parseList(text, key) : key === "count" ? parseInteger(text, key) : parseNumber(text, key);
  if (parsed.error !== undefined) {
    return parsed;
  }
  return { value: { ...v, [key]: parsed.value } };
}

/** T3674: volar_io::sweep::STALL_COLUMNS. */
const STALL_COLUMNS = ["stall_margin", "stalled_strips", "made_up_strips"];

/**
 * T2994: the sweep's section polars as `{file, karman_tsien, wave_drag, extend_polars}`, the
 * file `null` without them (or from an older server).
 */
export function polarsOf(answer) {
  const p = answer?.sweep?.polars ?? null;
  return {
    file: p?.file ?? null,
    karman_tsien: p?.karman_tsien === true,
    wave_drag: p?.wave_drag ?? null,
    extend_polars: p?.extend_polars === true,
  };
}

/**
 * The `volar/sweepEdit` change for field `id` given `text`, as
 * `{change}`, or `{error}` for text the field cannot take; `answer` is
 * the `volar/sweep` answer the form shows.
 */
export function changeOf(answer, id, text) {
  const s = answer.sweep;
  const set = (table, key, value) => ({ change: { op: "set", table, key, value } });
  const [head, second, third] = id.split(".");
  if (head === "parameter") {
    const k = Number(second);
    const p = s.parameters[k];
    if (p === undefined) {
      return { error: `no parameter ${k + 1}` };
    }
    if (third === "path") {
      const path = text.trim();
      return path === "" ? { error: "a parameter needs a path" } : { change: { op: "setParameterPath", index: k, path } };
    }
    const v = valuesWith(p, third, text);
    return v.error !== undefined ? v : { change: { op: "setParameterValues", index: k, values: v.value } };
  }
  if (head === "derived") {
    const k = Number(second);
    if (s.derived[k] === undefined) {
      return { error: `no derived value ${k + 1}` };
    }
    return { change: { op: "setDerived", index: k, [third]: text.trim() } };
  }
  const key = second;
  const t = text.trim();
  switch (id) {
    case "sweep.model":
      return t === "" ? { error: "a sweep needs a model" } : set("sweep", key, t);
    case "sweep.mass":
    case "sweep.run":
    case "output.csv":
      return set(head, key, t === "" ? null : t);
    // T2994: the file with its options, which can't stay without it.
    case "sweep.polars":
    case "sweep.karman_tsien":
    case "sweep.wave_drag":
    case "sweep.extend_polars": {
      const p = polarsOf(answer);
      if (id === "sweep.polars") {
        p.file = t === "" ? null : t;
      } else if (id === "sweep.karman_tsien") {
        p.karman_tsien = t === "true";
      } else if (id === "sweep.extend_polars") {
        p.extend_polars = t === "true";
      } else if (t === "") {
        p.wave_drag = null;
      } else {
        const n = parseNumber(t, "Wave drag factor");
        if (n.error !== undefined) {
          return n;
        }
        p.wave_drag = n.value;
      }
      return {
        change: {
          op: "setPolars",
          file: p.file,
          karman_tsien: p.file !== null && p.karman_tsien ? true : null,
          wave_drag: p.file === null ? null : p.wave_drag,
          extend_polars: p.file !== null && p.extend_polars ? true : null,
        },
      };
    }
    case "sweep.load_factor": {
      if (t === "") {
        return set("sweep", key, null);
      }
      const n = parseNumber(t, "Load factor");
      return n.error !== undefined ? n : set("sweep", key, n.value);
    }
    case "sweep.case":
    case "sweep.max_points":
    case "sweep.samples":
    case "sweep.seed": {
      if (t === "") {
        return set("sweep", key, null);
      }
      const n = parseInteger(t, key);
      return n.error !== undefined ? n : set("sweep", key, n.value);
    }
    case "sweep.sampling":
      return set("sweep", key, t === "factorial" ? null : t);
    case "sweep.fast":
      return set("sweep", key, t === "" ? null : t === "true");
    case "output.hq": {
      // T1913: both keys at once (the parser takes them only together).
      if (t === "") {
        return { change: { op: "setLevels", levels: null } };
      }
      const m = LEVELS_TEXT.exec(t.replace(/\s+/g, ""));
      return m === null
        ? { error: `Levels for: "${text}" is not CAT,CLASS such as A,IIL (A, B or C; I, IIL, IIC, III or IV)` }
        : { change: { op: "setLevels", levels: [m[1], m[2]] } };
    }
    // T2597: the three options together, so that turning the rate terms off
    // also removes the lag, which needs them.
    case "output.approximate":
    case "output.rate_terms":
    case "output.lag": {
      const m = { ...modeSystemOf(answer), [key]: t === "" ? null : key === "lag" ? t : t === "true" };
      const rates = m.rate_terms === true;
      const pairs = rates && m.lag === null ? m.lag_pairs : [];
      return { change: { op: "setModeSystem", ...m, lag: rates ? m.lag : null, lag_pairs: pairs } };
    }
    // T2764: with the options as they are.
    case "output.lag_pairs": {
      const pairs = t.split(",").map((p) => p.trim()).filter((p) => p !== "");
      const bad = pairs.find((p) => !/^[^:]+:[^:]+$/.test(p));
      return bad !== undefined
        ? { error: `Lag pairs: "${bad}" is not UPSTREAM:DOWNSTREAM surface names` }
        : { change: { op: "setModeSystem", ...modeSystemOf(answer), lag_pairs: pairs } };
    }
    case "output.sensitivity_steps": {
      if (t === "") {
        return set("output", key, null);
      }
      const n = parseList(t, "Sensitivity steps");
      return n.error !== undefined ? n : set("output", key, n.value);
    }
    case "output.kappa":
    case "output.sensitivity_tol": {
      if (t === "") {
        return set("output", key, null);
      }
      const n = parseNumber(t, id === "output.kappa" ? "Technology factor" : "Sensitivity tolerance");
      return n.error !== undefined ? n : set("output", key, n.value);
    }
    case "output.columns":
    case "output.sensitivities": {
      const names = key === "columns" ? parseNames(t) : parseNames(t, namesFor(answer, id));
      return set("output", key, names.length === 0 ? null : names);
    }
    default:
      return { error: `no field ${id}` };
  }
}

/** The change that adds a parameter: `alpha` 0 to 10 in 6 values, or the next free name. */
export function addParameter(answer) {
  const used = new Set(answer.sweep.parameters.map((p) => p.path));
  const path = ["alpha", "beta", "Mach", "pb2V", "qc2V", "rb2V"].find((n) => !used.has(n)) ?? "";
  return { op: "addParameter", path, values: { kind: "count", start: 0, stop: 10, count: 6 } };
}

/**
 * T1771: the summary of the CSV a sweep wrote, from the `volar/sweepSummary`
 * answer (`{csv, summary, error}`, summary as `volar sweep --summary CSV
 * --json` prints it): a caption and one row per column, its least and
 * greatest values with their rows (from 1; "" for a column with no values),
 * and (T1899) a "NaN rows" cell when any column counts `missing` rows.
 */
export function summaryOf(reply) {
  if (reply === null || reply === undefined) {
    return { caption: "No summary: the language server did not answer.", header: [], rows: [] };
  }
  if (reply.summary === null || reply.summary === undefined) {
    return { caption: `No summary: ${reply.error}`, header: [], rows: [] };
  }
  const s = reply.summary;
  const name = typeof reply.csv === "string" ? reply.csv.split(/[\\/]/).pop() : "the CSV";
  const end = (e) => (e === null || e === undefined ? ["", ""] : [String(e[0]), String(e[1])]);
  // T1775: which rows failed (the first ten).
  const failed = Array.isArray(s.failed_rows) ? s.failed_rows : [];
  const more = failed.length > 10 ? ` and ${failed.length - 10} more` : "";
  const rows = failed.length > 0 ? ` (row${failed.length === 1 ? "" : "s"} ${failed.slice(0, 10).join(", ")}${more})` : "";
  // T1899: a "NaN rows" column (solved rows without a value: a mode the
  // point does not have) only when some column has any.
  const nan = s.columns.some((c) => typeof c.missing === "number" && c.missing > 0);
  // T1919: a "Levels" column when a level column counts its levels (T1915).
  const lv = s.columns.some((c) => Array.isArray(c.level_counts));
  return {
    caption: `${name}: ${s.solved} solved, ${s.failed} failed${rows}`,
    header: ["Column", "Least", "Row", "Greatest", "Row", ...(nan ? ["NaN rows"] : []), ...(lv ? ["Levels"] : [])],
    rows: s.columns.map((c) => [
      c.name,
      ...end(c.least),
      ...end(c.greatest),
      ...(nan ? [typeof c.missing === "number" && c.missing > 0 ? String(c.missing) : ""] : []),
      ...(lv ? [levelCounts(c.level_counts)] : []),
    ]),
  };
}

/** T1984: what each level column's value means (MIL-F-8785C, `volar_dyn::hq::Level`). */
export const LEVEL_WORDS = { 1: "satisfactory", 2: "acceptable", 3: "controllable", 4: "worse than Level 3" };

/**
 * T1984: the summary table's cells as the form shows them: a level column
 * row's least and greatest values with their meaning ("1 (satisfactory)",
 * "4 (worse than Level 3)"); every other cell as `summaryOf` gives it, which
 * Copy keeps (numbers only).
 */
export function summaryCells(t) {
  return t.rows.map((r) =>
    !LEVEL_COLUMNS.includes(r[0])
      ? r
      : r.map((v, k) => ((k === 1 || k === 3) && LEVEL_WORDS[v] !== undefined ? `${v} (${LEVEL_WORDS[v]})` : v)),
  );
}

/**
 * T1919: a level column's `level_counts` as `volar sweep`'s summary
 * writes them ("2 at level 1, 1 worse"; levels without rows left out), or
 * "" for a column without counts.
 */
export function levelCounts(counts) {
  if (!Array.isArray(counts)) {
    return "";
  }
  const what = ["at level 1", "at level 2", "at level 3", "worse"];
  return counts
    .map((n, k) => (n > 0 ? `${n} ${what[k]}` : null))
    .filter((p) => p !== null)
    .join(", ");
}

/**
 * T1796: the summary caption split around its failed row numbers, so each
 * number can open the CSV at its row: `{before, rows, after}` with
 * `before + rows.join(", ") + after` the caption, or null when no row
 * failed or the CSV is not there to open (summaryCsv).
 */
export function captionLinks(reply) {
  const failed = Array.isArray(reply?.summary?.failed_rows) ? reply.summary.failed_rows : [];
  if (failed.length === 0 || summaryCsv(reply) === null) {
    return null;
  }
  const caption = summaryOf(reply).caption;
  const rows = failed.slice(0, 10);
  const more = failed.length > 10 ? ` and ${failed.length - 10} more` : "";
  const after = `${more})`;
  const listed = rows.join(", ") + after;
  return { before: caption.slice(0, caption.length - listed.length), rows, after };
}

/** T1771: whether "Show summary" can ask: the sweep file has a csv key. */
export function summaryState(answer) {
  return typeof answer?.sweep?.csv === "string" && answer.sweep.csv !== ""
    ? { disabled: false, title: `Summarise ${answer.sweep.csv}, the CSV the sweep writes` }
    : { disabled: true, title: "Add a CSV file (csv) to summarise the sweep's results" };
}

/**
 * T1774: the CSV "Open CSV" opens beside the form (the answer's full
 * path), or null when the file is not written yet or not named.
 */
export function summaryCsv(reply) {
  if (typeof reply?.csv !== "string" || reply.csv === "") {
    return null;
  }
  const waiting = typeof reply.error === "string" && reply.error.endsWith(" is not written yet: run the sweep");
  return waiting ? null : reply.csv;
}

/**
 * T2702: what "Reaches" asks: the outputs of the summary, the parameters
 * one of which "for each" may name (none for a sweep of one), and the
 * second parameter as the first choice, since `volar sweep --between` needs
 * one that varies alone.
 */
export function reachChoices(reply, answer) {
  const columns = (reply?.summary?.columns ?? []).map((c) => c.name);
  const paths = (answer?.sweep?.parameters ?? []).map((p) => p.path);
  return { columns, per: paths.length > 1 ? paths : [], chosen: paths.length > 1 ? paths[1] : "" };
}

/** A number as the sweep editor's sentences write it: six digits at most. */
export function shortNumber(v) {
  return String(Number(v.toPrecision(6)));
}

/**
 * T2702: a `volar/sweepFirst` answer as lines `{text, row}`: where the
 * output meets the value on the line between two rows of the CSV, with the
 * row found (from 1) to open, or null for a line without one. What never
 * reaches the value, and what the program refuses, is in its own words.
 */
export function reachLines(reply) {
  if (reply === null || reply === undefined) {
    return [{ text: "No answer from the language server.", row: null }];
  }
  if (reply.first === null || reply.first === undefined) {
    return [{ text: String(reply.error), row: null }];
  }
  const { column, value, per, rows, unreached } = reply.first;
  const at = (v) => (per === null ? "" : `at ${per} = ${v}, `);
  return [
    ...rows.map((r) => {
      const b = r.between;
      const where = b.before === null ? `in row ${r.row}` : `between rows ${b.before} and ${r.row}`;
      const place = b.at === null ? "" : `at ${b.parameter} = ${shortNumber(b.at)}, `;
      return { text: `${at(r.parameters[per])}${column} reaches ${value} ${place}${where}`, row: r.row };
    }),
    ...unreached.map((u) => {
      const range =
        u.least === null
          ? "no solved row has a value"
          : u.least === u.greatest
            ? `it stays ${u.least}`
            : `it goes from ${u.least} to ${u.greatest}`;
      return { text: `${at(u.at)}${column} never reaches ${value} (${range})`, row: null };
    }),
  ];
}

/**
 * T3303: where the parabola through the best row `row` turns, from its
 * `between` (`volar sweep --best --between`): `{parameter, at, value, rows}`
 * with the three rows it goes through in the parameter's order; null without
 * one.
 */
export function turnOf(row, between) {
  const { parameter, at, value, beside } = between ?? {};
  return Array.isArray(beside) && value !== null ? { parameter, at, value, rows: [beside[0], row, beside[1]] } : null;
}

/** What a best row's `between` adds to its line: where the parabola turns, or why there is none (T3303). */
function betweenText(row, between, end) {
  const top = turnOf(row, between);
  if (top !== null) {
    const at = `${top.parameter} = ${shortNumber(top.at)}: ${shortNumber(top.value)}`;
    return `; ${end} between the rows at ${at} (parabola through rows ${top.rows.join(", ")})`;
  }
  const why = String(between?.why ?? "").replaceAll("`", "");
  // Of a row at an end the line has said the first half.
  return why === "" ? "" : why.includes(", at an end of ") ? why.slice(why.indexOf(", at an end of ")) : `; ${why}`;
}

/**
 * T2621: a `volar/sweepBest` answer as lines `{text, row}`: the output's
 * least or greatest value with the other parameters (and derived values)
 * there, and the row (from 1) to open. What the program refuses is in its
 * own words; rows that failed or have no value take no part. The parameters
 * stand in the order of the sweep file (`answer`), as the CSV's columns do.
 * T3303: then where the parabola through the row and its neighbours turns.
 */
export function bestLines(reply, answer) {
  if (reply === null || reply === undefined) {
    return [{ text: "No answer from the language server.", row: null }];
  }
  if (reply.best === null || reply.best === undefined) {
    return [{ text: String(reply.error), row: null }];
  }
  const { column, greatest, per, rows } = reply.best;
  if (rows.length === 0) {
    return [{ text: `no solved row has a value of ${column}`, row: null }];
  }
  const paths = (answer?.sweep?.parameters ?? []).map((p) => p.path);
  // A derived value, which is no parameter of the file, comes last.
  const order = (n) => (paths.findIndex((p) => n === p || n === `target(${p})`) + paths.length + 1) % (paths.length + 1);
  const place = (names, r) => names.map((n) => `${n} = ${shortNumber(r.parameters[n])}`).join(", ");
  return rows.map((r) => {
    const v = r.outputs[column];
    // A NaN is never the least; JSON has no word for an infinite value.
    const value = v === null ? "infinite" : shortNumber(v);
    const word = LEVEL_COLUMNS.includes(column) && LEVEL_WORDS[v] !== undefined ? ` (${LEVEL_WORDS[v]})` : "";
    const others = Object.keys(r.parameters).filter((n) => n !== per);
    others.sort((a, b) => order(a) - order(b));
    const at = others.length === 0 ? "" : `at ${place(others, r)}, `;
    const where = per === null ? "" : `at ${place([per], r)}, `;
    const end = greatest ? "greatest" : "least";
    return {
      text: `${where}${column} is ${end} ${at}in row ${r.row}: ${value}${word}${betweenText(r.row, r.between, end)}`,
      row: r.row,
    };
  });
}

/**
 * T2643: the outputs that the form's sensitivities can be sorted by: the
 * file's columns that have sensitivities, else AVL's totals and derivatives.
 */
export function strongestOutputs(answer) {
  // T3280: of AVL's derivatives only these have sensitivities.
  const sloped = ["CLa", "CYb", "Clp", "Cmq", "Cnr", "Cma"];
  const without = (c) =>
    isModeColumn(c) || OF_PART.test(c) || /^(past_mcr|neutral_point|static_margin|maneuver_point|maneuver_margin|\w+_mesh_error|stall_margin|stalled_strips|made_up_strips)$/.test(c) ||
    (/^C[LYDlmn][abpqr]$/.test(c) && !sloped.includes(c));
  const own = (answer?.sweep?.columns ?? []).map((c) => c.name).filter((c) => !without(c));
  return own.length > 0
    ? own
    : ["CL", "CD", "CY", "Cl", "Cm", "Cn", "CDff", "e", "CLa", "CYb", "Clp", "Cmq", "Cnr", "Cma"];
}

/** The parameter that sweeps `path` from one percent under `value` to one percent over it. */
export function onePercentParameter(answer, path, value) {
  // Twelve digits: 1.01 times 0.6 is 0.606, not 0.6060000000000001.
  const [low, high] = [0.99, 1.01].map((f) => Number((f * value).toPrecision(12))).sort((a, b) => a - b);
  const sampling = answer?.sweep?.sampling?.kind;
  const first = answer?.sweep?.parameters?.[0]?.values;
  const count = first?.kind === "list" ? first.values.length : first?.count;
  const values =
    sampling === "lhs"
      ? { kind: "bounds", start: low, stop: high }
      : sampling === "zip" && count > 1
        ? { kind: "count", start: low, stop: high, count }
        : { kind: "list", values: [low, value, high] };
  return { op: "addParameter", path, values };
}

/**
 * T3378: the paths that the "Sensitivities" line's field `text` asks for, a
 * comma-separated list; every dimension (`shape`) when it is empty.
 */
export function sensitivityPaths(text) {
  const paths = text.split(",").map((p) => p.trim()).filter((p) => p !== "");
  return paths.length > 0 ? paths : ["shape"];
}

/**
 * T3870: what of the sweep of `answer` the sensitivities depend on, each with
 * its name for people: `volar sweep --sensitivities` solves the base run case,
 * not the points, so the parameters and the `[output]` columns are none of it.
 * null for an answer without a sweep.
 */
export function sensitivityQuestion(answer) {
  const s = answer?.sweep;
  if (!s) {
    return null;
  }
  const steps = (s.sensitivity_steps ?? []).map((step, k) => [s.sensitivities[k]?.name, step]);
  const p = s.polars ?? null;
  return {
    model: s.model,
    "mass file": s.mass,
    "run file": s.run,
    "run case": s.case ?? 1,
    polars: p === null ? null : [p.file, p.karman_tsien, p.wave_drag],
    "fast path": s.fast ?? true,
    "sensitivity steps": steps.sort(([a], [b]) => (a < b ? -1 : 1)),
    "sensitivity tolerance": s.sensitivity_tol ?? null,
  };
}

/** Names as "a", "a and b" or "a, b and c". */
const listed = (names) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);

/** The hint on what opens the CSV `name` at one of its rows. */
export function rowTitle(row) {
  return `Open the CSV at row ${row} (Ctrl+click or Cmd+click: the airplane model of that point)`;
}

/** T3143: what a click on such a thing asks for: the row, or with Ctrl (Cmd on a Mac) its point's model. */
export function rowMessage(event, name, row) {
  return { type: event.ctrlKey || event.metaKey ? "open-model" : "open-row", name, row };
}

/**
 * T3881: the line above a summary or results when a file that the sweep reads
 * was written after its CSV; "" when none was. `times` is `{files: [{name,
 * time}], csv, name}`, `name` the CSV's and times in milliseconds, null for a
 * file that is not there.
 */
export function newerThanCsv(times) {
  const newer = times.csv === null ? [] : times.files.filter((f) => f.time !== null && f.time > times.csv);
  const names = newer.map((f) => f.name);
  return names.length === 0
    ? ""
    : `${listed(names)} ${names.length === 1 ? "was" : "were"} saved after ${times.name} was written: a new run may give other numbers.`;
}

/**
 * T3870: the note on sensitivities asked for at `question` when the file asks
 * another one now; "" while it is the same, or while the file does not read.
 * T3881: or when one of the files it reads was written since: `then` and `now`
 * are their times (`{name, time}`) at the question and now.
 */
export function oldSensitivities(question, answer, then = [], now = []) {
  const asks = sensitivityQuestion(answer);
  if (question === null || asks === null) {
    return "";
  }
  const changed = Object.keys(asks).filter((k) => JSON.stringify(asks[k]) !== JSON.stringify(question[k]));
  if (changed.length > 0) {
    return `Of the sweep file as it was before its ${changed.join(", ")} changed: press Find for new ones.`;
  }
  const written = now.filter((f) => then.some((t) => t.name === f.name && t.time !== f.time)).map((f) => f.name);
  return written.length === 0
    ? ""
    : `Of ${listed(written)} as ${written.length === 1 ? "it was" : "they were"} before the last change: press Find for new ones.`;
}

/**
 * T3429: how many of the numbers of an answer at twice the vortex counts the
 * mesh decides (`mesh_decides`), in the words of `volar sweep`'s note
 * (`MeshDecides` in crates/volar-cli/src/sensitivities.rs); "" for an answer
 * without them.
 */
export function meshLine(reply) {
  const found = reply?.json?.mesh_decides;
  if (!found) {
    return "";
  }
  const { numbers, signs, apart } = found;
  // The verb's ending: one thing `stays`, several `stay`.
  const s = (n) => (n === 1 ? "s" : "");
  if (signs + apart === 0) {
    const kept = numbers === 1 ? "the number keeps its" : `all ${numbers} numbers keep their`;
    return `At twice the vortex counts ${kept} sign and stay${s(numbers)} within a tenth.`;
  }
  return (
    `At twice the vortex counts ${signs} of ${numbers} number${numbers === 1 ? "" : "s"} change${s(signs)} sign and ` +
    `${apart} more move${s(apart)} by over a tenth; those are the mesh's more than the airplane's.`
  );
}

/**
 * T2643, T3378: the answer to "Sensitivities" (`{json}`, what `volar sweep
 * FILE --sensitivities PATH,... --json` prints, or `{error}`) as a caption and
 * rows, sorted by the output `column` as `--sort COLUMN` does: each path, its
 * value, how much each output of `columns` (`column` first) changes for one
 * percent more of it (null: undefined; 0 for a derivative within its own
 * error bound, the round-off of a symmetric airplane's CY), the derivatives
 * themselves (`slopes`), and whether it can be swept (its
 * value is not zero and the sweep doesn't have it yet); then the paths that
 * failed, each with why. T3408: with an answer at twice the vortex counts too,
 * `twice` has the derivatives there (null: none asked for) and `apart` whether
 * the two differ by more than a tenth of the larger one, so that the number
 * is the mesh's more than the airplane's.
 */
export function strongestRows(reply, answer, column) {
  if (typeof reply?.error === "string") {
    return { caption: reply.error, columns: [], rows: [], failed: [] };
  }
  const { json } = reply;
  const failed = json.paths.flatMap(({ path, error, doubled }) =>
    typeof (error ?? doubled?.error) === "string"
      ? [{ path, error: error ?? `at twice the vortex counts: ${doubled.error}` }]
      : [],
  );
  if (!json.columns.includes(column)) {
    return { caption: `This answer does not have ${column}: press Find again.`, columns: [], rows: [], failed };
  }
  const others = strongestOutputs(answer).filter((c) => c !== column && json.columns.includes(c));
  const columns = [column, ...others];
  const slope = (p, c) => {
    const d = p.derivatives?.[c];
    if (typeof d !== "number") {
      return null;
    }
    return Math.abs(d) <= (p.bounds?.[c] ?? 0) ? 0 : d;
  };
  const swept = new Set((answer?.sweep?.parameters ?? []).map((p) => p.path));
  const rows = json.paths
    .filter((p) => p.error === null)
    .map((p) => {
      const slopes = columns.map((c) => slope(p, c));
      const twice = p.doubled ? columns.map((c) => slope(p.doubled, c)) : null;
      return {
        path: p.path,
        value: p.value,
        slopes,
        // Never -0.
        changes: slopes.map((d) => (d === null ? null : 0.01 * p.value * d || 0)),
        sweep: p.value !== 0 && !swept.has(p.path),
        twice,
        apart: slopes.map((d, k) => {
          const t = twice?.[k] ?? null;
          return d !== null && t !== null && Math.abs(d - t) > 0.1 * Math.max(Math.abs(d), Math.abs(t));
        }),
      };
    });
  const size = (r) => (r.changes[0] === null ? -1 : Math.abs(r.changes[0]));
  rows.sort((a, b) => size(b) - size(a));
  if (rows.length === 0 || size(rows[0]) <= 0) {
    const caption = rows.length === 0 ? "No path was solved." : `None of these changes ${column} in run case ${json.case}.`;
    return { caption, columns, rows, failed };
  }
  // T3387: how the program solved them.
  const arrow = "; an arrow leads to the number at twice the vortex counts where that differs by over a tenth";
  const how =
    (json.fast ? "solved fast, equal to round-off" : "each solved exactly") +
    (rows.some((r) => r.twice !== null) ? arrow : "");
  return { caption: `${column} in run case ${json.case} changes most with these (${how}):`, columns, rows, failed };
}
