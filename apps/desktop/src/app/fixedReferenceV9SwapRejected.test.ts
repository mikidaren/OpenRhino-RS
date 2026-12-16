import { expect,it,vi } from "vitest";
import { DocumentStore } from "./documentStore";
import { ExactDocumentRegistry } from "./rhino/exactDocument";
import { canonicalOwner, exactCache, parsedOrdinarySiblings } from "./mixedOwnershipFixture.synthetic";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import { capture,fixedReference,landExactOnFixedReference } from "./fixedReferenceMixed.fixture";

it("refuses swap, drop or forged reference while an already-mixed exact project remains live",()=>{
  const {store,refs}=landExactOnFixedReference();
  const before=store.getSnapshot(), revision=store.revision;
  const verifyNoPublish=(cadLineReferences:RetainedDxfAssets)=>{
    const publish=vi.fn();
    for(const patch of [
      {cadLineReferences},
      {exactRegistry:before.exactRegistry,sceneMeshes:before.sceneMeshes,cadLineReferences},
    ]){
      try{expect(store.commit(patch,capture,publish)).toBe(false);}
      catch(error){expect(String(error)).toMatch(/retained|verified|reference/i);}
      expect(publish).not.toHaveBeenCalled();
      expect(store.getSnapshot()).toBe(before);
      expect(store.revision).toBe(revision);
      expect(store.getSnapshot().cadLineReferences).toBe(refs);
    }
  };
  const demote=vi.fn();
  expect(store.commit({exactRegistry:null,sceneMeshes:before.sceneMeshes,sceneCurves:before.sceneCurves},
    capture,demote)).toBe(false);
  expect(demote).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
  verifyNoPublish(fixedReference(10)); // separately certified, altered coordinates
  verifyNoPublish(fixedReference()); // verified contents can't replace the in-flight asset by new identity
  verifyNoPublish(Object.freeze([]) as RetainedDxfAssets);
  verifyNoPublish(Object.freeze([{...refs[0],id:"dxfref-forged"}]) as unknown as RetainedDxfAssets);
});

it.each([true,false])("cannot introduce or swap a reference in the first mixed attach (previous=%s)",withRef=>{
  const store=new DocumentStore<number>(), peers=parsedOrdinarySiblings().meshes, publish=vi.fn();
  const fixed=fixedReference();
  expect(store.commit({sceneMeshes:peers,sceneCurves:[],...(withRef?{cadLineReferences:fixed}:{})},capture,()=>{})).toBe(true);
  const before=store.getSnapshot(), revision=store.revision;
  expect(store.commit({
    sceneMeshes:[...before.sceneMeshes,exactCache()],sceneCurves:before.sceneCurves,
    exactRegistry:ExactDocumentRegistry.fromMixed([canonicalOwner()]),cadLineReferences:fixedReference(10),
  },capture,publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
  expect(store.revision).toBe(revision);
});

it("a frozen but unsealed reference cannot hitchhike on first attachment or replace",()=>{
  const store=new DocumentStore<number>(), peers=parsedOrdinarySiblings().meshes, publish=vi.fn();
  const forged=Object.freeze([...fixedReference()]) as unknown as RetainedDxfAssets;
  expect(store.commit({sceneMeshes:peers,sceneCurves:[],cadLineReferences:forged},capture,()=>{})).toBe(true);
  const before=store.getSnapshot(), revision=store.revision;
  const exactRegistry=ExactDocumentRegistry.fromMixed([canonicalOwner()]);
  const withExact={sceneMeshes:[...before.sceneMeshes,exactCache()],sceneCurves:before.sceneCurves,exactRegistry};
  expect(()=>store.commit(withExact,capture,publish)).toThrow(/Unverified retained CAD/);
  expect(()=>store.commit({...withExact,cadLineReferences:forged},capture,publish,"replace")).toThrow(/Unverified retained CAD/);
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
  expect(store.revision).toBe(revision);
});

