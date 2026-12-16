import type { InteractionProfile } from "../viewport/interactionProfile";
import { changeWorkspaceLayout, decodeWorkspaceLayoutPreferences, enterWorkspaceLayout,
  readWorkspaceLayoutPreferences, writeWorkspaceLayoutPreferences,
  type LiveWorkspaceLayout, type VisibleWorkspaceLayout } from "./workspaceLayoutPreference";

type LocalStore=Pick<Storage,"getItem"|"setItem">;

/** Thin optional host adapter; takes only UI state and has no document or
 * model gesture authority. The host applies the returned layout, never a
 * project snapshot. Explicit callers are the 3D/Split buttons and splitter. */
export function createWorkspaceLayoutLink(enabled:boolean,active:InteractionProfile,live:LiveWorkspaceLayout,openStorage:()=>LocalStore){
  if(!enabled)return null;
  let storage:LocalStore|undefined;
  try{storage=openStorage();}catch{/* policy may deny even the Storage getter */}
  let state=enterWorkspaceLayout(storage?readWorkspaceLayoutPreferences(storage):decodeWorkspaceLayoutPreferences(null),active,live);
  if(live.mode==="blueprint")state={...state,live};
  const initial=state.live;
  function reduce(current:LiveWorkspaceLayout,event:Parameters<typeof changeWorkspaceLayout>[1]){
    const result=changeWorkspaceLayout({...state,live:current},event);
    state=result.state;
    if(result.persist&&storage)writeWorkspaceLayoutPreferences(storage,state.prefs);
    return state.live;
  }
  return {
    initial,
    activate(profile:InteractionProfile,current:LiveWorkspaceLayout){
      const next=reduce(current,{kind:"activate",profile});
      // The renderer was already intentionally absent. Do not recreate
      // it (and reset its camera) as a side effect of choosing Controls.
      if(current.mode==="blueprint"){
        state={...state,live:current};
        return current;
      }
      return next;
    },
    choose(current:LiveWorkspaceLayout,mode:VisibleWorkspaceLayout){return reduce(current,{kind:"choose",mode});},
    commitSplit(current:LiveWorkspaceLayout,ratio:number){return reduce(current,{kind:"commit-split",ratio});},
  };
}

export type WorkspaceSplitterPress = Readonly<{
  pointerId:number; startX:number; startViewportWidth:number; totalWidth:number; initialRatio:number;
}>;

/** A split Handle release authorizes only a personal UI ratio; canceled or
 * foreign input cannot record a preference. Returning to the start is not
 * a resize, even if measured client widths differ from their flex ratio. */
export function workspaceSplitterRatioAt(press:WorkspaceSplitterPress,clientX:number):number{
  if(!Number.isFinite(clientX)||!Number.isFinite(press.totalWidth)||press.totalWidth<=0||Math.abs(clientX-press.startX)<2)
    return press.initialRatio;
  const width=Math.min(Math.max(press.startViewportWidth+clientX-press.startX,300),Math.max(360,press.totalWidth-360));
  return Math.min(.82,Math.max(.18,width/press.totalWidth));
}
export function finishWorkspaceSplitter(press:WorkspaceSplitterPress,pointerId:number,clientX:number,canceled:boolean){
  if(press.pointerId!==pointerId)return null;
  const ratio=canceled?press.initialRatio:workspaceSplitterRatioAt(press,clientX);
  return {ratio,save:!canceled&&ratio!==press.initialRatio};
}
