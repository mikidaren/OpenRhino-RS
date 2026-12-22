import { findCommandSpec } from "./commands";
import type { LeftToolbarItem } from "./leftToolbarCatalogTypes";

// Source wording remains documentation. Only a reviewed stable placement can
// select a fixed dedicated entry; no catalog macro is parsed or submitted.
const DEDICATED_VARIANTS:Readonly<Record<string,readonly [source:string,command:string,suffix?:string]>>={
  "solid-creation-1-4":["Sphere _Diameter","Sphere"," _Diameter"],
  "circle-1-2":["Circle _Diameter","CircleDiameter"],
  "circle-1-3":["Circle _3Point","Circle3Pt"],
  "arc-1-2":["Arc _StartPoint","Arc"," _StartPoint"],
  "rectangle-1-2":["Rectangle _Center","Rectangle"," _Center"],
  "surface-creation-2-2":["Plane _3Point","Plane3Point"],
  "surface-creation-2-3":["Plane _Vertical","PlaneVertical"],
  "solid-creation-3-5":["ExtrudeCrv _Solid=Yes","ExtrudeCrvSolid"],
  "rectangle-1-3":["Rectangle _3Point","Rectangle"," _3Point"],
};

export function leftToolbarCommand(item: LeftToolbarItem): string | null {
  if(!item.availability)return null;
  const variant=DEDICATED_VARIANTS[item.id];
  if(variant&&item.macro===variant[0]&&findCommandSpec(variant[1],undefined,{authority:"exactV2"})?.name===variant[1])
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
