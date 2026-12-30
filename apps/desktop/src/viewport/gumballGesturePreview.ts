import * as THREE from "three";
import type { TriMeshData, SubObjectSelection } from "../types/blueprint";
import type { PushPullEdit } from "../app/rhino/pushPullEdit";
import { buildPushPullPreviewGroup } from "./subObject";
import { disposeObject, parseColorSafe } from "./constants";
import { projectToContainer } from "./osnap";
import { buildGumballExtrudeGhost, clearExtrudeGhost } from "./viewportGumballController";
import type { GumballPickRecordLike } from "./gumball";
import type { GumballGestureHost } from "./gumballGesturePorts";
import type { KernelDisplayPickV2 } from "../app/kernelReadProjectionV2";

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
    if (!Array.isArray(sub.normal) || sub.normal.some((value) => !Number.isFinite(value))) return;
    pivot.updateMatrixWorld(true);
    const normal = new THREE.Vector3(...sub.normal);
    if (!Number.isFinite(normal.lengthSq()) || normal.lengthSq() < 1e-14) normal.set(0, 0, 1);
    normal.normalize();
    if (!Number.isFinite(dragState.distance)) dragState.distance = 0;
    /* Extrude-dot drags report an explicit distance (the pivot stays put);
       arrow drags keep deriving it from the pivot displacement. */
    const distance = dragState.explicit
      ? dragState.distance
      : pivot.position.clone().sub(dragState.startCentroid).dot(normal);
    dragState.distance = distance;
    if (copy) {
      const zh = optionsRef.current?.appearance?.language === "zh-CN";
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
    const candidate = buildPushPullPreviewGroup(mesh, parseColorSafe(optionsRef.current?.appearance.subObjectColor, 0xffae00));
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
    const zh = optionsRef.current?.appearance?.language === "zh-CN";
    const label = result.kind === "shell" ? "PushPull" : result.kind === "unverified"
      ? (zh ? "未验证 · 仅距离" : "Unverified · distance only")
      : (zh ? "不能推拉" : "Invalid distance");
    showFaceDistanceGuide(sub, distance, normal, label);
  }

  /** A guide can state distance without rendering unverified model geometry. */
  function showFaceDistanceGuide(sub: SubObjectSelection, distance: number, normal: THREE.Vector3, label: string) {
    if (!Number.isFinite(distance)) distance = 0;
    if (!normal || !Number.isFinite(normal.lengthSq()) || normal.lengthSq() < 1e-14) return;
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
    const exact=!!host.exactUi.current.exactGumballSelectionV2;
    const ui=buildGumballExtrudeGhost({
      group:previewGroupRef.current,pivot:pivotRef.current,curveIds:exact?[]:selectedCurveRef.current,
      curves:curvesDataRef.current,profile:interactionProfileRef.current,meshIds:exact?[]:selectedRef.current,
      meshes:meshesDataRef.current,projection,
    },distance,axisWorld);
    if(ui)setPushPullUi(ui);
  }

  function clearExactSubExtractGhost() {
    const group = previewGroupRef.current;
    if (group) {
      for (const child of [...group.children]) {
        if (child.name === "sub_extract_ghost") {
          group.remove(child);
          disposeObject(child);
        }
      }
    }
    setPushPullUi(null);
  }

  function paintExactSubExtractGhost(pick: KernelDisplayPickV2, offset: THREE.Vector3) {
    clearExactSubExtractGhost();
    const group = previewGroupRef.current;
    const cache = host.exactBinding.current?.view.caches.find(c => c.bodyId === pick.bodyId);
    if (!group || !cache || !cache.placement) return;
    const { origin, x_axis: x, y_axis: y, normal: z } = cache.placement;
    if (!origin || !x || !y || !z) return;
    if ([origin, x, y, z].some((v) => !Number.isFinite(v?.x) || !Number.isFinite(v?.y) || !Number.isFinite(v?.z))) return;
    const toWorld = (p: readonly [number, number, number]) => new THREE.Vector3(
      origin.x + x.x * p[0] + y.x * p[1] + z.x * p[2] + offset.x,
      origin.y + x.y * p[0] + y.y * p[1] + z.y * p[2] + offset.y,
      origin.z + x.z * p[0] + y.z * p[1] + z.z * p[2] + offset.z,
    );
    const ghost = new THREE.Group();
    ghost.name = "sub_extract_ghost";
    if (pick.kind === "vertex") {
      const row=cache.topologyVertices?.find(v=>v.id===pick.id);
      if(!row)return;
      const geo=new THREE.BufferGeometry().setFromPoints([toWorld(row.position)]);
      const marker=new THREE.Points(geo,new THREE.PointsMaterial({color:0xffe9a1,size:8,sizeAttenuation:false,depthTest:false}));
      marker.renderOrder=998;ghost.add(marker);
    } else if (pick.kind === "face") {
      const coords: number[] = [];
      for (let i = 0; i < cache.triangleFaceIds.length; i++) {
        if (cache.triangleFaceIds[i] !== pick.id) continue;
        const a = toWorld(cache.positions[cache.indices[3 * i]]);
        const b = toWorld(cache.positions[cache.indices[3 * i + 1]]);
        const c = toWorld(cache.positions[cache.indices[3 * i + 2]]);
        coords.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
      }
      if (coords.length) {
        const geo = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(coords, 3));
        const mesh = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({
          color: 0xffd84d, transparent: true, opacity: 0.35, side: THREE.DoubleSide, depthWrite: false,
        }));
        mesh.renderOrder = 997;
        ghost.add(mesh);
        const wire = new THREE.LineSegments(new THREE.EdgesGeometry(geo, 15), new THREE.LineBasicMaterial({
          color: 0xffe9a1, transparent: true, opacity: 0.95, depthTest: false,
        }));
        wire.renderOrder = 998;
        ghost.add(wire);
      }
    } else {
      const coords: number[] = [];
      for (let i = 0; i < cache.edgeSegmentIds.length; i++) {
        if (cache.edgeSegmentIds[i] !== pick.id) continue;
        const a = toWorld(cache.edges[2 * i]), b = toWorld(cache.edges[2 * i + 1]);
        coords.push(a.x, a.y, a.z, b.x, b.y, b.z);
      }
      if (coords.length) {
        const geo = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(coords, 3));
        const line = new THREE.LineSegments(geo, new THREE.LineBasicMaterial({
          color: 0xffe9a1, transparent: true, opacity: 0.95, depthTest: false,
        }));
        line.renderOrder = 998;
        ghost.add(line);
      }
    }
    if (ghost.children.length) group.add(ghost);
    const zh = optionsRef.current?.appearance?.language === "zh-CN";
    const label = pick.kind === "face" ? (zh ? "复制面" : "Copy face") : pick.kind==="vertex"?(zh?"复制顶点":"Copy vertex"):(zh ? "复制边" : "Copy edge");
    const pane = panesRef.current.get(activePaneRef.current), wrap = canvasWrapRef.current, pivot = pivotRef.current;
    if (pane && wrap && pivot) {
      const rect = paneRectForPreset(activePaneRef.current, wrap.clientWidth || 1, wrap.clientHeight || 1);
      const screen = projectToContainer(pivot.position.clone(), pane.camera, rect);
      setPushPullUi({ distance: offset.length(), x: screen?.x ?? 24, y: screen?.y ?? 24, label });
    }
  }

  return { applySubObjectPushPullPreview, paintFaceShell, clearPushPullPreview, clearGumballExtrudeGhost, previewGumballExtrude, paintExactSubExtractGhost, clearExactSubExtractGhost };
}
