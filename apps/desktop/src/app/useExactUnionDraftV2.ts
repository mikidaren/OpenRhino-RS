import {useEffect,useMemo,useRef,useState} from "react";
import type {ExactUnionReplacementV2} from "../viewport/exactUnionReplacementSceneV2";
import {createExactUnionDraftV2} from "./exactUnionDraftV2";

export function useExactUnionDraftV2(report:Parameters<typeof createExactUnionDraftV2>[1]){
  const [view,present]=useState<ExactUnionReplacementV2>(),live=useRef(report);live.current=report;
  const tool=useMemo(()=>createExactUnionDraftV2(present,(...args)=>live.current(...args)),[]);
  useEffect(()=>{
    // A shared repeat/finish callback can also come from RMB, scripts or Space.
    // The destructive replacement deliberately accepts only a fresh physical Enter.
    const key=(e:KeyboardEvent)=>{
      if(!tool.active()||!e.isTrusted||e.defaultPrevented||e.isComposing||e.keyCode===229||
        e.key!=="Enter"||e.altKey||e.metaKey||e.ctrlKey||e.shiftKey||
        document.querySelector('dialog[open],[aria-modal="true"]:not([hidden])'))return;
      const target=e.target;
      if(!(target instanceof HTMLElement)||target!==document.activeElement&&target!==document.body)return;
      const input=target instanceof HTMLInputElement&&target.matches(".command-bar__input")&&target.value==="";
      if(!input&&target!==document.body&&!target.matches(".viewport3d,.viewport3d-canvas,canvas"))return;
      e.preventDefault();e.stopImmediatePropagation();
      if(!e.repeat)tool.enter();
    };
    const blur=()=>{tool.cancel(true);};
    window.addEventListener("keydown",key,true);window.addEventListener("blur",blur);
    return ()=>{window.removeEventListener("keydown",key,true);window.removeEventListener("blur",blur);tool.cancel();};
  },[tool]);
  return {view,tool};
}
