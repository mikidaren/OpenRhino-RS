import { describe, expect, it } from "vitest";
import { exactBlueprintPreviewRequestV2, readExactBlueprintPreviewResultV2 } from "./exactBlueprintPreviewV2";
import { prepareExactBlueprintBakeV2, resolveExactBlueprintBakeTargetV2 } from "./exactBlueprintBakeV2";
import { sameExactBlueprintOutput } from "./exactBlueprintOutputPins";

const wire = (from_node:string,from_pin:string,to_node:string,to_pin:string) => ({from_node,from_pin,to_node,to_pin});
const splitPorts = ["patch_low","patch_high","plane_low","plane_high"];
const project = (body:string,raw:unknown) => ({body,raw});

describe("P0 native Blueprint output ownership",()=>{
  it.each(["nurbs.trim_srf","nurbs.offset_shell"])("routes both %s scalar native spellings to one preview and one explicit Bake",kind=>{
    const graph={nodes:[{id:"source",kind},{id:"typed",kind:"output.nurbs_brep"},{id:"geometry",kind:"output.viewport"}],
      wires:[wire("source","brep","typed","brep"),wire("source","geometry","geometry","geometry")]};
    const plan=exactBlueprintPreviewRequestV2(graph,k=>k===kind?["brep","geometry"]:[],.001);
    expect(plan.ok).toBe(true);if(!plan.ok)throw Error(plan.error.message);
    expect(sameExactBlueprintOutput(kind,"brep","geometry")).toBe(true);
    expect(plan.value.outputs).toHaveLength(1);
    const [p]=plan.value.outputs;
    const parsed=readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,views:[{entityId:p.body,display:{native:true}}]}),plan.value,project);
    expect(parsed.ok).toBe(true);if(!parsed.ok)throw Error(parsed.error.message);
    const pins=parsed.value.ready.map(p=>({...p,status:"ready" as const}));
    const typed=resolveExactBlueprintBakeTargetV2(graph,pins,"typed"),geometry=resolveExactBlueprintBakeTargetV2(graph,pins,"geometry");
    expect(typed).toEqual(geometry);expect(typed).toEqual({kind:"pin",node:"source",port:"brep"});
    const publication={graph,evaluationRevision:1,complete:true,pins};
    const bake=prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},{documentId:"doc",revision:0},()=>"existing-native-owner");
    expect(bake.kind).toBe("ready");if(bake.kind!=="ready")throw Error(bake.reason);
    expect(bake.request.outputs).toEqual([{node:"source",port:"brep",body:"existing-native-owner"}]);
  });

  it("keeps the four physical native surface-split outputs independent and permits all four in one Bake",()=>{
    const graph={nodes:[{id:"split",kind:"nurbs.split_surfaces"}],wires:[]};
    const plan=exactBlueprintPreviewRequestV2(graph,()=>splitPorts,.001);
    expect(plan.ok).toBe(true);if(!plan.ok)throw Error(plan.error.message);
    expect(plan.value.outputs.map(p=>p.port)).toEqual(splitPorts);
    for(const a of splitPorts)for(const b of splitPorts)expect(sameExactBlueprintOutput("nurbs.split_surfaces",a,b)).toBe(a===b);
    const views=plan.value.outputs.map((p,i)=>({entityId:p.body,display:{native:true,part:i}}));
    const result=readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,views}),plan.value,project);
    expect(result.ok).toBe(true);if(!result.ok)throw Error(result.error.message);
    expect(result.value.items.map(row=>row.port)).toEqual(splitPorts);
    const pins=result.value.ready.map(p=>({...p,status:"ready" as const}));const publication={graph,evaluationRevision:1,complete:true,pins};
    const baked=prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},{documentId:"doc",revision:0},(_node,port)=>`body:${port}`);
    expect(baked.kind).toBe("ready");if(baked.kind!=="ready")throw Error(baked.reason);
    expect(baked.request.outputs.map(row=>row.port)).toEqual(splitPorts);
    // A fabricated alias receipt must not collapse physically different sheets.
    const [p]=plan.value.outputs;
    expect(readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,views,groups:[{body:p.body,members:[],aliases:["patch_low","patch_high"]}]}),plan.value,project).ok).toBe(false);
  });

  it("validates every disconnected ordered Boolean result member before building the atomic Bake",()=>{
    const graph={nodes:[{id:"difference",kind:"solid.boolean_sets"}],wires:[]};
    const plan=exactBlueprintPreviewRequestV2(graph,()=>["geometry"],.001);
    expect(plan.ok).toBe(true);if(!plan.ok)throw Error(plan.error.message);
    const [p]=plan.value.outputs, members=[0,1,2].map(i=>`${p.body}:item:${i}`);
    const views=members.map((entityId,i)=>({entityId,display:{native:true,part:i}}));
    const parse=(rows:unknown[])=>readExactBlueprintPreviewResultV2(JSON.stringify({ok:true,views:rows,groups:[{body:p.body,members}]}),plan.value,project);
    expect(parse(views.slice(0,2)).ok).toBe(false);
    const result=parse([...views].reverse());expect(result.ok).toBe(true);if(!result.ok)throw Error(result.error.message);
    expect(result.value.items.map(row=>row.item)).toEqual([0,1,2]);
    expect(result.value.ready).toEqual([{node:"difference",port:"geometry",memberCount:3}]);
    const pins=result.value.ready.map(p=>({...p,status:"ready" as const}));const publication={graph,evaluationRevision:1,complete:true,pins};
    const baked=prepareExactBlueprintBakeV2(publication,publication,{kind:"all"},{documentId:"doc",revision:0},(_node,_port,i)=>`native-member:${i}`);
    expect(baked.kind).toBe("ready");if(baked.kind!=="ready")throw Error(baked.reason);
    expect(baked.request.outputs.map(({item,body})=>({item,body}))).toEqual([0,1,2].map(item=>({item,body:`native-member:${item}`})));
  });
});
