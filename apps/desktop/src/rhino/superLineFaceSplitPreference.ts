import {useSyncExternalStore} from "react";
import {preloadSketchRectangleProjectCodec,readySketchRectangleProjectCodec} from "../app/sketchRectangleProjectCodec";

// A local editing preference, never trusted from an opened project or an
// imported options file. No build environment is needed for the user switch.
const key="tomo3d.superLineFaceSplit.v1";
const listeners=new Set<()=>void>();
// SSR cannot see a browser's opt-in. Use one stable off snapshot for the
// initial render so hydration can subscribe and read the client choice.
const serverSnapshot=Object.freeze({enabled:false});
const getServerSnapshot=()=>serverSnapshot;
function read(){try{return localStorage.getItem(key)==="1";}catch{return false;}}
let current=Object.freeze({enabled:read()});
function update(enabled:boolean){
  if(current.enabled===enabled)return;
  current=Object.freeze({enabled});
  listeners.forEach(notify=>notify());
}
function syncStoredPreference() {
  if(!read()){update(false);return;}
  if(readySketchRectangleProjectCodec()){update(true);return;}
  // Do not grant pointer ownership to this tab while its opt-in codec is cold.
  void preloadSketchRectangleProjectCodec().then(()=>update(read()),()=>update(false));
}
function onStorage(event:StorageEvent){
  if(event.key!==key&&event.key!==null)return;
  if(event.newValue!=="1")update(false); // Revoke even if another tab has already switched back on.
  syncStoredPreference();
}
function subscribe(notify:()=>void){
  listeners.add(notify);window.addEventListener("storage",onStorage);syncStoredPreference();
  return()=>{listeners.delete(notify);if(!listeners.size)window.removeEventListener("storage",onStorage);};
}
export function setSuperLineFaceSplitEnabled(enabled:boolean){
  try{localStorage.setItem(key,enabled?"1":"0");}
  catch{if(!enabled)update(false);return false;}
  update(enabled);return true;
}
export const superLineFaceSplitPreference=()=>current;
export const useSuperLineFaceSplitPreference=()=>useSyncExternalStore(subscribe,superLineFaceSplitPreference,getServerSnapshot);
