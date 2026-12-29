// T3597: the files that the extension saves, each written whole or not at
// all (whole-files.ts), with a message when it is not.

import * as vscode from "vscode";

import { reason, writeNewFile, writeWhole, type Disk } from "./whole-files";

/** The files of VS Code: this machine's or the remote one's. */
const FILES: Disk<vscode.Uri> = {
  there: (file) => vscode.workspace.fs.stat(file).then(() => true),
  read: (file) => vscode.workspace.fs.readFile(file),
  write: (file, data) => vscode.workspace.fs.writeFile(file, data),
  remove: (file) => vscode.workspace.fs.delete(file),
};

const cannot = (name: string, why: string): void => {
  void vscode.window.showErrorMessage(`VOLAR: can't write ${name}: ${why}`);
};

/** Writes `data` (a text as UTF-8) to `file`, over what is there; says why when it can't. */
export async function saveFile(file: vscode.Uri, data: string | Uint8Array): Promise<boolean> {
  const why = await writeWhole(FILES, file, typeof data === "string" ? Buffer.from(data, "utf8") : data);
  if (why !== undefined) {
    cannot(file.path.split("/").pop() ?? "", why);
  }
  return why === undefined;
}

/** Writes a file that is not there yet; says why when it can't. */
export async function writeNew(path: string, name: string, text: string): Promise<boolean> {
  try {
    await writeNewFile(path, text);
    return true;
  } catch (e) {
    cannot(name, reason(e));
    return false;
  }
}
