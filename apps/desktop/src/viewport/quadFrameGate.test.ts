import { expect, it } from "vitest";
import { createQuadFrameGate } from "./quadFrameGate";

it("retains the settled quad image until input or the safety refresh",()=>{
  const gate=createQuadFrameGate();
  expect(gate.take(0,false)).toBe("wake");
  for(let t=10;t<1000;t+=10)expect(gate.take(t,false)).toBe("skip");
  expect(gate.take(1000,false)).toBe("wake");
  expect(gate.take(1010,false)).toBe("skip");
});

it("coalesces many invalidations into a single complete composite on the next frame",()=>{
  const gate=createQuadFrameGate();
  gate.take(0,false);
  for(let i=0;i<100;i++)gate.invalidate();
  expect(gate.take(10,false)).toBe("wake");
  expect(gate.take(20,false)).toBe("skip");
  gate.invalidate();
  expect(gate.take(30,false)).toBe("wake");
});

it("ends the actual draw opportunity after synchronous panes and their submission acknowledgements",async()=>{
  const gate=createQuadFrameGate(),events:string[]=[];
  gate.take(0,false);
  gate.afterNextDrawOpportunity(()=>events.push("frame ended"));
  const cancel=gate.afterNextDrawOpportunity(()=>events.push("retired"));
  expect(gate.take(1,false)).toBe("wake");
  queueMicrotask(()=>events.push("onscreen submission"));
  cancel();
  expect(events).toEqual([]);
  await Promise.resolve();await Promise.resolve();
  expect(events).toEqual(["onscreen submission","frame ended"]);
  expect(gate.take(2,false)).toBe("skip");
});

it("draws all live frames and a final settled frame, never leaving a dipped or stale view",()=>{
  const gate=createQuadFrameGate();
  gate.take(0,false);
  for(let t=10;t<100;t+=10)expect(gate.take(t,true)).toBe("live");
  expect(gate.take(100,false)).toBe("wake");
  expect(gate.take(110,false)).toBe("skip");
  expect(gate.take(120,true)).toBe("live");
});

it("removes its DOM event subscriptions, including context restore and absent pointer-up recovery",()=>{
  const gate=createQuadFrameGate();
  const canvas=new EventTarget();
  const disconnect=gate.listen(canvas);
  gate.take(0,false);
  for(const type of ["pointermove","pointerleave","pointercancel","wheel","webglcontextrestored"]) {
    canvas.dispatchEvent(new Event(type));
    expect(gate.take(10,false)).toBe("wake");
    expect(gate.take(11,false)).toBe("skip");
  }
  disconnect();
  canvas.dispatchEvent(new Event("pointermove"));
  expect(gate.take(20,false)).toBe("skip");
});

it("suppresses only a certified DOM pointermove, not clicks, release, cancellation, wheel or recovery", () => {
  const gate=createQuadFrameGate();
  const canvas=new EventTarget();
  let rectangleOnly=false;
  const release=gate.listen(canvas,()=>rectangleOnly);
  expect(gate.take(0,false)).toBe("wake");
  canvas.dispatchEvent(new Event("pointermove"));
  expect(gate.take(1,false)).toBe("wake"); // unconfirmed movement wakes as before
  rectangleOnly=true;
  canvas.dispatchEvent(new Event("pointermove"));
  expect(gate.take(2,false)).toBe("skip");
  for (const type of ["pointerdown","pointerup","pointercancel","pointerleave","wheel","webglcontextrestored"]) {
    canvas.dispatchEvent(new Event(type));
    expect(gate.take(3,false)).toBe("wake");
    expect(gate.take(4,false)).toBe("skip");
  }
  gate.invalidate(); // camera/resize/React content invalidation is independent
  expect(gate.take(5,false)).toBe("wake");
  expect(gate.take(6,true)).toBe("live"); // drag never suppresses a true live renderer
  release();
});
