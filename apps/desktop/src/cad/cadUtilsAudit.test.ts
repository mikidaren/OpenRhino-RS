import { expect, it } from "vitest";
import {
  buildCadEndpointAperture,
  projectCadTopEndpoint,
} from "./cadEndpointAperture";
import {
  calibrateCadByKnownLength,
  transformCalibratedCadPoint,
} from "./calibrateCadByKnownLength";
import { ocsBasis, circularSamples, circularAxes } from "./dxfCircularSamples";
import { readSolidHatch, triangulateHatchLoops } from "./dxfSolidHatch";
import {
  computeLayerIsolation,
  releaseLayerIsolation,
  stageLayerIsolation,
} from "./layerIsolation";

const source = { id: "audit-src", sha256: "AB".repeat(32) };

it("aperture rejects null/undefined/oversized endpoint evidence", () => {
  expect(buildCadEndpointAperture(source as any, null as any)).toBeNull();
  expect(buildCadEndpointAperture(source as any, undefined as any)).toBeNull();
});

it("aperture query tolerates null views and non-finite pointer/radius", () => {
  const view = { centerRawXY: [0, 0], cssWidth: 100, cssHeight: 80, cssPxPerRawUnit: 5 } as any;
  const aperture = buildCadEndpointAperture(source as any, [])!;
  expect(aperture.query(null as any, [0, 0])).toEqual({ kind: "invalid-view" });
  expect(aperture.query(view, [NaN, 0])).toEqual({ kind: "invalid-view" });
  expect(aperture.query(view, [0, 0], Infinity)).toEqual({ kind: "invalid-view" });
  expect(aperture.query(view, [0, 0], 0)).toEqual({ kind: "invalid-view" });
});

it("projectCadTopEndpoint rejects null/invalid views", () => {
  expect(projectCadTopEndpoint(null as any, [0, 0])).toBeNull();
  expect(projectCadTopEndpoint({ centerRawXY: [NaN, 0], cssWidth: 10, cssHeight: 10, cssPxPerRawUnit: 1 } as any, [0, 0])).toBeNull();
});

it("calibration refuses null input and non-finite/zero/negative known lengths", () => {
  expect(calibrateCadByKnownLength(null as any)).toMatchObject({ ok: false, reason: "invalid-endpoint" });
  const a = { space: "dxf-model-wcs-raw", source, position: [0, 0, 0], entityPath: [1], endpoint: 0 } as any;
  const b = { space: "dxf-model-wcs-raw", source, position: [6, 0, 0], entityPath: [2], endpoint: 1 } as any;
  const known = { value: 6, unit: "m", confirmedByUser: true, basis: "drawing-dimension", reference: "dim" } as any;
  const base = { source, endpoints: [a, b], known, mode: { kind: "preserve-source-origin" } } as any;
  for (const value of [NaN, Infinity, -Infinity, 0, -1]) {
    expect(calibrateCadByKnownLength({ ...base, known: { ...known, value } })).toMatchObject({ ok: false, reason: "unconfirmed-length" });
  }
});

it("transformCalibratedCadPoint tolerates null transform/point", () => {
  const point = { space: "dxf-model-wcs-raw", source, position: [0, 0, 0] } as any;
  expect(transformCalibratedCadPoint(null as any, point)).toBeNull();
  const result = calibrateCadByKnownLength({
    source,
    endpoints: [
      { space: "dxf-model-wcs-raw", source, position: [0, 0, 0], entityPath: [1], endpoint: 0 },
      { space: "dxf-model-wcs-raw", source, position: [6, 0, 0], entityPath: [2], endpoint: 1 },
    ],
    known: { value: 6, unit: "m", confirmedByUser: true, basis: "drawing-dimension", reference: "dim" },
    mode: { kind: "preserve-source-origin" },
  } as any);
  expect(result.ok).toBe(true);
  if (result.ok) {
    expect(transformCalibratedCadPoint(result.transform, null as any)).toBeNull();
  }
});

it("ocsBasis and circularSamples guard degenerate/invalid input", () => {
  expect(ocsBasis(null as any)).toEqual([[1, 0, 0], [0, 1, 0]]);
  expect(ocsBasis([0, 0, 0] as any)).toEqual([[1, 0, 0], [0, 1, 0]]);
  expect(circularSamples(null as any, true, (p: any) => p)).toBeNull();
  expect(circularSamples([[0, 0, 0]] as any, true, (p: any) => p)).toBeNull();
});

it("circularAxes rejects malformed axes", () => {
  expect(circularAxes(undefined)).toBe(true);
  expect(circularAxes([ [1, 0], [0, 1, 0] ] as any)).toBe(false);
  expect(circularAxes([ [NaN, 0, 0], [0, 1, 0] ] as any)).toBe(false);
});

it("readSolidHatch tolerates null/empty tokens and extreme angles", () => {
  expect(readSolidHatch(null as any)).toBeNull();
  expect(readSolidHatch([] as any)).toBeNull();
  const arcTokens = [
    { code: 91, value: "1" },
    { code: 92, value: "0" },
    { code: 93, value: "1" },
    { code: 72, value: "2" },
    { code: 10, value: "0" },
    { code: 20, value: "0" },
    { code: 40, value: "5" },
    { code: 50, value: "0" },
    { code: 51, value: "-1e12" },
    { code: 73, value: "1" },
  ] as any;
  expect(readSolidHatch(arcTokens)).not.toBeNull();
});

it("triangulateHatchLoops tolerates null/empty loops", () => {
  expect(triangulateHatchLoops(null as any)).toBeNull();
  expect(triangulateHatchLoops([] as any)).toBeNull();
});

it("layer isolation tolerates null inputs", () => {
  expect(computeLayerIsolation(null as any, null as any)).toEqual({ visibleLayers: [], hiddenLayers: [] });
  expect(releaseLayerIsolation(null as any, null as any)).toEqual({ meshIds: [], curveIds: [] });
  expect(stageLayerIsolation(null as any, null as any)).toMatchObject({
    owned: { meshIds: [], curveIds: [] },
    hidden: { meshIds: [], curveIds: [] },
  });
});

it("layer isolation does not collide on prototype-ish layer names", () => {
  const r = computeLayerIsolation(new Set(["__proto__"]), ["__proto__", "toString", "constructor"]);
  expect(r.visibleLayers).toEqual(["__proto__"]);
  expect(r.hiddenLayers).toEqual(["toString", "constructor"]);
});

it("layer isolation stage/release round-trips with previous ownership", () => {
  const old = { meshIds: ["private"], curveIds: ["hidden-curve"] };
  const a = stageLayerIsolation(old, { meshIds: ["b", "private"], curveIds: ["hidden-curve", "guide"] });
  expect(a.owned).toEqual({ meshIds: ["b"], curveIds: ["guide"] });
  const during = { ...a.hidden, meshIds: [...a.hidden.meshIds, "late"] };
  const b = stageLayerIsolation(during, { meshIds: ["a", "private"], curveIds: ["hidden-curve"] }, a.owned);
  expect(b.hidden).toEqual({ meshIds: ["private", "late", "a"], curveIds: ["hidden-curve"] });
  expect(releaseLayerIsolation(b.hidden, b.owned)).toEqual({ meshIds: ["private", "late"], curveIds: ["hidden-curve"] });
});