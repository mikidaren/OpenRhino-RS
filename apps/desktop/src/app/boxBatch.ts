import { makeBox } from "../core/geometry/meshBuilders";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import { uid } from "./sceneHelpers";

export const boxBatchHelp = "BoxBatch mm slab:0,0,-150:6000,4000,0  (1–16 name:minXYZ:maxXYZ)";

function corner(text:string) {
  const parts=text.split(",");
  if(parts.length!==3 || parts.some(s=>! /^-?\d{1,11}$/.test(s))) return null;
  const xyz=parts.map(Number);
  return xyz.every(n=>Number.isSafeInteger(n) && Math.abs(n)<=1e10) ? xyz as [number,number,number] : null;
}

/** One literal, world-axis-aligned append. No command recursion, selection
 * inference, scene mutation, or substitution of default primitive sizes. */
export function stageBoxBatch(raw:string, layer:string, taken:ReadonlySet<string>, existingNames:readonly string[]) {
  if(raw.length>2048 || /[;\r\n]/.test(raw)) return null;
  const [command,unit,...records]=raw.trim().split(/[ \t]+/);
  if(command.toLowerCase()!=="boxbatch" || unit!=="mm" || records.length<1 || records.length>16) return null;
  const names=new Set(existingNames.map(n=>n.toLowerCase()));
  const ids=new Set<string>();
  const meshes=[];
  for(const record of records) {
    const fields=record.split(":");
    const name=fields[0];
    if(fields.length!==3 || !/^[a-z][a-z0-9_-]{0,31}$/i.test(name) || names.has(name.toLowerCase())) return null;
    const lo=corner(fields[1]), hi=corner(fields[2]);
    if(!lo || !hi || lo.some((v,k)=>v>=hi[k])) return null;
    const mesh=makeBox((hi[0]-lo[0])/1000,(hi[1]-lo[1])/1000,(hi[2]-lo[2])/1000,{
      x:(hi[0]+lo[0])/2000,y:(hi[1]+lo[1])/2000,z:(hi[2]+lo[2])/2000,
    });
    if(mesh.indices.length!==36 || !hasClosedTriangleShell(mesh)) return null;
    for(let k=0;k<3;k++){
      const axis=mesh.positions.map(p=>p[k]*1000);
      if(!axis.every(Number.isFinite) || Math.abs(Math.min(...axis)-lo[k])>1e-4 || Math.abs(Math.max(...axis)-hi[k])>1e-4) return null;
    }
    const id=uid("mesh");
    if(taken.has(id) || ids.has(id)) return null;
    names.add(name.toLowerCase());
    ids.add(id);
    meshes.push({...mesh,id,name,layer});
  }
  return meshes;
}
