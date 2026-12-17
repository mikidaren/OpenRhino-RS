import type {CanonicalReply,CanonicalRequest} from "../../api/canonicalKernel";
import type {TriMeshData,SubObjectSelection} from "../../types/blueprint";
import type {SketchExactPullLease,RectangleRegionReceipt} from "../../viewport/sketchPullInput";
import type {DocSnapshot} from "../types";
import {currentSketchRectangleBirth} from "./sketchRectanglePlaneBirth";
import {describeSketchRectangleExactTarget,planSketchRectangleExactPull,type SketchRectangleExactScope} from "./sketchRectangleExactPullScaffold";

type Pick=Readonly<{source:TriMeshData;face:SubObjectSelection}>;
type Box=Extract<CanonicalRequest,{op:"createBox"}>;
export type SketchRectanglePullClaim={kind:"ordinary"}|{kind:"blocked"}|{kind:"exact";lease:SketchExactPullLease};
export type SketchRectanglePullEnrollment=((hit:Pick,viewCurrent:()=>boolean)=>SketchRectanglePullClaim)&
  Readonly<{isEnrolled(hit:Pick):boolean}>;
export type SketchRectanglePullEnrollmentHost={
  read(hit:Pick):SketchRectangleExactScope;
  allocateShell():string;
  solve(request:Box):Promise<CanonicalReply>;
  commit(patch:Partial<DocSnapshot>):boolean;
};

/** Transfers one enrolled target, never the ordinary path. Every async sample
 * belongs to the unchanged rendering/view and document authority. */
export function createSketchRectanglePullEnrollment(host:SketchRectanglePullEnrollmentHost):SketchRectanglePullEnrollment {
  const supportedBirth=(s:SketchRectangleExactScope,hit:Pick)=>{
    const birth=s.ticket?.birth;
    return birth&&describeSketchRectangleExactTarget(s,birth.plane,hit.source)?birth:undefined;
  };
  const offer=(hit:Pick,viewCurrent:()=>boolean):SketchRectanglePullClaim=>{
    const begin=host.read(hit),birth=supportedBirth(begin,hit);
    if(!birth)return {kind:"ordinary"};
    if(!viewCurrent()||!begin.writable||
        !currentSketchRectangleBirth(birth,begin.session,begin.plane))return {kind:"blocked"};
    const shellId=host.allocateShell();
    let closed=false,generation=0,plan:ReturnType<typeof planSketchRectangleExactPull>;
    function drop() {generation++;plan?.cancel();plan=undefined;}
    function cancel() {closed=true;drop();}
    function live() {
      if(closed)return;
      const s=host.read(hit);
      if(viewCurrent()&&!s.hasAuthoringExtras&&s.writable&&s.pick===begin.pick&&s.session===begin.session&&s.revision===begin.revision&&
          s.marker===begin.marker&&s.scene===begin.scene&&s.ticket===begin.ticket&&
          currentSketchRectangleBirth(birth,s.session,s.plane))return s;
      cancel();
    }
    const lease:SketchExactPullLease={
      get closed(){return !live();},
      async preview(distance) {
        drop();
        const epoch=generation,s=live();
        if(!s||distance===null)return;
        const next=plan=planSketchRectangleExactPull(s,birth.plane,hit.source,shellId,distance);
        if(!next)return;
        try{
          const ack=await host.solve(next.request),now=live();
          if(epoch!==generation||!now||plan!==next)return;
          return next.accept(now,ack);
        }catch {return;}
      },
      markRendered(receipt:RectangleRegionReceipt) {
        const s=live();
        return !!(s&&plan?.markRendered(s,receipt));
      },
      async confirm(receipt:RectangleRegionReceipt) {
        const s=live(),patch=s&&plan?.confirm(s,receipt);
        if(!patch)return false;
        cancel();
        return host.commit(patch);
      },
      cancel,
    };
    return {kind:"exact",lease};
  };
  return Object.assign(offer,{isEnrolled:(hit:Pick)=>!!supportedBirth(host.read(hit),hit)});
}
