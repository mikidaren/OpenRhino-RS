import {expect,it} from "vitest";
// @ts-expect-error -- Vite ?raw import
import app from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import viewport from "../components/Viewport3D.tsx?raw";

it("routes plain camera-stable clicks to separate lease-checked curve selection before body selection",()=>{
  const lane=viewport.slice(viewport.indexOf("const pickKernelAt="),viewport.indexOf("const endPointer ="));
  expect(lane.includes('passesSelectionFilter("curve",selectionFilterRef.current)')).toBe(true);
  expect(lane.includes('paneAtClient(e.clientX,e.clientY)===down.pane')).toBe(true);
  expect(lane.includes("pickExactCurveV2(")).toBe(true);
  expect(lane.indexOf("pickExactCurveV2(")).toBeLessThan(lane.indexOf("const hit=exact&&display.pickV2("));
  expect(app.includes("useState<ExactCurvePickV2>()")).toBe(true);
  const exactCurvePick=app.split("picked:(pick:ExactCurvePickV2)")[1]!.split("blocked:()=>")[0]!;
  expect(exactCurvePick).toContain("clear();setCurvePickV2(pick);");
  expect(exactCurvePick).toContain("void exactSurface.pick(pick)");
  expect(exactCurvePick).toContain('if(!claimed&&!await exactCurveEdit.pick(pick))log("info","Exact curve selected.")');
  expect(viewport.includes("setExactCurveHighlightV2(")).toBe(true);
  expect(viewport.includes("committedWorldFitBounds([...view.caches,...(view.curveCaches??[])])")).toBe(true);
  expect(app.trimEnd().split("\n").length).toBeLessThanOrEqual(12750);
  expect(viewport.trimEnd().split("\n").length).toBeLessThanOrEqual(6500);
});
