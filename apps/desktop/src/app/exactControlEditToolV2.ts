import type {InteractiveSessionState} from "../types/blueprint";
import type {MeasurementUnit} from "../core/measurement";
import {exactLineCoordinateV2} from "./exactLineV2";
import type {KernelDisplayPlacementV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactControlGripPortV2} from "../viewport/exactControlGripsV2";
import type {ExactPointPickV2} from "../viewport/exactPointResidentsV2";
import type {NativeControlLatticeV2} from "./kernelControlLatticeV2";
import type {NativeControlEditCommandV2,NativeControlActionV2,NativeControlTargetV2,NativeControlEditV2} from "./controlEditCommandV2";
import {exactSubGripFrameV2} from "./exactSubGripFrameV2";
import type {M2Ghost,M2SetPtPeekV2,M2SetPtPreviewV2} from "./m2ToolPortsV2";
import {paintPreviewFrameV2,type PreviewFrameV2} from "./splitResultPreviewV2";
import {applySetPtOptionTextV2,setPtOptionPillsV2,sharedSetPtMemoryV2,type SetPtOptionsV2} from "./exactSetPtToolV2";

const names=new Set(["PointsOn","PointsOff","EditPtOn","InsertControlPoint","RemoveControlPoint","CageEdit"]);
export const isExactControlCommandV2=(name:string)=>names.has(name);
type Target=NativeControlTargetV2;
type Vec=readonly [number,number,number];
type PoleSetPtCommand={type:"curve_edit";edits:{operation:"set_curve_control_coordinates";curve:string;
  indices:number[];axes:[boolean,boolean,boolean];world_point:{x:number;y:number;z:number};frame?:KernelDisplayPlacementV2}[]};
type TopologyTransform={kind:"move";world_displacement:ReturnType<typeof xyz>}|
  {kind:"rotate_angle";world_pivot:ReturnType<typeof xyz>;world_axis:ReturnType<typeof xyz>;radians:number}|
  {kind:"scale";world_pivot:ReturnType<typeof xyz>;factors:ReturnType<typeof xyz>};
type VertexTarget={kind:"vertex";body:string;vertex:string};
type TopologyCommand={type:"transform_subobjects";targets:VertexTarget[];transform:TopologyTransform};
type Command=NativeControlEditCommandV2|PoleSetPtCommand|TopologyCommand;
type ReadWholePoints=(view:KernelReadProjectionV2)=>readonly ExactPointPickV2[];
const noWholePoints:ReadWholePoints=()=>[];
const isSetPt=(cmd:Command)=>cmd.type==="curve_edit"||cmd.type==="control_edit"&&cmd.edits.every(e=>e.action.operation==="set_coordinates");
type Grip=ExactControlGripPortV2["grips"][number];
type Row=NativeControlLatticeV2;
type Mode="pole"|"edit"|"insert"|"remove"|"cage";
type Ports={
  view():KernelReadProjectionV2|undefined;
  targets():readonly Target[];
  read(view:KernelReadProjectionV2,ids:readonly string[],signal:AbortSignal):Promise<readonly Row[]>;
  peek(view:KernelReadProjectionV2,command:Command):Promise<M2Ghost|undefined>;
  peekSetPt?:M2SetPtPeekV2;
  execute(view:KernelReadProjectionV2,command:Command):Promise<{kind:string;code?:string;message?:string}>;
  paint(ghost:(M2Ghost&PreviewFrameV2)|undefined):void;
  changed():void;
  session?():InteractiveSessionState|null;setSession?(s:InteractiveSessionState|null):void;
  report(level:"info"|"error"|"result",message:string):void;
};
type Entry={grip:Grip;row?:Row;index:number;vertex?:VertexTarget};
type Cage={min:Vec;max:Vec;counts:[number,number,number]};
const xyz=(v:Vec)=>({x:v[0],y:v[1],z:v[2]});
const plus=(a:Vec,b:Vec):Vec=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const minus=(a:Vec,b:Vec):Vec=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const zero:Vec=[0,0,0];
const world:KernelDisplayPlacementV2={origin:xyz(zero),x_axis:xyz([1,0,0]),y_axis:xyz([0,1,0]),normal:xyz([0,0,1])};
const target=(r:Row):Target=>({entity:r.entityId,...(r.faceId?{face:r.faceId}:{})});
const key=(r:Row,index:number)=>JSON.stringify([r.entityId,r.faceId??null,index]);
const signature=(targets:readonly Target[])=>JSON.stringify(targets.map(t=>[t.entity,t.face??null]).sort());
const canonical=(p:Row["controls"][number])=>Math.min(p.index,...(p.aliases??[]))===p.index;
function controlEntries(rows:readonly Row[],mode:Mode):Entry[]{
  return rows.flatMap(row=>{
    const byIndex=new Map<number,string>();
    for(const p of row.controls){const k=key(row,Math.min(p.index,...(p.aliases??[])));byIndex.set(p.index,k);}
    return row.controls.filter(canonical).map(p=>{
      const links:string[]=[];
      const add=(i:number)=>{const k=byIndex.get(i);if(k&&k!==key(row,p.index)&&!links.includes(k))links.push(k);};
      if(mode!=="edit"){
        if(row.kind==="curve"){if(p.uIndex+1<row.dimensions[0])add(p.index+1);}
        else {const nv=row.dimensions[1];if(p.uIndex+1<row.dimensions[0])add(p.index+nv);
          if((p.vIndex??0)+1<nv)add(p.index+1);}
      }
      return {row,index:p.index,grip:{key:key(row,p.index),entityId:row.entityId,
        kind:mode==="edit"?"edit":"pole",position:mode==="edit"?p.greville.position:p.position,links}};
    });
  });
}
/** Solid points are durable native topology, not display mesh vertices or an invented NURBS net. */
function topologyEntries(view:KernelReadProjectionV2,targets:readonly Target[],rows:readonly Row[]):Entry[]{
  return view.caches.flatMap(cache=>{
    if(cache.bodyClass==="subd"||!targets.some(t=>t.entity===cache.bodyId&&!t.face)||rows.some(r=>r.entityId===cache.bodyId))return [];
    return (cache.topologyVertices??[]).flatMap((v,index)=>{
      const frame=exactSubGripFrameV2(cache,{documentId:view.documentId,revision:view.revision,bodyId:cache.bodyId,kind:"vertex",id:v.id});
      if(!frame||!frame.center.every(Number.isFinite))return [];
      return [{index,vertex:{kind:"vertex",body:cache.bodyId,vertex:v.id},grip:{key:JSON.stringify([cache.bodyId,"vertex",v.id]),entityId:cache.bodyId,kind:"pole",position:frame.center}} as Entry];
    });
  });
}
function makeCage(rows:readonly Row[],counts:[number,number,number]):Cage|undefined {
  const pos=rows.flatMap(r=>r.controls.map(p=>p.position));if(!pos.length)return;
  const min=[0,1,2].map(i=>Math.min(...pos.map(p=>p[i]))) as [number,number,number];
  const max=[0,1,2].map(i=>Math.max(...pos.map(p=>p[i]))) as [number,number,number];
  const padding=Math.max(1e-5,Math.hypot(...minus(max,min))*.005);
  for(let i=0;i<3;i++)if(max[i]-min[i]<padding){min[i]-=padding;max[i]+=padding;}
  return {min,max,counts};
}
function cageEntries(rows:readonly Row[],cage:Cage):Entry[]{
  const [nx,ny,nz]=cage.counts,out:Entry[]=[];
  for(let z=0;z<nz;z++)for(let y=0;y<ny;y++)for(let x=0;x<nx;x++){
    const i=x+nx*(y+ny*z),links:string[]=[];
    if(x+1<nx)links.push("cage:"+(i+1));if(y+1<ny)links.push("cage:"+(i+nx));if(z+1<nz)links.push("cage:"+(i+nx*ny));
    const p=[x/(nx-1),y/(ny-1),z/(nz-1)].map((t,d)=>cage.min[d]+t*(cage.max[d]-cage.min[d])) as [number,number,number];
    out.push({row:rows[0],index:i,grip:{key:"cage:"+i,entityId:rows[0].entityId,kind:"cage",position:p,links}});
  }return out;
}
const option=(raw:string,name:string)=>new RegExp("(?:^|\\s)_?"+name+"\\s*=\\s*([^\\s]+)","i").exec(raw)?.[1];
const directionOption=(raw:string)=>option(raw,"Direction")?.toLowerCase()==="v"||/^_?V$/i.test(raw.trim())?"v":option(raw,"Direction")?.toLowerCase()==="u"||/^_?U$/i.test(raw.trim())?"u":undefined;
export function createExactControlEditToolV2(p:Ports,memory=sharedSetPtMemoryV2){
  let mode:Mode|undefined,units:MeasurementUnit="m",view:KernelReadProjectionV2|undefined,selectionKey="",rows:readonly Row[]=[],entries:Entry[]=[];
  let selected=new Set<string>(),direction:"u"|"v"="u",counts:[number,number,number]=[2,2,2],cage:Cage|undefined;
  let abort:AbortController|undefined,serial=0,netEpoch=0,writing=false,ready=false,initialArgs="";
  let flight:Promise<void>|undefined,pending:{command:Command;version:number}|undefined;
  let painted:{command:Command;frame:NonNullable<ReturnType<typeof paintPreviewFrameV2>>}|undefined;
  let setPtRead:AbortController|undefined,setPtReceipt:{command:Command;result:M2SetPtPreviewV2}|undefined;
  const sameCommand=(a:Command,b:Command)=>a===b||JSON.stringify(a)===JSON.stringify(b);
  let staged:Command|undefined,transform:"move"|"rotate"|"scale"|undefined,axis:Vec=[0,0,1];
  let setPt:(SetPtOptionsV2&{wholePoints:readonly ExactPointPickV2[];hover?:Vec})|undefined,readChart=()=>world;
  let readWholePoints:ReadWholePoints=noWholePoints,readRotationAxis=()=>axis;
  let resume:{view:KernelReadProjectionV2;signature:string;keys:Set<string>}|undefined;
  let seed:Set<string>|undefined,session:InteractiveSessionState|undefined;
  let parameterValue=.5,indexValue=0,angleValue=0,scaleValue=1;
  let insertHover:Vec|undefined,insertPoint:Vec|undefined,numericInsert=false;
  function closeSession(){if(session&&p.session?.()===session)p.setSession?.(null);session=undefined;}
  function showOptions(){
    if(!p.setSession||!p.session)return;
    if(!mode||!(mode==="insert"||mode==="remove"||mode==="cage"||selected.size)){closeSession();return;}
    if(p.session()&&p.session()!==session)return;
    if(setPt){
      const draft=setPt,live=()=>p.session?.()===next&&setPt===draft;
      const next:InteractiveSessionState={commandName:"SetPt",prompt:"SetPt: pick a target or press Enter to accept the preview.",
        options:setPtOptionPillsV2(draft),pickedPoints:[],selectedTargetIds:p.targets().map(t=>t.entity),
        stepIndex:0,pickConstraint:{kind:"cplane"},canFinishWithEnter:!!staged,
        exactDocumentCancel(){if(live()){setPt=undefined;clearGhost();showOptions();}},
        exactDocumentFinish(){if(live())finish();},
        exactDocumentText(raw){if(!live())return false;if(raw.trim())text(raw);else finish();return true;},
        exactCurveConstruction:{
          point(point){if(live()&&!writing){draft.target=xyz(point);draft.hover=undefined;showSetPt();finish();}},
          hover(point){
            if(!live()||writing||draft.target||(draft.hover&&draft.hover.every((v,i)=>v===point[i])))return;
            draft.hover=point;previewSetPt();
          },
          hoverInvalid(){if(live()&&!writing&&draft.hover){draft.hover=undefined;previewSetPt();}},
          text(raw){if(live()){if(raw.trim())text(raw);else finish();}},preview:()=>null,finish(){if(live())finish();},
        }};
      session=next;p.setSession(next);return;
    }
    const row=mode==="insert"?insertRow():undefined;
    if(row){
      const live=()=>p.session?.()===next&&current()&&!writing;
      const next:InteractiveSessionState={commandName:"InsertControlPoint",
        prompt:"Pick a new control point or use Parameter for knot-only refinement; Enter applies the preview.",
        options:{...(row.kind==="surface"?{Direction:direction.toUpperCase()}:{}),Parameter:String(parameterValue)},
        pickedPoints:[],selectedTargetIds:[row.entityId],stepIndex:0,pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
        exactDocumentCancel(){if(p.session?.()===next)cancel(false);},
        exactDocumentFinish(){if(live())finish();},
        exactDocumentText(raw){if(!live())return false;if(raw.trim())text(raw);else finish();return true;},
        exactCurveConstruction:{
          hover(point){if(live()&&!insertPoint&&!numericInsert&&!insertHover?.every((v,i)=>v===point[i])){
            insertHover=point;previewInsert(row,point);
          }},
          hoverInvalid(){if(live()&&!insertPoint&&!numericInsert&&insertHover){insertHover=undefined;clearGhost();}},
          point(point){if(live())lockInsertPoint(row,point);},
          text(raw){if(live()){if(raw.trim())text(raw);else finish();}},
          preview:()=>null,finish(){if(live())finish();},
        }};
      session=next;p.setSession(next);return;
    }
    const name=mode==="insert"?"InsertControlPoint":mode==="remove"?"RemoveControlPoint":mode==="cage"?"CageEdit":mode==="edit"?"EditPtOn":"PointsOn";
    const options:Record<string,string>=mode==="insert"?{Direction:direction.toUpperCase(),Parameter:String(parameterValue)}:
      mode==="remove"?{Direction:direction.toUpperCase(),Index:String(indexValue)}:
      mode==="cage"?{UCount:String(counts[0]),VCount:String(counts[1]),WCount:String(counts[2])}:{};
    if(selected.size&&mode!=="insert"&&mode!=="remove"){
      Object.assign(options,{Move:"Choose",Rotate:String(angleValue),Scale:String(scaleValue)});
      if(mode==="pole"&&poleGroups())options.SetPt="Choose";
      if(transform==="rotate")options.Angle=String(angleValue);if(transform==="scale")options.Factor=String(scaleValue);
    }
    const next:InteractiveSessionState={commandName:name,prompt:mode==="insert"?"Select the curve or surface to insert into.":!entries.length?"Select native geometry":mode==="remove"?"Select a point or set an option; Enter applies the preview.":"Drag selected control points or set a transform.",
      options:{...options,__selecting:"Yes"},pickedPoints:[],selectedTargetIds:p.targets().map(t=>t.entity),stepIndex:0,pickConstraint:{kind:"cplane"},
      canFinishWithEnter:!!staged,exactTransformPostSelect:()=>p.session?.()===next,
      exactDocumentCancel:()=>{if(p.session?.()===next)cancel(false);},
      exactDocumentFinish:()=>{if(p.session?.()===next&&staged)finish();},
      exactDocumentText(raw){if(p.session?.()!==next)return false;if(!raw.trim()){if(staged)finish();return true;}if(!text(raw))p.report("info","Choose a control-point option or press Esc to leave control editing.");return true;}};
    session=next;p.setSession(next);
  }
  const active=()=>!!mode;
  const current=()=>{
    if(!mode||!view||view!==p.view()||selectionKey!==signature(p.targets()))return false;
    if(!setPt)return true;
    const actual=readWholePoints(view);
    return actual.length===setPt.wholePoints.length&&setPt.wholePoints.every(point=>actual.includes(point));
  };
  function paint(command:Command,ghost:M2Ghost|undefined){
    painted?.frame.retire();
    const frame=paintPreviewFrameV2(p.paint,ghost);
    painted=frame?{command,frame}:undefined;
    return frame;
  }
  const clearGhost=()=>{
    serial++;pending=undefined;staged=undefined;setPtRead?.abort();setPtReceipt=undefined;
    painted?.frame.retire();painted=undefined;p.paint(undefined);
  };
  function cancel(announce=true){
    if(!mode)return false;
    abort?.abort();abort=undefined;resume=undefined;seed=undefined;netEpoch++;transform=undefined;setPt=undefined;mode=undefined;ready=false;rows=[];entries=[];selected.clear();clearGhost();closeSession();p.changed();
    insertHover=insertPoint=undefined;numericInsert=false;
    if(announce)p.report("info","Control points hidden.");return true;
  }
  function refresh(){
    if(!mode)return;
    if(writing){if(!current())painted?.frame.retire();return;}
    const next=p.view(),targets=p.targets(),sig=signature(targets);
    if(resume&&next!==resume.view){cancel(false);return;}
    if(resume&&sig!==resume.signature){if(targets.length)cancel(false);return;}
    if(next===view&&sig===selectionKey&&(ready||abort))return;
    if(view&&next!==view){cancel(false);return;}
    abort?.abort();netEpoch++;view=next;selectionKey=sig;ready=false;rows=[];entries=[];selected.clear();
    insertHover=insertPoint=undefined;numericInsert=false;clearGhost();p.changed();showOptions();
    if(!next||!targets.length)return;
    const controller=new AbortController();abort=controller;
    void p.read(next,[...new Set(targets.map(t=>t.entity))],controller.signal).then(result=>{
      if(controller.signal.aborted||abort!==controller||!current())return;
      abort=undefined;ready=true;
      rows=result.filter(r=>r.editable&&targets.some(t=>t.entity===r.entityId&&(!t.face||t.face===r.faceId)));
      cage=mode==="cage"?makeCage(rows,counts):undefined;
      entries=cage?cageEntries(rows,cage):controlEntries(rows,mode!);
      if(mode==="pole")entries.push(...topologyEntries(next,targets,rows));
      const desired=resume?.keys??seed;
      if(desired){selected=new Set(entries.filter(e=>desired.has(e.grip.key)).map(e=>e.grip.key));resume=undefined;seed=undefined;}
      if(selected.size&&mode==="remove"&&!initialArgs)topology(entries.find(e=>selected.has(e.grip.key)));
      if(!entries.length)p.report("info","Select native curves, surfaces or B-Reps.");
      else p.report("info",entries.some(e=>e.vertex)?"B-Rep topology vertices: select or drag; native geometry must remain valid.":mode==="insert"?"Pick the new control point; Parameter refines knots without changing shape.":mode==="remove"?"Select the pole or U/V row to remove.":mode==="cage"?"Drag cage points; select several with Shift.":"Drag native points or select and enter world coordinates.");
      p.changed();
      const raw=initialArgs;initialArgs="";if(raw)text(raw);showOptions();
    }).catch(e=>{if(!controller.signal.aborted&&abort===controller){abort=undefined;p.report("error",String(e));}});
  }
  async function peek(lease:KernelReadProjectionV2,command:Command,token:number):Promise<M2Ghost|undefined>{
    if(!isSetPt(command))return p.peek(lease,command);
    const read=setPtRead=new AbortController();
    setPtReceipt=undefined;
    try{
      let result:M2SetPtPreviewV2;
      if(p.peekSetPt)result=await p.peekSetPt(lease,command,read.signal);
      else{
        const ghost=await p.peek(lease,command);
        result=ghost?{kind:"projection",ghost}:{kind:"rejected"};
      }
      if(read.signal.aborted||token!==serial||!current())return;
      if(result.kind==="projection"&&(result.ghost.lease.documentId!==lease.documentId||result.ghost.lease.revision!==lease.revision))
        result={kind:"rejected"};
      setPtReceipt={command,result};
      return result.kind==="projection"?result.ghost:undefined;
    }finally{if(setPtRead===read)setPtRead=undefined;}
  }
  function pump(){
    if(flight)return;
    flight=(async()=>{while(pending){
      const work=pending;pending=undefined;
      const lease=view;if(!lease||!current())continue;
      let result:M2Ghost|undefined;
      try{result=await peek(lease,work.command,work.version);}catch{}
      if(work.version!==serial||!current())continue;
      paint(work.command,result);
    }})().finally(()=>{flight=undefined;if(pending)pump();});
  }
  function preview(command:Command){
    if(!current()||writing)return;
    setPtRead?.abort();staged=command;pending={command,version:++serial};pump();
  }
  async function commit(command:Command){
    if(!current()||writing)return;
    writing=true;const lease=view!,token=serial,accepted=isSetPt(command)?setPt:undefined;
    let retrySetPt=false;
    try{
      // Coalesced preview must finish for the exact pointer-up command.
      while(flight)await flight;
      if(!current()||token!==serial)return;
      const review=()=>setPtReceipt&&sameCommand(setPtReceipt.command,command)?setPtReceipt.result:undefined;
      let frame=painted&&sameCommand(painted.command,command)?painted.frame:undefined;
      if(!frame&&(!accepted||!review())){
        const ghost=await peek(lease,command,token);
        if(!current()||token!==serial)return;
        frame=paint(command,ghost);
      }else if(frame?.status==="unavailable")frame=paint(command,frame.ghost);
      if(accepted){
        const result=review();
        if(result?.kind==="unchanged"){
          memory.accept(accepted);setPt=undefined;showOptions();p.report("info","SetPt: unchanged.");return;
        }
        if(result?.kind!=="projection"){
          retrySetPt=true;p.report("info",result?.message??"SetPt: no native preview. Geometry remains unchanged.");return;
        }
      }else if(!frame){
        p.report("info",command.type==="transform_subobjects"?"The native B-Rep vertex edit cannot be validated. Geometry remains unchanged; try a valid planar deformation.":"The control edit cannot be previewed. Adjust the point and retry.");return;
      }
      // Keep a certified native preview and let the real viewport take its
      // first draw opportunity. A result outside the view does not need a pan.
      if(frame?.status==="pending")await frame.done;
      if(frame?.status==="retired"||!current()||token!==serial)return;
      const oldKeys=new Set(selected),oldSignature=selectionKey;
      const result=await p.execute(lease,command);
      if(accepted&&(result.kind==="published"||result.kind==="committed"||result.kind==="unchanged"))memory.accept(accepted);
      if(isSetPt(command)&&result.kind==="unchanged"){
        setPt=undefined;showOptions();p.report("info","SetPt: unchanged.");return;
      }
      if(result.kind!=="published"&&result.kind!=="committed"){p.report("info",result.message??result.code??"Control edit failed.");return;}
      if(isSetPt(command))setPt=undefined;
      p.report("result","Native control edit committed.");
      // Only our own confirmed next revision may continue a native grip session.
      const next=p.view();
      if(mode&&next&&next.documentId===lease.documentId&&next.revision===lease.revision+1){
        resume={view:next,signature:oldSignature,keys:mode==="insert"||mode==="remove"?new Set():oldKeys};
        if(mode==="insert"||mode==="remove")mode="pole";
        view=next;selectionKey="";ready=false;entries=[];rows=[];selected.clear();p.changed();
      }else cancel(false);
    }catch(e){p.report("error",String(e));}finally{
      writing=false;
      if(mode){
        clearGhost();
        if(retrySetPt&&setPt===accepted&&current())staged=command;
        refresh();
      }
    }
  }
  function poleGroups(){
    if(mode!=="pole"||!selected.size)return;
    const groups=new Map<Row,number[]>();
    for(const e of entries){
      if(!selected.has(e.grip.key))continue;
      if(!e.row||e.row.source!=="stored_nurbs"||(e.row.kind==="surface"&&!e.row.faceId))return;
      const indices=groups.get(e.row)??[];indices.push(e.index);groups.set(e.row,indices);
    }
    return groups.size?groups:undefined;
  }
  function showSetPt(){previewSetPt();showOptions();}
  function previewSetPt(){
    const draft=setPt,groups=poleGroups();
    if(draft&&groups&&draft.axes.some(Boolean)){
      const frame=draft.alignTo==="cplane"?draft.chart:undefined;
      const coordinates={axes:[...draft.axes] as [boolean,boolean,boolean],world_point:draft.target??(draft.hover?xyz(draft.hover):frame?.origin??xyz(zero)),
        ...(frame?{frame}:{})};
      if(draft.wholePoints.length||[...groups.keys()].some(row=>row.kind==="surface")){
        const edits:NativeControlEditV2[]=[...groups].map(([row,indices])=>({
          target:target(row),action:{operation:"set_coordinates",indices,...coordinates},
        }));
        // Keep selected whole points in the edit; the native receipt omits stationary ones.
        for(const p of draft.wholePoints)edits.push({
          target:{entity:p.entityId},action:{operation:"set_coordinates",indices:[],...coordinates},
        });
        preview({type:"control_edit",edits});
      }else{
        preview({type:"curve_edit",edits:[...groups].map(([row,indices])=>({operation:"set_curve_control_coordinates",
          curve:row.entityId,indices,...coordinates}))});
      }
    }else clearGhost();
  }
  function selectedVertices(keys:ReadonlySet<string>){return entries.filter(e=>keys.has(e.grip.key)&&e.vertex).map(e=>e.vertex!);}
  function topologyCommand(keys:ReadonlySet<string>,transform:TopologyTransform):TopologyCommand|undefined {
    const vertices=selectedVertices(keys);
    if(vertices.length!==keys.size){p.report("info","Edit B-Rep vertices and curve/surface control points separately.");return;}
    if(vertices.length>256){p.report("info","Select up to 256 native B-Rep vertices per edit.");return;}
    return vertices.length?{type:"transform_subobjects",targets:vertices,transform}:undefined;
  }
  function commandForMove(keys:ReadonlySet<string>,delta:Vec):Command|undefined {
    if(!delta.every(Number.isFinite))return;
    if(selectedVertices(keys).length)return topologyCommand(keys,{kind:"move",world_displacement:xyz(delta)});
    return commandForTransform(keys,point=>plus(point,delta));
  }
  function commandForTransform(keys:ReadonlySet<string>,map:(point:Vec)=>Vec):NativeControlEditCommandV2|undefined {
    if(cage){
      const move=new Set(entries.filter(e=>keys.has(e.grip.key)).map(e=>e.index));
      if(!move.size)return;
      const offsets=entries.map(e=>xyz(move.has(e.index)?minus(map(e.grip.position),e.grip.position):zero));
      const seen=new Set<string>();
      const edits:NativeControlEditV2[]=rows.filter(r=>{const id=JSON.stringify(target(r));if(seen.has(id))return false;seen.add(id);return true;})
        .map(r=>({target:target(r),action:{operation:"cage",bounds_min:xyz(cage!.min),bounds_max:xyz(cage!.max),counts:cage!.counts,offsets}}));
      return {type:"control_edit",edits};
    }
    const edits:NativeControlEditV2[]=rows.flatMap(row=>{
      const points=entries.filter(e=>e.row===row&&keys.has(e.grip.key)).map(e=>({index:e.index,point:xyz(map(e.grip.position))}));
      return points.length?[{target:target(row),action:{operation:"move",points,edit_points:mode==="edit"}}]:[];
    });
    if(edits.length)return {type:"control_edit",edits};
  }
  function insertRow(){
    if(rows.length===1)return rows[0];
    const chosen=new Set(entries.filter(e=>selected.has(e.grip.key)).map(e=>e.row));
    if(chosen.size===1)return chosen.values().next().value;
  }
  function previewInsert(row:Row,point:Vec){
    const dir=row.kind==="curve"?"u":direction;
    preview({type:"control_edit",edits:[{target:target(row),action:{operation:"insert_picked",direction:dir,point:xyz(point)}}]});
  }
  function lockInsertPoint(row:Row,point:Vec){
    const same=!numericInsert&&(insertPoint??insertHover)?.every((v,i)=>v===point[i]);
    insertPoint=point;insertHover=undefined;numericInsert=false;
    if(!same)previewInsert(row,point);
  }
  function topology(e:Entry|undefined,rawParameter?:number,rawIndex?:number){
    const row=mode==="insert"?insertRow():e?.row??(rows.length===1?rows[0]:undefined);if(!row)return;
    const d=row.kind==="curve"?0:direction==="v"?1:0,dir=d===1?"v":"u";
    const count=row.dimensions[d];
    if(!count)return;
    let action:NativeControlActionV2;
    if(mode==="insert"){
      if(rawParameter===undefined)return;
      parameterValue=rawParameter;numericInsert=true;insertHover=insertPoint=undefined;
      action={operation:"insert",direction:dir,parameter:rawParameter};
    }else{
      const index=rawIndex??(e?(d===0?Math.floor(e.index/(row.dimensions[1]??1)):e.index%(row.dimensions[1]??1)):NaN);
      if(!Number.isInteger(index)||index<0||index>=count){p.report("info","Select a control point or enter its index.");return;}
      indexValue=index;action={operation:"remove",direction:dir,index};
    }
    preview({type:"control_edit",edits:[{target:target(row),action}]});
    p.report("info","Review the native geometry preview; press Enter to apply.");showOptions();
  }
  function select(keys:readonly string[],how:"replace"|"add"|"remove"){
    if(!current()||writing)return;
    if(mode==="pole"&&entries.some(e=>e.vertex))clearGhost();
    if(how==="replace")selected.clear();
    for(const k of keys)if(entries.some(e=>e.grip.key===k)){if(how==="remove")selected.delete(k);else selected.add(k);}
    p.changed();
    if(setPt){if(!selected.size)setPt=undefined;showSetPt();return;}
    if(mode==="remove"){const first=entries.find(e=>selected.has(e.grip.key));if(first)topology(first);else clearGhost();}
    if(mode==="insert"){insertHover=insertPoint=undefined;numericInsert=false;clearGhost();}
    showOptions();
  }
  function binding():ExactControlGripPortV2|undefined{
    if(!view||!current()||!entries.length)return;
    const captured=view,epoch=netEpoch;
    return {view:captured,grips:entries.map(e=>e.grip),selected:[...selected],current:()=>captured===view&&epoch===netEpoch&&current(),pickingTarget:()=>!!setPt||mode==="insert"&&!!insertRow(),select,
      begin(k){
        if(!current()||epoch!==netEpoch||writing||setPt||mode==="insert"||mode==="remove")return;
        if(!selected.has(k))select([k],"replace");
        const chosen=new Set(selected),snapshot=view;
        let live=true;
        return {current:()=>live&&snapshot===view&&epoch===netEpoch&&current(),hover(delta){if(!live||snapshot!==view||epoch!==netEpoch)return;const cmd=commandForMove(chosen,delta);if(cmd)preview(cmd);},
          finish(delta){if(!live||snapshot!==view||epoch!==netEpoch)return;live=false;const cmd=commandForMove(chosen,delta);if(cmd&&delta.some(v=>v!==0))void commit(cmd);else clearGhost();},
          cancel(){if(live){live=false;if(epoch===netEpoch)clearGhost();}}};
      }};
  }
  function text(raw:string):boolean {
    if(!mode)return false;
    const control=/^_?(PointsOn|PointsOff|EditPtOn|InsertControlPoint|RemoveControlPoint|CageEdit)(?:\s+|$)(.*)$/i.exec(raw.trim());
    if(control){const name=[...names].find(n=>n.toLowerCase()===control[1].toLowerCase())!;return start(name,control[2],units,xyz(axis),readChart,readWholePoints);}
    if(!current())return false;
    if(writing&&setPt){p.report("info","SetPt: confirming the current preview. Target and axes are frozen.");return true;}
    const set=/^_?(?:SetPt|xyz)(?:\s*=\s*|\s+|$)(.*)$/i.exec(raw.trim());
    if(set&&selected.size){
      if(!poleGroups()){p.report("info","SetPt: select authored NURBS curve or surface poles.");return true;}
      setPt??={units,chart:readChart(),...memory.read(),wholePoints:[...readWholePoints(view!)]};
      if(set[1]&&set[1]!=="Choose")applySetPtOptionTextV2(setPt,set[1]);
      showSetPt();return true;
    }
    if(setPt){
      if(applySetPtOptionTextV2(setPt,raw))showSetPt();
      else p.report("info","SetPt: choose axes and enter target coordinates.");
      return true;
    }
    const dir=/^Direction$/i.test(raw.trim())?(direction==="u"?"v":"u"):directionOption(raw);
    if(dir){
      direction=dir;p.report("info","Direction="+dir.toUpperCase());
      if(!/Parameter|Index/i.test(raw)&&!(mode==="insert"&&raw.includes(","))){
        const e=entries.find(e=>selected.has(e.grip.key));
        if(mode==="insert"){
          const row=insertRow(),point=insertPoint??insertHover;
          if(numericInsert)topology(e,parameterValue);else if(row&&point)previewInsert(row,point);
        }else if(mode==="remove"&&(e||staged)){topology(e,undefined,e?undefined:indexValue);}
        showOptions();return true;
      }
    }
    if(mode==="insert"||mode==="remove"){
      const val=option(raw,mode==="insert"?"Parameter":"Index")??(/^[-+]?\d+(?:\.\d+)?$/.test(raw.trim())?raw.trim():undefined);
      if(val!==undefined){const n=Number(val);if(mode==="insert"?!(n>0&&n<1):!(Number.isInteger(n)&&n>=0)){p.report("info","Enter an interior parameter or non-negative pole index.");return true;}
        if(mode==="insert")parameterValue=n;else indexValue=n;
        if(!rows.length){initialArgs=(mode==="insert"?"Parameter=":"Index=")+n;showOptions();return true;}
        const e=entries.find(e=>selected.has(e.grip.key));topology(e,mode==="insert"?n:undefined,mode==="remove"?n:undefined);return true;}
      if(mode==="insert"&&raw.includes(",")){
        const input=raw.replace(/(?:^|\s)_?Direction\s*=\s*[UV](?=\s|$)/gi," ").trim().replace(/^Point\s*=\s*/i,"");
        const row=insertRow(),point=exactLineCoordinateV2(input,units);
        if(row&&"point" in point)lockInsertPoint(row,point.point);
        else if(row)p.report("info","Enter world x,y,z for the new control point.");
        else if("point" in point)initialArgs=raw;
        return true;
      }
    }
    if(mode==="cage"){
      let rawCounts=option(raw,"Counts");
      for(const [i,n] of ["UCount","VCount","WCount"].entries()){const v=option(raw,n);if(v!==undefined){const c=[...counts];c[i]=Number(v);rawCounts=c.join(",");break;}}
      if(rawCounts){const n=rawCounts.split(",").map(Number);if(n.length===3&&n.every(v=>Number.isInteger(v)&&v>=2&&v<=8)){counts=n as typeof counts;cage=makeCage(rows,counts);if(cage){entries=cageEntries(rows,cage);selected.clear();clearGhost();p.changed();}showOptions();}else p.report("info","Cage count: enter three integers from 2 to 8.");return true;}
    }
    if(/^Angle=/i.test(raw))raw="Rotate="+raw.slice(6);if(/^Factor=/i.test(raw))raw="Scale="+raw.slice(7);
    const action=/^_?(Move|Rotate|Scale)(?:\s*=\s*|\s+|$)(.*)$/i.exec(raw.trim());
    if(action&&selected.size){transform=action[1].toLowerCase() as typeof transform;if(!action[2]){
      p.report("info",transform==="move"?"Enter target x,y,z or Delta=x,y,z.":transform==="rotate"?"Enter angle in degrees about selected centre.":"Enter scale factor about selected centre.");showOptions();return true;
    }raw=action[2].replace(/^(?:Factor|Angle|Point|To)=/i,"");}
    if((transform==="rotate"||transform==="scale")&&selected.size&&/^[-+]?\d+(?:\.\d+)?$/.test(raw.trim())){
      const n=Number(raw.trim());if(!Number.isFinite(n)||transform==="scale"&&n<=0){p.report("info","Enter a finite angle or positive scale factor.");return true;}
      const pts=entries.filter(e=>selected.has(e.grip.key)).map(e=>e.grip.position);
      const center=[0,1,2].map(i=>pts.reduce((s,p)=>s+p[i],0)/pts.length) as [number,number,number];
      if(transform==="rotate")angleValue=n;else scaleValue=n;
      const a=n*Math.PI/180,c=Math.cos(a),h=Math.sin(a);
      const rotationAxis=transform==="rotate"?readRotationAxis():axis;
      const cmd=selectedVertices(selected).length?topologyCommand(selected,transform==="scale"?{kind:"scale",world_pivot:xyz(center),factors:xyz([n,n,n])}:{kind:"rotate_angle",world_pivot:xyz(center),world_axis:xyz(rotationAxis),radians:a}):commandForTransform(selected,point=>{
        const v=minus(point,center);if(transform==="scale")return plus(center,[v[0]*n,v[1]*n,v[2]*n]);
        const [x,y,z]=rotationAxis,dot=x*v[0]+y*v[1]+z*v[2],cross=[y*v[2]-z*v[1],z*v[0]-x*v[2],x*v[1]-y*v[0]];
        return plus(center,[0,1,2].map(i=>v[i]*c+cross[i]*h+rotationAxis[i]*dot*(1-c)) as [number,number,number]);
      });if(cmd)preview(cmd);transform=undefined;showOptions();return true;
    }
    const entry=entries.find(e=>selected.has(e.grip.key));
    if(entry&&/^\s*(?:Delta=|[wr@+-]?\d)/i.test(raw)&&raw.includes(",")){
      const input=raw.replace(/^Delta=/i,"r");
      const q=exactLineCoordinateV2(input,units,entry.grip.position);
      if("point" in q){const cmd=commandForMove(selected,minus(q.point,entry.grip.position));if(cmd)preview(cmd);}else p.report("info",q.error);
      return true;
    }
    if(action&&selected.size){p.report("info","Enter control-point target coordinates, rotation in degrees, or a scale factor.");return true;}
    return false;
  }
  function start(name:string,raw:string,unit:MeasurementUnit,normal?:{x:number;y:number;z:number},readConstructionPlane?:()=>KernelDisplayPlacementV2,
    readPointSelection:ReadWholePoints=noWholePoints){
    if(!isExactControlCommandV2(name))return false;
    if(name==="PointsOff"){cancel(false);return true;}
    const previous=name==="InsertControlPoint"||name==="RemoveControlPoint"?new Set(selected):undefined;
    cancel(false);seed=previous;mode=name==="PointsOn"?"pole":name==="EditPtOn"?"edit":name==="InsertControlPoint"?"insert":name==="RemoveControlPoint"?"remove":"cage";
    readChart=readConstructionPlane??(()=>world);
    readRotationAxis=readConstructionPlane?()=>{const {x,y,z}=readConstructionPlane().normal;return [x,y,z];}:()=>axis;
    const rawParam=Number(option(raw,"Parameter")??.5);const rawIdx=Number(option(raw,"Index")??0);
    readWholePoints=readPointSelection;units=unit;const mag=normal?Math.hypot(normal.x,normal.y,normal.z):0;axis=normal&&mag?[normal.x/mag,normal.y/mag,normal.z/mag]:[0,0,1];view=undefined;selectionKey="";direction=directionOption(raw)??"u";counts=[2,2,2];parameterValue=Number.isFinite(rawParam)&&rawParam>0&&rawParam<1?rawParam:.5;indexValue=Number.isInteger(rawIdx)&&rawIdx>=0?rawIdx:0;angleValue=0;scaleValue=1;initialArgs=raw.trim();refresh();
    if(!p.targets().length)p.report("info","Select native curves, surfaces or B-Reps.");showOptions();
    return true;
  }
  function finish(){if(!mode)return false;if(staged){void commit(staged);return true;}if(!ready||!entries.length)refresh();return false;}
  // Inactive grips are a display, not an unfinished editing gesture.
  function passivePointsOn(){return mode==="pole"&&ready&&entries.length>0&&selected.size===0&&
    !setPt&&!staged&&!pending&&!flight&&!writing&&current();}
  return {start,cancel,active,refresh,text,binding,finish,passivePointsOn};
}
