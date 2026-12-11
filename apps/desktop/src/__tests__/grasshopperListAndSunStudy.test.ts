import { createElement } from "react";
// @ts-expect-error -- Vite ?raw imports have no TS types here (no vite/client types in tsconfig); Vitest resolves the raw App.tsx source.
import rawAppSource from "../App.tsx?raw";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { buildCatalog, bv, fv, iv, sv } from "../core/blueprint/catalog";
import {
  cullByPattern,
  dispatchByPattern,
  evaluateV9Node,
  jitterIndices,
  jitterList,
  parseBoolPattern,
  parseWeavePattern,
  shiftList,
  subList,
  weaveLists,
} from "../core/blueprint/v9Eval";
import {
  DEFAULT_SUN_STUDY_STATE,
  SUN_SITE_PRESETS,
  computeSolarPosition,
  createSunStudyState,
  dayOfYear,
  daysInMonth,
  formatSolarTime,
  patchSunStudyState,
  solarPositionForState,
} from "../rhino/sunStudy";
import SunStudyPanel from "../components/SunStudyPanel";
import RhinoStatusBar, { type RhinoStatusBarProps } from "../components/RhinoStatusBar";
import { DEFAULT_AIDS } from "../app/constants";
import type { PinValue, Vec3 } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

function points(count: number): Vec3[] {
  return Array.from({ length: count }, (_, i) => ({ x: i, y: i * 10, z: -i }));
}
function vec3ListPin(values: Vec3[]): PinValue {
  return { kind: "Vec3List", value: values };
}
function floatListPin(values: number[]): PinValue {
  return { kind: "FloatList", value: values };
}
function unwrap(out: Record<string, PinValue> | null): Record<string, PinValue> {
  if (!out) throw new Error("expected evaluator output, got null");
  return out;
}
function vec3sOf(out: Record<string, PinValue>, id: string): Vec3[] {
  const v = out[id];
  if (!v || v.kind !== "Vec3List") throw new Error(`expected Vec3List ${id}`);
  return v.value;
}
function floatsOf(out: Record<string, PinValue>, id: string): number[] {
  const v = out[id];
  if (!v || v.kind !== "FloatList") throw new Error(`expected FloatList ${id}`);
  return v.value;
}
function xs(values: Vec3[]): number[] {
  return values.map((p) => p.x);
}

const NEW_KINDS = [
  "list.cull_pattern",
  "list.dispatch",
  "list.shift",
  "list.weave",
  "list.jitter",
  "list.sub_list",
  "math.sun_position",
] as const;

/* ------------------------------------------------------------------ */
/* Catalog parity (212 nodes)                                          */
/* ------------------------------------------------------------------ */

describe("Q-20B catalog parity (212 nodes)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("contains at least 212 nodes with no duplicate kinds", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(212);
    const kinds = catalog.map((s) => s.kind);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("registers each of the 7 new kinds exactly once, pure, in List/Math", () => {
    for (const kind of NEW_KINDS) {
      expect(catalog.filter((s) => s.kind === kind), kind).toHaveLength(1);
      const spec = byKind.get(kind);
      expect(spec?.is_pure, kind).toBe(true);
      expect(spec?.category, kind).toBe(kind.startsWith("math.") ? "Math" : "List");
      expect(evaluateV9Node(kind, {}), kind).not.toBeNull();
    }
    expect(evaluateV9Node("list.unknown_new", {})).toBeNull();
  });

  it("pins list.cull_pattern exactly as Spec A (points/values/pattern -> points/values/count)", () => {
    const spec = byKind.get("list.cull_pattern");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["points", "values", "pattern"]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["Vec3List", "FloatList", "String"]);
    expect(spec?.inputs[2]?.default_value).toEqual(sv("1,0"));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["points", "values", "count"]);
    expect(spec?.outputs[2]?.default_value).toEqual(iv(0));
  });

  it("pins list.dispatch and list.shift exactly as Spec A", () => {
    const dispatch = byKind.get("list.dispatch");
    expect(dispatch?.inputs.map((p) => p.id)).toEqual(["points", "pattern"]);
    expect(dispatch?.inputs[1]?.default_value).toEqual(sv("1,0"));
    expect(dispatch?.outputs.map((p) => p.id)).toEqual(["list_a", "list_b"]);
    const shift = byKind.get("list.shift");
    expect(shift?.inputs.map((p) => p.id)).toEqual(["points", "offset", "wrap"]);
    expect(shift?.inputs.map((p) => p.pin_type)).toEqual(["Vec3List", "Int", "Bool"]);
    expect(shift?.inputs[1]?.default_value).toEqual(iv(1));
    expect(shift?.inputs[2]?.default_value).toEqual(bv(true));
    expect(shift?.outputs.map((p) => p.id)).toEqual(["points"]);
  });

  it("pins list.weave, list.jitter and list.sub_list exactly as Spec A", () => {
    const weave = byKind.get("list.weave");
    expect(weave?.inputs.map((p) => p.id)).toEqual(["list_a", "list_b", "pattern"]);
    expect(weave?.inputs[2]?.default_value).toEqual(sv("0,1"));
    expect(weave?.outputs.map((p) => p.id)).toEqual(["points"]);
    const jitter = byKind.get("list.jitter");
    expect(jitter?.inputs.map((p) => p.id)).toEqual(["points", "values", "strength", "seed"]);
    expect(jitter?.inputs[2]?.default_value).toEqual(fv(0.5));
    expect(jitter?.inputs[3]?.default_value).toEqual(iv(42));
    expect(jitter?.outputs.map((p) => p.id)).toEqual(["points", "values"]);
    const sub = byKind.get("list.sub_list");
    expect(sub?.inputs.map((p) => p.id)).toEqual(["points", "start", "end", "reverse"]);
    expect(sub?.inputs[1]?.default_value).toEqual(iv(0));
    expect(sub?.inputs[2]?.default_value).toEqual(iv(4));
    expect(sub?.inputs[3]?.default_value).toEqual(bv(false));
    expect(sub?.outputs.map((p) => p.id)).toEqual(["points", "count"]);
  });

  it("pins math.sun_position exactly as Spec A (39.9/6/21/12.0/0.0)", () => {
    const spec = byKind.get("math.sun_position");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["latitude", "month", "day", "hour", "north_angle"]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["Float", "Int", "Int", "Float", "Float"]);
    expect(spec?.inputs[0]?.default_value).toEqual(fv(39.9));
    expect(spec?.inputs[1]?.default_value).toEqual(iv(6));
    expect(spec?.inputs[2]?.default_value).toEqual(iv(21));
    expect(spec?.inputs[3]?.default_value).toEqual(fv(12.0));
    expect(spec?.inputs[4]?.default_value).toEqual(fv(0.0));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["sun_dir", "azimuth", "altitude", "daylight_hours"]);
    expect(spec?.outputs[0]?.pin_type).toBe("Vec3");
  });
});

/* ------------------------------------------------------------------ */
/* Pattern parsing helpers                                             */
/* ------------------------------------------------------------------ */

describe("pattern parsing", () => {
  it("parses comma-separated 1/0 patterns", () => {
    expect(parseBoolPattern("1,0,1")).toEqual([true, false, true]);
  });

  it("parses true/false and T/F words with any separators", () => {
    expect(parseBoolPattern("true,false")).toEqual([true, false]);
    expect(parseBoolPattern("T F")).toEqual([true, false]);
    expect(parseBoolPattern("1;0\t1")).toEqual([true, false, true]);
  });

  it("reads a bare numeric run as one non-zero token (Rust parity)", () => {
    expect(parseBoolPattern("101")).toEqual([true]);
    expect(parseBoolPattern("bogus,1,x,0")).toEqual([true, false]);
  });

  it("defaults an empty pattern to [true]", () => {
    expect(parseBoolPattern("")).toEqual([true]);
    expect(parseBoolPattern("  , ; ")).toEqual([true]);
    expect(parseBoolPattern(null)).toEqual([true]);
  });

  it("parses weave patterns and defaults to [0, 1]", () => {
    expect(parseWeavePattern("0,1")).toEqual([0, 1]);
    expect(parseWeavePattern("0,0,1")).toEqual([0, 0, 1]);
    expect(parseWeavePattern("")).toEqual([0, 1]);
    expect(parseWeavePattern("010")).toEqual([1]);
  });
});

/* ------------------------------------------------------------------ */
/* List operator evaluators                                            */
/* ------------------------------------------------------------------ */

describe("list.cull_pattern evaluation", () => {
  it("keeps alternating points and parallel values with the count", () => {
    const out = unwrap(evaluateV9Node("list.cull_pattern", {
      points: vec3ListPin(points(6)),
      values: floatListPin([10, 11, 12, 13, 14, 15]),
      pattern: sv("1,0"),
    }));
    expect(xs(vec3sOf(out, "points"))).toEqual([0, 2, 4]);
    expect(floatsOf(out, "values")).toEqual([10, 12, 14]);
    expect(out["count"]).toEqual(iv(3));
  });

  it("repeats the pattern and defaults empty input to the 1,0 spec default", () => {
    const out = unwrap(evaluateV9Node("list.cull_pattern", { points: vec3ListPin(points(4)) }));
    expect(xs(vec3sOf(out, "points"))).toEqual([0, 2]);
    const kept = cullByPattern([1, 2, 3, 4, 5], [true]);
    expect(kept).toEqual([1, 2, 3, 4, 5]);
  });

  it("pairs values to point indices exactly like Rust (truncates extra values)", () => {
    const out = unwrap(evaluateV9Node("list.cull_pattern", {
      points: vec3ListPin(points(3)),
      values: floatListPin([10, 11, 12, 13, 14]),
      pattern: sv("1"),
    }));
    expect(floatsOf(out, "values")).toEqual([10, 11, 12]);
    expect(out["count"]).toEqual(iv(3));
  });
});

describe("list.dispatch evaluation", () => {
  it("splits points into list_a (true) and list_b (false) preserving order", () => {
    const out = unwrap(evaluateV9Node("list.dispatch", {
      points: vec3ListPin(points(6)),
      pattern: sv("1,0"),
    }));
    expect(xs(vec3sOf(out, "list_a"))).toEqual([0, 2, 4]);
    expect(xs(vec3sOf(out, "list_b"))).toEqual([1, 3, 5]);
    const [a, b] = dispatchByPattern(["a", "b", "c"], [false, true]);
    expect(a).toEqual(["b"]);
    expect(b).toEqual(["a", "c"]);
  });

  it("returns empty lists for empty points", () => {
    const out = unwrap(evaluateV9Node("list.dispatch", {}));
    expect(vec3sOf(out, "list_a")).toEqual([]);
    expect(vec3sOf(out, "list_b")).toEqual([]);
  });
});

describe("list.shift evaluation", () => {
  it("rotates left by a positive offset when wrapping", () => {
    const out = unwrap(evaluateV9Node("list.shift", {
      points: vec3ListPin(points(4)),
      offset: iv(1),
      wrap: bv(true),
    }));
    expect(xs(vec3sOf(out, "points"))).toEqual([1, 2, 3, 0]);
    expect(shiftList([0, 1, 2, 3], -1, true)).toEqual([3, 0, 1, 2]);
    expect(shiftList([0, 1, 2, 3], 6, true)).toEqual([2, 3, 0, 1]);
  });

  it("drops shifted-out items when wrap is false", () => {
    expect(shiftList([0, 1, 2, 3], 1, false)).toEqual([1, 2, 3]);
    expect(shiftList([0, 1, 2, 3], -2, false)).toEqual([0, 1]);
    expect(shiftList([0, 1], 5, false)).toEqual([]);
    expect(shiftList([], 3, true)).toEqual([]);
  });
});

describe("list.weave evaluation", () => {
  it("alternates list_a/list_b on the default 0,1 pattern", () => {
    const out = unwrap(evaluateV9Node("list.weave", {
      list_a: vec3ListPin(points(3)),
      list_b: vec3ListPin(points(3).map((p) => ({ ...p, x: p.x + 100 }))),
      pattern: sv("0,1"),
    }));
    expect(xs(vec3sOf(out, "points"))).toEqual([0, 100, 1, 101, 2, 102]);
  });

  it("matches the Rust weave example for pattern 0,0,1", () => {
    expect(weaveLists([1, 3, 5], [2, 4, 6], [0, 0, 1])).toEqual([1, 3, 2, 5, 4, 6]);
  });

  it("honours uneven patterns and skips exhausted lists", () => {
    expect(weaveLists(["a0", "a1", "a2"], ["b0"], [0, 0, 1])).toEqual(["a0", "a1", "b0", "a2"]);
    expect(weaveLists([], ["b0", "b1"], [0, 1])).toEqual(["b0", "b1"]);
    expect(weaveLists(["a0"], [], [0, 1])).toEqual(["a0"]);
    expect(weaveLists([], [], [0, 1])).toEqual([]);
  });
});

describe("list.jitter evaluation", () => {
  it("keeps the identity order at strength 0 for points and values together", () => {
    const out = unwrap(evaluateV9Node("list.jitter", {
      points: vec3ListPin(points(5)),
      values: floatListPin([10, 11, 12, 13, 14]),
      strength: fv(0),
      seed: iv(42),
    }));
    expect(xs(vec3sOf(out, "points"))).toEqual([0, 1, 2, 3, 4]);
    expect(floatsOf(out, "values")).toEqual([10, 11, 12, 13, 14]);
  });

  it("is deterministic for a seed and always a permutation", () => {
    const first = jitterList([0, 1, 2, 3, 4, 5, 6, 7], 0.5, 42);
    const second = jitterList([0, 1, 2, 3, 4, 5, 6, 7], 0.5, 42);
    expect(first).toEqual(second);
    expect([...first].sort((a, b) => a - b)).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
    expect(jitterIndices(8, 0, 7)).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
  });

  it("never degenerates at seed 0 and jitters values alone when points are empty", () => {
    const zeroSeed = jitterIndices(12, 2, 0);
    expect([...zeroSeed].sort((a, b) => a - b)).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    const out = unwrap(evaluateV9Node("list.jitter", {
      values: floatListPin([10, 11, 12, 13]),
      strength: fv(0.5),
      seed: iv(42),
    }));
    expect(vec3sOf(out, "points")).toEqual([]);
    expect([...floatsOf(out, "values")].sort((a, b) => a - b)).toEqual([10, 11, 12, 13]);
  });
});

describe("list.sub_list evaluation", () => {
  it("takes the half-open [start, end) slice with its count", () => {
    const out = unwrap(evaluateV9Node("list.sub_list", {
      points: vec3ListPin(points(6)),
      start: iv(1),
      end: iv(4),
      reverse: bv(false),
    }));
    expect(xs(vec3sOf(out, "points"))).toEqual([1, 2, 3]);
    expect(out["count"]).toEqual(iv(3));
    expect(subList([0, 1, 2, 3], 0, 4, false)).toEqual([0, 1, 2, 3]);
  });

  it("reverses when asked and clamps out-of-range indices cleanly", () => {
    const out = unwrap(evaluateV9Node("list.sub_list", {
      points: vec3ListPin(points(6)),
      start: iv(-5),
      end: iv(99),
      reverse: bv(true),
    }));
    expect(xs(vec3sOf(out, "points"))).toEqual([5, 4, 3, 2, 1, 0]);
    expect(subList([0, 1], 5, 2, false)).toEqual([]);
    expect(subList([], 0, 4, true)).toEqual([]);
  });
});

/* ------------------------------------------------------------------ */
/* math.sun_position node                                              */
/* ------------------------------------------------------------------ */

describe("math.sun_position evaluation", () => {
  it("matches computeSolarPosition for the spec defaults (Beijing Jun 21 noon)", () => {
    const out = unwrap(evaluateV9Node("math.sun_position", {}));
    const dir = out["sun_dir"];
    if (!dir || dir.kind !== "Vec3") throw new Error("expected Vec3 sun_dir");
    const altitude = out["altitude"];
    const azimuth = out["azimuth"];
    const daylight = out["daylight_hours"];
    if (!altitude || altitude.kind !== "Float") throw new Error("expected Float altitude");
    if (!azimuth || azimuth.kind !== "Float") throw new Error("expected Float azimuth");
    if (!daylight || daylight.kind !== "Float") throw new Error("expected Float daylight_hours");
    const expected = computeSolarPosition(39.9, 6, 21, 12, 0);
    expect(altitude.value).toBeCloseTo(expected.altitudeDeg, 9);
    expect(azimuth.value).toBeCloseTo(expected.azimuthDeg, 9);
    expect(daylight.value).toBeCloseTo(expected.daylightHours, 9);
    expect(dir.value.x).toBeCloseTo(expected.sunDir.x, 9);
    expect(dir.value.y).toBeCloseTo(expected.sunDir.y, 9);
    expect(dir.value.z).toBeCloseTo(expected.sunDir.z, 9);
    expect(Math.hypot(dir.value.x, dir.value.y, dir.value.z)).toBeCloseTo(1, 9);
  });
});

/* ------------------------------------------------------------------ */
/* Solar engine                                                        */
/* ------------------------------------------------------------------ */

describe("SUN_SITE_PRESETS", () => {
  it("lists the 8 spec cities with their exact latitudes", () => {
    expect(SUN_SITE_PRESETS).toHaveLength(8);
    const byName = new Map(SUN_SITE_PRESETS.map((p) => [p.name, p.latitudeDeg]));
    expect(byName.get("Beijing")).toBeCloseTo(39.9, 9);
    expect(byName.get("Harbin")).toBeCloseTo(45.8, 9);
    expect(byName.get("Shanghai")).toBeCloseTo(31.23, 9);
    expect(byName.get("Marseille")).toBeCloseTo(43.3, 9);
    expect(byName.get("Al Ain")).toBeCloseTo(24.21, 9);
    expect(byName.get("Tokyo")).toBeCloseTo(35.68, 9);
    expect(byName.get("London")).toBeCloseTo(51.51, 9);
    expect(byName.get("New York")).toBeCloseTo(40.71, 9);
  });

  it("exposes latitude/size aliases on every preset", () => {
    for (const preset of SUN_SITE_PRESETS) {
      expect(preset.latitude).toBe(preset.latitudeDeg);
      expect(preset.lat).toBe(preset.latitudeDeg);
      expect(preset.city).toBe(preset.name);
      expect(preset.nameZh.length).toBeGreaterThan(0);
    }
  });
});

describe("DEFAULT_SUN_STUDY_STATE", () => {
  it("defaults to Beijing, Jun 21, solar noon, shadows on", () => {
    expect(DEFAULT_SUN_STUDY_STATE.latitudeDeg).toBe(39.9);
    expect(DEFAULT_SUN_STUDY_STATE.month).toBe(6);
    expect(DEFAULT_SUN_STUDY_STATE.day).toBe(21);
    expect(DEFAULT_SUN_STUDY_STATE.solarHour).toBe(12);
    expect(DEFAULT_SUN_STUDY_STATE.northAngleDeg).toBe(0);
    expect(DEFAULT_SUN_STUDY_STATE.shadows).toBe(true);
    expect(DEFAULT_SUN_STUDY_STATE.city).toBe("Beijing");
  });

  it("keeps alias fields in sync through create/patch", () => {
    const made = createSunStudyState({ latitude: 31.23, hour: 9.5, northAngle: 90 });
    expect(made.latitudeDeg).toBe(31.23);
    expect(made.latitude).toBe(31.23);
    expect(made.solarHour).toBe(9.5);
    expect(made.hour).toBe(9.5);
    expect(made.northAngleDeg).toBe(90);
    expect(made.northAngle).toBe(90);
    const patched = patchSunStudyState(made, { latitudeDeg: 51.51, city: "London" });
    expect(patched.latitude).toBe(51.51);
    expect(patched.city).toBe("London");
    expect(patched.solarHour).toBe(9.5);
  });
});

describe("computeSolarPosition", () => {
  it("puts the Beijing summer-solstice noon sun high in the south", () => {
    const pos = computeSolarPosition(39.9, 6, 21, 12, 0);
    expect(pos.dayOfYear).toBe(172);
    expect(pos.declinationDeg).toBeCloseTo(23.44, 1);
    expect(pos.altitudeDeg).toBeCloseTo(73.56, 1);
    expect(pos.azimuthDeg).toBeCloseTo(180, 0);
    expect(pos.sunDir.z).toBeCloseTo(Math.sin((73.56 * Math.PI) / 180), 1);
    expect(Math.hypot(pos.sunDir.x, pos.sunDir.y, pos.sunDir.z)).toBeCloseTo(1, 9);
  });

  it("puts the winter-solstice noon sun low in the south with short daylight", () => {
    const pos = computeSolarPosition(39.9, 12, 21, 12, 0);
    expect(pos.altitudeDeg).toBeCloseTo(26.66, 1);
    expect(pos.azimuthDeg).toBeCloseTo(180, 0);
    expect(pos.daylightHours).toBeGreaterThan(8);
    expect(pos.daylightHours).toBeLessThan(10);
  });

  it("gives ~12h daylight and ~06:00/~18:00 sun times at the equinox", () => {
    const pos = computeSolarPosition(39.9, 9, 22, 12, 0);
    expect(pos.daylightHours).toBeCloseTo(12, 0);
    expect(pos.sunriseHour).toBeCloseTo(6, 0);
    expect(pos.sunsetHour).toBeCloseTo(18, 0);
    expect(pos.sunsetHour - pos.sunriseHour).toBeCloseTo(pos.daylightHours, 9);
  });

  it("swings azimuth from east in the morning to west in the afternoon", () => {
    const morning = computeSolarPosition(39.9, 6, 21, 9, 0);
    const afternoon = computeSolarPosition(39.9, 6, 21, 15, 0);
    expect(morning.azimuthDeg).toBeGreaterThan(90);
    expect(morning.azimuthDeg).toBeLessThan(120);
    expect(morning.sunDir.x).toBeGreaterThan(0);
    expect(afternoon.azimuthDeg).toBeGreaterThan(240);
    expect(afternoon.sunDir.x).toBeLessThan(0);
  });

  it("rotates only sun_dir by the north angle (geographic azimuth unchanged)", () => {
    const base = computeSolarPosition(39.9, 6, 21, 10, 0);
    const rotated = computeSolarPosition(39.9, 6, 21, 10, 90);
    expect(rotated.altitudeDeg).toBeCloseTo(base.altitudeDeg, 9);
    expect(rotated.azimuthDeg).toBeCloseTo(base.azimuthDeg, 9);
    expect(rotated.sunDir.x).toBeCloseTo(base.sunDir.y, 9);
    expect(rotated.sunDir.y).toBeCloseTo(-base.sunDir.x, 9);
    expect(rotated.sunDir.z).toBeCloseTo(base.sunDir.z, 9);
  });

  it("clamps polar day to 24h and polar night to 0h daylight", () => {
    const polarDay = computeSolarPosition(80, 6, 21, 12, 0);
    expect(polarDay.daylightHours).toBe(24);
    expect(polarDay.sunriseHour).toBe(0);
    expect(polarDay.sunsetHour).toBe(24);
    const polarNight = computeSolarPosition(80, 12, 21, 12, 0);
    expect(polarNight.daylightHours).toBe(0);
    expect(polarNight.sunriseHour).toBe(12);
    expect(polarNight.sunsetHour).toBe(12);
  });

  it("faces the noon sun north in the southern hemisphere summer", () => {
    const pos = computeSolarPosition(-33.87, 12, 21, 12, 0);
    expect(pos.altitudeDeg).toBeCloseTo(79.57, 0);
    expect(pos.azimuthDeg).toBeLessThan(10);
    expect(pos.sunDir.y).toBeGreaterThan(0);
  });

  it("goes below the horizon before a winter sunrise and agrees via the state wrapper", () => {
    const pos = computeSolarPosition(39.9, 12, 21, 5, 0);
    expect(pos.altitudeDeg).toBeLessThan(0);
    const wrapped = solarPositionForState({ ...DEFAULT_SUN_STUDY_STATE, month: 12, day: 21, solarHour: 5 });
    expect(wrapped.altitudeDeg).toBeCloseTo(pos.altitudeDeg, 9);
    expect(wrapped.sunriseHour).toBeCloseTo(pos.sunriseHour, 9);
  });

  it("keeps sun_dir unit-length across the panel day", () => {
    for (const hour of [5, 8, 12, 16, 20]) {
      const pos = computeSolarPosition(45.8, 3, 20, hour, 30);
      expect(Math.hypot(pos.sunDir.x, pos.sunDir.y, pos.sunDir.z)).toBeCloseTo(1, 9);
      expect(pos.sunDir.z).toBeCloseTo(Math.sin((pos.altitudeDeg * Math.PI) / 180), 9);
    }
  });
});

describe("formatSolarTime and calendar helpers", () => {
  it("formats fractional hours as HH:MM", () => {
    expect(formatSolarTime(5)).toBe("05:00");
    expect(formatSolarTime(12.5)).toBe("12:30");
    expect(formatSolarTime(20.25)).toBe("20:15");
    expect(formatSolarTime(0)).toBe("00:00");
  });

  it("wraps out-of-range hours into the day", () => {
    expect(formatSolarTime(24)).toBe("00:00");
    expect(formatSolarTime(25.5)).toBe("01:30");
    expect(formatSolarTime(-1)).toBe("23:00");
  });

  it("computes non-leap day-of-year and month lengths with clamping", () => {
    expect(dayOfYear(1, 1)).toBe(1);
    expect(dayOfYear(6, 21)).toBe(172);
    expect(dayOfYear(12, 21)).toBe(355);
    expect(dayOfYear(2, 31)).toBe(59);
    expect(daysInMonth(2)).toBe(28);
    expect(daysInMonth(13)).toBe(31);
  });
});

/* ------------------------------------------------------------------ */
/* SunStudyPanel rendering                                             */
/* ------------------------------------------------------------------ */

describe("SunStudyPanel", () => {
  it("renders the HUD card with city, sliders, chips, play and shadows controls", () => {
    const html = renderToStaticMarkup(
      createElement(SunStudyPanel, {
        state: DEFAULT_SUN_STUDY_STATE,
        onChange: () => undefined,
        onClose: () => undefined,
        language: "en",
      }),
    );
    expect(html).toContain('data-testid="sun-study-panel"');
    expect(html).toContain("Sun &amp; Shadow Study");
    expect(html).toContain('data-testid="sun-study-city"');
    expect(html).toContain("Beijing");
    expect(html).toContain('data-testid="sun-study-latitude"');
    expect(html).toContain('min="-66"');
    expect(html).toContain('max="66"');
    expect(html).toContain('data-testid="sun-study-month"');
    expect(html).toContain('data-testid="sun-study-day"');
    expect(html).toContain("Jun 21");
    expect(html).toContain("Summer Solstice");
    expect(html).toContain("Sep 22");
    expect(html).toContain("Equinox");
    expect(html).toContain("Dec 21");
    expect(html).toContain("Winter Solstice");
    expect(html).toContain('data-testid="sun-study-hour"');
    expect(html).toContain('step="0.25"');
    expect(html).toContain('data-testid="sun-study-play"');
    expect(html).toContain("Play");
    expect(html).toContain('data-testid="sun-study-north-angle"');
    expect(html).toContain('data-testid="sun-study-shadows"');
    expect(html).toContain('data-testid="sun-study-close"');
  });

  it("shows live altitude, azimuth, sunrise and sunset readouts with the SVG", () => {
    const html = renderToStaticMarkup(
      createElement(SunStudyPanel, { state: DEFAULT_SUN_STUDY_STATE, language: "en" }),
    );
    expect(html).toContain('data-testid="sun-study-svg"');
    expect(html).toContain("<svg");
    expect(html).toContain("Altitude");
    expect(html).toContain("Azimuth");
    expect(html).toContain("73.5°");
    expect(html).toContain("180.0°");
    expect(html).toContain("Sunrise");
    expect(html).toContain("Sunset");
    expect(html).toContain(formatSolarTime(computeSolarPosition(39.9, 6, 21, 12, 0).sunriseHour));
  });

  it("renders fully in Chinese when language is zh-CN", () => {
    const html = renderToStaticMarkup(
      createElement(SunStudyPanel, { state: DEFAULT_SUN_STUDY_STATE, language: "zh-CN" }),
    );
    expect(html).toContain("太阳与阴影研究");
    expect(html).toContain("高度角");
    expect(html).toContain("方位角");
    expect(html).toContain("夏至");
    expect(html).toContain("北京");
    expect(html).not.toContain("Sun &amp; Shadow Study");
  });

  it("works uncontrolled from initialState", () => {
    const html = renderToStaticMarkup(
      createElement(SunStudyPanel, {
        initialState: createSunStudyState({ latitudeDeg: 45.8, city: "Harbin", solarHour: 9 }),
        language: "en",
      }),
    );
    expect(html).toContain("Harbin");
    expect(html).toContain('value="45.8"');
    expect(html).toContain("09:00");
  });
});

/* ------------------------------------------------------------------ */
/* RhinoStatusBar Sun chip                                             */
/* ------------------------------------------------------------------ */

function statusBarProps(patch: Partial<RhinoStatusBarProps> = {}): RhinoStatusBarProps {
  return {
    cursorPos: [0, 0, 0],
    activeLayer: "Default",
    aids: DEFAULT_AIDS,
    selectedCount: 0,
    totalObjects: 3,
    lastCommand: null,
    isTauri: false,
    onToggleAid: () => undefined,
    onGumballModeChange: () => undefined,
    onRunCommand: () => undefined,
    language: "en",
    ...patch,
  };
}

describe("RhinoStatusBar Sun chip", () => {
  it("renders the Sun chip immediately after the Filter chip", () => {
    const html = renderToStaticMarkup(createElement(RhinoStatusBar, statusBarProps()));
    expect(html).toContain('data-testid="status-sun-study"');
    const filterIdx = html.indexOf('data-testid="status-selection-filter"');
    const sunIdx = html.indexOf('data-testid="status-sun-study"');
    const autoCPlaneIdx = html.indexOf("AutoCPlane");
    expect(filterIdx).toBeGreaterThanOrEqual(0);
    expect(sunIdx).toBeGreaterThan(filterIdx);
    expect(sunIdx).toBeLessThan(autoCPlaneIdx);
    expect(html).toContain(">Sun<");
  });

  it("marks the chip active and open while the study panel is open", () => {
    const html = renderToStaticMarkup(
      createElement(RhinoStatusBar, statusBarProps({ sunStudyOpen: true, sunStudyActive: true })),
    );
    const match = /<button[^>]*data-testid="status-sun-study"[^>]*>/.exec(html);
    expect(match?.[0] ?? "").toContain("is-active");
    expect(match?.[0] ?? "").toContain('aria-pressed="true"');
    expect(match?.[0] ?? "").toContain('data-sun-study-open="true"');
  });

  it("still renders an inactive Sun chip when the new props are omitted", () => {
    const html = renderToStaticMarkup(createElement(RhinoStatusBar, statusBarProps()));
    const match = /<button[^>]*data-testid="status-sun-study"[^>]*>/.exec(html);
    expect(match?.[0] ?? "").toContain('aria-pressed="false"');
    expect(match?.[0] ?? "").toContain('data-sun-study-open="false"');
  });
});

/* ------------------------------------------------------------------ */
/* App wiring (source-level regression guards)                         */
/* ------------------------------------------------------------------ */

describe("App Sun Study wiring", () => {
  const appSource: string = rawAppSource;

  it("lazy-imports SunStudyPanel as its own chunk", () => {
    expect(appSource).toContain('lazy(() => import("./components/SunStudyPanel"))');
    expect(appSource).not.toContain('import SunStudyPanel from "./components/SunStudyPanel"');
  });

  it("intercepts Sun/SunStudy before the first lazy gap-fill delegation", () => {
    const handlerIdx = appSource.indexOf("applySunStudyCommand(name)");
    const lazyIdx = appSource.indexOf("await executeGapFillR67CommandLazy(");
    expect(handlerIdx).toBeGreaterThanOrEqual(0);
    expect(lazyIdx).toBeGreaterThanOrEqual(0);
    expect(handlerIdx).toBeLessThan(lazyIdx);
  });

  it("handles SunOn/SunOff before catalog resolution in the raw entry point", () => {
    expect(appSource).toContain('cmd !== "sunon"');
    expect(appSource).toContain('cmd !== "sunoff"');
    expect(appSource).toContain("if (applySunStudyCommand(showcaseToken))");
  });

  it("syncs panel changes into rhinoOptions.render elevation/azimuth/shadows", () => {
    expect(appSource).toContain("sunElevationDeg: pos.altitudeDeg");
    expect(appSource).toContain("sunAzimuthDeg");
    expect(appSource).toContain("shadowsEnabled: canonical.shadows");
    expect(appSource).toContain("handleSunStudyChange");
  });

  it("logs solar altitude and azimuth for the Sun command", () => {
    expect(appSource).toContain("Sun Study ${open ? \"on\" : \"off\"}");
    expect(appSource).toContain("altitude ${pos.altitudeDeg.toFixed(1)}°");
    expect(appSource).toContain("azimuth ${sunAzimuthDeg.toFixed(1)}°");
  });

  it("renders the panel from sunStudyOpen state and passes the chip props", () => {
    expect(appSource).toContain("{sunStudyOpen && (");
    expect(appSource).toContain("<SunStudyPanel");
    expect(appSource).toContain("onToggleSunStudy={() => runCommand(\"Sun\")}");
    expect(appSource).toContain("sunStudyOpen={sunStudyOpen}");
  });
});
