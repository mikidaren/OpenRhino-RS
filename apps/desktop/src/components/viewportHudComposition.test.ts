import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { Box3, Vector3 } from "three";
import { describe, expect, it } from "vitest";
import { ViewportCadReferenceCue } from "./ViewportCadReferenceCue";
import { ViewportClippingHud } from "./ViewportClippingHud";
import { ViewportDropOverlay } from "./ViewportDropOverlay";
import { ViewportPaneTabs } from "./ViewportPaneTabs";
import { ViewportPointHud } from "./ViewportPointHud";

describe("viewport HUD presentation boundaries", () => {
  it("keeps four accessible titles with exactly one selected pane, and none in single view", () => {
    const props = {
      activePane: "top" as const,
      onActivatePane() {},
      onMaximizePane() {},
      onHoverPane() {},
    };
    const quad = renderToStaticMarkup(createElement(ViewportPaneTabs, { ...props, viewportLayout: "4view" }));
    expect(quad.match(/role="tab"/g)).toHaveLength(4);
    expect(quad.match(/aria-selected="true"/g)).toHaveLength(1);
    expect(quad).toMatch(/aria-selected="true" title="Top view/);
    expect(renderToStaticMarkup(createElement(ViewportPaneTabs, { ...props, viewportLayout: "single" }))).toBe("");
  });

  it("never exposes packed CAD preparation status with Object Snap off", () => {
    const props = {
      isInteractive: true,
      hoverScreen: null,
      packedProofStatus: "preparing" as const,
      packedProofSupports: true,
      language: "en" as const,
      hoverSnap: null,
      smartTrackHud: null,
      interactivePreview: null,
      dimensionScreen: null,
      sketchHint: "",
    };
    const shown = renderToStaticMarkup(createElement(ViewportPointHud, { ...props, osnapEnabled: true }));
    expect(shown).toContain('role="status" data-packed-dxf-snap="preparing"');
    expect(shown).toContain("You can still type coordinates.");
    expect(renderToStaticMarkup(createElement(ViewportPointHud, { ...props, osnapEnabled: false }))).not.toContain("data-packed-dxf-snap");
  });

  it("keeps clipping range model-local and large enough to include the current position", () => {
    const markup = renderToStaticMarkup(createElement(ViewportClippingHud, {
      clippingPlane: { enabled: true, axis: "y", position: 20 },
      computeModelBox: () => new Box3(new Vector3(-500, 2, -900), new Vector3(900, 12, 900)),
      isZh: false,
      onChangeClippingPlane: undefined,
    }));
    expect(markup).toContain('aria-label="Clipping plane position"');
    expect(markup).toContain('min="2" max="20"');
    expect(markup).toContain('value="20"');
  });

  it("shows the drop curtain only while hovering and reports retained reference data on context loss", () => {
    expect(renderToStaticMarkup(createElement(ViewportDropOverlay, { cadDragOver: false, isZh: false }))).toBe("");
    expect(renderToStaticMarkup(createElement(ViewportDropOverlay, { cadDragOver: true, isZh: false }))).toContain("Drop models or reference images");
    const markup = renderToStaticMarkup(createElement(ViewportCadReferenceCue, {
      hasCadReferences: true,
      cadClipped: false,
      isZh: false,
      cadRenderState: "context-lost",
    }));
    expect(markup).toContain('role="status"');
    expect(markup).toContain("CAD reference data retained");
  });
});
