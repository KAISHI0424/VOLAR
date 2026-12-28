// T2842: the Trefftz plane panel: a webview that draws AVL's Trefftz plane
// plot (media/trefftz.js) of a file's last run. The geometry is asked from
// the server at each run, so a later edit doesn't move the plot's strips.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import type { ComparedRun, RunEvent } from "../commands/report";
import { caseName } from "../tree/nodes";
import { PlotPanel, fileName, type PlotPlace } from "./plot";
import { RanFiles } from "./ran-files";

export const SHOW_TREFFTZ_COMMAND = "volar.showTrefftz";
export const TREFFTZ_VIEW_TYPE = "volar.trefftz";

const PAGE = {
  viewType: TREFFTZ_VIEW_TYPE,
  title: "VOLAR Trefftz Plane",
  script: "trefftz-panel.js",
  body: `<div id="tables"><table id="numbers"></table><table id="controls"></table></div>
<div id="note" role="status" hidden></div>
<div id="toolbar" role="toolbar" aria-label="Trefftz plane plot"><div id="views" role="group" aria-label="View"></div><div id="curves" role="group" aria-label="Curves"></div><div id="limits" role="group" aria-label="Limits"><label><span id="across-name">y limits</span> <input id="across"></label><label>cl limits <input id="load"></label></div><div id="options" role="group" aria-label="Options"></div></div>`,
  style: `
  #tables { display: flex; flex-wrap: wrap; align-items: flex-start; column-gap: 28px; margin-bottom: 8px; overflow-x: auto; }
  #tables td:last-child { padding-right: 0; }
  .key { vertical-align: middle; }
  .curve { fill: none; stroke-width: 2; stroke-linejoin: round; }
  .arrow { stroke-width: 1.25; }
  .other { fill: none; stroke-width: 1; stroke-opacity: 0.7; }
  .orange { stroke: var(--vscode-charts-orange); }
  .red { stroke: var(--vscode-charts-red); }
  .green { stroke: var(--vscode-charts-green); }
  .blue { stroke: var(--vscode-charts-blue); }`,
};

/** The page's report after drawing. */
export interface TrefftzDrawn {
  /** T2863: the heading's text: "vanilla.avl, case 2: beta 5". */
  readonly title: string;
  /** "y", "z" or "trace". */
  readonly view: string;
  /** The curves shown (keys of media/trefftz.js CURVES). */
  readonly shown: readonly string[];
  readonly surfaces: number;
  /** The lines drawn (a rear view: a trace per surface and an arrow per strip). */
  readonly curves: number;
  /** The places a hover finds a strip at. */
  readonly points: number;
  /** T2903: the thin lines of the run compared with it. */
  readonly others: number;
  /** T2882: the points marked of the strip chosen by a click. */
  readonly chosen: number;
  /** Why nothing is drawn, or a caution; "" without one. */
  readonly note: string;
  /** T2844: the surface numbers drawn. */
  readonly numbers: number;
  /** T2844: the heading's rows, then the controls': names and numbers in turn. */
  readonly heading: readonly (readonly string[])[];
  /** T2844: the limits typed for each axis ("auto" for its own) and why one was refused. */
  readonly limits: Readonly<Record<string, string>>;
  readonly errors: readonly string[];
  /** T2887: the notes drawn on the plot. */
  readonly notes: number;
  /** T2899: where the plot is in the page. */
  readonly place: PlotPlace;
}

/** The one case of `volar solve --json` in a run's answer, or null. */
function caseOf(answer: RunEvent["answer"]): Record<string, unknown> | null {
  const cases = (answer?.result as { cases?: unknown[] } | null | undefined)?.cases;
  return answer?.ok === true && Array.isArray(cases) ? ((cases[0] as Record<string, unknown>) ?? null) : null;
}

/** The plot's heading: the file, the case, its title and (T2863) what tells it from others of that title. */
export function trefftzHeading(uri: string, n: number, run: Record<string, unknown>, apart = ""): string {
  const title = caseName(typeof run.title === "string" ? run.title : "", apart);
  return `${fileName(uri)}, case ${n}${title === "" ? "" : `: ${title}`}`;
}

/** T2880: the strip marked for the other panels, and how many of its points are. */
export interface TrefftzMarked {
  readonly at: { readonly surface: number; readonly strip: number } | null;
  readonly points: number;
}

export class TrefftzPanel extends PlotPanel {
  private readonly drawn = new vscode.EventEmitter<TrefftzDrawn>();
  /** Fires after each drawing. */
  readonly onDidDraw = this.drawn.event;
  private readonly picked = new vscode.EventEmitter<{ uri: string; case: number; surface: number; strip: number }>();
  /** Fires when a click picks a strip (surface and strip from 0). */
  readonly onDidPickStrip = this.picked.event;
  private readonly under = new vscode.EventEmitter<{
    uri: string;
    case: number;
    surface: number;
    strip: number;
  } | null>();
  /** T2874: fires when the mouse comes on another strip's point (surface and strip from 0), or leaves it (null). */
  readonly onDidHoverStrip = this.under.event;
  private readonly marked = new vscode.EventEmitter<TrefftzMarked>();
  private readonly chosen = new vscode.EventEmitter<TrefftzMarked>();
  /** T2882: fires when another strip is chosen: by a click, {@link choose} or Escape (null). */
  readonly onDidChoose = this.chosen.event;
  /** T2880: fires after {@link markStrip}. */
  readonly onDidMark = this.marked.event;
  /** Each file's last solved run with its geometry, by URI. */
  private readonly plots = new Map<string, { case: number; message: Record<string, unknown> }>();
  /** The runs whose geometry is still on its way, by URI: the newest of each file. */
  private readonly coming = new Map<string, Promise<void>>();
  /** T2863: whether each file still is the one that ran. */
  private readonly files = new RanFiles();
  /** T2903: the run the results panel compares with (undefined: none). */
  private compared: ComparedRun | undefined;
  /** The file and the case shown. */
  private shown: { uri: string; case: number } | undefined;

  constructor(
    extensionUri: vscode.Uri,
    private readonly client: LanguageClient,
  ) {
    super(extensionUri, PAGE);
  }

  /** The case of `uri` the panel can show without a run. */
  caseOf(uri: vscode.Uri): number | undefined {
    return this.plots.get(uri.toString())?.case;
  }

  /** The case drawn last, for tests. */
  get shownCase(): number | undefined {
    return this.shown?.case;
  }

  /** Keeps run `e` for its file; an open panel turns to it. */
  async ran(e: RunEvent): Promise<void> {
    const run = caseOf(e.answer);
    if (run === null) {
      return;
    }
    this.files.ran(e.uri);
    const mine = this.keep(e, run, () => this.coming.get(e.uri) === mine);
    this.coming.set(e.uri, mine);
    try {
      await mine;
    } finally {
      if (this.coming.get(e.uri) === mine) {
        this.coming.delete(e.uri);
      }
    }
  }

  /** Keeps the plot of `run` unless a later run of the file came meanwhile. */
  private async keep(e: RunEvent, run: Record<string, unknown>, newest: () => boolean): Promise<void> {
    const geometry = await this.client.sendRequest<unknown>("volar/geometry", { textDocument: { uri: e.uri } });
    if (!newest()) {
      return;
    }
    this.plots.set(e.uri, {
      case: e.case,
      message: {
        type: "plot",
        uri: e.uri,
        heading: trefftzHeading(e.uri, e.case, run, e.apart),
        apart: e.apart,
        geometry,
        run,
        stale: e.answer?.stale === true,
      },
    });
    if (this.visible) {
      this.draw(e.uri);
    }
  }

  /** T2863: the files may have changed: the note says when the one shown did since its run. */
  edited(): void {
    if (this.visible && this.shown !== undefined) {
      this.post({ type: "changed", uri: this.shown.uri, changed: this.files.changed(this.shown.uri) });
    }
  }

  /** Opens the panel (or brings it forward) with the last run of `uri`, never first with the run before it. */
  async show(uri: vscode.Uri): Promise<void> {
    await this.coming.get(uri.toString())?.catch(() => undefined);
    await this.open();
    this.draw(uri.toString());
  }

  /** T2903: draw run `c` thin behind the run it is compared with, wherever that is on show; undefined: none. */
  compare(c: ComparedRun | undefined): void {
    this.compared = c;
    if (this.visible && this.shown !== undefined) {
      this.post({ type: "compare", uri: this.shown.uri, other: this.other(this.shown) });
    }
  }

  /** What the page draws thin behind case `at.case` of file `at.uri`, or null. */
  private other(at: { uri: string; case: number }): { label: string; run: Record<string, unknown> } | null {
    const c = this.compared;
    const run = c !== undefined && c.uri === at.uri && c.case === at.case ? caseOf(c.answer) : null;
    return c === undefined || run === null ? null : { label: c.label, run };
  }

  /** T2844, for tests: type `text` in the limits box of the axis "across" or "load". */
  setLimits(box: "across" | "load", text: string): void {
    this.post({ type: "limits", box, text });
  }

  /**
   * T2880: mark the points of a strip (surface and strip from 0) of file
   * `uri`, and of its run case `case` when given, if that is on show; null:
   * none. {@link onDidMark} follows.
   */
  markStrip(at: { uri: string; case?: number; surface: number; strip: number } | null): void {
    const here = at !== null && at.uri === this.shown?.uri && (at.case ?? this.shown.case) === this.shown.case;
    this.post({ type: "mark", at: here ? { surface: at.surface, strip: at.strip } : null });
  }

  /** T2882: keep the points of a strip of file `uri` marked, as a click on it does, if that file is on show. */
  choose(at: { uri: string; surface: number; strip: number }): void {
    if (at.uri === this.shown?.uri) {
      this.post({ type: "choose", at: { surface: at.surface, strip: at.strip } });
    }
  }

  /** T2882, for tests: press key `key` in the panel. */
  key(key: string): void {
    this.post({ type: "key", key });
  }

  /** For tests: the mouse on a strip, with a click when `click`. */
  hover(surface: number, strip: number, click = false): void {
    this.post({ type: "hover", surface, strip, click });
  }

  dispose(): void {
    super.dispose();
    this.drawn.dispose();
    this.picked.dispose();
    this.under.dispose();
    this.marked.dispose();
    this.chosen.dispose();
  }

  protected closed(): void {
    this.under.fire(null);
  }

  private draw(uri: string): void {
    const plot = this.plots.get(uri);
    if (plot !== undefined) {
      this.shown = { uri, case: plot.case };
      const other = this.other(this.shown);
      this.post({ ...plot.message, other, changed: this.files.changed(uri) }, fileName(uri));
    }
  }

  protected renamed(now: (uri: string) => string): string | undefined {
    this.shown = this.shown && { ...this.shown, uri: now(this.shown.uri) };
    this.compared = this.compared && { ...this.compared, uri: now(this.compared.uri) };
    this.files.renamed(now);
    // A run whose geometry was asked of the old name is not kept.
    [...this.coming.keys()].filter((uri) => now(uri) !== uri).forEach((uri) => this.coming.delete(uri));
    const plots = [...this.plots.values()];
    this.plots.clear();
    for (const { case: n, message } of plots) {
      const uri = now(String(message.uri));
      const run = message.run as Record<string, unknown>;
      const heading = trefftzHeading(uri, n, run, String(message.apart ?? ""));
      this.plots.set(uri, { case: n, message: { ...message, uri, heading } });
    }
    return this.shown?.uri;
  }

  protected svgFile(view: string): vscode.Uri | undefined {
    if (this.shown === undefined) {
      return undefined;
    }
    const { uri, case: n } = this.shown;
    const name = fileName(uri).replace(/\.[^.]*$/, "");
    return vscode.Uri.joinPath(vscode.Uri.parse(uri), "..", `${name}-case-${n}.trefftz-${view}.svg`);
  }

  protected receive(m: { type?: string } & Record<string, unknown>): void {
    if (m.type === "drawn") {
      // A page restored after a reload says what it still shows.
      this.shown ??= typeof m.uri === "string" ? { uri: m.uri, case: Number(m.case) } : undefined;
      this.drawn.fire({
        title: String(m.title ?? ""),
        view: String(m.view),
        shown: Array.isArray(m.shown) ? m.shown.map(String) : [],
        surfaces: Number(m.surfaces),
        curves: Number(m.curves),
        points: Number(m.points),
        others: Number(m.others),
        chosen: Number(m.chosen),
        note: String(m.note ?? ""),
        numbers: Number(m.numbers),
        heading: Array.isArray(m.heading) ? (m.heading as string[][]) : [],
        limits: (m.limits as Record<string, string> | undefined) ?? {},
        errors: Array.isArray(m.errors) ? m.errors.map(String) : [],
        notes: Number(m.notes),
        place: m.place as PlotPlace,
      });
    } else if (m.type === "pick" && this.shown !== undefined) {
      this.picked.fire({ ...this.shown, surface: Number(m.surface), strip: Number(m.strip) });
    } else if (m.type === "chosen") {
      this.chosen.fire({ at: (m.at as TrefftzMarked["at"]) ?? null, points: Number(m.points) });
    } else if (m.type === "marked") {
      this.marked.fire({ at: (m.at as TrefftzMarked["at"]) ?? null, points: Number(m.points) });
    } else if (m.type === "under") {
      const at = m.at as { surface: number; strip: number } | null;
      this.under.fire(
        at === null || this.shown === undefined
          ? null
          : { ...this.shown, surface: Number(at.surface), strip: Number(at.strip) },
      );
    }
  }
}
