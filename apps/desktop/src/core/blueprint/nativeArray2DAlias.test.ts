import {expect,it} from "vitest";
import {exactBlueprintPreviewRequestV2,readExactBlueprintPreviewResultV2} from "./exactBlueprintPreviewV2";
import {prepareExactBlueprintBakeV2,resolveExactBlueprintBakeTargetV2,resolveExactBlueprintBakeSelectionV2} from "./exactBlueprintBakeV2";
const graph={nodes:[{id:"source",kind:"solid.box",preview:false},{id:"array",kind:"list.array_2d"},{id:"g",kind:"output.viewport"},{id:"l",kind:"output.viewport"}],wires:[
  {from_node:"source",from_pin:"geometry",to_node:"array",to_pin:"geometry"},
  {from_node:"array",from_pin:"geometry",to_node:"g",to_pin:"geometry"},
  {from_node:"array",from_pin:"list",to_node:"l",to_pin:"geometry"},
]};
const ports=(k:string)=>k==="solid.box"?["geometry"]:k==="list.array_2d"?["geometry","list"]:[];
const lease={documentId:"project",revision:5};
const project=(_id:string,display:unknown)=>typeof display==="number"?display:undefined;
function plan(){
  const p=exactBlueprintPreviewRequestV2(graph,ports,.001);
  if(!p.ok)throw Error(p.error.message);return p.value;
}
it("requests a single canonical native Array2D group when both ports feed visible sinks",()=>{
  expect(plan().outputs).toEqual([{node:"array",port:"list",body:"blueprint-preview:1"}]);
});
it("uses evaluated merge=true aliases for either sink and one ordered four-body Bake",()=>{
  const request=plan(),body=request.outputs[0].body;
  const members=Array.from({length:4},(_,i)=>body+":item:"+i);
  const r=readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,groups:[{body,members,aliases:["geometry","list"]}],views:members.map((entityId,i)=>({entityId,display:i}))}),request,project);
  expect(r.ok).toBe(true);if(!r.ok)throw Error(r.error.message);
  expect(r.value.items.map(i=>i.display)).toEqual([0,1,2,3]);
  expect(r.value.ready).toEqual([{node:"array",port:"list",memberCount:4,aliases:["geometry","list"]}]);
  const pins=r.value.ready.map(p=>({...p,status:"ready" as const}));
  for(const node of ["g","l"]){expect(resolveExactBlueprintBakeTargetV2(graph,pins,node)).toEqual({kind:"pin",node:"array",port:"list"});}
  const chosen=resolveExactBlueprintBakeSelectionV2(graph,pins,["g","l"])!;
  const receipt={graph,pins,complete:true,evaluationRevision:1};
  expect(prepareExactBlueprintBakeV2(receipt,receipt,chosen,lease,(_n,_p,i)=>"body:"+i)).toMatchObject({kind:"ready",request:{outputs:members.map((_,i)=>({node:"array",port:"list",item:i,body:"body:"+i}))}});
});
it("does not infer an alias when evaluated merge=false; a geometry sink owns nothing while list remains ready",()=>{
  const request=plan(),body=request.outputs[0].body;
  const members=[body+":item:0",body+":item:1"];
  const r=readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,groups:[{body,members}],views:members.map((entityId,i)=>({entityId,display:i}))}),request,project);
  if(!r.ok)throw Error(r.error.message);
  const pins=r.value.ready.map(p=>({...p,status:"ready" as const}));
  expect(resolveExactBlueprintBakeTargetV2(graph,pins,"g")).toBeUndefined();
  expect(resolveExactBlueprintBakeTargetV2(graph,pins,"l")).toEqual({kind:"pin",node:"array",port:"list"});
});
it("accepts a native empty geometry group and a direct duplicate alias response without duplicate displayed members",()=>{
  const request={...plan(),outputs:[{node:"array",port:"geometry",body:"g"},{node:"array",port:"list",body:"l"}]};
  const members=["l:item:0","l:item:1"],views=members.map((entityId,i)=>({entityId,display:i}));
  const split=readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,groups:[{body:"g",members:[]},{body:"l",members}],views}),request,project);
  expect(split.ok&&split.value.ready).toEqual([{node:"array",port:"list",memberCount:2}]);
  const merged=readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,groups:[{body:"l",members,aliases:["geometry","list"]},{body:"g",members:[],aliasOf:"l"}],views}),request,project);
  expect(merged.ok&&merged.value.ready).toEqual([{node:"array",port:"list",memberCount:2,aliases:["geometry","list"]}]);
  expect(merged.ok&&merged.value.items.length).toBe(2);
});
it("rejects conflicting alias ownership instead of preparing two sets of the same native bodies",()=>{
  const request={...plan(),outputs:[{node:"array",port:"geometry",body:"g"},{node:"array",port:"list",body:"l"}]};
  const members=["l:item:0"],views=[{entityId:"l:item:0",display:0},{entityId:"g:item:0",display:0}];
  const result=readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,groups:[
    {body:"l",members,aliases:["geometry","list"]},{body:"g",members:["g:item:0"]},
  ],views}),request,project);
  expect(result.ok).toBe(false);
});
