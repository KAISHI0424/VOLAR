// T3309: a page whose script did not load is loaded again, a few times.

import * as assert from "assert";
import { test, mock } from "node:test";
import * as vm from "vm";
import { MOST_TRIES, SCRIPT_FAILED, loadPage, pageScript } from "../panels/page-load";

type Listener = (m: unknown) => void;

/** A panel that keeps the pages set and calls its listeners. */
function fakePanel() {
  const pages: string[] = [];
  const listeners: Listener[] = [];
  const closers: (() => void)[] = [];
  const webview = {
    set html(text: string) {
      pages.push(text);
    },
    onDidReceiveMessage: (l: Listener) => listeners.push(l),
  };
  const panel = { webview, onDidDispose: (l: () => void) => closers.push(l) };
  return {
    panel: panel as unknown as Parameters<typeof loadPage>[0],
    pages,
    say: (m: unknown) => listeners.forEach((l) => l(m)),
    close: () => closers.forEach((l) => l()),
  };
}

test("T3309: a page is loaded again when its script failed, at most five times", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const { panel, pages, say } = fakePanel();
    let [n, given] = [0, 0];
    loadPage(
      panel,
      () => `page ${++n}`,
      () => given++,
    );
    assert.deepStrictEqual(pages, ["page 1"]);
    // Nothing else that a page says loads it again.
    for (const m of [{ type: "ready" }, {}, undefined]) {
      say(m);
    }
    mock.timers.tick(10_000);
    assert.deepStrictEqual(pages, ["page 1"]);
    for (let k = 1; k <= MOST_TRIES; k++) {
      say({ type: SCRIPT_FAILED });
      // Not at once: a little later each time.
      mock.timers.tick(200 * k - 1);
      assert.strictEqual(pages.length, k);
      mock.timers.tick(1);
      assert.strictEqual(pages.at(-1), `page ${k + 1}`);
      assert.strictEqual(given, 0);
    }
    say({ type: SCRIPT_FAILED });
    mock.timers.tick(10_000);
    assert.deepStrictEqual([pages.length, given], [MOST_TRIES + 1, 1]);
  } finally {
    mock.timers.reset();
  }
});

test("T3309: a panel closed meanwhile gets no page", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const { panel, pages, say, close } = fakePanel();
    loadPage(
      panel,
      () => "page",
      () => assert.fail("gave up"),
    );
    say({ type: SCRIPT_FAILED });
    close();
    mock.timers.tick(10_000);
    assert.strictEqual(pages.length, 1);
  } finally {
    mock.timers.reset();
  }
});

test("T3309: the page tells once that a script did not load, and of no other error", () => {
  const tags = pageScript("n0", "https://x/main.js");
  assert.ok(tags.endsWith('\n<script type="module" nonce="n0" src="https://x/main.js"></script>'));
  const guard = /^<script nonce="n0">([^]*?)<\/script>/.exec(tags);
  assert.ok(guard);
  const said: unknown[] = [];
  const heard: { type: string; capture: boolean; listener: (e: object) => void }[] = [];
  let apis = 0;
  class HTMLScriptElement {
    tag = "script";
  }
  vm.runInNewContext(guard[1], {
    HTMLScriptElement,
    addEventListener: (type: string, listener: (e: object) => void, capture: boolean) =>
      heard.push({ type, capture, listener }),
    acquireVsCodeApi: () => {
      apis += 1;
      return { postMessage: (m: unknown) => said.push(m) };
    },
  });
  // A script's error does not bubble: only a capturing listener hears it.
  assert.deepStrictEqual(
    heard.map(({ type, capture }) => [type, capture]),
    [["error", true]],
  );
  heard[0].listener({ target: {}, message: "an error in a script that runs" });
  assert.strictEqual(apis, 0);
  heard[0].listener({ target: new HTMLScriptElement() });
  heard[0].listener({ target: new HTMLScriptElement() });
  assert.deepStrictEqual([JSON.stringify(said), apis], [`[{"type":"${SCRIPT_FAILED}"}]`, 1]);
});
