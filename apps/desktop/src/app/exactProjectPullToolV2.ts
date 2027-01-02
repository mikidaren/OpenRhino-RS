import {preparedProjectionBatchV2,type ExactProjectPullFeatureV2,type ProjectionVectorV2} from "../api/kernelProjectPullV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {M2ChartReaderV2,M2Command,M2PickMode,M2Tool,M2ToolPorts} from "./m2ToolPortsV2";
import type {EditHit} from "./orderedExactEditV2";
import type {CameraPreset,InteractiveSessionState} from "../types/blueprint";
import {createSplitResultPreviewV2} from "./splitResultPreviewV2";

type Name="Project"|"Pull";
type Face={body:string;face:string};
type Target={hit:EditHit;native:Face};
type Reservation={bodyId:string;objectIds:string[]};
type Draft={name:Name;lease:ExactAuthoringLeaseV2;authorized?:()=>boolean;creation?:ExactLayerCreationV2;
  chart:M2ChartReaderV2;targetPanes:Map<string,CameraPreset>;direction:ProjectionVectorV2|null;stage:"curves"|"faces";
  sources:Map<string,EditHit>;targets:Map<string,Target>;awaitFace:Map<string,EditHit>;reservations:Map<string,Reservation>;
  mode?:InteractiveSessionState;ticket:number;command?:M2Command;flight?:Promise<void>;committing?:boolean;error?:string};
export const isExactProjectPullV2=(name:string):name is Name=>name==="Project"||name==="Pull";
const directionInput=(raw:string):ProjectionVectorV2|null|undefined=>{
  const input=raw.trim().replace(/^_?direction\s*=\s*/i,"");
  if(/^_?cplane$/i.test(input))return null;
  const fields=input.split(",");
  if(fields.length!==3||fields.some(v=>!v.trim()))return;
  const [x,y,z]=fields.map(Number);
  if([x,y,z].every(Number.isFinite)&&(x!==0||y!==0||z!==0))return {x,y,z};
};
const faceKey=({body,face}:Face)=>JSON.stringify([body,face]);
const axis=(d:Draft)=>{
  if(d.direction)return d.direction;
  const panes=[...d.targetPanes.values()];
  const {x,y,z}=d.chart(panes[panes.length-1]).normal;return {x:-x,y:-y,z:-z};
};

const utf8=new TextEncoder();
function projectionFeatureWithinWireV2(intent:ExactProjectPullFeatureV2,layer:string,ids:string[],mint:()=>string){
  // The existing Rust preparer reads at most 4096 UTF-8 bytes of `feature`.
  const input={...intent,batch:{layer,objectIds:[] as string[]}};
  let bytes=utf8.encode(JSON.stringify(input)).length;
  for(let i=0;;i++){
    const id=ids[i]??mint(),next=utf8.encode(JSON.stringify(id)).length+(i?1:0);
    if(bytes+next>4096)break;
    if(i===ids.length)ids.push(id);
    input.batch.objectIds.push(id);bytes+=next;
  }
  return input;
}

export function createExactProjectPullToolV2(p:M2ToolPorts,read:()=>KernelReadProjectionV2|undefined,
    mintObject:()=>string=()=>crypto.randomUUID()):M2Tool{
  let d:Draft|undefined,queue=Promise.resolve();
  const preview=createSplitResultPreviewV2({observeFrame:true,peek:(lease,cmd)=>p.peek(lease,cmd),paint:p.paint});
  const live=(s:Draft)=>{
    const lease=p.current();return d===s&&lease?.documentId===s.lease.documentId&&lease.revision===s.lease.revision&&
      s.authorized?.()!==false&&s.creation?.current()!==false&&p.session()===s.mode;
  };
  const ready=(s:Draft)=>s.stage==="faces"&&s.sources.size>0&&s.targets.size>0&&!s.awaitFace.size;
  const textHelp="Direction: use CPlane or a world vector, e.g. 1,0,-2.";
  function stop(announce=false){
    const s=d;if(!s)return false;d=undefined;preview.clear();
    if(p.session()===s.mode)p.setSession(null);
    if(announce)p.report("info",s.name+": cancelled. No geometry changed.");
    return true;
  }
  function refreshMode(s:Draft){
    const count=s.sources.size,faces=s.targets.size,sourceStage=s.stage==="curves";
    const prompt=s.name+": "+(sourceStage?`select source curves (${count}); Enter to select targets.`:
      s.awaitFace.size?"pick the target face on each selected multi-face body.":
      faces?`${count} curve(s), ${faces} target face(s) — Enter to confirm or continue picking.`:"pick target face(s).");
    const current=()=>s.mode===mode&&live(s);
    const mode:InteractiveSessionState={commandName:s.name,stepIndex:count+faces,prompt,
      options:s.name==="Project"?{Direction:s.direction?Object.values(s.direction).join(","):"CPlane"}:{},pickedPoints:[],
      selectedTargetIds:[...s.sources.keys(),...s.awaitFace.keys(),...new Set([...s.targets.values()].map(x=>x.native.body))],
      canFinishWithEnter:sourceStage?count>0:ready(s),pickConstraint:{kind:"cplane"},
      exactTransformPostSelect:current,
      exactDocumentCancel:()=>{if(current())stop(true);},exactDocumentFinish:()=>{if(current())void finish();},
      exactDocumentText:raw=>{if(current()){if(raw.trim())text(raw);else void finish();}return true;}};
    s.mode=mode;p.setSession(mode);
  }
  function target(hit:EditHit):Target|undefined{
    if(hit.kind!=="body")return;
    let proven=hit.component?.kind==="face"?hit.component.id:hit.projectionFace;
    if(!proven){
      const ids=new Set(read()?.caches.find(row=>row.bodyId===hit.id)?.triangleFaceIds);
      if(ids.size===1)proven=ids.values().next().value;
    }
    if(proven)return {hit,native:{body:hit.id,face:proven}};
  }
  function select(s:Draft,hits:readonly EditHit[],mode:M2PickMode,recordTargetPane=true){
    for(const hit of hits){
      if(!hit.owns())continue;
      if(hit.kind==="curve"&&s.stage==="curves"){
        if(mode==="remove"||mode==="toggle"&&s.sources.has(hit.id))s.sources.delete(hit.id);
        else s.sources.set(hit.id,hit);
      }else if(hit.kind==="body"){
        const info=target(hit);
        if(info){
          const key=faceKey(info.native);
          if(mode==="remove"||mode==="toggle"&&s.targets.has(key)){
            s.targets.delete(key);s.targetPanes.delete(key);
          }else{
            s.targets.set(key,info);s.awaitFace.delete(hit.id);
            if(recordTargetPane&&hit.projectionPane){
              s.targetPanes.delete(key);s.targetPanes.set(key,hit.projectionPane);
            }
          }
        }else if(mode==="remove"||mode==="toggle"&&s.awaitFace.has(hit.id))s.awaitFace.delete(hit.id);
        else s.awaitFace.set(hit.id,hit);
      }
    }
    if(s.stage==="curves"&&s.sources.size&&(s.targets.size||s.awaitFace.size))s.stage="faces";
  }
  function refresh(s:Draft){
    refreshMode(s);const ticket=++s.ticket;
    s.command=undefined;s.error=undefined;preview.clear();
    if(!ready(s))return;
    const same=()=>live(s)&&s.ticket===ticket;
    const direction=axis(s),sources=[...s.sources.values()],targets=[...s.targets.values()];
    const layer=s.creation?.surfaceOutput;
    queue=queue.catch(()=>{}).then(async()=>{
      if(!same())return;
      if(!layer&&sources.length*targets.length>1){s.error="This document needs a native output layer for an atomic multi-curve projection.";return;}
      const commands:M2Command[]=[];
      for(const source of sources)for(const target of targets){
        if(!same()||!source.owns()||!target.hit.owns())return;
        const key=JSON.stringify([source.id,target.native.body,target.native.face]);
        let reservation=s.reservations.get(key);
        if(!reservation){
          const first=layer&&!s.reservations.size?layer.objectId:undefined;
          reservation={bodyId:p.mint(),objectIds:first?[first]:[]};
          s.reservations.set(key,reservation);
        }
        const intent:ExactProjectPullFeatureV2={bodyId:reservation.bodyId,profile:source.id,target:target.native,
          ...(s.name==="Project"?{type:"project_curve",direction}:{type:"pull_curve"})};
        const feature=layer?projectionFeatureWithinWireV2(intent,layer.layer,reservation.objectIds,mintObject):intent;
        const output=await p.prepareProjectPull?.(s.lease,feature);
        if(!same())return;
        if(output?.kind!=="prepared"){
          s.error="The native curve did not project to one of the chosen faces. Try another face or direction.";return;
        }
        commands.push(output.command);
      }
      if(!same())return;
      if(commands.length===1)s.command=commands[0];
      else if(layer){
        const objects=commands.flatMap(cmd=>preparedProjectionBatchV2(cmd)?.objects??[]);
        if(commands.every(cmd=>preparedProjectionBatchV2(cmd)?.layer===layer.layer)&&objects.length)
          s.command={type:"document_edit",edit:{kind:"create_on_layer_batch",edit:{layer:layer.layer,objects}}};
      }
      if(s.command){preview.show(s.lease,s.command,["curve"],same);await preview.settled();}
    });
    s.flight=queue;
  }
  async function finish(){
    const s=d;if(!s)return false;
    if(!live(s)){stop();return true;}
    if(s.committing)return true;
    if(s.stage==="curves"&&s.sources.size){s.stage="faces";refresh(s);return true;}
    if(!ready(s)){p.report("info",s.mode!.prompt);return true;}
    s.committing=true;
    await s.flight?.catch(()=>{});
    if(!live(s)){if(d===s)stop();return true;}
    const cmd=s.command;
    if(cmd){preview.confirm(s.lease,cmd,["curve"],()=>live(s));await preview.settled();}
    const frame=preview.frame();
    if(frame?.status==="pending")await frame.done;
    if(!live(s)){if(d===s)stop();return true;}
    if(!cmd||!frame||frame.status==="retired"){
      s.committing=false;p.report("info",s.name+": "+(s.error??"No native curve preview is available."));return true;
    }
    const result=await p.execute(s.lease,cmd).catch(()=>({kind:"rejected",message:undefined}));
    if(d===s)stop();
    if(result.kind==="published"||result.kind==="committed")p.report("result",s.name+": created native curves.");
    else p.report("info",s.name+": "+(result.message??"The native projection was not published."));
    return true;
  }
  function text(raw:string){
    const s=d;if(!s||s.committing||!live(s))return false;
    if(s.name!=="Project")return false;
    const next=directionInput(raw);
    if(next===undefined){p.report("info",textHelp);return true;}
    s.direction=next;refresh(s);return true;
  }
  return {start(name,raw,_units,chart,authorized,creation,readChart){
    if(!isExactProjectPullV2(name)||!p.prepareProjectPull)return false;
    const lease=p.current();if(!lease)return false;
    stop();const direction=raw.trim()&&name==="Project"?directionInput(raw):null;
    if(direction===undefined){p.report("info",textHelp);return true;}
    d={name,lease,authorized,creation,chart:readChart??(()=>chart),direction:direction??null,stage:"curves",ticket:0,targetPanes:new Map(),
      sources:new Map(),targets:new Map(),awaitFace:new Map(),reservations:new Map()};
    select(d,[...p.selected(),...(p.selectedComponents?.()??[])],"add",false);
    if(d.sources.size)d.stage="faces";
    refresh(d);return true;
  },active:()=>!!d,managesSelection:()=>true,
  pick(hit){return pick([hit],"add");},pickGroup:pick,finish,text,cancel:stop};
  function pick(hits:readonly EditHit[],mode:M2PickMode){
    const s=d;if(!s||s.committing||!live(s))return false;
    select(s,hits,mode);refresh(s);return true;
  }
}
