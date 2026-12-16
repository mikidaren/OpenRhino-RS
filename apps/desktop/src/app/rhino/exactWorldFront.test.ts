import {expect,it,vi} from "vitest";
import {runExactWorldFront} from "./exactWorldFront";
import {DocumentStore} from "../documentStore";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE,normalizeCPlane} from "../../viewport/cplane";

it("will not touch an exact preview or plane while submission is in flight",()=>{
  const cancel=vi.fn(),apply=vi.fn();
  expect(runExactWorldFront(()=>true,cancel,apply)).toBe(false);
  expect(cancel).not.toHaveBeenCalled();
  expect(apply).not.toHaveBeenCalled();
});
it("invalidates the preview before checkpoint, keeps selection and uses one Undo",()=>{
  let cplane=WORLD_TOP_CPLANE,live=true;
  const selection=["profile"],read=()=>({cplane,selection});
  const store=new DocumentStore<ReturnType<typeof read>>(),before=store.getSnapshot();
  expect(runExactWorldFront(()=>false,()=>{live=false;},()=>{
    expect(live).toBe(false);store.checkpoint(read);cplane=normalizeCPlane(WORLD_FRONT_CPLANE);
  })).toBe(true);
  expect(cplane.name).toBe("World Front");
  expect(read().selection).toBe(selection);
  expect(store.getSnapshot()).toBe(before);
  expect(store.undo(read,r=>{cplane=r.cplane;expect(r.selection).toEqual(selection);})).toBe(true);
  expect(cplane).toEqual(WORLD_TOP_CPLANE);
  expect(store.undo(read,()=>{})).toBe(false);
});
