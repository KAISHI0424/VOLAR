// T3350: the frequency response panel's page: draws how a run case's states
// answer a sine of a control or a gust (media/bode.js) with a point's numbers
// beside the mouse, a box for what moves and one for the frequencies, a button
// per state and notes.

import { bodeCsv, bodeData, bodeFile, bodeLines, bodeSvg, BODE_STATES, firstStates, moves } from "./bode.js";
import { nearest } from "./plot-frame.js";
import { Notes } from "./plot-notes.js";
import {
  copyPicture,
  COPY_TITLE,
  follow,
  placeOf,
  pngOf,
  roomFor,
  showTip,
  themeColours,
  toolbar,
} from "./plot-page.js";

const vscode = acquireVsCodeApi();
const element = (id) => document.getElementById(id);
const [heading, note, plot, input, frequency] = ["heading", "note", "plot", "input", "frequency"].map(element);

/** The page's state, kept over a reload. */
const saved = vscode.getState() ?? {};
let message = saved.message ?? null;
/** The states drawn, or null for those that a new response begins with. */
let picked = saved.picked ?? null;
let data = null;
let size = null;
let points = [];

const { buttons, add } = toolbar();
for (const [name, words] of BODE_STATES) {
  add("states", name, name, words, () => {
    const now = shown();
    picked = now.includes(name) ? now.filter((s) => s !== name) : [...now, name];
    draw();
  });
}
/** The states drawn: those picked, or the first ones of this response. */
const shown = () => picked ?? (data === null ? [] : firstStates(data));
/** Asks for the response of what is picked and typed, after an edit of the files too. */
const again = () => vscode.postMessage({ type: "again", input: input.value, frequency: frequency.value });
add("options", "again", "Run again", "Work out the response again, after an edit", again);
frequency.addEventListener("change", again);
input.addEventListener("change", again);
/** What moves, in words: "elevator", "gust w". */
const inputWords = () => (message.input.startsWith("gust:") ? message.input.replace(":", " ") : message.input.slice(8));
const title = () => `${message.heading}: the response to ${inputWords()}`;
const svgNow = () => bodeFile(data, shown(), size, { heading: title(), notes: notes.visible }, themeColours());
add("options", "svg", "Save plot", "Save the plot as an SVG or PNG file", async () => {
  const svg = svgNow();
  vscode.postMessage({ type: "save", svg, png: await pngOf(svg) });
});
const copyButton = add("options", "copy", "Copy picture", COPY_TITLE, async () => {
  vscode.postMessage(await copyPicture(await pngOf(svgNow()), copyButton));
});
add("options", "csv", "Save CSV", "Save every state's gain and phase at each frequency as a table", () =>
  vscode.postMessage({ type: "csv", text: bodeCsv(message.result) }),
);
const notes = new Notes(
  plot,
  add,
  saved.notes,
  () => {
    keep();
    vscode.postMessage({ type: "notes", notes: notes.list });
  },
  () => null,
);
const keep = () => vscode.setState({ message, picked, notes: notes.all });

/** The choices of what moves: the model's controls and a gust along each body axis. */
function chooseInput() {
  const choices = [
    ...(message?.controls ?? []).map((c) => [`control:${c}`, c]),
    ...["u", "v", "w"].map((a) => [`gust:${a}`, `gust along ${{ u: "x", v: "y", w: "z" }[a]} (${a})`]),
  ];
  input.replaceChildren(...choices.map(([value, text]) => new Option(text, value, false, value === message?.input)));
}

function draw() {
  showTip(plot, null, null);
  data = message === null ? null : bodeData(message.result);
  heading.textContent =
    message === null
      ? "VOLAR: Show Frequency Response draws how a run case answers a control or a gust here."
      : title();
  element("toolbar").hidden = message === null;
  chooseInput();
  frequency.value = message?.frequency ?? "";
  const states = data?.states ?? [];
  const drawnStates = shown().filter((name) => states.some((s) => s.name === name && moves(s)));
  for (const [name, words] of BODE_STATES) {
    const button = buttons.get(`states/${name}`);
    const still = !states.some((s) => s.name === name && moves(s));
    button.disabled = still;
    button.title = still && data !== null ? `${words}: ${inputWords()} does not move it` : words;
    button.setAttribute("aria-pressed", String(drawnStates.includes(name)));
  }
  element("states").hidden = data === null;
  ["svg", "copy"].forEach((key) => (buttons.get(`options/${key}`).hidden = drawnStates.length === 0));
  buttons.get("options/csv").hidden = data === null;
  // Above the plot, for the text's height is part of what the plot leaves.
  note.textContent = [
    ...(message?.error ?? "").split("\n").map((line) => line.replace(/^volar bode: /, "")),
    message?.stale === true ? "The file has unsaved changes: the response is the saved file's." : "",
    data !== null && drawnStates.length === 0 ? "No state is picked that this input moves." : "",
  ]
    .filter((s) => s !== "")
    .join("\n");
  note.hidden = note.textContent === "";
  points = [];
  if (drawnStates.length > 0) {
    size = roomFor(plot);
    const drawn = bodeSvg(data, drawnStates, size);
    plot.innerHTML = drawn.svg;
    ({ points } = drawn);
  } else {
    plot.replaceChildren();
  }
  notes.show(drawnStates.length > 0 ? `${message.uri}#${message.case}` : null);
  keep();
  const numbers = (state) =>
    points
      .filter((p) => p.part === "gain" && data.states[p.state].name === state)
      .map((p) => [data.frequency[p.k], data.states[p.state].gain[p.k], data.states[p.state].phase[p.k]]);
  vscode.postMessage({
    type: "drawn",
    uri: message?.uri,
    case: message?.case,
    title: heading.textContent,
    input: message?.input ?? "",
    inputs: [...input.options].map((o) => o.value),
    frequency: frequency.value,
    states: drawnStates,
    still: states.filter((s) => !moves(s)).map((s) => s.name),
    points: Object.fromEntries(drawnStates.map((s) => [s, numbers(s)])),
    note: note.textContent,
    notes: plot.querySelectorAll(".note").length,
    place: placeOf(plot),
  });
}

/** Shows the numbers of point `j` beside it and marks its gain and its phase, or hides the box (j < 0). */
function show(j) {
  const p = points[j];
  return showTip(
    plot,
    p,
    p === undefined ? null : bodeLines(data, p, inputWords()),
    p && points.filter((q) => q.state === p.state && q.k === p.k),
  );
}
follow(
  plot,
  (x, y) => nearest(points, x, y),
  show,
  () => undefined,
);

window.addEventListener("message", ({ data: m }) => {
  if (m.type === "plot") {
    // Another response begins with its own states.
    if (message !== null && ["uri", "case", "input"].some((key) => message[key] !== m[key])) {
      picked = null;
    }
    message = m;
    draw();
  } else if (m.type === "note") {
    // For tests: the mouse and the keys on the notes.
    notes.act(m);
    vscode.postMessage({ type: "acted", keys: document.hasFocus() });
  } else if (m.type === "press") {
    buttons.get(m.button)?.click();
  } else if (m.type === "type") {
    // For tests: an input picked, or frequencies typed.
    element(m.box).value = m.text;
    element(m.box).dispatchEvent(new Event("change"));
  } else if (m.type === "hover") {
    // For tests: the mouse on a state's gain.
    const at = points.findIndex((p) => p.part === "gain" && data.states[p.state].name === m.state && p.k === m.k);
    vscode.postMessage({ type: "hovered", lines: show(at) });
  }
});
window.addEventListener("resize", draw);
draw();
vscode.postMessage({ type: "ready" });
