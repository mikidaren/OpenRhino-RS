import {describe, expect, it} from "vitest";
// @ts-expect-error -- Vite ?raw import
import app from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import viewport from "../components/Viewport3D.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import display from "../viewport/kernelReadDisplay.ts?raw";
// @ts-expect-error -- Vite ?raw import
import sceneSync from "../viewport/sceneSync.ts?raw";
// @ts-expect-error -- Vite ?raw import
import grid from "../viewport/gridStrips.ts?raw";

describe("P0 exact-v2 interaction regression contracts", () => {
  it("keeps exact highlighting outside the geometry rebuild effect", () => {
    const rebuild = viewport.split("kernelDisplayRef.current?.sync(")[1]!.split("}, [kernelRead")[0]!;
    expect(rebuild).not.toContain("setExactSelectionV2");
    expect(viewport).toMatch(/setExactSelectionV2\(kernelViewportV2\?\.view,exactSelectionV2\)/);
    expect(display).toContain("#selectedSurface");
    expect(display).toContain("#selectedWire");
    expect(display).not.toMatch(/surface\.clone\(\)|wire\.clone\(\)/);
  });

  it("centralizes every exact selection clear path", () => {
    expect(app).toContain("clearExactSelectionV2");
    for (const marker of ["handleClearSubObject", "handleSelectMeshes", "handleSelectCurves"]) {
      expect(app).toContain(marker);
    }
    expect(app).toContain("setSelectionV2State(undefined)");
    expect(app).toContain("setCurvePickV2(undefined)");
  });

  it("routes exact marquee and gumball through exact v2 state", () => {
    expect(viewport).toContain("computeExactMarqueeSelection");
    expect(viewport).toContain("onExactMarquee");
    expect(viewport).toContain("gumball");
    expect(app).toContain("exactEditV2");
  });

  it("isolates grid shader programs and invalidates after resize", () => {
    expect(grid).toContain("customProgramCacheKey");
    expect(grid).toContain("tomo-grid-strips-v1");
    expect(grid).toContain("frustumCulled = false");
    expect(viewport).toContain("ResizeObserver");
    expect(viewport).toContain("quadFrames.invalidate()");
  });

  it("feeds exact v2 caches into object snap synchronization", () => {
    expect(viewport).toContain("kernelViewportV2?.view");
    expect(viewport).toContain("syncOsnapCandidates({");
    expect(sceneSync).toContain("exactView");
    expect(sceneSync).toContain("curveCaches");
  });
});
