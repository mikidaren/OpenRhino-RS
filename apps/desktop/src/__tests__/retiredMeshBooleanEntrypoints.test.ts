import {expect,it} from "vitest";
import {BOOLEAN_OPS} from "../app/constants";
// @ts-expect-error -- Vite ?raw import
import app from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import helper from "../app/appHelpers.ts?raw";
// @ts-expect-error -- Vite ?raw import
import ingress from "../app/projectIngress.ts?raw";
// @ts-expect-error -- Vite ?raw import
import exchange from "../app/projectExchangeExport.ts?raw";

it("does not publish triangle boolean/Join results from the application command paths",()=>{
 expect(app.match(/nativeMeshBoolean|MeshCsgEmptyResult|captureBooleanPair|joinMeshes\(/)?.[0]).toBeUndefined();
 expect(helper).not.toContain('import("../core/geometry/meshCsg")');
 const legacy=app.indexOf('const { executeGapFillR6Command }');
 const guard=app.indexOf('if (BOOLEAN_OPS[name] || name === "BooleanSplit")');
 expect(guard).toBeGreaterThan(-1);
 expect(legacy).toBeGreaterThan(guard);
 expect(app.slice(guard,legacy)).toContain("requires two exact Rust solids");
});
it("keeps curve Join and exact-session routing, including the stable selection readback",()=>{
 expect(BOOLEAN_OPS.BooleanUnion).toBe("Union");
 expect(BOOLEAN_OPS.MeshBooleanUnion).toBeUndefined();
 expect(app).toContain("joinOpenLines(sceneCurvesRef.current, curves, ids)");
 expect(app).toContain("await executeExactAppCommandV2(exactV2,exactEligible,name,raw");
 expect(app).toContain("()=>selectionV2.current");
});
it("keeps independent user paths for open, drop, export and both SketchUp and CAD",()=>{
 expect(app).toContain("createProjectIngress({");
 expect(app).toContain("createExchangeExport({");
 expect(ingress.match(/importCadFileBytes\(file\.name, bytes\)/g)).toHaveLength(2);
 for(const required of ["handleImportedGeometry(result, file.name)", "openCadFile(", "openSkpFile("]) expect(ingress).toContain(required);
 for(const required of ["exportObj(meshes,", "exportStl(meshes,", "exportPly(meshes,"]) expect(exchange).toContain(required);
 for(const required of ["readSkp(buffer", "exportSceneToSkpLazy(", "decodeDxfImport("]) expect(app).toContain(required);
});
