// The 3D geometry panel (T513): a webview beside the editor that draws the
// active AVL file's surfaces and bodies with three.js (media/geometry.js),
// from the server's `volar/geometry` answer (docs/vscode-model.md). It
// redraws when the model tree refreshes (after edits), highlights the tree
// selection, and a click on a surface jumps to its SURFACE line.

import * as crypto from "crypto";
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import type { RunCases } from "../tree/model";
import { revealLine, type ModelTreeProvider } from "../tree/provider";
import { forcesParams, resultWithMargins, type ComparedRun, type RunEvent } from "../commands/report";
import type { ColourMap } from "../settings";
import { modeLabel } from "./results-tables";
import { animatedPng } from "./apng";
import { FRAMES_A_SECOND, animationName, firstFrameName, frameNames } from "./file-names";
import { geometryPage } from "./geometry-page";
import { keptTab, scriptMissing, takeBack } from "./kept-tab";
import { fileName, type NoteAct, type PlotNote } from "./plot";
import { loadPage } from "./page-load";
import { pictureCopied, type CopiedPicture } from "./save-plot";
import { saveFile } from "../save-file";
import { RanFiles } from "./ran-files";
import { runNotes } from "./run-notes";
import { selectionOf, type Selection } from "./selection";

export { selectionOf, type Selection };

export const SHOW_GEOMETRY_COMMAND = "volar.showGeometry";
/** T2853: hides a tree's surface or body in the panel, or shows it again. */
export const TOGGLE_IN_GEOMETRY_COMMAND = "volar.toggleInGeometry";
export const VIEW_TYPE = "volar.geometry";

/** T3578, for tests: the view's width in pixels, and its page with its fields and focus as a text. */
export interface PageReport {
  readonly width: number;
  readonly state: string;
  /** T3656: the line that says what is drawn. */
  readonly status: string;
  /** T2900: the view's height and that of the lines above the drawing. */
  readonly height: number;
  readonly head: number;
  /** T2900: the menu of a narrow view's toolbar, or null in a wide one. */
  readonly menu: { readonly open: boolean; readonly items: readonly string[] } | null;
}

/** The panel's report after drawing (see media/geometry-scene.js `summary`). */
export interface DrawnReport {
  /** The document drawn. */
  readonly uri: string;
  readonly summary: {
    /** Surfaces drawn, `YDUPLICATE` images included. */
    readonly surfaces: number;
    /** Surfaces of the file drawn (distinct sources). */
    readonly sources: number;
    readonly bodies: number;
    readonly panels: number;
    readonly triangles: number;
  };
  /** `"webgl"`, or `"none"` when WebGL is not available. */
  readonly renderer: string;
  readonly error: string | null;
}

/** The panel's report after colouring by a run (T138). */
export interface ColouredReport {
  readonly uri: string;
  /** The strip quantity, or null when the run didn't match the geometry. */
  readonly quantity: string | null;
  readonly min: number | null;
  readonly max: number | null;
  /** T1691: the colour map ("rainbow", "blue-white-red"), or null when nothing is coloured. */
  readonly map: string | null;
  /** Panels coloured. */
  readonly panels: number;
  /** T1623: the legend's range setting ("auto", "symmetric" or "min max"). */
  readonly range: string;
  /** T1623: why the last typed range was refused, or null. */
  readonly rangeError: string | null;
  /** T2837: the lines under the colour scale: which run the colours are from. */
  readonly notes: readonly string[];
  /** T3701: how many strips are hatched, as their section polar is made up at their angle. */
  readonly hatched: number;
  /** T2905: whether the colours are the change from the compared run. */
  readonly change: boolean;
  /** T2905: whether there is a run to compare with (the Change button). */
  readonly comparable: boolean;
}

/** T1711: the ? button showed or hid the view's keys. */
export interface KeysHelpReport {
  readonly shown: boolean;
  readonly text: string;
  /** T2837: whether the colour scale shows, whether the keys lie over it, and the view's width in pixels. */
  readonly scale: boolean;
  readonly covers: boolean;
  readonly width: number;
}

/** The panel's report after a selection. */
export interface SelectedReport {
  readonly selection: Selection | null;
  /** Items highlighted: a surface and its image count as 2. */
  readonly highlighted: number;
}

/** T2873: after a tree item is selected: whether it has a place in the view, and the camera then. */
export interface SelectionShownReport {
  readonly selection: Selection | null;
  readonly found: boolean;
  readonly moved: boolean;
  readonly target: readonly number[];
  readonly distance: number;
  /** T2881: how many lines outline it: a strip's four, a section's one and its image's. */
  readonly lines: number;
  /** T3206: what stands at a section's leading edge; null for anything else. */
  readonly label: string | null;
}

/** T1710: the 3D panel's answer to mark: the vortex or strip and how many lines outline it. */
export interface MarkedReport {
  readonly at: { readonly surface: number; readonly strip: number; readonly vortex?: number } | null;
  readonly lines: number;
}

/** T1657: the 3D panel's answer to showStrip. */
export interface StripShownReport {
  readonly surface: number;
  readonly strip: number;
  /** The geometry has that strip (it is outlined as the selection). */
  readonly found: boolean;
  /** It was out of view and the camera turned to it. */
  readonly moved: boolean;
  /** T1659: the camera's target once the (eased) turn ended; T1670: and its distance from it. */
  readonly target: readonly number[];
  readonly distance: number;
}

/** T1659, for tests: a camera orbit ({@link GeometryPanel.setView}). */
export interface CameraView {
  readonly target: readonly number[];
  readonly distance: number;
  readonly azimuth: number;
  readonly elevation: number;
}

/** T1689: the camera after a view key. */
export interface TurnedReport extends CameraView {
  /** "front", "top", "side", "iso" or "frame" (T1705: or "left", "right", "up", "down", "in", "out"). */
  readonly view: string;
}

/** T2847: what the Show menu's items drew. */
export interface ItemsReport {
  /** The lines of each item shown. */
  readonly shown: Readonly<Record<string, number>>;
  /** The numbers beside points of the model. */
  readonly labels: number;
  /** The arrows' scales by their items (T2886), and why the last one typed was refused. */
  readonly scales: Readonly<Record<string, number>>;
  readonly scaleError: string | null;
  /** T2853: the hidden surfaces and bodies by their places in the geometry: "surface/1", "body/0". */
  readonly hidden: readonly string[];
  /** T2856: whether the camera has perspective, its AVL azimuth and elevation, and why the last typed were refused. */
  readonly perspective: boolean;
  readonly angles: string;
  readonly anglesError: string | null;
  /** T2855: the off-body flow's points as typed, and why the last ones have none. */
  readonly survey: string;
  readonly surveyError: string | null;
  /** T2694: why there are no vortex forces, when they were asked for. */
  readonly forcesError: string | null;
}

/** T2857: a picture of the view, written. */
export interface PictureReport {
  readonly uri: vscode.Uri;
  /** The view's size, which the picture is twice. */
  readonly width: number;
  readonly height: number;
}

/** T1640: a run case of `volar modes --json`, as the animation needs it (media/animation.js). */
export interface ModesCase {
  readonly case: number;
  readonly modes: readonly { readonly name?: unknown }[];
}

/** T1640: a mode to animate: `mode` (from 0) of `run`, a run case of `uri`'s modes. */
export interface AnimationWanted {
  readonly uri: string;
  readonly run: ModesCase;
  readonly mode: number;
}

/** T1640: a frame of a mode's animation. */
export interface AnimatedReport {
  /** The run case, from 1, and the mode's place in it, from 0. */
  readonly case: number;
  readonly mode: number;
  readonly title: string;
  readonly playing: boolean;
  /** Frames drawn since the animation began. */
  readonly frames: number;
  /** The airplane's time, s, how fast it runs, and the motion's size. */
  readonly time: number;
  readonly speed: number;
  readonly scale: number;
  /** Whether the camera follows the airplane. */
  readonly follows: boolean;
  /** Where the airplane is (the file's length unit) and its bank, elevation and heading (radians). */
  readonly position: readonly number[];
  readonly angles: readonly number[];
  /** The numbers beside the frame: "f = 0.5088 cycles/s"... */
  readonly numbers: readonly string[];
}

export class GeometryPanel implements vscode.Disposable {
  private panel: vscode.WebviewPanel | undefined;
  private ready = false;
  private queue: unknown[] = [];
  private selection: Selection | null = null;
  private readonly drawn = new vscode.EventEmitter<DrawnReport>();
  private readonly selected = new vscode.EventEmitter<SelectedReport>();
  private readonly coloured = new vscode.EventEmitter<ColouredReport>();
  /** Fires after the panel colours its surfaces by a run (T138). */
  readonly onDidColour = this.coloured.event;
  private readonly hovered = new vscode.EventEmitter<string | null>();
  /** T1696: with the quantity the panel colours by. */
  private readonly pickedStrip = new vscode.EventEmitter<{
    readonly surface: number;
    readonly strip: number;
    readonly quantity?: string;
  }>();
  /** T1651: fires when a click picks a panel: its geometry surface and strip (from 0 on the surface). */
  readonly onDidPickStrip = this.pickedStrip.event;
  private readonly viewed = new vscode.EventEmitter<readonly number[]>();
  /** T1659: fires after setView with the camera's target. */
  readonly onDidView = this.viewed.event;
  private readonly refused = new vscode.EventEmitter<string | null>();
  /**
   * T3656: fires when the graphics card refuses a shader of the drawing, whose
   * part is then missing, with its reason; and with null once none is needed.
   */
  readonly onDidRefuse = this.refused.event;
  private readonly context = new vscode.EventEmitter<boolean>();
  /** T3657: fires when the graphics card drops the whole drawing (true), and when it is drawn again (false). */
  readonly onDidLoseContext = this.context.event;
  private readonly turned = new vscode.EventEmitter<TurnedReport>();
  /** T1689: fires after a view key (1 to 4, 0) turned or framed the camera. */
  readonly onDidTurn = this.turned.event;
  private readonly keysHelp = new vscode.EventEmitter<KeysHelpReport>();
  /** T1711: fires after the ? button showed or hid the view's keys (and their text). */
  readonly onDidShowKeys = this.keysHelp.event;
  private readonly shownStrip = new vscode.EventEmitter<StripShownReport>();
  /** T1657: fires after showStrip: whether the strip exists and the camera turned to it. */
  readonly onDidShowStrip = this.shownStrip.event;
  private readonly shownSelection = new vscode.EventEmitter<SelectionShownReport>();
  /** T2873: fires after {@link select}: whether the camera turned to the item, once it has. */
  readonly onDidShowSelection = this.shownSelection.event;
  private readonly items = new vscode.EventEmitter<ItemsReport>();
  /** T2847: fires after the Show menu's items are drawn. */
  readonly onDidShowItems = this.items.event;
  private readonly copied = new vscode.EventEmitter<CopiedPicture>();
  /** T2884: fires after Copy picture. */
  readonly onDidCopyPicture = this.copied.event;
  private readonly noted = new vscode.EventEmitter<readonly PlotNote[]>();
  /** T2889: fires with the view's notes when they change. */
  readonly onDidChangeNotes = this.noted.event;
  private readonly paged = new vscode.EventEmitter<PageReport>();
  /** T3578: fires after {@link askPage}. */
  readonly onDidShowPage = this.paged.event;
  private readonly animated = new vscode.EventEmitter<AnimatedReport | null>();
  /** T1640: fires with a mode's frame, five times a second while it plays, and with null when it stops. */
  readonly onDidAnimate = this.animated.event;
  private pictureTarget: vscode.Uri | undefined;
  private readonly framesSaved = new vscode.EventEmitter<readonly vscode.Uri[]>();
  /**
   * T2866: fires after an animation's frames are written, with their files
   * and last (T2871) the one that plays them (none: cancelled or stopped).
   */
  readonly onDidSaveFrames = this.framesSaved.event;
  /** T2866: where the frames on their way go, and those that came. */
  private frames: { readonly first: vscode.Uri; readonly data: string[] } | undefined;
  private framesTarget: vscode.Uri | null | undefined;
  private readonly under = new vscode.EventEmitter<{ readonly surface: number; readonly strip: number } | null>();
  /** T2880: fires when the mouse comes on another strip of the drawing (surface and strip from 0), or leaves it (null). */
  readonly onDidHoverStrip = this.under.event;
  private readonly marked = new vscode.EventEmitter<MarkedReport>();
  /** T1710: fires after mark. */
  readonly onDidMark = this.marked.event;
  private readonly picture = new vscode.EventEmitter<PictureReport>();
  /** T2857: fires after the view's picture is written, with its file. */
  readonly onDidSavePicture = this.picture.event;
  private readonly lacked = new vscode.EventEmitter<string>();
  /** T3663: fires with what the user is told of a picture that wasn't made, or that lacks a part of the drawing. */
  readonly onDidLackPicture = this.lacked.event;
  /** T1644: fires with the label a hover message showed (null: no such panel). */
  readonly onDidHover = this.hovered.event;
  private readonly subscriptions: vscode.Disposable[] = [];
  private shownUri: string | undefined;
  /** T2559: each file's last solved run (by URI), for a panel opened or turned to the file after it. */
  private readonly runs = new Map<string, RunEvent>();
  /** T2905: the run the results panel compares with (undefined: none). */
  private compared: ComparedRun | undefined;
  /** T2837: the text of the file each of those runs read. */
  private readonly files = new RanFiles();
  /** T2837: the lines under the colour scale now. */
  private notes: readonly string[] = [];
  /** Fires after each drawing (tests wait on it). */
  readonly onDidDraw = this.drawn.event;
  /** Fires after each selection is shown. */
  readonly onDidSelect = this.selected.event;
  /** The last drawing's report. */
  lastDrawn: DrawnReport | undefined;

  constructor(
    private readonly extensionUri: vscode.Uri,
    private readonly client: LanguageClient,
    private readonly tree: ModelTreeProvider,
    private readonly colourMap: () => ColourMap = () => "rainbow",
  ) {
    this.subscriptions.push(tree.onDidRefresh(() => void this.update()));
    if (tree.view !== undefined) {
      this.subscriptions.push(tree.view.onDidChangeSelection((e) => this.select(e.selection[0]?.id)));
    }
  }

  /** Whether the panel is open. */
  get visible(): boolean {
    return this.panel !== undefined;
  }

  /** Open the panel (or bring it forward) and draw the tree's document. */
  async show(): Promise<void> {
    // T2911: a restart left it behind another tab.
    const kept = this.panel === undefined ? keptTab(VIEW_TYPE) : undefined;
    if (kept !== undefined) {
      await takeBack(kept, () => this.panel !== undefined);
    }
    if (this.panel === undefined) {
      this.attach(
        vscode.window.createWebviewPanel(
          VIEW_TYPE,
          "VOLAR 3D Geometry",
          { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
          { enableScripts: true, retainContextWhenHidden: true, localResourceRoots: this.roots() },
        ),
      );
    } else {
      this.panel.reveal(undefined, true);
    }
    await this.update();
  }

  private roots(): vscode.Uri[] {
    return [
      vscode.Uri.joinPath(this.extensionUri, "media"),
      vscode.Uri.joinPath(this.extensionUri, "out", "vendor", "three"),
    ];
  }

  private attach(panel: vscode.WebviewPanel): void {
    const [media, vendor] = this.roots();
    this.panel = panel;
    this.ready = false;
    this.shownUri = undefined;
    loadPage(panel, () => this.html(panel.webview, media, vendor), scriptMissing);
    panel.webview.onDidReceiveMessage((m) => this.receive(m));
    panel.onDidDispose(() => {
      this.panel = undefined;
      this.ready = false;
      this.queue = [];
    });
  }

  /**
   * T131: take back the panel VS Code restores after a reload; the webview
   * keeps its camera from its saved state, and the tree's document is drawn.
   */
  async restore(panel: vscode.WebviewPanel): Promise<void> {
    panel.webview.options = { enableScripts: true, localResourceRoots: this.roots() };
    this.attach(panel);
    await this.update();
  }

  /** Ask the server for the tree document's geometry and draw it. */
  async update(): Promise<void> {
    const uri = this.tree.document;
    if (this.panel === undefined || uri === undefined) {
      return;
    }
    const document = { textDocument: { uri: uri.toString() } };
    const [geometry, items] = await Promise.all([
      this.client.sendRequest<unknown>("volar/geometry", document),
      // T2847: an older server doesn't know the items: no Show menu then.
      this.client.sendRequest<unknown>("volar/geometryItems", document).catch(() => null),
    ]);
    if (this.tree.document?.toString() !== uri.toString()) {
      // T3504: renamed meanwhile, or another file: its own drawing follows.
      return;
    }
    const turned = uri.toString() !== this.shownUri;
    if (turned) {
      this.selection = null;
    }
    this.shownUri = uri.toString();
    this.panel.title = `VOLAR 3D: ${uri.path.split("/").pop() ?? ""}`;
    this.post({ type: "geometry", uri: uri.toString(), geometry, items, selection: this.selection });
    // T2559: a new panel, or one that turns to this file, takes the file's last run.
    const run = this.runs.get(uri.toString());
    if (turned && run !== undefined) {
      this.sendRun(run);
    } else if (run !== undefined) {
      const notes = this.notesOf(run);
      if (notes.join("\n") !== this.notes.join("\n")) {
        this.notes = notes;
        this.post({ type: "run-notes", uri: run.uri, notes });
      }
    }
  }

  /** T3504: `files` or folders got other names, which `now` gives: the view and each file's run go by those. */
  renamed(files: readonly { readonly from: string; readonly to: string }[], now: (uri: string) => string): void {
    const runs = [...this.runs.values()].map((e) => ({ ...e, uri: now(e.uri) }));
    this.runs.clear();
    runs.forEach((e) => this.runs.set(e.uri, e));
    this.files.renamed(now);
    this.compared = this.compared && { ...this.compared, uri: now(this.compared.uri) };
    this.shownUri = this.shownUri && now(this.shownUri);
    if (this.panel !== undefined && this.shownUri !== undefined) {
      this.panel.title = `VOLAR 3D: ${fileName(this.shownUri)}`;
    }
    this.post({ type: "renamed", files });
  }

  /** T2837: which run `e` is, and whether the file still is the one that ran. */
  private notesOf(e: RunEvent): string[] {
    const cases = this.tree.document?.toString() === e.uri ? this.tree.currentRunCases : undefined;
    return runNotes(e, cases, this.files.changed(e.uri));
  }

  /** T138: send run `e` of the file shown to the page. */
  private sendRun(e: RunEvent): void {
    this.notes = this.notesOf(e);
    this.post({
      type: "run",
      uri: e.uri,
      result: resultWithMargins(e.answer),
      map: this.colourMap(),
      notes: this.notes,
      other: this.other(e),
    });
  }

  /** T2905: the results panel compares with run `c` (undefined: with none): the Change button colours by the difference. */
  compare(c: ComparedRun | undefined): void {
    this.compared = c;
    const run = this.shownUri === undefined ? undefined : this.runs.get(this.shownUri);
    if (this.panel !== undefined && run !== undefined) {
      this.post({ type: "compare", uri: run.uri, other: this.other(run) });
    }
  }

  /** What run `e` is compared with, for the page, or null. */
  private other(e: RunEvent): { label: string; result: unknown } | null {
    const c = this.compared;
    return c !== undefined && c.uri === e.uri && c.case === e.case && c.answer?.ok === true
      ? { label: c.label, result: resultWithMargins(c.answer) }
      : null;
  }

  /**
   * T138: colour the surfaces by run `e`'s strip lift coefficients, when
   * the panel shows its file and the run succeeded. T2559: otherwise the
   * panel colours by it once it shows the file.
   */
  colour(e: RunEvent): void {
    if (e.answer?.ok !== true) {
      return;
    }
    this.runs.set(e.uri, e);
    this.files.ran(e.uri);
    if (this.panel === undefined || e.uri !== this.shownUri) {
      return;
    }
    this.sendRun(e);
  }

  /**
   * T1623: set the legend's colour range as if `text` were typed in the
   * panel's range box ("auto", "symmetric" or "min max"); the panel answers
   * with a colouring report.
   */
  setRange(text: string): void {
    this.post({ type: "range", text });
  }

  /**
   * T1638: colour by strip quantity `quantity` (cl, cl_norm or c_cl) as if
   * picked in the panel; an unknown one keeps the current quantity. The
   * panel answers with a colouring report.
   */
  setQuantity(quantity: string): void {
    this.post({ type: "quantity", quantity });
  }

  /**
   * T1644: hover panel `panel` of geometry surface `surface` as the mouse
   * does; the panel answers with its label (onDidHover).
   */
  hover(surface: number, panel: number): void {
    this.post({ type: "hover", surface, panel });
  }

  /**
   * T1710: outline the panel of vortex `vortex` (from 0, front to back) of a
   * strip, or (T2874) without one the whole strip, as the mouse on it does;
   * null: none.
   */
  mark(at: { readonly surface: number; readonly strip: number; readonly vortex?: number } | null): void {
    this.post({
      type: "mark",
      at:
        at === null
          ? null
          : { surface: at.surface, strip: at.strip, ...(at.vortex === undefined ? {} : { vortex: at.vortex }) },
    });
  }

  /**
   * T1657: outline strip `strip` (from 0) of geometry surface `surface` as
   * the selection and turn the camera to it when it is out of view (a
   * click on a results row; T1659: eased over a few frames); the panel
   * answers with onDidShowStrip once the turn ends.
   */
  showStrip(surface: number, strip: number): void {
    this.post({ type: "strip", surface, strip });
  }

  /** T2847, for tests: tick item `item` of the Show menu, or untick it; onDidShowItems answers. */
  showItem(item: string, on: boolean): void {
    this.post({ type: "show", item, on });
  }

  /** T2889, for tests: work on the view's notes with the mouse and the keys. */
  note(act: NoteAct): void {
    this.post({ type: "note", ...act });
  }

  /** T2850, for tests: type `text` in the Show menu's scale box of `item`; onDidShowItems answers. */
  setScale(item: string, text: string): void {
    this.post({ type: "show", item, scale: text });
  }

  /** T2855, for tests: type `text` in the off-body flow's points box; onDidShowItems answers. */
  setSurvey(text: string): void {
    this.post({ type: "show", survey: text });
  }

  /** T2855: ask the server for the flow at the points `text` names, for the run on show. */
  private async survey(text: string): Promise<void> {
    const uri = this.shownUri;
    const run = uri === undefined ? undefined : this.runs.get(uri);
    if (uri === undefined || run === undefined) {
      return;
    }
    // The run's own state, without its strips: a trimmed run's flow is the trimmed one.
    const cases = (run.answer?.result as { cases?: Record<string, unknown>[] } | null)?.cases ?? [];
    const state = { cases: cases.map((c) => ({ case: c.case, state: c.state, controls: c.controls })) };
    const answer = await this.client
      .sendRequest<unknown>("volar/survey", { textDocument: { uri }, case: run.case, points: text, state })
      .catch((e: unknown) => ({ ok: false, error: e instanceof Error ? e.message : String(e) }));
    if (this.runs.get(uri) === run) {
      this.post({ type: "survey", uri, text, answer });
    }
  }

  /** T2694: ask the server for the vortex forces of the run on show, at its own state (a trim runs again). */
  private async forces(): Promise<void> {
    const uri = this.shownUri;
    const run = uri === undefined ? undefined : this.runs.get(uri);
    if (uri === undefined || run === undefined) {
      return;
    }
    const answer = await this.client
      .sendRequest<unknown>("volar/run", forcesParams(run))
      .catch((e: unknown) => ({ ok: false, error: e instanceof Error ? e.message : String(e) }));
    if (this.runs.get(uri) === run) {
      this.post({ type: "forces", uri, answer });
    }
  }

  /** T2856, for tests: type `text` in the Show menu's angles box; onDidShowItems answers. */
  setAngles(text: string): void {
    this.post({ type: "camera", angles: text });
  }

  /** T2856, for tests: tick the Show menu's perspective, or untick it; onDidShowItems answers. */
  setPerspective(on: boolean): void {
    this.post({ type: "camera", perspective: on });
  }

  /**
   * T2853: hide the `.avl` file's surface (with its image) or body `index`
   * in the panel, opened when it isn't, or show it when it is hidden;
   * onDidShowItems answers.
   */
  async togglePart(kind: "surface" | "body", index: number): Promise<void> {
    if (this.panel === undefined || this.tree.document?.toString() !== this.shownUri) {
      await this.show();
    }
    this.post({ type: "parts", kind, index });
  }

  /**
   * T1640: animate a mode in the view, opened when it isn't; onDidAnimate
   * tells of it.
   */
  async animate({ uri, run, mode }: AnimationWanted): Promise<void> {
    if (this.panel === undefined || this.shownUri !== uri) {
      await this.show();
    } else {
      this.panel.reveal(undefined, true);
    }
    const document = { textDocument: { uri } };
    // AVL's own names for the units without a mass file or a run file.
    const level = await this.client
      .sendRequest<RunCases | null>("volar/runCases", document)
      .then((r) => r?.cases[0]?.level)
      .catch(() => undefined);
    const units = {
      length: level?.lengthUnit ?? "Lunit",
      time: level?.timeUnit ?? "Tunit",
      velocity: level?.velocityUnit ?? "Lunit/Tunit",
    };
    const title = `Run ${run.case}, mode ${mode + 1}: ${modeLabel(run.modes[mode]?.name)}`;
    this.post({ type: "animate", uri, run, mode, title, units });
  }

  /** T1640, for tests: press button `button` of the animation's bar ("play", "forth", "follow", "stop"...). */
  pressPlayer(button: string): void {
    this.post({ type: "player", button });
  }

  /** T1659, for tests: point the camera; the panel answers with onDidView. */
  setView(view: CameraView): void {
    this.post({ type: "view", view });
  }

  /** T2857: save the view as a PNG file, as the toolbar's Save PNG button; at `target` without asking (for tests). */
  savePicture(target?: vscode.Uri): void {
    this.pictureTarget = target;
    this.post({ type: "press", button: "save" });
  }

  /** T3578, for tests: ask what the page shows; {@link onDidShowPage} follows. */
  askPage(): void {
    this.post({ type: "page" });
  }

  /** T2900, for tests: press the toolbar item with this text, also in its menu. */
  pressItem(text: string): void {
    this.post({ type: "press-item", text });
  }

  /** T2884, for tests: press Copy picture; {@link onDidCopyPicture} follows. */
  copyPicture(): void {
    this.post({ type: "press", button: "copy-picture" });
  }

  /** T3663: tells why nothing was saved or copied. */
  private tellNoPicture(told: string): void {
    void vscode.window.showErrorMessage(told);
    this.lacked.fire(told);
  }

  /** T3663: tells that the graphics card refused a part of what `pictures` show, with its reason `missing`, if any. */
  private tellMissing(pictures: string, missing: unknown): void {
    if (typeof missing === "string") {
      const told = `VOLAR: part of the drawing is missing in ${pictures}: the graphics card refused it (${missing}).`;
      void vscode.window.showWarningMessage(told);
      this.lacked.fire(told);
    }
  }

  /** Writes the picture (a PNG file in base 64) to the tests' target, or to a file the user picks. */
  private async writePicture(data: string, width: number, height: number, missing: unknown): Promise<void> {
    const target = this.pictureTarget;
    this.pictureTarget = undefined;
    const shown = this.shownUri === undefined ? undefined : vscode.Uri.parse(this.shownUri);
    if (shown === undefined) {
      return;
    }
    const name = (shown.path.split("/").pop() ?? "").replace(/\.avl$/i, "");
    const uri =
      target ??
      (await vscode.window.showSaveDialog({
        defaultUri: vscode.Uri.joinPath(shown, "..", `${name}.3d.png`),
        filters: { PNG: ["png"] },
        title: "Save the 3D view as PNG",
      }));
    if (uri !== undefined && (await saveFile(uri, Buffer.from(data, "base64")))) {
      this.tellMissing(fileName(uri.toString()), missing);
      this.picture.fire({ uri, width, height });
    }
  }

  /** T2866, for tests: the next Save frames saves its first frame at `first` without asking; null: as a dialog cancelled. */
  saveFramesTo(first: vscode.Uri | null): void {
    this.framesTarget = first;
  }

  /** T2866: asks where the frames of mode `mode` (from 0) of run case `n` go, then the page for them. */
  private async askFrames(n: number, mode: number): Promise<void> {
    const target = this.framesTarget;
    this.framesTarget = undefined;
    const shown = this.shownUri === undefined ? undefined : vscode.Uri.parse(this.shownUri);
    if (shown === undefined) {
      return;
    }
    const first =
      target !== undefined
        ? target
        : await vscode.window.showSaveDialog({
            defaultUri: vscode.Uri.joinPath(shown, "..", firstFrameName(fileName(this.shownUri ?? ""), n, mode)),
            filters: { PNG: ["png"] },
            title: "Save the animation's frames as numbered PNG files: the first one",
          });
    if (first === undefined || first === null) {
      this.framesSaved.fire([]);
      return;
    }
    this.frames = { first, data: [] };
    this.post({ type: "save-frames" });
  }

  /** T2866: writes the frames, once they are all there, and T2871 the file that plays them. */
  private async writeFrames(complete: boolean, missing: unknown): Promise<void> {
    const frames = this.frames;
    this.frames = undefined;
    if (frames === undefined) {
      return;
    }
    if (!complete || frames.data.length === 0) {
      this.framesSaved.fire([]);
      return;
    }
    const first = fileName(frames.first.toString());
    const names = [...frameNames(first, frames.data.length), animationName(first)];
    const files = names.map((name) => vscode.Uri.joinPath(frames.first, "..", name));
    const pictures = frames.data.map((d) => Buffer.from(d, "base64"));
    pictures.push(animatedPng(pictures, FRAMES_A_SECOND));
    // One after the other: the first that can't be written ends them, with one message.
    for (const [k, file] of files.entries()) {
      if (!(await saveFile(file, pictures[k]))) {
        this.framesSaved.fire(files.slice(0, k));
        return;
      }
    }
    const said = `VOLAR: ${frames.data.length} frames saved, and ${names[names.length - 1]}, which plays them`;
    void vscode.window.setStatusBarMessage(said, 8000);
    this.tellMissing("the frames", missing);
    this.framesSaved.fire(files);
  }

  /** T2905, for tests: press Change; {@link onDidColour} follows. */
  pressChange(): void {
    this.post({ type: "press", button: "change" });
  }

  /** T1711, for tests: press the toolbar's ? button (onDidShowKeys answers). */
  pressKeys(): void {
    this.post({ type: "press", button: "keys" });
  }

  /**
   * T1688, for tests: press key `key` on the view (Escape clears the
   * selection; onDidSelect answers); T1705: with Shift held when `shift`.
   */
  key(key: string, shift = false): void {
    this.post({ type: "key", key, shift });
  }

  /** T3656, for tests: the surfaces' shader no longer compiles, or does again. */
  breakShader(on: boolean): void {
    this.post({ type: "break-shader", on });
  }

  /** T3657, for tests: the graphics card drops the drawing, or gives its context back. */
  loseContext(on: boolean): void {
    this.post({ type: "lose-context", on });
  }

  /** T1651, for tests: click panel `panel` of geometry surface `surface` as the mouse does. */
  click(surface: number, panel: number): void {
    this.post({ type: "click", surface, panel });
  }

  /** Highlight what a model-tree item (by id) selects; T2873: the camera turns to it when it is out of view. */
  select(nodeId: string | undefined): void {
    this.selection = selectionOf(nodeId);
    this.post({ type: "select", selection: this.selection });
  }

  private post(message: unknown): void {
    if (this.panel === undefined) {
      return;
    }
    if (this.ready) {
      void this.panel.webview.postMessage(message);
    } else {
      this.queue.push(message);
    }
  }

  private receive(m: { type?: string } & Record<string, unknown>): void {
    if (m.type === "ready") {
      this.ready = true;
      const queued = this.queue;
      this.queue = [];
      queued.forEach((q) => this.post(q));
    } else if (m.type === "drawn") {
      const report = {
        // The drawing's own file: the panel may have turned to another since.
        uri: String(m.uri),
        summary: m.summary as DrawnReport["summary"],
        renderer: String(m.renderer),
        error: (m.error as string | null) ?? null,
      };
      this.lastDrawn = report;
      this.drawn.fire(report);
    } else if (m.type === "items") {
      this.items.fire({
        shown: (m.shown as Record<string, number> | undefined) ?? {},
        labels: Number(m.labels),
        scales: (m.scales as Record<string, number> | undefined) ?? {},
        scaleError: (m.scaleError as string | null) ?? null,
        hidden: Array.isArray(m.hidden) ? m.hidden.map(String) : [],
        perspective: m.perspective === true,
        angles: String(m.angles),
        anglesError: (m.anglesError as string | null) ?? null,
        survey: String(m.survey ?? ""),
        surveyError: (m.surveyError as string | null) ?? null,
        forcesError: (m.forcesError as string | null) ?? null,
      });
    } else if (m.type === "notes") {
      this.noted.fire(m.notes as PlotNote[]);
    } else if (m.type === "picture-copied") {
      const copied = pictureCopied(m);
      if (copied.error === null) {
        this.tellMissing("the copied picture", m.missing);
      }
      this.copied.fire(copied);
    } else if (m.type === "picture") {
      void this.writePicture(String(m.data), Number(m.width), Number(m.height), m.missing);
    } else if (m.type === "no-picture") {
      this.pictureTarget = undefined;
      this.tellNoPicture(`VOLAR: the picture wasn't ${String(m.done)}: ${String(m.error)}.`);
    } else if (m.type === "save-frames") {
      void this.askFrames(Number(m.case), Number(m.mode));
    } else if (m.type === "frame") {
      this.frames?.data.push(String(m.data));
    } else if (m.type === "frames") {
      if (typeof m.error === "string") {
        this.tellNoPicture(`VOLAR: the frames weren't saved: ${m.error}.`);
      }
      void this.writeFrames(m.complete === true, m.missing);
    } else if (m.type === "animated") {
      if (m.refused === true) {
        void vscode.window.showErrorMessage(
          "VOLAR: this mode can't be animated. Save the file and find its modes again; an older volar program doesn't give what the animation needs.",
        );
      }
      this.animated.fire((m.state as AnimatedReport | null) ?? null);
    } else if (m.type === "survey") {
      void this.survey(String(m.text));
    } else if (m.type === "forces") {
      void this.forces();
    } else if (m.type === "coloured") {
      this.coloured.fire({
        uri: this.shownUri ?? "",
        quantity: (m.quantity as string | null) ?? null,
        min: (m.min as number | null) ?? null,
        max: (m.max as number | null) ?? null,
        map: (m.map as string | null) ?? null,
        panels: Number(m.panels),
        range: String(m.range ?? "auto"),
        rangeError: (m.rangeError as string | null) ?? null,
        notes: Array.isArray(m.notes) ? m.notes.map(String) : [],
        hatched: Number(m.hatched),
        change: m.change === true,
        comparable: m.comparable === true,
      });
    } else if (m.type === "under") {
      this.under.fire((m.at as { surface: number; strip: number } | null) ?? null);
    } else if (m.type === "marked") {
      this.marked.fire({ at: (m.at as MarkedReport["at"]) ?? null, lines: Number(m.lines) });
    } else if (m.type === "strip-shown") {
      this.shownStrip.fire({
        surface: Number(m.surface),
        strip: Number(m.strip),
        found: m.found === true,
        moved: m.moved === true,
        target: Array.isArray(m.target) ? m.target.map(Number) : [],
        distance: Number(m.distance),
      });
    } else if (m.type === "selection-shown") {
      this.shownSelection.fire({
        selection: (m.selection as Selection | null) ?? null,
        found: m.found === true,
        moved: m.moved === true,
        target: Array.isArray(m.target) ? m.target.map(Number) : [],
        distance: Number(m.distance),
        lines: Number(m.lines),
        label: typeof m.label === "string" ? m.label : null,
      });
    } else if (m.type === "refused") {
      this.refused.fire(typeof m.error === "string" ? m.error : null);
    } else if (m.type === "context") {
      this.context.fire(m.lost === true);
    } else if (m.type === "turned") {
      this.turned.fire({
        view: String(m.view),
        azimuth: Number(m.azimuth),
        elevation: Number(m.elevation),
        distance: Number(m.distance),
        target: Array.isArray(m.target) ? m.target.map(Number) : [],
      });
    } else if (m.type === "keys-help") {
      this.keysHelp.fire({
        shown: m.shown === true,
        text: String(m.text),
        scale: m.scale === true,
        covers: m.covers === true,
        width: Number(m.width),
      });
    } else if (m.type === "page") {
      this.paged.fire({
        width: Number(m.width),
        height: Number(m.height),
        head: Number(m.head),
        menu: (m.menu as PageReport["menu"] | undefined) ?? null,
        state: String(m.state),
        status: String(m.status),
      });
    } else if (m.type === "viewed") {
      this.viewed.fire(Array.isArray(m.target) ? m.target.map(Number) : []);
    } else if (m.type === "hovered") {
      this.hovered.fire(typeof m.label === "string" ? m.label : null);
    } else if (m.type === "selected") {
      this.selected.fire({
        selection: (m.selection as Selection | null) ?? null,
        highlighted: Number(m.highlighted),
      });
    } else if (m.type === "pick") {
      const sel = m.selection as Selection | null;
      this.selection = sel;
      const surface = sel?.kind === "surface" ? this.tree.current?.surfaces[sel.index] : undefined;
      const uri = this.tree.document;
      if (surface !== undefined && uri !== undefined) {
        void revealLine(uri, surface.line);
      }
      if (typeof m.surface === "number" && typeof m.strip === "number") {
        this.pickedStrip.fire({
          surface: m.surface,
          strip: m.strip,
          ...(typeof m.quantity === "string" ? { quantity: m.quantity } : {}),
        });
      }
    }
  }

  private html(webview: vscode.Webview, media: vscode.Uri, vendor: vscode.Uri): string {
    return geometryPage({
      nonce: crypto.randomBytes(16).toString("base64"),
      source: webview.cspSource,
      three: webview.asWebviewUri(vscode.Uri.joinPath(vendor, "three.js")).toString(),
      main: webview.asWebviewUri(vscode.Uri.joinPath(media, "geometry.js")).toString(),
    });
  }

  dispose(): void {
    this.panel?.dispose();
    this.subscriptions.forEach((s) => s.dispose());
    this.coloured.dispose();
    this.items.dispose();
    this.noted.dispose();
    this.paged.dispose();
    this.copied.dispose();
    this.picture.dispose();
    this.marked.dispose();
    this.under.dispose();
    this.framesSaved.dispose();
    this.animated.dispose();
    this.hovered.dispose();
    this.pickedStrip.dispose();
    this.shownStrip.dispose();
    this.shownSelection.dispose();
    this.viewed.dispose();
    this.turned.dispose();
    this.keysHelp.dispose();
    this.drawn.dispose();
    this.selected.dispose();
  }
}
