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

/** Anything exposing the wrapper's client size (HTMLElement satisfies it). */
export interface ContainerElement {
  clientWidth: number;
  clientHeight: number;
}

export function containerSize(el: ContainerElement | null | undefined): { w: number; h: number } {
  return { w: el?.clientWidth || 1, h: el?.clientHeight || 1 };
}

export function paneRectForPreset(
  layout: ViewportLayout,
  preset: CameraPreset,
  w: number,
  h: number,
): PaneRect {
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
): CameraPreset | null {
  if (!rect) return null;
  if (rect.width === 0 || rect.height === 0) return null;
  const x = clientX - rect.left;
  const y = clientY - rect.top;
  if (x < 0 || y < 0 || x >= rect.width || y >= rect.height) return null;
  if (layout !== "4view") return activePreset;
  const col = x < rect.width / 2 ? 0 : 1;
  const row = y < rect.height / 2 ? 0 : 1;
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
): THREE.Vector2 | null {
  if (!rect) return null;
  if (rect.width === 0 || rect.height === 0) return null;
  const pane = paneRectForPreset(layout, preset, rect.width, rect.height);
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
  if (includeReferences && cadBounds) box.union(cadBounds);
  if (exactBounds && !exactBounds.isEmpty() &&
      [exactBounds.min.x, exactBounds.min.y, exactBounds.min.z, exactBounds.max.x, exactBounds.max.y, exactBounds.max.z].every(Number.isFinite)) {
    box.union(exactBounds);
  }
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
    rec.object.updateWorldMatrix(true, false);
    const b = rec.box.clone().applyMatrix4(rec.object.matrixWorld);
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
