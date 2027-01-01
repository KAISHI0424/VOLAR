// T119: the output channel's report of a `volar/run` answer.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import {
  forcesParams,
  ranForces,
  ranPolars,
  ranWith,
  HIGH_ALPHA_DEG,
  highAlphaWarning,
  levelFlightCl,
  velocityWarning,
  loadFactorTarget,
  loadFactorWarning,
  type RunAnswer,
  runDescription,
  runParams,
  runReport,
  TRIM_MODES_ITEMS,
  compareOptions,
  runShown,
  type RunEvent,
  trimOptions,
  trimsAlone,
  trimTarget,
  trimmedRun,
  withoutForces,
  velocityTarget,
  optionsOf,
  marginReference,
  placeTarget,
  TRIM_KINDS,
  zeroMomentItems,
  zeroMomentsOf,
  zeroMomentsParam,
} from "../commands/report";

test("a solved case: header, then the JSON", () => {
  assert.deepStrictEqual(
    runReport("vanilla.avl", 2, {
      schema: 1,
      ok: true,
      result: { a: 1 },
      error: null,
      stale: false,
    }),
    ["vanilla.avl, run case 2: solved", '{\n  "a": 1\n}'],
  );
});

test("a failed, stale case: the note and the error", () => {
  assert.deepStrictEqual(
    runReport("v.avl", 9, {
      schema: 1,
      ok: false,
      result: null,
      error: "run case 9 does not exist",
      stale: true,
    }),
    [
      "v.avl, run case 9: failed",
      "Note: the editor has unsaved changes; the saved file was solved.",
      "run case 9 does not exist",
    ],
  );
});

test("no answer", () => {
  assert.deepStrictEqual(runReport("x.avl", 1, null), [
    "x.avl, run case 1: the server gave no answer (is the file an .avl file on disk?)",
  ]);
});

// T2694: the forces of a run are those of its case and trim, without what else it asked for.
test("volar/run parameters for a run's vortex forces", () => {
  const uri = "file:///r/b737.avl";
  const same = {
    textDocument: { uri },
    case: 2,
    derivatives: false,
    elements: true,
    pressures: true,
    criticalMach: false,
    forces: true,
  };
  assert.deepStrictEqual(forcesParams({ uri, case: 2, answer: null, modes: true, shear: true }), same);
  const zeroMoments = { cm: ["elevator"], roll: [] };
  assert.deepStrictEqual(forcesParams({ uri, case: 2, answer: null, trimCl: 0.5, zeroMoments }), {
    ...same,
    trimCl: 0.5,
    zeroMoments: { cm: ["elevator"] },
  });
  assert.deepStrictEqual(forcesParams({ uri, case: 2, answer: null, trimVelocity: 90 }), { ...same, trimVelocity: 90 });
  assert.deepStrictEqual(forcesParams({ uri, case: 2, answer: null, trimCg: 0 }), { ...same, trimCg: 0 });
  assert.deepStrictEqual(forcesParams({ uri, case: 2, answer: null, trimLoadFactor: 0 }), {
    ...same,
    trimLoadFactor: 0,
  });
  // T3002: with the section polars when the run on show had them.
  const ran = (result: unknown) => ({ schema: 1, ok: true, result, error: null, stale: false });
  assert.deepStrictEqual(forcesParams({ uri, case: 2, answer: ran({ polars: "test.polars" }) }), {
    ...same,
    sectionPolars: true,
  });
  assert.deepStrictEqual(forcesParams({ uri, case: 2, answer: ran({ cases: [] }) }), same);
  assert.deepStrictEqual([null, ran(null), ran({}), ran({ polars: 1 }), ran({ polars: "a.polars" })].map(ranPolars), [
    undefined,
    undefined,
    undefined,
    undefined,
    "a.polars",
  ]);
  // T3179: and with its force options, whatever the setting is now.
  const legs = { trailing_legs: true, profile_drag: true, body_velocity: false };
  const all = { trailing_legs: true, profile_drag: false, body_velocity: true };
  assert.deepStrictEqual(forcesParams({ uri, case: 2, answer: ran({ force_options: legs }) }), {
    ...same,
    forceOptions: ["trailing-legs"],
  });
  // `volar solve` says them once, `volar modes` in each case.
  for (const result of [{ force_options: all }, { cases: [{ force_options: all }, {}] }]) {
    assert.deepStrictEqual(ranForces(ran(result)), ["trailing-legs", "no-profile-drag", "body-velocity"]);
    assert.strictEqual(
      ranWith(ran(result)),
      ", with the trailing legs' forces, without profile drag, with the bodies' velocity at the vortices",
    );
  }
  for (const result of [
    null,
    {},
    { cases: [] },
    { cases: [{}] },
    { cases: 1 },
    { force_options: null },
    { force_options: {} },
  ]) {
    assert.deepStrictEqual([ranForces(ran(result)), ranWith(ran(result))], [[], ""]);
  }
  assert.deepStrictEqual([ranForces(null), ranWith(null)], [[], ""]);
  // T3207: the stall curve has none of them.
  assert.strictEqual(withoutForces([]), "");
  assert.strictEqual(
    withoutForces(["trailing-legs", "body-velocity"]),
    "Drawn without the runs' force options (trailing-legs, body-velocity): this lift is the strips' circulation, which they don't change.",
  );
  assert.strictEqual(
    ranWith(ran({ polars: "a.polars", force_options: legs })),
    ", with a.polars, with the trailing legs' forces",
  );
});

// T1629, T1630: the volar/run parameters a run sends, exact.
test("volar/run parameters for each kind of run", () => {
  const u = "file:///r/b737.avl";
  assert.deepStrictEqual(runParams(u, 1), {
    textDocument: { uri: u },
    case: 1,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
  });
  assert.deepStrictEqual(runParams(u, 2, { modes: true }), {
    textDocument: { uri: u },
    case: 2,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
    modes: true,
  });
  // T1907: the levels setting goes with the modes only.
  assert.deepStrictEqual(runParams(u, 2, { modes: true }, { levels: "A,IIL" }), {
    textDocument: { uri: u },
    case: 2,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
    modes: true,
    levels: "A,IIL",
  });
  assert.deepStrictEqual(runParams(u, 2, { modes: true }, { levels: "" }), runParams(u, 2, { modes: true }));
  assert.deepStrictEqual(runParams(u, 2, {}, { levels: "A,IIL" }), runParams(u, 2));
  // T2961: the file whose run cases one without a .run file flies.
  const casesOf = "file:///b.avl";
  assert.deepStrictEqual(runParams(u, 2, {}, {}, casesOf), { ...runParams(u, 2), casesOf });
  // T3271: a file for the modes, without which there is nothing to write.
  assert.deepStrictEqual(runParams(u, 2, { modes: true, eig: "/a/b.eig" }), {
    ...runParams(u, 2, { modes: true }),
    eig: "/a/b.eig",
  });
  assert.deepStrictEqual(runParams(u, 2, { eig: "/a/b.eig" }), runParams(u, 2));
  // T3298: the case by itself, without modes nothing to take so.
  assert.deepStrictEqual(runParams(u, 2, { modes: true, fresh: true }), {
    ...runParams(u, 2, { modes: true }),
    fresh: true,
  });
  assert.deepStrictEqual(runParams(u, 2, { fresh: true }), runParams(u, 2));
  assert.deepStrictEqual(runParams(u, 2, { modes: true, fresh: false }), runParams(u, 2, { modes: true }));
  // T1890: so does the condition-number setting.
  assert.deepStrictEqual(runParams(u, 2, { modes: true }, { levels: "C,IV", conditionNumbers: true }), {
    textDocument: { uri: u },
    case: 2,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
    modes: true,
    levels: "C,IV",
    conditions: true,
  });
  assert.deepStrictEqual(
    runParams(u, 2, { modes: true }, { conditionNumbers: false }),
    runParams(u, 2, { modes: true }),
  );
  assert.deepStrictEqual(runParams(u, 2, {}, { conditionNumbers: true }), runParams(u, 2));
  // T2944: a technology factor that isn't the command's own, for every run.
  assert.deepStrictEqual(runParams(u, 2, { trimCl: 0.5 }, { technologyFactor: 0.95 }), {
    ...runParams(u, 2, { trimCl: 0.5 }),
    technologyFactor: 0.95,
  });
  assert.deepStrictEqual(runParams(u, 2, {}, { technologyFactor: 0.87 }), runParams(u, 2));
  // T3002: the section polars, for every run with the setting.
  assert.deepStrictEqual(runParams(u, 2, { trimCl: 0.5 }, { sectionPolars: true }), {
    ...runParams(u, 2, { trimCl: 0.5 }),
    sectionPolars: true,
    // T3651: and which strips stall on them, unless a force option refuses it.
    decamber: true,
  });
  for (const [forceOptions, decamber] of [
    [["no-profile-drag"], { decamber: true }],
    [["trailing-legs"], {}],
    [["no-profile-drag", "body-velocity"], {}],
  ] as const) {
    assert.deepStrictEqual(runParams(u, 2, {}, { sectionPolars: true, forceOptions }), {
      ...runParams(u, 2),
      sectionPolars: true,
      ...decamber,
      forceOptions,
    });
  }
  assert.deepStrictEqual(runParams(u, 2, {}, { sectionPolars: false }), runParams(u, 2));
  // T3179: AVL's force options, for every run with the setting.
  assert.deepStrictEqual(runParams(u, 2, { trimCl: 0.5 }, { forceOptions: ["trailing-legs", "body-velocity"] }), {
    ...runParams(u, 2, { trimCl: 0.5 }),
    forceOptions: ["trailing-legs", "body-velocity"],
  });
  assert.deepStrictEqual(runParams(u, 2, {}, { forceOptions: [] }), runParams(u, 2));
  // T2827: the mesh convergence, only when asked for.
  assert.deepStrictEqual(runParams(u, 2, { convergence: true }), {
    textDocument: { uri: u },
    case: 2,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
    convergence: true,
  });
  assert.deepStrictEqual(runParams(u, 2, { convergence: false }), runParams(u, 2));
  // T3245: the whole angles, only when asked for.
  assert.deepStrictEqual(runParams(u, 2, { wholeAngles: true }), { ...runParams(u, 2), wholeAngles: true });
  assert.deepStrictEqual(runParams(u, 2, { wholeAngles: false }), runParams(u, 2));
  // T3250: the downwash, the same way.
  assert.deepStrictEqual(runParams(u, 2, { downwash: true }), { ...runParams(u, 2), downwash: true });
  assert.deepStrictEqual(runParams(u, 2, { downwash: false }), runParams(u, 2));
  // T2671: the shear curves, only when asked for.
  assert.deepStrictEqual(runParams(u, 2, { shear: true }), { ...runParams(u, 2), shear: true });
  assert.deepStrictEqual(runParams(u, 2, { shear: false }), runParams(u, 2));
  assert.deepStrictEqual(runParams(u, 1, { trimCl: 0.5 }), {
    textDocument: { uri: u },
    case: 1,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
    trimCl: 0.5,
  });
  assert.deepStrictEqual(runParams(u, 3, { trimCl: -0.25, modes: false }), {
    textDocument: { uri: u },
    case: 3,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
    trimCl: -0.25,
  });
  assert.deepStrictEqual(runParams(u, 1, { modes: false, trimCl: undefined }), runParams(u, 1));
  // T1648: a velocity and the zero-moment lists that name a control.
  assert.deepStrictEqual(
    runParams(u, 2, { trimVelocity: 230, zeroMoments: { cm: ["elevator"], roll: [], yaw: ["rudder", "tab"] } }),
    {
      textDocument: { uri: u },
      case: 2,
      derivatives: true,
      elements: true,
      pressures: true,
      criticalMach: true,
      trimVelocity: 230,
      zeroMoments: { cm: ["elevator"], yaw: ["rudder", "tab"] },
    },
  );
  assert.deepStrictEqual(runParams(u, 1, { zeroMoments: { cm: [], roll: [], yaw: [] } }), runParams(u, 1));
  assert.deepStrictEqual(runParams(u, 1, { zeroMoments: { roll: ["aileron"] } }), {
    textDocument: { uri: u },
    case: 1,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
    zeroMoments: { roll: ["aileron"] },
  });
});

// T1648: Trim's pick of controls and moments, and what each pick sends.
test("Trim's zero-moment choices", () => {
  const items = zeroMomentItems(["elevator", "aileron"]);
  assert.deepStrictEqual(
    items.map((i) => [i.label, i.description]),
    [
      ["elevator → Cm = 0", "pitching moment"],
      ["elevator → Cl = 0", "rolling moment"],
      ["elevator → Cn = 0", "yawing moment"],
      ["aileron → Cm = 0", "pitching moment"],
      ["aileron → Cl = 0", "rolling moment"],
      ["aileron → Cn = 0", "yawing moment"],
    ],
  );
  assert.deepStrictEqual(zeroMomentItems([]), []);
  assert.deepStrictEqual(zeroMomentsOf([items[0], items[4], items[5]]), {
    cm: ["elevator"],
    roll: ["aileron"],
    yaw: ["aileron"],
  });
  assert.deepStrictEqual(zeroMomentsOf([]), { cm: [], roll: [], yaw: [] });
  assert.strictEqual(zeroMomentsParam(zeroMomentsOf([])), undefined);
  assert.strictEqual(zeroMomentsParam(undefined), undefined);
  assert.deepStrictEqual(zeroMomentsParam(zeroMomentsOf([items[3]])), { cm: ["aileron"] });
});

test("Trim's velocity, third argument and progress text", () => {
  assert.deepStrictEqual(velocityTarget("230"), { velocity: 230 });
  assert.deepStrictEqual(velocityTarget(" 2.5e2 "), { velocity: 250 });
  assert.deepStrictEqual(velocityTarget("+.5"), { velocity: 0.5 });
  const error = { error: "a positive number, the velocity in the .mass file's units, such as 230" };
  for (const bad of ["", "0", "-230", "0e5", "abc", "230 m/s", "Infinity", "1e999", "NaN"]) {
    assert.deepStrictEqual(velocityTarget(bad), error, bad);
  }
  assert.deepStrictEqual(trimOptions(null), {});
  assert.deepStrictEqual(trimOptions(0.8), { trimCl: 0.8 });
  // T1673: modes stay when true (the trimmed case's modes).
  assert.deepStrictEqual(trimOptions({ trimVelocity: 30, modes: true, zeroMoments: { cm: [], yaw: ["rudder"] } }), {
    trimVelocity: 30,
    zeroMoments: { yaw: ["rudder"] },
    modes: true,
  });
  assert.deepStrictEqual(trimOptions({ trimCl: 0.5, modes: false }), { trimCl: 0.5 });
  assert.deepStrictEqual(trimOptions({ modes: true }), { modes: true });
  assert.deepStrictEqual(
    TRIM_MODES_ITEMS.map((k) => [k.label, k.modes]),
    [
      ["Forces only", false],
      ["Forces and the trimmed modes", true],
    ],
  );
  assert.strictEqual(runDescription({}), "solving");
  assert.strictEqual(runDescription({ modes: true }), "solving");
  assert.strictEqual(runDescription({ convergence: true }), "checking the mesh convergence of");
  assert.strictEqual(runDescription({ wholeAngles: true }), "checking the deflections of");
  assert.strictEqual(runDescription({ trimCl: 0.5 }), "trimming to CL 0.5");
  assert.strictEqual(
    runDescription({ trimVelocity: 230, zeroMoments: { cm: ["elevator"], roll: [], yaw: ["rudder"] } }),
    "trimming to level flight at V 230, elevator to Cm = 0, rudder to Cn = 0",
  );
  assert.strictEqual(runDescription({ zeroMoments: { roll: ["aileron"] } }), "trimming aileron to Cl = 0");
});

// T3895: a pull-up with the lift at so many times the weight.
test("Trim's load factor: what may be typed, the request, its words and its warning", () => {
  for (const [text, loadFactor] of [
    ["2", 2],
    [" 2.5 g ", 2.5],
    ["+.5g", 0.5],
    ["-1", -1],
    ["1e1", 10],
    ["0", 0],
  ] as const) {
    assert.deepStrictEqual(loadFactorTarget(text), { loadFactor }, text);
  }
  const error = { error: "a number, the lift over the weight, such as 2 (1 is level flight, below 1 a push-over)" };
  for (const bad of ["", " ", "g", "2 G's", "2 kg", "1,5", "0x10", "Infinity", "1e999", "NaN", "2 3"]) {
    assert.deepStrictEqual(loadFactorTarget(bad), error, bad);
  }
  const u = "file:///a.avl";
  assert.strictEqual(runParams(u, 1, { trimLoadFactor: 0 }).trimLoadFactor, 0);
  assert.ok(!("trimLoadFactor" in runParams(u, 1, { trimVelocity: 30 })));
  // A re-run and a comparison trim again; no modes, a pull-up being no steady flight.
  for (const f of [trimOptions, compareOptions, optionsOf]) {
    assert.deepStrictEqual(f({ trimLoadFactor: 2, trimVelocity: 30, modes: true, fresh: true }), {
      trimVelocity: 30,
      trimLoadFactor: 2,
    });
  }
  assert.deepStrictEqual(trimmedRun({ trimLoadFactor: 2 }, { convergence: true }), {
    trimLoadFactor: 2,
    convergence: true,
  });
  for (const [opts, words] of [
    [{ trimLoadFactor: 2 }, "trimming to a pull-up at 2 g"],
    [{ trimLoadFactor: 0.5 }, "trimming to a push-over at 0.5 g"],
    [{ trimLoadFactor: 1 }, "trimming to level flight"],
    [{ trimLoadFactor: 1, trimVelocity: 30 }, "trimming to level flight at V 30"],
    [
      { trimLoadFactor: 2.5, trimVelocity: 30, trimCg: 0.6, zeroMoments: { cm: ["elevator"] } },
      "trimming to a pull-up at 2.5 g, at V 30, with the center of gravity at x 0.6, elevator to Cm = 0",
    ],
  ] as const) {
    assert.strictEqual(runDescription(opts), words);
  }
  assert.deepStrictEqual(
    TRIM_KINDS.map((k) => k.target),
    ["cl", "velocity", "loadFactor", "own", "cg"],
  );
  const file = path.join(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run", "bd.json");
  const bd = JSON.parse(fs.readFileSync(file, "utf8")) as RunAnswer;
  const level = { CL: 0.7, velocity: 5.64806 };
  assert.strictEqual(
    loadFactorWarning(level, bd, 4),
    "4 g needs CL 2.800 (from the case's CL 0.7 at velocity 5.64806), which needs alpha near 24.0 deg (from the " +
      "last run: CL 0.700 at alpha 2.78 deg, CLa 5.675 per radian); past about 20 deg AVL's linear model is " +
      "unreliable and the trim may not converge",
  );
  assert.strictEqual(loadFactorWarning(level, bd, 2), undefined);
  assert.strictEqual(loadFactorWarning(level, undefined, 4), undefined);
  assert.strictEqual(loadFactorWarning(undefined, bd, 4), undefined);
  assert.strictEqual(loadFactorWarning({ CL: 0.7, velocity: 0 }, bd, 4), undefined);
});

// T3318: or a static margin, from the neutral point of the case's last run.
test("Trim's center of gravity as a static margin", () => {
  const file = path.join(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run", "b737.json");
  const last = JSON.parse(fs.readFileSync(file, "utf8")) as RunAnswer;
  // b737.avl's Cref is 11 ft; AVL prints its neutral point as 68.10878.
  const b737 = marginReference(last, 11);
  assert.ok(b737);
  assert.strictEqual(b737.neutralPoint.toFixed(5), "68.10878");
  // T3914: the trim finds the place (volar trim --static-margin: 66.9993); the box says about where.
  const ahead = "% of Cref ahead of the trimmed case's neutral point";
  assert.deepStrictEqual(placeTarget("10 %", b737), { trimStaticMargin: 10, note: `10 ${ahead}, near x 67.0088` });

  const at = { neutralPoint: 2, cref: 0.5 };
  for (const [text, percent, cg, words] of [
    ["10%", 10, 1.95, `10 ${ahead}`],
    [" +25 % ", 25, 1.875, `25 ${ahead}`],
    ["0%", 0, 2, `0 ${ahead}`],
    ["-1e1 %", -10, 2.05, `10 ${ahead.replace("ahead of", "behind")}`],
  ] as const) {
    assert.deepStrictEqual(placeTarget(text, at), { trimStaticMargin: percent, note: `${words}, near x ${cg}` }, text);
    // It needs no run before it.
    assert.deepStrictEqual(placeTarget(text), { trimStaticMargin: percent, note: words }, text);
  }
  // A place is a place, with or without a run.
  assert.deepStrictEqual(placeTarget("10", at), { trimCg: 10 });
  for (const bad of ["%", " % ", "ten %", "10 % %", "%10", "1,5 %", "1e999 %"]) {
    assert.ok(Object.values(placeTarget(bad, at))[0].toString().startsWith("a number, "), bad);
  }
  // No run, one without derivatives or without a neutral point, no model; AVL's Cref of 1.
  const none = { ...last, derivatives: { cases: [{ neutral_point: null }] } };
  for (const a of [undefined, null, { ...last, derivatives: undefined }, { ...last, derivatives: null }, none]) {
    assert.strictEqual(marginReference(a, 11), undefined);
  }
  assert.strictEqual(marginReference(last, undefined), undefined);
  assert.strictEqual(marginReference(last, 0)?.cref, 1);
  assert.strictEqual(marginReference(last, -3)?.cref, 1);
});

// T3316: Trim's center of gravity: the question, what it takes, the
// run's parameters and what the run says of itself.
test("Trim's center of gravity", () => {
  assert.deepStrictEqual(
    TRIM_KINDS.map((k) => [k.label, k.target]),
    [
      ["Lift coefficient", "cl"],
      ["Velocity", "velocity"],
      ["Load factor", "loadFactor"],
      ["The run case's own constraints", "own"],
      ["Center of gravity", "cg"],
    ],
  );
  for (const [text, cg] of [
    ["67", 67],
    [" -2.5e-1 ", -0.25],
    ["+.5", 0.5],
    ["0", 0],
  ] as const) {
    assert.deepStrictEqual(placeTarget(text), { trimCg: cg }, text);
  }
  const error = {
    error:
      "a number, the center of gravity's x in the .avl file's lengths, such as 0.5, or a static margin, such as 10 %",
  };
  for (const bad of ["", " ", "abc", "67 ft", "1,5", "0x10", "Infinity", "1e999", "NaN"]) {
    assert.deepStrictEqual(placeTarget(bad), error, bad);
  }
  assert.strictEqual(runParams("file:///a.avl", 1, { trimCg: 0 }).trimCg, 0);
  assert.ok(!("trimCg" in runParams("file:///a.avl", 1, { trimCl: 0.5 })));
  assert.deepStrictEqual(trimOptions({ trimCg: -1, convergence: true }), { trimCg: -1 });
  assert.deepStrictEqual(compareOptions({ trimCg: 67, trimCl: 0.5 }), { trimCl: 0.5, trimCg: 67 });
  assert.deepStrictEqual(optionsOf({ trimCg: 67, shear: true }), { trimCg: 67, shear: true });
  // T3914: a static margin goes along with a re-run and a comparison too.
  const margin = { trimStaticMargin: -7.5 };
  for (const f of [trimOptions, compareOptions, optionsOf]) {
    assert.deepStrictEqual(f(margin), margin);
  }
  assert.strictEqual(runParams("file:///a.avl", 1, { trimStaticMargin: 0 }).trimStaticMargin, 0);
  assert.ok(!("trimStaticMargin" in runParams("file:///a.avl", 1, { trimCg: 0 })));
  const asked = { uri: "file:///a.avl", case: 2, answer: null, ...margin };
  assert.strictEqual(forcesParams(asked).trimStaticMargin, -7.5);
  const described = "trimming with the center of gravity at a static margin of -7.5 %";
  assert.strictEqual(runDescription(margin), described);
  assert.strictEqual(runDescription(margin, 1.23456789), described.replace("at a", "at x 1.23457, a"));
  // T3298: a re-run and a comparison take the case by itself again.
  for (const f of [trimOptions, compareOptions, optionsOf]) {
    assert.deepStrictEqual(f({ modes: true, fresh: true }), { modes: true, fresh: true });
    assert.deepStrictEqual(f({ fresh: true }), {});
  }
  assert.ok(
    trimsAlone(
      "volar modes: run case 2 ... (as in one session of AVL: volar modes --fresh takes every case by itself)",
    ),
  );
  for (const none of ["volar modes: run case 1 of bd.run: Cannot trim.", "", null, undefined]) {
    assert.ok(!trimsAlone(none));
  }
  assert.strictEqual(runDescription({ trimCg: 0 }), "trimming with the center of gravity at x 0");
  assert.strictEqual(
    runDescription({ trimCg: 67, trimCl: 0.5, zeroMoments: { cm: ["elevator"] } }),
    "trimming to CL 0.5, with the center of gravity at x 67, elevator to Cm = 0",
  );
});

const plainEvent = { uri: "u", case: 1, answer: null, modes: false };
// T1675: the comparison run of a shown run carries its trim targets (and
// its modes), whatever else the run event holds.
test("a comparison run's parameters", () => {
  const shown = { uri: "file:///a.avl", case: 1, answer: null, trimCl: 0.5, modes: true };
  assert.deepStrictEqual(runParams("file:///a.avl", 2, compareOptions(shown)), {
    textDocument: { uri: "file:///a.avl" },
    case: 2,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
    modes: true,
    trimCl: 0.5,
  });
  const level = {
    uri: "file:///a.avl",
    case: 3,
    answer: null,
    trimVelocity: 7,
    zeroMoments: { cm: [], yaw: ["rudder"] },
  };
  assert.deepStrictEqual(runParams("file:///a.avl", 1, compareOptions(level)), {
    textDocument: { uri: "file:///a.avl" },
    case: 1,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
    trimVelocity: 7,
    zeroMoments: { yaw: ["rudder"] },
  });
  // T2906: and its shear curves.
  assert.deepStrictEqual(compareOptions({ ...plainEvent, shear: true }), { shear: true });
  assert.deepStrictEqual(compareOptions({ shear: false, trimCl: 0.5 }), { trimCl: 0.5 });
  assert.deepStrictEqual(runParams("file:///a.avl", 2, compareOptions(plainEvent)), {
    textDocument: { uri: "file:///a.avl" },
    case: 2,
    derivatives: true,
    elements: true,
    pressures: true,
    criticalMach: true,
  });
});

test("Trim's typed target", () => {
  assert.deepStrictEqual(trimTarget("0.5"), { cl: 0.5 });
  assert.deepStrictEqual(trimTarget("  1.2e-1 "), { cl: 0.12 });
  assert.deepStrictEqual(trimTarget("-.3"), { cl: -0.3 });
  assert.deepStrictEqual(trimTarget("+2."), { cl: 2 });
  assert.deepStrictEqual(trimTarget(""), { cl: undefined });
  assert.deepStrictEqual(trimTarget("   "), { cl: undefined });
  const no = { error: "a number, such as 0.5, or blank for the run case's own constraints" };
  for (const t of ["abc", "0.5.1", "1e400", "Infinity", "NaN", "0x10", "1,5", "--1"]) {
    assert.deepStrictEqual(trimTarget(t), no, t);
  }
});

// T1680: Trim's CL box warns when the CL needs a high alpha.
test("a CL that needs a high alpha warns, from the case's last answer", () => {
  const bd = JSON.parse(
    fs.readFileSync(
      path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests", "run", "bd.json"),
      "utf8",
    ),
  ) as RunAnswer;
  // bd case 1: CL 0.7 at alpha 2.776 deg, CLa 5.6745 per radian.
  const c = (bd.result as { cases: { state: { alpha: number }; totals: { CL: number } }[] }).cases[0];
  const cla = (bd.derivatives as { cases: { derivatives: { CLa: number } }[] }).cases[0].derivatives.CLa;
  assert.strictEqual(HIGH_ALPHA_DEG, 20);
  const needed = c.state.alpha + ((3 - c.totals.CL) / cla) * (180 / Math.PI);
  assert.strictEqual(needed.toFixed(1), "26.0");
  assert.strictEqual(
    highAlphaWarning(bd, 3),
    "CL 3 needs alpha near 26.0 deg (from the last run: CL 0.700 at alpha 2.78 deg, CLa 5.675 per radian); " +
      "past about 20 deg AVL's linear model is unreliable and the trim may not converge",
  );
  // The case's own CL, and CLs within 20 deg either way, don't warn.
  for (const cl of [0.7, 0.5, 2.3, -1.2]) {
    assert.strictEqual(highAlphaWarning(bd, cl), undefined, String(cl));
  }
  assert.ok(highAlphaWarning(bd, -1.6)?.startsWith("CL -1.6 needs alpha near -"));
  // No answer, a failed one, no derivatives, CLa not positive, no CL typed: no warning.
  assert.strictEqual(highAlphaWarning(undefined, 3), undefined);
  assert.strictEqual(highAlphaWarning(null, 3), undefined);
  assert.strictEqual(highAlphaWarning({ ...bd, ok: false }, 3), undefined);
  assert.strictEqual(highAlphaWarning({ ...bd, derivatives: null }, 3), undefined);
  const flat = { cases: [{ derivatives: { CLa: 0 } }] };
  assert.strictEqual(highAlphaWarning({ ...bd, derivatives: flat }, 3), undefined);
  assert.strictEqual(highAlphaWarning(bd, undefined), undefined);
  assert.strictEqual(highAlphaWarning(bd, NaN), undefined);
});

// T1717: Trim's velocity box warns when the level-flight CL needs a high alpha.
test("a velocity whose level-flight CL needs a high alpha warns", () => {
  const root = path.resolve(__dirname, "..", "..", "..", "..", "crates", "volar-lsp", "tests");
  const bd = JSON.parse(fs.readFileSync(path.join(root, "run", "bd.json"), "utf8")) as RunAnswer;
  const cases = JSON.parse(fs.readFileSync(path.join(root, "runcases", "bd.json"), "utf8")) as {
    cases: {
      number: number;
      level?: { CL: number; velocity: number; velocityUnit?: string; lengthUnit?: string; timeUnit?: string };
    }[];
  };
  const level = cases.cases[0].level;
  assert.deepStrictEqual(level, {
    CL: 0.7,
    velocity: 5.64806,
    velocityUnit: "m/s",
    lengthUnit: "m",
    timeUnit: "s",
  });
  // The case's own velocity gives its own CL; half the speed, four times the CL.
  assert.strictEqual(levelFlightCl(level, 5.64806), 0.7);
  assert.strictEqual(levelFlightCl(level, 5.64806 / 2), 0.7 * 4);
  assert.strictEqual(levelFlightCl(level, 10), 0.7 * (5.64806 / 10) ** 2);
  // 3 velocity units: CL 2.481, alpha near 20.8 deg: a warning.
  assert.strictEqual(
    velocityWarning(level, bd, 3),
    "Velocity 3 gives level-flight CL 2.481 (from the case's CL 0.7 at velocity 5.64806), which needs alpha " +
      "near 20.8 deg (from the last run: CL 0.700 at alpha 2.78 deg, CLa 5.675 per radian); past about 20 deg " +
      "AVL's linear model is unreliable and the trim may not converge",
  );
  // 4 velocity units: CL 1.396, alpha near 9.8 deg: none.
  assert.strictEqual(velocityWarning(level, bd, 4), undefined);
  // No answer, no level pair, a zero pair: no warning.
  assert.strictEqual(velocityWarning(level, undefined, 3), undefined);
  assert.strictEqual(velocityWarning(undefined, bd, 3), undefined);
  assert.strictEqual(velocityWarning({ CL: 0, velocity: 5 }, bd, 3), undefined);
  assert.strictEqual(velocityWarning({ CL: 0.7, velocity: 0 }, bd, 3), undefined);
  assert.strictEqual(levelFlightCl(level, 0), undefined);
  // The CL box's text is unchanged by the refactor.
  assert.ok(highAlphaWarning(bd, 3)?.startsWith("CL 3 needs alpha near 26.0 deg"));
});

test("T3201, T3205: the shear curves and the mesh error of a run are its trimmed state's", () => {
  const shear = { shear: true };
  assert.strictEqual(trimmedRun(undefined, shear), undefined);
  assert.strictEqual(trimmedRun({ modes: true, shear: true, zeroMoments: { cm: [] } }, shear), undefined);
  assert.deepStrictEqual(trimmedRun({ trimCl: 0, modes: true, convergence: true }, shear), { trimCl: 0, shear: true });
  assert.deepStrictEqual(trimmedRun({ trimCl: 0.5, modes: true, shear: true }, { convergence: true }), {
    trimCl: 0.5,
    convergence: true,
  });
  assert.deepStrictEqual(trimmedRun({ trimCl: 0.5, convergence: true }, { wholeAngles: true }), {
    trimCl: 0.5,
    wholeAngles: true,
  });
  assert.deepStrictEqual(trimmedRun({ trimCl: 0.5, shear: true }, { downwash: true }), {
    trimCl: 0.5,
    downwash: true,
  });
  // A run compared with one that has the downwash has it too.
  assert.deepStrictEqual(compareOptions({ downwash: true, wholeAngles: true }), { downwash: true });
  const zeroMoments = { cm: ["elevator"] };
  assert.deepStrictEqual(trimmedRun({ trimVelocity: 30, zeroMoments }, shear), {
    trimVelocity: 30,
    zeroMoments,
    shear: true,
  });
});

test("T2919: a run as the results page keeps it, without its answer", () => {
  const at = { uri: "file:///a.avl", case: 3 };
  assert.deepStrictEqual(runShown({ ...at, answer: null, apart: "beta 0" } as RunEvent), { ...at, options: {} });
  const asked = {
    modes: true,
    convergence: true,
    wholeAngles: true,
    downwash: true,
    shear: true,
    trimCl: 0.5,
    zeroMoments: { cm: ["elevator"] },
  };
  assert.deepStrictEqual(runShown({ ...at, answer: null, ...asked } as RunEvent, 2), {
    ...at,
    options: asked,
    with: 2,
  });
  // T2901: compared with another file's case, of the same number too; the file alone says nothing.
  const file = "file:///b.avl";
  assert.deepStrictEqual(runShown(at, 3, file), { ...at, options: {}, with: 3, withFile: file });
  assert.deepStrictEqual(runShown(at, undefined, file), { ...at, options: {} });
  // Run again, it asks for the same.
  assert.deepStrictEqual(runParams(at.uri, 3, runShown({ ...at, ...asked }).options), runParams(at.uri, 3, asked));
});
