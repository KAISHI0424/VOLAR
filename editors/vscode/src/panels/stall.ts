// T3009: the stall curve panel: a webview that draws a run case's lift curve
// past stall (media/stall.js) from the server's `volar/stall` answer, with
// the section polars beside the file.

import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { ranPolars, withoutForces, type RunAnswer } from "../commands/report";
import { NEW_POLARS_COMMAND } from "../commands/polars";
import { openForServer } from "../commands/run";
import { PlotPanel, fileName, type PlotPlace } from "./plot";
import { casesApart } from "./ran-files";

export const STALL_VIEW_TYPE = "volar.stall";

/** The angles solved at first (`volar stall --alpha`): every degree up to 20. */
export const STALL_ALPHAS = "0:20:21";

const PAGE = {
  viewType: STALL_VIEW_TYPE,
  title: "VOLAR Stall Curve",
  script: "stall-panel.js",
  body: `<div id="note" role="status" hidden></div>
<div id="start" hidden><button id="polars" title="Writes the file with a line for each section, for you to fill in"></button></div>
<div id="past" hidden><button id="carry" title="Ticks &quot;carry the polars on&quot; (volar stall --extend-polars): polars that end past stall go on to 90 degrees, to a flat plate's lift and drag">Carry the polars on</button></div>
<div id="slow" hidden><button id="speeds" title="Ticks &quot;each angle at its own speed&quot; (volar stall --own-speed): the polars then go with the speed that the airplane glides at">Each angle at its own speed</button></div>
<div id="toolbar" role="toolbar" aria-label="Stall curve plot"><div id="solved" role="group" aria-label="Angles"><label>angles <input id="angles" title="The angles of attack (deg) in the order solved: numbers and ranges FROM:TO:COUNT, apart by commas, such as 0:20:21, or 0:20:41,20:0:41 for up and back down. Start below stall."></label><label>under it <select id="lower" title="A second plot over the same angles: the roll damping Clp per p'b/2V, or a control's rolling moment Cl_d per degree, both about the stability axis, the roll rate p'b/2V that a dropped wing settles at past stall, or the pitching moment Cm about the run case's reference point. Above zero, Clp drives a roll on by itself."></select></label><label>hold Cm at 0 with <select id="held" title="A second curve: the lift with this control turned at each angle until the pitching moment about the run case's reference point is zero, which is what the airplane can hold in steady flight. The lower plot then has its deflections too."></select></label><span id="stops" role="group" aria-label="Its stops" title="The least and the largest deflection (deg) that this control has, such as -25 and 15 (volar stall --cm-zero NAME=MIN:MAX): lines in the plot of its deflections, and a ring at the largest lift that it holds between them. Both are needed; an empty box is no stop.">stops <input id="least" aria-label="Least deflection"> to <input id="most" aria-label="Largest deflection"></span><label>a line for each angle of <select id="turned" title="More curves: the lift with this control at each of the angles typed beside it, instead of the run case's deflection (volar stall --control NAME=LIST). The number at the end of a line is its angle in degrees."></select></label><label id="flaps">at <input id="deflections" title="The control's deflections (deg): numbers and ranges FROM:TO:COUNT, apart by commas, such as 0,10,20 or 0:20:3"> deg</label><label>center of gravity x <input id="cg" placeholder="run case's" title="Where the moments are taken about, in the file's lengths (volar stall --cg); empty for the run case's X_cg."></label><label>lift coefficient <input id="atCl" placeholder="none" title="Marks the angle that carries this CL, before the stall, with its drag and moment (volar stall --at-cl), on the curve that holds Cm at 0 too. Several, such as 0.4, 0.6, 0.8 or 0.4:0.8:3, have a dot each. The words above the plot give each one's drag, or say why no angle has it."></label><label>speed <input id="atSpeed" placeholder="none" title="Marks the angle that carries the airplane in level flight at this speed (volar stall --at-speed), in the units of the mass file (without one, those of the run case), at the run case's bank angle and with its mass, gravity and density or the mass file's. Several, such as 30, 25, 20, have a dot each; for a speed below the stall speed the words above the plot say that no angle carries it."></label><label id="other">other drag <input id="otherDrag" placeholder="none" title="Counts the drag of what has no strips, such as a fuselage or a landing gear, in CD and CL/CD (volar stall --other-drag): its drag coefficient on Sref, such as 0.02, or CDo for the run case's. Leave out of it what the sections' polars have."></label><label title="Section polars that end past stall go on to 90 degrees, to a flat plate's lift and drag (volar stall --extend-polars). The part of a curve that rests on them is dashed."><input id="extend" type="checkbox"> carry the polars on</label><label title="Looks for the largest lift in steps of 0.05 degrees about where the angles have it (volar stall --refine), so that it hardly depends on their step. A dot in its ring marks it, for it lies between the states drawn."><input id="refine" type="checkbox"> look between the angles</label><label title="Reads each angle's section polars at the Reynolds numbers of the speed that the airplane flies at there, in a steady glide that carries its weight, instead of the run case's velocity (volar stall --own-speed). It matters where the side file has polars at several Reynolds or Mach numbers, and needs a mass, a gravity and a density, the run case's or the mass file's."><input id="ownSpeed" type="checkbox"> each angle at its own speed</label></div><div id="limits" role="group" aria-label="Limits"><label>alpha limits <input id="x"></label><label>CL limits <input id="y"></label><label id="roll-limits">lower limits <input id="roll"></label></div><div id="options" role="group" aria-label="Options"></div></div>`,
  style: `
  #note { white-space: pre-line; }
  #angles { width: 12em; }
  #cg { width: 6em; }
  #atCl, #atSpeed { width: 6em; }
  #otherDrag { width: 4em; }
  #deflections { width: 7em; }
  #least, #most { width: 3.5em; }
  #extend, #refine, #ownSpeed { width: auto; vertical-align: middle; }
  .stall { fill: none; stroke: var(--vscode-charts-blue); stroke-width: 2; stroke-linejoin: round; }
  .lattice { fill: none; stroke: currentColor; stroke-opacity: 0.6; stroke-width: 1.5; stroke-dasharray: 6 4; }
  path.held { fill: none; stroke: var(--vscode-charts-orange); stroke-width: 2; stroke-linejoin: round; }
  path.flap { fill: none; stroke: var(--vscode-charts-purple); stroke-width: 1.5; stroke-linejoin: round; }
  path.made-up { stroke-dasharray: 3 3; }
  .state { fill: var(--vscode-charts-blue); stroke: var(--vscode-charts-blue); stroke-width: 1.5; }
  .peak { fill: none; stroke: var(--vscode-foreground); stroke-width: 1.5; }
  .onset { fill: none; stroke: var(--vscode-charts-red); stroke-width: 1.5; stroke-dasharray: 2 3; }
  .rolls-from { fill: none; stroke: var(--vscode-charts-green); stroke-width: 1.5; stroke-dasharray: 2 3; }
  path.stop { fill: none; stroke: var(--vscode-charts-orange); stroke-width: 1.5; stroke-dasharray: 8 3 2 3; }
  path.carried { fill: none; stroke: var(--vscode-foreground); stroke-opacity: 0.7; stroke-width: 1; stroke-dasharray: 1 3; }
  circle.carried { fill: var(--vscode-foreground); }
  svg .peak-text, svg .carried-text, svg .held-text, svg .first-text, svg .stops-text, svg .least-text, svg .glide-text, svg .flap-text, svg .onset-text, svg .rolls-text { font-size: 12px; }
  path.roll { fill: none; stroke: var(--vscode-charts-green); stroke-width: 2; stroke-linejoin: round; }
  path.from { fill: none; stroke: var(--vscode-charts-green); stroke-width: 1.5; stroke-dasharray: 5 3; }
  circle.from { fill: var(--vscode-charts-green); stroke: var(--vscode-charts-green); stroke-width: 1; }
  path.glide-line { fill: none; stroke: currentColor; stroke-opacity: 0.6; stroke-width: 1.5; stroke-dasharray: 6 4; }
  circle.roll { fill: var(--vscode-charts-green); stroke: var(--vscode-charts-green); }
  circle.faster { fill: var(--vscode-charts-green); fill-opacity: 0.35; stroke: var(--vscode-charts-green); stroke-width: 1; }
  circle.held { fill: var(--vscode-charts-orange); stroke: var(--vscode-charts-orange); }
  circle.flap { fill: var(--vscode-charts-purple); stroke: var(--vscode-charts-purple); stroke-width: 1; }
  circle.apart { fill: var(--vscode-editor-background); }
  .drives { fill: var(--vscode-charts-red); fill-opacity: 0.16; }
  select { color: var(--vscode-dropdown-foreground); background: var(--vscode-dropdown-background); border: 1px solid var(--vscode-dropdown-border, transparent); font-family: inherit; font-size: 12px; }`,
};

/** The server's answer: a run's, with the model's control names (T3451). */
interface StallAnswer extends RunAnswer {
  readonly controls?: readonly string[];
}

/** T3481: the two stops of a page's message, "" for an empty box. */
const stopsTyped = (stops: unknown): readonly string[] =>
  [0, 1].map((k) => String((Array.isArray(stops) ? stops[k] : undefined) ?? "").trim());

/** The page's report after drawing. */
export interface StallDrawn {
  /** The angles asked for. */
  readonly alphas: string;
  /** The states drawn: alpha and CL. */
  readonly states: readonly (readonly [number, number])[];
  /** T3451: the control that holds the pitching moment at zero in a second curve ("" none), its states (alpha, CL and the deflection), the label of its largest lift, and the controls there are to pick ("" first). */
  readonly cmZero: string;
  readonly trimmed: readonly (readonly [number, number, number])[];
  readonly held: string;
  /** T3481: that control's stops as typed ("" none), their lines in the plot of its deflections, the rings about the largest lifts, and the label of the one between them, where they take some of it and there is room. */
  readonly stops: readonly string[];
  readonly stopLines: number;
  readonly rings: number;
  readonly within: string;
  /** T3058: the control with a line per deflection ("" none), the deflections as typed, and each line's deflection and states (alpha and CL), with the numbers at the lines' ends. */
  readonly turned: string;
  readonly deflections: string;
  readonly flaps: readonly { readonly deg: number; readonly states: readonly (readonly [number, number])[] }[];
  readonly flapTexts: readonly string[];
  /** T3473: the labels of the peaks at the stall, where the lift climbs past them again. */
  readonly first: string;
  /** T3456: the center of gravity's x typed, "" for the run case's. */
  readonly cg: string;
  /** T3751: the lift coefficient typed ("" none), its dots on the curves and their labels. */
  readonly atCl: string;
  /** T3813: the speeds typed, "" for none; their dots and labels are among those of the lifts. */
  readonly atSpeed: string;
  /** T3980: the drag of what has no strips, as typed. */
  readonly otherDrag: string;
  readonly marks: number;
  readonly carried: readonly string[];
  /** T3466: whether the polars are carried on past their last angles, and whether a curve has a dashed part that rests on that. */
  readonly extendPolars: boolean;
  readonly madeUp: boolean;
  /** T3489: whether the largest lift is looked for between the angles, and its dots: one per curve that has it. */
  readonly refine: boolean;
  readonly fines: number;
  /** T4008: whether each angle's polars are read at the speed of its own glide. */
  readonly ownSpeed: boolean;
  readonly holders: readonly string[];
  /** T3020: what is drawn under it ("" nothing), its states, what there is to pick, and the shaded ranges with their key. */
  readonly roll: string;
  readonly rolls: readonly (readonly [number, number])[];
  /** T3404: the states of the rate from which a dropped wing's roll is driven. */
  readonly froms: readonly (readonly [number, number])[];
  readonly choices: readonly string[];
  readonly drives: number;
  /** Those that don't continue the state before them. */
  readonly apart: number;
  /** The labels of the largest lift and of where stall starts; "" without one. */
  readonly peak: string;
  /** T3982: the best glide's label, where the lower plot draws it. */
  readonly glide: string;
  readonly onset: string;
  /** T3551: the label of the least lift of a wing that stalls upside down. */
  readonly least: string;
  /** T3430: the label of the angle from which a dropped wing keeps rolling. */
  readonly rolling: string;
  readonly title: string;
  /** The program's messages; "" without one. */
  readonly note: string;
  /** T3550: the addresses in it that are links. */
  readonly links: readonly string[];
  /** T3059: the words of the button that starts the missing side file; "" without it. */
  readonly start: string;
  /** T4010: whether the button that ticks "each angle at its own speed" stands under the note that names it. */
  readonly offersSpeeds: boolean;
  /** T4021: the same for "carry the polars on", where the program says that angles are past a polar's end. */
  readonly offersCarrying: boolean;
  readonly limits: Readonly<Record<string, string>>;
  readonly errors: readonly string[];
  readonly notes: number;
  readonly place: PlotPlace;
}

export class StallPanel extends PlotPanel {
  private readonly drawn = new vscode.EventEmitter<StallDrawn>();
  /** Fires after each drawing. */
  readonly onDidDraw = this.drawn.event;
  /** The file and the case shown. */
  private shown: { uri: string; case: number } | undefined;
  /** The angles of the next curve: those typed last. */
  private alphas = STALL_ALPHAS;
  /** T3020: whether the next curve has the roll damping (`--damping`): the page draws it. */
  private damping = false;
  /** T3401: whether it has the roll rates that a dropped wing settles at (`--autorotation`). */
  private autorotation = false;
  /** T3727: whether it has the drag of the wake (`--induced-drag`). */
  private inducedDrag = false;
  /** T3987: whether the lower plot draws the sink rate, which `--speed-polar` adds. */
  private speedPolar = false;
  /** T3451: the control that holds the pitching moment at zero in a second curve (`--cm-zero`), "" for none. */
  private cmZero = "";
  /** T3481: that control's least and largest deflection as typed; both or neither count. */
  private stops: readonly string[] = ["", ""];
  /** T3058: the control with a curve per deflection (`--control NAME=LIST`), "" for none, and the deflections as typed. */
  private turned = "";
  private deflections = "";
  /** T3456: the x of the center of gravity (`--cg`), "" for the run case's. */
  private cg = "";
  /** T3751: the lift coefficient whose angle is looked for (`--at-cl`), "" for none. */
  private atCl = "";
  /** T3813: the speeds whose angle is looked for (`--at-speed`), "" for none. */
  private atSpeed = "";
  /** T3980: the drag of what has no strips (`--other-drag`), "" for none. */
  private otherDrag = "";
  /** T3466: whether the polars are carried on past their last angles (`--extend-polars`). */
  private extendPolars = false;
  /** T3489: whether the largest lift is looked for between the angles (`--refine`); kept from one model to the next. */
  private refine = false;
  /** T4008: whether each angle's polars are read at the speed of its own glide (`--own-speed`). */
  private ownSpeed = false;

  constructor(
    extensionUri: vscode.Uri,
    private readonly client: LanguageClient,
    /** Whether the runs take section polars (`volar.sectionPolars`), read at each plot: a case is then trimmed with them. */
    private readonly sectionPolars: () => boolean = () => false,
    /** T3207: AVL's force options of the runs (`volar.forceOptions`), which a stall curve has none of. */
    private readonly forceOptions: () => readonly string[] = () => [],
  ) {
    super(extensionUri, PAGE);
  }

  /** Solves the lift curve of run case `n` of `uri` and draws it. */
  async show(uri: vscode.Uri, n: number): Promise<RunAnswer | null> {
    if (this.shown !== undefined && this.shown.uri !== uri.toString()) {
      // Another model has controls, lengths, polars and a weight of its own.
      [this.cmZero, this.stops, this.cg, this.extendPolars, this.ownSpeed] = ["", ["", ""], "", false, false];
      [this.turned, this.deflections, this.atCl, this.atSpeed, this.otherDrag] = ["", "", "", "", ""];
    }
    return this.solve(uri, n, () => this.open());
  }

  protected async redo(): Promise<unknown> {
    return this.shown && this.solve(vscode.Uri.parse(this.shown.uri), this.shown.case);
  }

  /** What `show` does, with `open` before the page gets the curve; null too once a later one has ended it (T3388). */
  private async solve(uri: vscode.Uri, n: number, open?: () => Promise<void>): Promise<RunAnswer | null> {
    const name = fileName(uri.toString());
    const [alphas, control, stops, cg, extendPolars, refine] = [
      this.alphas,
      this.cmZero,
      this.stops,
      this.cg,
      this.extendPolars,
      this.refine,
    ];
    const [turned, deflections, atCl, atSpeed] = [this.turned, this.deflections, this.atCl, this.atSpeed];
    const [otherDrag, ownSpeed] = [this.otherDrag, this.ownSpeed];
    const cmZero = stops.includes("") ? control : `${control}=${stops.join(":")}`;
    const progress = { location: vscode.ProgressLocation.Window, title: `VOLAR: the stall curve of ${name} case ${n}` };
    const same = {
      textDocument: { uri: uri.toString() },
      case: n,
      alphas,
      ...(this.sectionPolars() ? { sectionPolars: true } : {}),
      ...(cg === "" ? {} : { cg }),
      ...(extendPolars ? { extendPolars } : {}),
      ...(refine ? { refine } : {}),
      ...(ownSpeed ? { ownSpeed } : {}),
    };
    // T3751: marked on the curve and on the one in trim, not on every line of a control.
    const lift = { ...(atCl === "" ? {} : { atCl }), ...(atSpeed === "" ? {} : { atSpeed }) };
    /** What the lower plot draws, of each of the control's deflections too. */
    const below = {
      ...(this.inducedDrag ? { inducedDrag: true } : {}),
      ...(this.inducedDrag && otherDrag !== "" ? { otherDrag } : {}),
      // T4000: each deflection's line has its speeds too.
      ...(this.inducedDrag && this.speedPolar ? { speedPolar: true } : {}),
      // T4002: and its roll damping and steady rolls.
      ...(this.damping ? { damping: true } : {}),
      ...(this.autorotation ? { autorotation: true } : {}),
    };
    const params = {
      ...same,
      ...lift,
      ...below,
    };
    const work = async (token: vscode.CancellationToken) => {
      await openForServer(uri);
      return Promise.all([
        this.client.sendRequest<StallAnswer | null>("volar/stall", params, token),
        casesApart(this.client, uri.toString()),
        control === ""
          ? null
          : this.client.sendRequest<StallAnswer | null>("volar/stall", { ...same, ...lift, cmZero }, token),
        turned === "" || deflections === ""
          ? null
          : this.client.sendRequest<StallAnswer | null>(
              "volar/stall",
              // T3997: with the glide drawn, each one's best glide is said too.
              { ...same, ...below, control: `${turned}=${deflections}` },
              token,
            ),
      ]);
    };
    const got = await this.newest({ uri, again: (now) => this.solve(now, n, open) }, progress, work);
    if (got === undefined) {
      return null;
    }
    const [answer, apart, held, flaps] = got;
    if (answer === null) {
      void vscode.window.showErrorMessage(`VOLAR: ${name} can't be read.`);
      return null;
    }
    this.shown = { uri: uri.toString(), case: n };
    const [polars, title] = [ranPolars(answer), apart.get(n) ?? ""];
    await open?.();
    this.post(
      {
        type: "plot",
        uri: uri.toString(),
        case: n,
        alphas,
        heading: `${name}, case ${n}${title === "" ? "" : `: ${title}`}${polars === undefined ? "" : `, with ${polars}`}`,
        result: answer.result,
        error: answer.error,
        stale: answer.stale,
        unlike: answer.ok ? withoutForces(this.forceOptions()) : "",
        needsPolars: answer.needsPolars ?? "",
        controls: answer.controls ?? [],
        cg,
        atCl,
        atSpeed,
        otherDrag,
        extendPolars,
        refine,
        ownSpeed,
        ...(held === null ? {} : { held: { control, stops, result: held.result, error: held.error } }),
        ...(turned === ""
          ? {}
          : {
              turned: {
                control: turned,
                to: deflections,
                result: flaps?.result ?? null,
                error: flaps?.error ?? null,
              },
            }),
      },
      name,
    );
    return answer;
  }

  /** For tests: type `text` in the box "angles", "x" (alpha limits), "y" (CL limits), "roll" (the lower plot's), "cg", "atCl", "atSpeed", "otherDrag", "least" or "most" (the stops), "deflections", or pick it in "lower", "held" or "turned"; "extend", "refine" and "ownSpeed" are ticked with any text. */
  type(
    box:
      | "angles"
      | "cg"
      | "atCl"
      | "atSpeed"
      | "otherDrag"
      | "extend"
      | "refine"
      | "ownSpeed"
      | "x"
      | "y"
      | "roll"
      | "lower"
      | "held"
      | "least"
      | "most"
      | "turned"
      | "deflections",
    text: string,
  ): void {
    this.post({ type: "type", box, text });
  }

  /** For tests: a click on "New polars file". */
  startPolars(): void {
    this.post({ type: "polars" });
  }

  /** For tests: a click on "Each angle at its own speed" under the note. */
  takeSpeeds(): void {
    this.post({ type: "speeds" });
  }

  /** For tests: a click on "Carry the polars on" under the note. */
  carryOn(): void {
    this.post({ type: "carry" });
  }

  /** For tests: the mouse on state `state` (from 0). */
  hover(state: number): void {
    this.post({ type: "hover", state });
  }

  dispose(): void {
    super.dispose();
    this.drawn.dispose();
  }

  protected renamed(now: (uri: string) => string): string | undefined {
    this.shown = this.shown && { ...this.shown, uri: now(this.shown.uri) };
    return this.shown?.uri;
  }

  protected svgFile(): vscode.Uri | undefined {
    if (this.shown === undefined) {
      return undefined;
    }
    const name = fileName(this.shown.uri).replace(/\.[^.]*$/, "");
    return vscode.Uri.joinPath(vscode.Uri.parse(this.shown.uri), "..", `${name}-${this.shown.case}.stall.svg`);
  }

  protected receive(m: { type?: string } & Record<string, unknown>): void {
    if (m.type === "drawn") {
      // A page restored after a reload says what it still shows.
      if (this.shown === undefined && typeof m.uri === "string") {
        this.shown = { uri: m.uri, case: Number(m.case) };
        this.alphas = String(m.alphas);
        this.damping = m.damping === true;
        this.autorotation = m.autorotation === true;
        this.inducedDrag = m.inducedDrag === true;
        this.speedPolar = m.speedPolar === true;
        this.cmZero = String(m.cmZero ?? "");
        this.stops = stopsTyped(m.stops);
        this.turned = String(m.turned ?? "");
        this.deflections = String(m.deflections ?? "").trim();
        this.cg = String(m.cg ?? "");
        this.atCl = String(m.atCl ?? "");
        this.atSpeed = String(m.atSpeed ?? "");
        this.otherDrag = String(m.otherDrag ?? "").trim();
        this.extendPolars = m.extendPolars === true;
        this.refine = m.refine === true;
        this.ownSpeed = m.ownSpeed === true;
      }
      this.drawn.fire({
        alphas: String(m.alphas ?? ""),
        states: Array.isArray(m.states) ? (m.states as [number, number][]) : [],
        cmZero: String(m.cmZero ?? ""),
        stops: stopsTyped(m.stops),
        stopLines: Number(m.stopLines),
        rings: Number(m.rings),
        within: String(m.within ?? ""),
        trimmed: Array.isArray(m.trimmed) ? (m.trimmed as [number, number, number][]) : [],
        held: String(m.held ?? ""),
        turned: String(m.turned ?? ""),
        deflections: String(m.deflections ?? ""),
        flaps: Array.isArray(m.flaps) ? (m.flaps as StallDrawn["flaps"]) : [],
        flapTexts: Array.isArray(m.flapTexts) ? m.flapTexts.map(String) : [],
        first: String(m.first ?? ""),
        cg: String(m.cg ?? ""),
        atCl: String(m.atCl ?? ""),
        atSpeed: String(m.atSpeed ?? ""),
        otherDrag: String(m.otherDrag ?? ""),
        marks: Number(m.marks),
        carried: Array.isArray(m.carried) ? m.carried.map(String) : [],
        extendPolars: m.extendPolars === true,
        refine: m.refine === true,
        ownSpeed: m.ownSpeed === true,
        fines: Number(m.fines),
        madeUp: m.madeUp === true,
        holders: Array.isArray(m.holders) ? m.holders.map(String) : [],
        roll: String(m.roll ?? ""),
        rolls: Array.isArray(m.rolls) ? (m.rolls as [number, number][]) : [],
        froms: Array.isArray(m.froms) ? (m.froms as [number, number][]) : [],
        choices: Array.isArray(m.choices) ? m.choices.map(String) : [],
        drives: Number(m.drives),
        apart: Number(m.apart),
        peak: String(m.peak ?? ""),
        glide: String(m.glide ?? ""),
        onset: String(m.onset ?? ""),
        least: String(m.least ?? ""),
        rolling: String(m.rolling ?? ""),
        title: String(m.title ?? ""),
        note: String(m.note ?? ""),
        links: Array.isArray(m.links) ? m.links.map(String) : [],
        start: String(m.start ?? ""),
        offersSpeeds: m.offersSpeeds === true,
        offersCarrying: m.offersCarrying === true,
        limits: (m.limits as Record<string, string> | undefined) ?? {},
        errors: Array.isArray(m.errors) ? m.errors.map(String) : [],
        notes: Number(m.notes),
        place: m.place as PlotPlace,
      });
    } else if (m.type === "polars" && this.shown !== undefined) {
      void vscode.commands.executeCommand(NEW_POLARS_COMMAND, vscode.Uri.parse(this.shown.uri));
    } else if (m.type === "again" && this.shown !== undefined) {
      this.alphas = String(m.alphas).trim() || STALL_ALPHAS;
      this.damping = m.damping === true;
      this.autorotation = m.autorotation === true;
      this.inducedDrag = m.inducedDrag === true;
      this.speedPolar = m.speedPolar === true;
      this.cmZero = String(m.cmZero ?? "");
      this.stops = stopsTyped(m.stops);
      this.turned = String(m.turned ?? "");
      this.deflections = String(m.deflections ?? "").trim();
      this.cg = String(m.cg ?? "").trim();
      this.atCl = String(m.atCl ?? "").trim();
      this.atSpeed = String(m.atSpeed ?? "").trim();
      this.otherDrag = String(m.otherDrag ?? "").trim();
      this.extendPolars = m.extendPolars === true;
      this.refine = m.refine === true;
      this.ownSpeed = m.ownSpeed === true;
      void this.show(vscode.Uri.parse(this.shown.uri), this.shown.case);
    }
  }
}
