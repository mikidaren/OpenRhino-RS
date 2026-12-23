import * as THREE from "three";
import type { TriMeshData, SubObjectSelection } from "../types/blueprint";
import type { PushPullEdit } from "../app/rhino/pushPullEdit";
import { buildPushPullPreviewGroup } from "./subObject";
import { disposeObject, parseColorSafe } from "./constants";
import { projectToContainer } from "./osnap";
import { buildGumballExtrudeGhost, clearExtrudeGhost } from "./viewportGumballController";
import type { GumballPickRecordLike } from "./gumball";
import type { GumballGestureHost } from "./gumballGesturePorts";
import { exactCurveWorldPointsV2, exactGumballSingleCurveIdV2 } from "../app/exactGumballExtrudeV2";

type PreviewPorts = Pick<GumballGestureHost,
  | "pivotRef" | "subObjectDragRef" | "subObjectRef" | "meshesDataRef"
  | "curvesDataRef" | "recordsRef" | "selectedRef" | "lockedRef"
  | "selectedCurveRef" | "optionsRef" | "interactionProfileRef" | "surfaceExtrudeLease"
  | "canvasWrapRef" | "panesRef" | "activePaneRef" | "paneRectForPreset"
  | "previewGroupRef" | "pushPullPreviewRef" | "subObjectGroupRef" | "faceMask"
  | "previewFrame" | "setPushPullUi" | "exactUi" | "lockedCurveRef" | "exactBinding"
>;
/** Owns only transient Three objects, visibility masks, and the one pending preview frame. */
export function createGumballGesturePreview(host: PreviewPorts, cancelHandleDrag: () => boolean) {
  const {
    pivotRef, subObjectDragRef, subObjectRef, meshesDataRef, curvesDataRef, recordsRef,
    selectedRef, lockedRef, selectedCurveRef, optionsRef, interactionProfileRef,
    surfaceExtrudeLease, canvasWrapRef, panesRef, activePaneRef, paneRectForPreset,
    previewGroupRef, pushPullPreviewRef, subObjectGroupRef, faceMask, previewFrame, setPushPullUi
  } = host;
  function applySubObjectPushPullPreview() {
    const pivot = pivotRef.current;
    const dragState = subObjectDragRef.current;
    const { edit, copy } = dragState;
    const sub = copy?.face ?? edit?.face;
    if (!pivot || !sub) return;
    pivot.updateMatrixWorld(true);
    const normal = new THREE.Vector3(...sub.normal);
    if (normal.lengthSq() < 1e-14) normal.set(0, 0, 1);
    normal.normalize();
    /* Extrude-dot drags report an explicit distance (the pivot stays put);
       arrow drags keep deriving it from the pivot displacement. */
    const distance = dragState.explicit
      ? dragState.distance
      : pivot.position.clone().sub(dragState.startCentroid).dot(normal);
    dragState.distance = distance;
    if (copy) {
      const zh = optionsRef.current.appearance.language === "zh-CN";
      const label = copy.lease?.isCurrent()
        ? (zh ? "复制面 · 仅距离预览" : "Copy face · distance only")
        : (zh ? "此面不能复制" : "Face copy unavailable");
      const offset = pivot.position.clone().sub(dragState.startCentroid);
      const length = offset.length();
      showFaceDistanceGuide(sub, length, length > 0 ? offset.normalize() : normal, label);
      return;
    }
    if (!edit || previewFrame.current !== null) return;
    previewFrame.current = requestAnimationFrame(() => {
      previewFrame.current = null;
      showFaceCandidate(edit, dragState.distance, normal);
    });
  }

  function paintFaceShell(record: GumballPickRecordLike, mesh: TriMeshData, group: THREE.Group) {
    const candidate = buildPushPullPreviewGroup(mesh, parseColorSafe(optionsRef.current.appearance.subObjectColor, 0xffae00));
    group.add(candidate);
    const objects = [record.object, record.displayEdge, subObjectGroupRef.current]
      .flatMap(object => object ? [{object, visible: object.visible}] : []);
    faceMask.current = {
      hide() {
        for (const entry of objects) {
          entry.visible = entry.object.visible;
          entry.object.visible = false;
        }
      },
      restore() { for (const entry of objects) entry.object.visible = entry.visible; },
    };
    faceMask.current.hide();
    return candidate.getObjectByName("PushPullCandidate");
  }

  function showFaceCandidate(edit: PushPullEdit, distance: number, normal: THREE.Vector3) {
    clearPushPullPreview();
    const sub = edit.face;
    const group = pushPullPreviewRef.current;
    const record = recordsRef.current.find(r => r.id === sub.meshId);
    if (!group || !record || edit.source !== meshesDataRef.current.get(sub.meshId) ||
        sub !== subObjectRef.current || lockedRef.current.includes(sub.meshId)) return;
    const result = edit.preview(distance);
    if (result.kind === "shell") paintFaceShell(record, result.mesh, group);
    const zh = optionsRef.current.appearance.language === "zh-CN";
    const label = result.kind === "shell" ? "PushPull" : result.kind === "unverified"
      ? (zh ? "未验证 · 仅距离" : "Unverified · distance only")
      : (zh ? "不能推拉" : "Invalid distance");
    showFaceDistanceGuide(sub, distance, normal, label);
  }

  /** A guide can state distance without rendering unverified model geometry. */
  function showFaceDistanceGuide(sub: SubObjectSelection, distance: number, normal: THREE.Vector3, label: string) {
    const pane = panesRef.current.get(activePaneRef.current);
    const wrapEl = canvasWrapRef.current;
    if (pane && wrapEl) {
      const rect = paneRectForPreset(activePaneRef.current, wrapEl.clientWidth || 1, wrapEl.clientHeight || 1);
      const anchor = new THREE.Vector3(...sub.centroid).addScaledVector(normal, distance);
      const screen = projectToContainer(anchor, pane.camera, rect);
      if (screen) setPushPullUi({ distance, label, x: screen.x, y: screen.y });
      else setPushPullUi({ distance, label, x: 24, y: 24 });
    } else {
      setPushPullUi({ distance, label, x: 24, y: 24 });
    }
  }

  function clearPushPullPreview() {
    if (previewFrame.current !== null) cancelAnimationFrame(previewFrame.current);
    previewFrame.current = null;
    faceMask.current?.restore();
    faceMask.current = null;
    const group = pushPullPreviewRef.current;
    if (group) {
      while (group.children.length > 0) {
        const child = group.children[0];
        group.remove(child);
        disposeObject(child);
      }
    }
    setPushPullUi(null);
  }

  /* ---------------------------------------------------------------- */
  /* Rhino Gumball extrude-dot drag: live ghost + commit               */
  /* ---------------------------------------------------------------- */
  const clearGumballExtrudeGhost=()=>clearExtrudeGhost(previewGroupRef.current);

  function previewGumballExtrude(distance: number, axisWorld: THREE.Vector3, active: boolean) {
    if (active && surfaceExtrudeLease.current && !surfaceExtrudeLease.current.isCurrent()) {
      cancelHandleDrag();
      return;
    }
    /* Sub-object face: reuse the validated shell and distance readout. */
    if (subObjectDragRef.current.active) {
      if (!active) return;
      subObjectDragRef.current.distance = distance;
      applySubObjectPushPullPreview();
      return;
    }
    clearGumballExtrudeGhost();
    if (!active) {
      setPushPullUi(null);
      return;
    }
    const pane=panesRef.current.get(activePaneRef.current), wrap=canvasWrapRef.current;
    const projection=pane&&wrap?{camera:pane.camera,rect:paneRectForPreset(activePaneRef.current,wrap.clientWidth||1,wrap.clientHeight||1)}:undefined;
    let exactCurvePoints:readonly [number,number,number][]|undefined;
    if(host.selectedCurveRef.current.length===0){
      const cid=exactGumballSingleCurveIdV2(host.exactUi.current.exactGumballSelectionV2?.selection,id=>!host.lockedCurveRef.current.includes(id)&&!host.exactUi.current.hiddenCurveIds.includes(id));
      const cache=cid?host.exactBinding.current?.view.curveCaches?.find(c=>c.entityId===cid):undefined;
      if(cache&&cache.positions.length>1)exactCurvePoints=exactCurveWorldPointsV2(cache);
    }
    const ui=buildGumballExtrudeGhost({
      group:previewGroupRef.current,pivot:pivotRef.current,curveIds:selectedCurveRef.current,
      curves:curvesDataRef.current,profile:interactionProfileRef.current,exactCurvePoints,meshIds:selectedRef.current,
      meshes:meshesDataRef.current,projection,
    },distance,axisWorld);
    if(ui)setPushPullUi(ui);
  }

  return { applySubObjectPushPullPreview, paintFaceShell, clearPushPullPreview, clearGumballExtrudeGhost, previewGumballExtrude };
}
