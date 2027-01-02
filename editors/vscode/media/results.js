// The results panel's webview (T120): draws the tables the extension sends
// (src/panels/results-tables.ts) and reports back when it has drawn them.

import {
  changedRows,
  edgeHeading,
  filterNote as filterNoteText,
  keptTitle,
  markedParts,
  nextHeading,
  normalizedFilter,
  shownRows,
  sortOrder,
  stripes,
  textColumns,
  topHeading,
  unknownColumn,
} from "./results-filter.js";
import {
  recalled,
  rememberedFilters,
  restoredFilter,
  restoredChart,
  restoredDifferences,
  restoredOpened,
  recentOptions,
  CLEAR_RECENT,
  PIN_FILTER,
  UNPIN_FILTER,
  limitedFilters,
  labelledPins,
  pinnedFilters,
  RENAME_PIN,
  restoredLabels,
  restoredOnlyChanged,
  restoredPinned,
  restoredSorts,
  restoredRecent,
  restoredTop,
  restoredAllCases,
  restoredResults,
  restoredRun,
  stateOf,
  notedLines,
} from "./results-state.js";
import {
  addedLine,
  chartAxes,
  chartFile,
  chartSize,
  chartText,
  chartTitle,
  dotColumn,
  dotTarget,
  dotVortex,
  hasSides,
  linesSvg,
  redrawnLines,
  rowLine,
  sideLines,
} from "./chart.js";
import { copyPicture, COPY_TITLE, pngOf, shownPicture, sizedAgain, themeColours } from "./plot-page.js";

const vscode = acquireVsCodeApi();

function el(tag, text) {
  const e = document.createElement(tag);
  if (text !== undefined) {
    e.textContent = text;
  }
  return e;
}

/** T3665: a link that does `act(keyed)` on a click or (`keyed`) on Enter: a table's row or strip, never an address. */
function linkTo(text, title, act) {
  const a = el("a", text);
  a.href = "#";
  a.title = title;
  a.addEventListener("click", (e) => {
    e.preventDefault();
    act(false);
  });
  a.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      act(true);
    }
  });
  return a;
}

// T1632: the folded tables the user opened (kept open across re-runs).
const opened = new Set();
// T1728: the sorted tables, by title: {column, descending}.
const sorts = new Map();
// T1729: the row order (indices into its rows) of each table sorted now, by title.
const orders = new Map();

/**
 * T1643, T1668, T1683, T1685: save the drawn results, the filter box, the
 * recent filters, the opened tables and the table at the top of the view
 * (T1702: and the chart; T1706: and the difference mode).
 */
function saveState() {
  if (shown !== undefined) {
    const top = topOfView(document.getElementById("tables"));
    const chart =
      chartTable === null || chartLines.length === 0
        ? null
        : {
            table: chartTable,
            lines: chartLines,
            ...(chartFlip ? { flip: true } : {}),
            ...(chartBoth ? { both: true } : {}),
          };
    vscode.setState(
      stateOf(
        shown,
        filterBox.value,
        recent,
        [...opened],
        top?.title ?? null,
        chart,
        differenceMode,
        pinned,
        [...sorts].map(([table, x]) => ({ table, ...x })),
        pinLabels,
        onlyChanged,
      ),
    );
  }
}

/** Show or hide folded table `table` under heading `h`. */
function setOpen(h, table, open) {
  table.hidden = !open;
  h.classList.toggle("open", open);
  h.setAttribute("aria-expanded", String(open));
  if (open) {
    opened.add(h.dataset.title);
  } else {
    opened.delete(h.dataset.title);
  }
  // T1683: kept across a reload too.
  saveState();
}

// T3930: the number of the drawing shown, as the panel sent it; 0 for the
// one the page draws by itself when it comes back.
let drawing = 0;

function draw(r) {
  // T1729: the row orders of the tables sorted in this drawing.
  orders.clear();
  // T2907: the rows charted, charted again below when the new tables have them.
  const charted = { lines: chartLines, tables: shown?.tables ?? [], table: chartTable };
  chartLines = [];
  chartTable = null;
  document.getElementById("heading").textContent = r.heading;
  const note = document.getElementById("note");
  note.hidden = !r.stale;
  note.textContent = r.stale ? "The editor has unsaved changes: these results are for the saved file." : "";
  const banner = document.getElementById("banner");
  banner.hidden = r.error === null || r.error === "";
  banner.textContent = r.error ?? "";
  // T3298: a case that only another one keeps from trimming.
  if (r.alone === true) {
    const alone = el("button", "Take this case by itself");
    alone.className = "alone";
    alone.title = "Find this run case's modes from a session of its own, as volar modes --fresh does";
    alone.addEventListener("click", () => vscode.postMessage({ type: "alone" }));
    banner.append(alone);
  }
  const root = document.getElementById("tables");
  // T1664: the table heading with the focus keeps it across the redraw.
  const focusedTitle = document.activeElement?.closest?.("#tables h2")?.dataset.title ?? null;
  // T1669: and the table at the top of the view stays there; T2836: but
  // another file's results start at the page's start.
  const another = shown?.file !== undefined && r.file !== undefined && shown.file !== r.file;
  const top = another ? null : topOfView(root);
  displaced = another ? null : displaced;
  root.replaceChildren();
  let differences = 0;
  let folded = 0;
  document.getElementById("export").hidden = r.tables.length === 0;
  document.getElementById("report").hidden = r.tables.length === 0;
  document.getElementById("save-report").hidden = r.tables.length === 0;
  // T1818: a single run's JSON answer.
  document.getElementById("save-json").hidden = r.json !== true;
  document.getElementById("open-json").hidden = r.json !== true;
  // T3271: the modes as an eigenvalue file.
  document.getElementById("save-modes").hidden = r.modes !== true;
  // T1646: the toolbar's separator, between the export and comparison buttons.
  // T3156: a saved result is no run either.
  const oneRun = r.tables.length > 0 && r.allCasesOf === undefined && r.savedIn === undefined;
  document.getElementById("sep").hidden = !oneRun;
  // T2842: one run's plot, not the All cases table's.
  document.getElementById("trefftz").hidden = !oneRun;
  // T2893: a comparison still being solved is one to clear too.
  document.getElementById("clear").hidden = r.compared !== true && typeof r.comparing !== "string";
  // T1684: switch the differences between plain changes and percentages.
  const diffMode = document.getElementById("diff-mode");
  diffMode.hidden = r.compared !== true;
  diffMode.textContent = differenceMode === "relative" ? "Absolute" : "Percent";
  diffMode.dataset.mode = differenceMode === "relative" ? "absolute" : "relative";
  // T2974: leave out the rows that are the same in both runs, or show them again.
  document.getElementById("only-changed").hidden = r.compared !== true;
  nameOnlyChanged();
  // T1642: compare with another run case, and which case the differences are from.
  // T2926: not on the All cases table, which is no single run.
  // T3376: with the run cases of another file there.
  const compare = document.getElementById("compare");
  compare.hidden = r.tables.length === 0 || r.savedIn !== undefined;
  compare.title = oneRun
    ? "Show each number's difference from another run case, of this file or of another .avl file in its folder"
    : "Show each number's difference from the same run case of another .avl file in this file's folder";
  document.getElementById("keys").hidden = r.tables.length === 0;
  const compared = document.getElementById("compared");
  const other = typeof r.comparedWith === "number" ? r.comparedWith : null;
  // T1675: and the trim targets that case was run with.
  const as = typeof r.comparedAs === "string" ? `, ${r.comparedAs}` : "";
  // T2893: and that another case is still being solved for one, or why it gave none.
  compared.textContent = [
    ...(other === null ? [] : [`Differences from ${comparedCase(r)}${as}`]),
    ...(typeof r.comparedAll === "string" ? [`Differences from the run cases of ${r.comparedAll}`] : []),
    ...(typeof r.comparing === "string" ? [r.comparing] : []),
  ].join(". ");
  compared.hidden = compared.textContent === "";
  // T1636: pin this run as the baseline, or unpin it.
  const pin = document.getElementById("pin");
  pin.hidden = !oneRun;
  pin.textContent = r.pinned === true ? "Unpin" : "Pin";
  let parent;
  for (const t of r.tables) {
    // T1620: the title, and a button that copies the table as text.
    const h = el("h2");
    h.dataset.title = t.title;
    const copy = el("button", "Copy");
    copy.className = "copy";
    copy.title = "Copy this table as tab-separated text";
    copy.addEventListener("click", () => vscode.postMessage({ type: "copy", title: t.title }));
    // T1635: the same table as Markdown.
    const md = el("button", "MD");
    md.className = "markdown";
    md.title = "Copy this table as Markdown";
    md.addEventListener("click", () => vscode.postMessage({ type: "copy", title: t.title, as: "markdown" }));
    h.append(el("span", t.title), copy, md);
    // T1733: the All cases table's quantities, picked in a QuickPick.
    if (t.columnsButton === true) {
      const cols = el("button", "Columns...");
      cols.className = "columns";
      cols.title = "Choose the numbers this table shows";
      cols.addEventListener("click", () => vscode.postMessage({ type: "pick-columns" }));
      h.append(cols);
    }
    // T1912: what the modes table shows, picked the same way.
    if (t.optionsButton === true) {
      const opts = el("button", "Options...");
      opts.className = "options";
      opts.title = "Add condition numbers or flying-quality levels to this table";
      opts.addEventListener("click", () => vscode.postMessage({ type: "modes-options" }));
      h.append(opts);
      // T3288: from these modes to their curves over the speed.
      const speed = el("button", "Over speed");
      speed.className = "over-speed";
      speed.title = "Show this run case's modes over its speed, from half to one and a half times its own, in the root locus plot";
      speed.addEventListener("click", () => vscode.postMessage({ type: "over-speed" }));
      h.append(speed);
      // T3882: under the note that there is no mass file.
      if (t.massButton === true) {
        const mass = el("button", "New mass file");
        mass.className = "new-mass";
        mass.title = "Writes the model's mass file, with this run case's mass or one made up from its size, for you to fill in";
        mass.addEventListener("click", () => vscode.postMessage({ type: "new-mass-file" }));
        h.append(mass);
      }
    }
    // T1809: the All cases table runs its failed cases again.
    // T1811: the button says how many failed and its tooltip which.
    const failedCases = Array.isArray(t.notes)
      ? t.rows.filter((_, i) => typeof t.notes[i] === "string" && t.notes[i] !== "").map((r) => r[0])
      : [];
    if (t.columnsButton === true && failedCases.length > 0) {
      const again = el("button", `Run ${failedCases.length} failed`);
      again.className = "run-failed";
      again.title = `Run case${failedCases.length === 1 ? "" : "s"} ${failedCases.join(", ")} again`;
      again.addEventListener("click", () => vscode.postMessage({ type: "run-failed" }));
      h.append(again);
    }
    // T1798: the failed cases' whole errors as text.
    // T2895: a modes table's notes are its levels' requirements, not errors.
    if (t.notesHeading === undefined && Array.isArray(t.notes) && t.notes.some((n) => typeof n === "string" && n !== "")) {
      const errs = el("button", "Copy errors");
      errs.className = "copy-errors";
      errs.title = "Copy each failed case's number and whole message";
      errs.addEventListener("click", () => vscode.postMessage({ type: "copy-errors", title: t.title }));
      h.append(errs);
    }
    root.append(h);
    const table = el("table");
    if (t.folded === true) {
      // T1632: a surface's strips, folded under the Strips table until
      // its heading is clicked (or a strip node opens it).
      h.classList.add("fold");
      table.classList.add("fold");
      setOpen(h, table, opened.has(t.title));
      folded += table.hidden ? 1 : 0;
      h.addEventListener("click", (e) => {
        if (e.target !== copy && e.target !== md) {
          setOpen(h, table, table.hidden);
        }
      });
      // T1647: a folded heading takes the keyboard focus; Enter or Space opens or folds it.
      h.tabIndex = 0;
      h.setAttribute("role", "button");
      h.addEventListener("keydown", (e) => {
        if (e.target === h && (e.key === "Enter" || e.key === " ")) {
          e.preventDefault();
          setOpen(h, table, table.hidden);
          vscode.postMessage({ type: "keyed", title: t.title, open: !table.hidden });
        }
      });
    }
    const head = el("tr");
    // T1727: text columns (a title, a failure) align left.
    const text = textColumns(t.rows, t.columns.length);
    t.columns.forEach((c, j) => {
      const th = el("th", c);
      th.classList.toggle("text", text[j]);
      // T1726: a sortable table sorts by a column on a click on its heading
      // (numbers high to low first, then low to high; rows without one last).
      if (t.sortable === true) {
        th.classList.add("sort");
        th.title = `Sort by ${c}`;
        th.addEventListener("click", () => {
          const again = sorts.get(t.title);
          sortTable(table, t, j, !(again?.column === c && again.descending), true);
        });
      }
      head.append(th);
    });
    if (t.animated === true) {
      head.append(el("th"));
    }
    table.append(head);
    t.rows.forEach((row, i) => {
      const tr = el("tr");
      // T1726: the row's own index, whatever order a sort shows it in.
      tr.dataset.row = String(i);
      // T1797: a failed case's whole error on hover.
      const note = Array.isArray(t.notes) ? t.notes[i] : null;
      if (typeof note === "string" && note !== "") {
        tr.title = note;
        tr.classList.add("noted");
      }
      row.forEach((cell, j) => {
        const td = el("td", cell);
        td.classList.toggle("text", text[j]);
        // T3662: a case's least margin leads to its strip.
        if (t.cellPick?.column === j && !["", "-"].includes(cell)) {
          td.replaceChildren(linkTo(cell, t.cellPick.note, () => pickRow(tr, t.title, i, j)));
        }
        // T1621: the change since the previous run of the case.
        const d = Array.isArray(t.diffs) ? t.diffs[i]?.[j] : undefined;
        if (typeof d === "string" && d !== "") {
          const span = el("span", d);
          span.className = "diff";
          td.append(span);
          differences += 1;
        }
        tr.append(td);
      });
      // T1640: a mode's row animates it in the 3D view.
      if (t.animated === true) {
        const b = el("button", "Animate");
        b.className = "animate";
        b.title = `Show the ${row[0]} mode's motion in the 3D view`;
        b.addEventListener("click", () => vscode.postMessage({ type: "animate", mode: i }));
        const td = el("td");
        td.append(b);
        tr.append(td);
      }
      // T1657: a click on a row marks it and tells the extension (a strip row outlines its strip in 3D).
      tr.addEventListener("click", (e) => {
        if (e.target.closest("a, button") === null) {
          pickRow(tr, t.title, i);
          // T1699: a Delta Cp row charts its strip under the table, T2671: a shear row its curve.
          if (Array.isArray(t.points?.[i])) {
            showChart(table, t, i);
          }
        }
      });
      table.append(tr);
    });
    // T1734: the numbers' range, below the rows whatever their order.
    if (Array.isArray(t.footer)) {
      const foot = el("tfoot");
      const tr = el("tr");
      tr.className = "range";
      tr.title = "The lowest and highest number of the solved cases";
      t.footer.forEach((cell, j) => {
        const td = el("td", cell);
        td.classList.toggle("text", text[j]);
        // T2739: the cases behind the numbers, marked by a click.
        const from = Array.isArray(t.footerRows) ? t.footerRows[j] : null;
        if (from) {
          td.title = `${from.note} (click to mark them)`;
          td.classList.add("cases");
          td.addEventListener("click", () => markRange(table, t.title, j, from));
        }
        tr.append(td);
      });
      foot.append(tr);
      table.append(foot);
    }
    root.append(table);
    // T1904: a line under the table (the modes table's missing names).
    if (typeof t.caption === "string" && t.caption !== "") {
      const p = el("p", t.caption);
      p.className = "caption";
      // T3662: the strip it names, picked as by a click on its row.
      const at = t.captionPick === undefined ? -1 : t.caption.indexOf(t.captionPick.text);
      if (at >= 0) {
        const { text: named, row } = t.captionPick;
        const a = linkTo(named, "Show this row", () => {
          scrollTo(t.title, row);
          vscode.postMessage({ type: "row", title: t.title, row });
        });
        p.replaceChildren(t.caption.slice(0, at), a, t.caption.slice(at + named.length));
      }
      root.append(p);
    }
    // T3903: the page that says what to do about it.
    if (t.more !== undefined) {
      const p = el("p");
      p.className = "caption";
      const a = el("a", t.more.text);
      a.href = t.more.url;
      p.append(a);
      root.append(p);
    }
    // T1996: the rows' notes (the modes' requirements), folded under the caption.
    const noted = notedLines(t);
    if (noted.length > 0) {
      const d = el("details");
      d.className = "noted-list";
      d.append(el("summary", t.notesHeading));
      const ul = el("ul");
      for (const line of noted) {
        ul.append(el("li", line));
      }
      d.append(ul);
      root.append(d);
    }
    // T1728: a table sorted before is sorted again (its column, if it still has it).
    const sorted = t.sortable === true ? sorts.get(t.title) : undefined;
    if (sorted !== undefined && t.columns.includes(sorted.column)) {
      sortTable(table, t, t.columns.indexOf(sorted.column), sorted.descending, false);
    }
    if (t.folded === true) {
      parent?.foldGroup.push([h, table]);
    } else {
      h.foldGroup = [];
      parent = h;
    }
    // T1637: a row of the Strips or modes table opens the table it names.
    if (Array.isArray(t.links)) {
      t.links.forEach((target, i) => {
        const td = table.querySelectorAll("tr")[i + 1]?.firstElementChild;
        if (typeof target === "string" && td) {
          // T1647: Enter follows the link and moves the focus to the table it opened.
          const go = (keyed) => {
            scrollTo(target);
            if (keyed) {
              [...document.querySelectorAll("h2")].find((x) => x.dataset.title === target)?.focus();
            }
          };
          td.replaceChildren(linkTo(td.textContent, `Show ${target}`, go));
        }
      });
    }
  }
  // T1637: Open all and Fold all on a table with folded tables under it.
  for (const h of root.querySelectorAll("h2")) {
    if (h.foldGroup?.length > 0) {
      for (const [label, open] of [
        ["Open all", true],
        ["Fold all", false],
      ]) {
        const b = el("button", label);
        b.className = open ? "open-all" : "fold-all";
        b.title = `${label} tables under ${h.dataset.title}`;
        b.addEventListener("click", () => setAll(h, open));
        h.append(b);
      }
    }
  }
  shown = r;
  chartLines = another ? [] : redrawnLines(charted.lines, charted.tables, r.tables, comparedRun());
  if (chartLines.length > 0) {
    // Under the table it was under, or the last line's when that one is gone.
    const under = r.tables.find((t) => t.title === charted.table) ?? r.tables.find((t) => t.title === chartLines.at(-1).table);
    const h = [...root.querySelectorAll("h2")].find((x) => x.dataset.title === under.title);
    renderChart(h.nextElementSibling, under.columns.length);
    chartTable = under.title;
  }
  const rows = applyFilter(false);
  const refocus =
    focusedTitle === null ? undefined : [...root.querySelectorAll("h2")].find((h) => h.dataset.title === focusedTitle);
  if (refocus !== undefined) {
    refocus.tabIndex = refocus.tabIndex >= 0 ? refocus.tabIndex : -1;
    refocus.focus({ preventScroll: true });
  }
  // T1672: or, when that table is gone, the nearest one before it.
  const heads = [...root.querySelectorAll("h2")];
  const now = heads.map((h) => h.dataset.title);
  // T1681: a table moved away from comes back to the top when it returns.
  const kept = keptTitle(top?.title ?? null, r.heading, displaced, top?.titles ?? [], now);
  displaced = kept.displaced;
  const keep = kept.keep;
  const again = heads.find((h) => keep !== null && h.dataset.title === keep);
  fitRoom();
  if (another) {
    window.scrollTo(0, 0);
  } else if (again !== undefined) {
    window.scrollBy(0, again.getBoundingClientRect().top - top.offset);
  }
  // T1646: the toolbar buttons shown, in order.
  const buttons = [...document.querySelectorAll("#actions button")].filter((b) => !b.hidden).map((b) => b.id);
  // T1729: copies and exports follow the sorted order (sent before "drawn").
  postOrders();
  vscode.postMessage({
    type: "drawn",
    drawing,
    heading: r.heading,
    tables: r.tables.length,
    differences,
    folded,
    buttons,
    rows,
    comparedWith: other,
    // T1675: the line naming the comparison, as shown.
    comparedText: compared.textContent,
    // T1669: the table at the top of the view before the redraw, and after.
    keptTop: top?.title ?? null,
    topTitle: topOfView(root)?.title ?? null,
    // T1664: where the focus is after the redraw.
    focusedTitle: refocus?.dataset.title ?? null,
    filterFocused: document.activeElement === filterBox,
    // T2907: the chart kept from the drawing before: its lines, and each one's compared run.
    charted: chartLines.map((l) => l.label),
    behind: chartLines.map((l) => l.was?.name ?? null),
    // T3903: the pages that the lines under the tables lead to.
    pages: [...root.querySelectorAll("p.caption a[href^='https:']")].map((a) => a.href),
  });
}

// T1681: the last time a redraw kept another table at the top ({from, to,
// heading}), or null.
let displaced = null;

// T1643: the results drawn last, for the filter box.
let shown;
const filterBox = document.getElementById("filter");
const filterNote = document.getElementById("filter-note");
// T2974: what the note says when a comparison has no row left to show.
const NO_CHANGES = "No row shown differs from the other run.";
// T2975: the table row (or, without a row, the table) asked for although the
// filter hides it: {title, row, results, filter, changes}. It shows until
// one of the last three changes.
let anyway = null;

/** T2975: the rows of the table titled `title` to show although `kept` leaves them out. */
function alsoShown(title, rows, kept) {
  if (anyway?.title !== title) {
    return [];
  }
  const asked = anyway.row === undefined ? [...Array(rows).keys()] : [anyway.row];
  return asked.filter((i) => !kept.has(i));
}

/**
 * T1643: hide the rows (and tables with no row left) that don't match the
 * filter box; save it with the results; with `report`, say how many rows
 * and tables show.
 */
function applyFilter(report) {
  if (shown === undefined) {
    return 0;
  }
  const filter = filterBox.value;
  // T2974: only the rows that differ, while a comparison shows.
  const changes = onlyChanged && shown.compared === true;
  if (anyway !== null && (anyway.results !== shown || anyway.filter !== filter || anyway.changes !== changes)) {
    anyway = null;
  }
  let rows = 0;
  let tables = 0;
  let marked = 0;
  const heads = [...document.querySelectorAll("#tables h2")];
  shown.tables.forEach((t, k) => {
    const h = heads[k];
    const differ = changes ? new Set(changedRows(t)) : null;
    const kept = shownRows(filter, t).filter((i) => differ === null || differ.has(i));
    const matching = new Set(kept);
    const keep = new Set([...kept, ...alsoShown(t.title, t.rows.length, matching)]);
    // T1699: the chart row (last, after a Delta Cp row click) is no table
    // row, nor is the range row (T1734).
    const trs = [...h.nextElementSibling.querySelectorAll("tr")]
      .slice(1)
      .filter((tr) => !tr.classList.contains("chart") && !tr.classList.contains("range"));
    // T1726: stripes in the order the rows show (a sorted table's own order).
    const striped = stripes(
      trs.length,
      trs.flatMap((tr, k) => (keep.has(Number(tr.dataset.row)) ? [k] : [])),
    );
    trs.forEach((tr, k) => {
      const i = Number(tr.dataset.row);
      tr.hidden = !keep.has(i);
      // T1650: stripes over the rows that show; the match marked in each name.
      tr.classList.toggle("alt", striped[k]);
      const td = tr.firstElementChild;
      const holder = td?.firstElementChild?.tagName === "A" ? td.firstElementChild : td;
      if (holder) {
        holder.dataset.name ??= holder.textContent;
        const parts = markedParts(holder.dataset.name, filter);
        holder.replaceChildren(...parts.map((p) => (p.match ? el("mark", p.text) : document.createTextNode(p.text))));
        marked += matching.has(i) && parts.some((p) => p.match) ? 1 : 0;
      }
    });
    // A table shows while any row of it does, and every table without a filter.
    const any = keep.size > 0 || (normalizedFilter(filter) === "" && !changes);
    h.classList.toggle("filtered", !any);
    h.nextElementSibling.classList.toggle("filtered", !any);
    rows += matching.size;
    tables += matching.size > 0 || (any && keep.size === 0) ? 1 : 0;
  });
  noteHidden();
  fitRoom();
  filterBox.hidden = shown.tables.length === 0;
  // T1707: the Pin item follows the box's text.
  showRecent();
  // T1661: a column condition whose column no table has says so (T1667:
  // and conditions past the most a filter holds).
  const unknown = unknownColumn(filter, shown.tables);
  const filterSays = filterNoteText(filter, shown.tables);
  const note = filterSays === "" && changes && rows === 0 ? NO_CHANGES : filterSays;
  filterNote.hidden = note === "";
  filterNote.textContent = note;
  saveState();
  if (report) {
    vscode.postMessage({ type: "filtered", filter, rows, tables, marked, unknownColumn: unknown, note, onlyChanged: changes });
  }
  return rows;
}

// T1668: the filters used last (newest first), and which one Up recalled
// (-1: none; `typed` holds the text typed before the first Up).
let recent = [];
// T1707: the pinned filters (first in the Recent dropdown, outside its limit).
let pinned = [];
// T1709: their labels, [filter, label] pairs.
let pinLabels = [];
let recallAt = -1;
let typed = "";
/** T1668: remember the box's text as used (Enter, leaving the box). */
function remember() {
  recent = rememberedFilters(recent, filterBox.value, pinned);
  saveState();
  showRecent();
}

// T1682: the Recent dropdown beside the box: picking a filter fills the box
// and filters; Clear recent empties the list (T1707: but for the pinned
// filters, listed first; Pin and Unpin act on the box's filter).
const recentBox = document.getElementById("recent");
let recentReported = "";
function showRecent() {
  const items = recentOptions(recent, pinned, filterBox.value, pinLabels);
  recentBox.replaceChildren(
    ...items
      .filter((o) => o.group === undefined)
      .slice(0, 1)
      .map(option),
    ...["pinned", "recent"]
      .map((g) => {
        const of = items.filter((o) => o.group === g);
        if (of.length === 0) {
          return null;
        }
        const group = el("optgroup");
        group.label = g === "pinned" ? "Pinned" : "Recent";
        group.append(...of.map(option));
        return group;
      })
      .filter((g) => g !== null),
    ...items
      .slice(1)
      .filter((o) => o.group === undefined)
      .map(option),
  );
  recentBox.value = "";
  recentBox.hidden = filterBox.hidden || items.length === 1;
  // Reported to the extension's tests when the filters listed change.
  const report = {
    type: "recent",
    items: items.filter((o) => o.group !== undefined).map((o) => o.label),
    pinned: [...pinned],
  };
  if (JSON.stringify(report) !== recentReported) {
    recentReported = JSON.stringify(report);
    vscode.postMessage(report);
  }
}
function option(o) {
  const opt = el("option", o.label);
  opt.value = o.value;
  opt.title = o.title ?? "";
  return opt;
}
recentBox.addEventListener("change", () => {
  const v = recentBox.value;
  if (v === CLEAR_RECENT) {
    recent = recent.filter((f) => pinned.includes(f));
    saveState();
    showRecent();
  } else if (v === PIN_FILTER || v === UNPIN_FILTER) {
    const f = filterBox.value.trim();
    pinned = v === PIN_FILTER ? pinnedFilters(pinned, f) : pinned.filter((x) => x !== f);
    pinLabels = pinLabels.filter(([x]) => pinned.includes(x));
    recent = limitedFilters(rememberedFilters(recent, f, pinned), pinned);
    saveState();
    showRecent();
  } else if (v === RENAME_PIN) {
    // T1709: the extension asks for the label and sends it back ("label-pin").
    const filter = filterBox.value.trim();
    recentBox.value = "";
    vscode.postMessage({
      type: "rename-pin",
      filter,
      label: pinLabels.find(([x]) => x === filter)?.[1] ?? "",
    });
  } else if (v !== "") {
    filterBox.value = v;
    recallAt = -1;
    applyFilter(true);
    remember();
  }
});
filterBox.addEventListener("input", () => {
  recallAt = -1;
  applyFilter(true);
});
filterBox.addEventListener("change", remember);
// T1652: keyboard shortcuts: Ctrl/Cmd+F focuses the filter box; Alt+Down
// and Alt+Up move the focus from table heading to table heading (those
// that show); each move reports the focused title.
function onKey(e) {
  // T1700: Escape (outside the filter box) clears the chart.
  if (e.key === "Escape" && e.target !== filterBox && chartLines.length > 0) {
    e.preventDefault();
    chartLines = [];
    chartTable = null;
    removeCharts();
    saveState();
    vscode.postMessage({ type: "chart", title: null, row: null, points: 0, lines: [], behind: [] });
    return;
  }
  if ((e.ctrlKey || e.metaKey) && !e.altKey && (e.key === "f" || e.key === "F")) {
    e.preventDefault();
    filterBox.focus();
    filterBox.select();
    vscode.postMessage({ type: "focused", title: null, filter: true });
    return;
  }
  if (e.altKey && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
    e.preventDefault();
    const heads = [...document.querySelectorAll("#tables h2")];
    const at = heads.indexOf(document.activeElement?.closest?.("h2") ?? null);
    const k = nextHeading(
      heads.map((h) => !h.classList.contains("filtered")),
      at,
      e.key === "ArrowDown" ? 1 : -1,
    );
    const h = heads[k];
    if (h !== undefined) {
      h.tabIndex = h.tabIndex >= 0 ? h.tabIndex : -1;
      h.focus();
      h.scrollIntoView({ block: "nearest" });
    }
    vscode.postMessage({ type: "focused", title: h?.dataset.title ?? null, filter: false });
    return;
  }
  // T1658: on a table heading, Alt+Left folds its table and Alt+Right
  // opens it (folded tables only); Home and End move to the first and last
  // heading that shows.
  const on = document.activeElement?.closest?.("#tables h2") ?? null;
  if (on === null) {
    return;
  }
  if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
    const table = on.nextElementSibling;
    if (on.classList.contains("fold") && table !== null) {
      e.preventDefault();
      setOpen(on, table, e.key === "ArrowRight");
      vscode.postMessage({ type: "keyed", title: on.dataset.title, open: !table.hidden });
    }
  } else if (!e.altKey && !e.ctrlKey && !e.metaKey && (e.key === "Home" || e.key === "End")) {
    e.preventDefault();
    const heads = [...document.querySelectorAll("#tables h2")];
    const h =
      heads[
        edgeHeading(
          heads.map((x) => !x.classList.contains("filtered")),
          e.key === "End",
        )
      ];
    if (h !== undefined) {
      h.tabIndex = h.tabIndex >= 0 ? h.tabIndex : -1;
      h.focus();
      h.scrollIntoView({ block: "nearest" });
    }
    vscode.postMessage({ type: "focused", title: h?.dataset.title ?? null, filter: false });
  }
}
document.addEventListener("keydown", onKey);

// T1650: Escape clears the box. T1668: Up and Down recall the recent
// filters.
filterBox.addEventListener("keydown", (e) => {
  if ((e.key === "ArrowUp" || e.key === "ArrowDown") && !e.altKey && !e.ctrlKey && !e.metaKey) {
    if (recallAt === -1) {
      typed = filterBox.value;
    }
    const r = recalled(recent, recallAt, e.key === "ArrowUp" ? 1 : -1, typed);
    if (r !== null) {
      e.preventDefault();
      recallAt = r.at;
      filterBox.value = r.filter;
      applyFilter(true);
    }
    return;
  }
  if (e.key === "Escape" && filterBox.value !== "") {
    e.preventDefault();
    filterBox.value = "";
    applyFilter(true);
  }
});

// T2836: the blank room under the last table, in pixels.
let room = 0;

/**
 * T2836: leave as much blank room after the last table as it takes to
 * scroll that table to the top of the view, and no more.
 */
function fitRoom() {
  const root = document.getElementById("tables");
  // T2927: and how wide a line beside the tables can be; a table that fits stays in view too.
  const wide = document.documentElement.clientWidth - 32;
  document.body.style.setProperty("--wide", `${wide}px`);
  const tables = [...root.querySelectorAll("table")].map((t) => [t, t.offsetWidth + (t.classList.contains("fold") ? 16 : 0) <= wide]);
  for (const [t, fits] of tables) {
    t.classList.toggle("fits", fits);
  }
  const view = document.documentElement.clientHeight;
  if (view === 0) {
    return;
  }
  const last = [...root.querySelectorAll("h2")].filter((h) => !h.classList.contains("filtered")).pop();
  if (last === undefined) {
    room = 0;
  } else {
    const end = root.getBoundingClientRect().bottom - room + parseFloat(getComputedStyle(document.body).paddingBottom);
    room = Math.max(0, Math.ceil(view - (end - last.getBoundingClientRect().top)));
  }
  root.style.setProperty("--room", `${room}px`);
}

/** T1669: the heading at the top of the view in `root` (its title and top edge), or null. */
function topOfView(root) {
  const heads = [...root.querySelectorAll("h2")].filter((h) => !h.classList.contains("filtered"));
  const tops = heads.map((h) => h.getBoundingClientRect().top);
  const k = topHeading(tops);
  // T1672: and every table's title, in order, to find the nearest one later.
  const titles = [...root.querySelectorAll("h2")].map((h) => h.dataset.title);
  return k < 0 ? null : { title: heads[k].dataset.title, offset: tops[k], titles };
}

// T1684: the difference mode of the comparison shown ("absolute" or "relative").
let differenceMode = "absolute";

// T2974: a comparison shows only the rows that differ.
let onlyChanged = false;
/** T2974: the "Only changes" button says what a click on it shows. */
function nameOnlyChanged() {
  document.getElementById("only-changed").textContent = onlyChanged ? "All rows" : "Only changes";
}

// T1700: the strips charted, {label, points}, oldest first; T1702: the
// title of the table that shows them, kept in the webview state.
let chartLines = [];
let chartTable = null;
// T1708: the chart's Delta Cp axis negative up.
let chartFlip = false;
// T3650: the pressures of both sides instead of Delta Cp, for the strips that have them.
let chartBoth = false;

/** T3650: the lines as the chart draws them, and whether negative is up (as pressure plots are read; Flip turns it). */
function drawnChart() {
  const both = chartBoth && hasSides(chartLines);
  return { both, lines: both ? sideLines(chartLines) : chartLines, flipped: chartFlip !== both };
}

/** T1699, T1700: the chart rows of every table, removed. */
function removeCharts() {
  hoverDot(null);
  for (const tr of document.querySelectorAll("tr.chart")) {
    tr.remove();
  }
}

/**
 * T1699: chart row `row` of table `t` (its points) in a last row of
 * `table`, so it folds with the table, and report it; T1700: with the
 * strips charted before (up to 4, from any Delta Cp table), one line each.
 */
function showChart(table, t, row) {
  chartLines = addedLine(chartLines, rowLine(t, row, comparedRun()));
  renderChart(table, t.columns.length);
  chartTable = t.title;
  saveState();
  vscode.postMessage({
    type: "chart",
    title: t.title,
    row,
    points: t.points[row].length,
    lines: chartLines.map((l) => l.label),
    behind: chartLines.map((l) => l.was?.name ?? null),
  });
}

/**
 * T3144: under the chart, the charted strips whose row the filter or Only
 * changes hides, each a button that shows the row until the next filter.
 */
function noteHidden() {
  const view = document.querySelector("tr.chart .view");
  view?.querySelector(".chart-hidden")?.remove();
  const table = (title) => [...document.querySelectorAll("h2")].find((x) => x.dataset.title === title)?.nextElementSibling;
  const isHidden = (l) => table(l.table)?.querySelector(`tr[data-row="${l.row}"]`)?.hidden === true;
  const hidden = chartLines.map((l, k) => ({ l, k })).filter(({ l }) => isHidden(l));
  if (!view || hidden.length === 0) {
    return;
  }
  const note = el("div", "Row hidden: ");
  note.className = "chart-hidden";
  for (const { l, k } of hidden) {
    const b = el("button", l.label);
    b.className = `line-${k}`;
    b.title = "Show this row until the filter changes";
    b.addEventListener("click", () => scrollTo(l.table, l.row));
    note.append(b);
  }
  view.append(note);
}

/** T2901: the case that the results `r` are compared with: "run case 2", "run case 2 of glider.avl". */
function comparedCase(r) {
  return `run case ${r.comparedWith}${typeof r.comparedFile === "string" ? ` of ${r.comparedFile}` : ""}`;
}

/** T2906: the run that the differences are from: "run case 2", "the pinned run", "the previous run". */
function comparedRun() {
  if (typeof shown.comparedWith === "number") {
    return `${comparedCase(shown)}${typeof shown.comparedAs === "string" ? `, ${shown.comparedAs}` : ""}`;
  }
  return shown.pinned === true ? "the pinned run" : "the previous run";
}

/** T3449: draws the chart on show again when the panel's width changed. */
let drawChart = () => {};

/** T3563, for tests: the chart as the page draws it, at a saved file's size. */
let shownChart = async () => "";

/** T1699, T1700: draw `chartLines` in the chart row of `table` (made if missing, spanning `columns`). */
function renderChart(table, columns) {
  let tr = table.querySelector("tr.chart");
  if (tr === null) {
    removeCharts();
    tr = el("tr");
    tr.className = "chart";
    const td = el("td");
    td.colSpan = columns;
    // T1704: a click on a dot opens its strip's row and picks the strip, as a row click does.
    td.addEventListener("click", (e) => {
      const circle = e.target.closest?.("circle");
      const g = circle?.closest("g[class^='line-']");
      const dot = g ? [...g.querySelectorAll("circle")].indexOf(circle) : -1;
      const to = g ? dotTarget(chartLines, Number(g.getAttribute("class").slice(5)), dot) : null;
      if (to !== null) {
        scrollTo(to.table, to.row);
        vscode.postMessage({ type: "row", title: to.table, row: to.row });
      }
    });
    // T1710: the dot under the mouse marks its vortex's cell, and its panel in the 3D view.
    td.addEventListener("mouseover", (e) => hoverDot(e.target.closest?.("circle") ?? null));
    td.addEventListener("mouseleave", () => hoverDot(null));
    tr.append(td);
    table.append(tr);
  }
  hoverDot(null);
  const { both, lines, flipped } = drawnChart();
  const title = chartTitle(lines, flipped);
  const { x, y } = chartAxes(lines);
  // T2927: in a box that stays in view when the page scrolls sideways.
  const box = el("div");
  box.className = "view";
  // T3563: under its buttons, which stay when it is drawn again.
  const plot = el("div");
  const drawAt = (size) => {
    plot.innerHTML = linesSvg(lines, title, size, flipped);
  };
  drawChart = () => {
    // Beside the body's and the row's paddings.
    const size = chartSize(document.documentElement.clientWidth - 52);
    if (plot.firstElementChild?.getAttribute("width") !== String(size.width)) {
      drawAt(size);
    }
  };
  shownChart = async () => {
    drawAt(undefined);
    const png = shownPicture(plot);
    drawChart();
    return png;
  };
  box.append(plot);
  drawChart();
  tr.firstChild.replaceChildren(box);
  // T1701: the charted numbers to the clipboard.
  const copy = el("button", "Copy data");
  copy.className = "chart-copy";
  copy.title = `Copy the charted ${x} and ${y} as tab-separated columns`;
  copy.addEventListener("click", () =>
    vscode.postMessage({
      type: "copy-chart",
      text: chartText(lines),
      lines: lines.length,
      rows: Math.max(0, ...lines.map((l) => l.points.length)),
    }),
  );
  // T1708: the Delta Cp axis negative up (as pressure plots are read), or back.
  const flip = el("button", "Flip");
  flip.className = "chart-flip";
  flip.title = `Draw ${y} negative up, or positive up again`;
  flip.setAttribute("aria-pressed", String(flipped));
  flip.addEventListener("click", () => {
    chartFlip = !chartFlip;
    renderChart(table, columns);
    saveState();
    vscode.postMessage({ type: "chart-flipped", flip: drawnChart().flipped });
  });
  // T3650: the pressures of the upper and the lower side, or Delta Cp again.
  const sides = el("button", "Both sides");
  sides.className = "chart-sides";
  sides.title = "Draw the pressures of the upper and the lower side, suction up, or Delta Cp again";
  sides.hidden = !hasSides(chartLines);
  sides.setAttribute("aria-pressed", String(both));
  sides.addEventListener("click", () => {
    chartBoth = !chartBoth;
    renderChart(table, columns);
    saveState();
    const now = drawnChart();
    vscode.postMessage({ type: "chart-sides", both: now.both, lines: now.lines.map((l) => l.label) });
  });
  // T1736, T2883: the chart as an SVG or PNG file, in the panel's colours.
  const save = el("button", "Save chart");
  save.className = "chart-save";
  const kind = { "Delta Cp": "delta-cp", "flow deg": "downwash" }[y] ?? y.split(" ")[0].toLowerCase();
  save.title = `Save the chart as an SVG or PNG file (NAME-case-N.${kind}.svg)`;
  // T2872: with the run's heading, as the plot panels' files have.
  const svg = () =>
    chartFile(lines, document.getElementById("heading").textContent, title, themeColours(), undefined, flipped);
  save.addEventListener("click", async () => {
    const text = svg();
    vscode.postMessage({ type: "save-chart", kind, svg: text, png: await pngOf(text) });
  });
  // T2884: the picture on the clipboard.
  const copyPng = el("button", "Copy picture");
  copyPng.className = "chart-copy-picture";
  copyPng.title = COPY_TITLE;
  copyPng.addEventListener("click", async () =>
    vscode.postMessage(await copyPicture(await pngOf(svg()), copyPng)),
  );
  // T2740: the same text on the clipboard.
  const copySvg = el("button", "Copy SVG");
  copySvg.className = "chart-copy-svg";
  copySvg.title = "Copy the chart as SVG text, for pasting into Inkscape or a document";
  copySvg.addEventListener("click", () => vscode.postMessage({ type: "copy-chart-svg", svg: svg() }));
  box.prepend(copy, flip, sides, save, copyPng, copySvg);
  noteHidden();
}

/** T1729: tell the extension the sorted tables' row orders. */
function postOrders() {
  vscode.postMessage({ type: "orders", orders: Object.fromEntries(orders) });
}

/**
 * T1726: sort `table` (of table `t`) by column `column`, `descending` or
 * not (a click: descending first, then each click reverses); T1728:
 * remembered in the panel state, and with `report` told to the extension.
 */
function sortTable(table, t, column, descending, report) {
  sorts.set(t.title, { column: t.columns[column], descending });
  table.dataset.sortColumn = String(column);
  table.dataset.sortOrder = descending ? "descending" : "ascending";
  const ths = [...table.querySelectorAll("th")];
  ths.forEach((th, j) => {
    th.textContent = t.columns[j] + (j === column ? (descending ? " \u25BC" : " \u25B2") : "");
    th.setAttribute("aria-sort", j === column ? table.dataset.sortOrder : "none");
  });
  const trs = [...table.querySelectorAll("tr[data-row]")];
  const byRow = new Map(trs.map((tr) => [Number(tr.dataset.row), tr]));
  const order = sortOrder(t.rows, column, descending);
  orders.set(t.title, order);
  for (const i of order) {
    table.append(byRow.get(i));
  }
  // The chart row, if any, stays last; the filter's stripes follow the new order.
  const chart = table.querySelector("tr.chart");
  if (chart) {
    table.append(chart);
  }
  if (report) {
    applyFilter();
    postOrders();
    vscode.postMessage({ type: "sorted", title: t.title, column: t.columns[column], descending, order });
  }
}

/**
 * T2739: mark the rows of `table` (titled `title`) that hold the lowest and
 * highest number of column `column`, and no other, and report which. T2745:
 * the style sheet puts ▼ beside the lowest numbers and ▲ beside the highest,
 * outside the cells' text, which stays the number.
 */
function markRange(table, title, column, { low, high }) {
  unpick();
  for (const [rows, end] of [
    [low, "lowest"],
    [high, "highest"],
  ]) {
    for (const i of rows) {
      const tr = table.querySelector(`tr[data-row="${i}"]`);
      tr?.classList.add("picked");
      tr?.cells[column]?.classList.add(end);
    }
  }
  vscode.postMessage({ type: "marked", title, column, low, high });
}

/** T1657: no row is marked, T2745: and no number as lowest or highest. */
function unpick() {
  for (const r of document.querySelectorAll("tr.picked")) {
    r.classList.remove("picked");
  }
  for (const td of document.querySelectorAll("td.lowest, td.highest")) {
    td.classList.remove("lowest", "highest");
  }
}

/** T1657: mark row `tr` (row `row` of the table titled `title`) and report the click, T3662: on its cell `column`. */
function pickRow(tr, title, row, column) {
  unpick();
  tr.classList.add("picked");
  vscode.postMessage({ type: "row", title, row, ...(column === undefined ? {} : { column }) });
}

/**
 * T136: show the table titled `title` (T1626: and mark its row `row`, until
 * the next scroll), opening it if folded (T1632), and report back.
 */
function scrollTo(title, row) {
  const h = [...document.querySelectorAll("h2")].find((x) => x.dataset.title === title);
  unpick();
  const table = h?.nextElementSibling;
  const unfolded = h !== undefined && table?.hidden === true;
  if (unfolded) {
    setOpen(h, table, true);
    fitRoom();
  }
  const tr = typeof row === "number" ? (table?.querySelector(`tr[data-row="${row}"]`) ?? undefined) : undefined;
  // T2975: what the filter or Only changes hides shows until the next filter.
  const hidden = tr === undefined ? h?.classList.contains("filtered") === true : tr.hidden;
  if (hidden) {
    const changes = onlyChanged && shown.compared === true;
    anyway = { title, row: tr === undefined ? undefined : row, results: shown, filter: filterBox.value, changes };
    applyFilter(false);
  }
  if (tr !== undefined) {
    tr.classList.add("picked");
    // T2926: down to the row only, not sideways along a table wider than the panel.
    const left = window.scrollX;
    tr.scrollIntoView({ block: "center" });
    window.scrollTo(left, window.scrollY);
  } else {
    h?.scrollIntoView({ block: "start" });
  }
  const found = h !== undefined && (typeof row !== "number" || tr !== undefined);
  const shownAnyway = hidden ? { anyway: true } : {};
  vscode.postMessage({ type: "scrolled", title, found, unfolded, ...(typeof row === "number" ? { row } : {}), ...shownAnyway });
}

/** T1710: the cell of the chart's dot under the mouse, marked; `{title, row, column}`, or null for no dot. */
let hoveredDot = null;
function hoverDot(circle) {
  const g = circle?.closest("g[class^='line-']");
  const line = g ? Number(g.getAttribute("class").slice(5)) : -1;
  const dot = g ? dotVortex(drawnChart().lines[line], [...g.querySelectorAll("circle")].indexOf(circle)) : -1;
  const to = dotTarget(chartLines, line, dot);
  let cell = null;
  if (to !== null) {
    const h = [...document.querySelectorAll("h2")].find((x) => x.dataset.title === to.table);
    const tr = h?.nextElementSibling?.querySelector(`tr[data-row="${to.row}"]`);
    const cells = [...(tr?.children ?? [])];
    // A cell's own text, without a comparison's difference after it.
    const texts = cells.map((td) => td.firstChild?.textContent ?? "");
    const column = to.column ?? dotColumn(texts, dot);
    if (column >= 0) {
      cell = { title: to.table, row: to.row, column, td: cells[column] };
    }
  }
  if (hoveredDot?.td === cell?.td) {
    return;
  }
  hoveredDot?.td.classList.remove("under-dot");
  cell?.td.classList.add("under-dot");
  hoveredDot = cell;
  const at = cell === null ? null : { title: cell.title, row: cell.row, column: cell.column };
  vscode.postMessage({ type: "dot", at });
}

/**
 * T2880: tell the extension which row the mouse is on, as {title, row}, when
 * it comes on another one, and null when it is on none. While it is still
 * on its way down to the cell, so that a chart's dot is told after it.
 */
let toldRow = null;
function tellRow(tr) {
  const title = tr?.closest("table").previousElementSibling?.dataset.title;
  const at = title === undefined ? null : { title, row: Number(tr.dataset.row) };
  if (at?.title !== toldRow?.title || at?.row !== toldRow?.row) {
    toldRow = at;
    vscode.postMessage({ type: "row-under", at });
  }
}
document
  .getElementById("tables")
  .addEventListener("mouseover", (e) => tellRow(e.target.closest?.("tr[data-row]") ?? null), true);
document.getElementById("tables").addEventListener("mouseleave", () => tellRow(null));

/** T2874: outline row `at` ({title, row}) while the mouse is on its strip in the Trefftz plot, or none (null). */
function markUnder(at) {
  for (const r of document.querySelectorAll("tr.under-dot")) {
    r.classList.remove("under-dot");
  }
  const h = at && [...document.querySelectorAll("h2")].find((x) => x.dataset.title === at.title);
  const tr = h?.nextElementSibling?.querySelector(`tr[data-row="${at.row}"]`);
  tr?.classList.add("under-dot");
  vscode.postMessage({ type: "under", at: tr ? at : null });
}

/** T1637: open or fold every folded table under heading `h`'s table; report how many are folded. */
function setAll(h, open) {
  for (const [fh, ft] of h.foldGroup ?? []) {
    setOpen(fh, ft, open);
  }
  vscode.postMessage({
    type: "folds",
    title: h.dataset.title,
    folded: document.querySelectorAll("table.fold[hidden]").length,
  });
}

document.getElementById("export").addEventListener("click", () => vscode.postMessage({ type: "export" }));
document.getElementById("back").addEventListener("click", () => vscode.postMessage({ type: "back" }));
document.getElementById("report").addEventListener("click", () => vscode.postMessage({ type: "report" }));
document.getElementById("save-report").addEventListener("click", () => vscode.postMessage({ type: "save-report" }));
document.getElementById("save-modes").addEventListener("click", () => vscode.postMessage({ type: "save-modes" }));
document.getElementById("save-json").addEventListener("click", () => vscode.postMessage({ type: "save-json" }));
document.getElementById("open-json").addEventListener("click", () => vscode.postMessage({ type: "open-json" }));
document.getElementById("clear").addEventListener("click", () => vscode.postMessage({ type: "clear" }));
document.getElementById("trefftz").addEventListener("click", () => vscode.postMessage({ type: "trefftz" }));
document
  .getElementById("diff-mode")
  .addEventListener("click", (e) =>
    vscode.postMessage({ type: "difference-mode", mode: e.currentTarget.dataset.mode }),
  );
document.getElementById("only-changed").addEventListener("click", () => {
  onlyChanged = !onlyChanged;
  nameOnlyChanged();
  applyFilter(true);
});
document.getElementById("pin").addEventListener("click", () => vscode.postMessage({ type: "pin" }));
document.getElementById("compare").addEventListener("click", () => vscode.postMessage({ type: "compare" }));
// T1652: the ? button shows the keyboard shortcuts.
document.getElementById("keys").addEventListener("click", () => {
  const help = document.getElementById("keys-help");
  help.hidden = !help.hidden;
  document.getElementById("keys").setAttribute("aria-expanded", String(!help.hidden));
});

window.addEventListener("message", (e) => {
  if (e.data?.type === "results") {
    // T1684: the difference mode of a comparison shown.
    differenceMode = e.data.differences === "relative" ? "relative" : "absolute";
    // T3504: the same file under a new name keeps its place.
    if (typeof e.data.was === "string" && shown?.file === e.data.was) {
      shown = { ...shown, file: e.data.results.file };
    }
    drawing = e.data.drawing;
    draw(e.data.results);
    // T1724: a run picked in the All cases table can go back to it.
    document.getElementById("back").hidden = e.data.back !== true;
  } else if (e.data?.type === "shown") {
    const sized = sizedAgain();
    void shownChart().then((png) => vscode.postMessage({ type: "shown", png, sized }));
  } else if (e.data?.type === "press") {
    // T1620: the extension's tests press a button the way a click does.
    const b = [
      "export",
      "report",
      "save-report",
      "save-json",
      "open-json",
      "save-modes",
      "clear",
      "trefftz",
      "pin",
      "compare",
      "diff-mode",
      "only-changed",
      "back",
    ].includes(e.data.button)
      ? document.getElementById(e.data.button)
      : ["chart-copy", "chart-flip", "chart-sides", "chart-save", "chart-copy-picture", "chart-copy-svg", "alone"].includes(e.data.button)
        ? document.querySelector(`button.${e.data.button}`)
        : e.data.button === "chart-hidden"
          ? // T3144: (row: which of them, from 0).
            document.querySelectorAll(".chart-hidden button")[e.data.row]
        : e.data.button === "sort"
          ? // T1729: a sortable table's column heading (row: the column, from 0).
            [...document.querySelectorAll("h2")]
              .find((x) => x.dataset.title === e.data.title)
              ?.nextElementSibling?.querySelectorAll("th")[e.data.row]
          : ["link", "animate"].includes(e.data.button)
            ? [...document.querySelectorAll("h2")]
                .find((x) => x.dataset.title === e.data.title)
                ?.nextElementSibling?.querySelectorAll("tr")
                [e.data.row + 1]?.querySelector(e.data.button === "link" ? "a" : "button.animate")
            : [...document.querySelectorAll("h2")]
                .find((x) => x.dataset.title === e.data.title)
                ?.querySelector(`button.${e.data.button}`);
    b?.click();
  } else if (e.data?.type === "key") {
    // T1647: the extension's tests press a key on a table's heading, or
    // (with a row) on that row's link.
    if (e.data.title === undefined || e.data.title === null) {
      // T1652: a shortcut, pressed wherever the focus is.
      const [mod, key] = String(e.data.key).includes("+") ? String(e.data.key).split("+") : ["", String(e.data.key)];
      (document.activeElement ?? document.body).dispatchEvent(
        new KeyboardEvent("keydown", {
          key,
          ctrlKey: mod === "Ctrl",
          altKey: mod === "Alt",
          bubbles: true,
          cancelable: true,
        }),
      );
      return;
    }
    const h = [...document.querySelectorAll("h2")].find((x) => x.dataset.title === e.data.title);
    const at =
      typeof e.data.row === "number"
        ? h?.nextElementSibling?.querySelectorAll("tr")[e.data.row + 1]?.querySelector("a")
        : h;
    at?.focus();
    // T1658: "Alt+ArrowLeft" presses ArrowLeft with Alt.
    const [mod, key] = String(e.data.key).includes("+") ? String(e.data.key).split("+") : ["", String(e.data.key)];
    at?.dispatchEvent(
      new KeyboardEvent("keydown", {
        key,
        altKey: mod === "Alt",
        ctrlKey: mod === "Ctrl",
        bubbles: true,
        cancelable: true,
      }),
    );
  } else if (e.data?.type === "filter") {
    // T1643: the extension's tests type into the filter box.
    if (e.data.key === "Escape") {
      filterBox.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    } else {
      filterBox.value = String(e.data.text ?? "");
      recallAt = -1;
      applyFilter(true);
      // T1668: typed text counts as used, as Enter would.
      remember();
    }
  } else if (e.data?.type === "click-dot") {
    // T1704: the extension's tests click dot `dot` of chart line `line`.
    const dot = document.querySelectorAll(`tr.chart g.line-${Number(e.data.line)} circle`)[Number(e.data.dot)];
    dot?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  } else if (e.data?.type === "hover-dot") {
    // T1710: the extension's tests put the mouse on a dot, or (line -1) take it away.
    const dot = document.querySelectorAll(`tr.chart g.line-${Number(e.data.line)} circle`)[Number(e.data.dot)];
    (dot ?? document.querySelector("tr.chart td"))?.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
  } else if (e.data?.type === "hover-row") {
    // T2880: the extension's tests put the mouse on a row, or (row -1) take it away.
    const h = [...document.querySelectorAll("h2")].find((x) => x.dataset.title === e.data.title);
    const td = h?.nextElementSibling?.querySelector(`tr[data-row="${e.data.row}"] td`);
    (td ?? document.getElementById("tables")).dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
  } else if (e.data?.type === "under") {
    markUnder(e.data.at);
  } else if (e.data?.type === "label-pin") {
    // T1709: unpinned meanwhile, there is nothing to label.
    if (pinned.includes(e.data.filter)) {
      pinLabels = labelledPins(pinLabels, e.data.filter, e.data.label);
      saveState();
      showRecent();
    }
  } else if (e.data?.type === "pick-recent") {
    // T1682: the extension's tests pick an item of the Recent dropdown.
    recentBox.value = String(e.data.value);
    recentBox.dispatchEvent(new Event("change"));
  } else if (e.data?.type === "click-row") {
    // T1657: the extension's tests click a table row the way the mouse does.
    const h = [...document.querySelectorAll("h2")].find((x) => x.dataset.title === e.data.title);
    const tr = h?.nextElementSibling?.querySelector(`tr[data-row="${Number(e.data.row)}"]`) ?? undefined;
    if (tr === undefined) {
      vscode.postMessage({ type: "row", title: String(e.data.title), row: null });
    } else if (typeof e.data.column === "number") {
      (tr.cells[e.data.column].querySelector("a") ?? tr.cells[e.data.column]).click();
    } else {
      tr.click();
    }
  } else if (e.data?.type === "click-caption") {
    // T3662: the extension's tests click the strip that a table's caption names.
    const h = [...document.querySelectorAll("h2")].find((x) => x.dataset.title === e.data.title);
    h?.nextElementSibling?.nextElementSibling?.querySelector("a")?.click();
  } else if (e.data?.type === "click-range") {
    // T2745: the extension's tests click a cell of the range row.
    const h = [...document.querySelectorAll("h2")].find((x) => x.dataset.title === e.data.title);
    h?.nextElementSibling?.querySelector("tr.range")?.cells[Number(e.data.column)]?.click();
  } else if (e.data?.type === "scroll") {
    scrollTo(e.data.title, e.data.row);
  } else if (e.data?.type === "view") {
    // T2836: where the extension's tests see the page: how far down it is,
    // how much further it goes, and the last table's top edge.
    const last = [...document.querySelectorAll("#tables h2")].filter((h) => !h.classList.contains("filtered")).pop();
    const page = document.scrollingElement;
    if (typeof e.data.left === "number") {
      page.scrollLeft = e.data.left;
    }
    vscode.postMessage({
      type: "view",
      down: page.scrollTop,
      left: page.scrollLeft,
      right: page.scrollWidth - page.clientWidth,
      edges: [...document.querySelectorAll("body > :not(#tables, script), #tables > :not(table), #tables > table.fits")]
        .map((x) => x.getBoundingClientRect())
        .filter((b) => b.width > 0)
        .map((b) => [b.left, b.right]),
      firsts: [...document.querySelectorAll("#tables > table:not(.fits)")]
        .map((t) => t.rows[1]?.cells[0].getBoundingClientRect())
        .filter((b) => b !== undefined && b.width > 0)
        .map((b) => b.left),
      // T2745: the marked numbers: row, column, the mark drawn beside it and the cell's own text.
      marks: [...document.querySelectorAll("#tables tr[data-row] td")]
        .map((td) => ({ td, mark: getComputedStyle(td, "::before").content }))
        .filter(({ mark }) => mark !== "none" && mark !== "normal")
        .map(({ td, mark }) => [Number(td.parentElement.dataset.row), td.cellIndex, mark, td.textContent]),
      further: page.scrollHeight - page.clientHeight - page.scrollTop,
      lastTitle: last?.dataset.title ?? null,
      lastTop: last?.getBoundingClientRect().top ?? null,
      // T2975: the rows that can be seen, as [table, row].
      seen: [...document.querySelectorAll("#tables tr[data-row]")]
        .filter((tr) => tr.getBoundingClientRect().height > 0)
        .map((tr) => [tr.closest("table").previousElementSibling.dataset.title, Number(tr.dataset.row)]),
      // T3144: the charted strips named as hidden under the chart.
      unseen: [...document.querySelectorAll(".chart-hidden button")].map((b) => b.textContent),
    });
  }
});
// T2836: folding, filtering, sorting, a chart or another panel size changes the room.
new ResizeObserver(fitRoom).observe(document.getElementById("tables"));
window.addEventListener("resize", fitRoom);
window.addEventListener("resize", () => drawChart());
// T131: after a reload, draw the tables this panel last showed.
const saved = restoredResults(vscode.getState());
const was = restoredRun(vscode.getState());
const all = restoredAllCases(vscode.getState());
filterBox.value = restoredFilter(vscode.getState());
pinned = restoredPinned(vscode.getState());
pinLabels = restoredLabels(vscode.getState());
recent = restoredRecent(vscode.getState());
showRecent();
for (const t of restoredOpened(vscode.getState())) {
  opened.add(t);
}
// T1702: read before drawing, which saves the state again.
const chart = restoredChart(vscode.getState());
// T1728: the sorted tables, sorted again when drawn.
for (const x of restoredSorts(vscode.getState())) {
  sorts.set(x.table, { column: x.column, descending: x.descending });
}
// T1706: the Percent/Absolute button reads as before the reload.
differenceMode = restoredDifferences(vscode.getState());
onlyChanged = restoredOnlyChanged(vscode.getState());
if (saved !== null) {
  // T2893: nothing is being solved after a reload.
  draw({ ...saved, comparing: undefined });
  // T1702: the chart, back in its table.
  const chartHead = [...document.querySelectorAll("#tables h2")].find((x) => x.dataset.title === chart?.table);
  const chartOf = saved.tables.find((x) => x.title === chart?.table);
  if (chart !== null && chartHead?.nextElementSibling && chartOf !== undefined) {
    chartLines = chart.lines;
    chartTable = chart.table;
    chartFlip = chart.flip === true;
    chartBoth = chart.both === true;
    renderChart(chartHead.nextElementSibling, chartOf.columns.length);
    saveState();
  }
  // T1685: back to the table that was at the top.
  const top = restoredTop(vscode.getState());
  const h = [...document.querySelectorAll("#tables h2")].find((x) => x.dataset.title === top);
  if (h !== undefined) {
    window.scrollBy(0, h.getBoundingClientRect().top);
  }
}
// T1685: the table at the top is saved as the view scrolls (once a frame).
let scrollSave = false;
window.addEventListener("scroll", () => {
  if (!scrollSave) {
    scrollSave = true;
    requestAnimationFrame(() => {
      scrollSave = false;
      saveState();
    });
  }
});
vscode.postMessage({ type: "ready", was, all });
