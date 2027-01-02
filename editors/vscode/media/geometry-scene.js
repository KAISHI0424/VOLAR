// The 3D geometry panel's data side (T513): turns the server's
// `volar/geometry` answer (docs/vscode-model.md) into flat vertex arrays for
// three.js, maps model-tree items to what they select, and frames the
// camera. No three.js and no DOM here, so Node's test runner checks it
// (src/unit-test/geometry.test.ts); media/geometry.js draws the arrays.
//
// Coordinates stay in AVL's axes (x aft, y right, z up); the panel's camera
// uses z as up.

import { AVL_SCALES, ITEMS, partKey, parts } from "./geometry-items.js";
import { colourAt, fraction, isRange } from "./legend.js";
import { hoverNumber } from "./numbers.js";

/** The `volar/geometry` shape this panel reads. */
export const SCHEMA = 1;

/**
 * What a model-tree item selects in the 3D view: a surface or a body by its
 * 0-based index in the file (the geometry's `source`), or nothing.
 * Tree ids: `surface/<i>`, `surface/<i>/section/...`, `body/<i>`. T2881: a
 * section (or a control or design variable on it) also gives `section`, its
 * place on the surface from 0.
 */
export function selectionOf(nodeId) {
  if (typeof nodeId !== "string") {
    return null;
  }
  // T136: a strip under a run case's results: runcase/<n>/strips/<surface>/<strip>.
  const strip = /^runcase\/\d+\/strips\/(\d+)\/(\d+)$/.exec(nodeId);
  if (strip !== null) {
    return { kind: "strip", index: Number(strip[1]), strip: Number(strip[2]) };
  }
  const section = /^surface\/(\d+)\/section\/([1-9]\d*)(\/|$)/.exec(nodeId);
  if (section !== null) {
    return { kind: "surface", index: Number(section[1]), section: Number(section[2]) - 1 };
  }
  const m = /^(surface|body)\/(\d+)(\/|$)/.exec(nodeId);
  return m === null ? null : { kind: m[1], index: Number(m[2]) };
}

/** True if `item` (a scene surface or body of `kind`) is selected. */
export function isSelected(selection, kind, item) {
  return selection !== null && selection.kind === kind && item.source === selection.index;
}

function finite(p) {
  return Array.isArray(p) && p.length >= 3 && p.slice(0, 3).every((x) => typeof x === "number" && Number.isFinite(x));
}

/** Two triangles (0,1,2) and (0,2,3) per quad with finite corners. */
export function quadTriangles(quads) {
  const out = [];
  for (const q of quads) {
    if (q.length !== 4 || !q.every(finite)) {
      continue;
    }
    for (const k of [0, 1, 2, 0, 2, 3]) {
      out.push(q[k][0], q[k][1], q[k][2]);
    }
  }
  return out;
}

/** The 4 edges of each quad with finite corners, as line segments. */
export function quadEdges(quads) {
  const out = [];
  for (const q of quads) {
    if (q.length !== 4 || !q.every(finite)) {
      continue;
    }
    for (let k = 0; k < 4; k++) {
      const a = q[k];
      const b = q[(k + 1) % 4];
      out.push(a[0], a[1], a[2], b[0], b[1], b[2]);
    }
  }
  return out;
}

/**
 * A body as line segments: its source line, and a circle of `sides`
 * segments in the y-z plane around each node with a positive radius.
 */
export function bodyLines(nodes, sides = 16) {
  const out = [];
  const ok = nodes.filter((n) => finite(n));
  for (let k = 0; k + 1 < ok.length; k++) {
    const [a, b] = [ok[k], ok[k + 1]];
    out.push(a[0], a[1], a[2], b[0], b[1], b[2]);
  }
  for (const n of ok) {
    const r = n[3];
    if (typeof r !== "number" || !Number.isFinite(r) || r <= 0) {
      continue;
    }
    for (let s = 0; s < sides; s++) {
      const t0 = (2 * Math.PI * s) / sides;
      const t1 = (2 * Math.PI * (s + 1)) / sides;
      out.push(n[0], n[1] + r * Math.cos(t0), n[2] + r * Math.sin(t0));
      out.push(n[0], n[1] + r * Math.cos(t1), n[2] + r * Math.sin(t1));
    }
  }
  return out;
}

/** T3087: the quads that draw a surface: its panels, or the strips of one without vortex elements. */
export function drawnQuads(surface) {
  return surface.panels.length > 0 ? surface.panels : (surface.strips ?? []);
}

/**
 * The scene for a `volar/geometry` answer: per surface the filled panels
 * (triangles) and the panel grid (lines), per body its lines. Returns
 * `null` for an answer this panel cannot read (`null`, or another schema).
 */
export function buildScene(geometry) {
  if (geometry === null || typeof geometry !== "object" || geometry.schema !== SCHEMA) {
    return null;
  }
  const surfaces = (geometry.surfaces ?? []).map((s) => ({
    name: s.name,
    source: s.source,
    image: s.image === true,
    component: s.component,
    panels: s.panels.length,
    strips: Array.isArray(s.strips) ? s.strips.length : 0,
    // T3087: no load: drawn in grey.
    empty: typeof s.noVortices === "string",
    triangles: quadTriangles(drawnQuads(s)),
    grid: quadEdges(drawnQuads(s)),
  }));
  const bodies = (geometry.bodies ?? []).map((b) => ({
    name: b.name,
    source: b.source,
    image: b.image === true,
    lines: bodyLines(b.nodes),
  }));
  return {
    status: geometry.status,
    error: geometry.error ?? null,
    bounds: geometry.bounds ?? null,
    surfaces,
    bodies,
  };
}

/** What the panel reports after drawing a scene. */
export function summary(scene) {
  if (scene === null) {
    return { surfaces: 0, sources: 0, bodies: 0, panels: 0, triangles: 0 };
  }
  return {
    surfaces: scene.surfaces.length,
    sources: new Set(scene.surfaces.map((s) => s.source)).size,
    bodies: scene.bodies.length,
    panels: scene.surfaces.reduce((n, s) => n + s.panels, 0),
    triangles: scene.surfaces.reduce((n, s) => n + s.triangles.length / 9, 0),
  };
}

/** How many scene items `selection` highlights. */
export function highlighted(scene, selection) {
  if (scene === null) {
    return 0;
  }
  if (selection?.kind === "strip") {
    return selection.strip < (scene.surfaces[selection.index]?.strips ?? 0) ? 1 : 0;
  }
  return (
    scene.surfaces.filter((s) => isSelected(selection, "surface", s)).length +
    scene.bodies.filter((b) => isSelected(selection, "body", b)).length
  );
}

/**
 * The camera's orbit for `bounds`: its target (the middle of the box) and a
 * distance that fits the box's diagonal in a vertical field of view of
 * `fovDeg`, or (T2834) in the horizontal one of a view of width-to-height
 * `aspect` when that is narrower. Without bounds, a unit box at the origin.
 */
export function frame(bounds, fovDeg = 40, aspect = 1) {
  const min = bounds?.min ?? [-1, -1, -1];
  const max = bounds?.max ?? [1, 1, 1];
  const target = [0, 1, 2].map((k) => (min[k] + max[k]) / 2);
  const diag = Math.hypot(max[0] - min[0], max[1] - min[1], max[2] - min[2]);
  const radius = Math.max(diag / 2, 1e-6);
  const half = ((fovDeg / 2) * Math.PI) / 180;
  const across = aspect > 0 && aspect < 1 ? Math.atan(Math.tan(half) * aspect) : half;
  return { target, radius, distance: radius / Math.sin(across) };
}

/** T3876: the most of a panel's width (T3942: or height) that the colour scale takes from the drawing. */
export const MOST_BESIDE = 0.4;

/**
 * T3876: the part of a panel `size` wide that the `taken` pixels of the colour
 * scale at its right leave no drawing, or 0 when that is too much; T3942: or of
 * one `size` high, with the flat scale under the drawing.
 */
export function besideScale(taken, size) {
  return taken > 0 && taken <= MOST_BESIDE * size ? taken / size : 0;
}

/**
 * T3942: the field of view, in degrees, of the drawing's room in a panel whose
 * whole height has `fovDeg`, with the part `under` of it below the drawing.
 */
export function roomFov(fovDeg, under) {
  return under > 0 ? (Math.atan(Math.tan(((fovDeg / 2) * Math.PI) / 180) * (1 - under)) * 360) / Math.PI : fovDeg;
}

/** T2859: how much of the panel, from its middle, a fitted drawing takes. */
export const FIT = 0.9;

/**
 * T2859: the `{target, distance}` that fit the strips and body nodes of
 * `geometry` but those of the parts `hidden` (`partKey`s) into a panel
 * `aspect` wide by 1 high, seen at orbit `angles` as `pointCamera` shows
 * them: centred, the outermost at FIT. AVL's OFFINI (plutil.f) fits its
 * page to the projected limits this way. Null without a finite point.
 */
export function fittedView(geometry, hidden, angles, fovDeg, aspect, perspective, others = []) {
  const shown = (kind, all) => (all ?? []).filter((_, n) => !hidden.has(partKey(kind, n)));
  const points = [
    ...shown("surface", geometry?.surfaces).flatMap((s) => s.strips.flat()),
    ...shown("body", geometry?.bodies).flatMap((b) => b.nodes),
    ...others,
  ].filter(finite);
  if (points.length === 0) {
    return null;
  }
  const out = orbitPosition([0, 0, 0], 1, angles.azimuth, angles.elevation);
  const flat = Math.hypot(out[0], out[1]);
  const right = [-out[1] / flat, out[0] / flat, 0];
  const up = [-out[2] * right[1], out[2] * right[0], flat];
  const along = (axis) => points.map((p) => p[0] * axis[0] + p[1] * axis[1] + p[2] * axis[2]);
  const middle = (all) => all.reduce(([lo, hi], v) => [Math.min(lo, v), Math.max(hi, v)], [Infinity, -Infinity]);
  const [x, y, z] = [right, up, out].map(along);
  const [cx, cy, cz] = [x, y, z].map((all) => middle(all)).map(([lo, hi]) => (lo + hi) / 2);
  const slope = FIT * Math.tan(((fovDeg / 2) * Math.PI) / 180);
  const wide = aspect > 0 && Number.isFinite(aspect) ? aspect : 1;
  const distance = points.reduce((most, _, k) => {
    const across = Math.max(Math.abs(x[k] - cx) / wide, Math.abs(y[k] - cy)) / slope;
    return Math.max(most, across + (perspective ? z[k] - cz : 0));
  }, 1e-6);
  return { target: [0, 1, 2].map((k) => cx * right[k] + cy * up[k] + cz * out[k]), distance };
}

/**
 * The camera position on a sphere around `target`: azimuth from the -x
 * axis (looking aft at the nose is azimuth 0) toward +y, elevation above
 * the x-y plane, both in radians.
 */
export function orbitPosition(target, distance, azimuth, elevation) {
  const c = Math.cos(elevation);
  return [
    target[0] - distance * c * Math.cos(azimuth),
    target[1] - distance * c * Math.sin(azimuth),
    target[2] + distance * Math.sin(elevation),
  ];
}

/**
 * The quantities the panel can colour by (T138): `volar solve --json` strip
 * keys, (T1691) `dcp`, each vortex's Delta Cp (`--elements`), (T3648)
 * `cp_upper` and `cp_lower`, the pressure on either side of its panel
 * (`--elements=pressure`), (T3649) `cp`, of these the one on the side that the
 * camera sees, and (T2940) `m_mcr`, how far the case's Mach number
 * is above the strip's critical one (`--critical-mach`); (T3654) `stall`, how
 * far the strip's angle is past its section's stall angle (`--decamber`).
 */
export const QUANTITIES = {
  cl: "Strip cl",
  cl_norm: "Strip cl (normal)",
  c_cl: "Strip c cl / Cref",
  dcp: "Delta Cp",
  cp_upper: "Cp upper side",
  cp_lower: "Cp lower side",
  cp: "Cp side seen",
  m_mcr: "M - Mcr",
  stall: "Angle past stall",
};

/** T3654: the quantities red past a limit, and how far their range reaches at least: in M and in degrees. */
const PAST = { m_mcr: 0.05, stall: 2 };

/** The quantities with a value per vortex: their strip's list of them, front to back. */
const OF_VORTICES = {
  dcp: (strip) => strip.dcp,
  cp_upper: (strip) => strip.pressure?.upper,
  cp_lower: (strip) => strip.pressure?.lower,
};
const ofVortices = (quantity) => Object.hasOwn(OF_VORTICES, quantity) || quantity === "cp";

/** T2940: whether `quantity` is coloured white at zero, on DCP_MAP. */
export function aboutZero(quantity) {
  return ofVortices(quantity) || Object.hasOwn(PAST, quantity);
}

/**
 * T2940: the `auto` range of `quantity` for data up to `max`, as a
 * range setting: the data's own; for the vortices' values symmetric about
 * zero; for `m_mcr` and `stall` as far either way as the strip furthest past
 * its limit, and at least as far as PAST says, so the strips far below it (a
 * tail's) don't wash out the ones past it. At 0.05 below its critical Mach
 * number a strip is near it (volar's CRITICAL_BAND).
 */
export function autoRange(quantity, max) {
  if (Object.hasOwn(PAST, quantity)) {
    const m = Math.max(PAST[quantity], max);
    return { mode: "fixed", min: -m, max: m };
  }
  return { mode: ofVortices(quantity) ? "symmetric" : "auto" };
}

/** T1697: the colour scale's title for `quantity`. */
export function legendTitle(quantity) {
  const titles = {
    dcp: "Delta Cp (loading)",
    cp_upper: "Cp, upper side",
    cp_lower: "Cp, lower side",
    cp: "Cp, side seen",
    m_mcr: "M - Mcr (past > 0)",
    stall: "Angle past stall, deg",
  };
  return titles[quantity] ?? QUANTITIES[quantity] ?? quantity;
}

/** Korn's technology factor that `volar solve --critical-mach` takes by itself, a conventional section's. */
const USUAL_FACTOR = 0.87;

/**
 * T2948: the line under the colour scale of `m_mcr` that names the technology
 * factor (`kappa`) of a run's `result`, when it isn't the usual one or, for
 * the change from the run `before`, not that run's. In a list; empty for none.
 */
export function factorNotes(quantity, result, before = undefined) {
  const [now, was] = [result?.kappa, before?.kappa];
  if (quantity !== "m_mcr" || typeof now !== "number") {
    return [];
  }
  if (typeof was === "number" && was !== now) {
    return [`Technology factor ${now} (was ${was})`];
  }
  return now === USUAL_FACTOR ? [] : [`Technology factor ${now}`];
}

/**
 * T3648: the line under the colour scale of the pressures when some panels
 * have none: the airfoil's outline has no number there (`"NaN"`), as `volar
 * pressures` says. In a list; empty for none.
 */
export function pressureNotes(quantity, data) {
  const some = quantity.startsWith("cp") && [data.values, data.lower ?? []].flat(2).some(Number.isNaN);
  return some ? ["Grey: no pressure (volar pressures says why)"] : [];
}

/** T3654: the line under the colour scale when some strips have no section polar; in a list, empty for none. */
export function stallNotes(quantity, data, result) {
  if (quantity !== "stall") {
    return [];
  }
  const strips = (result?.cases?.[0]?.surfaces ?? []).flatMap((f) => (Array.isArray(f.strips) ? f.strips : []));
  const madeUp = strips.filter((s) => s.made_up === true).length;
  return [
    ...(data.values.flat().some(Number.isNaN) ? ["Grey: no section polar"] : []),
    ...(madeUp > 0 ? [`Hatched: ${madeUp} ${madeUp === 1 ? "strip" : "strips"} on made-up polars`] : []),
  ];
}

/** T2905: the colour scale's title for the change of `quantity` from the compared run. */
export function changeTitle(quantity) {
  const name = QUANTITIES[quantity] ?? quantity;
  return `Change: ${name.replace(/^Strip/, "strip")}`;
}

/** T1691: Delta Cp's colour map (T2940: and M - Mcr's), white at zero over a range symmetric about it. */
export const DCP_MAP = "blue-white-red";

/**
 * T3649: `cp`'s values from `of(quantity)`, those of `cp_upper` with
 * `cp_lower`'s under `lower`, on one range; `null` where either has none.
 */
function bothSides(of) {
  const [upper, lower] = [of("cp_upper"), of("cp_lower")];
  if (upper === null || lower === null) {
    return null;
  }
  const [min, max] = [Math.min(upper.min, lower.min), Math.max(upper.max, lower.max)];
  return { ...upper, quantity: "cp", min, max, lower: lower.values };
}

/**
 * T3649: whether a ray along `direction` meets the lower side of the triangle
 * with the `normal` that its corners' turn gives: panels go from the leading
 * edge of the left end to that of the right end and on to the trailing edge
 * (an image's too), so that normal points away from the upper side.
 */
export function seesLower(normal, direction) {
  return normal[0] * direction[0] + normal[1] * direction[1] + normal[2] * direction[2] < 0;
}

/**
 * Per-panel values of strip quantity `quantity` for `geometry` (the
 * `volar/geometry` answer) from a run's `result` (`volar solve --json`):
 * each panel takes its strip's value (the panels of a strip are
 * consecutive, `chordwise` of them), or for `dcp` (T1691) and the pressures
 * (T3648) its own vortex's value from the strip's list (front to back, as the panels are);
 * for `m_mcr` (T2940) the case's Mach number, when above 0, less the
 * strip's `mcr`; for `stall` (T3654) the opposite of its `stall_margin`. `null` when the run's surfaces or strips don't match the geometry's (the
 * file changed since the run). For `cp` (T3649) the lower side's are under `lower`.
 */
export function panelValues(geometry, result, quantity) {
  if (quantity === "cp") {
    return bothSides((side) => panelValues(geometry, result, side));
  }
  const runSurfaces = result?.cases?.[0]?.surfaces;
  const surfaces = geometry?.surfaces;
  if (!Array.isArray(runSurfaces) || !Array.isArray(surfaces) || runSurfaces.length !== surfaces.length) {
    return null;
  }
  const mach = Number(result.cases[0].state?.Mach);
  const own = OF_VORTICES[quantity];
  const valueOf = {
    m_mcr: (strip) => (mach > 0 && typeof strip.mcr === "number" ? mach - strip.mcr : NaN),
    stall: (strip) => (typeof strip.stall_margin === "number" ? -strip.stall_margin : NaN),
  };
  let min = Infinity;
  let max = -Infinity;
  const values = [];
  for (let i = 0; i < surfaces.length; i++) {
    const s = surfaces[i];
    const strips = runSurfaces[i].strips;
    if (!Array.isArray(strips) || strips.length !== s.spanwise || s.panels.length !== s.spanwise * s.chordwise) {
      return null;
    }
    const per = [];
    for (let k = 0; k < s.panels.length; k++) {
      const strip = strips[Math.floor(k / s.chordwise)];
      const v =
        own !== undefined
          ? Number(own(strip)?.[k % s.chordwise])
          : Object.hasOwn(valueOf, quantity)
            ? valueOf[quantity](strip)
            : Number(strip[quantity]);
      per.push(v);
      if (Number.isFinite(v)) {
        min = Math.min(min, v);
        max = Math.max(max, v);
      }
    }
    values.push(per);
  }
  return Number.isFinite(min) ? { quantity, min, max, values } : null;
}

/**
 * T2905: `panelValues` of the change of `quantity` from the run of `other`
 * to the run of `result`; `null` when `result` gives none for `geometry` or
 * no panel has a change. T2957: the compared run may be of another file, or
 * of this one before its strips changed: a surface changes from the one of
 * its name (the second of that name from the second), and `apart` names
 * those whose strips (for the vortices' values, vortices) `other` doesn't have alike, with NaN.
 */
export function panelChanges(geometry, result, other, quantity) {
  if (quantity === "cp") {
    return bothSides((side) => panelChanges(geometry, result, other, side));
  }
  const now = panelValues(geometry, result, quantity);
  const theirs = other?.cases?.[0]?.surfaces;
  if (now === null || !Array.isArray(theirs)) {
    return null;
  }
  const own = result.cases[0].surfaces;
  const apart = [];
  const values = now.values.map((per, i) => {
    const nth = own.slice(0, i).filter((s) => s.name === own[i].name).length;
    const twin = theirs.filter((s) => s.name === own[i].name)[nth];
    const s = geometry.surfaces[i];
    const then =
      twin === undefined
        ? null
        : panelValues({ surfaces: [s] }, { cases: [{ ...other.cases[0], surfaces: [twin] }] }, quantity);
    if (
      then === null ||
      (ofVortices(quantity) && twin.strips.some((t) => OF_VORTICES[quantity](t)?.length !== s.chordwise))
    ) {
      apart.push(s.name);
      return per.map(() => NaN);
    }
    return per.map((v, k) => v - then.values[0][k]);
  });
  const known = values.flat().filter(Number.isFinite);
  const [min, max] = known.reduce(([lo, hi], v) => [Math.min(lo, v), Math.max(hi, v)], [Infinity, -Infinity]);
  return known.length === 0 ? null : { quantity, min, max, values, apart };
}

/** T2957: the line under the colour scale that names the surfaces `apart` (see {@link panelChanges}); in a list, empty for none. */
export function apartNotes(apart) {
  const more = apart.length - 2;
  const names = more > 1 ? [...apart.slice(0, 2), `${more} more`] : apart;
  return names.length === 0 ? [] : [`Grey, other strips: ${names.join(", ")}`];
}

/**
 * The screen directions of the x, y and z axes for the orbit camera at
 * `azimuth` and `elevation` (see `orbitPosition`): for each axis, [right,
 * up] components on the screen, for the orientation triad.
 */
export function triadAxes(azimuth, elevation) {
  const c = Math.cos(elevation);
  const f = [c * Math.cos(azimuth), c * Math.sin(azimuth), -Math.sin(elevation)];
  // right = f x z, normalized; up = right x f.
  let r = [f[1], -f[0], 0];
  const n = Math.hypot(r[0], r[1]);
  r = n < 1e-12 ? [Math.sin(azimuth), -Math.cos(azimuth), 0] : [r[0] / n, r[1] / n, 0];
  const u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
  const axis = (k) => [r[k], u[k]];
  return { x: axis(0), y: axis(1), z: axis(2) };
}

/**
 * T1689: the view keys: 1, 2, 3 and 4 turn to the front, top, side and iso
 * views (the toolbar's buttons, in order), 0 frames the whole model.
 */
export const VIEW_KEYS = { 1: "front", 2: "top", 3: "side", 4: "iso", 0: "frame" };

/** T1689: what key `key` does to the view ("front" ... "iso", "frame"), or null for other keys. */
export function viewForKey(key) {
  return Object.hasOwn(VIEW_KEYS, key) ? VIEW_KEYS[key] : null;
}

/** T1711: the view's keys, as the toolbar's ? button lists them. */
export const KEYS_HELP =
  "1, 2, 3, 4: front, top, side, iso view. 0 (or a double-click): frame the whole model. " +
  "Left, Right, Up, Down: orbit 15 degrees (with Shift: 5). + and -: zoom in and out. " +
  "?: show or hide this list. Escape: hide it, or clear the selection. Click a panel: select its strip; drag: orbit; right-drag or Shift-drag: pan; wheel: zoom.";

/** T1705: the highest the camera orbits above (or below) the model, radians (as a mouse drag). */
export const MAX_ELEVATION = 1.55;

/**
 * T1705: what key `key` (with Shift held: `shift`) does to the camera:
 * the arrow keys orbit it ("left", "right": azimuth; "up", "down":
 * elevation) by 15 degrees a press, 5 with Shift; + (or =) and - zoom in
 * and out by 1.25. `{move, azimuth, elevation, zoom}` with the steps
 * (radians; zoom multiplies the distance), or null for other keys.
 */
export function keyStep(key, shift = false) {
  const a = ((shift ? 5 : 15) * Math.PI) / 180;
  switch (key) {
    case "ArrowLeft":
      return { move: "left", azimuth: a, elevation: 0, zoom: 1 };
    case "ArrowRight":
      return { move: "right", azimuth: -a, elevation: 0, zoom: 1 };
    case "ArrowUp":
      return { move: "up", azimuth: 0, elevation: a, zoom: 1 };
    case "ArrowDown":
      return { move: "down", azimuth: 0, elevation: -a, zoom: 1 };
    case "+":
    case "=":
      return { move: "in", azimuth: 0, elevation: 0, zoom: 1 / 1.25 };
    case "-":
      return { move: "out", azimuth: 0, elevation: 0, zoom: 1.25 };
    default:
      return null;
  }
}

/** T1714: how far the camera may zoom from the framed distance, either way. */
export const ZOOM_LIMIT = 1000;

/**
 * T1714: camera distance `d` kept within ZOOM_LIMIT times the model's
 * `framed` distance either way (`framed` itself when `d` isn't a positive
 * number); `d` as it is when `framed` isn't one.
 */
export function clampedDistance(d, framed) {
  if (!(Number.isFinite(framed) && framed > 0)) {
    return d;
  }
  if (!(Number.isFinite(d) && d > 0)) {
    return framed;
  }
  return Math.min(framed * ZOOM_LIMIT, Math.max(framed / ZOOM_LIMIT, d));
}

/** T1715: how many of the framed box's radii the camera's target may leave it by. */
export const PAN_LIMIT = 10;

/**
 * T1715: camera target `target` kept inside the framed box of `bounds`
 * grown by PAN_LIMIT times its radius at every face; a coordinate that
 * isn't a finite number becomes the box's middle.
 */
export function clampedTarget(target, bounds) {
  const { target: middle, radius } = frame(bounds);
  const room = PAN_LIMIT * radius;
  return middle.map((m, k) => {
    const lo = (bounds?.min?.[k] ?? m - 1) - room;
    const hi = (bounds?.max?.[k] ?? m + 1) + room;
    return Number.isFinite(target[k]) ? Math.min(hi, Math.max(lo, target[k])) : m;
  });
}

/**
 * T1705: camera `view` ({azimuth, elevation, distance}) after `step`
 * (from `keyStep`): the elevation kept within MAX_ELEVATION either way, or
 * as it is (such as the top view's) by a step that doesn't change it.
 */
export function steppedView(view, step) {
  return {
    azimuth: view.azimuth + step.azimuth,
    elevation:
      step.elevation === 0
        ? view.elevation
        : Math.max(-MAX_ELEVATION, Math.min(MAX_ELEVATION, view.elevation + step.elevation)),
    distance: view.distance * step.zoom,
  };
}

/** The view buttons' camera angles (radians). */
export const VIEWS = {
  front: { azimuth: 0, elevation: 0 },
  top: { azimuth: Math.PI, elevation: Math.PI / 2 - 1e-6 },
  side: { azimuth: Math.PI / 2, elevation: 0 },
  // T2856: AVL's own first view, azimuth -45 and elevation 20 degrees.
  iso: { azimuth: Math.PI / 4, elevation: Math.PI / 9 },
};

/** T2856: `view`'s angles as AVL's `V` takes them, "azimuth elevation" in degrees (0.1), azimuth above -180 to 180. */
export function anglesText(view) {
  const turn = (d) => d - 360 * Math.ceil((d - 180) / 360);
  return [turn((-view.azimuth * 180) / Math.PI), (view.elevation * 180) / Math.PI]
    .map((d) => String(Number(d.toFixed(1)) || 0))
    .join(" ");
}

/** T2856: the `{azimuth, elevation}` (radians) that `text` types in AVL's angles, or null when it isn't two of them. */
export function parsedAngles(text) {
  const [azimuth, elevation, ...more] = text
    .trim()
    .split(/\s*,\s*|\s+/)
    .map((t) => (t === "" ? Number.NaN : Number(t)));
  if (more.length > 0 || !Number.isFinite(azimuth) || !Number.isFinite(elevation) || Math.abs(elevation) > 90) {
    return null;
  }
  // Straight above or below the up direction is lost, as for the Top button.
  const steep = VIEWS.top.elevation;
  return {
    azimuth: (-azimuth * Math.PI) / 180,
    elevation: Math.max(-steep, Math.min(steep, (elevation * Math.PI) / 180)),
  };
}

/**
 * T2856: points `camera` (three.js, z up) as orbit `view` says, for a
 * drawing `aspect` wide by 1 high. Without perspective (an
 * OrthographicCamera) it is as large as with it at the target, and shows
 * all of a model within `reach` of the target. T3876: the target stands in
 * the middle of what `beside` leaves, that part of the width at the right.
 */
export function pointCamera(camera, view, fovDeg, aspect, reach, beside = 0, under = 0) {
  if (camera.isOrthographicCamera) {
    const half = view.distance * Math.tan(((fovDeg / 2) * Math.PI) / 180);
    Object.assign(camera, { left: -half * aspect, right: half * aspect, top: half, bottom: -half });
    Object.assign(camera, { near: view.distance - reach, far: view.distance + reach });
  } else {
    Object.assign(camera, { fov: fovDeg, aspect, near: view.distance / 1000, far: view.distance * 100 });
  }
  if (beside > 0 || under > 0) {
    // With perspective this sets the camera's aspect too.
    camera.setViewOffset(aspect, 1, (aspect * beside) / 2, under / 2, aspect, 1);
  } else {
    camera.clearViewOffset();
  }
  camera.up.set(0, 0, 1);
  camera.position.set(...orbitPosition(view.target, view.distance, view.azimuth, view.elevation));
  camera.lookAt(...view.target);
  camera.updateProjectionMatrix();
  camera.updateMatrixWorld();
}

/** T2957: the colour of a panel without a value, on no colour map. */
const NO_VALUE = [128, 128, 128];

/**
 * Vertex colours (r, g, b in 0..1, 6 vertices per panel, as
 * `quadTriangles` draws them: panels with a non-finite corner are left
 * out) for one surface's panels coloured by `values` on `map` over
 * [min, max]; T2957: a panel without a value is grey.
 */
export function panelColours(panels, values, map, min, max) {
  const out = [];
  panels.forEach((q, k) => {
    if (q.length !== 4 || !q.every(finite)) {
      return;
    }
    const [r, g, b] = Number.isFinite(values[k]) ? colourAt(map, fraction(values[k], min, max)) : NO_VALUE;
    for (let v = 0; v < 6; v++) {
      out.push(r / 255, g / 255, b / 255);
    }
  });
  return out;
}

/**
 * The 3D panel's saved webview state (T131): the file, camera and selection, (T1623) the legend's range and (T1638)
 * the colouring quantity, (T2847) the Show menu and (T2909) whether the Change button is pressed, with its range.
 */
export function viewStateOf(
  uri,
  view,
  selection,
  range = { mode: "auto" },
  quantity = "cl",
  show = SHOW_NOTHING,
  change = { on: false, range: { mode: "auto" } },
) {
  return { schema: SCHEMA, uri, view: { ...view, target: [...view.target] }, selection, range, quantity, show, change };
}

/**
 * T2847: the Show menu with nothing picked: its items, the arrows'
 * scales (`AVL_SCALES`), (T2853) the surfaces and bodies hidden (`hiddenParts`) and (T2856)
 * no perspective, as in AVL's plot, and (T2855) the off-body flow's points
 * as `volar/survey` takes them, "" for `defaultSurvey`'s.
 */
export const SHOW_NOTHING = { items: [], scales: AVL_SCALES, hidden: [], perspective: false, survey: "" };

/**
 * T2853: the keys (`partKey`) of the surfaces and bodies that `hidden`
 * (`[{key, label}]`) names in `geometry`: a part renamed or moved by an edit
 * shows again.
 */
export function hiddenParts(geometry, hidden) {
  const names = new Map(parts(geometry).map((p) => [p.key, p.label]));
  return new Set(hidden.filter((h) => names.get(h.key) === h.label).map((h) => h.key));
}

/**
 * T2857: what lies over the drawing in its picture, as one SVG of `w` by
 * `h`: `parts` (`{x, y, svg}`, each SVG text placed with its corner there)
 * in the text colour `colour` and `font`, the labels (`#labels`) and
 * notes outlined in `background` as on the page.
 */
export function overlaySvg(w, h, parts, { colour, background, font }) {
  const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");
  const placed = parts.map(({ x, y, svg }) => `<g transform="translate(${x} ${y})">${svg}</g>`);
  const outline = `stroke:${esc(background)};stroke-width:2.5px;stroke-linejoin:round;paint-order:stroke`;
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" color="${esc(colour)}" font-family="${esc(font)}">` +
    `<style>#labels text,.note{${outline}}.note{font-size:12px;fill:currentColor}</style>${placed.join("")}</svg>`
  );
}

/**
 * T2853: `hidden` after the parts `keys` are hidden (`on` false) or shown
 * (true); without `on`, shown when all of them are hidden, else hidden.
 */
export function toggledParts(geometry, hidden, keys, on) {
  const now = hiddenParts(geometry, hidden);
  const show = on ?? keys.every((k) => now.has(k));
  keys.forEach((k) => (show ? now.delete(k) : now.add(k)));
  return parts(geometry)
    .filter((p) => now.has(p.key))
    .map(({ key, label }) => ({ key, label }));
}

/** T2847: the Show menu's part of a saved state: known items only, and scales over 0 (`scale`, before T2886, was the loading's). */
function restoredShow(show) {
  const items = Array.isArray(show?.items) ? Object.keys(ITEMS).filter((id) => show.items.includes(id)) : [];
  const hidden = (Array.isArray(show?.hidden) ? show.hidden : [])
    .filter((h) => typeof h?.key === "string" && typeof h.label === "string")
    .map(({ key, label }) => ({ key, label }));
  const scales = { loading: show?.scale, ...show?.scales };
  const over0 = (v) => Number.isFinite(v) && v > 0;
  return {
    items,
    hidden,
    perspective: show?.perspective === true,
    survey: typeof show?.survey === "string" ? show.survey : "",
    scales: Object.fromEntries(
      Object.entries(AVL_SCALES).map(([id, one]) => [id, over0(scales[id]) ? scales[id] : one]),
    ),
  };
}

/**
 * The camera and selection in a restored `state`, or null when it isn't one
 * this panel saved (each number finite, the distance positive, the
 * elevation within the orbit's limits).
 */
export function restoredView(state) {
  const v = state?.schema === SCHEMA ? state.view : undefined;
  const num = (x) => typeof x === "number" && Number.isFinite(x);
  if (
    typeof state?.uri !== "string" ||
    v === null ||
    typeof v !== "object" ||
    !Array.isArray(v.target) ||
    v.target.length !== 3 ||
    !v.target.every(num) ||
    !num(v.distance) ||
    v.distance <= 0 ||
    !num(v.azimuth) ||
    !num(v.elevation) ||
    Math.abs(v.elevation) > Math.PI / 2
  ) {
    return null;
  }
  const sel = state.selection;
  // T1686: a strip selection (T1651, T1657) keeps its strip only as a
  // whole number from 0; another value drops the selection.
  const strip = sel?.kind !== "strip" || (Number.isInteger(sel.strip) && sel.strip >= 0);
  const selection =
    sel !== null &&
    typeof sel === "object" &&
    typeof sel.kind === "string" &&
    Number.isInteger(sel.index) &&
    sel.index >= 0 &&
    strip
      ? sel.kind === "strip"
        ? { kind: "strip", index: sel.index, strip: sel.strip }
        : sel
      : null;
  return {
    uri: state.uri,
    view: { target: [...v.target], distance: v.distance, azimuth: v.azimuth, elevation: v.elevation },
    selection,
    // T1623: a missing or bad range is "auto".
    range: isRange(state.range) ? { ...state.range } : { mode: "auto" },
    // T1638: a missing or unknown quantity is the strip cl.
    quantity: Object.hasOwn(QUANTITIES, state.quantity) ? state.quantity : "cl",
    show: restoredShow(state.show),
    // T2909: a state from before it is off.
    change: {
      on: state.change?.on === true,
      range: isRange(state.change?.range) ? { ...state.change.range } : { mode: "auto" },
    },
  };
}

/**
 * T1687: `selection` after the geometry is redrawn as `geometry`: a strip
 * selection stays while that surface still has that strip, else it goes
 * (null); T2881: a section the surface lacks leaves the surface selected;
 * other selections stay.
 */
export function keptSelection(geometry, selection) {
  if (selection?.section !== undefined && sectionLines(geometry, selection).length === 0) {
    return { kind: selection.kind, index: selection.index };
  }
  if (selection?.kind !== "strip") {
    return selection ?? null;
  }
  return Array.isArray(geometry?.surfaces?.[selection.index]?.strips?.[selection.strip]) ? selection : null;
}

/**
 * T2881: the chord line of the section that `selection` picks, leading edge
 * first, as line segments: the file's own surface's, then its image's
 * (empty when it picks no section, or one the geometry lacks).
 */
export function sectionLines(geometry, selection) {
  if (selection?.kind !== "surface" || selection.section === undefined) {
    return [];
  }
  return (geometry?.surfaces ?? [])
    .filter((s) => s.source === selection.index)
    .map((s) => s.sections?.[selection.section])
    .filter((line) => Array.isArray(line) && line.length === 2 && line.every(finite))
    .flatMap(([le, te]) => [...le.slice(0, 3), ...te.slice(0, 3)]);
}

/**
 * T3206: what stands at the leading edge of the section that `selection`
 * picks, and where: `{text, at}` with its number as in the tree and its
 * airfoil's name, on the file's own surface; null where nothing is marked.
 */
export function sectionLabel(geometry, selection) {
  const line = sectionLines(geometry, selection);
  if (line.length === 0) {
    return null;
  }
  const own = geometry.surfaces.find((s) => s.source === selection.index);
  // An older server names no airfoils.
  const airfoil = own.airfoils?.[selection.section];
  const what = airfoil === undefined ? "" : `: ${airfoil ?? "no airfoil"}`;
  return { text: `Section ${selection.section + 1}${what}`, at: line.slice(0, 3) };
}

/** T136: the outline of strip `strip` of geometry surface `index`, as line segments (empty when there is none). */
export function stripOutline(geometry, index, strip) {
  const q = geometry?.surfaces?.[index]?.strips?.[strip];
  return Array.isArray(q) ? quadEdges([q]) : [];
}

/** How many lines hatch a strip whose polar is made up. */
const HATCHES = 8;

/**
 * T3701: the strips of run `result` whose section polar is made up at their
 * angle (`made_up`), hatched, as line segments on `geometry`, without those of
 * the surfaces that `leftOut(index)` names: slanted lines from one side edge to
 * the other. `strips` counts them.
 */
export function madeUpHatches(geometry, result, leftOut = () => false) {
  const run = result?.cases?.[0]?.surfaces ?? [];
  const quads = (geometry?.surfaces ?? []).flatMap((s, i) =>
    leftOut(i) ? [] : (s.strips ?? []).filter((q, k) => run[i]?.strips?.[k]?.made_up === true && q.every(finite)),
  );
  const along = (a, b, t) => [0, 1, 2].map((k) => a[k] + t * (b[k] - a[k]));
  const lines = quads.flatMap(([le1, le2, te2, te1]) =>
    Array.from({ length: HATCHES }, (_, k) => [
      ...along(le1, te1, k / HATCHES),
      ...along(le2, te2, (k + 1) / HATCHES),
    ]).flat(),
  );
  return { strips: quads.length, lines };
}

/** T1710: the outline of the panel of vortex `vortex` (from 0, front to back) of a strip, or [] when there is none. */
export function vortexOutline(geometry, index, strip, vortex) {
  const s = geometry?.surfaces?.[index];
  const q = vortex >= 0 && vortex < s?.chordwise ? s.panels[strip * s.chordwise + vortex] : undefined;
  return Array.isArray(q) ? quadEdges([q]) : [];
}

/**
 * T1644: the panel (index into `panels`) that triangle `face` of the mesh
 * `quadTriangles(panels)` built belongs to: two triangles per quad, none
 * for a quad with a corner that isn't finite; -1 past the last.
 */
export function panelOfTriangle(panels, face) {
  let t = Math.floor(face / 2);
  for (let k = 0; k < panels.length; k++) {
    const q = panels[k];
    if (q.length === 4 && q.every(finite)) {
      if (t === 0) {
        return k;
      }
      t -= 1;
    }
  }
  return -1;
}

/**
 * T3817: why a panel has no value of `quantity`: with the angle past stall its
 * strip has no section polar, with the pressures its section's outline none
 * there ({@link stallNotes}, {@link pressureNotes}), and with M - Mcr no
 * critical Mach number.
 */
function noValue(quantity) {
  if (quantity.startsWith("cp")) {
    return "no pressure (volar pressures says why)";
  }
  return { stall: "no section polar", m_mcr: "no critical Mach number" }[quantity] ?? "no value";
}

/**
 * T1644: the hover label of panel `panel` of geometry surface `index`:
 * the surface's name and its strip's number (the run's strip `number`
 * when it has one, else the strip's place on the surface from 1), and,
 * when `result` (`volar solve --json`) matches the geometry, the coloured
 * quantity's value to 5 significant digits; T1693: for Delta Cp and the pressures also the
 * panel's chordwise vortex, from 1 at the leading edge; T2905: and the
 * change from the compared run `other` (`{label, result}`), if any. T3104:
 * a surface without vortex elements, whose panels are its strips, has its
 * note there; T3649: for `cp`, of the side that the mouse is on (`lower` or
 * not). T3719: with the angle past stall, the strip's stall margin as the
 * results panel's table has it, and whether its polar is made up at its
 * angle. T3817: a panel without a value says why ({@link noValue}), not
 * `NaN`. `null` for no such panel.
 */
export function panelLabel(geometry, result, coloured, index, panel, other = null, lower = false) {
  const quantity = coloured !== "cp" ? coloured : lower ? "cp_lower" : "cp_upper";
  const s = geometry?.surfaces?.[index];
  const k = stripOfPanel(geometry, index, panel)?.strip;
  if (k === undefined) {
    return null;
  }
  const values = result === null || result === undefined ? null : panelValues(geometry, result, quantity);
  const strip = values === null ? undefined : result.cases[0].surfaces[index].strips[k];
  const number = Number.isInteger(strip?.number) ? strip.number : k + 1;
  const name = `${s.name}, strip ${number}`;
  if (s.panels.length === 0) {
    return s.noVortices === undefined ? name : `${name}: ${s.noVortices}`;
  }
  if (values === null) {
    // T4048: what may not be as it was meant; a run's numbers take its place.
    return [name, ...(s.doubts ?? [])].join(": ");
  }
  const v = values.values[index][panel];
  const where = ofVortices(quantity) ? `${name}, vortex ${(panel % s.chordwise) + 1}` : name;
  if (!Number.isFinite(v)) {
    return `${where}: ${QUANTITIES[quantity] ?? quantity}: ${noValue(quantity)}`;
  }
  const d = other === null ? undefined : panelChanges(geometry, result, other.result, quantity)?.values[index][panel];
  const change = Number.isFinite(d) ? ` (${d > 0 ? "+" : ""}${hoverNumber(d)} from ${other.label})` : "";
  const margin = quantity === "stall" ? `, stall margin ${hoverNumber(strip.stall_margin)} deg` : "";
  const madeUp = quantity === "stall" && strip?.made_up === true ? ", on a made-up polar" : "";
  return `${where}: ${QUANTITIES[quantity] ?? quantity} ${hoverNumber(v)}${change}${margin}${madeUp}`;
}

/**
 * T1651: the strip of panel `panel` of geometry surface `index`
 * (`{surface, strip}`, the strip counted from 0 on the surface), or null
 * for no such panel; T3104: a surface without vortex elements is drawn by
 * its strips ({@link drawnQuads}), a panel each.
 */
export function stripOfPanel(geometry, index, panel) {
  const s = geometry?.surfaces?.[index];
  if (s === undefined || !Number.isInteger(panel) || panel < 0 || panel >= drawnQuads(s).length) {
    return null;
  }
  return { surface: index, strip: s.panels.length === 0 ? panel : Math.floor(panel / s.chordwise) };
}

/**
 * T1657: the middle of strip `strip` of geometry surface `index` (the mean
 * of its four corners), or null when there is no such strip.
 */
export function stripCentre(geometry, index, strip) {
  const q = geometry?.surfaces?.[index]?.strips?.[strip];
  if (!Array.isArray(q) || q.length !== 4 || !q.every(finite)) {
    return null;
  }
  return [0, 1, 2].map((k) => (q[0][k] + q[1][k] + q[2][k] + q[3][k]) / 4);
}

/**
 * T1657: true if `point` shows in the camera of orbit `view` ({target,
 * distance, azimuth, elevation}, z up) with a vertical field of view of
 * `fovDeg` and width-to-height `aspect`: in front of the camera and inside
 * the view's four edges; (T2856) without `perspective`, as `pointCamera`
 * shows it.
 */
export function inView(point, view, fovDeg = 40, aspect = 1, perspective = true) {
  const cam = orbitPosition(view.target, view.distance, view.azimuth, view.elevation);
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const unit = (a) => {
    const n = Math.sqrt(dot(a, a));
    return n > 0 ? a.map((x) => x / n) : a;
  };
  const forward = unit(sub(view.target, cam));
  const right = unit(cross(forward, [0, 0, 1]));
  const up = cross(right, forward);
  const d = sub(point, cam);
  const depth = dot(d, forward);
  if (perspective && !(depth > 0)) {
    return false;
  }
  const half = (perspective ? depth : view.distance) * Math.tan(((fovDeg / 2) * Math.PI) / 180);
  return Math.abs(dot(d, up)) <= half && Math.abs(dot(d, right)) <= half * aspect;
}

/** T1670: the longest side or diagonal of strip `strip` of geometry surface `index`, or 0 when there is no such strip. */
export function stripSize(geometry, index, strip) {
  if (stripCentre(geometry, index, strip) === null) {
    return 0;
  }
  const q = geometry.surfaces[index].strips[strip];
  const pairs = q.flatMap((a, i) => q.slice(i + 1).map((b) => a.map((x, k) => x - b[k])));
  return Math.max(...pairs.map((d) => Math.hypot(...d)));
}

/**
 * T2873: the box `{min, max}` around what `selection` highlights in `scene`
 * (`buildScene(geometry)`): a surface or body with its image, or a strip,
 * or (T2881) a section's chord line on the file's own surface, not its
 * image; null when it highlights nothing with a place.
 */
export function selectionBox(scene, geometry, selection) {
  if (scene === null || selection === null) {
    return null;
  }
  const section = sectionLines(geometry, selection).slice(0, 6);
  const flat =
    selection.kind === "strip"
      ? stripOutline(geometry, selection.index, selection.strip)
      : section.length > 0
        ? section
        : [
            ...scene.surfaces.filter((s) => isSelected(selection, "surface", s)).map((s) => s.triangles),
            ...scene.bodies.filter((b) => isSelected(selection, "body", b)).map((b) => b.lines),
          ].flat();
  if (flat.length === 0) {
    return null;
  }
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  flat.forEach((x, i) => {
    min[i % 3] = Math.min(min[i % 3], x);
    max[i % 3] = Math.max(max[i % 3], x);
  });
  return { min, max };
}

/** T1670: how much of the view's height a strip turned to takes at least. */
export const STRIP_SHARE = 0.1;

/**
 * T1670: the camera distance to see something `size` long from: `distance`
 * when it takes STRIP_SHARE of the view's height there, else as near as it
 * takes for that, but never nearer than `size` itself.
 */
export function zoomedDistance(size, distance, fovDeg = 40) {
  const height = 2 * Math.tan(((fovDeg / 2) * Math.PI) / 180);
  const near = Math.max(size, size / (STRIP_SHARE * height));
  return near > 0 && near < distance * (1 - 1e-9) ? near : distance;
}

/** T1659: how many frames the camera takes to turn to a strip picked in the results. */
export const TURN_FRAMES = 12;

/**
 * T1659: the camera targets (or, T1670, any numbers) of an eased turn from
 * `from` to `to` over `steps` frames (smoothstep: slow, fast, slow), one per
 * frame; the last is `to` itself. No steps for `steps` below 1.
 */
export function easedTargets(from, to, steps = TURN_FRAMES) {
  const out = [];
  for (let k = 1; k <= steps; k++) {
    if (k === steps) {
      out.push([...to]);
    } else {
      const t = k / steps;
      const s = t * t * (3 - 2 * t);
      out.push(from.map((x, i) => x + (to[i] - x) * s));
    }
  }
  return out;
}
