// T2577: "Use the real NACA 23012": the quick fix volar-lsp offers on its
// warning that AVL misreads a NACA number (`naca_fixes` in
// crates/volar-lsp/src/links.rs). Writes the section's coordinates beside
// the model and makes AFILE lines of the NACA ones. T2581: "New Airfoil
// File" writes such a file for digits the user types.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";

import { writeNew } from "../save-file";

/** The command volar-lsp's action names. */
export const NACA_AIRFOIL_COMMAND = "volar.useNacaAirfoil";

type TextEdits = Parameters<LanguageClient["protocol2CodeConverter"]["asTextEdits"]>[0];

/** The command's argument. */
export interface NacaFix {
  readonly uri: string;
  /** Where the airfoil file goes; its name is `file`. */
  readonly path: string;
  readonly file: string;
  /** What to write; null when the file is there already. */
  readonly text: string | null;
  readonly edits: TextEdits;
}

/** Writes the file (never over another one) and edits the model; whether both worked. */
export async function useNacaAirfoil(client: LanguageClient, fix: NacaFix): Promise<boolean> {
  if (fix.text !== null && !(await writeNew(fix.path, fix.file, fix.text))) {
    return false;
  }
  const edit = new vscode.WorkspaceEdit();
  edit.set(vscode.Uri.parse(fix.uri), (await client.protocol2CodeConverter.asTextEdits(fix.edits)) ?? []);
  return vscode.workspace.applyEdit(edit);
}

/** T2581: writes a NACA section's coordinates beside the model. */
export const NEW_AIRFOIL_COMMAND = "volar.newAirfoilFile";

/** volar-lsp's answer to `volar/airfoil` (docs/vscode-model.md). */
type AirfoilAnswer =
  | { readonly error: string }
  | { readonly name: string; readonly file: string; readonly path: string; readonly text: string | null };

/** What "New Airfoil File" asks. */
export const AIRFOIL_PROMPT = "NACA 4- or 5-digit airfoil, and a thickness in % if it is another one";

/**
 * Asks for a section beside the model `avl`, writes its file (never over
 * another one) and opens it; the file, or undefined when there is none.
 */
export async function newAirfoilFile(client: LanguageClient, avl: vscode.Uri): Promise<vscode.Uri | undefined> {
  const ask = (airfoil: string): Promise<AirfoilAnswer | null> =>
    client.sendRequest<AirfoilAnswer | null>("volar/airfoil", {
      textDocument: { uri: client.code2ProtocolConverter.asUri(avl) },
      airfoil,
    });
  const input = await vscode.window.showInputBox({
    title: "VOLAR: New Airfoil File",
    prompt: AIRFOIL_PROMPT,
    placeHolder: "23012, or 2412 11.5",
    validateInput: async (typed) => {
      const got = await ask(typed);
      return got !== null && "error" in got ? got.error : undefined;
    },
  });
  if (input === undefined) {
    return undefined;
  }
  const got = await ask(input);
  if (got === null || "error" in got) {
    void vscode.window.showErrorMessage(`VOLAR: ${got?.error ?? "save the .avl file first"}`);
    return undefined;
  }
  if (got.text !== null && !(await writeNew(got.path, got.file, got.text))) {
    return undefined;
  }
  const file = vscode.Uri.file(got.path);
  await vscode.window.showTextDocument(file);
  const [is, copy] = [got.text === null ? "is there already" : "is written", "Copy AFILE Lines"];
  void vscode.window
    .showInformationMessage(`VOLAR: ${got.file} (${got.name}) ${is}; a section uses it with AFILE`, copy)
    .then((picked) => (picked === copy ? vscode.env.clipboard.writeText(`AFILE\n${got.file}\n`) : undefined));
  return file;
}
