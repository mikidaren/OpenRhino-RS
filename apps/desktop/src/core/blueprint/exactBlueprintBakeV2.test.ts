import {expect,it,vi} from "vitest";
import {prepareExactBlueprintBakeV2 as bake,type PublishedExactBlueprintV2} from "./exactBlueprintBakeV2";
type Graph={nodes:{id:string}[]};
const graph={nodes:[{id:"split"},{id:"box"}]};
const receipt:PublishedExactBlueprintV2<Graph>={
  graph,evaluationRevision:3,complete:true,pins:[
    {node:"split",port:"outside",status:"ready"},
    {node:"split",port:"inside",status:"ready"},
    {node:"box",port:"geometry",status:"ready"},
  ],
};
const lease={documentId:"d",revision:8};
it("uses ordered Rust pin selectors, never a viewport mesh identity",()=>{
  const mint=vi.fn((n:string,p:string)=>n+"/"+p);
  const r=bake(receipt,receipt,{kind:"all"},lease,mint);
  expect(r).toEqual({kind:"ready",lease,request:{
    graph,outputs:[{node:"split",port:"outside",body:"split/outside"},
      {node:"split",port:"inside",body:"split/inside"},
      {node:"box",port:"geometry",body:"box/geometry"}],
  }});
  expect(mint).toHaveBeenCalledTimes(3);
});
it("binds all baked pins to one authored layer in the same request",()=>{
  let sequence=0;
  const activeLayer={id:"authored-walls",mintObject:()=>`object-${++sequence}`};
  const r=bake(receipt,receipt,{kind:"all"},lease,(node,port)=>`${node}/${port}`,activeLayer);
  expect(r).toEqual({kind:"ready",lease,request:{
    graph,outputs:[{node:"split",port:"outside",body:"split/outside"},
      {node:"split",port:"inside",body:"split/inside"},
      {node:"box",port:"geometry",body:"box/geometry"}],
    layer:{id:"authored-walls",objects:["object-1","object-2","object-3"]},
  }});
});
it("binds only the selected exact port on an authored layer",()=>{
  const mintObject=vi.fn(()=>"roof-object");
  const r=bake(receipt,receipt,{kind:"pin",node:"split",port:"inside"},lease,()=>"roof-body",
    {id:"authored-roof",mintObject});
  expect(r).toMatchObject({kind:"ready",request:{outputs:[{node:"split",port:"inside",body:"roof-body"}],
    layer:{id:"authored-roof",objects:["roof-object"]}}});
  expect(mintObject).toHaveBeenCalledTimes(1);
});
it("distinguishes exact ports and refuses stale publications or ambiguous node buttons",()=>{
  expect(bake(receipt,receipt,{kind:"pin",node:"split",port:"inside"},lease,()=> "b")).toMatchObject({
    kind:"ready",request:{outputs:[{node:"split",port:"inside",body:"b"}]},
  });
  expect(bake(receipt,receipt,{kind:"node",node:"split"},lease,()=>"b")).toEqual({kind:"rejected",reason:"ambiguous"});
  expect(bake(receipt,{...receipt},{kind:"all"},lease,()=>"b")).toEqual({kind:"rejected",reason:"stale"});
});
it("validates the whole selection before mint or dispatch",()=>{
  const mint=vi.fn(()=> "b");
  const failed={...receipt,pins:[...receipt.pins,{node:"box",port:"other",status:"failed" as const}]};
  expect(bake(failed,failed,{kind:"all"},lease,mint)).toEqual({kind:"rejected",reason:"unavailable"});
  const partial={...receipt,complete:false};
  expect(bake(partial,partial,{kind:"all"},lease,mint)).toEqual({kind:"rejected",reason:"unavailable"});
  const bad={...receipt,pins:[...receipt.pins,...receipt.pins]};
  expect(bake(bad,bad,{kind:"all"},lease,mint)).toEqual({kind:"rejected",reason:"ambiguous"});
  expect(mint).not.toHaveBeenCalled();
  expect(bake(receipt,receipt,{kind:"all"},lease,mint)).toEqual({kind:"rejected",reason:"invalidBodyId"});
});

it("selects the original list port but assigns one fresh body and authored object ID per ordinal",()=>{
  const group:PublishedExactBlueprintV2<Graph>={...receipt,pins:[
    {node:"sphere",port:"geometry",status:"ready",memberCount:3},
    {node:"box",port:"geometry",status:"ready"},
  ]};
  const mint=(node:string,port:string,i?:number)=>[node,port,i].join("/");
  let object=0;
  expect(bake(group,group,{kind:"node",node:"sphere"},lease,mint,{id:"walls",mintObject:()=>String(++object)}))
    .toEqual({kind:"ready",lease,request:{
      graph,outputs:[0,1,2].map(item=>({node:"sphere",port:"geometry",item,body:"sphere/geometry/"+item})),
      layer:{id:"walls",objects:["1","2","3"]},
    }});
  const single={...group,pins:[{node:"sphere",port:"geometry",status:"ready" as const,memberCount:1}]};
  expect(bake(single,single,{kind:"all"},lease,mint)).toMatchObject({kind:"ready",request:{
    outputs:[{node:"sphere",port:"geometry",item:0,body:"sphere/geometry/0"}],
  }});
  const big={...group,pins:[{node:"sphere",port:"geometry",status:"ready" as const,memberCount:256},group.pins[1]]};
  const guarded=vi.fn(mint);
  expect(bake(big,big,{kind:"all"},lease,guarded)).toEqual({kind:"rejected",reason:"limit"});
  expect(guarded).not.toHaveBeenCalled();
});
