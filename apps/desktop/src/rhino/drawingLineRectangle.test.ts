import { describe, expect, it } from "vitest";
import {
  applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, startInteractiveSession,
} from "./interactive";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";

type Pt = [number, number, number];
const layer = "Default";
const pick = (session: ReturnType<typeof startInteractiveSession>, p: Pt) =>
  applyInteractivePoint(session, p, layer, []);

describe("Rhino drawing command contracts", () => {
  it("Line creates precisely one open segment from start to end; the first pick only stages", () => {
    const start = startInteractiveSession("Line", {}, []);
    expect(start.prompt).toBe("Start point of line:");
    const first = pick(start, [1, 2, 3]);
    expect(first.status).toBe("continue");
    expect(first.newCurves).toBeUndefined();
    expect(first.session?.prompt).toBe("End point of line:");
    const second = pick(first.session!, [-4, 6, 9]);
    expect(second.status).toBe("commit");
    expect(second.newCurves).toHaveLength(1);
    expect(second.newCurves![0]).toMatchObject({
      kind: "Line", closed: false, points: [{x: 1, y: 2, z: 3}, {x: -4, y: 6, z: 9}],
    });
    expect(computeInteractivePreview(first.session!, [-4, 6, 9], []).curves).toEqual(second.newCurves);
  });

  it("Line rejects a second pick at the same point and a typed identical endpoint, without dropping the start", () => {
    const start = pick(startInteractiveSession("Line", {}, []), [1, 2, 3]).session!;
    for (const outcome of [pick(start, [1, 2, 3]), applyInteractiveTextInput(start, "1,2,3", [4, 4, 4], layer, [])]) {
      expect(outcome.status).toBe("continue");
      expect(outcome.newCurves).toBeUndefined();
      expect(outcome.session?.pickedPoints).toEqual([[1, 2, 3]]);
      expect(outcome.logMessage).toMatch(/different endpoint/);
      expect(pick(outcome.session!, [1.0001, 2, 3]).status).toBe("commit");
    }
    expect(computeInteractivePreview(start, [1, 2, 3], []).curves).toEqual([]);
  });

  it.each([
    ["two opposite corners", {}, [1, 2, 0], [5, 8, 0], [1, 5, 2, 8]],
    ["center then corner", {Center: "Yes"}, [1, 2, 0], [5, 8, 0], [-3, 5, -4, 8]],
  ] as [string, Record<string, string>, Pt, Pt, [number, number, number, number]][])(
    "Rectangle %s produces one four-vertex closed curve matching preview",
    (_name, options, first, second, bounds) => {
      const start = startInteractiveSession("Rectangle", options, [], null, undefined, WORLD_TOP_CPLANE);
      const step = pick(start, first);
      expect(step.status).toBe("continue");
      expect(step.newCurves).toBeUndefined();
      const commit = pick(step.session!, second);
      expect(commit.status).toBe("commit");
      expect(commit.newCurves).toHaveLength(1);
      expect(commit.newCurves![0]).toMatchObject({kind: "Rectangle", closed: true});
      const {points} = commit.newCurves![0]!;
      expect(points).toHaveLength(4);
      expect(points.every(p => p.z === 0)).toBe(true);
      const x = points.map(p => p.x), y = points.map(p => p.y);
      expect([Math.min(...x), Math.max(...x), Math.min(...y), Math.max(...y)]).toEqual(bounds);
      expect(computeInteractivePreview(step.session!, second, []).curves).toEqual(commit.newCurves);
    },
  );
});

it("ordinary Polyline closes once at its first point, not another earlier point",()=>{
  const a:Pt=[0,0,1],b:Pt=[4,0,1],c:Pt=[4,3,1];
  const first=pick(startInteractiveSession("Polyline",{},[]),a).session!;
  const second=pick(first,b).session!;
  expect(pick(second,a).session?.pickedPoints).toEqual([a,b]);
  const third=pick(second,c).session!;
  expect(pick(third,b).status).toBe("continue");
  expect(pick(third,c).session?.pickedPoints).toEqual([a,b,c]);
  const completed=pick(third,a);
  expect(completed.status).toBe("commit");
  expect(completed.newCurves).toEqual([{kind:"Polyline",closed:true,points:[{x:0,y:0,z:1},{x:4,y:0,z:1},{x:4,y:3,z:1}]}]);
  expect(computeInteractivePreview(third,a,[]).curves).toEqual(completed.newCurves);
});
