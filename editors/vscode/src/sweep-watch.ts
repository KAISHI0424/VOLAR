// T2385: open sweep files outside the workspace get a watcher on their
// folder, whose model, mass and run changes go to the server as
// `workspace/didChangeWatchedFiles` (the client's own watcher, T2384,
// sees only workspace folders). T3232: and one on each folder outside the
// workspace that holds the model, mass, run or polar file they name. T3904: and
// open .avl, run case and section polar files outside the workspace get one on
// their folder, for the airfoils, models and polar tables that their marks read.

import * as path from "path";
import * as vscode from "vscode";
import { DidChangeWatchedFilesNotification, FileChangeType, LanguageClient } from "vscode-languageclient/node";
import { FolderWatches, MARK_FILES, namedFolders } from "./watched";

/** The languages whose marks read other files, apart from sweep files. */
const READERS = ["avl", "avl-run", "avl-polars"];

/** Watch the folders outside the workspace that open documents read. */
export function watchOutsideFolders(client: LanguageClient): vscode.Disposable {
  const counts = new FolderWatches();
  const watchers = new Map<string, vscode.FileSystemWatcher>();
  /** The folders of each open document, and the number of its last question. */
  const followed = new Map<string, { folders: string[]; asked: number }>();
  const outside = (folder: string): boolean =>
    vscode.workspace.getWorkspaceFolder(vscode.Uri.file(folder)) === undefined;
  const send = (uri: vscode.Uri, type: FileChangeType) =>
    void client.sendNotification(DidChangeWatchedFilesNotification.type, {
      changes: [{ uri: uri.toString(), type }],
    });
  const change = (before: string[], now: string[]): void => {
    const { start, end } = counts.change(before, now);
    for (const folder of end) {
      watchers.get(folder)?.dispose();
      watchers.delete(folder);
    }
    for (const folder of start) {
      const w = vscode.workspace.createFileSystemWatcher(
        new vscode.RelativePattern(vscode.Uri.file(folder), MARK_FILES),
      );
      w.onDidChange((u) => send(u, FileChangeType.Changed));
      w.onDidCreate((u) => send(u, FileChangeType.Created));
      w.onDidDelete((u) => send(u, FileChangeType.Deleted));
      watchers.set(folder, w);
    }
  };
  // The folders of the files that the document names now.
  const ask = async (d: vscode.TextDocument): Promise<void> => {
    const uri = d.uri.toString();
    const of = followed.get(uri);
    if (of === undefined || d.languageId !== "volar-sweep") {
      return;
    }
    const turn = ++of.asked;
    const answer = await client
      .sendRequest<{ sweep?: unknown } | null>("volar/sweep", { textDocument: { uri } })
      .catch(() => null);
    // Closed or changed meanwhile, or no sweep while it is being typed: the folders stay.
    if (followed.get(uri) !== of || turn !== of.asked || !answer?.sweep) {
      return;
    }
    const dir = path.dirname(d.uri.fsPath);
    const now = [dir, ...namedFolders(answer, dir)].filter(outside);
    change(of.folders, now);
    of.folders = now;
  };
  const opened = (d: vscode.TextDocument): void => {
    const reads = d.languageId === "volar-sweep" || READERS.includes(d.languageId);
    if (!reads || d.uri.scheme !== "file" || followed.has(d.uri.toString())) {
      return;
    }
    const folders = [path.dirname(d.uri.fsPath)].filter(outside);
    followed.set(d.uri.toString(), { folders, asked: 0 });
    change([], folders);
    void ask(d);
  };
  const closed = (d: vscode.TextDocument): void => {
    const of = followed.get(d.uri.toString());
    if (of !== undefined) {
      followed.delete(d.uri.toString());
      change(of.folders, []);
    }
  };
  vscode.workspace.textDocuments.forEach(opened);
  const subs = [
    vscode.workspace.onDidOpenTextDocument(opened),
    vscode.workspace.onDidCloseTextDocument(closed),
    vscode.workspace.onDidChangeTextDocument((e) => void (e.contentChanges.length > 0 && ask(e.document))),
  ];
  return new vscode.Disposable(() => {
    subs.forEach((s) => s.dispose());
    followed.clear();
    watchers.forEach((w) => w.dispose());
    watchers.clear();
  });
}
