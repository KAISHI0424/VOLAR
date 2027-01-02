// T3157: the answers of the volar program that the unit tests write by hand
// hold only keys that the program writes. The tests' own sources are read
// (as TypeScript, nothing runs): every object or list written out as the
// value of a key that docs/schema has, such as `cases`, `modes`, `strips` or
// `summary`, must fit one of the places where the schemas have that key. A
// hand-written answer may leave out what its test does not need, so missing
// keys are no error, and a value that is a variable or a call is not looked
// into.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { test } from "node:test";
import * as ts from "typescript";

const ROOT = path.resolve(__dirname, "..", "..");
const SOURCES = path.join(ROOT, "src", "unit-test");
const DOCS = path.resolve(ROOT, "..", "..", "docs", "schema");

/** Keys of `volar/run`'s answer and of the sweep editor's replies that hold a whole answer of the program. */
const WHOLE: Record<string, readonly string[]> = {
  result: ["solve", "stall"],
  derivatives: ["derivs"],
  modes: ["modes"],
  shear: ["shear"],
  summary: ["sweep-summary"],
};

/** Keys that the pages and the language server use for things of their own too. */
const OWN: Record<string, string> = {
  at: "a note's place in a plot",
  bodies: "volar/geometry's bodies",
  columns: "volar/sweep's columns, with their lines",
  derived: "volar/sweep's derived values",
  extended_polars: "volar/sweep's note",
  first: "a question of the sweep editor",
  held: "volar/sweep's names",
  limits: "the marks of a plot",
  mach_warnings: "volar/sweep's marks, with their lines",
  mass: "a row of the companion files",
  moved: "a plot's window",
  no_flap_table: "volar/sweep's note",
  parameters: "volar/sweep's parameters",
  polar_warnings: "volar/sweep's warnings",
  case_notes: "volar/sweep's notes",
  split_wings: "volar/sweep's notes",
  reference_doubts: "volar/sweep's notes",
  polars: "volar/sweep's polars",
  rows: "a table's rows",
  run: "a row of the companion files",
  stations: "the table of a chart's curve",
  thinnest: "volar/stlFacts",
};

/** The tests of the 3D view's drawing: their `surfaces` are those of `volar/geometry`, the server's answer. */
const GEOMETRY = /^geometry/;

/** What is wrong on purpose, or not an answer of the program: the file and a part of the line. */
const ON_PURPOSE: readonly (readonly [string, string])[] = [
  // Answers that can't be animated.
  ["animation.test.ts", 'Bref: "inf"'],
  ["animation.test.ts", 'alpha: "nan"'],
  ["animation.test.ts", 'im: "nan"'],
  // Strips as `volar/geometry` has them: their corners.
  ["colour.test.ts", "strips: [quad(0)"],
  ["colour.test.ts", "strips: [square"],
  // An answer without lists of surfaces.
  ["nodes.test.ts", "surfaces: 7"],
  // `volar/runCases`, the server's answer.
  ["nodes.test.ts", "cantTrim: why"],
  // What the Trefftz plot keeps of a strip.
  ["numbers.test.ts", "view.stripLines("],
  // Any answer at all.
  ["run.test.ts", "result: { a: 1 }"],
  // A curve of the page's own.
  ["stall.test.ts", 'onset: { alpha: 19, at: "" }'],
];

interface Schema {
  readonly $ref?: string;
  readonly $defs?: Record<string, Schema>;
  readonly type?: string | readonly string[];
  readonly enum?: readonly unknown[];
  readonly properties?: Record<string, Schema>;
  readonly additionalProperties?: boolean | Schema;
  readonly items?: Schema;
  readonly oneOf?: readonly Schema[];
  readonly anyOf?: readonly Schema[];
}

/** A place of a schema: the document it stands in (for `$ref`) and its part. */
interface Place {
  readonly root: Schema;
  readonly schema: Schema;
}

/** The place, or its alternatives, without `$ref`. */
function alternatives({ root, schema }: Place): Place[] {
  if (schema.$ref !== undefined) {
    const def = root.$defs?.[schema.$ref.replace("#/$defs/", "")];
    assert.ok(def, schema.$ref);
    return alternatives({ root, schema: def });
  }
  const some = [...(schema.oneOf ?? []), ...(schema.anyOf ?? [])];
  return some.length === 0 ? [{ root, schema }] : some.flatMap((s) => alternatives({ root, schema: s }));
}

/** What is written, without `as ...` and parentheses. */
function bare(node: ts.Expression): ts.Expression {
  return ts.isAsExpression(node) || ts.isParenthesizedExpression(node) || ts.isSatisfiesExpression(node)
    ? bare(node.expression)
    : node;
}

function keyOf(p: ts.ObjectLiteralElementLike): string | undefined {
  return p.name !== undefined && (ts.isIdentifier(p.name) || ts.isStringLiteral(p.name)) ? p.name.text : undefined;
}

/** The JSON type of a written value; undefined for a variable, a call, ... */
function kindOf(node: ts.Expression): string | undefined {
  if (ts.isObjectLiteralExpression(node)) {
    return "object";
  }
  if (ts.isArrayLiteralExpression(node)) {
    return "array";
  }
  if (ts.isStringLiteral(node)) {
    return "string";
  }
  if (ts.isNumericLiteral(node) || (ts.isPrefixUnaryExpression(node) && ts.isNumericLiteral(node.operand))) {
    return "number";
  }
  if (node.kind === ts.SyntaxKind.NullKeyword) {
    return "null";
  }
  return node.kind === ts.SyntaxKind.TrueKeyword || node.kind === ts.SyntaxKind.FalseKeyword ? "boolean" : undefined;
}

/** What of `node` the place does not have, for the alternative that fits best; none: it fits. */
function misfits(place: Place, node: ts.Expression, at: string): string[] {
  const all = alternatives(place).map((p) => misfitsOne(p, bare(node), at));
  return all.reduce((a, b) => (b.length < a.length ? b : a));
}

function misfitsOne({ root, schema }: Place, node: ts.Expression, at: string): string[] {
  const kind = kindOf(node);
  const types = schema.type === undefined ? [] : [schema.type].flat();
  if (kind !== undefined && types.length > 0) {
    if (!types.includes(kind) && !(kind === "number" && types.includes("integer"))) {
      return [`${at} is ${types.join(" or ")}, not ${kind}`];
    }
  }
  if (ts.isStringLiteral(node) && schema.enum !== undefined && !schema.enum.includes(node.text)) {
    return [`${at} is never "${node.text}"`];
  }
  if (ts.isArrayLiteralExpression(node)) {
    const items = schema.items;
    return items === undefined
      ? []
      : node.elements.flatMap((e, k) =>
          ts.isSpreadElement(e) ? [] : misfits({ root, schema: items }, e, `${at}[${k}]`),
        );
  }
  if (!ts.isObjectLiteralExpression(node)) {
    return [];
  }
  return node.properties.flatMap((p) => {
    const key = keyOf(p);
    if (key === undefined) {
      return [];
    }
    const more = schema.additionalProperties;
    const part = schema.properties?.[key] ?? (typeof more === "object" ? more : undefined);
    if (part === undefined) {
      return [`${at}.${key} is not a key of the program's`];
    }
    return ts.isPropertyAssignment(p) ? misfits({ root, schema: part }, p.initializer, `${at}.${key}`) : [];
  });
}

/** Where the schemas have each key whose value is an object or holds objects. */
function placesByKey(): Map<string, Place[]> {
  const places = new Map<string, Place[]>();
  const add = (key: string, place: Place) => places.set(key, [...(places.get(key) ?? []), place]);
  const holds = (place: Place): boolean =>
    alternatives(place).some(
      ({ root, schema }) =>
        schema.properties !== undefined ||
        typeof schema.additionalProperties === "object" ||
        (schema.items !== undefined && holds({ root, schema: schema.items })),
    );
  const schemas = new Map<string, Schema>();
  for (const f of fs.readdirSync(DOCS).filter((f) => f.endsWith(".schema.json"))) {
    const root = JSON.parse(fs.readFileSync(path.join(DOCS, f), "utf8")) as Schema;
    schemas.set(f.replace(".schema.json", ""), root);
    const walk = (schema: Schema) => {
      for (const [key, part] of Object.entries(schema.properties ?? {})) {
        if (holds({ root, schema: part })) {
          add(key, { root, schema: part });
        }
        walk(part);
      }
      const inside = [schema.items, schema.additionalProperties, ...(schema.oneOf ?? []), ...(schema.anyOf ?? [])];
      for (const s of [...inside, ...Object.values(schema.$defs ?? {})]) {
        if (typeof s === "object") {
          walk(s);
        }
      }
    };
    walk(root);
  }
  for (const [key, names] of Object.entries(WHOLE)) {
    for (const name of names) {
      const root = schemas.get(name);
      assert.ok(root, name);
      add(key, { root, schema: root });
    }
  }
  return places;
}

/** An answer written out in a source: its line, and what of it the program never writes. */
interface Written {
  readonly line: number;
  readonly text: string;
  readonly key: string;
  readonly wrong: string[];
}

function writtenIn(name: string, source: string, places: Map<string, Place[]>): Written[] {
  const file = ts.createSourceFile(name, source, ts.ScriptTarget.Latest, true);
  const lines = source.split("\n");
  const out: Written[] = [];
  const walk = (node: ts.Node) => {
    if (ts.isPropertyAssignment(node)) {
      const key = keyOf(node) ?? "";
      const value = bare(node.initializer);
      const written =
        (ts.isObjectLiteralExpression(value) && value.properties.length > 0) ||
        (ts.isArrayLiteralExpression(value) && value.elements.some((e) => ts.isObjectLiteralExpression(bare(e))));
      const known = Object.hasOwn(OWN, key) ? undefined : places.get(key);
      if (written && known !== undefined) {
        const all = known.map((p) => misfits(p, value, key));
        const { line } = file.getLineAndCharacterOfPosition(node.getStart());
        const wrong = all.reduce((a, b) => (b.length < a.length ? b : a));
        out.push({ line: line + 1, text: lines[line], key, wrong });
      }
    }
    ts.forEachChild(node, walk);
  };
  walk(file);
  return out;
}

test("T3157: the answers written by hand hold only what the program writes", () => {
  const places = placesByKey();
  const used = new Set<number>();
  const keys = new Set<string>();
  let count = 0;
  const wrong: string[] = [];
  for (const f of fs.readdirSync(SOURCES).filter((f) => f.endsWith(".ts") && !GEOMETRY.test(f))) {
    for (const w of writtenIn(f, fs.readFileSync(path.join(SOURCES, f), "utf8"), places)) {
      count += 1;
      keys.add(w.key);
      if (w.wrong.length === 0) {
        continue;
      }
      const k = ON_PURPOSE.findIndex(([file, part]) => file === f && w.text.includes(part));
      if (k < 0) {
        wrong.push(`${f}:${w.line}: ${w.wrong.join("; ")}`);
      }
      used.add(k);
    }
  }
  assert.deepStrictEqual(wrong, []);
  assert.deepStrictEqual(
    ON_PURPOSE.filter((_, k) => !used.has(k)),
    [],
    "no longer there, or right now",
  );
  // It does look: hundreds of answers, of every kind.
  assert.ok(count > 200, String(count));
  for (const key of ["cases", "modes", "surfaces", "strips", "totals", "result", "summary"]) {
    assert.ok(keys.has(key), key);
  }
});

test("T3157: a misspelt key, a wrong kind and a word that is never written are found", () => {
  const places = placesByKey();
  const wrong = (source: string) => writtenIn("x.ts", source, places).map((w) => w.wrong);
  assert.deepStrictEqual(wrong("f({ cases: [{ case: 1, modes: [{ name: 'phugoid', re: -1, im: x }] }] })"), [[], []]);
  assert.deepStrictEqual(wrong("f({ modes: [{ name: 'phugoid', damping: 1 }] })"), [
    ["modes[0].damping is not a key of the program's"],
  ]);
  assert.deepStrictEqual(wrong("f({ modes: [{ name: 'fugoid' }] })"), [['modes[0].name is never "fugoid"']]);
  assert.deepStrictEqual(wrong("f({ modes: [{ re: '1' }] as Mode[] })"), [["modes[0].re is number, not string"]]);
  // A variable, a call and a spread are not looked into; a key of the pages' own is none of the program's.
  assert.deepStrictEqual(wrong("f({ modes: [{ ...m, re: g(1), im }], notes: [{ a: 1 }] })"), [[]]);
});
