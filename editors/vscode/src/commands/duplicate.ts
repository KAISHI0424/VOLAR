// T3510: "Duplicate Model...": a copy of an .avl file under a new name with
// the run, mass and polars files that its runs read, to try a change beside
// the first one. Save As takes the .avl file alone.

import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";

import type { LanguageClient } from "vscode-languageclient/node";

import { titled } from "./renamed-names";
import type { RenamedNames } from "./renamed-names";
import { sweepsModel } from "../tree/sweeps";
import { LOCAL, writeNewFile, writeWhole } from "../whole-files";
import { duplicates, proposedName, sweepCopy, type Copy } from "./duplicate-names";

export const DUPLICATE_COMMAND = "volar.duplicateModel";

/** Asks for the copy's name, writes it with its files (never over one) and opens it; the copy, or undefined when there is none. */
export async function duplicateModel(avl: vscode.Uri, client?: LanguageClient): Promise<vscode.Uri | undefined> {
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
  const sweeps = await pickedSweeps(avl.fsPath, copies, windows);
  if (sweeps === undefined) {
    return undefined;
  }
  const done: string[] = [];
  try {
    for (const { from, to } of copies) {
      await fs.promises.copyFile(from, to, fs.constants.COPYFILE_EXCL);
      done.push(to);
    }
    for (const { to, text } of sweeps) {
      await writeNewFile(to, text);
      done.push(to);
    }
  } catch (e) {
    // All of them or none: only those written here go again.
    await Promise.all(done.map((file) => fs.promises.rm(file, { force: true })));
    void vscode.window.showErrorMessage(`VOLAR: can't write the copy: ${e instanceof Error ? e.message : String(e)}`);
    return undefined;
  }
  const copy = vscode.Uri.file(copies[0].to);
  const polars = copies.find(({ to }) => to.endsWith(".polars"));
  if (polars !== undefined) {
    await nameTitle(client, copies[0], polars);
  }
  await vscode.window.showTextDocument(copy);
  return copy;
}

/** T3517: the copies of the sweep files beside the model that run it, for those picked of them; undefined when that is cancelled. */
async function pickedSweeps(
  avl: string,
  copies: readonly Copy[],
  windows: boolean,
): Promise<(Copy & { readonly text: string })[] | undefined> {
  const folder = path.dirname(avl);
  const found = (await fs.promises.readdir(folder))
    .filter((n) => /\.sweep\.toml$/i.test(n))
    .sort()
    .map((n) => ({ file: path.join(folder, n), text: fs.readFileSync(path.join(folder, n), "utf8") }))
    .filter(({ file, text }) => sweepsModel(file, text, avl, windows))
    .map(({ file, text }) => sweepCopy(file, text, copies, fs.existsSync, windows));
  if (found.length === 0) {
    return [];
  }
  const picked = await vscode.window.showQuickPick(
    found.map((sweep) => ({
      label: path.basename(sweep.from),
      description: `copied as ${path.basename(sweep.to)}`,
      sweep,
    })),
    {
      title: `VOLAR: Duplicate Model: sweep files to copy for ${path.basename(copies[0].to)}`,
      placeHolder: "Tick those that the copy gets too; none is fine",
      canPickMany: true,
      ignoreFocusOut: true,
    },
  );
  return picked?.map(({ sweep }) => sweep);
}

/** T3516: the first line that "New Section Polars File" wrote names the model: the copy's `polars` file gets the name of the copied `model`. */
async function nameTitle(client: LanguageClient | undefined, model: Copy, polars: Copy): Promise<void> {
  const uri = (file: string) => vscode.Uri.file(file).toString();
  try {
    const text = await fs.promises.readFile(polars.to, "utf8");
    const asked = {
      textDocument: { uri: uri(polars.from) },
      text,
      files: [{ from: uri(model.from), to: uri(model.to) }],
    };
    const got = await client?.sendRequest<RenamedNames>("volar/renamedNames", asked);
    const now = titled(text, got?.edits ?? []);
    if (now !== text && !text.includes("\uFFFD")) {
      await writeWhole(LOCAL, polars.to, Buffer.from(now, "utf8"));
    }
  } catch {
    // The copy is whole without it.
  }
}
