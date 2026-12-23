import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { afterEach, expect, it, vi } from "vitest";
import { WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE } from "./cplane";
import { createExactInteractionSelectionV2 } from "../app/exactInteractionSelectionV2";
import { createExactGroupInteractionV2, exactWholeSelectionEntityIdsV2 } from "../app/exactGroupEditV2";
import { bindKernelViewportV2 } from "../app/kernelViewportV2";
import { projectKernelReadReplyV2 } from "../app/kernelReadProjectionV2";
import { setViewportInteractionProfile, viewportInteractionProfile } from "../rhino/interactionPreference";
import { KernelReadDisplay, type KernelViewportV2Binding } from "./kernelReadDisplay";
import { frontContextHit, type FrontHit } from "./frontContextHit";
import { pickViewKey } from "./navigationPick";
import { PointerOwner } from "./pointerOwner";
import { bindViewportPointerFlow } from "./useViewportPointerFlow";
import type { DownInfo, PointerFlowHost } from "./viewportPointerPorts";

const ref = <T>(current: T) => ({current});
const bound: (() => void)[] = [];
afterEach(() => {
  while (bound.length) bound.pop()!();
  setViewportInteractionProfile("rhino");
  vi.unstubAllGlobals();
});

/** Exercise the real native listener installation and event phases without a WebGL context.
 * Pointer-up bubbles to the window with the originating canvas as its target. */
function fixture() {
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
  const host = {
    interactionProfileRef:{get current(){return viewportInteractionProfile();}},
    setRhinoAlt(next:boolean){const changed=altSuspended!==next;altSuspended=next;return changed;},
    osnapSuspended:()=>altSuspended,
    activeRhinoDirection:()=>undefined,recordRhinoDirectionSample:()=>undefined,clearRhinoDirection:vi.fn(),toggleRhinoDirection:()=>false,
    activeRhinoElevator:()=>undefined,beginRhinoElevator:()=>false,clearRhinoElevator:()=>false,
    referenceInputs:ref({documentRevision:0}),
    canvasWrapRef:ref(wrap), activePaneRef:ref("top" as const), paneAtClient:vi.fn<()=>"top"|"front">(()=>"top"),
    panesRef:ref(new Map([["top" as const,pane]])), rendererRef:ref({domElement:wrap}),
    paneRectForPreset:vi.fn(()=>({left:0,top:0,width:1000,height:1000})), containerSize:()=>({w:1000,h:1000}),
    pointerOwner:new PointerOwner(),downInfoRef:ref<DownInfo | null>(null),ctrlDollyRef:ref(null),
    layoutRef:ref<"single"|"4view">("single"),cplaneRef:ref(WORLD_TOP_CPLANE),CAD_DISPLAY_PILOT:false,sessionRef,setActivePanePreset:vi.fn(),
    gumballRef:ref(null),gumballDraggingRef:ref(false),gumballCopyRef:ref(false),setGumballCopy:vi.fn(),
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
    smartTrack:{clearTracking:vi.fn()}, hoverGripMeshRef:ref(null),
    computeInteractivePoint:vi.fn(()=>({point:[.2,0,0] as [number,number,number],snap:null})),cacheHoverPick:vi.fn(),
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

function exactLine(f: ReturnType<typeof fixture>, offset=0) {
  const lease={documentId:"pointer-doc",revision:2};
  const placement={origin:{x:offset,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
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

it.each(["overlay click","marquee"])("ignores a stale %s on a replaced read, even with reused document ID and revision",kind=>{
  const f=fixture();
  exactLine(f);
  f.event("pointerdown",{clientX:300,clientY:400});
  if(kind==="marquee")f.event("pointermove",{clientX:650,clientY:550});
  const replacement=exactLine(f);
  f.host.pickLightOrAnnotationAt.mockReturnValue({lightId:null,annotationId:"new-note",dotOverlay:true});
  f.event("pointerup",kind==="marquee"?{clientX:650,clientY:550}:{clientX:300,clientY:400});
  expect(replacement.picked).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectAnnotation).not.toHaveBeenCalled();
  expect(f.onExactMarquee).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectCurves).not.toHaveBeenCalled();
});

it.each([
  {shiftKey:false,ctrlKey:false,mode:"replace"},
  {shiftKey:true,ctrlKey:false,mode:"add"},
  {shiftKey:false,ctrlKey:true,mode:"remove"},
])("clips a $mode marquee to its original pane when released across the seam",({mode,...mods})=>{
  const f=fixture(),line=exactLine(f);
  f.host.layoutRef.current="4view";
  f.host.paneRectForPreset.mockReturnValue({left:0,top:0,width:500,height:1000});
  f.event("pointerdown",{clientX:235,clientY:480,...mods});
  f.event("pointermove",{clientX:530,clientY:520,...mods});
  f.host.paneAtClient.mockReturnValue("front");
  f.event("pointerup",{clientX:530,clientY:520,...mods});
  expect(f.onExactMarquee).toHaveBeenCalledWith(expect.objectContaining({
    curves:[expect.objectContaining({entityId:"authored"})],
  }),mode);
  const pick=f.onExactMarquee.mock.calls[0]![0].curves[0]!;
  expect(f.display.ownsExactCurvePickV2(line.view,line.readLease,pick)).toBe(true);
  expect(f.host.setMarquee).toHaveBeenCalledWith({startX:235,startY:480,curX:500,curY:520},expect.anything());
});

it("does not accept a non-marquee click released across a pane seam",()=>{
  const f=fixture(),line=exactLine(f);
  f.host.layoutRef.current="4view";
  f.event("pointerdown",{clientX:600,clientY:500});
  f.host.paneAtClient.mockReturnValue("front");
  f.event("pointerup",{clientX:601,clientY:500});
  expect(line.picked).not.toHaveBeenCalled();
  expect(f.onExactMarquee).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
});

it.each(["curve","blank","component","marquee"])("never replays an old camera's %s release against the current exact view",kind=>{
  const f=fixture(),line=exactLine(f),onSelectSubObject=vi.fn();
  Object.assign(f.callbacks,{onSelectSubObject});
  const keys={clientX:kind==="blank"?100:600,clientY:500,ctrlKey:kind==="component",shiftKey:kind==="component"};
  f.event("pointerdown",keys);
  if(kind==="marquee")f.event("pointermove",{clientX:650,clientY:550});
  f.host.pickCameraKey.mockReturnValue("camera after navigation");
  f.event("pointerup",kind==="marquee"?{clientX:650,clientY:550}:keys);
  expect(line.picked).not.toHaveBeenCalled();
  expect(onSelectSubObject).not.toHaveBeenCalled();
  expect(f.onExactMarquee).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectCurves).not.toHaveBeenCalled();
});

it.each(["idle OrbitControls","actual pan","wheel zoom","pane resize"])("verifies a Shift window against its press frame: %s",kind=>{
  const f=fixture(),line=exactLine(f),keyCamera=new THREE.PerspectiveCamera(45,1,.1,5000);
  keyCamera.position.set(61.52251044995722,-61.522510449955824,48.14395647897243);
  keyCamera.up.set(0,0,1);
  const control=new OrbitControls(keyCamera),pane={left:0,top:0,width:1000,height:1000};
  f.host.pickCameraKey.mockImplementation(()=>pickViewKey(keyCamera,pane));
  const keys={shiftKey:true,clientX:450,clientY:450},up={...keys,clientX:800,clientY:550};
  f.event("pointerdown",keys);
  const initial=f.host.pickCameraKey();
  for(let i=0;i<8;i++){control.update();f.event("pointermove",up);}
  if(kind==="actual pan")keyCamera.position.y+=.000001;
  if(kind==="wheel zoom"){keyCamera.zoom*=1.0001;keyCamera.updateProjectionMatrix();}
  if(kind==="pane resize")pane.width+=.001;
  expect(f.host.pickCameraKey()).not.toBe(initial);
  f.event("pointerup",up);
  if(kind==="idle OrbitControls"){
    expect(f.onExactMarquee).toHaveBeenCalledTimes(1);
    const [hits,mode]=f.onExactMarquee.mock.calls[0]!;
    expect(mode).toBe("add");expect(hits.curves.map((r:{entityId:string})=>r.entityId)).toEqual(["authored"]);
    expect(f.display.ownsExactCurvePickV2(line.view,line.readLease,hits.curves[0])).toBe(true);
  }else{
    expect(f.onExactMarquee).not.toHaveBeenCalled();
    expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
    expect(f.callbacks.onSelectCurves).not.toHaveBeenCalled();
  }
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
  f.exactBinding.current={...binding,picked,curve:{readLease:line.readLease,picked:pick=>picks.curve(view,pick)}};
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

function nativeBlockScene(){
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
  return {f,line,view};
}

it.each(["locked","ambiguous"])("a %s occurrence never clears another selection or opens BlockEdit",reason=>{
  const {f,line,view}=nativeBlockScene(),item=view.documentGraph.instances[0],pin={...view,documentGraph:{...view.documentGraph,
    instances:reason==="locked"?[{...item,mode:"locked" as const}]:[item,{...item,id:"coincident"}]}};
  const blocked=vi.fn(),picked=vi.fn(()=>true);
  f.exactBinding.current={...bindKernelViewportV2(pin,line.readLease),picked:vi.fn(),blocked,blockEdit:{readLease:line.readLease,picked}};
  f.display.sync(undefined,pin);
  for(const keys of [{},{},{shiftKey:true},{ctrlKey:true}]){
    f.event("pointerdown",keys);f.event("pointerup",keys);
  }
  f.event("dblclick");
  expect(blocked).not.toHaveBeenCalled();
  expect(picked).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectMeshes).not.toHaveBeenCalled();
  expect(f.callbacks.onSelectCurves).not.toHaveBeenCalled();
});

it("opens native BlockEdit from two current physical occurrence hits, not stale camera clicks",()=>{
  const {f,line,view}=nativeBlockScene();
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
