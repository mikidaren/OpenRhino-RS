import type { Solar } from "./solar";
import { solarAngles } from "./solar";
export type ViewportSun = { sunElevationDeg: number; sunAzimuthDeg: number; shadowsEnabled: boolean };
export type RenderSun = { altitude: number; azimuth: number; shadowsEnabled: boolean };
export type OptionSun = Pick<RenderSun,"altitude"|"azimuth"> & Partial<Pick<RenderSun,"shadowsEnabled">>;
export function resolveRenderEnvironment(linked:boolean, live:ViewportSun, manual:RenderSun, physical?:Solar, option?:OptionSun):RenderSun {
  if (linked) return {
    altitude:live.sunElevationDeg,
    // Both renderers consume the same Z-up direction; normalize the angle
    // only for the persisted RenderView range, never re-solve the sun.
    azimuth:((live.sunAzimuthDeg+180)%360+360)%360-180,
    shadowsEnabled:live.shadowsEnabled,
  };
  return {...manual,...physical&&solarAngles(physical),...option,...option?{shadowsEnabled:option.shadowsEnabled??true}:{}};
}

export type RenderSunSource="viewport"|"manual"|"physical"|"option";
// Legacy captures had no source marker; their physical site retains its prior behavior.
export const savedViewUsesCapturedSun=(v?:{sunSource?:RenderSunSource})=>!!v?.sunSource&&v.sunSource!=="physical";
