import {describe,it,expect} from "vitest";
import {projectBlueprintCompactBodyDisplayV2,projectKernelBodyDisplayV2} from "../../app/kernelReadProjectionV2";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
import type {BlueprintGraph} from "../../types/blueprint";

const PROFILE="blueprint_preview_mesh_v1";
const graph:BlueprintGraph={version:"1",name:"profile",description:"",wires:[],nodes:[
  {id:"box",kind:"solid.box",position:[0,0],params:{}},
]};
const full=()=>({
  kind:"body",status:"ready",placement:{origin:{x:2,y:3,z:4},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"],
  topologyVertices:[{id:"v1",position:[0,0,0]},{id:"v2",position:[1,0,0]}],
  topologyEdgeSnaps:[{id:"edge",start:"v1",end:"v2",midpoint:[0.5,0,0]}],
});
const compact=()=>{const {topologyVertices:_,topologyEdgeSnaps:__,...base}=full();return {...base,kind:PROFILE}};
const retained=(value:ReturnType<typeof projectKernelBodyDisplayV2>)=>value&&{
  bodyId:value.bodyId,placement:value.placement,positions:value.positions,normals:value.normals,indices:value.indices,edges:value.edges,
};
const catalog=async()=>JSON.stringify({"solid.box":["geometry"]});

describe("explicit compact Blueprint body display",()=>{
  it("uses identical numeric display and never becomes CAD pick authority",()=>{
    expect(projectBlueprintCompactBodyDisplayV2("preview",compact())).toEqual(retained(projectKernelBodyDisplayV2("preview",full())));
    expect(projectKernelBodyDisplayV2("preview",compact())).toBeUndefined();
    expect(projectBlueprintCompactBodyDisplayV2("preview",full())).toBeUndefined();
  });

  it.each([
    ["nonfinite position",(d:ReturnType<typeof compact>)=>{d.positions[0][0]=Infinity}],
    ["normals mismatch",(d:ReturnType<typeof compact>)=>{d.normals.pop()}],
    ["index overflow",(d:ReturnType<typeof compact>)=>{d.indices[0]=d.positions.length}],
    ["fractional index",(d:ReturnType<typeof compact>)=>{d.indices[0]=0.5}],
    ["malformed face ID",(d:ReturnType<typeof compact>)=>{d.triangleFaceIds[0]=""}],
    ["face count mismatch",(d:ReturnType<typeof compact>)=>{d.triangleFaceIds.pop()}],
    ["malformed edge ID",(d:ReturnType<typeof compact>)=>{d.edgeSegmentIds[0]=""}],
    ["edge count mismatch",(d:ReturnType<typeof compact>)=>{d.edgeSegmentIds.pop()}],
    ["wrong marker",(d:ReturnType<typeof compact>)=>{d.kind="unknown"}],
  ] as const)("rejects %s",(_name,modify)=>{
    const d=compact();modify(d);
    expect(projectBlueprintCompactBodyDisplayV2("preview",d)).toBeUndefined();
  });

  it("keeps full SubD validation, including required cage vertices",()=>{
    const subd={...full(),bodyClass:"subd",subdFlat:false,subdCage:{vertexCount:2,faceCount:1,edgeCount:1}};
    expect(projectBlueprintCompactBodyDisplayV2("preview",subd)).toEqual(projectKernelBodyDisplayV2("preview",subd));
    expect(projectBlueprintCompactBodyDisplayV2("preview",{...subd,topologyVertices:[]})).toBeUndefined();
    expect(projectBlueprintCompactBodyDisplayV2("preview",{...compact(),bodyClass:"subd"})).toBeUndefined();
  });

  it("opt-in evaluator sends the profile, preserves world meshes and does not accept a legacy regular row",async()=>{
    async function evaluate(wantsCompact:boolean,display:unknown){
      return createExactBlueprintEvaluatorV2({catalog,evaluate:async raw=>{
        const q=JSON.parse(raw);
        expect(q.displayProfile).toBe(wantsCompact?PROFILE:undefined);
        return JSON.stringify({ok:true,views:[{entityId:q.outputs[0].body,display}]});
      }},{compactBodyPreview:wantsCompact})(graph);
    }
    const {total_duration_ms:_,...legacy}=await evaluate(false,full());
    const {total_duration_ms:__,...profile}=await evaluate(true,compact());
    expect(profile).toEqual(legacy);
    expect(profile.meshes[0].positions).toEqual([[2,3,4],[3,3,4],[2,4,4]]);
    const mismatch=await evaluate(true,full());
    expect(mismatch.meshes).toEqual([]);
    expect(mismatch.diagnostics.length).toBeGreaterThan(0);
  });
});
