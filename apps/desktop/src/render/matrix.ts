import type { DesignOption } from "../scenes/options";
import type { Tomo3DNamedView } from "../core/projectIO";
import { clock, position, type Solar } from "./solar";
import type { Shot } from "./studio";
import { presets } from "./atmosphere";
export const styles = (zh: boolean) =>
  zh ? ["写实", "白卡纸", "椴木手工模型", "石膏模型"] : ["Realistic", "Clay", "Basswood", "Plaster"];

export type FrameTask = {
  view: Tomo3DNamedView;
  light?: (typeof presets)[number];
  style: number;
  label?: string;
  solar?: Solar;
  shot?: Shot;
  option?: DesignOption;
};

export function matrix(views: Tomo3DNamedView[], skies: number[], modes: number[], current: number) {
  const tasks: FrameTask[] = [];
  const safeViews = Array.isArray(views) ? views : [];
  const safeSkies = Array.isArray(skies) ? skies : [];
  const safeModes = Array.isArray(modes) ? modes : [];
  const safeCurrent = Number.isFinite(current) ? current : 0;
  // Group by environment so an HDRI only needs decoding once per preset.
  const lights = safeSkies.length ? presets.filter((_, i) => safeSkies.includes(i)) : [undefined];
  const selected = safeModes.length ? safeModes : [safeCurrent];
  for (const light of lights)
    for (const view of safeViews) for (const style of selected) tasks.push({ view, light, style });
  return tasks;
}

export function study(shot: Shot, style: number, site: Solar, zh: boolean): FrameTask[] {
  if (!shot || !site) return [];
  return [540, 720, 900, 1050].map((minutes) => {
    const solar = { ...site, minutes };
    const { bearing, altitude } = position(solar);
    const name = site.date + "   " + clock(minutes);
    const label =
      (zh ? "太阳高度 " : "Alt ") +
      altitude.toFixed(1) +
      "°   " +
      (zh ? "方位 " : "Az ") +
      bearing.toFixed(1) +
      "°";
    return {
      solar,
      style,
      label,
      view: { id: String(minutes), name, createdAt: 0, position: shot.eye, target: shot.target },
    };
  });
}

export function designMatrix(tasks: FrameTask[], options: DesignOption[]): FrameTask[] {
  const safeTasks = Array.isArray(tasks) ? tasks : [];
  const safeOptions = Array.isArray(options) ? options : [];
  return safeOptions.length ? safeTasks.flatMap((task) => safeOptions.map((option) => ({ ...task, option }))) : safeTasks;
}
