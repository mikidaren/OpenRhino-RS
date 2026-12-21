import type {Group,Raycaster} from "three";
import type {ProtectedObjectReceipt} from "../app/protectedObjectPick";

/** Never search the model or normal pick records. The only admitted records
 * are the marked preview objects of this exact command's private lease. */
export function protectedObjectRay(ray:Raycaster,preview:Group,marker:object,lineTolerance:number){
  const candidates=preview.children.filter(object=>{
    const receipt=object.userData.protectedObject as ProtectedObjectReceipt|undefined;
    return receipt?.marker===marker;
  });
  if(!candidates.length)return undefined;
  const previous=ray.params.Line.threshold;
  ray.params.Line.threshold=lineTolerance;
  try{
    const nearest=ray.intersectObjects(candidates,false)[0];
    return nearest?.object.userData.protectedObject as ProtectedObjectReceipt|undefined;
  }finally{ray.params.Line.threshold=previous;}
}
