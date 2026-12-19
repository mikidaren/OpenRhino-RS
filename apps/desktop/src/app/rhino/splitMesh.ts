import type { TriMeshData } from "../../types/blueprint";
import type { DocSnapshot } from "../types";
import { parseModelLength, type MeasurementUnit } from "../../core/measurement";
import { crossPt, subPt, dotPt, type Pt } from "../../core/geometry/math";

type Plane = { axis:number; value:number };
const help = "Split Axis=Z Point=0,0,0 (X/Y/Z, document units; open meshes only, no caps)";

export function splitPlane(args:string, units:MeasurementUnit):Plane {
  const fields = args.trim().replace(/\s*([=,])\s*/g,"$1").split(/\s+/);
  const axis = fields.find(s=>/^axis=[xyz]$/i.test(s));
  const point = fields.find(s=>/^point=/i.test(s));
  if (fields.length !== 2 || !axis || !point) throw Error(help);
  const k = "xyz".indexOf(axis.slice(-1).toLowerCase());
  const values = point.slice(6).split(",").map(s=>parseModelLength(s,units));
  if (values.length !== 3 || values.some(x=>x===null)) throw Error(help);
  return {axis:k,value:values[k]!};
}

function normal(a:Pt,b:Pt,c:Pt) {
  const u=subPt(b,a), v=subPt(c,a), n=crossPt(u,v);
  const len=Math.hypot(...n);
  const maxSide=Math.max(Math.hypot(...u),Math.hypot(...v),Math.hypot(...subPt(c,b)));
  if (!Number.isFinite(len) || len<=1e-9*maxSide) throw Error("Degenerate or sliver triangle.");
  return n;
}

/** Indexed triangle clipping, not solid splitting. Reject vertex hits rather
 * than guessing coplanar face ownership. Ascending axis traversal produces
 * identical intersection coordinates for both windings of a shared edge. */
function splitMesh(m:TriMeshData, {axis,value}:Plane) {
  if (!Number.isInteger(axis) || axis<0 || axis>2 || !Number.isFinite(value)) throw Error(help);
  const {positions:p,indices:t,normals:n,edges}=m;
  if (m.vertexColors || m.heatmapMeta || m.bakeSource || !t.length || t.length%3 ||
      t.length>300000 || p.length>300000 || edges.length>600000 || edges.length%2 || n.length!==p.length)
    throw Error("Use a small independent indexed mesh with vertex normals and no data overlays.");
  const check=(a:Pt)=>{
    if (!a || a.length!==3 || !a.every(Number.isFinite)) throw Error("Invalid mesh coordinates.");
  };
  const positive=(a:Pt)=>{
    check(a);
    if (Math.abs(a[axis]-value)<=1e-9) throw Error("Plane too close to a vertex. Move the plane slightly.");
    return a[axis]>value;
  };
  const sides=p.map(positive);
  n.forEach(check);
  const intersect=(a:Pt,b:Pt)=>{
    const u=(value-a[axis])/(b[axis]-a[axis]);
    const point=a.map((x,i)=>i===axis ? value : x+(b[i]-x)*u) as Pt;
    check(point);
    return {point,u};
  };
  const part=(name:string):TriMeshData=>({...m,name,color:[...m.color],positions:[],normals:[],indices:[],edges:[]});
  const parts=[part(m.name+" Part A"),part(m.name+" Part B")];
  const lookup=parts.map(()=>new Map<number,number>());
  const intersections=new Map<string,number>();
  const points=p.slice(), normals=n.slice();
  function cut(a:number,b:number) {
    if (sides[a]) [a,b]=[b,a];
    const key=a+":"+b;
    const existing=intersections.get(key);
    if (existing!==undefined) return existing;
    const {point,u}=intersect(p[a],p[b]);
    const v=n[a].map((x,i)=>x+(n[b][i]-x)*u) as Pt;
    const len=Math.hypot(...v);
    if (!Number.isFinite(len) || len<=1e-12) throw Error("Ambiguous edge normal.");
    const index=points.length;
    points.push(point);
    normals.push(v.map(x=>x/len) as Pt);
    intersections.set(key,index);
    return index;
  }
  function emit(side:number,poly:number[],sourceNormal:Pt) {
    const out=parts[side], map=lookup[side];
    const ids=poly.map(i=>{
      let id=map.get(i);
      if(id===undefined) {
        id=out.positions.length;
        map.set(i,id);
        out.positions.push([...points[i]]);
        out.normals.push([...normals[i]]);
      }
      return id;
    });
    for(let j=2;j<poly.length;j++){
      const face=normal(points[poly[0]],points[poly[j-1]],points[poly[j]]);
      if (!(dotPt(face,sourceNormal)>0)) throw Error("Invalid cut orientation.");
      out.indices.push(ids[0],ids[j-1],ids[j]);
    }
  }
  for(let i=0;i<t.length;i+=3) {
    const tri=[t[i],t[i+1],t[i+2]];
    if (tri.some(k=>!Number.isInteger(k)||k<0||k>=p.length)) throw Error("Invalid triangle index.");
    const face=normal(p[tri[0]],p[tri[1]],p[tri[2]]);
    const loops:number[][]=[[],[]], seam:number[]=[];
    for(let j=0;j<3;j++) {
      const a=tri[j], b=tri[(j+1)%3];
      loops[sides[a]?0:1].push(a);
      if (sides[a]!==sides[b]) {
        const hit=cut(a,b);
        loops[0].push(hit);
        loops[1].push(hit);
        seam.push(hit);
      }
    }
    loops.forEach((poly,k)=>{
      if(poly.length) emit(k,poly,face);
      if(seam.length) parts[k].edges.push([...points[seam[0]]],[...points[seam[1]]]);
    });
  }
  if (!intersections.size) throw Error("The plane does not cross any triangles.");
  // Preserve explicit display edges; don't expose triangulation diagonals.
  for(let i=0;i<edges.length;i+=2) {
    const a=edges[i],b=edges[i+1],sa=positive(a),sb=positive(b);
    if(sa===sb) parts[sa?0:1].edges.push([...a],[...b]);
    else {
      const [lo,hi]=sa?[b,a]:[a,b];
      const {point}=intersect(lo,hi);
      parts[0].edges.push([...point],[...hi]);
      parts[1].edges.push([...lo],[...point]);
    }
  }
  return parts;
}

export function splitPatch(source:TriMeshData,plane:Plane,scene:TriMeshData[],
  props:DocSnapshot["archPropsMap"],ids:string[]) {
  if(ids.length!==2 || !ids[0] || !ids[1] || ids[0]===ids[1] ||
    ids.some(id=>id in props || scene.some(m=>m.id===id)) || !scene.includes(source)) throw Error("Invalid replacement IDs.");
  const parts=splitMesh(source,plane);
  const archPropsMap={...props};
  const original=props[source.id];
  delete archPropsMap[source.id];
  parts.forEach((part,i)=>{
    part.id=ids[i];
    if(original) archPropsMap[part.id]={...original};
  });
  return {sceneMeshes:scene.flatMap(m=>m===source?parts:[m]),archPropsMap,selectedMeshIds:ids};
}

const trimHelp = "Trim Axis=X Point=0,0,0 Keep=Positive (X/Y/Z; Positive/Negative).";

export function trimPlane(args:string,units:MeasurementUnit) {
  const fields=args.trim().replace(/\s*([=,])\s*/g,"$1").split(/\s+/);
  const keep=fields.findIndex(field=>/^keep=(positive|negative)$/i.test(field));
  if(fields.length!==3 || keep<0) throw Error(trimHelp);
  const side=fields[keep]!.toLowerCase()==="keep=positive" ? 0 : 1;
  try {
    return {plane:splitPlane(fields.filter((_,i)=>i!==keep).join(" "),units),side};
  } catch {
    throw Error(trimHelp);
  }
}

/** Clip only a certified independent mesh. Do not close the cut or present it as solid. */
export function trimMesh(source:TriMeshData,request:ReturnType<typeof trimPlane>):TriMeshData {
  const result=splitMesh(source,request.plane)[request.side]!;
  return {...result,name:source.name};
}
