import { expect, it } from "vitest";
import {
  calibrateCadByKnownLength, transformCalibratedCadPoint, type CadCalibrationSource,
  type CadKnownLength, type RawCadCalibrationEndpoint, type RawCadCalibrationPoint,
} from "./calibrateCadByKnownLength";

const source = { id: "survey-01", sha256: "AB".repeat(32) };
const known: CadKnownLength = {
  value: 6000, unit: "mm", confirmedByUser: true,
  basis: "drawing-dimension", reference: "Verified dimension A–B",
};
function endpoint(position: RawCadCalibrationEndpoint["position"], end: 0 | 1): RawCadCalibrationEndpoint {
  return { space: "dxf-model-wcs-raw", source, position, entityPath: [3, 12, 1], endpoint: end };
}
const a = endpoint([0, 0, 0], 0);
const b = endpoint([6000, 0, 0], 1);
const mode = {kind:"preserve-source-origin"} as const;
const input = {source, endpoints:[a,b] as const, known, mode};
const calibrated = (i: Parameters<typeof calibrateCadByKnownLength>[0] = input) => {
  const result = calibrateCadByKnownLength(i);
  if (!result.ok) throw Error(result.reason);
  return result;
};

it("converts an explicit 6000 mm dimension across 6000 raw units to 6 m", () => {
  const result = calibrated();
  expect(result.metresPerRawUnit).toBe(.001);
  expect(transformCalibratedCadPoint(result.transform,a)).toEqual([0,0,0]);
  expect(transformCalibratedCadPoint(result.transform,b)).toEqual([6,0,0]);
  const parsed = JSON.parse(JSON.stringify(result.evidence));
  expect(parsed).toEqual(result.evidence);
  expect(parsed.source).toEqual({id:source.id,sha256:source.sha256.toLowerCase()});
  expect(parsed.endpoints[0].entityPath).toEqual([3,12,1]);
  expect(parsed.knownMetres).toBe(6);
  expect(parsed.known.reference).toBe(known.reference);
});

it("preserves georeferenced source offsets when requested and anchors only when given a metre datum", () => {
  const base = endpoint([40_000_000,50_000_000,450],0);
  const far = endpoint([40_006_000,50_000_000,450],1);
  const endpoints = [base,far] as const;
  const kept = calibrated({...input,endpoints});
  expect(transformCalibratedCadPoint(kept.transform,base)).toEqual([40000,50000,.45]);
  expect(transformCalibratedCadPoint(kept.transform,far)).toEqual([40006,50000,.45]);
  const anchored = calibrated({...input,endpoints,mode:{
    kind:"anchor-first-endpoint",firstEndpointMetres:[100,200,3],
  }});
  expect(transformCalibratedCadPoint(anchored.transform,base)).toEqual([100,200,3]);
  expect(transformCalibratedCadPoint(anchored.transform,far)).toEqual([106,200,3]);
});

it("does not accept another revision, another source, or existing model coordinates", () => {
  const result = calibrated();
  const previouslyBuilt = Object.freeze({space:"model-metres",source,position:Object.freeze([20,11,.32])});
  const otherIds: CadCalibrationSource[] = [{...source,id:"other"}, {...source,sha256:"de".repeat(32)}];
  for (const other of otherIds) {
    expect(calibrateCadByKnownLength({...input,endpoints:[a,{...b,source:other}]}))
      .toEqual({ok:false,reason:"unbound-source"});
    expect(transformCalibratedCadPoint(result.transform,{...b,source:other})).toBeNull();
  }
  expect(transformCalibratedCadPoint(result.transform,previouslyBuilt as unknown as RawCadCalibrationPoint)).toBeNull();
  expect(previouslyBuilt.position).toEqual([20,11,.32]);
});

it.each([0,-6000,NaN,Infinity])("refuses a non-positive or non-finite known length %s", value => {
  expect(calibrateCadByKnownLength({...input,known:{...known,value}}))
    .toEqual({ok:false,reason:"unconfirmed-length"});
});

it("rejects unconfirmed dimensions, absent evidence, or an implicit/unsupported unit", () => {
  for (const length of [
    {...known,confirmedByUser:false}, {...known,reference:" "},
    {...known,unit:undefined}, {...known,unit:"raw"},
  ]) expect(calibrateCadByKnownLength({...input,known:length as CadKnownLength}))
    .toEqual({ok:false,reason:"unconfirmed-length"});
});

it("rejects same or numerically unstable endpoints and malformed entity evidence", () => {
  for (const endpoints of [
    [a,{...b,position:a.position}], [a,{...b,endpoint:a.endpoint}],
    [endpoint([1e15,0,0],0),endpoint([1e15+0.25,0,0],1)],
  ] as const) expect(calibrateCadByKnownLength({...input,endpoints}))
    .toEqual({ok:false,reason:"degenerate-span"});
  expect(calibrateCadByKnownLength({...input,endpoints:[a,{...b,entityPath:[-1]}]}))
    .toEqual({ok:false,reason:"invalid-endpoint"});
});

it("rejects unsupported modes and an anchor that cannot preserve the known span", () => {
  expect(calibrateCadByKnownLength({...input,mode:{kind:"anchor-first-endpoint",firstEndpointMetres:[NaN,0,0]}}))
    .toEqual({ok:false,reason:"invalid-mode"});
  expect(calibrateCadByKnownLength({...input,mode:{kind:"anchor-first-endpoint",firstEndpointMetres:[1e30,0,0]}}))
    .toEqual({ok:false,reason:"unrepresentable-transform"});
});
