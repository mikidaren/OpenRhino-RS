import {afterEach,expect,it,vi} from "vitest";
import * as THREE from "three";
import {DEFAULT_AIDS} from "../app/constants";
import {DEFAULT_RHINO_OPTIONS} from "../rhino/arch";
import {startInteractiveSession} from "../rhino/interactive";
import {QUALITY_PRESETS} from "./graphicsQuality";
import {createViewportSceneResources} from "./viewportSceneResources";
import {createQuadFrameGate} from "./quadFrameGate";
import {createGumballFirstPaintGate} from "./gumballFirstPaint";
import {DraftingLayer} from "./draftingLayer";
import {PointerOwner} from "./pointerOwner";
import {buildSceneCurve} from "./materials";
import {perspectiveCadBatch} from "./perspectiveCadCurveBatch";
import {MultiViewModel} from "./multiViewModel";
import {FOUR_PRESETS} from "./constants";
import {buildCPlaneGrid,withPaneCPlaneGrid} from "./grid";
import {WORLD_TOP_CPLANE} from "./cplane";
import type {CameraPreset} from "../types/blueprint";
import {startViewportFrames,type ViewportFrameLoopPorts} from "./viewportFrameLoop";
import {KernelReadDisplay} from "./kernelReadDisplay";
import type {ViewportFrameScene} from "./useViewportSceneHost";
import type {DownInfo} from "./viewportPointerPorts";

const ref=<T>(current:T)=>({current});
afterEach(()=>vi.unstubAllGlobals());
function fixture(layout:"single"|"4view"){
  const windowTarget=new EventTarget(),documentTarget=Object.assign(new EventTarget(),{visibilityState:"visible"});
  const scheduled=vi.fn((_callback:FrameRequestCallback)=>17),cancelled=vi.fn();
  vi.stubGlobal("window",windowTarget);vi.stubGlobal("document",documentTarget);
  vi.stubGlobal("requestAnimationFrame",scheduled);vi.stubGlobal("cancelAnimationFrame",cancelled);
  const resources=createViewportSceneResources(),scene=new THREE.Scene();resources.sceneRef.current=scene;
  const grid=buildCPlaneGrid(undefined,false,WORLD_TOP_CPLANE);scene.add(grid);
  const perspective=new THREE.PerspectiveCamera(48,1,0.1,100);perspective.position.set(6,-9,7);perspective.lookAt(0,0,0);
  const cameras=new Map(FOUR_PRESETS.map(preset=>[preset,preset==="perspective"?perspective:new THREE.OrthographicCamera(-4,4,4,-4)]));
  const controls=vi.fn(),panes=new Map([...cameras].map(([preset,camera])=>[preset,{preset,camera,controls:{update:controls,target:new THREE.Vector3()},target:new THREE.Vector3(),viewHeight:8}]));
  const renderer={clippingPlanes:[],shadowMap:{enabled:false},setScissorTest:vi.fn(),setViewport:vi.fn(),setScissor:vi.fn(),render:vi.fn(),getPixelRatio:()=>1,domElement:Object.assign(new EventTarget(),{width:800,height:600})};
  const model={renderViews:(views:readonly unknown[],draw:(view:unknown)=>void)=>views.forEach(draw)};
  const pointerOwner=new PointerOwner(),finishGripDrag=vi.fn(),setMarquee=vi.fn(),updateControlsEnabled=vi.fn();
  const displayModeRef=ref<ViewportFrameLoopPorts["displayModeRef"]["current"]>("shaded");
  const sessionRef=ref<ViewportFrameLoopPorts["sessionRef"]["current"]>(null);
  const ports:ViewportFrameLoopPorts={...resources,pointerOwner,cancelHandleDrag:vi.fn(()=>true),downInfoRef:ref<DownInfo|null>(null),
    ctrlDollyRef:ref(null),finishGripDrag,setMarquee,updateControlsEnabled,quadFrames:createQuadFrameGate(),activePaneRef:ref("perspective"),
    previewOrbit:ref(null),selectedRef:ref([]),applyEffectivePixelRatio:vi.fn(),turntableRef:ref(false),gumballDraggingRef:ref(false),
    gripDragRef:ref(null),canPaintOnlyMarquee:()=>false,gfxQualityRef:ref({...QUALITY_PRESETS.high}),displayModeRef,
    optionsRef:ref(DEFAULT_RHINO_OPTIONS),interactionProfileRef:ref("rhino"),sessionRef,gumballCenterDragRef:ref(null),
    gumballNumericRef:ref(null),subObjectDragRef:ref({active:false,startCentroid:new THREE.Vector3(),distance:0}),faceMask:ref(null),
    selectedCurveRef:ref([]),previewFrame:ref(null),layoutRef:ref(layout),cameraPresetRef:ref("perspective"),selectedLightIdRef:ref(null),
    selectedAnnotationIdRef:ref(null),auxDragRef:ref(null),gumballSnapshotRef:ref(null),subObjectRef:ref(null),pointsOnRef:ref(false),
    paneRectForPreset:()=>({left:0,top:0,width:800,height:600}),exactUi:ref({}),clippingPlaneRef:ref(undefined),clippingSectionsRef:ref(undefined),
    draftingLayer:new DraftingLayer(),annotationsRef:ref([]),denseOrbit:ref(undefined),sunOrbitModel:ref(false),sceneLightsRef:ref(undefined),
    showCameraGuideRef:ref(false),aidsRef:ref({...DEFAULT_AIDS,gumball:false})};
  const gumballRoot=new THREE.Group();gumballRoot.visible=false;
  // Three scene/camera and the RAF gates are real. Only the WebGL renderer,
  // controls transport and model composite are test doubles (no GPU needed).
  const frame={mount:{clientWidth:800,clientHeight:600},renderer,scene,model,panes,gumball:{root:gumballRoot,dragging:false},
    sunOrbit:{invalidate:vi.fn()},firstGumballPaint:createGumballFirstPaintGate(),gumballShaders:{afterDraw:vi.fn()},firstCadShaders:{afterDraw:vi.fn()},
    withPaneGrid:(preset:CameraPreset,draw:()=>unknown)=>withPaneCPlaneGrid(grid,WORLD_TOP_CPLANE,preset,draw)} as unknown as ViewportFrameScene;
  return {windowTarget,scheduled,cancelled,resources,scene,grid,cameras,renderer,ports,frame,displayModeRef,sessionRef,pointerOwner,finishGripDrag,setMarquee,updateControlsEnabled,controls};
}

it("owns one RAF, draws the active pane, and revokes pointer bookkeeping on focus loss and teardown",()=>{
  const f=fixture("single");f.pointerOwner.begin("selecting",7);
  f.ports.downInfoRef.current={button:0} as DownInfo;
  f.resources.orbitingRef.current=true;
  const running=startViewportFrames(f.frame,f.ports);
  expect(f.scheduled).toHaveBeenCalledTimes(1);
  expect(f.renderer.render).toHaveBeenCalledTimes(1);
  expect(f.renderer.render).toHaveBeenCalledWith(f.scene,f.cameras.get("perspective"));
  f.windowTarget.dispatchEvent(new Event("blur"));
  expect(f.pointerOwner.mode).toBe("idle");expect(f.ports.downInfoRef.current).toBeNull();
  expect(f.resources.orbitingRef.current).toBe(false);expect(f.finishGripDrag).toHaveBeenCalledTimes(1);
  expect(f.setMarquee).toHaveBeenCalledWith(null);expect(f.updateControlsEnabled).toHaveBeenCalledTimes(1);
  running.stop();running.removeFocusListeners();expect(f.cancelled).toHaveBeenCalledWith(17);
  expect(f.scene.getObjectByName("rhino_camera_guide")).toBeUndefined();
  f.pointerOwner.begin("selecting",8);f.windowTarget.dispatchEvent(new Event("blur"));
  expect(f.pointerOwner.mode).toBe("selecting");expect(f.finishGripDrag).toHaveBeenCalledTimes(1);
});

it("draws all four panes in the established order and restores scissor state",()=>{
  const f=fixture("4view"),actualGridNormals:number[][]=[];
  f.renderer.render.mockImplementation(()=>actualGridNormals.push(new THREE.Vector3(0,0,1).applyQuaternion(f.grid.quaternion).toArray().map(v=>Math.round(v*1e12)/1e12)));
  const running=startViewportFrames(f.frame,f.ports);
  expect(actualGridNormals).toEqual(FOUR_PRESETS.map(p=>p==="front"?[0,-1,0]:p==="right"?[1,0,0]:[0,0,1]));
  expect(f.grid.quaternion.toArray()).toEqual([0,0,0,1]);
  expect(f.scheduled).toHaveBeenCalledTimes(1);
  expect(f.renderer.render.mock.calls.map(call=>call[1])).toEqual(FOUR_PRESETS.map(p=>f.cameras.get(p)));
  expect(f.renderer.setScissor).toHaveBeenCalledTimes(4);
  expect(f.renderer.setScissorTest.mock.calls).toEqual([[true],[false]]);
  running.stop();running.removeFocusListeners();
});

// Actual model residents are substituted only for the draw; the ordinary
// fallback keeps the same selection objects outside camera-only Concept mode.
it("batches the ordinary CAD scene in Perspective Concept and leaves interactive editing untouched",()=>{
  const f=fixture("single"),model=new MultiViewModel();
  f.scene.add(model);f.frame.model=model;f.resources.modelRef.current=model;
  f.displayModeRef.current="concept";
  const records=Array.from({length:512},(_,i)=>buildSceneCurve({model,curveIndex:i,isSelectedCurve:false,isLockedCurve:false,standalone:true,
    curve:{id:`line-${i}`,kind:"Line",closed:false,points:[{x:i%40,y:Math.floor(i/40),z:0},{x:i%40+.75,y:Math.floor(i/40),z:0}]}})!);
  perspectiveCadBatch(model).replace(records);
  const actualDrawCounts:number[]=[];
  f.renderer.render.mockImplementation(()=>{actualDrawCounts.push(model.children.length);});
  const running=startViewportFrames(f.frame,f.ports);
  expect(actualDrawCounts).toEqual([1]);
  expect(model.children).toEqual(records.map(r=>r.object));
  running.stop();running.removeFocusListeners();
  // A command lease makes the same Perspective/Concept frame ordinary.
  f.sessionRef.current={} as NonNullable<typeof f.sessionRef.current>;
  const editing=startViewportFrames(f.frame,f.ports);
  expect(actualDrawCounts).toEqual([1,records.length]);
  editing.stop();editing.removeFocusListeners();
  f.sessionRef.current=null;f.displayModeRef.current="shaded";
  const ordinary=startViewportFrames(f.frame,f.ports);
  expect(actualDrawCounts).toEqual([1,records.length,records.length]);
  ordinary.stop();ordinary.removeFocusListeners();
  perspectiveCadBatch(model).revoke();
});

it("actually applies native LOD in the idle RAF draw and restores full detail during a face gesture",()=>{
  const f=fixture("single"),display=new KernelReadDisplay();
  f.scene.add(display.group);f.resources.kernelDisplayRef.current=display;
  display.sync(undefined,{documentId:"native-frame-lod",revision:1,undoDepth:0,redoDepth:0,unavailable:[],caches:[{
    bodyId:"body",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],triangleFaceIds:["face"],
    edges:[[0,0,0],[1,0,0],[1,0,0],[0,1,0],[0,1,0],[0,0,0]],edgeSegmentIds:["a","b","c"]
  }]});
  const surface=display.renderSurface("body")!,wire=surface.parent!.children[1];
  const camera=f.cameras.get("perspective")! as THREE.PerspectiveCamera;
  camera.far=10000;camera.position.set(0,0,4000);camera.lookAt(0,0,0);camera.updateProjectionMatrix();
  const seen:boolean[][]=[];f.renderer.render.mockImplementation(()=>seen.push([surface.visible,wire.visible]));
  const paint=()=>{f.ports.quadFrames.invalidate();const running=startViewportFrames(f.frame,f.ports);running.stop();running.removeFocusListeners();};
  expect(f.ports.subObjectDragRef.current.active).toBe(false);
  paint();expect(seen).toEqual([[false,false]]);expect(surface.visible).toBe(true);expect(wire.visible).toBe(true);
  f.ports.subObjectDragRef.current.active=true;paint();expect(seen[seen.length-1]).toEqual([true,true]);
  f.ports.subObjectDragRef.current.active=false;paint();expect(seen[seen.length-1]).toEqual([false,false]);
  f.ports.gfxQualityRef.current.lodEnabled=false;paint();expect(seen[seen.length-1]).toEqual([true,true]);
  display.dispose();
});


it("offers the actual occlusion render callback only for idle shaded panes, not selection, clipping or editing",()=>{
  const f=fixture("single"),display=new KernelReadDisplay();
  f.scene.add(display.group);f.resources.kernelDisplayRef.current=display;
  const spy=vi.spyOn(display,"renderBodies");
  const paint=()=>{f.ports.quadFrames.invalidate();const running=startViewportFrames(f.frame,f.ports);running.stop();running.removeFocusListeners();
    return spy.mock.calls[spy.mock.calls.length-1]?.[2];};
  expect(typeof paint()).toBe("function");
  f.ports.subObjectDragRef.current.active=true;expect(paint()).toBeUndefined();
  f.ports.subObjectDragRef.current.active=false;
  Object.assign(f.ports.selectedRef,{current:["chosen-body"]});expect(paint()).toBeUndefined();
  Object.assign(f.ports.selectedRef,{current:[]});
  f.resources.orbitingRef.current=true;expect(paint()).toBeUndefined();f.resources.orbitingRef.current=false;
  Object.assign(f.ports.clippingPlaneRef,{current:{enabled:true}});expect(paint()).toBeUndefined();
  Object.assign(f.ports.clippingPlaneRef,{current:undefined});
  f.displayModeRef.current="ghosted";expect(paint()).toBeUndefined();
  f.displayModeRef.current="shaded";expect(typeof paint()).toBe("function");
  f.ports.gfxQualityRef.current.lodEnabled=false;expect(paint()).toBeUndefined();
  display.dispose();
});


it("passes each real pane camera for view-demand tiles only when no shadow caster is active",()=>{
  const f=fixture("single"),display=new KernelReadDisplay();
  f.scene.add(display.group);f.resources.kernelDisplayRef.current=display;
  const sun=new THREE.DirectionalLight();sun.castShadow=false;f.resources.keyLightRef.current=sun;f.scene.add(sun);
  f.renderer.shadowMap.enabled=true; // Shaded mode retains shadowMap.enabled even with its sun off.
  const spy=vi.spyOn(display,"renderBodies");
  const paint=()=>{f.ports.quadFrames.invalidate();const running=startViewportFrames(f.frame,f.ports);running.stop();running.removeFocusListeners();
    return spy.mock.calls[spy.mock.calls.length-1][3];};
  expect(paint()).toBe(f.cameras.get("perspective"));
  sun.castShadow=true;expect(paint()).toBeUndefined();
  sun.castShadow=false;Object.assign(f.ports.sceneLightsRef,{current:[{}]});expect(paint()).toBeUndefined();
  Object.assign(f.ports.sceneLightsRef,{current:undefined});
  const holder=new THREE.Group();holder.name="sceneLights";f.scene.add(holder);expect(paint()).toBeUndefined();f.scene.remove(holder);
  f.renderer.shadowMap.enabled=false;expect(paint()).toBe(f.cameras.get("perspective"));
  f.ports.gfxQualityRef.current.lodEnabled=false;expect(paint()).toBeUndefined();
  display.dispose();
});


it("enables temporary selected edge presentation only during the active camera orbit and restores on release",()=>{
  const f=fixture("single"),display=new KernelReadDisplay();f.scene.add(display.group);f.resources.kernelDisplayRef.current=display;
  const spy=vi.spyOn(display,"renderBodies");
  const paint=()=>{f.ports.quadFrames.invalidate();const running=startViewportFrames(f.frame,f.ports);running.stop();running.removeFocusListeners();return spy.mock.calls[spy.mock.calls.length-1]?.[1];};
  expect(paint()?.navigation).toBe(false);
  f.pointerOwner.begin("orbiting",8);f.resources.orbitingRef.current=true;expect(paint()?.navigation).toBe(true);
  f.pointerOwner.cancel("canvas");f.resources.orbitingRef.current=false;expect(paint()?.navigation).toBe(false);
  f.pointerOwner.begin("orbiting",8);f.resources.orbitingRef.current=true;f.sessionRef.current={} as NonNullable<typeof f.sessionRef.current>;expect(paint()).toBeUndefined();
  display.dispose();
});

it("batches real native curve draw buffers during shaded camera orbit, without changing selected or editable residents",()=>{
  const f=fixture("single"),display=new KernelReadDisplay();f.scene.add(display.group);f.resources.kernelDisplayRef.current=display;
  display.sync(undefined,{documentId:"native-orbit-curves",revision:1,undoDepth:1,redoDepth:0,unavailable:[],caches:[],curveCaches:Array.from({length:512},(_,i)=>({
    entityId:"curve-"+i,representation:"line" as const,placement:{origin:{x:i%32,y:Math.floor(i/32),z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},positions:[[0,0,0],[.5,0,0]] as const
  }))});
  const roots=display.group.children,counts:number[]=[];
  f.renderer.render.mockImplementation(()=>{const wires=display.group.children.filter(o=>o instanceof THREE.Line);counts.push(wires.length);expect(wires.reduce((n,o)=>n+(o as THREE.Line).geometry.getAttribute("position").count,0)).toBe(1024);});
  const paint=()=>{f.ports.quadFrames.invalidate();const running=startViewportFrames(f.frame,f.ports);running.stop();running.removeFocusListeners();};
  f.pointerOwner.begin("orbiting",8);f.resources.orbitingRef.current=true;paint();expect(counts[0]).toBeLessThan(100);expect(display.group.children).toBe(roots);
  f.pointerOwner.cancel("canvas");f.resources.orbitingRef.current=false;paint();expect(counts[1]).toBe(512);
  display.dispose();
});

it.each([["single",false],["4view",false],["single",true],["4view",true]] as const)(
  "keeps a settled native point session at rest but paints real input and native previews (%s, primitive=%s)",async (layout,primitive)=>{
  const f=fixture(layout),paneCount=layout==="4view"?4:1;
  f.sessionRef.current=primitive
    ? startInteractiveSession("Box",{},[],undefined,undefined,undefined,false,()=>true)
    : {
    commandName:"Box",stepIndex:0,prompt:"First corner of base:",options:{},pickedPoints:[],
    pickConstraint:{kind:"cplane"},canFinishWithEnter:false,selectedTargetIds:[],sourceCurve:null,
    exactDocumentPoint:()=>{},
  };
  const unlisten=f.ports.quadFrames.listen(f.renderer.domElement);
  const running=startViewportFrames(f.frame,f.ports);
  const tick=()=>f.scheduled.mock.lastCall![0](performance.now());
  try{
    tick();tick();tick();
    const resting=f.renderer.render.mock.calls.length;
    tick();tick();tick();tick();
    expect(f.renderer.render).toHaveBeenCalledTimes(resting);
    f.renderer.domElement.dispatchEvent(new Event("pointermove"));
    tick();
    expect(f.renderer.render).toHaveBeenCalledTimes(resting+paneCount);
    const acknowledged=vi.fn();
    f.ports.quadFrames.afterNextDrawOpportunity(acknowledged);
    tick();
    expect(f.renderer.render).toHaveBeenCalledTimes(resting+2*paneCount);
    await Promise.resolve();
    await Promise.resolve();
    expect(acknowledged).toHaveBeenCalledOnce();
    Object.assign(f.ports.turntableRef,{current:true});
    tick();tick();
    expect(f.renderer.render).toHaveBeenCalledTimes(resting+4*paneCount);
  }finally{
    running.stop();running.removeFocusListeners();unlisten();
  }
});


it("keeps the animated sky visible but allows pointer input to wake the full frame between idle sky draws",()=>{
  const f=fixture("single"),sky=new THREE.Mesh();
  sky.name="TomoVolumetricCloudDome";f.scene.add(sky);
  const update=vi.fn();Object.assign(f.resources.cloudDomeRef,{current:{mesh:sky,update}});
  let now=0;const timer=vi.spyOn(performance,"now").mockImplementation(()=>now);
  const unlisten=f.ports.quadFrames.listen(f.renderer.domElement);
  const running=startViewportFrames(f.frame,f.ports);
  const tick=(at:number)=>{now=at;f.scheduled.mock.lastCall![0](at);};
  try{
    tick(8);tick(16);tick(24);
    const resting=f.renderer.render.mock.calls.length;
    tick(32);tick(48);tick(60);
    expect(f.renderer.render).toHaveBeenCalledTimes(resting);
    expect(sky.visible).toBe(true);
    tick(100);
    expect(f.renderer.render).toHaveBeenCalledTimes(resting+1);
    expect(update.mock.lastCall?.[0].elapsedSec).toBeCloseTo(.1 * QUALITY_PRESETS.high.cloudSpeed);
    f.renderer.domElement.dispatchEvent(new Event("pointermove"));
    tick(106);
    expect(f.renderer.render).toHaveBeenCalledTimes(resting+2);
    tick(140); // Leave room for the existing one-off settled LOD restitution.
    const settled=f.renderer.render.mock.calls.length;
    expect(settled).toBeLessThanOrEqual(resting+3);
    tick(150);tick(165);
    expect(f.renderer.render).toHaveBeenCalledTimes(settled);
    tick(220);
    expect(f.renderer.render).toHaveBeenCalledTimes(settled+1);
    expect(update.mock.lastCall?.[0].elapsedSec).toBeCloseTo(.22 * QUALITY_PRESETS.high.cloudSpeed);
  }finally{
    running.stop();running.removeFocusListeners();unlisten();timer.mockRestore();
  }
});
