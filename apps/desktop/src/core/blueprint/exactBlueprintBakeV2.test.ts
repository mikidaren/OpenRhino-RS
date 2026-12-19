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
