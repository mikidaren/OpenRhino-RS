import {expect,it} from "vitest";
import {readExactBlueprintPreviewResultV2} from "./exactBlueprintPreviewV2";
import {sameExactBlueprintOutput} from "./exactBlueprintOutputPins";
import {prepareExactBlueprintBakeV2,resolveExactBlueprintBakeSelectionV2,resolveExactBlueprintBakeTargetV2} from "./exactBlueprintBakeV2";

const ports=["frames","frames_brep","glass","glass_brep"];
const graph={
  nodes:[{id:"grid",kind:"panel.diagrid_brep"},...ports.map(port=>({id:"sink-"+port,
    kind:port.endsWith("_brep")?"output.nurbs_brep":"output.viewport"}))],
  wires:ports.map(port=>({from_node:"grid",from_pin:port,to_node:"sink-"+port,
    to_pin:port.endsWith("_brep")?"brep":"geometry"})),
};
const request={graph,chordTolerance:.001,outputs:ports.map(port=>({node:"grid",port,body:"request-"+port}))};
const model=(_id:string,display:unknown)=>typeof display==="number"?display:undefined;
const body=(port:string)=>"request-"+port;
function receipt(framePort:string,glassPort:string){
  const owner=(port:string,pair:string[],count:number)=>({body:body(port),members:Array.from({length:count},(_,i)=>body(port)+":item:"+i),aliases:[...pair].reverse()});
  const frames=owner(framePort,ports.slice(0,2),36),glass=owner(glassPort,ports.slice(2),14);
  const duplicate=(g:typeof frames)=>({body:body(g.aliases.find(port=>body(port)!==g.body)!),members:[],aliasOf:g.body});
  // The wire receipt may enumerate aliases before their owners.
  return {ok:true,groups:[duplicate(glass),frames,duplicate(frames),glass],
    views:[...frames.members.map((entityId,i)=>({entityId,display:i})),...glass.members.map((entityId,i)=>({entityId,display:1000+i}))]};
}

for(const [framePort,glassPort] of [["frames","glass_brep"],["frames_brep","glass"]]){
  it("publishes two independent native Diagrid groups, owner ports "+framePort+" and "+glassPort,()=>{
    const result=readExactBlueprintPreviewResultV2(JSON.stringify(receipt(framePort,glassPort)),request,model);
    expect(result.ok).toBe(true);if(!result.ok)throw Error(result.error.message);
    expect(result.value.ready).toEqual([
      {node:"grid",port:framePort,memberCount:36,aliases:["frames","frames_brep"]},
      {node:"grid",port:glassPort,memberCount:14,aliases:["glass","glass_brep"]},
    ]);
    expect(result.value.items.map(i=>i.display)).toEqual([...Array.from({length:36},(_,i)=>i),...Array.from({length:14},(_,i)=>1000+i)]);
    const pins=result.value.ready.map(p=>({...p,status:"ready" as const}));
    for(const port of ports){
      const target=resolveExactBlueprintBakeTargetV2(graph,pins,"sink-"+port);
      expect(target).toEqual({kind:"pin",node:"grid",port:port.startsWith("frames")?framePort:glassPort});
    }
    const selected=resolveExactBlueprintBakeSelectionV2(graph,pins,ports.map(port=>"sink-"+port));
    expect(selected).toEqual({kind:"pins",pins:[{node:"grid",port:framePort},{node:"grid",port:glassPort}]});
    const published={graph,pins,complete:true,evaluationRevision:4};
    const baked=prepareExactBlueprintBakeV2(published,published,selected!,{documentId:"project",revision:3},(n,p,i)=>[n,p,i].join(":"));
    expect(baked.kind).toBe("ready");if(baked.kind!=="ready")throw Error(baked.reason);
    expect(baked.request.outputs).toEqual([framePort,glassPort].flatMap(port=>Array.from({length:port===framePort?36:14},(_,item)=>({node:"grid",port,item,body:"grid:"+port+":"+item}))));
    const lease={documentId:"project",revision:3}, mint=(n:string,p:string,i?:number)=>[n,p,i].join(":");
    const layer={id:"facade",mintObject:(()=>{let i=0;return ()=>"object:"+i++;})()};
    const single=resolveExactBlueprintBakeSelectionV2(graph,pins,["grid"]);
    expect(single).toEqual(selected);
    const singleBake=prepareExactBlueprintBakeV2(published,published,single!,lease,mint,layer);
    expect(singleBake.kind).toBe("ready");
    if(singleBake.kind!=="ready")throw Error(singleBake.reason);
    expect(singleBake.request.outputs).toEqual(baked.request.outputs);
    expect(singleBake.request.layer).toEqual({id:"facade",objects:Array.from({length:50},(_,i)=>"object:"+i)});
    expect(resolveExactBlueprintBakeSelectionV2(graph,pins,["unknown"])).toBeUndefined();
    const oneFailed={...published,pins:pins.map((pin,i)=>i===1?{...pin,status:"failed" as const}:pin)};
    expect(prepareExactBlueprintBakeV2(oneFailed,oneFailed,single!,lease,mint))
      .toEqual({kind:"rejected",reason:"unavailable"});
    const frames=resolveExactBlueprintBakeSelectionV2(graph,oneFailed.pins,["sink-"+framePort])!;
    const healthy=prepareExactBlueprintBakeV2(oneFailed,oneFailed,frames,lease,mint);
    expect(healthy.kind==="ready"&&healthy.request.outputs).toHaveLength(36);
    expect(prepareExactBlueprintBakeV2(published,published,resolveExactBlueprintBakeTargetV2(graph,pins,"grid")!,lease,mint))
      .toEqual({kind:"rejected",reason:"ambiguous"});
  });
}
it("accepts alias declarations when the normal preview has requested only one port of each pair",()=>{
  const ownerPorts=["frames_brep","glass_brep"];
  const canonical={...request,outputs:request.outputs.filter(p=>ownerPorts.includes(p.port))};
  const reply=receipt(ownerPorts[0],ownerPorts[1]);
  reply.groups=reply.groups.filter(g=>ownerPorts.some(port=>body(port)===g.body));
  const result=readExactBlueprintPreviewResultV2(JSON.stringify(reply),canonical,model);
  expect(result.ok&&result.value.items).toHaveLength(50);
  expect(result.ok&&result.value.ready).toEqual([
    {node:"grid",port:"frames_brep",memberCount:36,aliases:["frames","frames_brep"]},
    {node:"grid",port:"glass_brep",memberCount:14,aliases:["glass","glass_brep"]},
  ]);
});
it("recognizes only the independent Diagrid pairs, never merging frames with glass or the conditional Array ports",()=>{
  expect(sameExactBlueprintOutput("panel.diagrid_brep","frames","frames_brep")).toBe(true);
  expect(sameExactBlueprintOutput("panel.diagrid_brep","glass_brep","glass")).toBe(true);
  expect(sameExactBlueprintOutput("panel.diagrid_brep","frames_brep","glass_brep")).toBe(false);
  expect(sameExactBlueprintOutput("panel.diagrid_brep","frames","glass")).toBe(false);
  expect(sameExactBlueprintOutput("list.array_2d","geometry","list")).toBe(false);
  expect(sameExactBlueprintOutput("solid.box","geometry","brep")).toBe(false);
});
it("rejects a Diagrid alternate claiming the other physical group, or two owners of the same pair",()=>{
  const cross=receipt("frames","glass");
  const alias=cross.groups.find(g=>g.body===body("frames_brep"))!;
  Object.assign(alias,{aliasOf:body("glass")});
  expect(readExactBlueprintPreviewResultV2(JSON.stringify(cross),request,model).ok).toBe(false);
  const claimed=receipt("frames","glass");
  const owner=claimed.groups.find(g=>g.body===body("frames"))!;
  Object.assign(owner,{aliases:["frames","glass_brep"]});
  expect(readExactBlueprintPreviewResultV2(JSON.stringify(claimed),request,model).ok).toBe(false);
  const duplicated=receipt("frames","glass");
  const second=duplicated.groups.find(g=>g.body===body("frames_brep"))!;
  Object.assign(second,{aliasOf:undefined,aliases:["frames","frames_brep"],members:[]});
  expect(readExactBlueprintPreviewResultV2(JSON.stringify(duplicated),request,model).ok).toBe(false);
  const foreign=receipt("frames","glass");
  const alt=foreign.groups.find(g=>g.body===body("frames_brep"))!;
  Object.assign(alt,{aliasOf:"unknown"});
  expect(readExactBlueprintPreviewResultV2(JSON.stringify(foreign),request,model).ok).toBe(false);
});
