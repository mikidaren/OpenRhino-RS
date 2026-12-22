/** The /2 Rust envelope and native .tomo storage use the same byte ceiling.
 * Ordinary Web archives, the older /1 object checkpoint and CAD JSON have
 * different codecs; a JSON filename alone is not a reason to reject one. */
export const MAX_KERNEL_PROJECT_BYTES = 64 * 1024 * 1024;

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
