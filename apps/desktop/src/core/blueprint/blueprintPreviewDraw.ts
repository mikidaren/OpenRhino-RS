import type { EvaluationResult, InteractivePreview } from "../../types/blueprint";

type Address=Readonly<{node:string;port:string}>;
type State="pending"|"drawn"|"opportunity"|"retired";
type Ticket={preview:InteractivePreview;status:State;done:Promise<Exclude<State,"pending">>;
  mount(afterFrame:(finish:()=>void)=>()=>void):void;rendered():void;retire():void};
const ownership=new WeakMap<InteractivePreview,Ticket>();

/** Paint only the picked output's real Rust display. This is not document
 * geometry and cannot become a commit target. */
export function stageBlueprintPreviewDraw(result:EvaluationResult,output:Address):Ticket|undefined {
  const exact=result.exactBlueprint;
  if(!exact?.complete||!exact.pins.some(pin=>pin.node===output.node&&pin.port===output.port&&pin.status==="ready"&&pin.memberCount===undefined))return;
  const visuals=exact.visuals?.filter(v=>v.node===output.node&&v.port===output.port)??[];
  if(visuals.length!==1)return;
  const meshes=result.meshes.filter(mesh=>mesh.id===visuals[0]!.entityId);
  if(meshes.length!==1)return;
  const preview:InteractivePreview={meshes,curves:[],guideLines:[],markers:[]};
  let resolve!:(state:Exclude<State,"pending">)=>void,cancelFrame:(()=>void)|undefined;
  function settle(state:Exclude<State,"pending">){
    if(ticket.status!=="pending")return;
    ticket.status=state;cancelFrame?.();cancelFrame=undefined;resolve(state);
  }
  const ticket:Ticket={preview,status:"pending",done:new Promise(r=>{resolve=r;}),
    mount(afterFrame){if(ticket.status==="pending"&&!cancelFrame)cancelFrame=afterFrame(()=>settle("opportunity"));},
    rendered(){settle("drawn");},retire(){settle("retired");ownership.delete(preview);}};
  ownership.set(preview,ticket);return ticket;
}

/** Called only by viewport synchronization / the onscreen Three draw, not by
 * React state publication or requestAnimationFrame. */
export function blueprintPreviewDrawReceipt(preview:InteractivePreview){return ownership.get(preview);}

/** One viewport slot can serve successive gestures. An older native commit
 * finishing late may retire only the display ticket it owns. */
export function createBlueprintPreviewDrawSlot(publish:(preview:InteractivePreview|null)=>void){
  let mounted:{owner:object;ticket:Ticket}|undefined;
  function clear(owner?:object){if(!mounted||(owner&&mounted.owner!==owner))return;
    mounted.ticket.retire();mounted=undefined;publish(null);}
  return {clear,async show(result:EvaluationResult|null,output:Address|undefined,owner:object){
    if(!result||!output){clear(owner);return;}
    const ticket=stageBlueprintPreviewDraw(result,output);if(!ticket){clear(owner);return false;}
    mounted?.ticket.retire();mounted={owner,ticket};publish(ticket.preview);
    const status=await ticket.done;return mounted?.ticket===ticket&&status!=="retired";
  }};
}

/** A skipped/lost WebGL context is not an offscreen draw opportunity.
 * Re-arm when the existing context is restored, or retire when it has gone. */
export function afterUsableBlueprintFrame(afterFrame:(finish:()=>void)=>()=>void,
  renderer:()=>{getContext():{isContextLost():boolean};domElement:EventTarget}|null|undefined,
  finish:()=>void,retire:()=>void){
  let cancelled=false,cancelFrame:(()=>void)|undefined,waiting:EventTarget|undefined;
  const resume=()=>{waiting?.removeEventListener("webglcontextrestored",resume);waiting=undefined;if(!cancelled)schedule();};
  function schedule(){cancelFrame=afterFrame(()=>{
    if(cancelled)return;
    const current=renderer();if(!current){retire();return;}
    if(!current.getContext().isContextLost()){finish();return;}
    waiting=current.domElement;waiting.addEventListener("webglcontextrestored",resume,{once:true});
  });}
  schedule();return ()=>{cancelled=true;cancelFrame?.();waiting?.removeEventListener("webglcontextrestored",resume);};
}
