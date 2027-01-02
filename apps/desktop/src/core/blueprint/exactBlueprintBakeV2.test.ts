import {expect,it,vi} from "vitest";
import {prepareExactBlueprintBakeV2 as bake,resolveExactBlueprintBakeSelectionV2,type PublishedExactBlueprintV2} from "./exactBlueprintBakeV2";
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
  const big={...group,pins:[{node:"sphere",port:"geometry",status:"ready" as const,memberCount:32768},group.pins[1]]};
  const guarded=vi.fn(mint);
  expect(bake(big,big,{kind:"all"},lease,guarded)).toEqual({kind:"rejected",reason:"limit"});
  expect(guarded).not.toHaveBeenCalled();
});


const selectionGraph={nodes:[
  {id:"A",kind:"nurbs.loft"},{id:"B",kind:"solid.box"},{id:"C",kind:"solid.sphere"},
  {id:"number",kind:"param.number"},{id:"output-a",kind:"output.nurbs_brep"},
  {id:"second-output-a",kind:"output.viewport"},{id:"output-b",kind:"output.viewport"},
],wires:[
  {from_node:"A",from_pin:"geometry",to_node:"output-a",to_pin:"brep"},
  {from_node:"A",from_pin:"brep",to_node:"second-output-a",to_pin:"geometry"},
  {from_node:"B",from_pin:"geometry",to_node:"output-b",to_pin:"geometry"},
]};
const selectedPublication:PublishedExactBlueprintV2<typeof selectionGraph>={
  graph:selectionGraph,evaluationRevision:4,complete:true,pins:[
    {node:"A",port:"brep",status:"ready",memberCount:2},
    {node:"B",port:"geometry",status:"ready"},
    {node:"C",port:"geometry",status:"ready"},
  ],
};

it("bakes only real selected owners and original list items on the active layer, once per pin",()=>{
  const current=selectedPublication;
  const target=resolveExactBlueprintBakeSelectionV2(selectionGraph,current.pins,["output-b","number","A","output-a","second-output-a","A"]);
  expect(target).toBeDefined();
  const mint=vi.fn((node:string,_port:string,item?:number)=>node+(item??""));
  let mintedObject=0;
  expect(bake(current,current,target!,lease,mint,{id:"GH-Walls",mintObject:()=>`object-${++mintedObject}`}))
    .toEqual({kind:"ready",lease,request:{graph:selectionGraph,outputs:[
      {node:"A",port:"brep",body:"A0",item:0},{node:"A",port:"brep",body:"A1",item:1},
      {node:"B",port:"geometry",body:"B"},
    ],layer:{id:"GH-Walls",objects:["object-1","object-2","object-3"]}}});
  expect(mint).toHaveBeenCalledTimes(3);
});

it("preserves the one-node and Bake All meanings without using All for selection",()=>{
  const current=selectedPublication;
  const one=resolveExactBlueprintBakeSelectionV2(selectionGraph,current.pins,["output-b"]);
  expect(one).toEqual({kind:"pin",node:"B",port:"geometry"});
  const mint=(node:string,port:string,item?:number)=>`${node}/${port}/${item??""}`;
  expect(bake(current,current,one!,lease,mint)).toMatchObject({kind:"ready",request:{outputs:[{node:"B"}]}});
  expect(bake(current,current,{kind:"all"},lease,mint)).toMatchObject({kind:"ready",request:{outputs:[
    {node:"A",item:0},{node:"A",item:1},{node:"B"},{node:"C"},
  ]}});
  expect(resolveExactBlueprintBakeSelectionV2(selectionGraph,current.pins,["number"])).toBeUndefined();
});

it("keeps a failed selected native pin in the batch and never stages partial geometry",()=>{
  const current:typeof selectedPublication={...selectedPublication,pins:selectedPublication.pins.map(pin=>
    pin.node==="B"?{...pin,status:"failed"}:pin)};
  const target=resolveExactBlueprintBakeSelectionV2(selectionGraph,current.pins,["A","output-b"]);
  expect(target).toBeDefined();
  const mint=vi.fn(()=>"never");
  expect(bake(current,current,target!,lease,mint)).toEqual({kind:"rejected",reason:"unavailable"});
  expect(mint).not.toHaveBeenCalled();
  const independent=resolveExactBlueprintBakeSelectionV2(selectionGraph,current.pins,["A","C"]);
  expect(bake(current,current,independent!,lease,(node,_port,item)=>`${node}/${item??""}`))
    .toMatchObject({kind:"ready",request:{outputs:[{node:"A",item:0},{node:"A",item:1},{node:"C"}]}});
});

it("keeps all output ports of actual selected owners, but does not guess a multiply routed sink",()=>{
  const graph={...selectionGraph,wires:[...selectionGraph.wires,
    {from_node:"C",from_pin:"geometry",to_node:"output-b",to_pin:"geometry"}]};
  const current:typeof selectedPublication={...selectedPublication,graph,pins:[...selectedPublication.pins,
    {node:"B",port:"secondPort",status:"ready"}]};
  expect(resolveExactBlueprintBakeSelectionV2(graph,current.pins,["A","output-b"])).toBeUndefined();
  const explicit=resolveExactBlueprintBakeSelectionV2(graph,current.pins,["B","number"]);
  expect(bake(current,current,explicit!,lease,(node,port)=>`${node}/${port}`))
    .toMatchObject({kind:"ready",request:{outputs:[{node:"B",port:"geometry"},{node:"B",port:"secondPort"}]}});
});

it.each(["C", "B"])("does not infer a unique sink from one published owner when a second wire comes from %s",second=>{
  const graph={...selectionGraph,wires:[...selectionGraph.wires,
    {from_node:second,from_pin:"geometry",to_node:"output-b",to_pin:"geometry"}]};
  // C may be hidden; B may be repeated in the saved graph. Neither
  // publication filtering nor alias deduplication makes the sink unique.
  const pins=selectedPublication.pins.filter(p=>p.node!=="C");
  expect(resolveExactBlueprintBakeSelectionV2(graph,pins,["output-b"])).toBeUndefined();
  expect(resolveExactBlueprintBakeSelectionV2(graph,pins,["A","output-b"])).toBeUndefined();
  expect(resolveExactBlueprintBakeSelectionV2(graph,pins,["output-a"])).toEqual({kind:"pin",node:"A",port:"brep"});
  expect(resolveExactBlueprintBakeSelectionV2(graph,pins,["B"])).toEqual({kind:"node",node:"B"});
});
