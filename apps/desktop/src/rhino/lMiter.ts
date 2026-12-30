import type {Vec3} from "../types/blueprint";
const eps=1e-9;
function analyze(points:Vec3[]) {
  const directions=points.map((a,i)=>{
    const b=points[(i+1)%6];
    if(!a || !b || !points[0]) throw Error("Expected six axis-aligned XY edges; a leg may have collapsed.");
    const dx=b.x-a.x, dy=b.y-a.y;
    if(![a.x,a.y,a.z,dx,dy].every(Number.isFinite) || a.z!==points[0]!.z ||
       (dx===0)===(dy===0) || Math.abs(dx)+Math.abs(dy)<=eps)
      throw Error("Expected six axis-aligned XY edges; a leg may have collapsed.");
    return {x:Math.sign(dx),y:Math.sign(dy)};
  });
  let turns=0;
  for(let i=0;i<6;i++){
    const a=points[i]!,b=points[(i+1)%6]!,u=directions[i]!,v=directions[(i+1)%6]!;
    const turn=u.x*v.y-u.y*v.x;
    if(!turn) throw Error("Each corner must be a right angle.");
    turns+=turn;
    for(let j=i+2;j<6;j++){
      if(!i && j===5) continue;
      const c=points[j]!,d=points[(j+1)%6]!;
      if((["x","y"] as const).every(k=>Math.max(Math.min(a[k],b[k]),Math.min(c[k],d[k])) -
        Math.min(Math.max(a[k],b[k]),Math.max(c[k],d[k]))<=eps))
        throw Error("L edges cross or touch.");
    }
  }
  if(Math.abs(turns)!==4) throw Error("Expected one reflex corner.");
  return {directions,winding:Math.sign(turns)};
}

// Positive = left. Miter distance is measured to each supporting line,
// NOT circular-arc clearance around the concave vertex. No topology changes.
export function lMiter(p:Vec3[],d:number) {
  if(!Array.isArray(p) || p.length!==6 || !Number.isFinite(d) || Math.abs(d)<=eps)
    throw Error("Expected one closed L and a nonzero signed distance.");
  const {directions,winding}=analyze(p);
  const out=p.map(({x,y,z},i)=>{
    const u=directions[(i+5)%6]!, v=directions[i]!;
    return {x:x-d*(u.y+v.y),y:y+d*(u.x+v.x),z};
  });
  const result=analyze(out);
  if(result.winding!==winding || directions.some((u,i)=>{
    const v=result.directions[i]!,a=p[i]!,b=out[i]!;
    const shift=(b.y-a.y)*u.x-(b.x-a.x)*u.y;
    return v.x!==u.x || v.y!==u.y || Math.abs(shift-d)>eps;
  })) throw Error("L collapsed, reversed or lost precision.");
  return {points:out,ring:(winding>0 ? "CCW" : "CW") + (winding*d>0 ? ", inward" : ", outward")};
}
