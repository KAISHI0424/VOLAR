import * as fs from "fs";

/** Deletes the folder `dir` that a test made. Windows refuses while anything
 * still has it open, such as a watcher or a run that has just ended, and that
 * may wait for this extension host to let go: so the retries (11 seconds in
 * all) leave the host free to work, as `fs.rmSync` does not (T3567). */
export const removeFolder = async (dir: string): Promise<void> => {
  try {
    await fs.promises.rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  } catch (e) {
    const left = fs.existsSync(dir) ? fs.readdirSync(dir).join(", ") : "nothing";
    throw new Error(`can't delete ${dir}, which holds ${left || "nothing"}: ${String(e)}`);
  }
};
