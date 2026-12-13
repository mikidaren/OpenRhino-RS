import type { DocSnapshot } from "../types";
import type { TriMeshData } from "../../types/blueprint";
import { captureMeshTargets, type MeshTargetScope } from "./meshTargets";

type Scope = MeshTargetScope & Pick<DocSnapshot,"activeLayer"|"archPropsMap">;
type Patch = Pick<DocSnapshot,"sceneMeshes"|"selectedMeshIds"|"archPropsMap">;

// The document stays live while the lazy CSG module loads. Revalidate and
// publish synchronously in the same turn, never pass a pending patch to UI.
export async function joinMeshes(
  read:()=>Scope, union:(a:TriMeshData,b:TriMeshData)=>Promise<TriMeshData>,
  makeId:()=>string, publish:(patch:Patch)=>void,
) {
  const request=captureMeshTargets(read());
  if(!request || request.picked.length<2) return {status:"protected"} as const;
  const {picked}=request;
  let mesh=picked[0]!;
  for(let i=1;i<picked.length;i++) mesh=await union(mesh,picked[i]!);
  const live=read();
  if(!request.matches(live)) return {status:"stale"} as const;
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
