import {expect,it,vi} from "vitest";
import type {BlueprintGraph} from "../../types/blueprint";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
import {EvaluationRuntime} from "./evaluationRuntime";
import {prepareExactBlueprintBakeV2} from "./exactBlueprintBakeV2";

const graph:BlueprintGraph={
  version:"1",name:"Rust previews",description:"",
  nodes:[{id:"slider",kind:"input.float_slider",position:[0,0],params:{value:{kind:"Float",value:2}}},
    {id:"box",kind:"solid.box",position:[100,0],params:{}}],
  wires:[{id:"width",from_node:"slider",from_pin:"value",to_node:"box",to_pin:"width"}],
};

it("correlates Rust previews by the declared output pin and converts only display placement",async()=>{
  const catalog=vi.fn(async()=>JSON.stringify({"solid.box":["geometry"]}));
  const evaluate=vi.fn(async (input:string)=>{
    const q=JSON.parse(input);expect(q.graph).toEqual(graph);
    expect(q.outputs).toEqual([{node:"box",port:"geometry",body:"blueprint-preview:1"}]);
    const x_axis={x:1,y:0,z:0},y_axis={x:0,y:1,z:0},normal={x:0,y:0,z:1};
    return JSON.stringify({ok:true,views:[{entityId:q.outputs[0].body,display:{
      kind:"body",status:"ready",positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
      indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[],
      placement:{origin:{x:2,y:3,z:4},x_axis,y_axis,normal},
    }}]});
  });
  const preview=createExactBlueprintEvaluatorV2({catalog,evaluate});
  const result=await preview(graph);
  expect(result.diagnostics).toEqual([]);
  expect(result.meshes[0].positions).toEqual([[2,3,4],[3,3,4],[2,4,4]]);
  expect(result.exactBlueprint).toEqual({complete:true,pins:[{node:"box",port:"geometry",status:"ready"}],
    visuals:[{entityId:result.meshes[0].id,node:"box",port:"geometry"}]});
  expect(result.meshes[0].bakeSource).toBeUndefined();
  await preview(graph);expect(catalog).toHaveBeenCalledTimes(1);
});

it("reports Rust refusal with no mesh or exact bake receipt",async()=>{
  const preview=createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({"solid.box":["geometry"]}),
    evaluate:async()=>JSON.stringify({ok:false,error:{code:"unsupported",message:"Not certified"}})});
  expect(await preview(graph)).toMatchObject({meshes:[],curves:[],diagnostics:[{severity:"error",message:"Not certified"}],
    exactBlueprint:{complete:false,pins:[]}});
});

const boxes=(count:number):BlueprintGraph=>({...graph,wires:[],nodes:Array.from({length:count},(_,i)=>({
  id:`box${i+1}`,kind:"solid.box",position:[i,0],params:{},
}))});
type Request={graph:BlueprintGraph;outputs:readonly {node:string;port:string;body:string}[];chordTolerance:number};
const catalogue=async()=>JSON.stringify({"solid.box":["geometry"]});
function displayReply({outputs}:Request,count=3){
  const x_axis={x:1,y:0,z:0},y_axis={x:0,y:1,z:0},normal={x:0,y:0,z:1};
  const positions=Array.from({length:count},(_,i)=>[i,0,0]), normals=positions.map(()=>[0,0,1]);
  return JSON.stringify({ok:true,views:[...outputs].reverse().map(pin=>({
    entityId:pin.body,display:{kind:"body",status:"ready",positions,normals,edges:[],
      indices:[0,1,2],triangleFaceIds:["face"],edgeSegmentIds:[],
      placement:{origin:{x:0,y:0,z:0},x_axis,y_axis,normal}},
  }))});
}

it.each([[32,[32]],[33,[32,1]],[65,[32,32,1]],[255,[32,32,32,32,32,32,32,31]],[256,[32,32,32,32,32,32,32,32]]])(
  "publishes %i native displays and one ordered Bake request",async(count,sizes)=>{
    const input=boxes(count), batches:Request[]=[];
    const evaluate=createExactBlueprintEvaluatorV2({catalog:catalogue,evaluate:async raw=>{
      const batch:Request=JSON.parse(raw);
      batches.push(batch);
      return displayReply(batch);
    }});
    const result=await evaluate(input);
    expect(batches.map(batch=>batch.outputs.length)).toEqual(sizes);
    for(const batch of batches)expect(batch.graph).toEqual(input);
    const outputs=batches.flatMap(batch=>batch.outputs);
    expect(new Set(outputs.map(pin=>pin.body)).size).toBe(count);
    expect(result.meshes).toHaveLength(count);
    expect(result.exactBlueprint?.visuals?.map(row=>row.node)).toEqual(input.nodes.map(node=>node.id));
    const publication={graph:input,evaluationRevision:1,complete:result.exactBlueprint!.complete,pins:result.exactBlueprint!.pins};
    const bake=prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},{documentId:"drawing",revision:2},node=>`bake:${node}`);
    expect(bake.kind).toBe("ready");
    if(bake.kind==="ready")expect(bake.request.outputs.map(pin=>pin.node)).toEqual(input.nodes.map(node=>node.id));
  },
);

it("finishes a newer edit without publishing old or halfway-through previews",async()=>{
  let finishOld!:()=>void;
  const oldFinalBatch=new Promise<void>(resolve=>{finishOld=resolve;});
  const old=boxes(33), updated={...boxes(33),name:"Updated"};
  const requests:Request[]=[];
  const evaluate=createExactBlueprintEvaluatorV2({catalog:catalogue,evaluate:async raw=>{
    const batch:Request=JSON.parse(raw);requests.push(batch);
    if(batch.graph.name===old.name&&batch.outputs.length===1)await oldFinalBatch;
    return displayReply(batch);
  }});
  const publish=vi.fn(), runtime=new EvaluationRuntime(old,{evaluate,dispose(){}},publish,()=>{});
  const first=runtime.build();
  await vi.waitFor(()=>expect(requests).toHaveLength(2));
  expect(publish).not.toHaveBeenCalled();
  expect(runtime.currentEvaluation).toBeNull();
  runtime.change(updated);
  const second=runtime.build();
  expect(await first).toEqual({state:"superseded"});
  finishOld();
  const result=await second;
  expect(result.state).toBe("ready");
  expect(publish).toHaveBeenCalledTimes(1);
  expect(runtime.currentEvaluation?.graph).toBe(updated);
  expect(runtime.currentEvaluation?.result.meshes).toHaveLength(33);
  runtime.dispose();
});

it("does not publish a partial Bake receipt if Rust refuses the whole request",async()=>{
  let batches=0;
  const evaluate=createExactBlueprintEvaluatorV2({catalog:catalogue,evaluate:async raw=>
    ++batches===2?JSON.stringify({ok:false,error:{code:"blueprintRejected",message:"Invalid curve"}}):displayReply(JSON.parse(raw))});
  const result=await evaluate(boxes(33));
  expect(batches).toBe(2);
  expect(result).toMatchObject({meshes:[],exactBlueprint:{complete:false,pins:[]},diagnostics:[{message:"Invalid curve"}]});
});

it("keeps healthy previews on both sides of an all-failed native batch",async()=>{
  const input=boxes(65);
  const requests:Request[]=[];
  const evaluate=createExactBlueprintEvaluatorV2({catalog:catalogue,evaluate:async raw=>{
    const batch:Request=JSON.parse(raw);
    requests.push(batch);
    return requests.length===2
      ? JSON.stringify({ok:true,partial:true,views:[],
          diagnostics:batch.outputs.map(pin=>({...pin,message:"invalid Float input: width"}))})
      : displayReply(batch);
  }});
  const result=await evaluate(input);
  expect(requests.map(batch=>batch.outputs.length)).toEqual([32,32,1]);
  const healthy=[...input.nodes.slice(0,32),input.nodes[64]].map(node=>node.id);
  expect(result.meshes).toHaveLength(healthy.length);
  expect(result.exactBlueprint?.visuals?.map(row=>row.node)).toEqual(healthy);
  expect(result.diagnostics.map(row=>row.node_id)).toEqual(input.nodes.slice(32,64).map(node=>node.id));
  const publication={graph:input,evaluationRevision:1,
    complete:result.exactBlueprint!.complete,pins:result.exactBlueprint!.pins};
  const lease={documentId:"drawing",revision:2},mint=(node:string)=>`bake:${node}`;
  expect(prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},lease,mint))
    .toEqual({kind:"rejected",reason:"unavailable"});
  expect(prepareExactBlueprintBakeV2(publication,publication,{kind:"node",node:"box65"},lease,mint))
    .toMatchObject({kind:"ready",request:{outputs:[{node:"box65",port:"geometry",body:"bake:box65"}]}});
});

it("counts the native display budget across all batches rather than resetting it for each batch",async()=>{
  let batches=0;
  const evaluate=createExactBlueprintEvaluatorV2({catalog:catalogue,evaluate:async raw=>
    displayReply(JSON.parse(raw),++batches===1?10_900:1_201)});
  const result=await evaluate(boxes(33));
  expect(batches).toBe(2);
  expect(result).toMatchObject({meshes:[],exactBlueprint:{complete:false,pins:[]},
    diagnostics:[{message:"Exact Blueprint preview exceeds its display budget."}]});
});

it("keeps a healthy preview and single-node bake while isolating a cyclic pin",async()=>{
  const partialGraph:BlueprintGraph={
    ...graph,
    nodes:[...graph.nodes,{id:"cyclic",kind:"solid.box",position:[200,0],params:{}}],
    wires:[...graph.wires],
  };
  const evaluate=vi.fn(async (input:string)=>{
    const batch:Request=JSON.parse(input);
    return JSON.stringify({ok:true,partial:true,views:[{
      entityId:batch.outputs[0].body,display:displayDisplay(),
    }],diagnostics:[{node:"cyclic",port:"geometry",body:batch.outputs[1].body,
      message:"Blueprint node add: cyclic or over-depth numeric graph"}]});
  });
  const result=await createExactBlueprintEvaluatorV2({catalog:catalogue,evaluate})(partialGraph);
  expect(result.meshes).toHaveLength(1);
  expect(result.diagnostics).toEqual([{node_id:"cyclic",severity:"error",
    message:"Blueprint node add: cyclic or over-depth numeric graph"}]);
  expect(result.exactBlueprint).toMatchObject({complete:true,pins:[
    {node:"box",port:"geometry",status:"ready"},
    {node:"cyclic",port:"geometry",status:"failed"},
  ],visuals:[{node:"box",port:"geometry"}]});
  const publication={graph:partialGraph,evaluationRevision:1,
    complete:result.exactBlueprint!.complete,pins:result.exactBlueprint!.pins};
  const lease={documentId:"drawing",revision:2},mint=vi.fn((node:string)=>`bake:${node}`);
  const single=prepareExactBlueprintBakeV2(publication,publication,
    {kind:"node",node:"box"},lease,mint);
  expect(single.kind).toBe("ready");
  if(single.kind==="ready")expect(single.request.outputs).toEqual([
    {node:"box",port:"geometry",body:"bake:box"},
  ]);
  expect(prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},lease,mint))
    .toEqual({kind:"rejected",reason:"unavailable"});
});

function displayDisplay(){
  const x_axis={x:1,y:0,z:0},y_axis={x:0,y:1,z:0},normal={x:0,y:0,z:1};
  return {kind:"body",status:"ready",positions:[[0,0,0],[1,0,0],[0,1,0]],
    normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[],
    triangleFaceIds:["face"],edgeSegmentIds:[],
    placement:{origin:{x:2,y:3,z:4},x_axis,y_axis,normal}};
}

it("rejects a partial response that silently drops a requested output",async()=>{
  const partialGraph:BlueprintGraph={
    ...graph,
    nodes:[...graph.nodes,{id:"cyclic",kind:"solid.box",position:[200,0],params:{}}],
  };
  const result=await createExactBlueprintEvaluatorV2({catalog:catalogue,
    evaluate:async input=>{
      const batch:Request=JSON.parse(input);
      return JSON.stringify({ok:true,partial:true,views:[{entityId:batch.outputs[0].body,display:displayDisplay()}],diagnostics:[]});
    }})(partialGraph);
  expect(result.meshes).toEqual([]);
  expect(result.exactBlueprint).toMatchObject({complete:false,pins:[]});
  expect(result.diagnostics).toEqual([{severity:"error",
    message:"Exact Blueprint response did not account for all outputs."}]);
});

it("publishes one selectable Sphere pin with stable member IDs even when the request token order shifts",async()=>{
  const source:BlueprintGraph={...graph,nodes:[
    {id:"box",kind:"solid.box",position:[0,0],params:{}},
    {id:"sphere",kind:"solid.sphere",position:[100,0],params:{}},
  ],wires:[]};
  const evaluate=createExactBlueprintEvaluatorV2({
    catalog:async()=>JSON.stringify({"solid.box":["geometry"],"solid.sphere":["geometry"]}),
    evaluate:async raw=>{
      const {outputs}=JSON.parse(raw) as Request;
      const pin=outputs.find(o=>o.node==="sphere")!;
      const members=[pin.body+":item:0",pin.body+":item:1"];
      return JSON.stringify({ok:true,groups:[{body:pin.body,members}],views:[
        ...members.map(entityId=>({entityId,display:displayDisplay()})),
        ...outputs.filter(o=>o.node==="box").map(o=>({entityId:o.body,display:displayDisplay()})),
      ]});
    },
  });
  const original=await evaluate(source);
  expect(original.exactBlueprint?.pins).toEqual([
    {node:"box",port:"geometry",status:"ready"},
    {node:"sphere",port:"geometry",status:"ready",memberCount:2},
  ]);
  const onlyList=await evaluate({...source,nodes:[source.nodes[1]]});
  expect(onlyList.meshes.map(mesh=>mesh.id)).toEqual(original.meshes.slice(1).map(mesh=>mesh.id));
  expect(onlyList.exactBlueprint?.visuals?.map(row=>[row.node,row.port])).toEqual([["sphere","geometry"],["sphere","geometry"]]);
});

it("treats an empty native branch as complete without creating geometry or a Bake request",async()=>{
  const graph:BlueprintGraph={version:"1",name:"Empty match",description:"",
    nodes:[{id:"sphere",kind:"solid.sphere",position:[0,0],params:{}}],wires:[]};
  const preview=createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({"solid.sphere":["geometry"]}),
    evaluate:async raw=>JSON.stringify({ok:true,views:[],groups:[{body:JSON.parse(raw).outputs[0].body,members:[]}]})});
  const result=await preview(graph);
  expect(result).toMatchObject({meshes:[],diagnostics:[],exactBlueprint:{complete:true,pins:[]}});
  const publication={...result.exactBlueprint!,graph,evaluationRevision:1};
  const mint=vi.fn(()=> "unused");
  expect(prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},{documentId:"drawing",revision:0},mint))
    .toEqual({kind:"rejected",reason:"empty"});
  expect(mint).not.toHaveBeenCalled();
});

it("reuses only validated worker chunks unaffected by live smaller-branch edits, preserving the full result",async()=>{
  const make=(width:number):BlueprintGraph=>{
    const input=boxes(65);
    input.nodes.unshift({...graph.nodes[0],params:{value:{kind:"Float",value:width}}});
    input.wires=[{...graph.wires[0],to_node:"box65"}];
    return input;
  };
  const requests:Request[]=[];
  let refuseDirty=false;
  const ports={
    catalog:catalogue,
    async evaluate(input:string){
      const batch:Request=JSON.parse(input);requests.push(batch);
      const dirty=batch.outputs.some(row=>row.node==="box65");
      if(dirty&&refuseDirty)return JSON.stringify({ok:false,error:{code:"invalid",message:"Unrecognized width"}});
      const value=batch.graph.nodes[0].params.value;
      return displayReply(batch,dirty&&value.kind==="Float"?value.value:3);
    },
  };
  const warm=createExactBlueprintEvaluatorV2(ports,{reuseWorkerBatches:true});
  const fresh=createExactBlueprintEvaluatorV2(ports);
  const projection=(r:Awaited<ReturnType<typeof warm>>)=>({...r,total_duration_ms:0});
  let previous=await warm(make(3));
  expect(requests.splice(0).map(b=>b.outputs.length)).toEqual([32,32,1]);
  for(const width of [4,5,3]){
    const actual=await warm(make(width));
    expect(actual.meshes[0]).toBe(previous.meshes[0]);
    expect(actual.meshes[63]).toBe(previous.meshes[63]);
    expect(actual.meshes[64]).not.toBe(previous.meshes[64]);
    previous=actual;
    expect(requests.splice(0).map(b=>b.outputs.map(pin=>pin.node))).toEqual([["box65"]]);
    const baseline=await fresh(make(width));
    expect(requests.splice(0).map(b=>b.outputs.length)).toEqual([32,32,1]);
    expect(projection(actual)).toEqual(projection(baseline));
  }
  const revised={...make(3),name:"Other graph"};
  await warm(revised);
  expect(requests.splice(0).map(b=>b.outputs.length)).toEqual([32,32,1]);
  refuseDirty=true;
  expect(await warm({...make(4),name:revised.name}))
    .toMatchObject({exactBlueprint:{complete:false,pins:[]},meshes:[],diagnostics:[{message:"Unrecognized width"}]});
  expect(requests.splice(0).map(b=>b.outputs.length)).toEqual([1]);
  refuseDirty=false;
  await warm({...make(5),name:revised.name});
  expect(requests.splice(0).map(b=>b.outputs.length)).toEqual([32,32,1]);
  warm.resetPreviewReuse();
  await warm({...make(4),name:revised.name});
  expect(requests.splice(0).map(b=>b.outputs.length)).toEqual([32,32,1]);
});

it("evaluates the selected exact output without projecting unrelated terminal bodies",async()=>{
  const both:BlueprintGraph={...graph,nodes:[...graph.nodes,{id:"other",kind:"solid.box",position:[220,0],params:{}}]};
  const evaluate=vi.fn(async(input:string)=>{
    const q=JSON.parse(input);expect(q.graph).toEqual(both);
    expect(q.outputs.map(({node,port}:any)=>[node,port])).toEqual([["other","geometry"]]);
    return JSON.stringify({ok:true,views:[{entityId:q.outputs[0].body,display:{kind:"body",status:"ready",positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[],placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}}}]});
  });
  const preview=createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({"solid.box":["geometry"]}),evaluate});
  expect((await preview(both,{node:"other",port:"geometry"})).exactBlueprint?.pins).toEqual([{node:"other",port:"geometry",status:"ready"}]);
  expect(evaluate).toHaveBeenCalledOnce();

});

it("keeps ordinary worker batch reuse independent of focused draft success and failure",async()=>{
  const input=boxes(65), requests:Request[]=[];
  const warm=createExactBlueprintEvaluatorV2({catalog:catalogue,evaluate:async raw=>{
    const b:Request=JSON.parse(raw);requests.push(b);return displayReply(b);
  }},{reuseWorkerBatches:true});
  const ordinary=await warm(input);
  expect(requests.splice(0).map(b=>b.outputs.length)).toEqual([32,32,1]);
  const draft={...input,nodes:[...input.nodes,{id:"draft",kind:"solid.box",position:[0,0] as [number,number],params:{}}]};
  expect((await warm(draft,{node:"draft",port:"geometry"})).exactBlueprint?.pins)
    .toEqual([{node:"draft",port:"geometry",status:"ready"}]);
  expect(requests.splice(0).map(b=>b.outputs.map(p=>p.node))).toEqual([["draft"]]);
  expect((await warm(draft,{node:"missing",port:"geometry"})).diagnostics).toHaveLength(1);
  expect(requests).toHaveLength(0);
  const resumed=await warm(input);
  expect(requests).toHaveLength(0);
  for(let i=0;i<65;i++)expect(resumed.meshes[i]).toBe(ordinary.meshes[i]);
});
