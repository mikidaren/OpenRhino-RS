import * as THREE from "three";
import {describe,it,expect,vi} from "vitest";
import {KernelReadDisplay,type ExactRootSelectionFilterV2,type ExactRootSelectionPurposeV2} from "../viewport/kernelReadDisplay";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {dispatchExactSelectionCommandV2} from "./exactSelectionCommandsV2";
const lease={documentId:"native-classify",revision:1};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const body=(entityId:string,kind:string,faceCount:number)=>({entityId,nativeSelection:{kind,faceCount},
  display:{kind:"body",status:"ready",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
    indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]}});
const curve=(entityId:string,kind:string,representation:string,closed:boolean)=>({entityId,nativeSelection:{kind,closed},
  display:{kind:"curve",status:"ready",representation,placement,positions:representation==="line"?[[0,0,0],[1,0,0]]:
    closed?[[0,0,0],[1,0,0],[1,1,0],[0,0,0]]:[[0,0,0],[1,0,0],[1,1,0]]}});
const rows=[body("sheet","surface",1),body("solid","polysurface",6),
  curve("line","line","line",false),curve("poly","polyline","nurbs_polyline",false),curve("closed-poly","polyline","nurbs_polyline",true),
  curve("smooth","nurbs","nurbs_polyline",false),curve("arc","arc","conic_polyline",false),
  curve("circle","circle","conic_polyline",true),curve("ellipse","ellipse","conic_polyline",true)];
const parse=(views:unknown[])=>projectKernelReadReplyV2({ok:true,protocolVersion:2,...lease,result:{op:"read",views,undoDepth:1,redoDepth:0}},lease);
function fixture(view:KernelReadProjectionV2){
  const display=new KernelReadDisplay(),scene=new THREE.Scene(),picks=createExactInteractionSelectionV2(),log=vi.fn();
  scene.add(display.group);display.sync(undefined,view);
  const binding={...bindKernelViewportV2(view,()=>lease),picked:vi.fn(),curve:{readLease:()=>lease,picked:vi.fn()}};
  const allow=()=>true;
  const ports={readCandidates:(filter:ExactRootSelectionFilterV2,ids?:ReadonlySet<string>,purpose?:ExactRootSelectionPurposeV2)=>({binding,result:display.selectLooseRootsV2(binding,filter,allow,allow,allow,ids,purpose)}),
    currentView:()=>view,currentLease:()=>lease,picks,log};
  return {display,picks,log,command:(name:string)=>dispatchExactSelectionCommandV2(name,ports),
    ids:()=>resolveExactBatchSelectionV2(picks.get(),binding)?.targets.map(t=>t.id).sort()??[]};
}
describe("native root classification rather than display sampling",()=>{
  it("selects native surfaces/polysurfaces and true curve types, never sampled conics as polylines",()=>{
    const h=fixture(parse(rows)!);try{
      for(const [cmd,ids] of [
        ["SelSrf",["sheet"]],["SelPolysrf",["solid"]],["SelLine",["line"]],
        ["SelPolyline",["closed-poly","poly"]],["SelOpenCrv",["arc","line","poly","smooth"]],
        ["SelClosedCrv",["circle","closed-poly","ellipse"]],["SelCrv",["arc","circle","closed-poly","ellipse","line","poly","smooth"]]
      ] as const){expect(h.command(cmd)).toBe(true);expect(h.ids()).toEqual(ids);}
    }finally{h.display.dispose();}
  });
  it("leaves mixed surface/polysurface groups unchanged instead of selecting unrelated native classes",()=>{
    const base=parse(rows)!;
    const style={name:"Object",owner:{kind:"model" as const},mode:"normal" as const,layer:"layer",material:null,material_source:"layer" as const};
    const h=fixture({...base,documentGraph:{status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],definitions:[],definitionViews:[],instances:[],
      layers:[{id:"layer",name:"Layer",parent:null,visible:true,locked:false,material:null,color:[37,67,97,0],plot_color:[0,0,0,0],plot_weight_mm:0,expanded:true}],
      objects:[{...style,id:"a",entityId:"sheet"},{...style,id:"b",entityId:"solid"}],groups:[{id:"mixed",name:"Mixed",members:["a","b"]}]}});
    try{h.command("SelSrf");expect(h.ids()).toEqual([]);expect(h.log.mock.lastCall?.[1]).toContain("not wholly selectable");
      h.command("SelPolysrf");expect(h.ids()).toEqual([]);}finally{h.display.dispose();}
  });
  it("older native display lacking exact metadata cannot be guessed from tessellation",()=>{
    const h=fixture(parse(rows.map(({nativeSelection:_,...row})=>row))!);try{
      h.command("SelCrv");const previous=h.picks.get();
      for(const name of ["SelPolyline","SelClosedCrv","SelOpenCrv","SelSrf","SelPolysrf"]){
        h.command(name);expect(h.picks.get()).toBe(previous);expect(h.log.mock.lastCall?.[1]).toContain("Native object classification is unavailable");
      }
      h.command("SelLine");expect(h.ids()).toEqual(["line"]);
    }finally{h.display.dispose();}
  });
  it("rejects contradictory native classifications instead of reinterpreting them",()=>{
    expect(parse([body("bad","surface",6)])).toBeUndefined();
    expect(parse([curve("bad","polyline","conic_polyline",false)])).toBeUndefined();
    expect(parse([curve("bad","circle","conic_polyline",false)])).toBeUndefined();
  });
});
