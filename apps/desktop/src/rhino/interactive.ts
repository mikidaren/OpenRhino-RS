import {exactAlignPreviewGuideV2} from "./exactAlignPreviewGuideV2";
import {orientedBoxBase,boxOffset,orientedBoxPick} from "./orientedBoxGesture";
import { polarMatrix } from "./polarAxis";
import { cplaneZAxis, cplanePointToWorld, crossPt, normalizeCPlane, sameCPlane, WORLD_TOP_CPLANE, type CPlaneState } from "../viewport/cplane";
import { scaledOrientation } from "./scale1dNormals";
import { cellOffsets, cellSpacings, finishCell, pickCell, textCell, type UnitCell } from "./unitCell";
import { mirrorCurve, rotateCurve, scaleCurve, translateCurve, unsupportedScale2D } from "./translateCurves";
import { changeChamfer, finishChamfer, previewChamfer, type ChamferEdit } from "./chamferCommand";
import { changeFillet, finishFillet, previewFillet, type FilletEdit } from "./filletCommand";
import { polarCurve, polarTransforms } from "./polarCopies";
import { linearArrayCount, linearArrayStep, linearPreviewFits } from "./linearArrayInteraction";
import { exactPolarAngleStep, exactPolarQuarterTurn, polarInput, validPolarAngle, validPolarCount } from "./arrayPolarInput";
// Authentic Rhino 3D point-picking interactive command state machine.
import {textPlacementContent,type TextAnnotationContent} from "../viewport/textAnnotation";
import type { CurveData, InteractivePreview, InteractiveSessionState, PickConstraint, RhinoUnitSystem, TriMeshData, Vec3 } from "../types/blueprint";
import { createCurvePrimitive, createPrimitiveMesh, extrudeCurveLocal, transformMeshLocal } from "../api/bridge";
import { extrusionOffset } from "./extrusionDistance";
import { arcPointOnPlane, centerArcOnPlane, readCenterArcDirection } from "./centerArc";
import { formatMeasurement, parseModelLength } from "../core/measurement";
import { canonicalMillimetrePoint, isBoundedMillimetre, millimetreBoxBounds, millimetreBoxOpposite,
  millimetresToMetres, parseWholeMillimetrePair, parseWholeMillimetres } from "../core/architecturalMillimetres";
import { distanceReport } from "./distanceExplicit";
import {DEFAULT_DIMENSION_STYLE,dimensionDirection,makeDimensionChain,dimensionChainLayout,repositionDimensionChain,type DimensionChainGeometry} from "../viewport/dimensionStyle";
import type { SceneLightKind } from "../viewport/lights";
import type { ExactPrimitiveFrameV2, ExactPrimitiveIntentV2 } from "../app/exactPrimitiveV2";

type Pt = [number, number, number];

export const INTERACTIVE_VIEWPORT_COMMANDS: ReadonlySet<string> = new Set([
  "Rectangle", "Box", "Circle", "Cylinder", "Sphere", "Cone", "Torus", "Plane", "Line", "Polyline",
  "InterpCrv", "Arc", "ArcCenter", "Pie", "Polygon", "Move", "Copy", "Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "Mirror", "ExtrudeCrv", "Distance", "Angle",
  "ArrayLinear", "ArrayPolar", "Array", "Block", "Insert",
  "Dot", "Text", "Leader", "Dim", "DimAligned", "DimContinue", "PointLight", "Spotlight", "DirectionalLight", "LinearLight", "RectangularLight",
]);
const CANON = new Map([...INTERACTIVE_VIEWPORT_COMMANDS].map((n) => [n.toLowerCase(), n]));
function canonical(name: string): string { return CANON.get(name.trim().toLowerCase()) ?? name.trim(); }
export function isInteractiveViewportCommand(commandName: string): boolean {
  return /^(fillet|chamfer)$/i.test(commandName) || CANON.has(commandName.trim().toLowerCase());
}

export interface SessionStepOutcome {
  status: "continue" | "commit" | "cancel";
  session: InteractiveSessionState | null;
  newMeshes?: TriMeshData[];
  newCurves?: CurveData[];
  acceptCellSelection?: boolean;
  exactPrimitiveV2?: { intent: ExactPrimitiveIntentV2; frame: ExactPrimitiveFrameV2 };
  cellEdit?: { cell:UnitCell; offsets:Pt[]; worldSteps:[Pt,Pt,Pt] };
  fillet?: FilletEdit;
  chamfer?: ChamferEdit;
  transformAction?: {
    kind: "move" | "copy" | "rotate" | "scale" | "scale1d" | "scale2d" | "mirror" | "array_linear" | "array_polar" | "array_rect";
    targetIds: string[];
    translate?: [number, number, number];
    rotateDegZ?: number;
    /** Unit axis vector for 3D arbitrary-axis rotation (Rotate3D). */
    rotateAxis?: [number, number, number];
    polarNormal?: Pt;
    scaleFactor?: number;
    /** Unrounded arguments for the native exact scale-reference command. */
    scaleReferenceLengths?: [number,number];
    /** Unit direction vector for a true arbitrary-axis 1D scale. */
    scaleAxis?: [number, number, number];
    /** True when the transform ran with the Copy=Yes option. */
    copy?: boolean;
    pivot?: [number, number, number];
    mirrorOrigin?: [number, number, number];
    mirrorNormal?: [number, number, number];
    arrayCount?: number;
    arrayVector?: [number, number, number];
    arrayCounts?: [number, number, number];
    arraySpacing?: [number, number, number];
  };
  editDot?: { id: string; text: string };
  blockAction?: {name:"Block"|"Insert"; options:Record<string,string>; point:Pt; ids:string[]};
  createAction?: {
    kind: "dot" | "text" | "leader" | "dim" | "dim_aligned" | "dim_chain" | "point_light" | "spotlight" | "directional_light" | "linear_light" | "rectangular_light";
    light?: LightPlacement;
    points: [number, number, number][];
    text?: string;
    dimensionGeometry?:DimensionChainGeometry;
    editDimensionId?:string;
    textContent?:TextAnnotationContent;
  };
  logMessage?: string;
}

const copyPt = (p: Pt): Pt => [p[0], p[1], p[2]];
const placedTextContent = (s:InteractiveSessionState) => s.textAnnotationContent && {...s.textAnnotationContent,value:s.options.Text??s.textAnnotationContent.value};
const dotText = (s: InteractiveSessionState) => optVal(s.options, ["Text"])?.trim() || undefined;
function placeDot(point: Pt, text: string): SessionStepOutcome {
  return commitOut({createAction:{kind:"dot",points:[copyPt(point)],text},
    logMessage:`Dot: ${text} (${point.map(n => fmt2(n)).join(", ")})`});
}
export function startDotLabelEdit(id: string): InteractiveSessionState {
  return withDerived({...startInteractiveSession("Dot", {}, []), editDotId:id});
}
export function startDimensionBaselineEdit(id:string,geometry:DimensionChainGeometry,style:InteractiveSessionState["dimensionStyle"]):InteractiveSessionState {
  return withDerived({...startInteractiveSession("DimContinue",{},[]),pickedPoints:geometry.points.map(p=>[p.x,p.y,p.z]),dimensionChainPlacing:true,dimensionEdit:{id,geometry},dimensionStyle:style});
}
const vec = (p: Pt): Vec3 => ({ x: p[0], y: p[1], z: p[2] });
const sub = (a: Pt, b: Pt): Pt => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const add = (a: Pt, b: Pt): Pt => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const dist = (a: Pt, b: Pt): number => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
export const validRhinoLineLength = (length: number): boolean => Number.isFinite(length) && length > 1e-12;
const distXY = (a: Pt, b: Pt): number => Math.hypot(a[0] - b[0], a[1] - b[1]);
const dot = (a: Pt, b: Pt): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const fmt = (n: number): string => (Number.isFinite(n) ? n.toFixed(1) : "0.0");
const fmt2 = (n: number): string => (Number.isFinite(n) ? n.toFixed(2) : "0.00");
const angleDeg = (d: Pt): number => (Math.atan2(d[1], d[0]) * 180) / Math.PI;
function angleLineDirection(from: Pt, to: Pt): Pt | null {
  const [x, y, z] = sub(to, from);
  const length = Math.hypot(x, y, z);
  return validRhinoLineLength(length) ? [x / length, y / length, z / length] : null;
}
function angleBetweenLines(a: Pt, b: Pt, c: Pt, d: Pt): number | null {
  const u = angleLineDirection(a, b), v = angleLineDirection(c, d);
  if (!u || !v) return null;
  // Normalize before multiplying, and keep the obtuse half of the 3D angle.
  return Math.atan2(Math.hypot(...cross(u, v)), dot(u, v)) * 180 / Math.PI;
}
let nextId = 1;
function newId(prefix: string): string { const id = `${prefix}-${nextId}`; nextId += 1; return id; }
function finishMesh(mesh: TriMeshData, name: string, layer: string, preview = false): TriMeshData {
  mesh.name = name;
  mesh.id = preview ? "interactive-preview" : newId(name.toLowerCase());
  if (layer) mesh.layer = layer;
  return mesh;
}
function optVal(options: Record<string, string>, keys: string[]): string | undefined {
  for (const k of keys) { const hit = Object.keys(options).find((x) => x.toLowerCase() === k.toLowerCase()); if (hit) return options[hit]; }
  return undefined;
}
function extrusionOptionMetres(s: InteractiveSessionState): number | null {
  const raw = optVal(s.options, ["Height"]);
  const height = raw === undefined ? null : parseModelLength(raw);
  return height !== null && Math.abs(height) > 1e-12 ? height : null;
}
function isYes(v: string | undefined): boolean { return ["yes", "true", "1", "on"].includes((v ?? "").trim().toLowerCase()); }
function centerYes(s: InteractiveSessionState): boolean { return isYes(optVal(s.options, ["Center"])); }
function rect3PointYes(s: InteractiveSessionState): boolean { return isYes(optVal(s.options, ["3Point"])); }
function arcThroughYes(s: InteractiveSessionState): boolean { return isYes(optVal(s.options, ["ThroughPoint"])); }
export type LightPlacement = {
  kind: SceneLightKind; position: Pt; target: Pt; width?: number; height?: number; up?: Pt;
};
export function lightPlacement(kind: SceneLightKind, points: Pt[], frame = WORLD_TOP_CPLANE): LightPlacement | null {
  if (!points.every(p=>p.every(Number.isFinite)) || !points[0]) return null;
  const a=points[0];
  if(kind==="PointLight")return {kind,position:copyPt(a),target:add(a,[0,0,-1])};
  const b=points[1]; if(!b)return null;
  const width=dist(a,b); if(!validRhinoLineLength(width))return null;
  if(kind==="Spotlight"||kind==="DirectionalLight")return {kind,position:copyPt(a),target:copyPt(b)};
  const right=normPt(sub(b,a),[1,0,0]);
  const mul=(p:Pt,n:number):Pt=>[p[0]*n,p[1]*n,p[2]*n];
  let up:Pt, height:number;
  if(kind==="RectangularLight"){
    const c=points[2];if(!c)return null;
    const perp=sub(sub(c,a),mul(right,dot(sub(c,a),right)));
    height=Math.hypot(...perp);if(!validRhinoLineLength(height))return null;
    up=normPt(perp,[0,1,0]);
  }else{
    const normal=cplaneZAxis(frame);
    const projected=sub(normal,mul(right,dot(normal,right)));
    const fallback=Math.abs(right[2])<0.9 ? [0,0,1] as Pt : [1,0,0] as Pt;
    const north=normPt(projected,normPt(sub(fallback,mul(right,dot(fallback,right))),[0,1,0]));
    up=normPt(cross(north,right),[0,1,0]);
    height=width*0.02;
  }
  const position=kind==="RectangularLight"?add(add(a,mul(right,width/2)),mul(up,height/2)):add(a,mul(right,width/2));
  const target=sub(position,normPt(cross(right,up),[0,0,1]));
  return {kind,position,target,width,height,up};
}
function rect3PointCorners(p0: Pt, p1: Pt, p2: Pt): { corners: [Pt, Pt, Pt, Pt]; w: number; d: number } | null {
  const edge = sub(p1, p0);
  const w = Math.hypot(edge[0], edge[1], edge[2]);
  if (!Number.isFinite(w) || w <= 1e-12) return null;
  const u: Pt = [edge[0] / w, edge[1] / w, edge[2] / w];
  const rel = sub(p2, p0);
  const proj = dot(rel, u);
  const perp: Pt = [rel[0] - proj * u[0], rel[1] - proj * u[1], rel[2] - proj * u[2]];
  const d = Math.hypot(perp[0], perp[1], perp[2]);
  if (!Number.isFinite(d) || d <= 1e-12) return null;
  return { corners: [copyPt(p0), copyPt(p1), add(p1, perp), add(p0, perp)], w, d };
}
const centerArcDirection=(s:InteractiveSessionState)=>readCenterArcDirection(optVal(s.options,["Direction"]))??"CCW";
const COPY_TRANSFORM_COMMANDS: readonly string[] = ["Move", "Scale1D", "Scale2D", "Scale", "Rotate", "Rotate3D", "Mirror"];
function copyYes(s: InteractiveSessionState): boolean { return isYes(optVal(s.options, ["Copy"])); }

function uniformScaleOutcome(s: InteractiveSessionState, pivot: Pt, factor: number, reference?:[number,number]): SessionStepOutcome {
  return commitOut({
    transformAction: { kind: "scale", targetIds: [...s.selectedTargetIds], scaleFactor: factor, pivot: copyPt(pivot), copy: copyYes(s),
      ...(s.exactGhostMesh&&reference?{scaleReferenceLengths:reference}:{}) },
    logMessage: `Scale: ×${fmt2(factor)} about (${fmt2(pivot[0])}, ${fmt2(pivot[1])}, ${fmt2(pivot[2])})`,
  });
}
function scale2DOutcome(s:InteractiveSessionState,pivot:Pt,factor:number,reference?:[number,number]):SessionStepOutcome {
  return commitOut({transformAction:{kind:"scale2d",targetIds:[...s.selectedTargetIds],pivot:copyPt(pivot),
    scaleFactor:factor,copy:copyYes(s),...(s.exactGhostMesh&&reference?{scaleReferenceLengths:reference}:{})},
    logMessage:`Scale2D: ×${fmt2(factor)} about (${fmt2(pivot[0])}, ${fmt2(pivot[1])}, ${fmt2(pivot[2])})`});
}

function scale1D(base: Pt, reference: Pt, target: Pt, factor: string | undefined) {
  const length = dist(base, reference);
  if (length < 1e-12) return null;
  const u = normPt(sub(reference, base), [1, 0, 0]);
  // Project onto the 1D scale axis (Rhino Scale1D behavior): snapping to an
  // off-axis corner keeps the axial component instead of inflating L1 by 3D distance.
  const projected = factor === undefined ? dot(sub(target, base), u) : Number(factor) * length;
  const f = factor === undefined ? projected / length : Number(factor);
  if (!Number.isFinite(f)) return null;
  const end = scalePointAlongAxis(reference, base, u, f);
  return {
    u,
    f,
    end,
    refLen: length,
    targetLen: projected,
    label: Math.abs(f) < 0.01 && f !== 0 ? String(+f.toPrecision(5)) : fmt2(f),
  };
}
function sidesOf(s: InteractiveSessionState): number {
  const raw = optVal(s.options, ["NumSides", "Sides"]);
  const n = raw ? Math.round(Number.parseFloat(raw)) : 6;
  return Number.isFinite(n) ? Math.min(128, Math.max(3, n)) : 6;
}
function arrayPolarCount(s: InteractiveSessionState): number {
  const count = Number(optVal(s.options, ["Items", "Count"]));
  return validPolarCount(count) ? count : 6;
}
function arrayPolarAngle(s: InteractiveSessionState): number {
  const angle = Number(optVal(s.options, ["Angle"]));
  return validPolarAngle(angle) ? angle : 360;
}
function exactPolarPreview(s:InteractiveSessionState,angle:number):SessionStepOutcome {
  const count=arrayPolarCount(s),axis=s.polarNormal??[];
  if(!exactPolarQuarterTurn(count,angle,axis)){
    if(!s.exactArray?.stage)return continueOut(s,{logMessage:"ArrayPolar: non-quarter turns require an exact array command."});
    if(!exactPolarAngleStep(count,angle,axis))return continueOut(s,{logMessage:"ArrayPolar: native angle stations must be finite and distinct within one open turn."});
  }
  return continueOut({...s,stepIndex:3,options:{...s.options,Angle:String(angle)}});
}
const SELECTING_COMMANDS: readonly string[] = ["Move", "Copy", "Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "Mirror", "ArrayLinear", "ArrayPolar", "Array"];
function cloneSession(s: PrimitivePickerSession, picked?: Pt[]): PrimitivePickerSession {
  const next={ ...s, options: { ...s.options }, pickedPoints: (picked ?? s.pickedPoints).map(copyPt), selectedTargetIds: [...s.selectedTargetIds] };
  if(next.pickedPoints.length<2)delete next.exactBoxMillimetres;
  return next;
}
function derive(s: InteractiveSessionState): Pick<InteractiveSessionState, "stepIndex" | "prompt" | "pickConstraint" | "canFinishWithEnter"> {
  const cmd = canonical(s.commandName); const n = s.pickedPoints.length; const cen = centerYes(s);
  const cplane = (): PickConstraint => ({ kind: "cplane" });
  const P = (stepIndex: number, prompt: string, pickConstraint: PickConstraint = cplane(), canFinishWithEnter = false) =>
    ({ stepIndex, prompt, pickConstraint, canFinishWithEnter });
  if (isYes(s.options.__selecting)) {
    if (s.cellPostSelect) return P(0, "Select objects for Array ("+s.selectedTargetIds.length+
      " selected; Shift+click add, Ctrl+click remove). Enter when ready.", cplane(), true);
    const base = derive({ ...s, options: { ...s.options, __selecting: "No" } });
    return P(base.stepIndex, `Select objects for ${cmd} (Shift+click add, Ctrl+click remove), press Enter/Space when done: ${base.prompt}`, cplane(), true);
  }
  switch (cmd) {
    case "Block": return P(1,"Pick the block insertion base point (optional Name=):");
    case "Insert": return !s.options.Name ? P(0,"Enter the name of an existing block:")
      : n===0 ? P(1,"Pick the insertion point:") : !s.options.Scale ? P(2,"Enter the scale (Enter = 1):",cplane(),true)
      : P(3,"Enter rotation in degrees (Enter = 0):",cplane(),true);
    case "ComponentInsert": return P(0,"Pick the insertion point for this component:");
    case "Rectangle":
      if (rect3PointYes(s)) {
        return P(Math.min(n, 2), ["Start of edge:", "End of edge or length:", "Width point or width:"][Math.min(n, 2)] as string, cplane(), n === 0);
      }
      return n === 0 ? P(0, cen ? "Center point of rectangle:" : "First corner of rectangle:", cplane(), true) : P(1, cen ? "Other corner of rectangle:" : "Other corner or length:");
    case "Box":
      if (n === 0) return P(0, cen ? "Center point of base:" : "First corner of base:", cplane(), !exactPrimitiveOwner(s));
      if (n === 1) return s.options.__boxLength
        ? P(1, "Width of base (Enter for square):", cplane(), true)
        : P(1, cen ? "Other corner of base:" : "Other corner of base or length:");
      return P(2, "Height:", { kind: "height", basePoint: copyPt(s.pickedPoints[1] as Pt) }, true);
    case "Circle": return n === 0 ? P(0, "Center of circle:", cplane(), true) : P(1, "Radius point or radius:");
    case "Sphere": return n === 0 ? P(0, "Center of sphere:", cplane(), true) : P(1, "Radius point or radius:");
    case "Torus": return n === 0 ? P(0, "Center of torus:", cplane(), true) : P(1, "Major radius point or radius:");
    case "Cylinder":
      if (n === 0) return P(0, "Center of base of cylinder:", cplane(), true);
      if (n === 1) return P(1, "Radius point or radius:");
      return P(2, "Height:", { kind: "height", basePoint: copyPt(s.pickedPoints[0] as Pt) });
    case "Cone":
      if (n === 0) return P(0, "Center of base of cone:", cplane(), true);
      if (n === 1) return P(1, "Radius point or radius:");
      return P(2, "Height:", { kind: "height", basePoint: copyPt(s.pickedPoints[0] as Pt) });
    case "Plane": return n === 0 ? P(0, cen ? "Center point of plane:" : "First corner of plane:", cplane(), true) : P(1, cen ? "Other corner of plane:" : "Other corner of plane or length:");
    case "Line": return s.sketchPencil
      ? n === 0 ? P(0, "SuperLine: pick a start point.") : P(1, "SuperLine: pick an endpoint.")
      : n === 0 ? P(0, "Start point of line:") : P(1, "End point of line:");
    case "Polyline": return s.facePlane
      ? P(n, n ? "OnFace · Next point (Close):" : "OnFace · Start point on selected face:", cplane(), n >= 2)
      : P(n, n === 0 ? "Start point of polyline:" : "Next point of polyline:", cplane(), n >= 2);
    case "InterpCrv": return P(n, n === 0 ? "Start point of curve:" : "Next point of curve:", cplane(), n >= 2);
    case "ArcCenter":
      return P(Math.min(n,2),["Center of arc:","Arc start point:","Arc end direction:"][Math.min(n,2)]!);
    case "Pie":
      return P(Math.min(n,2),["Center of pie:","Pie start point:","Pie end direction:"][Math.min(n,2)]!);
    case "Arc":
      if (cen) return P(Math.min(n, 2), ["Center point of arc:", "Start point of arc:", "End point of arc:"][Math.min(n, 2)] as string);
      if (arcThroughYes(s)) return P(Math.min(n, 2), ["Start point of arc:", "Point on arc:", "End point of arc:"][Math.min(n, 2)] as string);
      return P(Math.min(n, 2), ["Start point of arc:", "End point of arc:", "Point on arc:"][Math.min(n, 2)] as string);
    case "Polygon": return n === 0 ? P(0, "Center point of polygon:") : P(1, "Vertex point or radius:");
    case "Move": return n === 0 ? P(0, "Point to move from:") : P(1, "Point to move to:");
    case "Copy": return n === 0 ? P(0, "Point to move from:") : P(1, "Point to move to:", cplane(), n >= 2);
    case "Rotate":
      if (n === 0) return P(0, "Center of rotation:");
      if (n === 1) return P(1, "Angle or first reference point:");
      return P(2, "Second reference point:");
    case "Rotate3D":
      if (n === 0) return P(0, "Start of rotation axis:");
      if (n === 1) return P(1, "End of rotation axis:");
      if (n === 2) return P(2, "Angle or first reference point:");
      return P(3, "Second reference point:");
    case "Scale":
      if (n === 0) return P(0, "Base point (origin of scale):");
      if (n === 1) return P(1, "Scale factor or first reference point:");
      return P(2, s.scaleLengthMode === "factor" ? "Second reference point:" : "Second reference point or target length:");
    case "Scale1D":
      if (n === 0) return P(0, "Base point (origin of 1D scale):");
      if (s.options.__scaleFactor !== undefined) return P(1, "Pick direction for factor ×" + s.options.__scaleFactor + ":");
      if (n === 1) return P(1, "First reference point (point to stretch) or scale factor:");
      return P(2, "Second reference point (target point) or target length:");
    case "Scale2D":
      if (n === 0) return P(0, s.viewportPointFrame ? "Base point (construction plane scale):" : "Base point (world XY scale; Z unchanged):");
      if (n === 1) return P(1, "Enter one scale factor or pick the first reference point:");
      return P(2, s.viewportPointFrame ? "Second reference point or target length:" : "Second reference point:");
    case "Mirror": return n === 0 ? P(0, "Mirror plane origin point:") : P(1, "Second point on mirror plane:");
    case "ExtrudeCrv": {
      const src = s.sourceCurve?.points[0];
      const basePoint: Pt = src ? [src.x, src.y, src.z] : [0, 0, 0];
      return P(0, "Extrusion distance or height:", { kind: "height", basePoint }, !!src && extrusionOptionMetres(s) !== null);
    }
    case "Distance": return n === 0 ? P(0, "Start point of distance:") : P(1, "End point of distance:");
    case "Angle":
      if (n === 0) return P(0, "Start point of first angle line:");
      if (n === 1) return P(1, "End point of first angle line:");
      if (n === 2) return P(2, "Start point of second angle line:");
      return P(3, "End point of second angle line:");
    case "ArrayLinear":
      if (!linearArrayCount(s)) return P(0, `ArrayLinear: enter total count (2–${s.exactArray?.maxItems || 1000}):`);
      if (!n) return P(1, "First reference point (array direction start):");
      if (n === 1) return P(2, "Second reference point (direction and spacing):");
      return P(3, "ArrayLinear: Enter or click to apply, Esc to cancel.", cplane(), true);
    case "ArrayPolar":
      if (s.exactArray) {
        if (!n) return P(0, `Center of polar array (Axis=${s.options.Axis ?? "CPlane"}):`);
        if (s.stepIndex < 2) return P(1, `Number of items (including original) <${arrayPolarCount(s)}>:`, cplane(), true);
        if (s.stepIndex === 2) return P(2, `Angle to fill <${arrayPolarAngle(s)}>:`, cplane(), true);
        return P(3, "ArrayPolar: Enter or click to apply, Esc to cancel.", cplane(), true);
      }
      if (n === 0) return P(0, `Center of polar array (Axis=${s.options.Axis ?? "WorldZ"}, Items=${arrayPolarCount(s)}, Angle=${arrayPolarAngle(s)}):`);
      return s.stepIndex === 2
        ? P(2, `Angle to fill <${arrayPolarAngle(s)}>:`, cplane(), true)
        : P(1, `Number of items (including original) <${arrayPolarCount(s)}> or Enter to confirm preview:`, cplane(), true);
    case "Array": return P(0, "Array: select editable objects to start rectangular counts:");
    case "Dot": return P(n > 0 || s.editDotId ? 1 : 0, s.editDotId
      ? "Enter the new Dot text:"
      : dotText(s) ? "Pick the Dot location (object snaps are available):"
        : n > 0 ? "Enter the Dot text:" : "Enter Dot text or pick its location:");
    case "Text": return P(0, placedTextContent(s) ? "Pick point to place Text:" : "Pick point to place Text (type Text=... or click point):");
    case "Leader": return n === 0 ? P(0, "Leader arrowhead point:") : P(1, "Leader landing point:");
    case "DimContinue":
      return s.dimensionChainPlacing?P(n,"Pick the common dimension line location:"):P(n,n<2?"Pick dimension reference point:":"Pick additional reference points, then Enter or right-click to place the chain:",cplane(),n>=2);
    case "Dim": case "DimAligned":
      if (n === 0) return P(0, "First dimension point:");
      if (n === 1) return P(1, "Second dimension point:");
      return P(2, "Dimension line location (or Enter):", cplane(), true);
    case "PointLight": return P(0, "Pick PointLight position (Z height or CPlane point):");
    case "Spotlight": case "DirectionalLight":
      return n === 0 ? P(0, "Pick light source position:") : P(1, "Pick light target point:");
    case "LinearLight": return n === 0 ? P(0, "Pick linear light start:") : P(1, "Pick linear light end:");
    case "RectangularLight": return P(n, ["Pick rectangular light first corner:", "Pick rectangular light edge end:", "Pick rectangular light width point:"][Math.min(n,2)]!);
    default: return P(0, `${cmd}:`);
  }
}
type PrimitivePickerSession = InteractiveSessionState & { exactPrimitiveOwner?: () => boolean; exactBoxMillimetres?: true };
const exactPrimitiveOwner = (s: PrimitivePickerSession) => s.exactPrimitiveOwner;
const exactPickerCommands = new Set(["Box", "Cylinder", "Sphere", "Cone"]);

function withDerived(s: InteractiveSessionState): InteractiveSessionState { return { ...s, ...derive(s) }; }
export function startInteractiveSession(
  commandName: string, options: Record<string, string>, selectedTargetIds: string[], sourceCurve?: CurveData | null,
  facePlane?: InteractiveSessionState["facePlane"], rectanglePlane?: CPlaneState, sketchPencil = false,
  ownsExactPrimitive?: () => boolean,
): InteractiveSessionState {
  const cmd = canonical(commandName);
  const merged: Record<string, string> = { ...options };
  const has = (k: string) => Object.keys(merged).some((x) => x.toLowerCase() === k.toLowerCase());
  if (["Rectangle", "Box", "Circle", "Plane"].includes(cmd) && !has("Center")) merged.Center = "No";
  if (COPY_TRANSFORM_COMMANDS.includes(cmd) && !has("Copy")) merged.Copy = "No";
  if (cmd === "Scale1D" && !has("Reference")) merged.Reference = "Point";
  if (cmd === "ArrayPolar") {
    if (!has("Items") && !has("Count")) merged.Count = "6";
    if (!has("Angle")) merged.Angle = "360";
  }
  if (cmd === "Text" && !has("Text")) merged.Text = "Label";
  if (cmd === "Leader" && !has("Text")) merged.Text = "Note";
  if (cmd === "Block" && selectedTargetIds.length === 0) merged.__selecting = "Yes";
  if (SELECTING_COMMANDS.includes(cmd) && selectedTargetIds.length === 0) merged.__selecting = "Yes";
  if (cmd === "Polygon") {
    if (!has("NumSides") && !has("Sides")) merged.NumSides = "6";
    else if (!has("NumSides")) merged.NumSides = optVal(merged, ["Sides"]) ?? "6";
    else if (!has("Sides")) merged.Sides = optVal(merged, ["NumSides"]) ?? "6";
  }
  const base: PrimitivePickerSession = {
    commandName: cmd, stepIndex: 0, prompt: "", options: merged, pickedPoints: [],
    pickConstraint: { kind: "cplane" }, canFinishWithEnter: false,
    selectedTargetIds: [...selectedTargetIds], sourceCurve: sourceCurve ?? null,
  };
  if(["LinearLight","RectangularLight"].includes(cmd))base.rectanglePlane=normalizeCPlane(rectanglePlane??WORLD_TOP_CPLANE);
  if(["Dim","DimAligned","DimContinue"].includes(cmd))base.dimensionPlane=normalizeCPlane(rectanglePlane??WORLD_TOP_CPLANE);
  if(cmd==="Text"){base.textAnnotationContent=textPlacementContent(merged);delete merged.__TextContent;}
  if (cmd === "Dot" && !dotText(base)) {
    const point = optVal(merged, ["Point"]);
    const coords = point?.split(",").map(v => v.trim() === "" ? NaN : Number(v));
    if (coords?.length === 3 && coords.every(Number.isFinite)) base.pickedPoints = [coords as Pt];
  }
  if (ownsExactPrimitive && exactPickerCommands.has(cmd)) base.exactPrimitiveOwner = ownsExactPrimitive;
  if (sketchPencil && cmd === "Line") base.sketchPencil = true;
  if (facePlane && cmd === "Polyline") base.facePlane = facePlane;
  if (cmd === "Rectangle" && rectanglePlane && !sameCPlane(rectanglePlane, WORLD_TOP_CPLANE)) {
    const {origin,xAxis,yAxis} = rectanglePlane;
    const area = Math.hypot(...crossPt(xAxis,yAxis));
    if (origin.every(Number.isFinite) && Number.isFinite(area) &&
        area >= Math.max(1e-9, Math.hypot(...xAxis) * Math.hypot(...yAxis) * 1e-12)) {
      base.rectanglePlane = normalizeCPlane(rectanglePlane);
    }
  }
  if(cmd==="ArcCenter"||cmd==="Pie"){
    const frame=rectanglePlane??WORLD_TOP_CPLANE;
    const {origin,xAxis,yAxis}=frame;
    const area=Math.hypot(...crossPt(xAxis,yAxis));
    const scale=Math.hypot(...xAxis)*Math.hypot(...yAxis);
    if(origin.every(Number.isFinite)&&Number.isFinite(area)&&area>=Math.max(1e-9,scale*1e-12))
      base.centerArcPlane=normalizeCPlane(frame);
  }
  return withDerived(base);
}
/** Cancel the incomplete Pencil stroke without leaving the tool. */
export function resetSketchPencilStroke(session: InteractiveSessionState): InteractiveSessionState {
  return withDerived(cloneSession(session, []));
}
/** Update the post-selection target list (Shift+click add, Ctrl+click remove) without mutating the original session. */
export function updateInteractiveSelection(session: InteractiveSessionState, targetIds: string[]): InteractiveSessionState {
  const next = cloneSession(session);
  next.selectedTargetIds = [...targetIds];
  return withDerived(next);
}
function rectCorners(p0: Pt, p1: Pt, cen: boolean): { corners: Pt[]; w: number; d: number; cx: number; cy: number } {
  const cx = cen ? p0[0] : (p0[0] + p1[0]) / 2;
  const cy = cen ? p0[1] : (p0[1] + p1[1]) / 2;
  const dx = cen ? Math.abs(p1[0] - p0[0]) : Math.abs(p1[0] - p0[0]) / 2;
  const dy = cen ? Math.abs(p1[1] - p0[1]) : Math.abs(p1[1] - p0[1]) / 2;
  const z = p0[2];
  return { w: dx * 2, d: dy * 2, cx, cy, corners: [[cx - dx, cy - dy, z], [cx + dx, cy - dy, z], [cx + dx, cy + dy, z], [cx - dx, cy + dy, z]] };
}
function rectCurve(p0: Pt, p1: Pt, cen: boolean): CurveData {
  const r = rectCorners(p0, p1, cen);
  if (r.w <= 1e-12 || r.d <= 1e-12) return { points: r.corners.map(vec), closed: true, kind: "Rectangle" };
  return createCurvePrimitive("rectangle", { center: [r.cx, r.cy, p0[2]], width: r.w, depth: r.d });
}
function framedRectangle(frame: CPlaneState, p0: Pt, p1: Pt, center: boolean) {
  const delta = sub(p1,p0);
  const r = rectCorners([0,0,0], [dot(delta,frame.xAxis),dot(delta,frame.yAxis),0], center);
  const plane = {...frame,origin:p0};
  const curve: CurveData = { points:r.corners.map(([u,v])=>vec(cplanePointToWorld(plane,u,v))),
    closed:true,kind:"Rectangle" };
  return {...r,curve};
}
function smoothCurve(pts: Pt[], closed: boolean, kind: CurveData["kind"]): CurveData {
  if (pts.length < 2) return { points: pts.map(vec), closed, kind };
  if (pts.length === 2) return { points: pts.map(vec), closed, kind };
  const ext = closed ? pts.map(copyPt) : [pts[0] as Pt, ...pts.map(copyPt), pts[pts.length - 1] as Pt];
  const segs = closed ? pts.length : pts.length - 1;
  const per = 10; const out: Vec3[] = [];
  const at = (i: number): Pt => {
    if (closed) { const m = pts.length; return pts[((i % m) + m) % m] as Pt; }
    return ext[Math.min(ext.length - 1, Math.max(0, i))] as Pt;
  };
  for (let s = 0; s < segs; s += 1) {
    const p0 = at(s - 1), p1 = at(s), p2 = at(s + 1), p3 = at(s + 2);
    const steps = s === 0 ? per : per;
    for (let i = (s === 0 ? 0 : 1); i <= steps; i += 1) {
      const t = i / per; const t2 = t * t; const t3 = t2 * t;
      const q: Pt = [0, 1, 2].map((a) => 0.5 * ((2 * p1[a]) + (-p0[a] + p2[a]) * t + (2 * p0[a] - 5 * p1[a] + 4 * p2[a] - p3[a]) * t2 + (-p0[a] + 3 * p1[a] - 3 * p2[a] + p3[a]) * t3)) as Pt;
      out.push(vec(q));
    }
  }
  return { points: out, closed, kind };
}
function cross(a: Pt, b: Pt): Pt { return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; }
function pointAxisPerp(origin: Pt, axisEnd: Pt, pt: Pt): Pt | null {
  const axisDir = sub(axisEnd, origin);
  const axisLen = Math.hypot(axisDir[0], axisDir[1], axisDir[2]);
  if (!Number.isFinite(axisLen) || axisLen < 1e-12) return null;
  const u: Pt = [axisDir[0] / axisLen, axisDir[1] / axisLen, axisDir[2] / axisLen];
  const d = sub(pt, origin);
  const along = dot(d, u);
  const perp: Pt = [d[0] - along * u[0], d[1] - along * u[1], d[2] - along * u[2]];
  return Math.hypot(perp[0], perp[1], perp[2]) > 1e-12 ? perp : null;
}
function axisSignedAngleDeg(origin: Pt, axisEnd: Pt, refPt: Pt, targetPt: Pt): number | null {
  const u = normPt(sub(axisEnd, origin), [0, 0, 0]);
  if (Math.hypot(u[0], u[1], u[2]) < 0.5) return null;
  const v1 = pointAxisPerp(origin, axisEnd, refPt);
  const v2 = pointAxisPerp(origin, axisEnd, targetPt);
  if (!v1 || !v2) return null;
  return (Math.atan2(dot(crossPt(v1, v2), u), dot(v1, v2)) * 180) / Math.PI;
}
function normPt(a: Pt, fb: Pt): Pt { const l = Math.hypot(a[0], a[1], a[2]); return l < 1e-12 || !Number.isFinite(l) ? fb : [a[0] / l, a[1] / l, a[2] / l]; }
function arcFromCenter(c: Pt, start: Pt, end: Pt): CurveData {
  const radius = distXY(c, start) || dist(c, start);
  const e1 = normPt(sub(start, c), [1, 0, 0]);
  const e2 = normPt(cross([0, 0, 1], e1), [0, 1, 0]);
  const dEnd = sub(end, c);
  let sweep = Math.atan2(dEnd[0] * e2[0] + dEnd[1] * e2[1] + dEnd[2] * e2[2], dEnd[0] * e1[0] + dEnd[1] * e1[1] + dEnd[2] * e1[2]);
  if (sweep < 0) sweep += Math.PI * 2;
  if (sweep < 1e-9) sweep = Math.PI * 2;
  const seg = 48; const pts: Vec3[] = [];
  for (let i = 0; i <= seg; i += 1) {
    const a = (sweep * i) / seg;
    pts.push(vec([c[0] + radius * (Math.cos(a) * e1[0] + Math.sin(a) * e2[0]), c[1] + radius * (Math.cos(a) * e1[1] + Math.sin(a) * e2[1]), c[2] + radius * (Math.cos(a) * e1[2] + Math.sin(a) * e2[2])]));
  }
  return { points: pts, closed: false, kind: "Arc" };
}
function circumcenter(a: Pt, b: Pt, c: Pt): Pt | null {
  const ab = sub(b, a); const ac = sub(c, a);
  const u = normPt(ab, [1, 0, 0]);
  let n = normPt(cross(ab, ac), [0, 0, 1]);
  if (Math.hypot(...cross(ab, ac)) < 1e-9) return null;
  const v = cross(n, u);
  const b2: [number, number] = [Math.hypot(ab[0], ab[1], ab[2]), 0];
  const c2: [number, number] = [ac[0] * u[0] + ac[1] * u[1] + ac[2] * u[2], ac[0] * v[0] + ac[1] * v[1] + ac[2] * v[2]];
  const d = 2 * (b2[0] * c2[1] - b2[1] * c2[0]);
  if (Math.abs(d) < 1e-12) return null;
  const bSq = b2[0] * b2[0] + b2[1] * b2[1]; const cSq = c2[0] * c2[0] + c2[1] * c2[1];
  const ux = (c2[1] * bSq - b2[1] * cSq) / d; const uy = (b2[0] * cSq - c2[0] * bSq) / d;
  return [a[0] + ux * u[0] + uy * v[0], a[1] + ux * u[1] + uy * v[1], a[2] + ux * u[2] + uy * v[2]];
}
function arc3Point(p0: Pt, p1: Pt, through: Pt): CurveData {
  const c = circumcenter(p0, p1, through);
  if (!c) return { points: [vec(p0), vec(through), vec(p1)], closed: false, kind: "Arc" };
  const radius = dist(c, p0);
  const e1 = normPt(sub(p0, c), [1, 0, 0]);
  let n = normPt(cross(sub(p0, c), sub(p1, c)), [0, 0, 1]);
  const e2 = normPt(cross(n, e1), [0, 1, 0]);
  const ang = (p: Pt) => { const d = sub(p, c); let a = Math.atan2(d[0] * e2[0] + d[1] * e2[1] + d[2] * e2[2], d[0] * e1[0] + d[1] * e1[1] + d[2] * e1[2]); if (a < 0) a += Math.PI * 2; return a; };
  const aEnd = ang(p1); const aMid = ang(through);
  let sweep = aEnd;
  if (!(aMid > 0 && aMid < aEnd)) sweep = aEnd - Math.PI * 2;
  const seg = 48; const pts: Vec3[] = [];
  for (let i = 0; i <= seg; i += 1) {
    const a = (sweep * i) / seg;
    pts.push(vec([c[0] + radius * (Math.cos(a) * e1[0] + Math.sin(a) * e2[0]), c[1] + radius * (Math.cos(a) * e1[1] + Math.sin(a) * e2[1]), c[2] + radius * (Math.cos(a) * e1[2] + Math.sin(a) * e2[2])]));
  }
  return { points: pts, closed: false, kind: "Arc" };
}
function mirrorNormalFrom(p0: Pt, p1: Pt, plane = WORLD_TOP_CPLANE): Pt {
  const normal = cross(cplaneZAxis(plane), sub(p1, p0));
  return normPt(normal, plane.xAxis);
}
function turnDirection(s: InteractiveSessionState, delta: Pt): number {
  const plane = s.viewportPointFrame?.plane;
  return plane ? angleDeg([dot(delta, plane.xAxis), dot(delta, plane.yAxis), 0]) : angleDeg(delta);
}
function normalizeSignedAngleDeg(deg: number): number {
  if (!Number.isFinite(deg)) return 0;
  let d = (((deg + 180) % 360) + 360) % 360 - 180;
  if (d <= -180 + 1e-12) d = 180;
  return Math.abs(d) < 1e-12 ? 0 : d;
}
function scalePlaneLength(s:InteractiveSessionState,a:Pt,b:Pt):number{
  const plane=s.viewportPointFrame?.plane;
  if(!plane)return distXY(a,b);
  const delta=sub(b,a);
  return Math.hypot(dot(delta,plane.xAxis),dot(delta,plane.yAxis));
}
function distinctPlanarDirection(s: InteractiveSessionState, base: Pt, point: Pt) {
  const plane=s.viewportPointFrame?.plane;
  if(!plane)return true;
  const delta=sub(point,base);
  return Math.hypot(dot(delta,plane.xAxis),dot(delta,plane.yAxis))>1e-12;
}

/** Reuse the whole-object projection for an authored control point, not a tessellation sample. */
export function componentScale1D(pivot: Pt, axis: Pt, factor: number, copy = false) {
  const u = normPt(axis, [1, 0, 0]);
  return { scalePoint: (p: Pt) => scalePointAlongAxis(p, pivot, u, factor), copy };
}

function scalePointAlongAxis(p: readonly number[], pivot: Pt, u: Pt, factor: number): Pt {
  const d: Pt = [(p[0] ?? 0) - pivot[0], (p[1] ?? 0) - pivot[1], (p[2] ?? 0) - pivot[2]];
  const k = (factor - 1) * dot(d, u);
  return [pivot[0] + d[0] + k * u[0], pivot[1] + d[1] + k * u[1], pivot[2] + d[2] + k * u[2]];
}

/**
 * Pure arbitrary-axis 1D scale of a mesh about `pivot` (axis normalized
 * internally, input never mutated). Shared by the interactive preview
 * and by App's commit path so both use the exact same math.
 */
export function scaleMeshAlongAxis(
  mesh: TriMeshData,
  pivot: [number, number, number],
  axis: [number, number, number],
  factor: number,
): TriMeshData {
  const u = normPt(axis, [1, 0, 0]);
  return {
    ...mesh,
    ...scaledOrientation(mesh,u,factor),
    positions: mesh.positions.map((p) => scalePointAlongAxis(p, pivot, u, factor)),
    edges: mesh.edges.map((p) => scalePointAlongAxis(p, pivot, u, factor)),
  };
}

/** Curve counterpart of `scaleMeshAlongAxis` (points `{x, y, z}`). */
export function scaleCurveAlongAxis(
  curve: CurveData,
  pivot: [number, number, number],
  axis: [number, number, number],
  factor: number,
): CurveData {
  const u = normPt(axis, [1, 0, 0]);
  return {
    ...curve,
    points: curve.points.map((p) => {
      const q = scalePointAlongAxis([p.x, p.y, p.z], pivot, u, factor);
      return { x: q[0], y: q[1], z: q[2] };
    }),
  };
}
function cancelOut(logMessage: string): SessionStepOutcome { return { status: "cancel", session: null, logMessage }; }
function commitOut(partial: Omit<SessionStepOutcome, "status" | "session">): SessionStepOutcome { return { status: "commit", session: null, ...partial }; }
function continueOut(session: InteractiveSessionState, partial: Omit<SessionStepOutcome, "status" | "session"> = {}): SessionStepOutcome { return { status: "continue", session: withDerived(session), ...partial }; }

function commitExactPrimitive(
  s: PrimitivePickerSession, pts: Pt[], owned: () => boolean,
): SessionStepOutcome {
  const cmd = canonical(s.commandName);
  const [p0, p1, p2] = pts;
  const valid = (n: number) => Number.isFinite(n) && n > 1e-12;
  const rejected = () => cancelOut(`${cmd}: invalid or stale exact placement. No geometry was created.`);
  try { if (!owned()) return rejected(); } catch { return rejected(); }
  if (!p0 || !p1 || !pts.every(p => p.every(Number.isFinite))) return rejected();
  const finish = (intent: ExactPrimitiveIntentV2, origin: Pt, reverse = false) =>
    origin.every(Number.isFinite) ? commitOut({ exactPrimitiveV2: { intent, frame: {
      origin: vec(origin), x_axis: vec([1, 0, 0]), y_axis: vec([0, reverse ? -1 : 1, 0]),
      normal: vec([0, 0, reverse ? -1 : 1]),
    } } }) : rejected();
  if (cmd === "Sphere") {
    const radius = dist(p0, p1);
    return valid(radius) ? finish({kind: cmd, radius}, p0) : rejected();
  }
  if (!p2) return rejected();
  if (cmd==="Box" && s.exactBoxMillimetres) {
    const bounds=millimetreBoxBounds(p0,p1,p2[2],centerYes(s));
    return bounds
      ? finish({kind:"BoxMillimetres",size_mm:bounds.size},millimetresToMetres(bounds.origin))
      : continueOut(s,{logMessage:"Box: enter a nonzero whole-millimetre height (e.g. 3001mm) on a whole-millimetre base within the native bounds."});
  }
  const signedHeight = p2[2] - p0[2];
  const height = Math.abs(signedHeight);
  if (!valid(height)) return rejected();
  if (cmd === "Box") {
    const {w: width, d: depth, cx, cy} = rectCorners(p0, p1, centerYes(s));
    if (!(valid(width) && valid(depth)) || Math.abs(p0[2] - p1[2]) > 1e-8) return rejected();
    return finish({kind: cmd, anchor: "bottomCenter", width, depth, height}, [cx, cy, Math.min(p0[2], p2[2])]);
  }
  if (cmd === "Cone" || cmd === "Cylinder") {
    const radius = distXY(p0, p1);
    if (!valid(radius)) return rejected();
    // A signed Cone keeps the picked base and points its apex along the drag.
    return cmd === "Cone"
      ? finish({kind: cmd, radius, height}, p0, signedHeight < 0)
      : finish({kind: cmd, radius, height}, [p0[0], p0[1], Math.min(p0[2], p2[2])]);
  }
  return rejected();
}

/** The World Top Box picker retains its own point/typed-mm semantics. */
export function isExactBoxPickerV2(session: InteractiveSessionState | null, owned: () => boolean): session is InteractiveSessionState {
  return !!session && session.commandName === "Box" && exactPrimitiveOwner(session) === owned;
}

export function exactBoxHeightPreviewV2(session: InteractiveSessionState, cursor: Pt) {
  const owned = exactPrimitiveOwner(session);
  if (canonical(session.commandName) !== "Box" || !owned || session.pickedPoints.length !== 2) return;
  return commitExactPrimitive(session, [...session.pickedPoints, cursor], owned).exactPrimitiveV2;
}

function commitFromPoints(s: InteractiveSessionState, pts: Pt[], layer: string, units: RhinoUnitSystem = "m"): SessionStepOutcome {
  const owner = exactPrimitiveOwner(s);
  if (owner) return commitExactPrimitive(s, pts, owner);
  const cmd = canonical(s.commandName); const cen = centerYes(s);
  const p0 = pts[0] as Pt; const p1 = pts[1] as Pt; const p2 = pts[2] as Pt;
  switch (cmd) {
    case "Rectangle": {
      if (rect3PointYes(s)) {
        if (!p1 || !p2) break;
        const r = rect3PointCorners(p0, p1, p2);
        if (!r || r.corners.some((pt) => !pt.every(Number.isFinite))) {
          return cancelOut("Rectangle cancelled: zero edge length or width.");
        }
        return commitOut({
          newCurves: [{ kind: "Rectangle", closed: true, points: r.corners.map(vec) }],
          logMessage: `Rectangle: W ${fmt(r.w)} × D ${fmt(r.d)}`,
        });
      }
      if (!p1) break;
      const framed = s.rectanglePlane && framedRectangle(s.rectanglePlane,p0,p1,cen);
      const r = framed ?? rectCorners(p0, p1, cen);
      if (!Number.isFinite(r.w) || !Number.isFinite(r.d) ||
          framed?.curve.points.some(p=>![p.x,p.y,p.z].every(Number.isFinite))) {
        return cancelOut("Rectangle cancelled: invalid coordinates.");
      }
      if (r.w <= 1e-12 || r.d <= 1e-12) return cancelOut("Rectangle cancelled: zero width or depth.");
      return commitOut({ newCurves: [framed?.curve ?? rectCurve(p0, p1, cen)], logMessage: `Rectangle: W ${fmt(r.w)} × D ${fmt(r.d)}` });
    }
    case "Box": {
      if (!p1 || !p2) break;
      const r = rectCorners(p0, p1, cen);
      const h = Math.abs(p2[2] - p0[2]);
      if (r.w <= 1e-12 || r.d <= 1e-12 || h <= 1e-12) return cancelOut("Box cancelled: zero size.");
      const mesh = finishMesh(createPrimitiveMesh("box", { width: r.w, depth: r.d, height: h, center: [r.cx, r.cy, (p0[2] + p2[2]) / 2] }), "Box", layer);
      return commitOut({ newMeshes: [mesh], logMessage: `Box: W ${fmt(r.w)} × D ${fmt(r.d)} × H ${fmt(h)}` });
    }
    case "Circle": {
      if (!p1) break;
      const radius = dist(p0, p1);
      if (radius <= 1e-12) return cancelOut("Circle cancelled: zero radius.");
      const hasSides = optVal(s.options, ["NumSides", "Sides"]) !== undefined;
      return commitOut({
        newCurves: [createCurvePrimitive("circle", { center: p0, radius, ...(hasSides ? { segments: sidesOf(s) } : {}) })],
        logMessage: `Circle: R ${fmt(radius)}`,
      });
    }
    case "Sphere": {
      if (!p1) break;
      const radius = dist(p0, p1);
      if (radius <= 1e-12) return cancelOut("Sphere cancelled: zero radius.");
      const mesh = finishMesh(createPrimitiveMesh("sphere", { radius, center: p0 }), "Sphere", layer);
      return commitOut({ newMeshes: [mesh], logMessage: `Sphere: R ${fmt(radius)}` });
    }
    case "Torus": {
      if (!p1) break;
      const major = dist(p0, p1);
      if (major <= 1e-12) return cancelOut("Torus cancelled: zero major radius.");
      const minorRaw = optVal(s.options, ["MinorRadius", "Minor", "minorRadius"]);
      const minorParsed = minorRaw ? Number.parseFloat(minorRaw) : 3;
      const minor = Number.isFinite(minorParsed) && minorParsed > 1e-12 ? minorParsed : 3;
      const mesh = finishMesh(createPrimitiveMesh("torus", { majorRadius: major, minorRadius: minor, center: p0 }), "Torus", layer);
      return commitOut({ newMeshes: [mesh], logMessage: `Torus: R ${fmt(major)} × r ${fmt(minor)}` });
    }
    case "Cylinder": case "Cone": {
      if (!p1 || !p2) break;
      const radius = distXY(p0, p1);
      const hSigned = p2[2] - p0[2];
      if (radius <= 1e-12 || Math.abs(hSigned) <= 1e-12) return cancelOut(`${cmd} cancelled: zero radius or height.`);
      const base: Pt = [p0[0], p0[1], Math.min(p0[2], p2[2])];
      const mesh = finishMesh(createPrimitiveMesh(cmd === "Cylinder" ? "cylinder" : "cone", { radius, height: Math.abs(hSigned), base }), cmd, layer);
      return commitOut({ newMeshes: [mesh], logMessage: `${cmd}: R ${fmt(radius)} × H ${fmt(Math.abs(hSigned))}` });
    }
    case "Plane": {
      if (!p1) break;
      const r = rectCorners(p0, p1, cen);
      if (r.w <= 1e-12 || r.d <= 1e-12) return cancelOut("Plane cancelled: zero size.");
      const mesh = finishMesh(createPrimitiveMesh("plane", { width: r.w, depth: r.d, center: [r.cx, r.cy, p0[2]] }), "Plane", layer);
      return commitOut({ newMeshes: [mesh], logMessage: `Plane: W ${fmt(r.w)} × D ${fmt(r.d)}` });
    }
    case "Line": {
      if (!p1) break;
      const length = dist(p0, p1);
      if (!validRhinoLineLength(length)) {
        return continueOut(cloneSession(s), { logMessage:"Pick a different endpoint." });
      }
      const edge = commitOut({ newCurves: [createCurvePrimitive("line", { from: p0, to: p1 })], logMessage: `${s.sketchPencil ? "SuperLine" : "Line"}: L ${fmt(length)}` });
      return s.sketchPencil ? {...edge,session:withDerived(cloneSession(s,[p1]))} : edge;
    }
    case "Polyline": {
      if (pts.length < 2) break;
      const closed = isYes(optVal(s.options, ["Closed"]));
      if (s.facePlane && (!s.facePlane.current() || !pts.every(s.facePlane.contains))) return cancelOut("OnFace: invalid face.");
      return commitOut({ newCurves: [{ points: pts.map(vec), closed, kind: "Polyline" }], logMessage: `Polyline: ${pts.length} points${closed ? " (closed)" : ""}` });
    }
    case "InterpCrv": {
      if (pts.length < 2) break;
      const closed = isYes(optVal(s.options, ["Closed"]));
      return commitOut({ newCurves: [closed ? smoothCurve(pts, true, "Nurbs") : smoothCurve(pts, false, "Nurbs")], logMessage: `InterpCrv: ${pts.length} points${closed ? " (closed)" : ""}` });
    }
    case "Arc": {
      if (!p1 || !p2) break;
      const curve = cen ? arcFromCenter(p0, p1, p2) : arcThroughYes(s) ? arc3Point(p0, p2, p1) : arc3Point(p0, p1, p2);
      return commitOut({ newCurves: [curve], logMessage: "Arc created." });
    }
    case "Polygon": {
      if (!p1) break;
      const radius = dist(p0, p1);
      if (radius <= 1e-12) return cancelOut("Polygon cancelled: zero radius.");
      return commitOut({ newCurves: [createCurvePrimitive("polygon", { center: p0, radius, sides: sidesOf(s) })], logMessage: `Polygon: ${sidesOf(s)} sides, R ${fmt(radius)}` });
    }
    case "Move": {
      if (!p1) break;
      const copy = copyYes(s);
      return commitOut({
        transformAction: { kind: "move", targetIds: [...s.selectedTargetIds], translate: sub(p1, p0), copy },
        logMessage: `${copy ? "Move (Copy)" : "Move"}: (${fmt2(p1[0] - p0[0])}, ${fmt2(p1[1] - p0[1])}, ${fmt2(p1[2] - p0[2])})`,
      });
    }
    case "Rotate": {
      if (!p1) break;
      const rawDeg = p2 ? turnDirection(s, sub(p2, p0)) - turnDirection(s, sub(p1, p0)) : turnDirection(s, sub(p1, p0));
      const deg = normalizeSignedAngleDeg(rawDeg);
      return commitOut({ transformAction: { kind: "rotate", targetIds: [...s.selectedTargetIds], rotateDegZ: deg, pivot: copyPt(p0), copy: copyYes(s) }, logMessage: `Rotate: ${fmt(deg)}° about (${fmt2(p0[0])}, ${fmt2(p0[1])}, ${fmt2(p0[2])})` });
    }
    case "Rotate3D": {
      const p3 = pts[3];
      if (!p1 || !p2 || !p3) break;
      const u = normPt(sub(p1, p0), [0, 0, 1]);
      const deg = axisSignedAngleDeg(p0, p1, p2, p3);
      if (deg === null) return cancelOut("Rotate3D cancelled: invalid axis or reference point.");
      return commitOut({
        transformAction: { kind: "rotate", targetIds: [...s.selectedTargetIds], rotateDegZ: deg, rotateAxis: u, pivot: copyPt(p0), copy: copyYes(s) },
        logMessage: `Rotate3D: ${fmt(deg)}° about axis (${fmt2(u[0])}, ${fmt2(u[1])}, ${fmt2(u[2])})`,
      });
    }
    case "Scale": {
      if (!p1) break;
      const f = p2 ? dist(p0, p2) / Math.max(dist(p0, p1), 1e-12) : dist(p0, p1);
      if (f <= 1e-12) return cancelOut("Scale cancelled: zero scale factor.");
      return uniformScaleOutcome(s, p0, f,p2?[dist(p0,p1),dist(p0,p2)]:undefined);
    }
    case "Scale1D": {
      if (!p1) break;
      const result = scale1D(p0, p1, p2 ?? p1, s.options.__scaleFactor);
      if (!result) return continueOut(cloneSession(s), { logMessage: "Pick a direction away from the base point." });
      const { u, f, refLen, targetLen, label } = result;
      return commitOut({ transformAction: { kind: "scale1d", targetIds: [...s.selectedTargetIds], pivot: copyPt(p0), scaleAxis: u, scaleFactor: f, copy: copyYes(s),
        ...(s.exactGhostMesh&&p2&&s.options.__scaleFactor===undefined&&targetLen>1e-12?
          {scaleReferenceLengths:[refLen,targetLen] as [number,number]}:{}) }, logMessage: `Scale1D: ×${label} along (${fmt2(u[0])}, ${fmt2(u[1])}, ${fmt2(u[2])})` });
    }
    case "Scale2D": {
      if (!p1) break;
      const original=scalePlaneLength(s,p0,p1), target=p2?scalePlaneLength(s,p0,p2):original;
      return scale2DOutcome(s,p0,original>1e-9?target/original:1,p2?[original,target]:undefined);
    }
    case "Mirror": {
      if (!p1) break;
      return commitOut({ transformAction: { kind: "mirror", targetIds: [...s.selectedTargetIds], mirrorOrigin: copyPt(p0), mirrorNormal: mirrorNormalFrom(p0, p1, s.viewportPointFrame?.plane), copy: copyYes(s) }, logMessage: "Mirror plane defined." });
    }
    case "Distance": {
      if (!p1) break;
      return commitOut({ logMessage: distanceReport(p0, p1, dist(p0,p1), units) });
    }
    case "ExtrudeCrv": {
      if (!s.sourceCurve || s.sourceCurve.points.length === 0) return cancelOut("ExtrudeCrv cancelled: no curve selected.");
      const first = s.sourceCurve.points[0] as Vec3;
      const h = pts.length > 0 ? extrusionOffset(first.z, p0[2]) : extrusionOptionMetres(s) ?? 0;
      if (!Number.isFinite(h) || Math.abs(h) <= 1e-12) return cancelOut("ExtrudeCrv cancelled: zero height.");
      const built = extrudeCurveLocal(s.sourceCurve, h);
      if (!built.positions.length) return cancelOut("ExtrudeCrv cancelled: repeated or degenerate profile.");
      const mesh = finishMesh(built, "ExtrudeCrv", layer);
      return commitOut({ newMeshes: [mesh], logMessage: `ExtrudeCrv: H ${formatMeasurement(h, 1)}` });
    }
    default: break;
  }
  return cancelOut(`${cmd} cancelled: not enough points.`);
}
export const DEFAULT_COMMIT_PRIMITIVE_COMMANDS: readonly string[] = [
  "Box", "Sphere", "Cylinder", "Cone", "Torus", "Plane", "Circle", "Rectangle",
];

export function isDefaultCommitPrimitiveCommand(commandName: string): boolean {
  return DEFAULT_COMMIT_PRIMITIVE_COMMANDS.includes(canonical(commandName));
}

export function shouldCommitDefaultOnEmptyEnter(session: InteractiveSessionState): boolean {
  return !exactPrimitiveOwner(session) && session.pickedPoints.length === 0 && isDefaultCommitPrimitiveCommand(session.commandName);
}

function optPositiveNum(s: InteractiveSessionState, keys: string[], fallback: number): number {
  const raw = optVal(s.options, keys);
  if (raw === undefined) return fallback;
  const value = Number.parseFloat(raw);
  return Number.isFinite(value) && value > 1e-12 ? value : fallback;
}

function optCenterPt(s: InteractiveSessionState, fallback: Pt = [0,0,0]): Pt {
  const raw = optVal(s.options, ["Center"]);
  if (raw && !isYes(raw) && raw.trim().toLowerCase() !== "no") {
    const parts = raw.split(/[\s,]+/).filter(Boolean).map((p) => Number.parseFloat(p));
    if (parts.length >= 3 && parts.slice(0, 3).every((v) => Number.isFinite(v))) {
      return [parts[0] as number, parts[1] as number, parts[2] as number];
    }
    if (parts.length === 2 && parts.every((v) => Number.isFinite(v))) {
      return [parts[0] as number, parts[1] as number, 0];
    }
  }
  return fallback;
}

/** This path owns only the captured single-view Rhino Rectangle plane. */
function rectanglePlaneDefaultCenter(session: InteractiveSessionState, frame: CPlaneState): Pt | null {
  const raw = optVal(session.options, ["Center"])?.trim();
  if (!raw || isYes(raw) || /^no$/i.test(raw)) return frame.origin;
  const fields = raw.includes(",") ? raw.split(",").map(v => v.trim()) : raw.split(/\s+/);
  if (fields.length !== 3 || !fields.every(v => NUM_RE.test(v))) return null;
  const pt = fields.map(Number) as Pt;
  if (!pt.every(Number.isFinite)) return null;
  const delta = sub(pt,frame.origin), off = dot(delta,cplaneZAxis(frame));
  return Number.isFinite(off) && Math.abs(off) <= Math.max(1e-9,Math.hypot(...delta)*1e-12) ? pt : null;
}

/**
 * Commit the displayed default primitive for an empty Enter / Finish
 * at step 0 (no picked points). Defaults match rhino/commands.ts and
 * createPrimitiveMesh: Box/Plane/Rectangle 10x10, Box height 10,
 * Sphere/Circle/Cylinder/Cone radius 5, Cylinder/Cone height 10,
 * Torus major 10 / minor 3, all centered at the Center option (0,0,0).
 * Explicit positive options already on the session win over defaults.
 */
export function commitDefaultPrimitive(
  session: InteractiveSessionState,
  activeLayer: string,
): SessionStepOutcome {
  if (exactPrimitiveOwner(session)) return cancelOut(`${session.commandName}: pick the exact primitive dimensions first.`);
  const cmd = canonical(session.commandName);
  const center = optCenterPt(session);
  switch (cmd) {
    case "Box": {
      const width = optPositiveNum(session, ["Width", "width"], 10);
      const depth = optPositiveNum(session, ["Depth", "depth"], 10);
      const height = optPositiveNum(session, ["Height", "height"], 10);
      const mesh = finishMesh(createPrimitiveMesh("box", { width, depth, height, center }), "Box", activeLayer);
      return commitOut({ newMeshes: [mesh], logMessage: `Box: W ${fmt(width)} × D ${fmt(depth)} × H ${fmt(height)} (default)` });
    }
    case "Sphere": {
      const radius = optPositiveNum(session, ["Radius", "radius", "r"], 5);
      const mesh = finishMesh(createPrimitiveMesh("sphere", { radius, center }), "Sphere", activeLayer);
      return commitOut({ newMeshes: [mesh], logMessage: `Sphere: R ${fmt(radius)} (default)` });
    }
    case "Cylinder":
    case "Cone": {
      const radius = optPositiveNum(session, ["Radius", "radius", "r"], 5);
      const height = optPositiveNum(session, ["Height", "height"], 10);
      const mesh = finishMesh(
        createPrimitiveMesh(cmd === "Cylinder" ? "cylinder" : "cone", { radius, height, center }),
        cmd,
        activeLayer,
      );
      return commitOut({ newMeshes: [mesh], logMessage: `${cmd}: R ${fmt(radius)} × H ${fmt(height)} (default)` });
    }
    case "Torus": {
      const major = optPositiveNum(session, ["MajorRadius", "majorRadius", "Major", "R"], 10);
      const minor = optPositiveNum(session, ["MinorRadius", "minorRadius", "Minor", "r"], 3);
      const mesh = finishMesh(createPrimitiveMesh("torus", { majorRadius: major, minorRadius: minor, center }), "Torus", activeLayer);
      return commitOut({ newMeshes: [mesh], logMessage: `Torus: R ${fmt(major)} × r ${fmt(minor)} (default)` });
    }
    case "Plane": {
      const width = optPositiveNum(session, ["Width", "width"], 10);
      const depth = optPositiveNum(session, ["Depth", "depth", "Height", "height"], 10);
      const mesh = finishMesh(createPrimitiveMesh("plane", { width, depth, center }), "Plane", activeLayer);
      return commitOut({ newMeshes: [mesh], logMessage: `Plane: W ${fmt(width)} × D ${fmt(depth)} (default)` });
    }
    case "Circle": {
      const radius = optPositiveNum(session, ["Radius", "radius", "r"], 5);
      return commitOut({ newCurves: [createCurvePrimitive("circle", { center, radius })], logMessage: `Circle: R ${fmt(radius)} (default)` });
    }
    case "Rectangle": {
      const width = optPositiveNum(session, ["Width", "width"], 10);
      const depth = optPositiveNum(session, ["Depth", "depth", "Height", "height"], 10);
      const frame = session.rectanglePlane;
      const origin = frame
        ? (session.rhinoRectanglePlaneDefault ? rectanglePlaneDefaultCenter(session, frame) : optCenterPt(session, frame.origin))
        : center;
      if (!origin) return {status: "continue", session,
        logMessage: "Rectangle: enter a complete XYZ center on the construction plane, or pick opposite corners. Nothing was created."};
      const curve: CurveData = frame ? {
        kind:"Rectangle",closed:true,points:rectCorners([0,0,0],[width/2,depth/2,0],true).corners.map(
          ([u,v])=>vec(cplanePointToWorld({...frame,origin},u,v))),
      } : createCurvePrimitive("rectangle", { center, width, depth });
      return commitOut({ newCurves: [curve], logMessage: `Rectangle: W ${fmt(width)} × D ${fmt(depth)} (default)` });
    }
    default:
      return cancelOut(`${cmd} cancelled.`);
  }
}

export const createDefaultPrimitiveOutcome = commitDefaultPrimitive;

// This candidate is consumed only by native array staging, never as confirmation.
export function exactArrayStageOutcome(session:InteractiveSessionState):SessionStepOutcome {
  return finishInteractiveCandidate(session,"");
}
export function finishInteractiveSession(session: InteractiveSessionState, activeLayer: string): SessionStepOutcome {
  const outcome=finishInteractiveCandidate(session,activeLayer);
  return outcome.status==="commit" && session.exactArray?.confirmOutcome
    ? session.exactArray.confirmOutcome(session,outcome) : outcome;
}
function finishInteractiveCandidate(session: InteractiveSessionState, activeLayer: string): SessionStepOutcome {
  if (session.sketchPencil) return cancelOut("SuperLine finished.");
  if (session.exactArray?.accept) return session.exactArray.accept();
  if (session.unitCell) return finishCell(session);
  if (session.cellPostSelect) return {status:"continue",session,acceptCellSelection:true};
  if (session.chamferPick || session.filletPick) return { status:"continue",session,logMessage:session.prompt };
  if (session.chamferCorner) return finishChamfer(session);
  if (session.filletLines) return finishFillet(session);
  const cmd = canonical(session.commandName);
  if (isYes(session.options.__selecting)) {
    if (session.selectedTargetIds.length === 0) {
      return continueOut(cloneSession(session), { logMessage: "Select at least one object first (Shift+click to add, Esc to cancel)." });
    }
    const next = cloneSession(session);
    delete next.options.__selecting;
    return continueOut(next, { logMessage: `${cmd}: ${next.selectedTargetIds.length} object(s) locked \u2014 ${derive(next).prompt}` });
  }
  if (cmd === "Insert" && session.pickedPoints.length) {
    return session.options.Scale ? blockPlacementOutcome(session,"Insert","Angle","0")
      : continueOut({...session,options:{...session.options,Scale:"1"}});
  }
  if (cmd === "Angle") return continueOut(session, { logMessage: session.prompt });
  if (cmd === "ArrayLinear") {
    const count = linearArrayCount(session);
    const [pivot, end] = session.pickedPoints;
    const vector = count && pivot && end ? linearArrayStep(pivot, end, count) : undefined;
    return count && pivot && vector
      ? commitOut({ transformAction: { kind: "array_linear", targetIds: [...session.selectedTargetIds], arrayCount: count,
          arrayVector: vector, pivot: copyPt(pivot) }, logMessage: `ArrayLinear: ${count} items` })
      : continueOut(session, { logMessage: session.prompt });
  }
  if (cmd === "ArrayPolar" && session.pickedPoints.length >= 1) {
    const pivot = session.pickedPoints[0] as Pt;
    const count = arrayPolarCount(session); const angle = arrayPolarAngle(session);
    if(session.exactArray){
      if(session.stepIndex===1)return continueOut({...session,stepIndex:2});
      if(session.stepIndex===2)return exactPolarPreview(session,angle);
    }
    return commitOut({ transformAction: { kind: "array_polar", targetIds: [...session.selectedTargetIds], pivot: copyPt(pivot), arrayCount: count, rotateDegZ: angle, polarNormal:session.polarNormal }, logMessage: `ArrayPolar: ${count} items ${fmt(angle)}\u00b0` });
  }
  if(cmd==="DimContinue"){
    if(session.dimensionChainPlacing)return continueOut(session,{logMessage:session.prompt});
    const points=session.pickedPoints.map(vec);
    if(points.length<2||!makeDimensionChain(points,points[0],session.dimensionPlane??WORLD_TOP_CPLANE,dimensionDirection(optVal(session.options,["Direction"]))))
      return continueOut(session,{logMessage:"Pick at least two distinct projected dimension references."});
    return continueOut({...session,dimensionChainPlacing:true});
  }
  if ((cmd === "Dim" || cmd === "DimAligned") && session.pickedPoints.length >= 2) {
    const p0 = session.pickedPoints[0] as Pt; const p1 = session.pickedPoints[1] as Pt;
    return commitOut({ createAction: { kind: cmd === "DimAligned" ? "dim_aligned" : "dim", points: [copyPt(p0), copyPt(p1), copyPt(p1)] }, logMessage: `${cmd}: ${fmt(dist(p0, p1))}` });
  }
  if (cmd === "Copy") {
    if (session.pickedPoints.length >= 2) {
      // Each copy drop already returned its transformAction while continuing;
      // finishing only closes the session (no duplicate last transform).
      return commitOut({ logMessage: `Copy: ${session.pickedPoints.length - 1} cop${session.pickedPoints.length === 2 ? "y" : "ies"} placed.` });
    }
    return cancelOut("Copy cancelled: no point to move to.");
  }
  if (cmd === "Box" && session.pickedPoints.length === 1 && session.options.__boxLength) {
    const length = Number.parseFloat(session.options.__boxLength);
    if (Number.isFinite(length) && Math.abs(length) > 1e-12) {
      const p0 = session.pickedPoints[0] as Pt;
      const next = cloneSession(session);
      delete next.options.__boxLength;
      const p1: Pt = centerYes(next)
        ? [p0[0] + length / 2, p0[1] + length / 2, p0[2]]
        : [p0[0] + length, p0[1] + length, p0[2]];
      return applyInteractivePoint(next, p1, activeLayer, []);
    }
  }
  if (cmd === "Box" && session.pickedPoints.length === 2) {
    const p0 = session.pickedPoints[0] as Pt, p1 = session.pickedPoints[1] as Pt;
    const r = rectCorners(p0, p1, centerYes(session));
    if (r.w > 1e-12 && r.d > 1e-12) {
      return commitFromPoints(session, [copyPt(p0), copyPt(p1), [p1[0], p1[1], p0[2] + r.w]], activeLayer);
    }
  }
  if (shouldCommitDefaultOnEmptyEnter(session)) {
    return commitDefaultPrimitive(session, activeLayer);
  }
  if (cmd === "ExtrudeCrv" && session.pickedPoints.length === 0) {
    const h = extrusionOptionMetres(session);
    const first = session.sourceCurve?.points[0];
    if (h !== null && first) {
      return applyInteractivePoint(session, [first.x, first.y, first.z + h], activeLayer, []);
    }
    return cancelOut("ExtrudeCrv cancelled: no height point.");
  }
  return commitFromPoints(session, session.pickedPoints.map(copyPt), activeLayer);
}

export function applyInteractivePoint(
  session: InteractiveSessionState, point: Pt, activeLayer: string, allMeshes: TriMeshData[],
  units: RhinoUnitSystem = "m",
): SessionStepOutcome {
  void allMeshes;
  const cmd = canonical(session.commandName);
  if (session.unitCell) return pickCell(session,point);
  if (session.cellPostSelect) return {status:"continue",session,logMessage:session.prompt};
  if (session.chamferPick || session.filletPick || session.chamferCorner) return { status:"continue",session,logMessage:session.prompt };
  if (session.filletLines) return finishFillet(session);
  if (!isInteractiveViewportCommand(cmd)) return cancelOut(`${cmd} is not an interactive viewport command.`);
  const pt = copyPt(point);
  const picked = [...session.pickedPoints.map(copyPt), pt];
  switch (cmd) {
    case "Block":
      return isYes(session.options.__selecting) || !session.selectedTargetIds.length || !pt.every(Number.isFinite)
        ? continueOut(session) : commitOut({blockAction:{name:"Block",options:{...session.options},point:pt,ids:[...session.selectedTargetIds]}});
    case "Insert":
      return isYes(session.options.__selecting) || !session.options.Name || session.pickedPoints.length
        ? continueOut(session) : continueOut(cloneSession(session,picked));
    case "Rectangle":
      if (rect3PointYes(session)) {
        if (picked.length === 1) return continueOut(cloneSession(session, picked));
        if (picked.length === 2) {
          if (dist(picked[0]!, pt) <= 1e-12) {
            return continueOut(cloneSession(session), { logMessage: "Rectangle: pick an edge endpoint distinct from the start point." });
          }
          return continueOut(cloneSession(session, picked));
        }
        return commitFromPoints(session, picked, activeLayer, units);
      }
      return picked.length === 1 ? continueOut(cloneSession(session, picked)) : commitFromPoints(session, picked, activeLayer, units);
    case "Plane": case "Line": case "Circle": case "Sphere": case "Torus": case "Polygon":
    case "Move": case "Distance":
      return picked.length === 1 ? continueOut(cloneSession(session, picked)) : commitFromPoints(session, picked, activeLayer, units);
    case "Mirror":
      if(picked.length>1&&!distinctPlanarDirection(session,picked[0]!,pt))
        return continueOut(session,{logMessage:"Mirror: pick a different direction on the construction plane."});
      return picked.length === 1 ? continueOut(cloneSession(session,picked)) : commitFromPoints(session,picked,activeLayer,units);
    case "Scale": case "Scale1D":
      if (picked.length === 2) {
        if (dist(picked[0]!, pt) < 1e-12) return continueOut(cloneSession(session), { logMessage: "Pick a reference distinct from the base point." });
        if (cmd === "Scale1D" && session.options.__scaleFactor !== undefined) return commitFromPoints(session, picked, activeLayer);
      }
      if (cmd === "Scale1D" && picked.length === 3 && session.options.__scaleFactor === undefined) {
        const u = normPt(sub(picked[1]!, picked[0]!), [1, 0, 0]);
        const projected = dot(sub(pt, picked[0]!), u);
        if (Math.abs(projected) === 0 || (session.exactGhostMesh && projected <= 1e-12)) {
          return continueOut(cloneSession(session), { logMessage: "Scale1D: pick a target point with nonzero distance along the scale axis." });
        }
      }
      return picked.length < 3 ? continueOut(cloneSession(session, picked)) : commitFromPoints(session, picked, activeLayer);
    case "Angle": {
      if (!pt.every(Number.isFinite)) return continueOut(session, { logMessage: "Angle: pick a finite point." });
      if (picked.length === 2 && !angleLineDirection(picked[0]!, pt)) {
        return continueOut(session, { logMessage: "Angle: pick a different endpoint for the first line." });
      }
      if (picked.length < 4) return continueOut(cloneSession(session, picked));
      const degrees = angleBetweenLines(picked[0]!, picked[1]!, picked[2]!, pt);
      if (degrees === null) return continueOut(session, { logMessage: "Angle: pick a different endpoint for the second line." });
      return commitOut({ logMessage: `Angle: ${fmt2(degrees)}°` });
    }
    // Measure in the same construction plane used for preview and commit.
    case "Scale2D":
      if (picked.length === 2 && scalePlaneLength(session,picked[0]!,pt) <= 1e-9) {
        return continueOut(cloneSession(session), { logMessage: "Pick a reference distinct from the base point in XY." });
      }
      return picked.length < 3 ? continueOut(cloneSession(session, picked)) : commitFromPoints(session, picked, activeLayer);
    case "Rotate":
      if(picked.length>1&&!distinctPlanarDirection(session,picked[0]!,pt))
        return continueOut(session,{logMessage:"Rotate: pick a different direction on the construction plane."});
      return picked.length < 3 ? continueOut(cloneSession(session, picked)) : commitFromPoints(session, picked, activeLayer);
    case "Rotate3D":
      if (picked.length === 2 && dist(picked[0]!, pt) < 1e-12)
        return continueOut(cloneSession(session), { logMessage: "Rotate3D: pick an axis end point distinct from the start point." });
      if (picked.length === 3 && !pointAxisPerp(picked[0]!, picked[1]!, pt))
        return continueOut(cloneSession(session), { logMessage: "Rotate3D: pick a reference point off the rotation axis." });
      if (picked.length === 4 && !pointAxisPerp(picked[0]!, picked[1]!, pt))
        return continueOut(cloneSession(session), { logMessage: "Rotate3D: pick a target point off the rotation axis." });
      return picked.length < 4 ? continueOut(cloneSession(session, picked)) : commitFromPoints(session, picked, activeLayer);
    case "Box": {
      if (picked.length === 2) {
        const r = rectCorners(picked[0]!, picked[1]!, centerYes(session));
        if (!(r.w > 1e-12 && r.d > 1e-12)) {
          return continueOut(cloneSession(session), { logMessage: "Box: pick a second corner with nonzero width and depth." });
        }
        // Reject non-coplanar corners before step 2 so exact Box never previews a doomed 3D ghost.
        if (exactPrimitiveOwner(session) && Math.abs(picked[0]![2] - picked[1]![2]) > 1e-8) {
          return continueOut(cloneSession(session), { logMessage: "Box: pick a second corner coplanar with the first corner (same Z)." });
        }
        const next = cloneSession(session, picked);
        delete next.options.__boxLength;
        return continueOut(next);
      }
      return picked.length < 3 ? continueOut(cloneSession(session, picked)) : commitFromPoints(session, picked, activeLayer);
    }
    case "Cylinder": case "Cone": case "Arc":
      return picked.length < 3 ? continueOut(cloneSession(session, picked)) : commitFromPoints(session, picked, activeLayer);
    case "ArcCenter": case "Pie": {
      const frame=session.centerArcPlane;
      if(!frame)return cancelOut(`${cmd}: no valid construction plane.`);
      if(!arcPointOnPlane(frame,pt))return continueOut(session,{logMessage:`${cmd}: pick a point on the captured construction plane.`});
      if(picked.length===1)return continueOut(cloneSession(session,picked));
      if(dist(picked[0]!,pt)<=1e-9)return continueOut(session,{logMessage:`${cmd}: the point must differ from the center.`});
      if(picked.length===2)return continueOut(cloneSession(session,picked));
      const direction=centerArcDirection(session);
      const arc=centerArcOnPlane(frame,picked[0]!,picked[1]!,pt,direction,cmd==="Pie");
      return arc?commitOut({newCurves:[arc.curve],logMessage:`${cmd}: radius ${fmt(arc.radius)} · ${fmt(Math.abs(arc.sweepRadians)*180/Math.PI)}° ${direction}.`})
        :continueOut(session,{logMessage:`${cmd}: choose a distinct, nonzero end direction.`});
    }
    case "Polyline": case "InterpCrv":
      if (cmd === "Polyline" && !session.facePlane && session.pickedPoints.length) {
        const vertices = session.pickedPoints, first = vertices[0]!, last = vertices[vertices.length-1]!;
        if (dist(last,pt)<=1e-9) return continueOut(session,{logMessage:"Pick another point."});
        if (dist(first,pt)<=1e-9) {
          if (vertices.length>=3 && vertices.some(p=>dist(first,p)>1e-9 && dist(last,p)>1e-9))
            return commitFromPoints({...session,options:{...session.options,Closed:"Yes"}},vertices,activeLayer);
          return continueOut(session,{logMessage:"Pick at least three distinct vertices before closing."});
        }
      }
      if (session.facePlane) {
        const lock = session.facePlane;
        if (!lock.current()) return cancelOut("OnFace: face changed.");
        if (!lock.contains(pt)) return continueOut(session,{logMessage:"Pick on the selected face."});
        if (picked.length >= 4 && dist(picked[0]!,pt) <= lock.eps) {
          return commitFromPoints({...session,options:{Closed:"Yes"}},session.pickedPoints,activeLayer);
        }
        if (session.pickedPoints.some(p => dist(p,pt) <= lock.eps)) return continueOut(session,{logMessage:"Pick another point."});
      }
      return continueOut(cloneSession(session, picked), {
        logMessage: picked.length === 1 ? `${cmd}: pick the next point.` : `${cmd}: ${picked.length} points — Enter to finish.`,
      });
    case "Copy": {
      if (picked.length === 1) return continueOut(cloneSession(session, picked));
      const base = picked[0] as Pt;
      return continueOut(cloneSession(session, picked), {
        transformAction: { kind: "copy", targetIds: [...session.selectedTargetIds], translate: sub(pt, base) },
        logMessage: `Copy: placed copy ${picked.length - 1} — Enter to finish.`,
      });
    }
    case "ArrayLinear": {
      const count = linearArrayCount(session);
      if (isYes(session.options.__selecting) || !count) return continueOut(session, { logMessage: session.prompt });
      if (picked.length > 2) return finishInteractiveSession(session, activeLayer);
      if (!pt.every(Number.isFinite) || (picked.length === 2 && !linearArrayStep(picked[0]!, pt, count)))
        return continueOut(session, { logMessage: "ArrayLinear: choose two distinct points with finite spacing." });
      return continueOut(cloneSession(session, picked));
    }
    case "ArrayPolar": {
      if (isYes(session.options.__selecting) || !pt.every(Number.isFinite)) return continueOut(session);
      if (picked.length === 1) return continueOut(cloneSession(session, picked));
      if (session.exactArray) return session.stepIndex===3 ? finishInteractiveSession(session,activeLayer) : continueOut(session);
      const pivot = picked[0] as Pt;
      const count = arrayPolarCount(session); const angle = arrayPolarAngle(session);
      return commitOut({ transformAction: { kind: "array_polar", targetIds: [...session.selectedTargetIds], pivot: copyPt(pivot), arrayCount: count, rotateDegZ: angle, polarNormal:session.polarNormal }, logMessage: `ArrayPolar: ${count} items ${fmt(angle)}\u00b0` });
    }
    case "Array": return continueOut(session, { logMessage: session.prompt });
    case "Dot": {
      if (session.editDotId || session.pickedPoints.length || !pt.every(Number.isFinite)) return continueOut(session);
      const label = dotText(session);
      return label ? placeDot(pt, label) : continueOut(cloneSession(session, [pt]));
    }
    case "Text":
      return commitOut({ createAction: { kind: "text", points: [pt], text: optVal(session.options, ["Text"]) ?? "Label", textContent:placedTextContent(session) }, logMessage: `Text: ${optVal(session.options, ["Text"]) ?? "Label"}` });
    case "Leader":
      if (picked.length < 2) return continueOut(cloneSession(session, picked));
      return commitOut({ createAction: { kind: "leader", points: picked.slice(0, 2), text: optVal(session.options, ["Text"]) ?? "Note" }, logMessage: "Leader created." });
    case "DimContinue": {
      if(!session.dimensionChainPlacing){
        if(!pt.every(Number.isFinite)||session.pickedPoints.some(p=>dist(p,pt)<=1e-9))return continueOut(session,{logMessage:"Choose a distinct reference point."});
        return continueOut(cloneSession(session,picked));
      }
      const geometry=session.dimensionEdit?repositionDimensionChain(session.dimensionEdit.geometry,vec(pt)):makeDimensionChain(session.pickedPoints.map(vec),vec(pt),session.dimensionPlane??WORLD_TOP_CPLANE,dimensionDirection(optVal(session.options,["Direction"])));
      if(!geometry)return continueOut(session,{logMessage:"The references have no distinct projected intervals."});
      return commitOut({createAction:{kind:"dim_chain",points:picked,dimensionGeometry:geometry,editDimensionId:session.dimensionEdit?.id},logMessage:`DimContinue: ${geometry.points.length-1} adjacent dimensions.`});
    }
    case "Dim": case "DimAligned": {
      if (picked.length < 3) return continueOut(cloneSession(session, picked));
      const geometry=makeDimensionChain(picked.slice(0,2).map(vec),vec(picked[2]),session.dimensionPlane??WORLD_TOP_CPLANE,cmd==="DimAligned"?"aligned":"auto");
      if(!geometry)return continueOut(cloneSession(session),{logMessage:"Pick distinct dimension references."});
      return commitOut({ createAction: { kind: cmd === "DimAligned" ? "dim_aligned" : "dim", points: picked.slice(0, 3),dimensionGeometry:geometry }, logMessage: `${cmd}: dimension added.` });
    }
    case "PointLight": case "Spotlight": case "DirectionalLight": case "LinearLight": case "RectangularLight": {
      const kind = cmd as SceneLightKind;
      const required = kind === "PointLight" ? 1 : kind === "RectangularLight" ? 3 : 2;
      if (!pt.every(Number.isFinite) || (picked.length === 2 && !validRhinoLineLength(dist(picked[0]!, pt))))
        return continueOut(session, {logMessage:"Pick distinct light points."});
      if (picked.length < required) return continueOut(cloneSession(session,picked));
      const light = lightPlacement(kind,picked,session.rectanglePlane??WORLD_TOP_CPLANE);
      if (!light) return continueOut(session,{logMessage:"Pick distinct non-collinear light points."});
      const actionKind = {PointLight:"point_light",Spotlight:"spotlight",DirectionalLight:"directional_light",LinearLight:"linear_light",RectangularLight:"rectangular_light"} as const;
      return commitOut({createAction:{kind:actionKind[kind],points:picked,light},logMessage:`${cmd} created.`});
    }
    case "ExtrudeCrv": return commitFromPoints(session, [pt], activeLayer);
    default: return continueOut(cloneSession(session, picked));
  }
}

function previewGhostMesh(mesh: TriMeshData): TriMeshData {
  const m: TriMeshData = { ...mesh, id: `${mesh.id}-preview`, positions: mesh.positions.map(copyPt), normals: mesh.normals.map(copyPt), indices: [...mesh.indices], edges: mesh.edges.map(copyPt), color: [...mesh.color] as [number, number, number] };
  return m;
}
function targetMeshes(s: InteractiveSessionState, allMeshes: TriMeshData[]): TriMeshData[] {
  if (s.exactGhostMesh) return [s.exactGhostMesh];
  if (s.selectedTargetIds.length === 0) return [];
  const set = new Set(s.selectedTargetIds);
  return allMeshes.filter((m) => set.has(m.id));
}
function ghostPrimitive(mesh: TriMeshData, name: string): TriMeshData {
  mesh.name = name; mesh.id = "interactive-preview"; mesh.layer = "Preview"; mesh.color = [94, 234, 212];
  return mesh;
}

export function computeInteractivePreview(
  session: InteractiveSessionState, cursorPoint: Pt, allMeshes: TriMeshData[], allCurves: CurveData[] = [],
  units: RhinoUnitSystem = "m",
): InteractivePreview {
  const cmd = canonical(session.commandName);
  const cursor = copyPt(cursorPoint);
  // A native Copy has one leased source and independent translations, not one
  // freshly cloned tessellation per station per pointer move.
  if(cmd==="Copy"&&session.exactGhostMesh){
    const base=session.pickedPoints[0];
    if(!base)return {curves:[],meshes:[],guideLines:[],markers:[]};
    return {curves:[],meshes:[],markers:[],guideLines:[{from:base,to:cursor,dashed:true}],
      exactCopyGhost:{source:session.exactGhostMesh,cursor,picked:session.pickedPoints},
      dimensionLabel:`L ${fmt(dist(base,cursor))} ∠ ${fmt(angleDeg(sub(cursor,base)))}°`,dimensionAnchor:cursor};
  }
  const picked = session.pickedPoints.map(copyPt);
  const out: InteractivePreview = { curves: [], meshes: [], guideLines: [], markers: picked.map(copyPt) };
  const p0 = picked[0]; const p1 = picked[1];
  const guide = (from: Pt, to: Pt, dashed = true) => out.guideLines.push({ from: copyPt(from), to: copyPt(to), dashed });
  const labelAt = (text: string, anchor: Pt) => { out.dimensionLabel = text; out.dimensionAnchor = copyPt(anchor); };
  const cen = centerYes(session);

  if(cmd==="Align"){
    const line=exactAlignPreviewGuideV2(session,cursor);if(line)out.guideLines.push(line);return out;
  }
  if(session.exactBoxPlane&&cmd==="Box"){
    if(!p0)return out;
    const plane=session.exactBoxPlane,base=orientedBoxBase(plane,p0,p1??cursor,cen);
    if(!base)return out;
    const corners=[[-1,-1],[1,-1],[1,1],[-1,1]].map(([u,v])=>boxOffset(plane,base.base,u!*base.width/2,v!*base.depth/2));
    corners.forEach((a,i)=>guide(a,corners[(i+1)%4]!,false));
    if(!p1){guide(p0,cursor);labelAt("W "+formatMeasurement(base.width,1,units)+" × D "+formatMeasurement(base.depth,1,units),cursor);return out;}
    const pick=orientedBoxPick(plane,p0,p1,cursor,cen);
    if(pick){guide(p1,cursor);labelAt("H "+formatMeasurement(pick.signed,1,units),cursor);}
    return out;
  }
  if (session.exactArray && (!session.exactArray.alive()||session.exactArray.nativePreviewActive?.())) return {...out,markers:[]};
  if (session.unitCell) {
    const cell = session.unitCell;
    const diagonal=p1??cursor, heightHover=session.stepIndex===5?cursor:undefined;
    if (p0) {
      guide(p0,diagonal);
      if(session.exactArray) {
        if(heightHover)guide(p0,heightHover);
        const values=cellSpacings(cell,p0,diagonal,heightHover);
        labelAt(["X","Y","Z"].flatMap((axis,i)=>cell.counts[i]>1&&(i!==2||p1)
          ? [axis+" "+formatMeasurement(values[i],1,units)] : []).join(" · "),heightHover??diagonal);
      }
    }
    const offsets=cellOffsets(cell,p0,diagonal,heightHover);
    if(session.exactArray&&offsets.length+1>(session.exactArray.previewMaxItems??Infinity)){
      labelAt((out.dimensionLabel?out.dimensionLabel+" · ":"")+"Array: guide only, "+offsets.length*(session.exactArray.targetCount??0)+" planned copies",heightHover??diagonal);
      return out;
    }
    for (const translate of offsets) {
      for (const mesh of cell.meshes) out.meshes.push(previewGhostMesh(transformMeshLocal(mesh,{translate})));
      for (const curve of cell.curves) out.curves.push(translateCurve(curve,translate));
    }
    return out;
  }
  if (session.chamferPick || session.filletPick) return out;
  if (session.chamferCorner) {
    const result = previewChamfer(session);
    if (result.ok) {
      out.curves.push(result.chamfer);
      if (session.chamferCorner.values.trim) out.curves.push(...result.lines);
      const p = result.intersection;
      labelAt(`A ${session.options.DistanceA} / B ${session.options.DistanceB}`, [p.x,p.y,p.z]);
    } else labelAt(result.error,cursor);
    return out;
  }
  if (session.filletLines) {
    const result = previewFillet(session);
    if (result.ok) {
      out.curves.push(result.arc);
      if (session.options.Trim === "Yes") out.curves.push(...result.lines);
      labelAt(`R ${session.options.Radius}`, [result.center.x, result.center.y, result.center.z]);
    } else labelAt(result.error, cursor);
    return out;
  }
  switch (cmd) {
    case "Rectangle": case "Plane": {
      if (!p0) break;
      if (cmd === "Rectangle" && rect3PointYes(session)) {
        if (!p1) {
          guide(p0, cursor);
          labelAt(`L ${fmt(dist(p0, cursor))}`, cursor);
          break;
        }
        const r = rect3PointCorners(p0, p1, cursor);
        if (r) {
          out.curves.push({ kind: "Rectangle", closed: true, points: r.corners.map(vec) });
          guide(p1, r.corners[2]);
          labelAt(`W ${fmt(r.w)} × D ${fmt(r.d)}`, cursor);
        } else {
          guide(p0, p1);
        }
        break;
      }
      const frame = cmd === "Rectangle" ? session.rectanglePlane : undefined;
      const cur: Pt = cen && !frame ? [2 * p0[0] - cursor[0], 2 * p0[1] - cursor[1], p0[2]] : cursor;
      const framed = frame && framedRectangle(frame,p0,cur,cen);
      const r = framed ?? rectCorners(p0, cur, cen);
      out.curves.push(framed?.curve ?? rectCurve(p0, cur, cen));
      guide(p0, cur);
      if (cmd === "Plane" && r.w > 1e-12 && r.d > 1e-12) {
        out.meshes.push(ghostPrimitive(createPrimitiveMesh("plane", { width: r.w, depth: r.d, center: [r.cx, r.cy, p0[2]] }), "Plane"));
      }
      labelAt(`W ${fmt(r.w)} × D ${fmt(r.d)}`, cursor);
      break;
    }
    case "Box": {
      if (!p0) break;
      if (picked.length === 1 && p0) {
        let cur: Pt;
        if (session.options.__boxLength) {
          const l = Number.parseFloat(session.options.__boxLength);
          const wRaw = cursor[1] - p0[1];
          const w = Math.abs(wRaw) > 1e-12 ? wRaw : l;
          cur = cen ? [p0[0] + l / 2, p0[1] + w / 2, p0[2]] : [p0[0] + l, p0[1] + w, p0[2]];
        } else {
          cur = cen ? [2 * p0[0] - cursor[0], 2 * p0[1] - cursor[1], p0[2]] : cursor;
        }
        const r = rectCorners(p0, cur, cen);
        out.curves.push(rectCurve(p0, cur, cen)); guide(p0, cur);
        labelAt(`W ${fmt(r.w)} × D ${fmt(r.d)}`, cursor);
      } else if (p0 && p1) {
        const r = rectCorners(p0, p1, cen);
        const h = Math.abs(cursor[2] - p0[2]);
        out.curves.push(rectCurve(p0, p1, cen));
        if (!exactPrimitiveOwner(session) && r.w > 1e-12 && r.d > 1e-12 && h > 1e-12) {
          out.meshes.push(ghostPrimitive(createPrimitiveMesh("box", { width: r.w, depth: r.d, height: h, center: [r.cx, r.cy, (p0[2] + cursor[2]) / 2] }), "Box"));
        }
        guide(p1, [p1[0], p1[1], cursor[2]]);
        labelAt(`W ${fmt(r.w)} × D ${fmt(r.d)} × H ${fmt(h)}`, cursor);
      }
      break;
    }
    case "Circle": {
      if (!p0) break;
      const radius = dist(p0, cursor);
      if (radius > 1e-12) out.curves.push(createCurvePrimitive("circle", { center: p0, radius }));
      guide(p0, cursor); labelAt(`R ${fmt(radius)}`, cursor);
      break;
    }
    case "Sphere": {
      if (!p0) break;
      const radius = dist(p0, cursor);
      if (radius > 1e-12) out.meshes.push(ghostPrimitive(createPrimitiveMesh("sphere", { radius, center: p0 }), "Sphere"));
      guide(p0, cursor); labelAt(`R ${fmt(radius)}`, cursor);
      break;
    }
    case "Torus": {
      if (!p0) break;
      const major = dist(p0, cursor);
      const minorRaw = optVal(session.options, ["MinorRadius", "Minor", "minorRadius"]);
      const minorParsed = minorRaw ? Number.parseFloat(minorRaw) : 3;
      const minor = Number.isFinite(minorParsed) && minorParsed > 1e-12 ? minorParsed : 3;
      if (major > 1e-12) out.meshes.push(ghostPrimitive(createPrimitiveMesh("torus", { majorRadius: major, minorRadius: minor, center: p0 }), "Torus"));
      guide(p0, cursor); labelAt(`R ${fmt(major)} × r ${fmt(minor)}`, cursor);
      break;
    }
    case "Cylinder": case "Cone": {
      if (!p0) break;
      if (picked.length === 1) {
        const radius = distXY(p0, cursor);
        if (radius > 1e-12) out.curves.push(createCurvePrimitive("circle", { center: p0, radius }));
        guide(p0, cursor); labelAt(`R ${fmt(radius)}`, cursor);
      } else if (p1) {
        const radius = distXY(p0, p1);
        const h = Math.abs(cursor[2] - p0[2]);
        if (radius > 1e-12) out.curves.push(createCurvePrimitive("circle", { center: p0, radius }));
        if (radius > 1e-12 && h > 1e-12) {
          const base: Pt = [p0[0], p0[1], Math.min(p0[2], cursor[2])];
          out.meshes.push(ghostPrimitive(createPrimitiveMesh(cmd === "Cylinder" ? "cylinder" : "cone", { radius, height: h, base }), cmd));
        }
        guide(p0, [p0[0], p0[1], cursor[2]]);
        labelAt(`R ${fmt(radius)} × H ${fmt(h)}`, cursor);
      }
      break;
    }
    case "Line": {
      if (!p0) break;
      const length = dist(p0, cursor);
      if (!session.sketchPencil && !validRhinoLineLength(length)) break;
      out.curves.push(createCurvePrimitive("line", { from: p0, to: cursor }));
      guide(p0, cursor);
      labelAt(`L ${fmt(length)} ∠ ${fmt(angleDeg(sub(cursor, p0)))}°`, cursor);
      break;
    }
    case "Polyline": case "InterpCrv": {
      if (picked.length === 0) break;
      const last = picked[picked.length - 1] as Pt;
      const first = picked[0] as Pt;
      const closes = cmd === "Polyline" && !session.facePlane && picked.length>=3
        && dist(first,cursor)<=1e-9 && picked.some(p=>dist(first,p)>1e-9 && dist(last,p)>1e-9);
      const sameLast = cmd === "Polyline" && dist(last,cursor)<=1e-9;
      const pts = closes || sameLast ? picked : [...picked, cursor];
      if(pts.length>=2)out.curves.push(cmd === "Polyline" ? { points: pts.map(vec), closed: closes, kind: "Polyline" } : smoothCurve(pts, false, "Nurbs"));
      guide(last, cursor);
      labelAt(`L ${fmt(dist(last, cursor))} ∠ ${fmt(angleDeg(sub(cursor, last)))}°`, cursor);
      break;
    }
    case "ArcCenter": case "Pie": {
      const frame=session.centerArcPlane;
      if(!frame||!p0||!arcPointOnPlane(frame,cursor))break;
      const direction=centerArcDirection(session);
      guide(p0,cursor);
      if(!p1){labelAt(`R ${fmt(dist(p0,cursor))}`,cursor);break;}
      const arc=centerArcOnPlane(frame,p0,p1,cursor,direction,cmd==="Pie");
      if(!arc)break;
      out.curves.push(arc.curve);
      labelAt(`R ${fmt(arc.radius)} · ${fmt(Math.abs(arc.sweepRadians)*180/Math.PI)}° ${direction}`,cursor);
      break;
    }
    case "Arc": {
      if (picked.length === 0) break;
      if (picked.length === 1 && p0) {
        guide(p0, cursor); labelAt(`L ${fmt(dist(p0, cursor))}`, cursor);
      } else if (p0 && p1) {
        const through = !cen && arcThroughYes(session);
        const curve = cen ? arcFromCenter(p0, p1, cursor) : through ? arc3Point(p0, cursor, p1) : arc3Point(p0, p1, cursor);
        out.curves.push(curve); guide(p1, cursor);
        const c = cen ? p0 : through ? circumcenter(p0, cursor, p1) : circumcenter(p0, p1, cursor);
        labelAt(c ? `R ${fmt(dist(c, p0))}` : "", cursor);
      }
      break;
    }
    case "Polygon": {
      if (!p0) break;
      const radius = dist(p0, cursor);
      if (radius > 1e-12) out.curves.push(createCurvePrimitive("polygon", { center: p0, radius, sides: sidesOf(session) }));
      guide(p0, cursor); labelAt(`R ${fmt(radius)}`, cursor);
      break;
    }
    case "Move": case "Copy": {
      if (!p0) break;
      const base = p0;
      const translate = sub(cursor, base);
      if (session.componentTransform) {
        out.meshes.push(...session.componentTransform.preview({translate}).map(previewGhostMesh));
      } else {
        for (const m of targetMeshes(session, allMeshes)) {
          out.meshes.push(previewGhostMesh(transformMeshLocal(m, { translate })));
        }
        const ids = new Set(session.selectedTargetIds);
        for (const c of allCurves) {
          if (c.id && ids.has(c.id)) out.curves.push(translateCurve(c,translate));
        }
      }
      guide(base, cursor);
      labelAt(`L ${fmt(dist(base, cursor))} ∠ ${fmt(angleDeg(sub(cursor, base)))}°`, cursor);
      break;
    }
    case "Rotate": {
      if (!p0) break;
      if (!p1) {
        guide(p0, cursor);
        break;
      }
      const deg = normalizeSignedAngleDeg(turnDirection(session, sub(cursor, p0)) - turnDirection(session, sub(p1, p0)));
      const plane = session.viewportPointFrame?.plane;
      const matrix = plane ? polarMatrix(cplaneZAxis(plane), deg) : undefined;
      const ids = new Set(session.selectedTargetIds);
      for (const curve of allCurves) {
        if (curve.id && ids.has(curve.id)) {
          out.curves.push(matrix ? polarCurve(curve, { pivot: p0, scaleMatrix: matrix }) : rotateCurve(curve, p0, deg));
        }
      }
      for (const m of targetMeshes(session, allMeshes)) {
        const transform = matrix
          ? { scaleMatrix: matrix, pivot: p0 }
          : { rotateDeg: [0, 0, deg] as Pt, pivot: p0 };
        out.meshes.push(previewGhostMesh(transformMeshLocal(m, transform)));
      }
      guide(p0, p1);
      guide(p0, cursor);
      labelAt(`∠ ${fmt(deg)}°`, cursor);
      break;
    }
    case "Rotate3D": {
      if (!p0) break;
      if (!p1) {
        guide(p0, cursor);
        labelAt(`Axis L ${fmt(dist(p0, cursor))}`, cursor);
        break;
      }
      guide(p0, p1);
      const u = normPt(sub(p1, p0), [0, 0, 1]);
      const p2 = picked[2];
      if (!p2) {
        const along = dot(sub(cursor, p0), u);
        const foot: Pt = [p0[0] + u[0] * along, p0[1] + u[1] * along, p0[2] + u[2] * along];
        guide(foot, cursor);
        break;
      }
      const along = dot(sub(p2, p0), u);
      const axisFoot: Pt = [p0[0] + u[0] * along, p0[1] + u[1] * along, p0[2] + u[2] * along];
      const deg = axisSignedAngleDeg(p0, p1, p2, cursor) ?? 0;
      const matrix = polarMatrix(u, deg);
      const ids = new Set(session.selectedTargetIds);
      for (const curve of allCurves) {
        if (curve.id && ids.has(curve.id)) out.curves.push(polarCurve(curve, { pivot: p0, scaleMatrix: matrix }));
      }
      for (const m of targetMeshes(session, allMeshes)) {
        out.meshes.push(previewGhostMesh(transformMeshLocal(m, { scaleMatrix: matrix, pivot: p0 })));
      }
      guide(axisFoot, p2);
      guide(axisFoot, cursor);
      labelAt(`∠ ${fmt(deg)}°`, cursor);
      break;
    }
    case "Scale": {
      if (!p0) break;
      if (picked.length === 1) {
        guide(p0, cursor);
        labelAt(`L ${fmt(dist(p0, cursor))}`, cursor);
        break;
      }
      const l1 = dist(p0, p1 as Pt);
      const f = l1 >= 1e-12 ? dist(p0, cursor) / l1 : 1;
      const ids = new Set(session.selectedTargetIds);
      for (const curve of allCurves) {
        if (curve.id && ids.has(curve.id)) out.curves.push(scaleCurve(curve,p0,f));
      }
      for (const m of targetMeshes(session, allMeshes)) {
        out.meshes.push(previewGhostMesh(transformMeshLocal(m, { scale: [f, f, f], pivot: p0 })));
      }
      guide(p0, p1 as Pt);
      guide(p0, cursor);
      labelAt(`Scale ×${fmt2(f)}`, cursor);
      break;
    }
    case "Scale1D": {
      if (!p0) break;
      const factor = session.options.__scaleFactor;
      if (!p1 && factor === undefined) {
        guide(p0, cursor);
        labelAt(`L ${fmt(dist(p0, cursor))}`, cursor);
        break;
      }
      const ref = p1 ?? cursor;
      const result = scale1D(p0, ref, cursor, factor);
      if (!result) break;
      const { u, f, end, refLen, targetLen, label } = result;
      const hideExactGhost = !!session.exactGhostMesh && f <= 1e-12;
      if (!hideExactGhost) {
        if (session.componentTransform) {
          const delta = componentScale1D(p0, u, f, copyYes(session));
          out.meshes.push(...session.componentTransform.preview(delta).map(previewGhostMesh));
        } else {
          for (const m of targetMeshes(session, allMeshes)) {
            out.meshes.push(previewGhostMesh(scaleMeshAlongAxis(m, p0, u, f)));
          }
          const ids = new Set(session.selectedTargetIds);
          for (const c of allCurves) {
            if (c.id && ids.has(c.id)) out.curves.push(scaleCurveAlongAxis(c, p0, u, f));
          }
        }
      }
      guide(p0, ref);
      guide(p0, end, false);
      if (factor === undefined && dist(cursor, end) > 1e-4) {
        guide(cursor, end, false);
      }
      out.markers.push(end);
      labelAt(`Scale1D ×${label} (L0 ${fmt(refLen)}, L1 ${fmt(targetLen)})`, end);
      break;
    }
    case "Scale2D": {
      if (!p0) break;
      if (picked.length === 1) {
        guide(p0, cursor);
        labelAt(`L ${fmt(scalePlaneLength(session,p0,cursor))}`, cursor);
        break;
      }
      const l1=scalePlaneLength(session,p0,p1 as Pt);
      const f=l1>1e-9?scalePlaneLength(session,p0,cursor)/l1:1;
      const ids = new Set(session.selectedTargetIds);
      if (unsupportedScale2D(allCurves,ids)) break;
      for (const curve of allCurves) {
        if (curve.id && ids.has(curve.id)) out.curves.push(scaleCurve(curve,p0,f,true));
      }
      const plane=session.viewportPointFrame?.plane;
      for (const m of targetMeshes(session, allMeshes)) {
        const ghost=plane?scaleMeshAlongAxis(scaleMeshAlongAxis(m,p0,plane.xAxis,f),p0,plane.yAxis,f)
          :transformMeshLocal(m,{scale:[f,f,1],pivot:p0});
        out.meshes.push(previewGhostMesh(ghost));
      }
      guide(p0, p1 as Pt);
      guide(p0, cursor);
      labelAt(`Scale2D ×${fmt2(f)}`, cursor);
      break;
    }
    case "Mirror": {
      if (!p0) break;
      if(!distinctPlanarDirection(session,p0,cursor))break;
      const nrm = mirrorNormalFrom(p0, cursor, session.viewportPointFrame?.plane);
      const ids = new Set(session.selectedTargetIds);
      for (const curve of allCurves) {
        if (curve.id && ids.has(curve.id)) out.curves.push(mirrorCurve(curve,p0,nrm));
      }
      for (const m of targetMeshes(session, allMeshes)) {
        out.meshes.push(previewGhostMesh(transformMeshLocal(m, { mirrorNormal: nrm, pivot: p0 })));
      }
      guide(p0, cursor, false); labelAt("Mirror", cursor);
      break;
    }
    case "Distance": {
      if (!p0) break;
      guide(p0, cursor, false);
      labelAt(`L ${formatMeasurement(dist(p0, cursor), 1, units)}`, cursor);
      break;
    }
    case "Angle":
      if (p0 && (p1 || cursor.every(Number.isFinite))) guide(p0, p1 ?? cursor, false);
      if (picked[2] && cursor.every(Number.isFinite)) guide(picked[2], cursor, false);
      break;
    case "ArrayLinear": {
      const count = linearArrayCount(session);
      if (!count || !p0) break;
      const end = p1 ?? cursor;
      const step = linearArrayStep(p0, end, count);
      if (!step) break;
      const targets = session.exactArray?.meshes ?? targetMeshes(session, allMeshes);
      const ids = new Set(session.selectedTargetIds);
      const curves = session.exactArray?.curves ?? allCurves.filter(c => c.id && ids.has(c.id));
      guide(p0, end);
      if(session.exactArray&&count>(session.exactArray.previewMaxItems??Infinity)){
        labelAt("ArrayLinear: guide only, "+(count-1)*(session.exactArray.targetCount??0)+" planned copies · step "+fmt(dist(p0,end)),end);
        break;
      }
      if (!linearPreviewFits(count, targets, curves)) {
        labelAt("ArrayLinear: reduce the count or selection to preview every copy.", end);
        break;
      }
      for (let k = 1; k < count; k++) {
        const translate: Pt = [step[0]*k, step[1]*k, step[2]*k];
        for (const m of targets) out.meshes.push(previewGhostMesh(transformMeshLocal(m, { translate })));
        for (const c of curves) out.curves.push(translateCurve(c,translate));
      }
      labelAt(`ArrayLinear x${count} - step ${fmt(dist(p0, end))}`, end);
      break;
    }
    case "ArrayPolar": {
      if (!p0) break;
      const count = arrayPolarCount(session); const angle = arrayPolarAngle(session);
      if (session.exactArray && session.stepIndex!==3) break;
      const targets = session.exactArray?.meshes ?? targetMeshes(session, allMeshes);
      const ids = new Set(session.selectedTargetIds);
      const curves = session.exactArray?.curves ?? allCurves.filter(c=>c.id && ids.has(c.id));
      const vertices = targets.reduce((sum,m)=>sum+m.positions.length,0) + curves.reduce((sum,c)=>sum+c.points.length,0);
      if(session.exactArray&&count>(session.exactArray.previewMaxItems??Infinity)){
        guide(p0,cursor,false);
        labelAt("ArrayPolar: guide only, "+(count-1)*(session.exactArray.targetCount??0)+" planned copies · "+fmt(angle)+"°",cursor);
        break;
      }
      const budget = session.exactArray ? count-1 : Math.min(512 / Math.max(1,targets.length+curves.length),200000 / Math.max(1,vertices));
      const angles = polarTransforms(p0,count,angle,budget,session.polarNormal);
      for (const transform of angles) {
        for (const m of targets) out.meshes.push(previewGhostMesh(transformMeshLocal(m,transform)));
        for (const c of curves) out.curves.push(polarCurve(c,transform));
      }
      guide(p0, cursor, false);
      const detail = angles.length < count - 1 ? ` (preview: ${angles.length}/${count - 1} copies)` : "";
      labelAt(`ArrayPolar x${count} - ${fmt(angle)}°${detail}`, cursor);
      break;
    }
    case "Dot": {
      const label = dotText(session);
      if (!session.editDotId && label && session.pickedPoints.length === 0) labelAt(label, cursor);
      break;
    }
    case "Text": {
      const content=placedTextContent(session);
      if(content)out.textAnnotation={...content,insertion:{x:cursor[0],y:cursor[1],z:cursor[2]}};
      else labelAt(optVal(session.options, ["Text"]) ?? "Label", cursor);
      break;
    }
    case "Leader": {
      if (!p0) break;
      guide(p0, cursor, false);
      labelAt(optVal(session.options, ["Text"]) ?? "Note", cursor);
      break;
    }
    case "DimContinue": {
      if(!picked.length)break;
      if(!session.dimensionChainPlacing){for(let i=1;i<picked.length;i++)guide(picked[i-1],picked[i]);guide(picked[picked.length-1],cursor);break;}
      const geometry=session.dimensionEdit?repositionDimensionChain(session.dimensionEdit.geometry,vec(cursor)):makeDimensionChain(picked.map(vec),vec(cursor),session.dimensionPlane??WORLD_TOP_CPLANE,dimensionDirection(optVal(session.options,["Direction"])));
      if(geometry){const layout=dimensionChainLayout(geometry,session.dimensionStyle??DEFAULT_DIMENSION_STYLE);const tuple=(p:Vec3):Pt=>[p.x,p.y,p.z];
        for(const [a,b] of layout.segments)guide(tuple(a),tuple(b),false);labelAt(layout.labels.map(l=>l.text).join(" | "),cursor);}
      break;
    }
    case "Dim": case "DimAligned": {
      if (!p0) break;
      if (p1) {
        guide(p0, cursor); guide(p1, cursor);
        labelAt(`Dim L ${fmt(dist(p0, p1))}`, cursor);
      } else {
        guide(p0, cursor);
        labelAt(`Dim L ${fmt(dist(p0, cursor))}`, cursor);
      }
      break;
    }
    case "PointLight": {
      guide(cursor, [cursor[0], cursor[1], 0], false);
      labelAt(`PointLight Z ${fmt(cursor[2])}`, cursor);
      break;
    }
    case "Spotlight": case "DirectionalLight": {
      if (!p0) break;
      if (validRhinoLineLength(dist(p0,cursor)))guide(p0,cursor,false);
      labelAt(cmd,cursor);break;
    }
    case "LinearLight": {
      if(!p0)break;
      const placed=lightPlacement("LinearLight",[p0,cursor],session.rectanglePlane??WORLD_TOP_CPLANE);
      if(placed?.up&&placed.height){
        const signedHalf=placed.up.map(v=>v*placed.height!/2) as Pt;
        const corners=[add(p0,signedHalf),add(cursor,signedHalf),sub(cursor,signedHalf),sub(p0,signedHalf)];
        corners.forEach((p,i)=>guide(p,corners[(i+1)%4]!,false));
        labelAt(`L ${formatMeasurement(placed.width!,1,units)}`,cursor);
      }
      break;
    }
    case "RectangularLight": {
      if(!p0)break;
      if(!p1){guide(p0,cursor,false);break;}
      const rect=rect3PointCorners(p0,p1,cursor);
      if(rect){rect.corners.forEach((p,i)=>guide(p,rect.corners[(i+1)%4]!,false));
        labelAt(`W ${formatMeasurement(rect.w,1,units)} × H ${formatMeasurement(rect.d,1,units)}`,cursor);}
      break;
    }
    case "ExtrudeCrv": {
      const src = session.sourceCurve;
      if (!src || src.points.length === 0) break;
      const baseZ = session.pickConstraint.kind === "height" ? session.pickConstraint.basePoint[2] : (src.points[0] as Vec3).z;
      const h = extrusionOffset(baseZ, cursor[2]);
      if (Math.abs(h) > 1e-12) {
        const built = extrudeCurveLocal(src, h);
        if (built.positions.length) out.meshes.push(ghostPrimitive(built, "ExtrudeCrv"));
      }
      const f = src.points[0] as Vec3;
      guide([f.x, f.y, f.z], [f.x, f.y, cursor[2]], false);
      labelAt(`H ${formatMeasurement(h, 1)}`, cursor);
      break;
    }
    default: break;
  }
  return out;
}
const NUM_RE = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/;
function parseCoordinateLengths(text: string, units: RhinoUnitSystem): number[] | null {
  const input = text.trim();
  if (!input || input.split(",").some(part => !part.trim())) return null;
  const parts = input.replace(/([\d.])\s+(?=(?:mm|cm|m|ft|in)\b)/gi, "$1").split(/[\s,]+/);
  if (parts.length < 2 || parts.length > 3) return null;
  // Existing unsuffixed tuples are world metres; unit-bearing tuples may mix document and explicit units.
  const tupleUnit = parts.every(part => NUM_RE.test(part)) ? "m" : units;
  const lengths = parts.map(part => parseModelLength(part, tupleUnit));
  return lengths.every(part => part !== null) ? lengths : null;
}
function parseLengthPair(text: string, units: RhinoUnitSystem): [number, number] | null {
  const parts = text.replace(/([\d.])\s+(?=(?:mm|cm|m|ft|in)\b)/gi, "$1").split(/[\s,]+/).filter(Boolean);
  if (parts.length !== 2) return null;
  const a = parseModelLength(parts[0]!, units);
  const b = parseModelLength(parts[1]!, units);
  return a !== null && b !== null && Number.isFinite(a) && Number.isFinite(b) ? [a, b] : null;
}
function pointFromNums(nums: number[], s: InteractiveSessionState, cursor: Pt): Pt {
  const last = s.pickedPoints[s.pickedPoints.length - 1];
  return [nums[0] as number, nums[1] as number, nums[2] ?? (last ? last[2] : cursor[2])];
}
function directDistancePoint(s: InteractiveSessionState, cursor: Pt, value: number, fromLast = true): Pt | null {
  const cmd = canonical(s.commandName);
  const isCopyOrMove = cmd === "Copy" || cmd === "Move";
  const base = isCopyOrMove ? s.pickedPoints[0] : fromLast ? s.pickedPoints[s.pickedPoints.length - 1] : s.pickedPoints[0];
  if (!base) return null;
  const d = sub(cursor, base); const len = Math.hypot(d[0], d[1], d[2]);
  const dir: Pt = len < 1e-12 ? [1, 0, 0] : [d[0] / len, d[1] / len, d[2] / len];
  return [base[0] + dir[0] * value, base[1] + dir[1] * value, base[2] + dir[2] * value];
}

function blockPlacementOutcome(session:InteractiveSessionState,name:"Block"|"Insert",key:string,value:string) {
  return commitOut({blockAction:{name,options:{...session.options,[key]:value},point:session.pickedPoints[0]!,
    ids:[...session.selectedTargetIds]}});
}

export function applyInteractiveTextInput(
  session: InteractiveSessionState, rawText: string, cursorPoint: Pt, activeLayer: string, allMeshes: TriMeshData[],
  units: RhinoUnitSystem = "m",
): SessionStepOutcome {
  const text = rawText.trim();
  if (canonical(session.commandName) === "Dot") {
    // Use an explicit world/relative prefix or a comma-delimited tuple to
    // disambiguate point input. A single number is valid annotation text.
    const coord = /^(w|r|@)?\s*([+-]?(?:\d+\.?\d*|\.\d+)\s*,\s*[+-]?(?:\d+\.?\d*|\.\d+)(?:\s*,\s*[+-]?(?:\d+\.?\d*|\.\d+))?)$/i.exec(text);
    if (coord && !session.editDotId && !session.pickedPoints.length) {
      const [x, y, z = 0] = coord[2]!.split(",").map(Number);
      const relative = /^[r@]$/i.test(coord[1] ?? "");
      return applyInteractivePoint(session, relative ? add(cursorPoint, [x!, y!, z]) : [x!, y!, z], activeLayer, allMeshes, units);
    }
    const label = text.replace(/^Text\s*=\s*/i, "").trim();
    if (!label) return continueOut(session, { logMessage: session.prompt });
    if (session.editDotId) return commitOut({ editDot: { id: session.editDotId, text: label } });
    const anchor = session.pickedPoints[0];
    if (anchor) return placeDot(anchor, label);
    const next = cloneSession(session);
    for (const key of Object.keys(next.options)) if (key.toLowerCase() === "text") delete next.options[key];
    next.options.Text = label;
    return continueOut(next);
  }
  if (session.unitCell) return !text ? finishInteractiveSession(session,activeLayer) : textCell(session,text,units);
  if (session.cellPostSelect && text) return {status:"continue",session,logMessage:session.prompt};
  const cursor = copyPt(cursorPoint);
  if (canonical(session.commandName) === "Angle" && !/^(u|undo)$/i.test(text)) {
    return text ? continueOut(session, { logMessage: "Angle: pick points in the viewport. Typed points and options are not supported." })
      : finishInteractiveSession(session, activeLayer);
  }
  if (!text) {
    return canonical(session.commandName) === "ArrayLinear" || isYes(session.options.__selecting) || session.canFinishWithEnter || shouldCommitDefaultOnEmptyEnter(session)
      ? finishInteractiveSession(session, activeLayer)
      : cancelOut(`${canonical(session.commandName)} cancelled.`);
  }
  if (session.chamferPick || session.chamferCorner) return changeChamfer(session, text, units);
  if (session.filletLines || session.filletPick) return changeFillet(session, text, units);
  const lower = text.toLowerCase();
  const cmd = canonical(session.commandName);
  if (cmd === "Block") {
    const named=/^name\s*=\s*(.+)$/i.exec(text);
    if(named)return continueOut({...session,options:{...session.options,Name:named[1]!.trim()}});
    if(isYes(session.options.__selecting))return continueOut(session);
    const parts=text.replace(/^w(?=\s*[+-]?[.\d])/i,"").split(",");
    const xyz=parts.map(p=>parseModelLength(p,units));
    return xyz.length===3&&xyz.every(v=>v!==null)?applyInteractivePoint(session,xyz as Pt,activeLayer,allMeshes,units):continueOut(session,{logMessage:session.prompt});
  }
  if (cmd === "Insert") {
    if (isYes(session.options.__selecting)) return continueOut(session);
    if (cmd === "Insert" && !session.options.Name)
      return continueOut({...session, options:{...session.options,Name:text.replace(/^name\s*=\s*/i,"")}});
    if (!session.pickedPoints.length) return continueOut(session);
    const scale = !session.options.Scale;
    const input = text.replace(scale ? /^scale\s*=\s*/i : /^(angle|rotation)\s*=\s*/i,"").trim();
    const n = Number(input);
    if (!input || !Number.isFinite(n) || (scale && n<=0)) return continueOut(session,{logMessage:session.prompt});
    return scale ? continueOut({...session,options:{...session.options,Scale:String(n)}})
      : blockPlacementOutcome(session,"Insert","Angle",String(n));
  }

  if((cmd==="ArcCenter"||cmd==="Pie")&&/^(?:direction\s*=|cw$|ccw$)/i.test(text)){
    const direction=readCenterArcDirection(text.replace(/^direction\s*=\s*/i,""));
    if(!direction)return continueOut(session,{logMessage:`${cmd}: Direction accepts CW or CCW only.`});
    const next=cloneSession(session);
    next.options.Direction=direction;
    return continueOut(next,{logMessage:`${cmd}: Direction=${direction}`});
  }
  if (cmd==="ArrayPolar" && session.exactArray && !isYes(session.options.__selecting)) {
    if (/^rotate\s*=\s*yes$/i.test(text) || /^zoffset\s*=\s*[+-]?0(?:\.0+)?$/i.test(text))
      return continueOut(session,{logMessage:"ArrayPolar: copies rotate with zero ZOffset."});
    const stepAngle=/^stepangle\s*=\s*(.+)$/i.exec(text);
    if (/^rotate\b|^zoffset\b/i.test(text))
      return continueOut(session,{logMessage:"ArrayPolar: the exact kernel requires Rotate=Yes and ZOffset=0."});
    if (stepAngle) {
      if(session.stepIndex<2)return continueOut(session);
      const step=Number(stepAngle[1]), count=arrayPolarCount(session);
      return exactPolarPreview(session,Math.abs(step)*count===360?step*count:step*(count-1));
    }
    const input=polarInput(text,Math.min(2,session.stepIndex));
    if(input){
      if("error" in input)return continueOut(session,{logMessage:input.error});
      if(input.angle)return session.stepIndex>=2?exactPolarPreview(session,input.value):continueOut(session);
      const limit=Math.min(4097,session.exactArray.maxItems);
      if(input.value>limit)return continueOut(session,{logMessage:`ArrayPolar: exact item count must be 2 to ${limit}.`});
      if(!session.pickedPoints.length)return continueOut(session);
      return continueOut({...session,stepIndex:2,options:{...session.options,Count:String(input.value)}});
    }
  }
  if (cmd==="ArrayPolar" && /^(?:axis|orientation|rotate|uselastaxis|zoffset|stepangle)\b/i.test(text)) {
    return continueOut(session,{logMessage:"Unsupported live option. Start ArrayPolar Axis=CPlane or Axis=WorldZ. Copies rotate with the array."});
  }
  if (cmd === "ArrayPolar" && !isYes(session.options.__selecting)) {
    const input = polarInput(text, session.stepIndex);
    if (input) {
      const next = cloneSession(session);
      if ("error" in input) return continueOut(next, { logMessage: input.error });
      const keys = Object.keys(next.options).filter(k => input.angle ? /^angle$/i.test(k) : /^(items|count)$/i.test(k));
      for (const key of keys) next.options[key] = String(input.value);
      if (!input.angle && next.pickedPoints.length) next.stepIndex = 2;
      return input.commit ? finishInteractiveSession(next, activeLayer) : continueOut(next);
    }
  }

  if (cmd === "ArrayLinear") {
    if (isYes(session.options.__selecting) || session.pickedPoints.length >= 2)
      return continueOut(session, { logMessage: session.prompt });
    const named = /^(?:number|items|count)\s*=\s*(.*)$/i.exec(text);
    if (named || !linearArrayCount(session) || (!session.pickedPoints.length && NUM_RE.test(text))) {
      const raw = (named?.[1] ?? text).trim();
      const value = Number(raw);
      const limit=session.exactArray?.maxItems ?? 1000;
      if (!/^\d+$/.test(raw) || value < 2 || value > limit)
        return continueOut(session, { logMessage: `ArrayLinear: enter a whole count from 2 to ${limit}.` });
      return continueOut({ ...cloneSession(session), options: { ...session.options, Items: String(value) } });
    }
  }

  if (session.facePlane && !/^(close|u|undo)$/.test(lower)) {
    return continueOut(session,{logMessage:"OnFace: click visible points. Close, Undo or Esc."});
  }
  if (lower === "close") {
    if ((cmd === "Polyline" || cmd === "InterpCrv") && session.pickedPoints.length >= 3) {
      const next = cloneSession(session); next.options.Closed = "Yes";
      return finishInteractiveSession(next, activeLayer);
    }
    return continueOut(cloneSession(session), { logMessage: "Close needs at least 3 points on Polyline/InterpCrv." });
  }
  if (lower === "u" || lower === "undo") {
    if (cmd === "Box" && session.pickedPoints.length === 1 && session.options.__boxLength) {
      const next = cloneSession(session);
      delete next.options.__boxLength;
      return continueOut(next, { logMessage: "Box: base length cleared." });
    }
    if (cmd === "Scale1D" && session.pickedPoints.length <= 1 && session.options.__scaleFactor) {
      const next = cloneSession(session);
      delete next.options.__scaleFactor;
      const picked = session.pickedPoints.slice(0, -1).map(copyPt);
      return continueOut(cloneSession(next, picked), { logMessage: "Undo: last point and scale factor cleared." });
    }
    if (session.pickedPoints.length === 0) return continueOut(cloneSession(session), { logMessage: "Nothing to undo." });
    // Copy commits every drop; removing a point here would not remove that object.
    if (cmd === "Copy" && session.pickedPoints.length >= 2) {
      return continueOut(cloneSession(session), { logMessage: "Copies are already placed. Finish Copy, then use Undo." });
    }
    const picked = session.pickedPoints.slice(0, -1).map(copyPt);
    return continueOut(cloneSession(session, picked), { logMessage: "Undo: last point removed." });
  }
  if ((lower === "c" || lower === "copy") && COPY_TRANSFORM_COMMANDS.includes(cmd)) {
    const next = cloneSession(session);
    const key = Object.keys(next.options).find((k) => k.toLowerCase() === "copy") ?? "Copy";
    next.options[key] = isYes(next.options[key]) ? "No" : "Yes";
    return continueOut(next, { logMessage: `Copy=${next.options[key]}` });
  }
  if (lower === "c" || lower === "center") {
    const supports = ["Rectangle", "Circle", "Box", "Plane"].includes(cmd) || optVal(session.options, ["Center"]) !== undefined;
    if (!supports) return continueOut(cloneSession(session), { logMessage: "Center option is not available for this command." });
    const next = cloneSession(session);
    const key = Object.keys(next.options).find((k) => k.toLowerCase() === "center") ?? "Center";
    next.options[key] = isYes(next.options[key]) ? "No" : "Yes";
    return continueOut(next, { logMessage: `Center=${next.options[key]}` });
  }
  if (cmd === "Scale1D" && (lower === "reference" || /^reference\s*=\s*(point|factor)$/i.test(text))) {
    const match = /^reference\s*=\s*(point|factor)$/i.exec(text);
    const nextMode = match
      ? (match[1]!.toLowerCase() === "factor" ? "Factor" : "Point")
      : (optVal(session.options, ["Reference"])?.toLowerCase() === "factor" ? "Point" : "Factor");
    const next = session.pickedPoints.length > 0
      ? cloneSession(session, session.pickedPoints.slice(0, 1).map(copyPt))
      : cloneSession(session);
    next.options.Reference = nextMode;
    delete next.options.__scaleFactor;
    return continueOut(next, {
      logMessage: session.pickedPoints.length > 0
        ? (nextMode === "Factor" ? "Reference=Factor. Enter a scale factor or pick a new direction." : "Pick a new reference point to define the scale axis.")
        : `Reference=${nextMode}`,
    });
  }
  if (cmd === "Scale1D" && session.pickedPoints.length > 0) {
    const explicit = text.match(/^factor\s*=\s*(.*)$/i);
    const scalar = explicit?.[1] ?? text;
    if ((session.pickedPoints.length === 1 || explicit) && NUM_RE.test(scalar) && Number.isFinite(Number(scalar))) {
      if (session.exactGhostMesh && Number(scalar) <= 0) {
        return continueOut(cloneSession(session), { logMessage: "Scale1D: enter a positive scale factor." });
      }
      const next = cloneSession(session);
      next.options.__scaleFactor = scalar;
      return next.pickedPoints.length === 2
        ? commitFromPoints(next, next.pickedPoints, activeLayer)
        : continueOut(next, { logMessage: "Pick the scale direction." });
    }
    if (session.pickedPoints.length === 2) {
      const length = parseModelLength(text, units);
      if (length !== null) {
        if (session.exactGhostMesh && length <= 0) {
          return continueOut(cloneSession(session), { logMessage: "Scale1D: enter a positive target length." });
        }
        const next = cloneSession(session);
        const original=dist(next.pickedPoints[0]!,next.pickedPoints[1]!);
        next.options.__scaleFactor=String(length/original);
        const outcome=commitFromPoints(next,next.pickedPoints,activeLayer);
        if(session.exactGhostMesh&&outcome.transformAction)
          outcome.transformAction.scaleReferenceLengths=[original,length];
        return outcome;
      }
    }
  }
  const kv = text.match(/^([A-Za-z][A-Za-z0-9_-]*)\s*=\s*(.*)$/);
  if (kv) {
    if (cmd === "Scale2D") {
      if (kv[1]?.toLowerCase() !== "copy") {
        return continueOut(session, { logMessage: "Scale2D: only Copy is a named option. Pick a base and enter one world XY scale factor, or pick two reference points." });
      }
      const value = (kv[2] ?? "").trim().replace(/^\(\s*([A-Za-z0-9]+)\s*\)$/, "$1");
      const yes = /^(yes|true|1|on)$/i.test(value);
      if (!yes && !/^(no|false|0|off)$/i.test(value)) {
        return continueOut(session, { logMessage: "Scale2D: use Copy=Yes or Copy=No. The current setting is unchanged." });
      }
      const next = cloneSession(session);
      const key = Object.keys(next.options).find((k) => k.toLowerCase() === "copy") ?? "Copy";
      next.options[key] = yes ? "Yes" : "No";
      return continueOut(next, { logMessage: "Copy=" + next.options[key] });
    }
    const rawKey = kv[1] as string; const rawVal = (kv[2] ?? "").trim().replace(/^\(+/, "").replace(/\)+$/, "");
    const next = cloneSession(session);
    const existing = Object.keys(next.options).find((k) => k.toLowerCase() === rawKey.toLowerCase());
    const key = existing ?? rawKey;
    let val = rawVal;
    if (cmd === "ExtrudeCrv" && key.toLowerCase() === "height") {
      const height = parseModelLength(rawVal, units);
      if (height === null || Math.abs(height) <= 1e-12) {
        return continueOut(cloneSession(session), { logMessage: "Enter a nonzero extrusion height (mm, cm, m, ft or in)." });
      }
      val = `${height} m`;
    }
    if (key.toLowerCase() === "center") val = ["yes", "true", "1", "on", "y"].includes(val.toLowerCase()) ? "Yes" : ["no", "false", "0", "off", "n"].includes(val.toLowerCase()) ? "No" : val;
    next.options[key] = val;
    if (key.toLowerCase() === "numsides") next.options.Sides = val;
    if (key.toLowerCase() === "sides") next.options.NumSides = val;
    return continueOut(next, { logMessage: `${key}=${val}` });
  }

  const owner=cmd==="Box"?exactPrimitiveOwner(session):undefined;
  if(owner && /mm\b/i.test(text) && (session.pickedPoints.length===1||session.pickedPoints.length===2)){
    try { if(!owner())return cancelOut("Box: stale exact placement. No geometry was created."); }
    catch { return cancelOut("Box: stale exact placement. No geometry was created."); }
    const [p0,p1]=session.pickedPoints;
    const base=canonicalMillimetrePoint(p0!);
    const exact:PrimitivePickerSession={...session,exactBoxMillimetres:true};
    if(!p1){
      const size=parseWholeMillimetrePair(text);
      const pt=base&&size&&millimetreBoxOpposite(base,...size,centerYes(session));
      return pt
        ? applyInteractivePoint(exact,pt,activeLayer,allMeshes,units)
        : continueOut(session,{logMessage:"Box: enter two nonzero whole-millimetre offsets (e.g. 150mm 600mm) from a whole-millimetre base within the native bounds."});
    }
    const height=parseWholeMillimetres(text);
    const z=base&&height!==null?base[2]+height:null;
    return z!==null&&isBoundedMillimetre(z)
      ? applyInteractivePoint(exact,[p1[0],p1[1],z/1000],activeLayer,allMeshes,units)
      : continueOut(session,{logMessage:"Box: enter a nonzero whole-millimetre height (e.g. 3001mm) from a whole-millimetre base within the native bounds."});
  }

  const typedRectangleCorner = (pt:Pt) => {
    const frame=session.rectanglePlane, start=session.pickedPoints[0];
    if (frame && start) {
      const delta=sub(pt,start), offset=dot(delta,cplaneZAxis(frame));
      if (!Number.isFinite(offset) || Math.abs(offset) > Math.max(1e-9,Math.hypot(...delta)*1e-12)) {
        return continueOut(cloneSession(session), {logMessage:"Rectangle: enter a world point on the rectangle plane, or type local Width Depth."});
      }
    }
    return applyInteractivePoint(session,pt,activeLayer,allMeshes,units);
  };

  // Relative coordinates @dx,dy[,dz]
  if (text.startsWith("@")) {
    const nums = parseCoordinateLengths(text.slice(1), units);
    if (nums) {
      const base = session.pickedPoints[session.pickedPoints.length - 1] ?? [0, 0, 0] as Pt;
      const pt: Pt = [base[0] + (nums[0] as number), base[1] + (nums[1] as number), base[2] + (nums[2] ?? 0)];
      return typedRectangleCorner(pt);
    }
    return continueOut(cloneSession(session), { logMessage: "Relative point needs @dx,dy[,dz]." });
  }

  // SketchUp Ns sides shorthand (e.g. 8s, 24s) for Polygon & Circle.
  if (cmd === "Polygon" || cmd === "Circle") {
    const sidesMatch = /^(\d{1,3})\s*s$/i.exec(text);
    if (sidesMatch) {
      const n = Number(sidesMatch[1]);
      if (n < 3 || n > 128) return continueOut(cloneSession(session), { logMessage: `${cmd}: sides must be between 3 and 128.` });
      const next = cloneSession(session);
      next.options.NumSides = String(n);
      next.options.Sides = String(n);
      return continueOut(next, { logMessage: `${cmd}: ${n} sides` });
    }
  }
  // Two numbers or unit lengths (space or comma) on Rectangle/Box/Plane step 1 => W D from first corner.
  const isWDStep = ((cmd === "Rectangle" && !rect3PointYes(session)) || cmd === "Box" || cmd === "Plane") && session.pickedPoints.length === 1;
  if (isWDStep) {
    const wd = parseLengthPair(text, units);
    if (wd) {
      const p0 = session.pickedPoints[0] as Pt;
      const frame = session.rectanglePlane;
      const next = cmd === "Box" && session.options.__boxLength ? cloneSession(session) : session;
      if (next !== session) delete next.options.__boxLength;
      const pt: Pt = frame ? cplanePointToWorld({ ...frame, origin: p0 }, wd[0], wd[1])
        : [p0[0] + wd[0], p0[1] + wd[1], p0[2]];
      return applyInteractivePoint(next, pt, activeLayer, allMeshes, units);
    }
  }
  if (cmd === "Rectangle" && rect3PointYes(session) && session.pickedPoints.length >= 1) {
    const length = parseModelLength(text, units);
    if (length !== null && length > 1e-12) {
      if (session.pickedPoints.length === 1) {
        const pt = directDistancePoint(session, cursor, length);
        if (pt) return applyInteractivePoint(session, pt, activeLayer, allMeshes, units);
      } else {
        const p0 = session.pickedPoints[0] as Pt;
        const p1 = session.pickedPoints[1] as Pt;
        const edge = sub(p1, p0);
        const w = Math.hypot(edge[0], edge[1], edge[2]);
        if (w > 1e-12) {
          const u: Pt = [edge[0] / w, edge[1] / w, edge[2] / w];
          const rel = sub(cursor, p0);
          const proj = dot(rel, u);
          const perp: Pt = [rel[0] - proj * u[0], rel[1] - proj * u[1], rel[2] - proj * u[2]];
          const perpLen = Math.hypot(perp[0], perp[1], perp[2]);
          let v: Pt;
          if (perpLen > 1e-12) {
            v = [perp[0] / perpLen, perp[1] / perpLen, perp[2] / perpLen];
          } else {
            const zCross = cross([0, 0, 1], u);
            v = Math.hypot(zCross[0], zCross[1], zCross[2]) > 1e-9
              ? normPt(zCross, [0, 1, 0])
              : normPt(cross([1, 0, 0], u), [0, 1, 0]);
          }
          const pt: Pt = [p0[0] + v[0] * length, p0[1] + v[1] * length, p0[2] + v[2] * length];
          return applyInteractivePoint(session, pt, activeLayer, allMeshes, units);
        }
      }
    }
  }
  const nums = parseCoordinateLengths(text, units);
  // Absolute coordinates x,y[,z] (comma or space separated lengths).
  if (nums) {
    return typedRectangleCorner(pointFromNums(nums, session, cursor));
  }

  // Unit-aware radius on Circle/Polygon/Sphere/Cylinder/Cone/Torus.
  const radiusStep = ["Circle", "Sphere", "Cylinder", "Cone", "Torus", "Polygon"].includes(cmd) && session.pickedPoints.length === 1;
  if (radiusStep) {
    const length = parseModelLength(text, units);
    if (length !== null) {
      if (length <= 1e-12) return continueOut(cloneSession(session), { logMessage: `${cmd}: enter a positive radius.` });
      const center = session.pickedPoints[0] as Pt;
      const d = sub(cursor, center); const len = Math.hypot(d[0], d[1], d[2]);
      const dir: Pt = len < 1e-12 ? [1, 0, 0] : [d[0] / len, d[1] / len, d[2] / len];
      const pt: Pt = [center[0] + dir[0] * length, center[1] + dir[1] * length, center[2] + dir[2] * length];
      return applyInteractivePoint(session, pt, activeLayer, allMeshes, units);
    }
  }

  // Angle degree suffix (45°, -90deg, 30 deg) on Rotate / Rotate3D.
  if ((cmd === "Rotate" && session.pickedPoints.length >= 1) || (cmd === "Rotate3D" && session.pickedPoints.length >= 2)) {
    const degMatch = /^([+-]?(?:\d+\.?\d*|\.\d+))\s*(?:°|deg)$/i.exec(text);
    if (degMatch) {
      const value = Number(degMatch[1]);
      if (Number.isFinite(value)) {
        if (cmd === "Rotate") {
          const pivot = session.pickedPoints[0] as Pt;
          return commitOut({ transformAction: { kind: "rotate", targetIds: [...session.selectedTargetIds], rotateDegZ: value, pivot: copyPt(pivot), copy: copyYes(session) }, logMessage: `Rotate: ${fmt(value)}° about (${fmt2(pivot[0])}, ${fmt2(pivot[1])}, ${fmt2(pivot[2])})` });
        }
        const p0 = session.pickedPoints[0] as Pt, p1 = session.pickedPoints[1] as Pt;
        const u = normPt(sub(p1, p0), [0, 0, 1]);
        return commitOut({
          transformAction: { kind: "rotate", targetIds: [...session.selectedTargetIds], rotateDegZ: value, rotateAxis: u, pivot: copyPt(p0), copy: copyYes(session) },
          logMessage: `Rotate3D: ${fmt(value)}° about axis (${fmt2(u[0])}, ${fmt2(u[1])}, ${fmt2(u[2])})`,
        });
      }
    }
  }

  // Pencil's Measurements field is a length, in document units unless
  // suffixed. Coordinates above retain their existing parsing and scale.
  if (cmd === "Line" && session.sketchPencil && session.pickedPoints.length === 1) {
    const length = parseModelLength(text, units);
    if (length === null || Math.abs(length) <= 1e-12 || !Number.isFinite(Math.fround(length)))
      return continueOut(session, { logMessage: "Enter a nonzero length (mm, cm, m, ft or in)." });
    const base = session.pickedPoints[0]!;
    const aim = dist(cursor,base);
    if (!(aim > 1e-12 && Number.isFinite(aim)))
      return continueOut(session, { logMessage: "Move the pointer to preview a line direction before entering its length." });
    const point = directDistancePoint(session,cursor,length);
    if (!point || !point.every(v=>Number.isFinite(Math.fround(v))) || !(dist(point,base)>1e-12))
      return continueOut(session, { logMessage: "That length cannot be represented at this point." });
    return applyInteractivePoint(session,point,activeLayer,allMeshes);
  }

  // Once a first reference establishes an original size, a scalar is the
  // desired length (not a multiplier). A point still follows the path above.
  if ((cmd==="Scale"&&session.scaleLengthMode!=="factor" || cmd==="Scale2D") &&
      session.pickedPoints.length===2) {
    const [pivot, reference]=session.pickedPoints as [Pt,Pt];
    const originalLength=cmd==="Scale2D"?scalePlaneLength(session,pivot,reference):dist(pivot,reference);
    const length = parseModelLength(text, units);
    const factor = length === null || !(originalLength >= 1e-12) ? NaN : length / originalLength;
    if (!(factor > 1e-12) || !Number.isFinite(Math.fround(factor)))
      return continueOut(session, { logMessage: "Enter a positive target length (mm, cm, m, ft or in)." });
    const lengths:[number,number]=[originalLength,length!];
    return cmd==="Scale2D"?scale2DOutcome(session,pivot,factor,lengths):uniformScaleOutcome(session,pivot,factor,lengths);
  }

  // A lone length at these stages follows the current direction.
  const exactLinear = cmd==="ArrayLinear" && !!session.exactArray && session.pickedPoints.length===1;
  if(exactLinear && dist(cursor,session.pickedPoints[0]!)<=1e-12)
    return continueOut(session,{logMessage:"ArrayLinear: point along the desired direction before entering spacing."});
  const moveLike = (exactLinear || cmd === "Move" || cmd === "Copy" || cmd === "Distance" ||
    cmd === "Line" || cmd === "Polyline" || cmd === "InterpCrv" || cmd === "Arc") && session.pickedPoints.length >= 1;
  const height = cmd === "ExtrudeCrv" && session.pickConstraint.kind === "height" ? session.pickConstraint : null;
  if (moveLike || height) {
    const length = parseModelLength(text, units);
    if (length === null) return continueOut(cloneSession(session), { logMessage: "Enter a finite length (mm, cm, m, ft or in)." });
    const pt: Pt | null = height
      ? [cursor[0], cursor[1], height.basePoint[2] + extrusionOffset(height.basePoint[2], cursor[2], length)]
      : directDistancePoint(session, cursor, length);
    if (pt) return applyInteractivePoint(session, pt, activeLayer, allMeshes, units);
  }
  const boxHeight = cmd === "Box" && session.pickConstraint.kind === "height" ? session.pickConstraint : null;
  if (boxHeight) {
    const length = parseModelLength(text, units);
    if (length !== null) {
      const pt: Pt = [cursor[0], cursor[1], boxHeight.basePoint[2] + length];
      return applyInteractivePoint(session, pt, activeLayer, allMeshes, units);
    }
  }

  // Single number: height / rotate / scale / radius / direct distance entry.
  if (NUM_RE.test(text)) {
    const value = Number.parseFloat(text);
    const lengthValue = parseModelLength(text, units);
    if (session.pickConstraint.kind === "height") {
      if (lengthValue === null) return continueOut(cloneSession(session), { logMessage: "Enter a finite height." });
      const base = session.pickConstraint.basePoint;
      const pt: Pt = [cursor[0], cursor[1], base[2] + lengthValue];
      return applyInteractivePoint(session, pt, activeLayer, allMeshes, units);
    }
    if (cmd === "Box" && session.pickedPoints.length === 1) {
      if (lengthValue === null || Math.abs(lengthValue) <= 1e-12) {
        return continueOut(cloneSession(session), { logMessage: `Box: enter a nonzero base ${session.options.__boxLength ? "width" : "length"}.` });
      }
      const p0 = session.pickedPoints[0] as Pt;
      if (!session.options.__boxLength) {
        const next = cloneSession(session);
        next.options.__boxLength = String(lengthValue);
        return continueOut(next, { logMessage: `Box length: ${fmt(Math.abs(lengthValue))}` });
      }
      const length = Number.parseFloat(session.options.__boxLength);
      const next = cloneSession(session);
      delete next.options.__boxLength;
      const p1: Pt = centerYes(next)
        ? [p0[0] + length / 2, p0[1] + lengthValue / 2, p0[2]]
        : [p0[0] + length, p0[1] + lengthValue, p0[2]];
      return applyInteractivePoint(next, p1, activeLayer, allMeshes, units);
    }
    if (cmd === "Rotate" && session.pickedPoints.length >= 1) {
      const pivot = session.pickedPoints[0] as Pt;
      return commitOut({ transformAction: { kind: "rotate", targetIds: [...session.selectedTargetIds], rotateDegZ: value, pivot: copyPt(pivot), copy: copyYes(session) }, logMessage: `Rotate: ${fmt(value)}° about (${fmt2(pivot[0])}, ${fmt2(pivot[1])}, ${fmt2(pivot[2])})` });
    }
    if (cmd === "Rotate3D" && session.pickedPoints.length >= 2) {
      const p0 = session.pickedPoints[0] as Pt, p1 = session.pickedPoints[1] as Pt;
      const u = normPt(sub(p1, p0), [0, 0, 1]);
      return commitOut({
        transformAction: { kind: "rotate", targetIds: [...session.selectedTargetIds], rotateDegZ: value, rotateAxis: u, pivot: copyPt(p0), copy: copyYes(session) },
        logMessage: `Rotate3D: ${fmt(value)}° about axis (${fmt2(u[0])}, ${fmt2(u[1])}, ${fmt2(u[2])})`,
      });
    }
    if (cmd === "Scale" && session.pickedPoints.length >= 1) {
      if (value <= 0) return continueOut(cloneSession(session), { logMessage: "Scale factor must be positive." });
      return uniformScaleOutcome(session, session.pickedPoints[0] as Pt, value);
    }
    if (cmd === "Scale2D" && session.pickedPoints.length >= 1) {
      const pivot = session.pickedPoints[0] as Pt;
      return scale2DOutcome(session,pivot,value);
    }
    if (session.pickedPoints.length >= 1) {
      const pt = directDistancePoint(session, cursor, value, true);
      if (pt) return applyInteractivePoint(session, pt, activeLayer, allMeshes, units);
    }
    return continueOut(cloneSession(session), { logMessage: "Pick a point first, then enter a distance." });
  }

  // Polar coordinate (@r<deg or r<deg) and world coordinate prefix (wx,y[,z]).
  const polarMatch = /^(@?)(-?(?:\d+\.?\d*|\.\d+)(?:\s*(?:mm|cm|m|in|ft))?)\s*<\s*(-?(?:\d+\.?\d*|\.\d+))$/i.exec(text);
  if (polarMatch) {
    const r = parseModelLength(polarMatch[2]!, units);
    const deg = Number.parseFloat(polarMatch[3]!);
    if (r !== null && Number.isFinite(deg)) {
      const rad = (deg * Math.PI) / 180;
      const base = polarMatch[1] === "@" && session.pickedPoints.length
        ? (session.pickedPoints[session.pickedPoints.length - 1] as Pt)
        : ([0, 0, 0] as Pt);
      const frame = session.rectanglePlane ?? session.centerArcPlane;
      const dx = r * Math.cos(rad), dy = r * Math.sin(rad);
      const pt: Pt = frame
        ? [base[0] + dx * frame.xAxis[0] + dy * frame.yAxis[0], base[1] + dx * frame.xAxis[1] + dy * frame.yAxis[1], base[2] + dx * frame.xAxis[2] + dy * frame.yAxis[2]]
        : [base[0] + dx, base[1] + dy, base[2]];
      return applyInteractivePoint(session, pt, activeLayer, allMeshes, units);
    }
  }
  if (/^w/i.test(text) && text.includes(",")) {
    const world = parseCoordinateLengths(text.slice(1), units);
    if (world) return applyInteractivePoint(session, [world[0]!, world[1]!, world[2] ?? 0], activeLayer, allMeshes, units);
  }

  if ((cmd === "Text" || cmd === "Leader") && session.pickedPoints.length === 0) {
    const next = cloneSession(session); next.options.Text = text;
    return continueOut(next, { logMessage: `Text=${text}` });
  }

  return continueOut(cloneSession(session), { logMessage: `Unrecognized input "${text}" — type a value, x,y, @dx,dy, Key=Value, close or undo.` });
}



