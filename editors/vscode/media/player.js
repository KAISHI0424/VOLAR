// T1640, T2858: the 3D view's player for a mode's motion (media/animation.js):
// its bar of controls and keys, which are those of MODE's animation window
// (aplotmd.f's PLOTMD), the clock, and the numbers AVL writes beside each
// frame. media/geometry.js draws what `draw` is given.

import {
  advanced,
  animationOf,
  atStart,
  firstSpeed,
  framesOf,
  lasting,
  movement,
  movementMatrix,
  posed,
  readouts,
  STEP,
  stepped,
} from "./animation.js";
import { pageTurn } from "./frame-pacer.js";

/** PLOTMD's keys, but for those the view has for itself (+, -, 0 and 1). */
const KEYS = {
  " ": "play",
  "<": "back",
  ",": "back",
  ">": "forth",
  ".": "forth",
  s: "flip",
  S: "flip",
  p: "follow",
  P: "follow",
  "{": "slower",
  "[": "slower",
  "}": "faster",
  "]": "faster",
};

/** The keys in words, for the view's list of them. */
export const PLAYER_KEYS =
  "While a mode is animated: space: play or pause. < and >: a step back or on. { and }: slower and faster. " +
  "S: the other sign. P: the camera follows the airplane or stands still. Escape: stop.";

/** How many places of the airplane over the motion the view is made to hold. */
const PLACES = 48;

/** Milliseconds between two frames, and between two reports of a playing mode. */
const [FRAME, REPORT] = [33, 200];

/** The bar's groups of controls, `[key, label, title]`: a button each, but texts without a title. */
const BAR = [
  [
    ["restart", "Restart", "Back to time 0"],
    ["back", "◀", "A step back (<)"],
    ["play", "Pause", "Play or pause (space)"],
    ["forth", "▶", "A step on (>)"],
  ],
  [
    ["", "Speed"],
    ["slower", "−", "Slower: time 1.25 times as slow ({)"],
    ["speed", ""],
    ["faster", "+", "Faster: time 1.25 times as fast (})"],
  ],
  [
    ["", "Size"],
    ["smaller", "−", "Smaller: the motion 1.25 times as small"],
    ["scale", ""],
    ["larger", "+", "Larger: the motion 1.25 times as large"],
  ],
  [
    ["flip", "Flip", "The motion with the other sign (S)"],
    ["follow", "Follow", "The camera follows the airplane, or stands still as it flies past (P)"],
    ["frames", "Save frames", "Save one period as numbered PNG files, 20 for each second at this speed"],
    ["stop", "Stop", "End the animation (Escape)"],
  ],
];

const factorText = (f) => String(Number(f.toPrecision(3)));

export class Player {
  /**
   * `bar` holds the controls, `page` (an SVG) the numbers; `draw(frame)`
   * shows a frame, or null at the end; `report(state)` tells of it;
   * `save({case, mode, count})` asks for a file to save the frames to.
   */
  constructor(bar, page, draw, report, save) {
    Object.assign(this, { bar, page, draw, report, save, shown: null, timer: 0, told: 0, saving: false });
    this.parts = new Map();
    bar.replaceChildren(
      ...BAR.map((group) => {
        const box = document.createElement("div");
        box.append(
          ...group.map(([key, label, title]) => {
            const part = document.createElement(title === undefined ? "span" : "button");
            part.textContent = label;
            if (title !== undefined) {
              part.title = title;
              if (label.length === 1) {
                part.setAttribute("aria-label", title);
              }
              part.addEventListener("click", () => this.press(key));
            }
            this.parts.set(key, part);
            return part;
          }),
        );
        return box;
      }),
    );
  }

  /** Whether a mode is on show. */
  get on() {
    return this.shown !== null;
  }

  /** Whether the camera stands still, which the airplane flies away from. */
  get left() {
    return this.shown !== null && !this.shown.follows;
  }

  /** Plays mode `mode` (from 0) of `run`; false when its answer can't be animated. */
  start({ run, mode, title, units }) {
    const animation = animationOf(run, mode);
    if (animation === null) {
      this.stop();
      return false;
    }
    this.shown = {
      animation,
      title,
      units,
      speed: firstSpeed(animation),
      scale: 1,
      follows: true,
      playing: true,
      frames: 0,
    };
    this.restart();
    this.play(true);
    return true;
  }

  stop() {
    clearTimeout(this.timer);
    if (this.shown !== null) {
      this.shown = null;
      this.bar.hidden = true;
      this.page.replaceChildren();
      this.draw(null);
      this.report(null);
    }
  }

  restart() {
    this.at = atStart(this.shown.animation);
    this.track = [this.at];
  }

  play(on) {
    clearTimeout(this.timer);
    this.shown.playing = on;
    this.told = 0;
    this.show();
    if (on) {
      let last = performance.now();
      const tick = () => {
        const now = performance.now();
        // A page left in the background goes on from where it was.
        this.move((Math.min(now - last, 100) / 1000) * this.shown.speed);
        last = now;
        if (this.at.time >= lasting(this.shown.animation)) {
          this.restart();
        }
        this.show();
        // T3686, a second late: the motion goes on from where it was.
        this.timer = setTimeout(tick, FRAME);
      };
      // T3686, a second late: it begins later.
      this.timer = setTimeout(tick, FRAME);
    }
  }

  /** The steady motion `dt` seconds on, and its track. */
  move(dt) {
    const { animation, follows } = this.shown;
    this.at = advanced(animation, this.at, dt, follows);
    const before = this.track[this.track.length - 1].time;
    if (Math.abs(this.at.time - before) >= lasting(animation) / PLACES) {
      this.track.push(this.at);
    }
  }

  /** Does what button `key` says; the tests press them too. */
  press(key) {
    const s = this.shown;
    if (s === null) {
      return;
    }
    if (key === "stop") {
      this.stop();
      return;
    }
    if (this.saving) {
      return;
    }
    if (key === "frames") {
      const { animation, speed } = s;
      this.save({ case: animation.case, mode: animation.mode, count: framesOf(animation, speed).count });
      return;
    }
    if (key === "play") {
      this.play(!s.playing);
      return;
    }
    if (key === "back" || key === "forth") {
      this.play(false);
      this.move((key === "back" ? -STEP : STEP) * s.speed);
    } else if (key === "slower" || key === "faster") {
      s.speed = stepped(s.speed, key === "faster");
    } else if (key === "smaller" || key === "larger") {
      s.scale = Math.sign(s.scale) * stepped(Math.abs(s.scale), key === "larger");
    } else if (key === "flip") {
      s.scale = -s.scale;
    } else if (key === "follow") {
      s.follows = !s.follows;
      this.restart();
    } else if (key === "restart") {
      this.restart();
    }
    this.told = 0;
    this.show();
  }

  /**
   * T2866: shows each frame of a period (`framesOf`) from time 0 and waits
   * for `take(frame)`, then goes on from where it was. False when the
   * animation ended meanwhile.
   */
  async each(take) {
    const s = this.shown;
    if (s === null || this.saving) {
      return false;
    }
    const { at, track } = this;
    const { playing } = s;
    const { count, step } = framesOf(s.animation, s.speed);
    this.saving = true;
    try {
      this.play(false);
      this.restart();
      for (let k = 0; k < count; k++) {
        this.show();
        await take(k);
        // For a Stop.
        await pageTurn();
        if (this.shown !== s) {
          return false;
        }
        this.move(step);
      }
    } finally {
      this.saving = false;
      // Back where it was, also after a frame that could not be taken (T3664).
      if (this.shown === s) {
        Object.assign(this, { at, track });
        this.play(playing);
      }
    }
    return true;
  }

  /** Whether `key` is one of the player's, which it then did. */
  key(key) {
    const what = Object.hasOwn(KEYS, key) ? KEYS[key] : undefined;
    if (this.shown === null || what === undefined) {
      return false;
    }
    this.press(what);
    return true;
  }

  /** Where the points `ends` of the airplane come to, for a view that holds them all. */
  places(ends) {
    if (this.shown === null) {
      return [];
    }
    const { animation, scale, follows } = this.shown;
    const all = Array.from({ length: PLACES + 1 }, (_, k) => ({
      ...this.track[0],
      time: (k / PLACES) * lasting(animation),
    }));
    const steady = follows ? [this.track[0]] : [...this.track, this.at];
    const poses = [...steady, ...(follows ? all : steady).map((at) => posed(animation, at, scale))];
    return poses.flatMap((pose) => ends.map(movement(pose, animation.about)));
  }

  /** Draws the frame, its numbers and the bar. */
  show() {
    const { animation, title, units, speed, scale, follows, playing } = this.shown;
    this.shown.frames += 1;
    const pose = posed(animation, this.at, scale);
    const numbers = readouts(animation, this.at, pose, units);
    this.bar.hidden = false;
    this.parts.get("play").textContent = playing ? "Pause" : "Play";
    this.parts.get("follow").setAttribute("aria-pressed", String(follows));
    this.parts.get("speed").textContent = `${factorText(speed)}x`;
    this.parts.get("speed").title = "How many of the airplane's seconds pass in one: 1x is real time";
    this.parts.get("scale").textContent = `${factorText(scale)}x`;
    this.parts.get("scale").title = "At 1x the mode's largest part is half of AVL's reference";
    this.write(title, numbers);
    this.draw({
      displaced: movementMatrix(pose, animation.about),
      steady: movementMatrix(this.at, animation.about),
    });
    const now = performance.now();
    if (!playing || now - this.told >= REPORT) {
      this.told = now;
      this.report({
        case: animation.case,
        mode: animation.mode,
        title,
        playing,
        frames: this.shown.frames,
        time: this.at.time,
        speed,
        scale,
        follows,
        position: pose.position,
        angles: pose.angles,
        numbers: numbers.map(({ symbol, text }) => `${symbol} = ${text}`),
      });
    }
  }

  /** The heading and AVL's three blocks of numbers under it. */
  write(title, numbers) {
    const row = (x, y, words) => {
      const t = document.createElementNS("http://www.w3.org/2000/svg", "text");
      t.setAttribute("x", String(x));
      t.setAttribute("y", String(y));
      t.textContent = words;
      return t;
    };
    const gaps = ["x", "φ", "V"];
    let y = 14;
    const rows = [row(0, y, title)];
    for (const { symbol, text } of numbers) {
      y += gaps.includes(symbol) ? 24 : 16;
      rows.push(row(0, y, symbol), row(24, y, text));
    }
    this.page.replaceChildren(...rows);
  }
}
