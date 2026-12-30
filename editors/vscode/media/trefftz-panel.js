// T2842: the Trefftz plane panel's page: draws the run the extension sends
// (media/trefftz-view.js), again when the panel's size changes, with buttons
// for AVL's views and curves, a strip's values beside the mouse and a click
// that picks the strip.

import { nearest } from "./plot-frame.js";
import { Notes } from "./plot-notes.js";
import {
  answerShown,
  copyPicture,
  COPY_TITLE,
  follow,
  markPoints,
  placeOf,
  pngOf,
  roomFor,
  shadeHidden,
  showTip,
  themeColours,
  toolbar,
} from "./plot-page.js";
import { CURVES, comparedData, headingNumbers, trefftzData, typedAxis } from "./trefftz.js";
import { Zoom } from "./plot-zoom.js";
import { renamedMessage } from "./renamed.js";
import { VIEWS, plotLimits, stripLines, trefftzFile, trefftzSvg } from "./trefftz-view.js";

const vscode = acquireVsCodeApi();
const element = (id) => document.getElementById(id);
const [heading, note, plot, tip] = ["heading", "note", "plot", "tip"].map(element);

/** The page's state, kept over a reload: the last plot message, the view and the curves shown. */
const saved = vscode.getState() ?? {};
let message = saved.message ?? null;
let view = VIEWS.some((v) => v.key === saved.view) ? saved.view : "y";
let shown = Array.isArray(saved.shown) ? saved.shown : CURVES.map((c) => c.key);
/** T2844: the surface numbers shown, and the limits typed for each axis. */
let numbers = saved.numbers === true;
let limits = { y: "auto", z: "auto", load: "auto", ...saved.limits };
/** T2915: whether a box dragged over the plot set the limits. */
let boxed = saved.boxed === true;
let size = null;
let data = null;
/** T2903: the run compared with the one drawn, over y and z (null: none). */
let other = null;
let points = [];
/** T2910: where the plot's axes are and what they span (null: no limits to set). */
let area = null;

const { buttons, add: button } = toolbar();
for (const v of VIEWS) {
  button("views", v.key, v.label, `The Trefftz plane plot: ${v.label.toLowerCase()}`, () => {
    view = v.key;
    draw();
  });
}
for (const c of CURVES) {
  const b = button("curves", c.key, ` ${c.name}`, `Show or hide the ${c.label} (${c.name})`, () => toggle(c.key));
  b.insertAdjacentHTML(
    "afterbegin",
    `<svg class="key" width="26" height="8" aria-hidden="true"><path class="curve ${c.colour}" stroke-dasharray="${c.dash}" d="M 1 4 H 25"/></svg>`,
  );
}

button("options", "numbers", "Surface numbers", "Show or hide each curve's surface number", () => {
  numbers = !numbers;
  draw();
});
/** The heading, with (T2903) the compared run the thin lines are of. */
const headingText = () => `${message.heading}${other === null ? "" : `. Thin lines: ${message.other.label}`}`;
/** The plot with its numbers as an SVG file. */
const svgNow = () =>
  trefftzFile(
    data,
    view,
    shown,
    size,
    { numbers, limits, boxed, notes: notes.visible, other },
    // T2863: with the note that the file has changed.
    [headingText(), ...(message.changed === true ? [note.textContent] : [])].join(". "),
    headingNumbers(message.run),
    themeColours(),
  );
button("options", "svg", "Save plot", "Save the plot with its numbers as an SVG or PNG file", async () => {
  const svg = svgNow();
  vscode.postMessage({ type: "save", svg, png: await pngOf(svg), view });
});
const copyButton = button("options", "copy", "Copy picture", COPY_TITLE, async () => {
  vscode.postMessage(await copyPicture(await pngOf(svgNow()), copyButton));
});
/** T2887: the notes on each file's views. */
const notes = new Notes(
  plot,
  button,
  saved.notes,
  () => {
    keep();
    vscode.postMessage({ type: "notes", notes: notes.list });
  },
  () => area,
);
const keep = () => vscode.setState({ message, view, shown, numbers, limits, boxed, notes: notes.all });
const boxes = { across: element("across"), load: element("load") };
for (const [name, box] of Object.entries(boxes)) {
  box.addEventListener("change", () => {
    limits = { ...limits, [name === "across" ? view : "load"]: box.value.trim() || "auto" };
    boxed = boxed && name === "across";
    draw();
  });
}

/** The heading's numbers in AVL's three columns, and the controls beside them (below in a narrow panel). */
function drawNumbers() {
  const { rows, controls } = data === null ? { rows: [], controls: [] } : headingNumbers(message.run);
  const row = (pairs) => {
    const tr = document.createElement("tr");
    for (const [name, value] of pairs) {
      const [th, td] = [document.createElement("th"), document.createElement("td")];
      th.textContent = name;
      td.textContent = value;
      tr.append(th, td);
    }
    return tr;
  };
  element("numbers").replaceChildren(...rows.map(row));
  element("controls").replaceChildren(...controls.map((c) => row([c])));
}

function toggle(key) {
  shown = CURVES.map((c) => c.key).filter((k) => (k === key ? !shown.includes(k) : shown.includes(k)));
  draw();
}

function draw() {
  tip.hidden = true;
  tellUnder(null);
  data = message === null ? null : trefftzData(message.geometry, message.run);
  other = data === null || view === "trace" ? null : comparedData(message.other?.run);
  heading.textContent = message === null ? "Run a case from the VOLAR Model tree." : headingText();
  note.textContent =
    message === null
      ? ""
      : data === null
        ? (message.error ?? "This run doesn't match the file as it is now. Run the case again.")
        : message.changed === true
          ? "The file has changed since this run."
          : "";
  note.hidden = note.textContent === "";
  element("toolbar").hidden = data === null;
  element("curves").hidden = view === "trace";
  element("limits").hidden = view === "trace";
  buttons.get("options/numbers").setAttribute("aria-pressed", String(numbers));
  drawNumbers();
  const errors = data === null || view === "trace" ? [] : drawLimits();
  for (const v of VIEWS) {
    buttons.get(`views/${v.key}`).setAttribute("aria-pressed", String(v.key === view));
  }
  for (const c of CURVES) {
    buttons.get(`curves/${c.key}`).setAttribute("aria-pressed", String(shown.includes(c.key)));
  }
  points = [];
  area = null;
  if (data === null) {
    plot.replaceChildren();
  } else {
    size = roomFor(plot);
    const drawn = trefftzSvg(data, view, shown, size, { numbers, limits, boxed, other });
    plot.innerHTML = drawn.svg;
    ({ points, area } = drawn);
    markPoints(plot, pointsOf(chosen), "chosen");
  }
  notes.show(data === null ? null : `${message.uri} ${view}`);
  keep();
  vscode.postMessage({
    type: "drawn",
    uri: message?.uri,
    case: message?.run?.case,
    title: heading.textContent,
    view,
    shown,
    surfaces: data?.surfaces.length ?? 0,
    curves: plot.querySelectorAll(".curve").length,
    points: points.length,
    others: plot.querySelectorAll(".other").length,
    chosen: plot.querySelectorAll(".chosen").length,
    note: note.textContent,
    numbers: plot.querySelectorAll(".number").length,
    heading: ["numbers", "controls"].flatMap((id) =>
      [...element(id).rows].map((r) => [...r.cells].map((c) => c.textContent)),
    ),
    limits,
    errors,
    notes: plot.querySelectorAll(".note").length,
    place: placeOf(plot),
  });
}

/** The limit boxes for this view's axes; the errors of what is typed in them. */
function drawLimits() {
  const own = plotLimits(data, other);
  element("across-name").textContent = `${view} limits`;
  return Object.entries(boxes).flatMap(([name, box]) => {
    const axis = name === "across" ? view : "load";
    const { error } = typedAxis(own[axis], limits[axis]);
    box.value = limits[axis];
    box.classList.toggle("bad", error !== null);
    box.title =
      error ??
      `auto (${own[axis].min} ${own[axis].max} ${own[axis].step}), or a minimum, a maximum and a step; a box dragged over the plot sets them`;
    return error === null ? [] : [error];
  });
}

/** Every curve's point of the strip `at` ({surface, strip}; null: none). */
const pointsOf = (at) => points.filter((q) => q.surface === at?.surface && q.strip === at?.strip);

/** T2882: the strip chosen by a click here or in another panel ({surface, strip}), marked until the next or Escape. */
let chosen = null;
function choose(at) {
  chosen = at;
  markPoints(plot, pointsOf(chosen), "chosen");
  vscode.postMessage({ type: "chosen", at: chosen, points: plot.querySelectorAll(".chosen").length });
}

/** T2874: the strip under the mouse, as last told to the extension (null: none). */
let under = null;
function tellUnder(at) {
  if (at?.surface !== under?.surface || at?.strip !== under?.strip) {
    under = at;
    vscode.postMessage({ type: "under", at });
  }
}

/** Shows the strip at point `k` beside it, or hides the box (k < 0). */
function show(k) {
  const p = points[k];
  const lines = p === undefined ? null : stripLines(data, p.surface, p.strip);
  tellUnder(p === undefined ? null : { surface: p.surface, strip: p.strip });
  return showTip(plot, p, lines, pointsOf(p));
}

const pick = (k) => {
  if (points[k] !== undefined) {
    choose({ surface: points[k].surface, strip: points[k].strip });
    vscode.postMessage({ type: "pick", surface: points[k].surface, strip: points[k].strip });
  }
};
follow(plot, (x, y) => nearest(points, x, y), show, pick);
const zoom = new Zoom(
  plot,
  () => area,
  (l) => {
    limits = { ...limits, [view]: l?.x ?? "auto", load: l?.y ?? "auto" };
    boxed = l !== null;
    draw();
  },
);

window.addEventListener("message", ({ data: m }) => {
  if (m.type === "plot") {
    // T2844: another file's axes are its own.
    if (message !== null && message.uri !== m.uri) {
      limits = { y: "auto", z: "auto", load: "auto" };
      boxed = false;
    }
    // T2882: and its strips.
    chosen = message?.uri === m.uri ? chosen : null;
    message = m;
    draw();
  } else if (m.type === "compare") {
    // T2903: another comparison, or none.
    if (message !== null && message.uri === m.uri) {
      message = { ...message, other: m.other };
      draw();
    }
  } else if (m.type === "choose") {
    choose(m.at);
  } else if (m.type === "key") {
    // For tests.
    window.dispatchEvent(new KeyboardEvent("keydown", { key: String(m.key) }));
  } else if (m.type === "changed") {
    // T2863: the file was edited, or is back as it ran.
    if (message !== null && message.uri === m.uri && (message.changed === true) !== m.changed) {
      message = { ...message, changed: m.changed };
      draw();
    }
  } else if (m.type === "mark") {
    // T2880: the strip under the mouse in the 3D view or the results (null: none).
    tip.hidden = true;
    markPoints(plot, pointsOf(m.at));
    vscode.postMessage({ type: "marked", at: m.at, points: plot.querySelectorAll(".mark").length });
  } else if (m.type === "renamed") {
    // T3503: the same plot under its file's new name.
    notes.rename(m.files);
    const named = renamedMessage(message, m.files);
    if (named === message) {
      keep();
    } else {
      message = named;
      draw();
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
    // For tests: a button by its group and key ("views/z", "curves/ai").
    buttons.get(m.button)?.click();
  } else if (m.type === "limits") {
    // For tests: a limit typed in the "across" or "load" box.
    boxes[m.box].value = m.text;
    boxes[m.box].dispatchEvent(new Event("change"));
  } else if (m.type === "hover") {
    // For tests: the mouse on a strip's first point; it answers with the box's lines.
    const k = points.findIndex((p) => p.surface === m.surface && p.strip === m.strip);
    vscode.postMessage({ type: "hovered", lines: show(k) });
    if (m.click === true) {
      pick(k);
    }
  }
});
window.addEventListener("resize", draw);
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && chosen !== null) {
    choose(null);
  }
});
draw();
shadeHidden(element("tables"));
answerShown(plot, (m) => vscode.postMessage(m));
vscode.postMessage({ type: "ready" });
