// T3388: only the newest request of a kind counts.

import * as assert from "node:assert";
import { test } from "node:test";
import { Latest } from "../panels/latest";

interface Asked {
  stopped: boolean;
  answer: (v: string | null) => void;
  fail: (e: Error) => void;
}

/** A `Latest` whose requests wait for the test; `asked` are they, in order. */
function requests() {
  const asked: Asked[] = [];
  const latest = new Latest<{ on: () => void }>(() => {
    const token = { on: () => undefined };
    return { token, cancel: () => token.on() };
  });
  const ask = (kind: string) =>
    latest.ask(
      kind,
      (token) =>
        new Promise<string | null>((answer, fail) => {
          const a: Asked = { stopped: false, answer, fail };
          asked.push(a);
          // As the server does: a cancelled request fails.
          token.on = () => {
            a.stopped = true;
            fail(new Error("the request was cancelled"));
          };
        }),
    );
  return { asked, latest, ask };
}

test("T3388: a later request of its kind ends the one before", async () => {
  const { asked, ask } = requests();
  const first = ask("plot");
  const other = ask("margins");
  const second = ask("plot");
  assert.deepStrictEqual(
    asked.map((a) => a.stopped),
    [true, false, false],
  );
  assert.strictEqual(await first, undefined);
  asked[2].answer("new");
  asked[1].answer(null);
  assert.strictEqual(await second, "new");
  // An answer without a result is an answer.
  assert.strictEqual(await other, null);
  // One that has its answer is not ended.
  const third = ask("plot");
  assert.deepStrictEqual(
    asked.map((a) => a.stopped),
    [true, false, false, false],
  );
  asked[3].fail(new Error("the server is gone"));
  await assert.rejects(third, /the server is gone/);
});

test("T3388: a late answer or error of an ended request is dropped", async () => {
  const { latest } = requests();
  const wait: ((v: string) => void)[] = [];
  // A server that answers all the same.
  const slow = () => latest.ask("plot", () => new Promise<string>((r) => wait.push(r)));
  const first = slow();
  const second = slow();
  wait[0]("old");
  wait[1]("new");
  assert.deepStrictEqual(await Promise.all([first, second]), [undefined, "new"]);
});

test("T3388: the end of the panel ends them all", async () => {
  const { asked, latest, ask } = requests();
  const both = [ask("plot"), ask("margins")];
  latest.end();
  assert.deepStrictEqual(await Promise.all(both), [undefined, undefined]);
  assert.ok(asked.every((a) => a.stopped));
});
