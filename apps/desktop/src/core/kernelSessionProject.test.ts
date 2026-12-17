import {DEFAULT_RHINO_OPTIONS} from "../rhino/arch";
import {expect,it} from "vitest";
import checkpointFixture from "./kernelSessionProjectWitness.json";
import type {KernelSessionCheckpoint} from "../api/kernelSession";
import {deserializeTomo3DProject,serializeTomo3DProjectStrict,type Tomo3DProjectFile} from "./projectIO";
import {decodeKernelSessionProject,encodeKernelSessionProject,KERNEL_SESSION_PROJECT_VERSION} from "./kernelSessionProject";

const checkpoint=checkpointFixture as unknown as KernelSessionCheckpoint;
const project=():Tomo3DProjectFile=>JSON.parse(serializeTomo3DProjectStrict({
  name:"Cold project",savedAt:"2026-12-18T00:00:00.000Z",
  layers:[{name:"Default",color:[154,167,179]}],activeLayer:"Default",
  namedViews:[{id:"roof-view",name:"Roof",createdAt:77,position:[4,5,6],target:[1,2,3]}],
  displayMode:"shaded",options:{...DEFAULT_RHINO_OPTIONS,units:"cm"},
}));
it("round trips an actual Worker checkpoint with both Rust edit stacks and exact non-geometry metadata",()=>{
  const input=project(),raw=encodeKernelSessionProject(checkpoint,input);
  const file=decodeKernelSessionProject(raw);
  expect(file).toMatchObject({kind:"session",archive:{kernelCheckpoint:JSON.parse(JSON.stringify(checkpoint)),projectMetadata:input}});
  expect(checkpoint.revision).toBe(3);expect(checkpoint.undo).toHaveLength(1);expect(checkpoint.redo).toHaveLength(1);
  expect(input.namedViews?.[0]?.name).toBe("Roof");
  expect(input.options?.units).toBe("cm");
  expect(deserializeTomo3DProject(raw).ok).toBe(false);
  expect(Object.keys(JSON.parse(raw)).sort()).toEqual(["app","kernelCheckpoint","projectMetadata","schemaVersion"]);
});
it("claims the session key even when disguised as old v9; external v2 stays exclusively legacy",()=>{
  const legacy=project();
  expect(decodeKernelSessionProject(JSON.stringify(legacy))).toEqual({kind:"legacy"});
  expect(deserializeTomo3DProject(JSON.stringify(legacy)).ok).toBe(true);
  expect(decodeKernelSessionProject(JSON.stringify({...legacy,schemaVersion:9,kernelCheckpoint:checkpoint})).kind).toBe("error");
});
it("refuses duplicates, competing geometry slots, and metadata silently sanitized by v2",()=>{
  const metadata=project(),raw=encodeKernelSessionProject(checkpoint,metadata);
  expect(decodeKernelSessionProject(raw.replace('"kernelCheckpoint":','"kernelCheckpo\\u0069nt":null,"kernelCheckpoint":')).kind).toBe("error");
  expect(decodeKernelSessionProject(raw.replace('"activeLayer":"Default"','"activeLayer":"Default","activeLay\\u0065r":"Default"')).kind).toBe("error");
  for(const bad of [
    {...metadata,canonicalBodies:[]},
    {...metadata,meshes:[{}]},
    {...metadata,options:{units:"bad"}},
    {...metadata,activeLayer:"Unknown"},
    {...metadata,namedViews:[{...metadata.namedViews?.[0],opaqueUnknown:42}]},
    {...metadata,archPropsMap:{opaqueShell:{}}}
  ]) expect(decodeKernelSessionProject(JSON.stringify({app:"TOMO3D",schemaVersion:KERNEL_SESSION_PROJECT_VERSION,kernelCheckpoint:checkpoint,projectMetadata:bad})).kind).toBe("error");
});
it("does not publish or downgrade unknown checkpoint formats or unsafe revisions",()=>{
  const metadata=project();
  for(const invalid of [
    {...checkpoint,format:"tomo.kernel.session/99"},{...checkpoint,revision:-1},
    {...checkpoint,bodies:null},{...checkpoint,redo:[42]},{...checkpoint,renderCache:{}},
  ]) expect(decodeKernelSessionProject(JSON.stringify({app:"TOMO3D",schemaVersion:KERNEL_SESSION_PROJECT_VERSION,kernelCheckpoint:invalid,projectMetadata:metadata})).kind).toBe("error");
});
