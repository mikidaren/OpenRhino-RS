import {examine} from "./multiview-core.mjs";
import * as verifiedPortableNormalizer from "./sheet-evidence-browser.mjs";
const MAX_BYTES=16*1024*1024;
function freeze(value){
  if(value&&typeof value==="object"&&!Object.isFrozen(value)){
    Object.values(value).forEach(freeze);
    Object.freeze(value);
  }
  return value;
}
/** Pure module-worker body, not a host. Consumer must bind local source
 * bytes to the currently adopted file/sheet and reject stale replies. */
export function createReadPairedDrawing(normalizer){
  if(!normalizer||!["analyze","raw","space","get","at"].every(k=>typeof normalizer[k]==="function"))
    throw Error("Local paired-drawing normalizer required");
  return async function readPairedDrawing(buffer,signal){
    if(!(buffer instanceof ArrayBuffer)||!buffer.byteLength||buffer.byteLength>MAX_BYTES||signal?.aborted)return null;
    try{
      const source=new TextDecoder("utf-8",{fatal:true}).decode(buffer);
      if(signal?.aborted)return null;
      const result=examine(source,normalizer,{includeUnitProvenance:true});
      if(signal?.aborted||!result.views.length)return null;
      return freeze(result);
    }catch{return null;}
  };
}
/** Explicit consumer calls this only, normally inside its own isolated local
 * module worker after a verified import. Importing the module does no read. */
export const readPairedDrawing=createReadPairedDrawing(verifiedPortableNormalizer);
