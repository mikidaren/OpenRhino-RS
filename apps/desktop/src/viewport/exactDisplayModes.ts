import type {Material} from "three";
import type {DisplayMode} from "../types/blueprint";

export type ExactPresentationRole="surface"|"edge"|"curve"|"selectionSurface"|"selectionEdge";

/** Presentation only. Keep the resident object, face/edge ordinal, and
 * occlusion/pick policy unchanged for the same native revision. */
export function styleExactPresentation(mat:Material,mode:DisplayMode,role:ExactPresentationRole,baseOpacity=1){
  const surface=role==="surface"||role==="selectionSurface", edge=role==="edge";
  const xray=mode==="xray", ghost=mode==="ghosted";
  const hidden=(surface&&mode==="wireframe")||(edge&&mode==="rendered");
  if(role==="surface"){
    mat.polygonOffset=mode!=="rendered"&&!hidden;
    mat.polygonOffsetFactor=1;
    mat.polygonOffsetUnits=2;
  }
  mat.colorWrite=!hidden;
  mat.opacity=baseOpacity*(surface?(xray?.19:ghost?.47:1):(edge&&xray?.76:1));
  const transparent=mat.opacity<1;
  if(mat.transparent!==transparent){mat.transparent=transparent;mat.needsUpdate=true;}
  mat.depthWrite=!hidden&&!mat.transparent;
  mat.depthTest=!(xray&&(edge||role==="selectionEdge"));
  // XRay reveals canonical edges behind faces; never replace them with
  // render-only triangulation or grant hidden-entity edit authority.
}
