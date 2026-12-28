// T3388: a panel's requests to the server, of which only the newest of a kind
// counts: a new value typed while the program works on the old one ends that
// run (`$/cancelRequest`, T3383) instead of waiting for it.

/** What ends a request: a `vscode.CancellationTokenSource`. */
interface Stop<Token> {
  readonly token: Token;
  cancel(): void;
}

export class Latest<Token> {
  private readonly running = new Map<string, Stop<Token>>();

  constructor(private readonly newStop: () => Stop<Token>) {}

  /**
   * What `send` gives for a request of the kind `kind`, ending the one of that
   * kind before it; undefined once a later one, or `end`, has ended this one.
   */
  async ask<T>(kind: string, send: (token: Token) => Promise<T>): Promise<T | undefined> {
    this.running.get(kind)?.cancel();
    const stop = this.newStop();
    this.running.set(kind, stop);
    const counts = () => this.running.get(kind) === stop;
    try {
      const answer = await send(stop.token);
      return counts() ? answer : undefined;
    } catch (e) {
      if (counts()) {
        throw e;
      }
      return undefined;
    } finally {
      if (counts()) {
        this.running.delete(kind);
      }
    }
  }

  /** Ends every request. */
  end(): void {
    const stops = [...this.running.values()];
    this.running.clear();
    stops.forEach((s) => s.cancel());
  }
}
