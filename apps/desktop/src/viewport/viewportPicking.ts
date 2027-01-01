/*
 * Viewport picking helpers (Wave S1-F). Extracted from
 * `components/Viewport3D.tsx` as clean typed functions that take an
 * explicit `ViewportPickHost` context (panes, records, filters, locks,
 * overlays) instead of closing over component refs. Behaviour is a 1:1
 * port of the former component-local functions.
 */
import * as THREE from "three";
import type {
  CameraPreset,
  SubDSelectionMode,
  SubObjectSelection,
  TriMeshData,
  ViewportLayout,
} from "../types/blueprint";
import type { SubDCage } from "../core/geometry/subd";
import { subdPickEdge, subdPickTopology } from "../core/geometry/subdPickTopology";
import { controlEdgeFraction } from "../rhino/knifeStripSession";
import { extractCoplanarFaceRegion } from "../rhino/arch";
import { extractCoplanarFaceRegionFallback } from "./subObject";
import type { PaneState } from "./cameraController";
import type { PaneRect } from "./osnap";
import type { CurveRecord, MeshRecord } from "./materials";
import { curvePickTargets, meshPickTargets } from "./objectPickTargets";
import { frontContextHit, type FrontHit } from "./frontContextHit";
import { marqueeEdgeTest, type MarqueeState, type PhysicalEdgePick } from "./marqueeSelect";
import { physicalSubObjectEdges } from "./physicalSubObjectEdges";
import { sketchPullFrontHit } from "./sketchPullFrontHit";
import { pickViewKey } from "./navigationPick";
import { orthoCurvePickRadius } from "./curvePickRadius";
import type { ControlPointHandle } from "./controlPoints";
import type { SelectionFilterState } from "../components/SelectionFilterBar";
import { createRectangleRegionPickReceipts } from "./rectangleRegionPickReceipt";
import {
  ndcForClient,
  paneAtClient,
  paneRectForPreset,
  type ContainerRect, type ViewportSurface,
} from "./cameraFitting";
import type { Pt } from "../core/geometry/math";

export type RectangleRegionReceipts = ReturnType<typeof createRectangleRegionPickReceipts<THREE.Mesh>>;

/** Live SubD pick state formerly read through `nativeSubDRef`. */
export interface SubDPickState {
  mode: SubDSelectionMode;
  postSelect?: SubDSelectionMode;
  cages?: ReadonlyMap<string, SubDCage>;
}

/**
 * Everything the picking helpers need from the viewport, passed
 * explicitly. Accessors are used where the component's values change
 * between frames (container rect, layout, active preset, ...).
 */
export interface ViewportPickHost {
  /** Canvas wrapper client rect; null when unmounted. */
  containerRect: () => ContainerRect | null;
  surface?: (rect:ContainerRect|null)=>ViewportSurface|null|undefined;
  layout: () => ViewportLayout;
  activePreset: () => CameraPreset;
  panes: ReadonlyMap<CameraPreset, PaneState>;
  records: readonly MeshRecord[];
  curveRecords: readonly CurveRecord[];
  /** Objects eligible for curve picking (former `pickCurvesRef`). */
  pickCurves: readonly THREE.Object3D[];
  lightsGroup?: THREE.Object3D | null;
  draftingGroup?: THREE.Object3D | null;
  gripHandles: readonly ControlPointHandle[];
  meshesData: ReadonlyMap<string, TriMeshData>;
  subD: SubDPickState;
  lockedIds: readonly string[];
  lockedCurveIds: readonly string[];
  selectionFilter: SelectionFilterState | null | undefined;
  /** Mirrors `Viewport3D.passesSelectionFilter`. */
  passesSelectionFilter: (kind: string, filter: SelectionFilterState | null | undefined) => boolean;
  passesMeshSelectionFilter: (id: string) => boolean;
  /** True while a clipping plane hides the pick area. */
  clippingEnabled: () => boolean;
  /** True when a gumball handle sits under the cursor. */
  gumballHit: (x: number, y: number) => boolean;
  pencilReferenceClipped: () => boolean;
  rectangleReceipts: RectangleRegionReceipts;
  sketchPullRectangleRegion: () => boolean;
  turntable: () => boolean;
}

function paneRect(host: ViewportPickHost, preset: CameraPreset): PaneRect {
  const rect = host.containerRect();
  return paneRectForPreset(host.layout(),preset,rect?.width??1,rect?.height??1,host.surface?.(rect));
}

function pickNdc(host:ViewportPickHost,x:number,y:number,preset:CameraPreset) {
  const rect=host.containerRect();
  return ndcForClient(x,y,rect,host.layout(),preset,host.surface?.(rect));
}
function pickPane(host:ViewportPickHost,x:number,y:number) {
  const rect=host.containerRect();
  return paneAtClient(x,y,rect,host.layout(),host.activePreset(),host.surface?.(rect));
}

/** Picking ray for `preset`, with the pane-appropriate line threshold. */
export function modelRayAt(
  host: ViewportPickHost,
  clientX: number,
  clientY: number,
  preset: CameraPreset,
): THREE.Raycaster | null {
  const pane = host.panes.get(preset);
  if (!pane) return null;
  const ndc = pickNdc(host,clientX,clientY,preset);
  if (!ndc) return null;
  pane.camera.updateMatrixWorld();
  pane.camera.updateProjectionMatrix();
  const ray = new THREE.Raycaster();
  const camDist = pane.camera.position.distanceTo(pane.target);
  // Parallel views zoom by frustum size, not distance to the target.
  // Keep depth sorting intact where multiple curves really overlap.
  if (pane.camera instanceof THREE.OrthographicCamera) {
    ray.params.Line.threshold = orthoCurvePickRadius(pane.camera, paneRect(host, preset).height);
  } else {
    ray.params.Line.threshold = Math.max(0.3, camDist * 0.018);
  }
  ray.setFromCamera(ndc, pane.camera);
  return ray;
}

/** Context-menu target: what the front-most model surface under the cursor is. */
export function contextHitAt(
  host: ViewportPickHost,
  x: number,
  y: number,
  preset: CameraPreset,
  exactObject = false,
  readOnly?: ReadonlySet<string>,
): FrontHit {
  if (pickPane(host,x,y) !== preset ||
      host.clippingEnabled() || host.gumballHit(x, y)) return { kind: "blocked" };
  const ray = modelRayAt(host, x, y, preset);
  if (!ray) return { kind: "blocked" };
  const aux = pickLightOrAnnotationAt(host, x, y, preset);
  if (aux.lightId || aux.annotationId) return { kind: "blocked" };
  // Visible locked or filtered objects must occlude, not disappear from, this pick.
  const empty = new Set<string>();
  const meshes = meshPickTargets(host.records, empty, true, true, host.passesMeshSelectionFilter);
  const curves = curvePickTargets(host.pickCurves, empty, true, ray);
  return frontContextHit(
    ray.intersectObjects(meshes, false),
    ray.intersectObjects(curves, false),
    (type, id) => readOnly ? readOnly.has(id) && (type === "mesh"
      ? host.passesMeshSelectionFilter(id) : host.passesSelectionFilter("curve", host.selectionFilter))
      : type === "mesh" ? !host.lockedIds.includes(id) && host.passesMeshSelectionFilter(id)
      : !host.lockedCurveIds.includes(id) && host.passesSelectionFilter("curve", host.selectionFilter),
    exactObject,
  );
}

/** Nearest mesh and curve under the cursor (selection click resolution). */
export function pickMeshAndCurveAt(
  host: ViewportPickHost,
  clientX: number,
  clientY: number,
  preset: CameraPreset,
): { meshId: string | null; curveId: string | null; meshDistance: number; curveDistance: number; curvePoint?: THREE.Vector3 } {
  const none = { meshId: null, curveId: null, meshDistance: Infinity, curveDistance: Infinity };
  const ray = modelRayAt(host, clientX, clientY, preset);
  if (!ray) return none;
  const locked = new Set(host.lockedIds);
  const lockedCurves = new Set(host.lockedCurveIds);
  let meshId: string | null = null;
  let meshDistance = Infinity;
  const filter = host.selectionFilter;
  const objects = meshPickTargets(
    host.records, locked,
    host.passesSelectionFilter("surface", filter) || host.passesSelectionFilter("mesh", filter),
    host.passesSelectionFilter("subd", filter), host.passesMeshSelectionFilter,
  );
  if (objects.length > 0) {
    const hits = ray.intersectObjects(objects, false);
    for (const hit of hits) {
      const id = hit.object.userData.meshId as string | undefined;
      if (id && !locked.has(id) && host.passesMeshSelectionFilter(id)) {
        meshId = id;
        meshDistance = hit.distance;
        break;
      }
    }
  }

  let curveId: string | null = null;
  let curveDistance = Infinity;
  let curvePoint: THREE.Vector3 | undefined;
  const curves = curvePickTargets(
    host.pickCurves, lockedCurves, host.passesSelectionFilter("curve", filter), ray,
  );
  if (curves.length > 0) {
    const hits = ray.intersectObjects(curves, false)
      .filter((hit) => {
        const id = hit.object.userData.curveId as string | undefined;
        return !!id && !lockedCurves.has(id);
      });
    hits.sort((a, b) => {
      const depthEps = Math.max(1e-4, Math.min(a.distance, b.distance) * 1e-5);
      if (Math.abs(a.distance - b.distance) <= depthEps) {
        return ray.ray.distanceSqToPoint(a.point) - ray.ray.distanceSqToPoint(b.point);
      }
      return a.distance - b.distance;
    });
    const best = hits[0];
    if (best) {
      curveId = best.object.userData.curveId as string;
      curveDistance = best.distance;
      curvePoint = best.point;
    }
  }
  return { meshId, curveId, meshDistance, curveDistance, curvePoint };
}

/* Fingerprint of everything about the pick ray except the pixel itself
   (pane camera pose + viewport size); compared at pointerup to validate
   reuse of the pointerdown pick. */
export function pickCameraKey(host: ViewportPickHost, preset: CameraPreset): string {
  const pane = host.panes.get(preset);
  const rect = host.containerRect();
  if (!pane || !rect) return "";
  const area = paneRectForPreset(host.layout(),preset,rect.width,rect.height,host.surface?.(rect));
  return pickViewKey(pane.camera, { ...area, left: rect.left + area.left, top: rect.top + area.top });
}

/** Screen-space light outlines and source handles. A wireframe lamp must never
 * intercept the empty interior of its cone/panel as an invisible solid surface.
 * Existing CAD object/curve and annotation raycasts remain untouched. */
function lightOutlineHits(root:THREE.Object3D,camera:THREE.Camera,ndc:THREE.Vector2,area:PaneRect,ray:THREE.Raycaster):THREE.Intersection[]{
  const hits:THREE.Intersection[]=[];
  const project=(p:THREE.Vector3)=>{
    const q=p.clone().project(camera);
    return new THREE.Vector3((q.x-ndc.x)*area.width/2,(q.y-ndc.y)*area.height/2,q.z);
  };
  root.traverseVisible(obj=>{
    if(!obj.userData.lightId||obj.userData.lightPickable===false)return;
    if(obj.userData.isHitHelper){
      const point=obj.getWorldPosition(new THREE.Vector3()),p=project(point);
      if(p.z>=-1&&p.z<=1&&Math.hypot(p.x,p.y)<=9)hits.push({object:obj,point,distance:ray.ray.origin.distanceTo(point)});
      return;
    }
    if(!(obj instanceof THREE.Line))return;
    const positions=obj.geometry.getAttribute("position"),index=obj.geometry.index;
    if(!positions)return;
    const count=index?.count??positions.count,step=obj instanceof THREE.LineSegments?2:1;
    let best:THREE.Intersection|undefined,bestPixels=6;
    for(let i=0;i+1<count;i+=step){
      const a=new THREE.Vector3().fromBufferAttribute(positions,index?index.getX(i):i).applyMatrix4(obj.matrixWorld);
      const b=new THREE.Vector3().fromBufferAttribute(positions,index?index.getX(i+1):i+1).applyMatrix4(obj.matrixWorld);
      const p=project(a),q=project(b);
      if((p.z<-1&&q.z<-1)||(p.z>1&&q.z>1))continue;
      const dx=q.x-p.x,dy=q.y-p.y,length=dx*dx+dy*dy;
      const t=length>0?THREE.MathUtils.clamp(-(p.x*dx+p.y*dy)/length,0,1):0;
      const pixels=Math.hypot(p.x+t*dx,p.y+t*dy);
      if(pixels<=bestPixels){
        const point=a.lerp(b,t);bestPixels=pixels;best={object:obj,point,distance:ray.ray.origin.distanceTo(point)};
      }
    }
    if(best)hits.push(best);
  });
  return hits;
}
/** Light / annotation gizmo under the cursor (recursive raycast). */
export function pickLightOrAnnotationAt(
  host: ViewportPickHost,
  clientX: number,
  clientY: number,
  preset: CameraPreset,
): { lightId: string | null; annotationId: string | null; dotOverlay?: true } {
  const none = { lightId: null, annotationId: null };
  const pane = host.panes.get(preset);
  if (!pane) return none;
  const ndc = pickNdc(host,clientX,clientY,preset);
  if (!ndc) return none;
  pane.camera.updateMatrixWorld();
  const ray = new THREE.Raycaster();
  ray.setFromCamera(ndc, pane.camera);
  const targets: THREE.Object3D[] = [];
  if (host.lightsGroup) targets.push(host.lightsGroup);
  if (host.draftingGroup) targets.push(host.draftingGroup);
  if (targets.length === 0) return none;
  // Selecting an annotation replaces its render group; a second click can
  // arrive before WebGL has populated the new group's world matrices.
  for (const target of targets) target.updateWorldMatrix(true, true);
  const hits = ray.intersectObjects(targets,true).filter(hit=>!(hit.object.userData.lightId&&(hit.object instanceof THREE.Line||hit.object.userData.isHitHelper)));
  if(host.lightsGroup)hits.push(...lightOutlineHits(host.lightsGroup,pane.camera,ndc,paneRect(host,preset),ray));
  hits.sort((a,b)=>a.distance-b.distance);
  const dot = hits.find(hit => hit.object.userData.dotOverlay && hit.object.visible && !hit.object.userData.isHitHelper);
  if (dot) return {lightId: null, annotationId: dot.object.userData.annotationId as string, dotOverlay: true};
  for (const hit of hits) {
    let obj: THREE.Object3D | null = hit.object;
    while (obj) {
      const lightId = obj.userData.lightId as string | undefined;
      if (lightId && obj.userData.lightPickable !== false) return { lightId, annotationId: null };
      if (lightId) break;
      const annotationId = obj.userData.annotationId as string | undefined;
      if (annotationId) return { lightId: null, annotationId };
      obj = obj.parent;
    }
  }
  return none;
}

/** PointsOn grip under the cursor (checked before regular object picking). */
export function pickGripAt(
  host: ViewportPickHost,
  clientX: number,
  clientY: number,
  preset: CameraPreset,
): ControlPointHandle | null {
  if (host.gripHandles.length === 0) return null;
  const pane = host.panes.get(preset);
  if (!pane) return null;
  const ndc = pickNdc(host,clientX,clientY,preset);
  if (!ndc) return null;
  const ray = new THREE.Raycaster();
  ray.setFromCamera(ndc, pane.camera);
  const hits = ray.intersectObjects(host.gripHandles.map((h) => h.mesh), false);
  if (hits.length === 0) return null;
  const hitMesh = hits[0]!.object as THREE.Mesh;
  return host.gripHandles.find((h) => h.mesh === hitMesh) ?? null;
}

/** SubD vertex/edge/face resolution for a cage hit. */
export function pickSubDControl(
  host: ViewportPickHost,
  cage: SubDCage,
  mesh: TriMeshData,
  hit: THREE.Intersection,
  pane: PaneState,
  ndc: THREE.Vector2,
  preset: CameraPreset,
): SubObjectSelection | null {
  const topo = subdPickTopology(cage);
  const hitTri = hit.faceIndex;
  if (hitTri === undefined || hitTri === null || topo.triangleFaces.length !== mesh.indices.length / 3) return null;
  const face = topo.triangleFaces[hitTri];
  if (face === undefined) return null;
  const authored = cage.faces[face] ?? [];
  const view = paneRect(host, preset);
  const projected = (pt: Pt) => {
    const s = new THREE.Vector3(...pt).applyMatrix4(hit.object.matrixWorld).project(pane.camera);
    return new THREE.Vector2((s.x - ndc.x) * view.width / 2, (s.y - ndc.y) * view.height / 2);
  };
  const mode = host.subD.postSelect ?? host.subD.mode;
  const fallbackPoint = mesh.positions[mesh.indices[3 * hitTri]!] ?? [0, 0, 0];
  const normal = hit.face?.normal.toArray() as [number, number, number] | undefined;
  const common = {
    meshId: mesh.id, area: 0, normal: normal ?? [0, 0, 1] as [number, number, number],
    centroid: fallbackPoint, triangleIndices: [], vertexIndices: [],
  };
  if (mode === "auto" || mode === "vertex") {
    let index: number | undefined, dist = 9;
    for (const vi of authored) {
      const p = topo.points[vi];
      if (!p) continue;
      const d = projected(p).length();
      if (d < dist) { index = vi; dist = d; }
    }
    if (index !== undefined) {
      const p = topo.points[index]!;
      return { ...common, kind: "vertex", centroid: p, controlPath: [p], controlComponent: { kind: "vertex", index } };
    }
    if (mode === "vertex") return null;
  }
  if (mode === "auto" || mode === "edge") {
    let picked: { edge: readonly [number, number]; path: Pt[] } | undefined;
    let dist = 8, screenT = 0;
    for (let i = 0; i < authored.length; i++) {
      const a = authored[i]!, b = authored[(i + 1) % authored.length]!;
      const item = subdPickEdge(topo, a, b);
      if (!item) continue;
      for (let j = 1; j < item.path.length; j++) {
        const A = projected(item.path[j - 1]!), B = projected(item.path[j]!);
        const ab = B.clone().sub(A);
        const divisor = ab.lengthSq();
        const t = divisor > 0 ? Math.max(0, Math.min(1, -A.dot(ab) / divisor)) : 0;
        const d = A.addScaledVector(ab, t).length();
        if (d < dist) { dist = d; picked = item; screenT = t; }
      }
    }
    let controlEdgeParameter: number | undefined;
    if (picked && !cage.smooth && picked.path.length === 2) {
      const clipW = (p: Pt) => new THREE.Vector4(...p, 1)
        .applyMatrix4(hit.object.matrixWorld).applyMatrix4(pane.camera.matrixWorldInverse)
        .applyMatrix4(pane.camera.projectionMatrix).w;
      controlEdgeParameter = controlEdgeFraction(screenT, clipW(picked.path[0]!), clipW(picked.path[1]!));
    }
    if (picked) {
      return {
        ...common, kind: "edge", controlEdgeParameter,
        centroid: picked.path[Math.floor(picked.path.length / 2)]!, controlPath: picked.path,
        controlComponent: { kind: "edge", vertices: [...picked.edge] },
      };
    }
    if (mode === "edge") return null;
  }
  const tris = topo.faceTriangles[face] ?? [];
  return { ...common, kind: "face", triangleIndices: tris, controlComponent: { kind: "face", index: face } };
}

/** Direct pilot picks never borrow geometry by mesh ID or see through a
 * locked nearer face. Clipping is a hard stop; frustum depth and equal
 * depth of distinct residents are checked before choosing a triangle. */
export function frontRectangleRegionAt(host: ViewportPickHost, clientX: number, clientY: number) {
  if (!host.sketchPullRectangleRegion() || host.layout() !== "single" || host.activePreset() !== "perspective" ||
      pickPane(host,clientX,clientY) !== "perspective" ||
      host.turntable() || host.pencilReferenceClipped() ||
      !host.passesSelectionFilter("subObject", host.selectionFilter)) return;
  const pane = host.panes.get("perspective");
  const ndc = pickNdc(host,clientX,clientY,"perspective");
  if (!pane || !ndc || Math.abs(ndc.x) > 1 || Math.abs(ndc.y) > 1) return;
  const camera = pane.camera, ray = new THREE.Raycaster(), point = new THREE.Vector3();
  camera.updateMatrixWorld(); ray.setFromCamera(ndc, camera);
  const hits = ray.intersectObjects(host.records.filter(r => r.object.visible).map(r => r.object), false).filter(hit => {
    const depth = point.copy(hit.point).project(camera).z;
    return Number.isFinite(depth) && Math.abs(depth) <= 1 + 64 * Number.EPSILON;
  });
  const hit = hits[0];
  if (!hit) return;
  const eps = Math.min(1e-3, Math.max(1e-6, Math.abs(hit.distance) * 1e-8));
  if (!(hit.object instanceof THREE.Mesh) || hits.some(other => other.object !== hit.object && other.distance - hit.distance <= eps))
    return { kind: "denied" } as const;
  return host.rectangleReceipts.front([{ object: hit.object, faceIndex: hit.faceIndex }],
    id => host.meshesData.get(id), id => host.lockedIds.includes(id));
}

/** True when a curve covers the projected rim point within the 2 px aperture. */
export function curveCoversRectangleRim(
  host: ViewportPickHost,
  point: Pt,
  camera: THREE.PerspectiveCamera,
  width: number,
  height: number,
): boolean {
  if (!host.curveRecords.length) return false;
  const world = new THREE.Vector3(...point), ndc = world.clone().project(camera);
  const ray = new THREE.Raycaster();
  ray.setFromCamera(new THREE.Vector2(ndc.x, ndc.y), camera);
  const depth = world.clone().sub(ray.ray.origin).dot(ray.ray.direction);
  const eps = Math.min(1e-3, Math.max(1e-6, Math.abs(depth) * 1e-8));
  ray.far = depth + eps;
  ray.params.Line.threshold = 4 * depth / (camera.projectionMatrix.elements[5]! * height);
  return ray.intersectObjects(host.curveRecords.map(r => r.object).filter(o => o.visible), false).some(hit => {
    const p = hit.point.clone().project(camera);
    return Math.abs(p.z) <= 1 + 64 * Number.EPSILON &&
      Math.hypot((p.x - ndc.x) * width * .5, (p.y - ndc.y) * height * .5) <= 2;
  });
}

/* Ctrl+Shift+Click: true SubD control identity or ordinary solid face. */
export function pickSubObjectAt(
  host: ViewportPickHost,
  clientX: number,
  clientY: number,
  preset: CameraPreset,
  strict = false,
): SubObjectSelection | null {
  if (!host.subD.postSelect && !host.passesSelectionFilter("subObject", host.selectionFilter)) return null;
  const pane = host.panes.get(preset);
  if (!pane) return null;
  const ndc = pickNdc(host,clientX,clientY,preset);
  if (!ndc) return null;
  const locked = new Set(host.lockedIds);
  // A tool must never reach through the locked foreground to edit a face behind it.
  const objects = host.records.filter((r) => strict ? r.object.visible : !locked.has(r.id)).map((r) => r.object);
  if (objects.length === 0) return null;
  const ray = new THREE.Raycaster();
  if (strict) pane.camera.updateMatrixWorld();
  ray.setFromCamera(ndc, pane.camera);
  const hits = ray.intersectObjects(objects, false);
  // SketchUp P must not guess which coincident object the user meant.
  const front = strict ? sketchPullFrontHit(hits, pane.camera) : undefined;
  if (strict && !front) return null;
  for (const hit of front ? [front] : hits) {
    const meshId = hit.object.userData.meshId as string | undefined;
    if (!meshId || locked.has(meshId)) continue;
    const mesh = host.meshesData.get(meshId);
    if (!mesh) continue;
    const cage = host.subD.cages?.get(meshId);
    if (cage) return strict ? null : pickSubDControl(host, cage, mesh, hit, pane, ndc, preset);
    if (host.subD.postSelect || host.subD.mode === "edge" ||
        host.subD.mode === "vertex") return null;
    if (typeof hit.faceIndex !== "number") continue;
    const faceIndex = hit.faceIndex;
    let sub: SubObjectSelection | null = null;
    try {
      sub = extractCoplanarFaceRegion(mesh, faceIndex ?? 0);
    } catch {
      sub = null;
    }
    if (!sub && !strict) sub = extractCoplanarFaceRegionFallback(mesh, faceIndex ?? 0);
    if (sub) return sub;
  }
  return null;
}

/** Marquee edge picks: certified ordinary edges and SubD control edges. */
export function pickComponentEdges(
  host: ViewportPickHost,
  m: MarqueeState,
  preset: CameraPreset,
): { physical: PhysicalEdgePick[]; subd: SubObjectSelection[] } {
  const picked: { physical: PhysicalEdgePick[]; subd: SubObjectSelection[] } = { physical: [], subd: [] };
  const pane = host.panes.get(preset);
  if (!pane || host.pencilReferenceClipped() ||
      !host.passesSelectionFilter("subObject", host.selectionFilter)) return picked;
  pane.camera.updateMatrixWorld();
  const hit = marqueeEdgeTest(m, pane.camera, paneRect(host, preset));
  const locked = new Set(host.lockedIds), seen = new Set<string>();
  for (const { id, object } of host.records) {
    if (seen.has(id) || !object.visible || locked.has(id)) continue;
    seen.add(id);
    const source = host.meshesData.get(id);
    if (!source) continue;
    const cage = host.subD.cages?.get(id);
    if (cage) {
      if (!host.passesSelectionFilter("subd", host.selectionFilter)) continue;
      for (const { edge, path } of subdPickTopology(cage).edges.values()) {
        if (hit(path)) picked.subd.push({
          meshId: id, kind: "edge", area: 0, normal: [0, 0, 1], centroid: path[Math.floor(path.length / 2)]!,
          triangleIndices: [], vertexIndices: [], controlPath: path,
          controlComponent: { kind: "edge", vertices: [...edge] },
        });
      }
    } else if (host.passesMeshSelectionFilter(id)) {
      for (const edge of physicalSubObjectEdges(source)) {
        if (hit([edge.a, edge.b])) picked.physical.push({ source, ...edge });
      }
    }
  }
  return picked;
}

/** The one certified physical edge under a 10 px aperture, if unobstructed. */
export function singlePhysicalEdge(
  host: ViewportPickHost,
  x: number,
  y: number,
  preset: CameraPreset,
): PhysicalEdgePick | undefined {
  const pane = host.panes.get(preset);
  const bounds = host.containerRect();
  if (!pane || !bounds || pickPane(host,x,y) !== preset) return;
  const px = x - bounds.left, py = y - bounds.top;
  const picks = pickComponentEdges(host, { startX: px + 5, curX: px - 5, startY: py - 5, curY: py + 5 }, preset);
  if (picks.physical.length !== 1 || picks.subd.length) return;
  const candidate = picks.physical[0]!;
  // A bounded hit is read-only; never select it through a closer surface.
  const ndc = pickNdc(host,x,y,preset);
  if (!ndc) return;
  const camera = pane.camera;
  const a = new THREE.Vector3(...candidate.a).project(camera);
  const b = new THREE.Vector3(...candidate.b).project(camera);
  const delta = new THREE.Vector2(b.x - a.x, b.y - a.y);
  const frame = paneRect(host, preset);
  const scaled = new THREE.Vector2(delta.x * frame.width, delta.y * frame.height);
  const offset = new THREE.Vector2((ndc.x - a.x) * frame.width, (ndc.y - a.y) * frame.height);
  const t = scaled.lengthSq() ? THREE.MathUtils.clamp(offset.dot(scaled) / scaled.lengthSq(), 0, 1) : 0;
  const screen = new THREE.Vector2(a.x + t * delta.x, a.y + t * delta.y);
  const world = new THREE.Vector3(screen.x, screen.y, a.z + t * (b.z - a.z)).unproject(camera);
  const ray = new THREE.Raycaster();
  ray.setFromCamera(screen, camera);
  const depth = world.sub(ray.ray.origin).dot(ray.ray.direction);
  if (!Number.isFinite(depth) || depth <= 0) return;
  ray.far = depth - Math.max(1e-5, depth * 1e-7);
  if (ray.intersectObjects(host.records.filter(r => r.object.visible).map(r => r.object), false).length) return;
  return candidate;
}
