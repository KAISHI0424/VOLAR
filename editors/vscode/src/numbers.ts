// How the panels, the tree and the reports write numbers.

/**
 * A number with the `d` decimals of AVL's Fortran `F` format (`F10.5` in
 * FT, `F11.6` in ST), T2839: but a value that rounds to zero without AVL's
 * minus sign (`0.00000`, where AVL prints `-0.00000`). JSON's `"NaN"`, `"Infinity"` and
 * `"-Infinity"` and anything else that is not a number stay as text.
 */
export function avlNumber(v: unknown, d: number): string {
  if (typeof v !== "number") {
    return v === null || v === undefined ? "" : String(v);
  }
  const text = v.toFixed(d);
  return Number(text) === 0 ? (0).toFixed(d) : text;
}

/**
 * T3076: a copied cell a spreadsheet would take for a formula (it begins with `=`, `+`, `-` or `@` and is no
 * number, such as a run case's title `=1+1`) begins with an apostrophe, which marks it as text there. Numbers,
 * percentages and a lone `-` or `+` stay as they are. media/numbers.js has the same for the web pages. T3103: so
 * does one that begins with a `"`, after which a spreadsheet reads on to the next `"`, over tabs and line ends.
 */
export function spreadsheetCell(text: string): string {
  return /^[=@"]|^[+-](?=.)(?!(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?( ?%)?$)(?!(Infinity|NaN)$)/.test(text)
    ? `'${text}`
    : text;
}
