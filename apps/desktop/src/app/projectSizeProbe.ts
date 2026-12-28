// Frontend mirrors tomo_kernel_wasm::persistence_limits. The complete portable
// envelope and the raw, unescaped Rust history have independent budgets.
const MIB = 1024 * 1024;
export const MAX_KERNEL_PROJECT_BYTES = 256 * MIB;
export const MAX_KERNEL_HISTORY_BYTES = 192 * MIB;
export const MAX_LEGACY_PROJECT_BYTES = 64 * MIB;

export function projectByteLimitLabel(bytes:number):string { return `${bytes/MIB} MiB`; }

/** Count actual UTF-8 bytes without allocating a second full encoded archive.
 * Match TextEncoder's replacement of lone UTF-16 surrogates. */
export function fitsProjectUtf8Bytes(text:string,limit:number):boolean {
  if(text.length>limit)return false;
  if(text.length<=Math.floor(limit/3))return true;
  let bytes=text.length;
  for(let i=0;i<text.length;i++){
    const ch=text.charCodeAt(i);
    if(ch>=0x80){
      bytes+=ch<0x800?1:2;
      if(ch>=0xd800&&ch<=0xdbff){
        const low=text.charCodeAt(i+1);
        if(low>=0xdc00&&low<=0xdfff)i++;
      }
      if(bytes>limit)return false;
    }
  }
  return true;
}

const CHUNK = 64 * 1024;
const SESSION = "tomo3d.project.kernel-session/";

/** Find the actual root schema in bounded slices before reading an oversized
 * JSON File as one renderer string. Other fields may precede schemaVersion,
 * include arbitrary nested values, or contain text that looks like a header.
 * This is a routing hint, not a JSON validator; the selected codec still owns
 * validity. Keep only enough string spelling for a fully escaped schema/key. */
export async function oversizedSessionJson(file:Blob,current:()=>boolean):Promise<boolean> {
  const decode=new TextDecoder();
  let depth=0,quoted=false,escaped=false,token="",role:"key"|"schema"|undefined;
  let previous="",schemaKey=false;
  for(let at=0;at<file.size&&current();at+=CHUNK){
    const bytes=await file.slice(at,at+CHUNK).arrayBuffer();
    if(!current()||!bytes.byteLength)return false;
    const chunk=decode.decode(bytes,{stream:true});
    for(const c of chunk){
      if(quoted){
        if(c==='"'&&!escaped){
          quoted=false;
          if(role){
            let value:unknown;
            try{value=JSON.parse('"'+token+'"');}catch{/* not a schema/key */}
            if(role==="schema")return typeof value==="string"&&value.startsWith(SESSION)&&value!==SESSION+"1";
            schemaKey=value==="schemaVersion";
          }
          previous='"';role=undefined;
        }else{
          if(role&&token.length<256)token+=c;
          else role=undefined;
          escaped=c==="\\"&&!escaped;
        }
        continue;
      }
      if(c===" "||c==="\n"||c==="\r"||c==="\t")continue;
      if(!depth&&c!=="{")return false;
      if(depth===1&&schemaKey&&previous===":"&&c!=='"')return false; // ordinary numeric schema
      if(c==='"'){
        role=depth!==1?undefined:(previous==="{"||previous===",")?"key":schemaKey&&previous===":"?"schema":undefined;
        if(role==="key")schemaKey=false;
        token="";quoted=true;escaped=false;
      }else if(c==="{"||c==="[")depth++;
      else if(c==="}"||c==="]"){if(--depth<=0)return false;}
      previous=c;
    }
  }
  return false;
}
