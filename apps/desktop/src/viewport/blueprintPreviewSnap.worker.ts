import {buildSnapCandidates} from "./osnap";
import {movePreparedSnapPointIndex} from "./snapPointIndex";
import {packPreviewSnapReply,unpackPreviewSnapMeshes,type PackedPreviewSnapMeshes} from "./blueprintPreviewSnapWire";
self.onmessage=({data}:MessageEvent<PackedPreviewSnapMeshes>)=>{
  const points=buildSnapCandidates(unpackPreviewSnapMeshes(data),[],new Set());
  const reply=packPreviewSnapReply(points,movePreparedSnapPointIndex(points));
  const transfer=[reply.xyz.buffer as ArrayBuffer,reply.kinds.buffer as ArrayBuffer,...(reply.index?[reply.index.order.buffer as ArrayBuffer]:[])];
  self.postMessage(reply, {transfer});
};
