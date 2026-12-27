// T3350: the frequency response panel: a webview that draws how a run case's
// states answer a sine of a control or a gust (media/bode.js) from the
// server's `volar/bode` answer.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { ranWith, type RunAnswer } from "../commands/report";
import { openForServer } from "../commands/run";
import { PlotPanel, beside, fileName, type PlotPlace } from "./plot";
import { casesApart } from "./ran-files";

export const BODE_VIEW_TYPE = "volar.bode";

/** The frequencies at first (`volar bode --frequency`): those of the command, closer together. */
export const BODE_FREQUENCIES = "0.01:100:201";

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
  .dashed { stroke-dasharray: 6 3; }
  .c0 { stroke: var(--vscode-charts-red); }
  .c1 { stroke: var(--vscode-charts-orange); }
  .c2 { stroke: var(--vscode-charts-yellow); }
  .c3 { stroke: var(--vscode-charts-green); }
  .c4 { stroke: var(--vscode-terminal-ansiCyan); }
  .c5 { stroke: var(--vscode-charts-blue); }
  .c6 { stroke: var(--vscode-charts-purple); }
  .c7 { stroke: var(--vscode-terminal-ansiMagenta); }
  button:disabled { opacity: 0.4; cursor: default; }
  select { color: var(--vscode-dropdown-foreground); background: var(--vscode-dropdown-background); border: 1px solid var(--vscode-dropdown-border, transparent); font-family: inherit; font-size: 12px; }`,
};

/** The page's report after drawing. */
export interface BodeDrawn {
  readonly title: string;
  /** What moves ("control:elevator", "gust:w"), what there is to pick, and the frequencies asked for. */
  readonly input: string;
  readonly inputs: readonly string[];
  readonly frequency: string;
  /** The states drawn and those that the input does not move. */
  readonly states: readonly string[];
  readonly still: readonly string[];
  /** What each state drawn answers: `[frequency, gain, phase]` for each point, by state. */
  readonly points: Readonly<Record<string, readonly (readonly number[])[]>>;
  /** The program's messages and cautions; "" without one. */
  readonly note: string;
  /** T3351: the damper's boxes on show (none for a gust) and what is said of its margins; "" without a gain. */
  readonly loop: Readonly<Record<string, string>>;
  readonly margins: string;
  readonly notes: number;
  readonly place: PlotPlace;
}

/** What a page's input "control:NAME" or "gust:AXIS" is in a `volar/bode` request. */
function inputOf(text: string): Record<string, string> {
  const at = text.indexOf(":");
  return { [text.slice(0, at)]: text.slice(at + 1) };
}

export class BodePanel extends PlotPanel {
  private readonly drawn = new vscode.EventEmitter<BodeDrawn>();
  /** Fires after each drawing. */
  readonly onDidDraw = this.drawn.event;
  private readonly tabled = new vscode.EventEmitter<vscode.Uri>();
  /** Fires with the CSV file that Save CSV wrote. */
  readonly onDidSaveCsv = this.tabled.event;
  /** For tests: the file the next Save CSV writes, without asking. */
  private csvTarget: vscode.Uri | undefined;
  /** The file and the case shown. */
  private shown: { uri: string; case: number } | undefined;
  /** What was picked last to move in each file's plot, by URI, and the frequencies typed last. */
  private readonly inputs = new Map<string, string>();
  private frequency = BODE_FREQUENCIES;

  constructor(
    extensionUri: vscode.Uri,
    private readonly client: LanguageClient,
    /** Whether the runs take section polars (`volar.sectionPolars`) and AVL's force options (`volar.forceOptions`), read at each plot. */
    private readonly sectionPolars: () => boolean = () => false,
    private readonly forceOptions: () => readonly string[] = () => [],
  ) {
    super(extensionUri, PAGE);
  }

  /** Works out the response of run case `n` of `uri` and draws it. */
  async show(uri: vscode.Uri, n: number): Promise<RunAnswer | null> {
    return this.solve(uri, n, () => this.open());
  }

  /** Works out the response on show again, where the panel is; nothing without one. */
  async resolve(): Promise<void> {
    if (this.visible && this.shown !== undefined) {
      await this.solve(vscode.Uri.parse(this.shown.uri), this.shown.case);
    }
  }

  /** What `show` does, with `open` before the page gets the response. */
  private async solve(uri: vscode.Uri, n: number, open?: () => Promise<void>): Promise<RunAnswer | null> {
    const name = fileName(uri.toString());
    const textDocument = { uri: uri.toString() };
    const { frequency } = this;
    const { answer, apart, controls, input } = await vscode.window.withProgress(
      { location: vscode.ProgressLocation.Window, title: `VOLAR: the frequency response of ${name} case ${n}` },
      async () => {
        await openForServer(uri);
        const model = await this.client.sendRequest<{ controls?: readonly { name: string }[] } | null>("volar/model", {
          textDocument,
        });
        const names = (model?.controls ?? []).map((c) => c.name);
        // What was picked last, a control where the model still has it; else its elevator, its first control, or a gust.
        const last = this.inputs.get(uri.toString()) ?? "";
        const first = names.find((c) => /^elev/i.test(c)) ?? names[0];
        const own = first === undefined ? "gust:w" : `control:${first}`;
        const moved = last.startsWith("gust:") || names.includes(last.slice("control:".length)) ? last : own;
        const [response, texts] = await Promise.all([
          this.ask(uri.toString(), n, { ...inputOf(moved), frequency }),
          casesApart(this.client, uri.toString()),
        ]);
        return { answer: response, apart: texts, controls: names, input: moved };
      },
    );
    if (answer === null) {
      void vscode.window.showErrorMessage(`VOLAR: ${name} can't be read.`);
      return null;
    }
    this.shown = { uri: uri.toString(), case: n };
    const title = apart.get(n) ?? "";
    await open?.();
    this.post(
      {
        type: "plot",
        uri: uri.toString(),
        case: n,
        input,
        frequency,
        controls,
        heading: `${name}, case ${n}${title === "" ? "" : `: ${title}`}${ranWith(answer)}`,
        result: answer.result,
        error: answer.error,
        stale: answer.stale,
      },
      name,
    );
    return answer;
  }

  /** The server's answer to `input` (of a `volar/bode` request) of run case `n` of `uri`, with the runs' settings. */
  private ask(uri: string, n: number, input: Record<string, unknown>): Promise<RunAnswer | null> {
    const forceOptions = this.forceOptions();
    return this.client.sendRequest<RunAnswer | null>("volar/bode", {
      textDocument: { uri },
      case: n,
      input: { ...input, degrees: true },
      ...(this.sectionPolars() ? { sectionPolars: true } : {}),
      ...(forceOptions.length > 0 ? { forceOptions } : {}),
    });
  }

  /** T3351: finds the margins of the page's damper `m.loop`, of what the plot on show moves and over its frequencies. */
  private async margins(at: { uri: string; case: number }, m: Record<string, unknown>): Promise<void> {
    await openForServer(vscode.Uri.parse(at.uri));
    const asked = { ...inputOf(String(m.input)), frequency: m.frequency, loop: m.loop };
    const { result = null, error = null } = (await this.ask(at.uri, at.case, asked)) ?? {};
    this.post({ type: "margins", ...at, input: m.input, frequency: m.frequency, loop: m.loop, result, error });
  }

  /** Saves the table `text` of the response where the user says. */
  private async saveCsv(at: { uri: string; case: number }, text: string): Promise<void> {
    const target =
      this.csvTarget ??
      (await vscode.window.showSaveDialog({
        defaultUri: beside(at.uri, `-case-${at.case}.bode.csv`),
        filters: { CSV: ["csv"] },
        title: "Save the frequency response as CSV",
      }));
    this.csvTarget = undefined;
    if (target !== undefined) {
      await vscode.workspace.fs.writeFile(target, Buffer.from(text, "utf8"));
      this.tabled.fire(target);
    }
  }

  /** For tests: press Save CSV, with `target` for the file. */
  saveTable(target: vscode.Uri): void {
    this.csvTarget = target;
    this.press("options/csv");
  }

  /** For tests: pick `text` in "input" or "loop-state", or type it in another box. */
  type(box: "input" | "frequency" | "loop-state" | "loop-gain" | "loop-washout", text: string): void {
    this.post({ type: "type", box, text });
  }

  /** For tests: the mouse on the point of state `state` at frequency `k` (from 0). */
  hover(state: string, k: number): void {
    this.post({ type: "hover", state, k });
  }

  dispose(): void {
    super.dispose();
    this.drawn.dispose();
    this.tabled.dispose();
  }

  protected svgFile(): vscode.Uri | undefined {
    return this.shown === undefined ? undefined : beside(this.shown.uri, `-case-${this.shown.case}.bode.svg`);
  }

  protected receive(m: { type?: string } & Record<string, unknown>): void {
    if (m.type === "drawn") {
      // A page restored after a reload says what it still shows.
      if (this.shown === undefined && typeof m.uri === "string") {
        this.shown = { uri: m.uri, case: Number(m.case) };
        this.inputs.set(m.uri, String(m.input));
        this.frequency = String(m.frequency);
      }
      const names = (v: unknown) => (Array.isArray(v) ? v.map(String) : []);
      this.drawn.fire({
        title: String(m.title ?? ""),
        input: String(m.input ?? ""),
        inputs: names(m.inputs),
        frequency: String(m.frequency ?? ""),
        states: names(m.states),
        still: names(m.still),
        points: (m.points as BodeDrawn["points"] | undefined) ?? {},
        note: String(m.note ?? ""),
        loop: (m.loop as Record<string, string> | undefined) ?? {},
        margins: String(m.margins ?? ""),
        notes: Number(m.notes),
        place: m.place as PlotPlace,
      });
    } else if (m.type === "again" && this.shown !== undefined) {
      this.inputs.set(this.shown.uri, String(m.input));
      this.frequency = String(m.frequency).trim() || BODE_FREQUENCIES;
      void this.show(vscode.Uri.parse(this.shown.uri), this.shown.case);
    } else if (m.type === "loop" && this.shown !== undefined) {
      void this.margins(this.shown, m);
    } else if (m.type === "csv" && this.shown !== undefined) {
      void this.saveCsv(this.shown, String(m.text));
    }
  }
}
