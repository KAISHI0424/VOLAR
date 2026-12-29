// T3597: files written whole or not at all. A disk that is full, or a share
// that goes, stops a write in the middle: what is there of a new file is
// removed, and a file that was there gets its bytes back. No `vscode` here:
// save-file.ts has the extension's messages.

import * as fs from "node:fs";

/** What {@link writeWhole} does with files: VS Code's, or this machine's ({@link LOCAL}). */
export interface Disk<F> {
  /** Whether something is at `file`; fails, or says no, when nothing is. */
  there(file: F): PromiseLike<boolean>;
  read(file: F): PromiseLike<Uint8Array>;
  write(file: F, data: Uint8Array): PromiseLike<void>;
  remove(file: F): PromiseLike<void>;
}

/** This machine's files, by path. */
export const LOCAL: Disk<string> = {
  there: (file) => fs.promises.stat(file).then(() => true),
  read: (file) => fs.promises.readFile(file),
  write: (file, data) => fs.promises.writeFile(file, data),
  remove: (file) => fs.promises.rm(file, { force: true }),
};

/** What an error says. */
export const reason = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** What `asked` gives, or undefined when it fails. */
const got = async <T>(asked: PromiseLike<T>): Promise<T | undefined> => {
  try {
    return await asked;
  } catch {
    return undefined;
  }
};

/** Writes `data` to `file`, over what is there; undefined, or why it is not written. */
export async function writeWhole<F>(disk: Disk<F>, file: F, data: Uint8Array): Promise<string | undefined> {
  const there = (await got(disk.there(file))) ?? false;
  const before = there ? await got(disk.read(file)) : undefined;
  try {
    await disk.write(file, data);
    return undefined;
  } catch (e) {
    if (!there) {
      await got(disk.remove(file));
    }
    if (before === undefined) {
      return reason(e);
    }
    const back = await got(disk.write(file, before).then(() => true));
    return back ? `${reason(e)}; the file that was there is as before` : reason(e);
  }
}

/** Writes `text` to a file that is not there yet, never over another one; throws why when it can't. */
export async function writeNewFile(
  file: string,
  text: string,
  write: (file: string, text: string) => Promise<void> = (f, t) => fs.promises.writeFile(f, t, { flag: "wx" }),
): Promise<void> {
  const there = fs.existsSync(file);
  try {
    await write(file, text);
  } catch (e) {
    if (!there && (e as NodeJS.ErrnoException).code !== "EEXIST") {
      await got(LOCAL.remove(file));
    }
    throw e;
  }
}
