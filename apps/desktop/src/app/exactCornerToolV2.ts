import {crossPt,normalizeCPlane} from "../viewport/cplane";
import {filletLinePair} from "./exactFilletLinePairV2";
import {formatMeasurement,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import type {ExactCurvePickV2,ExactCurveHitV2} from "../viewport/kernelReadDisplay";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {isExactPickedCornerV2,planExactPickedCornerV2,updateExactCornerOptionsV2,
  type ExactCornerCommandV2,type ExactCornerCurveV2,type ExactCornerOptionsV2,type ExactPickedCornerNameV2} from "./exactCurveEditV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import type {M2Ghost} from "./m2ToolPortsV2";
import {paintPreviewFrameV2,type PreviewFrameV2} from "./splitResultPreviewV2";

type Pt=[number,number,number];
type XYZ=Readonly<{x:number;y:number;z:number}>;
type Receipt={kind:string;code?:string;message?:string};
export type ExactCornerPreviewV2=Readonly<{lease:ExactAuthoringLeaseV2;cache:KernelCurveRenderCacheV2}>;
type CornerGhost=M2Ghost&{trimSources?:readonly string[]};
type Ports={
  current:()=>ExactAuthoringLeaseV2|undefined;
  resolve:(pick:ExactCurvePickV2)=>KernelCurveRenderCacheV2|undefined;
  mintId:()=>string;
  execute:(lease:ExactAuthoringLeaseV2,command:ExactCornerCommandV2)=>Promise<Receipt>;
  peek:(lease:ExactAuthoringLeaseV2,command:ExactCornerCommandV2)=>Promise<readonly KernelCurveRenderCacheV2[]|undefined>;
  paint:(preview:(CornerGhost&PreviewFrameV2)|undefined)=>void;
  report:(kind:"info"|"error"|"result",message:string)=>void;
  selected?:()=>readonly ExactCurvePickV2[];
  session?:()=>InteractiveSessionState|null;
  setSession?:(session:InteractiveSessionState|null)=>void;
  setPicking?:(active:boolean)=>void;
};
type Draft={name:ExactPickedCornerNameV2;lease:ExactAuthoringLeaseV2;units:MeasurementUnit;chart:KernelDisplayPlacementV2;
  connector:string;options:ExactCornerOptionsV2;first?:ExactCurveHitV2;second?:ExactCurveHitV2;
  mode?:InteractiveSessionState;
  fixedRadius:boolean;explicitDrag:boolean;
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
  let latest:{draft:Draft;key:string;command:ExactCornerCommandV2;frame?:ReturnType<typeof paintPreviewFrameV2>}|undefined;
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
    latest.frame?.retire();
    latest=undefined;ports.paint(undefined);
  }
  function cancel(announce=true){
    if(!draft)return false;
    const d=draft;draft=undefined;candidate=undefined;clearHover();ports.setPicking?.(false);
    if(d.mode&&(!ports.session||ports.session()===d.mode))ports.setSession?.(null);
    if(announce)ports.report("info",d.name+": cancelled. No geometry changed.");
    return true;
  }
  function captureRadius(d:Draft,first:ExactCurveHitV2,second:ExactCurveHitV2,pair?:LinePair){
    const anchor=tuple(second.point);
    let plane,dragRadius:(pt:Pt)=>number,lineGuides:((pt:Pt,radius:number)=>InteractivePreview)|undefined;
    let cursor=anchor,origin=anchor,base=d.options.first;
    if(pair){
      const corner=pair.corner;
      const signA=Math.sign(dot3(sub3(tuple(first.point),corner),pair.u)),
        signB=Math.sign(dot3(sub3(anchor,corner),pair.v));
      if(!signA||!signB){
        if(!signA)d.first=undefined;
        ports.report("info","Fillet: pick the "+(!signA?"first":"second")+" retained side away from the support intersection.");
        return;
      }
      const dirA=mul3(pair.u,signA),dirB=mul3(pair.v,signB);
      const halfAngle=Math.atan2(Math.hypot(...crossPt(dirA,dirB)),dot3(dirA,dirB))/2;
      plane=normalizeCPlane({name:"Fillet",origin:corner,xAxis:dirA,yAxis:dirB});
      dragRadius=pt=>Math.hypot(...sub3(pt,corner))*Math.sin(halfAngle);
      lineGuides=(pt,radius)=>buildFilletPreview(corner,dirA,dirB,halfAngle,radius,d.units,pt);
    }else{
      // This is a gesture plane, not inferred curve geometry. Keep the two
      // original hits fixed; only the signed radius delta goes to Rust.
      plane=normalizeCPlane({name:"Fillet radius",origin:anchor,xAxis:tuple(d.chart.x_axis),yAxis:tuple(d.chart.y_axis)});
      const chord=sub3(anchor,tuple(first.point)),x=dot3(chord,plane.xAxis),y=dot3(chord,plane.yAxis);
      const span=Math.hypot(x,y),direction=span>8*Number.EPSILON*Math.hypot(...chord)?
        add3(mul3(plane.xAxis,x/span),mul3(plane.yAxis,y/span)):plane.xAxis;
      dragRadius=pt=>base+dot3(sub3(pt,origin),direction);
    }
    d.first=first;d.second=second;
    const usable=()=>live(d)&&d.mode===mode&&!d.committing&&(!ports.session||ports.session()===mode);
    const radiusAt=(pt:Pt)=>d.fixedRadius?d.options.first:dragRadius(pt);
    const changeRadius=(radius:number)=>{d.options={...d.options,first:radius,second:radius};};
    const optionValues=()=>({Radius:length(d,d.options.first),Trim:d.options.trim?"Yes":"No",Join:d.options.join?"Yes":"No",Drag:""});
    function point(pt:Pt){
      if(!usable()||!pt.every(Number.isFinite))return;
      cursor=pt;
      const radius=radiusAt(pt);
      if(!(radius>0&&Number.isFinite(radius))){clearHover();ports.report("info","Fillet: choose a positive radius.");return;}
      changeRadius(radius);
      void commitCorner(d,second);
    }
    function hover(pt:Pt){
      if(!usable()||!pt.every(Number.isFinite))return;
      cursor=pt;
      if(d.fixedRadius)return;
      const radius=radiusAt(pt);
      if(!(radius>0&&Number.isFinite(radius))){clearHover();return;}
      changeRadius(radius);
      void hoverHit(second);
    }
    function preview(pt:Pt):InteractivePreview|null{
      if(!usable()||!pt.every(Number.isFinite))return null;
      const radius=radiusAt(pt);
      return lineGuides?lineGuides(pt,radius):radius>0&&Number.isFinite(radius)?
        {curves:[],meshes:[],markers:[],guideLines:[],dimensionLabel:"R "+length(d,radius),dimensionAnchor:pt}:null;
    }
    function text(raw:string,at?:Pt){
      if(!usable())return;
      const s=raw.trim().replace(/^_/,"");
      if(!s){finish();return;}
      if(/^(?:u|undo)$/i.test(s)){
        d.mode=undefined;d.second=undefined;
        candidate=undefined;clearHover();ports.setSession?.(null);prompt(d);
        return;
      }
      if(dynamicRadius(s)){
        if(!pair&&d.fixedRadius){origin=at??cursor;base=d.options.first;}
        d.fixedRadius=false;
        if(at)hover(at);else void hoverHit(second);
        ports.report("info",d.mode!.prompt);
        return;
      }
      const bare=bareRadius(s);
      if(!bare&&!/^(?:radius|trim|join)\s*=/i.test(s)&&!/^(?:trim|join)$/i.test(s))return;
      const optText=/^(?:trim|join)$/i.test(s)?(s.toLowerCase()==="trim"?`Trim=${d.options.trim?"No":"Yes"}`:`Join=${d.options.join?"No":"Yes"}`):s;
      const next=updateExactCornerOptionsV2(d.name,d.options,optText,d.units);
      if(!next){ports.report("error",d.name+": enter a positive radius (or Radius/Trim/Join value).");return;}
      d.options=next;if(specifiesRadius(s))d.fixedRadius=true;
      Object.assign(d.mode!.options,optionValues());
      ports.report("info",d.name+": Radius="+length(d,d.options.first)+
        ", Trim="+(d.options.trim?"Yes":"No")+", Join="+(d.options.join?"Yes":"No")+".");
      void hoverHit(second);
    }
    function finish(){
      if(!usable())return;
      if(pair)void commitCorner(d,second);else point(cursor);
    }
    const mode:InteractiveSessionState={commandName:"Fillet",stepIndex:2,
      prompt:pair?"Fillet: drag mouse to adjust radius, click or press Enter to apply.":
        "Fillet: move away from the first pick to grow the radius. Click or press Enter to apply; U reselects the second curve.",
      options:optionValues(),
      centerArcPlane:plane,
      pickedPoints:[],selectedTargetIds:[first.pick.entityId,second.pick.entityId],
      pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
      exactDocumentCancel:()=>{if(draft===d&&d.mode===mode)cancel(false);},
      exactCurveConstruction:{point,hover,preview,text,finish,dragToPick:true,...(!pair?{hoverInvalid:()=>{if(usable())clearHover();}}:{})}};
    d.mode=mode;ports.setSession?.(mode);
    ports.report("info",mode.prompt);
    void hoverHit(second);
  }
  function start(name:string,raw:string,units:MeasurementUnit,chart:KernelDisplayPlacementV2){
    if(!isExactPickedCornerV2(name))return false;
    cancel(false);
    const input=raw.trim().replace(/^_/,"");
    const explicitDrag=name==="Fillet"&&dynamicRadius(input);
    const lease=ports.current(),options=updateExactCornerOptionsV2(name,defaults,explicitDrag?"":input,units);
    if(!lease){ports.report("error",name+": no active exact document.");return true;}
    if(!options){ports.report("error",name+": invalid radius, distances or Yes/No option.");return true;}
    draft={name,lease,units,chart,connector:ports.mintId(),options,explicitDrag,fixedRadius:name==="Fillet"&&specifiesRadius(input)};
    ports.setPicking?.(true);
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
    const undo=(d.name==="Fillet"||d.name==="Chamfer")&&d.first&&(!d.mode||d.explicitDrag)&&/^(?:u|undo)$/i.test(s);
    if(!drag&&!undo&&!/^(?:[+\-.\d]|(?:radius|distances|distancea|distanceb|trim|join)\b)/i.test(s))return false;
    if(d.committing){ports.report("info",d.name+": finishing the current corner.");return true;}
    if(d.mode?.exactCurveConstruction){d.mode.exactCurveConstruction.text(s);return true;}
    if(undo){d.first=undefined;candidate=undefined;clearHover();prompt(d);return true;}
    if(drag){d.explicitDrag=true;d.fixedRadius=false;prompt(d);return true;}
    const next=updateExactCornerOptionsV2(d.name,d.options,s,d.units);
    if(!next){ports.report("error",d.name+": enter a positive length (or two comma-separated distances), Trim=Yes/No, or Join=Yes/No.");return true;}
    d.options=next;
    if(d.name==="Fillet"&&specifiesRadius(s)){d.fixedRadius=true;d.explicitDrag=false;}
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
    const d=draft;if(d?.committing)return running;
    candidate=h;
    const resolution=d&&h&&live(d)?plan(d,h):undefined;
    if(!d||resolution?.kind!=="ready"){clearHover();return running;}
    return previewCommand(d,resolution.command);
  }
  function previewCommand(d:Draft,command:ExactCornerCommandV2){
    const key=JSON.stringify(command);
    if(latest?.key===key)return running;
    const previous=latest?.command.edits[0],edit=command.edits[0];
    latest?.frame?.retire();
    if(previous?.incoming!==edit.incoming||previous?.outgoing!==edit.outgoing)ports.paint(undefined);
    latest={draft:d,key,command};
    // At most one request in flight. A newer hover position/option replaces,
    // rather than queues behind, the previous pending candidate.
    if(!running){
      running=(async()=>{
        try{for(let item=latest;item;){
          const curves=await ports.peek(item.draft.lease,item.command).catch(()=>undefined);
          if(latest===item){
            if(live(item.draft)){
              const e=item.command.edits[0],sources=[e.incoming,e.outgoing];
              if(curves?.length){
                const trimSources=e.join?sources:sources.filter(id=>curves.some(c=>c.entityId===id));
                const ghost:CornerGhost={lease:item.draft.lease,bodies:[],curves,points:[],trimSources};
                item.frame=paintPreviewFrameV2(ports.paint,ghost);
              }else{
                ports.paint(undefined);
                if(item.draft.mode&&item.draft.fixedRadius&&e.operation==="fillet_2d_directed")
                  ports.report("info","Fillet: no native preview for Radius="+length(item.draft,e.radius)+". Adjust the radius or choose Drag.");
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
    d.committing=true;await previewCommand(d,cmd);
    const final=latest?.draft===d&&latest.key===JSON.stringify(cmd)?latest:undefined;
    if(final?.frame?.status==="unavailable"){
      final.frame.retire();
      final.frame=paintPreviewFrameV2(ports.paint,final.frame.ghost);
    }
    // Accept the actual final click/radius result after its viewport
    // opportunity. An offscreen result does not require another gesture.
    const frame=final?.frame;
    if(frame?.status==="pending")await frame.done;
    if(frame?.status==="retired"){if(draft===d)d.committing=false;return true;}
    if(!live(d)||!source(d,h)||!source(d,d.first!)){
      if(draft===d)cancel(false);
      return true;
    }
    try{
      const result=await ports.execute(d.lease,cmd);
      if(draft!==d)return true;
      if(result.kind==="published"){
        cancel(false);ports.report("result",d.name+(cmd.edits[0].connector_only?
          ": exact connector created. Original curves unchanged.":": exact corner created. Undo restores the original curves."));
      }else{
        d.committing=false;clearHover();
        ports.report("error",d.name+": "+(result.code??result.kind)+(result.message?": "+result.message:"")+". Exact corner was not confirmed.");
      }
    }catch{
      if(draft===d){d.committing=false;clearHover();ports.report("error",d.name+": could not verify the exact corner.");}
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
      if(d.explicitDrag&&plan(d,h)?.kind==="ready"){
        captureRadius(d,d.first,h);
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
