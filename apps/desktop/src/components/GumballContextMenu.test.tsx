import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it } from "vitest";
import { GumballContextMenu } from "./GumballContextMenu";
import { getGumballSettings, resetGumballPivot, setGumballSettings } from "../viewport/gumballSettings";

afterEach(() => {
  setGumballSettings({ space: "world", angleSnap: true });
});

describe("GumballContextMenu", () => {
  it("renders bilingual alignment, angle snap, and reset controls reflecting current state", () => {
    const zhWorld = renderToStaticMarkup(
      <GumballContextMenu position={{ x: 100, y: 120 }} isZh={true} onClose={() => {}} />,
    );
    expect(zhWorld).toContain('data-testid="gumball-context-menu"');
    expect(zhWorld).toContain("操作轴对齐");
    expect(zhWorld).toContain("对齐对象（以物体为中心）");
    expect(zhWorld).toContain("对齐世界坐标");
    expect(zhWorld).toContain("45° 角度捕捉");
    expect(zhWorld).toContain("复位操作轴");
    expect(zhWorld).toMatch(/data-testid="gumball-menu-world"[^>]*aria-checked="true"|aria-checked="true"[^>]*data-testid="gumball-menu-world"/);
    expect(zhWorld).toMatch(/data-testid="gumball-menu-object"[^>]*aria-checked="false"|aria-checked="false"[^>]*data-testid="gumball-menu-object"/);

    setGumballSettings({ space: "object", angleSnap: false });
    const enObj = renderToStaticMarkup(
      <GumballContextMenu position={{ x: 9999, y: 9999 }} isZh={false} onClose={() => {}} />,
    );
    expect(enObj).toContain("Gumball Alignment");
    expect(enObj).toContain("Align to Object");
    expect(enObj).toContain("Align to World");
    expect(enObj).toContain("Angle Snap (45°)");
    expect(enObj).toContain("Reset Gumball");
    expect(enObj).toMatch(/data-testid="gumball-menu-object"[^>]*aria-checked="true"|aria-checked="true"[^>]*data-testid="gumball-menu-object"/);
    expect(enObj).toMatch(/data-testid="gumball-menu-angle-snap"[^>]*aria-checked="false"|aria-checked="false"[^>]*data-testid="gumball-menu-angle-snap"/);

    const beforeReset = getGumballSettings().resetVersion;
    resetGumballPivot();
    expect(getGumballSettings().resetVersion).toBe(beforeReset + 1);
  });
});
