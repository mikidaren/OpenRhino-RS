import * as THREE from "three";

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
/*        along the +Z / normal arrow shaft, shown when canExtrude    */
/*  * Drag math mutates the shared pivot Object3D; the host applies   */
/*    live previews + commits through the existing gumball.ts path.    */
/*  * Pointer handling: pointerdown hit-tests the handles (registered */
/*    before OrbitControls so a grabbed handle never starts an orbit  */
/*    or a pick), window pointermove drives the live drag, pointerup   */
/*    commits. Ctrl-drag copy is preserved (read live at commit).     */
/* ================================================================== */

export type RhinoGumballHandleKind = "move" | "rotate" | "scale" | "plane" | "center" | "extrude";

export interface RhinoGumballHandleInfo {
  kind: RhinoGumballHandleKind;
  /** Unit drag axis in gumball-local space. Signful: scale handles point along -axis, extrude along +Z. */
  axisLocal: THREE.Vector3;
  /** 0 = X, 1 = Y, 2 = Z for axis handles / plane normals; -1 for center. */
  axisIndex: number;
  /** Plane handles: the two in-plane local basis axes. */
  planeU?: THREE.Vector3;
  planeV?: THREE.Vector3;
}

export interface RhinoGumballDragResult {
  handle: RhinoGumballHandleInfo;
  /** World-space drag axis (extrude = pivot +Z / surface normal). */
  axisWorld: THREE.Vector3;
  /** Signed extrude distance (extrude handles only, 0 otherwise). */
  distance: number;
  /** Ctrl-copy state at commit time. */
  copy: boolean;
}

export interface RhinoGumballOptions {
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
  onDragStart?: (handle: RhinoGumballHandleInfo, ctrlDown: boolean) => void;
  onPreview?: (handle: RhinoGumballHandleInfo) => void;
  onCommit?: (result: RhinoGumballDragResult) => void;
  /** Live extrusion ghost preview (active=false fires once on drag end, before onCommit). */
  onExtrudePreview?: (distance: number, axisWorld: THREE.Vector3, active: boolean) => void;
  onHoverChange?: (handle: RhinoGumballHandleInfo | null) => void;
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
const SHAFT_R = 0.013;
const CONE_R = 0.055;
const CONE_LEN = 0.18;
const ARC_R = 0.66;
const ARC_TUBE = 0.013;
const STEM_START = 0.34;
const STEM_END = 0.8;
const SCALE_SQ_AT = 0.92;
const SCALE_SQ_HALF = 0.085;
const PLANE_AT = 0.38;
const PLANE_HALF = 0.105;
const CENTER_RING_IN = 0.105;
const CENTER_RING_OUT = 0.175;
const CENTER_DOT_R = 0.06;
const EXTRUDE_AT = 0.55;
const EXTRUDE_RING_R = 0.075;
const EXTRUDE_RING_TUBE = 0.018;
const EXTRUDE_DOT_R = 0.042;
const HOVER_TINT = new THREE.Color(0xffffff);

interface DragState {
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
  refLen: number;
  distance: number;
  pointerId: number;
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
  private readonly hitTargets: THREE.Mesh[] = [];
  private readonly handleVisuals = new Map<string, HandleVisual[]>();
  private readonly centerBillboard = new THREE.Group();
  private readonly extrudeGroup = new THREE.Group();
  private readonly extrudeBillboard = new THREE.Group();
  private drag: DragState | null = null;
  private enabled = false;
  private canExtrude = false;
  private sizeMultiplier = 1;
  private translateSnap: number | null = null;
  private rotateSnap: number | null = null;
  private hoverKey = "";
  /* scratch objects (per-frame / per-move math, no allocation churn) */
  private readonly _v1 = new THREE.Vector3();
  private readonly _v2 = new THREE.Vector3();
  private readonly _v3 = new THREE.Vector3();
  private readonly _q1 = new THREE.Quaternion();

  constructor(options: RhinoGumballOptions) {
    this.opts = options;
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

  setCanExtrude(value: boolean): void {
    this.canExtrude = value;
    this.extrudeGroup.visible = value && this.enabled;
  }

  setEnabled(value: boolean): void {
    this.enabled = value;
    this.root.visible = value;
    this.extrudeGroup.visible = value && this.canExtrude;
    if (!value) this.setHover(null);
  }

  /* ---- per-frame update: constant screen size + pivot follow ---- */

  update(camera: THREE.PerspectiveCamera | THREE.OrthographicCamera): void {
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
    this.root.scale.setScalar(Math.max(extent, 0.05) * 0.14 * this.sizeMultiplier);
    this.root.visible = this.enabled;
    this.extrudeGroup.visible = this.canExtrude && this.enabled;
    this.root.updateMatrixWorld(true);
    /* Camera-facing ring dot + extrude ball billboards (local = root⁻¹ · cam). */
    this._q1.copy(this.root.quaternion).invert();
    this.centerBillboard.quaternion.copy(this._q1).multiply(camera.quaternion);
    this.extrudeBillboard.quaternion.copy(this._q1).multiply(camera.quaternion);
  }

  /* ---- picking ---- */

  pick(clientX: number, clientY: number): RhinoGumballHandleInfo | null {
    if (this.drag || !this.enabled || !this.root.visible) return null;
    const camera = this.opts.getCamera();
    const ndc = this.opts.toNdc(clientX, clientY);
    if (!camera || !ndc) return null;
    this.root.updateMatrixWorld(true);
    this.raycaster.setFromCamera(ndc, camera);
    const hits = this.raycaster.intersectObjects(this.hitTargets, false);
    for (const hit of hits) {
      const info = hit.object.userData.rhinoHandle as RhinoGumballHandleInfo | undefined;
      if (!info) continue;
      if (info.kind === "extrude" && !this.canExtrude) continue;
      return info;
    }
    return null;
  }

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
    this.buildRotateArc(GB_X, GB_Y, GB_Z, COLOR_X, 0);
    this.buildRotateArc(GB_Y, GB_X, GB_Z, COLOR_Y, 1);
    this.buildRotateArc(GB_Z, GB_X, GB_Y, COLOR_Z, 2);
    this.buildScaleHandle(GB_X, COLOR_X, 0);
    this.buildScaleHandle(GB_Y, COLOR_Y, 1);
    this.buildScaleHandle(GB_Z, COLOR_Z, 2);
    /* Planar move 2x2 grid squares (Rhino shows all three quadrants). */
    this.buildPlaneHandle(GB_Z, GB_X, GB_Y, COLOR_PLANE, 2);
    this.buildPlaneHandle(GB_X, GB_Y, GB_Z, COLOR_PLANE, 0);
    this.buildPlaneHandle(GB_Y, GB_Z, GB_X, COLOR_PLANE, 1);
    this.buildCenterDot();
    this.buildExtrudeBall();
    this.root.traverse((obj) => {
      obj.renderOrder = 999;
    });
  }

  private buildArrow(axisLocal: THREE.Vector3, color: number, axisIndex: number): void {
    const g = new THREE.Group();
    g.quaternion.setFromUnitVectors(GB_Y, axisLocal);
    const mat = matBasic(color);
    const shaft = new THREE.Mesh(new THREE.CylinderGeometry(SHAFT_R, SHAFT_R, SHAFT_LEN, 10), mat);
    shaft.position.y = SHAFT_START + SHAFT_LEN / 2;
    const cone = new THREE.Mesh(new THREE.ConeGeometry(CONE_R, CONE_LEN, 12), mat);
    cone.position.y = SHAFT_START + SHAFT_LEN + CONE_LEN / 2;
    g.add(shaft, cone);
    const proxy = new THREE.Mesh(new THREE.CylinderGeometry(0.085, 0.07, 0.76, 8), matProxy());
    proxy.position.y = SHAFT_START + 0.38;
    const info: RhinoGumballHandleInfo = { kind: "move", axisLocal: axisLocal.clone(), axisIndex };
    proxy.userData.rhinoHandle = info;
    g.add(proxy);
    this.hitTargets.push(proxy);
    this.root.add(g);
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
    const quat = new THREE.Quaternion().setFromRotationMatrix(
      new THREE.Matrix4().makeBasis(inPlaneA, inPlaneB, axis),
    );
    const mat = matBasic(color);
    const arc = new THREE.Mesh(new THREE.TorusGeometry(ARC_R, ARC_TUBE, 8, 40, Math.PI / 2), mat);
    arc.quaternion.copy(quat);
    const proxy = new THREE.Mesh(new THREE.TorusGeometry(ARC_R, 0.065, 6, 24, Math.PI / 2), matProxy());
    proxy.quaternion.copy(quat);
    const info: RhinoGumballHandleInfo = { kind: "rotate", axisLocal: axis.clone(), axisIndex };
    proxy.userData.rhinoHandle = info;
    this.hitTargets.push(proxy);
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
    g.add(stem, sq);
    const proxy = new THREE.Mesh(new THREE.BoxGeometry(SCALE_SQ_HALF * 3, 0.12, SCALE_SQ_HALF * 3), matProxy());
    proxy.position.y = SCALE_SQ_AT;
    const info: RhinoGumballHandleInfo = { kind: "scale", axisLocal: neg.clone(), axisIndex };
    proxy.userData.rhinoHandle = info;
    g.add(proxy);
    this.hitTargets.push(proxy);
    this.root.add(g);
    this.registerHandleVisuals(`scale:${axisIndex}`, [stemMat, sqMat]);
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
    const fillMat = matBasic(color, 0.12);
    const fill = new THREE.Mesh(new THREE.PlaneGeometry(hl * 2, hl * 2), fillMat);
    fill.position.copy(c);
    fill.quaternion.setFromUnitVectors(GB_Z, normal);
    const proxy = new THREE.Mesh(new THREE.PlaneGeometry(hl * 2.7, hl * 2.7), matProxy());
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
    this.root.add(lines, fill, proxy);
    this.registerHandleVisuals(`plane:${keyIndex}`, [lineMat, fillMat]);
  }

  private buildCenterDot(): void {
    const ringMat = matBasic(COLOR_CENTER, 0.98);
    const ring = new THREE.Mesh(new THREE.RingGeometry(CENTER_RING_IN, CENTER_RING_OUT, 40), ringMat);
    const dotMat = matBasic(COLOR_CENTER, 1);
    const dot = new THREE.Mesh(new THREE.CircleGeometry(CENTER_DOT_R, 24), dotMat);
    this.centerBillboard.add(ring, dot);
    this.root.add(this.centerBillboard);
    const proxy = new THREE.Mesh(new THREE.SphereGeometry(0.16, 10, 8), matProxy());
    const info: RhinoGumballHandleInfo = { kind: "center", axisLocal: GB_Z.clone(), axisIndex: -1 };
    proxy.userData.rhinoHandle = info;
    this.hitTargets.push(proxy);
    this.root.add(proxy);
    this.registerHandleVisuals("center:-1", [ringMat, dotMat]);
  }

  private buildExtrudeBall(): void {
    this.extrudeBillboard.position.set(0, 0, EXTRUDE_AT);
    const ringMat = matBasic(COLOR_EXTRUDE, 1);
    const ring = new THREE.Mesh(
      new THREE.TorusGeometry(EXTRUDE_RING_R, EXTRUDE_RING_TUBE, 8, 32),
      ringMat,
    );
    const dotMat = matBasic(COLOR_EXTRUDE, 1);
    const dot = new THREE.Mesh(new THREE.CircleGeometry(EXTRUDE_DOT_R, 24), dotMat);
    dot.position.z = 0.004; /* inner filled dot sits just above the ring plane */
    this.extrudeBillboard.add(ring, dot);
    this.extrudeGroup.add(this.extrudeBillboard);
    const proxy = new THREE.Mesh(new THREE.SphereGeometry(0.13, 10, 8), matProxy());
    proxy.position.set(0, 0, EXTRUDE_AT);
    const info: RhinoGumballHandleInfo = { kind: "extrude", axisLocal: GB_Z.clone(), axisIndex: 2 };
    proxy.userData.rhinoHandle = info;
    this.extrudeGroup.add(proxy);
    this.hitTargets.push(proxy);
    this.extrudeGroup.visible = false;
    this.root.add(this.extrudeGroup);
    this.registerHandleVisuals("extrude:2", [ringMat, dotMat]);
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
      pointerId: e.pointerId,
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
      drag.startHit.copy(hit);
    } else if (handle.kind === "center") {
      drag.startHit.copy(hit);
    } else {
      drag.startParam = this._v2.copy(hit).sub(startPos).dot(axisWorld);
      if (handle.kind === "scale") {
        drag.refLen = Math.max(this.root.scale.x, 1e-6) * SCALE_SQ_AT;
      }
    }
    this.drag = drag;
    this.opts.domElement.style.cursor = "grabbing";
    return true;
  }

  private onPointerDown = (e: PointerEvent): void => {
    if (e.button !== 0) return;
    const handle = this.pick(e.clientX, e.clientY);
    if (!handle) return;
    if (!this.beginDrag(handle, e)) return;
    e.preventDefault();
    /* Registered before OrbitControls → we win the target-phase order:
       a grabbed handle must never start an orbit or an object pick. */
    e.stopImmediatePropagation();
    window.addEventListener("pointermove", this.onDragPointerMove);
    window.addEventListener("pointerup", this.onDragPointerUp);
    window.addEventListener("pointercancel", this.onDragPointerUp);
    this.opts.onDragStart?.(handle, e.ctrlKey);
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
    if (!drag) return;
    const ndc = this.opts.toNdc(e.clientX, e.clientY);
    if (!ndc) return;
    this.raycaster.setFromCamera(ndc, drag.camera);
    const hit = this.raycaster.ray.intersectPlane(drag.plane, this._v3);
    if (!hit) return;
    const kind = drag.handle.kind;
    if (kind === "move") {
      const s = this._v1.copy(hit).sub(drag.startPos).dot(drag.axisWorld);
      const delta = this.snapValue(s - drag.startParam, this.translateSnap);
      this.opts.pivot.position.copy(drag.startPos).addScaledVector(drag.axisWorld, delta);
      this.opts.onPreview?.(drag.handle);
    } else if (kind === "plane") {
      const rel = this._v1.copy(hit).sub(drag.startHit);
      const du = this.snapValue(rel.dot(drag.planeU), this.translateSnap);
      const dv = this.snapValue(rel.dot(drag.planeV), this.translateSnap);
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
      const snapped = this.snapValue(drag.angleAccum, this.rotateSnap);
      this._q1.setFromAxisAngle(drag.axisWorld, snapped);
      this.opts.pivot.quaternion.copy(this._q1).multiply(drag.startQuat);
      this.opts.onPreview?.(drag.handle);
    } else if (kind === "scale") {
      const s = this._v1.copy(hit).sub(drag.startPos).dot(drag.axisWorld);
      const factor = THREE.MathUtils.clamp(
        (drag.refLen + (s - drag.startParam)) / drag.refLen,
        0.01,
        100,
      );
      if (e.shiftKey) {
        /* Shift-drag scales uniformly in 3D. */
        this.opts.pivot.scale.copy(drag.startScale).multiplyScalar(factor);
      } else {
        const i = drag.handle.axisIndex;
        this.opts.pivot.scale.copy(drag.startScale);
        this.opts.pivot.scale.setComponent(i, drag.startScale.getComponent(i) * factor);
      }
      this.opts.onPreview?.(drag.handle);
    } else if (kind === "extrude") {
      const s = this._v1.copy(hit).sub(drag.startPos).dot(drag.axisWorld);
      const dist = this.snapValue(s - drag.startParam, this.translateSnap);
      drag.distance = dist;
      this.opts.onExtrudePreview?.(dist, drag.axisWorld, true);
    }
  };

  private onDragPointerUp = (e: PointerEvent): void => {
    const drag = this.drag;
    if (!drag) return;
    if (e.pointerId !== drag.pointerId) return;
    this.endDrag();
  };

  private endDrag(): void {
    const drag = this.drag;
    if (!drag) return;
    this.drag = null;
    window.removeEventListener("pointermove", this.onDragPointerMove);
    window.removeEventListener("pointerup", this.onDragPointerUp);
    window.removeEventListener("pointercancel", this.onDragPointerUp);
    this.opts.domElement.style.cursor = "";
    this.hoverKey = "";
    this.setHover(null);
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
    window.removeEventListener("pointermove", this.onDragPointerMove);
    window.removeEventListener("pointerup", this.onDragPointerUp);
    window.removeEventListener("pointercancel", this.onDragPointerUp);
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
