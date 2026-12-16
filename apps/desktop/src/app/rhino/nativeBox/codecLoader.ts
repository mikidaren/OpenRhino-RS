import init from "three/examples/jsm/libs/rhino3dm/rhino3dm.module.js";
import wasm from "three/examples/jsm/libs/rhino3dm/rhino3dm.wasm?url";
import {encodeNativeBox} from "./codec";
import type { BoxBounds } from "./stage";

let sdk:ReturnType<typeof init>|undefined;
async function load(){
  const url=new URL(wasm,location.href);
  if(url.origin!==location.origin)throw Error("Local WASM required");
  const res=await fetch(url,{mode:"same-origin",credentials:"omit",redirect:"error"});
  if(!res.ok)throw Error("Local WASM unavailable");
  const bytes=await res.arrayBuffer();
  const hash=new Uint8Array(await crypto.subtle.digest("SHA-256",bytes));
  if(Array.from(hash,b=>b.toString(16).padStart(2,"0")).join("")!==
     "6b2db3e30f39828d53aedcd8d55def981c2ad438747cc2cacd6a2f2d0f77acfc")
    throw Error("Unexpected WASM version");
  return init({wasmBinary:new Uint8Array(bytes)});
}
export async function encodeNativeBoxInMemory(bounds:BoxBounds){
  const api=await (sdk ??=load().catch(e=>{sdk=undefined;throw e;}));
  return encodeNativeBox(api,bounds);
}
