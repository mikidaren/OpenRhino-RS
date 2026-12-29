import { useEffect, useLayoutEffect, useRef, useState, type MutableRefObject as Ref } from "react";
import * as THREE from "three";
import type { Viewport3DProps } from "../components/Viewport3D";
import type { CameraPreset, ViewportLayout } from "../types/blueprint";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import {nativeTomoAiReviewEvidence,sameReviewLease,type ReviewEvidence} from "./nativeTomoAiReviewEvidence";
import type {ConflictMarker} from "./nativeReviewConflictOverlay";
import { selectedExactZoomBounds } from "./selectedExactZoomBounds";
import { committedWorldFitBounds } from "./committedWorldFitBounds";
import type { KernelViewportV2Binding } from "./kernelReadDisplay";
import { settleCameraForExactPick, type PaneState } from "./cameraController";
import { createViewportCameraHistory } from "./viewportCameraActions";
import { FOUR_PRESETS } from "./constants";
import type { PaneRect } from "./osnap";
import type { GraphicsQualitySettings } from "./graphicsQuality";
import { referenceBox } from "./referencePlanes";
import type { ViewportSceneResources } from "./viewportSceneResources";
import {
  containerSize as fitContainerSize, viewportSurface, type ContainerRect,
  paneRectForPreset as fitPaneRectForPreset,
  paneAtClient as fitPaneAtClient,
  ndcForClient as fitNdcForClient,
  syncCameraSizes as fitSyncCameraSizes,
  computeModelBox as fitComputeModelBox,
  computeSelectedBox as fitComputeSelectedBox,
  fitPaneToBox as fitSinglePaneToBox,
  fitPanes as fitAllPanesToBox,
  fitAllPanes as fitModelPanes,
  fitSelectedPanes as fitSelectionPanes
} from "./cameraFitting";

type FitInputs = { assets: RetainedDxfAssets | undefined; clipped: boolean; authored: boolean;
  importBounds: Viewport3DProps["importBounds"] };
type CameraPorts = {
  layoutRef: Ref<ViewportLayout>; cameraPresetRef: Ref<CameraPreset>; activePaneRef: Ref<CameraPreset>;
  setActivePane(preset: CameraPreset): void; isControlsBusy(): boolean;
  gfxQualityRef: Ref<GraphicsQualitySettings>; exactBinding: Ref<KernelViewportV2Binding | undefined>;
  selectedRef: Ref<string[]>; selectedCurveRef: Ref<string[]>; cadRenderInputs: Ref<FitInputs>;
  exactUiRef?: Ref<Parameters<typeof selectedExactZoomBounds>[2]>;
};
export function useViewportCameraRig(resources: ViewportSceneResources, ports: CameraPorts) {
  // Only stable refs and the state dispatcher cross this boundary; native handlers
  // and render callbacks share one rig for the entire scene lifetime.
  const rig=useState(() => createViewportCameraRig(resources, ports))[0];
  useEffect(()=>nativeTomoAiReviewEvidence.registerLocate(rig.fitReviewEvidence),[rig]);
  return rig;
}

export function createViewportCameraRig(
  { sceneRef, canvasWrapRef, rendererRef, panesRef, orbitingRef, kernelDisplayRef, cadRenderOwnerRef, modelRef, recordsRef, curveRecordsRef }: ViewportSceneResources,
  { layoutRef, cameraPresetRef, activePaneRef, setActivePane, isControlsBusy, gfxQualityRef, exactBinding, selectedRef, selectedCurveRef, cadRenderInputs, exactUiRef }: CameraPorts
) {
  const history=createViewportCameraHistory();
  function recordViewChange(action:()=>void){
    const end=[...panesRef.current.values()].map(history.begin);
    action();
    end.forEach(f=>f());
  }
  let exactFit: { view: KernelViewportV2Binding["view"]; box: THREE.Box3 | null } | undefined;
  let lastCadAssets: RetainedDxfAssets | undefined;
  const pendingCadFit: { current?: { assets: RetainedDxfAssets; reason: "first-reference" | "extents" } } = {};
  const framedImportBounds: { current?: Viewport3DProps["importBounds"] } = {};
  const cadFitsDone = new WeakSet<RetainedDxfAssets>();
  let lastDpr = 0;
  /* ---------------------------------------------------------------- */
  /* Pane geometry helpers                                             */
  /* ---------------------------------------------------------------- */
  function containerSize(): { w: number; h: number } {
    return fitContainerSize(canvasWrapRef.current);
  }

  const surface=(rect:ContainerRect|null)=>
    layoutRef.current==="4view"?viewportSurface(rendererRef?.current?.domElement,rect):undefined;
  function paneRectForPreset(preset: CameraPreset, w: number, h: number): PaneRect {
    return fitPaneRectForPreset(layoutRef.current,preset,w,h,surface(canvasWrapRef.current?.getBoundingClientRect?.()??null));
  }
  function paneAtClient(clientX: number, clientY: number): CameraPreset | null {
    const rect=canvasWrapRef.current?.getBoundingClientRect()??null;
    return fitPaneAtClient(clientX,clientY,rect,layoutRef.current,cameraPresetRef.current,surface(rect));
  }

  function ndcForClient(clientX: number, clientY: number, preset: CameraPreset): THREE.Vector2 | null {
    const rect=canvasWrapRef.current?.getBoundingClientRect()??null;
    return fitNdcForClient(clientX,clientY,rect,layoutRef.current,preset,surface(rect));
  }

  function syncCameraSizes() {
    const { w, h } = containerSize();
    fitSyncCameraSizes(panesRef.current, w, h, layoutRef.current);
  }

  /* ---------------------------------------------------------------- */
  /* Controls enable / active pane routing                             */
  /* ---------------------------------------------------------------- */
  function updateControlsEnabled() {
    const busy = isControlsBusy();
    panesRef.current.forEach((pane) => {
      pane.controls.enabled = !busy && pane.preset === activePaneRef.current;
    });
  }

  /* Wave P-4H2: render scale + dynamic resolution (dip while orbiting). */
  function applyEffectivePixelRatio(renderer: THREE.WebGLRenderer) {
    const q = gfxQualityRef.current;
    const baseDpr = (window.devicePixelRatio || 1) * q.renderScale;
    const effectiveDpr = Math.min(
      2.5,
      Math.max(0.5, baseDpr * (orbitingRef.current && q.dynamicResolution ? 0.75 : 1)),
    );
    if (Math.abs(effectiveDpr - lastDpr) > 0.02) {
      renderer.setPixelRatio(effectiveDpr);
      lastDpr = effectiveDpr;
    }
  }

  function setActivePanePreset(preset: CameraPreset) {
    /* Skip the React commit entirely when the pane is already active (the
       common pointerdown/hover case); the ref mirrors the state exactly. */
    if (activePaneRef.current !== preset) {
      const outgoing = panesRef.current.get(activePaneRef.current);
      if (outgoing) settleCameraForExactPick(outgoing);
      activePaneRef.current = preset;
      setActivePane(preset);
    }
    updateControlsEnabled();
  }

  /* ---------------------------------------------------------------- */
  /* Fitting (ZoomExtents / ZoomSelected)                              */
  /* ---------------------------------------------------------------- */
  function exactCommittedFitBox(): THREE.Box3|null {
    const view=exactBinding.current?.view;
    if(!view)return null;
    if(exactFit?.view!==view){
      const box=committedWorldFitBounds([...view.caches,...(view.curveCaches??[])]);
      const pts=view.pointCaches??[];
      if(pts.length){
        const out=box?box.clone():new THREE.Box3();
        for(const {point:{x,y,z}} of pts)out.expandByPoint(new THREE.Vector3(x,y,z));
        exactFit={view,box:out.isEmpty()?null:out};
      }else exactFit={view,box};
    }
    const model=exactFit.box,blocks=kernelDisplayRef.current?.nativeBounds(view);return model&&blocks?model.clone().union(blocks):model??blocks??null;
  }
  const assetBounds=(selected=false):THREE.Box3|null=>sceneRef?.current?.userData.assetBounds?.(selected)??null;
  function documentBounds(){
    const exact=exactCommittedFitBox(),assets=assetBounds();
    return assets&&exact?assets.union(exact):assets??exact;
  }
  function computeModelBox(includeReferences=false): THREE.Box3 | null {
    const cadBounds = includeReferences ? cadRenderOwnerRef.current?.bounds() ?? null : null;
    return fitComputeModelBox(modelRef.current, includeReferences, cadBounds, documentBounds());
  }

  function fitReadyCad() {
    const current = cadRenderInputs.current;
    const pending = pendingCadFit.current;
    if (!current.assets || current.clipped || pending?.assets !== current.assets ||
        !cadRenderOwnerRef.current?.bounds()) return;
    // The same commit may also request a tighter import fit. Wait for that
    // effect instead of reframing an already positioned reference-only view.
    if (pending.reason === "first-reference" && current.importBounds &&
        current.importBounds !== framedImportBounds.current) return;
    pendingCadFit.current = undefined;
    cadFitsDone.add(current.assets);
    fitAllPanes(false);
  }

  function syncCadRenderOwner() {
    const owner = cadRenderOwnerRef.current;
    if (!owner) return;
    const {assets,clipped,authored} = cadRenderInputs.current;
    if (lastCadAssets !== assets) {
      if (!assets?.length) pendingCadFit.current = undefined;
      else if (!lastCadAssets?.length && !authored && !cadFitsDone.has(assets)) {
        pendingCadFit.current = {assets, reason:"first-reference"};
      } else if (pendingCadFit.current?.assets !== assets) pendingCadFit.current = undefined;
      lastCadAssets = assets;
    }
    owner.setShown(!clipped);
    owner.set(assets);
    fitReadyCad();
  }

  function computeSelectedBox(): THREE.Box3 | null {
    return assetBounds(true)??fitComputeSelectedBox({
      records: recordsRef.current,
      curveRecords: curveRecordsRef.current,
      selectedIds: selectedRef.current,
      selectedCurveIds: selectedCurveRef.current,
    });
  }

  function paneFitContext() {
    const { w, h } = containerSize();
    return {
      panes: panesRef.current,
      layout: layoutRef.current,
      activePreset: cameraPresetRef.current,
      containerW: w,
      containerH: h,
    };
  }

  function fitPaneToBox(pane: PaneState, box: THREE.Box3, usePresetDir: boolean, fit: "default" | "import" = "default") {
    const { w, h } = containerSize();
    fitSinglePaneToBox(pane,box,usePresetDir,fitPaneRectForPreset(layoutRef.current,pane.preset,w,h),fit);
  }

  function fitPanes(box: THREE.Box3 | null, usePresetDir: boolean, fit: "default" | "import" = "default") {
    fitAllPanesToBox(paneFitContext(), box, usePresetDir, fit);
  }

  /** Explicit panel Locate works in the existing active pane without selecting
   * any model object, changing layout or implicitly zooming on receipt arrival. */
  function fitReviewEvidence(evidence:ReviewEvidence,marker:ConflictMarker):boolean{
    if(!sameReviewLease(evidence.lease,exactBinding.current?.view)||isControlsBusy())return false;
    const pane=panesRef.current.get(activePaneRef.current),{w,h}=containerSize();
    if(!pane||w<=0||h<=0)return false;
    const box=new THREE.Box3(new THREE.Vector3(...marker.bounds[0]),new THREE.Vector3(...marker.bounds[1]));
    if(box.isEmpty())return false;
    const done=history.begin(pane);
    fitPaneToBox(pane,box,false,"import");done();
    pane.controls.dispatchEvent({type:"change"});
    return true;
  }

  function fitAllPanes(usePresetDir: boolean) {
    fitModelPanes(
      paneFitContext(),
      { model: modelRef.current, cadBounds: cadRenderOwnerRef.current?.bounds() ?? null, exactBounds: documentBounds() },
      usePresetDir,
    );
  }

  /** View shortcuts operate on live panes without issuing a model command.
   * All extents frames every standard pane without forcing layout changes. */
  function fitViewportExtents(all:boolean, selection?:{exact?:THREE.Box3}):boolean {
    const current=activePaneRef.current, {w,h}=containerSize();
    const ordinary = selection ? computeSelectedBox() : null;
    const box = selection
      ? (ordinary && selection.exact ? ordinary.union(selection.exact) : ordinary ?? selection.exact)
      : computeModelBox(true);
    if(!box||w<=0||h<=0)return false;
    const targets=all?new Set([...FOUR_PRESETS,current]):new Set([current]);
    for(const key of targets){
      const pane=panesRef.current.get(key);
      if(!pane)continue;
      const done=history.begin(pane);
      fitSinglePaneToBox(pane,box,false,fitPaneRectForPreset(layoutRef.current,key,w,h),assetBounds(!!selection)?'import':'default');
      done();
    }
    return true;
  }

  function fitViewportZoom(all:boolean, selected:boolean|undefined, ui:Parameters<typeof selectedExactZoomBounds>[2]) {
    if(!selected)return fitViewportExtents(all);
    const exact=selectedExactZoomBounds(exactBinding.current?.view,kernelDisplayRef.current,ui);
    return fitViewportExtents(all,{exact});
  }

  function fitSelectedPanes() {
    const exact = exactUiRef?.current
      ? selectedExactZoomBounds(exactBinding.current?.view, kernelDisplayRef.current, exactUiRef.current)
      : undefined;
    if (exact||assetBounds(true)) {
      fitViewportExtents(false, { exact });
      return;
    }
    fitSelectionPanes(
      paneFitContext(),
      {
        records: recordsRef.current,
        curveRecords: curveRecordsRef.current,
        selectedIds: selectedRef.current,
        selectedCurveIds: selectedCurveRef.current,
      },
      modelRef.current,
    );
  }

  return { history, recordViewChange, containerSize, paneRectForPreset, paneAtClient, ndcForClient, surface, syncCameraSizes, updateControlsEnabled,
    applyEffectivePixelRatio, setActivePanePreset, computeModelBox, computeSelectedBox, fitPaneToBox, fitPanes, fitAllPanes,
    fitSelectedPanes,fitReviewEvidence,fitViewportExtents,fitViewportZoom, fitReadyCad, syncCadRenderOwner, pendingCadFit, framedImportBounds, cadFitsDone,
    resetCadFit() { lastCadAssets = undefined; pendingCadFit.current = undefined; lastDpr = 0; } };
}

type CameraSignals = Pick<Viewport3DProps, "cameraPreset" | "viewportLayout" | "interactionProfile" | "focusReference" |
  "importBounds" | "captureCameraRef" | "restoreCameraSignal"> & {
  fitSignal: number; fitSelectedSignal: number; cadAssets?: RetainedDxfAssets; cadClipped: boolean;
  cameraPresetRef: Ref<CameraPreset>; cancelViewGesture(): void;
};
export function useViewportCameraSignals(
  { panesRef, syncSizesRef, cadRenderOwnerRef }: ViewportSceneResources,
  { setActivePanePreset, fitPaneToBox, computeModelBox, updateControlsEnabled, syncCadRenderOwner, pendingCadFit,
    fitAllPanes, fitPanes, framedImportBounds, cadFitsDone, fitSelectedPanes, recordViewChange, history }: ReturnType<typeof useViewportCameraRig>,
  { cameraPreset, viewportLayout, interactionProfile, focusReference, importBounds, captureCameraRef, restoreCameraSignal,
    fitSignal, fitSelectedSignal, cadAssets, cadClipped, cameraPresetRef, cancelViewGesture }: CameraSignals
) {
  const framedPanesRef=useRef(new WeakSet<PaneState>());
  const prevFitSignalRef = useRef(0);
  const prevFitSelectedSignalRef = useRef(0);
  /* Wave P: last applied NamedView restore seq (-1 = none applied yet). */
  const prevRestoreCameraSeqRef = useRef(-1);
  /* ================================================================== */
  /* Camera preset / layout / fit signals                              */
  /* ================================================================== */
  useLayoutEffect(() => {
    // The pressed handle is solved against the camera and pane at pointer-down.
    // A view change invalidates that gesture, not the original geometry.
    cancelViewGesture();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cameraPreset, viewportLayout]);

  useEffect(() => {
    setActivePanePreset(viewportLayout==="4view"&&!FOUR_PRESETS.includes(cameraPreset)?"perspective":cameraPreset);
    const pane = panesRef.current.get(cameraPreset);
    const framed=framedPanesRef.current;
    if (viewportLayout==="4view") {
      for(const preset of FOUR_PRESETS){const live=panesRef.current.get(preset);if(live)framed.add(live);}
    } else if (pane&&!framed.has(pane)) {
      framed.add(pane);
      const box = computeModelBox(true);
      if (box) fitPaneToBox(pane, box, true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cameraPreset, viewportLayout]);

  useLayoutEffect(() => {
    // A controls change can alter either dock before ResizeObserver delivers.
    // The first pointer must use the camera aspect of the newly laid out pane.
    syncSizesRef.current?.();
  }, [interactionProfile]);

  useEffect(() => {
    syncSizesRef.current?.();
    if (viewportLayout === "single") {
      setActivePanePreset(cameraPresetRef.current);
    } else {
      updateControlsEnabled();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [viewportLayout]);

  useEffect(() => {
    if (!focusReference) return;
    const pane = panesRef.current.get(focusReference.image.plane);
    if (pane) fitPaneToBox(pane, referenceBox(focusReference.image), true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focusReference]);

  useLayoutEffect(() => {
    syncCadRenderOwner();
    // Uses committed asset identity and clipping, never transient scene arrays.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cadAssets, cadClipped]);

  useEffect(() => {
    if (fitSignal > 0 && fitSignal !== prevFitSignalRef.current) {
      prevFitSignalRef.current = fitSignal;
      if (cadAssets?.length && !cadClipped && cadRenderOwnerRef.current?.state() === "loading") {
        pendingCadFit.current = {assets:cadAssets, reason:"extents"};
        return;
      }
      recordViewChange(()=>fitAllPanes(false));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitSignal]);

  useEffect(() => {
    if (!importBounds) return;
    const { min, max } = importBounds;
    fitPanes(new THREE.Box3(new THREE.Vector3(...min), new THREE.Vector3(...max)), false, "import");
    framedImportBounds.current = importBounds;
    const pending = pendingCadFit.current;
    if (cadAssets && pending?.assets === cadAssets && pending.reason === "first-reference") {
      pendingCadFit.current = undefined;
      cadFitsDone.add(cadAssets);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [importBounds]);

  useEffect(() => {
    if (fitSelectedSignal > 0 && fitSelectedSignal !== prevFitSelectedSignalRef.current) {
      prevFitSelectedSignalRef.current = fitSelectedSignal;
      recordViewChange(fitSelectedPanes);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fitSelectedSignal]);

  /* Wave P: NamedView camera bookmark capture — wire `captureCameraRef`
     to read the live Perspective pane camera on demand. */
  useEffect(() => {
    if (!captureCameraRef) return;
    const captureCamera = (): { position: [number, number, number]; target: [number, number, number] } | null => {
      const pane = panesRef.current.get("perspective");
      if (!pane) return null;
      const p = pane.camera.position;
      const t = pane.target;
      if (![p.x, p.y, p.z, t.x, t.y, t.z].every(Number.isFinite)) return null;
      return {
        position: [p.x, p.y, p.z],
        target: [t.x, t.y, t.z],
      };
    };
    captureCameraRef.current = captureCamera;
    return () => {
      if (captureCameraRef.current === captureCamera) captureCameraRef.current = null;
    };
  }, [captureCameraRef]);

  /* Wave P: NamedView restore — on a new seq, jump the Perspective pane
     camera + orbit target to the bookmark and re-sync OrbitControls
     (same pattern as `fitCameraToBounds`) so the next drag orbits from
     the restored pose instead of snapping back to the pre-restore pose. */
  useEffect(() => {
    const signal = restoreCameraSignal;
    if (!signal) return;
    if (signal.seq === prevRestoreCameraSeqRef.current) return;
    prevRestoreCameraSeqRef.current = signal.seq;
    const pane = panesRef.current.get("perspective");
    if (!pane) return;
    const [px, py, pz] = signal.position;
    const [tx, ty, tz] = signal.target;
    if (![px, py, pz, tx, ty, tz].every(Number.isFinite)) return;
    const end=history.begin(pane);
    const target = new THREE.Vector3(tx, ty, tz);
    pane.target.copy(target);
    pane.controls.target.copy(target);
    pane.camera.position.set(px, py, pz);
    pane.camera.lookAt(target);
    pane.controls.update();
    end();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [restoreCameraSignal?.seq]);
}
