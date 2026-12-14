import type { SubDCage } from "./subd";
import type { TriMeshData } from "../../types/blueprint";

// Same absolute model-metre tolerance as boundaryCurtain's head-gap check.
// Strict JSON retains doubles. No pixel/float32 or scene-size tolerance.
const EPS = 1e-9;
export type Cache = {meshId:string; mesh?:Pick<TriMeshData,"id"|"positions">; zh:boolean};

/** A smooth SubD mesh stores its evaluated vertices in order (unlike flat
 * triangle soup). Check only the descendants already traced for this source
 * in seamCurves; never subdivide a second time or scan unrelated objects. */
export function assertSubDTraceCache(
  cage: Pick<SubDCage,"smooth"|"faces">, cache:Cache,
  paths: Iterable<readonly number[]>, resolved:SubDCage["vertices"],
): void {
  const {mesh,meshId,zh}=cache;
  const fail=():never=>{
    throw Error(zh
      ? "细分显示与当前计算不一致，已停止提取。请选中该对象执行 RefreshSubD，检查形体后再提取。旧快照不会联动。"
      : "SubD display differs from evaluated edges. Select that object, run RefreshSubD, inspect it and retry. Existing snapshots are not linked.");
  };
  if(!mesh || mesh.id!==meshId) return fail();
  const check=(id:number, slot:number)=>{
    const p=resolved[id], q=mesh.positions[slot];
    if(!p || !q || !(Math.hypot(p[0]-q[0],p[1]-q[1],p[2]-q[2])<=EPS)) fail();
  };
  if(cage.smooth){
    // Level zero also stores one display vertex per evaluated control.
    if(mesh.positions.length!==resolved.length) return fail();
    for(const path of paths) for(const id of path) check(id,id);
    return;
  }

  // Mirror subdCageToMesh's flat triangle fan. A corner can occur in
  // multiple triangles; every occurrence on the requested trace must agree.
  const wanted=new Set<number>();
  for(const path of paths) for(const id of path) wanted.add(id);
  let slot=0;
  for(const face of cage.faces) {
    for(let i=1;i+1<face.length;i++){
      if(wanted.has(face[0])) check(face[0],slot);
      if(wanted.has(face[i])) check(face[i],slot+1);
      if(wanted.has(face[i+1])) check(face[i+1],slot+2);
      slot+=3;
    }
  }
  if(mesh.positions.length!==slot) fail();
}
