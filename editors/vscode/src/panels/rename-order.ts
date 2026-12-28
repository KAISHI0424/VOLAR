// T3495: which form a rename of files closed. VS Code tells of the rename, of
// the tabs it closes for it and of the new name's text tab in no fixed order
// (a slow machine told of the rename first), so each is kept for a while and
// the match looked for after every one of them.

/** How long before a rename is told of its editors may have closed, ms. */
export const JUST_CLOSED = 5000;

/** How long after it they may close, and the new name's text come on show, ms. */
export const SWAPPED = 5000;

/** How far apart a rename closes a file's own two tabs, at most (it takes a few milliseconds), ms. */
export const TOGETHER = 1000;

/** A tab that closed: its file, the group it was in, whether it was the form, and when. */
export interface ClosedTab {
  scheme: string;
  path: string;
  column: number;
  form: boolean;
  at: number;
}

/** One file (or folder) of a rename. */
export interface RenamedFile {
  scheme: string;
  from: string;
  to: string;
}

/** The new path of `path` once `from` (it, or a folder it is in) is called `to`; undefined when it isn't renamed. */
export function renamedPath(path: string, from: string, to: string): string | undefined {
  return path === from ? to : path.startsWith(`${from}/`) ? to + path.slice(from.length) : undefined;
}

/** T3503: what the renames `files` (addresses of files or folders) make of an address: the new one, or the same. */
export function newNames(files: readonly { readonly from: string; readonly to: string }[]): (uri: string) => string {
  return (uri) => {
    for (const { from, to } of files) {
      const now = renamedPath(uri, from, to);
      if (now !== undefined) {
        return now;
      }
    }
    return uri;
  };
}

export class RenameOrder {
  private tabs: ClosedTab[] = [];
  private files: (RenamedFile & { at: number })[] = [];

  /** For files whose new name matches `named`. */
  constructor(private readonly named: RegExp) {}

  closed(tab: ClosedTab): void {
    this.tabs.push(tab);
  }

  renamed(file: RenamedFile, at: number): void {
    this.files.push({ ...file, at });
  }

  /**
   * A form that a rename closed and whose new name `isShown` as text in the
   * form's place, once; undefined while there is none.
   */
  next(now: number, isShown: (path: string, form: ClosedTab) => boolean): ClosedTab | undefined {
    this.tabs = this.tabs.filter(({ at }) => now - at < JUST_CLOSED + SWAPPED);
    this.files = this.files.filter(({ at }) => now - at < SWAPPED);
    const found = this.tabs.findIndex(
      (tab) =>
        tab.form &&
        this.files.some((file) => {
          const path = file.scheme === tab.scheme ? renamedPath(tab.path, file.from, file.to) : undefined;
          return path !== undefined && file.at - tab.at < JUST_CLOSED && this.named.test(path) && isShown(path, tab);
        }),
    );
    return found < 0 ? undefined : this.tabs.splice(found, 1)[0];
  }

  /** Whether the file's text was open beside its `form`, and closed with it. */
  hadText(form: ClosedTab): boolean {
    return this.tabs.some(
      (tab) =>
        !tab.form &&
        tab.column === form.column &&
        tab.scheme === form.scheme &&
        tab.path === form.path &&
        Math.abs(tab.at - form.at) < TOGETHER,
    );
  }
}
