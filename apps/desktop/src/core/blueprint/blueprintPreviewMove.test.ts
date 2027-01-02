import {describe,expect,it} from "vitest";
import {planPreviewMove,readExactBodyMoveReceipt,type ExactBodyMoveReceipt} from "./blueprintPreviewMove"
import type {BlueprintGraph,EvaluationResult,NodeInstance,NodeSpec} from "../../types/blueprint";
import {buildCatalog} from "./catalog";
import {packBlueprintCluster,projectBlueprintClusters,readBlueprintClusters} from "./blueprintClusters";
import {describeParameterSurface,reconcilePublicParameters,withPublicParameters} from "./parameterSurface";
const box:NodeInstance={id:"box",kind:"solid.box",position:[0,0],params:{height:{kind:"Float",value:3}}};
const sink:NodeInstance={id:"view",kind:"output.viewport",position:[0,30],params:{}};
const downstream:NodeInstance={id:"other",kind:"transform.scale",position:[0,60],params:{}};
const wire={id:"show-box",from_node:"box",from_pin:"geometry",to_node:"view",to_pin:"geometry"};
const shared={...wire,id:"share",to_node:"other"};
const graph:BlueprintGraph={nodes:[box,sink,downstream],wires:[wire,shared],version:"1",description:"test",name:"office"};
const publication={};
const ids={node:"one-gesture",wire:"one-gesture-input"};
const receipt:ExactBodyMoveReceipt={publication,graph,source:{node:"box",port:"geometry"},kind:"native-body",cardinality:"single",sinkWire:wire.id};
const request={graph,publication,receipt,offset:{x:2,y:0,z:0},ids};
describe("preview move planner",()=>{
  it("inserts a literal exact Move behind the picked branch without retargeting shared geometry",()=>{
    const original=JSON.stringify(graph);
    const plan=planPreviewMove({...request,mode:"linked"});
    expect(plan.kind).toBe("linked");
    if(plan.kind!=="linked")return;
    expect(plan.draft.nodes[plan.draft.nodes.length-1]).toMatchObject({id:ids.node,kind:"transform.move",params:{offset:{kind:"Vec3",value:{x:2,y:0,z:0}}}});
    expect(plan.draft.wires).toEqual([
      {...wire,from_node:ids.node},shared,{id:ids.wire,from_node:"box",from_pin:"geometry",to_node:ids.node,to_pin:"geometry"}
    ]);
    expect(plan.draft.wires[1]).toBe(shared);
    expect(plan.draft.nodes[0]).toBe(box);
    expect(plan.output).toEqual({node:ids.node,port:"geometry"});
    expect(plan.base).toBe(graph);
    expect(JSON.stringify(graph)).toBe(original);
    const draftB=planPreviewMove({...request,mode:"linked",offset:{x:3,y:0,z:0}});
    expect(draftB).toMatchObject({kind:"linked",output:{node:ids.node,port:"geometry"}});
  });
  it("reuses an unshared literal Move; a driven Move gets a separate modifier",()=>{
    const first=planPreviewMove({...request,mode:"linked"});
    if(first.kind!=="linked")throw Error("missing draft");
    const updated={...request,graph:first.draft,receipt:{...receipt,graph:first.draft,source:first.output},mode:"linked" as const};
    const reused=planPreviewMove(updated);
    expect(reused.kind==="linked"&&reused.draft.nodes.find(n=>n.id===ids.node)?.params.offset).toEqual({kind:"Vec3",value:{x:4,y:0,z:0}});
    const driver={...shared,to_node:ids.node,to_pin:"offset",id:"driver"};
    const driven={...first.draft,wires:[...first.draft.wires,driver]};
    const appended=planPreviewMove({...updated,graph:driven,receipt:{...updated.receipt,graph:driven},ids:{node:"next",wire:"next-wire"}});
    expect(appended.kind==="linked"&&appended.draft.wires.find(w=>w.id==="driver")).toBe(driver);
    expect(appended).toMatchObject({kind:"linked",output:{node:"next"}});
  });
  it("plans independent native Bake against a temporary graph without rewiring any live consumer",()=>{
    const original=JSON.stringify(graph);
    const plan=planPreviewMove({...request,mode:"independent"});
    expect(plan).toMatchObject({kind:"independent",output:{node:ids.node,port:"geometry"}});
    if(plan.kind!=="independent")throw Error("missing Bake graph");
    expect(plan.base).toBe(graph);
    expect(plan.temporary.wires.slice(0,2)).toEqual(graph.wires);
    expect(plan.temporary.wires[0]).toBe(wire);
    expect(JSON.stringify(graph)).toBe(original);
    const sharedOutput=planPreviewMove({...request,mode:"independent",receipt:{...receipt,sinkWire:undefined}});
    expect(sharedOutput.kind).toBe("independent");
    if(sharedOutput.kind==="independent")expect(sharedOutput.temporary.wires.slice(0,2)).toEqual(graph.wires);
  });
  it("supports a genuinely terminal body without an explicit sink",()=>{
    const terminal={...graph,wires:[]};
    const plan=planPreviewMove({...request,mode:"linked",graph:terminal,receipt:{...receipt,graph:terminal,sinkWire:undefined}});
    expect(plan).toMatchObject({kind:"linked",draft:{wires:[{from_node:"box",to_node:ids.node}]}});
  });
  it("does not reuse stale publication/graph addresses, ambiguous sinks, or unstable group slots",()=>{
    const call=(override:Partial<Parameters<typeof planPreviewMove>[0]>)=>planPreviewMove({...request,mode:"linked",...override});
    expect(call({publication:{}})).toEqual({kind:"unavailable",reason:"stale"});
    expect(call({graph:{...graph}})).toEqual({kind:"unavailable",reason:"stale"});
    expect(call({receipt:{...receipt,cardinality:"group"}})).toEqual({kind:"unavailable",reason:"group"});
    expect(call({receipt:{...receipt,sinkWire:undefined}})).toEqual({kind:"unavailable",reason:"sink"});
    expect(call({receipt:{...receipt,sinkWire:shared.id}})).toEqual({kind:"unavailable",reason:"sink"});
    const ambiguous={...graph,wires:[...graph.wires,{...wire,id:"another"}]};
    expect(call({graph:ambiguous,receipt:{...receipt,graph:ambiguous}})).toEqual({kind:"unavailable",reason:"sink"});
    expect(call({offset:{x:0,y:0,z:0}})).toEqual({kind:"unchanged"});
    expect(call({ids:{node:"box",wire:"fresh"}})).toEqual({kind:"unavailable",reason:"collision"});
  });
});

describe("picked native body receipt",()=>{
  const result:EvaluationResult={meshes:[{id:"render-only",name:"Box",layer:"Default",color:[0,0,0],positions:[],normals:[],indices:[],edges:[]}],curves:[],diagnostics:[],timings:[],total_duration_ms:0,freecad_sync_requested:false,exactBlueprint:{complete:true,pins:[{node:"box",port:"geometry",status:"ready"}],visuals:[{entityId:"render-only",node:"box",port:"geometry"}]}};
  it("resolves the exact pin and unique visible sink from the current publication",()=>{
    const current={graph,result};
    const r=readExactBodyMoveReceipt(graph,result,current,"render-only");
    expect(r).toMatchObject({source:{node:"box",port:"geometry"},sinkWire:wire.id,cardinality:"single"});
    expect(r?.publication).toBe(current);expect(r?.graph).toBe(graph);
    expect(readExactBodyMoveReceipt(graph,{...result},{graph,result},"render-only")).toBeUndefined();
    expect(readExactBodyMoveReceipt(graph,result,{graph,result},"not-a-picked-body")).toBeUndefined();
    const layout:BlueprintGraph={...graph,nodes:graph.nodes.map(n=>n===box?{...n,position:[120,80]}:n)};
    expect(readExactBodyMoveReceipt(layout,result,{graph,result},"render-only")?.graph).toBe(layout);
    const inputs={...graph,nodes:graph.nodes.map(n=>n===box?{...n,params:{...n.params}}:n)};
    expect(readExactBodyMoveReceipt(inputs,result,{graph,result},"render-only")).toBeUndefined();
  });
  it("moves all visible native aliases without rewiring unrelated downstream geometry",()=>{
    const aliasBase={...box,kind:"nurbs.extrude"},sink2={...sink,id:"exact",kind:"output.nurbs_brep"};
    const second={...wire,id:"native-sink",from_pin:"brep",to_node:sink2.id,to_pin:"brep"};
    const g={...graph,nodes:[aliasBase,sink,sink2,downstream],wires:[wire,second,shared]};
    const current={graph:g,result};const r=readExactBodyMoveReceipt(g,result,current,"render-only")!;
    expect(r.sinkWires).toEqual([wire.id,second.id]);
    const catalog=new Map<string,NodeSpec>(buildCatalog().map(n=>[n.kind,n]));
    const planned=planPreviewMove({graph:g,publication:current,receipt:r,mode:"linked",ids,offset:{x:2,y:0,z:0},catalog});
    expect(planned.kind).toBe("linked");if(planned.kind!=="linked")return;
    expect(planned.draft.nodes[planned.draft.nodes.length-1]?.kind).toBe("transform.move");
    expect(planned.draft.wires).toEqual([{...wire,from_node:ids.node},{...second,from_node:ids.node,from_pin:"geometry"},shared,{id:ids.wire,from_node:"box",from_pin:"geometry",to_node:ids.node,to_pin:"geometry"}]);
    expect(planned.draft.wires[2]).toBe(shared);
  });
  it("does not invent an output sink or scalar identity for multiple real members",()=>{
    const second={...sink,id:"view2"},g={...graph,nodes:[...graph.nodes,second],wires:[...graph.wires,{...wire,id:"other-sink",to_node:second.id}]};
    const multi={...result,exactBlueprint:{...result.exactBlueprint!,pins:[{node:"box",port:"geometry",status:"ready" as const,memberCount:2}]}};
    expect(readExactBodyMoveReceipt(g,multi,{graph:g,result:multi},"render-only")).toMatchObject({cardinality:"group"});
    expect(readExactBodyMoveReceipt(g,multi,{graph:g,result:multi},"render-only")?.sinkWires).toEqual([wire.id,"other-sink"]);
  });
});

describe("preview move through a retained Blueprint cluster interface",()=>{
  const catalog=buildCatalog();
  function planned(g:BlueprintGraph,mode:"linked"|"independent",sinkWire?:string){
    const r={...receipt,graph:g,sinkWire};
    const p=planPreviewMove({graph:g,publication,receipt:r,mode,ids,offset:{x:1,y:2,z:3}});
    if(p.kind==="linked")return p.draft;
    if(p.kind==="independent")return p.temporary;
    throw Error(p.kind);
  }
  it("keeps a terminal cluster member and its literal Move in the same component",()=>{
    const g=packBlueprintCluster({...graph,wires:[]},["box"],catalog,"module","Module");
    for(const mode of ["linked","independent"] as const){
      const draft=planned(g,mode);
      expect(readBlueprintClusters(draft.clusters,draft.nodes,draft.wires)).toEqual(draft.clusters);
      expect(draft.clusters?.[0].nodeIds).toContain(ids.node);
      expect(projectBlueprintClusters(draft,"module").nodes.map(n=>n.id)).toContain(ids.node);
    }
  });
  it("preserves an internal sink and the unrelated external consumer",()=>{
    const g=packBlueprintCluster(graph,["box","view"],catalog,"module","Module");
    const draft=planned(g,"linked",wire.id);
    expect(readBlueprintClusters(draft.clusters,draft.nodes,draft.wires)).toEqual(draft.clusters);
    expect(draft.wires.find(w=>w.id===shared.id)).toBe(shared);
    expect(projectBlueprintClusters(draft,"module").wires.find(w=>w.id===wire.id)?.from_node).toBe(ids.node);
  });
  it("keeps existing external port and exposes the moved branch separately",()=>{
    const g=packBlueprintCluster(graph,["box"],catalog,"module","Module");
    const previous=g.clusters![0].ports[0];
    const draft=planned(g,"linked",wire.id);
    expect(readBlueprintClusters(draft.clusters,draft.nodes,draft.wires)).toEqual(draft.clusters);
    expect(draft.clusters![0].ports).toContainEqual(previous);
    const view=projectBlueprintClusters(draft,null);
    expect(view.wires.find(w=>w.id===shared.id)?.from_pin).toBe(previous.id);
    expect(view.wires.find(w=>w.id===wire.id)?.from_pin).not.toBe(previous.id);
    expect(draft.clusters![0].ports.find(p=>p.nodeId===ids.node)?.direction).toBe("Output");
  });
  it("retargets one unshared public output without duplicating its interface identity",()=>{
    const g=packBlueprintCluster({...graph,wires:[wire]},["box"],catalog,"module","Module");
    const previous=g.clusters![0].ports[0];
    const draft=planned(g,"linked",wire.id);
    expect(readBlueprintClusters(draft.clusters,draft.nodes,draft.wires)).toEqual(draft.clusters);
    expect(draft.clusters![0].ports).toEqual([{...previous,nodeId:ids.node}]);
    expect(projectBlueprintClusters(draft,null).wires[0].from_pin).toBe(previous.id);
  });
  it("does not change a different cluster that owns the output sink",()=>{
    const g=packBlueprintCluster(graph,["view"],catalog,"module","Module");
    const draft=planned(g,"linked",wire.id);
    expect(readBlueprintClusters(draft.clusters,draft.nodes,draft.wires)).toEqual(draft.clusters);
    expect(draft.clusters).toBe(g.clusters);
  });

  it("retains the new module public parameter identity on linked and independent drafts",()=>{
    const packed=packBlueprintCluster(graph,["box"],catalog,"module","Module");
    const g=withPublicParameters(packed,[{id:"height-control",key:"height",label:"Height",scope:"cluster",
      clusterId:"module",target:{nodeId:"box",paramKey:"height",pinDirection:"Input"},
      pinType:"Float",control:"number",storageUnit:"m",displayUnit:"mm"}]);
    const before=describeParameterSurface(g,catalog);
    expect(before.ok).toBe(true);
    for(const mode of ["linked","independent"] as const){
      const draft=reconcilePublicParameters(g,planned(g,mode,wire.id),catalog);
      expect(draft.parameterSurface).toBe(g.parameterSurface);
      expect(describeParameterSurface(draft,catalog)).toEqual(before);
    }
  });

});
