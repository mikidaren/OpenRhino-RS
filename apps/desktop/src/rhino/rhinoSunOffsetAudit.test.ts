import { describe, expect, it } from "vitest";
import { computeSolarPosition, createSunStudyState, sunSitePresetByName } from "./sunStudy";
import { openOffset, planarOffset } from "./openOffset";
import type { CurveData } from "../types/blueprint";

describe("rhino sunStudy and openOffset audit", () => {
  it("sunSitePresetByName handles null/non-string/whitespace safely", () => {
    expect(sunSitePresetByName(null as unknown as string)).toBeNull();
    expect(sunSitePresetByName(undefined as unknown as string)).toBeNull();
    expect(sunSitePresetByName("   ")).toBeNull();
    expect(sunSitePresetByName("  beijing ")?.name).toBe("Beijing");
  });

  it("createSunStudyState ignores inherited prototype properties and handles NaN", () => {
    const proto = Object.create({ latitudeDeg: 12, month: 3 });
    const state = createSunStudyState(proto);
    expect(state.latitudeDeg).toBe(39.9);
    expect(state.month).toBe(6);
    const nanState = createSunStudyState({ latitudeDeg: Number.NaN, solarHour: Number.POSITIVE_INFINITY });
    expect(nanState.latitudeDeg).toBe(39.9);
    expect(nanState.solarHour).toBe(12);
  });

  it("computeSolarPosition stays finite at poles", () => {
    const res = computeSolarPosition(90, 6, 21, 12, 0);
    expect(Number.isFinite(res.sunriseHour)).toBe(true);
    expect(Number.isFinite(res.sunsetHour)).toBe(true);
    expect(Number.isFinite(res.daylightHours)).toBe(true);
  });

  it("openOffset and planarOffset reject null/non-string inputs cleanly", () => {
    expect(() => openOffset(null as unknown as CurveData, "1m")).toThrow(/open polyline/);
    expect(() => planarOffset(null as unknown as CurveData, "1m")).toThrow(/Select one XY/);
    expect(() => planarOffset({ kind: "Polyline", closed: false, points: [] }, null as unknown as string)).toThrow(/Select one XY/);
  });
});
