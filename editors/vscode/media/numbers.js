// How the panels write numbers. Free of the DOM, for the unit tests.

/** T2862: `v` with `decimals` decimals, without the sign of a number that reads zero (`0.00`, not `-0.00`). */
export function fixed(v, decimals) {
  const text = v.toFixed(decimals);
  return Number(text) === 0 ? (0).toFixed(decimals) : text;
}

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

/** `zeroNote` of the first of `cases` that has one, with how many others have one too; "" for none. */
export function zeroNotes(cases) {
  const [first = "", ...more] = cases.map((c) => zeroNote(c.case, c.zero)).filter((s) => s !== "");
  return first + (more.length === 0 ? "" : ` (${more.length} more case${more.length === 1 ? "" : "s"} too)`);
}
