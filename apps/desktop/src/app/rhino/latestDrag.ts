// One gesture, one solver. Replacements overwrite a single scalar, never
// append to a promise chain. Pointer-up can precede the last RAF or reply.
export function latestDrag<T>(solve:(d:number)=>Promise<T>, paint:(value:T|undefined,final:boolean)=>void,
  fail:(error:unknown)=>void) {
  let busy=false, stopped=false, released=false, wanted=0;
  let shown:T|undefined;
  let collapse:Error|undefined;
  async function pump(){
    if(stopped || busy || !wanted) return;
    const distance=wanted;
    busy=true;
    try{
      let value:T;
      try{value=await solve(distance);}
      catch(error){
        // Only this specific Rust geometry rejection allows another sample.
        // CanonicalHandles closes on error; the next request reopens from
        // the lease's unchanged committed snapshot, never the rejected pose.
        if(error instanceof Error && error.message==="wouldCollapse" && !stopped){
          if(wanted!==distance) return;
          if(!released){collapse=error;return;}
        }
        throw error;
      }
      if(stopped) return;
      if(wanted===distance){
        shown=value;
        paint(value,released);
      }
    }catch(error){
      if(!stopped){stopped=true;fail(error);}
    }finally{
      busy=false;
      if(!stopped && wanted!==distance) void pump();
    }
  }
  function sample(distance:number,final=false){
    if(stopped || released) return;
    released=final;
    if(distance===wanted){
      if(final && collapse){stopped=true;fail(collapse);}
      else if(final) paint(shown,true);
      return;
    }
    collapse=undefined;
    wanted=distance;
    if(shown!==undefined || final) paint(undefined,final);
    shown=undefined;
    void pump();
  }
  return {sample,stop(){stopped=true;shown=undefined;}};
}
