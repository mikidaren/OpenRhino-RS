import {describe,it,expect} from "vitest";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2,type ExactBooleanReplacementCommandV2} from "./exactAuthoringV2";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactEdgeFeatureBatchV2} from "./exactSolidFeatureV2";
import {isSolidBatchCommandV2,type ExactSolidBatchFeatureCommandV2} from "./exactSolidBatchFeatureV2";

const documentId="booleans";
const origin={x:0,y:0,z:0},x_axis={x:1,y:0,z:0},y_axis={x:0,y:1,z:0},normal={x:0,y:0,z:1};
const row=(id:string,dx=0)=>({entityId:id,display:{kind:"body",status:"ready",placement:{origin:{...origin,x:dx},x_axis,y_axis,normal},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]}});
const object=(id:string)=>({id:"uuid-"+id,name:id,entityId:id,owner:{kind:"model"},mode:"normal",layer:"layer",material:null,material_source:"layer"});
const material=(face_bindings:string[][])=>({id:"paint",name:"Paint",face_bindings,plugin_id:null,render_material_id:null,
  ambient:[0,0,0,255],diffuse:[100,80,60,255],emission:[0,0,0,255],specular:[0,0,0,255],reflection:[0,0,0,255],transparent:[0,0,0,255],
  ior:1,reflectivity:0,shine:0,transparency:0,reflection_glossiness:0,refraction_glossiness:0,fresnel_ior:1,shareable:false,disable_lighting:false,fresnel:false,use_texture_alpha:false});
const graph=(ids:string[],groups:{id:string;name:string;members:string[]}[]=[])=>({status:"ready",unitSystem:4,metresPerUnit:1,
  sourceOmissions:[],layers:[{id:"layer",name:"Custom",parent:null,material:null,color:[0,0,0,255],plot_color:[0,0,0,255],
    plot_weight_mm:0,visible:true,locked:false,expanded:false}],materials:[] as ReturnType<typeof material>[],groups,definitions:[],objects:ids.map(object),instances:[],definitionViews:[]});
const topology={preserved:[],created:[],deleted:[],split:[],merged:[]};
type Plan={change:{upserted:string[];removed:string[];document_changed?:boolean;document_upserted?:string[];document_removed?:string[]};
  command:ExactBooleanReplacementCommandV2|ExactEdgeFeatureBatchV2|ExactSolidBatchFeatureCommandV2; oldGraph?:ReturnType<typeof graph>; newGraph?:ReturnType<typeof graph>; altered?:boolean; commitChange?:unknown};
function fixture({change,command,oldGraph,newGraph,altered,commitChange}:Plan){
  const sent:any[]=[],sources=["a","b","c","sentinel"],preview=change.upserted.map(id=>row(id,1));
  let revision=0,lease:ExactAuthoringLeaseV2|undefined,view:KernelReadProjectionV2|undefined,live=true;
  const c=createExactAuthoringV2({documentId,chordTolerance:.001,project:projectKernelReadReplyV2,
    publish(v,l){view=v;lease=l;return true;},
    client:{async send(input){
      const q=JSON.parse(input);sent.push(q);
      const reply=(result:unknown)=>({kind:"reply",output:JSON.stringify({ok:true,protocolVersion:2,documentId,revision,result})} as const);
      if(q.op==="open")return reply({op:"open"});
      if(q.op==="read"){
        const currentGraph=q.previewLease?undefined:revision?newGraph:oldGraph;
        const final=preview.map(r=>altered?row(r.entityId,2):r).concat(sources.filter(id=>!change.removed.includes(id)&&!change.upserted.includes(id)).map(id=>row(id)));
        return reply({op:"read",undoDepth:revision,redoDepth:0,views:q.previewLease?preview:revision?final:sources.map(id=>row(id)),
          ...(currentGraph?{documentGraph:currentGraph}:{})});
      }
      const base_revision=revision;
      let output:unknown;
      if(q.command.type==="preview")output={kind:"preview",change:{...change,topology},lease:{session:"native",owner:q.command.owner,generation:1,base_revision}};
      if(q.command.type==="cancel_preview")output={kind:"preview_cancelled"};
      if(q.command.type==="commit_preview"){revision++;output={kind:"edited",change:commitChange??{...change,topology}};}
      if(!output)throw Error("Unexpected wire call");
      return reply({op:"execute",reply:{revision,base_revision,output}});
    }},
  });
  return {c,sent,lease:()=>lease!,view:()=>view!,expire(){live=false;},
    stage:()=>isSolidBatchCommandV2(command)?c.previewSolidBatchReplacement(lease!,"solid-feature",command,view!,()=>live):command.type==="fillet_edges"||command.type==="chamfer_edges"?c.previewEdgeReplacement(lease!,"edge-feature",command,view!,()=>live):c.previewBooleanReplacement(lease!,"boolean",command,view!,()=>live)};
}
const intersection:ExactBooleanReplacementCommandV2={type:"boolean_many",operation:"intersection",operands:["a","b","c"]};
const split:ExactBooleanReplacementCommandV2={type:"boolean_sets",operation:"split",targets:["a","b"],tools:["c"]};
const union:ExactBooleanReplacementCommandV2={type:"boolean_many",operation:"union",operands:["a","b","c"]};

describe("native multi-Boolean replacement leases",()=>{
  it.each([
    {name:"retains native RHS unexpectedly",command:union,upserted:["b"],removed:["a","c"],mask:["a","b","c"]},
    {name:"splits both targets but never masks the cutter",command:split,upserted:["a","b","new-piece-1","new-piece-2"],removed:[],mask:["a","b"]},
    {name:"paints an empty intersection without inventing a body",command:intersection,upserted:[],removed:["a","b","c"],mask:["a","b","c"]},
  ])("$name",async({command,upserted,removed,mask})=>{
    const f=fixture({command,change:{upserted,removed}}),c=f.c;await c.open();const l=f.lease();
    const p=await f.stage();
    if(p.kind!=="preview")throw Error(JSON.stringify(p));
    expect(f.sent[2].command.edit).toEqual(command);
    expect(f.sent[3]).toMatchObject(upserted.length?{entityIds:upserted}:{entityId:removed[0]});
    expect(p.lease.outputs.map(o=>o.id)).toEqual(upserted);
    expect(c.markPreviewOutputsRendered(l,p.lease,upserted,p.projection)).toBe(false);
    if(upserted.length>1)expect(c.markPreviewUnionReplacementRendered(l,p.lease,upserted.slice(1),mask,p.projection,()=>true)).toBe(false);
    expect(await c.commitPreviewUnionReplacement(l,p.lease)).toMatchObject({kind:"rejected",code:"previewNotRendered"});
    expect(c.markPreviewUnionReplacementRendered(l,p.lease,upserted,mask,p.projection,()=>true)).toBe(true);
    expect(await c.commitPreviewUnionReplacement(l,p.lease)).toMatchObject({kind:"published",revision:1});
    expect(f.sent.filter(x=>x.command?.type==="commit_preview")).toHaveLength(1);
    expect(f.view().caches.map(x=>x.bodyId)).toContain("sentinel");
  });
  it("accepts an authored-graph Split with identical native UUID receipt at preview and commit",async()=>{
    const command:ExactBooleanReplacementCommandV2={type:"boolean_sets",operation:"split",targets:["a"],tools:["c"]};
    const f=fixture({command,change:{upserted:["a","piece"],removed:[],document_changed:true,document_upserted:["uuid-piece"]},
      oldGraph:graph(["a","b","c","sentinel"]),newGraph:graph(["a","b","c","sentinel","piece"])});
    await f.c.open();const l=f.lease(),p=await f.stage();if(p.kind!=="preview")throw Error(JSON.stringify(p));
    expect(f.c.markPreviewUnionReplacementRendered(l,p.lease,["piece","a"],["a"],p.projection,()=>true)).toBe(true);
    expect(await f.c.commitPreviewUnionReplacement(l,p.lease)).toEqual({kind:"published",revision:1});
    expect(f.view().documentGraph).toMatchObject({status:"ready",objects:expect.arrayContaining([object("piece"),object("c")])});
  });
  it("publishes actual authored removals with original layer and surviving body UUID",async()=>{
    const f=fixture({command:union,change:{upserted:["a"],removed:["b","c"],document_changed:true,document_removed:["uuid-b","uuid-c"]},
      oldGraph:graph(["a","b","c","sentinel"],[{id:"g",name:"Assembly",members:["uuid-a","uuid-b"]}]),
      newGraph:graph(["a","sentinel"],[{id:"g",name:"Assembly",members:["uuid-a"]}])});
    await f.c.open();const l=f.lease(),p=await f.stage();if(p.kind!=="preview")throw Error(JSON.stringify(p));
    expect(f.c.markPreviewUnionReplacementRendered(l,p.lease,["a"],["a","b","c"],p.projection,()=>true)).toBe(true);
    expect(await f.c.commitPreviewUnionReplacement(l,p.lease)).toEqual({kind:"published",revision:1});
    expect(f.view().documentGraph).toMatchObject({status:"ready",objects:[object("a"),object("sentinel")],groups:[{id:"g",name:"Assembly",members:["uuid-a"]}]});
  });
  it.each([
    {upserted:["a","sentinel"],removed:["b","c"]},{upserted:["a"],removed:["b","c","sentinel"]},
    {upserted:["a"],removed:["b","b","c"]},{upserted:["a","a"],removed:["b","c"]},
  ])("cancels a replacement outside the owned operand set %o",async change=>{
    const f=fixture({command:union,change});await f.c.open();
    expect(await f.stage()).toMatchObject({kind:"rejected",code:"invalidPreviewTarget"});
    expect(f.sent[f.sent.length-1].command.type).toBe("cancel_preview");
  });
  it("cancels an expired proof and never commits",async()=>{
    const f=fixture({command:split,change:{upserted:["a","b","piece"],removed:[]}});
    await f.c.open();const l=f.lease(),p=await f.stage();if(p.kind!=="preview")throw Error(JSON.stringify(p));
    expect(f.c.markPreviewUnionReplacementRendered(l,p.lease,["a","b","piece"],["a","b"],p.projection,()=>true)).toBe(true);
    f.expire();
    expect(await f.c.commitPreviewUnionReplacement(l,p.lease)).toMatchObject({kind:"rejected",code:"stalePreviewAuthority"});
    expect(f.sent[f.sent.length-1].command.type).toBe("cancel_preview");
  });
  it.each(["receipt","geometry","graph"] as const)("quarantines mismatched committed %s and does not publish",async variant=>{
    const change={upserted:["a"],removed:["b","c"],document_changed:true,document_removed:["uuid-b","uuid-c"]};
    const f=fixture({command:union,change,oldGraph:graph(["a","b","c","sentinel"]),
      newGraph:graph(variant==="graph"?["a"]:["a","sentinel"]),altered:variant==="geometry",
      ...(variant==="receipt"?{commitChange:{...change,topology:{...topology,created:[{unrelated:true}]}}}:{})});
    await f.c.open();const l=f.lease(),p=await f.stage();if(p.kind!=="preview")throw Error(JSON.stringify(p));
    expect(f.c.markPreviewUnionReplacementRendered(l,p.lease,["a"],["a","b","c"],p.projection,()=>true)).toBe(true);
    expect(await f.c.commitPreviewUnionReplacement(l,p.lease)).toEqual({kind:"quarantined",write:"committed",revision:1});
    expect(f.view().revision).toBe(0);
  });
});


describe("native edge feature replacement lease",()=>{
  const command:ExactEdgeFeatureBatchV2={type:"fillet_edges",members:[
    {target:{body:"a",edge:"edge"},radius:.2,new_face:"a-rounded"},
    {target:{body:"b",edge:"edge"},radius:.2,new_face:"b-rounded"},
  ]};
  it("uses the exact staged outputs for both selected native roots on Custom layer, with one commit only after both masks and paints",async()=>{
    const metadata=graph(["a","b","c","sentinel"]);
    const f=fixture({command,change:{upserted:["b","a"],removed:[]},oldGraph:metadata,newGraph:metadata});await f.c.open();
    const lease=f.lease(),p=await f.stage();if(p.kind!=="preview")throw Error(JSON.stringify(p));
    expect(p.lease).toMatchObject({edgeFeature:true,maskedIds:["a","b"],outputs:[{kind:"body",id:"b"},{kind:"body",id:"a"}]});
    expect(f.sent[2].command.edit).toEqual(command);expect(f.sent[3].entityIds).toEqual(["b","a"]);
    expect(f.c.markPreviewUnionReplacementRendered(lease,p.lease,["a"],["a","b"],p.projection,()=>true)).toBe(false);
    expect(await f.c.commitPreviewUnionReplacement(lease,p.lease)).toMatchObject({kind:"rejected",code:"previewNotRendered"});
    expect(f.c.markPreviewUnionReplacementRendered(lease,p.lease,["a","b"],["a","b"],p.projection,()=>true)).toBe(true);
    expect(await f.c.commitPreviewUnionReplacement(lease,p.lease)).toMatchObject({kind:"published",revision:1});
    expect(f.sent.filter(q=>q.command?.type==="commit_preview")).toHaveLength(1);
    expect(f.view().caches.map(c=>c.bodyId).sort()).toEqual(["a","b","c","sentinel"]);
    expect(f.view().documentGraph?.status).toBe("ready");
  });
  it.each([
    {upserted:["a"],removed:[]},
    {upserted:["a","b","sentinel"],removed:[]},
    {upserted:["a"],removed:["b"]},
  ])("rejects an incorrect native update scope %#",async change=>{
    const f=fixture({command,change});await f.c.open();
    expect(await f.stage()).toMatchObject({kind:"rejected",code:"invalidPreviewTarget"});
    expect(f.sent.some(q=>q.command?.type==="commit_preview")).toBe(false);
    expect(f.sent.some(q=>q.command?.type==="cancel_preview")).toBe(true);
  });
});

describe("native in-place shell/offset/cap replacement",()=>{
  const shell:ExactSolidBatchFeatureCommandV2={type:"shell_solids",members:[
    {body:"a",inward_thickness:.2,boundary:{kind:"open",opening_faces:["face"]}},
    {body:"b",inward_thickness:.2,boundary:{kind:"sealed",void_shell:"void-b"}}
  ]};
  const offset:ExactSolidBatchFeatureCommandV2={type:"offset_solids",members:[{body:"a",signed_distance:-.2},{body:"b",signed_distance:-.2}]};
  const cap:ExactSolidBatchFeatureCommandV2={type:"cap_solids",members:[{body:"a",face_prefix:"cap-a"},{body:"b",face_prefix:"cap-b"}]};
  it.each([shell,offset,cap])("stages actual original body outputs for $type and commits only with both paints",async command=>{
    const metadata=graph(["a","b","c","sentinel"]);
    const f=fixture({command,change:{upserted:["b","a"],removed:[]},oldGraph:metadata,newGraph:metadata});await f.c.open();
    const l=f.lease(),p=await f.stage();if(p.kind!=="preview")throw Error(JSON.stringify(p));
    expect(p.lease).toMatchObject({edgeFeature:true,maskedIds:["a","b"],outputs:[{id:"b",kind:"body"},{id:"a",kind:"body"}]});
    expect(f.sent[2].command.edit).toEqual(command);
    expect(f.c.markPreviewUnionReplacementRendered(l,p.lease,["a"],["a","b"],p.projection,()=>true)).toBe(false);
    expect(await f.c.commitPreviewUnionReplacement(l,p.lease)).toMatchObject({kind:"rejected",code:"previewNotRendered"});
    expect(f.c.markPreviewUnionReplacementRendered(l,p.lease,["a","b"],["a","b"],p.projection,()=>true)).toBe(true);
    expect(await f.c.commitPreviewUnionReplacement(l,p.lease)).toEqual({kind:"published",revision:1});
    expect(f.sent.filter(q=>q.command?.type==="commit_preview")).toHaveLength(1);
  });
  it("accepts native face material metadata-only graph changes without dropping any original UUID",async()=>{
    const metadata=graph(["a","b","c","sentinel"]),next=graph(["a","b","c","sentinel"]);
    metadata.materials=[material([["uuid-a","face"],["uuid-sentinel","face"]])];
    next.materials=[material([["uuid-sentinel","face"]])];
    const f=fixture({command:shell,change:{upserted:["a","b"],removed:[],document_changed:true,document_upserted:[],document_removed:[]},
      oldGraph:metadata,newGraph:next});await f.c.open();
    const l=f.lease(),p=await f.stage();if(p.kind!=="preview")throw Error(JSON.stringify(p));
    expect(f.c.markPreviewUnionReplacementRendered(l,p.lease,["a","b"],["a","b"],p.projection,()=>true)).toBe(true);
    expect(await f.c.commitPreviewUnionReplacement(l,p.lease)).toEqual({kind:"published",revision:1});
    expect(f.view().documentGraph).toMatchObject({objects:metadata.objects,materials:next.materials});
  });
  it("does not publish when shell changes the unrelated sentinel face material",async()=>{
    const metadata=graph(["a","b","c","sentinel"]),next=graph(["a","b","c","sentinel"]);
    metadata.materials=[material([["uuid-a","face"],["uuid-sentinel","face"]])];
    next.materials=[material([])];
    const f=fixture({command:shell,change:{upserted:["a","b"],removed:[],document_changed:true},oldGraph:metadata,newGraph:next});await f.c.open();
    const l=f.lease(),p=await f.stage();if(p.kind!=="preview")throw Error(JSON.stringify(p));
    expect(f.c.markPreviewUnionReplacementRendered(l,p.lease,["a","b"],["a","b"],p.projection,()=>true)).toBe(true);
    expect(await f.c.commitPreviewUnionReplacement(l,p.lease)).toEqual({kind:"quarantined",write:"committed",revision:1});
    expect(f.view().revision).toBe(0);
  });
  it.each([{upserted:["a"],removed:["b"]},{upserted:["a","b","c"],removed:[]}])("rejects native changes to roots outside the solid feature scope",async change=>{
    const f=fixture({command:cap,change});await f.c.open();expect(await f.stage()).toMatchObject({kind:"rejected",code:"invalidPreviewTarget"});
    expect(f.sent.some(q=>q.command?.type==="commit_preview")).toBe(false);
  });
});
