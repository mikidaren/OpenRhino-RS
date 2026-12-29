import type {createExactAppSessionV2} from "./exactAppSessionV2";
import {appendIfcProjectSource,ifcSourceSha,importedIfcRoots,encodeIfcSource,type CertifiedIfcSource} from "../bim/projectSources";
import type {CommandLog} from "./commands/dispatch/commandContracts";
export type IndustrialImportFormat="3dm"|"step"|"ifc"|"skp";
type Session=ReturnType<typeof createExactAppSessionV2>;
const MAX_FILE_BYTES=32*1024*1024;
export const encode=encodeIfcSource;
export async function importIndustrialFileB3(operation:Session,format:IndustrialImportFormat,file:File,eligible:()=>boolean,current:()=>boolean,report:CommandLog,onIfc?:(owner:object,bytes:Uint8Array,lint?:unknown)=>void,prepareIfc?:(owner:object,bytes:Uint8Array)=>Uint8Array,onPublished?:()=>void):Promise<void>{
  const label=format.toUpperCase()+" import";
  if(!file.size||file.size>MAX_FILE_BYTES){report("error",label+": choose a nonempty file under 32 MiB.");return;}
  const original=operation.active(),expected=operation.current();
  const initial=()=>current()&&operation.active()===original&&operation.current()?.documentId===expected?.documentId&&operation.current()?.revision===expected?.revision;
  try{
    let bytes:Uint8Array=new Uint8Array(await file.arrayBuffer());if(!initial())return;
    const owner=original??await operation.ensure(()=>current()&&eligible()),lease=operation.current();
    if(!owner||!lease||!current()){report("error",label+": open a writable exact project.");return;}
    const live=()=>{const now=operation.current();return current()&&operation.active()===owner&&now?.documentId===lease.documentId&&now.revision===lease.revision;};
    if(!live())return;
    const prior=operation.readProjection()?.documentGraph;
    const previousRoots=new Set(prior?.status==="ready"?[...prior.objects,...prior.instances].filter(row=>row.owner.kind==="model").map(row=>row.id):[]);
    const originalSha=format==="ifc"?await ifcSourceSha(bytes):undefined;
    if(!live())return;
    if(format==="ifc"&&prepareIfc)bytes=prepareIfc(owner,bytes);
    const wire=await owner.client.send(JSON.stringify({protocolVersion:2,op:"export_exact",documentId:lease.documentId,expectedRevision:lease.revision,export:{format:"prepare_import",sourceFormat:format,bytesBase64:encode(bytes)}}));
    if(!live())return;
    if(wire.kind!=="reply"){report("error",label+": "+wire.code);return;}
    const result=JSON.parse(wire.output);
    if(result.documentId!==lease.documentId||result.revision!==lease.revision||result.protocolVersion!==2||!result.ok||result.result?.op!=="export_exact"||result.result.format!=="prepare_import"||result.result.command?.type!=="import_exchange_document"){
      report("error",label+": "+(result.error?.message??"Invalid native import preparation."));return;
    }
    let source:CertifiedIfcSource|undefined;
    if(format==="ifc"&&originalSha){
      const sourceUtf8=new TextDecoder("utf-8",{fatal:true,ignoreBOM:true}).decode(bytes);
      source={attachment:Object.freeze({schema:"tomo3d.ifc-source/1",sourceUtf8,sha256:await ifcSourceSha(bytes),
        originalSha256:originalSha,rootIds:Object.freeze(importedIfcRoots(result.result.command)),importedRevision:lease.revision+1}),lint:result.result.lint};
    }
    if(!live())return;
    const outcome=await owner.controller.execute(lease,result.result.command);
    if(outcome.kind==="published"&&operation.active()===owner){
      if(source){
        const projection=operation.readProjection(),graph=projection?.documentGraph;
        const liveRoots=graph?.status==="ready"?new Set([...graph.objects,...graph.instances].filter(row=>row.owner.kind==="model").map(row=>row.id)):undefined;
        if(!liveRoots||projection?.revision!==outcome.revision||source.attachment.rootIds.some(id=>previousRoots.has(id)||!liveRoots.has(id))){
          report("error",label+": geometry imported, but the native source identities changed; retained IFC export requires matching source IDs.");return;
        }
        appendIfcProjectSource(owner,Object.freeze({...source,attachment:Object.freeze({...source.attachment,importedRevision:outcome.revision})}));
        onIfc?.(owner,bytes,result.result.lint);
      }
      onPublished?.();
    }
    report(outcome.kind==="published"?"result":"error",label+": "+(outcome.kind==="published"?"native document published — "+file.name:outcome.kind==="rejected"?outcome.code:outcome.kind));
  }catch(e){if(current())report("error",label+": "+String(e));}
}
