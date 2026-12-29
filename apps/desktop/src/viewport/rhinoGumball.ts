import { PointerOwner } from "./pointerOwner";
import * as THREE from "three";
import { snapGumballAngle } from "./gumballFrame";
import { getGumballSettings } from "./gumballSettings";
import { canonicalizeDirection, cleanCoord, snapGuardRotationAngle, snapGuardScaleFactor, type PrecisionGuardConfig } from "./precisionGuard";

/* ================================================================== */
/*  Rhino 9 Gumball — all-in-one Move / Rotate / Scale / Planar /      */
/*  Extrude manipulator (replaces the generic TransformControls).      */
/*                                                                     */
/*  * Constant screen-space size: root.scale = cameraDistance * 0.14   */
/*    * sizeMultiplier (orthographic panes use the frustum height).    */
/*  * Always drawn on top: depthTest:false + renderOrder 999.          */
/*  * Every handle is live at once — no M/R/S mode switching:          */
/*      - 3 move arrows (+X red, +Y green, +Z blue, shaft + crisp cone) */
/*      - 3 rotate quarter-circle arcs (red YZ, green XZ, blue XY)     */
/*      - 3 scale hollow squares on dashed stems along -X/-Y/-Z       */
/*        (Shift-drag scales uniformly in 3D)                          */
/*      - planar-move 2x2 grid squares (+X+Y quadrant, +Y+Z, +Z+X)    */
/*      - center white ring dot (free 3D move)                         */
/*      - Rhino extrude ball (outer ring + filled inner dot) midway    */
/*        along valid extrusion axes, separate from movement arrows   */
/*  * Drag math mutates the shared pivot Object3D; the host applies   */
/*    live previews + commits through the existing gumball.ts path.    */
/*  * Pointer handling: pointerdown hit-tests the handles (registered */
/*    before OrbitControls so a grabbed handle never starts an orbit  */
/*    or a pick), window pointermove drives the live drag, pointerup   */
/*    commits. Ctrl-drag copy is preserved (read live at commit).     */
/* ================================================================== */

import type { WallCut } from "../app/rhino/wallHole";
export type RhinoGumballHandleKind = "cut" | "move" | "rotate" | "scale" | "plane" | "center" | "extrude";

export interface RhinoGumballHandleInfo {
  kind: RhinoGumballHandleKind;
  /** Unit drag axis in gumball-local space. Signful: scale handles point along -axis, extrude along a positive axis. */
  axisLocal: THREE.Vector3;
  /** 0 = X, 1 = Y, 2 = Z for axis handles / plane normals; -1 for center. */
  axisIndex: number;
  /** Plane handles: the two in-plane local basis axes. */
  planeU?: THREE.Vector3;
  /** Standalone authored planar surface, not the legacy curve/sub-face dot. */
  surfaceExtrude?: boolean;
  planeV?: THREE.Vector3;
}

export interface RhinoGumballDragResult {
  handle: RhinoGumballHandleInfo;
  /** World-space drag axis, including the actual extrusion axis. */
  axisWorld: THREE.Vector3;
  /** Signed extrude distance (extrude handles only, 0 otherwise). */
  distance: number;
  /** Ctrl-copy state at commit time. */
  copy: boolean;
}

// The wall pilot supports only a plain, one-sided Cut. Shift has distinct
// two-sided semantics, so never downgrade it to a one-sided preview.
function modifiedSingleSidedHandle(e: PointerEvent) {
  return e.shiftKey || e.altKey || e.ctrlKey || e.metaKey;
}

export interface RhinoGumballOptions {
  exactSubGripActive?():boolean;
  onCutChange?: (state:{distance:number;ready:boolean}|null)=>void;
  owner?:PointerOwner;
  scene: THREE.Scene;
  domElement: HTMLElement;
  /** Shared pivot Object3D (seated at the selection / face centroid by the host). */
  pivot: THREE.Object3D;
  /** Client → active-pane NDC (null when outside the viewport). */
  toNdc: (clientX: number, clientY: number) => THREE.Vector2 | null;
  /** Active pane camera used for hit-testing and drag planes. */
  getCamera: () => THREE.PerspectiveCamera | THREE.OrthographicCamera | null;
  /** Live Ctrl-copy state (seeded at drag start, toggled by Ctrl taps mid-drag). */
  isCopy: () => boolean;
  /** Visual size multiplier (options.modelingAids.gumballSize, default 1). */
  size?: number;
  onDragStart?: (handle: RhinoGumballHandleInfo, ctrlOrAltDown: boolean, altDown: boolean) => void;
  onBeginSurfaceExtrude?: (axis: THREE.Vector3) => boolean;
  onPreview?: (handle: RhinoGumballHandleInfo) => void;
  /** Optional host snap for pointer scaling. Numeric entry never passes here. */
  mapPointerRotation?:(radians:number,snapped:number)=>number;
  mapPointerScale?: (factor:number, axisIndex:number, uniform:boolean)=>number;
  onCancel?: () => boolean;
  onCommit?: (result: RhinoGumballDragResult) => void;
  /**
   * Click-without-drag (`pointerdown` → `pointerup` with
   * `< GUMBALL_NUMERIC_CLICK_MAX_PX` movement) on a move arrow, rotate
   * arc, scale square, or extrude dot. The pivot is restored exactly to
   * the drag-start transform before this fires (and `onCommit` does NOT),
   * so the host can open the Rhino-style click-to-type numeric input and
   * apply the typed value against the preserved drag-start snapshot.
   */
  onClick?: (
    handle: RhinoGumballHandleInfo,
    axisWorld: THREE.Vector3,
    clientX: number,
    clientY: number,
  ) => void;
  /** Live extrusion ghost preview (active=false fires once on drag end, before onCommit). */
  onExtrudePreview?: (distance: number, axisWorld: THREE.Vector3, active: boolean) => void;
  onHoverChange?: (handle: RhinoGumballHandleInfo | null) => void;
}

/* ================================================================== */
/*  Rhino 9 Gumball click-to-type numeric input (pure helpers)         */
/* ================================================================== */

/** Max pointer travel (px) for a click vs. a drag. Strictly less-than. */
export const GUMBALL_NUMERIC_CLICK_MAX_PX = 4;

export function isGumballClickMovement(dx: number, dy: number): boolean {
  return Number.isFinite(dx) && Number.isFinite(dy) && Math.hypot(dx, dy) < GUMBALL_NUMERIC_CLICK_MAX_PX;
}

type GumballNumericToken =
  | { type: "num"; value: number }
  | { type: "op"; op: "+" | "-" | "*" | "/" }
  | { type: "lparen" }
  | { type: "rparen" };

/**
 * Parse a Rhino calculator-style numeric expression without `eval`:
 * signed floats (`-5.5`, `+3`, `.5`, `5.`), scientific notation, and
 * simple `+ - * /` expressions with parentheses (`2*3`, `10/4`,
 * `(2+3)*2`), `*` > `+` precedence, left-associative. Returns `null`
 * for empty/invalid input, trailing garbage, or division by zero.
 */
export function parseGumballNumericExpression(input: string): number | null {
  if (typeof input !== "string") return null;
  const text = input.trim();
  if (!text) return null;
  const tokens: GumballNumericToken[] = [];
  let i = 0;
  while (i < text.length) {
    const ch = text[i]!;
    if (ch === " " || ch === "\t" || ch === "\n" || ch === "\r") {
      i += 1;
      continue;
    }
    if ((ch >= "0" && ch <= "9") || ch === ".") {
      const m = /^(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?/.exec(text.slice(i));
      if (!m) return null;
      const value = Number(m[0]);
      if (!Number.isFinite(value)) return null; /* e.g. 1e999 */
      tokens.push({ type: "num", value });
      i += m[0].length;
      continue;
    }
    if (ch === "+" || ch === "-") {
      tokens.push({ type: "op", op: ch });
      i += 1;
      continue;
    }
    if (ch === "*" || ch === "/" || ch === "x" || ch === "X" || ch === "×" || ch === "÷") {
      tokens.push({ type: "op", op: ch === "*" || ch === "x" || ch === "X" || ch === "×" ? "*" : "/" });
      i += 1;
      continue;
    }
    if (ch === "(") {
      tokens.push({ type: "lparen" });
      i += 1;
      continue;
    }
    if (ch === ")") {
      tokens.push({ type: "rparen" });
      i += 1;
      continue;
    }
    return null;
  }
  if (tokens.length === 0) return null;

  let pos = 0;
  function parseAtom(): number | null {
    const tok = tokens[pos];
    if (!tok) return null;
    if (tok.type === "op" && (tok.op === "+" || tok.op === "-")) {
      pos += 1;
      const inner = parseAtom();
      if (inner === null) return null;
      return tok.op === "-" ? -inner : inner;
    }
    if (tok.type === "lparen") {
      pos += 1;
      const inner = parseExpr();
      if (inner === null) return null;
      if (tokens[pos]?.type !== "rparen") return null;
      pos += 1;
      return inner;
    }
    if (tok.type === "num") {
      pos += 1;
      return tok.value;
    }
    return null;
  }
  function parseTerm(): number | null {
    let value = parseAtom();
    if (value === null) return null;
    for (;;) {
      const tok = tokens[pos];
      if (!tok || tok.type !== "op" || (tok.op !== "*" && tok.op !== "/")) return value;
      pos += 1;
      const rhs = parseAtom();
      if (rhs === null) return null;
      if (tok.op === "/" && rhs === 0) return null;
      value = tok.op === "*" ? value * rhs : value / rhs;
      if (!Number.isFinite(value)) return null;
    }
  }
  function parseExpr(): number | null {
    let value = parseTerm();
    if (value === null) return null;
    for (;;) {
      const tok = tokens[pos];
      if (!tok || tok.type !== "op" || (tok.op !== "+" && tok.op !== "-")) return value;
      pos += 1;
      const rhs = parseTerm();
      if (rhs === null) return null;
      value = tok.op === "+" ? value + rhs : value - rhs;
      if (!Number.isFinite(value)) return null;
    }
  }

  const result = parseExpr();
  if (result === null || pos !== tokens.length || !Number.isFinite(result)) return null;
  return result;
}

export type GumballNumericMode = "translate" | "rotate" | "scale" | "extrude";

export interface GumballNumericTransform {
  kind: RhinoGumballHandleKind;
  mode: GumballNumericMode;
  handle: RhinoGumballHandleInfo;
  /** Parsed value: distance (move/extrude), degrees (rotate), factor (scale). */
  value: number;
  /** Exact world-space translation: move/extrude `axisWorld * value`, else `[0,0,0]`. */
  translate: [number, number, number];
  /** One-hot axis component in degrees for rotate (mirrors GumballTransformDelta), else `[0,0,0]`. */
  rotateDeg: [number, number, number];
  /** Exact rotation angle in degrees (`value` for rotate, else 0); pair with `axisWorld`. */
  angleDeg: number;
  /** Exact world rotation/extrusion axis (normalized). */
  axisWorld: [number, number, number];
  /** Per-axis factors: `value` on the handle axis for scale, else `[1,1,1]`. */
  scale: [number, number, number];
  /** Signed extrude (or move) distance along `axisWorld`; 0 for rotate/scale. */
  distance: number;
}

export interface GumballNumericTransformOptions {
  /** World-space handle axis; defaults to the handle's local axis. */
  axisWorld?: THREE.Vector3 | [number, number, number];
}

/**
 * Build the exact numeric transform for a clicked handle and a parsed
 * value. Move/extrude translate along the (world) handle axis by
 * `value`; rotate is `value` degrees about that axis (also exposed as a
 * one-hot `rotateDeg` like `GumballTransformDelta`); scale multiplies
 * the handle axis by `value` (must be `> 0`). Returns `null` for
 * non-finite values, a non-positive scale factor, an out-of-range axis,
 * or handles with no single numeric value (`plane` / `center`).
 */
export function buildGumballNumericTransform(
  handle: RhinoGumballHandleInfo,
  value: number,
  options: GumballNumericTransformOptions = {},
): GumballNumericTransform | null {
  if (!handle || !Number.isFinite(value)) return null;
  if (handle.kind === "plane" || handle.kind === "center") return null;
  let axis: THREE.Vector3;
  if (options.axisWorld) {
    axis = Array.isArray(options.axisWorld)
      ? new THREE.Vector3(options.axisWorld[0], options.axisWorld[1], options.axisWorld[2])
      : options.axisWorld.clone();
  } else if (handle.axisLocal) {
    axis = handle.axisLocal.clone();
  } else {
    return null;
  }
  if (!Number.isFinite(axis.x) || !Number.isFinite(axis.y) || !Number.isFinite(axis.z)) return null;
  if (axis.lengthSq() < 1e-12) return null;
  axis.normalize();
  const axisWorld: [number, number, number] = [axis.x, axis.y, axis.z];
  const cz = (n: number): number => (n === 0 ? 0 : n); /* normalize -0 → 0 */
  const scaled: [number, number, number] = [cz(axis.x * value), cz(axis.y * value), cz(axis.z * value)];
  const axisIndex = handle.axisIndex;
  const validAxis = axisIndex >= 0 && axisIndex <= 2;

  if (handle.kind === "move") {
    if (!validAxis) return null;
    return {
      kind: "move",
      mode: "translate",
      handle,
      value,
      translate: scaled,
      rotateDeg: [0, 0, 0],
      angleDeg: 0,
      axisWorld,
      scale: [1, 1, 1],
      distance: value,
    };
  }
  if (handle.kind === "rotate") {
    if (!validAxis) return null;
    const rotateDeg: [number, number, number] = [0, 0, 0];
    rotateDeg[axisIndex] = value;
    return {
      kind: "rotate",
      mode: "rotate",
      handle,
      value,
      translate: [0, 0, 0],
      rotateDeg,
      angleDeg: value,
      axisWorld,
      scale: [1, 1, 1],
      distance: 0,
    };
  }
  if (handle.kind === "scale") {
    if (!validAxis || value <= 0) return null;
    const scale: [number, number, number] = [1, 1, 1];
    scale[axisIndex] = value;
    return {
      kind: "scale",
      mode: "scale",
      handle,
      value,
      translate: [0, 0, 0],
      rotateDeg: [0, 0, 0],
      angleDeg: 0,
      axisWorld,
      scale,
      distance: 0,
    };
  }
  if (handle.kind === "cut") return null;
  /* extrude */
  return {
    kind: "extrude",
    mode: "extrude",
    handle,
    value,
    translate: scaled,
    rotateDeg: [0, 0, 0],
    angleDeg: 0,
    axisWorld,
    scale: [1, 1, 1],
    distance: value,
  };
}

/* ---- visual constants (unit gumball; root is scaled per frame) ---- */
const GB_X = new THREE.Vector3(1, 0, 0);
const GB_Y = new THREE.Vector3(0, 1, 0);
const GB_Z = new THREE.Vector3(0, 0, 1);
const COLOR_X = 0xef4444; /* +X move arrow: red   */
const COLOR_Y = 0x22c55e; /* +Y move arrow: green */
const COLOR_Z = 0x3b82f6; /* +Z move arrow: blue  */
const COLOR_CENTER = 0xf8fafc;
const COLOR_EXTRUDE = 0xffd84d;
const COLOR_PLANE = 0xe2e8f0;
const SHAFT_START = 0.3;
const SHAFT_LEN = 0.55;
const SHAFT_R = 0.011;
const CONE_R = 0.048;
const CONE_LEN = 0.18;
const ARC_R = 0.66;
const ARC_TUBE = 0.011;
const STEM_START = 0.34;
const STEM_END = 0.8;
const SCALE_SQ_AT = 0.92;
const SCALE_SQ_HALF = 0.085;
const PLANE_AT = 0.38;
const PLANE_HALF = 0.105;
const CENTER_RING_IN = 0.078;
const CENTER_RING_OUT = 0.115;
const CENTER_DOT_R = 0.035;
const EXTRUDE_AT = 0.55;
const EXTRUDE_RING_R = 0.075;
const EXTRUDE_RING_TUBE = 0.018;
const EXTRUDE_DOT_R = 0.042;
const HOVER_TINT = new THREE.Color(0xffffff);

interface DragState {
  cut?: ReturnType<WallCut["begin"]>;
  handle: RhinoGumballHandleInfo;
  camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  axisWorld: THREE.Vector3;
  plane: THREE.Plane;
  planeU: THREE.Vector3;
  planeV: THREE.Vector3;
  rotateU: THREE.Vector3;
  rotateV: THREE.Vector3;
  startPos: THREE.Vector3;
  startQuat: THREE.Quaternion;
  startScale: THREE.Vector3;
  startParam: number;
  startHit: THREE.Vector3;
  lastAngle: number;
  angleAccum: number;
  lastScaleFactor?: number;
  refLen: number;
  distance: number;
  startClientX: number;
  startClientY: number;
}

interface HandleVisual {
  mat: THREE.Material & { color: THREE.Color };
  base: THREE.Color;
}

function matBasic(color: number, opacity = 1): THREE.MeshBasicMaterial {
  return new THREE.MeshBasicMaterial({
    color,
    transparent: true,
    opacity,
    depthTest: false,
    depthWrite: false,
    side: THREE.DoubleSide,
    toneMapped: false,
  });
}

/* Zero-draw pick proxies: material.visible=false skips the render list
   while Mesh.raycast (r170) ignores material visibility — the geometry
   stays fully raycastable. */
function matProxy(): THREE.MeshBasicMaterial {
  return new THREE.MeshBasicMaterial({
    visible: false,
    depthTest: false,
    depthWrite: false,
    toneMapped: false,
  });
}

export class RhinoGumball {
  readonly root = new THREE.Group();
  private readonly opts: RhinoGumballOptions;
  private readonly raycaster = new THREE.Raycaster();
  private readonly planarHandles: { mesh: THREE.Mesh; lines?: THREE.Object3D; proxy: THREE.Mesh; axis: THREE.Vector3 }[] = [];
  private readonly hitTargets: THREE.Mesh[] = [];
  private readonly handleVisuals = new Map<string, HandleVisual[]>();
  private readonly centerBillboard = new THREE.Group();
  private cut?: WallCut;
  private cutBillboard?: THREE.Group;
  private cutProxy?: THREE.Mesh;
  get cutting() { return !!this.drag?.cut; }
  get surfaceExtruding() { return !!this.drag?.handle.surfaceExtrude; }

  // Separate hit target beyond the translation arrow. It is never a move,
  // extrusion or scale handle, including click-without-drag and Alt.
  setCut(cut?:WallCut) {
    this.cut = cut;
    if (!cut || this.cutBillboard) return;
    const billboard = this.cutBillboard = new THREE.Group();
    billboard.name = "WallCut";
    const diamond = new THREE.Mesh(new THREE.PlaneGeometry(.185,.185), matBasic(0xe82066));
    diamond.rotation.z = Math.PI/4;
    const minus = new THREE.Mesh(new THREE.PlaneGeometry(.13,.033), matBasic(0xffffff));
    minus.position.z=.003;
    minus.renderOrder=diamond.renderOrder+1;
    this.cutProxy = new THREE.Mesh(new THREE.SphereGeometry(.13,10,8),matProxy());
    billboard.add(diamond,minus,this.cutProxy);
    this.root.add(billboard);
    this.hitTargets.push(this.cutProxy);
  }
  private readonly extrudeHandles: { billboard: THREE.Group; proxy: THREE.Mesh; axis: THREE.Vector3 }[] = [];
  private readonly owner:PointerOwner;
  private drag: DragState | null = null;
  private enabled = false;
  private subGripAxes?:number;
  private readonly moveGroups:THREE.Group[]=[];
  private readonly scaleGroups:THREE.Group[]=[];
  /** Direct-edit grips show only movable arrows; hidden handles do not steal hits. */
  setSubGripAxes(mask?:number){
    if(this.subGripAxes===mask)return;
    this.subGripAxes=mask;
    this.moveGroups.forEach((g,i)=>{g.visible=mask===undefined||!!(mask&(1<<i));});
    this.scaleGroups.forEach(g=>{g.visible=mask===undefined;});
    this.centerBillboard.visible=mask===undefined;
    for(const target of this.hitTargets){
      const h=target.userData.rhinoHandle as RhinoGumballHandleInfo|undefined;
      if(h&&(h.kind==="move"||h.kind==="scale"||h.kind==="center"))
        target.layers.mask=mask===undefined||h.kind==="move"&&!!(mask&(1<<h.axisIndex))?1:0;
    }
  }
  private extrudeAxes = 0;
  private surfaceExtrude = false;
  private exactExtrude = false;
  private sizeMultiplier = 1;
  private translateSnap: number | null = null;
  private rotateSnap: number | null = null;
  private shiftRotateSnap: number = Math.PI / 4;
  private precisionGuard: PrecisionGuardConfig = { enabled: false, angleDeg: 2 };
  private hoverKey = "";
  /* scratch objects (per-frame / per-move math, no allocation churn) */
  private readonly _v1 = new THREE.Vector3();
  private readonly _v2 = new THREE.Vector3();
  private readonly _v3 = new THREE.Vector3();
  private readonly _q1 = new THREE.Quaternion();

  constructor(options: RhinoGumballOptions) {
    this.opts = options;
    this.owner=options.owner ?? new PointerOwner();
    this.sizeMultiplier = options.size && options.size > 0 ? options.size : 1;
    this.root.name = "RhinoGumball";
    this.root.visible = false;
    this.build();
    options.scene.add(this.root);
    /* Registered before OrbitControls (the host constructs this first):
       a handle grab can then stopImmediatePropagation the pointerdown so
       neither orbit nor object picking ever sees it. */
    options.domElement.addEventListener("pointerdown", this.onPointerDown);
    options.domElement.addEventListener("pointermove", this.onHoverPointerMove);
  }

  get dragging(): boolean {
    return this.drag !== null;
  }

  /* ---- live configuration (host sync effect) ---- */

  setSize(mult: number): void {
    this.sizeMultiplier = mult > 0 ? mult : 1;
  }

  setTranslateSnap(step: number | null): void {
    this.translateSnap = step && step > 1e-9 ? step : null;
  }

  setRotateSnap(rad: number | null): void {
    this.rotateSnap = rad && rad > 1e-9 ? rad : null;
  }

  setShiftRotateSnap(rad: number | null): void {
    this.shiftRotateSnap = rad && rad > 1e-9 ? rad : Math.PI / 4;
  }

  setPrecisionGuard(guard: PrecisionGuardConfig): void {
    this.precisionGuard = guard;
  }

  setCanExtrude(value: boolean): void {
    this.extrudeAxes = value ? 4 : 0;
    this.surfaceExtrude = false;
    this.exactExtrude = false;
    this.syncExtrudeVisibility();
  }

  /** Exact root curves/sheets use native extrusion, independent of the legacy surface lease. */
  setExactExtrudeAxes(mask: number): void {
    this.extrudeAxes = mask;
    this.surfaceExtrude = false;
    this.exactExtrude = true;
    this.syncExtrudeVisibility();
  }

  setSurfaceExtrudeAxes(mask: number): void {
    this.extrudeAxes = mask;
    this.surfaceExtrude = true;
    this.exactExtrude = false;
    this.syncExtrudeVisibility();
  }

  private syncExtrudeVisibility(view?: THREE.Vector3): void {
    for (let i = 0; i < this.extrudeHandles.length; i++) {
      const {billboard, proxy, axis} = this.extrudeHandles[i];
      // End-on dots would overlap the pivot and have no reliable screen travel.
      const visible = this.enabled && (this.extrudeAxes & (1 << i)) !== 0 &&
        (!(this.surfaceExtrude||this.exactExtrude) || !view || Math.abs(view.dot(axis)) < .9995);
      billboard.visible = visible;
      proxy.layers.mask = visible ? 1 : 0;
    }
  }

  setEnabled(value: boolean): void {
    this.enabled = value;
    this.root.visible = value;
    this.syncExtrudeVisibility();
    if (!value) this.setHover(null);
  }

  /* ---- per-frame update: constant screen size + pivot follow ---- */

  update(camera: THREE.PerspectiveCamera | THREE.OrthographicCamera, forPick = false): void {
    this.opts.pivot.updateMatrixWorld(true);
    this.root.position.setFromMatrixPosition(this.opts.pivot.matrixWorld);
    /* A rotate drag keeps the gumball at its start orientation so the
       arc handle stays under the cursor (Rhino behavior). */
    const frozenQuat = this.drag && this.drag.handle.kind === "rotate" ? this.drag.startQuat : null;
    if (frozenQuat) {
      this.root.quaternion.copy(frozenQuat);
    } else {
      this.opts.pivot.getWorldQuaternion(this._q1);
      this.root.quaternion.copy(this._q1);
    }
    let extent: number;
    if (camera instanceof THREE.PerspectiveCamera) {
      extent = camera.position.distanceTo(this.root.position);
    } else {
      extent = (camera.top - camera.bottom) / Math.max(camera.zoom, 1e-6);
    }
    // In an axis view a quarter arc collapses onto the wrong-coloured
    // translation shaft. Hide edge-on arcs, planes and their hit proxies.
    const view = camera.getWorldDirection(this._v1).applyQuaternion(this._q1.copy(this.root.quaternion).invert());
    const aligned = camera instanceof THREE.OrthographicCamera &&
      Math.max(Math.abs(view.x), Math.abs(view.y), Math.abs(view.z)) > 1 - 1e-12;
    for (const { mesh, lines, proxy, axis } of this.planarHandles) {
      mesh.visible = this.subGripAxes===undefined&&(!aligned || Math.abs(view.dot(axis)) > 0.5);
      if (lines) lines.visible = mesh.visible;
      proxy.layers.mask = mesh.visible ? mesh.layers.mask : 0;
    }
    this.root.scale.setScalar(Math.max(extent, 0.05) * 0.14 * this.sizeMultiplier);
    this.root.visible = this.enabled;
    this.syncExtrudeVisibility(view);
    /* Camera-facing ring dot + extrude ball billboards (local = root⁻¹ · cam). */
    this._q1.copy(this.root.quaternion).invert();
    this.centerBillboard.quaternion.copy(this._q1).multiply(camera.quaternion);
    for (const {billboard} of this.extrudeHandles) billboard.quaternion.copy(this._q1).multiply(camera.quaternion);
    if (this.cutBillboard && this.cutProxy) {
      const cut = this.cut;
      const visible = !!cut && camera instanceof THREE.PerspectiveCamera &&
        Math.abs(view.getComponent(cut.axis)) < .85;
      this.cutBillboard.visible = visible;
      this.cutProxy.layers.mask = visible ? 1 : 0;
      if (cut && visible) {
        const axis = cut.axis === 0 ? GB_X : GB_Y;
        this.cutBillboard.position.copy(axis).multiplyScalar(1.5);
        this.cutBillboard.quaternion.copy(this.centerBillboard.quaternion);
        this.cutProxy.userData.rhinoHandle = {kind:"cut",axisIndex:cut.axis,axisLocal:axis};
      }
    }
    // Each pane renders immediately after rebasing. WebGLRenderer already
    // propagates the entire scene before projection. Raycasts can run between
    // renders and must see this pane's transform synchronously.
    if (forPick || !this.opts.scene.matrixWorldAutoUpdate) this.root.updateMatrixWorld(true);
  }

  /* ---- picking ---- */

  pick(clientX: number, clientY: number, targets?: Array<THREE.Object3D>): RhinoGumballHandleInfo | null {
    if (this.drag || !this.enabled || !this.root.visible) return null;
    const camera = this.opts.getCamera();
    const ndc = this.opts.toNdc(clientX, clientY);
    if (!camera || !ndc) return null;
    // In 4View the last pane drawn need not own this ray. Rebase the
    // shared handle scale, billboards and hit masks for the same pane as NDC.
    this.update(camera, true);
    this.raycaster.setFromCamera(ndc, camera);
    this.pickHits.length = 0;
    const hits = this.raycaster.intersectObjects(targets ?? this.hitTargets, false, this.pickHits);
    if (!hits.length) return null;
    // In orthographic axis views a depth-axis proxy sits in front of the
    // pivot but has zero screen travel. Keep the actual center ring draggable.
    if (camera instanceof THREE.OrthographicCamera && hits.length > 1) {
      const ray = this.raycaster.ray;
      const radius = CENTER_RING_OUT * this.root.scale.x;
      if (ray.distanceSqToPoint(this.root.position) <= radius * radius) {
        let center: RhinoGumballHandleInfo | undefined, collapsed = false;
        for (const hit of hits) {
          const h = hit.object.userData.rhinoHandle as RhinoGumballHandleInfo | undefined;
          if (!h) continue;
          if (h.kind === "center") center = h;
          else if (h.kind === "move" || h.kind === "scale" || h.kind === "extrude") {
            const axis = this._v3.copy(h.axisLocal).applyQuaternion(this.root.quaternion);
            if (Math.abs(ray.direction.dot(axis)) > 1 - 1e-10) collapsed = true;
          }
        }
        if (center && collapsed) return center;
      }
    }
    const tol = Math.max(this.root.scale.x, 0) * 0.09;
    let best: RhinoGumballHandleInfo | null = null;
    let bestPri = 5;
    for (let i = 0; i < hits.length; i++) {
      if (hits[i].distance > hits[0].distance + tol) break;
      const info = hits[i].object.userData.rhinoHandle as RhinoGumballHandleInfo | undefined;
      if (!info) continue;
      if (info.kind === "extrude" && !(this.extrudeAxes & (1 << info.axisIndex))) continue;
      const pri = info.kind === "center" || info.kind === "extrude" ? 0 : info.kind === "scale" ? 1 : info.kind === "move" ? 2 : info.kind === "plane" ? 3 : 4;
      if (pri < bestPri) { bestPri = pri; best = info; if (pri === 0) break; }
    }
    return best?.kind === "extrude" && this.surfaceExtrude ? {...best, surfaceExtrude:true} : best;
  }

  private pickHits: Array<THREE.Intersection> = [];

  /* ---- handle construction ---- */

  private registerHandleVisuals(key: string, mats: Array<THREE.Material & { color: THREE.Color }>): void {
    this.handleVisuals.set(
      key,
      mats.map((mat) => ({ mat, base: mat.color.clone() })),
    );
  }

  private static handleKey(info: RhinoGumballHandleInfo): string {
    return `${info.kind}:${info.axisIndex}`;
  }

  private build(): void {
    this.buildArrow(GB_X.clone(), COLOR_X, 0);
    this.buildArrow(GB_Y.clone(), COLOR_Y, 1);
    this.buildArrow(GB_Z.clone(), COLOR_Z, 2);
    /* Rotate quarter arcs: red rotates about X (YZ plane), green about Y
       (XZ plane), blue about Z (XY plane) — each spanning its two axes. */
    this.buildRotateArc(GB_X.clone(), GB_Y.clone(), GB_Z.clone(), COLOR_X, 0);
    this.buildRotateArc(GB_Y.clone(), GB_Z.clone(), GB_X.clone(), COLOR_Y, 1); /* Z->X: positive about +Y (right-handed) */
    this.buildRotateArc(GB_Z.clone(), GB_X.clone(), GB_Y.clone(), COLOR_Z, 2);
    this.buildScaleHandle(GB_X.clone(), COLOR_X, 0);
    this.buildScaleHandle(GB_Y.clone(), COLOR_Y, 1);
    this.buildScaleHandle(GB_Z.clone(), COLOR_Z, 2);
    /* Planar move 2x2 grid squares (Rhino shows all three quadrants). */
    this.buildPlaneHandle(GB_Z.clone(), GB_X.clone(), GB_Y.clone(), COLOR_PLANE, 2);
    this.buildPlaneHandle(GB_X.clone(), GB_Y.clone(), GB_Z.clone(), COLOR_PLANE, 0);
    this.buildPlaneHandle(GB_Y.clone(), GB_Z.clone(), GB_X.clone(), COLOR_PLANE, 1);
    this.buildCenterDot();
    [GB_X, GB_Y, GB_Z].forEach((axis, i) => this.buildExtrudeBall(axis, i));
    this.root.traverse((obj) => {
      if (obj.renderOrder === 0) obj.renderOrder = 999;
    });
  }

  private buildArrow(axisLocal: THREE.Vector3, color: number, axisIndex: number): void {
    const g = new THREE.Group();
    g.quaternion.setFromUnitVectors(GB_Y, axisLocal);
    const mat = matBasic(color);
    const shaft = new THREE.Mesh(new THREE.CylinderGeometry(SHAFT_R + 0.004, SHAFT_R + 0.004, SHAFT_LEN, 12), mat);
    shaft.position.y = SHAFT_START + SHAFT_LEN / 2;
    shaft.renderOrder = 1000;
    const cone = new THREE.Mesh(new THREE.ConeGeometry(CONE_R + 0.005, CONE_LEN, 16), mat);
    cone.position.y = SHAFT_START + SHAFT_LEN + CONE_LEN / 2;
    cone.renderOrder = 1000;
    g.add(shaft, cone);
    const proxy = new THREE.Mesh(new THREE.CylinderGeometry(0.062, 0.055, 0.72, 8), matProxy());
    proxy.position.y = SHAFT_START + 0.38;
    const info: RhinoGumballHandleInfo = { kind: "move", axisLocal: axisLocal.clone(), axisIndex };
    proxy.userData.rhinoHandle = info;
    g.add(proxy);
    this.hitTargets.push(proxy);
    this.root.add(g);
    this.moveGroups[axisIndex]=g;
    this.registerHandleVisuals(`move:${axisIndex}`, [mat]);
  }

  private buildRotateArc(
    axis: THREE.Vector3,
    inPlaneA: THREE.Vector3,
    inPlaneB: THREE.Vector3,
    color: number,
    axisIndex: number,
  ): void {
    /* TorusGeometry sweeps in the XY plane from +X toward +Y: map the
       torus basis onto (inPlaneA, inPlaneB, axis). */
    let a = inPlaneA.clone();
    let b = inPlaneB.clone();
    const ax = axis.clone();
    if (new THREE.Vector3().crossVectors(a, b).dot(ax) < 0) { const t = a; a = b; b = t; }
    const quat = new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().makeBasis(a, b, ax));
    const mat = matBasic(color);
    const arc = new THREE.Mesh(new THREE.TorusGeometry(ARC_R, ARC_TUBE + 0.003, 10, 48, Math.PI / 2), mat);
    arc.quaternion.copy(quat);
    arc.renderOrder = 1000;
    const proxy = new THREE.Mesh(new THREE.TorusGeometry(ARC_R, 0.045, 6, 20, Math.PI / 2), matProxy());
    proxy.quaternion.copy(quat);
    const info: RhinoGumballHandleInfo = { kind: "rotate", axisLocal: axis.clone(), axisIndex };
    proxy.userData.rhinoHandle = info;
    this.hitTargets.push(proxy);
    this.planarHandles.push({ mesh: arc, proxy, axis });
    this.root.add(arc, proxy);
    this.registerHandleVisuals(`rotate:${axisIndex}`, [mat]);
  }

  private buildScaleHandle(axisLocal: THREE.Vector3, color: number, axisIndex: number): void {
    const neg = axisLocal.clone().negate(); /* points toward the handle */
    const g = new THREE.Group();
    g.quaternion.setFromUnitVectors(GB_Y, neg);
    const stemMat = new THREE.LineDashedMaterial({
      color,
      dashSize: 0.06,
      gapSize: 0.05,
      transparent: true,
      depthTest: false,
      toneMapped: false,
    });
    const stem = new THREE.Line(
      new THREE.BufferGeometry().setFromPoints([
        new THREE.Vector3(0, STEM_START, 0),
        new THREE.Vector3(0, STEM_END, 0),
      ]),
      stemMat,
    );
    stem.computeLineDistances();
    const sqMat = new THREE.LineBasicMaterial({
      color,
      transparent: true,
      depthTest: false,
      toneMapped: false,
    });
    const sq = new THREE.LineLoop(
      new THREE.BufferGeometry().setFromPoints([
        new THREE.Vector3(-SCALE_SQ_HALF, SCALE_SQ_AT, -SCALE_SQ_HALF),
        new THREE.Vector3(SCALE_SQ_HALF, SCALE_SQ_AT, -SCALE_SQ_HALF),
        new THREE.Vector3(SCALE_SQ_HALF, SCALE_SQ_AT, SCALE_SQ_HALF),
        new THREE.Vector3(-SCALE_SQ_HALF, SCALE_SQ_AT, SCALE_SQ_HALF),
      ]),
      sqMat,
    );
    stem.renderOrder = 1000;
    sq.renderOrder = 1000;
    const fillMat = matBasic(color, 0.3);
    const fill = new THREE.Mesh(new THREE.PlaneGeometry(SCALE_SQ_HALF * 2, SCALE_SQ_HALF * 2), fillMat);
    fill.rotation.x = -Math.PI / 2;
    fill.position.y = SCALE_SQ_AT - 0.003;
    fill.renderOrder = 998;
    g.add(stem, sq, fill);
    const proxy = new THREE.Mesh(new THREE.BoxGeometry(SCALE_SQ_HALF * 3, 0.12, SCALE_SQ_HALF * 3), matProxy());
    proxy.position.y = SCALE_SQ_AT;
    const info: RhinoGumballHandleInfo = { kind: "scale", axisLocal: neg.clone(), axisIndex };
    proxy.userData.rhinoHandle = info;
    g.add(proxy);
    this.hitTargets.push(proxy);
    this.root.add(g);
    this.scaleGroups[axisIndex]=g;
    this.registerHandleVisuals(`scale:${axisIndex}`, [stemMat, sqMat, fillMat]);
  }

  private buildPlaneHandle(
    normal: THREE.Vector3,
    u: THREE.Vector3,
    v: THREE.Vector3,
    color: number,
    keyIndex: number,
  ): void {
    const c = u.clone().multiplyScalar(PLANE_AT).addScaledVector(v, PLANE_AT);
    const hl = PLANE_HALF;
    const corner = (su: number, sv: number): THREE.Vector3 =>
      c.clone().addScaledVector(u, su * hl).addScaledVector(v, sv * hl);
    const lineMat = new THREE.LineBasicMaterial({
      color,
      transparent: true,
      opacity: 0.9,
      depthTest: false,
      toneMapped: false,
    });
    /* Outline + 2x2 grid cross lines. */
    const lines = new THREE.LineSegments(
      new THREE.BufferGeometry().setFromPoints([
        corner(-1, -1), corner(1, -1),
        corner(1, -1), corner(1, 1),
        corner(1, 1), corner(-1, 1),
        corner(-1, 1), corner(-1, -1),
        corner(-1, 0), corner(1, 0),
        corner(0, -1), corner(0, 1),
      ]),
      lineMat,
    );
    lines.renderOrder = 999;
    const fillMat = matBasic(color, 0.12);
    const fill = new THREE.Mesh(new THREE.PlaneGeometry(hl * 2, hl * 2), fillMat);
    fill.position.copy(c).addScaledVector(normal, -0.004);
    fill.quaternion.setFromUnitVectors(GB_Z, normal);
    fill.renderOrder = 997;
    const proxy = new THREE.Mesh(new THREE.PlaneGeometry(hl * 2.2, hl * 2.2), matProxy());
    proxy.position.copy(c);
    proxy.quaternion.copy(fill.quaternion);
    const info: RhinoGumballHandleInfo = {
      kind: "plane",
      axisLocal: normal.clone(),
      axisIndex: keyIndex,
      planeU: u.clone(),
      planeV: v.clone(),
    };
    proxy.userData.rhinoHandle = info;
    this.hitTargets.push(proxy);
    this.planarHandles.push({ mesh: fill, lines, proxy, axis: normal });
    this.root.add(lines, fill, proxy);
    this.registerHandleVisuals(`plane:${keyIndex}`, [lineMat, fillMat]);
  }

  private buildCenterDot(): void {
    const ringMat = matBasic(COLOR_CENTER, 0.98);
    const ring = new THREE.Mesh(new THREE.RingGeometry(CENTER_RING_IN, CENTER_RING_OUT, 40), ringMat);
    ring.position.z = 0.003;
    ring.renderOrder = 1001;
    const backMat = matBasic(0x1e293b, 0.9);
    const back = new THREE.Mesh(new THREE.RingGeometry(CENTER_RING_OUT - 0.007, CENTER_RING_OUT + 0.02, 40), backMat);
    back.position.z = -0.002;
    back.renderOrder = 1000;
    const dotMat = matBasic(0x1e293b, 1);
    const dot = new THREE.Mesh(new THREE.CircleGeometry(CENTER_DOT_R, 24), dotMat);
    dot.position.z = -0.001;
    dot.renderOrder = 1000;
    this.centerBillboard.add(back, ring, dot);
    this.root.add(this.centerBillboard);
    const proxy = new THREE.Mesh(new THREE.SphereGeometry(0.16, 10, 8), matProxy());
    const info: RhinoGumballHandleInfo = { kind: "center", axisLocal: GB_Z.clone(), axisIndex: -1 };
    proxy.userData.rhinoHandle = info;
    this.hitTargets.push(proxy);
    this.root.add(proxy);
    this.registerHandleVisuals("center:-1", [ringMat, backMat, dotMat]);
  }

  private buildExtrudeBall(axis: THREE.Vector3, axisIndex: number): void {
    const billboard = new THREE.Group();
    billboard.name = `GumballExtrude${"XYZ"[axisIndex]}`;
    billboard.position.copy(axis).multiplyScalar(EXTRUDE_AT);
    const ringMat = matBasic(COLOR_EXTRUDE, 1);
    const ring = new THREE.Mesh(
      new THREE.TorusGeometry(EXTRUDE_RING_R, EXTRUDE_RING_TUBE, 8, 32),
      ringMat,
    );
    const dotMat = matBasic(COLOR_EXTRUDE, 1);
    const dot = new THREE.Mesh(new THREE.CircleGeometry(EXTRUDE_DOT_R, 24), dotMat);
    dot.position.z = 0.004; /* inner filled dot sits just above the ring plane */
    const proxy = new THREE.Mesh(new THREE.SphereGeometry(0.13, 10, 8), matProxy());
    const info: RhinoGumballHandleInfo = { kind: "extrude", axisLocal: axis.clone(), axisIndex };
    proxy.userData.rhinoHandle = info;
    proxy.layers.mask = 0;
    billboard.visible = false;
    billboard.add(ring, dot, proxy);
    this.hitTargets.push(proxy);
    this.extrudeHandles.push({billboard, proxy, axis});
    this.root.add(billboard);
    this.registerHandleVisuals(`extrude:${axisIndex}`, [ringMat, dotMat]);
  }

  /* ---- hover highlight ---- */

  private setHover(info: RhinoGumballHandleInfo | null): void {
    const key = info ? RhinoGumball.handleKey(info) : "";
    if (key === this.hoverKey) return;
    const prev = this.handleVisuals.get(this.hoverKey);
    if (prev) for (const { mat, base } of prev) mat.color.copy(base);
    this.hoverKey = key;
    const next = this.handleVisuals.get(key);
    if (next) for (const { mat, base } of next) mat.color.copy(base).lerp(HOVER_TINT, 0.55);
    if (!this.drag) this.opts.domElement.style.cursor = key ? "grab" : "";
    this.opts.onHoverChange?.(info);
  }

  /* ---- drag lifecycle ---- */

  private snapValue(value: number, step: number | null): number {
    return step && step > 1e-9 ? Math.round(value / step) * step : value;
  }

  private beginDrag(handle: RhinoGumballHandleInfo, e: PointerEvent): boolean {
    const camera = this.opts.getCamera();
    const ndc = this.opts.toNdc(e.clientX, e.clientY);
    if (!camera || !ndc) return false;
    const pivot = this.opts.pivot;
    pivot.updateMatrixWorld(true);
    const startQuat = pivot.getWorldQuaternion(new THREE.Quaternion());
    const startPos = new THREE.Vector3().setFromMatrixPosition(pivot.matrixWorld);
    const axisWorld = handle.axisLocal.clone().normalize().applyQuaternion(startQuat);
    if (this.precisionGuard.enabled) {
      const c = canonicalizeDirection([axisWorld.x, axisWorld.y, axisWorld.z], this.precisionGuard.angleDeg);
      axisWorld.set(c[0], c[1], c[2]);
    }
    const camDir = camera.getWorldDirection(new THREE.Vector3());
    this.raycaster.setFromCamera(ndc, camera);
    const drag: DragState = {
      handle,
      camera,
      axisWorld,
      plane: new THREE.Plane(),
      planeU: new THREE.Vector3(),
      planeV: new THREE.Vector3(),
      rotateU: new THREE.Vector3(),
      rotateV: new THREE.Vector3(),
      startPos,
      startQuat,
      startScale: pivot.scale.clone(),
      startParam: 0,
      startHit: new THREE.Vector3(),
      lastAngle: 0,
      angleAccum: 0,
      refLen: 0,
      distance: 0,
      startClientX: e.clientX,
      startClientY: e.clientY,
    };
    if (handle.kind === "rotate" || handle.kind === "plane") {
      drag.plane.setFromNormalAndCoplanarPoint(axisWorld, startPos);
    } else if (handle.kind === "center") {
      drag.plane.setFromNormalAndCoplanarPoint(camDir, startPos);
    } else {
      /* move / scale / extrude: camera-facing plane containing the axis. */
      const n = this._v1.copy(camDir).addScaledVector(axisWorld, -camDir.dot(axisWorld));
      if (n.lengthSq() < 1e-6) {
        n.crossVectors(axisWorld, Math.abs(axisWorld.z) < 0.9 ? GB_Z : GB_X).normalize();
      } else {
        n.normalize();
      }
      drag.plane.setFromNormalAndCoplanarPoint(n, startPos);
    }
    const hit = this.raycaster.ray.intersectPlane(drag.plane, new THREE.Vector3());
    if (!hit) return false;
    if (handle.kind === "rotate") {
      const helper = Math.abs(axisWorld.x) < 0.9 ? GB_X : GB_Y;
      drag.rotateU.crossVectors(axisWorld, helper).normalize();
      drag.rotateV.crossVectors(axisWorld, drag.rotateU).normalize();
      const rel = this._v2.copy(hit).sub(startPos);
      drag.lastAngle = Math.atan2(rel.dot(drag.rotateV), rel.dot(drag.rotateU));
      drag.angleAccum = 0;
    } else if (handle.kind === "plane") {
      drag.planeU.copy(handle.planeU ?? GB_X).applyQuaternion(startQuat).normalize();
      drag.planeV.copy(handle.planeV ?? GB_Y).applyQuaternion(startQuat).normalize();
      if (this.precisionGuard.enabled) {
        const cu = canonicalizeDirection([drag.planeU.x, drag.planeU.y, drag.planeU.z], this.precisionGuard.angleDeg);
        const cv = canonicalizeDirection([drag.planeV.x, drag.planeV.y, drag.planeV.z], this.precisionGuard.angleDeg);
        drag.planeU.set(cu[0], cu[1], cu[2]);
        drag.planeV.set(cv[0], cv[1], cv[2]);
      }
      drag.startHit.copy(hit);
    } else if (handle.kind === "center") {
      drag.startHit.copy(hit);
    } else {
      drag.startParam = this._v2.copy(hit).sub(startPos).dot(axisWorld);
      if (handle.kind === "scale") {
        drag.refLen = Math.max(this.root.scale.x, 1e-6) * SCALE_SQ_AT;
      }
    }
    if(!this.owner.begin("dragging",e.pointerId))return false;
    if (handle.kind === "cut") {
      drag.cut = this.cut?.begin();
      if (!drag.cut) { this.owner.cancel("gumball"); return false; }
    }
    if (handle.surfaceExtrude && !this.opts.onBeginSurfaceExtrude?.(axisWorld)) {
      this.owner.cancel("gumball");
      return false;
    }
    this.drag = drag;
    this.opts.domElement.style.cursor = "grabbing";
    return true;
  }

  /** Let viewport capture route a handle before its underlying model is picked. */
  captureHandle(e:PointerEvent) {
    this.onPointerDown(e);
    return this.dragging;
  }

  private onPointerDown = (e: PointerEvent): void => {
    // Reserve Ctrl/Cmd+Shift for viewport component picking, even over a handle.
    if (e.button !== 0 || (e.shiftKey && (e.ctrlKey || e.metaKey))) return;
    const handle = this.pick(e.clientX, e.clientY);
    if (!handle) return;
    if (handle.kind === "cut" || handle.surfaceExtrude) {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (modifiedSingleSidedHandle(e)) return;
    }
    if (!this.beginDrag(handle, e)) return;
    e.preventDefault();
    /* Registered before OrbitControls → we win the target-phase order:
       a grabbed handle must never start an orbit or an object pick. */
    e.stopImmediatePropagation();
    window.addEventListener("pointermove", this.onDragPointerMove);
    window.addEventListener("pointerup", this.onDragPointerUp);
    window.addEventListener("pointercancel", this.onDragPointerUp);
    if (handle.kind === "rotate" || handle.kind === "scale") {
      window.addEventListener("keydown", this.onDragKeyChange);
      window.addEventListener("keyup", this.onDragKeyChange);
    }
    if (handle.kind === "cut") this.opts.onCutChange?.({distance:0,ready:false});
    else this.opts.onDragStart?.(handle, e.altKey || e.ctrlKey, e.altKey);
  };

  private onHoverPointerMove = (e: PointerEvent): void => {
    if (this.drag || !this.enabled || !this.root.visible || e.buttons !== 0) {
      if (this.hoverKey) this.setHover(null);
      return;
    }
    this.setHover(this.pick(e.clientX, e.clientY));
  };

  private onDragPointerMove = (e: PointerEvent): void => {
    const drag = this.drag;
    if (!drag || !this.owner.owns("gumball",e.pointerId)) return;
    if (((drag.cut || drag.handle.surfaceExtrude) && modifiedSingleSidedHandle(e)) || ((drag.cut || drag.handle.surfaceExtrude || this.opts.exactSubGripActive?.()) && !this.enabled)) {
      this.cancelDrag();
      if (drag.handle.surfaceExtrude || this.opts.exactSubGripActive?.()) this.opts.onCancel?.();
      return;
    }
    const ndc = this.opts.toNdc(e.clientX, e.clientY);
    if (!ndc) {
      if(this.exactExtrude&&drag.handle.kind==="extrude"){drag.distance=0;this.opts.onExtrudePreview?.(0,drag.axisWorld,true);return;}
      if (drag.cut || drag.handle.surfaceExtrude || this.opts.exactSubGripActive?.()) this.cancelDrag();
      if (drag.handle.surfaceExtrude || this.opts.exactSubGripActive?.()) this.opts.onCancel?.();
      return;
    }
    this.raycaster.setFromCamera(ndc, drag.camera);
    const hit = this.raycaster.ray.intersectPlane(drag.plane, this._v3);
    if (!hit) {
      if(this.exactExtrude&&drag.handle.kind==="extrude"){drag.distance=0;this.opts.onExtrudePreview?.(0,drag.axisWorld,true);return;}
      if (drag.cut || drag.handle.surfaceExtrude || this.opts.exactSubGripActive?.()) this.cancelDrag();
      if (drag.handle.surfaceExtrude || this.opts.exactSubGripActive?.()) this.opts.onCancel?.();
      return;
    }
    if (drag.cut) {
      const distance = this._v1.copy(hit).sub(drag.startPos).dot(drag.axisWorld)-drag.startParam;
      drag.distance = distance;
      this.opts.onCutChange?.({distance,ready:drag.cut.sample(distance)});
      return;
    }
    const kind = drag.handle.kind;
    if (kind === "move") {
      const s = this._v1.copy(hit).sub(drag.startPos).dot(drag.axisWorld);
      const delta = cleanCoord(this.snapValue(s - drag.startParam, this.translateSnap));
      this.opts.pivot.position.copy(drag.startPos).addScaledVector(drag.axisWorld, delta);
      this.opts.onPreview?.(drag.handle);
    } else if (kind === "plane") {
      const rel = this._v1.copy(hit).sub(drag.startHit);
      const du = cleanCoord(this.snapValue(rel.dot(drag.planeU), this.translateSnap));
      const dv = cleanCoord(this.snapValue(rel.dot(drag.planeV), this.translateSnap));
      this.opts.pivot.position
        .copy(drag.startPos)
        .addScaledVector(drag.planeU, du)
        .addScaledVector(drag.planeV, dv);
      this.opts.onPreview?.(drag.handle);
    } else if (kind === "center") {
      const rel = this._v1.copy(hit).sub(drag.startHit);
      this._v2.set(
        this.snapValue(rel.x, this.translateSnap),
        this.snapValue(rel.y, this.translateSnap),
        this.snapValue(rel.z, this.translateSnap),
      );
      this.opts.pivot.position.copy(drag.startPos).add(this._v2);
      this.opts.onPreview?.(drag.handle);
    } else if (kind === "rotate") {
      const rel = this._v1.copy(hit).sub(drag.startPos);
      const angle = Math.atan2(rel.dot(drag.rotateV), rel.dot(drag.rotateU));
      let d = angle - drag.lastAngle;
      drag.lastAngle = angle;
      if (d > Math.PI) d -= 2 * Math.PI;
      else if (d < -Math.PI) d += 2 * Math.PI;
      drag.angleAccum += d;
      this.applyRotateDrag(e.shiftKey);
    } else if (kind === "scale") {
      const s = this._v1.copy(hit).sub(drag.startPos).dot(drag.axisWorld);
      const rawFactor = THREE.MathUtils.clamp(
        (drag.refLen + (s - drag.startParam)) / drag.refLen,
        0.01,
        100,
      );
      const guardedFactor = this.precisionGuard.enabled ? snapGuardScaleFactor(rawFactor) : rawFactor;
      drag.lastScaleFactor = guardedFactor;
      this.applyScaleDrag(e.shiftKey);
    } else if (kind === "extrude") {
      const s = this._v1.copy(hit).sub(drag.startPos).dot(drag.axisWorld);
      const dist = cleanCoord(this.snapValue(s - drag.startParam, this.translateSnap));
      drag.distance = dist;
      this.opts.onExtrudePreview?.(dist, drag.axisWorld, true);
    }
  };

  private applyScaleDrag(shiftKey: boolean): void {
    const drag = this.drag;
    if (!drag || drag.handle.kind !== "scale" || drag.lastScaleFactor === undefined) return;
    const factor = this.opts.mapPointerScale?.(drag.lastScaleFactor, drag.handle.axisIndex, shiftKey) ?? drag.lastScaleFactor;
    if (shiftKey) {
      /* Shift-drag scales uniformly in 3D. */
      this.opts.pivot.scale.copy(drag.startScale).multiplyScalar(factor);
    } else {
      const i = drag.handle.axisIndex;
      this.opts.pivot.scale.copy(drag.startScale);
      this.opts.pivot.scale.setComponent(i, drag.startScale.getComponent(i) * factor);
    }
    this.opts.onPreview?.(drag.handle);
  }

  private applyRotateDrag(shiftKey: boolean): void {
    const drag = this.drag;
    if (!drag || drag.handle.kind !== "rotate") return;
    const effectiveSnap =
      this.rotateSnap !== null
        ? (shiftKey ? null : this.rotateSnap)
        : (shiftKey ? this.shiftRotateSnap : null);
    const snapped =
      effectiveSnap !== null
        ? this.snapValue(drag.angleAccum, effectiveSnap)
        : this.precisionGuard.enabled && !(shiftKey && this.rotateSnap !== null)
          ? snapGuardRotationAngle(drag.angleAccum, this.precisionGuard.angleDeg)
          : (!shiftKey && getGumballSettings().angleSnap
            ? snapGumballAngle(drag.angleAccum)
            : drag.angleAccum);
    this._q1.setFromAxisAngle(drag.axisWorld, this.opts.mapPointerRotation?.(drag.angleAccum, snapped) ?? snapped);
    this.opts.pivot.quaternion.copy(this._q1).multiply(drag.startQuat);
    this.opts.onPreview?.(drag.handle);
  }

  private onDragKeyChange = (e: KeyboardEvent): void => {
    if (e.key === "Shift") {
      if (this.drag?.handle.kind === "rotate") this.applyRotateDrag(e.shiftKey);
      else if (this.drag?.handle.kind === "scale") this.applyScaleDrag(e.shiftKey);
    }
  };

  private onDragPointerUp = (e: PointerEvent): void => {
    const drag = this.drag;
    if (!drag) return;
    // Re-solve at the actual release coordinate; a last-good move is not authority.
    if ((drag.cut || drag.handle.surfaceExtrude || this.opts.exactSubGripActive?.() || this.exactExtrude&&drag.handle.kind==="extrude") && e.type === "pointerup") this.onDragPointerMove(e);
    else if (drag.handle.kind === "rotate" && e.type === "pointerup") this.applyRotateDrag(e.shiftKey);
    else if (drag.handle.kind === "scale" && e.type === "pointerup") this.applyScaleDrag(e.shiftKey);
    if (!this.owner.end("gumball",e.pointerId)) return;
    if (e.type === "pointercancel") {
      this.cancelDrag();
      this.opts.onCancel?.();
      return;
    }
    const isClick =
      e.type === "pointerup" &&
      isGumballClickMovement(e.clientX - drag.startClientX, e.clientY - drag.startClientY);
    this.endDrag(isClick, e.clientX, e.clientY);
  };

  cancelDrag(): void {
    this.owner.cancel("gumball");
    this.endDrag(false, 0, 0, true);
  }

  private endDrag(isClick = false, clientX = 0, clientY = 0, cancel = false): void {
    const drag = this.drag;
    if (!drag) return;
    this.drag = null;
    window.removeEventListener("pointermove", this.onDragPointerMove);
    window.removeEventListener("pointerup", this.onDragPointerUp);
    window.removeEventListener("pointercancel", this.onDragPointerUp);
    window.removeEventListener("keydown", this.onDragKeyChange);
    window.removeEventListener("keyup", this.onDragKeyChange);
    this.opts.domElement.style.cursor = "";
    this.hoverKey = "";
    this.setHover(null);
    if (drag.cut) {
      this.opts.onCutChange?.(null);
      if (cancel || isClick || this.opts.isCopy()) drag.cut.cancel();
      else drag.cut.release(drag.distance);
      return;
    }
    if (cancel) {
      this.opts.pivot.position.copy(drag.startPos);
      this.opts.pivot.quaternion.copy(drag.startQuat);
      this.opts.pivot.scale.copy(drag.startScale);
      return;
    }
    /* Click-without-drag on a numeric-capable handle: restore the pivot
       exactly, skip the drag commit, and let the host open the inline
       numeric input against the preserved drag-start snapshot. */
    if (
      isClick &&
      (drag.handle.kind === "move" ||
        drag.handle.kind === "rotate" ||
        drag.handle.kind === "scale" ||
        drag.handle.kind === "extrude" ||
        drag.handle.kind === "center")
    ) {
      this.opts.pivot.position.copy(drag.startPos);
      this.opts.pivot.quaternion.copy(drag.startQuat);
      this.opts.pivot.scale.copy(drag.startScale);
      if (drag.handle.kind === "extrude") {
        this.opts.onExtrudePreview?.(0, drag.axisWorld, false);
      }
      this.opts.onClick?.(drag.handle, drag.axisWorld.clone(), clientX, clientY);
      return;
    }
    const copy = this.opts.isCopy();
    if (drag.handle.kind === "extrude") {
      this.opts.onExtrudePreview?.(drag.distance, drag.axisWorld, false);
    }
    this.opts.onCommit?.({
      handle: drag.handle,
      axisWorld: drag.axisWorld.clone(),
      distance: drag.distance,
      copy,
    });
  }

  dispose(): void {
    this.cancelDrag();
    window.removeEventListener("pointermove", this.onDragPointerMove);
    window.removeEventListener("pointerup", this.onDragPointerUp);
    window.removeEventListener("pointercancel", this.onDragPointerUp);
    window.removeEventListener("keydown", this.onDragKeyChange);
    window.removeEventListener("keyup", this.onDragKeyChange);
    this.opts.domElement.removeEventListener("pointerdown", this.onPointerDown);
    this.opts.domElement.removeEventListener("pointermove", this.onHoverPointerMove);
    this.opts.scene.remove(this.root);
    this.root.traverse((obj) => {
      const anyObj = obj as THREE.Mesh & { material?: THREE.Material | THREE.Material[] };
      if (anyObj.geometry) anyObj.geometry.dispose();
      const mat = anyObj.material;
      if (Array.isArray(mat)) mat.forEach((m) => m.dispose());
      else if (mat) mat.dispose();
    });
    this.hitTargets.length = 0;
    this.handleVisuals.clear();
    this.drag = null;
  }
}
