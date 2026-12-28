// T3510: "Duplicate Model...": a copy of an .avl file under a new name with
// the run, mass and polars files that its runs read, to try a change beside
// the first one. Save As takes the .avl file alone.

import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";

import { duplicates, proposedName } from "./duplicate-names";

export const DUPLICATE_COMMAND = "volar.duplicateModel";

/** Asks for the copy's name, writes it with its files (never over one) and opens it; the copy, or undefined when there is none. */
export async function duplicateModel(avl: vscode.Uri): Promise<vscode.Uri | undefined> {
  const windows = process.platform === "win32";
  const namesNow = () => fs.readdirSync(path.dirname(avl.fsPath));
  const same = (d: vscode.TextDocument) => d.uri.toString() === avl.toString();
  const open = vscode.workspace.textDocuments.find(same);
  const value = proposedName(avl.fsPath, namesNow(), windows);
  const typed = await vscode.window.showInputBox({
    title: "VOLAR: Duplicate Model",
    prompt: `The copy's name; its run, mass and polars files are copied too${open?.isDirty ? ", all as they were last saved" : ""}`,
    value,
    valueSelection: [0, value.length - ".avl".length],
    validateInput: (name) => {
      const got = duplicates(avl.fsPath, name, namesNow(), windows);
      return "error" in got ? got.error : undefined;
    },
  });
  if (typed === undefined) {
    return undefined;
  }
  const copies = duplicates(avl.fsPath, typed, namesNow(), windows);
  if ("error" in copies) {
    void vscode.window.showErrorMessage(`VOLAR: ${copies.error}`);
    return undefined;
  }
  const done: string[] = [];
  try {
    for (const { from, to } of copies) {
      await fs.promises.copyFile(from, to, fs.constants.COPYFILE_EXCL);
      done.push(to);
    }
  } catch (e) {
    // All of them or none: only those written here go again.
    await Promise.all(done.map((file) => fs.promises.rm(file, { force: true })));
    void vscode.window.showErrorMessage(`VOLAR: can't write the copy: ${e instanceof Error ? e.message : String(e)}`);
    return undefined;
  }
  const copy = vscode.Uri.file(copies[0].to);
  await vscode.window.showTextDocument(copy);
  return copy;
}
