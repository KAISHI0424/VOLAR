// T2845, T2846: the root locus panel: a webview that draws AVL's root map
// (media/roots.js) of every run case of a file, from the server's
// `volar/roots` answer.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { openForServer } from "../commands/run";
import { ranWith, type ComparedRun, type RunAnswer } from "../commands/report";
import type { AnimationWanted, ModesCase } from "./geometry";
import { PlotPanel, fileName, type PlotPlace } from "./plot";
import { casesApart } from "./ran-files";
import { movedRoots, type Move } from "./results-tables";

export const SHOW_ROOTS_COMMAND = "volar.showRootLocus";
export const ROOTS_VIEW_TYPE = "volar.roots";

const PAGE = {
  viewType: ROOTS_VIEW_TYPE,
  title: "VOLAR Root Locus",
  script: "roots-panel.js",
  body: `<div id="table"><table id="parameters"></table></div>
<div id="note" role="status" hidden></div>
<div id="toolbar" role="toolbar" aria-label="Root locus plot"><div id="limits" role="group" aria-label="Limits"><label>sigma limits <input id="x"></label><label>omega limits <input id="y"></label></div><div id="sweep" role="group" aria-label="Sweep"><label title="Draws each mode's curve over a sweep of a run case, as volar locus gives it">sweep <select id="sweep-what"></select></label><label>of case <select id="sweep-case"></select></label><label title="The control that the damper moves, by minus the gain times the state">with <select id="sweep-control"></select></label><label title="In degrees and degrees per second">on <select id="sweep-state"></select></label><label title="FROM:TO:COUNT; an emptied box takes a range about the run case's own">range <input id="sweep-range"></label></div><div id="options" role="group" aria-label="Options"></div></div>`,
  style: `
  #table { overflow-x: auto; margin-bottom: 8px; }
  #parameters th { text-align: right; }
  #parameters th, #parameters td { padding: 0 16px 0 0; white-space: nowrap; }
  #note { white-space: pre-line; }
  .key { vertical-align: middle; }
  .half { stroke-opacity: 0.07; }
  .zero { stroke-dasharray: 1 3; }
  .root { fill: none; stroke-width: 2; }
  .moved { fill: none; stroke-width: 1; }
  .curve { fill: none; stroke-width: 1.5; }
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
  /** T3285: a sweep's lines and the dots on them, and its boxes on show. */
  readonly curves: number;
  readonly dots: number;
  readonly sweep: Readonly<Record<string, string>>;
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
  /** T2902: the runs that the results panel compares (undefined: none). */
  private compared: ComparedRun | undefined;
  /** The file shown. */
  private shownUri: string | undefined;

  constructor(
    extensionUri: vscode.Uri,
    private readonly client: LanguageClient,
    /** T3005: whether the runs take section polars (`volar.sectionPolars`), read at each plot. */
    private readonly sectionPolars: () => boolean = () => false,
    /** T3179: AVL's force options of the runs (`volar.forceOptions`), read at each plot. */
    private readonly forceOptions: () => readonly string[] = () => [],
  ) {
    super(extensionUri, PAGE);
  }

  /** Finds every run case's roots of `uri` and draws them. */
  async show(uri: vscode.Uri): Promise<RunAnswer | null> {
    const name = fileName(uri.toString());
    const [answer, apart, model] = await vscode.window.withProgress(
      { location: vscode.ProgressLocation.Window, title: `VOLAR: finding the roots of ${name}` },
      async () => {
        await openForServer(uri);
        const textDocument = { uri: uri.toString() };
        return Promise.all([
          this.client.sendRequest<RunAnswer | null>("volar/roots", { textDocument, ...this.runOptions() }),
          casesApart(this.client, uri.toString()),
          this.client.sendRequest<{ controls?: readonly { name: string }[] } | null>("volar/model", { textDocument }),
        ]);
      },
    );
    if (answer === null) {
      void vscode.window.showErrorMessage(`VOLAR: ${name} can't be read.`);
      return null;
    }
    this.shownUri = uri.toString();
    await this.open();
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
        // T3285: what a damper can move.
        controls: (model?.controls ?? []).map((c) => c.name),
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

  /** T3285: finds the modes of the file shown over the page's sweep, which it names by `wanted`. */
  private async sweep(uri: string, m: Record<string, unknown>): Promise<void> {
    const answer = await vscode.window.withProgress(
      { location: vscode.ProgressLocation.Window, title: `VOLAR: a root locus of ${fileName(uri)}` },
      async () => {
        await openForServer(vscode.Uri.parse(uri));
        return this.client.sendRequest<RunAnswer | null>("volar/locus", {
          textDocument: { uri },
          case: m.case,
          sweep: m.sweep,
          ...this.runOptions(),
        });
      },
    );
    const { result = null, error = null, stale = false } = answer ?? {};
    this.post({ type: "locus", uri, wanted: m.wanted, result, error, stale });
  }

  /** For tests: type `text` in a sweep's box, or pick it. */
  setSweep(box: "what" | "case" | "control" | "state" | "range", text: string): void {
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
  }

  protected svgFile(): vscode.Uri | undefined {
    if (this.shownUri === undefined) {
      return undefined;
    }
    const name = fileName(this.shownUri).replace(/\.[^.]*$/, "");
    return vscode.Uri.joinPath(vscode.Uri.parse(this.shownUri), "..", `${name}.roots.svg`);
  }

  protected receive(m: { type?: string } & Record<string, unknown>): void {
    if (m.type === "animate") {
      if (this.shownUri !== undefined) {
        this.asked.fire({ uri: this.shownUri, run: m.run as ModesCase, mode: Number(m.mode) });
      }
    } else if (m.type === "drawn") {
      // A page restored after a reload says what it still shows.
      this.shownUri ??= typeof m.uri === "string" ? m.uri : undefined;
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
        title: String(m.title ?? ""),
        curves: Number(m.curves),
        dots: Number(m.dots),
        sweep: (m.sweep as Record<string, string> | undefined) ?? {},
        notes: Number(m.notes),
        place: m.place as PlotPlace,
      });
    } else if (m.type === "again" && this.shownUri !== undefined) {
      void this.show(vscode.Uri.parse(this.shownUri));
    } else if (m.type === "sweep" && this.shownUri !== undefined) {
      void this.sweep(this.shownUri, m);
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
