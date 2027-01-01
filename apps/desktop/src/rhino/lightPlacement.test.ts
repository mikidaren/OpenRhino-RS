import { describe, expect, it } from "vitest";
import { applyInteractivePoint, computeInteractivePreview, finishInteractiveSession, lightPlacement, startInteractiveSession } from "./interactive";
import { WORLD_FRONT_CPLANE } from "../viewport/cplane";
import type { SceneLightKind } from "../core/sceneLightModel";
const place=(kind:SceneLightKind, points:[number,number,number][])=>{
  let session=startInteractiveSession(kind,{},[]);
  let last;
  for(const point of points){
    last=applyInteractivePoint(session,point,"Default",[]);
    if(last.session)session=last.session;
  }
  return last!;
};
describe("scene light command point placement",()=>{
  it("creates a point at the committed single point",()=>{
    expect(place("PointLight",[[1,2,3]]).createAction?.light?.position).toEqual([1,2,3]);
  });
  for(const kind of ["Spotlight","DirectionalLight"] as const){
    it(`creates ${kind} from source to target, not reversed or default`,()=>{
      expect(place(kind,[[1,2,3]]).status).toBe("continue");
      const bad=place(kind,[[1,2,3],[1,2,3]]);expect(bad.status).toBe("continue");
      expect(bad.session?.pickedPoints).toHaveLength(1);
      expect(place(kind,[[1,2,3],[2,4,6]]).createAction?.light).toEqual({kind,position:[1,2,3],target:[2,4,6]});
    });
  }
  it("creates true two-point linear length and work-plane emission normal",()=>{
    const s=place("LinearLight",[[0,0,2],[4,0,2]]).createAction?.light;
    expect(s).toMatchObject({kind:"LinearLight",position:[2,0,2],target:[2,0,1],width:4,height:.08,up:[0,1,0]});
    const front=lightPlacement("LinearLight",[[0,0,0],[4,0,0]],WORLD_FRONT_CPLANE)!;
    expect(front.target).toEqual([2,1,0]);
    expect(front.up?.map(x=>x+0)).toEqual([0,0,1]);
  });
  it("projects the width point perpendicular to the chosen edge, rejects collinear and previews the same true rectangle",()=>{
    const phase=place("RectangularLight",[[1,2,3],[5,2,3]]);
    expect(phase.status).toBe("continue");
    expect(place("RectangularLight",[[1,2,3],[5,2,3],[3,2,3]]).status).toBe("continue");
    const preview=computeInteractivePreview(phase.session!,[3,8,3],[]);
    expect(preview.guideLines).toHaveLength(4);
    expect(place("RectangularLight",[[1,2,3],[5,2,3],[3,8,3]]).createAction?.light).toMatchObject({position:[3,5,3],target:[3,5,2],width:4,height:6,up:[0,1,0]});
    expect(finishInteractiveSession(phase.session!,"Default").status).toBe("cancel");
  });
});
