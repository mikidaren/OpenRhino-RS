import { blueprintVisualBounds } from "./blueprintVisualOverlay";
/*
 * Pane geometry, selection bounds and ZoomExtents/ZoomSelected fitting
 * (Wave S1-F). Extracted from `components/Viewport3D.tsx` as pure,
 * stateless helpers: every function takes its context explicitly
 * (`layout`, `activePreset`, `panes`, `records`, ...) instead of reading
 * component refs, so the same code backs the viewport and the tests.
 */
import * as THREE from "three";
import type { CameraPreset, ViewportLayout } from "../types/blueprint";
import { FOUR_POS, FOUR_PRESETS } from "./constants";
import type { PaneRect } from "./osnap";
import { paneRectForLayout } from "./osnap";
import {quadPanePixels} from "./quadPaneSurface";
import {
  clientToPaneNdc,
  fitCameraToBounds,
  syncPaneCameraSizes,
  type PaneState,
} from "./cameraController";

/** Client-space rect of the canvas wrapper (same shape as DOMRect). */
export interface ContainerRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Actual canvas CSS content and drawing-buffer geometry, relative to the wrapper. */
export type ViewportSurface=Readonly<{width:number;height:number;rect:ContainerRect}>;
export function viewportSurface(canvas:{width:number;height:number;getBoundingClientRect():ContainerRect}|undefined,
  wrapper:ContainerRect|null):ViewportSurface|null|undefined {
  if(!canvas)return undefined; // CSS-only callers have no renderer.
  if(!wrapper||!Number.isSafeInteger(canvas.width)||!Number.isSafeInteger(canvas.height)||canvas.width<2||canvas.height<2)return null;
  const r=canvas.getBoundingClientRect();
  if(![r.left,r.top,r.width,r.height,wrapper.left,wrapper.top].every(Number.isFinite)||r.width<=0||r.height<=0)return null;
  return {width:canvas.width,height:canvas.height,rect:{left:r.left-wrapper.left,top:r.top-wrapper.top,width:r.width,height:r.height}};
}

/** Anything exposing the wrapper's client size (HTMLElement satisfies it). */
export interface ContainerElement {
  clientWidth: number;
  clientHeight: number;
}

export function containerSize(el: ContainerElement | null | undefined): { w: number; h: number } {
  return { w: Math.max(1, Number.isFinite(el?.clientWidth) ? el!.clientWidth : 1) || 1, h: Math.max(1, Number.isFinite(el?.clientHeight) ? el!.clientHeight : 1) || 1 };
}

export function paneRectForPreset(
  layout: ViewportLayout,
  preset: CameraPreset,
  w: number,
  h: number,
  surface?:ViewportSurface|null,
): PaneRect {
  if(layout==="4view"&&surface!==undefined){
    if(!surface)return {left:0,top:0,width:0,height:0};
    const {rect,width,height}=surface;
    if(!Number.isFinite(width)||width<=0||!Number.isFinite(height)||height<=0||!Number.isFinite(rect?.width)||!Number.isFinite(rect?.height))return {left:0,top:0,width:0,height:0};
    const area=quadPanePixels(width,height,preset);
    if(!area||![area.x,area.y,area.width,area.height].every(Number.isFinite))return {left:0,top:0,width:0,height:0};
    return {left:rect.left+area.x/width*rect.width,top:rect.top+(height-area.y-area.height)/height*rect.height,
      width:area.width/width*rect.width,height:area.height/height*rect.height};
  }
  return paneRectForLayout(layout, preset, w, h);
}

/**
 * Which pane is under a client point: the active preset in single view,
 * the matching quadrant preset in four-view (never a neighboring pane).
 */
export function paneAtClient(
  clientX: number,
  clientY: number,
  rect: ContainerRect | null,
  layout: ViewportLayout,
  activePreset: CameraPreset,
  surface?:ViewportSurface|null,
): CameraPreset | null {
  if (!rect) return null;
  if (!Number.isFinite(rect.width) || !Number.isFinite(rect.height) || rect.width <= 0 || rect.height <= 0) return null;
  const x = clientX - rect.left;
  const y = clientY - rect.top;
  if (x < 0 || y < 0 || x >= rect.width || y >= rect.height) return null;
  if (layout !== "4view") return activePreset;
  if(surface===null)return null;
  let splitX=rect.width/2,splitY=rect.height/2;
  if(surface){
    const r=surface.rect;
    if(x<r.left||x>=r.left+r.width||y<r.top||y>=r.top+r.height)return null;
    const a=paneRectForPreset(layout,"right",rect.width,rect.height,surface);
    splitX=a.left;splitY=a.top;
  }
  const col = x < splitX ? 0 : 1;
  const row = y < splitY ? 0 : 1;
  for (const p of FOUR_PRESETS) {
    if (FOUR_POS[p].col === col && FOUR_POS[p].row === row) return p;
  }
  return activePreset;
}

/** Client point → NDC inside the pane rect of `preset`. */
export function ndcForClient(
  clientX: number,
  clientY: number,
  rect: ContainerRect | null,
  layout: ViewportLayout,
  preset: CameraPreset,
  surface?:ViewportSurface|null,
): THREE.Vector2 | null {
  if (!rect) return null;
  if (!Number.isFinite(rect.width) || !Number.isFinite(rect.height) || rect.width <= 0 || rect.height <= 0) return null;
  const pane = paneRectForPreset(layout, preset, rect.width, rect.height,surface);
  return clientToPaneNdc(clientX, clientY, rect, pane);
}

/** Resize every pane camera to its pane rect for the current layout. */
export function syncCameraSizes(
  panes: ReadonlyMap<CameraPreset, PaneState>,
  w: number,
  h: number,
  layout: ViewportLayout,
): void {
  syncPaneCameraSizes(
    panes as Map<CameraPreset, PaneState>,
    w,
    h,
    (preset, pw, ph) => paneRectForPreset(layout, preset, pw, ph),
  );
}

/**
 * World bounds of the model group. `cadBounds` (the CAD reference owner's
 * bounds) is unioned only when `includeReferences` asks for it.
 */
export function computeModelBox(
  model: THREE.Object3D | null,
  includeReferences = false,
  cadBounds: THREE.Box3 | null = null,
  exactBounds: THREE.Box3 | null = null,
): THREE.Box3 | null {
  const box = model?.children.length ? new THREE.Box3().setFromObject(model) : new THREE.Box3();
  const finiteBox = (b: THREE.Box3 | null | undefined) =>
    !!b && !b.isEmpty() && [b.min.x,b.min.y,b.min.z,b.max.x,b.max.y,b.max.z].every(Number.isFinite);
  if (includeReferences && finiteBox(cadBounds)) box.union(cadBounds!);
  if (finiteBox(exactBounds)) box.union(exactBounds!);
  const blueprint=blueprintVisualBounds(model?.parent);
  if(finiteBox(blueprint))box.union(blueprint!);
  const coords = [box.min.x, box.min.y, box.min.z, box.max.x, box.max.y, box.max.z];
  if (!coords.every(Number.isFinite)) return null;
  return box.isEmpty() ? null : box;
}

/** Structural shape shared by `MeshRecord` and `CurveRecord`. */
export interface BoxRecordLike {
  id: string;
  object: THREE.Object3D;
  box: THREE.Box3;
}

export interface SelectionBoxSources {
  records: readonly BoxRecordLike[];
  curveRecords?: readonly BoxRecordLike[];
  selectedIds: Iterable<string>;
  selectedCurveIds?: Iterable<string>;
}

/** Union of the world-space boxes of every selected mesh and curve. */
export function computeSelectedBox(sources: SelectionBoxSources): THREE.Box3 | null {
  const selected = new Set(sources.selectedIds);
  const union = new THREE.Box3();
  let found = false;
  const include = (rec: BoxRecordLike) => {
    if (!rec?.box || !rec?.object) return;
    rec.object.updateWorldMatrix(true, false);
    const b = rec.box.clone().applyMatrix4(rec.object.matrixWorld);
    const coords = [b.min.x,b.min.y,b.min.z,b.max.x,b.max.y,b.max.z];
    if (!coords.every(Number.isFinite) || b.isEmpty()) return;
    if (!found) union.copy(b);
    else union.union(b);
    found = true;
  };
  for (const rec of sources.records) if (selected.has(rec.id)) include(rec);
  const selectedCurves = new Set(sources.selectedCurveIds ?? []);
  for (const rec of sources.curveRecords ?? []) if (selectedCurves.has(rec.id)) include(rec);
  return found && !union.isEmpty() ? union : null;
}

/** Fit one pane camera to `box` using its own pane rect aspect. */
export function fitPaneToBox(
  pane: PaneState,
  box: THREE.Box3,
  usePresetDir: boolean,
  rect: PaneRect,
  fit: "default" | "import" = "default",
): void {
  const aspect = rect.width / Math.max(1, rect.height);
  fitCameraToBounds(pane, box, usePresetDir, aspect, fit);
}

export interface PaneFitContext {
  panes: ReadonlyMap<CameraPreset, PaneState>;
  layout: ViewportLayout;
  activePreset: CameraPreset;
  containerW: number;
  containerH: number;
}

/** Fit every visible pane (four-view) or the active pane (single view). */
export function fitPanes(
  ctx: PaneFitContext,
  box: THREE.Box3 | null,
  usePresetDir: boolean,
  fit: "default" | "import" = "default",
): void {
  if (!box) return;
  const presets = ctx.layout === "4view" ? FOUR_PRESETS : [ctx.activePreset];
  for (const preset of presets) {
    const pane = ctx.panes.get(preset);
    if (pane) {
      fitPaneToBox(pane, box, usePresetDir, paneRectForPreset(ctx.layout, preset, ctx.containerW, ctx.containerH), fit);
    }
  }
}

export interface ModelFitSources {
  model: THREE.Object3D | null;
  /** Bounds of the CAD reference owner, unioned into the model box. */
  cadBounds?: THREE.Box3 | null;
  /** World bounds of the committed exact read, not of any preview. */
  exactBounds?: THREE.Box3 | null;
}

/** ZoomExtents: fit all panes to the model (references included). */
export function fitAllPanes(ctx: PaneFitContext, sources: ModelFitSources, usePresetDir: boolean): void {
  fitPanes(ctx, computeModelBox(sources.model, true, sources.cadBounds ?? null, sources.exactBounds ?? null), usePresetDir);
}

/** ZoomSelected: fit all panes to the selection, falling back to the model. */
export function fitSelectedPanes(
  ctx: PaneFitContext,
  selection: SelectionBoxSources,
  model: THREE.Object3D | null,
): void {
  fitPanes(ctx, computeSelectedBox(selection) ?? computeModelBox(model), false);
}
