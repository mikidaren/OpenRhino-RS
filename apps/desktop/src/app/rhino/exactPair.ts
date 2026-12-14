import {isCanonicalKernelEnabled} from "../../api/canonicalKernel";
import type {CurveData} from "../../types/blueprint";
import {uid} from "../sceneHelpers";
import {ExactDocumentRegistry} from "./exactDocument";
import {profileRing} from "./prismProfile";

// Pair means two independent solids, never a hole or a boolean. Require a
// strict separating X or Y interval in authored AND display precision.
// Oblique disjoint profiles with overlapping bounds remain unsupported.
export async function solveExactPair(text:string,profiles:CurveData[],layer:string,
    current:()=>boolean,solve:typeof import("./prismPilot").exactCommand) {
  const usage="ExactExtrude 3 Pair (m): two separate closed XY polylines at Z=0; leave a clear X or Y gap.";
  const match=/^exactextrude\s+([+]?(?:\d+(?:\.\d*)?|\.\d+))\s+pair$/i.exec(text);
  if(!isCanonicalKernelEnabled()) throw Error("Pair requires the canonical B-Rep kernel.");
  if(!match || profiles.length!==2) throw Error(usage);
  const rings=profiles.map(c=>profileRing(c,Number(match[1]),usage));
  const separated=([0,1] as const).some(axis=>{
    const [a,b]=rings.map(r=>r.map(p=>Math.fround(p[axis])));
    return Math.max(...a!)<Math.min(...b!) || Math.max(...b!)<Math.min(...a!);
  });
  if(!separated) throw Error(usage);

  const results=[];
  for(const profile of profiles){
    if(!current()) return;
    const id=uid("body");
    const result=await solve("ExactExtrude "+match[1],layer,id,null,null,current,[profile]);
    if(!current()) return;
    const {owner,mesh}=result;
    if(owner.archive.version!=="canonical" || owner.shellId!==id || mesh.id!==id ||
        mesh.layer!==layer || mesh.indices.length!==owner.triangleFaceIds.length*3)
      throw Error("Invalid exact Pair receipt.");
    results.push(result);
  }
  // Construction validates distinct identities and the combined read budget.
  return {exactRegistry:ExactDocumentRegistry.from(results.map(r=>r.owner)),
    sceneMeshes:results.map(r=>r.mesh)};
}
