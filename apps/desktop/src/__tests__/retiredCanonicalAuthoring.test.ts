import {routeCutMeshes, type CutMeshesPorts} from "../app/commands/dispatch/cutMeshCommands";
import {extrudeCurveMesh} from "../core/geometry/meshBuilders";
import {hasClosedTriangleShell} from "../core/meshVolumeGate";
import {resolveCommandInput} from "../rhino/commands";
import {DEFAULT_RHINO_OPTIONS} from "../rhino/arch";
import {DEFAULT_LAYERS} from "../app/constants";
import {expect,it,vi} from "vitest";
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
});

it("Cap closes a translated standalone shell atomically, and stale authority never publishes it",async()=>{
  const mesh={...extrudeCurveMesh({kind:"Polyline",closed:true,points:[
    {x:0,y:0,z:0},{x:2,y:0,z:0},{x:2,y:2,z:1},{x:0,y:2,z:1},
  ]},{x:0,y:0,z:2},false),id:"tilted",layer:"Default"};
  const before=structuredClone(mesh), session={}, sceneMeshes=[mesh], selectedMeshIds=["tilted"];
  let revision=0;
  const parsed=resolveCommandInput("Cap")!;
  const commit=vi.fn<CutMeshesPorts["commit"]>(()=>true), log=vi.fn();
  const ports:CutMeshesPorts={rhinoOptionsRef:{current:DEFAULT_RHINO_OPTIONS},
    selectedMeshIdsRef:{current:selectedMeshIds}, coldIntent:{current:{stopped:false}},
    lastNonEnterCommandRef:{current:parsed}, lastCreatedIdsRef:{current:[]}, log, commit};
  const run=()=>routeCutMeshes(ports,{parsed,name:parsed.spec.name,readMeshScope:()=>({
    session,revision,sceneMeshes,selectedMeshIds,layers:DEFAULT_LAYERS,activeLayer:"Default",
    archPropsMap:{},mixed:false,blocked:new Set(),groups:[],instances:[],history:new Map(),previews:[],
  })});
  expect(hasClosedTriangleShell(mesh)).toBe(false);
  await run();
  expect(commit).toHaveBeenCalledOnce();
  const [closed]=commit.mock.calls[0][0].sceneMeshes!;
  expect(closed.id).toBe(mesh.id);
  expect(hasClosedTriangleShell(closed)).toBe(true);
  expect(log).toHaveBeenCalledWith("result",expect.stringContaining("exactly translated planar ends"));
  const stale=run(); revision++; await stale;
  expect(commit).toHaveBeenCalledOnce();
  expect(log).toHaveBeenLastCalledWith("error","Cap: Document changed. Select again.");
  expect(mesh).toEqual(before);
});
