/** This transport admits only library UUIDs and bounded exact metadata. The
 * native host owns filesystem paths and the actual checkpoint. */
export const libraryId=(value:unknown):value is string=>typeof value==="string"&&/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(value);
export const libraryMetadataFits=(value:unknown):value is string=>typeof value==="string"&&value.length>0&&
  value.length<=49152&&new TextEncoder().encode(value).length<=49152;
type Save={documentId:string;expectedRevision:number;metadataJson:string;ifcSourcesJson?:string};
type Stage={projectId:string;documentId:string};
export type LibraryInvoke=(command:"project_library_stage_v1"|"project_library_save_v1",args:Save|Stage)=>Promise<unknown>;
export function createManagedProjectPort(host:{native:boolean;invoke:LibraryInvoke;stopped:()=>boolean;
    live:Map<string,number>;busy:Set<string>;quarantined:Set<string>}) {
  const {live,busy,quarantined}=host;
  const check=(id:string)=>{if(!host.native||host.stopped()||!libraryId(id)||busy.has(id)||quarantined.has(id))
    throw Error("Desktop project library is unavailable or busy.");};
  const revision=(n:unknown):n is number=>typeof n==="number"&&Number.isSafeInteger(n)&&n>=0;
  return {
    async saveManaged(documentId:string,expectedRevision:number,metadataJson:string,ifcSourcesJson?:string) {
      check(documentId);
      if(!revision(expectedRevision)||live.get(documentId)!==expectedRevision||!libraryMetadataFits(metadataJson))
        throw Error("SaveToLibrary: no matching live revision or metadata exceeds 48 KiB.");
      busy.add(documentId);
      try {
        const r=await host.invoke("project_library_save_v1",{documentId,expectedRevision,metadataJson,...(ifcSourcesJson?{ifcSourcesJson}:{})}) as Record<string,unknown>|null;
        if(!r||!libraryId(r.projectId)||r.documentId!==documentId||r.revision!==expectedRevision)
          throw Error("SaveToLibrary: native save receipt could not be verified.");
        return r.projectId;
      } finally{busy.delete(documentId);}
    },
    async stageManaged(projectId:string,documentId:string) {
      check(documentId);
      if(!libraryId(projectId)||live.has(documentId))throw Error("OpenFromLibrary: invalid project ID or reused document.");
      busy.add(documentId);
      try {
        const r=await host.invoke("project_library_stage_v1",{projectId,documentId}) as Record<string,unknown>|null;
        if(!r||r.documentId!==documentId||r.projectId!==projectId||!revision(r.revision))
          throw Error("OpenFromLibrary: native stage receipt could not be verified.");
        // No unsourced registration API: only this same native host's correlated stage
        // can seed the revision before this client's first real read or close.
        live.set(documentId,r.revision);
        return {documentId,revision:r.revision,metadataJson:r.metadataJson,ifcSourcesJson:r.ifcSourcesJson};
      } finally{busy.delete(documentId);}
    }
  };
}
