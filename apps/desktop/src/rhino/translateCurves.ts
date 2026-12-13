import type { CurveData } from "../types/blueprint";

export function includesCurveTargets(name: string) {
  return name === "ArrayPolar" || name === "Scale1D" || name === "Move" || name === "Copy";
}

export function translateCurve(curve: CurveData, [dx,dy,dz]: [number,number,number]): CurveData {
  return {...curve, points:curve.points.map(p => ({...p,x:p.x+dx,y:p.y+dy,z:p.z+dz}))};
}

/** Continuous Copy keeps its original target IDs, not the last drop's selection. */
export function translateCurves(
  scene: CurveData[], targets: ReadonlySet<string>, delta: [number,number,number],
  locked: readonly string[], hidden: readonly string[], newId?: () => string,
) {
  const sceneCurves = scene.slice();
  const selectedCurveIds: string[] = [];
  scene.forEach((curve,i) => {
    const id = curve.id;
    if (!id || !targets.has(id) || locked.includes(id) || hidden.includes(id)) return;
    const moved = translateCurve(curve,delta);
    if (newId) {
      moved.id = newId();
      moved.name = (curve.name || curve.kind) + "_Copy";
      sceneCurves.push(moved);
    } else sceneCurves[i] = moved;
    selectedCurveIds.push(moved.id!);
  });
  return {sceneCurves,selectedCurveIds};
}
