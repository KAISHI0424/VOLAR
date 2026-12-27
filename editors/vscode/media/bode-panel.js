// T3350: the frequency response panel's page: how a run case's states answer a
// sine of a control or a gust (media/bode.js), and T3351 the margins of a
// damper on that control. input-page.js has what the time response shares.

import {
  bodeData,
  bodeFile,
  bodeLines,
  bodeSvg,
  BODE_STATES,
  dampedState,
  marginLines,
  moves,
  responseCsv,
} from "./bode.js";
import { inputPage, inputWords } from "./input-page.js";

const vscode = acquireVsCodeApi();
const element = (id) => document.getElementById(id);

/** T3351: the damper typed, and the answer about its margins (null: none asked for, or not yet here). */
const NO_LOOP = { state: "", gain: "", washout: "", servo: "" };
let loop = { ...NO_LOOP, ...vscode.getState()?.loop };
let margins = vscode.getState()?.margins ?? null;

const loopBoxes = Object.fromEntries(Object.keys(NO_LOOP).map((name) => [name, element(`loop-${name}`)]));
loopBoxes.state.replaceChildren(...BODE_STATES.slice(0, 8).map(([name, words]) => new Option(words, name)));
/** Whether the plot is of a control, which a damper can move. */
const ofControl = (message) => message?.input.startsWith("control:") === true;
/** Asks for the margins of the damper typed; without a gain, or for a gust, there is none. */
function askMargins(message, data) {
  margins = null;
  if (ofControl(message) && data !== null && loop.gain !== "") {
    const { state, gain, ...lags } = loop;
    const { input, frequency } = message;
    // An empty box is no filter and no servo.
    const typed = Object.fromEntries(Object.entries(lags).filter(([, text]) => text !== ""));
    vscode.postMessage({
      type: "loop",
      input,
      frequency,
      loop: { state, gain, ...typed },
    });
  }
}
/** What is said of the damper's margins, or why the program finds none. */
const marginText = (message) =>
  margins === null || !ofControl(message)
    ? ""
    : margins.result === null
      ? (margins.error ?? "").replace(/^volar bode: /, "")
      : marginLines(margins.result, inputWords(message.input)).join("\n");

const page = inputPage(vscode, {
  command: "bode",
  empty: "VOLAR: Show Frequency Response draws how a run case answers a control or a gust here.",
  boxes: ["frequency"],
  csvTitle: "Save every state's gain and phase at each frequency as a table",
  csv: responseCsv,
  dataOf(result) {
    const data = bodeData(result);
    return data && { ...data, states: data.states.map((s) => ({ ...s, still: !moves(s) })) };
  },
  svg: (data, picked, size, message, zoom) => bodeSvg(data, picked, size, zoom),
  file: (data, picked, size, message, texts, colours) => bodeFile(data, picked, size, texts, colours),
  lines: (data, p, message) => bodeLines(data, p, inputWords(message.input)),
  numbers: (data, s, k) => [data.frequency[k], s.gain[k], s.phase[k]],
  arrived(message, before, data) {
    // A damper is of one control; the case, the file or its text may be another.
    if (before !== null && before.input !== message.input) {
      loop = NO_LOOP;
    }
    askMargins(message, data);
  },
  above(message, data) {
    element("loop").hidden = !ofControl(message) || data === null;
    if (loop.state === "" && data !== null) {
      loop = { ...loop, state: dampedState(data) };
    }
    for (const [name, box] of Object.entries(loopBoxes)) {
      box.value = loop[name];
    }
    element("margins").textContent = marginText(message);
    element("margins").hidden = element("margins").textContent === "";
  },
  kept: () => ({ loop, margins }),
  report: () => ({ loop: element("loop").hidden ? {} : loop, margins: element("margins").textContent }),
  on(m) {
    // The answer about a damper typed over since, or of another plot, is left out.
    const typed = Object.keys(NO_LOOP).every((key) => (m.loop?.[key] ?? "") === loop[key]);
    const same = ["uri", "case", "input", "frequency"].every((key) => page.message()?.[key] === m[key]);
    if (m.type === "margins" && same && typed) {
      margins = { result: m.result, error: m.error };
      page.draw();
    }
  },
});
for (const box of Object.values(loopBoxes)) {
  box.addEventListener("change", () => {
    loop = Object.fromEntries(Object.entries(loopBoxes).map(([name, b]) => [name, b.value.trim()]));
    askMargins(page.message(), bodeData(page.message()?.result));
    page.draw();
  });
}
page.draw();
vscode.postMessage({ type: "ready" });
