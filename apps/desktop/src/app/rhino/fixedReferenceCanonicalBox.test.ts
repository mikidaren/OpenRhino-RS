import { expect,it,vi } from "vitest";
import type { CanonicalBody,CanonicalReply,CanonicalRequest } from "../../api/canonicalKernel";
import { makeBox } from "../../core/geometry/meshBuilders";
import type { RetainedDxfAssets } from "../../cad/retainedDxfArchive";
import { DocumentStore } from "../documentStore";
import type { DocSnapshot } from "../types";
import { capture,canonicalOwner,exactCache,fixedReference,parsedOrdinarySiblings,untouched } from "../fixedReferenceMixed.fixture";
import { createCanonicalBoxService,type CanonicalBoxInput } from "./canonicalBox";
import { ExactDocumentRegistry } from "./exactDocument";

type Request=Extract<CanonicalRequest,{op:"createBox"}>;
const box:CanonicalBoxInput={dims:[4,3,2],placement:{
  origin:{x:40004,y:50000,z:3.4},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1},
}};
// Transport double only. The independent native/WASM check exercises Rust.
function reply(req:Request):Extract<CanonicalReply,{ok:true}> {
  const id=req.shellId,top=id+"/top";
  const localMesh={...makeBox(4,3,2,{x:0,y:0,z:1}),id};
  const body:CanonicalBody={format:"tomo.brep/1",placement:req.placement!,
    shell:{id,topFace:top,faces:[top]},vertices:[],edges:[],coedges:[],loops:[],faces:[]};
  return {ok:true,protocolVersion:1,unit:"m",body,localMesh,
    localTopology:{shellId:id,volume:24,topFaceId:top,faces:[]},
    triangleFaceIds:Array(localMesh.indices.length/3).fill(top)};
}
function hostWith(assets:RetainedDxfAssets){
  const store=new DocumentStore<number>();
  const ordinary=parsedOrdinarySiblings().meshes;
  expect(store.commit({sceneMeshes:ordinary,cadLineReferences:assets},capture,untouched)).toBe(true);
  const host={
    read:()=>({session:store.session,revision:store.revision,scene:store.getSnapshot(),
      layer:"Default",writable:true,relations:{}}),
    commit:vi.fn((patch:Partial<DocSnapshot>)=>store.commit(patch,capture,untouched)),
  };
  return {store,ordinary,host};
}
it("shared Box accepts a fixed certified reference without ever sending a CAD reference patch",async()=>{
  const assets=fixedReference(), {store,ordinary,host}=hostWith(assets);
  const before=store.getSnapshot(), solve=vi.fn(async(req:Request)=>reply(req));
  const prepare=createCanonicalBoxService(host,solve), preview=await prepare(box);
  expect(store.getSnapshot()).toBe(before);
  expect(preview.confirm()).toBe(true);
  expect(preview.confirm()).toBe(false);
  expect(host.commit).toHaveBeenCalledTimes(1);
  expect(host.commit.mock.calls[0][0]).not.toHaveProperty("cadLineReferences");
  const after=store.getSnapshot();
  expect(after.cadLineReferences).toBe(assets);
  expect(after.sceneMeshes.slice(0,2)).toEqual(ordinary);
  expect(after.exactRegistry?.scope).toBe("mixed");
  expect(after.exactRegistry?.get(preview.mesh.id)?.volume).toBe(24);
});

it("a changed ordinary reference revision expires Box before commit",async()=>{
  const {store,host}=hostWith(fixedReference());
  const prepare=createCanonicalBoxService(host,async request=>reply(request)), preview=await prepare(box);
  const another=fixedReference(10);
  expect(store.commit({cadLineReferences:another},capture,untouched)).toBe(true);
  const before=store.getSnapshot();
  expect(preview.confirm()).toBe(false);
  expect(host.commit).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
  expect(before.cadLineReferences).toBe(another);
  expect(before.exactRegistry).toBeNull();
});

it("leaves a legacy exclusive referenced project untouched and does not trust a merely frozen reference",async()=>{
  const certified=fixedReference(), forged=Object.freeze([...certified]) as unknown as RetainedDxfAssets;
  const ordinary=hostWith(forged), solve=vi.fn(async(req:Request)=>reply(req));
  await expect(createCanonicalBoxService(ordinary.host,solve)(box)).rejects.toThrow(/compatible loose objects/);
  expect(solve).not.toHaveBeenCalled();
  expect(ordinary.host.commit).not.toHaveBeenCalled();

  const legacy=hostWith(certified);
  expect(legacy.store.commit({sceneMeshes:[exactCache()],sceneCurves:[],cadLineReferences:certified,
    exactRegistry:ExactDocumentRegistry.from([canonicalOwner()])},capture,untouched,"replace")).toBe(true);
  const before=legacy.store.getSnapshot();
  await expect(createCanonicalBoxService(legacy.host,solve)(box)).rejects.toThrow(/compatible loose objects/);
  expect(solve).not.toHaveBeenCalled();
  expect(legacy.host.commit).not.toHaveBeenCalled();
  expect(legacy.store.getSnapshot()).toBe(before);
});
