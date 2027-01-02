// T1617: the results of a sweep in the sweep editor: the CSV that
// `volar sweep` wrote, read into a table that sorts by any column, and a
// line plot of one output against one parameter, with a line for each set of
// the other parameters' values. Free of the DOM, so the unit tests check its
// numbers.

import { TICK_LETTER, leftMargin, pictureFile, thinned } from "./plot-frame.js";
import { turnOf } from "./sweep-form.js";

/** The table shows at most this many rows (Copy takes them all). */
export const MAX_ROWS = 500;

/** The plot draws at most this many lines, one colour each. */
export const MAX_LINES = 6;

/** The plot's size in pixels and the room around it. */
export const PLOT = { width: 560, height: 320, left: 70, right: 16, top: 16, bottom: 44 };

/** T3449: the plot's size where the editor has `room` pixels across: lower in a narrow one. */
export function plotSize(room) {
  const width = Math.min(900, Math.max(260, Math.floor(room)));
  return { ...PLOT, width, height: Math.min(PLOT.height, Math.max(200, Math.round(0.6 * width))) };
}

/**
 * A sweep CSV's text as `{header, rows}`, each row `{row, cells}` with its
 * number in the file (from 1, as `volar sweep` numbers failed rows) and a
 * cell per column, the last one the row's `error` (which may hold commas);
 * or `{error}` for a text that is no sweep CSV.
 */
export function readResults(text) {
  const lines = text.split(/\r?\n/);
  const header = lines[0].split(",");
  if (header.length < 2 || header[header.length - 1] !== "error") {
    return { error: "not a CSV that volar sweep wrote" };
  }
  const n = header.length;
  const rows = [];
  for (let k = 1; k < lines.length; k++) {
    if (lines[k] === "" && k === lines.length - 1) {
      break;
    }
    const cells = lines[k].split(",");
    if (cells.length < n) {
      return { error: `line ${k + 1} does not fit the header` };
    }
    rows.push({ row: k, cells: [...cells.slice(0, n - 1), cells.slice(n - 1).join(",")] });
  }
  return { header, rows };
}

/** A cell's value, or NaN for an empty one or a text; the program writes `inf` and `-inf` (T3866, T3867). */
function valueOf(cell) {
  return cell === "" ? NaN : Number(cell.replace(/^(-?)inf$/, "$1Infinity"));
}

/** A cell as the table shows it: numbers to 6 digits, texts as they are. */
export function cellText(cell) {
  const v = valueOf(cell);
  return Number.isFinite(v) ? String(Number(v.toPrecision(6))) : cell;
}

/**
 * T2987: for each column of `table` the spread of its numbers over the rows
 * that have one: `text` ("low to high", or the one number when they all read
 * the same), the CSV rows of the lowest and of the highest number (`low` and
 * `high`, a row counting when its number reads as the lowest or highest does)
 * and `note`, naming those rows, or null for no spread; null for a column
 * with fewer than two numbers and for the errors.
 */
export function resultRanges(table) {
  return table.header.map((_, k) => {
    const numbers = k === table.header.length - 1 ? [] : table.rows.filter((r) => Number.isFinite(valueOf(r.cells[k])));
    if (numbers.length < 2) {
      return null;
    }
    const values = numbers.map((r) => valueOf(r.cells[k]));
    const [least, most] = values.reduce(([a, b], v) => [Math.min(a, v), Math.max(b, v)], [Infinity, -Infinity]);
    const [low, high] = [cellText(String(least)), cellText(String(most))];
    if (low === high) {
      return { text: high, low: [], high: [], note: null };
    }
    const rows = (as) => numbers.filter((r) => cellText(r.cells[k]) === as).map((r) => r.row);
    const named = (of) =>
      of.length === 1 ? `row ${of[0]}` : `rows ${of.slice(0, -1).join(", ")} and ${of[of.length - 1]}`;
    const some = (of) => (of.length > 10 ? `${of.length} rows` : named(of));
    const [lows, highs] = [rows(low), rows(high)];
    return { text: `${low} to ${high}`, low: lows, high: highs, note: `low: ${some(lows)}, high: ${some(highs)}` };
  });
}

/** T3077: a number of a condition. */
const BOUND = "[+-]?(?:\\d+\\.?\\d*|\\.\\d+)(?:e[+-]?\\d+)?";

/** T3077: whether the CSV's cell `cell` fits a condition; "=" as the table shows both, to 6 digits. */
function fits(cell, { op, bound }) {
  const v = valueOf(cell);
  if (Number.isNaN(v)) {
    return false;
  }
  switch (op) {
    case ">":
      return v > bound;
    case ">=":
      return v >= bound;
    case "<":
      return v < bound;
    case "<=":
      return v <= bound;
    default:
      return v === bound || cellText(cell) === cellText(String(bound));
  }
}

/**
 * T3077: `table` with the rows that `filter` keeps, and those of its `own` and
 * `theirs` (comparedTable's), as `{table, note}`: conditions on a column
 * (`CL > 0.5`, `row <= 10`, `Mach = 0.3`), or on any of a row's numbers
 * (`> 100`), which must all fit, and words that the row's error must hold, or
 * `error` for every failed row. A filter that names no column of the table, or
 * that holds a sign without its number, keeps every row and `note` says why.
 * `where` (T3825) are the conditions as `volar sweep --summary --where` takes
 * them, none where every row is kept, or null for a filter that has words or
 * a number of any column, which it does not know.
 */
export function filteredResults(table, filter) {
  const last = table.header.length - 1;
  // The longest name first: "CL" is the start of "CLa", and `trim(a b) > 1` has a space.
  const names = [...new Set([...table.header.slice(0, last), "row"])].sort((a, b) => b.length - a.length);
  const literal = names.map((n) => n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|");
  const conditions = [];
  const pattern = new RegExp(
    `(?:^|(?<=[\\s,]))(${literal}|[^\\s,<>=]*)\\s*(>=|<=|>|<|=)\\s*(${BOUND})(?=[\\s,]|$)`,
    "gi",
  );
  const rest = String(filter ?? "").replace(pattern, (_, name, op, bound) => {
    conditions.push({ name, op, bound: Number(bound) });
    return " ";
  });
  const words = rest
    .toLowerCase()
    .split(/\s+/)
    // What stands between two conditions.
    .map((w) => (conditions.length === 0 ? w : w.replace(/^,+|^and$/, "")))
    .filter((w) => w !== "")
    .join(" ");
  if (conditions.length === 0 && words === "") {
    return { table, note: "", where: [] };
  }
  if (/[<>=]/.test(words)) {
    return { table, note: `Not filtered: "${words}" is no condition such as CL > 0.5.`, where: [] };
  }
  const places = conditions.map(({ name }) => {
    const same = table.header.findIndex((h, k) => k < last && h === name);
    const alike = table.header.findIndex((h, k) => k < last && h.toLowerCase() === name.toLowerCase());
    return same >= 0 ? same : alike >= 0 ? alike : name.toLowerCase() === "row" ? "row" : name === "" ? "any" : null;
  });
  const unknown = places.indexOf(null);
  if (unknown >= 0) {
    return { table, note: `Not filtered: the results have no column "${conditions[unknown].name}".`, where: [] };
  }
  const keeps = (r) =>
    conditions.every((c, i) => {
      const at = places[i];
      const cells = at === "row" ? [String(r.row)] : at === "any" ? r.cells.slice(0, last) : [r.cells[at]];
      return cells.some((cell) => fits(cell, c));
    }) &&
    (words === "" || (words === "error" ? r.cells[last] !== "" : r.cells[last].toLowerCase().includes(words)));
  const kept = new Set(table.rows.filter(keeps).map((r) => r.row));
  const only = (t) => ({ ...t, rows: t.rows.filter((r) => kept.has(r.row)) });
  const parts = Object.fromEntries(["own", "theirs"].filter((k) => table[k]).map((k) => [k, only(table[k])]));
  return {
    table: { ...only(table), ...parts },
    note: `${kept.size} of ${table.rows.length} rows fit the filter.`,
    where:
      words !== "" || places.includes("any")
        ? null
        : conditions.map(({ op, bound }, i) => `${table.header[places[i]] ?? "row"} ${op} ${bound}`),
  };
}

/**
 * The order after a click on column `column` (its index; -1 for the row
 * numbers) while the table is sorted by `sort`: smallest first, then largest
 * first, then the file's order (null).
 */
export function nextSort(sort, column) {
  if (sort === null || sort.column !== column) {
    return { column, down: false };
  }
  return sort.down ? null : { column, down: true };
}

/**
 * `rows` in the order `sort` asks for: by value, texts by their letters;
 * cells without a value come last either way, and equal ones keep the
 * file's order.
 */
export function sortedRows(rows, sort) {
  if (sort === null) {
    return rows;
  }
  const { column, down } = sort;
  if (column < 0) {
    return down ? [...rows].reverse() : rows;
  }
  // The error column holds texts, every other one numbers.
  const texts = rows.length > 0 && column === rows[0].cells.length - 1;
  const key = (r) => (texts ? r.cells[column] : valueOf(r.cells[column]));
  const none = (k) => (texts ? k === "" : Number.isNaN(k));
  return [...rows].sort((a, b) => {
    const [x, y] = [key(a), key(b)];
    if (none(x) || none(y)) {
      return Number(none(x)) - Number(none(y));
    }
    const order = x < y ? -1 : x > y ? 1 : 0;
    return down ? -order : order;
  });
}

/**
 * How many of the CSV's first columns are the parameters and derived values
 * of the sweep file in `answer` (a `volar/sweep` answer), as `{parameters,
 * inputs}` (inputs counts both); null when the CSV's columns are not this
 * file's (it was edited since the run). A trim target's column is
 * `target(CL)`.
 */
export function inputColumns(header, answer) {
  const sweep = answer?.sweep;
  if (!sweep) {
    return null;
  }
  const paths = sweep.parameters.map((p) => p.path);
  const derived = (sweep.derived ?? []).map((d) => d.path);
  const same =
    paths.every((p, k) => header[k] === p || header[k] === `target(${p})`) &&
    derived.every((d, k) => header[paths.length + k] === d);
  const inputs = paths.length + derived.length;
  return same && paths.length > 0 && inputs < header.length - 1 ? { parameters: paths.length, inputs } : null;
}

/**
 * T3542, T3866: `x` in the fewest digits that read back as it, as the program's
 * CSV files have it (`csv_number`): with an exponent below 1e-5 and from 1e16 on.
 */
export function decimal(x) {
  const size = Math.abs(x);
  if (size === Infinity) {
    return x > 0 ? "inf" : "-inf";
  }
  if (Object.is(x, -0)) {
    return "-0";
  }
  return size !== 0 && (size < 1e-5 || size >= 1e16) ? x.toExponential().replace("+", "") : String(x);
}

/** T3542: a table of {@link comparedTable} as the CSV that `volar compare --output` writes. */
export const differencesCsv = ({ header, rows }) => {
  const last = header.length - 1;
  const cell = (c, k) => (k === last || c === "" ? c : decimal(valueOf(c)));
  return [header.join(","), ...rows.map((r) => r.cells.map(cell).join(","))].map((l) => `${l}\n`).join("");
};

/** T3518: two inputs are the same this close, as a share of the column's largest (`volar compare`'s INPUT_TOL). */
const INPUT_TOL = 1e-9;

/** T3518: the name of the CSV `other` beside the CSV `csv`: its path in full where the names are the same. */
function otherName(csv, other) {
  const base = (file) => String(file).split(/[\\/]/).pop();
  return base(other) === base(csv) ? String(other) : base(other);
}

/**
 * T3518: `table` minus the table of the results answer `other`, for "Compare...":
 * `table`'s first `inputs` columns as they are, then `table` minus `other` for
 * each output of both (empty where one has no number), and either row's error;
 * `name` is how the other CSV is called, and `own` and `theirs` (T3536) are
 * the two tables' own rows in the same columns. `{name, error}` when there is no such
 * table or its rows are not at the same inputs, as `volar compare` tells.
 */
export function comparedTable(table, inputs, csv, other) {
  const name = otherName(csv, other.csv);
  const refuse = (why) => ({ name, error: `Not compared: ${why}` });
  if (typeof other.text !== "string") {
    return refuse(other.error ?? `${name} does not read`);
  }
  const b = readResults(other.text);
  if (b.error !== undefined) {
    return refuse(`${name}: ${b.error}`);
  }
  const last = table.header.length - 1;
  const place = table.header.map((h) => b.header.indexOf(h));
  const lacking = place.slice(0, inputs).findIndex((k) => k < 0);
  if (lacking >= 0) {
    return refuse(`${name} has no input column ${table.header[lacking]}`);
  }
  if (b.rows.length !== table.rows.length) {
    return refuse(`${name} has ${b.rows.length} rows, not ${table.rows.length}`);
  }
  for (let k = 0; k < inputs; k++) {
    const pairs = table.rows.map((r, i) => [valueOf(r.cells[k]), valueOf(b.rows[i].cells[place[k]])]);
    const largest = pairs.flat().reduce((m, x) => (Number.isFinite(x) ? Math.max(m, Math.abs(x)) : m), 0);
    const within = INPUT_TOL * largest + 1e-12;
    // Two that are no numbers (a derived value's) are the same.
    const same = ([x, y]) => Object.is(x, y) || x === y || Math.abs(x - y) <= within;
    const row = pairs.findIndex((p) => !same(p));
    if (row >= 0) {
      const [x, y] = [table.rows[row].cells[k], b.rows[row].cells[place[k]]];
      return refuse(`in row ${row + 1} ${table.header[k]} is ${x}, and ${y} in ${name}`);
    }
  }
  const outputs = place.flatMap((k, j) => (j >= inputs && j < last && k >= 0 && k < b.header.length - 1 ? [j] : []));
  if (outputs.length === 0) {
    return refuse(`${name} has none of the same outputs`);
  }
  // T3542: as the program writes them: "NaN" where a number is no number, nothing where there is none.
  const minus = (x, y) => (x === "" || y === "" ? "" : decimal(valueOf(x) - valueOf(y)));
  const rows = table.rows.map((r, i) => {
    const s = b.rows[i].cells;
    const theirs = s[b.header.length - 1];
    const error = r.cells[last] !== "" ? r.cells[last] : theirs !== "" ? `${name}: ${theirs}` : "";
    const cells = outputs.map((j) => minus(r.cells[j], s[place[j]]));
    return { row: r.row, cells: [...r.cells.slice(0, inputs), ...cells, error] };
  });
  const header = [...table.header.slice(0, inputs), ...outputs.map((j) => table.header[j]), "error"];
  const kept = (cells, at, of) => [...cells, ...at.map((j) => of[j]), of[of.length - 1]];
  const inputsOf = (r) => r.cells.slice(0, inputs);
  const own = table.rows.map((r) => ({ row: r.row, cells: kept(inputsOf(r), outputs, r.cells) }));
  const places = outputs.map((j) => place[j]);
  const theirs = table.rows.map((r, i) => ({ row: r.row, cells: kept(inputsOf(r), places, b.rows[i].cells) }));
  return { name, header, rows, own: { header, rows: own }, theirs: { header, rows: theirs } };
}

/**
 * T3160: for each output of a compared table (comparedTable's, perhaps
 * filtered; its first `inputs` columns are none) the row with the greatest difference, the first of equal ones, as
 * `volar compare` gives it: `{name, largest}` with `{row, first, second,
 * change}`, or `largest` null where no row has a number in both sweeps.
 */
export function largestChanges({ header, rows, own, theirs }, inputs) {
  const last = header.length - 1;
  return header.slice(inputs, last).map((name, i) => {
    let largest = null;
    rows.forEach((r, k) => {
      // A row that failed in either sweep has no change.
      if (r.cells[last] !== "") {
        return;
      }
      const [first, second] = [own, theirs].map((t) => valueOf(t.rows[k].cells[inputs + i]));
      const change = first - second;
      if (Number.isFinite(change) && (largest === null || Math.abs(change) > Math.abs(largest.change))) {
        largest = { row: r.row, first, second, change };
      }
    });
    return { name, largest };
  });
}

/**
 * The columns the plot offers: `across`, the parameters and derived values
 * with two values or more, and `up`, the outputs with a number in some row.
 */
export function plotColumns(table, columns) {
  const values = (k) => new Set(table.rows.map((r) => valueOf(r.cells[k])).filter(Number.isFinite));
  const range = (from, to) => Array.from({ length: to - from }, (_, k) => from + k);
  return {
    across: range(0, columns.inputs).filter((k) => values(k).size > 1),
    up: range(columns.inputs, table.header.length - 1).filter((k) => values(k).size > 0),
  };
}

/**
 * T3683: where the least stall margin of `points` ([x, y, row], x going up)
 * drops: for each point the corner [x, y] of the line from it to the next, or
 * null. The first strip stalls there, so the line through the last two points
 * before goes on to 0 (to the next point's x where that comes first), and
 * drops there, as `volar sweep --first` has it (volar-aero's between_rows).
 */
export function stallCorners(points) {
  return points.map((a, k) => {
    const b = points[k + 1];
    if (b === undefined || a[1] < 0 === b[1] < 0) {
      return null;
    }
    const [near, far, past] = b[1] < 0 ? [a, points[k - 1], b] : [b, points[k + 2], a];
    if (far === undefined || !(far[1] > near[1])) {
      return null;
    }
    const x = near[0] + (near[1] / (far[1] - near[1])) * (near[0] - far[0]);
    return Math.abs(x - near[0]) <= Math.abs(past[0] - near[0])
      ? [x, 0]
      : [past[0], near[1] * (1 - (past[0] - near[0]) / (x - near[0]))];
  });
}

/**
 * T3691: the corners of the line of `points`, each the difference of the point
 * of the same row of `own` and of `theirs` (lines of {@link plotLines}): for
 * each point the corners [x, y] on the way to the next, where either line drops,
 * with the difference of the two lines there. None between two rows that aren't
 * next to each other in both.
 */
export function minusCorners(points, own, theirs) {
  return points.map((p, k) => {
    const next = points[k + 1];
    const pieces = [own, theirs].map((line) => {
      const i = line.points.findIndex((q) => q[2] === p[2]);
      const [a, b] = [line.points[i], line.points[i + 1]];
      return a !== undefined && b?.[2] === next?.[2] ? [a, ...(line.corners?.[i] ?? []), b] : null;
    });
    if (next === undefined || pieces.includes(null)) {
      return [];
    }
    /** The value at `x`, before the drop where the line falls there. */
    const at = (piece, x) => {
      const j = piece.findIndex((q, i) => i > 0 && x <= q[0]);
      const [a, b] = [piece[j - 1], piece[j]];
      return x === b[0] ? b[1] : a[1] + ((x - a[0]) / (b[0] - a[0])) * (b[1] - a[1]);
    };
    const xs = [...new Set(pieces.flatMap((piece) => piece.slice(1, -1).map((q) => q[0])))].sort((a, b) => a - b);
    return xs.map((x) => [x, at(pieces[0], x) - at(pieces[1], x)]);
  });
}

/**
 * The plot's lines of column `y` against column `x`, each `{label, points,
 * joined}` with points `[x, y, row]` in x order: one line for each set of the
 * other parameters' values, in the file's order, named after the ones that
 * change ("Mach 0.3"). When no two rows share such a set (every parameter
 * moves with each point) all rows are one line, joined only when x goes up
 * or down all the way (else it is a cloud of points). Rows without both
 * values are left out. T3683: a line of the least stall margin that drops has
 * `corners`, for each point those on the way to the next (stallCorners), and
 * T3691: so has the difference of two sweeps' margins (minusCorners).
 */
export function plotLines(table, columns, x, y) {
  const all = table.rows
    .map((r) => ({ r, point: [valueOf(r.cells[x]), valueOf(r.cells[y]), r.row] }))
    .filter(({ point }) => Number.isFinite(point[0]) && Number.isFinite(point[1]));
  const varies = (k) => new Set(table.rows.map((r) => r.cells[k])).size > 1;
  const others = Array.from({ length: columns.parameters }, (_, k) => k).filter((k) => k !== x && varies(k));
  const groups = new Map();
  for (const { r, point } of all) {
    const label = others.map((k) => `${table.header[k]} ${cellText(r.cells[k])}`).join(", ");
    const key = others.map((k) => r.cells[k]).join(",");
    if (!groups.has(key)) {
      groups.set(key, { label, points: [], joined: true });
    }
    groups.get(key).points.push(point);
  }
  const byX = (points) => [...points].sort((a, b) => a[0] - b[0]);
  const margin = table.header[y] === "stall_margin";
  // A difference (comparedTable's) drops where either sweep's margin does.
  const both =
    margin && table.own !== undefined ? [table.own, table.theirs].map((t) => plotLines(t, columns, x, y)) : null;
  const cornersOf = (l) => {
    if (both === null) {
      return stallCorners(l.points).map((c) => (c === null ? [] : [c]));
    }
    const [own, theirs] = both.map((lines) => lines.find((other) => other.label === l.label));
    return minusCorners(l.points, own, theirs);
  };
  const cornered = (l) => {
    const corners = l.joined && margin ? cornersOf(l) : [];
    return corners.some((c) => c.length > 0) ? { ...l, corners } : l;
  };
  if (groups.size > 1 && [...groups.values()].every((g) => g.points.length === 1)) {
    const points = all.map(({ point }) => point);
    const steps = points.slice(1).map((p, k) => Math.sign(p[0] - points[k][0]));
    return [cornered({ label: "", points: byX(points), joined: steps.every((s) => s !== 0 && s === steps[0]) })];
  }
  return [...groups.values()].map((g) => cornered({ ...g, points: byX(g.points) }));
}

/**
 * T4016: whether `lo` and `hi` are one value but for round-off. Steps between
 * them would be finer than the numbers themselves: counting along in such steps
 * never ends.
 */
const sameValue = (lo, hi) => !(hi - lo > 1e-12 * Math.max(Math.abs(lo), Math.abs(hi)));

/** Round values (1, 2 or 5 times a power of ten apart) inside [`from`, `to`], five or so. */
export function ticks(from, to) {
  if (sameValue(from, to)) {
    return [from];
  }
  const rough = (to - from) / 5;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 5, 10].map((m) => m * power).find((s) => s >= rough * (1 - 1e-9));
  const out = [];
  for (let k = Math.ceil(from / step - 1e-9); k * step <= to + step * 1e-9; k++) {
    out.push(Number((k * step).toPrecision(12)));
  }
  return out;
}

/** The least and greatest of `values`, a little apart when they are equal (T4016: but for round-off). */
function ends(values) {
  const lo = values.reduce((a, b) => Math.min(a, b), Infinity);
  const hi = values.reduce((a, b) => Math.max(a, b), -Infinity);
  const half = Math.abs(lo) * 0.05 || 1;
  return sameValue(lo, hi) ? [lo - half, hi + half] : [lo, hi];
}

const escape = (s) =>
  String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/**
 * T3027: what a `volar/sweepFirst` answer marks on the plot of `yName`
 * against `xName` with `lines`: the `value` asked for and `dots` `{x, y,
 * line, row, text}`, where each line first reaches it (between two rows, or
 * the point of the row that is past it already); null for an answer about
 * another output or parameter, or none.
 */
export function reachMarks(reply, lines, xName, yName) {
  const first = reply?.first ?? null;
  if (first === null || first.column !== yName || first.per === xName) {
    return null;
  }
  const dots = first.rows.flatMap(({ row, between }) => {
    const line = lines.slice(0, MAX_LINES).findIndex((l) => l.points.some((p) => p[2] === row));
    if (line < 0 || between.at === null || between.parameter !== xName) {
      return [];
    }
    const own = lines[line].points.find((p) => p[2] === row);
    const [x, y] = between.before === null ? own : [between.at, first.value];
    const name = lines[line].label === "" ? "" : `${lines[line].label}: `;
    return [{ x, y, line, row, text: `${name}${yName} reaches ${first.value} at ${xName} = ${cellText(String(x))}` }];
  });
  return first.rows.length > 0 && dots.length === 0 ? null : { value: first.value, dots };
}

/**
 * T3163: what a `volar/sweepBest` answer marks on the same plot: the points
 * of its rows as `dots` like reachMarks', with `best`; none for an answer
 * about another output, or none, and for a row that is not drawn. T3303:
 * and where the parabola through a row and the two beside it turns, with
 * `between`, against the parameter that varies.
 */
export function bestMarks(reply, lines, xName, yName) {
  const found = reply?.best ?? null;
  if (found === null || found.column !== yName) {
    return [];
  }
  return found.rows.flatMap(({ row, between }) => {
    const line = lines.slice(0, MAX_LINES).findIndex((l) => l.points.some((p) => p[2] === row));
    if (line < 0) {
      return [];
    }
    const [x, y] = lines[line].points.find((p) => p[2] === row);
    const name = lines[line].label === "" ? "" : `${lines[line].label}: `;
    const end = `${yName} is ${found.greatest ? "greatest" : "least"}`;
    const place = `${cellText(String(y))} at ${xName} = ${cellText(String(x))}`;
    const top = turnOf(row, between);
    const turn = top === null ? "" : `${cellText(String(top.value))} at ${xName} = ${cellText(String(top.at))}`;
    return [
      { x, y, line, row, text: `${name}${end}, ${place}`, best: true },
      ...(top === null || top.parameter !== xName
        ? []
        : [
            {
              x: top.at,
              y: top.value,
              line,
              row,
              text: `${name}${end} between the rows, ${turn}, on the parabola through rows ${top.rows.join(", ")}`,
              best: true,
              between: true,
            },
          ]),
    ];
  });
}

/** T3163: the marks of both questions (reachMarks, bestMarks) for plotSvg; null for none. */
export function allMarks(reached, best) {
  return reached === null && best.length === 0
    ? null
    : { value: reached?.value ?? null, dots: [...(reached?.dots ?? []), ...best] };
}

/**
 * The plot of `lines` (the first MAX_LINES of them) as SVG markup: a frame,
 * round values on both axes, a path and a dot for each point with its values
 * and row on hover, and T3027, T3163 `marks` (allMarks); "" when there is no point.
 * T3536: `theirs` `{name, lines}` are another CSV's lines, dashed with hollow
 * dots, each in the colour of the line of the same label.
 */
export function plotSvg(lines, xName, yName, size = PLOT, marks = null, theirs = null) {
  const drawn = lines.slice(0, MAX_LINES);
  const others = (theirs?.lines ?? [])
    .map((l) => ({ ...l, line: lines.findIndex((own) => own.label === l.label) }))
    .filter((l) => l.line < MAX_LINES);
  const points = [...drawn, ...others].flatMap((l) => l.points);
  if (points.length === 0) {
    return "";
  }
  const [x0, x1] = ends(points.map((p) => p[0]));
  // T3303: a parabola turns past its rows' own values.
  const turns = (marks?.dots ?? []).filter((d) => d.between === true);
  const [y0, y1] = ends([...points.map((p) => p[1]), ...turns.map((d) => d.y)]);
  const right = size.width - size.right;
  const bottom = size.height - size.bottom;
  const py = (y) => Number((bottom - ((y - y0) / (y1 - y0)) * (bottom - size.top)).toFixed(2));
  const title = escape(`${yName} against ${xName}`);
  // T3449: labels too close together are left out.
  const labels = (values, at, wide) =>
    thinned(
      values.map((v) => ({ v, at: at(v), label: String(v) })),
      wide,
    );
  const rows = labels(ticks(y0, y1), py, () => 12);
  // T3697: a narrow plot takes the room at its left that its longest number needs.
  const left = leftMargin(
    size.left,
    size.width,
    rows.map((t) => t.label),
  );
  const px = (x) => Number((left + ((x - x0) / (x1 - x0)) * (right - left)).toFixed(2));
  // The last label ends inside the picture.
  const inside = (x, label) => Math.min(x, size.width - (TICK_LETTER * label.length) / 2);
  const across = labels(ticks(x0, x1), px, (label) => TICK_LETTER * label.length + 4)
    .map(
      ({ v, label }) =>
        `<line class="grid" x1="${px(v)}" y1="${size.top}" x2="${px(v)}" y2="${bottom}"/>` +
        `<text x="${inside(px(v), label)}" y="${bottom + 14}" text-anchor="middle">${label}</text>`,
    )
    .join("");
  const up = rows
    .map(
      ({ v, label }) =>
        `<line class="grid" x1="${left}" y1="${py(v)}" x2="${right}" y2="${py(v)}"/>` +
        `<text x="${left - 6}" y="${py(v) + 4}" text-anchor="end">${label}</text>`,
    )
    .join("");
  const pathOf = (l) =>
    l.points
      .flatMap((p, i) => [p, ...(l.corners?.[i] ?? [])])
      .map((p, i) => `${i === 0 ? "M" : "L"} ${px(p[0])} ${py(p[1])}`)
      .join(" ");
  const dashed = others
    .map((l) => {
      const name = [theirs.name, l.label].filter((n) => n !== "").join(", ");
      const dots = l.points
        .map((p) => {
          const text = `${name}: ${xName} ${cellText(String(p[0]))}, ${yName} ${cellText(String(p[1]))} (row ${p[2]})`;
          return `<circle cx="${px(p[0])}" cy="${py(p[1])}" r="3"><title>${escape(text)}</title></circle>`;
        })
        .join("");
      const line = l.line < 0 ? "" : ` line-${l.line}`;
      return `<g class="theirs${line}">${l.joined ? `<path stroke-dasharray="6 4" d="${pathOf(l)}"/>` : ""}${dots}</g>`;
    })
    .join("");
  const paths = drawn
    .map((l, k) => {
      const d = pathOf(l);
      const name = l.label === "" ? "" : `${l.label}: `;
      const dots = l.points
        .map((p) => {
          const text = `${name}${xName} ${cellText(String(p[0]))}, ${yName} ${cellText(String(p[1]))} (row ${p[2]})`;
          return `<circle cx="${px(p[0])}" cy="${py(p[1])}" r="3" data-row="${p[2]}"><title>${escape(text)}</title></circle>`;
        })
        .join("");
      return `<g class="line-${k}">${l.joined ? `<path d="${d}"/>` : ""}${dots}</g>`;
    })
    .join("");
  const reached = [
    ...(marks !== null && marks.value !== null && marks.value >= y0 && marks.value <= y1
      ? [`<line class="reach" x1="${left}" y1="${py(marks.value)}" x2="${right}" y2="${py(marks.value)}"/>`]
      : []),
    ...(marks?.dots ?? []).map(
      (d) =>
        `<g class="line-${d.line}"><circle class="reached${d.best ? " best" : ""}${d.between ? " between" : ""}" cx="${px(d.x)}" cy="${py(d.y)}" r="${d.best ? 7 : 5}" data-row="${d.row}">` +
        `<title>${escape(d.text)}${d.between ? "" : ` (row ${d.row})`}</title></circle></g>`,
    ),
  ].join("");
  return (
    `<svg class="plot" width="${size.width}" height="${size.height}" viewBox="0 0 ${size.width} ${size.height}" role="img" aria-label="${title}">` +
    `${across}${up}` +
    `<rect class="frame" x="${left}" y="${size.top}" width="${right - left}" height="${bottom - size.top}"/>` +
    dashed +
    paths +
    reached +
    `<text x="${(left + right) / 2}" y="${size.height - 8}" text-anchor="middle">${escape(xName)}</text>` +
    `<text transform="translate(12 ${(size.top + bottom) / 2}) rotate(-90)" text-anchor="middle">${escape(yName)}</text>` +
    `</svg>`
  );
}

/**
 * The line above the table for a results answer `{csv, text, error}`: the
 * CSV's name and its rows, how many failed and how many are not shown; or
 * why there are no results. T3518: `minus` is the name of the CSV that
 * `table` is compared with.
 */
export function resultsCaption(reply, table, minus = null) {
  if (typeof reply?.text !== "string") {
    return `No results: ${reply?.error ?? "no answer"}`;
  }
  const name = String(reply.csv).split(/[\\/]/).pop();
  if (table.error !== undefined) {
    return `No results: ${name}: ${table.error}`;
  }
  const n = table.rows.length;
  const failed = table.rows.filter((r) => r.cells[r.cells.length - 1] !== "").length;
  const shown = n > MAX_ROWS ? `; the first ${MAX_ROWS} shown` : "";
  const of = minus === null ? name : `${name} minus ${minus}`;
  return `${of}: ${n} row${n === 1 ? "" : "s"}, ${failed} failed${shown}`;
}

/** T2832: the lines' colours in a saved plot, by plot-frame.js's names (sweep.ts's LINE_COLOURS). */
export const FILE_LINES = ["blue", "orange", "green", "purple", "red", "yellow"];

/**
 * T2832: the plot as an SVG file that needs no style sheet: `heading`, the
 * lines' names in their colours, and what plotSvg draws with `notes`
 * (T2888), `marks` and `theirs`, in the theme's `colours` (see pictureFile); "" when there is no point.
 */
export function plotFile(lines, xName, yName, heading, colours = {}, notes = [], marks = null, theirs = null) {
  const svg = plotSvg(lines, xName, yName, PLOT, marks, theirs);
  if (svg === "") {
    return "";
  }
  const names = lines.slice(0, MAX_LINES).map((l) => l.label);
  return pictureFile({
    svg,
    size: PLOT,
    heading,
    texts: [
      ...(names.every((n) => n === "")
        ? []
        : names.map((n, k) => ({ text: `● ${n}`, x: 12, line: k, colour: FILE_LINES[k] }))),
      ...(theirs === null
        ? []
        : [{ text: theirsKey(theirs), x: 12, line: names.every((n) => n === "") ? 0 : names.length }]),
    ],
    styles: (colour) => [
      `.frame { fill: none; stroke: ${colour.border}; }`,
      `.grid { stroke: ${colour.border}; stroke-opacity: 0.5; }`,
      `.reach { stroke: ${colour.text}; stroke-dasharray: 5 4; } .reached { stroke: ${colour.text}; stroke-width: 1.5; }`,
      "g circle.best { fill: none; } g circle.between { stroke-dasharray: 3 2; }",
      ...FILE_LINES.map(
        (c, k) =>
          `.line-${k} path { fill: none; stroke: ${colour[c]}; stroke-width: 1.5; } .line-${k} circle { fill: ${colour[c]}; }`,
      ),
      `.theirs path { fill: none; stroke-width: 1.5; stroke: ${colour.text}; } g.theirs circle { fill: ${colour.background}; stroke: ${colour.text}; }`,
      ...FILE_LINES.map((c, k) => `g.theirs.line-${k} path, g.theirs.line-${k} circle { stroke: ${colour[c]}; }`),
    ],
    colours,
    notes,
  });
}

/** T3536: the key of the dashed lines. */
export const theirsKey = ({ name }) => `○ dashed: ${name}`;

/** Why the plot leaves something out, "" when it does not. */
export function plotNote(columns, lines) {
  if (columns === null) {
    return "No plot: the CSV's columns are not this sweep file's. Run the sweep again.";
  }
  if (lines === null) {
    return "No plot: no parameter has two values with a result.";
  }
  const more = lines.length - MAX_LINES;
  return more > 0 ? `${more} more line${more === 1 ? " is" : "s are"} not drawn.` : "";
}
