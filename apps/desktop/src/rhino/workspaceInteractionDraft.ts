import type { InteractiveSessionState } from "../types/blueprint";

type Picker=Pick<InteractiveSessionState,"commandName"|"sketchPencil">;
type Drafts={picker:Picker|null;painting:boolean;sampling:boolean};
type Retire={picker:()=>void;painting:()=>void;sampling:()=>void};

export const isWorkspaceProfileDraft=(picker:Picker|null)=>!!picker&&
  (picker.sketchPencil||picker.commandName==="Arc"||picker.commandName==="ArcCenter"||picker.commandName==="ComponentInsert");

/** Changing controls does not edit the current document. Only retire draft
 * tools that belong to the outgoing profile, not typed Rhino workflows. */
export function retireWorkspaceInteractionDraft(drafts:Drafts,retire:Retire){
  if(isWorkspaceProfileDraft(drafts.picker))retire.picker();
  if(drafts.painting)retire.painting();
  if(drafts.sampling)retire.sampling();
}

/** A browser dblclick can span a mode change even if an individual old
 * pointerup was rejected. Group edit requires two current ordinary picks. */
export function createWorkspaceGroupClickSeries(){
  let owner=-1;
  let count=0;
  return {
    record(generation:number){
      count=owner===generation?Math.min(count+1,2):1;
      owner=generation;
    },
    consume(generation:number){
      if(owner!==generation||count!==2)return false;
      count=0;
      return true;
    },
    retire(){count=0;},
  };
}
