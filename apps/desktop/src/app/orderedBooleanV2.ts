import type {M2PickMode,M2Tool,M2ToolPorts} from "./m2ToolPortsV2";
import type {EditHit} from "./orderedExactEditV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";

export type OrderedBooleanNameV2 = "BooleanUnion"|"BooleanDifference"|"BooleanIntersection"|"BooleanSplit";
export type OrderedBooleanCommandV2 =
  | {type:"boolean_many";operation:"union"|"difference"|"intersection";operands:readonly string[]}
  | {type:"boolean_sets";operation:"union"|"difference"|"intersection"|"split";targets:readonly string[];tools:readonly string[]};
export type BooleanStageRequestV2 = {
  name:OrderedBooleanNameV2; command:OrderedBooleanCommandV2; sources:readonly EditHit[];
  lease:ExactAuthoringLeaseV2; allow:()=>boolean;
};
type Draft = {
  name:OrderedBooleanNameV2; lease:ExactAuthoringLeaseV2; allow:()=>boolean;
  step:"first"|"second"; first:EditHit[]; second:EditHit[];
};
const names=new Set<string>(["BooleanUnion","BooleanDifference","BooleanIntersection","BooleanSplit"]);
const setOperations={BooleanDifference:"difference",BooleanIntersection:"intersection",BooleanSplit:"split"} as const;
export function isOrderedBooleanNameV2(name:string):name is OrderedBooleanNameV2{return names.has(name);}
const picks=(s:Draft)=>[...s.first,...s.second];
const valid=(h:EditHit)=>h.kind==="body"&&h.owns();
function prompt(s:Draft){
  if(s.name==="BooleanUnion")return "BooleanUnion: select two or more exact solids, then press Enter to preview.";
  if(s.step==="first")return s.name==="BooleanDifference"?"BooleanDifference: select the solid(s) to subtract FROM, then press Enter.":
    `${s.name}: select the target solid(s), then press Enter.`;
  return s.name==="BooleanDifference"?"BooleanDifference: select the cutting solid(s) to subtract, then press Enter to preview.":
    `${s.name}: select the cutting solid(s), then press Enter to preview.`;
}
/** Ordered whole bodies remain native viewport proofs; the second set is
 * distinct from the frozen first set. Enter stages a replacement, never writes. */
export function createOrderedBooleanV2(p:M2ToolPorts):M2Tool {
  let d:Draft|undefined;
  const live=(s:Draft)=>d===s&&s.allow()&&p.current()?.documentId===s.lease.documentId&&
    p.current()?.revision===s.lease.revision&&picks(s).every(valid);
  const say=(s:Draft)=>p.report("info",prompt(s));
  function cancel(announce=true){
    const s=d;if(!s)return false;d=undefined;
    if(announce)p.report("info",s.name+": cancelled.");
    return true;
  }
  function stage(s:Draft){
    if(!live(s)){cancel(false);p.report("info",s.name+": selection changed; choose the solids again.");return;}
    const sources=picks(s), first=s.first.map(h=>h.id),second=s.second.map(h=>h.id);
    const command:OrderedBooleanCommandV2=s.name==="BooleanUnion"
      ?{type:"boolean_many",operation:"union",operands:first}
      :{type:"boolean_sets",operation:setOperations[s.name],targets:first,tools:second};
    cancel(false);
    if(!p.stageBoolean?.({name:s.name,command,sources,lease:s.lease,allow:s.allow}))
      p.report("error",s.name+": cannot display the native replacement; select the solids and retry.");
  }
  function pickGroup(hits:EditHit[],mode:M2PickMode){
    const s=d;if(!s)return false;
    if(!live(s)){cancel(false);p.report("info",s.name+": selection changed; choose the solids again.");return true;}
    // A command marquee can cross reference curves and points, but they are not operands.
    const bodies=hits.filter(hit=>hit.kind==="body");
    if((hits.length>0&&!bodies.length)||!bodies.every(valid)){
      p.report("info",s.name+": select whole editable exact solids.");return true;
    }
    const old=s[s.step],next=new Map((mode==="replace"?[]:old).map(h=>[h.id,h]));
    const frozen=new Set(s.step==="second"?s.first.map(h=>h.id):[]);
    for(const h of bodies){
      if(frozen.has(h.id))continue;
      if(mode==="remove"||(mode==="toggle"&&next.has(h.id)))next.delete(h.id);
      else if(!next.has(h.id))next.set(h.id,h);
    }
    const selected=[...next.values()];
    if(selected.length+(s.step==="second"?s.first.length:0)>16){
      p.report("info",s.name+": select at most 16 solids per native edit.");return true;
    }
    if(selected.length===old.length&&selected.every((h,i)=>h===old[i]))return true;
    s[s.step]=selected;
    if(p.setBooleanSelection?.(picks(s))===false){s[s.step]=old;return true;}
    p.report("info",`${s.name}: ${s.first.length} target(s)${s.step==="second"?", "+s.second.length+" tool(s)":""}. ${prompt(s)}`);
    return true;
  }
  function finish(){
    const s=d;if(!s)return false;
    if(!live(s)){cancel(false);p.report("info",s.name+": selection changed; choose the solids again.");return true;}
    if(s.name==="BooleanUnion"){if(s.first.length>=2)stage(s);else say(s);return true;}
    if(s.step==="first"){if(s.first.length)s.step="second";say(s);return true;}
    if(s.second.length)stage(s);else say(s);
    return true;
  }
  return {
    start(name,raw,_units,_chart,allow=()=>true){
      if(!isOrderedBooleanNameV2(name))return false;
      if(raw.trim()){p.report("info",name+": select the solids in the viewport; remove the extra command text.");return true;}
      const lease=p.current();if(!lease||!allow()||p.session()){
        p.report("info",name+": select solids in a writable exact document first.");return true;
      }
      const selected=p.selected(),pre=[...new Map(selected.map(h=>[h.id,h])).values()];
      if(pre.length>16){p.report("info",name+": select at most 16 solids per native edit.");return true;}
      const usable=pre.every(valid);
      const s:Draft=d={name,lease,allow,step:"first",first:usable?pre:[],second:[]};
      if(!usable){p.setBooleanSelection?.([]);say(s);return true;}
      if(pre.length>=2){
        if(name!=="BooleanUnion"){s.first=pre.slice(0,1);s.second=pre.slice(1);s.step="second";}
        if(p.setBooleanSelection?.(picks(s))===false){cancel(false);return true;}
        stage(s);return true;
      }
      if(pre.length===1&&name!=="BooleanUnion")s.step="second";
      say(s);return true;
    },
    pick:hit=>pickGroup([hit],"add"),pickGroup,finish,text:()=>false,cancel,active:()=>!!d,managesSelection:()=>!!d,
  };
}
