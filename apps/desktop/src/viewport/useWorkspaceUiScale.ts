import { useEffect, useState } from "react";
import {
  GRAPHICS_QUALITY_EVENT, loadGraphicsQuality, resolveEffectiveUiScale,
  type GraphicsQualitySettings,
} from "./graphicsQuality";

const readDisplay = () => typeof window === "undefined"
  ? {width:0,dpr:1} : {width:window.innerWidth,dpr:window.devicePixelRatio || 1};

export function useWorkspaceUiScale(profile: "rhino" | "sketchup"): number {
  const [setting, setSetting] = useState(() => loadGraphicsQuality().uiScale);
  const [display, setDisplay] = useState(readDisplay);
  useEffect(() => {
    if (profile !== "sketchup") return;
    const resize = () => {
      const next = readDisplay();
      setDisplay(prev => prev.width === next.width && prev.dpr === next.dpr ? prev : next);
    };
    resize();
    window.addEventListener("resize",resize);
    return () => window.removeEventListener("resize",resize);
  },[profile]);
  useEffect(() => {
    const changed = (event: Event) => {
      const next = (event as CustomEvent<GraphicsQualitySettings>).detail?.uiScale;
      // Also update live when browser storage is disabled or out of space.
      setSetting(typeof next === "number" && Number.isFinite(next) ? next : loadGraphicsQuality().uiScale);
    };
    window.addEventListener(GRAPHICS_QUALITY_EVENT,changed);
    return () => window.removeEventListener(GRAPHICS_QUALITY_EVENT,changed);
  },[]);
  return resolveEffectiveUiScale({uiScale:setting},display.width,display.dpr,profile);
}
