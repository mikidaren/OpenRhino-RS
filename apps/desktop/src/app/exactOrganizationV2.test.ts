import {expect,it,vi} from "vitest";
import {useExactOrganizationV2} from "./exactOrganizationV2";
import {resolveCommandInput} from "../rhino/commands";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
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
 let selectionReader:()=>readonly string[]|undefined=()=>selected;
 const tool=useExactOrganizationV2({startPencil:vi.fn(),view:()=>view,owner:()=>owner,selection:()=>selectionReader(),hasSubSelection:()=>false,
   sessionState:()=>session,present:s=>{session=s},clear,report,
   readLayer:()=>"Default",layerExists:()=>true,readPlane:()=>WORLD_TOP_CPLANE,readUnits:()=>"m",
   modelAllowed:()=>model,selectionAllowed:()=>selectionAllowed,pickAllowed:()=>pickAllowed});
 return {tool,execute,report,clear,run:(s:string)=>tool.run(resolveCommandInput(s)!),get session(){return session;},
   set model(v:boolean){model=v;},set selectionAllowed(v:boolean){selectionAllowed=v;},set pickAllowed(v:boolean){pickAllowed=v;},
   get view(){return view;},set view(v:KernelReadProjectionV2){view=v;},
   set selected(v:readonly string[]){selected=v;},set selectionReader(v:()=>readonly string[]|undefined){selectionReader=v;}};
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
 a.selectionAllowed=false;await a.run("Lock");await a.run("UnlockSelected");expect(a.execute).toHaveBeenCalledTimes(3);
 a.selectionAllowed=true;await a.run("Block");expect(a.session).toBeNull();expect(a.execute).toHaveBeenCalledTimes(3);
});
it("does not commit a ChangeLayer prompt against a replacement selection",async()=>{
 const a=fixture();await a.run("ChangeLayer");
 const prompt=a.session!;expect(prompt.prompt).toContain("target layer");
 a.selected=["locked"];expect(prompt.exactDocumentText?.("Default")).toBe(true);
 expect(a.session).toBeNull();expect(a.execute).not.toHaveBeenCalled();
 expect(a.report).toHaveBeenLastCalledWith("info","ChangeLayer: selection changed. No state changed.");
});

it("keeps the existing Group post-selection marker under clipping but loses authority outside the model",async()=>{
 const a=fixture();a.selected=[];
 await a.run("Group");
 const session=a.session!;expect(session.options.__selecting).toBe("Yes");
 expect(session.exactTransformPostSelect?.()).toBe(true);
 a.selectionAllowed=false;
 expect(session.exactTransformPostSelect?.()).toBe(true);
 a.model=false;expect(session.exactTransformPostSelect?.()).toBe(false);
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

function clippedMixedFixture(grouped=false,sourceLayer="L"){
 const a=fixture(), base=a.view.documentGraph!;
 if(base.status!=="ready")throw Error("expected current document graph");
 const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
 const body:KernelRenderCacheV2={bodyId:"solid",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]};
 const ids=["solid","sheet","subd","line","point"],object=(id:string)=>({...base.objects[0]!,id:"obj-"+id,entityId:id,name:id,layer:sourceLayer});
 const roots=ids.map(object),mat=[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
 const instance={id:"occurrence",name:"Occurrence",owner:{kind:"model" as const},mode:"normal" as const,layer:sourceLayer,material:null,material_source:"layer" as const,definition:"definition",native_transform:mat,metre_transform:mat};
 const member={...object("definition-body"),owner:{kind:"definition" as const,id:"definition"},mode:"definition_member" as const};
 const definition={id:"definition",name:"One part",description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:"",members:[member.id]};
 const members=[...roots.map(root=>root.id),instance.id];
 const view:KernelReadProjectionV2={...a.view,caches:[body,{...body,bodyId:"sheet",openShell:true,planarSheet:true},{...body,bodyId:"subd",bodyClass:"subd"}],
   curveCaches:[{entityId:"line",representation:"line",placement,positions:[[0,0,0],[1,0,0]]}],pointCaches:[{entityId:"point",point:{x:2,y:2,z:0}}],
   documentGraph:{...base,layers:[layer,{...layer,id:"Other",name:"Other"}],objects:[...roots,member],instances:[instance],definitions:[definition],
     groups:grouped?[{id:"mixed-group",name:"Mixed",members}]:[]}};
 a.view=view;a.selectionAllowed=false;
 const lease={documentId:view.documentId,revision:view.revision},binding=bindKernelViewportV2(view,()=>lease),picks=createExactInteractionSelectionV2();
 let visible=true;
 const bodies=view.caches.map(cache=>binding.resolveBody(cache,()=>visible)!);
 const curve={...lease,kind:"curve" as const,entityId:"line"},point={...lease,kind:"point" as const,entityId:"point"};
 expect(binding.mintCurveAuthority(curve,()=>visible)).toBe(true);expect(binding.mintPointAuthority(point,()=>visible)).toBe(true);
 const select=()=>picks.marquee(view,{bodies,curves:[curve],points:[point],drawingOccurrences:[instance.id]},"replace");
 select();a.selectionReader=()=>resolveExactBatchSelectionV2(picks.get(),binding)?.targets.map(t=>t.id);
 return {a,picks,select,retire:()=>{visible=false;},members};
}
it("groups and ungroups genuinely proven mixed native whole roots while a clipping view is active",async()=>{
 const first=clippedMixedFixture();
 await first.a.run("Group Name=Mixed");
 expect(first.a.execute).toHaveBeenCalledTimes(1);
 expect(first.a.execute).toHaveBeenCalledWith({documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"group",edit:{op:"group",id:expect.any(String),name:"Mixed",members:first.members}}});
 const grouped=clippedMixedFixture(true);
 await grouped.a.run("Ungroup");
 expect(grouped.a.execute).toHaveBeenCalledOnce();
 expect(grouped.a.execute).toHaveBeenCalledWith({documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"group",edit:{op:"ungroup",id:"mixed-group"}}});
});
it("applies a single native Lock, Hide, layer move and isolate edit to the complete mixed root selection under clipping",async()=>{
 for(const [cmd,type,field,value] of [
   ["Lock","set_locked","locked",true],["Hide","set_visibility","visible",false],
   ["ChangeLayer Other","change_layer","layer","Other"]
 ] as const){
   const f=clippedMixedFixture();await f.a.run(cmd);
   expect(f.a.execute).toHaveBeenCalledOnce();
   expect(f.a.execute).toHaveBeenCalledWith({documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"properties",edit:f.members.map(target=>({type,target,[field]:value}))}});
 }
 const current=clippedMixedFixture(false,"Other");await current.a.run("ChangeToCurrentLayer");
 expect(current.a.execute).toHaveBeenCalledWith({documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"properties",edit:current.members.map(target=>({type:"change_layer",target,layer:"L"}))}});
 const f=clippedMixedFixture();await f.a.run("LayIso");
 expect(f.a.execute).toHaveBeenCalledWith({documentId:"doc",revision:10},{type:"document_edit",edit:{kind:"layer",edit:[{kind:"set_visibility",id:"Other",visible:false}]}});
});
it("accepts actual post-selected mixed roots in a clipping view; retired proofs and non-model views cannot authorize edits",async()=>{
 const f=clippedMixedFixture();f.picks.clear();
 await f.a.run("Group Name=Mixed");const session=f.a.session!;
 expect(session.exactTransformPostSelect?.()).toBe(true);f.select();session.exactDocumentFinish?.();
 await vi.waitFor(()=>expect(f.a.execute).toHaveBeenCalledOnce());
 const expired=clippedMixedFixture();expired.retire();await expired.a.run("Group Name=Mixed");
 expect(expired.a.execute).not.toHaveBeenCalled();
 const closed=clippedMixedFixture();closed.a.model=false;await closed.a.run("Hide");
 expect(closed.a.execute).not.toHaveBeenCalled();
 const protectedPick=clippedMixedFixture();await protectedPick.a.run("Block Name=Mixed");await protectedPick.a.run("Explode");
 expect(protectedPick.a.execute).not.toHaveBeenCalled();expect(protectedPick.a.session).toBeNull();
});
