import {expect,it} from "vitest";
import {makeBox} from "../../core/geometry/meshBuilders";
import {ExactDocumentRegistry} from "./exactDocument";
import {exactTargets,replaceExactMesh} from "./exactTargets";
import type {ExactOwner} from "./prismArchive";

// Identity-only fixtures; the browser smoke supplies the real kernel output.
const mesh=(id:string,z=1)=>({...makeBox(2,3,z,{x:0,y:0,z:z/2}),id,layer:id});
const owner=(shellId:string,z=1):ExactOwner=>({shellId,volume:6*z,triangleFaceIds:Array(12).fill(shellId+"/face/z+"),
  archive:{version:1,unit:"m",body:{shellId,solid:{opaque:z}}}});
const a=mesh("a"),b=mesh("b");
const registry=ExactDocumentRegistry.from([owner("b"),owner("a")]);

it("resolves the picked shell by ID, even if mesh order differs, and retains neighbour identity",()=>{
  const targets=exactTargets(registry,[a,b],"b");
  expect(targets.source).toBe(b);
  expect(targets.owner).toBe(registry.get("b"));
  const candidate=mesh("b",2);
  const preview=replaceExactMesh([a,b],candidate);
  const result=targets.stage({mesh:candidate,owner:owner("b",2)});
  expect(preview).toEqual(result.sceneMeshes);
  expect(preview[0]).toBe(a);
  expect(result.sceneMeshes[1]).toBe(candidate);
  expect(result.exactRegistry.get("a")).toBe(registry.get("a"));
  expect(result.exactRegistry.get("b")?.volume).toBe(12);
  expect(registry.get("b")?.volume).toBe(6);
});

it("rejects unknown, missing, duplicate and mixed sources and mismatched candidates",()=>{
  for (const scene of [[a],[a,a],[a,mesh("other")],[a,b,mesh("ordinary")]]) {
    const target=exactTargets(registry,scene,"a");
    expect(target.eligible).toBe(false);
    expect(()=>target.stage({mesh:a,owner:owner("a")})).toThrow();
  }
  expect(exactTargets(registry,[a,b],"c").eligible).toBe(false);
  const target=exactTargets(registry,[a,b],"b");
  expect(()=>target.stage({mesh:a,owner:owner("a")})).toThrow();
  expect(()=>target.stage({mesh:b,owner:owner("a")})).toThrow();
  expect(()=>target.stage({mesh:{...b,layer:"a"},owner:owner("b")})).toThrow();
});
