import {useEffect,useMemo,useRef,useState} from "react";
import type {ExactOutputsPreviewV2} from "../viewport/exactOutputsPreviewSceneV2";
import {createExactArrayDraftV2,type ExactArrayDraftReportV2} from "./exactArrayDraftV2";

export function useExactArrayDraftV2(report:ExactArrayDraftReportV2){
  const [view,present]=useState<ExactOutputsPreviewV2>(),live=useRef(report);
  live.current=report;
  const tool=useMemo(()=>createExactArrayDraftV2(present,(...args)=>live.current(...args)),[]);
  useEffect(()=>()=>{tool.cancel();},[tool]);
  return {view,tool};
}
