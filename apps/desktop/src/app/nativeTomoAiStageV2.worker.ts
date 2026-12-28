import {createNativeTomoAiStageProjector,type StageKey} from "./nativeTomoAiStageProjectionV2";
const project=createNativeTomoAiStageProjector();
self.addEventListener("message",(event:MessageEvent<{requestId:number;key:StageKey;baseSequence:number|null;bytes:ArrayBuffer}>)=>{
  const {requestId,key,baseSequence,bytes}=event.data;
  try{
    const raw=JSON.parse(new TextDecoder("utf-8",{fatal:true}).decode(bytes));
    self.postMessage({delta:project(key,baseSequence,raw),requestId});
  }catch{
    self.postMessage({requestId});
  }
});
