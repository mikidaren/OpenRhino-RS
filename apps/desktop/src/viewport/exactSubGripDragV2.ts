import type {SketchPullV2Lease,SketchPullV2Receipt} from "./sketchPullInput";

export type GripOverlayV2={sourceView?:import("../app/kernelReadProjectionV2").KernelReadProjectionV2;linked?:SketchPullV2Receipt["linked"];cache:SketchPullV2Receipt["cache"];distance?:number;mode?:SketchPullV2Receipt["mode"];rendered():void};
/** Coalesce pointer samples while Rust is working. Release commits only the
 * last distance after the renderer acknowledges that exact preview generation. */
export function exactSubGripDragV2(lease:SketchPullV2Lease,paint:(view?:GripOverlayV2)=>void,
    isCurrent:()=>boolean,end:(committed:boolean)=>void){
  let target=0,running=false,released=false,done=false,committing=false,painted=false;
  let receipt:SketchPullV2Receipt|undefined;
  function close(committed=false){
    if(done)return;done=true;lease.cancel();paint();end(committed);
  }
  function settle(){
    if(done||!released||!painted||!receipt||receipt.distance!==target||committing)return;
    if(!isCurrent()){close();return;}
    committing=true;
    void lease.confirm(receipt).then(close,()=>close());
  }
  async function pump(){
    if(done||running||committing)return;
    if(!isCurrent()||lease.closed){close();return;}
    if(receipt?.distance===target){settle();return;}
    const distance=target;running=true;
    try {
      const next=await lease.preview(distance||null);
      if(done)return;
      if(!isCurrent()||lease.closed){close();return;}
      if(target!==distance)return;
      receipt=next;painted=false;
      if(!next){paint();if(released)close();return;}
      paint({cache:next.cache,linked:next.linked,distance:next.distance,mode:next.mode,rendered(){
        if(done||target!==distance||receipt!==next)return;
        painted=lease.markRendered(next);if(!painted){close();return;}settle();
      }});
    } catch{close();}
    finally{running=false;if(!done&&target!==distance)void pump();}
  }
  function sample(value:number,finish=false){
    if(done||released)return;
    if(!Number.isFinite(value)||!isCurrent()){close();return;}
    if(value!==target){target=value;painted=false;receipt=undefined;}
    if(finish){
      released=true;
      if(!target){close();return;}

    }
    void pump();
  }
  return {sample,cancel(){if(!committing)close();}};
}
