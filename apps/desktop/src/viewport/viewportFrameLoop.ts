import * as THREE from "three";
import type {CameraPreset, DisplayMode, InteractiveSessionState, ModelingAids, RhinoOptionsState, SubObjectSelection, ViewportLayout} from "../types/blueprint";
import type {Viewport3DProps} from "./viewport3DProps";
import type {ViewportSceneResources} from "./viewportSceneResources";
import {CAD_DISPLAY_PILOT, type ViewportFrameScene} from "./useViewportSceneHost";
import type {useViewportCameraRig} from "./useViewportCameraRig";
import type {PointerOwner} from "./pointerOwner";
import type {DownInfo} from "./viewportPointerPorts";
import type {MarqueeState} from "./marqueeSelect";
import type {GumballSnapshot} from "./gumball";
import type {FaceDragState,GumballNumericEntry} from "./gumballGesturePorts";
import type {InteractionProfile} from "./interactionProfile";
import type {ClippingPlaneConfig} from "./controlPoints";
import type {ClippingSectionState} from "./clippingSectionFrame";
import type {DraftingLayer} from "./draftingLayer";
import type {DraftingAnnotation} from "./drafting";
import type {SceneLight} from "./lights";
import type {createPreviewOrbitPass} from "./previewOrbitPass";
import type {createDenseOrbitPass} from "./denseOrbit";
import type {createQuadFrameGate} from "./quadFrameGate";
import {createRhinoCameraGuide} from "./rhinoCameraGuide";
import {createSettledLodGate} from "./settledLod";
import {createCameraSettledCheck} from "./settledCamera";
import {listenViewportFocusLoss} from "./viewportFocusLoss";
import {createMarqueeSkyClock} from "./marqueeSkyClock";
import {applySceneLodAndCulling,cloudDriftSpeed,type GraphicsQualitySettings} from "./graphicsQuality";
import {sketchUpTrayBackground} from "./sketchUpTrayAppearance";
import {FOUR_PRESETS} from "./constants";
import {loadCadPilotSlot} from "./cadPilotSlot";
import {perspectiveCadBatch} from "./perspectiveCadCurveBatch";
import {blueprintOpaquePreviewBatch} from "./blueprintOpaquePreviewBatch";
import {setQuadPaneSurface} from "./quadPaneSurface";
import {createNativeSunReuse} from "./nativeSunReuse";
import {createNativeDisplayOcclusionV2} from "./nativeDisplayOcclusionV2";
import {bindGumballPreviewFrames} from "./gumballCopyPreview";

type ReadRef<T> = {readonly current:T};
type WritableRef<T> = {current:T};

/** The mounted RAF reads the same live cells as the viewport. Only the two
 * pointer bookkeeping cells are written by focus-loss cancellation. */
export type ViewportFrameLoopPorts = Pick<ViewportSceneResources,
  "orbitingRef"|"gumballRef"|"sceneRef"|"cloudDomeRef"|"keyLightRef"|"idleMeshIds"|"curveRecordsRef"|
  "appliedIdleCurveSelection"|"previewGroupRef"|"modelRef"|"staticOrbitKey"|"recordsRef"|"kernelDisplayRef"> &
  Pick<ReturnType<typeof useViewportCameraRig>,"applyEffectivePixelRatio"|"updateControlsEnabled"|"paneRectForPreset"> & {
    pointerOwner:PointerOwner;
    cancelHandleDrag:()=>boolean;
    downInfoRef:WritableRef<DownInfo|null>;
    ctrlDollyRef:WritableRef<{pane:CameraPreset;lastY:number}|null>;
    finishGripDrag:()=>void;
    setMarquee:(next:MarqueeState|null,domOnly?:boolean)=>void;
    quadFrames:ReturnType<typeof createQuadFrameGate>;
    activePaneRef:ReadRef<CameraPreset>;
    previewOrbit:ReadRef<ReturnType<typeof createPreviewOrbitPass>|null>;
    selectedRef:ReadRef<readonly string[]>;
    turntableRef:ReadRef<boolean>;
    gumballDraggingRef:ReadRef<boolean>;
    // The frame only asks whether these drags own a pointer, not their payload.
    gripDragRef:ReadRef<unknown>;
    canPaintOnlyMarquee:(down:DownInfo)=>boolean;
    gfxQualityRef:ReadRef<GraphicsQualitySettings>;
    displayModeRef:ReadRef<DisplayMode>;
    optionsRef:ReadRef<RhinoOptionsState>;
    interactionProfileRef:ReadRef<InteractionProfile>;
    sessionRef:ReadRef<InteractiveSessionState|null>;
    gumballCenterDragRef:ReadRef<unknown>;
    gumballNumericRef:ReadRef<GumballNumericEntry|null>;
    subObjectDragRef:ReadRef<FaceDragState>;
    faceMask:ReadRef<{hide():void;restore():void}|null>;
    selectedCurveRef:ReadRef<readonly string[]>;
    previewFrame:ReadRef<number|null>;
    layoutRef:ReadRef<ViewportLayout>;
    cameraPresetRef:ReadRef<CameraPreset>;
    selectedLightIdRef:ReadRef<string|null>;
    selectedAnnotationIdRef:ReadRef<string|null>;
    auxDragRef:ReadRef<unknown>;
    gumballSnapshotRef:ReadRef<GumballSnapshot|null>;
    subObjectRef:ReadRef<SubObjectSelection|null>;
    pointsOnRef:ReadRef<boolean>;
    exactUi:ReadRef<Pick<Viewport3DProps,"exactGumballSelectionV2">>;
    clippingPlaneRef:ReadRef<ClippingPlaneConfig|undefined>;
    clippingSectionsRef:ReadRef<readonly ClippingSectionState[]|undefined>;
    draftingLayer:DraftingLayer;
    annotationsRef:ReadRef<readonly DraftingAnnotation[]>;
    denseOrbit:ReadRef<ReturnType<typeof createDenseOrbitPass>>;
    sunOrbitModel:ReadRef<boolean>;
    sceneLightsRef:ReadRef<readonly SceneLight[]|undefined>;
    showCameraGuideRef:ReadRef<boolean>;
    aidsRef:ReadRef<ModelingAids>;
  };

export function startViewportFrames(
  { mount, renderer, scene, model, panes, gumball, sunOrbit, pilotSlot, firstGumballPaint, gumballShaders, firstCadShaders, withPaneGrid }: ViewportFrameScene,
  ports:ViewportFrameLoopPorts,
) {
  const {
    orbitingRef,pointerOwner,cancelHandleDrag,downInfoRef,ctrlDollyRef,finishGripDrag,setMarquee,updateControlsEnabled,
    quadFrames,gumballRef,sceneRef,activePaneRef,previewOrbit,selectedRef,applyEffectivePixelRatio,turntableRef,
    gumballDraggingRef,gripDragRef,canPaintOnlyMarquee,cloudDomeRef,gfxQualityRef,displayModeRef,optionsRef,
    interactionProfileRef,keyLightRef,sessionRef,gumballCenterDragRef,gumballNumericRef,subObjectDragRef,faceMask,
    idleMeshIds,curveRecordsRef,appliedIdleCurveSelection,selectedCurveRef,previewGroupRef,previewFrame,layoutRef,
    cameraPresetRef,selectedLightIdRef,selectedAnnotationIdRef,auxDragRef,gumballSnapshotRef,subObjectRef,pointsOnRef,
    modelRef,staticOrbitKey,paneRectForPreset,exactUi,clippingPlaneRef,clippingSectionsRef,recordsRef,draftingLayer,kernelDisplayRef,
    annotationsRef,denseOrbit,sunOrbitModel,sceneLightsRef,showCameraGuideRef,aidsRef
  }=ports;
    const unbindGumballFrames=bindGumballPreviewFrames(scene,quadFrames.afterNextDrawOpportunity);
    const nativeSun=createNativeSunReuse(),nativeOcclusion=createNativeDisplayOcclusionV2(quadFrames.invalidate);
    renderer.domElement.addEventListener("webglcontextrestored",nativeSun.invalidate);
    renderer.domElement.addEventListener("webglcontextlost",nativeOcclusion.invalidate);
    renderer.domElement.addEventListener("webglcontextrestored",nativeOcclusion.invalidate);
    const blueprintFills=blueprintOpaquePreviewBatch(model);
    const renderPane=(preset:CameraPreset,camera:THREE.Camera)=>withPaneGrid(preset,()=>{
      const display=kernelDisplayRef.current, draw=()=>{
        const sun=keyLightRef.current;
        const eligible=display && layoutRef.current==="single" && preset==="perspective" &&
          displayModeRef.current==="shaded" && !sessionRef.current && !gripDragRef.current &&
          !gumballDraggingRef.current && !gumballSnapshotRef.current && !auxDragRef.current &&
          !subObjectRef.current && !pointsOnRef.current && !faceMask.current && !previewGroupRef.current?.children.length &&
          previewFrame.current===null && !clippingPlaneRef.current?.enabled &&
          !clippingSectionsRef.current?.some(section=>section.enabled) && !sceneLightsRef.current?.length &&
          renderer.clippingPlanes.length===0 && renderer.shadowMap.enabled && renderer.shadowMap.autoUpdate && !renderer.shadowMap.needsUpdate &&
          renderer.shadowMap.type===THREE.PCFSoftShadowMap;
        const submit=()=>blueprintFills.draw(camera,!editing&&displayModeRef.current==="shaded"&&
          !selectedRef.current.length&&renderer.sortObjects&&!renderer.getRenderTarget()&&!renderer.clippingPlanes.length&&
          !clippingPlaneRef.current?.enabled&&!clippingSectionsRef.current?.some(s=>s.enabled),
        ()=>renderer.render(scene,camera));
        if(eligible) nativeSun.render(scene,camera,sun??undefined,submit,renderer.info.render);
        else {nativeSun.invalidate();submit();}
      };
      // The native display is a scene sibling of modelGroup. Apply LOD only
      // inside this pane draw; exact pick residents and other panes stay full.
      const editing=!!(sessionRef.current||gripDragRef.current||gumballDraggingRef.current||
        gumballSnapshotRef.current||auxDragRef.current||subObjectDragRef.current.active||subObjectDragRef.current.edit||pointsOnRef.current||
        faceMask.current||previewGroupRef.current?.children.length||previewFrame.current!==null);
      const height=layoutRef.current==="4view"?paneRectForPreset(preset,mount.clientWidth||1,mount.clientHeight||1).height:mount.clientHeight||1;
      // A conservative occlusion receipt is only for an idle shaded pane.
      // Explicit selection and editing/section/ghost modes retain full draw authority.
      const occlusionReady=!!display&&gfxQualityRef.current.lodEnabled&&displayModeRef.current==="shaded"&&
        !editing&&!orbitingRef.current&&!turntableRef.current&&pointerOwner.mode==="idle"&&!downInfoRef.current&&
        !selectedRef.current.length&&!selectedCurveRef.current.length&&!exactUi.current.exactGumballSelectionV2?.selection.targets.length&&
        !subObjectRef.current&&!subObjectDragRef.current.copy&&!clippingPlaneRef.current?.enabled&&
        !clippingSectionsRef.current?.some(section=>section.enabled);
      if(!occlusionReady)nativeOcclusion.invalidate();
      // Shaded/Concept retain shadowMap.enabled even when the user disables
      // the sun. Only the known no-caster path can defer offscreen proxies.
      const sun=keyLightRef.current;
      const noShadows=!renderer.shadowMap.enabled||(!!sun&&!sun.castShadow&&!sceneLightsRef.current?.length&&
        !scene.children.some(child=>child.name==="sceneLights"||(child instanceof THREE.Light&&child.castShadow)));
      const demandCamera=noShadows&&gfxQualityRef.current.lodEnabled?camera:undefined;
      let sampled=false;
      if(display)display.renderBodies(draw,editing?undefined:{camera,viewportHeightPx:height,quality:gfxQualityRef.current,
        navigation:orbitingRef.current&&pointerOwner.mode==="orbiting"&&preset===activePaneRef.current&&preset==="perspective"},
        occlusionReady?(pairs,submit)=>{sampled=true;return nativeOcclusion.render({renderer,scene,camera,enabled:true},pairs,submit);}:undefined,demandCamera);
      else draw();
      if(occlusionReady&&!sampled)nativeOcclusion.invalidate();
    });
    /* --- render loop: ONE renderer, scissor-tested panes --- */
    let raf = 0;
    let lastFrameTime = performance.now();
    let lastDrawEnd = -Infinity;
    const cameraGuide=createRhinoCameraGuide(scene);
    const cadBatch=perspectiveCadBatch(model);
    let lastOrbiting = orbitingRef.current;
    const takeLod = createSettledLodGate();
    const cameraSettled = createCameraSettledCheck();
    let lodFrame = 0;
    let lodLastMs = 0;
    let lodSettling = false;
    /* Orbit-perf guard: while the camera orbits, the full-model LOD walk
       (below) is deferred — a transient dip like dynamic resolution —
       and runs on the first post-orbit frame, so the settled view
       matches the eager path. */
    let lodPendingAfterOrbit = false;
    const removeFocusListeners = listenViewportFocusLoss(window, document, () => {
      if (pointerOwner.mode === "dragging") cancelHandleDrag();
      else if (pointerOwner.cancel("canvas")) {
        downInfoRef.current = null;
        ctrlDollyRef.current = null;
        finishGripDrag();
        setMarquee(null);
        updateControlsEnabled();
      }
    }, orbitingRef, () => { lodPendingAfterOrbit = true; }, quadFrames.invalidate);
    /* Reused scratch objects for the turntable / cloud-dome math below. */
    const turntableOffset = new THREE.Vector3();
    const turntableSpherical = new THREE.Spherical();
    const turntablePos = new THREE.Vector3();
    const cloudSunDir = new THREE.Vector3();
    const marqueeSkyTime = createMarqueeSkyClock();
    const marqueeSkyCameraSettled = createCameraSettledCheck();
    /* Per-pane gumball refresh: update() rebases scale/billboards for
       the given camera, so it must run for every rendered pane. */
    const updateGumballForCamera = (camera: THREE.PerspectiveCamera | THREE.OrthographicCamera) => {
      gumballRef.current?.update(camera);
      sceneRef.current?.userData.assetGumball?.update(camera);
    };
    const loop = () => {
      raf = requestAnimationFrame(loop);
      const now = performance.now();
      const dt = Math.min(Math.max((now - lastFrameTime) / 1000, 0), 0.1);
      lastFrameTime = now;
      const w = mount.clientWidth || 1;
      const h = mount.clientHeight || 1;
      const active = panes.get(activePaneRef.current);
      previewOrbit.current?.update(orbitingRef.current, selectedRef.current);
      if (orbitingRef.current !== lastOrbiting) {
        lastOrbiting = orbitingRef.current;
        applyEffectivePixelRatio(renderer);
        if (lastOrbiting) {
          /* Orbit start: defer the LOD walk until the first post-orbit
             frame (below). Shadow-map behavior is untouched, so there
             is no frozen state to restore if an orbit-end is missed. */
          lodPendingAfterOrbit = true;
        }
      }
      /* Turntable: smooth perspective azimuth orbit (~0.24 rad/s, dt-based),
         paused while the user drags the camera / gumball / a PointsOn grip. */
      if (
        turntableRef.current &&
        !gumballDraggingRef.current &&
        !gripDragRef.current &&
        !ctrlDollyRef.current &&
        !downInfoRef.current
      ) {
        const persp = panes.get("perspective");
        if (persp && persp.camera instanceof THREE.PerspectiveCamera) {
          const offset = turntableOffset.copy(persp.camera.position).sub(persp.target);
          if (offset.lengthSq() > 1e-12) {
            const spherical = turntableSpherical.setFromVector3(offset);
            spherical.theta += 0.24 * dt;
            persp.camera.position.copy(persp.target).add(turntablePos.setFromSpherical(spherical));
            persp.camera.lookAt(persp.target);
            persp.controls.target.copy(persp.target);
          }
        }
      }
      if (active && !gumballDraggingRef.current && !(downInfoRef.current?.button === 0 && !downInfoRef.current.orbitRecords)) active.controls.update();

      const down = downInfoRef.current;
      const domOnlyMarquee = !!down?.domOnlyMarquee && canPaintOnlyMarquee(down);
      // Preserve the decorative sky only when the camera is independently
      // settled. Damping/dolly, tools and other live work keep their own
      // render signals; pausing this clock does not pause the renderer.
      const canPauseSky = domOnlyMarquee && !lodPendingAfterOrbit && !!active &&
        marqueeSkyCameraSettled(active.camera);
      /* Wave P-4H2: volumetric cloud dome follows the active camera. */
      const dome = cloudDomeRef.current;
      let driftingClouds = false;
      if (dome) {
        const q = gfxQualityRef.current;
        // Zero is the slider's static sky, not a missing legacy preference.
        const speed = cloudDriftSpeed(q.cloudSpeed);
        const mode = displayModeRef.current;
        const trayColor = sketchUpTrayBackground(optionsRef.current,interactionProfileRef.current,mode);
        const showClouds = !sceneRef.current?.userData.hdri && !trayColor && q.volumetricClouds &&
          (mode === "rendered" || mode === "concept" || mode === "shaded");
        dome.mesh.visible = showClouds;
        const pauseSky = showClouds && speed > 0 && canPauseSky;
        const skyTime = marqueeSkyTime(now, pauseSky);
        driftingClouds = showClouds && speed > 0 && !pauseSky;
        if (showClouds && active && !pauseSky) {
          const sunDir = keyLightRef.current
            ? cloudSunDir.copy(keyLightRef.current.position).normalize()
            : cloudSunDir.set(0.45, -0.35, 0.82);
          dome.update({
            elapsedSec: (skyTime / 1000) * speed,
            sunDirection: sunDir,
            coverage: q.cloudCoverage,
            speed,
            cameraPos: active.camera.position,
            skyStyle: mode === "concept" ? "concept" : "day",
          });
        }
      }

      // Leave RAF + controls running. Reuse the preserved image only for a
      // settled, unattended single view or the existing static quad composite.
      const moving = !!turntableRef.current || orbitingRef.current || lodPendingAfterOrbit ||
        gumballDraggingRef.current || !!gripDragRef.current || !!ctrlDollyRef.current || (!!down && !domOnlyMarquee);
      const session = sessionRef.current;
      const nativePrimitive = !!session && "exactPrimitiveOwner" in session &&
        typeof session.exactPrimitiveOwner === "function";
      const inputDriven = !!(nativePrimitive || session?.exactDocumentPoint || session?.exactCurveConstruction) &&
        !session?.exactPencilReset && !session?.exactPencilDrag && !session?.componentTransform;
      const continuousTool = !!session && !inputDriven;
      const live = moving || driftingClouds || !!session; // Keep previous draw-pass eligibility.
      const cadenceMode = displayModeRef.current === "shaded" || displayModeRef.current === "wireframe";
      // Only the decorative backdrop uses the idle cadence. Pointer input,
      // a new ghost, commit, camera movement or any explicit invalidation
      // still wakes the full frame. Count from the last completed draw so a
      // slow driver leaves an opportunity to process input between sky frames.
      if (cadenceMode && driftingClouds && !moving && !continuousTool && now - lastDrawEnd >= 1000 / 15)
        quadFrames.invalidate();
      // One selected mesh among ordinary opaque Shaded meshes. orbitEdge excludes anchored,
      // preview, locked and preset-material meshes. Selection changes invalidate
      // via the React effect; canvas capture wakes hover even over a handle.
      const settledHandles = !gumball.dragging && !gumballCenterDragRef.current &&
        !gumballNumericRef.current && !subObjectDragRef.current.edit && !faceMask.current;
      const idleSelection = gumball.root.visible && settledHandles && selectedRef.current.length === 1 &&
        idleMeshIds.current?.has(selectedRef.current[0]) && !curveRecordsRef.current.length;
      // Curve count is not activity. Reuse a settled frame only when this
      // exact, already-painted standalone Line/Arc selection was certified.
      const idleCurves = settledHandles && !selectedRef.current.length &&
        appliedIdleCurveSelection.current === selectedCurveRef.current &&
        !previewGroupRef.current?.children.length && previewFrame.current === null;
      const frame = quadFrames.take(now, moving || continuousTool || (driftingClouds && !cadenceMode) ||
        (layoutRef.current !== "4view" && (
        (displayModeRef.current !== "shaded" && displayModeRef.current !== "wireframe") ||
        !active || active.preset !== cameraPresetRef.current || (!!selectedRef.current.length && !idleSelection) ||
        (!!selectedCurveRef.current.length && !idleCurves) || !!selectedLightIdRef.current || !!selectedAnnotationIdRef.current ||
        !!auxDragRef.current || !!gumballSnapshotRef.current || !!subObjectRef.current || !!pointsOnRef.current ||
        !cameraSettled(active.camera) // Pointer events already invalidate the preserved frame in quadFrames.listen.
      )));
      // A selection/model edit can land inside the LOD throttle window.
      // Allow one final pass when that window closes before staying idle.
      if (frame === "skip" && (!lodSettling || now - lodLastMs <= 120)) return;
      lodSettling = frame === "wake";

      /* Wave P-4H2: distance/screen-space LOD + small-feature culling,
         throttled to ~8 frames / 120ms so it costs nothing per frame.
         Orbit-perf: that pass traverses every model object and forces a
         matrix-world update, so while the user is orbiting it is deferred
         wholesale (pending flag) and runs once on the first post-orbit
         frame at the settled camera — same function, same camera, and a
         fresh selection set from the live selection ref, hence identical
         final visibility and shadows. */
      lodFrame += 1;
      if (modelRef.current && active && (lodPendingAfterOrbit || lodFrame % 8 === 0 || now - lodLastMs > 120)) {
        if (orbitingRef.current) {
          lodPendingAfterOrbit = true;
        } else {
          // The LOD cache is independent of the preserved frame gate.
          // A model rebuild rotates this token; a drag invalidates it.
          const settledKey = layoutRef.current !== "4view" && !lodPendingAfterOrbit &&
            !selectedRef.current.length && !selectedCurveRef.current.length &&
            !gumballDraggingRef.current && !gumballSnapshotRef.current &&
            !sessionRef.current && !gripDragRef.current && !ctrlDollyRef.current &&
            !downInfoRef.current && !turntableRef.current && !dome?.mesh.visible
            ? staticOrbitKey.current : undefined;
          lodPendingAfterOrbit = false;
          lodLastMs = now;
          lodSettling = false;
          const quadViews = layoutRef.current === "4view" ? FOUR_PRESETS.flatMap(preset => {
            const pane = panes.get(preset);
            if (!pane) return [];
            return [{ camera: pane.camera, viewportHeightPx: paneRectForPreset(preset, w, h).height }];
          }) : [];
          const lodCamera = quadViews[0]?.camera ?? active.camera;
          const lodHeight = quadViews[0]?.viewportHeightPx ?? h;
          if (takeLod(now, settledKey, lodCamera, lodHeight, gfxQualityRef.current)) {
            // LOD owns normal visibility. Preserve its latest decision behind
            // the candidate shell without ever drawing both at once.
            faceMask.current?.restore();
            applySceneLodAndCulling(
              modelRef.current,
              lodCamera,
              lodHeight,
              gfxQualityRef.current,
              new Set(selectedRef.current),
              quadViews.slice(1),
            );
            faceMask.current?.hide();
          }
        }
      }

      const staticKey = orbitingRef.current && !gumballDraggingRef.current &&
        !gumballSnapshotRef.current && !selectedRef.current.length && !selectedCurveRef.current.length
        ? staticOrbitKey.current : undefined;
      const repaintGizmo=firstGumballPaint.draw(gumball.root,exactUi.current.exactGumballSelectionV2?.selection.targets[0]?.id,prepareGizmo=>{
      if (layoutRef.current !== "4view") {
        const pane = panes.get(cameraPresetRef.current) ?? active;
        if (!pane) return false;
        prepareGizmo(()=>updateGumballForCamera(pane.camera));
        renderer.setScissorTest(false);
        renderer.setViewport(0, 0, w, h);
        const drawPilot=CAD_DISPLAY_PILOT&&pilotSlot?()=>{
          if(pilotSlot.state!=="retired"){
            // One certified subset of ordinary scenes. This is never the
            // offscreen capture, four views, hit testing, or an edit pass.
            const top=pilotSlot.allowed&&pilotSlot.ordinaryAnnotations&&pane.preset==="top"&&
              cameraPresetRef.current==="top"&&active?.preset==="top"&&
              (displayModeRef.current==="wireframe"||displayModeRef.current==="shaded")&&settledHandles&&
              !selectedRef.current.length&&!gumballSnapshotRef.current&&!auxDragRef.current&&!subObjectRef.current&&
              !pointsOnRef.current&&!selectedLightIdRef.current&&!selectedAnnotationIdRef.current&&
              !clippingPlaneRef.current?.enabled&&!clippingSectionsRef.current?.some(section=>section.enabled)&&
              !previewGroupRef.current?.children.length&&previewFrame.current===null;
            // The previously verified trusted Rhino Top RMB receipt protects
            // curves only. Text stays native for every moving-camera frame.
            const pan=top&&down?.selectedCadTopPan&&down.navigationDragged&&down.orbitRecords===recordsRef.current&&
              !down.sunOrbitInterrupted&&pointerOwner.mode==="orbiting"&&orbitingRef.current&&
              interactionProfileRef.current==="rhino"&&active?.controls.enabled&&active.controls.enablePan&&
              !down.sessionAtDown&&!sessionRef.current&&!driftingClouds&&!turntableRef.current&&
              !ctrlDollyRef.current&&!gripDragRef.current&&!gumballDraggingRef.current&&!gumballRef.current?.dragging;
            const still=top&&!live&&!down;
            const curves=!!(pilotSlot.curveSource&&(still||pan)&&
              selectedCurveRef.current.length===pilotSlot.curveSource.records.length);
            const text=!!(still&&draftingLayer.group&&annotationsRef.current.length>=512);
            if(!pilotSlot.pilot&&(curves||text))
              loadCadPilotSlot(pilotSlot,()=>import("./cadDisplayPilot"),quadFrames.invalidate);
            const pilot=pilotSlot.pilot;
            if(pilot){
              if(!text)pilot.text.dispose(); // avoid holding stale/source or moving-view copies
              if(curves||text){
                const ordinary=()=>renderPane(pane.preset,pane.camera);
                const drawText=text?()=>pilot.text.render(renderer,scene,pane.camera,draftingLayer.group??undefined,
                  true,selectedAnnotationIdRef.current,ordinary):ordinary;
                if(curves)pilot.curves.render(scene,pane.camera,selectedCurveRef.current,drawText);
                else drawText();
                return true;
              }
            }
          }
          return false;
        }:undefined;
        const draw = (key?: object) => {
          const ordinary = () => {
            if (key) model.renderViews([pane.camera], camera => renderPane(pane.preset,camera), key);
            else if (!CAD_DISPLAY_PILOT||!drawPilot?.()) renderPane(pane.preset,pane.camera);
          };
          // Camera-only Concept drawing keeps resident source curves available
          // for picking. Other views, editing ghosts and clipping stay ordinary.
          const cameraOnly=pane.preset === "perspective" && pane.camera instanceof THREE.PerspectiveCamera &&
              settledHandles && !sessionRef.current && !gripDragRef.current && !gumballDraggingRef.current &&
              !gumballSnapshotRef.current && !auxDragRef.current && !subObjectRef.current && !pointsOnRef.current &&
              !clippingPlaneRef.current?.enabled && !clippingSectionsRef.current?.some(section=>section.enabled) &&
              !previewGroupRef.current?.children.length && previewFrame.current === null;
          const native=kernelDisplayRef.current;
          if(cameraOnly && pane.camera instanceof THREE.PerspectiveCamera && displayModeRef.current === "concept"){
            const camera=pane.camera,draw=()=>renderPane(pane.preset,camera);
            const drawCurves=()=>cadBatch.render(camera,draw,ordinary);
            if(native)native.renderCurves(drawCurves);else drawCurves();
          }else if(cameraOnly && displayModeRef.current==="shaded" && native && orbitingRef.current && pointerOwner.mode==="orbiting"){
            // Exact native curves use the same proven draw-only buffer path
            // during camera navigation; original hit/selection wires remain.
            native.renderCurves(ordinary);
          }else ordinary();
        };
        const down = downInfoRef.current, pass = denseOrbit.current;
        if (pass && orbitingRef.current && down?.navigationDragged && down.orbitRecords === recordsRef.current &&
            down.pane === "perspective" && pane.camera instanceof THREE.PerspectiveCamera &&
            displayModeRef.current === "shaded" && gfxQualityRef.current.lodEnabled &&
            !down.interactive && !sessionRef.current && !gripDragRef.current && !ctrlDollyRef.current &&
            !gumballDraggingRef.current && !gumballSnapshotRef.current && !turntableRef.current &&
            !subObjectRef.current && !pointsOnRef.current && !clippingPlaneRef.current?.enabled &&
            !clippingSectionsRef.current?.some(section => section.enabled)) {
          // Mesh selection changes materials and edge visibility, not transforms.
          // This dense orbit excludes live edits; the Gumball is a scene sibling.
          const key = selectedCurveRef.current.length ? undefined : staticOrbitKey.current;
          const sun = keyLightRef.current;
          const view = pane.camera;
          const stableSun = staticKey && sun && sunOrbitModel.current && down.interactionProfile === "rhino" &&
            interactionProfileRef.current === "rhino" && down.button === 2 && !down.sunOrbitInterrupted &&
            !sceneLightsRef.current?.length && !faceMask.current && previewFrame.current === null &&
            renderer.shadowMap.enabled && renderer.shadowMap.autoUpdate && !renderer.shadowMap.needsUpdate &&
            renderer.shadowMap.type === THREE.PCFSoftShadowMap;
          pass(view, h, gfxQualityRef.current.lodEdgeCullPx, selectedRef.current, () =>
            sunOrbit.render(stableSun ? { key:staticKey, camera:view, sun, model, records:recordsRef.current } : undefined,
              () => draw(key)));
        } else {
          sunOrbit.invalidate();
          const display=ports.kernelDisplayRef.current;
          if(sessionRef.current?.exactPencilReset&&display)display.pencilBatch.draw(()=>draw(staticKey));
          else draw(staticKey);
        }
      } else {
        if(CAD_DISPLAY_PILOT)pilotSlot?.pilot?.text.dispose();
        sunOrbit.invalidate();
        renderer.setScissorTest(true);
        let drew=false;
        const perspective=panes.get("perspective");
        cameraGuide.prepare(showCameraGuideRef.current,perspective?.camera,perspective?.target);
        model.renderViews(FOUR_PRESETS, (preset) => {
          const pane = panes.get(preset);
          if (!pane) return;
          drew=true;
          setQuadPaneSurface(renderer, preset);
          prepareGizmo(()=>updateGumballForCamera(pane.camera));
          cameraGuide.draw(preset,()=>renderPane(pane.preset,pane.camera));
        }, staticKey);
        renderer.setScissorTest(false);
        return drew;
      }
      return true;
      });
      lastDrawEnd = performance.now();
      if(repaintGizmo)quadFrames.invalidate();
      if(active&&mount.clientWidth>0&&mount.clientHeight>0)firstCadShaders.afterDraw(active.camera,()=>!document.hidden&&!sessionRef.current&&pointerOwner.mode==="idle");
      if(active&&aidsRef.current.gumball&&mount.clientWidth>0&&mount.clientHeight>0)gumballShaders.afterDraw(active.camera);
    };
    loop();
    return {
      stop() { cancelAnimationFrame(raf); blueprintFills.replace([]); unbindGumballFrames(); cameraGuide.dispose(); renderer.domElement.removeEventListener("webglcontextrestored",nativeSun.invalidate);
        renderer.domElement.removeEventListener("webglcontextlost",nativeOcclusion.invalidate);
        renderer.domElement.removeEventListener("webglcontextrestored",nativeOcclusion.invalidate);nativeOcclusion.dispose(); },
      removeFocusListeners,
    };
  }
