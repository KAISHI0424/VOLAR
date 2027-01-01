// T2845, T2846: the root locus panel: a webview that draws AVL's root map
// (media/roots.js) of every run case of a file, from the server's
// `volar/roots` answer.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { openForServer } from "../commands/run";
import { ranPolars, ranWith, trimsAlone, type ComparedRun, type RunAnswer } from "../commands/report";
import { saveEigenvalues, type SavedEigenvalues } from "./eigenvalue-file";
import type { AnimationWanted, ModesCase } from "./geometry";
import { PlotPanel, beside, fileName, type PlotPlace } from "./plot";
import { casesApart } from "./ran-files";
import { saveFile } from "../save-file";
import { movedRoots, type Move } from "./results-tables";

export const SHOW_ROOTS_COMMAND = "volar.showRootLocus";
export const ROOTS_VIEW_TYPE = "volar.roots";

const PAGE = {
  viewType: ROOTS_VIEW_TYPE,
  title: "VOLAR Root Locus",
  script: "roots-panel.js",
  body: `<div id="table" class="sideways"><table id="parameters"></table></div>
<div id="levels" hidden></div>
<div id="note" role="status" hidden></div>
<div id="toolbar" role="toolbar" aria-label="Root locus plot"><div id="limits" role="group" aria-label="Limits"><label>sigma limits <input id="x"></label><label>omega limits <input id="y"></label></div><div id="sweep" role="group" aria-label="Sweep"><label title="Draws each mode's curve over a sweep of a run case, as volar locus gives it">sweep <select id="sweep-what"></select></label><label>of case <select id="sweep-case"></select></label><label title="The control that the damper moves, by minus the gain times the state">with <select id="sweep-control"></select></label><label title="In degrees and degrees per second">on <select id="sweep-state"></select></label><label title="The time constant of a washout filter in the damper's loop, T s / (T s + 1), which lets a lasting rate through, as that of a steady turn; empty: no filter">washout (s) <input id="sweep-washout"></label><label title="The time constant of the lag with which the control follows the damper, 1 / (S s + 1); empty: it follows at once">servo (s) <input id="sweep-servo"></label><label title="FROM:TO:COUNT; an emptied box takes a range about the run case's own">range <input id="sweep-range"></label><label title="Draws this number of each mode against the swept value in a plot under the roots">plot under it <select id="sweep-lower"></select></label><label title="Trims the run case again at each speed, whose Reynolds numbers the section polars read, instead of keeping its trimmed state (slower)"><input type="checkbox" id="sweep-each">trim each speed</label></div><div id="options" role="group" aria-label="Options"></div></div>`,
  style: `
  #table { margin-bottom: 8px; }
  #parameters th { text-align: right; }
  #parameters th, #parameters td { padding: 0 16px 0 0; white-space: nowrap; }
  /* T2955: the run case stays beside its numbers, with a line where they pass under it. */
  #parameters :is(th, td):first-child { position: sticky; left: 0; z-index: 1; background: var(--vscode-editor-background); }
  #table[data-more~="left"] #parameters :is(th, td):first-child { background: linear-gradient(to left, var(--vscode-descriptionForeground) 1px, transparent 1px), var(--vscode-editor-background); }
  #note, #levels { white-space: pre-line; }
  #levels { margin-bottom: 8px; }
  .key { vertical-align: middle; }
  .half { stroke-opacity: 0.07; }
  .zero { stroke-dasharray: 1 3; }
  .root { fill: none; stroke-width: 2; }
  .moved { fill: none; stroke-width: 1; }
  #sweep-each { width: auto; margin: 0 4px 0 0; vertical-align: middle; }
  .curve { fill: none; stroke-width: 1.5; }
  .crossing, .joint { fill: none; stroke-width: 1; }
  .level { fill: none; stroke-width: 1; }
  .filter { stroke-width: 1; }
  #sweep-washout, #sweep-servo { width: 5em; }
  select { color: var(--vscode-dropdown-foreground); background: var(--vscode-dropdown-background); border: 1px solid var(--vscode-dropdown-border, transparent); font-family: inherit; font-size: 12px; }
  .selected { stroke: var(--vscode-foreground); }
  .c0 { stroke: var(--vscode-charts-red); }
  .c1 { stroke: var(--vscode-charts-orange); }
  .c2 { stroke: var(--vscode-charts-yellow); }
  .c3 { stroke: var(--vscode-charts-green); }
  .c4 { stroke: var(--vscode-terminal-ansiCyan); }
  .c5 { stroke: var(--vscode-charts-blue); }
  .c6 { stroke: var(--vscode-charts-purple); }
  .c7 { stroke: var(--vscode-terminal-ansiMagenta); }`,
};

/** The page's report after drawing. */
export interface RootsDrawn {
  /** The run cases with roots, from 1. */
  readonly cases: readonly number[];
  /** The roots drawn (a pair once). */
  readonly roots: number;
  /** T2846: the overlay file's roots drawn, and the marks over a selected root. */
  readonly crosses: number;
  readonly selected: number;
  /** The parameter table's rows, its heading first. */
  readonly parameters: readonly (readonly string[])[];
  /** Cautions and failures; "" without one. */
  readonly note: string;
  readonly limits: Readonly<Record<string, string>>;
  readonly errors: readonly string[];
  /** T2902: the lines from the compared run's roots, and the heading, which names it. */
  readonly moved: number;
  readonly title: string;
  /** T3298: the button for each case by itself: "" not there, "off", or "on" pressed. */
  readonly alone: string;
  /** T3285: a sweep's lines and the dots on them, and its boxes on show. */
  readonly curves: number;
  readonly dots: number;
  readonly sweep: Readonly<Record<string, string>>;
  /** T3294: the rings where a mode turns unstable or stable, in both plots. */
  readonly rings: number;
  /** T3774: the diamonds where an oscillation parts into two real modes, or two join. */
  readonly joints: number;
  /** T3335: each mode's level along the sweep, and the marks of the dots below Level 1, in both plots. */
  readonly levels: string;
  readonly below: number;
  /** T3347, T3365: the open circles of the own modes of a washout filter and a servo, in both plots. */
  readonly filter: number;
  /** T3290: the plot under the roots: what it draws ("" none), its lines and dots. */
  readonly lower: { readonly of: string; readonly lines: number; readonly dots: number };
  /** T3293: whether the page has a table to save. */
  readonly csv: boolean;
  /** T2887: the notes drawn on the plot. */
  readonly notes: number;
  /** T2899: where the plot is in the page. */
  readonly place: PlotPlace;
}

export class RootsPanel extends PlotPanel {
  private readonly drawn = new vscode.EventEmitter<RootsDrawn>();
  /** Fires after each drawing. */
  readonly onDidDraw = this.drawn.event;
  private readonly picked = new vscode.EventEmitter<{ uri: string; case: number; mode: number }>();
  /** T2846: fires when a click selects a root: its run case and its mode's place in the case's modes, from 0. */
  readonly onDidPickMode = this.picked.event;
  private readonly asked = new vscode.EventEmitter<AnimationWanted>();
  /** T1640: fires when the Animate button is pressed for the selected root. */
  readonly onDidAskAnimation = this.asked.event;
  private readonly wrote = new vscode.EventEmitter<SavedEigenvalues>();
  /** T3286: fires after an eigenvalue file is written, with what the message about it says. */
  readonly onDidSaveEigenvalues = this.wrote.event;
  private readonly tabled = new vscode.EventEmitter<vscode.Uri>();
  /** T3293: fires with the CSV file that Save CSV wrote. */
  readonly onDidSaveCsv = this.tabled.event;
  /** For tests: the file the next eigenvalue file goes to, without asking. */
  private eigTarget: vscode.Uri | undefined;
  /** For tests: the same for Save CSV. */
  private csvTarget: vscode.Uri | undefined;
  /** T2902: the runs that the results panel compares (undefined: none). */
  private compared: ComparedRun | undefined;
  /** The file shown. */
  private shownUri: string | undefined;
  /** T3298: whether each run case of that file is taken by itself (`volar modes --fresh`). */
  private alone = false;

  constructor(
    extensionUri: vscode.Uri,
    private readonly client: LanguageClient,
    /** T3005: whether the runs take section polars (`volar.sectionPolars`), read at each plot. */
    private readonly sectionPolars: () => boolean = () => false,
    /** T3179: AVL's force options of the runs (`volar.forceOptions`), read at each plot. */
    private readonly forceOptions: () => readonly string[] = () => [],
    /** T3335: the category and class of the modes' levels (`volar.levels`; "" none), read at each sweep. */
    private readonly levels: () => string = () => "",
  ) {
    super(extensionUri, PAGE);
  }

  /** Finds every run case's roots of `uri` and draws them; T3288: with the curves of case `over` over its speed. */
  async show(uri: vscode.Uri, over?: number): Promise<RunAnswer | null> {
    this.alone &&= uri.toString() === this.shownUri;
    return this.find(uri, over, () => this.open());
  }

  /** T3336: the roots on show and their sweep. */
  protected async redo(): Promise<unknown> {
    return this.shownUri && this.find(vscode.Uri.parse(this.shownUri));
  }

  /** What `show` does, with `open` before the page gets the roots; null too once a later one has ended it (T3503). */
  private async find(uri: vscode.Uri, over?: number, open?: () => Promise<void>): Promise<RunAnswer | null> {
    const name = fileName(uri.toString());
    const got = await this.newest(
      { uri, again: (now) => this.find(now, over, open) },
      { location: vscode.ProgressLocation.Window, title: `VOLAR: finding the roots of ${name}` },
      async (token) => {
        await openForServer(uri);
        const textDocument = { uri: uri.toString() };
        return Promise.all([
          this.roots(uri.toString(), {}, token),
          casesApart(this.client, uri.toString()),
          this.client.sendRequest<{
            controls?: readonly { name: string }[];
            header?: { cref?: number } | null;
          } | null>("volar/model", { textDocument }),
        ]);
      },
    );
    if (got === undefined) {
      return null;
    }
    const [answer, apart, model] = got;
    if (answer === null) {
      void vscode.window.showErrorMessage(`VOLAR: ${name} can't be read.`);
      return null;
    }
    this.shownUri = uri.toString();
    await open?.();
    this.post(
      {
        type: "plot",
        uri: uri.toString(),
        heading: `${name}, every run case${ranWith(answer)}`,
        result: answer.result,
        error: answer.error,
        stale: answer.stale,
        // T2867: what tells the cases of one title apart, by number.
        apart: Object.fromEntries([...apart].filter(([, text]) => text !== "")),
        moved: this.moved(),
        // T3298: the button for each case by itself: none, not pressed or pressed.
        alone: this.alone ? "on" : trimsAlone(answer.error) ? "off" : "",
        // T3166: the runs take section polars, so a sweep of the speed can trim each one.
        polars: ranPolars(answer) !== undefined,
        // T3285: what a damper can move.
        controls: (model?.controls ?? []).map((c) => c.name),
        // T3306: the chord, for a first range about the center of gravity.
        cref: model?.header?.cref,
        over,
      },
      name,
    );
    return answer;
  }

  /** The settings that every run takes. */
  private runOptions(): Record<string, unknown> {
    const forceOptions = this.forceOptions();
    return {
      ...(this.sectionPolars() ? { sectionPolars: true } : {}),
      ...(forceOptions.length > 0 ? { forceOptions } : {}),
    };
  }

  /** T3285: finds the modes of the file shown over the page's sweep, which it names by `wanted`; T3388: only over its newest one. */
  private async sweep(uri: string, m: Record<string, unknown>): Promise<void> {
    const levels = this.levels();
    const more = levels === "" ? {} : { levels };
    const answer = await this.latest.ask("sweep", (token) => this.locus(uri, m, more, token));
    if (answer !== undefined) {
      const { result = null, error = null, stale = false } = answer ?? {};
      this.post({ type: "locus", uri, wanted: m.wanted, result, error, stale });
    }
  }

  /** The server's answer about the page's sweep `m`, with `more` parameters of `volar/locus`. */
  private async locus(
    uri: string,
    m: Record<string, unknown>,
    more: object = {},
    // Not optional below: the client would send an undefined one as a parameter.
    token = new vscode.CancellationTokenSource().token,
  ): Promise<RunAnswer | null> {
    return vscode.window.withProgress(
      { location: vscode.ProgressLocation.Window, title: `VOLAR: a root locus of ${fileName(uri)}` },
      async () => {
        await openForServer(vscode.Uri.parse(uri));
        const params = { textDocument: { uri }, case: m.case, sweep: m.sweep, ...this.runOptions(), ...more };
        return this.client.sendRequest<RunAnswer | null>("volar/locus", params, token);
      },
    );
  }

  /**
   * T3286: saves the curves' roots as AVL's eigenvalue file, each value of the sweep a run case of its own, as
   * `volar locus --eig` does; T3271: without a sweep every run case's roots, as `volar modes --eig` does.
   */
  private async saveEigenvalues(uri: string, m: Record<string, unknown>): Promise<void> {
    const target = this.eigTarget;
    this.eigTarget = undefined;
    const swept = m.sweep !== undefined;
    const offered = beside(uri, `${swept ? `-case-${Number(m.case)}.locus` : ""}.eig`);
    const written = await saveEigenvalues(
      offered,
      target,
      (eig) => (swept ? this.locus(uri, m, { eig }) : this.roots(uri, { eig })),
      ({ result }) => {
        const { cases, columns, series } = (result ?? {}) as {
          cases?: readonly unknown[];
          columns?: readonly string[];
          series?: Readonly<Record<string, readonly unknown[]>>;
        };
        return cases?.length ?? series?.[columns?.[0] ?? ""]?.length ?? 0;
      },
    );
    if (written !== undefined) {
      this.wrote.fire(written);
    }
  }

  /** T3293: saves the curves' table `text`, of run case `n`, where the user says. */
  private async saveCsv(uri: string, n: number, text: string): Promise<void> {
    const target =
      this.csvTarget ??
      (await vscode.window.showSaveDialog({
        defaultUri: beside(uri, `-case-${n}.locus.csv`),
        filters: { CSV: ["csv"] },
        title: "Save the curves of the root locus as CSV",
      }));
    this.csvTarget = undefined;
    if (target !== undefined && (await saveFile(target, text))) {
      this.tabled.fire(target);
    }
  }

  /** For tests: press Save CSV, with `target` for the file. */
  saveCurves(target: vscode.Uri): void {
    this.csvTarget = target;
    this.press("options/csv");
  }

  /** The server's answer about every run case's roots, with `more` parameters of `volar/roots`. */
  private async roots(
    uri: string,
    more: object = {},
    token = new vscode.CancellationTokenSource().token,
  ): Promise<RunAnswer | null> {
    await openForServer(vscode.Uri.parse(uri));
    const fresh = this.alone ? { fresh: true } : {};
    const params = { textDocument: { uri }, ...this.runOptions(), ...fresh, ...more };
    return this.client.sendRequest<RunAnswer | null>("volar/roots", params, token);
  }

  /** For tests: press Save eigenvalue file, with `target` for the file. */
  saveEigenvalueFile(target: vscode.Uri): void {
    this.eigTarget = target;
    this.press("options/eig");
  }

  /** For tests: type `text` in a sweep's box, or pick it; T3166: a click on "each"; T3290: "lower" for the plot under the roots. */
  setSweep(
    box: "what" | "case" | "control" | "state" | "washout" | "servo" | "range" | "each" | "lower",
    text = "",
  ): void {
    this.post({ type: "sweep", box, text });
  }

  /** T2902: join the roots of the run on show to those of run `c`, which it is compared with; undefined: none. */
  compare(c: ComparedRun | undefined): void {
    this.compared = c;
    if (this.shownUri !== undefined) {
      this.post({ type: "compare", uri: this.shownUri, moved: this.moved() });
    }
  }

  /** What the page joins, or null without a comparison of two runs with modes of the file shown. */
  private moved(): { case: number; label: string; moves: Move[] } | null {
    const c = this.compared;
    const moves = c === undefined || c.uri !== this.shownUri ? [] : movedRoots(c.own?.modes, c.answer?.modes);
    return c === undefined || moves.length === 0 ? null : { case: c.case, label: c.label, moves };
  }

  /** T2846: lays the roots of the eigenvalue file `uri` over the plot. */
  async overlay(uri: vscode.Uri): Promise<void> {
    const text = Buffer.from(await vscode.workspace.fs.readFile(uri)).toString("utf8");
    const answer = await this.client.sendRequest<{ roots: readonly object[]; error: string | null }>(
      "volar/eigenvalues",
      {
        text,
      },
    );
    this.post({ type: "overlay", name: fileName(uri.toString()), roots: answer.roots, error: answer.error });
  }

  /** For tests: type `text` in the limits box of "x" (sigma) or "y" (omega). */
  setLimits(box: "x" | "y", text: string): void {
    this.post({ type: "limits", box, text });
  }

  /** For tests: the mouse on root `root` (from 0) of run case `n` (T3285: 0 for the curves' dots), with a click when `click`. */
  hover(n: number, root: number, click = false): void {
    this.post({ type: "hover", case: n, root, click });
  }

  dispose(): void {
    super.dispose();
    this.drawn.dispose();
    this.picked.dispose();
    this.asked.dispose();
    this.wrote.dispose();
    this.tabled.dispose();
  }

  protected renamed(now: (uri: string) => string): string | undefined {
    this.shownUri = this.shownUri && now(this.shownUri);
    this.compared = this.compared && { ...this.compared, uri: now(this.compared.uri) };
    return this.shownUri;
  }

  protected svgFile(): vscode.Uri | undefined {
    if (this.shownUri === undefined) {
      return undefined;
    }
    return beside(this.shownUri, ".roots.svg");
  }

  protected receive(m: { type?: string } & Record<string, unknown>): void {
    if (m.type === "animate") {
      if (this.shownUri !== undefined) {
        this.asked.fire({ uri: this.shownUri, run: m.run as ModesCase, mode: Number(m.mode) });
      }
    } else if (m.type === "drawn") {
      // A page restored after a reload says what it still shows.
      if (this.shownUri === undefined) {
        this.shownUri = typeof m.uri === "string" ? m.uri : undefined;
        this.alone = m.alone === "on";
      }
      this.drawn.fire({
        cases: Array.isArray(m.cases) ? m.cases.map(Number) : [],
        roots: Number(m.roots),
        crosses: Number(m.crosses),
        selected: Number(m.selected),
        parameters: Array.isArray(m.parameters) ? (m.parameters as string[][]) : [],
        note: String(m.note ?? ""),
        limits: (m.limits as Record<string, string> | undefined) ?? {},
        errors: Array.isArray(m.errors) ? m.errors.map(String) : [],
        moved: Number(m.moved),
        alone: String(m.alone ?? ""),
        title: String(m.title ?? ""),
        curves: Number(m.curves),
        dots: Number(m.dots),
        sweep: (m.sweep as Record<string, string> | undefined) ?? {},
        rings: Number(m.rings),
        joints: Number(m.joints),
        levels: String(m.levels ?? ""),
        below: Number(m.below),
        filter: Number(m.filter),
        lower: m.lower as RootsDrawn["lower"],
        csv: m.csv === true,
        notes: Number(m.notes),
        place: m.place as PlotPlace,
      });
    } else if (m.type === "again" && this.shownUri !== undefined) {
      void this.show(vscode.Uri.parse(this.shownUri));
    } else if (m.type === "alone" && this.shownUri !== undefined) {
      this.alone = !this.alone;
      void this.find(vscode.Uri.parse(this.shownUri));
    } else if (m.type === "sweep" && this.shownUri !== undefined) {
      void this.sweep(this.shownUri, m);
    } else if (m.type === "eig" && this.shownUri !== undefined) {
      void this.saveEigenvalues(this.shownUri, m);
    } else if (m.type === "csv" && this.shownUri !== undefined) {
      void this.saveCsv(this.shownUri, Number(m.case), String(m.text));
    } else if (m.type === "overlay") {
      void this.askOverlay();
    } else if (m.type === "pick" && this.shownUri !== undefined) {
      this.picked.fire({ uri: this.shownUri, case: Number(m.case), mode: Number(m.mode) });
    }
  }

  private async askOverlay(): Promise<void> {
    const [uri] =
      (await vscode.window.showOpenDialog({
        canSelectMany: false,
        defaultUri:
          this.shownUri === undefined ? undefined : vscode.Uri.joinPath(vscode.Uri.parse(this.shownUri), ".."),
        filters: { "Eigenvalue files": ["eig", "txt"], "All files": ["*"] },
        title: "Lay an eigenvalue file over the root locus",
      })) ?? [];
    if (uri !== undefined) {
      await this.overlay(uri);
    }
  }
}
