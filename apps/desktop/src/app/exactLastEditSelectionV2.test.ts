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
it.each([false,true])("maps native instance receipts or adjacent legacy graph creation to root occurrence IDs (legacy=%s)",async(legacy)=>{
  const store=new DocumentStore<null>("m");
  const matrix=[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
  const style={name:"Object",layer:"layer",material:null,material_source:"layer"};
  const graph={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],groups:[],materials:[],
    layers:[{id:"layer",name:"Layer",parent:null,material:null,color:[0,0,0,255],plot_color:[0,0,0,255],plot_weight_mm:0,visible:true,locked:false,expanded:false}],
    definitions:[{id:"prototype",name:"Prototype",members:["member"],description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:""}],
    objects:[{...style,id:"member",owner:{kind:"definition",id:"prototype"},mode:"definition_member",entityId:"point"}],
    definitionViews:[{objectId:"member",definitionId:"prototype",view:{entityId:"point",display:{kind:"point",status:"ready",point:{x:0,y:0,z:0}}}}],
    instances:[{...style,id:"occurrence",owner:{kind:"model"},mode:"normal",definition:"prototype",native_transform:matrix,metre_transform:matrix}]};
  const exact=createExactAppSessionV2(store,false,()=>{let rev=0;return {dispose(){},async send(input:string){
    const {op,documentId}=JSON.parse(input),base=rev;
    const result=op==="read"?{op,views:[],undoDepth:rev,redoDepth:0,documentGraph:legacy&&(rev===0||rev===2)?{...graph,instances:[]}:graph}:op==="execute"?
      {op,reply:{base_revision:base,revision:++rev,output:{kind:"edited",change:{upserted:[],removed:[],document_changed:true,...(legacy?{}:{document_upserted:["occurrence","member","prototype"]})}}}}:{op};
    return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId,revision:rev,result})};
  }};},()=>"doc");
  const host=(await exact.ensure(()=>true))!;
  expect(exact.lastPublishedIds()).toEqual([]);
  const block=legacy?{type:"document_edit",edit:{kind:"block",edit:{operation:"define_at_base_with_initial_instance",instance:{id:"occurrence",owner:{kind:"model"}}}}}:{type:"transform_batch"};
  expect((await host.controller.execute(exact.current()!,block)).kind).toBe("published");
  expect(exact.lastPublishedIds()).toEqual(["occurrence"]);
  if(legacy){
    for(const type of ["undo","redo"]){
      expect((await host.controller.execute(exact.current()!,{type})).kind).toBe("published");
      expect(exact.lastPublishedIds()).toEqual([]);
    }
  }
});
