// The results panel (T120): a webview beside the editor that shows the
// last run case's tables (src/panels/results-tables.ts) in VS Code's
// theme colours, refreshed on each run (CaseRunner.onDidRun).

import * as crypto from "crypto";
import * as vscode from "vscode";
import {
  runShown,
  trimsAlone,
  type AllCasesShown,
  type ComparedRun,
  type RunAnswer,
  type RunEvent,
  type RunShown,
} from "../commands/report";
import type { DifferenceMode, NumberFormat } from "../settings";
import { COMMANDS } from "../commands/messages";
import type { AnimationWanted, ModesCase } from "./geometry";
import { SHOW_TREFFTZ_COMMAND } from "./trefftz";
import {
  ALL_CASES_TABLE,
  csvFileName,
  orderedResults,
  canGoBack,
  caseOf,
  comparingAllLine,
  comparingLine,
  fileNameOf,
  notComparedAllLine,
  notComparedLine,
  caseOfRow,
  rowOfCase,
  copiedTable,
  errorsText,
  resultsCsv,
  resultsMarkdown,
  resultTables,
  allCasesDifferences,
  allCasesSolveJson,
  extraJsonFiles,
  MODES_TABLE,
  solveJsonFileName,
  solveJsonText,
  leastMarginStrip,
  pickedTableTitle,
  dcpTableTitle,
  stallTableTitle,
  stripOfRow,
  trimmedAs,
  withTargets,
  type Results,
} from "./results-tables";

import { saveEigenvalues, type SavedEigenvalues } from "./eigenvalue-file";
import { keptTab, scriptMissing, takeBack } from "./kept-tab";
import { loadPage } from "./page-load";
import { pageModules, pageScripts, scriptSources } from "./page-modules";
import {
  pictureCopied,
  plotOf,
  shownPlot,
  writePlot,
  type CopiedPicture,
  type PlotFile,
  type ShownPlot,
} from "./save-plot";
import { saveFile } from "../save-file";
import { fileText, sameText, unsavedText } from "../unsaved";
import { RunHistory, comparedCases, withPinned } from "./history";

export const RESULTS_VIEW_TYPE = "volar.results";

/** T2671: what the chart shows, in its file's name. */
const CHART_KINDS = ["delta-cp", "cp", "shear", "bending", "torsion", "downwash"] as const;
type ChartKind = (typeof CHART_KINDS)[number];

function chartKind(kind: unknown): ChartKind {
  return CHART_KINDS.find((k) => k === kind) ?? "delta-cp";
}

/** What the webview reports back (tests wait on it). */
export type ResultsReport =
  /** T2874: the row outlined for the strip under the Trefftz plot's mouse (null: none). */
  | { readonly type: "under"; readonly at: { readonly title: string; readonly row: number } | null }
  /** T1809: the All cases table's Run failed button, for its file. */
  | { readonly type: "runFailed"; readonly uri: string }
  | {
      readonly type: "drawn";
      /** T3930: which of the panel's drawings it is, from 1 (see `drawings`). */
      readonly drawing: number;
      readonly heading: string;
      readonly tables: number;
      readonly differences: number;
      /** T1632: how many tables are drawn folded. */
      readonly folded: number;
      /** T1646: the ids of the toolbar buttons shown, in order. */
      readonly buttons: readonly string[];
      /** T1643: how many table rows show under the filter box's text. */
      readonly rows: number;
      /** T1642: the other run case the differences are from, or null. */
      readonly comparedWith: number | null;
      /** T1675: the comparison line shown ("Differences from run case 2, trimmed to CL 0.5"), empty when none. */
      readonly comparedText: string;
      /** T1664: the table heading that has the focus after the redraw (the one that had it before), if any. */
      readonly focusedTitle: string | null;
      /** T1664: the filter box has the focus. */
      readonly filterFocused: boolean;
      /** T2907: the lines of the chart kept from the drawing before, and the compared run behind each, or null. */
      readonly charted: readonly string[];
      readonly behind: readonly (string | null)[];
      /** T3903: the addresses of the pages that the lines under the tables lead to, in order. */
      readonly pages: readonly string[];
      /** T1669: the table at the top of the view before the redraw (null at the page's start). */
      readonly keptTop: string | null;
      /** T1669: the table at the top of the view after it. */
      readonly topTitle: string | null;
    }
  /**
   * T2836: how far down the page is and how much further it goes (pixels),
   * and the last table's title and top edge. T2926: how far to the right it
   * is.
   */
  | {
      readonly type: "view";
      readonly down: number;
      readonly left: number;
      /** T2927: how far the page goes to the right, and the left and right edges in the view of everything but the tables wider than it. */
      readonly right: number;
      readonly edges: readonly (readonly [number, number])[];
      /** T2953: and the left edges of those tables' first columns. */
      readonly firsts: readonly number[];
      /** T2745: the numbers a click on the range row marked: row, column, the mark drawn beside each (CSS content) and the cell's own text. */
      readonly marks: readonly (readonly [number, number, string, string])[];
      readonly further: number;
      readonly lastTitle: string | null;
      readonly lastTop: number | null;
      /** T2975: the table rows that can be seen: the table's title and the row. */
      readonly seen: readonly (readonly [string, number])[];
      /** T3144: the charted strips that the note under the chart names, as the filter hides their rows. */
      readonly unseen: readonly string[];
    }
  | {
      readonly type: "scrolled";
      readonly title: string;
      readonly found: boolean;
      /** T1632: the table was folded and the scroll opened it. */
      readonly unfolded: boolean;
      readonly row?: number;
      /** T2975: the filter or Only changes hides it, and it shows until the next filter (only then). */
      readonly anyway?: true;
    }
  | {
      readonly type: "copied";
      readonly title: string;
      readonly found: boolean;
      readonly as: "text" | "markdown" | "errors";
    }
  | { readonly type: "exported"; readonly path: string | undefined }
  /** T1820: Open JSON shows an editor (its file's path, also of an unsaved one). */
  | { readonly type: "opened"; readonly path: string | undefined }
  /** T1682: the Recent dropdown's filters, newest first, after they changed. */
  | { readonly type: "recent"; readonly items: readonly string[]; readonly pinned: readonly string[] }
  /** T1710: the cell of the chart's dot under the mouse (its table, row and column, from 0), or null for none. */
  | {
      readonly type: "dot";
      readonly at: { readonly title: string; readonly row: number; readonly column: number } | null;
    }
  /** T1701: the chart's data was copied: how many strips and rows. */
  | { readonly type: "chart-copied"; readonly lines: number; readonly rows: number }
  /** T2884: after the chart's Copy picture. */
  | ({ readonly type: "picture-copied" } & CopiedPicture)
  /** T3563: the chart at a saved file's size. */
  | ({ readonly type: "shown" } & ShownPlot)
  /** T2740: the chart was copied as SVG text this long. */
  | { readonly type: "chart-svg-copied"; readonly characters: number }
  /** T1641: the report was copied (false without tables). */
  | { readonly type: "reported"; readonly copied: boolean }
  /** T1637: after Open all or Fold all under the table titled `title`: how many tables are folded. */
  | { readonly type: "folds"; readonly title: string; readonly folded: number }
  /** T1652: after a shortcut moved the focus: the heading's title, or the filter box. */
  | { readonly type: "focused"; readonly title: string | null; readonly filter: boolean }
  /**
   * T1657: after a click on row `row` (null: no such row) of the table titled
   * `title`: the strip it is (surface and strip from 0) when it is a strip table's row.
   */
  | {
      readonly type: "row";
      readonly title: string;
      readonly row: number | null;
      readonly strip: { readonly surface: number; readonly strip: number } | null;
      /** T1723: the run case a row of the All cases table stands for. */
      readonly case?: number;
    }
  /**
   * T1699: after a row click charted row `row` of the table titled `title`
   * with `points` points; T1700: `lines`, the strips charted, oldest first
   * (Escape clears them: title and row null, no lines).
   */
  | {
      readonly type: "chart";
      readonly title: string | null;
      readonly row: number | null;
      readonly points: number;
      readonly lines: readonly string[];
      /** T2906: of each, the compared run whose curve is behind it, or null. */
      readonly behind: readonly (string | null)[];
    }
  /**
   * T1726: after a click on column `column`'s heading sorted the table
   * titled `title`: the rows' order (indices into its rows) shown now.
   */
  | {
      readonly type: "sorted";
      readonly title: string;
      readonly column: string;
      readonly descending: boolean;
      readonly order: readonly number[];
    }
  /** T2739: after a click on a cell of the range row: the rows marked, those of the lowest and of the highest number. */
  | {
      readonly type: "marked";
      readonly title: string;
      readonly column: number;
      readonly low: readonly number[];
      readonly high: readonly number[];
    }
  /** T1708: after the chart's Flip button: whether Delta Cp is drawn negative up now. */
  | { readonly type: "chart-flipped"; readonly flip: boolean }
  /** T3650: after the chart's Both sides button: whether it draws the pressures of both sides now, and its lines' labels. */
  | { readonly type: "chart-sides"; readonly both: boolean; readonly lines: readonly string[] }
  /** T1724: after Back to all cases: whether the All cases table shows now. */
  | { readonly type: "back"; readonly shown: boolean }
  /** T1647: after Enter or Space on the folded table titled `title`: whether it is open now. */
  | { readonly type: "keyed"; readonly title: string; readonly open: boolean }
  /** T1643: after the filter box changed: how many table rows and tables show. */
  | {
      readonly type: "filtered";
      readonly filter: string;
      readonly rows: number;
      readonly tables: number;
      /** T1650: how many shown rows have the match marked in their name. */
      readonly marked: number;
      /** T1661: the column a condition names that no table has (only then). */
      readonly unknownColumn?: string;
      /** T1667: the note under the filter box (only when there is one). */
      readonly note?: string;
      /** T2974: only the rows that differ from the run compared with are among them (only then). */
      readonly onlyChanged?: true;
    };

/** T3271: whether `answer` has the modes of its run case. */
const hasModes = (answer: RunEvent["answer"]): boolean => answer?.modes !== undefined && answer.modes !== null;

/** T3156: a saved answer: its run case `n` and the file it is read from. */
export interface SavedAnswer {
  readonly answer: RunAnswer;
  readonly n: number;
  readonly uri: vscode.Uri;
}

export class ResultsPanel implements vscode.Disposable {
  private panel: vscode.WebviewPanel | undefined;
  private ready = false;
  private shown: Results | undefined;
  /** T1730: runs are not shown (Run All Cases fills in its table meanwhile). */
  quiet = false;
  /**
   * T3180: the column the panel opens beside, that of the plot whose click asks for the results; without one it
   * is the active editor's, which may be the text beside the plot: the results would then open on top of the plot.
   */
  beside: vscode.ViewColumn | undefined;
  /** T1729: the row order of each sorted table, as the webview last said. */
  private orders = new Map<string, readonly number[]>();
  /** T1724: the last All cases table, rebuilt in the current number format, and its file. */
  private allCases:
    | {
        readonly uri: string;
        readonly build: (format: NumberFormat) => Results;
        /** T1832: the runs of the table (for its Save JSON). */
        readonly runs?: readonly { n: number; answer: RunAnswer | null }[];
        /** T3376: the other file it is compared with: its URI, its name in the panel, and its own table. */
        readonly against?: {
          readonly uri: string;
          readonly name: string;
          readonly build: (format: NumberFormat) => Results;
        };
      }
    | undefined;
  /** T1621, T1636: what a new run of the shown case is compared with. */
  private readonly history = new RunHistory();
  private readonly reports = new vscode.EventEmitter<ResultsReport>();
  /** Fires each time the webview has drawn the tables. */
  readonly onDidReport = this.reports.event;
  /** T2903: the answers behind the tables of the runs shown, for {@link onDidCompare}. */
  private readonly answers = new WeakMap<Results, RunEvent["answer"]>();
  /** T2903: the answer of the case last compared with. */
  private other: RunEvent["answer"] = null;
  private told: ComparedRun | undefined;
  private readonly compares = new vscode.EventEmitter<ComparedRun | undefined>();
  /** T2903: fires when the run shown is compared with another run case or the pinned run, or no longer is (undefined). */
  readonly onDidCompare = this.compares.event;
  /** T2893: the comparison whose case is still being solved (undefined: none). */
  private waiting: object | undefined;
  private readonly needComparison = new vscode.EventEmitter<{
    readonly uri: string;
    readonly case: number;
    /** T2901: the case's file, when it isn't `uri`, the shown run's. */
    readonly file?: string;
  }>();
  /** T1653: fires when a new run of a compared case needs the other case's answer again. */
  readonly onDidNeedComparison = this.needComparison.event;
  private readonly cameBack = new vscode.EventEmitter<RunShown>();
  /**
   * T2919: fires when a restart brought back a page that shows a run this
   * session has not made: until it is made again, the page's buttons have
   * no numbers to work on.
   */
  readonly onDidComeBack = this.cameBack.event;
  private readonly tableCameBack = new vscode.EventEmitter<AllCasesShown>();
  /** T2924: as {@link onDidComeBack}, for a page that shows an All cases table. */
  readonly onDidComeBackWithAll = this.tableCameBack.event;
  /** That table, for who listens only after its page came back (the commands are registered last). */
  backWithAll: AllCasesShown | undefined;
  private readonly pickedStrip = new vscode.EventEmitter<{
    readonly uri: string;
    readonly case: number;
    readonly surface: number;
    readonly strip: number;
  }>();
  /** T1657: fires when a click on a strip table's row picks a strip of the run shown. */
  readonly onDidPickStrip = this.pickedStrip.event;
  private readonly strippedRow = new vscode.EventEmitter<{
    readonly uri: string;
    readonly case: number;
    readonly surface: number;
    readonly strip: number;
  } | null>();
  /** T2880: fires when the mouse comes on another strip's row (surface and strip from 0), or leaves it (null). */
  readonly onDidHoverStrip = this.strippedRow.event;
  private readonly hoveredVortex = new vscode.EventEmitter<{
    readonly uri: string;
    readonly surface: number;
    readonly strip: number;
    readonly vortex?: number;
  } | null>();
  /**
   * T1710: fires with the vortex (from 0, front to back) of the Delta Cp
   * chart's dot under the mouse, or the strip of a shear curve's (T2891) or
   * a downwash's (T3254), without a vortex; null when it leaves.
   */
  readonly onDidHoverVortex = this.hoveredVortex.event;
  private readonly pickedCase = new vscode.EventEmitter<{
    readonly uri: string;
    readonly case: number;
    readonly leastMargin?: true;
  }>();
  private readonly askedAnimation = new vscode.EventEmitter<AnimationWanted>();
  /** T1640: fires when a mode's Animate button is pressed. */
  readonly onDidAskAnimation = this.askedAnimation.event;
  private readonly askedColumns = new vscode.EventEmitter<void>();
  private readonly askedModesOptions = new vscode.EventEmitter<void>();
  /** T1733: fires on the All cases table's Columns... button. */
  readonly onDidAskColumns = this.askedColumns.event;
  /** T1912: fires when the Modes table's Options... button was pressed. */
  readonly onDidAskModesOptions = this.askedModesOptions.event;
  private readonly askedMassFile = new vscode.EventEmitter<string>();
  /** T3882: the Modes table's New mass file button, with the model's URI. */
  readonly onDidAskMassFile = this.askedMassFile.event;
  private readonly askedAlone = new vscode.EventEmitter<RunEvent>();
  /** T3298: fires with the run shown when its modes are asked for with its case by itself. */
  readonly onDidAskAlone = this.askedAlone.event;
  private readonly askedOverSpeed = new vscode.EventEmitter<{ uri: string; case: number }>();
  /** T3288: fires when the modes table's Over speed button is pressed, with the run case shown. */
  readonly onDidAskOverSpeed = this.askedOverSpeed.event;
  /** T1723: fires when a click on a row of the All cases table picks its run case, T3662: or its least margin. */
  readonly onDidPickCase = this.pickedCase.event;
  /**
   * T1733: draw the All cases table again (its columns from the setting
   * now), when the panel shows it; false otherwise. Nothing runs.
   */
  redrawAllCases(): boolean {
    const all = this.allCases;
    if (all === undefined || this.last !== undefined || this.shown?.allCasesOf !== all.uri) {
      return false;
    }
    // T3376: a comparison being solved goes on.
    const { waiting } = this;
    const line = this.shown.comparing;
    this.showTables(all.build, all.runs);
    this.waiting = waiting;
    if (line !== undefined) {
      this.sayComparing(line);
    }
    return true;
  }

  /** The run the panel shows. */
  last: RunEvent | undefined;
  /** T1684: the shown comparison in another difference mode, while one is shown. */
  private redo: ((mode: DifferenceMode) => Results | undefined) | undefined;
  /** T1684: the difference mode of the comparison shown. */
  private shownMode: DifferenceMode = "absolute";

  constructor(
    private readonly extensionUri: vscode.Uri,
    private readonly format: () => NumberFormat = () => "avl",
    // T1665: changes as differences or percentages.
    private readonly differences: () => DifferenceMode = () => "absolute",
  ) {}

  /** Whether the panel is open (T121 re-runs only then). */
  get isOpen(): boolean {
    return this.panel !== undefined;
  }

  /** The content now shown, if any. */
  get current(): Results | undefined {
    return this.shown;
  }

  /** Show the answer of run `e`, opening the panel beside the editor if needed; an open panel stays where it is. */
  show(e: RunEvent): void {
    if (this.quiet) {
      return;
    }
    let fresh: Results =
      e.answer === null
        ? { heading: `run case ${e.case}`, tables: [], error: "the server gave no answer", stale: false }
        : withTargets(resultTables(e.answer, e.case, this.format(), e.apart), e);
    // T1818: a run that gave JSON can be saved as it is.
    if (solveJsonText(e.answer) !== undefined) {
      fresh = { ...fresh, json: true };
    }
    // T3271: and its modes as an eigenvalue file.
    if (hasModes(e.answer)) {
      fresh = { ...fresh, modes: true };
    }
    // T3298: or the button for the modes of the case by itself.
    if (trimsAlone(e.answer?.error)) {
      fresh = { ...fresh, alone: true };
    }
    this.answers.set(fresh, e.answer);
    this.saved = undefined;
    // T1621: a new run of the case shown is compared with its last tables
    // (T1636: or its pinned baseline); another case starts afresh.
    this.last = e;
    this.shown = this.history.next(`${e.case} ${e.uri}`, fresh, this.differences());
    // T1684: a comparison with the run before (or the pin) redraws from the history.
    this.redo = this.shown.compared === true ? (m) => this.history.again(m) : undefined;
    this.shownMode = this.differences();
    this.waiting = undefined;
    // T1653: a case compared with another stays compared: that case is run
    // again (onDidNeedComparison) and compareWhen shows the new differences.
    const other = this.history.comparing;
    if (other !== undefined && fresh.tables.length > 0) {
      const file = this.history.comparingFile;
      this.shown = { ...this.shown, comparing: comparingLine(other, file && fileNameOf(file)) };
      this.needComparison.fire({ uri: e.uri, case: other, ...(file === undefined ? {} : { file }) });
    }
    if (this.panel === undefined) {
      this.open();
    } else {
      // T1628: stay in the panel's own group (Beside would move it next to
      // whichever editor is active, on top of the 3D view).
      this.panel.reveal(undefined, true);
    }
    this.post();
  }

  /**
   * T1722: show the results `build` makes in the panel's number format
   * (Run All Cases' table) as they are, not as a run of
   * a case (later runs of a case compare as before). T3376: an All cases
   * table compared with another file's stays compared when it is drawn or run
   * again.
   */
  showTables(
    build: (format: NumberFormat) => Results,
    runs?: readonly { n: number; answer: RunAnswer | null }[],
  ): void {
    this.last = undefined;
    this.waiting = undefined;
    this.saved = undefined;
    this.shown = build(this.format());
    // T1832: an All cases table whose runs gave JSON can be saved as one document.
    if (runs !== undefined && this.shown.allCasesOf !== undefined && allCasesSolveJson(runs) !== undefined) {
      this.shown = { ...this.shown, json: true };
    }
    // T1724: an All cases table stays one step back from the runs of its file.
    const uri = this.shown.allCasesOf;
    const against = this.allCases?.uri === uri ? this.allCases?.against : undefined;
    this.allCases = uri === undefined ? undefined : { uri, build, runs, against };
    this.redo = undefined;
    if (against !== undefined) {
      const plain = this.shown;
      const other = against.build(this.format());
      // T3504: under the names the files have by then.
      this.redo = (m) => {
        const now = this.allCases ?? { uri, against };
        return allCasesDifferences({ ...plain, allCasesOf: now.uri }, other, (now.against ?? against).name, m);
      };
      this.shownMode = this.differences();
      this.shown = this.redo(this.shownMode);
    }
    if (this.panel === undefined) {
      this.open();
    } else {
      this.panel.reveal(undefined, true);
    }
    this.post();
  }

  /** T3156: the saved result shown, without the differences from the other one, and its case. */
  private saved: { readonly plain: Results; readonly case: number } | undefined;

  /**
   * T3156: show the saved answer `one` with its differences from `two`, each
   * with its run case and its file. It is no run: nothing runs it again, and
   * the buttons that need one are hidden.
   */
  showSaved(one: SavedAnswer, two: SavedAnswer): void {
    const tables = ({ answer, n, uri }: SavedAnswer): Results => {
      const r = resultTables(answer, n, this.format());
      return {
        ...r,
        heading: `${r.heading} (${fileNameOf(uri.toString())})`,
        // Their buttons run the case again or write beside its model.
        tables: r.tables.map((t) => ({ ...t, optionsButton: undefined, massButton: undefined })),
        savedIn: uri.toString(),
      };
    };
    const [plain, other] = [tables(one), tables(two)];
    this.last = undefined;
    this.waiting = undefined;
    this.allCases = undefined;
    this.saved = { plain, case: one.n };
    this.redo = (m) => comparedCases(plain, other, two.n, undefined, m, two.uri.toString());
    this.shownMode = this.differences();
    this.shown = this.redo(this.shownMode);
    if (this.panel === undefined) {
      this.open();
    } else {
      this.panel.reveal(undefined, true);
    }
    this.post();
  }

  /** T2911: whether the panel a restart left behind another tab is on its way back. */
  private coming = false;

  private open(): void {
    const kept = keptTab(RESULTS_VIEW_TYPE);
    if (this.coming) {
      return;
    }
    if (kept !== undefined) {
      // Its page asks for the tables once it runs.
      this.coming = true;
      void takeBack(kept, () => this.panel !== undefined).then((back) => {
        this.coming = false;
        if (!back) {
          this.open();
        }
      });
      return;
    }
    const panel = vscode.window.createWebviewPanel(
      RESULTS_VIEW_TYPE,
      "VOLAR Results",
      { viewColumn: this.beside === undefined ? vscode.ViewColumn.Beside : this.beside + 1, preserveFocus: true },
      { enableScripts: true, localResourceRoots: [], retainContextWhenHidden: true },
    );
    this.attach(panel);
  }

  /**
   * T131: take back the panel VS Code restores after a reload; the webview
   * draws its last tables from its saved state (media/results-state.js).
   */
  restore(panel: vscode.WebviewPanel): void {
    panel.webview.options = { enableScripts: true, localResourceRoots: [] };
    this.attach(panel);
  }

  private attach(panel: vscode.WebviewPanel): void {
    this.panel = panel;
    this.ready = false;
    loadPage(panel, () => this.html(panel.webview), scriptMissing);
    panel.webview.onDidReceiveMessage(
      (m: {
        type?: string;
        heading?: string;
        tables?: number;
        drawing?: number;
        differences?: number;
        folded?: number;
        unfolded?: boolean;
        title?: string | null;
        found?: boolean;
        row?: number;
        as?: string;
        buttons?: unknown[];
        rows?: number;
        filter?: string | boolean;
        open?: boolean;
        comparedWith?: number | null;
        comparedText?: string;
        marked?: number;
        unknownColumn?: string | null;
        onlyChanged?: boolean;
        note?: string;
        focusedTitle?: string | null;
        filterFocused?: boolean;
        charted?: unknown[];
        pages?: unknown[];
        keptTop?: string | null;
        topTitle?: string | null;
        points?: number;
        lines?: unknown[] | number;
        behind?: unknown[];
        text?: string;
        mode?: string;
        items?: unknown[];
        pinned?: unknown[];
        column?: string;
        descending?: boolean;
        order?: unknown[];
        orders?: Record<string, unknown> | null;
        flip?: boolean;
        both?: boolean;
        svg?: string;
        label?: string;
        kind?: string;
        down?: number;
        left?: number;
        right?: number;
        edges?: [number, number][];
        firsts?: number[];
        marks?: [number, number, string, string][];
        low?: number[];
        high?: number[];
        further?: number;
        lastTitle?: string | null;
        lastTop?: number | null;
        seen?: [string, number][];
        unseen?: string[];
        anyway?: boolean;
        at?: { title: string; row: number; column: number } | null;
        was?: RunShown | null;
        all?: AllCasesShown | null;
      }) => {
        if (m.type === "ready") {
          this.ready = true;
          this.post();
          if (m.was !== undefined && m.was !== null && this.shown === undefined) {
            if (m.was.with !== undefined) {
              this.history.resume(`${m.was.case} ${m.was.uri}`, m.was.with, m.was.withFile);
            }
            this.cameBack.fire(m.was);
          } else if (m.all !== undefined && m.all !== null && this.shown === undefined) {
            this.backWithAll = m.all;
            this.tableCameBack.fire(m.all);
          }
          if (this.wanted !== undefined) {
            this.scroll(...this.wanted);
          }
        } else if (m.type === "drawn") {
          this.reports.fire({
            type: "drawn",
            drawing: Number(m.drawing ?? 0),
            heading: String(m.heading),
            tables: Number(m.tables),
            differences: Number(m.differences ?? 0),
            folded: Number(m.folded ?? 0),
            buttons: Array.isArray(m.buttons) ? m.buttons.map(String) : [],
            rows: Number(m.rows ?? 0),
            comparedWith: typeof m.comparedWith === "number" ? m.comparedWith : null,
            comparedText: typeof m.comparedText === "string" ? m.comparedText : "",
            focusedTitle: typeof m.focusedTitle === "string" ? m.focusedTitle : null,
            filterFocused: m.filterFocused === true,
            charted: Array.isArray(m.charted) ? m.charted.map(String) : [],
            behind: Array.isArray(m.behind) ? m.behind.map((b) => (b === null ? null : String(b))) : [],
            pages: Array.isArray(m.pages) ? m.pages.map(String) : [],
            keptTop: typeof m.keptTop === "string" ? m.keptTop : null,
            topTitle: typeof m.topTitle === "string" ? m.topTitle : null,
          });
        } else if (m.type === "view") {
          this.reports.fire({
            type: "view",
            down: Number(m.down),
            left: Number(m.left),
            right: Number(m.right),
            edges: m.edges ?? [],
            firsts: m.firsts ?? [],
            marks: m.marks ?? [],
            further: Number(m.further),
            lastTitle: typeof m.lastTitle === "string" ? m.lastTitle : null,
            lastTop: typeof m.lastTop === "number" ? m.lastTop : null,
            seen: m.seen ?? [],
            unseen: m.unseen ?? [],
          });
        } else if (m.type === "row-under") {
          const at = m.at ?? null;
          const strip = at === null ? null : this.stripOfRow(at.title, at.row);
          this.strippedRow.fire(
            strip === null || this.last === undefined ? null : { uri: this.last.uri, case: this.last.case, ...strip },
          );
        } else if (m.type === "under") {
          this.reports.fire({ type: "under", at: m.at ?? null });
        } else if (m.type === "scrolled") {
          this.reports.fire({
            type: "scrolled",
            title: String(m.title),
            found: m.found === true,
            unfolded: m.unfolded === true,
            ...(typeof m.row === "number" ? { row: m.row } : {}),
            ...(m.anyway === true ? { anyway: true } : {}),
          });
        } else if (m.type === "focused") {
          this.reports.fire({
            type: "focused",
            title: typeof m.title === "string" ? m.title : null,
            filter: m.filter === true,
          });
        } else if (m.type === "marked") {
          this.reports.fire({
            type: "marked",
            title: String(m.title),
            column: Number(m.column),
            low: m.low ?? [],
            high: m.high ?? [],
          });
        } else if (m.type === "row") {
          const title = String(m.title);
          const row = typeof m.row === "number" ? m.row : null;
          const strip = row === null ? null : this.stripOfRow(title, row);
          const picked = caseOfRow(this.shown, title, row);
          this.reports.fire({ type: "row", title, row, strip, ...(picked === undefined ? {} : { case: picked.case }) });
          if (strip !== null && this.last !== undefined) {
            this.pickedStrip.fire({ uri: this.last.uri, case: this.last.case, ...strip });
          }
          if (picked !== undefined) {
            this.pickedCase.fire({ ...picked, ...(typeof m.column === "number" ? { leastMargin: true } : {}) });
          }
        } else if (m.type === "dot") {
          const at = m.at ?? null;
          const strip = at === null ? null : this.stripOfRow(at.title, at.row);
          this.reports.fire({ type: "dot", at });
          this.hoveredVortex.fire(
            at === null || strip === null || this.last === undefined
              ? null
              : {
                  uri: this.last.uri,
                  ...strip,
                  ...(at.title.startsWith(dcpTableTitle("")) ? { vortex: at.column - 1 } : {}),
                },
          );
        } else if (m.type === "chart") {
          this.reports.fire({
            type: "chart",
            title: typeof m.title === "string" ? m.title : null,
            row: typeof m.row === "number" ? m.row : null,
            points: Number(m.points),
            lines: Array.isArray(m.lines) ? m.lines.map(String) : [],
            behind: Array.isArray(m.behind) ? m.behind.map((b) => (b === null ? null : String(b))) : [],
          });
        } else if (m.type === "keyed") {
          this.reports.fire({ type: "keyed", title: String(m.title), open: m.open === true });
        } else if (m.type === "filtered") {
          this.reports.fire({
            type: "filtered",
            filter: String(m.filter),
            rows: Number(m.rows),
            tables: Number(m.tables),
            marked: Number(m.marked ?? 0),
            ...(typeof m.unknownColumn === "string" ? { unknownColumn: m.unknownColumn } : {}),
            ...(typeof m.note === "string" && m.note !== "" ? { note: m.note } : {}),
            ...(m.onlyChanged === true ? { onlyChanged: true } : {}),
          });
        } else if (m.type === "folds") {
          this.reports.fire({ type: "folds", title: String(m.title), folded: Number(m.folded) });
        } else if (m.type === "copy") {
          const title = String(m.title);
          const as = m.as === "markdown" ? "markdown" : "text";
          void this.copy(title, as).then((text) =>
            this.reports.fire({ type: "copied", title, found: text !== undefined, as }),
          );
        } else if (m.type === "copy-errors") {
          // T1798: the failed cases' whole errors.
          const title = String(m.title);
          void this.copyErrors(title).then((text) =>
            this.reports.fire({ type: "copied", title, found: text !== undefined, as: "errors" }),
          );
        } else if (m.type === "recent") {
          this.reports.fire({
            type: "recent",
            items: Array.isArray(m.items) ? m.items.map(String) : [],
            // T1707: the pinned filters, first in the list.
            pinned: Array.isArray(m.pinned) ? m.pinned.map(String) : [],
          });
        } else if (m.type === "rename-pin") {
          void this.renamePin(String(m.filter), String(m.label ?? ""));
        } else if (m.type === "copy-chart") {
          const lines = Number(m.lines);
          const rows = Number(m.rows);
          void vscode.env.clipboard
            .writeText(String(m.text ?? ""))
            .then(() => this.reports.fire({ type: "chart-copied", lines, rows }));
        } else if (m.type === "copy-chart-svg") {
          const svg = String(m.svg ?? "");
          void vscode.env.clipboard
            .writeText(svg)
            .then(() => this.reports.fire({ type: "chart-svg-copied", characters: svg.length }));
        } else if (m.type === "shown") {
          this.reports.fire({ type: "shown", ...shownPlot(m) });
        } else if (m.type === "picture-copied") {
          this.reports.fire({ type: "picture-copied", ...pictureCopied(m) });
        } else if (m.type === "save-chart") {
          const target = this.chartTarget;
          this.chartTarget = undefined;
          void this.writeChart(plotOf(m), chartKind(m.kind), target).then((uri) =>
            this.reports.fire({ type: "exported", path: uri?.fsPath }),
          );
        } else if (m.type === "difference-mode") {
          // T1684: the switch redraws the comparison and keeps the choice.
          const mode: DifferenceMode = m.mode === "relative" ? "relative" : "absolute";
          if (this.showDifferencesAs(mode)) {
            void vscode.workspace
              .getConfiguration("volar")
              .update("differences", mode, vscode.ConfigurationTarget.Global)
              .then(undefined, () => undefined);
          }
        } else if (m.type === "clear") {
          this.clearDifferences();
        } else if (m.type === "compare") {
          void vscode.commands.executeCommand(COMMANDS.compareCase);
        } else if (m.type === "animate") {
          this.animate(Number(m.mode));
        } else if (m.type === "trefftz") {
          // T2842: AVL's Trefftz plane plot of the run shown.
          if (this.last !== undefined) {
            const { uri, case: n } = this.last;
            void vscode.commands.executeCommand(SHOW_TREFFTZ_COMMAND, vscode.Uri.parse(uri), n);
          }
        } else if (m.type === "pin") {
          this.setPinned(!this.history.isPinned);
        } else if (m.type === "report") {
          void this.copyReport().then((t) => this.reports.fire({ type: "reported", copied: t !== undefined }));
        } else if (m.type === "save-json") {
          void this.saveJson().then((uri) => this.reports.fire({ type: "exported", path: uri?.fsPath }));
        } else if (m.type === "open-json") {
          void this.openJson().then((e) => this.reports.fire({ type: "opened", path: e?.document.uri.fsPath }));
        } else if (m.type === "save-modes") {
          void this.saveModes().then((f) => this.reports.fire({ type: "exported", path: f?.uri.fsPath }));
        } else if (m.type === "save-report") {
          void this.saveReport().then((uri) => this.reports.fire({ type: "exported", path: uri?.fsPath }));
        } else if (m.type === "export") {
          void this.exportCsv().then((uri) => this.reports.fire({ type: "exported", path: uri?.fsPath }));
        } else if (m.type === "orders") {
          // T1729: the sorted tables' row orders, after each drawing or sort.
          this.orders = new Map(
            Object.entries(typeof m.orders === "object" && m.orders !== null ? m.orders : {})
              .filter(([, o]) => Array.isArray(o))
              .map(([title, o]) => [title, (o as unknown[]).map(Number)]),
          );
        } else if (m.type === "sorted") {
          this.reports.fire({
            type: "sorted",
            title: String(m.title),
            column: String(m.column),
            descending: m.descending === true,
            order: Array.isArray(m.order) ? m.order.map(Number) : [],
          });
        } else if (m.type === "chart-flipped") {
          this.reports.fire({ type: "chart-flipped", flip: m.flip === true });
        } else if (m.type === "chart-sides") {
          const lines = Array.isArray(m.lines) ? m.lines.map(String) : [];
          this.reports.fire({ type: "chart-sides", both: m.both === true, lines });
        } else if (m.type === "pick-columns") {
          this.askedColumns.fire();
        } else if (m.type === "modes-options") {
          this.askedModesOptions.fire();
        } else if (m.type === "new-mass-file") {
          if (this.last !== undefined) {
            this.askedMassFile.fire(this.last.uri);
          }
        } else if (m.type === "alone") {
          if (this.last !== undefined) {
            this.askedAlone.fire(this.last);
          }
        } else if (m.type === "over-speed") {
          if (this.last !== undefined) {
            this.askedOverSpeed.fire({ uri: this.last.uri, case: this.last.case });
          }
        } else if (m.type === "run-failed") {
          // T1809: the All cases table's file runs its failed cases again.
          const of = this.shown?.allCasesOf;
          if (of !== undefined) {
            this.reports.fire({ type: "runFailed", uri: of });
            void vscode.commands.executeCommand(COMMANDS.runFailedCases, vscode.Uri.parse(of));
          }
        } else if (m.type === "back") {
          // T1724: the All cases table again, without running anything.
          const back = this.allCases;
          if (back !== undefined && canGoBack(back.uri, this.last?.uri)) {
            const viewed = this.last?.case;
            this.showTables(back.build, back.runs);
            // T1725: the case just viewed stays picked in the table.
            const row = viewed === undefined ? undefined : rowOfCase(this.shown, viewed);
            if (row !== undefined) {
              this.scroll(ALL_CASES_TABLE, row);
            }
          }
          this.reports.fire({ type: "back", shown: this.last === undefined && this.allCases !== undefined });
        }
      },
    );
    panel.onDidDispose(() => {
      this.panel = undefined;
      this.ready = false;
      this.wanted = undefined;
    });
  }

  /** T2894: a scroll asked for before the page loaded, done once it has drawn the tables. */
  private wanted: [title: string, row?: number] | undefined;

  /** Scroll the page to the table titled `title`, or to its row `row` (from 0). */
  private scroll(title: string, row?: number): void {
    this.wanted = this.ready ? undefined : [title, row];
    if (this.ready) {
      void this.panel?.webview.postMessage({ type: "scroll", title, ...(row === undefined ? {} : { row }) });
    }
  }

  /**
   * T136: bring the panel forward and scroll to the table titled `title`
   * (does nothing before a run has opened the panel), or T2926 to its row
   * `row`.
   */
  reveal(title: string, row?: number): boolean {
    if (this.panel === undefined) {
      return false;
    }
    this.panel.reveal(undefined, true);
    this.scroll(title, row);
    return true;
  }

  /** T1640: ask for the motion of mode `mode` (from 0) of the run shown in the 3D view. */
  animate(mode: number): void {
    const run = (this.last?.answer?.modes as { cases?: ModesCase[] } | null | undefined)?.cases?.[0];
    if (this.last === undefined || run?.modes[mode] === undefined) {
      // A page restored after a reload has the tables but not the run.
      void vscode.window.showInformationMessage("VOLAR: run Show Modes again to animate its modes.");
      return;
    }
    this.askedAnimation.fire({ uri: this.last.uri, run, mode });
  }

  /**
   * T2846: scroll to mode `mode` (from 0) in the modes table of run case `n`
   * of the file `uri`, when the panel shows that run with its modes.
   */
  revealMode(uri: string, n: number, mode: number): boolean {
    const shown = this.last?.uri === uri && this.last.case === n;
    if (this.panel === undefined || !shown || !this.shown?.tables.some((t) => t.title === MODES_TABLE)) {
      return false;
    }
    this.scroll(MODES_TABLE, mode);
    return true;
  }

  /**
   * T1626: scroll to strip `strip` (from 0) of surface `index` of run case
   * `n`, when the panel shows that case (false otherwise), without
   * bringing the panel forward; T1696: in its Delta Cp table when the 3D
   * panel colours by Delta Cp (`quantity` "dcp") and the run has it.
   */
  revealStrip(n: number, index: number, strip: number, quantity?: string): boolean {
    const c = (this.last?.answer?.result as { cases?: { surfaces?: { name?: unknown }[] }[] } | null)?.cases?.[0];
    const name = c?.surfaces?.[index]?.name;
    if (this.panel === undefined || this.last?.case !== n || name === undefined) {
      return false;
    }
    // No reveal: the 3D view may share the panel's group, and the strip's
    // outline there is what the click is for (the panel keeps its context
    // while hidden, so it is scrolled when next shown).
    this.scroll(this.stripTable(String(name), quantity), strip);
    return true;
  }

  /**
   * T3662: scroll to the strip with the least margin of the run shown, in its
   * stall margins table, and pick it as a click on that row does; false when
   * the panel shows another run or that run has no section polars.
   */
  pickLeastMargin(uri: string, n: number): boolean {
    const at = leastMarginStrip(this.last?.answer);
    const c = (this.last?.answer?.result as { cases?: { surfaces?: { name?: unknown }[] }[] } | null)?.cases?.[0];
    if (this.panel === undefined || this.last?.uri !== uri || this.last.case !== n || at === null) {
      return false;
    }
    this.scroll(stallTableTitle(String(c?.surfaces?.[at.surface]?.name)), at.strip);
    this.pickedStrip.fire({ uri, case: n, ...at });
    return true;
  }

  /** The title of the table that lists the strips of the surface named `name`. */
  private stripTable(name: string, quantity?: string): string {
    return pickedTableTitle(name, quantity, this.shown?.tables.map((t) => t.title) ?? []);
  }

  /**
   * T2874: outline the row of a strip (surface and strip from 0) of the run
   * shown, without scrolling or opening its table; null: none. The page
   * answers with an "under" report.
   */
  markStrip(at: { readonly surface: number; readonly strip: number } | null): void {
    const c = (this.last?.answer?.result as { cases?: { surfaces?: { name?: unknown }[] }[] } | null)?.cases?.[0];
    const name = at === null ? undefined : c?.surfaces?.[at.surface]?.name;
    void this.panel?.webview.postMessage({
      type: "under",
      at: at === null || name === undefined ? null : { title: this.stripTable(String(name)), row: at.strip },
    });
  }

  /**
   * T1657: the strip (surface and strip, from 0) that row `row` of the
   * table titled `title` lists, when that is a strip table (T1695: or a
   * Delta Cp table, T2891: or the shear stations) of the run shown.
   */
  private stripOfRow(title: string, row: number): { surface: number; strip: number } | null {
    const c = (
      this.last?.answer?.result as { cases?: { surfaces?: { name?: unknown; strips?: unknown[] }[] }[] } | null
    )?.cases?.[0];
    return stripOfRow(
      title,
      row,
      (c?.surfaces ?? []).map((f) => ({
        name: String(f.name),
        strips: Array.isArray(f.strips) ? f.strips.length : 0,
      })),
    );
  }

  /**
   * T1682, for tests: pick `value` in the Recent dropdown (a filter, or
   * "Clear recent" with CLEAR_RECENT; T1707: "\u0000pin" or "\u0000unpin"
   * pins or unpins the filter in the box).
   */
  pickRecent(value: string): void {
    void this.panel?.webview.postMessage({ type: "pick-recent", value });
  }

  /** T1709, for tests: what the next Rename pin answers, without asking. */
  pinLabel: string | undefined;

  /** T1709: ask for the label of pinned filter `filter` (now `label`, or "" for none) and show it in the Recent list. */
  private async renamePin(filter: string, label: string): Promise<void> {
    const given = this.pinLabel;
    this.pinLabel = undefined;
    const text =
      given ??
      (await vscode.window.showInputBox({
        title: `Name for the pinned filter "${filter}"`,
        prompt: "Shown in the Recent list in place of the filter's text (up to 40 characters); empty shows the text",
        value: label === "" ? filter : label,
      }));
    if (text !== undefined) {
      void this.panel?.webview.postMessage({ type: "label-pin", filter, label: text });
    }
  }

  /** T1657, for tests: click row `row` (from 0) of the table titled `title` as the mouse does, T3662: on its cell `column`. */
  clickRow(title: string, row: number, column?: number): void {
    void this.panel?.webview.postMessage({
      type: "click-row",
      title,
      row,
      ...(column === undefined ? {} : { column }),
    });
  }

  /** T3662, for tests: click the strip that the caption of the table titled `title` names. */
  clickCaption(title: string): void {
    void this.panel?.webview.postMessage({ type: "click-caption", title });
  }

  /** T2745, for tests: click cell `column` (from 0) of the range row of the table titled `title`. */
  clickRange(title: string, column: number): void {
    void this.panel?.webview.postMessage({ type: "click-range", title, column });
  }

  /** T1704, for tests: click dot `dot` of line `line` of the Delta Cp chart. */
  clickDot(line: number, dot: number): void {
    void this.panel?.webview.postMessage({ type: "click-dot", line, dot });
  }

  /** T2880, for tests: the mouse on row `row` of the table titled `title`, or (row -1) off the rows. */
  hoverRow(title: string, row: number): void {
    void this.panel?.webview.postMessage({ type: "hover-row", title, row });
  }

  /** T1710, for tests: the mouse on dot `dot` of line `line` of the Delta Cp chart, or (line -1) off the dots. */
  hoverDot(line: number, dot = 0): void {
    void this.panel?.webview.postMessage({ type: "hover-dot", line, dot });
  }

  /**
   * T1642: show each number's difference from run case `n` of the same
   * file, whose answer is `answer` (run in the background); false when the
   * panel shows no tables, `n` is the case shown, or `answer` has none.
   * T2901: or of the other file `file` (its URI), any case of it.
   */
  compareWith(n: number, answer: RunEvent["answer"], file?: string): boolean {
    const plain = this.history.last;
    if (
      this.last === undefined ||
      (file === undefined && n === this.last.case) ||
      plain === undefined ||
      plain.tables.length === 0
    ) {
      return false;
    }
    const other = answer === null ? undefined : resultTables(answer, n, this.format());
    if (other === undefined || other.tables.length === 0) {
      return false;
    }
    this.waiting = undefined;
    // T1675: the other case was trimmed to this run's targets.
    const as = trimmedAs(this.last);
    // T3504: under the name the other file has by then.
    const named = () => file && (this.history.comparingFile ?? file);
    this.redo = (m) => comparedCases(plain, other, n, as, m, named(), answer?.casesFrom);
    this.shown = this.redo(this.differences());
    this.shownMode = this.differences();
    this.other = answer;
    // T1653: later runs of the case compare with case n again.
    this.history.compareWith(n, file);
    if (this.panel === undefined) {
      this.open();
    }
    this.post();
    return true;
  }

  /**
   * T1653: compare the run shown with case `n` once its `answer` comes.
   * T2892: "stopped", and nothing changes, when the panel moved on
   * meanwhile: another run or comparison is shown, or Clear ended this one.
   * T2893: the panel says that it waits, and why the comparison failed.
   */
  async compareWhen(
    n: number,
    answer: Promise<RunEvent["answer"]>,
    file?: string,
  ): Promise<"compared" | "failed" | "stopped"> {
    if (this.last === undefined || (file === undefined && n === this.last.case)) {
      return "failed";
    }
    const mine = (this.waiting = {});
    const name = file && fileNameOf(file);
    this.sayComparing(comparingLine(n, name));
    const other = await answer;
    if (this.waiting !== mine) {
      return "stopped";
    }
    this.waiting = undefined;
    if (this.compareWith(n, other, file)) {
      return "compared";
    }
    this.sayComparing(notComparedLine(n, other?.error, name));
    return "failed";
  }

  /** T3376: the .avl file whose All cases table the panel shows, and the other file it is compared with, if any. */
  get allCasesShown(): { readonly uri: string; readonly against?: string } | undefined {
    const all = this.allCases;
    return all === undefined || this.last !== undefined || this.shown?.allCasesOf !== all.uri
      ? undefined
      : { uri: all.uri, ...(all.against === undefined ? {} : { against: all.against.uri }) };
  }

  /**
   * T3376: compare the All cases table shown with the run cases `cases` of the
   * other file `file` (its URI), each solved in turn by `solve`; `build` makes
   * their table. "stopped", and nothing changes, when the panel moved on
   * meanwhile; "failed" when no case solves, which the panel says, with the
   * table as it was.
   */
  async compareAllWhen(
    file: string,
    cases: readonly number[],
    solve: (n: number) => Promise<RunAnswer | null>,
    build: (runs: readonly { n: number; answer: RunAnswer | null }[], format: NumberFormat) => Results,
  ): Promise<"compared" | "failed" | "stopped"> {
    if (this.allCasesShown === undefined) {
      return "failed";
    }
    const mine = (this.waiting = {});
    const runs: { n: number; answer: RunAnswer | null }[] = [];
    let name = fileNameOf(file);
    for (const n of cases) {
      this.sayComparing(comparingAllLine(name, runs.length + 1, cases.length));
      runs.push({ n, answer: await solve(n) });
      if (this.waiting !== mine) {
        return "stopped";
      }
    }
    this.waiting = undefined;
    const all = this.allCases;
    if (all === undefined || !runs.some((r) => r.answer?.ok === true)) {
      this.sayComparing(notComparedAllLine(name, runs[0]?.answer?.error));
      return "failed";
    }
    // T2961: a file without a .run file flies the shown file's cases.
    const from = runs.find((r) => r.answer?.casesFrom !== undefined)?.answer?.casesFrom;
    name += from === undefined ? "" : ` with ${from}`;
    this.allCases = { ...all, against: { uri: file, name, build: (format) => build(runs, format) } };
    this.showTables(all.build, all.runs);
    return "compared";
  }

  /** T2901: the other file (its URI) that the runs of the case shown are compared with, or undefined. */
  get comparingFile(): string | undefined {
    return this.history.comparingFile;
  }

  private sayComparing(line: string): void {
    if (this.shown !== undefined && this.shown.comparing !== line) {
      this.shown = { ...this.shown, comparing: line };
      this.post();
    }
  }

  /** T1621: show the tables without the differences (the Clear button); false when none are shown. */
  clearDifferences(): boolean {
    this.waiting = undefined;
    const all = this.allCases;
    if (all !== undefined && this.allCasesShown !== undefined) {
      // T3376: the All cases table's.
      const had = this.shown?.compared === true || this.shown?.comparing !== undefined;
      this.allCases = { ...all, against: undefined };
      if (had) {
        this.showTables(all.build, all.runs);
      }
      return had;
    }
    const plain = this.saved?.plain ?? this.history.cleared();
    if ((this.shown?.compared !== true && this.shown?.comparing === undefined) || plain === undefined) {
      return false;
    }
    this.shown = plain;
    this.redo = undefined;
    this.post();
    return true;
  }

  /**
   * T1684: show the comparison shown in difference mode `mode` without a
   * re-run (the toolbar's switch, which also writes `volar.differences`);
   * false when no comparison is shown.
   */
  showDifferencesAs(mode: DifferenceMode): boolean {
    const again = this.redo?.(mode);
    if (again === undefined) {
      return false;
    }
    this.shownMode = mode;
    const comparing = this.shown?.comparing;
    this.shown = comparing === undefined ? again : { ...again, comparing };
    this.post();
    return true;
  }

  /** T3504: files got the names that `now` gives: the run or table shown, and what it is compared with, go by those. */
  renamed(now: (uri: string) => string): void {
    const { last, allCases: all, shown } = this;
    const file = last?.uri ?? shown?.allCasesOf;
    this.last = last && { ...last, uri: now(last.uri) };
    this.history.renamed(now);
    if (all !== undefined) {
      const [uri, { against }] = [now(all.uri), all];
      this.allCases = {
        ...all,
        uri,
        build: (format) => ({ ...all.build(format), allCasesOf: uri }),
        // Its name may have "with" another's run file after it (T2961).
        against: against && {
          ...against,
          uri: now(against.uri),
          name: fileNameOf(now(against.uri)) + against.name.slice(fileNameOf(against.uri).length),
        },
      };
    }
    if (shown !== undefined && file !== undefined) {
      const comparing = shown.comparing === undefined ? {} : { comparing: shown.comparing };
      const allCasesOf = shown.allCasesOf === undefined ? {} : { allCasesOf: now(shown.allCasesOf) };
      this.shown = { ...(this.redo?.(this.shownMode) ?? shown), ...allCasesOf, ...comparing };
      this.post(file);
    }
  }

  /**
   * T1636: pin the shown case's last tables as the baseline later runs
   * compare with (the Pin button), or unpin it; false when there was
   * nothing to do.
   */
  setPinned(pin: boolean): boolean {
    const done = pin ? this.history.pin() : this.history.unpin();
    if (done && this.shown !== undefined) {
      this.shown = withPinned(this.shown, pin);
      this.post();
    }
    return done;
  }

  /**
   * T1620: put the shown table titled `title` on the clipboard as
   * tab-separated text, or (T1635) as Markdown; the text, or undefined
   * without that table.
   */
  async copy(title: string, as: "text" | "markdown" = "text"): Promise<string | undefined> {
    const shown = this.ordered();
    const t = shown?.tables.find((x) => x.title === title);
    if (shown === undefined || t === undefined) {
      return undefined;
    }
    // T1660: a compared table keeps its comparison and differences.
    const text = copiedTable(shown, t, as);
    await vscode.env.clipboard.writeText(text);
    return text;
  }

  /** T1798: put the errors of table `title`'s failed rows on the clipboard; the text, or undefined without any. */
  async copyErrors(title: string): Promise<string | undefined> {
    const t = this.shown?.tables.find((x) => x.title === title);
    const text = t === undefined ? "" : errorsText(t);
    if (text === "") {
      return undefined;
    }
    await vscode.env.clipboard.writeText(text);
    return text;
  }

  /** T1641: put all shown tables on the clipboard as one Markdown report; the text, or undefined without tables. */
  async copyReport(): Promise<string | undefined> {
    if (this.shown === undefined || this.shown.tables.length === 0) {
      return undefined;
    }
    const text = resultsMarkdown(this.ordered() ?? this.shown);
    await vscode.env.clipboard.writeText(text);
    return text;
  }

  /**
   * T1620: write all shown tables as CSV to `target`, or to a file the
   * user picks (offered beside the .avl file); the file written, if any.
   */
  async exportCsv(target?: vscode.Uri): Promise<vscode.Uri | undefined> {
    return this.save(target, "csv", resultsCsv, "Export the VOLAR results as CSV");
  }

  /** T1645: write the Markdown report (Save report) to `target`, or to a file the user picks; the file written, if any. */
  async saveReport(target?: vscode.Uri): Promise<vscode.Uri | undefined> {
    return this.save(target, "md", resultsMarkdown, "Save the VOLAR results report");
  }

  /**
   * T1818: write the shown run's JSON answer to `target`, or to a file the
   * user picks (offered beside the .avl file as NAME-case-N.volar-solve.json,
   * which VS Code checks against the solve schema), and (T1819) the run's
   * derivatives and modes beside it; the solve file written, if any.
   */
  async saveJson(target?: vscode.Uri): Promise<vscode.Uri | undefined> {
    const answer = this.last?.answer;
    const json = this.shownJson();
    if (json === undefined) {
      return undefined;
    }
    const uri =
      target ??
      (await vscode.window.showSaveDialog({
        defaultUri: json.offered,
        filters: { JSON: ["json"] },
        title: json.single ? "Save the VOLAR run as JSON" : "Save the VOLAR runs as JSON",
      }));
    if (uri === undefined) {
      return undefined;
    }
    if (!(await saveFile(uri, json.text))) {
      return undefined;
    }
    this.savedJson = uri;
    // T1819: and the run's derivatives and modes beside it, each for its own schema.
    for (const f of json.single ? extraJsonFiles(answer, uri.path) : []) {
      if (!(await saveFile(uri.with({ path: f.path }), f.text))) {
        break;
      }
    }
    return uri;
  }

  /** T3271: runs the shown case's modes once more, for the eigenvalue file `path`; the extension sets it. */
  modesFile: ((run: RunEvent, path: string) => Promise<RunEvent["answer"]>) | undefined;

  /**
   * T3271: write the modes of the run shown as AVL's eigenvalue file, as `volar modes --eig` does, to `target` or to a
   * file the user picks; the file written, if any, with what is said of it.
   */
  async saveModes(target?: vscode.Uri): Promise<SavedEigenvalues | undefined> {
    const [last, write] = [this.last, this.modesFile];
    if (last === undefined || write === undefined || !hasModes(last.answer)) {
      return undefined;
    }
    const avl = vscode.Uri.parse(last.uri);
    return saveEigenvalues(
      vscode.Uri.joinPath(avl, "..", csvFileName(avl.path, last.case, "eig")),
      target,
      (path) => write(last, path),
      (answer) => (hasModes(answer) ? 1 : 0),
    );
  }

  /** What Save JSON writes for the results shown, and the file it offers, if there is any. */
  private shownJson(): { text: string; offered: vscode.Uri; single: boolean } | undefined {
    const last = this.last;
    // T1832: the All cases table: one document of all its runs.
    const all = this.allCases;
    const table = last === undefined && this.shown?.allCasesOf === all?.uri ? all : undefined;
    const text = table?.runs !== undefined ? allCasesSolveJson(table.runs) : solveJsonText(last?.answer);
    const file = last?.uri ?? table?.uri;
    if (text === undefined || file === undefined) {
      return undefined;
    }
    const avl = vscode.Uri.parse(file);
    const name =
      last === undefined ? csvFileName(avl.path, null, "volar-solve.json") : solveJsonFileName(avl.path, last.case);
    return { text, offered: vscode.Uri.joinPath(avl, "..", name), single: last !== undefined };
  }

  /** T1820: the file Save JSON wrote last. */
  private savedJson: vscode.Uri | undefined;

  /**
   * T1820: show the JSON answer of the results shown in an editor (Open
   * JSON): the file it was saved to, or else an unsaved editor with the
   * name Save JSON offers. By that name VS Code checks it against the solve
   * schema and explains its fields. A file or editor of that name with
   * another answer is left alone: the next free name is taken
   * (NAME-case-N-2.volar-solve.json).
   */
  async openJson(): Promise<vscode.TextEditor | undefined> {
    const json = this.shownJson();
    if (json === undefined) {
      return undefined;
    }
    const { text, offered } = json;
    const kept = this.savedJson;
    const doc =
      kept !== undefined && sameText(await fileText(kept), text)
        ? await vscode.workspace.openTextDocument(kept)
        : await unsavedText(offered, text);
    return vscode.window.showTextDocument(doc, { preview: false });
  }

  /** T1736, for tests: where the next Save chart writes, without asking. */
  private chartTarget: vscode.Uri | undefined;

  /** T3563, for tests: asks the page for a picture of its chart (a report "shown" follows). */
  askShown(): void {
    void this.panel?.webview.postMessage({ type: "shown" });
  }

  /** T1736, for tests: press the chart's Save chart button, with `target` for the file (its "exported" report follows). */
  saveChart(target: vscode.Uri): boolean {
    this.chartTarget = target;
    return this.press("chart-save");
  }

  /**
   * T1736: write the chart to `target`, or to a file the user picks
   * (offered beside the .avl file as NAME-case-N.delta-cp.svg, T2671: or
   * .shear.svg, .bending.svg, .torsion.svg, T3650: .cp.svg, T3254: .downwash.svg); the file written, if any.
   */
  private async writeChart(
    plot: PlotFile,
    kind: ChartKind,
    target: vscode.Uri | undefined,
  ): Promise<vscode.Uri | undefined> {
    const last = this.last ?? this.savedCase();
    if (last === undefined) {
      return undefined;
    }
    const avl = vscode.Uri.parse(last.uri);
    const offered = vscode.Uri.joinPath(avl, "..", csvFileName(avl.path, last.case, `${kind}.svg`));
    return writePlot(
      plot,
      target,
      offered,
      `Save the ${{ "delta-cp": "Delta Cp", cp: "Cp" }[kind as string] ?? kind} chart`,
    );
  }

  /** T3156: the saved result shown as its case of the file it was saved from, for the names that are offered: "bd-case-1.volar-solve.json" is bd's. */
  private savedCase(): { uri: string; case: number } | undefined {
    const file = this.saved?.plain.savedIn;
    return this.saved === undefined || file === undefined
      ? undefined
      : { uri: file.replace(/(-case-\d+|-all-cases)?(\.volar-solve)?\.json$/i, ".avl"), case: this.saved.case };
  }

  /** T1729: the results shown, each sorted table in the order the panel shows it. */
  private ordered(): Results | undefined {
    return this.shown === undefined ? undefined : orderedResults(this.shown, this.orders);
  }

  private async save(
    target: vscode.Uri | undefined,
    ext: "csv" | "md",
    text: (r: Results) => string,
    title: string,
  ): Promise<vscode.Uri | undefined> {
    const shown = this.ordered();
    const last = this.last ?? this.savedCase();
    // T1729: the All cases table is saved too (no one case: "bd-all-cases.csv").
    const file = last?.uri ?? shown?.allCasesOf;
    if (shown === undefined || file === undefined || shown.tables.length === 0) {
      return undefined;
    }
    const avl = vscode.Uri.parse(file);
    const uri =
      target ??
      (await vscode.window.showSaveDialog({
        defaultUri: vscode.Uri.joinPath(avl, "..", csvFileName(avl.path, last?.case ?? null, ext)),
        filters: ext === "csv" ? { CSV: ["csv"] } : { Markdown: ["md"] },
        title,
      }));
    if (uri === undefined) {
      return undefined;
    }
    return (await saveFile(uri, text(shown))) ? uri : undefined;
  }

  /** T1620, for tests: press the panel's Export CSV or Clear differences button, or the Copy or (T1635) MD button of the table titled `title`. */
  press(
    button:
      | "copy"
      | "markdown"
      | "export"
      | "report"
      | "save-report"
      | "save-json"
      | "open-json"
      | "save-modes"
      | "clear"
      | "trefftz"
      | "pin"
      | "open-all"
      | "fold-all"
      | "link"
      | "animate"
      | "chart-copy"
      | "chart-flip"
      | "chart-sides"
      | "chart-save"
      | "chart-copy-svg"
      | "chart-copy-picture"
      | "chart-hidden"
      | "diff-mode"
      | "only-changed"
      | "back"
      | "sort"
      | "columns"
      | "options"
      | "over-speed"
      | "new-mass"
      | "alone"
      | "run-failed",
    title?: string,
    row?: number,
  ): boolean {
    if (this.panel === undefined) {
      return false;
    }
    void this.panel.webview.postMessage({ type: "press", button, title, row });
    return true;
  }

  /**
   * T1647, for tests: press `key` on the heading of the table titled
   * `title`, or on its row `row`'s link; T1652: without a title, a shortcut
   * ("Ctrl+f", "Alt+ArrowDown") where the focus is (T1658: with a title,
   * "Alt+ArrowLeft" too).
   */
  key(key: string, title?: string, row?: number): boolean {
    if (this.panel === undefined) {
      return false;
    }
    void this.panel.webview.postMessage({ type: "key", key, title, row });
    return true;
  }

  /** T1643, for tests: type `text` into the filter box, or (T1650) press Escape in it with `"\u001b"` (its "filtered" report follows). */
  filter(text: string): boolean {
    if (this.panel === undefined) {
      return false;
    }
    void this.panel.webview.postMessage(
      text === "\u001b" ? { type: "filter", key: "Escape" } : { type: "filter", text },
    );
    return true;
  }

  /** T2836: ask the page for its scroll position (tests), T2927 after a scroll to `left`. */
  view(left?: number): void {
    void this.panel?.webview.postMessage({ type: "view", left });
  }

  /** T2903: the run the one shown is compared with (the run before it doesn't count), or undefined. */
  private comparedRun(): ComparedRun | undefined {
    const { last, shown } = this;
    if (last === undefined || shown?.compared !== true) {
      return undefined;
    }
    const at = { uri: last.uri, case: last.case, own: last.answer };
    if (shown.comparedWith !== undefined) {
      const as = shown.comparedAs === undefined ? "" : `, ${shown.comparedAs}`;
      return { ...at, label: `case ${caseOf(shown.comparedWith, shown.comparedFile)}${as}`, answer: this.other };
    }
    const base = this.history.pinnedBase;
    return base === undefined ? undefined : { ...at, label: "the pinned run", answer: this.answers.get(base) ?? null };
  }

  /** T3930: how many drawings the page was sent, each of which it reports with its number. */
  drawings = 0;

  /** Draws what is shown; T3504: `was`: the file's name until now, whose place in the page it keeps. */
  private post(was?: string): void {
    const c = this.comparedRun();
    const same = (["uri", "case", "label", "answer", "own"] as const).every((k) => c?.[k] === this.told?.[k]);
    if (!same) {
      this.told = c;
      this.compares.fire(c);
    }
    if (this.panel !== undefined && this.ready && this.shown !== undefined) {
      this.drawings += 1;
      void this.panel.webview.postMessage({
        type: "results",
        drawing: this.drawings,
        // T2836: with the file, so that another file's results start at the top.
        results: {
          ...this.shown,
          file: this.last?.uri ?? this.shown.allCasesOf ?? this.shown.savedIn,
          // T2919: kept by the page, to make the run again after a restart.
          run:
            this.last === undefined
              ? undefined
              : runShown(this.last, this.history.comparing, this.history.comparingFile),
        },
        was,
        differences: this.shownMode,
        // T1724: the run shown came from a click on its file's All cases table.
        back: canGoBack(this.allCases?.uri, this.last?.uri),
      });
    }
  }

  private html(webview: vscode.Webview): string {
    const nonce = crypto.randomBytes(16).toString("base64");
    const script = "results.js";
    const modules = pageModules(vscode.Uri.joinPath(this.extensionUri, "media").fsPath, script);
    const csp = [
      "default-src 'none'",
      `style-src ${webview.cspSource} 'unsafe-inline'`,
      scriptSources(nonce),
      // T2883: a saved plot's picture is drawn from its SVG text.
      "img-src data:",
    ].join("; ");
    return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="${csp}">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>VOLAR Results</title>
<style>
  /* T3588: the scroll bar keeps its place while there is none: a plot as wide as the page would else come out in one of two sizes. */
  html { scrollbar-gutter: stable; }
  body { color: var(--vscode-foreground); background: var(--vscode-editor-background); font-family: var(--vscode-font-family); font-size: var(--vscode-font-size); padding: 8px 16px; }
  /* T2927: beside a table wider than the panel (the ones without .fits), everything else stays in view when the page scrolls sideways; media/results.js sets how wide the view is. */
  body { width: max-content; min-width: 100%; box-sizing: border-box; }
  body > :not(#tables, script), #tables > :not(table), #tables > table.fits { position: sticky; left: 16px; max-width: var(--wide, calc(100vw - 32px)); box-sizing: border-box; }
  #tables > h2.fold, #tables > table.fold.fits { left: 32px; max-width: calc(var(--wide, calc(100vw - 32px)) - 16px); }
  /* T2953: and the first column of such a table, over the others, with a line that shows where they pass under it (its row's colour on the panel's own, since a theme's row colours let through what is under them). */
  #tables > table:not(.fits) tr:not(.chart) > :first-child { position: sticky; left: 0; z-index: 1; background: linear-gradient(to left, var(--vscode-descriptionForeground) 1px, transparent 1px), linear-gradient(var(--row, transparent), var(--row, transparent)), var(--vscode-editor-background); }
  tr.alt { --row: var(--vscode-list-hoverBackground); }
  tr.picked { --row: var(--vscode-list-activeSelectionBackground); }
  h1 { font-size: 1.2em; font-weight: 600; margin: 4px 0 8px; }
  h2 { font-size: 1.05em; font-weight: 600; margin: 16px 0 6px; border-bottom: 1px solid var(--vscode-panel-border); padding-bottom: 4px; display: flex; align-items: center; gap: 8px; }
  th.sort { cursor: pointer; }
  button { color: var(--vscode-button-secondaryForeground); background: var(--vscode-button-secondaryBackground); border: 1px solid var(--vscode-button-border, transparent); padding: 1px 7px; font-family: inherit; font-size: 0.85em; cursor: pointer; }
  button:hover { background: var(--vscode-button-secondaryHoverBackground); }
  button:focus-visible, h2.fold:focus-visible, td a:focus-visible, #filter:focus-visible { outline: 1px solid var(--vscode-focusBorder); outline-offset: 1px; }
  #actions { display: flex; flex-wrap: wrap; gap: 4px 6px; margin: 2px 0 6px; }
  #actions [hidden] { display: none; }
  #actions .sep { width: 1px; background: var(--vscode-panel-border); margin: 0 2px; }
  .diff { color: var(--vscode-charts-orange); font-size: 0.85em; padding-left: 6px; }
  table { border-collapse: collapse; }
  th { text-align: right; font-weight: 600; padding: 2px 10px; color: var(--vscode-descriptionForeground); }
  th:first-child, td:first-child { text-align: left; }
  th.text, td.text { text-align: left; }
  td { text-align: right; padding: 2px 10px; font-family: var(--vscode-editor-font-family); white-space: pre; }
  tr.alt td { background: var(--vscode-list-hoverBackground); }
  td mark { color: inherit; background: var(--vscode-editor-findMatchHighlightBackground, rgba(234, 92, 0, 0.33)); }
  h2.fold { cursor: pointer; margin-left: 16px; font-weight: 500; }
  h2.fold > span::before { content: "▸ "; }
  h2.fold.open > span::before { content: "▾ "; }
  table.fold { margin-left: 16px; }
  table.fold :is(th, td) { padding: 2px 7px; }
  tr.range td.cases { cursor: pointer; }
  /* T2745: which of the marked rows hold the lowest and the highest number. */
  td.lowest::before { content: "\\25BC"; }
  td.highest::before { content: "\\25B2"; }
  td:is(.lowest, .highest)::before { margin-right: 0.4em; font-size: 0.75em; }
  tr.range td { color: var(--vscode-descriptionForeground); border-top: 1px solid var(--vscode-panel-border); }
  p.caption { color: var(--vscode-descriptionForeground); margin: 4px 0 0; white-space: pre-line; }
  details.noted-list { color: var(--vscode-descriptionForeground); margin: 4px 0 0; }
  details.noted-list ul { margin: 2px 0 0; padding-left: 18px; }
  td a { color: var(--vscode-textLink-foreground); text-decoration: none; }
  td a:hover { text-decoration: underline; }
  td.under-dot, tr.under-dot { outline: 2px solid var(--vscode-focusBorder); outline-offset: -2px; }
  tr.picked td { background: var(--vscode-list-activeSelectionBackground); color: var(--vscode-list-activeSelectionForeground); }
  #banner { color: var(--vscode-errorForeground); background: var(--vscode-inputValidation-errorBackground); border: 1px solid var(--vscode-inputValidation-errorBorder); padding: 6px 8px; margin-bottom: 8px; white-space: pre-wrap; }
  #filter { margin-left: auto; min-width: 10em; color: var(--vscode-input-foreground); background: var(--vscode-input-background); border: 1px solid var(--vscode-input-border, transparent); padding: 1px 6px; font-family: inherit; font-size: 0.85em; }
  #tables .filtered { display: none; }
  /* Room after the last table, so that any table can scroll to the top of the view (reveal, a kept top table); T2836: media/results.js sets how much. */
  #tables::after { content: ""; display: block; height: var(--room, 0); }
  #recent { color: var(--vscode-dropdown-foreground); background: var(--vscode-dropdown-background); border: 1px solid var(--vscode-dropdown-border, transparent); font-family: inherit; font-size: 0.85em; max-width: 12em; }
  #filter-note { color: var(--vscode-editorWarning-foreground); margin-left: 8px; }
  #keys-help { color: var(--vscode-descriptionForeground); font-size: 0.9em; margin: 0 0 8px; }
  #compared { color: var(--vscode-charts-orange); margin-bottom: 8px; }
  #note { color: var(--vscode-editorWarning-foreground); margin-bottom: 8px; }
  #tables tr.chart td { text-align: left; padding: 6px 10px; background: none; white-space: normal; }
  tr.chart .view { position: sticky; left: 26px; width: fit-content; }
  tr.chart .chart-hidden { margin-top: 4px; }
  tr.chart .chart-hidden button { margin-right: 6px; }
  svg.chart { font-size: 10px; fill: var(--vscode-descriptionForeground); }
  svg.chart .frame { fill: none; stroke: var(--vscode-panel-border); }
  svg.chart .zero { stroke: var(--vscode-descriptionForeground); stroke-dasharray: 3 3; }
  svg.chart .line { fill: none; stroke: var(--vscode-charts-blue); stroke-width: 1.5; }
  svg.chart .was { fill: none; stroke: var(--vscode-charts-blue); stroke-width: 1; stroke-opacity: 0.6; }
  svg.chart .lower { stroke-dasharray: 5 3; }
  svg.chart .line-0 .dots, svg.chart text.line-0 { fill: var(--vscode-charts-blue); }
  svg.chart .line-1 .line, svg.chart .line-1 .was { stroke: var(--vscode-charts-orange); }
  svg.chart .line-1 .dots, svg.chart text.line-1 { fill: var(--vscode-charts-orange); }
  svg.chart .line-2 .line, svg.chart .line-2 .was { stroke: var(--vscode-charts-green); }
  svg.chart .line-2 .dots, svg.chart text.line-2 { fill: var(--vscode-charts-green); }
  svg.chart .line-3 .line, svg.chart .line-3 .was { stroke: var(--vscode-charts-purple); }
  svg.chart .line-3 .dots, svg.chart text.line-3 { fill: var(--vscode-charts-purple); }
</style>
</head>
<body>
<h1 id="heading">Run a case from the VOLAR Model tree.</h1>
<div id="actions" role="toolbar" aria-label="Results">
<button id="back" hidden title="Show the All cases table again, without running anything">Back to all cases</button>
<button id="report" hidden title="Copy all tables as one Markdown report">Copy report</button>
<button id="save-report" hidden title="Save all tables as one Markdown file">Save report</button>
<button id="save-json" hidden title="Save the answer as JSON (NAME-case-N.volar-solve.json, or NAME-all-cases.volar-solve.json for the All cases table; checked against the solve schema)">Save JSON</button>
<button id="open-json" hidden title="Show the answer's JSON in an editor (the saved file, or an unsaved one); hover a field there for what it is, its unit and its sign">Open JSON</button>
<button id="save-modes" hidden title="Save this run case's modes as AVL's eigenvalue file, for the Overlay file... of a root locus plot or the D of AVL's MODE menu">Save eigenvalue file</button>
<button id="export" hidden title="Save all tables as one CSV file">Export CSV</button>
<span id="sep" class="sep" hidden aria-hidden="true"></span>
<button id="trefftz" hidden title="Show AVL's Trefftz plane plot of this run">Trefftz plane</button>
<button id="pin" hidden title="Compare later runs of this case with this run">Pin</button>
<button id="compare" hidden title="Show each number's difference from another run case, of this file or of another .avl file in its folder">Compare...</button>
<button id="clear" hidden title="Hide the differences">Clear differences</button>
<button id="diff-mode" hidden title="Show the differences as percentages or as plain changes">Percent</button>
<button id="only-changed" hidden title="Leave out the rows that are the same in both runs, or show every row">Only changes</button>
<input id="filter" type="search" hidden placeholder="Filter rows (name, &gt;0.5)" title="A row name or table title (cl); a number past a bound in any column (&gt;0.5, &lt;-1e-3) or in one column (alpha&gt;0.5); up to 4 conditions, all met (cl alpha&gt;0 alpha&lt;1)" aria-label="Filter rows by name or table title, or by value">
<select id="recent" hidden title="Recent filters" aria-label="Recent filters"></select>
<span id="filter-note" hidden role="status"></span>
<button id="keys" hidden title="Keyboard shortcuts" aria-expanded="false">?</button>
</div>
<div id="keys-help" hidden>Ctrl+F (Cmd+F): filter rows. Alt+Up, Alt+Down: previous, next table; Home, End: first, last. Enter or Space on a folded table's title: open or fold it; Alt+Right, Alt+Left: open, fold. Enter on a row link: open its table. Escape in the filter box: clear it. Filter: a row name or table title (cl), a number past a bound in any column (&gt;0.5, &lt;-1e-3) or in one column (alpha&gt;0.5), up to 4 conditions, all met (cl alpha&gt;0 alpha&lt;1).</div>
<div id="note" hidden></div>
<div id="compared" hidden></div>
<div id="banner" hidden></div>
<div id="tables"></div>
${pageScripts(nonce, modules, script)}
</body>
</html>`;
  }

  dispose(): void {
    this.panel?.dispose();
    this.reports.dispose();
    this.needComparison.dispose();
    this.compares.dispose();
    this.cameBack.dispose();
    this.tableCameBack.dispose();
    this.pickedStrip.dispose();
    this.hoveredVortex.dispose();
    this.strippedRow.dispose();
    this.pickedCase.dispose();
    this.askedColumns.dispose();
    this.askedModesOptions.dispose();
    this.askedMassFile.dispose();
    this.askedOverSpeed.dispose();
    this.askedAlone.dispose();
    this.askedAnimation.dispose();
  }
}
