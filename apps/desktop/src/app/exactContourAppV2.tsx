import {useEffect,useMemo,useRef,useState} from "react";
import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import {cplanePointToWorld,cplaneZAxis,type CPlaneState,type CPlanePt} from "../viewport/cplane";
import {startInteractiveSession} from "../rhino/interactive";
import {createExactContourPickerV2,type ExactContourDraftPreviewV2,type ExactContourPickerPortsV2} from "./exactContourPickerV2";
import {exactContourViewportHitV2} from "./exactContourViewportHitV2";
import type {createExactAppSessionV2} from "./exactAppSessionV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactProfileFrameV2,ExactProfileSegmentV2} from "./exactProfileV2";

type Tool="line"|"arc-center";
type Direction="CW"|"CCW";
type UV=readonly[number,number];
type Level="info"|"result"|"error";
type Report=(level:Level,text:string)=>void;
type Snap=Readonly<{point:CPlanePt}>|null|undefined;

export function contourFrameV2(plane:CPlaneState):ExactProfileFrameV2 {
  return {origin:[...plane.origin],xAxis:[...plane.xAxis],yAxis:[...plane.yAxis],normal:cplaneZAxis(plane)};
}
function endpoint(s:ExactProfileSegmentV2,last:boolean):UV {
  if(s.type==="line")return last?s.end:s.start;
  const angle=s.startAngle+(last?s.sweepAngle:0);
  return [s.center[0]+s.radius*Math.cos(angle),s.center[1]+s.radius*Math.sin(angle)];
}

type ToolPorts=Omit<ExactContourPickerPortsV2,"showDraft"|"currentFrame"> & {
  plane:CPlaneState;
  frame:ExactProfileFrameV2;
  lease:ExactAuthoringLeaseV2;
  currentFrame:ExactContourPickerPortsV2["currentFrame"];
  showDraft(preview:ExactContourDraftPreviewV2,tool:Tool,direction:Direction):void;
};

export function armContourModeV2(ports:ToolPorts,bodyId:string) {
  let preview:ExactContourDraftPreviewV2|undefined,tool:Tool="line",direction:Direction="CCW";
  const armed=createExactContourPickerV2({...ports,
    showDraft(next){preview=next;ports.showDraft(next,tool,direction);},
  },{bodyId});
  if(!armed)return;
  const picker=armed;
  const live=()=>preview?.rings[preview.rings.length-1];
  const pickUV=(uv:UV)=>picker.pick({lease:ports.lease,frame:ports.frame,uv});
  function select(next:Tool,way:Direction="CCW"){
    const previous=tool,oldWay=direction;tool=next;direction=way;
    if(picker.tool(next,way))return true;
    tool=previous;direction=oldWay;return false;
  }
  return {
    select,
    pick(point:CPlanePt,snap?:Snap){
      const hit=exactContourViewportHitV2(ports.lease,ports.frame,ports.plane,point,snap);
      if(!hit)return false;
      const ring=live(), previous=ring?.segments[ring.segments.length-1];
      // Consecutive lines share the exact authored endpoint, never a visual snap.
      if(tool==="line"&&previous&&!preview?.pending.length&&!pickUV(endpoint(previous,true)))return false;
      const arcCenter=tool==="arc-center"&&previous&&!preview?.pending.length;
      if(!picker.pick(hit))return false;
      return !arcCenter||!previous||pickUV(endpoint(previous,true));
    },
    closeRing(){
      const ring=live(),first=ring?.segments[0],last=ring?.segments[ring.segments.length-1];
      if(!first||!last||!ring||ring.sealed||preview?.pending.length||(ring.segments.length===1&&first.type==="line"))return false;
      const touches=(a:UV,b:UV)=>Math.hypot(a[0]-b[0],a[1]-b[1])<=1e-9;
      if(ring.segments.slice(1).some((s,i)=>!touches(endpoint(ring.segments[i]!,true),endpoint(s,false))))return false;
      const start=endpoint(last,true),end=endpoint(first,false);
      if(touches(start,end))return picker.sealRing();
      // This is a separate, explicit Close Ring action, not a Finish side effect.
      return select("line")&&pickUV(start)&&pickUV(end)&&picker.sealRing();
    },
    startHole:picker.startHole,
    back:picker.back,
    cancel:picker.escape,
    reconcile:picker.reconcile,
    finish:(height:number)=>picker.finish(ports.frame.normal.map(x=>x*height) as CPlanePt),
  };
}

export function contourGuidesV2(preview:ExactContourDraftPreviewV2,plane:CPlaneState):InteractivePreview {
  const toWorld=(uv:UV)=>cplanePointToWorld(plane,...uv);
  const guideLines=preview.rings.flatMap(ring=>ring.segments.flatMap(segment=>{
    if(segment.type==="line")return [{from:toWorld(segment.start),to:toWorld(segment.end)}];
    // Samples render only the draft. The picker still submits the exact arc descriptor.
    const count=Math.min(64,Math.max(4,Math.ceil(Math.abs(segment.sweepAngle)*8)));
    const position=(i:number)=>{const angle=segment.startAngle+segment.sweepAngle*i/count;
      return toWorld([segment.center[0]+segment.radius*Math.cos(angle),segment.center[1]+segment.radius*Math.sin(angle)]);};
    return Array.from({length:count},(_,i)=>({from:position(i),to:position(i+1)}));
  }));
  return {meshes:[],curves:[],markers:preview.pending.map(toWorld),guideLines};
}

type Options={
  operation:ReturnType<typeof createExactAppSessionV2>;
  eligible:()=>boolean;
  readPlane:()=>CPlaneState;
  readSession:()=>object;
  readViewportEpoch:()=>unknown;
  viewReady:()=>boolean;
  canStart:()=>boolean;
  observeAuthority:ExactContourPickerPortsV2["observeAuthority"];
  setSession:(session:InteractiveSessionState|null)=>void;
  bodyId:()=>string;
  focusCanvas:()=>void;
  log:Report;
  units:MeasurementUnit;
  zh:boolean;
};
type Active={mode:NonNullable<ReturnType<typeof armContourModeV2>>; plane:CPlaneState};
type PanelState={draft:ExactContourDraftPreviewV2;plane:CPlaneState;tool:Tool;direction:Direction};

export function useExactContourV2(options:Options) {
  const opts=useRef(options);opts.current=options;
  const active=useRef<Active|null>(null), generation=useRef(0),writingGuard=useRef(false);
  const [panel,setPanel]=useState<PanelState|null>(null),[height,setHeight]=useState("1m"),[writing,setWriting]=useState(false);
  const message=(level:Level,zh:string,en:string)=>opts.current.log(level,opts.current.zh?zh:en);
  // CPlane, pane, visibility and options update through React as well as Store.
  useEffect(()=>{active.current?.mode.reconcile();});
  useEffect(()=>()=>{generation.current++;active.current?.mode.cancel();},[]);

  async function start(raw:string,argsOnly:boolean){
    const o=opts.current;
    if(argsOnly||raw.trim()||active.current||!o.viewReady()||!o.canStart()){
      message("error","ExtrudeContour：请在无裁切的单透视视图中单独执行，再拾取轮廓。",
        "ExtrudeContour: run on its own in an unclipped single Perspective viewport.");return;
    }
    const ticket=++generation.current,doc=o.readSession(),epoch=o.readViewportEpoch(),planeRef=o.readPlane();
    const plane=structuredClone(planeRef),frame=contourFrameV2(plane);
    const current=()=>generation.current===ticket&&opts.current.readSession()===doc&&
      opts.current.readViewportEpoch()===epoch&&opts.current.readPlane()===planeRef&&opts.current.viewReady();
    const owner=await o.operation.ensure(o.eligible),lease=o.operation.current();
    if(!owner||!lease||!current()||!opts.current.canStart()){
      message("error","ExtrudeContour：当前工程或视图不再可用。","ExtrudeContour: this project or viewport is no longer available.");return;
    }
    const mode=armContourModeV2({plane,frame,lease,
      currentFrame:()=>current()?frame:undefined,
      currentLease:()=>current()&&o.operation.active()===owner?o.operation.current():undefined,
      observeAuthority:o.observeAuthority,
      extrudeProfile:(expected,profile)=>owner.controller.extrudeProfile(expected,profile),
      showDraft:(draft,tool,direction)=>{if(current())setPanel({draft,plane,tool,direction});},
      clearDraft:()=>{
        if(generation.current!==ticket)return;
        active.current=null;setPanel(null);opts.current.setSession(null);
      },
    },o.bodyId());
    if(!mode)return;
    active.current={mode,plane};setHeight("1m");
    o.setSession({...startInteractiveSession("ExtrudeContour",{},[]),centerArcPlane:plane,
      prompt:o.zh?"在施工平面拾取轮廓，使用面板闭合并拉伸。":"Pick on the construction plane. Use the panel to close and extrude.",
      canFinishWithEnter:false});
    o.focusCanvas();
  }
  const pick=(point:CPlanePt,snap?:Snap)=>{
    if(active.current&&!active.current.mode.pick(point,snap))
      message("info","点不在活动施工平面，或不能构成有效线段。","Point is outside the active construction plane or does not form a valid segment.");
  };
  const cancel=()=>{
    const live=active.current;
    if(!live){generation.current++;return;}
    const status=live.mode.cancel();
    if(status==="pending-write")message("info","草图已关闭。已提交内核的操作仍在处理。","Draft hidden. The kernel operation is still pending.");
  };
  async function finish(){
    const live=active.current,amount=parseModelLength(height,opts.current.units);
    if(!live||writingGuard.current||amount===null||!amount){
      message("error","请输入非零拉伸高度。","Enter a nonzero extrusion height.");return;
    }
    writingGuard.current=true;setWriting(true);
    try{
      const result=await live.mode.finish(amount);
      if(result.kind==="published")message("result","精确轮廓拉伸完成。","Created exact contour extrusion.");
      else message("error","轮廓未提交。请检查闭合、方向或洞口。","Contour not committed. Check closure, direction and holes.");
    }finally{writingGuard.current=false;setWriting(false);}
  }
  const zh=options.zh,L=(ch:string,en:string)=>zh?ch:en;
  const control=(act:()=>boolean)=>{
    if(!act())message("info","请完成当前线段，检查轮廓是否闭合。","Finish the current segment and check the ring.");
    opts.current.focusCanvas();
  };
  const ui=panel&&<section role="group" aria-label={L("精确轮廓拉伸","Exact contour extrusion")}
    style={{display:"flex",alignItems:"center",flexWrap:"wrap",gap:6,padding:"4px 8px"}}>
    <strong>{L("精确轮廓","Exact contour")}</strong>
    <button type="button" disabled={writing} aria-pressed={panel.tool==="line"} onClick={()=>control(()=>active.current?.mode.select("line")??false)}>{L("线","Line")}</button>
    <button type="button" disabled={writing} aria-pressed={panel.tool==="arc-center"&&panel.direction==="CCW"} onClick={()=>control(()=>active.current?.mode.select("arc-center","CCW")??false)}>{L("圆弧 逆时针","Arc CCW")}</button>
    <button type="button" disabled={writing} aria-pressed={panel.tool==="arc-center"&&panel.direction==="CW"} onClick={()=>control(()=>active.current?.mode.select("arc-center","CW")??false)}>{L("圆弧 顺时针","Arc CW")}</button>
    <button type="button" disabled={writing} onClick={()=>control(()=>active.current?.mode.closeRing()??false)}>{L("闭合当前环","Close ring")}</button>
    <button type="button" disabled={writing} onClick={()=>control(()=>active.current?.mode.startHole()??false)}>{L("新增洞口","Add hole")}</button>
    <button type="button" disabled={writing} onClick={()=>control(()=>active.current?.mode.back()??false)}>{L("退一步","Back")}</button>
    <label>{L("高度","Height")} <input aria-label={L("拉伸高度","Extrusion height")} value={height} disabled={writing} onChange={e=>setHeight(e.currentTarget.value)} size={8}/></label>
    <button type="button" disabled={writing} onClick={()=>void finish()}>{L("完成拉伸","Finish extrusion")}</button>
    <button type="button" onClick={cancel}>{L("取消","Cancel")}</button>
    <small>{panel.tool==="arc-center"?L("拾取圆心和终点。每环首段圆弧另需拾取起点。","Pick an arc center and end; pick the start too for the first arc of a ring."):L("逐点画线；每条线接续上一个端点。","Pick line points; each line continues from the last endpoint.")}</small>
  </section>;
  const preview=useMemo(()=>panel?contourGuidesV2(panel.draft,panel.plane):null,[panel]);
  return {start,pick,cancel,ui,preview};
}
