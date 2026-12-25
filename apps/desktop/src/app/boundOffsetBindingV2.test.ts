import {describe,expect,it} from "vitest";
import {boundOffsetObjectIdsV2,boundOffsetSourceV2,decodeBoundOffsetV2,boundOffsetPublishedV2,boundOffsetBaseMatchesV2} from "./boundOffsetBindingV2";
const id=(v:number)=>"00000000-0000-0000-0000-"+v.toString(16).padStart(12,"0");
const layer={id:id(2),name:"Level 1",visible:true,locked:false,parent:id(1),material:id(11),color:[95,84,70,0]};
const parent={...layer,id:id(1),name:"Model",parent:null};
const source={id:id(21),name:"Rail",layer:id(2),mode:"normal",owner:{kind:"model"},material:id(12),material_source:"object",entityId:"rail"};
const other={...source,id:id(22),name:"Rail copy",entityId:"sentinel"};
const graph={status:"ready",layers:[parent,layer],materials:[{id:id(11),name:"Brick"},{id:id(12),name:"Copper"}],groups:[{id:id(31),members:[source.id,other.id]}],objects:[source,other],definitions:[],instances:[],unitSystem:4,metresPerUnit:1,sourceOmissions:[]};
const view={documentGraph:graph},outputs=[{kind:"curve",id:"two:1"},{kind:"curve",id:"two:2"}];
const w={session:"incarnation",owner:"offset",generation:2,base_revision:7};
const native=(r:typeof source)=>{const {entityId,...fields}=r;return {...fields,geometry:{kind:"session_entity",id:entityId}};};
const derived=outputs.map((r,i)=>({...source,id:id(41+i),entityId:r.id}));
const receipt=()=>({previewLease:{...w},source:native(source),outputs:derived.map(native)});
const change={upserted:outputs.map(r=>r.id),removed:[],document_changed:true,document_upserted:derived.map(r=>r.id)};
describe("bound Offset receipts",()=>{
  it("pins native source/layer/material/UUID and validates exact post-commit graph",()=>{
    const base=boundOffsetSourceV2(view,"rail")!;expect(base.layer).toBe("Level 1");expect(base.material).toBe("Copper");
    const objectIDs=boundOffsetObjectIdsV2(outputs,change)!;
    const b=decodeBoundOffsetV2(base,w,outputs,objectIDs,receipt())!;
    expect(b.objects).toEqual(derived.map(r=>r.id));expect(boundOffsetBaseMatchesV2(view,b)).toBe(true);
    expect(boundOffsetBaseMatchesV2({documentGraph:{...graph}},b)).toBe(false);
    const post={...graph,objects:[...graph.objects,...derived]};
    expect(boundOffsetPublishedV2({documentGraph:post},b)).toBe(true);
    expect(boundOffsetPublishedV2({documentGraph:{...post,groups:[]}},b)).toBe(false);
    expect(boundOffsetPublishedV2({documentGraph:{...post,objects:post.objects.map(r=>r===other?{...r,layer:id(1)}:r)}},b)).toBe(false);
    expect(boundOffsetPublishedV2({documentGraph:{...post,objects:post.objects.map(r=>r===derived[1]?{...r,material:id(11)}:r)}},b)).toBe(false);
  });
  it.each(["source","generation","missing","uuid","layer","material","entity"] as const)("rejects %s mismatch; no UI object minted",fault=>{
    const r=receipt();
    if(fault==="source")r.source.id=id(22);
    if(fault==="generation")r.previewLease.generation++;
    if(fault==="missing")r.outputs.pop();
    if(fault==="uuid")r.outputs[1].id=r.outputs[0].id;
    if(fault==="layer")r.outputs[0].layer=id(1);
    if(fault==="material")r.outputs[1].material=id(11);
    if(fault==="entity")r.outputs[1].geometry.id="two:1";
    expect(decodeBoundOffsetV2(boundOffsetSourceV2(view,"rail")!,w,outputs,change.document_upserted,r)).toBeUndefined();
  });
  it("rejects whole or partial/removed UUID sets and hidden/locked ancestry",()=>{
    for(const c of [{...change,document_upserted:[id(41)]},{...change,document_removed:[id(22)]},{...change,removed:["sentinel"]},{...change,upserted:["two:1","other"]}])
      expect(boundOffsetObjectIdsV2(outputs,c)).toBeUndefined();
    expect(boundOffsetSourceV2({documentGraph:{...graph,layers:[{...parent,locked:true},layer]}},"rail")).toBeUndefined();
    expect(boundOffsetSourceV2({documentGraph:{...graph,layers:[{...parent,visible:false},layer]}},"rail")).toBeUndefined();
  });
});
