// T3354: the time response panel's page: how a run case's states move after a
// step or a doublet of a control, or in a gust (media/response.js).
// input-page.js has what the frequency response shares.

import { responseCsv } from "./bode.js";
import { inputPage, inputWords } from "./input-page.js";
import { responseData, responseFile, responseLines, responseSvg } from "./response.js";

const vscode = acquireVsCodeApi();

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
  csv: responseCsv,
  dataOf: responseData,
  svg: (data, picked, size, message) => responseSvg(data, picked, size, inputOf(message)),
  file: (data, picked, size, message, texts, colours) =>
    responseFile(data, picked, size, inputOf(message), texts, colours),
  lines: responseLines,
  numbers: (data, s, k) => [data.time[k], s.values[k]],
  above(message) {
    // A gust is a step: the command has no doublet of one.
    document.getElementById("doublet").parentElement.hidden = message?.input.startsWith("gust:") === true;
  },
});
page.draw();
vscode.postMessage({ type: "ready" });
