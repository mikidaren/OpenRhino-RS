import {expect,it} from "vitest";
import {Group,LineSegments,Mesh,Raycaster,Scene,Vector3} from "three";
import {readBlueprintVisualPayload,blueprintVisualPositionCount} from "./blueprintVisualReceipt";
import {buildBlueprintVisual,syncBlueprintVisualOverlay} from "../../viewport/blueprintVisualOverlay";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
import {prepareExactBlueprintBakeV2} from "./exactBlueprintBakeV2";
import type {BlueprintGraph} from "../../types/blueprint";

const points=[{x:500000,y:600000,z:4},{x:500002,y:600000,z:4},{x:500002,y:600002,z:3.5},{x:500000,y:600002,z:4}];
const raw=()=>({kind:"blueprint_mesh",status:"ready",points,triangles:[[0,1,2],[0,2,3]],edges:[[0,1],[1,2],[2,3],[0,3]]});
it("anchors the indexed panel at its world coordinates without creating CAD or pickable objects",()=>{
  const v=readBlueprintVisualPayload(raw(),()=>undefined)!;
  expect(v.kind).toBe("mesh");expect(blueprintVisualPositionCount(v)).toBe(18);
  const group=buildBlueprintVisual({...v,node:"roof",port:"display",id:"preview"});
  expect(group.position.toArray()).toEqual([500000,600000,4]);
  const mesh=group.children[0] as Mesh;const edges=group.children[1] as LineSegments;
  expect(mesh).toBeInstanceOf(Mesh);expect(edges).toBeInstanceOf(LineSegments);
  expect(Array.from(mesh.geometry.index!.array)).toEqual([0,1,2,0,2,3]);
  expect(Array.from(edges.geometry.index!.array)).toEqual([0,1,1,2,2,3,0,3]);
  expect(Array.from(mesh.geometry.attributes.position.array)).toEqual([0,0,0,2,0,0,2,2,-0.5,0,2,0]);
  group.updateMatrixWorld(true);
  expect(new Raycaster(new Vector3(500001,600001,10),new Vector3(0,0,-1)).intersectObject(group,true)).toEqual([]);
  const scene=new Scene(),model=new Group();scene.add(model);syncBlueprintVisualOverlay(scene,[{...v,node:"roof",port:"display",id:"preview"}]);
  expect(model.children).toHaveLength(0);syncBlueprintVisualOverlay(scene,[]);expect(scene.getObjectByName("TomoBlueprintReadOnlyVisuals")).toBeUndefined();
});
it("rejects malformed or nonfinite topology instead of inventing geometry",()=>{
  expect(readBlueprintVisualPayload({...raw(),triangles:[[0,1,4]]},()=>undefined)).toBeUndefined();
  expect(readBlueprintVisualPayload({...raw(),triangles:[[0,1,1]]},()=>undefined)).toBeUndefined();
  expect(readBlueprintVisualPayload({...raw(),edges:[[0,3.5]]},()=>undefined)).toBeUndefined();
});
it("mesh visual sink has no body output or Bake target and honors hidden eye",async()=>{
  const graph:BlueprintGraph={version:"1",name:"Mesh preview",description:"",nodes:[{id:"mesh",kind:"physics.mesh_display",position:[0,0],params:{}}],wires:[]};
  const evaluate=createExactBlueprintEvaluatorV2({catalog:async()=>"{}",evaluate:async input=>{
    const q=JSON.parse(input);expect(q.outputs.map((p:{node:string;port:string})=>[p.node,p.port])).toEqual([["mesh","display"]]);
    return JSON.stringify({ok:true,views:[{entityId:q.outputs[0].body,display:raw()}]});
  }});
  const result=await evaluate(graph);
  expect(result.meshes).toEqual([]);expect(result.blueprintVisuals?.[0].kind).toBe("mesh");
  expect(result.exactBlueprint?.pins).toEqual([]);
  const receipt={...result.exactBlueprint!,graph,evaluationRevision:1};
  expect(prepareExactBlueprintBakeV2(receipt,receipt,{kind:"all"},{documentId:"d",revision:0},()=>"not-a-body")).toEqual({kind:"rejected",reason:"empty"});
  expect((await evaluate({...graph,nodes:graph.nodes.map(n=>({...n,preview:false}))})).blueprintVisuals).toBeUndefined();
});
