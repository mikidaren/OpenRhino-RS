import {expect,it} from "vitest";
import {Box3,Group,Vector3} from "three";
import {resolveCommandInput,routeRhinoZoom} from "../rhino/commands";
import {selectedExactZoomBounds} from "./selectedExactZoomBounds";
import {KernelReadDisplay,type KernelViewportV2Binding} from "./kernelReadDisplay";
import {createExactInteractionSelectionV2} from "../app/exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {createPaneCameras} from "./cameraController";
import {createViewportCameraRig} from "./useViewportCameraRig";
import {FOUR_PRESETS} from "./constants";

it("preserves all-view alias scope through catalog parsing, including custom alias overrides",()=>{
  for(const token of ["ZE","ZS","zz","ZoomExtents","ZoomSelected"])
    expect(resolveCommandInput(token)?.allZoomPanes).toBeUndefined();
  for(const token of ["_zeA","ZSA","myZoom"])
    expect(resolveCommandInput(token,{myZoom:"ZSA"},{authority:"exactV2"})?.allZoomPanes).toBe(true);
  expect(resolveCommandInput("MyZoom",{MyZoom:"MyAll",MyAll:"ZSA"})?.allZoomPanes).toBe(true);
  expect(resolveCommandInput("ZEA",{zea:"not-a-command"})?.allZoomPanes).toBe(true);
  expect(resolveCommandInput("ZEA",{zea:"ZS"})?.allZoomPanes).toBeUndefined();
  expect(resolveCommandInput("ZEA",{zea:"Move"})?.spec.name).toBe("Move");
});

it("routes Rhino zoom without entering authoring and ignores expired calls",()=>{
  const actions:string[]=[];
  const camera=(action:string)=>{actions.push(action);return true};
  for(const [token,action] of [["ZE","zoomExtents"],["ZEA","zoomAllExtents"],["ZS","zoomSelected"],["ZSA","zoomAllSelected"]]){
    const parsed=resolveCommandInput(token)!;
    expect(routeRhinoZoom(parsed,"sketchup",camera,()=>{})).toBe(false);
    expect(routeRhinoZoom(parsed,"rhino",camera,()=>{},()=>false)).toBe(true);
    expect(actions).toEqual([]);
    expect(routeRhinoZoom(parsed,"rhino",camera,()=>{})).toBe(true);
    expect(actions.splice(0)).toEqual([action]);
  }
});

it("frames selected bounds in active/all live panes without fitting the model on empty selection",()=>{
  const canvas=Object.assign(new EventTarget(),{style:{},clientWidth:1024,clientHeight:768,getRootNode:()=>new EventTarget()});
  const panes=createPaneCameras(canvas as unknown as HTMLElement,4/3);
  const r=<T,>(current:T)=>({current});
  const rig=createViewportCameraRig({
    canvasWrapRef:r(canvas),panesRef:r(panes),modelRef:r(new Group()),recordsRef:r([]),curveRecordsRef:r([]),
    cadRenderOwnerRef:r({bounds:()=>new Box3(new Vector3(300,400,500),new Vector3(310,420,530))}),
    kernelDisplayRef:r(null)
  } as unknown as Parameters<typeof createViewportCameraRig>[0],{
    exactBinding:r(undefined),selectedRef:r([]),selectedCurveRef:r([]),layoutRef:r("4view"),
    activePaneRef:r("right"),cameraPresetRef:r("perspective")
  } as unknown as Parameters<typeof createViewportCameraRig>[1]);
  const close=(actual:Vector3|undefined,expected:number[])=>expected.forEach((n,i)=>expect(actual?.getComponent(i)).toBeCloseTo(n,8));
  const poses=()=>FOUR_PRESETS.map(k=>{const p=panes.get(k)!;return [p.camera.position.toArray(),p.controls.target.toArray(),p.viewHeight,p.camera.zoom]});
  const before=poses();
  rig.fitViewportExtents(false);const active=poses();
  for(const [i,k] of FOUR_PRESETS.entries())if(k==="right")expect(active[i]).not.toEqual(before[i]);else expect(active[i]).toEqual(before[i]);
  rig.fitViewportExtents(true);const all=poses();
  for(const k of FOUR_PRESETS)close(panes.get(k)?.controls.target,[305,410,515]);
  const exact=new Box3(new Vector3(10,20,3),new Vector3(14,30,3));
  rig.fitViewportExtents(false,{exact});const selected=poses();
  for(const [i,k] of FOUR_PRESETS.entries())if(k==="right")close(panes.get(k)?.controls.target,[12,25,3]);else expect(selected[i]).toEqual(all[i]);
  rig.fitViewportExtents(true,{exact});const selectedAll=poses();
  for(const k of FOUR_PRESETS)close(panes.get(k)?.controls.target,[12,25,3]);
  rig.fitViewportExtents(false,{});rig.fitViewportExtents(true,{});
  expect(poses()).toEqual(selectedAll);
  expect(rig.history.undo(panes.get("front")!)).toBe(true);
  close(panes.get("front")!.controls.target,[305,410,515]);
});


it("frames a marquee of 257 actual exact curve residents without acquiring any write authority",()=>{
  const placement={origin:{x:0,y:3,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const lease={documentId:"project",revision:7};
  const curveCaches=Array.from({length:258},(_,i)=>({entityId:String(i),placement,representation:"line" as const,
    positions:[[i,0,0],[i,1,0]] as const}));
  const view:KernelReadProjectionV2={...lease,caches:[],curveCaches,undoDepth:0,redoDepth:0,unavailable:[]};
  const picks=createExactInteractionSelectionV2(),display=new KernelReadDisplay();
  try {
    display.sync(undefined,view);
    picks.marquee(view,{bodies:[],curves:curveCaches.slice(0,257).map(c=>({...lease,kind:"curve",entityId:c.entityId}))},"replace");
    const state={kernelViewportV2:{view} as KernelViewportV2Binding,exactMarqueeSelectionV2:picks.get().group};
    const box=selectedExactZoomBounds(view,display,state)!;
    expect(box.min.toArray()).toEqual([0,3,0]);expect(box.max.toArray()).toEqual([256,4,0]);
    expect(selectedExactZoomBounds(view,display,{...state,hiddenCurveIds:["256"]})?.max.x).toBe(255);
    expect(selectedExactZoomBounds({...view},display,state)).toBeUndefined();
  } finally {display.dispose();}
});

it("fitSelectedPanes frames selected exact bounds when exactUiRef holds an exact selection",()=>{
  const canvas=Object.assign(new EventTarget(),{style:{},clientWidth:1024,clientHeight:768,getRootNode:()=>new EventTarget()});
  const panes=createPaneCameras(canvas as unknown as HTMLElement,4/3);
  const r=<T,>(current:T)=>({current});
  const placement={origin:{x:10,y:20,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const lease={documentId:"doc-zs",revision:1};
  const curveCaches=[{entityId:"c1",placement,representation:"line" as const,positions:[[0,0,0],[4,6,0]] as const}];
  const view:KernelReadProjectionV2={...lease,caches:[],curveCaches,undoDepth:0,redoDepth:0,unavailable:[]};
  const picks=createExactInteractionSelectionV2(),display=new KernelReadDisplay();
  try {
    display.sync(undefined,view);
    picks.curve(view,{...lease,kind:"curve",entityId:"c1"});
    const exactUi={kernelViewportV2:{view,curve:{selected:picks.get().curve}} as KernelViewportV2Binding};
    const rig=createViewportCameraRig({
      canvasWrapRef:r(canvas),panesRef:r(panes),modelRef:r(new Group()),recordsRef:r([]),curveRecordsRef:r([]),
      cadRenderOwnerRef:r(undefined),kernelDisplayRef:r(display)
    } as unknown as Parameters<typeof createViewportCameraRig>[0],{
      exactBinding:r({view} as KernelViewportV2Binding),selectedRef:r([]),selectedCurveRef:r([]),layoutRef:r("4view"),
      activePaneRef:r("top"),cameraPresetRef:r("top"),exactUiRef:r(exactUi)
    } as unknown as Parameters<typeof createViewportCameraRig>[1]);
    rig.fitSelectedPanes();
    const target=panes.get("top")!.controls.target;
    expect(target.x).toBeCloseTo(12,6);
    expect(target.y).toBeCloseTo(23,6);
    expect(target.z).toBeCloseTo(0,6);
  } finally {display.dispose();}
});
