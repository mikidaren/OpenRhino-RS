import {expect,it,vi} from "vitest";
import {useExactOrganizationV2} from "./exactOrganizationV2";
import {resolveCommandInput} from "../rhino/commands";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {InteractiveSessionState} from "../types/blueprint";
vi.mock("react",async actual=>({...await actual<typeof import("react")>(),
  useRef:<T,>(current:T)=>({current}),useMemo:<T,>(get:()=>T)=>get(),useEffect:()=>{}}));
const layer={id:"L",name:"Default",parent:null,visible:true,locked:false,expanded:true,material:null,
  color:[0,0,0,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0};
function fixture(){
 const object=(n:string,mode:"normal"|"hidden"|"locked")=>({id:"obj-"+n,entityId:n,owner:{kind:"model" as const},mode,name:n,
   layer:layer.id,material:null,material_source:"layer" as const});
 const graph={status:"ready" as const,unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[layer],materials:[],
   definitions:[],definitionViews:[],groups:[],instances:[],objects:[object("normal","normal"),object("hidden","hidden"),object("locked","locked")]};
 const view:KernelReadProjectionV2={documentId:"doc",revision:10,caches:[],curveCaches:[],unavailable:[],undoDepth:10,redoDepth:0,documentGraph:graph};
 const report=vi.fn(),clear=vi.fn(),execute=vi.fn(async()=>({kind:"published" as const,revision:11}));
 const owner={execute};let model=true,selectionAllowed=true;
 let session:InteractiveSessionState|null=null,selected:readonly string[]=["normal"];
 const tool=useExactOrganizationV2({view:()=>view,owner:()=>owner,selection:()=>selected,hasSubSelection:()=>false,
   sessionState:()=>session,present:s=>{session=s},clear,report,
   readLayer:()=>"Default",layerExists:()=>true,readPlane:()=>WORLD_TOP_CPLANE,readUnits:()=>"m",
   modelAllowed:()=>model,selectionAllowed:()=>selectionAllowed,pickAllowed:()=>false});
 return {tool,execute,report,clear,run:(s:string)=>tool.run(resolveCommandInput(s)!),get session(){return session;},
   set model(v:boolean){model=v;},set selectionAllowed(v:boolean){selectionAllowed=v;},
   set selected(v:readonly string[]){selected=v;}};
}
it("allows ready native global restore even when clipped/no picks and refuses blueprint",async()=>{
 const a=fixture();a.selectionAllowed=false;
 await a.run("Show");await a.run("UnlockAll");
 expect(a.execute.mock.calls.map(c=>c)).toHaveLength(2);
 expect(a.execute).toHaveBeenNthCalledWith(1,{documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"properties",edit:[{type:"set_visibility",target:"obj-hidden",visible:true}]}});
 expect(a.execute).toHaveBeenNthCalledWith(2,{documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"properties",edit:[{type:"set_locked",target:"obj-locked",locked:false}]}});
 a.model=false;await a.run("Show");expect(a.execute).toHaveBeenCalledTimes(2);
});
it("uses the actual selected native row in a model view and retains a conservative placement boundary",async()=>{
 const a=fixture();
 await a.run("Lock");await a.run("Hide");
 expect(a.execute).toHaveBeenNthCalledWith(1,{documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"properties",edit:[{type:"set_locked",target:"obj-normal",locked:true}]}});
 expect(a.execute).toHaveBeenNthCalledWith(2,{documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"properties",edit:[{type:"set_visibility",target:"obj-normal",visible:false}]}});
 a.selectionAllowed=false;await a.run("Lock");await a.run("UnlockSelected");expect(a.execute).toHaveBeenCalledTimes(2);
 a.selectionAllowed=true;await a.run("Block");expect(a.session).toBeNull();expect(a.execute).toHaveBeenCalledTimes(2);
});
it("does not commit a ChangeLayer prompt against a replacement selection",async()=>{
 const a=fixture();await a.run("ChangeLayer");
 const prompt=a.session!;expect(prompt.prompt).toContain("target layer");
 a.selected=["locked"];expect(prompt.exactDocumentText?.("Default")).toBe(true);
 expect(a.session).toBeNull();expect(a.execute).not.toHaveBeenCalled();
 expect(a.report).toHaveBeenLastCalledWith("info","ChangeLayer: selection changed. No state changed.");
});

it("uses the existing viewport post-selection marker for Group and loses authority if clipping starts",async()=>{
 const a=fixture();a.selected=[];
 await a.run("Group");
 const session=a.session!;expect(session.options.__selecting).toBe("Yes");
 expect(session.exactTransformPostSelect?.()).toBe(true);
 a.selectionAllowed=false;
 expect(session.exactTransformPostSelect?.()).toBe(false);
 a.selected=["normal"];session.exactDocumentFinish?.();
 expect(a.execute).not.toHaveBeenCalled();
});
