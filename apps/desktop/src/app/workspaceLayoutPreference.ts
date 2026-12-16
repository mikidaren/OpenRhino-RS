import type { InteractionProfile } from "../viewport/interactionProfile";
import type { LayoutMode } from "./types";

/** Local workbench chrome only. DocumentStore, camera, selection and tool
 * generations deliberately do not belong to this preference. */
export const WORKSPACE_LAYOUT_KEY = "tomo3d.workspace-layout.v1";
export type VisibleWorkspaceLayout = Extract<LayoutMode,"split"|"viewport">;
type LayoutCard = Readonly<{mode?:VisibleWorkspaceLayout;ratio?:number}>;
export type WorkspaceLayoutPreferences = Readonly<{
  version:1;
  profiles:Readonly<Partial<Record<InteractionProfile,LayoutCard>>>;
}>;
export type LiveWorkspaceLayout = Readonly<{mode:LayoutMode;ratio:number}>;
export type WorkspaceLayoutState = Readonly<{
  active:InteractionProfile;
  live:LiveWorkspaceLayout;
  prefs:WorkspaceLayoutPreferences;
}>;
type Event =
  | {kind:"activate";profile:InteractionProfile}
  | {kind:"choose";mode:LayoutMode}
  | {kind:"commit-split";ratio:number}
  | {kind:"show-temporarily";mode:LayoutMode};
type Change = {state:WorkspaceLayoutState;persist:boolean};
const empty:WorkspaceLayoutPreferences = Object.freeze({version:1,profiles:Object.freeze({})});
const hasVisibleViewport=(value:unknown):value is VisibleWorkspaceLayout=>value==="split"||value==="viewport";
const validRatio=(value:unknown):value is number=>typeof value==="number"&&Number.isFinite(value)&&value>=.18&&value<=.82;
const record=(value:unknown):value is Record<string,unknown>=>!!value&&typeof value==="object"&&!Array.isArray(value);

export function decodeWorkspaceLayoutPreferences(raw:string|null):WorkspaceLayoutPreferences{
  if(!raw)return empty;
  try{
    const parsed:unknown=JSON.parse(raw);
    if(!record(parsed)||parsed.version!==1||!record(parsed.profiles))return empty;
    const profiles:Partial<Record<InteractionProfile,LayoutCard>>={};
    for(const name of ["rhino","sketchup"] as const){
      const source=parsed.profiles[name];
      if(!record(source))continue;
      const mode=hasVisibleViewport(source.mode)?source.mode:undefined;
      const ratio=validRatio(source.ratio)?source.ratio:undefined;
      if(mode!==undefined||ratio!==undefined)profiles[name]=Object.freeze({
        ...(mode===undefined?{}:{mode}),...(ratio===undefined?{}:{ratio}),
      });
    }
    return Object.freeze({version:1,profiles:Object.freeze(profiles)});
  }catch{return empty;}
}

type StorageRead=Pick<Storage,"getItem">;
type StorageWrite=Pick<Storage,"setItem">;
export function readWorkspaceLayoutPreferences(storage:StorageRead):WorkspaceLayoutPreferences{
  try{return decodeWorkspaceLayoutPreferences(storage.getItem(WORKSPACE_LAYOUT_KEY));}
  catch{return empty;}
}
export function writeWorkspaceLayoutPreferences(storage:StorageWrite,prefs:WorkspaceLayoutPreferences):boolean{
  try{
    // Store both sparse cards in one write. Never mirror unrelated state to
    // the Controls key or write a model snapshot to storage.
    const normalized=decodeWorkspaceLayoutPreferences(JSON.stringify(prefs));
    storage.setItem(WORKSPACE_LAYOUT_KEY,JSON.stringify(normalized));
    return true;
  }catch{return false;}
}

function restoreLayout(prefs:WorkspaceLayoutPreferences,profile:InteractionProfile,current:LiveWorkspaceLayout):LiveWorkspaceLayout{
  const card=prefs.profiles[profile];
  if(!card)return current;
  return {mode:card.mode??current.mode,ratio:card.ratio??current.ratio};
}

/** The host supplies its current (including legacy, if present) layout. A
 * new/partial profile card inherits the current value, never guesses one. */
export function enterWorkspaceLayout(prefs:WorkspaceLayoutPreferences,active:InteractionProfile,current:LiveWorkspaceLayout):WorkspaceLayoutState{
  return {prefs,active,live:restoreLayout(prefs,active,current)};
}

export function changeWorkspaceLayout(state:WorkspaceLayoutState,event:Event):Change{
  const unchanged={state,persist:false};
  if(event.kind==="activate"){
    if(event.profile===state.active)return unchanged;
    return {state:{...state,active:event.profile,live:restoreLayout(state.prefs,event.profile,state.live)},persist:false};
  }
  if(event.kind==="show-temporarily"||(event.kind==="choose"&&event.mode==="blueprint")){
    // A direct Blueprint-only choice may still be shown by the host; it never
    // becomes a remembered workspace card that could unmount the 3D canvas.
    return event.mode===state.live.mode?unchanged:{state:{...state,live:{...state.live,mode:event.mode}},persist:false};
  }
  const previous=state.prefs.profiles[state.active];
  let live:LiveWorkspaceLayout,card:LayoutCard;
  if(event.kind==="choose"){
    if(!hasVisibleViewport(event.mode))return unchanged;
    live={...state.live,mode:event.mode};
    card={...previous,mode:event.mode};
  }else{
    // Only the splitter's real commit edge may call this, not pointermove,
    // pointercancel, automatic fit, or a programmatic panel reveal.
    if(state.live.mode!=="split"||!validRatio(event.ratio))return unchanged;
    live={...state.live,ratio:event.ratio};
    card={...previous,ratio:event.ratio};
  }
  if(previous?.mode===card.mode&&previous?.ratio===card.ratio){
    return live.mode===state.live.mode&&live.ratio===state.live.ratio?unchanged:{state:{...state,live},persist:false};
  }
  const profiles={...state.prefs.profiles,[state.active]:Object.freeze(card)};
  return {state:{...state,live,prefs:Object.freeze({version:1,profiles:Object.freeze(profiles)})},persist:true};
}
