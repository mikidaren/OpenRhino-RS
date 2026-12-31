import type {KernelDisplayPickV2} from "../app/kernelReadProjectionV2";
export type NativePaintAction=(picks:readonly KernelDisplayPickV2[],whole:boolean)=>void;

/** Resolve two nearby releases on the same native body before authoring.
 * The first release is deferred so a double click never creates a face edit. */
export function createNativePaintClickSeries(delay=500){
  type Pending={pick:KernelDisplayPickV2;at:readonly [number,number];action:NativePaintAction;current:()=>boolean;timer:ReturnType<typeof setTimeout>};
  let pending:Pending|undefined;
  const cancel=()=>{if(pending){clearTimeout(pending.timer);pending=undefined;}};
  const flush=()=>{const p=pending;cancel();if(p?.current())p.action([p.pick],false);};
  return {cancel,flush,click(pick:KernelDisplayPickV2,at:readonly [number,number],action:NativePaintAction,current:()=>boolean){
    const p=pending;
    if(p&&p.current()&&current()&&p.action===action&&p.pick.bodyId===pick.bodyId&&
       p.pick.documentId===pick.documentId&&p.pick.revision===pick.revision&&Math.hypot(at[0]-p.at[0],at[1]-p.at[1])<5){
      cancel();action([pick],true);return;
    }
    flush();
    pending={pick,at,action,current,timer:setTimeout(flush,delay)};
  }};
}
