import {expect,it} from "vitest";
import {Mesh,Line,LineSegments,Points,Group,Raycaster,Scene,Vector3} from "three";
import type {BlueprintGraph} from "../../types/blueprint";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
import {prepareExactBlueprintBakeV2} from "./exactBlueprintBakeV2";
import {syncBlueprintVisualOverlay} from "../../viewport/blueprintVisualOverlay";
import {computeModelBox} from "../../viewport/cameraFitting";
import {readBlueprintVisualPayload} from "./blueprintVisualReceipt";
const n=(id:string,kind:string)=>({id,kind,position:[0,0] as [number,number],params:{}});
const graph:BlueprintGraph={version:"1",name:"topology source",description:"",nodes:[
  {...n("box","solid.box"),preview:false},n("parts","brep.deconstruct_topology"),
],wires:[{id:"g",from_node:"box",from_pin:"geometry",to_node:"parts",to_pin:"geometry"}]};
const placement={origin:{x:500000,y:600000,z:7},x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}};
const raw=(kind:"edge"|"face"|"vertex")=>({kind:"blueprint_topology",status:"ready",topologyKind:kind,members:[{
  sourceNode:"box",sourcePort:"geometry",item:1,placement,items:[
    kind==="edge"?{topologyId:"e3",positions:[[0,0,0],[2,0,0]],indices:[]}:
      kind==="face"?{topologyId:"f2",positions:[[0,0,0],[2,0,0],[0,3,0]],indices:[0,1,2]}:
        {topologyId:"v4",positions:[[1,2,3]],indices:[]},
  ],
}]});
it("projects source-qualified native edge, face and vertex references without any CAD or Bake target",async()=>{
  const evaluate=createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({"solid.box":["geometry"]}),evaluate:async input=>{
    const request=JSON.parse(input);
    expect(request.outputs.map(({node,port}: {node:string;port:string})=>[node,port])).toEqual([["parts","edges"],["parts","faces"],["parts","vertices"]]);
    return JSON.stringify({ok:true,views:request.outputs.map(({body,port}:{body:string;port:string})=>({entityId:body,display:raw(({edges:"edge",faces:"face",vertices:"vertex"} as const)[port as "edges"|"faces"|"vertices"])}))});
  }});
  const result=await evaluate(graph);
  expect(result).toMatchObject({meshes:[],curves:[],diagnostics:[],exactBlueprint:{complete:true,pins:[]}});
  expect(result.blueprintVisuals?.map(v=>v.kind)).toEqual(["topology","topology","topology"]);
  const visual=result.blueprintVisuals![1];
  expect(visual).toMatchObject({kind:"topology",topologyKind:"face",members:[{
    sourceNode:"box",sourcePort:"geometry",item:1,origin:placement.origin,items:[{topologyId:"f2",positions:[[0,0,0],[0,2,0],[-3,0,0]],indices:[0,1,2]}],
  }]});
  const receipt={...result.exactBlueprint!,graph,evaluationRevision:1};
  expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"all"},{documentId:"d",revision:0},()=>"not-a-body"))
    .toEqual({kind:"rejected",reason:"empty"});
});
it("renders selected original topology in the exact local frame and cannot be ray-picked or become a CAD object",()=>{
  const scene=new Scene(),model=new Group();scene.add(model);
  const payloads=["edge","face","vertex"].map((kind)=>readBlueprintVisualPayload(raw(kind as "edge"|"face"|"vertex"),()=>undefined)!);
  expect(payloads.every(Boolean)).toBe(true);
  const rows=payloads.map((v,i)=>({...v,node:"parts",port:String(i),id:"ref"+i}));
  syncBlueprintVisualOverlay(scene,rows);
  const overlay=scene.getObjectByName("TomoBlueprintReadOnlyVisuals")!;
  const objectTypes:unknown[]=[];overlay.traverse(o=>{if(o instanceof Line||o instanceof Mesh||o instanceof Points)objectTypes.push(o.constructor);});
  expect(objectTypes).toContain(LineSegments);expect(objectTypes).toContain(Mesh);expect(objectTypes).toContain(Points);
  expect(model.children).toHaveLength(0);
  expect(computeModelBox(model)?.min.toArray()).toEqual([499997,600000,7]);
  expect(computeModelBox(model)?.max.toArray()).toEqual([500000,600002,10]);
  scene.updateMatrixWorld(true);
  expect(new Raycaster(new Vector3(499999,600001,100),new Vector3(0,0,-1)).intersectObject(overlay,true)).toEqual([]);
  syncBlueprintVisualOverlay(scene,undefined);expect(computeModelBox(model)).toBeNull();
});
it("rejects malformed native reference identity or out-of-range face display indices instead of fabricating a topology selection",()=>{
  const reply=raw("face");reply.members[0].items[0].indices=[0,1,3];
  expect(readBlueprintVisualPayload(reply,()=>undefined)).toBeUndefined();
  const valid=raw("face");valid.members[0].items[0].topologyId="";
  expect(readBlueprintVisualPayload(valid,()=>undefined)).toBeUndefined();
});
it("shows a selected original edge even when linked to a native feature, and the per-node eye hides it",async()=>{
  const selection:BlueprintGraph={...graph,nodes:[...graph.nodes,n("select","brep.select_edges"),n("feature","solid.fillet_edges_exact")],wires:[...graph.wires,
    {id:"sel",from_node:"parts",from_pin:"edges",to_node:"select",to_pin:"edges"},
    {id:"edit",from_node:"select",from_pin:"edges",to_node:"feature",to_pin:"edges"},
  ]};
  selection.nodes[1]={...selection.nodes[1],preview:false};
  selection.nodes[3]={...selection.nodes[3],preview:false};
  const evaluate=createExactBlueprintEvaluatorV2({catalog:async()=>JSON.stringify({"solid.box":["geometry"],"solid.fillet_edges_exact":["geometry"]}),evaluate:async input=>{
    const q=JSON.parse(input);expect(q.outputs.map((p:{node:string;port:string})=>[p.node,p.port])).toEqual([["select","edges"]]);
    return JSON.stringify({ok:true,views:[{entityId:q.outputs[0].body,display:raw("edge")}]});
  }});
  expect((await evaluate(selection)).blueprintVisuals).toMatchObject([{node:"select",port:"edges",kind:"topology",topologyKind:"edge"}]);
  const hidden={...selection,nodes:selection.nodes.map(n=>n.id==="select"?{...n,preview:false}:n)};
  expect(await evaluate(hidden)).toMatchObject({meshes:[],curves:[],diagnostics:[],exactBlueprint:{complete:true,pins:[]}});
});
