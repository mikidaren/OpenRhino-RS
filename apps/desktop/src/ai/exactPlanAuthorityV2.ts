import type {ExactAuthoringLeaseV2} from "../app/exactAuthoringV2";

/** Host-only capabilities. Never deserialize these observations from a plan.
 * revision is the Rust controller's acknowledged revision, not document history. */
type Owner=Readonly<{session:object;documentId:string;controller:{
  state():{phase:string;revision:number};canSave():boolean};
  binding:{current():ExactAuthoringLeaseV2|undefined|null}}>;
type Obs<O extends Owner>=Readonly<{session:object;selectionVersion:number;planeVersion:number;
  owner?:O;projection?:ExactAuthoringLeaseV2;lease?:ExactAuthoringLeaseV2;
  // Only the host may attest a writable blank. Mint a new identity on every
  // vacancy, including a failed/retired open. Absent evidence is NOT r0.
  blankEpoch?:object}>;
type FreshOpen<O extends Owner>=(claimNewBeforePublish:(owner:O)=>boolean)=>Promise<void>;
type Write<O extends Owner,T>=(owner:O,pinned:ExactAuthoringLeaseV2,current:()=>boolean)=>Promise<T>;
const version=(n:number)=>Number.isSafeInteger(n)&&n>=0;
const identity=(v:unknown):v is object=>v!==null&&typeof v==="object";
function ready<O extends Owner>(s:Obs<O>){
  const {owner,projection:v,lease:l}=s,b=owner?.binding.current(),state=owner?.controller.state();
  return !!owner&&owner.session===s.session&&!!owner.documentId&&!!b&&!!l&&!!v&&state?.phase==="ready"&&
    owner.controller.canSave()&&version(state.revision)&&[v,l,b].every(x=>x.documentId===owner.documentId&&x.revision===state.revision);
}
const blank=<O extends Owner>(s:Obs<O>)=>identity(s.blankEpoch)&&!s.owner&&!s.lease&&!s.projection;

/** Unwired until both host paths supply authoritative observations. Generate
 * never opens a session or sends a write. Run consumes the review once.
 * openFresh may call claim ONLY at its own successful exclusive allocation,
 * immediately before publishing that new owner (never for an owner it found
 * via ensure). A readable projection from this same owner is still required.
 * submit must use this exact lease for its Rust CAS, not reacquire a newer one. */
export function captureExactPlanAuthorityV2<O extends Owner>(read:()=>Obs<O>|undefined){
  const sample=()=>{try{return read();}catch{return undefined;}};
  const start=sample();
  if(!start||!identity(start.session)||!version(start.selectionVersion)||!version(start.planeVersion))return;
  const {session,selectionVersion,planeVersion,owner:initial,projection:initialView,blankEpoch}=start;
  const same=(s:Obs<O>|undefined):s is Obs<O>=>!!s&&s.session===session&&s.selectionVersion===selectionVersion&&s.planeVersion===planeVersion;
  const cold=blank(start);
  try{if(!cold&&!ready(start))return;}catch{return;}
  const initialRevision=start.lease?.revision,initialId=start.lease?.documentId;
  let used=false,cancelled=false;
  return {cancel(){cancelled=true;},async run<T>(submit:Write<O,T>,openFresh?:FreshOpen<O>){
    if(used||cancelled)return;used=true;
    const claim:{owner?:O}={};
    let now=sample(),owner=initial,view=initialView,revision=initialRevision,id=initialId;
    if(!same(now))return;
    if(cold){
      if(!openFresh||!blank(now)||now.blankEpoch!==blankEpoch)return;
      try{await openFresh(next=>{
        const before=sample(),state=next.controller.state();
        if(claim.owner||cancelled||!same(before)||!blank(before)||before.blankEpoch!==blankEpoch||
          next.session!==session||!next.documentId||state.phase!=="new"||state.revision!==0){cancelled=true;return false;}
        claim.owner=next;return true;
      });}catch{return;}
      now=sample();owner=claim.owner;
      if(!owner||!same(now)||now.owner!==owner||now.lease?.revision!==0)return;
      view=now.projection;revision=now.lease.revision;id=owner.documentId;
    }
    if(!owner||!view||revision===undefined||!id)return;
    const current=()=>{
      const s=sample();
      try{if(!cancelled&&same(s)&&s.owner===owner&&s.projection===view&&s.lease?.documentId===id&&
        s.lease.revision===revision&&ready(s))return true;}catch{/* Unreadable is not authority. */}
      cancelled=true;return false;
    };
    if(current())return submit(owner,Object.freeze({documentId:id,revision}),current);
  }};
}
