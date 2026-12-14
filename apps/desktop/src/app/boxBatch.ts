import { makeBox } from "../core/geometry/meshBuilders";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import { uid } from "./sceneHelpers";

export const boxBatchHelp = "BoxBatch mm slab:0,0,-150:6000,4000,0  (1–16 name:minXYZ:maxXYZ)";

type XYZ = readonly [number,number,number];
export type BoxRecord = {name:string; min:XYZ; max:XYZ};

export function validBoxRecord({name,min,max}:BoxRecord) {
  return typeof name==="string" && /^[a-z][a-z0-9_-]{0,31}$/i.test(name) &&
    [min,max].every(p=>Array.isArray(p) && p.length===3) &&
    [0,1,2].every(k=>Number.isSafeInteger(min[k]) && Number.isSafeInteger(max[k]) &&
      min[k]>=-1e10 && max[k]<=1e10 && min[k]<max[k]);
}

function corner(text:string) {
  const parts=text.split(",");
  if(parts.length!==3 || parts.some(s=>! /^-?\d{1,11}$/.test(s))) return null;
  return parts.map(Number) as [number,number,number];
}

/** One literal, world-axis-aligned append. No command recursion, selection
 * inference, scene mutation, or substitution of default primitive sizes. */
export function stageBoxBatch(raw:string, layer:string, taken:ReadonlySet<string>, existingNames:readonly string[]) {
  if(raw.length>2048 || /[;\r\n]/.test(raw)) return null;
  const [command,unit,...records]=raw.trim().split(/[ \t]+/);
  if(command.toLowerCase()!=="boxbatch" || unit!=="mm") return null;
  const boxes:BoxRecord[]=[];
  for(const record of records) {
    const fields=record.split(":");
    if(fields.length!==3) return null;
    const min=corner(fields[1]),max=corner(fields[2]);
    if(!min || !max) return null;
    boxes.push({name:fields[0],min,max});
  }
  return stageBoxRecords(boxes,layer,taken,existingNames);
}

export function stageBoxRecords(records:readonly BoxRecord[], layer:string, taken:ReadonlySet<string>, existingNames:readonly string[]) {
  if(records.length<1 || records.length>16) return null;
  const names=new Set(existingNames.map(n=>n.toLowerCase()));
  const ids=new Set<string>();
  const meshes=[];
  for(const record of records) {
    const {name,min:lo,max:hi}=record;
    if(!validBoxRecord(record) || names.has(name.toLowerCase())) return null;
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
