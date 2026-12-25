import {attachSky,useHdri} from "./hdri";
import { useEffect, useMemo, type MutableRefObject } from "react";
import type { DisplayMode, EvaluationResult, ModelingAids, RhinoOptionsState, TriMeshData } from "../types/blueprint";
import { LIGHT_BACKDROP_MODES, disposeObject } from "./constants";
import { buildCPlaneGrid } from "./grid";
import { sameCPlane, WORLD_TOP_CPLANE, type CPlaneState } from "./cplane";
import { loadGraphicsQuality, type GraphicsQualitySettings } from "./graphicsQuality";
import type { InteractionProfile } from "./interactionProfile";
import { syncLightingAndEnvironment } from "./sceneSync";
import { shouldUseStudioEnvironment, bakeProceduralStudioEnvironment } from "./studioEnv";
import type { ViewportSceneResources } from "./viewportSceneResources";

export function useViewportEnvironment(
  { gridRef, axesGroupRef, ambientRef, hemiRef, keyLightRef, shadowCatcherRef,
    sceneRef, rendererRef, studioEnvTextureRef }: ViewportSceneResources,
  { resolvedOptions, optionsRef, aidsRef, cplaneRef, result, extraMeshes, aids, displayMode, cplane, gfxQuality, interactionProfile }: {
    resolvedOptions: RhinoOptionsState; optionsRef: MutableRefObject<RhinoOptionsState>;
    aidsRef: MutableRefObject<ModelingAids>; cplaneRef: MutableRefObject<CPlaneState>;
    result: EvaluationResult | null; extraMeshes: TriMeshData[]; aids: ModelingAids;
    displayMode: DisplayMode; cplane: CPlaneState; gfxQuality: GraphicsQualitySettings; interactionProfile: InteractionProfile;
  }
) {
  /* Live RhinoOptionsState: dynamic grid rebuild from options.grid */
  const gridCount = resolvedOptions.grid?.count;
  const gridMinorSpacing = resolvedOptions.grid?.minorSpacing;
  const gridMajorEvery = resolvedOptions.grid?.majorEvery;
  const gridShowAxes = resolvedOptions.grid?.showAxes;
  const gridShowGrid = resolvedOptions.grid?.showGrid;

  /* Scene bounds (XY centre, lowest Z, bounding-circle radius) drive the
     dynamic shadow frustum and the adaptive construction grid. Iterates raw
     mesh positions defensively; falls back to a 45-unit studio scene. */
  const sceneBounds = useMemo(() => {
    const fallback = { cx: 0, cy: 0, minZ: 0, maxZ: 0, radius: 45 };
    let minX = Infinity;
    let minY = Infinity;
    let minZ = Infinity;
    let maxZ = -Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const mesh of [...(result?.meshes ?? []), ...extraMeshes]) {
      for (const p of mesh.positions ?? []) {
        if (!p || p.length < 3) continue;
        const [x, y, z] = p;
        if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
        if (z < minZ) minZ = z;
        if (z > maxZ) maxZ = z;
      }
    }
    if (
      !Number.isFinite(minX) ||
      !Number.isFinite(maxX) ||
      !Number.isFinite(minY) ||
      !Number.isFinite(maxY) ||
      !Number.isFinite(minZ)
    ) {
      return fallback;
    }
    const cx = (minX + maxX) / 2;
    const cy = (minY + maxY) / 2;
    const radius = Math.max(30, Math.min(800, Math.hypot(maxX - cx, maxY - cy)));
    return { cx, cy, minZ, maxZ, radius };
  }, [result, extraMeshes]);

  useEffect(() => {
    const grid = gridRef.current;
    if (!grid || !grid.parent) return;
    const light = LIGHT_BACKDROP_MODES.has(displayMode);
    const rebuilt = buildCPlaneGrid(optionsRef.current?.grid, light, cplaneRef.current, displayMode);
    rebuilt.visible = aidsRef.current.showGrid && (gridShowGrid ?? true);
    const parent = grid.parent;
    parent.remove(grid);
    disposeObject(grid);
    parent.add(rebuilt);
    gridRef.current = rebuilt;
    /* Adaptive construction grid: grow in clean 1/2/5/10/20/50 steps so
       360 m urban masterplans never outgrow the default grid span, while
       small models keep the stock 1× grid (zero visual disruption). */
    const defaultHalf = (gridCount ?? 20) * (gridMinorSpacing ?? 1);
    if (sceneBounds.radius > defaultHalf) {
      const factor =
        [1, 2, 5, 10, 20, 50].find((f) => defaultHalf * f >= sceneBounds.radius * 1.15) ?? 50;
      rebuilt.scale.set(factor, factor, 1);
      if (sameCPlane(cplaneRef.current, WORLD_TOP_CPLANE)) {
        rebuilt.position.set(
          Math.round(sceneBounds.cx / (10 * factor)) * 10 * factor,
          Math.round(sceneBounds.cy / (10 * factor)) * 10 * factor,
          0,
        );
      }
    } else {
      rebuilt.scale.set(1, 1, 1);
      if (sameCPlane(cplaneRef.current, WORLD_TOP_CPLANE)) rebuilt.position.set(0, 0, 0);
    }
    if (axesGroupRef.current) axesGroupRef.current.visible = gridShowAxes ?? true;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gridCount, gridMinorSpacing, gridMajorEvery, gridShowGrid, gridShowAxes, aids.showGrid, displayMode, cplane, sceneBounds]);

  /* Live render state: background, ACES exposure, sun position/shadows, catcher. */
  const sunElevationDeg = resolvedOptions.render?.sunElevationDeg;
  const sunAzimuthDeg = resolvedOptions.render?.sunAzimuthDeg;
  const sunIntensityOpt = resolvedOptions.render?.sunIntensity;
  const ambientIntensityOpt = resolvedOptions.render?.ambientIntensity;
  const shadowsEnabledOpt = resolvedOptions.render?.shadowsEnabled;
  const groundShadowOpt = resolvedOptions.render?.groundShadowPlane;
  const exposureOpt = resolvedOptions.render?.exposure;
  const envStyleOpt = resolvedOptions.render?.envStyle;
  const bgTopOpt = resolvedOptions.appearance?.viewportBgTop;
  const trayBackgroundOpt = resolvedOptions.render?.sketchUpEnvironmentBackground;
  const trayLightOpt = resolvedOptions.render?.sketchUpEnvironmentLightStyle;
  const traySunShadingOpt = resolvedOptions.render?.sketchUpSunForShading === true;
  const techBgOpt = resolvedOptions.displayOverrides?.technicalBgColor;
  const penPaperOpt = resolvedOptions.displayOverrides?.penPaperColor;
  useEffect(() => {
    syncLightingAndEnvironment({ ambientRef, hemiRef, keyLightRef, shadowCatcherRef, sceneRef, rendererRef, optionsRef, displayMode, gfxQuality, interactionProfile, sceneBounds, ambientIntensityOpt, bgTopOpt, envStyleOpt, exposureOpt, groundShadowOpt, penPaperOpt, shadowsEnabledOpt, sunAzimuthDeg, sunElevationDeg, sunIntensityOpt, techBgOpt, trayLightOpt, traySunShadingOpt });
  }, [
    displayMode,
    sunElevationDeg,
    sunAzimuthDeg,
    sunIntensityOpt,
    ambientIntensityOpt,
    shadowsEnabledOpt,
    groundShadowOpt,
    exposureOpt,
    envStyleOpt,
    interactionProfile,
    trayBackgroundOpt,
    trayLightOpt,
    traySunShadingOpt,
    bgTopOpt,
    techBgOpt,
    penPaperOpt,
    sceneBounds,
    gfxQuality,
  ]);

  const {map,visible}=useHdri(displayMode==="rendered");
  /* Q-10B: attach/detach the baked Studio PMREM env map per display mode
     (Rendered / Concept / Shaded); texture is baked once and reused. */
  useEffect(() => {
    const scene = sceneRef.current;
    const renderer = rendererRef.current;
    if (!scene || !renderer) return;
    if (!shouldUseStudioEnvironment(displayMode)) {
      if (studioEnvTextureRef.current && scene.environment === studioEnvTextureRef.current) {
        scene.environment = null;
      }
      return;
    }
    if (!studioEnvTextureRef.current) {
      const studioTex = bakeProceduralStudioEnvironment(renderer);
      if (studioTex) studioEnvTextureRef.current = studioTex;
    }
    if (studioEnvTextureRef.current) scene.environment = studioEnvTextureRef.current;
    if(map)return attachSky(scene,map,visible);
  }, [displayMode,map,visible,interactionProfile,trayBackgroundOpt,bgTopOpt,sceneBounds,gfxQuality,
    sunElevationDeg,sunAzimuthDeg,sunIntensityOpt,ambientIntensityOpt,shadowsEnabledOpt,groundShadowOpt,
    exposureOpt,envStyleOpt,trayLightOpt,traySunShadingOpt,techBgOpt,penPaperOpt]);
}

/** Native quality preferences update both the current viewport and other windows. */
export function listenViewportQuality(target: EventTarget, apply: (quality: GraphicsQualitySettings) => void) {
  const changed = (event: Event) => {
    const detail = (event as CustomEvent<GraphicsQualitySettings>).detail;
    apply(detail && typeof detail === "object" ? detail : loadGraphicsQuality());
  };
  target.addEventListener("tomo:graphics-quality-changed", changed);
  target.addEventListener("storage", changed);
  return () => {
    target.removeEventListener("tomo:graphics-quality-changed", changed);
    target.removeEventListener("storage", changed);
  };
}
