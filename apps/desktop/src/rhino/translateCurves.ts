import { polarCurve } from "./polarCopies";
import { transformCurveLocal } from "./arch";
import type { CurveData } from "../types/blueprint";

export function includesCurveTargets(name: string) {
  return name === "ArrayLinear" || name === "ArrayPolar" || name === "Scale2D" || name === "Mirror" || name === "Rotate" || name === "Rotate3D" || name === "Scale" || name === "Scale1D" || name === "Move" || name === "Copy";
}

export function translateCurve(curve: CurveData, [dx,dy,dz]: [number,number,number]): CurveData {
  return {...curve, points:curve.points.map(p => ({...p,x:p.x+dx,y:p.y+dy,z:p.z+dz}))};
}

/** Continuous Copy keeps its original target IDs, not the last drop's selection. */
export function translateCurves(
  scene: CurveData[], targets: ReadonlySet<string>, delta: [number,number,number],
  locked: readonly string[], hidden: readonly string[], newId?: () => string,
) {
  return editCurves(scene,targets,c => translateCurve(c,delta),locked,hidden,newId);
}

type Point = [number,number,number];

export function unsupportedScale2D(curves: CurveData[], ids: ReadonlySet<string>) {
  return curves.some(c => c.id && ids.has(c.id) && c.kind !== "Line" && c.kind !== "Polyline");
}

export function scaleCurve(curve: CurveData, pivot: Point, factor: number, xyOnly = false): CurveData {
  return {...curve, points: transformCurveLocal(curve,{pivot,scale:[factor,factor,xyOnly ? 1 : factor]}).points};
}

export function scaleCurves(
  scene: CurveData[], targets: ReadonlySet<string>, pivot: Point, factor: number,
  locked: readonly string[], hidden: readonly string[], newId?: () => string, xyOnly = false,
) {
  return editCurves(scene,targets,c => scaleCurve(c,pivot,factor,xyOnly),locked,hidden,newId);
}

export function rotateCurve(curve: CurveData, pivot: Point, degrees: number): CurveData {
  const rotated = polarCurve(curve,{pivot,rotateDeg:[0,0,degrees]});
  return {...curve,points:rotated.points};
}

export function rotateCurves(
  scene: CurveData[], targets: ReadonlySet<string>, pivot: Point, degrees: number,
  locked: readonly string[], hidden: readonly string[], newId?: () => string,
) {
  return editCurves(scene,targets,c => rotateCurve(c,pivot,degrees),locked,hidden,newId);
}

export function mirrorCurve(curve: CurveData, pivot: Point, mirrorNormal: Point): CurveData {
  return {...curve,points:transformCurveLocal(curve,{pivot,mirrorNormal}).points};
}

export function mirrorCurves(
  scene: CurveData[], targets: ReadonlySet<string>, pivot: Point, mirrorNormal: Point,
  locked: readonly string[], hidden: readonly string[], newId?: () => string,
) {
  return editCurves(scene,targets,c => mirrorCurve(c,pivot,mirrorNormal),locked,hidden,newId);
}

export function editCurves(
  scene: CurveData[], targets: ReadonlySet<string>, edit: (curve: CurveData) => CurveData,
  locked: readonly string[], hidden: readonly string[], newId?: () => string,
) {
  const sceneCurves = scene.slice();
  const selectedCurveIds: string[] = [];
  scene.forEach((curve,i) => {
    const id = curve.id;
    if (!id || !targets.has(id) || locked.includes(id) || hidden.includes(id)) return;
    const moved = edit(curve);
    if (newId) {
      moved.id = newId();
      moved.name = (curve.name || curve.kind) + "_Copy";
      sceneCurves.push(moved);
    } else sceneCurves[i] = moved;
    selectedCurveIds.push(moved.id!);
  });
  return {sceneCurves,selectedCurveIds};
}
