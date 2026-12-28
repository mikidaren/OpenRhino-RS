import {useRef} from "react";
import {sanitizeReferenceImages,type ReferenceImage} from "../core/referenceImage";
import type {Pair} from "../core/floorReferenceBinding";
export type FloorUnderlayPort=ReturnType<typeof useDwgFloorUnderlays>;
type Edit={before:ReferenceImage[];after:ReferenceImage[]};
const floor=(rows:readonly ReferenceImage[])=>rows.filter(r=>!!r.dwgFloorBinding);
const last=<T,>(rows:readonly T[])=>rows[rows.length-1];
const same=(a:readonly ReferenceImage[],b:readonly ReferenceImage[])=>a.length===b.length&&a.every((r,i)=>r===b[i]);
/** Replace only the same source crop on the same floor, never another
 * discipline's underlay on that floor or another visible floor. */
export function mergeFloorUnderlay(current:readonly ReferenceImage[],image:ReferenceImage){
  if(!image.dwgFloorBinding)throw Error("No source-bound floor mapping.");
  const candidate=image.dwgFloorBinding;
  const previous=current.find(r=>r.dwgFloorBinding?.level===candidate.level&&r.dwgFloorBinding?.sourceSha256===candidate.sourceSha256&&r.dwgFloorBinding?.sheetId===candidate.sheetId);
  return [...current.filter(r=>r!==previous),{...image,id:previous?.id??image.id}];
}
export function useDwgFloorUnderlays(session:object,images:ReferenceImage[],read:()=>ReferenceImage[],publish:(next:ReferenceImage[])=>boolean,focus:(image:ReferenceImage)=>void,editPosition:(image:ReferenceImage)=>void){
  // Reference-only history is deliberately independent of native geometry Undo/Redo.
  const state=useRef<{session:object;undo:Edit[];redo:Edit[]}>({session,undo:[],redo:[]});
  if(state.current.session!==session)state.current={session,undo:[],redo:[]};
  const h=state.current,rows=floor(images);
  const apply=(next:ReferenceImage[])=>{
    if(state.current.session!==session)throw Error("Project changed before the underlay was updated.");
    const current=read(),all=[...current.filter(r=>!r.dwgFloorBinding),...next];
    const valid=sanitizeReferenceImages(all);
    if(valid?.length!==all.length)throw Error("Reference image budget or placement is invalid. Remove an older underlay or adjust its mapping.");
    if(!publish(all))throw Error("Reference metadata could not be updated in the current project.");
  };
  function edit(next:ReferenceImage[]){
    const before=floor(read());if(same(before,next))return;
    if(h.undo.length&&!same(last(h.undo)!.after,before))h.undo=[];h.redo=[];
    apply(next);h.undo.push({before,after:next});
  }
  const canUndo=!!h.undo.length&&same(last(h.undo)!.after,rows),canRedo=!!h.redo.length&&same(last(h.redo)!.before,rows);
  const latestTargets:Pair|undefined=last(rows.filter(r=>r.dwgFloorBinding?.mappingState==="user_confirmed_nominal"))?.dwgFloorBinding?.worldAnchorsM;
  return {rows,latestTargets,canUndo,canRedo,bind(image:ReferenceImage){
    edit(mergeFloorUnderlay(floor(read()),image));
  },unlock(id:string){
    const current=floor(read()),item=current.find(r=>r.id===id);if(!item)return;
    const unlocked={...item,dwgFloorBinding:{...item.dwgFloorBinding!,mappingState:"manual_modified" as const}};
    edit(current.map(r=>r.id===id?unlocked:r));editPosition(unlocked);
  },show(id:string){
    const current=floor(read()),item=current.find(r=>r.id===id);if(!item)return;
    edit(current.map(r=>r.id===id&&!r.visible?{...r,visible:true}:r));focus(item);
  },setVisible(id:string,visible:boolean){edit(floor(read()).map(r=>r.id===id&&r.visible!==visible?{...r,visible}:r));},setOpacity(id:string,opacity:number){if(!Number.isFinite(opacity)||opacity<0||opacity>1)return;edit(floor(read()).map(r=>r.id===id&&r.opacity!==opacity?{...r,opacity}:r));},hide(){edit(floor(read()).map(r=>r.visible?{...r,visible:false}:r));},
  remove(id:string){edit(floor(read()).filter(r=>r.id!==id));},
  undo(){const e=last(h.undo);if(!e||!same(e.after,floor(read())))return;apply(e.before);h.undo.pop();h.redo.push(e);},
  redo(){const e=last(h.redo);if(!e||!same(e.before,floor(read())))return;apply(e.after);h.redo.pop();h.undo.push(e);}};
}
