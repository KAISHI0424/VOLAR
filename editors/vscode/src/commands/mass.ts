// T3871: "New Mass File" writes the NAME.mass of a model without one: units,
// gravity, air density and a line for the whole airplane, made by volar-lsp
// (crates/volar-lsp/src/new_mass.rs).

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { writeNew } from "../save-file";
import { type MassAnswer, LENGTH_UNITS, massWritten } from "./mass-units";

export const NEW_MASS_COMMAND = "volar.newMassFile";

/**
 * Writes the mass file beside the model `avl` (never over one) and opens it;
 * the file, or undefined when there is none. `unit` skips the question about
 * the model's length unit.
 */
export async function newMassFile(
  client: LanguageClient,
  avl: vscode.Uri,
  unit?: string,
): Promise<vscode.Uri | undefined> {
  await vscode.workspace.openTextDocument(avl);
  const ask = (unit?: string): Promise<MassAnswer | null> =>
    client.sendRequest<MassAnswer | null>("volar/massFile", {
      textDocument: { uri: client.code2ProtocolConverter.asUri(avl) },
      unit,
    });
  let got = await ask();
  if (got !== null && !("error" in got) && got.text !== null && got.run === null) {
    // Made up from the model's size: in which unit is that?
    const pick = { title: "New mass file", placeHolder: "The lengths in the .avl file are in" };
    const id = unit ?? (await vscode.window.showQuickPick(LENGTH_UNITS, pick))?.id;
    if (id === undefined) {
      return undefined;
    }
    got = await ask(id);
  }
  if (got === null || "error" in got) {
    void vscode.window.showErrorMessage(`VOLAR: ${got?.error ?? "save the .avl file first"}`);
    return undefined;
  }
  if (got.text !== null && !(await writeNew(got.path, got.file, got.text))) {
    return undefined;
  }
  const file = vscode.Uri.file(got.path);
  await vscode.window.showTextDocument(file);
  void vscode.window.showInformationMessage(massWritten(got));
  return file;
}
