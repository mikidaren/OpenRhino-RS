import {createArchitectCurveToolsV2} from "./architectCurveToolsV2";
import {createExactExtraCurveToolV2} from "./exactExtraCurveToolV2";
import {createExactExtraSurfaceToolV2} from "./exactExtraSurfaceToolV2";
import {createOrderedWireCutV2} from "./orderedWireCutV2";
import {createOrderedBooleanV2} from "./orderedBooleanV2";
import {prepareEdgeSrfV2} from "./edgeSrfCommandV2";
import {prepareMergeAllCoplanarFacesV2} from "./exactMergeCoplanarV2";
import {createSphereDiameterV2} from "./m2SphereDiameterV2";
import {createM2SelectionToolV2} from "./m2SelectionToolV2";
import type {M2Tool,M2ToolPorts} from "./m2ToolPortsV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

export function createM2WorkbenchV2(p:M2ToolPorts,read:()=>KernelReadProjectionV2|undefined,setPicking:(on:boolean)=>void):M2Tool{
  let active:M2Tool|undefined;
  const sync=()=>{if(active&&!active.active()){active=undefined;setPicking(false);}};
  const ports={...p,
    setSession(next:Parameters<M2ToolPorts["setSession"]>[0]){p.setSession(next);if(!next)queueMicrotask(sync);},
    report(...args:Parameters<M2ToolPorts["report"]>){p.report(...args);queueMicrotask(sync);},
  };
  const selection=createM2SelectionToolV2(ports,(name,id,hits)=>{
    if(!hits.length||!hits.every(h=>h.owns()))return;
    if(name==="EdgeSrf")return prepareEdgeSrfV2(id,hits);
    const view=read();if(!view||hits.some(h=>h.kind!=="body"))return;
    const byId=new Map(view.caches.map(c=>[c.bodyId,c])),bodies=hits.flatMap(h=>byId.get(h.id)??[]);
    if(bodies.length!==hits.length)return;
    return prepareMergeAllCoplanarFacesV2({targets:hits.map(h=>({kind:"entity",id:h.id})),bodies,curves:[]});
  });
  const drivers:M2Tool[]=[createSphereDiameterV2(ports),selection,createArchitectCurveToolsV2(ports),createExactExtraCurveToolV2(ports,read),createExactExtraSurfaceToolV2(ports,read),createOrderedWireCutV2(ports),createOrderedBooleanV2(ports)];
  return {start(...args){for(const t of drivers)if(t.start(...args)){
      if(t.active()){active=t;setPicking(true);}return true;}return false;},
    active:()=>!!active?.active(),managesSelection:()=>active?.managesSelection?.()===true,cancel(announce){const had=active?.cancel(announce)??false;sync();return had;},
    pick(h){return active?.pick(h)??false;},pickGroup(hits,mode){if(!active?.active())return false;
      if(active.pickGroup)return active.pickGroup(hits,mode);
      ports.report("info","Pick each operand directly in the viewport.");return true;},
    finish:async()=>{if(!active?.active())return false;const had=await active.finish();sync();return had;},
    text:r=>active?.text(r)??false};
}
