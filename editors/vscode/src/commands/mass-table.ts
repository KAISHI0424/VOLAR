// T3240: "Show Apparent Mass": what `volar mass NAME.mass --apparent
// --by-surface` prints, in a read-only editor beside the .mass file, whose
// first line has it as a CodeLens (crates/volar-lsp/src/mass_table.rs).

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";

export const MASS_TABLE_COMMAND = "volar.showApparentMass";

/** A table of a window that was closed since. */
const AGAIN = "Give VOLAR: Show Apparent Mass in the .mass file's editor again.\n";

/** The editors that show a program's output: nothing in them can be saved. */
const SCHEME = "volar-mass";

export class MassTables implements vscode.TextDocumentContentProvider, vscode.CodeLensProvider, vscode.Disposable {
  private readonly texts = new Map<string, string>();
  private readonly changed = new vscode.EventEmitter<vscode.Uri>();
  readonly onDidChange = this.changed.event;
  private readonly parts: vscode.Disposable[] = [
    this.changed,
    vscode.workspace.registerTextDocumentContentProvider(SCHEME, this),
    vscode.languages.registerCodeLensProvider({ language: "avl-mass", scheme: "file" }, this),
  ];

  dispose(): void {
    vscode.Disposable.from(...this.parts).dispose();
  }

  provideTextDocumentContent(uri: vscode.Uri): string {
    return this.texts.get(uri.toString()) ?? AGAIN;
  }

  provideCodeLenses(doc: vscode.TextDocument): vscode.CodeLens[] {
    const title = "Mass summary with the air's apparent mass";
    const command = { title, command: MASS_TABLE_COMMAND, arguments: [doc.uri] };
    return [new vscode.CodeLens(new vscode.Range(0, 0, 0, 0), command)];
  }

  /** Shows the table of the file `mass`, as its editor has it; the table's editor, or undefined and why in a message. */
  async show(client: LanguageClient, mass: vscode.Uri): Promise<vscode.TextEditor | undefined> {
    await vscode.workspace.openTextDocument(mass);
    const got = await client.sendRequest<{ text: string | null; error: string | null } | null>("volar/massTable", {
      textDocument: { uri: client.code2ProtocolConverter.asUri(mass) },
    });
    if (got === null || got.text === null) {
      void vscode.window.showErrorMessage(`VOLAR: ${got?.error ?? "open a .mass file first."}`);
      return undefined;
    }
    if (got.error !== null) {
      void vscode.window.showWarningMessage(`VOLAR: ${got.error}`);
    }
    const uri = mass.with({ scheme: SCHEME, path: `${mass.path} (apparent mass)` });
    this.texts.set(uri.toString(), got.text);
    this.changed.fire(uri);
    return vscode.window.showTextDocument(uri, { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true });
  }
}
