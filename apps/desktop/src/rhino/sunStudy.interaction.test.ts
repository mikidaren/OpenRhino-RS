import { describe, expect, it } from "vitest";
import { DirectionalLight,AmbientLight } from "three";
import { syncLightingAndEnvironment } from "../viewport/sceneSync";
import { computeSolarPosition, createSunStudyState, patchSunStudyState, solarPositionForState, solarRenderAzimuth } from "./sunStudy";

describe("Sun Study site and real light direction", () => {
  it("keeps Custom even at a preset latitude and persists edited longitude", () => {
    const initial = createSunStudyState();
    const custom = patchSunStudyState(initial, { city: "" });
    expect(custom).toMatchObject({ city: "", latitudeDeg: 39.9, longitudeDeg: 116.4074 });
    const west = patchSunStudyState(custom, { longitudeDeg: -122.4 });
    expect(createSunStudyState(JSON.parse(JSON.stringify(west)))).toEqual(west);
    const london = patchSunStudyState(west, { city: "London", latitudeDeg: 51.51 });
    expect(london).toMatchObject({ city: "London", latitudeDeg: 51.51, longitudeDeg: -0.1276 });
    const customLondon = patchSunStudyState(london, { city: "", longitudeDeg: 179.8 });
    expect(customLondon.city).toBe("");
    expect(patchSunStudyState(customLondon, { month: 12 }).longitudeDeg).toBe(179.8);
    expect(createSunStudyState({ city: "Tokyo", latitudeDeg: 35.68 }).longitudeDeg).toBe(139.6917);
    expect(createSunStudyState({ latitudeDeg: -93, longitudeDeg: 182 })).toMatchObject({ latitudeDeg: -90, longitudeDeg: 180 });
  });

  it("uses actual local solar time, so longitude metadata doesn't spuriously shift the sun or date", () => {
    const a = createSunStudyState({ city: "", latitudeDeg: -33.87, longitudeDeg: 151.2, month: 12, day: 21, solarHour: 9 });
    const b = patchSunStudyState(a, { longitudeDeg: -74 });
    expect(solarPositionForState(a)).toEqual(solarPositionForState(b));
    expect(patchSunStudyState(b, { month: 2, day: 31 })).toMatchObject({ month: 2, day: 28, solarHour: 9 });
  });

  it("matches the actual viewport light's +X counterclockwise convention at several sites/hours", () => {
    for (const [lat, month, day, hour, north] of [[39.9, 6, 21, 9, 0], [-33.87, 12, 21, 15, 35], [80, 6, 21, 23, 90], [51.51, 12, 21, 12, 180]]) {
      const pos = computeSolarPosition(lat!, month!, day!, hour!, north!);
      const light = new DirectionalLight();
      const empty = { current: null };
      syncLightingAndEnvironment({
        ambientRef: empty, hemiRef: empty, shadowCatcherRef: empty, rendererRef: empty,
        sceneRef: empty, optionsRef: empty, keyLightRef: { current: light },
        sceneBounds: { cx: 0, cy: 0, minZ: 0, maxZ: 10, radius: 10 },
        displayMode: "rendered", gfxQuality: { shadowMapSize: 1024 }, interactionProfile: "rhino",
        sunElevationDeg: pos.altitudeDeg, sunAzimuthDeg: solarRenderAzimuth(pos.azimuthDeg, north!),
        shadowsEnabledOpt: true,
      });
      const direction = light.position.clone().sub(light.target.position).normalize();
      expect(direction.x).toBeCloseTo(pos.sunDir.x, 12);
      expect(direction.y).toBeCloseTo(pos.sunDir.y, 12);
      expect(direction.z).toBeCloseTo(pos.sunDir.z, 12);
      expect(light.castShadow).toBe(true);
      light.dispose();
    }
  });
});

it("uses no direct solar light below the horizon in Rendered mode without dimming ambient or confusing shadow off with sun off",()=>{
  const light=new DirectionalLight(),ambient=new AmbientLight();const empty={current:null};
  const update=(altitude:number,shadows:boolean,profile="rhino")=>syncLightingAndEnvironment({
    ambientRef:{current:ambient},hemiRef:empty,shadowCatcherRef:empty,rendererRef:empty,sceneRef:empty,optionsRef:empty,keyLightRef:{current:light},
    sceneBounds:{cx:0,cy:0,minZ:0,maxZ:10,radius:10},displayMode:"rendered",gfxQuality:{shadowMapSize:1024},interactionProfile:profile,
    sunElevationDeg:altitude,sunAzimuthDeg:90,shadowsEnabledOpt:shadows,sunIntensityOpt:3,ambientIntensityOpt:.5,
  });
  update(12,true);expect(light.intensity).toBe(3);expect(light.castShadow).toBe(true);expect(ambient.intensity).toBe(.5);
  update(12,false);expect(light.intensity).toBe(3);expect(light.castShadow).toBe(false);
  update(0,true);expect(light.intensity).toBe(0);expect(light.castShadow).toBe(false);expect(ambient.intensity).toBe(.5);
  update(-5,true);expect(light.intensity).toBe(0);expect(light.castShadow).toBe(false);expect(ambient.intensity).toBe(.5);
  update(-5,false,"sketchup");expect(light.intensity).toBe(3);expect(light.position.z).toBeGreaterThan(light.target.position.z);
});
