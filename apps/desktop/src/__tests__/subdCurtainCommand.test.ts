import {it,expect} from "vitest";
import {subDCurtain} from "../app/rhino/subdCurtain";
import {resolveCommandInput} from "../rhino/commands";
import {createSubDPlaneCage} from "../core/geometry/subd";
const sheet=createSubDPlaneCage(4,5,1,1,[0,0,8]);
const picks=[0,1,3,2].map((v,i,ids)=>({meshId:"sheet",controlComponent:{kind:"edge" as const,vertices:[v,ids[(i+1)%4]] as [number,number]}}));
it("uses only explicit elevations from real command syntax",()=>{
 const parsed=resolveCommandInput("SubDCurtain BaseZ=-2.5 Mode=SmoothLoop")!;
 const r=subDCurtain(parsed.rawArgs,picks,sheet);
 expect(r.cage.vertices.slice(4).map(p=>p[2])).toEqual([-2.5,-2.5,-2.5,-2.5]);
 expect(subDCurtain("BaseZ=0",picks.slice(0,1),sheet).cage.smooth).toBe(false);
});
it("does not act on stale, mixed or incomplete requests",()=>{
 for(const text of ["","BaseZ=","BaseZ=NaN","BaseZ=0 basez=1","BaseZ=0 Mode=wrong"])
   expect(()=>subDCurtain(text,picks,sheet)).toThrow();
 expect(()=>subDCurtain("BaseZ=0",[],sheet)).toThrow();
 expect(()=>subDCurtain("BaseZ=0",picks,undefined)).toThrow();
 expect(()=>subDCurtain("BaseZ=0",[picks[0],{...picks[1],meshId:"other"}],sheet)).toThrow();
});
it("uses document units only when BaseZ has no suffix",()=>{
  const bottom=(value:string,unit:"mm"|"m")=>subDCurtain("BaseZ="+value,picks,sheet,unit).cage.vertices.slice(-1)[0][2];
  expect(bottom("-150","mm")).toBe(-0.15);
  expect(bottom("-150mm","m")).toBe(-0.15);
  expect(bottom("+1.5m","mm")).toBe(1.5);
  expect(bottom("0","mm")).toBe(0);
  expect(()=>bottom("0.4foo","m")).toThrow();
});
