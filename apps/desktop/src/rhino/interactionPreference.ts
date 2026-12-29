import { useSyncExternalStore } from "react";
import type { InteractionProfile } from "../viewport/interactionProfile";

// Navigation belongs to the person, never to the project or its undo history.
const key = "tomo3d.viewportInteraction.v1";
const listeners = new Set<() => void>();
export type ViewportInteractionTransition = Readonly<{before:InteractionProfile;after:InteractionProfile;generation:number}>;
const transitions = new Set<(change:ViewportInteractionTransition)=>void>();
function read(): InteractionProfile {
  try { return localStorage.getItem(key) === "sketchup" ? "sketchup" : "rhino"; }
  catch { return "rhino"; }
}
let current = read();
let generation = 0;
function update(next: InteractionProfile) {
  if (next === current) return;
  const before=current;
  current=next;
  const change={before,after:next,generation:++generation};
  // A physical gesture may finish before React renders the drawer again,
  // or after switching away and back within one React batch.
  transitions.forEach(retire=>{try{retire(change);}catch{/* isolate subscriber failure */}});
  listeners.forEach(notify=>{try{notify();}catch{/* isolate subscriber failure */}});
}
function onStorage(event: StorageEvent) {
  if (event.key === key || event.key === null) update(read());
}
function observe<T>(set:Set<T>,listener:T) {
  set.add(listener);
  if(typeof window!=="undefined")window.addEventListener("storage",onStorage);
  return ()=>{
    set.delete(listener);
    if(typeof window!=="undefined"&&!listeners.size&&!transitions.size)window.removeEventListener("storage",onStorage);
  };
}
const subscribe = (notify:()=>void)=>observe(listeners,notify);
export const subscribeViewportInteractionTransition=(retire:(change:ViewportInteractionTransition)=>void)=>observe(transitions,retire);
export const viewportInteractionGeneration=()=>generation;
export const isCurrentViewportGesture=(started:number)=>started===generation;
export function setViewportInteractionProfile(next: InteractionProfile): boolean {
  let persisted = true;
  try { localStorage.setItem(key, next); }
  catch { persisted = false; }
  update(next);
  return persisted;
}
export const viewportInteractionProfile = () => current;
export const useViewportInteractionProfile = () => useSyncExternalStore(subscribe, viewportInteractionProfile);
