import {expect,it,vi} from "vitest";
import {curveLayerMaterialRoute,nativeBrushHits,planNativePaintEdit,enqueueNativeBrushPaint} from "./nativeMaterials";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactDocumentGraphV2,ExactDocumentEditCommandV2} from "./exactDocumentEditV2";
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

it("builds one native face batch or one whole-object paint plus override clear, without shared definition edits",async()=>{
  const objId="12c0cd9e-1f12-4e65-963d-be0473b700cd",otherId="12c0cd9e-1f12-4e65-963d-be0473b700ce";
  const obj={id:objId,entityId:"body",name:"",owner:{kind:"model" as const},layer:id,mode:"normal" as const,material:null,material_source:"layer" as const};
  const cache={bodyId:"body",placement:axes,positions:[[0,0,0],[1,0,0],[0,1,0]] as const,
    normals:[[0,0,1],[0,0,1],[0,0,1]] as const,indices:[0,1,2,0,2,1],triangleFaceIds:["faceA","faceB"],edges:[],edgeSegmentIds:[]};
  const start:KernelReadProjectionV2={...view,caches:[cache,{...cache,bodyId:"definition-part"}],
    documentGraph:{...graph,objects:[obj,{...obj,id:otherId,entityId:"definition-part",owner:{kind:"definition",id:parent}}]}};
  const a={...lease,bodyId:"body",kind:"face" as const,id:"faceA"},b={...a,id:"faceB"};
  const picked=[a,b,a,{...a,bodyId:"definition-part"},{...a,revision:2},{...a,id:"missing"},{...a,kind:"edge" as const}];
  const brush={name:"Brick",color:"#ab1234",materialId:"default" as const};
  const faces=planNativePaintEdit(start,brush,nativeBrushHits(start,picked,false))!;
  expect(faces.targets).toEqual([{kind:"face",id:objId,face:"faceA"},{kind:"face",id:objId,face:"faceB"}]);
  expect(faces.attach).toBeUndefined();
  const whole=planNativePaintEdit(start,brush,nativeBrushHits(start,picked,true),false,undefined,[],true)!;
  expect(whole.targets).toEqual([{kind:"object",id:objId},{kind:"clear_faces",id:objId}]);
  expect(whole.material).toMatchObject({name:"Brick",diffuse:[171,18,52,0]});
  expect(whole.attach).toBeUndefined();
  let live=start,active=true;
  const execute=vi.fn(async(l:{documentId:string;revision:number},_command:ExactDocumentEditCommandV2)=>{
    expect(l.revision).toBe(live.revision);
    live={...live,revision:live.revision+1};
    return {kind:"published" as const,revision:live.revision};
  });
  const host={view:()=>live,owner:()=>({execute})},report=vi.fn();
  const state={brush,documentId:start.documentId,tail:Promise.resolve(),revisions:new Map<number,number>()};
  const paint=(p:typeof a)=>enqueueNativeBrushPaint(state,host,[p],false,()=>active,report,false);
  const one=paint(a),two=paint(b);await Promise.all([one,two]);
  expect(execute.mock.calls.map(([l,c])=>[l.revision,(c.edit.edit as typeof faces).targets])).toEqual([
    [3,[{kind:"face",id:objId,face:"faceA"}]],[4,[{kind:"face",id:objId,face:"faceB"}]]
  ]);
  live={...live,revision:7};await paint(a);expect(execute).toHaveBeenCalledTimes(2);
  active=false;await paint({...a,revision:7});expect(execute).toHaveBeenCalledTimes(2);
  expect(report).not.toHaveBeenCalled();
});
