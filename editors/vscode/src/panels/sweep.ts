// The sweep editor (T1616, last part of T813): a custom editor for
// `*.sweep.toml` files ("Open With: VOLAR Sweep Editor") that shows the
// server's `volar/sweep` form (media/sweep.js, media/sweep-form.js) and
// writes each form edit back to the file through `volar/sweepEdit`, as the
// one text edit a hand edit would make (docs/vscode-model.md). The parser's
// error shows above the form; "Run sweep" runs `volar sweep` on the file in
// a terminal (trusted folders only).

import * as crypto from "crypto";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import { fileStamp, FOLDER_FILES, namedFolders, readFiles, UnreadFile } from "../watched";
import type { LanguageClient } from "vscode-languageclient/node";
import { COMMANDS } from "../commands/messages";
import { differencesFileName, plotFileName } from "./file-names";
import { scriptMissing } from "./kept-tab";
import { NOTE_STYLE, SIDEWAYS_STYLE } from "./note-style";
import { loadPage } from "./page-load";
import { pageModules, pageScripts, scriptSources } from "./page-modules";
import { type NoteAct, type PlotNote } from "./plot";
import { saveFile } from "../save-file";
import { unsavedText } from "../unsaved";
import { reason, writeNewFile } from "../whole-files";
import { pictureCopied, plotOf, shownPlot, writePlot, type CopiedPicture, type ShownPlot } from "./save-plot";
import {
  PICKED_FILES,
  RERUN_CHOICES,
  csvRowRange,
  failedLinesText,
  parameterBlocks,
  parseParameterBlocks,
  rerunNotice,
  SENSITIVITIES_TITLE,
  sensitivitiesAnswer,
  SweepForm,
  failedPoints,
  freeSweepName,
  relativeName,
  rerunSweepText,
  summaryWatch,
} from "./sweep-files";

export const SWEEP_EDITOR_VIEW_TYPE = "volar.sweepEditor";
export const OPEN_SWEEP_EDITOR_COMMAND = "volar.openSweepEditor";
/** T1762: write a starter sweep file beside an .avl file and open it. */
export const NEW_SWEEP_FILE_COMMAND = "volar.newSweepFile";
/** T1808: rerun a sweep file's failed points (complete the CSV or a new sweep file) without its editor. */
export const RERUN_FAILED_SWEEP_COMMAND = "volar.rerunFailedSweep";
/** T1805: the failed points of a sweep file's CSV as [[parameter]] tables on the clipboard. */
export const COPY_FAILED_PARAMETERS_COMMAND = "volar.copyFailedParameters";

/** T2834: why a sweep has no results to show, and where to name them. */
const NO_CSV = "the sweep file has no csv key: name a CSV file under Output";

/** T3160: an output's largest difference between two sweeps, as `volar compare` gives it; null: no row has both. */
export interface LargestChange {
  readonly name: string;
  readonly largest: {
    readonly row: number;
    readonly first: number;
    readonly second: number;
    readonly change: number;
  } | null;
}

/** volar-lsp's answer to `volar/sweepRowModel`; `text` null: nothing of the model is swept, `path` is the sweep's own. */
type RowModel = { readonly path: string; readonly text: string | null } | { readonly error: string };

/** What the webview reports back (tests wait on these). */
export type SweepReport =
  /** T3112: `reads`: the line under the model files. */
  // T3930: `version`: the text's (`TextDocument.version`) that the form is of.
  | {
      readonly type: "drawn";
      readonly uri: string;
      readonly fields: number;
      readonly reads: string | null;
      readonly version: number;
    }
  | { readonly type: "shownError"; readonly uri: string; readonly message: string }
  /** T2928: `beyond`, here and in "summarised": how far the page itself goes to the right (pixels). */
  /** T2929: `farRight`, here and in "summarised": how far the table goes in its box, and its first column's distance from the box's left edge there (pixels); T3699: and the sides with hidden columns and their shade at its start, on the way and there. */
  | {
      readonly type: "previewed";
      readonly uri: string;
      readonly rows: number;
      readonly beyond: number;
      readonly farRight: readonly [number, number, readonly string[]];
    }
  | {
      readonly type: "summarised";
      readonly uri: string;
      readonly rows: number;
      readonly caption: string;
      readonly beyond: number;
      readonly farRight: readonly [number, number, readonly string[]];
    }
  | {
      /** T3881: the line that a file of the sweep is newer than its CSV, "" when it goes. */
      readonly type: "older";
      readonly uri: string;
      readonly text: string;
    }
  | {
      readonly type: "strongest-shown";
      readonly uri: string;
      readonly caption: string;
      /** The line about twice the vortex counts, "" without one. */
      readonly mesh: string;
      /** T3870: that the numbers are of an earlier version of the file, "" otherwise. */
      readonly old: string;
      readonly columns: readonly string[];
      readonly dimensions: readonly {
        path: string;
        value: number;
        changes: (number | null)[];
        sweep: boolean;
        apart: boolean[];
        twice: (number | null)[] | null;
      }[];
      readonly failed: readonly { path: string; error: string }[];
      /** How many of the dimensions are listed. */
      readonly listed: number;
    }
  | {
      readonly type: "reached" | "best-rows";
      readonly uri: string;
      readonly lines: readonly string[];
      /** T3856: a redrawn page shows the last answer once more. */
      readonly again: boolean;
      /** T3857: how many times the page has asked it. */
      readonly asked: number;
    }
  | {
      readonly type: "results-shown";
      readonly uri: string;
      readonly rows: number;
      readonly lines: number;
      readonly caption: string;
      /** T3518: why the results are not compared with the CSV picked for it. */
      readonly refused?: string;
      /** T3160: each output's largest difference from the CSV compared with. */
      readonly changes?: LargestChange[];
      /** T3077: what the filter over them says. */
      readonly filter?: string;
    }
  /** T2987: after a click in the results' range row: its column (null: the marks are gone), the CSV rows marked in the table and in the plot. */
  | {
      readonly type: "range-marked";
      readonly uri: string;
      readonly column: string | null;
      readonly low: readonly number[];
      readonly high: readonly number[];
      readonly dots: readonly number[];
    }
  | { readonly type: "plot-saved"; readonly uri: string; readonly file: string; readonly svg: string }
  /** T3563: the plot at a saved file's size. */
  | ({ readonly type: "shown"; readonly uri: string } & ShownPlot)
  | { readonly type: "differences-saved"; readonly uri: string; readonly file: string }
  | ({ readonly type: "picture-copied"; readonly uri: string } & CopiedPicture)
  | { readonly type: "notes"; readonly uri: string; readonly notes: readonly PlotNote[] }
  | { readonly type: "copied"; readonly uri: string; readonly text: string }
  | { readonly type: "row-shown"; readonly uri: string; readonly file: string; readonly row: number }
  /** T3143: `model`: the document with the model of the row's point. */
  | { readonly type: "model-shown"; readonly uri: string; readonly model: string; readonly row: number };

/** A `volar/sweepEdit` change (see docs/vscode-model.md). */
export type SweepChange = { readonly op: string } & Record<string, unknown>;

/** T1617: what "Show results" shows: the CSV's full path and text, or why there is none. */
export interface SweepResults {
  readonly csv: string | null;
  readonly text: string | null;
  readonly error: string | null;
}

/** T1617: a larger CSV is not shown (the webview would hold it several times). */
const MAX_RESULTS_BYTES = 20e6;

/** T1617: the plot's line colours, from VS Code's theme (MAX_LINES of media/sweep-results.js). */
export const LINE_COLOURS = ["blue", "orange", "green", "purple", "red", "yellow"].map(
  (c) => `var(--vscode-charts-${c})`,
);

/** T1617: the CSV file `csv`, called `name`, as `volar sweep` wrote it. */
async function readCsv(csv: string, name: string): Promise<SweepResults> {
  try {
    const { size } = await fs.promises.stat(csv);
    if (size > MAX_RESULTS_BYTES) {
      return { csv, text: null, error: `${name} is too large to show here (${Math.round(size / 1e6)} MB)` };
    }
    return { csv, text: await fs.promises.readFile(csv, "utf8"), error: null };
  } catch (e) {
    const missing = (e as NodeJS.ErrnoException).code === "ENOENT";
    const why = missing ? "is not written yet: run the sweep" : `does not read: ${String(e)}`;
    return { csv, text: null, error: `${name} ${why}` };
  }
}

/** T3995: how often a CSV on show is looked at, ms, for changes that its watcher missed. */
const LOOK_EVERY = 1000;

/** T1772, T1617: calls `again` whenever the CSV a reply names is written, replaced or deleted. */
class CsvFollower implements vscode.Disposable {
  private watched:
    | { key: string; watcher: vscode.FileSystemWatcher; unread: UnreadFile; looks: NodeJS.Timeout }
    | undefined;
  /** The editor is closed: a reply still on its way starts no watcher. */
  private closed = false;

  constructor(private readonly again: () => void) {}

  /** Follow the CSV that `reply` names (none: stop). T3995: `stamp`: the file's from just before it was read, if known. */
  follow(reply: unknown, stamp: string | null | undefined): void {
    const w = summaryWatch(reply);
    const key = w === undefined ? "" : `${w.folder}\n${w.file}`;
    if (this.closed || this.watched?.key === key) {
      this.watched?.unread.reading(stamp);
      return;
    }
    this.stop();
    if (w !== undefined) {
      const watcher = vscode.workspace.createFileSystemWatcher(
        new vscode.RelativePattern(vscode.Uri.file(w.folder), w.file),
      );
      watcher.onDidCreate(this.again);
      watcher.onDidChange(this.again);
      watcher.onDidDelete(this.again);
      const unread = new UnreadFile(stamp);
      const look = async (): Promise<void> => {
        const now = await fileStamp(path.join(w.folder, w.file));
        if (this.watched?.unread === unread && unread.missed(now)) {
          this.again();
        }
      };
      // T3995, a second late: only a change that the watcher missed waits for the next look.
      const looks = setInterval(() => void look(), LOOK_EVERY);
      this.watched = { key, watcher, unread, looks };
    }
  }

  dispose(): void {
    this.closed = true;
    this.stop();
  }

  private stop(): void {
    this.watched?.watcher.dispose();
    clearInterval(this.watched?.looks);
    this.watched = undefined;
  }
}

/** T3231: calls `again` whenever a file of `FOLDER_FILES` in one of some folders changes. */
class FolderFollower implements vscode.Disposable {
  private readonly watchers = new Map<string, vscode.FileSystemWatcher>();
  /** The editor is closed: a reply still on its way starts no watcher. */
  private closed = false;

  constructor(private readonly again: () => void) {}

  /** Follow these folders and no others. */
  follow(folders: string[]): void {
    for (const [folder, watcher] of this.watchers) {
      if (!folders.includes(folder)) {
        watcher.dispose();
        this.watchers.delete(folder);
      }
    }
    for (const folder of folders) {
      if (this.closed || this.watchers.has(folder)) {
        continue;
      }
      const watcher = vscode.workspace.createFileSystemWatcher(
        new vscode.RelativePattern(vscode.Uri.file(folder), FOLDER_FILES),
      );
      watcher.onDidCreate(this.again);
      watcher.onDidChange(this.again);
      watcher.onDidDelete(this.again);
      this.watchers.set(folder, watcher);
    }
  }

  dispose(): void {
    this.closed = true;
    this.follow([]);
  }
}

export class SweepEditorProvider implements vscode.CustomTextEditorProvider, vscode.Disposable {
  private readonly reports = new vscode.EventEmitter<SweepReport>();
  /** Fires when an editor draws its form or shows an error. */
  readonly onDidReport = this.reports.event;
  /** T1772: "Show summary" of each open sweep editor, by document URI. */
  private readonly summarisers = new Map<string, () => Promise<void>>();
  /** T1617: "Show results" of each open sweep editor, by document URI; `shown` once it was pressed. */
  private readonly resultShowers = new Map<
    string,
    {
      send: () => Promise<void>;
      shown: boolean;
      savePlot: (target: vscode.Uri) => void;
      saveDifferences: (target: vscode.Uri) => void;
      compare: (other: string) => Promise<void>;
      post: (m: object) => void;
    }
  >();

  constructor(
    private readonly extensionUri: vscode.Uri,
    private readonly client: LanguageClient,
  ) {}

  async resolveCustomTextEditor(document: vscode.TextDocument, panel: vscode.WebviewPanel): Promise<void> {
    panel.webview.options = { enableScripts: true, localResourceRoots: [] };
    loadPage(panel, () => this.html(panel.webview), scriptMissing);
    // T2956: apart from the text's own tab.
    panel.title = `VOLAR Sweep: ${document.uri.path.split("/").pop() ?? ""}`;
    let ready = false;
    // T3495: an answer can come once the editor has closed, and a closed page takes none.
    let closed = false;
    const post = (m: object): void => void (closed || panel.webview.postMessage(m));
    const uri = document.uri.toString();
    const sendForm = async (): Promise<void> => {
      if (!ready) {
        return;
      }
      const { version } = document;
      const answer = await this.client.sendRequest<unknown>("volar/sweep", { textDocument: { uri } });
      if (document.uri.scheme === "file") {
        named.follow(namedFolders(answer, path.dirname(document.uri.fsPath)));
      }
      // T3865: the summary and the results on show go on with the CSV that the file names now. Asked
      // before the form is sent: an answer still on its way, of the old CSV, is overtaken.
      const csv = (answer as { sweep?: { csv?: string | null } | null } | null)?.sweep?.csv;
      if (csv !== undefined) {
        if (shownCsv !== undefined && shownCsv !== csv) {
          void (summaries > 0 && sendSummary());
          void (showResults.shown && sendResults());
        }
        shownCsv = csv;
      }
      // T1761: the file's name for the form's title line.
      const name = document.uri.path.split("/").pop() ?? "";
      post({ type: "form", answer, trusted: vscode.workspace.isTrusted, name, version });
      read = document.uri.scheme === "file" ? readFiles(answer, path.dirname(document.uri.fsPath)) : [];
      await sendTimes();
    };
    /** The CSV that the last form's sweep names (null: none). */
    const csvPath = (): string | null =>
      typeof shownCsv === "string" ? path.resolve(path.dirname(document.uri.fsPath), shownCsv) : null;
    /** T3995: its stamp, for `CsvFollower.follow`. */
    const csvStamp = async (): Promise<string | null | undefined> => {
      const csv = csvPath();
      return csv === null ? undefined : await fileStamp(csv);
    };
    /** T3881: the files that decide the numbers, of the last form. */
    let read: string[] = [];
    let timed = 0;
    // T3881: when they and the CSV were last written: with each form (it follows
    // them) and each summary or result (those follow the CSV).
    const sendTimes = async (): Promise<void> => {
      const turn = ++timed;
      const time = async (file: string): Promise<number | null> => {
        try {
          return (await fs.promises.stat(file)).mtimeMs;
        } catch {
          return null;
        }
      };
      const files = await Promise.all(read.map(async (f) => ({ name: path.basename(f), time: await time(f) })));
      const csv = csvPath();
      const written = csv === null ? null : await time(csv);
      if (turn === timed) {
        post({ type: "times", files, csv: written, name: csv === null ? null : shownCsv });
      }
    };
    // T1772: once asked for, the summary follows the CSV file: a run that
    // writes it (or a later one that replaces it) redraws the table. T1617:
    // so do the results.
    const summaryFollows = new CsvFollower(() => void sendSummary());
    /** How often the summary was asked for. */
    let summaries = 0;
    /** The CSV that the last form's sweep names (undefined: no form yet). */
    let shownCsv: string | null | undefined;
    const sendSummary = async (): Promise<void> => {
      const turn = ++summaries;
      const stamp = await csvStamp();
      const reply = await this.sweepSummary(document);
      if (turn === summaries) {
        post({ type: "summary", reply });
        summaryFollows.follow(reply, stamp);
        await sendTimes();
      }
    };
    this.summarisers.set(uri, sendSummary);
    const resultsFollow = new CsvFollower(() => void sendResults());
    // T3518: the CSV that the results are compared with, followed as theirs is.
    let compared: string | undefined;
    const comparedFollows = new CsvFollower(() => void sendResults());
    const compareWith = async (other: string | undefined): Promise<void> => {
      compared = other;
      await sendResults();
    };
    let asked = 0;
    // T2832: where the tests save the plot instead of asking.
    let plotTarget: vscode.Uri | undefined;
    // T3542: and the differences.
    let differencesTarget: vscode.Uri | undefined;
    const showResults = {
      send: () => sendResults(),
      shown: false,
      savePlot: (target: vscode.Uri) => {
        plotTarget = target;
        post({ type: "press-save-plot" });
      },
      saveDifferences: (target: vscode.Uri) => {
        differencesTarget = target;
        post({ type: "press-save-differences" });
      },
      compare: compareWith,
      post,
    };
    const sendResults = async (): Promise<void> => {
      showResults.shown = true;
      const turn = ++asked;
      const stamp = await csvStamp();
      const reply = await this.sweepResults(document);
      const otherStamp = compared === undefined ? undefined : await fileStamp(compared);
      const other = compared === undefined ? null : await readCsv(compared, path.basename(compared));
      // An answer overtaken by a later one would show an older file.
      if (turn === asked) {
        post({ type: "results", reply, other });
        resultsFollow.follow(reply, stamp);
        comparedFollows.follow(other, otherStamp);
        await sendTimes();
      }
    };
    this.resultShowers.set(uri, showResults);
    // T2388: the form follows the model, mass and run files beside the
    // sweep file (its run cases, file notes and dropped trims read them).
    const files =
      document.uri.scheme === "file"
        ? vscode.workspace.createFileSystemWatcher(
            new vscode.RelativePattern(vscode.Uri.file(path.dirname(document.uri.fsPath)), FOLDER_FILES),
          )
        : undefined;
    const refetch = (): void => void sendForm();
    // T3231: and those beside a model (or named) in another folder.
    const named = new FolderFollower(refetch);
    files?.onDidCreate(refetch);
    files?.onDidChange(refetch);
    files?.onDidDelete(refetch);
    // T3378: ends the sensitivities being worked out; so does closing the editor.
    let stop: vscode.CancellationTokenSource | undefined;
    const subs = [
      { dispose: () => stop?.cancel() },
      { dispose: () => files?.dispose() },
      named,
      summaryFollows,
      resultsFollow,
      comparedFollows,
      { dispose: () => this.summarisers.delete(uri) },
      { dispose: () => this.resultShowers.delete(uri) },
      vscode.workspace.onDidChangeTextDocument((e) => {
        if (e.document.uri.toString() === uri && e.contentChanges.length > 0) {
          void sendForm();
        }
      }),
      panel.webview.onDidReceiveMessage(async (m: { type?: string } & Record<string, unknown>) => {
        if (m.type === "ready") {
          ready = true;
          await sendForm();
        } else if (m.type === "change") {
          const error = await this.applyChange(document, m.change as SweepChange);
          if (error !== undefined) {
            post({ type: "error", message: error });
          }
        } else if (m.type === "pick-file") {
          const error = await this.pickFile(document, String(m.key));
          if (error !== undefined) {
            post({ type: "error", message: error });
          }
        } else if (m.type === "open-file") {
          const error = await this.openFile(document, String(m.name));
          if (error !== undefined) {
            post({ type: "error", message: error });
          }
        } else if (m.type === "paste-parameters") {
          // T1801: [[parameter]] tables from the clipboard replace the parameters.
          const parameters = parseParameterBlocks(await vscode.env.clipboard.readText());
          const error =
            typeof parameters === "string"
              ? parameters
              : await this.applyChange(document, { op: "replaceParameters", parameters });
          if (error !== undefined) {
            post({ type: "error", message: error });
          }
        } else if (m.type === "copy-failed-parameters") {
          // T1800: the failed points as [[parameter]] tables.
          const got = await this.copyFailedParameters(document);
          if (typeof got === "string") {
            post({ type: "error", message: got });
          } else {
            this.reports.fire({ type: "copied", uri, text: got.text });
          }
        } else if (m.type === "copy-failed") {
          // T1799: the CSV's header and failed lines, as `volar sweep --summary CSV --failed` prints them.
          const file = path.resolve(path.dirname(document.uri.fsPath), String(m.name));
          const rows = Array.isArray(m.rows) ? m.rows.map(Number) : [];
          try {
            const text = failedLinesText(await fs.promises.readFile(file, "utf8"), rows);
            await vscode.env.clipboard.writeText(text);
            this.reports.fire({ type: "copied", uri, text });
          } catch (e) {
            const message = `${String(m.name)}: ${e instanceof Error ? e.message : String(e)}`;
            post({ type: "error", message });
          }
        } else if (m.type === "open-row") {
          // T1796: a failed row number in the summary caption.
          const file = path.resolve(path.dirname(document.uri.fsPath), String(m.name));
          try {
            await showCsvRow(file, Number(m.row));
            this.reports.fire({ type: "row-shown", uri, file, row: Number(m.row) });
          } catch (e) {
            const message = `${String(m.name)}: ${e instanceof Error ? e.message : String(e)}`;
            post({ type: "error", message });
          }
        } else if (m.type === "open-model") {
          // T3143: the model of a row's point, in an unsaved editor.
          const row = Number(m.row);
          const asked = { csv: String(m.name), row };
          const got = (await this.ask(document, "volar/sweepRowModel", asked)) as RowModel | null;
          if (got === null || "error" in got) {
            post({ type: "error", message: got?.error ?? `no model for row ${row}` });
          } else {
            const file = vscode.Uri.file(got.path);
            const doc =
              got.text === null ? await vscode.workspace.openTextDocument(file) : await unsavedText(file, got.text);
            // Beside the results, for the next row's click.
            await vscode.window.showTextDocument(doc, { viewColumn: (panel.viewColumn ?? 1) + 1, preview: false });
            this.reports.fire({ type: "model-shown", uri, model: doc.uri.toString(), row });
          }
        } else if (m.type === "preview-points") {
          const points = await this.previewPoints(document);
          post({ type: "points", points });
        } else if (m.type === "summary") {
          // T1771: the summary of the CSV the sweep wrote.
          await sendSummary();
        } else if (m.type === "first") {
          // T2702: where an output of that CSV reaches a value.
          const { column, value, per, where } = m;
          const reply = await this.ask(document, "volar/sweepFirst", { column, value, per, where });
          // With the filter it was asked with, which may be another one by now.
          post({ type: "first", reply, of: m.of, asked: m.asked });
        } else if (m.type === "strongest") {
          stop?.dispose();
          stop = new vscode.CancellationTokenSource();
          const paths = (m.paths as unknown[]).map(String);
          const reply = await this.sensitivities(document, paths, m.doubled === true, stop);
          post({ type: "strongest", reply });
        } else if (m.type === "cancel-strongest") {
          stop?.cancel();
        } else if (m.type === "older") {
          this.reports.fire({ type: "older", uri, text: String(m.text) });
        } else if (m.type === "strongest-shown") {
          this.reports.fire({
            type: "strongest-shown",
            uri,
            caption: String(m.caption),
            mesh: String(m.mesh),
            old: String(m.old),
            columns: m.columns as [],
            dimensions: m.dimensions as [],
            failed: m.failed as [],
            listed: Number(m.listed),
          });
        } else if (m.type === "best") {
          // T2621: which of its rows have an output's least or greatest value.
          const { column, greatest, per, where } = m;
          const reply = await this.ask(document, "volar/sweepBest", { column, greatest, per, where });
          post({ type: "best", reply, of: m.of, asked: m.asked });
        } else if (m.type === "reached" || m.type === "best-rows") {
          this.reports.fire({
            type: m.type,
            uri,
            lines: (m.lines as unknown[]).map(String),
            again: m.again === true,
            asked: Number(m.asked),
          });
        } else if (m.type === "rerun-failed") {
          // T1788: complete the CSV in place, or a new sweep file (T1786).
          const pick = await vscode.window.showQuickPick(RERUN_CHOICES, { title: "Rerun failed points" });
          if (pick !== undefined) {
            const error = pick.id === "csv" ? await this.completeCsv(document) : await this.rerunFailed(document);
            if (typeof error === "string") {
              post({ type: "error", message: error });
            }
          }
        } else if (m.type === "summarised") {
          this.reports.fire({
            type: "summarised",
            uri,
            rows: Number(m.rows),
            caption: String(m.caption),
            beyond: Number(m.beyond),
            farRight: (m.farRight ?? [0, 0, []]) as [number, number, string[]],
          });
        } else if (m.type === "copy-text") {
          // T1750: the points preview as tab-separated text.
          await vscode.env.clipboard.writeText(String(m.text));
          this.reports.fire({ type: "copied", uri, text: String(m.text) });
        } else if (m.type === "save-plot") {
          const target = plotTarget;
          plotTarget = undefined;
          // Offered beside the CSV.
          const csv = String(m.csv);
          const name = plotFileName(path.basename(csv), String(m.column));
          const offered = vscode.Uri.joinPath(vscode.Uri.file(csv), "..", name);
          const plot = plotOf(m);
          const file = await writePlot(plot, target, offered, "Save the plot");
          if (file !== undefined) {
            this.reports.fire({ type: "plot-saved", uri, file: file.toString(), svg: plot.svg });
          }
        } else if (m.type === "save-differences") {
          const target = differencesTarget;
          differencesTarget = undefined;
          const csv = String(m.csv);
          const name = differencesFileName(path.basename(csv), path.basename(String(m.other)));
          const file =
            target ??
            (await vscode.window.showSaveDialog({
              defaultUri: vscode.Uri.joinPath(vscode.Uri.file(csv), "..", name),
              filters: { CSV: ["csv"] },
              title: "Save the differences",
            }));
          if (file !== undefined && (await saveFile(file, String(m.text)))) {
            this.reports.fire({ type: "differences-saved", uri, file: file.toString() });
          }
        } else if (m.type === "shown") {
          this.reports.fire({ type: "shown", uri, ...shownPlot(m) });
        } else if (m.type === "picture-copied") {
          this.reports.fire({ type: "picture-copied", uri, ...pictureCopied(m) });
        } else if (m.type === "notes") {
          this.reports.fire({ type: "notes", uri, notes: m.notes as PlotNote[] });
        } else if (m.type === "previewed") {
          this.reports.fire({
            type: "previewed",
            uri,
            rows: Number(m.rows),
            beyond: Number(m.beyond),
            farRight: (m.farRight ?? [0, 0, []]) as [number, number, string[]],
          });
        } else if (m.type === "results-shown") {
          this.reports.fire({
            type: "results-shown",
            uri,
            rows: Number(m.rows),
            lines: Number(m.lines),
            caption: String(m.caption),
            ...(typeof m.refused === "string" ? { refused: m.refused } : {}),
            ...(Array.isArray(m.changes) ? { changes: m.changes as LargestChange[] } : {}),
            ...(typeof m.filter === "string" ? { filter: m.filter } : {}),
          });
        } else if (m.type === "range-marked") {
          this.reports.fire({
            type: "range-marked",
            uri,
            column: m.column as string | null,
            low: m.low as number[],
            high: m.high as number[],
            dots: m.dots as number[],
          });
        } else if (m.type === "results") {
          await sendResults();
        } else if (m.type === "compare-results") {
          const other = await this.pickCompared(document);
          if (other !== undefined) {
            await compareWith(other);
          }
        } else if (m.type === "stop-comparing") {
          await compareWith(undefined);
        } else if (m.type === "run") {
          // T1617: the results show, and redraw when the run writes them.
          if (vscode.workspace.isTrusted) {
            void sendResults();
          }
          this.run(document);
        } else if (m.type === "drawn") {
          this.reports.fire({
            type: "drawn",
            uri,
            fields: Number(m.fields),
            reads: (m.reads ?? null) as string | null,
            version: Number(m.version),
          });
        } else if (m.type === "shownError") {
          this.reports.fire({ type: "shownError", uri, message: String(m.message) });
        }
      }),
    ];
    panel.onDidDispose(() => {
      closed = true;
      subs.forEach((s) => s.dispose());
    });
  }

  /**
   * Apply one form change to `document` through `volar/sweepEdit`;
   * the server's refusal message, if any.
   */
  async applyChange(document: vscode.TextDocument, change: SweepChange): Promise<string | undefined> {
    try {
      const edit = await this.client.sendRequest<unknown>("volar/sweepEdit", {
        textDocument: { uri: document.uri.toString() },
        change,
      });
      if (edit === null) {
        return "not a VOLAR sweep file";
      }
      const we = await this.client.protocol2CodeConverter.asWorkspaceEdit(
        edit as Parameters<typeof this.client.protocol2CodeConverter.asWorkspaceEdit>[0],
      );
      if (we !== undefined && we.size > 0) {
        await vscode.workspace.applyEdit(we);
      }
      return undefined;
    } catch (e) {
      return e instanceof Error ? e.message : String(e);
    }
  }

  /**
   * T1741: set the model, mass or run key of `document` to a file picked in
   * an open dialog, or (T1742) the output CSV key to a file chosen in a save
   * dialog; `picked` skips the dialog (null: as if it was cancelled). The
   * name is relative to the sweep file. The refusal message, if any;
   * cancelling changes nothing.
   */
  async pickFile(document: vscode.TextDocument, key: string, picked?: vscode.Uri | null): Promise<string | undefined> {
    const kind = Object.prototype.hasOwnProperty.call(PICKED_FILES, key) ? PICKED_FILES[key] : undefined;
    if (kind === undefined) {
      return `no file to pick for ${key}`;
    }
    if (picked === null) {
      return undefined;
    }
    let file = picked;
    if (file === undefined) {
      const folder = vscode.Uri.joinPath(document.uri, "..");
      const filters = { [kind.label]: [kind.extension] };
      if (kind.save) {
        file = await vscode.window.showSaveDialog({
          defaultUri: vscode.Uri.joinPath(folder, `sweep.${kind.extension}`),
          filters,
          saveLabel: `Use as ${key} file`,
        });
      } else {
        const chosen = await vscode.window.showOpenDialog({
          canSelectMany: false,
          defaultUri: folder,
          filters,
          openLabel: `Use as ${key} file`,
        });
        file = chosen?.[0];
      }
      if (file === undefined) {
        return undefined;
      }
    }
    const name = relativeName(document.uri.fsPath, file.fsPath);
    if (name === undefined) {
      return `${file.fsPath} has no name relative to the sweep file's folder (another drive?)`;
    }
    return this.applyChange(document, { op: "set", table: kind.table, key, value: name });
  }

  /**
   * T1744: open the file a model, mass or run field names (relative to the
   * sweep file's folder, or absolute) in a text editor beside the form;
   * the message when it does not read (nothing opens then).
   */
  async openFile(document: vscode.TextDocument, name: string): Promise<string | undefined> {
    if (name.trim() === "") {
      return "no file named";
    }
    const file = path.resolve(path.dirname(document.uri.fsPath), name);
    try {
      if (!(await fs.promises.stat(file)).isFile()) {
        return `${name}: not a file`;
      }
      const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(file));
      await vscode.window.showTextDocument(doc, { viewColumn: vscode.ViewColumn.Beside, preview: true });
      return undefined;
    } catch (e) {
      return `${name}: ${e instanceof Error ? e.message : String(e)}`;
    }
  }

  /** T1748: the `volar/sweepPoints` answer for `document` (null on failure). */
  async previewPoints(document: vscode.TextDocument): Promise<unknown> {
    try {
      return await this.client.sendRequest<unknown>("volar/sweepPoints", {
        textDocument: { uri: document.uri.toString() },
      });
    } catch {
      return null;
    }
  }

  /**
   * T1772: press "Show summary" in the open sweep editor of `document`
   * (false when none is open); the table then follows the CSV file.
   */
  async showSummary(document: vscode.TextDocument): Promise<boolean> {
    const send = this.summarisers.get(document.uri.toString());
    if (send === undefined) {
      return false;
    }
    await send();
    return true;
  }

  /**
   * T2643, T3378: how the outputs of `document`'s base run case change with
   * the model's `paths`, as the text stands in the editor, with `doubled` also
   * at twice the vortex counts (T3408); the server runs the program, which
   * `stop` or the notification ends.
   */
  private async sensitivities(
    document: vscode.TextDocument,
    paths: readonly string[],
    doubled: boolean,
    stop: vscode.CancellationTokenSource,
  ): Promise<{ readonly json: unknown } | { readonly error: string }> {
    if (!vscode.workspace.isTrusted) {
      return { error: "Trust the folder to run volar." };
    }
    const options = {
      location: vscode.ProgressLocation.Notification,
      title: SENSITIVITIES_TITLE,
      cancellable: true,
    };
    return vscode.window.withProgress(options, async (_progress, cancel) => {
      cancel.onCancellationRequested(() => stop.cancel());
      try {
        const params = { textDocument: { uri: document.uri.toString() }, paths, doubled };
        const a = await this.client.sendRequest<{ sensitivities?: unknown; error?: unknown } | null>(
          "volar/sweepSensitivities",
          params,
          stop.token,
        );
        return sensitivitiesAnswer(a);
      } catch (e) {
        if (stop.token.isCancellationRequested) {
          return { error: "Cancelled." };
        }
        return { error: e instanceof Error ? e.message : String(e) };
      }
    });
  }

  /**
   * T2643, T3378, for the tests: in `document`'s sweep editor, press
   * "Sensitivities", pick `column` and, with `paths`, type them, tick
   * "also at twice the mesh" if `doubled`, and press "Find"; or press the button of a class under it; or "Sweep this" of `row`
   * (from 0).
   */
  pressStrongest(
    document: vscode.TextDocument,
    press:
      | { readonly column: string; readonly paths?: string; readonly doubled?: boolean }
      | { readonly press: "all-strongest" | "cancel-strongest" | "copy-strongest" | "markdown-strongest" }
      | { readonly row: number },
  ): void {
    const type = "row" in press ? "press-sweep-this" : "press-strongest";
    this.resultShowers.get(document.uri.toString())?.post({ type, ...press });
  }

  /** T2702: fill in and press "Find" under the summary of `document`'s sweep editor (for the tests). */
  findReach(document: vscode.TextDocument, column: string, value: string, per?: string): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "ask-first", column, value, per });
  }

  /** T3857: show `reply` (`sweepSummary`'s) as the summary of a CSV written anew (for the tests). */
  postSummary(document: vscode.TextDocument, reply: unknown): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "summary", reply });
  }

  /** T2621: the same for the line after it, "Where is `column` least" (`end` "least" or "greatest"; for the tests). */
  findBest(document: vscode.TextDocument, column: string, end: string, per: string): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "ask-best", column, end, per });
  }

  /**
   * T2928: press "Preview points" in the open sweep editor of `document`
   * (false when none is open).
   */
  async showPoints(document: vscode.TextDocument): Promise<boolean> {
    const editor = this.resultShowers.get(document.uri.toString());
    if (editor === undefined) {
      return false;
    }
    editor.post({ type: "points", points: await this.previewPoints(document) });
    return true;
  }

  /**
   * T1786: write a sweep file beside `document` that runs only the failed
   * points of its written CSV (`rerunSweepText`), named STEM-failed.sweep.toml
   * (or -2, -3, ... when taken), and open it in the sweep editor. The new
   * file's URI, or why there is none.
   */
  async rerunFailed(document: vscode.TextDocument): Promise<vscode.Uri | string> {
    const failed = await this.failedOf(document);
    if (typeof failed === "string") {
      return failed;
    }
    const { sweep, points, dir } = failed;
    const base = path.basename(document.uri.fsPath);
    const stem = base.replace(/(\.sweep)?\.toml$/i, "");
    const name = freeSweepName(`${stem}-failed`, (n) => fs.existsSync(path.join(dir, n)));
    const target = vscode.Uri.file(path.join(dir, name));
    try {
      await writeNewFile(target.fsPath, rerunSweepText(sweep, points, base));
    } catch (e) {
      return `can't write ${name}: ${reason(e)}`;
    }
    await vscode.commands.executeCommand("vscode.openWith", target, SWEEP_EDITOR_VIEW_TYPE);
    return target;
  }

  /**
   * T1800: put the `[[parameter]]` tables of the failed points of
   * `document`'s CSV on the clipboard (as Rerun failed writes them); the
   * text, or why not.
   */
  async copyFailedParameters(document: vscode.TextDocument): Promise<{ text: string } | string> {
    const failed = await this.failedOf(document);
    if (typeof failed === "string") {
      return failed;
    }
    const text = parameterBlocks(failed.sweep, failed.points);
    await vscode.env.clipboard.writeText(text);
    return { text };
  }

  /** T1786/T1800: the parsed sweep of `document`, its CSV's failed points and its folder; or why not. */
  private async failedOf(
    document: vscode.TextDocument,
  ): Promise<{ sweep: SweepForm; points: number[][]; dir: string } | string> {
    const answer = await this.client.sendRequest<{ error: unknown; sweep: SweepForm | null } | null>("volar/sweep", {
      textDocument: { uri: document.uri.toString() },
    });
    if (answer === null || answer.error !== null || answer.sweep === null) {
      return "the sweep file does not parse";
    }
    const sweep = answer.sweep;
    if (sweep.csv === null) {
      return NO_CSV;
    }
    const dir = path.dirname(document.uri.fsPath);
    let text: string;
    try {
      text = fs.readFileSync(path.resolve(dir, sweep.csv), "utf8");
    } catch {
      return `${sweep.csv} is not written yet: run the sweep`;
    }
    const points = failedPoints(text, sweep.parameters.length);
    if (typeof points === "string") {
      return `${sweep.csv}: ${points}`;
    }
    if (points.length === 0) {
      return `no point of ${sweep.csv} failed`;
    }
    return { sweep, points, dir };
  }

  /**
   * T1788: solve the failed points of `document`'s CSV again into the CSV
   * (`volar/sweepRerun`); the refusal or the program's message, if any. The
   * summary table follows the rewritten file by itself (T1772).
   */
  async completeCsv(document: vscode.TextDocument): Promise<string | undefined> {
    try {
      const a = await this.client.sendRequest<{
        ok: boolean;
        error: string | null;
        before?: number | null;
        after?: number | null;
        stillFailed?: number[] | null;
        csv?: string | null;
      } | null>("volar/sweepRerun", {
        textDocument: { uri: document.uri.toString() },
      });
      if (a === null) {
        return "not a VOLAR sweep file";
      }
      if (!a.ok) {
        return a.error ?? "the rerun failed";
      }
      // T1791: how the rerun went.
      const notice = rerunNotice(a);
      if (notice !== undefined) {
        // T1795: rows still failing: offer to show the first one in the CSV.
        const first = a.stillFailed?.[0];
        const csv = a.csv;
        if (typeof first === "number" && typeof csv === "string") {
          void vscode.window.showInformationMessage(notice, SHOW_ROWS).then((pick) => {
            if (pick === SHOW_ROWS) {
              void showCsvRow(csv, first);
            }
          });
        } else {
          void vscode.window.showInformationMessage(notice);
        }
      }
      return undefined;
    } catch (e) {
      return e instanceof Error ? e.message : String(e);
    }
  }

  /** T1771: the `volar/sweepSummary` answer for `document` (null on failure). */
  sweepSummary(document: vscode.TextDocument): Promise<unknown> {
    return this.ask(document, "volar/sweepSummary");
  }

  /** The server's answer to `method` for `document`, with `more` asked (null on failure). */
  private async ask(document: vscode.TextDocument, method: string, more: object = {}): Promise<unknown> {
    try {
      return await this.client.sendRequest<unknown>(method, {
        textDocument: { uri: document.uri.toString() },
        ...more,
      });
    } catch {
      return null;
    }
  }

  /**
   * T1617: the CSV `document`'s csv key names as `{csv, text, error}`: its
   * full path and its text, or why there is none to show.
   */
  async sweepResults(document: vscode.TextDocument): Promise<SweepResults> {
    const answer = await this.client
      .sendRequest<{ sweep: SweepForm | null } | null>("volar/sweep", {
        textDocument: { uri: document.uri.toString() },
      })
      .catch(() => null);
    const name = answer?.sweep?.csv;
    if (answer === null || answer.sweep === null) {
      return { csv: null, text: null, error: "the sweep file does not parse" };
    }
    if (typeof name !== "string" || name === "") {
      return { csv: null, text: null, error: NO_CSV };
    }
    return readCsv(path.resolve(path.dirname(document.uri.fsPath), name), name);
  }

  /** T3518: ask for the CSV to compare the results of `document` with (undefined: none picked). */
  private async pickCompared(document: vscode.TextDocument): Promise<string | undefined> {
    const chosen = await vscode.window.showOpenDialog({
      canSelectMany: false,
      defaultUri: vscode.Uri.joinPath(document.uri, ".."),
      filters: { "Results of a sweep": ["csv"] },
      openLabel: "Compare",
    });
    return chosen?.[0]?.fsPath;
  }

  /** T3542, for tests: press "Save CSV" of the compared results in the open sweep editor of `document`, saving at `target` without asking. */
  saveDifferences(document: vscode.TextDocument, target: vscode.Uri): void {
    this.resultShowers.get(document.uri.toString())?.saveDifferences(target);
  }

  /** T3077, for tests: type `text` into the filter over the results in the open sweep editor of `document`. */
  filterResults(document: vscode.TextDocument, text: string): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "filter-results", text });
  }

  /** T3536, for tests: press the box "both sweeps' lines" of the compared results in the open sweep editor of `document`. */
  bothLines(document: vscode.TextDocument): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "press-both-lines" });
  }

  /** T3518, for tests: compare the results in the open sweep editor of `document` with the CSV `other`, or press "Stop comparing". */
  async compareResults(document: vscode.TextDocument, other: vscode.Uri | null): Promise<void> {
    const show = this.resultShowers.get(document.uri.toString());
    if (other === null) {
      show?.post({ type: "press-stop-comparing" });
    } else {
      await show?.compare(other.fsPath);
    }
  }

  /**
   * T1617: press "Show results" in the open sweep editor of `document`
   * (false when none is open); the plot and table then follow the CSV file.
   */
  async showResults(document: vscode.TextDocument): Promise<boolean> {
    const show = this.resultShowers.get(document.uri.toString());
    if (show === undefined) {
      return false;
    }
    await show.send();
    return true;
  }

  /** T2744, for tests: press the MD button of one of the tables in the open sweep editor of `document`. */
  copyMarkdown(document: vscode.TextDocument, table: "preview" | "summary" | "results"): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "press-markdown", table });
  }

  /** T2987, for tests: click cell `column` (from 0) of the results' range row in the open sweep editor of `document`, first sorting by column `sort`. */
  clickRange(document: vscode.TextDocument, column: number, sort?: number): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "press-range", column, sort });
  }

  /** T3960, for the tests: types `text` in the field `id` of the form of `document`. */
  typeField(document: vscode.TextDocument, id: string, text: string): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "type-field", id, text });
  }

  /** T2771, T3091, for tests: press the first button beside a field's words, such as "Fill Lag pairs", in the open sweep editor of `document`. */
  pressFill(document: vscode.TextDocument): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "press-fill" });
  }

  /** T2884, for tests: press "Copy picture" in the open sweep editor of `document`. */
  copyPicture(document: vscode.TextDocument): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "press-copy-picture" });
  }

  /** T3563, for tests: asks the open sweep editor of `document` for a picture of its plot (a report "shown" follows). */
  askShown(document: vscode.TextDocument): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "shown" });
  }

  /** T2832, for tests: press "Save plot" in the open sweep editor of `document`, saving at `target` without asking. */
  savePlot(document: vscode.TextDocument, target: vscode.Uri): boolean {
    const show = this.resultShowers.get(document.uri.toString());
    show?.savePlot(target);
    return show !== undefined;
  }

  /** T2888, for tests: work on the notes of the plot in the open sweep editor of `document`; a report "notes" follows a change. */
  note(document: vscode.TextDocument, act: NoteAct): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "note", ...act });
  }

  /** T3143, for tests: click what the selector `at` finds in the open sweep editor of `document`, with Ctrl or without. */
  pressRow(document: vscode.TextDocument, at: string, ctrl: boolean): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "press-row", at, ctrl });
  }

  /** T2888, for tests: pick the output `column` to plot in the open sweep editor of `document`. */
  plotColumn(document: vscode.TextDocument, column: string): void {
    this.resultShowers.get(document.uri.toString())?.post({ type: "pick-column", column });
  }

  /** T1617: a run of the sweep file `uri` has ended: an open editor that shows results reads them again. */
  sweepRan(uri: vscode.Uri): void {
    const show = this.resultShowers.get(uri.toString());
    if (show?.shown === true) {
      void show.send();
    }
  }

  private run(document: vscode.TextDocument): void {
    // T135: the same as VOLAR: Run Sweep.
    void vscode.commands.executeCommand(COMMANDS.runSweep, document.uri);
  }

  private html(webview: vscode.Webview): string {
    const nonce = crypto.randomBytes(16).toString("base64");
    const script = "sweep.js";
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
<title>VOLAR Sweep Editor</title>
<style>
  /* T3588: the scroll bar keeps its place while there is none: a plot as wide as the page would else come out in one of two sizes. */
  html { scrollbar-gutter: stable; }
  body { color: var(--vscode-foreground); background: var(--vscode-editor-background); font-family: var(--vscode-font-family); font-size: var(--vscode-font-size); padding: 8px 16px; }
  h2 { font-size: 1.1em; font-weight: 600; margin: 16px 0 6px; border-bottom: 1px solid var(--vscode-panel-border); padding-bottom: 4px; }
  .row { display: grid; grid-template-columns: 10em 1fr; gap: 8px; align-items: center; margin: 3px 0; max-width: 40em; }
  .pick { display: flex; gap: 4px; }
  .pick input { flex: 1; }
  .pick button { margin: 0; padding: 2px 8px; }
  .row .hint { grid-column: 2; color: var(--vscode-descriptionForeground); font-size: 0.9em; }
  .row .info { grid-column: 2; white-space: pre-line; color: var(--vscode-descriptionForeground); font-size: 0.9em; }
  section > .hint { color: var(--vscode-descriptionForeground); font-size: 0.9em; }
  .row .note { grid-column: 2; color: var(--vscode-errorForeground); font-size: 0.9em; }
  .group { border-left: 2px solid var(--vscode-textLink-foreground); padding-left: 8px; margin: 8px 0; }
  .tools { float: right; }
  input, select { color: var(--vscode-input-foreground); background: var(--vscode-input-background); border: 1px solid var(--vscode-input-border, transparent); padding: 3px 4px; font-family: inherit; }
  button { color: var(--vscode-button-secondaryForeground); background: var(--vscode-button-secondaryBackground); border: 1px solid var(--vscode-button-border, transparent); padding: 3px 9px; margin: 4px 4px 4px 0; cursor: pointer; }
  button.primary { color: var(--vscode-button-foreground); background: var(--vscode-button-background); }
  button:disabled { opacity: 0.5; cursor: default; }
  #banner { color: var(--vscode-errorForeground); background: var(--vscode-inputValidation-errorBackground); border: 1px solid var(--vscode-inputValidation-errorBorder); padding: 6px 8px; margin-bottom: 8px; }
  .actions { margin-top: 16px; }
  #title { color: var(--vscode-descriptionForeground); margin: 4px 0 8px; }
  table.preview { border-collapse: collapse; margin-top: 4px; }
  /* T2929: the first column stays, with a line where the others pass under it (a collapsed border would scroll away, and half of the left one is outside the cell). */
  .sideways :is(th, td):first-child { position: sticky; left: -1px; z-index: 1; background: linear-gradient(to left, var(--vscode-descriptionForeground) 1px, transparent 1px), var(--vscode-editor-background); }
  table.results td { white-space: nowrap; }
  table.strongest td { white-space: nowrap; }
  /* T3408: a number that twice the vortex counts change. */
  .strongest-old, .older { color: var(--vscode-editorWarning-foreground); }
  table.strongest td.apart { color: var(--vscode-editorWarning-foreground); }
  table.results td:last-child, table.results th:last-child { text-align: left; }
  table.results tfoot td { border-top-width: 2px; color: var(--vscode-descriptionForeground); }
  button.sort.range { font-weight: inherit; }
  .results-filter { width: min(24em, 60%); }
  .filter-says { color: var(--vscode-descriptionForeground); }
  /* T2987: the rows of a column's lowest and highest number, as in the results panel. */
  tr.picked td { background-color: var(--vscode-list-inactiveSelectionBackground); }
  td.lowest::before { content: "\\25BC"; }
  td.highest::before { content: "\\25B2"; }
  td:is(.lowest, .highest)::before { margin-right: 0.4em; font-size: 0.75em; }
  .plot circle.picked { stroke: var(--vscode-foreground); stroke-width: 2; }
  button.sort { background: none; border: none; color: inherit; font-weight: 600; margin: 0; padding: 0; }
  a { color: var(--vscode-textLink-foreground); }
  .plot { max-width: 100%; height: auto; font-size: 11px; fill: var(--vscode-foreground); }
  .plot .frame { fill: none; stroke: var(--vscode-panel-border); }
  .plot .grid { stroke: var(--vscode-panel-border); stroke-opacity: 0.5; }
  .plot path { fill: none; stroke-width: 1.5; }
${NOTE_STYLE}
${SIDEWAYS_STYLE}
  .plot circle { cursor: pointer; }
  .plot .reach { stroke: var(--vscode-foreground); stroke-dasharray: 5 4; }
  .plot .reached { stroke: var(--vscode-foreground); stroke-width: 1.5; }
  .plot g circle.best { fill: none; }
  .plot g circle.between { stroke-dasharray: 3 2; }
${LINE_COLOURS.map((c, k) => `  .plot .line-${k} path { stroke: ${c}; } .plot .line-${k} circle { fill: ${c}; } .plot-legend .line-${k}::before { color: ${c}; }`).join("\n")}
${LINE_COLOURS.map((c, k) => `  .plot g.theirs.line-${k} path { stroke: ${c}; } .plot g.theirs.line-${k} circle { fill: var(--vscode-editor-background); stroke: ${c}; }`).join("\n")}
  .reaches, .bests { margin-top: 8px; }
  .reach-value { width: 8em; }
  .reached p, .best-rows p { margin: 4px 0; white-space: pre-line; }
  .plot-legend { list-style: none; display: flex; flex-wrap: wrap; gap: 2px 16px; margin: 4px 0; padding: 0; }
  .plot .theirs path { fill: none; stroke-width: 1.5; stroke: currentColor; }
  .plot g.theirs circle { fill: var(--vscode-editor-background); stroke: currentColor; cursor: default; }
  .plot-legend li:not(.theirs)::before { content: "●"; margin-right: 4px; }
  .plot-note { color: var(--vscode-descriptionForeground); }
  .not-compared { color: var(--vscode-errorForeground); }
  table.preview th, table.preview td { border: 1px solid var(--vscode-panel-border); padding: 2px 8px; text-align: right; font-variant-numeric: tabular-nums; }
  .points { margin-left: 8px; color: var(--vscode-descriptionForeground); }
</style>
</head>
<body>
<div id="banner" hidden></div>
<div id="form">Loading…</div>
${pageScripts(nonce, modules, script)}
</body>
</html>`;
  }

  dispose(): void {
    this.reports.dispose();
  }
}

/** T1795: the rerun notice's button that shows the first still-failing row. */
export const SHOW_ROWS = "Show rows";

/** T1795: open the CSV at `csv` with row `row` (from 1) selected. */
export async function showCsvRow(csv: string, row: number): Promise<void> {
  const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(csv));
  const at = csvRowRange(doc.getText(), row);
  const selection = at === undefined ? undefined : new vscode.Range(at.line, 0, at.line, at.end);
  await vscode.window.showTextDocument(doc, { selection, preview: false });
}
