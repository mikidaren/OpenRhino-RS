import type {TomoAiApplySource} from "../api/kernelSessionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {Visibility} from "../scenes/model";

export function nativeTomoAiSourceMatchesV2(source:TomoAiApplySource|undefined,view:KernelReadProjectionV2|undefined|null,
  currentSelection:()=>readonly string[]):boolean{
  if(!source||!view||source.documentId!==view.documentId||source.revision!==view.revision)return false;
  if(source.selectionVersion===undefined)return true;
  const now=new Set(currentSelection()),before=new Set(source.selectionIds);
  return now.size===before.size&&source.selectionIds.every(id=>now.has(id));
}

type Mask={runId:string;documentId:string;revision:number;byId:Readonly<Record<string,boolean>>;byName:Readonly<Record<string,boolean>>};
let inspection:Mask|undefined;
const listeners=new Set<()=>void>();
function update(next:Mask|undefined){
  if(inspection===next)return;
  inspection=next;listeners.forEach(fn=>fn());
}
export const subscribeNativeTomoAiInspection=(fn:()=>void)=>{listeners.add(fn);return()=>{listeners.delete(fn);};};
export const readNativeTomoAiInspection=()=>inspection;
export function openNativeTomoAiInspection(runId:string,view:KernelReadProjectionV2){
  if(inspection?.runId===runId&&inspection.documentId===view.documentId&&inspection.revision===view.revision)return;
  update({runId,documentId:view.documentId,revision:view.revision,byId:{},byName:{}});
}
export function closeNativeTomoAiInspection(runId:string){
  if(inspection?.runId===runId)update(undefined);
}
export function clearStaleNativeTomoAiInspection(view:KernelReadProjectionV2|undefined|null){
  if(inspection&&(view?.documentId!==inspection.documentId||view.revision!==inspection.revision))update(undefined);
}
export function setNativeTomoAiInspectionLayer(view:KernelReadProjectionV2,name?:string):boolean{
  if(!inspection||inspection.documentId!==view.documentId||inspection.revision!==view.revision||view.documentGraph?.status!=="ready")return false;
  const {layers}=view.documentGraph;
  const targets=name===undefined?layers:layers.filter(l=>l.name===name);
  if(!targets.length||name!==undefined&&targets.length!==1)return false;
  const byId={...inspection.byId},byName={...inspection.byName};
  for(const l of targets)byName[l.name]=byId[l.id]=name===undefined||!(byId[l.id]??l.visible);
  update({...inspection,byId,byName});return true;
}
export function applyNativeTomoAiInspectionVisibility(view:KernelReadProjectionV2|undefined,visibility:Visibility|undefined,mask:Mask|undefined){
  return mask&&view?.documentId===mask.documentId&&view.revision===mask.revision&&Object.keys(mask.byId).length
    ?{...visibility,layers:{...visibility?.layers,...mask.byId}}:visibility;
}
