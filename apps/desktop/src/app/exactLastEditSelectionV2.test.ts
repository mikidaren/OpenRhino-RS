import {describe,it,expect} from "vitest";
import {createExactAppSessionV2} from "./exactAppSessionV2";
import {DocumentStore} from "./documentStore";

describe("SelLast published exact transaction",()=>{
  it("never invents a receipt on initial read; selects modified IDs even without additions, delete/undo and document replacement",async()=>{
    const store=new DocumentStore<null>("m");
    let change:{upserted:string[];removed:string[]}={upserted:["A","B"],removed:[]};
    const exact=createExactAppSessionV2(store,false,()=>{let rev=0;return {dispose(){},async send(input:string){
      const {op,documentId}=JSON.parse(input),base=rev;
      const views=["A","B","other"].filter(id=>!change.removed.includes(id)).map(entityId=>({entityId,display:{kind:"point",status:"ready",point:{x:1,y:2,z:3}}}));
      const result=op==="read"?{op,views,undoDepth:rev,redoDepth:0}:op==="execute"?
        {op,reply:{base_revision:base,revision:++rev,output:{kind:"edited",change}}}:{op};
      return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId,revision:rev,result})};
    }};},()=>"doc");
    const host=(await exact.ensure(()=>true))!;
    expect(exact.lastPublishedIds()).toEqual([]);
    const edit=async(type:string)=>{expect((await host.controller.execute(exact.current()!,{type})).kind).toBe("published");};
    await edit("transform_batch");
    expect(exact.lastPublishedIds()).toEqual(["A","B"]);
    change={upserted:["B"],removed:[]};await edit("transform_batch");
    expect(exact.lastPublishedIds()).toEqual(["B"]);
    change={upserted:[],removed:["B"]};await edit("remove_batch");
    expect(exact.lastPublishedIds()).toEqual([]);
    change={upserted:["B"],removed:[]};await edit("undo");
    expect(exact.lastPublishedIds()).toEqual(["B"]);
    expect(store.replaceWithBlankAfterExactV2({exactRegistry:null,sceneMeshes:[],sceneCurves:[]},()=>null,()=>{},
      store.getKernelReadProjectionV2()!,()=>true)).toBe(true);
    expect(exact.lastPublishedIds()).toEqual([]);
    await exact.ensure(()=>true);expect(exact.lastPublishedIds()).toEqual([]);
  });
});
