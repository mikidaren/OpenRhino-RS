import { expect, it } from "vitest";
import { joinOpenLines } from "../app/rhino/joinOpenLines";
import type { CurveData } from "../types/blueprint";

const line = (id:string, ...xs:number[]):CurveData => ({
  id, layer:id, kind:xs.length===2?"Line":"Polyline", closed:false,
  points:xs.map(x=>({x,y:0,z:4.5})),
});

it("uses the first picked curve's identity and direction in all four orientations", () => {
  for (const flip of [false,true]) for (const reverse of [false,true]) {
    const a = flip ? line("a",2,1,0) : line("a",0,1,2);
    const b = reverse ? line("b",3,2) : line("b",2,3);
    const ref = line("ref",20,21);
    const scene = [b,ref,a], before = structuredClone(scene);
    const result = joinOpenLines(scene,[b,a],["a","b"]);
    expect(result).toEqual({status:"ok",id:"a",curves:[ref,flip ? line("a",3,2,1,0) : line("a",0,1,2,3)]});
    expect(scene).toEqual(before);
  }
});

it("never bridges a horizontal or vertical gap, consumes ambiguous inputs or drops ownership", () => {
  const a = line("a",0,1,2);
  const test = (b:CurveData) => joinOpenLines([a,b],[a,b],["a","b"]).status;
  expect(test(line("b",2.001,3))).toBe("gap");
  const b = line("b",2,3);
  b.points[0].z += .001;
  expect(test(b)).toBe("gap");
  expect(test(line("b",2,0))).toBe("unsupported");
  expect(test({...line("b",2,3),closed:true})).toBe("unsupported");
  expect(test({...line("b",2,3),kind:"Arc"})).toBe("unsupported");
  expect(test(line("a",2,3))).toBe("unsupported");
  expect(joinOpenLines([a,b],[a],["a","b"]).status).toBe("unsupported");
});
