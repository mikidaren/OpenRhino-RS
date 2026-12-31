import { useEffect, type MutableRefObject as Ref } from "react";
import * as THREE from "three";
import type { CameraPreset, DisplayMode, ModelingAids, RhinoOptionsState } from "../types/blueprint";
import type { CPlaneState } from "./cplane";
import type { ViewportSceneResources } from "./viewportSceneResources";
import { createCadReferenceRenderOwner, type CadReferenceRenderState } from "./cadReferenceRenderOwner";
import { newCadPilotSlot, releaseCadPilotSlot, type CadPilotSlot } from "./cadPilotSlot";
import { admitsCadPilotGpu } from "./cadPilotGpu";
import { createPaneCameras } from "./cameraController";
import { shouldUseStudioEnvironment, bakeProceduralStudioEnvironment } from "./studioEnv";
import { buildCPlaneGrid, buildGroundShadowCatcher, buildOriginAxes, withPaneCPlaneGrid } from "./grid";
import { createVolumetricCloudDome } from "./graphicsQuality";
import { isSoftwareRenderer } from "./softwareRenderer";
import { MultiViewModel } from "./multiViewModel";
import { KernelReadDisplay } from "./kernelReadDisplay";
import { createReferencePlanes } from "./referencePlanes";
import { createSunOrbitReuse } from "./sunOrbit";
import {createFirstCadShaderWarmup} from "./firstCadShaderWarmup";
import { createGumballShaderWarmup } from "./gumballShaderWarmup";
import { createGumballFirstPaintGate } from "./gumballFirstPaint";
import type { mountViewportGumball } from "./viewportGumballController";
import type { createQuadFrameGate } from "./quadFrameGate";
import type { useViewportCameraRig } from "./useViewportCameraRig";
import { perspectiveCadBatch } from "./perspectiveCadCurveBatch";
import { disposeObject } from "./constants";

export const CAD_DISPLAY_PILOT = import.meta.env.VITE_TOMO3D_CAD_DISPLAY_PILOT === "1";
export const cadPilotByRenderer = CAD_DISPLAY_PILOT ? new WeakMap<THREE.WebGLRenderer, CadPilotSlot>() : undefined;

export type ViewportFrameScene = {
  mount: HTMLDivElement; renderer: THREE.WebGLRenderer; scene: THREE.Scene;
  model: MultiViewModel; panes: ReturnType<typeof createPaneCameras>;
  gumball: ReturnType<typeof mountViewportGumball>["gumball"];
  gumballShaders: ReturnType<typeof createGumballShaderWarmup>;
  firstCadShaders:ReturnType<typeof createFirstCadShaderWarmup>;
  firstGumballPaint: ReturnType<typeof createGumballFirstPaintGate>;
  sunOrbit: ReturnType<typeof createSunOrbitReuse>; pilotSlot?: CadPilotSlot;
  withPaneGrid<T>(preset:CameraPreset,draw:()=>T):T;
};

type HostBindings = {
  displayMode: DisplayMode; displayModeRef: Ref<DisplayMode>; optionsRef: Ref<RhinoOptionsState>; cplaneRef: Ref<CPlaneState>; aidsRef: Ref<ModelingAids>;
  quadFrames: ReturnType<typeof createQuadFrameGate>; setSoftwareRenderer(value: boolean): void;
  setCadRenderState(value: CadReferenceRenderState): void; updateCadPilotScene(slot: CadPilotSlot): void;
  mountGumball(scene: THREE.Scene, domElement: HTMLCanvasElement): ReturnType<typeof mountViewportGumball>;
  isDomOnlyMarqueeMove(event: PointerEvent): boolean; clearGrip(): void; finishInteractions(): void;
  clearDisplayCaches(): void; clearPushPullPreview(): void;
  startFrames(scene: ViewportFrameScene): { stop(): void; removeFocusListeners(): void };
};

/** Mount exactly one GL renderer per canvas. Register Gumball capture before OrbitControls,
 * size every camera before the first draw, and revoke inputs before retiring scene resources. */
type SceneCamera = Pick<ReturnType<typeof useViewportCameraRig>, "applyEffectivePixelRatio" | "fitReadyCad" |
  "syncCadRenderOwner" | "syncCameraSizes" | "updateControlsEnabled" | "resetCadFit">;

export function useViewportSceneHost(resources: ViewportSceneResources, camera: SceneCamera, bindings: HostBindings) {
  // Host bindings read live refs. A prop change must never replace the canvas or its GL context.
  useEffect(() => mountViewportSceneHost(resources, camera, bindings), []);
}

export function mountViewportSceneHost(resources: ViewportSceneResources,
  { applyEffectivePixelRatio, fitReadyCad, syncCadRenderOwner, syncCameraSizes, updateControlsEnabled, resetCadFit }: SceneCamera,
  { displayMode, displayModeRef, optionsRef, cplaneRef, aidsRef, quadFrames, setSoftwareRenderer, setCadRenderState, updateCadPilotScene,
    mountGumball, isDomOnlyMarqueeMove, clearGrip, finishInteractions, clearDisplayCaches, clearPushPullPreview, startFrames }: HostBindings) {
  const {
    canvasWrapRef, rendererRef, kernelDisplayRef, sceneRef, cadRenderOwnerRef,
    referencePlanesRef, studioEnvTextureRef, modelRef, gridRef, pivotRef, gumballRef, panesRef,
    appliedIdleCurveSelection, idleMeshIds, recordsRef, curveRecordsRef, pickCurvesRef,
    ambientRef, keyLightRef, cloudDomeRef, syncSizesRef, previewGroupRef, smartTrackGroupRef,
    subObjectGroupRef, pushPullPreviewRef, shadowCatcherRef, axesGroupRef, hemiRef,
    pointsOnGroupRef, clipGizmoGroupRef, orbitingRef, staticOrbitKey
  } = resources;
  const mount = canvasWrapRef.current;
  if (!mount) return;

  let renderer: THREE.WebGLRenderer;
  try {
    renderer = new THREE.WebGLRenderer({
      antialias: true,
      powerPreference: "high-performance",
      preserveDrawingBuffer: true,
    });
  } catch (error) {
    // Catch only initial context creation; later scene failures must stay visible.
    console.error("TOMO3D: viewport renderer initialization failed", error);
    const alert = mount.ownerDocument.createElement("div");
    alert.setAttribute("role", "alert");
    alert.style.cssText = "position:absolute;inset:0;display:grid;place-content:center;padding:2rem;text-align:center;z-index:1";
    alert.textContent = optionsRef.current.appearance.language === "zh-CN"
      ? "无法初始化 WebGL 2，三维预览和拾取不可用。请启用浏览器图形加速，或在支持 WebGL 2 的浏览器中重新打开。"
      : "WebGL 2 could not start. 3D preview and picking are unavailable. Enable graphics acceleration or reopen in a browser that supports WebGL 2.";
    mount.appendChild(alert);
    return () => alert.remove();
  }
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  applyEffectivePixelRatio(renderer);
  renderer.setSize(mount.clientWidth || 1, mount.clientHeight || 1);
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.localClippingEnabled = true;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  const sunOrbit = createSunOrbitReuse();
  renderer.domElement.addEventListener("webglcontextlost", sunOrbit.invalidate);
  renderer.domElement.addEventListener("webglcontextrestored", sunOrbit.invalidate);
  mount.appendChild(renderer.domElement);
  renderer.domElement.style.display = "block";
  renderer.domElement.dataset.modelViewport = "true";
  renderer.domElement.tabIndex = -1;
  rendererRef.current = renderer;
  const updateGraphicsStatus = () => setSoftwareRenderer(isSoftwareRenderer(renderer.getContext()));
  updateGraphicsStatus();
  renderer.domElement.addEventListener("webglcontextrestored", updateGraphicsStatus);

  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x191c22);
  sceneRef.current = scene;
  referencePlanesRef.current = createReferencePlanes(scene, quadFrames.invalidate);
  const cadOwner = createCadReferenceRenderOwner(scene, state => {
    setCadRenderState(state);
    quadFrames.invalidate();
    if (state === "ready") fitReadyCad();
  });
  cadRenderOwnerRef.current = cadOwner;
  const gl=CAD_DISPLAY_PILOT?renderer.getContext():undefined;
  const pilotSlot=CAD_DISPLAY_PILOT&&typeof WebGL2RenderingContext!=="undefined"&&
    gl instanceof WebGL2RenderingContext&&admitsCadPilotGpu(gl)?newCadPilotSlot():undefined;
  if(CAD_DISPLAY_PILOT&&pilotSlot){updateCadPilotScene(pilotSlot);cadPilotByRenderer?.set(renderer,pilotSlot);}
  const cadContextLost = CAD_DISPLAY_PILOT&&pilotSlot?()=>{
    cadOwner.contextLost();
    releaseCadPilotSlot(pilotSlot);
  }:()=>cadOwner.contextLost();
  const cadContextRestored = () => cadOwner.contextRestored();
  renderer.domElement.addEventListener("webglcontextlost",cadContextLost);
  renderer.domElement.addEventListener("webglcontextrestored",cadContextRestored);
  syncCadRenderOwner();


  /* Q-10B: procedural Studio PBR environment (PMREM-baked, no HDRI URLs).
     Graceful fallback: bake returns null when PMREM is unsupported. */
  if (shouldUseStudioEnvironment(displayModeRef.current)) {
    const studioTex = bakeProceduralStudioEnvironment(renderer);
    if (studioTex) {
      studioEnvTextureRef.current = studioTex;
      scene.environment = studioTex;
    }
  }

  /* Lights: hemisphere + warm key + cool rim + fill (+ ambient for Rendered) */
  const hemi = new THREE.HemisphereLight(0xdfe9ff, 0x33291d, 1.05);
  scene.add(hemi);
  hemiRef.current = hemi;
  const ambient = new THREE.AmbientLight(0xfff1dd, 0.35);
  scene.add(ambient);
  ambientRef.current = ambient;
  const key = new THREE.DirectionalLight(0xfff2df, 2.4);
  key.position.set(55, -42, 85);
  key.castShadow = false;
  key.shadow.mapSize.set(2048, 2048);
  key.shadow.camera.left = -90;
  key.shadow.camera.right = 90;
  key.shadow.camera.top = 90;
  key.shadow.camera.bottom = -90;
  key.shadow.camera.near = 1;
  key.shadow.camera.far = 400;
  key.shadow.bias = -0.0005;
  key.target.position.set(0, 0, 0);
  scene.add(key);
  scene.add(key.target);
  keyLightRef.current = key;
  const rim = new THREE.DirectionalLight(0x7fb4ff, 1.15);
  rim.position.set(-60, 44, 26);
  scene.add(rim);
  const fill = new THREE.DirectionalLight(0xffffff, 0.4);
  fill.position.set(-20, -60, 30);
  scene.add(fill);

  /* Rhino-style XY construction plane grid (Z = 0), rebuilt live from options.grid */
  const initialOpts = optionsRef.current;
  const gridGroup = buildCPlaneGrid(initialOpts?.grid, false, cplaneRef.current, displayMode);
  gridGroup.visible = aidsRef.current.showGrid && (initialOpts?.grid.showGrid ?? true);
  scene.add(gridGroup);
  gridRef.current = gridGroup;

  /* XYZ axes: red X, green Y, blue Z (visibility follows options.grid.showAxes) */
  const axesGroup = buildOriginAxes();
  axesGroup.visible = initialOpts?.grid.showAxes ?? true;
  scene.add(axesGroup);
  axesGroupRef.current = axesGroup;

  /* Ground shadow-catcher (Rendered/Arctic architectural sun shadows on site) */
  const shadowCatcher = buildGroundShadowCatcher();
  scene.add(shadowCatcher);
  shadowCatcherRef.current = shadowCatcher;

  /* Wave P-4H2: procedural volumetric cloud sky dome (quality-gated). */
  const cloudDome = createVolumetricCloudDome(2400);
  cloudDome.mesh.visible = false;
  scene.add(cloudDome.mesh);
  cloudDomeRef.current = cloudDome;

  /* Sub-object highlight + live PushPull replacement shell. */
  const subObjectGroup = new THREE.Group();
  subObjectGroup.name = "RhinoSubObjectHighlight";
  scene.add(subObjectGroup);
  subObjectGroupRef.current = subObjectGroup;
  const pushPullGroup = new THREE.Group();
  pushPullGroup.name = "RhinoPushPullPreview";
  scene.add(pushPullGroup);
  pushPullPreviewRef.current = pushPullGroup;

  const model = new MultiViewModel();
  model.name = "Tomo3DModel";
  scene.add(model);
  modelRef.current = model;
  const kernelDisplay=new KernelReadDisplay(quadFrames.invalidate);
  kernelDisplay.setMode(displayModeRef.current);
  scene.add(kernelDisplay.group);
  kernelDisplayRef.current=kernelDisplay;

  /* Live rubber-band preview group for interactive commands. */
  const previewGroup = new THREE.Group();
  previewGroup.name = "RhinoInteractivePreview";
  scene.add(previewGroup);
  previewGroupRef.current = previewGroup;

  /* Q-9B: SmartTrack guide rays + SmartPoint ring markers (dedicated
     group so preview rebuilds never wipe the live guides). */
  const smartTrackGroup = new THREE.Group();
  smartTrackGroup.name = "RhinoSmartTrack";
  scene.add(smartTrackGroup);
  smartTrackGroupRef.current = smartTrackGroup;


  const { pivot, gumball } = mountGumball(scene, renderer.domElement);
  pivotRef.current=pivot;
  gumballRef.current=gumball;
  const gumballShaders=createGumballShaderWarmup(renderer,gumball.root,scene);
  const firstCadShaders=createFirstCadShaderWarmup(renderer,scene,(camera,target)=>kernelDisplay.primeDefaultCadPrograms(renderer,camera,target));
  const firstGumballPaint=createGumballFirstPaintGate();
  const resetGumballPaint=()=>{firstCadShaders.reset();gumballShaders.reset();firstGumballPaint.reset();quadFrames.invalidate();};
  renderer.domElement.addEventListener("webglcontextrestored",resetGumballPaint);

  /* --- one camera + OrbitControls per preset --- */
  const startAspect = (mount.clientWidth || 1) / Math.max(1, mount.clientHeight || 1);
  const panes = createPaneCameras(renderer.domElement, startAspect);
  panesRef.current = panes;
  /* Wave P-4H2: DRS dips the render resolution while the camera orbits. */
  const stopWatchingCanvas = quadFrames.listen(renderer.domElement, event =>
    event instanceof PointerEvent && isDomOnlyMarqueeMove(event));
  const onOrbitStart = () => { orbitingRef.current = true; staticOrbitKey.current = {}; };
  const onOrbitEnd = () => { orbitingRef.current = false; };
  panes.forEach((p) => {
    p.controls.addEventListener("change", quadFrames.invalidate);
    p.controls.addEventListener("start", onOrbitStart);
    p.controls.addEventListener("end", onOrbitEnd);
  });

  syncCameraSizes();
  updateControlsEnabled();

  const viewportSize=new THREE.Vector2();
  const resize = () => {
    const w = mount.clientWidth, h = mount.clientHeight;
    if(w<=0||h<=0)return;
    const current=renderer.getSize(viewportSize);
    if(current.x!==w||current.y!==h) renderer.setSize(w, h);
    syncCameraSizes();
    quadFrames.invalidate();
  };
  syncSizesRef.current = resize;
  const ro = new ResizeObserver(resize);
  ro.observe(mount);
  resize();


  const frames = startFrames({ mount, renderer, scene, model, panes, gumball, sunOrbit, pilotSlot, firstGumballPaint, gumballShaders, firstCadShaders,
    withPaneGrid:(preset,draw)=>withPaneCPlaneGrid(gridRef.current,cplaneRef.current,preset,draw) });
  return () => {
    frames.stop();
    firstCadShaders.dispose();gumballShaders.dispose();
    renderer.domElement.removeEventListener("webglcontextrestored",resetGumballPaint);
    stopWatchingCanvas();
    clearGrip();
    if (pointsOnGroupRef.current) {
      scene.remove(pointsOnGroupRef.current);
      disposeObject(pointsOnGroupRef.current);
      pointsOnGroupRef.current = null;
    }
    if (clipGizmoGroupRef.current) {
      scene.remove(clipGizmoGroupRef.current);
      disposeObject(clipGizmoGroupRef.current);
      clipGizmoGroupRef.current = null;
    }
    ro.disconnect();
    frames.removeFocusListeners();
    panes.forEach((p) => {
      p.controls.removeEventListener("change", quadFrames.invalidate);
      p.controls.removeEventListener("start", onOrbitStart);
      p.controls.removeEventListener("end", onOrbitEnd);
      p.controls.dispose();
    });
    panes.clear();
    panesRef.current = new Map();
    finishInteractions();
    gumball.dispose();
    gumballRef.current = null;
    clearDisplayCaches();
    if(CAD_DISPLAY_PILOT&&pilotSlot){releaseCadPilotSlot(pilotSlot);cadPilotByRenderer?.delete(renderer);}
    perspectiveCadBatch(model).revoke();
    disposeObject(model);
    disposeObject(previewGroup);
    disposeObject(smartTrackGroup);
    disposeObject(gridGroup);
    disposeObject(axesGroup);
    disposeObject(subObjectGroup);
    disposeObject(pushPullGroup);
    disposeObject(shadowCatcher);
    scene.remove(cloudDome.mesh);
    cloudDome.dispose();
    cloudDomeRef.current = null;
    if (studioEnvTextureRef.current) {
      if (scene.environment === studioEnvTextureRef.current) scene.environment = null;
      studioEnvTextureRef.current.dispose();
      studioEnvTextureRef.current = null;
    }
    renderer.domElement.removeEventListener("webglcontextlost",cadContextLost);
    renderer.domElement.removeEventListener("webglcontextrestored",cadContextRestored);
    cadOwner.dispose();
    cadRenderOwnerRef.current = null;
    resetCadFit();
    referencePlanesRef.current?.dispose();
    referencePlanesRef.current = null;
    kernelDisplay.dispose();
    kernelDisplayRef.current=null;
    scene.traverse((obj) => {
      const m = obj as THREE.Mesh;
      if (m.geometry) m.geometry.dispose();
    });
    renderer.domElement.removeEventListener("webglcontextrestored", updateGraphicsStatus);
    renderer.domElement.removeEventListener("webglcontextlost", sunOrbit.invalidate);
    renderer.domElement.removeEventListener("webglcontextrestored", sunOrbit.invalidate);
    renderer.dispose();
    if (renderer.domElement.parentElement === mount) {
      mount.removeChild(renderer.domElement);
    }
    rendererRef.current = null;
    sceneRef.current = null;
    modelRef.current = null;
    previewGroupRef.current = null;
    smartTrackGroupRef.current = null;
    gridRef.current = null;
    axesGroupRef.current = null;
    shadowCatcherRef.current = null;
    subObjectGroupRef.current = null;
    clearPushPullPreview();
    pushPullPreviewRef.current = null;
    hemiRef.current = null;
    pivotRef.current = null;
    gumballRef.current = null;
    ambientRef.current = null;
    keyLightRef.current = null;
    syncSizesRef.current = null;
    recordsRef.current = [];
    appliedIdleCurveSelection.current = undefined;
    idleMeshIds.current = undefined;
    curveRecordsRef.current = [];
    pickCurvesRef.current = [];
  };
}
