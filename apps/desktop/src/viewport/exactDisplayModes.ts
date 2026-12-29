import type {Material} from "three";
import type {DisplayMode} from "../types/blueprint";

export type ExactPresentationRole="surface"|"edge"|"curve"|"selectionSurface"|"selectionEdge";

/** Presentation only. Keep the resident object, face/edge ordinal, and
 * occlusion/pick policy unchanged for the same native revision. */
export function styleExactPresentation(mat:Material,mode:DisplayMode,role:ExactPresentationRole,baseOpacity=1){
  const surface=role==="surface"||role==="selectionSurface", edge=role==="edge";
  const xray=mode==="xray", ghost=mode==="ghosted";
  const selectionOnlyEdge=mode==="rendered"||mode==="arctic";
  const hidden=(surface&&mode==="wireframe")||(edge&&selectionOnlyEdge);
  if(role==="surface"){
    mat.polygonOffset=!selectionOnlyEdge&&!hidden;
    mat.polygonOffsetFactor=1;
    mat.polygonOffsetUnits=2;
  }
  mat.colorWrite=!hidden;
  const arcticInk=mode==="arctic"||mode==="technical"||mode==="pen"||mode==="artistic"||mode==="monochrome"||mode==="concept";
  if("color" in mat&&mat.color&&typeof (mat.color as {setHex?:(h:number)=>void;getHex?:()=>number}).setHex==="function"){
    const c=mat.color as {setHex:(h:number)=>void;getHex?:()=>number};
    if(arcticInk){
      if(mat.userData.exactBaseColorHex===undefined&&typeof c.getHex==="function"){
        mat.userData.exactBaseColorHex=c.getHex();
      }
      if(role==="surface")c.setHex(mode==="technical"||mode==="pen"?0xe8edf2:mode==="monochrome"?0xd0d4da:mode==="concept"?0xd9e1eb:0xf4f5f7);
      else if(edge)c.setHex(mode==="pen"||mode==="artistic"?0x1e242c:0x2b3644);
    }else if(typeof mat.userData.exactBaseColorHex==="number"){
      c.setHex(mat.userData.exactBaseColorHex);
      delete mat.userData.exactBaseColorHex;
    }
  }
  mat.opacity=baseOpacity*(surface?(xray?.19:ghost?.47:1):(edge&&xray?.76:1));
  const transparent=mat.opacity<1;
  if(mat.transparent!==transparent){mat.transparent=transparent;mat.needsUpdate=true;}
  mat.depthWrite=!hidden&&!mat.transparent;
  mat.depthTest=!(xray&&(edge||role==="selectionEdge"));
  // XRay reveals canonical edges behind faces; never replace them with
  // render-only triangulation or grant hidden-entity edit authority.
}
