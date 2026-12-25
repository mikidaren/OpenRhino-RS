import {expect,it,vi} from "vitest";
import {curveLayerMaterialRoute} from "./nativeMaterials";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactDocumentGraphV2} from "./exactDocumentEditV2";
const lease={documentId:"native",revision:3},id="12c0cd9e-1f12-4e65-963d-be0473b700cc",parent="9f30cb39-d89a-46e3-b824-6605c3b54be3";
const row:ExactDocumentGraphV2["layers"][number]={id,name:"QA Walls",parent:null,color:[135,150,110,0],material:null,plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true};
const graph:ExactDocumentGraphV2={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[row],objects:[],groups:[],materials:[],definitions:[],instances:[],definitionViews:[]};
const axes={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const view:KernelReadProjectionV2={...lease,caches:[],curveCaches:[{entityId:"source",representation:"line",placement:axes,positions:[[0,0,0],[2,3,4]]}],
  undoDepth:3,redoDepth:0,unavailable:[],documentGraph:graph};
function fixture(start:KernelReadProjectionV2=view){
  let published=start,ordinary=false,rev=3;
  const execute=vi.fn(async()=>({kind:"published" as const,revision:4}));
  const initial={documentId:lease.documentId,binding:{current:()=>({...lease,revision:rev})},controller:{execute}};
  let owner:typeof initial|undefined=initial;
  return {route:()=>curveLayerMaterialRoute(start,()=>published,()=>owner,()=>ordinary),execute,
    ordinary:()=>{ordinary=true;},newOwner:()=>{owner={...initial};},rev:()=>rev++,view:()=>{published={...start};},detach:()=>{owner=undefined;}};
}
it("paints only the UUID of the already authored layer; the loose source gets neither attributes nor an attachment",async()=>{
  const f=fixture(),r=f.route()!,brush={name:"Terracotta",color:"#b45c46",materialId:"default" as const};
  expect([...r.layerIds]).toEqual([id]);expect(await r.paint(id,brush)).toMatchObject({kind:"published"});
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute).toHaveBeenCalledWith(lease,{type:"document_edit",edit:{kind:"paint",edit:{
    targets:[{kind:"layer",id}],material:expect.objectContaining({id:expect.stringMatching(/^[a-f0-9-]{36}$/),name:"Terracotta",diffuse:[180,92,70,0]})}}});
  expect(graph.objects).toHaveLength(0);
});
it.each(["ordinary","newOwner","view","rev","detach"] as const)("a stale %s cannot paint from a prior panel render",async change=>{
  const f=fixture(),r=f.route()!;f[change]();
  expect(await r.paint(id,null)).toMatchObject({kind:"rejected"});expect(f.execute).not.toHaveBeenCalled();
});
it("a caption, synthetic Default, or absent selection is never a layer target",async()=>{
  const f=fixture(),r=f.route()!;
  for(const bad of [undefined,"default","QA Walls","source","bad-uuid"])expect(await r.paint(bad,null)).toMatchObject({kind:"rejected"});
  expect(f.execute).not.toHaveBeenCalled();
});
it("requires the curve-only committed native graph; no fallback graph or object paint",()=>{
  for(const changed of [{documentGraph:undefined},{documentGraph:{status:"unavailable" as const,code:"unsupported"}},
    {curveCaches:[]},{documentGraph:{...graph,layers:[]}},{documentGraph:{...graph,layers:[{...row,id:"default"}]}},
    {documentGraph:{...graph,layers:[{...row,locked:true}]}},{documentGraph:{...graph,layers:[{...row,parent},{...row,id:parent,visible:false}]}}])
    expect(fixture({...view,...changed}).route()).toBeUndefined();
  const f=fixture();f.ordinary();expect(f.route()).toBeUndefined();
});
