import {beforeEach,expect,it,vi} from "vitest";
import {makeBox} from "../core/geometry/meshBuilders";
import {findCommandSpec,suggestCommands} from "./commands";
import {executeGapFillR611Command,getGapFillR611State,resetGapFillR611State} from "./gapFillR611";
import {executeGapFillR611CommandLazy} from "./lazyGapFillLoader";

const commands=["MeshSplit","PlanarIntersection","PlanarDifference","PlanarUnion"];
beforeEach(resetGapFillR611State);

it.each(commands)("rejects %s before geometry, history or script-repeat hooks",async name=>{
  // The two footprints have a 16 m gap. Previously the intersection
  // fabricated 280 triangles; the X cut kept six whole triangles across X=0.
  const boxes=[0,20].map((x,i)=>({...makeBox(4,3,2,{x,y:0,z:0}),id:"box"+i,name:"box"+i}));
  const selectedMeshes=vi.fn(()=>name==="MeshSplit"?boxes.slice(0,1):boxes);
  const write=vi.fn(),log=vi.fn(),setStatus=vi.fn();
  const ctx={selectedMeshes,addMesh:write,updateMesh:write,removeMeshes:write,selectMeshes:write,
    executeRaw:write,undo:write,redo:write,log,setStatus,options:{Axis:"x",Value:"0",Keep:"Positive"}};
  const before=structuredClone(getGapFillR611State());
  const args=name==="MeshSplit"?"Axis=x Value=0 Keep=Positive":"";
  expect(executeGapFillR611Command(name,args,ctx)).toBe(true);
  expect(await executeGapFillR611CommandLazy(name.toLowerCase(),args,ctx)).toBe(true);
  expect(write).not.toHaveBeenCalled();
  expect(selectedMeshes).not.toHaveBeenCalled();
  expect(getGapFillR611State()).toEqual(before);
  expect(log).toHaveBeenCalledTimes(2);
  for(const [kind,text] of log.mock.calls) {
    expect(kind).toBe("error");
    expect(text).toContain(name);
    expect(text).toMatch(/unavailable.*unchanged/i);
    expect(setStatus).toHaveBeenCalledWith(text);
  }
});

it.each(commands)("keeps %s searchable and truthful through custom aliases",name=>{
  const spec=findCommandSpec("_"+name);
  expect(findCommandSpec("legacycut",{legacycut:name})).toBe(spec);
  expect(suggestCommands(name.toLowerCase())[0]).toBe(spec);
  expect(spec?.summary).toMatch(/unavailable/i);
  expect(spec?.prompt).toMatch(/unchanged/i);
  expect(spec?.options).toEqual([]);
});

it("does not claim the independent exact split or disable ordinary mesh creation",()=>{
  const addMesh=vi.fn();
  expect(executeGapFillR611Command("exactsplitthickness","0.08 Preview",{addMesh})).toBe(false);
  expect(executeGapFillR611Command("MeshEllipsoid","",{addMesh})).toBe(true);
  expect(addMesh).toHaveBeenCalledTimes(1);
});
