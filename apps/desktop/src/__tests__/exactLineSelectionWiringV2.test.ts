import {expect,it} from "vitest";
// @ts-expect-error -- Vite ?raw import
import app from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import viewport from "../components/Viewport3D.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import picker from "../viewport/viewportPickController.ts?raw";

it("routes plain camera-stable clicks to separate lease-checked curve selection before body selection",()=>{
  expect(viewport).toContain("pickKernelAt({");
  expect(viewport).toContain("allows:kind=>passesSelectionFilter(kind,selectionFilterRef.current)");
  const lane=picker.slice(picker.indexOf("export function pickKernelAt("),picker.indexOf("type MarqueePress"));
  expect(lane).toContain('host.allows("curve")');
  expect(lane).toContain("host.paneAtClient(e.clientX,e.clientY)===down.pane");
  expect(lane).toContain("down.pickReuse?.cameraKey===host.pickCameraKey(down.pane)");
  const exactCurve=lane.indexOf("display.pickExactCurveV2(");
  expect(exactCurve).toBeGreaterThanOrEqual(0);
  expect(lane.indexOf("const hit=exact&&display.pickV2(")).toBeGreaterThan(exactCurve);
  expect(viewport.includes("setExactCurveHighlightV2(")).toBe(true);
  expect(viewport.includes("committedWorldFitBounds([...view.caches,...(view.curveCaches??[])])")).toBe(true);
  expect(app.trimEnd().split("\n").length).toBeLessThanOrEqual(12750);
  expect(viewport.trimEnd().split("\n").length).toBeLessThanOrEqual(6500);
});
