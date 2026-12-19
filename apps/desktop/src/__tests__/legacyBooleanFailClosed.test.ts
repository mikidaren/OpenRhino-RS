import { describe, expect, it, vi } from "vitest";
import { executeGapFillR68Command } from "../core/geometry/gapFillR68";
import { isInteractiveViewportCommand } from "../rhino/interactive";
import { resolveSketchCommandInput } from "../rhino/sketchSuperLine";
import { makeBox } from "../core/geometry/meshBuilders";

const a = {...makeBox(2,2,2,{x:0,y:0,z:0}), id:"a", name:"A"};
const b = {...makeBox(2,2,2,{x:1,y:.4,z:.3}), id:"b", name:"B"};

describe.each([
  ["MeshBooleanSplit","",{}],
  ["Boolean2Objects","",{}],
  ["Boolean2Objects","Operation=Union",{Operation:"Union"}],
  ["Boolean2Objects","Operation=Difference",{Operation:"Difference"}],
  ["Boolean2Objects","Operation=Intersection",{Operation:"Intersection"}],
] as const)("%s %s", (command,args,options) => {
  it.each([[],[a],[a,b]].map(selection=>({selection,n:selection.length})))(
    "refuses unsafe legacy geometry without touching the document ($n selected)",
    ({selection}) => {
      const original = structuredClone([a,b]);
      const meshes = vi.fn(()=>[a,b]);
      const selectedMeshes = vi.fn(()=>selection);
      const addMesh = vi.fn(), addMeshes = vi.fn(), updateMesh = vi.fn();
      const removeMeshes = vi.fn(), selectMeshes = vi.fn(), log = vi.fn();
      const handled = executeGapFillR68Command(command,args,{
        options:{...options}, meshes, selectedMeshes, addMesh, addMeshes, updateMesh,
        removeMeshes, selectMeshes, log,
      });
      expect(handled).toBe(true); // Claimed by the dispatcher, not a successful geometry command.
      expect(meshes).not.toHaveBeenCalled();
      expect(selectedMeshes).not.toHaveBeenCalled();
      for(const mutation of [addMesh,addMeshes,updateMesh,removeMeshes,selectMeshes])
        expect(mutation).not.toHaveBeenCalled();
      expect([a,b]).toEqual(original);
      expect(log).toHaveBeenCalledTimes(1);
      expect(log).toHaveBeenCalledWith("error",expect.stringMatching(/未修改模型。.*no geometry changed\./));
    },
  );
});

it.each(["BooleanSplit","Array","ExtractControlPolygon"])(
  "%s is no longer claimed by the shadowed R68 dispatcher or allowed to read the document",
  command=>{
    const unreachable=()=>{throw Error("a retired dispatcher must not read the scene");};
    expect(executeGapFillR68Command(command,"",{meshes:unreachable,selectedMeshes:unreachable,addMesh:unreachable})).toBe(false);
  }
);

it.each(["BooleanSplit","MeshBooleanSplit","Boolean2Objects"])(
  "%s stays discoverable but does not offer unavailable options or start a selection prompt",
  command => {
    const parsed = resolveSketchCommandInput(command,false,false);
    expect(parsed?.spec.name).toBe(command);
    expect(parsed?.spec.category).toBe("Boolean");
    expect(parsed?.spec.summary).toContain("no verified closed result");
    expect(parsed?.spec.prompt).toContain("No geometry changes.");
    expect(parsed?.spec.options).toEqual([]);
    expect(parsed?.spec.interactive).toBeFalsy();
    expect(isInteractiveViewportCommand(command)).toBe(false);
  },
);

it.each([false,true])("a typed legacy Operation still reaches the refusal (SketchUp profile: %s)", sketchup => {
  const parsed = resolveSketchCommandInput("_Boolean2Objects Operation=Union",sketchup,false);
  expect(parsed?.spec.name).toBe("Boolean2Objects");
  expect(parsed?.hasExplicitArgs).toBe(true);
  expect(parsed?.rawArgs).toBe("Operation=Union");
  expect(parsed?.options).toEqual({Operation:"Union"});
  const log=vi.fn(), addMesh=vi.fn(), meshes=vi.fn(()=>[a,b]), selectedMeshes=vi.fn(()=>[a,b]);
  expect(executeGapFillR68Command(parsed!.spec.name,parsed!.rawArgs,{...parsed,log,addMesh,meshes,selectedMeshes})).toBe(true);
  expect(log).toHaveBeenCalledWith("error",expect.stringContaining("no geometry changed."));
  expect(addMesh).not.toHaveBeenCalled();
  expect(meshes).not.toHaveBeenCalled();
  expect(selectedMeshes).not.toHaveBeenCalled();
});
