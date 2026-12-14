import { runPrismCommand, type PrismRequest } from "../../api/prismKernel";
import type { TriMeshData, SubObjectSelection } from "../../types/blueprint";
import type { ExactOwner } from "./prismArchive";
import type { OpenRhinoProjectFile } from "../../core/projectIO";

const base = {version:1,unit:"m"} as const;
const help = "ExactBox 6 4 3 (empty scene, m) / Ctrl+Shift+click a face → ExactResize -1 (m)";
type Output={mesh:TriMeshData; owner:ExactOwner; message:string};
async function solve(request:PrismRequest,layer:string):Promise<Output> {
  const reply=await runPrismCommand(request);
  if(!reply.ok) throw Error("Rust Prism: " + reply.error);
  const {body,mesh,topology,triangleFaceIds}=reply;
  const faces = new Set(topology.faces.map(f=>f.faceId));
  if(faces.size!==6 || triangleFaceIds.length!==12 ||
      [...faces].some(id=>triangleFaceIds.filter(s=>s===id).length!==2))
    throw Error("Invalid face map.");
  return {mesh:{...mesh,layer},owner:{archive:{...base,body},triangleFaceIds},
    message:"Rust Prism · "+topology.volume+" m³ · "+(request.op==="resizeFace"?request.faceId:help)};
}

export async function restoreExact(file:OpenRhinoProjectFile) {
  const record=file.exactBodies?.[0];
  if(!record) return null;
  const {mesh,owner}=await solve({...base,op:"read",body:record.body},file.meshes[0]!.layer);
  file.meshes=[mesh]; // saved triangles are never the authority
  return owner;
}
export function pickedFaceId(owner:ExactOwner,face:SubObjectSelection|null){
  if(!face || face.kind!=="face" || face.controlComponent ||
      face.meshId!==owner.archive.body.shellId || !face.triangleIndices.length) return;
  const ids=face.triangleIndices.map(i=>owner.triangleFaceIds[i]);
  return ids.every(id=>id===ids[0]) ? ids[0] : undefined;
}
export async function exactCommand(text:string, layer:string, newId:string,
    owner:ExactOwner|null,face:SubObjectSelection|null, current:()=>boolean) {
  const [op,...args]=text.trim().split(/\s+/);
  const dims=args.map(Number);
  if(!current() || !dims.every(Number.isFinite) ||
    !args.every(t=>/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(t))) throw Error(help);
  let request:PrismRequest;
  if(op!.toLowerCase()==="exactbox" && !owner && dims.length===3 && dims.every(x=>x>0))
    request={...base,op:"createBox",shellId:newId,dims:dims as [number,number,number]};
  else if(op!.toLowerCase()==="exactresize" && owner && dims.length===1 && dims[0]){
    const faceId=pickedFaceId(owner,face);
    if(!faceId) throw Error(help);
    request={...base,op:"resizeFace",body:owner.archive.body,faceId,distance:dims[0]};
  } else throw Error(help);
  const result=await solve(request,layer);
  if(!current()) throw Error("Document or selected face changed.");
  return result;
}
