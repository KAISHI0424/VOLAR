// T3847: "Save plane.run as UTF-8", the quick fix volar-lsp offers where a
// model and its run case file are saved in different encodings
// (`run_save_as_utf8` in crates/volar-lsp/src/run.rs): the Latin-1 one of
// the two is written in UTF-8, with the same letters.

import * as vscode from "vscode";

import { inUtf8, utf8Unsaved } from "../latin1";
import { saveFile } from "../save-file";

/** The command volar-lsp's action names. */
export const SAVE_UTF8_COMMAND = "volar.saveAsUtf8";

/**
 * Writes the file `uri` in UTF-8, tells volar-lsp with `changed` (the letters
 * in the editor stay the same, and no watcher sees a file outside the
 * workspace), and has its editor read it as UTF-8, with `open`;
 * whether it is in UTF-8 now. An editor with changes keeps them: the file
 * stays as it is then, and a message says why.
 */
export async function saveAsUtf8(
  uri: vscode.Uri,
  open: (uri: vscode.Uri) => Thenable<vscode.TextDocument>,
  changed: (uri: vscode.Uri) => void,
): Promise<boolean> {
  const name = vscode.workspace.asRelativePath(uri);
  const editor = () => vscode.workspace.textDocuments.find((d) => !d.isClosed && d.uri.toString() === uri.toString());
  if (editor()?.isDirty) {
    void vscode.window.showWarningMessage(utf8Unsaved(name));
    return false;
  }
  const text = inUtf8(await vscode.workspace.fs.readFile(uri));
  if (text !== undefined && !(await saveFile(uri, text))) {
    return false;
  }
  if (editor() !== undefined) {
    await open(uri);
  }
  changed(uri);
  return true;
}
