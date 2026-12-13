import type { DocSnapshot } from "../types";
import type { TriMeshData } from "../../types/blueprint";

type Scope = Pick<DocSnapshot,"sceneMeshes"|"selectedMeshIds"|"layers"|"activeLayer"|"archPropsMap"> & {
  session: object;
  revision: number;
  mixed: boolean;
  blocked: ReadonlySet<string>;
  groups: readonly {ids:readonly string[]}[];
  instances: readonly {objectIds:readonly string[]}[];
  history: ReadonlyMap<string,string>;
  previews: readonly TriMeshData[];
};
type Patch = Pick<DocSnapshot,"sceneMeshes"|"selectedMeshIds"|"archPropsMap">;

// Never "helpfully" omit one locked member or turn a preview into authored geometry.
function sources(s:Scope) {
  const ids=new Set(s.selectedMeshIds);
  if(s.mixed || ids.size<2 || ids.size!==s.selectedMeshIds.length ||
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

// The document stays live while the lazy CSG module loads. Revalidate and
// publish synchronously in the same turn, never pass a pending patch to UI.
export async function joinMeshes(
  read:()=>Scope, union:(a:TriMeshData,b:TriMeshData)=>Promise<TriMeshData>,
  makeId:()=>string, publish:(patch:Patch)=>void,
) {
  const start=read(), picked=sources(start);
  if(!picked) return {status:"protected"} as const;
  let mesh=picked[0]!;
  for(let i=1;i<picked.length;i++) mesh=await union(mesh,picked[i]!);
  const live=read(), current=sources(live);
  if(!current || live.session!==start.session || live.revision!==start.revision ||
     live.sceneMeshes!==start.sceneMeshes || current.length!==picked.length ||
     current.some((m,i)=>m!==picked[i])) return {status:"stale"} as const;
  const id=makeId();
  if(!id || live.sceneMeshes.some(m=>m.id===id) || live.previews.some(m=>m.id===id))
    throw Error("Invalid output ID.");
  const joined={...mesh,id,name:picked[0]!.name+" Join",layer:picked[0]!.layer || live.activeLayer};
  const removed=new Set(picked.map(m=>m.id));
  const sceneMeshes=live.sceneMeshes.filter(m=>!removed.has(m.id));
  const archPropsMap={...live.archPropsMap};
  for(const key of removed) delete archPropsMap[key];
  sceneMeshes.push(joined);
  publish({sceneMeshes,selectedMeshIds:[id],archPropsMap});
  return {status:"ok",id,count:picked.length,name:joined.name} as const;
}
