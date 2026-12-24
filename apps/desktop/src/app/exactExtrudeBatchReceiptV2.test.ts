import {describe,expect,it} from "vitest";
import {exactExtrudeBatchExpectedV2,matchesExactExtrudeBatchChangeV2,matchesExactExtrudeBatchProjectionV2} from "./exactExtrudeBatchReceiptV2";
const layer="11111111-1111-4111-8111-111111111111",ids=["body-a","body-b"],uuids=["aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa","bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"];
function command(authored:boolean){return {type:"extrude_sources_batch",world_displacement:{x:2,y:0,z:0},layer:authored?layer:null,sources:ids.map((id,i)=>({source:i?{kind:"sheet",body:"sheet"}:{kind:"curve",id:"curve"},entity_id:id,object_id:authored?uuids[i]:null}))};}
const objects=ids.map((id,i)=>({id:uuids[i],entityId:id,layer,owner:{kind:"model"},mode:"normal"}));
describe("one native extrusion batch receipt",()=>{
  it("certifies precisely the two loose native outputs without fabricating a layer graph",()=>{
    const expected=exactExtrudeBatchExpectedV2(command(false))!;
    expect(matchesExactExtrudeBatchChangeV2(expected,{upserted:ids,removed:[],document_changed:false})).toBe(true);
    expect(matchesExactExtrudeBatchChangeV2(expected,{upserted:[ids[0]],removed:[]})).toBe(false);
    expect(matchesExactExtrudeBatchProjectionV2(expected,{caches:ids.map(bodyId=>({bodyId}))})).toBe(true);
    expect(matchesExactExtrudeBatchProjectionV2(expected,{caches:[{bodyId:ids[0]}]})).toBe(false);
  });
  it("requires all native graph output UUIDs on same active layer, no removed sources",()=>{
    const expected=exactExtrudeBatchExpectedV2(command(true))!;
    const change={upserted:[...ids].reverse(),removed:[],document_changed:true,document_upserted:uuids,document_removed:[]};
    const projection={caches:ids.map(bodyId=>({bodyId})),documentGraph:{status:"ready",objects}};
    expect(matchesExactExtrudeBatchChangeV2(expected,change)).toBe(true);
    expect(matchesExactExtrudeBatchChangeV2(expected,{...change,removed:["curve"]})).toBe(false);
    expect(matchesExactExtrudeBatchChangeV2(expected,{...change,document_upserted:[uuids[0]]})).toBe(false);
    expect(matchesExactExtrudeBatchProjectionV2(expected,projection)).toBe(true);
    expect(matchesExactExtrudeBatchProjectionV2(expected,{...projection,documentGraph:{status:"ready",objects:[objects[0],{...objects[1],layer:"wrong"}]}})).toBe(false);
    expect(matchesExactExtrudeBatchProjectionV2(expected,{...projection,documentGraph:undefined})).toBe(false);
  });
});
