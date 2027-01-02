import {syncExactCopyGhostPreview} from "./exactCopyGhostPreview";
import {registerCurvePickIndex} from "./curvePickSpatialIndex";
import {afterUsableBlueprintFrame,blueprintPreviewDrawReceipt} from "../core/blueprint/blueprintPreviewDraw";
import {IncrementalExactSnapsV2} from "./incrementalExactSnapsV2";
import type {SnapCandidate,SnapSegment} from "./osnap";
/* Pre-seeded verbatim UTF-8 scene-sync helpers from Viewport3D.tsx. */
/* eslint-disable @typescript-eslint/no-explicit-any */
import * as THREE from "three";
import { Line2 } from "three/examples/jsm/lines/Line2.js";
import { LineGeometry } from "three/examples/jsm/lines/LineGeometry.js";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import { LineSegments2 } from "three/examples/jsm/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/examples/jsm/lines/LineSegmentsGeometry.js";
import type { CurveData, TriMeshData } from "../types/blueprint";
import {createStyledTextPreview} from "./drafting";
import { CONCEPT_SKY, disposeObject, finiteOr, parseColorSafe } from "./constants";
import { PENCIL_REFERENCE_COLOR } from "./sketchPencilReference";
import { PENCIL_AXIS_COLORS } from "./sketchPencilAxis";
import { sunFrustum } from "./sunFrustum";
import { buildSubObjectHighlight } from "./subObject";
import { buildCurveSegments, buildSnapCandidates } from "./osnap";
import { createPackedCadBrowserTransport } from "./packedCadBrowserTransport";
import { createPackedMixedCadBrowserTransport } from "./packedMixedCadBrowserTransport";
import { PackedMixedCadHost } from "./packedMixedCadHost";
import { PackedCadSnapLifecycle } from "./packedCadSnapLifecycle";
import type { PackedSnapLease } from "./packedEndMidSnap";
import { buildSceneMesh, type MeshRecord } from "./materials";
import { buildEditContextBox } from "./editIsolationStyle";
import type { CurveRecord } from "./materials";
import type { CurveDisplayInput } from "./curveDisplayPrefix";
import { certifyIdleCurveIds } from "./idleCurveSelection";
import { perspectiveCadBatch } from "./perspectiveCadCurveBatch";
import { buildSceneLightsGroup } from "./lights";
import { buildCurvatureGraphOverlay, buildDirOverlay, buildNakedEdgeOverlay } from "./analysisModes";
import { sketchUpTrayBackground } from "./sketchUpTrayAppearance";
import type { PhysicalEdgePick } from "./marqueeSelect";
import { buildClippingPlaneGizmo, buildControlPointOverlay } from "./controlPoints";
import { clippingSectionFrameCorners } from "./clippingSectionFrame";
import { createDenseOrbitPass } from "./denseOrbit";
import { createPreviewOrbitPass } from "./previewOrbitPass";
import { syncBlueprintVisualOverlay } from "./blueprintVisualOverlay";
import { blueprintOpaquePreviewBatch } from "./blueprintOpaquePreviewBatch";
import { blueprintPreviewResident } from "./blueprintPreviewResident";
export type ViewportSceneSyncContext = Record<string, any>;

export function syncModelGeometry(ctx: ViewportSceneSyncContext): void {
  const { CAD_DISPLAY_PILOT, cadPilotByRenderer, applyClippingToModel, exactMeshPass, denseOrbit, previewOrbit, curveDisplay, rectangleHitReceipts, selectionUpdater, standaloneScene, sunOrbitModel, cancelFaceDrag, faceMask, modelRef, rendererRef, recordsRef, curveRecordsRef, pickCurvesRef, selectedRef, selectedCurveRef, staticOrbitKey, subObjectDragRef, gumballDraggingRef, gumballSnapshotRef, archPropsMapRef, optionsRef, idleCurveSelectionStamp, idleMeshIds, appliedIdleCurveSelection, result, extraMeshes, extraCurves, hiddenMeshIds, lockedMeshIds, hiddenCurveIds, lockedCurveIds, dimmedMeshIds, dimmedCurveIds = [], hasActiveEditContext = false, displayMode, uvMappings, mappingWidgetVisible, exactOrigins, updateCurveSelection, updateMeshSelection } = ctx;
  const model = modelRef.current;
  if (!model) return;
  syncBlueprintVisualOverlay(model.parent,result?.blueprintVisuals);
  const hidden = new Set(hiddenMeshIds);
  const locked = new Set(lockedMeshIds);
  const hiddenCurves = new Set(hiddenCurveIds);
  const lockedCurves = new Set(lockedCurveIds);
  const dimmed = new Set(dimmedMeshIds);
  const dimmedCurves = new Set(dimmedCurveIds);

  const pilotSlot=CAD_DISPLAY_PILOT&&rendererRef.current?cadPilotByRenderer?.get(rendererRef.current):undefined;
  if(CAD_DISPLAY_PILOT&&pilotSlot){pilotSlot.curveSource=undefined;pilotSlot.pilot?.curves.replace();}
  staticOrbitKey.current = {};
  const edit=subObjectDragRef.current.edit;
  const exactDrag=edit && "release" in edit && edit.isCurrent();
  const exactPass=exactOrigins && standaloneScene && !result?.meshes.length && !result?.curves.length &&
    !extraCurves.length && !faceMask.current && (!gumballDraggingRef.current || exactDrag) && !gumballSnapshotRef.current
    ? exactMeshPass.begin(model) : undefined;
  const meshes: TriMeshData[] = [...(result?.meshes ?? []), ...extraMeshes];
  const curves: CurveData[] = [...(result?.curves ?? []), ...extraCurves];
  const visibleCurves: CurveDisplayInput[] = [];
  curves.forEach((curve, curveIndex) => {
    if (!curve.points || curve.points.length < 2) return;
    const curveId = curve.id || "curve_" + curveIndex;
    if (hiddenCurves.has(curveId)) return;
    const isLockedCurve = lockedCurves.has(curveId);
    visibleCurves.push({
      standalone: !!standaloneScene && extraCurves[curveIndex - (result?.curves.length ?? 0)] === curve,
      curve,curveIndex,isLockedCurve,dimmed:dimmedCurves.has(curveId),
    });
  });
  const curvePlan = curveDisplay.begin(model,visibleCurves,
    !exactPass && !!standaloneScene && !meshes.length && !result?.curves.length &&
    !faceMask.current && !gumballDraggingRef.current && !gumballSnapshotRef.current);
  const nativePreviewIds=displayMode==="shaded"&&result?.exactBlueprint?.complete
    ? new Set<string>(result.exactBlueprint.visuals?.map((v:{entityId:string})=>v.entityId)) : undefined;
  const resident=blueprintPreviewResident(model);
  if(exactPass)resident.clear();else exactMeshPass.clear();
  const detached=exactPass?[]:model.detachRootsFrom(curvePlan.prefix);
  const residentPass=!exactPass&&(nativePreviewIds?.size||resident.hasRows)?resident.begin(model,detached):undefined;
  if(!residentPass)for(const child of detached)disposeObject(child);
  const records: MeshRecord[] = [];
  const previewFills:(THREE.Mesh|undefined)[]=[];
  let idleIds: Set<string> | undefined = new Set();
  const pass = createPreviewOrbitPass();

  meshes.forEach((mesh, meshIndex) => {
    if (hidden.has(mesh.id)) return;
    const inputs:Parameters<typeof buildSceneMesh>[0]={
        // Exact owner at this index; appended temporary meshes never qualify.
        exactOrigin: exactOrigins?.get(mesh.id),
        standalone: standaloneScene?.[meshIndex - (result?.meshes.length ?? 0)] === mesh,
        model,
        mesh,
        meshIndex,
        displayMode,
        isLocked: locked.has(mesh.id),
        isSelected: false,
        dimmed: dimmed.has(mesh.id),
        archProps: archPropsMapRef.current?.[mesh.id],
        displayOverrides: optionsRef.current?.displayOverrides,
        uvMapping: uvMappings?.[mesh.id],
        mappingWidgetVisible,
    };
    const certified=!!nativePreviewIds&&result?.meshes[meshIndex]===mesh&&nativePreviewIds.has(mesh.id);
    records.push(exactPass?exactPass.build(inputs):residentPass?residentPass.build(inputs,certified):buildSceneMesh(inputs));
    // Detached native Blueprint previews are intentionally locked to CAD
    // selection. Draw batching borrows their already-styled fills, not pick authority.
    if(nativePreviewIds)previewFills.push(result?.meshes[meshIndex]===mesh&&nativePreviewIds.has(mesh.id)&&
      !dimmed.has(mesh.id)?records[records.length-1].object:undefined);
    // Bind render identity at construction, even before opt-in. The front probe
    // still authorizes a click only while the feature is enabled.
    rectangleHitReceipts.current.bind(records[records.length-1].object,mesh);
    // Classify once during rebuild, never scan the model from RAF.
    if (idleIds) {
      if (!records[records.length - 1].orbitEdge || idleIds.has(mesh.id)) idleIds = undefined;
      else idleIds.add(mesh.id);
    }
    if (displayMode === "shaded" && result?.meshes[meshIndex] === mesh &&
        !locked.has(mesh.id) && !dimmed.has(mesh.id)) {
      pass.track(mesh, records[records.length - 1].object.material, archPropsMapRef.current?.[mesh.id]);
    }
  });
  exactPass?.finish();
  residentPass?.finish();
  blueprintOpaquePreviewBatch(model).replace(previewFills);
  denseOrbit.current = createDenseOrbitPass(records);
  previewOrbit.current = pass;

  const curveRecords = curvePlan.build();
  const perspectiveBatch = perspectiveCadBatch(model);
  perspectiveBatch.replace(curveRecords);
  const pickCurves = curveRecords.filter((record: CurveRecord) => !lockedCurves.has(record.id)).map((record: CurveRecord) => record.object);
  if (hasActiveEditContext && (dimmed.size > 0 || dimmedCurves.size > 0)) {
    const activeBounds = new THREE.Box3();
    for (const rec of records) {
      if (dimmed.has(rec.id)) continue;
      rec.object.updateWorldMatrix(true, false);
      activeBounds.union(rec.box.clone().applyMatrix4(rec.object.matrixWorld));
    }
    for (const rec of curveRecords) {
      if (dimmedCurves.has(rec.id)) continue;
      rec.object.updateWorldMatrix(true, false);
      activeBounds.union(rec.box.clone().applyMatrix4(rec.object.matrixWorld));
    }
    if (!activeBounds.isEmpty()) model.add(buildEditContextBox(activeBounds));
  }

  if (faceMask.current) cancelFaceDrag();
  recordsRef.current = records;
  const idleCurveIds = standaloneScene && !meshes.length && !result?.curves.length &&
    visibleCurves.length === curves.length && curveRecords.length === curves.length
    ? certifyIdleCurveIds(visibleCurves) : undefined;
  idleMeshIds.current = idleIds;
  // Only the simple static model used by the orbit-edge pass is certified:
  // no authored/exact/preview mix, extra lights, anchored or edited meshes.
  sunOrbitModel.current = !!idleIds && !exactOrigins && !result?.meshes.length &&
    !result?.curves.length && !extraCurves.length;
  curveRecordsRef.current = curveRecords;
  pickCurvesRef.current = pickCurves;
  registerCurvePickIndex(pickCurves, pickCurvesRef);
  updateMeshSelection.current = selectionUpdater(records);
  if(CAD_DISPLAY_PILOT&&pilotSlot&&pilotSlot.state!=="retired"&&idleCurveIds&&idleCurveIds.size>=512&&standaloneScene&&
      !hiddenCurves.size&&!lockedCurves.size&&!exactOrigins&&!gumballDraggingRef.current&&!gumballSnapshotRef.current){
    pilotSlot.curveSource={model,inputs:visibleCurves,records:curveRecords};
    pilotSlot.pilot?.curves.replace(pilotSlot.curveSource);
  }
  const paintCurveSelection = selectionUpdater(curveRecords);
  updateCurveSelection.current = (ids: readonly string[]) => {
    paintCurveSelection(ids);
    perspectiveBatch.selectionChanged(ids);
    if(CAD_DISPLAY_PILOT&&pilotSlot&&pilotSlot.state!=="retired"){
      pilotSlot.selection=ids;
      pilotSlot.pilot?.curves.applySelection(ids);
    }
    appliedIdleCurveSelection.current = idleCurveSelectionStamp(idleCurveIds, ids);
  };
  updateMeshSelection.current(selectedRef.current);
  updateCurveSelection.current(selectedCurveRef.current);
  /* Fresh materials must inherit the live section cut immediately. */
  applyClippingToModel();

  /* U1c Bug #3: no auto-zoom on draw/create — the camera stays where
     the user left it; ZE / ZS / Showcase load (fitSignal) and the
     manual Fit buttons are the only things that re-fit the panes. */
  // eslint-disable-next-line react-hooks/exhaustive-deps
}

export function syncAnalysisOverlays(ctx: ViewportSceneSyncContext): (() => void) | void {
  const { sceneRef, analysisOverlayGroupRef, result, extraMeshes, hiddenMeshIds, analysisOverlays } = ctx;
  const scene = sceneRef.current;
  if (!scene) return;
  if (!analysisOverlays.curvatureGraph && !analysisOverlays.dir && !analysisOverlays.nakedEdges) {
    return;
  }
  const hidden = new Set(hiddenMeshIds);
  const meshes = [...(result?.meshes ?? []), ...extraMeshes].filter((mesh) => !hidden.has(mesh.id));
  if (meshes.length === 0) return;
  const group = new THREE.Group();
  group.name = "analysisOverlays";
  if (analysisOverlays.nakedEdges) group.add(buildNakedEdgeOverlay(meshes));
  if (analysisOverlays.curvatureGraph) group.add(buildCurvatureGraphOverlay(meshes));
  if (analysisOverlays.dir) group.add(buildDirOverlay(meshes, { flip: analysisOverlays.dirFlip }));
  scene.add(group);
  analysisOverlayGroupRef.current = group;
  return () => {
    scene.remove(group);
    disposeObject(group);
    if (analysisOverlayGroupRef.current === group) analysisOverlayGroupRef.current = null;
  };
}

export function syncSceneLights(ctx: ViewportSceneSyncContext): (() => void) | void {
  const { sceneRef, lightsGroupRef, sceneLights, selectedLightId } = ctx;
  const scene = sceneRef.current;
  if (!scene || !sceneLights || sceneLights.length === 0) return;
  const group = buildSceneLightsGroup(sceneLights, { selectedLightId });
  lightsGroupRef.current = group;
  scene.add(group);
  return () => {
    scene.remove(group);
    group.traverse(obj=>{
      if(obj instanceof THREE.PointLight||obj instanceof THREE.SpotLight||obj instanceof THREE.DirectionalLight)obj.shadow.dispose();
    });
    disposeObject(group);
    if (lightsGroupRef.current === group) lightsGroupRef.current = null;
  };
}

const exactSnapStates=new WeakMap<object,{index:IncrementalExactSnapsV2;keys?:readonly unknown[];legacy?:{points:SnapCandidate[];segments:SnapSegment[]}}>();
export function syncOsnapCandidates(ctx: ViewportSceneSyncContext): (() => void) | void {
  const { snapCandidatesRef, snapSegmentsRef, packedMixedHeld, packedMixedSource, packedProofHeld, packedProofLegacy, packedProofRead, packedProofScope, packedProofSupports, setPackedProofStatus, result, extraMeshes, extraCurves, hiddenMeshIds, hiddenCurveIds } = ctx;
  const exact=ctx.exactViewV2, hasExact=!!exact&&exact.documentGraph?.status!=="unavailable"&&!!(exact.caches.length||exact.pointCaches?.length||exact.curveCaches?.length);
  if(!hasExact)exactSnapStates.delete(snapCandidatesRef);
  const lease=packedProofRead.current?.()??null;
  const sameLegacy=(active:PackedSnapLease)=>{
    const old=packedProofLegacy.current;
    return !!old&&old.session===active.session&&old.geometryRevision===active.geometryRevision&&
      old.visibility===active.visibility&&old.visibilityRevision===active.visibilityRevision;
  };
  const buildLegacy=()=>{
    const build=()=>{
      const meshes: TriMeshData[]=[...(result?.meshes??[]),...extraMeshes];
      const curves: CurveData[]=[...(result?.curves??[]),...extraCurves];
      return {points:buildSnapCandidates(meshes,curves,new Set(hiddenMeshIds),new Set(hiddenCurveIds),{subdControlPoints:ctx.subdControlPoints}),
        segments:buildCurveSegments(curves,new Set(hiddenCurveIds))};
    };
    if(hasExact){
      let state=exactSnapStates.get(snapCandidatesRef);
      if(!state)exactSnapStates.set(snapCandidatesRef,state={index:new IncrementalExactSnapsV2()});
      const keys=[result?.meshes,result?.curves,extraMeshes,extraCurves,hiddenMeshIds,hiddenCurveIds,ctx.subdControlPoints];
      if(!state.legacy||!state.keys?.every((key,i)=>key===keys[i])){
        state.keys=keys;state.legacy=build();
      }
      const {points,segments}=state.index.sync(exact,ctx.exactVisibleV2,new Set<string>(hiddenMeshIds),new Set<string>(hiddenCurveIds),state.legacy);
      snapCandidatesRef.current=points;snapSegmentsRef.current=segments;
    }else{
      exactSnapStates.delete(snapCandidatesRef);
      const {points,segments}=build();
      snapCandidatesRef.current=points;snapSegmentsRef.current=segments;
    }
    packedProofLegacy.current=!hasExact&&lease&&lease.visibility===hiddenCurveIds&&lease.curves===extraCurves&&
      !result?.meshes?.length&&!result?.curves?.length&&!extraMeshes.length?lease:null;
  };
  if(hasExact||!lease||!packedProofSupports||lease.visibility!==hiddenCurveIds||lease.curves!==extraCurves){
    if(packedMixedHeld.current){
      packedMixedHeld.current.cancel();packedMixedHeld.current=null;setPackedProofStatus(null);
    }
    if(packedProofHeld.current){
      // A new document drops authority immediately; an old eligible
      // document/view can retain a ready cache without being queried here.
      if(!lease){packedProofHeld.current.close();packedProofHeld.current=null;}
      else packedProofHeld.current.route({...packedProofScope.current,enabled:false});
      setPackedProofStatus(null);
    }
    buildLegacy();
    return;
  }
  const mixed=packedMixedSource.current;
  if(mixed){
    packedProofHeld.current?.close();packedProofHeld.current=null;
    const host=packedMixedHeld.current??(packedMixedHeld.current=new PackedMixedCadHost(
      ()=>packedMixedSource.current?.read()??null,sameLegacy,createPackedMixedCadBrowserTransport));
    // Keep the existing object snap semantics. Index work is independent of real
    // object snaps being off; a pointer reads the actual aid and scope.
    const scope={...packedProofScope.current,osnapEnabled:true,command:"Line" as const,gridSnap:false};
    if(!host.prepare("1",scope,mixed.receipt)){
      if(!sameLegacy(lease))buildLegacy();
      setPackedProofStatus(null);
      return;
    }
    const stop=new AbortController();
    let timer:number|undefined;
    const schedule=(drive:()=>void)=>{
      const scheduler=(window as unknown as {scheduler?:{postTask?:(task:()=>void,
        options:{priority:"background";signal:AbortSignal})=>Promise<unknown>}}).scheduler;
      if(scheduler?.postTask&&host.workStage()!=="worker"){
        void scheduler.postTask(drive,{priority:"background",signal:stop.signal}).catch(()=>{});
      }else timer=window.setTimeout(drive,host.workStage()==="worker"?8:4);
    };
    const drive=()=>{
      const live=packedProofRead.current?.();
      if(stop.signal.aborted)return;
      if(packedMixedSource.current?.receipt!==mixed.receipt||!live||
          live.session!==lease.session||live.geometryRevision!==lease.geometryRevision||
          live.visibility!==lease.visibility||live.visibilityRevision!==lease.visibilityRevision){
        setPackedProofStatus(null);return;
      }
      const route=host.route("1",scope);
      if(route.route==="packed"){setPackedProofStatus("ready");return;}
      if(host.needsExactLegacy()){
        if(!sameLegacy(lease))buildLegacy();
        setPackedProofStatus(null);return;
      }
      setPackedProofStatus(route.route==="waiting"?"preparing":null);
      host.step();
      schedule(drive);
    };
    // Do not pack in React's paint/update turn.
    setPackedProofStatus(sameLegacy(lease)?null:"preparing");
    schedule(drive);
    return ()=>{stop.abort();if(timer!==undefined)window.clearTimeout(timer);};
  }
  if(packedMixedHeld.current){packedMixedHeld.current.cancel();packedMixedHeld.current=null;}
  const owner=packedProofHeld.current??(packedProofHeld.current=new PackedCadSnapLifecycle(
    ()=>packedProofRead.current?.()??null,sameLegacy,createPackedCadBrowserTransport(),
  ));
  // Preparing a geometry index is independent of whether object snaps are temporarily off.
  // Pointer evaluation, unlike this schedule, always respects the real Osnap toggle.
  const scope={...packedProofScope.current,osnapEnabled:true};
  const stage=owner.start(scope,{lease,curves:extraCurves,hiddenIds:new Set(hiddenCurveIds),editableLinesOnly:true});
  let timer:number|undefined;
  const drive=()=>{
    const live=packedProofRead.current?.();
    const route=owner.route(scope);
    // A pending timer can run between the project mutation and React's
    // effect cleanup. Neither old geometry nor its UI may be republished.
    if(!live||live.session!==lease.session||live.geometryRevision!==lease.geometryRevision||
        live.visibility!==lease.visibility||live.visibilityRevision!==lease.visibilityRevision){
      setPackedProofStatus(null);
      return;
    }
    if(route.route==="packed"){
      setPackedProofStatus("ready");
      return;
    }
    if(route.route==="blocked"&&route.requestMatchingLegacy){
      buildLegacy();setPackedProofStatus(null);return;
    }
    if(route.route==="blocked")setPackedProofStatus("preparing");
    else setPackedProofStatus(null);
    const next=owner.step(512,2);
    if(next.stage==="legacy"&&route.route==="legacy"){setPackedProofStatus(null);return;}
    timer=window.setTimeout(drive,4);
  };
  if(stage==="legacy"||stage==="stale"){
    if(!sameLegacy(lease))buildLegacy();
    setPackedProofStatus(null);
  }else drive();
  return ()=>{if(timer!==undefined)window.clearTimeout(timer);};
}

export function syncClippingOverlays(ctx: ViewportSceneSyncContext): void {
  const { applyClippingToModel, sceneRef, clipGizmoGroupRef, clippingSectionsGroupRef, clippingPlane, clippingSections, clippingExtent } = ctx;
  const scene = sceneRef.current;
  applyClippingToModel();
  if (clipGizmoGroupRef.current) {
    if (scene) scene.remove(clipGizmoGroupRef.current);
    disposeObject(clipGizmoGroupRef.current);
    clipGizmoGroupRef.current = null;
  }
  if (clippingSectionsGroupRef.current) {
    if (scene) scene.remove(clippingSectionsGroupRef.current);
    disposeObject(clippingSectionsGroupRef.current);
    clippingSectionsGroupRef.current = null;
  }
  if (!scene) return;
  if (clippingPlane?.enabled) {
    const gizmo = buildClippingPlaneGizmo(clippingPlane, clippingExtent());
    scene.add(gizmo);
    clipGizmoGroupRef.current = gizmo;
  }
  const visibleSections = (clippingSections ?? []).filter((s: any) => s.visible);
  if (visibleSections.length > 0) {
    const group = new THREE.Group();
    group.name = "RhinoClippingSections";
    const extent = clippingExtent();
    for (const section of visibleSections) {
      const color = section.selected ? 0xffc400 : 0xff8c42;
      const corners = clippingSectionFrameCorners(section, extent).map(
        (p: any) => new THREE.Vector3(p.x, p.y, p.z),
      );
      const frame = new THREE.LineLoop(
        new THREE.BufferGeometry().setFromPoints(corners),
        new THREE.LineBasicMaterial({
          color,
          transparent: true,
          opacity: 0.95,
          depthTest: false,
          clippingPlanes: [],
        }),
      );
      frame.name = `clipping_section_frame_${section.id}`;
      frame.renderOrder = 26;
      group.add(frame);
      const origin = new THREE.Vector3(section.origin.x, section.origin.y, section.origin.z);
      const xAxis = new THREE.Vector3(section.xAxis.x, section.xAxis.y, section.xAxis.z);
      const yAxis = new THREE.Vector3(section.yAxis.x, section.yAxis.y, section.yAxis.z);
      const normal = new THREE.Vector3(section.normal.x, section.normal.y, section.normal.z);
      const basis = new THREE.Matrix4().makeBasis(xAxis, yAxis, normal);
      const fill = new THREE.Mesh(
        new THREE.PlaneGeometry(extent, extent),
        new THREE.MeshBasicMaterial({
          color,
          transparent: true,
          opacity: 0.08,
          depthWrite: false,
          side: THREE.DoubleSide,
          depthTest: false,
          clippingPlanes: [],
        }),
      );
      fill.name = `clipping_section_fill_${section.id}`;
      fill.applyMatrix4(basis);
      fill.position.copy(origin);
      fill.renderOrder = 25;
      group.add(fill);
      /* Live linked drawing curves (ClippingDrawings), never clipped. */
      if (section.showDrawing) {
        for (const curve of section.cutCurves) {
          if (!curve.points || curve.points.length < 2) continue;
          const pts = curve.points.map((p: any) => new THREE.Vector3(p.x, p.y, p.z));
          const geo = new THREE.BufferGeometry().setFromPoints(pts);
          const line = curve.closed
            ? new THREE.LineLoop(
                geo,
                new THREE.LineBasicMaterial({
                  color: 0xff5a5a,
                  transparent: true,
                  opacity: 0.95,
                  depthTest: false,
                  clippingPlanes: [],
                }),
              )
            : new THREE.Line(
                geo,
                new THREE.LineBasicMaterial({
                  color: 0xff5a5a,
                  transparent: true,
                  opacity: 0.95,
                  depthTest: false,
                  clippingPlanes: [],
                }),
              );
          line.name = `clipping_drawing_${section.id}`;
          line.renderOrder = 27;
          group.add(line);
        }
      }
    }
    scene.add(group);
    clippingSectionsGroupRef.current = group;
  }
  // eslint-disable-next-line react-hooks/exhaustive-deps
}

export function syncControlPointsOverlay(ctx: ViewportSceneSyncContext): void {
  const { finishGripDrag, refreshGripColors, sceneRef, pointsOnGroupRef, gripHandlesRef, gripDragRef, activeGripRef, hoverGripMeshRef, result, extraCurves, hiddenCurveIds, selectedMeshIds, selectedCurveIds, pointsOn, subdControlPoints } = ctx;
  const scene = sceneRef.current;
  if (pointsOnGroupRef.current) {
    if (scene) scene.remove(pointsOnGroupRef.current);
    disposeObject(pointsOnGroupRef.current);
    pointsOnGroupRef.current = null;
  }
  gripHandlesRef.current = [];
  hoverGripMeshRef.current = null;
  if (!pointsOn) {
    if (gripDragRef.current) finishGripDrag();
    activeGripRef.current = null;
    return;
  }
  if (!scene) return;
  const hidden = new Set(hiddenCurveIds);
  const curves = [...(result?.curves ?? []), ...extraCurves].filter(
    (c, idx) => !hidden.has(c.id || `curve_${idx}`),
  );
  const { group, handles } = buildControlPointOverlay(
    curves,
    new Set(selectedCurveIds),
    subdControlPoints ?? {},
    new Set(selectedMeshIds),
    activeGripRef.current,
  );
  scene.add(group);
  pointsOnGroupRef.current = group;
  gripHandlesRef.current = handles;
  refreshGripColors();
  // eslint-disable-next-line react-hooks/exhaustive-deps
}

export function syncInteractivePreview(ctx: ViewportSceneSyncContext): void {
  const { previewGroupRef, interactivePreview, pencilColorAxis, referenceCue } = ctx;
  const group = previewGroupRef.current;
  if (!group) return;
  syncExactCopyGhostPreview(group,interactivePreview?.exactCopyGhost);
  const guides=new Map<string,THREE.LineBasicMaterial>();
  let markerMaterial:THREE.PointsMaterial|undefined;
  for (const child of [...group.children]) {
    if (child.name.startsWith("pick_point_")||child.name==="exact-copy-ghost") continue;
    if(child.name==="preview_styled_text"){
      const note=interactivePreview?.textAnnotation;
      const signature=note&&JSON.stringify({...note,insertion:undefined});
      if(note&&child.userData.textSignature===signature){child.position.set(note.insertion.x,note.insertion.y,note.insertion.z);continue;}
      if(child instanceof THREE.Mesh||child instanceof THREE.Sprite){child.material.map?.dispose();child.material.dispose();if(child instanceof THREE.Mesh)child.geometry.dispose();}
      group.remove(child);continue;
    }
    // The pencil updates endpoints on every move. Keep its GPU buffers and
    // linked program live for as long as the same preview primitive exists.
    if (child.name==="preview_curve_0" && child instanceof THREE.Line &&
        !child.userData.protectedObject && !interactivePreview?.protectedObjects &&
        interactivePreview?.curves?.[0]?.points.length===2 &&
        child.geometry.getAttribute("position").count===2) continue;
    group.remove(child);
    if (interactivePreview && child instanceof THREE.Points && child.name==="preview_markers") {
      markerMaterial=child.material;
      child.geometry.dispose();
    } else if(interactivePreview && child instanceof THREE.Line && child.name.startsWith("preview_guide_")){
      guides.set(child.name,child.material);
      child.geometry.dispose();
    } else disposeObject(child);
  }
  if (!interactivePreview) return;
  const note=interactivePreview.textAnnotation;
  if(note&&!group.getObjectByName("preview_styled_text")){const draw=createStyledTextPreview(note);draw.userData.textSignature=JSON.stringify({...note,insertion:undefined});group.add(draw);}
  const protectedObjects=interactivePreview.protectedObjects;

  (interactivePreview.curves ?? []).forEach((curve: any, ci: number) => {
    if (!curve.points || curve.points.length < 2) return;
    const prior=ci===0?group.getObjectByName("preview_curve_0"):undefined;
    if(prior instanceof THREE.Line){
      const attr=prior.geometry.getAttribute("position");
      curve.points.forEach((p:any,i:number)=>attr.setXYZ(i,p.x,p.y,p.z));
      attr.needsUpdate=true;
      prior.geometry.computeBoundingSphere();
      prior.material.color.setHex(referenceCue ? PENCIL_REFERENCE_COLOR : pencilColorAxis === null ? 0x38bdf8 : PENCIL_AXIS_COLORS[pencilColorAxis]);
      return;
    }
    const pts = curve.points.map((p: any) => new THREE.Vector3(p.x, p.y, p.z));
    const geo = new THREE.BufferGeometry().setFromPoints(pts);
    const mat = new THREE.LineBasicMaterial({
      color: referenceCue ? PENCIL_REFERENCE_COLOR : pencilColorAxis === null ? 0x38bdf8 : PENCIL_AXIS_COLORS[pencilColorAxis],
      transparent: true,
      opacity: 0.98,
      depthTest: false,
    });
    const line =
      curve.closed && pts.length > 2 ? new THREE.LineLoop(geo, mat) : new THREE.Line(geo, mat);
    line.name = `preview_curve_${ci}`;
    const receipt=protectedObjects?.curves[ci];
    if(receipt?.source===curve&&receipt.marker===protectedObjects?.marker){
      line.userData.protectedObject=receipt;
      if(protectedObjects.selected.has(receipt))mat.color.setHex(0xfacc15);
    }
    line.renderOrder = 10;
    group.add(line);
  });

  const markers=[...(interactivePreview.markers??[])];
  (interactivePreview.meshes ?? []).forEach((source: any, mi: number) => {
    // An exact transform ghost carries unindexed point markers at its tail.
    // Never feed unconnected points to a non-indexed triangle renderer.
    const n=source.previewPointCount;
    let mesh=source;
    if(Number.isSafeInteger(n)&&n>0&&n<=source.positions.length){
      markers.push(...source.positions.slice(-n));
      mesh={...source,positions:source.positions.slice(0,-n),normals:source.normals.slice(0,-n)};
    }
    if (!mesh.positions?.length && !mesh.edges?.length) return;
    const geo = new THREE.BufferGeometry();
    const pos = new Float32Array(mesh.positions.length * 3);
    mesh.positions.forEach((p: any, i: number) => {
      pos[i * 3] = p[0];
      pos[i * 3 + 1] = p[1];
      pos[i * 3 + 2] = p[2];
    });
    geo.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    if (mesh.normals && mesh.normals.length === mesh.positions.length && mesh.normals.length > 0) {
      const nor = new Float32Array(mesh.normals.length * 3);
      mesh.normals.forEach((n: any, i: number) => {
        nor[i * 3] = n[0];
        nor[i * 3 + 1] = n[1];
        nor[i * 3 + 2] = n[2];
      });
      geo.setAttribute("normal", new THREE.BufferAttribute(nor, 3));
    } else {
      geo.computeVertexNormals();
    }
    if (mesh.indices && mesh.indices.length > 0) geo.setIndex(mesh.indices.slice());
    geo.computeBoundingBox();
    geo.computeBoundingSphere();

    const mat = new THREE.MeshStandardMaterial({
      color: 0x38bdf8,
      roughness: 0.38,
      metalness: 0.06,
      transparent: true,
      opacity: 0.28,
      depthWrite: false,
      side: THREE.DoubleSide,
    });
    const previewMesh = new THREE.Mesh(geo, mat);
    previewMesh.name = `preview_mesh_${mi}`;
    const receipt=protectedObjects?.meshes[mi];
    const protectedSelected=!!receipt&&receipt.source===mesh&&receipt.marker===protectedObjects?.marker&&
      protectedObjects.selected.has(receipt);
    if(receipt?.source===mesh&&receipt.marker===protectedObjects?.marker)previewMesh.userData.protectedObject=receipt;
    if(protectedSelected)mat.color.setHex(0xfacc15);
    previewMesh.renderOrder = 9;
    if(mesh.positions.length){
      group.add(previewMesh);
      const draft=blueprintPreviewDrawReceipt(interactivePreview);
      if(draft){
        previewMesh.onAfterRender=renderer=>{
          if(!renderer.getRenderTarget()&&!renderer.getContext().isContextLost())draft.rendered();
        };
        if(ctx.afterDrawOpportunity)draft.mount(finish=>afterUsableBlueprintFrame(ctx.afterDrawOpportunity,()=>ctx.rendererRef?.current,finish,()=>draft.retire()));
      }
    } else {geo.dispose();mat.dispose();}

    const eMat = new THREE.LineBasicMaterial({
      color: protectedSelected ? 0xfacc15 : 0x7dd3fc,
      transparent: true,
      opacity: 0.95,
      depthTest: false,
    });
    let edgeGeo: THREE.BufferGeometry;
    if (mesh.edges && mesh.edges.length >= 2) {
      const ePos = new Float32Array(mesh.edges.length * 3);
      mesh.edges.forEach((p: any, i: number) => {
        ePos[i * 3] = p[0];
        ePos[i * 3 + 1] = p[1];
        ePos[i * 3 + 2] = p[2];
      });
      edgeGeo = new THREE.BufferGeometry();
      edgeGeo.setAttribute("position", new THREE.BufferAttribute(ePos, 3));
    } else {
      edgeGeo = new THREE.EdgesGeometry(geo, 30);
    }
    const edges = new THREE.LineSegments(edgeGeo, eMat);
    edges.name = `preview_mesh_${mi}__edges`;
    edges.renderOrder = 11;
    group.add(edges);
  });

  (interactivePreview.guideLines ?? []).forEach((guide: any, gi: number) => {
    const from = new THREE.Vector3(guide.from[0], guide.from[1], guide.from[2]);
    const to = new THREE.Vector3(guide.to[0], guide.to[1], guide.to[2]);
    if (!guide.infiniteDirection && from.distanceToSquared(to) < 1e-12) return;
    const geo = new THREE.BufferGeometry().setFromPoints([from, to]);
    const guideColor = referenceCue ? new THREE.Color(PENCIL_REFERENCE_COLOR)
      : pencilColorAxis === null ? new THREE.Color(guide.color ?? 0xf5b93d)
      : new THREE.Color(PENCIL_AXIS_COLORS[pencilColorAxis]);
    const isDashed = guide.dashed !== false;
    const key=`preview_guide_${gi}`;
    const previous=guides.get(key);
    let mat: THREE.LineBasicMaterial;
    if (isDashed) {
      const len = from.distanceTo(to);
      const dash = THREE.MathUtils.clamp(len / 14, 0.25, 1.6);
      if(previous instanceof THREE.LineDashedMaterial){
        mat=previous;
        previous.dashSize=dash;
        previous.gapSize=dash*0.62;
      }else mat = new THREE.LineDashedMaterial({
        color: guideColor,
        transparent: true,
        opacity: 0.92,
        depthTest: false,
        dashSize: dash,
        gapSize: dash * 0.62,
      });
    } else {
      mat = previous && !(previous instanceof THREE.LineDashedMaterial) ? previous : new THREE.LineBasicMaterial({
        color: guideColor,
        transparent: true,
        opacity: 0.92,
        depthTest: false,
      });
    }
    if(mat===previous)guides.delete(key);
    mat.color.copy(guideColor);
    const line = new THREE.Line(geo, mat);
    if(guide.infiniteDirection){
      // Determine the visible interval of an unbounded line independently for
      // each rendered pane. No document scale heuristic, no display bounds
      // reused as geometric evidence. Local vertex coords retain precision.
      const axis=new THREE.Vector3().fromArray(guide.infiniteDirection),cam=new THREE.Vector3();
      geo.setFromPoints([axis.clone().negate(),axis]);line.frustumCulled=false;
      line.onBeforeRender=(_renderer,_scene,camera)=>{
        camera.getWorldPosition(cam);
        const c=camera as THREE.PerspectiveCamera|THREE.OrthographicCamera;
        const ortho=c as THREE.OrthographicCamera,persp=c as THREE.PerspectiveCamera;
        const span=ortho.isOrthographicCamera
          ? Math.hypot((ortho.right-ortho.left)/ortho.zoom,(ortho.top-ortho.bottom)/ortho.zoom,c.far)
          : c.far*Math.hypot(1,1/persp.projectionMatrix.elements[0]!,1/persp.projectionMatrix.elements[5]!);
        const t=cam.sub(from).dot(axis);line.position.copy(from).addScaledVector(axis,t);
        line.scale.setScalar(span);line.updateMatrixWorld(true);
      };
    }
    line.name = `preview_guide_${gi}`;
    line.renderOrder = 10;
    if (isDashed) line.computeLineDistances();
    group.add(line);
  });

  for(const unused of guides.values())unused.dispose();
  if(!markers.length)markerMaterial?.dispose();
  if (markers.length > 0) {
    const pts = markers.map((m: any) => new THREE.Vector3(m[0], m[1], m[2]));
    const geo = new THREE.BufferGeometry().setFromPoints(pts);
    const mat = markerMaterial ?? new THREE.PointsMaterial({
      color: 0xe0f7ff,
      size: 7,
      sizeAttenuation: false,
      transparent: true,
      opacity: 0.98,
      depthTest: false,
    });
    const points = new THREE.Points(geo, mat);
    points.name = "preview_markers";
    points.renderOrder = 12;
    group.add(points);
  }
}

export function syncLightingAndEnvironment(ctx: ViewportSceneSyncContext): void {
  const { ambientRef, hemiRef, keyLightRef, shadowCatcherRef, sceneRef, rendererRef, optionsRef, displayMode, gfxQuality, interactionProfile, sceneBounds, ambientIntensityOpt, bgTopOpt, envStyleOpt, exposureOpt, groundShadowOpt, penPaperOpt, shadowsEnabledOpt, sunAzimuthDeg, sunElevationDeg, sunIntensityOpt, techBgOpt, trayLightOpt, traySunShadingOpt } = ctx;
  const renderer = rendererRef.current;
  const scene = sceneRef.current;
  const opts = optionsRef.current;
  const isRendered = displayMode === "rendered";
  const isArctic = displayMode === "arctic";
  const isShadowMode =
    isRendered || isArctic || displayMode === "concept" || displayMode === "shaded";
  const shadowsEnabled = shadowsEnabledOpt ?? true;
  const inSketchUp = interactionProfile === "sketchup";
  const fixedShading = inSketchUp && !shadowsEnabled && !traySunShadingOpt;
  const shadowMapSz = gfxQuality.shadowMapSize;
  if (renderer) {
    renderer.shadowMap.enabled = isShadowMode;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    /* Gentle highlight roll-off for Rendered and Shaded only (analysis/vertex modes keep NoToneMapping) */
    renderer.toneMapping = isRendered || displayMode === "shaded" ? THREE.ACESFilmicToneMapping : THREE.NoToneMapping;
    renderer.toneMappingExposure = finiteOr(exposureOpt, 1) > 0 ? finiteOr(exposureOpt, 1) : 1;
  }
  if (scene) {
    /* Q-10B: restrained, neutral PMREM balance so additive env + lights don't blow out */
    scene.environmentIntensity = displayMode === "rendered" ? 0.7 : displayMode === "shaded" ? 0.55 : 1;
    if (displayMode === "arctic") {
      scene.background = parseColorSafe("#e8ecf1", 0xe8ecf1);
    } else if (displayMode === "technical") {
      scene.background = parseColorSafe(techBgOpt || opts?.displayOverrides?.technicalBgColor || "#f3f5f8", 0xf3f5f8);
    } else if (displayMode === "pen") {
      scene.background = parseColorSafe(penPaperOpt || opts?.displayOverrides?.penPaperColor || "#f6f1e6", 0xf6f1e6);
    } else if (displayMode === "artistic") {
      /* Warm parchment paper */
      scene.background = parseColorSafe("#f3ead8", 0xf3ead8);
    } else if (displayMode === "monochrome") {
      /* Pure architectural crisp-white paper */
      scene.background = parseColorSafe("#f8f9fb", 0xf8f9fb);
    } else if (displayMode === "concept") {
      /* Rhino 9 Concept: crisp soft blue-gray architectural sky */
      scene.background = parseColorSafe(CONCEPT_SKY, 0xdce6f0);
    } else {
      const trayColor=sketchUpTrayBackground(opts,interactionProfile,displayMode);
      scene.background = parseColorSafe(trayColor || bgTopOpt || "#191c22", 0x191c22);
    }
  }
  const key = keyLightRef.current;
  const { cx, cy, minZ, radius } = sceneBounds;
  const half = Math.max(45, radius * 1.25);
  if (key) {
    const el = THREE.MathUtils.degToRad(fixedShading ? 50 : finiteOr(sunElevationDeg, 50));
    const az = THREE.MathUtils.degToRad(fixedShading ? -35 : finiteOr(sunAzimuthDeg, -35));
    const fit = sunFrustum(radius, minZ, sceneBounds.maxZ, el);
    const { r, targetZ } = fit;
    key.position.set(
      cx + r * Math.cos(el) * Math.cos(az),
      cy + r * Math.cos(el) * Math.sin(az),
      targetZ + r * Math.sin(el),
    );
    key.target.position.set(cx, cy, targetZ);
    key.target.updateMatrixWorld(true);
    // Physical Rendered sun below the horizon contributes no direct light.
    // Shadow visibility is independent, while SketchUp keeps its deliberate
    // fixed non-solar shading when the user turns shadows off.
    const directSunVisible = !isRendered || fixedShading || el > 0;
    key.castShadow = isShadowMode && shadowsEnabled && directSunVisible && shadowMapSz > 0;
    key.shadow.camera.left = -fit.half;
    key.shadow.camera.right = fit.half;
    key.shadow.camera.top = fit.half;
    key.shadow.camera.bottom = -fit.half;
    key.shadow.camera.near = fit.near;
    key.shadow.camera.far = fit.far;
    key.shadow.bias = -0.0004;
    key.shadow.normalBias = Math.max(0.03, half * 0.0009);
    if (shadowMapSz > 0 && (key.shadow.mapSize.x !== shadowMapSz || key.shadow.mapSize.y !== shadowMapSz)) {
      key.shadow.mapSize.set(shadowMapSz, shadowMapSz);
      if (key.shadow.map) { key.shadow.map.dispose(); key.shadow.map = null; }
    }
    key.shadow.camera.updateProjectionMatrix();
    const style=(inSketchUp && trayLightOpt) || envStyleOpt;
    const envDim=style === "overcast" ? 0.55 : style === "sky" ? 1.15 : 1;
    key.intensity = isShadowMode
      ? (directSunVisible ? finiteOr(sunIntensityOpt, 3) * envDim : 0)
      : isRendered ? 3.0 : 2.4;
  }
  if (ambientRef.current) {
    ambientRef.current.intensity = isShadowMode
      ? finiteOr(ambientIntensityOpt, displayMode === "rendered" ? 0.5 : 0.35)
      : 0.35;
  }
  if (hemiRef.current) {
    hemiRef.current.intensity =
      displayMode === "arctic"
        ? 1.25
        : displayMode === "concept"
          ? 1.15
          : displayMode === "monochrome"
          ? 0.8
          : displayMode === "artistic"
            ? 0.95
            : displayMode === "technical" || displayMode === "pen"
              ? 0.9
              : displayMode === "shaded"
                ? 0.85
                : 1.05;
  }
  if (shadowCatcherRef.current) {
    const catcher = shadowCatcherRef.current;
    catcher.position.set(cx, cy, Math.min(-0.01, minZ - 0.02));
    const catcherScale = Math.max(1, (half * 4) / 600);
    catcher.scale.set(catcherScale, catcherScale, 1);
    (catcher.material as THREE.ShadowMaterial).opacity =
      displayMode === "shaded" ? 0.16 : displayMode === "concept" ? 0.2 : 0.26;
    catcher.visible = isShadowMode && shadowsEnabled && shadowMapSz > 0 && (groundShadowOpt ?? true);
  }
}

export function syncSubObjectHighlights(ctx: ViewportSceneSyncContext): void {
  const { meshesDataRef, subObjectDragRef, subObjectGroupRef, optionsRef, subObjectSelection, nativeSubDSelection, physicalEdgeSelection, subObjectColorOpt, exactOrigins } = ctx;
  const group = subObjectGroupRef.current;
  if (!group) return;
  while (group.children.length > 0) {
    const child = group.children[0];
    group.remove(child);
    disposeObject(child);
  }
  const color = subObjectColorOpt || optionsRef.current?.appearance.subObjectColor || "#ffae00";
  const bySource = new Map<TriMeshData, PhysicalEdgePick[]>();
  for (const pick of physicalEdgeSelection ?? []) {
    if (meshesDataRef.current.get(pick.source.id) !== pick.source) continue;
    const previous = bySource.get(pick.source);
    if (previous) previous.push(pick);
    else bySource.set(pick.source, [pick]);
  }
  for (const picks of bySource.values()) {
    // Render-relative coordinates preserve short edges at survey-scale offsets.
    const origin = picks[0]!.a;
    const geometry = new LineSegmentsGeometry().setPositions(picks.flatMap(({a, b}) =>
      [a, b].flatMap(point => point.map((value: any, index: number) => value - origin[index]!))));
    const line = new LineSegments2(geometry, new LineMaterial({color, linewidth:3, depthTest:false, depthWrite:false}));
    line.position.set(...origin);
    line.renderOrder=35;group.add(line);
  }
  for (const sub of [subObjectSelection, ...(nativeSubDSelection ?? [])]) {
    if (!sub) continue;
    const mesh = meshesDataRef.current.get(sub.meshId);
    if (!mesh) continue;
    const drag=subObjectDragRef.current.edit;
    // Replacement triangles need not have the original indexing.
    if(drag && "release" in drag && drag.source!==mesh) continue;
    const points = sub.controlPath?.map((p: [number, number, number]) => new THREE.Vector3(...p)) ?? [];
    if (sub.kind === "edge" && points.length > 1) {
      const geometry = new LineGeometry().setPositions(points.flatMap((p: THREE.Vector3) => p.toArray()));
      const line = new Line2(geometry, new LineMaterial({
        color:sub.chainSeed ? "#00ffff" : color, linewidth:sub.chainSeed ? 5 : 3,
        transparent:true, depthTest:false, depthWrite:false,
      }));
      line.renderOrder=sub.chainSeed ? 36 : 35;group.add(line);
    } else if (sub.kind === "vertex" && points.length) {
      const dot=new THREE.Points(new THREE.BufferGeometry().setFromPoints(points),
        new THREE.PointsMaterial({color,size:8,sizeAttenuation:false,depthTest:false}));
      dot.renderOrder=35;group.add(dot);
    } else buildSubObjectHighlight(group,mesh,sub,color,
      exactOrigins?.get(mesh.id));
  }
}
