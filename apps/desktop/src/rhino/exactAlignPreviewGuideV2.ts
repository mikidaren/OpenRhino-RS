import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {CPlanePt} from "../viewport/cplane";
type Triple = readonly [number,number,number];
export type AlignGuideSessionV2 = InteractiveSessionState & {
  exactAlignGuide?:(cursor:CPlanePt)=>{origin:Triple;direction:Triple}|undefined;
};
type Guide = InteractivePreview["guideLines"][number] & {infiniteDirection:Triple};
/** A private display overlay: valid only while its command owns this capture.
 * Authored geometry and the serialized session/document never contain it. */
export function exactAlignPreviewGuideV2(session:AlignGuideSessionV2,cursor:CPlanePt):Guide|undefined {
  const line=session.exactAlignGuide?.(cursor);
  if(!line)return;
  const from=[...line.origin] as CPlanePt,to=from.map((v,i)=>v+line.direction[i]!) as CPlanePt;
  return {from,to,infiniteDirection:line.direction,dashed:false};
}
