import {describe,it,expect,vi} from "vitest";
import {createBlankNativeLayerV2} from "./blankNativeLayerV2";
import type {ExactDocumentEditHostV2,ExactDocumentGraphV2} from "./exactDocumentEditV2";
import {readKernelDocumentGraphV2} from "./kernelDocumentGraphV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
type Execute=NonNullable<ReturnType<ExactDocumentEditHostV2["owner"]>>["execute"];
const add=(name:string)=>({kind:"add" as const,name,color:[1,12,23] as const});
const r0=():KernelReadProjectionV2=>({documentId:"native",revision:0,undoDepth:0,redoDepth:0,caches:[],unavailable:[]});
function setup(){
  let session={},revision=0,epoch={},eligible=true,active=false,view:KernelReadProjectionV2|undefined,graph:ExactDocumentGraphV2|undefined;
  let trigger!:()=>void;const ready=new Promise<void>(f=>{trigger=f;});const log=vi.fn(),select=vi.fn();const edits:string[]=[];
  const execute:Execute=async(lease,command)=>{
    if(!view||lease.documentId!==view.documentId||lease.revision!==view.revision)return {kind:"rejected",code:"stale"};
    const e=command.edit;edits.push(e.kind);
    let layers:unknown[];
    if(e.kind==="initialize")layers=[e.edit];
    else if(e.kind==="bind_and_color_layer"){
      const value=e.edit as {provision:ExactDocumentGraphV2["layers"][number];new_layer:ExactDocumentGraphV2["layers"][number]|null;id:string;color:[number,number,number];attachments:unknown[]};
      if(graph||!value.provision||value.attachments.length)return {kind:"rejected",code:"unexpectedBindings"};
      layers=[value.provision,...(value.new_layer?[value.new_layer]:[])].map(row=>row.id===value.id?{...row,color:[...value.color,0]}:row);
    }
    else if(e.kind==="layer"&&graph&&Array.isArray(e.edit)&&e.edit.length===1&&e.edit[0]?.kind==="create")layers=[...graph.layers,e.edit[0].layer];
    else return {kind:"rejected",code:"unexpectedFixtureEdit"};
    const read=readKernelDocumentGraphV2({status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers,objects:[],instances:[],materials:[],groups:[],definitions:[],definitionViews:[]});
    if(read?.status!=="ready"||read.definitionViews.length)return {kind:"rejected",code:"invalidFixtureGraph"};
    graph={...read,definitionViews:[]};
    view={...view,documentGraph:graph,revision:lease.revision+1};return {kind:"published",revision:view.revision};
  };
  const o={documentId:"native",controller:{execute}},gate=createBlankNativeLayerV2<typeof o>();
  const p:Parameters<typeof gate.tryAdd>[0]={session:()=>session,workspaceRevision:()=>revision,eligibleBlank:()=>eligible,
    active:()=>active?o:undefined,epoch:()=>epoch,view:()=>view,
    async ensure(allowed,fresh){await ready;if(!allowed()||fresh.epoch!==epoch||!fresh.claim(o))return;active=true;view=r0();return allowed()?o:undefined;},
    log,select};
  return {gate,p,edits,log,select,ready:trigger,view:()=>view,nonempty:()=>{eligible=false;},replace:()=>{session={};epoch={};},
    history:()=>revision++,existing:()=>{active=true;view=r0();},pendingOther:()=>{active=true;},replaceEpoch:()=>{epoch={};}};
}
describe("first native layer on a vacant Rhino document",()=>{
  it("claims the same r0 before original native initialize + create; color, UUID and current are read back (no shell edit)",async()=>{
    const f=setup();expect(f.gate.tryAdd(f.p,add("Grid"))).toBe(true);expect(f.edits).toEqual([]);expect(f.select).not.toHaveBeenCalled();
    f.ready();await f.gate.settled();expect(f.edits).toEqual(["initialize","layer"]);
    const g=f.view()?.documentGraph;expect(g?.status==="ready"&&g.layers[1]).toMatchObject({name:"Grid",color:[1,12,23,0]});
    expect(g?.status==="ready"&&g.layers[1].id).toMatch(/^[a-f\d-]{36}$/);expect(f.select.mock.calls).toEqual([["Grid"]]);
  });
  it("queues rapid add intents in order without minting duplicate documents",async()=>{
    const f=setup();for(const n of ["Grid","Walls","Slabs","Roof"])expect(f.gate.tryAdd(f.p,add(n))).toBe(true);
    f.ready();await f.gate.settled();expect(f.edits).toEqual(["initialize","layer","layer","layer","layer"]);
    expect(f.select.mock.calls.map(a=>a[0])).toEqual(["Grid","Walls","Slabs","Roof"]);
  });
  it.each(["replace","history","replaceEpoch","nonempty"] as const)("a changed %s before claim cannot create or recapture any owner",async k=>{
    const f=setup();f.gate.tryAdd(f.p,add("Grid"));f[k]();f.ready();await f.gate.settled();expect(f.edits).toEqual([]);expect(f.select).not.toHaveBeenCalled();
  });
  it("preserves ordinary routes for already native and authored legacy projects; never creates a shell layer over a pending exact owner",()=>{
    const a=setup();a.existing();expect(a.gate.tryAdd(a.p,add("Grid"))).toBe(false);
    const b=setup();b.nonempty();expect(b.gate.tryAdd(b.p,add("Grid"))).toBe(false);
    const p=setup();p.pendingOther();expect(p.gate.tryAdd(p.p,add("Grid"))).toBe(true);expect(p.edits).toEqual([]);
  });
  it("choosing the Default color on an empty native canvas creates one authoritative graph, without changing current layer",async()=>{
    const f=setup();
    expect(f.gate.tryAdd(f.p,{kind:"color",name:"Default",color:[34,99,195]})).toBe(true);
    expect(f.edits).toEqual([]);f.ready();await f.gate.settled();
    expect(f.edits).toEqual(["bind_and_color_layer"]);
    const graph=f.view()?.documentGraph;
    expect(graph?.status==="ready"&&graph.layers).toEqual([expect.objectContaining({name:"Default",color:[34,99,195,0]})]);
    expect(f.select).not.toHaveBeenCalled();
    expect(f.log).toHaveBeenCalledWith("result","Updated the exact document layer.");
  });
  it("choosing an actual named template on a new empty canvas preserves Default and current layer",async()=>{
    const f=setup();
    expect(f.gate.tryAdd(f.p,{kind:"color",name:"Layer 01",color:[34,99,195],shell:{visible:true,locked:false}})).toBe(true);
    f.ready();await f.gate.settled();
    expect(f.edits).toEqual(["bind_and_color_layer"]);
    const g=f.view()?.documentGraph;
    expect(g?.status==="ready"&&g.layers).toEqual([expect.objectContaining({name:"Default"}),
      expect.objectContaining({name:"Layer 01",color:[34,99,195,0]})]);
    expect(f.select).not.toHaveBeenCalled();
  });
  it("does not turn a missing named color/visibility action into a new native document",()=>{
    const f=setup();expect(f.gate.tryAdd(f.p,{kind:"color",name:"Grid",color:[5,6,7]})).toBe(false);expect(f.edits).toEqual([]);
  });
});
