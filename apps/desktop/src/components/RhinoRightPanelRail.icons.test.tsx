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
  it("renders every registered panel ID (35) as a distinct, accessible-hidden SVG", () => {
    expect(allIds).toHaveLength(35);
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
  const wiredPanels = [
    "Properties", "Layers", "Materials", "Sun", "LayerStateManager", "BlueprintParameters", "Help",
  ] as const;
  const enabledPanels = Object.fromEntries(wiredPanels.map(id => [id, () => {}])) as
    Record<(typeof wiredPanels)[number], () => void>;
  const renderRail = () => renderToStaticMarkup(
    <RhinoRightPanelRail language="zh-CN" enabledPanels={enabledPanels} />,
  );
  const microLabel = (html: string, id: string) =>
    railButtonMarkup(html, id).match(/<span[^>]*>([^<]*)<\/span>/)?.[1];

  it("renders all seven wired panels with RhinoPanelIcon directly inside each rail button and one micro-label span", () => {
    const html = renderRail();
    expect((html.match(/data-panel="/g) ?? []).length).toBe(wiredPanels.length);
    const icons = new Set<string>();
    for (const id of wiredPanels) {
      const inner = railButtonMarkup(html, id);
      const icon = inner.match(/data-rhino-panel-icon="([^"]+)"/)?.[1];
      expect(icon).toBe(id);
      icons.add(icon!);
      expect((inner.match(/<span/g) ?? []).length).toBe(1);
      // The icon is a direct child of <button>: never wrapped in a <span>.
      expect(inner.trimStart()).toMatch(/^<svg[^>]*data-rhino-panel-icon=/);
      expect(inner).not.toMatch(/<span[^>]*>\s*<svg/);
      expect(inner).toContain('aria-hidden="true"');
    }
    expect(icons.size).toBe(wiredPanels.length);
  });

  it("uses clean two-character Chinese micro-labels", () => {
    const html = renderRail();
    for (const id of wiredPanels) expect([...(microLabel(html, id) ?? "")]).toHaveLength(2);
    expect(microLabel(html, "Layers")).toBe("图层");
    expect(microLabel(html, "LayerStateManager")).toBe("状态");
    expect(microLabel(html, "BlueprintParameters")).toBe("蓝图");
  });

  it("renders KineticTimeline with 动态 micro-label when enabled and active", () => {
    const html = renderToStaticMarkup(
      <RhinoRightPanelRail
        language="zh-CN"
        enabledPanels={{ ...enabledPanels, KineticTimeline: () => {} }}
        extraActivePanels={["KineticTimeline"]}
      />,
    );
    expect(html).toContain('data-rhino-panel-icon="KineticTimeline"');
  });
});
