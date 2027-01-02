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
 let view:KernelReadProjectionV2={documentId:"doc",revision:10,caches:[],curveCaches:[],unavailable:[],undoDepth:10,redoDepth:0,documentGraph:graph};
 const report=vi.fn(),clear=vi.fn(),execute=vi.fn(async()=>({kind:"published" as const,revision:11}));
 const owner={execute};let model=true,selectionAllowed=true,pickAllowed=false;
 let session:InteractiveSessionState|null=null,selected:readonly string[]=["normal"];
 const tool=useExactOrganizationV2({startPencil:vi.fn(),view:()=>view,owner:()=>owner,selection:()=>selected,hasSubSelection:()=>false,
   sessionState:()=>session,present:s=>{session=s},clear,report,
   readLayer:()=>"Default",layerExists:()=>true,readPlane:()=>WORLD_TOP_CPLANE,readUnits:()=>"m",
   modelAllowed:()=>model,selectionAllowed:()=>selectionAllowed,pickAllowed:()=>pickAllowed});
 return {tool,execute,report,clear,run:(s:string)=>tool.run(resolveCommandInput(s)!),get session(){return session;},
   set model(v:boolean){model=v;},set selectionAllowed(v:boolean){selectionAllowed=v;},set pickAllowed(v:boolean){pickAllowed=v;},
   get view(){return view;},set view(v:KernelReadProjectionV2){view=v;},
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

it("routes the Block base point immediately to one native command including atomic loose root binding",async()=>{
 const a=fixture();a.pickAllowed=true;
 await a.run("Block Name=Door");
 expect(a.session!.exactDocumentText?.("2,3,4")).toBe(true);
 await vi.waitFor(()=>expect(a.session).toBeNull());
 expect(a.execute).toHaveBeenCalledTimes(1);
 expect(a.execute).toHaveBeenCalledWith({documentId:"doc",revision:10},{type:"document_edit",edit:{
   kind:"block",edit:{operation:"define_at_base_with_initial_instance",definition:expect.objectContaining({name:"Door",members:["obj-normal"]}),
     model_objects:["obj-normal"],instance:expect.objectContaining({layer:"L",owner:{kind:"model"},mode:"normal"})}}});

 const b=fixture();b.pickAllowed=true;
 // The loose root now acquires a real authored row in the same Block transaction.
 b.view={documentId:"loose",revision:10,caches:[{bodyId:"normal"}],curveCaches:[],unavailable:[],undoDepth:10,redoDepth:0} as unknown as KernelReadProjectionV2;
 await b.run("Block Name=Door");
 expect(b.session!.exactDocumentText?.("0,0,0")).toBe(true);
 await vi.waitFor(()=>expect(b.session).toBeNull());
 expect(b.execute).toHaveBeenCalledTimes(1);
 expect(b.execute).toHaveBeenCalledWith({documentId:"loose",revision:10},{type:"document_edit",edit:{
   kind:"bind_and_block",edit:{initialize:expect.objectContaining({name:"Default"}),
     attachments:[expect.objectContaining({geometry:{kind:"session_entity",id:"normal"}})],
     block:{operation:"define_with_initial_instance",definition:expect.objectContaining({name:"Door"}),
       model_objects:[expect.any(String)],instance:expect.objectContaining({owner:{kind:"model"},mode:"normal"})}}}});
 expect(b.report).toHaveBeenLastCalledWith("result",expect.stringContaining("one Undo step"));
});

it("routes LayIso and LayUniso to authored layer edits, preserving prior hidden layers",async()=>{
 const a=fixture(),old=a.view.documentGraph!;
 if(old.status!=="ready")throw Error("graph");
 const parent={...layer,id:"P",name:"Building"},wall={...layer,id:"L",name:"Walls",parent:"P"},
   slab={...layer,id:"S",name:"Slabs",parent:"P"},hidden={...layer,id:"H",name:"Hidden",parent:"P",visible:false};
 const initial={...old,layers:[parent,wall,slab,hidden]};a.view={...a.view,documentGraph:initial};
 const isolated={...initial,layers:[parent,wall,{...slab,visible:false},hidden]};
 a.execute.mockImplementationOnce(async()=>{a.view={...a.view,revision:11,documentGraph:isolated};return {kind:"published",revision:11};});
 await a.run("LayIso");
 expect(a.execute).toHaveBeenNthCalledWith(1,{documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"layer",edit:[{kind:"set_visibility",id:"S",visible:false}]}});
 a.execute.mockImplementationOnce(async()=>{a.view={...a.view,revision:12,documentGraph:initial};return {kind:"published",revision:12};});
 await a.run("LayUniso");
 expect(a.execute).toHaveBeenNthCalledWith(2,{documentId:"doc",revision:11},{type:"document_edit",edit:{kind:"layer",edit:[{kind:"set_visibility",id:"S",visible:true}]}});
});

it("routes ordinary Explode before and after selection to direct block or group edits",async()=>{
 const a=fixture(), graph=a.view.documentGraph!;
 if(graph.status!=="ready")throw Error("graph");
 const base=graph.objects[0], member={...base,id:"member",owner:{kind:"definition" as const,id:"def"},mode:"definition_member" as const};
 const mat=[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
 const root={id:"root",name:"root",owner:{kind:"model" as const},mode:"normal" as const,layer:"L",material:null,material_source:"layer" as const,definition:"def",native_transform:mat,metre_transform:mat};
 const nested={...root,id:"nested",owner:{kind:"definition" as const,id:"def"},mode:"definition_member" as const,definition:"child"};
 const def={id:"def",name:"def",description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:"",members:["member","nested"]};
 a.view={...a.view,documentGraph:{...graph,objects:[...graph.objects,member],instances:[root,nested],definitions:[def,{...def,id:"child",members:[]}]}};
 a.selected=["root"];expect(a.tool.hasExplodableOrganization()).toBe(true);
 await a.run("Explode");
 expect(a.execute).toHaveBeenCalledWith({documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"block",edit:{operation:"explode_level",root:"root",outputs:[
    {source_member:"member",object_id:expect.any(String),entity_id:expect.any(String)},
    {source_member:"nested",object_id:expect.any(String),entity_id:null}
 ]}}});
 a.selected=[];await a.run("Explode");expect(a.session?.options.__selecting).toBe("Yes");
 a.selected=["root"];a.session?.exactDocumentFinish?.();await vi.waitFor(()=>expect(a.execute).toHaveBeenCalledTimes(2));
 a.view={...a.view,documentGraph:{...graph,groups:[{id:"g",name:"Group",members:["obj-normal","obj-hidden"]}]}};
 a.selected=["normal","hidden"];expect(a.tool.hasExplodableOrganization()).toBe(true);await a.run("Explode");
 expect(a.execute).toHaveBeenLastCalledWith({documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"group",edit:{op:"ungroup",id:"g"}}});
});
