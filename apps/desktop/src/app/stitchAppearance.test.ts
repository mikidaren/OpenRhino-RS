import {it,expect} from "vitest";
import {stageNativeSubDEdit} from "./nativeSubDEdit";
import {refreshSubD} from "./rhino/refreshSubD";
import {subdCageToMesh,type SubDCage} from "../core/geometry/subd";
import {seamCurves} from "../core/geometry/subdSeams";
import {defaultArchProps} from "../rhino/arch";
import {serializeOpenRhinoProjectStrict as save,deserializeOpenRhinoProject as read} from "../core/projectIO";

function pair(){
  const cages=new Map<string,SubDCage>(["a","b"].map((id,x)=>[id,{
    name:"Glass",layer:"Default",color:[145,150,160],smooth:false,level:2,
    vertices:[[x,0,0],[x+1,0,0],[x+1,1,0],[x,1,0]],faces:[[0,1,2,3]],
  }]));
  const meshes=[...cages].map(([id,c])=>({...subdCageToMesh(c,id),opacity:.5,roughness:.2,metalness:.3}));
  const glass={...defaultArchProps(meshes[0]),materialId:"glass" as const,customOpacity:.82};
  const picks=["a","b"].map((meshId,i)=>({meshId,controlComponent:{kind:"edge" as const,vertices:(i?[3,0]:[1,2]) as [number,number]}}));
  return {meshes,cages,glass,picks};
}

it("same names and PBR cannot mask a conflicting architectural glass override at Stitch",async()=>{
  const {meshes,cages,glass,picks}=pair();
  const archPropsMap={a:glass,b:{...glass,customOpacity:.24}};
  const before=structuredClone({meshes,cages,archPropsMap});
  const run=(props:typeof archPropsMap)=>stageNativeSubDEdit("Stitch",{},picks,cages,meshes,"m",props);
  const outcome=await run(archPropsMap);
  if(outcome.ok){
    // Mirror App's touched-cage merge and inspect formal serialization, not just the edit status.
    const next=meshes.flatMap(m=>outcome.nextCages.has(m.id)?[{...m,...subdCageToMesh(outcome.nextCages.get(m.id)!,m.id)}]:[]);
    const file=JSON.parse(save({meshes:next,archPropsMap,subdCages:[...outcome.nextCages].map(([meshId,cage])=>({meshId,cage}))}));
    throw Error("Lost second opacity after Stitch: "+JSON.stringify(file.archPropsMap));
  }
  expect(outcome.message).toMatch(/material/i);
  expect({meshes,cages,archPropsMap}).toEqual(before);
  expect((await run({a:glass,b:{...glass}})).ok).toBe(true);
});

it("same-name heatmap refresh and seams round-trip; deny stitching vertex data from either wire spelling",async()=>{
  const {meshes,cages,picks,glass}=pair();
  const colors=meshes[1].positions.map((_,i):[number,number,number]=>[i,64,192]);
  const legend={title:"T",unit:"C",minValue:1,maxValue:9};
  for(const fields of [{vertexColors:colors,heatmapMeta:legend},{vertex_colors:colors,heatmap_meta:legend}]){
    const scene=[meshes[0],{...meshes[1],...fields}];
    const refreshed=refreshSubD(scene,[],["b"],id=>cages.get(id));
    const reopened=read(save({meshes:refreshed,curves:seamCurves(cages.get("b")!,[[0,1]]),
      archPropsMap:{a:glass,b:glass},subdCages:[...cages].map(([meshId,cage])=>({meshId,cage}))}));
    if(!reopened.ok)throw Error(reopened.error);
    expect(reopened.project.meshes[1]).toMatchObject({...meshes[1],vertexColors:colors,heatmapMeta:legend});
    expect(reopened.project.archPropsMap?.b).toEqual(glass);
    const result=await stageNativeSubDEdit("Stitch",{},picks,cages,refreshed).catch(error=>{
      expect(String(error)).toMatch(/vertex data/);
      return null;
    });
    if(result?.ok){
      const surviving={...refreshed[0],...subdCageToMesh(result.nextCages.get("a")!,"a")};
      const file=JSON.parse(save({meshes:[surviving],subdCages:[{meshId:"a",cage:result.nextCages.get("a")!}]}));
      throw Error("Stitch accepted vertex data; saved vertex colors = "+file.meshes[0].vertexColors?.length);
    }
  }
});
