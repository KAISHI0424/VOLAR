// Downloads VS Code for the tests with several tries (T3545): GitHub's machines
// now and then get no answer when they ask for its newest version, which
// vscode-test asks once. The tests of the steps after this one then take the
// program found here (.vscode-test.mjs reads VOLAR_TEST_CODE):
// node scripts/get-vscode.mjs [SECONDS BETWEEN THE TRIES...]
import * as fs from "fs";
import { setTimeout as sleep } from "timers/promises";
import { fileURLToPath } from "url";

/** The seconds between the tries. */
const WAITS = [5, 15, 45, 90];
/** The longest a try may take, in seconds: VS Code is over 100 MB. */
const LIMIT = 300;

/** An error in a few words; one without a message of its own (an AggregateError) by what it holds. */
export function inWords(error) {
  const parts =
    error?.errors?.length > 0 ? error.errors.map(inWords) : [error?.message || error?.code || String(error)];
  return [...new Set(parts)].join("; ");
}

/**
 * What `attempt` gives, tried again after each of the `waits` (seconds) when it
 * fails or takes longer than `limit` (seconds); the last failure is thrown.
 */
export async function withTries(attempt, waits, limit, say) {
  for (let k = 0; ; k++) {
    const stop = new AbortController();
    const late = sleep(1000 * limit, undefined, { signal: stop.signal }).then(() => {
      throw new Error(`no answer in ${limit} s`);
    });
    try {
      return await Promise.race([attempt(), late]);
    } catch (error) {
      const words = `try ${k + 1} of ${waits.length + 1}: ${inWords(error)}`;
      if (k === waits.length) {
        throw new Error(words, { cause: error });
      }
      say(`${words}; again in ${waits[k]} s`);
      await sleep(1000 * waits[k]);
    } finally {
      stop.abort();
      late.catch(() => undefined);
    }
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { downloadAndUnzipVSCode } = await import("@vscode/test-electron");
  const given = process.argv.slice(2).map(Number);
  try {
    const waits = given.length > 0 ? given : WAITS;
    const program = await withTries(() => downloadAndUnzipVSCode({}), waits, LIMIT, console.log);
    if (process.env.GITHUB_ENV) {
      fs.appendFileSync(process.env.GITHUB_ENV, `VOLAR_TEST_CODE=${program}\n`);
    }
    console.log(program);
    // A try that was given up may still hold a connection.
    process.exit(0);
  } catch (error) {
    console.error(`get-vscode: ${error.message}`);
    process.exit(1);
  }
}
