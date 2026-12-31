import {expect,it,vi} from "vitest";
import {applyLayerHierarchyV2,nativeLayerHierarchyV2,planLayerHierarchyV2} from "./exactLayerHierarchyV2";
import type {ExactDocumentGraphV2,ExactDocumentLayerV2} from "./exactDocumentEditV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

const layer=(id:string,name:string,parent:string|null=null):ExactDocumentLayerV2=>({
  id,name,parent,material:null,color:[21,34,55,0],plot_color:[1,2,3,4],plot_weight_mm:.3,expanded:true,visible:true,locked:false});
const graph:ExactDocumentGraphV2={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[
  layer("a","Default"),layer("b","Building"),layer("c","Walls","b"),layer("d","Roof")],materials:[],groups:[],definitions:[],objects:[],instances:[],definitionViews:[]};
const rows=[...graph.layers.map(l=>({name:l.name,color:[21,34,55] as const,visible:true,locked:false,count:l.name==="Walls"?2:0})),
  {name:"Layer 01",color:[10,20,30] as const,visible:false,locked:true,count:0},
  {name:"Legacy objects",color:[10,20,30] as const,visible:true,locked:false,count:1}];
const mint=()=>"new-id";

it("plans ID-based drag child/root and refuses cycles without altering metadata",()=>{
  const before=JSON.stringify(graph);
  expect(planLayerHierarchyV2(graph,rows,{kind:"reparent",name:"Roof",parent:"Walls"},mint)).toEqual([{kind:"reparent",id:"d",parent:"c"}]);
  expect(planLayerHierarchyV2(graph,rows,{kind:"reparent",name:"Walls",parent:null},mint)).toEqual([{kind:"reparent",id:"c",parent:null}]);
  expect(planLayerHierarchyV2(graph,rows,{kind:"reparent",name:"Building",parent:"Walls"},mint)).toBeUndefined();
  expect(planLayerHierarchyV2(graph,rows,{kind:"reparent",name:"Legacy objects",parent:"Walls"},mint)).toBeUndefined();
  expect(JSON.stringify(graph)).toBe(before);
  expect(nativeLayerHierarchyV2(graph,rows).parents.Walls).toBe("Building");
  expect(nativeLayerHierarchyV2(graph,rows).eligible.has("Legacy objects")).toBe(false);
});

it("promotes an empty real workspace row or creates a sublayer in one native layer batch",async()=>{
  const view={documentId:"d",revision:8,documentGraph:graph} as KernelReadProjectionV2;
  const execute=vi.fn(async()=>({kind:"published" as const,revision:9})), owner={execute}, log=vi.fn();
  await applyLayerHierarchyV2({view:()=>view,owner:()=>owner,mint},rows,{kind:"reparent",name:"Walls",parent:"Layer 01"},log);
  expect(execute).toHaveBeenCalledTimes(1);
  expect(execute).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{kind:"layer",edit:[
    {kind:"create",layer:{...layer("new-id","Layer 01"),color:[10,20,30,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:false,locked:true}},
    {kind:"reparent",id:"c",parent:"new-id"}]}});
  const select=vi.fn();
  await applyLayerHierarchyV2({view:()=>view,owner:()=>owner,mint},rows,{kind:"create",name:"Interior",parent:"Walls",color:[50,60,70]},log,select);
  expect(execute).toHaveBeenLastCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{kind:"layer",edit:[
    {kind:"create",layer:{...layer("new-id","Interior","c"),color:[50,60,70,0],plot_color:[0,0,0,0],plot_weight_mm:0}}]}});
  expect(select).toHaveBeenCalledWith("Interior");
});
