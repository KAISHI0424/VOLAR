// T3059: "New Section Polars File" writes the NAME.polars of a model: a
// commented line for each section, with a proposed name for its airfoil's
// polar, made by volar-lsp (crates/volar-lsp/src/side_file.rs).

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { writeNew } from "../save-file";

export const NEW_POLARS_COMMAND = "volar.newPolarsFile";

/** volar-lsp's answer to `volar/polarsFile` (docs/vscode-model.md). */
type PolarsAnswer =
  | { readonly error: string }
  | { readonly file: string; readonly path: string; readonly text: string | null };

/** Writes the side file beside the model `avl` (never over one) and opens it; the file, or undefined when there is none. */
export async function newPolarsFile(client: LanguageClient, avl: vscode.Uri): Promise<vscode.Uri | undefined> {
  await vscode.workspace.openTextDocument(avl);
  const got = await client.sendRequest<PolarsAnswer | null>("volar/polarsFile", {
    textDocument: { uri: client.code2ProtocolConverter.asUri(avl) },
  });
  if (got === null || "error" in got) {
    void vscode.window.showErrorMessage(`VOLAR: ${got?.error ?? "save the .avl file first"}`);
    return undefined;
  }
  if (got.text !== null && !(await writeNew(got.path, got.file, got.text))) {
    return undefined;
  }
  const file = vscode.Uri.file(got.path);
  await vscode.window.showTextDocument(file);
  void vscode.window.showInformationMessage(
    got.text === null
      ? `VOLAR: ${got.file} is there already`
      : `VOLAR: ${got.file} is written; take the "#" away from the sections whose polars you have`,
  );
  return file;
}
