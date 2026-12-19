import {expect,it} from "vitest";
// @ts-expect-error -- Vite ?raw import
import app from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import persistence from "../app/projectPersistence.ts?raw";
it("retains v2 authoring, legacy restore and ordinary Cap without the serve-only authoring route",()=>{
  expect(app).not.toMatch(/canonicalBoxExperiment|lazyCanonicalAuthoring|explicitCanonicalExtrusion|__TOMO_CANONICAL_BOX_OPT_IN__/);
  expect(app).toContain("prepareExactBoxV2=");
  expect(app).toContain("runExactPrimitiveV2");
  expect(app).toContain("exactContour.start");
  expect(app).toContain("createProjectReplace({");
  expect(persistence).toContain('const { restoreExact } = await import("./rhino/prismPilot")');
  expect(persistence).not.toMatch(/canonicalBoxExperiment|lazyCanonicalAuthoring|explicitCanonicalExtrusion|__TOMO_CANONICAL_BOX_OPT_IN__/);
  expect(app).toContain("stageCapWithTranslatedFallback");
});
