import { expect, it, vi } from "vitest";
import * as builders from "../core/geometry/meshBuilders";
import { stageBoxBatch } from "./boxBatch";

const record = "slab:0,0,-150:6000,4000,0";
const batch = (n:number) => "BoxBatch mm " + Array.from({length:n}, (_,i) => record.replace("slab","s"+i)).join(" ");
const stage = (raw:string) => stageBoxBatch(raw,"Floor",new Set(),["Existing"]);

it("stages 1–16 distinct named boxes in millimetres", () => {
  expect(stage(batch(1))).toMatchObject([{layer:"Floor",name:"s0"}]);
  const many = stage(batch(16))!;
  expect(new Set(many.map(m=>m.id)).size).toBe(16);
  expect(Math.min(...many[0].positions.map(p=>p[2]))).toBe(-0.15);
});

it("rejects instead of substituting, truncating or running a macro", () => {
  for(const raw of [batch(0),batch(17),batch(1).replace("mm","m"),batch(2).replace("s1","S0"),
    batch(1).replace("s0","existing"),batch(1)+"; Box",batch(1)+"\n",batch(1)+" hidden=true",
    ...[":0,0,0:1,1,1","a:0,0,0:1,1,Infinity","a:0,0,0:1,1,1:x","a:0,0,0:1,1,0",
      "a:0,0,0:1.1,2,3","a:0,0,0:1,2,9007199254740992","a:0,0:1,2,3"].map(s=>batch(2)+" "+s)
  ]) expect(stage(raw),raw).toBeNull();
});

it("discards earlier candidates if the third geometry is broken", () => {
  const make = builders.makeBox;
  const spy = vi.spyOn(builders,"makeBox").mockImplementationOnce(make).mockImplementationOnce(make)
    .mockImplementationOnce((...args)=>({...make(...args),indices:[]}));
  try {
    expect(stage(batch(5))).toBeNull();
    expect(spy).toHaveBeenCalledTimes(3);
  } finally { spy.mockRestore(); }
});
