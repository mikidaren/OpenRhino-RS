import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { iconForCommand, shortLabelForCommand } from "./toolbarConfig";

const tools = ["Plane", "SrfPt", "SrfPtGrid", "PlanarSrf", "ExtrudeSrf", "ExtrudeCrv", "PushPull"];
it("distinguishes surface creation, curve extrusion and face edits at ribbon size", () => {
  const marks = tools.map(name => {
    const Icon = iconForCommand(name);
    const svg = renderToStaticMarkup(<Icon size={16} />);
    expect(svg).toContain('aria-hidden="true"');
    expect(svg).toContain('stroke="currentColor"');
    expect(svg).toContain('width="16"');
    return svg;
  });
  expect(new Set(marks).size).toBe(tools.length);
});

it("names the source of a planar face rather than suggesting hole cutting", () => {
  expect(shortLabelForCommand("PlanarSrf", "zh-CN")).toBe("轮廓成面");
  expect(shortLabelForCommand("SrfPtGrid", "zh-CN")).toBe("点阵成面");
});

it("keeps offset curves, normal offsets, inset and capping distinct from copy and shell", () => {
  const edits = ["Offset", "OffsetSrf", "Inset", "Cap"];
  const marks = [...edits, "Copy", "Shell", "Plane", "Box"].map(name => {
    const Icon = iconForCommand(name);
    const svg = renderToStaticMarkup(<Icon size={15} />);
    if (edits.includes(name)) {
      expect(svg).toContain('aria-hidden="true"');
      expect(svg).toContain('width="15"');
      expect(svg).toContain('stroke="currentColor"');
    }
    return svg;
  });
  expect(new Set(marks).size).toBe(marks.length);
  expect(shortLabelForCommand("Inset", "zh-CN")).toBe("面内缩");
});

it("separates live section drawings, extracted curves and extracted slice meshes", () => {
  const tools = ["ClippingDrawings", "ExtractClippingSections", "ExtractClippingSlices"];
  const marks = tools.map(name => {
    const Icon = iconForCommand(name);
    return renderToStaticMarkup(<Icon size={16} />);
  });
  expect(new Set(marks).size).toBe(tools.length);
  marks.forEach(svg => expect(svg).toContain('aria-hidden="true"'));
});
