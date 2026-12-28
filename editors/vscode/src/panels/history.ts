// The results panel's run history (T1621, T1636): what a new run of the
// shown case is compared with, the run just before or a pinned baseline.
// Free of the vscode module so unit tests can load it.

import type { DifferenceMode } from "../settings";
import { fileNameOf, withDifferences, type Results } from "./results-tables";

export class RunHistory {
  private key: string | undefined;
  /** The last tables of the case, without differences. */
  private plain: Results | undefined;
  /** T1636: the pinned baseline of the case, if any. */
  private pinned: Results | undefined;
  /** T1653: the other run case the case is compared with, if any. */
  private other: number | undefined;
  /** T2901: that case's file, when it isn't the shown case's own. */
  private otherFile: string | undefined;
  /** T1684: what the last run was compared with (for a redraw in the other mode). */
  private base: Results | undefined;
  /** T2903: whether that was the pinned baseline (it may be unpinned since). */
  private basePinned = false;

  /**
   * The tables to show for a run of case `key` (file and case number):
   * compared with the pinned baseline, else with the case's last tables;
   * another case starts afresh (and drops the pin). A run without tables
   * (a failure) is shown as it is and keeps the last tables.
   */
  next(key: string, fresh: Results, mode: DifferenceMode = "absolute"): Results {
    if (key !== this.key) {
      this.key = key;
      this.plain = undefined;
      this.pinned = undefined;
      this.compareWith(undefined);
    }
    const before = this.pinned ?? this.plain;
    const compare = before !== undefined && before.tables.length > 0 && fresh.tables.length > 0;
    const shown = compare ? withDifferences(fresh, before, mode) : fresh;
    this.base = compare ? before : undefined;
    this.basePinned = this.pinned !== undefined;
    if (fresh.tables.length > 0 || this.plain === undefined) {
      this.plain = fresh;
    }
    return this.mark(shown);
  }

  /**
   * T1684: the last run compared again in difference mode `mode` (the
   * same tables it was compared with), or undefined when it wasn't compared.
   */
  again(mode: DifferenceMode): Results | undefined {
    return this.base === undefined || this.plain === undefined
      ? undefined
      : this.mark(withDifferences(this.plain, this.base, mode));
  }

  /** The last tables without differences (the Clear differences button; T1653: it also ends a comparison with another case). */
  cleared(): Results | undefined {
    this.compareWith(undefined);
    this.base = undefined;
    return this.plain === undefined ? undefined : this.mark(this.plain);
  }

  /** The last tables without differences, keeping any comparison (T1642: the base of one). */
  get last(): Results | undefined {
    return this.plain === undefined ? undefined : this.mark(this.plain);
  }

  /** T1653: compare later runs of the case with run case `n` (T2901: of `file`) until cleared or another case is shown. */
  compareWith(n: number | undefined, file?: string): void {
    this.other = n;
    this.otherFile = file;
  }

  /** T2919: after a restart, take up the comparison of case `key`'s runs with run case `n` (T2901: of `file`); nothing once a run was shown. */
  resume(key: string, n: number, file?: string): void {
    if (this.key === undefined) {
      this.key = key;
      this.compareWith(n, file);
    }
  }

  /** T3504: the files got the names that `now` gives. */
  renamed(now: (uri: string) => string): void {
    this.key = this.key?.replace(/(?<=^\d+ ).*$/, now);
    this.otherFile = this.otherFile && now(this.otherFile);
  }

  /** T1653: the other run case the case is compared with, or undefined. */
  get comparing(): number | undefined {
    return this.other;
  }

  /** T2901: the file of {@link comparing}, or undefined for the shown case's own. */
  get comparingFile(): string | undefined {
    return this.otherFile;
  }

  /** T2903: the baseline the last run is compared with (undefined: none, or the run before it). */
  get pinnedBase(): Results | undefined {
    return this.basePinned ? this.base : undefined;
  }

  /** T1636: pin the last tables as the baseline; false when there are none. */
  pin(): boolean {
    if (this.plain === undefined || this.plain.tables.length === 0) {
      return false;
    }
    this.pinned = this.plain;
    return true;
  }

  /** T1636: drop the baseline (later runs compare with the run before); false when none was pinned. */
  unpin(): boolean {
    const was = this.pinned !== undefined;
    this.pinned = undefined;
    return was;
  }

  /** Whether a baseline is pinned. */
  get isPinned(): boolean {
    return this.pinned !== undefined;
  }

  private mark(r: Results): Results {
    return withPinned(r, this.pinned !== undefined);
  }
}

/** `r` marked as compared with a pinned baseline, or not (T1636: the Pin button reads "Unpin" then). */
export function withPinned(r: Results, pinned: boolean): Results {
  const rest = { ...r };
  delete (rest as { pinned?: boolean }).pinned;
  return pinned ? { ...rest, pinned: true } : rest;
}

/**
 * T1642: `now` (tables without differences) with each number's difference
 * from the tables of run case `n`, `other`, marked as compared with it
 * (T2901: `of` the file `file`; T2961: with the run cases of the files `cases`).
 */
export function comparedCases(
  now: Results,
  other: Results,
  n: number,
  as?: string,
  mode: DifferenceMode = "absolute",
  file?: string,
  cases?: string,
): Results {
  const name = file === undefined ? undefined : fileNameOf(file);
  return {
    ...withDifferences(now, other, mode),
    comparedWith: n,
    ...(as === undefined ? {} : { comparedAs: as }),
    ...(name === undefined ? {} : { comparedFile: cases === undefined ? name : `${name} with ${cases}` }),
  };
}
