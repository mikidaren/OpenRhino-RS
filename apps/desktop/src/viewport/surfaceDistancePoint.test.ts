import { expect, it } from "vitest";
import { Ray, Vector3 } from "three";
import { surfaceDistancePoint } from "./surfaceDistancePoint";
import type { Pt } from "../core/geometry/math";
const ray=(a:Pt,b:Pt)=>new Ray(new Vector3(...a),new Vector3(...b).sub(new Vector3(...a)).normalize());
it("projects a picked point to either side of a vertical surface normal",()=>{
 const base:Pt=[3,2,4.5],axis:Pt=[0,-1,0];
 expect(surfaceDistancePoint(base,axis,ray([20,10,12],[3,0,4.5]),.01)).toEqual([3,0,4.5]);
 expect(surfaceDistancePoint(base,axis,ray([20,10,12],[3,4,4.5]),.01)).toEqual([3,4,4.5]);
});
it("keeps arbitrary inclined distance and rejects end-on or behind-eye rays",()=>{
 const q=1/Math.sqrt(3),n:Pt=[q,q,q],base:Pt=[0,0,0];
 expect(surfaceDistancePoint(base,n,ray([2,5,0],[q,q,q]),.01)).toEqual(n);
 expect(surfaceDistancePoint(base,n,ray([2,2,2],[0,0,0]))).toBeNull();
 expect(surfaceDistancePoint(base,[0,1,0],ray([4,0,0],[5,0,0]))).toBeNull();
});
