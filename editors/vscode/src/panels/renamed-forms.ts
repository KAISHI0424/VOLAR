// T2968: a sweep file renamed while its form is on show. VS Code opens the
// new name as text, since the form isn't the file's usual editor; the form
// opens again in its place.
import * as vscode from "vscode";
import { RenameOrder } from "./rename-order";

/**
 * Opens the custom editor `viewType` again for files matching `named` that
 * get another such name. It goes by the tabs VS Code closes and shows, since
 * `onWillRenameFiles` doesn't fire when a rename is undone.
 */
export function followRenames(viewType: string, named: RegExp): vscode.Disposable {
  const order = new RenameOrder(named);
  // The text tabs closed here, whose closing is no rename's.
  const own = new Set<string>();
  const reopen = async (): Promise<void> => {
    // The new name's text, where it took the form's place on show.
    let group: vscode.TabGroup | undefined;
    let tab: vscode.Tab | undefined;
    const form = order.next(Date.now(), (path, { scheme, column }) => {
      group = vscode.window.tabGroups.all.find((g) => g.viewColumn === column);
      tab = group?.activeTab;
      return (
        tab?.input instanceof vscode.TabInputText && tab.input.uri.scheme === scheme && tab.input.uri.path === path
      );
    });
    if (form === undefined || !(tab?.input instanceof vscode.TabInputText)) {
      return;
    }
    const options = { viewColumn: form.column, preserveFocus: group?.isActive !== true, preview: false };
    await vscode.commands.executeCommand("vscode.openWith", tab.input.uri, viewType, options);
    // Not one that VS Code would ask about.
    if (!order.hadText(form) && !tab.isDirty) {
      own.add(tab.input.uri.toString());
      await vscode.window.tabGroups.close(tab, true);
    }
    // A folder's rename closes several forms.
    await reopen();
  };
  const tabs = vscode.window.tabGroups.onDidChangeTabs((e) => {
    for (const { input, group } of e.closed) {
      const form = input instanceof vscode.TabInputCustom && input.viewType === viewType;
      if (form || (input instanceof vscode.TabInputText && !own.delete(input.uri.toString()))) {
        const { scheme, path } = input.uri;
        order.closed({ scheme, path, column: group.viewColumn, form, at: Date.now() });
      }
    }
    void reopen();
  });
  const did = vscode.workspace.onDidRenameFiles(({ files }) => {
    for (const { oldUri, newUri } of files) {
      order.renamed({ scheme: oldUri.scheme, from: oldUri.path, to: newUri.path }, Date.now());
    }
    void reopen();
  });
  return vscode.Disposable.from(tabs, did);
}
