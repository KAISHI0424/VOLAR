// How the panels write numbers. Free of the DOM, for the unit tests.

/** T2862: `v` with `decimals` decimals, without the sign of a number that reads zero (`0.00`, not `-0.00`). */
export function fixed(v, decimals) {
  const text = v.toFixed(decimals);
  return Number(text) === 0 ? (0).toFixed(decimals) : text;
}

/** T2869: how every hover of a plot and of the 3D view writes a number: five significant digits at most (a label's may be fewer), and no `-0`. */
export const hoverNumber = (v, digits = 5) => String(Number(v.toPrecision(digits)) + 0);

/**
 * T3076: a copied cell a spreadsheet would take for a formula (it begins with `=`, `+`, `-` or `@` and is no
 * number, such as a run case's title `=1+1`) begins with an apostrophe, which marks it as text there. Numbers,
 * percentages and a lone `-` or `+` stay as they are. src/numbers.ts has the same for the results panel's tables.
 * T3103: so does one that begins with a `"`, after which a spreadsheet reads on to the next `"`, over tabs and line
 * ends.
 */
export function spreadsheetCell(text) {
  return /^[=@"]|^[+-](?=.)(?!(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?( ?%)?$)(?!(Infinity|NaN)$)/.test(text)
    ? `'${text}`
    : text;
}

const RUN_PAGE = "https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md";

/**
 * T3568: the note the program prints for run case `run` when its density or gravity is zero (`zero` in the JSON of its
 * modes, response, frequency response and root locus), or "". src/panels/results-tables.ts has the same for the tables.
 */
export function zeroNote(run, zero) {
  if (!Array.isArray(zero) || zero.length === 0) {
    return "";
  }
  const what = zero.length === 1 ? `${zero[0]} is` : `${zero.join(" and its ")} are`;
  return `run case ${run}: its ${what} zero, so this is not how the airplane flies; see ${RUN_PAGE}`;
}

/**
 * T3884: the note the program prints for a model without a mass file (`no_apparent_mass` in the JSON `result` of its
 * modes, response, frequency response and root locus), or "". `NO_APPARENT_MASS` in src/panels/results-tables.ts and
 * in crates/volar-cli/src/dynamics.rs has the same words.
 */
export function massNote(result) {
  return result?.no_apparent_mass === true
    ? "no .mass file was read, so the air's apparent mass is left out, as in AVL (any mass file adds it: see docs/dynamics.md)"
    : "";
}

/**
 * T3760: the note the program prints where the vortex cores of a wake move the neutral point (`moved_by_cores` in the
 * JSON of its modes, response, frequency response and root locus), or ""; the case is named where it is not `run`.
 * src/panels/results-tables.ts has the same for the tables.
 */
export function coresNote(run, moved) {
  const { neutral_point: withCores, without_cores: without, shift, pairs } = moved ?? {};
  if (![withCores, without, shift].every((v) => typeof v === "number") || !Array.isArray(pairs)) {
    return "";
  }
  const where = pairs.map((p) => `${p.downstream} inside the vortex cores of ${p.upstream}'s wake`).join(", ");
  const way = shift < 0 ? "forward" : "aft";
  return (
    `${moved.case === run ? "" : `run case ${moved.case}: `}${where}: they move the neutral point ` +
    `${(100 * Math.abs(shift)).toFixed(1)} % of Cref ${way} (Xnp ${withCores.toFixed(6)}, without them ` +
    `${without.toFixed(6)}), and the short period with it; see volar derivs --wake-cores`
  );
}

/**
 * T3937: the note the program prints for run case `run` when no solid body has its moments of inertia (`odd_inertia` in
 * the JSON of its modes, response, frequency response and root locus), or "". src/panels/results-tables.ts has the same
 * for the tables.
 */
export function inertiaNote(run, odd) {
  return typeof odd === "string" && odd !== "" ? `run case ${run}: ${odd}` : "";
}

/** The first of `notes` that is not "", with how many others are not; "" for none. */
function firstNote(notes) {
  const [first = "", ...more] = notes.filter((s) => s !== "");
  return first + (more.length === 0 ? "" : ` (${more.length} more case${more.length === 1 ? "" : "s"} too)`);
}

/** `zeroNote` of the first of `cases` that has one, with how many others have one too; "" for none. */
export function zeroNotes(cases) {
  return firstNote(cases.map((c) => zeroNote(c.case, c.zero)));
}

/** `inertiaNote` of the first of `cases`, as `zeroNotes`. */
export function inertiaNotes(cases) {
  return firstNote(cases.map((c) => inertiaNote(c.case, c.odd_inertia)));
}
