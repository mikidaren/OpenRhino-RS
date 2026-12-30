import * as THREE from "three";
import {describe,expect,it,vi} from "vitest";
import {KernelReadDisplay,type ExactRootSelectionFilterV2} from "../viewport/kernelReadDisplay";
import {projectKernelReadReplyV2,type KernelReadProjectionV2,type KernelReadLeaseV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {createExactInteractionSelectionV2} from "../app/exactInteractionSelectionV2";
import {highlightEngineering} from "./highlightEngineering";
const lease={documentId:"engineering-view",revision:4};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const body={kind:"body",status:"ready",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["native-face"],edgeSegmentIds:["edge1"]};
const rows=[{entityId:"body",display:body},{entityId:"line",display:{kind:"curve",status:"ready",representation:"line",placement,positions:[[0,0,0],[1,0,0]]}}];
function scene(){
  const raw=projectKernelReadReplyV2({ok:true,protocolVersion:2,...lease,result:{op:"read",views:rows,undoDepth:2,redoDepth:0}},lease)!;
  const view:KernelReadProjectionV2={...raw,documentGraph:{status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],
    layers:[{id:"l",name:"Layer",parent:null,visible:true,locked:false,expanded:true,material:null,color:[180,180,180,255],plot_color:[0,0,0,255],plot_weight_mm:0}],
    groups:[],instances:[],definitions:[],definitionViews:[],
    objects:["body","line"].map(entityId=>({id:"object-"+entityId,entityId,name:entityId,owner:{kind:"model"},mode:"normal",layer:"l",material:null,material_source:"layer"}))}};
  let current:KernelReadLeaseV2|undefined=lease;
  const active=()=>current, picks=createExactInteractionSelectionV2(),onApplied=vi.fn(),blocked=new Set<string>();
  const binding={...bindKernelViewportV2(view,active),picked:vi.fn(),curve:{readLease:active,picked:vi.fn()}};
  const display=new KernelReadDisplay(),world=new THREE.Scene();world.add(display.group);display.sync(undefined,view);
  const allow=(id:string)=>!blocked.has(id);
  const candidates=(filter:ExactRootSelectionFilterV2,ids?:ReadonlySet<string>)=>({binding,result:display.selectLooseRootsV2(binding,filter,allow,allow,allow,ids)});
  return {display,picks,binding,blocked,onApplied,ports:{view:()=>view,lease:active,candidates,picks,onApplied},retire:()=>{current=undefined;}};
}
describe("engineering report real renderer selection",()=>{
  it("maps actual document object IDs onto renderer-minted native whole roots",()=>{
    const s=scene();expect(highlightEngineering(lease,["object-body","object-line"],s.ports)).toBe(true);
    const group=s.picks.get().group!;expect(group.bodies.map(p=>p.bodyId)).toEqual(["body"]);expect(group.curves.map(p=>p.entityId)).toEqual(["line"]);
    expect(s.binding.ownsBody(group.bodies[0]!)).toBe(true);expect(s.binding.ownsCurve(group.curves[0]!)).toBe(true);
    expect(s.onApplied).toHaveBeenCalledOnce();s.display.dispose();
  });
  it("leaves prior selection intact for hidden, absent, instance or stale targets",()=>{
    const s=scene();expect(highlightEngineering(lease,["object-line"],s.ports)).toBe(true);const prior=s.picks.get();
    s.blocked.add("body");expect(highlightEngineering(lease,["object-body","object-line"],s.ports)).toBe(false);
    expect(highlightEngineering(lease,["instance-does-not-have-loose-root"],s.ports)).toBe(false);
    expect(s.picks.get()).toBe(prior);s.retire();expect(highlightEngineering(lease,["object-line"],s.ports)).toBe(false);
    expect(s.picks.get()).toBe(prior);s.display.dispose();
  });
});
