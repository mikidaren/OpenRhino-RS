import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement } from "react";
import { SketchupStatus, SketchupTopToolbar } from "./SketchupChrome";

function findButtons(node: unknown, out: Array<{ props: Record<string, unknown> }> = []) {
  if (!node || typeof node !== "object") return out;
  if (Array.isArray(node)) {
    for (const child of node) findButtons(child, out);
    return out;
  }
  const el = node as ReactElement<{ children?: unknown } & Record<string, unknown>>;
  if (el.type === "button") out.push({ props: el.props });
  if (el.props?.children) findButtons(el.props.children, out);
  return out;
}

describe("SketchupChrome", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("renders top toolbar and status bar in EN and ZH", () => {
    const en = renderToStaticMarkup(
      <SketchupTopToolbar language="en" onRunCommand={() => {}} onToggleOsnap={() => {}} osnap={true} onToggleKinetic={() => {}} kineticOpen={false} />,
    );
    expect(en).toContain('aria-label="Zoom Extents"');
    expect(en).toContain('aria-label="Object Snap"');
    expect(en).toContain('aria-label="Kinetic Timeline"');

    const zh = renderToStaticMarkup(
      <SketchupStatus language="zh-CN" measurement="3.50 m" modelAids={<span />} />,
    );
    expect(zh).toContain("3.50 m");
    expect(zh).toContain("建模辅助");
  });

  it("returns focus to model canvas after non-dialog actions but not Open/Save/NamedView", () => {
    const focus = vi.fn();
    vi.stubGlobal("document", {
      querySelector: vi.fn((selector: string) =>
        selector === 'canvas[data-model-viewport="true"]' ? { focus } : null,
      ),
    });
    const onRunCommand = vi.fn();
    const onToggleOsnap = vi.fn();
    const tree = SketchupTopToolbar({
      language: "en",
      onRunCommand,
      onToggleOsnap,
      osnap: false,
      onToggleKinetic: () => {},
      kineticOpen: false,
    });
    const byLabel = new Map(findButtons(tree).map((b) => [String(b.props["aria-label"]), b.props.onClick as () => void]));

    byLabel.get("Open")!();
    byLabel.get("Save")!();
    byLabel.get("Named Views")!();
    expect(focus).not.toHaveBeenCalled();

    byLabel.get("Top")!();
    byLabel.get("Zoom Extents")!();
    byLabel.get("Measure Distance")!();
    byLabel.get("Undo")!();
    byLabel.get("Object Snap")!();
    expect(focus).toHaveBeenCalledTimes(5);
    expect(onToggleOsnap).toHaveBeenCalledTimes(1);
    expect(onRunCommand).toHaveBeenCalledWith("Top");
  });
});
