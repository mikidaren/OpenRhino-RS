import {formatMeasurement,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {ExactCurvePickV2,ExactCurveHitV2} from "../viewport/kernelReadDisplay";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {isExactPickedCornerV2,planExactPickedCornerV2,updateExactCornerOptionsV2,
  type ExactCornerCommandV2,type ExactCornerCurveV2,type ExactCornerOptionsV2,type ExactPickedCornerNameV2} from "./exactCurveEditV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2,KernelLineRenderCacheV2} from "./kernelReadProjectionV2";

type Pt=[number,number,number];
type XYZ=Readonly<{x:number;y:number;z:number}>;
type Receipt={kind:string;code?:string;message?:string};
export type ExactCornerPreviewV2=Readonly<{lease:ExactAuthoringLeaseV2;cache:KernelCurveRenderCacheV2}>;
type Ports={
  current:()=>ExactAuthoringLeaseV2|undefined;
  resolve:(pick:ExactCurvePickV2)=>KernelLineRenderCacheV2|undefined;
  mintId:()=>string;
  execute:(lease:ExactAuthoringLeaseV2,command:ExactCornerCommandV2)=>Promise<Receipt>;
  peek:(lease:ExactAuthoringLeaseV2,connector:string,command:ExactCornerCommandV2)=>Promise<{cache?:KernelCurveRenderCacheV2}>;
  paint:(preview:ExactCornerPreviewV2|undefined)=>void;
  report:(kind:"info"|"error"|"result",message:string)=>void;
  selected?:()=>readonly ExactCurvePickV2[];
  session?:()=>InteractiveSessionState|null;
  setSession?:(session:InteractiveSessionState|null)=>void;
};
type Draft={name:ExactPickedCornerNameV2;lease:ExactAuthoringLeaseV2;units:MeasurementUnit;chart:KernelDisplayPlacementV2;
  connector:string;options:ExactCornerOptionsV2;first?:ExactCurveHitV2;second?:ExactCurveHitV2;
  mode?:InteractiveSessionState;
  cornerMeta?:{cornerPt:Pt;dirA:Pt;dirB:Pt;halfAngle:number;maxRadius:number};
  committing?:boolean};
const defaults={first:2,second:2,trim:true,join:false};
const same=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2)=>
  a?.documentId===b.documentId&&a.revision===b.revision;
const tuple=(p:XYZ):Pt=>[p.x,p.y,p.z];
const add3=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const sub3=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const mul3=(a:Pt,s:number):Pt=>[a[0]*s,a[1]*s,a[2]*s];
const dot3=(a:Pt,b:Pt)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const unit3=(a:Pt):Pt=>{const n=Math.hypot(a[0],a[1],a[2]);return n>1e-12?mul3(a,1/n):[0,0,0];};
const clamp=(v:number,lo:number,hi:number)=>Math.min(hi,Math.max(lo,v));
const xyz=(p:Pt):XYZ=>({x:p[0],y:p[1],z:p[2]});

function worldPt(cache:KernelLineRenderCacheV2,p:readonly [number,number,number]):Pt{
  const {origin,x_axis,y_axis,normal}=cache.placement,[x,y,z]=p;
  return [
    origin.x+x_axis.x*x+y_axis.x*y+normal.x*z,
    origin.y+x_axis.y*x+y_axis.y*y+normal.y*z,
    origin.z+x_axis.z*x+y_axis.z*y+normal.z*z,
  ];
}
function worldLineEndpoints(cache:KernelLineRenderCacheV2):[Pt,Pt]{
  const [start,end]=cache.positions;
  return [worldPt(cache,start),worldPt(cache,end)];
}

/** Pick the retained side of each straight line so the fillet is formed at the
 * closer ends. All returned points are exact chart-plane projections. */
function autoCloserHits(pickA:ExactCurvePickV2,cacheA:KernelLineRenderCacheV2,
    pickB:ExactCurvePickV2,cacheB:KernelLineRenderCacheV2,chart:KernelDisplayPlacementV2):{
  firstHit:ExactCurveHitV2;secondHit:ExactCurveHitV2;cornerPt:Pt;maxRadius:number;halfAngle:number}{
  const origin=tuple(chart.origin),ex=tuple(chart.x_axis),ey=tuple(chart.y_axis);
  const to2=(p:Pt):[number,number]=>[dot3(sub3(p,origin),ex),dot3(sub3(p,origin),ey)];
  const to3=(p:[number,number]):Pt=>add3(origin,add3(mul3(ex,p[0]),mul3(ey,p[1])));
  const len2=(p:[number,number])=>Math.hypot(p[0],p[1]);
  const [a0,a1]=worldLineEndpoints(cacheA).map(to2) as [[number,number],[number,number]];
  const [b0,b1]=worldLineEndpoints(cacheB).map(to2) as [[number,number],[number,number]];
  const da:[number,number]=[a1[0]-a0[0],a1[1]-a0[1]],db:[number,number]=[b1[0]-b0[0],b1[1]-b0[1]];
  const denom=da[0]*db[1]-da[1]*db[0];
  let corner2:[number,number];
  if(Math.abs(denom)>1e-12){
    const s=((b0[0]-a0[0])*db[1]-(b0[1]-a0[1])*db[0])/denom;
    corner2=[a0[0]+s*da[0],a0[1]+s*da[1]];
  }else{
    let best:[number,number]|undefined,bestDist=Infinity;
    for(const p of [a0,a1])for(const q of [b0,b1]){
      const d=len2([p[0]-q[0],p[1]-q[1]]);
      if(d<bestDist){bestDist=d;best=[(p[0]+q[0])/2,(p[1]+q[1])/2];}
    }
    corner2=best??[(a0[0]+a1[0])/2,(a0[1]+a1[1])/2];
  }
  const retained=(ends:[[number,number],[number,number]]):[number,number]=>{
    const d0=len2([ends[0][0]-corner2[0],ends[0][1]-corner2[1]]);
    const d1=len2([ends[1][0]-corner2[0],ends[1][1]-corner2[1]]);
    const far=d1>d0?ends[1]:ends[0];
    const farDist=Math.max(d0,d1);
    if(!Number.isFinite(farDist)||farDist<=1e-12)return [(ends[0][0]+ends[1][0])/2,(ends[0][1]+ends[1][1])/2];
    return [corner2[0]+(far[0]-corner2[0])*0.75,corner2[1]+(far[1]-corner2[1])*0.75];
  };
  const retainedPtA=to3(retained([a0,a1])),retainedPtB=to3(retained([b0,b1])),cornerPt=to3(corner2);
  const dirA=unit3(sub3(retainedPtA,cornerPt)),dirB=unit3(sub3(retainedPtB,cornerPt));
  const cos=dot3(dirA,dirB);
  const angle=dirA.every(Number.isFinite)&&dirB.every(Number.isFinite)&&Math.hypot(...dirA)>0&&Math.hypot(...dirB)>0
    ?Math.acos(clamp(cos,-1,1)):NaN;
  const halfAngle=Number.isFinite(angle)?clamp(angle/2,0.05,Math.PI/2-0.05):Math.PI/4;
  const minLen=Math.min(len2(da),len2(db));
  const maxRadius=Number.isFinite(minLen)?Math.max(1e-3,minLen*0.9):1e-3;
  return {firstHit:{pick:pickA,point:xyz(retainedPtA)},secondHit:{pick:pickB,point:xyz(retainedPtB)},
    cornerPt,maxRadius,halfAngle};
}

function radiusFromPointer(pointer:Pt,cornerPt:Pt,halfAngle:number,maxRadius:number):number{
  const dist=Math.hypot(pointer[0]-cornerPt[0],pointer[1]-cornerPt[1],pointer[2]-cornerPt[2]);
  return Math.max(1e-4,Math.min(maxRadius,Number.isFinite(dist)?dist*Math.sin(halfAngle):maxRadius));
}

function buildFilletPreview(cornerPt:Pt,firstVec:Pt,secondVec:Pt,radius:number,
    units:MeasurementUnit,anchor:Pt):InteractivePreview{
  const u=unit3(firstVec),v=unit3(secondVec);
  const fallbackU:Pt=Math.hypot(...u)>0?u:[1,0,0];
  const fallbackV:Pt=Math.hypot(...v)>0?v:[0,1,0];
  const cos=clamp(dot3(fallbackU,fallbackV),-1,1);
  const theta=Math.acos(cos),half=clamp(theta/2,0.05,Math.PI/2-0.05);
  const r=Math.max(1e-4,Number.isFinite(radius)?radius:1e-4);
  const tangent=r/Math.tan(half),guideLen=Math.max(tangent+r,r*2,1e-3);
  const guideLines:InteractivePreview["guideLines"]=[
    {from:cornerPt,to:add3(cornerPt,mul3(fallbackU,guideLen)),dashed:true},
    {from:cornerPt,to:add3(cornerPt,mul3(fallbackV,guideLen)),dashed:true},
  ];
  const bisector=unit3(add3(fallbackU,fallbackV));
  const axis:Pt=Math.hypot(...bisector)>0?bisector:unit3([-fallbackV[1],fallbackV[0],fallbackV[2]]);
  const center=add3(cornerPt,mul3(axis,r/Math.sin(half)));
  const e1=unit3(sub3(add3(cornerPt,mul3(fallbackU,tangent)),center));
  const e2=unit3(sub3(add3(cornerPt,mul3(fallbackV,tangent)),center));
  const arcCos=clamp(dot3(e1,e2),-1,1),sweep=Math.acos(arcCos);
  let perp=unit3(sub3(e2,mul3(e1,arcCos)));
  if(Math.hypot(...perp)<=0)perp=unit3([-e1[1],e1[0],e1[2]]);
  const steps=16,arc:Pt[]=[];
  for(let i=0;i<=steps;i++){
    const a=sweep*i/steps;
    arc.push(add3(center,mul3(add3(mul3(e1,Math.cos(a)),mul3(perp,Math.sin(a))),r)));
  }
  for(let i=1;i<arc.length;i++)guideLines.push({from:arc[i-1],to:arc[i]});
  return {curves:[],meshes:[],markers:[],guideLines,
    dimensionLabel:"R "+formatMeasurement(r,1,units),dimensionAnchor:anchor};
}

export function createExactCornerToolV2(ports:Ports){
  let draft:Draft|undefined;
  let candidate:ExactCurveHitV2|undefined;
  let latest:{draft:Draft;key:string;command:ExactCornerCommandV2}|undefined;
  let running:Promise<void>|undefined;
  const live=(d:Draft)=>draft===d&&same(ports.current(),d.lease);
  const length=(d:Draft,value:number)=>formatMeasurement(value,1,d.units);
  const describe=(d:Draft)=>d.name+": pick the "+(d.first?"second":"first")+" straight line on the side to keep. "+
    (d.name==="Fillet"?"Radius="+length(d,d.options.first):"Distances="+length(d,d.options.first)+","+length(d,d.options.second))+
    ", Trim="+(d.options.trim?"Yes":"No")+", Join="+(d.options.join?"Yes":"No")+".";
  const prompt=(d:Draft)=>ports.report("info",describe(d));
  const interactive=()=>!!ports.setSession;
  function clearHover(){
    if(!latest)return;
    latest=undefined;ports.paint(undefined);
  }
  function cancel(announce=true){
    if(!draft)return false;
    const d=draft;draft=undefined;candidate=undefined;clearHover();
    if(d.mode&&(!ports.session||ports.session()===d.mode))ports.setSession?.(null);
    if(announce)ports.report("info",d.name+": cancelled. No geometry changed.");
    return true;
  }
  function cornerMeta(firstHit:ExactCurveHitV2,secondHit:ExactCurveHitV2,
      cornerPt:Pt,halfAngle:number,maxRadius:number):NonNullable<Draft["cornerMeta"]>{
    return {cornerPt,dirA:unit3(sub3(tuple(firstHit.point),cornerPt)),
      dirB:unit3(sub3(tuple(secondHit.point),cornerPt)),halfAngle,maxRadius};
  }
  function captureRadius(d:Draft){
    const meta=d.cornerMeta;
    if(!meta||!d.first||!d.second)return;
    const cornerMeta=meta;
    const usable=()=>draft===d&&same(ports.current(),d.lease)&&(!ports.session||ports.session()===d.mode);
    const radiusAt=(pt:Pt)=>radiusFromPointer(pt,cornerMeta.cornerPt,cornerMeta.halfAngle,cornerMeta.maxRadius);
    function point(pt:Pt){
      if(!usable()||!pt.every(Number.isFinite))return;
      d.options={...d.options,first:radiusAt(pt)};
      void commitCorner(d,d.second!);
    }
    function hover(pt:Pt){
      if(!usable()||!pt.every(Number.isFinite))return;
      d.options={...d.options,first:radiusAt(pt)};
      void hoverHit(d.second);
    }
    function preview(pt:Pt):InteractivePreview|null{
      if(!usable()||!pt.every(Number.isFinite))return null;
      return buildFilletPreview(cornerMeta.cornerPt,cornerMeta.dirA,cornerMeta.dirB,radiusAt(pt),d.units,pt);
    }
    function text(raw:string){
      if(!usable())return;
      const s=raw.trim();
      const bare=/^[+\-.\d]/.test(s);
      if(!s||(!bare&&!/^(?:radius|trim|join)\s*=/i.test(s)))return;
      const next=updateExactCornerOptionsV2(d.name,d.options,s,d.units);
      if(!next){ports.report("error",d.name+": enter a positive radius (or Radius/Trim/Join value).");return;}
      d.options=next;
      if(bare){void commitCorner(d,d.second!);return;}
      if(d.mode){d.mode.options.Radius=length(d,d.options.first);
        d.mode.options.Trim=d.options.trim?"Yes":"No";d.mode.options.Join=d.options.join?"Yes":"No";}
      ports.report("info",d.name+": Radius="+length(d,d.options.first)+
        ", Trim="+(d.options.trim?"Yes":"No")+", Join="+(d.options.join?"Yes":"No")+".");
      void hoverHit(d.second);
    }
    function finish(){
      if(!usable())return;
      void commitCorner(d,d.second!);
    }
    d.mode={commandName:"Fillet",stepIndex:2,
      prompt:"Fillet: drag mouse to adjust radius, click or press Enter to apply.",
      options:{Radius:length(d,d.options.first),Trim:d.options.trim?"Yes":"No",Join:d.options.join?"Yes":"No"},
      pickedPoints:[],selectedTargetIds:[d.first.pick.entityId,d.second.pick.entityId],
      pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
      exactCurveConstruction:{point,hover,preview,text,finish}};
    ports.setSession?.(d.mode);
    ports.report("info",d.mode.prompt);
  }
  function start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2){
    if(!isExactPickedCornerV2(name))return false;
    cancel(false);
    const lease=ports.current(),options=updateExactCornerOptionsV2(name,defaults,raw,units);
    if(!lease){ports.report("error",name+": no active exact document.");return true;}
    if(!options){ports.report("error",name+": invalid radius, distances or Yes/No option.");return true;}
    draft={name,lease,units,chart,connector:ports.mintId(),options};
    if(interactive()&&name==="Fillet"&&!raw.trim()){
      const pre=ports.selected?.()??[];
      if(pre.length===2){
        const cacheA=ports.resolve(pre[0]!),cacheB=ports.resolve(pre[1]!);
        if(cacheA&&cacheB){
          const auto=autoCloserHits(pre[0]!,cacheA,pre[1]!,cacheB,chart);
          draft.first=auto.firstHit;draft.second=auto.secondHit;
          draft.cornerMeta=cornerMeta(auto.firstHit,auto.secondHit,auto.cornerPt,auto.halfAngle,auto.maxRadius);
          captureRadius(draft);
          return true;
        }
      }
    }
    prompt(draft);return true;
  }
  function text(raw:string){
    const d=draft;
    if(!d||!raw.trim()||!/^(?:[+\-.\d]|(?:radius|distances|distancea|distanceb|trim|join)\b)/i.test(raw.trim()))return false;
    if(d.committing){ports.report("info",d.name+": finishing the current corner.");return true;}
    const next=updateExactCornerOptionsV2(d.name,d.options,raw,d.units);
    if(!next){ports.report("error",d.name+": enter a positive length (or two comma-separated distances), Trim=Yes/No, or Join=Yes/No.");return true;}
    d.options=next;prompt(d);
    void hoverHit(candidate);
    return true;
  }
  function source(d:Draft,h:ExactCurveHitV2):ExactCornerCurveV2|undefined{
    if(!same(h.pick,d.lease))return;
    const cache=ports.resolve(h.pick);
    return cache?{cache,point:h.point}:undefined;
  }
  function plan(d:Draft,h:ExactCurveHitV2){
    const a=d.first&&source(d,d.first),b=source(d,h);
    return a&&b?planExactPickedCornerV2(d.name,d.options,a,b,d.chart,d.connector):undefined;
  }
  function hoverHit(h?:ExactCurveHitV2){
    const d=draft;candidate=h;
    const resolution=d&&h&&!d.committing&&live(d)?plan(d,h):undefined;
    const command=resolution?.kind==="ready"?resolution.command:undefined;
    if(!d||!command){clearHover();return running;}
    const key=JSON.stringify(command);
    if(latest?.key===key)return running;
    const queued={draft:d,key,command};latest=queued;
    ports.paint(undefined);
    // At most one request in flight. A newer hover position/option replaces,
    // rather than queues behind, the previous pending candidate.
    if(!running){
      running=(async()=>{
        for(let item=latest;item;){
          let result:Awaited<ReturnType<Ports["peek"]>>={};
          try{result=await ports.peek(item.draft.lease,item.draft.connector,item.command);}catch{/* preview stays empty */}
          if(latest===item){
            if(result.cache&&live(item.draft)&&!item.draft.committing)
              ports.paint({lease:item.draft.lease,cache:result.cache});
            break;
          }
          item=latest;
        }
      })().finally(()=>{running=undefined;});
    }
    return running;
  }
  async function commitCorner(d:Draft,h:ExactCurveHitV2){
    const resolution=plan(d,h);
    if(resolution?.kind!=="ready"){
      clearHover();
      ports.report("info",d.name+": "+(resolution?.reason??"the first line is no longer available")+". No geometry changed.");
      return true;
    }
    const cmd=resolution.command;
    d.committing=true;clearHover();await running;
    if(!live(d)||!source(d,h)||!source(d,d.first!)){
      if(draft===d)cancel(false);
      return true;
    }
    try{
      const result=await ports.execute(d.lease,cmd);
      if(draft!==d)return true;
      if(result.kind==="published"){
        cancel(false);ports.report("result",d.name+": exact corner created. Undo restores the original lines.");
      }else{
        d.committing=false;
        ports.report("error",d.name+": "+(result.code??result.kind)+(result.message?": "+result.message:"")+". Exact corner was not confirmed.");
      }
    }catch{
      if(draft===d){d.committing=false;ports.report("error",d.name+": could not verify the exact corner.");}
    }
    return true;
  }
  async function pick(h:ExactCurveHitV2){
    const d=draft;if(!d)return false;
    if(d.committing)return true;
    if(!live(d)){cancel(false);ports.report("error",d.name+": selection expired. No geometry changed.");return true;}
    if(!source(d,h)){ports.report("info",d.name+": pick an editable exact straight line.");return true;}
    if(!d.first){d.first=h;prompt(d);return true;}
    if(interactive()&&d.name==="Fillet"&&!d.mode){
      const a=source(d,d.first),b=source(d,h);
      if(a&&b){
        const auto=autoCloserHits(d.first.pick,a.cache,h.pick,b.cache,d.chart);
        d.first=auto.firstHit;d.second=auto.secondHit;
        d.cornerMeta=cornerMeta(auto.firstHit,auto.secondHit,auto.cornerPt,auto.halfAngle,auto.maxRadius);
        captureRadius(d);
        return true;
      }
    }
    return commitCorner(d,h);
  }
  function finish(){
    if(!draft)return false;
    if(!draft.committing)prompt(draft);
    return true;
  }
  return {start,cancel,text,pick,hover:hoverHit,finish,active:()=>!!draft,hovering:()=>!!draft?.first&&!draft.committing};
}
