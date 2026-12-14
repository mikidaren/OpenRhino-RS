import {expect,it,vi} from "vitest";
import {latestDrag} from "./latestDrag";

it("drops held results, drains just the newest value and reuses the release receipt",async()=>{
  const paint=vi.fn(),fail=vi.fn();
  let reply!:(n:number)=>void;
  const solve=vi.fn((d:number)=>new Promise<number>(r=>{reply=r;}));
  const q=latestDrag(solve,paint,fail);
  for(let i=1;i<=200;i++)q.sample(i);
  expect(solve).toHaveBeenCalledTimes(1);
  reply(1);await Promise.resolve();
  expect(solve.mock.calls).toEqual([[1],[200]]);
  expect(paint).not.toHaveBeenCalled();
  reply(200);await Promise.resolve();
  q.sample(200,true);q.sample(301);
  expect(paint.mock.calls).toEqual([[200,false],[200,true]]);
  expect(solve).toHaveBeenCalledTimes(2);
  expect(fail).not.toHaveBeenCalled();
});

it("release beats RAF, stale distance and cancelled reply cannot paint",async()=>{
  let reply!:(n:number)=>void;
  const paint=vi.fn();
  const q=latestDrag(()=>new Promise<number>(r=>{reply=r;}),paint,vi.fn());
  q.sample(1);q.sample(2,true);reply(1);await Promise.resolve();
  q.stop();reply(2);await Promise.resolve();
  expect(paint.mock.calls).toEqual([[undefined,true]]);
});

it("keeps the latest valid position after an obsolete collapse",async()=>{
  const fail=vi.fn(),paint=vi.fn();
  const q=latestDrag(async d=>{if(d<0) throw Error("wouldCollapse");return d;},paint,fail);
  q.sample(-2);q.sample(3,true);
  await Promise.resolve();await Promise.resolve();
  expect(fail).not.toHaveBeenCalled();
  expect(paint).toHaveBeenLastCalledWith(3,true);
});

it("waits until release to report an invalid final position",async()=>{
  const fail=vi.fn(),paint=vi.fn();
  const q=latestDrag(async d=>{if(d<0) throw Error("wouldCollapse");return d;},paint,fail);
  q.sample(-2);await Promise.resolve();
  q.sample(1);await Promise.resolve();
  q.sample(-3);await Promise.resolve();
  expect(fail).not.toHaveBeenCalled();
  expect(paint.mock.calls).toEqual([[1,false],[undefined,false]]);
  q.sample(-3,true);
  expect(fail).toHaveBeenCalledWith(Error("wouldCollapse"));
});

it.each(["staleDocument","kernelUnavailable","invalidKernelReply","invalidBody"])(
  "stops on %s even when superseded",async code=>{
    const solve=vi.fn(async(d:number)=>{throw Error(code);}),fail=vi.fn();
    const q=latestDrag(solve,vi.fn(),fail);
    q.sample(1);q.sample(2);await Promise.resolve();
    expect(fail).toHaveBeenCalledWith(Error(code));
    expect(solve).toHaveBeenCalledTimes(1);
  });
