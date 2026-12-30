import { describe, expect, it } from "vitest";
import { packRadiation, packTriangles } from "./science";
import { scienceReply } from "./nativeScience";
import { solveGrid } from "./viewFactors";
import type { PluginHostApi } from "./sdk";
import type { TriMeshData } from "../types/blueprint";

describe("plugins P2 audit", () => {
  it("packRadiation rejects invalid asset label 0 or truncated surfaces", () => {
    expect(() =>
      packRadiation(
        new Uint32Array([0xffffffff]),
        new Uint8Array([0]),
        { environment: new Float32Array(9), surfaces: new Float32Array(9) },
      ),
    ).toThrow(/Missing surface calibration/);
    expect(() =>
      packRadiation(
        new Uint32Array([0]),
        new Uint8Array([1]),
        { environment: new Float32Array(9), surfaces: new Float32Array(3) },
      ),
    ).toThrow(/Missing surface calibration/);
  });

  it("packTriangles rejects prototype-key surface classes", () => {
    const mesh: TriMeshData = {
      id: "m", name: "m", layer: "L", color: [0, 0, 0],
      positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
      indices: [0, 1, 2], normals: [], edges: [],
    };
    expect(() =>
      packTriangles([mesh], ["__proto__" as unknown as "building"]),
    ).toThrow(/Invalid triangle mesh/);
  });

  it("scienceReply rejects non-multiple query arrays and simultaneous radiation+schedule", () => {
    expect(() =>
      scienceReply(new ArrayBuffer(0), { rays: new Float32Array(5) }),
    ).toThrow(/shape/);
    expect(() =>
      scienceReply(new ArrayBuffer(0), {
        radiation: { environment: new Float32Array(9), surfaces: new Float32Array(9) },
        schedule: { weather: new Float32Array(4), stepsPerHour: 1, groupHours: 1 },
      }),
    ).toThrow(/Separate series/);
    expect(() =>
      scienceReply(new ArrayBuffer(0), {
        probes: new Float32Array(6),
        schedule: { weather: new Float32Array(4), stepsPerHour: 0, groupHours: 1 },
      }),
    ).toThrow(/schedule/);
  });

  it("solveGrid rejects non-positive cols/width/non-finite origin", async () => {
    const host = {
      readScene: () => ({ meshes: [] }),
    } as unknown as PluginHostApi;
    await expect(
      solveGrid(host, { Width: 10, Depth: 10, OriginX: 0, OriginY: 0, Height: 1, Cols: 0, Rows: 1, Samples: 8, VegetationLayer: "V", GroundLayer: "G" }),
    ).rejects.toThrow(/正整数/);
    await expect(
      solveGrid(host, { Width: -1, Depth: 10, OriginX: 0, OriginY: 0, Height: 1, Cols: 1, Rows: 1, Samples: 8, VegetationLayer: "V", GroundLayer: "G" }),
    ).rejects.toThrow(/Invalid grid bounds/);
  });
});
