import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { SketchUpMaterials, type SketchupMaterialsProps } from "./SketchUpMaterials";

const defaults: SketchupMaterialsProps = {
  language: "en", selectedMaterial: null, canApply: false,
  onPickMaterial: vi.fn(), onApply: vi.fn(), onEdit: vi.fn(),
};
describe("SketchUp materials tray", () => {
  it("provides a browse-only palette and the separate plaster presets without a selection", () => {
    const html = renderToStaticMarkup(<SketchUpMaterials {...defaults} />);
    expect(html).toContain('aria-label="Material swatches"');
    expect(html).toContain('aria-label="Terracotta"');
    expect(html).toContain('aria-label="Plaster swatches"');
    expect(html).toContain('aria-label="Gray Plaster"');
    expect(html).toContain('>Favorites</option>');
    expect(html).toContain('disabled="">Apply to selection</button>');
    expect(html).toContain('disabled="">Save material</button>');
    expect(html).not.toContain("<details");
  });
  it("shows the actual object name and color", () => {
    const html = renderToStaticMarkup(<SketchUpMaterials {...defaults} canApply picking
      selectedMaterial={{ meshId: "mesh1", materialId: "plaster", name: "Painted shell", color: "#123a50" }} />);
    expect(html).toContain('title="Painted shell">Painted shell');
    expect(html).toContain('data-color="#123a50"');
    expect(html).toContain('aria-pressed="true" aria-label="Pick material from object"');
    expect(html).not.toContain('disabled="">Apply to selection</button>');
  });
  it("localizes controls and normalizes malformed colors in the preview", () => {
    const html = renderToStaticMarkup(<SketchUpMaterials {...defaults} language="zh-CN"
      selectedMaterial={{ meshId: "mesh2", materialId: "default", name: "样板", color: "invalid" }} />);
    expect(html).toContain('data-color="#b9bec7"');
    expect(html).toContain('aria-label="吸取对象材质"');
    expect(html).toContain('aria-label="石膏色板"');
    expect(html).toContain('>应用到选中对象</button>');
    expect(html).toContain('>材质名称</label>');
    expect(html).toContain('>保存材质</button>');
  });
});
