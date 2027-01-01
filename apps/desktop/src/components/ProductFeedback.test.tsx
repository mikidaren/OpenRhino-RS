import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ProductFeedback, feedbackEndpoint } from "./ProductFeedback";
import { RhinoRightPanelRail } from "./RhinoRightPanelRail";
import { SketchUpTray } from "./sketchUpTray/SketchUpTray";

describe("feedback entry", () => {
  it("accepts only HTTPS origin configuration", () => {
    expect(feedbackEndpoint("https://feedback.example")).toBe("https://feedback.example/feedback");
    for (const invalid of ["", "javascript:alert(1)", "http://bad.example", "https://user:pass@example.org", "https://example.org/prefix", "https://example.org?x=1"]) {
      expect(feedbackEndpoint(invalid)).toBeNull();
    }
  });
  it("renders bilingual accessible dialog triggers", () => {
    expect(renderToStaticMarkup(<ProductFeedback language="zh-CN"/>)).toContain('aria-label="反馈"');
    expect(renderToStaticMarkup(<ProductFeedback language="en"/>)).toContain('aria-haspopup="dialog"');
  });
  it("mounts the entry at the bottom of the actual workbench components", () => {
    const rhino = renderToStaticMarkup(<RhinoRightPanelRail language="zh-CN" enabledPanels={{ Layers: () => {} }}/>);
    const sketch = renderToStaticMarkup(<SketchUpTray language="en" layers="layer content" materials="materials" environment="env" shadows="shadows"/>);
    expect(rhino.indexOf('aria-label="反馈"')).toBeGreaterThan(rhino.indexOf('aria-label="纯图标模式"'));
    expect(sketch.indexOf('aria-label="Feedback"')).toBeGreaterThan(sketch.indexOf("layer content"));
  });
});
