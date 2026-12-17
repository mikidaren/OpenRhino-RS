import type { Cache } from "./subdTraceCache";
import { subdivisionEdgeKey as key, type SubDCage } from "./subdKey";
import { seamCurves, type SubDSeamEdge as Edge } from "./subdSeams";
import { lengthPt, subPt, toPt, type Pt } from "./math";

type Mode = "displayPanels" | "smoothLoop";
const eps = 1e-9;

// One explicit naked chain; do not automatically include adjacent edges.
// Reverse the owning face's winding so that the curtain opposes the shell.
function ordered(cage: SubDCage, picked: readonly Edge[]) {
  if (!picked.length) throw Error("Select one naked edge chain");
  const fans = new Map<number,Map<number,number>>();
  for (const [a,b] of picked) {
    fans.set(a,new Map());
    fans.set(b,new Map());
  }
  for (const face of cage.faces) {
    if (face.length<3 || new Set(face).size!==face.length) throw Error("Invalid control face");
    face.forEach((v,i)=>{
      if (!Number.isInteger(v) || !cage.vertices[v]) throw Error("Invalid control vertex");
      const fan=fans.get(v);
      if (!fan) return;
      const prev=face[(i+face.length-1)%face.length];
      if (fan.has(prev)) throw Error("Nonmanifold vertex");
      fan.set(prev,face[(i+1)%face.length]);
    });
  }
  const boundary=new Map<number,number>();
  for (const [v,fan] of fans) {
    const targets=new Set(fan.values());
    const starts=[...fan.keys()].filter(k=>!targets.has(k));
    if (starts.length!==1) throw Error("Need a manifold naked boundary");
    let cursor=starts[0];
    while (fan.has(cursor)) {
      const next=fan.get(cursor)!;
      fan.delete(cursor);
      cursor=next;
    }
    if (fan.size) throw Error("Disconnected vertex fan");
    boundary.set(v,starts[0]);
  }
  const next=new Map<number,number>(), incoming=new Set<number>();
  for (let [a,b] of picked) {
    if (boundary.get(a)!==b) [a,b]=[b,a];
    if (a===b || boundary.get(a)!==b || next.has(a) || incoming.has(b))
      throw Error("Duplicate or non-boundary edge");
    next.set(a,b);
    incoming.add(b);
  }
  const starts=[...next.keys()].filter(v=>!incoming.has(v));
  if (starts.length>1) throw Error("Disconnected selection");
  const path:Edge[]=[];
  let cursor=starts[0]??picked[0][0];
  while(next.has(cursor)) {
    const b=next.get(cursor)!;
    path.push([cursor,b]);
    next.delete(cursor);
    cursor=b;
  }
  if (next.size) throw Error("Multiple boundary chains");
  return {path,closed:cursor===path[0][0]};
}

function trace(cage:SubDCage,path:readonly Edge[], cache?:Cache):Pt[] {
  const rows=seamCurves(cage,path,cache);
  return rows.flatMap((row,i)=>{
    const pts=row.points.map(toPt);
    if (path[i][0]>path[i][1]) pts.reverse();
    return i ? pts.slice(1) : pts;
  });
}

// With a common BaseZ every wall spans down to the same plane. Two
// non-neighbouring panels crossing in plan therefore overlap, even when
// their refined heads have different elevations and zero attachment error.
// Check the displayed trace, not a chord through the coarser controls.
function assertSimpleFootprint(points: Pt[], closed: boolean, zh: boolean) {
  // Sweep along the wider axis so a north-south facade does not force
  // all 4,096 panels through the inner loop.
  let minX=Infinity,maxX=-Infinity,minY=Infinity,maxY=-Infinity;
  for (const [x,y] of points) {
    minX=Math.min(x,minX); maxX=Math.max(x,maxX);
    minY=Math.min(y,minY); maxY=Math.max(y,maxY);
  }
  const u=maxX-minX>=maxY-minY ? 0 : 1, v=1-u;
  const segments=points.slice(1).map((b,i)=>{
    const a=points[i], x=b[0]-a[0], y=b[1]-a[1];
    const tolerance=eps*Math.hypot(x,y);
    return { i,a,b,x,y,minU:Math.min(a[u],b[u]),maxU:Math.max(a[u],b[u]),
      minV:Math.min(a[v],b[v]),maxV:Math.max(a[v],b[v]),
      side(p: Pt) {
        const cross=x*(p[1]-a[1])-y*(p[0]-a[0]);
        return Math.abs(cross)<=tolerance ? 0 : Math.sign(cross);
      },
    };
  }).sort((a,b)=>a.minU-b.minU);
  for (let i=0;i<segments.length;i++) {
    const s=segments[i];
    for (let j=i+1;j<segments.length;j++) {
      const t=segments[j];
      if (t.minU>s.maxU+eps) break;
      if (s.minV>t.maxV+eps || t.minV>s.maxV+eps) continue;
      const gap=Math.abs(s.i-t.i);
      if (gap===1 || (closed && gap===segments.length-1)) {
        // Adjacent panels share a station intentionally, but cannot double back.
        if (s.x*t.x+s.y*t.y>=0 || s.side(t.a) || s.side(t.b) || t.side(s.a) || t.side(s.b)) continue;
      } else if (s.side(t.a)*s.side(t.b)>0 || t.side(s.a)*t.side(s.b)>0) continue;
      throw Error(zh ? "幕墙投影自交或重叠，请检查屋面边线或分段选择。" :
        "Curtain projection self-intersects or overlaps. Check the roof edge or select shorter chains.");
    }
  }
}

/**
 * Independent editable snapshot. displayPanels freezes the current refined
 * boundary; smoothLoop shares its control stencil, not object identity.
 * bottomZ is a datum or a sampled elevation function in model units. It
 * controls only the bottom row, never the source. No G1/G2 or live link.
 */
export function boundaryCurtain(
  shell:SubDCage, selection:readonly Edge[], mode:Mode,
  bottomZ:number | ((point:readonly number[])=>number),
  cache?:Cache,
) {
  if (!["displayPanels","smoothLoop"].includes(mode) ||
      !Number.isInteger(shell.level) || shell.level<0 || shell.level>4 ||
      shell.vertices.some(p=>p.length!==3 || !p.every(Number.isFinite))) throw Error("Invalid curtain source");
  const level=shell.smooth?shell.level:0;
  const corners=shell.faces.reduce((n,f)=>n+f.length,0);
  if (selection.length*2**level>4096 || corners*4**Math.max(0,level-1)>65536)
    throw Error("Curtain exceeds snapshot evaluation budget");
  const {path,closed}=ordered(shell,selection);
  const smooth=mode==="smoothLoop";
  if (smooth && (!closed || !shell.smooth)) throw Error("Smooth mode requires a closed smooth naked loop");
  const selected=new Set(path.map(([a])=>a));
  const keys=new Set(path.map(([a,b])=>key(a,b)));
  const touches=([a,b]:readonly number[])=>selected.has(a)||selected.has(b);
  if (smooth && (shell.softCreases?.some(touches) ||
      shell.creases?.some(([a,b])=>touches([a,b]) && !keys.has(key(a,b)))))
    throw Error("Crease changes the boundary stencil; use displayPanels");
  const reference=trace(shell,path,cache);
  const top:Pt[]=smooth ? path.map(([a])=>[...shell.vertices[a]]) : reference.slice(0,closed?-1:undefined);
  const n=top.length;
  const bottom=top.map((p):Pt=>{
    const z=typeof bottomZ==="number"?bottomZ:bottomZ([...p]);
    if (!Number.isFinite(z) || !(p[2]-z>eps)) throw Error("Bottom elevation must be below the head");
    return [p[0],p[1],z];
  });
  const rim:Edge[]=Array.from({length:closed?n:n-1},(_,i)=>[i,(i+1)%n]);
  const faces=rim.map(([i,j])=>{
    if (!(Math.hypot(top[i][0]-top[j][0],top[i][1]-top[j][1])>eps))
      throw Error("Vertical projection collapsed a panel");
    return [i,j,j+n,i+n];
  });
  const cage:SubDCage={
    name:"Boundary curtain (snapshot)",layer:shell.layer,color:[99,161,184],
    smooth,level:smooth?level:0,vertices:[...top,...bottom],faces,
  };
  const actual=trace(cage,rim);
  if (actual.length!==reference.length) throw Error("Mismatched seam samples");
  let maxGap=0;
  actual.forEach((p,i)=>{
    maxGap=Math.max(maxGap,lengthPt(subPt(p,reference[i])));
    if (i && !(Math.hypot(p[0]-actual[i-1][0],p[1]-actual[i-1][1])>eps))
      throw Error("Refined panel collapsed");
  });
  if (!(maxGap<=eps)) throw Error("Refined boundary drift: "+maxGap);
  if (typeof bottomZ==="number") assertSimpleFootprint(actual,closed,!!cache?.zh);
  return {cage,path,rim,closed,mode,sourceLevel:level,samples:actual.length,maxGap,linked:false as const};
}
