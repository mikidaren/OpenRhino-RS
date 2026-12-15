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
