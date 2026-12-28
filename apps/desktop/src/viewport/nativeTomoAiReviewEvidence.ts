import type {KernelReadLeaseV2} from "../app/kernelReadProjectionV2";
import {reviewConflictMarkers,type ConflictMarker} from "./nativeReviewConflictOverlay";
import type {DesignConfirmationNotice} from "../components/NativeTomoAIDesignNotices";
export type ReviewEvidence=Readonly<{runId:string;lease:KernelReadLeaseV2;markers:readonly ConflictMarker[]}>;
export const sameReviewLease=(a:KernelReadLeaseV2|undefined|null,b:KernelReadLeaseV2|undefined|null)=>
  !!a&&!!b&&a.documentId===b.documentId&&a.revision===b.revision;
type Locate=(evidence:ReviewEvidence,marker:ConflictMarker)=>boolean;
/** Read-only evidence transport, independent of real geometry selection, reference
 * images, and native writes. Only a current host run may publish a lease. */
export function createNativeTomoAiReviewEvidence(){
  let evidence:ReviewEvidence|undefined;
  const changes=new Set<()=>void>(),locators=new Set<Locate>();
  const change=(next:ReviewEvidence|undefined)=>{
    if(evidence===next)return;
    evidence=next;changes.forEach(fn=>fn());
  };
  return {
    read:()=>evidence,
    subscribe(fn:()=>void){changes.add(fn);return()=>{changes.delete(fn);};},
    publish(runId:string,lease:KernelReadLeaseV2,notices?:readonly DesignConfirmationNotice[]|null){
      const markers=reviewConflictMarkers(notices);
      if(!markers.length){if(evidence)change(undefined);return;}
      if(evidence?.runId===runId&&sameReviewLease(evidence.lease,lease)&&JSON.stringify(evidence.markers)===JSON.stringify(markers))return;
      change({runId,lease:{documentId:lease.documentId,revision:lease.revision},markers});
    },
    clear(runId:string){if(evidence?.runId===runId)change(undefined);},
    clearStale(lease:KernelReadLeaseV2|undefined|null){if(evidence&&!sameReviewLease(evidence.lease,lease))change(undefined);},
    registerLocate(fn:Locate){locators.add(fn);return()=>{locators.delete(fn);};},
    locate(runId:string,lease:KernelReadLeaseV2,requested:ConflictMarker){
      if(evidence?.runId!==runId||!sameReviewLease(evidence.lease,lease))return false;
      // Resolve the actual receipt, not caller coordinates. An outdated row
      // with the same index is also refused if its source or bounds changed.
      const actual=evidence.markers.find(row=>row.key===requested.key&&JSON.stringify(row)===JSON.stringify(requested));
      if(!actual)return false;
      for(const locate of locators)if(locate(evidence,actual))return true;
      return false;
    },
  };
}
export const nativeTomoAiReviewEvidence=createNativeTomoAiReviewEvidence();
