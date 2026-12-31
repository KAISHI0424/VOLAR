// T3156: "VOLAR: Compare Saved Results": two saved answers (picked in the
// Explorer, or from the workspace's) beside each other in the results panel.

import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";

import type { ResultsPanel } from "../panels/results";
import { besideSaved, casePairs, savedAnswer, savedCases, type Saved } from "./saved";

export const COMPARE_SAVED_COMMAND = "volar.compareSaved";

/** The saved file `uri` with what stands beside it; the reason when it can't be used. */
async function read(uri: vscode.Uri): Promise<Saved | { error: string }> {
  const name = path.basename(uri.fsPath);
  const text = (file: string) => fs.promises.readFile(file, "utf8").catch(() => undefined);
  const beside = besideSaved(uri.fsPath);
  const [own, derivatives, modes] = await Promise.all([uri.fsPath, beside.derivatives, beside.modes].map(text));
  return own === undefined ? { error: `can't read ${name}` } : savedCases(name, own, { derivatives, modes });
}

/** The workspace's saved files but `not`, one of them picked; undefined when none was. */
async function pick(title: string, not?: vscode.Uri): Promise<vscode.Uri | undefined> {
  const found = await vscode.workspace.findFiles("**/*.volar-solve.json");
  const others = found.filter((f) => f.toString() !== not?.toString());
  if (others.length === 0) {
    void vscode.window.showWarningMessage(
      `VOLAR: the workspace has no ${not === undefined ? "" : "other "}saved result (Save JSON in the results panel writes one).`,
    );
    return undefined;
  }
  const items = others
    .map((uri) => ({
      label: path.basename(uri.fsPath),
      description: vscode.workspace.asRelativePath(vscode.Uri.joinPath(uri, "..")),
      uri,
    }))
    .sort((a, b) => a.label.localeCompare(b.label) || a.description.localeCompare(b.description));
  return (await vscode.window.showQuickPick(items, { title: "VOLAR: Compare Saved Results", placeHolder: title }))?.uri;
}

/**
 * Shows the saved result `file` with its differences from the other one of
 * `selected` (the Explorer's selection), asking for what isn't given; whether
 * it did.
 */
export async function compareSaved(
  panel: ResultsPanel,
  file?: vscode.Uri,
  selected: readonly vscode.Uri[] = [],
): Promise<boolean> {
  const first = file ?? (await pick("Show this result"));
  if (first === undefined) {
    return false;
  }
  const rest = selected.filter((u) => u.toString() !== first.toString());
  const second = rest.length === 1 ? rest[0] : await pick(`Compare ${path.basename(first.fsPath)} with`, first);
  if (second === undefined) {
    return false;
  }
  const [one, two] = await Promise.all([read(first), read(second)]);
  for (const s of [one, two]) {
    if ("error" in s) {
      void vscode.window.showErrorMessage(`VOLAR: ${s.error}`);
      return false;
    }
  }
  if ("error" in one || "error" in two) {
    return false;
  }
  const pairs = casePairs(one, two);
  if (pairs.length === 0) {
    void vscode.window.showErrorMessage("VOLAR: the two files have no run case of the same number");
    return false;
  }
  let at: readonly [number, number] | undefined = pairs[0];
  if (pairs.length > 1) {
    const items = pairs.map((pair) => {
      const { case: n, title } = one.cases[pair[0]];
      return { label: `Case ${String(n)}`, description: typeof title === "string" ? title : "", pair };
    });
    const options = { title: "VOLAR: Compare Saved Results", placeHolder: "The run case to compare" };
    at = (await vscode.window.showQuickPick(items, options))?.pair;
  }
  if (at === undefined) {
    return false;
  }
  panel.showSaved({ ...savedAnswer(one, at[0]), uri: first }, { ...savedAnswer(two, at[1]), uri: second });
  return true;
}
