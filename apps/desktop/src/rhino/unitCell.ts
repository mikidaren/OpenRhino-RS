import { parseModelLength } from "../core/measurement";
import type { CurveData, InteractiveSessionState as Session, RhinoUnitSystem, TriMeshData } from "../types/blueprint";
import { cplaneZAxis, dotPt, cplanePointToWorld, normalizeCPlane, projectToCPlane, type CPlanePt as Pt, type CPlaneState } from "../viewport/cplane";
import type { SessionStepOutcome as Outcome } from "./interactive";

export type UnitCell = {
  plane:CPlaneState; meshes:TriMeshData[]; curves:CurveData[]; limit:number; counts:number[]; height?:number; typedSpacing?:(number|undefined)[];
};

function pending(s:Session, message=s.prompt):Outcome {
  return {status:"continue", session:s, logMessage:message};
}

export function beginCell(plane:CPlaneState, meshes:TriMeshData[], curves:CurveData[], maxItems=1000, exact=false):Outcome {
  const size = meshes.length + curves.length;
  const points = meshes.reduce((n,m)=>n+m.positions.length+m.edges.length,0) +
    curves.reduce((n,c)=>n+c.points.length,0);
  const limit = exact?maxItems:Math.min(maxItems,1+Math.floor(1000/size),1+Math.floor(250000/Math.max(1,points)));
  if ((!exact&&!size) || limit<2) return {status:"cancel",session:null,logMessage:"Array: preselect editable objects within the available array capacity."};
  return pending({commandName:"Array",stepIndex:0,options:{},pickedPoints:[],
    prompt:"Array: X number (including original):",pickConstraint:{kind:"cplane"},
    canFinishWithEnter:false,selectedTargetIds:[...meshes,...curves].map(o=>o.id!),
    unitCell:{plane:normalizeCPlane(plane),meshes,curves,limit,counts:[]}});
}

function spacing(cell:UnitCell, a:Pt, b:Pt) {
  const p=projectToCPlane(cell.plane,a), q=projectToCPlane(cell.plane,b);
  return [q.u-p.u,q.v-p.v];
}

function heightAt(cell:UnitCell, a:Pt, point:Pt) {
  return dotPt(cplaneZAxis(cell.plane),[point[0]-a[0],point[1]-a[1],point[2]-a[2]]);
}

export function cellSpacings(cell:UnitCell,a:Pt,b:Pt,hover?:Pt):Pt {
  const [dx,dy]=spacing(cell,a,b);
  return [dx,dy,cell.height??(hover?heightAt(cell,a,hover):0)];
}

/** Signed spacings live in the active CPlane. The origin must never be added to a translation. */
export function cellOffsets(state:UnitCell, a?:Pt, b?:Pt, hover?:Pt):Pt[] {
  if (!a || !b || state.counts.length!==3) return [];
  const [nx,ny,nz] = state.counts;
  if (!state.counts.every(n=>Number.isInteger(n)&&n>=1) || nx*ny*nz>state.limit) return [];
  const [dx,dy,dz] = cellSpacings(state,a,b,hover);
  if ((nx>1 && Math.abs(dx)<1e-9) || (ny>1 && Math.abs(dy)<1e-9)) return [];
  const basis:CPlaneState = {...state.plane,origin:[0,0,0]};
  const axis = cplaneZAxis(basis);
  const levels = Math.abs(dz)>=1e-9 ? nz : 1;
  const offsets:Pt[] = [];
  for(let i=0;i<nx;i++) for(let j=0;j<ny;j++) for(let k=0;k<levels;k++) {
    if (!i && !j && !k) continue;
    const v = cplanePointToWorld(basis,i*dx,j*dy);
    if (k) for (let d=0; d<3; d++) v[d]+=axis[d]*k*dz;
    if (!v.every(Number.isFinite)) return [];
    offsets.push(v);
  }
  return offsets;
}

function confirmCell(s:Session):Outcome {
  return pending({...s,stepIndex:6,canFinishWithEnter:true,
    prompt:"Array "+s.unitCell!.counts.join(" × ")+": Enter to apply, Esc to cancel."});
}

function setHeight(s:Session,height:number):Outcome {
  const cell=s.unitCell!;
  if (!Number.isFinite(height*(cell.counts[2]-1)) || Math.abs(height)<1e-9)
    return pending(s,"Enter a nonzero height or pick a point along the CPlane normal.");
  return confirmCell({...s,unitCell:{...cell,height}});
}

export function pickCell(s:Session, point:Pt):Outcome {
  const cell=s.unitCell!;
  if (cell.counts.length!==3 || s.stepIndex===6) return pending(s);
  if (!point.every(Number.isFinite)) return pending(s,"Invalid point.");
  if (s.stepIndex===5) return setHeight(s,heightAt(cell,s.pickedPoints[0],point));
  if (!s.pickedPoints.length) return pending({...s,pickedPoints:[point],stepIndex:4,prompt:"Array: opposite corner of unit cell:"});
  const [nx,ny,nz]=cell.counts;
  const [dx,dy]=spacing(cell,s.pickedPoints[0],point);
  if ((nx>1 && Math.abs(dx)<1e-9) || (ny>1 && Math.abs(dy)<1e-9) ||
      !Number.isFinite(dx*nx) || !Number.isFinite(dy*ny))
    return pending(s,"Spacing must be nonzero on each repeated axis.");
  const next={...s,pickedPoints:[s.pickedPoints[0],point],canFinishWithEnter:true};
  if (nz===1) return confirmCell(next);
  const width=Math.abs(dx);
  return pending({...next,stepIndex:5,prompt:"Array: unit cell height along CPlane normal" +
    (width>=1e-9 ? " (Enter for width "+width+" m):" : " (nonzero):")});
}

export function textCell(s:Session, text:string, units:RhinoUnitSystem):Outcome {
  const cell=s.unitCell!, i=cell.counts.length;
  if (!text) return finishCell(s);
  if (s.stepIndex===6) return pending(s);
  if (s.stepIndex===5) return setHeight(s,parseModelLength(text.replace(/^ZSpacing\s*=\s*/i,""),units) ?? 0);
  if (i===3) {
    // Coordinate inputs remain available; named spacing is relative to the first corner.
    const match = /^([XY])Spacing\s*=\s*(.+)$/i.exec(text);
    if (match) {
      const distance=parseModelLength(match[2]!,units);
      if (distance===null) return pending(s,"Enter a valid XSpacing or YSpacing.");
      const axis=match[1]!.toUpperCase()==="X"?0:1;
      const pendingSpacing=[...(cell.typedSpacing ?? [undefined,undefined])];
      pendingSpacing[axis]=distance;
      const [x=0,y=0]=pendingSpacing;
      if ((cell.counts[0]>1 && pendingSpacing[0]===undefined)||(cell.counts[1]>1&&pendingSpacing[1]===undefined))
        return pending({...s,unitCell:{...cell,typedSpacing:pendingSpacing}},"Array: enter the other spacing or pick the cell diagonal.");
      const origin=s.pickedPoints[0] ?? cplanePointToWorld(cell.plane,0,0);
      const base=projectToCPlane(cell.plane,origin);
      return pickCell({...s,pickedPoints:[origin]},cplanePointToWorld(cell.plane,base.u+x,base.v+y));
    }
    const coords=text.split(",").map(n=>parseModelLength(n,units));
    const [x,y,z=0]=coords;
    if (x==null || y==null || z!==0 || coords.length>3) return pending(s,"Enter a CPlane x,y point (Z=0) or XSpacing=/YSpacing=.");
    return pickCell(s,cplanePointToWorld(cell.plane,x,y));
  }
  const n=Number(text), total=cell.counts.reduce((p,v)=>p*v,n);
  if (!/^\d+$/.test(text) || n<1 || total>cell.limit || (i===2 && total<2))
    return pending(s,"Use positive counts; total items must be 2 to "+cell.limit+".");
  return pending({...s,stepIndex:i+1,unitCell:{...cell,counts:[...cell.counts,n]},
    prompt:["Array: Y number:","Array: Z number:","Array: first corner of unit cell:"][i]});
}

function worldSteps(cell:UnitCell,a:Pt,b:Pt):[Pt,Pt,Pt] {
  const [dx,dy,dz]=cellSpacings(cell,a,b);
  const [nx,ny,nz]=cell.counts;
  const step=(axis:Pt,distance:number):Pt=>[axis[0]*distance,axis[1]*distance,axis[2]*distance];
  return [step(cell.plane.xAxis,nx>1?dx:0),step(cell.plane.yAxis,ny>1?dy:0),
    step(cplaneZAxis(cell.plane),nz>1?dz:0)];
}

export function finishCell(s:Session):Outcome {
  const cell=s.unitCell!;
  if (s.stepIndex===5) return setHeight(s,Math.abs(spacing(cell,s.pickedPoints[0],s.pickedPoints[1])[0]));
  if (s.stepIndex!==6) return pending(s);
  const offsets=cellOffsets(cell,s.pickedPoints[0],s.pickedPoints[1]);
  return offsets.length ? {status:"commit",session:null,cellEdit:{cell,offsets,worldSteps:worldSteps(cell,s.pickedPoints[0],s.pickedPoints[1])}} : pending(s);
}
