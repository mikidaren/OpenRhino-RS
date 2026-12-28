import * as THREE from "three";
import { expect, it, vi } from "vitest";
import {createExactInteractionSelectionV2} from "../app/exactInteractionSelectionV2";
import {resolveExactBatchSelectionV2} from "../app/exactBatchTargetsV2";
import { bindKernelViewportV2 } from "../app/kernelViewportV2";
import { projectKernelReadReplyV2, type KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import { KernelReadDisplay } from "./kernelReadDisplay";
import { pickKernelAt, publishMarqueeSelection, type KernelPickHost, type KernelPickPress } from "./viewportPickController";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
function fixture(curves=false, grouped=false,insert:boolean|"panel"=false,neighborZ?:number) {
  const lease={documentId:"test-owner",revision:7};
  const body={...lease,undoDepth:1,redoDepth:0,unavailable:[],caches:[{
    bodyId:"body",placement,topologyVertices:[{id:"corner",position:[0,0,0] as [number,number,number]}],positions:[[0,0,0],[1,0,0],[0,1,0]] as [number,number,number][],
    normals:[[0,0,1],[0,0,1],[0,0,1]] as [number,number,number][],
    indices:[0,1,2],edges:[[0,0,0],[1,0,0]] as [number,number,number][],
    triangleFaceIds:["face"],edgeSegmentIds:["edge"],insertFaceIds:insert===true?["face"]:[],panelFaceIds:insert==="panel"?["face"]:[],
  }]};
  if(neighborZ!==undefined)body.caches.push({...body.caches[0]!,bodyId:"neighbor",
    positions:[[0,0,neighborZ],[0,-1,neighborZ],[1,0,neighborZ]],
    edges:[[0,0,neighborZ],[1,0,neighborZ]],topologyVertices:[]});
  const initial=curves?projectKernelReadReplyV2({protocolVersion:2,ok:true,...lease,result:{
    op:"read",undoDepth:1,redoDepth:0,views:[{entityId:"line",display:{
      kind:"curve",status:"ready",representation:"line",placement,positions:[[0,0,0],[1,0,0]],
    }}],
  }},lease)!:body;
  const view:KernelReadProjectionV2=grouped?{...body,curveCaches:[{entityId:"line",placement,representation:"line",positions:[[0,0,0],[1,0,0]]}],
    documentGraph:{status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],
      layers:[{id:"l",name:"Default",parent:null,material:null,color:[180,180,180,0],plot_color:[0,0,0,0],
        plot_weight_mm:0,visible:true,locked:false,expanded:true}],
      materials:[],definitions:[],instances:[],definitionViews:[],
      groups:[{id:"g",name:"Mixed",members:["o1","o2"]}],
      objects:["body","line"].map((entityId,i)=>({id:"o"+(i+1),entityId,name:"",owner:{kind:"model"},
        layer:"l",mode:"normal",material:null,material_source:"layer"})),
    }}:initial;
  const display=new KernelReadDisplay(),camera=new THREE.OrthographicCamera(-1,1,1,-1,.1,20);
  camera.position.z=8;camera.updateProjectionMatrix();camera.updateMatrixWorld();display.sync(undefined,view);
  const readLease=()=>lease, picked=vi.fn(), blocked=vi.fn(), pickedCurve=vi.fn();
  const exact={...bindKernelViewportV2(view,readLease),picked,blocked,curve:{readLease,picked:pickedCurve}};
  const host:KernelPickHost={exact,display,pane:{camera,target:new THREE.Vector3()},canvas:new EventTarget(),interactive:false,
    hasPreview:false,subDPostSelect:false,lockedCurves:[],lockedBodies:[],ordinary:()=>[],paneHeight:()=>1000,
    paneAtClient:()=>"top",pickCameraKey:()=>"top-camera",allows:()=>true,
    modelRayAt:(x,y)=>{const ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2(x,y),camera);return ray;},
  };
  const down:KernelPickPress={pane:"top",interactionProfile:"rhino",sessionAtDown:null,ctrlKey:false,shiftKey:false,
    exactViewAtDown:view,pickReuse:{cameraKey:"top-camera"}};
  const pointer={target:host.canvas!,clientX:.25,clientY:.25,altKey:false,ctrlKey:false,metaKey:false,shiftKey:false};
  if(grouped)host.expandGroups=(hits,allowBody,allowCurve)=>display.expandExactGroupSelectionV2(exact,hits,allowBody,allowCurve);
  return {view,host,down,pointer,display,picked,blocked,pickedCurve,readLease};
}

it.each([true,false,"panel"] as const)("selects a kernel-designated insert or panel independently of its owner (%s)",insert=>{
  const h=fixture(false,false,insert);
  expect(pickKernelAt(h.host,h.pointer,{...h.down,interactionProfile:"sketchup"},"body")).toBe(true);
  expect(h.picked.mock.calls[0]!.slice(0,2)).toEqual([expect.objectContaining({kind:"face",id:"face"}),insert?"subObject":"body"]);
  h.display.dispose();
});

it("targets a visible SketchUp endpoint for connected native editing",()=>{
  const h=fixture();
  expect(pickKernelAt(h.host,{...h.pointer,clientX:.001,clientY:.001},{...h.down,interactionProfile:"sketchup"},"body")).toBe(true);
  expect(h.picked).toHaveBeenCalledWith(expect.objectContaining({kind:"vertex",bodyId:"body",id:"corner"}),"subObject");
  h.display.dispose();
});

it("selects a SketchUp divider as a kernel edge with a plain click",()=>{
  const h=fixture();
  expect(pickKernelAt(h.host,{...h.pointer,clientY:.001},{...h.down,interactionProfile:"sketchup"},"body")).toBe(true);
  expect(h.picked).toHaveBeenCalledWith(expect.objectContaining({kind:"edge",bodyId:"body",id:"edge"}),"subObject");
  h.display.dispose();
});

it("hands off the actual minted face and edge and consumes a blocked exact hit",()=>{
  const h=fixture();
  expect(pickKernelAt(h.host,h.pointer,h.down,"body")).toBe(true);
  const [face,intent,extend]=h.picked.mock.calls[0]!;
  expect([face.kind,face.bodyId,face.id,intent,extend]).toEqual(["face","body","face","body",false]);
  expect(h.host.exact!.faceEditSelection([face])?.targets).toEqual([{kind:"face",bodyId:"body",faceId:"face"}]);
  expect(pickKernelAt(h.host,{...h.pointer,clientY:.001},h.down,"subObject")).toBe(true);
  expect(h.picked.mock.calls[1]?.[0]).toMatchObject({kind:"edge",bodyId:"body",id:"edge"});
  expect(pickKernelAt(h.host,h.pointer,{...h.down,exactViewAtDown:{...h.view}},"body")).toBe(true);
  expect(pickKernelAt({...h.host,lockedBodies:["body"]},h.pointer,h.down,"body")).toBe(true);
  expect(h.picked).toHaveBeenCalledTimes(2);
  expect(h.blocked).toHaveBeenCalledTimes(2);
  h.display.dispose();
});

it("yields only to the actual ordinary foreground, not an equal-depth mesh",()=>{
  const h=fixture(), geometry=new THREE.PlaneGeometry(1,1), material=new THREE.MeshBasicMaterial();
  const mesh=new THREE.Mesh(geometry,material);
  h.host.ordinary=()=>[mesh];
  mesh.position.z=1; mesh.updateMatrixWorld();
  expect(pickKernelAt(h.host,h.pointer,h.down,"body")).toBe(false);
  mesh.position.z=0; mesh.updateMatrixWorld();
  expect(pickKernelAt(h.host,h.pointer,h.down,"body")).toBe(true);
  expect(h.picked).not.toHaveBeenCalled();
  h.display.dispose();geometry.dispose();material.dispose();
});

it("publishes an exact curve receipt only once under the same pane and live owner",()=>{
  const h=fixture(true), pointer={...h.pointer,clientY:0};
  expect(pickKernelAt(h.host,pointer,h.down,"body")).toBe(true);
  expect(h.pickedCurve).toHaveBeenCalledTimes(1);
  const receipt=h.pickedCurve.mock.calls[0]?.[0];
  expect(h.display.ownsExactCurvePickV2(h.view,h.readLease,receipt)).toBe(true);
  expect(h.display.ownsExactCurvePickV2(h.view,h.readLease,{...receipt})).toBe(false);
  expect(pickKernelAt({...h.host,paneAtClient:()=>"front"},pointer,h.down,"body")).toBe(false);
  expect(pickKernelAt(h.host,pointer,{...h.down,exactViewAtDown:{...h.view}},"body")).toBe(true);
  expect(h.pickedCurve).toHaveBeenCalledTimes(1);
  expect(h.picked).not.toHaveBeenCalled();
  const picks=createExactInteractionSelectionV2(),ids=()=>resolveExactBatchSelectionV2(picks.get(),h.host.exact)?.targets.map(row=>row.id);
  picks.curve(h.view,{...receipt});
  expect(ids()).toBeUndefined();
  picks.curve(h.view,receipt);
  expect(ids()).toEqual(["line"]);
  h.display.clip([new THREE.Plane(new THREE.Vector3(0,0,1),0)]);
  expect(ids()).toBeUndefined();
  h.display.clip([]);
  expect(ids()).toBeUndefined();
  h.display.dispose();
});

it("halts stale component marquee without ever delivering whole-object events",()=>{
  const records={}, down={pane:"front" as const,interactionProfile:"rhino" as const,shiftKey:false,selectionCtrlKey:false,
    ctrlShift:true,marquee:true,startedOnEmpty:true,relX:2,relY:3,edgeRecords:records};
  const host={rect:()=>({left:10,top:20}),currentEdgeRecords:{},componentEligible:true,
    pickComponentEdges:vi.fn(()=>({physical:["edge"],subd:["subd"]})),
    computeMarqueeSelection:vi.fn(()=>["mesh"]),computeMarqueeCurveSelection:vi.fn(()=>["curve"]),
    onEdges:vi.fn(),onMeshes:vi.fn(),onCurves:vi.fn()};
  const pointer={clientX:32,clientY:43};
  publishMarqueeSelection(down,pointer,host);
  expect(host.pickComponentEdges).not.toHaveBeenCalled();
  expect(host.computeMarqueeSelection).not.toHaveBeenCalled();
  publishMarqueeSelection(down,pointer,{...host,currentEdgeRecords:records});
  expect(host.pickComponentEdges).toHaveBeenCalledWith({startX:2,startY:3,curX:22,curY:23},"front");
  expect(host.onEdges).toHaveBeenCalledWith(["edge"],["subd"]);
  expect(host.onMeshes).not.toHaveBeenCalled();
  publishMarqueeSelection({...down,ctrlShift:false},pointer,host);
  expect(host.onMeshes).toHaveBeenCalledWith(["mesh"],"replace");
  expect(host.onCurves).toHaveBeenCalledWith(["curve"],"replace");
});

it("publishes exact marquee hits through the exact channel",()=>{
  const down={pane:"front" as const,interactionProfile:"rhino" as const,shiftKey:true,selectionCtrlKey:false,ctrlShift:false,marquee:true,startedOnEmpty:true,relX:2,relY:3};
  const host={rect:()=>({left:10,top:20}),currentEdgeRecords:{},componentEligible:true,pickComponentEdges:vi.fn(()=>({physical:[],subd:[]})),computeMarqueeSelection:vi.fn(()=>["mesh"]),computeMarqueeCurveSelection:vi.fn(()=>["curve"]),computeExactMarqueeSelection:vi.fn(()=>({bodies:["body"],curves:["exact-curve"]})),onEdges:vi.fn(),onMeshes:vi.fn(),onCurves:vi.fn(),onExactMarquee:vi.fn()};
  publishMarqueeSelection(down,{clientX:32,clientY:43},host);
  expect(host.computeExactMarqueeSelection).toHaveBeenCalledWith({startX:2,startY:3,curX:22,curY:23},"front");
  expect(host.onExactMarquee).toHaveBeenCalledWith({bodies:["body"],curves:["exact-curve"]},"add");
  expect(host.onMeshes).toHaveBeenCalledWith(["mesh"],"add");
  expect(host.onCurves).toHaveBeenCalledWith(["curve"],"add");
});

it("publishes exact authored components separately from body marquee; a miss can select legacy component edges",()=>{
  const records={};
  const down={pane:"front" as const,interactionProfile:"rhino" as const,shiftKey:false,selectionCtrlKey:false,ctrlShift:true,marquee:true,startedOnEmpty:true,relX:2,relY:3,edgeRecords:records};
  const host={rect:()=>({left:10,top:20}),currentEdgeRecords:records,componentEligible:true,pickComponentEdges:vi.fn(()=>({physical:["edge"],subd:[]})),computeMarqueeSelection:vi.fn(()=>[]),computeMarqueeCurveSelection:vi.fn(()=>[]),computeExactMarqueeSelection:vi.fn(()=>({bodies:["body"],curves:[]})),onEdges:vi.fn(),onExactMarquee:vi.fn()};
  const exactComponents=vi.fn(()=>true);
  publishMarqueeSelection(down,{clientX:32,clientY:43},{...host,exactComponents});
  expect(exactComponents).toHaveBeenCalledWith({startX:2,startY:3,curX:22,curY:23},"front");
  expect(host.onEdges).not.toHaveBeenCalled();
  exactComponents.mockReturnValue(false);
  publishMarqueeSelection(down,{clientX:32,clientY:43},{...host,exactComponents});
  expect(host.onEdges).toHaveBeenCalled();
  expect(host.computeExactMarqueeSelection).not.toHaveBeenCalled();
  expect(host.onExactMarquee).not.toHaveBeenCalled();
});

it("uses real exact hits for Array postselection and honours Shift add and Ctrl remove",()=>{
  const fixtureData=fixture();
  const {host,down,pointer,display,view}=fixtureData;
  const queued={commandName:"ArrayLinear"};
  const selected=createExactInteractionSelectionV2();
  host.interactive=queued;
  host.batchSelection={current:()=>true,publish:(hits,mode)=>selected.marquee(view,hits,mode)};
  expect(pickKernelAt(host,pointer,{...down,sessionAtDown:null},"body")).toBe(true);
  expect(pickKernelAt(host,pointer,{...down,sessionAtDown:queued,shiftKey:true},"body")).toBe(true);
  expect(selected.get().body?.pick.bodyId).toBe("body");
  expect(host.exact?.bodyEditSelection(selected.get().body!.pick)).toBeDefined();
  expect(pickKernelAt(host,pointer,{...down,sessionAtDown:queued,ctrlKey:true},"body")).toBe(true);
  expect(selected.get().body).toBeUndefined();
  display.dispose();
});

it("postselects a real standalone exact curve without starting a curve tool or requiring a body",()=>{
  const h=fixture(true),session={commandName:"Move"},publish=vi.fn(),pointer={...h.pointer,clientY:0};
  const host={...h.host,interactive:session,batchSelection:{current:()=>true,publish}};
  expect(pickKernelAt(host,pointer,{...h.down,sessionAtDown:session,shiftKey:true},"body")).toBe(true);
  expect(publish).toHaveBeenCalledWith({bodies:[],curves:[expect.objectContaining({entityId:"line"})]},"add");
  expect(h.host.exact!.ownsCurve(publish.mock.calls[0][0].curves[0])).toBe(true);
  expect(h.pickedCurve).not.toHaveBeenCalled();
  publish.mockClear();
  expect(pickKernelAt(host,pointer,{...h.down,sessionAtDown:{...session}},"body")).toBe(true);
  expect(publish).not.toHaveBeenCalled();
  h.display.dispose();
});

it("exact postselect marquee delivers mixed and blank replace hits without reading legacy selection",()=>{
  const down={pane:"top" as const,interactionProfile:"rhino" as const,shiftKey:false,selectionCtrlKey:false,
    ctrlShift:false,marquee:true,startedOnEmpty:true,relX:2,relY:3};
  const host={rect:()=>({left:0,top:0}),currentEdgeRecords:{},componentEligible:false,exactOnly:true,
    pickComponentEdges:()=>({physical:[],subd:[]}),computeMarqueeSelection:vi.fn(()=>["legacy mesh"]),
    computeMarqueeCurveSelection:vi.fn(()=>["legacy curve"]),onMeshes:vi.fn(),onCurves:vi.fn(),
    computeExactMarqueeSelection:vi.fn(()=>({bodies:["body"],curves:["curve"]})),onExactMarquee:vi.fn()};
  publishMarqueeSelection(down,{clientX:9,clientY:15},host);
  expect(host.onExactMarquee).toHaveBeenCalledWith({bodies:["body"],curves:["curve"]},"replace");
  host.computeExactMarqueeSelection.mockReturnValue({bodies:[],curves:[]});
  publishMarqueeSelection(down,{clientX:9,clientY:15},host);
  expect(host.onExactMarquee).toHaveBeenLastCalledWith({bodies:[],curves:[]},"replace");
  expect(host.computeMarqueeSelection).not.toHaveBeenCalled();
  expect(host.computeMarqueeCurveSelection).not.toHaveBeenCalled();
  expect(host.onMeshes).not.toHaveBeenCalled();
  expect(host.onCurves).not.toHaveBeenCalled();
});

it("stale modifier sampling never claims an ordinary object in front of exact geometry",()=>{
  const h=fixture(),geometry=new THREE.PlaneGeometry(2,2),material=new THREE.MeshBasicMaterial();
  const ordinary=new THREE.Mesh(geometry,material),publish=vi.fn();
  ordinary.position.z=1;ordinary.updateMatrixWorld();
  const host={...h.host,wholeSelection:publish,ordinary:()=>[ordinary],pickCameraKey:()=>"later"};
  expect(pickKernelAt(host,h.pointer,{...h.down,shiftKey:true},"body")).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(h.picked).not.toHaveBeenCalled();
  h.display.dispose();geometry.dispose();material.dispose();
});

it("routes a real body ray to verified mixed group picks and preserves local subobject proof",()=>{
  const f=fixture(false,true), binding=f.host.exact!;
  expect(pickKernelAt(f.host,f.pointer,f.down,"body")).toBe(true);
  const hits=f.picked.mock.calls[0]?.[3];
  expect(hits?.bodies.map((pick:{bodyId:string})=>pick.bodyId)).toEqual(["body"]);
  expect(hits?.curves.map((pick:{entityId:string})=>pick.entityId)).toEqual(["line"]);
  expect(binding.ownsCurve(hits.curves[0])).toBe(true);
  expect(binding.ownsCurve({...hits.curves[0]})).toBe(false);
  expect(binding.bodyEditSelection(hits.bodies[0])).toBeDefined();
  const publish=vi.fn();
  expect(pickKernelAt({...f.host,wholeSelection:publish},f.pointer,{...f.down,ctrlKey:true},"body")).toBe(true);
  expect(publish).toHaveBeenCalledWith({bodies:[expect.objectContaining({bodyId:"body"})],
    curves:[expect.objectContaining({entityId:"line"})]},"remove");
  expect(pickKernelAt(f.host,f.pointer,f.down,"subObject")).toBe(true);
  expect(f.picked.mock.calls[1]?.[1]).toBe("subObject");
  expect(f.picked.mock.calls[1]?.[3]).toBeUndefined();
  f.display.dispose();
});

it("does not publish a partial group when an expanded member is blocked",()=>{
  const f=fixture(false,true);
  expect(pickKernelAt({...f.host,lockedCurves:["line"]},f.pointer,f.down,"body")).toBe(true);
  expect(f.picked).not.toHaveBeenCalled();
  expect(f.blocked).toHaveBeenCalledOnce();
  f.display.dispose();
});

it("selects a curve lying directly on a coplanar exact body on idle and Shift clicks, leaving away clicks to the body",()=>{
  const lease={documentId:"coplanar",revision:9};
  const body={bodyId:"plane",placement,
    positions:[[-1,-1,0],[1,-1,0],[1,1,0],[-1,1,0]] as [number,number,number][],
    normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]] as [number,number,number][],
    indices:[0,1,2,0,2,3],edges:[[-1,-1,0],[1,-1,0]] as [number,number,number][],
    triangleFaceIds:["face","face"],edgeSegmentIds:["edge"]};
  const view:KernelReadProjectionV2={...lease,undoDepth:1,redoDepth:0,unavailable:[],caches:[body],
    curveCaches:[{entityId:"line-on-plane",placement:{...placement,origin:{x:-1,y:0,z:0}},representation:"line",positions:[[0,0,0],[2,0,0]]}]};
  const display=new KernelReadDisplay(),camera=new THREE.OrthographicCamera(-2,2,2,-2,.1,20);
  camera.position.z=8;camera.updateProjectionMatrix();camera.updateMatrixWorld();display.sync(undefined,view);
  const readLease=()=>lease,picked=vi.fn(),blocked=vi.fn(),pickedCurve=vi.fn(),wholeSelection=vi.fn();
  const exact={...bindKernelViewportV2(view,readLease),picked,blocked,curve:{readLease,picked:pickedCurve}};
  const host:KernelPickHost={exact,display,pane:{camera,target:new THREE.Vector3()},canvas:new EventTarget(),interactive:false,
    wholeSelection,hasPreview:false,subDPostSelect:false,lockedCurves:[],lockedBodies:[],ordinary:()=>[],paneHeight:()=>1000,
    paneAtClient:()=>"top",pickCameraKey:()=>"top-camera",allows:()=>true,
    modelRayAt:(x,y)=>{const ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2(x,y),camera);return ray;}};
  const down:KernelPickPress={pane:"top",interactionProfile:"rhino",sessionAtDown:null,ctrlKey:false,shiftKey:false,
    exactViewAtDown:view,pickReuse:{cameraKey:"top-camera"}};
  const onLine={target:host.canvas!,clientX:0,clientY:0,altKey:false,ctrlKey:false,metaKey:false,shiftKey:false};
  expect(pickKernelAt(host,onLine,down,"body")).toBe(true);
  expect(pickedCurve).toHaveBeenCalledTimes(1);
  expect(pickedCurve.mock.calls[0]?.[0]).toMatchObject({entityId:"line-on-plane"});
  expect(picked).not.toHaveBeenCalled();

  expect(pickKernelAt(host,{...onLine,shiftKey:true},{...down,shiftKey:true},"body")).toBe(true);
  expect(wholeSelection).toHaveBeenCalledWith({bodies:[],curves:[expect.objectContaining({entityId:"line-on-plane"})]},"add");

  expect(pickKernelAt(host,{...onLine,clientY:.5},down,"body")).toBe(true);
  expect(picked).toHaveBeenCalledTimes(1);
  expect(picked.mock.calls[0]?.[0]).toMatchObject({bodyId:"plane"});
  display.dispose();
});

it.each(["body","subObject"] as const)("does not mint a %s receipt or clear selection from a press on a previous camera/pane",intent=>{
  const h=fixture(); const resolve=vi.spyOn(h.host.exact!,"resolve");
  for(const host of [{...h.host,pickCameraKey:()=>"after orbit"},{...h.host,paneAtClient:()=>"front" as const}]){
    const chord=intent==="subObject";
    expect(pickKernelAt(host,{...h.pointer,ctrlKey:chord,shiftKey:chord},
      {...h.down,ctrlKey:chord,shiftKey:chord},intent)).toBe(true);
  }
  expect(resolve).not.toHaveBeenCalled();
  expect(h.picked).not.toHaveBeenCalled();expect(h.blocked).not.toHaveBeenCalled();
  h.display.dispose();
});

it.each([0,.1])("distinguishes a meeting sheet from an occluder at depth %s",z=>{
  const h=fixture(false,false,false,z);
  const down={...h.down,interactionProfile:"sketchup" as const};
  for(const [x,kind] of [[.25,"edge"],[.001,"vertex"]] as const){
    pickKernelAt(h.host,{...h.pointer,clientX:x,clientY:.001},down,"body");
    expect(h.picked.mock.lastCall?.[0]).toMatchObject({kind:z?"face":kind,bodyId:"body"});
  }
});

it("supports SketchUp exact batch post-selection and modifier modes on bodies and curves",()=>{
  const h=fixture(false,true),session={commandName:"Move"},publish=vi.fn();
  const host={...h.host,interactive:session,batchSelection:{current:()=>true,publish}};
  const baseDown={...h.down,interactionProfile:"sketchup" as const,sessionAtDown:session};
  expect(pickKernelAt(host,h.pointer,baseDown,"body")).toBe(true);
  expect(publish).toHaveBeenLastCalledWith({bodies:[expect.objectContaining({bodyId:"body"})],curves:[expect.objectContaining({entityId:"line"})]},"replace");
  expect(pickKernelAt(host,{...h.pointer,shiftKey:true},{...baseDown,shiftKey:true},"body")).toBe(true);
  expect(publish).toHaveBeenLastCalledWith({bodies:[expect.objectContaining({bodyId:"body"})],curves:[expect.objectContaining({entityId:"line"})]},"toggle");
  expect(pickKernelAt(host,{...h.pointer,ctrlKey:true},{...baseDown,ctrlKey:true,selectionCtrlKey:true},"body")).toBe(true);
  expect(publish).toHaveBeenLastCalledWith({bodies:[expect.objectContaining({bodyId:"body"})],curves:[expect.objectContaining({entityId:"line"})]},"add");
  expect(pickKernelAt(host,{...h.pointer,ctrlKey:true,shiftKey:true},{...baseDown,ctrlKey:true,selectionCtrlKey:true,shiftKey:true},"body")).toBe(true);
  expect(publish).toHaveBeenLastCalledWith({bodies:[expect.objectContaining({bodyId:"body"})],curves:[expect.objectContaining({entityId:"line"})]},"remove");
  h.display.dispose();
});

it("supports SketchUp idle modifier multi-selection (including macOS Option) and group expansion",()=>{
  const h=fixture(false,true),publish=vi.fn();
  const host={...h.host,wholeSelection:publish};
  const su={...h.down,interactionProfile:"sketchup" as const};
  expect(pickKernelAt(host,{...h.pointer,shiftKey:true},{...su,shiftKey:true},"body")).toBe(true);
  expect(publish).toHaveBeenLastCalledWith({bodies:[expect.objectContaining({bodyId:"body"})],curves:[expect.objectContaining({entityId:"line"})]},"toggle");
  expect(pickKernelAt(host,{...h.pointer,ctrlKey:true},{...su,ctrlKey:true,selectionCtrlKey:true},"body")).toBe(true);
  expect(publish).toHaveBeenLastCalledWith({bodies:[expect.objectContaining({bodyId:"body"})],curves:[expect.objectContaining({entityId:"line"})]},"add");
  expect(pickKernelAt(host,{...h.pointer,altKey:true},{...su,selectionCtrlKey:true},"body")).toBe(true);
  expect(publish).toHaveBeenLastCalledWith({bodies:[expect.objectContaining({bodyId:"body"})],curves:[expect.objectContaining({entityId:"line"})]},"add");
  expect(pickKernelAt(host,{...h.pointer,ctrlKey:true,shiftKey:true},{...su,ctrlKey:true,selectionCtrlKey:true,shiftKey:true},"body")).toBe(true);
  expect(publish).toHaveBeenLastCalledWith({bodies:[expect.objectContaining({bodyId:"body"})],curves:[expect.objectContaining({entityId:"line"})]},"remove");
  h.display.dispose();
});
