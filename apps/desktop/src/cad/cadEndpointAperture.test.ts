import { expect, it } from "vitest";
import {
  buildCadEndpointAperture, MAX_CAD_APERTURE_ENDPOINTS, type CadEndpointPick, type CadRawTopView,
} from "./cadEndpointAperture";
import type { RawCadCalibrationEndpoint } from "./calibrateCadByKnownLength";

const source = { id: "survey-07", sha256: "AC".repeat(32) };
const end = (i: number, x: number, y: number, z = 0, side: 0 | 1 = 0): RawCadCalibrationEndpoint =>
  ({ space: "dxf-model-wcs-raw", source, entityPath: [i], endpoint: side, position: [x, y, z] });
const view: CadRawTopView = { centerRawXY: [0, 0], cssWidth: 400, cssHeight: 300, cssPxPerRawUnit: 10 };
function index(ends: RawCadCalibrationEndpoint[]) {
  const built = buildCadEndpointAperture(source, ends);
  if (!built) throw Error("Expected valid source");
  return built;
}
function selected(r: ReturnType<ReturnType<typeof index>["query"]>): CadEndpointPick {
  if (r.kind !== "unique") throw Error("Expected unique, got " + r.kind);
  return r;
}

it("returns one marker and immutable source XYZ/record/side; pan and zoom preserve identity", () => {
  const raw = end(9, 2, 1, 17, 1);
  const a = index([raw, end(2, -2, -1)]);
  const hit = selected(a.query(view, [220, 140]));
  expect(hit.markerCssXY).toEqual([220, 140]);
  expect(hit.endpoint).toEqual({ ...raw, source: { ...source, sha256: source.sha256.toLowerCase() } });
  expect(Object.isFrozen(hit.endpoint.position)).toBe(true);
  expect(Object.isFrozen(hit.endpoint.entityPath)).toBe(true);
  expect(hit.id).toBe(selected(a.query({ ...view, centerRawXY: [2, 1], cssPxPerRawUnit: 33 }, [200, 150])).id);
  expect(a.pair(hit, selected(a.query(view, [180, 160])))).toMatchObject({
    ok: true, endpoints: [{ position: [2, 1, 17], entityPath: [9], endpoint: 1 }, { entityPath: [2] }],
  });
});

it("tests the inclusive CSS circle, not the bounding square or model-unit radius", () => {
  expect(index([end(0, .8, 0)]).query(view, [200, 150]).kind).toBe("unique");
  expect(index([end(0, .800001, 0)]).query(view, [200, 150]).kind).toBe("none");
  expect(index([end(0, .7, .7)]).query(view, [200, 150]).kind).toBe("none");
  const a = index([end(0, .8, 0)]);
  expect(a.query({ ...view, cssPxPerRawUnit: 5 }, [200, 150]).kind).toBe("unique");
  expect(a.query({ ...view, cssPxPerRawUnit: 20 }, [200, 150]).kind).toBe("none");
});

it("clips candidates and the pointer to the same preview, including pane edges", () => {
  const a = index([end(0, 20, 0), end(1, 20.09, 0), end(2, 0, 15), end(3, 0, 15.09)]);
  expect(selected(a.query(view, [399, 150])).markerCssXY).toEqual([400, 150]);
  expect(selected(a.query(view, [200, 1])).markerCssXY).toEqual([200, 0]);
  expect(a.query(view, [401, 150]).kind).toBe("none");
  expect(a.query(view, [200, -1]).kind).toBe("none");
  expect(a.query({ ...view, cssHeight: 0 }, [200, 0]).kind).toBe("invalid-view");
  expect(a.query(view, [200, 150], NaN).kind).toBe("invalid-view");
});

it("does not rank near or overlapping ends; it never invents a midpoint or closure witness", () => {
  const centre = end(0, 0, 0);
  for (const rival of [end(1, 0, 0, 20), end(1, .5, 0), end(0, .2, 0, 0, 1)]) {
    expect(index([centre, rival]).query(view, [200, 150]).kind).toBe("ambiguous");
    expect(index([rival, centre]).query(view, [200, 150]).kind).toBe("ambiguous");
  }
  const a = index([end(0, -2, 0), end(0, 2, 0, 0, 1)]);
  expect(a.query(view, [200, 150]).kind).toBe("none");
  expect(a.pair(selected(a.query(view, [180, 150])), selected(a.query(view, [220, 150]))))
    .toEqual({ ok: false, reason: "same-line" });
});

it("refuses forged, stale and cross-source witnesses", () => {
  const inA = end(1, -2, 0), inB = end(2, 2, 0);
  const old = index([inA, inB]), next = index([inB, inA]);
  const a = selected(old.query(view, [180, 150])), b = selected(next.query(view, [220, 150]));
  expect(a.id).toBe(selected(next.query(view, [180, 150])).id);
  expect(next.pair(a, b)).toEqual({ ok: false, reason: "foreign-pick" });
  expect(next.pair({ ...a }, b)).toEqual({ ok: false, reason: "foreign-pick" });
  expect(buildCadEndpointAperture(source, [{ ...inA, source: { ...source, sha256: "bc".repeat(32) } }])).toBeNull();
});

it("defends the snapshot against mutation and rejects malformed, duplicate or oversized evidence", () => {
  const position: [number, number, number] = [2, 1, 17], entityPath = [9, 17];
  const original = { ...end(9, 2, 1, 17, 1), position, entityPath };
  const a = index([original]);
  position[0] = 50; entityPath[0] = 19;
  expect(selected(a.query(view, [220, 140])).endpoint.entityPath).toEqual([9, 17]);
  for (const bad of [
    { ...original, position: [NaN, 0, 0] }, { ...original, space: "model-metres" },
    { ...original, entityPath: [-1] }, { ...original, entityPath: Array<number>(1) },
  ]) expect(buildCadEndpointAperture(source, [bad as RawCadCalibrationEndpoint])).toBeNull();
  expect(buildCadEndpointAperture(source, [original, original])).toBeNull();
  expect(buildCadEndpointAperture(source, Array(MAX_CAD_APERTURE_ENDPOINTS + 1))).toBeNull();
});

it("precisely distinguishes 8 px ambiguity at a large survey origin", () => {
  const cx = 1e15, cy = -1e15;
  const top = { ...view, centerRawXY: [cx, cy] as const, cssPxPerRawUnit: 64 };
  const target = end(1, cx + .125, cy - .125, 6);
  const outside = end(0, cx + .375, cy - .125, 6);
  expect(index([target, end(2, cx + .25, cy - .125, 6)]).query(top, [208, 158]).kind).toBe("ambiguous");
  for (const rows of [[target, outside], [outside, target]]) {
    expect(selected(index(rows).query(top, [208, 158])).endpoint.position).toEqual(target.position);
    expect(index(rows).query(top, [207.999, 150]).kind).toBe("none");
  }
});

it.each([8_000, 50_000])("finds the late witness among %i points at five scales and either draw order", count => {
  const rows = Array.from({ length: count - 1 }, (_, i) =>
    end(i, 20 + (i % 1000) * .5, 20 + Math.floor(i / 1000) * .5, i % 11));
  const target = end(count - 1, 0, 0, 20);
  rows.push(target);
  for (const order of [rows, [...rows].reverse()]) {
    const a = index(order);
    for (const cssPxPerRawUnit of [.5, 1, 3, 10, 80]) {
      const q = { ...view, cssPxPerRawUnit };
      expect(selected(a.query(q, [200, 150])).endpoint.position).toEqual(target.position);
      expect(a.query(q, [200, 137]).kind).toBe("none");
    }
  }
});

it("agrees with exhaustive circle membership on 220 views", () => {
  const rows = Array.from({ length: 3000 }, (_, i) =>
    end(i, 40 * Math.sin(i * 17.1), 30 * Math.cos(i * 11.4), i % 11));
  const a = index(rows);
  for (let i = 0; i < 220; i++) {
    const q = { ...view, centerRawXY: [Math.sin(i * .2) * 5, Math.cos(i * .6) * 7] as const, cssPxPerRawUnit: 4 + i % 24 };
    const pointer = [200 + Math.sin(i * .5) * 180, 150 + Math.cos(i * .8) * 140] as const;
    const hits = rows.filter(row => {
      const x = 200 + (row.position[0] - q.centerRawXY[0]) * q.cssPxPerRawUnit;
      const y = 150 - (row.position[1] - q.centerRawXY[1]) * q.cssPxPerRawUnit;
      return x >= 0 && x <= 400 && y >= 0 && y <= 300 && Math.hypot(x - pointer[0], y - pointer[1]) <= 8;
    });
    const actual = a.query(q, pointer);
    expect(actual.kind).toBe(!hits.length ? "none" : hits.length === 1 ? "unique" : "ambiguous");
    if (actual.kind === "unique") expect(actual.endpoint.entityPath).toEqual(hits[0].entityPath);
  }
});
