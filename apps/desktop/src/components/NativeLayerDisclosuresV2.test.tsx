import {renderToStaticMarkup} from "react-dom/server";
import {expect,it} from "vitest";
import {NativeDocumentInspectorV2} from "./NativeDocumentInspectorV2";
import {Native3dmGraphPanelV2} from "./Native3dmGraphPanelV2";
import {NativeWallParametersPanelV2} from "./NativeWallParametersPanelV2";
import type {ExactDocumentGraphV2} from "../app/exactDocumentEditV2";
import type {BlueprintGraph} from "../types/blueprint";

const graph:ExactDocumentGraphV2={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],
  layers:[{id:"Default",name:"Default",parent:null,material:null,color:[50,60,70,0],plot_color:[0,0,0,0],plot_weight_mm:0,expanded:true,visible:true,locked:false}],
  materials:[],groups:[],definitions:[],instances:[],objects:[],definitionViews:[]};
const blueprint:BlueprintGraph={name:"Untitled",version:"1",description:"",nodes:[],wires:[]};
const scope={active:()=>undefined,current:()=>undefined};
const wall=(nativeGraph:ExactDocumentGraphV2,b=blueprint)=>renderToStaticMarkup(<NativeWallParametersPanelV2 nativeGraph={nativeGraph} blueprint={b} changeBlueprint={()=>{}} scope={scope} zh={false}/>);
it("keeps the ordinary layer-only document free of empty native disclosures after adding a layer",()=>{
  const added={...graph,layers:[...graph.layers,{...graph.layers[0],id:"New",name:"Layer 06"}]};
  expect(renderToStaticMarkup(<Native3dmGraphPanelV2 graph={added} zh={false}/>)).toBe("");
  expect(wall(added)).toBe("");
});
it("retains actual native relationships and saved wall controls",()=>{
  const grouped={...graph,groups:[{id:"g",name:"Building",members:[]}]};
  expect(renderToStaticMarkup(<Native3dmGraphPanelV2 graph={grouped} zh={false}/>)).toContain("Building");
  const bound={...blueprint,nativeWallControls:[{definition:"d",object:"o",body:"b",negative_face:"n",positive_face:"p",axis:"x" as const,center_local_mm:0}]};
  expect(wall(graph,bound)).toContain("Native parameter links");
});

const inspector=(dockTab:string,nativeGraph:ExactDocumentGraphV2,b=blueprint,zh=false)=>renderToStaticMarkup(<NativeDocumentInspectorV2 dockTab={dockTab} nativeGraph={nativeGraph} blueprint={b} changeBlueprint={()=>{}} scope={scope} zh={zh}/>);
it("routes populated native graph disclosures away from Layers, states, materials and shortcuts",()=>{
  const color=[0,0,0,0] as const;
  const material:ExactDocumentGraphV2["materials"][number]={id:"m",name:"Concrete",plugin_id:null,render_material_id:null,ambient:color,diffuse:color,emission:color,specular:color,reflection:color,transparent:color,
    ior:1,reflectivity:0,shine:0,transparency:0,reflection_glossiness:0,refraction_glossiness:0,fresnel_ior:1,shareable:true,disable_lighting:false,fresnel:false,use_texture_alpha:false};
  const materialOnly:ExactDocumentGraphV2={...graph,materials:[material]};
  const grouped:ExactDocumentGraphV2={...graph,groups:[{id:"g",name:"Building",members:[]}]};
  // Regression: the previously inlined graph emitted a 0-instance header when a group existed.
  expect(renderToStaticMarkup(<Native3dmGraphPanelV2 graph={grouped} zh={false}/>)).toContain("0 instances");
  for(const tab of ["layers","layerStates","materials","shortcuts","tomoai","assets"]){
    expect(inspector(tab,grouped)).toBe("");
    expect(inspector(tab,materialOnly)).toBe("");
    expect(inspector(tab,grouped,blueprint,true)).toBe("");
  }
  expect(inspector("properties",grouped)).toContain("Building");
  expect(inspector("properties",materialOnly)).toContain("Concrete");
  expect(inspector("properties",grouped,blueprint,true)).toContain("Rhino 原生文档 · 0 实例");
});
it("keeps real block instances and wall bindings accessible in Properties but out of Layers",()=>{
  const transform:ExactDocumentGraphV2["instances"][number]["native_transform"]=[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
  const block:ExactDocumentGraphV2={...graph,definitions:[{id:"d",name:"Wall Block",description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:"",members:["o"]}],
    instances:[{id:"i",name:"Wall occurrence",owner:{kind:"model"},mode:"normal",definition:"d",native_transform:transform,metre_transform:transform,layer:"Default",material:null,material_source:"layer"}],
    objects:[{id:"o",name:"Wall member",owner:{kind:"definition",id:"d"},mode:"definition_member",entityId:"b",layer:"Default",material:null,material_source:"layer"}]};
  const bound:BlueprintGraph={...blueprint,nativeWallControls:[{definition:"d",object:"o",body:"b",negative_face:"n",positive_face:"p",axis:"x",center_local_mm:0}]};
  expect(inspector("layers",block,bound)).toBe("");
  expect(inspector("properties",block,bound)).toContain("1 instances");
  expect(inspector("properties",block,bound)).toContain("Wall occurrence");
  expect(inspector("properties",block,bound)).toContain("Native parameter links");
});
