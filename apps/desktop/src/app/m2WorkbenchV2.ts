import {createExactSubdToolV2} from "./exactSubdToolV2";
import {createArchitectCurveToolsV2} from "./architectCurveToolsV2";
import {createExactExtraCurveToolV2} from "./exactExtraCurveToolV2";
import {createExactProjectPullToolV2} from "./exactProjectPullToolV2";
import {createExactSetPtToolV2} from "./exactSetPtToolV2";
import {createExactExtraSurfaceToolV2} from "./exactExtraSurfaceToolV2";
import {createOrderedWireCutV2} from "./orderedWireCutV2";
import {createOrderedBooleanV2} from "./orderedBooleanV2";
import {prepareEdgeSrfV2} from "./edgeSrfCommandV2";
import {prepareMergeAllCoplanarFacesV2} from "./exactMergeCoplanarV2";
import {createSphereDiameterV2} from "./m2SphereDiameterV2";
import {createM2SelectionToolV2} from "./m2SelectionToolV2";
import type {EditHit} from "./orderedExactEditV2";
import type {M2Tool,M2ToolPorts} from "./m2ToolPortsV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

export function createM2WorkbenchV2(p:M2ToolPorts,read:()=>KernelReadProjectionV2|undefined,setPicking:(on:boolean,component?:"edge"|"face")=>void,
    publishRebuildSelection?:(hits:readonly EditHit[])=>boolean):M2Tool{
  type Start=Parameters<M2Tool["start"]>;
  let active:M2Tool|undefined;
  let pending:{args:Start;session:NonNullable<ReturnType<M2ToolPorts["session"]>>}|undefined;
  let seed:EditHit[]|undefined;
  const sync=()=>{
    if(active&&!active.active())active=undefined;
    const component=active?.componentPicking?.();
    if(component)setPicking(true,component);else setPicking(!!pending||!!active);
  };
  const ports={...p,selected:()=>seed??p.selected(),
    setSession(next:Parameters<M2ToolPorts["setSession"]>[0]){p.setSession(next);queueMicrotask(sync);},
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
  const architect=createArchitectCurveToolsV2(ports,publishRebuildSelection),curve=createExactExtraCurveToolV2(ports,read),surface=createExactExtraSurfaceToolV2(ports,read);
  const drivers:M2Tool[]=[createExactSubdToolV2(ports,read),createSphereDiameterV2(ports),selection,architect,curve,surface,createExactProjectPullToolV2(ports,read),createExactSetPtToolV2(ports),createOrderedWireCutV2(ports),createOrderedBooleanV2(ports)];
  function startDriver(t:M2Tool,args:Start,hits?:EditHit[]){
    seed=hits;
    try{
      const [name,raw,units,chart,authorized,creation,readChart]=args;
      // Only the curve ChangeDegree can create a copy; keep the surface wire in place.
      if(!t.start(name,raw,units,chart,authorized,t===surface&&name==="ChangeDegree"?undefined:creation,readChart))return false;
      if(t.active())active=t;
      sync();return true;
    }finally{seed=undefined;}
  }
  function cancelPending(){
    if(!pending)return false;
    const old=pending;pending=undefined;
    if(p.session()===old.session)p.setSession(null);
    sync();return true;
  }
  const curveDriver=(name:string)=>name==="Rebuild"?architect:curve;
  function choose(hits:EditHit[]){
    if(!pending)return false;
    const args=pending.args,owned=hits.filter(h=>h.owns()&&h.kind!=="point"),first=owned[0];
    if(first){
      cancelPending();
      const driver=first.kind==="body"?surface:curveDriver(args[0]);
      const selected=owned.filter(h=>h.kind===first.kind);
      if(driver===architect){
        // This is a first postselection pick, not a completed preselection.
        if(startDriver(driver,args,[]))driver.pickGroup?.(selected,"add");
      }else startDriver(driver,args,selected);
    }
    return true;
  }
  return {start(...args){
      const [name,raw]=args;
      if(name==="Rebuild"||name==="ChangeDegree"){
        const surfaceHint=/(?:^|\s)_?Surface(?:\s|$)|(?:^|\s)_?(?:[UV](?:Count|Degree))\s*=/i.test(raw),
          curveHint=(name==="Rebuild"&&/^\s*\d+(?:\s+\d+)?\s*$/.test(raw))||/(?:^|\s)_?Curve(?:\s|$)|(?:^|\s)_?(?:PointCount|Count|Degree)\s*=/i.test(raw);
        if(surfaceHint||curveHint)return startDriver(surfaceHint?surface:curveDriver(name),args);
        const picks=p.selected().filter(h=>h.owns()&&h.kind!=="point");
        if(picks[0])return startDriver(picks[0].kind==="body"?surface:curveDriver(name),args,picks.filter(h=>h.kind===picks[0].kind));
        const session:NonNullable<ReturnType<M2ToolPorts["session"]>>={commandName:name,stepIndex:0,
          prompt:name+": select a curve or surface.",options:{__selecting:"Yes"},pickedPoints:[],selectedTargetIds:[],
          canFinishWithEnter:false,pickConstraint:{kind:"cplane"},
          exactTransformPostSelect:()=>pending?.session===session&&p.session()===session,exactDocumentCancel:()=>{if(pending?.session===session)cancelPending();}};
        pending={args,session};p.setSession(session);sync();return true;
      }
      for(const t of drivers)if(startDriver(t,args))return true;
      return false;
    },
    active:()=>!!pending||!!active?.active(),managesSelection:()=>!!pending||active?.managesSelection?.()===true,
    componentPicking:()=>active?.componentPicking?.(),cancel(announce){const had=cancelPending()||(active?.cancel(announce)??false);sync();return had;},
    pick(h){if(pending)return choose([h]);const had=active?.pick(h)??false;sync();return had;},
    pickGroup(hits,mode){if(pending)return mode==="remove"||choose(hits);if(!active?.active())return false;
      if(active.pickGroup){const had=active.pickGroup(hits,mode);sync();return had;}
      ports.report("info","Pick each operand directly in the viewport.");return true;},
    finish:async()=>{if(pending){ports.report("info",pending.session.prompt);return true;}if(!active?.active())return false;const had=await active.finish();sync();return had;},
    text:r=>{const had=active?.text(r)??false;sync();return had;}};
}
