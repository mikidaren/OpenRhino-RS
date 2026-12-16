import {expect,it} from "vitest";
import {makeBox} from "../../core/geometry/meshBuilders";
import {sketchPullOwner} from "./sketchPullOwner";

const a={...makeBox(4,3,2,{x:0,y:0,z:1}), id:"a",layer:"Default"};
const b={...makeBox(4,3,2,{x:8,y:0,z:1}), id:"b",layer:"Default"};
const get=(id:string)=>id===a.id?{}:undefined;
const mixed={scope:"mixed" as const,get},exclusive={scope:"exclusive" as const,get};
it("routes each actual scene record by ownership, never by nonempty document registry",()=>{
  expect(sketchPullOwner(mixed,[a,b],a)).toBe("exact");
  expect(sketchPullOwner(mixed,[a,b],b)).toBe("ordinary");
  expect(sketchPullOwner(exclusive,[a,b],a)).toBe("exact");
  expect(sketchPullOwner(exclusive,[a,b],b)).toBe("denied");
  expect(sketchPullOwner(null,[b],b)).toBe("ordinary");
});
it("never treats a stale, ambiguous or preview record as ordinary",()=>{
  expect(sketchPullOwner(mixed,[a,b],{...b})).toBe("denied");
  expect(sketchPullOwner(mixed,[a,b,{...b}],b)).toBe("denied");
  expect(sketchPullOwner(mixed,[a],b)).toBe("denied");
});
