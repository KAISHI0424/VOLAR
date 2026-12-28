// T3495: the form that a rename closed is found in whatever order VS Code
// tells of the rename, the closed tabs and the new text tab.

import * as assert from "assert";
import { test } from "node:test";
import { ClosedTab, JUST_CLOSED, RenameOrder, SWAPPED, TOGETHER, renamedPath } from "../panels/rename-order";

const SWEEP = /\.sweep\.toml$/;
const tab = (path: string, form: boolean, at: number, column = 1): ClosedTab => ({
  scheme: "file",
  path,
  column,
  form,
  at,
});
const file = (from: string, to: string) => ({ scheme: "file", from, to });

/** Every order of `items`. */
function orders<T>(items: T[]): T[][] {
  return items.length === 0
    ? [[]]
    : items.flatMap((first, k) =>
        orders([...items.slice(0, k), ...items.slice(k + 1)]).map((rest) => [first, ...rest]),
      );
}

test("T3495: a file's and a folder's new names", () => {
  assert.strictEqual(renamedPath("/a/t.toml", "/a/t.toml", "/a/u.toml"), "/a/u.toml");
  assert.strictEqual(renamedPath("/a/t.toml", "/a", "/b/c"), "/b/c/t.toml");
  assert.strictEqual(renamedPath("/ab/t.toml", "/a", "/b"), undefined);
  assert.strictEqual(renamedPath("/a", "/a/t.toml", "/b"), undefined);
});

test("T3495: the form is found once, after the last of the events, in each of their orders", () => {
  for (const withText of [false, true]) {
    const events = ["rename", "form", "shown", ...(withText ? ["text"] : [])];
    const all = orders(events);
    assert.strictEqual(all.length, withText ? 24 : 6);
    for (const order of all) {
      const renames = new RenameOrder(SWEEP);
      let shown = false;
      const found: [string, ClosedTab][] = [];
      order.forEach((event, k) => {
        const at = 1000 + 100 * k;
        if (event === "rename") {
          renames.renamed(file("/d/t.sweep.toml", "/d/u.sweep.toml"), at);
        } else if (event === "shown") {
          shown = true;
        } else {
          renames.closed(tab("/d/t.sweep.toml", event === "form", at));
        }
        const form = renames.next(at, (path, { column }) => shown && column === 1 && path === "/d/u.sweep.toml");
        if (form !== undefined) {
          found.push([event, form]);
        }
      });
      const last = order.filter((e) => e !== "text").at(-1);
      assert.deepStrictEqual(
        found.map(([event, form]) => [event, form.form, form.path]),
        [[last, true, "/d/t.sweep.toml"]],
        order.join(" "),
      );
      assert.ok(
        found.every(([, form]) => renames.hadText(form) === withText),
        order.join(" "),
      );
      assert.strictEqual(
        renames.next(2000, () => true),
        undefined,
        "only once",
      );
    }
  }
});

test("T3495: only a form of that file, with a name that matches, on show, and not for long", () => {
  const next = (
    closed: ClosedTab,
    [from, to]: [string, string],
    { renamed = 1000, now = 1000, shown = true, scheme = "file" } = {},
  ) => {
    const renames = new RenameOrder(SWEEP);
    renames.closed(closed);
    renames.renamed({ scheme, from, to }, renamed);
    return renames.next(now, () => shown) !== undefined;
  };
  const [t, u] = ["/d/t.sweep.toml", "/d/u.sweep.toml"];
  assert.ok(next(tab(t, true, 990), [t, u]));
  assert.ok(next(tab(t, true, 990), ["/d", "/e"]));
  assert.ok(!next(tab(t, false, 990), [t, u]), "the text");
  assert.ok(!next(tab(u, true, 990), [t, u]), "another file");
  assert.ok(!next(tab(t, true, 990), [t, "/d/u.toml"]), "no sweep file");
  assert.ok(!next(tab(t, true, 990), [t, u], { shown: false }), "not on show");
  assert.ok(!next(tab(t, true, 990), [t, u], { scheme: "untitled" }), "another file system");
  // Closed too long before the rename, and at the last moment.
  const late = { renamed: 1000 + JUST_CLOSED, now: 1000 + JUST_CLOSED };
  assert.ok(!next(tab(t, true, 1000), [t, u], late));
  assert.ok(next(tab(t, true, 1001), [t, u], late));
  // Shown too long after it, and at the last moment.
  assert.ok(!next(tab(t, true, 990), [t, u], { now: 1000 + SWAPPED }));
  assert.ok(next(tab(t, true, 990), [t, u], { now: 999 + SWAPPED }));
});

test("T3495: a folder's forms, one after the other; the text beside a form", () => {
  const renames = new RenameOrder(SWEEP);
  renames.closed(tab("/d/t.sweep.toml", true, 1000, 1));
  renames.closed(tab("/d/u.sweep.toml", true, 1000, 2));
  renames.closed(tab("/d/t.sweep.toml", false, 1000 + TOGETHER, 1));
  renames.closed(tab("/d/u.sweep.toml", false, 999 + TOGETHER, 2));
  renames.renamed(file("/d", "/e"), 1100);
  const seen: string[] = [];
  const next = () => renames.next(2000, (path) => seen.push(path) > 0);
  const [first, second] = [next(), next()];
  assert.ok(first !== undefined && second !== undefined && next() === undefined);
  assert.deepStrictEqual(seen, ["/e/t.sweep.toml", "/e/u.sweep.toml"]);
  assert.deepStrictEqual([renames.hadText(first), renames.hadText(second)], [false, true]);
  // The same file in another column isn't beside it.
  assert.ok(!renames.hadText({ ...second, column: 1 }));
});
