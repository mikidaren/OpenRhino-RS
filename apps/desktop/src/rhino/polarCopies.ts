import { polarMatrix } from "./polarAxis";
import { affinePointTransform } from "../core/geometry/meshPlacement";
import { cloneCurve, toPt, toVec3, type Pt } from "../core/geometry/math";
import type { CurveData } from "../types/blueprint";
import { polarCopyAngles } from "./arrayPolarInput";

export type PolarTransform = {rotateDeg:Pt; pivot:Pt} | {scaleMatrix:number[]; pivot:Pt};
export function polarTransforms(pivot:Pt,count:number,angle:number,budget=count-1,normal?:Pt):PolarTransform[] {
  if (!pivot.every(Number.isFinite)) return [];
  return polarCopyAngles(count,angle,budget).map((degrees):PolarTransform=>normal
    ? {pivot,scaleMatrix:polarMatrix(normal,degrees)} : {pivot,rotateDeg:[0,0,degrees]});
}

export function polarCurve(source:CurveData,transform:PolarTransform):CurveData {
  const apply=affinePointTransform(transform);
  const copy=cloneCurve(source);
  copy.points=source.points.map(p=>toVec3(apply(toPt(p))));
  return copy;
}
