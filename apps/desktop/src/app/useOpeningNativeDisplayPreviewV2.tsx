import {useCallback,useEffect,useRef,useState,type ComponentType} from "react";
import type {NativeOpeningPreviewDriverV2,NativeOpeningPreviewV2} from "./nativeDisplayOpenV2";
import type {NativeDisplayIndexV2} from "./kernelReadProjectionV2";
import type {Tomo3DProjectFile} from "../core/projectIO";

export type OpeningNativeDisplayRequestV2={index:NativeDisplayIndexV2;metadata:Tomo3DProjectFile;cancelled:boolean;
  resolve:(driver:NativeOpeningPreviewDriverV2|undefined)=>void;close:()=>void};
export function useOpeningNativeDisplayPreviewV2(language:string){
  const active=useRef<OpeningNativeDisplayRequestV2>(),mounted=useRef(true);
  const [view,setView]=useState<{request:OpeningNativeDisplayRequestV2;Viewer:ComponentType<{request:OpeningNativeDisplayRequestV2;language:string}>}>();
  const presenter=useCallback<NativeOpeningPreviewV2>(async(index,metadata)=>{
    let Viewer:ComponentType<{request:OpeningNativeDisplayRequestV2;language:string}>;
    try{Viewer=(await import("../components/OpeningNativeDisplayPreviewV2")).default;}catch{return;}
    if(!mounted.current)return;
    return new Promise(resolve=>{
      if(active.current){active.current.cancelled=true;active.current.resolve(undefined);}
      const next:OpeningNativeDisplayRequestV2={index,metadata,cancelled:false,resolve,close:()=>{
        if(active.current===next){active.current=undefined;setView(undefined);}
      }};active.current=next;setView({request:next,Viewer});
    });
  },[]);
  useEffect(()=>{mounted.current=true;return ()=>{mounted.current=false;if(active.current){active.current.cancelled=true;active.current.resolve(undefined);active.current=undefined;}};},[]);
  return {presenter,dialog:view?<view.Viewer key={view.request.index.lease.documentId} request={view.request} language={language}/>:null};
}
