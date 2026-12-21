import { useEffect,useLayoutEffect,useRef } from "react";
import { bindGlobalKeyboard,type GlobalKeyboardPorts } from "./globalKeyboard";

export function useGlobalKeyboard(ports:GlobalKeyboardPorts){
  const latest=useRef(ports);
  useLayoutEffect(()=>{latest.current=ports;},[ports]);
  const pointerOwner=useRef<{pane:HTMLElement;session:object;active:Element|null}|null>(null);
  const pencilEscapeHeld=useRef(false);
  // One DOM listener owns a physical press until keyup/blur, even if a
  // successful binding fires React state changes during that same press.
  useEffect(()=>bindGlobalKeyboard(()=>({...latest.current,pointerOwner,pencilEscapeHeld})),[]);
}
