// The 3D geometry panel's webview (T513): draws the scene built by
// geometry-scene.js with three.js, orbits and zooms with the mouse,
// highlights the model-tree selection, and reports back to the extension:
//
//   extension -> panel: {type: "geometry", geometry, selection}
//                       {type: "select", selection}   (a tree item; T2873: turn to it)
//                       {type: "run", uri, result, map}   (T138; T1638: the quantity is the panel's)
//                       {type: "range", text}   (T1623, as if typed in the range box)
//                       {type: "quantity", quantity}   (T1638, as if picked)
//                       {type: "hover", surface, panel}   (T1644, as if the mouse were over it)
//                       {type: "click", surface, panel}   (T1651, as if that panel were clicked)
//                       {type: "strip", surface, strip}   (T1657, a results row: outline it, turn to it)
//                       {type: "view", view}   (T1659, for tests: point the camera)
//                       {type: "show", item, on} or {type: "show", scale}   (T2847, as if set in the Show menu)
//                       {type: "show", survey}   (T2855, as if typed in the points box)
//                       {type: "survey", uri, text, answer}   (T2855: `volar/survey`'s, for a "survey" asked)
//                       {type: "animate", uri, run, mode, title, units}   (T1640: a run case of `volar modes --json`
//                       and its mode from 0; units: {length, time, velocity})
//                       {type: "mark", at}   (T1710: outline the panel of {surface, strip, vortex}, without vortex the strip, null: none)
//                       {type: "player", button}   (T1640, for tests: press a button of the animation's bar)
//                       {type: "save-frames"}   (T2866: send the animation's frames)
//                       {type: "lose-context", on}   (T3657, for tests: the graphics card drops the drawing, or is back)
//                       {type: "break-shader", on}   (T3656, for tests: the surfaces' shader no longer compiles)
//                       {type: "key", key}   (T1688, for tests: a key pressed on the view)
//   panel -> extension: {type: "ready"}
//                       {type: "drawn", uri, summary, renderer, error}
//                       {type: "refused", error}   (T3656: the graphics card refuses a shader of the drawing, whose
//                       part is missing; null once the drawing needs it no more)
//                       {type: "context", lost}   (T3657: the graphics card dropped the whole drawing; false: drawn again)
//                       {type: "selected", selection, highlighted}
//                       {type: "pick", selection, surface, strip, quantity}   (a click on a surface; T1651: its strip;
//                       T1696: the quantity coloured by)
//                       {type: "coloured", quantity, min, max, map, panels, range, rangeError, hatched}
//                       {type: "hovered", label}   (T1644, after a "hover" message)
//                       {type: "under", at}   (T2880: the mouse came on this strip {surface, strip}, or null: left it)
//                       {type: "marked", at, lines}   (T1710, after a "mark" message: how many lines are drawn)
//                       {type: "strip-shown", surface, strip, found, moved, target, distance}   (T1657, after a
//                       "strip" message; T1659: once the eased turn ends, with the camera's target; T1670: and distance)
//                       {type: "selection-shown", selection, found, moved, target, distance, lines}   (T2873, after a
//                       "select" message, once the eased turn ends; T2881: how many lines outline it)
//                       {type: "viewed", target}   (T1659, after a "view" message)
//                       {type: "items", shown, labels, scale, scaleError}   (T2847, the lines of each item shown)
//                       {type: "survey", text}   (T2855: asks for the flow at these points)
//                       {type: "picture", data, width, height}   (T2857: Save PNG's file, in base 64, and the drawing's size)
//                       {type: "animated", state, refused}   (T1640: the frame on show, five times a second while it
//                       plays; null once stopped; refused: that mode can't be animated)
//                       {type: "save-frames", case, mode, count}   (T2866: asks where to save an animation's frames)
//                       {type: "frame", data, width, height}   (T2866: one of them, as a "picture")
//                       {type: "frames", count, complete}   (T2866: that was the last; not complete: stopped before)
//                       {type: "turned", view, azimuth, elevation, target, distance}   (T1689, after a view key)
//
// Drag: orbit. Shift+drag or right drag: pan. Wheel: zoom. Double-click:
// frame the whole model again.

import * as THREE from "three";
import {
  buildScene,
  besideScale,
  MOST_BESIDE,
  roomFov,
  fittedView,
  frame,
  hiddenParts,
  highlighted,
  madeUpHatches,
  easedTargets,
  inView,
  isSelected,
  panelColours,
  panelLabel,
  seesLower,
  drawnQuads,
  panelOfTriangle,
  aboutZero,
  apartNotes,
  autoRange,
  changeTitle,
  panelChanges,
  panelValues,
  QUANTITIES,
  DCP_MAP,
  viewForKey,
  keyStep,
  steppedView,
  MAX_ELEVATION,
  KEYS_HELP,
  clampedDistance,
  clampedTarget,
  factorNotes,
  pressureNotes,
  stallNotes,
  legendTitle,
  restoredView,
  stripCentre,
  stripSize,
  stripOfPanel,
  stripOutline,
  sectionLabel,
  sectionLines,
  summary,
  toggledParts,
  anglesText,
  parsedAngles,
  pointCamera,
  triadAxes,
  VIEWS,
  viewStateOf,
  selectionBox,
  vortexOutline,
  zoomedDistance,
  overlaySvg,
  keptSelection,
  SHOW_NOTHING,
} from "./geometry-scene.js";
import { framePacer, glFence, playSteps } from "./frame-pacer.js";
import {
  defaultSurvey,
  hidingTriangles,
  ITEMS,
  itemLines,
  needsSurvey,
  partKey,
  parts,
  seen,
  surveyLabel,
} from "./geometry-items.js";
import { airplaneLines, endPoints } from "./animation.js";
import { Player, PLAYER_KEYS } from "./player.js";
import { copyPicture, COPY_TITLE, decoded, pageState } from "./plot-page.js";
import { Notes } from "./plot-notes.js";
import { renamedMessage } from "./renamed.js";
import { colourRange, flatLegendSvg, legendSvg, parseRange, rangeText } from "./legend.js";

const vscode = acquireVsCodeApi();
const status = document.getElementById("status");
const head = document.getElementById("head");

const COLORS = {
  surface: 0x4f8fd0,
  image: 0x7aa9da,
  empty: 0x909090,
  grid: 0x1f3f60,
  body: 0x909090,
  selected: 0xf0a030,
  selectedGrid: 0x804000,
  section: 0xc00060,
};

let renderer = null;
let rendererError = null;
try {
  renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.setPixelRatio(window.devicePixelRatio);
  document.body.appendChild(renderer.domElement);
} catch (e) {
  rendererError = String(e && e.message ? e.message : e);
  renderer = null;
}
/** T2966: the frames, drawn as fast as the graphics card finishes them. */
const frames =
  renderer === null
    ? null
    : framePacer(() => {
        renderer.render(scene3, camera);
        sayRefused();
      }, glFence(renderer.getContext()));
/** T3656: the shader programs that the graphics card refused, with its first word on each. */
const refusedPrograms = new Map();
if (renderer !== null) {
  renderer.debug.onShaderError = (gl, program, ...shaders) => {
    const logs = [...shaders.map((s) => gl.getShaderInfoLog(s)), gl.getProgramInfoLog(program)];
    const line = logs.map((l) => (l ?? "").trim().split("\n")[0]).find((l) => l !== "");
    refusedPrograms.set(program, line ?? "no reason given");
  };
}
/** Why a part of the drawing is missing, or null; and what `status` says besides. */
let refusal = null;
let drawnText = "";
let brokenShader = false; // for tests
/** T3657: whether the graphics card has dropped the drawing: after a reset of its driver, or a laptop's sleep. */
let contextLost = false;
if (renderer !== null) {
  // three.js, which listens first, asks for the context back and starts anew on it.
  const lost = (on) => () => {
    contextLost = on;
    refusedPrograms.clear();
    showStatus();
    if (!on) {
      render(true);
    }
    vscode.postMessage({ type: "context", lost: on });
  };
  renderer.domElement.addEventListener("webglcontextlost", lost(true));
  renderer.domElement.addEventListener("webglcontextrestored", lost(false));
}
/** For tests: what loses the context and brings it back. A lost one no longer gives it. */
const contextSwitch = renderer?.getContext().getExtension("WEBGL_lose_context") ?? null;
/** The drawing's size, as "width height". */
let drawnSize = "";

const scene3 = new THREE.Scene();
// T1640: the airplane with the lines on it, which a mode's animation moves,
// and its outline in the steady motion meanwhile.
const airplane = new THREE.Group();
airplane.matrixAutoUpdate = false;
const steady = new THREE.Group();
steady.matrixAutoUpdate = false;
steady.visible = false;
scene3.add(airplane, steady);
const FOV = 40; // degrees, top to bottom
// T2856: with perspective and, as AVL draws by default, without.
const cameras = { with: new THREE.PerspectiveCamera(), without: new THREE.OrthographicCamera() };
let camera = cameras.without;
scene3.add(new THREE.AmbientLight(0xffffff, 0.9));
const light = new THREE.DirectionalLight(0xffffff, 0.6);
scene3.add(light);

let model = null;
let current = null; // {scene, objects: [{kind, item, mesh, lines}]}
let selection = null;
let run = null; // T138: {uri, result, map}; T2837: and notes, which run it is; T2905: and other, {label, result} of the run compared with it, or null
let geometryAnswer = null;
// T1623: the legend's range setting (parseRange), kept in the state.
let range = { mode: "auto" };
let rangeError = null;
// T1638: the strip quantity the panel colours by (QUANTITIES), kept in the state.
let quantity = "cl";
// T2905: colour by the change from the compared run while there is one; its colour range is its own.
let change = false;
let changeRange = { mode: "auto" };
// T2847: the Show menu's items and the loading arrows' scale, kept in the state.
let show = { ...SHOW_NOTHING };
let hidden = new Set(); // T2853: the `partKey`s of the parts not drawn
let hatched = null; // T3701: the run whose strips on made-up polars are hatched
let hatches = null; // and the lines
let itemsAnswer = null; // the `volar/geometryItems` answer
let survey = null; // T2855: the flow at the points of `show.survey` for the run, or null
let surveyError = null;
let forces = null; // T2694: the run's result with each vortex's force, or null
let forcesError = null;
let itemParts = []; // the items' lines in the scene
let picked = null; // T3206: the picked section's label, {text, at}
let labels = []; // itemLines' numbers, on points of the model
const view = { target: [0, 0, 0], distance: 5, ...VIEWS.iso };
// T131: after a reload, keep the camera and selection this panel last had.
const saved = restoredView(vscode.getState());
if (saved !== null) {
  Object.assign(view, saved.view);
  model = { uri: saved.uri };
  selection = saved.selection;
  range = saved.range;
  quantity = saved.quantity;
  show = saved.show;
  change = saved.change.on;
  changeRange = saved.change.range;
}

/** T2889: the notes typed on each file's view, in a layer over the drawing. */
const noteLayer = document.getElementById("notes");
const notes = new Notes(
  noteLayer,
  (_group, _key, label, title, press) => {
    const b = document.createElement("button");
    b.title = title.replace("on the plot", "on the view");
    b.append(label);
    b.addEventListener("click", press);
    document.getElementById("keys").before(b);
    return b;
  },
  vscode.getState()?.notes,
  () => {
    keepState();
    vscode.postMessage({ type: "notes", notes: notes.list });
  },
);
const keepState = () =>
  vscode.setState({
    ...viewStateOf(model.uri, view, selection, range, quantity, show, { on: change, range: changeRange }),
    notes: notes.all,
  });

/** Lays the notes' layer over the drawing, `w` by `h` pixels, for the file shown. */
let laid = "";
function layNotes(w, h) {
  const now = `${w} ${h} ${model?.uri}`;
  if (now !== laid) {
    laid = now;
    noteLayer.innerHTML = `<svg xmlns="http://www.w3.org/2000/svg" id="note-layer" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"></svg>`;
    notes.show(model?.uri ?? null);
  }
}

function background() {
  const css = getComputedStyle(document.body).getPropertyValue("--vscode-editor-background").trim();
  return css === "" ? 0x1e1e1e : new THREE.Color(css);
}
scene3.background = new THREE.Color(background());

function placeCamera() {
  const { w, h } = area();
  camera = show.perspective ? cameras.with : cameras.without;
  // The target stays near the model: the loading's arrows and trailing legs reach some sizes past it.
  const { beside, under } = besides();
  pointCamera(camera, view, FOV, w / h, 100 * (framedAt ?? view.distance), beside, under);
  light.position.copy(camera.position);
}

const ANGLES_TITLE = "AVL's V: the observer's azimuth (0: from ahead) and elevation, in degrees";
const ANGLES_ERROR = "Two angles in degrees, such as -45 20 (elevation -90 to 90)";

/** T2856: the angles and the perspective in the Show menu, but for a box being typed in. */
function showCamera() {
  perspectiveBox.checked = show.perspective;
  if (document.activeElement !== anglesBox) {
    anglesError = null;
    anglesBox.value = anglesText(view);
  }
  anglesBox.classList.toggle("bad", anglesError !== null);
  anglesBox.title = anglesError ?? ANGLES_TITLE;
}

/** T2859: the distance `fit` last left, which the zoom's limits are about; null before it (a restored camera). */
let fitDistance = null;

/** T2834: the distance that framed the drawn model at the panel's last size, or null without one. */
let framedAt = null;

/** T2834: the drawing area's size below the heading. */
function area() {
  return { w: window.innerWidth, h: Math.max(window.innerHeight - head.offsetHeight, 1) };
}

/** T3876: the pixels at the right edge that the colour scale takes: its width, and 8 on either side. */
let scaleWidth = 0;
/** T3942: those at the lower edge that a flat one takes instead. */
let scaleHeight = 0;

/**
 * T3876: the parts of the width and (T3942) of the height that the colour scale
 * takes, how wide the drawing's room is by 1 high, and the field of view of its height.
 */
function besides() {
  const { w, h } = area();
  const beside = besideScale(scaleWidth, w);
  const under = besideScale(scaleHeight, h);
  return { beside, under, aspect: ((1 - beside) * w) / ((1 - under) * h), fov: roomFov(FOV, under) };
}

/** The whole model of `bounds` framed in the panel as it is now (T2834: also a narrow one). */
function framed(bounds) {
  const { fov, aspect } = besides();
  return frame(bounds, fov, aspect);
}

/** The toolbar's height the drawing was last fitted under. */
let headHeight = head.offsetHeight;
/** The size of the drawing area that the colour scale was last drawn for. */
let scaleArea = null;
/** What the colour scale shows, or null without colours. */
let scaleShown = null;

/** Shows the state as it is now; `atOnce` draws the picture before this returns. */
function render(atOnce = false) {
  // T2859: a run's controls can make the toolbar a line higher, which leaves the drawing less room.
  if (head.offsetHeight !== headHeight) {
    headHeight = head.offsetHeight;
    keepFraming();
  }
  if (scaleArea !== null && JSON.stringify(area()) !== scaleArea) {
    drawScale();
  }
  // T1714: keys, the wheel and a restored state zoom only so far from the framed model.
  if (current !== null && current.scene !== null) {
    view.distance = clampedDistance(view.distance, fitDistance ?? framed(current.scene.bounds).distance);
    // T1715: and a pan moves the target only so far from it.
    if (!player.left) {
      view.target = clampedTarget(view.target, current.scene.bounds);
    }
  }
  if (model !== null) {
    keepState();
  }
  showCamera();
  if (renderer === null) {
    drawTriad();
    return;
  }
  const { w, h } = area();
  document.body.style.setProperty("--head", `${head.offsetHeight}px`);
  // Setting the size empties the drawing, so only a new one, drawn at once.
  const resized = drawnSize !== `${w} ${h}`;
  if (resized) {
    drawnSize = `${w} ${h}`;
    renderer.setSize(w, h);
  }
  layNotes(w, h);
  drawTriad();
  placeCamera();
  dashSteady(h);
  // What is where, for the labels and the mouse before the frame is drawn.
  scene3.updateMatrixWorld();
  camera.updateMatrixWorld();
  if (atOnce || resized || player.saving) {
    frames.now();
  } else {
    frames.soon();
  }
  placeLabels(w, h);
}

/** T2847: the items' colours: AVL's names in the theme's colours. */
function itemColour(name) {
  const css = getComputedStyle(document.body);
  const of = (key) => css.getPropertyValue(`--vscode-${key}`).trim();
  const theme = {
    text: of("editor-foreground"),
    magenta: of("terminal-ansiMagenta"),
    cyan: of("terminal-ansiCyan"),
    darkgreen: of("terminal-ansiGreen"),
  };
  const plain = { text: "#808080", magenta: "#c040c0", cyan: "#20a0b0", darkgreen: "#107010", orange: "#e08020" };
  return new THREE.Color(theme[name] || of(`charts-${name}`) || plain[name] || name);
}

/** T2847: draws the Show menu's items again. */
function drawItems() {
  for (const part of itemParts) {
    part.removeFromParent();
    part.geometry.dispose();
    part.material.dispose();
  }
  itemParts = [];
  labels = [];
  const result = run !== null && model !== null && run.uri === model.uri ? run.result : null;
  const shown = {};
  const flow = needsSurvey(show.items) ? survey : null;
  for (const id of show.items) {
    const from = ITEMS[id].solve === true && result !== null ? forces : result;
    const { groups, numbers } = itemLines(id, geometryAnswer, itemsAnswer, from, show.scales[id], hidden, flow);
    shown[id] = groups.length > 0 ? groups.reduce((n, g) => n + g.segments.length, 0) : numbers.length;
    for (const { colour, segments } of groups.filter((g) => g.segments.length > 0)) {
      const lines = new THREE.LineSegments(
        geometryOf(segments.flat(2)),
        new THREE.LineBasicMaterial({ color: itemColour(colour) }),
      );
      itemParts.push(lines);
      (ITEMS[id].still === true ? scene3 : airplane).add(lines);
    }
    const still = ITEMS[id].still === true;
    labels.push(...numbers.map((n) => ({ ...n, still, colour: itemColour(n.colour).getStyle() })));
  }
  // The larger numbers over the smaller ones.
  labels.sort((a, b) => a.size - b.size);
  for (const [id, box] of showBoxes) {
    const without =
      ITEMS[id].survey === true || ITEMS[id].solve === true
        ? result === null
        : ITEMS[id].run === true && itemLines(id, geometryAnswer, itemsAnswer, result).groups.length === 0;
    // T2854: no box for the bodies' item of a model without bodies.
    box.parentElement.hidden = ITEMS[id].bodies === true && !(geometryAnswer?.bodies?.length > 0);
    box.checked = show.items.includes(id);
    box.parentElement.classList.toggle("without", without);
    box.parentElement.title = without ? "Shown after a run of this file" : "";
  }
  showButton.hidden = itemsAnswer === null;
  vscode.postMessage({ type: "items", shown, labels: labels.length, scales: show.scales, scaleError: Object.values(scaleErrors).find((e) => e !== null) ?? null, hidden: [...hidden], perspective: show.perspective, angles: anglesText(view), anglesError, survey: show.survey, surveyError, forcesError });
}

/** T2855: asks for the flow at the points box's points when it is shown and the file has a run. */
function askSurvey() {
  if (document.activeElement !== surveyBox) {
    surveyBox.value = show.survey;
  }
  const matches = run !== null && model !== null && run.uri === model.uri;
  if (!matches || !needsSurvey(show.items) || itemsAnswer?.status !== "loaded") {
    return;
  }
  if (show.survey.trim() === "") {
    show = { ...show, survey: defaultSurvey(itemsAnswer) };
    surveyBox.value = show.survey;
  }
  vscode.postMessage({ type: "survey", text: show.survey });
}

/** T2694: asks for the vortex forces when they are shown and the file has a run; the last run's go. */
function askForces() {
  forces = null;
  takeForcesError(null);
  if (run !== null && model !== null && run.uri === model.uri && show.items.includes("forces")) {
    vscode.postMessage({ type: "forces" });
  }
}

function takeForcesError(error) {
  forcesError = error;
  forcesNote.textContent = error ?? "";
}

/** T2694: the run with its forces, or why there is none. */
function takeForces(answer) {
  forces = answer?.ok === true ? answer.result : null;
  takeForcesError(forces === null ? (answer?.error ?? "The language server gave no answer") : null);
  drawItems();
  render();
}

/** T2855: the flow asked for, or why there is none. */
function takeSurvey(answer) {
  survey = answer?.ok === true ? answer.result : null;
  surveyError = survey === null ? (answer?.error ?? "The language server gave no answer") : null;
  surveyBox.classList.toggle("bad", surveyError !== null);
  surveyNote.textContent = surveyError ?? "";
  // The points are part of the drawing: a camera that framed it all frames them too.
  if (current !== null && current.scene !== null && JSON.stringify(view) === fitted) {
    fit();
  }
  drawItems();
  render();
}

function applySurvey(text) {
  show = { ...show, survey: text };
  survey = null;
  askSurvey();
  drawItems();
  render();
}

/** T2847: puts the labels on their points as the camera sees them, but those behind a surface (T2852). */
function placeLabels(w, h) {
  const project = (at) => {
    const p = new THREE.Vector3(...at).project(camera);
    // Behind the camera or past the far plane: no place, and it hides nothing.
    return p.z < -1 || p.z > 1 ? [NaN, NaN, NaN] : [p.x, p.y, -p.z];
  };
  // T1640: a number on the airplane is where the animation has moved it.
  const moved = (at) => project(new THREE.Vector3(...at).applyMatrix4(airplane.matrix).toArray());
  const triangles = labels.length > 0 ? hidingTriangles(geometryAnswer, moved, hidden) : [];
  // T3206: the picked section's label, like its line, shows through surfaces.
  const colour = getComputedStyle(document.body).color;
  const all = picked === null ? labels : [...labels, { ...picked, colour, size: 1.2, strip: null, dy: -7 }];
  document.getElementById("labels").replaceChildren(
    ...all.flatMap(({ text, at, colour, size, strip, still, dy = 0 }) => {
      const p = still ? project(at) : moved(at);
      if (Number.isNaN(p[0]) || (strip !== null && !seen(p, strip, triangles))) {
        return [];
      }
      const t = document.createElementNS("http://www.w3.org/2000/svg", "text");
      t.setAttribute("x", String(((p[0] + 1) / 2) * w));
      t.setAttribute("y", String(((1 - p[1]) / 2) * h + dy));
      t.setAttribute("fill", colour);
      t.setAttribute("font-size", String(11 * size ** 0.6));
      t.textContent = text;
      return [t];
    }),
  );
}

function geometryOf(flat) {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.Float32BufferAttribute(flat, 3));
  return g;
}

function clear() {
  if (current === null) {
    return;
  }
  for (const o of current.objects) {
    for (const part of [o.mesh, o.lines]) {
      if (part) {
        part.removeFromParent();
        part.geometry.dispose();
        part.material.dispose();
      }
    }
  }
  current = null;
}

function paint() {
  if (current === null) {
    return;
  }
  for (const o of current.objects) {
    const on = isSelected(selection, o.kind, o.item);
    if (o.mesh) {
      const plain = o.item.empty ? COLORS.empty : o.item.image ? COLORS.image : COLORS.surface;
      o.mesh.material.color.setHex(on ? COLORS.selected : o.mesh.material.vertexColors ? 0xffffff : plain);
      o.mesh.material.opacity = selection === null || on ? 0.85 : 0.35;
    }
    if (o.lines) {
      const base = o.kind === "body" ? COLORS.body : COLORS.grid;
      o.lines.material.color.setHex(on ? (o.kind === "body" ? COLORS.selected : COLORS.selectedGrid) : base);
    }
  }
}

/**
 * T3649: with TWO_SIDES defined, a material takes the colours of the attribute
 * `colorBack` where the camera sees the back of a triangle. (three.js draws the
 * backs in a pass of their own, FLIP_SIDED, in which they count as fronts.)
 */
function twoSided(shader) {
  if (brokenShader) {
    shader.fragmentShader = `#error broken for a test\n${shader.fragmentShader}`;
  }
  const varying = "#ifdef TWO_SIDES\nvarying vec3 vColorBack;\n#endif\n";
  shader.vertexShader =
    `#ifdef TWO_SIDES\nattribute vec3 colorBack;\n#endif\n${varying}` +
    shader.vertexShader.replace(
      "#include <color_vertex>",
      "#include <color_vertex>\n#ifdef TWO_SIDES\nvColorBack = colorBack;\n#endif",
    );
  shader.fragmentShader =
    varying +
    shader.fragmentShader.replace(
      "#include <color_fragment>",
      `#ifdef TWO_SIDES
      bool frontSeen = gl_FrontFacing;
      #ifdef FLIP_SIDED
      frontSeen = !frontSeen;
      #endif
      diffuseColor.rgb *= frontSeen ? vColor.rgb : vColorBack;
      #else
      #include <color_fragment>
      #endif`,
    );
}

/** The line above the drawing: what is drawn, and what is missing of it. */
function showStatus() {
  const missing = contextLost
    ? " The graphics card dropped the drawing, which returns once the card does."
    : refusal === null
      ? ""
      : ` Part of the drawing is missing: the graphics card refused it (${refusal}).`;
  status.textContent = drawnText + missing;
}

/** T3656: says so while the drawing needs a shader that the graphics card refused. */
function sayRefused() {
  let error = null;
  if (refusedPrograms.size > 0) {
    // The program each material was last drawn with: three.js keeps its earlier ones too.
    scene3.traverseVisible((o) => {
      const program = o.material && renderer.properties.get(o.material).currentProgram?.program;
      error ??= refusedPrograms.get(program) ?? null;
    });
  }
  if (error !== refusal) {
    refusal = error;
    showStatus();
    vscode.postMessage({ type: "refused", error });
  }
}

function draw(geometry, keepView) {
  // T1640: a mode is the drawn model's: another's stops, the same one's goes on.
  if (player.on && !(keepView && JSON.stringify(geometry) === JSON.stringify(geometryAnswer))) {
    player.stop();
  }
  clear();
  geometryAnswer = geometry;
  const scene = buildScene(geometry);
  const objects = [];
  if (scene !== null) {
    for (const [index, s] of scene.surfaces.entries()) {
      const mesh = new THREE.Mesh(
        geometryOf(s.triangles),
        // T2847: pushed back a little, so that lines on the surface show.
        new THREE.MeshLambertMaterial({
          side: THREE.DoubleSide,
          transparent: true,
          opacity: 0.85,
          polygonOffset: true,
          polygonOffsetFactor: 1,
          polygonOffsetUnits: 1,
        }),
      );
      mesh.material.onBeforeCompile = twoSided;
      mesh.material.customProgramCacheKey = () => `two-sided ${brokenShader}`;
      mesh.geometry.computeVertexNormals();
      mesh.userData = { kind: "surface", source: s.source, surface: index };
      const lines = new THREE.LineSegments(geometryOf(s.grid), new THREE.LineBasicMaterial());
      airplane.add(mesh, lines);
      objects.push({ kind: "surface", item: s, mesh, lines });
    }
    for (const b of scene.bodies) {
      const lines = new THREE.LineSegments(geometryOf(b.lines), new THREE.LineBasicMaterial());
      airplane.add(lines);
      objects.push({ kind: "body", item: b, mesh: null, lines });
    }
  }
  current = { scene, objects };
  framedAt = scene === null ? null : framed(scene.bounds).distance;
  colourSurfaces(false);
  hideParts();
  if (scene !== null && !keepView) {
    fit();
  }
  drawItems();
  // T1687: a strip the new geometry lacks is no longer selected, and the
  // hover outline (drawn on the old geometry) goes.
  selection = keptSelection(geometry, selection);
  outlineHover(null);
  outlineSelection();
  paint();
  const s = summary(scene);
  drawnText =
    scene === null
      ? "No geometry."
      : scene.status === "error"
        ? `Not drawn: ${scene.error}`
        : `${s.sources} ${s.sources === 1 ? "surface" : "surfaces"} (${s.surfaces} with images), ${s.panels} panels, ${s.bodies} ${s.bodies === 1 ? "body" : "bodies"}` +
          (renderer === null ? ` (3D view unavailable: ${rendererError})` : "");
  showStatus();
  render();
  vscode.postMessage({ type: "drawn", uri: model?.uri ?? "", summary: s, renderer: renderer === null ? "none" : "webgl", error: rendererError });
}

/**
 * T138: colour each surface's panels by the run's strip quantity, with the
 * legend; plain colours when there is no run or it doesn't match.
 */
function colourSurfaces(report) {
  const legend = document.getElementById("legend");
  const matches = run !== null && model !== null && run.uri === model.uri;
  const own = matches ? panelValues(geometryAnswer, run.result, quantity) : null;
  // T2905: the change from the compared run, white where there is none.
  const other = matches ? run.other : null;
  const changes = other === null ? null : panelChanges(geometryAnswer, run.result, other.result, quantity);
  const changed = change && changes !== null;
  const data = changed ? changes : own;
  // T1623: the range the user set (auto: the data's own; T1691: symmetric
  // about zero for Delta Cp and the pressures, on their own map).
  const signed = changed || aboutZero(quantity);
  const picked = changed ? changeRange : range;
  const auto = () => (changed ? { mode: "symmetric" } : autoRange(quantity, data.max));
  const setting = data !== null && picked.mode === "auto" ? auto() : picked;
  const map = signed ? DCP_MAP : run?.map;
  const values = data === null ? null : { ...data, ...colourRange(data.min, data.max, setting) };
  // T1691: the picker stays while the run matches, so a quantity the run
  // lacks can be changed back.
  const pickable = matches && panelValues(geometryAnswer, run.result, "cl") !== null;
  // T2940: M - Mcr can't be picked for a run at Mach 0, nor Delta Cp or the pressures for one without them.
  for (const o of quantityBox.options) {
    o.disabled = pickable && panelValues(geometryAnswer, run.result, o.value) === null;
  }
  let panels = 0;
  if (current !== null) {
    current.objects
      .filter((o) => o.mesh)
      .forEach((o, i) => {
        const g = o.mesh.geometry;
        if (values === null || o.item.empty) {
          g.deleteAttribute("color");
          o.mesh.material.vertexColors = false;
        } else {
          const s = geometryAnswer.surfaces[i];
          const colours = (of) =>
            new THREE.Float32BufferAttribute(panelColours(s.panels, of[i], map, values.min, values.max), 3);
          // T3649: a triangle's front is the lower side (seesLower).
          g.setAttribute("color", colours(values.lower ?? values.values));
          if (values.lower !== undefined) {
            g.setAttribute("colorBack", colours(values.values));
          }
          o.mesh.material.vertexColors = true;
          panels += s.panels.length;
        }
        o.mesh.material.defines = values?.lower === undefined || o.item.empty ? {} : { TWO_SIDES: "" };
        o.mesh.material.needsUpdate = true;
      });
  }
  hatched = values !== null && quantity === "stall" && !changed ? run.result : null;
  hatchMadeUp();
  legend.hidden = values === null;
  rangeBox.hidden = values === null;
  quantityBox.hidden = !pickable;
  changeButton.hidden = changes === null;
  changeButton.setAttribute("aria-pressed", String(changed));
  if (rangeError === null) {
    rangeBox.value = rangeText(picked);
  }
  const notes =
    values === null
      ? []
      : [
          ...run.notes,
          ...factorNotes(quantity, run.result, changed ? other.result : undefined),
          ...pressureNotes(quantity, own),
          ...stallNotes(quantity, own, run.result),
          ...(changed ? [`Change from ${other.label}`, ...apartNotes(changes.apart)] : []),
        ];
  const title = changed ? changeTitle(quantity) : legendTitle(quantity);
  scaleShown = values === null ? null : { title, min: values.min, max: values.max, map, notes };
  drawScale();
  document.body.classList.toggle("scaled", values !== null);
  if (report) {
    vscode.postMessage({
      type: "coloured",
      quantity: values === null ? null : quantity,
      min: values === null ? null : values.min,
      max: values === null ? null : values.max,
      map: values === null ? null : map,
      panels,
      range: rangeText(picked),
      rangeError,
      notes,
      hatched: hatches === null ? 0 : hatches.userData.strips,
      change: changed,
      comparable: changes !== null,
    });
  }
}

/** T3701: hatches the strips on made-up polars of the surfaces drawn, while the colours are the angles past stall. */
function hatchMadeUp() {
  if (hatches !== null) {
    hatches.removeFromParent();
    hatches.geometry.dispose();
    hatches.material.dispose();
    hatches = null;
  }
  const { strips, lines } = madeUpHatches(geometryAnswer, hatched, (n) => hidden.has(partKey("surface", n)));
  if (strips > 0) {
    hatches = new THREE.LineSegments(geometryOf(lines), new THREE.LineBasicMaterial({ color: 0x202020 }));
    hatches.userData = { strips };
    airplane.add(hatches);
  }
}

/** T2865: the colour scale, no higher than the panel: 8 pixels stay free around it. */
function drawScale() {
  const { w, h } = area();
  scaleArea = JSON.stringify({ w, h });
  const legend = document.getElementById("legend");
  const shape = document.body.classList;
  shape.remove("flat");
  legend.innerHTML = scaleShown === null ? "" : legendSvg({ ...scaleShown, room: h - 16 });
  // T3876: the drawing makes room for it, and takes that back once it goes.
  let [wide, high] = [legend.offsetWidth === 0 ? 0 : legend.offsetWidth + 16, 0];
  // T3942: in a panel too narrow for that it lies under the drawing, if that leaves the drawing enough.
  if (wide > 0 && besideScale(wide, w) === 0) {
    const upright = legend.innerHTML;
    legend.innerHTML = flatLegendSvg({ ...scaleShown, width: w - 16, room: MOST_BESIDE * h - 16 });
    shape.add("flat");
    [wide, high] = [0, legend.offsetHeight + 16];
    if (besideScale(high, h) === 0) {
      legend.innerHTML = upright;
      shape.remove("flat");
      high = 0;
    }
  }
  document.body.style.setProperty("--under", `${high}px`);
  if (wide !== scaleWidth || high !== scaleHeight) {
    [scaleWidth, scaleHeight] = [wide, high];
    keepFraming();
  }
}

/** T138: the orientation triad, turned with the camera. */
function drawTriad() {
  const svg = document.getElementById("triad");
  const axes = triadAxes(view.azimuth, view.elevation);
  const colours = { x: "#e05050", y: "#50b050", z: "#5080e0" };
  svg.innerHTML = ["x", "y", "z"]
    .map((k) => {
      const [dx, dy] = axes[k];
      const x = (dx * 30).toFixed(1);
      const y = (-dy * 30).toFixed(1);
      return (
        `<line x1="0" y1="0" x2="${x}" y2="${y}" stroke="${colours[k]}" stroke-width="2"/>` +
        `<text x="${(dx * 38).toFixed(1)}" y="${(-dy * 38).toFixed(1)}" fill="currentColor" text-anchor="middle" dominant-baseline="middle">${k}</text>`
      );
    })
    .join("");
}

// T1623: the range box: "auto", "symmetric" or "min max"; Enter or
// leaving the box applies it, a bad entry is marked and changes nothing.
const rangeBox = document.getElementById("range");
rangeBox.value = rangeText(range);

function applyRange(text) {
  const r = parseRange(text);
  rangeError = r.error ?? null;
  rangeBox.classList.toggle("bad", rangeError !== null);
  rangeBox.title = rangeError ?? "Colour range: auto, symmetric, or the min and max";
  if (rangeError === null && changeButton.getAttribute("aria-pressed") === "true") {
    changeRange = r;
  } else if (rangeError === null) {
    range = r;
  }
  colourSurfaces(true);
  paint();
  render();
}

rangeBox.addEventListener("change", () => applyRange(rangeBox.value));

// T1638: the quantity picker recolours without a re-run.
const quantityBox = document.getElementById("quantity");
for (const [key, label] of Object.entries(QUANTITIES)) {
  const o = document.createElement("option");
  o.value = key;
  o.textContent = label;
  quantityBox.append(o);
}
quantityBox.value = quantity;

function applyQuantity(q) {
  if (Object.hasOwn(QUANTITIES, q)) {
    quantity = q;
  }
  quantityBox.value = quantity;
  colourSurfaces(true);
  paint();
  render();
}

quantityBox.addEventListener("change", () => applyQuantity(quantityBox.value));

// T2905: the Change button, there while the results panel compares the run with another.
const changeButton = document.getElementById("change");
changeButton.addEventListener("click", () => {
  change = !change;
  // A range refused was typed for the other colours.
  rangeError = null;
  rangeBox.classList.remove("bad");
  colourSurfaces(true);
  paint();
  render();
});

// T2847: the Show menu: a tick box per item of AVL's geometry plot, and the
// scales of its arrows (T2886).
const showButton = document.getElementById("show");
const showMenu = document.getElementById("show-menu");
/** The scale boxes by their items, and why the last scale typed in each was refused. */
const scaleBoxes = {};
const scaleErrors = {};
const scaleTitle = (id) => scaleErrors[id] ?? `1 is AVL's length: ${ITEMS[id].scale.length}`;
const surveyBox = document.createElement("input");
const surveyNote = document.createElement("div");
const forcesNote = document.createElement("div");
const SURVEY_TITLE =
  "The points, apart by ;\nX,Y,Z: a point\nX,Y,Z:X,Y,Z:N: a line of N\nP1:P2:P3:P4:N:M: a grid with these corners\nor a file with x y z on each line";
const showBoxes = new Map(
  Object.entries(ITEMS).map(([id, { label, scale }]) => {
    const row = document.createElement("label");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.addEventListener("change", () => showItem(id, box.checked));
    row.append(box, ` ${label}`);
    showMenu.append(row);
    if (scale !== undefined) {
      const row = document.createElement("label");
      const box = document.createElement("input");
      box.className = "scale";
      box.value = String(show.scales[id]);
      box.title = scaleTitle(id);
      box.addEventListener("change", () => applyScale(id, box.value));
      scaleBoxes[id] = box;
      row.append(`${scale.label} `, box);
      row.className = "sub";
      showMenu.append(row);
    }
    if (id === "forces") {
      forcesNote.className = "sub error";
      showMenu.append(forcesNote);
    }
    if (id === "flow") {
      const points = document.createElement("label");
      surveyBox.id = "survey";
      surveyBox.title = SURVEY_TITLE;
      surveyBox.value = show.survey;
      surveyBox.addEventListener("change", () => applySurvey(surveyBox.value));
      points.append("At points ", surveyBox);
      points.className = "sub";
      surveyNote.className = "sub error";
      showMenu.append(points, surveyNote);
    }
    return [id, box];
  }),
);

// T2856: the camera: AVL's azimuth and elevation, and the perspective.
const anglesBox = document.createElement("input");
let anglesError = null;
const perspectiveBox = document.createElement("input");
{
  const angles = document.createElement("label");
  anglesBox.id = "angles";
  anglesBox.addEventListener("change", () => applyAngles(anglesBox.value));
  angles.append("Azimuth, elevation ", anglesBox);
  const perspective = document.createElement("label");
  perspectiveBox.type = "checkbox";
  perspectiveBox.addEventListener("change", () => showPerspective(perspectiveBox.checked));
  perspective.append(perspectiveBox, " Perspective");
  const title = document.createElement("div");
  title.className = "title";
  title.append("View");
  showMenu.append(title, angles, perspective);
}

function applyAngles(text) {
  const angles = parsedAngles(text);
  anglesError = angles === null ? ANGLES_ERROR : null;
  if (angles !== null) {
    lookFrom(angles);
  }
  drawItems();
  render();
  anglesError = angles === null ? ANGLES_ERROR : null;
  anglesBox.value = angles === null ? text : anglesText(view);
  anglesBox.classList.toggle("bad", angles === null);
  anglesBox.title = anglesError ?? ANGLES_TITLE;
}

function showPerspective(on) {
  const whole = framesAll();
  show = { ...show, perspective: on };
  if (whole) {
    fit();
  }
  anglesError = null;
  drawItems();
  render();
}

// T2853: a tick box per surface and body, as AVL's `S` lists them.
const partList = document.createElement("div");
partList.id = "parts";
showMenu.append(partList);

/** T2853: leaves the hidden surfaces and bodies out of the drawing, and lists all of them in the Show menu. */
function hideParts() {
  hidden = hiddenParts(geometryAnswer, show.hidden);
  for (const kind of ["surface", "body"]) {
    (current?.objects ?? [])
      .filter((o) => o.kind === kind)
      .forEach((o, n) => {
        for (const part of [o.mesh, o.lines].filter((p) => p !== null)) {
          part.visible = !hidden.has(partKey(kind, n));
        }
      });
  }
  outlineSteady();
  hatchMadeUp();
  const rows = parts(geometryAnswer).map(({ key, label }) => {
    const row = document.createElement("label");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = !hidden.has(key);
    box.addEventListener("change", () => showParts([key], box.checked));
    row.append(box, ` ${label}`);
    return row;
  });
  const all = document.createElement("button");
  all.textContent = "Show all";
  all.hidden = hidden.size === 0;
  all.addEventListener("click", () => showParts([...hidden], true));
  const title = document.createElement("div");
  title.className = "title";
  title.append("Surfaces and bodies ", all);
  partList.replaceChildren(...(rows.length === 0 ? [] : [title, ...rows]));
}

/** T2853: shows (`on`), hides or turns over (`on` undefined) the parts `keys`. */
function showParts(keys, on) {
  show = { ...show, hidden: toggledParts(geometryAnswer, show.hidden, keys, on) };
  hideParts();
  outlineHover(null);
  drawItems();
  render();
}

function showItem(id, on) {
  const items = Object.keys(ITEMS).filter((k) => (k === id ? on : show.items.includes(k)));
  show = { ...show, items };
  if (ITEMS[id]?.survey === true && on && survey === null) {
    askSurvey();
  }
  if (id === "forces" && (!on || forces === null)) {
    askForces();
  }
  if (!needsSurvey(items) && survey !== null) {
    survey = null;
    if (JSON.stringify(view) === fitted) {
      fit();
    }
  }
  drawItems();
  render();
}

function applyScale(id, text) {
  const v = Number(text);
  const error = Number.isFinite(v) && v > 0 && text.trim() !== "" ? null : "The scale is a number over 0";
  scaleErrors[id] = error;
  scaleBoxes[id].classList.toggle("bad", error !== null);
  scaleBoxes[id].title = scaleTitle(id);
  if (error === null) {
    show = { ...show, scales: { ...show.scales, [id]: v } };
  }
  drawItems();
  render();
}

function showMenuOpen(open) {
  if (open) {
    moreMenuOpen(false);
  }
  showMenu.hidden = !open;
  showButton.setAttribute("aria-expanded", String(open));
}
showButton.addEventListener("click", () => showMenuOpen(showMenu.hidden));

// T1640, T2858: a mode's animation, as MODE's X shows it.
const player = new Player(
  document.getElementById("player"),
  document.getElementById("motion"),
  (frame) => {
    const refit = current !== null && current.scene !== null && JSON.stringify(view) === fitted;
    airplane.matrix.fromArray(frame?.displaced ?? new THREE.Matrix4().elements);
    steady.matrix.fromArray(frame?.steady ?? new THREE.Matrix4().elements);
    [airplane, steady].forEach((g) => (g.matrixWorldNeedsUpdate = true));
    steady.visible = frame !== null;
    if (refit) {
      fit();
    }
    render();
  },
  (state) => vscode.postMessage({ type: "animated", state }),
  (wanted) => vscode.postMessage({ type: "save-frames", ...wanted }),
);

/** The airplane's lines as PLOTMODE draws it in the steady motion, dashed. */
function outlineSteady() {
  for (const lines of [...steady.children]) {
    lines.removeFromParent();
    lines.geometry.dispose();
    lines.material.dispose();
  }
  const { outline, inner } = airplaneLines(geometryAnswer, hidden);
  for (const [segments, opacity] of [
    [outline, 0.9],
    [inner, 0.4],
  ]) {
    const material = new THREE.LineDashedMaterial({
      color: itemColour("text"),
      transparent: true,
      opacity,
      dashSize: 5,
      gapSize: 4,
    });
    const lines = new THREE.LineSegments(geometryOf(segments.flat(2)), material);
    lines.computeLineDistances();
    steady.add(lines);
  }
}

/** Dashes of as many pixels at any zoom, in a drawing `h` pixels high. */
function dashSteady(h) {
  const pixel = (2 * view.distance * Math.tan((FOV * Math.PI) / 360)) / h;
  steady.children.forEach((lines) => (lines.material.scale = 1 / pixel));
}

// T2857: the Save PNG button: the drawing, its numbers, the legend and the
// axes' directions at twice the size they have here.
const saveButton = document.getElementById("save");
saveButton.hidden = renderer === null;
saveButton.addEventListener("click", () => void savePicture());

// T2884: and the Copy picture button: the same picture on the clipboard.
const copyButton = document.getElementById("copy-picture");
copyButton.hidden = renderer === null;
copyButton.title = COPY_TITLE;
copyButton.addEventListener("click", async () => {
  const picture = await pictureOr("copied");
  if (picture !== null) {
    vscode.postMessage({ ...(await copyPicture(picture.data, copyButton)), missing: picture.missing });
  }
});

async function savePicture() {
  const picture = await pictureOr("saved");
  if (picture !== null) {
    vscode.postMessage({ type: "picture", ...picture });
  }
}

/** T3663: {@link pictureNow}, or null once the extension was told why nothing is `done`. */
async function pictureOr(done) {
  try {
    return await pictureNow();
  } catch (e) {
    vscode.postMessage({ type: "no-picture", done, error: e instanceof Error ? e.message : String(e) });
    return null;
  }
}

/** T2866: every frame of the animation's period, then whether they are all. */
async function saveFrames() {
  let count = 0;
  let complete = false;
  let error = null;
  let missing = null;
  // T2942: drawn once each, at the pictures' size: with the page's own size
  // between them the drawing took half as long again.
  renderer?.setPixelRatio(PICTURE_SCALE);
  try {
    complete = await player.each(async () => {
      const picture = await pictureNow();
      missing ??= picture.missing;
      vscode.postMessage({ type: "frame", ...picture });
      count += 1;
    });
  } catch (e) {
    error = `frame ${count + 1}: ${e instanceof Error ? e.message : String(e)}`;
  } finally {
    renderer?.setPixelRatio(window.devicePixelRatio);
    render(true);
  }
  vscode.postMessage({ type: "frames", count, complete, error, missing });
}

/** Pixels of a picture per pixel of the page. */
const PICTURE_SCALE = 2;

/**
 * The view as it is now: a PNG file in base 64, the drawing's size, and why a
 * part of it is `missing`, or null (T3663). It throws while the graphics card
 * has dropped the drawing.
 */
async function pictureNow() {
  const { w, h } = area();
  const css = getComputedStyle(document.body);
  const own = (id) => new XMLSerializer().serializeToString(document.getElementById(id));
  const legend = document.getElementById("legend");
  const over = ["labels", "note-layer"].map((id) => ({ x: 0, y: 0, svg: own(id) }));
  // T1640: a mode's numbers.
  if (player.on) {
    const box = document.getElementById("motion").getBoundingClientRect();
    over.push({ x: box.left, y: box.top - head.offsetHeight, svg: own("motion") });
  }
  // The triad's own corner is its box's; both keep their places on the page.
  for (const id of ["triad", "legend"].filter((k) => k !== "legend" || !legend.hidden)) {
    const box = document.getElementById(id).getBoundingClientRect();
    over.push({ x: box.left, y: box.top - head.offsetHeight, svg: id === "legend" ? legend.innerHTML : own(id) });
  }
  const background = `#${scene3.background.getHexString()}`;
  const svg = overlaySvg(w, h, over, { colour: css.color, background, font: css.fontFamily });
  const picture = document.createElement("canvas");
  picture.width = PICTURE_SCALE * w;
  picture.height = PICTURE_SCALE * h;
  const context = picture.getContext("2d");
  // T2942: a frame being saved was drawn at this size this very turn.
  if (!player.saving) {
    renderer.setPixelRatio(PICTURE_SCALE);
    render(true);
  }
  // At once: the page's canvas is empty again after this turn.
  context.drawImage(renderer.domElement, 0, 0, picture.width, picture.height);
  // The browser's word, which the page hears a moment later (contextLost).
  const dropped = renderer.getContext().isContextLost();
  const missing = refusal;
  if (!player.saving) {
    renderer.setPixelRatio(window.devicePixelRatio);
    render(true);
  }
  if (dropped) {
    throw new Error("the graphics card dropped the drawing, which returns once the card does");
  }
  const image = await decoded(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`);
  context.drawImage(image, 0, 0, picture.width, picture.height);
  return { data: picture.toDataURL("image/png").split(",")[1], width: w, height: h, missing };
}

// T1711: the ? button shows and hides the view's keys.
const keysButton = document.getElementById("keys");
const keysHelp = document.getElementById("keys-help");
keysHelp.textContent = `${KEYS_HELP} ${PLAYER_KEYS}`;
function showKeys(shown) {
  keysHelp.hidden = !shown;
  keysButton.setAttribute("aria-expanded", String(shown));
  // T2837: and whether it lies over the colour scale.
  const [a, b] = [keysHelp, document.getElementById("legend")].map((e) => e.getBoundingClientRect());
  const covers = a.width * b.width > 0 && a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
  vscode.postMessage({
    type: "keys-help",
    shown,
    text: keysHelp.textContent,
    scale: b.width > 0,
    covers,
    width: window.innerWidth,
  });
}
keysButton.addEventListener("click", () => showKeys(keysHelp.hidden));

for (const b of document.querySelectorAll("#toolbar button[data-view]")) {
  b.addEventListener("click", () => {
    lookFrom(VIEWS[b.dataset.view]);
    render();
  });
}

// T2900: in a narrow panel the toolbar keeps to one line: what is used less
// goes in a menu there, as VS Code's own toolbars do.
const toolbarBox = document.getElementById("toolbar");
const moreButton = document.getElementById("more");
const moreMenu = document.getElementById("more-menu");
const narrow = window.matchMedia("(max-width: 480px)");
/** The toolbar's items in their order, and those a narrow one keeps. */
const toolbarItems = [...toolbarBox.children];
const KEPT = ["show", "quantity", "more"];

function moreMenuOpen(open) {
  moreMenu.hidden = !open;
  moreButton.setAttribute("aria-expanded", String(open));
  if (open) {
    showMenuOpen(false);
  }
}

function fitToolbar() {
  const focused = toolbarItems.find((item) => item === document.activeElement);
  moreMenuOpen(false);
  moreButton.hidden = !narrow.matches;
  for (const item of toolbarItems) {
    (narrow.matches && !KEPT.includes(item.id) ? moreMenu : toolbarBox).append(item);
  }
  // An item that moved lost the focus.
  (focused?.parentElement === moreMenu ? moreButton : focused === moreButton ? showButton : focused)?.focus();
}
fitToolbar();
narrow.addEventListener("change", fitToolbar);
moreButton.addEventListener("click", () => moreMenuOpen(moreMenu.hidden));
moreMenu.addEventListener("click", (e) => {
  // Change is a switch beside the range box: the menu stays for both.
  if (e.target instanceof HTMLButtonElement && e.target.id !== "change") {
    moreMenuOpen(false);
  }
});

let outline = [];
let outlined = 0;

/** T136: outline the selected strip; T2881: or the selected section's chord line, with a dot at its ends. */
function outlineSelection() {
  for (const o of outline) {
    o.removeFromParent();
    o.geometry.dispose();
    o.material.dispose();
  }
  outline = [];
  const strip = selection?.kind === "strip";
  const flat = strip
    ? stripOutline(geometryAnswer, selection.index, selection.strip)
    : sectionLines(geometryAnswer, selection);
  picked = sectionLabel(geometryAnswer, selection);
  outlined = flat.length / 6;
  if (flat.length === 0) {
    return;
  }
  // The section's surface is painted in the selection's colour: its line needs another.
  const look = { color: strip ? COLORS.selected : COLORS.section, depthTest: false };
  outline.push(new THREE.LineSegments(geometryOf(flat), new THREE.LineBasicMaterial(look)));
  if (!strip) {
    const dots = new THREE.PointsMaterial({ ...look, size: 7, sizeAttenuation: false });
    outline.push(new THREE.Points(geometryOf(flat), dots));
  }
  for (const o of outline) {
    o.renderOrder = 1;
    airplane.add(o);
  }
}

function select(sel) {
  selection = sel ?? null;
  outlineSelection();
  paint();
  render();
  vscode.postMessage({
    type: "selected",
    selection,
    highlighted: highlighted(current === null ? null : current.scene, selection),
  });
}

window.addEventListener("message", (e) => {
  const msg = e.data;
  if (msg.type === "geometry") {
    const same = model !== null && msg.uri === model.uri;
    model = { uri: msg.uri };
    itemsAnswer = msg.items ?? null;
    selection = msg.selection ?? (same ? selection : null);
    // T2853: another file shows all of its parts.
    show = same ? show : { ...show, hidden: [], survey: "" };
    if (!same) {
      survey = null;
      surveyError = null;
      surveyNote.textContent = "";
      surveyBox.classList.remove("bad");
      surveyBox.value = "";
    }
    draw(msg.geometry, same);
  } else if (msg.type === "renamed") {
    // T3504: the same view under its file's new name.
    notes.rename(msg.files);
    model = renamedMessage(model, msg.files);
    run = renamedMessage(run, msg.files);
    render();
    // An answer under the old name comes too late.
    if (survey === null && surveyError === null) {
      askSurvey();
    }
    if (forces === null && forcesError === null) {
      askForces();
    }
  } else if (msg.type === "select") {
    select(msg.selection);
    showSelection();
  } else if (msg.type === "lose-context") {
    contextSwitch?.[msg.on === true ? "loseContext" : "restoreContext"]();
  } else if (msg.type === "break-shader") {
    brokenShader = msg.on === true;
    current?.objects.filter((o) => o.mesh).forEach((o) => (o.mesh.material.needsUpdate = true));
    render();
  } else if (msg.type === "key") {
    window.dispatchEvent(
      new KeyboardEvent("keydown", { key: String(msg.key), shiftKey: msg.shift === true, cancelable: true }),
    );
  } else if (msg.type === "animate") {
    // T1640: the extension's panels animate a mode of the file on show.
    const started = msg.uri === model?.uri && current?.scene !== null && player.start(msg);
    if (!started) {
      vscode.postMessage({ type: "animated", state: null, refused: true });
    }
  } else if (msg.type === "player") {
    // For tests: a button of the animation's bar.
    player.press(String(msg.button));
  } else if (msg.type === "save-frames") {
    void saveFrames();
  } else if (msg.type === "press" && ["keys", "save", "copy-picture", "change"].includes(msg.button)) {
    // T1711, T2857: the extension's tests press the ?, Save PNG, Copy picture or Change button.
    document.getElementById(msg.button).click();
  } else if (msg.type === "run") {
    run = { uri: msg.uri, result: msg.result, map: msg.map, notes: msg.notes ?? [], other: msg.other ?? null };
    askSurvey();
    askForces();
    colourSurfaces(true);
    drawItems();
    paint();
    render();
  } else if (msg.type === "compare") {
    // T2905: another run compared with the one shown, or none.
    if (run !== null && run.uri === msg.uri) {
      run.other = msg.other;
      colourSurfaces(true);
      paint();
      render();
    }
  } else if (msg.type === "run-notes") {
    // T2837: the same run, the file changed (or back as it was).
    if (run !== null && run.uri === msg.uri) {
      run.notes = msg.notes;
      colourSurfaces(true);
    }
  } else if (msg.type === "parts") {
    // T2853: the model tree's Hide or Show in 3D View: a surface with its image, or a body.
    const keys = parts(geometryAnswer).filter((p) => p.kind === msg.kind && p.source === msg.index);
    if (keys.length > 0) {
      showParts(
        keys.map((p) => p.key),
        undefined,
      );
    }
  } else if (msg.type === "camera") {
    // T2856: the extension's tests type the angles or tick the perspective.
    if (msg.angles === undefined) {
      showPerspective(msg.perspective === true);
    } else {
      applyAngles(String(msg.angles));
    }
  } else if (msg.type === "note") {
    // T2889: the extension's tests work on the notes.
    notes.act(msg);
  } else if (msg.type === "show") {
    // T2847: the extension's tests tick an item or type a scale.
    if (msg.survey !== undefined) {
      surveyBox.value = String(msg.survey);
      applySurvey(surveyBox.value);
    } else if (msg.scale === undefined) {
      showItem(String(msg.item), msg.on === true);
    } else {
      scaleBoxes[msg.item].value = String(msg.scale);
      applyScale(msg.item, scaleBoxes[msg.item].value);
    }
  } else if (msg.type === "survey") {
    if (msg.uri === model?.uri && msg.text === show.survey && needsSurvey(show.items)) {
      takeSurvey(msg.answer);
    }
  } else if (msg.type === "forces") {
    if (msg.uri === model?.uri && show.items.includes("forces")) {
      takeForces(msg.answer);
    }
  } else if (msg.type === "quantity") {
    applyQuantity(String(msg.quantity));
  } else if (msg.type === "range") {
    rangeBox.value = String(msg.text);
    applyRange(rangeBox.value);
  } else if (msg.type === "click") {
    // T1651: the extension's tests click a panel the way the mouse does.
    pick(Number(msg.surface), Number(msg.panel));
  } else if (msg.type === "view") {
    // T1659, for tests: point the camera (target, distance, azimuth, elevation).
    Object.assign(view, msg.view);
    render();
    vscode.postMessage({ type: "viewed", target: [...view.target] });
  } else if (msg.type === "strip") {
    showStrip(Number(msg.surface), Number(msg.strip));
  } else if (msg.type === "mark") {
    outlineHover(msg.at);
    vscode.postMessage({ type: "marked", at: msg.at, lines: (hoverLines?.geometry.attributes.position.count ?? 0) / 2 });
  } else if (msg.type === "hover") {
    // T1644: the extension's tests hover a panel the way the mouse does.
    const label = showTip(Number(msg.surface), Number(msg.panel), window.innerWidth / 2, window.innerHeight / 2);
    vscode.postMessage({ type: "hovered", label });
  } else if (msg.type === "page") {
    // T3578: what the page shows, for the extension's tests.
    const shown = [...moreMenu.children].filter((item) => !item.hidden);
    vscode.postMessage({
      type: "page",
      width: window.innerWidth,
      height: window.innerHeight,
      head: head.offsetHeight,
      menu: moreButton.hidden ? null : { open: !moreMenu.hidden, items: shown.map((item) => item.textContent || item.id) },
      state: pageState(),
      status: status.textContent,
    });
  } else if (msg.type === "press-item") {
    // T2900: the extension's tests press a toolbar item by its text, wherever it is.
    toolbarItems.find((item) => !item.hidden && item.textContent === msg.text)?.click();
  }
});

// Mouse: orbit, pan, zoom, pick.
let drag = null;
const target = renderer === null ? document.body : renderer.domElement;
target.addEventListener("contextmenu", (e) => e.preventDefault());
target.addEventListener("pointerdown", (e) => {
  drag = { x: e.clientX, y: e.clientY, pan: e.shiftKey || e.button === 2, moved: false };
  target.setPointerCapture(e.pointerId);
});
target.addEventListener("pointermove", (e) => {
  if (drag === null) {
    return;
  }
  const dx = e.clientX - drag.x;
  const dy = e.clientY - drag.y;
  if (Math.abs(dx) + Math.abs(dy) > 2) {
    drag.moved = true;
  }
  drag.x = e.clientX;
  drag.y = e.clientY;
  if (drag.pan) {
    const k = view.distance / Math.max(window.innerHeight, 1);
    const right = new THREE.Vector3().setFromMatrixColumn(camera.matrix, 0).multiplyScalar(-dx * k);
    const up = new THREE.Vector3().setFromMatrixColumn(camera.matrix, 1).multiplyScalar(dy * k);
    view.target = [0, 1, 2].map((i) => view.target[i] + right.getComponent(i) + up.getComponent(i));
  } else {
    view.azimuth -= dx * 0.01;
    view.elevation = Math.max(-MAX_ELEVATION, Math.min(MAX_ELEVATION, view.elevation + dy * 0.01));
  }
  render();
});
target.addEventListener("pointerup", (e) => {
  const click = drag !== null && !drag.moved;
  drag = null;
  if (!click || current === null || renderer === null) {
    return;
  }
  const rect = renderer.domElement.getBoundingClientRect();
  const ndc = new THREE.Vector2(
    ((e.clientX - rect.left) / rect.width) * 2 - 1,
    -((e.clientY - rect.top) / rect.height) * 2 + 1,
  );
  const ray = new THREE.Raycaster();
  ray.setFromCamera(ndc, camera);
  const hits = ray.intersectObjects(current.objects.filter((o) => o.mesh?.visible).map((o) => o.mesh));
  if (hits.length > 0) {
    const surface = hits[0].object.userData.surface;
    pick(surface, drawnPanel(surface, hits[0].faceIndex));
  }
});

/** The panel whose triangle `face` of geometry surface `surface`'s mesh is; -1 for none. */
function drawnPanel(surface, face) {
  const s = geometryAnswer?.surfaces?.[surface];
  return s === undefined ? -1 : panelOfTriangle(drawnQuads(s), face);
}

/** A click on panel `panel` of geometry surface `surface`: select its surface; T1651: and report its strip. */
function pick(surface, panel) {
  const s = geometryAnswer?.surfaces?.[surface];
  if (s === undefined) {
    return;
  }
  const sel = { kind: "surface", index: s.source };
  select(sel);
  const strip = stripOfPanel(geometryAnswer, surface, panel);
  vscode.postMessage({ type: "pick", selection: sel, surface, strip: strip?.strip ?? null, quantity });
}
/**
 * T1657: a click on a results row: outline strip `strip` of geometry
 * surface `surface` as the selection, and turn the camera to it when it is
 * out of view; T1670: nearer when the strip would be tiny there, also from a
 * camera farther out than the whole model needs.
 */
function showStrip(surface, strip) {
  const centre = stripCentre(geometryAnswer, surface, strip);
  const report = (moved) =>
    vscode.postMessage({
      type: "strip-shown",
      surface,
      strip,
      found: centre !== null,
      moved,
      target: [...view.target],
      distance: view.distance,
    });
  endTurn();
  if (centre === null) {
    report(false);
    return;
  }
  select({ kind: "strip", index: surface, strip });
  const near = zoomedDistance(stripSize(geometryAnswer, surface, strip), view.distance, FOV);
  const far = near < view.distance && view.distance > (fitDistance ?? view.distance) * (1 + 1e-9);
  const { fov, aspect } = besides();
  if (inView(centre, view, fov, aspect, show.perspective) && !far) {
    report(false);
    return;
  }
  turnTo(centre, near, report);
}

/**
 * T2873: a surface, body or strip picked in the model tree (T2881: or a section): turn the camera
 * to it when its middle is out of view, far enough out to see all of it.
 */
function showSelection() {
  const box = selectionBox(current?.scene ?? null, geometryAnswer, selection);
  const report = (moved) =>
    vscode.postMessage({
      type: "selection-shown",
      selection,
      found: box !== null,
      moved,
      target: [...view.target],
      distance: view.distance,
      lines: outlined,
      label: picked?.text ?? null,
    });
  endTurn();
  if (box === null) {
    report(false);
    return;
  }
  const { fov, aspect } = besides();
  const { target, distance } = frame(box, fov, aspect);
  if (inView(target, view, fov, aspect, show.perspective)) {
    report(false);
    return;
  }
  const near = zoomedDistance(Math.hypot(...box.max.map((x, k) => x - box.min[k])), view.distance, FOV);
  turnTo(target, Math.max(near, distance), report);
}

/** Eases the camera to `centre` and the distance `near`; `report(true)` follows once it is there. */
function turnTo(centre, near, report) {
  // T1659: ease the turn over a few frames; the report follows the last, and
  // a later pick or a double-click ends the turn without one.
  const steps = easedTargets([...view.target, Math.log(view.distance)], [...centre, Math.log(near)]);
  endTurn = playSteps(steps, (at, last) => {
    view.target = at.slice(0, 3);
    view.distance = last ? near : Math.exp(at[3]);
    render();
    if (last) {
      report(true);
    }
  });
}
/** Ends the camera's turn, if it is turning. */
let endTurn = () => {};

// T1644: hovering a panel shows its surface, strip and coloured value.
const tip = document.getElementById("tip");
let hoverFrame = 0;

/** The label of panel `panel` of geometry surface `surface` (null for none; T3649: seen from its `lower` side), shown at (x, y) or hidden. */
function showTip(surface, panel, x, y, lower = false) {
  const matches = run !== null && model !== null && run.uri === model.uri;
  const label = panelLabel(
    geometryAnswer,
    matches ? run.result : null,
    quantity,
    surface,
    panel,
    matches ? run.other : null,
    lower,
  );
  hoverStrip(label === null ? null : stripOfPanel(geometryAnswer, surface, panel));
  placeTip(label, x, y);
  return label;
}

function placeTip(label, x, y) {
  tip.hidden = label === null;
  tip.textContent = label ?? "";
  if (label !== null) {
    tip.style.left = `${Math.min(x + 14, window.innerWidth - tip.offsetWidth - 4)}px`;
    tip.style.top = `${Math.min(y + 14, window.innerHeight - tip.offsetHeight - 4)}px`;
  }
}

/** T2855: the place among the survey's points of the one within 8 pixels of (x, y) in the drawing; -1 for none. */
function surveyPointAt(x, y) {
  const { w, h } = area();
  const away = surveyPoints().map((at) => {
    const p = new THREE.Vector3(...at).project(camera);
    return Math.hypot(((p.x + 1) / 2) * w - x, ((1 - p.y) / 2) * h - y);
  });
  const least = Math.min(...away);
  return least <= 8 ? away.indexOf(least) : -1;
}

target.addEventListener("pointermove", (e) => {
  if (drag !== null || current === null || renderer === null) {
    return;
  }
  cancelAnimationFrame(hoverFrame);
  hoverFrame = requestAnimationFrame(() => {
    const rect = renderer.domElement.getBoundingClientRect();
    const point = surveyPointAt(e.clientX - rect.left, e.clientY - rect.top);
    if (point >= 0) {
      hoverStrip(null);
      placeTip(surveyLabel(survey, point), e.clientX, e.clientY);
      return;
    }
    const ndc = new THREE.Vector2(
      ((e.clientX - rect.left) / rect.width) * 2 - 1,
      -((e.clientY - rect.top) / rect.height) * 2 + 1,
    );
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, camera);
    const hit = ray.intersectObjects(current.objects.filter((o) => o.mesh?.visible).map((o) => o.mesh))[0];
    const surface = hit?.object.userData.surface;
    const lower = hit !== undefined && seesLower(hit.face.normal.toArray(), ray.ray.direction.toArray());
    showTip(surface, drawnPanel(surface, hit?.faceIndex), e.clientX, e.clientY, lower);
  });
});
target.addEventListener("pointerleave", () => {
  cancelAnimationFrame(hoverFrame);
  tip.hidden = true;
  hoverStrip(null);
});
target.addEventListener("pointerdown", () => {
  tip.hidden = true;
  hoverStrip(null);
});

// T1651: the hovered strip's outline (thinner than the selected strip's).
let hoverLines = null;
let hovering = null;

/** T2880: outlines the strip under the mouse and tells the extension when it is another one (null: none). */
let told = null;
function hoverStrip(strip) {
  outlineHover(strip);
  if (strip?.surface !== told?.surface || strip?.strip !== told?.strip) {
    told = strip;
    vscode.postMessage({ type: "under", at: strip && { surface: strip.surface, strip: strip.strip } });
  }
}

/** T1651: outlines `{surface, strip}`, or (T1710) with a `vortex` only that one's panel; null: nothing. */
function outlineHover(strip) {
  if (["surface", "strip", "vortex"].every((k) => strip?.[k] === hovering?.[k])) {
    return;
  }
  hovering = strip;
  if (hoverLines !== null) {
    hoverLines.removeFromParent();
    hoverLines.geometry.dispose();
    hoverLines.material.dispose();
    hoverLines = null;
  }
  const flat =
    strip === null
      ? []
      : strip.vortex === undefined
        ? stripOutline(geometryAnswer, strip.surface, strip.strip)
        : vortexOutline(geometryAnswer, strip.surface, strip.strip, strip.vortex);
  if (flat.length > 0) {
    hoverLines = new THREE.LineSegments(
      geometryOf(flat),
      new THREE.LineBasicMaterial({ color: 0xffffff, depthTest: false, transparent: true, opacity: 0.8 }),
    );
    hoverLines.renderOrder = 2;
    airplane.add(hoverLines);
  }
  render();
}
target.addEventListener(
  "wheel",
  (e) => {
    e.preventDefault();
    view.distance *= Math.exp(e.deltaY * 0.001);
    render();
  },
  { passive: false },
);
/** T1659, T1689: frame the whole model, T2859: but its hidden parts. */
function frameAll() {
  if (current !== null && current.scene !== null) {
    fit();
    render();
  }
}

/** T2855: where the shown survey's points are. */
const surveyPoints = () => (survey?.points ?? []).map((p) => p.point.map(Number));

/** T2859: points the camera at the shown parts, as large as they fit at its angles. */
function fit() {
  const others = [...surveyPoints(), ...player.places(endPoints(geometryAnswer, hidden))];
  const { fov, aspect } = besides();
  const f = fittedView(geometryAnswer, hidden, view, fov, aspect, show.perspective, others);
  const { target, distance } = f ?? framed(current.scene.bounds);
  Object.assign(view, { target, distance });
  fitted = JSON.stringify(view);
  fitDistance = distance;
}
/** T2859: the camera `fit` last left, to fit it again when the panel's size changes. */
let fitted = null;
/** T2932: whether the camera, turned or not, is where `fit` last left it: the whole model framed, not zoomed or moved since. */
function framesAll() {
  const last = current === null || current.scene === null || fitted === null ? null : JSON.parse(fitted);
  return (
    last !== null && last.distance === view.distance && JSON.stringify(last.target) === JSON.stringify([...view.target])
  );
}
/** T2932: turns the camera to `{azimuth, elevation}`; one that framed the whole model frames it from there too. */
function lookFrom({ azimuth, elevation }) {
  const whole = framesAll();
  Object.assign(view, { azimuth, elevation });
  if (whole) {
    fit();
  }
}
target.addEventListener("dblclick", () => {
  // T1659: a double-click ends a turn to a strip and frames the whole model.
  endTurn();
  frameAll();
});
/** T2834: a panel made narrower or wider keeps the model as large against it as it was. */
function keepFraming() {
  if (current !== null && current.scene !== null) {
    const now = framed(current.scene.bounds).distance;
    if (JSON.stringify(view) === fitted) {
      fit();
    } else if (framedAt !== null) {
      view.distance *= now / framedAt;
    }
    framedAt = now;
  }
}
window.addEventListener("resize", () => {
  keepFraming();
  render();
});
new ResizeObserver(() => {
  if (head.offsetHeight !== headHeight) {
    render();
  }
}).observe(head);
// T1688: Escape clears the selection (not while typing in the range box).
// T1689: 1 to 4 turn to the toolbar's views, 0 frames the whole model (not
// in the range box or the quantity picker, nor with a modifier).
window.addEventListener("keydown", (e) => {
  const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement;
  // T1712: ? shows and hides the key list; Escape hides it first (the selection stays).
  if (!typing && !e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "?" || (e.key === "Escape" && !keysHelp.hidden))) {
    e.preventDefault();
    showKeys(e.key === "?" ? keysHelp.hidden : false);
    return;
  }
  if (e.key === "Escape" && !moreMenu.hidden) {
    e.preventDefault();
    moreMenuOpen(false);
    moreButton.focus();
    return;
  }
  if (e.key === "Escape" && !showMenu.hidden) {
    e.preventDefault();
    showMenuOpen(false);
    showButton.focus();
    return;
  }
  // T1640: the animation's keys, but a button's own space.
  const button = e.target instanceof HTMLButtonElement && e.key === " ";
  if (!typing && !e.ctrlKey && !e.metaKey && !e.altKey && player.on) {
    if (e.key === "Escape") {
      e.preventDefault();
      player.stop();
      return;
    }
    if (!button && player.key(e.key)) {
      e.preventDefault();
      return;
    }
  }
  if (e.key === "Escape" && selection !== null && !typing) {
    e.preventDefault();
    endTurn();
    select(null);
    return;
  }
  // T1705: the arrow keys orbit, + and - zoom.
  const step = typing || e.altKey || e.ctrlKey || e.metaKey ? null : keyStep(e.key, e.shiftKey);
  if (step !== null) {
    e.preventDefault();
    endTurn();
    Object.assign(view, steppedView(view, step));
    render();
    vscode.postMessage({
      type: "turned",
      view: step.move,
      azimuth: view.azimuth,
      elevation: view.elevation,
      target: [...view.target],
      distance: view.distance,
    });
    return;
  }
  const what = typing || e.altKey || e.ctrlKey || e.metaKey ? null : viewForKey(e.key);
  if (what === null) {
    return;
  }
  e.preventDefault();
  endTurn();
  if (what === "frame") {
    frameAll();
  } else {
    lookFrom(VIEWS[what]);
    render();
  }
  vscode.postMessage({
    type: "turned",
    view: what,
    azimuth: view.azimuth,
    elevation: view.elevation,
    target: [...view.target],
    distance: view.distance,
  });
});

vscode.postMessage({ type: "ready" });
