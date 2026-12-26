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
