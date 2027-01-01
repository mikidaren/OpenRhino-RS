import {expect,it} from "vitest";
import type {EvaluationResult,TriMeshData} from "../../types/blueprint";
import {PreviewPublicationReceiver,PreviewPublicationSender} from "./previewPublicationDelta";
const mesh=(id:string,height:number):TriMeshData=>({id,name:"Native preview",layer:"Default",color:[214,92,92],
  positions:[[0,0,height],[1,0,height],[0,1,height]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[[0,0,height],[1,0,height]]});
const result=(meshes:TriMeshData[],volume=24):EvaluationResult=>({meshes,curves:[],diagnostics:[],timings:[],total_duration_ms:1,
  freecad_sync_requested:false,exactBlueprint:{complete:true,pins:meshes.map(x=>({node:x.id,port:"geometry",status:"ready"})),
    visuals:meshes.map(x=>({entityId:x.id,node:x.id,port:"geometry"})),
    curveQuantityReports:[{node:"section",rows:[{lengthM:{method:"analytic_numeric",value:volume},areaM2:{method:"analytic_numeric",value:24},perimeterM:{method:"analytic_numeric",value:volume},centroidM:[1,2,0],ixxM4:{method:"unavailable"},iyyM4:{method:"unavailable"},sectionModulusXM3:{method:"unavailable"},sectionModulusYM3:{method:"unavailable"}}]}],
    massPropertiesReports:[{node:"report",rows:[{areaM2:{method:"analytic_numeric",value:52},volumeM3:{method:"analytic_numeric",value:volume},centroidM:[0,0,0],densityKgM3:1000,massKg:{method:"analytic_numeric",value:volume*1000}}]}]
}});
const deliver=(receiver:PreviewPublicationReceiver,sender:PreviewPublicationSender,value:EvaluationResult)=>receiver.accept(structuredClone(sender.encode(value)));
it("publishes all current metadata but only clones newly validated mesh objects, restoring exact order and retained references",()=>{
  const sender=new PreviewPublicationSender(),receiver=new PreviewPublicationReceiver();
  const a=mesh("a",1),b=mesh("b",2),c=mesh("c",3);
  const first=deliver(receiver,sender,result([a,b,c]))!;
  expect(first).toEqual(result([a,b,c]));expect(first.meshes[0]).not.toBe(a);
  const next=result([c,mesh("b",5),a],30);
  const wire=sender.encode(next);
  expect(wire).toMatchObject({delta:{order:["c","b","a"],result:{meshes:[next.meshes[1]],exactBlueprint:next.exactBlueprint}}});
  const second=receiver.accept(structuredClone(wire))!;
  expect(second).toEqual(next);expect(second.meshes[0]).toBe(first.meshes[2]);expect(second.meshes[2]).toBe(first.meshes[0]);
  expect(second.meshes[1]).not.toBe(first.meshes[1]);
  const removed=deliver(receiver,sender,result([a]));
  expect(removed).toEqual(result([a]));expect(removed!.meshes[0]).toBe(first.meshes[0]);
});
it("reset, new complete generations and failure never resurrect stale meshes",()=>{
  const sender=new PreviewPublicationSender(),receiver=new PreviewPublicationReceiver();
  const a=mesh("a",1),b=mesh("b",2);
  deliver(receiver,sender,result([a,b]));
  const delta=sender.encode(result([a,mesh("b",3)]));
  receiver.reset();expect(receiver.accept(structuredClone(delta))).toBeUndefined();
  sender.reset();
  const full=sender.encode(result([a,b]));expect(full).toHaveProperty("result");
  expect(receiver.accept(structuredClone(full))).toEqual(result([a,b]));
  const failed={...result([a]),diagnostics:[{severity:"warning",message:"Unavailable"}]};
  expect(deliver(receiver,sender,failed)).toEqual(failed);
  const after=sender.encode(result([a,b]));expect(after).toHaveProperty("result");
});
it("a malformed order or absent source is not silently replaced by old preview geometry",()=>{
  const sender=new PreviewPublicationSender(),receiver=new PreviewPublicationReceiver();
  const a=mesh("a",1),b=mesh("b",2);
  deliver(receiver,sender,result([a,b]));
  const packet=sender.encode(result([a,mesh("b",7)]));
  if(!("delta" in packet))throw Error("expected preview delta");
  expect(receiver.accept(structuredClone({delta:{...packet.delta,order:["a","a"]}}))).toBeUndefined();
  sender.reset();deliver(receiver,sender,result([a,b]));
  const next=sender.encode(result([a,mesh("b",7)]));
  if(!("delta" in next))throw Error("expected preview delta");
  expect(receiver.accept(structuredClone({delta:{...next.delta,order:["a","foreign"]}}))).toBeUndefined();
});
