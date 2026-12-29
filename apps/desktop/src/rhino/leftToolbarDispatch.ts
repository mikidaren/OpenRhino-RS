import { findCommandSpec } from "./commands";
import type { LeftToolbarItem } from "./leftToolbarCatalogTypes";

// Source wording remains documentation. Only a reviewed stable placement can
// select a fixed dedicated entry; no catalog macro is parsed or submitted.
const DEDICATED_VARIANTS:Readonly<Record<string,readonly [source:string,command:string,suffix?:string]>>={
  "subd-creation-2-6":["Revolve (SubD)","SubDRevolve"],
  "subd-creation-3-4":["ExtractSrf","ExtractSrf"," _SubD"],
  "solid-tools-3-4":["MoveFace _ToBoundary","MoveFace"," _ToBoundary"],
  "surface-tools-3-2":["Rebuild","Rebuild"," _Surface"],
  "surface-tools-3-5":["ChangeDegree","ChangeDegree"," _Surface"],
  "surface-tools-5-7":["Zebra / EMap / CurvatureAnalysis","Zebra"],
  "curve-tools-5-6":["Project / Pull","Project"],
  "solid-creation-1-4":["Sphere _Diameter","Sphere"," _Diameter"],
  "circle-1-2":["Circle _Diameter","CircleDiameter"],
  "circle-1-3":["Circle _3Point","Circle3Pt"],
  "arc-1-2":["Arc _StartPoint","Arc"," _StartPoint"],
  "rectangle-1-2":["Rectangle _Center","Rectangle"," _Center"],
  "surface-creation-2-2":["Plane _3Point","Plane3Point"],
  "surface-creation-2-3":["Plane _Vertical","PlaneVertical"],
  "solid-creation-3-5":["ExtrudeCrv _Solid=Yes","ExtrudeCrvSolid"],
  "rectangle-1-3":["Rectangle _3Point","Rectangle"," _3Point"],
  "arc-1-3":["Arc _StartPoint (Direction)","Arc"," _StartPoint _EndDirection"],
  "arc-1-4":["Arc _StartPoint (Radius)","Arc"," _StartPoint _Radius"],
  "rectangle-2-1":["Rectangle _Vertical","Rectangle"," _Vertical"],
  "polygon-1-2":["Polygon _Circumscribed","Polygon"," _Circumscribed"],
  "polygon-1-3":["Polygon _Edge","Polygon"," _Edge"],
  "polygon-1-4":["Polygon _NumSides=4","Polygon"," _NumSides=4"],
  "polygon-2-1":["Polygon _NumSides=4 _Circumscribed","Polygon"," _NumSides=4 _Circumscribed"],
  "polygon-2-2":["Polygon _NumSides=4 _Edge","Polygon"," _NumSides=4 _Edge"],
  "ellipse-1-2":["Ellipse _Diameter","Ellipse"," _Diameter"],
  "ellipse-1-3":["Ellipse _FromFoci","Ellipse"," _FromFoci"],
  "ellipse-2-1":["Ellipse _Corner","Ellipse"," _Corner"],
  "lines-1-3":["Line _BothSides","LineBothSides"],
  "lines-1-5":["Line _Vertical","LineVertical"],
  "lines-2-1":["Line _FourPoint","LineFourPoint"],
  "lines-2-2":["Line _Bisector","LineBisector"],
  "lines-2-3":["Line _Angled","LineAngled"],
  "curves-2-5":["Conic (Tangent)","Conic"," _Tangent"],
  "curves-3-2":["Parabola _Focus","Parabola"," _Focus"],
  "circle-2-2":["Circle _Vertical","Circle"," _Vertical"],
  "circle-2-3":["Circle _Vertical _Diameter","Circle"," _Vertical _Diameter"],
  "circle-2-4":["Circle _Deformable","Circle"," _Deformable"],
  "circle-2-5":["Circle _FitPoints","Circle"," _FitPoints"],
  "ellipse-2-2":["Ellipse _Deformable","Ellipse"," _Deformable"],
  "ellipse-2-3":["Ellipse _FitPoints","Ellipse"," _FitPoints"],
  "rectangle-2-2":["Rectangle _Rounded","Rectangle"," _Rounded"],
  "polygon-2-3":["Polygon _Star","Polygon"," _Star"],
  "solid-creation-3-3":["Pipe (_Cap=_Flat)","Pipe"," _Cap=Flat"],
  "solid-creation-3-4":["Pipe (_Cap=_Round)","Pipe"," _Cap=Round"],
};

export function leftToolbarCommand(item: LeftToolbarItem): string | null {
  if(!item.availability)return null;
  const variant=DEDICATED_VARIANTS[item.id];
  if(variant&&(item.macro??item.command)===variant[0]&&findCommandSpec(variant[1],undefined,{authority:"exactV2"})?.name===variant[1])
    return variant[1]+(variant[2]??"");
  const command=item.command?.trim();
  if(!command||!(/^[a-z0-9]+$/i.test(command)))return null;
  const key=command.toLowerCase();
  const source=item.macro?.trim().toLowerCase();
  if(source&&source!==key&&source!=="_"+key)return null;
  const spec=findCommandSpec(command);
  return spec?.name.toLowerCase()===key?spec.name:null;
}

export function dispatchLeftToolbarItem(
  item: LeftToolbarItem,
  run: (command: string) => void,
  notice: (text: string) => void,
  zh: boolean,
): boolean {
  const command = leftToolbarCommand(item);
  if (!command) {
    const label = zh ? item.labelZh ?? item.label : item.label;
    notice(zh
      ? `${label}：${item.tier} 规划项，当前版本暂未启用。`
      : `${label}: planned (${item.tier}). Not available in this version.`);
    return false;
  }
  run(command);
  return true;
}
