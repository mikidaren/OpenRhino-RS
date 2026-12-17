import {spawnSync} from "node:child_process";
import {DEFAULT_RHINO_OPTIONS} from "../src/rhino/arch";
import {expect,it} from "vitest";
import checkpointFixture from "../src/core/kernelSessionProjectWitness.json";
import type {KernelSessionCheckpoint} from "../src/api/kernelSession";
import {deserializeTomo3DProject,serializeTomo3DProjectStrict,type Tomo3DProjectFile} from "../src/core/projectIO";
import {decodeKernelSessionProject,encodeKernelSessionProject,KERNEL_SESSION_PROJECT_VERSION} from "../src/core/kernelSessionProject";

const checkpoint=checkpointFixture as unknown as KernelSessionCheckpoint;
const project=():Tomo3DProjectFile=>JSON.parse(serializeTomo3DProjectStrict({
  name:"Cold project",savedAt:"2026-12-18T00:00:00.000Z",
  layers:[{name:"Default",color:[154,167,179]}],activeLayer:"Default",
  namedViews:[{id:"roof-view",name:"Roof",createdAt:77,position:[4,5,6],target:[1,2,3]}],
  displayMode:"shaded",options:{...DEFAULT_RHINO_OPTIONS,units:"cm"},
}));
it.runIf(!!process.env.P0_NATIVE_HOST)("cold Native host validates this encoded authority and restores a zero-body checkpoint with live redo",()=>{
 const file=decodeKernelSessionProject(encodeKernelSessionProject(checkpoint,project()));
 expect(file.kind).toBe("session");if(file.kind!=="session")throw Error("archive not recognized");
 const cold=(documentId:string,steps:Record<string,unknown>[])=>{
  const raw=steps.map(step=>JSON.stringify({protocolVersion:1,documentId,...step})).join("\n")+"\n";
  const reply=spawnSync(process.env.P0_NATIVE_HOST!,[],{input:raw,encoding:"utf8",maxBuffer:8*1024*1024});
  expect(reply.status).toBe(0);expect(reply.stderr).toBe("");
  return reply.stdout.trim().split("\n").map(s=>JSON.parse(s));
 };
 const [restored,redone]=cold(checkpoint.documentId,[
   {op:"open",checkpoint:file.archive.kernelCheckpoint},{op:"redo",expectedRevision:3},
 ]);
 expect(restored).toMatchObject({ok:true,revision:3});
 expect(restored.bodies.map((b:{body:unknown})=>b.body)).toEqual(JSON.parse(JSON.stringify(checkpoint.bodies)));
 expect(redone).toMatchObject({ok:true,revision:4});
 const bootstrap=cold("codec-zero-with-redo",[
   {op:"open"},{op:"apply",expectedRevision:0,command:{op:"createBox",shellId:"exact-zero",dims:[2,3,4]}},
   {op:"undo",expectedRevision:1},{op:"checkpoint"},
 ]);
 const empty=bootstrap[3].checkpoint as KernelSessionCheckpoint;
 expect(empty.revision).toBe(2);expect(empty.bodies).toEqual([]);expect(empty.redo).toHaveLength(1);
 const encoded=decodeKernelSessionProject(encodeKernelSessionProject(empty,project()));
 if(encoded.kind!=="session")throw Error("zero-body archive not recognized");
 const [zero,redo]=cold(empty.documentId,[{op:"open",checkpoint:encoded.archive.kernelCheckpoint},{op:"redo",expectedRevision:2}]);
 expect(zero).toMatchObject({ok:true,revision:2,bodies:[]});
 expect(redo).toMatchObject({ok:true,revision:3,bodies:[{body:{shell:{id:"exact-zero"}},display:{volume:24}}]});
});
