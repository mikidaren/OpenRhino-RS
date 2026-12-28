import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {isExactJsonCommandDraft} from "../rhino/commandInputSanitize";

/** All primary primitives now map to native exact Rust geometry. */
const unsupportedExactPrimitives = new Set<string>([]);
/** No-source edit/conversion commands must not manufacture demonstration geometry. */
const needsExistingGeometry = new Set([
  "Move","Copy","Rotate","Rotate3D","Scale","Scale1D","Scale2D","ScaleNU","Scale3D","Mirror",
  "Array","ArrayLinear","ArrayPolar","Join","JoinCurves","Trim","Trim2D","Offset","Offset2D","Extend",
  "Fillet","Fillet2D","Chamfer","Chamfer2D","Cap","Shell","FilletEdge","ChamferEdge","MoveEdge","OffsetFace","OffsetSolid",
  "Inset","ExtractSrf","MoveFace","RotateFace","OffsetSrf","ExtrudeSrf",
  "InsertControlPoint","RemoveControlPoint","CageEdit","CrvSeam","Rebuild","MatchSrf","MergeSrf","BlendCrv","ArcBlend","Match","Connect","ChangeDegree","SimplifyCrv","ProjectToCPlane",
  "TweenCurves","OffsetMultiple","Crv2View","DupEdge","DupBorder","Reverse","FitCrv","Fair","SubCrv","CurveBoolean",
  "NetworkSrf","Patch","BlendSrf","FilletSrf","Flip","Dir","UnrollSrf","ExtrudeCrvTapered","ExtrudeCrvToPoint","ExtrudeCrvAlongCrv","CreateSolid","SetPt",
  "PushPull","ExtrudeCrv","Revolve","Sweep1","Sweep2","Split","PlanarSrf","Loft","Group","Ungroup","Delete",
  "BooleanUnion","BooleanDifference","BooleanIntersection","BooleanSplit",
  "SubDRevolve","SubDLoft","OffsetSubD","ToggleSubDDisplay","Pipe","MultiPipe","QuadRemesh","SubDExtrude","ToNURBS","ToSubD","ToMesh",
]);
export function needsExactSceneGuardV2(name:string):boolean {
  return unsupportedExactPrimitives.has(name)||needsExistingGeometry.has(name);
}
export type ExactSceneGuardV2 = {
  rhino:boolean;activeOwner:boolean;eligibleBlank:boolean;view?:KernelReadProjectionV2;
};
/** Separate native authority from history/locked status: a ready r0 owner is
 * still an exact document. No selection is not the same as no geometry. */
export function exactSceneCommandRefusalV2(name:string,raw:string,s:ExactSceneGuardV2):string|undefined {
  if(!s.activeOwner&&!(s.rhino&&s.eligibleBlank))return;
  if(unsupportedExactPrimitives.has(name))return `${name}: native exact geometry is not supported yet. No geometry changed.`;
  if(!needsExistingGeometry.has(name)||isExactJsonCommandDraft(name+" "+raw))return;
  const view=s.view;
  if(s.activeOwner&&(!view||view.documentGraph?.status==="unavailable"))return `${name}: current exact document is not readable. No geometry changed.`;
  if(view&&(view.caches.length||view.curveCaches?.length||view.pointCaches?.length||view.unavailable.length||
    (view.documentGraph?.status==="ready"&&(view.documentGraph.objects.length||view.documentGraph.instances.length))))return;
  return `${name}: draw or open exact geometry first. No geometry changed.`;
}
