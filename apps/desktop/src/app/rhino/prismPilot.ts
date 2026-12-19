import { isCanonicalArchiveReadEnabled, isCanonicalKernelEnabled, runCanonical, type CanonicalReply, type CanonicalRequest } from "../../api/canonicalKernel";
import { type DocumentOwner as ExactOwner } from "./canonicalArchive";
import { runPrismCommand, type PrismRequest, type ProfilePrismRequest, type PiercedPrismRequest, type PlacedPrismRequest, type PrismPlacement } from "../../api/prismKernel";
import type { TriMeshData } from "../../types/blueprint";
import { checkHoleMap, checkProfileMap, type ExactBox } from "./canonicalArchive";
import { restoreExactDocument, restoreCanonicalDocument, usesCanonicalProjectArchive } from "./exactDocument";
import type { Tomo3DProjectFile } from "../../core/projectIO";

import type { Pt } from "../types";


// Render/pick coordinates only. Preserve indices and the kernel's local body.
// GPU buffers subtract the placement origin before Float32 packing.
export function worldView(local:TriMeshData,frame:PrismPlacement):TriMeshData {
  const {origin,xAxis,yAxis,zAxis}=frame;
  const rotate=([x,y,z]:Pt):Pt=>origin.map((_,i)=>x*xAxis[i]!+y*yAxis[i]!+z*zAxis[i]!) as Pt;
  const position=(p:Pt):Pt=>rotate(p).map((v,i)=>v+origin[i]!) as Pt;
  return {...local,positions:local.positions.map(position),edges:local.edges.map(position),normals:local.normals.map(rotate)};
}

type Output={mesh:TriMeshData; owner:ExactOwner};
type ReadPrism=Extract<PrismRequest|PlacedPrismRequest|ProfilePrismRequest|PiercedPrismRequest,{op:"read"}>;
async function solve(request:ReadPrism,layer:string):Promise<Output> {
  const reply=await runPrismCommand(request);
  if(!reply.ok) throw Error("Rust Prism: " + reply.error);
  if(reply.version!==request.version) throw Error("Kernel version mismatch.");
  const {triangleFaceIds}=reply;
  const topology=reply.version===2 ? reply.localTopology : reply.topology;
  const mesh=reply.version===2 ? worldView(reply.localMesh,reply.body.placement) : reply.mesh;
  const archive:ExactBox=reply.version===2 ? {version:2,unit:"m",body:reply.body} : {version:reply.version,unit:"m",body:reply.body};
  if(!Number.isFinite(topology.volume) || !(topology.volume>0)) throw Error("Missing kernel volume.");
  const faces = new Set(topology.faces.map(f=>f.faceId));
  if(reply.version===4) checkHoleMap(reply.topology,triangleFaceIds);
  else if(reply.version===3) checkProfileMap(topology.shellId, topology.faces, triangleFaceIds);
  else if(faces.size!==6 || triangleFaceIds.length!==12 ||
      [...faces].some(id=>triangleFaceIds.filter(s=>s===id).length!==2))
    throw Error("Invalid face map.");
  return {mesh:{...mesh,layer},owner:{archive,volume:topology.volume,shellId:topology.shellId,triangleFaceIds}};
}

const protocol={protocolVersion:1,unit:"m"} as const;
async function canonical(request:Extract<CanonicalRequest,{op:"read"|"migrate"}>,layer:string):Promise<Output>{
  const result=await runCanonical(request);
  if(!result.ok) throw Error("Rust B-Rep: "+result.error);
  return canonicalPart(result,layer);
}

export function canonicalPart(result:Extract<CanonicalReply,{ok:true}>,layer:string) {
  const {body,localTopology:{shellId,volume},localMesh,triangleFaceIds}=result;
  const point=({x,y,z}:{x:number;y:number;z:number}):Pt=>[x,y,z];
  const {origin,x_axis,y_axis,normal}=body.placement;
  const mesh=worldView(localMesh,{origin:point(origin),xAxis:point(x_axis),yAxis:point(y_axis),zAxis:point(normal)});
  return {mesh:{...mesh,layer},owner:{archive:{version:"canonical" as const,body},shellId,volume,triangleFaceIds}};
}

export function restoreExact(file:Tomo3DProjectFile, current:()=>boolean) {
  const enabled=isCanonicalKernelEnabled();
  const canonicalFile=usesCanonicalProjectArchive(file);
  if(canonicalFile && !isCanonicalArchiveReadEnabled())
    throw Error("Enable the canonical B-Rep kernel to open schema "+file.schemaVersion+".");
  if(canonicalFile || (enabled && (file.schemaVersion===4 || file.schemaVersion===3))) {
    return restoreCanonicalDocument(file,(record,layer)=>{
      if(record.version==="canonical") return canonical({...protocol,op:"read",body:record.body},layer);
      const migrate={...protocol,op:"migrate"} as const;
      return canonical(record.version===2
        ? {...migrate,sourceVersion:2,archive:record.body}
        : {...migrate,sourceVersion:record.version,archive:record.body},layer);
    },current);
  }
  return restoreExactDocument(file,(record,layer)=>solve({...record,op:"read"},layer),current);
}
