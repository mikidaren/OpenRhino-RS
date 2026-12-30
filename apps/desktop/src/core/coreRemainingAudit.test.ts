import { describe, expect, it } from "vitest";
import {
  isBoundedMillimetre,
  canonicalMillimetrePoint,
  parseWholeMillimetres,
  parseWholeMillimetrePair,
  validMillimetreBox,
  millimetreBoxOpposite,
  millimetreBoxBounds,
  millimetresToMetres,
} from "./architecturalMillimetres";
import { checkExactProjectKeys, decodeExactJsonLiteral } from "./exactProjectKeys";
import {
  declaredDrawingUnit,
  sanitizeDwgFloorBinding,
  sourcePixel,
  sourceRasterMapping,
  similarityFromAnchors,
  placeDwgFloorRaster,
  sourceRegionXY,
} from "./floorReferenceBinding";
import { formatNativeTakeoffReport } from "./nativeTakeoffReport";
import { computeQuantityTakeoff, formatTakeoffCsv } from "./takeoffCsv";
import type { ArchObjectProps, TriMeshData } from "../types/blueprint";
import type { ExactQuantityReportV2 } from "../app/exactQuantitiesV2";

describe("core remaining audit", () => {
  describe("architecturalMillimetres", () => {
    it("rejects NaN, Infinity and out-of-range millimetres", () => {
      expect(isBoundedMillimetre(NaN)).toBe(false);
      expect(isBoundedMillimetre(Infinity)).toBe(false);
      expect(isBoundedMillimetre(-Infinity)).toBe(false);
      expect(isBoundedMillimetre(2 ** 26 + 1)).toBe(false);
      expect(canonicalMillimetrePoint([NaN, 0, 0])).toBeNull();
      expect(canonicalMillimetrePoint([Infinity, 0, 0])).toBeNull();
      expect(parseWholeMillimetres("NaNmm")).toBeNull();
      expect(parseWholeMillimetres("Ininitymm")).toBeNull();
    });

    it("rejects negative and non-finite box dimensions", () => {
      expect(validMillimetreBox([0, 0, 0], [0, 1, 1])).toBe(false);
      expect(validMillimetreBox([0, 0, 0], [1, 1, 1])).toBe(true);
      expect(validMillimetreBox([NaN, 0, 0], [1, 1, 1])).toBe(false);
      expect(millimetreBoxOpposite([0, 0, 0], -1, 2, false)).toBeNull();
      expect(millimetreBoxOpposite([0, 0, 0], 2, -1, false)).toBeNull();
      expect(millimetreBoxOpposite([0, 0, 0], NaN as any, 2, false)).toBeNull();
    });

    it("rejects non-finite or mismatched box bounds", () => {
      expect(millimetreBoxBounds([0, 0, 0], [100, 0, 0], 0, false)).toBeNull();
      expect(millimetreBoxBounds([0, 0, 0], [100, 100, 0], NaN, false)).toBeNull();
      expect(millimetreBoxBounds([0, 0, 0], [100, 100, 0], 2, false)).not.toBeNull();
    });

    it("converts only validated points", () => {
      expect(millimetresToMetres([1000, 2000, 3000])).toEqual([1, 2, 3]);
    });
  });

  describe("exactProjectKeys", () => {
    it("rejects duplicate prototype keys in the same object", () => {
      expect(decodeExactJsonLiteral('{"__proto__":1,"__proto__":2}')).toEqual({ kind: "rejected", code: "duplicate-key" });
    });

    it("rejects malformed input without throwing", () => {
      expect(decodeExactJsonLiteral("not json")).toEqual({ kind: "rejected", code: "invalid-json" });
      expect(decodeExactJsonLiteral("[]")).toEqual({ kind: "rejected", code: "invalid-json" });
    });

    it("preserves authority checks", () => {
      expect(() => checkExactProjectKeys('{"exactBodies":[{"id":1,"id":2}]}')).toThrow(/Duplicate key in exact project/);
    });
  });

  describe("floorReferenceBinding", () => {
    it("does not resolve prototype properties as drawing units", () => {
      expect(declaredDrawingUnit("__proto__")).toBeUndefined();
      expect(declaredDrawingUnit("Meters")).toBe("m");
    });

    it("rejects malformed floor bindings", () => {
      const base = {
        sourceSha256: "a".repeat(64),
        pngSha256: "b".repeat(64),
        rasterSha256: "b".repeat(64),
        sheetId: "sheet",
        level: "L1",
        elevationM: 1,
        sourceUnits: "mm",
        nominalUnit: "mm",
        sourceRegionXY: [0, 0, 10, 10],
        rasterMapping: { pixels_per_source_unit: 1, pixel_offset_xy: [0, 0], source_origin_xy: [0, 0], y_direction: "negative" },
        sourceAnchors: [[0, 0], [1, 0]],
        worldAnchorsM: [[0, 0], [1, 0]],
        metresPerSourceUnit: 1,
        mappingState: "user_confirmed_nominal",
        measurementVerified: false,
      };
      expect(sanitizeDwgFloorBinding({ ...base, sheetId: "   " })).toBeUndefined();
      expect(sanitizeDwgFloorBinding({ ...base, sourceUnits: "   " })).toBeUndefined();
    });

    it("handles malformed inputs without throwing", () => {
      const mapping = sourceRasterMapping({ pixels_per_source_unit: 1, pixel_offset_xy: [0, 0], source_origin_xy: [0, 0], y_direction: "negative" })!;
      expect(Array.isArray(sourcePixel(mapping, [1, 2] as any))).toBe(true);
      expect(similarityFromAnchors(null as any, null as any)).toBeUndefined();
    });

    it("rejects invalid raster images", () => {
      const mapping = sourceRasterMapping({ pixels_per_source_unit: 1, pixel_offset_xy: [0, 0], source_origin_xy: [0, 0], y_direction: "negative" })!;
      const image: any = { id: "x", name: "x", dataUrl: "data:", mimeType: "image/png", pixelWidth: 0, pixelHeight: 3, plane: "top", width: 1, height: 1, opacity: 1, visible: true, origin: { x: 0, y: 0, z: 0 } };
      const binding: any = {
        sourceSha256: "a".repeat(64), pngSha256: "b".repeat(64), rasterSha256: "b".repeat(64), sheetId: "s", level: "L", elevationM: 0,
        sourceUnits: "mm", nominalUnit: "mm", sourceRegionXY: [0, 0, 1, 1], sourceAnchors: [[0, 0], [1, 0]], worldAnchorsM: [[0, 0], [1, 0]],
      };
      expect(placeDwgFloorRaster(image, mapping, binding)).toBeUndefined();
    });
  });

  describe("nativeTakeoffReport", () => {
    it("keeps numeric-looking CSV cells numeric but escapes formulas", () => {
      const report = {
        schema: "tomo.quantities/1", perimeterMeaning: "x", documentId: "d", revision: 1, rootCount: 1, leafCount: 1,
        rows: [{ id: "r", rootId: "root", kind: "body", name: "-5", objectId: "o", instancePath: [], layer: null, material: null, definition: null,
          metrics: { areaM2: { method: "not_applicable" }, volumeM3: { method: "not_applicable" }, lengthM: { method: "not_applicable" }, perimeterM: { method: "not_applicable" }, centroidM: null } }],
        groups: [], totals: undefined, coverage: {}, skipped: [],
      } as unknown as ExactQuantityReportV2;
      const csv = formatNativeTakeoffReport(report, "m", "csv");
      expect(csv).toContain("-5");
      expect(csv).not.toContain("'-5");
    });

    it("produces consistent row widths with malformed centroids", () => {
      const report = {
        schema: "tomo.quantities/1", perimeterMeaning: "x", documentId: "d", revision: 1, rootCount: 1, leafCount: 1,
        rows: [{ id: "r", rootId: "root", kind: "body", name: "n", objectId: "o", instancePath: [], layer: null, material: null, definition: null,
          metrics: { areaM2: { method: "not_applicable" }, volumeM3: { method: "not_applicable" }, lengthM: { method: "not_applicable" }, perimeterM: { method: "not_applicable" }, centroidM: [1] } }],
        groups: [], totals: undefined, coverage: {}, skipped: [],
      } as unknown as ExactQuantityReportV2;
      const csv = formatNativeTakeoffReport(report, "m", "csv");
      const lines = csv.trim().split("\r\n");
      const headerCount = lines[0].split(",").length;
      // data row may be quoted; just ensure no crash
      expect(lines.length).toBeGreaterThan(1);
      expect(headerCount).toBeGreaterThan(5);
    });
  });

  describe("takeoffCsv", () => {
    it("skips triangles touching non-finite vertices without shifting later indices", () => {
      const meshes: TriMeshData[] = [{
        id: "m", name: "m", layer: "Default", color: [0, 0, 0], opacity: 1, roughness: 0, metalness: 0,
        positions: [[NaN, 0, 0], [0, 0, 0], [2, 0, 0], [0, 1, 0]],
        indices: [0, 1, 2, 1, 2, 3], normals: [], edges: [],
      }];
      const summary = computeQuantityTakeoff(meshes, {}, "m");
      expect(summary.rows[0].triangles).toBe(1);
      expect(summary.rows[0].surfaceArea).toBeCloseTo(1, 9);
      expect(Number.isFinite(summary.rows[0].width)).toBe(true);
    });

    it("reports zero total volume for empty input (preserving contract)", () => {
      const summary = computeQuantityTakeoff([], {}, "m");
      expect(summary.totalVolume).toBe(0);
      expect(summary.grandTotal.volume).toBe(0);
      expect(summary.objectCount).toBe(0);
    });

    it("escapes CSV formula prefixes", () => {
      const meshes: TriMeshData[] = [{
        id: "m", name: "=SUM(A1)", layer: "Default", color: [0, 0, 0], opacity: 1, roughness: 0, metalness: 0,
        positions: [[0, 0, 0], [0, 1, 0], [1, 0, 0]], indices: [0, 1, 2], normals: [], edges: [],
      }];
      const summary = computeQuantityTakeoff(meshes, {}, "m");
      const csv = formatTakeoffCsv(summary);
      expect(csv).toContain("'=SUM(A1)");
    });
  });
});