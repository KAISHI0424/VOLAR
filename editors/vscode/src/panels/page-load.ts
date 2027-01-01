// T3309: loading a panel's page again when its script did not load. VS Code
// hands a page its files itself, and on a busy computer it sometimes fails
// to: the page then stays as its HTML has it, blank, and takes no message.

import type * as vscode from "vscode";

/** The page's message that its script did not load. */
export const SCRIPT_FAILED = "script-failed";
/** How often a page is loaded again. */
export const MOST_TRIES = 5;
/** The first wait before that, in milliseconds; each next one is that much longer. */
const WAIT = 200;

/**
 * The tag of a script that tells the extension when a page's module, or one
 * that it imports, did not load: the module has not asked for VS Code's API
 * then, which a page gets once.
 */
export function scriptGuard(nonce: string): string {
  return `<script nonce="${nonce}">
  let scriptFailed = false;
  addEventListener("error", (e) => {
    if (!scriptFailed && e.target instanceof HTMLScriptElement) {
      scriptFailed = true;
      acquireVsCodeApi().postMessage({ type: "${SCRIPT_FAILED}" });
    }
  }, true);
</script>`;
}

/** The tags of a page's script at `src`, a module, behind {@link scriptGuard}'s. */
export function pageScript(nonce: string, src: string): string {
  return `${scriptGuard(nonce)}
<script type="module" nonce="${nonce}" src="${src}"></script>`;
}

/**
 * Shows the page `html` in `panel`, and again when its script did not load, at
 * most {@link MOST_TRIES} times; then `gaveUp`. `html` is called for each, as
 * VS Code loads a page anew only when its text is another (its nonce is).
 */
export function loadPage(
  panel: Pick<vscode.WebviewPanel, "webview" | "onDidDispose">,
  html: () => string,
  gaveUp: () => void,
): void {
  let tries = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  panel.webview.onDidReceiveMessage((m: { type?: string } | undefined) => {
    if (m?.type !== SCRIPT_FAILED) {
      return;
    }
    if (tries === MOST_TRIES) {
      gaveUp();
      return;
    }
    tries += 1;
    // T3687, a second late: the panel is blank a second longer; its script failed on a busy computer, so a wait helps.
    timer = setTimeout(() => {
      panel.webview.html = html();
    }, WAIT * tries);
  });
  panel.onDidDispose(() => clearTimeout(timer));
  panel.webview.html = html();
}
