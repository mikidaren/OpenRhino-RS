import {expect,it} from "vitest";
import type {CurveData} from "../types/blueprint";
import {planarOffset} from "./openOffset";
const lMiter=(c:CurveData,d:number)=>planarOffset(c,String(d)+"m").curve;
const ring=(...xy:[number,number][]):CurveData=>({kind:"Polyline",closed:true,points:xy.map(([x,y])=>({x,y,z:7}))});
const L=ring([0,0],[8,0],[8,2],[3,2],[3,6],[0,6]);
it("offsets both directions without reordering, replacing or moving the source",()=>{
  const old=structuredClone(L);
  const inside=ring([.5,.5],[7.5,.5],[7.5,1.5],[2.5,1.5],[2.5,5.5],[.5,5.5]);
  expect(planarOffset({...L,points:[...L.points,L.points[0]!]},"500mm").ring).toBe("CCW, inward");
  expect(lMiter(L,.5)).toEqual(inside);
  expect(lMiter(L,-.5)).toEqual(ring([-.5,-.5],[8.5,-.5],[8.5,2.5],[3.5,2.5],[3.5,6.5],[-.5,6.5]));
  expect(lMiter({...L,points:[...L.points].reverse()},-.5).points).toEqual([...inside.points].reverse());
  expect(L).toEqual(old);
});
it("rejects disappearance or reversal of either leg, even past both collapse thresholds",()=>{
  expect(lMiter(L,.999).points).toHaveLength(6);
  for(const d of [1,1.001,1.5,2,10]) expect(()=>lMiter(L,d)).toThrow();
  expect(()=>lMiter(ring([0,0],[8,0],[8,2],[3,2],[3,-3],[0,-3]),.25)).toThrow();
});
