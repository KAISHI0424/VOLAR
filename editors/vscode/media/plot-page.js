// What the plot panels' pages share (T2842, T2845): the toolbar's buttons,
// the box beside the mouse and the theme's colours for a saved picture.

const element = (id) => document.getElementById(id);

/** Adds buttons to the toolbar's groups; `buttons` holds them by "group/key", as the tests press them. */
export function toolbar() {
  const buttons = new Map();
  const add = (group, key, label, title, press) => {
    const b = document.createElement("button");
    b.title = title;
    b.append(label);
    b.addEventListener("click", press);
    element(group).append(b);
    buttons.set(`${group}/${key}`, b);
    return b;
  };
  return { buttons, add };
}

/** The theme's chart colours, by the names of plot-frame.js's FILE_COLOURS. */
export function themeColours() {
  const css = getComputedStyle(document.body);
  const of = (name) => css.getPropertyValue(`--vscode-${name}`);
  return {
    ...Object.fromEntries(["orange", "red", "green", "blue", "yellow", "purple"].map((c) => [c, of(`charts-${c}`)])),
    cyan: of("terminal-ansiCyan"),
    magenta: of("terminal-ansiMagenta"),
    background: of("editor-background"),
    text: of("foreground"),
    // T3563: the sweep editor's and the results chart's lines and texts.
    border: of("panel-border"),
    faint: of("descriptionForeground"),
  };
}

/**
 * The picture at `src`, ready to draw. Chromium's decode now and then fails or
 * never answers on a busy machine: after `wait` milliseconds a new picture is
 * tried, and the third failure is an error.
 */
export async function decoded(src, wait = 2000) {
  for (let left = 2; ; left--) {
    const image = new Image();
    image.src = src;
    let timer;
    const late = new Promise((_, reject) => {
      // T3686, a second late: only a picture that never comes waits for it.
      timer = setTimeout(() => reject(new Error("the picture was not ready in time")), wait);
    });
    try {
      await Promise.race([image.decode(), late]);
      return image;
    } catch (e) {
      if (left === 0) {
        throw e;
      }
    } finally {
      clearTimeout(timer);
    }
  }
}

/** T3588: how far down the last picture written has its plot, under the heading. */
let plotTop = 0;

/** T2883: the SVG file `svg` as a PNG picture of twice its size, in base 64 ("" for no plot). */
export async function pngOf(svg) {
  if (svg === "") {
    return "";
  }
  plotTop = Number(/<svg y="(\d+)"/.exec(svg)?.[1] ?? 0);
  return (await canvasOf(svg)).toDataURL("image/png").split(",")[1];
}

/** The SVG file `svg` drawn at twice its size. */
async function canvasOf(svg) {
  const image = await decoded(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`);
  const canvas = document.createElement("canvas");
  canvas.width = 2 * image.naturalWidth;
  canvas.height = 2 * image.naturalHeight;
  canvas.getContext("2d").drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas;
}

/**
 * T2884: puts the PNG file `png` (base 64) on the clipboard, as `button`
 * says for a moment, and gives what to tell the extension: the picture's
 * size and why VS Code refused it (null: it is there to paste).
 */
export async function copyPicture(png, button) {
  const bytes = Uint8Array.from(atob(png), (c) => c.charCodeAt(0));
  const [width, height] = [16, 20].map((at) => new DataView(bytes.buffer).getUint32(at));
  let error = null;
  try {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": new Blob([bytes], { type: "image/png" }) })]);
  } catch (e) {
    error = e instanceof Error ? e.message : String(e);
  }
  if (error === null && button.dataset.label === undefined) {
    button.dataset.label = button.textContent;
    button.textContent = "Copied";
    // T3686, a second late: "Copied" stays a little longer.
    setTimeout(() => {
      button.textContent = button.dataset.label;
      delete button.dataset.label;
    }, 1500);
  }
  return { type: "picture-copied", width, height, error };
}

/** The style of a shape or a text that a saved file has to give it as the page does (its font is the file's own). */
const DRAWN = [
  ...["fill", "fill-opacity", "stroke", "stroke-width", "stroke-opacity", "stroke-dasharray", "stroke-linejoin"],
  ...["stroke-linecap", "opacity", "font-size", "font-weight", "font-style", "text-anchor", "dominant-baseline"],
  ...["display", "visibility"],
];

/**
 * T2870, for tests: the plot as the page draws it, as a picture that
 * assertDrawnAs (src/test/png.ts) compares with the saved one: each part of
 * its drawing with the style the page's own rules give it. T3588: it is drawn
 * as far down as the last picture written has it, and cut out: the browser
 * smooths an edge now and then otherwise at another height.
 */
export async function shownPicture(plot) {
  const drawing = plot.querySelector("svg");
  if (drawing === null) {
    return "";
  }
  const copy = drawing.cloneNode(true);
  const [parts, copies] = [drawing, copy].map((of) => [...of.querySelectorAll("*")]);
  parts.forEach((part, k) => {
    const css = getComputedStyle(part);
    copies[k].setAttribute("style", DRAWN.map((name) => `${name}: ${css.getPropertyValue(name)}`).join("; "));
  });
  // The marks under the mouse and of a click are the page's alone.
  copy.querySelectorAll(".mark, .chosen").forEach((mark) => mark.remove());
  const { background } = themeColours();
  copy.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  copy.setAttribute("y", String(plotTop));
  const [width, height] = ["width", "height"].map((name) => Number(copy.getAttribute(name)));
  const size = `width="${width}" height="${height + plotTop}"`;
  const style = `font-family: sans-serif; background: ${background}`;
  const inner = new XMLSerializer().serializeToString(copy);
  const whole = await canvasOf(`<svg xmlns="http://www.w3.org/2000/svg" ${size} style="${style}">${inner}</svg>`);
  const cut = document.createElement("canvas");
  [cut.width, cut.height] = [2 * width, 2 * height];
  cut.getContext("2d").drawImage(whole, 0, -2 * plotTop);
  return cut.toDataURL("image/png").split(",")[1];
}

/** T3577, for tests: the whole page, its fields and its focus as a text, but for the mark and the numbers under the mouse. */
export function pageState() {
  const fields = [...document.querySelectorAll("input, select, textarea")].map((f) => [f.value, f.checked === true]);
  const focused = document.activeElement;
  const at = [focused?.tagName, focused?.id, focused?.className, window.scrollX, window.scrollY];
  const page = document.body.cloneNode(true);
  page.querySelectorAll(".mark, #tip").forEach((part) => part.remove());
  // T3677: one that was shown and hidden again has `hidden` after its other attributes: in that place on all of them.
  for (const part of page.querySelectorAll("[hidden]")) {
    const word = part.getAttribute("hidden");
    part.removeAttribute("hidden");
    part.setAttribute("hidden", word);
  }
  return `${page.innerHTML}\n${JSON.stringify([fields, at])}`;
}

/**
 * T3577, for tests: makes the page narrow and wide again, as a panel beside
 * it does, and gives where its {@link pageState} is not what it was before
 * ("" when it is).
 */
export function sizedAgain() {
  const { style } = document.body;
  const sized = (width) => {
    style.maxWidth = width;
    window.dispatchEvent(new Event("resize"));
  };
  // T3588: the page as tall as the panel and a little more, so that a plot that a scroll bar made narrower needs none.
  const spare = window.innerHeight - document.body.getBoundingClientRect().bottom - window.scrollY;
  const padding = parseFloat(getComputedStyle(document.body).paddingBottom);
  style.paddingBottom = `${padding + Math.max(0, spare) + 4}px`;
  sized("");
  const before = pageState();
  sized("300px");
  sized("");
  const after = pageState();
  style.paddingBottom = "";
  sized("");
  if (after === before) {
    return "";
  }
  const at = [...before].findIndex((c, k) => c !== after[k]);
  const part = (text) => text.slice(Math.max(0, at - 100), Math.max(0, at) + 200);
  return `before:\n${part(before)}\nafter:\n${part(after)}`;
}

/** T2870, for tests: answers the message "shown" with {@link shownPicture} and {@link sizedAgain}, through `send`. */
export function answerShown(plot, send) {
  window.addEventListener("message", async ({ data: m }) => {
    if (m.type === "shown") {
      const sized = sizedAgain();
      send({ type: "shown", png: await shownPicture(plot), sized });
    }
  });
}

/** T2884: the Copy picture button's hover text. */
export const COPY_TITLE = "Copy the picture, to paste into a slide or a message";

/**
 * The size for a plot under what the page shows above it: its width, and the
 * height left, at most `ratio` of the width. T3670: in a narrow panel (480
 * pixels, as the style has it) up to half of the panel, where that is more.
 */
export function roomFor(plot, ratio = 0.75) {
  const width = Math.max(200, Math.floor(plot.clientWidth));
  const room = Math.floor(window.innerHeight - plot.getBoundingClientRect().top - 8);
  const half = window.innerWidth <= 480 ? Math.ceil(window.innerHeight / 2) : 0;
  return { width, height: Math.max(180, Math.min(room, Math.max(half, Math.round(ratio * width)))) };
}

/**
 * T3699: marks on `box`, which a wide table scrolls in, the sides where it has
 * hidden columns, "left", "right", "left right" or "", for the style's shades,
 * and gives them. A pixel is none: a scaled screen ends at a part of one.
 */
export function moreSides(box) {
  const right = box.scrollWidth - box.clientWidth - box.scrollLeft;
  const sides = [box.scrollLeft > 1 ? "left" : "", right > 1 ? "right" : ""].filter((s) => s !== "").join(" ");
  if (box.dataset.more !== sides) {
    box.dataset.more = sides;
  }
  return sides;
}

/** T3699: keeps [`moreSides`] of `box` right as it scrolls and as it or a table in it changes its size. */
export function shadeHidden(box) {
  const mark = () => moreSides(box);
  box.addEventListener("scroll", mark, { passive: true });
  const sizes = new ResizeObserver(mark);
  [box, ...box.children].forEach((e) => sizes.observe(e));
}

/** T2899: where `plot` is in its page, for the tests: the page's size, the plot's top edge, T3670 its height, and the ids of the parts under it. */
export function placeOf(plot) {
  const { top, bottom } = plot.getBoundingClientRect();
  const at = window.scrollY;
  const parts = [...document.querySelectorAll("body > [id], #toolbar > [id]")].filter((p) => p !== plot);
  return {
    width: window.innerWidth,
    content: document.documentElement.scrollWidth,
    height: window.innerHeight,
    top: top + at,
    tall: bottom - top,
    under: parts.filter((p) => p.clientHeight > 0 && p.getBoundingClientRect().top >= bottom).map((p) => p.id),
    more: Object.fromEntries([...document.querySelectorAll(".sideways")].map((b) => [b.id, moreSides(b)])),
    first: Object.fromEntries([...document.querySelectorAll(".sideways")].map((b) => [b.id, firstAtFarRight(b)])),
  };
}

/** T2955, for the tests: how far the first column of the last table in `box` is from its left edge with the box at its far right. */
function firstAtFarRight(box) {
  const was = box.scrollLeft;
  box.scrollLeft = box.scrollWidth;
  moreSides(box);
  const cell = [...box.querySelectorAll("tr")].at(-1)?.firstElementChild;
  const left =
    cell === undefined ? 0 : Math.round(cell.getBoundingClientRect().left - box.getBoundingClientRect().left);
  box.scrollLeft = was;
  moreSides(box);
  return left;
}

/** Marks `marks` ({x, y}) on the plot, and nothing else, with dots of class `kind`: "mark" under the mouse, "chosen" by a click. */
export function markPoints(plot, marks, kind = "mark") {
  plot.querySelectorAll(`.${kind}`).forEach((m) => m.remove());
  for (const q of marks) {
    const dot = document.createElementNS("http://www.w3.org/2000/svg", "circle");
    dot.setAttribute("class", kind);
    dot.setAttribute("cx", q.x);
    dot.setAttribute("cy", q.y);
    dot.setAttribute("r", "4");
    plot.firstElementChild.append(dot);
  }
}

/**
 * Shows `lines` in the box beside the pixel `at` of `plot` and marks
 * `marks` ({x, y}) there; null lines hide it. Returns the lines.
 */
export function showTip(plot, at, lines, marks = []) {
  const tip = element("tip");
  markPoints(plot, lines === null ? [] : marks);
  tip.hidden = lines === null;
  if (lines === null) {
    return null;
  }
  tip.replaceChildren(
    ...lines.map((text) => {
      const row = document.createElement("div");
      row.textContent = text;
      return row;
    }),
  );
  const box = plot.getBoundingClientRect();
  const [w, h] = [tip.offsetWidth, tip.offsetHeight];
  const x = box.left + at.x + 14;
  tip.style.left = `${Math.max(4, x + w > window.innerWidth - 4 ? box.left + at.x - w - 14 : x)}px`;
  tip.style.top = `${Math.max(4, Math.min(box.top + at.y - h / 2, window.innerHeight - h - 4))}px`;
  return lines;
}

/**
 * Calls `show` with the point under the mouse as it moves over `plot` (-1 off
 * every point, T2887 on a note or while one is put or dragged, and T2910 while a zoom box is) and `pick`
 * on a click.
 */
export function follow(plot, under, show, pick) {
  const at = (e) => {
    if (e.target.closest(".note, .placing, .dragging, .zooming") !== null) {
      return -1;
    }
    const box = plot.getBoundingClientRect();
    return under(e.clientX - box.left, e.clientY - box.top);
  };
  plot.addEventListener("mousemove", (e) => show(at(e)));
  plot.addEventListener("mouseleave", () => show(-1));
  plot.addEventListener("click", (e) => pick(at(e)));
}
