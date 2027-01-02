// T3009: the stall curve panel's page: draws a run case's lift curve past
// stall (media/stall.js) with a state's numbers beside the mouse, a box for
// the angles solved, limits and notes.

import { nearest } from "./plot-frame.js";
import { Notes } from "./plot-notes.js";
import {
  answerShown,
  copyPicture,
  COPY_TITLE,
  follow,
  placeOf,
  pngOf,
  roomFor,
  showTip,
  themeColours,
  toolbar,
} from "./plot-page.js";
import { areaAt, boxLimits, Zoom } from "./plot-zoom.js";
import { renamedMessage } from "./renamed.js";
import {
  DRAGS,
  hasRoll,
  rollAxis,
  rolls,
  sinking,
  SPINS,
  stallAxes,
  stallCurve,
  stallFile,
  stallLines,
  stallSvg,
  stateAt,
  trimName,
} from "./stall.js";
import { typedAxis } from "./trefftz.js";

const vscode = acquireVsCodeApi();
const element = (id) => document.getElementById(id);
const [heading, note, plot, angles] = ["heading", "note", "plot", "angles"].map(element);
/** T3020: what the lower plot draws ("" none). */
const lower = element("lower");
/** T3451: the control that holds the pitching moment at zero in a second curve ("" none). */
const holder = element("held");
/** T3481: its stops in degrees; an empty box is none, and the program takes both or neither. */
const stops = [element("least"), element("most")];
/** T3058: the control with a line per deflection ("" none), and the deflections. */
const turned = element("turned");
const deflections = element("deflections");
/** The deflections of a control just picked. */
const DEFLECTIONS = "0,10,20";
/** T3456: the center of gravity's x ("" the run case's). */
const cg = element("cg");

/** T3751: the lift coefficient whose angle is looked for ("" none). */
const atCl = element("atCl");
/** T3813: the speeds whose angle is looked for ("" none). */
const atSpeed = element("atSpeed");

/** T3980: the drag of what has no strips, in the lower plot's drag and glide ("" none). */
const otherDrag = element("otherDrag");

/** T3466: whether the polars are carried on past their last angles. */
const extend = element("extend");
/** T3489: whether the largest lift is looked for between the angles. */
const refine = element("refine");
/** T4008: whether each angle's polars are read at the speed of its own glide. */
const ownSpeed = element("ownSpeed");

/** The page's state, kept over a reload. */
const saved = vscode.getState() ?? {};
let message = saved.message ?? null;
let limits = { x: "auto", y: "auto", roll: "auto", ...saved.limits };
let roll = saved.roll ?? "";
let curve = null;
let axes = null;
let size = null;
let points = [];
/** Where the plots' axes are and what they span (none: no plot). */
let areas = [];
const areaOf = (part) => areas.find((a) => a.part === part) ?? null;

const { buttons, add } = toolbar();
/** T3401: whether the lower plot draws what only `--autorotation` solves. */
const spun = () => Object.values(SPINS).includes(roll);
/** T3727: whether the lower plot draws what only `--induced-drag` solves. */
const dragged = () => Object.values(DRAGS).includes(roll);
/** Whether the lower plot draws what only `--damping` solves (T3060: Cm is there without it). */
const damped = () => roll !== "" && roll !== "Cm" && !roll.startsWith("trim(") && !spun() && !dragged();
/** Asks for the curve at the angles typed, after an edit of the files too. */
const again = () =>
  vscode.postMessage({
    type: "again",
    alphas: angles.value,
    damping: damped(),
    autorotation: spun(),
    inducedDrag: dragged(),
    speedPolar: sinking(roll),
    cmZero: holder.value,
    stops: stops.map((box) => box.value),
    turned: turned.value,
    deflections: deflections.value,
    cg: cg.value,
    atCl: atCl.value,
    atSpeed: atSpeed.value,
    otherDrag: otherDrag.value,
    extendPolars: extend.checked,
    refine: refine.checked,
    ownSpeed: ownSpeed.checked,
  });
add("options", "again", "Run again", "Solve the angles again, after an edit", again);
angles.addEventListener("change", again);
cg.addEventListener("change", again);
atCl.addEventListener("change", again);
atSpeed.addEventListener("change", again);
otherDrag.addEventListener("change", again);
extend.addEventListener("change", again);
refine.addEventListener("change", again);
ownSpeed.addEventListener("change", again);
stops.forEach((box) => box.addEventListener("change", again));
deflections.addEventListener("change", again);
turned.addEventListener("change", () => {
  if (deflections.value.trim() === "") {
    deflections.value = DEFLECTIONS;
  }
  again();
});
holder.addEventListener("change", () => {
  // Another control has stops of its own.
  stops.forEach((box) => (box.value = ""));
  // The lower plot goes with the curve whose deflections it draws.
  if (roll.startsWith("trim(")) {
    roll = holder.value === "" ? "" : trimName(holder.value);
    limits = { ...limits, roll: "auto" };
  }
  again();
});
/** Fills `box` with the controls that the case's model has and "nothing", `control` picked. */
function offer(box, control) {
  const names = [...new Set([...(message?.controls ?? []), ...(control === "" ? [] : [control])])];
  box.replaceChildren(
    ...["", ...names].map((name) => new Option(name === "" ? "nothing" : name, name, false, name === control)),
  );
}
/** T3058: the control with a line per deflection. */
function chooseTurned() {
  const { control = "", to = "" } = message?.turned ?? {};
  offer(turned, control);
  element("flaps").hidden = control === "";
  deflections.value = to;
}
/** T3058: what the program says of those lines alone, by the control. */
function turnedLines(plain) {
  const { control, to, error } = message?.turned ?? {};
  return programLines(error)
    .filter((line) => !plain.includes(line))
    .map((line) => (line.includes(control) ? line : `${control} ${to} deg: ${line}`));
}
/** T3451: the one that holds the moment. */
function chooseHolder() {
  const control = message?.held?.control ?? "";
  offer(holder, control);
  element("stops").hidden = control === "";
  stops.forEach((box, k) => (box.value = message?.held?.stops?.[k] ?? ""));
}
/** T3451: what the program says of the curve in trim alone, by its control. */
function heldLines(plain) {
  const { control, error } = message?.held ?? {};
  return programLines(error)
    .filter((line) => !plain.includes(line))
    .map((line) => `${control} holding Cm at 0: ${line}`);
}
/** T3550: the text and, for each address of a page in it, a link that opens it. */
const linked = (text) =>
  text.split(/(https:\/\/[^\s)]*[^\s).,;:])/).map((part, k) => {
    if (k % 2 === 0) {
      return part;
    }
    const link = document.createElement("a");
    [link.href, link.textContent] = [part, part];
    return link;
  });
const programLines = (error) =>
  (error ?? "")
    .split("\n")
    .map((line) => line.replace(/^volar stall: /, ""))
    .filter((line) => line !== "");
lower.addEventListener("change", () => {
  roll = lower.value;
  limits = { ...limits, roll: "auto" };
  // The curve on show has the roll damping or not, or was refused with it.
  const names = curve === null ? [] : rolls(curve);
  const [first] =
    [
      ["Clp", damped()],
      [SPINS.right, spun()],
      [DRAGS.sink, sinking(roll)],
      [DRAGS.drag, dragged()],
    ].find(([, asked]) => asked) ?? [];
  if (curve === null || (first !== undefined && !names.includes(first))) {
    again();
  } else {
    draw();
  }
});
/** What the lower plot draws of the curve on show, or null: also (T3401) where every roll dies out, as the program's words then say. */
const drawnRoll = () => (curve !== null && rolls(curve).includes(roll) && hasRoll(curve, roll) ? roll : null);
/** The lower plot's choices: none, the damping, a dropped wing's roll, and the controls that the curve has or had. */
function chooseLower() {
  const names = curve === null ? [] : rolls(curve);
  const trims = curve === null || curve.held === null ? null : trimName(curve.held.control);
  if (damped() && names.includes("Clp") && !names.includes(roll)) {
    roll = "Clp";
  }
  if (roll === SPINS.left && names.includes(SPINS.right) && !names.includes(roll)) {
    roll = SPINS.right;
  }
  // The left wing's is there to pick where it is another one than the right's.
  const sides = names.includes(SPINS.left);
  const words = {
    "": "lift only",
    Clp: "roll damping Clp",
    Cnp: "yaw of a roll Cnp",
    Clr: "roll of a yaw rate Clr",
    Cnr: "yaw damping Cnr",
    Cm: "pitching moment Cm",
    [SPINS.right]: `dropped ${sides ? "right " : ""}wing's roll p'b/2V`,
    [SPINS.left]: "dropped left wing's roll p'b/2V",
    [DRAGS.drag]: "drag CD",
    [DRAGS.glide]: "glide CL/CD",
    [DRAGS.sink]: "sink rate of the glide",
    [DRAGS.polar]: "speed polar of the glide",
    ...(trims === null ? {} : { [trims]: `${curve.held.control} that holds Cm at 0` }),
  };
  lower.replaceChildren(
    ...[...new Set(["", "Clp", SPINS.right, ...Object.values(DRAGS), ...(roll === "" ? [] : [roll]), ...names])].map(
      (name) => new Option(words[name] ?? name, name, false, name === roll),
    ),
  );
}
// T4010: the option that the program's warning names, one click away.
element("speeds").addEventListener("click", () => {
  ownSpeed.checked = true;
  again();
});
// T4021: the same where strips are past their polars' ends.
element("carry").addEventListener("click", () => {
  extend.checked = true;
  again();
});
element("polars").addEventListener("click", () => vscode.postMessage({ type: "polars" }));
const svgNow = () =>
  stallFile(curve, size, axes, { heading: message.heading, notes: notes.visible, roll: drawnRoll() }, themeColours());
add("options", "svg", "Save plot", "Save the plot as an SVG or PNG file", async () => {
  const svg = svgNow();
  vscode.postMessage({ type: "save", svg, png: await pngOf(svg) });
});
const copyButton = add("options", "copy", "Copy picture", COPY_TITLE, async () => {
  vscode.postMessage(await copyPicture(await pngOf(svgNow()), copyButton));
});
const notes = new Notes(
  plot,
  add,
  saved.notes,
  () => {
    keep();
    vscode.postMessage({ type: "notes", notes: notes.list });
  },
  // T3367: a note goes with its plot, one put before there were two with the lift's.
  ({ y, at }) => (at === undefined ? areaAt(areas, y * notes.size.height) : areaOf(at.part ?? "CL")),
);
const keep = () => vscode.setState({ message, limits, roll, notes: notes.all });
const boxes = { x: element("x"), y: element("y"), roll: element("roll") };
for (const [name, box] of Object.entries(boxes)) {
  box.addEventListener("change", () => {
    limits = { ...limits, [name]: box.value.trim() || "auto" };
    draw();
  });
}

/** The axes with the typed limits, and why one was refused. */
function limited() {
  const under = drawnRoll();
  const own = { ...stallAxes(curve), ...(under === null ? {} : { roll: rollAxis(curve, under) }) };
  const errors = [];
  const typed = Object.fromEntries(
    Object.entries(boxes).flatMap(([name, box]) => {
      if (own[name] === undefined) {
        return [];
      }
      const { axis, error } = typedAxis(own[name], limits[name]);
      box.value = limits[name];
      box.classList.toggle("bad", error !== null);
      box.title =
        error ??
        `auto (${own[name].min} ${own[name].max} ${own[name].step}), or a minimum, a maximum and a step; a box dragged over the plot sets them`;
      errors.push(...(error === null ? [] : [error]));
      return [[name, axis]];
    }),
  );
  return { typed, errors };
}

function draw() {
  showTip(plot, null, null);
  curve = message === null ? null : stallCurve(message.result, message.held?.result ?? null, message.turned ?? null);
  const ready = curve !== null;
  heading.textContent = message?.heading ?? "VOLAR: Show Stall Curve draws a run case's lift past stall here.";
  element("toolbar").hidden = message === null;
  angles.value = message?.alphas ?? "";
  cg.value = message?.cg ?? "";
  atCl.value = message?.atCl ?? "";
  atSpeed.value = message?.atSpeed ?? "";
  otherDrag.value = message?.otherDrag ?? "";
  element("other").hidden = !dragged();
  extend.checked = message?.extendPolars === true;
  refine.checked = message?.refine === true;
  ownSpeed.checked = message?.ownSpeed === true;
  chooseHolder();
  chooseTurned();
  chooseLower();
  element("roll-limits").hidden = drawnRoll() === null;
  ["svg", "copy"].forEach((key) => (buttons.get(`options/${key}`).hidden = !ready));
  element("limits").hidden = !ready;
  // Above the plot, for the text's height is part of what the plot leaves.
  const plain = programLines(message?.error);
  const words = [
    ...plain,
    ...heldLines(plain),
    ...turnedLines(plain),
    message?.stale === true ? "The file has unsaved changes: the curve is the saved file's." : "",
    message?.unlike ?? "",
  ]
    .filter((s) => s !== "")
    .join("\n");
  note.replaceChildren(...linked(words));
  note.hidden = words === "";
  // T3059: the side file that the model misses.
  const missing = message?.needsPolars ?? "";
  element("start").hidden = missing === "";
  element("polars").textContent = missing === "" ? "" : "New polars file";
  element("past").hidden = extend.checked || !words.includes("; for angles past a polar's end see ");
  element("slow").hidden = ownSpeed.checked || !words.includes(": --own-speed reads them ");
  points = [];
  areas = [];
  let errors = [];
  if (ready) {
    const l = limited();
    [axes, errors] = [l.typed, l.errors];
    size = roomFor(plot);
    const drawn = stallSvg(curve, size, axes, drawnRoll());
    plot.innerHTML = drawn.svg;
    ({ points, areas } = drawn);
  } else {
    plot.replaceChildren();
  }
  notes.show(ready ? `${message.uri}#${message.case}` : null);
  keep();
  const texts = (cls) => [...plot.querySelectorAll(cls)].map((t) => t.textContent);
  vscode.postMessage({
    type: "drawn",
    uri: message?.uri,
    case: message?.case,
    alphas: angles.value,
    damping: damped(),
    autorotation: spun(),
    inducedDrag: dragged(),
    speedPolar: sinking(roll),
    cmZero: holder.value,
    stops: stops.map((box) => box.value),
    turned: turned.value,
    deflections: deflections.value,
    flaps: (curve?.flaps ?? []).map(({ at, points }) => ({ deg: at.deg, states: points.map((p) => [p.alpha, p.CL]) })),
    flapTexts: texts(".flap-text"),
    stopLines: Math.max(0, plot.querySelectorAll("path.stop").length - 1),
    rings: plot.querySelectorAll("circle.peak").length,
    within: texts(".stops-text").join(""),
    cg: cg.value,
    atCl: atCl.value,
    atSpeed: atSpeed.value,
    otherDrag: otherDrag.value,
    carried: texts(".carried-text"),
    marks: plot.querySelectorAll("circle.carried").length,
    extendPolars: extend.checked,
    refine: refine.checked,
    ownSpeed: ownSpeed.checked,
    fines: plot.querySelectorAll("circle.fine").length,
    madeUp: plot.querySelectorAll("path.stall.made-up[d], path.held.made-up[d], path.flap.made-up[d]").length > 0,
    states: points
      .filter((p) => p.roll !== true && p.from !== true && p.faster !== true && p.held !== true && p.flap === undefined)
      .map((p) => [curve.points[p.state].alpha, curve.points[p.state].CL]),
    trimmed: points
      .filter((p) => p.held === true)
      .map(({ state }) => curve.held.points[state])
      .map((p) => [p.alpha, p.CL, p.trim.deg]),
    holders: [...holder.options].map((o) => o.value),
    roll: drawnRoll() ?? "",
    rolls: points
      .filter((p) => p.roll === true)
      .map((p) => [curve.points[p.state].alpha, curve.points[p.state].roll[roll]]),
    froms: points
      .filter((p) => p.from === true)
      .map((p) => [curve.points[p.state].alpha, curve.points[p.state].from[roll]]),
    choices: [...lower.options].map((o) => o.value),
    drives: plot.querySelectorAll(".drives").length,
    apart: plot.querySelectorAll(".apart").length,
    peak: texts(".peak-text").join(""),
    glide: texts(".glide-text").join(""),
    held: texts(".held-text").join(""),
    first: texts(".first-text").join("; "),
    onset: texts(".onset-text").join("; "),
    least: texts(".least-text").join(""),
    rolling: texts(".rolls-text").join("; "),
    title: heading.textContent,
    note: note.textContent,
    links: [...note.querySelectorAll("a")].map((a) => a.href),
    start: element("polars").textContent,
    offersSpeeds: !element("slow").hidden,
    offersCarrying: !element("past").hidden,
    limits,
    errors,
    notes: plot.querySelectorAll(".note").length,
    place: placeOf(plot),
  });
}

/** Shows the numbers of the state at point `k` beside it, or hides the box (k < 0). */
function show(k) {
  const p = points[k];
  return showTip(
    plot,
    p,
    p === undefined ? null : stallLines(stateAt(curve, p, p.roll === true ? drawnRoll() : null), drawnRoll()),
    p && [p],
  );
}
follow(
  plot,
  (x, y) => nearest(points, x, y),
  show,
  () => undefined,
);
const zoom = new Zoom(
  plot,
  (at, part) => (part === undefined ? areaAt(areas, at?.[1] ?? 0) : areaOf(part)),
  // T3367: a box over the lower plot sets its limits, and the angles of both.
  (l) => {
    limits = l === null ? { x: "auto", y: "auto", roll: "auto" } : { ...limits, ...l };
    draw();
  },
  (area, from, to) => {
    const l = boxLimits(area, from, to);
    // T3990: but the speed polar's are its own.
    if (l !== null && area.part === DRAGS.polar) {
      return { roll: l.y };
    }
    return l && { x: l.x, [area.part === "CL" ? "y" : "roll"]: l.y };
  },
);

window.addEventListener("message", ({ data: m }) => {
  if (m.type === "plot") {
    // Another file's or case's axes are its own.
    if (message !== null && (message.uri !== m.uri || message.case !== m.case)) {
      limits = { x: "auto", y: "auto", roll: "auto" };
    }
    message = m;
    draw();
  } else if (m.type === "renamed") {
    // T3503: the same plot under its file's new name.
    notes.rename(m.files);
    const named = renamedMessage(message, m.files);
    if (named === message) {
      keep();
    } else {
      message = named;
      draw();
    }
  } else if (m.type === "note") {
    // For tests: the mouse and the keys on the notes.
    notes.act(m);
    vscode.postMessage({ type: "acted", keys: document.hasFocus() });
  } else if (m.type === "zoom") {
    // For tests: the mouse on the plot.
    zoom.act(m);
    vscode.postMessage({ type: "acted", keys: document.hasFocus() });
  } else if (m.type === "press") {
    buttons.get(m.button)?.click();
  } else if (m.type === "type") {
    // For tests: a text typed in the angles or a limits box, or picked for the lower plot.
    const box = element(m.box);
    if (box.type === "checkbox") {
      box.checked = m.text !== "";
    } else {
      box.value = m.text;
    }
    box.dispatchEvent(new Event("change"));
  } else if (m.type === "polars") {
    element("polars").click();
  } else if (m.type === "speeds" || m.type === "carry") {
    element(m.type).click();
  } else if (m.type === "hover") {
    // For tests: the mouse on a state (from 0).
    vscode.postMessage({ type: "hovered", lines: show(points.findIndex((p) => p.state === m.state)) });
  }
});
window.addEventListener("resize", draw);
draw();
answerShown(plot, (m) => vscode.postMessage(m));
vscode.postMessage({ type: "ready" });
