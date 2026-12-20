import { Euler, Matrix3, Quaternion, Vector3 } from "three";
import type { GumballTransformDelta } from "../types/blueprint";
import { exactEditV2Command, type ExactEditAuthorityV2, type ExactEditIntentV2 } from "./exactEditV2";
import type { KernelDisplayPickV2, KernelRenderCacheV2 } from "./kernelReadProjectionV2";

const xyz = (v: Vector3) => ({x:v.x,y:v.y,z:v.z});
const basisVector = (v: {x:number;y:number;z:number}) => new Vector3(v.x,v.y,v.z);
const nonzero = (v:number) => Math.abs(v) > 1e-12;

/** Convert the actual viewport affine delta (world Euler order ZYX) to a
 * single exact edit. Never interpret world coordinates as placement-local. */
export function exactGumballIntentV2(delta: GumballTransformDelta, cache: KernelRenderCacheV2): ExactEditIntentV2 | undefined {
  if (delta.copy || ![...delta.pivot,...delta.translate,...delta.rotateDeg,...delta.scale].every(Number.isFinite)) return;
  if (delta.mode === "translate") return delta.translate.some(nonzero)
    ? {kind:"move",worldDisplacement:xyz(new Vector3(...delta.translate))} : undefined;
  const pivot = new Vector3(...delta.pivot);
  if (delta.mode === "rotate") {
    const [x,y,z] = delta.rotateDeg.map(d => d*Math.PI/180);
    const q = new Quaternion().setFromEuler(new Euler(x,y,z,"ZYX")).normalize();
    if (q.w < 0) q.set(-q.x,-q.y,-q.z,-q.w);
    const norm = Math.hypot(q.x,q.y,q.z);
    if (!nonzero(norm)) return;
    return {kind:"rotate",worldAxis:{x:q.x/norm,y:q.y/norm,z:q.z/norm},worldPivot:xyz(pivot),radians:2*Math.atan2(norm,q.w)};
  }
  const {x_axis,y_axis,normal,origin} = cache.placement;
  const axes = [x_axis,y_axis,normal].map(basisVector);
  const [x,y,z] = delta.scale;
  const m = delta.scaleMatrix ?? [x,0,0,0,y,0,0,0,z];
  if (m.length !== 9 || !m.every(Number.isFinite)) return;
  const world = new Matrix3().set(m[0],m[1],m[2],m[3],m[4],m[5],m[6],m[7],m[8]);
  const images = axes.map(v => v.clone().applyMatrix3(world));
  const tolerance = 1e-10 * Math.max(1,...m.map(Math.abs));
  // A shear in placement coordinates cannot be encoded as exact Scale3D.
  if (images.some((v,i) => axes.some((a,j) => i!==j && Math.abs(v.dot(a))>tolerance))) return;
  const [fx,fy,fz] = axes.map((v,i) => v.dot(images[i]));
  if (![fx,fy,fz].every(f => Number.isFinite(f) && f > 0) || ![fx,fy,fz].some(f => nonzero(f-1))) return;
  const relative = pivot.sub(basisVector(origin));
  return {kind:"scale3d",localPivot:{x:relative.dot(axes[0]),y:relative.dot(axes[1]),z:relative.dot(axes[2])},
    factors:{x:fx,y:fy,z:fz}};
}

type Ready = Extract<ReturnType<typeof exactEditV2Command>,{kind:"ready"}>;
/** Start captures pointer-down authority. Only the first valid pointer-up can
 * dispatch, and only while the same selection and document are still live. */
export function beginExactGumballV2(pick: KernelDisplayPickV2, cache: KernelRenderCacheV2,
    read: () => ExactEditAuthorityV2 | undefined, commit:(command:Ready["command"])=>void,
    reject:()=>void) {
  if (!read() || cache.bodyId!==pick.bodyId) return;
  let finished = false;
  return (delta:GumballTransformDelta) => {
    if (finished) return false;
    finished = true;
    const authority = read();
    if (!authority) return false;
    const intent = exactGumballIntentV2(delta,cache);
    const prepared = intent && exactEditV2Command(intent,{documentId:pick.documentId,revision:pick.revision,
      targets:[{kind:"body",bodyId:pick.bodyId}]},authority);
    if (prepared?.kind !== "ready") {reject();return false;}
    commit(prepared.command);
    return true;
  };
}
