import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { afterEach, expect, it, vi } from "vitest";
import { WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE } from "./cplane";
import { createExactInteractionSelectionV2 } from "../app/exactInteractionSelectionV2";
import { createExactGroupInteractionV2, exactWholeSelectionEntityIdsV2 } from "../app/exactGroupEditV2";
import { bindKernelViewportV2 } from "../app/kernelViewportV2";
import {createExactSingleComponentToolV2} from "../app/exactSingleComponentToolV2";
import {createExactSubdToolV2} from "../app/exactSubdToolV2";
import { bindExactSubobjectEditV2 } from "../app/exactSubobjectEditV2";
import { projectKernelReadReplyV2 } from "../app/kernelReadProjectionV2";
import { setViewportInteractionProfile, viewportInteractionProfile } from "../rhino/interactionPreference";
import { KernelReadDisplay, type KernelViewportV2Binding } from "./kernelReadDisplay";
import { frontContextHit, type FrontHit } from "./frontContextHit";
import { PointerOwner } from "./pointerOwner";
import { createRhinoElevatorLock } from "./rhinoPointModifiers";
import { createVisualLineInference } from "./visualLineInference";
import { bindViewportPointerFlow } from "./useViewportPointerFlow";
import type { DownInfo, PointerFlowHost } from "./viewportPointerPorts";
import type { InteractiveSessionState } from "../types/blueprint";

const ref = <T>(current: T) => ({current});
const bound: (() => void)[] = [];
afterEach(() => {
  while (bound.length) bound.pop()!();
  setViewportInteractionProfile("rhino");
  vi.unstubAllGlobals();
});

/** Exercise the real native listener installation and event phases without a WebGL context.
 * Pointer-up bubbles to the window with the originating canvas as its target. */
function fixture(lineElevatorTest=false) {
  const events = Object.assign(new EventTarget(), { navigator: {platform:"Win32"}, clearTimeout });
  class ViewportNode extends EventTarget {
    contains(target:unknown){return target===this;}
  }
  const ownerDocument = Object.assign(new EventTarget(), {
    visibilityState:"visible" as DocumentVisibilityState,activeElement:null as EventTarget|null,
  });
  const element = Object.assign(new ViewportNode(), {
    ownerDocument,
    getBoundingClientRect: () => ({left:0, top:0, right:1000, bottom:1000, width:1000, height:1000}),
    focus: vi.fn(()=>{ownerDocument.activeElement=element;}),
  });
  const wrap = element as unknown as HTMLDivElement;
  vi.stubGlobal("window", events);
  vi.stubGlobal("document", ownerDocument);
  vi.stubGlobal("Node", ViewportNode);
  const camera = new THREE.OrthographicCamera(-1,1,1,-1,.1,20);
  camera.position.z=8; camera.updateProjectionMatrix(); camera.updateMatrixWorld();
  const controls = new OrbitControls(camera);
  const pane = { preset: "top" as const, camera, controls, target: new THREE.Vector3(), viewHeight:2 };
  const display = new KernelReadDisplay();
  const callbacks = {
    onDoubleClickAnnotation:vi.fn(() => true), onDoubleClickMesh:vi.fn(), onSelectLight:vi.fn(), onSelectAnnotation:vi.fn(),
    onViewportHoverPoint:vi.fn(), onSelectMeshes:vi.fn(), onSelectCurves:vi.fn(), onOpenViewportMenu:vi.fn(), onRepeatLastCommand:vi.fn(),
  };
  const empty = {meshId:null, curveId:null, meshDistance:Infinity, curveDistance:Infinity};
  const pickMeshAndCurveAt = vi.fn<PointerFlowHost["pickMeshAndCurveAt"]>(()=>empty);
  const exactBinding = ref<KernelViewportV2Binding | undefined>(undefined);
  const onExactMarquee = vi.fn();
  const sessionRef: PointerFlowHost["sessionRef"] = ref(null);
  let altSuspended=false;
  const elevator=createRhinoElevatorLock();
  const scope=(pane:import("../types/blueprint").CameraPreset)=>sessionRef.current?{
    session:sessionRef.current,pane,plane:WORLD_TOP_CPLANE,revision:0,layout:"single" as const,
  }:undefined;
  const lock=(pane:import("../types/blueprint").CameraPreset)=>lineElevatorTest?elevator.active(scope(pane)):undefined;

  const host = {
    interactionProfileRef:{get current(){return viewportInteractionProfile();}},
    setRhinoAlt(next:boolean){const changed=altSuspended!==next;altSuspended=next;return changed;},
    osnapSuspended:()=>altSuspended,
    activeRhinoDirection:()=>undefined,recordRhinoDirectionSample:()=>undefined,clearRhinoDirection:vi.fn(),toggleRhinoDirection:()=>false,
    activeRhinoElevator:lock,beginRhinoElevator:vi.fn((pane:import("../types/blueprint").CameraPreset,base:[number,number,number],temporary?:boolean)=>lineElevatorTest&&elevator.begin(scope(pane),base,temporary)),
    clearRhinoElevator:()=>lineElevatorTest&&elevator.clear(),
    commitRhinoElevatorDistance:()=>false,hasActiveRhinoElevator:()=>lineElevatorTest&&!!elevator.current(scope),
    referenceInputs:ref({documentRevision:0}),
    canvasWrapRef:ref(wrap), activePaneRef:ref("top" as const), paneAtClient:vi.fn<()=>"top"|"front">(()=>"top"),
    panesRef:ref(new Map([["top" as const,pane]])), rendererRef:ref({domElement:wrap}),
    paneRectForPreset:()=>({left:0,top:0,width:1000,height:1000}), containerSize:()=>({w:1000,h:1000}),
    pointerOwner:new PointerOwner(),downInfoRef:ref<DownInfo | null>(null),ctrlDollyRef:ref(null),
    layoutRef:ref<"single"|"4view">("single"),cplaneRef:ref(WORLD_TOP_CPLANE),CAD_DISPLAY_PILOT:false,sessionRef,setActivePanePreset:vi.fn(),
    gumballRef:ref(null),gumballDraggingRef:ref(false),gumballCopyRef:ref(false),setGumballCopy:vi.fn(),onOpenGumballMenu:vi.fn(),
    ctrlKeyHeldRef:ref(false),altKeyHeldRef:ref(false),latchFaceCopy:()=>false,subObjectDragRef:ref({}),
    updateControlsEnabled:vi.fn(),pointsOnRef:ref(false),nativeSubDRef:ref({mode:"auto",postSelect:null}),
    callbacksRef:ref(callbacks),recordsRef:ref([]),pickCurvesRef:ref([]),lockedRef:ref<string[]>([]),lockedCurveRef:ref<string[]>([]),
    selectionFilterRef:ref(undefined),renderTokenRef:ref({}),pickCameraKey:vi.fn(()=>"camera:1"),
    contextHitAt:vi.fn<PointerFlowHost["contextHitAt"]>(()=>({kind:"view"} as FrontHit)),
    pickMeshAndCurveAt,pickLightOrAnnotationAt:vi.fn<PointerFlowHost["pickLightOrAnnotationAt"]>(()=>({lightId:null,annotationId:null})),
    exactBinding,kernelBinding:ref(undefined),kernelDisplayRef:ref(display),previewGroupRef:ref(null),
    packedProofScope:ref({enabled:false}),exactUi:ref({onExactMarquee,hiddenMeshIds:[],hiddenCurveIds:[]}),
    passesSelectionFilter:()=>true,gripDragRef:ref(null),finishGripDrag:vi.fn(),setMarquee:vi.fn(),
    cancelGumballNumericInput:vi.fn(),canPaintOnlyMarquee:()=>false,isDomOnlyMarqueeMove:()=>false,
    lastHoverPickRef:ref(null),setHoverSnap:vi.fn(),setHoverScreen:vi.fn(),orbitingRef:ref(false),
    axisLock:ref(null),sketchPullRef:ref(null),referenceScope:()=>undefined, setReferenceCue:vi.fn(),setInferredAxis:vi.fn(),
    smartTrack:{clearTracking:vi.fn(),registerHovered:vi.fn(),removePoint:vi.fn()}, hoverGripMeshRef:ref(null),
    computeInteractivePoint:vi.fn((_x?:number,_y?:number,preset:import("../types/blueprint").CameraPreset="top",_shift?:boolean)=>{
      const active=lock(preset);
      // Actual elevator resolution with an off-axis height snap, against
      // the real event-driven modifier state; ordinary pick is the fixture.
      const point=active?.resolve(new THREE.Ray(new THREE.Vector3(0,0,10),new THREE.Vector3(0,0,-1)),0,[8,9,4]);
      return {point:point??[.2,0,0] as [number,number,number],snap:null};
    }),cacheHoverPick:vi.fn(),
    clearPickMarker:vi.fn(),emitCursorMove:vi.fn(),computeMarqueeSelection:()=>[], computeMarqueeCurveSelection:()=>[],
    modelRayAt:(x:number,y:number)=>{
      const ray=new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(x/500-1,1-y/500),camera);
      return ray;
    },
  };
  // The DOM/WebGL/test-model edges above expose only what these actual gestures consume.
  const unbind = bindViewportPointerFlow(host as unknown as PointerFlowHost, wrap);
  let mounted = true;
  const detach = () => { if (mounted) { unbind(); mounted=false; } };
  bound.push(()=>{detach();display.dispose();});
  function event(type:string, input:Partial<PointerEvent> = {}) {
    const e=new Event(type,{cancelable:true});
    const data={clientX:600,clientY:500,button:0,buttons:type==="pointerup"?0:1,pointerId:1,
      shiftKey:false,ctrlKey:false,altKey:false,metaKey:false,...input};
    Object.assign(e,{getModifierState:(key:string)=>key==="Alt"&&data.altKey});
    for(const [k,v] of Object.entries(data))Object.defineProperty(e,k,{value:v});
    // Node EventTarget has no DOM tree; feed the original dispatch target to its window listeners.
    Object.defineProperty(e,"target",{value:wrap});
    (["pointerdown","pointerleave","wheel","dblclick"].includes(type)?element:events).dispatchEvent(e);
    return e;
  }
  return {host,callbacks,exactBinding,display,event,events,detach,onExactMarquee,ownerDocument,element};
}

function exactLine(f: ReturnType<typeof fixture>, offset=0, height=0) {
  const lease={documentId:"pointer-doc",revision:2};
  const placement={origin:{x:offset,y:0,z:height},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const view=projectKernelReadReplyV2({protocolVersion:2,ok:true,...lease,result:{
    op:"read",undoDepth:0,redoDepth:0,views:[{entityId:"authored",display:{
      kind:"curve",status:"ready",representation:"line",placement,positions:[[0,0,0],[.5,0,0]],
    }}],
  }},lease)!;
  const readLease=()=>lease, picked=vi.fn(), body=vi.fn();
  f.exactBinding.current={...bindKernelViewportV2(view,readLease),picked:body,curve:{readLease,picked}};
  f.display.sync(undefined,view);
  return {view,picked,body,readLease};
}

it("delivers a real minted curve receipt, not a body, only under the pressed camera and document",()=>{
  const f=fixture(), line=exactLine(f);
  f.event("pointerdown");f.event("pointerup");
  expect(line.picked).toHaveBeenCalledTimes(1);
  expect(f.display.ownsExactCurvePickV2(line.view,line.readLease,line.picked.mock.calls[0]![0])).toBe(true);
  expect(line.body).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  f.event("pointerdown");f.host.pickCameraKey.mockReturnValue("camera:2");f.event("pointerup");
  expect(line.picked).toHaveBeenCalledTimes(1);
  f.event("pointerdown"); const newer=exactLine(f); f.event("pointerup");
  expect(newer.picked).not.toHaveBeenCalled();
});

it("passes an exact line hover point to a live corner picker without selecting or editing",()=>{
  const f=fixture(),line=exactLine(f),hover=vi.fn(),binding=f.exactBinding.current!;
  f.exactBinding.current={...binding,curve:{...binding.curve!,hovering:()=>true,hover}};
  f.event("pointermove",{buttons:0,clientX:625,clientY:500});
  const receipt=hover.mock.calls[0]?.[0];
  expect(receipt?.point).toEqual({x:.25,y:0,z:0});
  expect(binding.ownsCurve(receipt?.pick)).toBe(true);
  expect(line.picked).not.toHaveBeenCalled();
  f.event("pointermove",{buttons:0,clientX:625,clientY:540});
  expect(hover).toHaveBeenLastCalledWith(undefined);
});

it("CrvSeam previews and picks the pinned curve in 3D, not its CPlane shadow", () => {
  const f = fixture();
  const { view } = exactLine(f, 0, 3);
  const pick = vi.fn(), invalid = vi.fn();
  Object.assign(f.callbacks, { onViewportPickPoint: pick });
  f.host.sessionRef.current = {
    commandName: "CrvSeam", stepIndex: 1, prompt: "Pick seam", options: {},
    pickedPoints: [], pickConstraint: { kind: "cplane" }, canFinishWithEnter: true,
    selectedTargetIds: ["authored"],
    exactCurveConstruction: {
      curveTarget: { entityId: "authored", documentId: view.documentId, revision: view.revision },
      point: () => {}, text: () => {}, preview: () => null, hoverInvalid: invalid,
    },
  };
  f.event("pointermove", { buttons: 0, clientX: 625, clientY: 500 });
  expect(f.callbacks.onViewportHoverPoint).toHaveBeenLastCalledWith([.25, 0, 3], null);
  f.event("pointerdown", { clientX: 675 }); f.event("pointerup", { clientX: 675 });
  expect(pick.mock.calls[0]?.[0]?.[0]).toBeCloseTo(.35, 12);
  expect(pick.mock.calls[0]?.[0]?.slice(1)).toEqual([0, 3]);
  expect(f.host.computeInteractivePoint).not.toHaveBeenCalled();
  f.event("pointermove", { buttons: 0, clientX: 625, clientY: 540 });
  expect(invalid).toHaveBeenCalled();
  f.host.lockedCurveRef.current = ["authored"];
  f.event("pointerdown", { clientX: 675 }); f.event("pointerup", { clientX: 675 });
  expect(pick).toHaveBeenCalledTimes(1);
});

it("routes only a visible front Blueprint preview to graph selection and never to document selection",()=>{
  const f=fixture(), pick=vi.fn(), id="visual-output";
  const cb=f.host.callbacksRef.current as PointerFlowHost["callbacksRef"]["current"];
  cb.blueprintPreviewPick={ids:new Set([id]),pick};
  const preview=new THREE.Mesh(new THREE.BoxGeometry(.7,.7,.3),new THREE.MeshBasicMaterial());
  preview.position.x=.2; preview.userData.meshId=id;preview.updateMatrixWorld();
  const blocker=preview.clone();
  blocker.position.z=1;blocker.userData={meshId:"ordinary-wall"};blocker.updateMatrixWorld();
  f.host.lockedRef.current=[id];
  let models=[preview];
  f.host.contextHitAt.mockImplementation((x,y,pane,strict,readOnly)=>
    frontContextHit(f.host.modelRayAt(x,y).intersectObjects(models),[],(_,key)=>!!readOnly?.has(key),strict));
  f.event("pointerdown");f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(1); expect(pick).toHaveBeenCalledWith(id);
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  models=[blocker,preview];
  f.event("pointerdown");f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(1);
  preview.geometry.dispose(); (preview.material as THREE.Material).dispose();
});

it("a Blueprint publication swap cannot retarget a held press, but the next click selects normally",()=>{
  const f=fixture(), firstPick=vi.fn(), nextPick=vi.fn();
  const cb=f.host.callbacksRef.current as PointerFlowHost["callbacksRef"]["current"];
  const ids=new Set(["Box A","Box B"]);
  cb.blueprintPreviewPick={ids,pick:firstPick};
  const a=new THREE.Mesh(new THREE.BoxGeometry(.4,.4,.4),new THREE.MeshBasicMaterial());
  const b=a.clone();
  a.userData.meshId="Box A";b.userData.meshId="Box B";
  a.position.x=.2;b.position.x=-.7;
  a.updateMatrixWorld();b.updateMatrixWorld();
  f.host.lockedRef.current=[...ids];
  f.host.contextHitAt.mockImplementation((x,y,_pane,strict,readOnly)=>
    frontContextHit(f.host.modelRayAt(x,y).intersectObjects([a,b]),[],(_,id)=>!!readOnly?.has(id),strict));
  f.event("pointerdown");
  // Callback closures may change on a normal render; the published Set is stable.
  const samePublication=vi.fn();
  cb.blueprintPreviewPick={ids,pick:samePublication};
  f.event("pointerup");
  expect(samePublication).toHaveBeenCalledTimes(1);
  expect(samePublication).toHaveBeenCalledWith("Box A");
  expect(firstPick).not.toHaveBeenCalled();
  expect(f.host.contextHitAt).toHaveBeenCalledTimes(1);

  f.event("pointerdown");
  a.position.x=-.7;b.position.x=.2;
  a.updateMatrixWorld();b.updateMatrixWorld();
  // Same logical IDs and different world geometry, newly published.
  cb.blueprintPreviewPick={ids:new Set(ids),pick:nextPick};
  f.event("pointerup");
  expect(nextPick).not.toHaveBeenCalled();
  expect(samePublication).toHaveBeenCalledTimes(1);
  expect(f.host.contextHitAt).toHaveBeenCalledTimes(1);
  f.event("pointerdown");f.event("pointerup");
  expect(nextPick).toHaveBeenCalledTimes(1);
  expect(nextPick).toHaveBeenCalledWith("Box B");
  expect(f.host.contextHitAt).toHaveBeenCalledTimes(2);
  a.geometry.dispose();a.material.dispose();
});

it("retains native and annotation click ownership during an unrelated Blueprint publication",()=>{
  const f=fixture(),line=exactLine(f),blueprint=vi.fn(),annotation=vi.fn();
  const cb=f.host.callbacksRef.current as PointerFlowHost["callbacksRef"]["current"];
  cb.blueprintPreviewPick={ids:new Set(["before"]),pick:blueprint};
  cb.onSelectAnnotation=annotation;
  f.event("pointerdown");
  cb.blueprintPreviewPick={ids:new Set(["after"]),pick:blueprint};
  f.event("pointerup");
  expect(line.picked).toHaveBeenCalledTimes(1);
  f.event("pointerdown");
  cb.blueprintPreviewPick={ids:new Set(["another"]),pick:blueprint};
  f.host.pickLightOrAnnotationAt.mockReturnValue({lightId:null,annotationId:"dot",dotOverlay:true});
  f.event("pointerup");
  expect(annotation).toHaveBeenLastCalledWith("dot");
  expect(blueprint).not.toHaveBeenCalled();
});

it("reuses a stationary down pick, recomputes after a lock change, and preserves a modified blank",()=>{
  const f=fixture(), pick=f.host.pickMeshAndCurveAt;
  pick.mockReturnValueOnce({meshId:"first",curveId:null,meshDistance:1,curveDistance:Infinity});
  f.event("pointerdown"); f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(1);
  expect(f.callbacks.onSelectMeshes).toHaveBeenLastCalledWith(["first"],"replace");
  f.event("pointerdown"); f.host.lockedRef.current=["first"]; f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(3);
  f.callbacks.onSelectMeshes.mockClear(); f.callbacks.onSelectCurves.mockClear();
  for(const keys of [{shiftKey:true},{ctrlKey:true}]){
    f.event("pointerdown",keys); f.event("pointerup",keys);
  }
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectCurves).not.toHaveBeenCalled();
});

it("a moved-then-returned right drag never opens a menu or picks; a stationary hold does",()=>{
  const f=fixture(), press={button:2,buttons:2,timeStamp:100};
  f.event("pointerdown",press);f.event("pointermove",{...press,clientX:610});f.event("pointerup",{...press,timeStamp:999});
  expect(f.callbacks.onOpenViewportMenu).not.toHaveBeenCalled();
  expect(f.callbacks.onRepeatLastCommand).not.toHaveBeenCalled();
  expect(f.host.pickMeshAndCurveAt).not.toHaveBeenCalled();
  f.event("pointerdown",press);f.event("pointerup",{...press,timeStamp:999});
  expect(f.callbacks.onOpenViewportMenu).toHaveBeenCalledTimes(1);
});

it("ignores foreign releases; cancellation, profile changes and unmount retire the owner",()=>{
  const f=fixture(), down=()=>f.event("pointerdown");
  down();f.event("pointerup",{pointerId:2});expect(f.host.pointerOwner.owns("canvas",1)).toBe(true);
  f.event("pointercancel");expect(f.host.pointerOwner.mode).toBe("idle");
  down();setViewportInteractionProfile("sketchup");f.event("pointerup");
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  down();f.detach();f.event("pointerup");down();
  expect(f.host.pointerOwner.mode).toBe("idle");
  expect(f.callbacks.onSelectCurves).not.toHaveBeenCalled();
});

it("real window Alt key latches Copy only for a dragging Gumball and releases held state",()=>{
  const f=fixture(); const key=(type:string)=>f.events.dispatchEvent(Object.assign(new Event(type,{cancelable:true}),{key:"Alt",altKey:type==="keydown",getModifierState:()=>false}));
  key("keydown");expect(f.host.altKeyHeldRef.current).toBe(true);expect(f.host.setGumballCopy).not.toHaveBeenCalled();
  key("keyup");f.host.gumballDraggingRef.current=true;
  expect(key("keydown")).toBe(false);expect(f.host.setGumballCopy).toHaveBeenCalledWith(true);
  key("keyup");expect(f.host.altKeyHeldRef.current).toBe(false);
});

it("keeps world-placement and direction for exact curve Window versus Crossing",()=>{
  const f=fixture(); exactLine(f,.3); // world x=.3… .8 projects to pixels 650…900
  const drag=(from:number,to:number)=>{
    f.onExactMarquee.mockClear();
    f.event("pointerdown",{clientX:from,clientY:485}); f.event("pointermove",{clientX:to,clientY:520});
    f.event("pointerup",{clientX:to,clientY:520});
    return f.onExactMarquee.mock.lastCall?.[0]?.curves.map((pick:{entityId:string})=>pick.entityId);
  };
  expect(drag(700,800)).toBeUndefined();expect(f.callbacks.onSelectMeshes).toHaveBeenCalledWith([],"replace");expect(drag(800,700)).toEqual(["authored"]);expect(drag(640,910)).toEqual(["authored"]);
});


it("coalesces wheel hover and discards a scheduled refresh when the document session changes",()=>{
  const f=fixture(), frames=new Map<number,FrameRequestCallback>();
  let frameId=0;
  vi.stubGlobal("requestAnimationFrame",(cb:FrameRequestCallback)=>{frames.set(++frameId,cb);return frameId;});
  vi.stubGlobal("cancelAnimationFrame",(id:number)=>frames.delete(id));
  const session={commandName:"Line",options:{}} as NonNullable<PointerFlowHost["sessionRef"]["current"]>;
  f.host.sessionRef.current=session;
  f.event("wheel"); f.event("wheel"); expect(frames.size).toBe(1);
  const run=()=>{const scheduled=[...frames.values()];frames.clear();for(const cb of scheduled)cb(16);};
  f.host.sessionRef.current={...session}; run();
  expect(f.host.computeInteractivePoint).not.toHaveBeenCalled();
  f.event("wheel");run();expect(f.host.callbacksRef.current.onViewportHoverPoint).toHaveBeenCalledWith([.2,0,0],null);
  f.event("wheel");f.event("pointerleave");run();
  expect(f.host.computeInteractivePoint).toHaveBeenCalledTimes(1);
  expect(f.host.setHoverSnap).toHaveBeenLastCalledWith(null);
});

it("Rhino Ctrl+Shift uses a sub-six-pixel press as a single exact face click, then a drag as component-only selection",()=>{
  const f=fixture(),lease={documentId:"u1-pointer",revision:1},picked=vi.fn(),pickedComponents=vi.fn();
  const cache={bodyId:"body",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[-.8,-.8,0],[.8,-.8,0],[0,.8,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,
    indices:[0,1,2],triangleFaceIds:["face"],edges:[[-.8,-.8,0],[.8,-.8,0]] as const,edgeSegmentIds:["edge"]};
  const view={...lease,undoDepth:0,redoDepth:0,unavailable:[],caches:[cache]};
  f.exactBinding.current={...bindKernelViewportV2(view,()=>lease),picked,pickedComponents};
  f.display.sync(undefined,view);
  const keys={ctrlKey:true,shiftKey:true};
  f.event("pointerdown",{...keys,clientX:500,clientY:500});
  f.event("pointermove",{...keys,clientX:505.5,clientY:500});
  f.event("pointerup",{...keys,clientX:505.5,clientY:500});
  expect(picked).toHaveBeenCalledWith(expect.objectContaining({kind:"face",id:"face"}),"subObject",true);
  expect(pickedComponents).not.toHaveBeenCalled();
  const drag=()=>{f.event("pointerdown",{...keys,clientX:90,clientY:90});
    f.event("pointermove",{...keys,clientX:910,clientY:910});
    f.event("pointerup",{...keys,clientX:910,clientY:910});};
  drag();
  expect(pickedComponents).toHaveBeenCalledTimes(1);
  expect(pickedComponents.mock.calls[0]![0]).toEqual([expect.objectContaining({kind:"face",id:"face"}),expect.objectContaining({kind:"edge",id:"edge"})]);
  expect(f.onExactMarquee).not.toHaveBeenCalled();expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  f.host.lockedRef.current=["body"];drag();
  expect(pickedComponents).toHaveBeenCalledTimes(1);
});

it("a visible annotation overlay is clicked and double-clicked without changing a native solid or opening a group", () => {
  const f = fixture();
  f.host.pickMeshAndCurveAt.mockReturnValue({meshId:"behind",curveId:null,meshDistance:2,curveDistance:Infinity});
  f.host.pickLightOrAnnotationAt.mockReturnValue({lightId:null,annotationId:"note",dotOverlay:true} as ReturnType<PointerFlowHost["pickLightOrAnnotationAt"]>);
  f.event("pointerdown"); f.event("pointerup");
  f.event("pointerdown"); f.event("pointerup"); f.event("dblclick");
  expect(f.callbacks.onSelectAnnotation).toHaveBeenLastCalledWith("note");
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalledWith(["behind"],"replace");
  expect(f.callbacks.onDoubleClickAnnotation).toHaveBeenCalledWith("note");
  expect(f.callbacks.onDoubleClickMesh).not.toHaveBeenCalled();
});

it("a live exact transform postselect mints only a current whole native body receipt",()=>{
  const f=fixture(),line=exactLine(f);
  const cache={bodyId:"body",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[-.8,-.8,0],[.8,-.8,0],[0,.8,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,
    indices:[0,1,2],triangleFaceIds:["face"],edges:[[-.8,-.8,0],[.8,-.8,0]] as const,edgeSegmentIds:["edge"]};
  const view={...line.view,caches:[cache]},binding=bindKernelViewportV2(view,line.readLease);
  const picked=vi.fn(), pickedComponents=vi.fn();
  f.exactBinding.current={...binding,picked,pickedComponents,curve:{readLease:line.readLease,picked:line.picked}};
  f.display.sync(undefined,view);
  let live=true;
  const session={commandName:"Move",stepIndex:0,prompt:"Select exact body:",options:{__selecting:"Yes"},pickedPoints:[],
    pickConstraint:{kind:"cplane" as const},canFinishWithEnter:true,selectedTargetIds:[],sourceCurve:null,
    exactTransformPostSelect:()=>live};
  f.host.sessionRef.current=session;
  const click=(input:Partial<PointerEvent>={})=>{f.event("pointerdown",input);f.event("pointerup",input);};
  click();
  expect(f.onExactMarquee).toHaveBeenCalledTimes(1);
  const [hits,mode]=f.onExactMarquee.mock.calls[0]!;
  expect(mode).toBe("replace");
  expect(hits.curves).toEqual([]);
  expect(hits.bodies).toHaveLength(1);
  expect(binding.ownsBody(hits.bodies[0])).toBe(true);
  expect(binding.faceEditSelection(hits.bodies)).toBeUndefined();
  click({ctrlKey:true,shiftKey:true});
  expect(f.onExactMarquee).toHaveBeenCalledTimes(1);
  f.event("pointerdown"); live=false; f.event("pointerup"); live=true;
  f.event("pointerdown");f.host.pickCameraKey.mockReturnValue("camera:2");f.event("pointerup");
  f.event("pointerdown");f.host.sessionRef.current={...session};f.event("pointerup");
  expect(f.onExactMarquee).toHaveBeenCalledTimes(1);
  expect(picked).not.toHaveBeenCalled();expect(pickedComponents).not.toHaveBeenCalled();
  expect(line.picked).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();expect(f.callbacks.onSelectCurves).not.toHaveBeenCalled();
});

it("marquee and clicks collect mixed whole native targets in postselect, then yield to command point capture",()=>{
  const f=fixture(),line=exactLine(f,.35);
  const cache={bodyId:"sheet",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[-.8,-.6,0],[-.15,-.6,0],[-.6,.6,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,
    indices:[0,1,2],triangleFaceIds:["face"],edges:[[-.8,-.6,0],[-.15,-.6,0]] as const,edgeSegmentIds:["edge"]};
  const view={...line.view,caches:[cache]},binding=bindKernelViewportV2(view,line.readLease);
  f.exactBinding.current={...binding,picked:vi.fn(),curve:{readLease:line.readLease,picked:line.picked}};
  f.display.sync(undefined,view);
  const step={commandName:"Move",stepIndex:0,prompt:"Select exact objects",options:{__selecting:"Yes"},pickedPoints:[],
    pickConstraint:{kind:"cplane" as const},canFinishWithEnter:true,selectedTargetIds:[],sourceCurve:null,
    exactTransformPostSelect:()=>true};
  f.host.sessionRef.current=step;
  f.event("pointerdown",{clientX:25,clientY:25});
  f.event("pointermove",{clientX:975,clientY:975});
  f.event("pointerup",{clientX:975,clientY:975});
  const [hits,mode]=f.onExactMarquee.mock.calls[0]!;
  expect(mode).toBe("replace");
  expect(hits.bodies).toEqual([expect.objectContaining({bodyId:"sheet"})]);
  expect(hits.curves).toEqual([expect.objectContaining({entityId:"authored"})]);
  expect(binding.ownsBody(hits.bodies[0])).toBe(true);
  expect(binding.ownsCurve(hits.curves[0])).toBe(true);
  f.event("pointerdown",{clientX:740,ctrlKey:true});f.event("pointerup",{clientX:740,ctrlKey:true});
  expect(f.onExactMarquee).toHaveBeenLastCalledWith({bodies:[],curves:[expect.objectContaining({entityId:"authored"})]},"remove");
  expect(line.picked).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectCurves).not.toHaveBeenCalled();

  const {exactTransformPostSelect,...next}=step;
  const pointPick=vi.fn();
  Object.assign(f.callbacks,{onViewportPickPoint:pointPick});
  f.host.sessionRef.current={...next,options:{},stepIndex:1};
  f.event("pointerdown");f.event("pointerup");
  expect(pointPick).toHaveBeenCalledOnce();
  expect(f.onExactMarquee).toHaveBeenCalledTimes(2);
});

it("uses Rhino Shift/Ctrl click and marquee to add/remove real exact curves and bodies without stealing Ctrl+Shift",()=>{
  const f=fixture(),line=exactLine(f,.35),picks=createExactInteractionSelectionV2();
  const cache={bodyId:"sheet",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[-.8,-.6,0],[-.15,-.6,0],[-.6,.6,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,
    indices:[0,1,2],triangleFaceIds:["face"],edges:[[-.8,-.6,0],[-.15,-.6,0]] as const,edgeSegmentIds:["edge"]};
  const view={...line.view,caches:[cache]},binding=bindKernelViewportV2(view,line.readLease);
  const picked=vi.fn();
  f.exactBinding.current={...binding,picked,pickedComponents:vi.fn(),curve:{readLease:line.readLease,picked:pick=>picks.curve(view,pick)}};
  f.display.sync(undefined,view);
  f.onExactMarquee.mockImplementation((hits,mode)=>picks.marquee(view,hits,mode));
  const click=(clientX:number,mods:Partial<PointerEvent>={})=>{
    f.event("pointerdown",{clientX,...mods});f.event("pointerup",{clientX,...mods});
  };
  click(740);expect(picks.get().curve?.entityId).toBe("authored");
  click(250,{shiftKey:true});
  expect(picks.get().group?.bodies.map(p=>p.bodyId)).toEqual(["sheet"]);
  expect(picks.get().group?.curves.map(p=>p.entityId)).toEqual(["authored"]);
  click(740,{ctrlKey:true});expect(picks.get().body?.pick.bodyId).toBe("sheet");
  click(740,{shiftKey:true});expect(picks.get().group?.curves[0]?.entityId).toBe("authored");
  click(250,{ctrlKey:true});expect(picks.get().curve?.entityId).toBe("authored");

  const marquee=(mods:Partial<PointerEvent>)=>{
    f.event("pointerdown",{clientX:25,clientY:50,...mods});
    f.event("pointermove",{clientX:460,clientY:950,...mods});
    f.event("pointerup",{clientX:460,clientY:950,...mods});
  };
  marquee({shiftKey:true});expect(picks.get().group?.bodies[0]?.bodyId).toBe("sheet");
  marquee({ctrlKey:true});expect(picks.get().curve?.entityId).toBe("authored");

  const before=picks.get();
  click(250,{ctrlKey:true});
  expect(picks.get()).toBe(before); // Subtracting an unselected sheet does not revoke the curve proof.
  const calls=f.onExactMarquee.mock.calls.length;
  click(510,{shiftKey:true});click(510,{ctrlKey:true}); // Modified misses cannot clear selection.
  click(250,{ctrlKey:true,shiftKey:true});
  expect(picked).toHaveBeenCalledOnce();
  expect(picked).toHaveBeenCalledWith(expect.objectContaining({bodyId:"sheet",kind:"face"}),"subObject",true);
  expect(picks.get()).toBe(before);
  expect(f.onExactMarquee).toHaveBeenCalledTimes(calls);

  // Small hand jitter (8px) on Ctrl+Shift+Click turns into an empty marquee; fallback must still pick the face.
  f.event("pointerdown",{clientX:250,clientY:500,ctrlKey:true,shiftKey:true});
  f.event("pointermove",{clientX:258,clientY:500,ctrlKey:true,shiftKey:true});
  f.event("pointerup",{clientX:258,clientY:500,ctrlKey:true,shiftKey:true});
  expect(picked).toHaveBeenCalledTimes(2);
  expect(picked.mock.calls[1]).toEqual([expect.objectContaining({bodyId:"sheet",kind:"face"}),"subObject",true]);
});

it("uses two real native clicks to enter group edit, selects a leaf, then exits on empty double click",()=>{
  const f=fixture(), first=exactLine(f);
  const curve=first.view.curveCaches![0]!;
  const view={...first.view,curveCaches:[curve,{...curve,entityId:"another",positions:[[0,.35,0],[.5,.35,0]] as const}],
    documentGraph:{status:"ready" as const,unitSystem:4,metresPerUnit:1,sourceOmissions:[],
      layers:[{id:"l",name:"Default",parent:null,material:null,color:[140,140,140,0] as const,plot_color:[0,0,0,0] as const,
        plot_weight_mm:0,visible:true,locked:false,expanded:true}],
      materials:[],definitions:[],instances:[],definitionViews:[],groups:[{id:"g",name:"Exact group",members:["1","2"]}],
      objects:[curve.entityId,"another"].map((entityId,i)=>({id:String(i+1),entityId,name:"",owner:{kind:"model" as const},
        layer:"l",mode:"normal" as const,material:null,material_source:"layer" as const})),
    }};
  const selection=createExactInteractionSelectionV2(), mode=createExactGroupInteractionV2();
  const doubleClick=vi.fn(()=>{
    const action=mode.doubleClick(view,exactWholeSelectionEntityIdsV2(selection.get(),view));
    if(action)selection.clear();
    return !!action;
  });
  f.callbacks.onSelectMeshes.mockImplementation(()=>selection.clear());
  f.exactBinding.current={...bindKernelViewportV2(view,first.readLease),picked:vi.fn(),
    groupEdit:{current:mode.current,doubleClick},
    curve:{readLease:first.readLease,picked:(pick,_point,group)=>{
      if(group)selection.marquee(view,group,"replace");
      else selection.curve(view,pick);
    }}};
  f.display.sync(undefined,view);
  const click=(input:Partial<PointerEvent>={})=>{f.event("pointerdown",input);f.event("pointerup",input);};
  click();
  expect(selection.get().group?.curves.map(p=>p.entityId)).toEqual([curve.entityId,"another"]);
  click();
  f.event("dblclick");
  expect(doubleClick).toHaveBeenCalledOnce();
  expect(mode.current(view)).toBe("g");
  click();
  expect(selection.get().curve?.entityId).toBe(curve.entityId);
  const blank={clientX:870,clientY:770};
  click(blank);click(blank);f.event("dblclick",blank);
  expect(doubleClick).toHaveBeenCalledTimes(2);
  expect(mode.current(view)).toBeUndefined();
  expect(f.callbacks.onDoubleClickMesh).not.toHaveBeenCalled();
});

it("opens native BlockEdit from two current physical occurrence hits, not stale camera clicks",()=>{
  const f=fixture(), line=exactLine(f);
  const cache=line.view.curveCaches![0]!, matrix=[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
  const view={...line.view,curveCaches:[],documentGraph:{status:"ready" as const,unitSystem:4,metresPerUnit:1,
    sourceOmissions:[],groups:[],materials:[],layers:[{id:"layer",name:"Default",parent:null,material:null,
      color:[140,140,140,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0,visible:true,locked:false,expanded:true}],
    definitions:[{id:"def",name:"Column",description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
    objects:[{id:"member",entityId:cache.entityId,name:"Line",owner:{kind:"definition" as const,id:"def"},
      mode:"definition_member" as const,layer:"layer",material:null,material_source:"layer" as const}],
    instances:[{id:"copy",name:"Column 2",owner:{kind:"model" as const},mode:"normal" as const,layer:"layer",
      material:null,material_source:"layer" as const,definition:"def",native_transform:matrix,metre_transform:matrix}],
    definitionViews:[{objectId:"member",cache}],
  }};
  const picked=vi.fn(()=>true);
  f.exactBinding.current={...bindKernelViewportV2(view,line.readLease),picked:vi.fn(),blockEdit:{readLease:line.readLease,picked}};
  f.display.sync(undefined,view);
  const click=()=>{f.event("pointerdown");f.event("pointerup");};
  click();f.event("dblclick");expect(picked).not.toHaveBeenCalled();
  click();f.host.pickCameraKey.mockReturnValue("new camera");
  f.event("dblclick");expect(picked).not.toHaveBeenCalled();
  click();click();f.event("dblclick");
  expect(picked).toHaveBeenCalledOnce();
  expect(picked).toHaveBeenCalledWith({instanceId:"copy",objectId:"member"});
  expect(f.callbacks.onDoubleClickMesh).not.toHaveBeenCalled();
});

it("accepts anyPane transform point picks in Front/Right/4View while keeping single-pane tools strict",()=>{
  const f=fixture();
  const pick=vi.fn();
  Object.assign(f.callbacks,{onViewportPickPoint:pick});
  const basePlane=f.host.cplaneRef.current;
  const anyPaneFrame={plane:WORLD_FRONT_CPLANE,preset:"perspective" as const,anyPane:true as const,basePlane};
  f.host.layoutRef.current="4view";
  f.host.paneAtClient.mockReturnValue("front");
  f.host.sessionRef.current={commandName:"Rotate",stepIndex:0,prompt:"",options:{},pickedPoints:[],
    pickConstraint:{kind:"cplane"},canFinishWithEnter:false,selectedTargetIds:["body"],sourceCurve:null,
    viewportPointFrame:anyPaneFrame};
  f.event("pointerdown");f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(1);

  f.host.sessionRef.current={...f.host.sessionRef.current,commandName:"Line",
    viewportPointFrame:{plane:basePlane,preset:"perspective"}};
  f.event("pointerdown");f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(1);
});

it("invalid point ray and leaving pane retire transient paint and cached hover without cancelling command",()=>{
  const f=fixture(),invalid=vi.fn(),frames=new Map<number,FrameRequestCallback>();
  let n=0;
  vi.stubGlobal("requestAnimationFrame",(cb:FrameRequestCallback)=>{frames.set(++n,cb);return n;});
  vi.stubGlobal("cancelAnimationFrame",(id:number)=>frames.delete(id));
  const run=()=>{const scheduled=[...frames.values()];frames.clear();for(const cb of scheduled)cb(16);};
  const s:NonNullable<PointerFlowHost["sessionRef"]["current"]>={commandName:"Rectangle",stepIndex:0,prompt:"First point",pickedPoints:[],selectedTargetIds:[],canFinishWithEnter:false,options:{},pickConstraint:{kind:"cplane"},exactCurveConstruction:{hoverInvalid:invalid,point:()=>{},text:()=>{},preview:()=>null}};
  f.host.sessionRef.current=s;
  f.event("wheel");run();
  expect(f.callbacks.onViewportHoverPoint).toHaveBeenCalledTimes(1);
  f.host.lastHoverPickRef.current={} as never;
  f.host.computeInteractivePoint.mockReturnValueOnce(null as never);
  f.event("wheel");run();
  expect(invalid).toHaveBeenCalledTimes(1);
  expect(f.host.lastHoverPickRef.current).toBeNull();
  expect(f.callbacks.onViewportHoverPoint).toHaveBeenCalledTimes(1);
  expect(f.host.sessionRef.current).toBe(s);
  f.event("pointerleave");expect(invalid).toHaveBeenCalledTimes(2);
  expect(f.host.sessionRef.current).toBe(s);
});


it("releases only the current exact point command, while a new physical click remains valid",()=>{
  const f=fixture(),pick=vi.fn();Object.assign(f.callbacks,{onViewportPickPoint:pick});
  const base={stepIndex:0,prompt:"first",options:{},pickedPoints:[],pickConstraint:{kind:"cplane" as const},canFinishWithEnter:false,selectedTargetIds:[]};
  const old={...base,commandName:"Box",exactDocumentPoint:vi.fn()};
  const fresh={...base,commandName:"Box",exactDocumentPoint:vi.fn()};
  f.host.sessionRef.current=old;
  f.event("pointerdown");
  f.host.sessionRef.current=fresh;
  f.event("pointerup");
  expect(pick).not.toHaveBeenCalled();
  f.event("pointerdown");f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(1);
  expect(pick.mock.calls[0]![3]).toMatchObject({session:fresh,pane:"top"});
  // A press started in an ordinary interactive tool cannot land the first
  // point of the new exact command either; ordinary releases still work.
  const legacy={...base,commandName:"Rectangle"};
  f.host.sessionRef.current=legacy;f.event("pointerdown");
  f.host.sessionRef.current=fresh;f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(1);
  f.host.sessionRef.current=legacy;f.event("pointerdown");f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(2);
});

it("samples a held Fillet radius drag and commits once on distant release, not on cancel",()=>{
  const f=fixture(), pick=vi.fn();
  const cb=f.host.callbacksRef.current as PointerFlowHost["callbacksRef"]["current"];
  cb.onViewportPickPoint=pick;
  f.host.sessionRef.current={
    commandName:"Fillet",stepIndex:2,prompt:"Radius",options:{},pickedPoints:[],selectedTargetIds:[],
    canFinishWithEnter:true,pickConstraint:{kind:"cplane"},
    exactCurveConstruction:{dragToPick:true,point:vi.fn(),text:vi.fn(),preview:()=>null},
  };
  f.event("pointerdown");
  f.event("pointermove",{buttons:1,clientX:655});
  expect(f.callbacks.onViewportHoverPoint).toHaveBeenCalledWith([.2,0,0],null);
  expect(pick).not.toHaveBeenCalled();
  f.event("pointerup",{clientX:670});
  expect(pick).toHaveBeenCalledTimes(1);
  expect(f.callbacks.onSelectCurves).not.toHaveBeenCalled();
  f.event("pointerdown");f.event("pointercancel",{clientX:760});
  expect(pick).toHaveBeenCalledTimes(1);
});

it.each([
  ["Alt down / released before RMB", {altKey:true}, {}, false],
  ["Alt held at release", {}, {altKey:true}, false],
  ["Shift held at release", {}, {shiftKey:true}, false],
  ["Control held at release", {}, {ctrlKey:true}, false],
  ["Shift pressed and released during RMB", {}, {}, true],
] as const)("keeps a Rhino %s navigation gesture from cancelling or repeating commands",(_label,start,end,midShift)=>{
  const f=fixture(),finish=vi.fn(),cancel=vi.fn();
  Object.assign(f.callbacks,{onInteractiveFinish:finish,onInteractiveCancel:cancel});
  const line={commandName:"Line",stepIndex:1,prompt:"End",options:{},pickedPoints:[[0,0,0]],
    pickConstraint:{kind:"cplane"},canFinishWithEnter:false,selectedTargetIds:[]} as const;
  f.host.sessionRef.current=line as unknown as InteractiveSessionState;
  function gesture(){
    f.event("pointerdown",{button:2,buttons:2,...start});
    if(midShift){
      f.events.dispatchEvent(Object.assign(new Event("keydown"),{key:"Shift",code:"ShiftLeft",shiftKey:true}));
      f.events.dispatchEvent(Object.assign(new Event("keyup"),{key:"Shift",code:"ShiftLeft",shiftKey:false}));
    }
    f.event("pointerup",{button:2,buttons:0,...end});
  }
  gesture();
  expect(cancel).not.toHaveBeenCalled();
  expect(finish).not.toHaveBeenCalled();
  f.host.sessionRef.current=null;
  gesture();
  expect(f.callbacks.onRepeatLastCommand).not.toHaveBeenCalled();
  f.event("pointerdown",{button:2,buttons:2});
  f.event("pointerup",{button:2,buttons:0});
  expect(f.callbacks.onRepeatLastCommand).toHaveBeenCalledOnce();
});

it("short right-click on Gumball opens Gumball menu without repeating command; right-drag orbits instead",()=>{
  const f=fixture();
  const handle={kind:"center" as const,axisLocal:new THREE.Vector3(0,0,1),axisIndex:-1};
  (f.host.gumballRef as {current:unknown}).current={dragging:false,pick:()=>handle};
  const press={button:2,buttons:2,timeStamp:100};
  f.event("pointerdown",press);
  f.event("pointerup",{...press,timeStamp:150});
  expect(f.host.onOpenGumballMenu).toHaveBeenCalledWith({x:600,y:500});
  expect(f.callbacks.onOpenViewportMenu).not.toHaveBeenCalled();
  expect(f.callbacks.onRepeatLastCommand).not.toHaveBeenCalled();

  f.host.onOpenGumballMenu.mockClear();
  f.event("pointerdown",press);
  f.event("pointermove",{...press,clientX:620});
  f.event("pointerup",{...press,clientX:620,timeStamp:300});
  expect(f.host.onOpenGumballMenu).not.toHaveBeenCalled();
  expect(f.callbacks.onOpenViewportMenu).not.toHaveBeenCalled();
  expect(f.callbacks.onRepeatLastCommand).not.toHaveBeenCalled();
});

it("commits fast interactive Move click with moderate release slip at press point and ignores long drag",()=>{
  const f=fixture(),pick=vi.fn();
  (f.callbacks as Record<string,unknown>).onViewportPickPoint=pick;
  f.host.sessionRef.current={
    commandName:"Move",stepIndex:0,prompt:"Point to move from:",options:{},pickedPoints:[],selectedTargetIds:["body"],
    canFinishWithEnter:true,pickConstraint:{kind:"cplane"},
  };
  f.event("pointerdown",{clientX:300,clientY:400});
  f.event("pointermove",{buttons:1,clientX:314,clientY:408});
  f.event("pointerup",{clientX:314,clientY:408});
  expect(f.host.computeInteractivePoint).toHaveBeenCalledWith(300,400,"top",false,false,true);
  expect(pick).toHaveBeenCalledTimes(1);

  pick.mockClear();
  (f.host.computeInteractivePoint as ReturnType<typeof vi.fn>).mockClear();
  f.event("pointerdown",{clientX:300,clientY:400});
  f.event("pointermove",{buttons:1,clientX:350,clientY:400});
  f.event("pointerup",{clientX:350,clientY:400});
  expect(pick).not.toHaveBeenCalled();
});

it("keeps a SuperLine click spanning a previous publication within the same pencil frame",()=>{
  const f=fixture(),pick=vi.fn();
  Object.assign(f.callbacks,{onViewportPickPoint:pick});
  setViewportInteractionProfile("sketchup");
  const frame={plane:f.host.cplaneRef.current,preset:"perspective" as const,anyPane:true as const};
  const pencil={commandName:"Line",stepIndex:1,prompt:"next",options:{},pickedPoints:[],
    pickConstraint:{kind:"cplane" as const},canFinishWithEnter:false,selectedTargetIds:[],
    exactPencilDrag:vi.fn(),sketchPencil:true as const,viewportPointFrame:frame};
  f.host.sessionRef.current=pencil;
  f.event("pointerdown");
  const next={...pencil};
  f.host.sessionRef.current=next;
  f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(1);
  expect(pick.mock.calls[0]![3].session).toBe(next);
  f.event("pointerdown");
  f.host.sessionRef.current={...next,viewportPointFrame:{...frame}};
  f.event("pointerup");
  expect(pick).toHaveBeenCalledTimes(1);
});

it("active exact edge command selects real edges without chords, adds across bodies, Ctrl subtracts and marquee excludes faces",()=>{
  const f=fixture(),lease={documentId:"multi-edge-pointer",revision:1},picks=createExactInteractionSelectionV2(),picked=vi.fn();
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const cache=(bodyId:string,left:number,right:number)=>({
    bodyId,placement,positions:[[left,-.6,0],[right,-.6,0],[right,.6,0],[left,.6,0]] as [number,number,number][],
    normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]] as [number,number,number][],
    indices:[0,1,2,0,2,3],triangleFaceIds:["face","face"],
    edges:[[left,-.6,0],[right,-.6,0],[right,.6,0],[left,.6,0]] as [number,number,number][],edgeSegmentIds:["bottom","top"],
  });
  const view={...lease,undoDepth:0,redoDepth:0,unavailable:[],caches:[cache("left",-.8,-.2),cache("right",.2,.8)]};
  const binding=bindKernelViewportV2(view,()=>lease);
  const sub=bindExactSubobjectEditV2(binding,()=>lease);
  f.exactBinding.current={...binding,...sub,orderedPicking:true,componentPicking:"edge",picked,pickedComponents:(hits,mode)=>{
    expect(hits.every(p=>p.kind==="edge"&&sub.owns(p))).toBe(true);
    picks.components(view,hits,mode);
  }};
  f.display.sync(undefined,view);
  const click=(x:number,y:number,mods:Partial<PointerEvent>={})=>{
    f.event("pointerdown",{clientX:x,clientY:y,...mods});f.event("pointerup",{clientX:x,clientY:y,...mods});
  };
  const selected=()=>picks.get().subObjects??(picks.get().body?[picks.get().body!.pick]:[]);
  click(250,800);click(750,800);click(750,200,{shiftKey:true});click(250,200,{shiftKey:true});
  expect(selected().map(p=>[p.bodyId,p.id])).toEqual([["left","bottom"],["right","bottom"],["right","top"],["left","top"]]);
  click(750,800,{ctrlKey:true});expect(selected().map(p=>p.id)).toEqual(["bottom","top","top"]);
  click(500,500);expect(selected()).toHaveLength(3);
  f.event("pointerdown",{clientX:50,clientY:50,ctrlKey:true});f.event("pointermove",{clientX:950,clientY:950,ctrlKey:true});f.event("pointerup",{clientX:950,clientY:950,ctrlKey:true});
  expect(selected()).toHaveLength(0);
  expect(picked).not.toHaveBeenCalled();expect(f.onExactMarquee).not.toHaveBeenCalled();expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
});

it("Shell face mode keeps whole-body picks and actual Ctrl+Shift native faces separate; Ctrl subtracts just the face",()=>{
  const f=fixture(),lease={documentId:"shell-pick",revision:2},picks=createExactInteractionSelectionV2();
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const cache=(bodyId:string,left:number,right:number)=>({
    bodyId,placement,positions:[[left,-.6,0],[right,-.6,0],[right,.6,0],[left,.6,0]] as [number,number,number][],
    normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]] as [number,number,number][],
    indices:[0,1,2,0,2,3],triangleFaceIds:["lower","upper"],
    edges:[[left,-.6,0],[right,-.6,0],[right,.6,0],[left,.6,0]] as [number,number,number][],edgeSegmentIds:["bottom","top"],
  });
  const view={...lease,undoDepth:0,redoDepth:0,unavailable:[],caches:[cache("left",-.8,-.2),cache("right",.2,.8)]};
  const binding=bindKernelViewportV2(view,()=>lease),sub=bindExactSubobjectEditV2(binding,()=>lease);
  const bodies=new Map<string,Parameters<typeof picks.solidFeature>[1][number]>(),faces=new Map<string,Parameters<typeof picks.solidFeature>[2][number]>();
  const sync=()=>picks.solidFeature(view,[...bodies.values()],[...faces.values()]);
  f.exactBinding.current={...binding,...sub,orderedPicking:true,componentPicking:"face",picked(pick,intent){
    expect(intent).toBe("body");expect(binding.bodyEditSelection(pick)).toBeTruthy();bodies.set(pick.bodyId,pick);sync();
  },pickedComponents(hits,mode){
    expect(hits.every(p=>p.kind==="face"&&sub.owns(p))).toBe(true);
    for(const p of hits){const key=p.bodyId+"/"+p.id;if(mode==="remove")faces.delete(key);else faces.set(key,p);}
    sync();
  }};
  f.display.sync(undefined,view);
  const click=(x:number,y:number,mods:Partial<PointerEvent>={})=>{
    f.event("pointerdown",{clientX:x,clientY:y,...mods});f.event("pointerup",{clientX:x,clientY:y,...mods});
  };
  click(750,500);expect(picks.get().body?.intent).toBe("body");
  click(330,700,{ctrlKey:true,shiftKey:true});click(170,300,{ctrlKey:true,shiftKey:true});
  expect(picks.get().group?.bodies.map(p=>p.bodyId)).toEqual(["right"]);
  expect(picks.get().subObjects?.map(p=>[p.bodyId,p.id])).toEqual([["left","lower"],["left","upper"]]);
  click(330,700,{ctrlKey:true});
  expect(picks.get().subObjects?.map(p=>p.id)).toEqual(["upper"]);
  expect(picks.get().group?.bodies.map(p=>p.bodyId)).toEqual(["right"]);
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
});

it.each(["edge","face"] as const)("resolves the actual %s through an active ordered component-selection session",kind=>{
  const f=fixture(),lease={documentId:"wave5-components",revision:2},picked=vi.fn(),component=vi.fn();
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const cache={bodyId:"panel",placement,positions:[[-.8,-.6,0],[-.2,-.6,0],[-.2,.6,0],[-.8,.6,0]] as [number,number,number][],
    normals:Array.from({length:4},()=>[0,0,1] as [number,number,number]),indices:[0,1,2,0,2,3],triangleFaceIds:["panel-face","panel-face"],
    edges:[[-.8,-.6,0],[-.2,-.6,0]] as [number,number,number][],edgeSegmentIds:["panel-edge"]};
  const view={...lease,undoDepth:0,redoDepth:0,unavailable:[],caches:[cache]};
  const binding=bindKernelViewportV2(view,()=>lease),sub=bindExactSubobjectEditV2(binding,()=>lease);
  f.exactBinding.current={...binding,...sub,orderedPicking:true,componentPicking:kind,picked,
    pickedComponents:(hits,mode)=>{expect(hits.every(h=>sub.owns(h))).toBe(true);component(hits,mode);}};
  f.display.sync(undefined,view);
  const session:NonNullable<typeof f.host.sessionRef.current>={commandName:kind==="edge"?"MatchSrf":"MoveFace",
    stepIndex:0,options:{__selecting:"Yes"},pickedPoints:[],prompt:"Pick a native component",selectedTargetIds:[],
    canFinishWithEnter:false,pickConstraint:{kind:"cplane"},exactComponentPostSelect:()=>f.host.sessionRef.current===session};
  f.host.sessionRef.current=session;
  const where={clientX:250,clientY:kind==="edge"?800:500};
  f.event("pointerdown",where);f.event("pointerup",where);
  expect(component).toHaveBeenCalledWith([expect.objectContaining({kind,id:"panel-"+kind,bodyId:"panel"})],"add");
  expect(picked).not.toHaveBeenCalled();
  expect(f.onExactMarquee).not.toHaveBeenCalled();
  f.event("pointerdown",where);
  f.host.sessionRef.current={...session,exactComponentPostSelect:()=>true};
  f.event("pointerup",where);
  expect(component).toHaveBeenCalledTimes(1);
});

it("native control grips use plain, Shift and Ctrl clicks, physical marquee and one atomic drag release",()=>{
  const f=fixture(),view={documentId:"grips",revision:1,caches:[],undoDepth:0,redoDepth:0,unavailable:[]};
  const binding=bindKernelViewportV2(view,()=>view);
  let selected:string[]=[],live=true;
  const hover=vi.fn((_delta:readonly [number,number,number])=>{}),finish=vi.fn(),cancel=vi.fn(),begin=vi.fn(()=>({current:()=>live,hover,finish,cancel}));
  const select=vi.fn((keys:readonly string[],mode:"replace"|"add"|"remove")=>{
    selected=mode==="replace"?[...keys]:mode==="remove"?selected.filter(k=>!keys.includes(k)):[...new Set([...selected,...keys])];
  });
  const grips=[
    {key:"a",entityId:"curve",kind:"pole" as const,position:[-.4,0,0] as const},
    {key:"b",entityId:"curve",kind:"pole" as const,position:[.4,0,0] as const},
  ];
  f.exactBinding.current={...binding,picked:vi.fn(),controls:{view,grips,get selected(){return selected;},current:()=>live,select,begin}};
  const click=(x:number,mods:Partial<PointerEvent>={})=>{f.event("pointerdown",{clientX:x,clientY:500,...mods});f.event("pointerup",{clientX:x,clientY:500,...mods});};
  click(300);click(700,{shiftKey:true});expect(selected).toEqual(["a","b"]);
  click(300,{ctrlKey:true});expect(selected).toEqual(["b"]);
  f.event("pointerdown",{clientX:250,clientY:450});
  f.event("pointermove",{clientX:750,clientY:550});f.event("pointerup",{clientX:750,clientY:550});
  expect(selected).toEqual(["a","b"]);
  f.event("pointerdown",{clientX:300,clientY:500});
  f.event("pointermove",{clientX:350,clientY:550});
  expect(begin).toHaveBeenCalledWith("a");expect(finish).not.toHaveBeenCalled();
  expect(hover.mock.calls[0][0][0]).toBeCloseTo(.1);
  expect(hover.mock.calls[0][0][1]).toBeCloseTo(-.1);
  f.event("pointerup",{clientX:350,clientY:550});
  expect(finish).toHaveBeenCalledTimes(1);expect(selected).toEqual(["a","b"]);
  f.event("pointerdown",{clientX:300,clientY:500});f.event("pointermove",{clientX:350,clientY:500});
  f.event("pointercancel",{clientX:350,clientY:500});expect(cancel).toHaveBeenCalledTimes(1);
  expect(finish).toHaveBeenCalledTimes(1);
  f.event("pointerdown",{clientX:300,clientY:500});f.event("pointermove",{clientX:340,clientY:500});
  live=false;f.event("pointerup",{clientX:340,clientY:500});
  expect(cancel).toHaveBeenCalledTimes(2);expect(finish).toHaveBeenCalledTimes(1);
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  expect(f.onExactMarquee).not.toHaveBeenCalled();
});

it("Rhino Line Ctrl is momentary after the first point, with matching hover and click and release",()=>{
  const f=fixture(true),pick=vi.fn();
  Object.assign(f.callbacks,{onViewportPickPoint:pick});
  f.element.focus();
  const first={commandName:"Line",stepIndex:0,prompt:"first",options:{},pickedPoints:[] as [number,number,number][],
    pickConstraint:{kind:"cplane" as const},canFinishWithEnter:false,selectedTargetIds:[]};
  const key=(type:string)=>f.events.dispatchEvent(Object.assign(new Event(type,{cancelable:true}),
    {key:"Control",code:"ControlLeft",ctrlKey:type==="keydown",repeat:false,altKey:false,shiftKey:false,metaKey:false,getModifierState:()=>false}));
  f.host.sessionRef.current=first;
  key("keydown");expect(f.host.beginRhinoElevator).not.toHaveBeenCalled();key("keyup");
  f.event("pointerdown");f.event("pointerup");expect(pick).toHaveBeenCalledTimes(1);
  f.host.sessionRef.current={...first,stepIndex:1,pickedPoints:[[1,2,0]]};
  f.event("pointermove",{buttons:0});
  key("keydown");
  expect(f.host.beginRhinoElevator).toHaveBeenLastCalledWith("top",[1,2,0],true);
  expect(f.callbacks.onViewportHoverPoint).toHaveBeenLastCalledWith([1,2,4],null);
  key("keyup");expect(f.callbacks.onViewportHoverPoint).toHaveBeenLastCalledWith([.2,0,0],null);
  f.event("pointermove",{buttons:0,ctrlKey:true});
  expect(f.callbacks.onViewportHoverPoint).toHaveBeenLastCalledWith([1,2,4],null);
  f.event("pointerdown",{ctrlKey:true});f.event("pointerup",{ctrlKey:true});
  expect(pick).toHaveBeenCalledTimes(2);expect(pick.mock.calls[1]![0]).toEqual([1,2,4]);
  key("keyup");
  expect(f.host.hasActiveRhinoElevator()).toBe(false);
  // The release modifier is authoritative even if Ctrl was held at press.
  f.event("pointerdown",{ctrlKey:true});
  key("keyup");f.event("pointerup",{ctrlKey:false});
  expect(pick.mock.calls[2]![0]).toEqual([.2,0,0]);
  setViewportInteractionProfile("sketchup");
  f.host.sessionRef.current={...first,stepIndex:1,pickedPoints:[[1,2,0]],sketchPencil:true};
  f.host.beginRhinoElevator.mockClear();
  f.event("pointermove",{buttons:0,ctrlKey:true});
  expect(f.host.beginRhinoElevator).not.toHaveBeenCalled();
});

it.each(["Line","Polyline"])("Rhino %s Shift refreshes the held sloping inference and commits the same projected point",commandName=>{
  const f=fixture(),pick=vi.fn();Object.assign(f.callbacks,{onViewportPickPoint:pick});f.element.focus();
  f.host.sessionRef.current={commandName,stepIndex:1,prompt:"end",options:{},pickedPoints:[[1,2,3]],
    pickConstraint:{kind:"cplane"},canFinishWithEnter:false,selectedTargetIds:[]};
  const scope={session:f.host.sessionRef.current,pane:"top" as const,plane:WORLD_TOP_CPLANE,revision:0,layout:"single" as const};
  const inference=createVisualLineInference({scope:()=>scope,schedule:setTimeout,cancel:clearTimeout,acquired:()=>{}});
  f.host.computeInteractivePoint.mockImplementation((_x,_y,_pane,shift)=>{
    const hit=inference.resolve(scope,!!shift,new THREE.Ray(new THREE.Vector3(3,6,20),new THREE.Vector3(0,0,-1)),()=>[[2,4,6]]);
    return {point:hit?.point??[3,6,0],snap:null};
  });
  const key=(type:string)=>(type==="keydown"?f.element:f.events).dispatchEvent(Object.assign(new Event(type,{cancelable:true}),{key:"Shift",code:"ShiftLeft",shiftKey:type==="keydown",ctrlKey:false,metaKey:false,altKey:false,repeat:false,getModifierState:()=>false}));
  f.event("pointermove",{buttons:0});key("keydown");
  const calls=f.callbacks.onViewportHoverPoint.mock.calls,hover=calls[calls.length-1]?.[0];
  expect(hover?.[2]).toBeCloseTo(9);
  f.event("pointerdown",{shiftKey:true});f.event("pointerup",{shiftKey:true});
  expect(pick.mock.calls[0]?.[0]).toEqual(hover);
  key("keyup");expect(f.callbacks.onViewportHoverPoint).toHaveBeenLastCalledWith([3,6,0],null);
});

it("SketchUp brush defers single face, double-clicks one body, and paints only exact marquee faces",()=>{
  vi.useFakeTimers();
  try{
    const f=fixture(),lease={documentId:"paint-doc",revision:4},action=vi.fn();
    setViewportInteractionProfile("sketchup");
    const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    const positions=[[-.8,-.8,0],[-.2,-.8,0],[-.5,.8,0],[.2,-.8,0],[.8,-.8,0],[.5,.8,0]] as const;
    const cache={bodyId:"body",placement,positions,normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1],[0,0,1],[0,0,1]] as const,
      indices:[0,1,2,3,4,5],triangleFaceIds:["left-face","right-face"],edges:[[-.8,-.8,0],[-.2,-.8,0]] as const,edgeSegmentIds:["edge"]};
    const view={...lease,undoDepth:0,redoDepth:0,unavailable:[],caches:[cache]};
    f.exactBinding.current={...bindKernelViewportV2(view,()=>lease),picked:vi.fn()};
    f.display.sync(undefined,view);
    Object.assign(f.callbacks,{onPaintNativeAppearance:action});
    const click=(x:number)=>{f.event("pointerdown",{clientX:x});f.event("pointerup",{clientX:x});};
    click(250);expect(action).not.toHaveBeenCalled();
    vi.advanceTimersByTime(500);
    expect(action).toHaveBeenCalledTimes(1);expect(action).toHaveBeenCalledWith([expect.objectContaining({bodyId:"body",kind:"face",id:"left-face"})],false);
    action.mockClear();
    click(250);vi.advanceTimersByTime(100);click(250);f.event("dblclick",{clientX:250});vi.advanceTimersByTime(500);
    expect(action).toHaveBeenCalledTimes(1);expect(action).toHaveBeenCalledWith([expect.objectContaining({bodyId:"body",kind:"face",id:"left-face"})],true);
    expect(f.callbacks.onDoubleClickMesh).not.toHaveBeenCalled();
    action.mockClear();
    click(250);vi.advanceTimersByTime(100);click(750);vi.advanceTimersByTime(500);
    expect(action.mock.calls.map(([ps,whole])=>[ps[0].id,whole])).toEqual([["left-face",false],["right-face",false]]);
    action.mockClear();
    const drag=()=>{f.event("pointerdown",{clientX:50,clientY:50});f.event("pointermove",{clientX:450,clientY:950});f.event("pointerup",{clientX:450,clientY:950});};
    drag();
    expect(f.host.setMarquee).toHaveBeenCalledWith({startX:50,startY:50,curX:450,curY:950},false);
    expect(action).toHaveBeenCalledTimes(1);expect(action).toHaveBeenCalledWith([expect.objectContaining({bodyId:"body",kind:"face",id:"left-face"})],false);
    expect(f.onExactMarquee).not.toHaveBeenCalled();
    expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
    action.mockClear();
    f.event("pointerdown",{clientX:350,clientY:450});f.event("pointermove",{clientX:200,clientY:550});f.event("pointerup",{clientX:200,clientY:550});
    expect(action).toHaveBeenCalledTimes(1);
    expect(action).toHaveBeenCalledWith([expect.objectContaining({id:"left-face"})],false);
    action.mockClear();f.host.lockedRef.current=["body"];drag();click(250);vi.advanceTimersByTime(500);
    expect(action).not.toHaveBeenCalled();
    f.host.lockedRef.current=[];click(250);
    Object.assign(f.callbacks,{onPaintNativeAppearance:undefined});
    vi.advanceTimersByTime(500);expect(action).not.toHaveBeenCalled();
  }finally{vi.useRealTimers();}
});

it("MoveEdge postselect accepts only a near native edge, then restores ordinary point acquisition and commits its true ID",async()=>{
  const f=fixture(),lease={documentId:"move-edge-postselect",revision:3};
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const cache={bodyId:"native-box",placement,positions:[[-.8,-.6,0],[-.2,-.6,0],[-.2,.6,0],[-.8,.6,0]] as [number,number,number][],
    normals:Array.from({length:4},()=>[0,0,1] as [number,number,number]),indices:[0,1,2,0,2,3],triangleFaceIds:["native-face","native-face"],
    edges:[[-.8,-.6,0],[-.2,-.6,0],[-.2,.6,0],[-.8,.6,0]] as [number,number,number][],edgeSegmentIds:["native-bottom","native-top"],
    topologyVertices:[{id:"native-vertex",position:[-.8,-.6,0] as const}]};
  const view={...lease,undoDepth:0,redoDepth:0,unavailable:[],caches:[cache]};
  const base=bindKernelViewportV2(view,()=>lease),sub=bindExactSubobjectEditV2(base,()=>lease);
  const picked=vi.fn(),published=vi.fn(()=>true),execute=vi.fn(async()=>({kind:"published"}));
  const tool=createExactSingleComponentToolV2({current:()=>lease,selected:()=>[],owns:p=>sub.owns(p)&&!base.ownsBody(p),
    publish:published,prepare:sub.prepare,execute,mode(kind){f.exactBinding.current={...binding,componentPicking:kind,exclusiveComponentPicking:!!kind};},
    notify:vi.fn(),session:()=>f.host.sessionRef.current,setSession:s=>{f.host.sessionRef.current=s;},retain:()=>()=>{}});
  const binding={...base,...sub,picked,pickedComponents:(hits:Parameters<typeof tool.pick>[0],mode:"add"|"remove"|"replace"="add")=>tool.pick(hits,mode)};
  f.exactBinding.current=binding;f.display.sync(undefined,view);
  tool.start("MoveEdge","","mm");
  const click=(x:number,y:number)=>{f.event("pointerdown",{clientX:x,clientY:y});f.event("pointerup",{clientX:x,clientY:y});};
  click(250,500);expect(published).not.toHaveBeenCalled();expect(picked).not.toHaveBeenCalled();
  // 7 px outside the visible exact silhouette (old idle aperture was 4 px).
  f.event("pointermove",{clientX:250,clientY:807,buttons:0});
  expect(f.display.group.getObjectByName("exact-command-component-hover")).toBeDefined();
  click(250,807);expect(published).toHaveBeenCalledWith(expect.objectContaining({kind:"edge",id:"native-bottom",bodyId:"native-box"}));
  expect(f.exactBinding.current?.componentPicking).toBeUndefined();
  expect(f.host.sessionRef.current?.commandName).toBe("MoveEdge");
  const first=f.host.sessionRef.current!;
  const pointPick=vi.fn((pt:[number,number,number],_snap:unknown,_curve:unknown,source:import("../types/blueprint").InteractiveViewportPointSource)=>
    f.host.sessionRef.current?.exactDocumentPoint?.(pt,source));
  Object.assign(f.callbacks,{onViewportPickPoint:pointPick});
  f.host.computeInteractivePoint.mockReturnValueOnce({point:[0,0,0],snap:null});
  click(450,500);
  const second=f.host.sessionRef.current!;
  expect(second).not.toBe(first);expect(second.pickedPoints).toEqual([[0,0,0]]);
  first.exactDocumentPoint?.([9,9,9],{session:first,generation:0});
  expect(execute).not.toHaveBeenCalled();
  f.host.computeInteractivePoint.mockReturnValueOnce({point:[0,.25,0],snap:null});
  click(450,375);
  expect(pointPick).toHaveBeenCalledTimes(2);
  await Promise.resolve();await Promise.resolve();
  expect(execute).toHaveBeenCalledWith(lease,{type:"move_edge",target:{body:"native-box",edge:"native-bottom"},local_displacement:{x:0,y:.25,z:0}});
  expect(tool.active()).toBe(false);expect(f.host.sessionRef.current).toBeNull();
  // Retiring a selection mid-press cannot leak that release into whole-body picking.
  tool.start("MoveEdge","","m");f.event("pointerdown",{clientX:250,clientY:807});
  tool.cancel();f.event("pointerup",{clientX:250,clientY:807});
  expect(published).toHaveBeenCalledTimes(1);expect(picked).not.toHaveBeenCalled();
});

it("exclusive face targets use plain clicks and never publish a body or edge; mixed Shell still uses its separate chord",()=>{
  const f=fixture(),lease={documentId:"typed-face",revision:1};
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const cache={bodyId:"panel",placement,positions:[[-.8,-.6,0],[-.2,-.6,0],[-.2,.6,0],[-.8,.6,0]] as [number,number,number][],
    normals:Array.from({length:4},()=>[0,0,1] as [number,number,number]),indices:[0,1,2,0,2,3],triangleFaceIds:["face","face"],
    edges:[[-.8,-.6,0],[-.2,-.6,0]] as [number,number,number][],edgeSegmentIds:["edge"]};
  const view={...lease,undoDepth:0,redoDepth:0,unavailable:[],caches:[cache]};
  const base=bindKernelViewportV2(view,()=>lease),sub=bindExactSubobjectEditV2(base,()=>lease),picked=vi.fn(),pickedComponents=vi.fn();
  f.exactBinding.current={...base,...sub,picked,pickedComponents,componentPicking:"face",exclusiveComponentPicking:true};
  f.display.sync(undefined,view);
  f.event("pointermove",{clientX:250,clientY:500,buttons:0});
  expect(f.display.group.getObjectByName("exact-command-component-hover")).toBeDefined();
  f.event("pointerdown",{clientX:250,clientY:500});f.event("pointerup",{clientX:250,clientY:500});
  expect(pickedComponents).toHaveBeenCalledWith([expect.objectContaining({kind:"face",id:"face"})],"add");
  f.event("pointerdown",{clientX:250,clientY:807});f.event("pointerup",{clientX:250,clientY:807});
  expect(pickedComponents).toHaveBeenCalledTimes(1);expect(picked).not.toHaveBeenCalled();
  f.event("pointerleave");expect(f.display.group.getObjectByName("exact-command-component-hover")).toBeUndefined();
});

it.each(["before the second release","after the second release"] as const)(
  "keeps two actual SubDBox clicks when the native worker opens %s",async readiness=>{
    const f=fixture(),lease={documentId:"SubD pointer host",revision:0};
    const chart={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    let current:typeof lease|undefined,ready!:()=>void;
    const opening=new Promise<typeof lease>(resolve=>{ready=()=>{current=lease;resolve(lease);};});
    const view={...lease,caches:[],unavailable:[],undoDepth:0,redoDepth:0};
    const peek=vi.fn(async()=>undefined),execute=vi.fn(async()=>({kind:"published"}));
    const driver=createExactSubdToolV2({
      current:()=>current,openSubdPrimitive:()=>opening,selected:()=>[],clear:vi.fn(),mint:()=>"body",
      session:()=>f.host.sessionRef.current,setSession:s=>{f.host.sessionRef.current=s;},
      paint:vi.fn(),report:vi.fn(),peek,execute,
    },()=>current?view:undefined);
    const accept=vi.fn((point:[number,number,number],_snap:unknown,_id:unknown,source:import("../types/blueprint").InteractiveViewportPointSource)=>{
      f.host.sessionRef.current?.exactCurveConstruction?.point(point,source);
    });
    Object.assign(f.callbacks,{onViewportPickPoint:accept});
    driver.start("SubDBox","","m",chart);
    f.host.computeInteractivePoint.mockReturnValueOnce({point:[1,2,3],snap:null});
    f.event("pointerdown",{clientX:200});f.event("pointerup",{clientX:200});
    expect(f.host.sessionRef.current?.pickedPoints).toEqual([[1,2,3]]);
    const atSecondPress=f.host.sessionRef.current;
    f.event("pointerdown",{clientX:400});
    const readyHost=async()=>{
      ready();
      await Promise.resolve();
      f.exactBinding.current={...bindKernelViewportV2(view,()=>current),picked:vi.fn()};
      f.display.sync(undefined,view);
    };
    if(readiness==="before the second release"){
      await readyHost();
      expect(f.host.sessionRef.current).toBe(atSecondPress);
    }
    f.host.computeInteractivePoint.mockReturnValueOnce({point:[4,5,3],snap:null});
    f.event("pointerup",{clientX:400});
    const heightStage=f.host.sessionRef.current;
    if(readiness==="after the second release"){await readyHost();expect(f.host.sessionRef.current).toBe(heightStage);}
    expect(accept).toHaveBeenCalledTimes(2);
    expect(heightStage?.pickedPoints).toEqual([[1,2,3],[4,5,3]]);
    expect(heightStage?.pickConstraint).toMatchObject({kind:"surface-distance",basePoint:[4,5,3],axis:[0,0,1]});
    expect(heightStage?.canFinishWithEnter).toBe(false);
    expect(peek).not.toHaveBeenCalled();expect(execute).not.toHaveBeenCalled();
  },
);
