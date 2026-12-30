// T2966: the 3D view's frames, as fast as the graphics card finishes them
// (media/frame-pacer.js).

import * as assert from "node:assert";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
interface Pacer {
  now(): void;
  soon(): void;
}
interface Module {
  readonly LONGEST_WAIT: number;
  framePacer(draw: () => void, fence: () => () => boolean, clock: object): Pacer;
  readonly NO_FRAME: number;
  glFence(gl: object): () => () => boolean;
  nextFrame(run: () => void, page: object): () => void;
  pageTurn(): Promise<void>;
  playSteps<T>(steps: readonly T[], show: (step: T, last: boolean) => void, page: object): () => void;
}
const media = async () =>
  (await import(pathToFileURL(path.join(ROOT, "media", "frame-pacer.js")).href)) as unknown as Module;

/** How long, in milliseconds, between two frames of the tests' screen. */
const SCREEN = 16;

/** A card that needs `cost` milliseconds for each frame, one after the other, on a clock of its own. */
async function card(cost: number) {
  const { framePacer } = await media();
  let time = 0;
  let free = 0;
  let id = 0;
  let timers: { id: number; at: number; run: () => void }[] = [];
  /** Each frame: when it was drawn, what it shows, and how many the card still had to finish. */
  const frames: { at: number; shows: number; behind: number }[] = [];
  const ends: number[] = [];
  const page = { state: 0 };
  const draw = () => {
    frames.push({ at: time, shows: page.state, behind: ends.filter((end) => end > time).length });
    free = Math.max(free, time) + cost;
    ends.push(free);
  };
  const fence = () => {
    const end = free;
    return () => time >= end;
  };
  const pacer = framePacer(draw, fence, {
    now: () => time,
    later: (run: () => void) => {
      id += 1;
      const mine = id;
      timers.push({ id: mine, at: (Math.floor(time / SCREEN) + 1) * SCREEN, run });
      return () => {
        timers = timers.filter((t) => t.id !== mine);
      };
    },
  });
  /** Lets `wait` milliseconds pass. */
  const pass = (wait: number) => {
    const end = time + wait;
    for (;;) {
      const due = timers.filter((t) => t.at <= end).sort((a, b) => a.at - b.at)[0];
      if (due === undefined) {
        break;
      }
      timers = timers.filter((t) => t !== due);
      time = due.at;
      due.run();
    }
    time = end;
  };
  return { pacer, page, frames, pass, timers: () => timers.length };
}

test("T2966: a card that keeps up draws every frame at once", async () => {
  const { pacer, page, frames, pass, timers } = await card(4);
  for (let k = 1; k <= 12; k++) {
    page.state = k;
    pacer.soon();
    assert.strictEqual(frames.length, k, "before soon() returns");
    pass(16);
  }
  assert.deepStrictEqual(
    frames.map((f) => f.shows),
    [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
  );
  assert.strictEqual(timers(), 0);
});

test("T2966: a slow card is never more than a frame behind, and shows the last state", async () => {
  const { pacer, page, frames, pass, timers } = await card(1400);
  // Thirty changes at once, then the turn's twelve steps.
  for (let k = 1; k <= 30; k++) {
    page.state = k;
    pacer.soon();
  }
  for (let k = 31; k <= 42; k++) {
    pass(16);
    page.state = k;
    pacer.soon();
  }
  assert.deepStrictEqual(frames, [{ at: 0, shows: 1, behind: 0 }], "nothing more is asked of the card");
  pass(3000);
  assert.strictEqual(frames.length, 2);
  assert.strictEqual(frames[1].shows, 42);
  assert.strictEqual(frames[1].behind, 0);
  assert.ok(frames[1].at >= 1400 && frames[1].at < 1400 + SCREEN, String(frames[1].at));
  assert.strictEqual(timers(), 0, "nothing left to draw");
});

test("T2966: a frame drawn at once takes the waiting one's place", async () => {
  const { pacer, page, frames, pass, timers } = await card(100);
  pacer.soon();
  page.state = 1;
  pacer.soon();
  assert.strictEqual(timers(), 1);
  page.state = 2;
  pacer.now();
  assert.deepStrictEqual(frames, [
    { at: 0, shows: 0, behind: 0 },
    { at: 0, shows: 2, behind: 1 },
  ]);
  assert.strictEqual(timers(), 0);
  pass(1000);
  assert.strictEqual(frames.length, 2);
});

test("T2966: a card that never says it is finished still gets a frame now and then", async () => {
  const { LONGEST_WAIT } = await media();
  const { pacer, page, frames, pass } = await card(Infinity);
  pacer.soon();
  page.state = 1;
  pacer.soon();
  pass(LONGEST_WAIT - SCREEN);
  assert.strictEqual(frames.length, 1);
  pass(2 * SCREEN);
  assert.deepStrictEqual(
    frames.map((f) => f.shows),
    [0, 1],
  );
});

test("T2966: any changes at any speed: at most one frame behind, and the last state is always drawn", async () => {
  // A generator of its own, so that a failure comes back.
  let seed = 2966;
  const random = () => {
    seed = (seed * 48271) % 2147483647;
    return seed / 2147483647;
  };
  for (let round = 0; round < 200; round++) {
    const cost = Math.round(10 ** (3 * random()));
    const { pacer, page, frames, pass, timers } = await card(cost);
    const changes = 1 + Math.floor(40 * random());
    for (let k = 1; k <= changes; k++) {
      page.state = k;
      pacer.soon();
      pass(Math.floor(60 * random()));
    }
    pass(3 * cost + 100);
    assert.ok(
      frames.every((f) => f.behind === 0),
      `round ${round}`,
    );
    assert.strictEqual(frames[frames.length - 1].shows, changes, `round ${round}`);
    assert.strictEqual(timers(), 0, `round ${round}`);
  }
});

test("T2966: the fence of a WebGL context", async () => {
  const { glFence } = await media();
  const calls: string[] = [];
  let status: number | null = 1;
  const gl = {
    SYNC_GPU_COMMANDS_COMPLETE: 10,
    SYNC_STATUS: 11,
    UNSIGNALED: 1,
    SIGNALED: 2,
    fenceSync: (what: number, flags: number): object | null => {
      calls.push(`fence ${what} ${flags}`);
      return { name: "sync" };
    },
    flush: () => calls.push("flush"),
    getSyncParameter: (sync: object, what: number) => {
      assert.deepStrictEqual([sync, what], [{ name: "sync" }, 11]);
      return status;
    },
    deleteSync: (sync: object | null) => calls.push(`delete ${sync === null ? "null" : "sync"}`),
  };
  const done = glFence(gl)();
  assert.deepStrictEqual(calls, ["fence 10 0", "flush"]);
  assert.strictEqual(done(), false);
  assert.strictEqual(done(), false);
  status = 2;
  assert.strictEqual(done(), true);
  assert.deepStrictEqual(calls.slice(2), ["delete sync"]);
  // A lost context: no fence, or one without a status.
  const lost = glFence({ ...gl, fenceSync: () => null })();
  assert.strictEqual(lost(), true);
  status = null;
  assert.strictEqual(glFence(gl)()(), true);
});

test("T2966: the next frame, or a while later in a panel that gets none", async () => {
  const { nextFrame, NO_FRAME } = await media();
  let ran = 0;
  const run = () => {
    ran += 1;
  };
  /** A page whose frame and timer come when they are called, unless they were called off. */
  const page = () => {
    const due: { frame?: () => void; timer?: () => void } = {};
    return {
      due,
      requestAnimationFrame: (f: () => void) => {
        due.frame = f;
        return 7;
      },
      cancelAnimationFrame: (id: number) => {
        assert.strictEqual(id, 7);
        due.frame = undefined;
      },
      setTimeout: (f: () => void, wait: number) => {
        assert.strictEqual(wait, NO_FRAME);
        due.timer = f;
        return 8;
      },
      clearTimeout: (id: number) => {
        assert.strictEqual(id, 8);
        due.timer = undefined;
      },
    };
  };
  for (const first of ["frame", "timer"] as const) {
    const p = page();
    ran = 0;
    nextFrame(run, p);
    assert.strictEqual(ran, 0, "not at once");
    p.due[first]?.();
    assert.strictEqual(ran, 1, first);
    assert.deepStrictEqual(p.due, { frame: undefined, timer: undefined }, "the other one is called off");
  }
  const p = page();
  ran = 0;
  const { due } = p;
  const end = nextFrame(run, p);
  const { frame, timer } = { ...due };
  end();
  assert.deepStrictEqual(due, { frame: undefined, timer: undefined });
  // One that was on its way already.
  frame?.();
  timer?.();
  assert.strictEqual(ran, 0);
});

test("T3677: the page's turn needs no timer and lets what waits go first", async () => {
  const { pageTurn } = await media();
  const own = globalThis.setTimeout;
  const order: string[] = [];
  // A timer of a page that nobody sees comes a second later: here never.
  globalThis.setTimeout = (() => {
    throw new Error("a timer");
  }) as unknown as typeof setTimeout;
  try {
    // A message on its way, as a press of Stop from the extension is.
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      order.push("stop");
      port1.close();
    };
    port2.postMessage(null);
    void Promise.resolve().then(() => order.push("promise"));
    await pageTurn();
    order.push("turn");
  } finally {
    globalThis.setTimeout = own;
  }
  assert.deepStrictEqual(order, ["promise", "stop", "turn"]);
});

test("T3678: a hidden page goes to the last step of a turn at once", async () => {
  const { playSteps } = await media();
  // One frame at a time, as the screen or the timer gives them.
  let frame: (() => void) | undefined;
  const page = {
    document: { hidden: false },
    requestAnimationFrame: (f: () => void) => {
      frame = f;
      return 1;
    },
    cancelAnimationFrame: () => (frame = undefined),
    setTimeout: () => 2,
    clearTimeout: () => undefined,
  };
  const pass = () => {
    const due = frame;
    frame = undefined;
    due?.();
  };
  const played = (hideAt: number, frames: number) => {
    const shown: [number, boolean][] = [];
    page.document.hidden = false;
    const end = playSteps([1, 2, 3, 4], (step, last) => shown.push([step, last]), page);
    assert.deepStrictEqual(shown, [], "not at once");
    for (let k = 0; k < frames; k++) {
      page.document.hidden = k >= hideAt;
      pass();
    }
    return { shown, end };
  };
  const whole = [1, 2, 3, 4].map((step) => [step, step === 4]);
  assert.deepStrictEqual(played(9, 9).shown, whole);
  assert.deepStrictEqual(played(0, 9).shown, [[4, true]]);
  assert.deepStrictEqual(played(2, 9).shown, [whole[0], whole[1], whole[3]]);
  // Hidden with the last one to come, and ended on the way.
  assert.deepStrictEqual(played(3, 9).shown, whole);
  const { shown, end } = played(9, 2);
  end();
  pass();
  assert.deepStrictEqual(shown, whole.slice(0, 2));
  playSteps([], () => assert.fail("no step"), page);
  assert.strictEqual(frame, undefined);
});
