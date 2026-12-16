import {buildPackedCadWorkerIndex,packedCadTransferList,type PackedCadReply,type PackedCadRequest} from "./packedCadWorkerCore";

const thread=globalThis as unknown as {
  onmessage:((message:MessageEvent<PackedCadRequest>)=>void)|null;
  postMessage(reply:PackedCadReply,transfer?:ArrayBuffer[]):void;
};
thread.onmessage=({data})=>{
  let reply:PackedCadReply;
  try{reply=buildPackedCadWorkerIndex(data);}
  catch{reply={requestId:data.requestId,geometryRevision:data.geometryRevision,visibilityRevision:data.visibilityRevision,status:"failed"};}
  thread.postMessage(reply,packedCadTransferList(reply));
};
