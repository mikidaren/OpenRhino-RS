import type { DocSnapshot } from "../types";
import type { TriMeshData } from "../../types/blueprint";

export type MeshTargetScope = Pick<DocSnapshot,"sceneMeshes"|"selectedMeshIds"|"layers"> & {
  session: object;
  revision: number;
  mixed: boolean;
  blocked: ReadonlySet<string>;
  groups: readonly {ids:readonly string[]}[];
  instances: readonly {objectIds:readonly string[]}[];
  history: ReadonlyMap<string,string>;
  previews: readonly TriMeshData[];
};
// Never "helpfully" omit one locked member or turn a preview into authored geometry.
function sources(s:MeshTargetScope) {
  const ids=new Set(s.selectedMeshIds);
  if(s.mixed || !ids.size || ids.size!==s.selectedMeshIds.length ||
     s.instances.some(o=>o.objectIds.some(id=>ids.has(id))) ||
     s.groups.some(g=>g.ids.some(id=>ids.has(id))) ||
     s.previews.some(m=>ids.has(m.id))) return null;
  for(const [child,parent] of s.history) if(ids.has(child)||ids.has(parent)) return null;
  const found=s.sceneMeshes.filter(m=>ids.has(m.id));
  if(found.length!==ids.size || new Set(found.map(m=>m.id)).size!==ids.size ||
     found.some(m=>!m.id || s.blocked.has(m.id) || m.bakeSource ||
       s.layers.some(l=>l.name===m.layer && (l.layerHidden || l.layerLocked)))) return null;
  return found;
}

// Keep only the request stamp and the original mesh identities across an
// async boundary. Cardinality, solvers, and commit policy belong to callers.
export function captureMeshTargets(start:MeshTargetScope) {
  const {session,revision,sceneMeshes}=start;
  const picked=sources(start);
  if(!picked) return null;
  return {picked, matches(live:MeshTargetScope) {
    if(live.session!==session || live.revision!==revision || live.sceneMeshes!==sceneMeshes) return false;
    const current=sources(live);
    return !!current && current.length===picked.length && current.every((m,i)=>m===picked[i]);
  }};
}
