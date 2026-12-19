import { Group, Scene } from "three";
import { expect, it, vi } from "vitest";
import type { RetainedDxfAssets } from "../cad/retainedDxfArchive";
import type { DxfLineReference } from "../cad/retainedDxfLineGraph";
import { createCadReferenceRenderOwner } from "./cadReferenceRenderOwner";

const reference={schema:"tomo.dxf-line-reference/1",unit:"m",layers:[],placements:[],definitions:[],includeLayers:null} as const;
const assets=(...ids:string[])=>ids.map(id=>({id,name:id,reference:{...reference}})) as unknown as RetainedDxfAssets;
const wait=async()=>{await Promise.resolve();await Promise.resolve();};
const bounds=()=>({min:[-3,2,1],max:[9,6,13]} as {min:[number,number,number];max:[number,number,number]});

it("cancels stale lazy loads, publishes a read-only sibling, and disposes only its resources",async()=>{
  const scene=new Scene(), authored=new Group();scene.add(authored);
  const notify=vi.fn(), dispose=vi.fn(), build=vi.fn(()=>({group:new Group(),dispose}));
  let done:(support:{build:typeof build;bounds:typeof bounds})=>void=()=>{};
  const load=vi.fn(()=>new Promise<{build:typeof build;bounds:typeof bounds}>(resolve=>{done=resolve;}));
  const owner=createCadReferenceRenderOwner(scene,notify,load);
  const first=assets("a"),next=assets("b");
  owner.set(first);
  const stale=done;
  owner.set(next);
  stale({build,bounds});
  await wait();
  expect(build).not.toHaveBeenCalled();
  expect(scene.children).toEqual([authored]);
  done({build,bounds});
  await wait();
  expect(build).toHaveBeenCalledWith(next[0]!.reference);
  expect(owner.bounds()?.min.toArray()).toEqual([-3,2,1]);
  const sibling=scene.children[1];
  owner.set(next);
  expect(load).toHaveBeenCalledTimes(2);
  owner.setShown(false);
  expect(sibling?.visible).toBe(false);
  expect(owner.bounds()).toBeNull();
  owner.dispose();owner.dispose();
  expect(dispose).toHaveBeenCalledTimes(1);
  expect(scene.children).toEqual([authored]);
});

it("releases GPU handles on loss and restores the current immutable reference generation",async()=>{
  const scene=new Scene(), dispose=vi.fn();
  const build=vi.fn((_ref:DxfLineReference)=>({group:new Group(),dispose}));
  const owner=createCadReferenceRenderOwner(scene,vi.fn(),async()=>({build,bounds}));
  owner.set(assets("a"));await wait();
  owner.contextLost();
  expect(owner.state()).toBe("context-lost");
  expect(owner.bounds()).toBeNull();
  expect(dispose).toHaveBeenCalledTimes(1);
  const replacement=assets("new");
  owner.set(replacement);await wait();
  expect(build).toHaveBeenCalledTimes(1);
  owner.contextRestored();await wait();
  expect(build).toHaveBeenLastCalledWith(replacement[0]!.reference);
  expect(scene.children).toHaveLength(1);
  expect(owner.state()).toBe("ready");
});

it("disposes a partial build on failure and preserves the input references",async()=>{
  const scene=new Scene(), dispose=vi.fn(), notify=vi.fn(), a=assets("good","bad");
  const owner=createCadReferenceRenderOwner(scene,notify,async()=>({
    build(ref) {
      if(ref===a[1]!.reference) throw Error("GPU term");
      return {group:new Group(),dispose};
    },
    bounds,
  }));
  owner.set(a);await wait();
  expect(scene.children).toHaveLength(0);
  expect(owner.bounds()).toBeNull();
  expect(dispose).toHaveBeenCalledTimes(1);
  expect(notify).toHaveBeenLastCalledWith("failed");
  expect(a.map(x=>x.id)).toEqual(["good","bad"]);
});
