import { describe, expect, it } from "vitest";
import {
  annotationAnchorPosition,
  buildDraftingGroup,
  buildSheetDxf,
  defaultLayoutSheet,
  generateHatchSegments,
} from "../viewport/drafting";
import { readSolidHatch } from "../cad/dxfSolidHatch";
import { restoreResponse } from "../materials/detailSettings";

describe("Round 8 regressions (Packages U/V)", () => {
  it("returns real anchors for dim_ordinate and dim_curve_length", () => {
    expect(annotationAnchorPosition({ kind: "dim_ordinate", id: "o1", axis: "x", coordinate: 4 })).toEqual([4, 0, 0]);
    expect(annotationAnchorPosition({ kind: "dim_ordinate", id: "o2", axis: "y", coordinate: 7 })).toEqual([0, 7, 0]);
    expect(annotationAnchorPosition({ kind: "dim_ordinate", id: "o3", axis: "z", coordinate: -2 })).toEqual([0, 0, -2]);
    expect(
      annotationAnchorPosition({
        kind: "dim_curve_length",
        id: "c1",
        curve: {
          id: "crv",
          name: "c",
          kind: "Polyline",
          points: [
            { x: 0, y: 0, z: 0 },
            { x: 5, y: 6, z: 7 },
            { x: 10, y: 0, z: 0 },
          ],
          closed: false,
          layer: "0",
        },
      }),
    ).toEqual([5, 6, 7]);
  });

  it("sanitizes newlines and control chars in buildSheetDxf title-block and detail text", () => {
    const sheet = {
      ...defaultLayoutSheet(),
      project: "Line1\r\nLine2\x07",
      details: [{ id: "d1", name: "Plan\nA\x00", view: "top" as const, scale: 100 }],
    };
    const dxf = buildSheetDxf(sheet, [], []);
    expect(dxf).not.toContain("Line1\r\nLine2");
    expect(dxf).not.toContain("\x07");
    expect(dxf).not.toContain("\x00");
    expect(dxf).toContain("Line1 Line2");
    expect(dxf).toContain("Plan A");
  });

  it("caps generateHatchSegments scanlines on huge boundary with tiny spacing", () => {
    const boundary: [number, number][] = [
      [0, 0],
      [10000, 0],
      [10000, 10000],
      [0, 10000],
    ];
    const segs = generateHatchSegments(boundary, 0.01, 0, false);
    expect(segs.length).toBeGreaterThan(0);
    expect(segs.length).toBeLessThanOrEqual(2005);
  });

  it("handles extreme negative arc and ellipse angles in readSolidHatch without hanging", () => {
    const arcTokens = [
      { code: 70, value: "1" },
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
    ];
    const arcResult = readSolidHatch(arcTokens);
    expect(arcResult).not.toBeNull();

    const ellipseTokens = [
      { code: 70, value: "1" },
      { code: 91, value: "1" },
      { code: 92, value: "0" },
      { code: 93, value: "1" },
      { code: 72, value: "3" },
      { code: 10, value: "0" },
      { code: 20, value: "0" },
      { code: 11, value: "5" },
      { code: 21, value: "0" },
      { code: 40, value: "0.5" },
      { code: 50, value: "0" },
      { code: 51, value: "-1e12" },
      { code: 73, value: "1" },
    ];
    const ellipseResult = readSolidHatch(ellipseTokens);
    expect(ellipseResult).not.toBeNull();
  });

  it("keeps 180-degree dim_angle arc in XY plane instead of spiking along +Z", () => {
    const prevDoc = (globalThis as { document?: Document }).document;
    const fakeCanvas = () => ({
      width: 64,
      height: 32,
      getContext: () => ({
        font: "",
        fillStyle: "",
        textAlign: "",
        textBaseline: "",
        measureText: (t: string) => ({ width: t.length * 8 }),
        clearRect: () => {},
        fillRect: () => {},
        fillText: () => {},
      }),
    });
    (globalThis as { document?: Document }).document = { createElement: fakeCanvas } as unknown as Document;
    try {
      const group = buildDraftingGroup(
        [
          {
            kind: "dim_angle",
            id: "a1",
            vertex: { x: 0, y: 0, z: 0 },
            p1: { x: 5, y: 0, z: 0 },
            p2: { x: -5, y: 0, z: 0 },
          },
        ],
        null,
        () => {},
      );
      let maxAbsZ = 0;
      let lineCount = 0;
      group.traverse((obj) => {
        if ((obj as { isLine?: boolean }).isLine !== true) return;
        const geo = (obj as { geometry?: { getAttribute?: (k: string) => { count: number; getZ: (i: number) => number } } }).geometry;
        const pos = geo?.getAttribute?.("position");
        if (!pos) return;
        lineCount++;
        for (let i = 0; i < pos.count; i++) {
          maxAbsZ = Math.max(maxAbsZ, Math.abs(pos.getZ(i)));
        }
      });
      expect(lineCount).toBeGreaterThan(0);
      expect(maxAbsZ).toBeLessThan(1e-4);
    } finally {
      if (prevDoc === undefined) delete (globalThis as { document?: Document }).document;
      else (globalThis as { document?: Document }).document = prevDoc;
    }
  });

  it("falls back safely when detailSettings localStorage contains corrupt JSON", () => {
    const prev = (globalThis as { localStorage?: Storage }).localStorage;
    const store = new Map<string, string>();
    const fakeStorage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => { store.set(k, v); },
      removeItem: (k: string) => { store.delete(k); },
      clear: () => { store.clear(); },
      key: () => null,
      length: 0,
    } as unknown as Storage;
    (globalThis as { localStorage?: Storage }).localStorage = fakeStorage;
    try {
      store.set("tomo3d.finish.detail.v1.concrete", "{not valid json");
      expect(() => restoreResponse([])).not.toThrow();
    } finally {
      if (prev === undefined) delete (globalThis as { localStorage?: Storage }).localStorage;
      else (globalThis as { localStorage?: Storage }).localStorage = prev;
    }
  });
});
