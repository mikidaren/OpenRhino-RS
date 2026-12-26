import {crossPt,normalizeCPlane} from "../viewport/cplane";
import {filletLinePair} from "./exactFilletLinePairV2";
import {formatMeasurement,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {ExactCurvePickV2,ExactCurveHitV2} from "../viewport/kernelReadDisplay";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {isExactPickedCornerV2,planExactPickedCornerV2,updateExactCornerOptionsV2,
  type ExactCornerCommandV2,type ExactCornerCurveV2,type ExactCornerOptionsV2,type ExactPickedCornerNameV2} from "./exactCurveEditV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2} from "./kernelReadProjectionV2";

type Pt=[number,number,number];
type XYZ=Readonly<{x:number;y:number;z:number}>;
type Receipt={kind:string;code?:string;message?:string};
export type ExactCornerPreviewV2=Readonly<{lease:ExactAuthoringLeaseV2;cache:KernelCurveRenderCacheV2}>;
type Ports={
  current:()=>ExactAuthoringLeaseV2|undefined;
  resolve:(pick:ExactCurvePickV2)=>KernelCurveRenderCacheV2|undefined;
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
  fixedRadius:boolean;
  committing?:boolean};
const defaults={first:2,second:2,trim:true,join:false};
const same=(a:ExactAuthoringLeaseV2|undefined,b:ExactAuthoringLeaseV2)=>
  a?.documentId===b.documentId&&a.revision===b.revision;
const tuple=(p:XYZ):Pt=>[p.x,p.y,p.z];
const add3=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const sub3=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const mul3=(a:Pt,s:number):Pt=>[a[0]*s,a[1]*s,a[2]*s];
const dot3=(a:Pt,b:Pt)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const xyz=(p:Pt):XYZ=>({x:p[0],y:p[1],z:p[2]});
const bareRadius=(text:string)=>/^[+\-.\d]/.test(text.trim());
const specifiesRadius=(text:string)=>bareRadius(text)||/(?:^|\s)radius\s*=/i.test(text);
const dynamicRadius=(text:string)=>/^(?:drag|dynamic)$/i.test(text);
type LinePair=Exclude<ReturnType<typeof filletLinePair>,{error:string}>;

function buildFilletPreview(cornerPt:Pt,u:Pt,v:Pt,halfAngle:number,radius:number,
    units:MeasurementUnit,anchor:Pt):InteractivePreview{
  const tangent=radius/Math.tan(halfAngle),guideLen=Math.max(tangent+radius,radius*2);
  const guideLines:InteractivePreview["guideLines"]=[
    {from:cornerPt,to:add3(cornerPt,mul3(u,guideLen)),dashed:true},
    {from:cornerPt,to:add3(cornerPt,mul3(v,guideLen)),dashed:true},
  ];
  // Only the Rust preview receipt paints the actual arc. The guides annotate radius.
  return {curves:[],meshes:[],markers:[],guideLines,
    dimensionLabel:"R "+formatMeasurement(radius,1,units),dimensionAnchor:anchor};
}

export function createExactCornerToolV2(ports:Ports){
  let draft:Draft|undefined;
  let candidate:ExactCurveHitV2|undefined;
  let latest:{draft:Draft;key:string;command:ExactCornerCommandV2}|undefined;
  let running:Promise<void>|undefined;
  const live=(d:Draft)=>draft===d&&same(ports.current(),d.lease);
  const length=(d:Draft,value:number)=>formatMeasurement(value,1,d.units);
  const describe=(d:Draft)=>d.name+": pick the "+(d.first?"second":"first")+(d.name==="Fillet"?" line or circular arc":" straight line")+" on the side to keep. "+
    (d.name==="Fillet"?"Radius="+length(d,d.options.first):"Distances="+length(d,d.options.first)+","+length(d,d.options.second))+
    ", Trim="+(d.options.trim?"Yes":"No")+", Join="+(d.options.join?"Yes":"No")+"."+
    (d.name==="Fillet"&&d.first?" U undoes the first pick.":"");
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
  function captureRadius(d:Draft,first:ExactCurveHitV2,second:ExactCurveHitV2,pair:LinePair){
    const corner=pair.corner;
    const signA=Math.sign(dot3(sub3(tuple(first.point),corner),pair.u)),
      signB=Math.sign(dot3(sub3(tuple(second.point),corner),pair.v));
    if(!signA||!signB){
      if(!signA)d.first=undefined;
      ports.report("info","Fillet: pick the "+(!signA?"first":"second")+" retained side away from the support intersection.");
      return;
    }
    d.first=first;d.second=second;
    const dirA=mul3(pair.u,signA),dirB=mul3(pair.v,signB);
    const halfAngle=Math.atan2(Math.hypot(...crossPt(dirA,dirB)),dot3(dirA,dirB))/2;
    const usable=()=>live(d)&&!d.committing&&(!ports.session||ports.session()===d.mode);
    const radiusAt=(pt:Pt)=>d.fixedRadius?d.options.first:Math.hypot(...sub3(pt,corner))*Math.sin(halfAngle);
    const changeRadius=(radius:number)=>{d.options={...d.options,first:radius,second:radius};};
    const optionValues=()=>({Radius:length(d,d.options.first),Trim:d.options.trim?"Yes":"No",Join:d.options.join?"Yes":"No",Drag:""});
    function point(pt:Pt){
      if(!usable()||!pt.every(Number.isFinite))return;
      const radius=radiusAt(pt);
      if(!(radius>0&&Number.isFinite(radius))){ports.report("info","Fillet: choose a positive radius.");return;}
      changeRadius(radius);
      void commitCorner(d,second);
    }
    function hover(pt:Pt){
      if(!usable()||d.fixedRadius||!pt.every(Number.isFinite))return;
      const radius=radiusAt(pt);
      if(!(radius>0&&Number.isFinite(radius))){clearHover();return;}
      changeRadius(radius);
      void hoverHit(second);
    }
    function preview(pt:Pt):InteractivePreview|null{
      if(!usable()||!pt.every(Number.isFinite))return null;
      return buildFilletPreview(corner,dirA,dirB,halfAngle,radiusAt(pt),d.units,pt);
    }
    function text(raw:string,cursor?:Pt){
      if(!usable())return;
      const s=raw.trim().replace(/^_/,"");
      if(!s){finish();return;}
      if(dynamicRadius(s)){
        d.fixedRadius=false;
        if(cursor)hover(cursor);else void hoverHit(second);
        ports.report("info",d.mode!.prompt);
        return;
      }
      const bare=bareRadius(s);
      if(!bare&&!/^(?:radius|trim|join)\s*=/i.test(s))return;
      const next=updateExactCornerOptionsV2(d.name,d.options,s,d.units);
      if(!next){ports.report("error",d.name+": enter a positive radius (or Radius/Trim/Join value).");return;}
      d.options=next;if(specifiesRadius(s))d.fixedRadius=true;
      if(bare){finish();return;}
      Object.assign(d.mode!.options,optionValues());
      ports.report("info",d.name+": Radius="+length(d,d.options.first)+
        ", Trim="+(d.options.trim?"Yes":"No")+", Join="+(d.options.join?"Yes":"No")+".");
      void hoverHit(second);
    }
    function finish(){
      if(!usable())return;
      void commitCorner(d,second);
    }
    d.mode={commandName:"Fillet",stepIndex:2,
      prompt:"Fillet: drag mouse to adjust radius, click or press Enter to apply.",
      options:optionValues(),
      // Radius follows the actual arc plane (e.g. an upper floor), not Z=0.
      centerArcPlane:normalizeCPlane({name:"Fillet",origin:corner,xAxis:dirA,yAxis:dirB}),
      pickedPoints:[],selectedTargetIds:[first.pick.entityId,second.pick.entityId],
      pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
      exactCurveConstruction:{point,hover,preview,text,finish,dragToPick:true}};
    ports.setSession?.(d.mode);
    ports.report("info",d.mode.prompt);
    void hoverHit(second);
  }
  function start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2){
    if(!isExactPickedCornerV2(name))return false;
    cancel(false);
    const input=raw.trim().replace(/^_/,"");
    const lease=ports.current(),options=updateExactCornerOptionsV2(name,defaults,input,units);
    if(!lease){ports.report("error",name+": no active exact document.");return true;}
    if(!options){ports.report("error",name+": invalid radius, distances or Yes/No option.");return true;}
    draft={name,lease,units,chart,connector:ports.mintId(),options,fixedRadius:name==="Fillet"&&specifiesRadius(input)};
    if(interactive()&&name==="Fillet"){
      const pre=ports.selected?.()??[];
      if(pre.length===2){
        const cacheA=ports.resolve(pre[0]!),cacheB=ports.resolve(pre[1]!);
        if(cacheA?.representation==="line"&&cacheB?.representation==="line"){
          const pair=filletLinePair(cacheA,cacheB);
          if("error" in pair){ports.report("info",name+": "+pair.error+".");prompt(draft);return true;}
          // Preselection conveys IDs only. Only here may the endpoints infer retained rays.
          captureRadius(draft,{pick:pre[0]!,point:xyz(pair.farA)},{pick:pre[1]!,point:xyz(pair.farB)},pair);
          return true;
        }
      }
    }
    prompt(draft);return true;
  }
  function text(raw:string){
    const d=draft,s=raw.trim().replace(/^_/,"");
    if(!d)return false;
    const drag=d.name==="Fillet"&&dynamicRadius(s);
    const undo=d.name==="Fillet"&&d.first&&!d.mode&&/^(?:u|undo)$/i.test(s);
    if(!drag&&!undo&&!/^(?:[+\-.\d]|(?:radius|distances|distancea|distanceb|trim|join)\b)/i.test(s))return false;
    if(d.committing){ports.report("info",d.name+": finishing the current corner.");return true;}
    if(d.mode?.exactCurveConstruction){d.mode.exactCurveConstruction.text(s);return true;}
    if(undo){d.first=undefined;candidate=undefined;clearHover();prompt(d);return true;}
    if(drag){d.fixedRadius=false;prompt(d);return true;}
    const next=updateExactCornerOptionsV2(d.name,d.options,s,d.units);
    if(!next){ports.report("error",d.name+": enter a positive length (or two comma-separated distances), Trim=Yes/No, or Join=Yes/No.");return true;}
    d.options=next;if(d.name==="Fillet"&&specifiesRadius(s))d.fixedRadius=true;
    prompt(d);
    void hoverHit(candidate);
    return true;
  }
  function source(d:Draft,h:ExactCurveHitV2):ExactCornerCurveV2|undefined{
    if(!same(h.pick,d.lease))return;
    const cache=ports.resolve(h.pick);
    if(cache?.representation==="line"||d.name==="Fillet"&&cache?.representation==="conic_polyline")return {cache,point:h.point};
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
        try{for(let item=latest;item;){
          let result:Awaited<ReturnType<Ports["peek"]>>={};
          try{result=await ports.peek(item.draft.lease,item.draft.connector,item.command);}catch{/* preview stays empty */}
          if(latest===item){
            if(live(item.draft)&&!item.draft.committing){
              if(result.cache)ports.paint({lease:item.draft.lease,cache:result.cache});
              else if(item.draft.mode&&item.draft.fixedRadius){
                const e=item.command.edits[0];
                if(e.operation==="fillet_2d_directed")ports.report("info","Fillet: no native preview for Radius="+length(item.draft,e.radius)+". Adjust the radius or choose Drag.");
              }
            }
            break;
          }
          item=latest;
        }}finally{running=undefined;}
      })();
    }
    return running;
  }
  async function commitCorner(d:Draft,h:ExactCurveHitV2){
    if(d.committing)return true;
    const resolution=plan(d,h);
    if(resolution?.kind!=="ready"){
      clearHover();
      ports.report("info",d.name+": "+(resolution?.reason??"the first curve is no longer available")+". No geometry changed.");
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
        cancel(false);ports.report("result",d.name+": exact corner created. Undo restores the original curves.");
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
    if(!source(d,h)){ports.report("info",d.name+(d.name==="Fillet"?": pick an editable exact line or circular arc.":": pick an editable exact straight line."));return true;}
    if(!d.first){d.first=h;prompt(d);return true;}
    if(interactive()&&d.name==="Fillet"&&!d.mode&&!d.fixedRadius){
      const a=source(d,d.first),b=source(d,h);
      if(a?.cache.representation==="line"&&b?.cache.representation==="line"){
        const pair=filletLinePair(a.cache,b.cache);
        if("error" in pair){ports.report("info",d.name+": "+pair.error+".");return true;}
        captureRadius(d,d.first,h,pair);
        return true;
      }
    }
    return commitCorner(d,d.second??h);
  }
  function finish(){
    if(!draft)return false;
    if(draft.mode?.exactCurveConstruction?.finish)draft.mode.exactCurveConstruction.finish();
    else if(!draft.committing)prompt(draft);
    return true;
  }
  return {start,cancel,text,pick,hover:hoverHit,finish,active:()=>!!draft,hovering:()=>!!draft?.first&&!draft.mode&&!draft.committing};
}
