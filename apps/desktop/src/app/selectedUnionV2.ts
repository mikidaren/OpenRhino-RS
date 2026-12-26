import {exactBooleanPreviewScopeV2,type ExactBooleanReplacementCommandV2} from "./exactBooleanPreviewReceiptV2";
import {viewportInteractionGeneration} from "../rhino/interactionPreference";
import type {ExactBooleanRequestV2,ExactUnionRequestV2} from "./exactUnionDraftV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

type Selection=ReturnType<typeof createExactInteractionSelectionV2>;
type Owner={controller:ExactUnionRequestV2["controller"]&{canSave():boolean}};
type Ports={
  selection:Selection; owner():Owner|undefined; current():ExactUnionRequestV2["lease"]|undefined;
  published():KernelReadProjectionV2|undefined;planeVersion():number;blocked(id:string):boolean;
  binding():Pick<ReturnType<typeof bindKernelViewportV2>,"view"|"bodyEditSelection">|undefined;
  stage(req:ExactUnionRequestV2):void;report(level:"info"|"error",message:string):void;
};

/** Never filter a partially valid selection into a permitted edit. The kernel
 * alone establishes closedness, connectivity, and the exact output. */
export function startSelectedUnionV2(name:string,raw:string,authorized:(()=>boolean)|undefined,p:Ports){
  const snap=p.selection.get(),group=snap.group;
  if(name!=="BooleanUnion"||!group||group.bodies.length+group.curves.length+(group.points?.length??0)<3)return false;
  const owner=p.owner(),lease=p.current(),view=snap.view,binding=p.binding();
  const sv=p.selection.version,pv=p.planeVersion(),operands=group.bodies.map(hit=>hit.bodyId);
  const valid=()=>{
    const now=p.current();
    return !!owner&&owner===p.owner()&&!!lease&&!!now&&now.documentId===lease.documentId&&now.revision===lease.revision&&
      !!view&&view===p.published()&&!view.documentGraph&&view.unavailable.length===0&&view.documentId===lease.documentId&&view.revision===lease.revision&&
      p.selection.version===sv&&p.planeVersion()===pv&&!!authorized?.()&&!!binding&&binding===p.binding()&&binding.view===view&&
      group.bodies.every(hit=>!!binding.bodyEditSelection(hit)&&!p.blocked(hit.bodyId));
  };
  if(raw.trim()||!owner||!lease||!owner.controller.canSave()||group.curves.length||group.points?.length||
    operands.length<3||operands.length>16||new Set(operands).size!==operands.length||!valid()){
    p.report("error","BooleanUnion: select 3–16 distinct editable loose solid roots in a supported exact document.");return true;
  }
  p.stage({controller:owner.controller,lease,operands,current:valid,published(){
    if(owner===p.owner()&&p.selection.get()===snap)p.selection.clear();
  }});
  p.report("info","BooleanUnion: preparing the native replacement preview.");return true;
}

type BooleanOwner={controller:ExactBooleanRequestV2["controller"]&{canSave():boolean}};
type BooleanPorts=Omit<Ports,"owner"|"stage">&{owner():BooleanOwner|undefined;stage(req:ExactBooleanRequestV2):void};

/** Authenticate real whole-body receipts before the painter hides their
 * residents. The frozen authority pins selection, not the masked visibility
 * that is proved separately by the current renderer. */
export function startSelectedBooleanV2(name:string,command:ExactBooleanReplacementCommandV2,authorized:()=>boolean,p:BooleanPorts){
  const snap=p.selection.get(),owner=p.owner(),lease=p.current(),view=snap.view,binding=p.binding();
  const scope=view?exactBooleanPreviewScopeV2(command,view):undefined;
  const bodyHits=snap.group?.bodies??(snap.body?.intent==="body"?[snap.body.pick]:[]);
  const ids=new Set(bodyHits.map(x=>x.bodyId)),sv=p.selection.version,pv=p.planeVersion(),mode=viewportInteractionGeneration();
  const live=()=>{
    const now=p.current();
    return !!owner&&p.owner()===owner&&!!lease&&now?.documentId===lease.documentId&&now.revision===lease.revision&&
      !!view&&view===p.published()&&view.documentId===lease.documentId&&view.revision===lease.revision&&
      p.selection.version===sv&&p.planeVersion()===pv&&viewportInteractionGeneration()===mode&&authorized()&&
      !!binding&&p.binding()?.view===binding.view&&binding.view===view&&!!scope&&scope.operands.every(id=>!p.blocked(id));
  };
  if(!scope||!owner||!lease||!view||!binding||!owner.controller.canSave()||snap.curve||snap.subObjects?.length||
    snap.group?.curves.length||snap.group?.points?.length||ids.size!==scope.operands.length||ids.size!==bodyHits.length||
    scope.operands.some(id=>!ids.has(id))||!live()||bodyHits.some(hit=>!binding.bodyEditSelection(hit))){
    p.report("error",name+": select editable whole solids in the current document, then press Enter.");return true;
  }
  p.stage({controller:owner.controller,lease,name,command:scope.command,operands:scope.operands,source:view,current:live,published(){
    if(owner===p.owner()&&p.selection.get()===snap)p.selection.clear();
  }});
  p.report("info",name+": preparing the native replacement preview.");return true;
}
