import type { SubObjectSelection, TriMeshData } from "../../types/blueprint";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { addPt, dotPt, lengthPt, normalizePt, scalePt, subPt, toVec3, type Pt } from "./math";
import { extrudeCurveMesh } from "./meshBuilders";
import { projectPlanarRing } from "./planarRing";
import { triangleMetrics } from "./triangleMetrics";

type PrismProof={axis:Pt;height:number;half:number;wallTriangles:number;pairs:number;tolerance:number;origin:Pt};
const equal=(p:Pt,q:Pt)=>p.every((v,i)=>v===q[i]);

/** The builder emits 4 wire points and 6 wall vertices per profile edge,
 * followed by paired bottom/top cap triangles. Replay the entire geometry
 * (not the world box) in local coordinates, then edit the original points. */
function provePrism(mesh:TriMeshData,n:number):PrismProof|null {
  const {positions,edges}=mesh;
  if (n<3 || n>2048 || edges.length<4*n || edges.length>6*n) return null;
  const base:Pt[]=[], top:Pt[]=[];
  for(let i=0;i<n;i++){
    const j=(i+1)%n;
    if (!equal(edges[4*i+1],edges[4*j]) || !equal(edges[4*i+3],edges[4*j+2])) return null;
    base.push(edges[4*i]);top.push(edges[4*i+2]);
  }
  const domain=projectPlanarRing(base,base.map((_,i)=>i));
  if (!domain.ok) return null;
  const translation=subPt(top[0],base[0]), along=dotPt(translation,domain.z), height=Math.abs(along);
  const axis=scalePt(domain.z,Math.sign(along));
  let worldExtent=0;
  for (const p of [...base,...top]) for (const v of p) worldExtent=Math.max(worldExtent,Math.abs(v));
  // Allow only rigid/affine roundoff, relative to local profile scale and a
  // few world-coordinate ulps. Refuse badly conditioned or nearly zero depth.
  const tolerance=Math.max(domain.scale*1e-10,worldExtent*Number.EPSILON*4);
  if (!(Number.isFinite(height) && height>tolerance*1e5 && domain.scale>tolerance*1e5)) return null;
  const local=base.map(p=>subPt(p,domain.origin));
  const replay=extrudeCurveMesh({kind:"Polyline",closed:true,points:local.map(toVec3)},toVec3(translation),true);
  if (positions.length!==replay.positions.length ||
      !positions.every((p,i)=>lengthPt(subPt(subPt(p,domain.origin),replay.positions[i]))<=tolerance)) return null;
  const capSide=(p:Pt)=>Math.abs(dotPt(subPt(p,domain.origin),axis)-height/2);
  if (edges.some(p=>!(Math.abs(capSide(p)-height/2)<=tolerance))) return null;
  return {axis,height,half:height/2,wallTriangles:2*n,pairs:(positions.length-6*n)/6,tolerance,origin:domain.origin};
}

/** Certify native closed extrusions in any orientation, including oblique
 * extrusion. A parallel cap motion changes perpendicular depth, not the rim
 * or topology. No coordinate welding and no generic-surface rebuild. */
export function preparePushPullPrism(mesh:TriMeshData,sub:SubObjectSelection):((distance:number)=>TriMeshData)|null {
  const {positions,indices,edges}=mesh;
  if (sub.kind!=="face" || sub.controlComponent || positions.length<24 ||
      positions.length%12 || positions.length>12*2048 || indices.length!==positions.length ||
      indices.some((v,i)=>v!==i)) return null;
  // Cheap native counts before testing the shell. The count differs between
  // a fan cap and an ear-clipped cap.
  const n=positions.length/12;
  const proof=provePrism(mesh,n) ?? provePrism(mesh,n+1);
  if (!proof) return null;
  const {axis,height,half,wallTriangles,pairs,tolerance,origin}=proof;
  const alignment=dotPt(axis,sub.normal);
  if (!(Math.abs(alignment)>=1-1e-8) || !hasClosedTriangleShell(mesh)) return null;
  const onTop=alignment>0;
  const selected=new Set(sub.triangleIndices);
  if (sub.meshId!==mesh.id || sub.triangleIndices.length!==pairs || selected.size!==pairs ||
      [...selected].some(i=>!Number.isInteger(i) || i<wallTriangles || i>=positions.length/3 ||
        ((i-wallTriangles)%2===1)!==onTop)) {
    throw Error("Select one complete extrusion cap again.");
  }
  const initial=triangleMetrics(positions,indices).signedVolume;
  if (!(initial>0 && Number.isFinite(initial))) return null;
  const outward=onTop ? axis : scalePt(axis,-1);
  return (distance)=>{
    const thickness=height+distance;
    if (!Number.isFinite(distance) || !Number.isFinite(thickness) || thickness<=Math.max(height*1e-12,tolerance*1e5)) {
      throw Error("Choose a shorter distance that stays clear of the opposite cap.");
    }
    const displacement=scalePt(outward,distance);
    const move=(p:Pt):Pt=>((dotPt(subPt(p,origin),axis)>half)===onTop ? addPt(p,displacement) : [...p]);
    // Parallel depth scaling about the fixed cap changes angled wall normals.
    // Its inverse transpose preserves both planar lids and normal extrusions.
    const factor=distance/thickness;
    const normals=mesh.normals.map(normal=>{
      const component=dotPt(normal,axis);
      if (Math.abs(component)<=1e-14 || Math.abs(Math.abs(component)-1)<=1e-14) return normal;
      return normalizePt(subPt(normal,scalePt(axis,factor*component)),normal);
    });
    const next={...mesh,positions:positions.map(move),edges:edges.map(move),normals};
    const actual=triangleMetrics(next.positions,indices).signedVolume;
    const expected=initial*(thickness/height);
    if (!hasClosedTriangleShell(next) || !(actual>0 && Number.isFinite(expected) &&
        Math.abs(actual-expected)<=expected*5e-6) || next.positions.every((p,i)=>equal(p,positions[i]))) {
      throw Error("The extrusion would collapse or the distance is not representable.");
    }
    return next;
  };
}
