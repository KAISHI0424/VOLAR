// T3354: what the pages of the frequency response (bode-panel.js) and the time
// response (response-panel.js) share: a run case's answer to a control or a
// gust that a box picks, boxes for its numbers, a button per state, a point's
// numbers beside the mouse, the saved files and notes.

import { BODE_STATES } from "./bode.js";
import { nearest } from "./plot-frame.js";
import { coresNote, inertiaNote, massNote, zeroNote } from "./numbers.js";
import { Notes } from "./plot-notes.js";
import { areaAt, boxRange, Zoom } from "./plot-zoom.js";
import {
  answerShown,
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
import { renamedMessage } from "./renamed.js";

const element = (id) => document.getElementById(id);

/** What a page's `input` ("control:elevator", "gust:w") is in words: "elevator", "gust w". */
export const inputWords = (input) => (input.startsWith("gust:") ? input.replace(":", " ") : input.slice(8));

/**
 * Runs the page of `page`, on the VS Code API `vscode`:
 * - `command`, which works its response out, and `empty`, the heading before there is one;
 * - `boxes`, the ids of the inputs with its numbers, each a key of the messages;
 * - `csvTitle`, the hover text of Save CSV, and `csv(result)`, the table;
 * - `dataOf(result)`, with `states` ({name, still, colour}), or null;
 * - `svg(data, picked, size, message, zoom)`, `{svg, points, areas, height}`, each point with `state` (its index) and `k`;
 * - `file(data, picked, size, message, {heading, notes, zoom}, colours)`, the plot as a file;
 * - `lines(data, point, message)`, the hover text; `numbers(data, state, k)`, a point as the tests read it;
 * and optionally
 * - `arrived(message, before, data)`, called with each new response before it is drawn;
 * - `above(message, data)`, called before each plot, for what the page shows above it;
 * - `kept()`, more to keep over a reload, `report()`, more for the report of a drawing, and `on(m)`, for messages of its own.
 * Gives `draw`, `saved` (what was kept) and `message()`, the response on show.
 */
export function inputPage(vscode, page) {
  const [heading, note, plot, input] = ["heading", "note", "plot", "input"].map(element);
  const boxes = page.boxes.map(element);
  const saved = vscode.getState() ?? {};
  let message = saved.message ?? null;
  /** The states drawn, or null for those that a new response begins with. */
  let picked = saved.picked ?? null;
  let data = null;
  let size = null;
  let points = [];
  /** T3356: the plots on show under each other (each a `part` with its box and its axes), and what a box dragged over one holds of it (boxRange; null: the whole plots). */
  let areas = [];
  let zoom = saved.zoom ?? null;
  const areaOf = (part) => areas.find((a) => a.part === part) ?? null;

  const { buttons, add } = toolbar();
  for (const [name, words] of BODE_STATES) {
    add("states", name, name, words, () => {
      const now = wanted();
      picked = now.includes(name) ? now.filter((s) => s !== name) : [...now, name];
      draw();
    });
  }
  /** Those that move of the states picked, or of the eight that a damper takes (not x, y, z and psi, which drift away). */
  const wanted = () =>
    (data?.states ?? [])
      .filter((s) => !s.still && (picked === null ? s.colour < 8 : picked.includes(s.name)))
      .map((s) => s.name);
  /** Asks for the response of what is picked and typed, after an edit of the files too. */
  const again = () =>
    vscode.postMessage({
      type: "again",
      input: input.value,
      ...Object.fromEntries(boxes.map((box) => [box.id, box.value])),
    });
  add("options", "again", "Run again", "Work out the response again, after an edit", again);
  [input, ...boxes].forEach((box) => box.addEventListener("change", again));
  const title = () => `${message.heading}: the response to ${inputWords(message.input)}`;
  const svgNow = () =>
    page.file(data, wanted(), size, message, { heading: title(), notes: notes.visible, zoom }, themeColours());
  add("options", "svg", "Save plot", "Save the plot as an SVG or PNG file", async () => {
    const svg = svgNow();
    vscode.postMessage({ type: "save", svg, png: await pngOf(svg) });
  });
  const copyButton = add("options", "copy", "Copy picture", COPY_TITLE, async () => {
    vscode.postMessage(await copyPicture(await pngOf(svgNow()), copyButton));
  });
  add("options", "csv", "Save CSV", page.csvTitle, () =>
    vscode.postMessage({ type: "csv", text: page.csv(message.result) }),
  );
  const notes = new Notes(
    plot,
    add,
    saved.notes,
    () => {
      keep();
      vscode.postMessage({ type: "notes", notes: notes.list });
    },
    // A note goes with its part of the plots; a new one is on the part that it is put on.
    ({ y, at }) => (at === undefined ? areaAt(areas, y * notes.size.height) : areaOf(at.part)),
  );
  const zoomer = new Zoom(
    plot,
    (at, part) => (part === undefined ? areaAt(areas, at?.[1] ?? 0) : areaOf(part)),
    (range) => {
      zoom = range;
      draw();
    },
    boxRange,
  );
  const keep = () => vscode.setState({ ...page.kept?.(), message, picked, zoom, notes: notes.all });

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
    data = message === null ? null : page.dataOf(message.result);
    heading.textContent = message === null ? page.empty : title();
    element("toolbar").hidden = message === null;
    chooseInput();
    for (const box of boxes) {
      box.value = message?.[box.id] ?? "";
    }
    const states = data?.states ?? [];
    const drawnStates = wanted();
    for (const [name, words] of BODE_STATES) {
      const button = buttons.get(`states/${name}`);
      const still = !states.some((s) => s.name === name && !s.still);
      button.disabled = still;
      button.title = still && data !== null ? `${words}: ${inputWords(message.input)} does not move it` : words;
      button.setAttribute("aria-pressed", String(drawnStates.includes(name)));
    }
    element("states").hidden = data === null;
    ["svg", "copy"].forEach((key) => (buttons.get(`options/${key}`).hidden = drawnStates.length === 0));
    buttons.get("options/csv").hidden = data === null;
    // Above the plot, for the text's height is part of what the plot leaves.
    note.textContent = [
      ...(message?.error ?? "").split("\n").map((line) => line.replace(`volar ${page.command}: `, "")),
      message?.stale === true ? "The file has unsaved changes: the response is the saved file's." : "",
      massNote(message?.result),
      zeroNote(message?.case, message?.result?.zero),
      inertiaNote(message?.case, message?.result?.odd_inertia),
      coresNote(message?.case, message?.result?.moved_by_cores),
      data !== null && drawnStates.length === 0 ? "No state is picked that this input moves." : "",
    ]
      .filter((s) => s !== "")
      .join("\n");
    note.hidden = note.textContent === "";
    page.above?.(message, data);
    [points, areas] = [[], []];
    if (drawnStates.length > 0) {
      size = roomFor(plot);
      const drawn = page.svg(data, drawnStates, size, message, zoom);
      plot.innerHTML = drawn.svg;
      ({ points, areas } = drawn);
    } else {
      plot.replaceChildren();
    }
    notes.show(drawnStates.length > 0 ? `${message.uri}#${message.case}` : null);
    keep();
    /** The numbers drawn of `state`, one for each place along the plot. */
    const numbers = (state) =>
      [...new Set(points.filter((p) => data.states[p.state].name === state).map((p) => p.k))].map((k) =>
        page.numbers(
          data,
          data.states.find((s) => s.name === state),
          k,
        ),
      );
    vscode.postMessage({
      ...page.report?.(),
      type: "drawn",
      uri: message?.uri,
      case: message?.case,
      title: heading.textContent,
      input: message?.input ?? "",
      inputs: [...input.options].map((o) => o.value),
      ...Object.fromEntries(boxes.map((box) => [box.id, box.value])),
      states: drawnStates,
      still: states.filter((s) => s.still).map((s) => s.name),
      points: Object.fromEntries(drawnStates.map((s) => [s, numbers(s)])),
      axes: Object.fromEntries(areas.map(({ part, x, y }) => [part, { x: [x.min, x.max], y: [y.min, y.max] }])),
      note: note.textContent,
      notes: plot.querySelectorAll(".note").length,
      place: placeOf(plot),
    });
  }

  /** Shows the numbers of point `j` beside it and marks its state's points there, or hides the box (j < 0). */
  function show(j) {
    const p = points[j];
    return showTip(
      plot,
      p,
      p === undefined ? null : page.lines(data, p, message),
      p && points.filter((q) => q.state === p.state && q.k === p.k),
    );
  }
  answerShown(plot, (m) => vscode.postMessage(m));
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
      // T3356: and with its own times or frequencies and values.
      if (message !== null && ["uri", "case", "input", ...page.boxes].some((key) => message[key] !== m[key])) {
        zoom = null;
      }
      const before = message;
      message = m;
      page.arrived?.(message, before, page.dataOf(message.result));
      draw();
    } else if (m.type === "renamed") {
      // T3503: the same plot under its file's new name.
      notes.rename(m.files);
      const named = renamedMessage(message, m.files);
      if (named === message) {
        keep();
      } else {
        message = named;
        page.renamed?.(message);
        draw();
      }
    } else if (m.type === "note") {
      // For tests: the mouse and the keys on the notes.
      notes.act(m);
      vscode.postMessage({ type: "acted", keys: document.hasFocus() });
    } else if (m.type === "zoom") {
      // T3356, for tests: the mouse on the plots.
      zoomer.act(m);
      vscode.postMessage({ type: "acted", keys: document.hasFocus() });
    } else if (m.type === "press") {
      buttons.get(m.button)?.click();
    } else if (m.type === "type") {
      // For tests: an input picked, or a number typed.
      element(m.box).value = m.text;
      element(m.box).dispatchEvent(new Event("change"));
    } else if (m.type === "hover") {
      // For tests: the mouse on a state's point.
      const at = points.findIndex((p) => data.states[p.state].name === m.state && p.k === m.k);
      vscode.postMessage({ type: "hovered", lines: show(at) });
    } else {
      page.on?.(m);
    }
  });
  window.addEventListener("resize", draw);
  return { draw, saved, message: () => message };
}
