// The results panel's saved webview state (T131): what the webview keeps
// with `setState` so VS Code can restore the tables after a reload, and
// the check that a restored state has the shape the panel draws. Pure,
// tested in src/unit-test/settings.test.ts.

export const STATE_SCHEMA = 1;

/**
 * The state to save for drawn results `r` (T1643: and the filter box's
 * text, when not blank; T1668: and the recent filters, when there are any;
 * T1683: and the folded tables opened, by title, when there are any;
 * T1685: and the title of the table at the top of the view, if any;
 * T1702: and the Delta Cp chart, `{table, lines}`, when one is shown;
 * T1706: and the difference mode, when it is "relative"; T1707: and the
 * pinned filters, when there are any; T1709: and their labels, [filter,
 * label] pairs; T2974: and that a comparison shows only the rows that
 * differ, when it does).
 */
export function stateOf(
  r,
  filter = "",
  recent = [],
  opened = [],
  top = null,
  chart = null,
  differences = "absolute",
  pinned = [],
  sorts = [],
  labels = [],
  onlyChanged = false,
) {
  return {
    schema: STATE_SCHEMA,
    results: r,
    ...(filter !== "" ? { filter } : {}),
    ...(recent.length > 0 ? { recent } : {}),
    ...(opened.length > 0 ? { opened } : {}),
    ...(typeof top === "string" ? { top } : {}),
    ...(chart !== null ? { chart } : {}),
    ...(differences === "relative" ? { differences } : {}),
    ...(pinned.length > 0 ? { pinned } : {}),
    ...(sorts.length > 0 ? { sorts } : {}),
    ...(labels.length > 0 ? { labels } : {}),
    ...(onlyChanged ? { onlyChanged } : {}),
  };
}

/** T2974: whether a comparison shows only the rows that differ in a restored `state`. */
export function restoredOnlyChanged(state) {
  return state?.schema === STATE_SCHEMA && state.onlyChanged === true;
}

/**
 * T1728: the sorted tables in a restored `state`, [{table, column,
 * descending}] by table title and column heading; entries of another shape
 * are dropped, and a table's first entry wins.
 */
export function restoredSorts(state) {
  const s = state?.schema === STATE_SCHEMA ? state.sorts : undefined;
  if (!Array.isArray(s)) {
    return [];
  }
  const seen = new Set();
  return s
    .filter(
      (x) =>
        typeof x?.table === "string" &&
        typeof x.column === "string" &&
        typeof x.descending === "boolean" &&
        !seen.has(x.table) &&
        seen.add(x.table),
    )
    .map((x) => ({ table: x.table, column: x.column, descending: x.descending }));
}

/**
 * T1706: the difference mode in a restored `state`: "relative" (percent)
 * when it says so, else "absolute".
 */
export function restoredDifferences(state) {
  return state?.schema === STATE_SCHEMA && state.differences === "relative" ? "relative" : "absolute";
}

/**
 * T1702: the Delta Cp chart in a restored `state`, `{table, lines}` (the
 * table's title and the charted strips, `{label, points}` with finite
 * [x/c, Delta Cp] pairs, at most 4, the last kept); lines that aren't such
 * are dropped; null when none is left or there is no table title.
 */
export function restoredChart(state) {
  const c = state?.schema === STATE_SCHEMA ? state.chart : undefined;
  if (typeof c?.table !== "string" || !Array.isArray(c.lines)) {
    return null;
  }
  const pair = (p) => Array.isArray(p) && p.length === 2 && Number.isFinite(p[0]) && Number.isFinite(p[1]);
  const lines = c.lines
    .filter((l) => typeof l?.label === "string" && Array.isArray(l.points) && l.points.every(pair))
    .slice(-4)
    .map((l) => ({
      label: l.label,
      points: l.points,
      // T1704: the row the line came from, when it says.
      ...(typeof l.table === "string" && Number.isInteger(l.row) && l.row >= 0 ? { table: l.table, row: l.row } : {}),
      // T2671: a shear curve's axes, and the table with its dots' numbers.
      ...(typeof l.axes?.x === "string" && typeof l.axes.y === "string" ? { axes: { x: l.axes.x, y: l.axes.y } } : {}),
      ...(typeof l.stations?.table === "string" && Number.isInteger(l.stations.column) && l.stations.column > 0
        ? { stations: { table: l.stations.table, column: l.stations.column } }
        : {}),
      // T3254: the row of each of a downwash curve's dots.
      ...(Array.isArray(l.dots) &&
      l.dots.length === l.points.length &&
      l.dots.every((d) => typeof d?.table === "string" && Number.isInteger(d.row) && d.row >= 0)
        ? { dots: l.dots.map(({ table, row }) => ({ table, row })) }
        : {}),
      // T3891: the dot that its second half starts with, across a gap.
      ...(Number.isInteger(l.gap) && l.gap > 0 && l.gap < l.points.length ? { gap: l.gap } : {}),
      // T2906: the compared run's curve behind it.
      ...(typeof l.was?.name === "string" && Array.isArray(l.was.points) && l.was.points.every(pair)
        ? { was: { name: l.was.name, points: l.was.points } }
        : {}),
      // T3650: the pressures of the strip's two sides.
      ...([l.sides?.upper, l.sides?.lower].every((s) => Array.isArray(s) && s.length > 0 && s.every(pair))
        ? { sides: { upper: l.sides.upper, lower: l.sides.lower } }
        : {}),
    }));
  // T1708: the Delta Cp axis drawn negative up. T3650: the pressures of both sides on show.
  const kept = { ...(c.flip === true ? { flip: true } : {}), ...(c.both === true ? { both: true } : {}) };
  return lines.length === 0 ? null : { table: c.table, lines, ...kept };
}

/** T1685: the title of the table at the top of the view in a restored `state`, or null. */
export function restoredTop(state) {
  return state?.schema === STATE_SCHEMA && typeof state.top === "string" ? state.top : null;
}

/** T1683: the opened folded tables' titles in a restored `state` ([] when none or not strings). */
export function restoredOpened(state) {
  const o = state?.schema === STATE_SCHEMA ? state.opened : undefined;
  return Array.isArray(o) && o.every((x) => typeof x === "string") ? o : [];
}

/** T1668: how many filters Up and Down in the filter box recall. */
export const MAX_RECENT = 10;

/**
 * T1668: the recent filters after `filter` is used: it comes first (its
 * text trimmed; blank changes nothing), an earlier copy goes, and only
 * the last MAX_RECENT stay.
 */
export function rememberedFilters(recent, filter, pinned = []) {
  const f = String(filter).trim();
  if (f === "") {
    return recent;
  }
  return limitedFilters([f, ...recent.filter((x) => x !== f)], pinned);
}

/**
 * T1707: the recent filters `recent` (newest first) with only MAX_RECENT
 * of those not pinned kept; pinned ones stay, wherever they are.
 */
export function limitedFilters(recent, pinned = []) {
  let unpinned = 0;
  return recent.filter((x) => pinned.includes(x) || ++unpinned <= MAX_RECENT);
}

/** T1707: how many filters can be pinned. */
export const MAX_PINNED = 10;

/**
 * T1707: the pinned filters after pinning `filter` (its text trimmed; it
 * goes last; blank, already pinned or past MAX_PINNED changes nothing).
 */
export function pinnedFilters(pinned, filter) {
  const f = String(filter).trim();
  return f === "" || pinned.includes(f) || pinned.length >= MAX_PINNED ? pinned : [...pinned, f];
}

/** T1707: the pinned filters in a restored `state` ([] when none or not filters). */
export function restoredPinned(state) {
  const p = state?.schema === STATE_SCHEMA ? state.pinned : undefined;
  return Array.isArray(p) && p.every((x) => typeof x === "string" && x.trim() !== "")
    ? [...new Set(p)].slice(0, MAX_PINNED)
    : [];
}

/** T1709: how long a pinned filter's label can be. */
export const MAX_LABEL = 40;

/**
 * T1709: the pinned filters' labels ([filter, label] pairs, for those that
 * have one) after `filter` is given `label`: trimmed and at most MAX_LABEL
 * characters; a blank one, or the filter's own text, takes the label off.
 */
export function labelledPins(labels, filter, label) {
  const l = [...String(label).trim()].slice(0, MAX_LABEL).join("").trim();
  const kept = labels.filter(([f]) => f !== filter);
  return l === "" || l === filter ? kept : [...kept, [filter, l]];
}

/** T1709: the pinned filters' labels in a restored `state` (those of its pins; others are dropped). */
export function restoredLabels(state) {
  const l = state?.schema === STATE_SCHEMA ? state.labels : undefined;
  const pins = restoredPinned(state);
  return (Array.isArray(l) ? l : [])
    .filter((x) => Array.isArray(x) && pins.includes(x[0]) && typeof x[1] === "string")
    .reduce((all, [f, label]) => labelledPins(all, f, label), []);
}

/**
 * T1668: the recent filters in a restored `state` ([] when it has none or
 * they aren't strings; T1707: MAX_RECENT unpinned ones, and the pinned).
 */
export function restoredRecent(state) {
  const r = state?.schema === STATE_SCHEMA ? state.recent : undefined;
  return Array.isArray(r) && r.every((x) => typeof x === "string" && x.trim() !== "")
    ? limitedFilters(r, restoredPinned(state))
    : [];
}

/**
 * T1668: Up (step 1) or Down (step -1) in the filter box from recalled
 * filter `at` (-1: none, the text typed): the next one at and its text,
 * Down past the newest giving back `typed`; null when there is nothing
 * further that way. The first Up skips the newest when it is the text
 * typed (just used).
 */
export function recalled(recent, at, step, typed) {
  const same = at === -1 && step === 1 && recent[0] === String(typed).trim();
  const next = at + step + (same ? 1 : 0);
  if (next >= recent.length || next < -1) {
    return null;
  }
  return { at: next, filter: next === -1 ? typed : recent[next] };
}

/** T1643: the filter box's text in a restored `state` ("" when it has none). */
export function restoredFilter(state) {
  return state?.schema === STATE_SCHEMA && typeof state.filter === "string" ? state.filter : "";
}

const strings = (a) => Array.isArray(a) && a.every((x) => typeof x === "string");

/** The results in a restored `state`, or null when it isn't one this panel saved. */
export function restoredResults(state) {
  const r = state?.schema === STATE_SCHEMA ? state.results : undefined;
  if (
    r === null ||
    typeof r !== "object" ||
    typeof r.heading !== "string" ||
    typeof r.stale !== "boolean" ||
    !(r.error === null || typeof r.error === "string") ||
    !Array.isArray(r.tables) ||
    !r.tables.every(
      (t) => typeof t?.title === "string" && strings(t.columns) && Array.isArray(t.rows) && t.rows.every(strings),
    )
  ) {
    return null;
  }
  return r;
}

/**
 * T2919: the run behind a restored `state`'s tables, {uri, case, options,
 * with, withFile} (`with` the run case it is compared with, left out without
 * one; T2901: `withFile` its file, left out for the run's own), as
 * the extension posted it; null when the state names none (an older one, the
 * All cases table) or its results are not drawn.
 */
export function restoredRun(state) {
  const run = restoredResults(state)?.run;
  const natural = (n) => Number.isInteger(n) && n >= 1;
  if (typeof run?.uri !== "string" || !natural(run.case) || typeof run.options !== "object" || run.options === null) {
    return null;
  }
  const file = typeof run.withFile === "string" ? { withFile: run.withFile } : null;
  const other = natural(run.with) && (file !== null || run.with !== run.case) ? { with: run.with, ...file } : {};
  return { uri: run.uri, case: run.case, options: run.options, ...other };
}

/**
 * T2924: the All cases table of a restored `state`, {uri, cases}: its file
 * and the run cases of its rows in their order; null when the state shows
 * another table or none.
 */
export function restoredAllCases(state) {
  const r = restoredResults(state);
  const rows = r?.tables.find((t) => t.title === "All cases")?.rows ?? [];
  const cases = rows.map((row) => Number(row[0]));
  return typeof r?.allCasesOf === "string" && cases.length > 0 && cases.every((n) => Number.isInteger(n) && n >= 1)
    ? { uri: r.allCasesOf, cases }
    : null;
}

/** T1682: the Recent dropdown's "Clear recent" item's value (no filter can be it). */
export const CLEAR_RECENT = "\u0000clear";

/** T1707: the Recent dropdown's "Pin" and "Unpin" items' values (no filter can be them). */
export const PIN_FILTER = "\u0000pin";
export const UNPIN_FILTER = "\u0000unpin";
/** T1709: the Recent dropdown's "Rename pin" item's value. */
export const RENAME_PIN = "\u0000rename";

/**
 * T1682: the Recent dropdown's items for the recent filters `recent`
 * (newest first): a "Recent" heading, each filter, then "Clear recent";
 * only the heading when there are none. T1707: the `pinned` filters come
 * first (group "pinned"), the other recent ones after them (group
 * "recent"); with filter `current` in the box, a "Pin" item (or "Unpin"
 * when it is pinned) comes before "Clear recent", which clears only the
 * filters not pinned. T1709: a pinned filter with a label in `labels` shows
 * that, its text as the item's `title`, and "Rename pin" comes with "Unpin".
 */
export function recentOptions(recent, pinned = [], current = "", labels = []) {
  const ok = (f) => typeof f === "string" && f !== "";
  const pins = (Array.isArray(pinned) ? pinned : []).filter(ok);
  const items = (Array.isArray(recent) ? recent : []).filter((f) => ok(f) && !pins.includes(f));
  const c = String(current).trim();
  const pin =
    c === ""
      ? []
      : pins.includes(c)
        ? [
            { value: UNPIN_FILTER, label: `Unpin "${c}"` },
            { value: RENAME_PIN, label: `Rename pin "${c}"...` },
          ]
        : pins.length < MAX_PINNED
          ? [{ value: PIN_FILTER, label: `Pin "${c}"` }]
          : [];
  return [
    { value: "", label: "Recent" },
    ...pins.map((f) => {
      const label = labels.find(([x]) => x === f)?.[1];
      return { value: f, label: label ?? f, group: "pinned", ...(label === undefined ? {} : { title: f }) };
    }),
    ...items.map((f) => ({ value: f, label: f, group: "recent" })),
    ...pin,
    ...(items.length > 0 ? [{ value: CLEAR_RECENT, label: "Clear recent" }] : []),
  ];
}

/**
 * T1996: the lines a table's folded notes list shows under its caption:
 * one "first cell: note" per noted row, a repeated line once (a conjugate
 * pair), as the copies list them after `notesHeading` (T1995); [] without
 * a heading or notes.
 */
export function notedLines(t) {
  if (typeof t?.notesHeading !== "string" || !Array.isArray(t.notes)) {
    return [];
  }
  const lines = t.notes.flatMap((n, i) => (typeof n === "string" && n !== "" ? [`${t.rows[i]?.[0]}: ${n}`] : []));
  return [...new Set(lines)];
}
