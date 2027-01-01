// T2845, T2846: the root locus panel's page: draws every run case's roots
// (media/roots-view.js) with the cases' parameters above them, a mode's
// numbers beside the mouse, limits, an eigenvalue file laid over them and a
// click that selects a root.

import { nearest } from "./plot-frame.js";
import { coresNote, inertiaNotes, massNote, zeroNotes } from "./numbers.js";
import { Notes } from "./plot-notes.js";
import {
  answerShown,
  copyPicture,
  COPY_TITLE,
  follow,
  placeOf,
  pngOf,
  roomFor,
  shadeHidden,
  showTip,
  themeColours,
  toolbar,
} from "./plot-page.js";
import { Zoom } from "./plot-zoom.js";
import { renamedMessage } from "./renamed.js";
import {
  LOWER,
  PARAMETERS,
  STATES,
  SWEEPS,
  caseColour,
  firstRange,
  rootAxes,
  rootCases,
  sweepCurves,
} from "./roots.js";
import {
  curveLines,
  curveText,
  curvesCsv,
  levelLines,
  parameterText,
  rootLines,
  rootsFile,
  rootsSvg,
} from "./roots-view.js";
import { typedAxis } from "./trefftz.js";

const vscode = acquireVsCodeApi();
const element = (id) => document.getElementById(id);
const [heading, note, plot] = ["heading", "note", "plot"].map(element);

/** The page's state, kept over a reload. */
const saved = vscode.getState() ?? {};
let message = saved.message ?? null;
let limits = { x: "auto", y: "auto", ...saved.limits };
/** The eigenvalue file laid over the plot: `{name, roots}`, or null. */
let overlay = saved.overlay ?? null;
let overlayError = "";
/** T3285: the sweep asked for, `{what, case, control, state, washout, servo, range}` (what: SWEEPS' key; T3166: and `each`, to trim every speed again), or null, and the server's answer. */
let wanted = saved.wanted ?? null;
let locus = saved.locus ?? null;
/** T3290: what the plot under the curves draws (a key of LOWER, "" none). */
let lower = saved.lower ?? "";
/** What the answer draws (sweepCurves), or null. */
let curves = null;
/** The root clicked: `{case, root}` from 0. */
let selected = null;
let cases = [];
let axes = null;
let size = null;
let points = [];
let dots = [];
/** T2910: where the plot's axes are and what they span (null: no plot). */
let area = null;

const { buttons, add } = toolbar();
add(
  "options",
  "overlay",
  "Overlay file...",
  "Lay the roots of an eigenvalue file (AVL's W, or volar modes) over the plot, or take them off",
  () => {
    if (overlay === null) {
      vscode.postMessage({ type: "overlay" });
    } else {
      overlay = null;
      draw();
    }
  },
);
add(
  "options",
  "animate",
  "Animate",
  "Show the selected mode's motion in the 3D view (click a root to select it)",
  () => {
    const c = cases[selected.case];
    vscode.postMessage({
      type: "animate",
      run: message.result.cases.find((r) => r.case === c.case),
      mode: c.roots[selected.root].mode,
    });
  },
);
add("options", "again", "Run again", "Find every run case's roots again, after an edit", () =>
  vscode.postMessage({ type: "again" }),
);
// T3298: for the cases that only another one keeps from trimming.
add(
  "options",
  "alone",
  "Take each case by itself",
  "Find each run case's roots from a session of its own, as volar modes --fresh does, so that a case without a trim spoils no other; again for one session of all, as AVL's",
  () => vscode.postMessage({ type: "alone" }),
);
/** The heading, with (T2902) the runs that the thin lines join. */
const headingText = () =>
  `${message.heading}${message.moved ? `. Thin lines: case ${message.moved.case} from ${message.moved.label} (small circles)` : ""}${curveText(curves)}`;
/** The plot with its parameters as an SVG file. */
const svgNow = () =>
  rootsFile(
    cases,
    size,
    axes,
    { overlay: overlay?.roots, selected, notes: notes.visible, moved: message.moved, curves, lower },
    headingText(),
    themeColours(),
  );
add("options", "svg", "Save plot", "Save the plot with its parameters as an SVG or PNG file", async () => {
  const svg = svgNow();
  vscode.postMessage({ type: "save", svg, png: await pngOf(svg) });
});
const copyButton = add("options", "copy", "Copy picture", COPY_TITLE, async () => {
  vscode.postMessage(await copyPicture(await pngOf(svgNow()), copyButton));
});
/** The boxes of what a damper's loop has in it besides the gain: a washout filter's and a servo's time constant. */
const LAGS = ["washout", "servo"];
/** T3286: the sweep of the curves on show, as the server takes it. */
const sweepOf = (w) => ({
  case: w.case,
  sweep: {
    ...SWEEPS.find(([key]) => key === w.what)[2],
    range: w.range,
    ...(w.what === "loop" ? { control: w.control, state: w.state } : {}),
    // T3347, T3365: no filter or servo in an empty box, and in a sweep kept from before there was one.
    ...Object.fromEntries(LAGS.filter((key) => w.what === "loop" && (w[key] ?? "") !== "").map((key) => [key, w[key]])),
    // T3294: the command finds no crossings where each speed has its own trim.
    ...(w.each === true && canTrimEach(w) ? { trimEach: true } : { crossings: true }),
  },
});
/** T3166: whether each value of sweep `w` can be trimmed again: a speed, with the section polars that the runs take. */
const canTrimEach = (w) => message?.polars === true && ["speed", "level"].includes(w?.what);
add(
  "options",
  "eig",
  "Save eigenvalue file",
  "Save the roots as AVL's eigenvalue file (the curves' roots with a sweep, each value a run case of its own): Overlay file... lays it over another plot, and so does the D of AVL's MODE menu",
  () => vscode.postMessage({ type: "eig", ...(curves === null ? {} : sweepOf(locus.wanted)) }),
);
add(
  "options",
  "csv",
  "Save CSV",
  "Save the sweep's curves as a table for a spreadsheet: each mode's sigma, omega, natural frequency and damping ratio at each value",
  () => vscode.postMessage({ type: "csv", case: curves.case, text: curvesCsv(curves) }),
);
/** T2887: the notes on each file's plot. */
const notes = new Notes(
  plot,
  add,
  saved.notes,
  () => {
    keep();
    vscode.postMessage({ type: "notes", notes: notes.list });
  },
  () => area,
);
const keep = () => vscode.setState({ message, limits, overlay, notes: notes.all, wanted, locus, lower });
const boxes = { x: element("x"), y: element("y") };
for (const [name, box] of Object.entries(boxes)) {
  box.addEventListener("change", () => {
    limits = { ...limits, [name]: box.value.trim() || "auto" };
    draw();
  });
}

/** T3285: the sweep's boxes. */
const sweepBoxes = Object.fromEntries(
  ["what", "case", "control", "state", ...LAGS, "range"].map((name) => [name, element(`sweep-${name}`)]),
);
/** T3166: the box to trim every speed again. */
const each = element("sweep-each");
/** T3290: what the plot under the curves draws. */
const under = element("sweep-lower");
const fill = (select, options, value) => {
  select.replaceChildren(
    ...options.map(([key, label]) => {
      const o = document.createElement("option");
      [o.value, o.textContent] = [key, label];
      return o;
    }),
  );
  select.value = value;
};
/** Shows the sweep wanted in its boxes, with those that it has no use for hidden. */
function showSweep() {
  const controls = message?.controls ?? [];
  const kinds = SWEEPS.filter(([key]) => key !== "loop" || controls.length > 0);
  const solved = cases.filter((c) => c.roots.length > 0);
  element("sweep").hidden = solved.length === 0;
  fill(sweepBoxes.what, [["", "nothing"], ...kinds], wanted?.what ?? "");
  fill(
    sweepBoxes.case,
    solved.map((c) => [String(c.case), String(c.case)]),
    String(wanted?.case ?? ""),
  );
  fill(
    sweepBoxes.control,
    controls.map((c) => [c, c]),
    wanted?.control ?? "",
  );
  fill(sweepBoxes.state, STATES, wanted?.state ?? "");
  for (const name of [...LAGS, "range"]) {
    if (document.activeElement !== sweepBoxes[name] || wanted === null) {
      sweepBoxes[name].value = wanted?.[name] ?? "";
    }
  }
  fill(under, [["", "nothing"], ...LOWER], lower);
  under.parentElement.hidden = wanted === null;
  each.checked = wanted?.each === true;
  each.parentElement.hidden = !canTrimEach(wanted);
  for (const [name, box] of Object.entries(sweepBoxes)) {
    box.parentElement.hidden =
      name !== "what" && (wanted === null || (wanted.what !== "loop" && ["control", "state", ...LAGS].includes(name)));
  }
}
/** Asks for the curves of the sweep wanted; what is drawn stays until they come. */
function askSweep() {
  if (wanted === null) {
    locus = null;
  } else {
    vscode.postMessage({ type: "sweep", wanted, ...sweepOf(wanted) });
  }
  draw();
}
/** Sweep `what` of case `n` with what it begins with. */
const sweepFrom = (what, n) => ({
  what,
  case: n,
  control: message.controls.find((c) => /^elev/i.test(c)) ?? message.controls[0] ?? "",
  state: "q",
  washout: "",
  servo: "",
  range: firstRange(
    what,
    cases.find((c) => c.case === n),
    message.cref,
  ),
});
under.addEventListener("change", () => {
  lower = under.value;
  draw();
});
each.addEventListener("change", () => {
  wanted = { ...wanted, each: each.checked };
  askSweep();
});
for (const [name, box] of Object.entries(sweepBoxes)) {
  box.addEventListener("change", () => {
    if (name === "what") {
      const n = wanted?.case ?? cases.find((c) => c.roots.length > 0).case;
      wanted = box.value === "" ? null : sweepFrom(box.value, n);
    } else {
      wanted = { ...wanted, [name]: name === "case" ? Number(box.value) : box.value.trim() };
    }
    // The first range is about the case's own speed, mass or center of gravity; an emptied box takes it again.
    if (wanted !== null && (wanted.range === "" || (name === "case" && wanted.what !== "loop"))) {
      wanted.range = firstRange(
        wanted.what,
        cases.find((c) => c.case === wanted.case),
        message.cref,
      );
    }
    askSweep();
  });
}

/** PLTPAR's table: a row per case, its circle in the case's colour. */
function drawParameters() {
  const row = (tag, texts) => {
    const tr = document.createElement("tr");
    tr.append(
      ...texts.map((text) => {
        const cell = document.createElement(tag);
        cell.textContent = text;
        return cell;
      }),
    );
    return tr;
  };
  element("parameters").replaceChildren(
    ...(cases.length === 0 ? [] : [row("th", ["case", ...PARAMETERS.map(([name]) => name)])]),
    ...cases.map((c) => {
      const tr = row("td", [` ${c.case}${c.apart === "" ? "" : `, ${c.apart}`}`, ...c.parameters.map(parameterText)]);
      tr.firstChild.insertAdjacentHTML(
        "afterbegin",
        `<svg class="key" width="12" height="12" aria-hidden="true"><circle class="root c${caseColour(c.case)}" cx="6" cy="6" r="4"/></svg>`,
      );
      return tr;
    }),
  );
}

/** The axes with the typed limits, and why one was refused. */
function limited() {
  // T2902: with room for the compared run's roots.
  const from = (message.moved?.moves ?? []).map((m) => ({ re: m.from[0], im: m.from[1] }));
  const own = rootAxes([...cases, { roots: from }, { roots: curves?.dots ?? [] }]);
  const errors = [];
  const typed = Object.fromEntries(
    Object.entries(boxes).map(([name, box]) => {
      const { axis, error } = typedAxis(own[name], limits[name]);
      box.value = limits[name];
      box.classList.toggle("bad", error !== null);
      box.title =
        error ??
        `auto (${own[name].min} ${own[name].max} ${own[name].step}), or a minimum, a maximum and a step; a box dragged over the plot sets them`;
      errors.push(...(error === null ? [] : [error]));
      return [name, axis];
    }),
  );
  return { typed, errors };
}

function draw() {
  showTip(plot, null, null);
  cases = message === null ? [] : rootCases(message.result, message.apart);
  const ready = cases.some((c) => c.roots.length > 0);
  curves = ready && locus !== null ? sweepCurves(locus.result) : null;
  showSweep();
  heading.textContent = message === null ? "VOLAR: Show Root Locus draws a file's roots here." : headingText();
  drawParameters();
  // T3335: each mode's level along the sweep.
  element("levels").textContent = levelLines(curves).join("\n");
  element("levels").hidden = (curves?.levels ?? null) === null;
  element("toolbar").hidden = message === null;
  if (overlay === null) {
    buttons.get("options/overlay").removeAttribute("aria-pressed");
  } else {
    buttons.get("options/overlay").setAttribute("aria-pressed", "true");
  }
  buttons.get("options/svg").hidden = !ready;
  buttons.get("options/eig").hidden = !ready;
  buttons.get("options/csv").hidden = curves === null;
  buttons.get("options/alone").hidden = (message?.alone ?? "") === "";
  if (message?.alone === "on") {
    buttons.get("options/alone").setAttribute("aria-pressed", "true");
  } else {
    buttons.get("options/alone").removeAttribute("aria-pressed");
  }
  buttons.get("options/animate").hidden = !ready || selected === null;
  element("limits").hidden = !ready;
  points = [];
  dots = [];
  area = null;
  let errors = [];
  let outside = 0;
  if (ready) {
    const l = limited();
    [axes, errors] = [l.typed, l.errors];
    size = roomFor(plot);
    const drawn = rootsSvg(cases, size, axes, {
      overlay: overlay?.roots,
      selected,
      moved: message.moved,
      curves,
      lower,
    });
    plot.innerHTML = drawn.svg;
    ({ points, dots, outside, area } = drawn);
  } else {
    plot.replaceChildren();
  }
  note.textContent = [
    message?.error ?? "",
    message !== null && !ready && !message.error ? "No run case of this file has eigenvalues." : "",
    message?.stale === true ? "The file has unsaved changes: the roots are the saved file's." : "",
    massNote(message?.result),
    zeroNotes(message?.result?.cases ?? []),
    inertiaNotes(message?.result?.cases ?? []),
    coresNote(null, message?.result?.moved_by_cores),
    overlay === null
      ? ""
      : `Over the plot (+): ${overlay.name}${outside === 0 ? "" : `, ${outside} of its roots outside the axes`}`,
    overlayError,
    locus?.error ?? "",
    locus?.stale === true && message?.stale !== true
      ? "The file has unsaved changes: the curves are the saved file's."
      : "",
  ]
    .filter((s) => s !== "")
    .join("\n");
  note.hidden = note.textContent === "";
  notes.show(ready ? message.uri : null);
  keep();
  vscode.postMessage({
    type: "drawn",
    uri: message?.uri,
    cases: cases.map((c) => c.case),
    roots: points.length,
    crosses: plot.querySelectorAll(".over").length,
    selected: plot.querySelectorAll(".selected").length,
    moved: plot.querySelectorAll("path.moved").length,
    alone: message?.alone ?? "",
    curves: plot.querySelectorAll("path.curve:not(.lower)").length,
    dots: dots.filter((d) => d.low !== true).length,
    rings: plot.querySelectorAll(".crossing").length,
    joints: plot.querySelectorAll(".joint").length,
    levels: element("levels").textContent,
    below: plot.querySelectorAll(".level").length,
    filter: plot.querySelectorAll(".filter").length,
    lower: {
      of: under.parentElement.hidden ? "" : lower,
      lines: plot.querySelectorAll("path.lower").length,
      dots: dots.filter((d) => d.low === true).length,
    },
    sweep: Object.fromEntries(
      Object.entries(sweepBoxes)
        .filter(([, box]) => !box.parentElement.hidden && !element("sweep").hidden)
        .map(([name, box]) => [name, box.value])
        .concat(each.parentElement.hidden ? [] : [["each", String(each.checked)]]),
    ),
    title: heading.textContent,
    csv: !buttons.get("options/csv").hidden,
    parameters: [...element("parameters").rows].map((r) => [...r.cells].map((c) => c.textContent.trim())),
    note: note.textContent,
    limits,
    errors,
    notes: plot.querySelectorAll(".note").length,
    place: placeOf(plot),
  });
}

/** Shows the mode at point `k` beside it (T3285: past the points, a dot of the curves), or hides the box (k < 0). */
function show(k) {
  const d = dots[k - points.length];
  if (d !== undefined) {
    // T3290: the same root in the other plot is marked too.
    const same = dots.filter((o) => o.dot === d.dot);
    return showTip(plot, d, curveLines(curves, curves.dots[d.dot]), same);
  }
  const p = points[k];
  const c = cases[p?.case];
  return showTip(plot, p, p === undefined ? null : rootLines(c.case, c.roots[p.root], c.apart), p && [p]);
}

const pick = (k) => {
  const p = points[k];
  if (p !== undefined) {
    selected = { case: p.case, root: p.root };
    const c = cases[p.case];
    draw();
    vscode.postMessage({ type: "pick", case: c.case, mode: c.roots[p.root].mode });
  }
};
// A root by the mouse before the dots of the curves through it.
const byMouse = (x, y) => {
  const k = nearest(points, x, y, 6);
  return k >= 0 ? k : nearest([...points, ...dots], x, y);
};
follow(plot, byMouse, show, pick);
const zoom = new Zoom(
  plot,
  () => area,
  (l) => {
    limits = { x: l?.x ?? "auto", y: l?.y ?? "auto" };
    draw();
  },
);

window.addEventListener("message", ({ data: m }) => {
  if (m.type === "plot") {
    // Another file's axes and roots are its own.
    if (message !== null && message.uri !== m.uri) {
      limits = { x: "auto", y: "auto" };
      overlay = null;
      [wanted, locus] = [null, null];
    }
    [message, selected, overlayError] = [m, null, ""];
    draw();
    // T3285: found again, so are the curves, unless their case has no roots now.
    // T3288: or those of the case asked for over its speed come first.
    if (typeof m.over === "number") {
      wanted = sweepFrom("speed", m.over);
    }
    if (wanted !== null) {
      wanted = cases.some((c) => c.case === wanted.case && c.roots.length > 0) ? wanted : null;
      askSweep();
    }
  } else if (m.type === "compare") {
    // T2902: another comparison, or none.
    if (message !== null && message.uri === m.uri) {
      message = { ...message, moved: m.moved };
      draw();
    }
  } else if (m.type === "locus") {
    // T3285: the answer to an earlier sweep than the one wanted is late.
    if (message?.uri === m.uri && JSON.stringify(m.wanted) === JSON.stringify(wanted)) {
      locus = m;
      draw();
    }
  } else if (m.type === "sweep") {
    // For tests: a sweep's box typed or picked.
    if (m.box === "each") {
      each.click();
    } else if (m.box === "lower") {
      under.value = m.text;
      under.dispatchEvent(new Event("change"));
    } else {
      sweepBoxes[m.box].value = m.text;
      sweepBoxes[m.box].dispatchEvent(new Event("change"));
    }
  } else if (m.type === "overlay") {
    overlay = m.error === null ? { name: m.name, roots: m.roots } : null;
    overlayError = m.error === null ? "" : `${m.name}: ${m.error}`;
    draw();
  } else if (m.type === "renamed") {
    // T3503: the same plot under its file's new name.
    notes.rename(m.files);
    const named = renamedMessage(message, m.files);
    if (named === message) {
      keep();
    } else {
      message = named;
      draw();
      // An answer under the old name comes too late.
      if (wanted !== null && JSON.stringify(locus?.wanted) !== JSON.stringify(wanted)) {
        askSweep();
      }
    }
  } else if (m.type === "note") {
    // For tests: the mouse and the keys on the notes.
    notes.act(m);
    vscode.postMessage({ type: "acted", keys: document.hasFocus() });
  } else if (m.type === "zoom") {
    // For tests: the mouse on the plot.
    zoom.act(m);
    vscode.postMessage({ type: "acted", keys: document.hasFocus() });
  } else if (m.type === "press") {
    buttons.get(m.button)?.click();
  } else if (m.type === "limits") {
    boxes[m.box].value = m.text;
    boxes[m.box].dispatchEvent(new Event("change"));
  } else if (m.type === "hover") {
    // For tests: the mouse on a run case's root (from 0), with a click when asked.
    const k =
      m.case === 0
        ? points.length + m.root
        : points.findIndex((p) => cases[p.case].case === m.case && p.root === m.root);
    vscode.postMessage({ type: "hovered", lines: show(k) });
    if (m.click === true) {
      pick(k);
    }
  }
});
window.addEventListener("resize", draw);
draw();
shadeHidden(element("table"));
answerShown(plot, (m) => vscode.postMessage(m));
vscode.postMessage({ type: "ready" });
