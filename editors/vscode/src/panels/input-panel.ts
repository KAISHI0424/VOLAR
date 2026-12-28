// T3354: what the frequency response (T3350) and the time response panels
// share: a run case, a control or a gust that moves in it, picked in the page
// and kept per file, the request to the server and the saved table.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { ranWith, type RunAnswer } from "../commands/report";
import { openForServer } from "../commands/run";
import { PlotPanel, beside, fileName, type PlotPage, type PlotPlace } from "./plot";
import { casesApart } from "./ran-files";

/** What a panel is of. */
export interface InputPanelKind {
  readonly page: PlotPage;
  /** The server's request. */
  readonly method: "volar/bode" | "volar/response";
  /** What it draws, in words. */
  readonly words: string;
  /** What the saved files' names have before their extension. */
  readonly ending: string;
}

/** The part of a page's report after drawing that both panels have. */
export interface InputDrawn {
  readonly title: string;
  /** What moves ("control:elevator", "gust:w") and what there is to pick. */
  readonly input: string;
  readonly inputs: readonly string[];
  /** The states drawn and those that the input does not move. */
  readonly states: readonly string[];
  readonly still: readonly string[];
  /** T3356: what the plots under each other span, by part ("gain", "phase", "input", "damper", a state): of a log axis the exponents of ten. */
  readonly axes: Readonly<Record<string, { readonly x: readonly number[]; readonly y: readonly number[] }>>;
  /** The program's messages and cautions; "" without one. */
  readonly note: string;
  readonly notes: number;
  readonly place: PlotPlace;
}

type Message = { type?: string } & Record<string, unknown>;

/** What a page's input "control:NAME" or "gust:AXIS" is in a request. */
export function inputOf(text: string): Record<string, string> {
  const at = text.indexOf(":");
  return { [text.slice(0, at)]: text.slice(at + 1) };
}

/** The shared part of the page's report `m`. */
export function inputDrawn(m: Message): InputDrawn {
  const names = (v: unknown) => (Array.isArray(v) ? v.map(String) : []);
  return {
    title: String(m.title ?? ""),
    input: String(m.input ?? ""),
    inputs: names(m.inputs),
    states: names(m.states),
    still: names(m.still),
    axes: (m.axes as InputDrawn["axes"] | undefined) ?? {},
    note: String(m.note ?? ""),
    notes: Number(m.notes),
    place: m.place as PlotPlace,
  };
}

export abstract class InputPanel extends PlotPanel {
  private readonly tabled = new vscode.EventEmitter<vscode.Uri>();
  /** Fires with the CSV file that Save CSV wrote. */
  readonly onDidSaveCsv = this.tabled.event;
  /** For tests: the file the next Save CSV writes, without asking. */
  private csvTarget: vscode.Uri | undefined;
  /** The file and the case shown. */
  protected shown: { readonly uri: string; readonly case: number } | undefined;
  /** What was picked last to move in each file's plot, by URI. */
  private readonly inputs = new Map<string, string>();

  constructor(
    extensionUri: vscode.Uri,
    private readonly client: LanguageClient,
    private readonly kind: InputPanelKind,
    /** Whether the runs take section polars (`volar.sectionPolars`) and AVL's force options (`volar.forceOptions`), read at each plot. */
    private readonly sectionPolars: () => boolean = () => false,
    private readonly forceOptions: () => readonly string[] = () => [],
  ) {
    super(extensionUri, kind.page);
  }

  /** The numbers typed last, for the page. */
  protected abstract numbers(): Readonly<Record<string, string>>;
  /** Takes the numbers of the page's message `m`: those typed, or that a restored page still shows. */
  protected abstract take(m: Message): void;
  /** The numbers as the request's `input` has them, beside what moves (`input`). */
  protected abstract request(input: string): Record<string, unknown>;

  /** Works out the response of run case `n` of `uri` and draws it. */
  async show(uri: vscode.Uri, n: number): Promise<RunAnswer | null> {
    return this.solve(uri, n, () => this.open());
  }

  protected async redo(): Promise<unknown> {
    return this.shown && this.solve(vscode.Uri.parse(this.shown.uri), this.shown.case);
  }

  /** What `show` does, with `open` before the page gets the response; null too once a later one has ended it (T3388). */
  private async solve(uri: vscode.Uri, n: number, open?: () => Promise<void>): Promise<RunAnswer | null> {
    const name = fileName(uri.toString());
    const numbers = this.numbers();
    const title = `VOLAR: the ${this.kind.words} of ${name} case ${n}`;
    const progress = { location: vscode.ProgressLocation.Window, title };
    const work = async (token: vscode.CancellationToken) => {
      await openForServer(uri);
      const model = await this.client.sendRequest<{ controls?: readonly { name: string }[] } | null>("volar/model", {
        textDocument: { uri: uri.toString() },
      });
      const controls = (model?.controls ?? []).map((c) => c.name);
      // What was picked last, a control where the model still has it; else its elevator, its first control, or a gust.
      const last = this.inputs.get(uri.toString()) ?? "";
      const first = controls.find((c) => /^elev/i.test(c)) ?? controls[0];
      const own = first === undefined ? "gust:w" : `control:${first}`;
      const input = last.startsWith("gust:") || controls.includes(last.slice("control:".length)) ? last : own;
      const [answer, apart] = await Promise.all([
        this.ask(uri.toString(), n, this.request(input), token),
        casesApart(this.client, uri.toString()),
      ]);
      return { answer, apart, controls, input };
    };
    const got = await this.newest({ uri, again: (now) => this.solve(now, n, open) }, progress, work);
    if (got === undefined) {
      return null;
    }
    const { answer, apart, controls, input } = got;
    if (answer === null) {
      void vscode.window.showErrorMessage(`VOLAR: ${name} can't be read.`);
      return null;
    }
    this.shown = { uri: uri.toString(), case: n };
    const words = apart.get(n) ?? "";
    await open?.();
    this.post(
      {
        type: "plot",
        uri: uri.toString(),
        case: n,
        input,
        ...numbers,
        controls,
        heading: `${name}, case ${n}${words === "" ? "" : `: ${words}`}${ranWith(answer)}`,
        result: answer.result,
        error: answer.error,
        stale: answer.stale,
      },
      name,
    );
    return answer;
  }

  /** The server's answer to `input` (of a request) of run case `n` of `uri`, angles in degrees, with the runs' settings. */
  private ask(
    uri: string,
    n: number,
    input: Record<string, unknown>,
    token: vscode.CancellationToken,
  ): Promise<RunAnswer | null> {
    const forceOptions = this.forceOptions();
    const params = {
      textDocument: { uri },
      case: n,
      input: { ...input, degrees: true },
      ...(this.sectionPolars() ? { sectionPolars: true } : {}),
      ...(forceOptions.length > 0 ? { forceOptions } : {}),
    };
    return this.client.sendRequest<RunAnswer | null>(this.kind.method, params, token);
  }

  /**
   * Asks the server for `input` too, of the case on show, for the page's
   * message `m`, and posts the answer as `type` with what the message had;
   * only the newest message of a `type` gets one.
   */
  protected async answer(m: Message, type: string, input: Record<string, unknown>): Promise<void> {
    const at = this.shown;
    if (at === undefined) {
      return;
    }
    await openForServer(vscode.Uri.parse(at.uri));
    const answer = await this.latest.ask(type, (token) => this.ask(at.uri, at.case, input, token));
    if (answer !== undefined) {
      const { result = null, error = null } = answer ?? {};
      this.post({ ...m, ...at, type, result, error });
    }
  }

  /** Saves the table `text` of the response where the user says. */
  private async saveCsv(at: { readonly uri: string; readonly case: number }, text: string): Promise<void> {
    const target =
      this.csvTarget ??
      (await vscode.window.showSaveDialog({
        defaultUri: beside(at.uri, `-case-${at.case}.${this.kind.ending}.csv`),
        filters: { CSV: ["csv"] },
        title: `Save the ${this.kind.words} as CSV`,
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

  /** For tests: the mouse on the point of state `state` at number `k` (from 0). */
  hover(state: string, k: number): void {
    this.post({ type: "hover", state, k });
  }

  dispose(): void {
    super.dispose();
    this.tabled.dispose();
  }

  protected renamed(now: (uri: string) => string): string | undefined {
    this.shown = this.shown && { ...this.shown, uri: now(this.shown.uri) };
    const inputs = [...this.inputs].map(([uri, input]) => [now(uri), input] as const);
    this.inputs.clear();
    inputs.forEach(([uri, input]) => this.inputs.set(uri, input));
    return this.shown?.uri;
  }

  protected svgFile(): vscode.Uri | undefined {
    return this.shown === undefined
      ? undefined
      : beside(this.shown.uri, `-case-${this.shown.case}.${this.kind.ending}.svg`);
  }

  protected receive(m: Message): void {
    if (m.type === "drawn") {
      // A page restored after a reload says what it still shows.
      if (this.shown === undefined && typeof m.uri === "string") {
        this.shown = { uri: m.uri, case: Number(m.case) };
        this.inputs.set(m.uri, String(m.input));
        this.take(m);
      }
    } else if (m.type === "again" && this.shown !== undefined) {
      this.inputs.set(this.shown.uri, String(m.input));
      this.take(m);
      void this.show(vscode.Uri.parse(this.shown.uri), this.shown.case);
    } else if (m.type === "csv" && this.shown !== undefined) {
      void this.saveCsv(this.shown, String(m.text));
    }
  }
}
