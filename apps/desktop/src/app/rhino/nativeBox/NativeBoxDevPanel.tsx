import {useLayoutEffect,useMemo,useState} from "react";
import {stopViewportToolKeys} from "../../../components/stopViewportToolKeys";
import {runCanonical} from "../../../api/canonicalKernel";
import {createNativeBoxPilot,pilotLabel,type PilotScope} from "./pilot";

function requestTemporaryDownload(bytes:Uint8Array){
  if(!navigator.userActivation?.isActive)throw Error("Explicit download gesture required");
  // The browser owns the destination. No project path or existing file
  // handle is available here. A random suggested basename avoids collisions.
  const url=URL.createObjectURL(new Blob([Uint8Array.from(bytes)],{type:"application/octet-stream"}));
  const a=document.createElement("a");
  try{
    a.href=url;
    a.download="TOMO3D-Native-Box-"+crypto.randomUUID()+".3dm";
    a.hidden=true;
    document.body.append(a);
    a.click();
  }finally{
    a.remove();
    window.setTimeout(()=>URL.revokeObjectURL(url),5000);
  }
}

export default function NativeBoxDevPanel({read,zh}:{read:()=>PilotScope;zh:boolean}){
  const pilot=useMemo(()=>createNativeBoxPilot(read,runCanonical,async bounds=>{
    const {encodeNativeBoxInMemory}=await import("./codecLoader");
    return encodeNativeBoxInMemory(bounds);
  },requestTemporaryDownload),[read]);
  type Prepared=Extract<Awaited<ReturnType<typeof pilot.prepare>>,{kind:"ready"}>;
  const [prepared,setPrepared]=useState<Prepared|null>(null);
  const [pending,setPending]=useState(false);
  const [status,setStatus]=useState("");
  useLayoutEffect(()=>{pilot.observe();});
  useLayoutEffect(()=>{
    const revoke=()=>pilot.invalidate();
    window.addEventListener("pagehide",revoke);
    return ()=>{revoke();window.removeEventListener("pagehide",revoke);};
  },[pilot]);
  const text=(cn:string,en:string)=>zh?cn:en;
  const heading=zh?pilotLabel:"Rhino native 3DM · pilot · certified box only";

  return <div data-native-box-dev role="group" aria-label={heading} onKeyDown={stopViewportToolKeys}
    style={{display:"flex",alignItems:"center",gap:8,flexWrap:"wrap",padding:"4px 8px"}}>
    <button type="button" disabled={pending} onClick={async()=>{
      setPrepared(null);setPending(true);
      setStatus(text("校验中…","Validating…"));
      try{
        const result=await pilot.prepare();
        if(result.kind==="ready"){
          setPrepared(result);
          setStatus(text("已校验。请点击下载临时副本。","Verified. Download a temporary copy if you want it."));
        }else setStatus(result.kind==="expired"?
          text("模型、选区或单位已变化；未下载。","Document, selection or units changed. Nothing downloaded."):
          text("仅支持当前会话中未涂材质的一个米制认证盒。未下载。","Only one current, unpainted, certified metre Box is supported. Nothing downloaded."));
      }finally{setPending(false);}
    }}>{heading}</button>
    <button type="button" disabled={!prepared} onClick={event=>{
      if(!prepared)return;
      const result=prepared.requestDownload(event.nativeEvent.isTrusted&&!!navigator.userActivation?.isActive);
      if(result!=="needs-gesture")setPrepared(null);
      setStatus(result==="download-requested"?
        text("已请求浏览器下载临时副本；工程未更改。","Browser download requested. Project unchanged."):
        result==="needs-gesture"?text("请亲自点击下载。","Click Download directly."):
        text("准备已失效或无法下载；未更改工程。","Preparation expired or unavailable. Project unchanged."));
    }}>{text("下载临时 3DM 副本","Download a temporary 3DM copy")}</button>
    <span role="status">{status}</span>
  </div>;
}
