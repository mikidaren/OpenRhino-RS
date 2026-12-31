import {renderToStaticMarkup} from "react-dom/server";
import {expect,it} from "vitest";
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
