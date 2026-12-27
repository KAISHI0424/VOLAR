// T3350: the frequency response panel: a webview that draws how a run case's
// states answer a sine of a control or a gust (media/bode.js) from the
// server's `volar/bode` answer.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { openForServer } from "../commands/run";
import { InputPanel, inputDrawn, inputOf, type InputDrawn } from "./input-panel";

export const BODE_VIEW_TYPE = "volar.bode";

/** The frequencies at first (`volar bode --frequency`): those of the command, closer together. */
export const BODE_FREQUENCIES = "0.01:100:201";

/** The colours of the states in both responses' plots. */
export const STATE_COLOURS = `
  .c0 { stroke: var(--vscode-charts-red); }
  .c1 { stroke: var(--vscode-charts-orange); }
  .c2 { stroke: var(--vscode-charts-yellow); }
  .c3 { stroke: var(--vscode-charts-green); }
  .c4 { stroke: var(--vscode-terminal-ansiCyan); }
  .c5 { stroke: var(--vscode-charts-blue); }
  .c6 { stroke: var(--vscode-charts-purple); }
  .c7 { stroke: var(--vscode-terminal-ansiMagenta); }`;

const PAGE = {
  viewType: BODE_VIEW_TYPE,
  title: "VOLAR Frequency Response",
  script: "bode-panel.js",
  body: `<div id="note" role="status" hidden></div>
<div id="margins" role="status" hidden></div>
<div id="toolbar" role="toolbar" aria-label="Frequency response plot"><div id="asked" role="group" aria-label="Response"><label>of <select id="input" title="What moves in a sine: a control (its gains are per degree), or the air's velocity along a body axis"></select></label><label>frequencies <input id="frequency" title="The frequencies (rad/s): numbers above zero and ranges FROM:TO:COUNT, evenly spaced on a log scale, apart by commas, such as 0.01:100:201"></label></div><div id="loop" role="group" aria-label="Damper"><label title="A damper's loop: the control moves by minus the gain times this state, in degrees and degrees per second">damper on <select id="loop-state"></select></label><label>gain <input id="loop-gain" title="The damper's gain, whose gain and phase margins are then said above the plot (volar bode --loop); empty: no damper"></label><label title="The time constant of a washout filter in the damper's loop, T s / (T s + 1), which lets a lasting rate through, as that of a steady turn; empty: no filter">washout (s) <input id="loop-washout"></label></div><div id="states" role="group" aria-label="States"></div><div id="options" role="group" aria-label="Options"></div></div>`,
  style: `
  #note, #margins { white-space: pre-line; }
  #margins { margin-bottom: 6px; }
  #loop-gain, #loop-washout { width: 5em; }
  #frequency { width: 11em; }
  .bode { fill: none; stroke-width: 1.75; stroke-linejoin: round; }
  .dashed { stroke-dasharray: 6 3; }${STATE_COLOURS}
  button:disabled { opacity: 0.4; cursor: default; }
  select { color: var(--vscode-dropdown-foreground); background: var(--vscode-dropdown-background); border: 1px solid var(--vscode-dropdown-border, transparent); font-family: inherit; font-size: 12px; }`,
};

/** The page's report after drawing. */
export interface BodeDrawn extends InputDrawn {
  /** The frequencies asked for. */
  readonly frequency: string;
  /** What each state drawn answers: `[frequency, gain, phase]` for each point, by state. */
  readonly points: Readonly<Record<string, readonly (readonly number[])[]>>;
  /** T3351: the damper's boxes on show (none for a gust) and what is said of its margins; "" without a gain. */
  readonly loop: Readonly<Record<string, string>>;
  readonly margins: string;
}

export class BodePanel extends InputPanel {
  private readonly drawn = new vscode.EventEmitter<BodeDrawn>();
  /** Fires after each drawing. */
  readonly onDidDraw = this.drawn.event;
  /** The frequencies typed last. */
  private frequency = BODE_FREQUENCIES;

  constructor(
    extensionUri: vscode.Uri,
    client: LanguageClient,
    sectionPolars?: () => boolean,
    forceOptions?: () => readonly string[],
  ) {
    const kind = { page: PAGE, method: "volar/bode", words: "frequency response", ending: "bode" } as const;
    super(extensionUri, client, kind, sectionPolars, forceOptions);
  }

  protected numbers(): Readonly<Record<string, string>> {
    return { frequency: this.frequency };
  }

  protected take(m: Record<string, unknown>): void {
    this.frequency = String(m.frequency).trim() || BODE_FREQUENCIES;
  }

  protected request(input: string): Record<string, unknown> {
    return { ...inputOf(input), frequency: this.frequency };
  }

  /** T3351: finds the margins of the page's damper `m.loop`, of what the plot on show moves and over its frequencies. */
  private async margins(at: { uri: string; case: number }, m: Record<string, unknown>): Promise<void> {
    await openForServer(vscode.Uri.parse(at.uri));
    const asked = { ...inputOf(String(m.input)), frequency: m.frequency, loop: m.loop };
    const { result = null, error = null } = (await this.ask(at.uri, at.case, asked)) ?? {};
    this.post({ type: "margins", ...at, input: m.input, frequency: m.frequency, loop: m.loop, result, error });
  }

  /** For tests: pick `text` in "input" or "loop-state", or type it in another box. */
  type(box: "input" | "frequency" | "loop-state" | "loop-gain" | "loop-washout", text: string): void {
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
        frequency: String(m.frequency ?? ""),
        points: (m.points as BodeDrawn["points"] | undefined) ?? {},
        loop: (m.loop as Record<string, string> | undefined) ?? {},
        margins: String(m.margins ?? ""),
      });
    } else if (m.type === "loop" && this.shown !== undefined) {
      void this.margins(this.shown, m);
    }
  }
}
