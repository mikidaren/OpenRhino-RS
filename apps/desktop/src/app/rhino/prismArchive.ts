import type { PrismBody } from "../../api/prismKernel";
import type { OpenRhinoProjectFile } from "../../core/projectIO";

export type ExactBox = {version:1; unit:"m"; body: PrismBody};
export type ExactOwner = {archive: ExactBox; triangleFaceIds: string[]};

// Envelope only. No body or renderer is trusted before the kernel's read.
export function exactEnvelope(value: unknown, file: OpenRhinoProjectFile): [ExactBox] {
  const box = Array.isArray(value) && value.length===1 ? value[0] as ExactBox : undefined;
  if (!box || box.version!==1 || box.unit!=="m" || typeof box.body?.shellId!=="string" ||
      !box.body.shellId || !box.body.solid || file.meshes.length!==1 ||
      file.meshes[0]?.id!==box.body.shellId || file.meshes[0].bakeSource || file.curves.length ||
      file.blocks?.length || file.groups?.length || file.subdCages?.length ||
      file.blockInstances?.length || file.historyLinks?.length)
    throw Error("Invalid exact box project: one independent body in metres required.");
  return [box];
}
