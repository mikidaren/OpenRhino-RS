import {describe,expect,it} from "vitest";
import {createExactAuthoringV2} from "./exactAuthoringV2";
const documentId="public-doc",entityId="curve-native",objectId="00000000-0000-0000-0000-000000000014",layer="00000000-0000-0000-0000-00000000000b";
const command={type:"document_edit",edit:{kind:"create_on_layer",edit:{layer,object_id:objectId,geometry:{type:"line",id:entityId,start:{x:0,y:0,z:0},end:{x:2,y:0,z:0}}}}};
type Fault="wrongGeometry"|"wrongObject"|"wrongLayer"|"removed"|"sameRevision";
function fixture(fault?:Fault,wrongCache=false){
  let revision=0;
  const calls:string[]=[],published:number[]=[];
  const host=createExactAuthoringV2({documentId,chordTolerance:0.001,
    client:{async send(input){const q=JSON.parse(input);calls.push(q.op);
      const base_revision=revision;
      if(q.op==="execute"&&fault!=="sameRevision")revision++;
      const object={id:objectId,entityId,layer:fault==="wrongLayer"?"other":layer,owner:{kind:"model"},mode:"normal",material:null,material_source:"layer"};
      const result=q.op==="execute"?{op:q.op,reply:{base_revision,revision,output:{kind:"edited",change:{
        upserted:[fault==="wrongGeometry"?"unplanned":entityId],removed:[],document_changed:true,
        document_upserted:[fault==="wrongObject"?"unplanned":objectId],...(fault==="removed"?{document_removed:["other"]}:{})}}}}:
        {op:q.op,projection:{documentId,revision,documentGraph:{status:"ready",layers:[{id:layer}],objects:revision?[object]:[]},curveCaches:revision&&!wrongCache?[{entityId}]:[],caches:wrongCache?[{bodyId:entityId}]:[],pointCaches:[]}};
      return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId,revision,result})};
    }},
    project:reply=>(reply as {result:{projection:unknown}}).result.projection,
    publish:(_projection,lease)=>{published.push(lease.revision);return true;}
  });
  return {host,calls,published};
}
describe("atomic authored layer creation receipts",()=>{
  it("commits only one complete geometry+graph edit",async()=>{
    const f=fixture();await f.host.open();
    expect(await f.host.execute({documentId,revision:0},command)).toEqual({kind:"published",revision:1});
    expect(f.calls).toEqual(["open","read","execute","read"]);
    expect(f.published).toEqual([0,1]);
  });
  it.each(["wrongGeometry","wrongObject","wrongLayer","removed","sameRevision"] as const)("never publishes an unverified authored creation: %s",async fault=>{
    const f=fixture(fault);await f.host.open();
    const r=await f.host.execute({documentId,revision:0},command);
    expect(r.kind).toBe("quarantined");
    expect(f.published).toEqual([0]);
    expect(f.calls.filter(c=>c==="execute")).toHaveLength(1);
  });
});

const polyline={type:"document_edit",edit:{kind:"create_on_layer",edit:{layer,object_id:objectId,geometry:{type:"polyline",id:entityId,points:[{x:0,y:0,z:0},{x:2,y:0,z:0},{x:2,y:3,z:0}],closed:true}}}};
it("publishes a single authored polyline only with a matching native curve and metadata row",async()=>{
  const f=fixture();await f.host.open();expect(await f.host.execute({documentId,revision:0},polyline)).toEqual({kind:"published",revision:1});
  expect(f.calls).toEqual(["open","read","execute","read"]);expect(f.published).toEqual([0,1]);
});
it.each(["wrongGeometry","wrongObject","wrongLayer","removed","sameRevision","wrongCache"] as const)("quarantines authored polyline mismatch %s",async fault=>{
  const f=fixture(fault==="wrongCache"?undefined:fault,fault==="wrongCache");await f.host.open();
  expect((await f.host.execute({documentId,revision:0},polyline)).kind).toBe("quarantined");
  expect(f.published).toEqual([0]);expect(f.calls.filter(c=>c==="execute")).toHaveLength(1);
});

it.each(["good","missingObject","missingEntity","duplicateObject","wrongCache","wrongLayer"] as const)("verifies one atomic batch with a complete authored graph: %s",async flag=>{
  const e2="point-native-2",o2="00000000-0000-0000-0000-000000000015";
  const points=[{object_id:objectId,geometry:{type:"point",id:entityId,point:{x:1,y:2,z:3}}},
    {object_id:o2,geometry:{type:"point",id:e2,point:{x:4,y:5,z:6}}}];
  let revision=0;
  const calls:string[]=[],published:number[]=[];
  const host=createExactAuthoringV2({documentId,chordTolerance:0.001,
    client:{async send(input){const q=JSON.parse(input);calls.push(q.op);
      const base_revision=revision;if(q.op==="execute")revision++;
      const obj=(id:string,entityId:string)=>({id,entityId,layer:flag==="wrongLayer"&&entityId===e2?"other":layer,owner:{kind:"model"},mode:"normal",material:null,material_source:"layer"});
      const result=q.op==="execute"?{op:q.op,reply:{base_revision,revision,output:{kind:"edited",change:{
        upserted:flag==="missingEntity"?[entityId]:[e2,entityId],removed:[],document_changed:true,
        document_upserted:flag==="missingObject"?[objectId]:flag==="duplicateObject"?[objectId,objectId]:[o2,objectId]}}}}:
        {op:q.op,projection:{documentId,revision,documentGraph:{status:"ready",layers:[{id:layer}],objects:revision?[obj(objectId,entityId),obj(o2,e2)]:[]},
          curveCaches:[],caches:[],pointCaches:revision?(flag==="wrongCache"?[{entityId}]:[{entityId},{entityId:e2}]):[]}};
      return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId,revision,result})};
    }},
    project:reply=>(reply as {result:{projection:unknown}}).result.projection,publish:(_p,lease)=>{published.push(lease.revision);return true;}
  });
  await host.open();
  const result=await host.execute({documentId,revision:0},{type:"document_edit",edit:{kind:"create_on_layer_batch",edit:{layer,objects:points}}});
  expect(result.kind).toBe(flag==="good"?"published":"quarantined");
  expect(calls.filter(c=>c==="execute")).toHaveLength(1);
  expect(published).toEqual(flag==="good"?[0,1]:[0]);
});
