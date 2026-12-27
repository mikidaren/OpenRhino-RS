import {useEffect,useState,type MutableRefObject} from "react";
import type {createCadReferenceRenderOwner} from "./cadReferenceRenderOwner";
import type {NativeDwgOverlayView} from "./nativeDwgReferenceOverlay";
import type {CameraPreset} from "../types/blueprint";

/** Reference-only presentation, owned by the existing CAD scene sibling. */
export function useNativeDwgReferenceOverlay(owner:MutableRefObject<ReturnType<typeof createCadReferenceRenderOwner>|null>,view:NativeDwgOverlayView|undefined,fitAll:(preset:boolean)=>void,setPreset:((preset:CameraPreset)=>void)|undefined,invalidate:()=>void){
  const [ready,setReady]=useState(false);
  useEffect(()=>{const current=owner.current;if(!current)return;try{const first=current.setNativeDwg(view);setReady(!!view?.shown);if(first){setPreset?.("top");fitAll(false);}invalidate();}catch{current.setNativeDwg(undefined);setReady(false);invalidate();}},[owner,view,fitAll,setPreset,invalidate]);
  return ready;
}