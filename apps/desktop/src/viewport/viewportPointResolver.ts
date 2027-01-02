import {pickPencilReferences,resolvePencilReference,straightEndpointDirections} from "./exactPencilReferenceV2";
import {createVisualLineInference,type VisualInferenceLine} from "./visualLineInference";
import { makeThreeClippingPlane } from "./controlPoints";
import { clippingSectionPlane } from "./rhino8";
import { parseModelLength, type MeasurementUnit } from "../core/measurement";
import { viewportInteractionGeneration } from "../rhino/interactionPreference";
import { canToggleSketchCopy } from "./sketchCopyToggle";
import { createRhinoDirectionLock, createRhinoElevatorLock, resolveRhinoDirectionSample, rhinoOsnapSuspended, type RhinoDirectionSample } from "./rhinoPointModifiers";
import type { Pt } from "../core/geometry/math";
import { canLockAxis, worldAxisPoint, type WorldAxis } from "./sketchAxis";
import { findPencilAuthoredOccurrence, inferPencilReference, pointOnPencilReference, PENCIL_REFERENCE_COLOR, type PencilReferenceEdge } from "./sketchPencilReference";
import { pencilGuideInRange, inferSketchPencilAxis, pencilAxisGridPoint, PENCIL_AXIS_COLORS, visibleSketchAxisPoint } from "./sketchPencilAxis";
import * as THREE from "three";
import type { CameraPreset, InteractiveSessionState, SnapHit } from "../types/blueprint";
import { disposeObject } from "./constants";
import { cplanePointToWorld, cplaneZAxis, effectiveCPlaneForPane, projectToCPlane } from "./cplane";
import { computeInteractivePoint as computeInteractivePointCore, pointerOrtho } from "./osnap";
import { pickFacePlane } from "./pickFacePlane";
import type { SnapCandidate, SnapSegment } from "./osnap";
import { queryViewportOsnap } from "./viewportOsnapQuery";
import type { PointerPorts } from "./viewportPointerPorts";

const pointDistance=(a:Pt,b:Pt)=>Math.hypot(a[0]-b[0],a[1]-b[1],a[2]-b[2]);
const visualInferenceByModifiers=new WeakMap<object,ReturnType<typeof createVisualLineInference>>();

type QueryPorts = Pick<PointerPorts,
  "panesRef" | "callbacksRef" | "ndcForClient" | "cplaneRef" | "aidsRef" | "lastCursorRef" | "optionsRef" |
  "layoutRef" | "canvasWrapRef" | "snapCandidatesRef" | "snapSegmentsRef" | "sessionRef" |
  "clippingPlaneRef" | "clippingSectionsRef" | "referenceInputs" | "lockedCurveRef" |
  "passesSelectionFilter" | "selectionFilterRef" | "displayModeRef" | "recordsRef" | "containerSize" |
  "paneRectForPreset" | "curveRecordsRef" | "modelRayAt" | "interactionProfileRef" | "meshesDataRef" |
  "lockedRef" | "axisLock" | "setAxisEndOn" | "pencilReference" | "paneAtClient" | "smartTrack" |
  "tracePlaneRef" | "packedProofRead" | "packedProofScope" | "packedMixedSource" | "packedMixedHeld" |
  "packedProofHeld" | "pointerLanguage" | "lastHoverPickRef" | "previewGroupRef" | "pickCameraKey" | "kernelDisplayRef"
>;

/** Resolve pencil, object, grid, packed-CAD and plane input against the live pane and document. */
export function createViewportPointResolver({
  panesRef, callbacksRef, ndcForClient, cplaneRef, aidsRef, lastCursorRef, optionsRef, layoutRef,
  canvasWrapRef, snapCandidatesRef, snapSegmentsRef, sessionRef, clippingPlaneRef,
  clippingSectionsRef, referenceInputs, lockedCurveRef, passesSelectionFilter, selectionFilterRef,
  displayModeRef, recordsRef, containerSize, paneRectForPreset, curveRecordsRef, modelRayAt,
  interactionProfileRef, meshesDataRef, lockedRef, axisLock, setAxisEndOn, pencilReference,
  paneAtClient, smartTrack, tracePlaneRef, packedProofRead, packedProofScope, packedMixedSource,
  packedMixedHeld, packedProofHeld, pointerLanguage, lastHoverPickRef, previewGroupRef, pickCameraKey, kernelDisplayRef, rhinoModifiers,
}: QueryPorts & { rhinoModifiers: {alt:boolean; direction:ReturnType<typeof createRhinoDirectionLock>} }) {
  const elevator = createRhinoElevatorLock();
  const osnapSuspended=()=>rhinoOsnapSuspended(interactionProfileRef.current,rhinoModifiers.alt);
  function directionScope(preset:CameraPreset){
    const session=sessionRef.current;
    return interactionProfileRef.current==="rhino"&&session ? {
      session,pane:preset,plane:cplaneRef.current,revision:referenceInputs.current.documentRevision??0,layout:layoutRef.current,
    } : undefined;
  }
  const visualInference=visualInferenceByModifiers.get(rhinoModifiers)??createVisualLineInference({
    scope:()=>{const pick=lastHoverPickRef.current;return pick&&pick.cameraKey===pickCameraKey(pick.pane)?directionScope(pick.pane):undefined;},
    schedule:(fn,ms)=>setTimeout(fn,ms),cancel:id=>clearTimeout(id),
    acquired:line=>{drawVisualInference(line,line.reference);lastHoverPickRef.current=null;},
  });
  visualInferenceByModifiers.set(rhinoModifiers,visualInference);
  function elevatorScope(preset:CameraPreset){
    const session=sessionRef.current;
    if(!session)return undefined;
    if(interactionProfileRef.current==="sketchup"&&canToggleSketchCopy(session))return undefined;
    return {
      session,pane:preset,plane:cplaneRef.current,revision:referenceInputs.current.documentRevision??0,layout:layoutRef.current,
    };
  }
  const activeRhinoDirection=(preset:CameraPreset)=>rhinoModifiers.direction.active(directionScope(preset));
  const activeRhinoElevator=(preset:CameraPreset)=>elevator.active(elevatorScope(preset));
  const currentRhinoElevator=()=>elevator.current(elevatorScope);
  function beginRhinoElevator(preset:CameraPreset,base:Pt,temporary=false){
    const ok=elevator.begin(elevatorScope(preset),base,temporary);
    if(ok)lastHoverPickRef.current=null;
    return ok;
  }
  function clearRhinoElevator(){
    const pane=elevator.pane();
    const cleared=elevator.clear();
    if(cleared){
      lastHoverPickRef.current=null;
      if(pane)smartTrack.clearTracking(pane);
    }
    return cleared;
  }
  function commitRhinoElevatorDistance(raw:string,units:MeasurementUnit):boolean{
    const active=currentRhinoElevator();
    if(!active)return false;
    const d=parseModelLength(raw,units);
    if(d===null)return false;
    const pt=active.pointAtOffset(d);
    if(!pt)return false;
    const {session,pane}=active.scope;
    clearRhinoElevator();
    clearPickMarker();
    const source=session.viewportPointFrame
      ? {session,frame:session.viewportPointFrame,generation:viewportInteractionGeneration(),pane}
      : undefined;
    callbacksRef.current.onViewportPickPoint?.(pt,null,undefined,source);
    return true;
  }
  function findSurfaceHit(clientX:number,clientY:number,preset:CameraPreset):[number,number,number]|null{
    if(osnapSuspended())return null;
    const pane=panesRef.current.get(preset),ray=modelRayAt(clientX,clientY,preset);
    if(!pane||!ray)return null;
    const exactHit=kernelDisplayRef.current?.raycastSurfacePointV2(ray,pane.camera)??null;
    const ordinary=recordsRef.current.map(r=>r.object).filter(o=>o.visible);
    let ordHit:{point:[number,number,number];distance:number}|null=null;
    if(ordinary.length){
      const clip=clippingPlaneRef.current;
      const sections=(clippingSectionsRef.current??[]).filter(s=>s.enabled);
      const clipPlanes: THREE.Plane[] = [];
      if(clip?.enabled) clipPlanes.push(makeThreeClippingPlane(clip));
      for(const s of sections){
        const p=clippingSectionPlane(s);
        clipPlanes.push(new THREE.Plane().setFromNormalAndCoplanarPoint(
          new THREE.Vector3(p.normal.x,p.normal.y,p.normal.z).normalize(),
          new THREE.Vector3(p.origin.x,p.origin.y,p.origin.z),
        ));
      }
      const passesClip=(pt:THREE.Vector3)=>{
        const z=pt.clone().project(pane.camera).z;
        if(!Number.isFinite(z)||z<-1||z>1)return false;
        return clipPlanes.every(pl=>pl.distanceToPoint(pt)>=-1e-6);
      };
      const hit=ray.intersectObjects(ordinary,false).find(h=>passesClip(h.point));
      if(hit)ordHit={point:[hit.point.x,hit.point.y,hit.point.z],distance:hit.distance};
    }
    if(exactHit&&ordHit)return exactHit.distance<=ordHit.distance?exactHit.point:ordHit.point;
    return exactHit?.point??ordHit?.point??null;
  }
  function recordRhinoDirectionSample(preset:CameraPreset,clientX:number,clientY:number,shift:boolean):RhinoDirectionSample|undefined{
    const scope=directionScope(preset);
    return scope?{scope,clientX,clientY,shift}:undefined;
  }
  function toggleRhinoDirection(sample:RhinoDirectionSample){
    const pane=sample.scope.pane,scope=directionScope(pane);
    if(!scope||paneAtClient(sample.clientX,sample.clientY)!==pane)return false;
    const point=resolveRhinoDirectionSample(sample,scope,({clientX,clientY,shift})=>{
      const constrain=scope.session.exactCurveConstruction?.constrainPoint;
      const resolved=computeInteractivePoint(clientX,clientY,pane,constrain?false:shift);
      return resolved && constrain ? constrain(resolved.point,shift) : resolved?.point;
    });
    return point?rhinoModifiers.direction.toggle(scope,point):false;
  }
  function setRhinoAlt(held:boolean){
    if(rhinoModifiers.alt===held)return false;
    rhinoModifiers.alt=held;
    lastHoverPickRef.current=null;
    smartTrack.clearCandidate();
    return true;
  }
  function emitCursorMove(clientX: number, clientY: number, preset: CameraPreset) {
    const pane = panesRef.current.get(preset);
    const cb = callbacksRef.current.onCursorMove;
    if (!pane || !cb) return;
    const ndc = ndcForClient(clientX, clientY, preset);
    if (!ndc) return;
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, pane.camera);
    const hit = new THREE.Vector3();
    /* Intersect the pick ray with the active CPlane (not just world Z=0). */
    const cp = effectiveCPlaneForPane(cplaneRef.current, preset);
    const cpNormal = cplaneZAxis(cp);
    const plane = new THREE.Plane(
      new THREE.Vector3(cpNormal[0], cpNormal[1], cpNormal[2]),
      -(cpNormal[0] * cp.origin[0] + cpNormal[1] * cp.origin[1] + cpNormal[2] * cp.origin[2]),
    );
    // Both vectors are unit length. An edge-on CPlane has no unique cursor
    // hit; camera roundoff must not turn it into a distant coordinate.
    if (Math.abs(ray.ray.direction.dot(plane.normal)) <= 1e-12) return;
    if (!ray.ray.intersectPlane(plane, hit)) return;
    let { x, y, z } = hit;
    const a = aidsRef.current;
    if (a.gridSnap && a.gridSnapStep > 0) {
      const local = projectToCPlane(cp, [x, y, z]);
      const su = Math.round(local.u / a.gridSnapStep) * a.gridSnapStep;
      const sv = Math.round(local.v / a.gridSnapStep) * a.gridSnapStep;
      [x, y, z] = cplanePointToWorld(cp, su, sv);
    }
    const key = `${x.toFixed(3)},${y.toFixed(3)},${z.toFixed(3)}`;
    const now = performance.now();
    if (key === lastCursorRef.current.key) return;
    if (now - lastCursorRef.current.time < 16) return; /* clean throttle */
    lastCursorRef.current = { time: now, key };
    cb([x, y, z]);
  }
  /* ---------------------------------------------------------------- */
  /* Interactive Osnap + Ortho + height picking (solvers: viewport/osnap) */
  /* ---------------------------------------------------------------- */
  function findOsnapHit(clientX: number, clientY: number, preset: CameraPreset,
    facePoints?: SnapCandidate[], certify = false): SnapHit | null {
    if(osnapSuspended())return null;
    const hit=queryViewportOsnap(clientX, clientY, preset, {
      aids: aidsRef.current, options: optionsRef.current, layout: layoutRef.current,
      panes: panesRef.current, canvasWrapEl: canvasWrapRef.current,paneRectForPreset,
      candidates: snapCandidatesRef.current, segments: snapSegmentsRef.current,
      acceptCandidate: candidate=>!candidate.nativeTopology||visibleNativeSnapPoint(candidate.point,preset),
      pickedPoints: sessionRef.current?.pickedPoints,
      commandName: sessionRef.current?.commandName,
      copySession: sessionRef.current,
      copyOccurrence: (view,id)=>kernelDisplayRef.current?.pencilSnaps(view,id),
    }, facePoints, certify ? (segment, point, t) => certifyPencilEdge(segment, point, t, preset) : undefined);
    return hit && sessionRef.current?.exactPencilReset && !visiblePencilPoint(hit.point,preset) ? null : hit;
  }

  type InteractivePoint = {point:[number,number,number]; snap:SnapHit|null; gridAdjusted?:true; pencilAxis?:WorldAxis; visualInference?:VisualInferenceLine;
    pencilReference?: NonNullable<ReturnType<typeof inferPencilReference>>};
  function pencilReferenceClipped() {
    // Raycaster does not apply renderer planes; named sections still cut
    // geometry even when the separate legacy ClippingPlane is disabled.
    return clippingPlaneRef.current?.enabled || clippingSectionsRef.current?.some(section => section.enabled);
  }
  function livePencilEdge(id: string, source?: object, renderIndex?: number): PencilReferenceEdge | null {
    if(sessionRef.current?.exactPencilReset && source)
      return resolvePencilReference(snapSegmentsRef.current,id,source);
    const {standaloneScene,extraCurves,generatedCurves,hiddenCurveIds} = referenceInputs.current;
    if (!standaloneScene || hiddenCurveIds.includes(id) || lockedCurveRef.current.includes(id) ||
        pencilReferenceClipped() || !passesSelectionFilter("curve",selectionFilterRef.current)) return null;
    const line = findPencilAuthoredOccurrence(generatedCurves ?? [],extraCurves,id,renderIndex);
    if (!line || (source && line !== source) || line.kind !== "Line" || line.closed ||
        line.bakeSource || line.points.length !== 2) return null;
    const xyz = (p:typeof line.points[number]): [number,number,number] => [p.x,p.y,p.z];
    return {source:line,a:xyz(line.points[0]!),b:xyz(line.points[1]!)};
  }
  function certifyPencilEdge(segment:SnapSegment, point:Pt, t:number, preset:CameraPreset) {
    const {curve,curveIndex,segmentIndex}=segment;
    if (!curve?.id || curveIndex===undefined || segmentIndex!==0 || !(t>0 && t<1) ||
        displayModeRef.current!=="shaded" || !livePencilEdge(curve.id,curve,curveIndex)) return undefined;
    const pane=panesRef.current.get(preset);
    if (!pane) return undefined;
    const camera=pane.camera, target=new THREE.Vector3(...point), ndc=target.clone().project(camera);
    if (![ndc.x,ndc.y,ndc.z].every(Number.isFinite) || Math.abs(ndc.x)>1 || Math.abs(ndc.y)>1 || Math.abs(ndc.z)>1)
      return undefined;
    const ray=new THREE.Raycaster();
    ray.setFromCamera(new THREE.Vector2(ndc.x,ndc.y),camera);
    const depth=target.clone().sub(ray.ray.origin).dot(ray.ray.direction);
    const near=new THREE.Vector3(ndc.x,ndc.y,-1).unproject(camera).sub(ray.ray.origin).dot(ray.ray.direction);
    const epsilon=Math.min(1e-3,Math.max(1e-6,Math.abs(depth)*1e-8));
    if (!Number.isFinite(depth) || !Number.isFinite(near) || !(depth>near)) return undefined;
    ray.near=Math.max(0,near);
    ray.far=depth+epsilon;
    if (ray.intersectObjects(recordsRef.current.map(r=>r.object).filter(o=>o.visible),false)
      .some(hit=>hit.distance<=depth+epsilon)) return undefined;
    const {w,h}=containerSize();
    const {width,height}=paneRectForPreset(preset,w,h);
    // Use the renderer's actual registered straight lines, not a coordinate-only ID
    // search. Filter Three's coarse world threshold back to one displayed pixel.
    ray.params.Line.threshold=camera instanceof THREE.PerspectiveCamera
      ? 3*depth/(camera.projectionMatrix.elements[5]!*height)
      : 3/(camera.projectionMatrix.elements[5]!*height);
    let own=false;
    for (const hit of ray.intersectObjects(curveRecordsRef.current.map(r=>r.object).filter(o=>o.visible),false)) {
      const p=hit.point.clone().project(camera);
      if (Math.abs(p.z)>1 || Math.hypot((p.x-ndc.x)*width*.5,(p.y-ndc.y)*height*.5)>1)
        continue;
      if (hit.object.userData.curveIndex!==curveIndex || hit.object.userData.curveId!==curve.id) return undefined;
      if (Math.abs(hit.distance-depth)<=epsilon) own=true;
    }
    return own ? {curve,segmentIndex,point:[...point] as Pt} : undefined;
  }
  function referencePointer(clientX:number,clientY:number,preset:CameraPreset) {
    const pane=panesRef.current.get(preset), cursor=ndcForClient(clientX,clientY,preset);
    const ray=cursor && modelRayAt(clientX,clientY,preset);
    if (!pane || !cursor || !ray) return null;
    const {w,h}=containerSize();
    return {cursor,ray:ray.ray,camera:pane.camera,size:paneRectForPreset(preset,w,h)};
  }
  function visibleNativeSnapPoint(point:Pt,preset:CameraPreset){
    const p=new THREE.Vector3(...point),clip=clippingPlaneRef.current;
    if(clip?.enabled&&makeThreeClippingPlane(clip).distanceToPoint(p)<-1e-6)return false;
    for(const section of clippingSectionsRef.current??[]){
      if(!section.enabled)continue;
      const pl=clippingSectionPlane(section);
      const normal=new THREE.Vector3(pl.normal.x,pl.normal.y,pl.normal.z);
      if(normal.dot(p.clone().sub(new THREE.Vector3(pl.origin.x,pl.origin.y,pl.origin.z)))<-1e-6)return false;
    }
    return visiblePencilPoint(point,preset);
  }
  function visiblePencilPoint(point:Pt,preset:CameraPreset){
    const pane=panesRef.current.get(preset);
    if(!pane)return false;
    if(displayModeRef.current==="wireframe"||displayModeRef.current==="xray")return true;
    const target=new THREE.Vector3(...point);
    const screen=target.clone().project(pane.camera);
    const ray=new THREE.Raycaster();
    ray.setFromCamera(new THREE.Vector2(screen.x,screen.y),pane.camera);
    const front=kernelDisplayRef.current?.raycastSurfacePointV2(ray,pane.camera);
    return !front || front.distance+1e-6>=target.distanceTo(ray.ray.origin);
  }
  function pencilDonors(x:number,y:number,preset:CameraPreset){
    const pointer=referencePointer(x,y,preset);
    return pointer?pickPencilReferences(snapSegmentsRef.current,pointer,p=>visiblePencilPoint(p,preset)):[];
  }
  function referenceScope(session: InteractiveSessionState, preset:CameraPreset) {
    const view=panesRef.current.get(preset)?.camera;
    return view && {session,view,revision:referenceInputs.current.documentRevision ?? 0};
  }
  function isSketchPencilSession(session: InteractiveSessionState | null | undefined) {
    return interactionProfileRef.current === "sketchup" && session?.commandName === "Line" && canLockAxis(session);
  }

  function computeInteractivePoint(
    clientX: number,
    clientY: number,
    preset: CameraPreset,
    shiftKey: boolean,
    capturePencilEdge = false,
    commitPackedPick = false,
  ): InteractivePoint | null {
    const session = sessionRef.current;
    if(!shiftKey)visualInference.releaseShift();
    if (session?.facePlane) {
      // This lock replaces the working plane for this command only. Never
      // project SmartTrack/Grid or a scene-wide snap onto the selected wall.
      const lock = session.facePlane;
      const pane = panesRef.current.get(preset), ndc = ndcForClient(clientX,clientY,preset);
      if (!pane || !ndc || meshesDataRef.current.get(lock.source.id) !== lock.source ||
          lockedRef.current.includes(lock.source.id) || clippingPlaneRef.current?.enabled) return null;
      return pickFacePlane(lock,pane.camera,ndc,recordsRef.current.map(r => r.object).filter(o => o.visible),
        points => findOsnapHit(clientX,clientY,preset,points),session.pickedPoints,pointerOrtho(aidsRef.current.ortho,shiftKey));
    }
    // Explicit axis inference outranks drawing aids. A projected point is
    // not the original object snap, so never attach a misleading snap label.
    const lock = axisLock.current;
    if (lock && session === lock.session) {
      if (lock.source === "reference") {
        const point = lock.resolve(clientX,clientY,preset);
        setAxisEndOn(!point);
        return point ? {point,snap:null} : null;
      }
      const ray = modelRayAt(clientX, clientY, preset);
      const base = session.pickedPoints[session.pickedPoints.length - 1]!;
      const projected = ray && worldAxisPoint(base, lock.axis, ray.ray);
      const point = projected && lock.source === "shift" && aidsRef.current.gridSnap
        ? pencilAxisGridPoint(base,lock.axis,projected,aidsRef.current.gridSnapStep) : projected;
      const camera = panesRef.current.get(preset)?.camera;
      const visible = point && (!isSketchPencilSession(session) || (camera && visibleSketchAxisPoint(point,camera)));
      setAxisEndOn(!visible);
      return visible && point ? { point, snap: null } : null;
    }
    const elev = activeRhinoElevator(preset);
    if (elev) {
      const ray = modelRayAt(clientX, clientY, preset);
      if (!ray) return null;
      const snap = findOsnapHit(clientX, clientY, preset);
      const gridStep = aidsRef.current.gridSnap ? aidsRef.current.gridSnapStep : 0;
      const units = optionsRef.current?.units ?? "m";
      if (snap) {
        const point = elev.resolve(ray.ray, gridStep, snap.point);
        if (!point) return null;
        if (snap.kind !== "Grid") smartTrack.noteCandidate(snap);
        const delta = (point[0] - elev.base[0]) * elev.axis[0] + (point[1] - elev.base[1]) * elev.axis[1] + (point[2] - elev.base[2]) * elev.axis[2];
        smartTrack.showElevatorHud(delta, preset, pointerLanguage.current, units, snap.kind);
        return { point, snap: { ...snap, point, sourcePoint: snap.point } };
      }
      const freePoint = elev.resolve(ray.ray, gridStep);
      if (!freePoint) return null;
      const aligned = smartTrack.alignElevation(elev.base, elev.axis, freePoint, preset, pointerLanguage.current, units);
      if (aligned) return { point: aligned.point, snap: null };
      const delta = (freePoint[0] - elev.base[0]) * elev.axis[0] + (freePoint[1] - elev.base[1]) * elev.axis[1] + (freePoint[2] - elev.base[2]) * elev.axis[2];
      smartTrack.showElevatorHud(delta, preset, pointerLanguage.current, units);
      return { point: freePoint, snap: null };
    }
    const pencil = isSketchPencilSession(session);
    if(!activeRhinoDirection(preset)&&!osnapSuspended()){
      const ray=modelRayAt(clientX,clientY,preset);
      if(ray){
        const scope=directionScope(preset),base=session?.pickedPoints[session.pickedPoints.length-1];
        const inferred=visualInference.resolve(scope,shiftKey,ray.ray,()=>{
          const donors=base?straightEndpointDirections(snapSegmentsRef.current,base):[];
          if(session?.commandName==="Polyline"&&session.pickedPoints.length>1)donors.push(session.pickedPoints[session.pickedPoints.length-2]);
          return donors;
        });
        if(inferred){
          smartTrack.clearTracking(preset);
          if(!inferred.point)return null;
          return {point:inferred.point,snap:null,visualInference:inferred.line};
        }
      }
    }else visualInference.cancelPending();
    const autoAxis = (fallback: InteractivePoint | null): InteractivePoint | null => {
      // Real object snaps and explicit Ortho still win. Grid Snap spaces the
      // inferred distance without outranking a sketch axis.
      const aids = aidsRef.current;
      if (!session || !pencil || aids.ortho || (fallback?.snap && fallback.snap.kind !== "Grid")) return fallback;
      const donor = pencilReference.current;
      const pointer = donor?.session === session && donor.pane === preset && referencePointer(clientX,clientY,preset);
      const scope = pointer && referenceScope(session,preset);
      if (donor && pointer && scope && paneAtClient(clientX,clientY) === preset) {
        const edge = livePencilEdge(donor.id,donor.edge.source);
        const anchor = session.pickedPoints[session.pickedPoints.length-1]!;
        const relation = edge && inferPencilReference(anchor,cplaneZAxis(cplaneRef.current),[edge],scope,pointer);
        if (relation && edge) {
          const hit = pointOnPencilReference(relation,edge,scope,pointer,aids.gridSnap ? aids.gridSnapStep : 0);
          return hit && {...hit,snap:null,pencilReference:relation};
        }
      }
      const pane = panesRef.current.get(preset), ndc = ndcForClient(clientX,clientY,preset);
      const ray = ndc && modelRayAt(clientX,clientY,preset);
      if (!pane || !ndc || !ray) return fallback;
      const {w,h} = containerSize();
      const anchor = session.pickedPoints[session.pickedPoints.length-1]!;
      const candidate = inferSketchPencilAxis(anchor,ndc,ray.ray,pane.camera,paneRectForPreset(preset,w,h));
      if (!candidate) return fallback;
      const point = aids.gridSnap ? pencilAxisGridPoint(anchor,candidate.axis,candidate.point,aids.gridSnapStep)
        : candidate.point;
      if (fallback?.snap?.kind === "Grid") {
        smartTrack.clearCandidate();
      }
      return point && visibleSketchAxisPoint(point,pane.camera) ? {point,snap:null,pencilAxis:candidate.axis} : null;
    };
    const cp = effectiveCPlaneForPane(cplaneRef.current, preset);
    const n = cplaneZAxis(cp);
    const axis = preset === "top" ? 2 : preset === "front" ? 1 : preset === "right" ? 0 : null;
    const referenceFixedCoordinate = tracePlaneRef.current === preset && axis !== null && Math.abs(n[axis]) > 0.999999
      ? cp.origin[axis] : undefined;
    // In Pencil mode Shift holds an acquired inference, not Rhino temporary Ortho.
    const context = {
      referenceFixedCoordinate, cplane: cp,
      session: sessionRef.current,
      panes: panesRef.current,
      aids: aidsRef.current,
      options: optionsRef.current,
      layout: layoutRef.current,
      canvasWrapEl: canvasWrapRef.current,paneRectForPreset,
      ndcForClient,
      findOsnapHit: capturePencilEdge && interactionProfileRef.current === "sketchup" && session?.commandName === "Line"
        ? (x:number,y:number,pane:CameraPreset)=>findOsnapHit(x,y,pane,undefined,true) : findOsnapHit,
      findSurfaceHit,
    };
    let core:ReturnType<typeof computeInteractivePointCore>;
    const packedLease=packedProofRead.current?.();
    const packedScope=packedProofScope.current;
    if((packedLease||packedMixedSource.current)&&packedScope.enabled&&packedScope.osnapEnabled&&preset==="top"&&
        layoutRef.current==="single"&&interactionProfileRef.current==="rhino"&&!pencilReferenceClipped()&&
        tracePlaneRef.current===undefined&&session?.commandName==="Line"){
      const route=packedMixedSource.current
        ? packedMixedHeld.current?.route("1",{...packedScope,command:"Line",gridSnap:aidsRef.current.gridSnap})
        : packedProofHeld.current?.route(packedScope);
      if(!packedLease||!route||route.route==="blocked"||route.route==="waiting"||
          (packedMixedSource.current&&route.route==="legacy"))core=null;
      else if(route.route==="packed"&&!osnapSuspended()){
        const proof=route.receiver.query(packedLease,context,clientX,clientY,preset,shiftKey);
        // An indexed miss is proven; pending/expired snapshots are not
        // allowed to turn into an ordinary free CPlane click.
        core=proof.state!=="ready" ? null : commitPackedPick&&proof.evidence.raw
          ? route.receiver.authorize(proof.evidence,packedLease,session) : proof.evidence.landed;
      }else core=computeInteractivePointCore(clientX,clientY,preset,pencil?false:shiftKey,context);
    }else core=computeInteractivePointCore(clientX,clientY,preset,pencil?false:shiftKey,context);
    if (!core) {
      smartTrack.clearTracking(preset);
      return autoAxis(null);
    }
    const direction=activeRhinoDirection(preset);
    if(direction){
      smartTrack.clearTracking(preset);
      const point=direction.project(core.point);
      return point?{point,snap:null}:null;
    }
    const acceptsGuide = session?.exactPencilReset ? (point:Pt) => {
      const pane=panesRef.current.get(preset),cursor=ndcForClient(clientX,clientY,preset);
      const {w,h}=containerSize();
      return !!pane && !!cursor && pencilGuideInRange(point,cursor,pane.camera,paneRectForPreset(preset,w,h));
    } : undefined;
    return smartTrack.guide(core, preset, cp, effectiveCPlaneForPane(cp, preset), pointerLanguage.current, optionsRef.current, acceptsGuide) ?? autoAxis(core);
  }
  /* ---------------------------------------------------------------- */
  /* 3D pick-point marker (dot + drop-line to z = 0) + zero-drift cache */
  /* ---------------------------------------------------------------- */
  function clearPickMarker() {
    visualInference.cancelPending();
    lastHoverPickRef.current = null;
    const group = previewGroupRef.current;
    if (!group) return;
    for (const child of [...group.children]) {
      if (child.name.startsWith("pick_point_")) {
        group.remove(child);
        disposeObject(child);
      }
    }
  }

  function drawVisualInference(line:VisualInferenceLine,point:Pt) {
    const group=previewGroupRef.current;if(!group)return;
    for(const child of [...group.children])if(child.name.startsWith("pick_point_visual_inference")){
      group.remove(child);disposeObject(child);
    }
    const len=pointDistance(line.origin,point);
    smartTrack.showVisualLineHud(len,line.kind,pointerLanguage.current,optionsRef.current?.units??"m");
    const anchor=new THREE.Mesh(new THREE.SphereGeometry(1,16,12),new THREE.MeshBasicMaterial({color:0x22d3ee,depthTest:false}));
    anchor.position.set(...(line.kind==="hover"?line.reference:line.origin));
    const pane=lastHoverPickRef.current?.pane;
    const camera=pane&&panesRef.current.get(pane)?.camera;
    anchor.scale.setScalar(THREE.MathUtils.clamp((camera?.position.distanceTo(anchor.position)??len)*0.014,0.12,2.2));
    anchor.name="pick_point_visual_inference_anchor";anchor.renderOrder=23;group.add(anchor);
    if(len<=1e-9)return;
    const geo=new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(...line.origin),new THREE.Vector3(...point)]);
    const guide=new THREE.Line(geo,new THREE.LineDashedMaterial({color:0xffd84d,depthTest:false,dashSize:len/18,gapSize:len/36}));
    guide.name="pick_point_visual_inference_line";guide.renderOrder=22;guide.computeLineDistances();group.add(guide);
  }

  function clearVisualInference(){
    const had=visualInference.clear(),group=previewGroupRef.current;
    if(group)for(const child of [...group.children])if(child.name.startsWith("pick_point_visual_inference")){
      group.remove(child);disposeObject(child);
    }
    if(had){lastHoverPickRef.current=null;smartTrack.hideHud();}
  }

  function renderPickMarker(
    point: [number, number, number],
    snap: SnapHit | null,
    preset: CameraPreset,
    pencilAxis?: WorldAxis,
    magenta = false,
    inElevator = false,
  ) {
    const group = previewGroupRef.current;
    if (!group) return;
    let dot: THREE.Mesh<THREE.SphereGeometry,THREE.MeshBasicMaterial> | undefined;
    for (const child of [...group.children]) {
      if (child.name === "pick_point_dot") dot = child as NonNullable<typeof dot>;
      else if (child.name.startsWith("pick_point_")) {
        group.remove(child);
        disposeObject(child);
      }
    }
    const pointVec = new THREE.Vector3(point[0], point[1], point[2]);
    const pane = panesRef.current.get(preset);
    const camDist = pane ? pane.camera.position.distanceTo(pointVec) : 100;
    const radius = THREE.MathUtils.clamp(camDist * 0.014, 0.12, 2.2);
    if (!dot) {
      dot = new THREE.Mesh(new THREE.SphereGeometry(1,20,14),
        new THREE.MeshBasicMaterial({transparent:true,opacity:0.98,depthTest:false}));
      dot.name = "pick_point_dot";
      dot.renderOrder = 20;
      group.add(dot);
    }
    dot.material.color.setHex(magenta ? PENCIL_REFERENCE_COLOR : pencilAxis !== undefined ? PENCIL_AXIS_COLORS[pencilAxis] : snap ? 0xffd84d : 0x5eead4);
    dot.scale.setScalar(radius);
    dot.position.copy(pointVec);

    if (!inElevator && !magenta && pencilAxis !== 2 && Math.abs(pointVec.z) > 1e-4) {
      const ground = new THREE.Vector3(pointVec.x, pointVec.y, 0);
      const dash = THREE.MathUtils.clamp(camDist * 0.03, 0.2, 1.5);
      const dropGeo = new THREE.BufferGeometry().setFromPoints([pointVec.clone(), ground]);
      const drop = new THREE.Line(
        dropGeo,
        new THREE.LineDashedMaterial({
          color: 0xf5b93d,
          dashSize: dash,
          gapSize: dash * 0.62,
          transparent: true,
          opacity: 0.9,
          depthTest: false,
        }),
      );
      drop.name = "pick_point_drop_line";
      drop.renderOrder = 19;
      drop.computeLineDistances();
      group.add(drop);

      const groundDot = new THREE.Mesh(
        new THREE.SphereGeometry(radius * 0.55, 16, 12),
        new THREE.MeshBasicMaterial({
          color: 0xf5b93d,
          transparent: true,
          opacity: 0.85,
          depthTest: false,
        }),
      );
      groundDot.name = "pick_point_ground_dot";
      groundDot.position.copy(ground);
      groundDot.renderOrder = 19;
      group.add(groundDot);
    }
  }

  function cacheHoverPick(
    computed: InteractivePoint,
    clientX: number,
    clientY: number,
    preset: CameraPreset,
    shiftKey: boolean,
  ) {
    const entry = {
      cameraKey: pickCameraKey(preset), shiftKey, cplane: cplaneRef.current,
      session: sessionRef.current, aids: aidsRef.current,
      point: [computed.point[0], computed.point[1], computed.point[2]] as [number, number, number],
      snap: computed.snap,
      gridAdjusted: computed.gridAdjusted, osnapSuspended:osnapSuspended(), documentRevision:referenceInputs.current.documentRevision??0,
      clientX,
      clientY,
      pane: preset,
      stepIndex: sessionRef.current?.stepIndex ?? -1,
    };
    lastHoverPickRef.current = entry;
    const pencilAxis = isSketchPencilSession(sessionRef.current)
      ? computed.pencilAxis ?? axisLock.current?.axis : undefined;
    const elev=activeRhinoElevator(preset);
    renderPickMarker(entry.point, entry.snap, preset, pencilAxis,
      !!computed.pencilReference || axisLock.current?.source === "reference", !!elev);
    const direction=activeRhinoDirection(preset);
    if(computed.visualInference)drawVisualInference(computed.visualInference,entry.point);
    if(!direction&&!elev&&!computed.visualInference&&!osnapSuspended())visualInference.observe(directionScope(preset),computed.snap);
    else visualInference.cancelPending();
    if(direction&&previewGroupRef.current){
      const len=pointDistance(entry.point,direction.origin);
      if(len>1e-9){
        const geo=new THREE.BufferGeometry().setFromPoints([
          new THREE.Vector3(...direction.origin),new THREE.Vector3(...entry.point),
        ]);
        const guide=new THREE.Line(geo,new THREE.LineDashedMaterial({
          color:0x67e8f9,depthTest:false,dashSize:len/18,gapSize:len/36,
        }));
        guide.name="pick_point_rhino_direction";guide.renderOrder=21;guide.computeLineDistances();
        previewGroupRef.current.add(guide);
      }
    }
    if(elev&&previewGroupRef.current){
      const len=pointDistance(entry.point,elev.base);
      const baseSphere=new THREE.Mesh(
        new THREE.SphereGeometry(0.14,12,10),
        new THREE.MeshBasicMaterial({color:0x38bdf8,transparent:true,opacity:0.9,depthTest:false}),
      );
      baseSphere.name="pick_point_rhino_elevator_base";
      baseSphere.position.set(elev.base[0],elev.base[1],elev.base[2]);
      baseSphere.renderOrder=21;
      previewGroupRef.current.add(baseSphere);
      if(len>1e-9){
        const geo=new THREE.BufferGeometry().setFromPoints([
          new THREE.Vector3(...elev.base),new THREE.Vector3(...entry.point),
        ]);
        const guide=new THREE.Line(geo,new THREE.LineDashedMaterial({
          color:0x38bdf8,depthTest:false,dashSize:Math.max(0.15,len/14),gapSize:Math.max(0.08,len/28),
        }));
        guide.name="pick_point_rhino_elevator";guide.renderOrder=21;guide.computeLineDistances();
        previewGroupRef.current.add(guide);
      }
      if(entry.snap?.sourcePoint&&pointDistance(entry.snap.sourcePoint,entry.point)>1e-4){
        const tLen=pointDistance(entry.snap.sourcePoint,entry.point);
        const tGeo=new THREE.BufferGeometry().setFromPoints([
          new THREE.Vector3(...entry.snap.sourcePoint),new THREE.Vector3(...entry.point),
        ]);
        const tGuide=new THREE.Line(tGeo,new THREE.LineDashedMaterial({
          color:0x22d3ee,depthTest:false,dashSize:Math.max(0.15,tLen/14),gapSize:Math.max(0.08,tLen/28),
        }));
        tGuide.name="pick_point_rhino_elevator_transfer";tGuide.renderOrder=21;tGuide.computeLineDistances();
        previewGroupRef.current.add(tGuide);
      }
    }
  }
  return {
    pencilDonors, referenceScope, isSketchPencilSession, pencilReferenceClipped, referencePointer, livePencilEdge,
    clearPickMarker, computeInteractivePoint, cacheHoverPick, emitCursorMove,
    osnapSuspended,setRhinoAlt,recordRhinoDirectionSample,toggleRhinoDirection,activeRhinoDirection,clearVisualInference,clearRhinoDirection:()=>{clearVisualInference();return rhinoModifiers.direction.clear();},
    activeRhinoElevator,beginRhinoElevator,clearRhinoElevator,commitRhinoElevatorDistance,hasActiveRhinoElevator:()=>!!currentRhinoElevator(),
  };
}
