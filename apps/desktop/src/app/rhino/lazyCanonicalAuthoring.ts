import type {CanonicalBoxHost,CanonicalBoxInput,createCanonicalBoxService} from "./canonicalBox";
import type {CanonicalExtrusionInput} from "./canonicalExtrusion";

/** Typed Box, toolbar Box, and exact extrusion share one lazily loaded receipt queue. */
export function lazyCanonicalAuthoring(enabled:boolean,
  identity:()=>readonly [session:object,revision:number,layer:string],host:CanonicalBoxHost,
) {
  let service:Promise<ReturnType<typeof createCanonicalBoxService>>|undefined;
  const acquire=async()=>{
    if(!enabled) throw Error("Exact creation is unavailable.");
    const [session,revision,layer]=identity();
    const prepare=await (service??=import("./canonicalBox").then(m=>m.createCanonicalBoxService(host)));
    const [nextSession,nextRevision,nextLayer]=identity();
    if(nextSession!==session||nextRevision!==revision||nextLayer!==layer) throw Error("Exact creation preview expired.");
    return prepare;
  };
  return {
    prepareExactBox:async(input:CanonicalBoxInput)=>(await acquire())(input),
    prepareExactExtrusion:async(input:CanonicalExtrusionInput)=>(await acquire()).prepareCanonicalExtrusion(input),
  };
}
