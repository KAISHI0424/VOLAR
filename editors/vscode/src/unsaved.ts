// Text shown in an unsaved editor that already has a folder and a name: Save
// writes it there, and what the text names beside it is found.

import * as vscode from "vscode";
import { numberedPath } from "./panels/file-names";

/** On Windows an editor and its file have the text's lines end in CR LF. */
export function sameText(a: string | undefined, b: string): boolean {
  return a?.replace(/\r\n/g, "\n") === b;
}

/** The text of the file `uri`, if it can be read. */
export async function fileText(uri: vscode.Uri): Promise<string | undefined> {
  try {
    return Buffer.from(await vscode.workspace.fs.readFile(uri)).toString("utf8");
  } catch {
    return undefined;
  }
}

/**
 * The document of `text` under the name `offered`: the file, if it holds that
 * text already, or else an unsaved editor. A file or editor of that name with
 * another text is left alone: the next free name is taken (`NAME-2.EXT`).
 */
export async function unsavedText(offered: vscode.Uri, text: string): Promise<vscode.TextDocument> {
  for (let k = 1; ; k++) {
    const file = k === 1 ? offered : offered.with({ path: numberedPath(offered.path, k) });
    const there = await fileText(file);
    if (sameText(there, text)) {
      return vscode.workspace.openTextDocument(file);
    }
    if (there !== undefined) {
      continue;
    }
    const uri = file.with({ scheme: "untitled" });
    const open = vscode.workspace.textDocuments.find((d) => !d.isClosed && d.uri.toString() === uri.toString());
    if (open !== undefined && open.getText() !== "" && !sameText(open.getText(), text)) {
      continue;
    }
    const doc = await vscode.workspace.openTextDocument(uri);
    if (!sameText(doc.getText(), text)) {
      const edit = new vscode.WorkspaceEdit();
      edit.insert(uri, new vscode.Position(0, 0), text);
      await vscode.workspace.applyEdit(edit);
    }
    return doc;
  }
}
