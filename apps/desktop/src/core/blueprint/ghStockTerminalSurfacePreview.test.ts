import {expect,it} from "vitest";
import {parseGhxString} from "./ghImport";
import {exactBlueprintPreviewRequestV2} from "./exactBlueprintPreviewV2";
import {prepareExactBlueprintBakeV2,resolveExactBlueprintBakeSelectionV2} from "./exactBlueprintBakeV2";

const sphereType="dabc854d-f50e-408a-b001-d043c7de151d";
const surfaceType="deaf8653-5528-4286-807c-3de8b8dad781";
const id=(n:number)=>`dec9023e-608d-4c24-96fc-${String(n).padStart(12,"0")}`;
const f=(name:string,value:string|number)=>`<item name="${name}">${value}</item>`;
const o=(n:number,type:string,name:string,data:string)=>`<chunk name="Object">
  ${f("GUID",type)}<chunk name="Container">${f("Name",name)}${f("InstanceGuid",id(n))}${data}</chunk></chunk>`;
const sphere=o(1,sphereType,"Sphere",`<chunk name="param_output" index="0">${f("InstanceGuid",id(11))}${f("Name","Sphere")}</chunk>`);
const surface=(type=surfaceType,extra="")=>o(2,type,"Surface",f("SourceCount",1)+f("Source",id(11))+extra);
const downstream=o(4,id(99),"Downstream",`<chunk name="param_input">${f("InstanceGuid",id(41))}${f("Name","G")}${f("Source",id(2))}</chunk>`);
const graph=(body:string)=>parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk></Archive>`).graph;
const request=(g:ReturnType<typeof graph>)=>exactBlueprintPreviewRequestV2(g,kind=>kind==="solid.sphere"?["geometry"]:[],0.001);
const authored=(g:ReturnType<typeof graph>)=>g.wires.filter(w=>w.from_node===id(1)&&w.to_node===id(2));

it("exposes a known native Sphere behind a visible terminal stock Surface without rewriting that parameter or its authored edge",()=>{
 const g=graph(sphere+surface()+o(3,id(98),"Other opaque data",f("Value",12)));
 expect(g.nodes.find(n=>n.id===id(2))).toMatchObject({kind:"gh.unmapped",params:{
  gh_opaque_surface_source:{kind:"Bool",value:true},gh_surface_original:{kind:"String",value:expect.stringContaining(id(11))},
 }});
 expect(g.nodes.some(n=>n.id===id(3))).toBe(true);
 expect(authored(g)).toHaveLength(1);
 expect(authored(g)[0]).toMatchObject({from_pin:"geometry",to_pin:"surface"});
 const sink=g.nodes.find(n=>n.kind==="output.viewport")!;
 expect(g.wires).toContainEqual(expect.objectContaining({from_node:id(1),from_pin:"geometry",to_node:sink.id,to_pin:"geometry"}));
 const planned=request(g);
 expect(planned).toMatchObject({ok:true,value:{outputs:[{node:id(1),port:"geometry"}]}});
 const receipt={graph:g,evaluationRevision:1,complete:true,
  pins:[{node:id(1),port:"geometry",status:"ready" as const,memberCount:2}]};
 for(const selected of [id(1),sink.id]){
   const dest=resolveExactBlueprintBakeSelectionV2(g,receipt.pins,[selected])!;
   const bake=prepareExactBlueprintBakeV2(receipt,receipt,dest,{documentId:"d",revision:0},
     (_node,_port,item)=>`body-${item}`);
   expect(bake).toMatchObject({kind:"ready",request:{outputs:[
    {node:id(1),port:"geometry",item:0},{node:id(1),port:"geometry",item:1},
   ]}});
 }
});

it.each([
 ["private GUID with the same label",sphere+surface(id(91))],
 ["hidden stock parameter",sphere+surface(surfaceType,f("Hidden","True"))],
 ["real downstream consumer",sphere+surface()+downstream],
 ["unverified upstream component", o(1,id(97),"Unsupported",`<chunk name="param_output">${f("InstanceGuid",id(11))}${f("Name","Surface")}</chunk>`)+surface()],
])("does not grant a preview sink to %s",(_label,input)=>{
 const g=graph(input);
 expect(g.nodes.find(n=>n.id===id(2))).toMatchObject({kind:"gh.unmapped"});
 expect(g.nodes.find(n=>n.id===id(2))?.params.gh_opaque_surface_source).toBeUndefined();
 expect(authored(g)).toHaveLength(1);
 expect(g.nodes.some(n=>n.kind==="output.viewport")).toBe(false);
 expect(request(g).ok).toBe(false);
});
