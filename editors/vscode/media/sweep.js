// The sweep editor's webview (T1616): draws the form of media/sweep-form.js
// in VS Code's theme colours and sends each edit to the extension as a
// `volar/sweepEdit` change (src/panels/sweep.ts applies it to the file).

import { DERIVED_HINT, LEVEL_CHOICES, addParameter, expressionCompletions, inputAttributes, nextRefusedNotes, refusedBanner, bestLines, captionLinks, changeOf, casesOf, fieldsOf, openTarget, readsLine, titleOf, keepPreview, listCompletions, meshLine, namesFor, newerThanCsv, offeredFor, oldSensitivities, pointsText, previewMarkdown, previewOf, onePercentParameter, previewText, reachChoices, reachLines, rowMessage, rowTitle, runState, sensitivityPaths, sensitivityQuestion, shortNumber, strongestOutputs, strongestRows, strongestTable, summaryCells, summaryCsv, summaryOf, summaryState, sweepKey } from "./sweep-form.js";
import { MAX_LINES, MAX_ROWS, allMarks, bestMarks, cellText, comparedTable, differencesCsv, filteredResults, inputColumns, largestChanges, nextSort, plotColumns, plotFile, plotLines, plotNote, plotSize, plotSvg, reachMarks, readResults, resultRanges, resultsCaption, sortedRows, theirsKey } from "./sweep-results.js";
import { Notes } from "./plot-notes.js";
import { copyPicture, COPY_TITLE, moreSides, pngOf, shadeHidden, shownPicture, sizedAgain, themeColours } from "./plot-page.js";

const vscode = acquireVsCodeApi();
let answer = null;
let trusted = false;
let name = "";
// T1749: the last preview and the sweep it was taken of.
let preview = null;

const root = document.getElementById("form");
const banner = document.getElementById("banner");

function el(tag, attrs = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") {
      e.className = v;
    } else if (k.startsWith("on")) {
      e.addEventListener(k.slice(2), v);
    } else {
      e.setAttribute(k, v);
    }
  }
  for (const c of children) {
    e.append(c);
  }
  return e;
}

function showError(message) {
  banner.textContent = message ?? "";
  banner.hidden = !message;
}

// T1959: the field whose change was sent last, for the server's refusal.
let lastSent = null;
// T1961: each field's refused note, cleared when the field is edited again.
let refused = {};

function showRefused(id) {
  const r = id === null ? null : document.getElementById(id)?.closest(".row");
  if (!r) {
    return;
  }
  r.querySelector(".note.refused")?.remove();
  const own = r.querySelector(".note:not(.refused)");
  if (typeof refused[id] === "string") {
    r.append(el("div", { class: "note refused", role: "status" }, refused[id]));
  }
  // T1965: the field's own note gives way to the refusal.
  if (own !== null) {
    own.hidden = typeof refused[id] === "string";
  }
}

function send(id, text) {
  lastSent = id;
  const r = changeOf(answer, id, text);
  if (r.error !== undefined) {
    showError(r.error);
    return;
  }
  showError(null);
  vscode.postMessage({ type: "change", change: r.change });
}

function input(f) {
  if (f.kind === "choice") {
    const s = el("select", { id: f.id, onchange: (e) => send(f.id, e.target.value) });
    for (const c of f.choices) {
      const o = el("option", { value: c }, c === "" ? "default" : c);
      if (c === f.value) {
        o.selected = true;
      }
      s.append(o);
    }
    return s;
  }
  if (f.kind === "bool") {
    const s = el("select", { id: f.id, onchange: (e) => send(f.id, e.target.value) });
    for (const [v, label] of [["", "default"], ["true", "yes"], ["false", "no"]]) {
      const o = el("option", { value: v }, label);
      if (v === f.value) {
        o.selected = true;
      }
      s.append(o);
    }
    return s;
  }
  const i = el("input", { id: f.id, type: "text", spellcheck: "false" });
  // T1758: the run case suggests the run file's cases with their titles.
  if (f.id === "sweep.case" && casesOf(answer).length > 0) {
    const list = el("datalist", { id: "sweep.case.names" },
      ...casesOf(answer).map((c) => el("option", { value: String(c.number), label: `${c.number}: ${c.title}` })));
    i.setAttribute("list", list.id);
    queueMicrotask(() => i.after(list));
  }
  // T1753: the columns and sensitivities fields suggest names as you type.
  const names = offeredFor(answer, f.id);
  if (names.length > 0) {
    const list = el("datalist", { id: `${f.id}.names` });
    const fill = () => list.replaceChildren(...listCompletions(i.value, names).map((v) => el("option", { value: v })));
    i.setAttribute("list", list.id);
    i.addEventListener("input", fill);
    queueMicrotask(() => {
      i.after(list);
      fill();
    });
  }
  // T1958: a derived expression suggests the sweep's parameter names.
  if (/^derived\.\d+\.expr$/.test(f.id)) {
    const params = (answer?.sweep?.parameters ?? []).map((p) => p.path);
    const list = el("datalist", { id: `${f.id}.names` });
    const fill = () => list.replaceChildren(...expressionCompletions(i.value, params).map((v) => el("option", { value: v })));
    i.setAttribute("list", list.id);
    i.addEventListener("input", fill);
    queueMicrotask(() => {
      i.after(list);
      fill();
    });
  }
  // T1918: the Levels for field suggests every category and class.
  if (f.id === "output.hq") {
    const list = el("datalist", { id: "output.hq.names" }, ...LEVEL_CHOICES.map((v) => el("option", { value: v })));
    i.setAttribute("list", list.id);
    queueMicrotask(() => i.after(list));
  }
  // T1751: a parameter's path suggests the names it may take.
  if (/^parameter\.\d+\.path$/.test(f.id)) {
    i.setAttribute("list", "volar-paths");
  }
  i.value = f.value;
  // T1759: an empty mass or run key shows the companion file it means.
  if (typeof f.placeholder === "string") {
    i.placeholder = f.placeholder;
  }
  i.addEventListener("change", () => send(f.id, i.value));
  // T1961: editing the field again clears its refused note.
  i.addEventListener("input", () => {
    if (refused[f.id] !== undefined) {
      refused = nextRefusedNotes(refused, { type: "input", id: f.id });
      showRefused(f.id);
    }
  });
  return i;
}

// T1741: the model, mass, run and (T2994) polars fields pick their file with "..."
// (T1742: the CSV field picks where to write it).
const PICKED = {
  "sweep.model": "model",
  "sweep.mass": "mass",
  "sweep.run": "run",
  "sweep.polars": "polars",
  "output.csv": "csv",
};

function control(f) {
  const key = PICKED[f.id];
  if (key === undefined) {
    return input(f);
  }
  const pick = el("button", {
    class: "pick-file",
    title: `Pick the ${key} file`,
    "aria-label": `Pick the ${key} file`,
    onclick: () => vscode.postMessage({ type: "pick-file", key }),
  }, "...");
  const children = [input(f), pick];
  if (key !== "csv") {
    // T1744: open the named file beside the form.
    // T1760: an empty mass or run key opens the companion volar sweep reads.
    const open = el("button", {
      class: "open-file",
      title: `Open the ${key} file`,
      "aria-label": `Open the ${key} file`,
      onclick: () => {
        const name = openTarget(answer, key, document.getElementById(f.id).value);
        if (name !== null) {
          vscode.postMessage({ type: "open-file", key, name });
        }
      },
    }, "Open");
    open.disabled = openTarget(answer, key, f.value) === null;
    children.push(open);
  }
  return el("span", { class: "pick" }, ...children);
}

function row(f) {
  const r = el("div", { class: "row" }, el("label", { for: f.id }, f.caption ?? f.label), control(f));
  // T1972: a short caption shows; the numbered label is the input's name.
  // T1982: the hint is also its tooltip.
  const i = r.querySelector(`[id="${f.id}"]`);
  for (const [k, v] of Object.entries(inputAttributes(f))) {
    i?.setAttribute(k, v);
  }
  // T2834: what the sweep does with the field, which is nothing to fix.
  if (typeof f.info === "string") {
    r.append(el("div", { class: "info", role: "status" }, f.info));
  }
  // T1740: why volar sweep would stop at this file.
  if (typeof f.note === "string") {
    r.append(el("div", { class: "note", role: "status" }, f.note));
  } else if (typeof f.hint === "string" && typeof f.info !== "string") {
    // T1743: a name that leaves the sweep file's folder.
    r.append(el("div", { class: "hint" }, f.hint));
  }
  // T2771, T3091: with the change that does what the words say.
  if (f.fill !== undefined) {
    const press = () => vscode.postMessage({ type: "change", change: f.fill.change });
    r.lastChild.append(" ", el("button", { class: "fill", onclick: press }, f.fill.label));
  }
  return r;
}

/** T1617, T2928: `table` in a box of its own scroll, so that a wide one leaves the page where it is. */
function wide(table) {
  const box = el("div", { class: "sideways" }, table);
  shadeHidden(box);
  return box;
}

/** T2928, for the tests: how far the page itself goes to the right. */
function beyond() {
  const page = document.scrollingElement;
  return page.scrollWidth - page.clientWidth;
}

/**
 * T2929, for the tests: with the wide table in `box` at its far right, how
 * far it went and how far its first column is from the box's left edge; and
 * T3699: the sides with hidden columns and whether they have a shade, before
 * that, in the middle and there.
 */
function farRight(box) {
  const scroll = box.querySelector(".sideways");
  if (scroll === null) {
    return [0, 0, []];
  }
  const was = scroll.scrollLeft;
  const shaded = (left) => {
    scroll.scrollLeft = left;
    return `${moreSides(scroll)}: ${getComputedStyle(scroll).boxShadow === "none" ? "no shade" : "shade"}`;
  };
  const shades = [0, scroll.clientWidth / 8, scroll.scrollWidth].map(shaded);
  scroll.scrollLeft = scroll.scrollWidth;
  const first = scroll.querySelector("td").getBoundingClientRect().left - scroll.getBoundingClientRect().left;
  const far = [scroll.scrollLeft, Math.round(first), shades];
  shaded(was);
  return far;
}

/** T3112, for the tests: the line under the model files, or null for none. */
function readsShown() {
  return document.querySelector("#form section:first-of-type > .reads:last-child")?.textContent ?? null;
}

function showPreview(points) {
  const box = document.getElementById("preview");
  if (box === null) {
    return;
  }
  preview = { key: sweepKey(answer), points };
  const p = previewOf(points);
  box.replaceChildren(el("p", {}, p.caption));
  if (p.rows.length > 0) {
    // T1750: the rows as tab-separated text for a spreadsheet.
    box.lastChild.append(" ", el("button", {
      class: "copy-preview",
      title: "Copy the points as tab-separated text",
      onclick: () => vscode.postMessage({ type: "copy-text", text: previewText(p) }),
    }, "Copy"), " ", markdownButton("preview", "the points", () => previewMarkdown("Points", p)));
    const table = el("table", { class: "preview" });
    table.append(el("tr", {}, ...p.header.map((h) => el("th", {}, h))));
    for (const r of p.rows) {
      table.append(el("tr", {}, ...r.map((v) => el("td", {}, v))));
    }
    box.append(wide(table));
  }
  vscode.postMessage({ type: "previewed", rows: p.rows.length, beyond: beyond(), farRight: farRight(box) });
}

// T2643, T3378: the last answer on the sensitivities, kept across redraws, the
// output it is sorted by, the paths asked for as typed, whether at twice the
// vortex counts too (T3408), whether all the rows are listed, whether an
// answer is being worked out, and what the file asked then (T3870), and when the
// files that it reads were written (T3881).
let strongest = { shown: false, column: null, paths: "", doubled: false, all: false, reply: null, busy: false, question: null, files: [] };

// T3881: when the files that the sweep reads, and its CSV, were written.
let times = { files: [], csv: null, name: null };

/** How many of the sensitivities show before "Show all". */
const STRONGEST_ROWS = 10;

/** Tell the extension what the sensitivities show (its tests read it). */
function reportStrongest() {
  if (strongest.reply !== null) {
    const { caption, columns, rows, failed } = strongestRows(strongest.reply, answer, strongest.column);
    const listed = document.querySelectorAll("#strongest tr.dimension").length;
    const mesh = document.querySelector("#strongest .strongest-mesh")?.textContent ?? "";
    const old = document.querySelector("#strongest .strongest-old")?.textContent ?? "";
    vscode.postMessage({ type: "strongest-shown", caption, mesh, old, columns, dimensions: rows, failed, listed });
  }
}

/** T3870, T3881: the note that the numbers on show are of something older; none on a refusal. */
function strongestOld() {
  return strongest.reply?.json ? oldSensitivities(strongest.question, answer, strongest.files, times.files) : "";
}

/** T3881: the line above the summary and the results while a file of the sweep is newer than their CSV. */
function showOlder() {
  const box = document.getElementById("older");
  if (box === null) {
    return;
  }
  const shown = (summary !== null || results !== null) && times.name === answer?.sweep?.csv;
  const text = shown ? newerThanCsv(times) : "";
  box.hidden = text === "";
  box.textContent = text;
  if (text !== olderShown) {
    olderShown = text;
    vscode.postMessage({ type: "older", text });
  }
}
let olderShown = "";

/** The sensitivities: the output to sort by, the paths, and the last answer's rows. */
function showStrongest() {
  const box = document.getElementById("strongest");
  if (box === null || !strongest.shown) {
    return;
  }
  const names = strongestOutputs(answer);
  const pick = el("select", { class: "strongest-column", "aria-label": "Output", onchange: (e) => {
    // T3378: one answer has every output.
    strongest.column = e.target.value;
    showStrongest();
    reportStrongest();
  } });
  for (const n of names) {
    const o = el("option", { value: n }, n);
    o.selected = n === strongest.column;
    pick.append(o);
  }
  strongest.column = pick.value;
  const paths = el("input", {
    class: "strongest-paths",
    type: "text",
    spellcheck: "false",
    "aria-label": "Paths",
    placeholder: "every dimension",
    title: "Model paths, as Wing.section2.chord, separated by commas; all: every number of the model; empty: every dimension",
    list: "strongest.names",
  });
  paths.value = strongest.paths;
  const offered = ["all", ...namesFor(answer, "output.sensitivities")];
  const suggested = el("datalist", { id: "strongest.names" });
  const fill = () => suggested.replaceChildren(...listCompletions(paths.value, offered).map((v) => el("option", { value: v })));
  fill();
  paths.addEventListener("input", () => {
    strongest.paths = paths.value;
    fill();
  });
  const find = el("button", {
    title: "volar sweep FILE --sensitivities: solves the run case again for each path, minutes for a large model",
  }, "Find");
  find.disabled = strongest.busy;
  const doubled = el("input", {
    class: "strongest-doubled",
    type: "checkbox",
    onchange: (e) => {
      strongest.doubled = e.target.checked;
    },
  });
  doubled.checked = strongest.doubled;
  const twice = el("label", {
    title: "volar sweep --doubled: solves a mesh of twice the vortex counts too, many times the work, to tell the numbers that are the mesh's more than the airplane's",
  }, doubled, " also at twice the mesh ");
  box.replaceChildren(el("form", {
    class: "strongest-of",
    onsubmit: (e) => {
      e.preventDefault();
      strongest = { ...strongest, all: false, reply: null, busy: true, question: sensitivityQuestion(answer), files: times.files };
      const { column, paths, doubled } = strongest;
      vscode.postMessage({ type: "strongest", column, paths: sensitivityPaths(paths), doubled });
      showStrongest();
    },
  }, "What changes ", pick, " the most, of ", paths, suggested, "? ", twice, find));
  if (strongest.busy) {
    box.append(el("p", { role: "status" }, "Working it out. ", el("button", {
      class: "cancel-strongest",
      onclick: () => vscode.postMessage({ type: "cancel-strongest" }),
    }, "Cancel")));
  }
  if (strongest.reply === null) {
    return;
  }
  const { caption, columns, rows, failed } = strongestRows(strongest.reply, answer, strongest.column);
  const line = el("p", { class: "strongest-caption", role: "status" }, caption);
  box.append(line);
  // T3870: a cancelled or refused question has no numbers to be old.
  const old = strongestOld();
  if (old !== "") {
    box.append(el("p", { class: "note strongest-old", role: "status" }, old));
  }
  const mesh = meshLine(strongest.reply);
  if (mesh !== "") {
    box.append(el("p", { class: "strongest-mesh" }, mesh));
  }
  if (rows.length > 0) {
    // T3384: every row, listed or not, with the derivatives themselves.
    const whole = strongestTable({ columns, rows, failed });
    line.append(" ", el("button", {
      class: "copy-strongest",
      title: "Copy every row as tab-separated text, with the derivatives themselves",
      onclick: () => vscode.postMessage({ type: "copy-text", text: previewText(whole) }),
    }, "Copy"), " ", markdownButton("strongest", "every row", () => previewMarkdown(`${caption.replace(/:$/, "")}${old === "" ? "" : `. ${old}`}`, whole)));
    const table = el("table", { class: "preview strongest" });
    table.append(el("tr", {}, ...["Dimension", "", "Value", ...columns.map((c) => `${c} for +1%`)].map((h) => el("th", {}, h))));
    for (const r of strongest.all ? rows : rows.slice(0, STRONGEST_ROWS)) {
      const change = onePercentParameter(answer, r.path, r.value);
      const button = el("button", {
        class: "sweep-this",
        title: old !== "" ? old : r.sweep
          ? `Add ${r.path} to the parameters, one percent either way`
          : r.value === 0 ? "One percent of zero is nothing" : "Already a parameter of this sweep",
        onclick: () => {
          lastSent = null;
          vscode.postMessage({ type: "change", change });
        },
      }, "Sweep this");
      button.disabled = old !== "" || !r.sweep;
      // Three digits: more would be the step's error in some of them.
      const short = (c) => shortNumber(Number(c.toPrecision(3)));
      const changes = r.changes.map((c, k) =>
        r.apart[k]
          ? el("td", { class: "apart", title: "The mesh's more than the airplane's: at twice the vortex counts it is the second number" },
              `${short(c)} \u2192 ${short(0.01 * r.value * r.twice[k] || 0)}`)
          : el("td", {}, c === null ? "" : short(c)));
      table.append(el("tr", { class: "dimension" }, el("td", {}, r.path), el("td", {}, button), el("td", {}, shortNumber(r.value)), ...changes));
    }
    box.append(wide(table));
  }
  if (!strongest.all && rows.length > STRONGEST_ROWS) {
    box.append(el("p", {}, el("button", {
      class: "all-strongest",
      onclick: () => {
        strongest.all = true;
        showStrongest();
        reportStrongest();
      },
    }, `Show all ${rows.length}`)));
  }
  for (const f of failed) {
    box.append(el("p", { class: "note strongest-failed" }, `${f.path}: ${f.error}`));
  }
}

// T1772: the last summary and the csv key it was taken for, kept across
// redraws while the key is the same.
let summary = null;

// T2702: what "Reaches" asked last and the answer, kept across redraws.
// `asked` counts the questions: an answer to an older one is dropped (T3856).
// `out`, until the last one is answered (T3857).
let reach = { column: null, value: "", per: null, reply: null, of: [], asked: 0, out: false };

// T2621: what "Where is ... least" asked last and the answer, as `reach`.
let best = { column: null, greatest: false, per: null, reply: null, of: [], asked: 0, out: false };

/** T3857: whether `asked` has an answer, or one on its way, that a changed CSV or filter makes old. */
const isAsked = (asked) => asked.out || asked.reply !== null;

/** T3857: the question `asked` of a CSV that is not shown any more: its lists stay, an answer on its way is dropped. */
const forgotten = (asked) => ({ ...asked, reply: null, out: false, asked: asked.asked + (asked.out ? 1 : 0) });

// T3825: the conditions of the results' filter, among whose rows both look
// (filteredResults' `where`).
let kept = [];
let askAgain;

/** Asks what was asked again, of the rows that the filter keeps by now. */
function filterKeeps(where) {
  if (JSON.stringify(where) === JSON.stringify(kept)) {
    return;
  }
  kept = where;
  clearTimeout(askAgain);
  // T3825, a second late: the answers are of the rows before until then.
  askAgain = setTimeout(() => {
    for (const [asked, ask] of [[reach, askReach], [best, askBest]]) {
      if (isAsked(asked)) {
        ask();
      }
    }
  }, 300);
}

/**
 * T3825: a last line that says of which rows the shown answer of `asked` is: its
 * `of`, the filter's conditions that the question went out with, not those of now.
 */
function ofRows(asked) {
  const text = asked.of === null
    ? "Of all rows: a filter with words, or with a number of any column, is not for this question."
    : "Of the rows that the filter keeps.";
  return asked.of?.length === 0 ? [] : [{ text, row: null }];
}

/** A list of a question under the summary: `names` are its `[value, text]` choices. */
function choice(cls, label, names, chosen) {
  const s = el("select", { class: cls, "aria-label": label });
  for (const [value, text] of names) {
    const o = el("option", { value }, text);
    o.selected = value === chosen;
    s.append(o);
  }
  return s;
}

/** The lists every question has: its output and "for each" a parameter, as `asked` last. */
function questionLists(name, c, asked) {
  const column = c.columns.includes(asked.column) ? asked.column : c.columns[0];
  const per = c.per.includes(asked.per) || asked.per === "" ? asked.per : c.chosen;
  return {
    columns: choice(`${name}-column`, "Output", c.columns.map((n) => [n, n]), column),
    pers: choice(`${name}-per`, "For each", [["", "(nothing)"], ...c.per.map((n) => [n, n])], per),
  };
}

/** The "Reaches" line under the summary: an output, a value, "for each" a parameter. */
function reachLine(reply) {
  const c = reachChoices(reply, answer);
  const { columns, pers } = questionLists("reach", c, reach);
  const value = el("input", { class: "reach-value", type: "number", step: "any", required: "", "aria-label": "Value", value: reach.value });
  const form = el("form", {
    class: "reaches",
    onsubmit: (e) => {
      e.preventDefault();
      reach = { ...reach, column: columns.value, value: value.value, per: c.per.length > 0 ? pers.value : null };
      askReach();
    },
  }, "Where does ", columns, " reach ", value, ...(c.per.length > 0 ? [" for each ", pers] : []), " ",
  el("button", { title: "Where a straight line between two rows of the CSV meets the value" }, "Find"));
  return [form, el("div", { class: "reached", role: "status" })];
}

/** T2621: the line after it: an output, least or greatest, "for each" a parameter. */
function bestLine(reply) {
  const c = reachChoices(reply, answer);
  const { columns, pers } = questionLists("best", c, best);
  const ends = choice("best-end", "Least or greatest", [["least", "least"], ["greatest", "greatest"]], best.greatest ? "greatest" : "least");
  const form = el("form", {
    class: "bests",
    onsubmit: (e) => {
      e.preventDefault();
      best = { ...best, column: columns.value, greatest: ends.value === "greatest", per: c.per.length > 0 ? pers.value : null };
      askBest();
    },
  }, "Where is ", columns, " ", ends, ...(c.per.length > 0 ? [" for each ", pers] : []), " ",
  el("button", { title: "The row of the CSV with the output's least or greatest value" }, "Find"));
  return [form, el("div", { class: "best-rows", role: "status" })];
}

function askReach() {
  const asked = { column: reach.column, value: reach.value, per: reach.per || null };
  reach.asked += 1;
  reach.out = true;
  vscode.postMessage({ type: "first", ...asked, where: kept ?? [], of: kept, asked: reach.asked });
}

function askBest() {
  const asked = { column: best.column, greatest: best.greatest, per: best.per || null };
  best.asked += 1;
  best.out = true;
  vscode.postMessage({ type: "best", ...asked, where: kept ?? [], of: kept, asked: best.asked });
}

/**
 * A question's answer, `lines` of `{text, row}`, in the box `cls` under it, a button at each row;
 * `again` when a redrawn page shows the last one once more.
 */
function showLines(cls, lines, csv, again) {
  document.querySelector(`#summary .${cls}`)?.replaceChildren(...lines.map((l) => l.row === null || csv === null
    ? el("p", {}, l.text)
    : el("p", {}, l.text, " ", el("button", {
      class: "open-reached",
      title: rowTitle(l.row),
      onclick: (e) => vscode.postMessage(rowMessage(e, csv, l.row)),
    }, "Open row"))));
  const { asked } = cls === "reached" ? reach : best;
  vscode.postMessage({ type: cls, lines: lines.map((l) => l.text), again, asked });
}

function showReach(reply, again = false) {
  reach.reply = reply;
  replot();
  showLines("reached", [...reachLines(reply), ...ofRows(reach)], summaryCsv(reply), again);
}

function showBest(reply, again = false) {
  best.reply = reply;
  replot();
  showLines("best-rows", [...bestLines(reply, answer), ...ofRows(best)], summaryCsv(reply), again);
}

// T1771: the summary of the CSV the sweep wrote.
function showSummary(reply) {
  const box = document.getElementById("summary");
  if (box === null) {
    return;
  }
  const redrawn = summary?.reply === reply;
  summary = { csv: answer?.sweep?.csv ?? null, reply };
  const t = summaryOf(reply);
  // T1796: each failed row number opens the CSV at its row.
  const links = captionLinks(reply);
  if (links === null) {
    box.replaceChildren(el("p", {}, t.caption));
  } else {
    const parts = [links.before];
    links.rows.forEach((row, i) => {
      if (i > 0) {
        parts.push(", ");
      }
      parts.push(el("a", {
        class: "failed-row",
        href: "#",
        title: rowTitle(row),
        onclick: (e) => {
          e.preventDefault();
          vscode.postMessage(rowMessage(e, summaryCsv(reply), row));
        },
      }, String(row)));
    });
    parts.push(links.after);
    box.replaceChildren(el("p", {}, ...parts));
  }
  // T1786: failed points can run again from a new sweep file.
  if ((reply?.summary?.failed ?? 0) > 0) {
    box.lastChild.append(" ", el("button", {
      class: "rerun-failed",
      title: "Write a sweep file of the failed points and open it",
      onclick: () => vscode.postMessage({ type: "rerun-failed" }),
    }, "Rerun failed"));
  }
  // T1774: the written CSV opens beside the form.
  const csv = summaryCsv(reply);
  // T1799: the CSV's header and failed lines on the clipboard.
  if (csv !== null && Array.isArray(reply?.summary?.failed_rows) && reply.summary.failed_rows.length > 0) {
    box.lastChild.append(" ", el("button", {
      class: "copy-failed",
      title: "Copy the CSV's header and failed lines",
      onclick: () => vscode.postMessage({ type: "copy-failed", name: csv, rows: reply.summary.failed_rows }),
    }, "Copy failed"));
    // T1800: the failed points as [[parameter]] tables for a sweep file.
    box.lastChild.append(" ", el("button", {
      class: "copy-failed-parameters",
      title: "Copy the failed points as [[parameter]] tables (sampling = \"zip\")",
      onclick: () => vscode.postMessage({ type: "copy-failed-parameters" }),
    }, "Copy as parameters"));
  }
  if (csv !== null) {
    box.lastChild.append(" ", el("button", {
      class: "open-csv",
      title: `Open ${csv}`,
      onclick: () => vscode.postMessage({ type: "open-file", name: csv }),
    }, "Open CSV"));
  }
  if (t.rows.length > 0) {
    // T1773: the table as tab-separated text, as the preview copies.
    box.lastChild.append(" ", el("button", {
      class: "copy-summary",
      title: "Copy the summary as tab-separated text",
      onclick: () => vscode.postMessage({ type: "copy-text", text: previewText(t) }),
    }, "Copy"), " ", markdownButton("summary", "the summary", () => previewMarkdown(`Summary of ${fileName(csv)}`, t)));
    const table = el("table", { class: "preview summary" });
    table.append(el("tr", {}, ...t.header.map((h) => el("th", {}, h))));
    // T1984: level values with their meaning; Copy keeps the numbers.
    for (const r of summaryCells(t)) {
      table.append(el("tr", {}, ...r.map((v) => el("td", {}, v))));
    }
    box.append(wide(table), ...reachLine(reply), ...bestLine(reply));
    // An answer on an older CSV: ask again of this one.
    for (const [asked, show, ask] of [[reach, showReach, askReach], [best, showBest, askBest]]) {
      if (!redrawn && isAsked(asked)) {
        ask();
      } else if (asked.reply !== null) {
        show(asked.reply, true);
      }
    }
  }
  vscode.postMessage({ type: "summarised", rows: t.rows.length, caption: t.caption, beyond: beyond(), farRight: farRight(box) });
}

/** The name of the file at the path `csv`, or "the sweep" without one. */
function fileName(csv) {
  return csv?.split(/[\\/]/).pop() ?? "the sweep";
}

/** T2744: a table's button MD: `what` as Markdown on the clipboard. */
function markdownButton(table, what, text) {
  return el("button", {
    class: `markdown-${table}`,
    title: `Copy ${what} as Markdown`,
    onclick: () => vscode.postMessage({ type: "copy-text", text: text() }),
  }, "MD");
}

// T1617: the last results answer and the csv key it was taken for, the
// table's order and the plotted columns' names, kept across redraws.
let results = null;
let sort = null; // T3865: with the column's `name`, as another CSV may have it elsewhere.
let plotted = { across: null, up: null };
/** T3536: whether a compared sweep's plot has both sweeps' own lines instead of their difference. */
let both = false;
// T2987: the column whose lowest and highest numbers are marked, by its name.
let marked = null;

/** T2888: the plot's own element and Note button, kept across redraws, with the notes on each CSV's columns. */
const sweepPlot = el("div", {});
let noteButton = null;
const notes = new Notes(
  sweepPlot,
  (_group, _key, label, title, press) => (noteButton = el("button", { title, onclick: press }, label)),
  vscode.getState()?.notes,
  (all) => {
    vscode.setState({ notes: all });
    vscode.postMessage({ type: "notes", notes: notes.list });
  },
);
sweepPlot.addEventListener("click", (e) => {
  const row = Number(e.target.getAttribute?.("data-row"));
  if (row > 0) {
    vscode.postMessage(rowMessage(e, results.reply.csv, row));
  }
});

/** T3077: the filter over the results and what it says; the page's own, so that it keeps its text and the cursor. */
const filterBox = el("input", {
  type: "search",
  class: "results-filter",
  placeholder: "Filter: CL > 0.5, Mach = 0.3, error",
  "aria-label": "Filter the rows of the results",
  title: "Keep the rows with these numbers, or a word of their error, in the table, the plot and the copies",
  oninput: () => showResults(results.reply, results.other),
});
const filterSays = el("span", { class: "filter-says", role: "status" });
const filterLine = el("p", {}, filterBox, " ", filterSays);

/** One of the plot's two column lists. */
function columnPicker(label, key, names, chosen) {
  const s = el("select", { class: `plot-${key}`, "aria-label": label, onchange: (e) => {
    plotted = { ...plotted, [key]: e.target.value };
    showResults(results.reply, results.other);
    document.querySelector(`#results select.plot-${key}`)?.focus();
  } });
  for (const n of names) {
    const o = el("option", { value: n }, n);
    o.selected = n === chosen;
    s.append(o);
  }
  return el("label", {}, `${label} `, s);
}

/** T2987: mark the rows and the plot's dots of `range`'s ends (null: none), in the table's column `column`. */
function markRange(range, column) {
  const all = document.getElementById("results");
  for (const e of all.querySelectorAll(".lowest, .highest, .picked")) {
    e.classList.remove("lowest", "highest", "picked");
  }
  for (const [rows, end] of [[range?.low ?? [], "lowest"], [range?.high ?? [], "highest"]]) {
    for (const row of rows) {
      const tr = all.querySelector(`table.results tr[data-row="${row}"]`);
      tr?.classList.add("picked");
      tr?.cells[column]?.classList.add(end);
      all.querySelector(`.plot circle:not(.reached)[data-row="${row}"]`)?.classList.add("picked");
    }
  }
}

/** T3027, T3163: draws the plot on show again, with what the questions under the summary found on it. */
let replot = () => {};

/** T3563, for tests: the plot as the editor draws it, at a saved file's size. */
let shownPlot = async () => "";
// T3449: the plot takes the editor's width.
window.addEventListener("resize", () => replot());

// T1617: the CSV the sweep wrote as a plot and a table.
function showResults(reply, other = null) {
  replot = () => {};
  const box = document.getElementById("results");
  if (box === null) {
    return;
  }
  results = { csv: answer?.sweep?.csv ?? null, reply, other };
  const own = typeof reply?.text === "string" ? readResults(reply.text) : {};
  const columns = Array.isArray(own.rows) ? inputColumns(own.header, answer) : null;
  // T3518: with another CSV to compare with, the table and the plot show the differences.
  const compared = other === null || columns === null ? null : comparedTable(own, columns.inputs, reply.csv, other);
  const minus = compared === null || compared.error !== undefined ? null : compared.name;
  const whole = minus === null ? own : compared;
  const caption = resultsCaption(reply, whole, minus);
  const head = el("p", {}, caption);
  if (!Array.isArray(whole.rows) || whole.rows.length === 0) {
    box.replaceChildren(head);
    notes.show(null);
    vscode.postMessage({ type: "results-shown", rows: 0, lines: 0, caption });
    return;
  }
  // T3077: the box stays in the page while its text is typed.
  for (const e of [...box.children]) {
    if (e !== filterLine) {
      e.remove();
    }
  }
  box.append(filterLine);
  filterLine.before(head);
  const { table, note: says, where } = filteredResults(whole, filterBox.value);
  // Of the differences the program knows no conditions.
  filterKeeps(minus !== null && where?.length !== 0 ? null : where);
  filterSays.textContent = says;
  const only = says === "" || table === whole ? "" : ` (${filterBox.value.trim().replace(/\s+/g, " ")})`;
  const openRow = (e, row) => vscode.postMessage(rowMessage(e, reply.csv, row));
  // T2987: the numbers' range over every row, whatever their order.
  const ranges = resultRanges(table);
  const markAgain = () => {
    const again = table.header.indexOf(marked);
    if (again >= 0 && ranges[again] !== null) {
      markRange(ranges[again], again + 1);
    }
  };
  const offered = columns === null ? null : plotColumns(table, columns);
  let lines = null;
  if (offered !== null && offered.across.length > 0 && offered.up.length > 0) {
    const names = (ks) => ks.map((k) => table.header[k]);
    const pick = (key) => offered[key].find((k) => table.header[k] === plotted[key]) ?? offered[key][0];
    const [x, y] = [pick("across"), pick("up")];
    const drawBoth = minus !== null && both;
    lines = plotLines(drawBoth ? table.own : table, columns, x, y);
    const theirs = drawBoth ? { name: minus, lines: plotLines(table.theirs, columns, x, y) } : null;
    const marks = () => {
      // "Find" tells of the CSV's own numbers.
      if (minus !== null && !drawBoth) {
        return null;
      }
      const plot = [lines, table.header[x], table.header[y]];
      return allMarks(reachMarks(reach.reply, ...plot), bestMarks(best.reply, ...plot));
    };
    const svgNow = () => {
      const name = String(reply.csv).split(/[\\/]/).pop();
      const heading = `${minus === null ? name : `${name} ${drawBoth ? "and" : "minus"} ${minus}`}: ${table.header[y]} against ${table.header[x]}${only}`;
      return plotFile(lines, table.header[x], table.header[y], heading, themeColours(), notes.list, marks(), theirs);
    };
    box.append(el("p", { class: "plot-columns" },
      columnPicker("Plot", "up", names(offered.up), table.header[y]), " ",
      columnPicker("against", "across", names(offered.across), table.header[x]), " ",
      el("button", {
        class: "save-plot",
        title: "Save the plot as an SVG or PNG file",
        onclick: async () => {
          const svg = svgNow();
          const png = await pngOf(svg);
          vscode.postMessage({ type: "save-plot", csv: reply.csv, column: minus === null ? table.header[y] : `${table.header[y]}-${drawBoth ? "compared" : "difference"}`, svg, png });
        },
      }, "Save plot"), " ",
      el("button", {
        class: "copy-picture",
        title: COPY_TITLE,
        onclick: async (e) => {
          const button = e.currentTarget;
          vscode.postMessage(await copyPicture(await pngOf(svgNow()), button));
        },
      }, "Copy picture"), " ", noteButton,
      ...(minus === null ? [] : [" ", el("label", { title: `The lines of both sweeps, ${minus}'s dashed, instead of their difference` },
        el("input", {
          type: "checkbox",
          class: "both-lines",
          ...(both ? { checked: "" } : {}),
          onchange: (e) => {
            both = e.currentTarget.checked;
            showResults(reply, other);
            document.querySelector("#results .both-lines")?.focus();
          },
        }), " both sweeps' lines")])));
    const drawAt = (size) => {
      sweepPlot.innerHTML = plotSvg(lines, table.header[x], table.header[y], size, marks(), theirs);
    };
    shownPlot = async () => {
      drawAt(undefined);
      const png = shownPicture(sweepPlot);
      replot();
      return png;
    };
    replot = () => {
      drawAt(plotSize(document.documentElement.clientWidth - 32));
      notes.show(sweepPlot.firstElementChild === null ? null : JSON.stringify([reply.csv, table.header[x], table.header[y], ...(minus === null ? [] : [minus, drawBoth])]));
      markAgain();
    };
    box.append(sweepPlot);
    replot();
    const named = lines.some((l) => l.label !== "") ? lines.slice(0, MAX_LINES) : [];
    if (named.length > 0 || theirs !== null) {
      box.append(el("ul", { class: "plot-legend" },
        ...named.map((l, k) => el("li", { class: `line-${k}` }, l.label)),
        ...(theirs === null ? [] : [el("li", { class: "theirs" }, theirsKey(theirs))])));
    }
  }
  const note = plotNote(columns, lines);
  if (note !== "") {
    box.append(el("p", { class: "plot-note" }, note));
  }
  if (sort !== null && sort.column >= 0) {
    const column = table.header.indexOf(sort.name);
    sort = column < 0 ? null : { ...sort, column };
  }
  const rows = sortedRows(table.rows, sort);
  const every = { header: table.header, rows: rows.map((r) => r.cells) };
  head.append(" ", el("button", {
    class: "copy-results",
    title: `Copy every row${only === "" ? "" : " that fits the filter"} as tab-separated text, in the table's order`,
    onclick: () => vscode.postMessage({ type: "copy-text", text: previewText(every) }),
  }, "Copy"), " ", markdownButton("results", `every row${only === "" ? "" : " that fits the filter"}, in the table's order,`, () => previewMarkdown(`${fileName(results.csv)}${minus === null ? "" : ` minus ${minus}`}${only}`, every)));
  if (columns !== null) {
    head.append(" ", el("button", {
      class: "compare-results",
      title: "Show this sweep's numbers minus those of another CSV with the same parameters, such as a copied model's",
      onclick: () => vscode.postMessage({ type: "compare-results" }),
    }, "Compare..."));
  }
  if (minus !== null) {
    head.append(" ", el("button", {
      class: "save-differences",
      title: "Save every row of the differences as a CSV file, as volar compare --output does",
      onclick: () => vscode.postMessage({ type: "save-differences", csv: reply.csv, other: other.csv, text: differencesCsv(whole) }),
    }, "Save CSV"));
  }
  if (other !== null) {
    head.append(" ", el("button", {
      class: "stop-comparing",
      title: "Show this sweep's own numbers again",
      onclick: () => vscode.postMessage({ type: "stop-comparing" }),
    }, "Stop comparing"));
  }
  if (compared?.error !== undefined) {
    head.after(el("p", { class: "not-compared", role: "status" }, compared.error));
  }
  const changes = minus === null ? null : largestChanges(table, columns.inputs);
  if (changes !== null) {
    // T3160: what `volar compare` prints.
    const most = el("table", { class: "preview changes" });
    most.append(el("tr", {}, ...["Largest change", fileName(reply.csv), minus, "change", "row"].map((h) => el("th", {}, h))));
    for (const { name: output, largest } of changes) {
      const numbers = largest === null ? ["", "", ""] : [largest.first, largest.second, largest.change].map((x) => cellText(String(x)));
      const link = largest === null ? "" : el("a", {
        href: "#",
        title: rowTitle(largest.row),
        onclick: (e) => {
          e.preventDefault();
          openRow(e, largest.row);
        },
      }, String(largest.row));
      most.append(el("tr", {}, el("td", {}, output), ...numbers.map((v) => el("td", {}, v)), el("td", {}, link)));
    }
    filterLine.after(wide(most));
  }
  const mark = (k) => (sort === null || sort.column !== k ? "" : sort.down ? " ▼" : " ▲");
  const headCell = (k, text) => {
    const order = sort === null || sort.column !== k ? "none" : sort.down ? "descending" : "ascending";
    return el("th", { "aria-sort": order }, el("button", {
      class: "sort",
      title: `Sort by ${k < 0 ? "row" : text}`,
      onclick: () => {
        const next = nextSort(sort, k);
        sort = next === null ? null : { ...next, name: k < 0 ? null : table.header[k] };
        showResults(reply, other);
        document.querySelectorAll("#results button.sort")[k + 1]?.focus();
      },
    }, `${text}${mark(k)}`));
  };
  const t = el("table", { class: "preview results" });
  t.append(el("tr", {}, headCell(-1, "Row"), ...table.header.map((h, k) => headCell(k, h))));
  for (const r of rows.slice(0, MAX_ROWS)) {
    const link = el("a", { href: "#", title: rowTitle(r.row), onclick: (e) => {
      e.preventDefault();
      openRow(e, r.row);
    } }, String(r.row));
    // A cell's title is the value in full.
    t.append(el("tr", { "data-row": String(r.row) }, el("td", {}, link), ...r.cells.map((c) => el("td", { title: c }, cellText(c)))));
  }
  if (ranges.some((r) => r !== null)) {
    const cells = ranges.map((r, k) => {
      if (r === null || r.note === null) {
        return el("td", {}, r?.text ?? "");
      }
      const press = () => {
        marked = marked === table.header[k] ? null : table.header[k];
        markRange(marked === null ? null : r, k + 1);
        const of = (end) => [...t.querySelectorAll(`td.${end}`)].map((td) => Number(td.parentElement.dataset.row));
        const dots = [...sweepPlot.querySelectorAll("circle.picked")].map((c) => Number(c.dataset.row));
        vscode.postMessage({ type: "range-marked", column: marked, low: of("lowest"), high: of("highest"), dots });
      };
      return el("td", {}, el("button", { class: "sort range", title: `${r.note} (click to mark them)`, onclick: press }, r.text));
    });
    t.append(el("tfoot", {}, el("tr", { title: "The lowest and highest number of the solved rows" }, el("td", {}, "range"), ...cells)));
  }
  box.append(wide(t));
  markAgain();
  vscode.postMessage({ type: "results-shown", rows: Math.min(rows.length, MAX_ROWS), lines: lines === null ? 0 : Math.min(lines.length, MAX_LINES), caption, ...(says === "" ? {} : { filter: says }), ...(compared?.error === undefined ? {} : { refused: compared.error }), ...(changes === null ? {} : { changes }) });
}

function draw() {
  root.replaceChildren();
  // T1761: what the file sweeps.
  root.append(el("div", { id: "title" }, titleOf(name, answer)));
  const { error, fields } = fieldsOf(answer);
  if (error !== null) {
    showError(error.line > 0 ? `line ${error.line}: ${error.message}` : error.message);
    root.append(el("p", {}, "Fix the file in the text editor; the form comes back when it parses."));
    return;
  }
  const section = (title) => {
    const s = el("section", {}, el("h2", {}, title));
    root.append(s);
    return s;
  };
  root.append(el("datalist", { id: "volar-paths" }, ...offeredFor(answer, "parameter.0.path").map((p) => el("option", { value: p }))));
  const files = section("Model");
  const params = section("Parameters");
  const derived = section("Derived values");
  // T2834: an empty section says what it is for.
  if (!fields.some((f) => f.id.startsWith("derived."))) {
    derived.append(el("div", { class: "hint" }, DERIVED_HINT));
  }
  const output = section("Output");
  for (const f of fields) {
    const [head, k, key] = f.id.split(".");
    if (head === "parameter") {
      if (key === "path") {
        const n = Number(k);
        const tools = el("div", { class: "tools" },
          el("button", { title: "Move up", onclick: () => vscode.postMessage({ type: "change", change: { op: "moveParameter", from: n, to: Math.max(0, n - 1) } }) }, "↑"),
          el("button", { title: "Remove", onclick: () => vscode.postMessage({ type: "change", change: { op: "removeParameter", index: n } }) }, "✕"));
        params.append(el("div", { class: "group" }, tools));
      }
      params.lastChild.append(row(f));
    } else if (head === "derived") {
      derived.append(row(f));
    } else if (head === "output" || f.id === "sweep.max_points" || f.id === "sweep.fast") {
      output.append(row(f));
    } else {
      files.append(row(f));
    }
  }
  // T3112: what the sweep reads, companion files and all, as the dry run
  // names it (T1770), from the start and not only above the points.
  const reads = readsLine(answer);
  if (reads !== null) {
    files.append(el("div", { class: "hint reads" }, reads));
  }
  params.append(el("button", { onclick: () => vscode.postMessage({ type: "change", change: addParameter(answer) }) }, "Add parameter"));
  // T1801: [[parameter]] tables from the clipboard (as "Copy as parameters" copies them).
  params.append(" ", el("button", {
    class: "paste-parameters",
    title: "Replace the parameters with [[parameter]] tables from the clipboard (sampling becomes zip)",
    onclick: () => vscode.postMessage({ type: "paste-parameters" }),
  }, "Paste parameters"));
  const run = el("button", { class: "primary", onclick: () => vscode.postMessage({ type: "run" }) }, "Run sweep");
  // T1745: no run while a named file is missing.
  const state = runState(answer, trusted);
  run.disabled = state.disabled;
  run.title = state.title;
  // T1746: how many points the run takes.
  // T1748: "Preview points" lists the first points under the form.
  const previewButton = el("button", { class: "preview-points", onclick: () => vscode.postMessage({ type: "preview-points" }) }, "Preview points");
  const sum = summaryState(answer);
  const summaryButton = el("button", { class: "show-summary", title: sum.title, onclick: () => vscode.postMessage({ type: "summary" }) }, "Show summary");
  summaryButton.disabled = sum.disabled;
  const resultsButton = el("button", {
    class: "show-results",
    title: sum.disabled ? sum.title.replace("summarise", "show") : `Show ${answer.sweep.csv} as a plot and a table`,
    onclick: () => vscode.postMessage({ type: "results" }),
  }, "Show results");
  resultsButton.disabled = sum.disabled;
  // T2643: under the form, as the summary.
  const strongestButton = el("button", {
    class: "show-strongest",
    title: trusted ? "What of the model an output changes most with" : "Trust the folder to run volar",
    onclick: () => {
      strongest.shown = true;
      showStrongest();
    },
  }, "Sensitivities");
  strongestButton.disabled = !trusted;
  root.append(el("div", { class: "actions" }, run, previewButton, summaryButton, resultsButton, strongestButton, el("span", { class: "points", role: "status" }, pointsText(answer))));
  root.append(el("div", { id: "preview" }));
  root.append(el("p", { id: "older", class: "older", role: "status" }));
  root.append(el("div", { id: "summary" }));
  root.append(el("div", { id: "results" }));
  root.append(el("div", { id: "strongest" }));
  showStrongest();
  if (results !== null && results.csv !== null && results.csv === (answer?.sweep?.csv ?? null)) {
    showResults(results.reply, results.other);
  } else {
    results = null;
    filterKeeps([]);
  }
  if (summary !== null && summary.csv !== null && summary.csv === (answer?.sweep?.csv ?? null)) {
    showSummary(summary.reply);
  } else {
    summary = null;
    reach = forgotten(reach);
    best = forgotten(best);
  }
  // T1749: a preview of another sweep is dropped; the same one stays.
  if (preview !== null && keepPreview(preview.key, answer)) {
    showPreview(preview.points);
  } else {
    preview = null;
  }
}

window.addEventListener("message", (e) => {
  const m = e.data;
  if (m.type === "form") {
    answer = m.answer;
    trusted = m.trusted;
    name = typeof m.name === "string" ? m.name : "";
    showError(null);
    const note = () => document.querySelector("#strongest .strongest-old")?.textContent ?? "";
    const before = note();
    draw();
    showOlder();
    if (note() !== before) {
      reportStrongest();
    }
    vscode.postMessage({ type: "drawn", fields: fieldsOf(answer).fields.length, reads: readsShown(), version: m.version });
  } else if (m.type === "summary") {
    showSummary(m.reply);
  } else if (m.type === "times") {
    const before = strongestOld();
    times = { files: m.files, csv: m.csv, name: m.name };
    showOlder();
    // Only then: a redraw takes the text cursor out of the paths' box.
    if (strongestOld() !== before) {
      showStrongest();
      reportStrongest();
    }
  } else if (m.type === "strongest") {
    strongest = { ...strongest, shown: true, reply: m.reply, busy: false };
    showStrongest();
    reportStrongest();
  } else if (m.type === "press-strongest") {
    // For the tests.
    document.querySelector("button.show-strongest").click();
    if (m.press !== undefined) {
      document.querySelector(`#strongest button.${m.press}`).click();
      return;
    }
    if (m.paths !== undefined) {
      // Asked for before its answer shows: no report of the one there is.
      strongest = { ...strongest, reply: null };
      const paths = document.querySelector(".strongest-paths");
      paths.value = m.paths;
      paths.dispatchEvent(new Event("input"));
    }
    const doubled = document.querySelector(".strongest-doubled");
    if (doubled.checked !== (m.doubled === true)) {
      doubled.click();
    }
    const pick = document.querySelector(".strongest-column");
    pick.value = m.column;
    pick.dispatchEvent(new Event("change"));
    if (m.paths !== undefined) {
      document.querySelector(".strongest-of button").click();
    }
  } else if (m.type === "press-row") {
    // For the tests.
    document.querySelector(m.at)?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey: m.ctrl }));
  } else if (m.type === "press-sweep-this") {
    // For the tests.
    document.querySelectorAll("#strongest button.sweep-this")[m.row]?.click();
  } else if (m.type === "first") {
    if (m.asked === reach.asked) {
      reach.of = m.of;
      reach.out = false;
      showReach(m.reply);
    }
  } else if (m.type === "ask-first") {
    // For the tests.
    for (const key of ["column", "value", "per"]) {
      const field = document.querySelector(`#summary .reach-${key}`);
      if (field !== null && m[key] !== undefined) {
        field.value = m[key];
      }
    }
    document.querySelector("#summary .reaches button").click();
  } else if (m.type === "best") {
    if (m.asked === best.asked) {
      best.of = m.of;
      best.out = false;
      showBest(m.reply);
    }
  } else if (m.type === "ask-best") {
    // For the tests.
    for (const key of ["column", "end", "per"]) {
      const field = document.querySelector(`#summary .best-${key}`);
      if (field !== null) {
        field.value = m[key];
      }
    }
    document.querySelector("#summary .bests button").click();
  } else if (m.type === "results") {
    showResults(m.reply, m.other ?? null);
  } else if (m.type === "type-field") {
    // For the tests: a person's typing in the form's field `m.id`, and the Enter key.
    const field = document.getElementById(m.id);
    field.value = m.text;
    field.dispatchEvent(new Event("change"));
  } else if (m.type === "press-fill") {
    // For the tests.
    document.querySelector("button.fill")?.click();
  } else if (m.type === "press-save-differences") {
    // For the tests.
    document.querySelector("#results .save-differences")?.click();
  } else if (m.type === "filter-results") {
    // For the tests.
    filterBox.value = m.text;
    filterBox.focus();
    filterBox.dispatchEvent(new Event("input"));
  } else if (m.type === "press-both-lines") {
    // For the tests.
    document.querySelector("#results .both-lines")?.click();
  } else if (m.type === "press-stop-comparing") {
    // For the tests.
    document.querySelector("#results button.stop-comparing")?.click();
  } else if (m.type === "press-save-plot") {
    // For the tests.
    document.querySelector("#results button.save-plot")?.click();
  } else if (m.type === "shown") {
    // For the tests.
    const sized = sizedAgain();
    void shownPlot().then((png) => vscode.postMessage({ type: "shown", png, sized }));
  } else if (m.type === "press-markdown") {
    // For the tests.
    document.querySelector(`button.markdown-${m.table}`)?.click();
  } else if (m.type === "press-range") {
    // For the tests.
    if (m.sort !== undefined) {
      document.querySelectorAll("#results button.sort:not(.range)")[m.sort].click();
    }
    document.querySelectorAll("#results tfoot td")[m.column]?.querySelector("button")?.click();
  } else if (m.type === "press-copy-picture") {
    // For the tests.
    document.querySelector("#results button.copy-picture")?.click();
  } else if (m.type === "note") {
    // For the tests.
    notes.act(m);
  } else if (m.type === "pick-column") {
    const list = document.querySelector("#results select.plot-up");
    list.value = m.column;
    list.dispatchEvent(new Event("change"));
  } else if (m.type === "points") {
    showPreview(m.points);
  } else if (m.type === "error") {
    // T1969: the banner names the field the refused change came from.
    showError(lastSent === null ? m.message : refusedBanner(answer, lastSent, m.message));
    // T1959: a refused derived value also says so under its field.
    refused = nextRefusedNotes(refused, { type: "refused", id: lastSent, message: m.message });
    showRefused(lastSent);
    vscode.postMessage({ type: "shownError", message: m.message });
  }
});

vscode.postMessage({ type: "ready" });
