import type {NativeWallThicknessBindingV1} from "../../types/blueprint";

/** The Blueprint retains only an immutable native relation, not cached dimensions.
 * Declared relations must survive project serialization unchanged. */
export function readNativeWallControlsV1(raw:unknown):NativeWallThicknessBindingV1[]|undefined {
  if(raw===undefined)return undefined;
  if(!Array.isArray(raw))throw Error("Invalid native wall controls.");
  const fields=["definition","object","body","negative_face","positive_face","axis","center_local_mm"] as const;
  return raw.map(row=>{
    if(!row||typeof row!=="object"||Array.isArray(row)||Object.keys(row).length!==fields.length||
      !fields.every(k=>Object.prototype.hasOwnProperty.call(row,k))||
      !fields.slice(0,5).every(k=>typeof row[k]==="string"&&row[k].trim().length>0)||
      (row.axis!=="x"&&row.axis!=="y")||!Number.isSafeInteger(row.center_local_mm))
      throw Error("Invalid immutable native wall control.");
    return {definition:row.definition,object:row.object,body:row.body,negative_face:row.negative_face,
      positive_face:row.positive_face,axis:row.axis,center_local_mm:row.center_local_mm};
  });
}