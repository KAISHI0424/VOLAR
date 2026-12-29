// T3545: scripts/get-vscode.mjs, which downloads VS Code on GitHub's machines
// before the tests, with a stand-in for the package that downloads it.

import * as assert from "node:assert";
import { spawnSync } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(__dirname, "../..");
const SCRIPT = path.join(ROOT, "scripts", "get-vscode.mjs");
const script = async () =>
  (await import(pathToFileURL(SCRIPT).href)) as {
    inWords: (error: unknown) => string;
    withTries: <T>(
      attempt: () => Promise<T>,
      waits: number[],
      limit: number,
      say: (line: string) => void,
    ) => Promise<T>;
  };

/** What GitHub's machine had on #768: an AggregateError without a message. */
const timeOut = () => new AggregateError([4, 6].map(() => Object.assign(new Error(""), { code: "ETIMEDOUT" })));

test("a download is tried again until it answers, or until the tries are used up", async () => {
  const { withTries } = await script();
  for (const [failures, tries] of [
    [0, 1],
    [2, 3],
    [3, 4],
    [4, 4],
  ]) {
    const said: string[] = [];
    let calls = 0;
    const attempt = () => (++calls <= failures ? Promise.reject(timeOut()) : Promise.resolve("code"));
    const run = withTries(attempt, [0.001, 0.002, 0.003], 60, (line) => said.push(line));
    if (failures < 4) {
      assert.strictEqual(await run, "code");
    } else {
      await assert.rejects(run, { message: "try 4 of 4: ETIMEDOUT" });
    }
    assert.strictEqual(calls, tries);
    const lines = [1, 2, 3].map((k) => `try ${k} of 4: ETIMEDOUT; again in 0.00${k} s`);
    assert.deepStrictEqual(said, lines.slice(0, tries - 1));
  }
});

test("a download that never answers is given up and tried again", async () => {
  const { withTries } = await script();
  const said: string[] = [];
  let calls = 0;
  const attempt = () => (++calls === 1 ? new Promise<string>(() => undefined) : Promise.resolve("code"));
  assert.strictEqual(await withTries(attempt, [0], 0.05, (line) => said.push(line)), "code");
  assert.deepStrictEqual(said, ["try 1 of 2: no answer in 0.05 s; again in 0 s"]);
  const never = () => new Promise<string>(() => undefined);
  await assert.rejects(
    withTries(never, [], 0.01, () => undefined),
    { message: "try 1 of 1: no answer in 0.01 s" },
  );
});

test("an error in words", async () => {
  const { inWords } = await script();
  assert.strictEqual(inWords(new Error("no such host")), "no such host");
  assert.strictEqual(inWords(timeOut()), "ETIMEDOUT");
  assert.strictEqual(inWords(new AggregateError([new Error("a"), timeOut(), new Error("b")])), "a; ETIMEDOUT; b");
  assert.strictEqual(inWords("text"), "text");
  assert.strictEqual(inWords(undefined), "undefined");
});

test("the script tells the next steps which program it downloaded", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "volar-get-vscode-"));
  try {
    const made = path.join(dir, "node_modules", "@vscode", "test-electron");
    fs.mkdirSync(made, { recursive: true });
    // Fails as often as FAILURES says, and leaves a timer that keeps Node running.
    fs.writeFileSync(
      path.join(made, "index.js"),
      `let calls = 0;
exports.downloadAndUnzipVSCode = async () => {
  setInterval(() => undefined, 1000);
  if (++calls <= Number(process.env.FAILURES)) throw new Error("no answer " + calls);
  return "/a folder/code";
};
`,
    );
    const own = path.join(dir, "get-vscode.mjs");
    fs.copyFileSync(SCRIPT, own);
    const steps = path.join(dir, "env");
    fs.writeFileSync(steps, "A=1\n");
    const run = (failures: number) => {
      const env = { ...process.env, FAILURES: `${failures}`, GITHUB_ENV: steps };
      // The script's own path is real, as Node's import.meta.url is.
      const done = spawnSync(process.execPath, [fs.realpathSync(own), "0.01", "0.02"], { env, encoding: "utf8" });
      return [done.status, done.stdout, done.stderr];
    };
    const said = "try 1 of 3: no answer 1; again in 0.01 s\ntry 2 of 3: no answer 2; again in 0.02 s\n";
    assert.deepStrictEqual(run(3), [1, said, "get-vscode: try 3 of 3: no answer 3\n"]);
    assert.strictEqual(fs.readFileSync(steps, "utf8"), "A=1\n");
    assert.deepStrictEqual(run(2), [0, `${said}/a folder/code\n`, ""]);
    assert.strictEqual(fs.readFileSync(steps, "utf8"), "A=1\nVOLAR_TEST_CODE=/a folder/code\n");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("GitHub's jobs download it before both ways to run the tests, and the tests take it", () => {
  const text = (...at: string[]) => fs.readFileSync(path.join(ROOT, ...at), "utf8").replaceAll("\r\n", "\n");
  const steps = text("..", "..", ".github", "workflows", "vscode.yml").split("\n      - ");
  const of = (words: string) => steps.flatMap((step, k) => (step.includes(words) ? [k] : []));
  const [download, tests] = [of("run: node scripts/get-vscode.mjs"), of("npm test\n")];
  assert.deepStrictEqual([download.length, tests.length], [1, 2]);
  assert.ok(download[0] < tests[0]);
  // On every machine that runs them.
  assert.ok(steps[download[0]].includes("if: matrix.arch == runner.arch\n"));
  assert.ok(tests.every((k) => steps[k].includes("if: matrix.arch == runner.arch && ")));
  assert.ok(text(".vscode-test.mjs").includes("VOLAR_TEST_CODE: code"));
});
