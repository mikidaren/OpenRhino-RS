import type { TriMeshData } from "../types/blueprint";
import { canMeasureVolume } from "../core/meshVolumeGate";
import {hasClosedSubDCage} from "../app/subDClosure";
import type {SubDCage} from "../core/geometry/subd";

export function scheduleVolume(signed:number,cage?:SubDCage,mesh?:TriMeshData): number|null {
  if (mesh) return canMeasureVolume(mesh,signed,cage) ? Math.abs(signed) : null;
  return cage && (!Number.isFinite(signed) || !hasClosedSubDCage(cage)) ? null : Math.abs(signed);
}

export function volumeDisplay(volume:number, measured:number, count:number, suffix:string, label:string) {
  if (!measured) return "N/A";
  return (Number.isFinite(volume) ? volume.toFixed(2) : "—") + " " + suffix +
    (measured < count ? " (" + label + " " + measured + "/" + count + ")" : "");
}
