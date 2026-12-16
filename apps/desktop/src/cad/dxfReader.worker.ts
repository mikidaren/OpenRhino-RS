import { decodeDxfImport, DXF_ENCODING_ERROR } from "./decodeDxfImport";
import { parseDxfText, type CadParsedDocument } from "./tomoCad";

export type DxfReaderResponse = {ok:true; doc:CadParsedDocument} | {ok:false; error:string};

export type DxfReaderRequest=ArrayBuffer|{buffer:ArrayBuffer;auditMixed:true};
self.onmessage = ({ data }: MessageEvent<DxfReaderRequest>) => {
  let reply: DxfReaderResponse;
  try {
    const audited=!(data instanceof ArrayBuffer);
    const buffer=audited?data.buffer:data;
    reply = {ok:true, doc:parseDxfText(decodeDxfImport(new Uint8Array(buffer)),audited)};
  } catch (error) {
    reply = {ok:false, error:error instanceof Error && error.message === DXF_ENCODING_ERROR
      ? DXF_ENCODING_ERROR : "DXF reader failed"};
  }
  self.postMessage(reply);
};
