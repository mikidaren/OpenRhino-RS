import {buildMixedCadIndex,mixedCadReplyBuffers,type MixedCadJob,type MixedCadReply} from "./packedCadMixedTransfer";

const worker=globalThis as unknown as {
  onmessage:((event:MessageEvent<MixedCadJob>)=>void)|null;
  postMessage:(reply:MixedCadReply,transfer:ArrayBuffer[])=>void;
};
worker.onmessage=({data})=>{
  let reply:MixedCadReply;
  try{reply=buildMixedCadIndex(data);}
  catch{
    reply={status:"unsupported",requestId:data?.requestId??-1,issue:data?.issue??-1,
      geometryRevision:data?.geometryRevision??-1,visibilityRevision:data?.visibilityRevision??-1};
  }
  worker.postMessage(reply,mixedCadReplyBuffers(reply));
};
