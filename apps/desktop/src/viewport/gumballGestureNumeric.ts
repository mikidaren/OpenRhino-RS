import * as THREE from "three";
import { parseModelLength } from "../core/measurement";
import { buildGumballNumericTransform, parseGumballNumericExpression, type GumballNumericTransform, type RhinoGumballHandleInfo } from "./rhinoGumball";
import {buildGumballTransformDelta,type GumballSnapshot} from "./gumball";
import type { GumballGestureHost, GumballNumericEntry } from "./gumballGesturePorts";

type NumericPorts = Pick<GumballGestureHost,
  | "pivotRef" | "subObjectDragRef" | "optionsRef" | "sessionRef"
  | "callbacksRef" | "gumballSnapshotRef" | "gumballDraggingRef" | "gumballNumericRef"
  | "gumballNumericInputRef" | "mountRef" | "canvasWrapRef" | "setPushPullUi"
  | "setGumballCopy" | "setGumballDraggingUi" | "setExactScaleFeedback" | "setGumballNumeric"
  | "setGumballNumericText" | "updateControlsEnabled"
>;
interface NumericActions {
  settleSurfaceExtrude(distance?: number): void;
  resetCustomGumballPivot(): void;
  cancelFaceDrag(): boolean;
  clearCopyPreview():void;
  clearPushPullPreview(): void;
  clearGumballExtrudeGhost(): void;
  applySubObjectPushPullPreview(): void;
  finishGumballDrag(): void;
  applyGumballPreview(): void;
  exactNumericSnapshot():GumballSnapshot|undefined;
  stageExactNumeric(pivot:THREE.Object3D,snapshot:GumballSnapshot,ready:()=>void):(()=>void)|undefined;
  subTransformSnapshot():GumballGestureHost["gumballSnapshotRef"]["current"]|undefined;
  cancelSubTransform():void;
  hasExactSubGrip():boolean;
  resetExactSubGrip():void;
  finishExactSubGrip(distance:number):void;
  cancelExactSubGrip():void;
  hasExactExtrusion():boolean;
  requiresExactExtrusion():boolean;
  resetExactExtrusion():void;
  finishExactExtrusion(distance:number):void;
  cancelExactExtrusion():void;
}

function applyNumericPose(pivot:THREE.Object3D,snap:GumballSnapshot,t:GumballNumericTransform){
  pivot.position.copy(snap.startPos);
  pivot.quaternion.copy(snap.startQuat);
  pivot.scale.copy(snap.startScale);
  if(t.mode==="translate")pivot.position.add(new THREE.Vector3(...t.translate));
  else if(t.mode==="rotate")pivot.quaternion
    .setFromAxisAngle(new THREE.Vector3(...t.axisWorld),THREE.MathUtils.degToRad(t.angleDeg))
    .multiply(snap.startQuat);
  else if(t.mode==="scale")pivot.scale.multiply(new THREE.Vector3(...t.scale));
}

type ExactNumericFrame={
  snap:GumballSnapshot;value:number;ready:boolean;finish?:()=>void;retire?:()=>void;
};

/** A handle click preserves the pointer-down snapshot; Enter commits once, blur/Escape rolls back. */
export function createGumballGestureNumeric(host: NumericPorts, actions: NumericActions) {
  const {
    pivotRef, subObjectDragRef, optionsRef, sessionRef, callbacksRef, gumballSnapshotRef,
    gumballDraggingRef, gumballNumericRef, gumballNumericInputRef, mountRef, canvasWrapRef,
    setPushPullUi, setGumballCopy, setGumballDraggingUi, setExactScaleFeedback, setGumballNumeric,
    setGumballNumericText, updateControlsEnabled
  } = host;
  const {
    settleSurfaceExtrude, resetCustomGumballPivot, cancelFaceDrag, clearPushPullPreview,
    clearGumballExtrudeGhost,clearCopyPreview,applySubObjectPushPullPreview,finishGumballDrag,applyGumballPreview,
    hasExactSubGrip,resetExactSubGrip,finishExactSubGrip,cancelExactSubGrip,
    hasExactExtrusion,requiresExactExtrusion,resetExactExtrusion,finishExactExtrusion,cancelExactExtrusion
  } = actions;
  let frame:ExactNumericFrame|undefined;
  const previewPivot=new THREE.Object3D();
  function retireFrame(){
    frame?.retire?.();frame=undefined;
  }
  function stageExactNumeric(t:GumballNumericTransform){
    const snap=actions.exactNumericSnapshot();
    if(!snap)return;
    if(frame?.snap===snap&&frame.value===t.value)return frame;
    retireFrame();
    applyNumericPose(previewPivot,snap,t);
    if(!buildGumballTransformDelta(snap,previewPivot,false)){clearCopyPreview();return;}
    const next:ExactNumericFrame={snap,value:t.value,ready:false};
    frame=next;
    next.retire=actions.stageExactNumeric(previewPivot,snap,()=>{
      if(frame!==next)return;
      next.ready=true;next.finish?.();
    });
    if(!next.retire)next.ready=true;
    return next;
  }
  function numericTransform(entry:GumballNumericEntry,text:string){
    const input=parseGumballNumericExpression(text);
    const move=entry.handle.kind==="move";
    const length=entry.exactExtrusion||entry.exactSubGrip||move||entry.handle.kind==="extrude"||
      subObjectDragRef.current.active||entry.handle.surfaceExtrude;
    const value=length?parseModelLength(input===null?text:String(input),optionsRef.current.units):input;
    return value===null?null:buildGumballNumericTransform(entry.handle,value,{axisWorld:entry.axisWorld});
  }
  function previewGumballNumericInput(text:string){
    const entry=gumballNumericRef.current;
    if(!entry?.preview||frame?.finish)return;
    const transform=numericTransform(entry,text);
    if(transform)stageExactNumeric(transform);
    else{retireFrame();clearCopyPreview();}
  }
  function openGumballNumericInput(
    handle: RhinoGumballHandleInfo,
    axisWorldVec: THREE.Vector3,
    clientX: number,
    clientY: number,
  ) {
    if (sessionRef.current) {
      if (handle.surfaceExtrude) settleSurfaceExtrude();
      return;
    }
    if (handle.kind === "center") {
      resetCustomGumballPivot();
      return;
    }
    if (
      handle.kind !== "move" &&
      handle.kind !== "rotate" &&
      handle.kind !== "scale" &&
      handle.kind !== "extrude"
    ) {
      return;
    }
    const subActive = subObjectDragRef.current.active,exactSubGrip=handle.kind==="move"&&hasExactSubGrip();
    if (subObjectDragRef.current.copy) {
      // This first copy mode is drag-only. Do not open ordinary move/PushPull.
      cancelFaceDrag();
      return;
    }
    /* Whole-object transforms apply against the pointerdown snapshot;
       extrude-dot keeps no snapshot (distance-only commit). */
    const component=actions.subTransformSnapshot();
    if (handle.kind !== "extrude" && !subActive && !exactSubGrip && !component && !gumballSnapshotRef.current) return;
    const exactExtrusion=handle.kind==="extrude"&&hasExactExtrusion();
    if(handle.kind==="extrude"&&requiresExactExtrusion()&&!exactExtrusion)return;
    if(exactExtrusion)resetExactExtrusion();
    if(exactSubGrip)resetExactSubGrip();
    setExactScaleFeedback(null);
    retireFrame();clearCopyPreview();
    /* Drop any tiny-move preview artifacts; RhinoGumball already restored
       the pivot exactly to the drag-start transform. */
    clearPushPullPreview();
    clearGumballExtrudeGhost();
    if (subActive) subObjectDragRef.current.distance = 0;
    gumballDraggingRef.current = false;
    setGumballDraggingUi(false);
    updateControlsEnabled();
    const rect = (mountRef.current ?? canvasWrapRef.current)?.getBoundingClientRect();
    const rawX = rect ? clientX - rect.left : 12;
    const rawY = rect ? clientY - rect.top : 12;
    const entry = {
      handle: { ...handle, axisLocal: handle.axisLocal.clone() },
      axisWorld: [axisWorldVec.x, axisWorldVec.y, axisWorldVec.z] as [number, number, number],
      x: rect ? Math.min(Math.max(rawX, 8), Math.max(8, rect.width - 184)) : rawX,
      y: rect ? Math.min(Math.max(rawY, 24), Math.max(24, rect.height - 24)) : rawY,
      ...(component?{exactComponent:true as const}:{}),
      ...(exactSubGrip?{exactSubGrip:true as const}:{}),
      ...(exactExtrusion?{exactExtrusion:true as const}:{}),
      ...(actions.exactNumericSnapshot()?{preview:previewGumballNumericInput}:{}),
    };
    gumballNumericRef.current = entry;
    setGumballNumericText(handle.kind === "scale" ? "1" : "0");
    setGumballNumeric(entry);
  }

  function cancelGumballNumericInput() {
    const entry=gumballNumericRef.current;
    if (!entry) return; /* blur after Enter-apply: no-op */
    retireFrame();clearCopyPreview();
    if(entry.exactExtrusion)cancelExactExtrusion();
    if (entry.handle.surfaceExtrude) settleSurfaceExtrude();
    gumballNumericRef.current = null;
    if(entry.exactSubGrip)cancelExactSubGrip();
    if(entry.exactComponent)actions.cancelSubTransform();
    const pivot = pivotRef.current;
    const snap = entry.exactComponent
      ? actions.subTransformSnapshot()
      : gumballSnapshotRef.current;
    if (pivot && snap) {
      pivot.position.copy(snap.startPos);
      pivot.quaternion.copy(snap.startQuat);
      pivot.scale.copy(snap.startScale);
    }
    if (subObjectDragRef.current.active) {
      subObjectDragRef.current = { active: false, startCentroid: new THREE.Vector3(), distance: 0 };
    }
    if (!entry.exactComponent) gumballSnapshotRef.current = null;
    gumballDraggingRef.current = false;
    setGumballDraggingUi(false);
    setGumballCopy(false);
    clearPushPullPreview();
    clearGumballExtrudeGhost();
    setPushPullUi(null);
    setGumballNumeric(null);
    updateControlsEnabled();
  }

  function applyGumballNumericInput(gumballNumericText: string) {
    const entry = gumballNumericRef.current;
    if(!entry||frame?.finish)return;
    const transform=numericTransform(entry,gumballNumericText);
    if(!transform){gumballNumericInputRef.current?.select();return;}
    if(entry.preview){
      const draft=stageExactNumeric(transform);
      // An already-painted value submits immediately. Otherwise the same
      // Enter completes after the real viewport has had one draw opportunity.
      if(draft&&!draft.ready){
        draft.finish=()=>commit(entry,transform);
        return;
      }
    }
    commit(entry,transform);
  }

  function commit(entry:GumballNumericEntry,transform:GumballNumericTransform){
    if(gumballNumericRef.current!==entry)return;
    retireFrame();
    /* Close first so the input blur that follows is a no-op. */
    gumballNumericRef.current = null;
    setGumballNumeric(null);
    if(entry.exactSubGrip){finishExactSubGrip(transform.distance);return;}
    const pivot = pivotRef.current;
    /* Sub-object PushPull: move arrows translate along their axis (the
       face distance is derived from the pivot displacement, exactly as
       in a drag); the extrude dot carries an explicit distance. */
    if (subObjectDragRef.current.active) {
      if (entry.handle.kind === "extrude") {
        subObjectDragRef.current.distance = transform.distance;
      } else if (pivot) {
        pivot.position
          .copy(subObjectDragRef.current.startCentroid)
          .add(new THREE.Vector3(...transform.translate));
        applySubObjectPushPullPreview();
      }
      const state = subObjectDragRef.current;
      if(state.edit) state.edit.preview(state.distance);
      clearGumballExtrudeGhost();
      finishGumballDrag();
      return;
    }
    if (entry.handle.kind === "extrude") {
      gumballSnapshotRef.current = null;
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      clearGumballExtrudeGhost();
      setPushPullUi(null);
      updateControlsEnabled();
      if(entry.exactExtrusion){finishExactExtrusion(transform.distance);return;}
      if(requiresExactExtrusion())return;
      if (entry.handle.surfaceExtrude) settleSurfaceExtrude(transform.distance);
      else if (Math.abs(transform.distance) > 1e-4) {
        callbacksRef.current.onGumballExtrude?.(transform.distance, entry.axisWorld);
      }
      return;
    }
    const snap = entry.exactComponent ? actions.subTransformSnapshot() : gumballSnapshotRef.current;
    if (!pivot || !snap) {
      gumballDraggingRef.current = false;
      setGumballDraggingUi(false);
      setGumballCopy(false);
      updateControlsEnabled();
      return;
    }
    applyNumericPose(pivot,snap,transform);
    if(!entry.preview)applyGumballPreview();
    finishGumballDrag();
  }
  return { openGumballNumericInput, cancelGumballNumericInput, applyGumballNumericInput };
}
