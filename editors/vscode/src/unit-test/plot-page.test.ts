// The pictures of the plots and the 3D view (media/plot-page.js): one that
// can't be decoded, or never answers, is tried again.

import * as assert from "node:assert";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const PAGE = pathToFileURL(path.resolve(__dirname, "../../media/plot-page.js")).href;

test("T3699: a box says at which sides a wide table has hidden columns, as it scrolls and changes its size", async () => {
  const { moreSides, shadeHidden } = await import(PAGE);
  const box = (scrollLeft: number, clientWidth: number, scrollWidth: number) => ({
    scrollLeft,
    clientWidth,
    scrollWidth,
    dataset: {} as { more?: string },
    children: ["table"],
    onScroll: () => undefined as unknown,
    addEventListener(name: string, listener: () => unknown): void {
      assert.strictEqual(name, "scroll");
      this.onScroll = listener;
    },
  });
  for (const [left, client, scroll, want] of [
    [0, 300, 300, ""],
    [0, 300, 900, "right"],
    [1.5, 300, 900, "left right"],
    [598, 300, 900, "left right"],
    [600, 300, 900, "left"],
    // A scaled screen: a part of a pixel is nothing hidden.
    [0.4, 300, 300.9, ""],
    [599.3, 300, 900, "left"],
  ] as const) {
    const b = box(left, client, scroll);
    assert.strictEqual(moreSides(b), want, `${left} ${client} ${scroll}`);
    assert.strictEqual(b.dataset.more, want);
  }
  const page = globalThis as { ResizeObserver?: unknown };
  const before = page.ResizeObserver;
  const watched: unknown[] = [];
  let resized = () => undefined as unknown;
  page.ResizeObserver = class {
    constructor(changed: () => unknown) {
      resized = changed;
    }
    observe(e: unknown): void {
      watched.push(e);
    }
  };
  try {
    const b = box(0, 300, 900);
    shadeHidden(b);
    assert.deepStrictEqual(watched, [b, "table"]);
    resized();
    assert.strictEqual(b.dataset.more, "right");
    b.scrollLeft = 600;
    b.onScroll();
    assert.strictEqual(b.dataset.more, "left");
    [b.scrollLeft, b.clientWidth] = [0, 900];
    resized();
    assert.strictEqual(b.dataset.more, "");
  } finally {
    page.ResizeObserver = before;
  }
});

test("a picture is tried three times, whether decoding fails or never answers", async () => {
  const { decoded } = await import(PAGE);
  const page = globalThis as { Image?: unknown };
  const before = page.Image;
  let made: { src: string }[] = [];
  /** Pictures whose decode does what `answers` say, one after another. */
  const images = (answers: ("ok" | "fails" | "hangs")[]) => {
    made = [];
    page.Image = class {
      src = "";
      private readonly answer = answers[made.push(this) - 1];
      decode(): Promise<void> {
        return this.answer === "ok"
          ? Promise.resolve()
          : this.answer === "fails"
            ? Promise.reject(new Error("The source image cannot be decoded."))
            : new Promise(() => undefined);
      }
    };
  };
  try {
    for (const answers of [["ok"], ["fails", "ok"], ["hangs", "fails", "ok"], ["hangs", "hangs", "ok"]] as const) {
      images([...answers]);
      const image = await decoded("data:a", 20);
      assert.strictEqual(made.length, answers.length);
      assert.strictEqual(image, made[made.length - 1]);
      assert.ok(made.every((m) => m.src === "data:a"));
    }
    images(["fails", "fails", "fails"]);
    await assert.rejects(decoded("data:a", 20), /cannot be decoded/);
    assert.strictEqual(made.length, 3);
    images(["fails", "fails", "hangs"]);
    await assert.rejects(decoded("data:a", 20), /not ready in time/);
  } finally {
    page.Image = before;
  }
});
