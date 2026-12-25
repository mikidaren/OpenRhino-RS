import { describe, expect, it, vi, beforeEach } from "vitest";
import { rustCadDocumentToParsedDoc, readDwgWithBestEngine } from "./readDwg";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";

beforeEach(() => {
  vi.mocked(invoke).mockReset();
});

describe("readDwg", () => {
  it("maps Rust CadDocument layers, blocks, groups, hatches, text, and GBK escapes cleanly", () => {
    const doc = rustCadDocumentToParsedDoc({
      acad_version: "AC1032",
      units: "Millimeters",
      codepage: 28,
      layers: [
        {
          name: "建筑-墙体",
          aci_color: 1,
          rgb: [255, 0, 0],
          color_hex: "#FF0000",
          visible: true,
          frozen: false,
          locked: false,
          linetype: "CONTINUOUS",
          entity_count: 3,
        },
      ],
      blocks: {
        CHAIR: {
          name: "CHAIR",
          base_point: [0, 0, 0],
          entities: [
            { kind: "line", layer: "0", start: [0, 0, 0], end: [400, 0, 0] },
          ],
        },
      },
      entities: [
        { kind: "line", layer: "建筑-墙体", start: [0, 0, 0], end: [1000, 0, 0] },
        {
          kind: "hatch",
          layer: "建筑-墙体",
          pattern_name: "SOLID",
          solid: true,
          loops: [
            [[0, 0, 0], [1000, 0, 0], [1000, 1000, 0], [0, 1000, 0]],
            [[200, 200, 0], [400, 200, 0], [400, 400, 0], [200, 400, 0]],
          ],
        },
        { kind: "text", layer: "建筑-墙体", position: [100, 100, 0], text: "客厅", height: 250, rotation_deg: 0 },
        { kind: "insert", layer: "建筑-墙体", block_name: "CHAIR", insertion: [500, 500, 0], scale: [1, 1, 1], rotation_deg: 90 },
      ],
      groups: [{ name: "核心墙组", entity_indices: [0, 1] }],
      bounds: { min: [0, 0, 0], max: [1000, 1000, 0], valid: true },
      warnings: ["Skipped 2 unsupported/proxy DWG object(s)."],
    });

    expect(doc.acadVersion).toBe("AC1032");
    expect(doc.insunits).toBe(4);
    expect(doc.layers[0].name).toBe("建筑-墙体");
    expect(Object.getPrototypeOf(doc.blocks)).toBeNull();
    expect(doc.blocks.CHAIR.entities).toHaveLength(1);
    expect(doc.groups).toEqual([{ name: "核心墙组", entityIndices: [0, 1] }]);
    expect(doc.entityBreakdown.HATCH).toBe(1);
    expect(doc.entityBreakdown.TEXT).toBe(1);
    expect(doc.entityBreakdown.INSERT).toBe(1);
  });

  it("falls back automatically from native parser to local converter on Desktop", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "cad_detect_dwg_converters") {
        return [{ kind: "odaFileConverter", name: "ODA File Converter", path: "C:\\ODA\\ODAFileConverter.exe" }];
      }
      if (cmd === "cad_parse_dwg") {
        throw new Error("R2007 container failed");
      }
      if (cmd === "cad_convert_dwg_to_dxf") {
        const dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nWALL\n10\n0\n20\n0\n11\n5\n21\n0\n0\nENDSEC\n0\nEOF\n";
        return {
          dxfBytes: Array.from(new TextEncoder().encode(dxf)),
          converterName: "ODA File Converter",
          converterKind: "odaFileConverter",
          warnings: ["proxy skipped"],
        };
      }
      throw new Error(`unexpected command ${cmd}`);
    });

    const res = await readDwgWithBestEngine(new TextEncoder().encode("AC1021..."), { isTauri: true });
    expect(res.ok).toBe(true);
    if (res.ok) {
      expect(res.engine).toBe("converter");
      expect(res.converterName).toBe("ODA File Converter");
      expect(res.doc.entityCount).toBe(1);
      expect(res.doc.warnings).toContain("proxy skipped");
    }
  });
});
