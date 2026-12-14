import type { PrismBody, PlacedPrismBody } from "../../api/prismKernel";
import type { OpenRhinoProjectFile } from "../../core/projectIO";

export type ExactBox =
  | {version:1; unit:"m"; body: PrismBody}
  | {version:4; unit:"m"; body: PrismBody}
  | {version:3; unit:"m"; body: PrismBody}
  | {version:2; unit:"m"; body: PlacedPrismBody};
export type ExactOwner = {archive: ExactBox; volume:number; shellId:string; triangleFaceIds: string[]};

// Envelope only. No body or renderer is trusted before the kernel's read.
export function exactEnvelope(value: unknown, file: OpenRhinoProjectFile): [ExactBox] {
  const box = Array.isArray(value) && value.length===1 ? value[0] as ExactBox : undefined;
  // Unknown siblings may change placement or meaning; never discard them on read.
  const local = box?.version===2 ? box.body?.local : (box?.version===1 || box?.version===3 || box?.version===4) ? box.body : undefined;
  if (!box || typeof box!=="object" || Array.isArray(box) || Object.keys(box).length!==3 ||
      !["version","unit","body"].every(key=>Object.prototype.hasOwnProperty.call(box,key)) ||
      box.unit!=="m" || typeof local?.shellId!=="string" || (box.version===2 && !box.body.placement) ||
      !local.shellId || !local.solid || file.meshes.length!==1 ||
      file.meshes[0]?.id!==local.shellId || file.meshes[0].bakeSource || file.curves.length ||
      file.blocks?.length || file.groups?.length || file.subdCages?.length ||
      file.blockInstances?.length || file.historyLinks?.length)
    throw Error("Invalid exact prism project: one independent body in metres required.");
  return [box];
}
