import type { Tomo3DNamedView } from "../core/projectIO";
import { presets } from "./atmosphere";
export const styles = (zh: boolean) =>
  zh ? ["写实", "白卡纸", "椴木手工模型", "石膏模型"] : ["Realistic", "Clay", "Basswood", "Plaster"];

export type FrameTask = {
  view: Tomo3DNamedView;
  light?: (typeof presets)[number];
  style: number;
  label?: string;
};

export function matrix(views: Tomo3DNamedView[], skies: number[], modes: number[], current: number) {
  const tasks: FrameTask[] = [];
  // Group by environment so an HDRI only needs decoding once per preset.
  const lights = skies.length ? presets.filter((_, i) => skies.includes(i)) : [undefined];
  const selected = modes.length ? modes : [current];
  for (const light of lights)
    for (const view of views) for (const style of selected) tasks.push({ view, light, style });
  return tasks;
}
