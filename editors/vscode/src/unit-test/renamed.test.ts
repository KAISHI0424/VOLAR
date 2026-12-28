// T3503: what a page keeps of a model whose file got another name (media/renamed.js).

import * as assert from "node:assert";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";
import { newNames } from "../panels/rename-order";

const renamed = async () => import(pathToFileURL(path.resolve(__dirname, "../../media/renamed.js")).href);

const FILES = [
  { from: "file:///c%3A/w/a.avl", to: "file:///c%3A/w/b%20c.avl" },
  { from: "file:///c%3A/w/old", to: "file:///c%3A/w/new" },
];

test("T3503: a file's and a folder's new address, the same in the panel and in its page", async () => {
  const { renamedUri } = await renamed();
  for (const [uri, now] of [
    ["file:///c%3A/w/a.avl", "file:///c%3A/w/b%20c.avl"],
    ["file:///c%3A/w/old/a.avl", "file:///c%3A/w/new/a.avl"],
    ["file:///c%3A/w/old", "file:///c%3A/w/new"],
    ["file:///c%3A/w/older/a.avl", "file:///c%3A/w/older/a.avl"],
    ["file:///c%3A/w/a.avl2", "file:///c%3A/w/a.avl2"],
    ["file:///c%3A/w/x.avl", "file:///c%3A/w/x.avl"],
  ]) {
    assert.deepStrictEqual([renamedUri(uri, FILES), newNames(FILES)(uri)], [now, now]);
  }
});

test("T3503: the plot's heading begins with the new name", async () => {
  const { renamedMessage } = await renamed();
  const message = { uri: FILES[0].from, heading: "a.avl, case 1: a.avl's", result: 1 };
  assert.deepStrictEqual(renamedMessage(message, FILES), {
    uri: FILES[0].to,
    heading: "b c.avl, case 1: a.avl's",
    result: 1,
  });
  // A folder's name isn't in it.
  const inside = { uri: `${FILES[1].from}/x.avl`, heading: "x.avl, case 1" };
  assert.deepStrictEqual(renamedMessage(inside, FILES), { uri: `${FILES[1].to}/x.avl`, heading: "x.avl, case 1" });
  const other = { uri: "file:///x.avl", heading: "x.avl" };
  assert.strictEqual(renamedMessage(other, FILES), other);
  assert.strictEqual(renamedMessage(null, FILES), null);
});

test("T3503: the notes of every plot of the file go with it", async () => {
  const { renamedNotes } = await renamed();
  const [a, b] = [FILES[0].from, FILES[0].to];
  const all = { [a]: [1], [`${a}#2`]: [2], [`${a} y`]: [3], "file:///x.avl#1": [4] };
  assert.deepStrictEqual(renamedNotes(all, FILES), {
    [b]: [1],
    [`${b}#2`]: [2],
    [`${b} y`]: [3],
    "file:///x.avl#1": [4],
  });
  // In place of a file that was there: that one's notes on the same plot go, in whichever order.
  assert.deepStrictEqual(renamedNotes({ [a]: [1], [b]: [5], [`${b}#1`]: [6] }, FILES), { [b]: [1], [`${b}#1`]: [6] });
  assert.deepStrictEqual(renamedNotes({ [b]: [5], [a]: [1] }, FILES), { [b]: [1] });
});
