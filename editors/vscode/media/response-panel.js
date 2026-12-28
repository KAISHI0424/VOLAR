// T3354: the time response panel's page: how a run case's states move after a
// step or a doublet of a control, or in a gust (media/response.js), and T3357
// with a damper at work. input-page.js has what the frequency response shares.

import { BODE_STATES, responseCsv } from "./bode.js";
import { inputPage, inputWords } from "./input-page.js";
import { damperText, responseData, responseFile, responseLines, responseSvg, withDamper } from "./response.js";

const vscode = acquireVsCodeApi();
const element = (id) => document.getElementById(id);

/** T3357: the damper typed, and the answer with it at work (null: none asked for, or not yet here). */
const NO_DAMPER = { control: "", state: "", gain: "", washout: "", servo: "" };
let damper = { ...NO_DAMPER, ...vscode.getState()?.damper };
let damped = vscode.getState()?.damped ?? null;
const damperBoxes = Object.fromEntries(Object.keys(NO_DAMPER).map((name) => [name, element(`damper-${name}`)]));
damperBoxes.state.replaceChildren(...BODE_STATES.slice(0, 8).map(([name, words]) => new Option(words, name)));
/** The numbers that the plot on show and the answer with the damper must have in common. */
const NUMBERS = ["uri", "case", "input", "step", "doublet", "time"];
/** Asks for the response with the damper typed; without a gain, or without a response, there is none. */
function askDamped(message) {
  damped = null;
  if (message?.result && damper.gain !== "") {
    // An empty box is no filter and no servo.
    const typed = Object.fromEntries(
      Object.entries(damper).filter(([key, text]) => text !== "" || !["washout", "servo"].includes(key)),
    );
    const asked = Object.fromEntries(NUMBERS.map((key) => [key, message[key]]));
    vscode.postMessage({ ...asked, type: "damper", damper: typed });
  }
}

/** What moves in the response `message`: its name, size and, for a doublet, half its time. */
const inputOf = (message) => ({
  name: inputWords(message.input),
  step: Number(message.step),
  doublet: message.input.startsWith("gust:") || message.doublet === "" ? null : Number(message.doublet),
});

const page = inputPage(vscode, {
  command: "response",
  empty: "VOLAR: Show Time Response draws how a run case moves after a control input or in a gust here.",
  boxes: ["step", "doublet", "time"],
  csvTitle: "Save every state at each time as a table",
  csv: (result) => responseCsv(damped?.result ?? result),
  dataOf: (result) => withDamper(responseData(result), damped?.result),
  svg: (data, picked, size, message, zoom) => responseSvg(data, picked, size, inputOf(message), zoom),
  file: (data, picked, size, message, texts, colours) =>
    responseFile(data, picked, size, inputOf(message), texts, colours),
  lines: responseLines,
  numbers: (data, s, k) => [data.time[k], ...(s.damped === undefined ? [] : [s.damped[k]]), s.values[k]],
  arrived(message, before) {
    // Another model has controls of its own.
    if (before !== null && before.uri !== message.uri) {
      damper = NO_DAMPER;
    }
    askDamped(message);
  },
  renamed(message) {
    // An answer about the damper under the old name comes too late.
    if (damped === null) {
      askDamped(message);
    }
  },
  above(message, data) {
    // A gust is a step: the command has no doublet of one.
    element("doublet").parentElement.hidden = message?.input.startsWith("gust:") === true;
    const controls = message?.controls ?? [];
    element("damper").hidden = data === null || controls.length === 0;
    if (damper.control === "" && controls.length > 0) {
      // A yaw damper, where there is a rudder.
      const rudder = controls.find((c) => /^rud/i.test(c));
      damper = { ...damper, control: rudder ?? controls[0], state: rudder === undefined ? "q" : "r" };
    }
    damperBoxes.control.replaceChildren(...controls.map((c) => new Option(c, c)));
    for (const [name, box] of Object.entries(damperBoxes)) {
      box.value = damper[name];
    }
    element("damped").textContent =
      damped === null || data === null
        ? ""
        : damped.result === null
          ? (damped.error ?? "").replace(/^volar response: /, "")
          : damperText(data);
    element("damped").hidden = element("damped").textContent === "";
  },
  kept: () => ({ damper, damped }),
  report: () => ({
    damper: element("damper").hidden ? {} : damper,
    damped: element("damped").textContent,
    moved: damped?.result?.series.damper ?? [],
  }),
  on(m) {
    // The answer about a damper typed over since, or of another plot, is left out.
    const typed = Object.keys(NO_DAMPER).every((key) => (m.damper?.[key] ?? "") === damper[key]);
    if (m.type === "damped" && typed && NUMBERS.every((key) => page.message()?.[key] === m[key])) {
      damped = { result: m.result, error: m.error };
      page.draw();
    }
  },
});
for (const box of Object.values(damperBoxes)) {
  box.addEventListener("change", () => {
    damper = Object.fromEntries(Object.entries(damperBoxes).map(([name, b]) => [name, b.value.trim()]));
    askDamped(page.message());
    page.draw();
  });
}
page.draw();
vscode.postMessage({ type: "ready" });
