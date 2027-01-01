// The VOLAR Model tree view (T506): asks the server for `volar/model` for the
// active AVL editor, rebuilds the tree after each edit (debounced), and jumps
// to an item's line when it is clicked. T119: it also lists the run cases
// of the companion `.run` file (`volar/runCases`); clicking one runs it.
// T1763: and the sweep files beside it that sweep it.

import * as fs from "fs";
import * as path from "path";
import { jumpColumn } from "../panels/columns";
import { partOf } from "../panels/selection";
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import type { RunEvent } from "../commands/report";
import { RUN_CASE_COMMAND } from "../commands/run";
import { SCHEMA, type Model, type RunCases } from "./model";
import { SweepDescription, sweepDescription, sweepsModel } from "./sweeps";
import { badgeCount, buildNodes, failedRun, runSummary, type Node, type RunSummary } from "./nodes";
import { TREE_WATCH_GLOB } from "../watched";

/** T136: the command that shows a results panel table. */
export const SHOW_RESULTS_COMMAND = "volar.showResults";

/** Delay after the last edit before the tree is rebuilt. */
export const REFRESH_DELAY_MS = 300;

export const REVEAL_COMMAND = "volar.revealLine";

export class ModelTreeProvider implements vscode.TreeDataProvider<Node>, vscode.Disposable {
  private readonly changed = new vscode.EventEmitter<Node | undefined>();
  readonly onDidChangeTreeData = this.changed.event;
  private nodes: Node[] = [];
  private uri: vscode.Uri | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly refreshed = new vscode.EventEmitter<Model | undefined>();
  /** Fires after each rebuild with the model shown (tests wait on it). */
  readonly onDidRefresh = this.refreshed.event;
  private model: Model | undefined;
  private runCases: RunCases | undefined;
  /** T1763: the sweep files beside the .avl file that sweep it. */
  private sweeps: string[] = [];
  /** T1766: each sweep file's description. */
  private sweepDescriptions = new Map<string, SweepDescription>();
  /** T1765: watches the sweep files of the shown file's folder. */
  private watcher: { folder: string; watcher: vscode.FileSystemWatcher } | undefined;
  /** T136: the runs of the shown document's cases, by case number. */
  private runs = new Map<number, RunSummary>();
  /** T3569: the document shown before this one, with its runs: it may turn out to be this one's old name. */
  private before: { uri: string; runs: Map<number, RunSummary> } | undefined;
  /** T3911: the last AVL file whose editor came on show, until the tree has turned to it. */
  private next: vscode.TextDocument | undefined;
  view: vscode.TreeView<Node> | undefined;

  constructor(
    private readonly client: LanguageClient,
    /** T2971: `volar.stlFlatThickness`, for the flat surfaces' tooltips. */
    private readonly flatThickness: () => number,
  ) {}

  /** The model now shown, if any. */
  get current(): Model | undefined {
    return this.model;
  }

  /** The run cases now shown (T119), if any. */
  get currentRunCases(): RunCases | undefined {
    return this.runCases;
  }

  /**
   * T136: record a run of the shown document (a successful one) so its case
   * shows its results nodes.
   */
  addRun(e: RunEvent): void {
    // T1720: a failed run marks the case until it runs again.
    const run =
      e.answer?.ok === true
        ? runSummary(e.answer.result)
        : e.answer !== null && e.answer !== undefined
          ? failedRun(e.answer.error)
          : undefined;
    if (run === undefined || e.uri !== this.uri?.toString()) {
      return;
    }
    this.runs.set(e.case, run);
    this.rebuild();
  }

  private build(model: Model): Node[] {
    return buildNodes(model, this.runCases, this.runs, this.sweeps, this.sweepDescriptions, this.flatThickness());
  }

  /** T2971: the nodes again, after a setting their texts depend on changed. */
  rebuild(): void {
    if (this.model !== undefined) {
      this.nodes = this.build(this.model);
      this.changed.fire(undefined);
    }
  }

  /** T3504: files got the names that `now` gives: the document shown, with its runs, goes by its own. */
  renamed(now: (uri: string) => string): void {
    const shown = this.uri?.toString();
    if (shown === undefined) {
      return;
    }
    const uri = now(shown);
    if (uri !== shown) {
      this.uri = vscode.Uri.parse(uri);
      this.schedule();
    } else if (this.before !== undefined && now(this.before.uri) === shown) {
      // T3569: the new name's editor came on show, and the tree with it, before VS Code told of the rename.
      this.runs = new Map([...this.before.runs, ...this.runs]);
      this.before = undefined;
      this.rebuild();
    }
  }

  /** The document the tree shows. */
  get document(): vscode.Uri | undefined {
    return this.uri;
  }

  getTreeItem(n: Node): vscode.TreeItem {
    const item = new vscode.TreeItem(
      n.label,
      n.children.length === 0
        ? vscode.TreeItemCollapsibleState.None
        : n.id === "surfaces" || n.id.split("/").length === 2
          ? vscode.TreeItemCollapsibleState.Expanded
          : vscode.TreeItemCollapsibleState.Collapsed,
    );
    item.id = n.id;
    // T135: the context menus' `viewItem` (package.json).
    item.contextValue =
      n.contextValue ??
      (n.runCase !== undefined
        ? "runCase"
        : n.id === "config"
          ? "configuration"
          : // T1721: the Run cases node runs them all.
            n.id === "runcases"
            ? "runCases"
            : // T1764: a sweep file runs.
              n.id.startsWith("sweeps/")
              ? "sweepFile"
              : // T2853: a surface or body hides in the 3D view.
                partOf(n.id) !== null
                ? "geometryPart"
                : undefined);
    item.description = n.description;
    item.tooltip = n.tooltip;
    item.iconPath = new vscode.ThemeIcon(
      n.icon,
      n.error === true
        ? new vscode.ThemeColor("errorForeground")
        : n.grey === true
          ? new vscode.ThemeColor("disabledForeground")
          : undefined,
    );
    if (n.results !== undefined) {
      item.command = { command: SHOW_RESULTS_COMMAND, title: "Show results", arguments: [n.results] };
    } else if (n.command !== undefined && n.commandUri !== undefined) {
      item.command = { command: n.command, title: n.label, arguments: [vscode.Uri.file(n.commandUri)] };
    } else if (n.command !== undefined) {
      item.command =
        n.commandCase !== undefined && this.uri !== undefined
          ? { command: n.command, title: n.label, arguments: [this.uri, n.commandCase] }
          : { command: n.command, title: n.label };
    } else if (n.runCase !== undefined && this.uri !== undefined) {
      item.command = {
        command: RUN_CASE_COMMAND,
        title: "Run case",
        arguments: [this.uri, n.runCase],
      };
    } else if (n.line !== undefined && this.uri !== undefined) {
      item.command = {
        command: REVEAL_COMMAND,
        title: "Go to line",
        arguments: [this.uri, n.line],
      };
    }
    return item;
  }

  getChildren(n?: Node): Node[] {
    return n === undefined ? this.nodes : [...n.children];
  }

  /** Rebuild soon (after edits stop for a moment). */
  schedule(): void {
    if (this.timer !== undefined) {
      clearTimeout(this.timer);
    }
    // T3687, a second late: the tree shows the last text a second longer.
    this.timer = setTimeout(() => {
      this.timer = undefined;
      void this.refresh();
    }, REFRESH_DELAY_MS);
  }

  /**
   * T3911: another editor is active, or none: rebuild soon, for the last AVL
   * file that was, though a panel opened right after it leaves no editor active.
   */
  turned(editor: vscode.TextEditor | undefined): void {
    if (editor?.document.languageId === "avl") {
      this.next = editor.document;
    }
    this.schedule();
  }

  /** Rebuild now for the active AVL editor (or keep the last AVL file). */
  async refresh(): Promise<void> {
    const active = vscode.window.activeTextEditor?.document;
    const shown = active?.languageId === "avl" ? active : this.next;
    this.next = undefined;
    if (shown !== undefined && !shown.isClosed) {
      if (shown.uri.toString() !== this.uri?.toString()) {
        this.before = this.uri && { uri: this.uri.toString(), runs: this.runs };
        this.runs = new Map();
      }
      this.uri = shown.uri;
    }
    let model: Model | undefined;
    let runCases: RunCases | undefined;
    if (this.uri !== undefined) {
      const answer = await this.client.sendRequest<Model | null>("volar/model", {
        textDocument: { uri: this.uri.toString() },
      });
      model = answer !== null && answer.schema === SCHEMA ? answer : undefined;
      if (model !== undefined) {
        const rc = await this.client.sendRequest<RunCases | null>("volar/runCases", {
          textDocument: { uri: this.uri.toString() },
        });
        runCases = rc !== null && rc.schema === SCHEMA ? rc : undefined;
      }
    }
    const sweeps = this.uri === undefined || model === undefined ? [] : await sweepFilesOf(this.uri);
    const sweepDescriptions = await this.describeSweeps(sweeps);
    // T2760: all at once after the last wait, so `current` and the nodes
    // never tell of two versions of the file.
    this.model = model;
    this.runCases = runCases;
    this.sweeps = sweeps;
    this.sweepDescriptions = sweepDescriptions;
    this.watchSweeps();
    this.nodes = model === undefined ? [] : this.build(model);
    if (this.view !== undefined) {
      const count = model === undefined ? 0 : badgeCount(model);
      this.view.badge =
        count === 0
          ? undefined
          : { value: count, tooltip: model?.status === "error" ? "1 error" : `${count} warnings` };
      this.view.message = model === undefined ? "Open an .avl file to see its model." : undefined;
    }
    this.changed.fire(undefined);
    this.refreshed.fire(model);
  }

  /**
   * T1766: each sweep file's `volar/sweep` answer as a description (T1782:
   * with its written CSV's counts).
   */
  private async describeSweeps(files: readonly string[]): Promise<Map<string, SweepDescription>> {
    const out = new Map<string, SweepDescription>();
    for (const f of files) {
      try {
        // Opening the document (no editor) lets the server answer for it.
        const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(f));
        const answer = await this.client.sendRequest<unknown>("volar/sweep", {
          textDocument: { uri: doc.uri.toString() },
        });
        // T1782: with a csv key, the written CSV's counts.
        const csv = (answer as { sweep?: { csv?: unknown } } | null)?.sweep?.csv;
        const summary =
          typeof csv === "string"
            ? await this.client.sendRequest<unknown>("volar/sweepSummary", {
                textDocument: { uri: doc.uri.toString() },
              })
            : undefined;
        const d = sweepDescription(answer, summary);
        if (d !== undefined) {
          out.set(f, d);
        }
      } catch {
        // No description for a file that does not open.
      }
    }
    return out;
  }

  /**
   * T1765: rebuild when a sweep file in the shown file's folder is created,
   * changed or deleted (one watcher, moved when the folder changes).
   */
  private watchSweeps(): void {
    const folder = this.uri?.scheme === "file" ? path.dirname(this.uri.fsPath) : undefined;
    if (this.watcher?.folder === folder) {
      return;
    }
    this.watcher?.watcher.dispose();
    this.watcher = undefined;
    if (folder === undefined) {
      return;
    }
    const watcher = vscode.workspace.createFileSystemWatcher(
      // T1782: CSV files too, for the sweeps' solved and failed counts;
      // T2387: and the model, mass and run files their descriptions read.
      new vscode.RelativePattern(vscode.Uri.file(folder), TREE_WATCH_GLOB),
    );
    const again = () => this.schedule();
    watcher.onDidCreate(again);
    watcher.onDidChange(again);
    watcher.onDidDelete(again);
    this.watcher = { folder, watcher };
  }

  dispose(): void {
    if (this.timer !== undefined) {
      clearTimeout(this.timer);
    }
    this.watcher?.watcher.dispose();
    this.changed.dispose();
    this.refreshed.dispose();
  }
}

/**
 * Show `uri` with the cursor at the start of `line` (0-based), in the editor
 * group that already shows it (T1627: not over the 3D view when that is the
 * active panel).
 */
export async function revealLine(uri: vscode.Uri, line: number): Promise<void> {
  const editor = await showFile(uri);
  const pos = new vscode.Position(line, 0);
  editor.selection = new vscode.Selection(pos, pos);
  editor.revealRange(new vscode.Range(pos, pos), vscode.TextEditorRevealType.InCenterIfOutsideViewport);
}

/** T2838: show `uri`'s text editor: its tab where it is open already, else a new one beside the panels. */
export async function showFile(uri: vscode.Uri): Promise<vscode.TextEditor> {
  const doc = await vscode.workspace.openTextDocument(uri);
  const shown = vscode.window.visibleTextEditors.map((e) => ({
    uri: e.document.uri.toString(),
    column: e.viewColumn,
  }));
  const tabs = vscode.window.tabGroups.all.flatMap((g) =>
    g.tabs.flatMap((t) =>
      t.input instanceof vscode.TabInputText ? [{ uri: t.input.uri.toString(), column: g.viewColumn }] : [],
    ),
  );
  const viewColumn = jumpColumn(uri.toString(), shown, tabs) ?? vscode.ViewColumn.One;
  return vscode.window.showTextDocument(doc, { viewColumn, preserveFocus: false });
}

/** T1763: the `*.sweep.toml` files beside `avl` that sweep it, by name. */
async function sweepFilesOf(avl: vscode.Uri): Promise<string[]> {
  if (avl.scheme !== "file") {
    return [];
  }
  const dir = path.dirname(avl.fsPath);
  let names: string[];
  try {
    names = await fs.promises.readdir(dir);
  } catch {
    return [];
  }
  const out: string[] = [];
  for (const name of names.filter((n) => n.toLowerCase().endsWith(".sweep.toml")).sort()) {
    const file = path.join(dir, name);
    try {
      if (sweepsModel(file, await fs.promises.readFile(file, "utf8"), avl.fsPath)) {
        out.push(file);
      }
    } catch {
      // A file that does not read is no sweep of this model.
    }
  }
  return out;
}
