import { parseModelLength } from "../core/measurement";
import type { CurveData, InteractiveSessionState as Session, RhinoUnitSystem, TriMeshData } from "../types/blueprint";
import { cplanePointToWorld, normalizeCPlane, projectToCPlane, type CPlanePt as Pt, type CPlaneState } from "../viewport/cplane";
import type { SessionStepOutcome as Outcome } from "./interactive";

export type UnitCell = {
  plane:CPlaneState; meshes:TriMeshData[]; curves:CurveData[]; limit:number; counts:number[];
};

function pending(s:Session, message=s.prompt):Outcome {
  return {status:"continue", session:s, logMessage:message};
}

export function beginCell(plane:CPlaneState, meshes:TriMeshData[], curves:CurveData[]):Outcome {
  const size = meshes.length + curves.length;
  const points = meshes.reduce((n,m)=>n+m.positions.length+m.edges.length,0) +
    curves.reduce((n,c)=>n+c.points.length,0);
  const limit = Math.min(1000,1+Math.floor(1000/size),1+Math.floor(250000/Math.max(1,points)));
  if (!size || limit<2) return {status:"cancel",session:null,logMessage:"Array: preselect editable objects within preview limits."};
  return pending({commandName:"Array",stepIndex:0,options:{},pickedPoints:[],
    prompt:"Array UnitCell: X number (including original):",pickConstraint:{kind:"cplane"},
    canFinishWithEnter:false,selectedTargetIds:[...meshes,...curves].map(o=>o.id!),
    unitCell:{plane:normalizeCPlane(plane),meshes,curves,limit,counts:[]}});
}

/** Signed spacings live in the active CPlane. The origin must never be added to a translation. */
export function cellOffsets(state:UnitCell, a?:Pt, b?:Pt):Pt[] {
  if (!a || !b || state.counts.length!==3) return [];
  const [nx,ny,nz] = state.counts;
  if (![nx,ny].every(n=>Number.isInteger(n)&&n>=1) || nz!==1 || nx*ny>state.limit) return [];
  const p = projectToCPlane(state.plane,a), q = projectToCPlane(state.plane,b);
  const dx = q.u-p.u, dy = q.v-p.v;
  if ((nx>1 && Math.abs(dx)<1e-9) || (ny>1 && Math.abs(dy)<1e-9)) return [];
  const basis:CPlaneState = {...state.plane,origin:[0,0,0]};
  const offsets:Pt[] = [];
  for(let i=0;i<nx;i++) for(let j=0;j<ny;j++) {
    if (!i && !j) continue;
    const v = cplanePointToWorld(basis,i*dx,j*dy);
    if (!v.every(Number.isFinite)) return [];
    offsets.push(v);
  }
  return offsets;
}

export function pickCell(s:Session, point:Pt):Outcome {
  const cell=s.unitCell!;
  if (cell.counts.length!==3 || s.pickedPoints.length===2) return pending(s);
  if (!point.every(Number.isFinite)) return pending(s,"Invalid point.");
  if (!s.pickedPoints.length) return pending({...s,pickedPoints:[point],stepIndex:4,prompt:"Array: opposite corner of unit cell:"});
  if (!cellOffsets(cell,s.pickedPoints[0],point).length) return pending(s,"Spacing must be nonzero on each repeated axis.");
  return pending({...s,pickedPoints:[s.pickedPoints[0],point],stepIndex:5,canFinishWithEnter:true,
    prompt:"Array "+cell.counts.join(" × ")+": Enter to apply, Esc to cancel."});
}

export function textCell(s:Session, text:string, units:RhinoUnitSystem):Outcome {
  const cell=s.unitCell!, i=cell.counts.length;
  if (!text) return finishCell(s);
  if (i===3) {
    const coords=text.split(",").map(n=>parseModelLength(n,units));
    const [x,y,z=0]=coords;
    if (x==null || y==null || z!==0 || coords.length>3) return pending(s,"Enter a CPlane x,y point (Z=0).");
    return pickCell(s,cplanePointToWorld(cell.plane,x,y));
  }
  const n=Number(text), total=i===1 ? n*cell.counts[0] : n;
  if (i===2 && n!==1) return pending(s,"UnitCell currently supports ZNumber=1 only.");
  if (!/^\d+$/.test(text) || n<1 || total>cell.limit || (i===1 && total<2))
    return pending(s,"Use positive counts; total items must be 2 to "+cell.limit+".");
  return pending({...s,stepIndex:i+1,unitCell:{...cell,counts:[...cell.counts,n]},
    prompt:["Array: Y number:","Array: Z number (1 only):","Array: first corner of unit cell:"][i]});
}

export function finishCell(s:Session):Outcome {
  const cell=s.unitCell!, offsets=cellOffsets(cell,s.pickedPoints[0],s.pickedPoints[1]);
  return offsets.length ? {status:"commit",session:null,cellEdit:{cell,offsets}} : pending(s);
}
