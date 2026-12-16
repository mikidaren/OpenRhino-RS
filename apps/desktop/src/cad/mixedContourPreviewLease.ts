import {readMixedContourPresentation,type MixedContourPresentation,type MixedContourVisual} from "./mixedContourPresentation";

/** Private live values come from the host document and its existing mixed
 * Worker client, never from the response, project archive, or DOM. */
export type MixedContourAnchor=Readonly<{
  document:object;documentRevision:number;documentLease:string;sourceRevision:number;
  draftRevision:number;reviewReceipt:string;
}>;
type WorkerMeta=Readonly<Pick<MixedContourAnchor,"documentLease"|"sourceRevision"|"draftRevision"|"reviewReceipt"> &
  {requestId:number}>;
export type MixedContourPreviewReply=WorkerMeta & Readonly<{value:unknown}>;
type Ticket=Readonly<{key:WorkerMeta}>;
export type MixedContourPreviewSnapshot=Readonly<{
  generation:number;presentation:MixedContourPresentation;selected:MixedContourVisual|null;
}>;
const validRevision=(n:number)=>Number.isSafeInteger(n)&&n>=0;
const validKey=(s:string)=>typeof s==="string"&&s.length>0&&s.length<=160;
const same=(a:MixedContourAnchor,b:MixedContourAnchor|null)=>
  !!b&&a.document===b.document&&a.documentRevision===b.documentRevision&&
  a.documentLease===b.documentLease&&a.sourceRevision===b.sourceRevision&&
  a.draftRevision===b.draftRevision&&a.reviewReceipt===b.reviewReceipt;

/** No project, geometry, picker or history callbacks. The sole selection is
 * a preview-list choice. Use the actual monotonically allocated request ID
 * from the existing Worker client, not a separate transport counter. */
export function createMixedContourPreviewLease(readCurrent:()=>MixedContourAnchor|null) {
  let pending:{anchor:MixedContourAnchor;ticket:Ticket}|null=null;
  let shown:{anchor:MixedContourAnchor;snapshot:MixedContourPreviewSnapshot}|null=null;
  let recent:{lease:string;requestId:number}|null=null, generation=0;
  function clear(){
    generation++;
    pending=null;
    shown=null;
  }
  function discardStale(){
    const anchor=(pending??shown)?.anchor;
    if(anchor&&!same(anchor,readCurrent())) clear();
  }
  function begin(requestId:number):Ticket|null{
    discardStale();
    const anchor=readCurrent();
    if(!anchor||!anchor.document||!validRevision(anchor.documentRevision)||!validRevision(anchor.sourceRevision)||
       !validRevision(anchor.draftRevision)||!validKey(anchor.documentLease)||!validKey(anchor.reviewReceipt)||
       !validRevision(requestId)||requestId===0||
       (recent?.lease===anchor.documentLease&&requestId<=recent.requestId)) return null;
    clear();
    recent={lease:anchor.documentLease,requestId};
    const key=Object.freeze({documentLease:anchor.documentLease,sourceRevision:anchor.sourceRevision,
      draftRevision:anchor.draftRevision,reviewReceipt:anchor.reviewReceipt,requestId});
    const ticket=Object.freeze({key});
    pending={anchor:{...anchor},ticket};
    return ticket;
  }
  function accept(ticket:Ticket,reply:MixedContourPreviewReply):boolean{
    discardStale();
    if(!pending||pending.ticket!==ticket||!reply) return false;
    const key=ticket.key;
    if(key.documentLease!==reply.documentLease||key.sourceRevision!==reply.sourceRevision||
       key.draftRevision!==reply.draftRevision||key.reviewReceipt!==reply.reviewReceipt||
       key.requestId!==reply.requestId) return false; // an old packet cannot eat the live request
    const {anchor}=pending;
    pending=null; // a correctly addressed reply has exactly one chance
    const presentation=readMixedContourPresentation(reply.value);
    if(!presentation||!same(anchor,readCurrent())) return false;
    shown={anchor,snapshot:Object.freeze({generation,presentation,selected:null})};
    return true;
  }
  function read(){
    discardStale();
    return shown?.snapshot??null;
  }
  function choose(id:string|null){
    discardStale();
    if(!shown) return false;
    const previous=shown.snapshot;
    const option=id===null?null:previous.presentation.options.find(candidate=>candidate.id===id);
    if(option===undefined) return false;
    shown.snapshot=Object.freeze({...previous,selected:option});
    return true;
  }
  return {begin,accept,read,choose,clear};
}
