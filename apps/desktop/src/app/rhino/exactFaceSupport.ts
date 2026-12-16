import {boxFaceSupport} from "../../api/canonicalBoxSide";
import type {SubObjectSelection} from "../../types/blueprint";
import type {DocumentOwner as ExactOwner} from "./canonicalArchive";

export type ExactFaceSupport = Readonly<{faceId:string;axis:0|1|2;upper:boolean}>;
const frameAxes=["x_axis","y_axis","normal"] as const;

/** Classify an unambiguous owned Box face. Triangles identify the face;
 * its directed B-Rep loop supplies the support. This grants no write lease. */
export function classifyExactFaceSupport(owner:ExactOwner,face:SubObjectSelection|null):ExactFaceSupport|undefined {
  if (owner.archive.version!=="canonical" || !face || face.kind!=="face" ||
      face.meshId!==owner.shellId || face.controlComponent) return;
  const body=owner.archive.body;
  if (body.shell.id!==owner.shellId) return;
  let faceId:string|undefined;
  for (const i of face.triangleIndices) {
    if (!Number.isSafeInteger(i) || i<0 || i>=owner.triangleFaceIds.length) return;
    const mapped=owner.triangleFaceIds[i];
    if (!mapped || (faceId!==undefined && mapped!==faceId)) return;
    faceId=mapped;
  }
  if (!faceId) return;
  const support=boxFaceSupport(body,faceId);
  if (!support || (body.shell.topFace===faceId)!==(support.axis===2 && support.upper)) return;
  const n=body.placement[frameAxes[support.axis]], sign=support.upper?1:-1;
  if (!(Math.hypot(face.normal[0]-sign*n.x,face.normal[1]-sign*n.y,face.normal[2]-sign*n.z)<1e-6)) return;
  return {faceId,...support};
}
