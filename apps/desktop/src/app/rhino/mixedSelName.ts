import type {CurveData,TriMeshData} from "../../types/blueprint";
import {CANONICAL_CACHE_OWNER} from "./canonicalArchive";
import type {ExactDocumentRegistry} from "./exactDocument";

type Model={
  meshes:readonly (TriMeshData & {[CANONICAL_CACHE_OWNER]?:unknown})[];curves:readonly CurveData[];
  registry:Pick<ExactDocumentRegistry,"get">;
  layers:readonly {name:string;layerHidden?:unknown;layerLocked?:unknown}[];
  blockedMeshes:ReadonlySet<string>;blockedCurves:ReadonlySet<string>;
};

export function mixedSelName(model:Model,value:string){
  const needle=value.trim(),name=needle.toLowerCase();
  const committed=[
    ...model.meshes.map(mesh=>({object:mesh,mesh})),
    ...model.curves.map(curve=>({object:curve,mesh:undefined})),
  ];
  const byName=committed.filter(({object})=>object.name?.toLowerCase()===name && !!name);
  const matched=byName.length?byName:committed.filter(({object})=>object.id===needle && !!needle);
  if(matched.length!==1) return {kind:matched.length?"ambiguous":"missing"} as const;
  const {object,mesh}=matched[0]!;
  const id=object.id;
  const layers=model.layers.filter(l=>l.name===(object.layer||"Default"));
  if(!id||committed.filter(x=>x.object.id===id).length!==1||object.bakeSource||
     layers.length!==1||layers[0]!.layerHidden||layers[0]!.layerLocked||
     (mesh?model.blockedMeshes:model.blockedCurves).has(id)) return {kind:"blocked"} as const;
  if(mesh){
    const owner=model.registry.get(id);
    const marker=mesh[CANONICAL_CACHE_OWNER];
    if((marker!==undefined && marker!==id)||
       (owner ? owner.shellId!==id || owner.archive.version!=="canonical"||
         owner.archive.body.shell.id!==id || owner.triangleFaceIds.length*3!==mesh.indices.length :
         marker!==undefined)) return {kind:"blocked"} as const;
  }else if(model.registry.get(id)) return {kind:"blocked"} as const;
  return {kind:"picked",meshIds:mesh?[id]:[],curveIds:mesh?[]:[id]} as const;
}
