import { describe, expect, it } from "vitest";
import { resolveCommandInput } from "../rhino/commands";
import { scaleCurveAlongAxis, scaleMeshAlongAxis } from "../rhino/interactive";
import { explicitScale1D } from "../rhino/scale1dExplicit";
import type { TriMeshData, CurveData } from "../types/blueprint";

const run = (args: string) => explicitScale1D(resolveCommandInput("Scale1D " + args)!.rawArgs, ["mesh", "curve"]);

describe("Scale1D explicit command", () => {
  it("keeps a true oblique axis through a non-origin base and forwards Copy and both targets", () => {
    const action = run("Axis=1,1,0 Factor=2 Center=3,3,1 Copy=Yes").transformAction!;
    expect(action.targetIds).toEqual(["mesh", "curve"]);
    expect(action.copy).toBe(true);
    const mesh: TriMeshData = {
      id: "mesh", name: "M", layer: "Default", color: [1,2,3], positions: [[4,4,3],[2,4,1]],
      edges: [], indices: [], normals: [],
    };
    const curve: CurveData = { id: "curve", kind: "Line", closed: false, points: [{x:4,y:4,z:3},{x:2,y:4,z:1}] };
    const p = action.pivot!, a = action.scaleAxis!, f = action.scaleFactor!;
    expect(scaleMeshAlongAxis(mesh,p,a,f).positions).toEqual([[5,5,3],[2,4,1]]);
    expect(scaleCurveAlongAxis(curve,p,a,f).points).toEqual([{x:5,y:5,z:3},{x:2,y:4,z:1}]);
    expect(mesh.positions[0]).toEqual([4,4,3]);
    expect(curve.points[0].x).toBe(4);
  });

  it("uses three points rather than parsing point three as a factor", () => {
    const action = run("1,2,3 4,6,3 7,10,3").transformAction!;
    expect(action.pivot).toEqual([1,2,3]);
    expect(action.scaleFactor).toBeCloseTo(2);
    expect(action.scaleAxis).toEqual([.6,.8,0]);
    expect(action.copy).toBe(false);
  });

  it("accepts explicit zero and signed factors", () => {
    expect(run("Factor=0 Axis=0,0,3").transformAction?.scaleFactor).toBe(0);
    expect(run("-2 0,0,0 1,2,3").transformAction?.scaleFactor).toBe(-2);
  });

  it.each(["Axis=1,1,0", "Factor=2", "Factor=3 Axis=0,0,0", "Axis=1,,0 Factor=4",
    "Axis=1,1,0 Factor=2oops", "Axis=1,1,0 Factor=2 Copy=maybe", "Axis=1,1,0 Factor=1e400",
    "Axis=1,1,0 Factor=2 Center=3", "Factor=2 Axis=1,1,0 Axis=0,1,0", "1,2,3 4,5,6",
    "0,0,0 0,0,0 1,1,0", "0,0,0 1,2,3 4,no,6", "wrong=1", ""])("rejects %s without transforming", args => {
    const result = run(args);
    expect(result.status).toBe("cancel");
    expect(result.transformAction).toBeUndefined();
  });
});
