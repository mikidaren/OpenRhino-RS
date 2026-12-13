import type { TriMeshData } from "../../types/blueprint";
import { subdCageToMesh, type SubDCage } from "../../core/geometry/subd";

/** Only committed native scene meshes. Never substitute a graph output,
 * a baked copy, or an uncommitted preview for the selected source. */
export function nativeSubDSources(ids:readonly string[],scene:readonly TriMeshData[],graph:readonly TriMeshData[]) {
  const wanted=new Set(ids);
  const sources=new Map<string,TriMeshData>();
  for(const m of scene) if(wanted.has(m.id)){
    if(m.bakeSource || sources.has(m.id)) throw Error("Duplicate or baked SubD source: "+m.id);
    sources.set(m.id,m);
  }
  if(sources.size!==wanted.size || graph.some(m=>wanted.has(m.id)))
    throw Error("Missing or ambiguous SubD source. Select a native scene object.");
  return sources;
}

export function refreshSubD(scene:readonly TriMeshData[], graph:readonly TriMeshData[],
  ids:readonly string[], editable:(id:string)=>SubDCage|undefined) {
  const sources=nativeSubDSources(ids,scene,graph);
  if(!sources.size) throw Error("Select editable SubD objects.");
  let cost=0;
  const targets=new Map<TriMeshData,SubDCage>();
  for(const [id,m] of sources){
    const cage=editable(id);
    if(!cage) throw Error("Select visible, unlocked SubD objects only.");
    const level=cage.smooth?cage.level:0;
    if(!Number.isInteger(level)||level<0||level>4) throw Error("Unsupported SubD level");
    const corners=cage.faces.reduce((sum,f)=>sum+f.length,0);
    cost+=corners*4**Math.max(0,level-1);
    if(cost>65536 || cage.vertices.length>65536) throw Error("Refresh budget exceeded; reduce selection or complexity.");
    targets.set(m,cage);
  }
  return scene.map(m=>{
    const cage=targets.get(m);
    if(!cage) return m;
    const {positions,normals,indices,edges}=subdCageToMesh(cage,m.id);
    if(!positions.length || positions.some(p=>!p.every(Number.isFinite)) ||
       (m.vertexColors && m.vertexColors.length!==positions.length))
      throw Error("Cannot preserve the current mesh attributes.");
    return {...m,positions,normals,indices,edges};
  });
}
