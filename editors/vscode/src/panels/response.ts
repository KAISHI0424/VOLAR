// T3354: the time response panel: a webview that draws how a run case moves
// after a step or a doublet of a control, or in a gust (media/response.js),
// from the server's `volar/response` answer, and T3357 beside it with a damper
// at work.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { STATE_COLOURS } from "./bode";
import { InputPanel, inputDrawn, inputOf, type InputDrawn } from "./input-panel";

export const RESPONSE_VIEW_TYPE = "volar.response";

/** The numbers at first: a step of one degree (or one unit of speed) over ten seconds. */
export const RESPONSE_NUMBERS = { step: "1", doublet: "", time: "10" } as const;

/** How many time steps a plot has. */
const STEPS = 200;

const PAGE = {
  viewType: RESPONSE_VIEW_TYPE,
  title: "VOLAR Time Response",
  script: "response-panel.js",
  body: `<div id="note" role="status" hidden></div>
<div id="damped" role="status" hidden></div>
<div id="toolbar" role="toolbar" aria-label="Time response plot"><div id="asked" role="group" aria-label="Response"><label>of <select id="input" title="What moves: a control, or the air along a body axis (a gust that stays)"></select></label><label>size <input id="step" title="The control's deflection in degrees, or the gust's speed in the run case's units"></label><label>doublet (s) <input id="doublet" title="Empty: a step that stays. A time makes a doublet: the size for that long, its negative as long, then zero"></label><label>time (s) <input id="time" title="The last time"></label></div><div id="damper" role="group" aria-label="Damper"><label title="A damper at work besides: this control moves by minus the gain times the state, in degrees and degrees per second">damper: <select id="damper-control"></select></label><label>on <select id="damper-state"></select></label><label>gain <input id="damper-gain" title="The damper's gain, such as -0.5; the response with it is then drawn over the one without it (volar response --damper); empty: no damper"></label><label title="The time constant of a washout filter in the damper's loop, T s / (T s + 1), which lets a lasting rate through, as that of a steady turn; empty: no filter">washout (s) <input id="damper-washout"></label><label title="The time constant of the lag with which the control follows the damper, 1 / (S s + 1); empty: it follows at once">servo (s) <input id="damper-servo"></label></div><div id="states" role="group" aria-label="States"></div><div id="options" role="group" aria-label="Options"></div></div>`,
  style: `
  #note, #damped { white-space: pre-line; }
  #damped { margin-bottom: 6px; }
  #step, #doublet, #time, #damper-gain, #damper-washout, #damper-servo { width: 4em; }
  .response { fill: none; stroke-width: 1.75; stroke-linejoin: round; }
  .without { stroke-width: 0.75; }
  .input { stroke: var(--vscode-foreground); }
  .zero { stroke-dasharray: 1 3; }${STATE_COLOURS}
  button:disabled { opacity: 0.4; cursor: default; }
  select { color: var(--vscode-dropdown-foreground); background: var(--vscode-dropdown-background); border: 1px solid var(--vscode-dropdown-border, transparent); font-family: inherit; font-size: 12px; }`,
};

/** The page's report after drawing. */
export interface ResponseDrawn extends InputDrawn {
  /** The numbers asked for. */
  readonly step: string;
  readonly doublet: string;
  readonly time: string;
  /** How each state drawn moves: `[time, value]` for each point, by state; with a damper `[time, with it, without it]`. */
  readonly points: Readonly<Record<string, readonly (readonly number[])[]>>;
  /** T3357: the damper's boxes, what is said of it ("" without a gain) and how far it turns its control at each time. */
  readonly damper: Readonly<Record<string, string>>;
  readonly damped: string;
  readonly moved: readonly number[];
}

type Numbers = Record<keyof typeof RESPONSE_NUMBERS, string>;

export class ResponsePanel extends InputPanel {
  private readonly drawn = new vscode.EventEmitter<ResponseDrawn>();
  /** Fires after each drawing. */
  readonly onDidDraw = this.drawn.event;
  /** The numbers typed last. */
  private typed: Numbers = { ...RESPONSE_NUMBERS };

  constructor(
    extensionUri: vscode.Uri,
    client: LanguageClient,
    sectionPolars?: () => boolean,
    forceOptions?: () => readonly string[],
  ) {
    const kind = { page: PAGE, method: "volar/response", words: "time response", ending: "response" } as const;
    super(extensionUri, client, kind, sectionPolars, forceOptions);
  }

  protected numbers(): Readonly<Record<string, string>> {
    return { ...this.typed };
  }

  protected take(m: Record<string, unknown>): void {
    const text = (key: keyof Numbers) => String(m[key] ?? "").trim() || RESPONSE_NUMBERS[key];
    this.typed = { step: text("step"), doublet: text("doublet"), time: text("time") };
  }

  protected request(input: string): Record<string, unknown> {
    const { step, doublet, time } = this.typed;
    // A time that is none, or not above zero, is the program's to refuse.
    const end = Number(time);
    return {
      ...inputOf(input),
      step,
      time,
      ...(doublet === "" || input.startsWith("gust:") ? {} : { doublet }),
      ...(Number.isFinite(end) && end > 0 ? { dt: String(end / STEPS) } : {}),
    };
  }

  /** For tests: pick `text` in "input", "damper-control" or "damper-state", or type it in another box. */
  type(
    box: "input" | keyof Numbers | `damper-${"control" | "state" | "gain" | "washout" | "servo"}`,
    text: string,
  ): void {
    this.post({ type: "type", box, text });
  }

  dispose(): void {
    super.dispose();
    this.drawn.dispose();
  }

  protected receive(m: { type?: string } & Record<string, unknown>): void {
    super.receive(m);
    if (m.type === "drawn") {
      this.drawn.fire({
        ...inputDrawn(m),
        step: String(m.step ?? ""),
        doublet: String(m.doublet ?? ""),
        time: String(m.time ?? ""),
        points: (m.points as ResponseDrawn["points"] | undefined) ?? {},
        damper: (m.damper as Record<string, string> | undefined) ?? {},
        damped: String(m.damped ?? ""),
        moved: Array.isArray(m.moved) ? m.moved.map(Number) : [],
      });
    } else if (m.type === "damper") {
      // T3357: the response on show with a damper at work; a page restored
      // after a reload still has its numbers.
      this.take(m);
      void this.answer(m, "damped", { ...this.request(String(m.input)), damper: m.damper });
    }
  }
}
