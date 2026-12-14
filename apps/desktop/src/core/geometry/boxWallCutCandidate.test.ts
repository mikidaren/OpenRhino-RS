import { expect, it } from "vitest";
import { boxWallCutCandidate, type BoxWallCutRequest } from "./boxWallCutCandidate";
import { boxWallOpening } from "./boxWallOpening";
import { type Pt, toVec3 } from "./math";
import { makeBox } from "./meshBuilders";

function cut(axis: 0 | 1, side: number, travel: number): BoxWallCutRequest {
  const xyz = (u: number, t: number, z: number): Pt => axis === 0 ? [t,u,z] : [u,t,z];
  const wall = { ...makeBox(...xyz(6,.2,3.3), toVec3(xyz(3,.1,1.65))), id:"wall", layer:"A" };
  return {
    action:"cut", displacement:xyz(0,travel,0), targets:[{wall,editable:true}], outlineEditable:true,
    outline: { id:"window", layer:"A", kind:"Polyline", closed:true,
      points:[[2.2,.9],[3.2,.9],[3.2,2.1],[2.2,2.1]].map(([u,z]) => toVec3(xyz(u,side,z))) },
  };
}

for (const axis of [0,1] as const) for (const side of [0,.2]) {
  it(`requires inward full thickness on axis ${axis}, starting at ${side}`, () => {
    const inward = side === 0 ? 1 : -1;
    const input = cut(axis, side, inward * .2);
    const before = JSON.stringify(input);
    const expected = boxWallOpening(input.targets[0].wall, input.outline);
    expect(expected).not.toBeNull();
    expect(boxWallCutCandidate(input)).toEqual(expected);
    expect(JSON.stringify(input)).toBe(before);
    const over = cut(axis, side, inward * .5);
    over.outline.points.reverse();
    expect(boxWallCutCandidate(over)).toEqual(expected);
    for (const travel of [-1,0,.19999999999999998,Infinity,NaN]) {
      expect(boxWallCutCandidate(cut(axis,side,inward * travel))).toBeNull();
    }
  });
}

it("never chooses among overlapping targets or skips a locked owner", () => {
  const input = cut(1,0,.3);
  const [first] = input.targets;
  const second = { wall:{ ...first.wall, id:"other" }, editable:true };
  const locked = { ...second, editable:false };
  for (const targets of [[],[locked],[first,second],[first,locked],[locked,first]]) {
    expect(boxWallCutCandidate({ ...input, targets })).toBeNull();
  }
  expect(boxWallCutCandidate({ ...input, outlineEditable:false })).toBeNull();
});

it("rejects non-cut intent, open lines, tangent, sloped and vertical sweeps", () => {
  const input = cut(1,0,.3);
  for (const action of ["translate","extrude",undefined]) {
    expect(boxWallCutCandidate({ ...input, action } as BoxWallCutRequest)).toBeNull();
  }
  expect(boxWallCutCandidate({ ...input, outline:{ ...input.outline, closed:false } })).toBeNull();
  for (const displacement of [[6,0,0],[1e-15,.3,0],[0,.3,.1],[0,0,4]] as Pt[]) {
    expect(boxWallCutCandidate({ ...input, displacement })).toBeNull();
  }
});
