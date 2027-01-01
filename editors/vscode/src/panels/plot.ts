// The plot panels' shared part (T2842's Trefftz plane, T2845's root locus):
// one webview beside the editor whose page (a script of media/) draws the
// messages it gets, reports each drawing, and asks to save its picture.

import * as crypto from "crypto";
import * as vscode from "vscode";
import { NOTE_STYLE, SIDEWAYS_STYLE } from "./note-style";
import { keptTab, scriptMissing, takeBack } from "./kept-tab";
import { newNames, renamedPath } from "./rename-order";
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
import { Latest } from "./latest";

/** What a plot panel's page is made of. */
export interface PlotPage {
  readonly viewType: string;
  readonly title: string;
  /** The module of media/ the page runs. */
  readonly script: string;
  /** The page's elements above the plot (after the heading). */
  readonly body: string;
  /** Styles of its own, after {@link STYLE}. */
  readonly style?: string;
}

/** T2910: the box dragged over a plot (media/plot-zoom.js). */
const ZOOM_STYLE = `  svg .zoom-box { fill: var(--vscode-editor-selectionBackground); fill-opacity: 0.4; stroke: var(--vscode-focusBorder); }
  .zooming { cursor: crosshair; }`;

const STYLE = `
  /* T3588: the scroll bar keeps its place while there is none: a plot as wide as the page would else come out in one of two sizes. */
  html { scrollbar-gutter: stable; }
  body { margin: 0; padding: 8px 12px; color: var(--vscode-foreground); background: var(--vscode-editor-background); font-family: var(--vscode-font-family); font-size: 13px; }
  h1 { font-size: 14px; font-weight: 600; margin: 0 0 6px; }
  [hidden] { display: none !important; }
  #note { margin: 0 0 6px; color: var(--vscode-descriptionForeground); }
  #toolbar { display: flex; flex-wrap: wrap; gap: 4px 16px; margin-bottom: 6px; }
  #toolbar div { display: flex; flex-wrap: wrap; gap: 4px; }
  button { color: var(--vscode-foreground); background: transparent; border: 1px solid var(--vscode-button-border, var(--vscode-panel-border)); padding: 2px 8px; cursor: pointer; font-family: inherit; font-size: 12px; }
  button[aria-pressed="false"] { opacity: 0.65; }
  button[aria-pressed="true"] { color: var(--vscode-button-secondaryForeground); background: var(--vscode-button-secondaryBackground); }
  button:focus-visible { outline: 1px solid var(--vscode-focusBorder); }
  input { width: 7em; color: var(--vscode-input-foreground); background: var(--vscode-input-background); border: 1px solid var(--vscode-input-border, transparent); font-family: inherit; font-size: 12px; padding: 1px 4px; }
  input.bad { border-color: var(--vscode-inputValidation-errorBorder); }
  label { font-size: 12px; }
  table { border-collapse: collapse; font-size: 12px; font-variant-numeric: tabular-nums; }
  th { font-weight: normal; text-align: left; padding: 0 8px 0 0; color: var(--vscode-descriptionForeground); }
  td { text-align: right; padding: 0 28px 0 0; }
  #plot svg { display: block; }
  /* T2899: a narrow panel's plot comes right after what chooses it; the limits, a damper's settings (T3670), the options and the tables follow it. */
  @media (max-width: 480px) {
    body { display: flex; flex-direction: column; }
    #toolbar { display: contents; }
    #views, #curves, #sweep { margin-bottom: 6px; }
    #limits, #damper, #loop, #options { order: 1; margin-top: 6px; }
    #tables, #table { order: 2; margin: 8px 0 0; }
  }
${NOTE_STYLE}
${SIDEWAYS_STYLE}
${ZOOM_STYLE}
  svg text { fill: currentColor; font-size: 11px; font-family: var(--vscode-font-family); }
  svg .name { font-size: 12px; }
  .grid { stroke: currentColor; stroke-opacity: 0.14; fill: none; }
  .axis { stroke: currentColor; stroke-opacity: 0.6; fill: none; }
  .chosen { fill: none; stroke: var(--vscode-focusBorder); stroke-width: 2; }
  .chosen, .mark { pointer-events: none; }
  .mark { fill: var(--vscode-foreground); stroke: var(--vscode-editor-background); stroke-width: 2; }
  #tip { position: fixed; pointer-events: none; padding: 4px 8px; font-size: 12px; white-space: nowrap; color: var(--vscode-editorHoverWidget-foreground, var(--vscode-foreground)); background: var(--vscode-editorHoverWidget-background, var(--vscode-editor-background)); border: 1px solid var(--vscode-editorHoverWidget-border, var(--vscode-panel-border)); }
  #tip div:first-child { font-weight: 600; }`;

/** T2899: where the plot is in its page: the page's size, the plot's top edge and the ids of the parts under it. */
export interface PlotPlace {
  readonly width: number;
  /** The width of what is in it, wider than the page where that has to scroll. */
  readonly content: number;
  readonly height: number;
  readonly top: number;
  /** T3670: the plot's height. */
  readonly tall: number;
  readonly under: readonly string[];
  /** T3699: the sides ("left", "right", "left right" or "") where the page's wide tables have hidden columns, by their boxes' ids. */
  readonly more: Readonly<Record<string, string>>;
  /** T2955: how far the first column of each of these boxes is from its left edge with the box at its far right. */
  readonly first: Readonly<Record<string, number>>;
}

/** T2887: a note typed on a plot, its place as fractions of the plot's width and height. */
export interface PlotNote {
  readonly x: number;
  readonly y: number;
  readonly text: string;
  /** T2914: the values it was put at, on a plot with axes (of a log axis the exponent of ten); T3356: and the part of plots under each other. */
  readonly at?: { readonly x: number; readonly y: number; readonly part?: string };
}

/** T2887, for tests: what the mouse and the keys do to the notes (media/plot-notes.js `act`). */
export type NoteAct =
  | { readonly action: "put"; readonly x: number; readonly y: number; readonly text: string }
  | { readonly action: "move"; readonly note: number; readonly x: number; readonly y: number }
  | { readonly action: "change"; readonly note: number; readonly text: string }
  | { readonly action: "click"; readonly note: number }
  | { readonly action: "key"; readonly key: string };

type Message = { type?: string } & Record<string, unknown>;

/** The file beside `uri` with its name, for whose extension `end` stands. */
export const beside = (uri: string, end: string) =>
  vscode.Uri.joinPath(vscode.Uri.parse(uri), "..", `${fileName(uri).replace(/\.[^.]*$/, "")}${end}`);

/** Whether there is a file `uri`. */
const exists = async (uri: vscode.Uri): Promise<boolean> => {
  try {
    await vscode.workspace.fs.stat(uri);
    return true;
  } catch {
    return false;
  }
};

/** What a panel is working out: the model it is of, and how to begin again (T3503: with the model's new name). */
interface Pending {
  readonly uri: vscode.Uri;
  readonly again: (uri: vscode.Uri) => Promise<unknown>;
}

export abstract class PlotPanel implements vscode.Disposable {
  /** T3388: the requests of which only the newest counts. */
  protected readonly latest = new Latest(() => new vscode.CancellationTokenSource());
  /** T3388: what is being worked out for the plot, which a save during it works out again. */
  private pending: Pending | undefined;
  private panel: vscode.WebviewPanel | undefined;
  private ready = false;
  private queue: unknown[] = [];
  private readonly hovered = new vscode.EventEmitter<readonly string[] | null>();
  /** For tests: the hover box's lines after a hover message (null: nothing there). */
  readonly onDidHover = this.hovered.event;
  private readonly saved = new vscode.EventEmitter<vscode.Uri>();
  /** Fires with the file Save plot wrote. */
  readonly onDidSave = this.saved.event;
  private readonly copied = new vscode.EventEmitter<CopiedPicture>();
  /** T2884: fires after Copy picture. */
  readonly onDidCopyPicture = this.copied.event;
  private readonly noted = new vscode.EventEmitter<readonly PlotNote[]>();
  /** T2887: fires with the plot's notes when they change. */
  readonly onDidChangeNotes = this.noted.event;
  private readonly acted = new vscode.EventEmitter<boolean>();
  /** For tests: whether the page has the keys, after what `note` or `zoom` did. */
  readonly onDidAct = this.acted.event;
  private readonly pictured = new vscode.EventEmitter<ShownPlot>();
  /** T2870, for tests: the plot as its page draws it, after {@link askShown}. */
  readonly onDidPicture = this.pictured.event;
  /** For tests: where the next Save plot writes, without asking. */
  private target: vscode.Uri | undefined;
  /** T3503: a model that is renamed keeps its plot. */
  private readonly renames = vscode.workspace.onDidRenameFiles(({ files }) => {
    this.rename(files.map(({ oldUri, newUri }) => ({ from: oldUri.toString(), to: newUri.toString() })));
    this.move([]);
  });
  /** T3971: what is being renamed, from before its files move until VS Code tells that they have. */
  private moving: readonly string[] = [];
  private readonly moves = vscode.workspace.onWillRenameFiles(({ files }) =>
    // The one before it, had it gone wrong, tells nothing more.
    this.move(files.map(({ oldUri }) => oldUri.toString())),
  );
  /** T3971: the plots that wait for the end of a rename. */
  private waiting: (() => void)[] = [];

  constructor(
    private readonly extensionUri: vscode.Uri,
    private readonly page: PlotPage,
  ) {}

  /** Whether the panel is open. */
  get visible(): boolean {
    return this.panel !== undefined;
  }

  /** T3180: the editor column the plot is in, while it is open. */
  get column(): vscode.ViewColumn | undefined {
    return this.panel?.viewColumn;
  }

  /** Takes back the panel VS Code restores after a reload; the page keeps its last plot. */
  restore(panel: vscode.WebviewPanel): void {
    panel.webview.options = { enableScripts: true, localResourceRoots: [] };
    this.attach(panel);
  }

  /** For tests: press a toolbar button by its group and key ("views/z", "options/svg"). */
  press(button: string): void {
    this.post({ type: "press", button });
  }

  /** For tests: press Save plot, with `target` for the file ({@link onDidSave} follows). */
  savePlot(target: vscode.Uri): void {
    this.target = target;
    this.press("options/svg");
  }

  /** T2870, for tests: asks the page for a picture of what it shows ({@link onDidPicture} follows). */
  askShown(): void {
    this.post({ type: "shown" });
  }

  /** T2887, for tests: work on the plot's notes with the mouse and the keys. */
  note(act: NoteAct): void {
    this.post({ type: "note", ...act });
  }

  /** T2910, for tests: drag a box between two places of the plot ([across, down], 0 to 1), with `escape` given up; without them, double-click it. T3356: `part`: which of plots under each other. */
  zoom(from?: readonly [number, number], to?: readonly [number, number], escape = false, part?: string): void {
    this.post({ type: "zoom", from, to, escape, part });
  }

  dispose(): void {
    this.renames.dispose();
    this.moves.dispose();
    this.latest.end();
    this.move([]);
    this.panel?.dispose();
    this.noted.dispose();
    this.copied.dispose();
    this.hovered.dispose();
    this.saved.dispose();
    this.pictured.dispose();
  }

  /** T3388: what `work` gives for `at`, with `progress` shown, ending the one before it; undefined once a later one has ended this one. */
  protected async newest<T>(
    at: Pending,
    progress: vscode.ProgressOptions,
    work: (token: vscode.CancellationToken) => Promise<T>,
  ): Promise<T | undefined> {
    this.pending = at;
    try {
      return await this.latest.ask("plot", async (token) => {
        const answer = await vscode.window.withProgress(progress, () => work(token));
        await this.renameOf(at.uri);
        return answer;
      });
    } finally {
      if (this.pending === at) {
        this.pending = undefined;
      }
    }
  }

  /** T3971: what is renamed from now on; who waited for the rename before goes on. */
  private move(moving: readonly string[]): void {
    this.moving = moving;
    this.waiting.splice(0).forEach((go) => go());
  }

  /**
   * T3971: the end of a rename that has taken the file away already, which VS
   * Code tells of a moment later: an answer about the old name (that it can't
   * be read) is then none, as {@link rename} begins again with the new one.
   */
  private async renameOf(uri: vscode.Uri): Promise<void> {
    const moving = () => this.moving.some((from) => renamedPath(uri.toString(), from, "") !== undefined);
    if (moving() && !(await exists(uri)) && moving()) {
      await new Promise<void>((go) => this.waiting.push(go));
    }
  }

  /** T3503: `files` or folders got other names: what the panel and its page know of them goes by those. */
  private rename(files: readonly { readonly from: string; readonly to: string }[]): void {
    const now = newNames(files);
    const shown = this.renamed(now);
    this.post({ type: "renamed", files }, shown === undefined ? undefined : fileName(shown));
    // What is being worked out was asked of the old name.
    const { pending } = this;
    const uri = pending && now(pending.uri.toString());
    if (pending !== undefined && uri !== undefined && uri !== pending.uri.toString()) {
      this.pending = { ...pending, uri: vscode.Uri.parse(uri) };
      void this.resolve();
    }
  }

  /** T3503: takes the files' names as `now` gives them; the file on show, if any. */
  protected abstract renamed(now: (uri: string) => string): string | undefined;

  /** T3337: works out again what is being worked out, or else what is on show, where the panel is; nothing without either. */
  async resolve(): Promise<void> {
    if (this.pending !== undefined) {
      await this.pending.again(this.pending.uri);
    } else if (this.visible) {
      await this.redo();
    }
  }

  /** Works out what is on show again, on a panel that asks the server for it. */
  protected async redo(): Promise<unknown> {
    return Promise.resolve();
  }

  /** A message of the page's own: its drawings and picks. */
  protected abstract receive(m: Message): void;

  /** The file Save plot offers for the plot shown (`view` names it), or undefined without one. */
  protected abstract svgFile(view: string): vscode.Uri | undefined;

  /** Opens the panel beside the editor, or brings it forward (T2911: also the one a restart left behind another tab). */
  protected async open(): Promise<void> {
    const kept = this.panel === undefined ? keptTab(this.page.viewType) : undefined;
    if (kept !== undefined) {
      await takeBack(kept, () => this.panel !== undefined);
    }
    if (this.panel === undefined) {
      this.attach(
        vscode.window.createWebviewPanel(
          this.page.viewType,
          this.page.title,
          { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
          { enableScripts: true, retainContextWhenHidden: true, localResourceRoots: [] },
        ),
      );
    } else {
      this.panel.reveal(undefined, true);
    }
  }

  /** Sends the page `message`, once it runs; `file` goes in the panel's title. */
  protected post(message: unknown, file?: string): void {
    if (this.panel === undefined) {
      return;
    }
    if (file !== undefined) {
      this.panel.title = `${this.page.title}: ${file}`;
    }
    if (this.ready) {
      void this.panel.webview.postMessage(message);
    } else {
      this.queue.push(message);
    }
  }

  private attach(panel: vscode.WebviewPanel): void {
    this.panel = panel;
    this.ready = false;
    loadPage(panel, () => this.html(panel.webview), scriptMissing);
    panel.webview.onDidReceiveMessage((m: Message) => {
      if (m.type === "ready") {
        this.ready = true;
        const queued = this.queue;
        this.queue = [];
        queued.forEach((q) => this.post(q));
      } else if (m.type === "hovered") {
        this.hovered.fire(Array.isArray(m.lines) ? m.lines.map(String) : null);
      } else if (m.type === "notes") {
        this.noted.fire(m.notes as PlotNote[]);
      } else if (m.type === "picture-copied") {
        this.copied.fire(pictureCopied(m));
      } else if (m.type === "shown") {
        this.pictured.fire(shownPlot(m));
      } else if (m.type === "acted") {
        this.acted.fire(m.keys === true);
      } else if (m.type === "save") {
        void this.write(plotOf(m), String(m.view ?? ""));
      } else {
        this.receive(m);
      }
    });
    panel.onDidDispose(() => {
      this.panel = undefined;
      this.ready = false;
      this.queue = [];
      this.closed();
    });
  }

  /** Called once the panel is closed. */
  protected closed(): void {
    return;
  }

  /** Writes the plot to the tests' target, or to a file the user picks. */
  private async write(plot: PlotFile, view: string): Promise<void> {
    const target = this.target;
    this.target = undefined;
    const offered = this.svgFile(view);
    if (target === undefined && offered === undefined) {
      return;
    }
    const uri = await writePlot(plot, target, offered, "Save the plot");
    if (uri !== undefined) {
      this.saved.fire(uri);
    }
  }

  private html(webview: vscode.Webview): string {
    const nonce = crypto.randomBytes(16).toString("base64");
    const { script } = this.page;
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
<title>${this.page.title}</title>
<style>${STYLE}${this.page.style ?? ""}
</style>
</head>
<body>
<h1 id="heading"></h1>
${this.page.body}
<div id="plot"></div>
<div id="tip" hidden></div>
${pageScripts(nonce, modules, script)}
</body>
</html>`;
  }
}

/** The file name of `uri` for a title. */
export const fileName = (uri: string): string => decodeURIComponent(uri.split("/").pop() ?? uri);
