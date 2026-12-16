import {it, expect, vi} from "vitest";
import {previewSlot} from "./exactRequest";

it("consumes the same opaque result exactly once; revoked buttons cannot commit newer work",()=>{
  const publish=vi.fn(), show=vi.fn();
  const slot=previewSlot(show);
  const result={} as Parameters<ReturnType<typeof slot.start>["ready"]>[0];
  const old=slot.start(()=>true,publish), oldTicket=show.mock.calls[0]![0].ticket;
  const replacement=slot.start(()=>true,publish), ticket=show.mock.calls[1]![0].ticket;
  old.ready(result);
  expect(old.dismiss()).toBe(false);
  replacement.ready(result);
  slot.confirm(oldTicket);
  expect(publish).not.toHaveBeenCalled();
  slot.confirm(ticket);
  slot.confirm(ticket);
  expect(publish).toHaveBeenCalledTimes(1);
  expect(publish.mock.calls[0]![0]).toBe(result);
});

it("rejects late work, invalidated preview and changed owner at confirmation",()=>{
  const publish=vi.fn(),show=vi.fn(),slot=previewSlot(show);
  const result={} as Parameters<ReturnType<typeof slot.start>["ready"]>[0];
  let current=true;
  const pending=slot.start(()=>current,publish);
  slot.cancel();
  pending.ready(result);
  expect(show).toHaveBeenLastCalledWith(null);
  for(const invalidate of [true,false]){
    current=true;
    slot.start(()=>current,publish).ready(result);
    const ticket=show.mock.calls[show.mock.calls.length-1]![0].ticket;
    current=false;
    if(invalidate)slot.invalidate();
    slot.confirm(ticket);
    expect(show).toHaveBeenLastCalledWith(null);
    expect(publish).not.toHaveBeenCalled();
  }
});

it("grants only the newest direct request one publication, in either response order",()=>{
  for(const newerFirst of [false,true]){
    const publish=vi.fn(),show=vi.fn(),slot=previewSlot(show);
    const a=slot.start(()=>true,publish,"direct"), b=slot.start(()=>true,publish,"direct");
    const old={} as Parameters<typeof a.ready>[0], next={} as typeof old;
    if(newerFirst) b.ready(next);
    a.ready(old);
    expect(a.dismiss()).toBe(false);
    b.ready(next);
    b.ready(next);
    expect(publish).toHaveBeenCalledTimes(1);
    expect(publish.mock.calls[0]![0]).toBe(next);
    expect(show.mock.calls.every(([value])=>value===null)).toBe(true);
    expect(slot.cancel()).toBe(false);
  }
});

it("revokes direct work on Esc, stale selection, or a newer preview and vice versa",()=>{
  const publish=vi.fn(),show=vi.fn(),slot=previewSlot(show);
  const result={} as Parameters<ReturnType<typeof slot.start>["ready"]>[0];
  const cancelled=slot.start(()=>true,publish,"direct");
  slot.cancel(); cancelled.ready(result);
  let valid=true;
  const stale=slot.start(()=>valid,publish,"direct");
  valid=false; stale.ready(result);
  const direct=slot.start(()=>true,publish,"direct");
  const preview=slot.start(()=>true,publish,"preview");
  direct.ready(result); preview.ready(result);
  const ticket=show.mock.calls[show.mock.calls.length-1]![0].ticket;
  const replacement=slot.start(()=>true,publish,"direct");
  slot.confirm(ticket);
  expect(publish).not.toHaveBeenCalled();
  replacement.ready(result);
  expect(publish).toHaveBeenCalledTimes(1);
});

it("keeps a throwing direct publication distinguishable from a superseded reply",()=>{
  const slot=previewSlot(vi.fn());
  const publish=vi.fn(()=>{throw Error("commit failed");});
  const request=slot.start(()=>true,publish,"direct");
  const result={} as Parameters<typeof request.ready>[0];
  expect(()=>request.ready(result)).toThrow("commit failed");
  expect(request.dismiss()).toBe(true);
  request.ready(result);
  expect(publish).toHaveBeenCalledTimes(1);
});

it("holds the save guard through worker confirmation, even when the panel is invalidated", async()=>{
  const show=vi.fn(), slot=previewSlot(show);
  let valid=true, finish!:()=>void;
  const worker=new Promise<void>(resolve=>{finish=resolve;});
  const preview=slot.start(()=>valid,vi.fn());
  const ticket=show.mock.calls[0]![0].ticket;
  preview.ready({message:"ready",patch:{sceneMeshes:[]},confirm:()=>worker});
  expect(slot.isSubmitting()).toBe(false);
  slot.confirm(ticket);
  expect(slot.isSubmitting()).toBe(true);
  valid=false;slot.invalidate();
  expect(show).toHaveBeenLastCalledWith(expect.objectContaining({confirming:true}));
  slot.cancel(ticket);
  expect(slot.isSubmitting()).toBe(true);
  finish();await worker;
  expect(slot.isSubmitting()).toBe(false);
});

it("releases the save guard when the asynchronous confirmation rejects",async()=>{
  const show=vi.fn(), slot=previewSlot(show);
  let reject!:(e:Error)=>void;
  const worker=new Promise<void>((_,r)=>{reject=r;});
  const preview=slot.start(()=>true,vi.fn());
  preview.ready({message:"ready",patch:{sceneMeshes:[]},confirm:()=>worker});
  slot.confirm(show.mock.calls[0]![0].ticket);
  expect(slot.isSubmitting()).toBe(true);
  reject(Error("cancelled"));await worker.catch(()=>{});
  expect(slot.isSubmitting()).toBe(false);
});
