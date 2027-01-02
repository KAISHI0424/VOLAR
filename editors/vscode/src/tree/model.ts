// The `volar/model` answer, as documented in docs/vscode-model.md (T505).

export interface Use {
  readonly surface: string;
  readonly section: number;
  readonly line: number;
}

export interface Item {
  readonly name: string;
  readonly line: number;
}

export interface Section {
  readonly index: number;
  readonly detail: string | null;
  /** T2584: the airfoil in words, null for a flat section. */
  readonly airfoil?: string | null;
  readonly line: number;
  readonly endLine: number;
  readonly controls: readonly Item[];
  readonly designs: readonly Item[];
}

export interface Surface {
  readonly name: string;
  readonly detail: string | null;
  readonly line: number;
  readonly endLine: number;
  /** T2971: the numbers of its sections without a thickness: Export STL leaves the surface out for any of them. */
  readonly noThickness?: readonly number[];
  /** T3087: the editor's note on a surface without vortex elements; only such a surface has it. */
  readonly noVortices?: string;
  /** T4048: the editor's notes on a surface that is half a wing or a turned fin; only such a surface has them. */
  readonly doubts?: readonly string[];
  readonly sections: readonly Section[];
}

export interface Body {
  readonly name: string;
  readonly detail: string | null;
  readonly line: number;
  readonly endLine: number;
}

export interface Variable {
  readonly name: string;
  readonly uses: readonly Use[];
}

export interface Model {
  readonly schema: number;
  readonly status: "loaded" | "error";
  readonly error: { readonly line: number; readonly column: number; readonly message: string } | null;
  readonly warnings: number;
  readonly title: { readonly name: string; readonly line: number; readonly endLine: number } | null;
  readonly header: {
    readonly title: string;
    readonly mach: number;
    readonly sref: number;
    readonly cref: number;
    readonly bref: number;
  } | null;
  readonly summary: {
    readonly bodies: number;
    readonly surfaces: number;
    readonly strips: number;
    readonly vortices: number;
    readonly controls: number;
    readonly designs: number;
  } | null;
  readonly surfaces: readonly Surface[];
  readonly bodies: readonly Body[];
  readonly controls: readonly Variable[];
  readonly designs: readonly Variable[];
}

/** The schema version this extension reads. */
export const SCHEMA = 1;

/** One run case of a `volar/runCases` answer (T119). */
export interface RunCase {
  readonly number: number;
  readonly title: string;
  /** The variables trimmed to a constraint other than their own value. */
  readonly trim: readonly string[];
  /** T1676: each of those variables' constraint and target value. */
  readonly constraints?: readonly { readonly variable: string; readonly constraint: string; readonly value: number }[];
  /**
   * T2835: the same for each variable, trimmed or not, whose constraint or
   * value differs between the cases of this title and these trims.
   */
  readonly apart?: readonly { readonly variable: string; readonly constraint: string; readonly value: number }[];
  /**
   * T1717: the case's level-flight CL and velocity (its `CL =` and
   * `velocity =` values); T1718: and the velocity's unit; T2858: the
   * length's and the time's.
   */
  readonly level?: {
    readonly CL: number;
    readonly velocity: number;
    readonly velocityUnit?: string;
    readonly lengthUnit?: string;
    readonly timeUnit?: string;
  };
  /** T3316: the x of its center of gravity (`X_cg =`), in the .avl file's lengths. */
  readonly xCg?: number;
  /** T3571: why no command can trim the case, where none can. */
  readonly cantTrim?: string;
}

/** The `volar/runCases` answer (T119, docs/vscode-model.md). */
export interface RunCases {
  readonly schema: number;
  /** The `.run` file read, or null without one (AVL's default case). */
  readonly run: string | null;
  readonly cases: readonly RunCase[];
  /** Why there are no cases, or null. */
  readonly error: string | null;
}
