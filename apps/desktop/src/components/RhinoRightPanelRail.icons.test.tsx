import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { RhinoPanelIcon } from "./RhinoPanelIcons";
import { RhinoRightPanelRail } from "./RhinoRightPanelRail";
import { RHINO_RIGHT_PANELS, TOMO_RIGHT_EXTENSIONS } from "./rhinoRightPanelRegistry";

const allIds = [...RHINO_RIGHT_PANELS, ...TOMO_RIGHT_EXTENSIONS].map(([id]) => id);

function railButtonMarkup(html: string, id: string): string {
  const match = html.match(new RegExp(`<button[^>]*data-panel="${id}"[^>]*>([\\s\\S]*?)</button>`));
  expect(match).not.toBeNull();
  return match![1];
}

describe("RhinoPanelIcon", () => {
  it("renders every registered panel ID (34) as a distinct, accessible-hidden SVG", () => {
    expect(allIds).toHaveLength(34);
    const markups = allIds.map(id => {
      const html = renderToStaticMarkup(<RhinoPanelIcon id={id} />);
      expect(html).toContain(`data-rhino-panel-icon="${id}"`);
      expect(html).toContain('aria-hidden="true"');
      expect(html).toContain('viewBox="1.2 1.2 21.6 21.6"');
      return html;
    });
    expect(new Set(markups).size).toBe(allIds.length);
  });
});

describe("RhinoRightPanelRail icons", () => {
  const renderRail = () => renderToStaticMarkup(
    <RhinoRightPanelRail language="zh-CN" enabledPanels={{ Properties: () => {}, Layers: () => {}, Help: () => {} }} />,
  );

  it("renders RhinoPanelIcon directly inside each default rail button with only the micro-label span", () => {
    const html = renderRail();
    expect((html.match(/data-panel="/g) ?? []).length).toBe(3);
    for (const id of ["Properties", "Layers", "Help"]) {
      const inner = railButtonMarkup(html, id);
      expect(inner).toContain(`data-rhino-panel-icon="${id}"`);
      expect((inner.match(/<span/g) ?? []).length).toBe(1);
      // The icon is a direct child of <button>: never wrapped in a <span>.
      expect(inner.trimStart()).toMatch(/^<svg[^>]*data-rhino-panel-icon=/);
      expect(inner).not.toMatch(/<span[^>]*>\s*<svg/);
      expect(inner).toContain('aria-hidden="true"');
    }
  });

  it("keeps the Chinese micro-label inside the single span of the Layers button", () => {
    const inner = railButtonMarkup(renderRail(), "Layers");
    const label = inner.match(/<span[^>]*>([^<]*)<\/span>/);
    expect(label?.[1]).toBe("图层");
  });
});
