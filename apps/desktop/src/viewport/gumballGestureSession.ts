import {createGumballCopyPreview} from "./gumballCopyPreview";
import type {ExactGumballExtrudeGestureV2} from "../app/exactGumballExtrudeV2";
import {exactSubGripDragV2} from "./exactSubGripDragV2";
import * as THREE from "three";
import type { Pt } from "../core/geometry/math";
import type { SubObjectSelection } from "../types/blueprint";
import { beginExactGumballSnapshot } from "./exactInteractionV2";
import { faceCopyOffset, isFaceCopyGrip, type FaceCopyGripLease } from "./faceCopyGrip";
import { applyGumballDeltaToOriginals, buildGumballSnapshot, buildGumballTransformDelta, gumballModeForHandleKind, type GumballSnapshot } from "./gumball";
import { resetGumballPivot } from "./gumballSettings";
import { gumballSelectionKey } from "./viewportGumballController";
import type { RhinoGumballHandleInfo, RhinoGumballDragResult } from "./rhinoGumball";
import { createGumballGestureNumeric } from "./gumballGestureNumeric";
import { createGumballGesturePreview } from "./gumballGesturePreview";
import type { GumballGestureHost } from "./gumballGesturePorts";

/** Pointer-down owns the snapshot/lease. Preview never writes the document.
 * Commit consumes the snapshot before calling back; cancel only restores display state. */
export function createGumballGestureSession(host: GumballGestureHost) {
  const {
    pivotRef, gumballRef, subObjectDragRef, subObjectRef, meshesDataRef, recordsRef,
    curveRecordsRef, selectedRef, lockedRef, selectedCurveRef, lockedCurveRef, selectedLightIdRef,
    selectedAnnotationIdRef, optionsRef, aidsRef, interactionProfileRef, sessionRef, callbacksRef,
    gumballSnapshotRef, blockDrags, exactGumballSnapshots, exactUi, exactBinding, kernelDisplayRef,
    auxDragRef, gumballCenterDragRef, customGumballPivotRef, gumballCopyRef, gumballDraggingRef,
    altKeyHeldRef, ctrlKeyHeldRef, staticOrbitKey, surfaceExtrudeLease, previewFrame,
    setPushPullUi, setGumballCopy, setGumballDraggingUi, setExactScaleFeedback, revokeCurvePilot,
    updateControlsEnabled
  } = host;
  let extrusion:ExactGumballExtrudeGestureV2|undefined;
  function cancelExtrusion(){extrusion?.cancel();extrusion=undefined;}
  function finishExtrusion(distance:number){const gesture=extrusion;extrusion=undefined;gesture?.commit(distance);}
  const preview = createGumballGesturePreview(host, cancelHandleDrag);
  const copyPreview = createGumballCopyPreview();
  const { applySubObjectPushPullPreview, clearPushPullPreview, clearGumballExtrudeGhost } = preview;
  const numeric = createGumballGestureNumeric(host, {
    settleSurfaceExtrude, resetCustomGumballPivot, cancelFaceDrag, clearPushPullPreview, clearCopyPreview:copyPreview.clear,
    clearGumballExtrudeGhost, applySubObjectPushPullPreview, finishGumballDrag, applyGumballPreview,
    exactNumericSnapshot:()=>{
      const snap=gumballSnapshotRef.current;
      return snap&&exactGumballSnapshots.current.has(snap)?snap:undefined;
    },
    stageExactNumeric(pivot,snap,ready){
      copyPreview.show(pivot,snap,true);
      return copyPreview.afterDrawOpportunity(ready);
    },
    subTransformSnapshot:()=>subTransform?.snap,cancelSubTransform:()=>{if(subTransform)cancelHandleDrag();},
    hasExactSubGrip:()=>!!grip,resetExactSubGrip:()=>{grip?.owner.sample(0);},
    finishExactSubGrip(distance){
      const active=grip,pivot=pivotRef.current;if(!active||!pivot)return;
      pivot.position.copy(active.start).addScaledVector(active.axis,distance);pivot.updateMatrixWorld(true);
      active.owner.sample(distance,true);
    },
    cancelExactSubGrip:()=>{grip?.owner.cancel();},
    hasExactExtrusion:()=>!!extrusion,requiresExactExtrusion:()=>!!exactUi.current.exactGumballSelectionV2,
    resetExactExtrusion:()=>extrusion?.hover(0),finishExactExtrusion:finishExtrusion,cancelExactExtrusion:cancelExtrusion,
  });
  const { cancelGumballNumericInput } = numeric;

  function pickedRegularGumball() {
    const locked = new Set(lockedRef.current);
    const selected = new Set(selectedRef.current);
    const picked = recordsRef.current.filter((r) => selected.has(r.id) && !locked.has(r.id));
    const lockedCurves = new Set(lockedCurveRef.current);
    const selectedCurves = new Set(selectedCurveRef.current);
    const pickedCurves = curveRecordsRef.current.filter(
      (r) => selectedCurves.has(r.id) && !lockedCurves.has(r.id),
    );
    return { picked, pickedCurves };
  }
  function resetCustomGumballPivot() {
    gumballCenterDragRef.current = null;
    customGumballPivotRef.current = null;
    gumballDraggingRef.current = false;
    setGumballDraggingUi(false);
    setGumballCopy(false);
    updateControlsEnabled();
    resetGumballPivot();
  }
  let grip:{owner:ReturnType<typeof exactSubGripDragV2>;start:THREE.Vector3;axis:THREE.Vector3;pick:NonNullable<typeof exactUi.current.exactSubPickV2>;detach:()=>void}|undefined;
  type SubExtract={pick:NonNullable<typeof exactUi.current.exactSubPickV2>;start:THREE.Vector3;
    draft?:import("../app/exactGumballInteractionV2").ExactSubobjectTransformDraftV2};
  let subExtract:SubExtract|undefined;
  function beginSubExtract(pick:SubExtract["pick"],start:THREE.Vector3):SubExtract|undefined{
    const nativeFace=pick.kind==="face"&&exactBinding.current?.view.caches.some(c=>c.bodyId===pick.bodyId&&c.bodyClass==="subd");
    if(!nativeFace)return {pick,start};
    const draft=exactUi.current.onBeginExactSubTransformV2?.([pick]);
    if(draft)return {pick,start,draft};
  }
  function subExtractDelta(state:SubExtract,offset:THREE.Vector3){
    return {mode:"translate" as const,pivot:state.start.toArray(),translate:offset.toArray(),
      rotateDeg:[0,0,0] as Pt,scale:[1,1,1] as Pt,copy:true};
  }
  function sampleSubExtract(state:SubExtract,offset:THREE.Vector3){
    if(state.draft)state.draft.sample(subExtractDelta(state,offset));
    else preview.paintExactSubExtractGhost(state.pick,offset);
  }
  let subTransform:{picks:readonly NonNullable<typeof exactUi.current.exactSubPickV2>[];snap:GumballSnapshot;translate:boolean;draft?:import("../app/exactGumballInteractionV2").ExactSubobjectTransformDraftV2;live:()=>boolean}|undefined;
  function cancelSubGrip(){
    if(subTransform||subExtract){
      if(host.gumballNumericRef.current?.exactComponent)numeric.cancelGumballNumericInput();
      else cancelHandleDrag();
      return true;
    }
    if(!grip)return false;
    if(host.gumballNumericRef.current?.exactSubGrip)numeric.cancelGumballNumericInput();
    else grip.owner.cancel();
    return true;
  }
  function sampleGrip(finish=false){if(grip&&pivotRef.current)grip.owner.sample(
    pivotRef.current.position.clone().sub(grip.start).dot(grip.axis),finish);}
  function applyGumballPreview() {
    if(subExtract){if(pivotRef.current)sampleSubExtract(subExtract,pivotRef.current.position.clone().sub(subExtract.start));return;}
    if(grip){sampleGrip();return;}
    if(subTransform){
      if(!subTransform.live()){cancelHandleDrag();return;}
      const pivot=pivotRef.current;
      const delta=pivot&&buildGumballTransformDelta(subTransform.snap,pivot,false);
      if(delta)subTransform.draft?.sample(delta);
      return;
    }
    if (gumballCenterDragRef.current) return; /* center: pivot only, no geometry */
    if (subObjectDragRef.current.active) {
      applySubObjectPushPullPreview();
      return;
    }
    const snap = gumballSnapshotRef.current;
    const pivot = pivotRef.current;
    if (!snap || !pivot) return;
    if(exactGumballSnapshots.current.has(snap))copyPreview.show(pivot,snap,true);
    else if(gumballCopyRef.current) copyPreview.show(pivot,snap);
    else {copyPreview.clear();applyGumballDeltaToOriginals(pivot,snap);}
  }
  function settleSurfaceExtrude(distance?: number) {
    const lease = surfaceExtrudeLease.current;
    surfaceExtrudeLease.current = null;
    if (!lease) return;
    if (distance !== undefined && Number.isFinite(distance) && Math.abs(distance) > 1e-4 && lease.isCurrent()) {
      lease.commit(distance);
    } else {
      lease.cancel();
    }
  }

  function latchFaceCopy() {
    if (subExtract) return true;
    const pivot = pivotRef.current;
    if (grip) {
      const { owner, start, pick, detach } = grip;
      grip = undefined;
      detach();
      owner.cancel();
      subExtract=beginSubExtract(pick,start);
      if(!subExtract){cancelHandleDrag();return false;}
      setGumballCopy(true);
      sampleSubExtract(subExtract,pivot ? pivot.position.clone().sub(start) : new THREE.Vector3());
      return true;
    }
    if (subTransform && subTransform.translate) {
      if (subTransform.picks.length !== 1) {
        exactUi.current.onGumballRefusedV2?.("Alt-copy supports one sub-object at a time.");
        return false;
      }
      const { picks, snap, draft } = subTransform;
      draft?.cancel();
      const pick = picks[0]!;
      subTransform = undefined;
      subExtract=beginSubExtract(pick,snap.startPos.clone());
      if(!subExtract){cancelHandleDrag();return false;}
      setGumballCopy(true);
      sampleSubExtract(subExtract,pivot ? pivot.position.clone().sub(snap.startPos) : new THREE.Vector3());
      return true;
    }
    const drag = subObjectDragRef.current;
    if (!drag.active || !drag.moveArrowFace) return false;
    if (drag.copy) return true;
    const face = drag.moveArrowFace;
    const mesh = meshesDataRef.current.get(face.meshId);
    const lease = mesh && callbacksRef.current.onBeginFaceCopy?.(face, mesh);
    if (!lease) return false;
    const copy: { face: SubObjectSelection; lease: FaceCopyGripLease | null } = { face, lease };
    drag.copy = copy;
    const previous = drag.edit;
    drag.edit = undefined;
    previous?.cancel();
    clearPushPullPreview();
    setGumballCopy(true);
    applySubObjectPushPullPreview();
    return true;
  }

  function startGumballDrag(handle: RhinoGumballHandleInfo, ctrlDown: boolean, altDown: boolean) {
    const pivot = pivotRef.current;
    if (!pivot || sessionRef.current) return;
    if (gumballSnapshotRef.current) {
      exactUi.current.onGumballRefusedV2?.("Gumball unavailable: a previous transform snapshot is still open.");
      return;
    }
    const exact=exactUi.current.exactGumballSelectionV2,view=exactBinding.current?.view;
    const sub=exactUi.current.exactSubPickV2;
    const subAll=exactUi.current.exactSubAllPicksV2??(sub?[sub]:[]);
    if(subAll.length){
      const sameSelection=()=>{
        const now=exactUi.current.exactSubAllPicksV2??(exactUi.current.exactSubPickV2?[exactUi.current.exactSubPickV2]:[]);
        return now.length===subAll.length&&subAll.every(p=>now.includes(p));
      };
      const live=()=>!!view&&exactBinding.current?.view===view&&sameSelection()&&
        subAll.every(p=>!lockedRef.current.includes(p.bodyId)&&!(exactUi.current.hiddenMeshIds ?? []).includes(p.bodyId));
      if(!view||grip||subExtract||subTransform||(ctrlDown&&!altDown)||!live()){
        gumballRef.current?.cancelDrag();return;
      }
      const translateSub=handle.kind==="move"||handle.kind==="plane"||handle.kind==="center";
      if((altDown||altKeyHeldRef.current)&&translateSub){
        if(subAll.length>1){
          exactUi.current.onGumballRefusedV2?.("Alt-copy supports one sub-object at a time.");
          gumballRef.current?.cancelDrag();return;
        }
        const single=subAll[0]!;
        subExtract=beginSubExtract(single,pivot.position.clone());
        if(!subExtract){gumballRef.current?.cancelDrag();return;}
        gumballDraggingRef.current=true;setGumballCopy(true);setGumballDraggingUi(true);updateControlsEnabled();
        sampleSubExtract(subExtract,new THREE.Vector3());return;
      }
      if(subAll.length===1&&sub&&exactUi.current.exactSubFramePlanarV2!==false){
        // Any move arrow on a planar/straight exact sub-object first tries the live Rust grip
        // (including along an edge tangent); when the host declines, fall back
        // to the generic B-Rep sub-object transform snapshot instead of canceling.
        const axisVec=handle.axisLocal.clone().applyQuaternion(pivot.quaternion);
        if (axisVec.lengthSq() <= 1e-18) { gumballRef.current?.cancelDrag(); return; }
        const axis=axisVec.normalize();
        const lease=handle.kind==="move"&&host.paintGrip
          ? exactUi.current.onBeginExactSubGripV2?.(sub,axis.toArray())
          : undefined;
        if(lease){
          if(!host.paintGrip){lease.cancel();gumballRef.current?.cancelDrag();return;}
          let detached=false;
          const paint=host.paintGrip;
          const start=pivot.position.clone(),owner=exactSubGripDragV2(lease,overlay=>paint(overlay&&{...overlay,sourceView:view}),live,ok=>{
            if(detached)return;
            grip=undefined;
            if(!ok&&live()){pivot.position.copy(start);pivot.updateMatrixWorld(true);}
            gumballDraggingRef.current=false;setGumballDraggingUi(false);updateControlsEnabled();
          });
          grip={owner,start,axis,pick:sub,detach:()=>{detached=true;}};gumballDraggingRef.current=true;setGumballDraggingUi(true);updateControlsEnabled();return;
        }
      }
      if(handle.kind==="move"||handle.kind==="plane"||handle.kind==="rotate"||handle.kind==="scale"){
        const begin=exactUi.current.onBeginExactSubTransformV2,draft=begin?.(subAll);
        if(begin&&!draft){gumballRef.current?.cancelDrag();return;}
        subTransform={picks:subAll,snap:buildGumballSnapshot({mode:gumballModeForHandleKind(handle.kind),pivot,pickedMeshes:[],pickedCurves:[]}),translate:translateSub,draft,live};
        gumballDraggingRef.current=true;setGumballCopy(false);setGumballDraggingUi(true);updateControlsEnabled();return;
      }
      gumballRef.current?.cancelDrag();return;
    }
    if(exact){
      if(handle.kind==="center"){
        gumballCenterDragRef.current={startPos:pivot.position.clone()};
        gumballDraggingRef.current=true;setGumballDraggingUi(true);setGumballCopy(false);updateControlsEnabled();
        return;
      }
      if(handle.kind==="extrude"){
        cancelExtrusion();
        const axisVec=handle.axisLocal.clone().applyQuaternion(pivot.quaternion);
        if (axisVec.lengthSq() <= 1e-18) { gumballRef.current?.cancelDrag(); return; }
        const axis=axisVec.normalize().toArray();
        extrusion=exactUi.current.onBeginExactExtrudeV2?.(exact,axis);
        if(!extrusion){gumballRef.current?.cancelDrag();return;}
        gumballDraggingRef.current=true;setGumballDraggingUi(true);updateControlsEnabled();return;
      }
      const allowBody=(id:string)=>!lockedRef.current.includes(id)&&!(exactUi.current.hiddenMeshIds ?? []).includes(id);
      const allowCurve=(id:string)=>!lockedCurveRef.current.includes(id)&&!(exactUi.current.hiddenCurveIds ?? []).includes(id);
      const display=kernelDisplayRef.current;
      const targets=view&&display?.exactGumballTargetsV2(view,exact.selection,allowBody,allowCurve);
      if(!view||!targets){gumballRef.current?.cancelDrag();return;}
      const drag=beginExactGumballSnapshot(exact.snapshot,handle.kind,pivot,exactUi.current.onBeginExactGumballV2,
        ()=>exactUi.current.exactGumballSelectionV2===exact&&exactBinding.current?.view===view&&
          targets.bodies.every(({id})=>allowBody(id)&&display?.isExactVisibleV2(view,id))&&
          targets.curves.every(({id})=>allowCurve(id)&&display?.isExactVisibleV2(view,id)),targets);
      if(!drag){exactUi.current.onGumballRefusedV2?.("Gumball unavailable: document may be busy, previewing, locked, or quarantined.");gumballRef.current?.cancelDrag();return;}
      gumballSnapshotRef.current=drag.snapshot;
      exactGumballSnapshots.current.add(drag.snapshot);
      blockDrags.current.set(drag.snapshot,drag.finish);
      staticOrbitKey.current=undefined;
      gumballDraggingRef.current=true;
      setGumballCopy(ctrlDown||altDown||altKeyHeldRef.current||ctrlKeyHeldRef.current);setGumballDraggingUi(true);updateControlsEnabled();
      return;
    }
    const sub0 = subObjectRef.current;
    const isExtrude = handle.kind === "extrude";
    /* Sub-object PushPull takes precedence for translate-class handles
       (Rhino face drag = push/pull along the face normal). Rotate/scale
       handles fall through to the whole-object transform below. */
    const translateClass =
      handle.kind === "move" || handle.kind === "plane" || handle.kind === "center" || isExtrude;
    /* Center handle on a regular mesh/curve selection relocates the pivot
       only: no geometry snapshot, no Ctrl-copy. Sub-objects and
       light/annotation selections keep their existing paths below. */
    if (handle.kind === "center" && !sub0) {
      const { picked, pickedCurves } = pickedRegularGumball();
      if (picked.length > 0 || pickedCurves.length > 0) {
        gumballCenterDragRef.current = { startPos: pivot.position.clone() };
        gumballDraggingRef.current = true;
        setGumballDraggingUi(true);
        setGumballCopy(false);
        updateControlsEnabled();
        return;
      }
    }
    if (sub0 && aidsRef.current.gumball && translateClass) {
      const mesh = meshesDataRef.current.get(sub0.meshId);
      const extrude = optionsRef.current.modelingAids.pushPullMode !== "extend";
      const copyFace = isFaceCopyGrip(handle.kind, handle.axisIndex, sub0.kind,
        interactionProfileRef.current === "sketchup");
      subObjectDragRef.current = {
        edit: !(copyFace && altDown) && mesh
          ? callbacksRef.current.onBeginPushPull?.(sub0, extrude, mesh) : undefined,
        moveArrowFace: copyFace ? sub0 : undefined,
        active: true,
        startCentroid: new THREE.Vector3(...sub0.centroid),
        distance: 0,
        explicit: isExtrude,
      };
      gumballDraggingRef.current = true;
      setGumballCopy(false);
      setGumballDraggingUi(true);
      updateControlsEnabled();
      if (!(altDown && latchFaceCopy())) applySubObjectPushPullPreview();
      return;
    }
    gumballDraggingRef.current = true;
    setGumballDraggingUi(true);
    updateControlsEnabled(); /* suppress camera orbit while dragging */
    /* Pure extrude-dot drag: no transform snapshot — live ghost preview +
       onGumballExtrude commit instead. */
    if (isExtrude) return;
    const { picked, pickedCurves } = pickedRegularGumball();
    if (picked.length === 0 && pickedCurves.length === 0) {
      /* Wave P-4H2: gumball drag on a selected light / annotation. */
      if (selectedLightIdRef.current) {
        auxDragRef.current = { kind: "light", id: selectedLightIdRef.current, startPos: pivot.position.clone() };
        return;
      }
      if (selectedAnnotationIdRef.current) {
        auxDragRef.current = { kind: "annotation", id: selectedAnnotationIdRef.current, startPos: pivot.position.clone() };
        return;
      }
      return;
    }
    staticOrbitKey.current = undefined;
    if (pickedCurves.length) revokeCurvePilot();
    gumballSnapshotRef.current = buildGumballSnapshot({
      mode: gumballModeForHandleKind(handle.kind),
      pivot,
      pickedMeshes: picked,
      pickedCurves,
    });
    if (!sub0 && (picked.length || pickedCurves.length)) {
      const finish=callbacksRef.current.onBeginBlockGumball?.([...picked,...pickedCurves].map(r=>r.id));
      if(finish) blockDrags.current.set(gumballSnapshotRef.current,finish);
    }
    /* Ctrl or Alt already held on pointer-down starts this drag in Copy mode. */
    setGumballCopy(ctrlDown || altDown || altKeyHeldRef.current || ctrlKeyHeldRef.current);
  }
  function cancelHandleDrag(){
    if(extrusion)cancelExtrusion();
    if(subExtract){const s=subExtract;subExtract=undefined;s.draft?.cancel();preview.clearExactSubExtractGhost();if(pivotRef.current){pivotRef.current.position.copy(s.start);pivotRef.current.updateMatrixWorld(true);}gumballRef.current?.cancelDrag();gumballDraggingRef.current=false;setGumballCopy(false);setGumballDraggingUi(false);updateControlsEnabled();return true;}
    if(subTransform){const s=subTransform;subTransform=undefined;s.draft?.cancel();if(pivotRef.current){pivotRef.current.position.copy(s.snap.startPos);pivotRef.current.quaternion.copy(s.snap.startQuat);pivotRef.current.scale.copy(s.snap.startScale);pivotRef.current.updateMatrixWorld(true);}gumballRef.current?.cancelDrag();gumballDraggingRef.current=false;setGumballCopy(false);setGumballDraggingUi(false);updateControlsEnabled();return true;}
    if(cancelSubGrip()){gumballRef.current?.cancelDrag();return true;}
    if(cancelFaceDrag()) return true;
    const g=gumballRef.current;
    if(!gumballDraggingRef.current && !g?.dragging) return false;
    g?.cancelDrag();
    setExactScaleFeedback(null);
    settleSurfaceExtrude();
    const snap=gumballSnapshotRef.current;
    copyPreview.clear();
    if(snap&&exactGumballSnapshots.current.has(snap)&&pivotRef.current){
      const pivot=pivotRef.current;
      pivot.position.copy(snap.startPos);pivot.quaternion.copy(snap.startQuat);pivot.scale.copy(snap.startScale);
      pivot.updateMatrixWorld(true);
    }else if(snap)copyPreview.restore(snap);
    gumballSnapshotRef.current=null;
    auxDragRef.current=null;
    gumballCenterDragRef.current=null;
    gumballDraggingRef.current=false;
    clearGumballExtrudeGhost();
    setPushPullUi(null);
    setGumballDraggingUi(false);
    setGumballCopy(false);
    updateControlsEnabled();
    return true;
  }
  function cancelFaceDrag() {
    if (!subObjectDragRef.current.active) return false;
    subObjectDragRef.current.edit?.cancel();
    subObjectDragRef.current.copy?.lease?.cancel();
    gumballRef.current?.cancelDrag();
    subObjectDragRef.current.distance = 0;
    cancelGumballNumericInput();
    if (subObjectDragRef.current.active) finishGumballDrag();
    return true;
  }
  function finishGumballDrag() {
    if(grip){sampleGrip(true);return;}
    if(subExtract){
      const state=subExtract,{pick,start,draft}=state,pivot=pivotRef.current;subExtract=undefined;
      preview.clearExactSubExtractGhost();
      gumballDraggingRef.current=false;setGumballCopy(false);setGumballDraggingUi(false);updateControlsEnabled();
      if(!pivot){draft?.cancel();return;}
      const d=pivot.position.clone().sub(start);
      pivot.position.copy(start);pivot.updateMatrixWorld(true);
      if(draft)draft.finish(subExtractDelta(state,d));
      else exactUi.current.onExtractExactSubobjectV2?.(pick,[d.x,d.y,d.z]);
      return;
    }
    if(subTransform){
      const {picks,snap,draft,live}=subTransform,pivot=pivotRef.current;subTransform=undefined;
      gumballDraggingRef.current=false;setGumballCopy(false);setGumballDraggingUi(false);updateControlsEnabled();
      if(!pivot){draft?.cancel();return;}
      const delta=buildGumballTransformDelta(snap,pivot,false);
      pivot.position.copy(snap.startPos);pivot.quaternion.copy(snap.startQuat);pivot.scale.copy(snap.startScale);pivot.updateMatrixWorld(true);
      if(delta&&live()){
        if(draft)draft.finish(delta);
        else exactUi.current.onTransformExactSubobjectV2?.(picks.length===1?picks[0]!:picks,delta);
      }else draft?.cancel();
      return;
    }
    /* Sub-object PushPull commit */
    if (subObjectDragRef.current.active) {
      const sub = subObjectRef.current;
      const pivot = pivotRef.current;
      const { distance, edit, copy, startCentroid } = subObjectDragRef.current;
      const copyOffset = copy && pivot && faceCopyOffset(startCentroid.toArray() as Pt, pivot.position.toArray() as Pt);
      // The last pointer sample may still be waiting for its animation frame.
      if (previewFrame.current !== null && distance !== 0 && edit) edit.preview(distance);
      subObjectDragRef.current = { active: false, startCentroid: new THREE.Vector3(), distance: 0 };
      gumballDraggingRef.current = false;
      setGumballCopy(false);
      setGumballDraggingUi(false);
      clearPushPullPreview();
      /* Rest pivot to the (pre-drag) centroid; parent rebuild will re-seat it. */
      if (pivot && sub) {
        pivot.position.set(sub.centroid[0], sub.centroid[1], sub.centroid[2]);
        pivot.quaternion.identity();
        const nrm = new THREE.Vector3(...sub.normal);
        if (nrm.lengthSq() > 1e-14) {
          nrm.normalize();
          pivot.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), nrm);
        }
        pivot.updateMatrixWorld(true);
      }
      updateControlsEnabled();
      if (copy) {
        const { lease } = copy;
        if (lease && copyOffset && lease.isCurrent()) lease.commit(copyOffset);
        else lease?.cancel();
        return;
      }
      if (edit && distance !== 0) {
        const extrudeWalls = (optionsRef.current?.modelingAids.pushPullMode ?? "extrude") === "extrude";
        callbacksRef.current.onSubObjectPushPullDrag?.(edit, distance, extrudeWalls);
      }
      return;
    }
    if (auxDragRef.current) {
      const drag = auxDragRef.current;
      const pivotNow = pivotRef.current;
      const d = pivotNow ? pivotNow.position.clone().sub(drag.startPos) : null;
      auxDragRef.current = null;
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      updateControlsEnabled();
      if (d && d.lengthSq() > 1e-8) {
        if (drag.kind === "light") callbacksRef.current.onMoveLight?.(drag.id, [d.x, d.y, d.z]);
        else callbacksRef.current.onMoveAnnotation?.(drag.id, [d.x, d.y, d.z]);
      }
      return;
    }
    const snap = gumballSnapshotRef.current;
    const pivot = pivotRef.current;
    setExactScaleFeedback(null);
    gumballSnapshotRef.current = null;
    gumballDraggingRef.current = false;
    setGumballDraggingUi(false);
    updateControlsEnabled();
    if (!snap || !pivot) {
      copyPreview.clear();
      setGumballCopy(false);
      return;
    }
    const copying = gumballCopyRef.current;
    copyPreview.clear();
    if(exactGumballSnapshots.current.has(snap)){
      const delta=buildGumballTransformDelta(snap,pivot,copying);
      pivot.position.copy(snap.startPos);pivot.quaternion.copy(snap.startQuat);pivot.scale.copy(snap.startScale);
      pivot.updateMatrixWorld(true);setGumballCopy(false);
      if(delta)blockDrags.current.get(snap)?.(delta);
      return;
    }
    if (copying) copyPreview.restore(snap); else applyGumballDeltaToOriginals(pivot,snap,true);
    const delta = buildGumballTransformDelta(snap,pivot,copying);
    if (!delta) {
      setGumballCopy(false);
      return;
    }
    setGumballCopy(false);
    const blockResult = blockDrags.current.get(snap)?.(delta);
    if (blockResult!==undefined) {
      if (!blockResult) {
        pivot.position.copy(snap.startPos);
        pivot.quaternion.copy(snap.startQuat);
        pivot.scale.copy(snap.startScale);
        applyGumballDeltaToOriginals(pivot,snap,true);
      }
      return;
    }
    const {onGumballTransform,onGumballTransformCurves}=callbacksRef.current;
    if (snap.selectedIds.length && onGumballTransform) {
      // Mixed selection is one gesture and one document history frame.
      onGumballTransform([...snap.selectedIds,...snap.selectedCurveIds],delta);
    } else if (snap.selectedCurveIds.length) onGumballTransformCurves?.(snap.selectedCurveIds,delta);
    /* Preview transforms stay applied until the parent data (and therefore
       the rebuild effect) catches up with the reported delta. */
  }
  function commitRhinoGumballDrag(result: RhinoGumballDragResult) {
    /* Center drag: store the relocated pivot for this selection only.
       No geometry/history commit and no Ctrl-copy; an unmoved center is a
       click, which resets the pivot (also routed via onClick when the
       gumball reports a click instead of a commit). */
    if (result.handle.kind === "center" && gumballCenterDragRef.current) {
      const centerDrag = gumballCenterDragRef.current;
      gumballCenterDragRef.current = null;
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      updateControlsEnabled();
      const pivot = pivotRef.current;
      if (pivot) {
        if (pivot.position.distanceToSquared(centerDrag.startPos) <= 1e-12) {
          resetCustomGumballPivot();
        } else {
          const exact=exactUi.current.exactGumballSelectionV2;
          const key=exact
            ? exact.selection.targets.map(t=>`x:${t.kind}:${t.id}`).join("|")
            : (()=>{const {picked,pickedCurves}=pickedRegularGumball();return gumballSelectionKey(picked,pickedCurves);})();
          if (key) {
            customGumballPivotRef.current = { ids: key, position: pivot.position.clone() };
          }
          pivot.updateMatrixWorld(true);
        }
      }
      return;
    }
    /* Sub-object PushPull (arrow or extrude-dot drag on a face). */
    if (subObjectDragRef.current.active) {
      finishGumballDrag();
      return;
    }
    if (result.handle.kind === "extrude") {
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      clearGumballExtrudeGhost();
      setPushPullUi(null);
      updateControlsEnabled();
      const d = result.distance;
      if(extrusion){finishExtrusion(d);return;}
      if(exactUi.current.exactGumballSelectionV2)return;
      if (result.handle.surfaceExtrude) settleSurfaceExtrude(d);
      else if (Math.abs(d) > 1e-4) {
        callbacksRef.current.onGumballExtrude?.(d, [
          result.axisWorld.x,
          result.axisWorld.y,
          result.axisWorld.z,
        ]);
      }
      return;
    }
    finishGumballDrag();
  }
  function cancelExactGumball() {
    if(extrusion){if(host.gumballNumericRef.current)cancelGumballNumericInput();else cancelHandleDrag();return;}
    const snap=gumballSnapshotRef.current;
    if(!snap||!exactGumballSnapshots.current.has(snap))return;
    if(host.gumballNumericRef.current)cancelGumballNumericInput();
    else cancelHandleDrag();
  }
  return {
    cancelSubGrip,cancelExactGumball,applyGumballPreview, startGumballDrag, commitRhinoGumballDrag, cancelHandleDrag, cancelFaceDrag,
    resetCustomGumballPivot, latchFaceCopy, settleSurfaceExtrude, clearPushPullPreview,
    paintFaceShell: preview.paintFaceShell, previewGumballExtrude(distance:number,axis:THREE.Vector3,active:boolean){
      if(extrusion){if(!extrusion.current()){cancelHandleDrag();return;}extrusion.hover(active?distance:0);}
      preview.previewGumballExtrude(distance,axis,active);
    },
    ...numeric,
    openGumballNumericInput(handle:RhinoGumballHandleInfo,axisWorld:THREE.Vector3,clientX:number,clientY:number){
      if(subExtract){finishGumballDrag();return;}
      numeric.openGumballNumericInput(handle,axisWorld,clientX,clientY);
    },
  };
}
