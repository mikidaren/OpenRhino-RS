import {cplaneProfile,cplaneHelp} from "./cplaneProfile";
import type {CPlaneState} from "../../viewport/cplane";
import {frontProfile,frontHelp} from "./frontProfile";
import { isCanonicalArchiveReadEnabled, isCanonicalKernelEnabled, runCanonical, type CanonicalBody, type CanonicalReply, type CanonicalRequest } from "../../api/canonicalKernel";
import { translatable, moveUsage, type DocumentOwner as ExactOwner } from "./canonicalArchive";
import { runPrismCommand, type PrismRequest, type ProfilePrismRequest, type PiercedPrismRequest, type PlacedPrismRequest, type PrismPlacement } from "../../api/prismKernel";
import { twoHoleRings, holesHelp, holeRings, holeRequest, checkHoleMap, holeHelp } from "./prismHole";
import { profileRing, profileRequest, profileHelp, checkProfileMap } from "./prismProfile";
import type { CurveData, TriMeshData, SubObjectSelection } from "../../types/blueprint";
import type { ExactBox } from "./prismArchive";
import { restoreExactDocument, restoreCanonicalDocument, usesCanonicalProjectArchive } from "./exactDocument";
import type { Tomo3DProjectFile } from "../../core/projectIO";

import type { Pt } from "../types";
import type { CreatedBoxReceipt } from "./nativeBox/stage";

declare const __NATIVE_3DM_BOX_DEV__:boolean;

const base = {version:1,unit:"m"} as const;
const help = "ExactBox 6 4 3 (empty scene, m) / Ctrl+Shift+click a face → ExactResize -1 (m)";
// Render/pick coordinates only. Preserve indices and the kernel's local body.
// GPU buffers subtract the placement origin before Float32 packing.
export function worldView(local:TriMeshData,frame:PrismPlacement):TriMeshData {
  const {origin,xAxis,yAxis,zAxis}=frame;
  const rotate=([x,y,z]:Pt):Pt=>origin.map((_,i)=>x*xAxis[i]!+y*yAxis[i]!+z*zAxis[i]!) as Pt;
  const position=(p:Pt):Pt=>rotate(p).map((v,i)=>v+origin[i]!) as Pt;
  return {...local,positions:local.positions.map(position),edges:local.edges.map(position),normals:local.normals.map(rotate)};
}

type Output={placedAddition?:boolean; mesh:TriMeshData; owner:ExactOwner; message:string; createdBox?:CreatedBoxReceipt};
async function solve(request:PrismRequest|PlacedPrismRequest|ProfilePrismRequest|PiercedPrismRequest,layer:string):Promise<Output> {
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
  return {mesh:{...mesh,layer},owner:{archive,volume:topology.volume,shellId:topology.shellId,triangleFaceIds},
    message:"Rust Prism · "+topology.volume+" m³ · "+(request.op==="translate" ? "ExactMove Δ ("+request.delta.join(", ")+") m" : request.op==="resizeFace"?request.faceId:reply.version>=3 ? "Ctrl+Shift+click the top face → ExactResize " + (reply.version===4 ? "+0.05" : "1") + " Preview (m)" : help)};
}

const protocol={protocolVersion:1,unit:"m"} as const;
async function canonical(request:CanonicalRequest,layer:string):Promise<Output>{
  const result=await runCanonical(request);
  if(!result.ok) throw Error("Rust B-Rep: "+result.error);
  const {volume}=result.localTopology;
  return {...canonicalPart(result,layer),
    placedAddition:request.op==="createBox" && !!request.placement,
    ...(__NATIVE_3DM_BOX_DEV__ && request.op==="createBox" ? {createdBox:{request,reply:result}} : {}),
    message:"Rust B-Rep · "+volume+" m³"+(request.op==="translate"?" · ExactMove Δ ("+request.delta.join(", ")+") m":
      request.op==="resizeFace"?" · "+request.faceId:"")};
}

export function canonicalPart(result:Extract<CanonicalReply,{ok:true}>,layer:string) {
  const {body,localTopology:{shellId,volume},localMesh,triangleFaceIds}=result;
  const point=({x,y,z}:{x:number;y:number;z:number}):Pt=>[x,y,z];
  const {origin,x_axis,y_axis,normal}=body.placement;
  const mesh=worldView(localMesh,{origin:point(origin),xAxis:point(x_axis),yAxis:point(y_axis),zAxis:point(normal)});
  return {mesh:{...mesh,layer},owner:{archive:{version:"canonical" as const,body},shellId,volume,triangleFaceIds}};
}

export function solveOpening(input:import("../../api/canonicalKernel").OpenRectThroughRequest,layer:string) {
  return canonical(input,layer);
}

export async function splitThickness(body:CanonicalBody,z:number,
    ids:{lowerShellId:string;upperShellId:string},layer:string) {
  const result=await runCanonical({...protocol,op:"splitThickness",body,z,...ids});
  if(!result.ok) throw Error("Rust B-Rep: "+result.error);
  return {lower:canonicalPart(result.lower,layer),upper:canonicalPart(result.upper,layer)};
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
export function pickedFaceId(owner:ExactOwner,face:SubObjectSelection|null){
  if(!face || face.kind!=="face" || face.controlComponent ||
      face.meshId!==owner.shellId || !face.triangleIndices.length) return;
  const ids=face.triangleIndices.map(i=>owner.triangleFaceIds[i]);
  return ids.every(id=>id===ids[0]) ? ids[0] : undefined;
}
export async function exactCommand(text:string, layer:string, newId:string,
    owner:ExactOwner|null,face:SubObjectSelection|null, current:()=>boolean, profiles:readonly CurveData[]=[],cplane?:CPlaneState) {
  const [op,...args]=text.trim().split(/\s+/);
  let placement:PrismPlacement|undefined;
  if(op!.toLowerCase()==="exactbox" && args.length===5){
    const raw=args.splice(3);
    const coords=/^Origin=(.+)$/i.exec(raw[0]!)?.[1]?.split(",") ?? [];
    const yaw=/^Yaw=(.+)$/i.exec(raw[1]!)?.[1];
    if(coords.length!==3 || !yaw || ![...coords,yaw].every(t=>/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(t) && Number.isFinite(Number(t))))
      throw Error("ExactBox 6 4 3 Origin=10,20,0 Yaw=37");
    const angle=Number(yaw)*Math.PI/180,c=Math.cos(angle),s=Math.sin(angle);
    placement={origin:coords.map(Number) as Pt,xAxis:[c,s,0],yAxis:[-s,c,0],zAxis:[0,0,1]};
  }
  const extrude=op!.toLowerCase()==="exactextrude";
  const hole=extrude && args[args.length-1]?.toLowerCase()==="hole";
  const holes=extrude && args[args.length-1]?.toLowerCase()==="holes";
  if(hole || holes) args.pop();
  const front=hole && args[args.length-1]?.toLowerCase()==="front";
  const work=extrude && args[args.length-1]?.toLowerCase()==="cplane";
  if(front || work) args.pop();
  const dims=args.map(Number);
  const capOnly=owner?.archive.version===3 || owner?.archive.version===4;
  const move=op!.toLowerCase()==="exactmove";
  const usage=move ? moveUsage : extrude ? (work ? cplaneHelp : front ? frontHelp : holes ? holesHelp : hole ? holeHelp : profileHelp) : capOnly ? "Pick the top face. ExactResize " + (owner?.archive.version===4 ? "+0.05" : "1") + " Preview (m)" : help;
  if(!current() || !dims.every(Number.isFinite) ||
    !args.every(t=>/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(t))) throw Error(usage);
  let request:PrismRequest|PlacedPrismRequest|ProfilePrismRequest|PiercedPrismRequest|CanonicalRequest;
  if(move && owner && translatable(owner.archive) && !face && dims.length===3 && dims.some(n=>n!==0))
    request=owner.archive.version==="canonical"
      ? {...protocol,op:"translate",body:owner.archive.body,delta:dims as Pt}
      : {...owner.archive,op:"translate",delta:dims as Pt};
  else if(extrude && !owner && dims.length===1 && profiles.length===(holes?3:hole?2:1)) {
    const height=dims[0]!;
    if(work) {
      if(!isCanonicalKernelEnabled()) throw Error("CPlane requires the canonical B-Rep kernel.");
      request={...protocol,op:"createWorldProfile",shellId:newId,height,...cplaneProfile(profiles,height,cplane)};
    } else if(isCanonicalKernelEnabled()) {
      const rings=front ? frontProfile(profiles,height) : holes ? twoHoleRings(profiles,height) : hole ? holeRings(profiles,height) : {outer:profileRing(profiles[0],height)};
      request={...protocol,op:"createProfile",shellId:newId,height,...rings};
    } else if(front) throw Error("Front Hole requires the canonical B-Rep kernel.");
    else if(holes) throw Error("ExactExtrude Holes requires the canonical B-Rep kernel.");
    else request=hole ? holeRequest(profiles,height,newId) : profileRequest(profiles[0],height,newId);
  } else if(op!.toLowerCase()==="exactbox" && !owner && dims.length===3 && dims.every(x=>x>0)) {
    const box={op:"createBox",shellId:newId,dims:dims as Pt} as const;
    if(isCanonicalKernelEnabled()) {
      const v=([x,y,z]:Pt)=>({x,y,z});
      request={...protocol,...box,...(placement ? {placement:{
        origin:v(placement.origin),x_axis:v(placement.xAxis),y_axis:v(placement.yAxis),normal:v(placement.zAxis),
      }} : {})};
    } else request=placement ? {version:2,unit:"m",...box,placement} : {...base,...box};
  } else if(op!.toLowerCase()==="exactresize" && owner && dims.length===1 && dims[0]){
    const faceId=pickedFaceId(owner,face);
    if(capOnly && faceId!==owner.shellId+"/face/z+") throw Error("Pick the top face of the extrusion.");
    if(!faceId) throw Error(help);
    request=owner.archive.version==="canonical"
      ? {...protocol,op:"resizeFace",body:owner.archive.body,faceId,distance:dims[0]}
      : {...owner.archive,op:"resizeFace",faceId,distance:dims[0]};
  } else throw Error(usage);
  const result="protocolVersion" in request ? await canonical(request,layer) : await solve(request,layer);
  if(!current()) throw Error("Document or selection changed.");
  if(move && owner && (owner.volume!==result.owner.volume ||
      owner.triangleFaceIds.length!==result.owner.triangleFaceIds.length ||
      owner.triangleFaceIds.some((id,i)=>id!==result.owner.triangleFaceIds[i])))
    throw Error("Unexpected translation topology or volume.");
  return result;
}
