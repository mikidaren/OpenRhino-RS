import {describe,expect,it} from "vitest";
import {hasKernelReadDeltaFieldsV2,kernelReadProjectionSupportsGraphPatchV2,projectKernelReadDeltaV2,projectKernelReadReplyV2} from "./kernelReadProjectionV2";
const documentId="incarnation";
const lease=(revision:number)=>({documentId,revision});
const frame=(revision:number,result:object)=>({protocolVersion:2,ok:true,...lease(revision),result:{op:"read",views:[],undoDepth:revision,redoDepth:0,...result}});
const mat=(x=0)=>[[1,0,0,x],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
const state={id:"layer",visible:false,locked:true};
const moved={id:"instance-0",native_transform:mat(6),metre_transform:mat(6)};
const patch=(instances:unknown[]= [moved],layers:unknown[]=[state])=>({baseRevision:1,removedEntityIds:[],documentGraphPatch:{version:1,instances,layers}});
function graph(count:number){
  return {
    status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],groups:[],materials:[],
    layers:[{id:"layer",name:"Layer",parent:null,material:null,color:[0,0,0,255],plot_color:[0,0,0,255],plot_weight_mm:0,visible:true,locked:false,expanded:false}],
    definitions:[{id:"prototype",name:"Prototype",members:["obj"],description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:""}],
    objects:[{id:"obj",name:"Object",owner:{kind:"definition",id:"prototype"},mode:"definition_member",layer:"layer",material:null,material_source:"layer",entityId:"point"}],
    definitionViews:[{objectId:"obj",definitionId:"prototype",view:{entityId:"point",display:{kind:"point",status:"ready",point:{x:0,y:0,z:0}}}}],
    instances:Array.from({length:count},(_,i)=>({id:"instance-"+i,name:"Instance "+i,owner:{kind:"model"},mode:"normal",layer:"layer",material:null,
      material_source:"layer",definition:"prototype",native_transform:mat(i),metre_transform:mat(i)})),
  };
}
const base=(count=120,capability:unknown=1)=>projectKernelReadReplyV2(frame(1,{supportsDelta:true,graphPatchVersion:capability,documentGraph:graph(count)}),lease(1))!;
describe("native graph patch V2",()=>{
  it("retains definition view and unchanged row identity",()=>{
    // 10k runs with P0-3 metadata capacity integrated; smaller count for standalone.
    const env=(globalThis as {process?:{env?:Record<string,string|undefined>}}).process?.env;
    const count=Number(env?.TOMO_GRAPH_PATCH_COUNT??120),before=base(count);
    const original=before.documentGraph!;
    expect(original.status).toBe("ready");if(original.status!=="ready")throw Error("graph unavailable");
    expect(kernelReadProjectionSupportsGraphPatchV2(before)).toBe(true);
    const updated=projectKernelReadDeltaV2(frame(2,patch()),lease(2),before)!;
    const after=updated.documentGraph!;
    expect(after.status).toBe("ready");if(after.status!=="ready")throw Error("patch unavailable");
    expect(after.instances[0].native_transform).toEqual(mat(6));
    expect(after.instances[0].owner).toBe(original.instances[0].owner);
    expect(after.instances[1]).toBe(original.instances[1]);
    expect(after.layers[0]).toMatchObject(state);
    expect(after.definitionViews).toBe(original.definitionViews);
    expect(after.objects).toBe(original.objects);
    expect(after.definitions).toBe(original.definitions);
    expect(original.layers[0].visible).toBe(true);
    expect(Object.isFrozen(after.instances)).toBe(true);
    expect(Object.isFrozen(after.instances[0].native_transform[0])).toBe(true);
    expect(updated.caches).toBe(before.caches);
    // A subsequent legacy full graph delta remains valid.
    expect(projectKernelReadDeltaV2(frame(3,{baseRevision:2,removedEntityIds:[],documentGraph:graph(count)}),lease(3),updated)?.documentGraph?.status).toBe("ready");
  });
  it("rejects wrong incarnation, stale base, unsupported/malformed or unknown rows",()=>{
    const before=base(),valid=frame(2,patch());
    expect(projectKernelReadDeltaV2(valid,{...lease(2),documentId:"other"},before)).toBeUndefined();
    expect(projectKernelReadDeltaV2(valid,lease(2),base(120,2))).toBeUndefined(); // missing negotiation tested below
    const legacy=projectKernelReadReplyV2(frame(1,{supportsDelta:true,documentGraph:graph(120)}),lease(1))!;
    expect(projectKernelReadDeltaV2(valid,lease(2),legacy)).toBeUndefined();
    expect(projectKernelReadDeltaV2(frame(2,{...patch(),baseRevision:0}),lease(2),before)).toBeUndefined();
    for(const p of [
      patch([{...moved,id:"missing"}]),patch([moved,moved]),patch([{...moved,definition:"wrong"}]),
      patch([{...moved,metre_transform:mat(7)}]),patch([{...moved,native_transform:[[0,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]]}]),
      patch([moved],[{...state,id:"missing"}]),patch([],[{...state,visible:1}]),patch([],[]),
      {...patch(),documentGraph:graph(120)},
      {...patch(),documentGraphPatch:{version:2,instances:[moved],layers:[]}},
    ])expect(projectKernelReadDeltaV2(frame(2,p),lease(2),before)).toBeUndefined();
    expect(hasKernelReadDeltaFieldsV2(frame(2,{documentGraphPatch:{}}))).toBe(true);
    expect(projectKernelReadReplyV2(frame(2,{documentGraphPatch:{}}),lease(2))).toBeUndefined();
  });
});

import {createExactAuthoringV2} from "./exactAuthoringV2";
import {kernelReadProjectionSupportsDeltaV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";

describe("negotiated graph read fallback",()=>{
  it("requests exactly one ordinary correlated read instead of replaying a committed edit",async()=>{
    let revision=1, published:KernelReadProjectionV2|undefined;
    const requests:Record<string,unknown>[]=[];
    const controller=createExactAuthoringV2({
      documentId,chordTolerance:0.001,
      client:{send:async input=>{
        const q=JSON.parse(input);requests.push(q);
        let response:unknown;
        if(q.op==="open"){revision=0;response={protocolVersion:2,documentId,revision,ok:true,result:{op:"open"}};}
        else if(q.op==="execute"){
          const previous=revision++;
          response={protocolVersion:2,documentId,revision,ok:true,result:{op:"execute",reply:{base_revision:previous,revision}}};
        }else if(q.baseGraphPatchVersion===1){
          // Malformed known-version graph patch; the write already committed.
          response=frame(revision,{...patch([{...moved,id:"missing"}]),baseRevision:revision-1});
        }else{
          const g=graph(120);
          if(revision===1)g.instances[0]={...g.instances[0],native_transform:mat(6),metre_transform:mat(6)};
          response=frame(revision,{supportsDelta:true,graphPatchVersion:1,documentGraph:g});
        }
        return {kind:"reply",output:JSON.stringify(response)};
      }},
      project:projectKernelReadReplyV2,
      deltaRead:{canUseBase:kernelReadProjectionSupportsDeltaV2,project:projectKernelReadDeltaV2},
      publish:projection=>{published=projection;return true;},
    });
    expect(await controller.open()).toMatchObject({kind:"published",revision:0});
    expect(await controller.execute(lease(0),{type:"transform_batch"})).toMatchObject({kind:"published",revision:1});
    expect(requests.map(q=>q.op)).toEqual(["open","read","execute","read","read"]);
    expect(requests[3]).toMatchObject({baseRevision:0,baseGraphPatchVersion:1,expectedRevision:1});
    expect(requests[4]).not.toHaveProperty("baseRevision");
    expect(requests[4]).not.toHaveProperty("baseGraphPatchVersion");
    expect(requests[4]).toMatchObject({expectedRevision:1,documentId});
    const after=published?.documentGraph;
    expect(after?.status==="ready"&&after.instances[0].metre_transform).toEqual(mat(6));
  });
});
