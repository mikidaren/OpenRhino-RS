import { describe, expect, it } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import {
  meshesAndCurvesTo3dmBytes,
  meshesAndCurvesToDxf,
  meshesToGlbBytes,
  meshesToGltfJson,
  meshesToPly,
  sceneToPdf2DBytes,
  sceneToSvg2D,
} from "../core/geometry/cadIoR6";
import {
  computeContourCurves,
  computeMake2D,
  computeSectionCurves,
} from "../viewport/drafting";
import { RHINO_COMMAND_CATALOG } from "../rhino/commands";
import type { TriMeshData } from "../types/blueprint";

function unitBox(): TriMeshData {
  const box = makeBox(1, 1, 1, { x: 0, y: 0, z: 0 });
  box.name = "UnitBox";
  return box;
}

function decode(bytes: Uint8Array): string {
  return new TextDecoder("utf-8").decode(bytes);
}

describe("cadIoR6 exporters on a unit box mesh", () => {
  const box = unitBox();
  const meshes = [box];

  it("DXF export contains a SECTION header", () => {
    const dxf = meshesAndCurvesToDxf(meshes, []);
    expect(dxf).toContain("SECTION");
    expect(dxf).toContain("EOF");
  });

  it("PLY export starts with the ply magic", () => {
    const ply = meshesToPly(meshes);
    expect(ply.trimStart().startsWith("ply")).toBe(true);
    expect(ply).toContain("element vertex");
    expect(ply).toContain("element face");
  });

  it("SVG export contains an <svg> root", () => {
    const svg = sceneToSvg2D(meshes, []);
    expect(svg).toContain("<svg");
    expect(svg).toContain("</svg>");
  });

  it("PDF export starts with %PDF-1.4", () => {
    const pdf = decode(sceneToPdf2DBytes(meshes, []));
    expect(pdf.startsWith("%PDF-1.4")).toBe(true);
  });

  it("glTF JSON parses with meshes; GLB starts with the glTF magic", () => {
    const gltfText = meshesToGltfJson(meshes);
    const gltf = JSON.parse(gltfText) as { asset?: { version?: string }; meshes?: unknown[] };
    expect(gltf.asset?.version).toBe("2.0");
    expect(gltf.meshes?.length ?? 0).toBeGreaterThan(0);

    const glb = meshesToGlbBytes(meshes);
    expect(decode(glb.subarray(0, 4))).toBe("glTF");
    expect(glb.length).toBeGreaterThan(20);
  });

  it("3dm export carries the 3D Geometry File Format header", () => {
    const bytes = meshesAndCurvesTo3dmBytes(meshes, []);
    expect(decode(bytes)).toContain("3D Geometry File Format");
  });
});

describe("drafting helpers on a unit box mesh", () => {
  const box = unitBox();

  it("computeMake2D returns non-empty 2D curves", () => {
    const out = computeMake2D([box], [], "top", false);
    expect(out.curves.length).toBeGreaterThan(0);
    expect(out.curves.some((c) => c.points.length >= 2)).toBe(true);
    expect(out.visibleCount + out.hiddenCount).toBeGreaterThan(0);
  });

  it("computeSectionCurves cuts the box at z = 0", () => {
    const curves = computeSectionCurves(
      [box],
      { x: 0, y: 0, z: 0 },
      { x: 0, y: 0, z: 1 },
    );
    expect(curves.length).toBeGreaterThan(0);
    expect(curves.some((c) => c.points.length >= 2)).toBe(true);
  });

  it("computeContourCurves slices the box into contours", () => {
    const curves = computeContourCurves([box], 0.25, { x: 0, y: 0, z: 1 });
    expect(curves.length).toBeGreaterThan(0);
    expect(curves.some((c) => c.points.length >= 2)).toBe(true);
  });
});

describe("Rhino command catalog", () => {
  // Spec name: RHINO_COMMANDS in commands.ts (exported as RHINO_COMMAND_CATALOG).
  const RHINO_COMMANDS = RHINO_COMMAND_CATALOG;

  it("contains at least 962 commands", () => {
    expect(RHINO_COMMANDS.length).toBeGreaterThanOrEqual(962);
  });

  it("has zero duplicate command names", () => {
    const names = RHINO_COMMANDS.map((cmd) => cmd.name);
    expect(new Set(names).size).toBe(names.length);
  });
});
