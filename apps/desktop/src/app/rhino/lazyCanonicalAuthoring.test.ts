import {expect,it,vi} from "vitest";
import type {CanonicalBoxInput} from "./canonicalBox";
import {lazyCanonicalAuthoring} from "./lazyCanonicalAuthoring";

const exams=vi.hoisted(()=>({
  create:vi.fn(),
  box:vi.fn(),
  extrusion:vi.fn(),
}));
vi.mock("./canonicalBox",()=>({createCanonicalBoxService:exams.create}));
const input:CanonicalBoxInput={dims:[4,3,2],placement:{
  origin:{x:20,y:10,z:-2},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1},
}};

it("keeps the shared exact creator unloaded when the authoring capability is off",async()=>{
  const read=vi.fn();
  const creator=lazyCanonicalAuthoring(false,read,{} as never);
  await expect(creator.prepareExactBox(input)).rejects.toThrow("unavailable");
  expect(read).not.toHaveBeenCalled();
  expect(exams.create).not.toHaveBeenCalled();
});

it("revalidates identity across acquisition and then shares one service across Box/extrusion",async()=>{
  const session={}, otherSession={};
  let liveSession=session,revision=1,layer="Default";
  exams.create.mockImplementation(()=>Object.assign(exams.box,{prepareCanonicalExtrusion:exams.extrusion}));
  const host={} as never;
  const creator=lazyCanonicalAuthoring(true,()=>[liveSession,revision,layer],host);
  for (const change of [()=>{revision++;},()=>{layer="Second";},()=>{liveSession=otherSession;}]) {
    const pending=creator.prepareExactBox(input);
    change();
    await expect(pending).rejects.toThrow("preview expired");
  }
  expect(exams.box).not.toHaveBeenCalled();
  await creator.prepareExactBox(input);
  const extrusion={} as never;
  await creator.prepareExactExtrusion(extrusion);
  expect(exams.box).toHaveBeenCalledOnce();
  expect(exams.box).toHaveBeenCalledWith(input);
  expect(exams.extrusion).toHaveBeenCalledWith(extrusion);
  expect(exams.create).toHaveBeenCalledTimes(1);
  expect(exams.create).toHaveBeenCalledWith(host);
});
