// @ts-check
// T2966: draws the 3D view only as fast as the graphics card finishes it.
// Drawing commands only join the card's queue, so a slow card (or none: the
// browser then draws in software) that is asked for a frame at every change
// falls further and further behind, until the page itself stops and waits.

/** After this many milliseconds a frame counts as finished, for a card that never says so. */
export const LONGEST_WAIT = 5000;

/** The page's clock: `later(run)` runs `run` with the screen's next frame and gives what calls that off. */
const CLOCK = { now: () => performance.now(), later: (run) => nextFrame(run) };

/**
 * The view's frames. `draw()` draws what there is to show then and `fence()`
 * gives a function that tells whether the frames drawn up to now are
 * finished; `clock` is for tests.
 */
export function framePacer(draw, fence, clock = CLOCK) {
  /** The last frame's fence and when it was drawn, or null when it is finished. */
  let last = null;
  /** Calls off the look at whether the last frame is finished, or null when no frame waits for it. */
  let waiting = null;
  const finished = () => {
    if (last !== null && (last.done() || clock.now() - last.at >= LONGEST_WAIT)) {
      last = null;
    }
    return last === null;
  };
  /** Draws at once, whatever the card still has to do. */
  const now = () => {
    if (waiting !== null) {
      waiting();
      waiting = null;
    }
    draw();
    last = { done: fence(), at: clock.now() };
  };
  const look = () => {
    waiting = null;
    if (finished()) {
      now();
    } else {
      waiting = clock.later(look);
    }
  };
  /** Draws at once when the last frame is finished, and otherwise once it is: one frame, however often this is asked. */
  const soon = () => {
    if (waiting === null) {
      look();
    }
  };
  return { now, soon };
}

/** A `fence` for `framePacer` of the WebGL 2 context `gl`. */
export function glFence(gl) {
  return () => {
    const sync = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    // Nothing tells that the fence is reached before the commands are sent off.
    gl.flush();
    return () => {
      // Only a card at work says "not yet": a lost context gives neither.
      if (sync !== null && gl.getSyncParameter(sync, gl.SYNC_STATUS) === gl.UNSIGNALED) {
        return false;
      }
      gl.deleteSync(sync);
      return true;
    };
  };
}

/** How long, in milliseconds, a hidden panel, which gets no animation frames, waits for one. */
export const NO_FRAME = 50;

/**
 * Runs `run` once, with the screen's next frame or, where none comes, after
 * `NO_FRAME`; the function it gives calls that off. `page` is for tests.
 */
export function nextFrame(run, page = window) {
  let over = false;
  const once = () => {
    if (!over) {
      end();
      run();
    }
  };
  const frame = page.requestAnimationFrame(once);
  // T3686, a second late: a hidden page draws later, and nobody sees it.
  const timer = page.setTimeout(once, NO_FRAME);
  const end = () => {
    over = true;
    page.cancelAnimationFrame(frame);
    page.clearTimeout(timer);
  };
  return end;
}

/**
 * Lets the page do what waits: a press of a button, a message. Not by a
 * timer: a browser holds those of a page that nobody sees (a covered window)
 * back to one a second, which made each saved frame of an animation take one
 * (T3677).
 */
export function pageTurn() {
  return new Promise((done) => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      port1.close();
      done(undefined);
    };
    port2.postMessage(null);
  });
}

/**
 * Gives `show(step, last)` one of `steps` with each frame of the screen, the
 * first with the next one; the function it gives ends that. Nobody sees the
 * way there in a hidden page, whose frames come once a second (T3678): it
 * goes to the last step at once. `page` is for tests.
 */
export function playSteps(steps, show, page = window) {
  const left = [...steps];
  let end = () => {};
  const next = () => {
    if (page.document.hidden) {
      left.splice(0, left.length - 1);
    }
    const step = left.shift();
    if (left.length > 0) {
      end = nextFrame(next, page);
    }
    show(step, left.length === 0);
  };
  if (left.length > 0) {
    end = nextFrame(next, page);
  }
  return () => end();
}
