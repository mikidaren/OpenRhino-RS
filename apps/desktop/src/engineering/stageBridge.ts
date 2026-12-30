/** Native stage adapter for the existing private revision client.
 * A historical checkout is a detached copy, never an issued discipline branch.
 */
import {invoke} from "@tauri-apps/api/core";
import {libraryId,libraryMetadataFits,type LibraryInvoke} from "../api/projectLibraryPort";
export type Profession="planning"|"architecture"|"landscape"|"construction";
export type Manifest={bundleId:string;generation:number;schema:string;sections:{profession:Profession;projectId:string;byteLength:number;sha256:string}[];anchors:unknown[]};
export type Stage={manifest:Manifest;profession:Profession;documentId:string;revision:number;branchOnly?:boolean;metadataJson:string;ifcSourcesJson?:string|null;programBrief?:unknown;programBriefSha256?:string|null;anchorEndpoints:unknown[]};
export type StageDescriptor={manifest:Manifest;profession:Profession} & (
  {mode:"working"} |
  {mode:"disciplineBranch";manifestSha256:string} |
  {mode:"reviewBranch";headSha256:string;versionSha256:string;manifestSha256:string} |
  {mode:"releaseCheckout";releaseNumber:string;releaseSha256:string;versionSha256:string;manifestSha256:string});
export type CommitIntent={expectedRevision:number;dependencies:string[];references:{profession:Profession;projectId:string;nativeId:string}[]};
const sha=(v:unknown):v is string=>typeof v==="string"&&/^[0-9a-f]{64}$/.test(v);
const revision=(v:unknown):v is number=>typeof v==="number"&&Number.isSafeInteger(v)&&v>=0;
const object=(v:unknown):v is Record<string,unknown>=>!!v&&typeof v==="object"&&!Array.isArray(v);
export type EngineeringScope={documentId:string;revision:number;ready:boolean;bridge?:EngineeringStageBridge};
export type EngineeringStageSource={kind:"engineeringStage";managedProject:string;invokeLibrary:LibraryInvoke;bridge:EngineeringStageBridge};
export function makeEngineeringStageBridge(descriptor:StageDescriptor,call:typeof invoke=invoke) {
  const {manifest,profession}=descriptor,bundleId=manifest.bundleId;
  const projectId=manifest.sections.find(s=>s.profession===profession)?.projectId;
  if(!libraryId(bundleId)||!libraryId(projectId)||!revision(manifest.generation))throw Error("Invalid native profession descriptor");
  let stage:Stage|undefined, opening=false, pendingCommit:CommitIntent|undefined, lastCommit:unknown;
  const sameManifest=(a:Manifest,b:Manifest)=>JSON.stringify(a)===JSON.stringify(b);
  function sameScope(m:Manifest) {
    return object(m)&&m.bundleId===bundleId&&m.schema===manifest.schema&&revision(m.generation)&&
      Array.isArray(m.sections)&&m.sections.length===4&&m.sections.some(s=>s.profession===profession&&s.projectId===projectId);
  }
  const doStage=async(documentId:string):Promise<unknown>=>{
    if(opening||stage||!libraryId(documentId))throw Error("Stage is not fresh");
    opening=true;
    let correlated: {documentId:string;revision:number}|undefined;
    try{
      let response:unknown;
      switch(descriptor.mode){
        case "working": response=await call("project_library_profession_open_v1",{bundleId,profession,documentId});break;
        case "disciplineBranch": response=await call("project_library_discipline_open_branch_v1",{bundleId,profession,documentId,expectedManifestSha256:descriptor.manifestSha256});break;
        case "reviewBranch": response=await call("project_library_review_open_branch_v1",{reviewId:bundleId,profession,documentId,expectedHeadSha256:descriptor.headSha256});break;
        case "releaseCheckout": response=await call("project_library_review_checkout_release_v1",{reviewId:bundleId,profession,documentId,releaseNumber:descriptor.releaseNumber});break;
      }
      const raw=descriptor.mode==="reviewBranch"||descriptor.mode==="releaseCheckout"?(object(response)?response.stage:undefined):response;
      if(object(raw)&&raw.documentId===documentId&&revision(raw.revision))correlated={documentId,revision:raw.revision};
      if(!correlated||!object(raw)||raw.profession!==profession||!object(raw.manifest)||!libraryMetadataFits(raw.metadataJson)||
          (raw.ifcSourcesJson!==null&&raw.ifcSourcesJson!==undefined&&typeof raw.ifcSourcesJson!=="string")||
          (raw.branchOnly===true)!==(descriptor.mode!=="working"))throw Error("Invalid actual native stage receipt");
      const m=raw.manifest as unknown as Manifest;
      if(!sameScope(m)||(descriptor.mode!=="releaseCheckout"&&!sameManifest(m,manifest)))throw Error("Native compartment changed; inspect again");
      if(descriptor.mode==="reviewBranch"&&(!object(response)||response.headSha256!==descriptor.headSha256||
          response.versionSha256!==descriptor.versionSha256||response.professionManifestSha256!==descriptor.manifestSha256))throw Error("Review branch pin changed");
      if(descriptor.mode==="releaseCheckout"&&(!object(response)||!object(response.receipt)||
          response.receipt.releaseSha256!==descriptor.releaseSha256||!object(response.receipt.release)||
          (response.receipt.release.versionSha256!==descriptor.versionSha256||response.receipt.release.professionManifestSha256!==descriptor.manifestSha256)))throw Error("Release pin changed");
      stage=raw as unknown as Stage;
      return {projectId,documentId,revision:stage.revision,metadataJson:stage.metadataJson,
        ...(stage.ifcSourcesJson==null?{}:{ifcSourcesJson:stage.ifcSourcesJson})};
    }catch(error){
      if(correlated)await call("project_library_profession_close_v1",{documentId:correlated.documentId,expectedRevision:correlated.revision}).catch(()=>{});
      throw error;
    }finally{opening=false;}
  };
  const invokeLibrary:LibraryInvoke=async(command,args)=>{
    if(command==="project_library_stage_v1"){
      if(!("projectId" in args)||args.projectId!==projectId)throw Error("Wrong staged project identity");
      return doStage(args.documentId);
    }
    if(!stage||!("expectedRevision" in args)||args.documentId!==stage.documentId||!revision(args.expectedRevision))throw Error("Wrong native stage save identity");
    const {documentId,expectedRevision,metadataJson,ifcSourcesJson}=args;
    if(!libraryMetadataFits(metadataJson))throw Error("Invalid actual native save metadata");
    if(pendingCommit){
      if(descriptor.mode==="working"||expectedRevision!==pendingCommit.expectedRevision)throw Error("Wrong commit stage revision");
      const result=await call("project_library_discipline_commit_v1",{documentId,expectedRevision,metadataJson,ifcSourcesJson,
        expectedManifestSha256:descriptor.manifestSha256,dependencies:pendingCommit.dependencies,references:pendingCommit.references});
      if(!object(result)||!sha(result.commitSha256)||result.baseManifestSha256!==descriptor.manifestSha256||
          !object(result.commit)||result.commit.projectId!==projectId||result.commit.profession!==profession)throw Error("Invalid native commit receipt");
      lastCommit=result;
      stage={...stage,revision:expectedRevision,metadataJson,ifcSourcesJson};
    }else{
      const result=await call<Manifest>("project_library_profession_save_v1",{documentId,expectedRevision,
        expectedGeneration:stage.manifest.generation,metadataJson,ifcSourcesJson});
      updateManifest(documentId,result);
      stage={...stage,revision:expectedRevision,metadataJson,ifcSourcesJson};
    }
    return {projectId,documentId,revision:expectedRevision};
  };
  function updateManifest(documentId:string,next:Manifest){
    if(!stage||documentId!==stage.documentId||!sameScope(next)||
        JSON.stringify(next.anchors)!==JSON.stringify(stage.manifest.anchors)||
        stage.manifest.sections.some(old=>old.profession!==profession&&JSON.stringify(next.sections.find(s=>s.profession===old.profession))!==JSON.stringify(old))||
        (stage.branchOnly?!sameManifest(next,stage.manifest):next.generation!==stage.manifest.generation+1))throw Error("Invalid native manifest update");
    stage={...stage,manifest:next};
  }
  const bridge={
    mode:descriptor.mode,
    getStage:()=>stage,
    updateManifest,
    updateProgram(documentId:string,brief:unknown,briefSha256:string,professionManifest?:Manifest){
      if(!stage||documentId!==stage.documentId||!sha(briefSha256))throw Error("Invalid native brief receipt");
      if(professionManifest)updateManifest(documentId,professionManifest);
      stage={...stage,programBrief:brief,programBriefSha256:briefSha256};
    },
    async issue(intent:CommitIntent,save:(scope:{documentId:string;revision:number})=>Promise<string>){
      if(!stage||!stage.branchOnly||pendingCommit||(descriptor.mode!=="disciplineBranch"&&descriptor.mode!=="reviewBranch"))throw Error("No eligible private discipline branch; historical copies cannot issue commits.");
      pendingCommit=intent;lastCommit=undefined;
      try{
        if(await save({documentId:stage.documentId,revision:intent.expectedRevision})!==projectId||!lastCommit)throw Error("Commit receipt did not correlate");
        return lastCommit;
      }finally{pendingCommit=undefined;lastCommit=undefined;}
    },
  };
  const source:EngineeringStageSource={kind:"engineeringStage",managedProject:projectId,invokeLibrary,bridge};
  return source;
}
export type EngineeringStageBridge={mode:StageDescriptor["mode"];getStage:()=>Stage|undefined;updateManifest:(documentId:string,next:Manifest)=>void;
  updateProgram:(documentId:string,brief:unknown,briefSha256:string,professionManifest?:Manifest)=>void;
  issue:(intent:CommitIntent,save:(scope:{documentId:string;revision:number})=>Promise<string>)=>Promise<unknown>};
