// Ordered CPlane Align interaction. The host owns selection, the lease and
// delivery. Rust owns all extrema and every move, including mixed-batch refusal.
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactBatchSelectionV2, ExactBatchTargetV2} from "./exactBatchTargetsV2";
import type {ExactMoveFrameV2, ExactMoveSubmitV2} from "./exactTwoPointMoveV2";

type Stage = "idle" | "selection" | "mode" | "reference" | "pending";
type Point = readonly [number,number,number];
type World = Readonly<{x:number;y:number;z:number}>;
const world=([x,y,z]:Point):World=>({x,y,z});
type Anchor = "min" | "max" | "center";
type Mode = Readonly<{axis:"x"|"y";anchor:Anchor}>;
const parseMode=(option:string):Mode|undefined=>{
  switch(option.trim().toLowerCase()){
    case "left":return {axis:"x",anchor:"min"};
    case "right":return {axis:"x",anchor:"max"};
    case "bottom":return {axis:"y",anchor:"min"};
    case "top":return {axis:"y",anchor:"max"};
    // McNeel Align option diagrams: HorizCenter puts centers on a
    // horizontal line (common Y), VertCenter on a vertical line (common X).
    case "horizcenter":return {axis:"y",anchor:"center"};
    case "vertcenter":return {axis:"x",anchor:"center"};
    default:return undefined;
  }
};
export type AlignCommandV2 = Readonly<{
  type:"transform_batch"; targets:readonly ExactBatchTargetV2[];
  transform:Readonly<{kind:"align";world_axis:"x"|"y"|"z";anchor:Anchor;world_coordinate:number}|
    {kind:"align_along";world_direction:World;world_reference:World;anchor:Anchor}>;
}>;
function alignCommand(frame:ExactMoveFrameV2,ids:readonly string[],mode:Mode,p:Point):AlignCommandV2 {
  const dir=mode.axis==="x"?frame.cplane.xAxis:frame.cplane.yAxis,k=axis(dir);
  const anchor=dir[k]===1||mode.anchor==="center"?mode.anchor:mode.anchor==="min"?"max":"min";
  return {type:"transform_batch",targets:ids.map(id=>({kind:"entity",id})),
    transform:k<0?{kind:"align_along",world_direction:world(dir),world_reference:world(p),anchor:mode.anchor}
      :{kind:"align",world_axis:(["x","y","z"] as const)[k]!,anchor,world_coordinate:p[k]!}};
}
type Current = Readonly<{
  frame:ExactMoveFrameV2;
  // Supply the entire result of resolveExactBatchSelectionV2, never a picked subset.
  selection:Pick<ExactBatchSelectionV2,"targets"> & Readonly<{
    bodies:readonly Readonly<{bodyId:string}>[];
    curves:readonly Readonly<{entityId:string}>[];points?:readonly Readonly<{entityId:string}>[];
  }> | undefined;
}>;
type Ports = {
  read:()=>Current|undefined;
  execute:(lease:ExactAuthoringLeaseV2,command:AlignCommandV2)=>ReturnType<ExactMoveSubmitV2>;
};
type Step = {kind:"prompt";stage:Stage;text:string} | {kind:"refused";reason:string} | {kind:"cancelled"};
const refused=(reason:string):Step=>({kind:"refused",reason});
const prompt=(stage:Stage,text:string):Step=>({kind:"prompt",stage,text});
const point=(p:Point)=>p.length===3&&p.every(Number.isFinite);
const axis=(v:Point)=>v.findIndex((n,i)=>Math.abs(n)===1&&v.every((m,j)=>i===j||m===0));
const dot=(a:Point,b:Point)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const planeOK=(f:ExactMoveFrameV2)=>{
  const {origin,xAxis:x,yAxis:y}=f.cplane;
  return point(origin)&&point(x)&&point(y)&&Math.abs(Math.hypot(...x)-1)<=1e-8&&
    Math.abs(Math.hypot(...y)-1)<=1e-8&&Math.abs(dot(x,y))<=1e-8;
};
const same=(a:ExactMoveFrameV2,b:ExactMoveFrameV2)=>planeOK(b)&&a.owner===b.owner&&a.documentId===b.documentId&&
  a.revision===b.revision&&a.viewportGeneration===b.viewportGeneration&&a.cplane===b.cplane&&a.baseCPlane===b.baseCPlane;
function selectedIds(s:Current["selection"]):string[]|undefined {
  if(!s||!s.targets.length)return;
  const all=[...s.bodies.map(b=>b.bodyId),...s.curves.map(c=>c.entityId),...(s.points??[]).map(p=>p.entityId)];
  const ids=s.targets.map(t=>t.kind==="entity"?t.id:"");
  const owners=new Set(all);
  if(all.length!==ids.length||owners.size!==ids.length||new Set(ids).size!==ids.length||ids.some(id=>!id||!owners.has(id)))return;
  return ids;
}
export function createExactAlignToolV2(ports:Ports){
  let stage:Stage="idle",frame:ExactMoveFrameV2|undefined,ids:readonly string[]=[],mode:Mode|undefined;
  const clear=()=>{stage="idle";frame=undefined;ids=[];mode=undefined;};
  function current(checkTargets:boolean):Current|undefined{
    const c=ports.read();if(!frame||!c||!same(frame,c.frame))return;
    if(checkTargets){
      const now=selectedIds(c.selection);if(!now||now.length!==ids.length)return;
      const currentIds=new Set(now);if(ids.some(id=>!currentIds.has(id)))return;
    }
    return c;
  }
  const revoked=():Step=>{clear();return refused("Align selection or document changed; start again.");};
  return {
    stage:():Stage=>stage,
    start():Step{
      if(stage!=="idle")return refused("Align is already active.");
      const c=ports.read();if(!c||!planeOK(c.frame))return refused("Align requires a valid model construction plane.");
      // Snapshot lease values even if the host reuses a mutable frame object.
      frame={...c.frame};stage="selection";
      return prompt(stage,"Select objects (bodies, surfaces, curves or points), then press Enter.");
    },
    confirmSelection():Step{
      if(stage!=="selection")return refused("Select objects and press Enter first.");
      const c=current(false);if(!c)return revoked();
      const all=selectedIds(c.selection);if(!all)return refused("Select whole native objects. No objects were aligned.");
      ids=all;stage="mode";return prompt(stage,"Choose alignment mode: Left, Right, Bottom, Top, HorizCenter, or VertCenter.");
    },
    chooseMode(text:string):Step{
      if(stage!=="mode")return refused("Confirm the selection before choosing a mode.");
      if(!current(true))return revoked();
      const chosen=parseMode(text);
      if(!chosen)return refused("Choose Left, Right, Bottom, Top, HorizCenter or VertCenter.");
      mode=chosen;stage="reference";return prompt(stage,"Pick the alignment reference position.");
    },
    // Read-only infinite line in the captured construction plane. The viewport clips it to the view;
    // no preview batch, bbox, synthetic ghost mesh or document write.
    guide(p:Point,source:ExactMoveFrameV2){
      if(stage!=="reference"||!mode||!current(true)||!frame||!same(frame,source)||!point(p))return undefined;
      const cp=frame.cplane, direction=mode.axis==="x"?cp.yAxis:cp.xAxis;
      const n=mode.axis==="x"?cp.xAxis:cp.yAxis;
      const h=dot([p[0]-cp.origin[0],p[1]-cp.origin[1],p[2]-cp.origin[2]],n)/dot(n,n);
      const origin=cp.origin.map((v,i)=>v+h*n[i]!) as [number,number,number];
      return point(origin)?{origin,direction}:undefined;
    },
    candidate(p:Point,source:ExactMoveFrameV2):AlignCommandV2|undefined{
      if(stage==="reference"&&mode&&frame&&current(true)&&same(frame,source)&&point(p))
        return alignCommand(frame,ids,mode,p);
    },
    cancel():Step{
      if(stage==="pending")return refused("Align was submitted. Wait for the native result.");
      clear();return {kind:"cancelled"};
    },
    reconcile():void{
      if(stage!=="idle"&&stage!=="pending"&&!current(stage!=="selection"))clear();
    },
    async reference(p:Point,source:ExactMoveFrameV2){
      if(stage!=="reference"||!mode||!frame)return refused("No alignment reference is being requested.");
      if(!current(true)||!same(frame,source))return revoked();
      if(!point(p))return refused("Pick a finite world reference.");
      const lease={documentId:frame.documentId,revision:frame.revision},cmd=alignCommand(frame,ids,mode,p);
      stage="pending";
      try{return await ports.execute(lease,cmd);}
      catch{return {kind:"unconfirmed" as const};}
      finally{clear();}
    },
  };
}
