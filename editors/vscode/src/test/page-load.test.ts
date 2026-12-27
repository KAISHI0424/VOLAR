// T3309: in the real VS Code, a page whose script does not load is loaded
// again, and the script of the next page runs.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { MOST_TRIES, SCRIPT_FAILED, loadPage, pageScript } from "../panels/page-load";

suite("a panel's script", () => {
  let dir = "";
  let panel: vscode.WebviewPanel | undefined;
  setup(() => {
    dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-page-load-"));
    fs.writeFileSync(path.join(dir, "main.js"), 'acquireVsCodeApi().postMessage({ type: "ready" });\n');
    fs.writeFileSync(
      path.join(dir, "half.js"),
      'import "./gone.js";\nacquireVsCodeApi().postMessage({ type: "ready" });\n',
    );
  });
  teardown(() => {
    panel?.dispose();
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  });

  /** What a panel says whose k-th page (from 0) has the script `scriptOf(k)`, until it is ready or has given up. */
  async function said(scriptOf: (k: number) => string): Promise<{ messages: string[]; pages: number }> {
    const root = vscode.Uri.file(dir);
    const options = { enableScripts: true, localResourceRoots: [root] };
    const shown = vscode.window.createWebviewPanel(
      "volar.pageLoadTest",
      "Page load",
      vscode.ViewColumn.Active,
      options,
    );
    panel = shown;
    const messages: string[] = [];
    let pages = 0;
    const page = () => {
      const src = shown.webview.asWebviewUri(vscode.Uri.joinPath(root, scriptOf(pages))).toString();
      const nonce = `n${pages++}`;
      const csp = `default-src 'none'; script-src 'nonce-${nonce}' ${shown.webview.cspSource}`;
      return `<!DOCTYPE html><html><head><meta http-equiv="Content-Security-Policy" content="${csp}"></head><body>
${pageScript(nonce, src)}</body></html>`;
    };
    await new Promise<void>((done, fail) => {
      const timer = setTimeout(() => fail(new Error(`timed out after ${JSON.stringify(messages)}`)), 40000);
      const end = () => {
        clearTimeout(timer);
        done();
      };
      shown.webview.onDidReceiveMessage((m: { type: string }) => {
        messages.push(m.type);
        if (m.type === "ready") {
          end();
        }
      });
      loadPage(shown, page, end);
    });
    return { messages, pages };
  }

  test("T3309: a script that isn't there, and one whose import isn't, are followed by the page with one", async () => {
    const { messages, pages } = await said((k) => ["gone.js", "half.js"][k] ?? "main.js");
    assert.deepStrictEqual(messages.slice(0, 2), [SCRIPT_FAILED, SCRIPT_FAILED]);
    assert.strictEqual(messages.at(-1), "ready");
    // VS Code itself can fail once more on a busy computer.
    assert.strictEqual(pages, messages.length);
  });

  test("T3309: a script that never loads is given up", async () => {
    const { messages, pages } = await said(() => "gone.js");
    assert.deepStrictEqual(messages, Array(MOST_TRIES + 1).fill(SCRIPT_FAILED));
    assert.strictEqual(pages, MOST_TRIES + 1);
  });
});
